//! Design tokens (after docs/mockups/vijigit-sleek.html), expressed in OKLCH as the
//! mockup does and converted to sRGB once when the theme is built.
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Painter, Rect, Shadow, Stroke,
    StrokeKind, Vec2, epaint::RectShape,
};
use std::sync::Arc;

/// Neutral hue (the mockup's `--H`): the faint cool tint in canvases, surfaces and text.
const H: f32 = 256.0;
/// Accent hue: the complement of the neutral hue, a warm amber-gold that stands off the
/// cool canvas instead of blending into it.
const ACCENT_H: f32 = (H + 180.0) % 360.0;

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

/// Branch colours: vivid, each hue at the most saturated colour sRGB can show for it.
/// Every hue peaks at its own lightness (blues and violets dark, yellows and greens
/// light), so instead of forcing one shared lightness, which turns yellows olive and
/// blues pastel, each hue takes the lightness of its chroma peak within `lo..=hi`, the
/// band that stays legible on the theme's canvas. Chroma is capped at `cap` so magentas
/// and reds don't glare. Hues are 30° apart and visited in 150° steps, so neighbouring
/// indices land far apart on the wheel. Index 0 (usually main) is `main`, the muted
/// accent itself, so the default branch reads calm while the side branches stay vivid.
fn lane_palette(lo: f32, hi: f32, cap: f32, main: Color32) -> [Color32; LANE_COLORS] {
    let in_gamut = |l: f32, c: f32, h: f32| oklch_linear(l, c, h).iter().all(|v| (-0.001..=1.001).contains(v));
    let max_chroma = |l: f32, h: f32| {
        let (mut a, mut b) = (0.0f32, 0.4f32);
        for _ in 0..20 {
            let m = (a + b) / 2.0;
            if in_gamut(l, m, h) { a = m } else { b = m }
        }
        a
    };
    std::array::from_fn(|i| {
        if i == 0 {
            return main;
        }
        let h = (ACCENT_H + ((i * 5) % LANE_COLORS) as f32 * 30.0) % 360.0;
        let steps = ((hi - lo) / 0.01).round() as usize;
        let (mut best_c, mut best_l) = (0.0, lo);
        for s in 0..=steps {
            let l = lo + s as f32 * 0.01;
            let c = max_chroma(l, h);
            // Only move lighter for a real gain, so flat peaks keep the darker, more legible end.
            if c > best_c + 0.004 {
                (best_c, best_l) = (c, l);
            }
        }
        oklch(best_l, (best_c * 0.98).min(cap), h, 1.0)
    })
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
    /// Tag chips: warm amber, same chroma family as the accent.
    pub tag: Color32,
    /// Commit hashes: the accent hue at low chroma, so ids read as data, not as links.
    pub hash: Color32,
    /// Folder glyphs in file trees: a warm, sunny yellow.
    pub folder: Color32,
    shadow_color: (f32, f32),
}

