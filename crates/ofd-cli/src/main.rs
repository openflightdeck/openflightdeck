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
use ofd_core::sim::{PathPoint, SimulatedFlight};
use ofd_core::{Clock, Command, Core, Outcome, Phase, PhaseChange, PlanRoute, WaypointRef};
use ofd_flight::{FuelFlow, Performance, Wind};
use ofd_geo::LatLon;
use ofd_units::{AltitudeAmsl, Qnh, Speed, TrueCourse};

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
        Mit --altitude trennt der Planer die Lufträume, die in dieser Höhe
        durchflogen werden, von denen darüber und darunter:
          --altitude <ft>       geplante Reiseflughöhe in Fuß über dem Meer
          --qnh <hPa>           QNH für Grenzen als Flugfläche
          --terrain <paket>     Geländepaket: Abstand zum Gelände und Grenzen
                                über Grund
  replay --data <paketordner> [--terrain <paket>] [--flight <nummer>] <datei>
        Simulierte Flüge aus einer Datei wie fixtures/alerts/flights-de.json
        durch den Kern spielen und jede Luftraumwarnung mit Zeitpunkt
        ausgeben. Ohne --flight alle Flüge der Datei, sonst den mit dieser
        Nummer (ab 1).
  fly --data <paketordner> [--terrain <paket>] [--altitude <ft>] [--tas <kt>]
      [<wegpunkt> <wegpunkt> ...]
        Einen ganzen Flug von Stand zu Stand simulieren: entlang der Route,
        ohne Wegpunkte zwei Platzrunden in Schönhagen mit Touch-and-go. Gibt
        aus, wann die App den Bereich wechselt, wann der Kern Abheben und
        Aufsetzen erkennt, was die Zeile „Nächste Zone“ nennt, jede
        Luftraumwarnung und am Ende die Zeiten des Flugs. Ohne --terrain
        entscheidet nur die Geschwindigkeit über Abheben und Aufsetzen; ein
        Touch-and-go ist dann nicht zu erkennen.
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
            commands.extend(altitude(arguments)?);
            commands.push(Command::PlanRoute(PlanRoute { waypoints }));
            Ok(commands)
        }),
        "replay" => replay(&rest),
        "fly" => fly(&rest),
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
const PLAN_OPTIONS: [&str; 7] = [
    "--tas",
    "--wind",
    "--burn",
    "--reserve",
    "--date",
    "--altitude",
    "--qnh",
];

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

/// Baut aus `--altitude` und `--qnh` die Commands `altimeter.qnh` und
/// `plan.altitude`.
fn altitude(arguments: &Arguments) -> Result<Vec<Command>, Failure> {
    let unusable = |err: &dyn std::fmt::Display| Failure::Usage(err.to_string());
    let Some(feet) = arguments.number("--altitude", 0.0, 60_000.0)? else {
        if arguments.option("--qnh").is_some() {
            return Err(Failure::Usage("--qnh braucht --altitude".to_owned()));
        }
        return Ok(Vec::new());
    };
    let mut commands = Vec::new();
    if let Some(hpa) = arguments.number("--qnh", Qnh::MIN_HPA, Qnh::MAX_HPA)? {
        commands.push(Command::SetQnh(Some(
            Qnh::from_hpa(hpa).map_err(|err| unusable(&err))?,
        )));
    }
    commands.push(Command::SetPlannedAltitude(Some(
        AltitudeAmsl::from_ft(feet).map_err(|err| unusable(&err))?,
    )));
    Ok(commands)
}

/// Die Pakete, mit denen ein Befehl arbeitet.
struct Packages {
    data: PathBuf,
    terrain: Option<PathBuf>,
    also_trusted: Vec<[u8; 32]>,
}

impl Packages {
    /// Öffnet die Pakete. Benutzt werden sie nur, wenn Signatur und
    /// Prüfsummen stimmen.
    fn open(&self) -> Result<Core, Failure> {
        let failed = |err: ofd_core::CoreError| Failure::Failed(err.to_string());
        let mut core = Core::open_trusting(&self.data, &self.also_trusted).map_err(failed)?;
        if let Some(terrain) = &self.terrain {
            core.open_terrain(terrain).map_err(failed)?;
        }
        Ok(core)
    }
}

/// Liest die gemeinsamen Optionen und die in `known` genannten Optionen des
/// Befehls.
fn parse(args: &[String], known: &[&str]) -> Result<(Packages, Arguments), Failure> {
    let mut data = None;
    let mut terrain = None;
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
            "--terrain" => terrain = Some(PathBuf::from(value("--terrain")?)),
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
    Ok((
        Packages {
            data,
            terrain,
            also_trusted,
        },
        arguments,
    ))
}

