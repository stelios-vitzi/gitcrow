//! The file tree behind the local changes lists, a commit's changed files and its full
//! File Tree. Folders come first in natural order, single-child chains share one row,
//! indent guides tie files to their folder, and the folders around the topmost visible row
//! stay pinned while scrolling. The same rows also draw the flat list layout.
use super::{
    icons::{self, Icon},
    logos,
    theme::{self, Theme, with_alpha},
    widgets,
};
use eframe::egui::{
    self, Align2, Color32, EventFilter, FontId, Galley, Id, Key, Modifiers, Painter, Pos2, Rect, Response, Sense,
    Shape, Stroke, Ui, Vec2, pos2, vec2,
};
use std::{
    cmp::Ordering,
    collections::{HashMap, HashSet},
    hash::{DefaultHasher, Hash, Hasher},
    ops::Range,
    sync::Arc,
};

const INDENT: f32 = 13.0;
const PAD: f32 = 8.0;
/// Chevron column, shared by files so their icons line up with sibling folders.
const CHEVRON: f32 = 14.0;
/// Right-hand column that holds the status letter or a closed folder's file count.
const STATUS_W: f32 = 22.0;
const MAX_PINNED: usize = 5;

#[derive(Clone, Debug, Hash)]
pub struct Entry {
    pub path: String,
    pub old_path: Option<String>,
    /// Git status letter, or empty for an unchanged file.
    pub status: String,
    pub additions: Option<u32>,
    pub deletions: Option<u32>,
    /// The row action does not apply (an unresolved conflict).
    pub locked: bool,
}

impl Entry {
    pub fn new(path: &str, status: &str) -> Self {
        Self {
            path: path.into(),
            old_path: None,
            status: status.into(),
            additions: None,
            deletions: None,
            locked: false,
        }
    }
}

/// Kinds of change summarised as dots on a closed folder, most urgent first.
const KINDS: [&str; 5] = ["!", "M", "A", "D", "R"];

fn kind_bit(status: &str) -> u8 {
    match status {
        "" => 0,
        "!" => 1,
        "A" | "U" | "?" => 1 << 2,
        "D" => 1 << 3,
        "R" | "C" => 1 << 4,
        _ => 1 << 1,
    }
}

struct Folder {
    /// Path from the parent row, e.g. `a/b` for a compacted chain.
    label: String,
    files: usize,
    kinds: u8,
    additions: u32,
    deletions: u32,
}

/// One row of the fully expanded tree, in display order.
struct Item {
    /// Unique row key: the path, with a trailing slash for folders.
    key: String,
    depth: usize,
    parent: Option<usize>,
    /// First item after this one's subtree.
    end: usize,
    /// Index into the entries for a file, or the folder's summary.
    kind: Result<usize, Folder>,
}

#[derive(Default)]
struct Built {
    fingerprint: u64,
    entries: Vec<Entry>,
    items: Vec<Item>,
    has_folders: bool,
}

/// What one tree remembers between frames.
#[derive(Default)]
pub struct State {
    /// Folders start closed instead of open.
    closed: bool,
    /// Folders switched away from the default.
    toggled: HashSet<String>,
    built: Built,
    /// Keyboard position: an item key, and its row for when that item disappears.
    cursor: Option<(String, usize)>,
    /// The last move came from the keyboard, so the cursor is outlined.
    keyboard: bool,
    /// Focus was requested by a click, not reached with Tab.
    pointer_focus: bool,
    selected: Option<String>,
    offset: f32,
    height: f32,
    jump: Option<f32>,
}

pub struct View<'a> {
    pub row_height: f32,
    /// Touch layout: actions are always visible.
    pub compact: bool,
    pub selected: Option<&'a str>,
    /// Icon, label and availability of the per-row action.
    pub action: Option<(Icon, &'a str, bool)>,
    /// Surface behind the tree, for the pinned rows.
    pub fill: Color32,
}

/// The row a context menu belongs to.
pub enum Target<'a> {
    File(usize),
    Folder { path: &'a str, files: Vec<usize> },
}

/// Entry indices refer to the list given to [`State::sync`].
#[derive(Debug, PartialEq)]
pub enum Event {
    /// The keyboard moved onto a file.
    Show(usize),
    /// A file was clicked, or Enter pressed on it.
    Open(usize),
    /// Run the row action on these files.
    Act(Vec<usize>),
}

enum Command {
    Toggle(usize),
    /// Open or close every folder in an item range.
    SetOpen(Range<usize>, bool),
}

impl State {
    pub fn closed() -> Self {
        Self {
            closed: true,
            ..Self::default()
        }
    }

    /// Rebuild the rows when `source` (whatever `entries` is derived from) or the layout changed.
    pub fn sync(&mut self, nested: bool, source: impl Hash, entries: impl FnOnce() -> Vec<Entry>) {
        let mut hasher = DefaultHasher::new();
        (nested, source).hash(&mut hasher);
        let fingerprint = hasher.finish();
        if self.built.fingerprint != fingerprint {
            let entries = entries();
            let items = build(&entries, nested);
            self.built = Built {
                fingerprint,
                has_folders: items.iter().any(|i| i.kind.is_err()),
                items,
                entries,
            };
        }
    }

