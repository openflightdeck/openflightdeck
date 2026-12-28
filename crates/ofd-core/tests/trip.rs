//! Nachweise für M11, soweit sie im Kern liegen: WX-004 (Höhenwind aus der
//! Vorhersage im Navlog), FLT-006 (Etappen mit Zwischenlandung), FPL-001
//! (VFR-Flugplan zum Flug), BRF-005 (Flugplan in „Briefing“) und
//! LOG-001 (Logbuch).
//!
//! Die Windvorhersage ist die echte Antwort von Open-Meteo (Modell ICON des
//! Deutschen Wetterdienstes) vom 2.12.2026 für die Strecke Schönhagen –
//! Dresden aus `fixtures/wx/open-meteo-2026-12-02/` (CC BY 4.0). Flugplätze
//! und Lufträume sind der echte Export von openAIP für DE vom 28.11.2026
//! aus `fixtures/openaip/` (CC BY-NC 4.0). Flugzeug und Pilot sind
//! erfunden.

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
use ofd_core::frequencies::FrequencyRole;
use ofd_core::phase::Phase;
use ofd_core::time::unix_seconds;
use ofd_core::{
    AIS_PORTAL_URL, AircraftEntry, Briefing, BriefingState, BriefingTarget, BriefingTopic, Clock,
    Command, Core, CoreError, DataStatus, FilingMark, FilingState, FlightPlanView, FplField,
    FplGapNote, FplTarget, LogEdit, LogbookView, Outcome, Page, PilotInfo, PlanEntry, PlanPage,
    PlanReturn, PlanStep, PlanView, PlannedStop, RouteEdit, RoutePlan, RouteStatus,
    WINDS_ATTRIBUTION, WINDS_SOURCE, WaypointRef, WindBasis, WindsGap, WindsPlan,
    plan_vertical_lines, vertical_lines,
};
use ofd_flight::{
    AircraftKind, AircraftProfile, EmergencyRadio, FplAircraft, FplGap, FuelError, FuelFlow,
    FuelVerdict, FuelVolume, LifeJackets, PositionFix, SpeedUnit, SurvivalEquipment,
    VerticalPerformance, WakeCategory, Wind,
};
use ofd_geo::LatLon;
use ofd_navdata::{CalendarDate, NavData, NavStore, PackageSource, UtcTime, openaip};
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};
use serde_json::Value;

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

fn core() -> Core {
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

fn utc(text: &str) -> UtcTime {
    UtcTime::parse(text).unwrap()
}

/// Die Uhr `minutes` Minuten nach dem Abruf der Vorhersage am 2.12.2026 um
/// 13:40 UTC.
fn clock(minutes: f64) -> Clock {
    let fetched = unix_seconds(utc(FETCHED));
    Clock::from_seconds(minutes * 60.0, fetched + minutes * 60.0).unwrap()
}

/// Wann die Vorhersage im Fixture abgerufen wurde.
const FETCHED: &str = "2026-12-02T13:40:00Z";

/// So viele Orte nennt das Fixture.
const COLUMNS: usize = 3;

/// Die Abflugzeit der Nachweise: am Tag nach dem Abruf, bei Tag.
const DEPARTURE: &str = "2026-12-03T10:00:00Z";

/// Die Abfrage, mit der das Fixture geholt wurde. So fragt die App für
/// Schönhagen – Großenhain – Dresden mit Abflug am 3.12.2026 um 10:00 UTC.
const WINDS_URL: &str = "https://api.open-meteo.com/v1/forecast?latitude=51.980,51.531,51.220&longitude=13.262,13.462,13.665&hourly=wind_speed_10m,wind_direction_10m,wind_speed_1000hPa,wind_direction_1000hPa,geopotential_height_1000hPa,wind_speed_975hPa,wind_direction_975hPa,geopotential_height_975hPa,wind_speed_950hPa,wind_direction_950hPa,geopotential_height_950hPa,wind_speed_925hPa,wind_direction_925hPa,geopotential_height_925hPa,wind_speed_900hPa,wind_direction_900hPa,geopotential_height_900hPa,wind_speed_850hPa,wind_direction_850hPa,geopotential_height_850hPa,wind_speed_800hPa,wind_direction_800hPa,geopotential_height_800hPa,wind_speed_700hPa,wind_direction_700hPa,geopotential_height_700hPa,wind_speed_600hPa,wind_direction_600hPa,geopotential_height_600hPa,wind_speed_500hPa,wind_direction_500hPa,geopotential_height_500hPa&wind_speed_unit=kn&models=icon_seamless&timeformat=unixtime&start_hour=2026-12-03T09:00&end_hour=2026-12-03T15:00";

fn winds_fixture() -> String {
    std::fs::read_to_string(fixtures().join("wx/open-meteo-2026-12-02/winds.json")).unwrap()
}

fn route(core: &mut Core, command: Command) -> RouteStatus {
    match core.execute(command).unwrap() {
        Outcome::Route(status) => *status,
        other => panic!("{other:?}"),
    }
}

fn status(core: &mut Core) -> RouteStatus {
    route(core, Command::DescribeRoute)
}

fn plan(core: &mut Core) -> RoutePlan {
    status(core).plan.unwrap()
}

fn append(core: &mut Core, code: &str) -> RouteStatus {
    route(
        core,
        Command::EditRoute(RouteEdit::Append(WaypointRef::Airport(code.to_owned()))),
    )
}

fn feet(value: f64) -> AltitudeAmsl {
    AltitudeAmsl::from_ft(value).unwrap()
}

fn liters(value: f64) -> FuelVolume {
    FuelVolume::from_liters(value).unwrap()
}

fn minutes(value: u64) -> Duration {
    Duration::from_secs(value * 60)
}

/// Ein erfundenes Flugzeug: 110 kt, 28 l/h, 150 l Tank, 45 min Reserve.
fn aircraft(core: &mut Core) -> ofd_core::AircraftId {
    let profile = AircraftProfile {
        name: "Reiseflugzeug".to_owned(),
        registration: Some("D-EABC".to_owned()),
        kind: Some(AircraftKind::Aeroplane),
        cruise_speed: Some(Speed::from_kt(110.0).unwrap()),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(28.0).unwrap()),
        usable_fuel: Some(liters(150.0)),
        reserve: minutes(45),
        speed_unit: SpeedUnit::Knots,
        ..AircraftProfile::named("")
    };
    let id = match core
        .execute(Command::CreateAircraft {
            profile,
            clock: clock(0.0),
        })
        .unwrap()
    {
        Outcome::Hangar(hangar) => hangar.changed.unwrap(),
        other => panic!("{other:?}"),
    };
    route(
        core,
        Command::SetFlightAircraft {
            aircraft: Some(id),
            clock: clock(0.0),
        },
    );
    id
}

/// Wählt das Flugzeug, setzt 3500 ft und die Abflugzeit.
fn fly(core: &mut Core, departure: &str) -> ofd_core::AircraftId {
    let id = aircraft(core);
    route(core, Command::SetPlannedAltitude(Some(feet(3500.0))));
    route(
        core,
        Command::SetDeparture {
            time: Some(utc(departure)),
            clock: clock(0.0),
        },
    );
    id
}

/// Die Route, für die das Fixture geholt wurde.
fn wind_route(core: &mut Core) {
    append(core, "EDAZ");
    append(core, "EDAK");
    append(core, "EDDC");
}

fn winds_plan(core: &mut Core, at: Clock) -> WindsPlan {
    match core.execute(Command::PlanWinds { clock: at }).unwrap() {
        Outcome::WindsPlan(plan) => plan,
        other => panic!("{other:?}"),
    }
}

