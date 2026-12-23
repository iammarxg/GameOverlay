//! Turns single frames into the numbers people read.
use crate::cards::is_long;
use crate::live::{Frames, Generation, Limit, Pc};
use std::collections::VecDeque;

/// One frame, as reported from outside the game. Times are in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    /// When the game handed it over.
    pub at: f64,
    /// Since the frame before it was handed over.
    pub ms: f32,
    /// Since the frame before it appeared on the screen. Only known when frames are followed that far.
    pub shown: Option<f32>,
    /// Made by the graphics driver rather than drawn by the game.
    pub generated: bool,
    /// How long the game worked on it before handing it over, and how long it then took to appear on the screen.
    pub work: Option<f32>,
    pub wait: Option<f32>,
    /// How long it took from input to screen, in the game's own words.
    pub latency: Option<f32>,
}

/// What is remembered of a frame.
struct Kept {
    at: f64,
    /// How long it lasted for whoever is watching.
    ms: f32,
    generated: bool,
    stutter: bool,
    /// In the game's own words, and worked out from outside.
    told: Option<f32>,
    latency: Option<f32>,
}

const GRAPH_POINTS: usize = 160;
/// Anything this long is a pause: a loading screen, or the game in the background.
const PAUSE: f32 = 2_000.0;

/// Notices games that hand frames over in bunches. With frame generation on a recent card, three frames can arrive within
/// 2 ms, then nothing for 30, while the card shows them evenly. The time between handing over says nothing then.
#[derive(Default)]
struct Bunches {
    last: VecDeque<f32>,
    found: bool,
}

impl Bunches {
    const LOOK: usize = 32;

    /// Anything shorter than this belongs with the frame before it.
    fn joined(&self) -> f32 {
        0.35 * self.mean()
    }
    fn mean(&self) -> f32 {
        self.last.iter().sum::<f32>() / self.last.len().max(1) as f32
    }
    /// True at the moment bunches begin or end.
    fn notice(&mut self, f: &Frame) -> bool {
        if self.last.len() == Self::LOOK {
            self.last.pop_front();
        }
        // A frame the driver made was never handed over by the game.
        self.last.push_back(if f.generated { 0.0 } else { f.ms });
        if self.last.len() < Self::LOOK {
            return false;
        }
        let short = self.joined();
        let (mut joined, mut run, mut longest) = (0, 0, 0);
        for ms in &self.last {
            run = if *ms < short { run + 1 } else { 0 };
            joined += usize::from(run > 0);
            longest = longest.max(run);
        }
        let before = self.found;
        // Many short frames in a row are no bunch: the game simply got faster, after a loading screen for example.
        self.found = joined * 4 >= Self::LOOK && longest < 6 || before && joined * 10 >= Self::LOOK;
        self.found != before
    }
}

pub struct Stats {
    /// What the graph, median and longest frame cover, in milliseconds.
    span: f64,
    /// What the average and the lows cover. Not everything, or one bad moment would stay forever. 0 is the whole game.
    low_span: f64,
    recent: VecDeque<Kept>,
    /// The time of the newest frame, whether it counted or not.
    now: f64,
    bunches: Bunches,
    /// When work began on the bunch that is coming in.
    began: Option<f64>,
    window: VecDeque<(f64, f32)>,
    lows: Histogram,
    stutters: u32,
    usual: f32,
    pub total: u64,
}

impl Default for Stats {
    fn default() -> Self {
        Stats {
            span: 10_000.0,
            low_span: 300_000.0,
            recent: VecDeque::new(),
            now: 0.0,
            bunches: Bunches::default(),
            began: None,
            window: VecDeque::new(),
            lows: Histogram::default(),
            stutters: 0,
            usual: 0.0,
            total: 0,
        }
    }
}

impl Stats {
    /// How far back to look: seconds for the graph, minutes for the lows, where 0 is the whole game.
    pub fn cover(&mut self, graph_seconds: f32, low_minutes: f32) {
        self.span = f64::from(graph_seconds) * 1000.0;
        let low = f64::from(low_minutes) * 60_000.0;
        if low != self.low_span {
            // Frames that were let go can't come back, so the lows start over.
            (self.low_span, self.lows) = (low, Histogram::default());
            self.window.clear();
        }
    }

    /// True when only the moment a frame appears on the screen says how smooth the game is.
    pub fn needs_screen(&self) -> bool {
        self.bunches.found
    }

