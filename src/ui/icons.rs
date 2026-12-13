//! The mockup's single-weight icon set (24-unit viewBox, 1.6 stroke), drawn as vectors.
//! A minimal SVG path parser (M L H V C A Z, absolute and relative) keeps this dependency-free.
use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2, vec2};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Branch,
    History,
    Changes,
    Search,
    Fetch,
    Down,
    Up,
    Terminal,
    Settings,
    Plus,
    Minus,
    X,
    ChevDown,
    ChevRight,
    Sun,
    Moon,
    Tag,
    Copy,
    Check,
    More,
    Folder,
    FolderOpen,
    Clone,
    Sidebar,
    Checkout,
    WinMin,
    WinMax,
    WinRestore,
    External,
    Shield,
    Alert,
    Code,
    Filter,
    Cloud,
}

enum P {
    Path(&'static str),
    Circle(f32, f32, f32),
    Dot(f32, f32, f32),
    Rect(f32, f32, f32, f32),
}

fn parts(icon: Icon) -> &'static [P] {
    use P::*;
    match icon {
        Icon::Branch => &[
            Circle(6.0, 5.5, 2.5),
            Circle(6.0, 18.5, 2.5),
            Circle(18.0, 7.0, 2.5),
            Path("M6 8v8M18 9.5c0 4.5-4 5-9.5 7"),
        ],
        Icon::History => &[
            Path("M3.5 12a8.5 8.5 0 1 0 2.6-6.1L3.5 8.5"),
            Path("M3.5 3.5v5h5M12 7.5V12l3 2"),
        ],
        Icon::Changes => &[
            Path("M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8z"),
            Path("M14 3v5h5M12 10.5v5M9.5 13h5M9.5 18h5"),
        ],
        Icon::Search => &[Circle(11.0, 11.0, 6.5), Path("m20 20-4.2-4.2")],
        Icon::Fetch => &[
            Path("M20 12a8 8 0 0 1-14.3 4.9M4 12a8 8 0 0 1 14.3-4.9"),
            Path("M18.5 3v4.5H14M5.5 21v-4.5H10"),
        ],
        Icon::Down => &[Path("M12 4.5v15M18 13.5l-6 6-6-6")],
        Icon::Up => &[Path("M12 19.5v-15M6 10.5l6-6 6 6")],
        Icon::Terminal => &[Path("m5 7 5 5-5 5M12.5 18H19")],
        Icon::Settings => &[
            Path("M4 7h9M17 7h3M4 17h3M11 17h9"),
            Circle(15.0, 7.0, 2.0),
            Circle(9.0, 17.0, 2.0),
        ],
        Icon::Plus => &[Path("M12 5v14M5 12h14")],
        Icon::Minus => &[Path("M5 12h14")],
        Icon::X => &[Path("m6 6 12 12M18 6 6 18")],
        Icon::ChevDown => &[Path("m6.5 9.5 5.5 5.5 5.5-5.5")],
        Icon::ChevRight => &[Path("m9.5 6.5 5.5 5.5-5.5 5.5")],
        Icon::Sun => &[
            Circle(12.0, 12.0, 4.0),
            Path("M12 2.5v2M12 19.5v2M4.6 4.6 6 6M18 18l1.4 1.4M2.5 12h2M19.5 12h2M4.6 19.4 6 18M18 6l1.4-1.4"),
        ],
        Icon::Moon => &[Path("M19.5 14.5A8 8 0 0 1 9.5 4.5a8 8 0 1 0 10 10z")],
        Icon::Tag => &[
            Path("M3.5 12.2V4.5a1 1 0 0 1 1-1h7.7l8.3 8.3a1.5 1.5 0 0 1 0 2.1l-6.6 6.6a1.5 1.5 0 0 1-2.1 0z"),
            Circle(8.0, 8.0, 1.3),
        ],
        Icon::Copy => &[
            Path(
                "M11 8.5h7a2.5 2.5 0 0 1 2.5 2.5v7a2.5 2.5 0 0 1-2.5 2.5h-7a2.5 2.5 0 0 1-2.5-2.5v-7A2.5 2.5 0 0 1 11 8.5z",
            ),
            Path("M15.5 5V4.5a1.5 1.5 0 0 0-1.5-1.5H5a1.5 1.5 0 0 0-1.5 1.5V14A1.5 1.5 0 0 0 5 15.5h.5"),
        ],
        Icon::Check => &[Path("m5 12.5 4.5 4.5L19 7.5")],
        Icon::More => &[Dot(5.5, 12.0, 1.3), Dot(12.0, 12.0, 1.3), Dot(18.5, 12.0, 1.3)],
        Icon::Folder | Icon::FolderOpen => &[Path(
            "M3.5 7.5a2 2 0 0 1 2-2h3.8l2 2h7.2a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z",
        )],
        Icon::Clone => &[Path(
            "M12 3.5v11M7.5 10l4.5 4.5 4.5-4.5M4.5 15.5v3a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-3",
        )],
        Icon::Sidebar => &[
            Path(
                "M6 4.5h12a2.5 2.5 0 0 1 2.5 2.5v10a2.5 2.5 0 0 1-2.5 2.5H6A2.5 2.5 0 0 1 3.5 17V7A2.5 2.5 0 0 1 6 4.5z",
            ),
            Path("M9.5 4.5v15"),
        ],
        Icon::Checkout => &[Path("M5 12h12M12 6l6 6-6 6")],
        Icon::WinMin => &[Path("M6 12h12")],
        Icon::WinMax => &[Rect(6.5, 6.5, 11.0, 11.0)],
        Icon::WinRestore => &[Rect(6.0, 8.5, 9.5, 9.5), Path("M8.5 6h9.5v9.5")],
        Icon::External => &[Path(
            "M14 4.5h5.5V10M19.5 4.5 11 13M17 13.5v4a2 2 0 0 1-2 2H6.5a2 2 0 0 1-2-2V9a2 2 0 0 1 2-2h4",
        )],
        Icon::Shield => &[
            Path("M12 3.5 5 6v5.5c0 4.2 2.9 7.6 7 9 4.1-1.4 7-4.8 7-9V6z"),
            Path("m9 12 2.2 2.2L15.5 10"),
        ],
        Icon::Alert => &[
            Path("M10.3 4.6 3.4 17a2 2 0 0 0 1.7 3h13.8a2 2 0 0 0 1.7-3L13.7 4.6a2 2 0 0 0-3.4 0z"),
            Path("M12 9.5v4"),
            Dot(12.0, 16.8, 1.0),
        ],
        Icon::Code => &[Path("m8.5 7-5 5 5 5M15.5 7l5 5-5 5")],
        Icon::Filter => &[Path("M4 5h16l-6 7.5V18l-4 2v-7.5z")],
        Icon::Cloud => &[Path("M17.5 19H8a6 6 0 1 1 5.7-8h3.8a4 4 0 0 1 0 8z")],
    }
}

