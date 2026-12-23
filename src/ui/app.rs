use super::customize;
use super::editor::{Editor, Pictures, Shown, Stamp};
use super::scene;
use super::theme::{self, Pal, THEMES, body, strong, title};
use super::widgets::{Kind as Button, *};
use crate::NAME;
use crate::canvas::Fonts;
use crate::cards::{self, Options, arrange};
use crate::config::{self, Config};
use crate::layout::{Kind, Layout, Place, READY, Size};
use crate::live::{FramesState, Game, Live, Pc};
use crate::look::Colours;
use crate::reading::{Reading, Units};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, Frame, Id, Key, Margin, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, pos2, vec2,
};
use std::path::PathBuf;
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Overlay,
    Customize,
    Games,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum WhichKey {
    Toggle,
    Layout,
}

/// Whether Windows lets us read frames, kept apart from Windows so the window can be tested anywhere.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Allowed {
    Yes,
    AfterSignIn,
    No,
}

struct Toast {
    text: String,
    until: f64,
    born: f64,
    bad: bool,
    undo: Option<Config>,
}

pub struct App {
    path: PathBuf,
    /// As it was last read or saved.
    saved: Config,
    pub config: Config,
    changed: Option<f64>,
    file_time: Option<SystemTime>,
    checked: f64,
    pub page: Page,
    fonts: Fonts,
    pics: Pictures,
    editor: Editor,
    pub(super) customize: customize::State,
    pub live: Live,
    /// What this PC itself says, once it has said something.
    pub(super) pc: Option<Pc>,
    /// The game running now, whether or not it is read.
    pub playing: Option<Game>,
    /// Counts new numbers, so pictures are only made again when needed.
    tick: u64,
    ticked: f64,
    pub(super) real: bool,
    pub running: bool,
    pub allowed: Allowed,
    asked: Option<f64>,
    /// The part that reads through a driver is installed.
    pub deep: bool,
    deep_asked: Option<f64>,
    waiting_key: Option<WhichKey>,
    toast: Option<Toast>,
    pub(super) day: bool,
    /// Off in tests, where nothing outside the window may be touched.
    connected: bool,
    #[cfg(windows)]
    board: Option<crate::win::ipc::Board>,
    #[cfg(windows)]
    seen: u32,
    last_real: f64,
}

impl App {
    pub fn new(ctx: &egui::Context, path: PathBuf) -> App {
        let config = config::load(&path);
        let mut a = App::with(ctx, config);
        a.file_time = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        a.path = path;
        a.connected = true;
        a.check_access();
        a
    }

    /// An app that knows only what it is given.
    pub fn with(ctx: &egui::Context, config: Config) -> App {
        theme::setup(ctx);
        App {
            path: PathBuf::new(),
            saved: config.clone(),
            config,
            changed: None,
            file_time: None,
            checked: 0.0,
            page: Page::Overlay,
            fonts: Fonts::default(),
            pics: Pictures::default(),
            editor: Editor::default(),
            customize: Default::default(),
            live: Live::sample(0.0, 2),
            pc: None,
            playing: None,
            tick: 0,
            ticked: -10.0,
            real: false,
            running: true,
            allowed: Allowed::Yes,
            asked: None,
            deep: false,
            deep_asked: None,
            waiting_key: None,
            toast: None,
            day: false,
            connected: false,
            #[cfg(windows)]
            board: None,
            #[cfg(windows)]
            seen: 0,
            last_real: -10.0,
        }
    }

    fn check_access(&mut self) {
        #[cfg(windows)]
        {
            use crate::win::access::{Access, frames};
            self.deep = crate::win::deep::installed();
            self.allowed = match frames() {
                Access::Ready => Allowed::Yes,
                Access::SignInAgain => Allowed::AfterSignIn,
                Access::Missing => Allowed::No,
            };
        }
    }

    fn tell(&self, reload: bool) -> bool {
        if !self.connected {
            return self.running;
        }
        #[cfg(windows)]
        return crate::win::ipc::tell(if reload { crate::win::ipc::RELOAD } else { crate::win::ipc::LISTENING });
        #[cfg(not(windows))]
        return false;
    }

    /// Keeps the numbers moving, and the settings the same on disk and here.
    fn keep_up(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        if now - self.checked > 1.0 {
            self.checked = now;
            self.running = self.tell(false);
            if self.connected && self.changed.is_none() {
                let t = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
                if t != self.file_time {
                    self.file_time = t;
                    self.config = config::load(&self.path);
                    self.saved = self.config.clone();
                }
            }
            if self.asked.is_some_and(|t| now - t < 60.0) && self.allowed == Allowed::No {
                self.check_access();
                if self.allowed != Allowed::No {
                    self.asked = None;
                }
            }
            if self.deep_asked.is_some_and(|t| now - t < 90.0) {
                let before = self.deep;
                self.check_access();
                if self.deep != before {
                    self.deep_asked = None;
                }
            }
        }
        #[cfg(windows)]
        if self.connected {
            if self.board.is_none() && self.running {
                self.board = crate::win::ipc::Board::reader();
            }
            if let Some(l) = self.board.as_ref().and_then(|b| b.read(&mut self.seen)) {
                self.last_real = now;
                // Without a game there is nothing to see, so made-up frames go with the PC's own readings.
                self.real = l.frames.is_some();
                self.pc = Some(l.pc.clone());
                self.playing = l.game.clone();
                self.live = if self.real { l } else { Live { pc: with_battery(l.pc), ..Live::sample(now, 2) } };
                self.tick += 1;
                self.ticked = now;
            }
            if now - self.last_real > 5.0 {
                self.board = None;
            }
        }
        if now - self.last_real > 3.0 && now - self.ticked > f64::from(1.0 / self.config.speed) {
            self.real = false;
            self.live = Live::sample(now, 2);
            self.tick += 1;
            self.ticked = now;
        }
        if self.config != self.saved && self.changed.is_none() {
            self.changed = Some(now);
        }
        // While something is dragged it changes many times a second.
        if self.changed.is_some_and(|t| now - t > 0.12) {
            self.changed = None;
            self.save();
        }
        // Behind a game or another program it slows down.
        let front = ctx.input(|i| i.focused);
        ctx.request_repaint_after_secs(if self.changed.is_some() {
            0.05
        } else if front {
            0.25
        } else {
            1.0
        });
    }

