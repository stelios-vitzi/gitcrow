# GitCrow

A quiet, capable desktop Git client for Windows, macOS and Linux. It is a single native Rust executable: the UI is drawn with [egui](https://github.com/emilk/egui) on OpenGL, Git runs as the system `git` binary, and preferences live in a small SQLite file. There is no webview or JavaScript runtime.

GitCrow is a **development alpha**. It supports daily Git work and in-app merge and rebase recovery. See [the backlog](docs/backlog.md), [security notes](docs/security.md), and [validation status](docs/status.md) before relying on it.

## Install

Download an installer from [Releases](../../releases). Each one asks whether to install for you only (no administrator rights) or for all users.

| OS | File | Silent, just me | Silent, all users |
| --- | --- | --- | --- |
| Windows | `.msi` | `msiexec /i gitcrow-<v>-windows-x64.msi /qn MSIINSTALLPERUSER=1 ALLUSERS=2` | `msiexec /i gitcrow-<v>-windows-x64.msi /qn ALLUSERS=1` |
| macOS | `.pkg` | `installer -pkg gitcrow-<v>-macos-universal.pkg -target CurrentUserHomeDirectory` | `sudo installer -pkg gitcrow-<v>-macos-universal.pkg -target /` |
| Linux | `-installer.tar.gz` / `.run` | `./install.sh --user` | `./install.sh --system` |

Per-user locations are `%LOCALAPPDATA%\Apps\GitCrow`, `~/Applications` and `~/.local`; all-users locations are `%ProgramFiles%\GitCrow`, `/Applications` and `/usr/local`. Uninstall from Apps & features on Windows, by deleting `GitCrow.app` on macOS, or with `~/.local/lib/dev.gitcrow.desktop/uninstall.sh` (`sudo /usr/local/lib/dev.gitcrow.desktop/uninstall.sh` for all users) on Linux.

The zip and `.tar.gz` portable archives need no installation. GitCrow checks for updates once a day (Preferences → Updates), and installs only an update whose checksum list is signed with the release key.

## Run locally

Install Rust 1.95+ (MSVC toolchain on Windows) and a current stable Git.

- **Windows:** Visual Studio C++ Build Tools.
- **macOS:** Xcode command-line tools.
- **Linux:** `sudo apt-get install build-essential pkg-config libgl1-mesa-dev libxkbcommon-dev libwayland-dev libx11-dev` (Debian/Ubuntu names). File dialogs go through `xdg-desktop-portal`, which desktop environments ship by default.

```sh
cargo run --release                 # open the app
cargo run --release -- path/to/repo # open a repository straight away
```

Open a repository, clone into a new directory, or initialize an existing folder. New repositories open in inspection mode. **Trust** enables Git commands, hooks and terminals. Git uses existing credential helpers and SSH agents. GitCrow can prompt for credentials when Git needs them. HTTPS tokens that you save explicitly go in the OS keychain.

## Commands

| Command | Purpose |
| --- | --- |
| `cargo run --release` | Build and start the app |
| `cargo build --release` | Optimised executable in `target/release/` |
| `cargo test` | UI unit tests plus real-Git integration, credential-helper and PTY tests |
| `cargo test --no-default-features` | Backend tests only (no windowing dependencies) |
| `cargo test --release --test large_history -- --ignored` | Generate 50,000 real commits and measure deep pagination |
| `cargo fmt --check` / `cargo clippy --all-targets -- -D warnings` | Formatting and lints |
| `cargo audit --deny warnings` | RustSec advisories (install with `cargo install cargo-audit --locked`) |
| `cargo xtask installer` | Host OS installer in `dist/`: MSI (needs `dotnet tool install --global wix --version 5.0.2`), `.pkg` (Xcode tools), or Linux installer tarball (`.run` too with `makeself`) |
| `cargo xtask package` | Portable zip / tarball in `dist/` |
| `cargo xtask checksums` | `dist/SHA256SUMS`, signed when `MINISIGN_SECRET_KEY_FILE` is set |
| `gitcrow --smoke-test` | Prints version, Git, install kind and update-key status; exits non-zero on failure |

## Workflow

Open several repositories in tabs. Browse the commit graph, select a commit, then choose a changed file. Diffs switch between unified, split and full-source views; source is read-only and highlighted.

In the file trees, the arrow keys move, open and close folders once a row has been clicked, and Space stages or unstages. Alt+click opens or closes a folder with everything below it. A double click stages a file or a whole folder.

**Local changes** separates staged and unstaged files. Stage whole files with the row button or double-click, or stage single hunks from the diff. New, deleted, renamed and binary files are staged whole. Stale hunks are rejected and must be refreshed. Commit subject/body drafts persist per repository.

The buttons above a diff open **Find** (Ctrl+F, ⌘F) and the diff options: ignore whitespace, and how many unchanged lines to show around each change, up to the whole file. Enter and Shift+Enter (or F3 and Shift+F3) move between matches, and Esc closes the find bar. The options are remembered and also apply to comparisons, file history and stashes; a dot on the button marks settings other than the defaults. While whitespace is ignored, only whole files can be staged.

To merge a branch, right-click it and choose **Merge … into …**. GitCrow names both branches and asks before merging, and can stash local changes during the merge.

**Pull** tries a fast-forward. If histories diverge, choose **Merge** or **Rebase** in **Integrate branches**. If the working tree is dirty, open **Stashes** to save your work, optionally including untracked files. Apply, pop, and drop are available in the same dialog.

Use **Review** to resume a paused merge or rebase, including after reopening the repository. Select a conflicted file to read Base, Ours, and Theirs and edit the result or choose a side. The **Recovery history** command shows recent HEAD reflog entries and saved tips, and can create a branch at any listed commit. Rebase flattens local merges and saves the original tip before starting.

**Undo** reverses the latest commit, amend, reset or branch deletion made in GitCrow. Use the button in the message that follows the action, **Undo last commit, reset or branch deletion** in the command palette, or Ctrl+Z (⌘Z) outside text fields and the terminal. An undone commit leaves its changes staged and puts its message back in the composer. An undone reset also restores the uncommitted changes to tracked files that it dropped; untracked files a hard reset overwrote cannot be restored. Undo is not offered once the branch has moved on, and it never changes a remote.

In **History**, right-click a commit to cherry-pick, revert, or start an interactive rebase from that commit. The rebase plan supports reorder, reword, squash, fixup, split, and drop for up to 100 commits in a linear range on the current branch. **Amend latest commit** updates the message and includes any staged changes. Use **Review** for conflicts from these operations.

Right-click a branch or commit to compare it or set it as the comparison base. The comparison shows commits unique to each side and file diffs between the two snapshots. Right-click a file in History for **File history** or **Blame**. Select a result to jump to its commit.

Open **Manage worktrees** from the command palette to create a linked checkout on a new branch, an available branch, or a detached commit. Open any available checkout in its own tab. To remove a linked worktree, close its tab and clear staged, unstaged, untracked, and ignored files first.

Use **Manage remotes** in the command palette to add or remove a remote or change its fetch URL. **Push** shows the local branch, remote, and destination branch before sending. Replacing remote history requires explicit confirmation and a lease against the fetched tip. The previous remote tip is saved in Recovery history. Branch deletion is limited to merged branches.

**Preferences** sets theme (system/light/dark), density, interface size, diff layout, and the Git, shell and editor **executable paths** (no arguments). The embedded terminal prefers Git Bash on Windows with a PowerShell fallback, and `$SHELL` elsewhere. External terminals use `x-terminal-emulator` on Linux and Terminal.app on macOS.

Open **Preferences → Git settings** to save a per-host HTTPS token, associate an SSH key with a host, generate a passphrase-protected SSH key, or apply a saved commit identity to a trusted repository. Key generation and agent status use OpenSSH. Linux token storage requires a running Secret Service. **Git config** edits global or repository settings, including signing and the SSH allowed-signers file. GitCrow's Pull action uses fast-forward-only integration.

Shortcuts (⌘ on macOS):

| Keys | Action |
| --- | --- |
| Ctrl K | Command palette (search commits, branches, actions) |
| Ctrl O | Open a repository |
| Ctrl Enter | Commit staged changes |
| Ctrl , | Preferences |
| Ctrl \` | Toggle the terminal |
| F5 / Ctrl R | Refresh |
| Ctrl W | Close tab |
| ↑ / ↓ | Walk commit history |
| Esc | Dismiss dialogs |

Preferences, drafts and recent repositories are stored in `gitcrow.sqlite` under the per-user data directory, in a `dev.gitcrow.desktop` folder:

- Windows: `%APPDATA%\dev.gitcrow.desktop`
- macOS: `~/Library/Application Support/dev.gitcrow.desktop`
- Linux: `~/.local/share/dev.gitcrow.desktop`

Repository contents and history are never copied into this database.

## Structure

- `src/`: the Rust crate.
  - `git.rs`, `workspace.rs`, `store.rs`, `askpass.rs`, `terminal.rs`: backend (Git process runner, repository sessions, SQLite, credential bridge, PTY).
  - `ui/`: native interface (views, overlays, diff viewer, graph layout, highlighting, terminal emulator view, theme, icons).
- `tests/`: integration tests against real temporary repositories.
- `assets/`: app icons, the bundled Inter / JetBrains Mono fonts (SIL Open Font License, see `assets/fonts/OFL.txt`), file-type icons from Material Icon Theme (MIT, see `assets/filetypes/LICENSE`) and Git host logos (see `assets/hosts/NOTICE.md`).
- `docs/`: specification, architecture, security, validation status, backlog and the design mockup.

## Tools and integration

The command palette's **Tools** group opens **Submodules**, **Git LFS**, **Bisect** and **Apply patch**, and saves staged or unstaged changes as a patch. Right-click a commit for **Save as patch…** or to mark it good or bad during a bisect. File menus open the change in the external diff or merge tool configured in Git. Image files show a side-by-side preview instead of a binary note.

Running `gitcrow <path>` while GitCrow is open opens the path as a tab in the existing window. Preferences can add **Open in GitCrow** to the folder context menu in Explorer, Finder (Quick Actions) or the Linux file manager, and turn on author avatars from Gravatar and GitHub (off by default; see [security notes](docs/security.md)). **Help → Copy diagnostics** collects version, Git and log details for bug reports. Updates and avatars use the system `curl`.

## CI and releases

The CI workflow runs formatting, Clippy, tests, release builds, and the RustSec audit on every push and pull request.

Releases are built on our own machines by the private `desktop-builder` repository, for Windows and Linux. The **Desktop build and release** workflow here is turned off on GitHub, so that a tag is not published twice.

To publish, push a tag matching the version in `Cargo.toml`, then run the release workflow in `desktop-builder` for that tag. `v0.3.0` produces a stable release; `v0.3.0-beta.1` produces a pre-release, which only the pre-release update channel sees. Every release holds the installers, the portable archives, `SHA256SUMS` and, when signing is configured, `SHA256SUMS.minisig`. Version changes belong in both `Cargo.toml` and `Cargo.lock` before tagging.

Signing updates needs the secret `GITCROW_MINISIGN_SECRET_KEY` and the variable `GITCROW_UPDATE_PUBLIC_KEY` in `desktop-builder`. Without them, releases are pre-releases.

The workflow in this repository used these settings instead, and needs them again if it is turned back on (each one is optional):

| Name | Kind | Purpose |
| --- | --- | --- |
| `UPDATE_PUBLIC_KEY` | variable | Base64 line of the minisign public key, compiled into the app so its updater can verify releases |
| `MINISIGN_SECRET_KEY` | secret | Matching minisign secret key, created with `minisign -G -W` (no password). Without it releases are pre-releases. |
| `WINDOWS_CERTIFICATE`, `WINDOWS_CERTIFICATE_PASSWORD` | secrets | Base64 `.pfx` for Authenticode signing of the exe and MSI |
| `MACOS_CERTIFICATE`, `MACOS_CERTIFICATE_PASSWORD` | secrets | Base64 `.p12` holding the Developer ID Application and Installer identities |
| `MACOS_SIGN_IDENTITY`, `MACOS_INSTALLER_IDENTITY` | secrets | Identity names, e.g. `Developer ID Application: VijiTek (TEAMID)` |
| `APPLE_ID`, `APPLE_TEAM_ID`, `APPLE_APP_PASSWORD` | secrets | Notarisation with `notarytool` |

The MSI UpgradeCode in `Cargo.toml` (`4B2CFA83-1C9A-4DC9-A5D4-CAFBD3A45518`) is permanent: changing it makes Windows treat a new version as a different product.