/// Paint `icon` centred in `rect` (the icon box is the rect's shorter side).
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, color: Color32) {
    let size = rect.width().min(rect.height());
    let scale = size / 24.0;
    let origin = rect.center() - vec2(size, size) / 2.0;
    let map = |x: f32, y: f32| pos2(origin.x + x * scale, origin.y + y * scale);
    let stroke = Stroke::new((1.6 * scale).max(1.0), color);
    if matches!(icon, Icon::Folder) {
        // Solid folder: a tab and a body, overlapping so they read as one silhouette.
        let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(map(x0, y0), map(x1, y1));
        painter.rect_filled(rect(2.5, 4.5, 11.0, 10.0), 1.8 * scale, color);
        painter.rect_filled(rect(2.5, 7.0, 21.5, 19.5), 2.2 * scale, color);
        return;
    }
    if matches!(icon, Icon::FolderOpen) {
        // The same silhouette, dimmed, behind a front flap leaning out.
        let rect = |x0: f32, y0: f32, x1: f32, y1: f32| Rect::from_min_max(map(x0, y0), map(x1, y1));
        let back = super::theme::with_alpha(color, 0.5);
        painter.rect_filled(rect(2.5, 4.5, 10.5, 7.0), 1.0 * scale, back);
        painter.rect_filled(rect(2.5, 7.0, 19.5, 19.5), 1.0 * scale, back);
        let flap = [(6.5, 10.5), (23.5, 10.5), (20.0, 19.5), (2.5, 19.5)].map(|(x, y)| map(x, y));
        painter.add(Shape::convex_polygon(flap.to_vec(), color, Stroke::NONE));
        return;
    }
    for part in parts(icon) {
        match *part {
            P::Circle(x, y, r) => {
                painter.circle_stroke(map(x, y), r * scale, stroke);
            }
            P::Dot(x, y, r) => {
                painter.circle_filled(map(x, y), r * scale, color);
            }
            P::Rect(x, y, w, h) => {
                painter.rect_stroke(
                    Rect::from_min_max(map(x, y), map(x + w, y + h)),
                    1.5 * scale,
                    stroke,
                    eframe::egui::StrokeKind::Middle,
                );
            }
            P::Path(d) => {
                for (points, closed) in flatten(d) {
                    let points: Vec<Pos2> = points.into_iter().map(|p| map(p.x, p.y)).collect();
                    if points.len() < 2 {
                        continue;
                    }
                    painter.add(if closed {
                        Shape::closed_line(points, stroke)
                    } else {
                        Shape::line(points, stroke)
                    });
                }
            }
        }
    }
}