fn ingest_winds(core: &mut Core, at: Clock) {
    let command = Command::IngestWinds {
        body: winds_fixture(),
        clock: at,
    };
    match core.execute(command).unwrap() {
        Outcome::WindsLoaded(load) => assert_eq!(load.columns, COLUMNS),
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

fn flight_plan_row(core: &mut Core) -> (BriefingState, String, BriefingTarget) {
    let briefing = briefing(core, clock(0.0));
    let row = briefing
        .rows
        .iter()
        .find(|row| row.topic == BriefingTopic::FlightPlan)
        .unwrap();
    (row.state, row.reason.clone(), row.target.clone())
}

fn flight_plan(core: &mut Core, command: Command) -> FlightPlanView {
    match core.execute(command).unwrap() {
        Outcome::FlightPlan(view) => *view,
        other => panic!("{other:?}"),
    }
}

fn logbook(core: &mut Core, command: Command) -> LogbookView {
    match core.execute(command).unwrap() {
        Outcome::Logbook(view) => view,
        other => panic!("{other:?}"),
    }
}

// ---------------------------------------------------------------------------
// WX-004 Höhenwind aus der Vorhersage
// ---------------------------------------------------------------------------

/// WX-004: Der Kern sagt der App, was zu laden ist: die Vorhersage für
/// Orte entlang der Route und die Zeit des Flugs. Ohne Route und ohne
/// Navlog wird nichts geladen, und nie zweimal zugleich.
#[test]
fn wx_004_core_asks_for_the_route_and_the_time_of_the_flight() {
    let mut core = core();
    // Ohne Route gibt es nichts zu laden.
    assert_eq!(winds_plan(&mut core, clock(0.0)).request, None);
    wind_route(&mut core);
    // Ohne Flugzeug gibt es kein Navlog und damit keine Zeit des Flugs.
    assert_eq!(winds_plan(&mut core, clock(0.0)).request, None);

    fly(&mut core, DEPARTURE);
    let asked = winds_plan(&mut core, clock(0.0));
    assert_eq!(asked.request.unwrap().url, WINDS_URL);
    // Der Abruf läuft: Bis er beantwortet ist, kommt kein zweiter.
    assert_eq!(winds_plan(&mut core, clock(0.1)).request, None);

    ingest_winds(&mut core, clock(0.2));
    // Geladen und frisch: nichts zu tun.
    assert_eq!(winds_plan(&mut core, clock(1.0)).request, None);
    // Nach drei Stunden wird aufgefrischt.
    assert!(winds_plan(&mut core, clock(181.0)).request.is_some());

    // Ein Flug, der eine Woche und mehr entfernt liegt, hat noch keine
    // Vorhersage: Es wird nicht gefragt.
    let mut far = self::core();
    wind_route(&mut far);
    fly(&mut far, "2026-12-12T10:00:00Z");
    assert_eq!(winds_plan(&mut far, clock(0.0)).request, None);
}

/// Die kleinste und die größte Windgeschwindigkeit in Knoten, die das
/// Fixture zwischen 600 und 1650 m Höhe für die Stunden des Flugs nennt.
/// 3500 ft sind 1067 m.
fn wind_bounds() -> (f64, f64) {
    let body: Value = serde_json::from_str(&winds_fixture()).unwrap();
    let start = unix_seconds(utc(DEPARTURE)) as i64;
    let mut speeds = Vec::new();
    for column in body.as_array().unwrap() {
        let hourly = &column["hourly"];
        let times = hourly["time"].as_array().unwrap();
        for (index, time) in times.iter().enumerate() {
            let time = time.as_i64().unwrap();
            if time < start || time > start + 3600 {
                continue;
            }
            for level in [975, 950, 925, 900, 850] {
                let height = hourly[format!("geopotential_height_{level}hPa")][index]
                    .as_f64()
                    .unwrap();
                if (600.0..=1650.0).contains(&height) {
                    speeds.push(
                        hourly[format!("wind_speed_{level}hPa")][index]
                            .as_f64()
                            .unwrap(),
                    );
                }
            }
        }
    }
    assert!(speeds.len() >= 8, "{speeds:?}");
    (
        speeds.iter().copied().fold(f64::INFINITY, f64::min),
        speeds.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    )
}

/// WX-004: Ohne Angabe des Piloten rechnet das Navlog mit dem Höhenwind
/// der Vorhersage in der geplanten Flughöhe, je Leg. Ein Wind des Piloten
/// geht vor. Womit gerechnet ist, steht am Plan, mit dem Zeitpunkt des
/// Abrufs.
#[test]
fn wx_004_navlog_uses_the_forecast_wind_per_leg() {
    let mut core = core();
    wind_route(&mut core);
    fly(&mut core, DEPARTURE);

    // Vor dem Laden: Windstille, und der Plan sagt, warum.
    let calm = plan(&mut core);
    assert_eq!(calm.wind, WindBasis::Calm(WindsGap::NotLoaded));
    let calm_log = calm.navlog.computed().unwrap().clone();
    assert!(calm_log.legs.iter().all(|leg| leg.wind.is_none()));

    ingest_winds(&mut core, clock(0.0));
    let with = plan(&mut core);
    let WindBasis::Forecast(origin) = with.wind else {
        panic!("{:?}", with.wind);
    };
    assert_eq!(origin.fetched, utc(FETCHED));
    let navlog = with.navlog.computed().unwrap();
    let (low, high) = wind_bounds();
    for leg in &navlog.legs {
        let wind = leg.wind.unwrap();
        let speed = wind.speed.as_kt();
        // Der Wind des Legs liegt zwischen dem schwächsten und dem
        // stärksten, den die Quelle um 3500 ft für diese Stunde nennt.
        assert!(
            (low - 0.5..=high + 0.5).contains(&speed),
            "{speed} {low} {high}"
        );
    }
    // Mit Wind ist die Flugzeit eine andere als bei Windstille.
    assert_ne!(navlog.total_time, calm_log.total_time);
    // Der Kraftstoff rechnet mit demselben Navlog.
    assert_eq!(
        with.fuel.assessed().unwrap().trip,
        navlog.trip_fuel.unwrap()
    );

    // Ein Wind des Piloten geht der Vorhersage vor.
    let manual = Wind {
        from: TrueCourse::from_degrees(270.0).unwrap(),
        speed: Speed::from_kt(20.0).unwrap(),
    };
    let set = route(
        &mut core,
        Command::SetWind {
            wind: Some(manual),
            clock: clock(1.0),
        },
    )
    .plan
    .unwrap();
    assert_eq!(set.wind, WindBasis::Manual(manual));
    assert!(
        set.navlog
            .computed()
            .unwrap()
            .legs
            .iter()
            .all(|leg| leg.wind == Some(manual))
    );
    let cleared = route(
        &mut core,
        Command::SetWind {
            wind: None,
            clock: clock(2.0),
        },
    )
    .plan
    .unwrap();
    assert_eq!(cleared.wind, WindBasis::Forecast(origin));
    assert_eq!(cleared.navlog, with.navlog);
}

/// WX-004: Deckt die Vorhersage den Flug nicht, rechnet das Navlog mit
/// Windstille und sagt, warum. Halb mit und halb ohne Wind gibt es nicht.
#[test]
fn wx_004_gaps_mean_calm_with_a_reason() {
    let mut core = core();
    wind_route(&mut core);
    let id = aircraft(&mut core);
    let depart = |core: &mut Core, time: &str| {
        route(
            core,
            Command::SetDeparture {
                time: Some(utc(time)),
                clock: clock(0.0),
            },
        )
        .plan
        .unwrap()
    };
    depart(&mut core, DEPARTURE);
    ingest_winds(&mut core, clock(0.0));

    // Ohne geplante Flughöhe gibt es keine Höhe für den Wind.
    assert_eq!(plan(&mut core).wind, WindBasis::Calm(WindsGap::NoAltitude));
    let altitude = |core: &mut Core, value: f64| {
        route(core, Command::SetPlannedAltitude(Some(feet(value))))
            .plan
            .unwrap()
    };
    assert!(matches!(
        altitude(&mut core, 3500.0).wind,
        WindBasis::Forecast(_)
    ));
    // Über der höchsten geladenen Druckfläche (500 hPa, rund 18 000 ft).
    assert_eq!(
        altitude(&mut core, 25_000.0).wind,
        WindBasis::Calm(WindsGap::AboveTop)
    );
    altitude(&mut core, 3500.0);

    // Ein Flug außerhalb des geladenen Zeitraums.
    let later = depart(&mut core, "2026-12-04T10:00:00Z");
    assert_eq!(later.wind, WindBasis::Calm(WindsGap::OutsideTime));
    assert!(
        later
            .navlog
            .computed()
            .unwrap()
            .legs
            .iter()
            .all(|leg| leg.wind.is_none())
    );
    // Dafür fragt der Kern neu.
    assert!(winds_plan(&mut core, clock(1.0)).request.is_some());

    // Eine Route, die die geladenen Orte verlässt.
    depart(&mut core, DEPARTURE);
    let elsewhere = append(&mut core, "EDDP").plan.unwrap();
    assert_eq!(
        elsewhere.wind,
        WindBasis::Calm(WindsGap::RouteNotCovered { leg: 3 })
    );
    assert!(
        elsewhere
            .navlog
            .computed()
            .unwrap()
            .legs
            .iter()
            .all(|leg| leg.wind.is_none())
    );
    let _ = id;
}

/// WX-004: Quelle, Modell, Namensnennung und Alter stehen neben dem Wind.
/// Nach sechs Stunden gilt die Vorhersage als veraltet. Ein gescheiterter
/// Abruf wird genannt und nicht sofort wiederholt. Der Bestand übersteht
/// einen Neustart.
#[test]
fn wx_004_source_age_and_restart() {
    let mut core = core();
    wind_route(&mut core);
    fly(&mut core, DEPARTURE);
    let empty = core.winds_status(clock(0.0));
    assert_eq!(empty.source, WINDS_SOURCE);
    assert_eq!(empty.attribution, WINDS_ATTRIBUTION);
    assert!(
        empty.attribution.contains("open-meteo.com") && empty.attribution.contains("CC BY 4.0")
    );
    assert_eq!(
        (empty.fetched, empty.columns, empty.stale),
        (None, 0, false)
    );
    assert_eq!(core.winds_snapshot(), None);

    // Ein gescheiterter Abruf.
    assert!(winds_plan(&mut core, clock(0.0)).request.is_some());
    let failed = Command::WindsFailed {
        status: Some(503),
        retry_after: None,
        clock: clock(0.1),
    };
    assert_eq!(core.execute(failed), Ok(Outcome::Done));
    let after = core.winds_status(clock(0.2));
    assert_eq!(after.failures, 1);
    assert_eq!(
        after.problem.as_deref(),
        Some("Die Quelle antwortet mit Fehler 503")
    );
    assert_eq!(winds_plan(&mut core, clock(0.2)).request, None);
    // Eine Antwort, die keine Vorhersage ist, ändert nichts am Bestand.
    let refused = Command::IngestWinds {
        body: r#"{"reason":"Too many requests","error":true}"#.to_owned(),
        clock: clock(0.3),
    };
    assert!(matches!(
        core.execute(refused),
        Err(CoreError::Weather { .. })
    ));
    assert_eq!(plan(&mut core).wind, WindBasis::Calm(WindsGap::NotLoaded));

    ingest_winds(&mut core, clock(0.0));
    let loaded = core.winds_status(clock(30.0));
    assert_eq!(loaded.fetched, Some(utc(FETCHED)));
    assert_eq!(loaded.age, Some(minutes(30)));
    assert_eq!(
        (loaded.columns, loaded.failures, loaded.stale),
        (COLUMNS, 0, false)
    );
    assert_eq!(
        loaded.span,
        Some((utc("2026-12-03T09:00:00Z"), utc("2026-12-03T15:00:00Z")))
    );
    assert!(core.winds_status(clock(6.0 * 60.0 + 1.0)).stale);

    // Neustart: Der Wind ist wieder da, mit seinem Zeitpunkt.
    let before = plan(&mut core);
    let snapshot = core.winds_snapshot().unwrap();
    let flights = core.flights_snapshot().unwrap();
    let mut restarted = self::core();
    restarted
        .execute(Command::RestoreFlights {
            snapshot: flights,
            clock: clock(40.0),
        })
        .unwrap();
    assert_eq!(
        plan(&mut restarted).wind,
        WindBasis::Calm(WindsGap::NotLoaded)
    );
    let restore = Command::RestoreWinds {
        snapshot,
        clock: clock(40.0),
    };
    assert_eq!(restarted.execute(restore), Ok(Outcome::Done));
    let again = plan(&mut restarted);
    assert_eq!(again.wind, before.wind);
    assert_eq!(again.navlog, before.navlog);
    assert_eq!(restarted.winds_status(clock(40.0)).age, Some(minutes(40)));
    let broken = Command::RestoreWinds {
        snapshot: "{".to_owned(),
        clock: clock(41.0),
    };
    assert!(restarted.execute(broken).is_err());
}

// ---------------------------------------------------------------------------
// FLT-006 Etappen
// ---------------------------------------------------------------------------

fn stop(
    core: &mut Core,
    index: usize,
    stop: Option<PlannedStop>,
) -> Result<RouteStatus, CoreError> {
    core.execute(Command::EditRoute(RouteEdit::SetStop { index, stop }))
        .map(|outcome| match outcome {
            Outcome::Route(status) => *status,
            other => panic!("{other:?}"),
        })
}

fn trip(core: &mut Core) {
    append(core, "EDAZ");
    append(core, "EDCY");
    append(core, "EDAB");
}

/// FLT-006: Eine Zwischenlandung teilt den Flug in Etappen, jede mit
/// eigenem Navlog. Die Zeit am Boden zählt zur Dauer des Flugs, nicht zur
/// Flugzeit.
#[test]
fn flt_006_stop_splits_the_flight_into_stages() {
    let mut core = core();
    trip(&mut core);
    fly(&mut core, DEPARTURE);
    let direct = plan(&mut core);
    assert_eq!(direct.stages.len(), 1);
    assert_eq!(
        (
            direct.stages[0].first_waypoint,
            direct.stages[0].last_waypoint
        ),
        (0, 2)
    );
    let direct_log = direct.navlog.computed().unwrap().clone();
    assert_eq!(direct.duration, Some(direct_log.total_time));

    let landing = PlannedStop {
        ground_time: minutes(45),
        fuel_on_departure: None,
    };
    let staged = stop(&mut core, 1, Some(landing)).unwrap().plan.unwrap();
    assert_eq!(staged.waypoints[1].stop, Some(landing));
    assert_eq!(staged.stages.len(), 2);
    let [first, second] = &staged.stages[..] else {
        panic!();
    };
    assert_eq!((first.first_waypoint, first.last_waypoint), (0, 1));
    assert_eq!((second.first_waypoint, second.last_waypoint), (1, 2));
    assert_eq!(first.ground_time, minutes(45));
    assert_eq!(second.ground_time, Duration::ZERO);
    let first_log = first.navlog.as_ref().unwrap();
    let second_log = second.navlog.as_ref().unwrap();
    assert_eq!((first_log.legs.len(), second_log.legs.len()), (1, 1));
    assert_eq!(first.departs_after, Some(Duration::ZERO));
    assert_eq!(
        second.departs_after,
        Some(first_log.total_time + minutes(45))
    );

    // Das Navlog des ganzen Flugs ist die Summe der Etappen.
    let whole = staged.navlog.computed().unwrap();
    assert_eq!(whole.legs.len(), 2);
    assert_eq!(
        whole.total_time,
        first_log.total_time + second_log.total_time
    );
    assert_eq!(whole.total_distance, direct_log.total_distance);
    // Ohne Steig- und Sinkflug im Profil ändert die Landung die Flugzeit
    // nicht; die Dauer des Flugs wächst um die Zeit am Boden.
    assert_eq!(whole.total_time, direct_log.total_time);
    assert_eq!(staged.duration, Some(whole.total_time + minutes(45)));
    // Die Ankunft für das Tageslicht rechnet mit der Zeit am Boden.
    let arrival = staged.daylight.as_ref().unwrap().arrival;
    let expected = unix_seconds(utc(DEPARTURE)) + staged.duration.unwrap().as_secs_f64();
    assert!((unix_seconds(arrival) - expected).abs() < 1.0);
    // Der Platz der Zwischenlandung steht bei den Frequenzen.
    assert!(
        staged
            .frequencies
            .iter()
            .any(|entry| entry.role == FrequencyRole::Stop)
    );
    assert!(
        !direct
            .frequencies
            .iter()
            .any(|entry| entry.role == FrequencyRole::Stop)
    );

    // Zurückgenommen ist es wieder ein Flug.
    let back = stop(&mut core, 1, None).unwrap().plan.unwrap();
    assert_eq!(back.stages.len(), 1);
    assert_eq!(back.navlog, direct.navlog);
}

/// FLT-006: Mit Steig- und Sinkflug im Flugzeugprofil steigt und sinkt
/// jede Etappe für sich. Die Sätze dazu nennen die Etappe; ein
/// zusammengezählter Steigflug wäre falsch.
#[test]
fn flt_006_climb_and_descent_are_told_per_stage() {
    let mut core = core();
    trip(&mut core);
    let id = fly(&mut core, DEPARTURE);
    let climbing = AircraftProfile {
        name: "Reiseflugzeug".to_owned(),
        registration: Some("D-EABC".to_owned()),
        kind: Some(AircraftKind::Aeroplane),
        cruise_speed: Some(Speed::from_kt(110.0).unwrap()),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(28.0).unwrap()),
        usable_fuel: Some(liters(150.0)),
        reserve: minutes(45),
        speed_unit: SpeedUnit::Knots,
        climb: Some(VerticalPerformance {
            rate: Speed::from_ft_per_min(600.0).unwrap(),
            true_airspeed: Some(Speed::from_kt(75.0).unwrap()),
            fuel_flow: Some(FuelFlow::from_liters_per_hour(36.0).unwrap()),
        }),
        descent: Some(VerticalPerformance {
            rate: Speed::from_ft_per_min(500.0).unwrap(),
            true_airspeed: Some(Speed::from_kt(115.0).unwrap()),
            fuel_flow: Some(FuelFlow::from_liters_per_hour(18.0).unwrap()),
        }),
        ..AircraftProfile::named("")
    };
    core.execute(Command::UpdateAircraft {
        id,
        profile: climbing,
        clock: clock(0.0),
    })
    .unwrap();

    // Ohne Zwischenlandung: ein Steigflug, ein Sinkflug, ohne Etappe davor.
    let direct = plan(&mut core);
    let direct_lines = plan_vertical_lines(&direct);
    assert_eq!(
        direct_lines,
        vertical_lines(direct.navlog.computed().unwrap())
    );
    assert_eq!(direct_lines.len(), 2, "{direct_lines:?}");
    assert!(direct_lines[0].starts_with("Steigflug auf 3500 ft: "));
    assert!(direct_lines[1].starts_with("Sinkflug ab "));
    assert!(direct_lines[1].contains(" vor dem Ziel: "));

    let landing = PlannedStop {
        ground_time: minutes(30),
        fuel_on_departure: None,
    };
    let staged = stop(&mut core, 1, Some(landing)).unwrap().plan.unwrap();
    let lines = plan_vertical_lines(&staged);
    // Je Etappe dieselben Sätze wie für das Navlog der Etappe allein.
    let mut expected = Vec::new();
    for (index, stage) in staged.stages.iter().enumerate() {
        let alone = vertical_lines(stage.navlog.as_ref().unwrap());
        assert_eq!(alone.len(), 2, "{alone:?}");
        let number = index + 1;
        expected.push(format!("Etappe {number}, {}", alone[0]));
        expected.push(format!(
            "Etappe {number}, {}",
            alone[1].replace("vor dem Ziel", "vor der Landung")
        ));
    }
    assert_eq!(lines, expected);
    assert_eq!(lines.len(), 4);
    // Beide Etappen erreichen die Reiseflughöhe; der Satz, die Route sei zu
    // kurz, steht nirgends.
    assert!(lines.iter().all(|line| !line.contains("zu kurz")));
    // Zwei Steigflüge dauern zusammen länger als der eine des Direktflugs:
    // Die Landung kostet Flugzeit.
    let whole = staged.navlog.computed().unwrap();
    assert!(whole.total_time > direct.navlog.computed().unwrap().total_time);
}

/// FLT-006: Ist eine Etappe zu kurz für die Reiseflughöhe, sagt der Satz,
/// welche, und wie hoch sie kommt.
#[test]
fn flt_006_short_stage_names_its_highest_altitude() {
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDAK");
    append(&mut core, "EDDC");
    let id = fly(&mut core, DEPARTURE);
    let climbing = AircraftProfile {
        name: "Reiseflugzeug".to_owned(),
        registration: Some("D-EABC".to_owned()),
        kind: Some(AircraftKind::Aeroplane),
        cruise_speed: Some(Speed::from_kt(110.0).unwrap()),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(28.0).unwrap()),
        usable_fuel: Some(liters(150.0)),
        reserve: minutes(45),
        speed_unit: SpeedUnit::Knots,
        climb: Some(VerticalPerformance {
            rate: Speed::from_ft_per_min(300.0).unwrap(),
            true_airspeed: Some(Speed::from_kt(75.0).unwrap()),
            fuel_flow: None,
        }),
        descent: Some(VerticalPerformance {
            rate: Speed::from_ft_per_min(300.0).unwrap(),
            true_airspeed: Some(Speed::from_kt(115.0).unwrap()),
            fuel_flow: None,
        }),
        ..AircraftProfile::named("")
    };
    core.execute(Command::UpdateAircraft {
        id,
        profile: climbing,
        clock: clock(0.0),
    })
    .unwrap();
    route(&mut core, Command::SetPlannedAltitude(Some(feet(5500.0))));
    let landing = PlannedStop {
        ground_time: minutes(30),
        fuel_on_departure: None,
    };
    let staged = stop(&mut core, 1, Some(landing)).unwrap().plan.unwrap();
    let short = staged.stages[1].navlog.as_ref().unwrap();
    let profile = short.vertical.as_ref().unwrap();
    // Großenhain nach Dresden sind 13 NM: Mit 300 ft/min reicht das nicht
    // für 5500 ft.
    assert!(!profile.reaches_cruise);
    assert!(profile.highest < feet(5500.0));
    let lines = plan_vertical_lines(&staged);
    let highest = (profile.highest.as_ft() / 10.0).round() * 10.0;
    assert!(
        lines.contains(&format!(
            "Etappe 2 ist zu kurz für 5500 ft: höchste Höhe {highest:.0} ft"
        )),
        "{lines:?}"
    );
    // Die erste Etappe ist lang genug; über sie steht der Satz nicht da.
    assert!(
        staged.stages[0]
            .navlog
            .as_ref()
            .unwrap()
            .vertical
            .as_ref()
            .unwrap()
            .reaches_cruise
    );
    assert!(
        !lines
            .iter()
            .any(|line| line.starts_with("Etappe 1 ist zu kurz"))
    );
}

