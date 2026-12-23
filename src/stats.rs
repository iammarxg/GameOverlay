//! Turns single frames into the numbers people read.
use crate::cards::is_long;
use crate::live::{Frames, Generation, Limit, Pc};
use std::collections::VecDeque;

/// One frame, as reported from outside the game. Times are in milliseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Frame {
    pub at: f64,
    /// Since the frame before it.
    pub ms: f32,
    /// Made by the graphics driver rather than drawn by the game.
    pub generated: bool,
    /// From the start of the game's work on it to the screen.
    pub latency: Option<f32>,
}

const GRAPH_POINTS: usize = 160;
/// Anything this long is a pause: a loading screen, or the game in the background.
const PAUSE: f32 = 2_000.0;

pub struct Stats {
    /// What the graph, median and longest frame cover, in milliseconds.
    span: f64,
    /// What the average and the lows cover. Not everything, or one bad moment would stay forever. 0 is the whole game.
    low_span: f64,
    recent: VecDeque<Frame>,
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

    pub fn push(&mut self, f: Frame) {
        if !f.ms.is_finite() || f.ms <= 0.0 || f.ms > PAUSE {
            return;
        }
        self.total += 1;
        if self.total > 60 && is_long(f.ms, self.usual) {
            self.stutters += 1;
        }
        // Follows slow changes, and barely moves for one long frame.
        self.usual = if self.usual == 0.0 { f.ms } else { self.usual + (f.ms - self.usual).clamp(-self.usual, self.usual) * 0.05 };
        self.recent.push_back(f);
        while self.recent.front().is_some_and(|o| f.at - o.at > self.span) {
            self.recent.pop_front();
        }
        self.lows.add(f.ms);
        if self.low_span == 0.0 {
            return;
        }
        self.window.push_back((f.at, f.ms));
        while let Some(&(at, ms)) = self.window.front() {
            if f.at - at <= self.low_span {
                break;
            }
            self.window.pop_front();
            self.lows.remove(ms);
        }
    }

    fn last_second(&self) -> impl Iterator<Item = &Frame> {
        let end = self.recent.back().map_or(0.0, |f| f.at);
        self.recent.iter().rev().take_while(move |f| end - f.at < 1000.0)
    }

    /// `drawn` is how many frames a second the game says it started, when it says so.
    pub fn read(&self, drawn: Option<f32>) -> Option<Frames> {
        let (mut n, mut own, mut time, mut lat, mut lats) = (0u32, 0u32, 0.0f32, 0.0f32, 0u32);
        for f in self.last_second() {
            n += 1;
            own += u32::from(!f.generated);
            time += f.ms;
            if let Some(l) = f.latency {
                lat += l;
                lats += 1;
            }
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
            latency: (lats > 0).then(|| lat / lats as f32),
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
        *b = if b.0 <= 1 { (0, 0.0) } else { (b.0 - 1, b.1 - f64::from(ms)) };
        self.count = self.count.saturating_sub(1);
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
            s.push(Frame { at: f64::from(i) * 5.0, ms: 5.0, generated: i % 2 == 1, ..Default::default() });
        }
        let f = s.read(None).unwrap();
        assert!((f.rendered.unwrap() - 100.0).abs() < 1.0);
        assert!(matches!(f.generation, Generation::On(x) if (x - 2.0).abs() < 0.05));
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
