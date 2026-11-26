# Milestone 2 and release follow-up

## Advanced Git operations

- [ ] Tag creation/deletion, lightweight/annotated variants and explicitly selected tag push.
- [x] Branch merge with conflict enumeration and continue/abort actions.
- [x] Rebase onto a selected branch with sequencer progress and continue/skip/abort.
- [ ] Interactive reorder/reword/squash/fixup with a validated plan, no shell editor interpolation.
- [x] Three-way conflict editor with base, ours, theirs, editable result, and explicit resolution.
- [x] Stash save/list/apply/pop/drop and branch creation from recovery history.
- [x] Repository initialization, remote management, and explicit push targets.
- [x] Recovery refs before rebase and before replacing a remote tip.
- [x] Explicit rewritten-history push with an exact force-with-lease and confirmation.

The real-Git workflow tests cover paused merge and rebase, workspace reopen, stale edits, restored staged and unstaged work, recovery refs, and rejected stale leases.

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
