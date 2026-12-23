//! `radar-portal`: the house plan with Wi-Fi device positions, served on the LAN.
//!
//! A few worker threads share the listening socket, so a slow call (device discovery
//! waits for the router and Home Assistant) never holds up the live view. The plan lives
//! in memory behind a mutex and is written to disk on every change; live data is in
//! memory only.

mod access;
mod calib;
mod discover;
mod ha;
mod listener;
mod live;
mod model;
mod mqtt;
mod presence;

use std::borrow::Cow;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::net::IpAddr;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::{Mutex, MutexGuard, PoisonError};

use access::Allow;
use calib::Calibrator;
use discover::{HomeAssistant, Sources};
use listener::Listener;
use live::Live;
use model::{Device, Plan, PlanError, Room};
use presence::{Presence, Valid};
use serde::Deserialize;
use tiny_http::{Header, Method, Request, Response, Server};

/// The example house a new installation starts from.
const SEED_PLAN: &str = include_str!("../seed/plan.json");

/// Request threads. Discovery can keep one busy for several seconds.
const WORKERS: usize = 4;
/// Largest body of a plan change (one device or room is well under 4 KB).
const MAX_BODY: u64 = 64 * 1024;
/// Largest live report: 12 spectrogram links of up to 256 sub-carriers plus ~90 links.
const MAX_LIVE_BODY: u64 = 512 * 1024;

const USAGE: &str = "usage: radar-portal [--listen ADDR:PORT] [--data FILE] [--plan-image PNG] [--allow CIDR]... \
[--router SSH_DEST] [--ha HOST:PORT --ha-token-file FILE] \
[--listener HOST --listener-token-file FILE] \
[--mqtt HOST:PORT [--mqtt-user NAME --mqtt-password-file FILE]]";

struct Config {
    listen: String,
    data: PathBuf,
    /// The user's own drawing, shown instead of the example compiled into the binary.
    plan_image: Option<PathBuf>,
    allow: Allow,
    sources: Sources,
    /// The listener to show and manage, when it is on the network.
    listener: Option<Listener>,
    /// The broker Home Assistant listens to, when motion should go there.
    mqtt: Option<mqtt::Broker>,
}

/// One address known to the router: its IP and DHCP host name.
#[derive(Clone, Debug, serde::Serialize, Deserialize)]
struct Host {
    mac: String,
    ip: Option<String>,
    name: String,
}

/// Most hosts accepted from `csi-view`.
const MAX_HOSTS: usize = 2000;

fn valid_hosts(hosts: &[Host]) -> Result<(), String> {
    if hosts.len() > MAX_HOSTS {
        return Err(format!("more than {MAX_HOSTS} hosts"));
    }
    for h in hosts {
        let mac_ok = h
            .mac
            .parse::<csi_view::mac::Mac>()
            .is_ok_and(|m| m.to_string() == h.mac);
        let ip_ok =
            h.ip.as_deref()
                .is_none_or(|ip| ip.parse::<std::net::IpAddr>().is_ok());
        if !mac_ok || !ip_ok || h.name.chars().count() > 64 {
            return Err(format!("invalid host {:?}", h.mac));
        }
    }
    Ok(())
}

/// A file served as it is (compiled into the binary, or the user's plan drawing), with
/// the tag browsers use to skip re-downloading it.
struct Asset {
    path: &'static str,
    bytes: Cow<'static, [u8]>,
    content_type: &'static str,
    etag: String,
}

impl Asset {
    fn new(
        path: &'static str,
        bytes: impl Into<Cow<'static, [u8]>>,
        content_type: &'static str,
    ) -> Self {
        let bytes = bytes.into();
        let mut hasher = DefaultHasher::new();
        bytes.hash(&mut hasher);
        Self {
            path,
            bytes,
            content_type,
            etag: format!("\"{:016x}\"", hasher.finish()),
        }
    }
}

/// Largest plan drawing accepted (the example is 2 KB, a scanned plan well under 1 MB).
const MAX_PLAN_IMAGE: u64 = 8 * 1024 * 1024;
const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

