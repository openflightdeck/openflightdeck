//! Nachweise für die NOTAMs in M10, soweit sie im Kern liegen: NTM-001
//! (NOTAMs laden: geprüftes Paket, Quelle und Alter), NTM-003 (Auswahl für
//! den Flug, Klartext neben dem Wortlaut, Karte und „Was ist hier“),
//! ARS-001 (per NOTAM aktivierte Beschränkungsgebiete) und BRF-004 (NOTAMs
//! in „Briefing“). Das Lesen des Wortlauts steht bei `ofd-notam`.
//!
//! Die NOTAMs sind **erfunden**: `fixtures/notam/nms-nachgestellt.json`,
//! eine nachgestellte Antwort des NOTAM-Dienstes mit gedachtem Abruf am
//! 2.12.2026 um 09:00 UTC. Flugplätze und Lufträume sind der echte Export
//! von openAIP für DE vom 28.11.2026 aus `fixtures/openaip/` (CC BY-NC
//! 4.0). Das Flugzeug ist erfunden.
//!
//! Der gedachte Flug: EDAZ nach EDBM am 3.12.2026 um 10:00 UTC in 3000 ft.
//! Die Route führt durch ED-R73C ALTENGRABOW, das ein NOTAM aktiviert.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use flate2::read::GzDecoder;
use ofd_core::moving_map::InspectMap;
use ofd_core::time::unix_seconds;
use ofd_core::{
    Briefing, BriefingState, BriefingTarget, BriefingTopic, Clock, Command, Core, CoreError,
    DataStatus, FlightNotams, Layer, NO_NOTAM_BRIEFING, NOTAM_FILE, NotamRelevance, NotamStatus,
    NotamView, Outcome, RouteEdit, RouteStatus, WaypointRef,
};
use ofd_flight::{AircraftKind, AircraftProfile, FuelFlow, FuelVolume, SpeedUnit};
use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, Manifest, NavData, NavStore, PackageSource, UtcTime, openaip, public_key,
    sign_package,
};
use ofd_notam::{Activity, Category, NOTAM_FILE_FORMAT, NotamFile, NotamRecord, read_nms};
use ofd_units::{AltitudeAmsl, Distance, Speed};
use serde_json::Value;

const TEST_KEY: [u8; 32] = [7; 32];
const FOREIGN_KEY: [u8; 32] = [8; 32];

/// Der gedachte Abruf.
const FETCHED: &str = "2026-12-02T09:00:00Z";

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn as_of() -> CalendarDate {
    CalendarDate::new(2026, 11, 28).unwrap()
}

fn export(kind: &str) -> String {
    let path = fixtures().join(format!("openaip/de-2026-11-28/de_{kind}.json.gz"));
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Flugplätze und Lufträume für DE.
fn germany() -> &'static NavData {
    static DATA: OnceLock<NavData> = OnceLock::new();
    DATA.get_or_init(|| NavData {
        airspaces: openaip::airspaces(&export("asp"), as_of()).unwrap().records,
        airports: openaip::airports(&export("apt"), as_of()).unwrap().records,
        ..NavData::default()
    })
}

fn utc(text: &str) -> UtcTime {
    UtcTime::parse(text).unwrap()
}

fn unix(text: &str) -> i64 {
    unix_seconds(utc(text)) as i64
}

/// Die Uhr `minutes` Minuten nach dem gedachten Abruf.
fn clock(minutes: f64) -> Clock {
    let fetched = unix_seconds(utc(FETCHED));
    Clock::from_seconds(minutes * 60.0, fetched + minutes * 60.0).unwrap()
}

/// Die Uhr zu einem Zeitpunkt nach dem Abruf.
fn clock_at(time: &str) -> Clock {
    clock((unix_seconds(utc(time)) - unix_seconds(utc(FETCHED))) / 60.0)
}

/// Die Einträge der nachgestellten Antwort des Dienstes.
fn records() -> Vec<NotamRecord> {
    let json = std::fs::read_to_string(fixtures().join("notam/nms-nachgestellt.json")).unwrap();
    let response = read_nms(&json).unwrap();
    assert_eq!(response.without_wording, 1);
    response.records
}

/// Die NOTAM-Datei, wie die Pipeline sie aus der Antwort baut.
fn notam_file(fetched: &str, notams: Vec<NotamRecord>) -> NotamFile {
    NotamFile {
        format: NOTAM_FILE_FORMAT,
        source: "Nachgestellt".to_owned(),
        region: "DE".to_owned(),
        fetched: unix(fetched),
        notams,
    }
}

/// Ein einzelnes erfundenes NOTAM als Eintrag.
fn record(text: &str) -> NotamRecord {
    NotamRecord {
        text: text.to_owned(),
        updated: None,
        office: Some("EDDZYNYX".to_owned()),
    }
}

/// Ein Kern mit den Navigationsdaten für DE, ohne NOTAMs.
fn bare_core() -> Core {
    Core::with_store(
        NavStore::in_memory(germany()).unwrap(),
        DataStatus {
            region: "DE".to_owned(),
            version: "test".to_owned(),
            created: CalendarDate::new(2026, 11, 29).unwrap(),
            sources: vec![PackageSource {
                name: "openAIP".to_owned(),
                as_of: as_of(),
                license: "CC BY-NC 4.0".to_owned(),
                attribution: "Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0".to_owned(),
            }],
        },
    )
}

/// Ein Kern mit den Navigationsdaten für DE und den nachgestellten NOTAMs.
fn core() -> Core {
    let mut core = bare_core();
    core.adopt_notam_file(
        &notam_file(FETCHED, records()),
        "2026-12-02.0900",
        "erfunden",
    );
    core
}

fn route(core: &mut Core, command: Command) -> RouteStatus {
    match core.execute(command).unwrap() {
        Outcome::Route(status) => *status,
        other => panic!("{other:?}"),
    }
}

fn append(core: &mut Core, code: &str) -> RouteStatus {
    route(
        core,
        Command::EditRoute(RouteEdit::Append(WaypointRef::Airport(code.to_owned()))),
    )
}

fn altitude(core: &mut Core, feet: Option<f64>) {
    let altitude = feet.map(|feet| AltitudeAmsl::from_ft(feet).unwrap());
    route(core, Command::SetPlannedAltitude(altitude));
}

