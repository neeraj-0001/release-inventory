# Changelog

All notable changes are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - 2026-12-15

### Added

- `.tar`, `.tar.xz`, `.txz` and `.tgz` archives, with case-insensitive extensions.
- Hints listing entries with the same file name when `--bin` matches nothing.
- Checks that compressed archives are complete and their checksums match.
- Tests with real ELF, PE and Mach-O executables built with and without
  cargo-auditable, run in CI on Linux, Windows and macOS.
- CI for formatting, Clippy, the minimum Rust version (1.89) and the Action.
- A release workflow that builds with cargo-auditable and checks its own archives.
- Weekly dependency audit, Dependabot, a security policy, contributing guide
  and bug report template.

### Changed

- Updated `serde_json` to 1.0.157 for RUSTSEC-2026-0649, RUSTSEC-2026-0650 and
  RUSTSEC-2026-0659. The inventory JSON comes from untrusted binaries.
- Archives are read in Rust. Python is no longer required.
- The Action builds outside the caller's workspace.
- `--bin` paths with backslashes are rejected with a hint to use forward slashes.

### Prototype (unreleased)

- Checked one executable in a ZIP or gzipped tar through an embedded Python
  reader, with a composite GitHub Action.
