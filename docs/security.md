# Security verification — 28 November 2026

GitCrow is new software. **Do not label it vulnerability-free.** `Cargo.lock` records the exact resolved dependency graph.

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

This machine has Git 2.46.2.windows.1. It is affected by [Git's July 2025 security advisories](https://github.com/git/git/security/advisories), including [CVE-2025-48384](https://github.com/git/git/security/advisories/GHSA-vwqx-4fm8-6qc9). It is also affected by the six CVEs fixed on 10 November 2026, including CVE-2026-111760: code execution during a recursive clone of a malicious repository with submodules. All versions back to 2.27 were affected, and only 2.50 and newer received fixes. The app detects older patch levels and shows upgrade guidance. Development tests use only controlled local repositories. GitCrow never installs or upgrades system Git itself.

The detection accepts these patched releases, or anything newer: 2.50.2, 2.51.3, 2.52.1, 2.53.1, 2.54.1, 2.55.1, 2.56.1 (Git for Windows 2.56.1.windows.1). Anything older than 2.50 is flagged. This list is a patch floor as of 28 November 2026, not an assessment of future releases or advisories. Recheck Git advisories immediately before a release.

Submodule commands run with `protocol.ext.allow=never`. They still clone and check out whatever the superproject points at, so an outdated Git with untrusted submodules is the riskiest combination.

## Network access, updates and local endpoints

The app makes no network requests of its own except these two. Both go through the system `curl`, HTTPS only, including redirects:

- **Update checks:** GitHub's releases API, on start-up and then on the configured interval (default 24 h). Each request reveals the user's IP address and the fact that GitCrow is installed. Set Preferences → Updates → Check every to 0 to check only when asked.
- **Author avatars:** off by default. When enabled, every distinct author e-mail is sent to Gravatar as a SHA-256 hash, or to GitHub as the noreply username. This reveals which authors a user is browsing to those services. Results are cached for seven days.

**Update trust model.** An update installs only when all of these hold:

1. `SHA256SUMS.minisig` verifies against the ed25519 public key compiled into the running binary.
2. The downloaded asset's SHA-256 is listed in the verified `SHA256SUMS`.
3. The asset name matches the current OS, architecture and install kind.

GitHub, the TLS chain and the release page are therefore not trusted on their own. Someone who can publish a release still cannot ship an update without the minisign secret key. Builds made without `GITCROW_UPDATE_PUBLIC_KEY` never install updates. Keep the secret key offline or in the `MINISIGN_SECRET_KEY` Actions secret only. Rotating it requires shipping a build with the new public key first. Authenticode and Developer ID signatures are additional checks applied by the OS, not by the updater.

**Single instance.** The instance listener binds to `127.0.0.1` on an ephemeral port. Its port and a random token (two v4 UUIDs) are in an owner-only file. Requests without the token are dropped. A request can only focus the window or open a path in a tab, which is then subject to the normal trust flow.

**Logs** are redacted with the same filter as the operation log, which removes credentials embedded in URLs. They hold paths and Git command lines, so review **Copy diagnostics** output before posting it publicly.

## Production release procedure

Releases have signed update checksums, but their Windows packages have no code-signing certificate. Work through the following for each stable release.

1. Update to the latest compatible stable crates (`cargo update`) and run fmt, clippy and the full test suite on all three OSes.
2. Run `cargo audit --deny warnings`. Review every entry in `.cargo/audit.toml`, and remove any exception that is no longer needed.
3. Recheck Git advisories and the supported OS and GPU driver baselines.
4. Exercise real HTTPS/SSH credentials, signed commits, PTY behaviour and packaged builds on every target platform.
5. Configure signing and notarisation through CI secrets (`WINDOWS_CERTIFICATE`, `MACOS_CERTIFICATE`, the Apple notarisation secrets) and the minisign key (`GITCROW_MINISIGN_SECRET_KEY`, plus the `GITCROW_UPDATE_PUBLIC_KEY` variable, in `desktop-builder`). Never commit signing keys.

Repository trust lets hooks, filters, helper programs, signing and terminals run with the user's OS permissions. It is a consent boundary, not a sandbox for trusted programs. Don't open unknown repositories with an outdated system Git. Revoking trust closes the active terminal and disables writes. It cannot undo code that already ran, or stop a Git operation that is already in progress.