    fn save(&mut self) {
        if !self.connected {
            self.saved = self.config.clone();
            return;
        }
        if let Ok(c) = config::save_changes(&self.path, &self.saved, &self.config) {
            self.config = c;
            self.saved = self.config.clone();
            self.file_time = std::fs::metadata(&self.path).and_then(|m| m.modified()).ok();
            self.tell(true);
        }
    }

    pub(super) fn say(&mut self, ctx: &egui::Context, text: impl Into<String>, bad: bool, undo: Option<Config>) {
        let born = ctx.input(|i| i.time);
        self.toast = Some(Toast { text: text.into(), born, until: born + if undo.is_some() { 7.0 } else { 4.5 }, bad, undo });
    }

    fn colours(&self, ctx: &egui::Context) {
        let t = THEMES.iter().find(|t| t.name == self.config.theme).unwrap_or(&THEMES[0]);
        let want = if self.config.light { t.light } else { t.dark };
        let id = Id::unique("theme-fade");
        let (mut from, mut to, mut n) = ctx.data(|d| d.get_temp::<(Pal, Pal, u32)>(id)).unwrap_or((want, want, 0));
        if to != want {
            (from, to, n) = (Pal::of(ctx), want, n + 1);
        }
        let t = glide(ctx, id.with("t"), n as f32, 0.45);
        ctx.data_mut(|d| d.insert_temp(id, (from, to, n)));
        from.mix(to, (1.0 - (n as f32 - t)).clamp(0.0, 1.0)).install(ctx);
    }

    // ---- Sidebar ----

