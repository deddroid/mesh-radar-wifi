//! Parsing and analysis of the `csi-listener` serial stream (ESP32-C6 passive CSI listener).
//!
//! The firmware writes one text record per line; see `docs/PROTOCOL.md` in the project root.
//! Everything here is pure and works the same on live data and on recordings.

pub mod http;
pub mod link;
pub mod mac;
pub mod names;
pub mod portal;
pub mod protocol;
pub mod recording;
