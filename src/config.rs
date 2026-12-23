//! What the user chose. Kept in one readable JSON file.
use crate::NAME;
use crate::layout::{self, Layout, Place, READY};
use crate::look::{Colours, Look, Own, RADIUS};
use crate::reading::{Style, Styles};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Which beta wrote the file. Files from before this was kept have none.
    #[serde(default)]
    pub version: u32,
    /// Shows the overlay in a new game without being asked.
    pub auto: bool,
    pub colours: Colours,
    pub own_colours: Own,
    pub radius: f32,
    pub text_edge: bool,
    /// Names, colours and warnings of single readings.
    pub readings: Styles,
    pub graph_bars: bool,
    pub graph_seconds: f32,
    /// Frame time at the top of the graph, 0 for one that suits the game.
    pub graph_top: f32,
    /// How far back the average and the lows look, 0 for the whole game.
    pub low_minutes: f32,
    /// How solid the background is, 0 to 1.
    pub solid: f32,
    /// One background behind all widgets instead of a card for each.
    pub joined: bool,
    pub scale: f32,
    /// Distance from the sides of the game.
    pub margin: f32,
    /// Distance from its top and bottom.
    pub margin_y: f32,
    pub fahrenheit: bool,
    /// Times a second the overlay changes.
    pub speed: f32,
    /// Leave the overlay out of screenshots, recordings and streams.
    pub hide_from_capture: bool,
    pub start_with_windows: bool,
    /// Name of the layout used when a game has none of its own.
    pub layout: String,
    /// Layouts moved away from where they normally go.
    pub places: BTreeMap<String, Place>,
    /// Layouts the user made or changed.
    pub layouts: Vec<Layout>,
    pub games: BTreeMap<String, GameChoice>,
    pub keys: Keys,
    pub welcomed: bool,
    pub theme: String,
    pub light: bool,
}

/// What was chosen for one game. The key in the list is its exe's name in lower case.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GameChoice {
    pub name: String,
    pub path: String,
    /// Off until the user wants the overlay in this game.
    pub show: bool,
    pub layout: Option<String>,
    pub place: Option<Place>,
    /// Seconds since 1970, to put recent games first.
    pub played: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub toggle: String,
    pub next_layout: String,
}

impl Default for Keys {
    fn default() -> Self {
        Keys { toggle: "Ctrl+Shift+O".into(), next_layout: "Ctrl+Shift+L".into() }
    }
}

impl Default for Config {
    fn default() -> Self {
        Config {
            version: VERSION,
            auto: false,
            colours: Colours::default(),
            own_colours: Own::default(),
            radius: RADIUS,
            text_edge: false,
            readings: Styles::new(),
            graph_bars: false,
            graph_seconds: 10.0,
            graph_top: 0.0,
            low_minutes: 5.0,
            solid: 0.82,
            joined: false,
            scale: 1.0,
            margin: 12.0,
            margin_y: 12.0,
            fahrenheit: false,
            speed: 2.0,
            hide_from_capture: false,
            start_with_windows: false,
            layout: layout::DEFAULT.into(),
            places: BTreeMap::new(),
            layouts: vec![],
            games: BTreeMap::new(),
            keys: Keys::default(),
            welcomed: false,
            theme: "Petrol".into(),
            light: false,
        }
    }
}

/// 2: games start switched off. 3: the graphics widget also shows the render resolution.
const VERSION: u32 = 3;

