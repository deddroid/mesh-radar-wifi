//! Where there is motion right now, worked out on the server for Home Assistant.
//!
//! The same rules run in the live page (`static/live.js` and `static/calib.js`), which
//! also serves the public demo without a server. The constants below carry the names
//! they have there; change both together.
//!
//! From the last live report, the plan and the calibration:
//! - every placed, non-mobile device is one line to the listener; it moves when its motion
//!   measure stands above its quiet-house threshold (with a little hysteresis);
//! - the rooms come from the room walks (cosine similarity of the pattern of moving lines)
//!   or, without at least two walks, from a motion map over the plan.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::calib::{Calibration, Quiet, RoomPrint};
use crate::live::LiveLink;
use crate::model::{Device, Kind, LISTENER_PREFIX, Plan};

/// Motion measure without calibration: about 4 with nobody moving, 13 with a person
/// walking across the line (`MOTION_QUIET`, `MOTION_FULL`).
const MOTION_QUIET: f32 = 6.0;
const MOTION_FULL: f32 = 15.0;
/// Quiet-house threshold: mean + this many standard deviations, at least this much above.
const QUIET_SIGMAS: f32 = 3.0;
const QUIET_MARGIN: f32 = 1.5;
/// A moving line stays moving until it is this far below its threshold.
const MOTION_RELEASE: f32 = 0.5;
/// A recording made with the listener further than this from where it is now is not used.
const LISTENER_MOVED_M: f64 = 0.5;
/// Older walks without a listener position belong to the quiet recording they followed.
const PRINT_AFTER_QUIET_S: u64 = 3600;
/// Data older than this is not "now" (`LIVE_STALE_S`).
pub const STALE_SECONDS: f64 = 10.0;
/// Motion map cells, reach of a body around a line and weight of "no line here".
const HEAT_CELL_M: f64 = 0.25;
const HEAT_REACH_M: f64 = 0.4;
const HEAT_FLOOR: f64 = 0.3;
/// Naming rooms: the best needs `min`, a second one at least `share` of the best.
const MAP_RULE: Rule = Rule {
    min: 0.2,
    share: 0.6,
};
const PRINTS_RULE: Rule = Rule {
    min: 0.6,
    share: 0.92,
};
/// At most this many rooms are named at once.
const MAX_ROOMS: usize = 2;

struct Rule {
    min: f64,
    share: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    /// From the room walks.
    Prints,
    /// From the geometry of the lines.
    Map,
}

/// What the house looks like right now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estimate {
    /// A report arrived within [`STALE_SECONDS`] and the listener is on the plan.
    pub fresh: bool,
    /// Ids of the devices whose line is moving.
    pub moving: Vec<String>,
    /// Strongest motion of any line, 0–1 (0 at the threshold, 1 a person walking).
    pub level: f32,
    /// Ids of the rooms where the motion probably is, best first; empty when nothing can
    /// be said.
    pub rooms: Vec<String>,
    pub method: Option<Method>,
}

impl Estimate {
    pub fn any_motion(&self) -> bool {
        !self.moving.is_empty()
    }
}

/// The parts of the calibration recorded where the listener is now.
pub struct Valid<'a> {
    pub quiet: Option<&'a Quiet>,
    pub prints: BTreeMap<&'a str, &'a RoomPrint>,
}

impl<'a> Valid<'a> {
    pub fn new(plan: &Plan, calibration: &'a Calibration) -> Self {
        let spot = plan.listener_position();
        let quiet = calibration
            .quiet
            .as_ref()
            .filter(|q| quiet_valid(plan, spot, q));
        let prints = calibration
            .rooms
            .iter()
            .filter(|(_, p)| print_valid(spot, quiet, p))
            .map(|(id, p)| (id.as_str(), p))
            .collect();
        Self { quiet, prints }
    }