/// FLT-006: Gelandet wird nur an einem Flugplatz zwischen Start und Ziel,
/// und nicht länger als einen Tag.
#[test]
fn flt_006_only_airports_between_start_and_destination() {
    let mut core = core();
    trip(&mut core);
    route(
        &mut core,
        Command::EditRoute(RouteEdit::Insert {
            index: 1,
            waypoint: WaypointRef::Position(LatLon::new(51.9, 13.6).unwrap()),
        }),
    );
    fly(&mut core, DEPARTURE);
    let before = status(&mut core);
    let landing = Some(PlannedStop {
        ground_time: minutes(30),
        fuel_on_departure: None,
    });
    assert_eq!(stop(&mut core, 0, landing), Err(CoreError::StopAtEnd));
    assert_eq!(stop(&mut core, 3, landing), Err(CoreError::StopAtEnd));
    assert_eq!(stop(&mut core, 1, landing), Err(CoreError::NotAnAirport));
    assert_eq!(
        stop(&mut core, 9, landing),
        Err(CoreError::WaypointIndex { index: 9, count: 4 })
    );
    let too_long = Some(PlannedStop {
        ground_time: Duration::from_secs(24 * 3600 + 1),
        fuel_on_departure: None,
    });
    assert_eq!(stop(&mut core, 2, too_long), Err(CoreError::InvalidStop));
    let overfull = Some(PlannedStop {
        ground_time: minutes(30),
        fuel_on_departure: Some(liters(151.0)),
    });
    assert_eq!(
        stop(&mut core, 2, overfull),
        Err(CoreError::Fuel(FuelError::MoreThanTank {
            on_board: liters(151.0),
            usable: liters(150.0),
        }))
    );
    // Nach jedem Fehlversuch ist die Route, wie sie war.
    assert_eq!(status(&mut core), before);
    assert_eq!(
        stop(&mut core, 2, landing)
            .unwrap()
            .plan
            .unwrap()
            .stages
            .len(),
        2
    );

    // Rückt der Platz ans Ende der Route, ist er keine Zwischenlandung
    // mehr: Der Flug hat wieder eine Etappe.
    let shortened = route(
        &mut core,
        Command::EditRoute(RouteEdit::Remove { index: 3 }),
    );
    assert_eq!(shortened.plan.unwrap().stages.len(), 1);
}

/// FLT-006: Der Kraftstoff geht von Etappe zu Etappe, und die Reserve muss
/// bei jeder Landung da sein. Getankt wird, was der Pilot angibt.
#[test]
fn flt_006_fuel_from_stage_to_stage() {
    let mut core = core();
    trip(&mut core);
    fly(&mut core, DEPARTURE);
    let landing = PlannedStop {
        ground_time: minutes(30),
        fuel_on_departure: None,
    };
    stop(&mut core, 1, Some(landing)).unwrap();
    let on_board = |core: &mut Core, value: f64| {
        route(
            core,
            Command::SetFuelOnBoard {
                fuel: Some(liters(value)),
                clock: clock(0.0),
            },
        )
        .plan
        .unwrap()
    };
    let enough = on_board(&mut core, 80.0);
    let first = enough.stages[0].fuel.as_ref().unwrap();
    let second = enough.stages[1].fuel.as_ref().unwrap();
    assert_eq!(first.on_board, liters(80.0));
    // Die zweite Etappe beginnt mit dem Rest der ersten.
    assert_eq!(second.on_board, first.at_landing);
    assert_eq!(first.verdict, FuelVerdict::Sufficient);
    assert_eq!(second.verdict, FuelVerdict::Sufficient);
    assert_eq!(
        enough.fuel.assessed().unwrap().verdict,
        FuelVerdict::Sufficient
    );
    assert_eq!(
        enough.fuel.assessed().unwrap().at_landing,
        second.at_landing
    );

    // 21 l Reserve und rund 16 l für die erste Etappe: 40 l reichen bis
    // Welzow mit Reserve, aber nicht weiter.
    let short = on_board(&mut core, 40.0);
    let first = short.stages[0].fuel.as_ref().unwrap();
    let second = short.stages[1].fuel.as_ref().unwrap();
    assert_eq!(first.verdict, FuelVerdict::Sufficient);
    assert_ne!(second.verdict, FuelVerdict::Sufficient);
    // Das Urteil für den Flug ist das schlechteste der Etappen.
    assert_eq!(short.fuel.assessed().unwrap().verdict, second.verdict);

    // In Welzow auf 60 l getankt reicht es.
    let refuelled = stop(
        &mut core,
        1,
        Some(PlannedStop {
            fuel_on_departure: Some(liters(60.0)),
            ..landing
        }),
    )
    .unwrap()
    .plan
    .unwrap();
    let second = refuelled.stages[1].fuel.as_ref().unwrap();
    assert_eq!(second.on_board, liters(60.0));
    assert_eq!(second.verdict, FuelVerdict::Sufficient);
    assert_eq!(
        refuelled.fuel.assessed().unwrap().verdict,
        FuelVerdict::Sufficient
    );
    assert_eq!(refuelled.stages[1].fuel_on_departure, Some(liters(60.0)));
}

