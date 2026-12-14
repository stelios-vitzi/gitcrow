//! Controls with the mockup's metrics: 28px buttons, 6px radius, tonal hover/press,
//! sunken fields with a focus ring, segmented controls, chips and key caps.
use super::{
    icons::{self, Icon},
    logos,
    theme::{self, Theme, with_alpha},
};
use eframe::egui::{
    self, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Painter, Pos2, Rect, Response, Sense, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, pos2, vec2,
};

pub const SPLITTER_GAP: f32 = 8.0;

/// egui's menu style with tighter rows: menu items size to their text instead of the
/// 26px control height. Touch-sized (compact) windows keep the larger targets.
fn menu_style(touch: bool) -> impl Fn(&mut egui::Style) + Send + Sync + 'static {
    move |style| {
        egui::containers::menu::menu_style(style);
        if !touch {
            style.spacing.interact_size.y = 20.0;
            style.spacing.button_padding.y = 2.0;
            style.spacing.item_spacing.y = 1.0;
        }
    }
}

fn touch(response: &Response) -> bool {
    response.ctx.content_rect().width() <= super::views::COMPACT_BREAKPOINT
}

/// Right-click menu on `response`, in the compact menu style.
pub fn context_menu(response: &Response, add: impl FnOnce(&mut Ui)) {
    egui::Popup::context_menu(response)
        .style(menu_style(touch(response)))
        .show(add);
}

/// Drop-down menu toggled by clicking `response`, in the compact menu style.
pub fn popup_menu(response: &Response, add: impl FnOnce(&mut Ui)) {
    egui::Popup::menu(response).style(menu_style(touch(response))).show(add);
}

#[derive(Clone, Copy)]
pub enum SplitSide {
    Left,
    Top,
    Bottom,
}

impl SplitSide {
    fn position(self, rect: Rect, size: f32) -> f32 {
        match self {
            Self::Left => rect.left() + size,
            Self::Top => rect.top() + size,
            Self::Bottom => rect.bottom() - size - SPLITTER_GAP,
        }
    }

    fn rects(self, rect: Rect, size: f32) -> (Rect, Rect, Rect) {
        let position = self.position(rect, size);
        if matches!(self, Self::Left) {
            let start = pos2(position, rect.top());
            let end = pos2(position + SPLITTER_GAP, rect.bottom());
            (
                Rect::from_min_max(rect.min, pos2(start.x, rect.bottom())),
                Rect::from_min_max(start, end),
                Rect::from_min_max(pos2(end.x, rect.top()), rect.max),
            )
        } else {
            let start = pos2(rect.left(), position);
            let end = pos2(rect.right(), position + SPLITTER_GAP);
            (
                Rect::from_min_max(rect.min, pos2(rect.right(), start.y)),
                Rect::from_min_max(start, end),
                Rect::from_min_max(pos2(rect.left(), end.y), rect.max),
            )
        }
    }
}

pub struct Splitter {
    pub side: SplitSide,
    pub label: &'static str,
    pub default: f32,
    pub min: f32,
    pub max: f32,
}

