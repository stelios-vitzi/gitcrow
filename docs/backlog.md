# Milestone 2 and release follow-up

## Advanced Git operations

- [x] Tag creation/deletion, lightweight/annotated variants and explicitly selected tag push.
- [x] Branch merge with conflict enumeration and continue/abort actions.
- [x] Rebase onto a selected branch with sequencer progress and continue/skip/abort.
- [x] Interactive reorder/reword/squash/fixup with a validated plan and recovery ref.
- [x] Amend HEAD, cherry-pick, and revert from History, with mainline selection for merge commits.
- [x] Compare branches or commits, follow per-file history across renames, and jump from blame to the originating commit.
- [x] Create, open, and safely remove linked worktrees.
- [x] Three-way conflict editor with base, ours, theirs, editable result, and explicit resolution.
- [x] Stash save/list/apply/pop/drop and branch creation from recovery history.
- [x] Repository initialization, remote management, and explicit push targets.
- [x] Recovery refs before rebase and before replacing a remote tip.
- [x] Explicit rewritten-history push with an exact force-with-lease and confirmation.

The real-Git workflow tests cover paused merge and rebase, workspace reopen, stale edits, restored staged and unstaged work, recovery refs, and rejected stale leases.

# Milestone 3: full Git client

Items are listed in the suggested build order. Earlier sections provide storage and settings that later sections depend on.

## 1. Preference storage and resizable panes

- [x] Run ordered schema migrations in `store.rs` and migrate existing layout values.
- [x] Store window geometry and pane sizes in `ui_state`, with support for repository-scoped keys. Settings retain their own JSON record.
- [x] Add a reusable splitter with drag, double-click and Home reset, arrow-key adjustment, and size limits.
- [x] Persist sizes for the sidebar, history/detail, file list/diff, and terminal.
- [x] Debounce layout writes and flush pending changes on exit.
- [x] Restrict database file permissions to the owner (`0600` on Unix, owner-only ACL on Windows).
- [x] Back up a corrupt database, recreate it, and show the backup location at startup.
- [x] Secrets never go into SQLite; they belong in the OS keychain (section 2).

## 2. Settings: SSH, tokens, identity, Git config

- [x] Per-host HTTPS tokens in the OS keychain (`keyring`: Windows Credential Manager, macOS Keychain, Secret Service), supplied to Git through a scoped credential helper.
- [x] SSH key per host through `GIT_SSH_COMMAND` (`-i <key> -o IdentitiesOnly=yes`).
- [x] SSH key generation with `ssh-keygen`, public key display and copy.
- [x] SSH agent status, confirmation for unknown `known_hosts` entries, and a review dialog with recovery guidance when OpenSSH rejects a changed key.
- [x] Identity profiles (name, email, signing key) applied per repository through the existing identity configuration.
- [x] Commit signing settings (GPG or SSH, `commit.gpgsign`) and signature status in commit details.
- [x] Global and local Git config editor: default branch, pull strategy, autostash, line endings, proxy, external diff/merge tool.

## 3. Everyday operations

- [x] Discard working-tree changes per file and per hunk, and remove untracked files (`git clean`), with confirmation.
- [x] Reset to a commit (soft, mixed, hard), saving a recovery ref first.
- [x] Auto-fetch the active repository on a configurable interval, with an indicator when new remote commits arrive.
- [x] Add a path or extension to `.gitignore`.
- [x] Check out a remote branch with tracking in one action; prune deleted remote branches on fetch.

## 4. Stash

- [ ] Stashes section in the sidebar, alongside the existing dialog.
- [ ] View a stash's file list and diff before applying it.
- [ ] Partial stashes: selected paths (`stash push -- <paths>`), staged only (`--staged`), and `--keep-index`.
- [ ] Apply with `--index` to restore the staged/unstaged split.
- [ ] Create a branch from a stash.
- [ ] Offer to autostash before switching branches, pulling, or rebasing on a dirty tree.

## 5. File and line history

- [ ] Line-range history: select lines in the source or blame view and run `git log -L <start>,<end>:<path>`, showing each revision's diff for that range.
- [ ] Blame the previous revision (re-blame at the commit's parent).
- [ ] Blame options: ignore whitespace and detect moved or copied lines (`-w -M -C`).
- [ ] Blame the working copy.
- [ ] Inline per-revision diff in file history, "Restore file to this version", and "Open file at revision".
- [ ] History filters for author, date, path, and content (`-S` / `-G`), in addition to the existing message `--grep`.

## 6. Git Flow

- [ ] Native implementation on the existing merge, tag, and conflict machinery, with no dependency on the `git-flow` CLI. Settings live in the standard `gitflow.*` config keys so the CLI stays compatible.
- [ ] Init dialog: main and develop branches; feature, bugfix, release, hotfix, and support prefixes; version tag prefix.
- [ ] Start and finish feature, bugfix, release, and hotfix branches. Release and hotfix finish merges into main, tags, merges back into develop, deletes the branch, and optionally pushes.
- [ ] Resumable multi-step finish: persist progress so **Review** can continue after a conflict, as it does for merge and rebase.
- [ ] Group branches by flow prefix in the sidebar; Git Flow actions in the command palette.

## 7. Built-in updater

- [ ] Check GitHub Releases on startup and every N hours, plus a manual "Check for updates" in Preferences and the command palette. The release workflow publishes with `--prerelease --latest=false`, so `/releases/latest` never returns these builds: list `/releases` and filter, or change the workflow.
- [ ] Stable and pre-release channels, auto-download or notify-only, and "skip this version". Settings and last-check time stored in SQLite.
- [ ] Select the asset by OS and architecture, and verify it against `SHA256SUMS`.
- [ ] Sign release assets (minisign/ed25519) and verify with a public key compiled into the binary, so a compromised release cannot ship a matching checksum.
- [ ] Replace the running executable (`self_replace` on Windows) or the whole `.app` bundle on macOS, then offer a restart.
- [ ] Settle the update format together with installer packaging: self-replace for zip/tarball builds, or hand off to the MSI/`.pkg` installer.

## 8. Further client features

- [ ] Submodules (currently only detected).
- [ ] Git LFS.
- [ ] Bisect.
- [ ] Create and apply patches.
- [ ] Launch an external diff or merge tool.
- [ ] Image diffs.
- [ ] Rotating log file and "Copy diagnostics".
- [ ] Single instance: `vijigit <path>` opens a tab in the running window.
- [ ] "Open in VijiGit" from Explorer and Finder.
- [ ] Author avatars.

## Release gates

- [x] Remove the npm/Nuxt/webview dependency chain (native egui rewrite); Cargo audit is clean apart from the documented Linux accessibility exceptions in `.cargo/audit.toml`.
- [ ] Installer packaging for Windows/macOS/Linux (removed with the Tauri bundler).
- [ ] Upgrade development/verification Git and recheck current upstream advisories.
- [ ] Packaged smoke tests on macOS Intel/Apple Silicon and Linux; Windows installer test.
- [ ] Real Git credential-helper/SSH-agent/askpass and commit-signing interoperability on each OS.
- [ ] Keyboard/screen-reader review and high-contrast OS checks (AccessKit is enabled; not yet reviewed with real screen readers).
- [ ] Configure signing/notarization and verify installer identity.

## Deliberate exclusions

Full source editing, arbitrary individual-line staging, provider pull requests and bundled Git remain out of scope. Automatic updates moved into Milestone 3. Files with unsupported encodings or platform-invalid names require external tools. Binary/new/deleted/renamed files stage as whole files.
