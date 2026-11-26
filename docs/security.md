# Security verification — 26 November 2026

This is a development alpha. **Do not label it vulnerability-free or release-ready.** `Cargo.lock` records the exact resolved dependency graph.

## Attack surface after the native rewrite

The Tauri shell and Nuxt frontend are gone, and with them:

- the system webview,
- the JavaScript/npm dependency graph (including the earlier `braces` and `node-forge` advisories),
- the IPC command layer and its CSP.

The UI is Rust code linked into the same process as the backend, and it calls `Workspace::dispatch` directly. Nothing loads remote content. Repository text, Git output and terminal output are drawn as glyphs and never interpreted as markup.

## Dependency findings

`cargo audit --deny warnings` reports **no vulnerabilities**. Updating to the latest compatible releases removed three advisories that affected the first native build:

- RUSTSEC-2026-0459, bundled SQLite: fixed by rusqlite 0.43 / libsqlite3-sys 0.40.
- RUSTSEC-2026-0384, tokio: fixed by 1.54.1+.
- RUSTSEC-2026-0592, url: fixed by 2.5.9+.

Two unmaintained crates were removed:

- `chrono`, replaced by `jiff`.
- `ttf-parser`, removed by moving to egui 0.37's font stack.

Three **unmaintained** warnings remain. They are recorded with their reasons in `.cargo/audit.toml`, so CI fails on any new finding but not on these:

| Advisory | Crate | Path | Why it remains |
| --- | --- | --- | --- |
| RUSTSEC-2026-0371 | `zbus_names` 4 | eframe → accesskit_unix (Linux only) | AT-SPI screen-reader bridge. Dropping it would remove Linux accessibility; waiting for AccessKit to move to zbus 6. |
| RUSTSEC-2026-0370 | `zvariant` 5 | same | same |
| RUSTSEC-2026-0372 | `zvariant_derive` 5 | same | same |

These are maintenance notices, not known vulnerabilities, and the code is compiled only into Linux builds. Recheck them whenever eframe or AccessKit is updated.

## System Git

This machine has Git 2.46.2.windows.1, which is affected by [Git's July 2025 security advisories](https://github.com/git/git/security/advisories), including [CVE-2025-48384](https://github.com/git/git/security/advisories/GHSA-vwqx-4fm8-6qc9). The app detects older patch levels and shows upgrade guidance. Development tests use only controlled local repositories. VijiGit never installs or upgrades system Git itself.

The detection accepts these patched maintenance releases, or anything newer: 2.43.7, 2.44.4, 2.45.4, 2.46.4, 2.47.3, 2.48.2, 2.49.1, 2.50.1. This list is a historical patch floor, not an assessment of future releases or advisories. Recheck Git advisories immediately before a release.

## Production release procedure

GitHub Actions publishes development prereleases as unsigned packages. Complete the following before distributing a signed production release.

1. Update to the latest compatible stable crates (`cargo update`) and run fmt, clippy and the full test suite on all three OSes.
2. Run `cargo audit --deny warnings`. Review every entry in `.cargo/audit.toml`, and remove any exception that is no longer needed.
3. Recheck Git advisories and the supported OS and GPU driver baselines.
4. Exercise real HTTPS/SSH credentials, signed commits, PTY behaviour and packaged builds on every target platform.
5. Configure signing and notarisation through CI secrets. Never commit signing keys.

Repository trust lets hooks, filters, helper programs, signing and terminals run with the user's OS permissions. It is a consent boundary, not a sandbox for trusted programs. Don't open unknown repositories with an outdated system Git. Revoking trust closes the active terminal and disables writes. It cannot undo code that already ran, or stop a Git operation that is already in progress.
