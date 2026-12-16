//! How `csi-view` reaches the listener: the USB serial port, or the network
//! (firmware 0.5.0, see `firmware/csi-listener/main/net.h`).
//!
//! `--port /dev/ttyACM0` is the serial port; `--port tcp://csi-listener.lan` (port 9750
//! unless given) is the network, which needs the token saved on the listener.

use std::io::{ErrorKind, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

use csi_view::http;
#[cfg(feature = "serial")]
use serialport::SerialPort;

const READ_TIMEOUT: Duration = Duration::from_millis(100);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_TCP_PORT: u16 = 9750;
const HTTP_PORT: u16 = 80;

pub enum Transport {
    #[cfg(feature = "serial")]
    Serial(Box<dyn SerialPort>),
    Tcp {
        stream: TcpStream,
        host: String,
        token: String,
    },
}

/// `tcp://host[:port]` → (`host`, `host:port`); `None` for a serial port name.
fn tcp_target(port: &str) -> Option<(String, String)> {
    let rest = port.strip_prefix("tcp://")?;
    let (host, address) = match rest.rsplit_once(':') {
        Some((host, _)) => (host.to_owned(), rest.to_owned()),
        None => (rest.to_owned(), format!("{rest}:{DEFAULT_TCP_PORT}")),
    };
    Some((host, address))
}

impl Transport {
    /// Opens `port`. For the network the token is read from `token_file` and shown to
    /// the listener, which answers nothing: a wrong token just closes the connection.
    pub fn open(port: &str, token_file: &Path) -> Result<Self, String> {
        let Some((host, address)) = tcp_target(port) else {
            return Self::open_serial(port);
        };
        let token = std::fs::read_to_string(token_file)
            .map_err(|e| format!("token file {}: {e}", token_file.display()))?
            .trim()
            .to_owned();
        let addr = address
            .to_socket_addrs()
            .map_err(|e| e.to_string())?
            .next()
            .ok_or("name did not resolve")?;
        let mut stream =
            TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).map_err(|e| e.to_string())?;
        stream
            .set_read_timeout(Some(READ_TIMEOUT))
            .map_err(|e| e.to_string())?;
        stream
            .write_all(format!("HELLO,{token}\n").as_bytes())
            .map_err(|e| e.to_string())?;
        Ok(Self::Tcp {
            stream,
            host,
            token,
        })
    }

    #[cfg(feature = "serial")]
    fn open_serial(port: &str) -> Result<Self, String> {
        serialport::new(port, 115_200)
            .timeout(READ_TIMEOUT)
            .open()
            .map(Self::Serial)
            .map_err(|e| e.to_string())
    }

    #[cfg(not(feature = "serial"))]
    fn open_serial(port: &str) -> Result<Self, String> {
        Err(format!(
            "{port}: built without the serial port (feature \"serial\"); use tcp://HOST"
        ))
    }

    pub fn is_network(&self) -> bool {
        matches!(self, Self::Tcp { .. })
    }

    /// Reads what has arrived; `Ok(0)` when nothing came within the timeout.
    pub fn read(&mut self, buf: &mut [u8]) -> Result<usize, String> {
        let result = match self {
            #[cfg(feature = "serial")]
            Self::Serial(port) => port.read(buf),
            Self::Tcp { stream, .. } => match stream.read(buf) {
                Ok(0) => return Err("the listener closed the connection (wrong token?)".into()),
                other => other,
            },
        };
        match result {
            Ok(n) => Ok(n),
            Err(e) if matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock) => Ok(0),
            Err(e) => Err(e.to_string()),
        }
    }

    pub fn write_all(&mut self, data: &[u8]) -> Result<(), String> {
        match self {
            #[cfg(feature = "serial")]
            Self::Serial(port) => port.write_all(data),
            Self::Tcp { stream, .. } => stream.write_all(data),
        }
        .map_err(|e| e.to_string())
    }

    /// Restarts the listener. Over USB like esptool's "hard reset": RTS high with DTR low
    /// holds the ESP32-C6 in reset, RTS low releases it into a normal boot. Over the
    /// network with its `/reboot` call. Either way the connection drops and the caller
    /// reconnects.
    pub fn reset_listener(&mut self) -> Result<(), String> {
        match self {
            #[cfg(feature = "serial")]
            Self::Serial(port) => {
                let mut pulse = || {
                    port.write_data_terminal_ready(false)?;
                    port.write_request_to_send(true)?;
                    std::thread::sleep(Duration::from_millis(100));
                    port.write_request_to_send(false)
                };
                pulse().map_err(|e| e.to_string())
            }
            Self::Tcp { host, token, .. } => {
                let address = format!("{host}:{HTTP_PORT}");
                let headers = [("X-Token", token.as_str())];
                let response =
                    http::request("POST", &address, "/reboot", &headers, &[], CONNECT_TIMEOUT)
                        .map_err(|e| e.to_string())?;
                if response.status == 200 {
                    Ok(())
                } else {
                    Err(format!("the listener answered {}", response.status))
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_network_from_serial() {
        assert_eq!(tcp_target("/dev/ttyACM0"), None);
        assert_eq!(
            tcp_target("tcp://csi-listener.lan"),
            Some(("csi-listener.lan".into(), "csi-listener.lan:9750".into()))
        );
        assert_eq!(
            tcp_target("tcp://192.168.1.50:9999"),
            Some(("192.168.1.50".into(), "192.168.1.50:9999".into()))
        );
    }
}