/// Parse an SVG path and flatten curves into polylines (in viewBox units).
fn flatten(d: &str) -> Vec<(Vec<Pos2>, bool)> {
    let mut tokens = Tokens { s: d.as_bytes(), i: 0 };
    let mut out: Vec<(Vec<Pos2>, bool)> = Vec::new();
    let mut current: Vec<Pos2> = Vec::new();
    let mut pen = pos2(0.0, 0.0);
    let mut start = pen;
    let mut command = b'M';
    while let Some(next) = tokens.command_or_number() {
        if let Tok::Cmd(c) = next {
            command = c;
            if matches!(c, b'Z' | b'z') {
                if !current.is_empty() {
                    out.push((std::mem::take(&mut current), true));
                }
                pen = start;
                continue;
            }
        } else {
            tokens.unread();
        }
        let rel = command.is_ascii_lowercase();
        let base = if rel { pen } else { pos2(0.0, 0.0) };
        match command.to_ascii_uppercase() {
            b'M' => {
                let p = base + tokens.vec2();
                if !current.is_empty() {
                    out.push((std::mem::take(&mut current), false));
                }
                current.push(p);
                pen = p;
                start = p;
                // Subsequent pairs after M are implicit L.
                command = if rel { b'l' } else { b'L' };
            }
            b'L' => {
                let p = base + tokens.vec2();
                current.push(p);
                pen = p;
            }
            b'H' => {
                let x = tokens.number();
                pen = pos2(if rel { pen.x + x } else { x }, pen.y);
                current.push(pen);
            }
            b'V' => {
                let y = tokens.number();
                pen = pos2(pen.x, if rel { pen.y + y } else { y });
                current.push(pen);
            }
            b'C' => {
                let c1 = base + tokens.vec2();
                let c2 = base + tokens.vec2();
                let p = base + tokens.vec2();
                cubic(&mut current, pen, c1, c2, p);
                pen = p;
            }
            b'A' => {
                let (rx, ry) = (tokens.number(), tokens.number());
                let rotation = tokens.number();
                let large = tokens.number() != 0.0;
                let sweep = tokens.number() != 0.0;
                let p = base + tokens.vec2();
                arc(&mut current, pen, rx, ry, rotation, large, sweep, p);
                pen = p;
            }
            _ => break,
        }
        if current.is_empty() {
            current.push(pen);
        }
    }
    if !current.is_empty() {
        out.push((current, false));
    }
    out
}

fn cubic(out: &mut Vec<Pos2>, p0: Pos2, c1: Pos2, c2: Pos2, p3: Pos2) {
    if out.is_empty() {
        out.push(p0);
    }
    const STEPS: usize = 10;
    for i in 1..=STEPS {
        let t = i as f32 / STEPS as f32;
        let u = 1.0 - t;
        let p = p0.to_vec2() * (u * u * u)
            + c1.to_vec2() * (3.0 * u * u * t)
            + c2.to_vec2() * (3.0 * u * t * t)
            + p3.to_vec2() * (t * t * t);
        out.push(p.to_pos2());
    }
}

