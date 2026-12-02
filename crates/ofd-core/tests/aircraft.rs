//! Nachweise für M9 in `docs/parity.md`, soweit sie im Kern liegen:
//! ACFT-002 (Steig- und Sinkflug im Navlog), ACFT-006 (Flugzeugprofil Stufe
//! 2), FUEL-003 (Kraftstoff fürs Rollen), WB-001 bis WB-003 (Masse und
//! Schwerpunkt), BRF-003 (Zeile in „Bereit zum Flug“), CHK-001 und CHK-002
//! (Checklisten) und PHASE-011 (Schwellen aus dem Flugzeugprofil).
//!
//! Flugplätze sind der echte Export von openAIP für DE vom 28.11.2026 aus
//! `fixtures/openaip/` (CC BY-NC 4.0). Die Zahlen der Flugzeuge sind
//! erfunden; sie stehen für kein Muster.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Read;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use flate2::read::GzDecoder;
use ofd_core::{
    AircraftId, Briefing, BriefingState, BriefingTarget, BriefingTopic, ChecklistBoard,
    ChecklistId, Clock, Command, Core, CoreError, DataStatus, FlightId, FuelState, Hangar,
    LoadingGap, LoadingState, NavlogState, Outcome, Profile, ProfileRequest, RouteEdit,
    RouteStatus, WaypointRef,
};
use ofd_flight::{
    AircraftError, AircraftKind, AircraftProfile, ArmUnit, CgDeviation, Checklist, ChecklistError,
    ChecklistKind, EnvelopePoint, FuelFlow, FuelLoad, FuelVolume, LoadIssue, LoadMoment, LoadSheet,
    LoadSheetError, LoadStation, Loading, MassUnit, PositionFix, SpeedUnit, VerticalPerformance,
    Wind, mass_balance,
};
use ofd_geo::LatLon;
use ofd_navdata::{CalendarDate, NavData, NavStore, PackageSource, openaip};
use ofd_units::{AltitudeAmsl, Distance, Mass, Speed, TrueCourse};
use serde_json::Value;

/// Sekunden seit 1970 am 29.11.2026 um 10:33:52 UTC.
const UNIX_2026_11_29: f64 = 1_795_948_432.0;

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

/// Flugplätze, Funkfeuer und Meldepunkte für DE; Lufträume braucht hier
/// kein Test.
fn germany() -> &'static NavData {
    static DATA: OnceLock<NavData> = OnceLock::new();
    DATA.get_or_init(|| NavData {
        airports: openaip::airports(&export("apt"), as_of()).unwrap().records,
        ..NavData::default()
    })
}

fn status() -> DataStatus {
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
    }
}

fn core() -> Core {
    Core::with_store(NavStore::in_memory(germany()).unwrap(), status())
}

fn clock(monotonic_s: f64) -> Clock {
    Clock::from_seconds(monotonic_s, UNIX_2026_11_29 + monotonic_s).unwrap()
}

fn kt(value: f64) -> Speed {
    Speed::from_kt(value).unwrap()
}

fn liters(value: f64) -> FuelVolume {
    FuelVolume::from_liters(value).unwrap()
}

fn flow(value: f64) -> FuelFlow {
    FuelFlow::from_liters_per_hour(value).unwrap()
}

fn kg(value: f64) -> Mass {
    Mass::from_kg(value).unwrap()
}

fn meters(value: f64) -> Distance {
    Distance::from_m(value).unwrap()
}

