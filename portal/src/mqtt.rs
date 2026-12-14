//! A minimal MQTT 3.1.1 publisher, enough for Home Assistant discovery: connect with a
//! user name, a last will, retained QoS 0 messages and keep-alive pings. It never
//! subscribes, so the broker sends back only its connection and ping acknowledgements.
//!
//! [`Publisher::run`] owns the connection on its own thread. Other threads hand it
//! messages through a channel; it remembers the last payload of every topic, sends only
//! changes, and sends everything again after reconnecting (a broker restarted without
//! persistence has forgotten its retained messages).

use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

const KEEP_ALIVE: Duration = Duration::from_secs(60);
/// A ping goes out after this long without sending anything.
const PING_AFTER: Duration = Duration::from_secs(30);
const IO_TIMEOUT: Duration = Duration::from_secs(5);
/// Waits between connection attempts: doubles from the first to the last.
const RETRY_FIRST: Duration = Duration::from_secs(5);
const RETRY_LAST: Duration = Duration::from_secs(60);
const ONLINE: &str = "online";
const OFFLINE: &str = "offline";

const CONNECT: u8 = 0x10;
const CONNACK: u8 = 0x20;
const PUBLISH_RETAINED: u8 = 0x31;
const PINGREQ: u8 = 0xC0;
const PINGRESP: u8 = 0xD0;
const DISCONNECT: u8 = 0xE0;
const PROTOCOL_LEVEL_311: u8 = 4;
const FLAG_USER: u8 = 0x80;
const FLAG_PASSWORD: u8 = 0x40;
const FLAG_WILL_RETAIN: u8 = 0x20;
const FLAG_WILL: u8 = 0x04;
const FLAG_CLEAN_SESSION: u8 = 0x02;

#[derive(Clone, Debug)]
pub struct Broker {
    /// `host:port`.
    pub address: String,
    pub user: Option<String>,
    pub password: Option<String>,
    pub client_id: String,
    /// Says "online" while connected; the broker says "offline" for us when we vanish.
    pub availability_topic: String,
}

/// A retained message for the publisher thread; an empty payload deletes the topic.
pub type Message = (String, String);

fn put_u16(out: &mut Vec<u8>, value: usize) -> io::Result<()> {
    let value = u16::try_from(value)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "field longer than 64 KB"))?;
    out.extend_from_slice(&value.to_be_bytes());
    Ok(())
}

fn put_str(out: &mut Vec<u8>, text: &str) -> io::Result<()> {
    put_u16(out, text.len())?;
    out.extend_from_slice(text.as_bytes());
    Ok(())
}

/// Fixed header: packet type and the "remaining length" in 7-bit groups.
fn packet(kind: u8, body: &[u8]) -> io::Result<Vec<u8>> {
    // Four groups of 7 bits: the protocol's limit, 256 MB.
    if body.len() >= 1 << 28 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "packet too large",
        ));
    }
    let mut out = vec![kind];
    let mut len = body.len();
    loop {
        let mut byte = (len % 128) as u8;
        len /= 128;
        if len > 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if len == 0 {
            break;
        }
    }
    out.extend_from_slice(body);
    Ok(out)
}

fn connect_packet(broker: &Broker) -> io::Result<Vec<u8>> {
    let mut flags = FLAG_CLEAN_SESSION | FLAG_WILL | FLAG_WILL_RETAIN;
    if broker.user.is_some() {
        flags |= FLAG_USER;
    }
    if broker.password.is_some() {
        flags |= FLAG_PASSWORD;
    }
    let mut body = Vec::new();
    put_str(&mut body, "MQTT")?;
    body.push(PROTOCOL_LEVEL_311);
    body.push(flags);
    put_u16(&mut body, KEEP_ALIVE.as_secs() as usize)?;
    put_str(&mut body, &broker.client_id)?;
    put_str(&mut body, &broker.availability_topic)?;
    put_str(&mut body, OFFLINE)?;
    if let Some(user) = &broker.user {
        put_str(&mut body, user)?;
    }
    if let Some(password) = &broker.password {
        put_str(&mut body, password)?;
    }
    packet(CONNECT, &body)
}

fn publish_packet(topic: &str, payload: &str) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    put_str(&mut body, topic)?;
    body.extend_from_slice(payload.as_bytes());
    packet(PUBLISH_RETAINED, &body)
}

fn refused(code: u8) -> io::Error {
    let why = match code {
        1 => "protocol version refused",
        2 => "client id refused",
        3 => "broker unavailable",
        4 => "wrong user name or password",
        5 => "not authorised",
        _ => "refused",
    };
    io::Error::new(
        io::ErrorKind::PermissionDenied,
        format!("broker: {why} ({code})"),
    )
}