/// FLT-006: Die Zwischenlandung übersteht einen Neustart. Eine Kopie des
/// Flugs behält sie, aber nicht, was dort getankt wurde: Das gehört zum
/// Tag. Der Rückflug landet am selben Platz.
#[test]
fn flt_006_stops_survive_restart_and_copies() {
    let mut core = core();
    trip(&mut core);
    append(&mut core, "EDDC");
    fly(&mut core, DEPARTURE);
    let landing = PlannedStop {
        ground_time: minutes(50),
        fuel_on_departure: Some(liters(90.0)),
    };
    stop(&mut core, 1, Some(landing)).unwrap();
    let before = plan(&mut core);

    let saved = core.flights_snapshot().unwrap();
    let mut restarted = self::core();
    restarted
        .execute(Command::RestoreFlights {
            snapshot: saved,
            clock: clock(1.0),
        })
        .unwrap();
    let again = plan(&mut restarted);
    assert_eq!(again.waypoints[1].stop, Some(landing));
    assert_eq!(again.stages, before.stages);

    let list = match core.execute(Command::ListFlights).unwrap() {
        Outcome::Flights(list) => list,
        other => panic!("{other:?}"),
    };
    // Die Liste nennt die Landung im Titel.
    assert_eq!(list.flights[0].title, "EDAZ → EDCY → EDDC");
    let copy = route(
        &mut core,
        Command::DuplicateFlight {
            id: list.current,
            clock: clock(2.0),
        },
    );
    assert_eq!(
        copy.waypoints[1].stop,
        Some(PlannedStop {
            ground_time: minutes(50),
            fuel_on_departure: None,
        })
    );
    let back = route(
        &mut core,
        Command::ReturnFlight {
            id: list.current,
            clock: clock(3.0),
        },
    );
    let names: Vec<&str> = back
        .waypoints
        .iter()
        .map(|waypoint| waypoint.name.as_str())
        .collect();
    assert_eq!(names, ["EDDC", "EDAB", "EDCY", "EDAZ"]);
    assert_eq!(
        back.waypoints[2].stop,
        Some(PlannedStop {
            ground_time: minutes(50),
            fuel_on_departure: None,
        })
    );
    assert_eq!(back.plan.unwrap().stages.len(), 2);
}

// ---------------------------------------------------------------------------
// FPL-001 VFR-Flugplan, BRF-005 Flugplan in „Briefing“
// ---------------------------------------------------------------------------

fn fpl_data() -> FplAircraft {
    FplAircraft {
        type_designator: "C172".to_owned(),
        type_name: String::new(),
        wake: WakeCategory::Light,
        equipment: "Y".to_owned(),
        surveillance: "S".to_owned(),
        colour: "Weiß mit blauen Streifen".to_owned(),
        emergency_radio: EmergencyRadio {
            uhf: false,
            vhf: false,
            elt: true,
        },
        survival: SurvivalEquipment::default(),
        jackets: LifeJackets::default(),
    }
}

/// Alles, was ein Flugplan braucht, für den Flug Schönhagen – Dresden.
fn ready_to_file(core: &mut Core) -> ofd_core::AircraftId {
    append(core, "EDAZ");
    append(core, "EDDC");
    let id = fly(core, DEPARTURE);
    route(
        core,
        Command::SetFuelOnBoard {
            fuel: Some(liters(112.0)),
            clock: clock(0.0),
        },
    );
    core.execute(Command::SetAircraftFlightPlan {
        id,
        data: Some(fpl_data()),
        clock: clock(0.0),
    })
    .unwrap();
    flight_plan(
        core,
        Command::SetPilot(PilotInfo {
            name: "Erika Muster".to_owned(),
            phone: "+49 30 1234567".to_owned(),
        }),
    );
    flight_plan(
        core,
        Command::SetFlightPlanDetails {
            persons: Some(2),
            alternates: vec!["edak".to_owned()],
            remarks: String::new(),
            clock: clock(0.0),
        },
    );
    id
}

/// `HHMM`, auf die volle Minute aufgerundet, von Hand.
fn hhmm(time: Duration) -> String {
    let minutes = time.as_secs().div_ceil(60);
    format!("{:02}{:02}", minutes / 60, minutes % 60)
}

/// FPL-001: Aus dem Flug entsteht der ICAO-Flugplan: Kennzeichen, Typ und
/// Ausrüstung vom Flugzeug, Plätze und Flugzeit aus Route und Navlog,
/// Höchstflugdauer aus dem Kraftstoff an Bord. Was fehlt, wird genannt.
#[test]
fn fpl_001_flight_plan_from_the_flight() {
    let mut core = core();
    // Ohne Route gibt es keinen Flugplan.
    let none = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert!(none.stages.is_empty());
    assert_eq!(none.portal_url, AIS_PORTAL_URL);

    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let bare = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(bare.stages.len(), 1);
    assert_eq!(bare.stages[0].draft.message, None);
    assert_eq!(
        bare.stages[0].draft.gaps,
        vec![
            FplGap::Registration,
            FplGap::Aircraft,
            FplGap::OffBlock,
            FplGap::Speed,
            FplGap::Elapsed,
            FplGap::Endurance,
            FplGap::Persons,
            FplGap::Pilot,
        ]
    );

    let mut core = self::core();
    let id = ready_to_file(&mut core);
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    let stage = &view.stages[0];
    assert_eq!((stage.from.as_str(), stage.to.as_str()), ("EDAZ", "EDDC"));
    assert_eq!(stage.off_block, Some(utc(DEPARTURE)));
    assert_eq!(stage.draft.gaps, Vec::new());
    assert_eq!(stage.filing, FilingState::NotFiled);
    let plan = plan(&mut core);
    let elapsed = hhmm(plan.navlog.computed().unwrap().total_time);
    // 112 l an Bord bei 28 l/h: vier Stunden.
    assert_eq!(
        stage.draft.message.as_deref(),
        Some(
            format!(
                "(FPL-DEABC-VG\n-C172/L-Y/S\n-EDAZ1000\n-N0110VFR DCT\n-EDDC{elapsed} EDAK\n\
                 -DOF/261203\n-E/0400 P/2 R/E A/WEISS MIT BLAUEN STREIFEN \
                 C/ERIKA MUSTER TEL 0049301234567)"
            )
            .as_str()
        )
    );
    assert_eq!(view.details.persons, Some(2));
    assert_eq!(view.details.alternates, vec!["EDAK".to_owned()]);
    assert!(!view.required);

    // Ohne Angabe zum Kraftstoff an Bord gibt es keine Höchstflugdauer:
    // Ein angenommener voller Tank wäre geraten.
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: None,
            clock: clock(0.0),
        },
    );
    let guessed = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(guessed.stages[0].draft.gaps, vec![FplGap::Endurance]);
    assert_eq!(guessed.stages[0].draft.message, None);

    // Unbrauchbare Angaben werden abgelehnt.
    let bad_aircraft = Command::SetAircraftFlightPlan {
        id,
        data: Some(FplAircraft {
            equipment: "Q".to_owned(),
            ..fpl_data()
        }),
        clock: clock(0.0),
    };
    assert!(matches!(
        core.execute(bad_aircraft),
        Err(CoreError::FlightPlanAircraft(_))
    ));
    for (persons, alternates) in [
        (Some(0), vec![]),
        (Some(2), vec!["Dresden".to_owned()]),
        (
            Some(2),
            vec!["EDAK".to_owned(), "EDAB".to_owned(), "EDCY".to_owned()],
        ),
    ] {
        let bad = Command::SetFlightPlanDetails {
            persons,
            alternates,
            remarks: String::new(),
            clock: clock(0.0),
        };
        assert!(matches!(
            core.execute(bad),
            Err(CoreError::FlightPlanDetails { .. })
        ));
    }
    assert_eq!(
        flight_plan(&mut core, Command::DescribeFlightPlan).details,
        view.details
    );
}

/// FPL-001: Jede Etappe ist ein eigener Flug mit eigenem Flugplan; die
/// zweite rollt nach der Flugzeit der ersten und der Zeit am Boden los.
/// Ein Flug bei Nacht braucht einen Flugplan, und die App sagt es.
#[test]
fn fpl_001_one_flight_plan_per_stage() {
    let mut core = core();
    trip(&mut core);
    let id = fly(&mut core, DEPARTURE);
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: Some(liters(112.0)),
            clock: clock(0.0),
        },
    );
    core.execute(Command::SetAircraftFlightPlan {
        id,
        data: Some(fpl_data()),
        clock: clock(0.0),
    })
    .unwrap();
    flight_plan(
        &mut core,
        Command::SetPilot(PilotInfo {
            name: "Erika Muster".to_owned(),
            phone: String::new(),
        }),
    );
    flight_plan(
        &mut core,
        Command::SetFlightPlanDetails {
            persons: Some(1),
            alternates: Vec::new(),
            remarks: "Tankstopp".to_owned(),
            clock: clock(0.0),
        },
    );
    stop(
        &mut core,
        1,
        Some(PlannedStop {
            ground_time: minutes(40),
            fuel_on_departure: Some(liters(100.0)),
        }),
    )
    .unwrap();
    let plan = plan(&mut core);
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(view.stages.len(), 2);
    let [first, second] = &view.stages[..] else {
        panic!();
    };
    assert_eq!((first.from.as_str(), first.to.as_str()), ("EDAZ", "EDCY"));
    assert_eq!((second.from.as_str(), second.to.as_str()), ("EDCY", "EDAB"));
    let first_time = plan.stages[0].navlog.as_ref().unwrap().total_time;
    let second_time = plan.stages[1].navlog.as_ref().unwrap().total_time;
    let leaves = unix_seconds(utc(DEPARTURE)) + (first_time + minutes(40)).as_secs_f64();
    let off_block = second.off_block.unwrap();
    assert_eq!(unix_seconds(off_block), leaves.floor());
    let clock_text = format!(
        "{:02}{:02}",
        off_block.seconds_of_day() / 3600,
        off_block.seconds_of_day() % 3600 / 60
    );
    assert_eq!(
        second.draft.message.as_deref(),
        Some(
            format!(
                "(FPL-DEABC-VG\n-C172/L-Y/S\n-EDCY{clock_text}\n-N0110VFR DCT\n-EDAB{}\n\
                 -DOF/261203 RMK/TANKSTOPP\n-E/{} P/1 R/E A/WEISS MIT BLAUEN STREIFEN \
                 C/ERIKA MUSTER)",
                hhmm(second_time),
                hhmm(plan.stages[1].fuel.as_ref().unwrap().endurance()),
            )
            .as_str()
        )
    );
    assert!(first.draft.message.is_some());
    assert!(
        view.hints
            .iter()
            .any(|hint| hint.contains("Jede Etappe ist ein eigener Flug"))
    );
    assert!(!view.required);

    // Abflug nach dem Ende der Dämmerung.
    route(
        &mut core,
        Command::SetDeparture {
            time: Some(utc("2026-12-03T17:00:00Z")),
            clock: clock(0.0),
        },
    );
    let night = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert!(night.required);
    assert!(night.hints[0].contains("Nacht"), "{:?}", night.hints);
    let (state, reason, target) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::Notice);
    assert_eq!(target, BriefingTarget::FlightPlan);
    assert!(
        reason.starts_with("Kein Flugplan aufgegeben. Abflug oder Ankunft liegen in der Nacht")
    );
}