fn feet(value: f64) -> AltitudeAmsl {
    AltitudeAmsl::from_ft(value).unwrap()
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

/// Liest eine Zahl, die in der Datei als Text steht, etwa `"0.245"`.
fn decimal(value: &Value) -> f64 {
    value.as_str().unwrap().parse().unwrap()
}

fn hangar(core: &mut Core, command: Command) -> Result<Hangar, CoreError> {
    match core.execute(command)? {
        Outcome::Hangar(hangar) => Ok(hangar),
        other => panic!("{other:?}"),
    }
}

fn create(core: &mut Core, profile: AircraftProfile) -> AircraftId {
    hangar(
        core,
        Command::CreateAircraft {
            profile,
            clock: clock(0.0),
        },
    )
    .unwrap()
    .changed
    .unwrap()
}

fn route(core: &mut Core, command: Command) -> Result<RouteStatus, CoreError> {
    match core.execute(command)? {
        Outcome::Route(status) => Ok(*status),
        other => panic!("{other:?}"),
    }
}

fn choose(core: &mut Core, aircraft: Option<AircraftId>) -> RouteStatus {
    route(
        core,
        Command::SetFlightAircraft {
            aircraft,
            clock: clock(0.0),
        },
    )
    .unwrap()
}

fn append(core: &mut Core, code: &str) -> RouteStatus {
    route(
        core,
        Command::EditRoute(RouteEdit::Append(WaypointRef::Airport(code.to_owned()))),
    )
    .unwrap()
}

fn altitude(core: &mut Core, value: Option<f64>) {
    core.execute(Command::SetPlannedAltitude(value.map(feet)))
        .unwrap();
}

fn fuel_on_board(core: &mut Core, value: Option<f64>) {
    route(
        core,
        Command::SetFuelOnBoard {
            fuel: value.map(liters),
            clock: clock(0.0),
        },
    )
    .unwrap();
}

fn load(core: &mut Core, station: u32, mass_kg: Option<f64>) -> Result<LoadingState, CoreError> {
    let command = Command::SetStationLoad {
        station,
        mass: mass_kg.map(kg),
        clock: clock(0.0),
    };
    match core.execute(command)? {
        Outcome::Loading(state) => Ok(*state),
        other => panic!("{other:?}"),
    }
}

fn board(core: &mut Core, command: Command) -> Result<ChecklistBoard, CoreError> {
    match core.execute(command)? {
        Outcome::Checklists(board) => Ok(board),
        other => panic!("{other:?}"),
    }
}

fn briefing(core: &mut Core) -> Briefing {
    let command = Command::DescribeBriefing {
        clock: clock(0.0),
        local_offset_s: None,
    };
    match core.execute(command).unwrap() {
        Outcome::Briefing(briefing) => briefing,
        other => panic!("{other:?}"),
    }
}

fn state_of(briefing: &Briefing, topic: BriefingTopic) -> (BriefingState, &str, &BriefingTarget) {
    let row = briefing.rows.iter().find(|row| row.topic == topic).unwrap();
    (row.state, row.reason.as_str(), &row.target)
}

fn new_flight(core: &mut Core, time: f64) -> FlightId {
    core.execute(Command::NewFlight { clock: clock(time) })
        .unwrap();
    core.flight_status().id
}

fn open_flight(core: &mut Core, id: FlightId, time: f64) {
    core.execute(Command::OpenFlight {
        id,
        clock: clock(time),
    })
    .unwrap();
}

fn restarted(saved: &str) -> Core {
    let mut core = core();
    core.execute(Command::RestoreFlights {
        snapshot: saved.to_owned(),
        clock: clock(0.0),
    })
    .unwrap();
    core
}

/// Ein erfundenes Beladeblatt in kg und m: 530 kg leer bei 0,245 m, zwei
/// Stationen, Tank bei 0,824 m, Hüllkurve mit schräger vorderer Grenze.
fn sheet() -> LoadSheet {
    let point = |arm: f64, mass: f64| EnvelopePoint {
        arm: meters(arm),
        mass: kg(mass),
    };
    LoadSheet {
        stations: vec![
            LoadStation {
                id: 1,
                name: "Pilot und Fluggast".to_owned(),
                arm: meters(0.143),
                max_mass: None,
            },
            LoadStation {
                id: 2,
                name: "Gepäck".to_owned(),
                arm: meters(0.824),
                max_mass: Some(kg(20.0)),
            },
        ],
        fuel_arm: Some(meters(0.824)),
        fuel_density_kg_per_l: Some(0.72),
        envelope: vec![
            point(0.202, 520.0),
            point(0.202, 730.0),
            point(0.208, 750.0),
            point(0.386, 750.0),
            point(0.386, 520.0),
        ],
        ..LoadSheet::new(kg(530.0), meters(0.245), kg(750.0))
    }
}

/// Ein erfundener Zweisitzer mit allem aus Stufe 2: 110 kt, 28 l/h, 100 l
/// ausfliegbar, Steigflug 600 ft/min bei 75 kt und 36 l/h, Sinkflug
/// 500 ft/min bei 115 kt und 18 l/h, 3 l fürs Rollen, VS0 45 kt.
fn two_seater() -> AircraftProfile {
    AircraftProfile {
        registration: Some("D-ETWO".to_owned()),
        kind: Some(AircraftKind::Aeroplane),
        cruise_speed: Some(kt(110.0)),
        fuel_flow: Some(flow(28.0)),
        usable_fuel: Some(liters(100.0)),
        reserve: Duration::from_secs(45 * 60),
        climb: Some(VerticalPerformance {
            rate: Speed::from_ft_per_min(600.0).unwrap(),
            true_airspeed: Some(kt(75.0)),
            fuel_flow: Some(flow(36.0)),
        }),
        descent: Some(VerticalPerformance {
            rate: Speed::from_ft_per_min(500.0).unwrap(),
            true_airspeed: Some(kt(115.0)),
            fuel_flow: Some(flow(18.0)),
        }),
        taxi_fuel: Some(liters(3.0)),
        stall_speed: Some(kt(45.0)),
        load_sheet: Some(sheet()),
        ..AircraftProfile::named("Zweisitzer")
    }
}

fn checklist(name: &str, kind: ChecklistKind, text: &str) -> Checklist {
    Checklist::from_text(name, kind, text).unwrap()
}

fn before_start() -> Checklist {
    checklist(
        "Vor dem Anlassen",
        ChecklistKind::Normal,
        "Vorflugkontrolle .... durchgeführt\nGurte .... angelegt\nBremse .... gesetzt",
    )
}

fn engine_failure() -> Checklist {
    checklist(
        "Motorausfall",
        ChecklistKind::Emergency,
        "Geschwindigkeit .... 68 kt\nLandefeld .... wählen",
    )
}

fn add_checklist(core: &mut Core, aircraft: AircraftId, list: Checklist) -> ChecklistId {
    let hangar = hangar(
        core,
        Command::CreateChecklist {
            aircraft,
            checklist: list,
            clock: clock(0.0),
        },
    )
    .unwrap();
    hangar
        .aircraft
        .iter()
        .find(|stored| stored.id == aircraft)
        .unwrap()
        .checklists
        .last()
        .unwrap()
        .id
}

// ---------------------------------------------------------------------------
// ACFT-002 Steig- und Sinkflug im Navlog, FUEL-003 Kraftstoff fürs Rollen
// ---------------------------------------------------------------------------

/// ACFT-002, FUEL-003: Zeit und Kraftstoff je Leg, das Ende des Steigflugs,
/// der Beginn des Sinkflugs und der Kraftstoff im Ganzen stimmen mit der
/// unabhängigen Rechnung überein, die den Steig- und Sinkflug Sekunde für
/// Sekunde fliegt. Gefordert sind 1 s und 0,01 l.
#[test]
fn acft_002_navlog_with_climb_matches_the_independent_calculation() {
    let text = std::fs::read_to_string(fixtures().join("flight/climb-de.json")).unwrap();
    let fixture: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(fixture["id"], "ACFT-002");
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 9);
    let (mut worst_s, mut worst_l, mut worst_nm): (f64, f64, f64) = (0.0, 0.0, 0.0);

    for case in cases {
        let name = case["name"].as_str().unwrap();
        let mut core = core();
        let side = |value: &Value| {
            (!value.is_null()).then(|| VerticalPerformance {
                rate: Speed::from_ft_per_min(number(&value["rate_ft_per_min"])).unwrap(),
                true_airspeed: value["true_airspeed_kt"].as_f64().map(kt),
                fuel_flow: value["fuel_flow_l_per_h"].as_f64().map(flow),
            })
        };
        let profile = AircraftProfile {
            cruise_speed: Some(kt(number(&case["true_airspeed_kt"]))),
            fuel_flow: Some(flow(number(&case["fuel_flow_l_per_h"]))),
            usable_fuel: Some(liters(400.0)),
            reserve: Duration::from_secs_f64(number(&case["reserve_min"]) * 60.0),
            climb: side(&case["climb"]),
            descent: side(&case["descent"]),
            taxi_fuel: case["taxi_fuel_l"].as_f64().map(liters),
            ..AircraftProfile::named("Fall")
        };
        let aircraft = create(&mut core, profile);
        choose(&mut core, Some(aircraft));
        altitude(&mut core, Some(number(&case["cruise_altitude_ft"])));
        let wind = case["wind_from_deg"].as_f64().map(|from| Wind {
            from: TrueCourse::from_degrees(from).unwrap(),
            speed: kt(number(&case["wind_speed_kt"])),
        });
        route(
            &mut core,
            Command::SetWind {
                wind,
                clock: clock(0.0),
            },
        )
        .unwrap();
        let mut status = None;
        for code in case["waypoints"].as_array().unwrap() {
            status = Some(append(&mut core, code.as_str().unwrap()));
        }
        let plan = status.unwrap().plan.unwrap();
        let NavlogState::Computed(navlog) = &plan.navlog else {
            panic!("{name}: {:?}", plan.navlog);
        };
        let vertical = navlog.vertical.as_ref().unwrap();
        // Die Platzhöhen kommen aus denselben Daten.
        let field = |altitude: Option<AltitudeAmsl>, key: &str| {
            assert!(
                (altitude.unwrap().as_ft() - number(&case[key])).abs() < 0.01,
                "{name}"
            );
        };
        field(vertical.plan.departure, "departure_elevation_ft");
        field(vertical.plan.destination, "destination_elevation_ft");

        let mut seconds = |got: Duration, want: &Value, what: &str| {
            let off = (got.as_secs_f64() - number(want)).abs();
            worst_s = worst_s.max(off);
            assert!(off < 1.0, "{name}, {what}: {off} s");
        };
        let mut fuel = |got: Option<FuelVolume>, want: &Value, what: &str| {
            let off = (got.unwrap().as_liters() - number(want)).abs();
            worst_l = worst_l.max(off);
            assert!(off < 0.01, "{name}, {what}: {off} l");
        };
        let mut miles = |got: Distance, want: &Value, what: &str| {
            let off = (got.as_nm() - number(want)).abs();
            worst_nm = worst_nm.max(off);
            assert!(off < 0.01, "{name}, {what}: {off} NM");
        };
        let height = |got: AltitudeAmsl, want: &Value, what: &str| {
            let off = (got.as_ft() - number(want)).abs();
            assert!(off < 1.0, "{name}, {what}: {off} ft");
        };

        let expected = case["legs"].as_array().unwrap();
        assert_eq!(navlog.legs.len(), expected.len(), "{name}");
        for (leg, want) in navlog.legs.iter().zip(expected) {
            let what = format!("{} – {}", want["from"], want["to"]);
            seconds(leg.time, &want["time_s"], &what);
            seconds(leg.elapsed, &want["elapsed_s"], &what);
            fuel(leg.fuel, &want["fuel_l"], &what);
            miles(leg.distance, &want["distance_nm"], &what);
            miles(leg.climb, &want["climb_nm"], &what);
            miles(leg.descent, &want["descent_nm"], &what);
            height(leg.end_altitude.unwrap(), &want["end_altitude_ft"], &what);
        }
        for (mark, want, what) in [
            (
                vertical.top_of_climb,
                &case["top_of_climb"],
                "Ende des Steigflugs",
            ),
            (
                vertical.top_of_descent,
                &case["top_of_descent"],
                "Beginn des Sinkflugs",
            ),
        ] {
            assert_eq!(mark.is_some(), !want.is_null(), "{name}, {what}");
            let Some(mark) = mark else { continue };
            miles(mark.distance, &want["distance_nm"], what);
            seconds(mark.elapsed, &want["elapsed_s"], what);
            height(mark.altitude, &want["altitude_ft"], what);
            assert_eq!(mark.leg as u64, want["leg"].as_u64().unwrap(), "{name}");
        }
        assert_eq!(
            vertical.reaches_cruise,
            case["reaches_cruise"].as_bool().unwrap(),
            "{name}"
        );
        height(vertical.highest, &case["highest_ft"], "höchste Höhe");
        for (totals, want, what) in [
            (vertical.climb, &case["climb_totals"], "Steigflug"),
            (vertical.descent, &case["descent_totals"], "Sinkflug"),
        ] {
            assert_eq!(totals.is_some(), !want.is_null(), "{name}, {what}");
            let Some(totals) = totals else { continue };
            miles(totals.distance, &want["distance_nm"], what);
            seconds(totals.time, &want["time_s"], what);
            fuel(totals.fuel, &want["fuel_l"], what);
            assert!(
                (totals.shallowest_ft_per_nm - number(&want["shallowest_ft_per_nm"])).abs() < 0.01,
                "{name}, {what}"
            );
        }
        seconds(navlog.total_time, &case["total_time_s"], "Flugzeit");
        fuel(navlog.trip_fuel, &case["trip_fuel_l"], "Kraftstoff Route");
        fuel(navlog.reserve_fuel, &case["reserve_fuel_l"], "Reserve");
        fuel(navlog.required_fuel, &case["required_fuel_l"], "Bedarf");
        assert_eq!(
            navlog.taxi_fuel.map(FuelVolume::as_liters),
            case["taxi_fuel_l"].as_f64(),
            "{name}"
        );

        // FUEL-003: Der Kraftstoff des Flugs zieht das Rollen vor dem
        // Abheben ab und sagt, was er enthält.
        let FuelState::Assessed(fuel_plan) = &plan.fuel else {
            panic!("{name}: {:?}", plan.fuel);
        };
        let taxi = case["taxi_fuel_l"].as_f64().unwrap_or(0.0);
        assert!(fuel_plan.includes_climb, "{name}");
        assert_eq!(fuel_plan.taxi.is_some(), taxi > 0.0, "{name}");
        assert!((fuel_plan.at_takeoff.as_liters() - (400.0 - taxi)).abs() < 1e-9);
        assert!(
            (fuel_plan.at_landing.as_liters() - (400.0 - taxi - number(&case["trip_fuel_l"])))
                .abs()
                < 0.01,
            "{name}"
        );
    }
    // Erreicht wird viel mehr als gefordert.
    assert!(
        worst_s < 0.01 && worst_l < 0.0001 && worst_nm < 0.0001,
        "{worst_s} s, {worst_l} l, {worst_nm} NM"
    );
}

