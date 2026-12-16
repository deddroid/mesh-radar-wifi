//! csi-view: live view of the csi-listener serial stream.
//!
//! ```text
//! csi-view [--port /dev/ttyACM0 | tcp://HOST[:PORT]] [--token-file FILE] [--record FILE]
//!          [--recordings-dir DIR] [--no-names]
//!          [--portal HOST:PORT | --no-portal] [--headless]
//! ```
//!
//! `--headless` does everything except the window (reading, recording to `--record`,
//! sending to the portal, stimulation): that is how it runs as a service, see
//! `deploy/radar-collector.service`. Built without the `gui` feature it can only do that,
//! over the network (`--port tcp://…`): the collector in the portal's container.

#[cfg(feature = "gui")]
mod app;
mod reader;
mod stimulus;
#[cfg(feature = "gui")]
mod theme;
mod transport;

use std::fs::{File, TryLockError};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use csi_view::names::NameBook;
use csi_view::{portal, recording};

#[cfg(feature = "gui")]
use app::CsiApp;
use reader::{NameStatus, PortStatus, Shared};

const DEFAULT_PORT: &str = "/dev/ttyACM0";
/// No line from the listener for this long: stop sending live data to the portal.
const LISTENER_SILENT_MS: u64 = 3_000;
/// The router did not give the device names (not reachable yet, right after boot): asked
/// again this often until it does.
const NAMES_RETRY: Duration = Duration::from_secs(30);
/// Without a window, unreadable lines are reported this often, when there were any.
const MALFORMED_REPORT_SECONDS: u64 = 60;
const USAGE: &str = "usage: csi-view [--port PORT | tcp://HOST[:PORT]] [--token-file FILE] [--record FILE] [--recordings-dir DIR] [--router SSH_HOST | --no-names] [--portal HOST:PORT | --no-portal] [--headless]";

struct Options {
    port: String,
    record: Option<PathBuf>,
    recordings_dir: PathBuf,
    names: bool,
    /// `ssh` destination of the router the device names are read from.
    router: String,
    /// Secret shown to a listener reached over the network.
    token_file: PathBuf,
    /// Where to send live summaries; `None` disables it.
    portal: Option<String>,
    /// No window: only the collection.
    headless: bool,
}

fn parse_args() -> Result<Options, String> {
    let mut options = Options {
        port: DEFAULT_PORT.to_owned(),
        record: None,
        recordings_dir: PathBuf::from("recordings"),
        names: true,
        router: csi_view::names::DEFAULT_ROUTER.to_owned(),
        token_file: default_token_file(),
        portal: Some(portal::DEFAULT_ADDRESS.to_owned()),
        headless: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or(format!("{arg} needs a value"));
        match arg.as_str() {
            "--port" => options.port = value()?,
            "--record" => options.record = Some(PathBuf::from(value()?)),
            "--recordings-dir" => options.recordings_dir = PathBuf::from(value()?),
            "--no-names" => options.names = false,
            "--router" => options.router = value()?,
            "--token-file" => options.token_file = PathBuf::from(value()?),
            "--portal" => options.portal = Some(value()?),
            "--no-portal" => options.portal = None,
            "--headless" => options.headless = true,
            other => return Err(format!("unexpected argument {other:?}\n{USAGE}")),
        }
    }
    Ok(options)
}

/// `~/.config/radar-wifi/listener-token`, written by `firmware/csi-listener/tools/provision.sh`.
fn default_token_file() -> PathBuf {
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join(".config/radar-wifi/listener-token")
}

/// Takes the lock that says "this process reads `port`"; it lasts as long as the file is
/// kept open.
///
/// The listener serves one client at a time. A second `csi-view` would be left waiting,
/// take the silence for a stuck listener and restart it every few seconds, so it must not
/// start at all.
fn lock_port(port: &str) -> Result<File, String> {
    let name: String = port
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let path = dir.join(format!("csi-view-{name}.lock"));
    let file = File::create(&path).map_err(|e| format!("lock file {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(TryLockError::WouldBlock) => Err(format!(
            "another csi-view is already reading {port}; if it is the service, stop it first: systemctl --user stop radar-collector"
        )),
        Err(TryLockError::Error(e)) => Err(format!("lock file {}: {e}", path.display())),
    }
}

/// Starts the threads that do the work: reading the listener, sending to the portal,
/// stimulation, device names. `repaint` is called when something the window shows changed.
fn start_workers(
    options: &Options,
    shared: &Arc<Mutex<Shared>>,
    names: &Arc<Mutex<NameStatus>>,
    repaint: impl Fn() + Clone + Send + 'static,
) {
    {
        let shared = Arc::clone(shared);
        let names = Arc::clone(names);
        let token_file = options.token_file.clone();
        let repaint = repaint.clone();
        std::thread::spawn(move || reader::run(shared, names, &token_file, repaint));
    }
    if let Some(address) = options.portal.clone() {
        let shared = Arc::clone(shared);
        std::thread::spawn(move || send_to_portal(&shared, &address));
    }
    // Stimulation needs both the portal (which devices) and the router (their IPs).
    if let Some(address) = options.portal.clone()
        && options.names
    {
        let shared = Arc::clone(shared);
        let router = options.router.clone();
        std::thread::spawn(move || stimulus::run(&shared, &address, &router));
    }
    if options.names {
        let names = Arc::clone(names);
        let router = options.router.clone();
        std::thread::spawn(move || {
            let mut said = String::new();
            loop {
                let status = match NameBook::fetch_from_router(&router) {
                    Ok(book) => NameStatus::Ready(book),
                    Err(e) => NameStatus::Failed(e.to_string()),
                };
                // Without a window this line in the journal is the only trace.
                if let NameStatus::Failed(e) = &status
                    && *e != said
                {
                    eprintln!("csi-view: device names: {e}");
                    said.clone_from(e);
                }
                let failed = matches!(status, NameStatus::Failed(_));
                *names.lock().expect("name state poisoned") = status;
                repaint();
                if !failed {
                    break;
                }
                std::thread::sleep(NAMES_RETRY);
            }
        });
    }
}