    fn sidebar(&mut self, ui: &mut Ui) {
        let p = Pal::of(ui.ctx());
        ui.horizontal(|ui| {
            ui.add_space(6.0);
            let (rect, _) = ui.allocate_exact_size(vec2(30.0, 40.0), Sense::hover());
            mark(ui, Rect::from_center_size(rect.center(), vec2(30.0, 30.0)));
            ui.label(RichText::new(NAME).font(title(20.0)));
        });
        ui.add_space(12.0);
        ui.spacing_mut().item_spacing.y = 3.0;
        for (page, ic, name) in [
            (Page::Overlay, Icon::Layers, "Overlay"),
            (Page::Customize, Icon::Sliders, "Customize"),
            (Page::Games, Icon::Pad, "Games"),
            (Page::Settings, Icon::Gear, "Settings"),
        ] {
            if side_row(ui, ic, name, self.page == page) {
                self.page = page;
                self.waiting_key = None;
                self.editor.stop();
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            if !self.running {
                ui.horizontal_wrapped(|ui| ui.label(RichText::new("The overlay isn't running.").font(body(13.0)).color(p.muted)));
                if button(ui, "Start it", Button::Primary).clicked() {
                    self.start_background();
                }
                return;
            }
            let keys = self.config.keys.toggle.replace('+', " + ");
            let Some(g) = self.playing.clone() else {
                let text = format!("Press {keys} in a game to show the overlay.");
                let text = ui.painter().layout(text, body(13.0), p.muted, ui.available_width());
                let (rect, _) = ui.allocate_exact_size(text.size(), Sense::hover());
                ui.painter().galley(rect.min, text, p.muted);
                ui.label(RichText::new("No game running").font(strong(14.0)));
                return;
            };
            let on = self.config.shows_in(&g.exe);
            let under = if on { "The overlay is on".to_string() } else { "The overlay is off".into() };
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
            ui.painter().circle_filled(rect.left_center() + vec2(4.0, 0.0), 3.5, if on { p.accent } else { p.muted });
            ui.painter().text(rect.left_center() + vec2(16.0, 0.0), Align2::LEFT_CENTER, under, body(13.0), p.muted);
            ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 52.0, 40.0), Sense::hover());
                ui.painter().with_clip_rect(rect).text(rect.left_center(), Align2::LEFT_CENTER, &g.name, strong(14.0), p.text);
                let mut now = on;
                if switch(ui, &format!("Overlay in {}", g.name), &mut now) {
                    self.config.games.entry(g.exe.to_lowercase()).or_default().show = now;
                }
            });
        });
    }

    fn start_background(&mut self) {
        if self.connected
            && let Ok(exe) = std::env::current_exe()
        {
            let _ = std::process::Command::new(exe).arg("--background").spawn();
        }
    }

    // ---- Overlay page ----

    fn overlay_page(&mut self, ui: &mut Ui) {
        let full = ui.available_rect_before_wrap();
        let side = 276.0;
        let gap = 20.0;
        let left = full.with_max_x(full.right() - side - gap);
        // The preview matters most, so layouts that don't fit under it scroll.
        let most = if full.height() < 700.0 { 1 } else { 2 };
        let tiles = tile_rows(self.config.layout_names().len(), left.width()).min(most) as f32 * (TILE.y + 8.0) - 8.0;
        let notice = self.notice();
        let bottom = left.bottom() - tiles - 22.0;
        let scene_rect = Rect::from_min_max(left.min, pos2(left.right(), bottom));

        scene::draw(ui.painter(), scene_rect, self.day);
        self.preview(ui, scene_rect);
        if let Some((text, act)) = notice {
            self.notice_bar(ui, scene_rect, &text, act);
        }

        let mut strip = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(pos2(left.left(), bottom + 14.0), left.max)));
        ScrollArea::vertical().id_salt("layouts").auto_shrink([false, false]).show(&mut strip, |ui| self.layout_tiles(ui));

        let panel = Rect::from_min_max(pos2(full.right() - side, full.top()), full.max);
        let mut panel = ui.new_child(egui::UiBuilder::new().max_rect(panel));
        let editing = self.editor.on;
        let t = enter(ui.ctx(), "side panel", editing, 0.26);
        arrive(&mut panel, t, vec2(if editing { 18.0 } else { -18.0 }, 0.0), |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_max_width(side - 10.0);
                if editing { self.edit_panel(ui) } else { self.look_panel(ui) }
            });
        });
        ui.advance_cursor_after_rect(full);
    }

    pub(super) fn current(&self) -> Layout {
        let mut l = self.config.find_layout(&self.config.layout).unwrap_or_else(Layout::standard);
        if let Some(p) = self.config.places.get(&l.name) {
            l.place = *p;
        }
        l
    }

    pub(super) fn options(&self) -> Options {
        let units = Units { fahrenheit: self.config.fahrenheit, time: *b"21:48", minutes_played: 72 };
        #[cfg(windows)]
        let units = if self.connected {
            Units { minutes_played: 72, ..crate::win::background::options(&self.config, std::time::Instant::now()).units }
        } else {
            units
        };
        Options { units, styles: self.config.readings.clone() }
    }

    pub(super) fn preview(&mut self, ui: &mut Ui, rect: Rect) {
        let mut l = self.current();
        let shown = Shown {
            live: &self.live,
            tick: self.tick,
            look: self.config.look(),
            options: self.options(),
            size: self.config.scale,
            margin: (self.config.margin, self.config.margin_y),
        };
        let did = self.editor.show(ui, rect, &mut l, &shown, &mut self.fonts, &mut self.pics);
        if let Some(p) = did.moved_to {
            self.move_to(p);
        }
        if did.changed {
            self.config.keep_layout(l);
        }

        // Small buttons in the corner that has the least on it.
        let p = Pal::of(ui.ctx());
        let note = if self.real {
            "Live numbers from your game"
        } else if self.last_real > 0.0 {
            "Sample game, your PC's readings"
        } else {
            "Sample numbers"
        };
        let g = ui.painter().layout_no_wrap(note.into(), body(12.5), p.text);
        let tag = Rect::from_min_size(pos2(rect.right() - g.size().x - 26.0, rect.bottom() - 34.0), g.size() + vec2(16.0, 8.0));
        ui.painter().rect_filled(tag, CornerRadius::same(7), p.bg.gamma_multiply(0.82));
        ui.painter().galley(tag.min + vec2(8.0, 4.0), g, p.text);
        let sky = Rect::from_min_size(pos2(tag.left() - 38.0, tag.top() - 2.0), vec2(30.0, 28.0));
        let r = ui.interact(sky, Id::unique("sky"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, self.day, "Bright picture behind the preview"));
        if r.clicked() {
            self.day = !self.day;
        }
        ui.painter().rect_filled(sky, CornerRadius::same(7), p.bg.gamma_multiply(if r.hovered() || r.has_focus() { 1.0 } else { 0.82 }));
        let c = sky.center();
        if self.day {
            ui.painter().circle_filled(c, 5.0, p.text);
            for i in 0..8 {
                let v = egui::Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                ui.painter().line_segment([c + v * 7.5, c + v * 9.5], Stroke::new(1.5, p.text));
            }
        } else {
            ui.painter().circle_filled(c, 7.0, p.text);
            ui.painter().circle_filled(c + vec2(3.5, -2.5), 6.0, p.bg);
        }
        r.on_hover_text(if self.day { "Try it on a dark picture" } else { "Try it on a bright picture" });
    }

    pub(super) fn move_to(&mut self, p: Place) {
        let name = self.config.layout.clone();
        let usual = self.config.find_layout(&name).map(|l| l.place);
        if usual == Some(p) {
            self.config.places.remove(&name);
        } else {
            self.config.places.insert(name, p);
        }
    }

    fn notice(&self) -> Option<(String, Option<&'static str>)> {
        match self.allowed {
            Allowed::No if self.asked.is_some() => Some(("Waiting for your answer in the Windows window.".into(), None)),
            Allowed::No => Some(("Windows needs your approval once before any app can read FPS.".into(), Some("Allow"))),
            Allowed::AfterSignIn => Some(("FPS will show after you sign out of Windows and back in, once.".into(), None)),
            Allowed::Yes if self.live.frames_state == FramesState::Failed && self.real => Some(("This game's frames can't be read.".into(), None)),
            Allowed::Yes if !self.config.welcomed => Some((
                format!("The overlay starts switched off. Press {} in a game to show it.", self.config.keys.toggle.replace('+', " + ")),
                Some("Got it"),
            )),
            Allowed::Yes => None,
        }
    }

    fn notice_bar(&mut self, ui: &mut Ui, scene: Rect, text: &str, act: Option<&'static str>) {
        let p = Pal::of(ui.ctx());
        let t = enter(ui.ctx(), "notice", text, 0.4);
        let width = (scene.width() - 40.0).min(520.0);
        let g = ui.painter().layout(text.into(), body(14.5), p.text, width - if act.is_some() { 130.0 } else { 32.0 });
        let h = (g.size().y + 26.0).max(56.0);
        let rect = Rect::from_center_size(pos2(scene.center().x, scene.bottom() - 46.0 - h / 2.0 + 12.0 * (1.0 - t)), vec2(width, h));
        ui.painter()
            .add(egui::Shadow { offset: [0, 8], blur: 24, spread: 0, color: Color32::from_black_alpha(80) }.as_shape(rect, CornerRadius::same(12)));
        ui.painter().rect(rect, CornerRadius::same(12), p.raised, Stroke::new(1.0, p.line), StrokeKind::Inside);
        ui.painter().galley(pos2(rect.left() + 18.0, rect.center().y - g.size().y / 2.0), g, p.text);
        if let Some(a) = act {
            let mut b =
                ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(10.0, 8.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
            if button(&mut b, a, Button::Primary).clicked() {
                if a == "Allow" {
                    self.asked = Some(ui.input(|i| i.time));
                    #[cfg(windows)]
                    if self.connected && !crate::win::access::ask() {
                        self.asked = None;
                        self.say(&ui.ctx().clone(), "Nothing was changed. FPS stays off until it is allowed.", false, None);
                    }
                } else {
                    self.config.welcomed = true;
                }
            }
        }
    }

    fn layout_tiles(&mut self, ui: &mut Ui) {
        let look = crate::look::Look { solid: self.config.solid.max(0.75), ..self.config.look() };
        let o = self.options();
        let sample = Live::sample(4.0, 2);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for name in self.config.layout_names() {
                let Some(l) = self.config.find_layout(&name) else { continue };
                let on = self.config.layout == name;
                let p = Pal::of(ui.ctx());
                let (rect, r) = ui.allocate_exact_size(TILE, Sense::click());
                let about = READY.iter().find(|r| r.name == name).map_or("Made by you", |r| r.about);
                r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, format!("Layout: {name}")));
                let lit = glide(
                    ui.ctx(),
                    r.id.with("on"),
                    if on {
                        1.0
                    } else if r.hovered() || r.has_focus() {
                        0.4
                    } else {
                        0.0
                    },
                    0.2,
                );
                let card = rect.with_max_y(rect.bottom() - 22.0);
                ui.painter().rect(card, CornerRadius::same(10), scene::sky(self.day), Stroke::new(1.0, p.line), StrokeKind::Inside);
                ui.painter().rect_stroke(card, CornerRadius::same(10), Stroke::new(2.0, p.accent.gamma_multiply(lit)), StrokeKind::Inside);
                if r.has_focus() {
                    ui.painter().rect_stroke(card.expand(2.0), CornerRadius::same(12), Stroke::new(2.0, p.text), StrokeKind::Middle);
                }
                let room = card.shrink(8.0);
                let bar = l.items.iter().any(|i| i.kind == Kind::Bar && i.size == Size::Wide);
                let (_, w, h) = arrange(&l, &sample, &o, &self.fonts, if bar { 420.0 } else { 0.0 });
                let fit = (room.width() / w).min(room.height() / h).min(0.5);
                let px = ui.ctx().pixels_per_point();
                let stamp = Stamp { tick: 0, look, scale: fit * px, options: o.clone(), item: l.items.clone(), areas: vec![] };
                let fonts = &mut self.fonts;
                let t = self.pics.get(ui.ctx(), Id::unique(("tile", &name)), stamp, || cards::draw(&l, &sample, &look, &o, fonts, fit * px, w));
                let pic = Rect::from_center_size(room.center(), vec2(w, h) * fit);
                ui.painter().image(t.id(), pic, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                let changed = self.config.layouts.iter().any(|x| x.name == name) && Layout::ready(&name).is_some();
                let g =
                    ui.painter().layout_no_wrap(name.clone(), if on { strong(13.0) } else { body(13.0) }, p.text.lerp_to_gamma(p.muted, 1.0 - lit));
                let at = pos2(rect.center().x - g.size().x / 2.0, rect.bottom() - 17.0);
                if changed {
                    ui.painter().circle_filled(pos2(at.x - 7.0, rect.bottom() - 8.5), 2.5, p.accent);
                }
                ui.painter().with_clip_rect(rect).galley(at, g, p.text);
                if r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(about).clicked() && !on {
                    self.config.layout = name;
                    self.editor.stop();
                }
            }
        });
    }

    fn look_panel(&mut self, ui: &mut Ui) {
        ui.label(RichText::new(&self.config.layout).font(title(24.0)));
        let about = READY.iter().find(|r| r.name == self.config.layout).map_or("Made by you", |r| r.about);
        aside(ui, about);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if button_with(ui, Icon::Layers, "Edit layout", Button::Primary).clicked() {
                self.editor.on = true;
            }
            if button(ui, "All options", Button::Plain).clicked() {
                self.page = Page::Customize;
            }
        });
        head(ui, "Position");
        let mut place = self.current().place;
        if place_picker(ui, &mut place) {
            self.move_to(place);
        }
        ui.add_space(4.0);
        let w = ui.available_width();
        labelled(ui, "Size", &format!("{:.0}%", self.config.scale * 100.0));
        let mut t = (self.config.scale - 0.5) / 1.5;
        if slider(ui, "Size", w, &mut t, 1.0 / 30.0, &format!("{:.0}%", self.config.scale * 100.0)) {
            self.config.scale = ((0.5 + t * 1.5) * 20.0).round() / 20.0;
        }
        labelled(ui, "Background", &format!("{:.0}%", self.config.solid * 100.0));
        let mut t = self.config.solid;
        if slider(ui, "Background", w, &mut t, 0.02, &format!("{:.0}%", self.config.solid * 100.0)) {
            self.config.solid = t;
        }
        segmented(ui, "Widgets", &mut self.config.joined, &[(false, "Separate cards"), (true, "One panel")]);
        labelled(ui, "Distance from the edge", &format!("{:.0}", self.config.margin));
        let mut t = self.config.margin / 80.0;
        if slider(ui, "Distance from the edge", w, &mut t, 0.05, &format!("{:.0}", self.config.margin)) {
            (self.config.margin, self.config.margin_y) = (t * 80.0, t * 80.0);
        }
        labelled(ui, "Colours", self.config.colours.name());
        ui.add_space(4.0);
        colour_sets(ui, &mut self.config.colours);
        ui.add_space(16.0);
    }

    fn edit_panel(&mut self, ui: &mut Ui) {
        let mut l = self.current();
        let before = l.clone();
        ui.label(RichText::new("Edit layout").font(title(24.0)));
        aside(ui, if l.is_bar() { "Pick what the bar shows." } else { "Drag widgets in the preview, or use the arrow keys." });
        ui.add_space(6.0);
        let mut done = false;
        ui.horizontal(|ui| {
            done = button_with(ui, Icon::Check, "Done", Button::Primary).clicked() || ui.input(|i| i.key_pressed(Key::Escape));
            ui.add_enabled_ui(self.editor.can_undo(), |ui| {
                let keys = ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::Z));
                if icon_button(ui, Icon::Undo, "Undo").clicked() || keys {
                    self.editor.undo(&mut l);
                    self.config.keep_layout(l.clone());
                }
            });
        });
        if done {
            self.editor.stop();
            return;
        }
        // What an undo just brought back isn't a new change.
        let undone = l != before;
        let start = l.clone();

        if let Some(i) = l.items.iter().position(|i| i.kind == Kind::Bar) {
            head(ui, "In the bar, in this order");
            self.contents(ui, &mut l, i);
            head(ui, "Width");
            segmented(ui, "Width", &mut l.items[i].size, &[(Size::Medium, "As needed"), (Size::Wide, "Whole screen")]);
        } else {
            ui.horizontal(|ui| {
                let p = Pal::of(ui.ctx());
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 52.0, 40.0), Sense::hover());
                ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, "Snap to the grid", body(15.0), p.text);
                switch(ui, "Snap to the grid", &mut self.editor.snap);
            });
            self.chosen_widget(ui, &mut l);
            self.more_widgets(ui, &mut l);
        }

        if Layout::ready(&l.name).is_some_and(|r| r.items != l.items) {
            ui.add_space(10.0);
            if button(ui, "Put it back as it came", Button::Plain).clicked() {
                l.items = Layout::ready(&l.name).expect("just checked").items;
                self.editor.chosen = None;
            }
        } else if Layout::ready(&l.name).is_none() {
            ui.add_space(10.0);
            if button_with(ui, Icon::Trash, "Delete this layout", Button::Danger).clicked() {
                let old = self.config.clone();
                self.config.layouts.retain(|x| x.name != l.name);
                self.config.places.remove(&l.name);
                self.config.layout = crate::layout::DEFAULT.into();
                self.editor.stop();
                self.say(&ui.ctx().clone(), format!("Deleted {}", l.name), false, Some(old));
                return;
            }
        }
        if button(ui, "Save as a new layout", Button::Plain).clicked() {
            let names = self.config.layout_names();
            let name =
                (1..).map(|n| if n == 1 { "My layout".to_string() } else { format!("My layout {n}") }).find(|n| !names.contains(n)).expect("endless");
            let new = Layout { name: name.clone(), ..l.clone() };
            // The original goes back to how it was before this editing session started.
            self.config.layouts.push(new);
            self.config.layout = name.clone();
            self.editor.stop();
            self.editor.on = true;
            self.say(&ui.ctx().clone(), format!("Saved as {name}"), false, None);
            return;
        }
        if l != start && !undone {
            self.editor.remember(&start);
            self.config.keep_layout(l);
        }
        ui.add_space(16.0);
    }

    fn chosen_widget(&mut self, ui: &mut Ui, l: &mut Layout) {
        let Some(i) = self.editor.chosen.filter(|i| *i < l.items.len()) else {
            head(ui, "Widget");
            aside(ui, "Click one to change its size or remove it.");
            return;
        };
        let kind = l.items[i].kind;
        head(ui, kind.name());
        let sizes: Vec<(Size, &str)> = kind.sizes().iter().map(|s| (*s, s.name())).collect();
        let mut size = l.items[i].size;
        ui.spacing_mut().item_spacing.y = 8.0;
        let resized = match sizes.len() {
            0 | 1 => false,
            2 | 3 => segmented(ui, "Size", &mut size, &sizes),
            // Too many to stand next to each other here.
            _ => {
                let all: Vec<(Size, String)> = sizes.iter().map(|(s, n)| (*s, n.to_string())).collect();
                dropdown(ui, "Size", ui.available_width().min(240.0), &mut size, &all)
            }
        };
        if resized {
            l.resize(i, size);
        }
        if kind == Kind::Latency {
            aside(ui, "Follows every frame to the screen, which takes about 5% of one processor core. Other widgets need next to nothing.");
        }
        if kind.readings().len() > 1 {
            self.contents(ui, l, i);
        }
        let key = ui.input(|k| k.key_pressed(Key::Delete)) && !ui.ctx().egui_wants_keyboard_input();
        if l.items.len() > 1 && (button_with(ui, Icon::Trash, "Remove", Button::Plain).clicked() || key) {
            l.items.remove(i);
            l.tidy();
            self.editor.chosen = None;
        }
    }

    fn more_widgets(&mut self, ui: &mut Ui, l: &mut Layout) {
        let missing: Vec<Kind> = Kind::CARDS.into_iter().filter(|k| !l.shows(*k)).collect();
        if missing.is_empty() {
            return;
        }
        head(ui, "Add");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for k in missing {
                if chip(ui, k.name(), None).clicked() {
                    self.editor.chosen = Some(l.add(k));
                }
            }
        });
    }

    /// What one widget shows, as chips to take out and a menu to add more.
    fn contents(&mut self, ui: &mut Ui, l: &mut Layout, i: usize) {
        let kind = l.items[i].kind;
        let name = |r: Reading| if matches!(kind, Kind::Bar | Kind::List) { r.listed() } else { r.name().to_string() };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            let show = l.items[i].show.clone();
            for (n, r) in show.iter().enumerate() {
                if chip(ui, &name(*r), Some(true)).on_hover_text("Click to take it out").clicked() && show.len() > 1 {
                    l.items[i].show.remove(n);
                }
            }
        });
        let missing: Vec<(Option<Reading>, String)> =
            kind.readings().into_iter().filter(|r| !l.items[i].show.contains(r)).map(|r| (Some(r), name(r))).collect();
        if missing.is_empty() {
            return;
        }
        ui.add_space(4.0);
        let mut more = None;
        if dropdown_said(ui, "More", 200.0, &mut more, &missing, "Add a reading")
            && let Some(r) = more
        {
            let (o, live) = (self.options(), self.live.clone());
            l.put(i, r, o.have(&live));
        }
    }

    // ---- Games ----

    fn games_page(&mut self, ui: &mut Ui) {
        let p = Pal::of(ui.ctx());
        ui.label(RichText::new("Games").font(title(28.0)));
        aside(
            ui,
            format!(
                "The overlay is off in a game until you switch it on, here or with {}. That also adds games missing from this list.",
                self.config.keys.toggle.replace('+', " + ")
            ),
        );
        ui.add_space(12.0);
        if self.config.games.is_empty() {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 180.0), Sense::hover());
            ui.painter().rect(rect, CornerRadius::same(12), p.panel, Stroke::new(1.0, p.line), StrokeKind::Inside);
            icon(ui.painter(), rect.center() - vec2(0.0, 26.0), Icon::Pad, p.muted);
            ui.painter().text(rect.center() + vec2(0.0, 6.0), Align2::CENTER_CENTER, "No games yet", strong(15.0), p.text);
            ui.painter().text(rect.center() + vec2(0.0, 30.0), Align2::CENTER_CENTER, "Start one and it appears by itself.", body(14.0), p.muted);
            return;
        }
        let mut order: Vec<String> = self.config.games.keys().cloned().collect();
        order.sort_by_key(|k| std::cmp::Reverse(self.config.games[k].played));
        let layouts: Vec<(Option<String>, String)> =
            std::iter::once((None, "Usual layout".to_string())).chain(self.config.layout_names().into_iter().map(|n| (Some(n.clone()), n))).collect();
        let places: Vec<(Option<Place>, String)> =
            std::iter::once((None, "Usual place".to_string())).chain(Place::ALL.map(|p| (Some(p), p.name().to_string()))).collect();
        let mut remove = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            for exe in order {
                let Some(g) = self.config.games.get_mut(&exe) else { continue };
                ui.push_id(&exe, |ui| {
                    Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(12).inner_margin(Margin::symmetric(16, 10)).show(
                        ui,
                        |ui| {
                            ui.horizontal(|ui| {
                                let room = ui.available_width() - 44.0 - 40.0 - 170.0 - 150.0 - 4.0 * 10.0;
                                let (rect, r) = ui.allocate_exact_size(vec2(room, 44.0), Sense::hover());
                                let paint = ui.painter().with_clip_rect(rect);
                                let dim = glide(ui.ctx(), r.id.with("on"), if g.show { 1.0 } else { 0.5 }, 0.2);
                                paint.text(rect.left_top() + vec2(0.0, 12.0), Align2::LEFT_CENTER, &g.name, strong(15.0), p.text.gamma_multiply(dim));
                                paint.text(rect.left_top() + vec2(0.0, 33.0), Align2::LEFT_CENTER, &exe, body(13.0), p.muted.gamma_multiply(dim));
                                if !g.path.is_empty() {
                                    r.on_hover_text(&g.path);
                                }
                                ui.spacing_mut().item_spacing.x = 10.0;
                                dropdown(ui, &format!("Layout in {}", g.name), 170.0, &mut g.layout, &layouts);
                                dropdown(ui, &format!("Place in {}", g.name), 150.0, &mut g.place, &places);
                                if icon_button(ui, Icon::Trash, &format!("Forget {}", g.name)).clicked() {
                                    remove = Some(exe.clone());
                                }
                                switch(ui, &format!("Show in {}", g.name), &mut g.show);
                            });
                        },
                    );
                });
                ui.add_space(2.0);
            }
        });
        if let Some(exe) = remove {
            let old = self.config.clone();
            let name = self.config.games.remove(&exe).map(|g| g.name).unwrap_or_default();
            self.say(&ui.ctx().clone(), format!("Forgot {name}. It comes back, switched off, when you play it."), false, Some(old));
        }
    }

    // ---- Settings ----

    fn settings_page(&mut self, ui: &mut Ui) {
        let p = Pal::of(ui.ctx());
        ui.label(RichText::new("Settings").font(title(28.0)));
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_max_width((ui.available_width() - 12.0).min(760.0));
            head(ui, "Shortcuts");
            row(ui, "Show or hide", "In the game or program in front", |ui| self.key_button(ui, WhichKey::Toggle));
            row(ui, "Next layout", "", |ui| self.key_button(ui, WhichKey::Layout));

            head(ui, "Overlay");
            let keys = format!("Off: press {} in a game first", self.config.keys.toggle.replace('+', " + "));
            row(ui, "Show in new games", &keys, |ui| {
                switch(ui, "Show in new games", &mut self.config.auto);
            });
            row(ui, "Leave out of recordings", "Screenshots and streams won't show it either", |ui| {
                switch(ui, "Leave out of recordings", &mut self.config.hide_from_capture);
            });
            row(ui, "Start with Windows", "", |ui| {
                switch(ui, "Start with Windows", &mut self.config.start_with_windows);
            });

            head(ui, "Sensors");
            self.sensor_row(ui);

            head(ui, "This window");
            row(ui, "Brightness", "", |ui| {
                segmented(ui, "Brightness", &mut self.config.light, &[(false, "Dark"), (true, "Light")]);
            });
            ui.horizontal_wrapped(|ui| {
                for t in THEMES {
                    let q = if self.config.light { t.light } else { t.dark };
                    if theme_tile(ui, t.name, &q, self.config.theme == t.name) {
                        self.config.theme = t.name.into();
                    }
                }
            });

            head(ui, "About");
            aside(ui, format!("{NAME} {} beta. Free and open source under the MIT licence.", env!("CARGO_PKG_VERSION")));
            aside(ui, "Frames are read with PresentMon by Intel (MIT). Driver readings use PawnIO by namazso (GPL 2, modules LGPL 2.1). Fonts: Saira, Figtree and Bricolage Grotesque (OFL).");
            ui.hyperlink_to(RichText::new("Source code").font(body(14.0)).color(p.accent), env!("CARGO_PKG_REPOSITORY"));
            ui.add_space(24.0);
        });
    }

    fn sensor_row(&mut self, ui: &mut Ui) {
        let under = if self.deep { "On. It only runs while you play" } else { "Windows asks you once, then it's on for good" };
        row(ui, "CPU temperature, RTX 50 hotspot", under, |ui| {
            let (label, kind) = if self.deep { ("Turn off", Button::Plain) } else { ("Turn on", Button::Primary) };
            if button(ui, label, kind).clicked() {
                self.deep_asked = Some(ui.input(|i| i.time));
                #[cfg(windows)]
                if self.connected && !crate::win::access::as_administrator(if self.deep { "--sensors-off" } else { "--sensors-on" }) {
                    self.deep_asked = None;
                    self.say(&ui.ctx().clone(), "Nothing was changed.", false, None);
                }
            }
        });
        let p = Pal::of(ui.ctx());
        ui.label(
            RichText::new(
                "Windows keeps these two from ordinary programs. They are read through PawnIO, the signed driver FanControl \
                 uses too, and it gets installed if it isn't there yet. Everything else works without it.",
            )
            .font(body(13.0))
            .color(p.muted),
        );
    }

    fn key_button(&mut self, ui: &mut Ui, which: WhichKey) {
        let ctx = ui.ctx().clone();
        let waiting = self.waiting_key == Some(which);
        let now = match which {
            WhichKey::Toggle => &self.config.keys.toggle,
            WhichKey::Layout => &self.config.keys.next_layout,
        };
        let text = if waiting { "Press the keys".to_string() } else { now.replace('+', " + ") };
        if button(ui, &text, if waiting { Button::Primary } else { Button::Plain }).clicked() {
            self.waiting_key = if waiting { None } else { Some(which) };
            return;
        }
        if !waiting {
            return;
        }
        let pressed = ui.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => None,
            })
        });
        let Some((key, held)) = pressed else { return };
        if key == Key::Escape {
            self.waiting_key = None;
            return;
        }
        let Some(text) = shortcut(key, held) else {
            self.say(&ctx, "Use Ctrl, Alt or Shift with another key, or a function key alone.", true, None);
            return;
        };
        let other = match which {
            WhichKey::Toggle => &self.config.keys.next_layout,
            WhichKey::Layout => &self.config.keys.toggle,
        };
        if *other == text {
            self.say(&ctx, format!("{} is already used here.", text.replace('+', " + ")), true, None);
            return;
        }
        match which {
            WhichKey::Toggle => self.config.keys.toggle = text,
            WhichKey::Layout => self.config.keys.next_layout = text,
        }
        self.waiting_key = None;
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(t) = &self.toast else { return };
        let now = ctx.input(|i| i.time);
        if now > t.until {
            self.toast = None;
            return;
        }
        let p = Pal::of(ctx);
        let come = ease_out(((now - t.born) as f32 / 0.3).clamp(0.0, 1.0));
        let show = come * ((t.until - now) as f32 / 0.2).clamp(0.0, 1.0);
        if show < 1.0 {
            ctx.request_repaint();
        }
        let (mut undo, mut close) = (false, false);
        egui::Area::new(Id::unique("toast"))
            .order(egui::Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-24.0, -24.0 + 16.0 * (1.0 - come)))
            .show(ctx, |ui| {
                ui.set_opacity(show);
                let line = if t.bad { p.danger } else { p.accent };
                Frame::new().fill(p.raised).stroke(Stroke::new(1.0, line)).corner_radius(12).inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_min_height(40.0);
                        let g = ui.painter().layout(t.text.clone(), body(14.5), p.text, 320.0);
                        ui.label(g);
                        undo = t.undo.is_some() && button(ui, "Undo", Button::Primary).clicked();
                        close = icon_button(ui, Icon::Close, "Dismiss").clicked();
                    });
                });
            });
        if undo && let Some(c) = self.toast.as_mut().and_then(|t| t.undo.take()) {
            self.config = c;
        }
        if undo || close {
            self.toast = None;
        }
    }
}

