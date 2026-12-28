//! Nachweise für M7b im Kern: PHASE-001 bis PHASE-006 (Bereiche nach
//! Flugphase, Rollen, Abheben und Aufsetzen), PHASE-008 (nächste Zone),
//! PHASE-009 (nach dem Flug) und SIM-002 (Simulation eines ganzen Flugs).
//!
//! Lufträume und Flugplätze sind der Export von openAIP für DE vom
//! 28.11.2026 aus `fixtures/openaip/` (CC BY-NC 4.0). Das Gelände der
//! Testpakete ist erfunden. Die Flüge sind simuliert; was der Kern an
//! ihnen erkennt, wird gegen die Zeiten gehalten, zu denen die Simulation
//! abhebt und aufsetzt. Gegen die ICAO-Karte und das Luftfahrthandbuch hat
//! Lufträume und Frequenzen noch niemand gehalten.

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
use ofd_alerts::AlertLevel;
use ofd_core::phase::STANDSTILL_BEFORE_OFFER;
use ofd_core::sim::{SimulatedFlight, Stage, pattern_at_schoenhagen, whole_flight};
use ofd_core::{
    AlertMonitoring, Clock, Command, Core, CoreError, DataCell, DataStatus, DisplayState,
    FlightReport, Layer, LogbookView, MenuEntry, Message, MessageAction, MessageKind, MessageTone,
    NextZone, Outcome, PackageKind, Page, Phase, PhaseChange, PlanPage, PlanPrimary, PlanRoute,
    PlanStep, PlanView, PlannedStop, RouteEdit, Sheet, SheetHeight, WaypointRef, fields_over_sheet,
    fit_over_sheet,
};
use ofd_flight::PositionFix;
use ofd_geo::LatLon;
use ofd_navdata::{
    AirspaceKind, CalendarDate, Manifest, NavData, NavStore, PackageSource, TerrainBuilder,
    TerrainTile, UtcTime, openaip, public_key, sign_package,
};
use ofd_units::{AltitudeAmsl, Distance, Qnh, Speed, TrueCourse};

