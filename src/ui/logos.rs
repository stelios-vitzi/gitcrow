//! Full-colour logos: file types (Material Icon Theme, MIT) and Git hosts (Simple Icons, CC0),
//! bundled as SVG and rasterised with resvg into textures cached per pixel size.
use super::icons::{self, Icon};
use super::theme::Theme;
use eframe::egui::{
    self, Color32, ColorImage, Context, Id, Painter, Rect, TextureHandle, TextureOptions, emath::GuiRounding, pos2,
};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

macro_rules! svgs {
    ($dir:literal: $($name:literal),* $(,)?) => {
        &[$(($name, include_bytes!(concat!("../../assets/", $dir, "/", $name, ".svg")) as &[u8])),*]
    };
}

/// `<name>_light` variants replace `<name>` on light themes, where the original is too pale.
const FILE_SVGS: &[(&str, &[u8])] = svgs!("filetypes":
    "angular", "assembly", "astro", "audio", "bun", "bun_light", "c", "certificate", "changelog", "clojure",
    "cmake", "cobol", "console", "cpp", "crystal", "crystal_light", "csharp", "css", "dart", "database", "deno",
    "deno_light", "diff", "dll", "docker", "document", "editorconfig", "elixir", "erlang", "eslint", "exe", "font",
    "fortran", "fsharp", "gemfile", "git", "gleam", "go", "gradle", "graphql", "groovy", "h", "haskell", "hcl",
    "hcl_light", "helm", "hpp", "html", "http", "image", "jar", "java", "javaclass", "javascript", "jsconfig",
    "json", "julia", "jupyter", "key", "kotlin", "less", "license", "lisp", "lock", "log", "lua",
    "makefile", "markdown", "mdx", "mermaid", "nim", "nix", "nodejs", "npm", "nuget", "objective-c", "ocaml",
    "odin", "pdf", "perl", "php", "pnpm", "pnpm_light", "powerpoint", "powershell", "prettier", "prisma", "proto",
    "python", "r", "racket", "razor", "react", "react_ts", "readme", "ruby", "rust", "sass", "scala", "settings",
    "solidity", "stylus", "svelte", "svg", "swift", "table", "tailwindcss", "terraform", "tex", "toml",
    "toml_light", "tsconfig", "tune", "typescript-def", "typescript", "video", "vim", "visualstudio", "vite",
    "vlang", "vue", "webassembly", "word", "xaml", "xml", "yaml", "yarn", "zig", "zip",
);

/// A Git hosting provider, recognised from a remote's host name.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Host {
    GitHub,
    GitLab,
    Bitbucket,
    Azure,
    Codeberg,
    Forgejo,
    Gitea,
    SourceHut,
}

