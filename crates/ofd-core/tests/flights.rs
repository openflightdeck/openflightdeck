//! Nachweise für M7c in `docs/parity.md`, soweit sie im Kern liegen:
//! ACFT-001 und ACFT-003 bis ACFT-005 (Flugzeugprofil), PLN-006 (der Flug),
//! PLN-007 (Tageslicht), PLN-008 (Frequenzen in Flugreihenfolge), PLN-009
//! (Zeile zeigt Ort auf der Karte), FUEL-001 und FUEL-002 (Kraftstoff),
//! BRF-001 (Bereit zum Flug) und PHASE-010 (Zielplatz in der Zeile „Nächste
//! Zone“).
//!
//! Lufträume, Flugplätze, Funkfeuer und Meldepunkte sind der echte Export
//! von openAIP für DE vom 28.11.2026 aus `fixtures/openaip/` (CC BY-NC 4.0).
//! Die Zahlen der Flugzeuge sind erfunden; sie stehen für kein Muster.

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
use ofd_core::flights::LEGACY_AIRCRAFT_NAME;
use ofd_core::{
    AircraftId, Briefing, BriefingState, BriefingTarget, BriefingTopic, Clock, Command, Core,
    CoreError, DataStatus, FlightId, FlightList, FlightSetup, FocusTarget, FrequencyRole, FuelGap,
    FuelState, Hangar, Highlight, InspectMap, LegacyPlanning, MapFocus, NavlogState, NextZone,
    Outcome, PackageKind, Phase, RouteEdit, RouteStatus, WaypointRef,
};
use ofd_flight::{
    AircraftError, AircraftKind, AircraftProfile, FuelError, FuelFlow, FuelVerdict, FuelVolume,
    PositionFix, SpeedUnit, Wind,
};
use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, FrequencyKind, Manifest, NavData, NavStore, PackageSource, Source,
    TerrainBuilder, TerrainTile, UtcTime, openaip, public_key, sign_package,
};
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};
use serde_json::Value;

/// Sekunden seit 1970 am 29.11.2026 um 10:33:52 UTC.
const UNIX_2026_11_29: f64 = 1_795_948_432.0;
/// Geheimer Testschlüssel; schützt nichts.
const TEST_KEY: [u8; 32] = [5; 32];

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

