//! `ofd`: Headless-Planer und Fixture-Läufer. Später auch der MCP-Kanal.
//!
//! Das Programm rechnet nichts selbst. Es baut aus den Argumenten einen
//! Command des Kerns, führt ihn aus und schreibt das Ergebnis als Text.

// Das CLI gibt seine Ergebnisse bewusst auf stdout aus.
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod render;

use std::path::PathBuf;
use std::process::ExitCode;

use ofd_core::packages::parse_public_key;
use ofd_core::{Command, Core, Outcome, PlanRoute, WaypointRef};

const HELP: &str = "Befehle:
  plan --data <paketordner> <wegpunkt> <wegpunkt> [<wegpunkt> ...]
        Route planen und alle Lufträume entlang der Route auflisten.
        Ein Wegpunkt ist eine ICAO-Ortskennung (EDAZ) oder Breite,Länge in
        Dezimalgrad (52.2036,13.1586; Süd und West negativ).
  data --data <paketordner>
        Zeigen, welche Daten das Paket enthält: Quellen, Datenstand, Lizenz.

Optionen:
  --data <paketordner>   Navigationsdatenpaket mit navdata.sqlite, manifest.json
                         und manifest.sig. Es wird nur benutzt, wenn Signatur
                         und Prüfsummen stimmen.
  --also-trust <hex>     Zusätzlich einem öffentlichen Schlüssel vertrauen, für
                         selbst gebaute Testpakete.

Ende mit 0: ausgeführt. 1: Fehler. 2: falscher Aufruf.";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let rest: Vec<String> = args.collect();
    let result = match command.as_str() {
        "plan" => with_core(&rest, |waypoints| {
            if waypoints.is_empty() {
                return Err(Failure::Usage("plan braucht Wegpunkte".to_owned()));
            }
            let waypoints = waypoints
                .iter()
                .map(|text| WaypointRef::parse(text))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|err| Failure::Usage(err.to_string()))?;
            Ok(Command::PlanRoute(PlanRoute { waypoints }))
        }),
        "data" => with_core(&rest, |extra| match extra.first() {
            Some(unexpected) => Err(Failure::Usage(format!(
                "unerwartetes Argument „{unexpected}“"
            ))),
            None => Ok(Command::DescribeData),
        }),
        "" | "help" | "--help" | "-h" => {
            println!("ofd {}\n\n{HELP}", ofd_core::VERSION);
            Ok(())
        }
        other => Err(Failure::Usage(format!("unbekannter Befehl „{other}“"))),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(message)) => {
            eprintln!("ofd: {message}\n\n{HELP}");
            ExitCode::from(2)
        }
        Err(Failure::Failed(message)) => {
            eprintln!("ofd: {message}");
            ExitCode::FAILURE
        }
    }
}

enum Failure {
    /// Der Aufruf ist unvollständig oder widersprüchlich.
    Usage(String),
    /// Der Kern hat den Command abgelehnt.
    Failed(String),
}

/// Liest die gemeinsamen Optionen, öffnet das Paket, lässt `build` aus den
/// übrigen Argumenten den Command bauen, führt ihn aus und gibt das Ergebnis
/// aus.
fn with_core(
    args: &[String],
    build: impl FnOnce(&[String]) -> Result<Command, Failure>,
) -> Result<(), Failure> {
    let mut data = None;
    let mut also_trusted = Vec::new();
    let mut positional = Vec::new();
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        let mut value = |name: &str| {
            iter.next()
                .cloned()
                .ok_or_else(|| Failure::Usage(format!("Wert für {name} fehlt")))
        };
        match arg.as_str() {
            "--data" => data = Some(PathBuf::from(value("--data")?)),
            "--also-trust" => {
                let key = parse_public_key(&value("--also-trust")?).map_err(|_| {
                    Failure::Usage("--also-trust erwartet 64 Hex-Zeichen".to_owned())
                })?;
                also_trusted.push(key);
            }
            // Negative Koordinaten beginnen mit einem Minus und sind keine Option.
            option if option.starts_with("--") => {
                return Err(Failure::Usage(format!("unbekannte Option {option}")));
            }
            _ => positional.push(arg.clone()),
        }
    }
    let data = data.ok_or_else(|| Failure::Usage("--data fehlt".to_owned()))?;
    let command = build(&positional)?;

    let failed = |err: ofd_core::CoreError| Failure::Failed(err.to_string());
    let mut core = Core::open_trusting(&data, &also_trusted).map_err(failed)?;
    let outcome = core.execute(command).map_err(failed)?;
    match outcome {
        Outcome::Data(status) => print!("{}", render::data(&status)),
        Outcome::RoutePlanned(plan) => print!("{}", render::route_plan(&plan)),
        // Das CLI baut bisher nur die beiden Commands oben; die übrigen
        // gehören zur Karte der App.
        Outcome::Done | Outcome::Ignored | Outcome::Inspected(_) => {
            return Err(Failure::Failed(
                "dieser Befehl hat im CLI keine Ausgabe".to_owned(),
            ));
        }
    }
    Ok(())
}
