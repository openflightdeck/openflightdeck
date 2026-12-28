//! `ofd`: Headless-Planer und Fixture-Läufer. Später auch der MCP-Kanal.
//!
//! Das Programm rechnet nichts selbst. Es baut aus den Argumenten einen
//! Command des Kerns, führt ihn aus und schreibt das Ergebnis als Text.

// Das CLI gibt seine Ergebnisse bewusst auf stdout aus.
#![allow(clippy::print_stdout, clippy::print_stderr)]

mod aircraft;
mod render;

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use ofd_core::packages::parse_public_key;
use ofd_core::plan::DEFAULT_RESERVE;
use ofd_core::sim::{PathPoint, SimulatedFlight};
use ofd_core::{
    AircraftId, Clock, Command, Core, Outcome, Phase, PhaseChange, PilotInfo, PlanRoute,
    PlannedStop, RouteEdit, WaypointRef, WeatherKind,
};
use ofd_flight::{AircraftProfile, FuelFlow, FuelVolume, LoadSheet, SpeedUnit, Wind};
use ofd_geo::LatLon;
use ofd_navdata::UtcTime;
use ofd_traffic::capture::{Payload, parse_capture};

use crate::aircraft::AircraftFile;
use ofd_units::{AltitudeAmsl, Qnh, Speed, TrueCourse};

const HELP: &str = "Befehle:
  plan --data <paketordner> [Navlog] <wegpunkt> <wegpunkt> [<wegpunkt> ...]
        Route planen und alle Lufträume entlang der Route auflisten.
        Ein Wegpunkt ist eine ICAO-Ortskennung (EDAZ) oder Breite,Länge in
        Dezimalgrad (52.2036,13.1586; Süd und West negativ).
        Mit --tas kommt das Navlog dazu. Die Angaben zum Flugzeug werden im
        Kern zu einem Flugzeugprofil, das der Flug wählt:
          --tas <zahl>          wahre Eigengeschwindigkeit im Reiseflug
          --unit <kt|kmh>       Einheit von --tas und der Geschwindigkeiten in
                                der Ausgabe (sonst kt)
          --burn <l/h>          Verbrauch im Reiseflug
          --tank <l>            ausfliegbarer Tankinhalt
          --reserve <min>       Reserve in Minuten (sonst 30)
        Statt dieser Angaben nimmt --aircraft eine Flugzeugdatei: ein
        Flugzeug als JSON, wie fixtures/flight/aircraft-zweisitzer.json, mit
        Steig- und Sinkflug, Kraftstoff fürs Rollen, Beladeblatt und
        Checklisten. Nennt sie Steig- und Sinkflug, rechnet das Navlog damit.
          --aircraft <datei>    Flugzeugdatei
        Die Angaben zum Flug:
          --wind <grad>/<kt>    Wind aus dieser Richtung (rechtweisend), z.B. 240/15
          --fuel <l>            Kraftstoff an Bord beim Start (sonst voller Tank)
          --departure <zeit>    Abflugzeit in UTC, JJJJ-MM-TTThh:mmZ; damit
                                kommen Ankunft und Tageslicht am Ziel dazu
          --date <JJJJ-MM-TT>   Datum für die Missweisung (sonst das der
                                Abflugzeit, sonst heute)
        Mit --altitude trennt der Planer die Lufträume, die in dieser Höhe
        durchflogen werden, von denen darüber und darunter:
          --altitude <ft>       geplante Reiseflughöhe in Fuß über dem Meer
          --qnh <hPa>           QNH für Grenzen als Flugfläche
          --terrain <paket>     Geländepaket: Abstand zum Gelände und Grenzen
                                über Grund
        Zwischenlandungen teilen den Flug in Etappen, jede mit eigenem Navlog
        und Kraftstoff:
          --stop <kennung>[=<min>[,<l>]]
                                Zwischenlandung an diesem Flugplatz der Route,
                                mit der Zeit am Boden in Minuten (sonst 0) und,
                                wenn dort getankt wird, dem Kraftstoff an Bord
                                beim Weiterflug in Litern; je Platz einmal
        Ohne --wind rechnet das Navlog mit dem Höhenwind aus einer
        Windvorhersage, wenn der Aufruf eine nennt und --altitude und
        --departure dazu:
          --winds <datei>       Antwort von Open-Meteo (Modell ICON), wie die App
                                sie lädt und fixtures/wx/open-meteo-2026-12-02
                                sie zeigt
          --at <zeit>           Zeitpunkt des Abrufs in UTC, JJJJ-MM-TTThh:mmZ
                                (sonst jetzt)
  fpl --data <paketordner> [wie plan] [--pilot <name>] [--phone <nummer>]
      [--persons <zahl>] [--alternate <kennung> ...] [--remarks <text>]
      <wegpunkt> <wegpunkt> [<wegpunkt> ...]
        Der VFR-Flugplan zum Flug, je Etappe einer: die Felder des
        ICAO-Formulars, was noch fehlt, und die Meldung zum Aufgeben, sobald
        nichts mehr fehlt. Was der Flugplan über das Flugzeug wissen will,
        steht in der Flugzeugdatei unter „flight_plan“. Das Programm gibt den
        Flugplan nicht auf; das tut der Pilot bei der Flugberatung.
  brief --data <paketordner> [wie plan] <wegpunkt> <wegpunkt> [<wegpunkt> ...]
        Die Liste „Briefing“ für diesen Flug: was der Kern geprüft hat
        (Daten, Gelände, Lufträume, Kraftstoff, Masse und Schwerpunkt,
        Tageslicht, Wetter, NOTAMs, Flugplan) und was er nicht prüfen kann.
        Ein Gesamturteil gibt es nicht. Für Masse und Schwerpunkt braucht es
        --aircraft und die Beladung:
          --load <station>=<masse>   Masse an einer Station des Beladeblatts,
                                     in dessen Einheit; die Station mit Namen
                                     oder Nummer, je Station einmal
        Für die Zeile „NOTAMs“ braucht es --notams (siehe Optionen):
          --at <zeit>   jetzt, in UTC, JJJJ-MM-TTThh:mmZ; daran misst sich das
                        Alter der NOTAMs (sonst die Uhr des Rechners)
  notam --data <paketordner> --notams <notam-paket> [wie plan] [--at <zeit>]
        <wegpunkt> [<wegpunkt> ...]
        Die NOTAMs zu einem Flug: die der Flugplätze der Route, die entlang
        der Route und die gebietsweiten, für das Zeitfenster des Flugs (mit
        --departure und Navlog, sonst die nächsten 24 Stunden). Jedes NOTAM
        steht mit Klartext und im Wortlaut da; was voraussichtlich nicht
        betrifft, steht am Ende. Mit nur einer Kennung die NOTAMs dieses
        Flugplatzes. Ersetzt keine Flugberatung.
          --at <zeit>   jetzt, in UTC, JJJJ-MM-TTThh:mmZ (sonst die Uhr des
                        Rechners)
  wb --aircraft <datei> [--fuel <l>] [--load <station>=<masse> ...]
     [--data <paketordner> [wie plan] <wegpunkt> <wegpunkt> ...]
        Masse und Schwerpunkt aus dem Beladeblatt der Flugzeugdatei: der
        Beladeplan Zeile für Zeile, Masse und Schwerpunkt ohne Kraftstoff und
        beim Abflug, und das Urteil gegen die Grenzen des Beladeblatts. Mit
        Datenpaket und Wegpunkten kommt die Landung dazu: Der Kraftstoff für
        die Route stammt dann aus dem Navlog.
  checklist --aircraft <datei> [<name>]
        Die Checklisten der Flugzeugdatei, mit Namen die Punkte einer
        Checkliste. Braucht kein Datenpaket.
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
        Luftraumwarnung und am Ende die Zeiten des Flugs und den Eintrag im
        Logbuch, als Simulation gekennzeichnet. Ohne --terrain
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
  wx --data <paketordner> [--metar <datei>] [--taf <datei>] [--at <zeit>]
     [<kennung> ...]
        Wettermeldungen aus Dateien lesen, wie aviationweather.gov sie als
        Text liefert (eine Meldung je Zeile). Ohne Kennung alle METAR mit
        Flugkategorie und Alter. Mit Kennungen je Flugplatz das METAR im
        Wortlaut und gelesen, den Wind auf den Pisten und den TAF mit der
        Vorhersage; hat der Platz keine eigene Meldung, die der nächsten
        Station im Umkreis von 50 NM mit Entfernung.
          --at <zeit>   Zeitpunkt des Abrufs in UTC, JJJJ-MM-TTThh:mmZ; für
                        ihn gelten Alter und Vorhersage (sonst jetzt)
  traffic [--until <sekunden>] <mitschnitt>
        Den Mitschnitt eines Verkehrsempfängers (GDL90 oder NMEA eines
        FLARM, Format wie in fixtures/traffic) durch den Kern spielen und
        den Empfänger und die Ziele nennen: Entfernung, Peilung, relative
        Höhe. Mit --until nur bis zu dieser Sekunde des Mitschnitts.
        Braucht kein Datenpaket.