/// Öffnet die Pakete, lässt `build` aus den Argumenten die Commands bauen,
/// führt sie der Reihe nach aus und gibt das Ergebnis des letzten aus.
fn with_core(
    args: &[String],
    known: &[&str],
    build: impl FnOnce(&Arguments) -> Result<Vec<Command>, Failure>,
) -> Result<(), Failure> {
    let (packages, arguments) = parse(args, known)?;
    // Erst der Aufruf, dann die Pakete: Ein falscher Aufruf ist ein falscher
    // Aufruf, auch wenn das Paket fehlt.
    let commands = build(&arguments)?;
    let mut core = packages.open()?;
    let failed = |err: ofd_core::CoreError| Failure::Failed(err.to_string());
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
            | Outcome::RouteHit(_)
            | Outcome::Acknowledged(_)
            | Outcome::Profile(_)
            | Outcome::Phase(_),
        )
        | None => {
            return Err(Failure::Failed(
                "dieser Befehl hat im CLI keine Ausgabe".to_owned(),
            ));
        }
    }
    Ok(())
}

/// `replay`: spielt simulierte Flüge durch die Commands des Kerns und gibt
/// jede Änderung der Luftraumwarnungen aus (CLI-006).
fn replay(args: &[String]) -> Result<(), Failure> {
    let (packages, arguments) = parse(args, &["--flight"])?;
    let [file] = arguments.positional.as_slice() else {
        return Err(Failure::Usage(
            "replay braucht genau eine Datei mit Flügen".to_owned(),
        ));
    };
    let flight_number = arguments.number("--flight", 1.0, 10_000.0)?;
    let mut core = packages.open()?;
    let unreadable = |detail: String| Failure::Failed(format!("{file}: {detail}"));
    let text = std::fs::read_to_string(file).map_err(|err| unreadable(err.to_string()))?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|err| unreadable(err.to_string()))?;
    let flights = json
        .get("flights")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| unreadable("keine Liste „flights“".to_owned()))?;
    let chosen: Vec<&serde_json::Value> = match flight_number {
        // Der Wert ist eine kleine positive Zahl.
        Some(number) => vec![
            flights
                .get(number as usize - 1)
                .ok_or_else(|| Failure::Usage(format!("die Datei hat {} Flüge", flights.len())))?,
        ],
        None => flights.iter().collect(),
    };

    let failed = |err: &dyn std::fmt::Display| Failure::Failed(err.to_string());
    let mut started = Duration::ZERO;
    for flight in chosen {
        let field = |value: &serde_json::Value, name: &str| {
            value
                .get(name)
                .and_then(serde_json::Value::as_f64)
                .ok_or_else(|| unreadable(format!("„{name}“ fehlt oder ist keine Zahl")))
        };
        let mut points = Vec::new();
        let listed = flight.get("points").and_then(serde_json::Value::as_array);
        for point in listed.map_or(&[][..], Vec::as_slice) {
            points.push(PathPoint {
                position: LatLon::new(field(point, "lat")?, field(point, "lon")?)
                    .map_err(|err| unreadable(err.to_string()))?,
                altitude: AltitudeAmsl::from_ft(field(point, "altitude_ft")?)
                    .map_err(|err| unreadable(err.to_string()))?,
            });
        }
        let speed = Speed::from_kt(field(flight, "ground_speed_kt")?)
            .map_err(|err| unreadable(err.to_string()))?;
        let qnh = match flight.get("qnh_hpa").and_then(serde_json::Value::as_f64) {
            Some(hpa) => Some(Qnh::from_hpa(hpa).map_err(|err| unreadable(err.to_string()))?),
            None => None,
        };
        let path = SimulatedFlight::along(points, speed, started)
            .map_err(|err| unreadable(err.to_string()))?;
        let duration = path.duration().unwrap_or(Duration::ZERO);

        core.execute(Command::SetQnh(qnh))
            .map_err(|err| failed(&err))?;
        let name = flight
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("Flug ohne Namen");
        print!("{}", render::replay_header(name, speed, qnh, duration));
        let sounds_before = core.display(clock_at(started)?).alert_sounds;
        let mut shown = Vec::new();
        let mut second = 0;
        while Duration::from_secs(second) < duration {
            let time = started + Duration::from_secs(second);
            let fix = path.fix_at(time).map_err(|err| failed(&err))?;
            core.execute(Command::ReportPosition(fix))
                .map_err(|err| failed(&err))?;
            let state = core.display(clock_at(time)?);
            print!("{}", render::replay_changes(second, &shown, &state.alerts));
            shown = state.alerts;
            second += 1;
        }
        let sounds = core.display(clock_at(started + duration)?).alert_sounds - sounds_before;
        println!(
            "  Ende nach {}, Warntöne: {sounds}\n",
            render::clock_time(second)
        );
        // Der nächste Flug beginnt deutlich später, damit keine Warnung und
        // keine Quittung des vorigen nachwirkt.
        started += duration + Duration::from_secs(3600);
    }
    match core.data() {
        Some(data) => print!("{}", render::data(data)),
        None => return Err(Failure::Failed("keine Navigationsdaten geladen".to_owned())),
    }
    Ok(())
}

