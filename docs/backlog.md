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

- [x] Stashes section in the sidebar, alongside the existing dialog.
- [x] View a stash's file list and diff before applying it.
- [x] Partial stashes: selected paths (`stash push -- <paths>`), staged only (`--staged`), and `--keep-index`.
- [x] Apply with `--index` to restore the staged/unstaged split.
- [x] Create a branch from a stash.
- [x] Offer to autostash before switching branches, pulling, or rebasing on a dirty tree.

## 5. File and line history

- [x] Line-range history: select lines in the source or blame view and run `git log -L <start>,<end>:<path>`, showing each revision's diff for that range.
- [x] Blame the previous revision (re-blame at the commit's parent).
- [x] Blame options: ignore whitespace and detect moved or copied lines (`-w -M -C`).
- [x] Blame the working copy.
- [x] Inline per-revision diff in file history, "Restore file to this version", and "Open file at revision".
- [x] History filters for author, date, path, and content (`-S` / `-G`), in addition to the existing message `--grep`.

## 6. Git Flow

- [x] Native implementation on the existing merge, tag, and conflict machinery, with no dependency on the `git-flow` CLI. Settings live in the standard `gitflow.*` config keys so the CLI stays compatible.
- [x] Init dialog: main and develop branches; feature, bugfix, release, hotfix, and support prefixes; version tag prefix.
- [x] Start and finish feature, bugfix, release, and hotfix branches. Release and hotfix finish merges into main, tags, merges back into develop, deletes the branch, and optionally pushes.
- [x] Resumable multi-step finish: persist progress so **Review** can continue after a conflict, as it does for merge and rebase.
- [x] Group branches by flow prefix in the sidebar; Git Flow actions in the command palette.

## 7. Built-in updater

- [x] Check GitHub Releases on startup and every N hours, plus a manual "Check for updates" in Preferences and the command palette. `updater.rs` lists `/releases` and filters, so pre-releases are visible to the pre-release channel.
- [x] Stable and pre-release channels, auto-download or notify-only, and "skip this version". Settings and the last-check time live in the SQLite preferences.
- [x] Select the asset by OS, architecture and install kind (MSI, `.pkg`, portable zip/tarball, Linux user/system), and verify it against `SHA256SUMS`.
- [x] `SHA256SUMS` is signed with minisign in the release workflow and verified against `GITCROW_UPDATE_PUBLIC_KEY`, compiled in at build time. Builds without a key only notify and never install.
- [x] Portable Windows builds rename the running exe aside and drop in the new one; portable macOS builds replace the whole `.app`. Both then offer a restart.
- [x] Update format: installed copies hand off to the MSI (`msiexec /passive`, same scope) or the `.pkg`; portable copies self-replace. Each installer writes an `install-source` marker that tells the updater which path to take.

## 8. Further client features

- [x] Submodules: list, init, update (recursive), sync, deinit, add (Tools → Submodules).
- [x] Git LFS: install, track/untrack patterns, list LFS files, fetch, pull, prune.
- [x] Bisect: start from History, mark good/bad/skip, show the first bad commit, reset.
- [x] Create patches (`format-patch` for commits, plain diffs for staged/unstaged changes) and apply them to the working tree, the index, with `--3way`, or as mailbox commits (`git am`).
- [x] Launch the configured `diff.tool` / `merge.tool` from file menus and the conflict list.
- [x] Image diffs: PNG, JPEG, GIF, WebP, BMP and ICO side by side, with dimensions and sizes. SVG keeps its text diff.
- [x] Rotating log file (1 MiB × 3, redacted), "Copy diagnostics" and "Open log folder" under Help.
- [x] Single instance: `gitcrow <path>` opens a tab in the running window through a token-authenticated loopback socket.
- [x] "Open in GitCrow" folder context menu, toggled in Preferences: an Explorer verb on Windows, a Finder Quick Action on macOS, a desktop entry on Linux.
- [x] Author avatars (opt-in, off by default): Gravatar by e-mail hash or the GitHub noreply avatar, cached on disk for seven days.

## Release gates

- [x] Remove the npm/Nuxt/webview dependency chain (native egui rewrite); Cargo audit is clean apart from the documented Linux accessibility exceptions in `.cargo/audit.toml`.
- [x] Installer packaging through `cargo xtask installer` / `package`: a WiX MSI with a per-user/all-users choice, a macOS `.pkg` with current-user/local-system domains, and a Linux `install.sh` with `--user` / `--system`, plus portable archives.
- [x] Recheck current upstream advisories: the patch floors now follow Git's November 10, 2026 security release (2.50.2, 2.51.3, 2.52.1–2.56.1). Upgrading the development machine's Git (currently 2.46.2) is still to do.
- [x] Packaged smoke tests: the CI `smoke` job installs and uninstalls both scopes on Windows, Linux and macOS (Apple Silicon and Intel) and runs `--smoke-test`. A local Windows per-user MSI install, smoke test and uninstall passed. The CI job has not run yet.
- [ ] Real Git credential-helper/SSH-agent/askpass and commit-signing interoperability on each OS (manual).
- [ ] Keyboard/screen-reader review and high-contrast OS checks (manual; AccessKit is enabled but not yet reviewed with real screen readers).
- [ ] Signing and notarization: xtask and CI sign with Authenticode, and with Developer ID plus notarization, when the certificate secrets exist (see the README). The certificates still have to be obtained, and installer identity checked on a signed build.

## Deliberate exclusions

Full source editing, arbitrary individual-line staging, provider pull requests and bundled Git remain out of scope. Automatic updates moved into Milestone 3. Files with unsupported encodings or platform-invalid names require external tools. Binary/new/deleted/renamed files stage as whole files.

# Milestone 4: working releases and everyday gaps

From a review on December 13, 2026. Items are listed in the suggested build order.

## 1. Broken now

- [x] Release workflow: `.github/workflows/desktop-release.yml` is invalid YAML at line 81 (the `printf '%s\n'` holds a real line break), so every run fails at once and no release exists. The updater and the README download link depend on it. Fixed in `fffdfb4`; no release has been run yet.
- [x] Bisect: the first bad commit is never shown on newer Git. The log line changed from `# first bad commit: [` to `# first 'bad' commit: [`, and `first_bad()` in `src/tools.rs` matches only the old form. Accept both. Fails in CI on Git 2.56.1, passes on 2.46.2. Fixed in `fffdfb4`.
- [x] Askpass: prompts could fail at random on Windows and macOS ("unable to read askpass response" in CI). Accepted connections inherited non-blocking mode from the listener, so a prompt that arrived a moment late was dropped. Real credential prompts were affected too.
- [ ] Run the packaged `smoke` job. It only runs for packaging builds (the release workflow), not for pushes to `main`, so the all-users Windows setup, macOS `.pkg` and Linux installers are still untested. The `desktop` jobs pass on all platforms.
- [x] Replace the Windows MSI with a setup `.exe`, like the other apps. The limited account that builds releases cannot use Windows Installer, so it could not test the MSI.
- [ ] Publish a first pre-release and test a real update end to end.

## 2. Missing features

- [x] Undo for commits, amends, resets (including the uncommitted changes they drop) and branch deletions, from the toast, the command palette or Ctrl+Z.
- [x] Drop and split in interactive rebase. Split pauses with the commit's changes uncommitted, to commit them in parts from **Local changes**.
- [x] Diff options: ignore whitespace, adjustable context (1 line to the whole file), and find in diff.
- [x] Ask for confirmation before merging one branch into another.
- [ ] Line staging. Currently a deliberate exclusion (see above); decide whether to bring it into scope.
- [ ] Open a commit, file or "create pull request" page on GitHub/GitLab in the browser. Links only, no provider API.
- [ ] Keyboard shortcuts for staging, fetch/pull/push, switching tabs and search, plus a shortcut list.
- [ ] Commit extras: co-authors, sign-off, commit templates, and skipping hooks.
- [ ] Filter boxes for sidebar branches and changed files.

Signing certificates, the screen-reader review and the manual credential/signing checks stay under the Milestone 3 release gates.
