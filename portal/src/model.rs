//! The saved house plan: rooms, devices and their positions in metres.
//!
//! Coordinates are in metres from the plan origin (top-left of the building outline,
//! x to the right, y down), as described in the portal's README.

use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

use csi_view::mac::Mac;
use serde::{Deserialize, Serialize};

/// Largest coordinate accepted, in metres: the sheet of the drawing is about 17 × 13 m.
const MAX_COORD_M: f64 = 50.0;
/// Corners of a room outline: a triangle at least, and far more than any real room has.
const ROOM_CORNERS: std::ops::RangeInclusive<usize> = 3..=40;
const ROOM_NAME_MAX: usize = 40;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Plan {
    pub rooms: Vec<Room>,
    pub devices: Vec<Device>,
    /// Addresses the user chose to hide from discovery (other PCs, servers…).
    #[serde(default)]
    pub ignored_macs: Vec<String>,
    /// Whether `csi-view` may make quiet devices transmit (see `stimulus_targets`).
    #[serde(default = "enabled")]
    pub stimulate: bool,
    /// Whether the pages show the scanned drawing behind the rooms. Off, the rooms drawn by
    /// the user are the whole plan.
    #[serde(default = "enabled")]
    pub drawing: bool,
}

fn enabled() -> bool {
    true
}

/// Id prefix of the listeners: they hear, they are not heard.
pub const LISTENER_PREFIX: &str = "listener";

/// Writes to a temporary file and renames it, so a crash never leaves half a file.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), PlanError> {
    let write_err = |source| PlanError::Write {
        path: path.display().to_string(),
        source,
    };
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let mut file = fs::File::create(&tmp).map_err(write_err)?;
    file.write_all(text.as_bytes()).map_err(write_err)?;
    // On disk before it takes the old file's place: renamed first, a power cut could
    // leave the new name pointing at an empty file.
    file.sync_all().map_err(write_err)?;
    fs::rename(&tmp, path).map_err(write_err)
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Room {
    /// Short label of the room: the letter printed on the plan (A–F), or any 1–4 letters
    /// and digits for a room added by the user.
    pub id: String,
    /// What the room is used for; empty until the user names it.
    pub name: String,
    /// Label position, metres.
    pub x: f64,
    pub y: f64,
    /// Outline in metres, corner after corner; used to name the rooms a link crosses.
    #[serde(default)]
    pub polygon: Vec<[f64; 2]>,
}

impl Room {
    fn validate(&self) -> Result<(), PlanError> {
        let bad = |msg: String| Err(PlanError::Invalid(msg));
        if !(1..=4).contains(&self.id.len()) || !self.id.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            return bad(format!("room id {:?}: use 1–4 letters or digits", self.id));
        }
        if self.name.chars().count() > ROOM_NAME_MAX {
            return bad(format!("room name longer than {ROOM_NAME_MAX} characters"));
        }
        if !ROOM_CORNERS.contains(&self.polygon.len()) {
            return bad(format!(
                "a room needs {} to {} corners",
                ROOM_CORNERS.start(),
                ROOM_CORNERS.end()
            ));
        }
        let label = [self.x, self.y];
        if !self
            .polygon
            .iter()
            .chain([&label])
            .flatten()
            .all(|v| in_range(*v))
        {
            return bad("room coordinates must be between 0 and 50 m".into());
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Never moves: router, cameras, appliances, thermostat.
    Fixed,
    /// Stays put but may be moved one day: smart plugs, power strips, the USB listener.
    Movable,
    /// Moves all the time: phones, laptops. No position on the plan.
    Mobile,
    /// Not installed yet (e.g. a listener in a wall box).
    Planned,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Device {
    /// Stable key: lowercase letters, digits and dashes.
    pub id: String,
    pub name: String,
    /// Up to 8 characters, as on the listener's display.
    #[serde(default)]
    pub short: String,
    pub kind: Kind,
    /// Every Wi-Fi address of the device (the router has one per SSID).
    #[serde(default)]
    pub macs: Vec<String>,
    /// Position in metres; `None` while not placed.
    #[serde(default)]
    pub x: Option<f64>,
    #[serde(default)]
    pub y: Option<f64>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, thiserror::Error)]
pub enum PlanError {
    #[error("cannot read {path}: {source}")]
    Read { path: String, source: io::Error },
    #[error("cannot write {path}: {source}")]
    Write { path: String, source: io::Error },
    #[error("{path} is not a valid plan: {source}")]
    Parse {
        path: String,
        source: serde_json::Error,
    },
    #[error("{0}")]
    Invalid(String),
}

impl Plan {
    pub fn load(path: &Path) -> Result<Self, PlanError> {
        let text = fs::read_to_string(path).map_err(|source| PlanError::Read {
            path: path.display().to_string(),
            source,
        })?;
        serde_json::from_str(&text).map_err(|source| PlanError::Parse {
            path: path.display().to_string(),
            source,
        })
    }

