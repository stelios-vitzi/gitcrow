# Implementation and validation status

Verified locally on Windows 11 on **26 November 2026**, using Rust 1.95, egui/eframe 0.37 and system Git 2.46.2.windows.1.

## Delivered

The milestone 1 development alpha now runs as a single native Rust executable. The Tauri shell and the Nuxt/Vue frontend have been removed. The interface follows the "sleek" mockup in `docs/mockups/gitcrow-sleek.html`, with light and dark themes.

Features:

- **Repositories:** tabs, open/clone, explicit trust, a command palette (Ctrl K), and SQLite preferences and drafts.
- **History:** pagination and virtualisation, a lane-coloured topology graph with lineage highlighting, and commit details with per-file stats.
- **Diffs:** unified, split and source views, syntax highlighting, word-level change marks, ignore whitespace, adjustable context, and find.
- **Changes:** file and hunk staging, subject/body commits.
- **Branches and remotes:** local and tracking branches; fetch, pull and push, with ahead/behind counts and publish-upstream.
- **Terminals:** embedded and external, plus an operation log, progress and cancellation.
- **Window:** pane, window and theme state persist between runs.

Status and refs refresh while the window is focused and when it regains focus. External ref changes reload history. A replaced read cancels its Git subprocess, and stale results are dropped. Bare repositories are history-only.

The advanced workflows include repository initialization, remote management, explicit push targets, tags, stashes, and recovery history. Merge, rebase, cherry-pick, and revert can pause for conflict resolution and resume after reopening the repository. The conflict editor displays Base, Ours, Theirs, and an editable text result. It also offers whole-side resolution. Interactive rebase supports reorder, reword, squash, fixup, split, and drop on a linear range of up to 100 commits. Rebase, amend, and lease-protected pushes save the previous tip as a local recovery ref.

Stashes appear in the sidebar and can be viewed file by file before applying. Saves can be limited to selected paths, staged changes (`--staged`) or keep the index (`--keep-index`). Applying restores the staged split with `--index`, and a stash can become a branch. Switching, pulling and rebasing on a dirty tree offer to autostash. Git Flow (init, then start and a resumable finish for feature, bugfix, release and hotfix branches) groups branches by prefix in the sidebar and is available from the command palette.

History also supports branch and commit comparisons, filters for author, date, path and content (`-S` / `-G`), rename-following file history with per-revision diffs, restore and open-at-revision, line-range history (`git log -L`) from the source or blame view, and blame with `-w -M -C`, re-blame at the previous revision, and blame of the working copy. The Worktrees dialog lists checkouts and can create, open, or remove linked worktrees.

## November 28: tools, updater and installers

Added:

- **Tools:** submodules, Git LFS, bisect, patch creation and application (including `git am`), external diff and merge tools.
- **Diffs and diagnostics:** image diffs, a rotating redacted log with Copy diagnostics.
- **Desktop integration:** single-instance hand-off (`gitcrow <path>`), the "Open in GitCrow" folder menu, opt-in author avatars.
- **Updates and packaging:** the signed built-in updater, and `cargo xtask` installers for all three OSes.

Verified on Windows 11:

- **Tests:** `cargo test --workspace` and `cargo test --no-default-features` pass. That is 44 Git workflow tests, including new bisect, patch round-trip and submodule tests, plus unit tests for tools, the log, instance hand-off, updater version ordering, asset choice and minisign verification against a real key, and avatar URLs.
- **Lint:** `cargo fmt --check` and `cargo clippy --workspace --all-targets -- -D warnings` are clean.
- **Packaging:** `cargo xtask installer` (WiX 5.0.2) built `gitcrow-0.2.0-windows-x64.msi`, and `cargo xtask package` built the portable zip.
- **Per-user MSI:** a silent per-user install needed no elevation and installed to `%LOCALAPPDATA%\Apps\GitCrow` with the Start-menu shortcut. The installed copy's `--smoke-test` reported `Msi { per_user: true }`, and the uninstall removed the files and the shortcut.
- **Explorer menu:** the "Open in GitCrow" registry entry was registered and removed by an ignored round-trip test.

Not verified here:

- The all-users MSI, the macOS `.pkg` and Quick Action, and the Linux `install.sh` and desktop entries. They are covered by the new CI `smoke` job, which has not run yet.
- A real update end to end, which needs a signed release.
- A live visual pass over the new dialogs.

## History and worktree validation

- All 38 Windows release-profile tests passed. They cover interactive rebase with conflict recovery after reopening, amend with partially staged changes, cherry-pick and revert, snapshot comparison, rename-following history, blame, and worktree removal safeguards.
- The 50,000-commit test passed separately. Its deep history page loaded in about 158 ms. Formatting and Clippy passed.
- The new dialogs still need live visual checks and native macOS and Linux smoke tests.

