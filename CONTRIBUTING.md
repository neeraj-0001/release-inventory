# Contributing

Thanks for your interest! Bug reports, archive samples that misbehave, and
pull requests are all welcome.

## Before you start

For anything beyond a small fix, open an issue first to agree on the approach.
Features should address a release failure someone has actually seen; see
[ROADMAP.md](ROADMAP.md).

## Development

You need Rust 1.89 or later.

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo install cargo-auditable --locked
cargo test --test real_binaries -- --ignored
```

New archive handling needs a test in `tests/cli.rs`, including malformed input.
Keep the resource limits in `src/archive.rs` in force for any new format.

## Pull requests

- Keep changes focused and describe the user-visible effect.
- Add an entry under `Unreleased` in [CHANGELOG.md](CHANGELOG.md).
- CI must pass on Linux, Windows and macOS.

By contributing, you agree that your work is dual-licensed under the MIT and
Apache-2.0 licenses, as the project is.
