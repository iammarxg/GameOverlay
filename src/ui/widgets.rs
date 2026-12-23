//! The app's own controls. All of them work with the keyboard and describe themselves to screen readers.
use super::theme::{Pal, body, strong};
use eframe::egui::{
    self, Align2, Color32, Context, CornerRadius, CursorIcon, Id, Key, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui,
    Vec2, WidgetInfo, pos2, vec2,
};
use std::cell::Cell;

thread_local! {
    pub static REDUCE_MOTION: Cell<bool> = const { Cell::new(false) };
}
pub fn reduce_motion() -> bool {
    REDUCE_MOTION.get()
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}
/// Goes about 5% past the end and settles back.
fn settle(t: f32) -> f32 {
    let c = 1.1;
    1.0 + (c + 1.0) * (t - 1.0).powi(3) + c * (t - 1.0).powi(2)
}

fn tween(ctx: &Context, id: Id, target: f32, secs: f32, curve: fn(f32) -> f32) -> f32 {
    let now = ctx.input(|i| i.time);
    let (mut from, mut to, mut start) = ctx.data(|d| d.get_temp::<(f32, f32, f64)>(id)).unwrap_or((target, target, now - 10.0));
    let at = |from: f32, to: f32, start: f64| {
        let t = ((now - start) as f32 / secs).clamp(0.0, 1.0);
        if reduce_motion() || t >= 1.0 { to } else { from + (to - from) * curve(t) }
    };
    if to != target {
        (from, to, start) = (at(from, to, start), target, now);
    }
    ctx.data_mut(|d| d.insert_temp(id, (from, to, start)));
    let v = at(from, to, start);
    if !reduce_motion() && (v != to || (now - start) < f64::from(secs)) {
        ctx.request_repaint();
    }
    v
}

pub fn glide(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    tween(ctx, id, target, secs, ease_out)
}
pub fn spring(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    tween(ctx, id, target, secs, settle)
}
/// Runs from 0 to 1 after `key` changes. The first key ever seen counts as already there.
pub fn enter(ctx: &Context, id: &str, key: impl std::hash::Hash + std::fmt::Debug, secs: f32) -> f32 {
    let id = Id::unique(("enter", id));
    let key = Id::unique(key);
    let now = ctx.input(|i| i.time);
    let (old, mut start) = ctx.data(|d| d.get_temp::<(Id, f64)>(id)).unwrap_or((key, now - 10.0));
    if old != key {
        start = now;
    }
    ctx.data_mut(|d| d.insert_temp(id, (key, start)));
    let t = ((now - start) as f32 / secs).clamp(0.0, 1.0);
    if reduce_motion() || t >= 1.0 {
        return 1.0;
    }
    ctx.request_repaint();
    ease_out(t)
}

/// Fades content in while it moves the last bit into place. `t` comes from [`enter`].
pub fn arrive<R>(ui: &mut Ui, t: f32, from: Vec2, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.with_visual_transform(egui::emath::TSTransform::from_translation(from * (1.0 - t)), |ui| {
        ui.multiply_opacity(t);
        add(ui)
    })
    .inner
}

/// A menu that opens from `r`: it fades and slides out of its button, and goes back the same way, a little faster.
pub fn menu(r: &Response, align: egui::RectAlign, add: impl FnOnce(&mut Ui)) {
    let ctx = &r.ctx;
    let id = egui::Popup::default_response_id(r);
    let was_open = egui::Popup::is_id_open(ctx, id);
    let opening_now = r.clicked() && !was_open;
    if opening_now {
        egui::Popup::open_id(ctx, id);
    } else if r.clicked() {
        egui::Popup::close_id(ctx, id);
    }
    let open = egui::Popup::is_id_open(ctx, id);
    let t = glide(ctx, id.with("t"), if open { 1.0 } else { 0.0 }, if open { 0.22 } else { 0.14 });
    let layer = egui::LayerId::new(egui::PopupKind::Menu.order(), id);
    if !open && t <= 0.0 {
        ctx.set_transform_layer(layer, egui::emath::TSTransform::IDENTITY);
        return;
    }
    let close = if !open { egui::PopupCloseBehavior::IgnoreClicks } else { egui::PopupCloseBehavior::CloseOnClick };
    let popup = egui::Popup::menu(r)
        .align(align)
        .gap(6.0)
        .close_behavior(close)
        .kind(if open { egui::PopupKind::Menu } else { egui::PopupKind::Popup })
        .interactable(true)
        .frame(egui::Frame::popup(&ctx.global_style()).multiply_with_opacity(t));
    let popup = if open { popup.open_memory(opening_now.then_some(egui::SetOpenCommand::Bool(true))) } else { popup.open(true) };
    let shown = popup.show(|ui| {
        ui.multiply_opacity(t);
        if !open {
            ui.disable();
        }
        add(ui);
    });
    if open && !egui::Popup::is_id_open(ctx, id) {
        ctx.request_repaint();
    }
    if let Some(s) = shown {
        let away = if s.response.rect.center().y > r.rect.center().y { -10.0 } else { 10.0 };
        ctx.set_transform_layer(layer, egui::emath::TSTransform::from_translation(vec2(0.0, away * (1.0 - t))));
    }
}