/// Wählt ein erfundenes Flugzeug mit 110 kt und setzt die Abflugzeit.
fn fly(core: &mut Core, departure: Option<&str>) {
    let profile = AircraftProfile {
        name: "Reiseflugzeug".to_owned(),
        registration: None,
        kind: Some(AircraftKind::Aeroplane),
        cruise_speed: Some(Speed::from_kt(110.0).unwrap()),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(28.0).unwrap()),
        usable_fuel: Some(FuelVolume::from_liters(150.0).unwrap()),
        reserve: Duration::from_secs(45 * 60),
        speed_unit: SpeedUnit::Knots,
        ..AircraftProfile::named("")
    };
    let aircraft = match core
        .execute(Command::CreateAircraft {
            profile,
            clock: clock(0.0),
        })
        .unwrap()
    {
        Outcome::Hangar(hangar) => hangar.changed,
        other => panic!("{other:?}"),
    };
    route(
        core,
        Command::SetFlightAircraft {
            aircraft,
            clock: clock(0.0),
        },
    );
    route(
        core,
        Command::SetDeparture {
            time: departure.map(utc),
            clock: clock(0.0),
        },
    );
}

/// Der gedachte Flug: EDAZ nach EDBM in 3000 ft, Abflug am 3.12. um 10:00.
fn planned_flight() -> Core {
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDBM");
    altitude(&mut core, Some(3000.0));
    fly(&mut core, Some("2026-12-03T10:00:00Z"));
    core
}

fn flight_notams(core: &mut Core, at: Clock) -> FlightNotams {
    match core
        .execute(Command::DescribeFlightNotams { clock: at })
        .unwrap()
    {
        Outcome::FlightNotams(notams) => *notams,
        other => panic!("{other:?}"),
    }
}

fn airport_notams(core: &mut Core, icao: &str, at: Clock) -> Vec<NotamView> {
    let command = Command::DescribeAirportNotams {
        icao: icao.to_owned(),
        clock: at,
    };
    match core.execute(command).unwrap() {
        Outcome::Notams(notams) => notams,
        other => panic!("{other:?}"),
    }
}

fn load(core: &mut Core, at: Clock) -> NotamStatus {
    match core.execute(Command::LoadNotams { clock: at }).unwrap() {
        Outcome::NotamsLoaded(status) => status,
        other => panic!("{other:?}"),
    }
}

fn briefing(core: &mut Core, at: Clock) -> Briefing {
    let command = Command::DescribeBriefing {
        clock: at,
        local_offset_s: None,
    };
    match core.execute(command).unwrap() {
        Outcome::Briefing(briefing) => briefing,
        other => panic!("{other:?}"),
    }
}

fn notam_row(core: &mut Core, at: Clock) -> (BriefingState, String, BriefingTarget) {
    let briefing = briefing(core, at);
    let row = briefing
        .rows
        .iter()
        .find(|row| row.topic == BriefingTopic::Notams)
        .unwrap();
    (row.state, row.reason.clone(), row.target.clone())
}

/// Stelle und Nummer der NOTAMs in ihrer Reihenfolge.
fn keys(notams: &[NotamView]) -> Vec<&str> {
    notams.iter().map(|notam| notam.key.as_str()).collect()
}

fn find<'a>(notams: &'a [NotamView], key: &str) -> &'a NotamView {
    notams
        .iter()
        .find(|notam| notam.key == key)
        .unwrap_or_else(|| panic!("{key} fehlt in {:?}", keys(notams)))
}

fn fresh_dir(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Baut in `root` ein NOTAM-Paket, wie die Pipeline es baut, signiert mit
/// `key`. Liefert seinen Ordner.
fn package(root: &Path, version: &str, file: &NotamFile, key: &[u8; 32]) -> PathBuf {
    let directory = root.join(format!("notam-de-{version}"));
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join(NOTAM_FILE), file.to_json().unwrap()).unwrap();
    let day = CalendarDate::new(2026, 12, 2).unwrap();
    let manifest = Manifest::describe(
        &directory,
        "DE",
        version,
        day,
        vec![PackageSource {
            name: "Nachgestellt".to_owned(),
            as_of: day,
            license: "erfunden".to_owned(),
            attribution: "Erfundene Testdaten".to_owned(),
        }],
        &[NOTAM_FILE],
    )
    .unwrap();
    sign_package(&directory, &manifest, key).unwrap();
    directory
}

