//! The live window: transmitters on the left, the selected link on the right.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use eframe::egui::{
    self, Align, Color32, ColorImage, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText,
    Sense, Shape, Stroke, TextureHandle, TextureOptions, Ui, Vec2,
};

use csi_view::link::{Link, LinkKey, TREND_SECONDS};
use csi_view::mac::Mac;
use csi_view::names::{NameBook, short_name};
use csi_view::recording;

use crate::reader::{NameStatus, PortStatus, Shared};
use crate::theme::{self, Palette};

/// Full scale of the bars and charts, in percent. Home test 26/11/2026: a person walking
/// across a link gave up to ~37% variation and ~17% turbulence std; a still room 3-8% and 1-6%.
const VARIATION_FULL_SCALE: f32 = 40.0;
const TURBULENCE_FULL_SCALE: f32 = 20.0;
const LIST_WIDTH: f32 = 470.0;

pub struct CsiApp {
    shared: Arc<Mutex<Shared>>,
    names: Arc<Mutex<NameStatus>>,
    selected: Option<LinkKey>,
    heatmap: Option<TextureHandle>,
    recordings_dir: PathBuf,
}

impl CsiApp {
    pub fn new(
        shared: Arc<Mutex<Shared>>,
        names: Arc<Mutex<NameStatus>>,
        recordings_dir: PathBuf,
    ) -> Self {
        Self {
            shared,
            names,
            selected: None,
            heatmap: None,
            recordings_dir,
        }
    }
}

fn now() -> f64 {
    recording::now_unix_ms() as f64 / 1000.0
}

fn card(p: &Palette) -> Frame {
    Frame::new()
        .fill(p.surface)
        .corner_radius(CornerRadius::same(16))
        .inner_margin(Margin::same(12))
}

/// Display name and secondary line for a link.
/// Title and detail line for a link. The title uses the same short names as the
/// listener's display ("router -> tapo170"); the detail line has the full name, MAC and IP.
fn describe(names: &NameStatus, key: &LinkKey) -> (String, String) {
    let empty = NameBook::default();
    let book = match names {
        NameStatus::Ready(book) => book,
        _ => &empty,
    };
    let short = |mac: &Mac| {
        book.lookup(mac)
            .map(short_name)
            .unwrap_or_else(|| book.label(mac))
    };
    let title = match &key.destination {
        Some(to) => format!("{} -> {}", short(&key.mac), short(to)),
        None => short(&key.mac),
    };
    let (full, ip) = book
        .lookup(&key.mac)
        .map(|d| (d.name.clone(), d.ip.clone().unwrap_or_default()))
        .unwrap_or_default();
    (
        title,
        format!("{full}   {}   {ip}   {}", key.mac, key.family.label()),
    )
}

/// Small line chart of one trend series, 0..full_scale.
fn sparkline(
    ui: &mut Ui,
    p: &Palette,
    size: Vec2,
    values: &[(f64, Option<f32>)],
    now: f64,
    full_scale: f32,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(6), p.background);
    let x_of = |t: f64| rect.right() - ((now - t) / TREND_SECONDS) as f32 * rect.width();
    let y_of =
        |v: f32| rect.bottom() - (v / full_scale).clamp(0.0, 1.0) * (rect.height() - 2.0) - 1.0;
    let mut run: Vec<Pos2> = Vec::new();
    for &(t, v) in values {
        match v {
            Some(v) => run.push(Pos2::new(x_of(t), y_of(v))),
            None => {
                if run.len() > 1 {
                    painter.add(Shape::line(
                        std::mem::take(&mut run),
                        Stroke::new(2.0, p.accent),
                    ));
                }
                run.clear();
            }
        }
    }
    if run.len() > 1 {
        painter.add(Shape::line(run, Stroke::new(2.0, p.accent)));
    }
}

/// Colour range for the heatmap: 2nd and 98th percentile of the non-zero values,
/// so a few outliers or null sub-carriers do not flatten the picture.
fn display_range(values: impl Iterator<Item = f32>) -> (f32, f32) {
    let mut v: Vec<f32> = values.filter(|&x| x > 0.0).collect();
    if v.len() < 2 {
        return (0.0, 1.0);
    }
    v.sort_by(f32::total_cmp);
    let at = |q: f32| v[((v.len() - 1) as f32 * q) as usize];
    let (low, high) = (at(0.02), at(0.98));
    if high > low {
        (low, high)
    } else {
        (0.0, high.max(1.0))
    }
}

