# Implementation and validation status

Verified locally on Windows on **21 October 2026**, using Rust 1.95.0, Node 24.21.0 and system Git 2.46.2.windows.1.

## Delivered

The milestone 1 development alpha includes the native shell, Midnight & Sea Glass interface, local fonts, repository tabs/open/clone, explicit trust, SQLite preferences and drafts, history pagination/virtualization, topology lanes, changed/full file trees, read-only syntax highlighting, unified/split diffs, file/hunk staging, subject/body commits, local and tracking branches, fetch/pull/push/upstream controls, embedded/external terminals, operation progress/cancellation, and persistent pane/window sizing.

Status/refs refresh while visible and on focus; external ref changes reload history. Replaced inspections cancel their subprocesses, with generation checks preventing late responses from replacing newer selections. Bare repositories are history-only. Existing conflict/sequencer states show terminal recovery guidance. Advanced merge/rebase/squash/tag mutation/conflict editing is not implemented; see [milestone 2](backlog.md).

## Validation

| Check                                     | Local result                                                                                                                                                       |
| ----------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Rust backend integration/unit tests       | 18 passed: 15 Git workflows, credential bridge, DTO generation, PTY lifecycle                                                                                      |
| Real executable askpass helper            | Passed; Git invokes the helper from a path with spaces, using synthetic credentials and no remote network                                                          |
| Frontend graph/diff unit tests            | 5 passed                                                                                                                                                           |
| Chrome interaction tests                  | 7 passed with isolated IPC fixtures: history/source/diffs/hunks, trust, narrow layout, commits, conflict guidance, failure/draft preservation, welcome/preferences |
| Rust format and strict Clippy             | Passed                                                                                                                                                             |
| Frontend TypeScript and formatting        | Passed                                                                                                                                                             |
| Static Nuxt production generation         | Passed                                                                                                                                                             |
| Windows native executable                 | Built and visually inspected: actual repository history and working-tree diff in the native shell                                                                  |
| Windows NSIS development installer        | Built unsigned; not installed or validated on a clean Windows machine                                                                                              |
| Real 50,000-commit fixture                | Passed; page at offset 40,000 loaded in approximately 159 ms on this machine                                                                                       |
| macOS/Linux native builds and smoke tests | Not run locally; cross-platform CI is supplied but has not been executed here                                                                                      |
| npm/Cargo/Git release security gate       | **Fails**, as intended; findings below                                                                                                                             |

Git tests cover empty history, initial staging/unstaging, Unicode/space filenames, CRLF preservation, hunk stage/unstage, stale patches, literal pathspecs, rename/binary handling, linked worktrees, detached HEAD, merge-parent inspection, conflict detection, local clone/fetch/push/pull, index locks, failed pre-commit hooks, process-tree cancellation, and disabled untrusted fsmonitor/textconv/signature verification. The signature test proves its synthetic configured verifier executes when enabled, then verifies inspection does not execute it.

The PTY test covers ConPTY startup cursor negotiation, input/output, resize and child cleanup. Native terminal behavior on macOS/Linux, real hosted HTTPS/SSH login, credential-manager interoperability, GPG pinentry and signed commits still need platform testing. Browser tests verify UI behavior against fixtures; they do not substitute for native packaged IPC testing.

## Artifacts

- `src-tauri/target/debug/vijigit.exe`: unsigned development app after `npm run build:debug` or the installer build.
- `src-tauri/target/debug/bundle/nsis/VijiGit_0.1.0_x64-setup.exe`: unsigned Windows development installer, approximately 4.13 MiB.

Build artifacts are intentionally Git-ignored. `npm run dev` starts native development; `npm run build` produces production packages on the host OS. Building directly with Cargo after a packaged build can replace the executable with a dev-server variant; use the Tauri build command for a standalone executable.

## Release blockers and limits

- npm reports 11 high-severity affected nodes from two underlying upstream advisories; Cargo reports two native dependency warnings. Neither is hidden or waived. The installed Git is below published security patch floors. See [security.md](security.md).
- Source inspection is bounded to 4 MiB, general Git output to 32 MiB. Non-UTF-8 names or unsupported path forms require external tools. Source remains read-only; new/deleted/renamed/binary files use whole-file staging.
- Git itself protects index/context when applying a patch; VijiGit also fingerprints and revalidates. External programs do not participate in the in-process mutex and can still change a repository between separate Git operations; errors require refresh/retry.
- Commit drafts are saved shortly after editing and before repository switches/commits. Abrupt OS/process termination inside the short debounce interval can lose the last keystrokes.
- Repository trust is not a sandbox; revocation cannot undo hooks or tools already launched. Cancelled clones may leave a partial directory for the user to inspect.
- No macOS notarization, release signing, clean-machine installer verification or auto-update mechanism is configured.