    pub fn is_empty(&self) -> bool {
        self.built.items.is_empty()
    }

    fn is_open(&self, item: usize) -> bool {
        self.closed == self.toggled.contains(&self.built.items[item].key)
    }

    /// Items inside open folders only.
    fn visible(&self) -> Vec<usize> {
        let mut rows = Vec::new();
        let mut i = 0;
        while let Some(item) = self.built.items.get(i) {
            rows.push(i);
            i = if item.kind.is_err() && !self.is_open(i) {
                item.end
            } else {
                i + 1
            };
        }
        rows
    }

    fn apply(&mut self, command: Command) {
        match command {
            Command::Toggle(item) => {
                let key = &self.built.items[item].key;
                if !self.toggled.remove(key) {
                    self.toggled.insert(key.clone());
                }
            }
            Command::SetOpen(range, open) => {
                for item in self.built.items[range].iter().filter(|i| i.kind.is_err()) {
                    if open == self.closed {
                        self.toggled.insert(item.key.clone());
                    } else {
                        self.toggled.remove(&item.key);
                    }
                }
            }
        }
    }

    fn files_in(&self, item: usize) -> Vec<usize> {
        self.built.items[item..self.built.items[item].end]
            .iter()
            .filter_map(|i| i.kind.as_ref().ok().copied())
            .collect()
    }

    /// Row of the keyboard cursor: its item, else the closed folder around it, else the
    /// row it was on before the item disappeared (after staging it, for example).
    fn cursor_row(&self, rows: &[usize]) -> Option<usize> {
        let (key, row) = self.cursor.as_ref()?;
        let items = &self.built.items;
        rows.iter()
            .position(|&i| items[i].key == *key)
            .or_else(|| {
                rows.iter().rposition(|&i| {
                    items[i].kind.is_err() && !self.is_open(i) && key.starts_with(items[i].key.as_str())
                })
            })
            .or_else(|| rows.len().checked_sub(1).map(|last| (*row).min(last)))
    }

    /// Keyboard navigation, as in editors: up/down walk the rows, right opens a folder or
    /// enters it, left closes it or climbs to its parent, Space runs the row action.
    fn navigate(&mut self, ui: &Ui, view: &View) -> Option<Event> {
        const KEYS: [Key; 10] = [
            Key::ArrowUp,
            Key::ArrowDown,
            Key::ArrowLeft,
            Key::ArrowRight,
            Key::Home,
            Key::End,
            Key::PageUp,
            Key::PageDown,
            Key::Enter,
            Key::Space,
        ];
        let key = ui.input_mut(|i| KEYS.into_iter().find(|&key| i.consume_key(Modifiers::NONE, key)))?;
        let rows = self.visible();
        let last = rows.len().checked_sub(1)?;
        self.keyboard = true;
        let Some(at) = self.cursor_row(&rows) else {
            return self.move_to(&rows, 0, view);
        };
        let item = rows[at];
        let page = ((self.height / view.row_height) as usize).saturating_sub(1).max(1);
        let folder = self.built.items[item].kind.is_err();
        let open = folder && self.is_open(item);
        let to = match key {
            Key::ArrowUp => at.saturating_sub(1),
            Key::ArrowDown => (at + 1).min(last),
            Key::Home => 0,
            Key::End => last,
            Key::PageUp => at.saturating_sub(page),
            Key::PageDown => (at + page).min(last),
            Key::ArrowRight if open => (at + 1).min(last),
            Key::ArrowLeft if !open => {
                let parent = self.built.items[item].parent?;
                rows.binary_search(&parent).ok()?
            }
            Key::ArrowRight | Key::ArrowLeft | Key::Enter if folder => {
                self.apply(Command::Toggle(item));
                at
            }
            Key::Enter => return self.built.items[item].kind.as_ref().ok().map(|&e| Event::Open(e)),
            Key::Space => {
                view.action.filter(|action| action.2)?;
                let files = self.files_in(item);
                // Remember the row, so the cursor stays put once these files leave the list.
                self.cursor = Some((self.built.items[item].key.clone(), at));
                let allowed = folder || files.iter().all(|&e| !self.built.entries[e].locked);
                return allowed.then_some(Event::Act(files));
            }
            _ => return None,
        };
        self.move_to(&rows, to, view)
    }

    /// Put the cursor on a row, scroll it into view below the pinned folders, and show files.
    fn move_to(&mut self, rows: &[usize], row: usize, view: &View) -> Option<Event> {
        let item = &self.built.items[*rows.get(row)?];
        let moved = self.cursor.as_ref().is_none_or(|(key, _)| *key != item.key);
        self.cursor = Some((item.key.clone(), row));
        let h = view.row_height;
        let top = row as f32 * h;
        let covered = item.depth.min(pin_limit(self.height, h)) as f32 * h;
        if top - covered < self.offset {
            self.jump = Some((top - covered).max(0.0));
        } else if top + h > self.offset + self.height {
            self.jump = Some(top + h - self.height);
        }
        match item.kind {
            Ok(entry) if moved => Some(Event::Show(entry)),
            _ => None,
        }
    }