fn variation_series(link: &Link) -> Vec<(f64, Option<f32>)> {
    link.trend
        .iter()
        .map(|p| (p.t, p.stats.amplitude_variation))
        .collect()
}

fn turbulence_series(link: &Link) -> Vec<(f64, Option<f32>)> {
    link.trend
        .iter()
        .map(|p| (p.t, p.stats.turbulence_std))
        .collect()
}

fn fmt_opt(v: Option<f32>) -> String {
    v.map_or_else(|| "–".to_owned(), |v| format!("{v:.1}"))
}

impl CsiApp {
    fn top_bar(&mut self, ui: &mut Ui, p: &Palette, s: &mut Shared) {
        ui.horizontal(|ui| {
            ui.label(RichText::new("csi-view").size(20.0).strong());
            ui.add_space(12.0);
            let (dot, text) = match &s.status {
                PortStatus::Connected if s.listener_resets > 0 => (
                    Color32::from_rgb(70, 190, 110),
                    format!(
                        "{} connected (listener restarted {}× after going silent)",
                        s.port, s.listener_resets
                    ),
                ),
                PortStatus::Connected => (
                    Color32::from_rgb(70, 190, 110),
                    format!("{} connected", s.port),
                ),
                PortStatus::Connecting => (p.text_secondary, format!("{} connecting", s.port)),
                PortStatus::Error(e) => {
                    (Color32::from_rgb(230, 80, 70), format!("{}: {e}", s.port))
                }
            };
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(dot_rect.center(), 5.0, dot);
            ui.label(text);
            if let Some(info) = &s.info {
                ui.add_space(12.0);
                ui.label(
                    RichText::new(format!(
                        "{} {}   channel {}   listener {}",
                        info.firmware, info.version, info.channel, info.listener
                    ))
                    .color(p.text_secondary),
                );
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let recording = s.recording.active.is_some();
                let label = if recording {
                    "Stop recording"
                } else {
                    "Record"
                };
                let button = egui::Button::new(RichText::new(label).color(Color32::WHITE)).fill(
                    if recording {
                        Color32::from_rgb(200, 60, 55)
                    } else {
                        p.accent
                    },
                );
                if ui.add(button).clicked() {
                    s.recording.wanted = if recording {
                        None
                    } else {
                        let name = format!("csi-{}.log", recording::now_unix_ms() / 1000);
                        Some(self.recordings_dir.join(name))
                    };
                }
                if let Some(path) = &s.recording.active {
                    ui.label(
                        RichText::new(format!("{}  {} lines", path.display(), s.recording.lines))
                            .color(p.text_secondary)
                            .monospace(),
                    );
                }
                if let Some(e) = &s.recording.error {
                    ui.label(RichText::new(e).color(Color32::from_rgb(230, 80, 70)));
                }
                if let Some(stat) = &s.stat {
                    ui.label(
                        RichText::new(format!(
                            "uptime {} s   lost since boot: {} queue, {} usb",
                            stat.uptime_ms / 1000,
                            stat.dropped,
                            stat.serial_dropped
                        ))
                        .color(p.text_secondary)
                        .monospace(),
                    );
                }
            });
        });
    }

    fn link_list(&mut self, ui: &mut Ui, p: &Palette, s: &Shared, names: &NameStatus, t: f64) {
        let mut links: Vec<&Link> = s.links.iter().collect();
        let windows: Vec<_> = links.iter().map(|l| (l.key, l.window(t))).collect();
        let fps_of = |k: &LinkKey| {
            windows
                .iter()
                .find(|(key, _)| key == k)
                .map_or(0.0, |(_, w)| w.frames_per_second)
        };
        links.sort_by(|a, b| {
            fps_of(&b.key)
                .total_cmp(&fps_of(&a.key))
                .then(a.key.cmp(&b.key))
        });
        let total: f32 = windows.iter().map(|(_, w)| w.frames_per_second).sum();
        if self.selected.is_none() {
            // Start on the busiest link, so the detail pane is never empty once data flows.
            self.selected = links.first().map(|l| l.key);
        }

        ui.horizontal(|ui| {
            ui.label(RichText::new("Transmitters").size(17.0).strong());
            ui.label(
                RichText::new(format!("{} heard   {total:.0} frames/s", links.len()))
                    .color(p.text_secondary)
                    .monospace(),
            );
        });
        let names_note = match names {
            NameStatus::Loading => Some("reading names from the router…".to_owned()),
            NameStatus::Failed(e) => Some(format!("names unavailable: {e}")),
            NameStatus::Ready(_) | NameStatus::Disabled => None,
        };
        if let Some(note) = names_note {
            ui.label(RichText::new(note).color(p.text_secondary));
        }
        ui.label(
            RichText::new("bar and line: amplitude variation over the last 2 s and 2 min")
                .color(p.text_secondary)
                .small(),
        );
        ui.add_space(4.0);

        egui::ScrollArea::vertical().show(ui, |ui| {
            for link in links {
                let w = link.window(t);
                let stale = w.frames_per_second == 0.0;
                let selected = self.selected == Some(link.key);
                let (name, detail) = describe(names, &link.key);
                let fill = if selected {
                    p.accent.gamma_multiply(0.25)
                } else {
                    p.surface
                };
                let response = Frame::new()
                    .fill(fill)
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(10, 6))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            // Numbers first, from the right; the name gets what is left and
                            // is cut with an ellipsis rather than running under the numbers.
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let rssi = if stale {
                                    "   –".to_owned()
                                } else {
                                    format!("{:>4.0}", w.rssi)
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "{:>5.1}/s {rssi} dBm {:>5}%",
                                        w.frames_per_second,
                                        fmt_opt(w.amplitude_variation)
                                    ))
                                    .monospace(),
                                );
                                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                    let name_text = RichText::new(&name).strong();
                                    let name_text = if stale {
                                        name_text.color(p.text_secondary)
                                    } else {
                                        name_text
                                    };
                                    ui.add(egui::Label::new(name_text).truncate())
                                        .on_hover_text(&name);
                                });
                            });
                        });
                        ui.label(
                            RichText::new(detail)
                                .color(p.text_secondary)
                                .small()
                                .monospace(),
                        );
                        let width = ui.available_width();
                        let (bar, _) =
                            ui.allocate_exact_size(Vec2::new(width, 5.0), Sense::hover());
                        ui.painter()
                            .rect_filled(bar, CornerRadius::same(2), p.track);
                        if let Some(v) = w.amplitude_variation {
                            let mut filled = bar;
                            filled.set_width(
                                bar.width() * (v / VARIATION_FULL_SCALE).clamp(0.0, 1.0),
                            );
                            ui.painter()
                                .rect_filled(filled, CornerRadius::same(2), p.accent);
                        }
                        sparkline(
                            ui,
                            p,
                            Vec2::new(width, 26.0),
                            &variation_series(link),
                            t,
                            VARIATION_FULL_SCALE,
                        );
                    })
                    .response;
                if response.interact(Sense::click()).clicked() {
                    self.selected = Some(link.key);
                }
                ui.add_space(4.0);
            }
        });
    }

    fn heatmap(&mut self, ui: &mut Ui, p: &Palette, link: &Link, size: Vec2) {
        let history = &link.history;
        let width = history.len().max(1);
        let height = link.key.subcarriers.max(1);
        // A sparse sample of the values is enough for percentiles and keeps this cheap.
        let (low, high) = display_range(
            history
                .iter()
                .flat_map(|s| s.shape.iter().copied())
                .step_by(7),
        );
        let mut pixels = vec![p.ramp[0]; width * height];
        for (x, sample) in history.iter().enumerate() {
            for (k, &v) in sample.shape.iter().enumerate().take(height) {
                // Row 0 at the top is the highest sub-carrier.
                pixels[(height - 1 - k) * width + x] = theme::ramp(p, (v - low) / (high - low));
            }
        }
        let image = ColorImage::new([width, height], pixels);
        match &mut self.heatmap {
            Some(tex) => tex.set(image, TextureOptions::NEAREST),
            None => {
                self.heatmap = Some(ui.ctx().load_texture(
                    "heatmap",
                    image,
                    TextureOptions::NEAREST,
                ))
            }
        }
        let tex = self.heatmap.as_ref().expect("texture was just created");
        let response = ui.add(
            egui::Image::new(tex)
                .maintain_aspect_ratio(false)
                .fit_to_exact_size(size)
                .corner_radius(CornerRadius::same(8)),
        );
        if let Some(pos) = response.hover_pos() {
            let rect: Rect = response.rect;
            let fx = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 0.999);
            let fy = ((pos.y - rect.top()) / rect.height()).clamp(0.0, 0.999);
            let x = (fx * width as f32) as usize;
            let k = height - 1 - (fy * height as f32) as usize;
            if let (Some(sample), Some(last)) = (history.get(x), history.back()) {
                let v = sample.shape.get(k).copied().unwrap_or(0.0);
                response.on_hover_text(format!(
                    "sub-carrier {k} of {height}\n{:.1} s ago\n|H| / mean = {v:.2}",
                    last.t - sample.t
                ));
            }
        }
    }

    fn detail(&mut self, ui: &mut Ui, p: &Palette, s: &Shared, names: &NameStatus, t: f64) {
        let Some(link) = self.selected.and_then(|k| s.links.get(&k)) else {
            ui.centered_and_justified(|ui| {
                ui.label(RichText::new("Select a transmitter on the left").color(p.text_secondary));
            });
            return;
        };
        let (name, detail) = describe(names, &link.key);
        let w = link.window(t);
        ui.label(RichText::new(name).size(22.0).strong());
        ui.label(RichText::new(detail).color(p.text_secondary).monospace());
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            for (label, value) in [
                ("frames/s", format!("{:.1}", w.frames_per_second)),
                (
                    "RSSI dBm",
                    if w.frames_per_second > 0.0 {
                        format!("{:.0}", w.rssi)
                    } else {
                        "–".to_owned()
                    },
                ),
                ("amplitude variation %", fmt_opt(w.amplitude_variation)),
                ("turbulence std %", fmt_opt(w.turbulence_std)),
                ("frames total", link.total_frames.to_string()),
            ] {
                card(p).show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.set_min_width(130.0);
                        ui.label(RichText::new(label).color(p.text_secondary).small());
                        ui.label(RichText::new(value).size(24.0).monospace());
                    });
                });
            }
        });
        ui.add_space(8.0);

        let span = match (link.history.front(), link.history.back()) {
            (Some(a), Some(b)) => b.t - a.t,
            _ => 0.0,
        };
        card(p).show(ui, |ui| {
            ui.label(RichText::new("Amplitude per sub-carrier").strong());
            ui.label(
                RichText::new(format!(
                    "last {} frames ({span:.0} s), oldest on the left; colour = |H| divided by the frame mean, stretched to the 2nd-98th percentile",
                    link.history.len()
                ))
                .color(p.text_secondary)
                .small(),
            );
            let size = Vec2::new(ui.available_width(), 260.0);
            self.heatmap(ui, p, link, size);
        });
        ui.add_space(8.0);

        for (title, series, full) in [
            (
                "Amplitude variation, % (last 2 min)",
                variation_series(link),
                VARIATION_FULL_SCALE,
            ),
            (
                "Turbulence std, % (last 2 min)",
                turbulence_series(link),
                TURBULENCE_FULL_SCALE,
            ),
        ] {
            card(p).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong());
                    ui.label(
                        RichText::new(format!("scale 0 to {full}, right edge = now"))
                            .color(p.text_secondary)
                            .small(),
                    );
                });
                let width = ui.available_width();
                sparkline(ui, p, Vec2::new(width, 90.0), &series, t, full);
            });
            ui.add_space(8.0);
        }
    }
}

impl eframe::App for CsiApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let p = theme::palette(ui.ctx());
        let t = now();
        let shared = Arc::clone(&self.shared);
        let names = Arc::clone(&self.names);
        let mut s = shared.lock().expect("shared state poisoned");
        let names = names.lock().expect("name state poisoned");

        egui::Panel::top("top")
            .frame(
                Frame::new()
                    .fill(p.background)
                    .inner_margin(Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| self.top_bar(ui, &p, &mut s));
        egui::Panel::left("links")
            .exact_size(LIST_WIDTH)
            .frame(
                Frame::new()
                    .fill(p.background)
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ui, |ui| self.link_list(ui, &p, &s, &names, t));
        egui::CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(p.background)
                    .inner_margin(Margin::symmetric(16, 8)),
            )
            .show(ui, |ui| self.detail(ui, &p, &s, &names, t));

        drop(s);
        ui.ctx().request_repaint_after(Duration::from_millis(100));
    }
}