    /// Motion value above which a line counts as moving: the highest among `macs`.
    fn threshold<'m>(&self, macs: impl IntoIterator<Item = &'m str>) -> f32 {
        let Some(quiet) = self.quiet else {
            return MOTION_QUIET;
        };
        macs.into_iter()
            .filter_map(|mac| quiet.links.get(mac))
            .map(|s| s.level + (QUIET_SIGMAS * s.spread).max(QUIET_MARGIN))
            .reduce(f32::max)
            .unwrap_or(MOTION_QUIET)
    }

    /// Devices (by id, or MAC when not on the plan) whose line rose above its threshold
    /// during the walk in `room`; carried phones do not count.
    pub fn reacting_lines(&self, plan: &Plan, room: &str) -> usize {
        let Some(print) = self.prints.get(room) else {
            return 0;
        };
        let by_mac = devices_by_mac(plan);
        let mut reacting = HashSet::new();
        for (mac, motion) in &print.links {
            let device = by_mac.get(mac.as_str());
            if device.is_some_and(|d| d.kind == Kind::Mobile) {
                continue;
            }
            if *motion > self.threshold([mac.as_str()]) {
                reacting.insert(device.map_or(mac.as_str(), |d| d.id.as_str()));
            }
        }
        reacting.len()
    }
}

fn near(a: (f64, f64), b: [f32; 2]) -> bool {
    (a.0 - f64::from(b[0])).hypot(a.1 - f64::from(b[1])) <= LISTENER_MOVED_M
}

fn quiet_valid(plan: &Plan, spot: Option<(f64, f64)>, quiet: &Quiet) -> bool {
    let Some(spot) = spot else {
        return false;
    };
    if let Some(at) = quiet.listener_at {
        return near(spot, at);
    }
    // Recordings older than `listener_at`: compare the distances saved then with the plan.
    let mut shifts: Vec<f64> = Vec::new();
    for d in &plan.devices {
        let (Some(x), Some(y)) = (d.x, d.y) else {
            continue;
        };
        for mac in &d.macs {
            if let Some(was) = quiet.links.get(mac).and_then(|s| s.distance) {
                shifts.push(((x - spot.0).hypot(y - spot.1) - f64::from(was)).abs());
            }
        }
    }
    shifts.sort_by(f64::total_cmp);
    shifts
        .get(shifts.len() / 2)
        .is_none_or(|median| *median <= LISTENER_MOVED_M)
}

fn print_valid(spot: Option<(f64, f64)>, quiet: Option<&Quiet>, print: &RoomPrint) -> bool {
    if let Some(at) = print.listener_at {
        return spot.is_some_and(|s| near(s, at));
    }
    quiet.is_some_and(|q| {
        q.listener_at.is_none() && print.taken_at + PRINT_AFTER_QUIET_S >= q.taken_at
    })
}

/// 0 at the threshold, 1 a full "person walking" step above it.
fn motion_level(motion: f32, threshold: f32) -> f32 {
    ((motion - threshold) / (MOTION_FULL - MOTION_QUIET)).clamp(0.0, 1.0)
}

fn is_listener(d: &Device) -> bool {
    d.id.starts_with(LISTENER_PREFIX)
}

fn devices_by_mac(plan: &Plan) -> HashMap<&str, &Device> {
    plan.devices
        .iter()
        .flat_map(|d| d.macs.iter().map(move |m| (m.as_str(), d)))
        .collect()
}

/// One placed, non-mobile device heard with a motion measure: a line that says something.
struct Line<'a> {
    device: &'a Device,
    level: f32,
    /// How far the line stands above its threshold (negative below).
    stands_out: f32,
    /// Device and listener positions and their distance, when both are placed.
    ends: Option<((f64, f64), f64)>,
}

/// Keeps which lines were moving at the last report, for the hysteresis.
#[derive(Debug, Default)]
pub struct Presence {
    moving: HashSet<String>,
}

