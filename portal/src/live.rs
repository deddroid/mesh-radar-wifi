//! Live reports from `csi-view`, kept in memory only.
//!
//! `csi-view` runs on the PC the listener is plugged into and posts every
//! [`SEND_INTERVAL`] (`csi_view::portal`). The portal keeps, per link, the motion measure
//! of the last [`TREND_LEN`] reports and the last [`COLUMNS_LEN`] spectrogram columns:
//! two minutes of each. Nothing is stored on disk.
//!
//! Pages poll often and get little: `snapshot(since)` answers "nothing new" in a few
//! bytes, and `spectrum(key, after)` returns only the columns the page does not have.

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

use csi_view::mac::Mac;
use csi_view::portal::{SEND_INTERVAL, SHAPE_BINS};
use serde::{Deserialize, Serialize};

/// How much history the live view shows.
const HISTORY: Duration = Duration::from_secs(120);
pub const TREND_LEN: usize = (HISTORY.as_millis() / SEND_INTERVAL.as_millis()) as usize;
pub const COLUMNS_LEN: usize = TREND_LEN * SHAPE_BINS;
/// Most links accepted in one report (a busy evening shows about 90).
const MAX_LINKS: usize = 500;
/// Most links remembered at once (each keeps two minutes of trend): a sender inventing new
/// addresses in every report cannot grow the table without end.
const MAX_HISTORIES: usize = 2000;
/// Most links with a spectrogram in one report, and largest column.
const MAX_SHAPE_LINKS: usize = 32;
const MAX_SHAPE_BINS: usize = 8;
const MAX_SUBCARRIERS: usize = 256;
/// Longest window a link's numbers may come from (the collector stops at 60 s).
const MAX_WINDOW_SECONDS: f32 = 120.0;
/// The collector's usual window; what a report without `window` used.
const WINDOW_SECONDS: f32 = 2.0;
/// From this window on a link is "heard now and then": under 2 frames a second, its
/// numbers lag by seconds. The same value is `SPARSE_WINDOW_S` in `static/live.js`.
const SPARSE_WINDOW_SECONDS: f32 = 5.0;
/// Links not heard for this long are forgotten.
const FORGET_AFTER: Duration = Duration::from_secs(300);

type Column = Option<Vec<u8>>;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LiveLink {
    /// Transmitter MAC.
    pub tx: String,
    /// Receiver MAC; `None` when the listener did not get it.
    pub rx: Option<String>,
    /// PHY family: "11g", "HT" or "HE".
    pub family: String,
    pub fps: f32,
    /// Mean RSSI over the window, dBm.
    pub rssi: f32,
    /// Standard deviation of the turbulence, percent (the motion measure).
    pub turbulence: Option<f32>,
    /// Amplitude variation, percent.
    pub variation: Option<f32>,
    /// Seconds the numbers above were measured over: 2, or up to 60 for a link with few
    /// frames. Absent in reports from a collector older than 28/11/2026.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<f32>,
    /// Spectrogram columns since the previous report, oldest first; only for the busiest
    /// links. Stored in the history, served by `spectrum`, not repeated in `snapshot`.
    #[serde(default, skip_serializing)]
    pub shape: Option<Vec<Column>>,
}

impl LiveLink {
    /// Heard only now and then: measured over a window much longer than the usual one.
    pub fn is_sparse(&self) -> bool {
        self.window.unwrap_or(WINDOW_SECONDS) >= SPARSE_WINDOW_SECONDS
    }

    /// `tx/rx/family`, with `-` for an unknown receiver: also the spectrum URL path.
    pub fn key(&self) -> String {
        format!(
            "{}/{}/{}",
            self.tx,
            self.rx.as_deref().unwrap_or("-"),
            self.family
        )
    }
}

#[derive(Debug, Deserialize)]
pub struct Report {
    pub links: Vec<LiveLink>,
}

#[derive(Debug, Serialize)]
pub struct LinkView<'a> {
    #[serde(flatten)]
    pub link: &'a LiveLink,
    pub key: String,
    /// Motion measure of the last reports, oldest first; `None` where the link was silent
    /// or had too few frames.
    pub trend: Vec<Option<f32>>,
}

