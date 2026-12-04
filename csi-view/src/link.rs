//! Per-link statistics. A link is one (transmitter, receiver) pair as heard by this listener.
//!
//! Two measures of change over time. Both divide by the frame's own mean, so a change of
//! receiver gain (AGC) alone does not show; what remains is the rounding of the CSI to
//! 8-bit integers, a floor of about 29% / mean |H| on the amplitude variation (1% at a
//! mean of 25, 4% at 7) that does move with the gain.
//! - **turbulence std**: per frame, turbulence = std/mean of |H| across sub-carriers
//!   (the ESPectre measure); over a window we take its standard deviation. In percent.
//! - **amplitude variation**: each frame's |H| is divided by its own mean; then, per
//!   sub-carrier, the standard deviation over the window; averaged over sub-carriers.
//!   In percent.
//!
//! The window is [`WINDOW_SECONDS`] long for a link that fills it; a link heard only now
//! and then (a weak or quiet device) gets a longer one, see [`Link::window`].

use std::collections::{HashMap, VecDeque};

use crate::mac::Mac;
use crate::protocol::{CsiFrame, PhyFormat};

/// Most frames kept per link, for the heatmap.
pub const HISTORY_FRAMES: usize = 2400;
/// Frames older than this are dropped too. Without it a device heard once a second kept
/// 40 minutes of frames and a hundred such links a hundred megabytes, for nothing: the
/// longest window, the stimulus check and the charts all look back less than this.
pub const HISTORY_SECONDS: f64 = TREND_SECONDS;
const _: () = assert!(HISTORY_SECONDS >= MAX_WINDOW_SECONDS);
/// Window for rates and change measures, for a link with at least [`WINDOW_FRAMES`]
/// frames in it.
pub const WINDOW_SECONDS: f64 = 2.0;
/// Frames a change measure needs. A link with fewer in [`WINDOW_SECONDS`] gets a window
/// stretched back until it holds this many, so every measure comes from at least 10
/// frames whatever the rate: a standard deviation over 10 values is uncertain by about a
/// quarter (1/√(2·9)), over 5 by more than a third.
pub const WINDOW_FRAMES: usize = 10;
/// The longest a window is stretched. A link slower than [`WINDOW_FRAMES`] frames in this
/// time is still reported as heard, with its rate and signal, but without change measures.
pub const MAX_WINDOW_SECONDS: f64 = 60.0;
/// Trend points are sampled at this interval; by default kept for `TREND_SECONDS`.
pub const TREND_STEP_SECONDS: f64 = 0.5;
pub const TREND_SECONDS: f64 = 120.0;
/// Links silent for this long are forgotten.
pub const FORGET_SECONDS: f64 = 300.0;
/// A clock found this far behind the last trend point has been set back.
const CLOCK_STEP_SECONDS: f64 = 1.0;

/// PHY family: the sub-carrier layout differs between them, so they are kept apart.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Family {
    Legacy,
    Ht,
    He,
}