// Palette rule: neutrals stay almost colourless (chroma <= 0.01) so the colour that is
// there reads clean and bright; everything that means something (accent, lanes, status,
// syntax, folders, tags) is saturated (chroma ~0.15-0.20) at one shared lightness per theme.
impl Theme {
    pub fn light() -> Self {
        Self {
            dark: false,
            canvas: n(0.952, 0.008, 1.0),
            canvas_glow: n(0.992, 0.014, 1.0),
            surface1: n(0.991, 0.004, 1.0),
            surface2: n(0.997, 0.002, 1.0),
            sunken: n(0.952, 0.008, 1.0),
            hover: n(0.50, 0.02, 0.06),
            press: n(0.50, 0.02, 0.10),
            hairline: n(0.50, 0.01, 0.09),
            text1: n(0.22, 0.010, 1.0),
            text2: n(0.42, 0.012, 1.0),
            text3: n(0.53, 0.012, 1.0),
            accent: acc(0.74, 0.12, 1.0),
            accent_hover: acc(0.78, 0.12, 1.0),
            accent_text: acc(0.50, 0.09, 1.0),
            on_accent: n(0.22, 0.010, 1.0),
            accent_tint: acc(0.74, 0.12, 0.20),
            accent_glow: acc(0.78, 0.12, 0.28),
            focus_ring: acc(0.62, 0.11, 0.70),
            add: oklch(0.56, 0.16, 150.0, 1.0),
            del: oklch(0.56, 0.20, 25.0, 1.0),
            modified: oklch(0.64, 0.15, 65.0, 1.0),
            renamed: oklch(0.55, 0.20, 300.0, 1.0),
            add_bg: oklch(0.72, 0.16, 150.0, 0.16),
            del_bg: oklch(0.68, 0.18, 25.0, 0.14),
            add_mark: oklch(0.56, 0.16, 150.0, 0.26),
            del_mark: oklch(0.56, 0.20, 25.0, 0.26),
            lanes: lane_palette(0.55, 0.72, 0.24, acc(0.74, 0.12, 1.0)),
            syn_kw: oklch(0.52, 0.20, 305.0, 1.0),
            syn_str: oklch(0.54, 0.14, 150.0, 1.0),
            syn_num: oklch(0.60, 0.16, 50.0, 1.0),
            syn_var: acc(0.52, 0.09, 1.0),
            scrim: n(0.30, 0.03, 0.22),
            danger: oklch(0.58, 0.21, 25.0, 1.0),
            tag: oklch(0.64, 0.17, 50.0, 1.0),
            hash: acc(0.50, 0.06, 1.0),
            folder: oklch(0.78, 0.15, 82.0, 1.0),
            shadow_color: (0.30, 0.04),
        }
    }
    /// Soft graphite, not black: base lightness ~30% with only a hint of hue, so the
    /// saturated accents, lanes and status colours sit on it bright and clean.
    pub fn dark() -> Self {
        Self {
            dark: true,
            canvas: n(0.300, 0.008, 1.0),
            canvas_glow: n(0.335, 0.016, 1.0),
            surface1: n(0.338, 0.009, 1.0),
            surface2: n(0.382, 0.010, 1.0),
            sunken: n(0.310, 0.008, 1.0),
            hover: n(0.92, 0.01, 0.07),
            press: n(0.92, 0.01, 0.11),
            hairline: Color32::from_rgba_unmultiplied(255, 255, 255, 17),
            text1: n(0.97, 0.003, 1.0),
            text2: n(0.86, 0.008, 1.0),
            text3: n(0.76, 0.010, 1.0),
            accent: acc(0.80, 0.12, 1.0),
            accent_hover: acc(0.84, 0.11, 1.0),
            accent_text: acc(0.87, 0.08, 1.0),
            on_accent: n(0.20, 0.02, 1.0),
            accent_tint: acc(0.80, 0.12, 0.22),
            accent_glow: acc(0.82, 0.12, 0.26),
            focus_ring: acc(0.80, 0.12, 0.70),
            add: oklch(0.79, 0.18, 148.0, 1.0),
            del: oklch(0.72, 0.19, 25.0, 1.0),
            modified: oklch(0.83, 0.16, 75.0, 1.0),
            renamed: oklch(0.75, 0.17, 300.0, 1.0),
            add_bg: oklch(0.70, 0.17, 148.0, 0.17),
            del_bg: oklch(0.66, 0.19, 25.0, 0.17),
            add_mark: oklch(0.79, 0.18, 148.0, 0.30),
            del_mark: oklch(0.72, 0.19, 25.0, 0.30),
            lanes: lane_palette(0.62, 0.84, 0.24, acc(0.80, 0.12, 1.0)),
            syn_kw: oklch(0.76, 0.17, 305.0, 1.0),
            syn_str: oklch(0.80, 0.15, 150.0, 1.0),
            syn_num: oklch(0.82, 0.15, 60.0, 1.0),
            syn_var: acc(0.82, 0.10, 1.0),
            scrim: n(0.14, 0.01, 0.45),
            danger: oklch(0.64, 0.21, 25.0, 1.0),
            tag: oklch(0.78, 0.16, 55.0, 1.0),
            hash: acc(0.78, 0.06, 1.0),
            folder: oklch(0.84, 0.16, 88.0, 1.0),
            shadow_color: (0.12, 0.01),
        }
    }
    /// Text and glyphs drawn on a solid colour (head chip, avatars): near-black on light
    /// fills like amber and lime, white on deep ones like violet, whichever reads better.
    pub fn ink_on(&self, bg: Color32) -> Color32 {
        let lin = |v: u8| {
            let v = v as f32 / 255.0;
            if v <= 0.040_45 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let y = 0.2126 * lin(bg.r()) + 0.7152 * lin(bg.g()) + 0.0722 * lin(bg.b());
        if y > 0.24 {
            n(0.20, 0.02, 1.0)
        } else {
            n(0.99, 0.004, 1.0)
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