/// NTM-001: Der Kern lädt NOTAMs nur aus einem geprüften Paket der
/// Paketablage und nennt Quelle und Zeitpunkt des Abrufs. Das neueste
/// Paket gilt, ältere werden weggeräumt; ein Paket mit fremder Signatur
/// oder veränderter Datei wird nie benutzt, und der Stand nennt den Grund.
#[test]
fn ntm_001_signed_package_with_source_and_age() {
    let root = fresh_dir("ntm-001-paket");
    let trusted = [public_key(&TEST_KEY)];

    // Ohne Paket: nichts geladen, und der Stand sagt es.
    let core = Core::start_trusting(&root, &trusted).unwrap();
    let empty = core.notam_status(clock(0.0));
    assert_eq!(empty.origin, None);
    assert_eq!((empty.count, empty.stale), (0, false));
    assert_eq!(empty.label(), "Keine NOTAMs geladen");
    // Unter „Ebenen“ gibt es dann auch keine Kachel „NOTAM“ (UX-004).
    let has_tile = |core: &Core, at: Clock| {
        core.display(at)
            .layers
            .tiles
            .iter()
            .any(|tile| tile.layer == Layer::Notam)
    };
    assert!(!has_tile(&core, clock(0.0)));

    // Ein Paket in der Ablage gilt ab dem Start.
    let first = package(
        &root,
        "2026-12-02.0900",
        &notam_file(FETCHED, records()),
        &TEST_KEY,
    );
    let mut core = Core::start_trusting(&root, &trusted).unwrap();
    assert!(has_tile(&core, clock(30.0)));
    let status = core.notam_status(clock(30.0));
    let origin = status.origin.clone().unwrap();
    assert_eq!(origin.source, "Nachgestellt");
    assert_eq!(origin.region, "DE");
    assert_eq!(origin.package, "2026-12-02.0900");
    assert_eq!(origin.license, "erfunden");
    assert_eq!(origin.fetched.as_seconds(), unix(FETCHED));
    assert_eq!(status.age, Some(Duration::from_secs(30 * 60)));
    // 28 Einträge: 22 gelten; ersetzt, aufgehoben, Aufhebung, Prüfliste und
    // ein von einer zweiten Stelle wortgleich weitergegebenes NOTAM zählen
    // nicht, einer ist nicht lesbar.
    assert_eq!((status.count, status.rejected), (22, 1));
    assert!(!status.stale);
    assert_eq!(status.label(), "Nachgestellt, Abruf vor 30 min");
    // Nach zwölf Stunden gilt der Abruf als veraltet.
    assert!(!core.notam_status(clock(12.0 * 60.0)).stale);
    let old = core.notam_status(clock(12.0 * 60.0 + 1.0));
    assert!(old.stale);
    assert_eq!(old.label(), "Nachgestellt, Abruf vor 12 h 01 min, veraltet");

    // Ein neueres Paket ersetzt den Bestand, das ältere wird weggeräumt.
    let later = "2026-12-02T15:00:00Z";
    let fewer: Vec<NotamRecord> = records().into_iter().take(3).collect();
    let second = package(
        &root,
        "2026-12-02.1500",
        &notam_file(later, fewer),
        &TEST_KEY,
    );
    let status = load(&mut core, clock_at("2026-12-02T15:10:00Z"));
    assert_eq!(status.origin.unwrap().package, "2026-12-02.1500");
    assert_eq!(status.age, Some(Duration::from_secs(10 * 60)));
    // A8001/26 und A8006/26; A8005/26 hat der Dienst als ersetzt gemeldet.
    assert_eq!(status.count, 2);
    assert_eq!(status.problem, None);
    assert!(!first.exists());
    assert!(second.exists());

    // Ein neueres Paket mit fremder Signatur wird nicht benutzt.
    let foreign = package(
        &root,
        "2026-12-02.1800",
        &notam_file("2026-12-02T18:00:00Z", records()),
        &FOREIGN_KEY,
    );
    let status = load(&mut core, clock_at("2026-12-02T18:05:00Z"));
    assert_eq!(status.origin.clone().unwrap().package, "2026-12-02.1500");
    assert_eq!(status.count, 2);
    let problem = status.problem.clone().unwrap();
    assert!(
        problem.starts_with("Paket notam-de-2026-12-02.1800 abgelehnt"),
        "{problem}"
    );
    // Das Alter gilt weiter für den Bestand, der benutzt wird.
    assert_eq!(status.label(), "Nachgestellt, Abruf vor 3 h 05 min");
    assert!(matches!(
        core.open_notams(&foreign),
        Err(CoreError::Package(_))
    ));
    std::fs::remove_dir_all(&foreign).unwrap();

    // Ein Paket, dessen Datei nach dem Signieren verändert wurde, auch nicht.
    let tampered = package(
        &root,
        "2026-12-02.1900",
        &notam_file("2026-12-02T19:00:00Z", records()),
        &TEST_KEY,
    );
    let path = tampered.join(NOTAM_FILE);
    let changed = std::fs::read_to_string(&path)
        .unwrap()
        .replace("RWY 07/25 GRASS CLSD", "RWY 07/25 GRASS OPEN");
    std::fs::write(&path, changed).unwrap();
    let status = load(&mut core, clock_at("2026-12-02T19:05:00Z"));
    assert_eq!(status.origin.unwrap().package, "2026-12-02.1500");
    assert!(status.problem.unwrap().contains("2026-12-02.1900"));
    std::fs::remove_dir_all(&tampered).unwrap();

    // Ohne das abgelehnte Paket verschwindet auch der Hinweis.
    assert_eq!(
        load(&mut core, clock_at("2026-12-02T19:10:00Z")).problem,
        None
    );

    // Ein signiertes Paket ohne NOTAM-Datei ist kein NOTAM-Paket.
    let other = fresh_dir("ntm-001-anderes-paket").join("notam-de-2026-12-02.2000");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("anderes.txt"), "kein NOTAM").unwrap();
    let day = CalendarDate::new(2026, 12, 2).unwrap();
    let manifest = Manifest::describe(
        &other,
        "DE",
        "2026-12-02.2000",
        day,
        vec![PackageSource {
            name: "Erfunden".to_owned(),
            as_of: day,
            license: "erfunden".to_owned(),
            attribution: "Erfundene Testdaten".to_owned(),
        }],
        &["anderes.txt"],
    )
    .unwrap();
    sign_package(&other, &manifest, &TEST_KEY).unwrap();
    assert!(matches!(
        core.open_notams(&other),
        Err(CoreError::NotNotams)
    ));

    // Ein einzelnes Paket lässt sich auch gezielt öffnen, wie das CLI es tut.
    core.open_notams(&second).unwrap();
    assert_eq!(core.notam_status(clock_at(later)).count, 2);
}

