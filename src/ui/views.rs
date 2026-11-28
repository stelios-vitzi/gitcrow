//! Layout and views, following docs/mockups/vijigit-sleek.html: a 40px title bar with
//! repository tabs, then a gutter-separated shell of elevated panels.
use super::{
    App, DetailTab, Intent, PaneSizes, Scope, Tab, Then, View,
    diff::{self, Layout as DiffLayout},
    icons::{self, Icon},
    logos, power,
    theme::{self, Theme, with_alpha},
    time, tools,
    widgets::{self, Button, ChipKind, SplitSide, Splitter},
    workflows,
};
use crate::model::{
    BisectAction, BisectVerdict, DiscardTarget, FileChange, FlowKind, GitRef, IgnoreTarget, Integration, Preferences,
    Repository, Request, StashAction,
};
use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Id, Mesh, Pos2, Rect, ResizeDirection, Sense, Shape, Stroke, Ui,
    UiBuilder, Vec2, pos2, vec2,
};

const GAP: f32 = widgets::SPLITTER_GAP;
const INSET: f32 = 6.0;
const TITLE_H: f32 = 40.0;
const TABS_H: f32 = 30.0;
const FOOTER_H: f32 = 24.0;
pub(super) const COMPACT_BREAKPOINT: f32 = 760.0;
const FILES_BREAKPOINT: f32 = 1280.0;
const LANE: f32 = 12.0;
const LANE_PAD: f32 = 10.0;
const TERMINAL_DEFAULT: f32 = 260.0;
const TERMINAL_MIN: f32 = 140.0;

pub struct Notice {
    pub key: String,
    pub icon: Icon,
    pub text: String,
    pub action: Option<(&'static str, NoticeAction)>,
}
#[derive(Clone, Copy)]
pub enum NoticeAction {
    Trust,
    Settings,
    Terminal,
    Resolve,
    Bisect,
}

fn child(ui: &mut Ui, rect: Rect) -> Ui {
    let mut c = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::top_down(Align::Min)),
    );
    c.set_clip_rect(rect.intersect(ui.clip_rect()));
    c
}

fn compact(ui: &Ui) -> bool {
    ui.ctx().content_rect().width() <= COMPACT_BREAKPOINT
}

pub fn frame(app: &mut App, root: &mut Ui) {
    let t = app.t.clone();
    let ctx = root.ctx().clone();
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(t.canvas))
        .show(root, |ui| {
            let full = ui.max_rect();
            ambient(ui, full, &t);
            // The sidebar is always shown now; no window width hides it behind a toggle.
            let narrow = false;
            let title_h = if compact(ui) { 48.0 } else { TITLE_H };
            let title = Rect::from_min_size(full.min, vec2(full.width(), title_h));
            // Last session's tabs are reopening: lay out the repository shell from the first
            // frame so it does not jump in once they arrive.
            let pending = app.active.is_none() && app.restoring.is_some();
            let tabs_h = if app.tabs.is_empty() && !pending {
                0.0
            } else if compact(ui) {
                44.0
            } else {
                TABS_H
            };
            let tabs = Rect::from_min_size(title.left_bottom(), vec2(full.width(), tabs_h));
            // With a repository open the panels reach the window's bottom edge; the welcome
            // screen keeps a footer strip for the credit and Git version.
            let shell = Rect::from_min_max(
                pos2(full.left() + GAP, tabs.bottom()),
                pos2(
                    full.right() - GAP,
                    full.bottom() - if app.active.is_some() || pending { GAP } else { FOOTER_H },
                ),
            );
            titlebar(app, ui, title, &t, narrow);
            if pending && app.tabs.is_empty() {
                pending_tabbar(app, ui, tabs, &t);
            } else if !app.tabs.is_empty() {
                tabbar(app, ui, tabs, &t);
            }
            if app.active.is_some() {
                if compact(ui) {
                    // Sidebar pinned at the left; the stacked workspace scrolls beside it.
                    let shell = side_panel(app, ui, shell, &t);
                    let mut scroll = child(ui, shell);
                    scroll.spacing_mut().scroll.floating = false;
                    let viewport_h = shell.height();
                    let tab = &app.tabs[app.active.expect("active repository")];
                    let history = tab.view == View::History;
                    let scroll_id = ("compact-workspace", &tab.info.id, history);
                    egui::ScrollArea::vertical()
                        .id_salt(scroll_id)
                        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                        .auto_shrink([false, false])
                        .show(&mut scroll, |ui| {
                            let width = ui.available_width();
                            let tab = app.tab().expect("active repository");
                            let content_h = match tab.view {
                                View::History => {
                                    compact_history_height(viewport_h, tab.commits.len())
                                        + GAP
                                        + compact_detail_height(ui, tab)
                                }
                                View::Changes => (viewport_h * 0.75).max(320.0) + GAP + 372.0 + GAP + COMPOSER_DEFAULT,
                            };
                            let terminal_h = if app.terminal_open {
                                app.panes
                                    .terminal_height
                                    .unwrap_or(TERMINAL_DEFAULT)
                                    .clamp(TERMINAL_MIN, (viewport_h * 0.7).max(TERMINAL_MIN))
                                    + GAP * 2.0
                            } else {
                                0.0
                            };
                            let (content, _) =
                                ui.allocate_exact_size(vec2(width, content_h + terminal_h), Sense::hover());
                            workspace(app, ui, content, &t, true, viewport_h);
                        });
                } else {
                    workspace(app, ui, shell, &t, narrow, shell.height());
                }
                if narrow && app.sidebar_sheet {
                    sidebar_sheet(app, ui, shell, &t);
                }
            } else if pending {
                pending_workspace(app, ui, shell, &t);
            } else {
                welcome(app, ui, shell, &t);
            }
            footer(app, ui, full, &t);
            status_pill(app, ui, full, &t);
        });
    if !cfg!(target_os = "macos") {
        resize_edges(&ctx);
    }
}

/// The canvas' faint top light: radial-gradient(120% 70% at 50% -20%).
fn ambient(ui: &Ui, rect: Rect, t: &Theme) {
    let center = pos2(rect.center().x, rect.top() - rect.height() * 0.2);
    let (rx, ry) = (rect.width() * 1.2 * 0.7, rect.height() * 0.7 * 0.7);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, t.canvas_glow);
    let n = 48;
    for i in 0..=n {
        let a = std::f32::consts::PI * i as f32 / n as f32;
        mesh.colored_vertex(
            pos2(center.x + rx * a.cos(), center.y + ry * a.sin()),
            with_alpha(t.canvas_glow, 0.0),
        );
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    ui.painter().add(Shape::mesh(mesh));
}

fn resize_edges(ctx: &egui::Context) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if maximized {
        return;
    }
    let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
        return;
    };
    let rect = ctx.content_rect();
    let m = 5.0;
    let (l, r, t, b) = (
        pos.x - rect.left() < m,
        rect.right() - pos.x < m,
        pos.y - rect.top() < m,
        rect.bottom() - pos.y < m,
    );
    let dir = match (l, r, t, b) {
        (true, _, true, _) => Some((ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest)),
        (_, true, true, _) => Some((ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast)),
        (true, _, _, true) => Some((ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest)),
        (_, true, _, true) => Some((ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast)),
        (true, ..) => Some((ResizeDirection::West, CursorIcon::ResizeWest)),
        (_, true, ..) => Some((ResizeDirection::East, CursorIcon::ResizeEast)),
        (_, _, true, _) => Some((ResizeDirection::North, CursorIcon::ResizeNorth)),
        (.., true) => Some((ResizeDirection::South, CursorIcon::ResizeSouth)),
        _ => None,
    };
    if let Some((dir, cursor)) = dir {
        ctx.set_cursor_icon(cursor);
        if ctx.input(|i| i.pointer.primary_pressed()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
        }
    }
}

// ── Title bar ────────────────────────────────────────────────────────

fn titlebar(app: &mut App, ui: &mut Ui, rect: Rect, t: &Theme, narrow: bool) {
    // Background first so every control placed later sits above the drag region.
    let drag = ui.interact(rect, Id::unique("titlebar"), Sense::click_and_drag());
    if drag.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
    }
    if drag.double_clicked() {
        app.intents.push(Intent::Maximize);
    }
    let mac = cfg!(target_os = "macos");
    let compact = compact(ui);
    if compact && !mac {
        widgets::context_menu(&drag, |ui| {
            let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            for (label, intent) in [
                ("Minimize", Intent::Minimize),
                (if maximized { "Restore" } else { "Maximize" }, Intent::Maximize),
                ("Close window", Intent::Close),
            ] {
                if ui.button(label).clicked() {
                    app.intents.push(intent);
                    ui.close();
                }
            }
        });
    }
    let control = if compact { 36.0 } else { 28.0 };
    let mut x = rect.left()
        + if mac {
            80.0
        } else if compact {
            16.0
        } else if narrow {
            GAP + 4.0
        } else {
            GAP + 12.0
        };
    let cy = rect.center().y;
    let mut ui = child(ui, rect);
    if narrow && app.active.is_some() {
        let r = Rect::from_min_size(pos2(x, cy - control / 2.0), Vec2::splat(control));
        if Button::icon(Icon::Sidebar)
            .show_at(&mut ui, t, r, Id::unique("sidebar-toggle"))
            .on_hover_text("Show sidebar")
            .clicked()
        {
            app.intents.push(Intent::Sidebar(!app.sidebar_sheet));
        }
        x += control + 8.0;
    } else {
        app.paint_logo(
            ui.painter(),
            Rect::from_center_size(pos2(x + 10.0, cy), Vec2::splat(22.0)),
        );
        x += 34.0;
    }
    // Right cluster, laid out from the right edge.
    let mut right = rect.right();
    if !mac && !compact {
        let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
        for (icon, intent, danger) in [
            (Icon::X, 2, true),
            (if maximized { Icon::WinRestore } else { Icon::WinMax }, 1, false),
            (Icon::WinMin, 0, false),
        ] {
            right -= 42.0;
            let r = Rect::from_min_size(pos2(right, rect.top()), vec2(42.0, rect.height()));
            let response = ui.interact(r, Id::unique(("win", intent)), Sense::click());
            let (bg, fg) = if response.hovered() {
                if danger {
                    (theme::oklch(0.58, 0.2, 25.0, 1.0), Color32::WHITE)
                } else {
                    (t.hover, t.text1)
                }
            } else {
                (Color32::TRANSPARENT, t.text2)
            };
            ui.painter().rect_filled(r, 0.0, bg);
            icons::paint(
                ui.painter(),
                Rect::from_center_size(r.center(), Vec2::splat(12.0)),
                icon,
                fg,
            );
            if response.clicked() {
                app.intents.push(match intent {
                    0 => Intent::Minimize,
                    1 => Intent::Maximize,
                    _ => Intent::Close,
                });
            }
        }
        right -= GAP + 4.0;
    } else if compact && !mac {
        right -= 16.0;
    } else {
        right -= GAP + 4.0;
    }
    if let Some(label) = app.updates.attention() {
        let w = Button::new(label).small().measure(&ui).x;
        right -= w;
        let r = Rect::from_min_size(pos2(right, cy - 12.0), vec2(w, 24.0));
        if super::updates::title_button(app, &mut ui, t, r) {
            app.intents.push(Intent::Updates);
        }
        right -= 8.0;
    }
    for (icon, tip, intent) in [
        (Icon::Settings, "Preferences · Ctrl ,", Intent::Settings),
        (
            if t.dark { Icon::Sun } else { Icon::Moon },
            if t.dark {
                "Switch to light theme"
            } else {
                "Switch to dark theme"
            },
            Intent::ToggleTheme,
        ),
    ] {
        right -= control;
        let r = Rect::from_min_size(pos2(right, cy - control / 2.0), Vec2::splat(control));
        if Button::icon(icon)
            .show_at(&mut ui, t, r, Id::unique(("title", tip)))
            .on_hover_text(tip)
            .clicked()
        {
            app.intents.push(intent);
        }
        right -= 4.0;
    }
    // While last session's tabs reopen, the repository controls show disabled in place.
    let pending = app.active.is_none() && app.restoring.is_some();
    if app.active.is_some() || pending {
        right -= control;
        let r = Rect::from_min_size(pos2(right, cy - control / 2.0), Vec2::splat(control));
        if Button::icon(Icon::Terminal)
            .enabled(app.tab().is_some_and(Tab::can_write))
            .show_at(&mut ui, t, r, Id::unique("title-terminal"))
            .on_hover_text("Terminal · Ctrl `")
            .clicked()
        {
            app.intents.push(Intent::ToggleTerminal);
        }
        right -= 4.0;
    }
    // Sync actions sit at the centre of the window; the command palette field is centred in
    // the space between the logo and them.
    let mut sync = None;
    if app.active.is_some() || pending {
        let cx = rect.center().x;
        sync = Some(sync_group(
            &mut ui,
            t,
            app.active.and_then(|i| app.tabs.get(i)),
            app.busy.is_some(),
            if compact { (x, x) } else { (x, 2.0 * cx - x) },
            cy,
            compact,
            &mut app.intents,
        ));
    }
    if compact {
        let r = Rect::from_center_size(pos2(right - 20.0, cy), vec2(40.0, 36.0));
        if Button::icon(Icon::Search)
            .show_at(&mut ui, t, r, Id::unique("palette-trigger"))
            .on_hover_text("Search commits, branches, actions")
            .clicked()
        {
            app.intents.push(Intent::Palette(Scope::All));
        }
        return;
    }
    let (min_x, max_x) = match sync {
        Some(group) => (x + 16.0, group.left() - 16.0),
        None => (x + 16.0, right - 16.0),
    };
    let w = (rect.width() * 0.24).min(320.0).min(max_x - min_x);
    if w > 120.0 {
        let center = if sync.is_some() {
            (min_x + max_x) / 2.0
        } else {
            rect.center().x
        };
        let left = (center - w / 2.0).clamp(min_x, max_x - w);
        let r = Rect::from_min_size(pos2(left, cy - 14.0), vec2(w, 28.0));
        let response = ui.interact(r, Id::unique("palette-trigger"), Sense::click());
        widgets::well(&ui, t, r);
        icons::paint(
            ui.painter(),
            Rect::from_min_size(pos2(r.left() + 10.0, cy - 7.0), Vec2::splat(14.0)),
            Icon::Search,
            t.text3,
        );
        let kbd = if cfg!(target_os = "macos") { "⌘ K" } else { "Ctrl K" };
        let kw = widgets::kbd_width(&ui, kbd);
        let g = widgets::elided(
            ui.painter(),
            "Search commits, branches, actions",
            theme::sans(11.5),
            t.text3,
            r.width() - 42.0 - kw,
        );
        ui.painter()
            .galley(pos2(r.left() + 32.0, cy - g.size().y / 2.0), g, t.text3);
        widgets::paint_kbd(ui.painter(), t, pos2(r.right() - 8.0 - kw, cy), kbd, false);
        if response.clicked() {
            app.intents.push(Intent::Palette(Scope::All));
        }
    }
}

/// Fetch, pull and push for the active repository, grouped in one sunken container centred
/// between `left` and `right` (never starting left of `left`). Returns the group rect.
/// Without a tab (its repository is still opening) every button shows disabled.
#[allow(clippy::too_many_arguments)]
fn sync_group(
    ui: &mut Ui,
    t: &Theme,
    tab: Option<&Tab>,
    busy: bool,
    (left, right): (f32, f32),
    cy: f32,
    compact: bool,
    out: &mut Vec<Intent>,
) -> Rect {
    let placeholder;
    let (tab, opening) = match tab {
        Some(tab) => (tab, false),
        None => {
            placeholder = Tab::new(Repository {
                id: String::new(),
                name: String::new(),
                path: String::new(),
                trusted: false,
                bare: false,
            });
            (&placeholder, true)
        }
    };
    let outer = if compact { 38.0 } else { 30.0 };
    let pad = 4.0;
    let gap = 5.0;
    let h = outer - pad * 2.0;
    let can = tab.can_write() && !busy;
    let remote_ok = can && !tab.remotes.is_empty();
    let recovering = Integration::in_progress(tab.status.operation.as_deref()).is_some()
        || tab.status.files.iter().any(|f| f.conflict);
    let ahead = tab.status.ahead;

    let fetch = if compact {
        Button::icon(Icon::Fetch)
    } else {
        Button::new("Fetch").with_icon(Icon::Fetch)
    }
    .height(h)
    .enabled(remote_ok)
    .primary(tab.new_remote_commits);
    let fetch_tip = if tab.new_remote_commits {
        "New remote commits fetched"
    } else {
        "Fetch from remote"
    };

    let mut pull = match (recovering, compact) {
        (true, true) => Button::icon(Icon::Alert),
        (true, false) => Button::new("Review").with_icon(Icon::Alert),
        (false, true) => Button::icon(Icon::Down),
        (false, false) => Button::new("Pull").with_icon(Icon::Down),
    }
    .height(h)
    .enabled(if recovering {
        can
    } else {
        remote_ok && tab.status.upstream.is_some()
    });
    if !recovering && tab.status.behind > 0 && !compact {
        pull = pull.count(tab.status.behind);
    }
    let pull_tip = if recovering {
        "Review operation"
    } else {
        "Pull (fast-forward only)"
    };

    let mut push = if compact {
        Button::icon(Icon::Up)
    } else {
        Button::new("Push").with_icon(Icon::Up)
    }
    .height(h)
    .primary(
        remote_ok
            && (ahead > 0
                || tab.status.upstream.is_none() && !tab.status.branch.is_empty() && !tab.status.head.is_empty()),
    )
    .enabled(remote_ok && !recovering);
    if ahead > 0 && !compact {
        push = push.count(ahead);
    }
    let push_tip = if tab.status.upstream.is_none() && !opening {
        "Publish branch"
    } else {
        "Push"
    };

    let sizes = [fetch.measure(ui), pull.measure(ui), push.measure(ui)];
    let inner_w: f32 = sizes.iter().map(|s| s.x).sum::<f32>() + gap * 2.0;
    let group_w = inner_w + pad * 2.0;
    let x = (left + (right - left - group_w) / 2.0).max(left);
    let group = Rect::from_min_size(pos2(x, cy - outer / 2.0), vec2(group_w, outer));
    // Raised buttons sitting in a carved tray.
    t.carved(ui.painter(), group, 9, t.carved_fill());
    let mut bx = group.left() + pad;
    let mut place = |w: f32| {
        // Lifted 1px: the buttons' shadow falls downward and visually eats the bottom gap.
        let r = Rect::from_min_size(pos2(bx, cy - h / 2.0 - 1.0), vec2(w, h));
        bx += w + gap;
        r
    };
    let (rf, rp, ru) = (place(sizes[0].x), place(sizes[1].x), place(sizes[2].x));
    for r in [rf, rp, ru] {
        t.raised(ui.painter(), r, 6);
    }
    if fetch
        .show_at(ui, t, rf, Id::unique("title-fetch"))
        .on_hover_text(fetch_tip)
        .clicked()
    {
        out.push(Intent::Fetch);
    }
    if pull
        .show_at(ui, t, rp, Id::unique("title-pull"))
        .on_hover_text(pull_tip)
        .clicked()
    {
        out.push(if recovering { Intent::Integrate } else { Intent::Pull });
    }
    if push
        .show_at(ui, t, ru, Id::unique("title-push"))
        .on_hover_text(push_tip)
        .clicked()
    {
        out.push(Intent::Push);
    }
    group
}

// ── Repository tabs ──────────────────────────────────────────────────