/// Reads the drawing given with `--plan-image`. Its geometry is described in the README.
fn read_plan_image(path: &std::path::Path) -> Result<Vec<u8>, String> {
    let problem = |what: &str| format!("plan image {}: {what}", path.display());
    let size = std::fs::metadata(path)
        .map_err(|e| problem(&e.to_string()))?
        .len();
    if size > MAX_PLAN_IMAGE {
        return Err(problem("larger than 8 MB"));
    }
    let bytes = std::fs::read(path).map_err(|e| problem(&e.to_string()))?;
    if !bytes.starts_with(PNG_SIGNATURE) {
        return Err(problem("not a PNG file"));
    }
    Ok(bytes)
}

fn assets(plan_image: Option<Vec<u8>>) -> Vec<Asset> {
    let plan_image = plan_image.map_or(
        Cow::Borrowed(&include_bytes!("../static/plan.png")[..]),
        Cow::Owned,
    );
    const JS: &str = "text/javascript; charset=utf-8";
    vec![
        Asset::new(
            "",
            &include_bytes!("../static/index.html")[..],
            "text/html; charset=utf-8",
        ),
        Asset::new("app.js", &include_bytes!("../static/app.js")[..], JS),
        Asset::new("calib.js", &include_bytes!("../static/calib.js")[..], JS),
        Asset::new("rooms.js", &include_bytes!("../static/rooms.js")[..], JS),
        Asset::new("live.js", &include_bytes!("../static/live.js")[..], JS),
        Asset::new(
            "listener.js",
            &include_bytes!("../static/listener.js")[..],
            JS,
        ),
        Asset::new(
            "style.css",
            &include_bytes!("../static/style.css")[..],
            "text/css; charset=utf-8",
        ),
        Asset::new("plan.png", plan_image, "image/png"),
    ]
}

/// Everything the request threads share.
struct App {
    config: Config,
    assets: Vec<Asset>,
    plan: Mutex<Plan>,
    live: Mutex<Live>,
    /// What the router's leases say about each address, as last sent by `csi-view`.
    hosts: Mutex<Vec<Host>>,
    /// Locked before `plan` when both are needed, never the other way round.
    calibrator: Mutex<Calibrator>,
}

/// Locks even after a panic in another request: the plan is only replaced after a
/// successful save and live data is rebuilt by the next report, so both stay usable.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("radar-portal: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let config = parse_args(std::env::args().skip(1))?;
    let plan = load_plan(&config.data).map_err(|e| e.to_string())?;
    let plan_image = config
        .plan_image
        .as_deref()
        .map(read_plan_image)
        .transpose()?;
    let calibrator =
        Calibrator::load(calib::path_beside(&config.data)).map_err(|e| e.to_string())?;
    let server = Server::http(&config.listen).map_err(|e| format!("{}: {e}", config.listen))?;
    eprintln!(
        "radar-portal: listening on http://{} (allowed: {})",
        config.listen, config.allow
    );
    let app = App {
        config,
        assets: assets(plan_image),
        plan: Mutex::new(plan),
        live: Mutex::new(Live::default()),
        hosts: Mutex::new(Vec::new()),
        calibrator: Mutex::new(calibrator),
    };
    std::thread::scope(|scope| {
        if let Some(broker) = app.config.mqtt.clone() {
            eprintln!("radar-portal: sending motion to MQTT {}", broker.address);
            let (sender, inbox) = std::sync::mpsc::channel();
            let outbox = mqtt::Outbox(sender);
            scope.spawn(move || mqtt::Publisher::new(broker).run(&inbox));
            if let Some(listener) = &app.config.listener {
                let outbox = outbox.clone();
                scope.spawn(move || {
                    loop {
                        ha::send_listener(&outbox, listener.status());
                        std::thread::sleep(ha::LISTENER_EVERY);
                    }
                });
            }
            let app = &app;
            scope.spawn(move || home_assistant(app, &outbox));
        }
        for _ in 0..WORKERS {
            scope.spawn(|| {
                loop {
                    match server.recv() {
                        Ok(request) => handle(&app, request),
                        Err(e) => eprintln!("radar-portal: accepting a request: {e}"),
                    }
                }
            });
        }
    });
    Ok(())
}

