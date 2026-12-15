mod archive;

use archive::{Limits, Lookup};
use auditable_info::Error;
use clap::{Parser, Subcommand};
use std::{path::PathBuf, process::ExitCode};

/// Largest decompressed inventory accepted, matching `auditable-info`'s default.
const MAX_INVENTORY: usize = 8 << 20;

#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Verify that an executable inside a release archive carries a readable
    /// cargo-auditable inventory.
    ///
    /// Supported archives: .zip, .tar, .tar.gz, .tgz, .tar.xz, .txz.
    ///
    /// Exit status: 0 readable inventory; 1 executable missing, without an
    /// inventory, or unreadable; 2 the archive or arguments could not be used.
    Check {
        /// Path to the release archive.
        archive: PathBuf,
        /// Exact, case-sensitive path of the executable inside the archive,
        /// with forward slashes. A leading `./` is optional.
        #[arg(long)]
        bin: String,
    },
}

fn main() -> ExitCode {
    let Commands::Check { archive, bin } = Cli::parse().command;
    let member = match archive::member_path(&bin) {
        Ok(member) => member,
        Err(error) => return report_error(&archive, &error),
    };
    let bytes = match archive::read_member(&archive, member, &Limits::default()) {
        Ok(Lookup::Found(bytes)) => bytes,
        Ok(Lookup::Missing { similar }) => {
            eprintln!("FAIL  {member:?}  Expected file missing from archive.");
            for name in similar {
                eprintln!("      Similar entry: {name:?}");
            }
            return ExitCode::FAILURE;
        }
        Err(error) => return report_error(&archive, &error),
    };
    match auditable_info::audit_info_from_slice(&bytes, MAX_INVENTORY) {
        Ok(info) => {
            println!(
                "PASS  {member:?}  Readable inventory. Packages: {}",
                info.packages.len()
            );
            ExitCode::SUCCESS
        }
        Err(Error::NoAuditData) => {
            eprintln!("FAIL  {member:?}  Binary found, embedded inventory missing.");
            eprintln!("      Build it with `cargo auditable build` to embed one.");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("FAIL  {member:?}  Binary or embedded inventory unreadable: {error}");
            ExitCode::FAILURE
        }
    }
}

fn report_error(archive: &std::path::Path, error: &archive::Error) -> ExitCode {
    eprintln!("ERROR  Cannot inspect {}: {error}", archive.display());
    ExitCode::from(2)
}