impl Family {
    pub fn of(format: PhyFormat) -> Self {
        match format {
            PhyFormat::Dsss11b | PhyFormat::Ofdm11g | PhyFormat::Other(_) => Self::Legacy,
            PhyFormat::Ht | PhyFormat::Vht => Self::Ht,
            PhyFormat::HeSu | PhyFormat::HeMu | PhyFormat::HeErSu | PhyFormat::HeTb => Self::He,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Legacy => "11g",
            Self::Ht => "HT",
            Self::He => "HE",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct LinkKey {
    pub mac: Mac,
    /// Receiver of the frames. An AP uses different antennas and beamforming per client,
    /// so each (transmitter, receiver) pair is its own channel.
    pub destination: Option<Mac>,
    pub family: Family,
    pub subcarriers: usize,
}

/// One frame as kept in the history.
#[derive(Clone, Debug)]
pub struct Sample {
    /// Host time, seconds.
    pub t: f64,
    pub rssi: i8,
    /// |H| divided by its mean over non-empty sub-carriers, frequency order.
    pub shape: Vec<f32>,
    pub turbulence: f32,
}

/// Change measures over the last window.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WindowStats {
    /// Length of the window the numbers come from: [`WINDOW_SECONDS`], or more for a link
    /// with few frames. 0 when no frame was heard.
    pub seconds: f32,
    pub frames_per_second: f32,
    pub rssi: f32,
    /// None when even the longest window has too few frames.
    pub turbulence_std: Option<f32>,
    pub amplitude_variation: Option<f32>,
}

#[derive(Clone, Copy, Debug)]
pub struct TrendPoint {
    pub t: f64,
    pub stats: WindowStats,
}

#[derive(Debug)]
pub struct Link {
    pub key: LinkKey,
    pub total_frames: u64,
    pub last_seen: f64,
    pub history: VecDeque<Sample>,
    pub trend: VecDeque<TrendPoint>,
}

impl Link {
    fn new(key: LinkKey) -> Self {
        Self {
            key,
            total_frames: 0,
            last_seen: 0.0,
            // Not reserved up front: most links never get near HISTORY_FRAMES.
            history: VecDeque::new(),
            trend: VecDeque::new(),
        }
    }

    fn push(&mut self, t: f64, frame: &CsiFrame, amplitudes: &[f32]) {
        let (mean, turbulence) = mean_and_turbulence(amplitudes);
        if mean <= 0.0 {
            // Too few usable sub-carriers: as a sample it would read as a wild change.
            return;
        }
        let shape = amplitudes.iter().map(|a| a / mean).collect();
        if self.history.len() == HISTORY_FRAMES {
            self.history.pop_front();
        }
        while self
            .history
            .front()
            .is_some_and(|s| t - s.t > HISTORY_SECONDS)
        {
            self.history.pop_front();
        }
        self.history.push_back(Sample {
            t,
            rssi: frame.rssi,
            shape,
            turbulence,
        });
        self.total_frames += 1;
        self.last_seen = t;
    }

    /// Statistics over the window ending at `now`.
    ///
    /// The window is the last [`WINDOW_SECONDS`] when they hold at least [`WINDOW_FRAMES`]
    /// frames. Otherwise it is stretched back to the [`WINDOW_FRAMES`]-th newest frame, at
    /// most [`MAX_WINDOW_SECONDS`]: a device heard once every few seconds still gets a
    /// rate and a motion measure, only slower to react. With fewer frames than that in
    /// the longest window there is a rate and a signal, no measure.
    ///
    /// A stretched window whose newest frame is older than half of it is a link that
    /// stopped, not a sparse one (for frames arriving at random the chance is 1 in 500):
    /// it gets the plain short window, so it goes silent as fast as a busy link does.
    pub fn window(&self, now: f64) -> WindowStats {
        let newer_than = |seconds: f64| {
            let start = now - seconds;
            self.history.iter().rev().take_while(move |s| s.t > start)
        };
        let short = newer_than(WINDOW_SECONDS).count();
        if short >= WINDOW_FRAMES {
            return window_stats(newer_than(WINDOW_SECONDS), WINDOW_SECONDS, short as f64);
        }
        let recent: Vec<&Sample> = newer_than(MAX_WINDOW_SECONDS).take(WINDOW_FRAMES).collect();
        let Some(newest) = recent.first() else {
            return WindowStats::default();
        };
        let (seconds, frames) = if recent.len() == WINDOW_FRAMES {
            let oldest = recent[recent.len() - 1];
            // The oldest frame sits on the edge of the window it defines: counted whole,
            // the rate of a steady link would read 5% high on average. Counted as half
            // it is right for evenly spaced frames and 5% high for frames at random.
            (now - oldest.t, recent.len() as f64 - 0.5)
        } else {
            (MAX_WINDOW_SECONDS, recent.len() as f64)
        };
        let stopped = recent.len() == WINDOW_FRAMES && now - newest.t > seconds / 2.0;
        if seconds <= WINDOW_SECONDS || stopped {
            // `seconds` can be shorter than the short window only when the clock stepped.
            return window_stats(newer_than(WINDOW_SECONDS), WINDOW_SECONDS, short as f64);
        }
        window_stats(recent.into_iter(), seconds, frames)
    }
}

/// Statistics of `samples`, the frames of a window `seconds` long that counts as `frames`
/// frames for the rate.
fn window_stats<'a>(
    samples: impl Iterator<Item = &'a Sample>,
    seconds: f64,
    frames: f64,
) -> WindowStats {
    let recent: Vec<&Sample> = samples.collect();
    if recent.is_empty() {
        return WindowStats::default();
    }
    let n = recent.len() as f32;
    let rssi = recent.iter().map(|s| s.rssi as f32).sum::<f32>() / n;
    let stats = WindowStats {
        seconds: seconds as f32,
        frames_per_second: (frames / seconds) as f32,
        rssi,
        ..Default::default()
    };
    if recent.len() < WINDOW_FRAMES {
        return stats;
    }
    let turbulence: Vec<f32> = recent.iter().map(|s| s.turbulence).collect();
    let turbulence_std = sample_std(&turbulence) * 100.0;

    let width = recent[0].shape.len();
    let mut per_subcarrier = Vec::with_capacity(width);
    for k in 0..width {
        let column: Vec<f32> = recent.iter().map(|s| s.shape[k]).collect();
        let mean = column.iter().sum::<f32>() / n;
        if mean > 0.05 {
            per_subcarrier.push(sample_std(&column));
        }
    }
    let amplitude_variation = if per_subcarrier.is_empty() {
        None
    } else {
        Some(per_subcarrier.iter().sum::<f32>() / per_subcarrier.len() as f32 * 100.0)
    };
    WindowStats {
        turbulence_std: Some(turbulence_std),
        amplitude_variation,
        ..stats
    }
}

/// Mean |H| and std/mean over non-empty sub-carriers.
fn mean_and_turbulence(amplitudes: &[f32]) -> (f32, f32) {
    let used: Vec<f32> = amplitudes.iter().copied().filter(|&a| a > 0.0).collect();
    if used.len() < 8 {
        return (0.0, 0.0);
    }
    let mean = used.iter().sum::<f32>() / used.len() as f32;
    (mean, std_dev(&used) / mean)
}

/// Standard deviation of all the values there are (the sub-carriers of one frame).
fn std_dev(values: &[f32]) -> f32 {
    let n = values.len() as f32;
    let mean = values.iter().sum::<f32>() / n;
    (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n).sqrt()
}

/// Standard deviation estimated from a sample (the frames of a window): divided by n − 1,
/// or a window of 10 frames would read 5% lower than one of 160 on the same link.
fn sample_std(values: &[f32]) -> f32 {
    let n = values.len() as f32;
    if n < 2.0 {
        return 0.0;
    }
    let mean = values.iter().sum::<f32>() / n;
    (values.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / (n - 1.0)).sqrt()
}

/// All links heard, with periodic trend sampling.
#[derive(Debug)]
pub struct LinkTable {
    links: HashMap<LinkKey, Link>,
    next_trend: f64,
    trend_seconds: f64,
    /// Links silent for this long are forgotten; infinite when replaying a recording.
    forget_seconds: f64,
}

impl Default for LinkTable {
    fn default() -> Self {
        Self::with_trend_seconds(TREND_SECONDS)
    }
}

impl LinkTable {
    /// `trend_seconds` bounds the trend kept per link. Infinity keeps all of it and
    /// forgets no link, however long it stays silent: for replaying a recording.
    pub fn with_trend_seconds(trend_seconds: f64) -> Self {
        Self {
            links: HashMap::new(),
            next_trend: 0.0,
            trend_seconds,
            forget_seconds: if trend_seconds.is_finite() {
                FORGET_SECONDS
            } else {
                f64::INFINITY
            },
        }
    }

