//! Design tokens (after docs/mockups/vijigit-sleek.html), expressed in OKLCH as the
//! mockup does and converted to sRGB once when the theme is built.
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Rect, Shadow, Stroke,
    StrokeKind, Vec2, epaint::RectShape,
};
use std::sync::Arc;

/// Neutral hue (the mockup's `--H`): the indigo tint in canvases, surfaces and text.
const H: f32 = 280.0;
/// Accent hue: a blue-violet periwinkle, next to the neutral hue so the whole UI reads as
/// one family. The accent stands out by chroma and lightness, not by a clashing hue.
const ACCENT_H: f32 = 284.0;

/// OKLCH to linear sRGB (unclamped).
fn oklch_linear(l: f32, c: f32, h: f32) -> [f32; 3] {
    let (sin, cos) = h.to_radians().sin_cos();
    let (a, b) = (c * cos, c * sin);
    let l_ = l + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = l - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = l - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l3, m3, s3) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    [
        4.076_741_7 * l3 - 3.307_711_6 * m3 + 0.230_969_94 * s3,
        -1.268_438 * l3 + 2.609_757_4 * m3 - 0.341_319_38 * s3,
        -0.004_196_086_3 * l3 - 0.703_418_6 * m3 + 1.707_614_7 * s3,
    ]
}

pub fn oklch(l: f32, c: f32, h: f32, alpha: f32) -> Color32 {
    let [r, g, bl] = oklch_linear(l, c, h);
    let encode = |x: f32| {
        let x = x.clamp(0.0, 1.0);
        let v = if x <= 0.003_130_8 {
            12.92 * x
        } else {
            1.055 * x.powf(1.0 / 2.4) - 0.055
        };
        (v * 255.0).round() as u8
    };
    Color32::from_rgba_unmultiplied(
        encode(r),
        encode(g),
        encode(bl),
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}
/// Neutral tinted with the shared hue.
fn n(l: f32, c: f32, a: f32) -> Color32 {
    oklch(l, c, H, a)
}
/// Colour in the accent hue.
fn acc(l: f32, c: f32, a: f32) -> Color32 {
    oklch(l, c, ACCENT_H, a)
}

/// Number of distinct branch colours in the history graph.
pub const LANE_COLORS: usize = 12;

/// Branch hues after the accent: an arc from teal through blue and violet to soft rose,
/// 18° apart, skipping the accent's own neighbourhood. Ordered so that neighbouring
/// indices land far apart on the arc.
const LANE_HUES: [f32; LANE_COLORS - 1] = [188.0, 344.0, 242.0, 20.0, 206.0, 326.0, 170.0, 2.0, 224.0, 308.0, 260.0];

/// Branch colours: soft, at most `cap` chroma (less where sRGB can't show it). Hues that
/// sit side by side on the arc alternate between the `deep` and `pale` lightness, so close
/// hues still differ. Index 0 (usually main) is `main`, the accent itself.
fn lane_palette(deep: f32, pale: f32, cap: f32, main: Color32) -> [Color32; LANE_COLORS] {
    let in_gamut = |l: f32, c: f32, h: f32| oklch_linear(l, c, h).iter().all(|v| (-0.001..=1.001).contains(v));
    std::array::from_fn(|i| {
        if i == 0 {
            return main;
        }
        let h = LANE_HUES[i - 1];
        // 170, 206, 242, 308, 344, 20 are deep; the hues between them are pale.
        let l = if matches!(h as u32, 170 | 206 | 242 | 308 | 344 | 20) {
            deep
        } else {
            pale
        };
        let mut c = cap;
        while c > 0.0 && !in_gamut(l, c, h) {
            c -= 0.005;
        }
        oklch(l, c, h, 1.0)
    })
}

/// WCAG relative luminance of an opaque colour.
fn luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// WCAG contrast ratio between two opaque colours (1 to 21).
fn contrast(a: Color32, b: Color32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn with_alpha(color: Color32, alpha: f32) -> Color32 {
    let [r, g, b, a] = color.to_srgba_unmultiplied();
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * alpha).round() as u8)
}