Optionen:
  --data <paketordner>   Navigationsdatenpaket mit navdata.sqlite, manifest.json
                         und manifest.sig. Es wird nur benutzt, wenn Signatur
                         und Prüfsummen stimmen.
  --notams <paket>       NOTAM-Paket mit notam.json, wie `ofd-pipeline notam` es
                         baut. Auch es wird nur benutzt, wenn Signatur und
                         Prüfsummen stimmen.
  --also-trust <hex>     Zusätzlich einem öffentlichen Schlüssel vertrauen, für
                         selbst gebaute Testpakete.

Ende mit 0: ausgeführt. 1: Fehler. 2: falscher Aufruf.";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let rest: Vec<String> = args.collect();
    let result = match command.as_str() {
        "plan" => with_core(&rest, &PLAN_OPTIONS, |arguments| {
            let mut commands = flight(arguments, "plan")?;
            // Zwischenlandungen und Höhenwind ändern den Plan nach
            // `route.plan`; der letzte Command nennt ihn, wie er dann ist.
            if arguments.option("--stop").is_some() || arguments.option("--winds").is_some() {
                commands.push(Command::DescribeRoute);
            }
            Ok(commands)
        }),
        "fpl" => with_core(&rest, &FPL_OPTIONS, flight_plan),
        "brief" => with_core(&rest, &BRIEF_OPTIONS, |arguments| {
            let mut commands = flight(arguments, "brief")?;
            commands.push(Command::DescribeBriefing {
                clock: at_or_now(arguments)?,
                local_offset_s: None,
            });
            Ok(commands)
        }),
        "notam" => notam(&rest),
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
        "wx" => wx(&rest),
        "traffic" => traffic(&rest),
        "wb" => wb(&rest),
        "checklist" => checklist(&rest),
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

/// Optionen, die `plan` kennt.
const PLAN_OPTIONS: [&str; 15] = [
    "--stop",
    "--winds",
    "--at",
    "--aircraft",
    "--tas",
    "--unit",
    "--wind",
    "--burn",
    "--tank",
    "--reserve",
    "--fuel",
    "--departure",
    "--date",
    "--altitude",
    "--qnh",
];

/// Optionen von `fpl`: die von `plan` und die Angaben des Piloten zum
/// Flugplan.
const FPL_OPTIONS: [&str; 20] = [
    "--stop",
    "--winds",
    "--at",
    "--aircraft",
    "--tas",
    "--unit",
    "--wind",
    "--burn",
    "--tank",
    "--reserve",
    "--fuel",
    "--departure",
    "--date",
    "--altitude",
    "--qnh",
    "--pilot",
    "--phone",
    "--persons",
    "--alternate",
    "--remarks",
];

/// Optionen von `brief` und `wb`: die von `plan` und die Beladung.
const LOAD_OPTIONS: [&str; 13] = [
    "--aircraft",
    "--tas",
    "--unit",
    "--wind",
    "--burn",
    "--tank",
    "--reserve",
    "--fuel",
    "--departure",
    "--date",
    "--altitude",
    "--qnh",
    "--load",
];

/// Optionen von `brief` und `notam`: die von `wb` und der Zeitpunkt „jetzt“.
const BRIEF_OPTIONS: [&str; 16] = [
    "--stop",
    "--winds",
    "--aircraft",
    "--tas",
    "--unit",
    "--wind",
    "--burn",
    "--tank",
    "--reserve",
    "--fuel",
    "--departure",
    "--date",
    "--altitude",
    "--qnh",
    "--load",
    "--at",
];

/// Das Flugzeug, das aus den Angaben der Befehlszeile entsteht: das erste
/// in einem frischen Kern.
const CLI_AIRCRAFT: AircraftId = AircraftId(1);

/// Baut aus den Argumenten von `plan` und `brief` die Commands für einen
/// Flug: Flugzeug anlegen und wählen, Angaben zum Flug, Route planen,
/// beladen.
fn flight(arguments: &Arguments, command: &str) -> Result<Vec<Command>, Failure> {
    if arguments.positional.is_empty() {
        return Err(Failure::Usage(format!("{command} braucht Wegpunkte")));
    }
    let file = aircraft_file(arguments)?;
    let mut commands = planning(arguments, file.as_ref())?;
    commands.extend(altitude(arguments)?);
    commands.push(route(arguments)?);
    commands.extend(stops(arguments)?);
    commands.extend(winds(arguments)?);
    // Die Beladung zuletzt: Die Landung braucht den Kraftstoff der Route.
    commands.extend(loads(arguments, file.as_ref())?);
    Ok(commands)
}

/// Baut aus jedem `--stop <kennung>[=<min>[,<l>]]` den Schritt `route.stop`
/// (FLT-006). Die Kennung meint den Wegpunkt der Route, der so heißt.
fn stops(arguments: &Arguments) -> Result<Vec<Command>, Failure> {
    let usage = |text: String| Failure::Usage(text);
    let mut commands = Vec::new();
    let mut seen = Vec::new();
    for text in arguments.all("--stop") {
        let wrong = || {
            usage(format!(
                "--stop erwartet Kennung, Kennung=Minuten oder Kennung=Minuten,Liter wie \
                 „EDAK=30,80“, nicht „{text}“"
            ))
        };
        let (code, rest) = text.split_once('=').unwrap_or((text, ""));
        let code = code.trim().to_uppercase();
        let index = arguments
            .positional
            .iter()
            .position(|waypoint| waypoint.to_uppercase() == code)
            .ok_or_else(|| usage(format!("--stop: „{code}“ ist kein Wegpunkt der Route")))?;
        if seen.contains(&index) {
            return Err(usage(format!("--stop nennt „{code}“ zweimal")));
        }
        seen.push(index);
        let (minutes, liters) = rest.split_once(',').unwrap_or((rest, ""));
        let number = |text: &str| -> Result<Option<f64>, Failure> {
            match text.trim() {
                "" => Ok(None),
                text => text
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite() && *value >= 0.0)
                    .map(Some)
                    .ok_or_else(wrong),
            }
        };
        let ground_time = Duration::try_from_secs_f64(number(minutes)?.unwrap_or(0.0) * 60.0)
            .map_err(|_| wrong())?;
        let fuel_on_departure = number(liters)?
            .map(FuelVolume::from_liters)
            .transpose()
            .map_err(|err| usage(format!("--stop „{text}“: {err}")))?;
        commands.push(Command::EditRoute(RouteEdit::SetStop {
            index,
            stop: Some(PlannedStop {
                ground_time,
                fuel_on_departure,
            }),
        }));
    }
    Ok(commands)
}