    /// Draw the tree in the space left in `ui`. `focus` is the widget behind the rows that
    /// owns the keyboard; `menu` fills the context menu of a row.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        focus: &Response,
        salt: impl Hash + std::fmt::Debug,
        view: &View,
        menu: &mut dyn FnMut(&mut Ui, Target),
    ) -> Option<Event> {
        let mut event = None;
        if self.selected.as_deref() != view.selected {
            self.selected = view.selected.map(str::to_owned);
            if let Some(path) = view.selected {
                let row = self.cursor.as_ref().map_or(0, |c| c.1);
                self.cursor = Some((path.to_owned(), row));
            }
        }
        if focus.gained_focus() {
            self.keyboard = !std::mem::take(&mut self.pointer_focus);
        }
        if focus.clicked_by(egui::PointerButton::Primary) {
            self.focus_by_pointer(focus);
        }
        if focus.has_focus() {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(
                    focus.id,
                    EventFilter {
                        horizontal_arrows: true,
                        vertical_arrows: true,
                        ..Default::default()
                    },
                )
            });
            if !egui::Popup::is_any_open(ui.ctx()) {
                event = self.navigate(ui, view);
            }
        }
        let rows = self.visible();
        let h = view.row_height;
        let cursor = (focus.has_focus() && self.keyboard)
            .then(|| self.cursor_row(&rows))
            .flatten();
        let items = &self.built.items;
        let mut painter = RowPainter {
            id: focus.id,
            t,
            view,
            state: self,
            active: view
                .selected
                .and_then(|path| rows.iter().find(|&&i| items[i].key == path))
                .and_then(|&i| items[i].parent),
            command: None,
            event: None,
            clicked: None,
            jump: None,
        };
        ui.spacing_mut().item_spacing.y = 0.0;
        let mut area = egui::ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]);
        if let Some(offset) = self.jump {
            area = area.vertical_scroll_offset(offset);
        }
        let output = area.show_viewport(ui, |ui, viewport| {
            ui.set_height(rows.len() as f32 * h);
            let origin = ui.max_rect().min;
            let width = ui.max_rect().width();
            let at = |y: f32| Rect::from_min_size(pos2(origin.x, origin.y + y), vec2(width, h));
            let first = (viewport.top() / h).floor().max(0.0) as usize;
            let last = ((viewport.bottom() / h).ceil() as usize).min(rows.len());
            for (row, &item) in rows.iter().enumerate().take(last).skip(first) {
                painter.row(ui, at(row as f32 * h), (item, row), None, cursor == Some(row), menu);
            }
            let pins = pinned(items, &rows, viewport.top(), viewport.height(), h);
            // Deepest first, so a folder being pushed out slides under its parent.
            for (level, pin) in pins.iter().enumerate().rev() {
                let r = at(viewport.top() + pin.y);
                ui.painter().rect_filled(r, 0, view.fill);
                if level + 1 == pins.len() {
                    ui.painter()
                        .hline(r.x_range(), r.bottom(), Stroke::new(1.0, t.hairline));
                }
                painter.row(ui, r, (rows[pin.row], pin.row), Some(pin.y), false, menu);
            }
        });
        let RowPainter {
            command,
            event: row_event,
            clicked,
            jump,
            ..
        } = painter;
        self.offset = output.state.clamped_offset().y;
        self.height = output.inner_rect.height();
        self.jump = jump;
        if let Some(row) = clicked {
            self.focus_by_pointer(focus);
            self.cursor = Some((self.built.items[rows[row]].key.clone(), row));
        }
        if let Some(command) = command {
            self.apply(command);
            ui.ctx().request_repaint();
        }
        row_event.or(event)
    }

    fn focus_by_pointer(&mut self, focus: &Response) {
        self.keyboard = false;
        if !focus.has_focus() {
            self.pointer_focus = true;
            focus.request_focus();
        }
    }
}

/// Pinned folders never take more than about a third of the list.
fn pin_limit(height: f32, row_height: f32) -> usize {
    ((height / row_height / 3.0) as usize).min(MAX_PINNED)
}

#[derive(Debug, PartialEq)]
struct Pin {
    row: usize,
    /// Distance from the top of the viewport; smaller than its slot while pushed out.
    y: f32,
}

/// The open folders around the first row below the pinned stack, outermost first.
fn pinned(items: &[Item], rows: &[usize], offset: f32, height: f32, h: f32) -> Vec<Pin> {
    let mut pins: Vec<Pin> = Vec::new();
    for level in 0..pin_limit(height, h) {
        let slot = level as f32 * h;
        let Some(&item) = rows.get(((offset + slot) / h).floor().max(0.0) as usize) else {
            break;
        };
        // The row itself when it is a folder scrolled partly away, otherwise one around it.
        let mut folder = Some(item);
        while let Some(i) = folder
            && (items[i].depth > level || items[i].kind.is_ok())
        {
            folder = items[i].parent;
        }
        let Some(folder) = folder.filter(|&i| items[i].depth == level) else {
            break;
        };
        let Ok(row) = rows.binary_search(&folder) else { break };
        let end = rows.partition_point(|&i| i < items[folder].end);
        // Closed folders have nothing to head, and unscrolled ones are still in place.
        if end == row + 1 || row as f32 * h >= offset + slot {
            break;
        }
        pins.push(Pin {
            row,
            y: slot.min(end as f32 * h - offset - h),
        });
    }
    pins
}

