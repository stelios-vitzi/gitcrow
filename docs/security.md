# Security verification — 21 October 2026

This is a development alpha. **Do not label it vulnerability-free or release-ready.** `npm run audit` is deliberately a failing release gate until the findings below are resolved. Lockfiles record the actual resolved graph.

## Dependency findings

The latest compatible stable Nuxt selected during implementation is 4.6.2, with Tauri Rust 2.12.5 and frontend tooling 2.12.4. TypeScript is constrained to 6.0.3 because vue-tsc 3.3.13 cannot load TypeScript 7's compiler interface. Rust 1.95 is required to resolve current stable Tauri and transitive packages. No prerelease Tauri 3 packages are used.

`npm audit` reports **11 high-severity affected dependency nodes**, arising from two underlying advisories:

- `braces` 3.0.3: [GHSA-vfj7-8cjw-p6xm](https://github.com/advisories/GHSA-vfj7-8cjw-p6xm), nested-pattern stack exhaustion, through micromatch/fast-glob/globby/Nitro.
- `node-forge` 1.4.0: [GHSA-86w9-cpqp-85rv](https://github.com/advisories/GHSA-86w9-cpqp-85rv), RSA signature verification, through listhen/Nitro.

The registry's latest versions of both affected packages remain inside their advisory ranges. `npm audit` suggests an older Nuxt version; that is not evidence that its full newly resolved graph is safe. No unverified downgrade, ignored advisory, fabricated patch version or forced override is used. These dependencies participate in tooling; the shipped app is static assets plus Rust, but the all-dependency release gate still fails.

Cargo's initial audit found no vulnerability-class entries but two warnings: [RUSTSEC-2024-0370](https://rustsec.org/advisories/RUSTSEC-2024-0370.html) (`proc-macro-error` unmaintained) and [RUSTSEC-2024-0429](https://rustsec.org/advisories/RUSTSEC-2024-0429.html) (`glib` unsound iterator behavior). These arrive through the Linux native webview dependency chain. The release script uses `cargo audit --deny warnings`; they are not silently waived just because local development is on Windows.

## System Git

This machine has Git 2.46.2.windows.1. It is covered by [Git's July 2025 security advisories](https://github.com/git/git/security/advisories), including [CVE-2025-48384](https://github.com/git/git/security/advisories/GHSA-vwqx-4fm8-6qc9). The app diagnoses older patch levels and provides upgrade guidance; development tests only use controlled local repositories. VijiGit does not install/upgrade system Git automatically.

The diagnostic recognizes the published patched maintenance releases (2.43.7, 2.44.4, 2.45.4, 2.46.4, 2.47.3, 2.48.2, 2.49.1, 2.50.1 or newer). This historical patch floor is not a claim that future releases/advisories have been comprehensively assessed. Recheck Git advisories immediately before release.

## Release procedure

1. Update to compatible stable upstream fixes, regenerate lockfiles and run all checks.
2. Run `npm run audit`; resolve every failure, including Rust warnings. Inspect `.cache/security/npm.json` for the full npm report.
3. Recheck Git, Tauri and platform-webview advisories and supported OS requirements.
4. Exercise real HTTPS/SSH credentials, signed commits, PTY behavior and packaged installers on all target platforms.
5. Configure release signing/notarization through CI secrets. Never embed signing keys in frontend environment variables.

Repository trust permits hooks, filters, helper programs, signing and terminals at the user's OS permissions. It is a consent boundary, not a sandbox for trusted programs. Do not open unknown repositories with an outdated system Git. Revoking trust closes the active terminal pane and disables writes; it cannot undo code already executed or stop a Git operation already in progress.