impl Presence {
    /// Works out the motion from the last report (`None` when none arrived yet) and its age.
    pub fn estimate(
        &mut self,
        plan: &Plan,
        calibration: &Calibration,
        report: Option<(f64, &[LiveLink])>,
    ) -> Estimate {
        let listener = plan.listener_position();
        let links = match report {
            Some((age, links)) if age <= STALE_SECONDS && listener.is_some() => links,
            _ => {
                self.moving.clear();
                return Estimate::default();
            }
        };
        let valid = Valid::new(plan, calibration);
        let lines = lines(plan, &valid, links, listener);
        let moving: Vec<String> = lines
            .iter()
            .filter(|l| {
                let release = if self.moving.contains(&l.device.id) {
                    -MOTION_RELEASE
                } else {
                    0.0
                };
                l.stands_out >= release
            })
            .map(|l| l.device.id.clone())
            .collect();
        self.moving = moving.iter().cloned().collect();
        let level = lines.iter().map(|l| l.level).fold(0.0, f32::max);
        let (rooms, method) = if moving.is_empty() {
            (Vec::new(), None)
        } else {
            locate(plan, &valid, &lines, listener)
        };
        Estimate {
            fresh: true,
            moving,
            level,
            rooms,
            method,
        }
    }
}

fn lines<'a>(
    plan: &'a Plan,
    valid: &Valid,
    links: &[LiveLink],
    listener: Option<(f64, f64)>,
) -> Vec<Line<'a>> {
    let mut out = Vec::new();
    for device in &plan.devices {
        if is_listener(device) || device.kind == Kind::Mobile {
            continue;
        }
        let measured: Vec<&LiveLink> = links
            .iter()
            .filter(|l| l.turbulence.is_some() && device.macs.contains(&l.tx))
            .collect();
        // Lines heard only now and then count only when there is nothing else: they are
        // slower and noisier (`Calibrator::record` does the same).
        let prompt: Vec<&LiveLink> = measured
            .iter()
            .copied()
            .filter(|l| !l.is_sparse())
            .collect();
        let judged = if prompt.is_empty() { measured } else { prompt };
        if judged.is_empty() {
            continue;
        }
        let mut level = 0.0_f32;
        let mut stands_out = f32::NEG_INFINITY;
        for link in judged {
            let motion = link.turbulence.unwrap_or(0.0);
            let threshold = valid.threshold([link.tx.as_str()]);
            level = level.max(motion_level(motion, threshold));
            stands_out = stands_out.max(motion - threshold);
        }
        let ends = match (device.x, device.y, listener) {
            (Some(x), Some(y), Some(l)) => Some(((x, y), (x - l.0).hypot(y - l.1))),
            _ => None,
        };
        out.push(Line {
            device,
            level,
            stands_out,
            ends,
        });
    }
    out
}

/// Where the motion probably is: by the room walks when there are any, otherwise by the
/// geometry of the lines.
fn locate(
    plan: &Plan,
    valid: &Valid,
    lines: &[Line],
    listener: Option<(f64, f64)>,
) -> (Vec<String>, Option<Method>) {
    if let Some(ranked) = match_prints(plan, valid, lines)
        && let Some(rooms) = pick(&ranked, &PRINTS_RULE)
    {
        return (rooms, Some(Method::Prints));
    }
    match listener
        .and_then(|l| map_scores(plan, lines, l))
        .and_then(|ranked| pick(&ranked, &MAP_RULE))
    {
        Some(rooms) => (rooms, Some(Method::Map)),
        None => (Vec::new(), None),
    }
}

/// `ranked` is sorted best first.
fn pick(ranked: &[(String, f64)], rule: &Rule) -> Option<Vec<String>> {
    let best = ranked.first()?.1;
    if best < rule.min {
        return None;
    }
    Some(
        ranked
            .iter()
            .filter(|(_, score)| *score >= rule.share * best)
            .take(MAX_ROOMS)
            .map(|(id, _)| id.clone())
            .collect(),
    )
}

fn sort_ranked(ranked: &mut [(String, f64)]) {
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
}