/// FPL-001: Die Höchstflugdauer einer späteren Etappe gilt nur, wenn der
/// Kraftstoff an Bord auf eine Angabe des Piloten zurückgeht: auf die zum
/// Abflug oder auf das, was er für den Platz davor als getankt angegeben
/// hat. Ein angenommener voller Tank bei der ersten Etappe macht auch den
/// Rest bei der Landung zur Annahme; im Flugplan der zweiten steht dann
/// keine Höchstflugdauer.
#[test]
fn fpl_001_no_endurance_from_an_assumed_tank_on_later_stages() {
    let mut core = core();
    trip(&mut core);
    let id = fly(&mut core, DEPARTURE);
    core.execute(Command::SetAircraftFlightPlan {
        id,
        data: Some(fpl_data()),
        clock: clock(0.0),
    })
    .unwrap();
    flight_plan(
        &mut core,
        Command::SetPilot(PilotInfo {
            name: "Erika Muster".to_owned(),
            phone: String::new(),
        }),
    );
    flight_plan(
        &mut core,
        Command::SetFlightPlanDetails {
            persons: Some(1),
            alternates: Vec::new(),
            remarks: String::new(),
            clock: clock(0.0),
        },
    );
    let ground = |fuel: Option<f64>| PlannedStop {
        ground_time: minutes(40),
        fuel_on_departure: fuel.map(liters),
    };
    // Nichts angegeben, weder zum Abflug noch am Platz dazwischen: Die
    // Planung rechnet mit dem vollen Tank, der Flugplan nicht.
    stop(&mut core, 1, Some(ground(None))).unwrap();
    let plan = plan(&mut core);
    assert!(plan.stages[0].fuel.as_ref().unwrap().assumed_full);
    assert!(plan.stages[1].fuel.is_some());
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    for stage in &view.stages {
        assert_eq!(stage.draft.gaps, vec![FplGap::Endurance], "{}", stage.stage);
        assert_eq!(stage.draft.message, None);
    }

    // Am Platz dazwischen getankt und angegeben: Die zweite Etappe hat
    // ihre Höchstflugdauer, die erste weiter nicht.
    stop(&mut core, 1, Some(ground(Some(100.0)))).unwrap();
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(view.stages[0].draft.gaps, vec![FplGap::Endurance]);
    assert_eq!(view.stages[1].draft.gaps, Vec::new());

    // Zum Abflug angegeben, am Platz dazwischen nicht: Beide gelten, die
    // zweite mit dem Rest bei der Landung.
    stop(&mut core, 1, Some(ground(None))).unwrap();
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: Some(liters(112.0)),
            clock: clock(0.0),
        },
    );
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(view.stages[0].draft.gaps, Vec::new());
    assert_eq!(view.stages[1].draft.gaps, Vec::new());
}

/// Das Flugzeug des Flugs mit geändertem Profil.
fn reshape(core: &mut Core, id: ofd_core::AircraftId, change: impl FnOnce(&mut AircraftProfile)) {
    let mut profile = core.flight_status().aircraft.unwrap().profile;
    change(&mut profile);
    core.execute(Command::UpdateAircraft {
        id,
        profile,
        clock: clock(0.0),
    })
    .unwrap();
}

fn resolve(core: &mut Core, stage: usize, gap: FplGap) -> Result<FplTarget, CoreError> {
    core.execute(Command::ResolveFlightPlanGap { stage, gap })
        .map(|outcome| match outcome {
            Outcome::FlightPlanTarget(target) => target,
            other => panic!("{other:?}"),
        })
}

fn open_pages(core: &mut Core) -> Vec<Page> {
    core.display(clock(0.0))
        .pages
        .iter()
        .map(|frame| frame.page)
        .collect()
}

fn planning(core: &mut Core) -> PlanPage {
    match core
        .execute(Command::DescribePlanPage {
            clock: clock(0.0),
            local_offset_s: None,
        })
        .unwrap()
    {
        Outcome::PlanPage(page) => *page,
        other => panic!("{other:?}"),
    }
}

/// FPL-002: Haben mehrere Lücken denselben Grund und denselben Ort der
/// Eingabe, steht oben auf der Seite eine Zeile und nicht fünf. Ohne
/// gewähltes Flugzeug standen dort „Kennzeichen fehlt“, „Typ, Ausrüstung
/// und Farbe fehlt“, „Reisegeschwindigkeit fehlt“, „Flugzeit fehlt“ und
/// „Höchstflugdauer fehlt“, jede mit „Für den Flug ist kein Flugzeug
/// gewählt“ (gesehen im Simulator, 27.12.2026). An den Feldern bleibt jede
/// Lücke für sich.
#[test]
fn fpl_002_one_cause_is_one_warning() {
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let bare = flight_plan(&mut core, Command::DescribeFlightPlan);
    let stage = &bare.stages[0];
    let warnings = stage.warnings();
    let about_aircraft: Vec<&FplGapNote> = warnings
        .iter()
        .filter(|warning| warning.target == FplTarget::Plan(PlanEntry::Aircraft))
        .collect();
    assert_eq!(about_aircraft.len(), 1);
    assert_eq!(
        about_aircraft[0].text,
        "Für den Flug ist kein Flugzeug gewählt. Davon hängen ab: Kennzeichen, Typ, \
         Ausrüstung und Farbe, Reisegeschwindigkeit, Flugzeit, Höchstflugdauer"
    );
    // Ein Tipp auf die Zeile führt, wohin jede ihrer Lücken führt.
    assert_eq!(about_aircraft[0].gap, FplGap::Registration);
    assert_eq!(about_aircraft[0].subject, "Flugzeug");
    // Die Zeile steht, wo die erste ihrer Lücken stand; die übrigen
    // Lücken stehen wie bisher da, jede einmal.
    assert_eq!(warnings[0], *about_aircraft[0]);
    assert_eq!(warnings.len(), stage.notes.len() - 4);
    for gap in [FplGap::OffBlock, FplGap::Persons, FplGap::Pilot] {
        let note = stage.note(gap).unwrap();
        assert_eq!(
            warnings.iter().filter(|warning| *warning == note).count(),
            1,
            "{gap:?}"
        );
    }
    // An den Feldern bleibt jede Lücke für sich.
    assert_eq!(stage.notes.len(), stage.draft.gaps.len());

    // Fehlt beim Flugzeug die Reisegeschwindigkeit, gibt es kein Navlog:
    // Geschwindigkeit, Flugzeit und Höchstflugdauer fehlen aus einem Grund.
    let mut core = self::core();
    let id = ready_to_file(&mut core);
    reshape(&mut core, id, |profile| profile.cruise_speed = None);
    let slow = flight_plan(&mut core, Command::DescribeFlightPlan);
    let stage = &slow.stages[0];
    let warnings = stage.warnings();
    let target = FplTarget::Aircraft {
        aircraft: id,
        entry: AircraftEntry::CruiseSpeed,
    };
    let about_speed: Vec<&FplGapNote> = warnings
        .iter()
        .filter(|warning| warning.target == target)
        .collect();
    assert_eq!(about_speed.len(), 1, "{warnings:?}");
    assert_eq!(
        about_speed[0].text,
        "Beim Flugzeug fehlt die Reisegeschwindigkeit. Davon hängen ab: Geschwindigkeit in \
         Feld 15, Flugzeit, Höchstflugdauer"
    );
    assert_eq!(resolve(&mut core, 0, about_speed[0].gap), Ok(target));

    // Eine Lücke allein behält ihren Satz.
    let mut core = self::core();
    ready_to_file(&mut core);
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: None,
            clock: clock(0.0),
        },
    );
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(view.stages[0].warnings(), view.stages[0].notes);
}