    pub fn save(&self, path: &Path) -> Result<(), PlanError> {
        let json = serde_json::to_string_pretty(self).expect("plan always serialises");
        write_atomic(path, &json)
    }

    /// Devices placed on the plan, neither mobile nor listeners.
    fn placed_devices(&self) -> impl Iterator<Item = (&Device, f64, f64)> {
        self.devices
            .iter()
            .filter(|d| d.kind != Kind::Mobile && !d.id.starts_with(LISTENER_PREFIX))
            .filter_map(|d| Some((d, d.x?, d.y?)))
    }

    /// MACs `csi-view` should make transmit, or none when the user turned stimulation
    /// off: every placed device (their lines show motion) and every mobile one (a phone's
    /// signal strength tells which room it is in).
    pub fn stimulus_targets(&self) -> Vec<&str> {
        if !self.stimulate {
            return Vec::new();
        }
        let mobile = self.devices.iter().filter(|d| d.kind == Kind::Mobile);
        self.placed_devices()
            .map(|(d, _, _)| d)
            .chain(mobile)
            .flat_map(|d| d.macs.iter().map(String::as_str))
            .collect()
    }

    /// Where the (first placed) listener is on the plan, metres.
    pub fn listener_position(&self) -> Option<(f64, f64)> {
        self.devices
            .iter()
            .filter(|d| d.id.starts_with(LISTENER_PREFIX))
            .find_map(|d| Some((d.x?, d.y?)))
    }

    /// Distance in metres from each placed device (by MAC) to the placed listener.
    pub fn listener_distances(&self) -> HashMap<String, f32> {
        let Some((lx, ly)) = self.listener_position() else {
            return HashMap::new();
        };
        self.placed_devices()
            .flat_map(|(d, x, y)| {
                let distance = (x - lx).hypot(y - ly) as f32;
                d.macs.iter().map(move |m| (m.clone(), distance))
            })
            .collect()
    }

    /// Lowercase MACs of every device and of the ignore list.
    pub fn known_macs(&self) -> impl Iterator<Item = Mac> + '_ {
        self.devices
            .iter()
            .flat_map(|d| d.macs.iter())
            .chain(self.ignored_macs.iter())
            .filter_map(|m| m.parse().ok())
    }

    /// Inserts or replaces the device with the same id.
    pub fn upsert_device(&mut self, device: Device) -> Result<(), PlanError> {
        device.validate()?;
        if let Some(other) = self
            .devices
            .iter()
            .find(|d| d.id != device.id && d.macs.iter().any(|m| device.macs.contains(m)))
        {
            return Err(PlanError::Invalid(format!(
                "a MAC address already belongs to \"{}\"",
                other.name
            )));
        }
        match self.devices.iter_mut().find(|d| d.id == device.id) {
            Some(slot) => *slot = device,
            None => self.devices.push(device),
        }
        Ok(())
    }