    pub fn push(&mut self, f: Frame) {
        if !f.ms.is_finite() || f.ms <= 0.0 || f.ms > PAUSE {
            return;
        }
        self.now = f.at;
        if self.bunches.notice(&f) {
            if self.bunches.found {
                // The frames that gave it away were counted by the wrong clock.
                self.forget(Bunches::LOOK);
            }
            self.usual = self.bunches.mean();
            self.began = None;
        }
        let mut latency = f.work.zip(f.wait).map(|(work, wait)| work + wait).filter(|_| !f.generated);
        if self.bunches.found && !f.generated {
            // The frame the game drew itself comes last in its bunch, after the ones made to lead up to it.
            if f.ms >= self.bunches.joined() {
                self.began = f.work.map(|work| f.at - f64::from(work));
            } else if let Some(before) = self.recent.back_mut() {
                before.latency = None;
            }
            latency = self.began.zip(f.wait).map(|(began, wait)| (f.at - began) as f32 + wait);
        }
        // Without the time on the screen there is nothing to go by, and a guess would show up as a stutter.
        let Some(ms) = (if self.bunches.found { f.shown } else { Some(f.ms) }) else { return };
        if !ms.is_finite() || ms <= 0.0 || ms > PAUSE {
            return;
        }
        self.total += 1;
        let stutter = self.total > 60 && is_long(ms, self.usual);
        self.stutters += u32::from(stutter);
        // Follows slow changes, and barely moves for one long frame.
        self.usual = if self.usual == 0.0 { ms } else { self.usual + (ms - self.usual).clamp(-self.usual, self.usual) * 0.05 };
        let sane = |v: &f32| *v > 0.0 && *v < 1000.0;
        self.recent.push_back(Kept { at: f.at, ms, generated: f.generated, stutter, told: f.latency.filter(sane), latency: latency.filter(sane) });
        while self.recent.front().is_some_and(|o| f.at - o.at > self.span) {
            self.recent.pop_front();
        }
        self.lows.add(ms);
        if self.low_span == 0.0 {
            return;
        }
        self.window.push_back((f.at, ms));
        while let Some(&(at, ms)) = self.window.front() {
            if f.at - at <= self.low_span {
                break;
            }
            self.window.pop_front();
            self.lows.remove(ms);
        }
    }

    /// Takes the newest frames out of every number again.
    fn forget(&mut self, frames: usize) {
        for _ in 0..frames {
            let Some(k) = self.recent.pop_back() else { return };
            self.stutters -= u32::from(k.stutter);
            if self.low_span == 0.0 || self.window.pop_back().is_some() {
                self.lows.remove(k.ms);
            }
        }
    }

    fn last_second(&self) -> impl Iterator<Item = &Kept> {
        self.recent.iter().rev().take_while(move |f| self.now - f.at < 1000.0)
    }

    /// `drawn` is how many frames a second the game says it started, when it says so.
    pub fn read(&self, drawn: Option<f32>) -> Option<Frames> {
        let (mut n, mut own, mut time) = (0u32, 0u32, 0.0f32);
        for f in self.last_second() {
            n += 1;
            own += u32::from(!f.generated);
            time += f.ms;
        }
        if n < 2 || time <= 0.0 {
            return None;
        }
        let fps = n as f32 * 1000.0 / time;
        let (rendered, generation) = if own < n {
            let r = fps * own as f32 / n as f32;
            (Some(r), if own > 0 { Generation::On(fps / r) } else { Generation::Unknown })
        } else if let Some(d) = drawn.filter(|d| *d > 1.0) {
            if fps / d >= 1.5 { (Some(d), Generation::On(fps / d)) } else { (Some(fps), Generation::Off) }
        } else {
            (None, Generation::Unknown)
        };
        // Frame generation that spaces its frames itself hides when the game began each one. Only the game can tell then.
        let hidden = own == n && !self.bunches.found && matches!(generation, Generation::On(_));
        let mean = |of: fn(&Kept) -> Option<f32>| {
            let (n, sum) = self.last_second().filter_map(of).fold((0, 0.0), |(n, sum), v| (n + 1, sum + v));
            (n > 0).then(|| sum / n as f32)
        };
        let latency = mean(|f| f.told).or_else(|| mean(|f| f.latency).filter(|_| !hidden));
        let mut sorted: Vec<f32> = self.recent.iter().map(|f| f.ms).collect();
        sorted.sort_by(f32::total_cmp);
        Some(Frames {
            fps,
            rendered,
            generation,
            ms: time / n as f32,
            median: sorted[sorted.len() / 2],
            longest: sorted[sorted.len() - 1],
            average: self.lows.average().map(|ms| 1000.0 / ms),
            low1: self.lows.slowest(0.01, 1000).map(|ms| 1000.0 / ms),
            low01: self.lows.slowest(0.001, 10_000).map(|ms| 1000.0 / ms),
            stutters: self.stutters,
            latency,
        })
    }