struct RowPainter<'a> {
    /// Tells the trees on screen apart; they often hold the same folders.
    id: Id,
    t: &'a Theme,
    view: &'a View<'a>,
    state: &'a State,
    /// Folder of the selected file: its indent guide is emphasised.
    active: Option<usize>,
    command: Option<Command>,
    event: Option<Event>,
    clicked: Option<usize>,
    jump: Option<f32>,
}

impl RowPainter<'_> {
    /// Draw `(item, row)`; `pinned` is its distance from the viewport top when pinned there.
    fn row(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        at: (usize, usize),
        pinned: Option<f32>,
        cursor: bool,
        menu: &mut dyn FnMut(&mut Ui, Target),
    ) {
        let (t, view, state) = (self.t, self.view, self.state);
        let it = &state.built.items[at.0];
        // One Tab stop per tree: rows take clicks, the list itself takes the keyboard.
        let id = self.id.with((&it.key, pinned.is_some()));
        let response = ui.interact(r, id, Sense::CLICK);
        let selected = it.kind.is_ok() && view.selected == Some(it.key.as_str());
        widgets::row_bg(ui, t, r, &response, selected, t.accent_tint);
        if cursor {
            ui.painter().rect_stroke(
                r.shrink(0.5),
                6,
                Stroke::new(1.0, t.focus_ring),
                egui::StrokeKind::Inside,
            );
        }
        self.guides(ui.painter(), r, at.0);
        match &it.kind {
            Ok(entry) => self.file(ui, r, &response, at, *entry, selected, menu),
            Err(folder) => self.folder(ui, r, &response, at, folder, pinned, menu),
        }
    }

    /// Vertical guide under each ancestor's chevron.
    fn guides(&self, painter: &Painter, r: Rect, item: usize) {
        let items = &self.state.built.items;
        let mut parent = items[item].parent;
        while let Some(i) = parent {
            let x = r.left() + PAD + items[i].depth as f32 * INDENT + CHEVRON / 2.0 - 1.0;
            let color = if self.active == Some(i) {
                with_alpha(self.t.accent, 0.8)
            } else {
                with_alpha(self.t.text3, 0.25)
            };
            painter.vline(x, r.y_range(), Stroke::new(1.0, color));
            parent = items[i].parent;
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn folder(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        response: &Response,
        (item, row): (usize, usize),
        folder: &Folder,
        pinned: Option<f32>,
        menu: &mut dyn FnMut(&mut Ui, Target),
    ) {
        let (t, view, state) = (self.t, self.view, self.state);
        let items = &state.built.items;
        let it = &items[item];
        let path = it.key.trim_end_matches('/');
        let open = state.is_open(item);
        let painter = ui.painter().clone();
        let cy = r.center().y;
        let mut x = r.left() + PAD + it.depth as f32 * INDENT;
        // A closed folder that hides the selected file keeps a hint of the selection.
        if !open && view.selected.is_some_and(|s| s.starts_with(it.key.as_str())) {
            painter.rect_filled(r, 6, with_alpha(t.accent_tint, 0.5));
        }
        let turn = ui
            .ctx()
            .animate_bool_with_time(self.id.with((&it.key, "open")), open, 0.1);
        chevron(
            &painter,
            pos2(x + CHEVRON / 2.0 - 1.0, cy),
            turn,
            if response.hovered() { t.text1 } else { t.text3 },
        );
        x += CHEVRON;
        icons::paint(
            &painter,
            Rect::from_center_size(pos2(x + 7.0, cy), Vec2::splat(14.0)),
            if open { Icon::FolderOpen } else { Icon::Folder },
            t.folder,
        );
        x += 14.0 + 6.0;
        let (acted, mut right) = self.action(ui, r, response, false, " folder", true);
        if !open {
            // What is inside: how many files to act on, and line counts or a dot per kind of change.
            if view.action.is_some() {
                let g = painter.layout_no_wrap(folder.files.to_string(), theme::sans(10.5), t.text3);
                let half = g.size().x / 2.0;
                let cx = (r.right() - STATUS_W / 2.0 - 1.0).min(r.right() - 5.0 - half);
                right = right.min(cx - half - 4.0);
                painter.galley(pos2(cx - half, cy - g.size().y / 2.0), g, t.text3);
            }
            if folder.additions > 0 || folder.deletions > 0 {
                right = stats(&painter, t, right, cy, Some(folder.additions), Some(folder.deletions));
            } else {
                for (bit, status) in KINDS.iter().enumerate().rev() {
                    if folder.kinds & (1 << bit) != 0 {
                        painter.circle_filled(pos2(right - 4.0, cy), 2.5, widgets::status_color(t, status));
                        right -= 8.0;
                    }
                }
                right -= 4.0;
            }
        }
        chain_label(&painter, t, pos2(x, cy), &folder.label, right - x);

        let count = format!("{} file{}", folder.files, if folder.files == 1 { "" } else { "s" });
        response.widget_info(|| {
            let state = if open { "expanded" } else { "collapsed" };
            egui::WidgetInfo::labeled(egui::Role::TreeItem, true, format!("{path}, folder, {state}, {count}"))
        });
        if acted {
            self.event = Some(Event::Act(state.files_in(item)));
        } else if response.clicked() {
            self.clicked = Some(row);
            self.command = Some(if ui.input(|i| i.modifiers.alt) {
                Command::SetOpen(item..it.end, !open)
            } else {
                Command::Toggle(item)
            });
            // Closing a pinned folder leaves its row where the pointer is.
            if let Some(y) = pinned {
                self.jump = Some((row as f32 * view.row_height - y).max(0.0));
            }
            // The first click of a pair already toggled the folder; this one toggles it
            // back, so a double click only moves the files.
            if response.double_clicked() && view.action.is_some_and(|a| a.2) {
                self.event = Some(Event::Act(state.files_in(item)));
            }
        }
        widgets::context_menu(response, |ui| {
            let files = state.files_in(item);
            menu(ui, Target::Folder { path, files });
            ui.separator();
            let mut set = |ui: &mut Ui, text: &str, range: Range<usize>, open: bool| {
                if ui.button(text).clicked() {
                    self.command = Some(Command::SetOpen(range, open));
                    ui.close();
                }
            };
            if items[item + 1..it.end].iter().any(|i| i.kind.is_err()) {
                set(ui, "Expand with subfolders", item..it.end, true);
                set(ui, "Collapse with subfolders", item..it.end, false);
            }
            set(ui, "Expand all folders", 0..items.len(), true);
            set(ui, "Collapse all folders", 0..items.len(), false);
        });
        response.clone().on_hover_text(format!("{path}\n{count}"));
    }

    #[allow(clippy::too_many_arguments)]
    fn file(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        response: &Response,
        (item, row): (usize, usize),
        index: usize,
        selected: bool,
        menu: &mut dyn FnMut(&mut Ui, Target),
    ) {
        let (t, view, state) = (self.t, self.view, self.state);
        let entry = &state.built.entries[index];
        let nested = state.built.has_folders;
        let painter = ui.painter().clone();
        let cy = r.center().y;
        let mut x = r.left() + PAD + state.built.items[item].depth as f32 * INDENT;
        if nested {
            x += CHEVRON;
        }
        logos::paint_file(
            &painter,
            Rect::from_center_size(pos2(x + 7.0, cy), Vec2::splat(14.0)),
            &entry.path,
            t,
        );
        x += 14.0 + 6.0;
        if !entry.status.is_empty() {
            painter.text(
                pos2(r.right() - STATUS_W / 2.0 - 1.0, cy),
                Align2::CENTER_CENTER,
                &entry.status,
                theme::mono_medium(10.0),
                widgets::status_color(t, &entry.status),
            );
        }
        let (acted, right) = self.action(ui, r, response, selected, "", !entry.locked);
        let right = stats(&painter, t, right, cy, entry.additions, entry.deletions);
        // Git lists an untracked nested repository as `path/`.
        let path = entry.path.trim_end_matches('/');
        let (dir, base) = widgets::split_path(path);
        let deleted = entry.status == "D";
        let color = if deleted { t.text3 } else { t.text1 };
        let used = file_label(&painter, pos2(x, cy), base, color, right - x);
        if deleted {
            painter.hline(x..=x + used, cy + 0.5, Stroke::new(1.0, color));
        }
        let dir_w = right - x - used - 8.0;
        if !nested && !dir.is_empty() && dir_w > 24.0 {
            // Show the end of long directories: the closest folders say the most.
            let g = tail_elided(&painter, dir, theme::sans(10.5), t.text3, dir_w);
            painter.galley(pos2(x + used + 8.0, cy + 0.5 - g.size().y / 2.0), g, t.text3);
        }

        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::TreeItem, true, selected, format!("{path} {}", entry.status))
        });
        let can = view.action.is_some_and(|a| a.2) && !entry.locked;
        if acted || (response.double_clicked() && can) {
            self.event = Some(Event::Act(vec![index]));
        } else if response.clicked() {
            self.clicked = Some(row);
            self.event = Some(Event::Open(index));
        }
        widgets::context_menu(response, |ui| menu(ui, Target::File(index)));
        response.clone().on_hover_text(match &entry.old_path {
            Some(old) => format!("{old} → {path}"),
            None => path.to_owned(),
        });
    }

    /// Hover-revealed action button left of the status column; returns (clicked, space left of it).
    fn action(
        &self,
        ui: &mut Ui,
        r: Rect,
        response: &Response,
        selected: bool,
        noun: &str,
        allowed: bool,
    ) -> (bool, f32) {
        let edge = r.right() - STATUS_W;
        let Some((icon, label, enabled)) = self.view.action else {
            return (false, edge);
        };
        let enabled = enabled && allowed;
        let compact = self.view.compact;
        let size = if compact { 36.0 } else { r.height().min(20.0) };
        let br = Rect::from_center_size(pos2(edge - size / 2.0, r.center().y), Vec2::splat(size));
        if !(compact || response.hovered() || selected || ui.rect_contains_pointer(br)) {
            return (false, edge);
        }
        let sense = if enabled { Sense::CLICK } else { Sense::hover() };
        let b = ui.interact(br, response.id.with("act"), sense);
        if b.hovered() && enabled {
            ui.painter().rect_filled(br, 4, self.t.press);
        }
        icons::paint(
            ui.painter(),
            Rect::from_center_size(br.center(), Vec2::splat(14.0)),
            icon,
            with_alpha(
                if b.hovered() { self.t.text1 } else { self.t.text2 },
                if enabled { 1.0 } else { 0.4 },
            ),
        );
        let clicked = b.on_hover_text(format!("{label}{noun}")).clicked();
        (clicked, br.left() - 4.0)
    }
}