/// Baut aus `--winds <datei>` den Command `winds.ingest` (WX-004). Der
/// Zeitpunkt des Abrufs ist `--at`, sonst jetzt.
fn winds(arguments: &Arguments) -> Result<Vec<Command>, Failure> {
    let Some(file) = arguments.option("--winds") else {
        return Ok(Vec::new());
    };
    let body =
        std::fs::read_to_string(file).map_err(|err| Failure::Failed(format!("{file}: {err}")))?;
    Ok(vec![Command::IngestWinds {
        body,
        clock: at_or_now(arguments)?,
    }])
}

/// Baut die Commands von `ofd fpl` (FPL-001): der Flug wie bei `plan`, dazu
/// `aircraft.flight-plan`, `pilot.set`, `flightplan.details` und zuletzt
/// `flightplan.describe`.
fn flight_plan(arguments: &Arguments) -> Result<Vec<Command>, Failure> {
    let mut commands = flight(arguments, "fpl")?;
    let clock = now()?;
    if let Some(data) = aircraft_file(arguments)?.and_then(|file| file.flight_plan) {
        commands.push(Command::SetAircraftFlightPlan {
            id: CLI_AIRCRAFT,
            data: Some(data),
            clock,
        });
    }
    let text = |name: &str| arguments.option(name).unwrap_or_default().to_owned();
    commands.push(Command::SetPilot(PilotInfo {
        name: text("--pilot"),
        phone: text("--phone"),
    }));
    let persons = arguments
        .number("--persons", 1.0, 999.0)?
        .map(|persons| persons.round() as u16);
    commands.push(Command::SetFlightPlanDetails {
        persons,
        alternates: arguments
            .all("--alternate")
            .into_iter()
            .map(str::to_owned)
            .collect(),
        remarks: text("--remarks"),
        clock,
    });
    commands.push(Command::DescribeFlightPlan);
    Ok(commands)
}

