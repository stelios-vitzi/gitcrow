# GitCrow desktop client

## Product

A local-first, cross-platform Git client built as a single native Rust executable: an egui interface on OpenGL, a Rust backend, and SQLite preferences. System Git is the source of truth. No webview, JavaScript runtime, application HTTP server, Docker, cloud account, or stored credentials. Memory use is a design constraint: idle means no redraws, and lists, graphs and diffs are virtualised.

## Design

Sleek, as specified by `docs/mockups/gitcrow-sleek.html`: tinted off-white light and soft dark themes from OKLCH tokens, separation through space, light and layered shadow rather than outlines, one blue-violet accent on indigo-tinted neutrals, and soft teal/rose/blue/orchid only for state (additions, deletions, modifications, renames), always alongside labels or symbols. Geist and Geist Mono are bundled. Focus rings stay visible. The lane-coloured, topology-aware commit graph with lineage highlighting is the signature element.

Repository tabs and remote actions sit above a branch sidebar, virtualized history, and resizable commit/file detail area. Working changes have staged/unstaged lists, hunk controls and subject/body commit composition. A collapsible embedded terminal and operation log sit below. Persist pane sizes, density, font size and diff layout. Support keyboard navigation, reduced motion and narrow desktop windows.

## Milestone 1: daily workflow

- Open/clone with progress and cancellation, recent repositories, tabs and first-open trust; normal repositories, linked worktrees and read-only bare repositories.
- Paginated topology-aware commit history, search, refs, file trees, exact read-only highlighted source, unified and side-by-side diffs with ignore-whitespace, adjustable context and find.
- File/hunk stage and unstage, stage all, rename/binary indicators, subject/body commits and persistent drafts. Revalidate patches before applying; binary and renamed files use whole-file staging.
- Branch create/switch/rename/delete, fetch, upstream selection, fast-forward-only pull and push. No silent stash, overwrite or force push. Existing conflicts have recovery guidance.
- Preferences for density, font size, diff layout, Git path, shell and editor. Embedded Git Bash on Windows or login shell on macOS/Linux, plus external terminal.
- Versioned SQLite migrations; opaque session IDs; typed request/response DTOs; structured errors; progress and cancellation for long operations; per-repository mutation serialization; stale frontend read suppression; refresh on external changes.
- Existing credential helpers/SSH agents/signing with ephemeral askpass prompts when required. Missing identity can be configured repository-locally. Credentials never enter SQLite or logs.

## Trust and security

Untrusted repositories are inspection-only. Disable hooks, filesystem monitor, textconv, external diff, lazy fetches and configured execution paths for inspection. Explicit trust precedes mutation, network operations or terminal launch. Paths and arguments are validated, commands do not use shell interpolation, and output is treated as text.

Resolve latest compatible stable dependencies, lock Cargo, audit the full dependency graph and installed Git against current advisories. Release requires no known vulnerabilities at verification time, not an indefinite guarantee. Dependency findings block release until fixed or the affected dependency is removed.

## Milestone 2: advanced operations

Tags: create/delete lightweight and annotated tags, explicitly push selected tags. Merge with confirmation and conflict/continue/abort controls. Rebase and interactive reorder/reword/squash/fixup/split/drop. Three-way conflict-resolution editor with explicit save and resolved tracking. Recovery refs before history rewrites; destructive confirmations; force-with-lease only when explicitly requested.

History actions include amending HEAD and cherry-picking or reverting selected commits. Comparisons show commits unique to each side and file diffs between snapshots. Files provide rename-following history and blame with commit navigation. Linked worktrees can be created, opened in tabs, and removed after checking for local changes.

Excluded: full source editor, individual-line staging, provider-specific pull requests, bundled Git and automatic updates.

## Validation and delivery

Temporary real repositories and bare local remotes cover empty history, detached HEAD, branches/merges, Unicode/spaces, mixed line endings, binaries, renames, partial staging, stale hunks, external edits/locks, signing/hook failures and rejected remotes. Verify untrusted inspection does not execute configured programs, argument/path safety, secret redaction and capability boundaries. Test terminal resize/input/backpressure/cleanup and repository switching per OS. Rust format, Clippy and tests; Cargo audit; visual QA of populated/empty/loading/error/conflict states and keyboard navigation. Exercise a 50,000-commit fixture and package smoke tests on Windows/macOS/Linux. Signing/notarization requires release credentials; development artifacts remain unsigned. Track actual validation and limitations in docs/status.md.