#[derive(Clone)]
pub struct Theme {
    pub dark: bool,
    pub canvas: Color32,
    pub canvas_glow: Color32,
    pub surface1: Color32,
    pub surface2: Color32,
    pub sunken: Color32,
    pub hover: Color32,
    pub press: Color32,
    pub hairline: Color32,
    pub text1: Color32,
    pub text2: Color32,
    pub text3: Color32,
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_text: Color32,
    pub on_accent: Color32,
    pub accent_tint: Color32,
    pub accent_glow: Color32,
    pub focus_ring: Color32,
    pub add: Color32,
    pub del: Color32,
    pub modified: Color32,
    pub renamed: Color32,
    pub add_bg: Color32,
    pub del_bg: Color32,
    pub add_mark: Color32,
    pub del_mark: Color32,
    pub lanes: [Color32; LANE_COLORS],
    pub syn_kw: Color32,
    pub syn_str: Color32,
    pub syn_num: Color32,
    pub syn_var: Color32,
    pub scrim: Color32,
    pub danger: Color32,
    /// Tag chips: plum, the warm end of the palette, apart from most branch colours.
    pub tag: Color32,
    /// Commit hashes: the accent hue at low chroma, so ids read as data, not as links.
    pub hash: Color32,
    /// Folder glyphs in file trees: a soft blue, quieter than the accent.
    pub folder: Color32,
    /// Yellow in the terminal, where programs pick the colour by name.
    pub ansi_yellow: Color32,
    shadow_color: (f32, f32),
}