/// Der Bestand für DE ohne Hindernisse.
fn germany() -> &'static NavData {
    static DATA: OnceLock<NavData> = OnceLock::new();
    DATA.get_or_init(|| NavData {
        airspaces: openaip::airspaces(&export("asp"), as_of()).unwrap().records,
        airports: openaip::airports(&export("apt"), as_of()).unwrap().records,
        navaids: openaip::navaids(&export("nav"), as_of()).unwrap().records,
        reporting_points: openaip::reporting_points(&export("rpp"), as_of())
            .unwrap()
            .records,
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

fn minutes(value: u64) -> Duration {
    Duration::from_secs(value * 60)
}

fn utc(text: &str) -> UtcTime {
    UtcTime::parse(text).unwrap()
}

/// Ein erfundenes Flugzeug: 110 kt, 28 l/h, 150 l ausfliegbar, 45 min
/// Reserve.
fn tourer() -> AircraftProfile {
    AircraftProfile {
        name: "Reiseflugzeug".to_owned(),
        registration: Some("D-ETST".to_owned()),
        kind: Some(AircraftKind::Aeroplane),
        cruise_speed: Some(kt(110.0)),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(28.0).unwrap()),
        usable_fuel: Some(liters(150.0)),
        reserve: minutes(45),
        speed_unit: SpeedUnit::Knots,
        ..AircraftProfile::named("")
    }
}

/// Ein zweites, langsameres mit km/h auf dem Fahrtmesser: 160 km/h, 15 l/h,
/// 70 l ausfliegbar.
fn microlight() -> AircraftProfile {
    AircraftProfile {
        name: "UL".to_owned(),
        registration: None,
        kind: Some(AircraftKind::Microlight),
        cruise_speed: Some(Speed::from_kmh(160.0).unwrap()),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(15.0).unwrap()),
        usable_fuel: Some(liters(70.0)),
        reserve: minutes(30),
        speed_unit: SpeedUnit::KilometersPerHour,
        ..AircraftProfile::named("")
    }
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

fn flights(core: &mut Core) -> FlightList {
    match core.execute(Command::ListFlights).unwrap() {
        Outcome::Flights(list) => list,
        other => panic!("{other:?}"),
    }
}

fn names(status: &RouteStatus) -> Vec<String> {
    status
        .waypoints
        .iter()
        .map(|waypoint| waypoint.name.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// ACFT-001 Flugzeugprofil
// ---------------------------------------------------------------------------

/// ACFT-001: Anlegen, ändern, duplizieren und löschen sind Commands; jedes
/// Profil nennt, wann es zuletzt geändert wurde.
#[test]
fn acft_001_aircraft_are_created_changed_duplicated_and_deleted() {
    let mut core = core();
    let empty = hangar(&mut core, Command::ListAircraft).unwrap();
    assert!(empty.aircraft.is_empty());
    assert_eq!((empty.changed, empty.selected), (None, None));

    let first = create(&mut core, tourer());
    let second = hangar(
        &mut core,
        Command::CreateAircraft {
            profile: microlight(),
            clock: clock(60.0),
        },
    )
    .unwrap();
    assert_eq!(second.aircraft.len(), 2);
    let ul = second.changed.unwrap();
    assert_ne!(first, ul);
    assert_eq!(second.aircraft[0].profile, tourer());
    assert_eq!(second.aircraft[0].modified, utc("2026-11-29T10:33:52Z"));
    assert_eq!(second.aircraft[1].modified, utc("2026-11-29T10:34:52Z"));

    // Ändern: die neuen Angaben und ein neuer Zeitpunkt.
    let mut faster = tourer();
    faster.cruise_speed = Some(kt(120.0));
    let changed = hangar(
        &mut core,
        Command::UpdateAircraft {
            id: first,
            profile: faster.clone(),
            clock: clock(3600.0),
        },
    )
    .unwrap();
    assert_eq!(changed.changed, Some(first));
    assert_eq!(changed.aircraft[0].profile, faster);
    assert_eq!(changed.aircraft[0].modified, utc("2026-11-29T11:33:52Z"));
    // Dieselben Angaben noch einmal sind keine Änderung.
    let same = hangar(
        &mut core,
        Command::UpdateAircraft {
            id: first,
            profile: faster.clone(),
            clock: clock(7200.0),
        },
    )
    .unwrap();
    assert_eq!(same.aircraft[0].modified, utc("2026-11-29T11:33:52Z"));

    // Duplizieren: dieselben Zahlen, eigener Name, kein Kennzeichen.
    let copied = hangar(
        &mut core,
        Command::DuplicateAircraft {
            id: first,
            clock: clock(7300.0),
        },
    )
    .unwrap();
    let copy = copied.changed.unwrap();
    assert_eq!(copied.aircraft.len(), 3);
    let copy_profile = &copied.aircraft[2].profile;
    assert_eq!(copy_profile.name, "Reiseflugzeug (Kopie)");
    assert_eq!(copy_profile.registration, None);
    assert_eq!(copy_profile.cruise_speed, faster.cruise_speed);
    assert_eq!(copy_profile.usable_fuel, faster.usable_fuel);
    assert!(copy != first && copy != ul);

    // Löschen; die Kennung wird nicht neu vergeben.
    let left = hangar(&mut core, Command::DeleteAircraft { id: ul }).unwrap();
    assert_eq!(
        left.aircraft.iter().map(|a| a.id).collect::<Vec<_>>(),
        [first, copy]
    );
    let again = create(&mut core, microlight());
    assert!(again != ul && again != copy);

    // Was es nicht gibt, lässt sich nicht ändern, kopieren, löschen, wählen.
    let gone = CoreError::UnknownAircraft { id: ul };
    assert_eq!(
        hangar(&mut core, Command::DeleteAircraft { id: ul }),
        Err(gone.clone())
    );
    assert_eq!(
        hangar(
            &mut core,
            Command::UpdateAircraft {
                id: ul,
                profile: microlight(),
                clock: clock(0.0)
            }
        ),
        Err(gone.clone())
    );
    assert_eq!(
        hangar(
            &mut core,
            Command::DuplicateAircraft {
                id: ul,
                clock: clock(0.0)
            }
        ),
        Err(gone.clone())
    );
    assert_eq!(
        route(
            &mut core,
            Command::SetFlightAircraft {
                aircraft: Some(ul),
                clock: clock(0.0)
            }
        ),
        Err(gone)
    );
}

/// ACFT-001: Unbrauchbare Werte werden mit Grund abgelehnt, beim Anlegen
/// wie beim Ändern, und ändern nichts.
#[test]
fn acft_001_unusable_values_change_nothing() {
    let mut core = core();
    let id = create(&mut core, tourer());
    let mut nameless = tourer();
    nameless.name = "  ".to_owned();
    let mut too_fast = tourer();
    too_fast.cruise_speed = Some(kt(900.0));
    for (profile, expected) in [
        (nameless, AircraftError::NameMissing),
        (too_fast, AircraftError::CruiseSpeed),
    ] {
        let err = CoreError::Aircraft(expected);
        assert_eq!(
            hangar(
                &mut core,
                Command::CreateAircraft {
                    profile: profile.clone(),
                    clock: clock(0.0)
                }
            ),
            Err(err.clone())
        );
        assert_eq!(
            hangar(
                &mut core,
                Command::UpdateAircraft {
                    id,
                    profile,
                    clock: clock(0.0)
                }
            ),
            Err(err.clone())
        );
        assert!(!err.to_string().is_empty());
    }
    let unchanged = hangar(&mut core, Command::ListAircraft).unwrap();
    assert_eq!(unchanged.aircraft.len(), 1);
    assert_eq!(unchanged.aircraft[0].profile, tourer());
}

/// ACFT-001, PLN-006: Flugzeuge und Flüge überstehen einen Neustart. Der
/// gesicherte Stand ergibt in einem neuen Kern dieselben Flugzeuge, dieselben
/// Flüge und denselben offenen Flug mit derselben Route und demselben
/// Navlog.
#[test]
fn acft_001_aircraft_and_flights_survive_a_restart() {
    let mut core = core();
    let plane = create(&mut core, tourer());
    create(&mut core, microlight());
    choose(&mut core, Some(plane));
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let setup = [
        Command::SetPlannedAltitude(Some(AltitudeAmsl::from_ft(3500.0).unwrap())),
        Command::SetDeparture {
            time: Some(utc("2026-12-05T09:30:00Z")),
            clock: clock(0.0),
        },
        Command::SetFuelOnBoard {
            fuel: Some(liters(90.0)),
            clock: clock(0.0),
        },
        Command::SetFlightReserve {
            reserve: Some(minutes(60)),
            clock: clock(0.0),
        },
        Command::SetWind {
            wind: Some(Wind {
                from: TrueCourse::from_degrees(240.0).unwrap(),
                speed: kt(15.0),
            }),
            clock: clock(0.0),
        },
    ];
    for command in setup {
        core.execute(command).unwrap();
    }
    // Ein zweiter Flug, damit es eine Liste gibt; der erste bleibt offen.
    route(&mut core, Command::NewFlight { clock: clock(10.0) }).unwrap();
    append(&mut core, "EDDP");
    let first = flights(&mut core).flights[1].id;
    let before = route(
        &mut core,
        Command::OpenFlight {
            id: first,
            clock: clock(20.0),
        },
    )
    .unwrap();
    let saved = core.flights_snapshot().unwrap();

    let mut restarted = self::core();
    let after = route(
        &mut restarted,
        Command::RestoreFlights {
            snapshot: saved.clone(),
            clock: clock(0.0),
        },
    )
    .unwrap();
    assert_eq!(after, before);
    assert_eq!(names(&after), ["EDAZ", "EDDC"]);
    assert!(after.plan.as_ref().unwrap().navlog.computed().is_some());
    assert_eq!(restarted.flight_status(), core.flight_status());
    assert_eq!(
        hangar(&mut restarted, Command::ListAircraft).unwrap(),
        hangar(&mut core, Command::ListAircraft).unwrap()
    );
    assert_eq!(flights(&mut restarted), flights(&mut core));
    // Derselbe Stand kommt wieder heraus.
    assert_eq!(restarted.flights_snapshot().unwrap(), saved);

    // Ein unlesbarer Stand wird ganz abgelehnt und ändert nichts.
    for broken in [
        "",
        "{}",
        "{\"format\":99}",
        &saved.replace("\"kt\"", "\"mph\""),
    ] {
        let result = restarted.execute(Command::RestoreFlights {
            snapshot: broken.to_owned(),
            clock: clock(0.0),
        });
        assert!(
            matches!(result, Err(CoreError::Snapshot { .. })),
            "{broken}: {result:?}"
        );
    }
    assert_eq!(restarted.flights_snapshot().unwrap(), saved);
}

// ---------------------------------------------------------------------------
// ACFT-003 Flugzeug wählen
// ---------------------------------------------------------------------------

/// ACFT-003: Ohne Flugzeug gibt es Route und Lufträume, aber kein Navlog
/// und keinen erfundenen Wert. Ein Flugzeug ohne Reisegeschwindigkeit
/// ergibt auch keines. Mit Flugzeug rechnet das Navlog mit dessen Werten,
/// und ein Wechsel rechnet Navlog und Kraftstoff neu. (Dass dieselben
/// Zahlen dasselbe liefern wie FLT-001, zeigt der Test
/// `flt_001_navlog_matches_independent_calculation`: Er gibt seine Zahlen
/// seit M7c über ein Flugzeug ein.)
#[test]
fn acft_003_navlog_comes_from_the_chosen_aircraft() {
    let mut core = core();
    append(&mut core, "EDAZ");
    let bare = append(&mut core, "EDDC");
    let plan = bare.plan.unwrap();
    assert_eq!(plan.navlog, NavlogState::NotRequested);
    assert_eq!(plan.fuel, FuelState::NotAssessed(FuelGap::NoNavlog));
    assert!(!plan.airspaces.is_empty());
    let none = core.flight_status();
    assert_eq!((none.aircraft, none.reserve), (None, None));
    assert_eq!(none.speed_unit, SpeedUnit::Knots);

    let nameplate = create(&mut core, AircraftProfile::named("Nur ein Name"));
    let status = choose(&mut core, Some(nameplate));
    assert_eq!(status.plan.unwrap().navlog, NavlogState::NotRequested);

    let plane = create(&mut core, tourer());
    let ul = create(&mut core, microlight());
    let with_plane = choose(&mut core, Some(plane)).plan.unwrap();
    let navlog = with_plane.navlog.computed().unwrap();
    assert_eq!(navlog.performance.true_airspeed, kt(110.0));
    assert_eq!(navlog.performance.fuel_flow, tourer().fuel_flow);
    assert_eq!(navlog.performance.reserve, minutes(45));
    assert!((navlog.legs[0].ground_speed.as_kt() - 110.0).abs() < 1e-9);
    let fuel = with_plane.fuel.assessed().unwrap();
    assert!(fuel.assumed_full);
    assert_eq!(fuel.on_board, liters(150.0));
    assert_eq!(core.flight_status().aircraft.unwrap().id, plane);
    // Route und Lufträume ändert das Flugzeug nicht.
    assert_eq!(with_plane.route, plan.route);
    assert_eq!(with_plane.airspaces, plan.airspaces);

    // Wechsel: Navlog und Kraftstoff stehen sofort neu da.
    let with_ul = choose(&mut core, Some(ul)).plan.unwrap();
    let slower = with_ul.navlog.computed().unwrap();
    assert!((slower.performance.true_airspeed.as_kmh() - 160.0).abs() < 1e-9);
    assert!(slower.total_time > navlog.total_time);
    assert_eq!(with_ul.fuel.assessed().unwrap().on_board, liters(70.0));
    assert_eq!(
        core.flight_status().speed_unit,
        SpeedUnit::KilometersPerHour
    );

    // Ändert sich das gewählte Flugzeug, rechnet die Route neu.
    let mut tuned = microlight();
    tuned.cruise_speed = Some(Speed::from_kmh(200.0).unwrap());
    core.execute(Command::UpdateAircraft {
        id: ul,
        profile: tuned,
        clock: clock(5.0),
    })
    .unwrap();
    let retuned = core.route().unwrap().navlog.computed().unwrap().clone();
    assert!((retuned.performance.true_airspeed.as_kmh() - 200.0).abs() < 1e-9);
    assert!(retuned.total_time < slower.total_time);

    // Wird es gelöscht, hat der Flug kein Flugzeug und kein Navlog mehr.
    core.execute(Command::DeleteAircraft { id: ul }).unwrap();
    assert_eq!(core.route().unwrap().navlog, NavlogState::NotRequested);
    assert_eq!(core.flight_status().aircraft, None);
    // Abwählen geht auch ausdrücklich.
    choose(&mut core, Some(plane));
    assert_eq!(
        choose(&mut core, None).plan.unwrap().navlog,
        NavlogState::NotRequested
    );
}

/// ACFT-003: Ein neuer Flug nimmt das zuletzt gewählte Flugzeug, auch nach
/// einem Neustart.
#[test]
fn acft_003_new_flight_takes_the_last_used_aircraft() {
    let mut core = core();
    let plane = create(&mut core, tourer());
    let ul = create(&mut core, microlight());
    // Angelegt ist noch nicht gewählt.
    route(&mut core, Command::NewFlight { clock: clock(1.0) }).unwrap();
    assert_eq!(core.flight_status().setup.aircraft, None);

    choose(&mut core, Some(ul));
    route(&mut core, Command::NewFlight { clock: clock(2.0) }).unwrap();
    assert_eq!(core.flight_status().setup.aircraft, Some(ul));
    choose(&mut core, Some(plane));
    route(&mut core, Command::NewFlight { clock: clock(3.0) }).unwrap();
    assert_eq!(core.flight_status().setup.aircraft, Some(plane));

    let saved = core.flights_snapshot().unwrap();
    let mut restarted = self::core();
    restarted
        .execute(Command::RestoreFlights {
            snapshot: saved,
            clock: clock(0.0),
        })
        .unwrap();
    route(&mut restarted, Command::NewFlight { clock: clock(4.0) }).unwrap();
    assert_eq!(restarted.flight_status().setup.aircraft, Some(plane));

    // Ist das zuletzt gewählte gelöscht, beginnt ein neuer Flug ohne.
    restarted
        .execute(Command::DeleteAircraft { id: plane })
        .unwrap();
    route(&mut restarted, Command::NewFlight { clock: clock(5.0) }).unwrap();
    assert_eq!(restarted.flight_status().setup.aircraft, None);
}

// ---------------------------------------------------------------------------
// ACFT-004 Bisherige Eingaben bleiben
// ---------------------------------------------------------------------------

/// ACFT-004, PLN-006: Was vor M7c fürs Navlog gesichert war, wird zu einem
/// Flugzeug und zum ersten Flug. Das Navlog ist danach dasselbe wie vorher;
/// ergänzt wird nichts.
#[test]
fn acft_004_legacy_inputs_become_the_first_aircraft_and_flight() {
    // Die Route, wie die App sie vor M7c gesichert hat.
    let mut old = core();
    append(&mut old, "EDAZ");
    append(&mut old, "EDDC");
    let old_route = old.route_snapshot().unwrap();

    let wind = Wind {
        from: TrueCourse::from_degrees(240.0).unwrap(),
        speed: kt(15.0),
    };
    let legacy = LegacyPlanning {
        true_airspeed: Some(kt(105.0)),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(22.0).unwrap()),
        reserve: minutes(45),
        wind: Some(wind),
        altitude: Some(AltitudeAmsl::from_ft(3000.0).unwrap()),
        route: Some(old_route.clone()),
    };
    let mut core = core();
    let status = route(
        &mut core,
        Command::AdoptLegacyPlanning {
            legacy: legacy.clone(),
            clock: clock(0.0),
        },
    )
    .unwrap();
    assert_eq!(names(&status), ["EDAZ", "EDDC"]);
    let plan = status.plan.unwrap();
    let navlog = plan.navlog.computed().unwrap();
    assert_eq!(navlog.performance.true_airspeed, kt(105.0));
    assert_eq!(navlog.performance.fuel_flow, legacy.fuel_flow);
    assert_eq!(navlog.performance.reserve, minutes(45));
    assert_eq!(navlog.wind, Some(wind));
    assert_eq!(plan.cruise, legacy.altitude);

    let flight = core.flight_status();
    let aircraft = flight.aircraft.unwrap();
    assert_eq!(aircraft.profile.name, LEGACY_AIRCRAFT_NAME);
    assert_eq!(aircraft.modified, utc("2026-11-29T10:33:52Z"));
    // Nichts ergänzt: Tankinhalt, Art und Kennzeichen waren nie eingegeben.
    assert_eq!(aircraft.profile.usable_fuel, None);
    assert_eq!(aircraft.profile.kind, None);
    assert_eq!(aircraft.profile.registration, None);
    assert_eq!(aircraft.profile.speed_unit, SpeedUnit::Knots);
    assert_eq!(
        flight.setup,
        FlightSetup {
            aircraft: Some(aircraft.id),
            altitude: legacy.altitude,
            wind: Some(wind),
            ..FlightSetup::default()
        }
    );
    // Ohne Tankinhalt und ohne Angabe gibt es kein Urteil zum Kraftstoff.
    assert_eq!(plan.fuel, FuelState::NotAssessed(FuelGap::NoAmount));
    let list = flights(&mut core);
    assert_eq!(list.flights.len(), 1);
    assert_eq!(list.flights[0].title, "EDAZ → EDDC");
    // Ein neuer Flug nimmt dieses Flugzeug.
    route(&mut core, Command::NewFlight { clock: clock(1.0) }).unwrap();
    assert_eq!(core.flight_status().setup.aircraft, Some(aircraft.id));

    // Ein zweites Mal wirkt es nicht: Es ist schon etwas angelegt.
    assert_eq!(
        core.execute(Command::AdoptLegacyPlanning {
            legacy,
            clock: clock(2.0)
        }),
        Ok(Outcome::Ignored)
    );
    assert_eq!(
        hangar(&mut core, Command::ListAircraft)
            .unwrap()
            .aircraft
            .len(),
        1
    );
}

/// ACFT-004: War vorher nur ein Teil eingegeben, entsteht auch nur dieser
/// Teil. Ohne Reisegeschwindigkeit gab es vorher kein Navlog und gibt es
/// danach keines; der Verbrauch geht trotzdem nicht verloren. War gar
/// nichts eingegeben, entsteht kein Flugzeug.
#[test]
fn acft_004_nothing_is_added_that_was_not_entered() {
    let mut partial = core();
    append(&mut partial, "EDAZ");
    append(&mut partial, "EDDC");
    let route_text = partial.route_snapshot().unwrap();

    let mut core = core();
    let only_fuel = LegacyPlanning {
        fuel_flow: Some(FuelFlow::from_liters_per_hour(22.0).unwrap()),
        reserve: minutes(30),
        route: Some(route_text.clone()),
        ..LegacyPlanning::default()
    };
    let status = route(
        &mut core,
        Command::AdoptLegacyPlanning {
            legacy: only_fuel,
            clock: clock(0.0),
        },
    )
    .unwrap();
    assert_eq!(status.plan.unwrap().navlog, NavlogState::NotRequested);
    let aircraft = core.flight_status().aircraft.unwrap();
    assert_eq!(aircraft.profile.cruise_speed, None);
    assert_eq!(
        aircraft.profile.fuel_flow,
        Some(FuelFlow::from_liters_per_hour(22.0).unwrap())
    );

    // Nur eine Route und die Vorgabe der Reserve: kein Flugzeug.
    let mut core = self::core();
    let only_route = LegacyPlanning {
        reserve: minutes(30),
        route: Some(route_text),
        ..LegacyPlanning::default()
    };
    let status = route(
        &mut core,
        Command::AdoptLegacyPlanning {
            legacy: only_route,
            clock: clock(0.0),
        },
    )
    .unwrap();
    assert_eq!(names(&status), ["EDAZ", "EDDC"]);
    assert!(
        hangar(&mut core, Command::ListAircraft)
            .unwrap()
            .aircraft
            .is_empty()
    );
    assert_eq!(core.flight_status().setup, FlightSetup::default());

    // Eine eigene Reserve war eine Eingabe und bleibt.
    let mut core = self::core();
    core.execute(Command::AdoptLegacyPlanning {
        legacy: LegacyPlanning {
            reserve: minutes(60),
            ..LegacyPlanning::default()
        },
        clock: clock(0.0),
    })
    .unwrap();
    assert_eq!(
        core.flight_status().aircraft.unwrap().profile.reserve,
        minutes(60)
    );
}

/// PLN-006: Fehlen beim Start die Navigationsdaten, wartet die Route des
/// offenen Flugs und geht beim Sichern nicht verloren.
#[test]
fn pln_006_route_waits_for_navdata() {
    let mut with_data = core();
    let plane = create(&mut with_data, tourer());
    choose(&mut with_data, Some(plane));
    append(&mut with_data, "EDAZ");
    append(&mut with_data, "EDDC");
    let saved = with_data.flights_snapshot().unwrap();

    // Ein Kern über einer leeren Paketablage: keine Daten.
    let empty = std::env::temp_dir().join(format!("ofd-flights-{}", std::process::id()));
    std::fs::create_dir_all(&empty).unwrap();
    let mut without = Core::start(&empty).unwrap();
    let status = route(
        &mut without,
        Command::RestoreFlights {
            snapshot: saved.clone(),
            clock: clock(0.0),
        },
    )
    .unwrap();
    assert!(status.waypoints.is_empty());
    assert_eq!(without.flight_status().aircraft.unwrap().id, plane);
    // Die Route steht weiter im gesicherten Stand.
    assert_eq!(without.flights_snapshot().unwrap(), saved);
    assert_eq!(flights(&mut without).flights[0].title, "EDAZ → EDDC");
    std::fs::remove_dir_all(&empty).unwrap();
}

// ---------------------------------------------------------------------------
// ACFT-005 Einheit folgt dem Flugzeug
// ---------------------------------------------------------------------------

/// ACFT-005: Dieselbe Geschwindigkeit einmal in Knoten und einmal in km/h
/// eingegeben ergibt dasselbe Navlog; nur die Einheit der Anzeige ist eine
/// andere.
#[test]
fn acft_005_unit_follows_the_aircraft_and_leaves_the_navlog_alone() {
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let mut in_knots = tourer();
    in_knots.cruise_speed = Some(kt(100.0));
    let mut in_kmh = in_knots.clone();
    in_kmh.name = "Dasselbe in km/h".to_owned();
    in_kmh.speed_unit = SpeedUnit::KilometersPerHour;
    in_kmh.cruise_speed = Some(SpeedUnit::KilometersPerHour.speed(185.2).unwrap());
    let knots = create(&mut core, in_knots);
    let kmh = create(&mut core, in_kmh);

    let plan_knots = choose(&mut core, Some(knots)).plan.unwrap();
    assert_eq!(core.flight_status().speed_unit, SpeedUnit::Knots);
    let plan_kmh = choose(&mut core, Some(kmh)).plan.unwrap();
    let unit = core.flight_status().speed_unit;
    assert_eq!(unit, SpeedUnit::KilometersPerHour);

    let (a, b) = (
        plan_knots.navlog.computed().unwrap(),
        plan_kmh.navlog.computed().unwrap(),
    );
    assert_eq!(a.legs.len(), b.legs.len());
    for (x, y) in a.legs.iter().zip(&b.legs) {
        assert!((x.time.as_secs_f64() - y.time.as_secs_f64()).abs() < 1e-6);
        assert!((x.ground_speed.as_mps() - y.ground_speed.as_mps()).abs() < 1e-9);
        assert_eq!(x.true_heading, y.true_heading);
    }
    assert!((a.trip_fuel.unwrap().as_liters() - b.trip_fuel.unwrap().as_liters()).abs() < 1e-9);
    // Die Anzeige nennt 185 km/h mit Einheit.
    assert_eq!(unit.text(b.legs[0].ground_speed), "185 km/h");
    assert_eq!(SpeedUnit::Knots.text(a.legs[0].ground_speed), "100 kt");
}

// ---------------------------------------------------------------------------
// PLN-006 Der Flug
// ---------------------------------------------------------------------------

/// PLN-006: Ein Flug hält Flugzeug, Route, Höhe, Abflugzeit und Kraftstoff
/// an Bord. Anlegen, öffnen, duplizieren, umkehren und löschen sind
/// Commands; jeder Flug behält, was zu ihm gehört.
#[test]
fn pln_006_flights_are_created_opened_copied_reversed_and_deleted() {
    let mut core = core();
    let plane = create(&mut core, tourer());
    let ul = create(&mut core, microlight());

    // Der Kern beginnt mit einem leeren Flug.
    let start = flights(&mut core);
    assert_eq!(start.flights.len(), 1);
    assert_eq!(start.flights[0].title, "Ohne Route");
    assert!(start.flights[0].current);
    let first = start.current;

    choose(&mut core, Some(plane));
    append(&mut core, "EDAZ");
    append(&mut core, "EDAH");
    append(&mut core, "EDDC");
    core.execute(Command::SetPlannedAltitude(Some(
        AltitudeAmsl::from_ft(3500.0).unwrap(),
    )))
    .unwrap();
    let departure = utc("2026-12-05T09:30:00Z");
    core.execute(Command::SetDeparture {
        time: Some(departure),
        clock: clock(1.0),
    })
    .unwrap();
    core.execute(Command::SetFuelOnBoard {
        fuel: Some(liters(100.0)),
        clock: clock(1.0),
    })
    .unwrap();
    core.execute(Command::SetFlightReserve {
        reserve: Some(minutes(60)),
        clock: clock(1.0),
    })
    .unwrap();
    let first_setup = core.flight_status().setup;
    assert_eq!(first_setup.departure, Some(departure));
    assert_eq!(core.flight_status().reserve, Some(minutes(60)));

    // Ein zweiter Flug mit dem anderen Flugzeug.
    let fresh = route(&mut core, Command::NewFlight { clock: clock(10.0) }).unwrap();
    assert!(fresh.waypoints.is_empty());
    let second = core.flight_status().id;
    assert_ne!(second, first);
    assert_eq!(
        core.flight_status().setup,
        FlightSetup {
            aircraft: Some(plane),
            ..FlightSetup::default()
        }
    );
    choose(&mut core, Some(ul));
    append(&mut core, "EDDP");
    append(&mut core, "EDDE");
    // Die Uhr der App läuft weiter; der zuletzt geänderte Flug steht vorn.
    let _ = core.display(clock(15.0));

    let list = flights(&mut core);
    assert_eq!(list.current, second);
    assert_eq!(
        list.flights
            .iter()
            .map(|flight| (flight.id, flight.title.as_str(), flight.waypoints))
            .collect::<Vec<_>>(),
        [(second, "EDDP → EDDE", 2), (first, "EDAZ → EDDC", 3)]
    );
    assert_eq!(list.flights[0].aircraft.as_deref(), Some("UL"));
    assert_eq!(
        list.flights[1].aircraft.as_deref(),
        Some("Reiseflugzeug (D-ETST)")
    );
    assert_eq!(list.flights[1].setup, first_setup);

    // Öffnen bringt Route und Angaben des ersten Flugs zurück.
    let opened = route(
        &mut core,
        Command::OpenFlight {
            id: first,
            clock: clock(20.0),
        },
    )
    .unwrap();
    assert_eq!(names(&opened), ["EDAZ", "EDAH", "EDDC"]);
    assert_eq!(core.flight_status().setup, first_setup);
    let navlog = opened.plan.as_ref().unwrap().navlog.computed().unwrap();
    assert_eq!(navlog.performance.reserve, minutes(60));
    assert_eq!(navlog.performance.true_airspeed, kt(110.0));
    assert_eq!(
        opened.plan.unwrap().fuel.assessed().unwrap().on_board,
        liters(100.0)
    );

    // „Noch einmal fliegen“: Flugzeug, Route, Höhe und Reserve kommen mit;
    // Abflugzeit und Kraftstoff an Bord gehören zum Tag.
    let again = route(
        &mut core,
        Command::DuplicateFlight {
            id: first,
            clock: clock(30.0),
        },
    )
    .unwrap();
    assert_eq!(names(&again), ["EDAZ", "EDAH", "EDDC"]);
    let third = core.flight_status().id;
    assert!(third != first && third != second);
    assert_eq!(
        core.flight_status().setup,
        FlightSetup {
            aircraft: Some(plane),
            altitude: first_setup.altitude,
            reserve: Some(minutes(60)),
            ..FlightSetup::default()
        }
    );

    // „Rückflug“: dieselbe Route in umgekehrter Richtung.
    let back = route(
        &mut core,
        Command::ReturnFlight {
            id: first,
            clock: clock(40.0),
        },
    )
    .unwrap();
    assert_eq!(names(&back), ["EDDC", "EDAH", "EDAZ"]);
    let fourth = core.flight_status().id;
    assert_eq!(core.flight_status().setup.aircraft, Some(plane));
    assert_eq!(core.flight_status().setup.departure, None);
    // Der Hinflug ist unverändert.
    let list = flights(&mut core);
    assert_eq!(list.flights.len(), 4);
    assert_eq!(list.flights[0].id, fourth);
    assert_eq!(list.flights[0].title, "EDDC → EDAZ");
    let outbound = list
        .flights
        .iter()
        .find(|flight| flight.id == first)
        .unwrap();
    assert_eq!(
        (outbound.title.as_str(), outbound.setup),
        ("EDAZ → EDDC", first_setup)
    );

    // Löschen eines anderen Flugs lässt den offenen stehen.
    route(
        &mut core,
        Command::DeleteFlight {
            id: second,
            clock: clock(50.0),
        },
    )
    .unwrap();
    assert_eq!(core.flight_status().id, fourth);
    // Löschen des offenen öffnet den zuletzt geänderten anderen.
    let after = route(
        &mut core,
        Command::DeleteFlight {
            id: fourth,
            clock: clock(60.0),
        },
    )
    .unwrap();
    assert_eq!(core.flight_status().id, third);
    assert_eq!(names(&after), ["EDAZ", "EDAH", "EDDC"]);
    // Ist der letzte gelöscht, beginnt ein neuer, leerer Flug.
    for id in [third, first] {
        route(
            &mut core,
            Command::DeleteFlight {
                id,
                clock: clock(70.0),
            },
        )
        .unwrap();
    }
    let list = flights(&mut core);
    assert_eq!(list.flights.len(), 1);
    assert_eq!(list.flights[0].title, "Ohne Route");
    assert!(core.route_status().waypoints.is_empty());
    // Zuletzt gewählt wurde das UL, für den zweiten Flug.
    assert_eq!(core.flight_status().setup.aircraft, Some(ul));

    let unknown = CoreError::UnknownFlight { id: FlightId(999) };
    for command in [
        Command::OpenFlight {
            id: FlightId(999),
            clock: clock(0.0),
        },
        Command::DuplicateFlight {
            id: FlightId(999),
            clock: clock(0.0),
        },
        Command::ReturnFlight {
            id: FlightId(999),
            clock: clock(0.0),
        },
        Command::DeleteFlight {
            id: FlightId(999),
            clock: clock(0.0),
        },
    ] {
        assert_eq!(core.execute(command), Err(unknown.clone()));
    }
}

/// PLN-006: Die Abflugzeit bestimmt den Tag, für den geplant wird: Die
/// Missweisung im Navlog gilt für ihr Datum.
#[test]
fn pln_006_departure_sets_the_date_of_the_plan() {
    let mut core = core();
    let plane = create(&mut core, tourer());
    choose(&mut core, Some(plane));
    append(&mut core, "EDAZ");
    let today = append(&mut core, "EDDC").plan.unwrap();
    let later = route(
        &mut core,
        Command::SetDeparture {
            time: Some(utc("2029-06-01T12:00:00Z")),
            clock: clock(1.0),
        },
    )
    .unwrap()
    .plan
    .unwrap();
    let variation = |plan: &ofd_core::RoutePlan| {
        plan.navlog.computed().unwrap().legs[0]
            .variation
            .unwrap()
            .as_degrees_east()
    };
    // In Deutschland wandert die Missweisung um rund 0,2° im Jahr nach Osten.
    let drift = variation(&later) - variation(&today);
    assert!((0.3..0.8).contains(&drift), "{drift}");
    assert_eq!(
        later.navlog.computed().unwrap().total_time,
        today.navlog.computed().unwrap().total_time
    );
}

/// PLN-006: Der geflogene Flug steht mit seinen Zeiten in der Liste, wenn
/// der Pilot ihn beendet.
#[test]
fn pln_006_flown_flight_keeps_its_times() {
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    core.execute(Command::SetPhase {
        phase: Phase::Fly,
        confirmed: false,
        clock: clock(0.0),
    })
    .unwrap();
    // Rollen und Fliegen ohne Geländepaket: Es entscheidet die
    // Geschwindigkeit. Zehn Minuten mit 100 kt nach Osten, dann Stillstand.
    let mut position = LatLon::new(52.2036, 13.1586).unwrap();
    let east = TrueCourse::from_degrees(90.0).unwrap();
    let mut time = 0.0;
    let _ = core.display(clock(time));
    let mut step = |core: &mut Core, speed_kt: f64, seconds: u32| {
        for _ in 0..seconds {
            time += 1.0;
            position =
                ofd_geo::direct(position, east, kt(speed_kt).distance_in(minutes(1) / 60)).unwrap();
            core.execute(Command::ReportPosition(PositionFix {
                position,
                gnss_altitude: None,
                track: Some(east),
                ground_speed: Some(kt(speed_kt)),
                horizontal_accuracy: Distance::from_m(5.0).unwrap(),
                time: Duration::from_secs_f64(time),
            }))
            .unwrap();
        }
        time
    };
    step(&mut core, 0.0, 5);
    step(&mut core, 15.0, 20);
    step(&mut core, 100.0, 600);
    step(&mut core, 15.0, 20);
    let end = step(&mut core, 0.0, 150);
    assert_eq!(flights(&mut core).flights[0].flown, None);
    core.execute(Command::SetPhase {
        phase: Phase::Debrief,
        confirmed: false,
        clock: clock(end),
    })
    .unwrap();
    let flown = flights(&mut core).flights[0].flown.unwrap();
    assert_eq!(flown.landings, 1);
    assert!(
        (flown.flight_time.as_secs_f64() - 600.0).abs() < 15.0,
        "{flown:?}"
    );
    assert!(flown.block_time > flown.flight_time);
    assert!(flown.ended.is_some());
    assert_eq!(core.flight_status().flown, Some(flown));
    // Und übersteht einen Neustart.
    let saved = core.flights_snapshot().unwrap();
    let mut restarted = self::core();
    restarted
        .execute(Command::RestoreFlights {
            snapshot: saved,
            clock: clock(0.0),
        })
        .unwrap();
    assert_eq!(flights(&mut restarted).flights[0].flown, Some(flown));
}

// ---------------------------------------------------------------------------
// FUEL-001 Urteil zum Kraftstoff
// ---------------------------------------------------------------------------

/// FUEL-001: Der Kern nennt den Rest bei der Landung und an jedem Wegpunkt
/// und genau eines von drei Ergebnissen. Mehr an Bord, als der Tank fasst,
/// wird abgelehnt; ohne Angabe gilt der volle Tank, und das steht da.
#[test]
fn fuel_001_verdict_follows_fuel_on_board() {
    let mut core = core();
    let plane = create(&mut core, tourer());
    choose(&mut core, Some(plane));
    append(&mut core, "EDAZ");
    append(&mut core, "EDAH");
    let status = append(&mut core, "EDDC");
    let plan = status.plan.unwrap();
    let navlog = plan.navlog.computed().unwrap().clone();
    let trip = navlog.trip_fuel.unwrap().as_liters();
    // 45 Minuten Reserve bei 28 l/h sind 21 Liter.
    assert!((navlog.reserve_fuel.unwrap().as_liters() - 21.0).abs() < 1e-9);

    let full = plan.fuel.assessed().unwrap();
    assert!(full.assumed_full);
    assert_eq!(full.verdict, FuelVerdict::Sufficient);
    assert_eq!(full.at_waypoints.len(), 3);
    assert!((full.at_landing.as_liters() - (150.0 - trip)).abs() < 1e-9);

    let set = |core: &mut Core, amount: Option<f64>| {
        route(
            core,
            Command::SetFuelOnBoard {
                fuel: amount.map(liters),
                clock: clock(1.0),
            },
        )
        .map(|status| status.plan.unwrap().fuel)
    };
    let enough = set(&mut core, Some(trip + 30.0)).unwrap();
    let enough = enough.assessed().unwrap();
    assert!(!enough.assumed_full);
    assert_eq!(enough.verdict, FuelVerdict::Sufficient);
    assert!((enough.at_landing.as_liters() - 30.0).abs() < 1e-9);
    assert!((enough.time_at_landing.as_secs_f64() - 30.0 / 28.0 * 3600.0).abs() < 1e-6);

    let tight = set(&mut core, Some(trip + 10.0)).unwrap();
    match tight.assessed().unwrap().verdict {
        FuelVerdict::IntoReserve { taken } => assert!((taken.as_liters() - 11.0).abs() < 1e-9),
        other => panic!("{other:?}"),
    }

    let short = set(&mut core, Some(trip - 5.0)).unwrap();
    match short.assessed().unwrap().verdict {
        FuelVerdict::Insufficient { missing } => {
            assert!((missing.as_liters() - 5.0).abs() < 1e-9);
        }
        other => panic!("{other:?}"),
    }
    assert!((short.assessed().unwrap().short_of_reserve.as_liters() - 26.0).abs() < 1e-9);

    // Mehr als der Tank fasst: abgelehnt, und die Angabe von vorher bleibt.
    let rejected = CoreError::Fuel(FuelError::MoreThanTank {
        on_board: liters(151.0),
        usable: liters(150.0),
    });
    assert_eq!(set(&mut core, Some(151.0)), Err(rejected.clone()));
    assert!(rejected.to_string().contains("mehr, als der Tank"));
    assert_eq!(
        core.flight_status().setup.fuel_on_board,
        Some(liters(trip - 5.0))
    );
    assert!(set(&mut core, Some(150.0)).is_ok());

    // Ohne Angabe wieder der volle Tank.
    let back = set(&mut core, None).unwrap();
    assert!(back.assessed().unwrap().assumed_full);

    // Ein Wechsel auf ein Flugzeug mit kleinerem Tank lässt eine Angabe
    // stehen, die nicht mehr passt: Dann sagt das Urteil, dass sie nicht
    // passt, und rechnet nicht damit.
    set(&mut core, Some(120.0)).unwrap();
    let ul = create(&mut core, microlight());
    let mismatch = choose(&mut core, Some(ul)).plan.unwrap().fuel;
    assert_eq!(
        mismatch,
        FuelState::Rejected(FuelError::MoreThanTank {
            on_board: liters(120.0),
            usable: liters(70.0),
        })
    );

    // Die eigene Reserve des Flugs geht ins Urteil ein.
    choose(&mut core, Some(plane));
    set(&mut core, Some(trip + 30.0)).unwrap();
    let longer = route(
        &mut core,
        Command::SetFlightReserve {
            reserve: Some(minutes(90)),
            clock: clock(2.0),
        },
    )
    .unwrap()
    .plan
    .unwrap()
    .fuel;
    assert!(matches!(
        longer.assessed().unwrap().verdict,
        FuelVerdict::IntoReserve { .. }
    ));
    assert_eq!(
        core.execute(Command::SetFlightReserve {
            reserve: Some(minutes(601)),
            clock: clock(2.0),
        }),
        Err(CoreError::InvalidReserve)
    );
}

/// FUEL-001: Was fehlt, steht da, und geraten wird nicht.
#[test]
fn fuel_001_gaps_are_named() {
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let mut profile = tourer();
    profile.fuel_flow = None;
    let no_flow = create(&mut core, profile);
    assert_eq!(
        choose(&mut core, Some(no_flow)).plan.unwrap().fuel,
        FuelState::NotAssessed(FuelGap::NoFuelFlow)
    );
    let mut profile = tourer();
    profile.usable_fuel = None;
    let no_tank = create(&mut core, profile);
    assert_eq!(
        choose(&mut core, Some(no_tank)).plan.unwrap().fuel,
        FuelState::NotAssessed(FuelGap::NoAmount)
    );
    // Mit einer Angabe geht es auch ohne Tankinhalt.
    let stated = route(
        &mut core,
        Command::SetFuelOnBoard {
            fuel: Some(liters(80.0)),
            clock: clock(0.0),
        },
    )
    .unwrap()
    .plan
    .unwrap()
    .fuel;
    assert!(!stated.assessed().unwrap().assumed_full);
    for gap in [FuelGap::NoNavlog, FuelGap::NoFuelFlow, FuelGap::NoAmount] {
        assert!(!gap.to_string().is_empty());
    }
}

// ---------------------------------------------------------------------------
// FUEL-002 Kraftstoff im Flug
// ---------------------------------------------------------------------------

/// Meldet `seconds` Sekunden lang jede Sekunde einen Fix mit Kurs Ost und
/// der Geschwindigkeit `speed_kt`. Ohne Geländepaket und ohne Höhe
/// entscheidet die Geschwindigkeit über Abheben und Aufsetzen.
fn drive(core: &mut Core, position: &mut LatLon, time: &mut f64, speed_kt: f64, seconds: u32) {
    let east = TrueCourse::from_degrees(90.0).unwrap();
    for _ in 0..seconds {
        *time += 1.0;
        *position = ofd_geo::direct(
            *position,
            east,
            kt(speed_kt).distance_in(Duration::from_secs(1)),
        )
        .unwrap();
        core.execute(Command::ReportPosition(PositionFix {
            position: *position,
            gnss_altitude: None,
            track: Some(east),
            ground_speed: Some(kt(speed_kt)),
            horizontal_accuracy: Distance::from_m(5.0).unwrap(),
            time: Duration::from_secs_f64(*time),
        }))
        .unwrap();
    }
}

/// FUEL-002: Ab dem Abheben nennt die Anzeige die Uhrzeit, bis zu der der
/// Kraftstoff reicht, und die, ab der die Reserve angegriffen wird. Vor dem
/// Abheben und ohne Angabe zum Kraftstoff an Bord steht nichts da.
#[test]
fn fuel_002_times_in_flight_from_takeoff() {
    let mut core = core();
    let plane = create(&mut core, tourer());
    choose(&mut core, Some(plane));
    let mut position = LatLon::new(52.2036, 13.1586).unwrap();
    let mut time = 0.0;
    let _ = core.display(clock(time));

    // Ohne Angabe: auch nach dem Abheben nichts, obwohl das Urteil beim
    // Planen den vollen Tank annimmt.
    drive(&mut core, &mut position, &mut time, 15.0, 20);
    drive(&mut core, &mut position, &mut time, 100.0, 60);
    let flying = core.display(clock(time));
    assert!(flying.phase.flight.unwrap().times.airborne);
    assert_eq!(flying.fuel, None);

    // Mit Angabe: 84 l bei 28 l/h reichen 3 Stunden; die Reserve von 45 min
    // (21 l) beginnt nach 2 h 15 min. Gezählt wird ab dem Abheben.
    core.execute(Command::SetFuelOnBoard {
        fuel: Some(liters(84.0)),
        clock: clock(time),
    })
    .unwrap();
    let state = core.display(clock(time));
    let takeoff = state.phase.flight.unwrap().takeoff.unwrap();
    let fuel = state.fuel.unwrap();
    assert_eq!(fuel.on_board, liters(84.0));
    let seconds = |later: UtcTime, earlier: UtcTime| {
        i64::from(later.seconds_of_day()) - i64::from(earlier.seconds_of_day())
    };
    assert_eq!(seconds(fuel.dry_at, takeoff), 3 * 3600);
    assert_eq!(seconds(fuel.reserve_at, takeoff), 2 * 3600 + 15 * 60);
    // Die Uhrzeiten bleiben stehen, während der Flug weitergeht.
    drive(&mut core, &mut position, &mut time, 100.0, 120);
    assert_eq!(core.display(clock(time)).fuel, Some(fuel));

    // Die Reserve des Flugs geht vor der Vorgabe des Flugzeugs.
    core.execute(Command::SetFlightReserve {
        reserve: Some(minutes(60)),
        clock: clock(time),
    })
    .unwrap();
    let longer = core.display(clock(time)).fuel.unwrap();
    assert_eq!(seconds(longer.reserve_at, takeoff), 2 * 3600);
    assert_eq!(longer.dry_at, fuel.dry_at);

    // Ohne Verbrauch im Profil und ohne Flugzeug: nichts.
    let mut profile = tourer();
    profile.fuel_flow = None;
    let no_flow = create(&mut core, profile);
    choose(&mut core, Some(no_flow));
    assert_eq!(core.display(clock(time)).fuel, None);
    choose(&mut core, None);
    assert_eq!(core.display(clock(time)).fuel, None);

    // Vor dem Abheben: nichts, auch mit Angabe.
    let mut waiting = self::core();
    let plane = create(&mut waiting, tourer());
    choose(&mut waiting, Some(plane));
    waiting
        .execute(Command::SetFuelOnBoard {
            fuel: Some(liters(84.0)),
            clock: clock(0.0),
        })
        .unwrap();
    let mut position = LatLon::new(52.2036, 13.1586).unwrap();
    let mut time = 0.0;
    let _ = waiting.display(clock(time));
    drive(&mut waiting, &mut position, &mut time, 15.0, 30);
    let rolling = waiting.display(clock(time));
    assert!(rolling.phase.flight.is_some());
    assert_eq!(rolling.fuel, None);
}

// ---------------------------------------------------------------------------
// PLN-007 Abflugzeit und Tageslicht
// ---------------------------------------------------------------------------

/// PLN-007: Mit Abflugzeit und Navlog nennt der Kern die Ankunft und hält
/// sie gegen Sonnenuntergang und Ende der bürgerlichen Dämmerung am Ziel.
/// (Dass die Zeiten der Sonne stimmen, zeigt
/// `pln_007_sun_times_match_an_independent_calculation` in `ofd-geo`.)
#[test]
fn pln_007_arrival_is_held_against_daylight_at_the_destination() {
    let mut core = core();
    let plane = create(&mut core, tourer());
    choose(&mut core, Some(plane));
    append(&mut core, "EDAZ");
    let status = append(&mut core, "EDDC");
    // Ohne Abflugzeit wird nichts geraten.
    let plan = status.plan.unwrap();
    assert_eq!(plan.daylight, None);
    let flight_time = plan.navlog.computed().unwrap().total_time;
    assert!((flight_time.as_secs_f64() - 2230.5).abs() < 1.0);

    let depart = |core: &mut Core, text: &str| {
        route(
            core,
            Command::SetDeparture {
                time: Some(utc(text)),
                clock: clock(0.0),
            },
        )
        .unwrap()
        .plan
        .unwrap()
        .daylight
        .unwrap()
    };
    // Am 5.12.2026 geht die Sonne in Dresden um 14:59 UTC unter, die
    // bürgerliche Dämmerung endet um 15:38 UTC (PyEphem: 14:59:02 und
    // 15:38:04 für 51,1342° N, 13,7678° O).
    let day = depart(&mut core, "2026-12-05T13:30:00Z");
    assert_eq!(day.arrival, utc("2026-12-05T14:07:10Z"));
    let near = |time: Option<UtcTime>, expected: &str| {
        let seconds =
            i64::from(time.unwrap().seconds_of_day()) - i64::from(utc(expected).seconds_of_day());
        assert!(seconds.abs() < 60, "{time:?} statt {expected}");
    };
    near(day.sunset, "2026-12-05T14:59:02Z");
    near(day.civil_dusk, "2026-12-05T15:38:04Z");
    assert!(day.in_daylight());
    assert!(day.notices(None).is_empty());
    let summary = day.summary(Some(3600));
    assert!(
        summary
            .starts_with("Ankunft 15:07 (14:07 UTC), 51 min vor Sonnenuntergang am Ziel um 15:59"),
        "{summary}"
    );

    // Ankunft nach Sonnenuntergang: ein Hinweis, mit dem Abstand.
    let dusk = depart(&mut core, "2026-12-05T14:40:00Z");
    assert_eq!(dusk.arrival_light, ofd_geo::Daylight::CivilTwilight);
    assert!(!dusk.in_daylight());
    let notices = dusk.notices(None);
    assert_eq!(notices.len(), 1);
    assert!(
        notices[0].starts_with("Ankunft 18 min nach Sonnenuntergang am Ziel um 14:59 UTC"),
        "{notices:?}"
    );
    // Ankunft nach dem Ende der Dämmerung: Nacht.
    let night = depart(&mut core, "2026-12-05T15:30:00Z");
    assert_eq!(night.arrival_light, ofd_geo::Daylight::Night);
    let notices = night.notices(None);
    assert!(
        notices[0].starts_with("Ankunft 29 min nach dem Ende der bürgerlichen Dämmerung"),
        "{notices:?}"
    );
    assert!(notices[0].ends_with("Nacht"));
    // Abflug vor der Dämmerung am Morgen fällt ebenso auf.
    let early = depart(&mut core, "2026-12-05T05:00:00Z");
    assert_eq!(early.departure_light, ofd_geo::Daylight::Night);
    assert!(
        early
            .notices(None)
            .iter()
            .any(|notice| notice.starts_with("Abflug"))
    );

    // Ohne Navlog gibt es keine Ankunft und keine Angabe.
    let without = choose(&mut core, None).plan.unwrap();
    assert_eq!(without.daylight, None);
}

// ---------------------------------------------------------------------------
// PLN-008 Frequenzen in Flugreihenfolge
// ---------------------------------------------------------------------------

/// PLN-008: Vom Startplatz über die FIS-Sektoren und jeden Luftraum, in dem
/// jemand zu rufen ist, bis zum Zielplatz, in der Reihenfolge des Flugs,
/// mit Rufname, Frequenz, Herkunft und Strecke. Fehlt eine Frequenz in den
/// Daten, steht die Zeile trotzdem da.
#[test]
fn pln_008_frequencies_in_order_of_flight() {
    let mut core = core();
    append(&mut core, "EDAZ");
    let plan = append(&mut core, "EDDC").plan.unwrap();
    let list = &plan.frequencies;
    let total = plan.route.total_distance();

    let first = list.first().unwrap();
    assert_eq!(first.role, FrequencyRole::Departure);
    assert_eq!(first.title, "EDAZ SCHOENHAGEN");
    assert_eq!(first.distance, Distance::ZERO);
    let info = first.contact.as_ref().unwrap();
    assert_eq!(info.callsign, "SCHÖNHAGEN INFORMATION");
    assert_eq!(info.frequency.to_string(), "131.155 MHz");
    assert_eq!(info.kind, FrequencyKind::Information);
    assert_eq!(info.airport.as_deref(), Some("EDAZ"));

    let last = list.last().unwrap();
    assert_eq!(last.role, FrequencyRole::Destination);
    assert_eq!(last.title, "EDDC DRESDEN");
    assert_eq!(last.distance, total);
    let tower = last.contact.as_ref().unwrap();
    assert_eq!(
        (tower.callsign.as_str(), tower.kind),
        ("DRESDEN TOWER", FrequencyKind::Tower)
    );
    assert_eq!(tower.frequency.to_string(), "122.930 MHz");

    // In der Reihenfolge des Flugs.
    for pair in list.windows(2) {
        assert!(pair[0].distance <= pair[1].distance, "{pair:?}");
    }
    let titles: Vec<(&str, FrequencyRole)> = list
        .iter()
        .map(|entry| (entry.title.as_str(), entry.role))
        .collect();
    let position = |title: &str| titles.iter().position(|(name, _)| *name == title).unwrap();
    assert!(titles.contains(&("FIS LANGEN", FrequencyRole::Fis)));
    assert!(position("RMZ EDAZ") < position("TMZ-EDDC"));
    assert!(position("TMZ-EDDC") < position("Luftraum D DRESDEN"));
    assert!(position("Luftraum D DRESDEN") < position("CTR DRESDEN"));
    assert_eq!(position("CTR DRESDEN"), list.len() - 2);

    // Die beiden FIS-Sektoren entlang der Route mit ihren Frequenzen.
    let fis: Vec<String> = list
        .iter()
        .filter(|entry| entry.role == FrequencyRole::Fis)
        .map(|entry| entry.contact.as_ref().unwrap().frequency.to_string())
        .collect();
    assert_eq!(fis, ["132.650 MHz", "125.800 MHz"]);

    // Die Kontrollzone bekommt den Turm des Flugplatzes darin (ALR-010),
    // und die Herkunft nennt den Datensatz des Flugplatzes.
    let ctr = &list[position("CTR DRESDEN")];
    let contact = ctr.contact.as_ref().unwrap();
    assert_eq!(contact.callsign, "DRESDEN TOWER");
    assert_eq!(contact.airport.as_deref(), Some("EDDC"));
    assert_eq!(contact.origin, last.origin);
    assert_eq!(ctr.origin.source, Source::OpenAip);
    assert!((ctr.distance.as_nm() - 64.7).abs() < 0.1);
    // Die RMZ trägt ihre Frequenz selbst.
    let rmz = &list[position("RMZ EDAZ")];
    assert_eq!(rmz.contact.as_ref().unwrap().airport, None);
    assert_eq!(rmz.contact.as_ref().unwrap().origin, rmz.origin);
    // Die Route beginnt in der RMZ: Strecke null.
    assert_eq!(rmz.distance, Distance::ZERO);

    // Fehlt die Frequenz in den Daten, steht die Zeile da und nennt keine.
    let berlin: Vec<_> = list
        .iter()
        .filter(|entry| entry.title == "Luftraum C BERLIN")
        .collect();
    assert!(!berlin.is_empty());
    assert!(berlin.iter().all(|entry| entry.contact.is_none()));

    // Jede genannte Frequenz steht im Export dort, woher sie laut Angabe
    // stammt.
    let data = germany();
    for entry in list {
        let Some(contact) = &entry.contact else {
            continue;
        };
        let record = &contact.origin.record_id;
        let at_airspace = data
            .airspaces
            .iter()
            .filter(|airspace| airspace.origin.record_id == *record)
            .flat_map(|airspace| &airspace.frequencies)
            .any(|frequency| frequency.frequency == contact.frequency);
        let at_airport = data
            .airports
            .iter()
            .filter(|airport| airport.origin.record_id == *record)
            .flat_map(|airport| &airport.frequencies)
            .any(|frequency| frequency.frequency == contact.frequency);
        assert!(at_airspace || at_airport, "{}", entry.title);
    }

    // Mit geplanter Flughöhe fehlt, was der Flug klar über- oder
    // unterfliegt: in 3500 ft die TMZ Dresden und drei Stücke des
    // Luftraums C Berlin.
    let at_altitude = route(
        &mut core,
        Command::SetPlannedAltitude(Some(AltitudeAmsl::from_ft(3500.0).unwrap())),
    )
    .unwrap()
    .plan
    .unwrap()
    .frequencies;
    assert_eq!(at_altitude.len(), list.len() - 3);
    assert!(at_altitude.iter().all(|entry| entry.title != "TMZ-EDDC"));
    assert!(at_altitude.iter().all(|entry| list.contains(entry)));
    assert!(at_altitude.iter().any(|entry| entry.title == "CTR DRESDEN"));

    // Beginnt und endet die Route nicht an Flugplätzen, gibt es weder
    // Start- noch Zielplatz, und geraten wird keiner.
    core.execute(Command::EditRoute(RouteEdit::Clear)).unwrap();
    for position in [(52.0, 13.2), (51.6, 13.6)] {
        route(
            &mut core,
            Command::EditRoute(RouteEdit::Append(WaypointRef::Position(
                LatLon::new(position.0, position.1).unwrap(),
            ))),
        )
        .unwrap();
    }
    let open = core.route().unwrap().frequencies.clone();
    assert!(open.iter().all(|entry| !matches!(
        entry.role,
        FrequencyRole::Departure | FrequencyRole::Destination
    )));
    assert!(open.iter().any(|entry| entry.role == FrequencyRole::Fis));
}

// ---------------------------------------------------------------------------
// PLN-009 Zeile zeigt Ort auf der Karte
// ---------------------------------------------------------------------------

fn focus(core: &mut Core, target: FocusTarget) -> Result<MapFocus, CoreError> {
    match core.execute(Command::FocusMap(target))? {
        Outcome::Focus(focus) => Ok(*focus),
        other => panic!("{other:?}"),
    }
}

/// Die Arten der Hervorhebung im Overlay der Karte.
fn focus_kinds(core: &Core) -> Vec<String> {
    let overlay: Value = serde_json::from_str(&core.display(clock(0.0)).overlay_geojson).unwrap();
    overlay["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|feature| feature["properties"]["kind"].as_str())
        .filter(|kind| kind.starts_with("focus-"))
        .map(str::to_owned)
        .collect()
}

/// PLN-009: Für einen Luftraum, einen Wegpunkt, ein Leg und eine
/// Frequenzzeile liefert der Kern den Kartenausschnitt und das, was
/// hervorzuheben ist, und zeichnet es in das Overlay der Karte.
#[test]
fn pln_009_rows_show_their_place_on_the_map() {
    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDAH");
    let plan = append(&mut core, "EDDC").plan.unwrap();
    assert!(focus_kinds(&core).is_empty());
    let within = |focus: &MapFocus, point: LatLon| {
        (focus.south_west.lat()..=focus.north_east.lat()).contains(&point.lat())
            && (focus.south_west.lon()..=focus.north_east.lon()).contains(&point.lon())
    };

    // Ein Luftraum der Route leuchtet als Fläche auf.
    let ctr = plan
        .airspaces
        .iter()
        .map(|crossing| &crossing.airspace)
        .find(|airspace| airspace.name == "CTR DRESDEN")
        .unwrap();
    let target = FocusTarget::Airspace {
        source: ctr.origin.source,
        record_id: ctr.origin.record_id.clone(),
    };
    let area = focus(&mut core, target).unwrap();
    assert_eq!(area.title, "CTR DRESDEN");
    let Highlight::Area(ring) = &area.highlight else {
        panic!("{:?}", area.highlight);
    };
    assert_eq!(ring.as_slice(), ctr.shape.corners());
    assert!(ring.iter().all(|corner| within(&area, *corner)));
    // Der Ausschnitt ist so groß wie der Luftraum, nicht größer.
    assert!(area.north_east.lat() - area.south_west.lat() < 0.5);
    assert_eq!(focus_kinds(&core), ["focus-area"]);
    assert_eq!(core.display(clock(0.0)).focus, Some(area));

    // Ein Wegpunkt: die Karte führt dorthin, mit etwas Rand.
    let waypoint = focus(&mut core, FocusTarget::Waypoint(1)).unwrap();
    assert_eq!(waypoint.title, "EDAH");
    let heringsdorf = plan.waypoints[1].position;
    assert_eq!(waypoint.highlight, Highlight::Point(heringsdorf));
    assert!(within(&waypoint, heringsdorf));
    assert!(waypoint.north_east.lat() - waypoint.south_west.lat() > 0.1);
    // Eine neue Zeile ersetzt die alte Hervorhebung.
    assert_eq!(focus_kinds(&core), ["focus-point"]);

    // Ein Leg: die Linie von Wegpunkt zu Wegpunkt.
    let leg = focus(&mut core, FocusTarget::Leg(1)).unwrap();
    assert_eq!(leg.title, "EDAH → EDDC");
    let Highlight::Line(line) = &leg.highlight else {
        panic!("{:?}", leg.highlight);
    };
    assert_eq!(line.first(), Some(&heringsdorf));
    assert_eq!(line.last(), Some(&plan.waypoints[2].position));
    assert!(line.iter().all(|point| within(&leg, *point)));
    assert_eq!(focus_kinds(&core), ["focus-line"]);

    // Eine Frequenzzeile: der Zielplatz als Punkt, eine Zone als Fläche.
    let last = plan.frequencies.len() - 1;
    let destination = focus(&mut core, FocusTarget::Frequency(last)).unwrap();
    assert_eq!(destination.title, "EDDC DRESDEN");
    assert_eq!(
        destination.highlight,
        Highlight::Point(plan.waypoints[2].position)
    );
    let zone = plan
        .frequencies
        .iter()
        .position(|entry| entry.title == "CTR DRESDEN")
        .unwrap();
    let zone = focus(&mut core, FocusTarget::Frequency(zone)).unwrap();
    assert!(matches!(zone.highlight, Highlight::Area(_)));
    assert_eq!(zone.title, "CTR DRESDEN");

    // Ein anderer Flug nimmt die Hervorhebung mit: Sie gehörte zu diesem.
    let this = core.flight_status().id;
    route(&mut core, Command::NewFlight { clock: clock(1.0) }).unwrap();
    assert!(focus_kinds(&core).is_empty());
    route(
        &mut core,
        Command::OpenFlight {
            id: this,
            clock: clock(2.0),
        },
    )
    .unwrap();
    focus(&mut core, FocusTarget::Waypoint(1)).unwrap();
    assert_eq!(focus_kinds(&core), ["focus-point"]);

    // Zurücknehmen räumt die Karte auf.
    core.execute(Command::ClearFocus).unwrap();
    assert!(focus_kinds(&core).is_empty());
    assert_eq!(core.display(clock(0.0)).focus, None);

    // Was es nicht gibt, hat keinen Ort; die Karte bleibt, wie sie ist.
    for target in [
        FocusTarget::Waypoint(7),
        FocusTarget::Leg(2),
        FocusTarget::Frequency(99),
        FocusTarget::Airspace {
            source: Source::OpenAip,
            record_id: "gibt-es-nicht".to_owned(),
        },
    ] {
        assert_eq!(focus(&mut core, target), Err(CoreError::NothingToFocus));
    }
    assert!(focus_kinds(&core).is_empty());

    // Auch ein Luftraum aus „Was ist hier“ leuchtet auf, wenn er nicht an
    // der Route liegt: die Kontrollzone Leipzig.
    let leipzig = LatLon::new(51.42, 12.24).unwrap();
    let Outcome::Inspected(inspection) = core
        .execute(Command::InspectMap(InspectMap {
            position: leipzig,
            radius: Distance::from_m(500.0).unwrap(),
            clock: clock(0.0),
        }))
        .unwrap()
    else {
        panic!();
    };
    let ctr = inspection
        .airspaces
        .iter()
        .map(|entry| &entry.airspace)
        .find(|airspace| airspace.name == "CTR LEIPZIG")
        .unwrap();
    let shown = focus(
        &mut core,
        FocusTarget::Airspace {
            source: ctr.origin.source,
            record_id: ctr.origin.record_id.clone(),
        },
    )
    .unwrap();
    assert_eq!(shown.title, "CTR LEIPZIG");
    assert!(within(&shown, leipzig));
}

// ---------------------------------------------------------------------------
// PHASE-010 Zielplatz in der Zeile „Nächste Zone“
// ---------------------------------------------------------------------------

/// Fliegt `seconds` Sekunden lang mit 100 kt in 2000 ft geradewegs auf
/// `target` zu, beginnend `from_nm` davor auf der Linie von `origin`, und
/// meldet jede Sekunde einen Fix. Liefert die Zeile am Ende.
fn approach(
    core: &mut Core,
    origin: LatLon,
    target: LatLon,
    from_nm: f64,
    time: &mut f64,
    seconds: u32,
) -> Option<NextZone> {
    let back = ofd_geo::inverse(target, origin).unwrap().initial_course;
    for second in 0..seconds {
        let out = Distance::from_nm(from_nm - f64::from(second) * 100.0 / 3600.0).unwrap();
        let position = ofd_geo::direct(target, back, out).unwrap();
        *time += 1.0;
        core.execute(Command::ReportPosition(PositionFix {
            position,
            gnss_altitude: Some(AltitudeAmsl::from_ft(2000.0).unwrap()),
            track: Some(ofd_geo::inverse(position, target).unwrap().initial_course),
            ground_speed: Some(kt(100.0)),
            horizontal_accuracy: Distance::from_m(5.0).unwrap(),
            time: Duration::from_secs_f64(*time),
        }))
        .unwrap();
    }
    core.display(clock(*time)).next_zone
}

/// PHASE-010: Kurz vor dem Ziel wechselt die Zeile auf den Zielplatz mit
/// Frequenz, Pisten und Platzhöhe. Vorher nicht, und nicht an einem
/// Wegpunkt, der nicht das Ziel ist.
#[test]
fn phase_010_row_switches_to_the_destination_shortly_before_arrival() {
    let mut core = core();
    append(&mut core, "EDAZ");
    let status = append(&mut core, "EDCY");
    let (schoenhagen, welzow) = (status.waypoints[0].position, status.waypoints[1].position);
    let mut time = 0.0;
    let _ = core.display(clock(time));

    // 13 Seemeilen vor Welzow: noch der FIS-Sektor.
    let far = approach(&mut core, schoenhagen, welzow, 13.0, &mut time, 20).unwrap();
    assert!(matches!(far, NextZone::Fis { .. }), "{far:?}");

    // Näher als zehn Seemeilen: der Zielplatz. Die Zeile wechselt, sobald
    // das einige Sekunden lang gilt.
    let near = approach(&mut core, schoenhagen, welzow, 9.5, &mut time, 20).unwrap();
    let NextZone::Destination {
        airport,
        title,
        distance,
        time: remaining,
        contact,
    } = &near
    else {
        panic!("{near:?}");
    };
    assert_eq!(title, "EDCY WELZOW");
    assert_eq!(airport.icao.as_deref(), Some("EDCY"));
    assert!((8.8..9.2).contains(&distance.as_nm()), "{distance:?}");
    // Neun Seemeilen mit 100 kt sind gut fünf Minuten.
    let remaining = remaining.unwrap().as_secs();
    assert!((300..340).contains(&remaining), "{remaining}");
    assert_eq!(near.headline(), "Ziel EDCY WELZOW in 5 min");
    let contact = contact.as_ref().unwrap();
    assert_eq!(contact.callsign, "WELZOW RADIO");
    assert_eq!(near.contact_text().as_deref(), Some("WELZOW RADIO 134,855"));
    // Pisten und Platzhöhe: 114 m sind 374 ft.
    let detail = near.detail_text().unwrap();
    assert!(detail.starts_with("03/21 "), "{detail}");
    assert!(detail.contains("2030 m"), "{detail}");
    assert!(detail.ends_with("Platzhöhe 374 ft"), "{detail}");
    // Andere Zeilen haben keine dritte Angabe.
    assert_eq!(far.detail_text(), None);

    // Ist Welzow nur ein Wegpunkt auf dem Weg nach Bautzen, bleibt die
    // Zeile beim FIS-Sektor.
    let mut via = self::core();
    append(&mut via, "EDAZ");
    append(&mut via, "EDCY");
    append(&mut via, "EDAB");
    let mut time = 0.0;
    let _ = via.display(clock(time));
    let passing = approach(&mut via, schoenhagen, welzow, 9.5, &mut time, 20).unwrap();
    assert!(matches!(passing, NextZone::Fis { .. }), "{passing:?}");
}

/// PHASE-010: Ein Luftraum voraus, in dem etwas zu tun ist, geht vor. Vor
/// der RMZ des Zielplatzes steht die RMZ da, darin der Platz.
#[test]
fn phase_010_airspace_ahead_goes_before_the_destination() {
    let mut core = core();
    append(&mut core, "EDCY");
    let status = append(&mut core, "EDAB");
    let (welzow, bautzen) = (status.waypoints[0].position, status.waypoints[1].position);
    let mut time = 0.0;
    let _ = core.display(clock(time));

    // Neun Seemeilen vor dem Platz, knapp sechs vor der RMZ: näher als zehn
    // Seemeilen, aber die Zeile nennt die RMZ.
    let before = approach(&mut core, welzow, bautzen, 9.5, &mut time, 20).unwrap();
    let NextZone::Ahead { title, .. } = &before else {
        panic!("{before:?}");
    };
    assert_eq!(title, "RMZ EDAB");

    // In der RMZ: der Platz mit beiden Pisten.
    let inside = approach(&mut core, welzow, bautzen, 2.5, &mut time, 20).unwrap();
    assert_eq!(inside.headline(), "Ziel EDAB BAUTZEN in 1 min");
    assert_eq!(
        inside.contact_text().as_deref(),
        Some("BAUTZEN INFORMATION 120,605")
    );
    let detail = inside.detail_text().unwrap();
    assert_eq!(detail.matches("07/25").count(), 2, "{detail}");
    assert!(
        detail.contains("2200 m") && detail.contains("1000 m"),
        "{detail}"
    );
    assert!(detail.ends_with("Platzhöhe 528 ft"), "{detail}");
}

// ---------------------------------------------------------------------------
// BRF-001 Bereit zum Flug
// ---------------------------------------------------------------------------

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

fn openaip_source() -> PackageSource {
    status().sources.remove(0)
}

/// Signiert die Dateien `files` in `directory` als Paket.
fn seal(directory: &Path, version: &str, sources: Vec<PackageSource>, files: &[&str]) {
    let created = CalendarDate::new(2026, 11, 29).unwrap();
    let manifest = Manifest::describe(directory, "DE", version, created, sources, files).unwrap();
    sign_package(directory, &manifest, &TEST_KEY).unwrap();
}

/// Ablage mit den echten Navigationsdaten und einem erfundenen Gelände: ein
/// Gradfeld um Berlin (52 bis 53° Nord, 13 bis 14° Ost), überall 60 Meter
/// hoch.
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
    let as_of = CalendarDate::new(2026, 11, 29).unwrap();
    let mut builder =
        TerrainBuilder::new(900, 2, 52, 13, 1, 1, "Erfundenes Höhenmodell", as_of).unwrap();
    builder
        .set_tile(52, 13, TerrainTile::Heights(vec![60; 16]))
        .unwrap();
    builder.write(&terrain.join("gelaende.ofdterr")).unwrap();
    let source = PackageSource {
        name: "Erfundenes Höhenmodell".to_owned(),
        as_of,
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

/// BRF-001: Fünf Zeilen in fester Reihenfolge, jede mit genau einem von
/// vier Zuständen, einem Grund und einem Ziel für den Tipp. Was sich nicht
/// prüfen lässt, ist „nicht geprüft“ und nie „in Ordnung“.
#[test]
fn brf_001_nothing_unchecked_is_ever_ok() {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    use BriefingTopic::{Airspaces, Data, Daylight, Fuel, Terrain};
    let mut core = core();

    // Ohne Route: Die Daten sind geprüft, alles andere nicht.
    let empty = briefing(&mut core);
    assert_eq!(
        empty.rows.iter().map(|row| row.topic).collect::<Vec<_>>(),
        BriefingTopic::ALL
    );
    assert_eq!(
        state_of(&empty, Data),
        (
            Ok,
            "Luftfahrtdaten: openAIP, Stand 28.11.2026 (1 Tag alt)",
            &BriefingTarget::Data
        )
    );
    for topic in [Terrain, Airspaces, Fuel, Daylight] {
        assert_eq!(
            state_of(&empty, topic),
            (NotChecked, "Keine Route", &BriefingTarget::Route)
        );
    }
    assert!(empty.rows.iter().all(|row| !row.reason.is_empty()));

    // Eine Route ohne weitere Angaben: jede Zeile nennt, was fehlt, und
    // wohin der Tipp führt.
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let bare = briefing(&mut core);
    assert_eq!(
        state_of(&bare, Terrain),
        (
            NotChecked,
            "Kein Geländepaket geladen",
            &BriefingTarget::Data
        )
    );
    let (state, reason, target) = state_of(&bare, Airspaces);
    assert_eq!((state, target), (NotChecked, &BriefingTarget::Altitude));
    assert!(reason.starts_with("Keine Flughöhe geplant"), "{reason}");
    assert_eq!(
        state_of(&bare, Fuel),
        (
            NotChecked,
            "Kein Flugzeug gewählt",
            &BriefingTarget::Aircraft
        )
    );
    assert_eq!(
        state_of(&bare, Daylight),
        (
            NotChecked,
            "Keine Abflugzeit angegeben",
            &BriefingTarget::Departure
        )
    );

    // Mit Flughöhe: Die Lufträume mit Freigabe oder Auflage stehen als
    // Hinweis da, mit Frequenz, und der Tipp führt zum ersten.
    core.execute(Command::SetPlannedAltitude(Some(
        AltitudeAmsl::from_ft(3500.0).unwrap(),
    )))
    .unwrap();
    let with_altitude = briefing(&mut core);
    let (state, reason, target) = state_of(&with_altitude, Airspaces);
    assert_eq!(state, Notice);
    assert!(
        reason.starts_with("5 Lufträume mit Freigabe oder Auflage"),
        "{reason}"
    );
    assert!(
        reason.contains("RMZ EDAZ (SCHOENHAGEN INFORMATION 131,155)"),
        "{reason}"
    );
    assert!(
        reason.contains("Luftraum C BERLIN (Frequenz nicht in den Daten)"),
        "{reason}"
    );
    assert!(reason.ends_with("und 1 weitere"), "{reason}");
    let first = &core.route().unwrap().frequencies[1];
    assert_eq!(
        target,
        &BriefingTarget::Airspace {
            source: first.origin.source,
            record_id: first.origin.record_id.clone()
        }
    );

    // Kraftstoff: Ohne Angabe gilt der volle Tank; das ist ein Hinweis und
    // kein „in Ordnung“, weil niemand geprüft hat, was an Bord ist.
    let plane = create(&mut core, tourer());
    choose(&mut core, Some(plane));
    let assumed = briefing(&mut core);
    let (state, reason, target) = state_of(&assumed, Fuel);
    assert_eq!((state, target), (Notice, &BriefingTarget::Fuel));
    assert!(
        reason.starts_with("Mit vollem Tank (150 l) reicht es"),
        "{reason}"
    );
    let fuel = |core: &mut Core, amount: f64| {
        core.execute(Command::SetFuelOnBoard {
            fuel: Some(liters(amount)),
            clock: clock(0.0),
        })
        .unwrap();
        let list = briefing(core);
        let (state, reason, _) = state_of(&list, Fuel);
        (state, reason.to_owned())
    };
    // Die Route braucht 17,3 l, die Reserve 21 l.
    let (state, reason) = fuel(&mut core, 60.0);
    assert_eq!(state, Ok);
    assert!(
        reason.starts_with("Reicht: Rest bei der Landung 43 l (1:31 h)"),
        "{reason}"
    );
    let (state, reason) = fuel(&mut core, 30.0);
    assert_eq!(state, Notice);
    assert!(
        reason.starts_with("Reicht nur mit Griff in die Reserve"),
        "{reason}"
    );
    let (state, reason) = fuel(&mut core, 10.0);
    assert_eq!(state, Problem);
    assert_eq!(
        reason,
        "Reicht nicht: Bis zum Ziel fehlen 8 l, mit Reserve 29 l"
    );

    // Tageslicht: bei Tag in Ordnung, nach Sonnenuntergang ein Hinweis.
    let depart = |core: &mut Core, text: &str| {
        core.execute(Command::SetDeparture {
            time: Some(utc(text)),
            clock: clock(0.0),
        })
        .unwrap();
        let list = briefing(core);
        let (state, reason, target) = state_of(&list, Daylight);
        assert_eq!(target, &BriefingTarget::Departure);
        (state, reason.to_owned())
    };
    let (state, reason) = depart(&mut core, "2026-12-05T13:30:00Z");
    assert_eq!(state, Ok);
    assert!(
        reason.starts_with("Ankunft 14:07 UTC, 51 min vor Sonnenuntergang"),
        "{reason}"
    );
    let (state, reason) = depart(&mut core, "2026-12-05T15:30:00Z");
    assert_eq!(state, Notice);
    // Ankunft bei Nacht, und schon der Abflug liegt nach Sonnenuntergang.
    assert!(reason.contains("am Ziel um 15:38 UTC: Nacht"), "{reason}");
    assert!(
        reason.ends_with("Abflug in der Dämmerung nach Sonnenuntergang"),
        "{reason}"
    );

    // Ein Gesamturteil gibt es nicht: nur die Zeilen, seit M8 mit der
    // Zeile „Wetter“ (BRF-002), seit M9 mit „Masse und Schwerpunkt“
    // (BRF-003), seit M10 mit „NOTAMs“ (BRF-004) und seit M11 mit
    // „Flugplan“ (BRF-005) neun.
    assert_eq!(briefing(&mut core).rows.len(), 9);
    // Ohne Navlog wird aus dem Tageslicht wieder „nicht geprüft“.
    choose(&mut core, None);
    let without = briefing(&mut core);
    assert_eq!(state_of(&without, Daylight).0, NotChecked);
    assert_eq!(state_of(&without, Fuel).0, NotChecked);
    for state in [Ok, Notice, Problem, NotChecked] {
        assert!(!state.to_string().is_empty() && !state.code().is_empty());
    }
}

/// BRF-001: Abstand zum Gelände mit einem Geländepaket, und die Zeile
/// „Daten aktuell“ über einer Paketablage.
#[test]
fn brf_001_terrain_and_data_rows() {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    use BriefingTopic::{Data, Terrain};
    let root = library("brf-001");
    let mut core = Core::start_trusting(&root, &[public_key(&TEST_KEY)]).unwrap();
    // Die Route bleibt im Gradfeld des erfundenen Geländes.
    append(&mut core, "EDAZ");
    route(
        &mut core,
        Command::EditRoute(RouteEdit::Append(WaypointRef::Position(
            LatLon::new(52.6, 13.8).unwrap(),
        ))),
    )
    .unwrap();
    let no_altitude = briefing(&mut core);
    assert_eq!(
        state_of(&no_altitude, Terrain),
        (
            NotChecked,
            "Keine Flughöhe geplant",
            &BriefingTarget::Altitude
        )
    );
    // Der Luftfahrtlayer fehlt in dieser Ablage: ein Hinweis, kein Problem.
    let (state, reason, _) = state_of(&no_altitude, Data);
    assert_eq!(state, Notice);
    assert!(reason.contains("Luftfahrtlayer nicht geladen"), "{reason}");

    let at = |core: &mut Core, feet: f64| {
        core.execute(Command::SetPlannedAltitude(Some(
            AltitudeAmsl::from_ft(feet).unwrap(),
        )))
        .unwrap();
        let list = briefing(core);
        let (state, reason, target) = state_of(&list, Terrain);
        assert_eq!(target, &BriefingTarget::Profile);
        (state, reason.to_owned())
    };
    // 60 m Gelände sind 197 ft: in 2000 ft bleiben rund 1800 ft.
    let (state, reason) = at(&mut core, 2000.0);
    assert_eq!(state, Ok);
    assert!(
        reason.starts_with("Geringster Abstand 1800 ft bei "),
        "{reason}"
    );
    assert!(
        reason.ends_with("Hindernisse sind nicht berücksichtigt"),
        "{reason}"
    );
    // In 600 ft bleiben rund 400 ft: unter dem Mindestabstand.
    let (state, reason) = at(&mut core, 600.0);
    assert_eq!(state, Problem);
    assert!(
        reason.contains("weniger als 500 ft über dem Gelände"),
        "{reason}"
    );

    // Verlässt die Route das Gelände, fehlen dort die Daten: ein Hinweis.
    append(&mut core, "EDDC");
    let (state, reason) = at(&mut core, 3000.0);
    assert_eq!(state, Notice);
    assert!(reason.contains("fehlen Geländedaten"), "{reason}");

    // Daten älter als ein AIRAC-Zyklus: ein Hinweis.
    let later = Command::DescribeBriefing {
        clock: Clock::from_seconds(0.0, UNIX_2026_11_29 + 40.0 * 86_400.0).unwrap(),
        local_offset_s: None,
    };
    let Outcome::Briefing(old) = core.execute(later).unwrap() else {
        panic!();
    };
    let (state, reason, _) = state_of(&old, Data);
    assert_eq!(state, Notice);
    assert!(reason.contains("älter als ein AIRAC-Zyklus"), "{reason}");

    // Ohne Navigationsdaten: ein Problem.
    let empty = root.join("leer");
    std::fs::create_dir_all(&empty).unwrap();
    let mut without = Core::start(&empty).unwrap();
    assert_eq!(
        state_of(&briefing(&mut without), Data),
        (
            Problem,
            "Keine Navigationsdaten geladen",
            &BriefingTarget::Data
        )
    );
}

// ---------------------------------------------------------------------------
// Die ersten Testprofile
// ---------------------------------------------------------------------------

/// ACFT-001: Die vier vorgeschlagenen Profile aus
/// `fixtures/aircraft/profiles-vorschlag.json` (DA 20-A1, DA 40-180, Cessna
/// 152, Cessna 172 N) nimmt der Kern an, und mit jedem steht für
/// Schönhagen–Dresden ein Navlog mit Kraftstoffurteil da.
///
/// Der Test prüft nicht, ob die Zahlen stimmen: Sie sind ein Vorschlag und
/// nicht gegen die Flughandbücher geprüft. Er prüft, dass der Kern mit
/// Flugzeugen dieser Größenordnung umgeht und die Zahlen unverändert
/// behält.
#[test]
fn acft_001_proposed_profiles_are_accepted() {
    let text =
        std::fs::read_to_string(fixtures().join("aircraft/profiles-vorschlag.json")).unwrap();
    let fixture: Value = serde_json::from_str(&text).unwrap();
    let profiles = fixture["profiles"].as_array().unwrap();
    assert_eq!(profiles.len(), 4);
    let number = |value: &Value| value.as_f64().unwrap();

    let mut core = core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let distance_nm = core.route().unwrap().route.total_distance().as_nm();
    for entry in profiles {
        let name = entry["name"].as_str().unwrap();
        let profile = AircraftProfile {
            name: name.to_owned(),
            registration: None,
            kind: AircraftKind::from_code(entry["kind"].as_str().unwrap()),
            cruise_speed: Some(kt(number(&entry["cruise_kt"]))),
            fuel_flow: Some(
                FuelFlow::from_liters_per_hour(number(&entry["fuel_flow_lph"])).unwrap(),
            ),
            usable_fuel: Some(liters(number(&entry["usable_fuel_l"]))),
            reserve: Duration::from_secs_f64(number(&entry["reserve_min"]) * 60.0),
            speed_unit: SpeedUnit::from_code(entry["speed_unit"].as_str().unwrap()).unwrap(),
            ..AircraftProfile::named("")
        };
        let id = create(&mut core, profile.clone());
        let stored = hangar(&mut core, Command::ListAircraft).unwrap();
        assert_eq!(
            stored.aircraft.iter().find(|a| a.id == id).unwrap().profile,
            profile,
            "{name}"
        );
        let plan = choose(&mut core, Some(id)).plan.unwrap();
        let navlog = plan.navlog.computed().unwrap();
        // Ohne Wind: Flugzeit ist Strecke durch Reisegeschwindigkeit,
        // Kraftstoff Flugzeit mal Verbrauch.
        let hours = distance_nm / number(&entry["cruise_kt"]);
        assert!(
            (navlog.total_time.as_secs_f64() - hours * 3600.0).abs() < 1.0,
            "{name}"
        );
        let trip = hours * number(&entry["fuel_flow_lph"]);
        assert!(
            (navlog.trip_fuel.unwrap().as_liters() - trip).abs() < 0.01,
            "{name}"
        );
        let fuel = plan.fuel.assessed().unwrap();
        assert!(fuel.assumed_full, "{name}");
        assert_eq!(fuel.verdict, FuelVerdict::Sufficient, "{name}");
        assert!(
            (fuel.at_landing.as_liters() - (number(&entry["usable_fuel_l"]) - trip)).abs() < 0.01,
            "{name}"
        );
    }
}