impl Splitter {
    pub fn show(self, ui: &Ui, t: &Theme, rect: Rect, saved: &mut Option<f32>) -> (Rect, Rect) {
        let horizontal = matches!(self.side, SplitSide::Left);
        let length = if horizontal { rect.width() } else { rect.height() };
        let max = self.max.min((length - SPLITTER_GAP).max(0.0)).max(0.0);
        let min = self.min.min(max);
        let size = saved.unwrap_or(self.default).clamp(min, max);
        let (_, handle, _) = self.side.rects(rect, size);
        let id = ui.make_persistent_id(self.label);
        let mut response = ui.interact(handle, id, Sense::click_and_drag());
        if response.is_pointer_button_down_on() {
            response.request_focus();
        }
        ui.memory_mut(|memory| {
            memory.set_focus_lock_filter(
                id,
                egui::EventFilter {
                    horizontal_arrows: horizontal,
                    vertical_arrows: !horizontal,
                    ..Default::default()
                },
            );
        });
        if response.hovered() || response.dragged() {
            ui.ctx().set_cursor_icon(if horizontal {
                CursorIcon::ResizeHorizontal
            } else {
                CursorIcon::ResizeVertical
            });
        }
        let (back, forward) = if horizontal {
            (egui::Key::ArrowLeft, egui::Key::ArrowRight)
        } else {
            (egui::Key::ArrowUp, egui::Key::ArrowDown)
        };
        let (reset, keyboard_delta) = if response.has_focus() {
            ui.input_mut(|input| {
                let modifiers = egui::Modifiers::NONE;
                let reset = input.consume_key(modifiers, egui::Key::Home);
                let delta = input.count_and_consume_key(modifiers, forward) as f32
                    - input.count_and_consume_key(modifiers, back) as f32;
                (reset, delta * 12.0)
            })
        } else {
            (false, 0.0)
        };
        let direction = if matches!(self.side, SplitSide::Bottom) {
            -1.0
        } else {
            1.0
        };
        let start_id = id.with("drag-start");
        if response.drag_started() {
            ui.data_mut(|data| data.insert_temp(start_id, size));
        }
        let next = if reset || response.double_clicked() {
            None
        } else if let Some(delta) = response.total_drag_delta() {
            let start = ui.data(|data| data.get_temp::<f32>(start_id)).unwrap_or(size);
            let movement = if horizontal { delta.x } else { delta.y };
            Some((start + direction * movement).clamp(min, max))
        } else if keyboard_delta != 0.0 {
            Some((size + direction * keyboard_delta).clamp(min, max))
        } else {
            *saved
        };
        if next != *saved {
            *saved = next;
            response.mark_changed();
            ui.ctx().request_repaint();
        }
        let (first, handle, second) = self.side.rects(rect, next.unwrap_or(self.default).clamp(min, max));
        let grip = if horizontal { vec2(2.0, 24.0) } else { vec2(24.0, 2.0) };
        let color = if response.has_focus() {
            t.focus_ring
        } else if response.hovered() || response.dragged() {
            t.accent
        } else {
            t.hairline
        };
        ui.painter()
            .rect_filled(Rect::from_center_size(handle.center(), grip), 1, color);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::accesskit::Role::Splitter, true, self.label));
        response.on_hover_text(format!(
            "{} · Drag or use arrow keys · Double-click or press Home to reset",
            self.label
        ));
        (first, second)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ghost,
    Primary,
}