/// So lange läuft ein simulierter ganzer Flug im CLI höchstens.
const LONGEST_FLIGHT: u64 = 8 * 3600;

/// `fly`: simuliert einen ganzen Flug durch die Commands des Kerns und gibt
/// aus, was sich dabei ändert (CLI-007).
fn fly(args: &[String]) -> Result<(), Failure> {
    let (packages, arguments) = parse(args, &["--altitude", "--tas", "--qnh"])?;
    let waypoints = arguments
        .positional
        .iter()
        .map(|text| WaypointRef::parse(text))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| Failure::Usage(err.to_string()))?;
    if waypoints.len() == 1 {
        return Err(Failure::Usage(
            "fly braucht mindestens zwei Wegpunkte oder keinen".to_owned(),
        ));
    }
    let failed = |err: &dyn std::fmt::Display| Failure::Failed(err.to_string());
    let mut commands = altitude(&arguments)?;
    if let Some(tas) = arguments.number("--tas", 20.0, 500.0)? {
        commands.push(Command::SetPlanning {
            performance: Some(Performance {
                true_airspeed: Speed::from_kt(tas)
                    .map_err(|err| Failure::Usage(err.to_string()))?,
                fuel_flow: None,
                reserve: DEFAULT_RESERVE,
            }),
            wind: None,
            clock: now()?,
        });
    }
    let named = !waypoints.is_empty();
    if named {
        commands.push(Command::PlanRoute(PlanRoute { waypoints }));
    }
    let mut core = packages.open()?;
    for command in commands {
        core.execute(command).map_err(|err| failed(&err))?;
    }
    // Die Uhr zuerst: Die Zeiten des Flugs brauchen eine Uhrzeit.
    let _ = core.display(clock_at(Duration::ZERO)?);
    core.execute(Command::SimulateFlight {
        time: Duration::ZERO,
    })
    .map_err(|err| failed(&err))?;
    println!(
        "{}",
        if named {
            "Simulierter Flug entlang der Route"
        } else {
            "Simulierte Platzrunden in Schönhagen (EDAZ) mit Touch-and-go"
        }
    );
    let mut before = None;
    let mut second = 0;
    loop {
        let time = Duration::from_secs(second);
        core.execute(Command::AdvanceSimulation { time })
            .map_err(|err| failed(&err))?;
        let state = core.display(clock_at(time)?);
        print!(
            "{}",
            render::flight_changes(second, before.as_ref(), &state)
        );
        let offered = state.phase.offer_end;
        before = Some(state);
        if offered {
            break;
        }
        if second >= LONGEST_FLIGHT {
            return Err(Failure::Failed(
                "der Flug endet nicht: Der Kern hat keine Landung mit Stillstand erkannt"
                    .to_owned(),
            ));
        }
        second += 1;
    }
    // „Flug beenden“: im Stand ohne Bestätigung.
    let end = Command::SetPhase {
        phase: Phase::Debrief,
        confirmed: false,
        clock: clock_at(Duration::from_secs(second))?,
    };
    match core.execute(end).map_err(|err| failed(&err))? {
        Outcome::Phase(PhaseChange::Set(phase)) => {
            println!(
                "  {}  {:<9} {phase}\n",
                render::clock_time(second),
                "Bereich"
            );
        }
        other => return Err(Failure::Failed(format!("unerwartetes Ergebnis: {other:?}"))),
    }
    let state = core.display(clock_at(Duration::from_secs(second))?);
    match state.phase.last_flight {
        Some(report) => print!("{}", render::flight_summary(&report)),
        None => return Err(Failure::Failed("kein Flug erkannt".to_owned())),
    }
    match core.data() {
        Some(data) => print!("{}", render::data(data)),
        None => return Err(Failure::Failed("keine Navigationsdaten geladen".to_owned())),
    }
    Ok(())
}

/// Die Uhr zum Zeitpunkt `monotonic` eines nachgespielten Flugs. Die Uhrzeit
/// ist die des Rechners beim Aufruf; befristete Lufträume gelten wie heute.
fn clock_at(monotonic: Duration) -> Result<Clock, Failure> {
    now()?
        .at(monotonic)
        .map_err(|err| Failure::Failed(err.to_string()))
}