/// How often the motion is worked out for Home Assistant (as often as `csi-view` reports).
const PRESENCE_EVERY: std::time::Duration = csi_view::portal::SEND_INTERVAL;

/// Works out the motion after every report and keeps Home Assistant's entities current.
fn home_assistant(app: &App, outbox: &mqtt::Outbox) {
    let mut presence = Presence::default();
    let mut states = ha::States::default();
    let mut announced = std::collections::BTreeMap::new();
    let listener = app.config.listener.is_some();
    loop {
        let (estimate, rooms, names, calibrated) = {
            let calibrator = lock(&app.calibrator);
            let plan = lock(&app.plan);
            let saved = calibrator.saved();
            let valid = Valid::new(&plan, saved);
            let estimate = presence.estimate(&plan, saved, lock(&app.live).latest());
            (
                estimate,
                ha::exposed_rooms(&plan, &valid),
                ha::room_names(&plan),
                valid.quiet.is_some(),
            )
        };
        let entities = ha::discovery(&rooms, listener);
        if entities != announced {
            ha::send_discovery(outbox, &announced, &entities);
            announced = entities;
        }
        let now = std::time::Instant::now();
        if let Some(state) = states.update(&estimate, &rooms, &names, calibrated, now) {
            ha::send_state(outbox, &state);
        }
        std::thread::sleep(PRESENCE_EVERY);
    }
}

/// Reads the plan, creating it from the example on first run. Fails at start-up, not on
/// the first request, if the file is broken.
fn load_plan(path: &std::path::Path) -> Result<Plan, PlanError> {
    if path.exists() {
        return Plan::load(path);
    }
    let seed: Plan = serde_json::from_str(SEED_PLAN).expect("seed plan is valid (tested)");
    seed.save(path)?;
    eprintln!(
        "radar-portal: created {} from the example plan",
        path.display()
    );
    Ok(seed)
}

fn parse_args(mut args: impl Iterator<Item = String>) -> Result<Config, String> {
    let mut listen = "0.0.0.0:8080".to_owned();
    let mut data = PathBuf::from("plan.json");
    let mut plan_image = None;
    let mut allow = Allow::default();
    let mut router = None;
    let mut ha_address = None;
    let mut ha_token_file = None;
    let mut listener_host = None;
    let mut listener_token_file = None;
    let mut mqtt_address = None;
    let mut mqtt_user = None;
    let mut mqtt_password_file = None;
    while let Some(flag) = args.next() {
        let mut value = || {
            args.next()
                .ok_or_else(|| format!("{flag} needs a value\n{USAGE}"))
        };
        match flag.as_str() {
            "--listen" => listen = value()?,
            "--data" => data = value()?.into(),
            "--plan-image" => plan_image = Some(PathBuf::from(value()?)),
            "--allow" => allow.add(&value()?)?,
            "--router" => router = Some(value()?),
            "--ha" => ha_address = Some(value()?),
            "--ha-token-file" => ha_token_file = Some(value()?),
            "--listener" => listener_host = Some(value()?),
            "--listener-token-file" => listener_token_file = Some(value()?),
            "--mqtt" => mqtt_address = Some(value()?),
            "--mqtt-user" => mqtt_user = Some(value()?),
            "--mqtt-password-file" => mqtt_password_file = Some(value()?),
            "-h" | "--help" => return Err(USAGE.to_owned()),
            other => return Err(format!("unknown option {other}\n{USAGE}")),
        }
    }
    let read_token = |file: &str| {
        std::fs::read_to_string(file)
            .map(|t| t.trim().to_owned())
            .map_err(|e| format!("cannot read token file {file}: {e}"))
    };
    let home_assistant = match (ha_address, ha_token_file) {
        (Some(address), Some(file)) => Some(HomeAssistant {
            address,
            token: read_token(&file)?,
        }),
        (None, None) => None,
        _ => return Err("--ha and --ha-token-file go together".to_owned()),
    };
    let listener = match (listener_host, listener_token_file) {
        (Some(host), Some(file)) => Some(Listener {
            host,
            token: read_token(&file)?,
        }),
        (None, None) => None,
        _ => return Err("--listener and --listener-token-file go together".to_owned()),
    };
    if mqtt_address.is_none() && (mqtt_user.is_some() || mqtt_password_file.is_some()) {
        return Err("--mqtt-user and --mqtt-password-file need --mqtt".to_owned());
    }
    let mqtt = match mqtt_address {
        Some(address) => Some(mqtt::Broker {
            address,
            user: mqtt_user,
            password: mqtt_password_file.as_deref().map(read_token).transpose()?,
            client_id: "radar-portal".to_owned(),
            availability_topic: ha::AVAILABILITY_TOPIC.to_owned(),
        }),
        None => None,
    };
    if allow.is_empty() {
        allow = Allow::private_networks();
    }
    Ok(Config {
        listen,
        data,
        plan_image,
        allow,
        sources: Sources {
            router,
            home_assistant,
        },
        listener,
        mqtt,
    })
}

