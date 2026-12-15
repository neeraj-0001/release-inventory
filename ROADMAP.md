# Project roadmap

| Milestone | Deliverable | Acceptance criterion | Status |
| --- | --- | --- | --- |
| Local prototype | Check one named executable in a ZIP or gzipped tar, with a CLI and a source-built Action. | Local fixtures demonstrate pass, missing member, missing inventory, corrupt inventory, and archive errors. | Done |
| Verify on real releases | Build a tiny crate with and without cargo-auditable. Package ELF, PE, and Mach-O builds. Exercise the composite Action in hosted CI. | CI accepts the instrumented executable and rejects the ordinary executable on all three platforms, including inspecting a Windows ZIP on Linux. | Tests written and passing locally for ELF and cross-built PE; awaiting the first hosted CI run for Mach-O and the Action |
| Standalone release | Move archive handling into Rust, enforce resource budgets during parsing and decompression, publish locked builds, and document a pinned Action reference. | Fresh runners can inspect archives without Python or a Rust toolchain. Boundary tests and malformed archive fixtures pass. The checker inspects its own packaged executables. | Archive handling in Rust, budgets, malformed-archive tests and the self-checking release workflow done. The Action still needs Rust: switch it to download the release archive after the first release |
| Validate adoption | Show the command and output to the cargo-auditable maintainers and one project with an existing release check. | Record the upstream preference and whether a maintainer can remove a custom check. Use that feedback to choose an upstream contribution, a standalone release, or a CI recipe. | Not started |

Consider release comparisons, package-count policies, `.tar.zst` or installer
formats once a maintainer identifies a release failure those features would catch.
