//! Offline statistics on a recording made by `csi-view --record`.
//!
//! ```text
//! csi-stats <recording> [--names] [--min-fps N] [--segment LABEL=START-END]...
//! ```
//! START and END are seconds from the first recorded line. Without segments the
//! whole recording is one segment. `--names` reads device names from the router.
//! `--csv FILE` also writes every trend point (one row per link every 0.5 s).

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::process::ExitCode;

use csi_view::link::{LinkKey, LinkTable, TrendPoint};
use csi_view::names::NameBook;
use csi_view::protocol::{Record, parse_line};
use csi_view::recording;

struct Segment {
    label: String,
    start: f64,
    end: f64,
}

struct Options {
    path: String,
    segments: Vec<Segment>,
    names: bool,
    router: String,
    min_fps: f32,
    csv: Option<String>,
}

fn parse_args() -> Result<Options, String> {
    let mut args = std::env::args().skip(1);
    let mut path = None;
    let mut segments = Vec::new();
    let mut names = false;
    let mut router = csi_view::names::DEFAULT_ROUTER.to_owned();
    let mut min_fps = 1.0;
    let mut csv = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--names" => names = true,
            "--router" => router = args.next().ok_or("--router needs an ssh host")?,
            "--csv" => csv = Some(args.next().ok_or("--csv needs a file")?),
            "--min-fps" => {
                let v = args.next().ok_or("--min-fps needs a value")?;
                min_fps = v.parse().map_err(|_| format!("bad --min-fps {v:?}"))?;
            }
            "--segment" => {
                let v = args.next().ok_or("--segment needs LABEL=START-END")?;
                let bad = || format!("bad --segment {v:?}, expected LABEL=START-END");
                let (label, range) = v.split_once('=').ok_or_else(bad)?;
                let (start, end) = range.split_once('-').ok_or_else(bad)?;
                segments.push(Segment {
                    label: label.to_owned(),
                    start: start.parse().map_err(|_| bad())?,
                    end: end.parse().map_err(|_| bad())?,
                });
            }
            other if path.is_none() && !other.starts_with("--") => path = Some(other.to_owned()),
            other => return Err(format!("unexpected argument {other:?}")),
        }
    }
    Ok(Options {
        path: path.ok_or(
            "usage: csi-stats <recording> [--names [--router SSH_HOST]] [--min-fps N] [--segment LABEL=START-END]...",
        )?,
        segments,
        names,
        router,
        min_fps,
        csv,
    })
}

/// Replays the recording. Returns the link table, the time of the first line and the duration.
fn replay(path: &str) -> Result<(LinkTable, f64, f64), String> {
    let file = File::open(path).map_err(|e| format!("cannot open {path}: {e}"))?;
    let mut table = LinkTable::with_trend_seconds(f64::INFINITY);
    let mut first = None;
    let mut last = 0.0;
    let mut bad = 0usize;
    for line in BufReader::new(file).lines() {
        let line = line.map_err(|e| format!("reading {path}: {e}"))?;
        let Some((t, raw)) = recording::parse_line(&line) else {
            bad += 1;
            continue;
        };
        first.get_or_insert(t);
        last = t;
        match parse_line(raw) {
            Ok(Some(Record::Csi(frame))) => table.push(t, &frame),
            Ok(_) => {}
            Err(_) => bad += 1, // partial lines happen when the port is opened mid-line
        }
        table.tick(t);
    }
    let first = first.ok_or_else(|| format!("{path} has no recorded lines"))?;
    if bad > 0 {
        eprintln!("note: {bad} malformed lines skipped");
    }
    Ok((table, first, last - first))
}

fn mean_and_p90(values: &mut [f32]) -> Option<(f32, f32)> {
    if values.is_empty() {
        return None;
    }
    values.sort_by(f32::total_cmp);
    let mean = values.iter().sum::<f32>() / values.len() as f32;
    let p90 = values[((values.len() - 1) as f32 * 0.9).round() as usize];
    Some((mean, p90))
}

fn fmt_pair(v: Option<(f32, f32)>) -> String {
    v.map_or_else(
        || "      -      ".to_owned(),
        |(m, p)| format!("{m:5.2} / {p:5.2}"),
    )
}

/// One link in one segment: key, fps, rssi, (mean, p90) of turbulence std and amplitude variation.
type Row = (LinkKey, f32, f32, Option<(f32, f32)>, Option<(f32, f32)>);