type Reply = Response<std::io::Cursor<Vec<u8>>>;

/// The answer to a client outside the allowed networks. It names the client's address, so
/// whoever runs the portal sees which network to add (a phone on a VPN, say).
fn refused(client: Option<IpAddr>) -> Reply {
    let address = client.map_or_else(|| "unknown".to_owned(), |ip| ip.to_string());
    text(
        403,
        &format!(
            "This page is only available from the home network. Your address ({address}) is \
             not in a network the portal allows: start radar-portal with --allow NETWORK to \
             add it."
        ),
    )
}

fn handle(app: &App, mut request: Request) {
    let allowed = request
        .remote_addr()
        .is_some_and(|addr| app.config.allow.permits(addr.ip()));
    // No `Host` at all is not a browser.
    let own_name = header_value(&request, "Host").is_none_or(access::is_local_host);
    let reply = if !allowed {
        refused(request.remote_addr().map(|addr| addr.ip()))
    } else if !own_name {
        text(
            403,
            "This portal answers only to its address or to a local name.",
        )
    } else {
        route(app, &mut request)
    };
    // The client may have gone away; nothing to do about it.
    let _ = request.respond(reply);
}

fn route(app: &App, request: &mut Request) -> Reply {
    let url = request.url().to_owned();
    let (path, query) = url.split_once('?').unwrap_or((&url, ""));
    let method = request.method().clone();
    let segments: Vec<&str> = path.trim_matches('/').split('/').collect();

    // Changes must be JSON (a firmware image, binary): a web page on another site cannot
    // send either without asking first (CORS preflight), which this server never grants.
    let wanted = if segments == ["api", "listener", "firmware"] {
        "application/octet-stream"
    } else {
        "application/json"
    };
    if matches!(method, Method::Put | Method::Post)
        && !header_value(request, "Content-Type").is_some_and(|v| v.starts_with(wanted))
    {
        return error(415, &format!("send {wanted}"));
    }

    match (&method, segments.as_slice()) {
        (Method::Get, [name]) if app.assets.iter().any(|a| a.path == *name) => {
            let asset = app
                .assets
                .iter()
                .find(|a| a.path == *name)
                .expect("checked by the guard");
            serve_asset(asset, header_value(request, "If-None-Match"))
        }
        (Method::Get, ["api", "plan"]) => json(200, &*lock(&app.plan)),
        (Method::Put, ["api", "devices", id]) => match read_json::<Device>(request, MAX_BODY) {
            Ok(device) if device.id == *id => update(app, |plan| plan.upsert_device(device)),
            Ok(_) => error(400, "device id does not match the address"),
            Err(reply) => reply,
        },
        (Method::Delete, ["api", "devices", id]) => update(app, |plan| {
            if plan.remove_device(id) {
                Ok(())
            } else {
                Err(PlanError::Invalid(format!("no device {id}")))
            }
        }),
        (Method::Put, ["api", "rooms", id]) => match read_json::<Room>(request, MAX_BODY) {
            Ok(room) if room.id == *id => update(app, |plan| plan.upsert_room(room)),
            Ok(_) => error(400, "room id does not match the address"),
            Err(reply) => reply,
        },
        (Method::Delete, ["api", "rooms", id]) => {
            let reply = update(app, |plan| {
                if plan.remove_room(id) {
                    Ok(())
                } else {
                    Err(PlanError::Invalid(format!("no room {id}")))
                }
            });
            // The walk recorded there names a room that is gone. A failure to forget it is
            // harmless (the pages skip walks of unknown rooms) and shows up at the next save.
            if lock(&app.plan).rooms.iter().all(|r| r.id != *id)
                && let Err(e) = lock(&app.calibrator).forget_room(id)
            {
                eprintln!("radar-portal: walk of room {id} not forgotten: {e}");
            }
            reply
        }
        (Method::Post, ["api", "ignore"]) => {
            #[derive(Deserialize)]
            struct Ignore {
                mac: String,
            }
            match read_json::<Ignore>(request, MAX_BODY) {
                Ok(body) => update(app, |plan| plan.ignore_mac(&body.mac)),
                Err(reply) => reply,
            }
        }
        (Method::Post, ["api", "live"]) => {
            match read_json::<live::Report>(request, MAX_LIVE_BODY) {
                Ok(report) => match accept_report(app, report) {
                    Ok(()) => json(200, &serde_json::json!({ "ok": true })),
                    Err(e) => error(400, &e),
                },
                Err(reply) => reply,
            }
        }
        (Method::Get, ["api", "live"]) => {
            json(200, &lock(&app.live).snapshot(query_u64(query, "since")))
        }
        (Method::Get, ["api", "spectrum", tx, rx, family]) => {
            let after = query_u64(query, "after").unwrap_or(0);
            match lock(&app.live).spectrum(&format!("{tx}/{rx}/{family}"), after) {
                Some(spectrum) => json(200, &spectrum),
                None => error(404, "no data for this link"),
            }
        }
        (Method::Post, ["api", "hosts"]) => {
            #[derive(Deserialize)]
            struct Hosts {
                hosts: Vec<Host>,
            }
            match read_json::<Hosts>(request, MAX_LIVE_BODY) {
                Ok(body) => match valid_hosts(&body.hosts) {
                    Ok(()) => {
                        *lock(&app.hosts) = body.hosts;
                        json(200, &serde_json::json!({ "ok": true }))
                    }
                    Err(e) => error(400, &e),
                },
                Err(reply) => reply,
            }
        }
        (Method::Get, ["api", "hosts"]) => json(200, &*lock(&app.hosts)),
        (Method::Get, ["api", "stimulus"]) => {
            text(200, &lock(&app.plan).stimulus_targets().join("\n"))
        }
        (Method::Put, ["api", "settings"]) => {
            #[derive(Deserialize)]
            struct Settings {
                stimulate: Option<bool>,
                drawing: Option<bool>,
            }
            match read_json::<Settings>(request, MAX_BODY) {
                Ok(settings) => update(app, |plan| {
                    plan.stimulate = settings.stimulate.unwrap_or(plan.stimulate);
                    plan.drawing = settings.drawing.unwrap_or(plan.drawing);
                    Ok(())
                }),
                Err(reply) => reply,
            }
        }
        (Method::Get, ["api", "calibration"]) => calibration(app, |_| Ok(())),
        (Method::Post, ["api", "calibration", "start"]) => {
            match read_json::<calib::Target>(request, MAX_BODY) {
                Ok(calib::Target::Room { room })
                    if !lock(&app.plan).rooms.iter().any(|r| r.id == room) =>
                {
                    error(400, &format!("no room {room}"))
                }
                Ok(target) => calibration(app, |c| {
                    c.start(target);
                    Ok(())
                }),
                Err(reply) => reply,
            }
        }
        (Method::Post, ["api", "calibration", "cancel"]) => calibration(app, Calibrator::cancel),
        (Method::Delete, ["api", "calibration"]) => calibration(app, Calibrator::clear),
        (Method::Get, ["api", "listener"]) => match &app.config.listener {
            None => json(200, &serde_json::json!({ "configured": false })),
            Some(listener) => match listener.status() {
                Ok(status) => json(
                    200,
                    &serde_json::json!({ "configured": true, "host": listener.host, "status": status }),
                ),
                Err(e) => json(
                    200,
                    &serde_json::json!({ "configured": true, "host": listener.host, "error": e }),
                ),
            },
        },
        (Method::Post, ["api", "listener", "reboot"]) => on_listener(app, Listener::reboot),
        (Method::Post, ["api", "listener", "firmware"]) => {
            let mut image = Vec::new();
            let read = request
                .as_reader()
                .take(listener::MAX_IMAGE as u64 + 1)
                .read_to_end(&mut image);
            match read {
                Ok(_) => on_listener(app, |l| l.update(&image)),
                Err(e) => error(400, &format!("cannot read the image: {e}")),
            }
        }
        (Method::Post, ["api", "listener", "wifi"]) => {
            #[derive(Deserialize)]
            struct Wifi {
                #[serde(default)]
                backup: bool,
                ssid: String,
                password: String,
            }
            match read_json::<Wifi>(request, MAX_BODY) {
                Ok(w) => on_listener(app, |l| l.set_wifi(w.backup, &w.ssid, &w.password)),
                Err(reply) => reply,
            }
        }
        (Method::Get, ["api", "discover"]) => {
            // Copy the addresses and release the plan: discovery takes seconds.
            let known: Vec<_> = lock(&app.plan).known_macs().collect();
            json(200, &discover::discover(&app.config.sources, &known))
        }
        (_, ["api", ..]) => error(404, "unknown API call"),
        _ => text(404, "Not found"),
    }
}