    pub fn push(&mut self, t: f64, frame: &CsiFrame) {
        let amplitudes = frame.amplitudes();
        let key = LinkKey {
            mac: frame.mac,
            destination: frame.destination,
            family: Family::of(frame.format),
            subcarriers: amplitudes.len(),
        };
        self.links
            .entry(key)
            .or_insert_with(|| Link::new(key))
            .push(t, frame, &amplitudes);
    }

    /// Samples trend points every `TREND_STEP_SECONDS` and forgets silent links.
    pub fn tick(&mut self, now: f64) {
        if now < self.next_trend - TREND_STEP_SECONDS - CLOCK_STEP_SECONDS {
            // The clock went back (it is the wall clock): what is stored is in the
            // future, and would be taken for current until the clock caught up.
            self.links.clear();
            self.next_trend = now;
        }
        if now < self.next_trend {
            return;
        }
        self.next_trend = now + TREND_STEP_SECONDS;
        let forget_seconds = self.forget_seconds;
        self.links.retain(|_, l| now - l.last_seen < forget_seconds);
        for link in self.links.values_mut() {
            let stats = link.window(now);
            link.trend.push_back(TrendPoint { t: now, stats });
            while link
                .trend
                .front()
                .is_some_and(|p| now - p.t > self.trend_seconds)
            {
                link.trend.pop_front();
            }
        }
    }

    /// Frames heard from `mac`, towards any receiver, after time `since`.
    pub fn transmitter_frames(&self, mac: Mac, since: f64) -> usize {
        self.links
            .values()
            .filter(|l| l.key.mac == mac)
            .map(|l| l.history.iter().rev().take_while(|s| s.t > since).count())
            .sum()
    }

