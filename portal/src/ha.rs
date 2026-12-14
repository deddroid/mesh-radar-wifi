//! Home Assistant over MQTT: discovery messages that create a "Radar-Wifi" device with its
//! entities, and their states.
//!
//! Topics, all retained:
//! - `radar-wifi/portal`: "online" while the portal is connected (the broker turns it into
//!   "offline" when the portal vanishes);
//! - `radar-wifi/data`: "online" while `csi-view` reports are fresh. Motion entities need
//!   both, so Home Assistant shows them unavailable instead of stuck on an old value;
//! - `radar-wifi/state`: JSON with motion, level, rooms, data and calibration state;
//! - `radar-wifi/listener` and `radar-wifi/listener/available`: the listener's own status.
//!
//! A room gets its own motion entity only when its walk was recorded where the listener is
//! now and at least [`MIN_ROOM_LINES`] lines reacted: with fewer the room is guessed, not
//! seen. Breathing, the spectrogram, device addresses and where the phone is are never sent.

use std::collections::{BTreeMap, HashMap};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::model::Plan;
use crate::mqtt::Outbox;
use crate::presence::{Estimate, Method, Valid};

pub const AVAILABILITY_TOPIC: &str = "radar-wifi/portal";
const DATA_TOPIC: &str = "radar-wifi/data";
const STATE_TOPIC: &str = "radar-wifi/state";
const LISTENER_TOPIC: &str = "radar-wifi/listener";
const LISTENER_AVAILABLE_TOPIC: &str = "radar-wifi/listener/available";
const DISCOVERY_PREFIX: &str = "homeassistant";
/// Node id in the discovery topics, prefix of every unique id.
const NODE: &str = "radar_wifi";
/// Lines that must react in a room's walk before the room gets its own motion entity.
pub const MIN_ROOM_LINES: usize = 3;
/// Motion stays "on" this long after the last moving report: a person standing still for
/// a moment does not switch the light off.
pub const HOLD: Duration = Duration::from_secs(30);
/// The level is sent in steps of this many percent, at most once per [`LEVEL_EVERY`]
/// unless something else changed: it moves at every report and would fill the history.
const LEVEL_STEP: f32 = 10.0;
const LEVEL_EVERY: Duration = Duration::from_secs(5);
/// How often the listener's status is asked for.
pub const LISTENER_EVERY: Duration = Duration::from_secs(30);

fn device() -> Value {
    json!({
        "identifiers": [NODE],
        "name": "Radar-Wifi",
        "model": "radar-portal",
        "sw_version": env!("CARGO_PKG_VERSION"),
    })
}

fn origin() -> Value {
    json!({
        "name": "radar-portal",
        "sw_version": env!("CARGO_PKG_VERSION"),
        "support_url": env!("CARGO_PKG_REPOSITORY"),
    })
}

/// Availability of the motion entities: the portal and fresh data.
fn motion_availability() -> Value {
    json!({
        "availability": [{ "topic": AVAILABILITY_TOPIC }, { "topic": DATA_TOPIC }],
        "availability_mode": "all",
    })
}

fn portal_availability() -> Value {
    json!({ "availability": [{ "topic": AVAILABILITY_TOPIC }] })
}

fn listener_availability() -> Value {
    json!({
        "availability": [{ "topic": AVAILABILITY_TOPIC }, { "topic": LISTENER_AVAILABLE_TOPIC }],
        "availability_mode": "all",
    })
}

/// One entity: `component` and `object` make its topic and unique id; `fields` are merged
/// into the shared ones.
fn entity(component: &str, object: &str, fields: Value) -> (String, String) {
    let mut config = json!({
        "unique_id": format!("{NODE}_{object}"),
        // The entity id Home Assistant gives it when first created (`object_id` before 2025.10).
        "default_entity_id": format!("{component}.{NODE}_{object}"),
        "device": device(),
        "origin": origin(),
    });
    let map = config.as_object_mut().expect("built as an object");
    if let Value::Object(fields) = fields {
        map.extend(fields);
    }
    (
        format!("{DISCOVERY_PREFIX}/{component}/{NODE}/{object}/config"),
        config.to_string(),
    )
}

/// `a` with the fields of `b` added; both are objects.
fn merge(mut a: Value, b: Value) -> Value {
    if let (Some(a), Value::Object(b)) = (a.as_object_mut(), b) {
        a.extend(b);
    }
    a
}