/// Der Command `route.plan` aus den Wegpunkten des Aufrufs.
fn route(arguments: &Arguments) -> Result<Command, Failure> {
    let waypoints = arguments
        .positional
        .iter()
        .map(|text| WaypointRef::parse(text))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| Failure::Usage(err.to_string()))?;
    Ok(Command::PlanRoute(PlanRoute { waypoints }))
}

/// Liest die Flugzeugdatei aus `--aircraft`, wenn der Aufruf eine nennt.
fn aircraft_file(arguments: &Arguments) -> Result<Option<AircraftFile>, Failure> {
    let Some(file) = arguments.option("--aircraft") else {
        return Ok(None);
    };
    let unreadable = |detail: &dyn std::fmt::Display| Failure::Failed(format!("{file}: {detail}"));
    let text = std::fs::read_to_string(file).map_err(|err| unreadable(&err))?;
    let mut read = aircraft::parse(&text).map_err(|err| unreadable(&err))?;
    // Der Kern prüft das Flugzeug wie eine Eingabe in der App.
    read.profile = read.profile.checked().map_err(|err| unreadable(&err))?;
    Ok(Some(read))
}

/// Baut aus jedem `--load <station>=<masse>` den Command `flight.loading`.
/// Die Station steht mit ihrem Namen oder ihrer Nummer im Beladeblatt, die
/// Masse in dessen Einheit.
fn loads(arguments: &Arguments, file: Option<&AircraftFile>) -> Result<Vec<Command>, Failure> {
    let given = arguments.all("--load");
    if given.is_empty() {
        return Ok(Vec::new());
    }
    let usage = |text: String| Failure::Usage(text);
    let Some(file) = file else {
        return Err(usage(
            "--load braucht --aircraft mit einem Beladeblatt".to_owned(),
        ));
    };
    let Some(sheet) = &file.profile.load_sheet else {
        return Err(usage(format!(
            "--load: „{}“ hat kein Beladeblatt",
            file.profile.name
        )));
    };
    let clock = now()?;
    let mut commands = Vec::new();
    let mut loaded = Vec::new();
    for text in given {
        let wrong = || {
            usage(format!(
                "--load erwartet Station=Masse wie „Gepäck=12“, nicht „{text}“"
            ))
        };
        let (station, mass) = text.rsplit_once('=').ok_or_else(wrong)?;
        let station = station_id(sheet, station.trim()).map_err(usage)?;
        if loaded.contains(&station) {
            return Err(usage(format!(
                "--load nennt die Station von „{text}“ zweimal"
            )));
        }
        loaded.push(station);
        let value: f64 = mass.trim().replace(',', ".").parse().map_err(|_| wrong())?;
        let mass = sheet
            .mass_unit
            .mass(value)
            .map_err(|err| usage(format!("--load „{text}“: {err}")))?;
        commands.push(Command::SetStationLoad {
            station,
            mass: Some(mass),
            clock,
        });
    }
    Ok(commands)
}

/// Die Kennung der Station, die `text` meint: ihr Name ohne Rücksicht auf
/// Groß- und Kleinschreibung oder ihre Nummer im Beladeblatt, ab 1.
fn station_id(sheet: &LoadSheet, text: &str) -> Result<u32, String> {
    let by_name = sheet
        .stations
        .iter()
        .find(|station| station.name.to_lowercase() == text.to_lowercase());
    let by_number = text
        .parse::<usize>()
        .ok()
        .and_then(|number| number.checked_sub(1))
        .and_then(|index| sheet.stations.get(index));
    match by_name.or(by_number) {
        Some(station) => Ok(station.id),
        None => {
            let names: Vec<String> = sheet
                .stations
                .iter()
                .enumerate()
                .map(|(index, station)| format!("{} {}", index + 1, station.name))
                .collect();
            Err(format!(
                "--load: Das Beladeblatt hat keine Station „{text}“; es hat: {}",
                names.join(", ")
            ))
        }
    }
}

