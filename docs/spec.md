# VijiGit desktop client

## Product

A local-first, cross-platform Git client in a Tauri 2 native OS shell, with a Rust backend, Nuxt 4 frontend and SQLite preferences. System Git is the source of truth. No application HTTP server, bundled Node runtime, Docker, cloud account, or stored credentials.

## Design

Midnight & Sea Glass: background #111A27, history pane #223247, elevated controls #354A64, primary text #F2F6FF, sea glass #68E0CB and amber #FFD089. The darker sidebar, lighter file list, blue chrome and dark code viewer have distinct surfaces. Blue selections, green additions, rose deletions, amber modifications and violet remote branches communicate state, alongside labels and symbols. Secondary text is #C3D0E0 and small labels #A9BBD0; sampled text/background pairs meet 4.5:1 contrast. Pane separation uses contrast, light and shadow without decorative outlines. Accessible focus halos remain visible. IBM Plex Sans and Mono are bundled locally. The colored topology-aware commit graph is the signature element.

Repository tabs and remote actions sit above a branch sidebar, virtualized history, and resizable commit/file detail area. Working changes have staged/unstaged lists, hunk controls and subject/body commit composition. A collapsible embedded terminal and operation log sit below. Persist pane sizes, density, font size and diff layout. Support keyboard navigation, reduced motion and narrow desktop windows.

## Milestone 1: daily workflow

- Open/clone with progress and cancellation, recent repositories, tabs and first-open trust; normal repositories, linked worktrees and read-only bare repositories.
- Paginated topology-aware commit history, search, refs, file trees, exact read-only highlighted source, unified and side-by-side diffs.
- File/hunk stage and unstage, stage all, rename/binary indicators, subject/body commits and persistent drafts. Revalidate patches before applying; binary and renamed files use whole-file staging.
- Branch create/switch/rename/delete, fetch, upstream selection, fast-forward-only pull and push. No silent stash, overwrite or force push. Existing conflicts have recovery guidance.
- Preferences for density, font size, diff layout, Git path, shell and editor. Embedded Git Bash on Windows or login shell on macOS/Linux, plus external terminal.
- Versioned SQLite migrations; opaque session IDs; Rust-generated frontend DTOs; structured errors; operation IDs and progress/completion events; per-repository mutation serialization; stale frontend read suppression; refresh on external changes.
- Existing credential helpers/SSH agents/signing with ephemeral askpass prompts when required. Missing identity can be configured repository-locally. Credentials never enter SQLite or logs.

## Trust and security

Untrusted repositories are inspection-only. Disable hooks, filesystem monitor, textconv, external diff, lazy fetches and configured execution paths for inspection. Explicit trust precedes mutation, network operations or terminal launch. Native APIs are restricted to the local window; local assets only. Paths and arguments are validated, commands do not use shell interpolation, and output is treated as text. Settings cannot grant a remote web origin native access.

Resolve latest compatible stable dependencies, lock npm and Cargo, audit the full dependency graphs and installed Git against current advisories. Release requires no known vulnerabilities at verification time, not an indefinite guarantee. Dependency findings block release until fixed or the affected dependency is removed.

## Milestone 2: advanced operations

Tags: create/delete lightweight and annotated tags, explicitly push selected tags. Merge with conflict/continue/abort controls. Rebase and interactive reorder/reword/squash/fixup. Three-way conflict-resolution editor with explicit save and resolved tracking. Recovery refs before history rewrites; destructive confirmations; force-with-lease only when explicitly requested.

Excluded: full source editor, individual-line staging, provider-specific pull requests, bundled Git and automatic updates.

## Validation and delivery

Temporary real repositories and bare local remotes cover empty history, detached HEAD, branches/merges, Unicode/spaces, mixed line endings, binaries, renames, partial staging, stale hunks, external edits/locks, signing/hook failures and rejected remotes. Verify untrusted inspection does not execute configured programs, argument/path safety, secret redaction and capability boundaries. Test terminal resize/input/backpressure/cleanup and repository switching per OS. Rust format/check/tests; frontend types/tests/build; npm and Rust audits; visual QA of populated/empty/loading/error/conflict states and keyboard navigation. Exercise a 50,000-commit fixture and package smoke tests on Windows/macOS/Linux. Signing/notarization requires release credentials; development artifacts remain unsigned. Track actual validation and limitations in docs/status.md.