pub struct Button<'a> {
    icon: Option<Icon>,
    label: Option<&'a str>,
    count: Option<String>,
    kbd: Option<&'a str>,
    kind: Kind,
    small: bool,
    enabled: bool,
    width: Option<f32>,
    height: Option<f32>,
    color: Option<Color32>,
}
impl<'a> Button<'a> {
    pub fn new(label: &'a str) -> Self {
        Self {
            icon: None,
            label: Some(label),
            count: None,
            kbd: None,
            kind: Kind::Ghost,
            small: false,
            enabled: true,
            width: None,
            height: None,
            color: None,
        }
    }
    pub fn icon(icon: Icon) -> Self {
        Self {
            icon: Some(icon),
            label: None,
            ..Self::new("")
        }
    }
    pub fn with_icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }
    pub fn count(mut self, count: impl ToString) -> Self {
        self.count = Some(count.to_string());
        self
    }
    pub fn kbd(mut self, kbd: &'a str) -> Self {
        self.kbd = Some(kbd);
        self
    }
    pub fn primary(mut self, primary: bool) -> Self {
        if primary {
            self.kind = Kind::Primary;
        }
        self
    }
    /// Overrides the label colour of a ghost button.
    pub fn color(mut self, color: Color32) -> Self {
        self.color = Some(color);
        self
    }
    pub fn small(mut self) -> Self {
        self.small = true;
        self
    }
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    fn metrics(&self) -> (f32, f32, f32, f32, FontId) {
        // height, horizontal padding, gap, icon size, font
        if self.small {
            (22.0, 8.0, 4.0, 12.0, theme::medium(10.5))
        } else {
            (28.0, 10.0, 6.0, 14.0, theme::medium(11.5))
        }
    }

    pub fn measure(&self, ui: &Ui) -> Vec2 {
        let (h, pad, gap, icon, font) = self.metrics();
        let h = self.height.unwrap_or(h);
        if self.label.is_none() && self.count.is_none() {
            return vec2(self.width.unwrap_or(h), h);
        }
        let mut w = pad * 2.0;
        let mut items = 0;
        if self.icon.is_some() {
            w += icon;
            items += 1;
        }
        let text_w = |s: &str, f: FontId| ui.painter().layout_no_wrap(s.to_owned(), f, Color32::WHITE).size().x;
        if let Some(label) = self.label {
            w += text_w(label, font.clone());
            items += 1;
        }
        if let Some(count) = &self.count {
            w += text_w(count, font.clone());
            items += 1;
        }
        if let Some(kbd) = self.kbd {
            w += kbd_width(ui, kbd);
            items += 1;
        }
        w += gap * (items.max(1) - 1) as f32;
        vec2(self.width.unwrap_or(w), h)
    }

    pub fn show(self, ui: &mut Ui, t: &Theme) -> Response {
        let size = self.measure(ui);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        self.paint_at(ui, t, rect, response)
    }

    pub fn show_at(self, ui: &mut Ui, t: &Theme, rect: Rect, id: Id) -> Response {
        let response = ui.interact(rect, id, Sense::click());
        self.paint_at(ui, t, rect, response)
    }

    fn paint_at(self, ui: &mut Ui, t: &Theme, rect: Rect, response: Response) -> Response {
        let (_, pad, gap, icon_size, font) = self.metrics();
        let hovered = self.enabled && response.hovered();
        let pressed = self.enabled && response.is_pointer_button_down_on();
        let hover = ui
            .ctx()
            .animate_bool_with_time(response.id.with("hover"), hovered, 0.14);
        let painter = ui.painter_at(rect.expand(8.0));
        let radius = CornerRadius::same(if self.small { 4 } else { 6 });
        let mut fg = match self.color {
            Some(color) => color,
            None if hovered => t.text1,
            None => t.text2,
        };
        match self.kind {
            Kind::Primary => {
                if self.enabled {
                    for shadow in [
                        egui::Shadow {
                            offset: [0, 1],
                            blur: 2,
                            spread: 0,
                            color: with_alpha(t.text1, 0.12),
                        },
                        egui::Shadow {
                            offset: [0, 4],
                            blur: 12,
                            spread: 0,
                            color: with_alpha(t.accent, 0.22),
                        },
                    ] {
                        painter.add(shadow.as_shape(rect, radius));
                    }
                }
                let fill = lerp(t.accent, t.accent_hover, hover);
                let fill = if self.enabled { fill } else { with_alpha(fill, 0.5) };
                painter.rect_filled(rect, radius, fill);
                fg = t.on_accent;
            }
            _ => {
                let base = Color32::TRANSPARENT;
                let fill = if pressed { t.press } else { lerp(base, t.hover, hover) };
                painter.rect_filled(rect, radius, fill);
            }
        }
        if self.enabled && response.has_focus() {
            t.focus_outline(&painter, rect, radius.nw);
        }
        // Press feedback: content shifts imperceptibly smaller (the mockup's scale .98).
        let rect = if pressed { rect.shrink(0.3) } else { rect };
        let alpha = if self.enabled { 1.0 } else { 0.42 };
        let fg = with_alpha(fg, alpha);
        let only_icon = self.label.is_none() && self.count.is_none();
        if only_icon {
            if let Some(icon) = self.icon {
                icons::paint(
                    &painter,
                    Rect::from_center_size(rect.center(), Vec2::splat(icon_size)),
                    icon,
                    fg,
                );
            }
        } else {
            let mut x = rect.left() + pad;
            let cy = rect.center().y;
            if let Some(icon) = self.icon {
                icons::paint(
                    &painter,
                    Rect::from_min_size(pos2(x, cy - icon_size / 2.0), Vec2::splat(icon_size)),
                    icon,
                    fg,
                );
                x += icon_size + gap;
            }
            if let Some(label) = self.label {
                let kbd_w = self.kbd.map_or(0.0, |key| kbd_width(ui, key) + gap);
                let max_w = self.kbd.map(|_| rect.right() - pad - x - kbd_w);
                let g = if let Some(max_w) = max_w {
                    elided(&painter, label, font.clone(), fg, max_w)
                } else {
                    painter.layout_no_wrap(label.to_owned(), font.clone(), fg)
                };
                let w = g.size().x;
                if self.icon.is_none() && self.count.is_none() && self.width.is_some() {
                    x = rect.center().x - w / 2.0;
                    x = x.min(rect.right() - pad - kbd_w - w).max(rect.left() + pad);
                }
                painter.galley(pos2(x, cy - g.size().y / 2.0), g, fg);
                x += w + gap;
            }
            if let Some(count) = &self.count {
                let c = with_alpha(fg, 0.72);
                let g = painter.layout_no_wrap(count.clone(), font.clone(), c);
                painter.galley(pos2(x, cy - g.size().y / 2.0), g, c);
            }
            if let Some(kbd) = self.kbd {
                let on_accent = self.kind == Kind::Primary;
                paint_kbd(
                    &painter,
                    t,
                    pos2(rect.right() - pad - kbd_width(ui, kbd), cy),
                    kbd,
                    on_accent,
                );
            }
        }
        let response = if self.enabled {
            response.on_hover_cursor(CursorIcon::Default)
        } else {
            response
        };
        if self.enabled {
            response
        } else {
            // Disabled controls never report clicks.
            let mut r = response;
            r.flags.remove(egui::response::Flags::CLICKED);
            r
        }
    }
}