#[derive(Debug, Serialize)]
pub struct Snapshot<'a> {
    /// Seconds since the last report; `None` if none arrived since the portal started.
    pub age_seconds: Option<f64>,
    /// Number of the last report; pass it back as `since` to skip unchanged data.
    pub seq: u64,
    pub trend_len: usize,
    pub columns_len: usize,
    /// Absent when the caller already has report `seq`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<LinkView<'a>>>,
}

#[derive(Debug, Serialize)]
pub struct Spectrum<'a> {
    /// Index after the last column; pass it back as `after`.
    pub next: u64,
    pub columns: Vec<&'a Column>,
}

#[derive(Debug)]
struct History {
    trend: VecDeque<Option<f32>>,
    columns: VecDeque<Column>,
    /// Columns ever received: the index of the next one.
    columns_total: u64,
    /// Report (`Live::seq`) that last brought columns.
    columns_seq: u64,
    last_seen: Instant,
}

impl History {
    fn new(now: Instant) -> Self {
        Self {
            trend: VecDeque::with_capacity(TREND_LEN),
            columns: VecDeque::new(),
            columns_total: 0,
            columns_seq: 0,
            last_seen: now,
        }
    }
}

fn push_bounded<T>(queue: &mut VecDeque<T>, value: T, max: usize) {
    if queue.len() == max {
        queue.pop_front();
    }
    queue.push_back(value);
}

#[derive(Debug, Default)]
pub struct Live {
    last: Option<(Instant, Vec<LiveLink>)>,
    seq: u64,
    history: HashMap<String, History>,
}

impl Live {
    pub fn update(&mut self, report: Report) -> Result<(), String> {
        validate(&report)?;
        let now = Instant::now();
        // Every known link gets one trend slot per report, so trends stay aligned in time.
        for h in self.history.values_mut() {
            push_bounded(&mut h.trend, None, TREND_LEN);
        }
        let seq = self.seq + 1;
        for link in &report.links {
            let key = link.key();
            if !self.history.contains_key(&key) && self.history.len() >= MAX_HISTORIES {
                continue;
            }
            let h = self.history.entry(key).or_insert_with(|| History::new(now));
            h.last_seen = now;
            match h.trend.back_mut() {
                Some(slot) => *slot = link.turbulence,
                None => h.trend.push_back(link.turbulence),
            }
            for column in link.shape.iter().flatten() {
                push_bounded(&mut h.columns, column.clone(), COLUMNS_LEN);
                h.columns_total += 1;
                h.columns_seq = seq;
            }
        }
        // A link that sent columns before and none now (it left the busiest ones, or was
        // silent) gets empty ones: otherwise its old and new columns would sit side by
        // side, and the spectrogram's time axis would skip the gap without showing it.
        for h in self.history.values_mut() {
            if h.columns_seq != seq && !h.columns.is_empty() {
                for _ in 0..SHAPE_BINS {
                    push_bounded(&mut h.columns, None, COLUMNS_LEN);
                    h.columns_total += 1;
                }
            }
        }
        self.history
            .retain(|_, h| now.duration_since(h.last_seen) < FORGET_AFTER);
        self.last = Some((now, report.links));
        self.seq = seq;
        Ok(())
    }

