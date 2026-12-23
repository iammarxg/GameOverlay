//! Finds the resolution a game really draws at, before DLSS, FSR or XeSS turn it into a bigger picture.
//!
//! DirectX 11 and 12 tell Windows the size of every texture a game makes. Most of the ones it draws into have the size it
//! draws at, so counting them gives it away. Measured with `examples/textures.rs`: listening costs the game a millionth of
//! a second for each texture it makes or lets go of.
//!
//! The textures a game already has can be listed too, but until that is done the game can't make anything new. With
//! 40,000 textures it took 31 ms, and it froze a real game for 231 ms. So it is only asked for while a game is still starting.
//! A game that was running already shows its resolution once its graphics settings change.
use super::events::{From, Listener};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows_sys::Win32::System::Diagnostics::Etw::{EVENT_HEADER_FLAG_32_BIT_HEADER, EVENT_RECORD};
use windows_sys::core::GUID;

const D3D12: GUID = GUID::from_u128(0x5d8087dd_3a9b_4f56_90df_49196cdc4f11);
const D3D11: GUID = GUID::from_u128(0xdb6f6ddb_ac77_4e88_8253_819df9bbf140);
/// A texture was made, let go of, or is on the list.
const EVENTS12: [u16; 3] = [91, 92, 93];
const EVENTS11: [u16; 3] = [12, 13, 14];
/// How long a game counts as starting.
const STARTING: Duration = Duration::from_secs(15);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Texture {
    size: (u32, u32),
    depth: bool,
}

#[derive(Default)]
struct Seen {
    pid: u32,
    held: HashMap<u64, Texture>,
}

pub struct Textures {
    seen: Arc<Mutex<Seen>>,
    _listener: Listener,
}

impl Textures {
    /// `age` is how long the game has been running, if that is known.
    pub fn start(pid: u32, age: Option<Duration>) -> Option<Textures> {
        let seen = Arc::new(Mutex::new(Seen { pid, ..Default::default() }));
        // Room for 40,000 textures at once. It is only taken when needed.
        let listener = Listener::start("Misfire textures", (64, 128), &seen, on_event)?;
        // Without `all`, DirectX 12 would also report how much memory each one needs.
        let new = From { provider: D3D12, any: 0x4, all: 0x84, pid: Some(pid), only: &EVENTS12 };
        let old = From { provider: D3D11, any: 0x4, all: 0, pid: Some(pid), only: &EVENTS11 };
        let starting = age.is_some_and(|a| a < STARTING);
        let ok = [new, old].iter().all(|from| if starting { listener.listen_and_list(from) } else { listener.listen(from) });
        ok.then_some(Textures { seen, _listener: listener })
    }

    /// The size the game draws at, when that isn't the size it shows.
    pub fn drawn(&self, shown: (u32, u32)) -> Option<(u32, u32)> {
        let s = self.seen.lock().ok()?;
        drawn(s.held.values().copied(), shown).filter(|d| *d != shown)
    }
}

unsafe extern "system" fn on_event(e: *mut EVENT_RECORD) {
    let e = unsafe { &*e };
    if e.UserContext.is_null() || e.UserData.is_null() {
        return;
    }
    let data = unsafe { std::slice::from_raw_parts(e.UserData.cast::<u8>(), e.UserDataLength as usize) };
    let new = e.EventHeader.ProviderId.data1 == D3D12.data1;
    let pointer = if u32::from(e.EventHeader.Flags) & EVENT_HEADER_FLAG_32_BIT_HEADER != 0 { 4 } else { 8 };
    let events = if new { EVENTS12 } else { EVENTS11 };
    let Some(kind) = events.iter().position(|id| *id == e.EventHeader.EventDescriptor.Id) else { return };
    let Some((id, texture)) = read(data, new, pointer) else { return };
    let seen = unsafe { &*e.UserContext.cast::<Mutex<Seen>>() };
    let Ok(mut s) = seen.lock() else { return };
    if s.pid != e.EventHeader.ProcessId {
        return;
    }
    if kind == 1 {
        s.held.remove(&id);
    } else {
        s.held.insert(id, texture);
    }
}

/// The texture an event is about, if a game could draw its whole picture into it.
fn read(data: &[u8], new: bool, pointer: usize) -> Option<(u64, Texture)> {
    let number = |at: usize| data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    // Three pointers come first. Which texture it is, is the second one with DirectX 12 and the first with 11.
    let at = if new { pointer } else { 0 };
    let id = u64::from(number(at)?) | if pointer == 8 { u64::from(number(at + 4)?) << 32 } else { 0 };
    let field = |at: usize| number(pointer * 3 + at);
    let (width, height, uses) = if new { (field(4)?, field(12)?, field(48)?) } else { (field(8)?, field(12)?, field(40)? >> 5) };
    const FLAT: u32 = 3;
    // Drawn into, depth, written by a compute shader.
    let drawn_into = uses & 7 != 0;
    let fits = field(0)? == FLAT && width >= 320 && height >= 180;
    (fits && drawn_into).then_some((id, Texture { size: (width, height), depth: uses & 2 != 0 }))
}