/// ACFT-002: Das Vertikalprofil zeigt den geplanten Höhenverlauf, und die
/// tiefste mögliche Höhe liegt nie über ihm. Ohne Steig- und Sinkrate im
/// Profil bleibt alles wie vor M9.
#[test]
fn acft_002_planned_altitude_in_the_profile() {
    let mut core = core();
    let aircraft = create(&mut core, two_seater());
    choose(&mut core, Some(aircraft));
    altitude(&mut core, Some(5000.0));
    append(&mut core, "EDAZ");
    let status = append(&mut core, "EDDC");
    let plan = status.plan.unwrap();
    let navlog = plan.navlog.computed().unwrap();
    let vertical = navlog.vertical.as_ref().unwrap();
    assert!(vertical.reaches_cruise);
    assert_eq!(vertical.points.len(), 4);

    let profile = |core: &mut Core| -> Profile {
        let request = ProfileRequest {
            clock: clock(0.0),
            columns: 60,
            reach: Distance::from_nm(20.0).unwrap(),
            whole_route: true,
        };
        match core.execute(Command::DescribeProfile(request)).unwrap() {
            Outcome::Profile(profile) => *profile,
            other => panic!("{other:?}"),
        }
    };
    let shown = profile(&mut core);
    assert_eq!(
        shown.planned_altitude,
        vertical
            .points
            .iter()
            .map(|mark| (mark.distance, mark.altitude))
            .collect::<Vec<_>>()
    );
    // Start auf Platzhöhe (41 m), oben 5000 ft, Ziel auf Platzhöhe (218 m).
    let heights: Vec<f64> = shown
        .planned_altitude
        .iter()
        .map(|(_, altitude)| altitude.as_ft())
        .collect();
    assert!((heights[0] - 41.0 / 0.3048).abs() < 0.01);
    assert_eq!((heights[1], heights[2]), (5000.0, 5000.0));
    assert!((heights[3] - 218.0 / 0.3048).abs() < 0.01);
    // Die tiefste mögliche Höhe ist an jedem ihrer Punkte höchstens die
    // geplante: Der Bereich der Luftraumprüfung wird durch das Profil nie
    // enger (Entscheidung 0010).
    let planned_at = |distance: Distance| {
        let points = &shown.planned_altitude;
        points
            .windows(2)
            .find(|pair| distance.as_m() <= pair[1].0.as_m() + 0.001)
            .map(|pair| {
                let run = (pair[1].0 - pair[0].0).as_m();
                let share = if run > 0.0 {
                    (distance - pair[0].0).as_m() / run
                } else {
                    0.0
                };
                pair[0].1.as_ft() + (pair[1].1.as_ft() - pair[0].1.as_ft()) * share
            })
            .unwrap()
    };
    assert!(shown.lowest.len() >= 4);
    for (distance, lowest) in &shown.lowest {
        assert!(
            lowest.as_ft() <= planned_at(*distance) + 0.01,
            "{distance:?}"
        );
    }

    // Ohne Steig- und Sinkflug im Profil: kein geplanter Verlauf, und Zeit
    // und Kraftstoff sind die des Reiseflugs.
    let plain = AircraftProfile {
        climb: None,
        descent: None,
        ..two_seater()
    };
    hangar(
        &mut core,
        Command::UpdateAircraft {
            id: aircraft,
            profile: plain,
            clock: clock(10.0),
        },
    )
    .unwrap();
    let status = core.route_status();
    let cruise_only = status.plan.unwrap();
    let cruise_log = cruise_only.navlog.computed().unwrap();
    assert_eq!(cruise_log.vertical, None);
    assert!(cruise_log.total_time < navlog.total_time);
    assert!(profile(&mut core).planned_altitude.is_empty());
    let FuelState::Assessed(fuel) = &cruise_only.fuel else {
        panic!("{:?}", cruise_only.fuel);
    };
    assert!(!fuel.includes_climb);
    assert_eq!(fuel.taxi, Some(liters(3.0)));
}

/// FUEL-003: Die Zeile „Kraftstoff“ sagt, ob Rollen und Steigflug enthalten
/// sind.
#[test]
fn fuel_003_briefing_says_what_the_fuel_includes() {
    let mut core = core();
    let aircraft = create(&mut core, two_seater());
    choose(&mut core, Some(aircraft));
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    fuel_on_board(&mut core, Some(80.0));
    let reason = |core: &mut Core| {
        let list = briefing(core);
        let (state, reason, _) = state_of(&list, BriefingTopic::Fuel);
        assert_eq!(state, BriefingState::Ok, "{reason}");
        reason.to_owned()
    };
    // Ohne geplante Flughöhe gibt es keinen Steigflug.
    assert!(
        reason(&mut core).ends_with("gerechnet, mit Rollen, ohne Steigflug"),
        "{}",
        reason(&mut core)
    );
    altitude(&mut core, Some(5000.0));
    let with_climb = reason(&mut core);
    assert!(
        with_climb.ends_with("gerechnet, mit Rollen und Steigflug"),
        "{with_climb}"
    );
    let update = |core: &mut Core, profile: AircraftProfile| {
        hangar(
            core,
            Command::UpdateAircraft {
                id: aircraft,
                profile,
                clock: clock(10.0),
            },
        )
        .unwrap();
    };
    update(
        &mut core,
        AircraftProfile {
            taxi_fuel: None,
            ..two_seater()
        },
    );
    assert!(reason(&mut core).ends_with("gerechnet, mit Steigflug, ohne Rollen"));
    update(
        &mut core,
        AircraftProfile {
            taxi_fuel: None,
            climb: None,
            descent: None,
            ..two_seater()
        },
    );
    assert!(reason(&mut core).ends_with("gerechnet, ohne Rollen und Steigflug"));
}

// ---------------------------------------------------------------------------
// ACFT-006 Flugzeugprofil Stufe 2
// ---------------------------------------------------------------------------

/// ACFT-006: Steigflug, Sinkflug, Rollen, Mindestgeschwindigkeit,
/// Beladeblatt und Checklisten überstehen einen Neustart, und ein Stand aus
/// der Zeit vor M9 (Format 1) lässt sich weiter lesen.
#[test]
fn acft_006_stage_two_survives_a_restart_and_old_snapshots_still_load() {
    let mut core = core();
    let aircraft = create(&mut core, two_seater());
    let normal = add_checklist(&mut core, aircraft, before_start());
    add_checklist(&mut core, aircraft, engine_failure());
    // Ein zweites Beladeblatt in lb und in, damit auch die Einheiten
    // gespeichert sind.
    let imperial = LoadSheet {
        mass_unit: MassUnit::Pounds,
        arm_unit: ArmUnit::Inches,
        max_landing_mass: Some(Mass::from_lb(2250.0).unwrap()),
        max_zero_fuel_mass: Some(Mass::from_lb(2100.0).unwrap()),
        ..LoadSheet::new(
            Mass::from_lb(1460.0).unwrap(),
            Distance::from_in(38.0).unwrap(),
            Mass::from_lb(2300.0).unwrap(),
        )
    };
    create(
        &mut core,
        AircraftProfile {
            load_sheet: Some(imperial),
            ..AircraftProfile::named("Viersitzer")
        },
    );
    choose(&mut core, Some(aircraft));
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    load(&mut core, 1, Some(150.0)).unwrap();
    load(&mut core, 2, Some(10.0)).unwrap();
    board(
        &mut core,
        Command::CheckNextItem {
            checklist: normal,
            clock: clock(5.0),
        },
    )
    .unwrap();
    let saved = core.flights_snapshot().unwrap();
    assert!(saved.starts_with("{\"format\":2,"), "{saved}");

    let mut again = restarted(&saved);
    assert_eq!(
        hangar(&mut again, Command::ListAircraft).unwrap(),
        hangar(&mut core, Command::ListAircraft).unwrap()
    );
    assert_eq!(again.flight_status(), core.flight_status());
    assert_eq!(again.checklist_board(), core.checklist_board());
    assert_eq!(again.flights_snapshot().unwrap(), saved);

    // Der Stand aus M8: zwei Flugzeuge, zwei Flüge, keine Angaben aus M9.
    let old = include_str!("data/flights-format-1.json");
    assert!(old.starts_with("{\"format\":1,"));
    let mut upgraded = restarted(old);
    let stored = hangar(&mut upgraded, Command::ListAircraft).unwrap();
    assert_eq!(stored.aircraft.len(), 2);
    let tourer = &stored.aircraft[0];
    assert_eq!(tourer.profile.name, "Reiseflugzeug");
    assert_eq!(tourer.profile.cruise_speed, Some(kt(110.0)));
    assert_eq!(
        (
            tourer.profile.climb,
            tourer.profile.descent,
            tourer.profile.taxi_fuel,
            tourer.profile.stall_speed,
            tourer.profile.load_sheet.clone()
        ),
        (None, None, None, None, None)
    );
    assert!(tourer.checklists.is_empty());
    let status = upgraded.flight_status();
    assert_eq!(status.aircraft.unwrap().profile.name, "UL");
    assert!(status.extras.loading.is_empty() && status.extras.checks.is_empty());
    let names: Vec<String> = upgraded
        .route_status()
        .waypoints
        .iter()
        .map(|waypoint| waypoint.name.clone())
        .collect();
    assert_eq!(names, ["EDAZ", "EDDP"]);
    // Gespeichert wird im neuen Format.
    assert!(
        upgraded
            .flights_snapshot()
            .unwrap()
            .starts_with("{\"format\":2,")
    );
}