/// Second row under the title bar: open repositories, then the open-repository button.
fn tabbar(app: &mut App, ui: &mut Ui, rect: Rect, t: &Theme) {
    let compact = compact(ui);
    let cy = rect.center().y;
    let mut x = rect.left() + GAP;
    let mut ui = child(ui, rect);
    let tab_h = if compact { 36.0 } else { 22.0 };
    let plus = if compact { 36.0 } else { 24.0 };
    let name_width = |available: f32| (available - 36.0).clamp(1.0, 160.0);
    // Tabs with uncommitted changes carry a dot before the name.
    const DOT: f32 = 12.0;
    let dot = |tab: &super::Tab| if tab.dirty { DOT } else { 0.0 };
    let open_width = plus + 4.0;
    // Which tabs fit before `limit`: (index, width, label cap) for each visible tab, plus the hidden ones.
    let layout = |limit: f32| {
        let mut x = x;
        let active_width = app.tab().map_or(0.0, |tab| {
            widgets::elided(
                ui.painter(),
                &tab.info.name,
                theme::medium(10.5),
                t.text1,
                name_width(limit - x - open_width),
            )
            .size()
            .x + 40.0
                + dot(tab)
        });
        let (mut shown, mut hidden) = (Vec::new(), Vec::new());
        for (i, tab) in app.tabs.iter().enumerate() {
            let active = app.active == Some(i);
            let reserve = if !active && app.active.is_some_and(|active| active > i) {
                active_width
            } else {
                0.0
            };
            let available = limit - x - open_width - reserve;
            let max_label = if active { name_width(available) } else { 160.0 };
            let g = widgets::elided(ui.painter(), &tab.info.name, theme::medium(10.5), t.text1, max_label);
            let w = g.size().x + 10.0 + 6.0 + 20.0 + dot(tab);
            if w + 4.0 > available && !active {
                hidden.push(i);
                continue;
            }
            shown.push((i, w, max_label));
            x += w + 4.0;
        }
        (shown, hidden)
    };
    let full_limit = rect.right() - GAP;
    let (mut shown, mut hidden) = layout(full_limit);
    if !hidden.is_empty() {
        // Make room for the overflow arrow at the right edge.
        (shown, hidden) = layout(full_limit - plus - 8.0);
    }
    if !hidden.is_empty() {
        let r = Rect::from_min_size(pos2(full_limit - plus, cy - plus / 2.0), Vec2::splat(plus));
        let response = Button::icon(Icon::ChevDown)
            .show_at(&mut ui, t, r, Id::unique("tab-overflow"))
            .on_hover_text(format!("{} more repositories", hidden.len()));
        widgets::popup_menu(&response, |ui| {
            for &i in &hidden {
                let tab = &app.tabs[i];
                let label = if tab.dirty {
                    format!("● {}", tab.info.name)
                } else {
                    tab.info.name.clone()
                };
                if ui.button(label).on_hover_text(&tab.info.path).clicked() {
                    app.intents.push(Intent::Activate(i));
                }
            }
        });
    }
    let mut close = None;
    for (i, w, max_label) in shown {
        let tab = &app.tabs[i];
        let active = app.active == Some(i);
        let label = &tab.info.name;
        let r = Rect::from_min_size(pos2(x, cy - tab_h / 2.0), vec2(w, tab_h));
        let response = ui
            .interact(r, Id::unique(("tab", &tab.info.id)), Sense::click())
            .on_hover_text(if tab.dirty {
                format!("{}\nUncommitted changes", tab.info.path)
            } else {
                tab.info.path.clone()
            });
        if active {
            t.surface(ui.painter(), r, 6, 1, t.surface1);
        } else if response.hovered() {
            ui.painter().rect_filled(r, 6, t.hover);
        }
        if response.has_focus() {
            t.focus_outline(ui.painter(), r, 6);
        }
        let color = if active {
            t.accent_text
        } else if response.hovered() {
            t.text1
        } else {
            t.text2
        };
        let mut name_x = r.left() + 10.0;
        if tab.dirty {
            ui.painter().circle_filled(pos2(name_x + 3.0, cy), 3.0, t.modified);
            name_x += DOT;
        }
        let g = widgets::elided(ui.painter(), label, theme::medium(10.5), color, max_label);
        ui.painter().galley(pos2(name_x, cy - g.size().y / 2.0), g, color);
        let cr = Rect::from_center_size(pos2(r.right() - 6.0 - 8.0, cy), Vec2::splat(16.0));
        let close_response = ui.interact(cr, Id::unique(("tab-close", &tab.info.id)), Sense::click());
        if active || response.hovered() || close_response.hovered() || close_response.has_focus() {
            if close_response.hovered() {
                ui.painter().rect_filled(cr, 6, t.press);
            }
            if close_response.has_focus() {
                t.focus_outline(ui.painter(), cr, 6);
            }
            icons::paint(
                ui.painter(),
                Rect::from_center_size(cr.center(), Vec2::splat(10.0)),
                Icon::X,
                if close_response.hovered() { t.text1 } else { t.text3 },
            );
        }
        if close_response.clicked() || response.middle_clicked() {
            close = Some(i);
        } else if response.clicked() && !active {
            app.intents.push(Intent::Activate(i));
        }
        x += w + 4.0;
    }
    if let Some(i) = close {
        app.intents.push(Intent::CloseTab(i));
    }
    let r = Rect::from_center_size(pos2(x + plus / 2.0, cy), Vec2::splat(plus));
    if Button::icon(Icon::Plus)
        .show_at(&mut ui, t, r, Id::unique("open-repo"))
        .on_hover_text("Add repository")
        .clicked()
    {
        app.intents.push(Intent::AddRepository);
    }
}

/// The tab row while last session's repositories reopen: their names, inert, with the one
/// that was active raised, then the working open-repository button.
fn pending_tabbar(app: &mut App, ui: &mut Ui, rect: Rect, t: &Theme) {
    let Some((names, active)) = &app.restoring else {
        return;
    };
    let compact = compact(ui);
    let cy = rect.center().y;
    let mut x = rect.left() + GAP;
    let mut ui = child(ui, rect);
    let tab_h = if compact { 36.0 } else { 22.0 };
    let plus = if compact { 36.0 } else { 24.0 };
    let limit = rect.right() - GAP - plus - 4.0;
    for (i, name) in names.iter().enumerate() {
        let current = *active == Some(i) || (active.is_none() && i == 0);
        let g = widgets::elided(ui.painter(), name, theme::medium(10.5), t.text2, 160.0);
        let w = g.size().x + 10.0 + 6.0 + 20.0;
        if x + w > limit {
            break;
        }
        let r = Rect::from_min_size(pos2(x, cy - tab_h / 2.0), vec2(w, tab_h));
        let color = if current {
            t.surface(ui.painter(), r, 6, 1, t.surface1);
            t.accent_text
        } else {
            t.text3
        };
        ui.painter()
            .galley(pos2(r.left() + 10.0, cy - g.size().y / 2.0), g, color);
        x += w + 4.0;
    }
    let r = Rect::from_center_size(pos2(x + plus / 2.0, cy), Vec2::splat(plus));
    if Button::icon(Icon::Plus)
        .show_at(&mut ui, t, r, Id::unique("open-repo"))
        .on_hover_text("Add repository")
        .clicked()
    {
        app.intents.push(Intent::AddRepository);
    }
}

/// The repository shell, empty, while last session's tabs reopen: the sidebar at its saved
/// width and the main panel with a quiet progress line.
fn pending_workspace(app: &mut App, ui: &mut Ui, shell: Rect, t: &Theme) {
    let (side, main) = Splitter {
        side: SplitSide::Left,
        label: "Repository sidebar",
        default: 216.0,
        min: 180.0_f32.min(shell.width() * 0.35),
        max: 360.0_f32.min(shell.width() * 0.45),
    }
    .show(ui, t, shell, &mut app.panes.sidebar_width);
    t.surface(ui.painter(), side, 12, 1, t.surface1);
    let foot_h = 36.0;
    let body_bottom = side.bottom() - foot_h;
    ui.painter().hline(
        (side.left() + 10.0)..=(side.right() - 10.0),
        body_bottom,
        egui::Stroke::new(1.0, t.hairline),
    );
    let mut fc = child(ui, side);
    let cy = body_bottom + foot_h / 2.0;
    credit(app, &mut fc, side.left() + 12.0, cy, t);
    fc.painter().text(
        pos2(side.right() - 12.0, cy),
        Align2::RIGHT_CENTER,
        concat!("v", env!("CARGO_PKG_VERSION")),
        theme::sans(11.0),
        t.text3,
    );
    t.surface(ui.painter(), main, 12, 1, t.surface1);
    let g = ui
        .painter()
        .layout_no_wrap("Opening repositories…".into(), theme::sans(11.5), t.text3);
    let w = 11.0 + 10.0 + g.size().x;
    let left = main.center().x - w / 2.0;
    let time = ui.input(|i| i.time);
    widgets::spinner(ui.painter(), pos2(left + 5.5, main.center().y), 5.5, t.text3, time);
    ui.painter()
        .galley(pos2(left + 21.0, main.center().y - g.size().y / 2.0), g, t.text3);
    ui.ctx().request_repaint();
}

// ── Workspace shell ──────────────────────────────────────────────────

fn notices(app: &App, tab: &Tab) -> Vec<Notice> {
    let mut list = Vec::new();
    if let Some(warning) = &app.git_warning {
        list.push(Notice {
            key: "git-version".into(),
            icon: Icon::Alert,
            text: warning.clone(),
            action: Some(("Preferences", NoticeAction::Settings)),
        });
    }
    if !tab.info.trusted {
        list.push(Notice {
            key: "inspection-mode".into(),
            icon: Icon::Shield,
            text: "Inspection mode. Trust this repository to enable Git operations, hooks and terminals.".into(),
            action: Some(("Trust", NoticeAction::Trust)),
        });
    }
    let operation = tab.status.operation.as_deref();
    let conflicts = tab.status.files.iter().any(|file| file.conflict);
    if let Some(progress) = &tab.flow.pending
        && operation.is_none()
        && !conflicts
    {
        list.push(Notice {
            key: format!("flow:{}", progress.branch),
            icon: Icon::Alert,
            text: format!("Git Flow finish of {} is paused", progress.branch),
            action: tab.can_write().then_some(("Review", NoticeAction::Resolve)),
        });
    }
    if let Some(op) = operation.or(conflicts.then_some("Unresolved conflicts")) {
        let resolve = conflicts || Integration::in_progress(operation).is_some();
        let bisect = !conflicts && op == "Bisect in progress";
        list.push(Notice {
            key: format!("operation:{op}"),
            icon: Icon::Alert,
            text: op.into(),
            action: tab.can_write().then_some(if bisect {
                ("Continue bisect", NoticeAction::Bisect)
            } else if resolve {
                ("Review operation", NoticeAction::Resolve)
            } else {
                ("Terminal", NoticeAction::Terminal)
            }),
        });
    }
    list.retain(|n| !app.prefs.hidden_warnings.contains(&n.key));
    list
}

/// The repository sidebar at the left of `shell`; returns the space to its right.
/// It stays at every window width, giving up width (down to ~35% of the shell) before hiding.
fn side_panel(app: &mut App, ui: &mut Ui, shell: Rect, t: &Theme) -> Rect {
    let Some(index) = app.active else {
        return shell;
    };
    let notices = notices(app, &app.tabs[index]);
    let (side, rest) = Splitter {
        side: SplitSide::Left,
        label: "Repository sidebar",
        default: 216.0,
        min: 180.0_f32.min(shell.width() * 0.35),
        max: 360.0_f32.min(shell.width() * 0.45),
    }
    .show(ui, t, shell, &mut app.panes.sidebar_width);
    t.surface(ui.painter(), side, 12, 1, t.surface1);
    // Credit at the foot of the sidebar, under a hairline.
    let foot_h = 36.0;
    let body = Rect::from_min_max(side.min, pos2(side.right(), side.bottom() - foot_h));
    let mut c = child(ui, body);
    sidebar(&mut c, body, t, &mut app.tabs[index], &notices, &mut app.intents);
    ui.painter().hline(
        (side.left() + 10.0)..=(side.right() - 10.0),
        body.bottom(),
        egui::Stroke::new(1.0, t.hairline),
    );
    let mut fc = child(ui, side);
    let cy = body.bottom() + foot_h / 2.0;
    credit(app, &mut fc, side.left() + 12.0, cy, t);
    fc.painter().text(
        pos2(side.right() - 12.0, cy),
        Align2::RIGHT_CENTER,
        concat!("v", env!("CARGO_PKG_VERSION")),
        theme::sans(11.0),
        t.text3,
    );
    rest
}

/// `narrow`: the sidebar is drawn by the caller, so the workspace takes all of `shell`.
fn workspace(app: &mut App, ui: &mut Ui, shell: Rect, t: &Theme, narrow: bool, viewport_h: f32) {
    let Some(index) = app.active else {
        return;
    };
    let busy = app.busy.is_some();
    let can_commit = app.can_commit();
    let prefs = app.prefs.clone();
    let main = if narrow { shell } else { side_panel(app, ui, shell, t) };
    let (content, bottom) = if app.terminal_open {
        let max_h = if compact(ui) {
            viewport_h * 0.7
        } else {
            (viewport_h * 0.7).min(viewport_h - 230.0)
        }
        .max(TERMINAL_MIN);
        let mut splitter = Splitter {
            side: SplitSide::Bottom,
            label: "Terminal height",
            default: TERMINAL_DEFAULT,
            min: TERMINAL_MIN,
            max: max_h,
        };
        let (content, bottom) = if compact(ui) {
            let h = app
                .panes
                .terminal_height
                .unwrap_or(TERMINAL_DEFAULT)
                .clamp(TERMINAL_MIN, max_h);
            let content = Rect::from_min_max(main.min, pos2(main.right(), main.bottom() - h - GAP * 2.0));
            let terminal_top = content.bottom() + GAP;
            let terminal_area = Rect::from_min_max(
                pos2(main.left(), terminal_top),
                pos2(main.right(), terminal_top + max_h + GAP),
            );
            splitter.side = SplitSide::Top;
            let (bottom, _) = splitter.show(ui, t, terminal_area, &mut app.panes.terminal_height);
            (content, bottom)
        } else {
            splitter.show(ui, t, main, &mut app.panes.terminal_height)
        };
        (content, Some(bottom))
    } else {
        (main, None)
    };
    let tab = &mut app.tabs[index];
    match tab.view {
        View::History => {
            let available = content.height() - GAP;
            let (default, min, detail_height) = if compact(ui) {
                (
                    available - compact_history_height(viewport_h, tab.commits.len()),
                    compact_detail_height(ui, tab) - 180.0,
                    &mut app.panes.compact_detail_height,
                )
            } else {
                (
                    available - (available / 2.1).max(140.0),
                    140.0,
                    &mut app.panes.detail_height,
                )
            };
            let (top, bottom) = Splitter {
                side: SplitSide::Bottom,
                label: "Commit details height",
                default,
                min,
                max: available - 140.0,
            }
            .show(ui, t, content, detail_height);
            history_view(ui, top, bottom, t, tab, &prefs, &mut app.panes, busy, &mut app.intents);
        }
        View::Changes => changes_view(
            ui,
            content,
            t,
            tab,
            &prefs,
            &mut app.panes,
            busy,
            can_commit,
            narrow,
            &mut app.intents,
        ),
    }
    if let Some(bottom) = bottom {
        t.surface(ui.painter(), bottom, 12, 1, t.surface1);
        let mut c = child(ui, bottom);
        bottom_pane(
            &mut c,
            bottom,
            t,
            &mut app.tabs[index],
            &app.log,
            &mut app.bottom_log,
            &mut app.intents,
            &mut app.error,
        );
    }
}

fn sidebar_sheet(app: &mut App, ui: &mut Ui, shell: Rect, t: &Theme) {
    let Some(index) = app.active else {
        return;
    };
    let notices = notices(app, &app.tabs[index]);
    let side = Rect::from_min_size(shell.min, vec2(248.0, shell.height()));
    let outside = Rect::from_min_max(pos2(side.right(), shell.top()), shell.max);
    egui::Area::new(Id::unique("sidebar-sheet"))
        .order(egui::Order::Foreground)
        .fade_in(false)
        .fixed_pos(side.min)
        .show(ui.ctx(), |ui| {
            ui.allocate_rect(shell, Sense::hover());
            if ui
                .interact(outside, Id::unique("sheet-dismiss"), Sense::click())
                .clicked()
            {
                app.intents.push(Intent::Sidebar(false));
            }
            t.surface(ui.painter(), side, 12, 3, t.surface2);
            let mut c = child(ui, side);
            sidebar(&mut c, side, t, &mut app.tabs[index], &notices, &mut app.intents);
        });
}

// ── Sidebar ──────────────────────────────────────────────────────────