impl Host {
    /// Public hosts by domain; self-hosted instances by the product name in their host.
    pub fn from_host(host: &str) -> Option<Self> {
        let host = host.to_ascii_lowercase();
        let is = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
        Some(if host.contains("github") {
            Self::GitHub
        } else if host.contains("gitlab") {
            Self::GitLab
        } else if host.contains("bitbucket") {
            Self::Bitbucket
        } else if is("dev.azure.com") || is("visualstudio.com") || is("azure.com") {
            Self::Azure
        } else if is("codeberg.org") {
            Self::Codeberg
        } else if host.contains("forgejo") {
            Self::Forgejo
        } else if host.contains("gitea") {
            Self::Gitea
        } else if is("sr.ht") {
            Self::SourceHut
        } else {
            return None;
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::GitHub => "GitHub",
            Self::GitLab => "GitLab",
            Self::Bitbucket => "Bitbucket",
            Self::Azure => "Azure DevOps",
            Self::Codeberg => "Codeberg",
            Self::Forgejo => "Forgejo",
            Self::Gitea => "Gitea",
            Self::SourceHut => "SourceHut",
        }
    }
    fn svg(self) -> (&'static str, &'static [u8]) {
        macro_rules! host {
            ($name:literal) => {
                (
                    $name,
                    include_bytes!(concat!("../../assets/hosts/", $name, ".svg")) as &[u8],
                )
            };
        }
        match self {
            Self::GitHub => host!("github"),
            Self::GitLab => host!("gitlab"),
            Self::Bitbucket => host!("bitbucket"),
            Self::Azure => host!("azure"),
            Self::Codeberg => host!("codeberg"),
            Self::Forgejo => host!("forgejo"),
            Self::Gitea => host!("gitea"),
            Self::SourceHut => host!("sourcehut"),
        }
    }
    /// The brand colour for a single-colour mark; `None` for a logo drawn in its own colours.
    pub fn brand(self, t: &Theme) -> Option<Color32> {
        Some(match self {
            // GitHub's and SourceHut's marks are black: they follow the text colour instead.
            Self::GitHub | Self::SourceHut => t.text1,
            Self::GitLab => Color32::from_rgb(0xFC, 0x6D, 0x26),
            Self::Bitbucket if t.dark => Color32::from_rgb(0x4C, 0x9A, 0xFF),
            Self::Bitbucket => Color32::from_rgb(0x00, 0x52, 0xCC),
            Self::Codeberg => Color32::from_rgb(0x21, 0x85, 0xD0),
            Self::Forgejo => Color32::from_rgb(0xFB, 0x92, 0x3C),
            Self::Gitea => Color32::from_rgb(0x60, 0x99, 0x26),
            Self::Azure => return None,
        })
    }
}

/// Paint a host logo in `rect`. Single-colour marks take `tint`, or else their brand colour.
pub fn paint_host(painter: &Painter, rect: Rect, host: Host, tint: Option<Color32>, t: &Theme) {
    let (name, svg) = host.svg();
    let tint = host.brand(t).map(|brand| tint.unwrap_or(brand));
    paint_svg(painter, rect, name, svg, tint);
}

/// Paint the type icon for `path`; unknown types fall back to a tinted document glyph.
pub fn paint_file(painter: &Painter, rect: Rect, path: &str, t: &Theme) {
    let painted = file_logo(path)
        .and_then(|name| file_svg(name, t.dark))
        .is_some_and(|(name, svg)| paint_svg(painter, rect, name, svg, None));
    if !painted {
        icons::paint(painter, rect, Icon::Changes, t.file_color(path));
    }
}

fn file_svg(name: &str, dark: bool) -> Option<(&'static str, &'static [u8])> {
    let find = |key: &str| FILE_SVGS.iter().find(|(n, _)| *n == key).copied();
    if !dark && let Some(light) = find(&format!("{name}_light")) {
        return Some(light);
    }
    find(name)
}

/// The Material icon name for a path: special file names first, then the extension.
pub fn file_logo(path: &str) -> Option<&'static str> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path).to_ascii_lowercase();
    if let Some(icon) = by_name(&name) {
        return Some(icon);
    }
    if [".d.ts", ".d.mts", ".d.cts"]
        .iter()
        .any(|suffix| name.ends_with(suffix))
    {
        return Some("typescript-def");
    }
    match name.rsplit_once('.') {
        Some((stem, ext)) if !stem.is_empty() => by_ext(ext),
        _ => None,
    }
}

