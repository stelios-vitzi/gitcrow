# Architecture

## Process model

GitCrow is one native executable and one process. The UI uses egui 0.37 through eframe with the glow (OpenGL) renderer. egui is immediate-mode: it draws only when there is input, a background result arrives, or an animation is running. When idle it sleeps on the event loop. The ordinary system `git` binary is spawned for every Git operation, and a pseudo-terminal child is spawned when the embedded terminal is open.

glow was chosen over wgpu because it uses the least memory. On a Windows machine with an NVIDIA GPU, the release build sits at about 92 MB private memory with glow and about 570 MB with wgpu/DX12; DX12 loads several user-mode drivers, WARP and shader caches. Most of glow's figure is the vendor OpenGL driver, not the app.

`main.rs` first checks whether it was launched as Git's askpass helper and, if so, handles that request and exits. `--version` and `--smoke-test` (used by the packaged-install checks in CI) also exit straight away. Otherwise it calls `ui::run`.

`ui::run` first tries to hand its path argument to an already running GitCrow (`instance.rs`). The first instance listens on an ephemeral loopback port and writes `{port, token}` to `instance.json` in the data directory, readable only by the owner. A second launch connects, presents the token (compared in constant time), sends `Focus` or `Open(path)`, and exits. The running window opens the path in a tab and brings itself forward. The file is removed on exit.

## Backend boundary

`model.rs` defines the tagged `Request` union and the response DTOs. `Workspace::dispatch(request, cancel, progress)` runs one request synchronously and returns JSON. The UI calls it from short-lived worker threads (`ui/backend.rs`, 1 MiB stacks) and decodes the result into typed structs. Results come back over a channel and wake the UI with `request_repaint`.

Each kind of read (repository refresh, commit details, file/diff) carries its own ticket and an `AtomicBool` cancel flag:

- Starting a new read cancels the previous one, which kills its Git subprocess tree.
- A result whose ticket is out of date is dropped, so a late response never overwrites a newer selection.

Writes run one at a time with progress and cancellation. Refresh reads status, refs, stashes, Git Flow state and the first history page in parallel (`thread::scope`). History is refetched only when the refs fingerprint changes.

The UI never mutates state while it is being drawn. Views push `Intent`s, and the app applies them after the frame. Status and refs are polled every four seconds while the window is focused; regaining focus and explicit refresh reload the whole view. Polling deliberately avoids recursive filesystem watches over large worktrees.

## Repository sessions

Sessions expose opaque UUIDs, never caller-chosen working directories.

- Opening a repository canonicalises the selected path and detects bare and worktree state.
- One mutation mutex is shared per canonical common Git directory, so linked worktrees serialise against each other.
- Writes recheck trust after taking the lock, and still respect Git's own external locks.
- Hunk staging fingerprints the full diff (SHA-256), checks the generated patch, fingerprints again, then lets Git validate context and index during apply. The diff is recomputed with the context the user saw, never with whitespace ignored. `Hunk::standalone` gives both sides of the header the line number of the side being patched: `git apply` starts at the post-image line, which is wrong when earlier hunks are left out and could match an identical block elsewhere.
- Whole-file operations use literal pathspecs and explicit argument arrays. Commands are never passed through a shell.
- Git Flow (`flow.rs`) is implemented natively on the `gitflow.*` keys. A finish is a list of idempotent steps (checkout, merge, tag, delete, push) saved to `.git/gitcrow-flow.json` before each step, so a conflict pauses it and **Review** continues from the saved step.
- Autostash uses Git's own `--autostash` for pull, merge and rebase, which survives a conflict. Switches stash, switch and reapply with `--index`; on a conflict the stash is kept.
- Split in an interactive rebase (`rewrite.rs`) is `label`, `pick`, `break` in Git's todo list, because `edit` does not stop once its pick has paused on a conflict. At the break, a mixed reset to the label uncommits the changes; `Status::split` is read from the rebase's `done` file, so a split survives a restart. Parts keep the original author and date. Continue needs a clean tree and at least one part, and Abort first stages the commit's new files, because Git will not abort over untracked ones. The first commit of a repository cannot be split.
- Undo (`undo.rs`) keeps the last 20 commits, amends, resets and branch deletions in `gitcrow-undo.json` in the worktree's Git directory. An entry is offered only while HEAD and the branch are exactly where the operation left them (or the deleted branch is still missing), so overtaken entries are skipped. Before a mixed or hard reset drops changes to tracked files, `git stash create` saves them under `refs/gitcrow/recovery/reset-changes/`. Undoing a reset refuses to replace newer staged or working changes, and saves the undone tip as a recovery ref.
- Blame of the working copy reads the file through Git's clean filters, so it requires a trusted repository.