fn hover(ui: &Ui, r: &Response) -> f32 {
    glide(ui.ctx(), r.id.with("hover"), if r.hovered() || r.has_focus() { 1.0 } else { 0.0 }, 0.18)
}

fn focus_ring(ui: &Ui, r: &Response, rect: Rect, radius: u8) {
    if r.has_focus() {
        let p = Pal::of(ui.ctx());
        ui.painter().rect_stroke(rect.expand(3.0), CornerRadius::same(radius + 3), Stroke::new(2.0, p.text), StrokeKind::Middle);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    None,
    Chevron(f32),
    Check,
    Trash,
    Undo,
    Layers,
    Pad,
    Sliders,
    Gear,
    Up,
    Down,
    Close,
}

pub fn icon(p: &Painter, c: Pos2, icon: Icon, col: Color32) {
    let s = Stroke::new(1.8, col);
    let line = |pts: &[(f32, f32)]| p.add(Shape::line(pts.iter().map(|(x, y)| c + vec2(*x, *y)).collect(), s));
    match icon {
        Icon::None => {}
        Icon::Chevron(open) => {
            let y = 2.5 - 5.0 * open;
            line(&[(-4.5, -y), (0.0, y), (4.5, -y)]);
        }
        Icon::Check => {
            line(&[(-5.0, 0.5), (-1.5, 4.0), (5.5, -4.0)]);
        }
        Icon::Trash => {
            line(&[(-6.5, -4.5), (6.5, -4.5)]);
            line(&[(-2.0, -4.5), (-2.0, -7.0), (2.0, -7.0), (2.0, -4.5)]);
            line(&[(-5.0, -4.5), (-4.2, 7.0), (4.2, 7.0), (5.0, -4.5)]);
        }
        Icon::Undo => {
            line(&[(-2.5, -7.0), (-6.0, -3.0), (-2.5, 1.0)]);
            line(&[(-6.0, -3.0), (2.0, -3.0), (5.0, -1.8), (6.0, 1.0), (5.0, 3.8), (2.0, 5.0), (-3.0, 5.0)]);
        }
        Icon::Layers => {
            for r in [(-7.5, -7.0, 6.5, 14.0), (1.0, -7.0, 6.5, 6.0), (1.0, 1.0, 6.5, 6.0)] {
                p.rect_stroke(Rect::from_min_size(c + vec2(r.0, r.1), vec2(r.2, r.3)), CornerRadius::same(2), s, StrokeKind::Middle);
            }
        }
        Icon::Pad => {
            p.rect_stroke(Rect::from_center_size(c, vec2(17.0, 11.0)), CornerRadius::same(5), s, StrokeKind::Middle);
            line(&[(-5.0, -2.0), (-5.0, 2.0)]);
            line(&[(-7.0, 0.0), (-3.0, 0.0)]);
            p.circle_filled(c + vec2(4.5, 0.0), 1.6, col);
        }
        Icon::Gear => {
            p.circle_stroke(c, 2.6, s);
            p.circle_stroke(c, 5.8, s);
            for i in 0..8 {
                let v = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4);
                p.line_segment([c + v * 6.0, c + v * 8.6], Stroke::new(2.4, col));
            }
        }
        Icon::Up => {
            line(&[(0.0, 6.0), (0.0, -6.0)]);
            line(&[(-4.5, -1.5), (0.0, -6.0), (4.5, -1.5)]);
        }
        Icon::Down => {
            line(&[(0.0, -6.0), (0.0, 6.0)]);
            line(&[(-4.5, 1.5), (0.0, 6.0), (4.5, 1.5)]);
        }
        Icon::Sliders => {
            for (y, knob) in [(-5.0, 3.0), (0.0, -3.0), (5.0, 1.0)] {
                line(&[(-8.0, y), (8.0, y)]);
                p.circle_filled(c + vec2(knob, y), 2.6, col);
            }
        }
        Icon::Close => {
            line(&[(-4.5, -4.5), (4.5, 4.5)]);
            line(&[(-4.5, 4.5), (4.5, -4.5)]);
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Plain,
    Danger,
}

pub fn button(ui: &mut Ui, label: &str, kind: Kind) -> Response {
    button_with(ui, Icon::None, label, kind)
}

/// `label` is always spoken; it is drawn unless the button is icon-only (see [`icon_button`]).
pub fn button_with(ui: &mut Ui, ic: Icon, label: &str, kind: Kind) -> Response {
    let p = Pal::of(ui.ctx());
    let col = match kind {
        Kind::Primary => p.ink,
        Kind::Danger => p.danger,
        _ => p.text,
    };
    let g = ui.painter().layout_no_wrap(label.into(), strong(14.0), col);
    let lead = if ic == Icon::None { 0.0 } else { 24.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + lead + 32.0, 40.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let h = hover(ui, &r);
    let press = spring(ui.ctx(), r.id.with("press"), if r.is_pointer_button_down_on() { 1.0 } else { 0.0 }, 0.22);
    let vis = rect.shrink2(rect.size() * 0.015 * press);
    let (fill, line) = match kind {
        Kind::Primary => (p.accent.lerp_to_gamma(p.text, 0.12 * h), Color32::TRANSPARENT),
        Kind::Danger => (p.danger.gamma_multiply(0.12 * h), p.line),
        Kind::Plain => (p.panel.lerp_to_gamma(p.raised, h), p.line),
    };
    ui.painter().rect(vis, CornerRadius::same(10), fill, Stroke::new(1.0, line), StrokeKind::Inside);
    if ic != Icon::None {
        icon(ui.painter(), pos2(vis.left() + 24.0, vis.center().y), ic, col);
    }
    ui.painter().galley(pos2(vis.left() + 16.0 + lead, vis.center().y - g.size().y / 2.0), g, col);
    focus_ring(ui, &r, vis, 10);
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn icon_button(ui: &mut Ui, ic: Icon, label: &str) -> Response {
    let p = Pal::of(ui.ctx());
    let (rect, r) = ui.allocate_exact_size(vec2(40.0, 40.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    let h = hover(ui, &r);
    ui.painter().rect_filled(rect, CornerRadius::same(10), p.raised.gamma_multiply(h));
    let col = p.muted.lerp_to_gamma(p.text, h);
    icon(ui.painter(), rect.center(), ic, col);
    focus_ring(ui, &r, rect, 10);
    r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(label)
}

/// A row of choices with a highlight that slides to the chosen one.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, name: &str, value: &mut T, options: &[(T, &str)]) -> bool {
    let p = Pal::of(ui.ctx());
    let galleys: Vec<_> = options.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), strong(14.0), Color32::PLACEHOLDER)).collect();
    let total: f32 = galleys.iter().map(|g| g.size().x + 28.0).sum::<f32>() + 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 40.0), Sense::hover());
    ui.painter().rect(rect, CornerRadius::same(10), p.bg, Stroke::new(1.0, p.line), StrokeKind::Inside);
    let base = ui.scope_id().with(name);
    let mark = ui.painter().add(Shape::Noop);
    let mut x = rect.left() + 3.0;
    let mut changed = false;
    let mut sel = Rect::NOTHING;
    for (i, ((v, label), g)) in options.iter().zip(galleys).enumerate() {
        let cell = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(g.size().x + 28.0, 34.0));
        x = cell.right();
        let r = ui.interact(cell, base.with(i), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        if r.clicked() && *value != *v {
            *value = *v;
            changed = true;
        }
        let on = *value == *v;
        r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, format!("{name}: {label}")));
        if on {
            sel = cell;
        }
        let h = hover(ui, &r);
        let col = if on { p.text } else { p.muted.lerp_to_gamma(p.text, h) };
        ui.painter().galley_with_override_text_color(cell.center() - g.size() / 2.0, g, col);
        focus_ring(ui, &r, cell.shrink(2.0), 6);
    }
    if sel.is_positive() {
        let l = glide(ui.ctx(), base.with("l"), sel.left() - rect.left(), 0.28) + rect.left();
        let w = glide(ui.ctx(), base.with("w"), sel.width(), 0.28);
        let m = Rect::from_min_size(pos2(l, sel.top()), vec2(w, sel.height()));
        ui.painter().set(mark, Shape::rect_filled(m, CornerRadius::same(7), p.raised));
    }
    changed
}