    pub fn remove_device(&mut self, id: &str) -> bool {
        let before = self.devices.len();
        self.devices.retain(|d| d.id != id);
        self.devices.len() != before
    }

    /// Inserts the room or replaces the one with the same id (name and outline).
    pub fn upsert_room(&mut self, mut room: Room) -> Result<(), PlanError> {
        room.name = room.name.trim().to_owned();
        room.validate()?;
        match self.rooms.iter_mut().find(|r| r.id == room.id) {
            Some(slot) => *slot = room,
            None => self.rooms.push(room),
        }
        Ok(())
    }

    pub fn remove_room(&mut self, id: &str) -> bool {
        let before = self.rooms.len();
        self.rooms.retain(|r| r.id != id);
        self.rooms.len() != before
    }

    pub fn ignore_mac(&mut self, mac: &str) -> Result<(), PlanError> {
        let mac: Mac = mac
            .parse()
            .map_err(|_| PlanError::Invalid(format!("invalid MAC {mac:?}")))?;
        let mac = mac.to_string();
        if !self.ignored_macs.contains(&mac) {
            self.ignored_macs.push(mac);
        }
        Ok(())
    }
}

impl Device {
    /// Checks the fields and normalises MACs to lowercase.
    fn validate(&self) -> Result<(), PlanError> {
        let bad = |msg: String| Err(PlanError::Invalid(msg));
        if !is_valid_id(&self.id) {
            return bad(format!(
                "id {:?}: use 1–40 lowercase letters, digits or dashes",
                self.id
            ));
        }
        if self.name.trim().is_empty() || self.name.chars().count() > 60 {
            return bad("name must be 1–60 characters".into());
        }
        if self.short.chars().count() > csi_view::names::SHORT_NAME_MAX {
            return bad(format!(
                "short name longer than {} characters",
                csi_view::names::SHORT_NAME_MAX
            ));
        }
        for mac in &self.macs {
            match mac.parse::<Mac>() {
                Ok(parsed) if parsed.to_string() == *mac => {}
                _ => return bad(format!("invalid MAC {mac:?} (use aa:bb:cc:dd:ee:ff)")),
            }
        }
        match (self.x, self.y) {
            (None, None) => {}
            (Some(x), Some(y)) if in_range(x) && in_range(y) => {}
            _ => return bad("position must have both x and y between 0 and 50 m".into()),
        }
        Ok(())
    }
}

fn in_range(v: f64) -> bool {
    v.is_finite() && (0.0..=MAX_COORD_M).contains(&v)
}

