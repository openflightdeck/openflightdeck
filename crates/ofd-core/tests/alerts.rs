//! Nachweise für M7 im Kern mit den echten Lufträumen für DE: ALR-001 und
//! ALR-004 (simulierte Flüge ohne falsche Warnung), ALR-008 und ALR-009
//! (Überwachung, auch ohne Anzeige), ALR-010 (wen rufen), PLN-005 (Flughöhe
//! im Planer), PRF-001 bis PRF-003 (Vertikalprofil) und SIM-001.
//!
//! Lufträume und Flugplätze sind der Export von openAIP für DE vom
//! 28.11.2026 aus `fixtures/openaip/` (CC BY-NC 4.0). Die Flüge und ihre
//! erwarteten Warnungen stehen in `fixtures/alerts/flights-de.json` und
//! stammen aus `tools/alert-fixtures/flights_reference.py`, das unabhängig
//! vom Kern rechnet. Das Gelände der Testpakete ist erfunden. Gegen die
//! ICAO-Karte hat die Lufträume noch niemand gehalten.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use flate2::read::GzDecoder;
use ofd_alerts::{AlertLevel, AlertSettings, HOLD, PlannedFit};
use ofd_core::sim::{PathPoint, SimulatedFlight};
use ofd_core::{
    AlertMonitoring, Clock, Command, Core, CoreError, DataStatus, DisplayState, Outcome,
    PackageKind, PlanRoute, Profile, ProfileKind, ProfileRequest, RouteEdit, RoutePlan,
    WaypointRef,
};
use ofd_flight::PositionFix;
use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, FrequencyKind, Manifest, NavData, NavStore, PackageSource, Source,
    TerrainBuilder, TerrainTile, openaip, public_key, sign_package,
};
use ofd_units::{AltitudeAmsl, Distance, Qnh, Speed, TrueCourse};
use serde_json::Value;

