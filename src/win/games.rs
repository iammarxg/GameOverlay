//! Decides whether a program is a game, and what the game is called.
use super::{from_wide, wide};
use std::path::Path;
use windows_sys::Win32::System::Registry::*;

/// Programs that aren't games: helpers in game folders, tools that cover the screen to take a picture of it, and other
/// overlays. The shortcut does nothing in them either.
const NOT_GAMES: &[&str] = &[
    "applicationframehost",
    "arc",
    "blender",
    "brave",
    "chrome",
    "code",
    "devenv",
    "discord",
    "dwm",
    "epicgameslauncher",
    "epicwebhelper",
    "explorer",
    "firefox",
    "flameshot",
    "framekit",
    "gamebar",
    "gameoverlay",
    "greenshot",
    "lightshot",
    "lockapp",
    "logonui",
    "losslessscaling",
    "misfire",
    "mpc-be64",
    "mpc-hc64",
    "mpv",
    "msedge",
    "msiafterburner",
    "netflix",
    "nvidia app",
    "nvidia overlay",
    "obs64",
    "opera",
    "photos",
    "picpick",
    "potplayermini64",
    "powerpnt",
    "presentmon",
    "rtss",
    "screenclippinghost",
    "searchhost",
    "sharex",
    "shellexperiencehost",
    "slideshow",
    "snagit32",
    "snagiteditor",
    "snippingtool",
    "spotify",
    "startmenuexperiencehost",
    "steam",
    "steamwebhelper",
    "textinputhost",
    "vivaldi",
    "vlc",
    "wallpaper32",
    "wallpaper64",
    "windowsterminal",
    "wmplayer",
    "zen",
    "zoom",
];

pub fn never_a_game(exe: &str) -> bool {
    let name = exe.to_lowercase();
    let name = name.trim_end_matches(".exe");
    NOT_GAMES.contains(&name) || ["launcher", "crashhandler", "crashreport", "setup", "installer", "updater"].iter().any(|w| name.contains(w))
}

/// What a program is called, if it is a game: it came from a game store, or Windows knows it. Covering the whole screen
/// isn't enough. Screenshot tools and videos do that too.
pub fn recognise(path: &str) -> Option<String> {
    if never_a_game(super::process::exe_name(path)) {
        return None;
    }
    from_store(path).or_else(|| known_to_windows(path).then(|| name_from_file(path)))
}

/// Windows notes every game it sees for its Game Bar, with a number from its own list of games. Programs it only guesses
/// about have no number.
fn known_to_windows(path: &str) -> bool {
    let root = r"System\GameConfigStore\Children";
    let mut found = false;
    subkeys(HKEY_CURRENT_USER, root, |name| {
        let sub = format!("{root}\\{name}");
        found = registry_text(HKEY_CURRENT_USER, &sub, "MatchedExeFullPath").is_some_and(|p| p.eq_ignore_ascii_case(path))
            && registry_text(HKEY_CURRENT_USER, &sub, "TitleId").is_some_and(|t| !t.is_empty());
        !found
    });
    found
}

/// The game's name when the program sits in a game store's folder.
pub fn from_store(path: &str) -> Option<String> {
    let parts: Vec<&str> = path.split(['\\', '/']).collect();
    let low: Vec<String> = parts.iter().map(|p| p.to_lowercase()).collect();
    if let Some(i) = low.windows(2).position(|w| w[0] == "steamapps" && w[1] == "common") {
        let folder = *parts.get(i + 2)?;
        let apps = parts[..=i].join("\\");
        return Some(steam_name(Path::new(&apps), folder).unwrap_or_else(|| folder.to_string()));
    }
    if let Some(i) = low.iter().position(|p| p == "xboxgames") {
        return parts.get(i + 1).map(|s| s.to_string());
    }
    if let Some(name) = epic_name(path).or_else(|| gog_name(path)) {
        return Some(name);
    }
    // Folders that hold nothing but games. The one right below is the game's.
    const FOLDERS: &[&str] =
        &["games", "epic games", "gog games", "riot games", "ea games", "origin games", "rockstar games", "amazon games", "battle.net games"];
    let i = low.iter().position(|p| FOLDERS.contains(&p.as_str()))?;
    // The last part is the program itself, not a folder.
    (i + 2 < parts.len()).then(|| parts[i + 1].to_string())
}

fn steam_name(apps: &Path, folder: &str) -> Option<String> {
    for f in std::fs::read_dir(apps).ok()?.flatten() {
        let name = f.file_name();
        let name = name.to_string_lossy();
        if !(name.starts_with("appmanifest_") && name.ends_with(".acf")) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(f.path()) else { continue };
        if vdf(&text, "installdir").is_some_and(|d| d.eq_ignore_ascii_case(folder)) {
            return vdf(&text, "name");
        }
    }
    None
}