/// NTM-003: Für den geplanten Flug wählt der Kern die NOTAMs der Flugplätze
/// der Route, die an der Route und die gebietsweiten für das
/// Fluginformationsgebiet, jeweils für das Zeitfenster des Flugs. Was
/// voraussichtlich nicht betrifft, steht hinten. Andere Flugplätze, weit
/// entfernte Gebiete, abgelaufene, ersetzte und aufgehobene NOTAMs fehlen.
#[test]
fn ntm_003_selection_for_the_planned_flight() {
    use NotamRelevance::{Departure, Destination, EnRoute, Fir};
    let mut core = planned_flight();
    let flight = flight_notams(&mut core, clock(30.0));

    // Das Zeitfenster: eine Stunde vor dem Abflug bis eine Stunde nach der
    // Ankunft (57 NM mit 110 kt sind rund 31 Minuten).
    assert!(flight.planned);
    assert_eq!(flight.from.as_seconds(), unix("2026-12-03T09:00:00Z"));
    let until = flight.until.as_seconds();
    assert!(
        (unix("2026-12-03T11:28:00Z")..unix("2026-12-03T11:36:00Z")).contains(&until),
        "{until}"
    );
    assert!(
        flight
            .window_label()
            .starts_with("Zeitfenster des Flugs: 03.12.2026 09:00 UTC bis 03.12.2026 11:3"),
        "{}",
        flight.window_label()
    );
    assert_eq!(flight.status.label(), "Nachgestellt, Abruf vor 30 min");

    let expected = [
        // Was zählt: Start, Ziel, entlang der Route, gebietsweit.
        ("EDDZYNYX A8001/26", Departure),
        ("EDDZYNYX A8006/26", Departure),
        ("EDDZYNYX A8002/26", Destination),
        // Das Beschränkungsgebiet, durch das die Route führt, zuerst.
        ("EDDZYNYX D8010/26", EnRoute),
        // Dann die Gebiete, durch die die Route führt.
        ("EDDZYNYX B8020/26", EnRoute),
        ("EDDZYNYX B8026/26", EnRoute),
        // Dann nach Abstand.
        ("EDDZYNYX E8021/26", EnRoute),
        ("EDDZYNYX B8022/26", EnRoute),
        ("ETCZYOYX D8010/26", EnRoute),
        ("EDDZYNYX A8030/26", Fir),
        // Der Kreis der Q-Zeile misst 262 NM: Das NOTAM gilt für ein ganzes
        // Gebiet und steht nicht „entlang der Route“. Es steht einmal da,
        // obwohl eine zweite Stelle es wortgleich weitergibt.
        ("EDDZYNYX B8027/26", Fir),
        // Was voraussichtlich nicht betrifft.
        ("EDDZYNYX A8004/26", Destination),
        ("EDDZYNYX B8024/26", EnRoute),
        ("EDDZYNYX B8025/26", EnRoute),
    ];
    let found: Vec<(&str, NotamRelevance)> = flight
        .notams
        .iter()
        .map(|notam| (notam.key.as_str(), notam.relevance))
        .collect();
    assert_eq!(found, expected);
    let minor: Vec<&str> = flight
        .notams
        .iter()
        .filter(|notam| notam.minor())
        .map(|notam| notam.id.as_str())
        .collect();
    assert_eq!(minor, ["A8004/26", "B8024/26", "B8025/26"]);

    // Warum die drei hinten stehen, sagt jedes selbst.
    let outside = find(&flight.notams, "EDDZYNYX A8004/26");
    assert_eq!(outside.activity, Activity::OutsideSchedule);
    assert_eq!(outside.schedule.as_deref(), Some("DAILY 1800-2200"));
    assert_eq!(
        outside.notes(),
        ["Gilt, wirkt laut Zeitplan im Zeitfenster aber nicht"]
    );
    let above = find(&flight.notams, "EDDZYNYX B8024/26");
    assert!(above.above_cruise && above.restricted && !above.crosses_route);
    assert_eq!(above.notes(), ["Untergrenze über der geplanten Flughöhe"]);
    let ifr = find(&flight.notams, "EDDZYNYX B8025/26");
    assert!(ifr.ifr_only);
    assert_eq!(ifr.notes(), ["Gilt nur für Instrumentenflüge"]);

    // Ein Zeitplan, den der Kern nicht versteht, schränkt nichts ein.
    let unread = find(&flight.notams, "EDDZYNYX B8026/26");
    assert_eq!(unread.activity, Activity::ActiveScheduleUnread);
    assert!(!unread.schedule_read && !unread.minor());
    assert_eq!(
        unread.notes(),
        ["Zeitplan nicht sicher gelesen: zählt für die ganze Gültigkeit"]
    );

    // Durch den Kreis aus dem Text führt die Route, am Vieleck und am
    // Schießgebiet führt sie vorbei, und ein einzelner Punkt hat kein
    // Gebiet, durch das sie führen könnte.
    let circle = find(&flight.notams, "EDDZYNYX B8020/26");
    assert!(circle.crosses_route && !circle.restricted);
    assert_eq!(circle.distance_nm, Some(0.0));
    let polygon = find(&flight.notams, "EDDZYNYX B8022/26");
    assert!(!polygon.crosses_route);
    assert!(
        (3.5..4.5).contains(&polygon.distance_nm.unwrap()),
        "{polygon:?}"
    );
    let firing = find(&flight.notams, "ETCZYOYX D8010/26");
    assert!(!firing.crosses_route);
    assert!(
        (4.5..5.5).contains(&firing.distance_nm.unwrap()),
        "{firing:?}"
    );
    let crane = find(&flight.notams, "EDDZYNYX E8021/26");
    assert!(!crane.crosses_route);
    assert!(
        (0.3..1.2).contains(&crane.distance_nm.unwrap()),
        "{crane:?}"
    );
    assert_eq!(find(&flight.notams, "EDDZYNYX A8030/26").distance_nm, None);
    // Ein sehr großer Kreis der Q-Zeile nennt keinen Abstand zur Route, und
    // einer fern der Route (B8028/26, 100 NM um München) zählt nicht.
    let wide = find(&flight.notams, "EDDZYNYX B8027/26");
    assert_eq!((wide.distance_nm, wide.crosses_route), (None, false));
    assert!(flight.notams.iter().all(|notam| notam.id != "B8028/26"));

    // Ohne geplante Höhe ist nichts „über der geplanten Höhe“.
    altitude(&mut core, None);
    let without_altitude = flight_notams(&mut core, clock(30.0));
    let above = find(&without_altitude.notams, "EDDZYNYX B8024/26");
    assert!(!above.above_cruise && !above.minor());
    altitude(&mut core, Some(3000.0));

    // Ohne Abflugzeit prüft der Kern die nächsten 24 Stunden und sagt es.
    fly(&mut core, None);
    let open = flight_notams(&mut core, clock(30.0));
    assert!(!open.planned);
    assert_eq!(open.from.as_seconds(), unix("2026-12-02T09:30:00Z"));
    assert_eq!(open.until.as_seconds(), unix("2026-12-03T09:30:00Z"));
    assert_eq!(
        open.window_label(),
        "Ohne Abflugzeit geprüft für die nächsten 24 Stunden: 02.12.2026 09:30 UTC bis \
         03.12.2026 09:30 UTC"
    );
    // Dazu kommt, was nur am 2.12. gilt; und die Schließung am Abend wirkt
    // in diesem Zeitfenster.
    let today = find(&open.notams, "EDDZYNYX A8034/26");
    assert_eq!(today.relevance, Departure);
    let evening = find(&open.notams, "EDDZYNYX A8004/26");
    assert_eq!(evening.activity, Activity::Active);
    assert!(!evening.minor());
    assert_eq!(open.notams.len(), expected.len() + 1);

    // Ohne Route gibt es nichts auszuwählen; der Stand steht trotzdem da.
    let mut idle = self::core();
    let none = flight_notams(&mut idle, clock(30.0));
    assert!(none.notams.is_empty());
    assert_eq!(none.status.count, 22);

    // Ohne NOTAMs im Kern: nichts, und der Stand sagt, dass nichts geladen
    // ist.
    let mut unloaded = bare_core();
    append(&mut unloaded, "EDAZ");
    append(&mut unloaded, "EDBM");
    let nothing = flight_notams(&mut unloaded, clock(30.0));
    assert!(nothing.notams.is_empty());
    assert_eq!(nothing.status.label(), "Keine NOTAMs geladen");
}