/// Name of every room by id: the user's name, or the id while it has none.
pub fn room_names(plan: &Plan) -> BTreeMap<String, String> {
    plan.rooms
        .iter()
        .map(|r| {
            let name = if r.name.is_empty() { &r.id } else { &r.name };
            (r.id.clone(), name.clone())
        })
        .collect()
}

/// Rooms that get their own entity, as (id, name).
pub fn exposed_rooms(plan: &Plan, valid: &Valid) -> Vec<(String, String)> {
    let mut names = room_names(plan);
    plan.rooms
        .iter()
        .filter(|r| valid.reacting_lines(plan, &r.id) >= MIN_ROOM_LINES)
        .filter_map(|r| names.remove_entry(&r.id))
        .collect()
}

/// Every discovery message, by topic. `rooms` from [`exposed_rooms`].
pub fn discovery(rooms: &[(String, String)], listener: bool) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    let mut add = |(topic, config): (String, String)| {
        out.insert(topic, config);
    };
    // No name: Home Assistant names it after the device class, in the user's language.
    add(entity(
        "binary_sensor",
        "motion",
        merge(
            json!({
                "name": null,
                "device_class": "motion",
                "state_topic": STATE_TOPIC,
                "value_template": "{{ value_json.motion }}",
                "json_attributes_topic": STATE_TOPIC,
                "json_attributes_template": "{{ {'moving_lines': value_json.moving_lines, 'method': value_json.method} | tojson }}",
            }),
            motion_availability(),
        ),
    ));
    for (id, name) in rooms {
        let object = format!("room_{}", id.to_ascii_lowercase());
        add(entity(
            "binary_sensor",
            &object,
            merge(
                json!({
                    "name": name,
                    "device_class": "motion",
                    "state_topic": STATE_TOPIC,
                    "value_template": format!("{{{{ value_json.rooms.get('{id}', 'OFF') }}}}"),
                }),
                motion_availability(),
            ),
        ));
    }
    add(entity(
        "sensor",
        "level",
        merge(
            json!({
                "name": "Motion level",
                "icon": "mdi:motion-sensor",
                "unit_of_measurement": "%",
                "state_class": "measurement",
                "state_topic": STATE_TOPIC,
                "value_template": "{{ value_json.level }}",
            }),
            motion_availability(),
        ),
    ));
    // Tried only with simulated walks: off until the user turns it on.
    add(entity(
        "sensor",
        "room",
        merge(
            json!({
                "name": "Probable room",
                "icon": "mdi:floor-plan",
                "enabled_by_default": false,
                "state_topic": STATE_TOPIC,
                "value_template": "{{ value_json.room }}",
            }),
            motion_availability(),
        ),
    ));
    add(entity(
        "binary_sensor",
        "data",
        merge(
            json!({
                "name": "Live data",
                "device_class": "connectivity",
                "entity_category": "diagnostic",
                "state_topic": STATE_TOPIC,
                "value_template": "{{ value_json.fresh }}",
            }),
            portal_availability(),
        ),
    ));
    add(entity(
        "binary_sensor",
        "calibration",
        merge(
            json!({
                "name": "Calibration",
                "device_class": "problem",
                "entity_category": "diagnostic",
                "state_topic": STATE_TOPIC,
                "value_template": "{{ value_json.calibration_problem }}",
            }),
            portal_availability(),
        ),
    ));
    if listener {
        add(entity(
            "binary_sensor",
            "listener",
            merge(
                json!({
                    "name": "Listener",
                    "device_class": "connectivity",
                    "entity_category": "diagnostic",
                    "state_topic": LISTENER_AVAILABLE_TOPIC,
                    "payload_on": "online",
                    "payload_off": "offline",
                }),
                portal_availability(),
            ),
        ));
        let measures = [
            (
                "temperature",
                "Listener temperature",
                "temperature_c",
                Some("temperature"),
                "°C",
            ),
            (
                "frames",
                "Listener frames",
                "frames_per_second",
                None,
                "frames/s",
            ),
            (
                "signal",
                "Listener signal",
                "rssi",
                Some("signal_strength"),
                "dBm",
            ),
        ];
        for (object, name, key, class, unit) in measures {
            add(entity(
                "sensor",
                &format!("listener_{object}"),
                merge(
                    json!({
                        "name": name,
                        "device_class": class,
                        "unit_of_measurement": unit,
                        "state_class": "measurement",
                        "entity_category": "diagnostic",
                        "state_topic": LISTENER_TOPIC,
                        "value_template": format!("{{{{ value_json.{key} }}}}"),
                    }),
                    listener_availability(),
                ),
            ));
        }
        add(entity(
            "sensor",
            "listener_firmware",
            merge(
                json!({
                    "name": "Listener firmware",
                    "icon": "mdi:chip",
                    "entity_category": "diagnostic",
                    "state_topic": LISTENER_TOPIC,
                    "value_template": "{{ value_json.version }}",
                }),
                listener_availability(),
            ),
        ));
    }
    out
}