/// One value out of Steam's `"key"   "value"` files.
fn vdf(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let mut p = l.split('"').skip(1).step_by(2);
        (p.next()? == key).then(|| p.next().map(str::to_string)).flatten()
    })
}

fn inside(path: &str, folder: &str) -> bool {
    let clean = |s: &str| s.replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let folder = clean(folder);
    !folder.is_empty() && clean(path).starts_with(&format!("{folder}\\"))
}

fn epic_name(path: &str) -> Option<String> {
    let dir = std::env::var_os("ProgramData")?;
    let dir = Path::new(&dir).join(r"Epic\EpicGamesLauncher\Data\Manifests");
    for f in std::fs::read_dir(dir).ok()?.flatten().filter(|f| f.path().extension().is_some_and(|e| e == "item")) {
        let Some(v) = std::fs::read_to_string(f.path()).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok()) else { continue };
        if v["InstallLocation"].as_str().is_some_and(|l| inside(path, l)) {
            return v["DisplayName"].as_str().map(str::to_string);
        }
    }
    None
}

fn gog_name(path: &str) -> Option<String> {
    let root = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    let mut found = None;
    subkeys(HKEY_LOCAL_MACHINE, root, |name| {
        let sub = format!("{root}\\{name}");
        if registry_text(HKEY_LOCAL_MACHINE, &sub, "path").is_some_and(|p| inside(path, &p)) {
            found = registry_text(HKEY_LOCAL_MACHINE, &sub, "gameName");
            return false;
        }
        true
    });
    found
}

/// Goes through the keys below `path` until `each` says to stop.
fn subkeys(root: HKEY, path: &str, mut each: impl FnMut(&str) -> bool) {
    let mut key: HKEY = std::ptr::null_mut();
    if unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, KEY_READ, &mut key) } != 0 {
        return;
    }
    for i in 0.. {
        let mut name = [0u16; 128];
        let mut n = 128;
        let r = unsafe {
            RegEnumKeyExW(key, i, name.as_mut_ptr(), &mut n, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut())
        };
        if r != 0 || !each(&from_wide(&name)) {
            break;
        }
    }
    unsafe { RegCloseKey(key) };
}

pub fn registry_text(root: HKEY, path: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut n = size_of_val(&buf) as u32;
    let r =
        unsafe { RegGetValueW(root, wide(path).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut n) };
    (r == 0).then(|| from_wide(&buf))
}

/// A readable name for a game no store knows: the program's own description, or its file name.
pub fn name_from_file(path: &str) -> String {
    let exe = super::process::exe_name(path);
    let plain = exe.strip_suffix(".exe").or(exe.strip_suffix(".EXE")).unwrap_or(exe);
    version_text(path, "ProductName").filter(|n| n.trim().len() > 1 && !n.contains("Unreal") && !n.contains("Unity")).unwrap_or_else(|| plain.into())
}

fn version_text(path: &str, field: &str) -> Option<String> {
    #[link(name = "version")]
    unsafe extern "system" {
        fn GetFileVersionInfoSizeW(file: *const u16, zero: *mut u32) -> u32;
        fn GetFileVersionInfoW(file: *const u16, zero: u32, len: u32, data: *mut core::ffi::c_void) -> i32;
        fn VerQueryValueW(block: *const core::ffi::c_void, what: *const u16, out: *mut *mut core::ffi::c_void, len: *mut u32) -> i32;
    }
    let file = wide(path);
    unsafe {
        let mut zero = 0;
        let n = GetFileVersionInfoSizeW(file.as_ptr(), &mut zero);
        if n == 0 {
            return None;
        }
        let mut data = vec![0u8; n as usize];
        if GetFileVersionInfoW(file.as_ptr(), 0, n, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let (mut at, mut len) = (std::ptr::null_mut(), 0u32);
        let ok = VerQueryValueW(data.as_ptr().cast(), wide(r"\VarFileInfo\Translation").as_ptr(), &mut at, &mut len);
        let (lang, page) = if ok != 0 && len >= 4 { (*at.cast::<u16>(), *at.cast::<u16>().add(1)) } else { (0x409, 0x4B0) };
        let what = wide(&format!(r"\StringFileInfo\{lang:04x}{page:04x}\{field}"));
        if VerQueryValueW(data.as_ptr().cast(), what.as_ptr(), &mut at, &mut len) == 0 || len == 0 {
            return None;
        }
        Some(from_wide(std::slice::from_raw_parts(at.cast::<u16>(), len as usize)).trim().to_string())
    }
}

// ---- Anti-cheat ----

/// Names of anti-cheat programs, and folders games keep them in. When one is found, nothing opens the game's process.
const GUARDS: &[(&str, &str)] = &[
    ("easyanticheat", "Easy Anti-Cheat"),
    ("easyanticheat_eos", "Easy Anti-Cheat"),
    ("battleye", "BattlEye"),
    ("beservice", "BattlEye"),
    ("beservice_x64", "BattlEye"),
    ("vgc", "Vanguard"),
    ("vgtray", "Vanguard"),
    ("faceitservice", "FACEIT"),
    ("faceitclient", "FACEIT"),
    ("eaanticheat.gameservice", "EA anti-cheat"),
    ("eaanticheat", "EA anti-cheat"),
    ("blackcipher", "Nexon Game Security"),
    ("gameguard", "GameGuard"),
    ("gamemon", "GameGuard"),
    ("xigncode", "XIGNCODE3"),
    ("ace-guard", "Anti-Cheat Expert"),
    ("sguard64", "Anti-Cheat Expert"),
    ("equ8", "EQU8"),
    ("randgrid", "Ricochet"),
];
/// Games whose protection has no file or program to recognise it by.
const GUARDED: &[(&str, &str)] = &[("cs2", "VAC"), ("csgo", "VAC"), ("cod", "Ricochet"), ("overwatch", "Blizzard's anti-cheat")];

fn guard(name: &str) -> Option<&'static str> {
    let name = name.to_lowercase();
    let name = name.trim_end_matches(".exe").trim_end_matches(".sys");
    GUARDS.iter().find(|g| g.0 == name).map(|g| g.1)
}