/// A desktop has no battery; the widget still needs something to show in the preview.
#[cfg(windows)]
fn with_battery(mut p: crate::live::Pc) -> crate::live::Pc {
    if p.battery_percent.is_none() {
        let s = Live::sample(0.0, 1).pc;
        (p.battery_percent, p.battery_watts, p.battery_minutes) = (s.battery_percent, s.battery_watts, s.battery_minutes);
    }
    p.cpu_busiest = p.cpu_busiest.or(Some(64.0));
    p
}

/// "Ctrl+Shift+O", or nothing when the keys can't be a shortcut.
fn shortcut(key: Key, held: egui::Modifiers) -> Option<String> {
    let name = match key {
        Key::PageUp => "PageUp".into(),
        Key::PageDown => "PageDown".into(),
        k => k.name().to_string(),
    };
    let mut t = String::new();
    for (on, word) in [(held.ctrl, "Ctrl+"), (held.alt, "Alt+"), (held.shift, "Shift+")] {
        if on {
            t += word;
        }
    }
    t += &name;
    #[cfg(windows)]
    crate::win::keys::parse(&t)?;
    Some(t)
}

// ---- Small pieces ----

const TILE: egui::Vec2 = vec2(96.0, 98.0);

fn tile_rows(count: usize, width: f32) -> usize {
    let per_row = ((width + 8.0) / (TILE.x + 8.0)).floor().max(1.0) as usize;
    count.div_ceil(per_row)
}

