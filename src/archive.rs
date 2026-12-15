//! Reads one named regular file out of a release archive into memory.
//!
//! Nothing is written to disk and nothing is executed. Every read is bounded
//! by [`Limits`], so a hostile or broken archive cannot exhaust memory.

use std::{
    borrow::Cow,
    fmt,
    fs::File,
    io::{self, BufReader, Read},
    path::Path,
};

/// Resource budgets applied while reading an archive.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Largest archive file accepted on disk.
    pub archive_size: u64,
    /// Largest member that will be read into memory.
    pub binary_size: u64,
    /// Most bytes a compressed tar stream may expand to.
    pub unpacked_size: u64,
    /// Most entries an archive may hold.
    pub entries: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            archive_size: 4 << 30,
            binary_size: 1 << 30,
            unpacked_size: 8 << 30,
            entries: 100_000,
        }
    }
}

/// Largest LZMA dictionary accepted in a `.tar.xz` file, in KiB.
/// `xz -9` uses 64 MiB, so this leaves ample room for real archives.
const XZ_MEMORY_LIMIT_KIB: u32 = 256 * 1024;

/// Archive formats recognized from the file name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Zip,
    Tar,
    TarGz,
    TarXz,
}

impl Format {
    /// Detects the format from the file name, ignoring case.
    pub fn from_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_string_lossy().to_ascii_lowercase();
        [
            (".zip", Self::Zip),
            (".tar.gz", Self::TarGz),
            (".tgz", Self::TarGz),
            (".tar.xz", Self::TarXz),
            (".txz", Self::TarXz),
            (".tar", Self::Tar),
        ]
        .into_iter()
        .find_map(|(suffix, format)| name.ends_with(suffix).then_some(format))
    }
}

/// Result of looking up a member.
#[derive(Debug)]
pub enum Lookup {
    /// The member's complete contents.
    Found(Vec<u8>),
    /// No entry has that path. Lists entries with the same file name, ignoring case.
    Missing { similar: Vec<String> },
}

/// A condition that prevented inspecting the archive.
#[derive(Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<zip::result::ZipError> for Error {
    fn from(error: zip::result::ZipError) -> Self {
        Self(error.to_string())
    }
}

fn fail<T>(message: impl Into<String>) -> Result<T, Error> {
    Err(Error(message.into()))
}

/// Checks a requested member path and returns it without leading `./`.
pub fn member_path(requested: &str) -> Result<&str, Error> {
    let path = strip_dot_slash(requested);
    if path.contains('\\') {
        return fail("--bin must use forward slashes, as archive paths do");
    }
    if path.starts_with('/') || path.split('/').any(|part| matches!(part, "" | "." | "..")) {
        return fail("--bin must be a relative path to a file inside the archive");
    }
    Ok(path)
}

fn strip_dot_slash(mut path: &str) -> &str {
    while let Some(rest) = path.strip_prefix("./") {
        path = rest;
    }
    path
}

/// Reads the regular file at `member` (already checked by [`member_path`]).
pub fn read_member(archive: &Path, member: &str, limits: &Limits) -> Result<Lookup, Error> {
    let Some(format) = Format::from_path(archive) else {
        return fail(
            "unsupported archive type; expected .zip, .tar, .tar.gz, .tgz, .tar.xz or .txz",
        );
    };
    let file = File::open(archive)?;
    let size = file.metadata()?.len();
    if size > limits.archive_size {
        return fail(format!(
            "archive is larger than {} bytes",
            limits.archive_size
        ));
    }
    let mut finder = Finder::new(member);
    let file = BufReader::new(file);
    match format {
        Format::Zip => read_zip(file, &mut finder, limits)?,
        Format::Tar => read_tar(file, &mut finder, limits)?,
        Format::TarGz => read_tar(
            flate2::bufread::MultiGzDecoder::new(file),
            &mut finder,
            limits,
        )?,
        Format::TarXz => {
            let xz = lzma_rust2::XzReader::new_mem_limit(file, true, XZ_MEMORY_LIMIT_KIB);
            read_tar(xz, &mut finder, limits)?
        }
    }
    Ok(match finder.found {
        Some(bytes) => Lookup::Found(bytes),
        None => Lookup::Missing {
            similar: finder.similar,
        },
    })
}

/// Tracks the requested member while scanning entry names.
struct Finder<'a> {
    wanted: &'a str,
    wanted_file_name: String,
    matched: bool,
    found: Option<Vec<u8>>,
    similar: Vec<String>,
}

impl<'a> Finder<'a> {
    const MAX_SIMILAR: usize = 5;

    fn new(wanted: &'a str) -> Self {
        Self {
            wanted,
            wanted_file_name: file_name(wanted).to_lowercase(),
            matched: false,
            found: None,
            similar: Vec::new(),
        }
    }

    /// Returns whether the entry is the requested member. Fails on a duplicate.
    fn matches(&mut self, name: &str) -> Result<bool, Error> {
        if strip_dot_slash(name) == self.wanted {
            if self.matched {
                return fail(format!(
                    "archive has more than one entry for {:?}",
                    self.wanted
                ));
            }
            self.matched = true;
            return Ok(true);
        }
        let normalized = name.replace('\\', "/");
        if self.similar.len() < Self::MAX_SIMILAR
            && file_name(&normalized).to_lowercase() == self.wanted_file_name
        {
            self.similar.push(name.to_owned());
        }
        Ok(false)
    }
}