fn on_off(on: bool) -> &'static str {
    if on { "ON" } else { "OFF" }
}

/// Turns estimates into states for Home Assistant: holds motion for [`HOLD`] and sends the
/// level only when it moved by a step.
#[derive(Debug, Default)]
pub struct States {
    /// Last time motion was seen in the house (key "") and in each room.
    seen: HashMap<String, Instant>,
    sent: Option<(Value, Instant)>,
}

impl States {
    /// The state to send, or `None` when nothing worth sending changed.
    pub fn update(
        &mut self,
        estimate: &Estimate,
        rooms: &[(String, String)],
        names: &BTreeMap<String, String>,
        calibration_ok: bool,
        now: Instant,
    ) -> Option<Value> {
        if estimate.any_motion() {
            self.seen.insert(String::new(), now);
            for room in &estimate.rooms {
                self.seen.insert(room.clone(), now);
            }
        }
        let held = |key: &str| {
            estimate.fresh
                && self
                    .seen
                    .get(key)
                    .is_some_and(|t| now.duration_since(*t) < HOLD)
        };
        let room_states: BTreeMap<&str, &str> = rooms
            .iter()
            .map(|(id, _)| (id.as_str(), on_off(held(id))))
            .collect();
        let located: Vec<&str> = estimate
            .rooms
            .iter()
            .map(|id| names.get(id).map_or(id.as_str(), String::as_str))
            .collect();
        let level = (estimate.level * 100.0 / LEVEL_STEP).round() * LEVEL_STEP;
        let state = json!({
            "motion": on_off(held("")),
            "rooms": room_states,
            "room": if located.is_empty() { "none".to_owned() } else { located.join(" + ") },
            "level": level as u32,
            "moving_lines": estimate.moving.len(),
            "method": estimate.method.map(|m| match m { Method::Prints => "walks", Method::Map => "map" }),
            "fresh": on_off(estimate.fresh),
            "calibration_problem": on_off(!calibration_ok),
        });
        let worth_sending = match &self.sent {
            None => true,
            Some((last, at)) => {
                let mut without_level = state.clone();
                without_level["level"] = last["level"].clone();
                without_level != *last
                    || (state["level"] != last["level"] && now.duration_since(*at) >= LEVEL_EVERY)
            }
        };
        if !worth_sending {
            return None;
        }
        self.sent = Some((state.clone(), now));
        Some(state)
    }
}

/// Sends the listener's status, or that it cannot be reached.
pub fn send_listener(outbox: &Outbox, status: Result<Value, String>) {
    match status {
        Ok(s) => {
            let keep = ["temperature_c", "frames_per_second", "rssi", "version"];
            let fields: serde_json::Map<String, Value> = keep
                .iter()
                .filter_map(|k| s.get(*k).map(|v| ((*k).to_owned(), v.clone())))
                .collect();
            outbox.send(LISTENER_TOPIC, Value::Object(fields).to_string());
            outbox.send(LISTENER_AVAILABLE_TOPIC, "online");
        }
        Err(_) => outbox.send(LISTENER_AVAILABLE_TOPIC, "offline"),
    }
}

/// Sends the discovery messages that changed since `previous`, an empty one for entities
/// that went away (Home Assistant then removes them), and the data availability.
pub fn send_discovery(
    outbox: &Outbox,
    previous: &BTreeMap<String, String>,
    current: &BTreeMap<String, String>,
) {
    for topic in previous.keys().filter(|t| !current.contains_key(*t)) {
        outbox.send(topic.clone(), "");
    }
    for (topic, config) in current {
        if previous.get(topic) != Some(config) {
            outbox.send(topic.clone(), config.clone());
        }
    }
}