/// FPL-002: Zu jeder Lücke sagt der Kern, was genau fehlt und wo es
/// eingetragen wird. Die Höchstflugdauer nennt den wirklichen Grund: Ist
/// der Verbrauch da und nur der Kraftstoff an Bord nicht angegeben, steht
/// genau das da, und vom Verbrauch ist keine Rede.
#[test]
fn fpl_002_every_gap_says_what_is_missing_and_where() {
    // Ohne Flugzeug: Was vom Flugzeug kommt, führt zur Auswahl des
    // Flugzeugs; die Abflugzeit zur Abflugzeit; Personen und Pilot stehen
    // auf der Seite selbst.
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let bare = flight_plan(&mut core, Command::DescribeFlightPlan);
    let stage = &bare.stages[0];
    let gaps: Vec<FplGap> = stage.notes.iter().map(|note| note.gap).collect();
    assert_eq!(gaps, stage.draft.gaps);
    for gap in [
        FplGap::Registration,
        FplGap::Aircraft,
        FplGap::Speed,
        FplGap::Elapsed,
        FplGap::Endurance,
    ] {
        let note = stage.note(gap).unwrap();
        assert_eq!(note.subject, "Flugzeug", "{gap:?}");
        assert_eq!(note.target, FplTarget::Plan(PlanEntry::Aircraft), "{gap:?}");
        assert!(
            note.text
                .ends_with("fehlt: Für den Flug ist kein Flugzeug gewählt"),
            "{}",
            note.text
        );
    }
    let off_block = stage.note(FplGap::OffBlock).unwrap();
    assert_eq!(off_block.target, FplTarget::Plan(PlanEntry::Departure));
    assert_eq!(off_block.text, "Abflugzeit fehlt");
    let persons = stage.note(FplGap::Persons).unwrap();
    assert_eq!(persons.subject, "Personen an Bord");
    assert_eq!(persons.target, FplTarget::Field(FplField::Persons));
    assert_eq!(
        persons.target.place(),
        "Eintragen unter „Angaben zu diesem Flug“"
    );
    let pilot = stage.note(FplGap::Pilot).unwrap();
    assert_eq!(pilot.target, FplTarget::Field(FplField::PilotName));
    assert_eq!(pilot.target.place(), "Eintragen unter „Pilot“");
    assert_eq!(stage.note(FplGap::Colour), None);

    // Ein Flugzeug ohne Angaben für den Flugplan: Die stehen auf der Seite.
    let id = fly(&mut core, DEPARTURE);
    let chosen = flight_plan(&mut core, Command::DescribeFlightPlan);
    let data = chosen.stages[0].note(FplGap::Aircraft).unwrap();
    assert_eq!(data.target, FplTarget::Field(FplField::TypeDesignator));
    assert_eq!(data.target.place(), "Eintragen unter „Flugzeug“");

    // Alles da bis auf den Kraftstoff an Bord: Tankinhalt und Verbrauch
    // stehen beim Flugzeug, der Pilot hat für diesen Flug nichts angegeben.
    let mut core = self::core();
    let id_ready = ready_to_file(&mut core);
    assert_eq!(id_ready, id);
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: None,
            clock: clock(0.0),
        },
    );
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    let stage = &view.stages[0];
    assert_eq!(stage.notes.len(), 1);
    let note = stage.note(FplGap::Endurance).unwrap();
    assert_eq!(note.subject, "Kraftstoff an Bord");
    assert_eq!(
        note.text,
        "Höchstflugdauer fehlt: Kraftstoff an Bord ist nicht angegeben. Einen vollen Tank \
         nimmt die App für den Flugplan nicht an"
    );
    assert!(!note.text.contains("Verbrauch"));
    assert_eq!(note.target, FplTarget::Plan(PlanEntry::FuelOnBoard));
    assert_eq!(
        note.target.place(),
        "Eintragen in der Planung, Schritt „Flugzeug“"
    );
    // Feld 19 nennt dieselbe Lücke.
    let supplementary = stage
        .draft
        .items
        .iter()
        .find(|item| item.number == "19")
        .unwrap();
    assert_eq!(supplementary.missing, vec![FplGap::Endurance]);

    // Der Verbrauch fehlt beim Flugzeug: Dann fehlt er, und der Tipp führt
    // in die Angaben des Flugzeugs.
    reshape(&mut core, id, |profile| profile.fuel_flow = None);
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    let note = view.stages[0].note(FplGap::Endurance).unwrap();
    assert_eq!(note.subject, "Verbrauch im Reiseflug");
    assert_eq!(
        note.text,
        "Höchstflugdauer fehlt: Beim Flugzeug fehlt der Verbrauch im Reiseflug"
    );
    assert_eq!(
        note.target,
        FplTarget::Aircraft {
            aircraft: id,
            entry: AircraftEntry::FuelFlow
        }
    );
    assert_eq!(
        note.target.place(),
        "Eintragen in den Angaben des Flugzeugs"
    );

    // Die Reisegeschwindigkeit fehlt: Dann gibt es kein Navlog, und Flugzeit
    // und Höchstflugdauer nennen sie als Grund.
    reshape(&mut core, id, |profile| {
        profile.fuel_flow = Some(FuelFlow::from_liters_per_hour(28.0).unwrap());
        profile.cruise_speed = None;
    });
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    let stage = &view.stages[0];
    let speed_target = FplTarget::Aircraft {
        aircraft: id,
        entry: AircraftEntry::CruiseSpeed,
    };
    assert_eq!(stage.note(FplGap::Speed).unwrap().target, speed_target);
    for gap in [FplGap::Elapsed, FplGap::Endurance] {
        let note = stage.note(gap).unwrap();
        assert_eq!(note.subject, "Reisegeschwindigkeit", "{gap:?}");
        assert_eq!(note.target, speed_target, "{gap:?}");
    }

    // Das Kennzeichen fehlt: in den Angaben des Flugzeugs.
    reshape(&mut core, id, |profile| {
        profile.cruise_speed = Some(Speed::from_kt(110.0).unwrap());
        profile.registration = None;
    });
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(
        view.stages[0].note(FplGap::Registration).unwrap().target,
        FplTarget::Aircraft {
            aircraft: id,
            entry: AircraftEntry::Registration
        }
    );

    // Bei einer zweiten Etappe ohne jede Angabe zum Kraftstoff sagt die
    // Lücke, dass er weder für den Abflug noch für die Etappe angegeben ist.
    let mut core = self::core();
    trip(&mut core);
    fly(&mut core, DEPARTURE);
    stop(
        &mut core,
        1,
        Some(PlannedStop {
            ground_time: minutes(40),
            fuel_on_departure: None,
        }),
    )
    .unwrap();
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    let later = view.stages[1].note(FplGap::Endurance).unwrap();
    assert_eq!(later.subject, "Kraftstoff an Bord");
    assert!(
        later
            .text
            .contains("weder für den Abflug noch für diese Etappe angegeben"),
        "{}",
        later.text
    );
}

/// FPL-002: Ein Tipp auf eine Lücke führt zur Eingabe. Steht sie auf der
/// Seite „Flugplan“, bleibt die Seite; steht sie in der Planung, zeigt die
/// Planung den Schritt und bietet den Weg zurück an; steht sie beim
/// Flugzeug, legen sich dessen Angaben über die Seite, und „Zurück“ führt
/// wieder zum Flugplan.
#[test]
fn fpl_002_resolving_a_gap_leads_to_its_input() {
    let mut core = core();
    let id = ready_to_file(&mut core);
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: None,
            clock: clock(0.0),
        },
    );
    flight_plan(
        &mut core,
        Command::SetFlightPlanDetails {
            persons: None,
            alternates: Vec::new(),
            remarks: String::new(),
            clock: clock(0.0),
        },
    );
    // Der Pilot steht im Briefing und öffnet den Flugplan.
    core.execute(Command::SetPlanStep(PlanStep::Briefing))
        .unwrap();
    core.execute(Command::OpenPage(Page::FlightPlan)).unwrap();
    assert_eq!(planning(&mut core).back_to, None);

    // Eine Eingabe auf der Seite: Nichts ändert sich, die Antwort nennt sie.
    assert_eq!(
        resolve(&mut core, 0, FplGap::Persons),
        Ok(FplTarget::Field(FplField::Persons))
    );
    assert_eq!(open_pages(&mut core), vec![Page::FlightPlan]);
    assert_eq!(planning(&mut core).back_to, None);

    // Was nicht fehlt, führt nirgendhin; eine Etappe, die es nicht gibt,
    // auch nicht.
    assert_eq!(
        resolve(&mut core, 0, FplGap::Pilot),
        Err(CoreError::FlightPlanGapClosed)
    );
    assert_eq!(
        resolve(&mut core, 3, FplGap::Persons),
        Err(CoreError::UnknownStage { stage: 3 })
    );
    assert_eq!(open_pages(&mut core), vec![Page::FlightPlan]);

    // Kraftstoff an Bord steht in der Planung im Schritt „Flugzeug“: Die
    // Seite schließt sich, die Planung zeigt den Schritt und den Weg zurück.
    assert_eq!(
        resolve(&mut core, 0, FplGap::Endurance),
        Ok(FplTarget::Plan(PlanEntry::FuelOnBoard))
    );
    assert_eq!(open_pages(&mut core), Vec::new());
    let page = planning(&mut core);
    assert_eq!(page.place.view, PlanView::Page);
    assert_eq!(page.place.step, PlanStep::Aircraft);
    assert_eq!(
        page.back_to,
        Some(PlanReturn {
            page: Page::FlightPlan,
            label: "Zurück zum Flugplan"
        })
    );
    // Der Weg zurück bleibt, während der Pilot einträgt und zwischen den
    // Schritten wechselt.
    core.execute(Command::FillTank { clock: clock(0.0) })
        .unwrap();
    core.execute(Command::SetPlanStep(PlanStep::Navlog))
        .unwrap();
    assert!(planning(&mut core).back_to.is_some());
    // Zurück auf der Seite ist er verbraucht, und die Lücke ist zu.
    core.execute(Command::OpenPage(Page::FlightPlan)).unwrap();
    assert_eq!(open_pages(&mut core), vec![Page::FlightPlan]);
    assert_eq!(planning(&mut core).back_to, None);
    assert_eq!(
        resolve(&mut core, 0, FplGap::Endurance),
        Err(CoreError::FlightPlanGapClosed)
    );

    // Der Verbrauch steht beim Flugzeug: Dessen Angaben legen sich über
    // die Seite, und „Zurück“ führt wieder zum Flugplan.
    reshape(&mut core, id, |profile| profile.fuel_flow = None);
    assert_eq!(
        resolve(&mut core, 0, FplGap::Endurance),
        Ok(FplTarget::Aircraft {
            aircraft: id,
            entry: AircraftEntry::FuelFlow
        })
    );
    assert_eq!(
        open_pages(&mut core),
        vec![Page::FlightPlan, Page::AircraftEdit { aircraft: Some(id) }]
    );
    assert_eq!(planning(&mut core).back_to, None);
    core.execute(Command::PageBack).unwrap();
    assert_eq!(open_pages(&mut core), vec![Page::FlightPlan]);

    // Ein anderer Flug nimmt den Weg zurück mit: Er gehörte zum Flug davor.
    reshape(&mut core, id, |profile| {
        profile.fuel_flow = Some(FuelFlow::from_liters_per_hour(28.0).unwrap());
    });
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: None,
            clock: clock(0.0),
        },
    );
    resolve(&mut core, 0, FplGap::Endurance).unwrap();
    assert!(planning(&mut core).back_to.is_some());
    core.execute(Command::NewFlight { clock: clock(0.0) })
        .unwrap();
    assert_eq!(planning(&mut core).back_to, None);
}

/// FPL-002: Fehlt dem Flug das Flugzeug, führt die Lücke in den Schritt
/// „Flugzeug“ der Planung, und gewählt wird es auf der Seite „Flugzeuge“.
/// Der Weg zurück zum Flugplan übersteht das: Die Seiten des Flugzeugs
/// gehören zu diesem Schritt. Eine Seite, die nichts mit ihm zu tun hat,
/// nimmt den Weg zurück mit.
#[test]
fn fpl_002_the_way_back_survives_choosing_the_aircraft() {
    let mut core = core();
    let id = ready_to_file(&mut core);
    route(
        &mut core,
        Command::SetFlightAircraft {
            aircraft: None,
            clock: clock(0.0),
        },
    );
    core.execute(Command::OpenPage(Page::FlightPlan)).unwrap();
    assert_eq!(
        resolve(&mut core, 0, FplGap::Registration),
        Ok(FplTarget::Plan(PlanEntry::Aircraft))
    );
    assert!(planning(&mut core).back_to.is_some());

    // Der Pilot öffnet die Liste der Flugzeuge, wählt eines und ist wieder
    // in der Planung: Der Weg zurück steht noch da.
    core.execute(Command::OpenPage(Page::Aircraft)).unwrap();
    route(
        &mut core,
        Command::SetFlightAircraft {
            aircraft: Some(id),
            clock: clock(0.0),
        },
    );
    core.execute(Command::PageBack).unwrap();
    assert_eq!(open_pages(&mut core), Vec::new());
    assert!(planning(&mut core).back_to.is_some());

    // Auch wer die Angaben des Flugzeugs ansieht und zurückkommt, behält
    // ihn.
    core.execute(Command::OpenPage(Page::AircraftEdit { aircraft: Some(id) }))
        .unwrap();
    core.execute(Command::PageBack).unwrap();
    assert!(planning(&mut core).back_to.is_some());

    // Das Logbuch hat mit der Lücke nichts zu tun: Der Weg zurück ist weg.
    core.execute(Command::OpenPage(Page::Logbook)).unwrap();
    core.execute(Command::PageBack).unwrap();
    assert_eq!(planning(&mut core).back_to, None);
}