/// Die Argumente eines Befehls nach den gemeinsamen Optionen.
struct Arguments {
    /// Was keine Option ist, in der Reihenfolge des Aufrufs.
    positional: Vec<String>,
    /// Optionen des Befehls mit ihrem Wert.
    options: Vec<(String, String)>,
}

impl Arguments {
    fn option(&self, name: &str) -> Option<&str> {
        self.all(name).into_iter().next()
    }

    /// Jeder Wert einer Option, die mehrmals stehen darf.
    fn all(&self, name: &str) -> Vec<&str> {
        self.options
            .iter()
            .filter(|(option, _)| option == name)
            .map(|(_, value)| value.as_str())
            .collect()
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

/// Der Zeitpunkt aus `--at`, sonst jetzt nach der Uhr des Rechners.
fn at_or_now(arguments: &Arguments) -> Result<Clock, Failure> {
    match arguments.option("--at") {
        Some(text) => {
            let time = utc_time("--at", text)?;
            Clock::from_seconds(0.0, ofd_core::time::unix_seconds(time))
                .map_err(|err| Failure::Usage(err.to_string()))
        }
        None => now(),
    }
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

/// Abflugzeit aus `JJJJ-MM-TTThh:mmZ` (wahlweise mit Sekunden).
fn departure(text: &str) -> Result<UtcTime, Failure> {
    utc_time("--departure", text)
}

/// Wert der Option `name` als Zeitpunkt aus `JJJJ-MM-TTThh:mmZ` (wahlweise
/// mit Sekunden).
fn utc_time(name: &str, text: &str) -> Result<UtcTime, Failure> {
    let full = match text.len() {
        17 => text.replacen('Z', ":00Z", 1),
        _ => text.to_owned(),
    };
    UtcTime::parse(&full).map_err(|_| {
        Failure::Usage(format!(
            "{name} erwartet JJJJ-MM-TTThh:mmZ in UTC, nicht „{text}“"
        ))
    })
}

/// Baut aus den Optionen zum Flugzeug und zum Flug die Commands des Kerns:
/// `aircraft.create`, `checklist.create`, `flight.aircraft`, `flight.wind`,
/// `flight.departure` und `flight.fuel`. Das Flugzeug kommt aus der
/// Flugzeugdatei oder aus `--tas` und den Angaben daneben; ohne beides gibt
/// es kein Flugzeug und kein Navlog.
fn planning(arguments: &Arguments, file: Option<&AircraftFile>) -> Result<Vec<Command>, Failure> {
    let usage = |text: String| Failure::Usage(text);
    if file.is_some() {
        for option in ["--tas", "--unit", "--burn", "--tank", "--reserve"] {
            if arguments.option(option).is_some() {
                return Err(usage(format!(
                    "{option} und --aircraft schließen sich aus: Das Flugzeug steht in der \
                     Flugzeugdatei"
                )));
            }
        }
    }
    let unit = match arguments.option("--unit") {
        None | Some("kt") => SpeedUnit::Knots,
        Some("kmh") => SpeedUnit::KilometersPerHour,
        Some(other) => {
            return Err(usage(format!(
                "--unit erwartet kt oder kmh, nicht „{other}“"
            )));
        }
    };
    let unusable = |err: &dyn std::fmt::Display| Failure::Usage(err.to_string());
    let tas = arguments.number("--tas", 20.0, 1000.0)?;
    if tas.is_none() && file.is_none() {
        for option in [
            "--unit",
            "--wind",
            "--burn",
            "--tank",
            "--reserve",
            "--fuel",
            "--departure",
            "--date",
        ] {
            if arguments.option(option).is_some() {
                return Err(usage(format!("{option} braucht --tas oder --aircraft")));
            }
        }
        return Ok(Vec::new());
    }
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
    let liters = |name: &str, max: f64| -> Result<Option<FuelVolume>, Failure> {
        arguments
            .number(name, 0.0, max)?
            .map(FuelVolume::from_liters)
            .transpose()
            .map_err(|err| unusable(&err))
    };
    let profile = match (file, tas) {
        (Some(file), _) => file.profile.clone(),
        (None, Some(tas)) => {
            let mut profile = AircraftProfile::named("Angaben der Befehlszeile");
            profile.speed_unit = unit;
            profile.cruise_speed = Some(unit.speed(tas).map_err(|err| unusable(&err))?);
            profile.fuel_flow = arguments
                .number("--burn", 0.1, 2000.0)?
                .map(FuelFlow::from_liters_per_hour)
                .transpose()
                .map_err(|err| unusable(&err))?;
            profile.usable_fuel = liters("--tank", ofd_flight::MAX_USABLE_FUEL_L)?;
            profile.reserve = match arguments.number("--reserve", 0.0, 600.0)? {
                Some(minutes) => Duration::from_secs_f64(minutes * 60.0),
                None => DEFAULT_RESERVE,
            };
            // Was der Kern an einem Profil ablehnt, ist ein falscher Aufruf.
            profile.checked().map_err(|err| unusable(&err))?
        }
        (None, None) => return Ok(Vec::new()),
    };
    let departure = arguments.option("--departure").map(departure).transpose()?;
    let clock = match arguments.option("--date") {
        Some(text) => noon(text)?,
        None => now()?,
    };
    let mut commands = vec![Command::CreateAircraft { profile, clock }];
    for checklist in file.map_or(&[][..], |file| file.checklists.as_slice()) {
        commands.push(Command::CreateChecklist {
            aircraft: CLI_AIRCRAFT,
            checklist: checklist.clone(),
            clock,
        });
    }
    commands.push(Command::SetFlightAircraft {
        aircraft: Some(CLI_AIRCRAFT),
        clock,
    });
    if wind.is_some() {
        commands.push(Command::SetWind { wind, clock });
    }
    if let Some(fuel) = liters("--fuel", ofd_flight::MAX_USABLE_FUEL_L)? {
        commands.push(Command::SetFuelOnBoard {
            fuel: Some(fuel),
            clock,
        });
    }
    if departure.is_some() {
        commands.push(Command::SetDeparture {
            time: departure,
            clock,
        });
    }
    Ok(commands)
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
    notams: Option<PathBuf>,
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
        if let Some(notams) = &self.notams {
            core.open_notams(notams)
                .map_err(|err| Failure::Failed(format!("{}: {err}", notams.display())))?;
        }
        Ok(core)
    }
}

/// Liest die Optionen eines Befehls, der kein Datenpaket braucht.
fn parse_without_packages(args: &[String], known: &[&str]) -> Result<Arguments, Failure> {
    let mut arguments = Arguments {
        positional: Vec::new(),
        options: Vec::new(),
    };
    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            option if known.contains(&option) => {
                let text = iter
                    .next()
                    .cloned()
                    .ok_or_else(|| Failure::Usage(format!("Wert für {option} fehlt")))?;
                arguments.options.push((option.to_owned(), text));
            }
            option if option.starts_with("--") => {
                return Err(Failure::Usage(format!("unbekannte Option {option}")));
            }
            _ => arguments.positional.push(arg.clone()),
        }
    }
    Ok(arguments)
}