/// The size most textures have, among those shaped like the screen that have a depth texture to go with them. Shadows and
/// reflections have other shapes, and effects at half the size need fewer textures.
fn drawn(held: impl Iterator<Item = Texture>, shown: (u32, u32)) -> Option<(u32, u32)> {
    let mut sizes: HashMap<(u32, u32), (u32, bool)> = HashMap::new();
    for t in held {
        let s = sizes.entry(t.size).or_default();
        *s = (s.0 + 1, s.1 || t.depth);
    }
    let (w, h) = shown;
    let shaped = |s: (u32, u32)| {
        // Games round up to steps of 8 or 16 pixels, so the shape is off by a little.
        let share = |a: u32, b: u32| a as f32 / b.max(1) as f32;
        (share(s.0, w) - share(s.1, h)).abs() < 0.02 && share(s.0, w) > 0.24
    };
    let (size, _) = sizes.into_iter().filter(|(s, (n, depth))| *depth && *n >= 4 && shaped(*s)).max_by_key(|(s, (n, _))| (*n, *s))?;
    Some(unrounded(size, shown))
}

/// What the upscaler works with, when a texture is that size rounded up. 1712×960 for 2560×1440 is really 1707×960.
fn unrounded(size: (u32, u32), shown: (u32, u32)) -> (u32, u32) {
    // From quality to ultra performance, of DLSS, FSR and XeSS.
    const SHARES: [f32; 7] = [1.0 / 1.3, 2.0 / 3.0, 1.0 / 1.7, 0.58, 0.5, 1.0 / 2.3, 1.0 / 3.0];
    let part = |of: u32, share: f32| (of as f32 * share).round() as u32;
    for share in SHARES {
        let real = (part(shown.0, share), part(shown.1, share));
        if [8, 16, 32].iter().any(|step| (real.0.next_multiple_of(*step), real.1.next_multiple_of(*step)) == size) {
            return real;
        }
    }
    size
}

#[cfg(test)]
mod tests {
    use super::*;

    fn many(size: (u32, u32), n: usize, depth: usize) -> impl Iterator<Item = Texture> {
        (0..n).map(move |i| Texture { size, depth: i < depth })
    }

    /// Counted in a real game that made 2560×1440 out of less.
    #[test]
    fn the_size_most_textures_have_wins() {
        let held = || {
            many((1712, 960), 168, 13)
                .chain(many((2560, 1440), 53, 1))
                .chain(many((856, 480), 40, 2))
                .chain(many((4096, 4096), 200, 200))
                .chain(many((428, 240), 300, 0))
        };
        assert_eq!(drawn(held(), (2560, 1440)), Some((1707, 960)));
        assert_eq!(drawn(many((2560, 1440), 60, 2).chain(many((1280, 720), 30, 1)), (2560, 1440)), Some((2560, 1440)));
        assert_eq!(drawn(many((1280, 720), 3, 1), (2560, 1440)), None, "too few to be sure");
        assert_eq!(drawn(std::iter::empty(), (2560, 1440)), None);
    }

    #[test]
    fn sizes_rounded_up_are_told_apart() {
        for (size, shown, real) in [
            ((1712, 960), (2560, 1440), (1707, 960)),
            ((1488, 840), (2560, 1440), (1485, 835)),
            ((1280, 720), (2560, 1440), (1280, 720)),
            ((1280, 720), (1920, 1080), (1280, 720)),
            ((2560, 1440), (3840, 2160), (2560, 1440)),
            ((1920, 1088), (3840, 2160), (1920, 1080)),
            // Nothing an upscaler would choose stays as it is.
            ((2000, 1125), (2560, 1440), (2000, 1125)),
        ] {
            assert_eq!(unrounded(size, shown), real, "{size:?} for {shown:?}");
        }
    }

    #[test]
    fn events_are_read_for_both_versions() {
        let bytes = |pointers: [u64; 3], pointer: usize, fields: &[u32]| {
            let mut v: Vec<u8> = pointers.iter().flat_map(|p| p.to_le_bytes()[..pointer].to_vec()).collect();
            fields.iter().for_each(|f| v.extend(f.to_le_bytes()));
            v
        };
        // Dimension, width in two halves, height, depth, mips, array, planes, format, samples, quality, layout, flags
        let new = [3, 1712, 0, 960, 1, 1, 1, 1, 24, 1, 0, 0, 1];
        let made = Texture { size: (1712, 960), depth: false };
        assert_eq!(read(&bytes([1, 0x1_0000_0002, 3], 8, &new), true, 8), Some((0x1_0000_0002, made)));
        // Dimension, usage, width, height, depth, mips, array, format, samples, quality, bind flags
        let old = [3, 0, 1712, 960, 1, 1, 1, 45, 1, 0, 0x40];
        assert_eq!(read(&bytes([7, 8, 9], 4, &old), false, 4), Some((7, Texture { size: (1712, 960), depth: true })));
        let only_shown = [3, 0, 1712, 960, 1, 1, 1, 45, 1, 0, 0x8];
        assert_eq!(read(&bytes([7, 8, 9], 8, &only_shown), false, 8), None);
        assert_eq!(read(&[1, 2, 3], true, 8), None, "cut off");
    }
}