    pub fn get(&self, key: &LinkKey) -> Option<&Link> {
        self.links.get(key)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Link> {
        self.links.values()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(mac: u8, values: &[i8]) -> CsiFrame {
        CsiFrame {
            seq: 0,
            timestamp_us: 0,
            mac: Mac([0, 0, 0, 0, 0, mac]),
            destination: None,
            rssi: -50,
            noise_floor: -95,
            format: PhyFormat::Ht,
            rate: 11,
            channel: 6,
            sig_len: 100,
            first_word_invalid: false,
            reported_len: (values.len() * 2) as u16,
            data: values.iter().flat_map(|&v| [v, 0]).collect(),
        }
    }

    #[test]
    fn transmitter_frames_counts_what_was_heard_since() {
        let values: Vec<i8> = (1..=64).map(|k| (k % 20 + 5) as i8).collect();
        let mut table = LinkTable::default();
        for i in 0..20 {
            table.push(10.0 + i as f64 * 0.1, &frame(1, &values));
        }
        let mac = Mac([0, 0, 0, 0, 0, 1]);
        assert_eq!(table.transmitter_frames(mac, 0.0), 20);
        assert_eq!(
            table.transmitter_frames(mac, 10.95),
            10,
            "10.0 … 10.9 are older"
        );
        assert_eq!(table.transmitter_frames(mac, 20.0), 0);
        assert_eq!(table.transmitter_frames(Mac([9; 6]), 0.0), 0);
    }

    /// A link with one frame every `period` seconds, the last one at `last`.
    fn steady(period: f64, last: f64, count: usize) -> LinkTable {
        let values: Vec<i8> = (1..=64).map(|k| (k % 20 + 5) as i8).collect();
        let mut table = LinkTable::default();
        for i in (0..count).rev() {
            table.push(last - i as f64 * period, &frame(1, &values));
        }
        table
    }

    fn only_window(table: &LinkTable, now: f64) -> WindowStats {
        table.iter().next().expect("one link").window(now)
    }

    #[test]
    fn a_full_short_window_is_used_as_it_is() {
        // 5 frames a second: 10 frames in the last 2 s.
        let w = only_window(&steady(0.2, 100.0, 50), 100.1);
        assert_eq!(w.seconds, WINDOW_SECONDS as f32);
        assert_eq!(w.frames_per_second, 5.0);
        assert!(w.turbulence_std.is_some());
    }

    #[test]
    fn few_frames_stretch_the_window() {
        // One frame every 2 s: the 10th newest is 18.5 s old.
        let w = only_window(&steady(2.0, 100.0, 30), 100.5);
        assert_eq!(w.seconds, 18.5);
        assert!((w.frames_per_second - 0.5).abs() < 0.02, "{w:?}");
        assert!(w.turbulence_std.is_some());

        // One frame every 10 s: 6 in the longest window. Heard, with a rate, but too few
        // frames to measure a change.
        let w = only_window(&steady(10.0, 100.0, 30), 101.0);
        assert_eq!(w.seconds, MAX_WINDOW_SECONDS as f32);
        assert_eq!(w.frames_per_second, 0.1);
        assert_eq!(w.turbulence_std, None);

        // The last of those frames leaves the longest window: silent.
        let w = only_window(&steady(10.0, 100.0, 1), 100.0 + MAX_WINDOW_SECONDS + 0.1);
        assert_eq!(w, WindowStats::default());
    }

    #[test]
    fn the_rate_of_a_slow_steady_link_is_right_on_average() {
        // Frames every 0.5 s; the window is read at every phase between two frames.
        let table = steady(0.5, 100.0, 100);
        let rates: Vec<f32> = (0..50)
            .map(|i| only_window(&table, 100.0 + i as f64 * 0.01).frames_per_second)
            .collect();
        let mean = rates.iter().sum::<f32>() / rates.len() as f32;
        assert!((mean - 2.0).abs() < 0.03, "mean {mean}");
    }

    #[test]
    fn a_link_that_stopped_goes_silent_like_before() {
        // 5 frames a second until t = 100, then nothing.
        let table = steady(0.2, 100.0, 50);
        // 1 s later the stretched window still has its newest frame in the first half.
        assert!(only_window(&table, 101.0).turbulence_std.is_some());
        // 2.5 s later the newest frame is older than half the window: stopped.
        assert_eq!(only_window(&table, 102.5), WindowStats::default());
        assert_eq!(only_window(&table, 140.0), WindowStats::default());
    }

    #[test]
    fn steady_channel_has_no_variation() {
        let values: Vec<i8> = (1..=64).map(|k| (k % 20 + 5) as i8).collect();
        let mut table = LinkTable::default();
        for i in 0..40 {
            table.push(i as f64 * 0.05, &frame(1, &values));
        }
        let link = table.iter().next().unwrap();
        let w = link.window(2.0);
        assert!((w.frames_per_second - 20.0).abs() < 0.6);
        assert_eq!(w.rssi, -50.0);
        assert!(w.turbulence_std.unwrap() < 1e-3);
        assert!(w.amplitude_variation.unwrap() < 1e-3);
    }

    #[test]
    fn changing_channel_shows_variation() {
        let a: Vec<i8> = (1..=64).map(|k| (k % 20 + 5) as i8).collect();
        let b: Vec<i8> = (1..=64).map(|k| ((k * 7) % 20 + 5) as i8).collect();
        let mut table = LinkTable::default();
        for i in 0..40 {
            let values = if i % 2 == 0 { &a } else { &b };
            table.push(i as f64 * 0.05, &frame(1, values));
        }
        let w = table.iter().next().unwrap().window(2.0);
        assert!(w.amplitude_variation.unwrap() > 10.0);
    }

    #[test]
    fn gain_change_alone_is_not_variation() {
        let a: Vec<i8> = (1..=64).map(|k| (k % 20 + 5) as i8).collect();
        let doubled: Vec<i8> = a.iter().map(|v| v * 2).collect();
        let mut table = LinkTable::default();
        for i in 0..40 {
            let values = if i % 2 == 0 { &a } else { &doubled };
            table.push(i as f64 * 0.05, &frame(1, values));
        }
        let w = table.iter().next().unwrap().window(2.0);
        assert!(w.amplitude_variation.unwrap() < 1e-3);
        assert!(w.turbulence_std.unwrap() < 1e-3);
    }

    #[test]
    fn links_are_split_by_transmitter() {
        let values: Vec<i8> = vec![10; 64];
        let mut table = LinkTable::default();
        table.push(0.0, &frame(1, &values));
        table.push(0.0, &frame(2, &values));
        table.push(0.1, &frame(1, &values));
        assert_eq!(table.iter().count(), 2);
    }

    #[test]
    fn a_slow_link_keeps_only_recent_frames() {
        let values: Vec<i8> = (1..=64).map(|k| (k % 20 + 5) as i8).collect();
        let mut table = LinkTable::default();
        // One frame a second for an hour, as a quiet smart plug sends.
        for second in 0..3600 {
            table.push(f64::from(second), &frame(1, &values));
        }
        let link = table.iter().next().unwrap();
        assert_eq!(link.total_frames, 3600);
        assert_eq!(link.history.len(), HISTORY_SECONDS as usize + 1);
        assert!(
            link.window(3599.0).amplitude_variation.is_some(),
            "the stretched window still finds its 10 frames"
        );
        assert_eq!(
            table.transmitter_frames(Mac([0, 0, 0, 0, 0, 1]), 3539.0),
            60
        );
    }

    #[test]
    fn a_replay_forgets_nothing() {
        let values: Vec<i8> = vec![10; 64];
        let mut table = LinkTable::with_trend_seconds(f64::INFINITY);
        table.push(0.0, &frame(1, &values));
        table.tick(0.1);
        table.tick(10.0 * FORGET_SECONDS);
        assert_eq!(table.iter().count(), 1);
    }

    #[test]
    fn a_clock_set_back_starts_again() {
        let table = &mut steady(0.2, 1000.0, 50);
        table.tick(1000.1);
        assert_eq!(table.iter().count(), 1);
        // One minute back: the stored frames are now in the future.
        table.tick(940.0);
        assert_eq!(table.iter().count(), 0);
        let values: Vec<i8> = (1..=64).map(|k| (k % 20 + 5) as i8).collect();
        table.push(940.2, &frame(1, &values));
        table.tick(940.6);
        assert_eq!(table.iter().next().unwrap().trend.len(), 1);
    }

    #[test]
    fn a_frame_with_no_usable_sub_carrier_is_not_a_sample() {
        let mut table = LinkTable::default();
        table.push(0.0, &frame(1, &[0; 64]));
        assert_eq!(table.iter().next().unwrap().history.len(), 0);
    }

    #[test]
    fn the_spread_of_a_window_is_a_sample_estimate() {
        assert_eq!(sample_std(&[1.0, 3.0]), 2.0_f32.sqrt());
        assert_eq!(std_dev(&[1.0, 3.0]), 1.0);
        assert_eq!(sample_std(&[5.0]), 0.0);
    }

    #[test]
    fn silent_links_are_forgotten() {
        let values: Vec<i8> = vec![10; 64];
        let mut table = LinkTable::default();
        table.push(0.0, &frame(1, &values));
        table.tick(FORGET_SECONDS + 1.0);
        assert_eq!(table.iter().count(), 0);
    }
}