/// A menu row. Used by dropdowns and other popups.
pub fn menu_row(ui: &mut Ui, label: &str, chosen: bool, width: f32) -> Response {
    let p = Pal::of(ui.ctx());
    let (rect, r) = ui.allocate_exact_size(vec2(width, 36.0), Sense::click());
    r.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), chosen, label));
    let h = hover(ui, &r);
    ui.painter().rect_filled(rect, CornerRadius::same(8), p.raised.gamma_multiply(h));
    let clip = ui.painter().with_clip_rect(rect.with_max_x(rect.right() - if chosen { 30.0 } else { 10.0 }));
    clip.text(pos2(rect.left() + 12.0, rect.center().y), Align2::LEFT_CENTER, label, if chosen { strong(14.0) } else { body(14.0) }, p.text);
    if chosen {
        icon(ui.painter(), pos2(rect.right() - 16.0, rect.center().y), Icon::Check, p.accent);
    }
    r.on_hover_cursor(CursorIcon::PointingHand)
}

pub fn dropdown<T: PartialEq + Clone>(ui: &mut Ui, name: &str, width: f32, value: &mut T, options: &[(T, String)]) -> bool {
    dropdown_said(ui, name, width, value, options, "Choose")
}

/// A dropdown that says `none` while nothing in it is chosen.
pub fn dropdown_said<T: PartialEq + Clone>(ui: &mut Ui, name: &str, width: f32, value: &mut T, options: &[(T, String)], none: &str) -> bool {
    let p = Pal::of(ui.ctx());
    let current = options.iter().find(|(v, _)| v == value).map_or(none, |x| x.1.as_str());
    let (rect, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
    let r = ui.interact(rect, ui.scope_id().with(name), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    r.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, format!("{name}: {current}")));
    let h = hover(ui, &r);
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&r));
    let line = if open { p.accent } else { p.line.lerp_to_gamma(p.muted, h) };
    ui.painter().rect(rect, CornerRadius::same(10), p.bg, Stroke::new(1.0, line), StrokeKind::Inside);
    ui.painter().with_clip_rect(rect.with_max_x(rect.right() - 30.0)).text(
        pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        current,
        body(14.0),
        p.text,
    );
    let turn = spring(ui.ctx(), r.id.with("turn"), if open { 1.0 } else { 0.0 }, 0.3);
    icon(ui.painter(), pos2(rect.right() - 18.0, rect.center().y), Icon::Chevron(turn), p.muted);
    focus_ring(ui, &r, rect, 10);
    let mut changed = false;
    // For its first frames, an opened menu brings the current choice into view.
    let age = r.id.with("age");
    if !open {
        ui.data_mut(|d| d.insert_temp(age, 0u8));
    }
    menu(&r, egui::RectAlign::BOTTOM_START, |ui| {
        let fresh = ui.data_mut(|d| {
            let n = d.get_temp_mut_or(age, 0u8);
            *n = n.saturating_add(1);
            *n <= 3
        });
        ui.spacing_mut().item_spacing.y = 2.0;
        egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
            for (v, label) in options {
                let row = menu_row(ui, label, v == value, width - 12.0);
                if open && fresh && v == value {
                    row.scroll_to_me_animation(Some(egui::Align::Center), egui::style::ScrollAnimation::none());
                }
                if row.clicked() && v != value {
                    *value = v.clone();
                    changed = true;
                }
            }
        });
    });
    changed
}