/// FUEL-004: „Voll getankt“ macht den ausfliegbaren Tankinhalt des
/// Flugzeugs zur Angabe des Piloten. Danach ist der volle Tank nicht mehr
/// angenommen, sondern angegeben, und der Flugplan hat seine
/// Höchstflugdauer. Ohne Flugzeug oder ohne Tankinhalt gibt es das Angebot
/// nicht.
#[test]
fn fuel_004_full_tank_becomes_the_pilots_statement() {
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    // Ohne Flugzeug: kein Angebot, und der Command wird abgelehnt.
    assert_eq!(core.flight_status().full_tank_offer(), None);
    assert_eq!(
        core.execute(Command::FillTank { clock: clock(0.0) }),
        Err(CoreError::TankUnknown)
    );

    let mut core = self::core();
    let id = ready_to_file(&mut core);
    // 112 l angegeben, der Tank fasst 150 l: Das Angebot nennt die Menge.
    let offer = core.flight_status().full_tank_offer().unwrap();
    assert_eq!(offer.fuel, liters(150.0));
    assert_eq!(offer.label, "Voll getankt (150 l)");
    // Nichts angegeben: Die Planung nimmt den vollen Tank an, der Flugplan
    // nicht, und das Angebot steht da.
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: None,
            clock: clock(0.0),
        },
    );
    assert!(plan(&mut core).fuel.assessed().unwrap().assumed_full);
    assert!(core.flight_status().full_tank_offer().is_some());
    let before = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(before.stages[0].draft.gaps, vec![FplGap::Endurance]);

    // „Voll getankt“: 150 l sind jetzt die Angabe des Piloten.
    let status = route(&mut core, Command::FillTank { clock: clock(0.0) });
    assert_eq!(
        core.flight_status().setup.fuel_on_board,
        Some(liters(150.0))
    );
    let fuel = status.plan.unwrap().fuel;
    let fuel = fuel.assessed().unwrap();
    assert!(!fuel.assumed_full);
    assert_eq!(fuel.on_board, liters(150.0));
    // Genau diese Menge ist angegeben: Das Angebot ist weg.
    assert_eq!(core.flight_status().full_tank_offer(), None);
    // 150 l bei 28 l/h: fünf Stunden, 21 Minuten und 26 Sekunden; der
    // Flugplan rundet wie bei jeder Dauer auf die volle Minute auf.
    let after = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(after.stages[0].draft.gaps, Vec::new());
    assert!(
        after.stages[0]
            .draft
            .message
            .as_deref()
            .unwrap()
            .contains("-E/0522 P/2"),
        "{:?}",
        after.stages[0].draft.message
    );
    // Eine andere Menge bringt das Angebot zurück.
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: Some(liters(100.0)),
            clock: clock(0.0),
        },
    );
    assert!(core.flight_status().full_tank_offer().is_some());

    // Ein Flugzeug, das seinen Tankinhalt nicht nennt: kein Angebot, und
    // der Command wird abgelehnt, ohne die Angabe zu ändern.
    reshape(&mut core, id, |profile| profile.usable_fuel = None);
    assert_eq!(core.flight_status().full_tank_offer(), None);
    assert_eq!(
        core.execute(Command::FillTank { clock: clock(0.0) }),
        Err(CoreError::TankUnknown)
    );
    assert_eq!(
        core.flight_status().setup.fuel_on_board,
        Some(liters(100.0))
    );
}

/// FUEL-004: Der Knopf „Voll getankt“ steht in der Zeile „Kraftstoff an
/// Bord“, solange das Flugzeug seinen Tankinhalt nennt, und zeigt, ob der
/// volle Tank die Angabe des Piloten ist. Ein Tank, den die Planung nur
/// annimmt, schaltet ihn nicht ein; ein zweiter Tipp nimmt die Angabe
/// zurück.
#[test]
fn fuel_004_full_tank_button_stays_and_shows_its_state() {
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    // Ohne Flugzeug gibt es den Knopf nicht.
    assert_eq!(core.flight_status().full_tank(), None);

    let mut core = self::core();
    let id = ready_to_file(&mut core);
    // 112 l angegeben, der Tank fasst 150 l: Der Knopf steht da und ist aus.
    let button = core.flight_status().full_tank().unwrap();
    assert_eq!(button.label, "Voll getankt");
    assert_eq!(button.fuel, liters(150.0));
    assert!(!button.stated);

    // Nichts angegeben: Die Planung nimmt den vollen Tank an. Das ist keine
    // Angabe, der Knopf bleibt aus.
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: None,
            clock: clock(0.0),
        },
    );
    assert!(plan(&mut core).fuel.assessed().unwrap().assumed_full);
    assert!(!core.flight_status().full_tank().unwrap().stated);

    // Ein Tipp: Der volle Tank ist angegeben, der Knopf bleibt stehen und
    // ist an.
    route(&mut core, Command::FillTank { clock: clock(0.0) });
    let button = core.flight_status().full_tank().unwrap();
    assert!(button.stated);
    assert_eq!(button.label, "Voll getankt");
    assert!(!plan(&mut core).fuel.assessed().unwrap().assumed_full);

    // Der zweite Tipp nimmt die Angabe zurück: Es wird wieder mit dem
    // vollen Tank gerechnet, ohne dass er angegeben wäre.
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: None,
            clock: clock(0.0),
        },
    );
    assert!(!core.flight_status().full_tank().unwrap().stated);
    assert_eq!(core.flight_status().setup.fuel_on_board, None);
    assert!(plan(&mut core).fuel.assessed().unwrap().assumed_full);

    // Wer genau den vollen Tank von Hand eingibt, hat ihn auch angegeben.
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: Some(liters(150.0)),
            clock: clock(0.0),
        },
    );
    assert!(core.flight_status().full_tank().unwrap().stated);
    // Eine andere Menge schaltet den Knopf aus.
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: Some(liters(100.0)),
            clock: clock(0.0),
        },
    );
    assert!(!core.flight_status().full_tank().unwrap().stated);

    // Ein Flugzeug, das seinen Tankinhalt nicht nennt: kein Knopf.
    reshape(&mut core, id, |profile| profile.usable_fuel = None);
    assert_eq!(core.flight_status().full_tank(), None);
}

/// FPL-001, BRF-005: Die App gibt den Flugplan nicht auf; der Pilot hält
/// fest, dass er es getan hat. Ändert sich der Flug danach, stimmt der
/// aufgegebene Flugplan nicht mehr, und die App sagt es. „In Ordnung“ ist
/// die Zeile nur mit aufgegebenem und bestätigtem Flugplan.
#[test]
fn fpl_001_filing_is_recorded_and_watched() {
    let mut core = core();
    let (state, reason, target) = flight_plan_row(&mut core);
    assert_eq!(
        (state, reason.as_str(), target),
        (
            BriefingState::NotChecked,
            "Keine Route",
            BriefingTarget::Route
        )
    );

    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    // Ein unvollständiger Flugplan kann nicht aufgegeben sein.
    let mark = |core: &mut Core, stage: usize, mark: FilingMark, minute: f64| {
        core.execute(Command::MarkFlightPlan {
            stage,
            mark,
            clock: clock(minute),
        })
    };
    assert_eq!(
        mark(&mut core, 0, FilingMark::Filed, 0.0),
        Err(CoreError::FlightPlanIncomplete)
    );

    let mut core = self::core();
    ready_to_file(&mut core);
    assert_eq!(
        mark(&mut core, 1, FilingMark::Filed, 0.0),
        Err(CoreError::UnknownStage { stage: 1 })
    );
    let (state, reason, target) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::NotChecked);
    assert_eq!(target, BriefingTarget::FlightPlan);
    assert!(reason.starts_with("Kein Flugplan aufgegeben."), "{reason}");

    mark(&mut core, 0, FilingMark::Filed, 5.0).unwrap();
    let filed_at = utc("2026-12-02T13:45:00Z");
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(view.stages[0].filing, FilingState::Filed { at: filed_at });
    let (state, reason, _) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::Notice);
    assert_eq!(
        reason,
        "Aufgegeben am 02.12.2026 um 13:45 UTC, Bestätigung steht aus"
    );

    // Die Bestätigung wird nachgetragen; der Zeitpunkt des Aufgebens bleibt.
    mark(&mut core, 0, FilingMark::Acknowledged, 20.0).unwrap();
    let view = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(
        view.stages[0].filing,
        FilingState::Acknowledged { at: filed_at }
    );
    let (state, reason, _) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::Ok);
    assert_eq!(
        reason,
        "Aufgegeben am 02.12.2026 um 13:45 UTC und bestätigt"
    );

    // Der Stand übersteht einen Neustart.
    let saved = core.flights_snapshot().unwrap();
    let mut restarted = self::core();
    restarted
        .execute(Command::RestoreFlights {
            snapshot: saved,
            clock: clock(21.0),
        })
        .unwrap();
    let again = flight_plan(&mut restarted, Command::DescribeFlightPlan);
    assert_eq!(again, view);

    // Eine halbe Stunde später abfliegen: Der aufgegebene Flugplan nennt
    // eine andere Abflugzeit.
    route(
        &mut core,
        Command::SetDeparture {
            time: Some(utc("2026-12-03T10:30:00Z")),
            clock: clock(30.0),
        },
    );
    let changed = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(
        changed.stages[0].filing,
        FilingState::ChangedSinceFiling { at: filed_at }
    );
    let (state, reason, _) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::Problem);
    assert!(reason.contains("stimmt nicht mehr"), "{reason}");
    // Zurück auf die alte Zeit stimmt er wieder.
    route(
        &mut core,
        Command::SetDeparture {
            time: Some(utc(DEPARTURE)),
            clock: clock(31.0),
        },
    );
    assert_eq!(flight_plan_row(&mut core).0, BriefingState::Ok);
    // Auch ein anderes Flugzeug macht ihn falsch, und er bleibt vermerkt.
    route(
        &mut core,
        Command::SetFlightAircraft {
            aircraft: None,
            clock: clock(32.0),
        },
    );
    assert_eq!(flight_plan_row(&mut core).0, BriefingState::Problem);

    // Zurückgenommen ist wieder nichts aufgegeben.
    mark(&mut core, 0, FilingMark::NotFiled, 33.0).unwrap();
    let cleared = flight_plan(&mut core, Command::DescribeFlightPlan);
    assert_eq!(cleared.stages[0].filing, FilingState::NotFiled);
    assert!(cleared.details.filed.is_empty());
}

/// BRF-005: Die Zeile „Flugplan“ in „Briefing“ bei einem Flug mit
/// Zwischenlandung. Sie nennt die Etappe, der etwas fehlt, und ist erst „in
/// Ordnung“, wenn zu jeder Etappe ein aufgegebener und bestätigter Flugplan
/// festgehalten ist. Ohne Route und ohne aufgegebenen Flugplan ist sie
/// „nicht geprüft“, nie „in Ordnung“.
#[test]
fn brf_005_flight_plan_row_names_the_stage() {
    let mut core = core();
    assert_eq!(flight_plan_row(&mut core).0, BriefingState::NotChecked);

    trip(&mut core);
    let id = fly(&mut core, DEPARTURE);
    route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: Some(liters(112.0)),
            clock: clock(0.0),
        },
    );
    core.execute(Command::SetAircraftFlightPlan {
        id,
        data: Some(fpl_data()),
        clock: clock(0.0),
    })
    .unwrap();
    flight_plan(
        &mut core,
        Command::SetPilot(PilotInfo {
            name: "Erika Muster".to_owned(),
            phone: String::new(),
        }),
    );
    flight_plan(
        &mut core,
        Command::SetFlightPlanDetails {
            persons: Some(1),
            alternates: Vec::new(),
            remarks: String::new(),
            clock: clock(0.0),
        },
    );
    stop(
        &mut core,
        1,
        Some(PlannedStop {
            ground_time: minutes(40),
            fuel_on_departure: None,
        }),
    )
    .unwrap();
    let mark = |core: &mut Core, stage: usize, mark: FilingMark, minute: f64| {
        core.execute(Command::MarkFlightPlan {
            stage,
            mark,
            clock: clock(minute),
        })
        .unwrap();
    };

    // Nichts aufgegeben, und die App sieht keinen Grund für eine Pflicht.
    let (state, reason, target) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::NotChecked);
    assert_eq!(target, BriefingTarget::FlightPlan);
    assert!(reason.starts_with("Kein Flugplan aufgegeben."), "{reason}");

    // Nur die erste Etappe aufgegeben: Die Zeile nennt die zweite.
    mark(&mut core, 0, FilingMark::Filed, 5.0);
    let (state, reason, _) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::Notice);
    assert_eq!(reason, "Etappe 2 (EDCY → EDAB): Flugplan nicht aufgegeben");

    // Beide aufgegeben, eine Bestätigung steht aus.
    mark(&mut core, 1, FilingMark::Filed, 6.0);
    mark(&mut core, 1, FilingMark::Acknowledged, 7.0);
    let (state, reason, _) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::Notice);
    assert_eq!(
        reason,
        "Etappe 1 (EDAZ → EDCY): Aufgegeben am 02.12.2026 um 13:45 UTC, Bestätigung steht aus"
    );

    // Beide bestätigt.
    mark(&mut core, 0, FilingMark::Acknowledged, 8.0);
    let (state, reason, _) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::Ok);
    assert_eq!(reason, "2 Flugpläne aufgegeben und bestätigt");

    // Eine längere Zeit am Boden verschiebt nur den Abflug der zweiten
    // Etappe: Ihr Flugplan stimmt nicht mehr, und die Zeile nennt sie.
    stop(
        &mut core,
        1,
        Some(PlannedStop {
            ground_time: minutes(70),
            fuel_on_departure: None,
        }),
    )
    .unwrap();
    let (state, reason, _) = flight_plan_row(&mut core);
    assert_eq!(state, BriefingState::Problem);
    assert!(
        reason.starts_with("Etappe 2 (EDCY → EDAB): ") && reason.contains("stimmt nicht mehr"),
        "{reason}"
    );
    assert!(!reason.contains("Etappe 1"), "{reason}");
}