fn by_name(name: &str) -> Option<&'static str> {
    let starts = |prefix: &str| name.starts_with(prefix);
    Some(match name {
        "dockerfile" | "containerfile" | ".dockerignore" | "compose.yml" | "compose.yaml" => "docker",
        _ if starts("dockerfile.") || starts("docker-compose.") => "docker",
        "makefile" | "gnumakefile" | "bsdmakefile" => "makefile",
        "cmakelists.txt" => "cmake",
        "package.json" => "nodejs",
        "package-lock.json" | ".npmrc" | ".npmignore" => "npm",
        "yarn.lock" | ".yarnrc" | ".yarnrc.yml" => "yarn",
        "pnpm-lock.yaml" | "pnpm-workspace.yaml" | ".pnpmfile.cjs" => "pnpm",
        "bun.lock" | "bun.lockb" | "bunfig.toml" => "bun",
        "cargo.toml"
        | "cargo.lock"
        | "rust-toolchain"
        | "rust-toolchain.toml"
        | "rustfmt.toml"
        | ".rustfmt.toml"
        | "clippy.toml" => "rust",
        "go.mod" | "go.sum" | "go.work" | "go.work.sum" => "go",
        "gemfile" | "gemfile.lock" => "gemfile",
        "deno.json" | "deno.jsonc" | "deno.lock" => "deno",
        "chart.yaml" | "chart.lock" => "helm",
        "nuget.config" => "nuget",
        ".gitignore" | ".gitattributes" | ".gitmodules" | ".gitkeep" | ".mailmap" | ".git-blame-ignore-revs" => "git",
        ".editorconfig" => "editorconfig",
        ".env" => "tune",
        _ if starts(".env.") => "tune",
        ".vimrc" | ".gvimrc" | "_vimrc" => "vim",
        ".bashrc" | ".zshrc" | ".profile" | ".bash_profile" | ".zprofile" | ".bash_aliases" => "console",
        "jsconfig.json" => "jsconfig",
        _ if starts("tsconfig") && name.ends_with(".json") => "tsconfig",
        _ if starts("vite.config.") || starts("vitest.config.") => "vite",
        _ if starts(".eslintrc") || starts("eslint.config.") || name == ".eslintignore" => "eslint",
        _ if starts(".prettierrc") || starts("prettier.config.") || name == ".prettierignore" => "prettier",
        _ if starts("tailwind.config.") => "tailwindcss",
        _ if starts("readme") => "readme",
        _ if starts("license") || starts("licence") || starts("copying") || starts("unlicense") => "license",
        _ if starts("changelog") || name == "changes.md" || name == "history.md" => "changelog",
        _ => return None,
    })
}

