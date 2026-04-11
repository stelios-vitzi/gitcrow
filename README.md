# Vijigit

Desktop Git client built with **Vue 3**, **Tauri 2**, **Tailwind CSS**, and **Rust**.

## Development (Windows)

1. Install [Rust](https://www.rust-lang.org/tools/install) (rustup). This repo pins the toolchain in [`rust-toolchain.toml`](rust-toolchain.toml) (currently 1.88) so `cargo` uses a compatible compiler for dependencies.
2. Install Node.js LTS and run `npm install` in the project root.
3. **Run the app:** `npm run tauri dev` — starts Vite on port 1420 and the native shell.
4. **Web-only UI (no IPC):** `npm run dev` — useful for layout work; Tauri commands will fail gracefully.
5. **Tests:** `npm run test` (Vitest), `cd src-tauri && cargo test` (Rust).

See the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for WebView2 on Windows and other platform notes.

## Project layout

- [`src/`](src/) — Vue app (components, composables, locales, styles).
- [`src-tauri/`](src-tauri/) — Rust backend, SQLite migrations, Tauri config.
- [`design_vijigit/`](design_vijigit/) — UI reference and design tokens.