fn sidebar(ui: &mut Ui, rect: Rect, t: &Theme, tab: &mut Tab, notices: &[Notice], out: &mut Vec<Intent>) {
    let inner = rect.shrink(INSET);
    let notice_h: f32 = notices.iter().map(|n| notice_height(ui, n, inner.width()) + 6.0).sum();
    let list = Rect::from_min_max(
        pos2(inner.left(), inner.top() + INSET),
        pos2(inner.right(), inner.bottom() - notice_h),
    );
    let mut c = child(ui, list);
    egui::ScrollArea::vertical()
        .id_salt(("sidebar", &tab.info.id))
        .auto_shrink([false, false])
        .show(&mut c, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let width = list.width();
            let changes = tab.status.files.len();
            for (view, icon, label, count) in [
                (
                    View::Changes,
                    Icon::Changes,
                    "Local changes",
                    (changes > 0).then_some(changes),
                ),
                (View::History, Icon::History, "History", None),
            ] {
                if view == View::Changes && tab.info.bare {
                    continue;
                }
                let (r, response) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click());
                let current = tab.view == view;
                widgets::row_bg(ui, t, r, &response, current, t.accent_tint);
                let fg = if current {
                    t.accent_text
                } else if response.hovered() {
                    t.text1
                } else {
                    t.text2
                };
                icons::paint(
                    ui.painter(),
                    Rect::from_min_size(pos2(r.left() + 10.0, r.center().y - 7.0), Vec2::splat(14.0)),
                    icon,
                    if current { t.accent } else { fg },
                );
                ui.painter().text(
                    pos2(r.left() + 34.0, r.center().y),
                    Align2::LEFT_CENTER,
                    label,
                    theme::medium(11.5),
                    fg,
                );
                if let Some(count) = count {
                    // Pending changes are worth a touch of colour: a soft accent pill.
                    let g = ui
                        .painter()
                        .layout_no_wrap(count.to_string(), theme::medium(10.0), t.accent_text);
                    let pill = Rect::from_min_size(
                        pos2(r.right() - 6.0 - g.size().x - 12.0, r.center().y - 8.0),
                        vec2(g.size().x + 12.0, 16.0),
                    );
                    ui.painter().rect_filled(pill, 8, t.accent_tint);
                    ui.painter().galley(pill.center() - g.size() / 2.0, g, t.accent_text);
                }
                if response.clicked() {
                    out.push(Intent::SetView(view));
                }
            }
            ui.add_space(14.0);
            // Branches
            let header = group_header(ui, t, "Branches", width, tab.can_write());
            if header {
                out.push(Intent::BranchDialog("create", String::new(), String::new()));
            }
            let can_write = tab.can_write();
            let locals: Vec<_> = tab.refs.iter().filter(|r| r.kind == "local").cloned().collect();
            if locals.is_empty() {
                empty_row(ui, t, "No branches yet", width);
            }
            // With Git Flow set up, feature/, release/… branches collapse into groups.
            let flow = tab.flow.config.clone();
            let classify = |r: &GitRef| flow.as_ref().and_then(|f| f.classify(&r.name)).map(|(k, _)| k);
            for r in locals.iter().filter(|r| classify(r).is_none()) {
                local_branch(ui, t, tab, r, &r.name, 0.0, width, out);
            }
            for kind in FlowKind::ALL {
                let members: Vec<_> = locals.iter().filter(|r| classify(r) == Some(kind)).collect();
                if members.is_empty() {
                    continue;
                }
                let key = format!("flow:{}", kind.name());
                let open = tab.open_groups.contains(&key) || members.iter().any(|r| r.current);
                let title = format!("{}s", kind.title());
                let response = ref_row(
                    ui,
                    t,
                    &title,
                    &members.len().to_string(),
                    width,
                    false,
                    0.0,
                    Some(open),
                    None,
                );
                if response.clicked() {
                    toggle(&mut tab.open_groups, key);
                }
                widgets::context_menu(&response, |ui| {
                    if ui
                        .add_enabled(can_write, egui::Button::new(format!("Start {}…", kind.name())))
                        .clicked()
                    {
                        out.push(super::flow::Dialog::start(kind).intent());
                        ui.close();
                    }
                });
                if open {
                    let prefix = flow.as_ref().map_or("", |f| f.prefix(kind));
                    for r in members {
                        let short = r.name.strip_prefix(prefix).unwrap_or(&r.name);
                        local_branch(ui, t, tab, r, short, 18.0, width, out);
                    }
                }
            }
            ui.add_space(14.0);
            // Remotes, grouped and collapsible.
            group_header(ui, t, "Remotes", width, false);
            if tab.remotes.is_empty() {
                empty_row(ui, t, "No remotes", width);
            }
            let remotes = tab.remotes.clone();
            for remote in &remotes {
                let key = format!("remote:{remote}");
                let open = tab.open_groups.contains(&key);
                let logo = tab.remote_logo(remote);
                let response = ref_row(ui, t, remote, "", width, false, 0.0, Some(open), logo);
                if response.clicked() {
                    toggle(&mut tab.open_groups, key);
                }
                if open {
                    let branches: Vec<_> = tab
                        .refs
                        .iter()
                        .filter_map(|r| {
                            let (owner, local) = tab.remote_branch(r)?;
                            (owner == remote).then_some((r, local))
                        })
                        .collect();
                    for (r, short) in branches.iter().take(400).copied() {
                        let response = ref_row(ui, t, short, "", width, false, 18.0, None, logo);
                        if response.double_clicked() {
                            if can_write {
                                out.push(tab.tracking_checkout(r, short));
                            }
                        } else if response.clicked() {
                            select_tip(tab, &r.oid, out);
                        }
                        widgets::context_menu(&response, |ui| {
                            comparison_menu(ui, tab, &r.oid, out);
                            remote_branch_actions(ui, tab, r, short, out);
                        });
                    }
                    if branches.len() > 400 {
                        empty_row(ui, t, &format!("{} more…", branches.len() - 400), width);
                    }
                }
            }
            ui.add_space(14.0);
            // Tags
            let tag_target = tab
                .selected_commit()
                .map(|commit| &commit.oid)
                .unwrap_or(&tab.status.head);
            if group_header(ui, t, "Tags", width, can_write && !tag_target.is_empty()) {
                out.push(Intent::CreateTag(tag_target.clone()));
            }
            let tags: Vec<_> = tab.refs.iter().filter(|r| r.kind == "tag").cloned().collect();
            if tags.is_empty() {
                empty_row(ui, t, "No tags", width);
            } else {
                let open = tab.open_groups.contains("tags");
                let response = ref_row(
                    ui,
                    t,
                    "All tags",
                    &tags.len().to_string(),
                    width,
                    false,
                    0.0,
                    Some(open),
                    None,
                );
                if response.clicked() {
                    toggle(&mut tab.open_groups, "tags".into());
                }
                if open {
                    for r in tags.iter().rev().take(400) {
                        let target = if r.peeled_oid.is_empty() { &r.oid } else { &r.peeled_oid };
                        let response = ref_row(ui, t, &r.name, "", width, false, 18.0, None, None);
                        if response.clicked()
                            && let Some(i) = tab.commits.iter().position(|c| c.oid == *target)
                        {
                            out.push(Intent::Select(i));
                        }
                        widgets::context_menu(&response, |ui| tag_actions(ui, tab, r, out));
                    }
                    if tags.len() > 400 {
                        empty_row(ui, t, &format!("{} more…", tags.len() - 400), width);
                    }
                }
            }
            if !tab.info.bare {
                ui.add_space(14.0);
                stashes(ui, t, tab, width, out);
            }
            ui.add_space(8.0);
        });
    // Notices pinned to the bottom of the sidebar.
    let mut y = list.bottom();
    for notice in notices {
        let h = notice_height(ui, notice, inner.width());
        let r = Rect::from_min_size(pos2(inner.left(), y + 6.0), vec2(inner.width(), h));
        paint_notice(ui, t, r, notice, out);
        y += h + 6.0;
    }
}

fn toggle(set: &mut std::collections::HashSet<String>, key: String) {
    if !set.remove(&key) {
        set.insert(key);
    }
}

fn notice_height(ui: &Ui, notice: &Notice, width: f32) -> f32 {
    let g = ui.painter().layout(
        notice.text.clone(),
        theme::sans(10.5),
        Color32::WHITE,
        width - 20.0 - 20.0,
    );
    g.size().y + 20.0 + if notice.action.is_some() { 28.0 } else { 0.0 }
}

fn paint_notice(ui: &mut Ui, t: &Theme, r: Rect, notice: &Notice, out: &mut Vec<Intent>) {
    ui.painter().rect_filled(r, 8, t.sunken);
    icons::paint(
        ui.painter(),
        Rect::from_min_size(pos2(r.left() + 10.0, r.top() + 10.0), Vec2::splat(14.0)),
        notice.icon,
        t.accent_text,
    );
    let g = ui
        .painter()
        .layout(notice.text.clone(), theme::sans(10.5), t.text2, r.width() - 40.0);
    let text_h = g.size().y;
    ui.painter().galley(pos2(r.left() + 30.0, r.top() + 10.0), g, t.text2);
    let close = Rect::from_min_size(pos2(r.right() - 22.0, r.top() + 6.0), Vec2::splat(16.0));
    let close_r = ui.interact(close, Id::unique(("notice-x", &notice.key)), Sense::click());
    if close_r.hovered() {
        icons::paint(ui.painter(), close.shrink(3.0), Icon::X, t.text1);
    }
    if close_r.on_hover_text("Don't show again").clicked() {
        out.push(Intent::HideWarning(notice.key.clone()));
    }
    if let Some((label, action)) = notice.action {
        let btn = Button::new(label).small();
        let size = btn.measure(ui);
        let br = Rect::from_min_size(pos2(r.left() + 24.0, r.top() + 14.0 + text_h), size);
        if btn.show_at(ui, t, br, Id::unique(("notice", &notice.key))).clicked() {
            out.push(match action {
                NoticeAction::Trust => Intent::Trust(true),
                NoticeAction::Settings => Intent::Settings,
                NoticeAction::Terminal => Intent::ToggleTerminal,
                NoticeAction::Resolve => Intent::Integrate,
                NoticeAction::Bisect => tools::Load::Bisect(None).intent(),
            });
        }
    }
}

fn sync_label(ahead: u32, behind: u32) -> String {
    let mut s = String::new();
    if ahead > 0 {
        s.push_str(&format!("↑{ahead}"));
    }
    if behind > 0 {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(&format!("↓{behind}"));
    }
    s
}

/// Group title (10.5px, tertiary) with an optional hover-revealed + button.
/// One local branch row with its context menu; `label` may drop a Git Flow prefix.
#[allow(clippy::too_many_arguments)]
fn local_branch(
    ui: &mut Ui,
    t: &Theme,
    tab: &Tab,
    r: &GitRef,
    label: &str,
    indent: f32,
    width: f32,
    out: &mut Vec<Intent>,
) {
    let can_write = tab.can_write();
    let sync = if r.current {
        sync_label(tab.status.ahead, tab.status.behind)
    } else {
        sync_label(r.ahead, r.behind)
    };
    let response = ref_row(ui, t, label, &sync, width, r.current, indent, None, None);
    if response.double_clicked() {
        if !r.current && can_write {
            out.push(Intent::Switch(r.name.clone()));
        }
    } else if response.clicked() {
        select_tip(tab, &r.oid, out);
    }
    let response = if label == r.name {
        response
    } else {
        response.on_hover_text(&r.name)
    };
    widgets::context_menu(&response, |ui| {
        comparison_menu(ui, tab, &r.oid, out);
        local_branch_actions(ui, tab, r, out);
    });
}

/// Actions on one local branch: shared by its sidebar row and the history row's
/// per-branch submenu.
fn local_branch_actions(ui: &mut Ui, tab: &Tab, r: &GitRef, out: &mut Vec<Intent>) {
    let can_write = tab.can_write();
    if ui
        .add_enabled(can_write && !r.current, egui::Button::new("Switch to branch"))
        .clicked()
    {
        out.push(Intent::Switch(r.name.clone()));
        ui.close();
    }
    if r.current && !tab.remotes.is_empty() {
        if ui.add_enabled(can_write, egui::Button::new("Pull")).clicked() {
            out.push(Intent::Pull);
            ui.close();
        }
        if ui.add_enabled(can_write, egui::Button::new("Push…")).clicked() {
            out.push(Intent::Push);
            ui.close();
        }
    }
    merge_item(ui, tab, r, out);
    if let Some((kind, name)) = tab.flow.config.as_ref().and_then(|f| f.classify(&r.name))
        && kind.finishes()
    {
        let enabled = can_write && r.current && tab.flow.pending.is_none();
        let button = ui
            .add_enabled(enabled, egui::Button::new(format!("Finish {}…", kind.name())))
            .on_disabled_hover_text("Switch to the branch to finish it");
        if button.clicked() {
            out.push(super::flow::Dialog::finish(tab, kind, name).intent());
            ui.close();
        }
    }
    if ui
        .add_enabled(can_write, egui::Button::new("Create branch from here…"))
        .clicked()
    {
        out.push(Intent::BranchDialog("create", String::new(), r.oid.clone()));
        ui.close();
    }
    if ui.add_enabled(can_write, egui::Button::new("Rename…")).clicked() {
        out.push(Intent::BranchDialog("rename", r.name.clone(), r.name.clone()));
        ui.close();
    }
    if ui
        .add_enabled(can_write && !r.current, egui::Button::new("Delete…"))
        .clicked()
    {
        out.push(Intent::BranchDialog("delete", r.name.clone(), String::new()));
        ui.close();
    }
    ui.separator();
    if ui.button("Copy name").clicked() {
        out.push(Intent::Copy(r.name.clone(), format!("Copied {}", r.name)));
        ui.close();
    }
}

/// Actions on one remote-tracking branch (`short` is its name without the remote).
fn remote_branch_actions(ui: &mut Ui, tab: &Tab, r: &GitRef, short: &str, out: &mut Vec<Intent>) {
    let can_write = tab.can_write();
    if ui
        .add_enabled(can_write, egui::Button::new("Check out with tracking"))
        .clicked()
    {
        out.push(tab.tracking_checkout(r, short));
        ui.close();
    }
    if ui
        .add_enabled(can_write, egui::Button::new("Check out under another name…"))
        .clicked()
    {
        out.push(Intent::BranchDialog("track", r.full_name.clone(), short.to_owned()));
        ui.close();
    }
    merge_item(ui, tab, r, out);
    if ui.button("Copy name").clicked() {
        out.push(Intent::Copy(r.name.clone(), format!("Copied {}", r.name)));
        ui.close();
    }
}

/// Actions on one tag.
fn tag_actions(ui: &mut Ui, tab: &Tab, r: &GitRef, out: &mut Vec<Intent>) {
    let can_write = tab.can_write();
    let target = if r.peeled_oid.is_empty() { &r.oid } else { &r.peeled_oid };
    if ui.add_enabled(can_write, egui::Button::new("Check out tag")).clicked() {
        out.push(Intent::Checkout(target.clone()));
        ui.close();
    }
    if ui
        .add_enabled(can_write && !tab.remotes.is_empty(), egui::Button::new("Push tag…"))
        .clicked()
    {
        out.push(Intent::PushTag(r.clone()));
        ui.close();
    }
    if ui
        .add_enabled(can_write, egui::Button::new("Delete local tag…"))
        .clicked()
    {
        out.push(Intent::DeleteTag(r.clone()));
        ui.close();
    }
    if ui.button("Copy name").clicked() {
        out.push(Intent::Copy(r.name.clone(), format!("Copied {}", r.name)));
        ui.close();
    }
}

/// Selects the commit a branch points at, when it is loaded in the history.
fn select_tip(tab: &Tab, oid: &str, out: &mut Vec<Intent>) {
    if let Some(i) = tab.commits.iter().position(|c| c.oid == oid) {
        out.push(Intent::Select(i));
    }
}

/// "Merge <branch> into <current>", shown whenever another branch could be merged
/// into the checked-out one. With local changes it opens the integration dialog so
/// they can be stashed first.
fn merge_item(ui: &mut Ui, tab: &Tab, r: &GitRef, out: &mut Vec<Intent>) {
    let status = &tab.status;
    let on_branch = !status.branch.is_empty() && status.branch != "(detached)";
    let has_head = crate::git::validate_oid(&status.head).is_ok();
    if r.current || !on_branch || !has_head || !tab.can_write() || r.oid == status.head {
        return;
    }
    let enabled = status.operation.is_none() && tab.flow.pending.is_none() && !status.files.iter().any(|f| f.conflict);
    let button = ui
        .add_enabled(
            enabled,
            egui::Button::new(format!("Merge {} into {}", r.name, status.branch)),
        )
        .on_disabled_hover_text("Finish the operation in progress first");
    if button.clicked() {
        out.push(if tab.has_tracked_changes() {
            Intent::Workflow(Box::new(workflows::Workflow::Integrate(r.full_name.clone(), false)))
        } else {
            Intent::Mutate(
                "Merge",
                Request::Integrate {
                    repo: tab.info.id.clone(),
                    kind: Integration::Merge,
                    target: r.full_name.clone(),
                    head: status.head.clone(),
                    autostash: false,
                },
                Then::Integration,
            )
        });
        ui.close();
    }
}

/// The Stashes group: each entry opens its contents; the menu applies, pops,
/// branches or drops it.
fn stashes(ui: &mut Ui, t: &Theme, tab: &Tab, width: f32, out: &mut Vec<Intent>) {
    let can_write = tab.can_write();
    if group_header(
        ui,
        t,
        "Stashes",
        width,
        can_write && tab.status.files.iter().any(|f| !f.conflict),
    ) {
        out.push(Intent::Stashes);
    }
    if tab.stashes.is_empty() {
        empty_row(ui, t, "No stashes", width);
        return;
    }
    let can_apply = can_write && tab.status.operation.is_none() && !tab.status.files.iter().any(|f| f.conflict);
    for entry in tab.stashes.iter().take(200) {
        let subject = entry
            .subject
            .strip_prefix("On ")
            .or_else(|| entry.subject.strip_prefix("WIP on "))
            .and_then(|s| s.split_once(": "))
            .map_or(entry.subject.as_str(), |(_, rest)| rest);
        let response = ref_row(ui, t, subject, "", width, false, 0.0, None, None)
            .on_hover_text(format!("{}  {}", entry.selector, entry.subject));
        if response.clicked() {
            out.push(Intent::LoadWorkflow(Box::new(workflows::Load::Stash(entry.clone()))));
        }
        widgets::context_menu(&response, |ui| {
            if ui.button("View contents…").clicked() {
                out.push(Intent::LoadWorkflow(Box::new(workflows::Load::Stash(entry.clone()))));
                ui.close();
            }
            for (title, label, action) in [
                ("Apply", "Apply stash", StashAction::Apply),
                ("Pop", "Pop stash", StashAction::Pop),
            ] {
                if ui.add_enabled(can_apply, egui::Button::new(title)).clicked() {
                    out.push(Intent::Mutate(
                        label,
                        Request::UseStash {
                            repo: tab.info.id.clone(),
                            action,
                            selector: entry.selector.clone(),
                            oid: entry.oid.clone(),
                            index: true,
                        },
                        Then::Refresh,
                    ));
                    ui.close();
                }
            }
            if ui
                .add_enabled(can_apply, egui::Button::new("Create branch from stash…"))
                .clicked()
            {
                out.push(Intent::Workflow(Box::new(workflows::Workflow::StashBranch(
                    entry.clone(),
                    String::new(),
                ))));
                ui.close();
            }
            ui.separator();
            if ui.add_enabled(can_write, egui::Button::new("Drop…")).clicked() {
                out.push(Intent::Workflow(Box::new(workflows::Workflow::DropStash(
                    entry.clone(),
                ))));
                ui.close();
            }
        });
    }
}

fn group_header(ui: &mut Ui, t: &Theme, label: &str, width: f32, add: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    ui.painter().text(
        pos2(r.left() + 10.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::medium(10.0),
        t.text3,
    );
    if !add {
        return false;
    }
    let br = Rect::from_center_size(pos2(r.right() - 12.0, r.center().y), Vec2::splat(20.0));
    let group_hovered = ui.rect_contains_pointer(Rect::from_min_size(r.min, vec2(width, 20.0 + 200.0)));
    let btn = ui.interact(br, Id::unique(("group-add", label)), Sense::click());
    if response.hovered() || group_hovered || btn.hovered() {
        if btn.hovered() {
            ui.painter().rect_filled(br, 4, t.hover);
        }
        icons::paint(ui.painter(), br.shrink(4.0), Icon::Plus, t.text2);
    }
    btn.on_hover_text(match label {
        "Tags" => "Create tag",
        "Stashes" => "Stash changes",
        _ => "Create branch",
    })
    .clicked()
}

fn empty_row(ui: &mut Ui, t: &Theme, text: &str, width: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(width, 20.0), Sense::hover());
    ui.painter().text(
        pos2(r.left() + 10.0, r.center().y),
        Align2::LEFT_CENTER,
        text,
        theme::sans(10.5),
        t.text3,
    );
}