pub fn lerp(a: Color32, b: Color32, t: f32) -> Color32 {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    let a = a.to_srgba_unmultiplied();
    let b = b.to_srgba_unmultiplied();
    let mix = |i: usize| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8;
    // Transparent → colour fades alpha only.
    if a[3] == 0 {
        return Color32::from_rgba_unmultiplied(b[0], b[1], b[2], (b[3] as f32 * t) as u8);
    }
    Color32::from_rgba_unmultiplied(mix(0), mix(1), mix(2), mix(3))
}

pub fn kbd_width(ui: &Ui, text: &str) -> f32 {
    ui.painter()
        .layout_no_wrap(text.to_owned(), theme::mono_medium(9.5), Color32::WHITE)
        .size()
        .x
        + 10.0
}

/// Key cap, vertically centred on `left_center`.
pub fn paint_kbd(painter: &Painter, t: &Theme, left_center: Pos2, text: &str, on_accent: bool) {
    let g = painter.layout_no_wrap(
        text.to_owned(),
        theme::mono_medium(9.5),
        if on_accent { t.on_accent } else { t.text3 },
    );
    let rect = Rect::from_min_size(pos2(left_center.x, left_center.y - 8.0), vec2(g.size().x + 10.0, 16.0));
    painter.rect_filled(
        rect,
        4,
        if on_accent {
            // Darker, not lighter: keeps the key legible on the accent in both themes.
            with_alpha(Color32::BLACK, 0.12)
        } else {
            t.hover
        },
    );
    painter.galley(
        rect.center() - g.size() / 2.0,
        g,
        if on_accent { t.on_accent } else { t.text3 },
    );
}

/// Corner radius of the input well.
pub const WELL_RADIUS: u8 = 8;

/// The neumorphic well every input sits in, shared by [`field`], [`text_area`], [`select`]
/// and the top bar's search trigger: carved into the canvas. It looks the same whether
/// hovered, focused or idle; the text cursor alone marks the focused input.
pub fn well(ui: &Ui, t: &Theme, rect: Rect) {
    t.carved(&ui.painter_at(rect), rect, WELL_RADIUS, t.carved_fill());
}

/// Form input: a full-width 30px [`field`] whose id is derived from `salt`.
pub fn input(ui: &mut Ui, t: &Theme, salt: impl egui::AsIdSalt, text: &mut String, hint: &str) -> Response {
    let width = ui.available_width();
    input_sized(ui, t, salt, text, hint, width)
}

/// [`input`] with an explicit width.
pub fn input_sized(
    ui: &mut Ui,
    t: &Theme,
    salt: impl egui::AsIdSalt,
    text: &mut String,
    hint: &str,
    width: f32,
) -> Response {
    let id = ui.make_persistent_id(salt);
    field(ui, t, id, text, hint, None, width, 30.0, false)
}

/// Form text box: a full-width [`text_area`] tall enough for `rows` lines of `font`.
/// Pass `&mut &str` for read-only text.
pub fn text_box(
    ui: &mut Ui,
    t: &Theme,
    salt: impl egui::AsIdSalt,
    text: &mut dyn egui::TextBuffer,
    hint: &str,
    rows: usize,
    font: FontId,
) -> Response {
    let id = ui.make_persistent_id(salt);
    let height = rows as f32 * font.size * 1.35 + 10.0;
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let enabled = ui.is_enabled();
    text_area(ui, t, rect, id, text, hint, enabled, font)
}