/// Rooms ranked by how much the current pattern of moving lines resembles each room's walk
/// (cosine similarity). `None` without at least two walks.
fn match_prints(plan: &Plan, valid: &Valid, lines: &[Line]) -> Option<Vec<(String, f64)>> {
    if valid.prints.len() < 2 {
        return None;
    }
    let now: HashMap<&str, f64> = lines
        .iter()
        .map(|l| (l.device.id.as_str(), f64::from(l.level)))
        .collect();
    let now_norm = now.values().map(|v| v * v).sum::<f64>().sqrt();
    if now_norm == 0.0 {
        return None;
    }
    let by_mac = devices_by_mac(plan);
    let mut ranked: Vec<(String, f64)> = plan
        .rooms
        .iter()
        .filter_map(|room| {
            let print_links = &valid.prints.get(room.id.as_str())?.links;
            let mut print: HashMap<&str, f64> = HashMap::new();
            for (mac, motion) in print_links {
                let key = by_mac.get(mac.as_str()).map_or(mac.as_str(), |d| &d.id);
                if !now.contains_key(key) {
                    continue;
                }
                let level = f64::from(motion_level(*motion, valid.threshold([mac.as_str()])));
                let slot = print.entry(key).or_insert(0.0);
                *slot = slot.max(level);
            }
            let dot: f64 = now
                .iter()
                .map(|(key, level)| level * print.get(key).copied().unwrap_or(0.0))
                .sum();
            let print_norm = print.values().map(|v| v * v).sum::<f64>().sqrt();
            let score = if print_norm > 0.0 {
                dot / (now_norm * print_norm)
            } else {
                0.0
            };
            Some((room.id.clone(), score))
        })
        .collect();
    sort_ranked(&mut ranked);
    Some(ranked)
}