/// Geheimer Testschlüssel; schützt nichts.
const TEST_KEY: [u8; 32] = [5; 32];
/// Sekunden seit 1970 am 29.11.2026 um 10:33:52 UTC.
const UNIX_2026_11_29: f64 = 1_795_948_432.0;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn date(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

fn ll(lat: f64, lon: f64) -> LatLon {
    LatLon::new(lat, lon).unwrap()
}

fn amsl(feet: f64) -> AltitudeAmsl {
    AltitudeAmsl::from_ft(feet).unwrap()
}

fn export(kind: &str) -> String {
    let path = fixtures().join(format!("openaip/de-2026-11-28/de_{kind}.json.gz"));
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

fn germany() -> &'static NavData {
    static DATA: OnceLock<NavData> = OnceLock::new();
    DATA.get_or_init(|| {
        let as_of = date("2026-11-28");
        NavData {
            airspaces: openaip::airspaces(&export("asp"), as_of).unwrap().records,
            airports: openaip::airports(&export("apt"), as_of).unwrap().records,
            ..NavData::default()
        }
    })
}

fn openaip_source() -> PackageSource {
    PackageSource {
        name: "openAIP".to_owned(),
        as_of: date("2026-11-28"),
        license: "CC BY-NC 4.0".to_owned(),
        attribution: "Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0".to_owned(),
    }
}

fn status() -> DataStatus {
    DataStatus {
        region: "DE".to_owned(),
        version: "2026-11-28.1".to_owned(),
        created: date("2026-11-29"),
        sources: vec![openaip_source()],
    }
}

/// Kern über den echten Daten, ohne Gelände.
fn core() -> Core {
    Core::with_store(NavStore::in_memory(germany()).unwrap(), status())
}

fn clock(seconds: f64) -> Clock {
    Clock::from_seconds(seconds, UNIX_2026_11_29 + seconds).unwrap()
}

fn at(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

fn done(core: &mut Core, command: Command) {
    assert_eq!(core.execute(command), Ok(Outcome::Done));
}

fn level(text: &str) -> AlertLevel {
    match text {
        "notice" => AlertLevel::Notice,
        "caution" => AlertLevel::Caution,
        "warning" => AlertLevel::Warning,
        other => panic!("unbekannte Stufe {other}"),
    }
}

/// Die gezeigten Stufen eines Stands nach der Kennung des Luftraums.
fn shown(state: &DisplayState) -> BTreeMap<String, AlertLevel> {
    state
        .alerts
        .iter()
        .map(|display| {
            (
                display.alert.airspace.origin.record_id.clone(),
                display.alert.level,
            )
        })
        .collect()
}

/// Ein Flug aus `fixtures/alerts/flights-de.json`.
fn simulated(flight: &Value) -> SimulatedFlight {
    let points = flight["points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|point| PathPoint {
            position: ll(
                point["lat"].as_f64().unwrap(),
                point["lon"].as_f64().unwrap(),
            ),
            altitude: amsl(point["altitude_ft"].as_f64().unwrap()),
        })
        .collect();
    let speed = Speed::from_kt(flight["ground_speed_kt"].as_f64().unwrap()).unwrap();
    SimulatedFlight::along(points, speed, Duration::ZERO).unwrap()
}

/// ALR-004 und ALR-001: Zwölf simulierte Flüge durch echte Lufträume. In
/// jeder Sekunde zeigt der Kern nur Warnungen, die die unabhängige Rechnung
/// in dieser Stufe kennt, und keine, die sie kennt, fehlt. Die Zeit bis zum
/// Eintritt stimmt auf 5 s.
#[test]
fn alr_004_simulated_flights_raise_no_false_warning() {
    let text = std::fs::read_to_string(fixtures().join("alerts/flights-de.json")).unwrap();
    let file: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(file["id"], "ALR-004");
    let flights = file["flights"].as_array().unwrap();
    assert_eq!(flights.len(), 12);

    // Die Rechnungen dürfen um diese Zeit gegeneinander versetzt sein.
    let slack: i64 = 3;
    let hold = HOLD.as_secs() as i64;
    let mut worst_time: f64 = 0.0;
    let mut warned = 0;
    let mut silent = 0;
    for flight in flights {
        let name = flight["name"].as_str().unwrap();
        let seconds = flight["seconds"].as_u64().unwrap() as usize;
        let path = simulated(flight);
        let mut core = core();
        let qnh = flight["qnh_hpa"]
            .as_f64()
            .map(|hpa| Qnh::from_hpa(hpa).unwrap());
        core.execute(Command::SetQnh(qnh)).unwrap();

        // Je Luftraum die erwartete Stufe in jeder Sekunde.
        let mut expected: BTreeMap<String, Vec<Option<AlertLevel>>> = BTreeMap::new();
        let mut expected_time: BTreeMap<(String, usize), f64> = BTreeMap::new();
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        for airspace in flight["airspaces"].as_array().unwrap() {
            let id = airspace["openaip_id"].as_str().unwrap().to_owned();
            names.insert(id.clone(), airspace["name"].as_str().unwrap().to_owned());
            let mut levels = vec![None; seconds];
            for run in airspace["levels"].as_array().unwrap() {
                let (from, to) = (run[0].as_u64().unwrap(), run[1].as_u64().unwrap());
                for second in from..=to {
                    levels[second as usize] = Some(level(run[2].as_str().unwrap()));
                }
            }
            expected.insert(id.clone(), levels);
            for sample in airspace["time_to_entry"].as_array().unwrap() {
                expected_time.insert(
                    (id.clone(), sample[0].as_u64().unwrap() as usize),
                    sample[1].as_f64().unwrap(),
                );
            }
        }

        // Der Flug durch die Commands des Kerns.
        let mut actual: Vec<BTreeMap<String, AlertLevel>> = Vec::with_capacity(seconds);
        for second in 0..seconds {
            let time = second as f64;
            let fix = path.fix_at(at(time)).unwrap();
            done(&mut core, Command::ReportPosition(fix));
            let state = core.display(clock(time));
            assert_eq!(
                state.alert_monitoring,
                AlertMonitoring::Active,
                "{name} bei {second} s"
            );
            for display in &state.alerts {
                let id = display.alert.airspace.origin.record_id.clone();
                if let (Some(wanted), Some(found)) = (
                    expected_time.get(&(id, second)),
                    display.alert.time_to_entry,
                ) {
                    let error = (found.as_secs_f64() - wanted).abs();
                    assert!(
                        error < 5.0,
                        "{name}, {} bei {second} s: {} s statt {wanted} s",
                        display.title,
                        found.as_secs_f64()
                    );
                    worst_time = worst_time.max(error);
                }
            }
            actual.push(shown(&state));
        }

        let window = |second: usize, before: i64, after: i64| {
            let from = (second as i64 - before).max(0) as usize;
            let to = ((second as i64 + after).max(0) as usize).min(seconds - 1);
            from..=to
        };
        // Keine falsche Warnung: Was der Kern zeigt, kennt die Rechnung in
        // mindestens dieser Stufe, höchstens eine Haltezeit früher.
        for (second, alerts) in actual.iter().enumerate() {
            for (id, shown_level) in alerts {
                let justified = expected.get(id).is_some_and(|levels| {
                    window(second, hold + slack, slack)
                        .any(|other| levels[other].is_some_and(|wanted| wanted >= *shown_level))
                });
                assert!(
                    justified,
                    "{name} bei {second} s: {shown_level:?} vor {id} ohne Anlass"
                );
            }
        }
        // Keine fehlende Warnung: Was die Rechnung verlangt, zeigt der Kern
        // in mindestens dieser Stufe.
        for (id, levels) in &expected {
            for (second, wanted) in levels.iter().enumerate() {
                let Some(wanted) = wanted else { continue };
                let present = window(second, slack, slack).any(|other| {
                    actual[other]
                        .get(id)
                        .is_some_and(|shown_level| shown_level >= wanted)
                });
                assert!(
                    present,
                    "{name} bei {second} s: {wanted:?} vor {} fehlt",
                    names[id]
                );
            }
        }
        // Ein Ton je Luftraum, vor dem gewarnt wird, und sonst keiner.
        let warnings = flight["airspaces"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|airspace| airspace["highest"] == "warning")
            .count();
        let state = core.display(clock(seconds as f64 - 1.0));
        assert_eq!(state.alert_sounds, warnings as u64, "{name}");
        warned += warnings;
        if expected.is_empty() {
            silent += 1;
        }
    }
    // Sechs Lufträume lösen eine Warnung aus; zwei Flüge dicht an der
    // Kontrollzone Leipzig vorbei bleiben ganz still.
    assert_eq!(warned, 6);
    assert_eq!(silent, 2);
    assert!(worst_time < 1.5, "größte Abweichung {worst_time} s");
}

fn plan(core: &mut Core, waypoints: &[&str]) -> RoutePlan {
    let command = Command::PlanRoute(PlanRoute {
        waypoints: waypoints
            .iter()
            .map(|text| WaypointRef::parse(text).unwrap())
            .collect(),
    });
    match core.execute(command).unwrap() {
        Outcome::RoutePlanned(plan) => *plan,
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

/// Signiert die Dateien `files` in `directory` als Paket.
fn seal(directory: &Path, version: &str, sources: Vec<PackageSource>, files: &[&str]) {
    let manifest =
        Manifest::describe(directory, "DE", version, date("2026-11-29"), sources, files).unwrap();
    sign_package(directory, &manifest, &TEST_KEY).unwrap();
}

/// Ablage mit den echten Navigationsdaten und einem erfundenen Gelände: ein
/// Gradfeld um Berlin, 4 mal 4 Zellen; Zeile r von Süd und Spalte c von West
/// haben die Höhe 30 + 10·r + c Meter.
fn library(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    let navdata = root.join(format!("{}-de-2026-11-28.1", PackageKind::Navdata.tag()));
    std::fs::create_dir_all(&navdata).unwrap();
    NavStore::create(&navdata.join("navdata.sqlite"), germany()).unwrap();
    seal(
        &navdata,
        "2026-11-28.1",
        vec![openaip_source()],
        &["navdata.sqlite"],
    );

    let terrain = root.join(format!("{}-de-2026-11-29.1", PackageKind::Terrain.tag()));
    std::fs::create_dir_all(&terrain).unwrap();
    let mut builder = TerrainBuilder::new(
        900,
        2,
        52,
        13,
        1,
        1,
        "Erfundenes Höhenmodell",
        date("2026-11-29"),
    )
    .unwrap();
    let heights = (0..4)
        .flat_map(|row| (0..4).map(move |col| 30 + 10 * row + col))
        .collect();
    builder
        .set_tile(52, 13, TerrainTile::Heights(heights))
        .unwrap();
    builder.write(&terrain.join("gelaende.ofdterr")).unwrap();
    let source = PackageSource {
        name: "Erfundenes Höhenmodell".to_owned(),
        as_of: date("2026-11-29"),
        license: "Testlizenz".to_owned(),
        attribution: "erfunden".to_owned(),
    };
    seal(
        &terrain,
        "2026-11-29.1",
        vec![source],
        &["gelaende.ofdterr"],
    );
    root
}

fn start(root: &Path) -> Core {
    Core::start_trusting(root, &[public_key(&TEST_KEY)]).unwrap()
}

fn profile(core: &mut Core, time: f64, whole_route: bool) -> Result<Profile, CoreError> {
    let request = ProfileRequest {
        clock: clock(time),
        columns: 100,
        reach: Distance::from_nm(30.0).unwrap(),
        whole_route,
    };
    match core.execute(Command::DescribeProfile(request))? {
        Outcome::Profile(profile) => Ok(*profile),
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

/// Ein Fix auf dem Weg von Westen in die Kontrollzone Leipzig: auf 51,42°
/// Nord mit Kurs Ost und 100 kt in 2000 ft, `before_m` Meter vor der
/// Westgrenze der Zone.
fn towards_leipzig(before_m: f64, time: f64) -> PositionFix {
    // Die Westgrenze liegt auf dieser Breite bei 11,9845° Ost; ein Grad
    // Länge sind dort 69 540 m.
    let lon = 11.9845 - before_m / 69_540.0;
    PositionFix {
        position: ll(51.42, lon),
        gnss_altitude: Some(amsl(2000.0)),
        track: Some(TrueCourse::from_degrees(90.0).unwrap()),
        ground_speed: Some(Speed::from_kt(100.0).unwrap()),
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: at(time),
    }
}

fn overlay(state: &DisplayState) -> Vec<Value> {
    let json: Value = serde_json::from_str(&state.overlay_geojson).unwrap();
    json["features"].as_array().unwrap().clone()
}

/// ALR-002, ALR-005 und ALR-008: Die Warnung in der Anzeige, in Worten, mit
/// Grenze auf der Karte; Quittieren und Schwellen als Commands; ohne
/// Position gibt es keine Warnung, und die Anzeige sagt das.
#[test]
fn alr_002_warning_in_the_display() {
    let mut core = core();
    // Vor dem ersten Fix wird nicht überwacht.
    let state = core.display(clock(0.5));
    assert_eq!(state.alert_monitoring, AlertMonitoring::NoPosition);
    assert!(state.alert_monitoring.needs_notice());
    assert_eq!(
        state.alert_monitoring.to_string(),
        "Keine Luftraumwarnung: keine Position"
    );
    assert!(state.alerts.is_empty());

    // 2572 m vor der Grenze sind bei 100 kt 50 s: Warnung.
    done(
        &mut core,
        Command::ReportPosition(towards_leipzig(2572.0, 1.0)),
    );
    let state = core.display(clock(1.0));
    assert_eq!(state.alert_monitoring, AlertMonitoring::Active);
    assert_eq!(state.alerts.len(), 1, "{:#?}", state.alerts);
    let display = &state.alerts[0];
    assert_eq!(display.title, "CTR LEIPZIG");
    assert_eq!(display.alert.level, AlertLevel::Warning);
    assert!(!display.alert.acknowledged);
    assert_eq!(display.headline, "Einflug in 0:50 · 1,4 NM");
    assert_eq!(display.detail, "Klasse D · GND bis 2500 ft AMSL");
    assert!(display.notes.is_empty(), "{:?}", display.notes);
    assert_eq!(display.alert.airspace.origin.source, Source::OpenAip);
    assert_eq!(state.alert_sounds, 1);
    // Zwischen zwei Fixen zählt die Zeit herunter.
    let later = core.display(clock(1.6));
    assert_eq!(later.alerts[0].headline, "Einflug in 0:49 · 1,4 NM");

    // Die Karte hebt die Grenze der Zone hervor.
    let marked: Vec<Value> = overlay(&state)
        .into_iter()
        .filter(|feature| feature["properties"]["kind"] == "alert-airspace")
        .collect();
    assert_eq!(marked.len(), 1);
    assert_eq!(marked[0]["properties"]["level"], "warning");
    assert_eq!(marked[0]["properties"]["acknowledged"], false);
    let ring = marked[0]["geometry"]["coordinates"].as_array().unwrap();
    // Vier Ecken, und die erste noch einmal am Ende.
    assert_eq!(ring.len(), 5);
    assert_eq!(ring[0], ring[4]);

    // Ein Tipp quittiert; die Warnung bleibt sichtbar, tritt aber zurück.
    let record = display.alert.airspace.origin.record_id.clone();
    let acknowledge = Command::AcknowledgeAlerts {
        airspace: Some((Source::OpenAip, record)),
    };
    assert_eq!(
        core.execute(acknowledge.clone()),
        Ok(Outcome::Acknowledged(1))
    );
    assert_eq!(core.execute(acknowledge), Ok(Outcome::Acknowledged(0)));
    let state = core.display(clock(1.7));
    assert!(state.alerts[0].alert.acknowledged);
    assert_eq!(state.alerts[0].alert.level, AlertLevel::Warning);
    let marked = overlay(&state)
        .into_iter()
        .find(|feature| feature["properties"]["kind"] == "alert-airspace")
        .unwrap();
    assert_eq!(marked["properties"]["acknowledged"], true);

    // Kommt kein Fix mehr, gibt es keine Position und keine Warnung.
    let state = core.display(clock(4.0));
    assert!(state.ownship.is_none());
    assert_eq!(state.alert_monitoring, AlertMonitoring::NoPosition);
    assert!(state.alerts.is_empty());
    assert!(
        overlay(&state)
            .iter()
            .all(|feature| feature["properties"]["kind"] != "alert-airspace")
    );

    // Im Stand wartet die Überwachung; das ist keine Meldung wert.
    let mut parked = towards_leipzig(2572.0, 10.0);
    parked.ground_speed = Some(Speed::from_kt(0.0).unwrap());
    done(&mut core, Command::ReportPosition(parked));
    let state = core.display(clock(10.0));
    assert_eq!(state.alert_monitoring, AlertMonitoring::Stationary);
    assert!(!state.alert_monitoring.needs_notice());
    assert!(state.alerts.is_empty());

    // Mit einer früheren Schwelle erscheint der Hinweis schon fünf Minuten
    // vor der Grenze (15 433 m bei 100 kt), mit der Vorgabe erst drei.
    let far = |core: &mut Core, time: f64| {
        done(
            core,
            Command::ReportPosition(towards_leipzig(14_000.0, time)),
        );
        shown(&core.display(clock(time)))
    };
    assert!(far(&mut core, 20.0).is_empty());
    let settings = AlertSettings::new(
        Duration::from_secs(300),
        Duration::from_secs(120),
        Duration::from_secs(60),
        Distance::from_ft(200.0).unwrap(),
    )
    .unwrap();
    done(&mut core, Command::SetAlertSettings(settings));
    assert_eq!(core.alert_settings().notice(), Duration::from_secs(300));
    let alerts = far(&mut core, 21.0);
    assert_eq!(
        alerts.values().copied().collect::<Vec<_>>(),
        [AlertLevel::Notice]
    );
}

/// ALR-008: Ohne Navigationsdaten gibt es keine Warnungen, und die Anzeige
/// sagt das.
#[test]
fn alr_008_no_warnings_without_navdata() {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("m7-leere-ablage");
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let mut core = start(&root);
    done(
        &mut core,
        Command::ReportPosition(towards_leipzig(2572.0, 1.0)),
    );
    let state = core.display(clock(1.0));
    assert!(state.ownship.is_some());
    assert_eq!(state.alert_monitoring, AlertMonitoring::NoData);
    assert!(state.alert_monitoring.needs_notice());
    assert_eq!(
        state.alert_monitoring.to_string(),
        "Keine Luftraumwarnung: keine Navigationsdaten"
    );
    assert!(state.alerts.is_empty());
}

/// ALR-009: Die Warnungen laufen mit den Fixen, nicht mit der Anzeige. Auch
/// wenn minutenlang niemand den Stand abfragt (gesperrter Bildschirm), ist
/// die Warnung da und der Ton gezählt, sobald wieder jemand fragt.
#[test]
fn alr_009_warnings_run_without_the_display() {
    let mut core = core();
    // Von 20 km vor der Grenze an, ein Fix je Sekunde, ohne Anzeige.
    let speed = 100.0 * 1852.0 / 3600.0;
    for second in 0..360 {
        let time = f64::from(second);
        done(
            &mut core,
            Command::ReportPosition(towards_leipzig(20_000.0 - speed * time, time)),
        );
    }
    // Nach 360 s sind noch 1480 m übrig, also 29 s.
    let state = core.display(clock(359.0));
    assert_eq!(state.alerts.len(), 1);
    assert_eq!(state.alerts[0].alert.level, AlertLevel::Warning);
    assert_eq!(state.alert_sounds, 1);
    let left = state.alerts[0].alert.time_to_entry.unwrap().as_secs_f64();
    assert!((left - 29.8).abs() < 1.0, "{left}");
}

/// ALR-010 und PHASE-007: Die Warnung nennt, wen der Pilot rufen kann. Steht
/// die Frequenz in der Quelle am Luftraum, gilt sie; vor einer Kontrollzone
/// ohne eigene Angabe ist es der Turm des Flugplatzes darin. Wo sich der
/// Platz nicht eindeutig bestimmen lässt, steht nichts da.
#[test]
fn alr_010_whom_to_call() {
    let mut core = core();
    done(
        &mut core,
        Command::ReportPosition(towards_leipzig(2572.0, 1.0)),
    );
    let state = core.display(clock(1.0));
    let contact = state.alerts[0].contact.clone().unwrap();
    // Die Kontrollzone Leipzig trägt in der Quelle keine Frequenz. Der
    // Flughafen darin hat zwei Türme; die Quelle kennzeichnet den südlichen
    // als Hauptfrequenz.
    assert_eq!(contact.callsign, "LEIPZIG TOWER SOUTH");
    assert_eq!(contact.frequency.as_khz(), 121_105);
    assert_eq!(contact.kind, FrequencyKind::Tower);
    assert_eq!(contact.airport.as_deref(), Some("EDDP"));
    assert_eq!(contact.origin.source, Source::OpenAip);
    assert_eq!(contact.origin.as_of, date("2026-11-28"));

    let points = ofd_core::PointIndex::build(&NavStore::in_memory(germany()).unwrap()).unwrap();
    let airspace = |name: &str| {
        germany()
            .airspaces
            .iter()
            .find(|airspace| airspace.name == name)
            .unwrap_or_else(|| panic!("{name} fehlt"))
    };
    let named = |name: &str| ofd_core::alerting::contact_for(airspace(name), &points);

    // Am Luftraum selbst: die TMZ Dresden und die RMZ Schönhagen.
    let radar = named("TMZ-EDDC").unwrap();
    assert_eq!(radar.callsign, "MUENCHEN RADAR");
    assert_eq!(radar.frequency.as_khz(), 125_875);
    assert_eq!(radar.airport, None);
    assert_eq!(radar.origin, airspace("TMZ-EDDC").origin);
    let info = named("RMZ EDAZ").unwrap();
    assert_eq!(info.callsign, "SCHOENHAGEN INFORMATION");
    assert_eq!(info.frequency.as_khz(), 131_155);
    assert_eq!(info.airport, None);
    // Dieselbe Frequenz nennt die Quelle am Flugplatz Schönhagen.
    let field = germany()
        .airports
        .iter()
        .find(|airport| airport.icao.as_deref() == Some("EDAZ"))
        .unwrap();
    assert!(
        field
            .frequencies
            .iter()
            .any(|frequency| frequency.frequency == info.frequency)
    );

    // Ohne Angabe am Luftraum: In der Kontrollzone Hannover liegt auch
    // Wunstorf mit eigenem Turm; der Name der Zone entscheidet.
    let tower = named("CTR HANNOVER").unwrap();
    assert_eq!(tower.callsign, "HANNOVER TOWER");
    assert_eq!(tower.frequency.as_khz(), 120_180);
    assert_eq!(tower.airport.as_deref(), Some("EDDV"));
    // In der Kontrollzone Hamburg liegen zwei Flugplätze mit Turm, und der
    // Name passt auf beide: keine Angabe.
    assert_eq!(named("CTR HAMBURG"), None);
    // Der Flughafen Salzburg steht nicht im Bestand für DE.
    assert_eq!(named("CTR SALZBURG"), None);
    // Ein Beschränkungsgebiet ohne Frequenz in der Quelle.
    assert!(
        airspace("ED-R56 KUMMERSDORF MON-FRI")
            .frequencies
            .is_empty()
    );
    assert_eq!(named("ED-R56 KUMMERSDORF MON-FRI"), None);

    // Über alle Lufträume: Jede genannte Frequenz steht in der Quelle dort,
    // woher sie laut Angabe stammt.
    use ofd_navdata::AirspaceKind as Kind;
    let mut own = 0;
    let mut from_airport = 0;
    let mut zones = 0;
    let mut zones_with = 0;
    for airspace in &germany().airspaces {
        let zone = matches!(airspace.kind, Kind::Ctr | Kind::Rmz | Kind::Atz);
        zones += usize::from(zone);
        let Some(contact) = ofd_core::alerting::contact_for(airspace, &points) else {
            assert!(airspace.frequencies.is_empty(), "{}", airspace.name);
            continue;
        };
        zones_with += usize::from(zone);
        match &contact.airport {
            None => {
                own += 1;
                assert_eq!(contact.origin, airspace.origin);
                let listed = airspace
                    .frequencies
                    .iter()
                    .find(|frequency| frequency.frequency == contact.frequency)
                    .unwrap();
                assert_eq!(listed.name, contact.callsign);
                // Die Hauptfrequenz, wenn die Quelle eine kennzeichnet.
                assert!(listed.primary || airspace.frequencies.iter().all(|f| !f.primary));
            }
            Some(_) => {
                from_airport += 1;
                assert!(zone, "{}", airspace.name);
                assert!(airspace.frequencies.is_empty());
                let airport = germany()
                    .airports
                    .iter()
                    .find(|airport| airport.origin == contact.origin)
                    .unwrap();
                assert!(
                    airspace.shape.volume().contains_lateral(airport.position),
                    "{}",
                    airspace.name
                );
                assert!(airport.frequencies.iter().any(|frequency| {
                    frequency.frequency == contact.frequency
                        && frequency.name == contact.callsign
                        && frequency.kind == contact.kind
                }));
                let wanted = if airspace.kind == Kind::Ctr {
                    FrequencyKind::Tower
                } else {
                    FrequencyKind::Information
                };
                // In einer RMZ ohne Info-Frequenz zählt der Turm.
                assert!(contact.kind == wanted || contact.kind == FrequencyKind::Tower);
            }
        }
    }
    // 349 Lufträume tragen ihre Frequenz selbst; dazu kommen die
    // Kontrollzonen und Flugplatzverkehrszonen, deren Turm sich über den
    // Flugplatz bestimmen lässt.
    assert_eq!(own, 349);
    // Für 54 weitere kommt die Frequenz vom Flugplatz darin. Von den 97
    // Kontrollzonen, RMZ und ATZ haben damit 92 eine Angabe.
    assert_eq!((from_airport, zones_with, zones), (54, 92, 97));
}

/// Der Luftraum `name` mit der Untergrenze `lower` in einem Plan.
fn fit_of(plan: &RoutePlan, name: &str, lower: &str) -> PlannedFit {
    let index = plan
        .airspaces
        .iter()
        .position(|crossing| {
            crossing.airspace.name == name
                && crossing.airspace.shape.vertical().lower().to_string() == lower
        })
        .unwrap_or_else(|| panic!("{name} ab {lower} fehlt"));
    plan.altitudes.as_ref().unwrap()[index].fit
}

fn below(fit: PlannedFit) -> f64 {
    match fit {
        PlannedFit::Below { by } => by.as_ft(),
        other => panic!("erwartet darunter, ist {other:?}"),
    }
}

/// PLN-005: Mit geplanter Flughöhe trennt der Planer die Lufträume entlang
/// Schönhagen–Dresden: in Reiseflughöhe durchflogen, im Sinkflug möglich,
/// darunter geblieben. Flugflächen brauchen das QNH.
#[test]
fn pln_005_planner_filters_by_altitude() {
    let mut core = core();
    // Ohne geplante Flughöhe ist nichts nach Höhe beurteilt.
    let unfiltered = plan(&mut core, &["EDAZ", "EDDC"]);
    assert_eq!(unfiltered.altitudes, None);
    assert_eq!(unfiltered.cruise, None);
    assert_eq!(unfiltered.airspaces.len(), 17);

    let set = |core: &mut Core, feet: Option<f64>| match core
        .execute(Command::SetPlannedAltitude(feet.map(amsl)))
        .unwrap()
    {
        Outcome::Route(status) => status.plan.unwrap(),
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    };
    let low = set(&mut core, Some(3000.0));
    assert_eq!(low.cruise, Some(amsl(3000.0)));
    assert_eq!(core.planned_altitude(), Some(amsl(3000.0)));
    // Dieselben Lufträume in derselben Reihenfolge, jetzt jeder beurteilt.
    assert_eq!(low.airspaces, unfiltered.airspaces);
    assert_eq!(low.altitudes.as_ref().unwrap().len(), 17);

    // Luftraum C Berlin ab 2500 ft und Luftraum D Dresden ab 2500 ft: in
    // 3000 ft mittendurch. Die Obergrenzen FL100 und FL75 liegen bei jedem
    // QNH darüber.
    assert_eq!(fit_of(&low, "BERLIN", "2500 ft AMSL"), PlannedFit::Cruise);
    assert_eq!(fit_of(&low, "DRESDEN", "2500 ft AMSL"), PlannedFit::Cruise);
    // Die Stufen des Luftraums C ab 3500 und 5500 ft bleiben darüber.
    assert!((below(fit_of(&low, "BERLIN", "3500 ft AMSL")) - 500.0).abs() < 1e-6);
    assert!((below(fit_of(&low, "BERLIN", "5500 ft AMSL")) - 2500.0).abs() < 1e-6);
    // Die Kontrollzone Dresden reicht bis 2500 ft; das Ziel liegt darin, der
    // Sinkflug führt hindurch.
    assert_eq!(
        fit_of(&low, "CTR DRESDEN", "GND"),
        PlannedFit::ClimbOrDescent
    );
    // Die TMZ Dresden beginnt bei FL75: ohne QNH mindestens 2727 ft höher
    // (FL75 bei 950 hPa), mit QNH 1013 genau 4500 ft.
    assert!((below(fit_of(&low, "TMZ-EDDC", "FL075")) - 2727.0).abs() < 2.0);
    // Die RMZ Schönhagen reicht bis 1000 ft über Grund; ohne Geländepaket
    // lässt sich das nicht in eine Höhe über dem Meer bringen.
    assert_eq!(fit_of(&low, "RMZ EDAZ", "GND"), PlannedFit::Uncertain);
    let index = low
        .airspaces
        .iter()
        .position(|crossing| crossing.airspace.name == "RMZ EDAZ")
        .unwrap();
    assert!(low.altitudes.as_ref().unwrap()[index].uncertain.terrain);

    let qnh = |core: &mut Core, hpa: Option<f64>| {
        let qnh = hpa.map(|hpa| Qnh::from_hpa(hpa).unwrap());
        match core.execute(Command::SetQnh(qnh)).unwrap() {
            Outcome::Route(status) => {
                assert_eq!(status.qnh, qnh);
                status.plan.unwrap()
            }
            other => panic!("unerwartetes Ergebnis: {other:?}"),
        }
    };
    let standard = qnh(&mut core, Some(1013.25));
    assert!((below(fit_of(&standard, "TMZ-EDDC", "FL075")) - 4500.0).abs() < 1e-6);
    assert_eq!(core.qnh(), Some(Qnh::STANDARD));

    // In 7000 ft: ohne QNH offen, ob die TMZ ab FL75 erreicht ist; bei
    // 1013 hPa 500 ft darunter, bei 983 hPa (FL75 liegt dann auf 6670 ft)
    // mittendrin.
    qnh(&mut core, None);
    let high = set(&mut core, Some(7000.0));
    assert_eq!(fit_of(&high, "TMZ-EDDC", "FL075"), PlannedFit::Uncertain);
    let index = high
        .airspaces
        .iter()
        .position(|crossing| crossing.airspace.name == "TMZ-EDDC")
        .unwrap();
    assert!(high.altitudes.as_ref().unwrap()[index].uncertain.qnh);
    // Über der Kontrollzone am Ziel bleibt der Sinkflug.
    assert_eq!(
        fit_of(&high, "CTR DRESDEN", "GND"),
        PlannedFit::ClimbOrDescent
    );
    let standard = qnh(&mut core, Some(1013.25));
    assert!((below(fit_of(&standard, "TMZ-EDDC", "FL075")) - 500.0).abs() < 1e-6);
    let low_pressure = qnh(&mut core, Some(983.0));
    assert_eq!(
        fit_of(&low_pressure, "TMZ-EDDC", "FL075"),
        PlannedFit::Cruise
    );

    // Zurückgenommen: wieder ohne Beurteilung.
    let cleared = set(&mut core, None);
    assert_eq!(cleared.altitudes, None);
}

/// PRF-001 und PRF-003: Das Profil der ganzen Route mit Gelände aus dem
/// Geländepaket, den Lufträumen mit Grenzen über dem Meer, der geplanten
/// Flughöhe und dem Abstand zum Gelände.
#[test]
fn prf_001_profile_of_the_route() {
    let mut core = start(&library("m7-profil"));
    // Ohne Route und ohne Position gibt es kein Profil.
    assert_eq!(profile(&mut core, 1.0, false), Err(CoreError::NoProfile));

    core.execute(Command::SetPlannedAltitude(Some(amsl(3000.0))))
        .unwrap();
    let plan = plan(&mut core, &["EDAZ", "EDDB"]);
    let terrain = plan.terrain.as_ref().unwrap();
    assert_eq!(terrain.source, "Erfundenes Höhenmodell");
    assert_eq!(terrain.as_of, date("2026-11-29"));
    // 28,3 km, eine Stützstelle alle 100 m.
    assert_eq!(terrain.samples.len(), 285);

    let profile = profile(&mut core, 1.0, false).unwrap();
    assert_eq!(profile.kind, ProfileKind::Route);
    assert!((profile.length.as_m() - 28_328.23).abs() < 1.0);
    assert_eq!(profile.cruise, Some(amsl(3000.0)));
    assert_eq!(profile.own_altitude, None);
    assert_eq!(profile.data.version, "2026-11-28.1");
    let source = profile.terrain_source.clone().unwrap();
    assert_eq!(source.name, "Erfundenes Höhenmodell");
    assert_eq!(source.as_of, date("2026-11-29"));

    // Gelände: 100 Spalten. Schönhagen liegt in der Zelle mit 30 m, Berlin
    // Brandenburg am Rand der Zelle mit 41 m; der Streifen um die Route
    // reicht dort 500 m in die Nachbarzelle mit 42 m.
    assert_eq!(profile.terrain.len(), 100);
    let heights: Vec<f64> = profile
        .terrain
        .iter()
        .map(|column| column.terrain.unwrap().as_m())
        .collect();
    assert!((heights[0] - 30.0).abs() < 1e-6);
    assert!((heights[99] - 42.0).abs() < 1e-6);
    assert!((heights[90] - 41.0).abs() < 1e-6);
    assert!(
        heights
            .iter()
            .all(|height| (30.0 - 1e-6..=42.0 + 1e-6).contains(height))
    );
    assert!(
        profile
            .terrain
            .windows(2)
            .all(|pair| pair[0].to == pair[1].from)
    );
    assert!((profile.terrain[99].to.as_m() - profile.length.as_m()).abs() < 1e-6);
    // An der Stufe zwischen den Zellen (11 m auf engem Raum) gibt es einen
    // kleinen Zuschlag, sonst keinen.
    for column in &profile.terrain {
        let extra = (column.safe.unwrap() - column.terrain.unwrap()).as_m();
        assert!((0.0..=3.31).contains(&extra), "{extra}");
    }
    assert!(
        profile
            .terrain
            .iter()
            .any(|column| column.safe != column.terrain)
    );

    // Die Wegpunkte an ihren Stellen.
    let waypoints: Vec<(&str, f64)> = profile
        .waypoints
        .iter()
        .map(|waypoint| (waypoint.name.as_str(), waypoint.distance.as_m()))
        .collect();
    assert_eq!(waypoints[0], ("EDAZ", 0.0));
    assert_eq!(waypoints[1].0, "EDDB");
    assert!((waypoints[1].1 - 28_328.23).abs() < 1.0);

    // Lufträume, vor denen gewarnt werden kann; FIR, FIS-Sektor und
    // Luftraum E stehen nicht im Profil.
    let titles: Vec<&str> = profile
        .airspaces
        .iter()
        .map(|airspace| airspace.title.as_str())
        .collect();
    assert_eq!(
        titles,
        [
            "Luftraum C BERLIN",
            "RMZ EDAZ",
            "Luftraum C BERLIN",
            "CTR BERLIN"
        ]
    );
    let levels: Vec<AlertLevel> = profile.airspaces.iter().map(|a| a.level).collect();
    assert_eq!(
        levels,
        [
            AlertLevel::Warning,
            AlertLevel::Caution,
            AlertLevel::Warning,
            AlertLevel::Warning
        ]
    );
    // Luftraum C ab 2500 ft über der ganzen Route. Die Obergrenze FL100 ist
    // ohne QNH mit 1013 hPa gezeichnet, und das Profil sagt das.
    let upper = &profile.airspaces[0];
    assert_eq!(upper.boxes.len(), 1);
    assert_eq!(upper.boxes[0].lower, Some(amsl(2500.0)));
    assert_eq!(upper.boxes[0].upper, Some(amsl(10_000.0)));
    assert!(upper.boxes[0].from.as_m() == 0.0);
    assert!((upper.boxes[0].to.as_m() - profile.length.as_m()).abs() < 1e-6);
    assert_eq!(upper.planned.unwrap().fit, PlannedFit::Cruise);
    assert!(profile.flight_levels_at_standard);
    assert_eq!(profile.qnh, None);
    // Die RMZ reicht bis 1000 ft über Grund: je Spalte eine Fläche, die dem
    // Gelände folgt (30 m sind 98 ft).
    let rmz = &profile.airspaces[1];
    assert!(rmz.boxes.len() > 20);
    for area in &rmz.boxes {
        assert_eq!(area.lower, None);
        let top = area.upper.unwrap().as_ft();
        assert!((1098.0..=1135.0).contains(&top), "{top}");
    }
    assert!(rmz.boxes.windows(2).all(|pair| pair[0].to <= pair[1].from));
    assert!(!profile.ground_limits_incomplete);
    // Die Kontrollzone Berlin vom Eintritt bis zum Ziel, vom Boden an.
    let ctr = &profile.airspaces[3];
    assert_eq!(ctr.boxes.len(), 1);
    assert_eq!(ctr.boxes[0].lower, None);
    assert_eq!(ctr.boxes[0].upper, Some(amsl(2500.0)));
    assert!((ctr.boxes[0].from.as_m() - 7089.6).abs() < 1.0);
    assert_eq!(ctr.planned.unwrap().fit, PlannedFit::ClimbOrDescent);

    // Die tiefste mögliche Höhe: von der Platzhöhe Schönhagens mit 200 ft
    // je Seemeile hinauf und zur Platzhöhe Berlins hinunter. Auf 15 NM
    // erreicht dieser Verlauf die Reiseflughöhe nicht.
    let first = profile.lowest.first().unwrap();
    let last = profile.lowest.last().unwrap();
    assert!((first.1.as_ft() - 134.5).abs() < 0.1);
    assert!((last.1.as_ft() - 150.9).abs() < 0.1);
    let peak = profile
        .lowest
        .iter()
        .map(|(_, altitude)| altitude.as_ft())
        .fold(0.0, f64::max);
    assert!((1600.0..1700.0).contains(&peak), "{peak}");

    // Abstand der geplanten Flughöhe zum Gelände: 3000 ft über 41 m (135 ft)
    // samt 3,3 m Zuschlag.
    let clearance = profile.clearance.unwrap();
    assert!((clearance.clearance.as_ft() - (3000.0 - 134.51 - 10.83)).abs() < 0.5);
    assert!(!clearance.below_minimum);
    assert!((clearance.highest.highest.unwrap().as_m() - 42.0).abs() < 1e-6);
    assert_eq!(plan.terrain.unwrap().clearance, Some(clearance));
    assert_eq!(profile.top, amsl(5000.0));

    // Mit QNH 983 liegt FL100 auf 9164 ft, und nichts ist mehr angenommen.
    core.execute(Command::SetQnh(Some(Qnh::from_hpa(983.0).unwrap())))
        .unwrap();
    let with_qnh = self::profile(&mut core, 2.0, false).unwrap();
    assert!(!with_qnh.flight_levels_at_standard);
    let top = with_qnh.airspaces[0].boxes[0].upper.unwrap().as_ft();
    assert!((top - 9163.7).abs() < 1.0, "{top}");

    // Zu tief geplant: 500 ft über dem Meer sind keine 500 ft über Grund.
    core.execute(Command::SetPlannedAltitude(Some(amsl(500.0))))
        .unwrap();
    let low = self::profile(&mut core, 3.0, false).unwrap();
    assert!(low.clearance.unwrap().below_minimum);
}

/// PRF-002: Im Flug beginnt das Profil an der eigenen Position mit der
/// eigenen Höhe: entlang der Route, ohne Route entlang des Kurses.
#[test]
fn prf_002_profile_in_flight() {
    let mut core = start(&library("m7-profil-flug"));
    let fix = |time: f64| PositionFix {
        // Zwei Kilometer nordöstlich von Schönhagen, Kurs Nordost.
        position: ll(52.2150, 13.1800),
        gnss_altitude: Some(amsl(1800.0)),
        track: Some(TrueCourse::from_degrees(54.0).unwrap()),
        ground_speed: Some(Speed::from_kt(100.0).unwrap()),
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: at(time),
    };

    // Ohne Route: 30 NM geradeaus.
    done(&mut core, Command::ReportPosition(fix(1.0)));
    let ahead = profile(&mut core, 1.0, false).unwrap();
    assert_eq!(ahead.kind, ProfileKind::TrackAhead);
    assert!((ahead.length.as_nm() - 30.0).abs() < 1e-3);
    assert_eq!(ahead.own_altitude, Some(amsl(1800.0)));
    assert_eq!(ahead.cruise, None);
    assert!(ahead.waypoints.is_empty());
    assert!(ahead.lowest.is_empty());
    assert_eq!(ahead.terrain.len(), 100);
    // Das Gelände des Testpakets endet am 53. Breitengrad und am 14.
    // Längengrad; dahinter gibt es keine Daten, und das Profil erfindet
    // keine.
    assert!(ahead.terrain[0].terrain.is_some());
    // Abstand von der eigenen Höhe aus.
    let clearance = ahead.clearance.unwrap();
    assert!(clearance.clearance.as_ft() > 1500.0);
    // Geradeaus liegt die Kontrollzone Berlin.
    assert!(
        ahead
            .airspaces
            .iter()
            .any(|airspace| airspace.title == "CTR BERLIN")
    );
    assert!(
        ahead
            .airspaces
            .iter()
            .all(|airspace| airspace.planned.is_none())
    );

    // Mit Route: von der eigenen Position zum nächsten Wegpunkt und weiter.
    core.execute(Command::SetPlannedAltitude(Some(amsl(3000.0))))
        .unwrap();
    plan(&mut core, &["EDAZ", "EDDB", "EDAY"]);
    done(&mut core, Command::ReportPosition(fix(2.0)));
    let along = profile(&mut core, 2.0, false).unwrap();
    assert_eq!(along.kind, ProfileKind::RouteAhead);
    assert_eq!(along.own_altitude, Some(amsl(1800.0)));
    assert_eq!(along.cruise, Some(amsl(3000.0)));
    // Strausberg liegt hinter der Reichweite von 30 NM: Das Profil endet
    // vorher, auf dem Leg dorthin.
    let names: Vec<&str> = along.waypoints.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["EDDB"]);
    assert!((along.length.as_nm() - 30.0).abs() < 1e-3);
    let request = ProfileRequest {
        clock: clock(2.0),
        columns: 100,
        reach: Distance::from_nm(100.0).unwrap(),
        whole_route: false,
    };
    let Outcome::Profile(along) = core.execute(Command::DescribeProfile(request)).unwrap() else {
        panic!("kein Profil");
    };
    let names: Vec<&str> = along.waypoints.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["EDDB", "EDAY"]);
    // Der erste Wegpunkt steht in der Entfernung von hier bis Berlin
    // Brandenburg.
    let eddb = germany()
        .airports
        .iter()
        .find(|airport| airport.icao.as_deref() == Some("EDDB"))
        .unwrap();
    let to_first = ofd_geo::distance(ll(52.2150, 13.1800), eddb.position)
        .unwrap()
        .as_m();
    assert!((24_000.0..28_000.0).contains(&to_first));
    assert!((along.waypoints[0].distance.as_m() - to_first).abs() < 0.01);
    assert!(along.waypoints[1].distance > along.waypoints[0].distance);
    assert!((along.length.as_m() - along.waypoints[1].distance.as_m()).abs() < 1.0);
    assert!(along.length.as_nm() < 100.0);

    // Auf Wunsch die ganze Route, auch im Flug.
    let whole = profile(&mut core, 2.0, true).unwrap();
    assert_eq!(whole.kind, ProfileKind::Route);
    assert_eq!(whole.waypoints.len(), 3);
    assert_eq!(whole.own_altitude, None);

    // Eine kürzere Reichweite schneidet das Profil ab.
    let request = ProfileRequest {
        clock: clock(2.0),
        columns: 5,
        reach: Distance::from_nm(10.0).unwrap(),
        whole_route: false,
    };
    let Outcome::Profile(short) = core.execute(Command::DescribeProfile(request)).unwrap() else {
        panic!("kein Profil");
    };
    assert!((short.length.as_nm() - 10.0).abs() < 1e-3);
    assert!(short.waypoints.is_empty());
    // Mindestens 20 Spalten, auch wenn weniger verlangt sind.
    assert_eq!(short.terrain.len(), 20);

    // Mehr Spalten als Stützstellen (10 NM sind 186 Stützstellen): Keine
    // Spalte bleibt ohne Gelände, wo die Geländedatei Daten hat.
    let request = ProfileRequest {
        clock: clock(2.0),
        columns: 600,
        reach: Distance::from_nm(10.0).unwrap(),
        whole_route: false,
    };
    let Outcome::Profile(fine) = core.execute(Command::DescribeProfile(request)).unwrap() else {
        panic!("kein Profil");
    };
    assert_eq!(fine.terrain.len(), 600);
    assert!(fine.terrain.iter().all(|column| column.terrain.is_some()));
    assert!(fine.terrain.iter().all(|column| column.safe.is_some()));

    // Im Stand: die ganze Route.
    let mut parked = fix(10.0);
    parked.ground_speed = Some(Speed::from_kt(0.0).unwrap());
    done(&mut core, Command::ReportPosition(parked));
    assert_eq!(
        profile(&mut core, 10.0, false).unwrap().kind,
        ProfileKind::Route
    );
}

/// SIM-001: Mit Route fliegt die Simulation die Route in der geplanten Höhe
/// ab, und die Warnungen laufen dabei wie im Flug.
#[test]
fn sim_001_simulation_flies_the_planned_route() {
    let mut core = core();
    core.execute(Command::SetPlannedAltitude(Some(amsl(2000.0))))
        .unwrap();
    // Von einem Punkt westlich der Kontrollzone Leipzig zum Flughafen.
    let route = plan(&mut core, &["51.42,11.60", "EDDP"]);
    done(
        &mut core,
        Command::SetSimulation {
            on: true,
            time: at(10.0),
        },
    );
    let step = |core: &mut Core, time: f64| {
        done(core, Command::AdvanceSimulation { time: at(time) });
        core.display(clock(time))
    };
    let state = step(&mut core, 10.0);
    let ownship = state.ownship.unwrap();
    assert!(ownship.simulated);
    assert_eq!(ownship.position, ll(51.42, 11.60));
    assert_eq!(ownship.gnss_altitude, Some(amsl(2000.0)));
    // Ohne Angabe einer Reisegeschwindigkeit mit 100 kt.
    assert!((ownship.ground_speed.unwrap().as_kt() - 100.0).abs() < 1e-9);
    let leg = &route.route.legs()[0];
    assert!((ownship.track.unwrap().as_degrees() - leg.initial_course.as_degrees()).abs() < 0.01);

    // Nach 400 s ist das Flugzeug 20,6 km weiter und 6,1 km vor der Zone:
    // Vorsicht.
    let mut state = state;
    for second in 11..=410 {
        state = step(&mut core, f64::from(second));
    }
    let flown = ofd_geo::distance(ll(51.42, 11.60), state.ownship.unwrap().position)
        .unwrap()
        .as_m();
    assert!(
        (flown - 400.0 * 100.0 * 1852.0 / 3600.0).abs() < 1.0,
        "{flown}"
    );
    assert_eq!(state.alerts.len(), 1);
    assert_eq!(state.alerts[0].title, "CTR LEIPZIG");
    assert_eq!(state.alerts[0].alert.level, AlertLevel::Caution);

    // Am Ziel bleibt das Flugzeug stehen; die Überwachung wartet.
    let state = step(&mut core, 10.0 + 3600.0);
    let ownship = state.ownship.unwrap();
    assert!(
        ofd_geo::distance(ownship.position, route.waypoints[1].position)
            .unwrap()
            .as_m()
            < 0.01
    );
    assert_eq!(state.alert_monitoring, AlertMonitoring::Stationary);

    // Ohne Route bleibt es beim Kreis um Schönhagen.
    done(
        &mut core,
        Command::SetSimulation {
            on: false,
            time: at(4000.0),
        },
    );
    core.execute(Command::EditRoute(RouteEdit::Clear)).unwrap();
    done(
        &mut core,
        Command::SetSimulation {
            on: true,
            time: at(4001.0),
        },
    );
    let state = step(&mut core, 4001.0);
    let center = ll(52.2036, 13.1586);
    let radius = ofd_geo::distance(center, state.ownship.unwrap().position)
        .unwrap()
        .as_m();
    assert!((radius - 5000.0).abs() < 0.01);
}

/// ALR-006: Die Einstufung über alle 764 Lufträume des Exports für DE. Die
/// Zahlen folgen aus Art, Klasse und Aktivierung, wie die Quelle sie nennt.
#[test]
fn alr_006_levels_of_the_german_airspaces() {
    use ofd_alerts::highest_level;
    use ofd_navdata::AirspaceKind as Kind;

    let count = |wanted: Option<AlertLevel>| {
        germany()
            .airspaces
            .iter()
            .filter(|airspace| highest_level(airspace) == wanted)
            .count()
    };
    assert_eq!(germany().airspaces.len(), 764);
    // 63 Kontrollzonen, 158 Lufträume C und D über Flughäfen, 11 sonstige
    // der Klasse D und 111 Beschränkungsgebiete ohne Vorbehalt.
    assert_eq!(count(Some(AlertLevel::Warning)), 343);
    // 55 TMZ, 31 RMZ, 26 Gefahrengebiete, 3 ATZ und die 31
    // Beschränkungsgebiete, die nur nach NOTAM oder bei Bedarf aktiv sind.
    assert_eq!(count(Some(AlertLevel::Caution)), 146);
    // 86 Sprunggebiete und 10 militärische Übungsgebiete.
    assert_eq!(count(Some(AlertLevel::Notice)), 96);
    // Luftraum E und G, Segelflugsektoren, FIR und FIS-Sektoren.
    assert_eq!(count(None), 179);

    let kinds = |kind: Kind, wanted: Option<AlertLevel>| {
        germany()
            .airspaces
            .iter()
            .filter(|airspace| airspace.kind == kind)
            .all(|airspace| highest_level(airspace) == wanted)
    };
    assert!(kinds(Kind::Ctr, Some(AlertLevel::Warning)));
    assert!(kinds(Kind::Tmz, Some(AlertLevel::Caution)));
    assert!(kinds(Kind::Rmz, Some(AlertLevel::Caution)));
    assert!(kinds(Kind::SportingActivity, Some(AlertLevel::Notice)));
    assert!(kinds(Kind::GlidingSector, None));
    assert!(kinds(Kind::Fir, None));
    assert!(kinds(Kind::FisSector, None));
    // Jeder Luftraum C oder D warnt bis zur höchsten Stufe.
    assert!(
        germany()
            .airspaces
            .iter()
            .filter(|airspace| airspace.kind == Kind::Tma)
            .all(|airspace| highest_level(airspace) == Some(AlertLevel::Warning))
    );
}

/// PHASE-007: Die Frequenzen eines Luftraums als Zeilen für die Anzeige: die
/// Hauptfrequenz vorn, mit Komma, und ohne Rufnamen nur die Zahl.
#[test]
fn phase_007_airspace_frequencies_as_text() {
    use ofd_core::labels::airspace_frequencies;
    use ofd_navdata::{Frequency, RadioFrequency};

    let named = |name: &str| {
        germany()
            .airspaces
            .iter()
            .find(|airspace| airspace.name == name)
            .unwrap()
    };
    assert_eq!(
        airspace_frequencies(named("TMZ-EDDC")),
        ["MUENCHEN RADAR 125,875"]
    );
    assert_eq!(
        airspace_frequencies(named("FIS LANGEN")),
        ["LANGEN INFORMATION 132,650"]
    );
    assert!(airspace_frequencies(named("CTR LEIPZIG")).is_empty());

    let mut area = named("TMZ-EDDC").clone();
    let entry = |mhz: f64, name: &str, primary: bool| Frequency {
        frequency: RadioFrequency::from_mhz(mhz).unwrap(),
        kind: FrequencyKind::Other,
        name: name.to_owned(),
        primary,
    };
    area.frequencies = vec![
        entry(118.5, "", false),
        entry(121.105, "TEST TOWER", true),
        entry(130.0, "TEST RADIO", false),
    ];
    assert_eq!(
        airspace_frequencies(&area),
        ["TEST TOWER 121,105", "118,500", "TEST RADIO 130,000"]
    );
}