/// Sunken single-line input with optional leading icon. Returns the TextEdit response.
#[allow(clippy::too_many_arguments)]
pub fn field(
    ui: &mut Ui,
    t: &Theme,
    id: Id,
    text: &mut String,
    hint: &str,
    icon: Option<Icon>,
    width: f32,
    height: f32,
    password: bool,
) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    field_at(
        ui,
        t,
        rect,
        id,
        text,
        hint,
        icon,
        password,
        theme::sans(11.5),
        0.0,
        10.0,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn field_at(
    ui: &mut Ui,
    t: &Theme,
    rect: Rect,
    id: Id,
    text: &mut String,
    hint: &str,
    icon: Option<Icon>,
    password: bool,
    font: FontId,
    trailing_space: f32,
    pad_x: f32,
) -> Response {
    well(ui, t, rect);
    let painter = ui.painter_at(rect.expand(3.0));
    let mut inner = rect.shrink2(vec2(pad_x, 0.0));
    inner.max.x -= trailing_space;
    if let Some(icon) = icon {
        icons::paint(
            &painter,
            Rect::from_min_size(pos2(inner.left(), rect.center().y - 7.0), Vec2::splat(14.0)),
            icon,
            t.text3,
        );
        inner.min.x += 22.0;
    }
    let edit = TextEdit::singleline(text)
        .id(id)
        .frame(egui::Frame::NONE)
        .font(font.clone())
        .text_color(t.text1)
        .password(password)
        .margin(egui::Margin::ZERO)
        .align(egui::Align2::LEFT_CENTER)
        .hint_text(egui::RichText::new(hint).font(font).color(t.text3))
        .desired_width(inner.width());
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    let response = child.add_sized(inner.size(), edit);
    if password && let Some(mut state) = TextEdit::load_state(ui.ctx(), id) {
        state.clear_undoer();
        state.store(ui.ctx(), id);
    }
    response
}

/// A checkbox with a visible box: outlined sunken square when off, accent square with
/// a tick when on.
pub fn check(ui: &mut Ui, t: &Theme, value: &mut bool, label: &str) -> Response {
    const BOX: f32 = 15.0;
    let enabled = ui.is_enabled();
    let alpha = if enabled { 1.0 } else { 0.42 };
    let g = ui
        .painter()
        .layout_no_wrap(label.to_owned(), theme::sans(11.5), with_alpha(t.text1, alpha));
    let size = vec2(BOX + 8.0 + g.size().x, 22.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), enabled && response.hovered(), 0.12);
    let on = ui.ctx().animate_bool_with_time(response.id.with("on"), *value, 0.12);
    let painter = ui.painter_at(rect.expand(4.0));
    let b = Rect::from_center_size(pos2(rect.left() + BOX / 2.0, rect.center().y), Vec2::splat(BOX));
    let off = lerp(t.sunken, t.hover, hover);
    painter.rect_filled(b, 4, with_alpha(lerp(off, t.accent, on), alpha));
    if on < 1.0 {
        let edge = lerp(t.text3, t.text2, hover);
        painter.rect_stroke(
            b,
            4,
            Stroke::new(1.2_f32, with_alpha(edge, (1.0 - on) * alpha)),
            StrokeKind::Inside,
        );
    }
    if on > 0.0 {
        let p = |x: f32, y: f32| pos2(b.left() + x * BOX, b.top() + y * BOX);
        painter.add(egui::Shape::line(
            vec![p(0.26, 0.52), p(0.43, 0.69), p(0.75, 0.33)],
            Stroke::new(1.8_f32, with_alpha(t.on_accent, on * alpha)),
        ));
    }
    if enabled && response.has_focus() {
        t.focus_outline(&painter, b, 4);
    }
    painter.galley(pos2(b.right() + 8.0, rect.center().y - g.size().y / 2.0), g, t.text1);
    if enabled {
        response.on_hover_cursor(CursorIcon::Default)
    } else {
        response
    }
}

/// A sunken drop-down field (leading icon, value, chevron) matching [`field`]. Clicking
/// opens a list under it that `add` fills; picking an item closes it.
pub fn select(
    ui: &mut Ui,
    t: &Theme,
    icon: Option<Icon>,
    text: &str,
    width: f32,
    add: impl FnOnce(&mut Ui),
) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(width, 28.0), Sense::click());
    well(ui, t, rect);
    let painter = ui.painter_at(rect.expand(3.0));
    let mut x = rect.left() + 10.0;
    let cy = rect.center().y;
    if let Some(icon) = icon {
        icons::paint(
            &painter,
            Rect::from_min_size(pos2(x, cy - 7.0), Vec2::splat(14.0)),
            icon,
            t.text3,
        );
        x += 22.0;
    }
    let chevron = Rect::from_center_size(pos2(rect.right() - 16.0, cy), Vec2::splat(12.0));
    let g = elided(&painter, text, theme::sans(11.5), t.text1, chevron.left() - 6.0 - x);
    painter.galley(pos2(x, cy - g.size().y / 2.0), g, t.text1);
    icons::paint(&painter, chevron, Icon::ChevDown, t.text3);
    egui::Popup::menu(&response)
        .style(menu_style(touch(&response)))
        .width(width - 12.0)
        .show(add);
    response.on_hover_cursor(CursorIcon::Default)
}

