//! The page where everything can be changed: which readings show, how each looks, and how numbers are counted.
use super::app::{App, aside, colour_sets, head, place_picker, row};
use super::scene;
use super::theme::{Pal, body, strong, title};
use super::widgets::{Icon, Kind as Button, *};
use crate::layout::{Kind, Layout, Size};
use crate::live::Live;
use crate::reading::{Bad, Reading, Style};
use eframe::egui::{
    self, Align2, CornerRadius, CursorIcon, Frame, Margin, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, Ui, WidgetInfo, pos2, vec2,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Tab {
    #[default]
    Readings,
    Look,
    Numbers,
}

/// What this page remembers while it is open.
#[derive(Default)]
pub struct State {
    pub tab: Tab,
    /// The reading whose own settings are open.
    open: Option<Reading>,
}

/// What a click in the list asks for. Done after drawing, when nothing is borrowed any more.
enum Act {
    Reading(Reading, bool),
    Widget(Kind, bool),
    Resize(Kind, Size),
    Shift(Reading, bool),
}

/// Colours offered for single readings: the accents of the overlay's sets, all readable on dark.
const SWATCHES: [[u8; 3]; 7] =
    [[0xFF, 0xB2, 0x7A], [0x8A, 0xB4, 0xFF], [0xD3, 0xE4, 0x6F], [0x6F, 0xD3, 0xE8], [0xFF, 0x8B, 0x5E], [0xB9, 0xA5, 0xFF], [0xFF, 0x9C, 0xC2]];

impl App {
    pub(super) fn customize_page(&mut self, ui: &mut Ui) {
        let full = ui.available_rect_before_wrap();
        let side = (full.width() * 0.34).clamp(210.0, 330.0);
        let left = full.with_max_x(full.right() - side - 20.0);
        let scene = Rect::from_min_max(pos2(full.right() - side, full.top()), full.max);
        scene::draw(ui.painter(), scene, self.day);
        self.preview(ui, scene);

        let mut ui_left = ui.new_child(egui::UiBuilder::new().max_rect(left));
        let ui_ = &mut ui_left;
        ui_.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - 230.0, 40.0), Sense::hover());
            let p = Pal::of(ui.ctx());
            ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, "Customize", title(28.0), p.text);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let names: Vec<(String, String)> = self.config.layout_names().into_iter().map(|n| (n.clone(), n)).collect();
                dropdown(ui, "Layout", 170.0, &mut self.config.layout, &names);
                let name = self.config.layout.clone();
                if Layout::ready(&name).is_some_and(|r| self.config.layouts.iter().any(|l| l.name == name && l.items != r.items))
                    && icon_button(ui, Icon::Undo, &format!("Put {name} back as it came")).clicked()
                {
                    let old = self.config.clone();
                    self.config.layouts.retain(|l| l.name != name);
                    self.say(&ui.ctx().clone(), format!("{name} is back as it came"), false, Some(old));
                }
            });
        });
        ui_.add_space(2.0);
        segmented(ui_, "Part", &mut self.customize.tab, &[(Tab::Readings, "Readings"), (Tab::Look, "Look"), (Tab::Numbers, "Numbers and graph")]);
        let tab = self.customize.tab;
        let t = enter(ui_.ctx(), "customize tab", tab, 0.24);
        ScrollArea::vertical().id_salt(("customize", tab)).auto_shrink([false, false]).show(ui_, |ui| {
            ui.set_max_width(ui.available_width() - 12.0);
            arrive(ui, t, vec2(0.0, 10.0), |ui| match tab {
                Tab::Readings => self.readings(ui),
                Tab::Look => self.look(ui),
                Tab::Numbers => self.numbers(ui),
            });
            ui.add_space(24.0);
        });
        ui.advance_cursor_after_rect(full);
    }

    // ---- Readings ----

    fn readings(&mut self, ui: &mut Ui) {
        let l = self.current();
        let mut act = None;
        for kind in Kind::CARDS.into_iter().filter(|k| *k != Kind::List) {
            self.group(ui, &l, kind, &mut act);
        }
        let Some(act) = act else { return };
        let mut new = l.clone();
        let (o, live) = (self.options(), self.live.clone());
        let have = o.have(&live);
        let fine = match act {
            Act::Reading(r, true) => {
                new.turn_on(r, have);
                true
            }
            Act::Reading(r, false) => new.turn_off(r, have),
            Act::Widget(k, true) if new.is_bar() || new.shows(Kind::List) => {
                k.usual(k.sizes()[0]).into_iter().for_each(|r| new.turn_on(r, &have));
                true
            }
            Act::Widget(k, true) => {
                new.add(k);
                true
            }
            Act::Widget(k, false) => {
                let mut fine = true;
                for r in k.readings().into_iter().filter(|r| l.has(*r)) {
                    fine &= new.turn_off(r, &have);
                }
                fine
            }
            Act::Resize(k, size) => {
                if let Some(i) = new.items.iter().position(|i| i.kind == k) {
                    new.resize(i, size);
                }
                true
            }
            Act::Shift(r, down) => {
                new.shift(r, down);
                true
            }
        };
        if !fine {
            self.say(&ui.ctx().clone(), "Something has to stay. Use the switch in Games to hide the overlay.", false, None);
        }
        if new != l {
            self.config.keep_layout(new);
        }
    }

    /// One widget and everything it can show.
    fn group(&mut self, ui: &mut Ui, l: &Layout, kind: Kind, act: &mut Option<Act>) {
        let p = Pal::of(ui.ctx());
        let all = kind.readings();
        let item = l.items.iter().find(|i| i.kind == kind);
        let mut on = all.iter().any(|r| l.has(*r));
        let single = all.len() == 1;
        ui.add_space(if single { 8.0 } else { 14.0 });
        if !single {
            ui.horizontal(|ui| {
                let sized = item.filter(|_| kind.sizes().len() > 1);
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width() - if sized.is_some() { 190.0 } else { 60.0 }, 40.0), Sense::hover());
                ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, kind.name(), title(18.0), p.text);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(14.0);
                    if switch(ui, &format!("Show {} widget", kind.name()), &mut on) {
                        *act = Some(Act::Widget(kind, on));
                    }
                    if let Some(i) = sized {
                        let mut size = i.size;
                        let sizes: Vec<(Size, String)> = kind.sizes().iter().map(|s| (*s, s.name().to_string())).collect();
                        if dropdown(ui, &format!("Size of {}", kind.name()), 112.0, &mut size, &sizes) {
                            *act = Some(Act::Resize(kind, size));
                        }
                    }
                });
            });
        }
        // Real numbers next to the names, so it's clear what this PC can tell.
        let o = self.options();
        let real = self.pc.as_ref().map(|pc| Live { pc: pc.clone(), ..self.live.clone() });
        Frame::new().fill(p.panel).stroke(Stroke::new(1.0, p.line)).corner_radius(12).inner_margin(Margin::symmetric(14, 4)).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, r) in all.into_iter().enumerate() {
                if n > 0 {
                    let y = ui.cursor().top();
                    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(1.0, p.line.gamma_multiply(0.6)));
                }
                let hidden = item.filter(|i| i.show.contains(&r)).is_some_and(|i| {
                    let have = o.have(&self.live);
                    have(r) && !i.visible(&have).contains(&r)
                });
                let says = match &real {
                    _ if hidden => "No room at this size".into(),
                    _ if r.needs_game() && !self.real => String::new(),
                    Some(live) => match o.cell(r, live) {
                        Some(c) if c.known() => c.text(),
                        _ if r == Reading::Graph || r.from_frames() => String::new(),
                        _ if matches!(r, Reading::CpuTemp | Reading::GpuHotspot) && !self.deep => "Turn on in Settings".into(),
                        _ => "Not on this PC".into(),
                    },
                    None => String::new(),
                };
                self.line(ui, l, r, &says, act);
            }
        });
    }

    fn line(&mut self, ui: &mut Ui, l: &Layout, r: Reading, says: &str, act: &mut Option<Act>) {
        let p = Pal::of(ui.ctx());
        let style = self.config.readings.get(&r).cloned().unwrap_or_default();
        let more = r != Reading::Graph;
        let open = self.customize.open == Some(r) && more;
        // Alone in its group, it has to say what it is.
        let usual = if r.home().readings().len() == 1 { r.home().name() } else { r.name() };
        ui.push_id(r, |ui| {
            // Everything is measured first, so that the switch can stand in the middle.
            let mut on = l.has(r);
            let lit = glide(ui.ctx(), ui.scope_id().with("on"), if on { 1.0 } else { 0.0 }, 0.18);
            let col = p.muted.lerp_to_gamma(p.text, lit);
            let says = ui.painter().layout_no_wrap(says.into(), body(13.5), p.muted);
            let room = ui.available_width() - 44.0 - 12.0 - says.size().x - 12.0 - if more { 30.0 } else { 0.0 };
            let name = ui.painter().layout(style.name.as_deref().unwrap_or(usual).into(), strong(14.5), col, room - 20.0);
            let about = ui.painter().layout(r.about().into(), body(13.0), p.muted, room);
            let tall = name.size().y + if r.about().is_empty() { 0.0 } else { 2.0 + about.size().y };
            let h = (tall + 14.0).max(44.0);
            ui.allocate_ui_with_layout(vec2(ui.available_width(), h), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if switch(ui, &format!("Show {}", r.listed()), &mut on) {
                    *act = Some(Act::Reading(r, on));
                }
                let (rect, hit) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
                let hit = if more { hit.on_hover_cursor(CursorIcon::PointingHand) } else { hit };
                let label = format!("Options for {}", r.listed());
                hit.widget_info(|| WidgetInfo::selected(Role::Button, more, open, &label));
                let paint = ui.painter();
                let at = pos2(rect.left(), rect.center().y - tall / 2.0);
                let under = at + vec2(0.0, name.size().y + 2.0);
                if let Some(c) = style.colour {
                    let dot = at + vec2(name.size().x + 11.0, name.size().y / 2.0);
                    paint.circle_filled(dot, 4.5, egui::Color32::from_rgb(c[0], c[1], c[2]));
                }
                paint.galley(at, name, col);
                if !r.about().is_empty() {
                    paint.galley(under, about, p.muted);
                }
                let right = if more { rect.right() - 30.0 } else { rect.right() };
                paint.galley(pos2(right - says.size().x, rect.center().y - says.size().y / 2.0), says, p.muted);
                if more {
                    let turn = spring(ui.ctx(), hit.id.with("turn"), if open { 1.0 } else { 0.0 }, 0.3);
                    let lit = if hit.hovered() || hit.has_focus() { p.text } else { p.muted };
                    icon(paint, pos2(rect.right() - 12.0, rect.center().y), Icon::Chevron(turn), lit);
                    if hit.has_focus() {
                        paint.rect_stroke(rect.shrink2(vec2(-4.0, 4.0)), CornerRadius::same(8), Stroke::new(2.0, p.text), StrokeKind::Inside);
                    }
                    if hit.clicked() {
                        self.customize.open = if open { None } else { Some(r) };
                    }
                }
            });
            if open {
                self.options_of(ui, l, r, usual, style, act);
            }
        });
    }

    /// Name, colour, warning and order of one reading.
    fn options_of(&mut self, ui: &mut Ui, l: &Layout, r: Reading, usual: &str, mut s: Style, act: &mut Option<Act>) {
        let before = s.clone();
        let t = enter(ui.ctx(), "reading options", r, 0.24);
        arrive(ui, t, vec2(0.0, -6.0), |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            if r != Reading::Limit {
                option(ui, "Name", |ui| {
                    let mut name = s.name.clone().unwrap_or_default();
                    if text_field(ui, "Name", 200.0, &mut name, usual) {
                        s.name = Some(name).filter(|n| !n.trim().is_empty());
                    }
                });
            }
            option(ui, "Colour", |ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                swatch(ui, &mut s.colour, None);
                // As many as fit, next to the button for any other colour.
                let fit = ((ui.available_width() - 40.0) / 33.0) as usize;
                for c in SWATCHES.into_iter().take(fit) {
                    swatch(ui, &mut s.colour, Some(c));
                }
                let mut own = s.colour.filter(|c| !SWATCHES.contains(c));
                if colour_well(ui, "Another colour", &mut own, s.colour.unwrap_or([255; 3])) {
                    s.colour = own;
                }
            });
            if let Some(w) = r.warning() {
                option(ui, "Turns red", |ui| {
                    let at = s.warn.unwrap_or(w.usual);
                    let mut on = at > 0.0;
                    if switch(ui, "Turns red", &mut on) {
                        s.warn = if on == (w.usual > 0.0) { None } else { Some(if on { (w.from + w.to) / 2.0 } else { 0.0 }) };
                    }
                    if !on {
                        return;
                    }
                    let warm = w.unit == "°" && self.config.fahrenheit;
                    let shown = if warm { at * 1.8 + 32.0 } else { at };
                    let text = format!("{} {shown:.0}{}", if w.bad == Bad::Above { "From" } else { "Below" }, w.unit);
                    let mut t = (at - w.from) / (w.to - w.from);
                    let room = (ui.available_width() - 100.0).clamp(80.0, 200.0);
                    if slider(ui, "Turns red at", room, &mut t, 1.0 / (w.to - w.from), &text) {
                        let v = (w.from + t * (w.to - w.from)).round();
                        s.warn = Some(v).filter(|v| *v != w.usual);
                    }
                    let p = Pal::of(ui.ctx());
                    ui.label(RichText::new(text).font(body(14.0)).color(p.text));
                });
            }
            if let Some((n, of)) = l.rank(r).filter(|(_, of)| *of > 1) {
                option(ui, "Order", |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    ui.add_enabled_ui(n > 0, |ui| {
                        if icon_button(ui, Icon::Up, "Move up").clicked() {
                            *act = Some(Act::Shift(r, false));
                        }
                    });
                    ui.add_enabled_ui(n + 1 < of, |ui| {
                        if icon_button(ui, Icon::Down, "Move down").clicked() {
                            *act = Some(Act::Shift(r, true));
                        }
                    });
                    let p = Pal::of(ui.ctx());
                    let first = if n == 0 && !l.is_bar() && !l.shows(Kind::List) { ", the big number" } else { "" };
                    ui.add_space(6.0);
                    ui.label(RichText::new(format!("{} of {of}{first}", n + 1)).font(body(14.0)).color(p.muted));
                });
            }
            ui.add_space(12.0);
        });
        if s != before {
            self.config.style(r, |x| *x = s);
        }
    }

    // ---- Look ----

    fn look(&mut self, ui: &mut Ui) {
        head(ui, "Size and place");
        let c = &mut self.config;
        amount(ui, "Size", "", &mut c.scale, (0.5, 2.0, 0.05), |v| format!("{:.0}%", v * 100.0));
        let mut place = self.current().place;
        row(ui, "Corner or side", "", |ui| {
            if place_picker(ui, &mut place) {
                self.move_to(place);
            }
        });
        let c = &mut self.config;
        amount(ui, "From the sides", "", &mut c.margin, (0.0, 400.0, 4.0), |v| format!("{v:.0}"));
        amount(ui, "From top and bottom", "", &mut c.margin_y, (0.0, 400.0, 4.0), |v| format!("{v:.0}"));

        head(ui, "Background");
        amount(ui, "How solid", "", &mut c.solid, (0.0, 1.0, 0.02), |v| format!("{:.0}%", v * 100.0));
        row(ui, "Between widgets", "", |ui| {
            segmented(ui, "Widgets", &mut c.joined, &[(false, "Separate cards"), (true, "One panel")]);
        });
        amount(ui, "Round corners", "", &mut c.radius, (0.0, 24.0, 1.0), |v| format!("{v:.0}"));
        row(ui, "Edge around letters", "Keeps text readable without a background", |ui| {
            switch(ui, "Edge around letters", &mut c.text_edge);
        });

        head(ui, "Colours");
        colour_sets(ui, &mut self.config.colours);
        ui.add_space(4.0);
        let c = &mut self.config;
        let set = c.colours.look(1.0);
        let own = &mut c.own_colours;
        for (name, under, mine, usual) in [
            ("Background", "", &mut own.back, set.back),
            ("Numbers", "", &mut own.text, set.text),
            ("Names", "", &mut own.muted, set.muted),
            ("Graph and frame blocks", "", &mut own.accent, set.accent),
            ("Warnings and stutters", "", &mut own.bad, set.bad),
        ] {
            row(ui, name, under, |ui| {
                colour_well(ui, name, mine, usual);
            });
        }
        if *own != Default::default() && button(ui, "Back to the set's colours", Button::Plain).clicked() {
            *own = Default::default();
        }
    }

    // ---- Numbers ----

    fn numbers(&mut self, ui: &mut Ui) {
        let c = &mut self.config;
        head(ui, "Numbers");
        row(ui, "New numbers", "More often costs a little more", |ui| {
            segmented(ui, "New numbers", &mut c.speed, &[(1.0, "1 a second"), (2.0, "2"), (4.0, "4"), (10.0, "10")]);
        });
        row(ui, "Temperatures", "", |ui| {
            segmented(ui, "Temperatures", &mut c.fahrenheit, &[(false, "°C"), (true, "°F")]);
        });
        row(ui, "Average and lows cover", "Older frames stop counting", |ui| {
            segmented(ui, "Average and lows cover", &mut c.low_minutes, &[(1.0, "1 minute"), (5.0, "5"), (0.0, "Whole game")]);
        });
        head(ui, "Frame time graph");
        row(ui, "Drawn as", "", |ui| {
            segmented(ui, "Graph drawn as", &mut c.graph_bars, &[(false, "Line"), (true, "Bars")]);
        });
        row(ui, "Covers", "Median and Longest look at the same time", |ui| {
            segmented(ui, "Graph covers", &mut c.graph_seconds, &[(5.0, "5 seconds"), (10.0, "10"), (30.0, "30")]);
        });
        row(ui, "Height", "A fixed height makes games comparable", |ui| {
            segmented(ui, "Graph height", &mut c.graph_top, &[(0.0, "Automatic"), (33.0, "33 ms"), (50.0, "50"), (100.0, "100")]);
        });
        ui.add_space(8.0);
        aside(ui, "Only what the overlay shows is read. Everything you switch off costs nothing.");
    }
}

