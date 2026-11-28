//! Diff and source viewer. Documents are parsed once into compact line records that
//! index into the original text; only rows inside the viewport are laid out and painted.
use super::{
    highlight::{self, Tok},
    theme::{self, Theme, with_alpha},
    widgets::{self, Button},
};
use crate::model::Diff;
use eframe::egui::{self, Align2, Color32, Id, Rect, Sense, Ui, pos2, text::LayoutJob, vec2};

const LINE_H: f32 = 15.0;
const HUNK_H: f32 = 24.0;
const MAX_COLS: usize = 2000;
/// Highlighting is skipped above this size; plain text stays fast for huge files.
const HIGHLIGHT_LIMIT: usize = 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Hunk,
    Ctx,
    Add,
    Del,
    Note,
}

#[derive(Clone, Copy)]
pub struct Line {
    pub kind: Kind,
    pub old: u32,
    pub new: u32,
    start: u32,
    end: u32,
    hunk: u32,
    /// Changed span inside a paired -/+ line (byte offsets relative to the line).
    mark: Option<(u32, u32)>,
    block: bool,
}

#[derive(Clone, Copy)]
struct SplitRow {
    left: Option<u32>,
    right: Option<u32>,
}

pub struct Doc {
    pub path: String,
    text: String,
    lines: Vec<Line>,
    split: Vec<SplitRow>,
    unified_offsets: Vec<f32>,
    split_offsets: Vec<f32>,
    pub additions: u32,
    pub deletions: u32,
    pub binary: bool,
    pub partial: bool,
    pub fingerprint: String,
    pub hunks: u32,
    pub source: bool,
    /// Offer "History of selected lines" (source of a committed file).
    pub line_history: bool,
    /// Both versions of a binary image, shown instead of the binary note.
    pub image: Option<Box<super::images::Pair>>,
    max_cols: usize,
    max_number: u32,
    lang: &'static highlight::Lang,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Unified,
    Split,
}

pub enum Action {
    StageHunk(u32),
    DiscardHunk(u32),
    /// Line-range history for source lines `start..=end` (1-based).
    LineHistory(u32, u32),
}

pub struct HunkActions<'a> {
    pub stage_label: &'a str,
    pub enabled: bool,
    pub discard: bool,
}

impl Doc {
    pub fn from_diff(path: &str, diff: Diff) -> Self {
        let Diff {
            text,
            fingerprint,
            partial,
            binary,
            hunks: _,
        } = diff;
        let mut lines = Vec::new();
        let (mut old, mut new) = (0u32, 0u32);
        let mut hunk = 0u32;
        let mut hunks = 0u32;
        let (mut additions, mut deletions) = (0, 0);
        let mut started = false;
        let mut offset = 0usize;
        for raw in text.split_inclusive('\n') {
            let start = offset;
            offset += raw.len();
            let line = raw.trim_end_matches('\n').trim_end_matches('\r');
            let end = start + line.len();
            if let Some(rest) = line.strip_prefix("@@ ") {
                // @@ -a,b +c,d @@ context
                let mut parts = rest.split_whitespace();
                let parse = |s: Option<&str>| {
                    s.and_then(|s| s[1..].split(',').next())
                        .and_then(|n| n.parse::<u32>().ok())
                        .unwrap_or(0)
                };
                old = parse(parts.next());
                new = parse(parts.next());
                let ctx_start = rest.find(" @@").map(|p| start + 3 + p + 3).unwrap_or(end).min(end);
                hunk = hunks;
                hunks += 1;
                started = true;
                lines.push(Line {
                    kind: Kind::Hunk,
                    old,
                    new,
                    start: ctx_start as u32,
                    end: end as u32,
                    hunk,
                    mark: None,
                    block: false,
                });
                continue;
            }
            if !started {
                continue;
            }
            let (kind, body) = match line.as_bytes().first() {
                Some(b'+') => (Kind::Add, start + 1),
                Some(b'-') => (Kind::Del, start + 1),
                Some(b' ') => (Kind::Ctx, start + 1),
                Some(b'\\') => (Kind::Note, start),
                None => (Kind::Ctx, start),
                _ => continue,
            };
            let (o, n) = match kind {
                Kind::Add => {
                    additions += 1;
                    new += 1;
                    (0, new - 1)
                }
                Kind::Del => {
                    deletions += 1;
                    old += 1;
                    (old - 1, 0)
                }
                Kind::Ctx => {
                    old += 1;
                    new += 1;
                    (old - 1, new - 1)
                }
                _ => (0, 0),
            };
            lines.push(Line {
                kind,
                old: o,
                new: n,
                start: body.min(end) as u32,
                end: end as u32,
                hunk,
                mark: None,
                block: false,
            });
        }
        let mut doc = Self {
            path: path.to_owned(),
            text,
            lines,
            split: Vec::new(),
            unified_offsets: Vec::new(),
            split_offsets: Vec::new(),
            additions,
            deletions,
            binary,
            partial,
            fingerprint,
            hunks,
            source: false,
            line_history: false,
            image: None,
            max_cols: 0,
            max_number: 0,
            lang: highlight::language(path),
        };
        doc.finish();
        doc
    }