/// Liest die gemeinsamen Optionen und die in `known` genannten Optionen des
/// Befehls.
fn parse(args: &[String], known: &[&str]) -> Result<(Packages, Arguments), Failure> {
    let mut data = None;
    let mut terrain = None;
    let mut notams = None;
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
            "--notams" => notams = Some(PathBuf::from(value("--notams")?)),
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
            notams,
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
        Some(Outcome::Route(status)) => match &status.plan {
            Some(plan) => print!("{}", render::route_plan(plan)),
            None => return Err(Failure::Failed("die Route hat keine Legs".to_owned())),
        },
        Some(Outcome::FlightPlan(view)) => {
            let data = core.data().cloned();
            print!("{}", render::flight_plan(&view, data.as_ref()));
        }
        Some(Outcome::Briefing(briefing)) => {
            let data = core.data().cloned();
            print!(
                "{}",
                render::briefing(&briefing, core.route(), data.as_ref())
            );
        }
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
            | Outcome::RouteHit(_)
            | Outcome::Acknowledged(_)
            | Outcome::Profile(_)
            | Outcome::Phase(_)
            | Outcome::Hangar(_)
            | Outcome::Flights(_)
            | Outcome::Focus(_)
            | Outcome::WeatherPlan(_)
            | Outcome::WeatherLoaded(_)
            | Outcome::Weather(_)
            | Outcome::Airfield(_)
            | Outcome::Traffic(_)
            | Outcome::Loading(_)
            | Outcome::Checklists(_)
            | Outcome::NotamsLoaded(_)
            | Outcome::NotamFeedPlan(_)
            | Outcome::NotamFeedProgress(_)
            | Outcome::UpdatePlan(_)
            | Outcome::FlightNotams(_)
            | Outcome::Notams(_)
            | Outcome::WindsPlan(_)
            | Outcome::WindsLoaded(_)
            | Outcome::Logbook(_)
            | Outcome::Export(_)
            | Outcome::PlanPage(_)
            | Outcome::DebriefPage(_)
            | Outcome::FlightPlanTarget(_),
        )
        | None => {
            return Err(Failure::Failed(
                "dieser Befehl hat im CLI keine Ausgabe".to_owned(),
            ));
        }
    }
    Ok(())
}

