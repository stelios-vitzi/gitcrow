# Milestone 2 and release follow-up

## Advanced Git operations

- [ ] Tag creation/deletion, lightweight/annotated variants and explicitly selected tag push.
- [ ] Branch merge with conflict enumeration and continue/abort actions.
- [ ] Rebase onto a selected branch with sequencer progress and continue/abort.
- [ ] Interactive reorder/reword/squash/fixup with a validated plan, no shell editor interpolation.
- [ ] Three-way conflict editor: base/ours/theirs/result, explicit save and resolved marking.
- [ ] Recovery refs before rewriting history and confirmations naming the exact affected refs.
- [ ] Explicit rewritten-history push using force-with-lease only.

Acceptance: fixtures cover successful and conflicting operations, preserved dirty work, aborted operations, recovery refs, rejected force-with-lease, and interruption/restart recovery. These are not exposed as nonfunctional buttons in milestone 1.

## Release gates

- [x] Remove the npm/Nuxt/webview dependency chain (native egui rewrite); Cargo audit is clean apart from the documented Linux accessibility exceptions in `.cargo/audit.toml`.
- [ ] Installer packaging for Windows/macOS/Linux (removed with the Tauri bundler).
- [ ] Upgrade development/verification Git and recheck current upstream advisories.
- [ ] Packaged smoke tests on macOS Intel/Apple Silicon and Linux; Windows installer test.
- [ ] Real Git credential-helper/SSH-agent/askpass and commit-signing interoperability on each OS.
- [ ] Keyboard/screen-reader review and high-contrast OS checks (AccessKit is enabled; not yet reviewed with real screen readers).
- [ ] Configure signing/notarization and verify installer identity.

## Deliberate exclusions

Full source editing, arbitrary individual-line staging, provider pull requests, bundled Git and automatic updates remain outside both specified milestones. Files with unsupported encodings or platform-invalid names require external tools. Binary/new/deleted/renamed files stage as whole files.