fn in_polygon(x: f64, y: f64, polygon: &[[f64; 2]]) -> bool {
    let mut inside = false;
    let mut j = polygon.len().wrapping_sub(1);
    for (i, &[xi, yi]) in polygon.iter().enumerate() {
        let [xj, yj] = polygon[j];
        if (yi > y) != (yj > y) && x < (xj - xi) * (y - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Rooms ranked by the mean motion score of their cells: every cell collects the motion of
/// the lines passing near it, quiet ones included, so a quiet line clears what it crosses.
fn map_scores(plan: &Plan, lines: &[Line], listener: (f64, f64)) -> Option<Vec<(String, f64)>> {
    let placed: Vec<(&Line, (f64, f64), f64)> = lines
        .iter()
        .filter_map(|l| l.ends.map(|(at, real)| (l, at, real)))
        .collect();
    let corners = plan.rooms.iter().flat_map(|r| r.polygon.iter());
    let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
    for [x, y] in corners {
        (x0, y0, x1, y1) = (x0.min(*x), y0.min(*y), x1.max(*x), y1.max(*y));
    }
    if placed.is_empty() || x0 > x1 {
        return None;
    }
    let cols = ((x1 - x0) / HEAT_CELL_M).ceil() as usize;
    let rows = ((y1 - y0) / HEAT_CELL_M).ceil() as usize;
    let mut sums = vec![(0.0_f64, 0_u32); plan.rooms.len()];
    for r in 0..rows {
        let y = y0 + (r as f64 + 0.5) * HEAT_CELL_M;
        for c in 0..cols {
            let x = x0 + (c as f64 + 0.5) * HEAT_CELL_M;
            let Some(room) = plan
                .rooms
                .iter()
                .position(|room| room.polygon.len() >= 3 && in_polygon(x, y, &room.polygon))
            else {
                continue;
            };
            let to_listener = (x - listener.0).hypot(y - listener.1);
            let mut weighted = 0.0;
            let mut weight = HEAT_FLOOR;
            for (line, (dx, dy), real) in &placed {
                let extra = (x - dx).hypot(y - dy) + to_listener - real;
                let w = (-extra / HEAT_REACH_M).exp();
                weighted += w * f64::from(line.level);
                weight += w;
            }
            sums[room].0 += weighted / weight;
            sums[room].1 += 1;
        }
    }
    let mut ranked: Vec<(String, f64)> = plan
        .rooms
        .iter()
        .zip(sums)
        .map(|(room, (sum, n))| {
            (
                room.id.clone(),
                if n > 0 { sum / f64::from(n) } else { 0.0 },
            )
        })
        .collect();
    sort_ranked(&mut ranked);
    Some(ranked)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calib::QuietStat;
    use crate::model::Room;

    fn device(id: &str, mac: &str, kind: Kind, at: Option<(f64, f64)>) -> Device {
        Device {
            id: id.into(),
            name: id.into(),
            short: String::new(),
            kind,
            macs: vec![mac.into()],
            x: at.map(|a| a.0),
            y: at.map(|a| a.1),
            notes: String::new(),
        }
    }

    fn room(id: &str, x0: f64, x1: f64) -> Room {
        Room {
            id: id.into(),
            name: id.into(),
            x: x0,
            y: 0.0,
            polygon: vec![[x0, 1.5], [x1, 1.5], [x1, 2.5], [x0, 2.5]],
        }
    }

    /// Two narrow rooms side by side (A: 0–4 m, B: 4–8 m, both 1 m deep), so the lines
    /// cover them; the listener at A's left wall, one device at the far side of each room.
    fn plan() -> Plan {
        Plan {
            rooms: vec![room("A", 0.0, 4.0), room("B", 4.0, 8.0)],
            devices: vec![
                device(
                    "listener",
                    "00:00:5e:00:53:00",
                    Kind::Movable,
                    Some((0.2, 2.0)),
                ),
                device(
                    "plug-a",
                    "00:00:5e:00:53:0a",
                    Kind::Movable,
                    Some((3.5, 2.0)),
                ),
                device("tv-b", "00:00:5e:00:53:0b", Kind::Fixed, Some((7.5, 2.0))),
                device("phone", "00:00:5e:00:53:0c", Kind::Mobile, None),
            ],
            ..Plan::default()
        }
    }

    fn link(tx: &str, turbulence: f32) -> LiveLink {
        LiveLink {
            tx: tx.into(),
            rx: None,
            family: "HT".into(),
            fps: 20.0,
            rssi: -50.0,
            turbulence: Some(turbulence),
            variation: None,
            window: None,
            shape: None,
        }
    }

    fn quiet(listener_at: [f32; 2]) -> Quiet {
        let stat = |level| QuietStat {
            level,
            spread: 0.5,
            samples: 100,
            rssi: -50.0,
            distance: None,
        };
        Quiet {
            taken_at: 1000,
            listener_at: Some(listener_at),
            links: [
                ("00:00:5e:00:53:0a".to_owned(), stat(3.0)),
                ("00:00:5e:00:53:0b".to_owned(), stat(4.0)),
            ]
            .into(),
            path_loss: None,
        }
    }

    #[test]
    fn nothing_without_fresh_data() {
        let mut presence = Presence::default();
        let plan = plan();
        let cal = Calibration::default();
        assert_eq!(presence.estimate(&plan, &cal, None), Estimate::default());
        let links = [link("00:00:5e:00:53:0a", 20.0)];
        let stale = presence.estimate(&plan, &cal, Some((STALE_SECONDS + 1.0, &links)));
        assert!(!stale.fresh && !stale.any_motion());
    }

    #[test]
    fn quiet_house_has_no_motion() {
        let mut presence = Presence::default();
        let links = [
            link("00:00:5e:00:53:0a", 3.0),
            link("00:00:5e:00:53:0b", 4.0),
        ];
        let e = presence.estimate(&plan(), &Calibration::default(), Some((0.5, &links)));
        assert!(e.fresh);
        assert!(e.moving.is_empty() && e.rooms.is_empty() && e.method.is_none());
        assert_eq!(e.level, 0.0);
    }

    #[test]
    fn the_map_names_the_room_of_the_moving_line() {
        let mut presence = Presence::default();
        // Room A's line moves, room B's (which runs through A too) stays quiet.
        let links = [
            link("00:00:5e:00:53:0a", 15.0),
            link("00:00:5e:00:53:0b", 4.0),
        ];
        let e = presence.estimate(&plan(), &Calibration::default(), Some((0.5, &links)));
        assert_eq!(e.moving, ["plug-a"]);
        assert_eq!(e.level, 1.0);
        assert_eq!(e.rooms, ["A"]);
        assert_eq!(e.method, Some(Method::Map));
    }

    #[test]
    fn phones_and_unknown_devices_are_not_evidence() {
        let mut presence = Presence::default();
        let links = [
            link("00:00:5e:00:53:0c", 30.0),
            link("00:00:5e:00:53:99", 30.0),
        ];
        let e = presence.estimate(&plan(), &Calibration::default(), Some((0.5, &links)));
        assert!(!e.any_motion());
    }

    #[test]
    fn a_moving_line_is_released_only_below_the_margin() {
        let mut presence = Presence::default();
        let plan = plan();
        let cal = Calibration::default();
        let at = |m| [link("00:00:5e:00:53:0a", m)];
        assert!(
            presence
                .estimate(&plan, &cal, Some((0.5, &at(6.0))))
                .any_motion()
        );
        // Just under the threshold (6): still moving.
        assert!(
            presence
                .estimate(&plan, &cal, Some((0.5, &at(5.7))))
                .any_motion()
        );
        assert!(
            !presence
                .estimate(&plan, &cal, Some((0.5, &at(5.4))))
                .any_motion()
        );
        // Not moving before: just under is quiet.
        assert!(
            !presence
                .estimate(&plan, &cal, Some((0.5, &at(5.7))))
                .any_motion()
        );
    }

    #[test]
    fn the_quiet_house_sets_each_line_threshold() {
        let plan = plan();
        let cal = Calibration {
            quiet: Some(quiet([0.2, 2.0])),
            ..Calibration::default()
        };
        let valid = Valid::new(&plan, &cal);
        assert!(valid.quiet.is_some());
        // 3 + max(3 × 0.5, 1.5) = 4.5; an unknown line keeps the generic threshold.
        assert_eq!(valid.threshold(["00:00:5e:00:53:0a"]), 4.5);
        assert_eq!(valid.threshold(["00:00:5e:00:53:99"]), MOTION_QUIET);
        let mut presence = Presence::default();
        let links = [link("00:00:5e:00:53:0a", 5.0)];
        assert!(
            presence
                .estimate(&plan, &cal, Some((0.5, &links)))
                .any_motion()
        );
    }

    #[test]
    fn a_calibration_from_elsewhere_is_ignored() {
        let plan = plan();
        let cal = Calibration {
            quiet: Some(quiet([5.0, 2.0])),
            ..Calibration::default()
        };
        assert!(Valid::new(&plan, &cal).quiet.is_none());
    }

    #[test]
    fn the_walks_name_the_room() {
        let plan = plan();
        let walk = |a: f32, b: f32| RoomPrint {
            taken_at: 1100,
            listener_at: Some([0.2, 2.0]),
            links: [
                ("00:00:5e:00:53:0a".to_owned(), a),
                ("00:00:5e:00:53:0b".to_owned(), b),
            ]
            .into(),
            signal: BTreeMap::new(),
        };
        let cal = Calibration {
            quiet: Some(quiet([0.2, 2.0])),
            // Walking in A moves both lines (B's crosses A); walking in B only B's.
            rooms: [
                ("A".to_owned(), walk(14.0, 14.0)),
                ("B".to_owned(), walk(4.0, 14.0)),
            ]
            .into(),
        };
        let valid = Valid::new(&plan, &cal);
        assert_eq!(valid.reacting_lines(&plan, "A"), 2);
        assert_eq!(valid.reacting_lines(&plan, "B"), 1);
        let mut presence = Presence::default();
        let links = [
            link("00:00:5e:00:53:0a", 4.0),
            link("00:00:5e:00:53:0b", 14.0),
        ];
        let e = presence.estimate(&plan, &cal, Some((0.5, &links)));
        assert_eq!(e.rooms, ["B"]);
        assert_eq!(e.method, Some(Method::Prints));
    }
}