#[allow(clippy::too_many_arguments)]
fn ref_row(
    ui: &mut Ui,
    t: &Theme,
    name: &str,
    sync: &str,
    width: f32,
    current: bool,
    indent: f32,
    expandable: Option<bool>,
    logo: Option<logos::Host>,
) -> egui::Response {
    let (r, response) = ui.allocate_exact_size(vec2(width, 21.0), Sense::click());
    widgets::row_bg(ui, t, r, &response, false, Color32::TRANSPARENT);
    let mut x = r.left() + 10.0 + indent;
    let cy = r.center().y;
    if let Some(open) = expandable {
        let angle = ui.ctx().animate_bool_with_time(response.id.with("chev"), open, 0.2);
        let icon_rect = Rect::from_center_size(pos2(x + 4.0, cy), Vec2::splat(12.0));
        // Rotate the chevron 0→90° by switching icons around the midpoint.
        icons::paint(
            ui.painter(),
            icon_rect,
            if angle > 0.5 { Icon::ChevDown } else { Icon::ChevRight },
            t.text3,
        );
        x += 16.0;
    }
    if let Some(host) = logo {
        // Branch rows are quieter: their mark follows the text, the remote row keeps its brand colour.
        let tint = expandable.is_none().then_some(t.text3);
        let lr = Rect::from_center_size(pos2(x + 6.0, cy), Vec2::splat(12.0));
        logos::paint_host(ui.painter(), lr, host, tint, t);
        x += 18.0;
    }
    let sync_w = if sync.is_empty() {
        0.0
    } else {
        let g = ui.painter().layout_no_wrap(sync.to_owned(), theme::sans(10.0), t.text3);
        let w = g.size().x;
        ui.painter()
            .galley(pos2(r.right() - 10.0 - w, cy - g.size().y / 2.0), g, t.text3);
        w + 8.0
    };
    let max = r.right() - 10.0 - sync_w - x;
    let (font, color) = if current {
        (theme::semibold(11.5), t.accent_text)
    } else {
        (theme::sans(11.5), if response.hovered() { t.text1 } else { t.text2 })
    };
    // "feature/" style prefixes are de-emphasised.
    let mut job = egui::text::LayoutJob::default();
    if let Some(slash) = name.rfind('/')
        && expandable.is_none()
    {
        job.append(&name[..=slash], 0.0, egui::TextFormat::simple(font.clone(), t.text3));
        job.append(&name[slash + 1..], 0.0, egui::TextFormat::simple(font, color));
    } else {
        job.append(name, 0.0, egui::TextFormat::simple(font, color));
    }
    job.wrap = egui::text::TextWrapping {
        max_width: max.max(10.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let g = ui.painter().layout_job(job);
    ui.painter().galley(pos2(x, cy - g.size().y / 2.0), g, color);
    response.on_hover_text(name)
}

// ── History ──────────────────────────────────────────────────────────

fn compact_history_height(viewport_h: f32, commit_count: usize) -> f32 {
    let list_h = 28.0 + commit_count.max(2) as f32 * 34.0;
    list_h.min((viewport_h + 48.0 + GAP) * 0.56) + 16.0
}

#[allow(clippy::too_many_arguments)]
fn history_view(
    ui: &mut Ui,
    top: Rect,
    bottom: Rect,
    t: &Theme,
    tab: &mut Tab,
    prefs: &Preferences,
    panes: &mut PaneSizes,
    busy: bool,
    out: &mut Vec<Intent>,
) {
    t.surface(ui.painter(), top, 12, 1, t.surface1);
    t.surface(ui.painter(), bottom, 12, 1, t.surface1);
    let mut c = child(ui, top);
    history_panel(&mut c, top, t, tab, prefs, busy, out);
    let mut c = child(ui, bottom);
    detail_panel(&mut c, bottom, t, tab, prefs, panes, busy, out);
}

#[allow(clippy::too_many_arguments)]
fn history_panel(
    ui: &mut Ui,
    rect: Rect,
    t: &Theme,
    tab: &mut Tab,
    prefs: &Preferences,
    busy: bool,
    out: &mut Vec<Intent>,
) {
    let compact = compact(ui);
    let list = Rect::from_min_max(
        pos2(rect.left() + INSET, rect.top() + 6.0),
        pos2(rect.right() - INSET, rect.bottom() - INSET),
    );
    let row_h = if compact {
        32.0
    } else if prefs.density == "comfortable" {
        26.0
    } else {
        23.0
    };
    let mut scroll_style = ui.spacing().scroll;
    scroll_style.floating = false;
    scroll_style.bar_width = 4.0;
    scroll_style.bar_inner_margin = 1.0;
    scroll_style.bar_outer_margin = 1.0;
    let row_w = list.width() - scroll_style.allocated_width();
    let lanes = tab.graph.lanes.clamp(1, 24);
    let graph_w = LANE_PAD * 2.0 + (lanes - 1) as f32 * LANE;
    let cols = Columns::new(row_w, graph_w);
    let lane_step = ((cols.graph_w - 2.0 * LANE_PAD) / (lanes - 1).max(1) as f32).min(LANE);
    // Header
    let head = Rect::from_min_size(list.min, vec2(list.width(), 22.0));
    for (label, x, right_align) in [
        ("Graph", cols.graph, false),
        ("Description", cols.msg, false),
        ("Author", cols.author, false),
        ("Commit", cols.hash_right, true),
        ("Date", cols.date, false),
    ] {
        ui.painter().text(
            pos2(head.left() + x, head.center().y),
            if right_align {
                Align2::RIGHT_CENTER
            } else {
                Align2::LEFT_CENTER
            },
            label,
            theme::medium(10.0),
            t.text3,
        );
    }
    ui.interact(
        Rect::from_min_size(head.min, vec2(cols.graph_w, head.height())),
        Id::unique(("history-graph-help", &tab.info.id)),
        Sense::hover(),
    )
    .on_hover_text("Diamonds mark remote-tracking branch tips.");
    let mut right = head.right();
    // Author, date, path and content filters; a clear button while any is active.
    let filtered = !tab.history_query.filter.is_empty();
    let r = Rect::from_min_size(pos2(right - 22.0, head.top()), Vec2::splat(22.0));
    let mut filter = Button::icon(Icon::Filter).small();
    if filtered {
        filter = filter.primary(true);
    }
    if filter
        .show_at(ui, t, r, Id::unique(("history-filter", &tab.info.id)))
        .on_hover_text(if filtered {
            "Edit history filters"
        } else {
            "Filter by author, date, path or content"
        })
        .clicked()
    {
        out.push(power::Dialog::Filter(tab.history_query.clone()).intent());
    }
    right = r.left();
    if !tab.history_query.is_empty() {
        let r = Rect::from_min_size(pos2(right - 22.0, head.top()), Vec2::splat(22.0));
        if Button::icon(Icon::X)
            .small()
            .show_at(ui, t, r, Id::unique(("history-filter-clear", &tab.info.id)))
            .on_hover_text("Clear search and filters")
            .clicked()
        {
            out.push(Intent::SetHistoryQuery(Default::default()));
        }
        right = r.left();
    }
    let mut spin_x = right - 10.0;
    if let Some(oid) = &tab.history_anchor {
        let r = Rect::from_min_size(pos2(right - 22.0, head.top()), Vec2::splat(22.0));
        if Button::icon(Icon::History)
            .small()
            .show_at(ui, t, r, Id::unique("show-all-commits"))
            .on_hover_text(format!("History from {}. Show all commits", &oid[..8]))
            .clicked()
        {
            out.push(Intent::AllHistory);
        }
        spin_x = r.left() - 12.0;
    }
    if tab.loading {
        widgets::spinner(
            ui.painter(),
            pos2(spin_x, head.center().y),
            5.0,
            t.text3,
            ui.input(|i| i.time),
        );
    }
    let body = Rect::from_min_max(pos2(list.left(), head.bottom()), list.max);
    if tab.commits.is_empty() {
        let mut c = child(ui, body);
        diff::centered_note(
            &mut c,
            t,
            if tab.loading {
                "Reading history…"
            } else if !tab.history_query.is_empty() {
                "No commits match this filter"
            } else {
                "No commits yet"
            },
        );
        return;
    }
    let mut c = child(ui, body);
    c.spacing_mut().scroll = scroll_style;
    c.spacing_mut().item_spacing.y = 0.0;
    let mut scroll = egui::ScrollArea::vertical()
        .id_salt(("history", &tab.info.id))
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
        .auto_shrink([false, false]);
    if std::mem::take(&mut tab.scroll_to_selected)
        && let Some(sel) = tab.selected
    {
        let state = egui::scroll_area::State::load(c.ctx(), c.make_persistent_id(("history", &tab.info.id)));
        let (offset, view_h) = (state.map_or(0.0, |s| s.clamped_offset().y), body.height());
        let top = sel as f32 * row_h;
        if top < offset {
            scroll = scroll.vertical_scroll_offset(top);
        } else if top + row_h > offset + view_h {
            scroll = scroll.vertical_scroll_offset(top + row_h - view_h);
        }
    }
    let now = time::now();
    let n = tab.commits.len();
    scroll.show_rows(&mut c, row_h, n, |ui, range| {
        if range.end + 30 > n && tab.has_more && !tab.loading {
            out.push(Intent::More);
        }
        for i in range {
            let (r, response) = ui.allocate_exact_size(vec2(row_w, row_h), Sense::click());
            let commit = &tab.commits[i];
            let selected = tab.selected == Some(i);
            widgets::row_bg(ui, t, r, &response, selected, t.accent_tint);
            let painter = ui.painter();
            let gx = r.left() + INSET;
            let graph_rect = Rect::from_min_size(r.min, vec2(cols.graph_w + INSET, r.height()));
            paint_graph_row(
                &painter.with_clip_rect(graph_rect.intersect(painter.clip_rect())),
                t,
                &tab.graph.rows[i],
                commit,
                gx,
                lane_step,
                r.top(),
                row_h,
                selected,
                commit.refs.starts_with("HEAD -> "),
                tab.remote_tips.contains(&commit.oid),
            );
            // Description: chips then subject.
            let cy = r.center().y;
            let mut x = r.left() + cols.msg;
            let msg_end = r.left() + cols.msg + cols.msg_w;
            let msg_clip = Rect::from_min_max(pos2(x, r.top()), pos2(msg_end, r.bottom()));
            let msg_painter = painter.with_clip_rect(msg_clip.intersect(painter.clip_rect()));
            let lane_color = t.lane(tab.graph.rows[i].color as usize);
            for (text, kind) in chips(&commit.refs, tab, lane_color) {
                if x + 40.0 > msg_end {
                    break;
                }
                x += widgets::paint_chip(&msg_painter, t, x, cy, &text, kind) + 6.0;
            }
            let merge = commit.parents.len() > 1;
            let g = widgets::elided(
                &msg_painter,
                &commit.subject,
                theme::sans(10.0),
                if merge { t.text3 } else { t.text1 },
                msg_end - x,
            );
            msg_painter.galley(pos2(x, cy - g.size().y / 2.0), g, t.text1);
            let radius = (row_h * 0.34).min(9.0);
            let ax = r.left() + cols.author;
            avatar(painter, t, pos2(ax + radius, cy), radius, &commit.author, &commit.email);
            let name_x = ax + radius * 2.0 + 6.0;
            let g = widgets::elided(
                painter,
                &commit.author,
                theme::sans(10.5),
                t.text2,
                (cols.author_w - (name_x - ax)).max(0.0),
            );
            painter.galley(pos2(name_x, cy - g.size().y / 2.0), g, t.text2);
            painter.text(
                pos2(r.left() + cols.hash_right, cy),
                Align2::RIGHT_CENTER,
                &commit.oid[..7.min(commit.oid.len())],
                theme::mono(10.5),
                if selected || response.hovered() {
                    t.accent_text
                } else {
                    t.hash
                },
            );
            let date = time::stamp(tab.times[i], &now);
            let g = widgets::elided(painter, &date, theme::sans(11.0), t.text3, cols.date_w);
            painter.galley(pos2(r.left() + cols.date, cy - g.size().y / 2.0), g, t.text3);
            let branches_here: Vec<&GitRef> = tab
                .refs
                .iter()
                .filter(|r| r.oid == commit.oid && (r.kind == "local" || tab.remote_branch(r).is_some()))
                .collect();
            if response.double_clicked() {
                // Double-clicking a branch tip checks that branch out, preferring a local one.
                if !busy && tab.can_write() {
                    if let Some(r) = branches_here.iter().find(|r| r.kind == "local") {
                        if !r.current {
                            out.push(Intent::Switch(r.name.clone()));
                        }
                    } else if let Some((r, short)) = branches_here
                        .iter()
                        .find_map(|r| tab.remote_branch(r).map(|(_, s)| (*r, s)))
                    {
                        out.push(tab.tracking_checkout(r, short));
                    }
                }
            } else if response.clicked() {
                out.push(Intent::SelectInPlace(i));
            }
            let can = tab.info.trusted && !tab.info.bare;
            widgets::context_menu(&response, |ui| {
                // One submenu per ref on this commit, scoped to that branch or tag:
                // the checked-out branch first, then other locals, remotes and tags.
                let mut scoped: Vec<&GitRef> = branches_here.clone();
                scoped.sort_by_key(|r| (!r.current, r.kind != "local"));
                scoped.extend(
                    tab.refs
                        .iter()
                        .filter(|r| r.kind == "tag" && (r.oid == commit.oid || r.peeled_oid == commit.oid)),
                );
                for r in &scoped {
                    ui.add_enabled_ui(!busy, |ui| {
                        ui.menu_button(&r.name, |ui| {
                            if r.kind == "tag" {
                                tag_actions(ui, tab, r, out);
                            } else if let Some((_, short)) = tab.remote_branch(r) {
                                remote_branch_actions(ui, tab, r, short, out);
                            } else {
                                local_branch_actions(ui, tab, r, out);
                            }
                        });
                    });
                }
                if !scoped.is_empty() {
                    ui.separator();
                }
                if ui
                    .add_enabled(can && !busy, egui::Button::new("Check out this commit"))
                    .clicked()
                {
                    out.push(Intent::Checkout(commit.oid.clone()));
                    ui.close();
                }
                if ui
                    .add_enabled(can && !busy, egui::Button::new("Create branch here…"))
                    .clicked()
                {
                    out.push(Intent::BranchDialog("create", String::new(), commit.oid.clone()));
                    ui.close();
                }
                if ui
                    .add_enabled(can && !busy, egui::Button::new("Create tag here…"))
                    .clicked()
                {
                    out.push(Intent::CreateTag(commit.oid.clone()));
                    ui.close();
                }
                let has_head = crate::git::validate_oid(&tab.status.head).is_ok();
                if ui
                    .add_enabled(can && !busy && has_head, egui::Button::new("Reset to this commit…"))
                    .clicked()
                {
                    out.push(power::Dialog::reset(tab, commit).intent());
                    ui.close();
                }
                for (name, kind) in [
                    ("Cherry-pick…", Integration::CherryPick),
                    ("Revert…", Integration::Revert),
                ] {
                    if ui
                        .add_enabled(can && !busy && has_head, egui::Button::new(name))
                        .clicked()
                    {
                        out.push(power::Dialog::apply(tab, commit, kind).intent());
                        ui.close();
                    }
                }
                if ui
                    .add_enabled(
                        can && !busy && tab.status.head == commit.oid,
                        egui::Button::new("Amend latest commit…"),
                    )
                    .clicked()
                {
                    out.push(
                        power::Load::Amend {
                            head: tab.status.head.clone(),
                            branch: tab.status.branch.clone(),
                        }
                        .intent(),
                    );
                    ui.close();
                }
                if ui
                    .add_enabled(
                        can && !busy && has_head && tab.status.branch != "(detached)",
                        egui::Button::new("Interactive rebase from here…"),
                    )
                    .clicked()
                {
                    out.push(
                        power::Load::Rebase {
                            head: tab.status.head.clone(),
                            start: commit.oid.clone(),
                        }
                        .intent(),
                    );
                    ui.close();
                }
                if ui.button("Save as patch…").clicked() {
                    out.push(tools::Dialog::export(commit).intent());
                    ui.close();
                }
                if tab.status.operation.as_deref() == Some("Bisect in progress") {
                    for (name, verdict) in [
                        ("Mark as good (bisect)", BisectVerdict::Good),
                        ("Mark as bad (bisect)", BisectVerdict::Bad),
                    ] {
                        if ui.add_enabled(can && !busy, egui::Button::new(name)).clicked() {
                            out.push(Intent::Mutate(
                                "Mark bisect commit",
                                Request::BisectAction {
                                    repo: tab.info.id.clone(),
                                    action: BisectAction::Mark {
                                        verdict,
                                        oid: Some(commit.oid.clone()),
                                    },
                                },
                                Then::Tool(Box::new(tools::Load::Bisect(None))),
                            ));
                            ui.close();
                        }
                    }
                }
                ui.separator();
                comparison_menu(ui, tab, &commit.oid, out);
                ui.separator();
                if ui.button("Copy hash").clicked() {
                    out.push(Intent::Copy(commit.oid.clone(), format!("Copied {}", &commit.oid[..7])));
                    ui.close();
                }
                if ui.button("Copy subject").clicked() {
                    out.push(Intent::Copy(commit.subject.clone(), "Copied subject".into()));
                    ui.close();
                }
            });
        }
    });
}

fn comparison_menu(ui: &mut Ui, tab: &Tab, oid: &str, out: &mut Vec<Intent>) {
    if ui.button("Compare with…").clicked() {
        out.push(power::Dialog::compare(tab, Some(oid)).intent());
        ui.close();
    }
    if ui.button("Set as comparison base").clicked() {
        out.push(Intent::SetCompareBase(oid.into()));
        ui.close();
    }
}

struct Columns {
    graph: f32,
    graph_w: f32,
    msg: f32,
    msg_w: f32,
    author: f32,
    author_w: f32,
    date: f32,
    date_w: f32,
    hash_right: f32,
}
impl Columns {
    fn new(width: f32, graph_w: f32) -> Self {
        let author_w = (width * 0.17).clamp(84.0, 140.0);
        let date_w = (width * 0.14).clamp(112.0, 124.0);
        let date = width - INSET - date_w;
        let hash_right = date - 12.0;
        let author = hash_right - 56.0 - 12.0 - author_w;
        let msg_end = author - 12.0;
        let graph_w = graph_w.clamp(32.0, (msg_end - INSET - 12.0 - 88.0).min(width * 0.4).max(32.0));
        let msg = INSET + graph_w + 12.0;
        Self {
            graph: INSET,
            graph_w,
            msg,
            msg_w: (msg_end - msg).max(0.0),
            author,
            author_w,
            date,
            date_w,
            hash_right,
        }
    }
}

/// Ref chips for one commit. A remote branch that sits on the same commit as the local
/// branch of the same name isn't shown on its own: the local chip carries the remote's
/// logo instead, so an in-sync branch reads as one chip.
fn chips(refs: &str, tab: &Tab, lane: Color32) -> Vec<(String, ChipKind)> {
    let parts: Vec<&str> = refs.split(", ").filter(|p| !p.is_empty()).collect();
    let local = |name: &str| {
        parts
            .iter()
            .any(|p| p.strip_prefix("HEAD -> ").unwrap_or(p) == name && !p.starts_with("tag: "))
    };
    let mut synced: Vec<(&str, Option<logos::Host>)> = Vec::new();
    let mut out = Vec::new();
    for &part in &parts {
        if let Some(name) = part.strip_prefix("HEAD -> ") {
            out.insert(0, (name.to_owned(), ChipKind::Head(lane, None)));
        } else if part == "HEAD" {
            out.insert(0, ("HEAD".into(), ChipKind::Head(lane, None)));
        } else if let Some(tag) = part.strip_prefix("tag: ") {
            out.push((tag.to_owned(), ChipKind::Tag));
        } else if part.ends_with("/HEAD") {
            continue;
        } else if let Some(remote) = tab
            .remotes
            .iter()
            .filter(|r| part.strip_prefix(r.as_str()).is_some_and(|rest| rest.starts_with('/')))
            .max_by_key(|r| r.len())
        {
            let branch = &part[remote.len() + 1..];
            if local(branch) {
                if !synced.iter().any(|(b, _)| *b == branch) {
                    synced.push((branch, tab.remote_logo(remote)));
                }
            } else {
                out.push((part.to_owned(), ChipKind::Remote(lane, tab.remote_logo(remote))));
            }
        } else {
            out.push((part.to_owned(), ChipKind::Lane(lane, None)));
        }
    }
    for (name, kind) in &mut out {
        if let ChipKind::Head(_, mark) | ChipKind::Lane(_, mark) = kind
            && let Some((_, host)) = synced.iter().find(|(b, _)| *b == name.as_str())
        {
            *mark = Some(host.map_or(widgets::OnRemote::Unknown, widgets::OnRemote::Host));
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn paint_graph_row(
    painter: &egui::Painter,
    t: &Theme,
    row: &super::graph::Row,
    commit: &crate::model::Commit,
    x0: f32,
    lane_step: f32,
    top: f32,
    h: f32,
    selected: bool,
    head: bool,
    remote_tip: bool,
) {
    let lane_x = |l: u16| x0 + LANE_PAD + l.min(23) as f32 * lane_step;
    let mid = top + h / 2.0;
    let bottom = top + h;
    let rail = |color: u16, lit: bool| {
        let c = t.lane(color as usize);
        Stroke::new(1.25_f32, with_alpha(c, if lit { 1.0 } else { 0.25 }))
    };
    let curve = |a: Pos2, b: Pos2, stroke: Stroke| {
        if (a.x - b.x).abs() < 0.5 {
            painter.line_segment([a, b], stroke);
        } else {
            let k = (b.y - a.y) * 0.55;
            painter.add(egui::epaint::CubicBezierShape::from_points_stroke(
                [a, pos2(a.x, a.y + k), pos2(b.x, b.y - k), b],
                false,
                Color32::TRANSPARENT,
                stroke,
            ));
        }
    };
    if let Some((lit, color)) = row.incoming {
        painter.line_segment(
            [pos2(lane_x(row.lane), top), pos2(lane_x(row.lane), mid)],
            rail(color, lit),
        );
    }
    for e in &row.edges {
        let (start_y, a) = if e.from_node {
            (mid, lane_x(e.from))
        } else {
            (top, lane_x(e.from))
        };
        curve(pos2(a, start_y), pos2(lane_x(e.to), bottom), rail(e.color, e.lit));
    }
    let c = pos2(lane_x(row.lane), mid);
    let color = t.lane(row.color as usize);
    let alpha = if row.lit { 1.0 } else { 0.4 };
    let col = with_alpha(color, alpha);
    if head {
        painter.circle_filled(c, 6.0, with_alpha(t.accent_glow, alpha));
    }
    if remote_tip {
        let points = vec![
            c - vec2(0.0, 3.75),
            c + vec2(3.75, 0.0),
            c + vec2(0.0, 3.75),
            c - vec2(3.75, 0.0),
        ];
        let fill = if commit.parents.len() > 1 { t.surface1 } else { col };
        painter.add(Shape::convex_polygon(points, fill, Stroke::new(1.25, col)));
    } else if commit.parents.len() > 1 {
        // Hollow ring whose outer edge meets the rails directly: no surface halo.
        painter.circle_filled(c, 2.4, t.surface1);
        painter.circle_stroke(c, 2.6, Stroke::new(1.25_f32, col));
    } else if !commit.refs.is_empty() {
        painter.circle_filled(c, if head { 3.75 } else { 3.5 }, col);
    } else {
        painter.circle_filled(c, 2.75, col);
    }
    if selected {
        painter.circle_stroke(c, 5.5, Stroke::new(1.25_f32, t.accent));
    }
}

// ── Commit detail ────────────────────────────────────────────────────

const DETAIL_TABS: [(DetailTab, &str); 3] = [
    (DetailTab::Commit, "Commit"),
    (DetailTab::Changes, "Changes"),
    (DetailTab::Tree, "File Tree"),
];

fn detail_bar_height(ui: &Ui) -> f32 {
    if compact(ui) { 40.0 } else { 32.0 }
}

fn summary_height(ui: &Ui) -> f32 {
    if compact(ui) { 36.0 } else { 28.0 }
}

fn commit_files_height(tab: &Tab) -> f32 {
    let count = tab
        .details
        .as_ref()
        .map_or(0, |d| d.tree.as_ref().map_or(d.changes.len(), Vec::len));
    count.clamp(1, 6) as f32 * 41.0 - 1.0
}

fn compact_detail_height(ui: &Ui, tab: &Tab) -> f32 {
    detail_bar_height(ui) + summary_height(ui) + commit_files_height(tab) + INSET * 2.0 + 360.0
}

/// The author's picture when avatars are on and one exists, otherwise a round
/// initials badge tinted from the author's email.
fn avatar(painter: &egui::Painter, t: &Theme, center: Pos2, radius: f32, name: &str, email: &str) {
    if let Some(texture) = super::avatars::get(painter.ctx(), email) {
        super::avatars::paint(painter, &texture, center, radius);
        return;
    }
    let hash = email
        .to_lowercase()
        .bytes()
        .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
    let color = t.lane(hash % theme::LANE_COLORS);
    painter.circle_filled(center, radius, color);
    let initials: String = name
        .split_whitespace()
        .filter_map(|word| word.chars().next())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect();
    painter.text(
        center,
        Align2::CENTER_CENTER,
        if initials.is_empty() { "?".to_owned() } else { initials },
        theme::semibold((radius * 0.8).max(6.0)),
        t.ink_on(color),
    );
}

#[allow(clippy::too_many_arguments)]
fn detail_panel(
    ui: &mut Ui,
    rect: Rect,
    t: &Theme,
    tab: &mut Tab,
    prefs: &Preferences,
    panes: &mut PaneSizes,
    busy: bool,
    out: &mut Vec<Intent>,
) {
    let Some(index) = tab.selected else {
        diff::centered_note(ui, t, "Select a commit to explore its files and diff");
        return;
    };
    let bar = Rect::from_min_size(rect.min, vec2(rect.width(), detail_bar_height(ui)));
    detail_bar(ui, bar, t, tab, index, busy, out);
    let body = Rect::from_min_max(pos2(rect.left(), bar.bottom()), rect.max);
    if tab.detail_tab == DetailTab::Commit {
        commit_info(ui, body, t, tab, index, out);
    } else {
        commit_files_pane(ui, body, t, tab, index, prefs, panes, out);
    }
}

/// Underlined tabs on the left, commit actions on the right, hairline below.
fn detail_bar(ui: &mut Ui, bar: Rect, t: &Theme, tab: &Tab, index: usize, busy: bool, out: &mut Vec<Intent>) {
    let compact = compact(ui);
    let commit = &tab.commits[index];
    let painter = ui.painter().clone();
    painter.hline(
        bar.left() + 1.0..=bar.right() - 1.0,
        bar.bottom() - 0.5,
        Stroke::new(1.0, t.hairline),
    );
    let mut x = bar.left() + INSET;
    for (detail, label) in DETAIL_TABS {
        let g = painter.layout_no_wrap(label.to_owned(), theme::medium(11.0), t.text1);
        let r = Rect::from_min_max(pos2(x, bar.top()), pos2(x + g.size().x + 28.0, bar.bottom()));
        let response = ui.interact(r, Id::unique(("detail-tab", label)), Sense::click());
        let active = tab.detail_tab == detail;
        if response.hovered() && !active {
            painter.rect_filled(r.shrink2(vec2(2.0, 4.0)), 4, t.hover);
        }
        if active {
            painter.rect_filled(
                Rect::from_min_max(
                    pos2(r.left() + 6.0, r.bottom() - 2.0),
                    pos2(r.right() - 6.0, r.bottom()),
                ),
                1,
                t.accent,
            );
        }
        let color = if active {
            t.accent_text
        } else if response.hovered() {
            t.text1
        } else {
            t.text2
        };
        painter.galley(r.center() - g.size() / 2.0, g, color);
        if response.clicked() && !active {
            out.push(Intent::SetDetailTab(detail));
        }
        x = r.right();
    }
    // Actions
    let short = &commit.oid[..7.min(commit.oid.len())];
    let can = tab.can_write() && !busy;
    let control = if compact { 36.0 } else { 24.0 };
    let more = Rect::from_min_size(
        pos2(bar.right() - INSET - control, bar.center().y - control / 2.0),
        Vec2::splat(control),
    );
    let checkout = if compact {
        Button::icon(Icon::Checkout).height(control)
    } else {
        Button::new("Check out").with_icon(Icon::Checkout).small()
    }
    .enabled(can);
    let cw = checkout.measure(ui).x;
    if more.left() - 4.0 - cw > x + 8.0
        && checkout
            .show_at(
                ui,
                t,
                Rect::from_min_size(pos2(more.left() - 4.0 - cw, more.top()), vec2(cw, control)),
                Id::unique("checkout"),
            )
            .on_hover_text("Check out this commit (detached HEAD)")
            .clicked()
    {
        out.push(Intent::Checkout(commit.oid.clone()));
    }
    let more_response = Button::icon(Icon::More).show_at(ui, t, more, Id::unique("commit-more"));
    widgets::popup_menu(&more_response, |ui| {
        if ui
            .add_enabled(can, egui::Button::new("Check out this commit"))
            .clicked()
        {
            out.push(Intent::Checkout(commit.oid.clone()));
        }
        if ui.add_enabled(can, egui::Button::new("Create branch here…")).clicked() {
            out.push(Intent::BranchDialog("create", String::new(), commit.oid.clone()));
        }
        if ui
            .add_enabled(
                can && !tab.status.head.is_empty(),
                egui::Button::new("Reset to this commit…"),
            )
            .clicked()
        {
            out.push(power::Dialog::reset(tab, commit).intent());
        }
        ui.separator();
        if ui.button("Copy full hash").clicked() {
            out.push(Intent::Copy(commit.oid.clone(), format!("Copied {short}")));
        }
        if ui.button("Copy message").clicked() {
            let message = tab
                .details
                .as_ref()
                .map_or(commit.subject.clone(), |d| d.message.trim().to_owned());
            out.push(Intent::Copy(message, "Copied message".into()));
        }
        if tab.detail_tab != DetailTab::Commit
            && tab.file.is_some()
            && ui
                .button(if tab.source_mode {
                    "Show diff"
                } else {
                    "View file source"
                })
                .clicked()
        {
            out.push(Intent::SetSource(!tab.source_mode));
        }
    });
}

/// Allocate a metadata row; paints its small-caps label right-aligned before `value_x`.
fn meta_row(ui: &mut Ui, t: &Theme, label: &str, height: f32, value_x: f32) -> Rect {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    ui.painter().text(
        pos2(value_x - 12.0, r.center().y),
        Align2::RIGHT_CENTER,
        label,
        theme::medium(9.5),
        t.text3,
    );
    r
}

/// Clickable inline text: hover background, optional trailing icon. Returns the response.
#[allow(clippy::too_many_arguments)]
fn inline_link(
    ui: &mut Ui,
    t: &Theme,
    pos: Pos2,
    text: &str,
    font: egui::FontId,
    color: Color32,
    icon: Option<Icon>,
    id: Id,
) -> egui::Response {
    let g = ui.painter().layout_no_wrap(text.to_owned(), font, color);
    let extra = if icon.is_some() { 18.0 } else { 0.0 };
    let r = Rect::from_min_size(pos2(pos.x - 4.0, pos.y - 9.0), vec2(g.size().x + 8.0 + extra, 18.0));
    let response = ui.interact(r, id, Sense::click());
    if response.hovered() {
        ui.painter().rect_filled(r, 4, t.hover);
        if let Some(icon) = icon {
            icons::paint(
                ui.painter(),
                Rect::from_center_size(pos2(r.right() - 10.0, pos.y), Vec2::splat(12.0)),
                icon,
                t.text3,
            );
        }
    }
    ui.painter().galley(pos2(pos.x, pos.y - g.size().y / 2.0), g, color);
    response.on_hover_cursor(CursorIcon::PointingHand)
}

/// Commit tab: author, refs, hash, parents, then the full message.
fn commit_info(ui: &mut Ui, rect: Rect, t: &Theme, tab: &Tab, index: usize, out: &mut Vec<Intent>) {
    let commit = &tab.commits[index];
    let compact = compact(ui);
    let inset = if compact { 12.0 } else { 16.0 };
    let now = time::now();
    let mut c = child(ui, rect.shrink2(vec2(0.0, 1.0)));
    egui::ScrollArea::vertical()
        .id_salt(("commit-info", &tab.info.id))
        .auto_shrink([false, false])
        .show(&mut c, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = ui.available_width();
            ui.add_space(12.0);
            // Author: avatar, name, email, date.
            let (r, _) = ui.allocate_exact_size(vec2(width, 40.0), Sense::hover());
            let left = r.left() + inset;
            avatar(
                ui.painter(),
                t,
                pos2(left + 20.0, r.center().y),
                20.0,
                &commit.author,
                &commit.email,
            );
            let value_x = left + 40.0 + 14.0;
            let max = (r.right() - inset - value_x).max(40.0);
            let name = widgets::elided(ui.painter(), &commit.author, theme::semibold(12.5), t.text1, max);
            let name_w = name.size().x;
            let name_y = r.top() + 11.0;
            ui.painter()
                .galley(pos2(value_x, name_y - name.size().y / 2.0), name, t.text1);
            if !commit.email.is_empty() && max - name_w > 60.0 {
                let email = widgets::elided(
                    ui.painter(),
                    &commit.email,
                    theme::sans(10.5),
                    t.text2,
                    max - name_w - 12.0,
                );
                let er = Rect::from_min_size(
                    pos2(value_x + name_w + 6.0, name_y - 9.0),
                    vec2(email.size().x + 8.0, 18.0),
                );
                let response = ui.interact(er, Id::unique("copy-email"), Sense::click());
                if response.hovered() {
                    ui.painter().rect_filled(er, 4, t.hover);
                }
                ui.painter()
                    .galley(pos2(er.left() + 4.0, name_y - email.size().y / 2.0), email, t.text2);
                if response
                    .on_hover_text("Copy email")
                    .on_hover_cursor(CursorIcon::PointingHand)
                    .clicked()
                {
                    out.push(Intent::Copy(commit.email.clone(), "Copied email".into()));
                }
            }
            ui.painter().text(
                pos2(value_x, r.top() + 30.0),
                Align2::LEFT_CENTER,
                time::detailed(tab.times[index], &now),
                theme::sans(10.5),
                t.text2,
            );
            ui.add_space(12.0);
            let row_h = if compact { 28.0 } else { 22.0 };
            // Refs
            let lane_color = t.lane(tab.graph.rows[index].color as usize);
            let chips = chips(&commit.refs, tab, lane_color);
            if !chips.is_empty() {
                let r = meta_row(ui, t, "REFS", row_h, value_x);
                let mut x = value_x;
                let painter = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
                for (text, kind) in chips {
                    if x + 40.0 > r.right() - inset {
                        break;
                    }
                    x += widgets::paint_chip(&painter, t, x, r.center().y, &text, kind) + 6.0;
                }
            }
            // Hash
            let r = meta_row(ui, t, "SHA", row_h, value_x);
            if inline_link(
                ui,
                t,
                pos2(value_x, r.center().y),
                &commit.oid,
                theme::mono(10.5),
                t.text1,
                Some(Icon::Copy),
                Id::unique("copy-hash"),
            )
            .on_hover_text("Copy commit hash")
            .clicked()
            {
                let short = &commit.oid[..7.min(commit.oid.len())];
                out.push(Intent::Copy(commit.oid.clone(), format!("Copied {short}")));
            }
            // Parents
            if !commit.parents.is_empty() {
                let r = meta_row(
                    ui,
                    t,
                    if commit.parents.len() > 1 { "PARENTS" } else { "PARENT" },
                    row_h,
                    value_x,
                );
                let mut x = value_x;
                for parent in &commit.parents {
                    let short = &parent[..7.min(parent.len())];
                    let response = inline_link(
                        ui,
                        t,
                        pos2(x, r.center().y),
                        short,
                        theme::mono(10.5),
                        t.accent_text,
                        None,
                        Id::unique(("parent", parent)),
                    );
                    x = response.rect.right() + 8.0;
                    if response.on_hover_text("Go to parent commit").clicked() {
                        out.push(Intent::JumpToCommit(parent.clone()));
                    }
                }
            }
            // Signature
            if let Some(details) = tab.details.as_ref().filter(|d| !d.signature.trim().is_empty()) {
                let r = meta_row(ui, t, "SIGNED", row_h, value_x);
                let g = widgets::elided(
                    ui.painter(),
                    details.signature.trim(),
                    theme::sans(10.5),
                    t.text2,
                    (r.right() - inset - value_x).max(20.0),
                );
                ui.painter()
                    .galley(pos2(value_x, r.center().y - g.size().y / 2.0), g, t.text2);
            }
            ui.add_space(12.0);
            let (r, _) = ui.allocate_exact_size(vec2(width, 1.0), Sense::hover());
            ui.painter().hline(
                r.left() + inset..=r.right() - inset,
                r.center().y,
                Stroke::new(1.0, t.hairline),
            );
            ui.add_space(14.0);
            // Message
            egui::Frame::NONE
                .inner_margin(egui::Margin {
                    left: (value_x - rect.left()) as i8,
                    right: inset as i8,
                    top: 0,
                    bottom: 16,
                })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(&commit.subject)
                                .font(theme::semibold(if compact { 16.0 } else { 14.0 }))
                                .color(t.text1),
                        )
                        .selectable(true)
                        .wrap(),
                    );
                    match &tab.details {
                        Some(details) => {
                            let body = details
                                .message
                                .trim()
                                .split_once('\n')
                                .map_or("", |(_, body)| body.trim_matches('\n').trim_end());
                            if !body.is_empty() {
                                ui.add(
                                    egui::Label::new(egui::RichText::new(body).font(theme::mono(11.0)).color(t.text2))
                                        .selectable(true)
                                        .wrap(),
                                );
                            }
                        }
                        None if tab.detail_loading => {
                            let (r, _) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::hover());
                            widgets::spinner(ui.painter(), r.center(), 6.0, t.text3, ui.input(|i| i.time));
                        }
                        None => {}
                    }
                });
        });
}