/// `t` runs from 0 to 1. Arrow keys move by `step`.
pub fn slider(ui: &mut Ui, name: &str, width: f32, t: &mut f32, step: f32, said: &str) -> bool {
    let p = Pal::of(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
    let r = ui.interact(rect, ui.scope_id().with(name), Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
    let (a, b) = (rect.left() + 10.0, rect.right() - 10.0);
    *t = t.clamp(0.0, 1.0);
    let old = *t;
    if let (true, Some(at)) = (r.dragged() || r.clicked(), r.interact_pointer_pos()) {
        *t = ((at.x - a) / (b - a)).clamp(0.0, 1.0);
        *t = (*t / step).round() * step;
    }
    if r.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(r.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let d = ui.input(|i| f32::from(i.key_pressed(Key::ArrowRight)) - f32::from(i.key_pressed(Key::ArrowLeft)));
        if d != 0.0 {
            *t = (*t + d * step).clamp(0.0, 1.0);
        }
    }
    *t = t.clamp(0.0, 1.0);
    r.widget_info(|| WidgetInfo::slider(true, f64::from(old), format!("{name}: {said}")));
    let shown = if r.dragged() { *t } else { glide(ui.ctx(), r.id.with("t"), *t, 0.25) };
    if r.dragged() {
        glide(ui.ctx(), r.id.with("t"), *t, 0.001);
    }
    let y = rect.center().y;
    let x = a + (b - a) * shown;
    let bar = |x0: f32, x1: f32, c: Color32| ui.painter().rect_filled(Rect::from_x_y_ranges(x0..=x1, y - 2.5..=y + 2.5), CornerRadius::same(3), c);
    bar(a, b, p.line);
    bar(a, x, p.accent);
    let grow = glide(ui.ctx(), r.id.with("grow"), if r.dragged() || r.hovered() { 1.0 } else { 0.0 }, 0.18);
    ui.painter().circle(pos2(x, y), 8.0 + grow, p.accent, Stroke::new(3.0, p.panel));
    if r.has_focus() {
        ui.painter().circle_stroke(pos2(x, y), 12.0, Stroke::new(2.0, p.text));
    }
    *t != old
}

pub fn switch(ui: &mut Ui, name: &str, on: &mut bool) -> bool {
    let p = Pal::of(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(44.0, 40.0), Sense::hover());
    let r = ui.interact(rect, ui.scope_id().with(name), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if r.clicked() {
        *on = !*on;
    }
    r.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, name));
    let t = spring(ui.ctx(), r.id.with("t"), if *on { 1.0 } else { 0.0 }, 0.3);
    let track = Rect::from_center_size(rect.center(), vec2(44.0, 26.0));
    let k = t.clamp(0.0, 1.0);
    ui.painter().rect(
        track,
        CornerRadius::same(13),
        p.raised.lerp_to_gamma(p.accent, k),
        Stroke::new(1.0, p.muted.gamma_multiply(1.0 - k)),
        StrokeKind::Inside,
    );
    ui.painter().circle_filled(pos2(track.left() + 13.0 + 18.0 * t, track.center().y), 9.0, p.text.lerp_to_gamma(p.ink, k));
    focus_ring(ui, &r, track, 13);
    r.clicked()
}

/// A line of text to type in. `hint` shows while it is empty.
pub fn text_field(ui: &mut Ui, name: &str, width: f32, text: &mut String, hint: &str) -> bool {
    let p = Pal::of(ui.ctx());
    let edit = egui::TextEdit::singleline(text)
        .id(ui.scope_id().with(name))
        .hint_text(egui::RichText::new(hint).color(p.muted))
        .font(body(14.0))
        .char_limit(24)
        .desired_width(width - 24.0)
        .margin(egui::Margin::symmetric(12, 10));
    ui.add(edit).changed()
}

/// A round button in a colour. Opens a picker, where the colour can also be typed or taken back.
pub fn colour_well(ui: &mut Ui, name: &str, colour: &mut Option<[u8; 3]>, usual: [u8; 3]) -> bool {
    let p = Pal::of(ui.ctx());
    let now = colour.unwrap_or(usual);
    let (rect, r) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("{name}: {}", hex(now))));
    let h = hover(ui, &r);
    ui.painter().circle(rect.center(), 13.0, Color32::from_rgb(now[0], now[1], now[2]), Stroke::new(1.0, p.muted.lerp_to_gamma(p.text, h)));
    if colour.is_some() {
        ui.painter().circle_stroke(rect.center(), 16.0, Stroke::new(2.0, p.accent));
    }
    focus_ring(ui, &r, rect.shrink(3.0), 15);
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    let mut changed = false;
    egui::Popup::from_toggle_button_response(&r).gap(6.0).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_width(PICKER);
        let mut c = now;
        if picker(ui, &mut c) {
            *colour = Some(c);
            changed = true;
        }
        ui.horizontal(|ui| {
            // Kept apart from the colour while it is typed, because half a code is no colour yet.
            let id = r.id.with("typed");
            let mut typed = ui.data(|d| d.get_temp::<([u8; 3], String)>(id)).filter(|t| t.0 == c).map_or_else(|| hex(c), |t| t.1);
            if text_field(ui, "code", 104.0, &mut typed, "RRGGBB")
                && let Some(new) = unhex(&typed)
            {
                (c, *colour, changed) = (new, Some(new), true);
            }
            ui.data_mut(|d| d.insert_temp(id, (c, typed)));
            if colour.is_some() && button(ui, "Reset", Kind::Plain).clicked() {
                (*colour, changed) = (None, true);
            }
        });
    });
    r.on_hover_text(name);
    changed
}