/// A right-pointing chevron turned towards down as `turn` goes from 0 to 1.
fn chevron(painter: &Painter, center: Pos2, turn: f32, color: Color32) {
    let rot = egui::emath::Rot2::from_angle(turn * std::f32::consts::FRAC_PI_2);
    let points = [vec2(-1.5, -3.0), vec2(1.5, 0.0), vec2(-1.5, 3.0)].map(|v| center + rot * v);
    painter.add(Shape::line(points.to_vec(), Stroke::new(1.2, color)));
}

/// `+12 −3`, right-aligned at `right`; returns the space left of it.
fn stats(painter: &Painter, t: &Theme, mut right: f32, cy: f32, add: Option<u32>, del: Option<u32>) -> f32 {
    for (sign, count, color) in [('−', del, t.del), ('+', add, t.add)] {
        if let Some(count) = count.filter(|c| *c > 0) {
            let g = painter.layout_no_wrap(format!("{sign}{count}"), theme::mono(10.0), color);
            right -= g.size().x;
            painter.galley(pos2(right, cy - g.size().y / 2.0), g, color);
            right -= 6.0;
        }
    }
    right
}

/// Folder name; in a compacted chain the parents are faint and give way first.
fn chain_label(painter: &Painter, t: &Theme, left_center: Pos2, label: &str, width: f32) {
    let width = width.max(20.0);
    let (parents, name) = label.split_at(label.rfind('/').map_or(0, |i| i + 1));
    let g = widgets::elided(painter, name, theme::medium(11.5), t.text1, width);
    let mut x = left_center.x;
    let room = width - g.size().x;
    if !parents.is_empty() && room > 16.0 {
        let p = tail_elided(painter, parents, theme::sans(11.5), t.text3, room);
        let w = p.size().x;
        painter.galley(pos2(x, left_center.y - p.size().y / 2.0), p, t.text3);
        x += w;
    }
    painter.galley(pos2(x, left_center.y - g.size().y / 2.0), g, t.text1);
}

