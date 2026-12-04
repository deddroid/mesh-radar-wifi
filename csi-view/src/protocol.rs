//! Text records written by the firmware, one per line.
//!
//! ```text
//! CSI,<seq>,<ts_us>,<mac>,<dmac>,<rssi>,<noise>,<format>,<rate>,<channel>,<sig_len>,<fwi>,<len>,<base64>
//! STAT,<uptime_ms>,<received>,<invalid>,<dropped>,<serial_dropped>,<links>,<free_heap>
//! INFO,<firmware>,<version>,<channel>,<listener_mac>
//! ```
//! Any other line (boot messages, ESP_LOG output) is not a record.

use crate::mac::{InvalidMac, Mac};

/// PHY format of the received PPDU (`rx_ctrl.cur_bb_format` on the ESP32-C6).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PhyFormat {
    Dsss11b,
    Ofdm11g,
    Ht,
    Vht,
    HeSu,
    HeMu,
    HeErSu,
    HeTb,
    Other(u8),
}

impl PhyFormat {
    pub fn from_code(code: u8) -> Self {
        match code {
            0 => Self::Dsss11b,
            1 => Self::Ofdm11g,
            2 => Self::Ht,
            3 => Self::Vht,
            4 => Self::HeSu,
            5 => Self::HeMu,
            6 => Self::HeErSu,
            7 => Self::HeTb,
            other => Self::Other(other),
        }
    }

    /// Short label for tables.
    pub fn label(self) -> &'static str {
        match self {
            Self::Dsss11b => "11b",
            Self::Ofdm11g => "11g",
            Self::Ht => "HT",
            Self::Vht => "VHT",
            Self::HeSu => "HE-SU",
            Self::HeMu => "HE-MU",
            Self::HeErSu => "HE-ER",
            Self::HeTb => "HE-TB",
            Self::Other(_) => "?",
        }
    }
}

/// Entries of one long training field as the driver reports it.
const LTF_ENTRIES: usize = 64;
/// Entries of a block that an 11g frame does not use: sub-carriers −28, −27, +27, +28.
const OUT_OF_BAND_11G: [usize; 4] = [4, 5, 59, 60];

/// One CSI report: a received frame and its channel estimate.
#[derive(Clone, Debug, PartialEq)]
pub struct CsiFrame {
    pub seq: u32,
    /// Listener radio clock in microseconds (wraps every ~71 minutes).
    pub timestamp_us: u32,
    /// Transmitter address.
    pub mac: Mac,
    /// Receiver address (broadcast for beacons); `None` in firmware 0.1.0 recordings.
    pub destination: Option<Mac>,
    pub rssi: i8,
    pub noise_floor: i8,
    pub format: PhyFormat,
    pub rate: u8,
    pub channel: u8,
    pub sig_len: u16,
    /// The first 4 bytes (2 sub-carriers) are garbage.
    pub first_word_invalid: bool,
    /// CSI length reported by the driver; `data` is shorter if the firmware truncated it.
    pub reported_len: u16,
    /// Interleaved (imaginary, real) pairs in driver order.
    pub data: Vec<i8>,
}

