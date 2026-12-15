//! Builds `tests/fixtures/hello` with and without cargo-auditable, packages the
//! real executables in every supported archive format, and checks them.
//!
//! Needs `cargo auditable` on PATH, so it is ignored by default:
//!
//! ```sh
//! cargo test --test real_binaries -- --ignored
//! ```
//!
//! Set `RELEASE_INVENTORY_TARGETS` to a comma-separated list of extra Rust
//! targets to cross-compile, for example `x86_64-pc-windows-gnu` on Linux.

mod common;

use common::{assert_outcome, check, pack, Entry, SUFFIXES};
use std::{
    env,
    path::{Path, PathBuf},
    process::Command,
};

/// Builds the fixture for `target` and returns the executable's path.
fn build(target: Option<&str>, auditable: bool) -> PathBuf {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let target_dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(if auditable {
        "hello-auditable"
    } else {
        "hello-plain"
    });
    let mut command = Command::new(env::var_os("CARGO").unwrap_or_else(|| "cargo".into()));
    if auditable {
        command.arg("auditable");
    }
    command
        .args([
            "build",
            "--release",
            "--locked",
            "--quiet",
            "--manifest-path",
        ])
        .arg(root.join("tests/fixtures/hello/Cargo.toml"))
        .arg("--target-dir")
        .arg(&target_dir);
    if let Some(target) = target {
        command.args(["--target", target]);
    }
    let status = command.status().expect("failed to run cargo");
    assert!(status.success(), "fixture build failed: {command:?}");

    let windows = target.map_or(cfg!(windows), |t| t.contains("windows"));
    let mut path = target_dir;
    if let Some(target) = target {
        path.push(target);
    }
    path.push("release");
    path.push(if windows { "hello.exe" } else { "hello" });
    path
}

fn verify(target: Option<&str>) {
    let label = target.unwrap_or("host");
    let auditable = std::fs::read(build(target, true)).unwrap();
    let plain = std::fs::read(build(target, false)).unwrap();
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("real-{label}"));
    std::fs::create_dir_all(&dir).unwrap();

    for suffix in SUFFIXES {
        let path = dir.join(format!("auditable{suffix}"));
        pack(&path, &[Entry::File("hello-1.0/bin/hello", &auditable)]);
        // The fixture depends on itoa, so the inventory lists two packages.
        assert_outcome(&check(&path, "hello-1.0/bin/hello"), 0, "Packages: 2");

        let path = dir.join(format!("plain{suffix}"));
        pack(&path, &[Entry::File("hello-1.0/bin/hello", &plain)]);
        assert_outcome(&check(&path, "hello-1.0/bin/hello"), 1, "inventory missing");
    }
}

#[test]
#[ignore = "needs cargo-auditable; run with --ignored"]
fn host_executables() {
    verify(None);
}

#[test]
#[ignore = "needs cargo-auditable; run with --ignored"]
fn cross_compiled_executables() {
    let targets = env::var("RELEASE_INVENTORY_TARGETS").unwrap_or_default();
    for target in targets.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        verify(Some(target));
    }
}