fn mark(ui: &mut Ui, rect: Rect) {
    let id = Id::unique("logo");
    let px = (rect.width() * ui.ctx().pixels_per_point()).round() as u32;
    let t: Option<(u32, egui::TextureHandle)> = ui.data(|d| d.get_temp(id));
    let t = match t {
        Some((of, t)) if of == px => t,
        _ => {
            let p = crate::logo::draw(px);
            let i = egui::ColorImage::from_rgba_premultiplied([px as usize, px as usize], p.data());
            let t = ui.ctx().load_texture("logo", i, egui::TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(id, (px, t.clone())));
            t
        }
    };
    ui.painter().image(t.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
}

pub(super) fn head(ui: &mut Ui, text: &str) {
    ui.add_space(16.0);
    ui.label(RichText::new(text).font(title(18.0)));
    ui.add_space(2.0);
}

pub(super) fn aside(ui: &mut Ui, text: impl Into<String>) {
    let p = Pal::of(ui.ctx());
    ui.label(RichText::new(text).font(body(14.0)).color(p.muted));
}

/// A name on the left and its value on the right, above a slider.
fn labelled(ui: &mut Ui, name: &str, value: &str) {
    let p = Pal::of(ui.ctx());
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
    ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, name, body(15.0), p.text);
    ui.painter().text(rect.right_center(), Align2::RIGHT_CENTER, value, body(14.0), p.muted);
    ui.add_space(-6.0);
}

