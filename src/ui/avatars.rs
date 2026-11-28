//! Author pictures, when the user turns them on in Preferences. Gravatar is asked by
//! the SHA-256 of the lower-cased email (`d=404`, so authors without one keep their
//! initials badge); GitHub no-reply addresses use the GitHub avatar of that user id.
//! Pictures are cached on disk for a week (misses too) and in memory as textures.
//! One background thread fetches at a time, most recently requested first.
use eframe::egui;
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc::{Sender, channel},
    },
    time::{Duration, SystemTime},
};

const SIZE: u32 = 64;
const FRESH: Duration = Duration::from_secs(7 * 24 * 3600);
const MAX_BYTES: u64 = 512 * 1024;

static ENABLED: AtomicBool = AtomicBool::new(false);

enum State {
    Loading,
    Ready(egui::TextureHandle),
    Missing,
}

struct Cache {
    entries: HashMap<String, State>,
    queue: Sender<(String, egui::Context)>,
}

fn cache() -> &'static Mutex<Cache> {
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let (tx, rx) = channel::<(String, egui::Context)>();
        std::thread::Builder::new()
            .name("vijigit-avatars".into())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    // Newest first: rows on screen now matter more than rows scrolled past.
                    let mut batch = vec![first];
                    batch.extend(rx.try_iter());
                    while let Some((email, ctx)) = batch.pop() {
                        let state = if ENABLED.load(Ordering::Relaxed) {
                            load(&ctx, &email)
                        } else {
                            State::Missing
                        };
                        if let Ok(mut cache) = cache().lock() {
                            cache.entries.insert(email, state);
                        }
                        ctx.request_repaint();
                        batch.extend(rx.try_iter());
                    }
                }
            })
            .expect("spawn avatar thread");
        Mutex::new(Cache {
            entries: HashMap::new(),
            queue: tx,
        })
    })
}

pub fn set_enabled(enabled: bool) {
    if ENABLED.swap(enabled, Ordering::Relaxed) != enabled
        && let Ok(mut cache) = cache().lock()
    {
        cache.entries.clear();
    }
}

/// The author's picture, or `None` while it loads, when there is none, or when off.
pub fn get(ctx: &egui::Context, email: &str) -> Option<egui::TextureHandle> {
    if !ENABLED.load(Ordering::Relaxed) || !email.contains('@') {
        return None;
    }
    let key = email.trim().to_lowercase();
    let mut cache = cache().lock().ok()?;
    match cache.entries.get(&key) {
        Some(State::Ready(texture)) => Some(texture.clone()),
        Some(_) => None,
        None => {
            cache.entries.insert(key.clone(), State::Loading);
            let _ = cache.queue.send((key, ctx.clone()));
            None
        }
    }
}

fn hash(email: &str) -> String {
    Sha256::digest(email.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The avatar URL for an address: GitHub for its no-reply addresses, Gravatar otherwise.
pub fn url(email: &str) -> String {
    if let Some(local) = email.strip_suffix("@users.noreply.github.com")
        && let Some((id, _)) = local.split_once('+')
        && !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit())
    {
        return format!("https://avatars.githubusercontent.com/u/{id}?s={SIZE}&v=4");
    }
    format!("https://www.gravatar.com/avatar/{}?s={SIZE}&d=404", hash(email))
}

fn dir() -> PathBuf {
    crate::data_dir().join("avatars")
}

fn load(ctx: &egui::Context, email: &str) -> State {
    let file = dir().join(hash(email));
    let fresh = std::fs::metadata(&file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| SystemTime::now().duration_since(t).ok())
        .is_some_and(|age| age < FRESH);
    let bytes = if fresh {
        std::fs::read(&file).ok()
    } else {
        let fetched = match crate::http::get(&url(email), MAX_BYTES, "image/png,image/jpeg") {
            Ok(bytes) => Some(bytes),
            Err(e) if e.code == "notFound" => Some(Vec::new()),
            // Offline or blocked: try again next session, keep any stale copy for now.
            Err(_) => std::fs::read(&file).ok(),
        };
        if let Some(bytes) = &fetched
            && std::fs::create_dir_all(dir()).is_ok()
        {
            // An empty file remembers that there is no picture.
            let _ = std::fs::write(&file, bytes);
        }
        fetched
    };
    let Some(bytes) = bytes.filter(|b| !b.is_empty()) else {
        return State::Missing;
    };
    let Ok(image) = image::load_from_memory(&bytes) else {
        return State::Missing;
    };
    let image = image.thumbnail(SIZE, SIZE).into_rgba8();
    let size = [image.width() as usize, image.height() as usize];
    let pixels = egui::ColorImage::from_rgba_unmultiplied(size, &image);
    State::Ready(ctx.load_texture(format!("avatar:{email}"), pixels, egui::TextureOptions::LINEAR))
}

/// Paint `texture` as a circle of `radius` around `center`.
pub fn paint(painter: &egui::Painter, texture: &egui::TextureHandle, center: egui::Pos2, radius: f32) {
    let rect = egui::Rect::from_center_size(center, egui::Vec2::splat(radius * 2.0));
    let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.add(egui::epaint::RectShape::filled(rect, radius, egui::Color32::WHITE).with_texture(texture.id(), uv));
}

#[cfg(test)]
mod tests {
    use super::url;

    #[test]
    fn picks_github_for_noreply_addresses() {
        assert_eq!(
            url("12345+octo@users.noreply.github.com"),
            "https://avatars.githubusercontent.com/u/12345?s=64&v=4"
        );
        assert!(url("octo@users.noreply.github.com").starts_with("https://www.gravatar.com/avatar/"));
        assert_eq!(
            url("test@example.com"),
            "https://www.gravatar.com/avatar/973dfe463ec85785f5f95af5ba3906eedb2d931c24e69824a89ea65dba4e813b?s=64&d=404"
        );
    }
}
