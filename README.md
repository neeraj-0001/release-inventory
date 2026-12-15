# Release Inventory

Check that the exact executable inside a release archive carries a readable
[cargo-auditable](https://github.com/rust-secure-code/cargo-auditable)
dependency inventory. Run it after packaging and before publishing or signing,
so a release never ships a binary that vulnerability scanners such as
`cargo audit bin`, Trivy, Syft or Grype cannot inventory.

```console
$ release-inventory check dist/mycli-x86_64-pc-windows-msvc.zip --bin mycli.exe
PASS  "mycli.exe"  Readable inventory. Packages: 142

$ release-inventory check dist/mycli-x86_64-unknown-linux-gnu.tar.xz --bin mycli/bin/mycli
FAIL  "mycli/bin/mycli"  Binary found, embedded inventory missing.
      Build it with `cargo auditable build` to embed one.
```

It inspects any platform's archive on any platform: a Windows ZIP can be
checked on a Linux runner. It is a single Rust executable with no runtime
dependencies.

## Install

```sh
cargo install --locked release-inventory
```

Prebuilt archives for Linux, macOS and Windows, each checked by the tool
itself, are attached to each
[GitHub release](https://github.com/neeraj-0001/release-inventory/releases).

## Usage

```
release-inventory check <ARCHIVE> --bin <PATH>
```

- `ARCHIVE` is a `.zip`, `.tar`, `.tar.gz`, `.tgz`, `.tar.xz` or `.txz` file.
  The extension is matched without regard to case.
- `PATH` is the executable's exact, case-sensitive path inside the archive,
  with forward slashes, including in Windows ZIPs. A leading `./` is optional.
  If no entry matches, entries with the same file name are listed as hints.

| Exit | Meaning |
| --- | --- |
| 0 | The executable contains a readable inventory. |
| 1 | The executable is absent, has no inventory, or its binary or inventory data is unreadable. |
| 2 | The arguments or the archive prevented inspection, for example a duplicate or non-regular entry, a corrupt or truncated archive, or an exceeded limit. |

A pass establishes that the embedded package list can be read. Vulnerability
status, inventory completeness and artifact authenticity each need separate
evidence, for example `cargo audit bin` and signature verification.

## GitHub Actions

Add a step after creating the archive. Paths are relative to the workspace.
The Action builds the checker from source, so the runner needs Rust (as GitHub
hosted runners provide) and access to crates.io.

```yaml
- name: Verify packaged executable
  uses: neeraj-0001/release-inventory@v0.1.0 # pin to a release tag or commit
  with:
    archive: dist/mycli-x86_64-pc-windows-msvc.zip
    bin: mycli.exe
```

Use `uses: ./` when this project is the repository itself.

## How it works

1. The archive is opened according to its extension and scanned without
   extracting anything to disk or running anything.
2. Exactly one regular file must match `--bin`. Duplicates, directories,
   symbolic links and hard links are rejected.
3. Compressed tar streams are read to the end, so a bad gzip or XZ checksum,
   or a truncated file, is reported even when the executable came early. In a
   ZIP, the executable's CRC-32 is verified.
4. The executable's bytes go to
   [`auditable-info`](https://crates.io/crates/auditable-info), which finds the
   embedded section in ELF, PE, Mach-O or WebAssembly, decompresses it and
   parses the inventory.

Resource limits keep hostile archives from exhausting the runner:

| Limit | Value |
| --- | --- |
| Archive file size | 4 GiB |
| Executable size | 1 GiB |
| Unpacked tar stream | 8 GiB |
| Archive entries | 100,000 |
| XZ dictionary | 256 MiB |
| Decompressed inventory | 8 MiB |

## Development

```sh
cargo test                                   # unit and synthetic end-to-end tests
cargo install cargo-auditable --locked
cargo test --test real_binaries -- --ignored # real executables, with and without an inventory
cargo fmt --check && cargo clippy --all-targets -- -D warnings
```

The real-binary tests build `tests/fixtures/hello` twice and check it in every
supported archive format. Set `RELEASE_INVENTORY_TARGETS` to also
cross-compile, for example `x86_64-pc-windows-gnu` on Linux with MinGW
installed. CI runs them on Linux (ELF and a cross-built Windows PE), Windows
(PE) and macOS (arm64 and x86_64 Mach-O), and exercises the Action itself.

The minimum supported Rust version is 1.89.

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | Command line, inventory validation, output and exit status |
| `src/archive.rs` | Bounded ZIP and tar readers |
| `tests/cli.rs` | End-to-end checks with synthetic executables |
| `tests/real_binaries.rs` | End-to-end checks with real compiled executables |
| `action.yml` | Composite GitHub Action |
| `.github/workflows/` | CI and the release build, which checks its own archives |

## License

Available under the [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) license
at your option.
