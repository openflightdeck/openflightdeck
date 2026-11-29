//! `ofd`: Headless-Planer und Fixture-Läufer. Später auch der MCP-Kanal.
//!
//! Das Programm rechnet nichts selbst. Es baut aus den Argumenten einen
//! Command des Kerns, führt ihn aus und schreibt das Ergebnis als Text.

// Das CLI gibt seine Ergebnisse bewusst auf stdout aus.
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod render;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ofd_core::packages::parse_public_key;
use ofd_core::plan::DEFAULT_RESERVE;
use ofd_core::{Clock, Command, Core, Outcome, PlanRoute, WaypointRef};
use ofd_flight::{FuelFlow, Performance, Wind};
use ofd_units::{Speed, TrueCourse};

const HELP: &str = "Befehle:
  plan --data <paketordner> [Navlog] <wegpunkt> <wegpunkt> [<wegpunkt> ...]
        Route planen und alle Lufträume entlang der Route auflisten.
        Ein Wegpunkt ist eine ICAO-Ortskennung (EDAZ) oder Breite,Länge in
        Dezimalgrad (52.2036,13.1586; Süd und West negativ).
        Mit --tas kommt das Navlog dazu:
          --tas <kt>            wahre Eigengeschwindigkeit im Reiseflug
          --wind <grad>/<kt>    Wind aus dieser Richtung (rechtweisend), z.B. 240/15
          --burn <l/h>          Verbrauch im Reiseflug
          --reserve <min>       Reserve in Minuten (sonst 30)
          --date <JJJJ-MM-TT>   Datum für die Missweisung (sonst heute)
  search --data <paketordner> <text>
        Flugplätze, Funkfeuer und Meldepunkte über Kennung oder Namen suchen.
  nearest --data <paketordner> <breite,länge>
        Die nächsten Flugplätze zu einem Ort.
  airport --data <paketordner> <kennung>
        Pisten, Frequenzen und Höhe eines Flugplatzes.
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
        "plan" => with_core(&rest, &PLAN_OPTIONS, |arguments| {
            if arguments.positional.is_empty() {
                return Err(Failure::Usage("plan braucht Wegpunkte".to_owned()));
            }
            let waypoints = arguments
                .positional
                .iter()
                .map(|text| WaypointRef::parse(text))
                .collect::<Result<Vec<_>, _>>()
                .map_err(|err| Failure::Usage(err.to_string()))?;
            let mut commands = Vec::new();
            if let Some(planning) = planning(arguments)? {
                commands.push(planning);
            }
            commands.push(Command::PlanRoute(PlanRoute { waypoints }));
            Ok(commands)
        }),
        "search" => with_core(&rest, &[], |arguments| {
            if arguments.positional.is_empty() {
                return Err(Failure::Usage("search braucht einen Suchtext".to_owned()));
            }
            Ok(vec![Command::Search {
                text: arguments.positional.join(" "),
                near: None,
                clock: now()?,
            }])
        }),
        "nearest" => with_core(&rest, &[], |arguments| {
            let position = match arguments.positional.as_slice() {
                [text] => match WaypointRef::parse(text) {
                    Ok(WaypointRef::Position(position)) => position,
                    _ => {
                        return Err(Failure::Usage(format!(
                            "„{text}“ ist kein Ort; erwartet wird Breite,Länge wie 52.2036,13.1586"
                        )));
                    }
                },
                _ => return Err(Failure::Usage("nearest braucht genau einen Ort".to_owned())),
            };
            Ok(vec![Command::NearestAirports {
                from: Some(position),
                clock: now()?,
            }])
        }),
        "airport" => with_core(&rest, &[], |arguments| {
            match arguments.positional.as_slice() {
                [code] => match WaypointRef::parse(code) {
                    Ok(reference @ WaypointRef::Airport(_)) => {
                        Ok(vec![Command::DescribeAirport(reference)])
                    }
                    _ => Err(Failure::Usage(format!(
                        "„{code}“ ist keine ICAO-Ortskennung"
                    ))),
                },
                _ => Err(Failure::Usage(
                    "airport braucht genau eine Kennung".to_owned(),
                )),
            }
        }),
        "data" => with_core(&rest, &[], |arguments| match arguments.positional.first() {
            Some(unexpected) => Err(Failure::Usage(format!(
                "unerwartetes Argument „{unexpected}“"
            ))),
            None => Ok(vec![Command::DescribeData]),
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

/// Optionen, die nur `plan` kennt.
const PLAN_OPTIONS: [&str; 5] = ["--tas", "--wind", "--burn", "--reserve", "--date"];

/// Die Argumente eines Befehls nach den gemeinsamen Optionen.
struct Arguments {
    /// Was keine Option ist, in der Reihenfolge des Aufrufs.
    positional: Vec<String>,
    /// Optionen des Befehls mit ihrem Wert.
    options: Vec<(String, String)>,
}

impl Arguments {
    fn option(&self, name: &str) -> Option<&str> {
        self.options
            .iter()
            .find(|(option, _)| option == name)
            .map(|(_, value)| value.as_str())
    }

    /// Wert einer Option als Zahl in einem sinnvollen Bereich.
    fn number(&self, name: &str, min: f64, max: f64) -> Result<Option<f64>, Failure> {
        let Some(text) = self.option(name) else {
            return Ok(None);
        };
        match text.replace(',', ".").parse::<f64>() {
            Ok(value) if value.is_finite() && (min..=max).contains(&value) => Ok(Some(value)),
            _ => Err(Failure::Usage(format!(
                "{name} erwartet eine Zahl zwischen {min} und {max}, nicht „{text}“"
            ))),
        }
    }
}

/// Jetzt nach der Uhr des Rechners.
fn now() -> Result<Clock, Failure> {
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs_f64();
    Clock::from_seconds(0.0, unix).map_err(|err| Failure::Failed(err.to_string()))
}

/// Mittag in UTC am Tag `text` (`JJJJ-MM-TT`).
fn noon(text: &str) -> Result<Clock, Failure> {
    let wrong = || Failure::Usage(format!("--date erwartet JJJJ-MM-TT, nicht „{text}“"));
    let date = ofd_navdata::CalendarDate::parse(text).map_err(|_| wrong())?;
    // Tage seit dem 1.1.1970 über die Zahl der Tage bis zum Datum.
    let from = ofd_navdata::CalendarDate::new(1970, 1, 1).map_err(|_| wrong())?;
    let days = ofd_core::time::days_between(from, date);
    if days < 0 {
        return Err(wrong());
    }
    // Die Zahl der Tage ist klein; die Umwandlung ist verlustfrei.
    Clock::from_seconds(0.0, days as f64 * 86_400.0 + 43_200.0).map_err(|_| wrong())
}

/// Baut aus den Optionen für das Navlog den Command `plan.parameters`, wenn
/// eine Reisegeschwindigkeit angegeben ist.
fn planning(arguments: &Arguments) -> Result<Option<Command>, Failure> {
    let usage = |text: String| Failure::Usage(text);
    let Some(tas) = arguments.number("--tas", 20.0, 500.0)? else {
        for option in ["--wind", "--burn", "--reserve", "--date"] {
            if arguments.option(option).is_some() {
                return Err(usage(format!("{option} braucht --tas")));
            }
        }
        return Ok(None);
    };
    let unusable = |err: &dyn std::fmt::Display| Failure::Usage(err.to_string());
    let wind = match arguments.option("--wind") {
        None => None,
        Some(text) => {
            let wrong = || {
                usage(format!(
                    "--wind erwartet Richtung/Geschwindigkeit wie 240/15, nicht „{text}“"
                ))
            };
            let (from, speed) = text.split_once('/').ok_or_else(wrong)?;
            let from: f64 = from.trim().parse().map_err(|_| wrong())?;
            let speed: f64 = speed.trim().parse().map_err(|_| wrong())?;
            if !(0.0..=360.0).contains(&from) || !(0.0..=200.0).contains(&speed) {
                return Err(wrong());
            }
            Some(Wind {
                from: TrueCourse::from_degrees(from).map_err(|err| unusable(&err))?,
                speed: Speed::from_kt(speed).map_err(|err| unusable(&err))?,
            })
        }
    };
    let fuel_flow = arguments
        .number("--burn", 0.1, 2000.0)?
        .map(FuelFlow::from_liters_per_hour)
        .transpose()
        .map_err(|err| unusable(&err))?;
    let reserve = match arguments.number("--reserve", 0.0, 600.0)? {
        Some(minutes) => Duration::from_secs_f64(minutes * 60.0),
        None => DEFAULT_RESERVE,
    };
    let clock = match arguments.option("--date") {
        Some(text) => noon(text)?,
        None => now()?,
    };
    Ok(Some(Command::SetPlanning {
        performance: Some(Performance {
            true_airspeed: Speed::from_kt(tas).map_err(|err| unusable(&err))?,
            fuel_flow,
            reserve,
        }),
        wind,
        clock,
    }))
}

/// Liest die gemeinsamen Optionen und die in `known` genannten Optionen des
/// Befehls, öffnet das Paket, lässt `build` aus den Argumenten die Commands
/// bauen, führt sie der Reihe nach aus und gibt das Ergebnis des letzten
/// aus.
fn with_core(
    args: &[String],
    known: &[&str],
    build: impl FnOnce(&Arguments) -> Result<Vec<Command>, Failure>,
) -> Result<(), Failure> {
    let mut data = None;
    let mut also_trusted = Vec::new();
    let mut arguments = Arguments {
        positional: Vec::new(),
        options: Vec::new(),
    };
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
            option if known.contains(&option) => {
                let text = value(option)?;
                arguments.options.push((option.to_owned(), text));
            }
            // Negative Koordinaten beginnen mit einem Minus und sind keine Option.
            option if option.starts_with("--") => {
                return Err(Failure::Usage(format!("unbekannte Option {option}")));
            }
            _ => arguments.positional.push(arg.clone()),
        }
    }
    let data = data.ok_or_else(|| Failure::Usage("--data fehlt".to_owned()))?;
    let commands = build(&arguments)?;

    let failed = |err: ofd_core::CoreError| Failure::Failed(err.to_string());
    let mut core = Core::open_trusting(&data, &also_trusted).map_err(failed)?;
    let mut outcome = None;
    for command in commands {
        outcome = Some(core.execute(command).map_err(failed)?);
    }
    match outcome {
        Some(Outcome::Data(status)) => print!("{}", render::data(&status)),
        Some(Outcome::RoutePlanned(plan)) => print!("{}", render::route_plan(&plan)),
        Some(Outcome::Found { hits, data }) => print!("{}", render::found(&hits, &data)),
        Some(Outcome::Nearest {
            airports,
            from,
            data,
        }) => print!("{}", render::nearest(&airports, from, &data)),
        Some(Outcome::Airport { airport, data }) => {
            print!("{}", render::airport(&airport, &data));
        }
        // Die übrigen Commands gehören zur Karte der App.
        Some(
            Outcome::Done
            | Outcome::Ignored
            | Outcome::Inspected(_)
            | Outcome::Route(_)
            | Outcome::RouteHit(_),
        )
        | None => {
            return Err(Failure::Failed(
                "dieser Befehl hat im CLI keine Ausgabe".to_owned(),
            ));
        }
    }
    Ok(())
}