impl Config {
    pub fn look(&self) -> Look {
        let l = self.own_colours.over(self.colours.look(self.solid));
        Look { joined: self.joined, radius: self.radius, edge: self.text_edge, bars: self.graph_bars, graph_top: self.graph_top, ..l }
    }
    /// Changes how one reading is shown. Nothing is kept about one that is back to normal.
    pub fn style(&mut self, r: crate::reading::Reading, f: impl FnOnce(&mut Style)) {
        let s = self.readings.entry(r).or_default();
        f(s);
        if *s == Style::default() {
            self.readings.remove(&r);
        }
    }
    pub fn find_layout(&self, name: &str) -> Option<Layout> {
        self.layouts.iter().find(|l| l.name == name).cloned().or_else(|| Layout::ready(name))
    }
    /// The layout for a game, moved to where it should be.
    pub fn layout_for(&self, exe: &str) -> Layout {
        let game = self.games.get(&exe.to_lowercase());
        let own = game.and_then(|g| g.layout.as_deref()).and_then(|n| self.find_layout(n));
        let mut l = own.or_else(|| self.find_layout(&self.layout)).unwrap_or_else(Layout::standard);
        if let Some(p) = game.and_then(|g| g.place).or_else(|| self.places.get(&l.name).copied()) {
            l.place = p;
        }
        l
    }
    /// Ready-made layouts first, each in the user's version if there is one, then the user's own.
    pub fn layout_names(&self) -> Vec<String> {
        let ready = || READY.iter().map(|r| r.name);
        let own = self.layouts.iter().map(|l| l.name.as_str()).filter(|n| !ready().any(|r| r == *n));
        ready().chain(own).map(str::to_string).collect()
    }
    /// Saves a changed layout under its name. One that is back to how it came is forgotten again.
    pub fn keep_layout(&mut self, l: Layout) {
        let same = Layout::ready(&l.name).is_some_and(|r| r.items == l.items);
        match self.layouts.iter().position(|o| o.name == l.name) {
            Some(i) if same => {
                self.layouts.remove(i);
            }
            Some(i) => self.layouts[i] = l,
            None if same => {}
            None => self.layouts.push(l),
        }
    }
    pub fn shows_in(&self, exe: &str) -> bool {
        self.games.get(&exe.to_lowercase()).is_some_and(|g| g.show)
    }
    /// Pulls numbers edited by hand back into range.
    pub fn tidy(mut self) -> Config {
        let within = |v: f32, lo: f32, hi: f32, usual: f32| if v.is_finite() { v.clamp(lo, hi) } else { usual };
        self.solid = within(self.solid, 0.0, 1.0, 0.82);
        self.scale = within(self.scale, 0.5, 3.0, 1.0);
        self.margin = within(self.margin, 0.0, 400.0, 12.0);
        self.margin_y = within(self.margin_y, 0.0, 400.0, 12.0);
        self.radius = within(self.radius, 0.0, 33.0, RADIUS);
        self.graph_seconds = within(self.graph_seconds, 2.0, 60.0, 10.0);
        self.graph_top = within(self.graph_top, 0.0, 1000.0, 0.0);
        self.low_minutes = within(self.low_minutes, 0.0, 60.0, 5.0);
        self.speed = within(self.speed, 0.5, 10.0, 2.0);
        self.layouts.retain(|l| !l.items.is_empty() && l.items.iter().all(|i| i.x.is_finite() && i.y.is_finite()));
        for i in self.layouts.iter_mut().flat_map(|l| &mut l.items) {
            if i.show.is_empty() {
                i.show = i.kind.usual(i.size);
            }
        }
        if self.version < 2 {
            // The first beta added whatever covered the screen, switched on. Only what the user set up is kept.
            self.games.retain(|_, g| !g.show || g.layout.is_some() || g.place.is_some());
        }
        if self.version < 3 {
            use crate::reading::Reading::{RenderResolution, Resolution};
            for i in self.layouts.iter_mut().flat_map(|l| &mut l.items).filter(|i| i.kind == crate::layout::Kind::Graphics) {
                if let (Some(at), false) = (i.show.iter().position(|r| *r == Resolution), i.show.contains(&RenderResolution)) {
                    i.show.insert(at + 1, RenderResolution);
                }
            }
        }
        self.version = VERSION;
        self
    }
}

/// Files that belong to this PC and can be made again, such as the unpacked PresentMon.
pub fn machine_folder() -> PathBuf {
    if let Some(p) = portable_folder() {
        return p;
    }
    base("LOCALAPPDATA").join(NAME)
}

/// A folder called "Misfire data" next to the program makes it portable: everything stays in there.
fn portable_folder() -> Option<PathBuf> {
    let p = std::env::current_exe().ok()?.parent()?.join(format!("{NAME} data"));
    p.is_dir().then_some(p)
}

fn base(var: &str) -> PathBuf {
    std::env::var_os(var).map_or_else(std::env::temp_dir, PathBuf::from)
}

pub fn file() -> PathBuf {
    portable_folder().unwrap_or_else(|| base("APPDATA").join(NAME)).join("settings.json")
}

pub fn load(path: &Path) -> Config {
    let Ok(text) = std::fs::read_to_string(path) else { return Config::default() };
    match serde_json::from_str::<Config>(&text) {
        Ok(c) => c.tidy(),
        Err(_) => {
            // Keep the file for repair instead of writing over it.
            let _ = std::fs::rename(path, path.with_extension("broken.json"));
            Config::default()
        }
    }
}

pub fn save(path: &Path, c: &Config) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    // Written beside the old file first, so a crash can't leave half a file.
    let new = path.with_extension("new");
    std::fs::write(&new, serde_json::to_string_pretty(c).expect("settings always fit in JSON"))?;
    std::fs::rename(new, path)
}

