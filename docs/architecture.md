# Architecture

## Boundaries

Nuxt is a client-only static application embedded in Tauri's OS webview. It has no production HTTP server or Node runtime. Rust owns filesystem access, system Git, SQLite, credentials and PTYs. Custom commands are exposed only to the local main webview; dialog permissions are limited to folder selection. CSP disallows remote scripts, frames and network resources.

`model.rs` defines the tagged Request union and response DTOs. `npm run bindings` generates frontend declarations; the frontend maps each operation to a concrete return type. `rpc` handles short requests on a blocking pool. `begin` allocates an operation ID and worker thread; `operation` events deliver bounded diagnostics and final structured results. The frontend registers listeners before starting work and handles completion arriving before the start response. Cancellation terminates Git and its process tree/group.

Sessions expose opaque UUIDs, never frontend-authorized working directories. Opening canonicalizes the selected repository, discovers bare/worktree state and shares a mutation mutex by canonical common Git directory, including linked worktrees. Writes are serialized, recheck trust after acquiring the lock, and respect Git's own external locks. Hunk staging compares a full-diff SHA-256 fingerprint, checks the generated patch, compares again, then lets Git validate context/index during apply. Whole-file operations use literal pathspecs and explicit argument arrays.

The frontend has independent request generations and abort controllers for repository refresh, commit details and files. Replaced reads cancel their Rust subprocesses through operation IDs; generation checks also prevent late responses from overwriting a newer selection. Writes and network work have progress/cancellation. Status and refs are polled every four seconds while visible; changed HEAD/ref OIDs refresh history. Window focus and explicit refresh reload the full view. Polling intentionally avoids recursive filesystem watches over large worktrees.

## Inspection

Inspection disables fsmonitor, untracked cache writes, hooks, external diff, textconv and lazy fetch. Diff output has no pager/color; raw source uses cat-file without filters. Git's safe.directory enforcement remains enabled. Repository-derived text is rendered as text; only bundled Shiki-generated escaped highlighting enters HTML. Non-UTF-8 filenames report an explicit error. Source is bounded to 4 MiB; command output to 32 MiB. Very large outputs require narrower inspection or external tools.

## Local data and credentials

SQLite has a versioned transactional v1 schema for preferences, recent paths/trust and drafts. Forward schema versions are rejected. Each user has a separate database in the OS app-data directory. Secrets never enter these tables.

Git uses existing credential helpers and SSH agents. When necessary it invokes the same VijiGit executable as an askpass helper, passing an ephemeral loopback endpoint and random token through the child environment. The helper validates the loopback address; the server validates the token and bounds the request. Rust emits a credential prompt and waits for a one-time response with cancellation/timeout. Responses are never logged/persisted; newline-bearing responses are rejected. The loopback listener exists only for the network operation and is not an application HTTP API.

## Terminals and presentation

portable-pty provides ConPTY/Unix PTYs; xterm.js renders output without enabling clipboard or custom link execution. The PTY has a 256 KiB outstanding-output budget with acknowledgement after xterm parsing, plus bounded scrollback. Input/resize/ack channels are scoped to terminal IDs; writes recheck trust. Dropping a pane/session shuts down its child.

History loads 100 commits per request in topological order. Lane layout tracks pending parents and merges/rejoins; the DOM renders only the viewport plus overscan. Unfiltered pages retain graph continuity. Message searches show matching commits; missing parent rows can produce graph lanes that do not rejoin within those filtered results. Highlighting runs in a bundled worker with a JavaScript regex engine, not remote scripts or WASM downloads.