/// SVG endpoint arc → centre parameterisation → polyline (SVG spec F.6.5).
#[allow(clippy::too_many_arguments)]
fn arc(out: &mut Vec<Pos2>, p0: Pos2, rx: f32, ry: f32, rot: f32, large: bool, sweep: bool, p1: Pos2) {
    if out.is_empty() {
        out.push(p0);
    }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0.0 || ry == 0.0 || p0 == p1 {
        out.push(p1);
        return;
    }
    let (sin, cos) = rot.to_radians().sin_cos();
    let dx = (p0.x - p1.x) / 2.0;
    let dy = (p0.y - p1.y) / 2.0;
    let x1 = cos * dx + sin * dy;
    let y1 = -sin * dx + cos * dy;
    let lambda = (x1 * x1) / (rx * rx) + (y1 * y1) / (ry * ry);
    if lambda > 1.0 {
        rx *= lambda.sqrt();
        ry *= lambda.sqrt();
    }
    let num = rx * rx * ry * ry - rx * rx * y1 * y1 - ry * ry * x1 * x1;
    let den = rx * rx * y1 * y1 + ry * ry * x1 * x1;
    let mut coef = (num / den).max(0.0).sqrt();
    if large == sweep {
        coef = -coef;
    }
    let cx1 = coef * rx * y1 / ry;
    let cy1 = -coef * ry * x1 / rx;
    let cx = cos * cx1 - sin * cy1 + (p0.x + p1.x) / 2.0;
    let cy = sin * cx1 + cos * cy1 + (p0.y + p1.y) / 2.0;
    let angle = |ux: f32, uy: f32, vx: f32, vy: f32| {
        let dot = ux * vx + uy * vy;
        let len = (ux * ux + uy * uy).sqrt() * (vx * vx + vy * vy).sqrt();
        let a = (dot / len).clamp(-1.0, 1.0).acos();
        if ux * vy - uy * vx < 0.0 { -a } else { a }
    };
    let theta = angle(1.0, 0.0, (x1 - cx1) / rx, (y1 - cy1) / ry);
    let mut delta = angle((x1 - cx1) / rx, (y1 - cy1) / ry, (-x1 - cx1) / rx, (-y1 - cy1) / ry);
    let tau = std::f32::consts::TAU;
    if !sweep && delta > 0.0 {
        delta -= tau;
    } else if sweep && delta < 0.0 {
        delta += tau;
    }
    let steps = ((delta.abs() / tau) * 32.0).ceil().max(2.0) as usize;
    for i in 1..=steps {
        let a = theta + delta * i as f32 / steps as f32;
        let (s, c) = a.sin_cos();
        out.push(pos2(cx + rx * c * cos - ry * s * sin, cy + rx * c * sin + ry * s * cos));
    }
}

enum Tok {
    Cmd(u8),
    Num,
}
struct Tokens<'a> {
    s: &'a [u8],
    i: usize,
}
impl Tokens<'_> {
    fn skip(&mut self) {
        while self.i < self.s.len() && matches!(self.s[self.i], b' ' | b',' | b'\n' | b'\t') {
            self.i += 1;
        }
    }
    fn command_or_number(&mut self) -> Option<Tok> {
        self.skip();
        let c = *self.s.get(self.i)?;
        if c.is_ascii_alphabetic() {
            self.i += 1;
            Some(Tok::Cmd(c))
        } else {
            Some(Tok::Num)
        }
    }
    fn unread(&mut self) {}
    fn number(&mut self) -> f32 {
        self.skip();
        let start = self.i;
        if matches!(self.s.get(self.i), Some(b'-' | b'+')) {
            self.i += 1;
        }
        let mut dot = false;
        while let Some(&c) = self.s.get(self.i) {
            if c.is_ascii_digit() {
                self.i += 1;
            } else if c == b'.' && !dot {
                dot = true;
                self.i += 1;
            } else {
                break;
            }
        }
        if self.i == start {
            // Malformed input: always make progress so parsing terminates.
            self.i = (self.i + 1).min(self.s.len().max(1));
            if self.i > self.s.len() {
                self.i = self.s.len();
            }
            return 0.0;
        }
        std::str::from_utf8(&self.s[start..self.i])
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0)
    }
    fn vec2(&mut self) -> eframe::egui::Vec2 {
        let x = self.number();
        let y = self.number();
        vec2(x, y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_compact_numbers_and_arcs() {
        let paths = flatten("M3.5 12.2V4.5a1 1 0 0 1 1-1h7.7l8.3 8.3a1.5 1.5 0 0 1 0 2.1z");
        assert_eq!(paths.len(), 1);
        assert!(paths[0].1);
        let first = paths[0].0[0];
        assert!((first.x - 3.5).abs() < 1e-4 && (first.y - 12.2).abs() < 1e-4);
        // "1-1" is two numbers; ".5.5"-style runs split at the second dot.
        let mut t = Tokens { s: b"1-1 .5.5", i: 0 };
        assert_eq!([t.number(), t.number(), t.number(), t.number()], [1.0, -1.0, 0.5, 0.5]);
    }
}