/// Multi-line sunken text area.
#[allow(clippy::too_many_arguments)]
pub fn text_area(
    ui: &mut Ui,
    t: &Theme,
    rect: Rect,
    id: Id,
    text: &mut dyn egui::TextBuffer,
    hint: &str,
    enabled: bool,
    font: FontId,
) -> Response {
    well(ui, t, rect);
    let inner = rect.shrink2(vec2(8.0, 5.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    child
        .add_enabled_ui(enabled, |ui| {
            // ScrollArea is at least 64px tall by default; keep it inside the field.
            egui::ScrollArea::vertical()
                .id_salt(id.with("scroll"))
                .auto_shrink([false, false])
                .min_scrolled_height(0.0)
                .max_height(inner.height())
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(text)
                            .id(id)
                            .frame(egui::Frame::NONE)
                            .font(font.clone())
                            .text_color(t.text1)
                            .margin(egui::Margin::ZERO)
                            .hint_text(egui::RichText::new(hint).font(font).color(t.text3))
                            .desired_width(inner.width())
                            .desired_rows(3),
                    )
                })
                .inner
        })
        .inner
}

/// Segmented control; returns the newly chosen index when it changes.
pub fn segmented(ui: &mut Ui, t: &Theme, id: Id, options: &[&str], selected: usize) -> Option<usize> {
    segmented_tips(ui, t, id, options, &[], selected)
}

/// [`segmented`] in the signature neumorphic look of the fetch/pull/push group: options
/// sit in a carved tray and the selected one is a raised pad. `tips[i]`, when present
/// and non-empty, is option `i`'s hover text.
pub fn segmented_tips(
    ui: &mut Ui,
    t: &Theme,
    id: Id,
    options: &[&str],
    tips: &[&str],
    selected: usize,
) -> Option<usize> {
    const PAD: f32 = 3.0;
    const GAP: f32 = 3.0;
    const H: f32 = 20.0;
    let font = theme::medium(10.5);
    let enabled = ui.is_enabled();
    let alpha = if enabled { 1.0 } else { 0.42 };
    let widths: Vec<f32> = options
        .iter()
        .map(|o| {
            ui.painter()
                .layout_no_wrap((*o).to_owned(), font.clone(), Color32::WHITE)
                .size()
                .x
                + 20.0
        })
        .collect();
    let gaps = GAP * options.len().saturating_sub(1) as f32;
    let total = widths.iter().sum::<f32>() + gaps + PAD * 2.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, H + PAD * 2.0), Sense::hover());
    let painter = ui.painter_at(rect.expand(8.0));
    t.carved(&painter, rect, WELL_RADIUS, t.carved_fill());
    let mut x = rect.left() + PAD;
    let mut chosen = None;
    for (i, (option, w)) in options.iter().zip(&widths).enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + PAD), vec2(*w, H));
        x += w + GAP;
        let mut response = ui.interact(r, id.with(i), Sense::click());
        if let Some(tip) = tips.get(i).filter(|tip| !tip.is_empty()) {
            response = response.on_hover_text(*tip);
        }
        let on = i == selected;
        if on {
            // Lifted 1px like the sync buttons: the pad's shadow eats the bottom gap.
            t.raised(&painter, r.translate(vec2(0.0, -0.5)), 6);
        }
        let color = if on || (enabled && response.hovered()) {
            t.text1
        } else {
            t.text2
        };
        painter.text(
            r.center() - vec2(0.0, if on { 0.5 } else { 0.0 }),
            Align2::CENTER_CENTER,
            *option,
            font.clone(),
            with_alpha(color, alpha),
        );
        if enabled && response.has_focus() {
            t.focus_outline(&painter, r, 6);
        }
        if enabled && response.clicked() && !on {
            chosen = Some(i);
        }
    }
    chosen
}

/// A [`segmented`] control bound to a value: one option per `(value, label)` pair.
/// Returns true when the value changed.
pub fn choice<T: PartialEq + Copy>(ui: &mut Ui, t: &Theme, id: Id, value: &mut T, options: &[(T, &str)]) -> bool {
    choice_tips(ui, t, id, value, options, &[])
}

/// [`choice`] with a hover text per option.
pub fn choice_tips<T: PartialEq + Copy>(
    ui: &mut Ui,
    t: &Theme,
    id: Id,
    value: &mut T,
    options: &[(T, &str)],
    tips: &[&str],
) -> bool {
    let labels: Vec<&str> = options.iter().map(|(_, label)| *label).collect();
    let selected = options.iter().position(|(v, _)| v == value).unwrap_or(usize::MAX);
    match segmented_tips(ui, t, id, &labels, tips, selected) {
        Some(i) => {
            *value = options[i].0;
            true
        }
        None => false,
    }
}