/// `wx`: liest Wettermeldungen aus Dateien durch die Commands des Kerns und
/// gibt aus, was er daraus liest (CLI-008).
fn wx(args: &[String]) -> Result<(), Failure> {
    let (packages, arguments) = parse(args, &["--metar", "--taf", "--at"])?;
    let clock = match arguments.option("--at") {
        Some(text) => {
            let time = utc_time("--at", text)?;
            Clock::from_seconds(0.0, ofd_core::time::unix_seconds(time))
                .map_err(|err| Failure::Usage(err.to_string()))?
        }
        None => now()?,
    };
    let files: Vec<(WeatherKind, &str)> = [
        (WeatherKind::Metar, arguments.option("--metar")),
        (WeatherKind::Taf, arguments.option("--taf")),
    ]
    .into_iter()
    .filter_map(|(kind, file)| Some((kind, file?)))
    .collect();
    if files.is_empty() {
        return Err(Failure::Usage(
            "wx braucht --metar oder --taf mit einer Datei".to_owned(),
        ));
    }
    let mut airports = Vec::new();
    for code in &arguments.positional {
        match WaypointRef::parse(code) {
            Ok(reference @ WaypointRef::Airport(_)) => airports.push(reference),
            _ => {
                return Err(Failure::Usage(format!(
                    "„{code}“ ist keine ICAO-Ortskennung"
                )));
            }
        }
    }
    if airports.is_empty() && arguments.option("--metar").is_none() {
        return Err(Failure::Usage(
            "ohne Kennung listet wx die METAR und braucht dafür --metar".to_owned(),
        ));
    }

    let mut core = packages.open()?;
    let failed = |err: ofd_core::CoreError| Failure::Failed(err.to_string());
    let mut loads = Vec::new();
    for (kind, file) in files {
        let body = std::fs::read_to_string(file)
            .map_err(|err| Failure::Failed(format!("{file}: {err}")))?;
        match core
            .execute(Command::IngestWeather { kind, body, clock })
            .map_err(|err| Failure::Failed(format!("{file}: {err}")))?
        {
            Outcome::WeatherLoaded(load) => loads.push(load),
            other => return Err(Failure::Failed(format!("unerwartetes Ergebnis: {other:?}"))),
        }
    }
    print!("{}", render::weather_header(clock.utc, &loads));
    if airports.is_empty() {
        print!("{}", render::weather_list(&core.weather_reports(clock)));
    }
    for airport in airports {
        match core
            .execute(Command::DescribeWeather { airport, clock })
            .map_err(failed)?
        {
            Outcome::Weather(weather) => print!("{}", render::airport_weather(&weather)),
            other => return Err(Failure::Failed(format!("unerwartetes Ergebnis: {other:?}"))),
        }
    }
    print!("{}", render::weather_footer(&core.weather_status(clock)));
    match core.data() {
        Some(data) => print!("{}", render::data(data)),
        None => return Err(Failure::Failed("keine Navigationsdaten geladen".to_owned())),
    }
    Ok(())
}

/// `notam`: die NOTAMs zu einem Flug oder Flugplatz aus einem NOTAM-Paket,
/// über die Commands des Kerns (CLI-010).
fn notam(args: &[String]) -> Result<(), Failure> {
    let (packages, arguments) = parse(args, &BRIEF_OPTIONS)?;
    if packages.notams.is_none() {
        return Err(Failure::Usage(
            "notam braucht --notams mit einem NOTAM-Paket".to_owned(),
        ));
    }
    let clock = at_or_now(&arguments)?;
    let failed = |err: ofd_core::CoreError| Failure::Failed(err.to_string());
    // Mit einer einzelnen Kennung: die NOTAMs dieses Flugplatzes.
    if let [only] = arguments.positional.as_slice() {
        let Ok(WaypointRef::Airport(icao)) = WaypointRef::parse(only) else {
            return Err(Failure::Usage(format!(
                "„{only}“ ist keine ICAO-Ortskennung; für einen Flug braucht notam mindestens \
                 zwei Wegpunkte"
            )));
        };
        let mut core = packages.open()?;
        let command = Command::DescribeAirportNotams {
            icao: icao.clone(),
            clock,
        };
        match core.execute(command).map_err(failed)? {
            Outcome::Notams(notams) => {
                print!(
                    "{}",
                    render::airport_notams(&icao, &notams, &core.notam_status(clock))
                );
            }
            other => return Err(Failure::Failed(format!("unerwartetes Ergebnis: {other:?}"))),
        }
        return data_footer(&core);
    }
    let commands = flight(&arguments, "notam")?;
    let mut core = packages.open()?;
    for command in commands {
        core.execute(command).map_err(failed)?;
    }
    match core
        .execute(Command::DescribeFlightNotams { clock })
        .map_err(failed)?
    {
        Outcome::FlightNotams(notams) => {
            print!("{}", render::flight_notams(&notams, core.route()));
        }
        other => return Err(Failure::Failed(format!("unerwartetes Ergebnis: {other:?}"))),
    }
    data_footer(&core)
}

/// Die Fußzeile mit Herkunft und Stand der Navigationsdaten.
fn data_footer(core: &Core) -> Result<(), Failure> {
    match core.data() {
        Some(data) => {
            print!("{}", render::data(data));
            Ok(())
        }
        None => Err(Failure::Failed("keine Navigationsdaten geladen".to_owned())),
    }
}

