//! Recording format: every line the listener sent, prefixed by the host time.
//!
//! ```text
//! <unix_ms>\t<line exactly as received>
//! ```

use std::time::{SystemTime, UNIX_EPOCH};

/// Formats one recorded line (without the trailing newline).
pub fn format_line(unix_ms: u64, line: &str) -> String {
    format!("{unix_ms}\t{line}")
}

/// Splits a recorded line into host time (seconds since the epoch) and the original line.
pub fn parse_line(recorded: &str) -> Option<(f64, &str)> {
    let (ms, line) = recorded.split_once('\t')?;
    let ms: u64 = ms.parse().ok()?;
    Some((ms as f64 / 1000.0, line))
}

/// Current host time in milliseconds since the Unix epoch.
pub fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0) // a clock before 1970 is not a case worth handling
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let rec = format_line(1_764_190_000_123, "STAT,1,2,3,4,5,6,7");
        let (t, line) = parse_line(&rec).unwrap();
        assert_eq!(t, 1_764_190_000.123);
        assert_eq!(line, "STAT,1,2,3,4,5,6,7");
    }

    #[test]
    fn rejects_unprefixed_lines() {
        assert!(parse_line("STAT,1,2,3").is_none());
        assert!(parse_line("abc\tSTAT").is_none());
    }
}