    /// How uneven the last second was, as a share of the usual frame time.
    pub fn unevenness(&self) -> Option<f32> {
        let v: Vec<f32> = self.last_second().map(|f| f.ms).collect();
        if v.len() < 10 {
            return None;
        }
        let mean = v.iter().sum::<f32>() / v.len() as f32;
        Some((v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt() / mean)
    }

    /// The last few seconds as an even row of points. A long frame is never averaged away.
    pub fn graph(&self) -> Vec<f32> {
        let Some(last) = self.recent.back() else { return vec![] };
        let start = last.at - self.span;
        let mut points = vec![(0.0f32, 0u32, 0.0f32); GRAPH_POINTS];
        for f in &self.recent {
            let i = (((f.at - start) / self.span * GRAPH_POINTS as f64) as usize).min(GRAPH_POINTS - 1);
            let p = &mut points[i];
            *p = (p.0 + f.ms, p.1 + 1, p.2.max(f.ms));
        }
        let mut out: Vec<f32> = Vec::with_capacity(GRAPH_POINTS);
        for (sum, n, max) in points {
            match (n, out.last()) {
                (0, Some(&before)) => out.push(before),
                (0, None) => {}
                _ => {
                    let mean = sum / n as f32;
                    out.push(if is_long(max, self.usual) { max } else { mean });
                }
            }
        }
        out
    }
}

/// Counts frames by how long they took, in steps of half a percent. Adding, removing and reading are all cheap, so
/// lows can be kept for minutes without sorting anything.
struct Histogram {
    bins: Vec<(u32, f64)>,
    count: u32,
}

const BINS: usize = 2000;

impl Default for Histogram {
    fn default() -> Self {
        Histogram { bins: vec![(0, 0.0); BINS], count: 0 }
    }
}

impl Histogram {
    fn bin(ms: f32) -> usize {
        ((f64::from(ms.max(0.1)) / 0.1).ln() / 1.005f64.ln()) as usize
    }
    fn add(&mut self, ms: f32) {
        let b = &mut self.bins[Self::bin(ms).min(BINS - 1)];
        *b = (b.0 + 1, b.1 + f64::from(ms));
        self.count += 1;
    }
    fn remove(&mut self, ms: f32) {
        let b = &mut self.bins[Self::bin(ms).min(BINS - 1)];
        if b.0 == 0 {
            return;
        }
        *b = if b.0 == 1 { (0, 0.0) } else { (b.0 - 1, b.1 - f64::from(ms)) };
        self.count -= 1;
    }
    /// Added up only when it is asked for, so a frame costs nothing extra.
    fn average(&self) -> Option<f32> {
        (self.count > 0).then(|| (self.bins.iter().map(|b| b.1).sum::<f64>() / f64::from(self.count)) as f32)
    }
    /// Average of the slowest `share` of frames, once there are at least `enough` of them.
    fn slowest(&self, share: f64, enough: u32) -> Option<f32> {
        if self.count < enough {
            return None;
        }
        let want = (f64::from(self.count) * share).ceil();
        let (mut left, mut sum) = (want, 0.0);
        for (n, total) in self.bins.iter().rev().filter(|b| b.0 > 0) {
            let take = left.min(f64::from(*n));
            sum += total / f64::from(*n) * take;
            left -= take;
            if left <= 0.0 {
                break;
            }
        }
        Some((sum / want) as f32)
    }
}

/// Says what holds the frame rate back, or that it isn't clear.
pub fn limit(stats: &Stats, frames: &Frames, pc: &Pc, refresh: f32) -> Limit {
    // Frames that are all the same length and end on a round number were told to wait.
    let even = stats.unevenness().is_some_and(|u| u < 0.06);
    let near = |cap: f32| cap > 1.0 && (frames.fps - cap).abs() / cap < 0.015;
    if near(refresh) && !pc.gpu_load.is_some_and(|l| l >= 98.0) {
        return Limit::Cap(refresh);
    }
    if pc.gpu_load.is_some_and(|l| l >= 95.0) {
        return Limit::Gpu;
    }
    if pc.cpu_busiest.is_some_and(|b| b >= 88.0) {
        return Limit::CpuThread;
    }
    if pc.cpu_load.is_some_and(|l| l >= 95.0) {
        return Limit::Cpu;
    }
    if even { Limit::Cap(frames.fps) } else { Limit::Unknown }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(s: &mut Stats, start: f64, times: impl IntoIterator<Item = f32>) -> f64 {
        let mut at = start;
        for ms in times {
            at += f64::from(ms);
            s.push(Frame { at, ms, ..Default::default() });
        }
        at
    }

    #[test]
    fn steady_frames_give_the_obvious_numbers() {
        let mut s = Stats::default();
        feed(&mut s, 0.0, std::iter::repeat_n(10.0, 1200));
        let f = s.read(None).unwrap();
        assert!((f.fps - 100.0).abs() < 0.1);
        assert!((f.low1.unwrap() - 100.0).abs() < 0.1);
        assert_eq!(f.low01, None, "too early to say");
        assert_eq!((f.median, f.longest, f.stutters), (10.0, 10.0, 0));
        assert_eq!(f.generation, Generation::Unknown);
    }

    /// The histogram must agree with simply sorting every frame.
    #[test]
    fn lows_match_a_plain_sort() {
        let mut s = Stats::default();
        let mut x = 12345u32;
        let times: Vec<f32> = (0..20_000)
            .map(|i| {
                x = x.wrapping_mul(1664525).wrapping_add(1013904223);
                let r = (x >> 8) as f32 / (1u32 << 24) as f32;
                6.0 + r * 3.0 + if i % 211 == 0 { 20.0 * r } else { 0.0 }
            })
            .collect();
        feed(&mut s, 0.0, times.iter().copied());
        let mut sorted = times.clone();
        sorted.sort_by(|a, b| b.total_cmp(a));
        let plain = |share: f32| {
            let n = (times.len() as f32 * share).ceil() as usize;
            1000.0 / (sorted[..n].iter().sum::<f32>() / n as f32)
        };
        let f = s.read(None).unwrap();
        for (got, want) in [(f.low1.unwrap(), plain(0.01)), (f.low01.unwrap(), plain(0.001))] {
            assert!((got - want).abs() / want < 0.003, "{got} should be {want}");
        }
    }

    /// Frames divided by time. Averaging the FPS of each frame instead would give 150 here, which nobody ever saw.
    #[test]
    fn the_average_is_frames_divided_by_time() {
        let mut s = Stats::default();
        let end = feed(&mut s, 0.0, std::iter::repeat_n(5.0, 1000));
        let end = feed(&mut s, end, std::iter::repeat_n(10.0, 1000));
        let f = s.read(None).unwrap();
        assert!((f.average.unwrap() - 2000.0 / 15.0).abs() < 0.1, "{:?}", f.average);
        assert!((f.fps - 100.0).abs() < 0.1, "FPS itself only looks at the last second");
        // A loading screen isn't slow play.
        feed(&mut s, end, [30_000.0]);
        assert_eq!(s.read(None).unwrap().average, f.average);
        s.cover(10.0, 1.0);
        assert!(s.read(None).unwrap().average.is_none(), "nothing left to average");
    }

    #[test]
    fn old_frames_stop_counting() {
        let mut s = Stats::default();
        let end = feed(&mut s, 0.0, std::iter::repeat_n(50.0, 1200));
        feed(&mut s, end, std::iter::repeat_n(10.0, 31_000));
        let f = s.read(None).unwrap();
        assert!((f.low1.unwrap() - 100.0).abs() < 0.5, "{:?}", f.low1);
        assert!((f.average.unwrap() - 100.0).abs() < 0.1, "{:?}", f.average);
        assert_eq!(s.lows.count as usize, s.window.len());
    }

    #[test]
    fn how_far_back_to_look_can_be_changed() {
        let mut s = Stats::default();
        s.cover(5.0, 0.0);
        let end = feed(&mut s, 0.0, std::iter::repeat_n(50.0, 1200));
        feed(&mut s, end, std::iter::repeat_n(10.0, 60_000));
        assert!(s.window.is_empty() && s.lows.count == 61_200, "the whole game needs no list of frames");
        assert!((s.read(None).unwrap().low1.unwrap() - 20.0).abs() < 0.2);
        assert!((s.recent.back().unwrap().at - s.recent[0].at - 5000.0).abs() < 20.0);
        s.cover(5.0, 1.0);
        assert_eq!(s.read(None).unwrap().low1, None);
    }

    #[test]
    fn a_long_frame_is_counted_once_and_shows_in_the_graph() {
        let mut s = Stats::default();
        let end = feed(&mut s, 0.0, std::iter::repeat_n(8.0, 500));
        let end = feed(&mut s, end, [40.0]);
        feed(&mut s, end, std::iter::repeat_n(8.0, 500));
        let f = s.read(None).unwrap();
        assert_eq!((f.stutters, f.longest), (1, 40.0));
        assert_eq!(s.graph().iter().filter(|v| **v >= 39.0).count(), 1);
    }

    #[test]
    fn a_pause_is_not_a_frame() {
        let mut s = Stats::default();
        feed(&mut s, 0.0, std::iter::repeat_n(8.0, 100).chain([30_000.0]).chain(std::iter::repeat_n(8.0, 100)));
        assert_eq!(s.read(None).unwrap().stutters, 0);
    }

    #[test]
    fn frame_generation_from_the_games_own_count() {
        let mut s = Stats::default();
        feed(&mut s, 0.0, std::iter::repeat_n(5.0, 400));
        let f = s.read(Some(50.0)).unwrap();
        assert_eq!(f.generation, Generation::On(4.0));
        assert_eq!(f.rendered, Some(50.0));
        let f = s.read(Some(199.0)).unwrap();
        assert_eq!(f.generation, Generation::Off);
    }

    #[test]
    fn frame_generation_from_marked_frames() {
        let mut s = Stats::default();
        for i in 0..400 {
            s.push(Frame { at: f64::from(i) * 5.0, ms: 5.0, shown: Some(5.0), generated: i % 2 == 1, ..Default::default() });
        }
        let f = s.read(None).unwrap();
        assert!((f.rendered.unwrap() - 100.0).abs() < 1.0);
        assert!(matches!(f.generation, Generation::On(x) if (x - 2.0).abs() < 0.05));
    }

    /// What 3x frame generation looks like on a recent card: three frames at once, shown evenly by the card.
    fn bunches(s: &mut Stats, start: f64, count: usize, factor: usize, own: f32, screen: bool) -> f64 {
        let mut at = start;
        for i in 0..count * factor {
            let (first, place) = (i % factor == 0, (i % factor) as f32);
            let ms = if first { own - 0.5 * (factor - 1) as f32 } else { 0.5 };
            let step = own / factor as f32;
            at += f64::from(ms);
            let shown = screen.then_some(step);
            let wait = screen.then_some(10.0 + place * (step - 0.5));
            s.push(Frame { at, ms, shown, work: Some(ms - 0.1), wait, ..Default::default() });
        }
        at
    }

    #[test]
    fn frames_handed_over_in_bunches_are_timed_on_the_screen() {
        for factor in [2, 3, 4] {
            let mut s = Stats::default();
            let end = bunches(&mut s, 0.0, 600, factor, 32.0, true);
            let step = 32.0 / factor as f32;
            let f = s.read(Some(31.25)).unwrap();
            assert!(s.needs_screen());
            assert_eq!(f.stutters, 0, "{factor}x");
            assert!((f.fps - 1000.0 / step).abs() < 0.5, "{factor}x {}", f.fps);
            assert!((f.median - step).abs() < 0.01 && (f.longest - step).abs() < 0.01, "{factor}x {} {}", f.median, f.longest);
            assert!((f.low1.unwrap() - 1000.0 / step).abs() < 0.5, "{factor}x {:?}", f.low1);
            assert!(s.unevenness().unwrap() < 0.01 && s.graph().iter().all(|v| (v - step).abs() < 0.01));
            // From the start of the bunch until its last frame, the one the game drew, is on the screen.
            let real = (32.0 - 0.5 * (factor - 1) as f32 - 0.1) + 10.0 + (factor - 1) as f32 * step;
            assert!((f.latency.unwrap() - real).abs() < 1.5, "{factor}x {:?} should be {real}", f.latency);
            // A real hitch still counts, once.
            s.push(Frame { at: end + 70.0, ms: 70.0, shown: Some(45.0), ..Default::default() });
            bunches(&mut s, end + 70.0, 20, factor, 32.0, true);
            assert_eq!(s.read(None).unwrap().stutters, 1, "{factor}x");
        }
    }

    #[test]
    fn a_sudden_change_of_speed_is_no_bunch() {
        for (slow, fast) in [(50.0, 10.0), (100.0, 4.0), (16.7, 2.0)] {
            let mut s = Stats::default();
            for _ in 0..5 {
                feed(&mut s, 0.0, std::iter::repeat_n(slow, 100));
                feed(&mut s, 0.0, std::iter::repeat_n(fast, 100));
                assert!(!s.needs_screen());
            }
        }
    }

    #[test]
    fn switching_frame_generation_on_leaves_no_stutters_behind() {
        for minutes in [0.0, 5.0] {
            let mut s = Stats::default();
            s.cover(10.0, minutes);
            let end = feed(&mut s, 0.0, std::iter::repeat_n(20.0, 400));
            // For a moment nobody follows the frames to the screen, so they don't count at all.
            let end = bunches(&mut s, end, 20, 3, 24.0, false);
            assert!(s.needs_screen());
            assert!(s.recent.iter().all(|k| k.ms == 20.0) && (360..400).contains(&s.lows.count), "{}", s.lows.count);
            let end = bunches(&mut s, end, 200, 3, 24.0, true);
            assert_eq!(s.read(None).unwrap().stutters, 0);
            let end = feed(&mut s, end, std::iter::repeat_n(20.0, 200));
            assert!(!s.needs_screen(), "off again");
            feed(&mut s, end, std::iter::repeat_n(20.0, 100));
            let f = s.read(None).unwrap();
            assert_eq!((f.stutters, f.fps.round()), (0, 50.0));
        }
    }

    /// The driver's own frames are marked, and share the time of the frame they were made for.
    #[test]
    fn marked_frames_are_timed_on_the_screen_too() {
        let mut s = Stats::default();
        for i in 0..400 {
            let at = f64::from(i / 2) * 20.0;
            let f = Frame { at, ms: 20.0, shown: Some(10.0), generated: i % 2 == 0, work: Some(15.0), wait: Some(12.0), latency: None };
            s.push(f);
        }
        let f = s.read(None).unwrap();
        assert!((f.fps - 100.0).abs() < 1.0, "{}", f.fps);
        assert_eq!((f.latency, f.stutters), (Some(27.0), 0));
    }

    #[test]
    fn latency_that_cannot_be_known_is_left_out() {
        let mut s = Stats::default();
        let frame = |i: i32, latency| Frame {
            at: f64::from(i) * 10.0,
            ms: 10.0,
            shown: Some(10.0),
            work: Some(9.0),
            wait: Some(5.0),
            latency,
            ..Default::default()
        };
        (0..200).for_each(|i| s.push(frame(i, None)));
        assert_eq!(s.read(Some(100.0)).unwrap().latency, Some(14.0));
        assert_eq!(s.read(Some(50.0)).unwrap().latency, None, "evenly spaced frame generation");
        (200..300).for_each(|i| s.push(frame(i, (i % 7 == 0).then_some(42.0))));
        assert_eq!(s.read(Some(50.0)).unwrap().latency, Some(42.0), "the game's own word counts");
    }

    #[test]
    fn what_limits_the_frame_rate() {
        let mut even = Stats::default();
        feed(&mut even, 0.0, std::iter::repeat_n(1000.0 / 60.0, 300));
        let mut rough = Stats::default();
        feed(&mut rough, 0.0, (0..300).map(|i| if i % 2 == 0 { 8.0 } else { 14.0 }));
        let pc = |gpu, thread| Pc { gpu_load: Some(gpu), cpu_busiest: Some(thread), cpu_load: Some(30.0), ..Default::default() };
        let of = |s: &Stats, p: Pc| limit(s, &s.read(None).unwrap(), &p, 144.0);
        assert!(matches!(of(&even, pc(40.0, 30.0)), Limit::Cap(c) if (c - 60.0).abs() < 0.1));
        assert_eq!(of(&rough, pc(99.0, 30.0)), Limit::Gpu);
        assert_eq!(of(&rough, pc(70.0, 97.0)), Limit::CpuThread);
        assert_eq!(of(&rough, pc(70.0, 50.0)), Limit::Unknown);
    }
}
