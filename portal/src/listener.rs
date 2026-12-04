//! The portal's hold on a listener that has joined the Wi-Fi (firmware 0.5.0+, see
//! `firmware/csi-listener/main/net.h`): its state, a restart, a firmware update, a change
//! of network. The portal keeps the listener's token, so the page never handles it.

use std::time::Duration;

use csi_view::http::{self, Response};

const HTTP_PORT: u16 = 80;
const QUICK: Duration = Duration::from_secs(4);
/// Writing a firmware image to flash takes a few seconds.
const UPDATE_TIMEOUT: Duration = Duration::from_secs(120);
/// First byte of every ESP firmware image.
const IMAGE_MAGIC: u8 = 0xE9;
/// A firmware slot is 3 MB (`partitions.csv`); the smallest build is over 800 KB.
pub const MAX_IMAGE: usize = 3 * 1024 * 1024;
const MIN_IMAGE: usize = 256 * 1024;

#[derive(Clone, Debug)]
pub struct Listener {
    /// Host name or address, without port.
    pub host: String,
    pub token: String,
}

impl Listener {
    fn address(&self) -> String {
        format!("{}:{HTTP_PORT}", self.host)
    }

    fn call(
        &self,
        path: &str,
        content_type: &str,
        body: &[u8],
        timeout: Duration,
    ) -> Result<(), String> {
        let headers = [
            ("X-Token", self.token.as_str()),
            ("Content-Type", content_type),
        ];
        let response = http::request("POST", &self.address(), path, &headers, body, timeout)
            .map_err(|e| e.to_string())?;
        accepted(&response)
    }

    /// The listener's own status report.
    pub fn status(&self) -> Result<serde_json::Value, String> {
        let response = http::get(&self.address(), "/status", QUICK).map_err(|e| e.to_string())?;
        accepted(&response)?;
        serde_json::from_str(&response.body).map_err(|e| format!("unreadable status: {e}"))
    }

    pub fn reboot(&self) -> Result<(), String> {
        self.call("/reboot", "text/plain", &[], QUICK)
    }

    /// Sends a firmware image; the listener checks it, restarts into it and goes back to
    /// the previous one by itself if the new one does not join the network.
    pub fn update(&self, image: &[u8]) -> Result<(), String> {
        check_image(image)?;
        self.call("/ota", "application/octet-stream", image, UPDATE_TIMEOUT)
    }

    /// Saves the main or the backup network; the listener restarts. An empty name removes
    /// the backup network.
    pub fn set_wifi(&self, backup: bool, ssid: &str, password: &str) -> Result<(), String> {
        let body = format!(
            "slot={}&ssid={}&password={}",
            if backup { "backup" } else { "main" },
            form_encode(ssid),
            form_encode(password)
        );
        self.call(
            "/setup",
            "application/x-www-form-urlencoded",
            body.as_bytes(),
            QUICK,
        )
    }
}

fn accepted(response: &Response) -> Result<(), String> {
    if response.status == 200 {
        Ok(())
    } else {
        Err(format!(
            "the listener answered {}: {}",
            response.status,
            response.body.trim()
        ))
    }
}

/// Refuses what is plainly not a firmware before bothering the listener, which checks the
/// image properly itself.
fn check_image(image: &[u8]) -> Result<(), String> {
    if image.first() != Some(&IMAGE_MAGIC) {
        return Err("this is not an ESP firmware image (use build/csi-listener.bin)".into());
    }
    if !(MIN_IMAGE..=MAX_IMAGE).contains(&image.len()) {
        return Err(format!("unexpected image size: {} bytes", image.len()));
    }
    Ok(())
}

/// Percent-encodes everything except letters, digits and `-_.~`.
fn form_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_form_values() {
        assert_eq!(form_encode("Home-Wifi_2.4"), "Home-Wifi_2.4");
        assert_eq!(form_encode("a b&c=d+è"), "a%20b%26c%3Dd%2B%C3%A8");
        assert_eq!(form_encode(""), "");
    }

    #[test]
    fn refuses_what_is_not_firmware() {
        assert!(check_image(b"<html>").is_err());
        assert!(check_image(&[IMAGE_MAGIC; 100]).is_err(), "too small");
        let mut image = vec![0u8; MIN_IMAGE];
        image[0] = IMAGE_MAGIC;
        assert!(check_image(&image).is_ok());
        image.resize(MAX_IMAGE + 1, 0);
        assert!(check_image(&image).is_err(), "larger than a slot");
    }
}