/// The anti-cheat that protects a game, judged from its folder and the programs running now.
pub fn anti_cheat(path: &str, running: &super::process::Snapshot) -> Option<&'static str> {
    let exe = super::process::exe_name(path).to_lowercase();
    if let Some(g) = GUARDED.iter().find(|g| g.0 == exe.trim_end_matches(".exe")) {
        return Some(g.1);
    }
    // Games often start from a folder two or three levels down.
    let mut dir = Path::new(path).parent();
    for _ in 0..4 {
        let Some(d) = dir else { break };
        let end = d.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if d.parent().is_none() || matches!(end.as_str(), "common" | "games" | "xboxgames" | "program files" | "program files (x86)") {
            break;
        }
        if let Some(g) = std::fs::read_dir(d).ok().and_then(|r| r.flatten().find_map(|f| guard(&f.file_name().to_string_lossy()))) {
            return Some(g);
        }
        dir = d.parent();
    }
    let mut found = None;
    running.names(|_, name| found = found.or(guard(name)));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_steams_files() {
        let t = "\"AppState\"\n{\n\t\"appid\"\t\t\"620\"\n\t\"name\"\t\t\"Portal 2\"\n\t\"installdir\"\t\t\"Portal 2\"\n}";
        assert_eq!(vdf(t, "name").as_deref(), Some("Portal 2"));
        assert_eq!(vdf(t, "nothing"), None);
    }

    #[test]
    fn game_folders_are_recognised() {
        assert_eq!(from_store(r"X:\none\steamapps\common\Some Game\bin\game.exe").as_deref(), Some("Some Game"));
        assert_eq!(from_store(r"X:\XboxGames\Halo\Content\halo.exe").as_deref(), Some("Halo"));
        assert_eq!(from_store(r"X:\Games\Subnautica\Subnautica.exe").as_deref(), Some("Subnautica"));
        assert_eq!(from_store(r"X:\Games\tool.exe"), None);
        assert_eq!(from_store(r"C:\Windows\System32\notepad.exe"), None);
    }

    #[test]
    fn everyday_programs_are_not_games() {
        for p in [
            "chrome.exe",
            "VLC.exe",
            "EpicGamesLauncher.exe",
            "UnityCrashHandler64.exe",
            "Misfire.exe",
            "GameOverlay.exe",
            "ShareX.exe",
            "vodka-launcher.exe",
        ] {
            assert!(never_a_game(p), "{p}");
        }
        assert_eq!(recognise(r"X:\none\steamapps\common\ShareX\ShareX.exe"), None, "it is on Steam too");
        assert_eq!(recognise(r"C:\Program Files\Some Tool\tool.exe"), None);
        assert_eq!(recognise(r"X:\none\steamapps\common\Some Game\game.exe").as_deref(), Some("Some Game"));
        // VODKA draws the game itself, only its launcher is an everyday program.
        for p in ["cs2.exe", "PRAGMATA.exe", "hl.exe", "Subnautica.exe", "portal2.exe", "vodka.exe"] {
            assert!(!never_a_game(p), "{p}");
        }
    }

    #[test]
    fn anti_cheat_is_found_in_the_games_folder() {
        let root = std::env::temp_dir().join(format!("misfire-guard-{}", std::process::id()));
        let bin = root.join("Game").join("bin").join("win64");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join("game.exe").to_string_lossy().into_owned();
        let none = super::super::process::Snapshot::default();
        assert_eq!(anti_cheat(&exe, &none), None);
        std::fs::create_dir_all(root.join("Game").join("EasyAntiCheat")).unwrap();
        assert_eq!(anti_cheat(&exe, &none), Some("Easy Anti-Cheat"));
        assert_eq!(anti_cheat(r"C:\x\cs2.exe", &none), Some("VAC"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