const PICKER: f32 = 208.0;

fn hex(c: [u8; 3]) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}
fn unhex(t: &str) -> Option<[u8; 3]> {
    let t = t.trim().trim_start_matches('#');
    let v = u32::from_str_radix(t, 16).ok().filter(|_| t.len() == 6)?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

/// A square for how strong and bright, and a strip for the hue.
fn picker(ui: &mut Ui, c: &mut [u8; 3]) -> bool {
    use egui::ecolor::Hsva;
    let p = Pal::of(ui.ctx());
    let id = ui.scope_id().with("picker");
    // Grey has no hue and black no strength, so the last ones are remembered.
    let kept: Option<(Hsva, [u8; 3])> = ui.data(|d| d.get_temp(id));
    let mut v = kept.filter(|k| k.1 == *c).map_or_else(|| Hsva::from_srgb(*c), |k| k.0);
    let paint = |ui: &Ui, rect: Rect, (nx, ny): (u32, u32), at: &dyn Fn(f32, f32) -> Color32| {
        let mut m = egui::Mesh::default();
        for y in 0..=ny {
            for x in 0..=nx {
                let (fx, fy) = (x as f32 / nx as f32, y as f32 / ny as f32);
                m.colored_vertex(rect.min + rect.size() * vec2(fx, fy), at(fx, fy));
                if x < nx && y < ny {
                    let i = y * (nx + 1) + x;
                    m.add_triangle(i, i + 1, i + nx + 1);
                    m.add_triangle(i + 1, i + nx + 2, i + nx + 1);
                }
            }
        }
        ui.painter().add(m);
    };
    let place = |r: &Response, rect: Rect| {
        let at = r.interact_pointer_pos().filter(|_| r.is_pointer_button_down_on() || r.clicked())?;
        Some(((at - rect.min) / rect.size()).clamp(Vec2::ZERO, Vec2::splat(1.0)))
    };
    let mut changed = false;
    let (square, r) = ui.allocate_exact_size(vec2(PICKER, 130.0), Sense::click_and_drag());
    r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Strength and brightness"));
    if let Some(at) = place(&r, square) {
        (v.s, v.v, changed) = (at.x, 1.0 - at.y, true);
    }
    let (strip, r) = ui.allocate_exact_size(vec2(PICKER, 18.0), Sense::click_and_drag());
    r.widget_info(|| WidgetInfo::labeled(Role::Image, true, "Hue"));
    if let Some(at) = place(&r, strip) {
        (v.h, changed) = (at.x.min(0.999), true);
    }
    paint(ui, square, (16, 12), &|x, y| Hsva::new(v.h, x, 1.0 - y, 1.0).into());
    paint(ui, strip, (24, 1), &|x, _| Hsva::new(x, 1.0, 1.0, 1.0).into());
    let ring = |at: Pos2, fill: Color32| {
        ui.painter().circle(at, 7.0, fill, Stroke::new(2.0, Color32::WHITE));
        ui.painter().circle_stroke(at, 8.5, Stroke::new(1.0, Color32::from_black_alpha(140)));
    };
    ring(square.min + square.size() * vec2(v.s, 1.0 - v.v), v.into());
    ring(pos2(strip.left() + strip.width() * v.h, strip.center().y), Hsva::new(v.h, 1.0, 1.0, 1.0).into());
    ui.painter().rect_stroke(square, CornerRadius::ZERO, Stroke::new(1.0, p.line), StrokeKind::Outside);
    if changed {
        *c = v.to_srgb();
    }
    ui.data_mut(|d| d.insert_temp(id, (v, *c)));
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_codes() {
        assert_eq!(unhex("#FF9C94"), Some([0xFF, 0x9C, 0x94]));
        assert_eq!(unhex("ff9c94"), Some([0xFF, 0x9C, 0x94]));
        assert_eq!((unhex("ff9c9"), unhex("zzzzzz"), unhex("")), (None, None, None));
        assert_eq!(hex([1, 2, 255]), "0102FF");
    }
}