/// One setting of a reading: its name, then the control.
fn option(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui)) {
    let p = Pal::of(ui.ctx());
    ui.horizontal(|ui| {
        ui.set_min_height(42.0);
        // Under the reading's name when there is room for it.
        ui.add_space(if ui.available_width() > 440.0 { 48.0 } else { 0.0 });
        let (rect, _) = ui.allocate_exact_size(vec2(72.0, 40.0), Sense::hover());
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, name, body(14.0), p.muted);
        add(ui);
    });
}

/// A colour to pick. `None` is the usual one.
fn swatch(ui: &mut Ui, now: &mut Option<[u8; 3]>, c: Option<[u8; 3]>) {
    let p = Pal::of(ui.ctx());
    let on = *now == c;
    let (rect, r) = ui.allocate_exact_size(vec2(30.0, 36.0), Sense::click());
    let name = c.map_or("Colour: usual".to_string(), |c| format!("Colour: {:02X}{:02X}{:02X}", c[0], c[1], c[2]));
    r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, &name));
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
    match c {
        Some(c) => {
            ui.painter().circle_filled(rect.center(), 9.0, egui::Color32::from_rgb(c[0], c[1], c[2]));
        }
        None => {
            // Crossed out: no colour of its own.
            ui.painter().circle_stroke(rect.center(), 8.5, Stroke::new(1.5, p.muted));
            let v = vec2(6.0, -6.0);
            ui.painter().line_segment([rect.center() - v, rect.center() + v], Stroke::new(1.5, p.muted));
        }
    }
    ui.painter().circle_stroke(rect.center(), 12.0, Stroke::new(2.0, if r.has_focus() { p.text } else { p.accent }.gamma_multiply(lit)));
    if r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(if c.is_none() { "Usual colour" } else { "" }).clicked() {
        *now = c;
    }
}

/// A slider in a row, with its value behind it. `range` is from, to and step.
fn amount(ui: &mut Ui, name: &str, under: &str, v: &mut f32, range: (f32, f32, f32), text: impl Fn(f32) -> String) {
    let (from, to, step) = range;
    row(ui, name, under, |ui| {
        let mut t = (*v - from) / (to - from);
        let room = (ui.available_width() - 64.0).clamp(100.0, 260.0);
        if slider(ui, name, room, &mut t, step / (to - from), &text(*v)) {
            *v = ((from + t * (to - from)) / step).round() * step;
        }
        let p = Pal::of(ui.ctx());
        ui.label(RichText::new(text(*v)).font(body(14.0)).color(p.muted));
    });
}