// Palette rule: everything sits on the cool side of the wheel around one indigo. Neutrals
// carry a light tint of it (chroma <= 0.05); colours that mean something (accent, lanes,
// status, syntax, folders, tags) stay soft (chroma ~0.08-0.16) and lean teal for added,
// rose for removed, blue for modified and orchid for renamed. Contrast comes from
// lightness: the tests below hold text at 4.5:1 and glyphs at 3:1 on every surface.
impl Theme {
    pub fn light() -> Self {
        Self {
            dark: false,
            canvas: n(0.955, 0.014, 1.0),
            canvas_glow: n(0.985, 0.022, 1.0),
            surface1: n(0.988, 0.006, 1.0),
            surface2: n(0.997, 0.003, 1.0),
            sunken: n(0.955, 0.014, 1.0),
            hover: n(0.50, 0.06, 0.07),
            press: n(0.50, 0.06, 0.12),
            hairline: n(0.50, 0.04, 0.12),
            text1: n(0.25, 0.035, 1.0),
            text2: n(0.41, 0.035, 1.0),
            text3: n(0.47, 0.032, 1.0),
            accent: acc(0.53, 0.14, 1.0),
            accent_hover: acc(0.48, 0.14, 1.0),
            accent_text: acc(0.46, 0.14, 1.0),
            on_accent: n(0.99, 0.004, 1.0),
            accent_tint: acc(0.60, 0.14, 0.13),
            accent_glow: acc(0.60, 0.14, 0.22),
            focus_ring: acc(0.53, 0.14, 0.90),
            add: oklch(0.48, 0.085, 168.0, 1.0),
            del: oklch(0.50, 0.14, 12.0, 1.0),
            modified: oklch(0.48, 0.11, 246.0, 1.0),
            renamed: oklch(0.49, 0.13, 320.0, 1.0),
            add_bg: oklch(0.70, 0.10, 168.0, 0.16),
            del_bg: oklch(0.68, 0.14, 12.0, 0.13),
            add_mark: oklch(0.62, 0.10, 168.0, 0.17),
            del_mark: oklch(0.62, 0.14, 12.0, 0.15),
            lanes: lane_palette(0.47, 0.545, 0.115, acc(0.53, 0.14, 1.0)),
            syn_kw: oklch(0.46, 0.15, 300.0, 1.0),
            syn_str: oklch(0.45, 0.08, 178.0, 1.0),
            syn_num: oklch(0.47, 0.13, 350.0, 1.0),
            syn_var: oklch(0.46, 0.11, 252.0, 1.0),
            scrim: n(0.30, 0.05, 0.24),
            danger: oklch(0.50, 0.16, 15.0, 1.0),
            tag: oklch(0.50, 0.12, 334.0, 1.0),
            hash: acc(0.47, 0.07, 1.0),
            folder: oklch(0.56, 0.11, 264.0, 1.0),
            ansi_yellow: oklch(0.49, 0.09, 75.0, 1.0),
            shadow_color: (0.30, 0.06),
        }
    }
    /// Soft indigo slate, not black: base lightness ~28% with a clear but quiet tint, so
    /// pale accents, lanes and status colours sit on it without glare.
    pub fn dark() -> Self {
        Self {
            dark: true,
            canvas: n(0.268, 0.032, 1.0),
            canvas_glow: n(0.305, 0.048, 1.0),
            surface1: n(0.305, 0.035, 1.0),
            surface2: n(0.342, 0.038, 1.0),
            sunken: n(0.276, 0.032, 1.0),
            hover: n(0.90, 0.03, 0.07),
            press: n(0.90, 0.03, 0.11),
            hairline: n(0.90, 0.03, 0.08),
            text1: n(0.965, 0.008, 1.0),
            text2: n(0.865, 0.020, 1.0),
            text3: n(0.80, 0.028, 1.0),
            accent: acc(0.77, 0.10, 1.0),
            accent_hover: acc(0.81, 0.085, 1.0),
            accent_text: acc(0.85, 0.07, 1.0),
            on_accent: n(0.21, 0.04, 1.0),
            accent_tint: acc(0.77, 0.10, 0.16),
            accent_glow: acc(0.77, 0.10, 0.24),
            focus_ring: acc(0.77, 0.10, 0.80),
            add: oklch(0.81, 0.10, 168.0, 1.0),
            del: oklch(0.81, 0.095, 12.0, 1.0),
            modified: oklch(0.80, 0.09, 240.0, 1.0),
            renamed: oklch(0.81, 0.11, 320.0, 1.0),
            add_bg: oklch(0.55, 0.09, 168.0, 0.20),
            del_bg: oklch(0.52, 0.12, 12.0, 0.22),
            add_mark: oklch(0.44, 0.085, 168.0, 0.50),
            del_mark: oklch(0.46, 0.12, 12.0, 0.50),
            lanes: lane_palette(0.73, 0.83, 0.10, acc(0.77, 0.10, 1.0)),
            syn_kw: oklch(0.83, 0.10, 302.0, 1.0),
            syn_str: oklch(0.83, 0.09, 178.0, 1.0),
            syn_num: oklch(0.83, 0.09, 350.0, 1.0),
            syn_var: oklch(0.82, 0.08, 248.0, 1.0),
            scrim: n(0.14, 0.03, 0.50),
            danger: oklch(0.81, 0.10, 15.0, 1.0),
            tag: oklch(0.80, 0.10, 334.0, 1.0),
            hash: acc(0.82, 0.055, 1.0),
            folder: oklch(0.77, 0.09, 262.0, 1.0),
            ansi_yellow: oklch(0.85, 0.09, 88.0, 1.0),
            shadow_color: (0.12, 0.025),
        }
    }
    /// Text and glyphs drawn on a solid colour (head chip, avatars): near-black or
    /// near-white, whichever has the higher contrast.
    pub fn ink_on(&self, bg: Color32) -> Color32 {
        let (dark, light) = (n(0.20, 0.03, 1.0), n(0.99, 0.004, 1.0));
        if contrast(dark, bg) >= contrast(light, bg) {
            dark
        } else {
            light
        }
    }
    pub fn lane(&self, i: usize) -> Color32 {
        self.lanes[i % self.lanes.len()]
    }
    /// A file glyph colour picked from the lane palette by extension, so each file type
    /// keeps one recognisable colour everywhere.
    pub fn file_color(&self, path: &str) -> Color32 {
        let name = path.rsplit('/').next().unwrap_or(path);
        let ext = match name.rsplit_once('.') {
            Some((stem, ext)) if !stem.is_empty() => ext.to_ascii_lowercase(),
            _ => return self.text3,
        };
        let hash = ext
            .bytes()
            .fold(7usize, |h, b| h.wrapping_mul(31).wrapping_add(b as usize));
        self.lane(hash % LANE_COLORS)
    }
    fn shadow(&self, y: i8, blur: u8, alpha: f32) -> Shadow {
        Shadow {
            offset: [0, y],
            blur,
            spread: 0,
            color: oklch(self.shadow_color.0, self.shadow_color.1, H, alpha),
        }
    }
    /// Two-layer tinted elevation, as `--shadow-1/2/3` in the mockup.
    pub fn shadows(&self, level: u8) -> [Shadow; 2] {
        match (level, self.dark) {
            (1, false) => [self.shadow(1, 2, 0.07), self.shadow(4, 14, 0.06)],
            (1, true) => [self.shadow(1, 2, 0.30), self.shadow(6, 16, 0.22)],
            (2, false) => [self.shadow(2, 6, 0.08), self.shadow(12, 32, 0.12)],
            (2, true) => [self.shadow(2, 6, 0.36), self.shadow(14, 36, 0.30)],
            (_, false) => [self.shadow(6, 12, 0.08), self.shadow(28, 72, 0.22)],
            (_, true) => [self.shadow(6, 14, 0.42), self.shadow(32, 80, 0.43)],
        }
    }
    /// Paint an elevated surface: shadows, fill and (dark mode) the top-edge highlight.
    pub fn surface(&self, painter: &Painter, rect: Rect, radius: u8, level: u8, fill: Color32) {
        let cr = CornerRadius::same(radius);
        for shadow in self.shadows(level) {
            painter.add(shadow.as_shape(rect, cr));
        }
        painter.add(RectShape::filled(rect, cr, fill));
        self.surface_highlight(painter, rect, cr, level);
    }