/// A setting: its name and an explanation on the left, the control on the right.
pub(super) fn row(ui: &mut Ui, label: &str, under: &str, add: impl FnOnce(&mut Ui)) {
    let p = Pal::of(ui.ctx());
    ui.horizontal(|ui| {
        ui.set_min_height(48.0);
        // Controls are up to 310 wide. The names give way in a narrow window.
        let w = (ui.available_width() - 320.0).clamp(130.0, 320.0);
        let name = ui.painter().layout(label.into(), body(15.0), p.text, w);
        let about = ui.painter().layout(under.into(), body(13.0), p.muted, w);
        let h = name.size().y + if under.is_empty() { 0.0 } else { 2.0 + about.size().y };
        let (rect, _) = ui.allocate_exact_size(vec2(w, h.max(44.0)), Sense::hover());
        let at = pos2(rect.left(), rect.center().y - h / 2.0);
        let below = at + vec2(0.0, name.size().y + 2.0);
        ui.painter().galley(at, name, p.text);
        if !under.is_empty() {
            ui.painter().galley(below, about, p.muted);
        }
        add(ui);
    });
}

fn side_row(ui: &mut Ui, ic: Icon, label: &str, on: bool) -> bool {
    let p = Pal::of(ui.ctx());
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, label));
    let lit = glide(
        ui.ctx(),
        r.id.with("on"),
        if on {
            1.0
        } else if r.hovered() || r.has_focus() {
            0.5
        } else {
            0.0
        },
        0.2,
    );
    ui.painter().rect_filled(rect, CornerRadius::same(10), p.raised.gamma_multiply(lit));
    if r.has_focus() {
        ui.painter().rect_stroke(rect.shrink(1.0), CornerRadius::same(10), Stroke::new(2.0, p.text), StrokeKind::Inside);
    }
    icon(ui.painter(), rect.left_center() + vec2(20.0, 0.0), ic, p.muted.lerp_to_gamma(p.text, lit));
    ui.painter().text(rect.left_center() + vec2(42.0, 0.0), Align2::LEFT_CENTER, label, if on { strong(15.0) } else { body(15.0) }, p.text);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// A small rounded button. `on` adds a cross for taking it out again; without it there is a plus.