/// File name, cut before its extension when too long; returns the width used.
fn file_label(painter: &Painter, left_center: Pos2, name: &str, color: Color32, width: f32) -> f32 {
    let width = width.max(20.0);
    let font = theme::sans(11.5);
    let mut x = left_center.x;
    let mut put = |g: Arc<Galley>| {
        let size = g.size();
        painter.galley(pos2(x, left_center.y - size.y / 2.0), g, color);
        x += size.x;
    };
    let full = painter.layout_no_wrap(name.to_owned(), font.clone(), color);
    if full.size().x <= width {
        put(full);
    } else {
        let extension = name
            .rfind('.')
            .filter(|&i| i > 0 && name.len() - i <= 8)
            .map(|i| painter.layout_no_wrap(name[i..].to_owned(), font.clone(), color))
            .filter(|g| g.size().x < width * 0.5);
        let reserved = extension.as_ref().map_or(0.0, |g| g.size().x);
        put(widgets::elided(painter, name, font, color, width - reserved));
        if let Some(extension) = extension {
            put(extension);
        }
    }
    x - left_center.x
}

/// Text that keeps its end: `…/closest/folder`.
fn tail_elided(painter: &Painter, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    let full = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
    if full.size().x <= width {
        return full;
    }
    // Byte offsets a cut may start at, ending with the empty tail.
    let starts: Vec<usize> = text
        .char_indices()
        .map(|(i, _)| i)
        .skip(1)
        .chain([text.len()])
        .collect();
    let cut = |i: usize| painter.layout_no_wrap(format!("…{}", &text[starts[i]..]), font.clone(), color);
    let (mut low, mut high) = (0, starts.len() - 1);
    while low < high {
        let middle = (low + high) / 2;
        if cut(middle).size().x <= width {
            high = middle;
        } else {
            low = middle + 1;
        }
    }
    cut(low)
}

#[derive(Default)]
struct Node<'a> {
    dirs: HashMap<&'a str, Node<'a>>,
    files: Vec<usize>,
}

