//! `ofd-pipeline`: Datenpakete bauen, prüfen und signieren.

// Ein Werkzeug für die Konsole.
#![allow(clippy::print_stdout)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;

use ofd_navdata::{CalendarDate, NavStore};
use ofd_pipeline::layers::write_layers;
use ofd_pipeline::{
    BuildConfig, Outcome, PipelineError, build_package, public_key_hex, read_signing_key, today_utc,
};

const HELP: &str = "ofd-pipeline <befehl> [optionen]

Befehle:
  build        Aus Exportdateien ein geprüftes, signiertes Paket bauen
  public-key   Öffentlichen Schlüssel zu einer Schlüsseldatei ausgeben
  layers       Aus einer Datenbank die Luftfahrtlayer für die Karte schreiben

Optionen für build (alle nötig, wenn nicht anders vermerkt):
  --input <ordner>        Ordner mit den Exportdateien
  --prefix <kürzel>       Kürzel der Dateien, z.B. de für de_asp.json
  --as-of <JJJJ-MM-TT>    Tag, an dem die Dateien geholt wurden
  --region <name>         Region des Pakets, z.B. DE
  --version <text>        Version des Pakets, z.B. 2026-11-28.1
  --source <name>         Name der Quelle, z.B. openAIP
  --license <text>        Lizenz der Daten, wie mit der Quelle geklärt
  --attribution <text>    Namensnennung, wie die Quelle sie verlangt
  --out <ordner>          Ausgabeordner, darf noch nicht existieren
  --key-file <datei>      Geheimer Schlüssel, 64 Hex-Zeichen
  --created <JJJJ-MM-TT>  Bautag, sonst heute (UTC)

Option für public-key:
  --key-file <datei>

Optionen für layers:
  --database <datei>      navdata.sqlite aus einem Paket
  --out <ordner>          Ausgabeordner, darf noch nicht existieren

Schlüssel anlegen:  openssl rand -hex 32 > pipeline.key
Die Schlüsseldatei gehört nie ins Repository.

Ende mit 0: Paket gebaut. 2: Mängel blockieren, kein Paket. 1: Fehler.";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let rest: Vec<String> = args.collect();
    let result = match command.as_str() {
        "build" => build(&rest),
        "public-key" => show_public_key(&rest),
        "layers" => layers(&rest),
        "" | "help" | "--help" | "-h" => {
            println!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        other => Err(PipelineError::Usage(format!(
            "unbekannter Befehl „{other}“\n\n{HELP}"
        ))),
    };
    match result {
        Ok(code) => code,
        Err(err) => {
            eprintln!("ofd-pipeline: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Liest `--name wert`-Paare.
fn options(args: &[String]) -> Result<HashMap<String, String>, PipelineError> {
    let mut found = HashMap::new();
    let mut iter = args.iter();
    while let Some(name) = iter.next() {
        let key = name
            .strip_prefix("--")
            .ok_or_else(|| PipelineError::Usage(format!("unerwartetes Argument „{name}“")))?;
        let value = iter
            .next()
            .ok_or_else(|| PipelineError::Usage(format!("Wert für --{key} fehlt")))?;
        if found.insert(key.to_owned(), value.clone()).is_some() {
            return Err(PipelineError::Usage(format!("--{key} doppelt angegeben")));
        }
    }
    Ok(found)
}

fn required(options: &mut HashMap<String, String>, key: &str) -> Result<String, PipelineError> {
    options
        .remove(key)
        .ok_or_else(|| PipelineError::Usage(format!("--{key} fehlt")))
}

fn no_leftovers(options: &HashMap<String, String>) -> Result<(), PipelineError> {
    match options.keys().next() {
        Some(key) => Err(PipelineError::Usage(format!("unbekannte Option --{key}"))),
        None => Ok(()),
    }
}

fn build(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let key_file = PathBuf::from(required(&mut options, "key-file")?);
    let created = match options.remove("created") {
        Some(text) => CalendarDate::parse(&text)?,
        None => today_utc()?,
    };
    let config = BuildConfig {
        input_dir: PathBuf::from(required(&mut options, "input")?),
        prefix: required(&mut options, "prefix")?,
        as_of: CalendarDate::parse(&required(&mut options, "as-of")?)?,
        region: required(&mut options, "region")?,
        version: required(&mut options, "version")?,
        created,
        source_name: required(&mut options, "source")?,
        source_license: required(&mut options, "license")?,
        source_attribution: required(&mut options, "attribution")?,
        output_dir: PathBuf::from(required(&mut options, "out")?),
        signing_key: read_signing_key(&key_file)?,
    };
    no_leftovers(&options)?;

    let report = build_package(&config)?;
    println!(
        "{} Lufträume, {} Flugplätze, {} Navaids, {} Hindernisse, {} Meldepunkte",
        report.counts.airspaces,
        report.counts.airports,
        report.counts.navaids,
        report.counts.obstacles,
        report.counts.reporting_points
    );
    println!(
        "{} blockierende Mängel, {} Hinweise; Bericht: {}",
        report.blocking(),
        report.issues.len() - report.blocking(),
        report.report_path.display()
    );
    match report.outcome {
        Outcome::Published(manifest) => {
            println!(
                "Paket {} {} gebaut und gegengeprüft: {}",
                manifest.region,
                manifest.version,
                config.output_dir.display()
            );
            println!(
                "Öffentlicher Schlüssel: {}",
                public_key_hex(&config.signing_key)
            );
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Stopped => {
            println!("GESTOPPT: Es ist kein Paket entstanden.");
            Ok(ExitCode::from(2))
        }
    }
}

fn show_public_key(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let key_file = PathBuf::from(required(&mut options, "key-file")?);
    no_leftovers(&options)?;
    println!("{}", public_key_hex(&read_signing_key(&key_file)?));
    Ok(ExitCode::SUCCESS)
}

fn layers(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let database = PathBuf::from(required(&mut options, "database")?);
    let out = PathBuf::from(required(&mut options, "out")?);
    no_leftovers(&options)?;

    let data = NavStore::open(&database)?.load_all()?;
    write_layers(&data, &out)?;
    println!(
        "{} Lufträume, {} Flugplätze, {} Navaids, {} Hindernisse, {} Meldepunkte nach {}",
        data.airspaces.len(),
        data.airports.len(),
        data.navaids.len(),
        data.obstacles.len(),
        data.reporting_points.len(),
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}