/// Runs one action on the listener; 502 with its reason when it fails.
fn on_listener(app: &App, action: impl FnOnce(&Listener) -> Result<(), String>) -> Reply {
    match &app.config.listener {
        None => error(404, "no listener configured (--listener)"),
        Some(listener) => match action(listener) {
            Ok(()) => json(200, &serde_json::json!({ "ok": true })),
            Err(e) => error(502, &e),
        },
    }
}

/// Feeds a live report to the calibration recording in progress, then makes it current.
fn accept_report(app: &App, report: live::Report) -> Result<(), String> {
    live::validate(&report)?;
    {
        let mut calibrator = lock(&app.calibrator);
        calibrator.observe(&report);
        settle(app, &mut calibrator).map_err(|e| e.to_string())?;
    }
    lock(&app.live).update(report)
}

/// Saves a calibration recording whose time is up.
fn settle(app: &App, calibrator: &mut Calibrator) -> Result<(), PlanError> {
    if !calibrator.is_due() {
        return Ok(());
    }
    let (distances, listener_at) = {
        let plan = lock(&app.plan);
        let at = plan.listener_position().map(|(x, y)| [x as f32, y as f32]);
        (plan.listener_distances(), at)
    };
    calibrator.finish(&distances, listener_at)
}

/// Applies `change` to the calibration and answers with its state.
fn calibration(app: &App, change: impl FnOnce(&mut Calibrator) -> Result<(), PlanError>) -> Reply {
    let mut calibrator = lock(&app.calibrator);
    match settle(app, &mut calibrator).and_then(|()| change(&mut calibrator)) {
        Ok(()) => json(200, &calibrator.status()),
        Err(e) => error(500, &e.to_string()),
    }
}