/// ACFT-006: Unbrauchbare Angaben der Stufe 2 werden mit Grund abgelehnt
/// und ändern nichts.
#[test]
fn acft_006_unusable_values_are_rejected_by_the_command() {
    let mut core = core();
    let rejected = |core: &mut Core, profile: AircraftProfile| {
        let result = hangar(
            core,
            Command::CreateAircraft {
                profile,
                clock: clock(0.0),
            },
        );
        match result {
            Err(CoreError::Aircraft(err)) => err,
            other => panic!("{other:?}"),
        }
    };
    let slow_climb = AircraftProfile {
        climb: Some(VerticalPerformance {
            rate: Speed::from_ft_per_min(10.0).unwrap(),
            true_airspeed: None,
            fuel_flow: None,
        }),
        ..two_seater()
    };
    assert_eq!(rejected(&mut core, slow_climb), AircraftError::ClimbRate);
    let thirsty = AircraftProfile {
        taxi_fuel: Some(liters(500.0)),
        ..two_seater()
    };
    assert_eq!(rejected(&mut core, thirsty), AircraftError::TaxiFuel);
    let stalled = AircraftProfile {
        stall_speed: Some(kt(5.0)),
        ..two_seater()
    };
    assert_eq!(rejected(&mut core, stalled), AircraftError::StallSpeed);
    // Ein Beladeblatt, dessen Leermasse über der Abflugmasse liegt.
    let heavy = AircraftProfile {
        load_sheet: Some(LoadSheet {
            empty_mass: kg(800.0),
            ..sheet()
        }),
        ..two_seater()
    };
    assert!(matches!(
        rejected(&mut core, heavy),
        AircraftError::LoadSheet(LoadSheetError::MaxTakeoffMass)
    ));
    assert!(
        hangar(&mut core, Command::ListAircraft)
            .unwrap()
            .aircraft
            .is_empty()
    );
}

// ---------------------------------------------------------------------------
// WB-001 Masse und Schwerpunkt rechnen
// ---------------------------------------------------------------------------

fn sheet_from(value: &Value) -> LoadSheet {
    let mass_unit = MassUnit::from_code(value["mass_unit"].as_str().unwrap()).unwrap();
    let arm_unit = ArmUnit::from_code(value["arm_unit"].as_str().unwrap()).unwrap();
    let mass = |value: &Value| mass_unit.mass(decimal(value)).unwrap();
    let arm = |value: &Value| arm_unit.arm(decimal(value)).unwrap();
    let optional_mass = |value: &Value| (!value.is_null()).then(|| mass(value));
    LoadSheet {
        mass_unit,
        arm_unit,
        max_landing_mass: optional_mass(&value["max_landing_mass"]),
        max_zero_fuel_mass: optional_mass(&value["max_zero_fuel_mass"]),
        stations: value["stations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|station| LoadStation {
                id: u32::try_from(station["id"].as_u64().unwrap()).unwrap(),
                name: station["name"].as_str().unwrap().to_owned(),
                arm: arm(&station["arm"]),
                max_mass: optional_mass(&station["max_mass"]),
            })
            .collect(),
        fuel_arm: Some(arm(&value["fuel_arm"])),
        fuel_density_kg_per_l: Some(decimal(&value["fuel_density_kg_per_l"])),
        envelope: value["envelope"]
            .as_array()
            .unwrap()
            .iter()
            .map(|point| EnvelopePoint {
                arm: arm(&point[0]),
                mass: mass(&point[1]),
            })
            .collect(),
        ..LoadSheet::new(
            mass(&value["empty_mass"]),
            arm(&value["empty_arm"]),
            mass(&value["max_takeoff_mass"]),
        )
    }
    .checked()
    .unwrap()
}