/// NTM-003: Jedes NOTAM steht mit Klartext und immer mit seinem Wortlaut
/// da: Q-Code in Worten, Gültigkeit in UTC, Zeitplan, Höhengrenzen,
/// Gebiete und der unveränderte Text.
#[test]
fn ntm_003_plain_text_next_to_the_wording() {
    let mut core = planned_flight();
    let flight = flight_notams(&mut core, clock(30.0));

    let runway = find(&flight.notams, "EDDZYNYX A8001/26");
    assert_eq!(runway.id, "A8001/26");
    assert_eq!(runway.office, "EDDZYNYX");
    assert_eq!(runway.code, "QMRLC");
    assert_eq!(runway.category, Category::Aerodrome);
    assert_eq!(runway.title, "Piste: geschlossen");
    assert_eq!(runway.locations, ["EDAZ"]);
    assert_eq!(
        runway.valid,
        "01.12.2026 06:00 UTC bis 20.12.2026 16:00 UTC"
    );
    assert_eq!(runway.schedule, None);
    assert!(runway.schedule_read);
    assert_eq!(runway.limits, None);
    assert_eq!(runway.text, "RWY 07/25 GRASS CLSD DUE TO WIP.");
    assert!(
        runway
            .raw
            .starts_with("A8001/26 NOTAMN\nQ) EDWW/QMRLC/IV/NBO/A /000/999/")
    );
    assert!(runway.raw.ends_with("E) RWY 07/25 GRASS CLSD DUE TO WIP."));
    assert_eq!(
        runway.updated.unwrap().as_seconds(),
        unix("2026-11-30T08:12:00Z")
    );
    assert!(runway.notes().is_empty());

    // Das ersetzende NOTAM steht da, das ersetzte nicht.
    let fuel = find(&flight.notams, "EDDZYNYX A8006/26");
    assert_eq!(fuel.title, "Kraftstoff: nicht verfügbar");
    assert!(!keys(&flight.notams).contains(&"EDDZYNYX A8005/26"));

    let area = find(&flight.notams, "EDDZYNYX D8010/26");
    assert_eq!(area.title, "Beschränkungsgebiet: aktiviert");
    assert_eq!(area.category, Category::Airspace);
    assert_eq!(area.valid, "03.12.2026 07:00 UTC bis 04.12.2026 15:00 UTC");
    assert_eq!(area.schedule.as_deref(), Some("03-04 0700-1500"));
    assert!(area.schedule_read);
    assert_eq!(area.activity, Activity::Active);
    assert_eq!(area.limits.as_deref(), Some("GND bis 10700 ft AMSL"));
    assert_eq!(area.text, "RESTRICTED AREA EDR73C (ALTENGRABOW) ACTIVE.");

    // Ein geschätztes Ende ist kein Ende: Der Kran steht da, bis ein NOTAM
    // ihn aufhebt.
    let crane = find(&flight.notams, "EDDZYNYX E8021/26");
    assert_eq!(crane.title, "Hindernis: errichtet");
    assert_eq!(
        crane.valid,
        "ab 15.11.2026 07:00 UTC, Ende geschätzt 01.12.2026 23:59 UTC"
    );
    assert_eq!(crane.locations, ["EDXX"]);
    let anchor = crane.anchor.unwrap();
    assert!((anchor.lat() - 52.116_667).abs() < 1e-5 && (anchor.lon() - 12.003_333).abs() < 1e-5);
    // Ohne Felder F und G nennt der Klartext die Flugflächen der Q-Zeile.
    assert_eq!(
        crane.limits.as_deref(),
        Some("FL000 bis FL005 laut Q-Zeile")
    );

    let wide = find(&flight.notams, "EDDZYNYX A8030/26");
    assert_eq!(wide.title, "Satellitennavigation im Gebiet: siehe Text");
    assert_eq!(wide.anchor, None);
    assert!(wide.text.contains("GNSS INTERFERENCE"));

    // Die Flugflächen als Grenzen.
    let temporary = find(&flight.notams, "EDDZYNYX B8024/26");
    assert_eq!(temporary.limits.as_deref(), Some("FL100 bis FL245"));
}

/// NTM-003: Die Liste zu einem Flugplatz nennt, was ihn nennt und in den
/// nächsten 24 Stunden gilt.
#[test]
fn ntm_003_notams_of_an_airport() {
    let mut core = core();
    let now = airport_notams(&mut core, "EDAZ", clock(30.0));
    assert_eq!(
        keys(&now),
        [
            "EDDZYNYX A8001/26",
            "EDDZYNYX A8006/26",
            "EDDZYNYX A8034/26"
        ]
    );
    assert!(
        now.iter()
            .all(|notam| notam.relevance == NotamRelevance::Local)
    );
    // Am 3.12. gilt A8034/26 nicht mehr, am 9.12. nachmittags kommt die
    // Schließung vom 10.12. in Sicht.
    assert_eq!(
        keys(&airport_notams(
            &mut core,
            "EDAZ",
            clock_at("2026-12-03T08:00:00Z")
        )),
        ["EDDZYNYX A8001/26", "EDDZYNYX A8006/26"]
    );
    assert_eq!(
        keys(&airport_notams(
            &mut core,
            "EDAZ",
            clock_at("2026-12-09T12:00:00Z")
        )),
        [
            "EDDZYNYX A8001/26",
            "EDDZYNYX A8006/26",
            "EDDZYNYX A8033/26"
        ]
    );
    // In den nächsten 24 Stunden wirken am Ziel beide Zeitpläne.
    let destination = airport_notams(&mut core, "EDBM", clock(30.0));
    assert_eq!(
        keys(&destination),
        ["EDDZYNYX A8002/26", "EDDZYNYX A8004/26"]
    );
    assert!(destination.iter().all(|notam| !notam.minor()));
    // Am Samstag, 5.12., gelten die Betriebszeiten für Montag bis Freitag
    // nicht: Das NOTAM steht hinten.
    let saturday = airport_notams(&mut core, "EDBM", clock_at("2026-12-05T02:00:00Z"));
    assert_eq!(keys(&saturday), ["EDDZYNYX A8004/26", "EDDZYNYX A8002/26"]);
    assert_eq!(saturday[1].activity, Activity::OutsideSchedule);
    assert!(airport_notams(&mut core, "EDDH", clock(30.0)).is_empty());
    assert!(airport_notams(&mut core, "", clock(30.0)).is_empty());
}

