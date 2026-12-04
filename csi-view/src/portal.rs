//! Live link summaries for radar-portal (`../portal/README.md`).
//!
//! Every [`SEND_INTERVAL`] `csi-view` sends the latest trend point of every link (the same
//! statistics the GUI plots, computed once by [`LinkTable::tick`]); the portal draws them
//! on the house plan. For the busiest links it also sends the
//! channel shape (|H| per sub-carrier, divided by its mean) averaged over quarter-second
//! bins, for the spectrogram. Raw CSI never leaves the PC.

use std::fmt::Write as _;
use std::time::Duration;

use crate::http::{self, HttpError};
use crate::link::{Link, LinkTable, TREND_STEP_SECONDS};
use crate::names::NameBook;

/// The portal's address on the home LAN.
pub const DEFAULT_ADDRESS: &str = "radar-portal.lan:8080";
/// One report per trend step: nothing new exists between two steps.
pub const SEND_INTERVAL: Duration = Duration::from_millis((TREND_STEP_SECONDS * 1000.0) as u64);
const TIMEOUT: Duration = Duration::from_secs(3);
/// Links that get a spectrogram column, by frame rate.
pub const SHAPE_LINKS: usize = 12;
/// Spectrogram columns per report: a quarter of a second each.
pub const SHAPE_BINS: usize = 2;
/// A trend point older than this is not current any more (the reader stopped ticking).
const STALE_POINT_SECONDS: f64 = 2.0 * TREND_STEP_SECONDS;
/// Shape values (about 1.0 on average) are sent as `round(v * 100)`, capped at 255.
const SHAPE_SCALE: f32 = 100.0;

/// JSON body for `POST /api/live`:
/// `{"links":[{"tx":…,"rx":…|null,"family":"HT","fps":…,"rssi":…,"turbulence":…|null,"variation":…|null,"window":…,"shape":[…]}]}`.
/// Links silent in their window are left out; `window` is its length in seconds (2, or up
/// to 60 for a link with few frames, see [`Link::window`]); `shape` (see
/// [`shape_columns`]) only on the [`SHAPE_LINKS`] busiest ones.
pub fn live_report(table: &LinkTable, now: f64) -> String {
    let mut links: Vec<_> = table
        .iter()
        .filter_map(|l| l.trend.back().map(|point| (l, point)))
        .filter(|(_, point)| now - point.t <= STALE_POINT_SECONDS)
        .map(|(l, point)| (l, point.stats))
        .filter(|(_, w)| w.frames_per_second > 0.0)
        .collect();
    links.sort_by(|(_, a), (_, b)| b.frames_per_second.total_cmp(&a.frames_per_second));
    let mut out = String::from("{\"links\":[");
    for (i, (link, w)) in links.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        let rx = link
            .key
            .destination
            .map_or("null".to_owned(), |m| format!("\"{m}\""));
        let opt = |v: Option<f32>| v.map_or("null".to_owned(), |v| format!("{v:.2}"));
        write!(
            out,
            "{{\"tx\":\"{}\",\"rx\":{rx},\"family\":\"{}\",\"fps\":{:.2},\"rssi\":{:.1},\"turbulence\":{},\"variation\":{},\"window\":{:.1}}}",
            link.key.mac,
            link.key.family.label(),
            w.frames_per_second,
            w.rssi,
            opt(w.turbulence_std),
            opt(w.amplitude_variation),
            w.seconds,
        )
        .expect("writing to a String cannot fail");
        if i < SHAPE_LINKS {
            out.truncate(out.len() - 1);
            out.push_str(",\"shape\":");
            out.push_str(&shape_columns(link, now));
            out.push('}');
        }
    }
    out.push_str("]}");
    out
}

/// The last [`SEND_INTERVAL`] of `link` as [`SHAPE_BINS`] columns, oldest first, as JSON:
/// each column is the mean shape of the frames in its bin, or `null` if there were none.
pub fn shape_columns(link: &Link, now: f64) -> String {
    let span = SEND_INTERVAL.as_secs_f64();
    let start = now - span;
    let width = span / SHAPE_BINS as f64;
    let mut sums: Vec<(Vec<f32>, u32)> = vec![(Vec::new(), 0); SHAPE_BINS];
    for sample in link.history.iter().rev().take_while(|s| s.t > start) {
        let bin = (((sample.t - start) / width) as usize).min(SHAPE_BINS - 1);
        let (sum, n) = &mut sums[bin];
        if sum.is_empty() {
            *sum = vec![0.0; sample.shape.len()];
        }
        for (acc, v) in sum.iter_mut().zip(&sample.shape) {
            *acc += v;
        }
        *n += 1;
    }
    let columns: Vec<String> = sums
        .iter()
        .map(|(sum, n)| {
            if *n == 0 {
                return "null".to_owned();
            }
            let values: Vec<String> = sum
                .iter()
                .map(|v| {
                    ((v / *n as f32 * SHAPE_SCALE).round().clamp(0.0, 255.0) as u8).to_string()
                })
                .collect();
            format!("[{}]", values.join(","))
        })
        .collect();
    format!("[{}]", columns.join(","))
}

