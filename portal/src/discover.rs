//! Finds Wi-Fi devices that are not on the plan yet.
//!
//! Two read-only sources, merged by MAC address:
//! - the router's DHCP leases and BSSIDs, over SSH (same reader as `csi-view`);
//! - Home Assistant's device registry, through one `/api/template` call.
//!
//! Either source may be missing or down: the other one still answers, and the
//! error is reported next to the results.

use std::collections::BTreeMap;
use std::time::Duration;

use csi_view::http::{self, HttpError};
use csi_view::mac::Mac;
use csi_view::names::NameBook;
use serde::Serialize;

/// Prints one line per device MAC: `mac|name|manufacturer|model|area`.
const HA_TEMPLATE: &str = "{% set ns = namespace(seen=[]) %}\
{% for s in states %}{% set d = device_id(s.entity_id) %}\
{% if d and d not in ns.seen %}{% set ns.seen = ns.seen + [d] %}\
{% for c in device_attr(d,'connections') %}{% if c[0]=='mac' %}\
{{ c[1] }}|{{ (device_attr(d,'name_by_user') or device_attr(d,'name') or '') | replace('|','/') }}|\
{{ device_attr(d,'manufacturer') or '' }}|{{ device_attr(d,'model') or '' }}|{{ area_name(d) or '' }}\n\
{% endif %}{% endfor %}{% endif %}{% endfor %}";

const HA_TIMEOUT: Duration = Duration::from_secs(10);

/// Where to look; each source is optional.
#[derive(Clone, Debug, Default)]
pub struct Sources {
    /// `ssh` destination for the router, e.g. `root@192.168.1.1`.
    pub router: Option<String>,
    pub home_assistant: Option<HomeAssistant>,
}

#[derive(Clone, Debug)]
pub struct HomeAssistant {
    /// `host:port`, plain HTTP on the LAN.
    pub address: String,
    pub token: String,
}

#[derive(Debug, Default, Serialize, PartialEq)]
pub struct Candidate {
    pub mac: String,
    pub ip: Option<String>,
    /// DHCP hostname (or the router's SSID label).
    pub hostname: Option<String>,
    pub ha_name: Option<String>,
    pub ha_area: Option<String>,
    pub ha_model: Option<String>,
    /// Locally administered address: a phone or laptop with a private (random) MAC.
    pub random_mac: bool,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub candidates: Vec<Candidate>,
    /// One line per source that failed, so the page can say what is missing.
    pub errors: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum HaError {
    #[error("Home Assistant unreachable: {0}")]
    Http(#[from] HttpError),
    #[error("Home Assistant answered HTTP {0}")]
    Status(u16),
}

/// Asks every configured source and returns the devices whose MAC is not in `known`.
pub fn discover(sources: &Sources, known: &[Mac]) -> Report {
    let mut found: BTreeMap<Mac, Candidate> = BTreeMap::new();
    let mut errors = Vec::new();

    if let Some(host) = &sources.router {
        match NameBook::fetch_from_router(host) {
            Ok(book) => merge_router(&mut found, &book),
            Err(e) => errors.push(format!("router: {e}")),
        }
    }
    if let Some(ha) = &sources.home_assistant {
        match ha_devices(ha) {
            Ok(text) => merge_home_assistant(&mut found, &text),
            Err(e) => errors.push(e.to_string()),
        }
    }

    let candidates = found
        .into_iter()
        .filter(|(mac, _)| !known.contains(mac))
        .map(|(mac, mut c)| {
            c.mac = mac.to_string();
            c.random_mac = mac.0[0] & 0b10 != 0;
            c
        })
        .collect();
    Report { candidates, errors }
}

fn merge_router(found: &mut BTreeMap<Mac, Candidate>, book: &NameBook) {
    for (mac, dev) in book.iter() {
        let c = found.entry(*mac).or_default();
        c.ip = dev.ip.clone();
        // Leases without a hostname are named after their IP: that is not a hostname.
        if dev.ip.as_deref() != Some(dev.name.as_str()) {
            c.hostname = Some(dev.name.clone());
        }
    }
}

fn merge_home_assistant(found: &mut BTreeMap<Mac, Candidate>, text: &str) {
    for line in text.lines() {
        let fields: Vec<&str> = line.split('|').map(str::trim).collect();
        let [mac, name, _manufacturer, model, area] = fields.as_slice() else {
            continue;
        };
        let Ok(mac) = mac.parse::<Mac>() else {
            continue;
        };
        let non_empty = |s: &str| (!s.is_empty() && s != "None").then(|| s.to_owned());
        let c = found.entry(mac).or_default();
        c.ha_name = non_empty(name);
        c.ha_model = non_empty(model);
        c.ha_area = non_empty(area);
    }
}

/// Renders [`HA_TEMPLATE`] on Home Assistant.
fn ha_devices(ha: &HomeAssistant) -> Result<String, HaError> {
    let body = serde_json::json!({ "template": HA_TEMPLATE }).to_string();
    let response = http::post_json(
        &ha.address,
        "/api/template",
        Some(&ha.token),
        &body,
        HA_TIMEOUT,
    )?;
    if response.status != 200 {
        return Err(HaError::Status(response.status));
    }
    Ok(response.body)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_sources_and_hides_known() {
        let mut book = NameBook::default();
        book.add_dhcp_leases(
            "1 aa:bb:cc:00:00:01 192.168.2.5 plug-a *\n\
             1 aa:bb:cc:00:00:02 192.168.2.6 * *\n\
             1 02:00:5e:00:53:04 192.168.1.132 phone *\n",
        );
        let mut found = BTreeMap::new();
        merge_router(&mut found, &book);
        merge_home_assistant(
            &mut found,
            "aa:bb:cc:00:00:02|Robot|Ecovacs|T50|Soggiorno\nnot a line\n",
        );
        let known: Vec<Mac> = vec!["aa:bb:cc:00:00:01".parse().unwrap()];
        let found: Vec<_> = found
            .into_iter()
            .filter(|(m, _)| !known.contains(m))
            .collect();
        assert_eq!(found.len(), 2);
        let robot = &found[1].1;
        assert_eq!(robot.hostname, None, "IP-only lease is not a hostname");
        assert_eq!(robot.ha_name.as_deref(), Some("Robot"));
        assert_eq!(robot.ha_area.as_deref(), Some("Soggiorno"));
    }
}