    pub fn surface_highlight(&self, painter: &Painter, rect: Rect, corners: CornerRadius, level: u8) {
        if self.dark {
            let alpha = match level {
                1 => 0.055,
                2 => 0.07,
                _ => 0.08,
            };
            // Inset top highlight: a 1px lighter edge clipped to the top of the rounded rect.
            let top_radius = corners.nw.max(corners.ne).max(1) as f32;
            let clip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), top_radius));
            painter.with_clip_rect(clip.intersect(painter.clip_rect())).rect_stroke(
                rect,
                corners,
                Stroke::new(1.0_f32, Color32::from_white_alpha((255.0 * alpha) as u8)),
                StrokeKind::Inside,
            );
        }
    }

    /// Fill for a carved (inset) well: a shade darker than the canvas it is cut into.
    pub fn carved_fill(&self) -> Color32 {
        let k = if self.dark { 0.16 } else { 0.045 };
        super::widgets::lerp(self.canvas, Color32::BLACK, k)
    }

    /// Neumorphic inset: a well cut into the surface, shaded along its top-left inner edge
    /// and catching light along its bottom-right lip.
    pub fn carved(&self, painter: &Painter, rect: Rect, radius: u8, fill: Color32) {
        let cr = CornerRadius::same(radius);
        painter.rect_filled(rect, cr, fill);
        let (dark_a, light_a) = if self.dark { (0.45, 0.07) } else { (0.13, 0.75) };
        let shade = oklch(self.shadow_color.0, self.shadow_color.1, H, dark_a);
        // Shadow along the top-left inner edge, light along the bottom-right lip. Both bands
        // follow the same rounded outline as the fill, fading to nothing inward.
        inner_band(painter, rect, radius as f32, [3.0, 5.0, 0.0, 0.0], shade);
        inner_band(
            painter,
            rect,
            radius as f32,
            [0.0, 0.0, 1.5, 2.0],
            Color32::from_white_alpha((255.0 * light_a) as u8),
        );
    }

    /// Neumorphic raised pad: a dark shadow falling bottom-right and a light one top-left.
    pub fn raised(&self, painter: &Painter, rect: Rect, radius: u8) {
        let cr = CornerRadius::same(radius);
        let (dark_a, light_a) = if self.dark { (0.45, 0.05) } else { (0.16, 0.9) };
        let light = Color32::from_white_alpha((255.0 * light_a) as u8);
        painter.add(
            Shadow {
                offset: [-1, -1],
                blur: 4,
                spread: 0,
                color: light,
            }
            .as_shape(rect, cr),
        );
        painter.add(
            Shadow {
                offset: [1, 1],
                blur: 4,
                spread: 0,
                color: oklch(self.shadow_color.0, self.shadow_color.1, H, dark_a),
            }
            .as_shape(rect, cr),
        );
        painter.rect_filled(rect, cr, self.surface2);
    }

    pub fn focus_outline(&self, painter: &Painter, rect: Rect, radius: u8) {
        painter.rect_stroke(rect, radius, Stroke::new(2.0, self.focus_ring), StrokeKind::Outside);
    }
}