/// JSON body for `POST /api/hosts`: what the router's leases say about each address,
/// `{"hosts":[{"mac":…,"ip":…|null,"name":…}]}`. The portal shows and searches it.
pub fn hosts_report(book: &NameBook) -> String {
    let mut hosts: Vec<_> = book.iter().collect();
    hosts.sort_by_key(|(mac, _)| **mac);
    let entries: Vec<String> = hosts
        .iter()
        .map(|(mac, device)| {
            let ip = device
                .ip
                .as_deref()
                .map_or("null".to_owned(), |ip| format!("\"{}\"", json_text(ip)));
            format!(
                "{{\"mac\":\"{mac}\",\"ip\":{ip},\"name\":\"{}\"}}",
                json_text(&device.name)
            )
        })
        .collect();
    format!("{{\"hosts\":[{}]}}", entries.join(","))
}

/// `text` made safe inside a JSON string: quotes and backslashes escaped, control
/// characters dropped (host names come from other devices).
fn json_text(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control())
        .flat_map(|c| match c {
            '"' | '\\' => vec!['\\', c],
            _ => vec![c],
        })
        .collect()
}

#[derive(Debug, thiserror::Error)]
pub enum PortalError {
    #[error(transparent)]
    Http(#[from] HttpError),
    #[error("portal answered {status}: {body}")]
    Status { status: u16, body: String },
}

/// Sends one live report to the portal.
pub fn send(address: &str, report: &str) -> Result<(), PortalError> {
    post(address, "/api/live", report)
}

/// Sends a [`hosts_report`] to the portal.
pub fn send_hosts(address: &str, report: &str) -> Result<(), PortalError> {
    post(address, "/api/hosts", report)
}

fn post(address: &str, path: &str, report: &str) -> Result<(), PortalError> {
    let response = http::post_json(address, path, None, report, TIMEOUT)?;
    if response.status == 200 {
        Ok(())
    } else {
        Err(PortalError::Status {
            status: response.status,
            body: response.body.trim().to_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::{Record, parse_line};

    /// A frame with 16 sub-carriers, all of amplitude 5 (a link needs at least 8).
    fn example_frame() -> crate::protocol::CsiFrame {
        let line = "CSI,7,61619,02:00:5e:00:53:01,00:00:5e:00:53:10,-57,-98,2,11,6,106,0,32,AwQDBAMEAwQDBAMEAwQDBAMEAwQDBAMEAwQDBAMEAwQ=";
        let Ok(Some(Record::Csi(frame))) = parse_line(line) else {
            panic!("the example line no longer parses");
        };
        frame
    }

    #[test]
    fn empty_table_gives_empty_list() {
        assert_eq!(live_report(&LinkTable::default(), 10.0), "{\"links\":[]}");
    }

    #[test]
    fn reports_recent_links_only() {
        let frame = example_frame();
        let mut table = LinkTable::default();
        table.push(100.0, &frame);
        assert_eq!(
            live_report(&table, 100.1),
            "{\"links\":[]}",
            "no trend point yet"
        );
        table.tick(100.2);
        let report = live_report(&table, 100.5);
        assert!(report.contains("\"tx\":\"02:00:5e:00:53:01\""), "{report}");
        assert!(report.contains("\"rx\":\"00:00:5e:00:53:10\""), "{report}");
        assert!(report.contains("\"rssi\":-57.0"), "{report}");
        assert!(
            report.contains("\"turbulence\":null"),
            "one frame: no change measure"
        );
        assert_eq!(live_report(&table, 200.0), "{\"links\":[]}");
    }

    #[test]
    fn hosts_report_escapes_names() {
        let mut book = NameBook::default();
        book.add_dhcp_leases(
            "1 aa:bb:cc:00:00:02 192.168.2.6 * *\n1 aa:bb:cc:00:00:01 192.168.2.5 my\"plug *\n",
        );
        assert_eq!(
            hosts_report(&book),
            r#"{"hosts":[{"mac":"aa:bb:cc:00:00:01","ip":"192.168.2.5","name":"my\"plug"},{"mac":"aa:bb:cc:00:00:02","ip":"192.168.2.6","name":"192.168.2.6"}]}"#
        );
    }

    #[test]
    fn shape_goes_to_its_quarter_second_bin() {
        let frame = example_frame();
        let mut table = LinkTable::default();
        table.push(100.8, &frame);
        table.tick(100.9);
        let link = table.iter().next().unwrap();
        let columns = shape_columns(link, 101.0);
        assert!(columns.starts_with("[null,["), "{columns}");
        let report = live_report(&table, 101.0);
        assert!(report.contains("\"shape\":[null,["), "{report}");
    }
}