/// ARS-001: Ein NOTAM, das ein Beschränkungsgebiet aktiviert, findet der
/// Kern über die Kennung im Text in den Navigationsdaten. Führt die Route
/// durch das Gebiet, sagt das NOTAM es. Aufgehobene Aktivierungen zählen
/// nicht; eine Kennung, die die Navigationsdaten nicht kennen, bleibt als
/// Kennung stehen.
#[test]
fn ars_001_restricted_area_activated_by_notam() {
    let mut core = planned_flight();
    let flight = flight_notams(&mut core, clock(30.0));

    let area = find(&flight.notams, "EDDZYNYX D8010/26");
    assert!(area.restricted && area.crosses_route);
    assert_eq!(area.areas, ["ED-R73C ALTENGRABOW NOTAM"]);
    assert_eq!(area.distance_nm, Some(0.0));
    assert_eq!(area.notes(), ["Die Route führt durch das Gebiet"]);
    // Der Ort für die Karte ist eine Ecke des Gebiets aus den
    // Navigationsdaten.
    let anchor = area.anchor.unwrap();
    assert!((52.0..52.3).contains(&anchor.lat()) && (12.1..12.5).contains(&anchor.lon()));

    // Die aufgehobene Aktivierung von ED-R73B und ihre Aufhebung fehlen.
    for gone in ["EDDZYNYX D8012/26", "EDDZYNYX D8013/26"] {
        assert!(!keys(&flight.notams).contains(&gone), "{gone}");
    }
    // ED-R50 liegt 45 NM nördlich: kein NOTAM zu diesem Flug.
    assert!(!keys(&flight.notams).contains(&"EDDZYNYX D8011/26"));

    // Ein Flug, der durch ED-R50 führt, bekommt dessen NOTAM und nicht das
    // von ED-R73C. Das Zeitfenster am 3.12. liegt in der Aktivierung.
    let mut north = self::core();
    route(
        &mut north,
        Command::EditRoute(RouteEdit::Append(WaypointRef::Position(
            LatLon::new(52.90, 12.80).unwrap(),
        ))),
    );
    route(
        &mut north,
        Command::EditRoute(RouteEdit::Append(WaypointRef::Position(
            LatLon::new(53.02, 13.40).unwrap(),
        ))),
    );
    let around = flight_notams(&mut north, clock_at("2026-12-03T06:00:00Z"));
    let meseberg = find(&around.notams, "EDDZYNYX D8011/26");
    assert_eq!(meseberg.areas, ["ED-R50 MESEBERG NOTAM"]);
    assert!(meseberg.restricted && meseberg.crosses_route);
    assert!(!keys(&around.notams).contains(&"EDDZYNYX D8010/26"));

    // Eine Kennung, die es in den Navigationsdaten nicht gibt, bleibt als
    // Kennung stehen; durchflogen ist das Gebiet damit nicht, denn seine
    // Grenze kennt der Kern nicht. Ein Gebiet gleicher Kennung an anderem
    // Ort zeichnet der Kern nicht.
    let mut odd = bare_core();
    odd.adopt_notam_file(
        &notam_file(
            FETCHED,
            vec![
                record(
                    "D9001/26 NOTAMN\nQ) EDWW/QRRCA/IV/BO /W /000/050/5208N01216E006\nA) EDWW \
                     B) 2612030700 C) 2612041500\nE) RESTRICTED AREA EDR999 ACTIVE.\nF) GND G) \
                     5000FT AMSL",
                ),
                record(
                    "D9002/26 NOTAMN\nQ) EDGG/QRRCA/IV/BO /W /000/050/4809N00900E006\nA) EDGG \
                     B) 2612030700 C) 2612041500\nE) RESTRICTED AREA EDR73C ACTIVE.\nF) GND G) \
                     5000FT AMSL",
                ),
                // Eine Abschaltung meldet kein aktives Gebiet.
                record(
                    "D9003/26 NOTAMN\nQ) EDWW/QRRCD/IV/BO /W /000/107/5208N01216E006\nA) EDWW \
                     B) 2612030700 C) 2612041500\nE) RESTRICTED AREA EDR73C (ALTENGRABOW) \
                     DEACTIVATED.\nF) GND G) 10700FT AMSL",
                ),
            ],
        ),
        "test",
        "erfunden",
    );
    append(&mut odd, "EDAZ");
    append(&mut odd, "EDBM");
    let odd_flight = flight_notams(&mut odd, clock_at("2026-12-03T08:00:00Z"));
    let unknown = find(&odd_flight.notams, "EDDZYNYX D9001/26");
    assert_eq!(unknown.areas, ["ED-R999"]);
    assert!(unknown.restricted && !unknown.crosses_route);
    let off = find(&odd_flight.notams, "EDDZYNYX D9003/26");
    assert!(!off.restricted);
    assert_eq!(off.areas, ["ED-R73C ALTENGRABOW NOTAM"]);
    // Das NOTAM mit der Kennung an anderem Ort nennt ein Gebiet, durch das
    // die Route führt: Im Zweifel zählt es zum Flug.
    let elsewhere = find(&odd_flight.notams, "EDDZYNYX D9002/26");
    assert_eq!(elsewhere.areas, ["ED-R73C"]);
    assert!(elsewhere.crosses_route);
    let map: Value = serde_json::from_str(&odd.notam_geojson(clock(30.0))).unwrap();
    let shapes: Vec<(&str, &str)> = map["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|feature| {
            (
                feature["properties"]["id"].as_str().unwrap(),
                feature["properties"]["shape"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        shapes,
        [
            ("D9001/26", "circle"),
            ("D9002/26", "circle"),
            ("D9003/26", "area")
        ]
    );
}

fn features(core: &Core, at: Clock) -> Vec<Value> {
    let map: Value = serde_json::from_str(&core.notam_geojson(at)).unwrap();
    assert_eq!(map["type"], "FeatureCollection");
    map["features"].as_array().unwrap().clone()
}

fn feature<'a>(features: &'a [Value], key: &str) -> &'a Value {
    features
        .iter()
        .find(|feature| feature["properties"]["key"] == key)
        .unwrap_or_else(|| panic!("{key} fehlt auf der Karte"))
}