/// WB-001: Masse und Schwerpunkt ohne Kraftstoff, beim Abflug und bei der
/// Landung, die Lage zur Hüllkurve und die überschrittenen Höchstmassen
/// stimmen mit der unabhängigen Rechnung überein, die mit Brüchen in den
/// Einheiten des Beladeblatts rechnet. Gefordert sind 0,1 kg und 1 mm.
#[test]
fn wb_001_mass_balance_matches_the_independent_calculation() {
    let text = std::fs::read_to_string(fixtures().join("flight/mass-balance.json")).unwrap();
    let fixture: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(fixture["id"], "WB-001");
    let cases = fixture["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 16);
    let (mut worst_kg, mut worst_m): (f64, f64) = (0.0, 0.0);
    let mut outside = 0;

    for case in cases {
        let name = case["name"].as_str().unwrap();
        let sheet = sheet_from(&case["sheet"]);
        let mut loading = Loading::default();
        for entry in case["loading"].as_array().unwrap() {
            loading.set(
                u32::try_from(entry["station"].as_u64().unwrap()).unwrap(),
                Some(sheet.mass_unit.mass(decimal(&entry["mass"])).unwrap()),
            );
        }
        let fuel = FuelLoad {
            at_takeoff: liters(number(&case["fuel_at_takeoff_l"])),
            trip: case["trip_fuel_l"].as_f64().map(liters),
        };
        let result = mass_balance(&sheet, &loading, fuel);
        assert_eq!(result.cg_checked, !sheet.envelope.is_empty(), "{name}");

        let mut codes = Vec::new();
        let mut deviations = Vec::new();
        for issue in &result.problems {
            codes.push(match issue {
                LoadIssue::StationOverMax { .. } => "station-over-max",
                LoadIssue::OverMaxTakeoff { .. } => "over-max-takeoff",
                LoadIssue::OverMaxLanding { .. } => "over-max-landing",
                LoadIssue::OverMaxZeroFuel { .. } => "over-max-zero-fuel",
                LoadIssue::CgOutside { when, deviation } => {
                    let code = match when {
                        LoadMoment::Takeoff => "cg-takeoff",
                        LoadMoment::Landing => "cg-landing",
                        other => panic!("{name}: {other:?}"),
                    };
                    deviations.push((code, *deviation));
                    code
                }
                LoadIssue::UnknownStation { .. } => panic!("{name}: {issue:?}"),
            });
        }
        codes.sort_unstable();
        let expected: Vec<&str> = case["problems"]
            .as_array()
            .unwrap()
            .iter()
            .map(|code| code.as_str().unwrap())
            .collect();
        assert_eq!(codes, expected, "{name}");
        assert_eq!(result.within_limits(), expected.is_empty(), "{name}");

        let mut check = |point: ofd_flight::LoadPoint, want: &Value, code: &str| {
            let (off_kg, off_m) = (
                (point.mass.as_kg() - number(&want["mass_kg"])).abs(),
                (point.arm.as_m() - number(&want["arm_m"])).abs(),
            );
            worst_kg = worst_kg.max(off_kg);
            worst_m = worst_m.max(off_m);
            assert!(off_kg < 0.1 && off_m < 0.001, "{name}, {code}");
            assert!(
                (point.moment_kg_m() - number(&want["moment_kg_m"])).abs() < 0.01,
                "{name}, {code}"
            );
            // Wie weit der Schwerpunkt außerhalb liegt.
            let Some((_, deviation)) = deviations.iter().find(|(at, _)| *at == code) else {
                return;
            };
            outside += 1;
            let by = |distance: &Distance| {
                assert!(
                    (distance.as_m() - number(&want["deviation_m"])).abs() < 0.0001,
                    "{name}, {code}"
                );
            };
            match (want["deviation"].as_str().unwrap(), deviation) {
                ("forward", CgDeviation::Forward(distance))
                | ("aft", CgDeviation::Aft(distance)) => by(distance),
                ("no-range", CgDeviation::NoRangeAtMass) => {}
                other => panic!("{name}, {code}: {other:?}"),
            }
        };
        check(result.zero_fuel, &case["zero_fuel"], "zero-fuel");
        check(result.takeoff, &case["takeoff"], "cg-takeoff");
        assert_eq!(
            result.landing.is_some(),
            !case["landing"].is_null(),
            "{name}"
        );
        if let Some(landing) = result.landing {
            check(landing, &case["landing"], "cg-landing");
        }
    }
    assert_eq!(outside, 9);
    assert!(
        worst_kg < 1e-6 && worst_m < 1e-9,
        "{worst_kg} kg, {worst_m} m"
    );
}

// ---------------------------------------------------------------------------
// WB-002 Beladung je Flug, WB-003 Ergebnis mit Kraftstoff und Navlog
// ---------------------------------------------------------------------------

/// WB-002: Die Beladung ist ein Command und gehört zum Flug. Sie übersteht
/// den Wechsel zwischen Flügen und einen Neustart, geht nicht in die Kopie
/// eines Flugs und fällt weg, wenn der Flug ein anderes Flugzeug bekommt.
#[test]
fn wb_002_loading_belongs_to_the_flight() {
    let mut core = core();
    // Ohne Flugzeug und ohne Beladeblatt gibt es nichts zu beladen.
    assert_eq!(load(&mut core, 1, Some(80.0)), Err(CoreError::NoLoadSheet));
    let bare = create(&mut core, AircraftProfile::named("Ohne Beladeblatt"));
    choose(&mut core, Some(bare));
    assert_eq!(load(&mut core, 1, Some(80.0)), Err(CoreError::NoLoadSheet));

    let aircraft = create(&mut core, two_seater());
    choose(&mut core, Some(aircraft));
    let first = core.flight_status().id;
    // Stationen, die es nicht gibt, und unbrauchbare Massen.
    assert_eq!(
        load(&mut core, 7, Some(80.0)),
        Err(CoreError::UnknownStation { station: 7 })
    );
    assert_eq!(
        load(&mut core, 7, None),
        Err(CoreError::UnknownStation { station: 7 })
    );
    assert_eq!(
        core.execute(Command::SetStationLoad {
            station: 1,
            mass: Some(kg(200_000.0)),
            clock: clock(0.0),
        }),
        Err(CoreError::InvalidLoad)
    );
    assert!(core.flight_status().extras.loading.is_empty());

    load(&mut core, 1, Some(150.0)).unwrap();
    let state = load(&mut core, 2, Some(10.0)).unwrap();
    let report = state.assessed().unwrap();
    assert_eq!(report.result.lines.len(), 4);
    assert_eq!(core.flight_status().extras.loading.at(1), Some(kg(150.0)));
    // Eine Angabe zurücknehmen; null Kilogramm ist dagegen eine Angabe.
    load(&mut core, 2, None).unwrap();
    assert_eq!(core.flight_status().extras.loading.at(2), None);
    load(&mut core, 2, Some(0.0)).unwrap();
    assert_eq!(core.flight_status().extras.loading.at(2), Some(kg(0.0)));
    load(&mut core, 2, Some(10.0)).unwrap();

    // Ein zweiter Flug mit demselben Flugzeug ist leer; der erste behält
    // seine Beladung.
    let second = new_flight(&mut core, 100.0);
    assert_eq!(core.flight_status().aircraft.unwrap().id, aircraft);
    assert!(core.flight_status().extras.loading.is_empty());
    assert_eq!(
        core.loading_state(),
        LoadingState::NotAssessed(LoadingGap::NoLoading)
    );
    load(&mut core, 1, Some(70.0)).unwrap();
    open_flight(&mut core, first, 200.0);
    assert_eq!(core.flight_status().extras.loading.at(1), Some(kg(150.0)));
    assert_eq!(core.flight_status().extras.loading.at(2), Some(kg(10.0)));

    // Über einen Neustart.
    let saved = core.flights_snapshot().unwrap();
    let mut again = restarted(&saved);
    assert_eq!(again.flight_status(), core.flight_status());
    open_flight(&mut again, second, 300.0);
    assert_eq!(again.flight_status().extras.loading.at(1), Some(kg(70.0)));

    // „Noch einmal fliegen“ nimmt die Beladung nicht mit: Sie gehört zum
    // Tag.
    core.execute(Command::DuplicateFlight {
        id: first,
        clock: clock(400.0),
    })
    .unwrap();
    assert_eq!(core.flight_status().aircraft.unwrap().id, aircraft);
    assert!(core.flight_status().extras.loading.is_empty());

    // Ein anderes Flugzeug hat andere Stationen: Die Beladung fällt weg.
    open_flight(&mut core, first, 500.0);
    choose(&mut core, Some(bare));
    assert!(core.flight_status().extras.loading.is_empty());
    choose(&mut core, Some(aircraft));
    assert!(core.flight_status().extras.loading.is_empty());

    // Verschwindet eine Station aus dem Beladeblatt, bleibt die Angabe als
    // Mangel sichtbar und lässt sich nur noch zurücknehmen.
    load(&mut core, 1, Some(150.0)).unwrap();
    load(&mut core, 2, Some(10.0)).unwrap();
    let mut smaller = two_seater();
    smaller.load_sheet.as_mut().unwrap().stations.pop();
    hangar(
        &mut core,
        Command::UpdateAircraft {
            id: aircraft,
            profile: smaller,
            clock: clock(600.0),
        },
    )
    .unwrap();
    let state = core.loading_state();
    assert_eq!(
        state.assessed().unwrap().result.problems,
        [LoadIssue::UnknownStation { mass: kg(10.0) }]
    );
    assert_eq!(
        load(&mut core, 2, Some(5.0)),
        Err(CoreError::UnknownStation { station: 2 })
    );
    let state = load(&mut core, 2, None).unwrap();
    assert!(state.assessed().unwrap().result.problems.is_empty());
}

/// WB-003: Das Ergebnis nennt, was fehlt, zieht den Kraftstoff fürs Rollen
/// ab, nimmt den Kraftstoff für die Route aus dem Navlog und sagt, wenn mit
/// vollem Tank gerechnet ist.
#[test]
fn wb_003_loading_state_follows_fuel_and_navlog() {
    let mut core = core();
    assert_eq!(
        core.loading_state(),
        LoadingState::NotAssessed(LoadingGap::NoAircraft)
    );
    let bare = create(&mut core, AircraftProfile::named("Ohne Beladeblatt"));
    choose(&mut core, Some(bare));
    assert_eq!(
        core.loading_state(),
        LoadingState::NotAssessed(LoadingGap::NoLoadSheet)
    );

    // Ein Beladeblatt ohne Hebelarm für den Kraftstoff, ein Flugzeug ohne
    // Tankinhalt.
    let mut no_tank = two_seater();
    no_tank.usable_fuel = None;
    no_tank.load_sheet.as_mut().unwrap().fuel_arm = None;
    no_tank.load_sheet.as_mut().unwrap().fuel_density_kg_per_l = None;
    let aircraft = create(&mut core, no_tank);
    choose(&mut core, Some(aircraft));
    assert_eq!(
        core.loading_state(),
        LoadingState::NotAssessed(LoadingGap::NoLoading)
    );
    assert_eq!(
        load(&mut core, 1, Some(150.0)).unwrap(),
        LoadingState::NotAssessed(LoadingGap::NoFuelArm)
    );
    let mut no_amount = two_seater();
    no_amount.usable_fuel = None;
    let update = |core: &mut Core, profile: AircraftProfile| {
        hangar(
            core,
            Command::UpdateAircraft {
                id: aircraft,
                profile,
                clock: clock(10.0),
            },
        )
        .unwrap();
    };
    update(&mut core, no_amount);
    assert_eq!(
        core.loading_state(),
        LoadingState::NotAssessed(LoadingGap::NoFuelAmount)
    );
    for gap in [
        LoadingGap::NoAircraft,
        LoadingGap::NoLoadSheet,
        LoadingGap::NoLoading,
        LoadingGap::NoFuelArm,
        LoadingGap::NoFuelAmount,
        LoadingGap::MoreFuelThanTank,
    ] {
        assert!(!gap.to_string().is_empty());
        assert!(
            LoadingState::NotAssessed(gap)
                .headline()
                .starts_with("Nicht beurteilt: ")
        );
    }

    // Mit Tankinhalt: gerechnet wird mit vollem Tank (100 l) abzüglich 3 l
    // fürs Rollen, und das Ergebnis sagt es. Ohne Route keine Landung.
    update(&mut core, two_seater());
    load(&mut core, 2, Some(10.0)).unwrap();
    let state = core.loading_state();
    let report = state.assessed().unwrap();
    assert!(report.fuel_assumed_full);
    assert_eq!(report.fuel_on_board, liters(100.0));
    assert_eq!(report.taxi_fuel, Some(liters(3.0)));
    assert_eq!(report.result.fuel_at_takeoff, liters(97.0));
    assert_eq!(report.result.landing, None);
    // Von Hand: 530 kg · 0,245 m + 150 kg · 0,143 m + 10 kg · 0,824 m
    // = 159,54 kg m bei 690 kg; dazu 97 l · 0,72 kg/l = 69,84 kg bei
    // 0,824 m: 217,08816 kg m bei 759,84 kg.
    assert!((report.result.zero_fuel.mass.as_kg() - 690.0).abs() < 1e-9);
    assert!((report.result.zero_fuel.moment_kg_m() - 159.54).abs() < 1e-9);
    assert!((report.result.takeoff.mass.as_kg() - 759.84).abs() < 1e-9);
    assert!((report.result.takeoff.arm.as_m() - 217.088_16 / 759.84).abs() < 1e-9);
    // 9,84 kg zu schwer, und bei dieser Masse hat die Hüllkurve keinen
    // Bereich.
    assert_eq!(report.problems().len(), 2);
    assert!(
        report.problems()[0].starts_with("Abflugmasse 9,8 kg über"),
        "{:?}",
        report.problems()
    );
    assert!(state.headline().starts_with("Nicht zulässig: Abflugmasse"));
    let notices = report.notices();
    assert_eq!(notices.len(), 2, "{notices:?}");
    assert!(notices[0].starts_with("Mit vollem Tank gerechnet (100 l)"));
    assert!(notices[1].starts_with("Landung nicht beurteilt"));

    // Mit 70 l an Bord und einer Route: 67 l beim Abheben, die Landung mit
    // dem Kraftstoff für die Route aus dem Navlog.
    fuel_on_board(&mut core, Some(70.0));
    altitude(&mut core, Some(5000.0));
    append(&mut core, "EDAZ");
    let status = append(&mut core, "EDDC");
    let trip = status
        .plan
        .unwrap()
        .navlog
        .computed()
        .unwrap()
        .trip_fuel
        .unwrap();
    let state = core.loading_state();
    let report = state.assessed().unwrap();
    assert!(!report.fuel_assumed_full);
    assert_eq!(report.result.fuel_at_takeoff, liters(67.0));
    assert_eq!(
        report.result.fuel_at_landing,
        Some(liters(67.0 - trip.as_liters()))
    );
    let landing = report.result.landing.unwrap();
    assert!(
        (landing.mass.as_kg() - (690.0 + (67.0 - trip.as_liters()) * 0.72)).abs() < 1e-9,
        "{landing:?}"
    );
    assert!(report.problems().is_empty() && report.notices().is_empty());
    assert_eq!(
        state.headline(),
        "Masse und Schwerpunkt im zulässigen Bereich"
    );
    // Der Stand des Flugs für die Oberfläche nennt dasselbe.
    assert_eq!(core.flight_status().loading, state);
}

// ---------------------------------------------------------------------------
// BRF-003 Zeile „Masse und Schwerpunkt“
// ---------------------------------------------------------------------------

/// WB-003: Steht nach einem Wechsel oder einer Änderung des Flugzeugs mehr
/// Kraftstoff an Bord, als der Tank fasst, gibt es kein Urteil zu Masse und
/// Schwerpunkt, so wenig wie zum Kraftstoff. Vorher rechnete der Kern mit
/// der Menge weiter, die es nicht geben kann.
#[test]
fn wb_003_more_fuel_than_the_tank_is_not_assessed() {
    let mut core = core();
    let aircraft = create(&mut core, two_seater());
    choose(&mut core, Some(aircraft));
    load(&mut core, 1, Some(150.0)).unwrap();
    fuel_on_board(&mut core, Some(100.0));
    assert!(core.loading_state().assessed().is_some());

    // Derselbe Flug, das Flugzeug fasst jetzt nur noch 80 l.
    let mut smaller_tank = two_seater();
    smaller_tank.usable_fuel = Some(liters(80.0));
    hangar(
        &mut core,
        Command::UpdateAircraft {
            id: aircraft,
            profile: smaller_tank,
            clock: clock(10.0),
        },
    )
    .unwrap();
    let state = core.loading_state();
    assert_eq!(
        state,
        LoadingState::NotAssessed(LoadingGap::MoreFuelThanTank)
    );
    assert_eq!(
        state.headline(),
        "Nicht beurteilt: an Bord ist mehr Kraftstoff angegeben, als der Tank des Flugzeugs fasst"
    );
    let briefing = briefing(&mut core);
    let (row, _, target) = state_of(&briefing, BriefingTopic::MassBalance);
    assert_eq!(row, BriefingState::NotChecked);
    assert_eq!(*target, BriefingTarget::Fuel);

    // Genau der Tankinhalt ist in Ordnung.
    fuel_on_board(&mut core, Some(80.0));
    assert!(core.loading_state().assessed().is_some());
}

/// BRF-003: Die Zeile ist „nicht geprüft“, solange etwas fehlt, und führt
/// an die Stelle, an der es fehlt; sie ist ein Problem, wenn eine Grenze
/// verletzt ist, ein Hinweis, wenn mit Annahmen gerechnet ist, und sonst in
/// Ordnung mit den Zahlen.
#[test]
fn brf_003_mass_and_balance_row() {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    let topic = BriefingTopic::MassBalance;
    assert_eq!(topic.code(), "mass-balance");
    assert_eq!(topic.to_string(), "Masse und Schwerpunkt");
    // Die Zeile steht nach dem Kraftstoff.
    let order: Vec<&str> = BriefingTopic::ALL
        .iter()
        .map(|topic| topic.code())
        .collect();
    assert_eq!(
        order,
        [
            "data",
            "terrain",
            "airspaces",
            "fuel",
            "mass-balance",
            "daylight",
            "weather",
            "notams",
            "flight-plan",
        ]
    );

    let mut core = core();
    let row = |core: &mut Core| {
        let list = briefing(core);
        let (state, reason, target) = state_of(&list, topic);
        (state, reason.to_owned(), target.clone())
    };
    assert_eq!(
        row(&mut core),
        (
            NotChecked,
            "Kein Flugzeug gewählt".to_owned(),
            BriefingTarget::Aircraft
        )
    );
    let bare = create(&mut core, AircraftProfile::named("Ohne Beladeblatt"));
    choose(&mut core, Some(bare));
    assert_eq!(
        row(&mut core),
        (
            NotChecked,
            "Das Flugzeug hat kein Beladeblatt".to_owned(),
            BriefingTarget::Aircraft
        )
    );
    let aircraft = create(&mut core, two_seater());
    choose(&mut core, Some(aircraft));
    assert_eq!(
        row(&mut core),
        (
            NotChecked,
            "Keine Beladung angegeben".to_owned(),
            BriefingTarget::Loading
        )
    );

    // Zu schwer: ein Problem, und der Tipp führt zur Beladung.
    load(&mut core, 1, Some(190.0)).unwrap();
    load(&mut core, 2, Some(25.0)).unwrap();
    let (state, reason, target) = row(&mut core);
    assert_eq!((state, target), (Problem, BriefingTarget::Loading));
    assert!(
        reason.starts_with("Gepäck: 5,0 kg über der Höchstlast. Abflugmasse 64,8 kg über"),
        "{reason}"
    );

    // Zulässig, aber mit vollem Tank gerechnet und ohne Route: ein Hinweis.
    // Von Hand: 530 kg · 0,245 m + 140 kg · 0,143 m + 5 kg · 0,824 m
    // + 69,84 kg · 0,824 m = 211,538 kg m bei 744,84 kg, also 0,284 m.
    load(&mut core, 1, Some(140.0)).unwrap();
    load(&mut core, 2, Some(5.0)).unwrap();
    let (state, reason, _) = row(&mut core);
    assert_eq!(state, Notice);
    assert!(
        reason.starts_with("Abflug 744,8 kg, Schwerpunkt 0,284 m. Mit vollem Tank gerechnet"),
        "{reason}"
    );
    assert!(reason.contains("Landung nicht beurteilt"), "{reason}");

    // Mit Kraftstoff an Bord und Route: in Ordnung, mit Abflug und Landung.
    fuel_on_board(&mut core, Some(70.0));
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let (state, reason, target) = row(&mut core);
    assert_eq!((state, target), (Ok, BriefingTarget::Loading));
    assert!(
        reason.starts_with("Im zulässigen Bereich: Abflug 723,2 kg, Schwerpunkt 0,268 m; Landung "),
        "{reason}"
    );

    // Ohne Hüllkurve sind nur die Massen geprüft: nie „in Ordnung“.
    let mut no_envelope = two_seater();
    no_envelope.load_sheet.as_mut().unwrap().envelope.clear();
    hangar(
        &mut core,
        Command::UpdateAircraft {
            id: aircraft,
            profile: no_envelope,
            clock: clock(10.0),
        },
    )
    .unwrap();
    let (state, reason, _) = row(&mut core);
    assert_eq!(state, Notice);
    assert!(
        reason.starts_with("Abflug 723,2 kg; Landung ") && reason.contains("keine Hüllkurve"),
        "{reason}"
    );
}

// ---------------------------------------------------------------------------
// CHK-001 Checklisten am Flugzeug
// ---------------------------------------------------------------------------

/// CHK-001: Checklisten anlegen, ändern, verschieben und löschen sind
/// Commands. Sie gehören zum Flugzeug, gehen in dessen Kopie mit und
/// überstehen einen Neustart.
#[test]
fn chk_001_checklists_belong_to_the_aircraft() {
    let mut core = core();
    let aircraft = create(&mut core, two_seater());
    let other = create(&mut core, AircraftProfile::named("Anderes"));
    let lists = |core: &mut Core, of: AircraftId| -> Vec<(ChecklistId, String)> {
        hangar(core, Command::ListAircraft)
            .unwrap()
            .aircraft
            .iter()
            .find(|stored| stored.id == of)
            .unwrap()
            .checklists
            .iter()
            .map(|stored| (stored.id, stored.checklist.name.clone()))
            .collect()
    };
    let first = add_checklist(&mut core, aircraft, before_start());
    let second = add_checklist(&mut core, aircraft, engine_failure());
    let third = add_checklist(
        &mut core,
        aircraft,
        checklist("Vor dem Start", ChecklistKind::Normal, "Klappen: Start"),
    );
    assert!(first != second && second != third);
    assert_eq!(
        lists(&mut core, aircraft),
        [
            (first, "Vor dem Anlassen".to_owned()),
            (second, "Motorausfall".to_owned()),
            (third, "Vor dem Start".to_owned())
        ]
    );
    assert!(lists(&mut core, other).is_empty());

    // Ändern: neuer Name, neue Punkte.
    let changed = hangar(
        &mut core,
        Command::UpdateChecklist {
            id: third,
            checklist: checklist(
                "Vor dem Abflug",
                ChecklistKind::Normal,
                "Klappen: Start\nTrimmung: Start",
            ),
            clock: clock(60.0),
        },
    )
    .unwrap();
    assert_eq!(changed.changed, Some(aircraft));
    let stored = &changed.aircraft[0].checklists[2];
    assert_eq!(stored.checklist.name, "Vor dem Abflug");
    assert_eq!(stored.checklist.items.len(), 2);
    assert_eq!(stored.checklist.items[1].response.as_deref(), Some("Start"));

    // Verschieben: an die erste Stelle; eine Stelle hinter dem Ende ist das
    // Ende.
    hangar(
        &mut core,
        Command::MoveChecklist {
            id: third,
            to: 0,
            clock: clock(70.0),
        },
    )
    .unwrap();
    assert_eq!(
        lists(&mut core, aircraft)
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>(),
        [third, first, second]
    );
    hangar(
        &mut core,
        Command::MoveChecklist {
            id: third,
            to: 99,
            clock: clock(80.0),
        },
    )
    .unwrap();
    assert_eq!(
        lists(&mut core, aircraft)
            .iter()
            .map(|(id, _)| *id)
            .collect::<Vec<_>>(),
        [first, second, third]
    );

    // Die Kopie des Flugzeugs bringt die Checklisten mit, unter eigenen
    // Kennungen.
    let copy = hangar(
        &mut core,
        Command::DuplicateAircraft {
            id: aircraft,
            clock: clock(90.0),
        },
    )
    .unwrap()
    .changed
    .unwrap();
    let copied = lists(&mut core, copy);
    assert_eq!(
        copied
            .iter()
            .map(|(_, name)| name.as_str())
            .collect::<Vec<_>>(),
        ["Vor dem Anlassen", "Motorausfall", "Vor dem Abflug"]
    );
    assert!(
        copied
            .iter()
            .all(|(id, _)| ![first, second, third].contains(id))
    );

    // Über einen Neustart.
    let saved = core.flights_snapshot().unwrap();
    let mut again = restarted(&saved);
    assert_eq!(
        hangar(&mut again, Command::ListAircraft).unwrap(),
        hangar(&mut core, Command::ListAircraft).unwrap()
    );
    // Die Kennungen werden auch danach nicht neu vergeben.
    let fresh = add_checklist(&mut again, other, before_start());
    assert!(copied.iter().all(|(id, _)| *id != fresh) && fresh != third);

    // Löschen; was es nicht gibt, lässt sich nicht ändern.
    hangar(
        &mut core,
        Command::DeleteChecklist {
            id: second,
            clock: clock(100.0),
        },
    )
    .unwrap();
    assert_eq!(lists(&mut core, aircraft).len(), 2);
    let gone = CoreError::UnknownChecklist { id: second };
    assert_eq!(
        hangar(
            &mut core,
            Command::DeleteChecklist {
                id: second,
                clock: clock(0.0)
            }
        ),
        Err(gone.clone())
    );
    assert_eq!(
        hangar(
            &mut core,
            Command::UpdateChecklist {
                id: second,
                checklist: before_start(),
                clock: clock(0.0)
            }
        ),
        Err(gone.clone())
    );
    assert_eq!(
        hangar(
            &mut core,
            Command::MoveChecklist {
                id: second,
                to: 0,
                clock: clock(0.0)
            }
        ),
        Err(gone)
    );
    assert_eq!(
        hangar(
            &mut core,
            Command::CreateChecklist {
                aircraft: AircraftId(99),
                checklist: before_start(),
                clock: clock(0.0)
            }
        ),
        Err(CoreError::UnknownAircraft { id: AircraftId(99) })
    );
    // Eine Checkliste ohne Punkte wird abgelehnt.
    let empty = Checklist {
        name: "Leer".to_owned(),
        kind: ChecklistKind::Normal,
        items: Vec::new(),
    };
    assert_eq!(
        hangar(
            &mut core,
            Command::CreateChecklist {
                aircraft,
                checklist: empty,
                clock: clock(0.0)
            }
        ),
        Err(CoreError::Checklist(ChecklistError::NoItems))
    );
    // Mehr als 40 Checklisten hat kein Flugzeug.
    for _ in 0..ofd_flight::MAX_CHECKLISTS {
        let _ = hangar(
            &mut core,
            Command::CreateChecklist {
                aircraft: other,
                checklist: before_start(),
                clock: clock(0.0),
            },
        );
    }
    assert_eq!(lists(&mut core, other).len(), ofd_flight::MAX_CHECKLISTS);
    assert_eq!(
        hangar(
            &mut core,
            Command::CreateChecklist {
                aircraft: other,
                checklist: before_start(),
                clock: clock(0.0)
            }
        ),
        Err(CoreError::TooManyChecklists)
    );
    // Mit dem Flugzeug verschwinden seine Checklisten.
    hangar(&mut core, Command::DeleteAircraft { id: aircraft }).unwrap();
    assert_eq!(
        hangar(
            &mut core,
            Command::DeleteChecklist {
                id: first,
                clock: clock(0.0)
            }
        ),
        Err(CoreError::UnknownChecklist { id: first })
    );
}

// ---------------------------------------------------------------------------
// CHK-002 Checklisten im Flug abhaken
// ---------------------------------------------------------------------------

/// CHK-002: Die Tafel zeigt die Checklisten des Flugzeugs mit dem Stand im
/// offenen Flug. Abhaken, den nächsten Punkt bestätigen und zurücksetzen
/// sind Commands; die Haken gehören zum Flug und überstehen einen Neustart.
#[test]
fn chk_002_checklists_are_ticked_in_the_flight() {
    let mut core = core();
    let describe = |core: &mut Core| board(core, Command::DescribeChecklists).unwrap();
    // Ohne Flugzeug ist die Tafel leer.
    let empty = describe(&mut core);
    assert_eq!(
        (empty.aircraft, empty.lists.len(), empty.next),
        (None, 0, None)
    );

    let aircraft = create(&mut core, two_seater());
    let normal = add_checklist(&mut core, aircraft, before_start());
    let emergency = add_checklist(&mut core, aircraft, engine_failure());
    let later = add_checklist(
        &mut core,
        aircraft,
        checklist("Vor dem Start", ChecklistKind::Normal, "Klappen: Start"),
    );
    let other = create(&mut core, AircraftProfile::named("Anderes"));
    let foreign = add_checklist(&mut core, other, before_start());
    choose(&mut core, Some(aircraft));
    let first = core.flight_status().id;

    let start = describe(&mut core);
    assert_eq!(start.aircraft.as_deref(), Some("Zweisitzer (D-ETWO)"));
    assert_eq!(
        start.lists.iter().map(|list| list.id).collect::<Vec<_>>(),
        [normal, emergency, later]
    );
    assert!(
        start
            .lists
            .iter()
            .all(|list| list.untouched() && !list.complete())
    );
    assert_eq!(start.lists[0].next_item, Some(0));
    assert_eq!(start.next, Some(normal));

    // Den nächsten Punkt bestätigen, zweimal.
    let next = |core: &mut Core, checklist: ChecklistId| {
        board(
            core,
            Command::CheckNextItem {
                checklist,
                clock: clock(10.0),
            },
        )
    };
    next(&mut core, normal).unwrap();
    let two = next(&mut core, normal).unwrap();
    assert_eq!(two.lists[0].done, [true, true, false]);
    assert_eq!((two.lists[0].checked, two.lists[0].next_item), (2, Some(2)));
    // Einen Haken zurücknehmen: Der Punkt ist wieder der nächste.
    let tick = |core: &mut Core, checklist: ChecklistId, item: usize, checked: bool| {
        board(
            core,
            Command::CheckItem {
                checklist,
                item,
                checked,
                clock: clock(20.0),
            },
        )
    };
    let undone = tick(&mut core, normal, 0, false).unwrap();
    assert_eq!(undone.lists[0].done, [false, true, false]);
    assert_eq!(undone.lists[0].next_item, Some(0));
    next(&mut core, normal).unwrap();
    let done = next(&mut core, normal).unwrap();
    assert!(done.lists[0].complete());
    // Ist alles abgehakt, ändert ein weiteres Bestätigen nichts, und die
    // nächste Checkliste für den normalen Ablauf ist dran: Die für den
    // Notfall zählt dabei nicht.
    assert_eq!(next(&mut core, normal).unwrap(), done);
    assert_eq!(done.next, Some(later));
    // Ein Haken, der schon sitzt, bleibt einer.
    assert_eq!(tick(&mut core, normal, 2, true).unwrap(), done);

    // Punkte und Checklisten, die es in diesem Flug nicht gibt.
    assert_eq!(
        tick(&mut core, normal, 3, true),
        Err(CoreError::ChecklistItem { item: 3, count: 3 })
    );
    assert_eq!(
        tick(&mut core, foreign, 0, true),
        Err(CoreError::UnknownChecklist { id: foreign })
    );
    assert_eq!(
        next(&mut core, foreign),
        Err(CoreError::UnknownChecklist { id: foreign })
    );
    assert_eq!(
        board(
            &mut core,
            Command::ResetChecklist {
                checklist: Some(foreign),
                clock: clock(0.0)
            }
        ),
        Err(CoreError::UnknownChecklist { id: foreign })
    );

    // Die Haken gehören zum Flug: Ein neuer Flug beginnt ohne, der alte
    // behält seine, auch über einen Neustart.
    tick(&mut core, emergency, 1, true).unwrap();
    let before = describe(&mut core);
    new_flight(&mut core, 100.0);
    assert!(
        describe(&mut core)
            .lists
            .iter()
            .all(|list| list.untouched())
    );
    open_flight(&mut core, first, 200.0);
    assert_eq!(describe(&mut core), before);
    let saved = core.flights_snapshot().unwrap();
    let mut again = restarted(&saved);
    assert_eq!(describe(&mut again), before);

    // Eine Checkliste zurücksetzen, dann alle.
    let reset = |core: &mut Core, checklist: Option<ChecklistId>| {
        board(
            core,
            Command::ResetChecklist {
                checklist,
                clock: clock(300.0),
            },
        )
        .unwrap()
    };
    let one = reset(&mut core, Some(normal));
    assert!(one.lists[0].untouched());
    assert_eq!(one.lists[1].done, [false, true]);
    assert_eq!(one.next, Some(normal));
    let all = reset(&mut core, None);
    assert!(all.lists.iter().all(|list| list.untouched()));

    // Ändern sich die Punkte einer Checkliste, gelten ihre Haken nicht
    // mehr; ein neuer Name allein lässt sie stehen.
    next(&mut core, normal).unwrap();
    let renamed = Checklist {
        name: "Vor dem Anlassen des Motors".to_owned(),
        ..before_start()
    };
    hangar(
        &mut core,
        Command::UpdateChecklist {
            id: normal,
            checklist: renamed,
            clock: clock(400.0),
        },
    )
    .unwrap();
    assert_eq!(describe(&mut core).lists[0].checked, 1);
    hangar(
        &mut core,
        Command::UpdateChecklist {
            id: normal,
            checklist: checklist(
                "Vor dem Anlassen",
                ChecklistKind::Normal,
                "Gurte .... angelegt\nBremse .... gesetzt",
            ),
            clock: clock(410.0),
        },
    )
    .unwrap();
    assert!(describe(&mut core).lists[0].untouched());

    // Ein anderes Flugzeug im Flug: andere Checklisten, keine Haken.
    next(&mut core, normal).unwrap();
    choose(&mut core, Some(other));
    let swapped = describe(&mut core);
    assert_eq!(
        swapped.lists.iter().map(|list| list.id).collect::<Vec<_>>(),
        [foreign]
    );
    choose(&mut core, Some(aircraft));
    assert!(
        describe(&mut core)
            .lists
            .iter()
            .all(|list| list.untouched())
    );
}

// ---------------------------------------------------------------------------
// PHASE-011 Schwellen aus dem Flugzeugprofil
// ---------------------------------------------------------------------------

/// Ein Fix auf einer Linie nach Osten bei Schönhagen, ohne Höhe: So
/// entscheidet allein die Geschwindigkeit über Grund.
fn fix(time: f64, east_m: f64, speed_kt: f64) -> PositionFix {
    let position = ofd_geo::direct(
        LatLon::new(52.2036, 13.1586).unwrap(),
        TrueCourse::from_degrees(90.0).unwrap(),
        Distance::from_m(east_m).unwrap(),
    )
    .unwrap();
    PositionFix {
        position,
        gnss_altitude: None,
        track: (speed_kt > 0.0).then(|| TrueCourse::from_degrees(90.0).unwrap()),
        ground_speed: Some(kt(speed_kt)),
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: Duration::from_secs_f64(time),
    }
}

/// PHASE-011: Der Kern nimmt die Schwellen für Abheben und Aufsetzen aus
/// dem Flugzeug des offenen Flugs. 36 kt über Grund sind ohne Flugzeug kein
/// Flug (Schwelle 40 kt), mit VS0 30 kt im Profil schon (Schwelle 33 kt);
/// danach sind 23 kt gegen den Wind kein Aufsetzen.
#[test]
fn phase_011_core_takes_the_thresholds_from_the_aircraft() {
    let fly = |stall: Option<f64>| {
        let mut core = core();
        if let Some(stall) = stall {
            let aircraft = create(
                &mut core,
                AircraftProfile {
                    kind: Some(AircraftKind::Microlight),
                    cruise_speed: Some(kt(60.0)),
                    stall_speed: Some(kt(stall)),
                    speed_unit: SpeedUnit::KilometersPerHour,
                    ..AircraftProfile::named("Langsames UL")
                },
            );
            choose(&mut core, Some(aircraft));
        }
        let mut way = 0.0;
        let mut drive = |core: &mut Core, from: u32, to: u32, speed_kt: f64| {
            for second in from..=to {
                way += speed_kt * 1852.0 / 3600.0;
                let time = f64::from(second);
                let _ = core.display(clock(time));
                assert_eq!(
                    core.execute(Command::ReportPosition(fix(time, way, speed_kt))),
                    Ok(Outcome::Done)
                );
            }
        };
        drive(&mut core, 0, 10, 0.0);
        drive(&mut core, 11, 60, 36.0);
        let up = core.display(clock(60.0)).phase.flight.unwrap();
        drive(&mut core, 61, 120, 23.0);
        let slow = core.display(clock(120.0)).phase.flight.unwrap();
        (up.takeoff.is_some(), slow.landing.is_some())
    };
    // Ohne Flugzeug und mit einem schnelleren gelten die Startwerte.
    assert_eq!(fly(None), (false, false));
    assert_eq!(fly(Some(49.0)), (false, false));
    // Mit VS0 30 kt: abgehoben, und im Gegenwind nicht gelandet.
    assert_eq!(fly(Some(30.0)), (true, false));
}