/// Points around a rounded rectangle, a fixed number per corner, starting at the
/// top-left corner and going clockwise. Equal counts let two outlines be stitched together.
fn rounded_outline(rect: Rect, radius: f32) -> Vec<egui::Pos2> {
    const SEG: usize = 10;
    let r = radius.min(rect.width() / 2.0).min(rect.height() / 2.0).max(0.0);
    let centers = [
        egui::pos2(rect.left() + r, rect.top() + r),
        egui::pos2(rect.right() - r, rect.top() + r),
        egui::pos2(rect.right() - r, rect.bottom() - r),
        egui::pos2(rect.left() + r, rect.bottom() - r),
    ];
    let mut points = Vec::with_capacity(4 * (SEG + 1));
    for (corner, c) in centers.iter().enumerate() {
        let start = std::f32::consts::PI * (1.0 + corner as f32 * 0.5);
        for i in 0..=SEG {
            let a = start + std::f32::consts::FRAC_PI_2 * i as f32 / SEG as f32;
            points.push(egui::pos2(c.x + r * a.cos(), c.y + r * a.sin()));
        }
    }
    points
}

/// A gradient band just inside a rounded rect: `color` at the edge, fading to transparent
/// at an inset of `[left, top, right, bottom]` pixels. Sides with zero inset get nothing.
fn inner_band(painter: &Painter, rect: Rect, radius: f32, [l, t, r, b]: [f32; 4], color: Color32) {
    let inset = Rect::from_min_max(rect.min + Vec2::new(l, t), rect.max - Vec2::new(r, b));
    if inset.width() <= 0.0 || inset.height() <= 0.0 {
        return;
    }
    let outer = rounded_outline(rect, radius);
    let inner = rounded_outline(inset, (radius - l.min(t).min(r).min(b)).max(0.0));
    let mut mesh = egui::epaint::Mesh::default();
    let clear = with_alpha(color, 0.0);
    for (o, i) in outer.iter().zip(&inner) {
        mesh.colored_vertex(*o, color);
        mesh.colored_vertex(*i, clear);
    }
    let n = outer.len() as u32;
    for k in 0..n {
        let next = (k + 1) % n;
        let (o0, i0, o1, i1) = (2 * k, 2 * k + 1, 2 * next, 2 * next + 1);
        mesh.add_triangle(o0, i0, o1);
        mesh.add_triangle(i0, i1, o1);
    }
    painter.add(egui::Shape::mesh(mesh));
}

// Each tier is one weight lighter than its name: body text is Inter Light,
// "medium" is Regular and "semibold" is Medium, which keeps the UI airy.
pub const SANS: &str = "inter-light";
pub const MEDIUM: &str = "inter-regular";
pub const SEMIBOLD: &str = "inter-medium";
pub const MONO: &str = "jetbrains-mono-light";
const MONO_MEDIUM: &str = "jetbrains-mono-regular";

pub fn sans(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}
pub fn medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MEDIUM.into()))
}
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(SEMIBOLD.into()))
}
pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}
pub fn mono_medium(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MONO_MEDIUM.into()))
}

/// Inter and JetBrains Mono (OFL, both with full Greek and Cyrillic) are
/// bundled; a few OS fonts are added only as glyph fallbacks for
/// symbols and non-Latin scripts the bundled faces do not cover.
pub fn fonts() -> FontDefinitions {
    let mut defs = FontDefinitions::empty();
    let mut add = |name: &str, bytes: &'static [u8]| {
        defs.font_data
            .insert(name.into(), Arc::new(FontData::from_static(bytes)));
    };
    add(SANS, include_bytes!("../../assets/fonts/Inter-Light.ttf"));
    add(MEDIUM, include_bytes!("../../assets/fonts/Inter-Regular.ttf"));
    add(SEMIBOLD, include_bytes!("../../assets/fonts/Inter-Medium.ttf"));
    add(MONO, include_bytes!("../../assets/fonts/JetBrainsMono-Light.ttf"));
    add(
        MONO_MEDIUM,
        include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"),
    );
    let mut fallbacks = Vec::new();
    for path in system_fallbacks() {
        if let Ok(bytes) = std::fs::read(path) {
            let name = format!("system-{}", fallbacks.len());
            defs.font_data
                .insert(name.clone(), Arc::new(FontData::from_owned(bytes)));
            fallbacks.push(name);
        }
    }
    let family = |primary: &str| {
        let mut list = vec![primary.to_owned()];
        list.extend(fallbacks.iter().cloned());
        list
    };
    defs.families.insert(FontFamily::Proportional, family(SANS));
    defs.families.insert(FontFamily::Monospace, family(MONO));
    defs.families
        .insert(FontFamily::Name(MONO_MEDIUM.into()), family(MONO_MEDIUM));
    defs.families.insert(FontFamily::Name(MEDIUM.into()), family(MEDIUM));
    defs.families
        .insert(FontFamily::Name(SEMIBOLD.into()), family(SEMIBOLD));
    defs
}