/// The remote a local branch also sits on at this commit: its host's logo when known,
/// otherwise a plain cloud.
#[derive(Clone, Copy)]
pub enum OnRemote {
    Host(logos::Host),
    Unknown,
}

#[derive(Clone, Copy)]
pub enum ChipKind {
    /// The checked-out branch, in its lane colour; marked when its remote copy is here too.
    Head(Color32, Option<OnRemote>),
    /// A local branch, in its lane colour; marked when its remote copy is here too.
    Lane(Color32, Option<OnRemote>),
    /// A remote-tracking branch, in its lane colour, with its host's logo when known.
    Remote(Color32, Option<logos::Host>),
    Tag,
}

/// Push a lane colour towards the text colour so chip labels stay readable at 10px.
pub(super) fn chip_text(t: &Theme, c: Color32) -> Color32 {
    let [r, g, b, _] = c.to_array();
    let [tr, tg, tb, _] = t.text1.to_array();
    let k = if t.dark { 0.6 } else { 0.4 };
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * k).round() as u8;
    Color32::from_rgb(mix(r, tr), mix(g, tg), mix(b, tb))
}

/// Paint a ref chip with its left edge at `x`; returns its width.
pub fn paint_chip(painter: &Painter, t: &Theme, x: f32, cy: f32, text: &str, kind: ChipKind) -> f32 {
    let (bg, fg, outline, font) = match kind {
        ChipKind::Head(c, _) => (c, t.ink_on(c), None, theme::semibold(10.0)),
        ChipKind::Lane(c, _) => (with_alpha(c, 0.20), chip_text(t, c), None, theme::medium(10.0)),
        ChipKind::Remote(c, _) => (
            with_alpha(c, 0.10),
            chip_text(t, c),
            Some(with_alpha(c, 0.75)),
            theme::medium(10.0),
        ),
        ChipKind::Tag => (with_alpha(t.tag, 0.20), chip_text(t, t.tag), None, theme::medium(10.0)),
    };
    let g = painter.layout_no_wrap(text.to_owned(), font, fg);
    let icon_w = if matches!(
        kind,
        ChipKind::Tag | ChipKind::Remote(_, Some(_)) | ChipKind::Head(_, Some(_)) | ChipKind::Lane(_, Some(_))
    ) {
        14.0
    } else {
        0.0
    };
    let rect = Rect::from_min_size(pos2(x, cy - 8.0), vec2(g.size().x + 12.0 + icon_w, 16.0));
    painter.rect_filled(rect, 4, bg);
    if let Some(stroke) = outline {
        painter.rect_stroke(rect, 4, Stroke::new(1.0_f32, stroke), StrokeKind::Inside);
    }
    let icon_rect = Rect::from_min_size(pos2(rect.left() + 5.0, cy - 5.0), Vec2::splat(10.0));
    match kind {
        ChipKind::Tag => icons::paint(painter, icon_rect, icons::Icon::Tag, fg),
        // The mark takes the chip's text colour so it sits inside the lane colour scheme.
        ChipKind::Remote(_, Some(host))
        | ChipKind::Head(_, Some(OnRemote::Host(host)))
        | ChipKind::Lane(_, Some(OnRemote::Host(host))) => logos::paint_host(painter, icon_rect, host, Some(fg), t),
        ChipKind::Head(_, Some(OnRemote::Unknown)) | ChipKind::Lane(_, Some(OnRemote::Unknown)) => {
            icons::paint(painter, icon_rect, icons::Icon::Cloud, fg)
        }
        _ => {}
    }
    painter.galley(pos2(rect.left() + 6.0 + icon_w, cy - g.size().y / 2.0), g, fg);
    rect.width()
}

/// A full-width list row (file, ref, nav item) with hover/selected backgrounds.
pub fn row_bg(ui: &Ui, t: &Theme, rect: Rect, response: &Response, selected: bool, selected_fill: Color32) {
    let hover = ui
        .ctx()
        .animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.12);
    let fill = if selected {
        selected_fill
    } else {
        lerp(Color32::TRANSPARENT, t.hover, hover)
    };
    if fill.a() > 0 {
        ui.painter().rect_filled(rect, 6, fill);
    }
}