## Inspection

Inspection mode disables fsmonitor, untracked-cache writes, hooks, external diff, textconv and lazy fetch. Diff output has no pager or colour. Raw source is read with `cat-file`, without filters. Git's `safe.directory` enforcement stays on.

Repository text is only ever drawn as text. Source is limited to 4 MiB and command output to 32 MiB. The diff viewer skips syntax highlighting above 1 MiB and draws at most 2,000 columns per line.

## Local data and credentials

SQLite holds a versioned, transactional schema for preferences, recent repositories and trust, hidden notices, and drafts. Schema versions newer than the app are rejected. Secrets never enter these tables.

Git uses existing credential helpers and SSH agents. When it needs input, it runs the same GitCrow executable as an askpass helper. The handshake works like this:

- The parent passes the helper an ephemeral loopback endpoint and a random token through the child environment.
- The helper refuses any endpoint that is not loopback.
- The server validates the token and bounds the request size.
- The UI shows a one-time prompt, which times out after 240 s or can be cancelled.

Responses are never logged or saved, and responses containing newlines are rejected. The loopback listener exists only for the duration of the network operation.

## Tools

`tools.rs` holds the less common Git features, each as plain argument arrays over the same runner:

- **Submodules:** `submodule status` joined with `.gitmodules`; init, update (optionally recursive), sync, deinit and add. Submodule commands run with `protocol.ext.allow=never`.
- **LFS:** `.gitattributes` patterns and `git lfs ls-files`; install, track, untrack, fetch, pull and prune.
- **Bisect:** state read from `BISECT_LOG` and `refs/bisect/*`; start, mark and reset.
- **Patches:** `format-patch` for commits, `diff --binary` for staged or unstaged changes, an `apply --numstat` preview, then apply to the working tree, the index, with `--3way`, or with `git am --3way`. A paused `am` is an integration like merge and rebase, so **Review** continues or aborts it.
- **External tools:** `difftool` / `mergetool --no-prompt`, started detached, only when `diff.tool` / `merge.tool` is configured.
- **Image diffs:** `file_versions` reads both sides of a change (at most 16 MiB each), and `ui/images.rs` decodes raster formats into textures only when the diff fingerprint changes.

## Diagnostics

`log.rs` writes `logs/gitcrow.log` in the data directory. It rotates at 1 MiB and keeps two older files. Each line is passed through `git::redact`, and a panic hook records panics before the default handler runs. **Copy diagnostics** puts the version, OS, Git version, install kind and the log tail on the clipboard.

## Updates and network access

`http.rs` runs the system `curl` with `--proto =https --proto-redir =https`, size limits and timeouts. On Windows it prefers `System32\curl.exe`. No TLS stack is compiled into the app. Two features use it: the updater, and author avatars when the user turns them on.

`updater.rs` lists GitHub Releases (`/releases`, so pre-releases are visible) and picks the newest release for the chosen channel. It reads the `install-source` marker each installer writes to decide what to download: the setup `.exe` or `.pkg` for installed copies, the zip or tarball for portable ones. Before anything runs, it downloads `SHA256SUMS` and `SHA256SUMS.minisig`, verifies the signature with the minisign public key compiled in from `GITCROW_UPDATE_PUBLIC_KEY`, and checks the asset's hash against the signed list. Builds without a key only notify.