fn print_segment(table: &LinkTable, names: &NameBook, t0: f64, seg: &Segment, min_fps: f32) {
    println!("\n== {} ({:.0}-{:.0} s) ==", seg.label, seg.start, seg.end);
    println!(
        "{:<60} {:<17} {:>3} {:>6} {:>6} {:>15} {:>15}",
        "link (transmitter -> receiver)",
        "mac",
        "phy",
        "fps",
        "rssi",
        "turb std m/p90",
        "amp var m/p90"
    );
    let mut rows: Vec<Row> = Vec::new();
    for link in table.iter() {
        let points: Vec<&TrendPoint> = link
            .trend
            .iter()
            .filter(|p| p.t - t0 >= seg.start && p.t - t0 < seg.end)
            .collect();
        if points.is_empty() {
            continue;
        }
        let n = points.len() as f32;
        let fps = points
            .iter()
            .map(|p| p.stats.frames_per_second)
            .sum::<f32>()
            / n;
        if fps < min_fps {
            continue;
        }
        let heard: Vec<f32> = points
            .iter()
            .filter(|p| p.stats.frames_per_second > 0.0)
            .map(|p| p.stats.rssi)
            .collect();
        let rssi = heard.iter().sum::<f32>() / heard.len().max(1) as f32;
        let mut turb: Vec<f32> = points
            .iter()
            .filter_map(|p| p.stats.turbulence_std)
            .collect();
        let mut var: Vec<f32> = points
            .iter()
            .filter_map(|p| p.stats.amplitude_variation)
            .collect();
        rows.push((
            link.key,
            fps,
            rssi,
            mean_and_p90(&mut turb),
            mean_and_p90(&mut var),
        ));
    }
    rows.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (key, fps, rssi, turb, var) in rows {
        let name = link_name(names, &key);
        println!(
            "{:<60} {:<17} {:>3} {:>6.1} {:>6.1} {:>15} {:>15}",
            name,
            key.mac.to_string(),
            key.family.label(),
            fps,
            rssi,
            fmt_pair(turb),
            fmt_pair(var)
        );
    }
}

fn link_name(names: &NameBook, key: &LinkKey) -> String {
    match key.destination {
        Some(d) => format!("{} -> {}", names.label(&key.mac), names.label(&d)),
        None => names.label(&key.mac),
    }
}

fn write_csv(path: &str, table: &LinkTable, names: &NameBook, t0: f64) -> std::io::Result<()> {
    use std::io::Write;
    let mut out = std::io::BufWriter::new(File::create(path)?);
    writeln!(
        out,
        "t_s,mac,phy,name,fps,rssi,turbulence_std,amplitude_variation"
    )?;
    for link in table.iter() {
        let name = link_name(names, &link.key).replace(',', ";");
        for p in &link.trend {
            let opt = |v: Option<f32>| v.map_or(String::new(), |v| format!("{v:.3}"));
            writeln!(
                out,
                "{:.1},{},{},{},{:.1},{:.1},{},{}",
                p.t - t0,
                link.key.mac,
                link.key.family.label(),
                name,
                p.stats.frames_per_second,
                p.stats.rssi,
                opt(p.stats.turbulence_std),
                opt(p.stats.amplitude_variation)
            )?;
        }
    }
    out.flush()
}

fn main() -> ExitCode {
    let options = match parse_args() {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(2);
        }
    };
    let (table, t0, duration) = match replay(&options.path) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::FAILURE;
        }
    };
    let names = if options.names {
        NameBook::fetch_from_router(&options.router).unwrap_or_else(|e| {
            eprintln!("note: names unavailable ({e})");
            NameBook::default()
        })
    } else {
        NameBook::default()
    };
    println!("recording: {} ({duration:.0} s)", options.path);
    println!(
        "turb std = std over 2 s of per-frame std/mean |H| (%); amp var = mean per-sub-carrier std of normalised |H| over 2 s (%)"
    );
    let whole = [Segment {
        label: "whole recording".to_owned(),
        start: 0.0,
        end: duration + 1.0,
    }];
    let segments = if options.segments.is_empty() {
        &whole[..]
    } else {
        &options.segments[..]
    };
    if let Some(path) = &options.csv
        && let Err(e) = write_csv(path, &table, &names, t0)
    {
        eprintln!("cannot write {path}: {e}");
        return ExitCode::FAILURE;
    }
    for seg in segments {
        print_segment(&table, &names, t0, seg, options.min_fps);
    }
    ExitCode::SUCCESS
}
