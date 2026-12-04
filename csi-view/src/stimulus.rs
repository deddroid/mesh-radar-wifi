//! Makes quiet devices transmit, so the listener can measure their link.
//!
//! A smart plug sends a frame every few seconds: too few to see motion on its line.
//! One UDP byte to the discard port makes most devices answer "port unreachable", and that
//! answer is a frame the listener hears. The portal says which devices are worth it
//! (`GET /api/stimulus`: the MACs of the devices placed on the plan, nothing when the user
//! turned stimulation off); their IPs come from the router's leases. The same leases are
//! passed on to the portal (`POST /api/hosts`), which shows each device's address.
//!
//! Devices of which not even one frame is heard in a minute of stimulation (too far from
//! the listener, or sending in a way it cannot decode) are left alone and tried again a
//! few minutes later. One heard now and then keeps being stimulated: the few frames that
//! arrive are all there is to measure its line (`Link::window` stretches over them).

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use csi_view::http;
use csi_view::mac::Mac;
use csi_view::names::NameBook;
use csi_view::portal;
use csi_view::recording;

use crate::reader::Shared;

/// One datagram per device this often: about 5 extra frames a second from each.
const TICK: Duration = Duration::from_millis(200);
/// How often the target list and the leases are read again.
const REFRESH: Duration = Duration::from_secs(300);
const RETRY_AFTER_ERROR: Duration = Duration::from_secs(30);
/// A device is judged after this long under stimulation: the longest window a link is
/// measured over (`link::MAX_WINDOW_SECONDS`), about 300 datagrams. Judged on 10 s, a
/// device of which one answer in 25 is decoded would be rested one time in eight, and
/// spend four fifths of its time unstimulated.
const PROBE: Duration = Duration::from_secs(60);
/// How often the devices under stimulation are judged.
const JUDGE_EVERY: Duration = Duration::from_secs(10);
/// …useful if at least this many of its frames were heard in the last [`PROBE`]. Its own
/// spontaneous frames count too: not telling them apart costs a few datagrams a second.
const USEFUL_FRAMES: usize = 1;
/// …and otherwise left alone for this long.
const REST: Duration = Duration::from_secs(300);
/// UDP "discard": nothing listens there, so the device answers with an ICMP error.
const DISCARD_PORT: u16 = 9;
const HTTP_TIMEOUT: Duration = Duration::from_secs(3);
/// The listener is considered silent after this long without a line: no stimulation then.
const LISTENER_SILENT_MS: u64 = 3_000;

struct Target {
    mac: Mac,
    addr: SocketAddr,
    /// Start of the current stimulation period.
    since: Instant,
    /// Not stimulated before this time.
    rest_until: Instant,
}

/// MAC addresses, one per line; anything else is skipped.
fn parse_targets(text: &str) -> Vec<Mac> {
    text.lines().filter_map(|l| l.trim().parse().ok()).collect()
}

/// Reads the wanted MACs from the portal and their IPs from the router.
fn fetch_targets(
    portal: &str,
    router: &str,
    old: &[Target],
    now: Instant,
) -> Result<Vec<Target>, String> {
    let response = http::get(portal, "/api/stimulus", HTTP_TIMEOUT).map_err(|e| e.to_string())?;
    if response.status != 200 {
        return Err(format!("portal answered {}", response.status));
    }
    let wanted = parse_targets(&response.body);
    let book = NameBook::fetch_from_router(router).map_err(|e| e.to_string())?;
    portal::send_hosts(portal, &portal::hosts_report(&book)).map_err(|e| e.to_string())?;
    Ok(wanted
        .into_iter()
        .filter_map(|mac| {
            let ip: IpAddr = book.lookup(&mac)?.ip.as_deref()?.parse().ok()?;
            // Keep what is already known about a device across refreshes.
            let known = old.iter().find(|t| t.mac == mac);
            Some(Target {
                mac,
                addr: SocketAddr::new(ip, DISCARD_PORT),
                since: known.map_or(now, |t| t.since),
                rest_until: known.map_or(now, |t| t.rest_until),
            })
        })
        .collect())
}

/// Runs forever. Messages go to stderr only when something changes.
pub fn run(shared: &Mutex<Shared>, portal: &str, router: &str) {
    let socket = match UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(e) => {
            eprintln!("csi-view: stimulation off, cannot open a UDP socket: {e}");
            return;
        }
    };
    let mut targets: Vec<Target> = Vec::new();
    let mut next_refresh = Instant::now();
    let mut next_judgement = Instant::now() + JUDGE_EVERY;
    let mut last_message = String::new();
    let mut say = |message: String| {
        if message != last_message {
            eprintln!("csi-view: {message}");
            last_message = message;
        }
    };
    loop {
        std::thread::sleep(TICK);
        let now = Instant::now();
        if now >= next_refresh {
            match fetch_targets(portal, router, &targets, now) {
                Ok(new) => {
                    targets = new;
                    next_refresh = now + REFRESH;
                    next_judgement = now + JUDGE_EVERY;
                }
                Err(e) => {
                    say(format!("stimulation: {e}"));
                    next_refresh = now + RETRY_AFTER_ERROR;
                }
            }
        }
        if targets.is_empty() {
            continue;
        }
        let unix_ms = recording::now_unix_ms();
        let judge = now >= next_judgement;
        {
            let s = shared.lock().expect("shared state poisoned");
            if unix_ms.saturating_sub(s.last_line_unix_ms) > LISTENER_SILENT_MS {
                // Nobody is listening: stimulating would be noise for nothing. What was
                // learnt about each device may no longer hold when the listener is back
                // (it may have been moved), so everyone gets a new probe then.
                for t in &mut targets {
                    t.since = now;
                    t.rest_until = now;
                }
                next_judgement = now + JUDGE_EVERY;
                continue;
            }
            if judge {
                next_judgement = now + JUDGE_EVERY;
                let probe_start = unix_ms as f64 / 1000.0 - PROBE.as_secs_f64();
                for t in &mut targets {
                    let probed = now >= t.rest_until && now.duration_since(t.since) >= PROBE;
                    if probed && s.links.transmitter_frames(t.mac, probe_start) < USEFUL_FRAMES {
                        t.rest_until = now + REST;
                    }
                }
            }
        }
        let mut active = 0;
        for t in &mut targets {
            if now < t.rest_until {
                t.since = now; // the next period starts when the rest ends
                continue;
            }
            active += 1;
            // A lost datagram only means one frame less: nothing to handle.
            let _ = socket.send_to(&[0], t.addr);
        }
        if judge {
            say(format!(
                "stimulating {active} of {} placed devices (the others are not heard)",
                targets.len()
            ));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_one_mac_per_line() {
        let macs = parse_targets("00:00:5e:00:53:12\n\nnot a mac\n 00:00:5e:00:53:13 \n");
        assert_eq!(macs.len(), 2);
        assert_eq!(macs[1].to_string(), "00:00:5e:00:53:13");
        assert!(parse_targets("").is_empty());
    }
}