/// Geheimer Testschlüssel; schützt nichts.
const TEST_KEY: [u8; 32] = [5; 32];
/// Sekunden seit 1970 am 29.11.2026 um 10:33:52 UTC.
const UNIX_2026_11_29: f64 = 1_795_948_432.0;
/// Dieselbe Uhrzeit als Sekunden des Tages.
const SECONDS_OF_DAY: f64 = 10.0 * 3600.0 + 33.0 * 60.0 + 52.0;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn date(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

fn ll(lat: f64, lon: f64) -> LatLon {
    LatLon::new(lat, lon).unwrap()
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

/// Signiert die Dateien `files` in `directory` als Paket.
fn seal(directory: &Path, version: &str, sources: Vec<PackageSource>, files: &[&str]) {
    let manifest =
        Manifest::describe(directory, "DE", version, date("2026-11-29"), sources, files).unwrap();
    sign_package(directory, &manifest, &TEST_KEY).unwrap();
}

/// Höhe des erfundenen Geländes in Schönhagen in Metern.
const FIELD_M: f64 = 30.0;

/// Ablage mit den echten Navigationsdaten und einem erfundenen Gelände: ein
/// Gradfeld um Berlin, 4 mal 4 Zellen; Zeile r von Süd und Spalte c von West
/// haben die Höhe 30 + 10·r + c Meter. Schönhagen liegt in der Zelle unten
/// links.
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
    builder
        .set_tile(52, 13, TerrainTile::Heights(terrain_heights()))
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

fn terrain_heights() -> Vec<i16> {
    (0..4)
        .flat_map(|row| (0..4).map(move |col| 30 + 10 * row + col))
        .collect()
}

/// Das erfundene Gelände, wie die Ablage es führt.
fn terrain_at(position: LatLon) -> Option<AltitudeAmsl> {
    let (row, col) = (
        ((position.lat() - 52.0) * 4.0).floor(),
        ((position.lon() - 13.0) * 4.0).floor(),
    );
    ((0.0..4.0).contains(&row) && (0.0..4.0).contains(&col))
        .then(|| AltitudeAmsl::from_m(30.0 + 10.0 * row + col).unwrap())
}

fn start(root: &Path) -> Core {
    Core::start_trusting(root, &[public_key(&TEST_KEY)]).unwrap()
}

fn clock(seconds: f64) -> Clock {
    Clock::from_seconds(seconds, UNIX_2026_11_29 + seconds).unwrap()
}

fn at(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

/// Sekunden auf der monotonen Uhr des Tests zu einer Uhrzeit dieses Tages.
fn seconds_of(utc: UtcTime) -> f64 {
    assert_eq!(utc.date(), date("2026-11-29"));
    f64::from(utc.seconds_of_day()) - SECONDS_OF_DAY
}

fn done(core: &mut Core, command: Command) {
    assert_eq!(core.execute(command), Ok(Outcome::Done));
}

fn set_phase(core: &mut Core, phase: Phase, confirmed: bool, time: f64) -> PhaseChange {
    let command = Command::SetPhase {
        phase,
        confirmed,
        clock: clock(time),
    };
    match core.execute(command).unwrap() {
        Outcome::Phase(change) => change,
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

fn restore(core: &mut Core, snapshot: &str, time: f64) -> Result<Outcome, CoreError> {
    core.execute(Command::RestoreSession {
        snapshot: snapshot.to_owned(),
        clock: clock(time),
    })
}

/// Ein Fix am Platz Schönhagen, `east_m` Meter östlich des Bezugspunkts.
fn fix(time: f64, east_m: f64, speed_kt: f64, height_m: f64) -> PositionFix {
    let position = ofd_geo::direct(
        ll(52.2036, 13.1586),
        TrueCourse::from_degrees(90.0).unwrap(),
        Distance::from_m(east_m).unwrap(),
    )
    .unwrap();
    PositionFix {
        position,
        gnss_altitude: Some(AltitudeAmsl::from_m(FIELD_M + height_m).unwrap()),
        track: (speed_kt > 0.0).then(|| TrueCourse::from_degrees(90.0).unwrap()),
        ground_speed: Some(Speed::from_kt(speed_kt).unwrap()),
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: at(time),
    }
}

/// Meldet Fixe im Sekundentakt von `from` bis `to` mit `speed_kt` nach
/// Osten und liefert den Stand am Ende.
fn drive(
    core: &mut Core,
    way_m: &mut f64,
    from: u32,
    to: u32,
    speed_kt: f64,
    height_m: f64,
) -> DisplayState {
    for second in from..=to {
        *way_m += speed_kt * 1852.0 / 3600.0;
        let time = f64::from(second);
        // Die App nennt dem Kern in jedem Takt die Uhr.
        let _ = core.display(clock(time));
        done(
            core,
            Command::ReportPosition(fix(time, *way_m, speed_kt, height_m)),
        );
    }
    core.display(clock(f64::from(to)))
}

/// PHASE-001: Der Bereich ist Zustand im Kern. Er beginnt mit Planen,
/// wechselt nur über Commands und steht in jedem Stand der Anzeige.
#[test]
fn phase_001_phase_is_state_changed_by_commands() {
    let mut core = core();
    assert_eq!(core.phase(), Phase::Plan);
    let state = core.display(clock(1.0));
    assert_eq!(state.phase.phase, Phase::Plan);
    assert_eq!(state.phase.content, Phase::Plan.content());
    assert!(!state.phase.moving && !state.phase.offer_end);
    assert_eq!(state.phase.flight, None);
    assert_eq!(state.phase.last_flight, None);

    assert_eq!(
        set_phase(&mut core, Phase::Fly, false, 2.0),
        PhaseChange::Set(Phase::Fly)
    );
    let state = core.display(clock(2.0));
    assert_eq!(state.phase.phase, Phase::Fly);
    assert_eq!(state.phase.content, Phase::Fly.content());
    // „Flug starten“ beginnt keinen Flug: Der beginnt mit dem Losrollen.
    assert_eq!(state.phase.flight, None);

    // Derselbe Bereich noch einmal ist kein Fehler.
    assert_eq!(
        set_phase(&mut core, Phase::Fly, false, 3.0),
        PhaseChange::Set(Phase::Fly)
    );
    assert_eq!(
        set_phase(&mut core, Phase::Debrief, false, 4.0),
        PhaseChange::Set(Phase::Debrief)
    );
    assert_eq!(core.display(clock(4.0)).phase.phase, Phase::Debrief);
    assert_eq!(
        set_phase(&mut core, Phase::Plan, false, 5.0),
        PhaseChange::Set(Phase::Plan)
    );
    // Ohne Flug gibt es nach dem Flug nichts zu zeigen.
    assert_eq!(core.display(clock(5.0)).phase.last_flight, None);
}

/// PHASE-001: Der Bereich übersteht einen Neustart der App, im Flug samt
/// den Zeiten des Flugs. Ein unlesbarer Stand ändert nichts.
#[test]
fn phase_001_phase_survives_a_restart() {
    for phase in Phase::ALL {
        let mut core = core();
        set_phase(&mut core, phase, false, 1.0);
        let snapshot = core.session_snapshot(clock(2.0)).unwrap();
        let mut restarted = self::core();
        assert_eq!(
            restore(&mut restarted, &snapshot, 60.0),
            Ok(Outcome::Phase(PhaseChange::Set(phase)))
        );
        assert_eq!(restarted.display(clock(60.0)).phase.phase, phase);
    }

    // Im Flug: rollen, abheben, zehn Minuten fliegen.
    let mut core = start(&library("phase-001-restart"));
    let mut way = 0.0;
    drive(&mut core, &mut way, 0, 20, 0.0, 0.0);
    drive(&mut core, &mut way, 21, 50, 14.0, 0.0);
    drive(&mut core, &mut way, 51, 70, 50.0, 0.0);
    let before = drive(&mut core, &mut way, 71, 670, 90.0, 400.0);
    let flying = before.phase.flight.unwrap();
    assert_eq!(before.phase.phase, Phase::Fly);
    assert!(flying.times.airborne);
    let snapshot = core.session_snapshot(clock(670.0)).unwrap();

    // Fünf Minuten später startet die App neu, noch ohne Position.
    let mut restarted = start(&library("phase-001-restarted"));
    assert_eq!(
        restore(&mut restarted, &snapshot, 970.0),
        Ok(Outcome::Phase(PhaseChange::Set(Phase::Fly)))
    );
    let state = restarted.display(clock(970.0));
    assert_eq!(state.phase.phase, Phase::Fly);
    assert!(state.ownship.is_none());
    // Das Flugzeug gilt weiter als in der Luft: Heraus geht es nur mit
    // Bestätigung.
    assert!(state.phase.moving);
    assert_eq!(
        set_phase(&mut restarted, Phase::Plan, false, 971.0),
        PhaseChange::ConfirmationNeeded {
            wanted: Phase::Plan
        }
    );
    let resumed = state.phase.flight.unwrap();
    assert!(resumed.times.airborne);
    assert_eq!(resumed.takeoff, flying.takeoff);
    assert_eq!(resumed.off_block, flying.off_block);
    // Die Flugzeit zählt über die Lücke weiter.
    let gap = resumed.times.flight_time.as_secs_f64() - flying.times.flight_time.as_secs_f64();
    assert!((gap - 300.0).abs() <= 1.0, "{gap}");

    // Weiterfliegen und landen: Die Zeiten laufen fort, das Aufsetzen wird
    // erkannt.
    let mut clock_s = 971;
    for (seconds, speed, height) in [(120, 90.0, 400.0), (20, 40.0, 0.0), (140, 0.0, 0.0)] {
        drive(
            &mut restarted,
            &mut way,
            clock_s,
            clock_s + seconds - 1,
            speed,
            height,
        );
        clock_s += seconds;
    }
    let state = restarted.display(clock(f64::from(clock_s)));
    let landed = state.phase.flight.unwrap();
    assert_eq!((landed.times.takeoffs, landed.times.landings), (1, 1));
    assert!(!landed.times.airborne);
    let flown = landed.times.flight_time.as_secs_f64() - resumed.times.flight_time.as_secs_f64();
    assert!((flown - 121.0).abs() <= 4.0, "{flown}");
    assert!(state.phase.offer_end);

    // Ein Stand von gestern ist kein Neustart im Flug: Die App beginnt mit
    // Planen, und der Flug von damals steht als beendet da.
    let mut next_day = self::core();
    restore(&mut next_day, &snapshot, 670.0 + 7.0 * 3600.0).unwrap();
    let state = next_day.display(clock(670.0 + 7.0 * 3600.0));
    assert_eq!(state.phase.phase, Phase::Plan);
    assert_eq!(state.phase.flight, None);
    assert!(!state.phase.moving);
    let old = state.phase.last_flight.unwrap();
    assert_eq!(old.times.flight_time, flying.times.flight_time);
    assert!(!old.times.airborne);
    assert!(old.ended.is_some());

    // Unlesbares wird abgelehnt und ändert nichts.
    let mut core = self::core();
    set_phase(&mut core, Phase::Debrief, false, 1.0);
    for text in [
        "",
        "{}",
        "kein JSON",
        r#"{"format":99,"phase":"plan","saved_unix":0}"#,
        r#"{"format":1,"phase":"flug","saved_unix":0}"#,
    ] {
        assert!(
            matches!(
                restore(&mut core, text, 2.0),
                Err(CoreError::Snapshot { .. })
            ),
            "{text}"
        );
        assert_eq!(core.phase(), Phase::Debrief, "{text}");
    }
}

/// PHASE-002: Sobald das Flugzeug rollt (über 10 kt für 5 s), wechselt der
/// Kern zu Flug, aus jedem Bereich. Gehen mit dem Gerät und Sprünge
/// der Ortung im Stand wechseln nichts.
#[test]
fn phase_002_rolling_switches_to_fly() {
    let mut core = start(&library("phase-002"));
    let mut way = 0.0;
    // Stehen und mit dem Gerät in der Hand zum Flugzeug gehen.
    let state = drive(&mut core, &mut way, 0, 60, 0.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Plan);
    let state = drive(&mut core, &mut way, 61, 360, 3.5, 0.0);
    assert_eq!(state.phase.phase, Phase::Plan);
    assert_eq!(state.phase.flight, None);
    assert!(!state.phase.moving);

    // Die Ortung springt im Stand: einzelne Fixe 400 m daneben mit 80 kt.
    for second in 361..=600 {
        // Der letzte Fix vor dem Losrollen ist ein ruhiger.
        let jump = second % 15 == 0 && second < 600;
        let time = f64::from(second);
        let _ = core.display(clock(time));
        let shown = fix(
            time,
            way + if jump { 400.0 } else { 0.0 },
            if jump { 80.0 } else { 0.0 },
            0.0,
        );
        done(&mut core, Command::ReportPosition(shown));
        assert_eq!(core.phase(), Phase::Plan, "{second}");
    }

    // Losrollen mit 12 kt: nach vier Sekunden noch Planen, nach fünf
    // Fliegen.
    let state = drive(&mut core, &mut way, 601, 605, 12.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Plan);
    let state = drive(&mut core, &mut way, 606, 606, 12.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Fly);
    assert!(state.phase.moving);
    // Der Flug beginnt mit dem Losrollen, nicht erst mit dem Wechsel.
    let flight = state.phase.flight.unwrap();
    assert_eq!(seconds_of(flight.off_block.unwrap()), 601.0);
    assert_eq!(flight.times.block_time, at(5.0));
    assert!(!flight.simulated);

    // Auch aus „Nachbereitung“ heraus: stehen, Flug beenden, wieder rollen.
    drive(&mut core, &mut way, 607, 640, 0.0, 0.0);
    assert_eq!(
        set_phase(&mut core, Phase::Debrief, false, 641.0),
        PhaseChange::Set(Phase::Debrief)
    );
    let state = drive(&mut core, &mut way, 641, 700, 0.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Debrief);
    let state = drive(&mut core, &mut way, 701, 720, 15.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Fly);
    // Das ist ein neuer Flug.
    assert_eq!(
        seconds_of(state.phase.flight.unwrap().off_block.unwrap()),
        701.0
    );
}

/// Was ein simulierter Flug im Kern ergibt, Sekunde für Sekunde.
struct Recorded {
    /// Der Stand zu jeder Sekunde ab dem Beginn der Simulation.
    states: Vec<DisplayState>,
    /// Wann die Simulation abhebt (`true`) und aufsetzt (`false`), in
    /// Sekunden.
    contacts: Vec<(f64, bool)>,
    /// Wann sie zum Stehen kommt.
    stopped: f64,
}

/// UX-045: Wechselt die App in den Bereich Flug, folgt die Karte wieder dem
/// Flugzeug, auch wenn der Pilot sie in der Planung verschoben hat: auf
/// einen Tipp und von selbst beim Losrollen. Verschiebt er sie im Flug,
/// bleibt sie stehen, bis er „Zentrieren“ tippt.
#[test]
fn ux_045_the_map_follows_again_when_the_flight_begins() {
    // Auf einen Tipp („Flug“ im Menü, „Flug starten“).
    let mut core = core();
    assert!(core.display(clock(0.0)).follow);
    done(&mut core, Command::SetFollow(false));
    assert!(!core.display(clock(1.0)).follow);
    set_phase(&mut core, Phase::Fly, false, 2.0);
    assert!(core.display(clock(2.0)).follow);
    // Im Flug verschoben: Das bleibt, auch wenn derselbe Bereich noch
    // einmal gewählt wird.
    done(&mut core, Command::SetFollow(false));
    set_phase(&mut core, Phase::Fly, false, 3.0);
    assert!(!core.display(clock(3.0)).follow);

    // Von selbst beim Losrollen.
    let mut core = start(&library("ux-045-folgen"));
    done(&mut core, Command::SetFollow(false));
    let mut way = 0.0;
    let standing = drive(&mut core, &mut way, 0, 20, 0.0, 0.0);
    assert_eq!(standing.phase.phase, Phase::Plan);
    assert!(!standing.follow);
    let rolling = drive(&mut core, &mut way, 21, 50, 14.0, 0.0);
    assert_eq!(rolling.phase.phase, Phase::Fly);
    assert!(rolling.follow);
}

/// Lässt die Simulation eines ganzen Flugs im Kern laufen, `after` Sekunden
/// über ihr Ende hinaus.
fn record(core: &mut Core, truth: &SimulatedFlight, after: u32) -> Recorded {
    let _ = core.display(clock(0.0));
    done(core, Command::SimulateFlight { time: at(0.0) });
    let stopped = truth.duration().unwrap().as_secs_f64();
    let seconds = stopped.ceil() as u32 + after;
    let states = (0..=seconds)
        .map(|second| {
            let time = f64::from(second);
            done(core, Command::AdvanceSimulation { time: at(time) });
            core.display(clock(time))
        })
        .collect();
    Recorded {
        states,
        contacts: truth
            .ground_contacts()
            .into_iter()
            .map(|(time, liftoff)| (time.as_secs_f64(), liftoff))
            .collect(),
        stopped,
    }
}

/// Die simulierten Platzrunden in Schönhagen mit Touch-and-go, einmal
/// gerechnet für alle Nachweise, die sie brauchen.
fn pattern() -> &'static Recorded {
    static RUN: OnceLock<Recorded> = OnceLock::new();
    RUN.get_or_init(|| {
        let truth =
            pattern_at_schoenhagen(AltitudeAmsl::from_m(FIELD_M).unwrap(), at(0.0)).unwrap();
        record(&mut start(&library("phase-pattern")), &truth, 200)
    })
}

/// PHASE-003: Zwei Platzrunden mit Touch-and-go. Vom Losrollen an bleibt
/// die App im Bereich Flug, auch am Boden beim Touch-and-go und im
/// Stand danach. „Flug beenden“ bietet sie erst an, wenn das Flugzeug nach
/// der Landung zwei Minuten steht.
#[test]
fn phase_003_pattern_and_touch_and_go_stay_in_fly() {
    let run = pattern();
    assert_eq!(
        run.contacts.iter().map(|(_, up)| *up).collect::<Vec<_>>(),
        [true, false, true, false]
    );
    let first_fly = run
        .states
        .iter()
        .position(|state| state.phase.phase == Phase::Fly)
        .unwrap();
    // Die Simulation steht zehn Sekunden und rollt dann los; fünf Sekunden
    // über 10 kt später ist die App im Bereich Flug.
    assert!((14..=20).contains(&first_fly), "{first_fly}");
    assert!(
        run.states[..first_fly]
            .iter()
            .all(|state| state.phase.phase == Phase::Plan)
    );
    for (second, state) in run.states.iter().enumerate().skip(first_fly) {
        assert_eq!(state.phase.phase, Phase::Fly, "{second}");
    }

    // Kein Angebot vor dem Ende, auch nicht beim Touch-and-go.
    let offered = run
        .states
        .iter()
        .position(|state| state.phase.offer_end)
        .unwrap();
    let expected = run.stopped + STANDSTILL_BEFORE_OFFER.as_secs_f64();
    assert!(
        (offered as f64 - expected).abs() <= 8.0,
        "{offered} statt {expected}"
    );
    for (second, state) in run.states.iter().enumerate().skip(offered) {
        assert!(state.phase.offer_end, "{second}");
    }
}

/// PHASE-004: Der Kern erkennt Abheben und Aufsetzen der simulierten
/// Platzrunden auf 10 s genau. Das Touch-and-go zählt als Landung und
/// beendet den Flug nicht; Block- und Flugzeit stimmen.
#[test]
fn phase_004_takeoff_and_landing_of_the_pattern() {
    let run = pattern();
    let [
        (liftoff, true),
        (touch, false),
        (go, true),
        (landing, false),
    ] = run.contacts[..]
    else {
        panic!("{:?}", run.contacts);
    };
    let flight_at = |second: usize| run.states[second].phase.flight.unwrap();

    // Kurz nach dem ersten Abheben.
    let climbing = flight_at(liftoff as usize + 30);
    assert!(climbing.times.airborne);
    assert_eq!((climbing.times.takeoffs, climbing.times.landings), (1, 0));
    let seen = seconds_of(climbing.takeoff.unwrap());
    assert!((seen - liftoff).abs() <= 10.0, "{seen} statt {liftoff}");

    // Nach dem Touch-and-go: eine Landung, und derselbe Flug läuft weiter.
    let again = flight_at(go as usize + 30);
    assert!(again.times.airborne);
    assert_eq!((again.times.takeoffs, again.times.landings), (2, 1));
    let seen = seconds_of(again.landing.unwrap());
    assert!((seen - touch).abs() <= 10.0, "{seen} statt {touch}");
    assert_eq!(again.takeoff, climbing.takeoff);
    assert_eq!(again.off_block, climbing.off_block);
    // Am Boden war das Flugzeug dabei weniger als eine Viertelminute.
    assert!(go - touch < 15.0);

    // Am Ende.
    let end = run.states.last().unwrap().phase.flight.unwrap();
    assert!(!end.times.airborne && !end.times.takeoff_unseen);
    assert_eq!((end.times.takeoffs, end.times.landings), (2, 2));
    let seen = seconds_of(end.landing.unwrap());
    assert!((seen - landing).abs() <= 10.0, "{seen} statt {landing}");
    let flown = (touch - liftoff) + (landing - go);
    let flight_time = end.times.flight_time.as_secs_f64();
    assert!(
        (flight_time - flown).abs() <= 20.0,
        "{flight_time} statt {flown}"
    );
    // Blockzeit: vom Losrollen nach zehn Sekunden Stand bis zum Stillstand.
    let block_time = end.times.block_time.as_secs_f64();
    let block = run.stopped - 10.0;
    assert!(
        (block_time - block).abs() <= 10.0,
        "{block_time} statt {block}"
    );
    let rolled = seconds_of(end.off_block.unwrap());
    assert!((rolled - 10.0).abs() <= 6.0, "{rolled}");
    let parked = seconds_of(end.on_block.unwrap());
    assert!(
        (parked - run.stopped).abs() <= 10.0,
        "{parked} statt {}",
        run.stopped
    );
    // Der Flug stammt aus der Simulation, und so steht es da.
    assert!(end.simulated);
}

/// Ein Flug mit Zwischenstopp, in der Ablage mit Gelände: von Schönhagen
/// 20 km nach Osten, fünf Minuten stehen, 20 km weiter. Das erfundene
/// Gelände steigt auf dem Weg von 30 auf 32 m.
fn stopover() -> SimulatedFlight {
    let field = ll(52.2036, 13.1586);
    let east = |meters: f64| {
        ofd_geo::direct(
            field,
            TrueCourse::from_degrees(90.0).unwrap(),
            Distance::from_m(meters).unwrap(),
        )
        .unwrap()
    };
    let step = |meters: f64, knots: f64, altitude: AltitudeAmsl, on_ground: bool| Stage::Move {
        distance: Distance::from_m(meters).unwrap(),
        speed: Speed::from_kt(knots).unwrap(),
        altitude,
        on_ground,
    };
    let hop = |stages: &mut Vec<Stage>, from: AltitudeAmsl, to: AltitudeAmsl| {
        let cruise = AltitudeAmsl::from_m(to.as_m() + 500.0).unwrap();
        stages.extend([
            step(400.0, 60.0, from, true),
            step(5000.0, 100.0, cruise, false),
            step(8000.0, 100.0, cruise, false),
            step(6000.0, 60.0, to, false),
            step(400.0, 12.0, to, true),
            step(180.0, 12.0, to, true),
            step(20.0, 0.0, to, true),
        ]);
    };
    let grounds = [0.0, 20_000.0, 40_000.0].map(|meters| terrain_at(east(meters)).unwrap());
    assert_eq!(
        grounds.map(|ground| ground.as_m().round()),
        [30.0, 31.0, 32.0]
    );
    let mut stages = vec![Stage::Hold {
        duration: Duration::from_secs(20),
    }];
    hop(&mut stages, grounds[0], grounds[1]);
    stages.push(Stage::Hold {
        duration: Duration::from_secs(300),
    });
    hop(&mut stages, grounds[1], grounds[2]);
    SimulatedFlight::staged(vec![field, east(40_000.0)], grounds[0], &stages, at(0.0)).unwrap()
}

/// PHASE-003: Ein Zwischenstopp und ein Ausfall der Position ändern den
/// Bereich nicht. Im Stopp bietet die App nach zwei Minuten „Flug beenden“
/// an; rollt das Flugzeug weiter, verschwindet das Angebot, und derselbe
/// Flug läuft weiter. Ohne Position bleibt die App im Bereich Flug und
/// verlangt für den Wechsel eine Bestätigung.
#[test]
fn phase_003_stopover_and_position_loss_stay_in_fly() {
    let flight = stopover();
    let contacts: Vec<f64> = flight
        .ground_contacts()
        .into_iter()
        .map(|(time, _)| time.as_secs_f64())
        .collect();
    let [liftoff, landing, second_liftoff, second_landing] = contacts[..] else {
        panic!("{contacts:?}");
    };
    let end = flight.duration().unwrap().as_secs_f64();
    let mut core = start(&library("phase-003-stopover"));
    let mut states = Vec::new();
    // Zwei Minuten ohne Position mitten im zweiten Flug.
    let lost = (second_liftoff + 60.0)..(second_liftoff + 180.0);
    for second in 0..=(end.ceil() as u32 + 150) {
        let time = f64::from(second);
        let _ = core.display(clock(time));
        if lost.contains(&time) {
            if time == lost.start {
                done(
                    &mut core,
                    Command::ReportPositionUnavailable { time: at(time) },
                );
            }
            // Mitten im Ausfall: kein Wechsel ohne Bestätigung.
            if time == lost.start + 60.0 {
                assert!(core.display(clock(time)).ownship.is_none());
                assert_eq!(
                    set_phase(&mut core, Phase::Plan, false, time),
                    PhaseChange::ConfirmationNeeded {
                        wanted: Phase::Plan
                    }
                );
                assert_eq!(
                    set_phase(&mut core, Phase::Debrief, false, time),
                    PhaseChange::ConfirmationNeeded {
                        wanted: Phase::Debrief
                    }
                );
            }
        } else {
            done(
                &mut core,
                Command::ReportPosition(flight.fix_at(at(time)).unwrap()),
            );
        }
        states.push(core.display(clock(time)));
    }

    let first_fly = states
        .iter()
        .position(|state| state.phase.phase == Phase::Fly)
        .unwrap();
    assert!((24..=30).contains(&first_fly), "{first_fly}");
    for (second, state) in states.iter().enumerate().skip(first_fly) {
        assert_eq!(state.phase.phase, Phase::Fly, "{second}");
    }

    // Das Angebot: nur im Stopp ab zwei Minuten Stillstand und am Ende.
    let stop_starts = second_liftoff - 300.0 - 400.0 / (30.0 * 1852.0 / 3600.0);
    let offers: Vec<usize> = states
        .iter()
        .enumerate()
        .filter(|(_, state)| state.phase.offer_end)
        .map(|(second, _)| second)
        .collect();
    let in_stop: Vec<usize> = offers
        .iter()
        .copied()
        .filter(|second| (*second as f64) < second_liftoff)
        .collect();
    let first = *in_stop.first().unwrap() as f64;
    assert!(
        (first - (stop_starts + 120.0)).abs() <= 15.0,
        "{first} statt {}",
        stop_starts + 120.0
    );
    // Mit dem Weiterrollen ist es weg, bis zum Stillstand am Ende.
    let last = *in_stop.last().unwrap() as f64;
    assert!(last < second_liftoff - 15.0, "{last}");
    assert!(
        offers.iter().all(
            |second| (*second as f64) < second_liftoff - 15.0 || (*second as f64) > end + 110.0
        )
    );
    assert!(states.last().unwrap().phase.offer_end);

    // Ohne Position: kein Flugzeugsymbol, aber weiter Fliegen und weiter
    // „in Bewegung“.
    let dark = &states[(lost.start + 60.0) as usize];
    assert!(dark.ownship.is_none());
    assert_eq!(dark.phase.phase, Phase::Fly);
    assert!(dark.phase.moving);
    assert!(dark.phase.flight.unwrap().times.airborne);

    // Ein Flug, zwei Landungen; die Flugzeit läuft über den Ausfall weiter,
    // und der Zwischenstopp gehört zur Blockzeit.
    let flight = states.last().unwrap().phase.flight.unwrap();
    assert_eq!((flight.times.takeoffs, flight.times.landings), (2, 2));
    let flown = (landing - liftoff) + (second_landing - second_liftoff);
    let flight_time = flight.times.flight_time.as_secs_f64();
    assert!(
        (flight_time - flown).abs() <= 20.0,
        "{flight_time} statt {flown}"
    );
    let block_time = flight.times.block_time.as_secs_f64();
    assert!(
        (block_time - (end - 20.0)).abs() <= 10.0,
        "{block_time} statt {}",
        end - 20.0
    );
    assert!((seconds_of(flight.takeoff.unwrap()) - liftoff).abs() <= 10.0);
    assert!((seconds_of(flight.landing.unwrap()) - second_landing).abs() <= 10.0);
    assert!(!flight.simulated);
}

/// Ein Fix auf dem Weg von Westen in die Kontrollzone Leipzig: auf 51,42°
/// Nord mit Kurs Ost und 100 kt, `before_m` Meter vor der Westgrenze der
/// Zone.
fn towards_leipzig(before_m: f64, time: f64, altitude_ft: Option<f64>) -> PositionFix {
    // Die Westgrenze liegt auf dieser Breite bei 11,9845° Ost; ein Grad
    // Länge sind dort 69 540 m.
    let lon = 11.9845 - before_m / 69_540.0;
    PositionFix {
        position: ll(51.42, lon),
        gnss_altitude: altitude_ft.map(|feet| AltitudeAmsl::from_ft(feet).unwrap()),
        track: Some(TrueCourse::from_degrees(90.0).unwrap()),
        ground_speed: Some(Speed::from_kt(100.0).unwrap()),
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: at(time),
    }
}

/// Ein Fix zwei Kilometer hinter der Westgrenze der Kontrollzone Leipzig,
/// am Boden, immer am selben Ort: wie die Ortung im Haus, die im Stand eine
/// Geschwindigkeit nennt.
fn resting_in_leipzig(time: f64, speed_kt: f64, accuracy_m: f64) -> PositionFix {
    PositionFix {
        ground_speed: Some(Speed::from_kt(speed_kt).unwrap()),
        horizontal_accuracy: Distance::from_m(accuracy_m).unwrap(),
        ..towards_leipzig(-2000.0, time, Some(450.0))
    }
}

/// ALR-012: In Planung und Nachbereitung ruht die Luftraumwarnung, solange
/// das Flugzeug nicht rollt oder fliegt. Vor dieser Regel stand auf dem
/// iPad am Schreibtisch, mitten in einem Beschränkungsgebiet, in der
/// Planung immer wieder für eine Sekunde „Warnung · Im Luftraum ·
/// bestätigt“ und schob die Seite hin und her (Rückmeldung vom iPad,
/// 27.12.2026). Im Bereich Flug gilt dieselbe Folge von Fixen wie bisher.
#[test]
fn alr_012_airspace_alerts_rest_while_planning_on_the_ground() {
    // Eine halbe Minute lang nennt die Ortung 12 kt ohne Weg. Das ist kein
    // Rollen (PHASE-002), für die Vorausschau aber schnell genug.
    let run = |phase: Phase| {
        let mut core = core();
        (0..=30)
            .map(|second| {
                let time = f64::from(second);
                done(
                    &mut core,
                    Command::ReportPosition(resting_in_leipzig(time, 12.0, 5.0)),
                );
                assert_eq!(
                    set_phase(&mut core, phase, false, time),
                    PhaseChange::Set(phase)
                );
                core.display(clock(time))
            })
            .collect::<Vec<DisplayState>>()
    };
    for phase in [Phase::Plan, Phase::Debrief] {
        for (second, state) in run(phase).iter().enumerate() {
            assert_eq!(state.phase.phase, phase, "{phase:?} {second}");
            assert!(!state.phase.moving, "{phase:?} {second}");
            assert!(state.alerts.is_empty(), "{phase:?} {second}");
            assert!(
                state.messages.iter().all(|message| !message.is_airspace()),
                "{phase:?} {second}"
            );
            assert_eq!(state.alert_sounds, 0, "{phase:?} {second}");
            // Kein Hinweis, dass nicht überwacht wird: Im Stand ist das
            // der gewöhnliche Zustand.
            assert!(!state.alert_monitoring.needs_notice());
        }
    }
    // Im Bereich Flug steht die Zone da, sobald die Bewegung anhält
    // (ALR-011), und als bekannt: Das Flugzeug ist in ihr losgerollt.
    let flying = run(Phase::Fly);
    let last = flying.last().unwrap();
    assert_eq!(last.alert_monitoring, AlertMonitoring::Active);
    let alert = &last.alerts.first().unwrap().alert;
    assert!(alert.inside && alert.acknowledged);
    assert!(last.messages.iter().any(Message::is_airspace));

    // Rollt oder fliegt das Flugzeug, warnt die App in jedem Bereich. Das
    // prüft PHASE-005 mit einem ganzen Flug in die Zone. Hier der Fall, in
    // dem die App das Rollen nicht erkennen kann, weil die Ortung zu
    // ungenau ist (PHASE-002): Ein Fix mit Fluggeschwindigkeit reicht.
    for phase in [Phase::Plan, Phase::Debrief] {
        let mut core = core();
        let mut warned = false;
        for second in 0..=120 {
            let time = f64::from(second);
            let before = 6000.0 - time * 100.0 * 1852.0 / 3600.0;
            let fix = PositionFix {
                horizontal_accuracy: Distance::from_m(250.0).unwrap(),
                ..towards_leipzig(before, time, Some(2000.0))
            };
            done(&mut core, Command::ReportPosition(fix));
            assert_eq!(
                set_phase(&mut core, phase, false, time),
                PhaseChange::Set(phase)
            );
            let state = core.display(clock(time));
            // Die App hält das Flugzeug für stehend und warnt trotzdem.
            assert!(!state.phase.moving, "{phase:?} {second}");
            assert_eq!(
                state.alert_monitoring,
                AlertMonitoring::Active,
                "{phase:?} {second}"
            );
            warned |= state
                .alerts
                .iter()
                .any(|display| display.alert.level == AlertLevel::Warning);
        }
        assert!(warned, "{phase:?}");
    }
}

/// PHASE-005: Dieselbe Folge von Positionen löst in jedem Bereich dieselben
/// Warnungen zur selben Zeit aus. Position und nächste Zone sind in jedem
/// Bereich dieselben, und die Zeiten des Flugs laufen beim Planen wie beim
/// Fliegen. Der Wechsel nach „Nachbereitung“ ist „Flug beenden“; dort
/// läuft deshalb kein Flug, die Warnungen aber unverändert.
#[test]
fn phase_005_phase_changes_no_warning() {
    /// Was der Kern in einer Sekunde zeigt, ohne den Bereich.
    struct Shown {
        alerts: Vec<(String, AlertLevel, bool, Option<Duration>)>,
        sounds: u64,
        position: Option<LatLon>,
        flight: Option<FlightReport>,
        next_zone: Option<NextZone>,
    }
    let run = |phase: Phase| {
        let mut core = core();
        let mut shown = Vec::new();
        // 20 km vor der Zone beginnen und fünf Minuten in sie hineinfliegen;
        // nach einer Minute bestätigt der Pilot.
        for second in 0..=700 {
            let time = f64::from(second);
            let before = 20_000.0 - time * 100.0 * 1852.0 / 3600.0;
            done(
                &mut core,
                Command::ReportPosition(towards_leipzig(before, time, Some(2000.0))),
            );
            // Der Pilot stellt die App in jeder Sekunde in diesen Bereich,
            // auch nachdem sie beim Losrollen von selbst gewechselt hat.
            assert_eq!(
                set_phase(&mut core, phase, true, time),
                PhaseChange::Set(phase)
            );
            if second == 300 {
                core.execute(Command::AcknowledgeAlerts { airspace: None })
                    .unwrap();
            }
            let state = core.display(clock(time));
            assert_eq!(state.phase.phase, phase, "{second}");
            shown.push(Shown {
                alerts: state
                    .alerts
                    .iter()
                    .map(|display| {
                        (
                            display.title.clone(),
                            display.alert.level,
                            display.alert.acknowledged,
                            display.alert.time_to_entry,
                        )
                    })
                    .collect(),
                sounds: state.alert_sounds,
                position: state.ownship.map(|ownship| ownship.position),
                flight: state.phase.flight,
                next_zone: state.next_zone,
            });
        }
        shown
    };
    let planning = run(Phase::Plan);
    // Der Flug führt wirklich durch alle Stufen bis in die Zone.
    let levels: Vec<AlertLevel> = planning
        .iter()
        .filter_map(|shown| shown.alerts.first().map(|alert| alert.1))
        .collect();
    for level in [AlertLevel::Notice, AlertLevel::Caution, AlertLevel::Warning] {
        assert!(levels.contains(&level), "{level:?}");
    }
    assert!(planning.last().unwrap().sounds >= 1);
    assert!(planning.iter().all(|shown| shown.position.is_some()));
    // Der Flug läuft auch im Bereich Planung mit.
    let flight = planning.last().unwrap().flight.unwrap();
    assert!(flight.times.airborne);
    assert!(flight.times.flight_time >= at(690.0));

    for phase in [Phase::Fly, Phase::Debrief] {
        let other = run(phase);
        assert_eq!(other.len(), planning.len());
        for (second, (shown, wanted)) in other.iter().zip(&planning).enumerate() {
            assert_eq!(shown.alerts, wanted.alerts, "{phase} bei {second} s");
            assert_eq!(shown.sounds, wanted.sounds, "{phase} bei {second} s");
            assert_eq!(shown.position, wanted.position, "{phase} bei {second} s");
            assert_eq!(shown.next_zone, wanted.next_zone, "{phase} bei {second} s");
            if phase == Phase::Fly {
                assert_eq!(shown.flight, wanted.flight, "{phase} bei {second} s");
            } else {
                assert_eq!(shown.flight, None, "{phase} bei {second} s");
            }
        }
    }
}

/// PHASE-006: Aus dem Bereich Flug heraus verlangt der Wechsel eine
/// Bestätigung, solange sich das Flugzeug bewegt. Im Stand geht er ohne.
/// Nach einem bestätigten Wechsel im Rollen bleibt die App, wo der Pilot
/// sie hingestellt hat, bis das Flugzeug neu losrollt.
#[test]
fn phase_006_leaving_fly_needs_confirmation_while_moving() {
    let mut core = start(&library("phase-006"));
    let mut way = 0.0;
    drive(&mut core, &mut way, 0, 10, 0.0, 0.0);
    // Im Stand von Hand zu Flug und zurück: ohne Bestätigung.
    assert_eq!(
        set_phase(&mut core, Phase::Fly, false, 10.0),
        PhaseChange::Set(Phase::Fly)
    );
    assert_eq!(
        set_phase(&mut core, Phase::Plan, false, 10.0),
        PhaseChange::Set(Phase::Plan)
    );

    let state = drive(&mut core, &mut way, 11, 30, 14.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Fly);
    assert!(state.phase.moving);
    for wanted in [Phase::Plan, Phase::Debrief] {
        assert_eq!(
            set_phase(&mut core, wanted, false, 30.0),
            PhaseChange::ConfirmationNeeded { wanted }
        );
        assert_eq!(core.phase(), Phase::Fly);
    }
    // Der Flug läuft dabei unverändert weiter.
    assert!(core.display(clock(30.0)).phase.flight.is_some());
    assert_eq!(
        set_phase(&mut core, Phase::Plan, true, 30.0),
        PhaseChange::Set(Phase::Plan)
    );
    // Weiterrollen ist kein neues Losrollen: Die App springt nicht zurück.
    let state = drive(&mut core, &mut way, 31, 120, 14.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Plan);
    assert!(state.phase.moving);
    // Aus Planen heraus braucht es nie eine Bestätigung.
    assert_eq!(
        set_phase(&mut core, Phase::Debrief, false, 120.0),
        PhaseChange::Set(Phase::Debrief)
    );
    assert_eq!(
        set_phase(&mut core, Phase::Plan, false, 120.0),
        PhaseChange::Set(Phase::Plan)
    );

    // Ein kurzer Halt am Rollhalt, dann weiter: immer noch dasselbe Rollen.
    drive(&mut core, &mut way, 121, 126, 0.0, 0.0);
    let state = drive(&mut core, &mut way, 127, 160, 14.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Plan);
    // Nach einem richtigen Halt ist das nächste Losrollen ein neues.
    let state = drive(&mut core, &mut way, 161, 200, 0.0, 0.0);
    assert!(!state.phase.moving);
    let state = drive(&mut core, &mut way, 201, 220, 14.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Fly);
}

/// Die Zeile „Nächste Zone“ nach einem Fix. Die Warnungen sind dabei
/// bestätigt: Solange das Banner denselben Luftraum unbestätigt zeigt,
/// tritt die Zeile zurück.
fn zone(core: &mut Core, fix: PositionFix) -> Option<NextZone> {
    let time = fix.time.as_secs_f64();
    let _ = core.display(clock(time));
    done(core, Command::ReportPosition(fix));
    core.execute(Command::AcknowledgeAlerts { airspace: None })
        .unwrap();
    core.display(clock(time)).next_zone
}

/// Die Zeile nach einem Fix, ohne die Warnungen zu bestätigen.
fn zone_beside_banner(core: &mut Core, fix: PositionFix) -> Option<NextZone> {
    let time = fix.time.as_secs_f64();
    let _ = core.display(clock(time));
    done(core, Command::ReportPosition(fix));
    core.display(clock(time)).next_zone
}

fn flying(lat: f64, lon: f64, track: f64, altitude_ft: f64, time: f64) -> PositionFix {
    PositionFix {
        position: ll(lat, lon),
        gnss_altitude: Some(AltitudeAmsl::from_ft(altitude_ft).unwrap()),
        track: Some(TrueCourse::from_degrees(track).unwrap()),
        ground_speed: Some(Speed::from_kt(100.0).unwrap()),
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: at(time),
    }
}

/// PHASE-008: Die Zeile nennt den nächsten Luftraum auf Kurs und Flughöhe,
/// in dem etwas zu tun ist, mit Zeit bis zum Eintritt, Rufname und
/// Frequenz.
#[test]
fn phase_008_next_zone_ahead_with_time_and_frequency() {
    let mut core = core();
    // 20 km vor der Kontrollzone Leipzig mit 100 kt: 389 s.
    let ahead = zone(&mut core, towards_leipzig(20_000.0, 10.0, Some(2000.0))).unwrap();
    let NextZone::Ahead {
        airspace,
        title,
        time,
        distance,
        contact,
    } = &ahead
    else {
        panic!("{ahead:?}");
    };
    assert_eq!(title, "CTR LEIPZIG");
    assert_eq!(airspace.kind, AirspaceKind::Ctr);
    assert!((distance.as_m() - 20_000.0).abs() < 60.0, "{distance}");
    assert!((time.as_secs_f64() - 388.8).abs() < 2.0, "{time:?}");
    assert_eq!(ahead.headline(), "CTR LEIPZIG in 6 min");
    // Derselbe Turm wie in der Warnung (ALR-010).
    let contact = contact.clone().unwrap();
    assert_eq!(contact.callsign, "LEIPZIG TOWER SOUTH");
    assert_eq!(contact.airport.as_deref(), Some("EDDP"));
    assert_eq!(
        ahead.contact_text().as_deref(),
        Some("LEIPZIG TOWER SOUTH 121,105")
    );
    // Zwischen zwei Fixen läuft die Zeit herunter.
    let later = core.display(clock(11.5)).next_zone.unwrap();
    let NextZone::Ahead { time: left, .. } = later else {
        panic!("{later:?}");
    };
    assert!((time.as_secs_f64() - left.as_secs_f64() - 1.5).abs() < 1e-6);
    // Ohne neuen Fix verschwindet die Zeile mit der Position.
    assert_eq!(core.display(clock(20.0)).next_zone, None);

    // Wird es eng, übernimmt das Warnbanner: 2,5 km vor der Zone zeigt es
    // die Warnung mit demselben Turm, und die Zeile tritt zurück.
    assert_eq!(
        zone_beside_banner(&mut core, towards_leipzig(2500.0, 400.0, Some(2000.0))),
        None
    );
    let state = core.display(clock(400.0));
    assert_eq!(state.alerts[0].title, "CTR LEIPZIG");
    assert!(!state.alerts[0].alert.acknowledged);
    assert_eq!(state.alerts[0].contact, Some(contact));
    // Nach dem Bestätigen ist das Banner nur noch eine schmale Zeile; die
    // Zeile „Nächste Zone“ nennt Luftraum und Frequenz wieder.
    core.execute(Command::AcknowledgeAlerts { airspace: None })
        .unwrap();
    let state = core.display(clock(400.5));
    let near = state.next_zone.unwrap();
    assert_eq!(state.alerts[0].alert.airspace, *near.airspace().unwrap());
    assert_eq!(state.alerts[0].contact.as_ref(), near.contact());
    assert_eq!(near.headline(), "CTR LEIPZIG in unter 1 min");

    // Das Beispiel aus dem Vorschlag: die RMZ Bautzen mit ihrer Frequenz am
    // Luftraum.
    let rmz = zone(&mut core, flying(51.19, 14.25, 90.0, 2000.0, 500.0)).unwrap();
    assert_eq!(rmz.headline(), "RMZ EDAB in 2 min");
    assert_eq!(
        rmz.contact_text().as_deref(),
        Some("BAUTZEN INFORMATION 120,605")
    );
    assert_eq!(rmz.contact().unwrap().airport, None);
}

/// PHASE-008: Auf die Flughöhe kommt es an. Deutlich über oder unter einem
/// Luftraum steht er nicht da; ohne Höhe oder ohne QNH steht da, was in
/// Frage kommt.
#[test]
fn phase_008_next_zone_respects_the_altitude() {
    let mut core = core();
    core.execute(Command::SetQnh(Some(Qnh::from_hpa(1013.0).unwrap())))
        .unwrap();
    // In 2000 ft liegt der Luftraum D über Leipzig (ab 2500 ft) klar
    // darüber: Die Zeile nennt die Kontrollzone dahinter.
    let low = zone(&mut core, towards_leipzig(20_000.0, 10.0, Some(2000.0))).unwrap();
    assert_eq!(low.headline(), "CTR LEIPZIG in 6 min");
    // In 5000 ft liegt die Kontrollzone klar darunter, der Luftraum D
    // nicht.
    let middle = zone(&mut core, towards_leipzig(20_000.0, 30.0, Some(5000.0))).unwrap();
    assert_eq!(middle.headline(), "Luftraum D LEIPZIG in 1 min");
    assert_eq!(
        middle.contact_text().as_deref(),
        Some("MUENCHEN RADAR 126,175")
    );
    // In 9500 ft, bei diesem QNH Flugfläche 95, liegt beides darunter. Hier
    // oben ist die TMZ Leipzig (FL 75 bis FL 100), und das Flugzeug ist
    // schon darin.
    let high = zone(&mut core, towards_leipzig(20_000.0, 50.0, Some(9500.0))).unwrap();
    assert_eq!(high.headline(), "In TMZ-EDDP");
    // Ohne Höhe vom Empfänger: der Luftraum, der zuerst kommt.
    let unknown = zone(&mut core, towards_leipzig(20_000.0, 70.0, None)).unwrap();
    assert_eq!(unknown.headline(), "Luftraum D LEIPZIG in 1 min");

    // Ohne QNH lässt sich 9500 ft nicht sicher mit Flugflächen vergleichen,
    // und so steht es da.
    core.execute(Command::SetQnh(None)).unwrap();
    let unsure = zone(&mut core, towards_leipzig(20_000.0, 90.0, Some(9500.0))).unwrap();
    assert_eq!(unsure.headline(), "Bei TMZ-EDDP, Höhe nicht vergleichbar");
    assert_eq!(
        unsure.contact_text().as_deref(),
        Some("MUENCHEN RADAR 126,175")
    );
}

/// PHASE-008: Ohne Zone nennt die Zeile die FIS-Frequenz des Sektors, in
/// dem das Flugzeug fliegt. Fehlt eine Frequenz in den Daten, steht das da,
/// und es wird keine geraten.
#[test]
fn phase_008_fis_frequency_and_missing_frequencies() {
    let mut core = core();
    // Über Mecklenburg in 2500 ft: kein Luftraum voraus.
    let fis = zone(&mut core, flying(53.6, 12.3, 90.0, 2500.0, 10.0)).unwrap();
    let NextZone::Fis {
        airspace, contact, ..
    } = &fis
    else {
        panic!("{fis:?}");
    };
    assert_eq!(airspace.kind, AirspaceKind::FisSector);
    assert_eq!(fis.headline(), "FIS LANGEN");
    assert_eq!(
        fis.contact_text().as_deref(),
        Some("LANGEN INFORMATION 132,650")
    );
    // Die Frequenz steht in der Quelle an genau diesem Sektor.
    let contact = contact.clone().unwrap();
    assert_eq!(contact.origin, airspace.origin);
    assert!(
        airspace
            .frequencies
            .iter()
            .any(|frequency| frequency.frequency == contact.frequency)
    );
    // Über dem Alpenrand ist es ein anderer Sektor mit anderer Frequenz.
    let alps = zone(&mut core, flying(47.7, 11.5, 180.0, 6500.0, 20.0)).unwrap();
    assert_eq!(alps.headline(), "ALPINE AREA FIS LANGEN");
    assert_eq!(
        alps.contact_text().as_deref(),
        Some("LANGEN INFORMATION 126,950")
    );

    // Der Luftraum C über Frankfurt trägt in der Quelle keine Frequenz, und
    // zu einem Flugplatz gehört er nicht.
    let frankfurt = zone(&mut core, flying(50.0, 8.0, 90.0, 2500.0, 30.0)).unwrap();
    assert_eq!(frankfurt.headline(), "Luftraum C FRANKFURT in 3 min");
    assert_eq!(frankfurt.contact(), None);
    assert_eq!(
        frankfurt.contact_text().as_deref(),
        Some("Frequenz nicht in den Daten")
    );
    // In der Kontrollzone Hamburg liegen zwei Flugplätze mit Turm: keine
    // Angabe statt einer geratenen.
    let hamburg = zone(&mut core, flying(53.63, 9.55, 90.0, 1500.0, 40.0)).unwrap();
    assert_eq!(hamburg.headline(), "CTR HAMBURG in 6 min");
    assert_eq!(hamburg.contact(), None);
    assert_eq!(
        hamburg.contact_text().as_deref(),
        Some("Frequenz nicht in den Daten")
    );
    // Ein Beschränkungsgebiet ohne Frequenz.
    let kummersdorf = zone(&mut core, flying(52.1, 13.15, 90.0, 2000.0, 50.0)).unwrap();
    assert_eq!(
        kummersdorf.headline(),
        "ED-R56 KUMMERSDORF MON-FRI in 4 min"
    );
    assert_eq!(kummersdorf.contact(), None);

    // Außerhalb der Daten gibt es keinen Sektor, und das steht da.
    let abroad = zone(&mut core, flying(48.85, 2.35, 90.0, 2500.0, 60.0)).unwrap();
    assert_eq!(abroad, NextZone::NoFis);
    assert_eq!(abroad.headline(), "Kein FIS-Sektor in den Daten");
    assert_eq!(abroad.contact_text(), None);

    // Jeder der 13 FIS-Sektoren im Bestand nennt eine Frequenz.
    let sectors: Vec<_> = germany()
        .airspaces
        .iter()
        .filter(|airspace| airspace.kind == AirspaceKind::FisSector)
        .collect();
    assert_eq!(sectors.len(), 13);
    assert!(sectors.iter().all(|sector| !sector.frequencies.is_empty()));
}

/// PHASE-008: Im Stand und in einem Luftraum ohne weiteren voraus nennt die
/// Zeile den Luftraum, in dem das Flugzeug ist. Ohne Position und ohne
/// Navigationsdaten gibt es keine Zeile.
#[test]
fn phase_008_inside_a_zone_and_without_position() {
    // Mit Gelände: Die RMZ reicht bis 1000 ft über Grund, hier 1098 ft.
    let mut core = start(&library("phase-008-darin"));
    // Am Boden in Schönhagen, in der RMZ.
    let mut parked = flying(52.2036, 13.1586, 70.0, 131.0, 10.0);
    parked.ground_speed = Some(Speed::ZERO);
    parked.track = None;
    let inside = zone(&mut core, parked).unwrap();
    assert!(matches!(inside, NextZone::Inside { .. }), "{inside:?}");
    assert_eq!(inside.headline(), "In RMZ EDAZ");
    assert_eq!(
        inside.contact_text().as_deref(),
        Some("SCHOENHAGEN INFORMATION 131,155")
    );
    // Dieselbe Stelle in 1800 ft, über der RMZ und unter dem Luftraum C
    // über Berlin: FIS.
    let mut over = flying(52.2036, 13.1586, 70.0, 1800.0, 20.0);
    over.ground_speed = Some(Speed::ZERO);
    over.track = None;
    let above = zone(&mut core, over).unwrap();
    assert!(matches!(above, NextZone::Fis { .. }));
    assert_eq!(above.headline(), "FIS LANGEN");

    // Der Empfänger meldet sich ab.
    done(
        &mut core,
        Command::ReportPositionUnavailable { time: at(21.0) },
    );
    assert_eq!(core.display(clock(21.0)).next_zone, None);

    // Ohne Navigationsdaten.
    let mut empty = Core::start(&library("phase-008-leer").join("gibt-es-nicht")).unwrap();
    assert_eq!(
        zone(&mut empty, flying(52.2036, 13.1586, 90.0, 2000.0, 10.0)),
        None
    );
}

/// PHASE-008: Fliegt das Flugzeug an einer Grenze entlang, flackert die
/// Zeile nicht: Sie wechselt erst, wenn sechs Sekunden lang dasselbe gilt.
/// Ein Luftraum voraus steht sofort da.
#[test]
fn phase_008_line_settles_before_it_changes() {
    // Mit Gelände: Die RMZ reicht bis 1000 ft über Grund, hier 1098 ft.
    let mut core = start(&library("phase-008-ruhe"));
    // Über Schönhagen im Stand der Geschwindigkeit nach, abwechselnd tief in
    // der RMZ und in 1800 ft zwischen ihr und dem Luftraum C über Berlin,
    // alle zwei Sekunden.
    let hover = |altitude_ft: f64, time: f64| {
        let mut fix = flying(52.2036, 13.1586, 90.0, altitude_ft, time);
        fix.ground_speed = Some(Speed::ZERO);
        fix.track = None;
        fix
    };
    let mut time = 10.0;
    let first = zone(&mut core, hover(500.0, time)).unwrap();
    assert_eq!(first.headline(), "In RMZ EDAZ");
    for step in 0..14 {
        time += 2.0;
        let altitude = if step % 2 == 0 { 1800.0 } else { 500.0 };
        let shown = zone(&mut core, hover(altitude, time)).unwrap();
        assert_eq!(shown.headline(), "In RMZ EDAZ", "{time}");
    }
    // Jetzt bleibt es oben: nach sechs Sekunden wechselt die Zeile.
    for (after, expected) in [
        (0.0, "In RMZ EDAZ"),
        (2.0, "In RMZ EDAZ"),
        (4.0, "In RMZ EDAZ"),
        (6.0, "FIS LANGEN"),
    ] {
        let shown = zone(&mut core, hover(1800.0, time + 2.0 + after)).unwrap();
        assert_eq!(shown.headline(), expected, "{after}");
    }
    time += 8.0;
    // Ein Luftraum voraus wartet nicht: 15 km westlich mit Kurs auf die RMZ.
    let ahead = zone(&mut core, flying(52.2036, 12.93, 90.0, 1000.0, time + 2.0)).unwrap();
    assert!(matches!(ahead, NextZone::Ahead { .. }), "{ahead:?}");
    assert_eq!(ahead.headline(), "RMZ EDAZ in 1 min");
}

/// PHASE-008: Fliegt das Flugzeug knapp unter einem Luftraum, sagt die
/// Zeile das, statt ihn zu verschweigen oder „in“ zu behaupten.
#[test]
fn phase_008_just_below_a_zone() {
    let mut core = core();
    let hover = |altitude_ft: f64, time: f64| {
        let mut fix = flying(50.0, 9.0, 90.0, altitude_ft, time);
        fix.ground_speed = Some(Speed::ZERO);
        fix.track = None;
        fix
    };
    // Östlich von Frankfurt liegt nur der Luftraum C ab 3500 ft darüber.
    let inside = zone(&mut core, hover(4000.0, 10.0)).unwrap();
    assert_eq!(inside.headline(), "In Luftraum C FRANKFURT");
    let below = zone(&mut core, hover(3400.0, 30.0)).unwrap();
    assert_eq!(below.headline(), "Knapp unter Luftraum C FRANKFURT");
    assert_eq!(
        below.contact_text().as_deref(),
        Some("Frequenz nicht in den Daten")
    );
    // 500 ft darunter ist er kein Thema mehr.
    let clear = zone(&mut core, hover(3000.0, 50.0)).unwrap();
    assert!(matches!(clear, NextZone::Fis { .. }), "{clear:?}");
    // Ohne Höhe vom Empfänger lässt es sich nicht sagen.
    let mut blind = hover(2000.0, 70.0);
    blind.gnss_altitude = None;
    let unclear = zone(&mut core, blind).unwrap();
    assert_eq!(
        unclear.headline(),
        "Bei Luftraum C FRANKFURT, Höhe nicht vergleichbar"
    );
}

/// PHASE-009: Nach „Flug beenden“ steht der Flug mit Flugzeit und Strecke
/// da, und ein neuer kann beginnen.
#[test]
fn phase_009_summary_after_the_flight() {
    let run = pattern();
    let mut core = start(&library("phase-009"));
    let _ = core.display(clock(0.0));
    done(&mut core, Command::SimulateFlight { time: at(0.0) });
    let end = run.states.len() as u32 - 1;
    for second in 0..=end {
        done(
            &mut core,
            Command::AdvanceSimulation {
                time: at(f64::from(second)),
            },
        );
    }
    let time = f64::from(end);
    let before = core.display(clock(time));
    assert!(before.phase.offer_end);
    let running = before.phase.flight.unwrap();
    // Im Stand braucht „Flug beenden“ keine Bestätigung.
    assert_eq!(
        set_phase(&mut core, Phase::Debrief, false, time),
        PhaseChange::Set(Phase::Debrief)
    );
    let state = core.display(clock(time));
    assert_eq!(state.phase.phase, Phase::Debrief);
    assert!(state.phase.content.flight_summary);
    assert_eq!(state.phase.flight, None);
    assert!(!state.phase.offer_end);
    let summary = state.phase.last_flight.unwrap();
    assert_eq!(summary.times, running.times);
    assert_eq!(seconds_of(summary.ended.unwrap()), time);
    assert!(summary.simulated);
    assert_eq!((summary.times.takeoffs, summary.times.landings), (2, 2));

    // Flugzeit und Strecke gegen die Simulation: Zwischen Abheben und
    // Aufsetzen legt sie zweimal die Platzrunde zurück.
    let [(liftoff, _), (touch, _), (go, _), (landing, _)] = run.contacts[..] else {
        panic!("{:?}", run.contacts);
    };
    let flown_s = (touch - liftoff) + (landing - go);
    assert!((summary.times.flight_time.as_secs_f64() - flown_s).abs() <= 20.0);
    let truth = pattern_at_schoenhagen(AltitudeAmsl::from_m(FIELD_M).unwrap(), at(0.0)).unwrap();
    let mut flown_m = 0.0;
    for (from, to) in [(liftoff, touch), (go, landing)] {
        let mut last = truth.fix_at(at(from)).unwrap().position;
        let mut second = from;
        while second < to {
            second = (second + 1.0).min(to);
            let position = truth.fix_at(at(second)).unwrap().position;
            flown_m += ofd_geo::distance(last, position).unwrap().as_m();
            last = position;
        }
    }
    let shown = summary.times.flown.as_m();
    assert!(
        (shown - flown_m).abs() / flown_m < 0.03,
        "{shown} statt {flown_m}"
    );
    // Die Strecke in Bewegung enthält das Rollen und ist länger.
    assert!(summary.times.moved > summary.times.flown);

    // Ein simulierter Flug wird nicht gesichert.
    assert_eq!(core.session_snapshot(clock(time)), None);
    // Nach dem Ausschalten der Simulation steht der Bereich im Stand, der
    // Flug von eben bleibt bis zum nächsten sichtbar.
    done(
        &mut core,
        Command::SetSimulation {
            on: false,
            time: at(time + 1.0),
        },
    );
    let state = core.display(clock(time + 1.0));
    assert_eq!(state.phase.phase, Phase::Debrief);
    assert_eq!(state.phase.last_flight, Some(summary));
}

/// PHASE-009: Ein echter Flug übersteht mit seiner Zusammenfassung einen
/// Neustart der App.
#[test]
fn phase_009_summary_survives_a_restart() {
    let mut core = start(&library("phase-009-restart"));
    let mut way = 0.0;
    drive(&mut core, &mut way, 0, 20, 0.0, 0.0);
    drive(&mut core, &mut way, 21, 50, 14.0, 0.0);
    drive(&mut core, &mut way, 51, 70, 50.0, 0.0);
    drive(&mut core, &mut way, 71, 670, 90.0, 400.0);
    drive(&mut core, &mut way, 671, 700, 30.0, 0.0);
    let state = drive(&mut core, &mut way, 701, 900, 0.0, 0.0);
    assert!(state.phase.offer_end);
    set_phase(&mut core, Phase::Debrief, false, 900.0);
    let summary = core.display(clock(900.0)).phase.last_flight.unwrap();
    assert!(!summary.simulated);
    assert!((summary.times.flight_time.as_secs_f64() - 600.0).abs() <= 10.0);
    assert!((summary.times.flown.as_nm() - 15.0).abs() < 0.3);

    let snapshot = core.session_snapshot(clock(901.0)).unwrap();
    let mut restarted = self::core();
    restore(&mut restarted, &snapshot, 5000.0).unwrap();
    let state = restarted.display(clock(5000.0));
    assert_eq!(state.phase.phase, Phase::Debrief);
    assert_eq!(state.phase.flight, None);
    let restored = state.phase.last_flight.unwrap();
    assert_eq!(restored.times.flight_time, summary.times.flight_time);
    assert_eq!(restored.times.landings, 1);
    assert_eq!(restored.takeoff, summary.takeoff);
    assert_eq!(restored.landing, summary.landing);
    assert_eq!(restored.ended, summary.ended);
    assert!((restored.times.flown.as_m() - summary.times.flown.as_m()).abs() < 1e-6);
}

fn plan(core: &mut Core, waypoints: &[&str]) {
    let command = Command::PlanRoute(PlanRoute {
        waypoints: waypoints
            .iter()
            .map(|text| WaypointRef::parse(text).unwrap())
            .collect(),
    });
    assert!(matches!(
        core.execute(command).unwrap(),
        Outcome::RoutePlanned(_)
    ));
}

/// SIM-002: Die Simulation eines ganzen Flugs fliegt die geplante Route von
/// Stand zu Stand: stehen, rollen, abheben, steigen, Reiseflug, sinken,
/// aufsetzen, ausrollen, stehen. Der Kern erkennt daran Abheben und
/// Aufsetzen auf 10 s.
#[test]
fn sim_002_whole_flight_along_the_route() {
    let mut core = start(&library("sim-002"));
    core.execute(Command::SetPlannedAltitude(Some(
        AltitudeAmsl::from_ft(3000.0).unwrap(),
    )))
    .unwrap();
    // Von Schönhagen nach Strausberg; beide liegen im erfundenen Gelände.
    plan(&mut core, &["EDAZ", "EDAY"]);
    let route = core.route().unwrap().clone();
    let points = route.route.positions();
    let (start, goal) = (points[0], points[1]);
    let truth = whole_flight(
        points,
        &terrain_at,
        AltitudeAmsl::SEA_LEVEL,
        AltitudeAmsl::SEA_LEVEL,
        AltitudeAmsl::from_ft(3000.0).unwrap(),
        Speed::from_kt(100.0).unwrap(),
        at(0.0),
    )
    .unwrap();
    let run = record(&mut core, &truth, 30);
    let [(liftoff, true), (landing, false)] = run.contacts[..] else {
        panic!("{:?}", run.contacts);
    };

    // Am Anfang steht das Flugzeug am ersten Wegpunkt auf dem Gelände.
    let first = run.states[5].ownship.unwrap();
    assert!(first.simulated);
    assert_eq!(first.position, start);
    assert_eq!(first.ground_speed, Some(Speed::ZERO));
    assert_eq!(first.gnss_altitude, terrain_at(start));
    assert_eq!(run.states[5].phase.phase, Phase::Plan);

    // Im Reiseflug: 100 kt in 3000 ft auf der Route.
    let middle = (liftoff + landing) as usize / 2;
    let cruising = run.states[middle].ownship.unwrap();
    assert!((cruising.ground_speed.unwrap().as_kt() - 100.0).abs() < 1e-6);
    assert!((cruising.gnss_altitude.unwrap().as_ft() - 3000.0).abs() < 1e-6);
    let leg = &route.route.legs()[0];
    let to_start = ofd_geo::distance(start, cruising.position).unwrap().as_m();
    let to_goal = ofd_geo::distance(cruising.position, goal).unwrap().as_m();
    assert!((to_start + to_goal - leg.distance.as_m()).abs() < 1.0);
    assert_eq!(run.states[middle].phase.phase, Phase::Fly);

    // Am Ende steht es am letzten Wegpunkt auf dem Gelände dort.
    let last = run.states.last().unwrap();
    let parked = last.ownship.unwrap();
    assert!(ofd_geo::distance(parked.position, goal).unwrap().as_m() < 0.01);
    assert_eq!(parked.ground_speed, Some(Speed::ZERO));
    assert_eq!(parked.gnss_altitude, terrain_at(goal));
    assert_ne!(terrain_at(goal), terrain_at(start));

    // Der Kern hat den Flug erkannt.
    let flight = last.phase.flight.unwrap();
    assert!(flight.simulated);
    assert_eq!((flight.times.takeoffs, flight.times.landings), (1, 1));
    let seen = seconds_of(flight.takeoff.unwrap());
    assert!((seen - liftoff).abs() <= 10.0, "{seen} statt {liftoff}");
    let seen = seconds_of(flight.landing.unwrap());
    assert!((seen - landing).abs() <= 10.0, "{seen} statt {landing}");
    assert!((flight.times.flight_time.as_secs_f64() - (landing - liftoff)).abs() <= 20.0);
    // Die Höhe ändert sich nie sprunghaft, die Geschwindigkeit auch nicht.
    for pair in run.states.windows(2) {
        let (Some(before), Some(after)) = (pair[0].ownship, pair[1].ownship) else {
            panic!("ohne Position");
        };
        let climbed = (after.gnss_altitude.unwrap() - before.gnss_altitude.unwrap()).as_ft();
        assert!(climbed.abs() <= 13.0, "{climbed} ft in einer Sekunde");
        let faster = after.ground_speed.unwrap().as_kt() - before.ground_speed.unwrap().as_kt();
        assert!(faster.abs() <= 3.1, "{faster} kt in einer Sekunde");
    }

    // Ausschalten nimmt die Simulation und ihren Flug weg.
    done(
        &mut core,
        Command::SetSimulation {
            on: false,
            time: at(5000.0),
        },
    );
    let state = core.display(clock(5000.0));
    assert!(!state.simulating);
    assert_eq!(state.phase.flight, None);
    assert_eq!(
        core.execute(Command::AdvanceSimulation { time: at(5001.0) }),
        Ok(Outcome::Ignored)
    );
}

/// SIM-002: Ohne Route sind es zwei Platzrunden in Schönhagen. Für eine
/// Route, die für Start und Landung zu kurz ist, gibt es keine Simulation,
/// und was vorher lief, läuft weiter.
#[test]
fn sim_002_pattern_without_route_and_too_short_routes() {
    let run = pattern();
    let first = run.states[3].ownship.unwrap();
    assert!(first.simulated);
    assert_eq!(first.position, ll(52.2036, 13.1586));
    // Platzrundenhöhe: 1000 ft über dem Platz.
    let highest = run
        .states
        .iter()
        .filter_map(|state| state.ownship?.gnss_altitude)
        .map(AltitudeAmsl::as_ft)
        .fold(f64::MIN, f64::max);
    let field_ft = AltitudeAmsl::from_m(FIELD_M).unwrap().as_ft();
    assert!((highest - field_ft - 1000.0).abs() < 1e-6, "{highest}");
    // Am Ende steht das Flugzeug 700 m hinter dem Bezugspunkt.
    let parked = run.states.last().unwrap().ownship.unwrap();
    let apart = ofd_geo::distance(ll(52.2036, 13.1586), parked.position)
        .unwrap()
        .as_m();
    assert!((apart - 700.0).abs() < 1.0, "{apart}");

    let mut core = core();
    done(
        &mut core,
        Command::SetSimulation {
            on: true,
            time: at(1.0),
        },
    );
    plan(&mut core, &["52.2036,13.1586", "52.2040,13.1600"]);
    assert!(matches!(
        core.execute(Command::SimulateFlight { time: at(2.0) }),
        Err(CoreError::Simulation { .. })
    ));
    assert!(core.display(clock(2.0)).simulating);
    done(&mut core, Command::AdvanceSimulation { time: at(2.0) });
}

// ---------------------------------------------------------------------------
// Bedienung nach Entwurf C3, Schritt 1: UX-002, UX-003, UX-005, UX-007
// ---------------------------------------------------------------------------

/// Der Flug von Westen in die Kontrollzone Leipzig, Sekunde für Sekunde,
/// mit dem, was der Kern in jeder Sekunde zeigt. `prepare` richtet den Kern
/// vorher ein; nach 300 s bestätigt der Pilot.
fn into_leipzig(prepare: impl Fn(&mut Core)) -> Vec<DisplayState> {
    let mut core = core();
    prepare(&mut core);
    (0..=700)
        .map(|second| {
            let time = f64::from(second);
            let before = 20_000.0 - time * 100.0 * 1852.0 / 3600.0;
            done(
                &mut core,
                Command::ReportPosition(towards_leipzig(before, time, Some(2000.0))),
            );
            set_phase(&mut core, Phase::Fly, true, time);
            if second == 300 {
                core.execute(Command::AcknowledgeAlerts { airspace: None })
                    .unwrap();
            }
            core.display(clock(time))
        })
        .collect()
}

/// UX-003: Jede Luftraumwarnung ist ein Feld der Meldungen, in allen drei
/// Stufen mit Farbe und Wort; bestätigt bleibt sie an ihrem Platz und heißt
/// „bestätigt“. Die nächste Zone ist ein Feld derselben Liste. Ein Tipp tut,
/// was er bisher tat.
#[test]
fn ux_003_alerts_and_next_zone_are_messages() {
    let shown = into_leipzig(|_| {});
    let mut tones = Vec::new();
    for (second, state) in shown.iter().enumerate() {
        let alerts: Vec<&Message> = state
            .messages
            .iter()
            .filter(|message| message.kind == MessageKind::Alert)
            .collect();
        // Jede Warnung des Kerns steht da, in seiner Reihenfolge und vor
        // allem anderen.
        assert_eq!(alerts.len(), state.alerts.len(), "{second} s");
        assert!(
            state
                .messages
                .iter()
                .take(alerts.len())
                .all(|message| message.kind == MessageKind::Alert),
            "{second} s"
        );
        for (message, display) in alerts.iter().zip(&state.alerts) {
            let alert = &display.alert;
            let (tone, word) = match alert.level {
                AlertLevel::Notice => (MessageTone::Notice, "Hinweis"),
                AlertLevel::Caution => (MessageTone::Caution, "Vorsicht"),
                AlertLevel::Warning => (MessageTone::Warning, "Warnung"),
            };
            assert_eq!(message.tone, tone, "{second} s");
            let detail = message.detail.as_deref().unwrap();
            assert!(detail.starts_with(word), "{second} s: {detail}");
            assert!(message.title.starts_with("CTR LEIPZIG"), "{second} s");
            assert_eq!(message.acknowledged, alert.acknowledged);
            assert_eq!(detail.ends_with("· bestätigt"), alert.acknowledged);
            // Klasse und Grenzen stehen im Feld.
            assert!(
                message
                    .note
                    .as_deref()
                    .unwrap()
                    .starts_with(&display.detail),
                "{second} s"
            );
            // Der Turm steht rechts, die Frequenz für sich: Ein langer
            // Rufname verdrängt sie nie.
            assert_eq!(message.contact.as_deref(), Some("LEIPZIG TOWER SOUTH"));
            assert_eq!(message.frequency.as_deref(), Some("121,105"));
            // Ein Tipp bestätigt; eine bestätigte Warnung bestätigt er nicht
            // noch einmal.
            let origin = &alert.airspace.origin;
            if alert.acknowledged {
                assert_eq!(message.action, MessageAction::None);
            } else {
                assert_eq!(
                    message.action,
                    MessageAction::Acknowledge {
                        source: origin.source,
                        record_id: origin.record_id.clone()
                    }
                );
            }
            tones.push((tone, alert.acknowledged));
        }
        // Denselben Luftraum nennt nie ein zweites Feld.
        let zones: Vec<&Message> = state
            .messages
            .iter()
            .filter(|message| message.kind == MessageKind::NextZone)
            .collect();
        assert!(zones.len() <= 1);
        if let (Some(zone), Some(alert)) = (state.next_zone.as_ref(), state.alerts.first()) {
            let same = zone
                .airspace()
                .is_some_and(|airspace| airspace.origin == alert.alert.airspace.origin);
            assert_eq!(zones.is_empty(), same, "{second} s");
        }
    }
    // Der Flug führt durch alle drei Stufen, und nach dem Bestätigen steht
    // die Warnung bestätigt da.
    for tone in [
        MessageTone::Notice,
        MessageTone::Caution,
        MessageTone::Warning,
    ] {
        assert!(tones.contains(&(tone, false)), "{tone:?}");
    }
    assert!(tones.iter().any(|(_, acknowledged)| *acknowledged));

    // 20 km vor der Zone: keine Warnung, die nächste Zone als Feld mit
    // Strecke, Turm und einem Tipp, der den Luftraum zeigt.
    let first = &shown[11];
    assert!(first.alerts.is_empty());
    let zone = first
        .messages
        .iter()
        .find(|message| message.kind == MessageKind::NextZone)
        .unwrap();
    assert_eq!(zone.title, "CTR LEIPZIG in 6 min");
    assert_eq!(zone.detail.as_deref(), Some("11 NM voraus"));
    assert_eq!(zone.tone, MessageTone::Plain);
    assert_eq!(zone.contact.as_deref(), Some("LEIPZIG TOWER SOUTH"));
    assert_eq!(zone.frequency.as_deref(), Some("121,105"));
    assert!(matches!(zone.action, MessageAction::ShowAirspace { .. }));
    // Vor dem Einflug steht die Zeit in der ersten Zeile und die Strecke in
    // der zweiten.
    let entering = shown
        .iter()
        .flat_map(|state| &state.messages)
        .find(|message| message.kind == MessageKind::Alert && !message.acknowledged)
        .unwrap();
    assert!(entering.title.starts_with("CTR LEIPZIG in "));
    assert!(entering.detail.as_deref().unwrap().ends_with(" NM voraus"));
}

/// UX-003: Fehlende Position, Simulation und ein laufendes Direct-To sind
/// Felder derselben Liste; in der Planung ist eine fehlende Position keine
/// Meldung.
#[test]
fn ux_003_notices_are_messages() {
    // Der Kern dieser Tests hat keine Paketablage; die Hinweise dazu stehen
    // am Ende der Liste und bleiben hier außen vor.
    let kinds = |state: &DisplayState| -> Vec<MessageKind> {
        let all: Vec<MessageKind> = state.messages.iter().map(|message| message.kind).collect();
        let data = all
            .iter()
            .position(|kind| *kind == MessageKind::Data)
            .unwrap_or(all.len());
        assert!(all[data..].iter().all(|kind| *kind == MessageKind::Data));
        all[..data].to_vec()
    };
    let mut core = core();
    // In der Planung ohne Position: nichts zu melden.
    assert!(kinds(&core.display(clock(0.0))).is_empty());
    // Die Hinweise zu den Daten stehen zusammen in einem Feld, und keiner
    // geht dabei verloren.
    let state = core.display(clock(0.0));
    assert!(state.data.notices.len() >= 2);
    let data: Vec<&Message> = state
        .messages
        .iter()
        .filter(|message| message.kind == MessageKind::Data)
        .collect();
    assert_eq!(data.len(), 1);
    let mut lines = vec![data[0].title.clone()];
    lines.extend(data[0].detail.clone());
    lines.extend(data[0].note.clone());
    let wanted: Vec<String> = state.data.notices.iter().map(ToString::to_string).collect();
    assert_eq!(lines.join(" · "), wanted.join(" · "));
    assert_eq!(data[0].tone, MessageTone::Caution);
    // Im Flug ohne Position: eine rote Meldung, die auch sagt, dass nicht
    // gewarnt wird.
    set_phase(&mut core, Phase::Fly, false, 0.0);
    let state = core.display(clock(1.0));
    assert_eq!(kinds(&state), [MessageKind::Position]);
    let message = &state.messages[0];
    assert_eq!(message.title, "Warte auf Position");
    assert_eq!(message.tone, MessageTone::Warning);

    // Mit Position verschwindet sie; fällt die Position aus, steht da, seit
    // wann.
    done(
        &mut core,
        Command::ReportPosition(flying(52.2, 13.16, 90.0, 2500.0, 2.0)),
    );
    assert!(!kinds(&core.display(clock(2.5))).contains(&MessageKind::Position));
    let lost = core.display(clock(60.0));
    let message = lost
        .messages
        .iter()
        .find(|message| message.kind == MessageKind::Position)
        .unwrap();
    assert_eq!(message.title, "Keine Position");
    assert_eq!(
        message.detail.as_deref(),
        Some("letzter Fix vor 58 s · keine Luftraumwarnung")
    );

    // Die Simulation steht in jedem Bereich da.
    for phase in Phase::ALL {
        let mut simulated = self::core();
        done(
            &mut simulated,
            Command::SetSimulation {
                on: true,
                time: at(0.0),
            },
        );
        set_phase(&mut simulated, phase, true, 0.0);
        let state = simulated.display(clock(1.0));
        let message = state
            .messages
            .iter()
            .find(|message| message.kind == MessageKind::Simulation)
            .unwrap_or_else(|| panic!("{phase}"));
        assert_eq!(message.title, "Simulation");
        assert_eq!(message.tone, MessageTone::Caution);
    }
}

/// UX-005: Ebenen bestimmen nur, was gezeichnet wird. Derselbe Flug löst
/// mit allen Ebenen und ohne jede dieselben Warnungen zur selben Zeit aus,
/// zeigt dieselbe nächste Zone und dieselben Meldungen.
#[test]
fn ux_005_hiding_layers_changes_no_alert_and_no_next_zone() {
    let everything = into_leipzig(|_| {});
    let nothing = into_leipzig(|core| {
        for layer in Layer::ALL {
            done(core, Command::SetLayer { layer, on: false });
        }
    });
    // Der Flug führt wirklich in die Zone, mit Warnton.
    assert!(everything.last().unwrap().alert_sounds >= 1);
    assert!(everything.iter().any(|state| state.next_zone.is_some()));
    assert_eq!(everything.len(), nothing.len());
    for (second, (shown, hidden)) in everything.iter().zip(&nothing).enumerate() {
        assert_eq!(shown.alerts, hidden.alerts, "{second} s");
        assert_eq!(shown.alert_sounds, hidden.alert_sounds, "{second} s");
        assert_eq!(shown.alert_monitoring, hidden.alert_monitoring);
        assert_eq!(shown.next_zone, hidden.next_zone, "{second} s");
        assert_eq!(shown.messages, hidden.messages, "{second} s");
        assert_eq!(shown.ownship, hidden.ownship, "{second} s");
        assert_eq!(shown.phase, hidden.phase, "{second} s");
        // Auch die Grenze des Luftraums, vor dem gewarnt wird, bleibt auf
        // der Karte: Sie steht im selben GeoJSON.
        assert_eq!(shown.overlay_geojson, hidden.overlay_geojson, "{second} s");
    }
    // Was weg ist, ist wirklich weg: kein Feld Flugdaten, kein Radar.
    let hidden = nothing.last().unwrap();
    assert!(hidden.flight_data.is_none());
    assert!(hidden.radar.is_none());
    assert!(hidden.layers.tiles.iter().all(|tile| !tile.on));
    assert!(everything.last().unwrap().flight_data.is_some());
}

/// UX-002: Das Feld Flugdaten gibt es im Flug, mit dem nächsten Wegpunkt
/// der Route; in Planung und Nachbereitung nicht.
#[test]
fn ux_002_flight_data_only_in_flight() {
    let mut core = core();
    plan(&mut core, &["EDAZ", "EDDP"]);
    done(
        &mut core,
        Command::ReportPosition(flying(52.2, 13.0, 225.0, 2500.0, 0.0)),
    );
    for phase in [Phase::Plan, Phase::Debrief] {
        set_phase(&mut core, phase, true, 0.0);
        assert!(core.display(clock(0.5)).flight_data.is_none(), "{phase}");
    }
    set_phase(&mut core, Phase::Fly, true, 0.0);
    let field = core.display(clock(0.5)).flight_data.unwrap();
    let texts =
        |cells: &[DataCell]| -> Vec<String> { cells.iter().map(DataCell::spoken).collect() };
    let flight = texts(&field.flight);
    assert_eq!(flight[0], "GS 100 kt");
    assert!(flight[1].starts_with("TRK 22") && flight[1].ends_with("° mw"));
    assert_eq!(flight[2], "ALT GPS 2500 ft");
    let waypoint = texts(&field.waypoint);
    assert_eq!(waypoint[0], "Ziel EDDP");
    assert!(waypoint[1].starts_with("Dist ") && waypoint[1].ends_with(" NM"));
    assert!(waypoint[2].starts_with("Zeit ") && waypoint[2].ends_with(" min"));

    // Die Ebene „Wegpunkt“ nimmt nur den Wegpunkt weg, „Flugdaten“ das Feld.
    done(
        &mut core,
        Command::SetLayer {
            layer: Layer::Waypoint,
            on: false,
        },
    );
    let field = core.display(clock(0.6)).flight_data.unwrap();
    assert_eq!(texts(&field.flight), flight);
    assert!(field.waypoint.is_empty());
    done(
        &mut core,
        Command::SetLayer {
            layer: Layer::FlightData,
            on: false,
        },
    );
    assert!(core.display(clock(0.7)).flight_data.is_none());
}

/// UX-007: Das Menü der Anzeige folgt dem Bereich: der jetzige hat den
/// Haken, darunter steht, was zu ihm gehört.
#[test]
fn ux_007_menu_follows_the_phase() {
    let mut core = core();
    for phase in Phase::ALL {
        set_phase(&mut core, phase, true, 0.0);
        let menu = core.display(clock(0.0)).menu;
        let current: Vec<Phase> = menu
            .phases
            .iter()
            .filter(|entry| entry.current)
            .map(|entry| entry.phase)
            .collect();
        assert_eq!(current, [phase]);
        let entries: Vec<MenuEntry> = menu.items.iter().map(|item| item.entry).collect();
        assert_eq!(entries, phase.menu());
        assert_eq!(menu.settings.entry, MenuEntry::Settings);
    }
}

// ---------------------------------------------------------------------------
// UX-040 Simulation: Start aus dem Briefing, Rahmen, Anhalten, Beenden
// ---------------------------------------------------------------------------

/// Kern mit Gelände und dem Flug von Schönhagen nach Strausberg in 3000 ft,
/// dazu der simulierte Flug, den „Simulieren“ zum Zeitpunkt 0 daraus baut.
fn planned_for_simulation(name: &str) -> (Core, SimulatedFlight) {
    let mut core = start(&library(name));
    core.execute(Command::SetPlannedAltitude(Some(
        AltitudeAmsl::from_ft(3000.0).unwrap(),
    )))
    .unwrap();
    plan(&mut core, &["EDAZ", "EDAY"]);
    let truth = whole_flight(
        core.route().unwrap().route.positions(),
        &terrain_at,
        AltitudeAmsl::SEA_LEVEL,
        AltitudeAmsl::SEA_LEVEL,
        AltitudeAmsl::from_ft(3000.0).unwrap(),
        Speed::from_kt(100.0).unwrap(),
        at(0.0),
    )
    .unwrap();
    (core, truth)
}

/// Lässt die Simulation im Sekundentakt von `from` bis `to` laufen und
/// liefert den Stand am Ende.
fn simulate(core: &mut Core, from: u32, to: u32) -> DisplayState {
    for second in from..=to {
        let time = f64::from(second);
        let _ = core.display(clock(time));
        done(core, Command::AdvanceSimulation { time: at(time) });
    }
    core.display(clock(f64::from(to)))
}

fn plan_page(core: &mut Core, time: f64) -> PlanPage {
    let command = Command::DescribePlanPage {
        clock: clock(time),
        local_offset_s: None,
    };
    match core.execute(command).unwrap() {
        Outcome::PlanPage(page) => *page,
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

fn logbook(core: &mut Core) -> LogbookView {
    match core.execute(Command::ListLogbook).unwrap() {
        Outcome::Logbook(view) => view,
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

/// Die Meldung zur Simulation, wenn sie dasteht.
fn simulation_message(state: &DisplayState) -> Option<&Message> {
    state
        .messages
        .iter()
        .find(|message| message.kind == MessageKind::Simulation)
}

/// Ob der Stand die Simulation so kennzeichnet, wie UX-040 es verlangt:
/// der Rahmen (`simulation`), die Meldung, und eine Position, die sich
/// selbst simuliert nennt.
fn marked_as_simulated(state: &DisplayState) -> bool {
    state.simulating
        && state.simulation.is_some()
        && simulation_message(state).is_some()
        && state.ownship.is_none_or(|ownship| ownship.simulated)
}

/// UX-040: Die Simulation startet aus dem Briefing. Der Kern bietet
/// „Simulieren“ nur im letzten Schritt an und nicht, solange sie läuft;
/// der Start wechselt in den Bereich Flug, und das Flugzeug steht am ersten
/// Wegpunkt.
#[test]
fn ux_040_simulation_starts_from_the_briefing() {
    let (mut core, truth) = planned_for_simulation("ux-040-start");
    // Nur im Schritt „Briefing“ steht der Knopf.
    for step in PlanStep::ALL {
        done(&mut core, Command::SetPlanStep(step));
        let page = plan_page(&mut core, 0.0);
        let last = step == PlanStep::Briefing;
        assert_eq!(page.simulate, last.then_some("Simulieren"), "{step:?}");
        assert_eq!(page.primary == PlanPrimary::StartFlight, last);
    }
    let before = core.display(clock(0.0));
    assert_eq!(before.phase.phase, Phase::Plan);
    assert!(!before.simulating && before.simulation.is_none());

    done(&mut core, Command::StartSimulation { clock: clock(0.0) });
    let state = simulate(&mut core, 1, 5);
    assert_eq!(state.phase.phase, Phase::Fly);
    assert!(marked_as_simulated(&state));
    let simulation = state.simulation.unwrap();
    assert!(!simulation.paused);
    assert_eq!(simulation.title, "Simulation");
    assert_eq!(simulation.detail, "Die Position ist nicht echt");
    // Es ist der ganze Flug von Stand zu Stand, vom Start der Route.
    let ownship = state.ownship.unwrap();
    assert_eq!(ownship.position, truth.fix_at(at(5.0)).unwrap().position);
    assert_eq!(ownship.ground_speed, Some(Speed::ZERO));
    // Die Meldung hält an und beendet.
    let message = simulation_message(&state).unwrap();
    assert_eq!(message.title, "Simulation");
    assert_eq!(
        message.detail.as_deref(),
        Some("Die Position ist nicht echt")
    );
    assert_eq!(message.action, MessageAction::PauseSimulation);
    assert_eq!(message.action_label, Some("Anhalten"));
    let second = message.second.as_ref().unwrap();
    assert_eq!(
        (second.label, &second.action),
        ("Beenden", &MessageAction::EndSimulation)
    );

    // Solange sie läuft, bietet die Planung keine zweite an, und ein
    // zweiter Start ändert nichts.
    assert_eq!(plan_page(&mut core, 5.0).simulate, None);
    assert_eq!(
        core.execute(Command::StartSimulation { clock: clock(6.0) }),
        Ok(Outcome::Ignored)
    );
    let state = simulate(&mut core, 6, 8);
    assert_eq!(
        state.ownship.unwrap().position,
        truth.fix_at(at(8.0)).unwrap().position
    );
}

/// UX-040: „Anhalten“ lässt das simulierte Flugzeug stehen, wo es ist, auch
/// in der Luft; die Position bleibt gültig und simuliert. „Fortsetzen“
/// fliegt dort weiter. Ein Flug, der angehalten war, ist danach nicht
/// gelandet.
#[test]
fn ux_040_pause_holds_the_aircraft_and_resume_continues() {
    let (mut core, truth) = planned_for_simulation("ux-040-pause");
    done(&mut core, Command::StartSimulation { clock: clock(0.0) });
    let [(liftoff, true), ..] = truth.ground_contacts()[..] else {
        panic!("{:?}", truth.ground_contacts());
    };
    // Eine Minute nach dem Abheben, im Steigflug.
    let pause = liftoff.as_secs() as u32 + 60;
    let held = simulate(&mut core, 1, pause);
    let held_at = held.ownship.unwrap();
    assert!(held.phase.flight.unwrap().times.airborne);
    assert!(held_at.ground_speed.unwrap().as_kt() > 60.0);

    let pause_s = f64::from(pause);
    // Ohne Simulation gibt es nichts anzuhalten; das zeigt der Kern unten.
    done(&mut core, Command::PauseSimulation { time: at(pause_s) });
    assert_eq!(
        core.execute(Command::PauseSimulation {
            time: at(pause_s + 1.0)
        }),
        Ok(Outcome::Ignored)
    );
    // Anderthalb Minuten angehalten: derselbe Ort, dieselbe Höhe, und die
    // Position gilt weiter.
    for second in pause + 1..=pause + 90 {
        let state = simulate(&mut core, second, second);
        assert!(marked_as_simulated(&state), "{second}");
        let simulation = state.simulation.unwrap();
        assert!(simulation.paused);
        assert_eq!(simulation.title, "Simulation angehalten");
        let ownship = state.ownship.expect("die Position gilt weiter");
        assert_eq!(ownship.position, held_at.position);
        assert_eq!(ownship.gnss_altitude, held_at.gnss_altitude);
        assert_eq!(state.position_notice, None);
        let message = simulation_message(&state).unwrap();
        assert_eq!(message.title, "Simulation angehalten");
        assert_eq!(message.action, MessageAction::ResumeSimulation);
        assert_eq!(message.action_label, Some("Fortsetzen"));
        assert_eq!(message.second.as_ref().unwrap().label, "Beenden");
    }
    // Der Kern hat daraus keine Landung gemacht.
    let flight = core.display(clock(pause_s + 90.0)).phase.flight.unwrap();
    assert!(flight.times.airborne && flight.simulated);
    assert_eq!(flight.times.landings, 0);

    // Fortsetzen: Zehn Sekunden später ist das Flugzeug dort, wo es ohne
    // Pause zehn Sekunden nach dem Anhalten gewesen wäre.
    done(
        &mut core,
        Command::ResumeSimulation {
            time: at(pause_s + 90.0),
        },
    );
    assert_eq!(
        core.execute(Command::ResumeSimulation {
            time: at(pause_s + 91.0)
        }),
        Ok(Outcome::Ignored)
    );
    let state = simulate(&mut core, pause + 91, pause + 100);
    assert!(!state.simulation.unwrap().paused);
    let wanted = truth.fix_at(at(pause_s + 10.0)).unwrap();
    let ownship = state.ownship.unwrap();
    assert!(
        ofd_geo::distance(ownship.position, wanted.position)
            .unwrap()
            .as_m()
            < 0.01
    );
    assert!(
        (ownship.gnss_altitude.unwrap() - wanted.gnss_altitude.unwrap())
            .as_ft()
            .abs()
            < 0.01
    );
    assert_ne!(ownship.position, held_at.position);
    assert_eq!(
        simulation_message(&state).unwrap().action,
        MessageAction::PauseSimulation
    );

    // Ohne Simulation tun die Befehle nichts.
    let mut plain = core_without_simulation();
    for command in [
        Command::PauseSimulation { time: at(1.0) },
        Command::ResumeSimulation { time: at(1.0) },
        Command::EndSimulation { clock: clock(1.0) },
    ] {
        assert_eq!(plain.execute(command), Ok(Outcome::Ignored));
    }
    assert_eq!(plain.display(clock(1.0)).phase.phase, Phase::Plan);
}

fn core_without_simulation() -> Core {
    core()
}

/// UX-040: „Beenden“ schaltet die Simulation aus, ohne Rückfrage, und führt
/// in die Planung auf das Briefing. Der simulierte Flug steht als simuliert
/// im Logbuch und zählt dort nicht mit; in der Liste der Flüge gilt der
/// Flug nicht als geflogen. Von der simulierten Position bleibt nichts.
#[test]
fn ux_040_end_returns_to_the_briefing_and_logs_the_flight() {
    let (mut core, truth) = planned_for_simulation("ux-040-ende");
    // Die Planung stand woanders; „Beenden“ führt trotzdem zum Briefing.
    done(&mut core, Command::SetPlanStep(PlanStep::Route));
    done(&mut core, Command::StartSimulation { clock: clock(0.0) });
    let [(liftoff, true), ..] = truth.ground_contacts()[..] else {
        panic!("{:?}", truth.ground_contacts());
    };
    let end = liftoff.as_secs() as u32 + 120;
    let flying = simulate(&mut core, 1, end);
    assert!(flying.phase.flight.unwrap().times.airborne);
    // Ein Blatt ist offen; es schließt sich mit.
    done(&mut core, Command::OpenSheet(Sheet::Navlog));
    assert!(logbook(&mut core).entries.is_empty());

    let end_s = f64::from(end);
    done(
        &mut core,
        Command::EndSimulation {
            clock: clock(end_s),
        },
    );
    let state = core.display(clock(end_s));
    assert_eq!(state.phase.phase, Phase::Plan);
    assert!(!state.simulating && state.simulation.is_none());
    assert!(simulation_message(&state).is_none());
    assert!(state.sheet.is_none() && state.pages.is_empty());
    // Keine Position, auch keine „letzte bekannte“: Die simulierte gilt
    // für nichts mehr.
    assert!(state.ownship.is_none() && state.last_known.is_none());
    assert!(state.alerts.is_empty());
    assert_eq!(state.phase.flight, None);
    let page = plan_page(&mut core, end_s);
    assert_eq!(page.place.view, PlanView::Page);
    assert_eq!(page.place.step, PlanStep::Briefing);
    assert_eq!(page.simulate, Some("Simulieren"));

    // Der Flug ist beendet und als simuliert festgehalten.
    let last = state.phase.last_flight.unwrap();
    assert!(last.simulated);
    assert_eq!(last.ended, Some(clock(end_s).utc));
    assert_eq!((last.times.takeoffs, last.times.landings), (1, 0));
    let book = logbook(&mut core);
    assert_eq!(book.entries.len(), 1);
    assert!(book.entries[0].simulated);
    assert_eq!(book.totals.flights, 0, "simulierte Flüge zählen nicht mit");
    match core.execute(Command::ListFlights).unwrap() {
        Outcome::Flights(list) => {
            assert!(list.flights.iter().all(|flight| flight.flown.is_none()));
        }
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
    // Ein zweites „Beenden“ ändert nichts, und die Simulation liefert
    // nichts mehr.
    assert_eq!(
        core.execute(Command::EndSimulation {
            clock: clock(end_s + 1.0)
        }),
        Ok(Outcome::Ignored)
    );
    assert_eq!(
        core.execute(Command::AdvanceSimulation {
            time: at(end_s + 1.0)
        }),
        Ok(Outcome::Ignored)
    );
    assert_eq!(logbook(&mut core).entries.len(), 1);

    // Wer vor dem Abheben beendet, hat keinen Flug gemacht.
    let (mut core, _) = planned_for_simulation("ux-040-ende-am-boden");
    done(&mut core, Command::StartSimulation { clock: clock(0.0) });
    simulate(&mut core, 1, 8);
    done(&mut core, Command::EndSimulation { clock: clock(8.0) });
    assert!(logbook(&mut core).entries.is_empty());
    assert_eq!(core.display(clock(8.0)).phase.phase, Phase::Plan);
}

/// UX-040, die Regel zur Sicherheit: Solange die Simulation läuft, nennt
/// jeder Stand der Anzeige sie, in jedem Bereich, unter einer Seite und
/// unter einem Blatt, laufend und angehalten: mit dem Rahmen, der Meldung
/// und einer Position, die sich simuliert nennt. Eine echte Position zählt
/// währenddessen nicht, und nach dem Ende gilt die simulierte nicht als
/// echte.
#[test]
fn ux_040_a_simulated_position_is_always_marked() {
    let (mut core, truth) = planned_for_simulation("ux-040-kennzeichen");
    done(&mut core, Command::StartSimulation { clock: clock(0.0) });
    let [(liftoff, true), ..] = truth.ground_contacts()[..] else {
        panic!("{:?}", truth.ground_contacts());
    };
    let mut second = liftoff.as_secs() as u32 + 30;
    let state = simulate(&mut core, 1, second);
    assert!(marked_as_simulated(&state));
    assert!(state.ownship.is_some());
    let check = |core: &mut Core, second: &mut u32, what: &str| {
        *second += 1;
        let state = simulate(core, *second, *second);
        assert!(marked_as_simulated(&state), "{what}");
        assert!(
            state.ownship.is_some_and(|ownship| ownship.simulated),
            "{what}"
        );
        // Die Meldung steht in der Liste, die der Kern nennt, mit ihren
        // Knöpfen.
        assert!(
            simulation_message(&state).unwrap().second.is_some(),
            "{what}"
        );
        state
    };
    // Im Flug über einem Blatt und unter einer Seite.
    done(&mut core, Command::OpenSheet(Sheet::Navlog));
    assert!(check(&mut core, &mut second, "Blatt").sheet.is_some());
    done(
        &mut core,
        Command::OpenPage(Page::Settings { section: None }),
    );
    assert_eq!(check(&mut core, &mut second, "Seite").pages.len(), 1);
    // Angehalten.
    let time = at(f64::from(second));
    done(&mut core, Command::PauseSimulation { time });
    assert!(
        check(&mut core, &mut second, "angehalten")
            .simulation
            .unwrap()
            .paused
    );
    done(
        &mut core,
        Command::ResumeSimulation {
            time: at(f64::from(second)),
        },
    );
    // In der Planung und in der Nachbereitung.
    set_phase(&mut core, Phase::Plan, true, f64::from(second));
    assert_eq!(
        check(&mut core, &mut second, "Planung").phase.phase,
        Phase::Plan
    );
    set_phase(&mut core, Phase::Debrief, true, f64::from(second));
    assert_eq!(
        check(&mut core, &mut second, "Nachbereitung").phase.phase,
        Phase::Debrief
    );
    set_phase(&mut core, Phase::Fly, true, f64::from(second));

    // Ein echter Fix, im Stand am Platz, wird nicht zur Position.
    let simulated = check(&mut core, &mut second, "vor dem echten Fix")
        .ownship
        .unwrap();
    let real = fix(f64::from(second) + 0.5, 40.0, 0.0, 0.0);
    assert_eq!(
        core.execute(Command::ReportPosition(real)),
        Ok(Outcome::Ignored)
    );
    let state = core.display(clock(f64::from(second)));
    assert!(marked_as_simulated(&state));
    assert_eq!(state.ownship.unwrap().position, simulated.position);
    assert_ne!(simulated.position, real.position);

    // Nach „Beenden“ gibt es keine Position, bis eine echte kommt; die
    // nennt sich nicht simuliert, und nichts kennzeichnet sie so.
    let end = f64::from(second) + 1.0;
    done(&mut core, Command::EndSimulation { clock: clock(end) });
    let state = core.display(clock(end));
    assert!(state.ownship.is_none() && state.last_known.is_none());
    let real = fix(end + 1.0, 40.0, 0.0, 0.0);
    done(&mut core, Command::ReportPosition(real));
    let state = core.display(clock(end + 1.0));
    let ownship = state.ownship.unwrap();
    assert!(!ownship.simulated);
    assert_eq!(ownship.position, real.position);
    assert!(!state.simulating && state.simulation.is_none());
    assert!(simulation_message(&state).is_none());
}

/// UX-040: Rollt das Flugzeug wirklich los, während die Simulation läuft,
/// endet sie von selbst und sagt das in einer Meldung. Was danach dasteht,
/// ist die echte Position; der echte Flug beginnt mit dem Losrollen, nicht
/// erst mit dem Ende der Simulation. Und wer rollt oder fliegt, kann keine
/// Simulation starten.
#[test]
fn ux_040_real_movement_ends_the_simulation() {
    let (mut core, truth) = planned_for_simulation("ux-040-echte-bewegung");
    done(&mut core, Command::StartSimulation { clock: clock(0.0) });
    let [(liftoff, true), ..] = truth.ground_contacts()[..] else {
        panic!("{:?}", truth.ground_contacts());
    };
    // Das echte Flugzeug steht, während das simulierte startet und fliegt.
    let roll = liftoff.as_secs() as u32 + 60;
    for second in 1..roll {
        let time = f64::from(second);
        let _ = core.display(clock(time));
        done(&mut core, Command::AdvanceSimulation { time: at(time) });
        assert_eq!(
            core.execute(Command::ReportPosition(fix(time + 0.5, 0.0, 0.0, 0.0))),
            Ok(Outcome::Ignored)
        );
    }
    let state = core.display(clock(f64::from(roll - 1)));
    assert!(marked_as_simulated(&state));
    assert!(state.phase.flight.unwrap().times.airborne);

    // Jetzt rollt es mit 15 kt los. Der Kern verlangt wie immer fünf
    // Sekunden, bevor er das glaubt; solange läuft die Simulation weiter.
    let mut way_m = 0.0;
    let mut ended = None;
    for second in roll..roll + 20 {
        let time = f64::from(second);
        let _ = core.display(clock(time));
        if core.display(clock(time)).simulating {
            done(&mut core, Command::AdvanceSimulation { time: at(time) });
        }
        way_m += 15.0 * 1852.0 / 3600.0;
        let real = fix(time + 0.5, way_m, 15.0, 0.0);
        let outcome = core.execute(Command::ReportPosition(real)).unwrap();
        if ended.is_none() {
            if outcome == Outcome::Done {
                ended = Some((second, real));
            } else {
                assert_eq!(outcome, Outcome::Ignored);
                assert!(marked_as_simulated(&core.display(clock(time + 0.5))));
            }
        } else {
            // Danach ist jeder echte Fix wieder die Position.
            assert_eq!(outcome, Outcome::Done);
        }
    }
    let (ended_at, real) = ended.expect("die Simulation endet von selbst");
    assert_eq!(ended_at, roll + 5, "nach der Haltezeit des Losrollens");

    // Im Augenblick des Endes: die echte Position, kein Rahmen, die
    // Meldung dazu.
    let now = f64::from(roll + 19) + 0.5;
    let state = core.display(clock(now));
    assert!(!state.simulating && state.simulation.is_none());
    assert!(simulation_message(&state).is_none());
    let ownship = state.ownship.unwrap();
    assert!(!ownship.simulated);
    assert!(
        ofd_geo::distance(ownship.position, real.position)
            .unwrap()
            .as_m()
            < 200.0
    );
    let notice = state
        .messages
        .iter()
        .find(|message| message.kind == MessageKind::SimulationEnded)
        .expect("die Meldung zum Ende der Simulation");
    assert_eq!(notice.title, "Simulation beendet");
    assert_eq!(
        notice.detail.as_deref(),
        Some("Das Flugzeug bewegt sich: Die Position ist echt")
    );
    assert_eq!(notice.tone, MessageTone::Notice);
    // Der echte Flug: Bereich Flug, losgerollt, als die Räder wirklich
    // rollten, und nicht simuliert.
    assert_eq!(state.phase.phase, Phase::Fly);
    assert!(state.phase.moving);
    let flight = state.phase.flight.unwrap();
    assert!(!flight.simulated);
    let off_block = seconds_of(flight.off_block.unwrap());
    assert!(
        (off_block - (f64::from(roll) + 0.5)).abs() <= 1.0,
        "{off_block}"
    );
    assert_eq!(flight.times.takeoffs, 0);
    // Der simulierte Flug ist vorbei und als simuliert festgehalten.
    let last = state.phase.last_flight.unwrap();
    assert!(last.simulated);
    assert_eq!(last.times.takeoffs, 1);
    let book = logbook(&mut core);
    assert_eq!(book.entries.len(), 1);
    assert!(book.entries[0].simulated);
    // Die Simulation liefert nichts mehr.
    assert_eq!(
        core.execute(Command::AdvanceSimulation { time: at(now) }),
        Ok(Outcome::Ignored)
    );

    // In Bewegung startet keine Simulation; es bleibt bei der echten
    // Position.
    assert_eq!(
        core.execute(Command::StartSimulation { clock: clock(now) }),
        Err(CoreError::SimulationWhileMoving)
    );
    let state = core.display(clock(now));
    assert!(!state.simulating && !state.ownship.unwrap().simulated);

    // Die Meldung steht zwei Minuten.
    let later = f64::from(ended_at) + 0.5 + 119.0;
    let shown = |state: &DisplayState| {
        state
            .messages
            .iter()
            .any(|message| message.kind == MessageKind::SimulationEnded)
    };
    assert!(shown(&core.display(clock(later))));
    assert!(!shown(&core.display(clock(later + 2.0))));
}

/// UX-040: Wann „Simulieren“ abgelehnt wird. Rollt das Flugzeug nach seiner
/// echten Position, gibt es keine Simulation. Ist die Position verloren,
/// startet sie, und kehrt die Position zurück und das Flugzeug rollt, endet
/// sie von selbst. Ein echter Flug in der Luft gilt auch ohne Position
/// weiter: Solange er nicht beendet ist, gibt es keine Simulation.
#[test]
fn ux_040_start_is_refused_while_really_moving() {
    let (mut core, _) = planned_for_simulation("ux-040-ablehnung");
    let mut way_m = 0.0;
    // Das Flugzeug rollt mit 15 kt.
    let state = drive(&mut core, &mut way_m, 1, 12, 15.0, 0.0);
    assert!(state.phase.moving);
    assert_eq!(
        core.execute(Command::StartSimulation { clock: clock(12.0) }),
        Err(CoreError::SimulationWhileMoving)
    );
    assert_eq!(
        CoreError::SimulationWhileMoving.to_string(),
        "Simulation nicht möglich: Das Flugzeug rollt. Sie startet nur im Stand"
    );
    assert_eq!(
        CoreError::SimulationDuringFlight.to_string(),
        "Simulation nicht möglich: Ein Flug läuft noch. Zuerst den Flug beenden"
    );
    let state = core.display(clock(12.0));
    assert!(!state.simulating && !state.ownship.unwrap().simulated);

    // Die Position geht verloren. Der Kern hält das Flugzeug weiter für
    // rollend; zu verdecken gibt es aber nichts mehr.
    let state = core.display(clock(30.0));
    assert!(state.ownship.is_none() && state.phase.moving);
    done(&mut core, Command::StartSimulation { clock: clock(30.0) });
    assert!(marked_as_simulated(&simulate(&mut core, 31, 33)));
    // Die Position kehrt zurück, und das Flugzeug rollt: Nach der Haltezeit
    // endet die Simulation von selbst.
    let mut ended = None;
    for second in 34..50 {
        let time = f64::from(second);
        if core.display(clock(time)).simulating {
            done(&mut core, Command::AdvanceSimulation { time: at(time) });
        }
        way_m += 15.0 * 1852.0 / 3600.0;
        let outcome = core
            .execute(Command::ReportPosition(fix(time + 0.5, way_m, 15.0, 0.0)))
            .unwrap();
        if outcome == Outcome::Done && ended.is_none() {
            ended = Some(second);
        }
    }
    assert_eq!(ended, Some(39));
    let state = core.display(clock(49.5));
    assert!(!state.simulating && !state.ownship.unwrap().simulated);

    // Ein echter Flug in der Luft, dann ohne Position.
    let mut core = start(&library("ux-040-ablehnung-im-flug"));
    let mut way_m = 0.0;
    drive(&mut core, &mut way_m, 1, 10, 30.0, 0.0);
    let state = drive(&mut core, &mut way_m, 11, 60, 80.0, 300.0);
    assert!(state.phase.flight.unwrap().times.airborne);
    let state = core.display(clock(90.0));
    assert!(state.ownship.is_none());
    assert_eq!(
        core.execute(Command::StartSimulation { clock: clock(90.0) }),
        Err(CoreError::SimulationDuringFlight)
    );
    assert!(!core.display(clock(90.0)).simulating);
    // Nach „Flug beenden“ ist der Weg frei.
    set_phase(&mut core, Phase::Debrief, true, 91.0);
    done(&mut core, Command::StartSimulation { clock: clock(92.0) });
    let state = simulate(&mut core, 93, 95);
    assert!(marked_as_simulated(&state));
    assert_eq!(state.phase.phase, Phase::Fly);
}

/// Das Blatt zum Flugplatz mit der Kennung `code`, wenn es das sichtbare
/// Blatt ist: seine Höhe.
fn airport_sheet(core: &Core, state: &DisplayState, code: &str) -> Option<SheetHeight> {
    let frame = state.sheet.as_ref()?;
    let Sheet::Airport { key } = &frame.sheet else {
        return None;
    };
    let airport = germany()
        .airports
        .iter()
        .find(|airport| airport.icao.as_deref() == Some(code))
        .unwrap();
    let _ = core;
    (key.record_id == airport.origin.record_id).then_some(frame.height)
}

/// Ein neuer Kern; für Tests, in denen `core` schon eine Variable ist.
fn fresh() -> Core {
    core()
}

/// Die Meldung, die das Blatt zum Zielplatz anbietet, wenn sie dasteht.
fn arrival_offer(state: &DisplayState) -> Option<&Message> {
    state
        .messages
        .iter()
        .find(|message| matches!(message.action, MessageAction::OpenAirport { .. }))
}

fn position_of(code: &str) -> LatLon {
    germany()
        .airports
        .iter()
        .find(|airport| airport.icao.as_deref() == Some(code))
        .unwrap()
        .position
}

/// Ein Fix `miles` Seemeilen vor dem Flugplatz `goal`, im Anflug aus
/// Südwesten mit 100 kt in 2500 ft.
fn inbound(goal: LatLon, miles: f64, time: f64) -> PositionFix {
    let position = ofd_geo::direct(
        goal,
        TrueCourse::from_degrees(230.0).unwrap(),
        Distance::from_nm(miles).unwrap(),
    )
    .unwrap();
    PositionFix {
        position,
        gnss_altitude: Some(AltitudeAmsl::from_ft(2500.0).unwrap()),
        track: Some(TrueCourse::from_degrees(50.0).unwrap()),
        ground_speed: Some(Speed::from_kt(100.0).unwrap()),
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: at(time),
    }
}

/// Fliegt im Sekundentakt mit 100 kt von `from_nm` bis `to_nm` vor `goal`
/// und liefert je Sekunde die Entfernung und den Stand.
///
/// Die Entfernung ist die gemessene vom Fix zum Platz, so wie der Kern sie
/// misst, nicht die vorgegebene: Hin- und Rückrechnung über `ofd_geo`
/// treffen die vorgegebene Zahl nur bis auf die letzte Stelle, und auf
/// welcher Seite von 10 NM der Fix „genau bei 10 NM“ landet, hängt von der
/// Mathematikbibliothek der Maschine ab.
fn fly_inbound(
    core: &mut Core,
    goal: LatLon,
    from_nm: f64,
    to_nm: f64,
    start: f64,
) -> Vec<(f64, DisplayState)> {
    let seconds = ((from_nm - to_nm) * 36.0).ceil() as u32;
    (0..=seconds)
        .map(|second| {
            let time = start + f64::from(second);
            let miles = from_nm - f64::from(second) / 36.0;
            let fix = inbound(goal, miles, time);
            let measured = ofd_geo::distance(fix.position, goal).unwrap().as_nm();
            let _ = core.display(clock(time));
            done(core, Command::ReportPosition(fix));
            set_phase(core, Phase::Fly, true, time);
            (measured, core.display(clock(time)))
        })
        .collect()
}

/// UX-041: Kurz vor dem Ziel öffnet sich das Blatt zum Zielplatz von
/// selbst, in der Simulation wie im echten Flug: ab 10 NM vor dem Platz,
/// in der niedrigsten Höhe, einmal. Wer es schließt, bekommt es für diesen
/// Anflug nicht noch einmal, und die Höhe, die der Pilot für Flugplätze
/// gestellt hat, bleibt, wie sie war.
#[test]
fn ux_041_destination_sheet_opens_before_arrival_in_the_simulation() {
    let (mut core, truth) = planned_for_simulation("ux-041-open");
    let goal = position_of("EDAY");
    done(&mut core, Command::StartSimulation { clock: clock(0.0) });
    let end = truth.duration().unwrap().as_secs_f64().ceil() as u32;
    let mut opened = None;
    for second in 1..=end {
        let state = simulate(&mut core, second, second);
        let miles = ofd_geo::distance(state.ownship.unwrap().position, goal)
            .unwrap()
            .as_nm();
        if opened.is_none()
            && let Some(height) = airport_sheet(&core, &state, "EDAY")
        {
            // Im Flug, simuliert, und gerade unter 10 NM.
            assert_eq!(height, SheetHeight::Low);
            assert_eq!(state.phase.phase, Phase::Fly);
            assert!(state.phase.flight.unwrap().times.airborne);
            assert!(marked_as_simulated(&state));
            assert!((9.9..=10.0).contains(&miles), "{miles}");
            assert_eq!(state.sheet.as_ref().unwrap().title, "EDAY  STRAUSBERG");
            assert!(arrival_offer(&state).is_none());
            opened = Some(second);
            // Der Pilot schließt es.
            done(&mut core, Command::CloseSheets);
        } else {
            // Vorher nichts, und danach nie wieder: weder Blatt noch
            // Meldung.
            assert!(state.sheet.is_none(), "{second}: {miles}");
            assert!(arrival_offer(&state).is_none(), "{second}");
        }
    }
    let opened = opened.unwrap();
    // 100 kt: 10 NM sind sechs Minuten vor dem Platz; die Landung dauert
    // etwas länger als der Reiseflug.
    let [_, (landing, false)] = truth.ground_contacts()[..] else {
        panic!("{:?}", truth.ground_contacts());
    };
    let before = landing.as_secs_f64() - f64::from(opened);
    assert!((300.0..600.0).contains(&before), "{before}");

    // Von Hand geöffnet steht ein Flugplatz in seiner gewohnten Höhe.
    let key = core.route().unwrap().waypoints[1].key.clone().unwrap();
    done(&mut core, Command::OpenSheet(Sheet::Airport { key }));
    let state = core.display(clock(f64::from(end)));
    assert_eq!(
        airport_sheet(&core, &state, "EDAY"),
        Some(SheetHeight::Half)
    );
}

/// UX-041: Das Blatt öffnet sich für den Zielplatz der Route und für einen
/// Flugplatz mit Zwischenlandung, nicht für einen Flugplatz, der nur
/// Wegpunkt ist, und nicht am Boden oder außerhalb des Bereichs Flug. Auch
/// das Ziel eines Direct-To zählt.
#[test]
fn ux_041_sheet_opens_for_destination_and_stopover_only() {
    let strausberg = position_of("EDAY");
    // Strausberg ist nur Wegpunkt: nichts.
    let mut core = fresh();
    plan(&mut core, &["EDAZ", "EDAY", "EDAH"]);
    for (miles, state) in fly_inbound(&mut core, strausberg, 12.0, 8.0, 0.0) {
        assert!(
            state
                .phase
                .flight
                .is_some_and(|flight| flight.times.airborne)
                || miles > 11.8
        );
        assert!(state.sheet.is_none(), "{miles}");
        assert!(arrival_offer(&state).is_none(), "{miles}");
    }

    // Mit Zwischenlandung dort: Das Blatt öffnet sich bei 10 NM.
    let mut core = fresh();
    plan(&mut core, &["EDAZ", "EDAY", "EDAH"]);
    let stop = PlannedStop {
        ground_time: Duration::from_secs(1800),
        fuel_on_departure: None,
    };
    core.execute(Command::EditRoute(RouteEdit::SetStop {
        index: 1,
        stop: Some(stop),
    }))
    .unwrap();
    let mut seen = false;
    for (miles, state) in fly_inbound(&mut core, strausberg, 12.0, 8.0, 0.0) {
        let open = airport_sheet(&core, &state, "EDAY");
        assert_eq!(open.is_some(), miles <= 10.0, "{miles}");
        if let Some(height) = open {
            assert_eq!(height, SheetHeight::Low);
            seen = true;
        }
    }
    assert!(seen);

    // Der Zielplatz: dasselbe. Außerhalb des Bereichs Flug öffnet sich
    // nichts, auch nicht in der Luft.
    let mut core = fresh();
    plan(&mut core, &["EDAZ", "EDAY"]);
    // Beim ersten Fix in Bewegung wechselt die App von selbst in den
    // Bereich Flug; der Pilot geht hier jedes Mal zurück in die Planung.
    for second in 0..=180 {
        let time = f64::from(second);
        let miles = 13.0 - time / 36.0;
        done(
            &mut core,
            Command::ReportPosition(inbound(strausberg, miles, time)),
        );
        set_phase(&mut core, Phase::Plan, true, time);
        let state = core.display(clock(time));
        assert_eq!(state.phase.phase, Phase::Plan);
        assert!(state.sheet.is_none() && arrival_offer(&state).is_none());
    }
    // Im Bereich Flug ist es dann gleich da.
    let states = fly_inbound(&mut core, strausberg, 7.9, 7.8, 181.0);
    let (_, last) = states.last().unwrap();
    assert_eq!(airport_sheet(&core, last, "EDAY"), Some(SheetHeight::Low));

    // Direct-To zu einem Flugplatz.
    let mut core = fresh();
    let states = fly_inbound(&mut core, strausberg, 13.0, 12.5, 0.0);
    assert!(states.iter().all(|(_, state)| state.sheet.is_none()));
    core.execute(Command::EditRoute(RouteEdit::DirectTo {
        target: WaypointRef::parse("EDAY").unwrap(),
        clock: clock(18.0),
    }))
    .unwrap();
    for (miles, state) in fly_inbound(&mut core, strausberg, 12.5, 9.5, 19.0) {
        assert_eq!(
            airport_sheet(&core, &state, "EDAY").is_some(),
            miles <= 10.0,
            "{miles}"
        );
    }

    // Am Boden: Rollen neben dem Zielplatz öffnet nichts.
    let mut core = start(&library("ux-041-ground"));
    plan(&mut core, &["EDAY", "EDAZ"]);
    let mut way = 0.0;
    let state = drive(&mut core, &mut way, 0, 60, 12.0, 0.0);
    assert_eq!(state.phase.phase, Phase::Fly);
    assert!(!state.phase.flight.unwrap().times.airborne);
    assert!(state.sheet.is_none() && arrival_offer(&state).is_none());
}

/// Die Route für den Anflug auf Leipzig von Westen: Die CTR liegt davor.
fn planned_into_leipzig(core: &mut Core) {
    plan(core, &["51.42,11.40", "EDDP"]);
}

/// Fliegt wie [`into_leipzig`] auf Leipzig zu, von `from` bis `to`
/// Sekunden, und liefert die Stände.
fn approach_leipzig(core: &mut Core, from: u32, to: u32) -> Vec<DisplayState> {
    (from..=to)
        .map(|second| {
            let time = f64::from(second);
            let before = 20_000.0 - time * 100.0 * 1852.0 / 3600.0;
            done(
                core,
                Command::ReportPosition(towards_leipzig(before, time, Some(2000.0))),
            );
            set_phase(core, Phase::Fly, true, time);
            core.display(clock(time))
        })
        .collect()
}

/// UX-041: Das Blatt zum Zielplatz verdrängt nie eine Luftraummeldung. Es
/// öffnet sich niedrig, und über ihm bleibt jede Luftraummeldung stehen,
/// so wie über jedem Blatt (UX-030).
#[test]
fn ux_041_destination_sheet_displaces_no_airspace_message() {
    let mut core = fresh();
    planned_into_leipzig(&mut core);
    let states = approach_leipzig(&mut core, 0, 420);
    let opened = states
        .iter()
        .position(|state| airport_sheet(&core, state, "EDDP").is_some())
        .unwrap();
    let state = &states[opened];
    assert_eq!(airport_sheet(&core, state, "EDDP"), Some(SheetHeight::Low));
    let miles = ofd_geo::distance(state.ownship.unwrap().position, position_of("EDDP"))
        .unwrap()
        .as_nm();
    assert!((9.9..=10.0).contains(&miles), "{miles}");
    // Die Warnung zur CTR Leipzig steht da, vorher wie nachher.
    let alerts = |state: &DisplayState| {
        state
            .messages
            .iter()
            .filter(|message| message.is_airspace())
            .map(|message| message.key.clone())
            .collect::<Vec<_>>()
    };
    assert!(!alerts(state).is_empty());
    assert_eq!(alerts(state), alerts(&states[opened - 1]));
    // Mit dem Platz, den der Kern über einem Blatt verlangt, wird keine
    // von ihnen zusammengefasst.
    for state in &states[opened..] {
        assert!(airport_sheet(&core, state, "EDDP").is_some());
        let ranks: Vec<u8> = state.messages.iter().map(|message| message.rank).collect();
        let airspace: Vec<bool> = state.messages.iter().map(Message::is_airspace).collect();
        let fit = fit_over_sheet(&ranks, &airspace, fields_over_sheet(&airspace));
        for (index, is_airspace) in airspace.iter().enumerate() {
            assert!(!is_airspace || fit.shown.contains(&index));
        }
    }
}

/// UX-041: Ist schon ein Blatt offen, öffnet sich nichts. Die Meldungen
/// bieten das Blatt mit „Öffnen“ an; geöffnet steht es in der gewohnten
/// Höhe, und der Knopf ist weg. Abgestellt geschieht nichts, auch keine
/// Meldung. Die Zeile „Ziel EDDP …“ behält dabei ihre Frequenz; das
/// Angebot ist ein eigenes Feld.
#[test]
fn ux_041_an_open_sheet_gets_a_message_instead() {
    let mut core = fresh();
    planned_into_leipzig(&mut core);
    let before = approach_leipzig(&mut core, 0, 300);
    assert!(before.iter().all(|state| arrival_offer(state).is_none()));
    done(&mut core, Command::OpenSheet(Sheet::Nearest));
    let states = approach_leipzig(&mut core, 301, 420);
    // Das offene Blatt bleibt, wie es ist.
    for state in &states {
        assert_eq!(state.sheet.as_ref().unwrap().sheet, Sheet::Nearest);
    }
    let last = states.last().unwrap();
    // Die CTR steht als Warnung da, die Zeile darunter nennt den
    // Zielplatz mit seiner Frequenz, und das Angebot ist ein eigenes Feld.
    let offer = arrival_offer(last).unwrap();
    assert_eq!(offer.kind, MessageKind::Arrival);
    assert_eq!(offer.title, "Zielplatz EDDP");
    assert_eq!(offer.detail.as_deref(), Some("Pisten, Wind und Frequenzen"));
    assert_eq!(offer.action_label, Some("Öffnen"));
    assert_eq!(offer.tone, MessageTone::Plain);
    let line = last
        .messages
        .iter()
        .find(|message| message.kind == MessageKind::NextZone)
        .unwrap();
    assert!(
        line.title.starts_with("Ziel EDDP LEIPZIG"),
        "{}",
        line.title
    );
    assert_eq!(line.action_label, None);
    assert!(line.frequency.is_some(), "{line:?}");
    // Sie kommt mit den 10 NM, nicht früher.
    let first = states
        .iter()
        .position(|state| arrival_offer(state).is_some())
        .unwrap();
    let miles = ofd_geo::distance(states[first].ownship.unwrap().position, position_of("EDDP"))
        .unwrap()
        .as_nm();
    assert!((9.9..=10.0).contains(&miles), "{miles}");
    // Schließt der Pilot das andere Blatt, bleibt die Meldung; von selbst
    // öffnet sich nichts mehr.
    done(&mut core, Command::CloseSheets);
    let states = approach_leipzig(&mut core, 421, 430);
    let last = states.last().unwrap();
    assert!(last.sheet.is_none());
    let MessageAction::OpenAirport { key } = arrival_offer(last).unwrap().action.clone() else {
        panic!();
    };
    // „Öffnen“.
    done(&mut core, Command::OpenSheet(Sheet::Airport { key }));
    let state = core.display(clock(430.0));
    assert_eq!(
        airport_sheet(&core, &state, "EDDP"),
        Some(SheetHeight::Half)
    );
    assert!(arrival_offer(&state).is_none());
    done(&mut core, Command::CloseSheets);
    for state in approach_leipzig(&mut core, 431, 460) {
        assert!(state.sheet.is_none() && arrival_offer(&state).is_none());
    }

    // Abgestellt: nichts.
    let mut core = fresh();
    assert!(core.arrival_sheet_automatic());
    done(&mut core, Command::SetArrivalSheet { automatic: false });
    assert!(!core.arrival_sheet_automatic());
    planned_into_leipzig(&mut core);
    for state in approach_leipzig(&mut core, 0, 420) {
        assert!(state.sheet.is_none() && arrival_offer(&state).is_none());
    }
    // Mit offenem Blatt ebenso.
    done(&mut core, Command::OpenSheet(Sheet::Nearest));
    for state in approach_leipzig(&mut core, 421, 440) {
        assert!(arrival_offer(&state).is_none());
    }
}