// ---------------------------------------------------------------------------
// LOG-001 Logbuch
// ---------------------------------------------------------------------------

fn airport(code: &str) -> LatLon {
    germany()
        .airports
        .iter()
        .find(|airport| airport.icao.as_deref() == Some(code))
        .unwrap()
        .position
}

/// Fliegt von Schönhagen nach Lüsse: rollen, mit 100 kt hinüber, rollen,
/// stehen. Ohne Geländepaket entscheidet die Geschwindigkeit über Abheben
/// und Aufsetzen. Liefert die Sekunden bis zum Ende.
fn hop(core: &mut Core) -> f64 {
    let from = airport("EDAZ");
    let to = airport("EDOJ");
    let line = ofd_geo::inverse(from, to).unwrap();
    let course = line.initial_course;
    let cruise = Speed::from_kt(100.0).unwrap();
    let airborne = (line.distance.as_m() / cruise.as_mps()).round() as u32;
    let mut position = from;
    let mut time = 0.0;
    let _ = core.display(clock(0.0));
    let mut step = |core: &mut Core, speed_kt: f64, seconds: u32| {
        let speed = Speed::from_kt(speed_kt).unwrap();
        for _ in 0..seconds {
            time += 1.0;
            if speed_kt > 0.0 {
                position =
                    ofd_geo::direct(position, course, Distance::from_m(speed.as_mps()).unwrap())
                        .unwrap();
            }
            let _ = core.display(clock(time / 60.0));
            core.execute(Command::ReportPosition(PositionFix {
                position,
                gnss_altitude: None,
                track: Some(course),
                ground_speed: Some(speed),
                horizontal_accuracy: Distance::from_m(5.0).unwrap(),
                time: Duration::from_secs_f64(time),
            }))
            .unwrap();
        }
        time
    };
    step(core, 0.0, 5);
    step(core, 15.0, 20);
    step(core, 100.0, airborne - 20);
    step(core, 15.0, 20);
    step(core, 0.0, 150)
}

/// LOG-001: Beendet der Pilot den Flug, steht er im Logbuch: Flugzeug,
/// Start- und Landeort, Zeiten, Landungen, Strecke und Pilot, ohne dass
/// jemand etwas eintippt. Das Logbuch übersteht einen Neustart und lässt
/// sich als Tabelle herausgeben.
#[test]
fn log_001_ended_flight_is_written_to_the_logbook() {
    let mut core = core();
    let id = aircraft(&mut core);
    core.execute(Command::SetAircraftFlightPlan {
        id,
        data: Some(fpl_data()),
        clock: clock(0.0),
    })
    .unwrap();
    flight_plan(
        &mut core,
        Command::SetPilot(PilotInfo {
            name: "Erika Muster".to_owned(),
            phone: String::new(),
        }),
    );
    assert!(logbook(&mut core, Command::ListLogbook).entries.is_empty());
    assert_eq!(core.logbook_snapshot(), None);

    let end = hop(&mut core);
    // Solange der Flug läuft, steht nichts im Logbuch.
    assert!(logbook(&mut core, Command::ListLogbook).entries.is_empty());
    core.execute(Command::SetPhase {
        phase: Phase::Debrief,
        confirmed: false,
        clock: clock(end / 60.0),
    })
    .unwrap();

    let view = logbook(&mut core, Command::ListLogbook);
    assert_eq!(view.entries.len(), 1);
    let entry = view.entries[0].clone();
    assert_eq!(entry.aircraft, "Reiseflugzeug");
    assert_eq!(entry.registration.as_deref(), Some("D-EABC"));
    assert_eq!(entry.aircraft_type.as_deref(), Some("C172"));
    assert_eq!(entry.from.as_deref(), Some("EDAZ"));
    assert_eq!(entry.to.as_deref(), Some("EDOJ"));
    assert_eq!(entry.pilot, "Erika Muster");
    assert_eq!(entry.landings, 1);
    assert!(!entry.simulated && !entry.edited && !entry.takeoff_unseen);
    let distance = ofd_geo::inverse(airport("EDAZ"), airport("EDOJ"))
        .unwrap()
        .distance;
    assert!(
        (entry.distance.as_nm() - distance.as_nm()).abs() < 1.0,
        "{:?}",
        entry.distance
    );
    let airborne = distance.as_m() / Speed::from_kt(100.0).unwrap().as_mps();
    assert!(
        (entry.flight_time.as_secs_f64() - airborne).abs() < 30.0,
        "{:?}",
        entry.flight_time
    );
    assert!(entry.block_time > entry.flight_time);
    // Die Uhrzeiten stehen in ihrer Reihenfolge.
    let times = [
        entry.off_block,
        entry.takeoff,
        entry.landing,
        entry.on_block,
        entry.ended,
    ];
    assert!(times.iter().all(Option::is_some), "{times:?}");
    assert!(times.windows(2).all(|pair| pair[0] <= pair[1]), "{times:?}");
    assert_eq!(view.totals.flights, 1);
    assert_eq!(view.totals.flight_time, entry.flight_time);
    assert_eq!(view.totals.landings, 1);

    // Der Pilot ergänzt Bemerkungen.
    let edited = logbook(
        &mut core,
        Command::UpdateLogEntry {
            id: entry.id,
            edit: LogEdit {
                from: "EDAZ".to_owned(),
                to: "EDOJ".to_owned(),
                landings: 1,
                pilot: "Erika Muster".to_owned(),
                remarks: "Überführung".to_owned(),
            },
        },
    );
    assert_eq!(edited.entries[0].remarks, "Überführung");
    assert!(edited.entries[0].edited);
    assert_eq!(edited.entries[0].flight_time, entry.flight_time);

    // Die Tabelle: Kopfzeile und eine Zeile je Flug.
    let csv = match core.execute(Command::ExportLogbook).unwrap() {
        Outcome::Export(csv) => csv,
        other => panic!("{other:?}"),
    };
    let lines: Vec<&str> = csv.lines().collect();
    assert_eq!(lines.len(), 2);
    assert!(lines[1].starts_with("02.12.2026;D-EABC;C172;Reiseflugzeug;EDAZ;EDOJ;13:40;"));
    let tail = format!(";1;{:.0};Erika Muster;Überführung", entry.distance.as_nm());
    assert!(lines[1].ends_with(&tail), "{}", lines[1]);

    // Neustart.
    let saved = core.logbook_snapshot().unwrap();
    let mut restarted = self::core();
    let restored = logbook(&mut restarted, Command::RestoreLogbook { snapshot: saved });
    assert_eq!(restored, edited);
    assert!(
        restarted
            .execute(Command::RestoreLogbook {
                snapshot: "{".to_owned()
            })
            .is_err()
    );
    // Ein Stand, der sich nicht lesen lässt, lässt das Logbuch, wie es ist.
    assert_eq!(logbook(&mut restarted, Command::ListLogbook), edited);

    let emptied = logbook(&mut core, Command::DeleteLogEntry { id: entry.id });
    assert!(emptied.entries.is_empty());
    assert_eq!(
        core.execute(Command::DeleteLogEntry { id: entry.id }),
        Err(CoreError::UnknownLogEntry { id: entry.id })
    );
}

/// LOG-001: Ein simulierter Flug steht im Logbuch, damit sich die Funktion
/// am Boden zeigen lässt, ist aber als simuliert gekennzeichnet und zählt
/// in keiner Summe. Wer nur rollt, hat keinen Flug gemacht.
#[test]
fn log_001_simulated_flights_do_not_count() {
    let mut core = core();
    let _ = core.display(clock(0.0));
    core.execute(Command::SimulateFlight {
        time: Duration::ZERO,
    })
    .unwrap();
    // Zwei Platzrunden in Schönhagen mit Touch-and-go.
    let mut second = 0.0;
    loop {
        second += 1.0;
        core.execute(Command::AdvanceSimulation {
            time: Duration::from_secs_f64(second),
        })
        .unwrap();
        let state = core.display(clock(second / 60.0));
        let landed = state.phase.flight.is_some_and(|flight| {
            flight.times.landings > 0 && !flight.times.airborne && flight.on_block.is_some()
        });
        if landed {
            break;
        }
        assert!(second < 3600.0, "die Platzrunden enden nicht");
    }
    core.execute(Command::SetPhase {
        phase: Phase::Debrief,
        confirmed: true,
        clock: clock(second / 60.0),
    })
    .unwrap();
    let view = logbook(&mut core, Command::ListLogbook);
    assert_eq!(view.entries.len(), 1);
    let entry = &view.entries[0];
    assert!(entry.simulated);
    assert!(entry.landings >= 1);
    assert!(entry.flight_time > minutes(3), "{:?}", entry.flight_time);
    assert_eq!(entry.from.as_deref(), Some("EDAZ"));
    assert_eq!(entry.to.as_deref(), Some("EDAZ"));
    assert_eq!(view.totals.flights, 0);
    assert_eq!(view.totals.flight_time, Duration::ZERO);
    let csv = match core.execute(Command::ExportLogbook).unwrap() {
        Outcome::Export(csv) => csv,
        other => panic!("{other:?}"),
    };
    assert_eq!(csv.lines().count(), 1);

    // Nur rollen: kein Eintrag.
    let mut taxi = self::core();
    let _ = taxi.display(clock(0.0));
    let mut position = airport("EDAZ");
    let east = TrueCourse::from_degrees(90.0).unwrap();
    for second in 1..=60 {
        position = ofd_geo::direct(position, east, Distance::from_m(7.0).unwrap()).unwrap();
        taxi.execute(Command::ReportPosition(PositionFix {
            position,
            gnss_altitude: None,
            track: Some(east),
            ground_speed: Some(Speed::from_kt(14.0).unwrap()),
            horizontal_accuracy: Distance::from_m(5.0).unwrap(),
            time: Duration::from_secs(second),
        }))
        .unwrap();
    }
    taxi.execute(Command::SetPhase {
        phase: Phase::Debrief,
        confirmed: true,
        clock: clock(1.0),
    })
    .unwrap();
    assert!(logbook(&mut taxi, Command::ListLogbook).entries.is_empty());
}