/// One-line commit summary above the file lists: avatar, author, hash, date, subject.
fn commit_summary(ui: &mut Ui, rect: Rect, t: &Theme, tab: &Tab, index: usize, out: &mut Vec<Intent>) {
    let commit = &tab.commits[index];
    let now = time::now();
    let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let cy = rect.center().y;
    let mut x = rect.left() + INSET + 6.0;
    avatar(&painter, t, pos2(x + 9.0, cy), 9.0, &commit.author, &commit.email);
    x += 18.0 + 8.0;
    let right = rect.right() - INSET - 6.0;
    let budget = |x: f32, share: f32| ((right - x) * share).max(1.0);
    let author = widgets::elided(&painter, &commit.author, theme::semibold(11.0), t.text1, budget(x, 0.3));
    let w = author.size().x;
    painter.galley(pos2(x, cy - author.size().y / 2.0), author, t.text1);
    x += w + 10.0;
    let short = &commit.oid[..7.min(commit.oid.len())];
    if right - x > 80.0 {
        let response = inline_link(
            ui,
            t,
            pos2(x, cy),
            short,
            theme::mono(10.5),
            t.text2,
            None,
            Id::unique("summary-hash"),
        );
        x = response.rect.right() + 6.0;
        if response.on_hover_text("Copy commit hash").clicked() {
            out.push(Intent::Copy(commit.oid.clone(), format!("Copied {short}")));
        }
    }
    if right - x > 140.0 {
        let date = time::detailed(tab.times[index], &now);
        let g = widgets::elided(&painter, &date, theme::sans(10.5), t.text2, budget(x, 0.35));
        let w = g.size().x;
        painter.galley(pos2(x, cy - g.size().y / 2.0), g, t.text2);
        x += w + 12.0;
    }
    if right - x > 40.0 {
        let g = widgets::elided(
            &painter,
            &commit.subject,
            theme::semibold(11.0),
            t.text1,
            right - x - 18.0,
        );
        let r = Rect::from_min_size(pos2(x - 4.0, cy - 10.0), vec2(g.size().x + 8.0 + 18.0, 20.0));
        let response = ui.interact(r, Id::unique("summary-subject"), Sense::click());
        if response.hovered() {
            painter.rect_filled(r, 4, t.hover);
        }
        painter.galley(pos2(x, cy - g.size().y / 2.0), g, t.text1);
        icons::paint(
            &painter,
            Rect::from_center_size(pos2(r.right() - 10.0, cy), Vec2::splat(12.0)),
            Icon::ChevRight,
            if response.hovered() { t.text2 } else { t.text3 },
        );
        if response
            .on_hover_text("Show commit details")
            .on_hover_cursor(CursorIcon::PointingHand)
            .clicked()
        {
            out.push(Intent::SetDetailTab(DetailTab::Commit));
        }
    }
}