fn by_ext(ext: &str) -> Option<&'static str> {
    Some(match ext {
        "vue" => "vue",
        "js" | "mjs" | "cjs" => "javascript",
        "ts" | "mts" | "cts" => "typescript",
        "jsx" => "react",
        "tsx" => "react_ts",
        "svelte" => "svelte",
        "astro" => "astro",
        "rs" => "rust",
        "cs" | "csx" => "csharp",
        "csproj" | "sln" | "slnx" | "vcxproj" | "vbproj" | "props" | "targets" | "vb" => "visualstudio",
        "fs" | "fsi" | "fsx" | "fsproj" => "fsharp",
        "cshtml" | "razor" => "razor",
        "xaml" | "axaml" => "xaml",
        "nupkg" | "nuspec" => "nuget",
        "c" => "c",
        "h" => "h",
        "cpp" | "cc" | "cxx" | "c++" | "ino" => "cpp",
        "hpp" | "hh" | "hxx" | "h++" | "inl" => "hpp",
        "m" | "mm" => "objective-c",
        "json" | "jsonc" | "json5" | "jsonl" | "ndjson" => "json",
        "html" | "htm" | "xhtml" => "html",
        "css" => "css",
        "scss" | "sass" => "sass",
        "less" => "less",
        "styl" => "stylus",
        "md" | "markdown" => "markdown",
        "mdx" => "mdx",
        "mmd" | "mermaid" => "mermaid",
        "py" | "pyw" | "pyi" => "python",
        "ipynb" => "jupyter",
        "go" => "go",
        "java" => "java",
        "class" => "javaclass",
        "jar" | "war" => "jar",
        "kt" | "kts" => "kotlin",
        "gradle" => "gradle",
        "groovy" => "groovy",
        "scala" | "sc" | "sbt" => "scala",
        "clj" | "cljs" | "cljc" | "edn" => "clojure",
        "swift" => "swift",
        "rb" | "rake" | "gemspec" => "ruby",
        "php" => "php",
        "dart" => "dart",
        "lua" => "lua",
        "sh" | "bash" | "zsh" | "fish" | "bat" | "cmd" => "console",
        "ps1" | "psm1" | "psd1" => "powershell",
        "yml" | "yaml" => "yaml",
        "toml" => "toml",
        "xml" | "xsd" | "xsl" | "xslt" | "plist" | "resx" | "manifest" => "xml",
        "svg" => "svg",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "ico" | "tif" | "tiff" | "avif" | "heic" | "icns" => "image",
        "lock" => "lock",
        "ini" | "cfg" | "conf" | "config" | "properties" | "reg" => "settings",
        "env" => "tune",
        "txt" | "rtf" | "text" => "document",
        "pdf" => "pdf",
        "zip" | "tar" | "gz" | "tgz" | "7z" | "rar" | "xz" | "bz2" | "zst" => "zip",
        "db" | "sqlite" | "sqlite3" | "sql" | "psql" | "mdb" => "database",
        "log" => "log",
        "ttf" | "otf" | "woff" | "woff2" | "eot" => "font",
        "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" | "opus" => "audio",
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "m4v" => "video",
        "graphql" | "gql" => "graphql",
        "prisma" => "prisma",
        "tf" | "tfvars" => "terraform",
        "hcl" => "hcl",
        "nix" => "nix",
        "zig" => "zig",
        "ex" | "exs" | "heex" => "elixir",
        "erl" | "hrl" => "erlang",
        "hs" | "lhs" => "haskell",
        "ml" | "mli" => "ocaml",
        "r" | "rmd" => "r",
        "jl" => "julia",
        "pl" | "pm" => "perl",
        "proto" => "proto",
        "wasm" | "wat" => "webassembly",
        "pem" | "key" | "pub" | "asc" | "gpg" => "key",
        "crt" | "cer" | "der" | "p12" | "pfx" => "certificate",
        "exe" | "msi" => "exe",
        "dll" | "so" | "dylib" | "lib" | "a" => "dll",
        "csv" | "tsv" | "xls" | "xlsx" | "ods" => "table",
        "doc" | "docx" | "odt" => "word",
        "ppt" | "pptx" | "odp" => "powerpoint",
        "diff" | "patch" => "diff",
        "tex" | "bib" | "sty" | "cls" => "tex",
        "vim" => "vim",
        "asm" | "s" | "nasm" => "assembly",
        "http" | "rest" => "http",
        "sol" => "solidity",
        "f" | "f90" | "f95" | "for" => "fortran",
        "cob" | "cbl" => "cobol",
        "lisp" | "lsp" | "el" => "lisp",
        "rkt" => "racket",
        "cr" => "crystal",
        "nim" => "nim",
        "gleam" => "gleam",
        "odin" => "odin",
        "v" => "vlang",
        _ => return None,
    })
}

