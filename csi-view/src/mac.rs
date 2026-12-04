//! 48-bit MAC address.

use std::fmt;
use std::str::FromStr;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Mac(pub [u8; 6]);

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
#[error("invalid MAC address {0:?}")]
pub struct InvalidMac(pub String);

impl FromStr for Mac {
    type Err = InvalidMac;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let mut bytes = [0u8; 6];
        let mut parts = s.split(':');
        for byte in &mut bytes {
            let part = parts.next().ok_or_else(|| InvalidMac(s.to_owned()))?;
            if part.len() != 2 {
                return Err(InvalidMac(s.to_owned()));
            }
            *byte = u8::from_str_radix(part, 16).map_err(|_| InvalidMac(s.to_owned()))?;
        }
        if parts.next().is_some() {
            return Err(InvalidMac(s.to_owned()));
        }
        Ok(Mac(bytes))
    }
}

impl fmt::Display for Mac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let b = self.0;
        write!(
            f,
            "{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}",
            b[0], b[1], b[2], b[3], b[4], b[5]
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let mac: Mac = "00:00:5e:00:53:10".parse().unwrap();
        assert_eq!(mac.0, [0x00, 0x00, 0x5e, 0x00, 0x53, 0x10]);
        assert_eq!(mac.to_string(), "00:00:5e:00:53:10");
    }

    #[test]
    fn rejects_malformed() {
        assert!("00:00:5e:00:53".parse::<Mac>().is_err());
        assert!("00:00:5e:00:53:10:00".parse::<Mac>().is_err());
        assert!("00:00:5e:00:53:1g".parse::<Mac>().is_err());
        assert!("00005e005310".parse::<Mac>().is_err());
    }
}
