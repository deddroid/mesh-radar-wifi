//! Calibration recorded from the live reports, started from the page.
//!
//! Two kinds of recording, both keyed by transmitter MAC:
//! - **quiet house** ([`QUIET_SECONDS`], nobody moving): the background level of the motion
//!   measure on each line (mean and spread), and the signal strength at the distance the
//!   plan gives. From these the page sets a motion threshold per line and a distance model;
//! - **walk in a room** ([`ROOM_SECONDS`] per room): how strongly each line reacts when
//!   someone walks there, and how strong every transmitter is heard meanwhile. The page
//!   compares the current pattern of moving lines with these "fingerprints" to name the
//!   room, and the current signal of a phone with the one it had in each room to say where
//!   the phone is.
//!
//! Every recording remembers where the listener was on the plan: move the listener and
//! everything recorded before describes other lines, so the page stops using it.
//!
//! The recording runs here, not in the page, so a phone that locks its screen halfway does
//! not lose it. Results are saved next to the plan.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::live::Report;
use crate::model::{PlanError, write_atomic};

pub const QUIET_SECONDS: u64 = 60;
/// The first seconds of a quiet recording are left out: whoever tapped the button is
/// still walking away, and those reports hold frames from before the tap.
const QUIET_LEAD_IN: Duration = Duration::from_secs(5);
/// A median absolute deviation times this is the standard deviation of normal noise.
const MAD_TO_SIGMA: f32 = 1.4826;
pub const ROOM_SECONDS: u64 = 30;
/// Samples (two per second) a line needs to count in a quiet recording / a room walk.
const MIN_QUIET_SAMPLES: usize = 20;
const MIN_ROOM_SAMPLES: usize = 10;
/// Lines with a known distance needed to fit the distance model, and its sane range.
const MIN_FIT_POINTS: usize = 4;
const EXPONENT_RANGE: (f32, f32) = (1.5, 5.0);

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Calibration {
    pub quiet: Option<Quiet>,
    /// Fingerprints by room id.
    #[serde(default)]
    pub rooms: BTreeMap<String, RoomPrint>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Quiet {
    /// Unix seconds.
    pub taken_at: u64,
    /// Listener position on the plan when recorded (x, y in metres); absent in
    /// recordings made before this was saved.
    #[serde(default)]
    pub listener_at: Option<[f32; 2]>,
    pub links: BTreeMap<String, QuietStat>,
    /// `None` when too few lines had a known distance or they did not follow a
    /// believable law; the page then keeps its default model.
    pub path_loss: Option<PathLoss>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct QuietStat {
    /// Level and spread of the motion measure with nobody moving: the median and the
    /// median absolute deviation (as a standard deviation). A few seconds of motion in
    /// the recording move neither, where they would double a mean and its deviation.
    /// Recordings from before 28/11/2026 hold a mean and a standard deviation here.
    #[serde(alias = "mean")]
    pub level: f32,
    #[serde(alias = "std")]
    pub spread: f32,
    pub samples: u32,
    /// Mean RSSI, dBm.
    pub rssi: f32,
    /// Distance to the listener on the plan at recording time, metres.
    pub distance: Option<f32>,
}

/// Log-distance model: `rssi = rssi_at_1m - 10 * exponent * log10(distance)`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct PathLoss {
    pub rssi_at_1m: f32,
    pub exponent: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct RoomPrint {
    pub taken_at: u64,
    /// Listener position on the plan when recorded, as in [`Quiet`].
    #[serde(default)]
    pub listener_at: Option<[f32; 2]>,
    /// Mean motion measure per transmitter while someone walked in the room.
    pub links: BTreeMap<String, f32>,
    /// Signal strength of every transmitter heard during the walk. For the phone in the
    /// walker's hand this is "how the phone sounds from this room".
    #[serde(default)]
    pub signal: BTreeMap<String, Signal>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Signal {
    /// Mean and standard deviation of the RSSI, dBm.
    pub mean: f32,
    pub std: f32,
    pub samples: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Target {
    Quiet,
    Room { room: String },
}

impl Target {
    fn duration(&self) -> Duration {
        Duration::from_secs(match self {
            Self::Quiet => QUIET_SECONDS,
            Self::Room { .. } => ROOM_SECONDS,
        })
    }
}

#[derive(Debug)]
struct Recording {
    target: Target,
    started: Instant,
    /// (motion, rssi) per transmitter, one pair per report in which it was heard; the
    /// motion is missing when it sent too few frames for a measure.
    samples: HashMap<String, Vec<(Option<f32>, f32)>>,
}

#[derive(Debug, Serialize)]
pub struct Status<'a> {
    pub recording: Option<Progress<'a>>,
    /// Why the last recording saved nothing, until the next one starts.
    pub last_error: Option<&'a str>,
    #[serde(flatten)]
    pub saved: &'a Calibration,
}

#[derive(Debug, Serialize)]
pub struct Progress<'a> {
    pub kind: &'static str,
    pub room: Option<&'a str>,
    pub remaining_seconds: f64,
    pub total_seconds: u64,
}

#[derive(Debug)]
pub struct Calibrator {
    path: PathBuf,
    saved: Calibration,
    recording: Option<Recording>,
    last_error: Option<String>,
}

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

impl Calibrator {
    /// Reads the saved calibration; a missing file is an empty one.
    pub fn load(path: PathBuf) -> Result<Self, PlanError> {
        let saved = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).map_err(|source| PlanError::Parse {
                path: path.display().to_string(),
                source,
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Calibration::default(),
            Err(source) => {
                return Err(PlanError::Read {
                    path: path.display().to_string(),
                    source,
                });
            }
        };
        Ok(Self {
            path,
            saved,
            recording: None,
            last_error: None,
        })
    }

    /// Starts a recording, replacing one in progress.
    pub fn start(&mut self, target: Target) {
        self.start_at(target, Instant::now());
    }

    fn start_at(&mut self, target: Target, started: Instant) {
        self.last_error = None;
        self.recording = Some(Recording {
            target,
            started,
            samples: HashMap::new(),
        });
    }

    /// Adds one live report to the recording in progress, if any.
    pub fn observe(&mut self, report: &Report) {
        let Some(recording) = &mut self.recording else {
            return;
        };
        if recording.target == Target::Quiet && recording.started.elapsed() < QUIET_LEAD_IN {
            return;
        }
        // Per transmitter: the strongest motion among its links, as the page shows it,
        // and the RSSI of its links weighted by their frame rate. Links heard only now
        // and then (longer window: slower and noisier) count only for a transmitter with
        // no other measure, or the many slow side links of a busy device would set its level.
        #[derive(Default)]
        struct Heard {
            motion: Option<f32>,
            sparse_motion: Option<f32>,
            rssi_sum: f32,
            fps: f32,
        }
        let mut by_tx: HashMap<&str, Heard> = HashMap::new();
        for link in &report.links {
            let e = by_tx.entry(&link.tx).or_default();
            if let Some(motion) = link.turbulence {
                let strongest = if link.is_sparse() {
                    &mut e.sparse_motion
                } else {
                    &mut e.motion
                };
                *strongest = Some(strongest.map_or(motion, |m| m.max(motion)));
            }
            e.rssi_sum += link.rssi * link.fps;
            e.fps += link.fps;
        }
        for (tx, heard) in by_tx {
            if heard.fps > 0.0 {
                recording.samples.entry(tx.to_owned()).or_default().push((
                    heard.motion.or(heard.sparse_motion),
                    heard.rssi_sum / heard.fps,
                ));
            }
        }
    }

    /// Whether a recording has run its time and waits for [`Calibrator::finish`].
    pub fn is_due(&self) -> bool {
        self.recording
            .as_ref()
            .is_some_and(|r| r.started.elapsed() >= r.target.duration())
    }

    /// Turns the finished recording into saved calibration. `distances` are the plan's
    /// distances from each MAC to the listener, `listener_at` its position.
    pub fn finish(
        &mut self,
        distances: &HashMap<String, f32>,
        listener_at: Option<[f32; 2]>,
    ) -> Result<(), PlanError> {
        let Some(recording) = self.recording.take() else {
            return Ok(());
        };
        let mut next = self.saved.clone();
        match &recording.target {
            Target::Quiet => {
                let links = quiet_stats(&recording.samples, distances);
                if links.is_empty() {
                    self.last_error =
                        Some("no line was heard long enough: is csi-view running?".into());
                    return Ok(());
                }
                next.quiet = Some(Quiet {
                    taken_at: unix_now(),
                    listener_at,
                    path_loss: fit_path_loss(&links),
                    links,
                });
            }
            Target::Room { room } => {
                let links: BTreeMap<String, f32> = recording
                    .samples
                    .iter()
                    .map(|(tx, v)| (tx, v.iter().filter_map(|s| s.0).collect::<Vec<_>>()))
                    .filter(|(_, motion)| motion.len() >= MIN_ROOM_SAMPLES)
                    .map(|(tx, motion)| (tx.clone(), mean(motion.into_iter())))
                    .collect();
                let signal: BTreeMap<String, Signal> = recording
                    .samples
                    .iter()
                    .filter(|(_, v)| v.len() >= MIN_ROOM_SAMPLES)
                    .map(|(tx, v)| {
                        let (m, std) = mean_and_std(v.iter().map(|s| s.1));
                        let signal = Signal {
                            mean: m,
                            std,
                            samples: v.len() as u32,
                        };
                        (tx.clone(), signal)
                    })
                    .collect();
                if signal.is_empty() {
                    self.last_error =
                        Some("no line was heard long enough: is csi-view running?".into());
                    return Ok(());
                }
                next.rooms.insert(
                    room.clone(),
                    RoomPrint {
                        taken_at: unix_now(),
                        listener_at,
                        links,
                        signal,
                    },
                );
            }
        }
        self.save(next)
    }

    /// Drops the recording in progress without saving anything.
    pub fn cancel(&mut self) -> Result<(), PlanError> {
        self.recording = None;
        Ok(())
    }

    /// Forgets every calibration and any recording in progress.
    pub fn clear(&mut self) -> Result<(), PlanError> {
        self.recording = None;
        self.last_error = None;
        self.save(Calibration::default())
    }

    /// Forgets the walk recorded in a room that no longer exists.
    pub fn forget_room(&mut self, room: &str) -> Result<(), PlanError> {
        if !self.saved.rooms.contains_key(room) {
            return Ok(());
        }
        let mut next = self.saved.clone();
        next.rooms.remove(room);
        self.save(next)
    }

    fn save(&mut self, next: Calibration) -> Result<(), PlanError> {
        let json = serde_json::to_string_pretty(&next).expect("calibration always serialises");
        write_atomic(&self.path, &json)?;
        self.saved = next;
        Ok(())
    }

    /// What is saved, without the recording in progress.
    pub fn saved(&self) -> &Calibration {
        &self.saved
    }

    pub fn status(&self) -> Status<'_> {
        Status {
            recording: self.recording.as_ref().map(|r| {
                let total = r.target.duration();
                Progress {
                    kind: match r.target {
                        Target::Quiet => "quiet",
                        Target::Room { .. } => "room",
                    },
                    room: match &r.target {
                        Target::Quiet => None,
                        Target::Room { room } => Some(room),
                    },
                    remaining_seconds: total.saturating_sub(r.started.elapsed()).as_secs_f64(),
                    total_seconds: total.as_secs(),
                }
            }),
            last_error: self.last_error.as_deref(),
            saved: &self.saved,
        }
    }
}

fn mean(values: impl Iterator<Item = f32>) -> f32 {
    let (sum, n) = values.fold((0.0, 0u32), |(s, n), v| (s + v, n + 1));
    if n == 0 { 0.0 } else { sum / n as f32 }
}

/// Median of `values` (which it sorts); 0 when empty.
fn median(values: &mut [f32]) -> f32 {
    values.sort_by(f32::total_cmp);
    match values.len() {
        0 => 0.0,
        n if n % 2 == 1 => values[n / 2],
        n => (values[n / 2 - 1] + values[n / 2]) / 2.0,
    }
}

/// Median, and the median absolute deviation scaled to a standard deviation.
fn median_and_spread(mut values: Vec<f32>) -> (f32, f32) {
    let level = median(&mut values);
    let mut deviations: Vec<f32> = values.iter().map(|v| (v - level).abs()).collect();
    (level, median(&mut deviations) * MAD_TO_SIGMA)
}

fn mean_and_std(values: impl Iterator<Item = f32> + Clone) -> (f32, f32) {
    let m = mean(values.clone());
    (m, mean(values.map(|v| (v - m) * (v - m))).sqrt())
}

fn quiet_stats(
    samples: &HashMap<String, Vec<(Option<f32>, f32)>>,
    distances: &HashMap<String, f32>,
) -> BTreeMap<String, QuietStat> {
    samples
        .iter()
        // Only the reports in which the line had a motion measure.
        .map(|(tx, v)| {
            let measured: Vec<(f32, f32)> = v.iter().filter_map(|s| Some((s.0?, s.1))).collect();
            (tx, measured)
        })
        .filter(|(_, v)| v.len() >= MIN_QUIET_SAMPLES)
        .map(|(tx, v)| {
            let (level, spread) = median_and_spread(v.iter().map(|s| s.0).collect());
            let stat = QuietStat {
                level,
                spread,
                samples: v.len() as u32,
                rssi: mean(v.iter().map(|s| s.1)),
                distance: distances.get(tx).copied().filter(|d| *d > 0.0),
            };
            (tx.clone(), stat)
        })
        .collect()
}

/// Least-squares line through (log10 distance, RSSI) of the lines with a known distance.
fn fit_path_loss(links: &BTreeMap<String, QuietStat>) -> Option<PathLoss> {
    let points: Vec<(f32, f32)> = links
        .values()
        // In f64 on purpose: `log10f` is bound to the build machine's newest glibc
        // (2.43 on the Dell) and would not load on the container's Debian 13 (2.41).
        .filter_map(|s| Some((f64::from(s.distance?).log10() as f32, s.rssi)))
        .collect();
    if points.len() < MIN_FIT_POINTS {
        return None;
    }
    let mx = mean(points.iter().map(|p| p.0));
    let my = mean(points.iter().map(|p| p.1));
    let sxx: f32 = points.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    if sxx < 1e-3 {
        return None; // every device at the same distance: no slope to fit
    }
    let sxy: f32 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    // Walls and antennas scatter the points. An exponent outside what buildings show
    // means the fit caught that scatter, not the distance: better no model than a wrong one.
    let exponent = -sxy / sxx / 10.0;
    if !(EXPONENT_RANGE.0..=EXPONENT_RANGE.1).contains(&exponent) {
        return None;
    }
    Some(PathLoss {
        rssi_at_1m: my + 10.0 * exponent * mx,
        exponent,
    })
}

/// Where the calibration is saved: next to the plan.
pub fn path_beside(plan: &Path) -> PathBuf {
    plan.with_file_name("calibration.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::LiveLink;

    fn link(tx: &str, turbulence: Option<f32>, rssi: f32) -> LiveLink {
        LiveLink {
            tx: tx.into(),
            rx: None,
            family: "HT".into(),
            fps: 10.0,
            rssi,
            turbulence,
            variation: None,
            window: None,
            shape: None,
        }
    }

    fn calibrator(name: &str) -> Calibrator {
        let path = std::env::temp_dir().join(format!("radar-calib-{name}-{}", std::process::id()));
        let _ = fs::remove_file(&path);
        Calibrator::load(path).unwrap()
    }

    /// A quiet recording started long enough ago for its reports to count.
    fn past_lead_in() -> Instant {
        Instant::now() - QUIET_LEAD_IN - Duration::from_secs(1)
    }

    const A: &str = "aa:bb:cc:00:00:01";
    const B: &str = "aa:bb:cc:00:00:02";

    #[test]
    fn quiet_recording_gives_level_spread_and_distance() {
        let mut c = calibrator("quiet");
        c.start_at(Target::Quiet, past_lead_in());
        for i in 0..40 {
            let wobble = if i % 2 == 0 { 3.0 } else { 5.0 };
            c.observe(&Report {
                links: vec![
                    link(A, Some(wobble), -50.0),
                    link(A, Some(1.0), -60.0), // weaker link of the same transmitter
                    link(B, None, -80.0),      // too few frames: no measure
                ],
            });
        }
        assert!(!c.is_due());
        let distances = HashMap::from([(A.to_owned(), 4.0)]);
        c.finish(&distances, Some([2.0, 7.5])).unwrap();
        let quiet = c.status().saved.quiet.clone().unwrap();
        let a = &quiet.links[A];
        // Half the reports at 3, half at 5: median 4, every one 1 away from it.
        assert_eq!((a.level, a.spread, a.samples), (4.0, MAD_TO_SIGMA, 40));
        assert_eq!(a.rssi, -55.0, "RSSI weighted by frame rate");
        assert_eq!(a.distance, Some(4.0));
        assert_eq!(quiet.listener_at, Some([2.0, 7.5]));
        assert!(!quiet.links.contains_key(B));
        assert_eq!(quiet.path_loss, None, "one point is not enough for a fit");
        // Saved on disk and read back.
        let again = Calibrator::load(c.path.clone()).unwrap();
        assert_eq!(again.saved, c.saved);
        fs::remove_file(&c.path).unwrap();
    }

    #[test]
    fn a_quiet_recording_shrugs_off_its_first_seconds_and_a_burst_of_motion() {
        let mut c = calibrator("robust");
        c.start(Target::Quiet);
        // Within the lead-in: whoever tapped is still walking away.
        c.observe(&Report {
            links: vec![link(A, Some(14.0), -50.0)],
        });
        c.recording.as_mut().unwrap().started = past_lead_in();
        for i in 0..100 {
            // 8 reports of motion among 100 quiet ones around 4.
            let motion = if i < 8 {
                14.0
            } else {
                3.9 + (i % 3) as f32 * 0.1
            };
            c.observe(&Report {
                links: vec![link(A, Some(motion), -50.0)],
            });
        }
        c.finish(&HashMap::new(), None).unwrap();
        let a = &c.status().saved.quiet.clone().unwrap().links[A];
        assert_eq!(a.samples, 100, "the report in the lead-in is not there");
        assert!((a.level - 4.0).abs() < 0.11, "{a:?}");
        assert!(a.spread < 0.2, "{a:?}");
        fs::remove_file(&c.path).unwrap();
    }

    #[test]
    fn calibration_from_before_the_robust_statistics_still_loads() {
        let old = r#"{"mean":4.0,"std":1.0,"samples":40,"rssi":-55.0,"distance":null}"#;
        let stat: QuietStat = serde_json::from_str(old).unwrap();
        assert_eq!((stat.level, stat.spread), (4.0, 1.0));
        assert!(
            serde_json::to_string(&stat)
                .unwrap()
                .contains("\"level\":4.0")
        );
    }

    #[test]
    fn sparse_links_count_only_without_a_regular_one() {
        let mut c = calibrator("sparse");
        c.start_at(Target::Quiet, past_lead_in());
        let sparse = |tx, motion| LiveLink {
            window: Some(30.0),
            ..link(tx, Some(motion), -85.0)
        };
        for _ in 0..40 {
            c.observe(&Report {
                links: vec![link(A, Some(1.0), -50.0), sparse(A, 9.0), sparse(B, 4.0)],
            });
        }
        c.finish(&HashMap::new(), None).unwrap();
        let quiet = c.status().saved.quiet.clone().unwrap();
        assert_eq!(quiet.links[A].level, 1.0, "the slow side link is ignored");
        assert_eq!(quiet.links[B].level, 4.0, "a slow link is all B has");
        fs::remove_file(&c.path).unwrap();
    }

    #[test]
    fn room_walk_replaces_that_room_only() {
        let mut c = calibrator("room");
        for (room, level) in [("C", 12.0), ("D", 7.0), ("C", 14.0)] {
            c.start(Target::Room { room: room.into() });
            for _ in 0..12 {
                c.observe(&Report {
                    // B is a phone: heard, but with too few frames for a motion measure.
                    links: vec![link(A, Some(level), -50.0), link(B, None, -70.0 - level)],
                });
            }
            c.finish(&HashMap::new(), None).unwrap();
        }
        let rooms = &c.status().saved.rooms;
        assert_eq!(rooms["C"].links[A], 14.0);
        assert_eq!(rooms["D"].links[A], 7.0);
        assert!(
            !rooms["C"].links.contains_key(B),
            "no motion measure for the phone"
        );
        let phone = &rooms["C"].signal[B];
        assert_eq!((phone.mean, phone.std, phone.samples), (-84.0, 0.0, 12));
        assert_eq!(rooms["D"].signal[B].mean, -77.0);
        c.clear().unwrap();
        assert!(c.status().saved.rooms.is_empty());
        fs::remove_file(&c.path).unwrap();
    }

    #[test]
    fn empty_recording_reports_why() {
        let mut c = calibrator("empty");
        c.start_at(Target::Quiet, past_lead_in());
        c.finish(&HashMap::new(), None).unwrap();
        assert!(c.status().last_error.is_some());
        assert!(c.status().saved.quiet.is_none());
        assert!(!c.path.exists(), "nothing saved");
    }

    #[test]
    fn fits_the_distance_model() {
        // rssi = -40 - 30 * log10(d), exactly.
        let links: BTreeMap<String, QuietStat> = [1.0f32, 2.0, 4.0, 8.0]
            .iter()
            .map(|&d| {
                let stat = QuietStat {
                    level: 4.0,
                    spread: 1.0,
                    samples: 100,
                    rssi: -40.0 - 30.0 * f64::from(d).log10() as f32,
                    distance: Some(d),
                };
                (format!("mac{d}"), stat)
            })
            .collect();
        let fit = fit_path_loss(&links).unwrap();
        assert!((fit.exponent - 3.0).abs() < 1e-3, "{fit:?}");
        assert!((fit.rssi_at_1m + 40.0).abs() < 1e-2, "{fit:?}");

        // A far device louder than a near one: no believable model.
        let mut scattered = links.clone();
        for (stat, rssi) in scattered.values_mut().zip([-70.0, -60.0, -65.0, -55.0]) {
            stat.rssi = rssi;
        }
        assert_eq!(fit_path_loss(&scattered), None);
    }

    #[test]
    fn parses_start_requests() {
        let quiet: Target = serde_json::from_str(r#"{"kind":"quiet"}"#).unwrap();
        assert_eq!(quiet, Target::Quiet);
        let room: Target = serde_json::from_str(r#"{"kind":"room","room":"C"}"#).unwrap();
        assert_eq!(room, Target::Room { room: "C".into() });
        assert!(serde_json::from_str::<Target>(r#"{"kind":"room"}"#).is_err());
    }
}