/// Changes and File Tree tabs: summary strip, then files | diff well.
#[allow(clippy::too_many_arguments)]
fn commit_files_pane(
    ui: &mut Ui,
    rect: Rect,
    t: &Theme,
    tab: &mut Tab,
    index: usize,
    prefs: &Preferences,
    panes: &mut PaneSizes,
    out: &mut Vec<Intent>,
) {
    let compact = compact(ui);
    let summary = Rect::from_min_size(rect.min, vec2(rect.width(), summary_height(ui)));
    commit_summary(ui, summary, t, tab, index, out);
    let body_rect = Rect::from_min_max(
        pos2(rect.left() + INSET, summary.bottom()),
        pos2(rect.right() - INSET, rect.bottom() - INSET),
    );
    if body_rect.height() <= 34.0 {
        return;
    }
    let files_w = if ui.ctx().content_rect().width() <= FILES_BREAKPOINT {
        228.0
    } else {
        260.0
    };
    let (splitter, saved) = if compact {
        (
            Splitter {
                side: SplitSide::Top,
                label: "Commit file list height",
                default: commit_files_height(tab),
                min: 40.0,
                max: body_rect.height() - GAP - 100.0,
            },
            &mut panes.commit_files_height,
        )
    } else {
        (
            Splitter {
                side: SplitSide::Left,
                label: "Commit file list width",
                default: files_w,
                min: 160.0,
                max: body_rect.width() - GAP - 240.0,
            },
            &mut panes.commit_files_width,
        )
    };
    let (files_rect, well) = splitter.show(ui, t, body_rect, saved);
    let mut c = child(ui, files_rect);
    commit_files(&mut c, files_rect, t, tab, prefs.changes_tree, out);
    let layout = if prefs.diff_layout == "split" {
        DiffLayout::Split
    } else {
        DiffLayout::Unified
    };
    diff_well(ui, well, t, tab, layout, None, out);
}

/// Changed files (tree or list, following the local changes preference), or every
/// file at the commit as a folder tree that starts collapsed.
fn commit_files(ui: &mut Ui, rect: Rect, t: &Theme, tab: &mut Tab, tree_pref: bool, out: &mut Vec<Intent>) {
    let Some(details) = &tab.details else {
        if tab.detail_loading {
            widgets::spinner(
                ui.painter(),
                rect.center_top() + vec2(0.0, 30.0),
                6.0,
                t.text3,
                ui.input(|i| i.time),
            );
        }
        return;
    };
    let snapshot = tab.detail_tab == DetailTab::Tree;
    // The tree listing arrives with the details; until then the changed files stand in.
    let entries: Vec<(&str, Option<&str>)> = match &details.tree {
        Some(tree) if snapshot => tree.iter().map(|p| (p.as_str(), None)).collect(),
        _ if snapshot && tab.detail_loading => Vec::new(),
        _ => details.changes.iter().map(|c| (c.path.as_str(), None)).collect(),
    };
    if entries.is_empty() {
        if !tab.detail_loading {
            diff::centered_note(ui, t, "No file changes against the first parent");
        }
        return;
    }
    let tree = snapshot || tree_pref;
    let prefix = if snapshot { "t:" } else { "c:" };
    let rows = if snapshot {
        change_rows(&entries, true, &|key| tab.expanded_dirs.contains(key), prefix)
    } else {
        change_rows(&entries, tree, &|key| !tab.collapsed_dirs.contains(key), prefix)
    };
    let selected = tab.file.as_ref().map(|f| f.0.as_str());
    let row_h = file_row_height(ui);
    let width = rect.width();
    let mut toggled = None;
    ui.spacing_mut().item_spacing.y = 0.0;
    egui::ScrollArea::vertical()
        .id_salt(("files", &tab.info.id, snapshot))
        .auto_shrink([false, false])
        .show_rows(ui, row_h, rows.len(), |ui, range| {
            for row in &rows[range] {
                match row {
                    ChangeRow::Dir { key, name, depth, open } => {
                        let (response, _) = dir_row(ui, t, width, name, *depth, *open, None, row_h);
                        if response.clicked() {
                            toggled = Some(key.clone());
                        }
                        widgets::context_menu(&response, |ui| {
                            if ui.button("Copy path").clicked() {
                                out.push(Intent::Copy(key[prefix.len()..].to_owned(), "Copied path".into()));
                                ui.close();
                            }
                        });
                    }
                    &ChangeRow::File(i, depth) => {
                        let path = entries[i].0;
                        let change = details.changes.iter().find(|c| c.path == path);
                        let response = file_row(
                            ui,
                            t,
                            width,
                            path,
                            change.map(|c| c.status.as_str()),
                            change.map(|c| (c.additions, c.deletions)),
                            selected == Some(path),
                            None,
                            tree.then_some(depth as f32 * TREE_INDENT + 12.0),
                            row_h,
                        );
                        if response.0.clicked() {
                            out.push(Intent::LoadFile(path.to_owned(), false));
                        }
                        widgets::context_menu(&response.0, |ui| {
                            if let Some(commit) = tab.selected_commit() {
                                if ui.button("File history…").clicked() {
                                    out.push(power::Load::FileHistory(commit.oid.clone(), path.into(), 0).intent());
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        change.is_none_or(|file| file.status != "D"),
                                        egui::Button::new("Blame…"),
                                    )
                                    .clicked()
                                {
                                    out.push(power::Load::blame(commit.oid.clone(), path.into()).intent());
                                    ui.close();
                                }
                                if ui
                                    .add_enabled(
                                        tab.can_write() && change.is_some(),
                                        egui::Button::new("Open in diff tool"),
                                    )
                                    .clicked()
                                {
                                    out.push(Intent::Mutate(
                                        "Open diff tool",
                                        Request::ExternalTool {
                                            repo: tab.info.id.clone(),
                                            merge: false,
                                            path: path.into(),
                                            staged: false,
                                            oid: Some(commit.oid.clone()),
                                        },
                                        Then::Refresh,
                                    ));
                                    ui.close();
                                }
                            }
                            if ui.button("Copy path").clicked() {
                                out.push(Intent::Copy(path.to_owned(), "Copied path".into()));
                                ui.close();
                            }
                        });
                    }
                }
            }
        });
    if let Some(key) = toggled {
        if snapshot {
            toggle(&mut tab.expanded_dirs, key);
        } else {
            toggle(&mut tab.collapsed_dirs, key);
        }
    }
}

/// File row: status letter · base name · faint directory · stats or action button.
fn file_row_height(ui: &Ui) -> f32 {
    if compact(ui) { 36.0 } else { 19.0 }
}

/// Staged/unstaged lists are denser than the commit file list.
fn change_row_height(ui: &Ui) -> f32 {
    if compact(ui) { 36.0 } else { 17.0 }
}

#[allow(clippy::too_many_arguments)]
fn file_row(
    ui: &mut Ui,
    t: &Theme,
    width: f32,
    path: &str,
    status: Option<&str>,
    stats: Option<(Option<u32>, Option<u32>)>,
    selected: bool,
    action: Option<(Icon, &str, bool)>,
    indent: Option<f32>,
    height: f32,
) -> (egui::Response, bool) {
    let (r, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    widgets::row_bg(ui, t, r, &response, selected, t.accent_tint);
    let painter = ui.painter().clone();
    let cy = r.center().y;
    let mut x = r.left() + 12.0 + indent.unwrap_or(0.0);
    if let Some(status) = status {
        painter.text(
            pos2(x + 6.0, cy),
            Align2::CENTER_CENTER,
            status,
            theme::mono_medium(10.0),
            widgets::status_color(t, status),
        );
        x += 12.0 + 6.0;
    }
    logos::paint_file(
        &painter,
        Rect::from_center_size(pos2(x + 7.0, cy), Vec2::splat(14.0)),
        path,
        t,
    );
    x += 14.0 + 8.0;
    let mut right = r.right() - 10.0;
    let mut acted = false;
    if let Some(action) = action {
        (acted, right) = row_action(ui, t, &painter, r, &response, selected, action);
    } else if let Some((add, del)) = stats {
        let font = theme::mono(10.0);
        for (text, color) in [
            (del.filter(|d| *d > 0).map(|d| format!("−{d}")), t.del),
            (add.filter(|a| *a > 0).map(|a| format!("+{a}")), t.add),
        ] {
            if let Some(text) = text {
                let g = painter.layout_no_wrap(text, font.clone(), color);
                right -= g.size().x;
                painter.galley(pos2(right, cy - g.size().y / 2.0), g, color);
                right -= 6.0;
            }
        }
    }
    let (dir, base) = widgets::split_path(path);
    let g = widgets::elided(&painter, base, theme::sans(11.5), t.text1, (right - x).max(20.0));
    let bw = g.size().x;
    painter.galley(pos2(x, cy - g.size().y / 2.0), g, t.text1);
    let dir_w = right - x - bw - 8.0;
    if indent.is_none() && !dir.is_empty() && dir_w > 24.0 {
        // Show the end of long directories: the closest folders say the most.
        let mut shown = dir.to_owned();
        let full = painter.layout_no_wrap(shown.clone(), theme::sans(10.5), t.text3);
        if full.size().x > dir_w {
            let chars: Vec<char> = dir.chars().collect();
            let mut keep = chars.len();
            while keep > 1 {
                keep -= 1;
                shown = format!("…{}", chars[chars.len() - keep..].iter().collect::<String>());
                if painter
                    .layout_no_wrap(shown.clone(), theme::sans(10.5), t.text3)
                    .size()
                    .x
                    <= dir_w
                {
                    break;
                }
            }
        }
        painter.text(
            pos2(x + bw + 8.0, cy + 0.5),
            Align2::LEFT_CENTER,
            shown,
            theme::sans(10.5),
            t.text3,
        );
    }
    (response.on_hover_text(path), acted)
}

fn unstaged_file_menu(ui: &mut Ui, file: &FileChange, enabled: bool, out: &mut Vec<Intent>) {
    let (label, target) = match file.worktree.as_str() {
        "?" => ("Remove untracked file…", DiscardTarget::Untracked),
        "M" | "D" | "T" if !file.conflict && !file.submodule => ("Discard file changes…", DiscardTarget::File),
        _ => return,
    };
    if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
        out.push(Intent::DiscardFile(file.path.clone(), target));
        ui.close();
    }
}

/// "Add to .gitignore" submenu for any changed file. A tracked file is also removed
/// from the index, since a rule alone never stops Git tracking it; the file stays on disk.
fn ignore_menu(ui: &mut Ui, file: &FileChange, enabled: bool, out: &mut Vec<Intent>) {
    let tracked = file.index != "?";
    let enabled = enabled && !file.conflict && !file.submodule;
    let hint = if tracked {
        "Adds a rule and stops tracking the matching files. They stay on disk; commit to record the removal."
    } else {
        "Adds a rule to the root .gitignore."
    };
    ui.add_enabled_ui(enabled, |ui| {
        ui.menu_button("Add to .gitignore", |ui| {
            let mut item = |ui: &mut Ui, text: String, path: &str, target: IgnoreTarget| {
                if ui.button(text).on_hover_text(hint).clicked() {
                    out.push(Intent::Ignore(path.to_owned(), target, tracked));
                    ui.close();
                }
            };
            let (dir, base) = widgets::split_path(&file.path);
            item(ui, format!("This file ({base})"), &file.path, IgnoreTarget::Path);
            if let Some(extension) = IgnoreTarget::extension(&file.path) {
                item(
                    ui,
                    format!("All .{extension} files"),
                    &file.path,
                    IgnoreTarget::Extension,
                );
            }
            if !dir.is_empty() {
                item(ui, format!("Folder {dir}/"), dir, IgnoreTarget::Path);
            }
        });
    });
}

/// Right-click menu for the empty space of the changes lists: create or extend the
/// root .gitignore from the built-in templates.
fn changes_background_menu(ui: &mut Ui, tab: &Tab, can: bool, out: &mut Vec<Intent>) {
    let exists = std::path::Path::new(&tab.info.path).join(".gitignore").is_file();
    let label = if exists {
        "Add .gitignore templates…"
    } else {
        "Create .gitignore…"
    };
    if ui.add_enabled(can, egui::Button::new(label)).clicked() {
        out.push(Intent::GitignoreDialog(exists));
        ui.close();
    }
}

