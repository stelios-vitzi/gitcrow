# VijiGit

A quiet, capable desktop Git client. Rust + Nuxt + SQLite, inside a Tauri 2 native shell for Windows, macOS and Linux.

VijiGit is an **unsigned development alpha**. The daily Git workflow is implemented; advanced merge/rebase/conflict tooling is tracked in [the backlog](docs/backlog.md). **Release security gates currently fail**; see [security findings](docs/security.md) and [validation status](docs/status.md).

## Run locally

Install Node.js 24 LTS, Rust 1.95+ (MSVC on Windows), a current stable Git, and the [Tauri system prerequisites](https://tauri.app/start/prerequisites/). Windows needs Visual Studio C++ Build Tools and WebView2. macOS needs Xcode command-line tools. Linux needs WebKitGTK 4.1 and native build dependencies.

```sh
npm ci
npm run dev
```

Open a repository or clone into a new directory. New repositories begin in inspection mode. Trust enables Git commands, hooks and tools. Existing credential helpers, SSH agents and signing configuration are used; temporary credential prompts appear when Git needs them. No Git credentials are stored in the preferences database.

`npm run dev:web` opens the browser preview at http://127.0.0.1:1420. Local filesystem/Git operations require the desktop app.

## Commands

| Command | Purpose |
| --- | --- |
| `npm run dev` | Native desktop development |
| `npm run dev:web` | Nuxt browser preview |
| `npm run generate` | Static frontend production build |
| `npm run build:debug` | Unsigned, unbundled desktop development executable |
| `npm run build` | Native production packages for the host platform |
| `npm run check` | Frontend types, Rust formatting, desktop compilation |
| `npm test` | Real Git integration/terminal tests and graph/diff unit tests |
| `npm run test:e2e` | Chrome UI tests with isolated IPC fixtures; no user repos changed |
| `npm run test:performance` | Generate 50,000 real commits and measure deep pagination |
| `npm run bindings` | Regenerate TypeScript DTOs from Rust |
| `cargo test --manifest-path src-tauri/Cargo.toml --test askpass_helper` | Verify Git invokes the real credential helper |
| `npm run audit` | npm + Rust warnings/advisories + Git patch-floor release gate |

Install `cargo-audit` with `cargo install cargo-audit --locked` before auditing. Browser tests use installed Chrome locally; CI installs Chromium. On a machine without Chrome, run `npx playwright install chromium` and set `CI=1` for the tests.

## Workflow

Open several repositories in tabs. Browse all commits, select a commit, then choose a changed file or toggle the full repository tree. Source is read-only and preserves exact contents. The diff toolbar switches unified/side-by-side views.

Local changes separates staged and unstaged files. Use `+`/`−` for whole files, or the hunk buttons for partial changes to existing text files. New, deleted, renamed and binary files use whole-file staging. Stale hunks are rejected and must be refreshed. Commit subject/body drafts persist per repository.

Pull is fast-forward only; it refuses divergent history and dirty working trees. Branch deletion is restricted to merged branches. No automatic stash, destructive reset or force push is performed. In-progress merge/rebase/cherry-pick states are detected and require terminal recovery in this milestone.

Preferences configures density, font size, diff layout, Git, shell and editor **executable paths** (without arguments). Git Bash is preferred on Windows, with PowerShell fallback; Unix uses `$SHELL`. Linux external-terminal launch uses `x-terminal-emulator`; macOS uses Terminal.app. Embedded terminals survive switching between terminal and log tabs, and close on repository switch or pane close.

Shortcuts: Ctrl/⌘ O opens a repository; Ctrl/⌘ Enter commits staged changes; Ctrl/⌘ comma opens preferences; Ctrl/⌘ backtick toggles the terminal. Escape dismisses dialogs. Arrow keys navigate commit history.

SQLite preferences and drafts live in Tauri's per-user app-data directory under `dev.vijigit.desktop/vijigit.sqlite` (platform-specific path). Repository contents and history are never copied into this database. Recent repositories are reopened explicitly; closing a tab preserves its draft.

## Structure

- `frontend/`: Nuxt application, design tokens, views, highlighting worker and UI tests.
- `src-tauri/`: Git process runner, workspace sessions, SQLite store, credentials bridge, PTY and native commands.
- `docs/`: specification, architecture, security, validation and milestone 2 backlog.

Build each platform on that platform. Windows artifacts are under `src-tauri/target/{debug,release}/`; production installers are under `release/bundle/`. macOS/Linux builds require their native toolchains and are not validated by a Windows-only local build. Signing and notarization are intentionally unconfigured until release credentials are supplied.