/// `traffic`: spielt den Mitschnitt eines Verkehrsempfängers durch die
/// Commands des Kerns und nennt den Empfänger und die Ziele (CLI-008).
fn traffic(args: &[String]) -> Result<(), Failure> {
    let arguments = parse_without_packages(args, &["--until"])?;
    let [file] = arguments.positional.as_slice() else {
        return Err(Failure::Usage(
            "traffic braucht genau einen Mitschnitt".to_owned(),
        ));
    };
    let until = arguments
        .number("--until", 0.0, 86_400.0)?
        .map(Duration::from_secs_f64);
    let text =
        std::fs::read_to_string(file).map_err(|err| Failure::Failed(format!("{file}: {err}")))?;
    let records = parse_capture(&text).map_err(|err| Failure::Failed(format!("{file}: {err}")))?;
    let Some(last) = records.iter().map(|record| record.time).max() else {
        return Err(Failure::Failed(format!("{file}: der Mitschnitt ist leer")));
    };
    let end = until.unwrap_or(last);

    // Verkehr braucht keine Navigationsdaten.
    let failed = |err: ofd_core::CoreError| Failure::Failed(err.to_string());
    let mut core = core_without_data()?;
    let mut played = 0_usize;
    for record in records.iter().filter(|record| record.time <= end) {
        let command = match &record.payload {
            Payload::Gdl90(datagram) => Command::IngestGdl90 {
                datagram: datagram.clone(),
                time: record.time,
            },
            Payload::Nmea(sentence) => Command::IngestNmea {
                bytes: format!("{sentence}\r\n").into_bytes(),
                time: record.time,
            },
        };
        core.execute(command).map_err(failed)?;
        played += 1;
    }
    let clock = clock_at(end)?;
    let picture = match core
        .execute(Command::DescribeTraffic { clock })
        .map_err(failed)?
    {
        Outcome::Traffic(picture) => picture,
        other => return Err(Failure::Failed(format!("unerwartetes Ergebnis: {other:?}"))),
    };
    print!(
        "{}",
        render::traffic(file, played, records.len(), end, picture.as_deref())
    );
    Ok(())
}

/// Ein Kern ohne Paketablage, für Befehle, die keine Navigationsdaten
/// brauchen.
fn core_without_data() -> Result<Core, Failure> {
    Core::start(&std::env::temp_dir().join("ofd-ohne-paketablage"))
        .map_err(|err| Failure::Failed(err.to_string()))
}

/// `wb`: rechnet Masse und Schwerpunkt aus dem Beladeblatt einer
/// Flugzeugdatei durch die Commands des Kerns (CLI-009). Mit Datenpaket und
/// Wegpunkten kommt die Landung dazu.
fn wb(args: &[String]) -> Result<(), Failure> {
    let (packages, arguments) = if args.iter().any(|arg| arg == "--data") {
        let (packages, arguments) = parse(args, &LOAD_OPTIONS)?;
        (Some(packages), arguments)
    } else {
        (None, parse_without_packages(args, &LOAD_OPTIONS)?)
    };
    let Some(file) = aircraft_file(&arguments)? else {
        return Err(Failure::Usage(
            "wb braucht --aircraft mit einer Flugzeugdatei".to_owned(),
        ));
    };
    let mut commands = planning(&arguments, Some(&file))?;
    commands.extend(altitude(&arguments)?);
    match (&packages, arguments.positional.len()) {
        (None, 0) => {}
        (None, _) => {
            return Err(Failure::Usage(
                "Wegpunkte brauchen --data: Ohne Datenpaket gibt es keine Route".to_owned(),
            ));
        }
        (Some(_), 0) => {
            return Err(Failure::Usage("mit --data braucht wb Wegpunkte".to_owned()));
        }
        (Some(_), _) => commands.push(route(&arguments)?),
    }
    commands.extend(loads(&arguments, Some(&file))?);
    let mut core = match &packages {
        Some(packages) => packages.open()?,
        None => core_without_data()?,
    };
    for command in commands {
        core.execute(command)
            .map_err(|err| Failure::Failed(err.to_string()))?;
    }
    print!(
        "{}",
        render::loading(&core.flight_status(), core.route(), core.data())
    );
    Ok(())
}

/// `checklist`: zeigt die Checklisten einer Flugzeugdatei, wie der Kern sie
/// liest (CLI-009).
fn checklist(args: &[String]) -> Result<(), Failure> {
    let arguments = parse_without_packages(args, &["--aircraft"])?;
    let Some(file) = aircraft_file(&arguments)? else {
        return Err(Failure::Usage(
            "checklist braucht --aircraft mit einer Flugzeugdatei".to_owned(),
        ));
    };
    let mut commands = planning(&arguments, Some(&file))?;
    commands.push(Command::DescribeChecklists);
    let mut core = core_without_data()?;
    let mut outcome = Outcome::Done;
    for command in commands {
        outcome = core
            .execute(command)
            .map_err(|err| Failure::Failed(err.to_string()))?;
    }
    let Outcome::Checklists(board) = outcome else {
        return Err(Failure::Failed(format!(
            "unerwartetes Ergebnis: {outcome:?}"
        )));
    };
    let name = arguments.positional.join(" ");
    let text = render::checklists(&board, Some(name.as_str()).filter(|name| !name.is_empty()))
        .map_err(Failure::Failed)?;
    print!("{text}");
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
        // Die Reisegeschwindigkeit kommt seit M7c aus einem Flugzeug.
        let mut profile = AircraftProfile::named("Angaben der Befehlszeile");
        profile.cruise_speed =
            Some(Speed::from_kt(tas).map_err(|err| Failure::Usage(err.to_string()))?);
        let clock = now()?;
        commands.push(Command::CreateAircraft { profile, clock });
        commands.push(Command::SetFlightAircraft {
            aircraft: Some(CLI_AIRCRAFT),
            clock,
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
    // Der beendete Flug steht im Logbuch (LOG-001).
    match core
        .execute(Command::ListLogbook)
        .map_err(|err| failed(&err))?
    {
        Outcome::Logbook(logbook) => print!("{}", render::logbook(&logbook)),
        other => return Err(Failure::Failed(format!("unerwartetes Ergebnis: {other:?}"))),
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
