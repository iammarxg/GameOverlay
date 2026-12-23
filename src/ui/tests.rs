//! Drives the real window without showing one. Set OVERLAY_SHOTS to a folder to also save pictures.
use super::app::{Allowed, App, Page};
use crate::config::{Config, GameChoice};
use crate::layout::{Kind, Layout, Place, READY, Size};
use crate::live::Game;
use crate::look::Colours;
use crate::reading::Reading;
use eframe::egui::{self, vec2};
use egui_kittest::{Harness, kittest::Queryable};

fn start(config: Config) -> Harness<'static, App> {
    sized(config, 1180.0, 800.0)
}
fn sized(config: Config, w: f32, h: f32) -> Harness<'static, App> {
    let mut h = Harness::builder().with_size(vec2(w, h)).with_step_dt(1.0 / 30.0).wgpu().build_eframe(move |cc| App::with(&cc.egui_ctx, config));
    h.run_steps(20);
    h
}
fn welcomed() -> Config {
    Config { welcomed: true, ..Default::default() }
}
fn click(h: &mut Harness<'_, App>, label: &str) {
    h.get_by_label(label).click();
    h.run_steps(20);
}
fn choose(h: &mut Harness<'_, App>, menu: &str, entry: &str) {
    click(h, menu);
    // The menu may be longer than what is in view.
    h.get_all_by_label(entry).last().unwrap().scroll_to_me();
    h.run_steps(20);
    h.get_all_by_label(entry).last().unwrap().click();
    h.run_steps(20);
}
fn shot(h: &mut Harness<'_, App>, name: &str) {
    if let Ok(d) = std::env::var("OVERLAY_SHOTS") {
        h.run_steps(20);
        h.render().unwrap().save(format!("{d}/{name}.png")).unwrap();
    }
}

#[test]
fn every_layout_can_be_chosen() {
    let mut h = start(welcomed());
    shot(&mut h, "overlay");
    for r in READY.iter().rev() {
        click(&mut h, &format!("Layout: {}", r.name));
        assert_eq!(h.state().config.layout, r.name);
    }
    click(&mut h, "Layout: Bar");
    shot(&mut h, "bar");
}

#[test]
fn position_and_colours() {
    let mut h = start(welcomed());
    click(&mut h, "Position: Top right");
    assert_eq!(h.state().config.layout_for("x.exe").place, Place::TopRight);
    click(&mut h, "Position: Top left");
    assert!(h.state().config.places.is_empty(), "back to normal means nothing to remember");
    click(&mut h, "Colours: Iris");
    assert_eq!(h.state().config.colours, Colours::Iris);
    click(&mut h, "Widgets: One panel");
    assert!(h.state().config.joined);
    shot(&mut h, "joined");
    click(&mut h, "Edit layout");
    let from = h.get_by_label("CPU, medium").rect().center();
    h.drag_at(from);
    h.run_steps(2);
    h.hover_at(from + vec2(200.0, 10.0));
    shot(&mut h, "joined-drag");
    h.drop_at(from + vec2(200.0, 10.0));
    h.run_steps(20);
    shot(&mut h, "joined-moved");
    click(&mut h, "Done");
    click(&mut h, "Widgets: Separate cards");
    shot(&mut h, "iris");
}

#[test]
fn editing_sizes_adding_removing_and_undoing() {
    let mut h = start(Config { layout: "Essentials".into(), ..welcomed() });
    click(&mut h, "Edit layout");
    click(&mut h, "GPU, small");
    choose(&mut h, "Size: Small", "Large");
    let l = h.state().config.find_layout("Essentials").unwrap();
    assert_eq!(l.items.iter().find(|i| i.kind == Kind::Gpu).unwrap().size, Size::Large);
    shot(&mut h, "edit");
    click(&mut h, "Add VRAM");
    assert!(h.state().config.find_layout("Essentials").unwrap().shows(Kind::Vram));
    click(&mut h, "Remove");
    assert!(!h.state().config.find_layout("Essentials").unwrap().shows(Kind::Vram));
    for _ in 0..3 {
        click(&mut h, "Undo");
    }
    assert_eq!(h.state().config.find_layout("Essentials"), Layout::ready("Essentials"));
    assert!(h.state().config.layouts.is_empty());
}