struct Session {
    stream: TcpStream,
    last_sent: Instant,
}

impl Session {
    fn open(broker: &Broker) -> io::Result<Self> {
        let address = broker
            .address
            .to_socket_addrs()?
            .next()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no address"))?;
        let mut stream = TcpStream::connect_timeout(&address, IO_TIMEOUT)?;
        stream.set_read_timeout(Some(IO_TIMEOUT))?;
        stream.set_write_timeout(Some(IO_TIMEOUT))?;
        stream.set_nodelay(true)?;
        stream.write_all(&connect_packet(broker)?)?;
        let mut ack = [0_u8; 4];
        stream.read_exact(&mut ack)?;
        if ack[0] != CONNACK || ack[1] != 2 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "not an MQTT broker",
            ));
        }
        if ack[3] != 0 {
            return Err(refused(ack[3]));
        }
        Ok(Self {
            stream,
            last_sent: Instant::now(),
        })
    }

    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.stream.write_all(bytes)?;
        self.last_sent = Instant::now();
        Ok(())
    }

    fn publish(&mut self, topic: &str, payload: &str) -> io::Result<()> {
        self.send(&publish_packet(topic, payload)?)
    }

    /// Pings and waits for the answer: a broker that does not answer is gone.
    fn ping(&mut self) -> io::Result<()> {
        self.send(&[PINGREQ, 0])?;
        let mut answer = [0_u8; 2];
        self.stream.read_exact(&mut answer)?;
        if answer != [PINGRESP, 0] {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unexpected packet",
            ));
        }
        Ok(())
    }
}

/// Keeps the connection and the last payload of every topic.
pub struct Publisher {
    broker: Broker,
    retained: BTreeMap<String, String>,
    /// Topics whose payload changed since it was last sent.
    pending: Vec<String>,
    session: Option<Session>,
    next_attempt: Instant,
    retry: Duration,
    /// Last connection problem, logged once until it changes.
    last_error: Option<String>,
}

impl Publisher {
    pub fn new(broker: Broker) -> Self {
        Self {
            broker,
            retained: BTreeMap::new(),
            pending: Vec::new(),
            session: None,
            next_attempt: Instant::now(),
            retry: RETRY_FIRST,
            last_error: None,
        }
    }