fn build(entries: &[Entry], nested: bool) -> Vec<Item> {
    if !nested {
        return entries
            .iter()
            .enumerate()
            .map(|(i, e)| Item {
                key: e.path.clone(),
                depth: 0,
                parent: None,
                end: i + 1,
                kind: Ok(i),
            })
            .collect();
    }
    let mut root = Node::default();
    for (i, entry) in entries.iter().enumerate() {
        let (dir, _) = widgets::split_path(entry.path.trim_end_matches('/'));
        let mut node = &mut root;
        for part in dir.split('/').filter(|p| !p.is_empty()) {
            node = node.dirs.entry(part).or_default();
        }
        node.files.push(i);
    }
    let mut items = Vec::new();
    flatten(&root, "", None, entries, &mut items);
    items
}

/// Folders first, then files; single-child folder chains collapse into one row.
fn flatten(node: &Node, prefix: &str, parent: Option<usize>, entries: &[Entry], items: &mut Vec<Item>) {
    let depth = parent.map_or(0, |p| items[p].depth + 1);
    let mut dirs: Vec<_> = node.dirs.iter().collect();
    dirs.sort_by(|a, b| natural(a.0, b.0));
    for (&name, mut child) in dirs {
        let mut label = name.to_owned();
        while child.files.is_empty()
            && child.dirs.len() == 1
            && let Some((next, inner)) = child.dirs.iter().next()
        {
            label = format!("{label}/{next}");
            child = inner;
        }
        let at = items.len();
        let key = format!("{prefix}{label}/");
        items.push(Item {
            key: key.clone(),
            depth,
            parent,
            end: 0,
            kind: Err(Folder {
                label,
                files: 0,
                kinds: 0,
                additions: 0,
                deletions: 0,
            }),
        });
        flatten(child, &key, Some(at), entries, items);
        let (before, inside) = items.split_at_mut(at + 1);
        let item = &mut before[at];
        item.end = at + 1 + inside.len();
        if let Err(folder) = &mut item.kind {
            for entry in inside.iter().filter_map(|i| i.kind.as_ref().ok()).map(|&i| &entries[i]) {
                folder.files += 1;
                folder.kinds |= kind_bit(&entry.status);
                folder.additions = folder.additions.saturating_add(entry.additions.unwrap_or(0));
                folder.deletions = folder.deletions.saturating_add(entry.deletions.unwrap_or(0));
            }
        }
    }
    let base = |i: usize| widgets::split_path(entries[i].path.trim_end_matches('/')).1;
    let mut files = node.files.clone();
    files.sort_by(|&a, &b| natural(base(a), base(b)));
    for i in files {
        items.push(Item {
            key: entries[i].path.clone(),
            depth,
            parent,
            end: items.len() + 1,
            kind: Ok(i),
        });
    }
}

/// Case-insensitive order with digit runs compared as numbers: `v2` before `v10`.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a, b);
    loop {
        let (Some(p), Some(q)) = (x.chars().next(), y.chars().next()) else {
            // The shorter name first; names equal but for case or zeros by their bytes.
            return x.len().cmp(&y.len()).then_with(|| a.cmp(b));
        };
        let order = if p.is_ascii_digit() && q.is_ascii_digit() {
            let split = |s: &str| s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
            let (m, n) = (split(x), split(y));
            let (u, v) = (x[..m].trim_start_matches('0'), y[..n].trim_start_matches('0'));
            (x, y) = (&x[m..], &y[n..]);
            u.len().cmp(&v.len()).then_with(|| u.cmp(v))
        } else {
            (x, y) = (&x[p.len_utf8()..], &y[q.len_utf8()..]);
            p.to_lowercase().cmp(q.to_lowercase())
        };
        if order != Ordering::Equal {
            return order;
        }
    }
}

/// Keyboard owner for a tree without a background widget of its own.
pub fn focus_target(ui: &Ui, rect: Rect, id: Id) -> Response {
    ui.interact(rect, id, Sense::focusable_noninteractive())
}

#[cfg(test)]
mod tests {
    use super::*;

    const H: f32 = 20.0;

    fn synced(mut state: State, paths: &[&str]) -> State {
        let entries: Vec<Entry> = paths.iter().map(|p| Entry::new(p, "M")).collect();
        state.sync(true, &entries, || entries.clone());
        state
    }

    fn describe(state: &State) -> Vec<String> {
        state
            .visible()
            .into_iter()
            .map(|i| {
                let item = &state.built.items[i];
                match &item.kind {
                    Ok(_) => format!("{}:{}", item.depth, item.key),
                    Err(folder) => format!("{}:{}/ ({})", item.depth, folder.label, folder.files),
                }
            })
            .collect()
    }

    const PATHS: [&str; 5] = [
        "README.md",
        "src/ui/views.rs",
        "src/ui/diff.rs",
        "src/lib.rs",
        "docs/a/b/c.md",
    ];