fn system_fallbacks() -> Vec<&'static str> {
    if cfg!(windows) {
        vec!["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\seguisym.ttf"]
    } else if cfg!(target_os = "macos") {
        vec!["/System/Library/Fonts/Apple Symbols.ttf"]
    } else {
        vec![
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
        ]
    }
}

/// egui's own widgets (text edits, scrollbars, tooltips) follow the tokens too.
pub fn apply(ctx: &egui::Context, t: &Theme) {
    let mut visuals = if t.dark {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    visuals.panel_fill = t.canvas;
    visuals.window_fill = t.surface2;
    visuals.extreme_bg_color = t.sunken;
    visuals.faint_bg_color = t.sunken;
    visuals.code_bg_color = t.sunken;
    visuals.window_stroke = Stroke::NONE;
    visuals.window_corner_radius = CornerRadius::same(12);
    visuals.menu_corner_radius = CornerRadius::same(10);
    visuals.window_shadow = t.shadows(2)[1];
    visuals.popup_shadow = t.shadows(2)[1];
    visuals.selection.bg_fill = t.accent_tint;
    visuals.selection.stroke = Stroke::new(1.0_f32, t.accent_text);
    visuals.hyperlink_color = t.accent_text;
    visuals.text_cursor.stroke = Stroke::new(1.5_f32, t.accent);
    visuals.weak_text_color = Some(t.text3);
    visuals.override_text_color = None;
    for (w, fill) in [
        (&mut visuals.widgets.noninteractive, Color32::TRANSPARENT),
        (&mut visuals.widgets.inactive, Color32::TRANSPARENT),
        (&mut visuals.widgets.hovered, t.hover),
        (&mut visuals.widgets.active, t.press),
        (&mut visuals.widgets.open, t.press),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::NONE;
        w.fg_stroke = Stroke::new(1.0_f32, t.text1);
        w.corner_radius = CornerRadius::same(6);
        w.expansion = 0.0;
    }
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, t.text1);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, t.hairline);
    ctx.set_visuals(visuals);
    ctx.all_styles_mut(|style| {
        style.spacing.item_spacing = egui::vec2(6.0, 3.0);
        style.spacing.button_padding = egui::vec2(10.0, 5.0);
        style.spacing.interact_size.y = 26.0;
        style.spacing.scroll = egui::style::ScrollStyle {
            bar_width: 8.0,
            floating_width: 4.0,
            floating_allocated_width: 0.0,
            bar_inner_margin: 2.0,
            bar_outer_margin: 2.0,
            fade: egui::style::ScrollFadeStyle {
                strength: 0.0,
                size: 0.0,
            },
            ..egui::style::ScrollStyle::floating()
        };
        style.interaction.selectable_labels = false;
        style.text_styles = [
            (egui::TextStyle::Small, sans(10.5)),
            (egui::TextStyle::Body, sans(11.5)),
            (egui::TextStyle::Button, medium(11.5)),
            (egui::TextStyle::Heading, semibold(15.0)),
            (egui::TextStyle::Monospace, mono(10.5)),
        ]
        .into();
        style.animation_time = 0.14;
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `top` painted over an opaque `under`, as the sRGB blend on screen.
    fn over(top: Color32, under: Color32) -> Color32 {
        let [r, g, b, a] = top.to_srgba_unmultiplied();
        let k = a as f32 / 255.0;
        let mix = |t: u8, u: u8| (t as f32 * k + u as f32 * (1.0 - k)).round() as u8;
        Color32::from_rgb(mix(r, under.r()), mix(g, under.g()), mix(b, under.b()))
    }

    fn check(failures: &mut Vec<String>, t: &Theme, what: &str, fg: Color32, bg: Color32, min: f32) {
        let ratio = contrast(fg, bg);
        if ratio < min {
            let theme = if t.dark { "dark" } else { "light" };
            failures.push(format!("{theme}: {what} {ratio:.2} < {min}"));
        }
    }

    /// Every surface text can sit on, including hovered and selected rows.
    fn surfaces(t: &Theme) -> Vec<(String, Color32)> {
        let base = [
            ("canvas", t.canvas),
            ("glow", t.canvas_glow),
            ("surface1", t.surface1),
            ("surface2", t.surface2),
            ("sunken", t.sunken),
        ];
        // Wells hold inputs and segmented controls, which have no hover or selected rows.
        base.iter()
            .flat_map(|&(name, bg)| {
                [
                    (name.to_owned(), bg),
                    (format!("{name}+hover"), over(t.hover, bg)),
                    (format!("{name}+selected"), over(t.accent_tint, bg)),
                ]
            })
            .chain([("well".to_owned(), t.carved_fill())])
            .collect()
    }

    #[test]
    fn colours_meet_wcag_aa() {
        let mut failures = Vec::new();
        for t in [Theme::light(), Theme::dark()] {
            let f = &mut failures;
            for (name, bg) in surfaces(&t) {
                for (what, fg) in [
                    ("text1", t.text1),
                    ("text2", t.text2),
                    ("text3", t.text3),
                    ("accent_text", t.accent_text),
                    ("add", t.add),
                    ("del", t.del),
                    ("modified", t.modified),
                    ("renamed", t.renamed),
                    ("danger", t.danger),
                    ("hash", t.hash),
                    ("ansi_yellow", t.ansi_yellow),
                ] {
                    check(f, &t, &format!("{what} on {name}"), fg, bg, 4.5);
                }
                // Glyphs, graph lines and control fills need 3:1.
                check(f, &t, &format!("folder on {name}"), t.folder, bg, 3.0);
                check(f, &t, &format!("accent on {name}"), t.accent, bg, 3.0);
                check(f, &t, &format!("focus ring on {name}"), over(t.focus_ring, bg), bg, 3.0);
                for (i, lane) in t.lanes.iter().enumerate() {
                    check(f, &t, &format!("lane {i} on {name}"), *lane, bg, 3.0);
                }
            }
            for base in [t.sunken, t.surface1, t.surface2] {
                for (name, bg) in [("context", base), ("added", t.add_bg), ("removed", t.del_bg)] {
                    let row = over(bg, base);
                    let mark = match name {
                        "added" => over(t.add_mark, row),
                        "removed" => over(t.del_mark, row),
                        _ => row,
                    };
                    let marks = [("", row), (" mark", mark)];
                    for (suffix, bg) in marks {
                        for (what, fg) in [
                            ("plain", t.text1),
                            ("comment", t.text3),
                            ("keyword", t.syn_kw),
                            ("string", t.syn_str),
                            ("number", t.syn_num),
                            ("variable", t.syn_var),
                        ] {
                            check(f, &t, &format!("{what} on {name}{suffix}"), fg, bg, 4.5);
                        }
                    }
                }
            }
            let selection = over(t.accent_tint, t.carved_fill());
            check(f, &t, "selected input text", t.text1, selection, 4.5);
            check(f, &t, "button", t.on_accent, t.accent, 4.5);
            check(f, &t, "hovered button", t.on_accent, t.accent_hover, 4.5);
            for (i, lane) in t.lanes.iter().enumerate() {
                check(f, &t, &format!("ink on lane {i}"), t.ink_on(*lane), *lane, 4.5);
            }
            for (i, c) in t.lanes.iter().chain([&t.tag]).enumerate() {
                for base in [t.canvas, t.surface1, over(t.accent_tint, t.surface1)] {
                    let text = super::super::widgets::chip_text(&t, *c);
                    check(f, &t, &format!("chip {i}"), text, over(with_alpha(*c, 0.20), base), 4.5);
                }
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn branch_colours_are_distinct() {
        for t in [Theme::light(), Theme::dark()] {
            for (i, a) in t.lanes.iter().enumerate() {
                for (j, b) in t.lanes.iter().enumerate().skip(i + 1) {
                    let d: i32 = (0..3).map(|k| (a[k] as i32 - b[k] as i32).pow(2)).sum();
                    assert!(d > 24 * 24, "lanes {i} and {j} look alike: {a:?} {b:?}");
                }
            }
        }
    }
}