- **Windows setup:** run silently for the same users as the original install. The app exits so files can be replaced, and the setup opens it again.
- **pkg:** opened in Installer.app.
- **Portable Windows:** the running exe is renamed to `.old` (removed at the next start) and the new one is extracted in its place.
- **Portable macOS:** the whole `.app` bundle is swapped.

- **Linux `--user`:** the binary under `~/.local/lib` is replaced like a portable copy.

A Linux `--system` install only notifies, because replacing it needs root.

Avatars (`ui/avatars.rs`) are off by default. When on, a single worker fetches Gravatar by SHA-256 of the normalised e-mail with `d=404`, or the GitHub avatar for `users.noreply.github.com` addresses. Results, including misses, are cached on disk for seven days.

## Packaging

`xtask/` is a workspace member that is never a dependency of the app. `cargo xtask installer` builds the host OS installer and `cargo xtask package` the portable archive, both into `dist/`. `cargo xtask checksums` writes and optionally signs `SHA256SUMS`. All metadata comes from `[package.metadata.installer]` in `Cargo.toml`. Every installer lets the user choose "just me" or "all users", and that choice decides every location written:

- **Windows:** an Inno Setup wizard, `installer/windows/setup.iss`, with registry entries under `HKA`.
- **macOS:** `productbuild` with the current-user and local-system domains.
- **Linux:** `install.sh --user` or `--system`.

"Open in GitCrow" (`shell.rs`) is a per-user registration made from Preferences: `HKCU\Software\Classes\Directory[\Background]\shell\GitCrow` on Windows, a Quick Action in `~/Library/Services` on macOS, and a desktop entry in `~/.local/share/applications` on Linux. The Windows uninstaller removes the Explorer verb on uninstall.

## Terminal

portable-pty provides ConPTY on Windows and Unix PTYs elsewhere. The `vt100` crate parses output on the PTY reader thread. It then acknowledges the bytes, keeping at most 256 KiB in flight. The terminal also answers cursor-position and device-attribute queries, which shells like PowerShell and Git Bash wait for at startup.

The view paints the parsed screen with a 256-colour palette and has bounded scrollback. Input, resize and acknowledgement are scoped to one terminal. Each write rechecks that the repository is still trusted. Closing the pane or the tab shuts the child down.

## Presentation

The design follows `docs/mockups/gitcrow-sleek.html`. Colour tokens are written in OKLCH and converted to sRGB at startup for the light and dark themes. The palette is a soft blue-violet family defined in `ui/theme.rs`; its tests hold text at 4.5:1 and glyphs, graph lines and focus rings at 3:1 on every surface. Elevation uses layered soft shadows instead of outlines.

- **Fonts:** Geist and Geist Mono are embedded. OS fonts serve only as a fallback for symbols and scripts that Geist does not cover.
- **Icons:** SVG path data, flattened by a tiny built-in parser, so no SVG library is needed.
- **Window chrome:** Windows and Linux use a custom title bar with manual edge resizing. macOS keeps the native traffic lights over a full-size content view.

History loads 100 commits per page in topological order.

- **Graph layout** tracks pending parents through merges and rejoins. Each lane keeps its colour. The selected commit's lineage stays at full strength while the rest of the graph fades.
- **Lists and diffs** are virtualised: only visible rows are laid out.
- **File trees** (`ui/tree.rs`) share one component between the staged, unstaged, commit and full File Tree lists. Rows are rebuilt only when the file list changes; a collapsed folder is skipped by jumping over its range.
- **Highlighting** comes from a small table-driven lexer covering about a dozen language families, cached per document.

When the history is filtered by search, matching commits whose parents are filtered out may draw lanes that don't rejoin within the results.
