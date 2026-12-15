//! End-to-end checks with small synthetic executables.
//!
//! The fixture is a minimal WebAssembly module carrying a `.dep-v0` custom
//! section, the same section cargo-auditable writes. Real ELF, PE and Mach-O
//! executables are covered by `real_binaries.rs`.

mod common;

use common::{assert_outcome, check, pack, Entry, SUFFIXES};
use std::path::{Path, PathBuf};

const INVENTORY: &[u8] =
    br#"{"packages":[{"name":"demo","version":"1.0.0","source":"local","root":true}]}"#;
const WASM_HEADER: &[u8] = b"\0asm\x01\0\0\0";

fn wasm(section_data: &[u8]) -> Vec<u8> {
    let mut section = b"\x07.dep-v0".to_vec();
    section.extend_from_slice(section_data);
    assert!(section.len() < 128, "keep the LEB128 length to one byte");
    let mut module = WASM_HEADER.to_vec();
    module.extend_from_slice(&[0, section.len() as u8]);
    module.extend_from_slice(&section);
    module
}

fn zlib(data: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn archive(dir: &Path, suffix: &str, entries: &[Entry]) -> PathBuf {
    let path = dir.join(format!("release{suffix}"));
    pack(&path, entries);
    path
}

fn temp_dir() -> tempdir::TempDir {
    tempdir::TempDir::new()
}

/// Minimal self-cleaning temporary directory, to avoid another dependency.
mod tempdir {
    use std::{
        path::{Path, PathBuf},
        sync::atomic::{AtomicUsize, Ordering},
    };

    pub struct TempDir(PathBuf);

    impl TempDir {
        pub fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
                "cli-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl std::ops::Deref for TempDir {
        type Target = Path;
        fn deref(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

#[test]
fn outcomes_for_every_format() {
    let dir = temp_dir();
    let good = wasm(&zlib(INVENTORY));
    let no_inventory = WASM_HEADER.to_vec();
    let corrupt = wasm(b"corrupt");
    let wrong_json = wasm(&zlib(b"{}"));
    let cases: [(&[Entry], i32, &str); 8] = [
        (&[Entry::File("./bin/demo", &good)], 0, "Packages: 1"),
        (&[Entry::File("bin/demo", &good)], 0, "Packages: 1"),
        (
            &[Entry::File("bin/demo", &no_inventory)],
            1,
            "inventory missing",
        ),
        (&[Entry::File("bin/demo", &corrupt)], 1, "unreadable"),
        (&[Entry::File("bin/demo", &wrong_json)], 1, "unreadable"),
        (
            &[Entry::File("other/demo", &good)],
            1,
            "Similar entry: \"other/demo\"",
        ),
        (
            &[
                Entry::File("bin/demo", &good),
                Entry::File("./bin/demo", &good),
            ],
            2,
            "more than one entry",
        ),
        (
            &[Entry::Symlink("bin/demo", "demo-1.0")],
            2,
            "not a regular file",
        ),
    ];
    for suffix in SUFFIXES {
        for (entries, status, message) in &cases {
            let path = archive(&dir, suffix, entries);
            assert_outcome(&check(&path, "bin/demo"), *status, message);
        }
        let path = dir.join(format!("invalid{suffix}"));
        std::fs::write(&path, b"not an archive").unwrap();
        assert_outcome(&check(&path, "bin/demo"), 2, "Cannot inspect");
    }
}

#[test]
fn leading_dot_slash_in_bin_is_optional() {
    let dir = temp_dir();
    let path = archive(
        &dir,
        ".zip",
        &[Entry::File("bin/demo", &wasm(&zlib(INVENTORY)))],
    );
    assert_outcome(&check(&path, "./bin/demo"), 0, "PASS  \"bin/demo\"");
}

#[test]
fn paths_are_case_sensitive() {
    let dir = temp_dir();
    let path = archive(
        &dir,
        ".tar.gz",
        &[Entry::File("bin/Demo", &wasm(&zlib(INVENTORY)))],
    );
    assert_outcome(&check(&path, "bin/demo"), 1, "Similar entry: \"bin/Demo\"");
}

#[test]
fn rejects_unusable_bin_arguments() {
    let dir = temp_dir();
    let path = archive(&dir, ".zip", &[Entry::File("bin/demo", b"")]);
    for bin in [
        "",
        "/bin/demo",
        "../demo",
        "bin/../demo",
        "bin\\demo",
        "bin/",
    ] {
        assert_outcome(&check(&path, bin), 2, "--bin must");
    }
}

#[test]
fn rejects_unsupported_or_missing_archives() {
    let dir = temp_dir();
    let unsupported = dir.join("release.tar.zst");
    std::fs::write(&unsupported, b"").unwrap();
    assert_outcome(
        &check(&unsupported, "bin/demo"),
        2,
        "unsupported archive type",
    );
    assert_outcome(
        &check(&dir.join("absent.zip"), "bin/demo"),
        2,
        "Cannot inspect",
    );
}

#[test]
fn detects_truncated_and_corrupted_compression() {
    let dir = temp_dir();
    let good = wasm(&zlib(INVENTORY));
    // Padding pushes the trailer away from the member so the tar entry itself
    // still decodes; only the integrity check at the end can catch the damage.
    let padding = vec![0x55; 64 * 1024];
    let entries = [Entry::File("bin/demo", &good), Entry::File("pad", &padding)];
    for suffix in [".tar.gz", ".tar.xz"] {
        let path = archive(&dir, suffix, &entries);
        let bytes = std::fs::read(&path).unwrap();

        std::fs::write(&path, &bytes[..bytes.len() - 6]).unwrap();
        assert_outcome(&check(&path, "bin/demo"), 2, "Cannot inspect");

        let mut flipped = bytes.clone();
        let checksum = if suffix == ".tar.gz" {
            bytes.len() - 8
        } else {
            bytes.len() - 20
        };
        flipped[checksum] ^= 0xff;
        std::fs::write(&path, &flipped).unwrap();
        assert_outcome(&check(&path, "bin/demo"), 2, "Cannot inspect");
    }
}

#[test]
fn detects_corrupted_zip_member() {
    let dir = temp_dir();
    let good = wasm(&zlib(INVENTORY));
    let path = archive(&dir, ".zip", &[Entry::File("bin/demo", &good)]);
    let mut bytes = std::fs::read(&path).unwrap();
    // Local header (30 bytes) + name, then the deflated member data.
    bytes[30 + "bin/demo".len() + 4] ^= 0xff;
    std::fs::write(&path, &bytes).unwrap();
    assert_outcome(&check(&path, "bin/demo"), 2, "Cannot inspect");
}