/// Changes the saved settings. The file is read again first, because the overlay and its settings window both write it.
pub fn change(path: &Path, f: impl FnOnce(&mut Config)) -> std::io::Result<Config> {
    let _turn = Turn::take();
    let old = load(path);
    let mut new = old.clone();
    f(&mut new);
    if new != old || !path.exists() {
        save(path, &new)?;
    }
    Ok(new)
}

/// Saves what changed between `before` and `now`, and keeps what the other program changed meanwhile.
pub fn save_changes(path: &Path, before: &Config, now: &Config) -> std::io::Result<Config> {
    let value = |c: &Config| serde_json::to_value(c).expect("settings always fit in JSON");
    change(path, |disk| {
        let mut all = value(disk);
        carry_over(&mut all, &value(before), &value(now));
        if let Ok(c) = serde_json::from_value::<Config>(all) {
            *disk = c.tidy();
        }
    })
}

fn carry_over(disk: &mut serde_json::Value, before: &serde_json::Value, now: &serde_json::Value) {
    use serde_json::Value::Object;
    if before == now {
        return;
    }
    match (disk, before, now) {
        (Object(d), Object(b), Object(n)) => {
            for k in b.keys().filter(|k| !n.contains_key(*k)) {
                d.remove(k);
            }
            for (k, v) in n {
                match (d.get_mut(k), b.get(k)) {
                    (Some(d), Some(b)) => carry_over(d, b, v),
                    (_, b) if b != Some(v) => {
                        d.insert(k.clone(), v.clone());
                    }
                    _ => {}
                }
            }
        }
        (d, _, n) => *d = n.clone(),
    }
}