/// The last path component; empty for directory entries, which end in `/`.
fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// Reads exactly `declared` bytes, refusing anything larger than the limit.
fn read_bounded(mut reader: impl Read, declared: u64, limits: &Limits) -> Result<Vec<u8>, Error> {
    if declared > limits.binary_size {
        return fail(format!(
            "member is larger than {} bytes",
            limits.binary_size
        ));
    }
    let mut bytes = Vec::with_capacity(declared.min(64 << 20) as usize);
    (&mut reader).take(declared + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 != declared {
        return fail("member size does not match its archive header");
    }
    Ok(bytes)
}

fn read_zip(file: BufReader<File>, finder: &mut Finder, limits: &Limits) -> Result<(), Error> {
    let mut archive = zip::ZipArchive::new(file)?;
    if archive.len() > limits.entries {
        return fail(format!("archive has more than {} entries", limits.entries));
    }
    let mut index = None;
    for i in 0..archive.len() {
        let Some(name) = archive.name_for_index(i) else {
            continue;
        };
        if finder.matches(&name?)? {
            index = Some(i);
        }
    }
    if let Some(i) = index {
        let entry = archive.by_index(i)?;
        if !entry.is_file() || entry.is_symlink() {
            return fail(format!("{:?} is not a regular file", finder.wanted));
        }
        let declared = entry.size();
        // Reading to the end makes the zip crate verify the entry's CRC-32.
        finder.found = Some(read_bounded(entry, declared, limits)?);
    }
    Ok(())
}

fn read_tar(stream: impl Read, finder: &mut Finder, limits: &Limits) -> Result<(), Error> {
    let mut archive = tar::Archive::new(Budget::new(stream, limits.unpacked_size));
    for (index, entry) in archive.entries()?.enumerate() {
        if index >= limits.entries {
            return fail(format!("archive has more than {} entries", limits.entries));
        }
        let entry = entry?;
        let path = entry.path_bytes();
        let name: Cow<str> = String::from_utf8_lossy(&path);
        if !finder.matches(&name)? {
            continue;
        }
        if !entry.header().entry_type().is_file() {
            return fail(format!("{:?} is not a regular file", finder.wanted));
        }
        let declared = entry.size();
        finder.found = Some(read_bounded(entry, declared, limits)?);
    }
    // Read through the end of the compressed stream so a bad checksum or a
    // truncated file is reported instead of silently ignored.
    io::copy(&mut archive.into_inner(), &mut io::sink())?;
    Ok(())
}

/// Fails once more than `remaining` bytes have been read.
struct Budget<R> {
    inner: R,
    remaining: u64,
}

impl<R> Budget<R> {
    fn new(inner: R, limit: u64) -> Self {
        Self {
            inner,
            remaining: limit,
        }
    }
}

impl<R: Read> Read for Budget<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let count = self.inner.read(buf)?;
        self.remaining = self.remaining.checked_sub(count as u64).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                "unpacked archive exceeds size limit",
            )
        })?;
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_formats_ignoring_case() {
        for (name, format) in [
            ("a.zip", Some(Format::Zip)),
            ("A.ZIP", Some(Format::Zip)),
            ("a.tar", Some(Format::Tar)),
            ("a.tar.gz", Some(Format::TarGz)),
            ("a.tgz", Some(Format::TarGz)),
            ("a.tar.xz", Some(Format::TarXz)),
            ("a.txz", Some(Format::TarXz)),
            ("a.tar.zst", None),
            ("a.gz", None),
            ("zip", None),
        ] {
            assert_eq!(Format::from_path(Path::new(name)), format, "{name}");
        }
    }

    #[test]
    fn validates_member_paths() {
        assert_eq!(member_path("./bin/app").unwrap(), "bin/app");
        assert_eq!(member_path("././app.exe").unwrap(), "app.exe");
        for bad in [
            "",
            "./",
            "/bin/app",
            "bin//app",
            "bin/./app",
            "../app",
            "bin/",
            "bin\\app",
        ] {
            assert!(member_path(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn suggests_same_file_name() {
        let mut finder = Finder::new("bin/app");
        assert!(!finder.matches("dist/APP").unwrap());
        assert!(!finder.matches("bin\\app").unwrap());
        assert!(!finder.matches("bin/other").unwrap());
        assert!(!finder.matches("app/").unwrap());
        assert_eq!(finder.similar, ["dist/APP", "bin\\app"]);
    }

    #[test]
    fn budget_stops_at_limit() {
        let mut out = Vec::new();
        assert!(Budget::new(&[0u8; 10][..], 10)
            .read_to_end(&mut out)
            .is_ok());
        let error = Budget::new(&[0u8; 11][..], 10)
            .read_to_end(&mut out)
            .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn bounded_read_checks_size() {
        let limits = Limits {
            binary_size: 4,
            ..Limits::default()
        };
        assert_eq!(read_bounded(&b"abcd"[..], 4, &limits).unwrap(), b"abcd");
        assert!(read_bounded(&b"abcde"[..], 5, &limits).is_err());
        assert!(read_bounded(&b"abc"[..], 4, &limits).is_err());
        assert!(read_bounded(&b"abcd"[..], 3, &limits).is_err());
    }
}