#[test]
fn dragging_a_widget_moves_it() {
    let mut h = start(Config { layout: "Essentials".into(), ..welcomed() });
    click(&mut h, "Edit layout");
    let from = h.get_by_label("Frame time, medium").rect().center();
    let to = from + vec2(180.0, 0.0);
    h.drag_at(from);
    h.run_steps(2);
    for i in 1..=6 {
        h.hover_at(from + (to - from) * (i as f32 / 6.0));
        h.run_steps(1);
    }
    shot(&mut h, "drag");
    h.drop_at(to);
    h.run_steps(20);
    let l = h.state().config.find_layout("Essentials").unwrap();
    let t = l.items.iter().find(|i| i.kind == Kind::FrameTime).unwrap();
    assert!(t.x > 100.0 && t.y == 70.0, "it went to {},{}", t.x, t.y);
}

#[test]
fn dragging_the_whole_overlay_picks_a_place() {
    let mut h = start(Config { layout: "Tiny".into(), ..welcomed() });
    let from = h.get_by_label("Overlay preview, Top left").rect().center();
    h.drag_at(from);
    h.run_steps(2);
    let to = egui::pos2(from.x + 420.0, from.y + 420.0);
    h.hover_at(to);
    h.run_steps(3);
    h.drop_at(to);
    h.run_steps(20);
    assert_eq!(h.state().config.layout_for("x").place, Place::BottomRight);
}

#[test]
fn changing_a_bar_and_saving_it_as_new() {
    let mut h = start(Config { layout: "Bar".into(), ..welcomed() });
    click(&mut h, "Edit layout");
    let shows = |h: &Harness<'_, App>, r| h.state().config.find_layout("Bar").unwrap().has(r);
    assert!(shows(&h, Reading::RamUsed) && !shows(&h, Reading::Battery));
    click(&mut h, "Take out Memory: Used");
    choose(&mut h, "More: Add a reading", "Battery: Charge");
    shot(&mut h, "bar-edit");
    assert!(!shows(&h, Reading::RamUsed) && shows(&h, Reading::Battery));
    click(&mut h, "Save as a new layout");
    assert_eq!(h.state().config.layout, "My layout");
    assert!(h.state().config.find_layout("My layout").unwrap().is_bar());
    click(&mut h, "Delete this layout");
    assert_eq!(h.state().config.layout, "Everything");
    click(&mut h, "Undo");
    assert_eq!(h.state().config.layout, "My layout");
}

#[test]
fn games_have_their_own_switch_and_layout() {
    let mut c = welcomed();
    for (exe, name, show) in [("portal2.exe", "Portal 2", true), ("rdr2.exe", "Red Dead Redemption 2", true), ("cs2.exe", "Counter-Strike 2", false)]
    {
        c.games.insert(exe.into(), GameChoice { name: name.into(), path: format!("C:\\{exe}"), show, ..Default::default() });
    }
    let mut h = start(c);
    click(&mut h, "Games");
    assert_eq!(h.state().page, Page::Games);
    shot(&mut h, "games");
    click(&mut h, "Show in Portal 2");
    assert!(!h.state().config.shows_in("portal2.exe"));
    click(&mut h, "Forget Portal 2");
    assert!(!h.state().config.games.contains_key("portal2.exe"));
    click(&mut h, "Undo");
    assert!(h.state().config.games.contains_key("portal2.exe"));
}

#[test]
fn a_new_shortcut_is_recorded() {
    let mut h = start(welcomed());
    click(&mut h, "Settings");
    shot(&mut h, "settings");
    h.get_by_label("Turn on");
    click(&mut h, "Ctrl + Shift + O");
    h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::F9);
    h.run_steps(5);
    assert_eq!(h.state().config.keys.toggle, "Alt+F9");
}

#[test]
fn asking_for_permission_and_the_first_start() {
    let mut h = start(Config::default());
    shot(&mut h, "first");
    click(&mut h, "Got it");
    assert!(h.state().config.welcomed);
    h.state_mut().allowed = Allowed::No;
    h.run_steps(20);
    shot(&mut h, "permission");
    h.get_by_label("Allow");
}

#[test]
fn it_fits_the_smallest_window_in_a_light_theme() {
    let mut h = sized(Config { light: true, theme: "Iris".into(), colours: Colours::Paper, ..welcomed() }, 940.0, 640.0);
    shot(&mut h, "small-light");
    click(&mut h, "Edit layout");
    shot(&mut h, "small-edit");
}