    /// The last report with its trends, or only its age if the caller has report `since`.
    pub fn snapshot(&self, since: Option<u64>) -> Snapshot<'_> {
        let links = match &self.last {
            Some((_, links)) if since != Some(self.seq) => Some(
                links
                    .iter()
                    .map(|link| {
                        let key = link.key();
                        let trend = self
                            .history
                            .get(&key)
                            .map(|h| h.trend.iter().copied().collect())
                            .unwrap_or_default();
                        LinkView { link, key, trend }
                    })
                    .collect(),
            ),
            _ => None,
        };
        Snapshot {
            age_seconds: self.last.as_ref().map(|(at, _)| at.elapsed().as_secs_f64()),
            seq: self.seq,
            trend_len: TREND_LEN,
            columns_len: COLUMNS_LEN,
            links,
        }
    }

    /// Seconds since the last report and its links; `None` before the first one.
    pub fn latest(&self) -> Option<(f64, &[LiveLink])> {
        self.last
            .as_ref()
            .map(|(at, links)| (at.elapsed().as_secs_f64(), links.as_slice()))
    }

    /// Spectrogram columns of one link (by [`LiveLink::key`]) from index `after` on.
    /// An `after` beyond what exists (the portal restarted) returns everything.
    pub fn spectrum(&self, key: &str, after: u64) -> Option<Spectrum<'_>> {
        let h = self.history.get(key)?;
        let first = h.columns_total - h.columns.len() as u64;
        let skip = if after > h.columns_total {
            0
        } else {
            after.saturating_sub(first) as usize
        };
        Some(Spectrum {
            next: h.columns_total,
            columns: h.columns.iter().skip(skip).collect(),
        })
    }
}

