//! Minimal HTTP/1.0 client for plain-HTTP services on the home LAN (Home Assistant,
//! radar-portal). No TLS, no redirects.
//!
//! HTTP/1.0 makes the server answer without chunked encoding. The answer is complete when
//! the declared `Content-Length` has arrived, or, without one, when the server closes the
//! connection (some small servers, like the listener's, keep it open).

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub body: String,
}

#[derive(Debug, thiserror::Error)]
pub enum HttpError {
    #[error("{address}: {source}")]
    Io {
        address: String,
        source: std::io::Error,
    },
    #[error("{address}: malformed HTTP response")]
    Malformed { address: String },
}

/// POSTs a JSON body to `http://{address}{path}`; `address` is `host:port`.
pub fn post_json(
    address: &str,
    path: &str,
    bearer_token: Option<&str>,
    body: &str,
    timeout: Duration,
) -> Result<Response, HttpError> {
    let auth = bearer_token.map(|t| format!("Bearer {t}"));
    let mut headers = vec![("Content-Type", "application/json")];
    if let Some(auth) = &auth {
        headers.push(("Authorization", auth));
    }
    request("POST", address, path, &headers, body.as_bytes(), timeout)
}

/// GETs `http://{address}{path}`.
pub fn get(address: &str, path: &str, timeout: Duration) -> Result<Response, HttpError> {
    request("GET", address, path, &[], &[], timeout)
}

/// Sends one request with the given headers and body and reads the whole answer.
pub fn request(
    method: &str,
    address: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    timeout: Duration,
) -> Result<Response, HttpError> {
    let io_err = |source| HttpError::Io {
        address: address.to_owned(),
        source,
    };
    let mut head = format!("{method} {path} HTTP/1.0\r\nHost: {address}\r\n");
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    if !body.is_empty() || method != "GET" {
        head.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    head.push_str("\r\n");
    let addr = address
        .to_socket_addrs()
        .map_err(io_err)?
        .next()
        .ok_or_else(|| io_err(std::io::Error::other("name did not resolve")))?;
    let mut stream = TcpStream::connect_timeout(&addr, timeout).map_err(io_err)?;
    stream.set_read_timeout(Some(timeout)).map_err(io_err)?;
    stream.set_write_timeout(Some(timeout)).map_err(io_err)?;
    stream.write_all(head.as_bytes()).map_err(io_err)?;
    stream.write_all(body).map_err(io_err)?;
    let mut raw = Vec::new();
    let mut chunk = [0u8; 4096];
    while !is_complete(&raw) {
        match stream.read(&mut chunk).map_err(io_err)? {
            0 => break, // closed by the server
            n => raw.extend_from_slice(&chunk[..n]),
        }
    }
    parse_response(&raw).ok_or_else(|| HttpError::Malformed {
        address: address.to_owned(),
    })
}

/// True once the headers and a body of the declared `Content-Length` have arrived.
/// Without that header only the end of the connection tells.
fn is_complete(raw: &[u8]) -> bool {
    let Some(head_end) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return false;
    };
    let head = String::from_utf8_lossy(&raw[..head_end]);
    let declared = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.trim().parse::<usize>().ok())
            .flatten()
    });
    declared.is_some_and(|length| raw.len() >= head_end + 4 + length)
}

fn parse_response(raw: &[u8]) -> Option<Response> {
    let text = String::from_utf8_lossy(raw);
    let (head, body) = text.split_once("\r\n\r\n")?;
    let status = head
        .lines()
        .next()?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()?;
    Some(Response {
        status,
        body: body.to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_status_and_body() {
        let r =
            parse_response(b"HTTP/1.0 200 OK\r\nContent-Type: text/plain\r\n\r\nhello\n").unwrap();
        assert_eq!(r.status, 200);
        assert_eq!(r.body, "hello\n");
        assert!(parse_response(b"garbage").is_none());
    }

    #[test]
    fn knows_when_the_answer_is_whole() {
        assert!(!is_complete(b"HTTP/1.1 200 OK\r\nContent-Le"));
        assert!(!is_complete(
            b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhel"
        ));
        assert!(is_complete(
            b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhello"
        ));
        assert!(is_complete(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n"));
        assert!(
            !is_complete(b"HTTP/1.0 200 OK\r\n\r\nbody"),
            "no length: wait for the connection to close"
        );
    }
}