pub fn send_state(outbox: &Outbox, state: &Value) {
    let fresh = state["fresh"] == "ON";
    outbox.send(DATA_TOPIC, if fresh { "online" } else { "offline" });
    outbox.send(STATE_TOPIC, state.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn estimate(moving: bool, rooms: &[&str]) -> Estimate {
        Estimate {
            fresh: true,
            moving: if moving {
                vec!["plug".into()]
            } else {
                Vec::new()
            },
            level: if moving { 0.5 } else { 0.0 },
            rooms: rooms.iter().map(|r| (*r).to_owned()).collect(),
            method: None,
        }
    }

    fn rooms() -> Vec<(String, String)> {
        vec![("E".into(), "Hall".into()), ("B".into(), "Bathroom".into())]
    }

    fn names() -> BTreeMap<String, String> {
        rooms().into_iter().collect()
    }

    #[test]
    fn motion_is_held_then_released() {
        let mut states = States::default();
        let t0 = Instant::now();
        let s = states
            .update(&estimate(true, &["E"]), &rooms(), &names(), true, t0)
            .unwrap();
        assert_eq!(s["motion"], "ON");
        assert_eq!(s["rooms"]["E"], "ON");
        assert_eq!(s["rooms"]["B"], "OFF");
        assert_eq!(s["room"], "Hall");
        assert_eq!(s["level"], 50);
        // Quiet again: the level drops at once, motion is held.
        let s = states
            .update(
                &estimate(false, &[]),
                &rooms(),
                &names(),
                true,
                t0 + Duration::from_secs(10),
            )
            .unwrap();
        assert_eq!(
            (s["motion"].as_str(), s["level"].as_u64()),
            (Some("ON"), Some(0))
        );
        assert_eq!(s["room"], "none");
        let s = states
            .update(
                &estimate(false, &[]),
                &rooms(),
                &names(),
                true,
                t0 + HOLD + Duration::from_secs(1),
            )
            .unwrap();
        assert_eq!(s["motion"], "OFF");
        assert_eq!(s["rooms"]["E"], "OFF");
    }

    #[test]
    fn unchanged_states_are_not_sent_and_the_level_waits() {
        let mut states = States::default();
        let t0 = Instant::now();
        let mut e = estimate(true, &[]);
        assert!(states.update(&e, &rooms(), &names(), true, t0).is_some());
        assert!(
            states
                .update(&e, &rooms(), &names(), true, t0 + Duration::from_secs(1))
                .is_none()
        );
        e.level = 0.8;
        assert!(
            states
                .update(&e, &rooms(), &names(), true, t0 + Duration::from_secs(2))
                .is_none()
        );
        let s = states
            .update(&e, &rooms(), &names(), true, t0 + LEVEL_EVERY)
            .unwrap();
        assert_eq!(s["level"], 80);
    }

    #[test]
    fn stale_data_switches_motion_off() {
        let mut states = States::default();
        let t0 = Instant::now();
        states.update(&estimate(true, &["E"]), &rooms(), &names(), true, t0);
        let s = states
            .update(
                &Estimate::default(),
                &rooms(),
                &names(),
                true,
                t0 + Duration::from_secs(1),
            )
            .unwrap();
        assert_eq!(
            (s["fresh"].as_str(), s["motion"].as_str()),
            (Some("OFF"), Some("OFF"))
        );
    }

    #[test]
    fn discovery_lists_rooms_and_listener() {
        let all = discovery(&rooms(), true);
        let topic = "homeassistant/binary_sensor/radar_wifi/room_e/config";
        let room: Value = serde_json::from_str(&all[topic]).unwrap();
        assert_eq!(room["name"], "Hall");
        assert_eq!(room["unique_id"], "radar_wifi_room_e");
        assert_eq!(room["default_entity_id"], "binary_sensor.radar_wifi_room_e");
        assert_eq!(
            room["value_template"],
            "{{ value_json.rooms.get('E', 'OFF') }}"
        );
        assert_eq!(room["availability"][1]["topic"], DATA_TOPIC);
        let motion: Value =
            serde_json::from_str(&all["homeassistant/binary_sensor/radar_wifi/motion/config"])
                .unwrap();
        assert!(motion["name"].is_null());
        assert!(all.contains_key("homeassistant/sensor/radar_wifi/listener_temperature/config"));
        let without = discovery(&[], false);
        assert!(
            !without
                .keys()
                .any(|t| t.contains("room_") || t.contains("listener"))
        );
    }

    #[test]
    fn entities_that_go_away_are_removed() {
        let (tx, rx) = std::sync::mpsc::channel();
        let outbox = Outbox(tx);
        let before = discovery(&rooms(), false);
        let after = discovery(&rooms()[..1], false);
        send_discovery(&outbox, &before, &after);
        let sent: Vec<_> = rx.try_iter().collect();
        assert_eq!(
            sent,
            [(
                "homeassistant/binary_sensor/radar_wifi/room_b/config".to_owned(),
                String::new()
            )]
        );
    }
}