/// Checks sizes, addresses and numbers of a report before anything uses it.
pub fn validate(report: &Report) -> Result<(), String> {
    if report.links.len() > MAX_LINKS {
        return Err(format!("more than {MAX_LINKS} links"));
    }
    let valid_mac = |m: &str| m.parse::<Mac>().is_ok_and(|p| p.to_string() == m);
    let mut with_shape = 0;
    for link in &report.links {
        if !valid_mac(&link.tx) || !link.rx.as_deref().is_none_or(valid_mac) {
            return Err(format!("invalid MAC in link {} → {:?}", link.tx, link.rx));
        }
        if !matches!(link.family.as_str(), "11g" | "HT" | "HE") {
            return Err(format!("unknown family {:?}", link.family));
        }
        let measure = |v: Option<f32>| v.is_none_or(|v| v.is_finite() && v >= 0.0);
        if !link.fps.is_finite()
            || link.fps <= 0.0
            || !link.rssi.is_finite()
            || !measure(link.turbulence)
            || !measure(link.variation)
        {
            return Err("a number is not finite, or negative, or a zero rate".into());
        }
        if link
            .window
            .is_some_and(|w| !(0.0..=MAX_WINDOW_SECONDS).contains(&w))
        {
            return Err("window out of range".into());
        }
        if let Some(columns) = &link.shape {
            with_shape += 1;
            if columns.len() > MAX_SHAPE_BINS
                || columns.iter().flatten().any(|c| c.len() > MAX_SUBCARRIERS)
            {
                return Err("spectrogram columns too large".into());
            }
        }
    }
    if with_shape > MAX_SHAPE_LINKS {
        return Err(format!("more than {MAX_SHAPE_LINKS} links with a shape"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link(tx: &str, turbulence: f32) -> LiveLink {
        LiveLink {
            tx: tx.into(),
            rx: Some("00:00:5e:00:53:10".into()),
            family: "HT".into(),
            fps: 60.0,
            rssi: -57.0,
            turbulence: Some(turbulence),
            variation: None,
            window: None,
            shape: Some(vec![Some(vec![100, 90]), None]),
        }
    }

    #[test]
    fn the_window_of_a_link_is_optional_and_bounded() {
        let old: Report = serde_json::from_str(
            r#"{"links":[{"tx":"02:00:5e:00:53:01","rx":null,"family":"HT","fps":5.0,"rssi":-60.0,"turbulence":null,"variation":null}]}"#,
        )
        .unwrap();
        assert_eq!(
            old.links[0].window, None,
            "a collector from before the field"
        );
        assert!(validate(&old).is_ok());

        let mut sparse = link(A, 1.0);
        sparse.window = Some(24.5);
        let json = serde_json::to_string(&sparse).unwrap();
        assert!(json.contains("\"window\":24.5"), "{json}");
        assert!(
            validate(&Report {
                links: vec![sparse.clone()]
            })
            .is_ok()
        );
        for bad in [-1.0, 1e6, f32::NAN] {
            sparse.window = Some(bad);
            assert!(
                validate(&Report {
                    links: vec![sparse.clone()]
                })
                .is_err(),
                "{bad}"
            );
        }
    }

    fn report(links: Vec<LiveLink>) -> Report {
        Report { links }
    }

    const A: &str = "02:00:5e:00:53:01";
    const B: &str = "00:00:5e:00:53:14";

    #[test]
    fn keeps_last_valid_report() {
        let mut live = Live::default();
        assert_eq!(live.snapshot(None).age_seconds, None);
        live.update(report(vec![link(A, 4.0)])).unwrap();
        assert!(
            live.update(report(vec![link("02:00:5E:00:53:01", 4.0)]))
                .is_err()
        );
        let snap = live.snapshot(None);
        assert_eq!(snap.seq, 1, "a rejected report does not count");
        assert_eq!(snap.links.unwrap()[0].link.tx, A);
    }

    #[test]
    fn unchanged_snapshot_has_no_links() {
        let mut live = Live::default();
        live.update(report(vec![link(A, 4.0)])).unwrap();
        assert!(live.snapshot(Some(0)).links.is_some());
        let same = live.snapshot(Some(1));
        assert!(same.links.is_none());
        assert!(same.age_seconds.is_some());
        let json = serde_json::to_string(&same).unwrap();
        assert!(!json.contains("links"), "{json}");
    }

    #[test]
    fn trends_stay_aligned_and_bounded() {
        let mut live = Live::default();
        live.update(report(vec![link(A, 4.0), link(B, 9.0)]))
            .unwrap();
        live.update(report(vec![link(A, 13.0)])).unwrap();
        live.update(report(vec![link(A, 5.0), link(B, 8.0)]))
            .unwrap();
        let snap = live.snapshot(None);
        let links = snap.links.unwrap();
        let trend_b = &links.iter().find(|l| l.link.tx == B).unwrap().trend;
        assert_eq!(trend_b, &vec![Some(9.0), None, Some(8.0)]);
        for _ in 0..TREND_LEN + 10 {
            live.update(report(vec![link(A, 1.0)])).unwrap();
        }
        assert_eq!(live.snapshot(None).links.unwrap()[0].trend.len(), TREND_LEN);
    }

    #[test]
    fn spectrum_returns_only_new_columns() {
        let mut live = Live::default();
        let key = link(A, 0.0).key();
        live.update(report(vec![link(A, 1.0)])).unwrap();
        let first = live.spectrum(&key, 0).unwrap();
        assert_eq!((first.next, first.columns.len()), (2, 2));
        live.update(report(vec![link(A, 1.0)])).unwrap();
        let more = live.spectrum(&key, 2).unwrap();
        assert_eq!((more.next, more.columns.len()), (4, 2));
        assert_eq!(live.spectrum(&key, 4).unwrap().columns.len(), 0);
        assert_eq!(
            live.spectrum(&key, 999).unwrap().columns.len(),
            4,
            "a page from before a restart gets everything"
        );
        for _ in 0..COLUMNS_LEN {
            live.update(report(vec![link(A, 1.0)])).unwrap();
        }
        let all = live.spectrum(&key, 0).unwrap();
        assert_eq!(all.columns.len(), COLUMNS_LEN);
        assert_eq!(all.next, 4 + 2 * COLUMNS_LEN as u64);
        assert!(live.spectrum("no/such/link", 0).is_none());
    }

    #[test]
    fn accepts_csi_view_json() {
        let json = r#"{"links":[{"tx":"02:00:5e:00:53:01","rx":null,"family":"HT","fps":12.5,"rssi":-60.0,"turbulence":null,"variation":3.25,"shape":[null,[100,95,0]]}]}"#;
        let r: Report = serde_json::from_str(json).unwrap();
        let mut live = Live::default();
        live.update(r).unwrap();
        let out = serde_json::to_string(&live.snapshot(None)).unwrap();
        assert!(!out.contains("shape"), "shape is served by spectrum only");
        assert!(out.contains("\"key\":\"02:00:5e:00:53:01/-/HT\""), "{out}");
        assert_eq!(
            live.spectrum("02:00:5e:00:53:01/-/HT", 0)
                .unwrap()
                .columns
                .len(),
            2
        );
    }
}