/// Lets one program at a time change the file.
struct Turn(#[cfg(windows)] windows_sys::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Turn {
    fn take() -> Turn {
        use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
        unsafe {
            let h = CreateMutexW(std::ptr::null(), 0, crate::win::wide(r"Local\Misfire settings").as_ptr());
            // Better to risk losing one change than to hang.
            WaitForSingleObject(h, 1000);
            Turn(h)
        }
    }
}
#[cfg(windows)]
impl Drop for Turn {
    fn drop(&mut self) {
        unsafe {
            windows_sys::Win32::System::Threading::ReleaseMutex(self.0);
            windows_sys::Win32::Foundation::CloseHandle(self.0);
        }
    }
}
#[cfg(not(windows))]
impl Turn {
    fn take() -> Turn {
        Turn()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_and_loading_gives_the_same_settings() {
        let dir = std::env::temp_dir().join(format!("misfire-test-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut c = Config { colours: Colours::Iris, scale: 1.5, ..Default::default() };
        c.games.insert("hl.exe".into(), GameChoice { name: "Half-Life".into(), show: false, ..Default::default() });
        save(&path, &c).unwrap();
        assert_eq!(load(&path), c);
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(load(&path), Config::default());
        assert!(path.with_extension("broken.json").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn two_programs_can_change_settings_at_once() {
        let dir = std::env::temp_dir().join(format!("misfire-turns-{}", std::process::id()));
        let path = dir.join("settings.json");
        std::thread::scope(|s| {
            for n in 0..4 {
                let path = &path;
                s.spawn(move || {
                    for i in 0..10 {
                        change(path, |c| {
                            c.games.insert(format!("{n}-{i}.exe"), GameChoice::default());
                        })
                        .unwrap();
                    }
                });
            }
        });
        assert_eq!(load(&path).games.len(), 40);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn both_programs_changes_are_kept() {
        let dir = std::env::temp_dir().join(format!("misfire-merge-{}", std::process::id()));
        let path = dir.join("settings.json");
        let mut before = Config::default();
        before.games.insert("a.exe".into(), GameChoice::default());
        before.games.insert("old.exe".into(), GameChoice::default());
        save(&path, &before).unwrap();
        // The overlay adds a game while the settings window has the old list open.
        change(&path, |c| {
            c.games.insert("b.exe".into(), GameChoice { name: "B".into(), ..Default::default() });
            c.games.get_mut("a.exe").unwrap().played = 5;
        })
        .unwrap();
        let mut now = before.clone();
        now.scale = 1.4;
        now.games.get_mut("a.exe").unwrap().show = true;
        now.games.remove("old.exe");
        let c = save_changes(&path, &before, &now).unwrap();
        assert_eq!(c, load(&path));
        assert_eq!((c.scale, c.games.len()), (1.4, 2));
        assert_eq!((c.games["a.exe"].show, c.games["a.exe"].played), (true, 5));
        assert_eq!(c.games["b.exe"].name, "B");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_changed_layout_replaces_the_ready_one_until_it_is_put_back() {
        let mut c = Config::default();
        let mut l = c.find_layout("Essentials").unwrap();
        l.items.pop();
        c.keep_layout(l.clone());
        assert_eq!(c.find_layout("Essentials").unwrap().items.len(), 3);
        assert_eq!(c.layout_names().iter().filter(|n| *n == "Essentials").count(), 1);
        c.keep_layout(Layout::ready("Essentials").unwrap());
        assert!(c.layouts.is_empty());
        c.keep_layout(Layout { name: "Mine".into(), ..l });
        assert_eq!(c.layout_names().last().unwrap(), "Mine");
    }

    #[test]
    fn old_or_odd_files_still_load() {
        let c: Config = serde_json::from_str(r#"{"scale": 99, "speed": 0, "unknown": 1}"#).unwrap();
        let c = c.tidy();
        assert_eq!((c.scale, c.speed, c.auto, c.version), (3.0, 0.5, false, VERSION));
    }

    #[test]
    fn the_graphics_widget_gains_the_render_resolution_once() {
        use crate::reading::Reading::*;
        let old = r#"{"version": 2, "layouts": [{"name": "Mine", "items": [
            {"kind": "Graphics", "size": "Medium", "x": 0, "y": 0, "show": ["Api", "Resolution", "Generated"]},
            {"kind": "List", "size": "Medium", "x": 0, "y": 82, "show": ["Resolution"]}]}]}"#;
        let mut c = serde_json::from_str::<Config>(old).unwrap().tidy();
        assert_eq!(c.layouts[0].items[0].show, [Api, Resolution, RenderResolution, Generated]);
        assert_eq!(c.layouts[0].items[1].show, [Resolution], "a list shows what was picked for it");
        c.layouts[0].items[0].show.remove(2);
        assert_eq!(c.tidy().layouts[0].items[0].show, [Api, Resolution, Generated], "switched off stays off");
    }

    #[test]
    fn what_the_first_beta_took_for_games_is_forgotten() {
        let old = r#"{"show": true, "games": {
            "sharex.exe": {"name": "ShareX", "show": true, "layout": null, "place": null},
            "hl.exe": {"name": "Half-Life", "show": true, "layout": "Bar"},
            "cs2.exe": {"name": "Counter-Strike 2", "show": false}},
            "layouts": [{"name": "Mine", "items": [{"kind": "Gpu", "size": "Small", "x": 0, "y": 0}]}]}"#;
        let c = serde_json::from_str::<Config>(old).unwrap();
        assert_eq!(c.version, 0);
        let c = c.tidy();
        assert_eq!(c.games.keys().collect::<Vec<_>>(), ["cs2.exe", "hl.exe"]);
        assert!(!c.layouts[0].items[0].show.is_empty());
        assert_eq!(c.clone().tidy(), c);
        // From now on, switched on means the user did it.
        let mut c = c;
        c.games.insert("a.exe".into(), GameChoice { show: true, ..Default::default() });
        assert!(c.tidy().games.contains_key("a.exe"));
    }

    #[test]
    fn a_reading_that_is_back_to_normal_is_forgotten() {
        use crate::reading::Reading;
        let mut c = Config::default();
        c.style(Reading::GpuTemp, |s| s.name = Some("Card".into()));
        let back: Config = serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
        c.style(Reading::GpuTemp, |s| s.name = None);
        assert_eq!(c, Config::default());
    }

    #[test]
    fn a_game_can_have_its_own_layout_place_and_switch() {
        let mut c = Config::default();
        c.places.insert(c.layout.clone(), Place::TopRight);
        assert_eq!(c.layout_for("a.exe").place, Place::TopRight);
        c.games.insert("a.exe".into(), GameChoice { layout: Some("Bar".into()), show: false, ..Default::default() });
        assert_eq!((c.layout_for("A.exe").name.as_str(), c.layout_for("A.exe").place), ("Bar", Place::Top));
        assert!(!c.shows_in("A.EXE") && !c.shows_in("b.exe"), "off until the user wants it");
        c.games.get_mut("a.exe").unwrap().show = true;
        assert!(c.shows_in("A.EXE"));
        c.games.get_mut("a.exe").unwrap().place = Some(Place::Bottom);
        assert_eq!(c.layout_for("a.exe").place, Place::Bottom);
    }
}