fn chip(ui: &mut Ui, label: &str, on: Option<bool>) -> egui::Response {
    let p = Pal::of(ui.ctx());
    let g = ui.painter().layout_no_wrap(label.into(), strong(13.5), p.text);
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 40.0, 34.0), Sense::click());
    let said = if on.is_some() { format!("Take out {label}") } else { format!("Add {label}") };
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, &said));
    let h = glide(ui.ctx(), r.id.with("hover"), if r.hovered() || r.has_focus() { 1.0 } else { 0.0 }, 0.18);
    let fill = if on.is_some() { p.raised } else { p.panel };
    ui.painter().rect(
        rect,
        CornerRadius::same(17),
        fill.lerp_to_gamma(p.raised, h),
        Stroke::new(1.0, p.line.lerp_to_gamma(p.muted, h)),
        StrokeKind::Inside,
    );
    if r.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(19), Stroke::new(2.0, p.text), StrokeKind::Middle);
    }
    let c = pos2(rect.left() + 17.0, rect.center().y);
    let s = Stroke::new(1.6, p.muted.lerp_to_gamma(p.text, h));
    let k = if on.is_some() { 3.2 } else { 4.2 };
    let (a, b) = if on.is_some() { (vec2(k, k), vec2(k, -k)) } else { (vec2(k, 0.0), vec2(0.0, k)) };
    ui.painter().line_segment([c - a, c + a], s);
    ui.painter().line_segment([c - b, c + b], s);
    ui.painter().galley(pos2(rect.left() + 28.0, rect.center().y - g.size().y / 2.0), g, p.text);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// The overlay's ready-made colour sets.