## November 27 workflow validation

- Windows release-profile suite: 32 tests passed, including packaged askpass and the PTY lifecycle.
- The divergent-branch fixture verifies stash, conflict, reopen, resolve, continue, restore staged and unstaged changes, and push. Other fixtures cover merge abort, stale stash selection, remote setup, and stale lease rejection.
- The separate 50,000-commit fixture passed. Deep-page backend latency was about 158 ms.
- Formatting and Clippy passed. The new dialogs still need live visual checks and native macOS and Linux smoke tests.

## November 26 baseline validation

| Check | Local result |
| --- | --- |
| Backend integration tests (`cargo test`) | 19 passed: 17 Git workflow tests, PTY lifecycle, real askpass helper invoked by Git from a path with spaces |
| Unit tests | 8 passed: credential bridge, diff parsing and split pairing, source numbering, graph merge lanes and lineage, highlighter, icon path parser, date phrasing |
| `cargo fmt --check`, `cargo clippy --all-targets` | Clean |
| `cargo audit --deny warnings` | No vulnerabilities; 3 documented "unmaintained" warnings (see [security.md](security.md)) |
| Windows release executable | Built (8.4 MB), run against this repository and a scratch repository, visually checked. Covered: dark and light themes, history and graph, commit details and diff, Changes view, palette with keyboard navigation, Preferences, trust flow, embedded Git Bash terminal |
| Memory (Windows, release, this repository open) | About 92 MB private / 87 MB working set, 14 threads; idle CPU about 1–2 % with the terminal open |
| Real 50,000-commit fixture | Not re-run after the UI rewrite (the backend paging code is unchanged; previously ~159 ms at offset 40,000) |
| macOS/Linux native builds and smoke tests | Not run locally; CI builds and tests all three OSes |

Most of the memory figure is the GPU vendor's OpenGL driver. On the test machine, the NVIDIA driver DLLs alone map about 140 MB of images, and the app's own heap is a small fraction. The wgpu/DX12 renderer was measured at about 570 MB on the same machine, so glow is used on every platform. The previous Tauri build ran a WebView2 browser process tree on top of the Rust process.

The Git tests cover:

- **History shapes:** empty history, detached HEAD, merge-parent inspection, linked worktrees.
- **Staging:** initial staging/unstaging, hunk stage/unstage, stale patches, literal pathspecs, rename/binary handling.
- **File contents:** Unicode/space filenames, CRLF preservation.
- **Remotes:** local clone, fetch, push and pull.
- **Failures and safety:** conflict detection, index locks, failed pre-commit hooks, process-tree cancellation, and disabled untrusted fsmonitor/textconv/signature verification.

## Artifacts

`cargo build --release` produces `target/release/gitcrow` (`gitcrow.exe` on Windows; it carries the app icon). `cargo xtask installer` and `cargo xtask package` write release assets to `dist/`:

| OS | Installer | Portable |
| --- | --- | --- |
| Windows | `gitcrow-<v>-windows-x64-setup.exe` | `gitcrow-<v>-windows-x64.zip` |
| macOS | `gitcrow-<v>-macos-universal.pkg` | `gitcrow-<v>-macos-universal.tar.gz` |
| Linux | `gitcrow-<v>-linux-x64-installer.tar.gz` (+ `.run` with makeself) | `gitcrow-<v>-linux-x64.tar.gz` |

Tagged builds publish a GitHub release with `SHA256SUMS` and `SHA256SUMS.minisig`. A release is stable only when the tag has no suffix and the minisign key is configured; otherwise it is a pre-release.

## Known limits

- Source inspection is limited to 4 MiB and general Git output to 32 MiB. Diff highlighting stops at 1 MiB. Non-UTF-8 names and unsupported path forms need external tools. New, deleted, renamed and binary files are staged as whole files.
- External programs don't take part in GitCrow's per-repository mutex, so they can change a repository between two Git operations. The resulting errors ask for a refresh and retry.
- Commit drafts are saved about 0.5 s after typing stops, and again on exit. If the process is killed inside that window, the last keystrokes can be lost.
- Trusting a repository is consent, not a sandbox. Revoking trust can't undo hooks or tools that already ran. A cancelled clone may leave a partial directory for the user to inspect.
- Code signing and notarisation run only when the certificate secrets are configured. Until then, Windows SmartScreen and macOS Gatekeeper warn on first launch.
- The updater installs only in builds compiled with `GITCROW_UPDATE_PUBLIC_KEY`; other builds just notify. Updates and avatars need `curl` on `PATH`. It ships with Windows 10 1803+ and macOS, and most Linux distributions have it.
- External diff and merge tools must be configured in Git (`diff.tool` / `merge.tool`).