/// NTM-003: Die Karte bekommt die Gebiete und Punkte der NOTAMs, die in den
/// nächsten 24 Stunden gelten: die Grenze aus den Navigationsdaten oder aus
/// dem Text, sonst den groben Kreis der Q-Zeile, ein Hindernis als Punkt.
/// NOTAMs eines Flugplatzes und gebietsweite stehen nicht auf der Karte.
#[test]
fn ntm_003_notams_on_the_map() {
    let core = core();
    let now = features(&core, clock(30.0));
    let mut on_map: Vec<(&str, &str)> = now
        .iter()
        .map(|feature| {
            (
                feature["properties"]["key"].as_str().unwrap(),
                feature["properties"]["shape"].as_str().unwrap(),
            )
        })
        .collect();
    on_map.sort_unstable();
    assert_eq!(
        on_map,
        [
            ("EDDZYNYX B8020/26", "area"),
            ("EDDZYNYX B8022/26", "area"),
            ("EDDZYNYX B8023/26", "area"),
            ("EDDZYNYX B8024/26", "circle"),
            ("EDDZYNYX B8025/26", "circle"),
            ("EDDZYNYX B8026/26", "area"),
            ("EDDZYNYX D8010/26", "area"),
            ("EDDZYNYX D8011/26", "area"),
            ("EDDZYNYX E8021/26", "point"),
            ("ETCZYOYX D8010/26", "area"),
        ]
    );

    // Das aktivierte Gebiet mit der Grenze aus den Navigationsdaten.
    let area = feature(&now, "EDDZYNYX D8010/26");
    assert_eq!(area["geometry"]["type"], "Polygon");
    let ring = area["geometry"]["coordinates"][0].as_array().unwrap();
    assert!(ring.len() >= 4);
    assert_eq!(ring.first(), ring.last());
    assert_eq!(area["properties"]["id"], "D8010/26");
    assert_eq!(area["properties"]["category"], "airspace");
    assert_eq!(area["properties"]["restricted"], true);
    assert_eq!(area["properties"]["ifr"], false);
    // Am 2.12. gilt es noch nicht, am 3.12. um 10:00 wirkt es, um 16:00
    // laut Zeitplan nicht.
    assert_eq!(area["properties"]["active"], false);
    let active = |time: &str| {
        feature(&features(&core, clock_at(time)), "EDDZYNYX D8010/26")["properties"]["active"]
            .clone()
    };
    assert_eq!(active("2026-12-03T10:00:00Z"), true);
    assert_eq!(active("2026-12-03T16:00:00Z"), false);

    // Der Kreis aus dem Text: 48 Ecken und der geschlossene Ring.
    let circle = feature(&now, "EDDZYNYX B8020/26");
    assert_eq!(
        circle["geometry"]["coordinates"][0]
            .as_array()
            .unwrap()
            .len(),
        49
    );
    assert_eq!(circle["properties"]["restricted"], false);
    // Das Vieleck aus dem Text mit seinen vier Ecken.
    let polygon = feature(&now, "EDDZYNYX B8022/26");
    assert_eq!(
        polygon["geometry"]["coordinates"][0],
        serde_json::json!([
            [12.433_333_333_333_334, 52.283_333_333_333_33],
            [12.566_666_666_666_666, 52.283_333_333_333_33],
            [12.566_666_666_666_666, 52.216_666_666_666_67],
            [12.433_333_333_333_334, 52.216_666_666_666_67],
            [12.433_333_333_333_334, 52.283_333_333_333_33]
        ])
    );
    // Das Hindernis als Punkt.
    let crane = feature(&now, "EDDZYNYX E8021/26");
    assert_eq!(crane["geometry"]["type"], "Point");
    assert_eq!(crane["properties"]["category"], "obstacle");
    assert_eq!(
        feature(&now, "EDDZYNYX B8025/26")["properties"]["ifr"],
        true
    );

    // Die Anzeige erfährt, wann sich das Bild geändert haben kann: mit
    // einem neuen Bestand und alle zehn Minuten.
    let stamp = core.display(clock(30.0)).notam_stamp;
    assert_eq!(core.display(clock(31.0)).notam_stamp, stamp);
    assert_ne!(core.display(clock(45.0)).notam_stamp, stamp);
    assert_ne!(bare_core().display(clock(30.0)).notam_stamp, stamp);
    // Ohne NOTAMs ist die Karte leer.
    assert!(features(&bare_core(), clock(30.0)).is_empty());
}

fn inspect(core: &mut Core, position: LatLon, at: Clock) -> ofd_core::moving_map::Inspection {
    let command = Command::InspectMap(InspectMap {
        position,
        radius: Distance::from_nm(1.0).unwrap(),
        clock: at,
    });
    match core.execute(command).unwrap() {
        Outcome::Inspected(inspection) => *inspection,
        other => panic!("{other:?}"),
    }
}

/// NTM-003: „Was ist hier“ nennt die NOTAMs, deren Gebiet am Ort liegt, mit
/// Quelle und Alter. NOTAMs, die nur einen Flugplatz betreffen, stehen
/// beim Flugplatz.
#[test]
fn ntm_003_notams_in_what_is_here() {
    let mut core = core();
    // Ein Ort in ED-R73C: auf der Route von EDAZ nach EDBM bei 31,6 NM.
    let inside = LatLon::new(52.1320, 12.3130).unwrap();
    let here = inspect(&mut core, inside, clock(30.0));
    assert!(
        here.airspaces
            .iter()
            .any(|found| found.airspace.name == "ED-R73C ALTENGRABOW NOTAM")
    );
    let area = find(&here.notams, "EDDZYNYX D8010/26");
    assert_eq!(area.distance_nm, Some(0.0));
    assert_eq!(area.relevance, NotamRelevance::Local);
    assert_eq!(
        here.notam_source.as_deref(),
        Some("Nachgestellt, Abruf vor 30 min")
    );
    // Der Kreis der Q-Zeile zur Funknavigationsanlage (25 NM) reicht auch
    // bis hierher. Das NOTAM für das ganze Fluginformationsgebiet hat kein
    // Gebiet und steht nicht hier; der Kreis des zeitweiligen
    // Beschränkungsgebiets endet knapp zwei Seemeilen entfernt.
    assert_eq!(
        keys(&here.notams),
        ["EDDZYNYX B8025/26", "EDDZYNYX D8010/26"]
    );

    // Am Flugplatz EDAZ stehen dessen NOTAMs nicht unter „Was ist hier“;
    // sie stehen beim Flugplatz.
    let field = LatLon::new(52.203_89, 13.16).unwrap();
    let at_field = inspect(&mut core, field, clock(30.0));
    assert!(!keys(&at_field.notams).iter().any(|key| key.contains("A80")));

    // Weit weg von allem: keine NOTAMs, die Quelle steht trotzdem da.
    let sea = inspect(&mut core, LatLon::new(54.5, 7.5).unwrap(), clock(30.0));
    assert!(sea.notams.is_empty());
    assert!(sea.notam_source.is_some());
    // Ohne geladene NOTAMs gibt es keine Quelle zu nennen.
    let without = inspect(&mut bare_core(), inside, clock(30.0));
    assert!(without.notams.is_empty());
    assert_eq!(without.notam_source, None);
}

