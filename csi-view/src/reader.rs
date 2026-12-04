//! Serial reader thread: owns the port, feeds the shared state, writes the recording.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use csi_view::link::LinkTable;
use csi_view::names::{NameBook, short_name};
use csi_view::protocol::{Info, Record, Stat, parse_line};
use csi_view::recording;

use crate::transport::Transport;

/// Device names read from the router, shared by the UI and the reader.
pub enum NameStatus {
    Loading,
    Ready(NameBook),
    Failed(String),
    Disabled,
}

#[derive(Clone, Debug)]
pub enum PortStatus {
    Connecting,
    Connected,
    Error(String),
}

/// What the UI wants recorded, and what the reader actually does.
#[derive(Debug, Default)]
pub struct RecordingState {
    /// Set by the UI; `None` stops recording.
    pub wanted: Option<PathBuf>,
    /// Path of the file currently open by the reader.
    pub active: Option<PathBuf>,
    pub lines: u64,
    pub error: Option<String>,
}

#[derive(Debug)]
pub struct Shared {
    pub port: String,
    pub status: PortStatus,
    pub links: LinkTable,
    pub stat: Option<Stat>,
    pub info: Option<Info>,
    pub malformed_lines: u64,
    pub recording: RecordingState,
    /// Host time of the last complete line from the listener; 0 before the first one.
    pub last_line_unix_ms: u64,
    /// Times the listener was restarted because it went silent.
    pub listener_resets: u32,
}

impl Shared {
    pub fn new(port: String, record_to: Option<PathBuf>) -> Self {
        Self {
            port,
            status: PortStatus::Connecting,
            links: LinkTable::default(),
            stat: None,
            info: None,
            malformed_lines: 0,
            last_line_unix_ms: 0,
            listener_resets: 0,
            recording: RecordingState {
                wanted: record_to,
                ..Default::default()
            },
        }
    }
}

/// The listener sends a STAT line every second; this much silence on an open port means it
/// stopped (seen on 27/11/2026: no output at all until a reset). Cause not found yet:
/// boot into download mode, or USB transmission stuck. It is then restarted
/// (`Transport::reset_listener`); the connection drops and the read loop reconnects.
const SILENCE_RESET_MS: u64 = 15_000;
/// Over the network a connection that goes quiet this long after delivering data is taken
/// for dead (the listener restarted or the Wi-Fi dropped) and opened again.
const NETWORK_SILENCE_MS: u64 = 5_000;

struct Recorder {
    path: PathBuf,
    out: BufWriter<File>,
}

/// Opens, closes or switches the recording file to match what the UI wants.
fn reconcile_recording(state: &mut RecordingState, recorder: &mut Option<Recorder>) {
    let current = recorder.as_ref().map(|r| &r.path);
    if current == state.wanted.as_ref() {
        return;
    }
    if let Some(mut old) = recorder.take()
        && let Err(e) = old.out.flush()
    {
        state.error = Some(format!("closing {}: {e}", old.path.display()));
    }
    state.active = None;
    let Some(path) = state.wanted.clone() else {
        return;
    };
    if let Some(dir) = path.parent()
        && let Err(e) = std::fs::create_dir_all(dir)
    {
        state.error = Some(format!("creating {}: {e}", dir.display()));
        state.wanted = None;
        return;
    }
    match File::create(&path) {
        Ok(file) => {
            state.active = Some(path.clone());
            state.lines = 0;
            state.error = None;
            *recorder = Some(Recorder {
                path,
                out: BufWriter::new(file),
            });
        }
        Err(e) => {
            state.error = Some(format!("creating {}: {e}", path.display()));
            state.wanted = None;
        }
    }
}

/// Handles one line from the listener. Returns true for an `INFO` record.
fn handle_line(
    shared: &mut Shared,
    recorder: &mut Option<Recorder>,
    unix_ms: u64,
    line: &str,
) -> bool {
    if let Some(r) = recorder {
        if let Err(e) = writeln!(r.out, "{}", recording::format_line(unix_ms, line)) {
            shared.recording.error = Some(format!("writing {}: {e}", r.path.display()));
            shared.recording.wanted = None;
        } else {
            shared.recording.lines += 1;
        }
    }
    let t = unix_ms as f64 / 1000.0;
    match parse_line(line) {
        Ok(Some(Record::Csi(frame))) => shared.links.push(t, &frame),
        Ok(Some(Record::Stat(stat))) => shared.stat = Some(stat),
        Ok(Some(Record::Info(info))) => {
            shared.info = Some(info);
            return true;
        }
        Ok(None) => {}
        Err(_) => shared.malformed_lines += 1, // e.g. a line cut by a USB hiccup or a reset
    }
    false
}