/// Periodic counters from the firmware.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat {
    pub uptime_ms: u32,
    pub received: u32,
    pub invalid: u32,
    pub dropped: u32,
    pub serial_dropped: u32,
    pub links: u32,
    pub free_heap: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub firmware: String,
    pub version: String,
    pub channel: u8,
    pub listener: Mac,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Record {
    Csi(CsiFrame),
    Stat(Stat),
    Info(Info),
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ParseError {
    #[error("{kind} record has {found} fields, expected {expected}")]
    FieldCount {
        kind: &'static str,
        found: usize,
        expected: usize,
    },
    #[error("field {name} is not a valid number: {value:?}")]
    Number { name: &'static str, value: String },
    #[error(transparent)]
    Mac(#[from] InvalidMac),
    #[error("CSI payload is not valid base64")]
    Base64,
    #[error("CSI payload has {found} bytes, expected {expected} (line cut short?)")]
    PayloadLength { found: usize, expected: usize },
}

/// The firmware sends at most this many CSI bytes per frame (CSI_MAX_LEN).
pub const FIRMWARE_MAX_CSI_BYTES: usize = 512;

/// Parses one line. `Ok(None)` means the line is not a record (log output).
pub fn parse_line(line: &str) -> Result<Option<Record>, ParseError> {
    let line = line.trim_end_matches(['\r', '\n']);
    let Some((kind, rest)) = line.split_once(',') else {
        return Ok(None);
    };
    match kind {
        "CSI" => parse_csi(rest).map(|f| Some(Record::Csi(f))),
        "STAT" => parse_stat(rest).map(|s| Some(Record::Stat(s))),
        "INFO" => parse_info(rest).map(|i| Some(Record::Info(i))),
        _ => Ok(None),
    }
}

fn fields<'a, const N: usize>(
    rest: &'a str,
    kind: &'static str,
) -> Result<[&'a str; N], ParseError> {
    let parts: Vec<&str> = rest.split(',').collect();
    parts
        .try_into()
        .map_err(|parts: Vec<&str>| ParseError::FieldCount {
            kind,
            found: parts.len() + 1,
            expected: N + 1,
        })
}

fn number<T: std::str::FromStr>(name: &'static str, value: &str) -> Result<T, ParseError> {
    value.parse().map_err(|_| ParseError::Number {
        name,
        value: value.to_owned(),
    })
}

fn parse_csi(rest: &str) -> Result<CsiFrame, ParseError> {
    // Firmware 0.2.0 added <dmac> after <mac>; 0.1.0 recordings have 12 fields.
    let parts: Vec<&str> = rest.split(',').collect();
    let (head, dmac, tail) = match parts.len() {
        13 => (&parts[..3], Some(parts[3]), &parts[4..]),
        12 => (&parts[..3], None, &parts[3..]),
        found => {
            return Err(ParseError::FieldCount {
                kind: "CSI",
                found: found + 1,
                expected: 14,
            });
        }
    };
    let [seq, ts, mac] = [head[0], head[1], head[2]];
    let [
        rssi,
        noise,
        format,
        rate,
        channel,
        sig_len,
        fwi,
        len,
        payload,
    ] = [
        tail[0], tail[1], tail[2], tail[3], tail[4], tail[5], tail[6], tail[7], tail[8],
    ];
    let bytes = base64_decode(payload).ok_or(ParseError::Base64)?;
    let reported_len: u16 = number("len", len)?;
    let expected = (reported_len as usize).min(FIRMWARE_MAX_CSI_BYTES);
    if bytes.len() != expected {
        return Err(ParseError::PayloadLength {
            found: bytes.len(),
            expected,
        });
    }
    Ok(CsiFrame {
        seq: number("seq", seq)?,
        timestamp_us: number("ts_us", ts)?,
        mac: mac.parse()?,
        destination: dmac.map(str::parse).transpose()?,
        rssi: number("rssi", rssi)?,
        noise_floor: number("noise", noise)?,
        format: PhyFormat::from_code(number("format", format)?),
        rate: number("rate", rate)?,
        channel: number("channel", channel)?,
        sig_len: number("sig_len", sig_len)?,
        first_word_invalid: number::<u8>("fwi", fwi)? != 0,
        reported_len,
        data: bytes.into_iter().map(|b| b as i8).collect(),
    })
}

fn parse_stat(rest: &str) -> Result<Stat, ParseError> {
    let [
        uptime,
        received,
        invalid,
        dropped,
        serial_dropped,
        links,
        heap,
    ] = fields::<7>(rest, "STAT")?;
    Ok(Stat {
        uptime_ms: number("uptime_ms", uptime)?,
        received: number("received", received)?,
        invalid: number("invalid", invalid)?,
        dropped: number("dropped", dropped)?,
        serial_dropped: number("serial_dropped", serial_dropped)?,
        links: number("links", links)?,
        free_heap: number("free_heap", heap)?,
    })
}

fn parse_info(rest: &str) -> Result<Info, ParseError> {
    let [firmware, version, channel, listener] = fields::<4>(rest, "INFO")?;
    Ok(Info {
        firmware: firmware.to_owned(),
        version: version.to_owned(),
        channel: number("channel", channel)?,
        listener: listener.parse()?,
    })
}

fn base64_decode(s: &str) -> Option<Vec<u8>> {
    fn value(c: u8) -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    }
    let s = s.as_bytes();
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    for chunk in s.chunks(4) {
        let pad = chunk.iter().rev().take_while(|&&c| c == b'=').count();
        if pad > 2 {
            return None;
        }
        let mut v = 0u32;
        for &c in &chunk[..4 - pad] {
            v = (v << 6) | value(c)?;
        }
        v <<= 6 * pad as u32;
        let bytes = [(v >> 16) as u8, (v >> 8) as u8, v as u8];
        out.extend_from_slice(&bytes[..3 - pad]);
    }
    Some(out)
}

impl CsiFrame {
    /// Amplitude |H| of every sub-carrier, in frequency order (most negative first)
    /// within each long training field. Unusable sub-carriers come out as 0.
    ///
    /// The ESP32-C6 driver already stores each 64-entry block from −32 to +31 (seen in
    /// 62,000 recorded frames: entries 0–3, 32 and 61–63 are always zero, and the
    /// amplitude is continuous across entry 32), so nothing is reordered. HT frames
    /// carry one or two such blocks.
    ///
    /// An 11g frame uses sub-carriers −26…+26. The driver also fills ±27 and ±28
    /// (entries 4, 5, 59, 60) in about two frames out of three, with leakage of 1–3
    /// units against 20–40 on the real ones: left in, they move the frame's mean and
    /// spread at random from frame to frame, which reads as motion. They are zeroed.
    pub fn amplitudes(&self) -> Vec<f32> {
        let mut amps: Vec<f32> = self
            .data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|iq| {
                let (im, re) = (iq[0] as f32, iq[1] as f32);
                (im * im + re * re).sqrt()
            })
            .collect();
        if self.first_word_invalid {
            for a in amps.iter_mut().take(2) {
                *a = 0.0;
            }
        }
        if self.format == PhyFormat::Ofdm11g && amps.len().is_multiple_of(LTF_ENTRIES) {
            for block in amps.chunks_mut(LTF_ENTRIES) {
                for entry in OUT_OF_BAND_11G {
                    block[entry] = 0.0;
                }
            }
        }
        amps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_csi_line() {
        // Bytes: 1,2,3,4 -> sub-carriers (1,2) and (3,4).
        let line =
            "CSI,7,61619,02:00:5e:00:53:01,00:00:5e:00:53:10,-57,-98,2,11,6,106,0,4,AQIDBA==\r\n";
        let Some(Record::Csi(f)) = parse_line(line).unwrap() else {
            panic!("not a CSI record");
        };
        assert_eq!(f.seq, 7);
        assert_eq!(f.timestamp_us, 61619);
        assert_eq!(f.mac.to_string(), "02:00:5e:00:53:01");
        assert_eq!(f.destination.unwrap().to_string(), "00:00:5e:00:53:10");
        assert_eq!(f.rssi, -57);
        assert_eq!(f.noise_floor, -98);
        assert_eq!(f.format, PhyFormat::Ht);
        assert_eq!(f.sig_len, 106);
        assert!(!f.first_word_invalid);
        assert_eq!(f.data, vec![1, 2, 3, 4]);
    }

    #[test]
    fn parses_firmware_0_1_csi_line_without_destination() {
        let line = "CSI,7,61619,02:00:5e:00:53:01,-57,-98,2,11,6,106,0,4,AQIDBA==";
        let Some(Record::Csi(f)) = parse_line(line).unwrap() else {
            panic!("not a CSI record");
        };
        assert_eq!(f.destination, None);
        assert_eq!(f.rssi, -57);
        assert_eq!(f.data, vec![1, 2, 3, 4]);
    }

    #[test]
    fn parses_stat_and_info() {
        assert_eq!(
            parse_line("STAT,1179,294,43,162,40,6,249772").unwrap(),
            Some(Record::Stat(Stat {
                uptime_ms: 1179,
                received: 294,
                invalid: 43,
                dropped: 162,
                serial_dropped: 40,
                links: 6,
                free_heap: 249772,
            }))
        );
        let Some(Record::Info(info)) =
            parse_line("INFO,csi-listener,0.1.0,6,00:00:5e:00:53:02").unwrap()
        else {
            panic!("not an INFO record");
        };
        assert_eq!(info.channel, 6);
        assert_eq!(info.listener.to_string(), "00:00:5e:00:53:02");
    }

    #[test]
    fn log_lines_are_not_records() {
        assert_eq!(
            parse_line("I (460) csi_capture: listening on channel 6").unwrap(),
            None
        );
        assert_eq!(parse_line("").unwrap(), None);
    }

    #[test]
    fn truncated_line_is_an_error() {
        assert!(parse_line("CSI,7,61619,02:00:5e:00:53:01,-57").is_err());
        assert!(parse_line("CSI,7,61619,02:00:5e:00:53:01,-57,-98,2,11,6,106,0,4,AQID").is_err());
    }

    #[test]
    fn base64_matches_reference() {
        assert_eq!(base64_decode("TWFu").unwrap(), b"Man");
        assert_eq!(base64_decode("TWE=").unwrap(), b"Ma");
        assert_eq!(base64_decode("TQ==").unwrap(), b"M");
        assert_eq!(base64_decode("").unwrap(), b"");
        assert!(base64_decode("TQ=").is_none());
        assert!(base64_decode("T!==").is_none());
    }

    #[test]
    fn amplitudes_keep_the_driver_order_and_drop_out_of_band_entries() {
        // 64 sub-carriers: index k carries amplitude k (imaginary part = k, real = 0).
        let data: Vec<i8> = (0..64).flat_map(|k| [k as i8, 0]).collect();
        let mut frame = CsiFrame {
            seq: 0,
            timestamp_us: 0,
            mac: Mac([0; 6]),
            destination: None,
            rssi: 0,
            noise_floor: 0,
            format: PhyFormat::Ofdm11g,
            rate: 0,
            channel: 6,
            sig_len: 0,
            first_word_invalid: false,
            reported_len: 128,
            data,
        };
        let amps = frame.amplitudes();
        // Entry k is sub-carrier k − 32: already in frequency order.
        assert_eq!((amps[6], amps[31], amps[58]), (6.0, 31.0, 58.0));
        // ±27 and ±28 carry no 11g signal.
        assert_eq!([amps[4], amps[5], amps[59], amps[60]], [0.0; 4]);

        // An HT frame uses them.
        frame.format = PhyFormat::Ht;
        let amps = frame.amplitudes();
        assert_eq!(
            [amps[4], amps[5], amps[59], amps[60]],
            [4.0, 5.0, 59.0, 60.0]
        );
    }
}
