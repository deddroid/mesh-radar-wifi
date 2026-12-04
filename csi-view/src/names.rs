//! Human names for transmitter MACs, read from the home router (read-only).
//!
//! Sources, both read over SSH without changing anything on the router:
//! - `/tmp/dhcp.leases` (dnsmasq): `<expiry> <mac> <ip> <hostname> <client-id>`;
//! - `iw dev`: the router's own BSSIDs, one per SSID.

use std::collections::HashMap;
use std::process::Command;

use crate::mac::Mac;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceName {
    /// Hostname, SSID label, or the IP when the device gave no hostname.
    pub name: String,
    pub ip: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct NameBook {
    names: HashMap<Mac, DeviceName>,
}

#[derive(Debug, thiserror::Error)]
pub enum NamesError {
    #[error("could not run ssh: {0}")]
    Spawn(#[from] std::io::Error),
    #[error("ssh {host} failed: {stderr}")]
    Ssh { host: String, stderr: String },
}

impl NameBook {
    pub fn lookup(&self, mac: &Mac) -> Option<&DeviceName> {
        self.names.get(mac)
    }

    /// Short label for any address: device name, "broadcast", "multicast" or the MAC itself.
    pub fn label(&self, mac: &Mac) -> String {
        if let Some(d) = self.lookup(mac) {
            d.name.clone()
        } else if mac.0 == [0xff; 6] {
            "broadcast".to_owned()
        } else if mac.0[0] & 1 == 1 {
            "multicast".to_owned()
        } else {
            mac.to_string()
        }
    }

    /// Every named address.
    pub fn iter(&self) -> impl Iterator<Item = (&Mac, &DeviceName)> {
        self.names.iter()
    }

    pub fn len(&self) -> usize {
        self.names.len()
    }

    pub fn is_empty(&self) -> bool {
        self.names.is_empty()
    }

    /// Adds every lease; malformed lines are skipped.
    pub fn add_dhcp_leases(&mut self, text: &str) {
        for line in text.lines() {
            let parts: Vec<&str> = line.split_whitespace().collect();
            let [_, mac, ip, host, ..] = parts.as_slice() else {
                continue;
            };
            let Ok(mac) = mac.parse::<Mac>() else {
                continue;
            };
            let name = if *host == "*" {
                (*ip).to_owned()
            } else {
                (*host).to_owned()
            };
            self.names.insert(
                mac,
                DeviceName {
                    name,
                    ip: Some((*ip).to_owned()),
                },
            );
        }
    }

    /// Adds the router BSSIDs found in `iw dev` output, named after their SSID.
    pub fn add_router_bssids(&mut self, iw_dev: &str) {
        let mut addr: Option<Mac> = None;
        for line in iw_dev.lines().map(str::trim) {
            if line.starts_with("Interface ") {
                addr = None;
            } else if let Some(a) = line.strip_prefix("addr ") {
                addr = a.parse().ok();
            } else if let (Some(ssid), Some(mac)) = (line.strip_prefix("ssid "), addr) {
                self.names.insert(
                    mac,
                    DeviceName {
                        name: format!("router AP {ssid}"),
                        ip: None,
                    },
                );
            }
        }
    }

    /// Reads leases and BSSIDs from the router with `ssh <host>`. Read-only.
    pub fn fetch_from_router(host: &str) -> Result<Self, NamesError> {
        let output = Command::new("ssh")
            // The last two give up on a session that hangs after connecting (10 s),
            // which would otherwise block the caller for ever.
            .args([
                "-o",
                "BatchMode=yes",
                "-o",
                "ConnectTimeout=5",
                "-o",
                "ServerAliveInterval=5",
                "-o",
                "ServerAliveCountMax=2",
                host,
            ])
            .arg("cat /tmp/dhcp.leases; echo '#IW'; iw dev")
            .output()?;
        if !output.status.success() {
            return Err(NamesError::Ssh {
                host: host.to_owned(),
                stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
            });
        }
        let text = String::from_utf8_lossy(&output.stdout);
        let (leases, iw) = text.split_once("#IW").unwrap_or((&text, ""));
        let mut book = NameBook::default();
        book.add_dhcp_leases(leases);
        book.add_router_bssids(iw);
        Ok(book)
    }
}

/// `ssh` destination the names are read from unless another one is given: an alias to set
/// in `~/.ssh/config` (see the README).
pub const DEFAULT_ROUTER: &str = "router";

/// Longest name the listener's display can show.
pub const SHORT_NAME_MAX: usize = 8;

/// A name of at most `SHORT_NAME_MAX` printable ASCII characters for the listener's display,
/// e.g. "ap-iot" (the router's "Home-IoT" network), "tapo170", "plug165" (a Shelly plug).
pub fn short_name(device: &DeviceName) -> String {
    let octet = device
        .ip
        .as_deref()
        .and_then(|ip| ip.rsplit('.').next())
        .unwrap_or("");
    let name = device.name.as_str();
    let short = if let Some(ssid) = name.strip_prefix("router AP ") {
        // The router has one AP per network. Networks of one router usually share the
        // start of their name ("Home", "Home-IoT"), so the last word tells them apart.
        let word = ssid
            .rsplit(|c: char| !c.is_ascii_alphanumeric())
            .find(|word| !word.is_empty())
            .unwrap_or("");
        format!("ap-{}", word.to_lowercase())
    } else if name.starts_with("shellyplug") {
        format!("plug{octet}") // Shelly Plug S
    } else if name == "C500" {
        format!("tapo{octet}")
    } else if Some(name) == device.ip.as_deref() {
        format!("dev{octet}") // no hostname from DHCP
    } else {
        name.to_lowercase()
    };
    short
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(SHORT_NAME_MAX)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_leases() {
        let mut book = NameBook::default();
        book.add_dhcp_leases(
            "43200 00:00:5e:00:53:10 192.168.2.165 shellyplugsg3-00005e005310 01:00:00:5e:00:53:10\n\
             43200 00:00:5e:00:53:11 192.168.2.115 * 01:00:00:5e:00:53:11\n\
             garbage line\n",
        );
        assert_eq!(book.len(), 2);
        let shelly = book.lookup(&"00:00:5e:00:53:10".parse().unwrap()).unwrap();
        assert_eq!(shelly.name, "shellyplugsg3-00005e005310");
        assert_eq!(shelly.ip.as_deref(), Some("192.168.2.165"));
        let anonymous = book.lookup(&"00:00:5e:00:53:11".parse().unwrap()).unwrap();
        assert_eq!(anonymous.name, "192.168.2.115");
    }

    #[test]
    fn labels_unknown_and_group_addresses() {
        let book = NameBook::default();
        assert_eq!(
            book.label(&"ff:ff:ff:ff:ff:ff".parse().unwrap()),
            "broadcast"
        );
        assert_eq!(
            book.label(&"01:00:5e:00:00:fb".parse().unwrap()),
            "multicast"
        );
        assert_eq!(
            book.label(&"00:00:5e:00:53:10".parse().unwrap()),
            "00:00:5e:00:53:10"
        );
    }

    fn device(name: &str, ip: Option<&str>) -> DeviceName {
        DeviceName {
            name: name.to_owned(),
            ip: ip.map(str::to_owned),
        }
    }

    #[test]
    fn short_names_fit_the_display() {
        assert_eq!(short_name(&device("router AP Home", None)), "ap-home");
        assert_eq!(short_name(&device("router AP Home-IoT", None)), "ap-iot");
        assert_eq!(
            short_name(&device("router AP Guests_2.4GHz", None)),
            "ap-4ghz"
        );
        assert_eq!(short_name(&device("router AP ", None)), "ap-");
        assert_eq!(
            short_name(&device("shellyplugsg3-00005e005310", Some("192.168.2.165"))),
            "plug165"
        );
        assert_eq!(
            short_name(&device("C500", Some("192.168.2.170"))),
            "tapo170"
        );
        assert_eq!(
            short_name(&device("obk-powerstrip-pc", Some("192.168.2.111"))),
            "obk-powe"
        );
        assert_eq!(
            short_name(&device("192.168.2.133", Some("192.168.2.133"))),
            "dev133"
        );
        assert_eq!(
            short_name(&device("Smarther Thermostat", Some("192.168.2.166"))),
            "smarther"
        );
        assert_eq!(
            short_name(&device("Tuya-EnergyMeter", Some("192.168.2.199"))),
            "tuya-ene"
        );
    }

    #[test]
    fn reads_router_bssids() {
        let mut book = NameBook::default();
        book.add_router_bssids(
            "\tInterface apcli0\n\t\taddr 02:00:5e:00:53:03\n\t\tchannel 6 (2437 MHz)\n\
             \tInterface ra2\n\t\taddr 02:00:5e:00:53:01\n\t\tssid Home-IoT\n",
        );
        assert_eq!(book.len(), 1);
        assert_eq!(
            book.lookup(&"02:00:5e:00:53:01".parse().unwrap())
                .unwrap()
                .name,
            "router AP Home-IoT"
        );
    }
}
