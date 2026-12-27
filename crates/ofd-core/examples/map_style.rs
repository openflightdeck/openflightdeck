//! Schreibt den Kartenstil für eine Paketablage auf die Konsole, so wie die
//! App ihn MapLibre gibt. Zum Nachsehen und zum Ausprobieren von Änderungen
//! am Stil, ohne die App neu zu bauen.
//!
//! ```text
//! cargo run -p ofd-core --example map_style -- <paketablage> [tag|nacht] [schriftenordner]
//! ```

// Ein Werkzeug für die Konsole.
#![allow(clippy::print_stdout)]

use std::path::PathBuf;
use std::process::ExitCode;

use ofd_core::{Command, Core, Theme};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(library) = args.next() else {
        eprintln!("Aufruf: map_style <paketablage> [tag|nacht] [schriftenordner]");
        return ExitCode::FAILURE;
    };
    let theme = match args.next().as_deref() {
        None | Some("tag") => Theme::Day,
        Some("nacht") => Theme::Night,
        Some(other) => {
            eprintln!("„{other}“ ist kein Farbschema; erwartet wird tag oder nacht");
            return ExitCode::FAILURE;
        }
    };
    let glyphs = args.next().map(PathBuf::from);

    let mut core = match Core::start(&PathBuf::from(library)) {
        Ok(core) => core,
        Err(err) => {
            eprintln!("map_style: {err}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(err) = core.execute(Command::SetTheme(theme.into())) {
        eprintln!("map_style: {err}");
        return ExitCode::FAILURE;
    }
    println!("{}", core.map_style(glyphs.as_deref()));
    ExitCode::SUCCESS
}