/// Text clipped with an ellipsis to `max_width`.
pub fn elided(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    max_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: max_width.max(1.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    painter.layout_job(job)
}

pub fn status_color(t: &Theme, status: &str) -> Color32 {
    match status {
        "A" | "U" | "?" => t.add,
        "D" => t.del,
        "R" | "C" => t.renamed,
        "!" => t.danger,
        _ => t.modified,
    }
}

/// `dir/base` split used by file rows.
pub fn split_path(path: &str) -> (&str, &str) {
    match path.rfind('/') {
        Some(i) => (&path[..i], &path[i + 1..]),
        None => ("", path),
    }
}

pub fn spinner(painter: &Painter, center: Pos2, radius: f32, color: Color32, time: f64) {
    let start = (time * 4.0) as f32;
    let points: Vec<Pos2> = (0..=24)
        .map(|i| {
            let a = start + i as f32 / 24.0 * std::f32::consts::PI * 1.5;
            center + radius * egui::Vec2::angled(a)
        })
        .collect();
    painter.add(egui::Shape::line(points, Stroke::new(1.6_f32, color)));
}

/// Thin rail slider with a raised knob; returns true when the value changed.
pub fn slider(ui: &mut Ui, t: &Theme, id: Id, value: &mut u32, min: u32, max: u32, width: f32) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 22.0), Sense::hover());
    let response = ui.interact(rect, id, Sense::click_and_drag());
    let rail = Rect::from_center_size(rect.center(), vec2(rect.width() - 16.0, 4.0));
    let before = *value;
    if let Some(p) = response.interact_pointer_pos() {
        let f = ((p.x - rail.left()) / rail.width()).clamp(0.0, 1.0);
        *value = min + ((max - min) as f32 * f).round() as u32;
    }
    if response.hovered() || response.has_focus() {
        ui.input(|i| {
            if i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp) {
                *value = (*value + 1).min(max);
            }
            if i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown) {
                *value = value.saturating_sub(1).max(min);
            }
        });
    }
    let f = (*value - min) as f32 / (max - min).max(1) as f32;
    let x = rail.left() + rail.width() * f;
    let painter = ui.painter();
    painter.rect_filled(rail, 2, t.sunken);
    painter.rect_filled(Rect::from_min_max(rail.min, pos2(x, rail.bottom())), 2, t.accent);
    let knob = pos2(x, rail.center().y);
    let shadow = egui::Shadow {
        offset: [0, 1],
        blur: 4,
        spread: 0,
        color: with_alpha(Color32::BLACK, 0.25),
    };
    painter.add(shadow.as_shape(Rect::from_center_size(knob, Vec2::splat(14.0)), 7));
    painter.circle_filled(knob, 7.0, t.surface2);
    painter.circle_stroke(knob, 7.0, Stroke::new(1.0_f32, with_alpha(t.text1, 0.12)));
    if response.hovered() || response.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    *value != before
}

#[cfg(test)]
mod splitter_tests {
    use super::*;

    #[test]
    fn splitter_supports_drag_limits_keyboard_and_reset() {
        let ctx = egui::Context::default();
        let theme = Theme::light();
        let mut saved = None;
        let mut frame = |events| {
            let mut width = 0.0;
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let rect = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 200.0));
                let (left, _) = Splitter {
                    side: SplitSide::Left,
                    label: "Test splitter",
                    default: 150.0,
                    min: 100.0,
                    max: 200.0,
                }
                .show(ui, &theme, rect, &mut saved);
                width = left.width();
            });
            output.textures_delta.clear();
            width
        };
        let pointer_button = |x, pressed| egui::Event::PointerButton {
            pos: pos2(x, 100.0),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let key = |key| egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        };
        assert_eq!(frame(vec![]), 150.0);
        frame(vec![
            egui::Event::PointerMoved(pos2(154.0, 100.0)),
            pointer_button(154.0, true),
        ]);
        assert_eq!(frame(vec![egui::Event::PointerMoved(pos2(240.0, 100.0))]), 200.0);
        frame(vec![pointer_button(240.0, false)]);
        assert_eq!(frame(vec![key(egui::Key::ArrowLeft)]), 188.0);
        assert_eq!(frame(vec![key(egui::Key::Home)]), 150.0);

        assert_eq!(frame(vec![key(egui::Key::ArrowRight)]), 162.0);
        frame(vec![
            egui::Event::PointerMoved(pos2(166.0, 100.0)),
            pointer_button(166.0, true),
        ]);
        frame(vec![pointer_button(166.0, false)]);
        frame(vec![pointer_button(166.0, true)]);
        assert_eq!(frame(vec![pointer_button(166.0, false)]), 150.0);
        assert!(saved.is_none());
    }
}