    /// Takes messages from `inbox` and keeps the broker up to date, until every sender
    /// is gone.
    pub fn run(mut self, inbox: &Receiver<Message>) {
        loop {
            match inbox.recv_timeout(Duration::from_secs(1)) {
                Ok(message) => {
                    self.take(message);
                    // Everything already waiting goes out together.
                    while let Ok(message) = inbox.try_recv() {
                        self.take(message);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if let Err(e) = self.flush() {
                self.problem(&e.to_string());
                self.session = None;
            }
        }
        if let Some(mut session) = self.session.take() {
            let _ = session.publish(&self.broker.availability_topic, OFFLINE);
            let _ = session.send(&[DISCONNECT, 0]);
        }
    }

    fn take(&mut self, (topic, payload): Message) {
        if self.retained.get(&topic) != Some(&payload) {
            if !self.pending.contains(&topic) {
                self.pending.push(topic.clone());
            }
            self.retained.insert(topic, payload);
        }
    }

    fn problem(&mut self, error: &str) {
        if self.last_error.as_deref() != Some(error) {
            eprintln!("radar-portal: MQTT {}: {error}", self.broker.address);
            self.last_error = Some(error.to_owned());
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.session.is_none() {
            if Instant::now() < self.next_attempt {
                return Ok(());
            }
            match Session::open(&self.broker) {
                Ok(mut session) => {
                    session.publish(&self.broker.availability_topic, ONLINE)?;
                    for (topic, payload) in &self.retained {
                        session.publish(topic, payload)?;
                    }
                    self.pending.clear();
                    self.session = Some(session);
                    self.retry = RETRY_FIRST;
                    if self.last_error.take().is_some() {
                        eprintln!("radar-portal: MQTT {}: connected", self.broker.address);
                    }
                    return Ok(());
                }
                Err(e) => {
                    self.next_attempt = Instant::now() + self.retry;
                    self.retry = (self.retry * 2).min(RETRY_LAST);
                    return Err(e);
                }
            }
        }
        let session = self.session.as_mut().expect("opened above");
        for topic in std::mem::take(&mut self.pending) {
            session.publish(&topic, &self.retained[&topic])?;
        }
        if session.last_sent.elapsed() >= PING_AFTER {
            session.ping()?;
        }
        Ok(())
    }
}

/// The sending side, for the threads that produce messages.
#[derive(Clone)]
pub struct Outbox(pub Sender<Message>);

impl Outbox {
    pub fn send(&self, topic: impl Into<String>, payload: impl Into<String>) {
        // The publisher stops only when every outbox is gone.
        let _ = self.0.send((topic.into(), payload.into()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn remaining_length_uses_7_bit_groups() {
        assert_eq!(packet(PINGREQ, &[]).unwrap(), [PINGREQ, 0]);
        let long = packet(PUBLISH_RETAINED, &[0; 321]).unwrap();
        // 321 = 65 + 2 × 128.
        assert_eq!(&long[..3], &[PUBLISH_RETAINED, 0x80 | 65, 2]);
        assert_eq!(long.len(), 3 + 321);
    }

    #[test]
    fn connect_carries_will_and_credentials() {
        let broker = Broker {
            address: String::new(),
            user: Some("u".into()),
            password: Some("p".into()),
            client_id: "c".into(),
            availability_topic: "t".into(),
        };
        let bytes = connect_packet(&broker).unwrap();
        let expected_body: &[u8] = &[
            0, 4, b'M', b'Q', b'T', b'T', 4, 0xE6, 0, 60, // header, flags, keep-alive
            0, 1, b'c', 0, 1, b't', 0, 7, b'o', b'f', b'f', b'l', b'i', b'n',
            b'e', // id, will
            0, 1, b'u', 0, 1, b'p', // user, password
        ];
        assert_eq!(bytes[0], CONNECT);
        assert_eq!(usize::from(bytes[1]), expected_body.len());
        assert_eq!(&bytes[2..], expected_body);
    }

    /// Reads one packet from a test broker's side of the connection.
    fn read_packet(stream: &mut TcpStream) -> (u8, Vec<u8>) {
        let mut head = [0_u8; 1];
        stream.read_exact(&mut head).unwrap();
        let (mut len, mut shift) = (0_usize, 0);
        loop {
            let mut b = [0_u8; 1];
            stream.read_exact(&mut b).unwrap();
            len |= usize::from(b[0] & 0x7F) << shift;
            shift += 7;
            if b[0] & 0x80 == 0 {
                break;
            }
        }
        let mut body = vec![0; len];
        stream.read_exact(&mut body).unwrap();
        (head[0], body)
    }

    fn topic_of(body: &[u8]) -> (String, String) {
        let len = usize::from(u16::from_be_bytes([body[0], body[1]]));
        (
            String::from_utf8(body[2..2 + len].to_vec()).unwrap(),
            String::from_utf8(body[2 + len..].to_vec()).unwrap(),
        )
    }

    #[test]
    fn publishes_changes_only_and_says_online_first() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let broker = Broker {
            address: server.local_addr().unwrap().to_string(),
            user: None,
            password: None,
            client_id: "test".into(),
            availability_topic: "radar/avail".into(),
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let outbox = Outbox(tx);
        outbox.send("a", "1");
        outbox.send("a", "1");
        outbox.send("b", "2");
        outbox.send("a", "3");
        let thread = std::thread::spawn(move || Publisher::new(broker).run(&rx));
        let (mut conn, _) = server.accept().unwrap();
        let (kind, _) = read_packet(&mut conn);
        assert_eq!(kind, CONNECT);
        conn.write_all(&[CONNACK, 2, 0, 0]).unwrap();
        let mut got = Vec::new();
        for _ in 0..3 {
            let (kind, body) = read_packet(&mut conn);
            assert_eq!(kind, PUBLISH_RETAINED);
            got.push(topic_of(&body));
        }
        let pair = |t: &str, p: &str| (t.to_owned(), p.to_owned());
        assert_eq!(
            got,
            [
                pair("radar/avail", "online"),
                pair("a", "3"),
                pair("b", "2")
            ]
        );
        drop(outbox);
        thread.join().unwrap();
        // Leaving: "offline", then a clean disconnect.
        let (_, body) = read_packet(&mut conn);
        assert_eq!(topic_of(&body), pair("radar/avail", "offline"));
        assert_eq!(read_packet(&mut conn).0, DISCONNECT);
    }

    #[test]
    fn a_refused_login_says_why() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = server.local_addr().unwrap().to_string();
        let answer = std::thread::spawn(move || {
            let (mut conn, _) = server.accept().unwrap();
            read_packet(&mut conn);
            conn.write_all(&[CONNACK, 2, 0, 4]).unwrap();
        });
        let broker = Broker {
            address,
            user: Some("x".into()),
            password: Some("y".into()),
            client_id: "test".into(),
            availability_topic: "t".into(),
        };
        let error = Session::open(&broker).err().unwrap();
        assert!(error.to_string().contains("wrong user name or password"));
        answer.join().unwrap();
    }
}