/// BRF-004: Die Zeile „NOTAMs“ in „Briefing“ zählt, was zum Flug
/// gehört. Führt die Route durch ein per NOTAM gemeldetes Sperr- oder
/// Beschränkungsgebiet, ist sie ein Problem; sonst ein Hinweis. „In
/// Ordnung“ ist sie nie, und sie sagt in jedem Zustand, dass sie keine
/// Flugberatung ersetzt. Ohne Route, ohne NOTAMs und mit veralteten NOTAMs
/// ist sie „nicht geprüft“.
#[test]
fn brf_004_notam_row() {
    use BriefingState::{NotChecked, Notice, Problem};

    // Ohne Route.
    let mut core = core();
    let (state, reason, target) = notam_row(&mut core, clock(30.0));
    assert_eq!(state, NotChecked);
    assert_eq!(reason, format!("Keine Route. {NO_NOTAM_BRIEFING}"));
    assert_eq!(target, BriefingTarget::Route);

    // Der gedachte Flug führt durch das aktivierte ED-R73C.
    let mut core = planned_flight();
    let (state, reason, target) = notam_row(&mut core, clock(30.0));
    assert_eq!(state, Problem);
    assert_eq!(target, BriefingTarget::Notams);
    assert_eq!(
        reason,
        "Die Route führt durch ein per NOTAM gemeldetes Sperr- oder Beschränkungsgebiet: \
         ED-R73C ALTENGRABOW NOTAM (D8010/26). 11 NOTAMs zum Flug: Start 2, Ziel 1, entlang \
         der Route 6, gebietsweit 2, dazu 3, die voraussichtlich nicht betreffen. \
         Nachgestellt, Abruf vor 30 min. Ersetzt keine Flugberatung"
    );

    // Am Samstag, 5.12., ist das Gebiet nicht mehr aktiviert: ein Hinweis,
    // kein „in Ordnung“. Die Betriebszeiten am Ziel gelten für Montag bis
    // Freitag und zählen an diesem Tag zu dem, was nicht betrifft.
    fly(&mut core, Some("2026-12-05T10:00:00Z"));
    let (state, reason, _) = notam_row(&mut core, clock(30.0));
    assert_eq!(state, Notice);
    assert_eq!(
        reason,
        "6 NOTAMs zum Flug: Start 2, entlang der Route 2, gebietsweit 2, dazu 3, die \
         voraussichtlich nicht betreffen. Nachgestellt, Abruf vor 30 min. Ersetzt keine \
         Flugberatung"
    );

    // Ohne Abflugzeit sagt die Zeile, für welchen Zeitraum sie geprüft hat.
    fly(&mut core, None);
    let (state, reason, _) = notam_row(&mut core, clock(30.0));
    assert_eq!(state, Problem);
    assert!(
        reason.contains(". Ohne Abflugzeit für die nächsten 24 Stunden geprüft. Nachgestellt"),
        "{reason}"
    );

    // Veraltete NOTAMs prüfen nichts.
    let (state, reason, target) = notam_row(&mut core, clock(13.0 * 60.0));
    assert_eq!(state, NotChecked);
    assert_eq!(target, BriefingTarget::Notams);
    assert_eq!(
        reason,
        "Die geladenen NOTAMs sind veraltet: Nachgestellt, Abruf vor 13 h 00 min, veraltet. \
         Ersetzt keine Flugberatung"
    );

    // Ein Flug im Südwesten: Nur das NOTAM für das ganze Gebiet erreicht
    // ihn.
    let mut south = self::core();
    append(&mut south, "EDFE");
    append(&mut south, "EDFZ");
    let (state, reason, _) = notam_row(&mut south, clock(30.0));
    assert_eq!(state, Notice);
    assert_eq!(
        reason,
        "1 NOTAM zum Flug: gebietsweit 1. Ohne Abflugzeit für die nächsten 24 Stunden \
         geprüft. Nachgestellt, Abruf vor 30 min. Ersetzt keine Flugberatung"
    );

    // Ein Flug, zu dem es kein NOTAM gibt: auch dann nur ein Hinweis, denn
    // ob die Quelle alle NOTAMs liefert, ist nicht nachgewiesen.
    let local: Vec<NotamRecord> = records()
        .into_iter()
        .filter(|record| !record.text.contains("B8027/26"))
        .collect();
    let mut south = bare_core();
    south.adopt_notam_file(&notam_file(FETCHED, local), "2026-12-02.0900", "erfunden");
    append(&mut south, "EDFE");
    append(&mut south, "EDFZ");
    let (state, reason, _) = notam_row(&mut south, clock(30.0));
    assert_eq!(state, Notice);
    assert_eq!(
        reason,
        "Keine NOTAMs zu Start, Ziel und Route gefunden; ob die Quelle alle NOTAMs liefert, \
         ist nicht nachgewiesen. Ohne Abflugzeit für die nächsten 24 Stunden geprüft. \
         Nachgestellt, Abruf vor 30 min. Ersetzt keine Flugberatung"
    );

    // Ohne geladene NOTAMs.
    let mut unloaded = bare_core();
    append(&mut unloaded, "EDAZ");
    append(&mut unloaded, "EDBM");
    let (state, reason, target) = notam_row(&mut unloaded, clock(30.0));
    assert_eq!(state, NotChecked);
    assert_eq!(target, BriefingTarget::Notams);
    assert_eq!(reason, format!("Keine NOTAMs geladen. {NO_NOTAM_BRIEFING}"));

    // Die Zeile steht in der Liste und hat Kennung und Namen.
    assert_eq!(BriefingTopic::Notams.code(), "notams");
    assert_eq!(BriefingTopic::Notams.to_string(), "NOTAMs");
    assert!(BriefingTopic::ALL.contains(&BriefingTopic::Notams));
}
