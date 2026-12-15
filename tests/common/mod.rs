//! Shared helpers: archive builders and a CLI runner.
#![allow(dead_code)]

use std::{
    io::Write,
    path::Path,
    process::{Command, Output},
};

/// One archive entry to create.
pub enum Entry<'a> {
    File(&'a str, &'a [u8]),
    Symlink(&'a str, &'a str),
}

/// Every archive suffix the tool accepts.
pub const SUFFIXES: [&str; 7] = [".zip", ".tar", ".tar.gz", ".tgz", ".tar.xz", ".txz", ".ZIP"];

/// Writes `entries` to `path`, choosing the format from the suffix.
pub fn pack(path: &Path, entries: &[Entry]) {
    let name = path.to_string_lossy().to_ascii_lowercase();
    let bytes = if name.ends_with(".zip") {
        zip_bytes(entries)
    } else {
        let tar = tar_bytes(entries);
        if name.ends_with(".gz") || name.ends_with(".tgz") {
            let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            gz.write_all(&tar).unwrap();
            gz.finish().unwrap()
        } else if name.ends_with(".xz") || name.ends_with(".txz") {
            let options = lzma_rust2::XzOptions::with_preset(1);
            let mut xz = lzma_rust2::XzWriter::new(Vec::new(), options).unwrap();
            xz.write_all(&tar).unwrap();
            xz.finish().unwrap()
        } else {
            tar
        }
    };
    std::fs::write(path, bytes).unwrap();
}

fn zip_bytes(entries: &[Entry]) -> Vec<u8> {
    use zip::write::SimpleFileOptions;
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default();
    for entry in entries {
        match *entry {
            Entry::File(name, data) => {
                writer.start_file(name, options).unwrap();
                writer.write_all(data).unwrap();
            }
            Entry::Symlink(name, target) => writer.add_symlink(name, target, options).unwrap(),
        }
    }
    writer.finish().unwrap().into_inner()
}

fn tar_bytes(entries: &[Entry]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for entry in entries {
        let mut header = tar::Header::new_gnu();
        header.set_mode(0o755);
        match *entry {
            Entry::File(name, data) => {
                header.set_size(data.len() as u64);
                header.set_entry_type(tar::EntryType::Regular);
                builder.append_data(&mut header, name, data).unwrap();
            }
            Entry::Symlink(name, target) => {
                header.set_size(0);
                header.set_entry_type(tar::EntryType::Symlink);
                builder.append_link(&mut header, name, target).unwrap();
            }
        }
    }
    builder.into_inner().unwrap()
}

/// Runs `release-inventory check <archive> --bin <bin>`.
pub fn check(archive: &Path, bin: &str) -> Output {
    Command::new(env!("CARGO_BIN_EXE_release-inventory"))
        .arg("check")
        .arg(archive)
        .args(["--bin", bin])
        .output()
        .unwrap()
}

/// Asserts the exit status and that stdout or stderr contains `message`.
#[track_caller]
pub fn assert_outcome(output: &Output, status: i32, message: &str) {
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        output.status.code() == Some(status) && text.contains(message),
        "expected exit {status} with {message:?}, got {:?}:\n{text}",
        output.status.code()
    );
}