pub fn is_valid_id(id: &str) -> bool {
    (1..=40).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn device(id: &str, mac: &str) -> Device {
        Device {
            id: id.into(),
            name: "Plug".into(),
            short: "plug".into(),
            kind: Kind::Movable,
            macs: vec![mac.into()],
            x: Some(1.0),
            y: Some(2.0),
            notes: String::new(),
        }
    }

    #[test]
    fn upsert_replaces_same_id() {
        let mut plan = Plan::default();
        plan.upsert_device(device("a", "aa:bb:cc:dd:ee:01"))
            .unwrap();
        let mut moved = device("a", "aa:bb:cc:dd:ee:01");
        moved.x = Some(3.0);
        plan.upsert_device(moved).unwrap();
        assert_eq!(plan.devices.len(), 1);
        assert_eq!(plan.devices[0].x, Some(3.0));
    }

    #[test]
    fn rejects_mac_owned_by_another_device() {
        let mut plan = Plan::default();
        plan.upsert_device(device("a", "aa:bb:cc:dd:ee:01"))
            .unwrap();
        assert!(
            plan.upsert_device(device("b", "aa:bb:cc:dd:ee:01"))
                .is_err()
        );
    }

    #[test]
    fn rejects_bad_fields() {
        let mut plan = Plan::default();
        assert!(
            plan.upsert_device(device("Bad Id", "aa:bb:cc:dd:ee:01"))
                .is_err()
        );
        assert!(
            plan.upsert_device(device("a", "AA:BB:CC:DD:EE:01"))
                .is_err()
        );
        let mut half = device("a", "aa:bb:cc:dd:ee:01");
        half.y = None;
        assert!(plan.upsert_device(half).is_err());
        let mut far = device("a", "aa:bb:cc:dd:ee:01");
        far.x = Some(f64::NAN);
        assert!(plan.upsert_device(far).is_err());
    }

    #[test]
    fn stimulus_and_distances_use_placed_devices_only() {
        let mut plan = Plan {
            stimulate: true,
            ..Plan::default()
        };
        plan.upsert_device(device("plug", "aa:bb:cc:dd:ee:01"))
            .unwrap();
        let mut unplaced = device("tv", "aa:bb:cc:dd:ee:02");
        (unplaced.x, unplaced.y) = (None, None);
        plan.upsert_device(unplaced).unwrap();
        let mut phone = device("phone", "aa:bb:cc:dd:ee:03");
        phone.kind = Kind::Mobile;
        plan.upsert_device(phone).unwrap();
        let mut listener = device("listener", "aa:bb:cc:dd:ee:04");
        (listener.x, listener.y) = (Some(4.0), Some(6.0));
        plan.upsert_device(listener).unwrap();

        assert_eq!(
            plan.stimulus_targets(),
            vec!["aa:bb:cc:dd:ee:01", "aa:bb:cc:dd:ee:03"],
            "the placed plug and the phone; not the unplaced TV, not the listener"
        );
        let distances = plan.listener_distances();
        assert_eq!(plan.listener_position(), Some((4.0, 6.0)));
        assert_eq!(distances.len(), 1);
        assert_eq!(distances["aa:bb:cc:dd:ee:01"], 5.0, "from (1,2) to (4,6)");
        plan.stimulate = false;
        assert!(plan.stimulus_targets().is_empty());
        let old: Plan = serde_json::from_str(r#"{"rooms":[],"devices":[]}"#).unwrap();
        assert!(old.stimulate, "plans saved before the switch default to on");
        assert!(
            old.drawing,
            "plans saved before the switch show the drawing"
        );
    }

    #[test]
    fn rooms_are_added_replaced_and_removed() {
        let room = |id: &str, corners: usize| Room {
            id: id.into(),
            name: " Hall ".into(),
            x: 1.0,
            y: 1.0,
            polygon: (0..corners).map(|i| [i as f64, (i * i) as f64]).collect(),
        };
        let mut plan = Plan::default();
        plan.upsert_room(room("G", 4)).unwrap();
        assert_eq!(plan.rooms[0].name, "Hall", "names are trimmed");
        plan.upsert_room(room("G", 5)).unwrap();
        assert_eq!(plan.rooms.len(), 1, "same id: replaced");
        assert_eq!(plan.rooms[0].polygon.len(), 5);

        assert!(plan.upsert_room(room("G", 2)).is_err(), "two corners");
        assert!(plan.upsert_room(room("", 4)).is_err(), "empty id");
        assert!(plan.upsert_room(room("a/b", 4)).is_err(), "id with a slash");
        let mut far = room("H", 4);
        far.polygon[0] = [51.0, 0.0];
        assert!(plan.upsert_room(far).is_err(), "outside the plan");
        let mut nan = room("H", 4);
        nan.x = f64::NAN;
        assert!(plan.upsert_room(nan).is_err(), "label without a position");

        assert!(plan.remove_room("G"));
        assert!(!plan.remove_room("G"), "already gone");
    }

    #[test]
    fn seed_file_is_valid() {
        let plan: Plan = serde_json::from_str(include_str!("../seed/plan.json")).unwrap();
        let mut check = Plan::default();
        for d in plan.devices {
            check.upsert_device(d).unwrap();
        }
    }
}
