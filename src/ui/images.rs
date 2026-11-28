//! Image diffs: the old and new version of a binary image side by side over a
//! checkerboard, with dimensions and file size. Decoding runs on the worker thread
//! that read the file. SVG keeps its text diff.
use super::{
    diff::centered_note,
    theme::{self, Theme},
};
use eframe::egui::{self, Align2, Color32, Rect, Ui, pos2, vec2};

/// Larger images are scaled down before upload so the texture stays within GPU limits.
const MAX_SIDE: u32 = 4096;

const EXTENSIONS: [&str; 9] = ["png", "jpg", "jpeg", "gif", "webp", "bmp", "ico", "jfif", "pjpeg"];

pub fn is_image(path: &str) -> bool {
    std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

pub struct Side {
    texture: Option<egui::TextureHandle>,
    error: Option<String>,
    width: u32,
    height: u32,
    bytes: usize,
}

pub struct Pair {
    pub path: String,
    old: Option<Side>,
    new: Option<Side>,
    identical: bool,
}

impl Pair {
    pub fn decode(ctx: &egui::Context, path: &str, old: Option<Vec<u8>>, new: Option<Vec<u8>>) -> Self {
        let identical = old.is_some() && old == new;
        let side = |label: &str, bytes: Option<Vec<u8>>| bytes.map(|b| decode(ctx, &format!("{label}:{path}"), &b));
        Self {
            path: path.to_owned(),
            old: side("old", old),
            new: side("new", new),
            identical,
        }
    }
}

fn decode(ctx: &egui::Context, name: &str, bytes: &[u8]) -> Side {
    match render_raster(bytes) {
        Ok((rgba, width, height, original)) => {
            let image = egui::ColorImage::from_rgba_unmultiplied([width as usize, height as usize], &rgba);
            Side {
                texture: Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR)),
                error: None,
                width: original.0,
                height: original.1,
                bytes: bytes.len(),
            }
        }
        Err(error) => Side {
            texture: None,
            error: Some(error),
            width: 0,
            height: 0,
            bytes: bytes.len(),
        },
    }
}

type Rendered = (Vec<u8>, u32, u32, (u32, u32));

fn render_raster(bytes: &[u8]) -> Result<Rendered, String> {
    let image = image::load_from_memory(bytes).map_err(|e| format!("Could not decode this image: {e}"))?;
    let original = (image.width(), image.height());
    let image = if image.width() > MAX_SIDE || image.height() > MAX_SIDE {
        image.thumbnail(MAX_SIDE, MAX_SIDE)
    } else {
        image
    };
    let rgba = image.into_rgba8();
    let (w, h) = rgba.dimensions();
    Ok((rgba.into_raw(), w, h, original))
}

fn size_label(bytes: usize) -> String {
    match bytes {
        b if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
        b if b >= 1024 => format!("{:.1} KB", b as f64 / 1024.0),
        b => format!("{b} bytes"),
    }
}

pub fn show(ui: &mut Ui, t: &Theme, pair: &Pair) {
    let rect = ui.available_rect_before_wrap();
    ui.allocate_rect(rect, egui::Sense::hover());
    if pair.identical {
        centered_note(ui, t, "The image content is unchanged");
        return;
    }
    let gap = 12.0;
    let (left, right) = if rect.width() >= rect.height() * 0.9 {
        let w = (rect.width() - gap * 3.0) / 2.0;
        (
            Rect::from_min_size(rect.min + vec2(gap, gap), vec2(w, rect.height() - gap * 2.0)),
            Rect::from_min_size(rect.min + vec2(gap * 2.0 + w, gap), vec2(w, rect.height() - gap * 2.0)),
        )
    } else {
        let h = (rect.height() - gap * 3.0) / 2.0;
        (
            Rect::from_min_size(rect.min + vec2(gap, gap), vec2(rect.width() - gap * 2.0, h)),
            Rect::from_min_size(rect.min + vec2(gap, gap * 2.0 + h), vec2(rect.width() - gap * 2.0, h)),
        )
    };
    panel(ui, t, left, "Before", pair.old.as_ref(), "Added in this change", t.del);
    panel(
        ui,
        t,
        right,
        "After",
        pair.new.as_ref(),
        "Deleted in this change",
        t.add,
    );
}

fn panel(ui: &Ui, t: &Theme, rect: Rect, title: &str, side: Option<&Side>, missing: &str, accent: Color32) {
    let painter = ui.painter_at(rect);
    let head = 22.0;
    let detail = match side {
        Some(side) if side.error.is_none() => format!(
            "{title}  ·  {} × {}  ·  {}",
            side.width,
            side.height,
            size_label(side.bytes)
        ),
        Some(side) => format!("{title}  ·  {}", size_label(side.bytes)),
        None => title.to_owned(),
    };
    painter.circle_filled(pos2(rect.left() + 5.0, rect.top() + head / 2.0), 3.5, accent);
    painter.text(
        pos2(rect.left() + 14.0, rect.top() + head / 2.0),
        Align2::LEFT_CENTER,
        detail,
        theme::medium(10.5),
        t.text2,
    );
    let area = Rect::from_min_max(pos2(rect.left(), rect.top() + head), rect.max);
    let Some(side) = side else {
        painter.text(
            area.center(),
            Align2::CENTER_CENTER,
            missing,
            theme::sans(11.0),
            t.text3,
        );
        return;
    };
    let Some(texture) = &side.texture else {
        painter.text(
            area.center(),
            Align2::CENTER_CENTER,
            side.error.as_deref().unwrap_or("Not shown"),
            theme::sans(11.0),
            t.text3,
        );
        return;
    };
    let size = texture.size_vec2();
    // Fit inside the panel without enlarging small images past 2x.
    let scale = (area.width() / size.x).min(area.height() / size.y).min(2.0);
    let shown = Rect::from_center_size(area.center(), size * scale.max(0.01));
    checkerboard(&painter, t, shown);
    painter.image(
        texture.id(),
        shown,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

fn checkerboard(painter: &egui::Painter, t: &Theme, rect: Rect) {
    let (a, b) = if t.dark {
        (Color32::from_gray(52), Color32::from_gray(64))
    } else {
        (Color32::from_gray(236), Color32::from_gray(250))
    };
    painter.rect_filled(rect, 0.0, a);
    let cell = 8.0;
    let cols = (rect.width() / cell).ceil() as usize;
    let rows = (rect.height() / cell).ceil() as usize;
    if cols * rows > 40_000 {
        return;
    }
    for row in 0..rows {
        for col in (row % 2..cols).step_by(2) {
            let min = rect.min + vec2(col as f32 * cell, row as f32 * cell);
            let r = Rect::from_min_size(min, vec2(cell, cell)).intersect(rect);
            painter.rect_filled(r, 0.0, b);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_image_paths() {
        assert!(is_image("art/Logo.PNG"));
        assert!(!is_image("icon.svg"));
        assert!(!is_image("src/main.rs"));
        assert!(!is_image("png"));
    }
}