    #[test]
    fn groups_folders_first_and_compacts_chains() {
        let mut state = synced(State::default(), &PATHS);
        assert_eq!(
            describe(&state),
            [
                "0:docs/a/b/ (1)",
                "1:docs/a/b/c.md",
                "0:src/ (3)",
                "1:ui/ (2)",
                "2:src/ui/diff.rs",
                "2:src/ui/views.rs",
                "1:src/lib.rs",
                "0:README.md",
            ]
        );
        let src = state.built.items.iter().position(|i| i.key == "src/").unwrap();
        let mut inside = state.files_in(src);
        inside.sort_unstable();
        assert_eq!(inside, [1, 2, 3]);
        state.apply(Command::Toggle(src));
        assert_eq!(
            describe(&state),
            ["0:docs/a/b/ (1)", "1:docs/a/b/c.md", "0:src/ (3)", "0:README.md"]
        );
        let entries: Vec<Entry> = PATHS.iter().map(|p| Entry::new(p, "M")).collect();
        state.sync(false, &entries, || entries.clone());
        assert_eq!(describe(&state).len(), PATHS.len());
    }

    #[test]
    fn expands_and_collapses_whole_ranges_from_either_default() {
        for state in [State::default(), State::closed()] {
            let mut state = synced(state, &PATHS);
            let all = 0..state.built.items.len();
            state.apply(Command::SetOpen(all.clone(), false));
            assert_eq!(describe(&state), ["0:docs/a/b/ (1)", "0:src/ (3)", "0:README.md"]);
            state.apply(Command::SetOpen(all.clone(), true));
            assert_eq!(state.visible().len(), all.len());
        }
    }

    #[test]
    fn sorts_names_naturally() {
        let mut names = ["v10", "Zeta", "v2", "alpha", "Beta", "v02", "v", "é"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["alpha", "Beta", "v", "v02", "v2", "v10", "Zeta", "é"]);
    }

    #[test]
    fn pins_the_folders_around_the_top_row_and_pushes_them_out() {
        let state = synced(State::default(), &PATHS);
        let pins = |offset: f32| {
            pinned(&state.built.items, &state.visible(), offset, 10.0 * H, H)
                .into_iter()
                .map(|p| (p.row, p.y))
                .collect::<Vec<_>>()
        };
        assert_eq!(pins(0.0), []);
        // `docs/a/b` is pushed out by `src` coming up behind its only file.
        assert_eq!(pins(0.5 * H), [(0, 0.0)]);
        assert_eq!(pins(1.5 * H), [(0, -0.5 * H)]);
        assert_eq!(pins(2.0 * H), []);
        // Inside `src/ui`, both levels are pinned.
        assert_eq!(pins(3.5 * H), [(2, 0.0), (3, H)]);
        assert_eq!(pins(7.0 * H), []);
    }

    /// Runs the tree headlessly and returns what each pressed key produced.
    fn press(state: &mut State, keys: &[Key]) -> Vec<Option<Event>> {
        let ctx = egui::Context::default();
        ctx.set_fonts(theme::fonts());
        let t = Theme::dark();
        let mut frame = |events: Vec<egui::Event>| {
            let mut result = None;
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300.0, 400.0))),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let rect = ui.max_rect();
                let focus = focus_target(ui, rect, Id::unique("tree"));
                focus.request_focus();
                let view = View {
                    row_height: H,
                    compact: false,
                    selected: None,
                    action: Some((Icon::Plus, "Stage", true)),
                    fill: t.surface1,
                };
                result = state.show(ui, &t, &focus, "tree", &view, &mut |_, _| {});
            });
            output.textures_delta.clear();
            result
        };
        frame(Vec::new());
        keys.iter()
            .map(|&key| {
                frame(vec![egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }])
            })
            .collect()
    }

    #[test]
    fn keyboard_walks_opens_and_acts() {
        let mut state = synced(State::closed(), &PATHS);
        let events = press(
            &mut state,
            &[
                Key::ArrowDown,  // docs/a/b
                Key::ArrowDown,  // src
                Key::ArrowRight, // opens it
                Key::ArrowRight, // src/ui
                Key::ArrowDown,  // src/lib.rs
                Key::Space,
                Key::ArrowLeft, // back to src
                Key::Space,
                Key::ArrowLeft, // closes it
                Key::End,
            ],
        );
        assert_eq!(
            events,
            [
                None,
                None,
                None,
                None,
                Some(Event::Show(3)),
                Some(Event::Act(vec![3])),
                None,
                Some(Event::Act(vec![2, 1, 3])),
                None,
                Some(Event::Show(0)),
            ]
        );
        assert_eq!(describe(&state), ["0:docs/a/b/ (1)", "0:src/ (3)", "0:README.md"]);
    }

    #[test]
    fn cursor_keeps_its_row_when_the_file_leaves_the_list() {
        let mut state = synced(State::default(), &["a", "b", "c"]);
        state.cursor = Some(("b".into(), 1));
        let state = synced(state, &["a", "c"]);
        assert_eq!(state.cursor_row(&state.visible()), Some(1));
        let state = synced(state, &["a"]);
        assert_eq!(state.cursor_row(&state.visible()), Some(0));
    }
}
