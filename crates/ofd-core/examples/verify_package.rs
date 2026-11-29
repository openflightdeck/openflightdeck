//! Prüft ein Paket so, wie die App es tut: Signatur gegen die hinterlegten
//! Schlüssel, dann jede Datei gegen ihre Prüfsumme.
//!
//! Aufruf: `cargo run --release -p ofd-core --example verify_package -- <Ordner>...`
#![allow(clippy::print_stdout, clippy::print_stderr)]

use std::path::Path;
use std::process::ExitCode;

use ofd_core::packages::open_trusted_package;

fn main() -> ExitCode {
    let directories: Vec<String> = std::env::args().skip(1).collect();
    if directories.is_empty() {
        eprintln!("Aufruf: verify_package <Ordner>...");
        return ExitCode::from(2);
    }
    let mut failed = false;
    for directory in &directories {
        match open_trusted_package(Path::new(directory)) {
            Ok(manifest) => {
                println!(
                    "in Ordnung: {directory} ({} {}, {} Dateien)",
                    manifest.region,
                    manifest.version,
                    manifest.files.len()
                );
            }
            Err(error) => {
                failed = true;
                eprintln!("abgelehnt: {directory}: {error}");
            }
        }
    }
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