/// Sunken diff well with path header, layout switch and the code view.
fn diff_well(
    ui: &mut Ui,
    well: Rect,
    t: &Theme,
    tab: &mut Tab,
    layout: DiffLayout,
    stage: Option<(&str, &str, bool)>,
    out: &mut Vec<Intent>,
) {
    ui.painter().rect_filled(well, 6, t.sunken);
    let head = Rect::from_min_size(well.min, vec2(well.width(), 34.0));
    let Some((path, staged)) = tab.file.clone() else {
        let mut c = child(ui, well);
        diff::centered_note(
            &mut c,
            t,
            if tab.detail_loading || tab.file_loading {
                ""
            } else {
                "Select a file to see its changes"
            },
        );
        return;
    };
    if let Some((_, _, enabled)) = stage {
        let path_response = ui.interact(head, Id::unique("diff-header"), Sense::click());
        widgets::context_menu(&path_response, |ui| {
            if !staged && let Some(file) = tab.unstaged_files().find(|file| file.path == path) {
                unstaged_file_menu(ui, file, enabled, out);
            }
            if let Some(file) = tab.status.files.iter().find(|file| file.path == path) {
                ignore_menu(ui, file, enabled, out);
            }
            for (label, intent) in [
                ("Unified diff", Intent::SetLayout(DiffLayout::Unified)),
                ("Split diff", Intent::SetLayout(DiffLayout::Split)),
                (
                    if tab.source_mode {
                        "Show diff"
                    } else {
                        "View file source"
                    },
                    Intent::SetSource(!tab.source_mode),
                ),
            ] {
                if ui.button(label).clicked() {
                    out.push(intent);
                    ui.close();
                }
            }
        });
    }
    let mut hui = ui.new_child(
        UiBuilder::new()
            .max_rect(head.shrink2(vec2(6.0, 0.0)))
            .layout(egui::Layout::right_to_left(Align::Center)),
    );
    hui.spacing_mut().item_spacing.x = 10.0;
    if let Some((label, _, enabled)) = stage
        && Button::new(label).small().enabled(enabled).show(&mut hui, t).clicked()
    {
        out.push(Intent::Stage(vec![path.clone()], staged));
    }
    if stage.is_none() {
        let current = if tab.source_mode {
            2
        } else {
            usize::from(layout == DiffLayout::Split)
        };
        if let Some(choice) = widgets::segmented(&mut hui, t, Id::unique("diff-layout"), &["Unified", "Split"], current)
        {
            out.push(Intent::SetLayout(if choice == 0 {
                DiffLayout::Unified
            } else {
                DiffLayout::Split
            }));
        }
    }
    if stage.is_some()
        && let Some(doc) = &tab.doc
        && !doc.source
        && !doc.binary
    {
        for (text, color) in [
            ((doc.deletions > 0).then(|| format!("−{}", doc.deletions)), t.del),
            ((doc.additions > 0).then(|| format!("+{}", doc.additions)), t.add),
        ] {
            if let Some(text) = text {
                hui.label(egui::RichText::new(text).font(theme::mono(10.0)).color(color));
            }
        }
    }
    let used = hui.min_rect().width();
    let path_w = head.width() - 12.0 - 20.0 - used - 12.0;
    logos::paint_file(
        ui.painter(),
        Rect::from_center_size(pos2(head.left() + 12.0 + 7.0, head.center().y), Vec2::splat(14.0)),
        &path,
        t,
    );
    let (dir, base) = widgets::split_path(&path);
    let mut job = egui::text::LayoutJob::default();
    if !dir.is_empty() {
        job.append(
            &format!("{dir}/"),
            0.0,
            egui::TextFormat::simple(theme::sans(10.5), t.text3),
        );
    }
    job.append(base, 0.0, egui::TextFormat::simple(theme::sans(10.5), t.text1));
    job.wrap = egui::text::TextWrapping {
        max_width: path_w.max(20.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let g = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(head.left() + 12.0 + 20.0, head.center().y - g.size().y / 2.0),
        g,
        t.text1,
    );
    let code = Rect::from_min_max(
        pos2(well.left(), head.bottom()),
        pos2(well.right(), well.bottom() - 8.0),
    );
    let mut c = child(ui, code);
    match &tab.doc {
        Some(doc) => {
            let actions = stage
                .filter(|_| doc.partial)
                .map(|(_, stage_label, enabled)| diff::HunkActions {
                    stage_label,
                    enabled: enabled && !tab.file_loading,
                    discard: !staged && tab.unstaged_files().any(|file| file.path == path && !file.submodule),
                });
            match doc.show(
                &mut c,
                t,
                Id::unique(("code", &tab.info.id, &path, staged)),
                layout,
                actions,
            ) {
                Some(diff::Action::StageHunk(i)) => out.push(Intent::StageHunk(i)),
                Some(diff::Action::DiscardHunk(i)) => out.push(Intent::DiscardHunk(i)),
                Some(diff::Action::LineHistory(start, end)) => {
                    if let Some(commit) = tab.selected_commit() {
                        out.push(
                            power::Load::LineHistory {
                                oid: commit.oid.clone(),
                                path: path.clone(),
                                start,
                                end,
                            }
                            .intent(),
                        );
                    }
                }
                None => {}
            }
        }
        None => {
            if tab.file_loading {
                widgets::spinner(c.painter(), code.center(), 7.0, t.text3, c.input(|i| i.time));
            }
        }
    }
}

// ── Local changes ────────────────────────────────────────────────────

/// Fixed parts of the commit composer: top pad, summary, gaps, button, bottom pad.
const SUBJECT_H: f32 = 26.0;
const COMPOSER_CHROME: f32 = 10.0 + SUBJECT_H + 6.0 + 8.0 + 28.0 + 10.0;
pub(super) const COMPOSER_DEFAULT: f32 = COMPOSER_CHROME + 72.0;
const COMPOSER_MIN: f32 = COMPOSER_CHROME + 40.0;
const TREE_INDENT: f32 = 12.0;

#[allow(clippy::too_many_arguments)]
fn changes_view(
    ui: &mut Ui,
    rect: Rect,
    t: &Theme,
    tab: &mut Tab,
    prefs: &Preferences,
    panes: &mut PaneSizes,
    busy: bool,
    can_commit: bool,
    narrow: bool,
    out: &mut Vec<Intent>,
) {
    let compact = compact(ui);
    let can = tab.can_write() && !busy;
    // Stacked layout: the composer keeps a fixed height under the diff.
    let (rect, stacked_composer) = if compact {
        let composer = Rect::from_min_max(pos2(rect.left(), rect.bottom() - COMPOSER_DEFAULT), rect.max);
        (
            Rect::from_min_max(rect.min, pos2(rect.right(), composer.top() - GAP)),
            Some(composer),
        )
    } else {
        (rect, None)
    };
    let (splitter, saved) = if compact {
        (
            Splitter {
                side: SplitSide::Top,
                label: "Changes file list height",
                default: rect.height() - GAP - 372.0,
                min: 250.0,
                max: rect.height() - GAP - 170.0,
            },
            &mut panes.changes_files_height,
        )
    } else {
        (
            Splitter {
                side: SplitSide::Left,
                label: "Changes file list width",
                default: if narrow { 288.0 } else { 320.0 },
                min: 235.0,
                max: rect.width() - GAP - 240.0,
            },
            &mut panes.changes_files_width,
        )
    };
    let (left, right) = splitter.show(ui, t, rect, saved);
    let (diff_rect, composer_rect) = match stacked_composer {
        Some(composer) => (right, composer),
        None => Splitter {
            side: SplitSide::Bottom,
            label: "Commit message height",
            default: COMPOSER_DEFAULT,
            min: COMPOSER_MIN,
            max: right.height() - GAP - 160.0,
        }
        .show(ui, t, right, &mut panes.changes_composer_height),
    };
    for r in [left, diff_rect, composer_rect] {
        t.surface(ui.painter(), r, 12, 1, t.surface1);
    }
    change_lists(
        ui,
        left,
        t,
        tab,
        prefs.changes_tree,
        can,
        &mut panes.changes_unstaged_height,
        out,
    );
    commit_composer(ui, composer_rect, t, tab, can, can_commit, compact, out);
    // Diff panel
    let well = diff_rect.shrink(INSET);
    let layout = if prefs.diff_layout == "split" {
        DiffLayout::Split
    } else {
        DiffLayout::Unified
    };
    let staged = tab.file.as_ref().is_some_and(|f| f.1);
    let conflict = tab
        .file
        .as_ref()
        .and_then(|(p, _)| tab.status.files.iter().find(|f| &f.path == p))
        .is_some_and(|f| f.conflict);
    if tab.status.files.is_empty() && tab.file.is_none() {
        let mut c = child(ui, well);
        diff::centered_note(&mut c, t, "Your working tree is clean. Changes will appear here.");
        return;
    }
    diff_well(
        ui,
        well,
        t,
        tab,
        layout,
        Some(if staged {
            ("Unstage file", "Unstage hunk", can && !conflict)
        } else {
            ("Stage file", "Stage hunk", can && !conflict)
        }),
        out,
    );
}

/// Toolbar with the tree/list switch, then Unstaged and Staged split by a draggable separator.
#[allow(clippy::too_many_arguments)]
fn change_lists(
    ui: &mut Ui,
    left: Rect,
    t: &Theme,
    tab: &mut Tab,
    tree: bool,
    can: bool,
    saved: &mut Option<f32>,
    out: &mut Vec<Intent>,
) {
    let inner = left.shrink(INSET);
    let bar = Rect::from_min_size(inner.min, vec2(inner.width(), 30.0));
    ui.painter().text(
        pos2(bar.left() + 10.0, bar.center().y),
        Align2::LEFT_CENTER,
        "Changes",
        theme::semibold(12.5),
        t.text1,
    );
    let mut bui = ui.new_child(
        UiBuilder::new()
            .max_rect(bar.shrink2(vec2(4.0, 0.0)))
            .layout(egui::Layout::right_to_left(Align::Center)),
    );
    if let Some(choice) = widgets::segmented(
        &mut bui,
        t,
        Id::unique("changes-layout"),
        &["Tree", "List"],
        usize::from(!tree),
    ) {
        out.push(Intent::SetChangesTree(choice == 0));
    }
    let body = Rect::from_min_max(pos2(inner.left(), bar.bottom() + 2.0), inner.max);
    let (top, bottom) = Splitter {
        side: SplitSide::Top,
        label: "Unstaged list height",
        default: (body.height() - GAP) / 2.0,
        min: 64.0,
        max: body.height() - GAP - 64.0,
    }
    .show(ui, t, body, saved);
    // Hairline separator either side of the splitter grip.
    let y = (top.bottom() + bottom.top()) / 2.0;
    let cx = body.center().x;
    for (a, b) in [(body.left() + 8.0, cx - 16.0), (cx + 16.0, body.right() - 8.0)] {
        if b > a {
            ui.painter().hline(a..=b, y, Stroke::new(1.0, t.hairline));
        }
    }
    change_group(ui, top, t, tab, false, tree, can, out);
    change_group(ui, bottom, t, tab, true, tree, can, out);
}

enum ChangeRow {
    Dir {
        key: String,
        name: String,
        depth: usize,
        open: bool,
    },
    File(usize, usize),
}

/// A listed path and, for renames, where it came from.
type TreeEntry<'a> = (&'a str, Option<&'a str>);

#[derive(Default)]
struct DirNode {
    dirs: std::collections::BTreeMap<String, DirNode>,
    files: Vec<usize>,
}

impl DirNode {
    /// Folders first, then files; single-child folder chains collapse into one row.
    fn flatten(
        &self,
        parent: &str,
        depth: usize,
        is_open: &dyn Fn(&str) -> bool,
        prefix: &str,
        rows: &mut Vec<ChangeRow>,
    ) {
        for (name, mut node) in &self.dirs {
            let mut name = name.clone();
            let mut full = if parent.is_empty() {
                name.clone()
            } else {
                format!("{parent}/{name}")
            };
            while node.files.is_empty() && node.dirs.len() == 1 {
                let (next, child) = node.dirs.iter().next().expect("one child");
                name = format!("{name}/{next}");
                full = format!("{full}/{next}");
                node = child;
            }
            let key = format!("{prefix}{full}");
            let open = is_open(&key);
            rows.push(ChangeRow::Dir { key, name, depth, open });
            if open {
                node.flatten(&full, depth + 1, is_open, prefix, rows);
            }
        }
        rows.extend(self.files.iter().map(|&i| ChangeRow::File(i, depth)));
    }
}

/// Paths under folder `dir` (renames include their old path), for folder-wide actions.
fn dir_paths(entries: &[TreeEntry], dir: &str) -> Vec<String> {
    let under = format!("{dir}/");
    let mut out = Vec::new();
    for (path, old) in entries.iter().filter(|(path, _)| path.starts_with(&under)) {
        if let Some(old) = old {
            out.push((*old).to_owned());
        }
        out.push((*path).to_owned());
    }
    out
}

/// Rows for `entries`: flat, or a folder tree where `is_open(prefix + folder)` decides expansion.
fn change_rows(entries: &[TreeEntry], tree: bool, is_open: &dyn Fn(&str) -> bool, prefix: &str) -> Vec<ChangeRow> {
    if !tree {
        return (0..entries.len()).map(|i| ChangeRow::File(i, 0)).collect();
    }
    let mut root = DirNode::default();
    for (i, (path, _)) in entries.iter().enumerate() {
        let (dir, _) = widgets::split_path(path);
        let mut node = &mut root;
        if !dir.is_empty() {
            for part in dir.split('/') {
                node = node.dirs.entry(part.to_owned()).or_default();
            }
        }
        node.files.push(i);
    }
    let mut rows = Vec::new();
    root.flatten("", 0, is_open, prefix, &mut rows);
    rows
}

#[allow(clippy::too_many_arguments)]
fn change_group(
    ui: &mut Ui,
    rect: Rect,
    t: &Theme,
    tab: &mut Tab,
    staged_group: bool,
    tree: bool,
    can: bool,
    out: &mut Vec<Intent>,
) {
    let files: Vec<FileChange> = if staged_group {
        tab.staged_files().cloned().collect()
    } else {
        tab.unstaged_files().cloned().collect()
    };
    let width = rect.width();
    let hr = Rect::from_min_size(rect.min, vec2(width, 26.0));
    let title = if staged_group { "Staged" } else { "Unstaged" };
    let g = ui
        .painter()
        .layout_no_wrap(title.into(), theme::semibold(11.5), t.text1);
    let tw = g.size().x;
    ui.painter()
        .galley(pos2(hr.left() + 10.0, hr.center().y - g.size().y / 2.0), g, t.text1);
    ui.painter().text(
        pos2(hr.left() + 10.0 + tw + 8.0, hr.center().y),
        Align2::LEFT_CENTER,
        files.len().to_string(),
        theme::sans(11.5),
        t.text3,
    );
    let label = if staged_group { "Unstage all" } else { "Stage all" };
    let btn = Button::new(label).small().enabled(can && !files.is_empty());
    let size = btn.measure(ui);
    let br = Rect::from_min_size(pos2(hr.right() - size.x, hr.center().y - size.y / 2.0), size);
    if btn
        .show_at(ui, t, br, Id::unique(("stage-all", staged_group)))
        .clicked()
    {
        out.push(Intent::Stage(
            files.iter().map(|f| f.path.clone()).collect(),
            staged_group,
        ));
    }
    let list = Rect::from_min_max(pos2(rect.left(), hr.bottom() + 2.0), rect.max);
    // Registered before the rows, so rows stay on top and keep their own menus.
    let background = ui.interact(list, Id::unique(("changes-background", staged_group)), Sense::click());
    widgets::context_menu(&background, |ui| changes_background_menu(ui, tab, can, out));
    let mut c = child(ui, list);
    if files.is_empty() {
        empty_row(
            &mut c,
            t,
            if staged_group {
                "Stage changes to prepare a commit"
            } else {
                "Working tree is clean"
            },
            width,
        );
        return;
    }
    let prefix = if staged_group { "s:" } else { "u:" };
    let entries: Vec<TreeEntry> = files.iter().map(|f| (f.path.as_str(), f.old_path.as_deref())).collect();
    let rows = change_rows(&entries, tree, &|key| !tab.collapsed_dirs.contains(key), prefix);
    let selected = tab.file.clone();
    let (stage_icon, stage_label) = if staged_group {
        (Icon::Minus, "Unstage")
    } else {
        (Icon::Plus, "Stage")
    };
    let mut toggled = None;
    c.spacing_mut().item_spacing.y = 0.0;
    let row_h = change_row_height(&c);
    egui::ScrollArea::vertical()
        .id_salt(("stage", &tab.info.id, staged_group))
        .auto_shrink([false, false])
        .show_rows(&mut c, row_h, rows.len(), |ui, range| {
            for row in &rows[range] {
                match row {
                    ChangeRow::Dir { key, name, depth, open } => {
                        let (response, acted) = dir_row(
                            ui,
                            t,
                            width,
                            name,
                            *depth,
                            *open,
                            Some((stage_icon, &format!("{stage_label} folder"), can)),
                            row_h,
                        );
                        let paths = || dir_paths(&entries, &key[prefix.len()..]);
                        if acted {
                            out.push(Intent::Stage(paths(), staged_group));
                        } else if response.double_clicked() && can {
                            // The first click of the pair already toggled the folder;
                            // toggle it back so a double click only moves it.
                            out.push(Intent::Stage(paths(), staged_group));
                            toggled = Some(key.clone());
                        } else if response.clicked() {
                            toggled = Some(key.clone());
                        }
                        widgets::context_menu(&response, |ui| {
                            if ui
                                .add_enabled(can, egui::Button::new(format!("{stage_label} folder")))
                                .clicked()
                            {
                                out.push(Intent::Stage(paths(), staged_group));
                                ui.close();
                            }
                            if ui.button("Copy path").clicked() {
                                out.push(Intent::Copy(key[prefix.len()..].to_owned(), "Copied path".into()));
                                ui.close();
                            }
                        });
                    }
                    &ChangeRow::File(i, depth) => {
                        let f = &files[i];
                        let status = if f.conflict {
                            "!"
                        } else if staged_group {
                            f.index.as_str()
                        } else if f.worktree == "?" {
                            "U"
                        } else {
                            f.worktree.as_str()
                        };
                        let is_selected = selected
                            .as_ref()
                            .is_some_and(|(p, s)| p == &f.path && *s == staged_group);
                        let (response, acted) = file_row(
                            ui,
                            t,
                            width,
                            &f.path,
                            Some(status),
                            None,
                            is_selected,
                            Some((stage_icon, stage_label, can && !f.conflict)),
                            tree.then_some(depth as f32 * TREE_INDENT + 12.0),
                            row_h,
                        );
                        let mut paths = vec![f.path.clone()];
                        if let Some(old) = &f.old_path {
                            paths.insert(0, old.clone());
                        }
                        if acted || (response.double_clicked() && can && !f.conflict) {
                            out.push(Intent::Stage(paths, staged_group));
                        } else if response.clicked() {
                            if can && f.conflict {
                                out.push(Intent::ResolveConflict(f.path.clone()));
                            } else {
                                out.push(Intent::LoadFile(f.path.clone(), staged_group));
                            }
                        }
                        widgets::context_menu(&response, |ui| {
                            if !staged_group {
                                unstaged_file_menu(ui, f, can, out);
                            }
                            ignore_menu(ui, f, can, out);
                            if ui
                                .add_enabled(can && !f.conflict, egui::Button::new(stage_label))
                                .clicked()
                            {
                                out.push(Intent::Stage(vec![f.path.clone()], staged_group));
                                ui.close();
                            }
                            if ui
                                .add_enabled(can && f.worktree != "D", egui::Button::new("Open in editor"))
                                .clicked()
                            {
                                out.push(Intent::External(true, Some(f.path.clone())));
                                ui.close();
                            }
                            let (tool, merge) = if f.conflict {
                                ("Open in merge tool", true)
                            } else {
                                ("Open in diff tool", false)
                            };
                            if ui
                                .add_enabled(can && f.index != "?" && !f.submodule, egui::Button::new(tool))
                                .clicked()
                            {
                                out.push(Intent::Mutate(
                                    if merge { "Open merge tool" } else { "Open diff tool" },
                                    Request::ExternalTool {
                                        repo: tab.info.id.clone(),
                                        merge,
                                        path: f.path.clone(),
                                        staged: staged_group,
                                        oid: None,
                                    },
                                    Then::Refresh,
                                ));
                                ui.close();
                            }
                            ui.separator();
                            if ui
                                .add_enabled(can && !f.conflict, egui::Button::new("Stash this file…"))
                                .clicked()
                            {
                                let mut paths = vec![f.path.clone()];
                                paths.extend(f.old_path.clone());
                                out.push(Intent::StashPaths(paths));
                                ui.close();
                            }
                            if f.index != "?" && crate::git::validate_oid(&tab.status.head).is_ok() {
                                let path = f.old_path.clone().unwrap_or_else(|| f.path.clone());
                                if ui.button("File history…").clicked() {
                                    out.push(power::Load::FileHistory(tab.status.head.clone(), path, 0).intent());
                                    ui.close();
                                }
                            }
                            if f.worktree != "D"
                                && !f.submodule
                                && ui
                                    .add_enabled(tab.info.trusted, egui::Button::new("Blame working copy…"))
                                    .on_disabled_hover_text("Trust this repository to blame uncommitted files")
                                    .clicked()
                            {
                                out.push(power::Load::blame(String::new(), f.path.clone()).intent());
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("Copy path").clicked() {
                                out.push(Intent::Copy(f.path.clone(), "Copied path".into()));
                                ui.close();
                            }
                        });
                    }
                }
            }
        });
    if let Some(key) = toggled {
        toggle(&mut tab.collapsed_dirs, key);
    }
}

/// Folder row in the tree: chevron · folder icon · name · hover stage button.
#[allow(clippy::too_many_arguments)]
fn dir_row(
    ui: &mut Ui,
    t: &Theme,
    width: f32,
    name: &str,
    depth: usize,
    open: bool,
    action: Option<(Icon, &str, bool)>,
    height: f32,
) -> (egui::Response, bool) {
    let (r, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    widgets::row_bg(ui, t, r, &response, false, t.press);
    let painter = ui.painter().clone();
    let cy = r.center().y;
    let mut x = r.left() + 10.0 + depth as f32 * TREE_INDENT;
    icons::paint(
        &painter,
        Rect::from_center_size(pos2(x + 6.0, cy), Vec2::splat(12.0)),
        if open { Icon::ChevDown } else { Icon::ChevRight },
        t.text3,
    );
    x += 16.0;
    icons::paint(
        &painter,
        Rect::from_center_size(pos2(x + 6.0, cy), Vec2::splat(13.0)),
        Icon::Folder,
        t.folder,
    );
    x += 18.0;
    let (acted, right) = match action {
        Some(action) => row_action(ui, t, &painter, r, &response, false, action),
        None => (false, r.right() - 10.0),
    };
    let g = widgets::elided(&painter, name, theme::sans(11.5), t.text2, (right - x).max(20.0));
    painter.galley(pos2(x, cy - g.size().y / 2.0), g, t.text2);
    (response, acted)
}

/// Hover-revealed icon button at a row's right edge; returns (clicked, space left of it).
fn row_action(
    ui: &mut Ui,
    t: &Theme,
    painter: &egui::Painter,
    r: Rect,
    response: &egui::Response,
    selected: bool,
    (icon, tip, enabled): (Icon, &str, bool),
) -> (bool, f32) {
    let compact = compact(ui);
    let size = if compact { 36.0 } else { r.height().min(20.0) };
    let br = Rect::from_center_size(pos2(r.right() - 6.0 - size / 2.0, r.center().y), Vec2::splat(size));
    let show = compact || response.hovered() || selected || ui.rect_contains_pointer(br);
    let b = ui.interact(
        br,
        response.id.with("act"),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    if show {
        if b.hovered() && enabled {
            painter.rect_filled(br, 4, t.press);
        }
        icons::paint(
            painter,
            Rect::from_center_size(br.center(), Vec2::splat(14.0)),
            icon,
            with_alpha(
                if b.hovered() { t.text1 } else { t.text2 },
                if enabled { 1.0 } else { 0.4 },
            ),
        );
    }
    (b.on_hover_text(tip).clicked(), br.left() - 4.0)
}

/// Summary, description and commit button; the description takes the spare height.
#[allow(clippy::too_many_arguments)]
fn commit_composer(
    ui: &mut Ui,
    rect: Rect,
    t: &Theme,
    tab: &mut Tab,
    can: bool,
    can_commit: bool,
    compact: bool,
    out: &mut Vec<Intent>,
) {
    let cx = rect.left() + 10.0;
    let cw = rect.width() - 20.0;
    let mut y = rect.top() + 10.0;
    let subject_rect = Rect::from_min_size(pos2(cx, y), vec2(cw, SUBJECT_H));
    let subject_id = Id::unique(("subject", &tab.info.id));
    let before = (tab.draft.subject.clone(), tab.draft.body.clone());
    let focused = ui.memory(|m| m.has_focus(subject_id));
    let counter = format!("{} / 72", tab.draft.subject.chars().count());
    let counter_w = if focused { 52.0 } else { 0.0 };
    {
        let mut sc = ui.new_child(UiBuilder::new().max_rect(subject_rect));
        sc.add_enabled_ui(can, |ui| {
            widgets::field_at(
                ui,
                t,
                subject_rect,
                subject_id,
                &mut tab.draft.subject,
                "Summary",
                None,
                false,
                theme::sans(if compact { 15.0 } else { 11.5 }),
                counter_w,
                7.0,
            );
        });
    }
    if focused {
        ui.painter().text(
            pos2(subject_rect.right() - 12.0, subject_rect.center().y),
            Align2::RIGHT_CENTER,
            counter,
            theme::sans(10.0),
            if tab.draft.subject.chars().count() > 72 {
                t.del
            } else {
                t.text3
            },
        );
    }
    y += SUBJECT_H + 6.0;
    let body_h = (rect.height() - COMPOSER_CHROME).max(24.0);
    let body_rect = Rect::from_min_size(pos2(cx, y), vec2(cw, body_h));
    widgets::text_area(
        ui,
        t,
        body_rect,
        Id::unique(("body", &tab.info.id)),
        &mut tab.draft.body,
        "Description",
        can,
        theme::sans(if compact { 15.0 } else { 11.5 }),
    );
    if (tab.draft.subject.clone(), tab.draft.body.clone()) != before {
        tab.draft_dirty = Some(std::time::Instant::now());
    }
    y += body_h + 8.0;
    let staged_n = tab.staged_files().count();
    let branch = if tab.status.branch.is_empty() {
        "HEAD"
    } else {
        &tab.status.branch
    };
    let files = |n: usize| format!("{n} file{}", if n == 1 { "" } else { "s" });
    let (label, tip) = if tab.amend {
        let head = &tab.status.head;
        (
            "Amend",
            format!(
                "Amend {} on {branch}{}",
                &head[..7.min(head.len())],
                if staged_n == 0 {
                    String::new()
                } else {
                    format!(", adding {}", files(staged_n))
                }
            ),
        )
    } else if staged_n == 0 {
        ("Commit", "Nothing staged".to_owned())
    } else {
        ("Commit", format!("Commit {} to {branch}", files(staged_n)))
    };
    let kbd = if cfg!(target_os = "macos") {
        "⌘ ↵"
    } else {
        "Ctrl ↵"
    };
    let row_h = 28.0;
    let button = Button::new(label)
        .primary(true)
        .kbd(kbd)
        .height(row_h)
        .enabled(can_commit);
    let button = if !tab.amend && staged_n > 0 {
        button.count(staged_n)
    } else {
        button
    };
    let bw = button.measure(ui).x.max(96.0).min(cw);
    let commit_rect = Rect::from_min_size(pos2(cx + cw - bw, y), vec2(bw, row_h));
    if button
        .show_at(ui, t, commit_rect, Id::unique("commit"))
        .on_hover_text(tip)
        .clicked()
    {
        out.push(Intent::Commit);
    }
    // Amend toggle, left of the commit button.
    let enabled = can && !tab.status.head.is_empty();
    let painter = ui.painter().clone();
    let text = painter.layout_no_wrap(
        "Amend".to_owned(),
        theme::sans(if compact { 15.0 } else { 11.5 }),
        t.text2,
    );
    let box_size = 14.0;
    let cy = y + row_h / 2.0;
    let hit_w = (box_size + 6.0 + text.size().x + 4.0).min((commit_rect.left() - 8.0 - cx).max(0.0));
    let hit = Rect::from_min_size(pos2(cx, y), vec2(hit_w, row_h));
    let response = ui.interact(
        hit,
        Id::unique("amend-toggle"),
        if enabled { Sense::click() } else { Sense::hover() },
    );
    let alpha = if enabled { 1.0 } else { 0.42 };
    let check = Rect::from_min_size(pos2(cx, cy - box_size / 2.0), Vec2::splat(box_size));
    if tab.amend {
        painter.rect_filled(check, 3, with_alpha(t.accent, alpha));
        icons::paint(&painter, check.shrink(1.5), Icon::Check, with_alpha(t.on_accent, alpha));
    } else {
        let hovered = enabled && response.hovered();
        if hovered {
            painter.rect_filled(check, 3, t.hover);
        }
        painter.rect_stroke(
            check,
            3,
            egui::Stroke::new(1.0, with_alpha(if hovered { t.text2 } else { t.text3 }, alpha)),
            egui::StrokeKind::Inside,
        );
    }
    painter.galley(
        pos2(check.right() + 6.0, cy - text.size().y / 2.0),
        text,
        with_alpha(t.text2, alpha),
    );
    if response
        .on_hover_text("Rewrite the latest commit with this message and any staged changes")
        .clicked()
    {
        out.push(Intent::SetAmend(!tab.amend));
    }
}

// ── Bottom pane: terminal / output ───────────────────────────────────

#[allow(clippy::too_many_arguments)]
fn bottom_pane(
    ui: &mut Ui,
    rect: Rect,
    t: &Theme,
    tab: &mut Tab,
    log: &[String],
    show_log: &mut bool,
    out: &mut Vec<Intent>,
    error: &mut Option<crate::model::AppError>,
) {
    let head = Rect::from_min_size(rect.min + vec2(INSET, 0.0), vec2(rect.width() - INSET * 2.0, 38.0));
    let mut hui = ui.new_child(
        UiBuilder::new()
            .max_rect(head)
            .layout(egui::Layout::left_to_right(Align::Center)),
    );
    if let Some(choice) = widgets::segmented(
        &mut hui,
        t,
        Id::unique("bottom-tabs"),
        &["Terminal", "Output"],
        usize::from(*show_log),
    ) {
        *show_log = choice == 1;
    }
    let close = Rect::from_center_size(pos2(head.right() - 14.0, head.center().y), Vec2::splat(28.0));
    if Button::icon(Icon::X)
        .show_at(ui, t, close, Id::unique("bottom-close"))
        .on_hover_text("Close panel")
        .clicked()
    {
        out.push(Intent::ToggleTerminal);
    }
    let ext = Rect::from_center_size(pos2(close.left() - 18.0, head.center().y), Vec2::splat(28.0));
    if Button::icon(Icon::External)
        .enabled(tab.can_write())
        .show_at(ui, t, ext, Id::unique("external-terminal"))
        .on_hover_text("Open external terminal")
        .clicked()
    {
        out.push(Intent::External(false, None));
    }
    let body = Rect::from_min_max(pos2(rect.left() + INSET, head.bottom()), rect.max - vec2(INSET, INSET));
    let mut c = child(ui, body);
    if *show_log {
        c.painter().rect_filled(body, 6, t.sunken);
        let inner = body.shrink(8.0);
        let mut lc = child(&mut c, inner);
        egui::ScrollArea::vertical()
            .id_salt("operation-log")
            .stick_to_bottom(true)
            .auto_shrink([false, false])
            .show(&mut lc, |ui| {
                if log.is_empty() {
                    ui.label(
                        egui::RichText::new("Operations will appear here.")
                            .color(t.text3)
                            .font(theme::mono(10.5)),
                    );
                }
                for line in log {
                    ui.label(egui::RichText::new(line).color(t.text2).font(theme::mono(10.5)));
                }
            });
        return;
    }
    match &mut tab.terminal {
        Some(term) if tab.info.trusted => {
            if let Some(e) = term.show(&mut c, t, Id::unique(("terminal", &tab.info.id))) {
                *error = Some(e);
            }
        }
        _ => diff::centered_note(
            &mut c,
            t,
            if tab.info.trusted {
                "The terminal has exited. Close and reopen the panel to start a new one."
            } else {
                "Trust this repository to open a terminal."
            },
        ),
    }
}

// ── Welcome ──────────────────────────────────────────────────────────

fn welcome(app: &mut App, ui: &mut Ui, shell: Rect, t: &Theme) {
    let col_w = 440.0_f32.min(shell.width() - 32.0);
    let recent_h = if app.recent.is_empty() {
        0.0
    } else {
        40.0 + app.recent.len().min(8) as f32 * 48.0
    };
    let total_h = 64.0 + 24.0 + 60.0 + 16.0 + 44.0 + 32.0 + 36.0 + 34.0 + recent_h;
    let top = (shell.center().y - total_h / 2.0).max(shell.top() + 24.0);
    let cx = shell.center().x;
    let painter = ui.painter().clone();
    let mark = Rect::from_center_size(pos2(cx, top + 32.0), Vec2::splat(64.0));
    t.surface(&painter, mark, 16, 1, t.surface1);
    app.paint_logo(&painter, mark.shrink(10.0));
    let mut y = mark.bottom() + 24.0;
    painter.text(
        pos2(cx, y),
        Align2::CENTER_TOP,
        "A little clarity. A better commit.",
        theme::semibold(22.0),
        t.text1,
    );
    y += 34.0;
    painter.text(
        pos2(cx, y),
        Align2::CENTER_TOP,
        "Your branches, your changes, your next move — a quiet place to work with Git.",
        theme::sans(12.5),
        t.text2,
    );
    y += 40.0;
    let open = Button::new("Open repository")
        .with_icon(Icon::Folder)
        .primary(true)
        .kbd(if cfg!(target_os = "macos") { "⌘ O" } else { "Ctrl O" });
    let clone = Button::new("Clone repository").with_icon(Icon::Clone);
    let (ow, cw) = (open.measure(ui).x + 8.0, clone.measure(ui).x);
    let start = cx - (ow + 8.0 + cw) / 2.0;
    if open
        .width(ow)
        .height(32.0)
        .show_at(
            ui,
            t,
            Rect::from_min_size(pos2(start, y), vec2(ow, 32.0)),
            Id::unique("welcome-open"),
        )
        .clicked()
    {
        app.intents.push(Intent::OpenDialog);
    }
    if clone
        .height(32.0)
        .show_at(
            ui,
            t,
            Rect::from_min_size(pos2(start + ow + 8.0, y), vec2(cw, 32.0)),
            Id::unique("welcome-clone"),
        )
        .clicked()
    {
        app.intents.push(Intent::CloneDialog);
    }
    y += 40.0;
    let init = Button::new("Initialize repository")
        .with_icon(Icon::Plus)
        .enabled(app.busy.is_none());
    let iw = init.measure(ui).x;
    if init
        .height(30.0)
        .show_at(
            ui,
            t,
            Rect::from_min_size(pos2(cx - iw / 2.0, y), vec2(iw, 30.0)),
            Id::unique("welcome-init"),
        )
        .clicked()
    {
        app.intents.push(Intent::Init);
    }
    y += 32.0 + 34.0;
    if !app.recent.is_empty() {
        painter.text(
            pos2(cx - col_w / 2.0 + 12.0, y),
            Align2::LEFT_TOP,
            "Recent",
            theme::medium(10.0),
            t.text3,
        );
        y += 22.0;
        let card = Rect::from_min_size(
            pos2(cx - col_w / 2.0, y),
            vec2(col_w, app.recent.len().min(8) as f32 * 48.0 + 12.0),
        );
        t.surface(&painter, card, 12, 1, t.surface1);
        let mut ry = card.top() + 6.0;
        for path in app.recent.iter().take(8) {
            let r = Rect::from_min_size(pos2(card.left() + 6.0, ry), vec2(card.width() - 12.0, 48.0));
            let response = ui.interact(r, Id::unique(("recent", path)), Sense::click());
            widgets::row_bg(ui, t, r, &response, false, Color32::TRANSPARENT);
            icons::paint(
                &painter,
                Rect::from_min_size(pos2(r.left() + 12.0, r.center().y - 8.0), Vec2::splat(16.0)),
                Icon::Folder,
                t.text2,
            );
            let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
            painter.text(
                pos2(r.left() + 40.0, r.top() + 9.0),
                Align2::LEFT_TOP,
                name,
                theme::medium(11.5),
                t.text1,
            );
            let g = widgets::elided(&painter, path, theme::sans(10.5), t.text3, r.width() - 80.0);
            painter.galley(pos2(r.left() + 40.0, r.top() + 26.0), g, t.text3);
            icons::paint(
                &painter,
                Rect::from_min_size(pos2(r.right() - 26.0, r.center().y - 7.0), Vec2::splat(14.0)),
                Icon::ChevRight,
                t.text3,
            );
            if response.clicked() {
                app.intents.push(Intent::OpenPath(path.clone()));
            }
            ry += 48.0;
        }
    }
}

/// Bottom strip of the welcome screen: the credit and the Git version. With a repository
/// open the credit lives at the foot of the sidebar instead.
fn footer(app: &App, ui: &mut Ui, full: Rect, t: &Theme) {
    if app.active.is_some() || app.restoring.is_some() {
        return;
    }
    let cy = full.bottom() - FOOTER_H / 2.0;
    credit(app, ui, full.left() + GAP + 6.0, cy, t);
    if !app.git_version.is_empty() {
        ui.painter().text(
            pos2(full.right() - GAP - 6.0, cy),
            Align2::RIGHT_CENTER,
            &app.git_version,
            theme::sans(10.5),
            t.text3,
        );
    }
}

/// Open `url` in the default browser. eframe is built without its link support, so egui's
/// `open_url` is a no-op here; hand the URL to the OS instead.
fn open_in_browser(url: &str) {
    use std::process::Command;
    let result = if cfg!(target_os = "windows") {
        Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
    } else if cfg!(target_os = "macos") {
        Command::new("open").arg(url).spawn()
    } else {
        Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(e) = result {
        eprintln!("could not open {url}: {e}");
    }
}

/// "by [logo] VijiTek", a link to vijitek.com, starting at `left` and centred on `cy`.
fn credit(app: &App, ui: &mut Ui, left: f32, cy: f32, t: &Theme) {
    let painter = ui.painter().clone();
    let credit = painter.layout_no_wrap("by".into(), theme::sans(12.0), t.text3);
    let name = painter.layout_no_wrap("VijiTek".into(), theme::medium(12.0), t.text2);
    let logo = Rect::from_min_size(pos2(left + credit.size().x + 6.0, cy - 8.5), Vec2::splat(17.0));
    let link = Rect::from_min_max(
        pos2(logo.left(), cy - 11.0),
        pos2(logo.right() + 6.0 + name.size().x, cy + 11.0),
    );
    let response = ui.interact(link, Id::unique("vijitek-credit"), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, "VijiTek"));
    if response.has_focus() {
        t.focus_outline(&painter, link.expand(2.0), 4);
    }
    if response.on_hover_cursor(CursorIcon::PointingHand).clicked() {
        open_in_browser("https://vijitek.com");
    }
    if let Some(texture) = &app.vijitek_logo {
        painter.image(
            texture.id(),
            logo,
            Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)),
            Color32::WHITE,
        );
    }
    let credit_top = cy - credit.size().y / 2.0;
    let name_top = cy - name.size().y / 2.0;
    painter.galley(pos2(left, credit_top), credit, t.text3);
    painter.galley(pos2(logo.right() + 6.0, name_top), name, t.text2);
}

// ── Progress pill and toast ──────────────────────────────────────────

fn status_pill(app: &mut App, ui: &mut Ui, full: Rect, t: &Theme) {
    let painter = ui
        .ctx()
        .layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::unique("pill")));
    let bottom = full.bottom() - FOOTER_H - 16.0;
    if let Some(busy) = &app.busy {
        let text = if busy.progress.is_empty() {
            format!("{}…", busy.label)
        } else {
            format!("{} · {}", busy.label, busy.progress)
        };
        let g = widgets::elided(
            &painter,
            &text,
            theme::medium(11.5),
            t.text1,
            (full.width() - 122.0).clamp(1.0, 420.0),
        );
        let w = g.size().x + 14.0 + 22.0 + 70.0;
        let r = Rect::from_min_size(pos2(full.center().x - w / 2.0, bottom - 34.0), vec2(w, 34.0));
        t.surface(&painter, r, 10, 2, t.surface2);
        widgets::spinner(
            &painter,
            pos2(r.left() + 20.0, r.center().y),
            5.5,
            t.accent,
            ui.input(|i| i.time),
        );
        painter.galley(pos2(r.left() + 34.0, r.center().y - g.size().y / 2.0), g, t.text1);
        let cr = Rect::from_min_size(pos2(r.right() - 66.0, r.center().y - 11.0), vec2(58.0, 22.0));
        let cancel = busy.cancel.clone();
        let mut c = ui.new_child(
            UiBuilder::new()
                .max_rect(cr)
                .layer_id(egui::LayerId::new(egui::Order::Tooltip, Id::unique("pill"))),
        );
        if Button::new("Cancel")
            .small()
            .width(58.0)
            .show_at(&mut c, t, cr, Id::unique("cancel-op"))
            .clicked()
        {
            cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        return;
    }
    if let Some(toast) = &app.toast {
        let age = toast.at.elapsed().as_secs_f32();
        let appear = (age / 0.18).min(1.0);
        let fade = ((2.6 - age) / 0.25).clamp(0.0, 1.0);
        let alpha = appear.min(fade);
        let g = widgets::elided(
            &painter,
            &toast.text,
            theme::medium(11.5),
            with_alpha(t.text1, alpha),
            (full.width() - 66.0).max(1.0),
        );
        let w = g.size().x + 50.0;
        let offset = (1.0 - appear) * 8.0;
        let r = Rect::from_min_size(pos2(full.center().x - w / 2.0, bottom - 34.0 + offset), vec2(w, 34.0));
        let fill = with_alpha(t.surface2, alpha);
        let cr = egui::CornerRadius::same(10);
        for s in t.shadows(2) {
            let mut s = s;
            s.color = with_alpha(s.color, alpha);
            painter.add(s.as_shape(r, cr));
        }
        painter.rect_filled(r, 10, fill);
        icons::paint(
            &painter,
            Rect::from_min_size(pos2(r.left() + 14.0, r.center().y - 7.0), Vec2::splat(14.0)),
            Icon::Check,
            with_alpha(t.add, alpha),
        );
        painter.galley(pos2(r.left() + 36.0, r.center().y - g.size().y / 2.0), g, t.text1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> FileChange {
        FileChange {
            path: path.into(),
            old_path: None,
            index: " ".into(),
            worktree: "M".into(),
            conflict: false,
            submodule: false,
        }
    }

    fn describe(rows: &[ChangeRow], entries: &[TreeEntry]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                ChangeRow::Dir { key, name, depth, .. } => {
                    format!("{depth}:{name}/ ({})", dir_paths(entries, &key[2..]).len())
                }
                ChangeRow::File(i, depth) => format!("{depth}:{}", entries[*i].0),
            })
            .collect()
    }

    #[test]
    fn change_tree_groups_folders_first_and_compacts_chains() {
        let files: Vec<_> = [
            "README.md",
            "src/ui/views.rs",
            "src/ui/diff.rs",
            "src/lib.rs",
            "docs/a/b/c.md",
        ]
        .into_iter()
        .map(file)
        .collect();
        let files: Vec<TreeEntry> = files.iter().map(|f| (f.path.as_str(), f.old_path.as_deref())).collect();
        let rows = change_rows(&files, true, &|_| true, "u:");
        assert_eq!(
            describe(&rows, &files),
            [
                "0:docs/a/b/ (1)",
                "1:docs/a/b/c.md",
                "0:src/ (3)",
                "1:ui/ (2)",
                "2:src/ui/views.rs",
                "2:src/ui/diff.rs",
                "1:src/lib.rs",
                "0:README.md",
            ]
        );
        let collapsed = |key: &str| key != "u:src";
        let rows = change_rows(&files, true, &collapsed, "u:");
        assert_eq!(
            describe(&rows, &files),
            ["0:docs/a/b/ (1)", "1:docs/a/b/c.md", "0:src/ (3)", "0:README.md"]
        );
        assert_eq!(change_rows(&files, false, &collapsed, "u:").len(), files.len());
    }
}