#[test]
fn readings_are_switched_on_and_off() {
    let mut h = start(Config { layout: "Essentials".into(), ..welcomed() });
    click(&mut h, "Customize");
    shot(&mut h, "customize");
    let has = |h: &Harness<'_, App>, r| h.state().config.find_layout("Essentials").unwrap().has(r);
    let (on, off) = (Reading::Low1, Reading::Low01);
    assert!(has(&h, on) && !has(&h, off));
    click(&mut h, "Show FPS: 1% low");
    click(&mut h, "Show FPS: 0.1% low");
    assert!(!has(&h, on) && has(&h, off));
    // A whole widget goes and comes back.
    click(&mut h, "Show FPS widget");
    assert!(!h.state().config.find_layout("Essentials").unwrap().shows(Kind::Fps));
    click(&mut h, "Show FPS widget");
    assert!(h.state().config.find_layout("Essentials").unwrap().shows(Kind::Fps));
}

#[test]
fn a_reading_gets_its_own_name_colour_and_warning() {
    let mut h = start(welcomed());
    click(&mut h, "Customize");
    h.get_by_label("Options for GPU: Temperature").scroll_to_me();
    h.run_steps(20);
    click(&mut h, "Options for GPU: Temperature");
    shot(&mut h, "customize-options");
    click(&mut h, "Colour: 8AB4FF");
    click(&mut h, "Turns red");
    let style = |h: &Harness<'_, App>| h.state().config.readings.get(&Reading::GpuTemp).cloned().unwrap_or_default();
    assert_eq!((style(&h).colour, style(&h).warn), (Some([0x8A, 0xB4, 0xFF]), Some(0.0)));
    click(&mut h, "Another colour: 8AB4FF");
    shot(&mut h, "customize-colour");
    h.key_press(egui::Key::Escape);
    h.run_steps(20);
    click(&mut h, "Colour: usual");
    click(&mut h, "Turns red");
    assert!(h.state().config.readings.is_empty(), "nothing special left to remember");
    let first = |h: &Harness<'_, App>| {
        let l = h.state().current();
        l.items.iter().find(|i| i.kind == Kind::Gpu).unwrap().show[0]
    };
    let before = first(&h);
    click(&mut h, "Move up");
    assert_ne!(first(&h), before);
}

#[test]
fn the_look_can_be_changed_completely() {
    let mut h = start(welcomed());
    click(&mut h, "Customize");
    click(&mut h, "Part: Look");
    shot(&mut h, "customize-look");
    click(&mut h, "Widgets: One panel");
    click(&mut h, "Edge around letters");
    let c = &h.state().config;
    assert!(c.joined && c.text_edge);
    click(&mut h, "Part: Numbers and graph");
    click(&mut h, "Graph drawn as: Bars");
    click(&mut h, "Graph height: 50");
    click(&mut h, "Average and lows cover: Whole game");
    shot(&mut h, "customize-numbers");
    let c = &h.state().config;
    assert_eq!((c.graph_bars, c.graph_top, c.low_minutes), (true, 50.0, 0.0));
}

#[test]
fn a_running_game_is_off_until_switched_on() {
    let mut h = start(welcomed());
    h.state_mut().playing = Some(Game { exe: "portal2.exe".into(), name: "Portal 2".into(), ..Default::default() });
    h.run_steps(5);
    assert!(!h.state().config.shows_in("portal2.exe"));
    shot(&mut h, "playing");
    click(&mut h, "Overlay in Portal 2");
    assert!(h.state().config.shows_in("portal2.exe"));
}

#[test]
fn customize_fits_the_smallest_window() {
    let mut h = sized(Config { light: true, theme: "Iris".into(), ..welcomed() }, 940.0, 640.0);
    click(&mut h, "Customize");
    h.get_by_label("Options for GPU: Load").scroll_to_me();
    h.run_steps(20);
    click(&mut h, "Options for GPU: Load");
    shot(&mut h, "small-customize");
    click(&mut h, "Part: Look");
    shot(&mut h, "small-customize-look");
    click(&mut h, "Part: Numbers and graph");
    shot(&mut h, "small-customize-numbers");
}