type Cache = Arc<Mutex<HashMap<(&'static str, u32), Option<TextureHandle>>>>;

/// Draw a bundled SVG into `rect`, snapped to whole pixels so small icons stay crisp.
/// With `tint`, the SVG is a single-colour mark and its coverage is painted in that colour.
/// Returns false when the SVG could not be rasterised.
fn paint_svg(painter: &Painter, rect: Rect, name: &'static str, svg: &[u8], tint: Option<Color32>) -> bool {
    let ppp = painter.pixels_per_point();
    let side = rect.width().min(rect.height());
    let px = (side * ppp).round().clamp(1.0, 512.0) as u32;
    let Some(texture) = texture(painter.ctx(), name, svg, px, tint.is_some()) else {
        return false;
    };
    let size = px as f32 / ppp;
    let target = Rect::from_center_size(rect.center(), egui::vec2(size, size)).round_to_pixels(ppp);
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(texture.id(), target, uv, tint.unwrap_or(Color32::WHITE));
    true
}

fn texture(ctx: &Context, name: &'static str, svg: &[u8], px: u32, mask: bool) -> Option<TextureHandle> {
    // Clone the handle out first: loading a texture locks the context, as `data_mut` does.
    let cache = ctx.data_mut(|d| d.get_temp_mut_or_default::<Cache>(Id::unique("gitcrow-logos")).clone());
    let mut cache = cache.lock().unwrap();
    cache
        .entry((name, px))
        .or_insert_with(|| {
            let image = rasterize(svg, px, mask)?;
            Some(ctx.load_texture(format!("logo-{name}-{px}"), image, TextureOptions::LINEAR))
        })
        .clone()
}

/// Render an SVG to a `px`×`px` premultiplied image, centred and scaled to fit.
/// A `mask` keeps only coverage (as white), for tinting single-colour marks.
fn rasterize(svg: &[u8], px: u32, mask: bool) -> Option<ColorImage> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(svg, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let scale = px as f32 / size.width().max(size.height());
    let dx = (px as f32 - size.width() * scale) / 2.0;
    let dy = (px as f32 - size.height() * scale) / 2.0;
    let mut pixmap = tiny_skia::Pixmap::new(px, px)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale).post_translate(dx, dy),
        &mut pixmap.as_mut(),
    );
    let size = [px as usize, px as usize];
    Some(if mask {
        let white: Vec<u8> = pixmap
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[3]; 4])
            .collect();
        ColorImage::from_rgba_premultiplied(size, &white)
    } else {
        ColorImage::from_rgba_premultiplied(size, pixmap.data())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOSTS: [Host; 8] = [
        Host::GitHub,
        Host::GitLab,
        Host::Bitbucket,
        Host::Azure,
        Host::Codeberg,
        Host::Forgejo,
        Host::Gitea,
        Host::SourceHut,
    ];

    #[test]
    fn maps_names_and_extensions() {
        for (path, icon) in [
            ("src/App.vue", "vue"),
            ("web/index.JS", "javascript"),
            ("types/api.d.ts", "typescript-def"),
            ("src/main.rs", "rust"),
            ("Program.cs", "csharp"),
            ("App.csproj", "visualstudio"),
            ("package.json", "nodejs"),
            ("tsconfig.build.json", "tsconfig"),
            ("docs/flow.mmd", "mermaid"),
            ("public/index.html", "html"),
            ("config/app.json", "json"),
            ("Dockerfile", "docker"),
            ("Cargo.toml", "rust"),
            ("README.md", "readme"),
            (".gitignore", "git"),
            (".env.local", "tune"),
        ] {
            assert_eq!(file_logo(path), Some(icon), "{path}");
        }
        assert_eq!(file_logo("notes"), None);
        assert_eq!(file_logo(".hidden"), None);
    }

    #[test]
    fn every_mapped_icon_is_bundled() {
        // A name the mapping produces without a bundled SVG would silently fall back.
        let source = include_str!("logos.rs");
        let start = source.find("fn by_name").unwrap();
        let end = source.find("type Cache").unwrap();
        for icon in source[start..end]
            .split("=> \"")
            .skip(1)
            .filter_map(|s| s.split('"').next())
        {
            assert!(file_svg(icon, true).is_some(), "missing bundled icon {icon}");
            assert!(file_svg(icon, false).is_some(), "missing bundled icon {icon}");
        }
    }

    #[test]
    fn bundled_svgs_rasterize() {
        for (name, svg) in FILE_SVGS {
            assert!(rasterize(svg, 16, false).is_some(), "{name}");
        }
        for host in HOSTS {
            let mask = host.brand(&Theme::dark()).is_some();
            let image = rasterize(host.svg().1, 16, mask).unwrap_or_else(|| panic!("{}", host.name()));
            assert!(image.pixels.iter().any(|p| p.a() > 0), "{} rendered empty", host.name());
        }
    }

    #[test]
    fn recognises_hosts() {
        assert_eq!(Host::from_host("github.com"), Some(Host::GitHub));
        assert_eq!(Host::from_host("ssh.github.com"), Some(Host::GitHub));
        assert_eq!(Host::from_host("gitlab.company.io"), Some(Host::GitLab));
        assert_eq!(Host::from_host("bitbucket.org"), Some(Host::Bitbucket));
        assert_eq!(Host::from_host("ssh.dev.azure.com"), Some(Host::Azure));
        assert_eq!(Host::from_host("contoso.visualstudio.com"), Some(Host::Azure));
        assert_eq!(Host::from_host("codeberg.org"), Some(Host::Codeberg));
        assert_eq!(Host::from_host("git.sr.ht"), Some(Host::SourceHut));
        assert_eq!(Host::from_host("git.example.com"), None);
    }
}
