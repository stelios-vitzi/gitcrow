# Architecture

## Process model

VijiGit is one native executable and one process. The UI uses egui 0.37 through eframe with the glow (OpenGL) renderer. egui is immediate-mode: it draws only when there is input, a background result arrives, or an animation is running. When idle it sleeps on the event loop. The ordinary system `git` binary is spawned for every Git operation, and a pseudo-terminal child is spawned when the embedded terminal is open.

glow was chosen over wgpu because it uses the least memory. On a Windows machine with an NVIDIA GPU, the release build sits at about 92 MB private memory with glow and about 570 MB with wgpu/DX12; DX12 loads several user-mode drivers, WARP and shader caches. Most of glow's figure is the vendor OpenGL driver, not the app.

`main.rs` first checks whether it was launched as Git's askpass helper and, if so, handles that request and exits. Otherwise it calls `ui::run`.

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
- Hunk staging fingerprints the full diff (SHA-256), checks the generated patch, fingerprints again, then lets Git validate context and index during apply.
- Whole-file operations use literal pathspecs and explicit argument arrays. Commands are never passed through a shell.
- Git Flow (`flow.rs`) is implemented natively on the `gitflow.*` keys. A finish is a list of idempotent steps (checkout, merge, tag, delete, push) saved to `.git/vijigit-flow.json` before each step, so a conflict pauses it and **Review** continues from the saved step.
- Autostash uses Git's own `--autostash` for pull, merge and rebase, which survives a conflict. Switches stash, switch and reapply with `--index`; on a conflict the stash is kept.
- Blame of the working copy reads the file through Git's clean filters, so it requires a trusted repository.

## Inspection

Inspection mode disables fsmonitor, untracked-cache writes, hooks, external diff, textconv and lazy fetch. Diff output has no pager or colour. Raw source is read with `cat-file`, without filters. Git's `safe.directory` enforcement stays on.

Repository text is only ever drawn as text. Source is limited to 4 MiB and command output to 32 MiB. The diff viewer skips syntax highlighting above 1 MiB and draws at most 2,000 columns per line.

## Local data and credentials

SQLite holds a versioned, transactional schema for preferences, recent repositories and trust, hidden notices, and drafts. Schema versions newer than the app are rejected. Secrets never enter these tables.

Git uses existing credential helpers and SSH agents. When it needs input, it runs the same VijiGit executable as an askpass helper. The handshake works like this:

- The parent passes the helper an ephemeral loopback endpoint and a random token through the child environment.
- The helper refuses any endpoint that is not loopback.
- The server validates the token and bounds the request size.
- The UI shows a one-time prompt, which times out after 240 s or can be cancelled.

Responses are never logged or saved, and responses containing newlines are rejected. The loopback listener exists only for the duration of the network operation.

## Terminal

portable-pty provides ConPTY on Windows and Unix PTYs elsewhere. The `vt100` crate parses output on the PTY reader thread. It then acknowledges the bytes, keeping at most 256 KiB in flight. The terminal also answers cursor-position and device-attribute queries, which shells like PowerShell and Git Bash wait for at startup.

The view paints the parsed screen with a 256-colour palette and has bounded scrollback. Input, resize and acknowledgement are scoped to one terminal. Each write rechecks that the repository is still trusted. Closing the pane or the tab shuts the child down.

## Presentation

The design follows `docs/mockups/vijigit-sleek.html`. Colour tokens are written in OKLCH and converted to sRGB at startup for the light and dark themes. Elevation uses layered soft shadows instead of outlines.

- **Fonts:** Geist and Geist Mono are embedded. OS fonts serve only as a fallback for symbols and scripts that Geist does not cover.
- **Icons:** SVG path data, flattened by a tiny built-in parser, so no SVG library is needed.
- **Window chrome:** Windows and Linux use a custom title bar with manual edge resizing. macOS keeps the native traffic lights over a full-size content view.

History loads 100 commits per page in topological order.

- **Graph layout** tracks pending parents through merges and rejoins. Each lane keeps its colour. The selected commit's lineage stays at full strength while the rest of the graph fades.
- **Lists and diffs** are virtualised: only visible rows are laid out.
- **Highlighting** comes from a small table-driven lexer covering about a dozen language families, cached per document.

When the history is filtered by search, matching commits whose parents are filtered out may draw lanes that don't rejoin within the results.