/// Without a window the state of the connection goes to stderr (the journal, under
/// systemd), one line each time it changes. Runs until the process is stopped.
fn report_status(shared: &Mutex<Shared>) -> ! {
    let mut last = String::new();
    let mut malformed_said = 0;
    let mut seconds = 0u64;
    loop {
        let (message, malformed) = {
            let s = shared.lock().expect("shared state poisoned");
            let message = match &s.status {
                PortStatus::Connecting => "connecting to the listener".to_owned(),
                PortStatus::Connected => "connected to the listener".to_owned(),
                PortStatus::Error(e) => format!("listener: {e}"),
            };
            (message, s.malformed_lines)
        };
        if message != last {
            eprintln!("csi-view: {message}");
            last = message;
        }
        // A few cut lines are normal (a reset, a reconnection). Many mean the listener
        // speaks a format this program does not know: "connected" with no data otherwise.
        if seconds.is_multiple_of(MALFORMED_REPORT_SECONDS) && malformed != malformed_said {
            eprintln!(
                "csi-view: {} lines from the listener could not be read ({} in all)",
                malformed - malformed_said,
                malformed
            );
            malformed_said = malformed;
        }
        seconds += 1;
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn main() -> ExitCode {
    let options = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let _lock = match lock_port(&options.port) {
        Ok(lock) => lock,
        Err(e) => {
            eprintln!("csi-view: {e}");
            return ExitCode::FAILURE;
        }
    };

    let shared = Arc::new(Mutex::new(Shared::new(
        options.port.clone(),
        options.record.clone(),
    )));
    let names = Arc::new(Mutex::new(if options.names {
        NameStatus::Loading
    } else {
        NameStatus::Disabled
    }));

    if options.headless {
        start_workers(&options, &shared, &names, || {});
        report_status(&shared);
    }

    run_window(options, shared, names)
}

/// The window, until it is closed.
#[cfg(feature = "gui")]
fn run_window(
    options: Options,
    shared: Arc<Mutex<Shared>>,
    names: Arc<Mutex<NameStatus>>,
) -> ExitCode {
    let native = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title("csi-view")
            .with_inner_size([1400.0, 900.0]),
        ..Default::default()
    };
    let result = eframe::run_native(
        "csi-view",
        native,
        Box::new(move |cc| {
            theme::install(&cc.egui_ctx);
            let ctx = cc.egui_ctx.clone();
            start_workers(&options, &shared, &names, move || ctx.request_repaint());
            Ok(Box::new(CsiApp::new(shared, names, options.recordings_dir)))
        }),
    );
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("csi-view: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "gui"))]
fn run_window(_: Options, _: Arc<Mutex<Shared>>, _: Arc<Mutex<NameStatus>>) -> ExitCode {
    eprintln!("csi-view: built without the window (feature \"gui\"); use --headless");
    ExitCode::from(2)
}

/// Sends the live link summaries to radar-portal every `portal::SEND_INTERVAL`, forever.
/// Errors are printed only when the outcome changes, so a portal that is down does not
/// fill the terminal.
fn send_to_portal(shared: &Mutex<Shared>, address: &str) {
    let mut last_error: Option<String> = None;
    loop {
        std::thread::sleep(portal::SEND_INTERVAL);
        let now_ms = recording::now_unix_ms();
        let report = {
            let s = shared.lock().expect("shared state poisoned");
            // A silent listener sends nothing, so the portal shows the data getting old
            // instead of "connected" with no links.
            if now_ms.saturating_sub(s.last_line_unix_ms) > LISTENER_SILENT_MS {
                continue;
            }
            portal::live_report(&s.links, now_ms as f64 / 1000.0)
        };
        let error = portal::send(address, &report).err().map(|e| e.to_string());
        if error != last_error {
            match &error {
                Some(e) => eprintln!("csi-view: portal: {e}"),
                None => eprintln!("csi-view: sending live data to http://{address}"),
            }
            last_error = error;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_port_is_locked_by_one_reader_at_a_time() {
        let port = format!("tcp://test-{}.invalid", std::process::id());
        let first = lock_port(&port).expect("the first reader gets the lock");
        let refused = lock_port(&port).expect_err("the second reader is refused");
        assert!(refused.contains("already reading"), "{refused}");
        assert!(lock_port("tcp://another.invalid").is_ok());
        drop(first);
        assert!(lock_port(&port).is_ok());
    }
}