/// `NAME,<mac>,<short name>` lines for the listener's display (see docs/PROTOCOL.md).
fn name_commands(book: &NameBook) -> String {
    let mut out = String::new();
    for (mac, device) in book.iter() {
        let short = short_name(device);
        if !short.is_empty() {
            out.push_str(&format!("NAME,{mac},{short}\n"));
        }
    }
    out
}

/// Runs forever, reconnecting when the listener goes away (reset, re-flash, unplug, Wi-Fi).
///
/// Every `INFO` record (sent by the listener at boot and every 10 s) is answered with the
/// device names, so the display shows names again after a reset.
pub fn run(
    shared: Arc<Mutex<Shared>>,
    names: Arc<Mutex<NameStatus>>,
    token_file: &Path,
    repaint: impl Fn(),
) {
    let port_name = shared.lock().expect("shared state poisoned").port.clone();
    let mut recorder: Option<Recorder> = None;
    loop {
        let mut port = match Transport::open(&port_name, token_file) {
            Ok(p) => p,
            Err(e) => {
                shared.lock().expect("shared state poisoned").status = PortStatus::Error(e);
                repaint();
                std::thread::sleep(Duration::from_secs(1));
                continue;
            }
        };
        shared.lock().expect("shared state poisoned").status = PortStatus::Connected;
        let mut last_line_ms = recording::now_unix_ms();
        // Whether this connection has delivered anything yet.
        let mut heard = false;

        let mut pending: Vec<u8> = Vec::with_capacity(64 * 1024);
        let mut buf = [0u8; 16 * 1024];
        let error = loop {
            // Nothing within the timeout is fine: the clock below still has to tick.
            let n = match port.read(&mut buf) {
                Ok(n) => n,
                Err(e) => break e,
            };
            pending.extend_from_slice(&buf[..n]);
            let unix_ms = recording::now_unix_ms();
            let mut s = shared.lock().expect("shared state poisoned");
            reconcile_recording(&mut s.recording, &mut recorder);
            let mut start = 0;
            let mut saw_info = false;
            while let Some(end) = pending[start..].iter().position(|&b| b == b'\n') {
                let raw = &pending[start..start + end];
                let line = String::from_utf8_lossy(raw);
                saw_info |=
                    handle_line(&mut s, &mut recorder, unix_ms, line.trim_end_matches('\r'));
                start += end + 1;
            }
            if start > 0 {
                last_line_ms = unix_ms;
                s.last_line_unix_ms = unix_ms;
                heard = true;
            }
            pending.drain(..start);
            // Flush every batch: the process may be killed at any time and a
            // recording is only useful if it is complete up to that moment.
            if let Some(r) = &mut recorder
                && let Err(e) = r.out.flush()
            {
                s.recording.error = Some(format!("writing {}: {e}", r.path.display()));
                s.recording.wanted = None;
            }
            s.links.tick(unix_ms as f64 / 1000.0);
            let silent_ms = unix_ms.saturating_sub(last_line_ms);
            // Over the network, silence after data usually means the connection died:
            // connect again first. Only a fresh connection that stays silent means the
            // listener itself is stuck.
            if port.is_network() && heard && silent_ms > NETWORK_SILENCE_MS {
                break "connection to the listener lost".to_owned();
            }
            if silent_ms > SILENCE_RESET_MS {
                s.listener_resets += 1;
                drop(s);
                eprintln!(
                    "csi-view: listener silent for {} s, restarting it",
                    SILENCE_RESET_MS / 1000
                );
                if let Err(e) = port.reset_listener() {
                    break format!("restarting the silent listener: {e}");
                }
                if port.is_network() {
                    // The listener restarts without closing this connection: kept, it
                    // would stay silent and the listener would be restarted again every
                    // 15 s, for ever.
                    break "silent listener restarted, connecting again".to_owned();
                }
                last_line_ms = unix_ms;
                repaint();
                continue;
            }
            drop(s);
            if saw_info {
                let commands = match &*names.lock().expect("name state poisoned") {
                    NameStatus::Ready(book) => name_commands(book),
                    _ => String::new(),
                };
                if !commands.is_empty()
                    && let Err(e) = port.write_all(commands.as_bytes())
                {
                    break format!("sending names: {e}");
                }
            }
            // No repaint here: data arrives hundreds of times a second and the UI, which
            // holds the shared state while it draws, already redraws itself ten times a
            // second. Asking on every batch kept one CPU core half busy and made this
            // thread wait for the UI.
        };
        shared.lock().expect("shared state poisoned").status = PortStatus::Error(error);
        repaint();
        std::thread::sleep(Duration::from_millis(500));
    }
}