pub(super) fn colour_sets(ui: &mut Ui, now: &mut Colours) {
    let p = Pal::of(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(9.0, 9.0);
        for c in Colours::ALL {
            let on = *now == c;
            let (rect, r) = ui.allocate_exact_size(vec2(34.0, 34.0), Sense::click());
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, format!("Colours: {}", c.name())));
            let look = c.look(1.0);
            let col = |c: [u8; 3]| Color32::from_rgb(c[0], c[1], c[2]);
            let lit = glide(
                ui.ctx(),
                r.id.with("on"),
                if on {
                    1.0
                } else if r.hovered() || r.has_focus() {
                    0.4
                } else {
                    0.0
                },
                0.18,
            );
            ui.painter().circle(rect.center(), 13.0, col(look.back), Stroke::new(1.0, p.line));
            ui.painter().circle_filled(rect.center(), 5.5, col(look.accent));
            ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, if r.has_focus() { p.text } else { p.accent }.gamma_multiply(lit)));
            if r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(c.name()).clicked() {
                *now = c;
            }
        }
    });
}

/// A small screen with the eight places on it.
pub(super) fn place_picker(ui: &mut Ui, place: &mut Place) -> bool {
    let p = Pal::of(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width().min(266.0), 118.0), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(12), p.panel, Stroke::new(1.0, p.line), StrokeKind::Inside);
    let inner = rect.shrink(8.0);
    let gap = 6.0;
    let cell = (inner.size() - vec2(2.0 * gap, 2.0 * gap)) / 3.0;
    let at = |c: u8, r: u8| Rect::from_min_size(inner.min + vec2(f32::from(c) * (cell.x + gap), f32::from(r) * (cell.y + gap)), cell);
    // The mark slides between places, so it's drawn before their outlines.
    let (c, r) = place.cell();
    let to = at(c, r).min - inner.min;
    let x = glide(ui.ctx(), Id::unique("place-x"), to.x, 0.26);
    let y = glide(ui.ctx(), Id::unique("place-y"), to.y, 0.26);
    ui.painter().rect_filled(Rect::from_min_size(inner.min + vec2(x, y), cell), CornerRadius::same(7), p.accent);
    let mut changed = false;
    for q in Place::ALL {
        let (c, r) = q.cell();
        let spot = at(c, r);
        let on = *place == q;
        let r = ui.interact(spot, Id::unique(("place", q.name())), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, format!("Position: {}", q.name())));
        let h = glide(ui.ctx(), r.id.with("hover"), if !on && (r.hovered() || r.has_focus()) { 1.0 } else { 0.0 }, 0.18);
        ui.painter().rect_filled(spot, CornerRadius::same(7), p.raised.gamma_multiply(h));
        ui.painter().circle_filled(spot.center(), 2.5, if on { p.ink } else { p.muted });
        if r.has_focus() {
            ui.painter().rect_stroke(spot.expand(1.0), CornerRadius::same(8), Stroke::new(2.0, p.text), StrokeKind::Middle);
        }
        if r.on_hover_text(q.name()).clicked() && !on {
            *place = q;
            changed = true;
        }
    }
    changed
}

/// A theme to pick, drawn in its own colours.
fn theme_tile(ui: &mut Ui, name: &str, q: &Pal, on: bool) -> bool {
    let p = Pal::of(ui.ctx());
    let (rect, r) = ui.allocate_exact_size(vec2(100.0, 84.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, format!("Theme: {name}")));
    let lit = glide(
        ui.ctx(),
        r.id.with("on"),
        if on {
            1.0
        } else if r.hovered() || r.has_focus() {
            0.4
        } else {
            0.0
        },
        0.2,
    );
    let card = Rect::from_min_size(rect.min, vec2(100.0, 56.0)).shrink(3.0);
    let paint = ui.painter();
    paint.rect(card, CornerRadius::same(9), q.bg, Stroke::new(1.0, q.line), StrokeKind::Inside);
    paint.rect_filled(card.with_max_x(card.left() + 26.0).shrink(1.0), CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, q.side);
    paint.circle_filled(card.left_center() + vec2(13.0, 0.0), 4.5, q.accent);
    paint.rect_filled(Rect::from_min_size(card.min + vec2(35.0, 14.0), vec2(48.0, 6.0)), CornerRadius::same(3), q.text);
    paint.rect_filled(Rect::from_min_size(card.min + vec2(35.0, 28.0), vec2(30.0, 6.0)), CornerRadius::same(3), q.muted);
    let ring = if r.has_focus() { p.text } else { p.accent.gamma_multiply(lit) };
    paint.rect_stroke(card.expand(3.0), CornerRadius::same(12), Stroke::new(2.0, ring), StrokeKind::Inside);
    paint.text(
        pos2(card.center().x, rect.bottom() - 13.0),
        Align2::CENTER_CENTER,
        name,
        if on { strong(13.0) } else { body(13.0) },
        if on { p.text } else { p.muted },
    );
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.keep_up(&ctx);
        self.colours(&ctx);
        let p = Pal::of(&ctx);
        egui::Panel::left("pages")
            .exact_size(212.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(p.side).inner_margin(Margin::symmetric(12, 14)))
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(Frame::new().fill(p.bg).inner_margin(Margin { left: 24, right: 16, top: 22, bottom: 18 })).show(
            ui,
            |ui| {
                let t = enter(&ctx, "page", self.page, 0.3);
                arrive(ui, t, vec2(0.0, 14.0), |ui| match self.page {
                    Page::Overlay => self.overlay_page(ui),
                    Page::Customize => self.customize_page(ui),
                    Page::Games => self.games_page(ui),
                    Page::Settings => self.settings_page(ui),
                });
            },
        );
        self.show_toast(&ctx);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if self.config != self.saved {
            self.save();
        }
    }

    fn clear_color(&self, v: &egui::Visuals) -> [f32; 4] {
        v.panel_fill.to_normalized_gamma_f32()
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }
}