/// Changes a copy of the plan, saves it and only then makes it current; answers with it.
fn update(app: &App, change: impl FnOnce(&mut Plan) -> Result<(), PlanError>) -> Reply {
    let mut current = lock(&app.plan);
    let mut plan = current.clone();
    let result = change(&mut plan).and_then(|()| plan.save(&app.config.data));
    match result {
        Ok(()) => {
            *current = plan;
            json(200, &*current)
        }
        Err(e @ PlanError::Invalid(_)) => error(400, &e.to_string()),
        Err(e) => error(500, &e.to_string()),
    }
}

fn read_json<T: serde::de::DeserializeOwned>(
    request: &mut Request,
    limit: u64,
) -> Result<T, Reply> {
    let mut body = String::new();
    request
        .as_reader()
        .take(limit)
        .read_to_string(&mut body)
        .map_err(|e| error(400, &format!("cannot read request: {e}")))?;
    serde_json::from_str(&body).map_err(|e| error(400, &format!("invalid JSON: {e}")))
}

fn header_value<'a>(request: &'a Request, name: &'static str) -> Option<&'a str> {
    request
        .headers()
        .iter()
        .find(|h| h.field.equiv(name))
        .map(|h| h.value.as_str())
}

/// Value of `name=<number>` in a query string.
fn query_u64(query: &str, name: &str) -> Option<u64> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(key, _)| *key == name)
        .and_then(|(_, value)| value.parse().ok())
}

fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name.as_bytes(), value.as_bytes()).expect("header is valid ASCII")
}

/// The file, or "not modified" when the browser already has this build's copy.
fn serve_asset(asset: &Asset, if_none_match: Option<&str>) -> Reply {
    let (status, body) = if if_none_match == Some(asset.etag.as_str()) {
        (304, Vec::new())
    } else {
        (200, asset.bytes.to_vec())
    };
    Response::from_data(body)
        .with_status_code(status)
        .with_header(header("Content-Type", asset.content_type))
        .with_header(header("Cache-Control", "no-cache"))
        .with_header(header("ETag", &asset.etag))
}

fn json(status: u16, value: &impl serde::Serialize) -> Reply {
    let body = serde_json::to_vec(value).expect("API types always serialise");
    Response::from_data(body)
        .with_status_code(status)
        .with_header(header("Content-Type", "application/json"))
}

fn error(status: u16, message: &str) -> Reply {
    json(status, &serde_json::json!({ "error": message }))
}

fn text(status: u16, message: &str) -> Reply {
    Response::from_data(message.as_bytes().to_vec())
        .with_status_code(status)
        .with_header(header("Content-Type", "text/plain; charset=utf-8"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_hosts() {
        let host = |mac: &str, ip: Option<&str>| Host {
            mac: mac.into(),
            ip: ip.map(str::to_owned),
            name: "plug".into(),
        };
        assert!(
            valid_hosts(&[
                host("aa:bb:cc:00:00:01", Some("192.168.2.5")),
                host("aa:bb:cc:00:00:02", None)
            ])
            .is_ok()
        );
        assert!(valid_hosts(&[host("AA:BB:CC:00:00:01", None)]).is_err());
        assert!(valid_hosts(&[host("aa:bb:cc:00:00:01", Some("<script>"))]).is_err());
    }

    #[test]
    fn without_allow_every_private_network_gets_in() {
        let args = |list: &[&str]| list.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let ip = |s: &str| s.parse::<IpAddr>().unwrap();
        let (lan, vpn, internet) = (ip("192.168.1.20"), ip("10.1.0.2"), ip("8.8.8.8"));

        let default = parse_args(args(&[]).into_iter()).unwrap().allow;
        assert!(default.permits(lan) && default.permits(vpn));
        assert!(!default.permits(internet));

        let named = parse_args(args(&["--allow", "192.168.1.0/24"]).into_iter())
            .unwrap()
            .allow;
        assert!(named.permits(lan));
        assert!(!named.permits(vpn), "a named list replaces the default");
    }

    #[test]
    fn reads_numbers_from_the_query() {
        assert_eq!(query_u64("since=12", "since"), Some(12));
        assert_eq!(query_u64("a=1&after=480", "after"), Some(480));
        assert_eq!(query_u64("since=abc", "since"), None);
        assert_eq!(query_u64("", "since"), None);
    }

    #[test]
    fn asset_tags_follow_the_content() {
        let a = Asset::new("a", b"one", "text/plain");
        let b = Asset::new("a", b"two", "text/plain");
        assert_ne!(a.etag, b.etag);
        assert_eq!(a.etag, Asset::new("b", b"one", "text/plain").etag);
        let fresh = serve_asset(&a, None);
        assert_eq!(fresh.status_code().0, 200);
        let cached = serve_asset(&a, Some(&a.etag));
        assert_eq!(cached.status_code().0, 304);
    }
}