    pub fn from_source(path: &str, text: String, binary: bool) -> Self {
        let mut lines = Vec::new();
        let mut offset = 0usize;
        for (i, raw) in text.split_inclusive('\n').enumerate() {
            let start = offset;
            offset += raw.len();
            let line = raw.trim_end_matches('\n').trim_end_matches('\r');
            lines.push(Line {
                kind: Kind::Ctx,
                old: 0,
                new: i as u32 + 1,
                start: start as u32,
                end: (start + line.len()) as u32,
                hunk: 0,
                mark: None,
                block: false,
            });
        }
        let mut doc = Self {
            path: path.to_owned(),
            text,
            lines,
            split: Vec::new(),
            unified_offsets: Vec::new(),
            split_offsets: Vec::new(),
            additions: 0,
            deletions: 0,
            binary,
            partial: false,
            fingerprint: String::new(),
            hunks: 0,
            source: true,
            line_history: false,
            image: None,
            max_cols: 0,
            max_number: 0,
            lang: highlight::language(path),
        };
        doc.finish();
        doc
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    fn line_text(&self, line: &Line) -> &str {
        self.text.get(line.start as usize..line.end as usize).unwrap_or("")
    }

    fn finish(&mut self) {
        if self.text.len() > HIGHLIGHT_LIMIT {
            self.lang = highlight::plain();
        }
        // Block-comment state at each line start, and widest line.
        let mut block = false;
        let mut scratch = Vec::new();
        let mut max_cols = 0;
        let mut max_number = 0;
        for i in 0..self.lines.len() {
            let line = self.lines[i];
            let text = self.line_text(&line);
            let cols = text.chars().count() + text.matches('\t').count() * 3;
            max_cols = max_cols.max(cols);
            max_number = max_number.max(line.old).max(line.new);
            if line.kind == Kind::Hunk {
                block = false;
                continue;
            }
            self.lines[i].block = block;
            let text = self.line_text(&line).to_owned();
            highlight::scan(self.lang, &text, &mut block, &mut scratch);
        }
        self.max_cols = max_cols.min(MAX_COLS);
        self.max_number = max_number;
        self.pair_changes();
        // Split rows: context on both sides; runs of deletions face their additions.
        let mut split = Vec::with_capacity(self.lines.len());
        let mut i = 0;
        while i < self.lines.len() {
            match self.lines[i].kind {
                Kind::Del | Kind::Add => {
                    let dels: Vec<u32> = (i..self.lines.len())
                        .take_while(|&k| self.lines[k].kind == Kind::Del)
                        .map(|k| k as u32)
                        .collect();
                    let after = i + dels.len();
                    let adds: Vec<u32> = (after..self.lines.len())
                        .take_while(|&k| self.lines[k].kind == Kind::Add)
                        .map(|k| k as u32)
                        .collect();
                    for k in 0..dels.len().max(adds.len()) {
                        split.push(SplitRow {
                            left: dels.get(k).copied(),
                            right: adds.get(k).copied(),
                        });
                    }
                    i = after + adds.len();
                }
                _ => {
                    split.push(SplitRow {
                        left: Some(i as u32),
                        right: Some(i as u32),
                    });
                    i += 1;
                }
            }
        }
        self.split = split;
        let height = |l: &Line| if l.kind == Kind::Hunk { HUNK_H } else { LINE_H };
        let mut offsets = Vec::with_capacity(self.lines.len() + 1);
        let mut y = 0.0;
        for line in &self.lines {
            offsets.push(y);
            y += height(line);
        }
        offsets.push(y);
        self.unified_offsets = offsets;
        let mut offsets = Vec::with_capacity(self.split.len() + 1);
        let mut y = 0.0;
        for row in &self.split {
            offsets.push(y);
            y += height(&self.lines[row.left.or(row.right).unwrap_or(0) as usize]);
        }
        offsets.push(y);
        self.split_offsets = offsets;
    }

    /// Word-level emphasis for equal-length runs of removed/added lines: the span
    /// between the common prefix and suffix is marked.
    fn pair_changes(&mut self) {
        let mut i = 0;
        while i < self.lines.len() {
            if self.lines[i].kind != Kind::Del {
                i += 1;
                continue;
            }
            let dels = (i..self.lines.len())
                .take_while(|&k| self.lines[k].kind == Kind::Del)
                .count();
            let adds = (i + dels..self.lines.len())
                .take_while(|&k| self.lines[k].kind == Kind::Add)
                .count();
            if dels == adds {
                for k in 0..dels {
                    let (a, b) = (i + k, i + dels + k);
                    let old = self.line_text(&self.lines[a]);
                    let new = self.line_text(&self.lines[b]);
                    let prefix = old
                        .char_indices()
                        .zip(new.chars())
                        .take_while(|((_, x), y)| x == y)
                        .last()
                        .map_or(0, |((p, c), _)| p + c.len_utf8());
                    let suffix = old[prefix..]
                        .chars()
                        .rev()
                        .zip(new[prefix..].chars().rev())
                        .take_while(|(x, y)| x == y)
                        .map(|(x, _)| x.len_utf8())
                        .sum::<usize>();
                    let old_end = old.len() - suffix;
                    let new_end = new.len() - suffix.min(new.len() - prefix);
                    let meaningful = prefix + suffix > 0;
                    if meaningful && old_end > prefix {
                        self.lines[a].mark = Some((prefix as u32, old_end as u32));
                    }
                    if meaningful && new_end > prefix {
                        self.lines[b].mark = Some((prefix as u32, new_end as u32));
                    }
                }
            }
            i += dels + adds;
        }
    }

    fn job(&self, t: &Theme, line: &Line, scratch: &mut Vec<(usize, usize, Tok)>) -> LayoutJob {
        let text = self.line_text(line);
        let mut job = LayoutJob::default();
        let font = theme::mono(10.5);
        let mut block = line.block;
        highlight::scan(self.lang, text, &mut block, scratch);
        let mark_bg = match line.kind {
            Kind::Add => t.add_mark,
            Kind::Del => t.del_mark,
            _ => Color32::TRANSPARENT,
        };
        let mut cols = 0usize;
        for &(from, to, tok) in scratch.iter() {
            let color = match tok {
                Tok::Plain => t.text1,
                Tok::Keyword => t.syn_kw,
                Tok::Str => t.syn_str,
                Tok::Num => t.syn_num,
                Tok::Comment => t.text3,
                Tok::Var => t.syn_var,
            };
            // Split the token where the change mark starts/ends.
            let mut cuts = vec![from, to];
            if let Some((ms, me)) = line.mark {
                for c in [ms as usize, me as usize] {
                    if c > from && c < to {
                        cuts.push(c);
                    }
                }
            }
            cuts.sort_unstable();
            for w in cuts.windows(2) {
                if cols >= MAX_COLS {
                    break;
                }
                let piece = &text[w[0]..w[1]];
                let mut piece = piece.replace('\t', "    ");
                let n = piece.chars().count();
                if cols + n > MAX_COLS {
                    piece = piece.chars().take(MAX_COLS - cols).collect::<String>() + "…";
                }
                cols += n;
                let marked = line
                    .mark
                    .is_some_and(|(ms, me)| w[0] >= ms as usize && w[1] <= me as usize);
                let mut format = egui::TextFormat::simple(font.clone(), color);
                if tok == Tok::Comment {
                    format.italics = true;
                }
                if marked {
                    format.background = mark_bg;
                }
                job.append(&piece, 0.0, format);
            }
        }
        job.wrap.max_width = f32::INFINITY;
        job
    }

    /// Render the document and return the selected hunk action.
    pub fn show(
        &self,
        ui: &mut Ui,
        t: &Theme,
        id: Id,
        layout: Layout,
        actions: Option<HunkActions<'_>>,
    ) -> Option<Action> {
        if let Some(pair) = &self.image {
            super::images::show(ui, t, pair);
            return None;
        }
        if self.binary {
            centered_note(ui, t, "Binary file — not shown");
            return None;
        }
        if self.lines.is_empty() {
            centered_note(
                ui,
                t,
                if self.source {
                    "Empty file"
                } else {
                    "No textual changes"
                },
            );
            return None;
        }
        let split = layout == Layout::Split && !self.source;
        let cw = ui
            .painter()
            .layout_no_wrap("0".into(), theme::mono(10.5), Color32::WHITE)
            .size()
            .x;
        let digits = self.max_number.max(1).to_string().len() as f32;
        let num_w = (digits * cw + 16.0).max(36.0);
        let gutter = if self.source {
            num_w + 8.0
        } else if split {
            num_w + 16.0
        } else {
            num_w * 2.0 + 16.0
        };
        let text_w = self.max_cols as f32 * cw + 24.0;
        let offsets = if split {
            &self.split_offsets
        } else {
            &self.unified_offsets
        };
        let rows = offsets.len() - 1;
        let total_h = offsets[rows] + 8.0;
        let mut action = None;
        let mut scratch = Vec::new();
        egui::ScrollArea::both()
            .id_salt(id)
            .auto_shrink([false, false])
            .show_viewport(ui, |ui, viewport| {
                let avail = ui.available_width();
                let content_w = if split {
                    ((gutter + text_w) * 2.0).max(avail)
                } else {
                    (gutter + text_w).max(avail)
                };
                let (rect, response) = ui.allocate_exact_size(vec2(content_w, total_h), Sense::click());
                let origin = rect.min;
                let painter = ui.painter_at(rect);
                let first = offsets.partition_point(|&y| y + HUNK_H < viewport.min.y);
                let mut hovered_line = None;
                // Source lines picked in the number gutter, for line-range history.
                let sel_id = id.with("selection");
                let selection: Option<(u32, u32)> = if self.line_history {
                    ui.data(|d| d.get_temp(sel_id))
                } else {
                    None
                };
                for row in first..rows {
                    let top = offsets[row];
                    if top > viewport.max.y {
                        break;
                    }
                    let y = origin.y + top;
                    let h = offsets[row + 1] - top;
                    let row_rect = Rect::from_min_size(pos2(origin.x, y), vec2(content_w, h));
                    if response.hovered()
                        && ui
                            .input(|i| i.pointer.hover_pos())
                            .is_some_and(|p| row_rect.contains(p))
                    {
                        hovered_line = Some(row);
                    }
                    let (left, right) = if split {
                        (self.split[row].left, self.split[row].right)
                    } else {
                        (Some(row as u32), None)
                    };
                    let any = left.or(right).map(|i| self.lines[i as usize]);
                    if let Some(line) = any
                        && line.kind == Kind::Hunk
                    {
                        let header = format!("@@ −{} +{} @@ ", line.old, line.new);
                        let ctx = self.line_text(&line);
                        let tx = origin.x + gutter;
                        let g = painter.layout_no_wrap(header, theme::mono(10.5), t.text3);
                        let hw = g.size().x;
                        painter.galley(pos2(tx, y + (h - g.size().y) / 2.0), g, t.text3);
                        painter.text(
                            pos2(tx + hw, y + h / 2.0),
                            Align2::LEFT_CENTER,
                            ctx,
                            theme::mono(10.5),
                            t.text3,
                        );
                        continue;
                    }
                    let half = content_w / 2.0;
                    let sides: [(Option<u32>, f32, f32); 2] = if split {
                        [(left, origin.x, half), (right, origin.x + half, half)]
                    } else {
                        [(left, origin.x, content_w), (None, 0.0, 0.0)]
                    };
                    for (side, (index, x0, width)) in sides.into_iter().enumerate() {
                        let Some(index) = index else {
                            if split && side == 1 || split && side == 0 {
                                // Empty side of an unbalanced change: faint filler.
                                painter.rect_filled(
                                    Rect::from_min_size(pos2(x0, y), vec2(width, h)),
                                    0.0,
                                    with_alpha(t.hover, 0.6),
                                );
                            }
                            continue;
                        };
                        let line = self.lines[index as usize];
                        let bg = match line.kind {
                            Kind::Add => t.add_bg,
                            Kind::Del => t.del_bg,
                            _ => Color32::TRANSPARENT,
                        };
                        let band = Rect::from_min_size(pos2(x0, y), vec2(width, h));
                        let bg = match selection {
                            Some((a, b)) if self.source && (a..=b).contains(&line.new) => t.accent_tint,
                            _ => bg,
                        };
                        if bg.a() > 0 {
                            painter.rect_filled(band, 0.0, bg);
                        }
                        let num_color = with_alpha(t.text3, 0.8);
                        let number = |n: u32| if n == 0 { String::new() } else { n.to_string() };
                        let mut x = x0;
                        let put_number = |n: u32, x: f32| {
                            painter.text(
                                pos2(x + num_w - 6.0, y + h / 2.0),
                                Align2::RIGHT_CENTER,
                                number(n),
                                theme::mono(10.5),
                                num_color,
                            );
                        };
                        if self.source {
                            put_number(line.new, x);
                            x += num_w + 8.0;
                        } else {
                            if split {
                                put_number(if side == 0 { line.old } else { line.new }, x);
                                x += num_w;
                            } else {
                                put_number(line.old, x);
                                put_number(line.new, x + num_w);
                                x += num_w * 2.0;
                            }
                            let (sign, color) = match line.kind {
                                Kind::Add => ("+", t.add),
                                Kind::Del => ("−", t.del),
                                _ => ("", t.text3),
                            };
                            painter.text(
                                pos2(x + 8.0, y + h / 2.0),
                                Align2::CENTER_CENTER,
                                sign,
                                theme::mono(10.5),
                                color,
                            );
                            x += 16.0;
                        }
                        if line.kind == Kind::Note {
                            painter.text(
                                pos2(x, y + h / 2.0),
                                Align2::LEFT_CENTER,
                                self.line_text(&line),
                                theme::mono(10.5),
                                t.text3,
                            );
                            continue;
                        }
                        let galley = painter.layout_job(self.job(t, &line, &mut scratch));
                        let clip = Rect::from_min_max(pos2(x, y), pos2(x0 + width, y + h));
                        painter.with_clip_rect(clip.intersect(painter.clip_rect())).galley(
                            pos2(x, y + (h - galley.size().y) / 2.0),
                            galley,
                            t.text1,
                        );
                    }
                }
                // Hunk actions appear only while the pointer is over a hunk: the whole
                // hunk is outlined and its buttons float at the top-right corner.
                if let Some(actions) = &actions
                    && let Some(pointer) = ui.input(|i| i.pointer.hover_pos())
                    && ui.rect_contains_pointer(rect)
                {
                    let row_hunk = |r: usize| {
                        let index = if split {
                            self.split[r].left.or(self.split[r].right).unwrap_or(0)
                        } else {
                            r as u32
                        };
                        self.lines[index as usize].hunk
                    };
                    let rel = pointer.y - origin.y;
                    let row = offsets.partition_point(|&y| y <= rel).saturating_sub(1).min(rows - 1);
                    let hunk = row_hunk(row);
                    // Rows are ordered by hunk, so its extent is two binary searches.
                    let lower = |pred: &dyn Fn(usize) -> bool| {
                        let (mut lo, mut hi) = (0, rows);
                        while lo < hi {
                            let mid = (lo + hi) / 2;
                            if pred(mid) {
                                lo = mid + 1;
                            } else {
                                hi = mid;
                            }
                        }
                        lo
                    };
                    let start = lower(&|r| row_hunk(r) < hunk);
                    let end = lower(&|r| row_hunk(r) <= hunk);
                    let left = origin.x + viewport.min.x;
                    let right = origin.x + viewport.max.x;
                    let area = Rect::from_min_max(
                        pos2(left + 1.0, origin.y + offsets[start]),
                        pos2(right - 1.0, origin.y + offsets[end]),
                    );
                    painter.rect(
                        area,
                        4.0,
                        with_alpha(t.accent_tint, 0.35),
                        egui::Stroke::new(1.0, with_alpha(t.accent, 0.55)),
                        egui::StrokeKind::Inside,
                    );
                    // Keep the buttons visible when the hunk's top has scrolled away.
                    let top = area.top().max(origin.y + viewport.min.y) + 4.0;
                    let mut x = right - 8.0;
                    for (label, discard) in [(actions.stage_label, false), ("Discard hunk", true)] {
                        if discard && !actions.discard {
                            continue;
                        }
                        let btn = Button::new(label).small().enabled(actions.enabled).color(t.on_accent);
                        let size = btn.measure(ui);
                        let r = Rect::from_min_size(pos2(x - size.x, top), size);
                        x = r.left() - 6.0;
                        painter.rect(
                            r,
                            4.0,
                            with_alpha(t.accent, 0.82),
                            egui::Stroke::new(1.0, t.accent_hover),
                            egui::StrokeKind::Inside,
                        );
                        if btn.show_at(ui, t, r, id.with(("hunk", hunk, discard))).clicked() {
                            action = Some(if discard {
                                Action::DiscardHunk(hunk)
                            } else {
                                Action::StageHunk(hunk)
                            });
                        }
                    }
                }
                if response.secondary_clicked()
                    && let Some(row) = hovered_line
                {
                    ui.data_mut(|d| d.insert_temp(id.with("menu"), row));
                }
                // Click a line number to select it, Shift-click to extend the range.
                if self.line_history
                    && response.clicked()
                    && let Some(row) = hovered_line
                    && let Some(pos) = response.interact_pointer_pos()
                    && pos.x < origin.x + gutter
                {
                    let n = self.lines[row].new;
                    let shift = ui.input(|i| i.modifiers.shift);
                    let next = match selection {
                        Some((a, b)) if shift => Some((a.min(n), b.max(n))),
                        Some((a, b)) if a == n && b == n => None,
                        _ => Some((n, n)),
                    };
                    ui.data_mut(|d| match next {
                        Some(range) => {
                            d.insert_temp(sel_id, range);
                        }
                        None => d.remove::<(u32, u32)>(sel_id),
                    });
                }
                if self.line_history
                    && response.hovered()
                    && ui
                        .input(|i| i.pointer.hover_pos())
                        .is_some_and(|p| p.x < origin.x + gutter)
                {
                    response.clone().on_hover_text_at_pointer(
                        "Click line numbers to select lines (Shift extends), then right-click for their history",
                    );
                }
                widgets::context_menu(&response, |ui| {
                    let row: Option<usize> = ui.data(|d| d.get_temp(id.with("menu")));
                    let line = row.and_then(|row| {
                        let index = if split {
                            self.split[row].right.or(self.split[row].left)
                        } else {
                            Some(row as u32)
                        };
                        index.map(|i| self.lines[i as usize])
                    });
                    if let Some(line) = line
                        && ui.button("Copy line").clicked()
                    {
                        ui.ctx().copy_text(self.line_text(&line).to_owned());
                        ui.close();
                    }
                    if self.line_history
                        && let Some(line) = line
                    {
                        let (start, end) = match selection {
                            Some((a, b)) if (a..=b).contains(&line.new) => (a, b),
                            _ => (line.new, line.new),
                        };
                        let label = if start == end {
                            "History of this line…".to_owned()
                        } else {
                            format!("History of lines {start}–{end}…")
                        };
                        if ui.button(label).clicked() {
                            action = Some(Action::LineHistory(start, end));
                            ui.close();
                        }
                    }
                    if ui.button("Copy path").clicked() {
                        ui.ctx().copy_text(self.path.clone());
                        ui.close();
                    }
                });
            });
        action
    }
}

pub fn centered_note(ui: &mut Ui, t: &Theme, text: &str) {
    let rect = ui.available_rect_before_wrap();
    ui.painter()
        .text(rect.center(), Align2::CENTER_CENTER, text, theme::sans(11.5), t.text3);
    ui.allocate_rect(rect, Sense::hover());
}

#[cfg(test)]
mod tests {
    use super::*;
    fn diff(text: &str) -> Diff {
        crate::git::parse_diff(text.into())
    }
    #[test]
    fn parses_numbers_counts_and_split_pairs() {
        let doc = Doc::from_diff(
            "a.css",
            diff(
                "diff --git a/a.css b/a.css\nindex 1..2 100644\n--- a/a.css\n+++ b/a.css\n@@ -10,4 +10,4 @@ .panel {\n   display: flex;\n-  border: 1px solid red;\n+  border: 2px solid red;\n   gap: 0;\n\\ No newline at end of file\n",
            ),
        );
        assert_eq!((doc.additions, doc.deletions, doc.hunks), (1, 1, 1));
        let ctx = doc.lines[1];
        assert_eq!((ctx.old, ctx.new), (10, 10));
        let del = doc.lines[2];
        assert_eq!((del.old, del.new), (11, 0));
        assert_eq!(doc.lines[3].new, 11);
        // "1px" vs "2px": the mark covers just the differing character.
        assert_eq!(del.mark, Some((10, 11)));
        // hunk, ctx, paired -/+, ctx, note
        assert_eq!(doc.split.len(), 5);
        assert_eq!(doc.lines.last().unwrap().kind as u8, Kind::Note as u8);
    }
    #[test]
    fn source_numbers_every_line() {
        let doc = Doc::from_source("a.rs", "fn a() {}\r\nlet b = 1;\n".into(), false);
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.line_text(&doc.lines[0]), "fn a() {}");
        assert_eq!(doc.lines[1].new, 2);
    }
}
