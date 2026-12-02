//! Nachweise für NAV-005 (räumliche Abfrage über SQLite mit R*Tree) in
//! `docs/parity.md`. Alle Daten sind erfunden.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use ofd_geo::{LatLon, VerticalBounds, VerticalLimit, direct, distance};
use ofd_navdata::{
    Activation, Airport, AirportKind, Airspace, AirspaceClass, AirspaceKind, AirspaceShape,
    CalendarDate, Frequency, FrequencyKind, NavData, NavStore, NavaidKind, NavdataError,
    OLDEST_READABLE_SCHEMA, ObstacleKind, Origin, RadioFrequency, RunwayStatus, SCHEMA_VERSION,
    Source, Surface, UtcTime, openaip,
};
use ofd_units::{AltitudeAmsl, Distance, FlightLevel, HeightAgl, TrueCourse};

fn as_of() -> CalendarDate {
    CalendarDate::new(2026, 11, 28).unwrap()
}

fn ll(lat: f64, lon: f64) -> LatLon {
    LatLon::new(lat, lon).unwrap()
}

/// Der Bestand aus den Beispieldateien, ohne die kaputten Datensätze.
fn sample_data() -> NavData {
    NavData {
        airspaces: openaip::airspaces(include_str!("data/openaip-airspaces.json"), as_of())
            .unwrap()
            .records,
        airports: openaip::airports(include_str!("data/openaip-airports.json"), as_of())
            .unwrap()
            .records,
        navaids: openaip::navaids(include_str!("data/openaip-navaids.json"), as_of())
            .unwrap()
            .records,
        obstacles: openaip::obstacles(include_str!("data/openaip-obstacles.json"), as_of())
            .unwrap()
            .records,
        reporting_points: openaip::reporting_points(
            include_str!("data/openaip-reporting-points.json"),
            as_of(),
        )
        .unwrap()
        .records,
    }
}

/// Einfacher, fester Zufallsgenerator für Stichproben ohne weitere Crate.
struct Lcg(u64);

impl Lcg {
    fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, min: f64, max: f64) -> f64 {
        min + (max - min) * self.unit()
    }
}

/// Erfundener Luftraum: sternförmiges Vieleck um `center`.
fn star(
    id: usize,
    center: LatLon,
    corners: usize,
    rng: &mut Lcg,
    reach_km: (f64, f64),
) -> Airspace {
    let outline: Vec<LatLon> = (0..corners)
        .map(|index| {
            let course = TrueCourse::from_degrees(360.0 * index as f64 / corners as f64).unwrap();
            let reach = Distance::from_km(rng.range(reach_km.0, reach_km.1)).unwrap();
            direct(center, course, reach).unwrap()
        })
        .collect();
    let lower = [
        VerticalLimit::Ground,
        VerticalLimit::Agl(HeightAgl::from_ft(1000.0).unwrap()),
        VerticalLimit::Amsl(AltitudeAmsl::from_ft(2500.0).unwrap()),
    ][id % 3];
    let upper = [
        VerticalLimit::Amsl(AltitudeAmsl::from_ft(4500.0).unwrap()),
        VerticalLimit::FlightLevel(FlightLevel::new(100)),
        VerticalLimit::Unlimited,
    ][id % 3];
    Airspace {
        name: format!("TEST {id}"),
        class: AirspaceClass::ALL[id % AirspaceClass::ALL.len()],
        kind: AirspaceKind::ALL[id % AirspaceKind::ALL.len()],
        shape: AirspaceShape::new(outline, VerticalBounds::new(lower, upper).unwrap()).unwrap(),
        lower_minimum: id
            .is_multiple_of(7)
            .then_some(VerticalLimit::Agl(HeightAgl::from_ft(500.0).unwrap())),
        upper_maximum: id.is_multiple_of(11).then_some(VerticalLimit::Unlimited),
        activation: Activation {
            by_notam: id.is_multiple_of(2),
            on_request: id.is_multiple_of(3),
            on_demand: id.is_multiple_of(5),
        },
        active_from: id
            .is_multiple_of(13)
            .then(|| UtcTime::parse("2026-01-08T07:00:00Z").unwrap()),
        active_until: id
            .is_multiple_of(17)
            .then(|| UtcTime::parse("2028-12-31T17:00:00Z").unwrap()),
        // Jeder dritte mit einer Frequenz, jeder sechste mit zweien.
        frequencies: (0..usize::from(id.is_multiple_of(3)) + usize::from(id.is_multiple_of(6)))
            .map(|index| Frequency {
                frequency: RadioFrequency::from_khz(
                    118_000.0 + ((id % 700) * 25 + index * 5) as f64,
                )
                .unwrap(),
                kind: FrequencyKind::Other,
                name: if index == 0 {
                    format!("TEST {id} RADAR")
                } else {
                    String::new()
                },
                primary: index == 0,
            })
            .collect(),
        origin: Origin {
            source: if id.is_multiple_of(4) {
                Source::OpenFlightmaps
            } else {
                Source::OpenAip
            },
            record_id: format!("stern-{id}"),
            as_of: as_of(),
        },
    }
}

/// Rund 1000 erfundene Lufträume über Deutschland: ein dichtes Raster kleiner
/// und mittlerer Flächen, die sich überlappen, dazu einige landesweite.
fn many_airspaces() -> Vec<Airspace> {
    let mut rng = Lcg(5);
    let mut airspaces = Vec::new();
    for row in 0..32 {
        for column in 0..31 {
            let center = ll(47.4 + 0.24 * f64::from(row), 6.1 + 0.29 * f64::from(column));
            let corners = 8 + (row * 31 + column) as usize % 40;
            airspaces.push(star(
                airspaces.len(),
                center,
                corners,
                &mut rng,
                (4.0, 35.0),
            ));
        }
    }
    for _ in 0..6 {
        let center = ll(rng.range(50.0, 52.5), rng.range(9.0, 12.0));
        airspaces.push(star(airspaces.len(), center, 180, &mut rng, (250.0, 420.0)));
    }
    airspaces
}

fn ids(airspaces: &[std::sync::Arc<Airspace>]) -> Vec<String> {
    let mut ids: Vec<String> = airspaces
        .iter()
        .map(|a| a.origin.record_id.clone())
        .collect();
    ids.sort();
    ids
}

fn temp_file(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_file(&path);
    path
}

/// NAV-005: Was hineingeht, kommt unverändert wieder heraus, mit Quelle,
/// Kennung und Datenstand jedes Eintrags.
#[test]
fn nav_005_round_trip_keeps_everything() {
    let mut data = sample_data();
    data.airspaces.extend(many_airspaces().into_iter().take(60));
    let store = NavStore::in_memory(&data).unwrap();
    let loaded = store.load_all().unwrap();
    assert_eq!(loaded, data);

    assert_eq!(loaded.airspaces[0].origin.source, Source::OpenAip);
    assert_eq!(loaded.airspaces[0].origin.record_id, "test-asp-01");
    assert_eq!(loaded.airspaces[0].origin.as_of, as_of());
    assert_eq!(loaded.airports[0].runways.len(), 2);
    assert_eq!(loaded.airports[0].frequencies.len(), 2);

    let empty = NavStore::in_memory(&NavData::default()).unwrap();
    assert_eq!(empty.load_all().unwrap(), NavData::default());
    assert!(empty.airspaces_at(ll(52.0, 10.0)).unwrap().is_empty());
}

/// NAV-015: Ein Meldepunkt behält die Flugplätze, zu denen die Quelle ihn
/// zählt, durch Import und Datenbank; ein Punkt ohne Flugplatz bleibt ohne.
#[test]
fn nav_015_reporting_points_keep_their_airports() {
    let data = sample_data();
    let november = &data.reporting_points[0];
    assert_eq!(november.name, "NOVEMBER 1");
    assert_eq!(november.airports, ["test-apt-01"]);
    assert!(data.reporting_points[1].airports.is_empty());
    // Der genannte Flugplatz steht im selben Bestand.
    assert!(
        data.airports
            .iter()
            .any(|airport| airport.origin.record_id == "test-apt-01")
    );

    let mut several = data.clone();
    several.reporting_points[1].airports = vec!["test-apt-02".to_owned(), "test-apt-01".to_owned()];
    let store = NavStore::in_memory(&several).unwrap();
    assert_eq!(store.schema_version(), SCHEMA_VERSION);
    let points = store.all_reporting_points().unwrap();
    assert_eq!(points, several.reporting_points);
    // Die Reihenfolge der Quelle bleibt erhalten.
    assert_eq!(points[1].airports, ["test-apt-02", "test-apt-01"]);
    assert_eq!(store.all_airports().unwrap(), several.airports);
    assert_eq!(store.all_navaids().unwrap(), several.navaids);
}

/// NAV-015: Eine Datenbank im Schema der Version 1, wie sie in den Paketen
/// vom 28.11.2026 liegt, bleibt lesbar. Ihr fehlen nur die Flugplätze der
/// Meldepunkte.
#[test]
fn nav_015_schema_version_1_stays_readable() {
    assert_eq!((OLDEST_READABLE_SCHEMA, SCHEMA_VERSION), (1, 3));
    let data = sample_data();
    let path = temp_file("nav-015-schema-1.sqlite");
    NavStore::create(&path, &data).unwrap();
    // Zurück auf den Stand von Version 1: Die Tabelle gab es dort nicht.
    let downgrade = rusqlite::Connection::open(&path).unwrap();
    downgrade
        .execute_batch(
            "DROP TABLE reporting_point_airport; \
             DROP TABLE airspace_frequency; \
             UPDATE meta SET value = '1' WHERE key = 'schema_version';",
        )
        .unwrap();
    drop(downgrade);

    let store = NavStore::open(&path).unwrap();
    assert_eq!(store.schema_version(), 1);
    let loaded = store.load_all().unwrap();
    assert_eq!(loaded.reporting_points.len(), data.reporting_points.len());
    assert!(
        loaded
            .reporting_points
            .iter()
            .all(|p| p.airports.is_empty())
    );
    let mut expected = data.clone();
    for point in &mut expected.reporting_points {
        point.airports.clear();
    }
    // Frequenzen am Luftraum gibt es erst seit Version 3.
    for airspace in &mut expected.airspaces {
        airspace.frequencies.clear();
    }
    assert_eq!(loaded, expected);
    assert_eq!(store.airspaces_at(ll(52.25, 10.1)).unwrap().len(), 1);
    drop(store);

    // Version 0 und alles über der eigenen Version wird weiter abgelehnt.
    for version in ["0", "4", "zwei", ""] {
        let tamper = rusqlite::Connection::open(&path).unwrap();
        tamper
            .execute(
                "UPDATE meta SET value = ?1 WHERE key = 'schema_version'",
                [version],
            )
            .unwrap();
        drop(tamper);
        assert_eq!(
            NavStore::open(&path).unwrap_err(),
            NavdataError::SchemaVersion {
                found: version.to_owned(),
                expected: SCHEMA_VERSION,
            },
            "{version}"
        );
    }
    std::fs::remove_file(&path).unwrap();
}

/// NAV-005: Die Kurzzeichen, mit denen Arten und Klassen in der Datenbank
/// stehen, sind eindeutig und führen zum selben Wert zurück.
#[test]
fn nav_005_codes_are_unique_and_stable() {
    fn check<T: Copy + PartialEq + std::fmt::Debug>(
        all: &[T],
        code: fn(T) -> &'static str,
        from_code: fn(&str) -> Option<T>,
    ) {
        let mut seen = std::collections::HashSet::new();
        for value in all {
            let text = code(*value);
            assert!(seen.insert(text), "{text} doppelt");
            assert_eq!(from_code(text), Some(*value));
        }
        assert_eq!(from_code("gibt-es-nicht"), None);
    }
    check(Source::ALL, Source::code, Source::from_code);
    check(
        AirspaceClass::ALL,
        AirspaceClass::code,
        AirspaceClass::from_code,
    );
    check(
        AirspaceKind::ALL,
        AirspaceKind::code,
        AirspaceKind::from_code,
    );
    check(AirportKind::ALL, AirportKind::code, AirportKind::from_code);
    check(
        FrequencyKind::ALL,
        FrequencyKind::code,
        FrequencyKind::from_code,
    );
    check(Surface::ALL, Surface::code, Surface::from_code);
    check(
        RunwayStatus::ALL,
        RunwayStatus::code,
        RunwayStatus::from_code,
    );
    check(NavaidKind::ALL, NavaidKind::code, NavaidKind::from_code);
    check(
        ObstacleKind::ALL,
        ObstacleKind::code,
        ObstacleKind::from_code,
    );
    assert_eq!(AirspaceKind::ALL.len(), 38);
    // Einige Zeichen stehen in ausgelieferten Paketen und dürfen sich nie ändern.
    assert_eq!(AirspaceKind::Ctr.code(), "ctr");
    assert_eq!(AirspaceClass::Unclassified.code(), "unclassified");
    assert_eq!(Source::OpenAip.code(), "openaip");
}

/// ARS-001: Lufträume nach dem Anfang ihres Namens, so wie der Kern zu einer
/// Kennung aus einem NOTAM das Gebiet sucht. Ohne Platzhalter, mit Groß- und
/// Kleinschreibung.
#[test]
fn ars_001_airspaces_by_name_prefix() {
    let airspaces = many_airspaces();
    let expected: Vec<String> = airspaces
        .iter()
        .filter(|airspace| airspace.name.starts_with("TEST 12"))
        .map(|airspace| airspace.name.clone())
        .collect();
    // „TEST 12“ und „TEST 120“ bis „TEST 129“.
    assert_eq!(expected.len(), 11);
    let store = NavStore::in_memory(&NavData {
        airspaces,
        ..NavData::default()
    })
    .unwrap();
    let names = |prefix: &str| -> Vec<String> {
        store
            .airspaces_named(prefix)
            .unwrap()
            .iter()
            .map(|airspace| airspace.name.clone())
            .collect()
    };
    assert_eq!(names("TEST 12"), expected);
    // Der letzte der 998 Lufträume; einen mit der Nummer 998 gibt es nicht.
    assert_eq!(names("TEST 997"), ["TEST 997"]);
    for nothing in [
        "",
        "test 12",
        "TEST 998",
        "TEST 99999",
        "%",
        "TEST _2",
        "EST 12",
    ] {
        assert!(names(nothing).is_empty(), "{nothing}");
    }
}

/// NAV-005: „Was ist hier“ liefert genau die Lufträume, die auch die
/// Prüfung jedes einzelnen Luftraums ergibt, und zwar in unter 5 ms.
#[test]
fn nav_005_what_is_here_finds_all_airspaces_fast() {
    let airspaces = many_airspaces();
    assert!(airspaces.len() >= 990);
    let data = NavData {
        airspaces,
        ..NavData::default()
    };
    let store = NavStore::in_memory(&data).unwrap();

    let mut rng = Lcg(55);
    let probes: Vec<LatLon> = (0..600)
        .map(|_| ll(rng.range(47.0, 55.5), rng.range(5.5, 15.5)))
        .collect();

    // Erste Abfragen: Lufträume werden erst jetzt aus der Datenbank aufgebaut.
    let mut cold = Vec::new();
    for probe in probes.iter().take(40) {
        let start = Instant::now();
        store.airspaces_at(*probe).unwrap();
        cold.push(start.elapsed());
    }

    assert_eq!(store.preload_airspaces().unwrap(), data.airspaces.len());

    let mut warm = Vec::new();
    let mut hits = 0;
    let mut most = 0;
    for probe in &probes {
        let start = Instant::now();
        let found = store.airspaces_at(*probe).unwrap();
        warm.push(start.elapsed());

        let mut expected: Vec<String> = data
            .airspaces
            .iter()
            .filter(|a| a.shape.volume().contains_lateral(*probe))
            .map(|a| a.origin.record_id.clone())
            .collect();
        expected.sort();
        assert_eq!(ids(&found), expected, "{probe}");
        hits += found.len();
        most = most.max(found.len());
    }
    // Die Stichprobe trifft wirklich etwas, auch mehrere Lufträume übereinander.
    assert!(hits > 2000, "{hits}");
    assert!(most >= 8, "{most}");

    warm.sort();
    cold.sort();
    let limit = Duration::from_millis(5);
    let median = warm[warm.len() / 2];
    let slowest = warm[warm.len() - 1];
    assert!(median < limit, "Median {median:?}");
    assert!(slowest < limit, "langsamste Abfrage {slowest:?}");
    // Zur Einordnung, ohne Grenze: Auch die ersten Abfragen, die Lufträume erst
    // aufbauen, bleiben im Mittel darunter.
    assert!(
        cold[cold.len() / 2] < limit * 4,
        "erste Abfragen {:?}",
        cold[cold.len() / 2]
    );
}

/// NAV-005: Der Rand zählt dazu, und lange Kanten werden vom Index nicht
/// abgeschnitten, obwohl die Geodäte über das Rechteck der Ecken hinausragt.
#[test]
fn nav_005_index_covers_boundary_and_geodesic_bulge() {
    let corners = [ll(52.0, 7.0), ll(52.0, 14.0), ll(50.0, 14.0), ll(50.0, 7.0)];
    let wide = Airspace {
        name: "TEST BREIT".to_owned(),
        class: AirspaceClass::C,
        kind: AirspaceKind::Tma,
        shape: AirspaceShape::new(
            corners.to_vec(),
            VerticalBounds::new(VerticalLimit::Ground, VerticalLimit::Unlimited).unwrap(),
        )
        .unwrap(),
        lower_minimum: None,
        upper_maximum: None,
        activation: Activation::default(),
        active_from: None,
        active_until: None,
        frequencies: Vec::new(),
        origin: Origin {
            source: Source::OpenAip,
            record_id: "breit".to_owned(),
            as_of: as_of(),
        },
    };
    let store = NavStore::in_memory(&NavData {
        airspaces: vec![wide],
        ..NavData::default()
    })
    .unwrap();
    // Nördlich des Breitenkreises 52°, aber südlich der Geodäte: innen.
    assert_eq!(store.airspaces_at(ll(52.04, 10.5)).unwrap().len(), 1);
    assert!(store.airspaces_at(ll(52.06, 10.5)).unwrap().is_empty());
    for corner in corners {
        assert_eq!(store.airspaces_at(corner).unwrap().len(), 1, "{corner}");
    }
    assert!(store.airspaces_at(ll(51.0, 6.99)).unwrap().is_empty());
    assert_eq!(store.airspaces_at(ll(51.0, 7.0)).unwrap().len(), 1);
}

fn airport(id: usize, position: LatLon) -> Airport {
    Airport {
        name: format!("TESTPLATZ {id}"),
        icao: None,
        kind: AirportKind::AirfieldCivil,
        position,
        elevation: None,
        runways: Vec::new(),
        frequencies: Vec::new(),
        ppr: false,
        private_use: false,
        origin: Origin {
            source: Source::OpenAip,
            record_id: format!("platz-{id}"),
            as_of: as_of(),
        },
    }
}

/// NAV-005: Flugplätze im Umkreis, der nächste zuerst, mit Entfernung.
#[test]
fn nav_005_airports_near() {
    let mut rng = Lcg(7);
    let airports: Vec<Airport> = (0..500)
        .map(|id| airport(id, ll(rng.range(47.3, 55.0), rng.range(6.0, 15.0))))
        .collect();
    let store = NavStore::in_memory(&NavData {
        airports: airports.clone(),
        ..NavData::default()
    })
    .unwrap();

    for _ in 0..50 {
        let center = ll(rng.range(47.0, 55.5), rng.range(5.5, 15.5));
        let radius = Distance::from_nm(rng.range(5.0, 60.0)).unwrap();
        let found = store.airports_near(center, radius).unwrap();

        let mut expected: Vec<(String, f64)> = airports
            .iter()
            .map(|a| {
                (
                    a.origin.record_id.clone(),
                    distance(center, a.position).unwrap().as_m(),
                )
            })
            .filter(|(_, meters)| *meters <= radius.as_m())
            .collect();
        expected.sort_by(|a, b| a.1.total_cmp(&b.1));
        let got: Vec<(String, f64)> = found
            .iter()
            .map(|(a, d)| (a.origin.record_id.clone(), d.as_m()))
            .collect();
        assert_eq!(got, expected);
        for pair in found.windows(2) {
            assert!(pair[0].1 <= pair[1].1);
        }
    }

    // Ein Platz genau am Suchort hat die Entfernung null und steht vorn.
    let here = airports[0].position;
    let nearest = store
        .airports_near(here, Distance::from_nm(1.0).unwrap())
        .unwrap();
    assert_eq!(nearest[0].0.origin.record_id, "platz-0");
    assert_eq!(nearest[0].1.as_m(), 0.0);
    assert!(
        store
            .airports_near(ll(0.0, -150.0), Distance::from_nm(50.0).unwrap())
            .unwrap()
            .is_empty()
    );
    assert!(
        store
            .airports_near(here, Distance::from_m(-5.0).unwrap())
            .unwrap()
            .is_empty()
    );
    // Ein Umkreis über die Datumsgrenze hinaus bringt die Suche nicht durcheinander.
    assert!(
        store
            .airports_near(ll(52.0, 179.9), Distance::from_nm(100.0).unwrap())
            .unwrap()
            .is_empty()
    );
}

/// NAV-005: Die Datei wird einmal geschrieben, nie überschrieben und danach
/// nur lesend geöffnet.
#[test]
fn nav_005_file_is_written_once_and_opened_read_only() {
    let path = temp_file("nav-005-paket.sqlite");
    let data = sample_data();
    NavStore::create(&path, &data).unwrap();
    assert!(matches!(
        NavStore::create(&path, &data),
        Err(NavdataError::Store { .. })
    ));

    let store = NavStore::open(&path).unwrap();
    assert_eq!(store.load_all().unwrap(), data);
    let here = store.airspaces_at(ll(52.25, 10.1)).unwrap();
    assert_eq!(here.len(), 1);
    assert_eq!(here[0].name, "TEST CTR ALPHA");
    assert_eq!(here[0].origin.as_of, as_of());
    let near = store
        .airports_near(ll(52.5, 10.5), Distance::from_nm(20.0).unwrap())
        .unwrap();
    assert_eq!(near.len(), 2);
    assert_eq!(near[0].0.name, "TESTFELD NORD");
    assert_eq!(near[0].0.runways[0].surface, Surface::Asphalt);
    assert_eq!(near[0].0.runways[0].status, RunwayStatus::Active);
    drop(store);
    std::fs::remove_file(&path).unwrap();
}

/// PHASE-007: Frequenzen und Rufnamen eines Luftraums gehen durch die
/// Datenbank, in ihrer Reihenfolge und mit der Kennzeichnung der
/// Hauptfrequenz. Eine Datenbank in Schema-Version 2, wie sie in den Paketen
/// vom 29.11.2026 liegt, bleibt lesbar; ihren Lufträumen fehlen nur die
/// Frequenzen.
#[test]
fn phase_007_airspace_frequencies_through_the_database() {
    let data = sample_data();
    let with: Vec<_> = data
        .airspaces
        .iter()
        .filter(|airspace| !airspace.frequencies.is_empty())
        .collect();
    assert!(
        with.len() >= 2,
        "die Beispieldaten brauchen Lufträume mit Frequenz"
    );
    assert!(with.iter().any(|airspace| airspace.frequencies.len() == 2));
    assert!(data.airspaces.iter().any(|a| a.frequencies.is_empty()));

    let path = temp_file("phase-007-frequenzen.sqlite");
    NavStore::create(&path, &data).unwrap();
    let store = NavStore::open(&path).unwrap();
    assert_eq!(store.schema_version(), 3);
    let loaded = store.load_all().unwrap();
    assert_eq!(loaded.airspaces, data.airspaces);
    // Auch die Abfragen liefern die Frequenzen mit.
    let sample = with[0];
    let inside = sample.shape.corners()[0];
    let found = store.airspaces_at(inside).unwrap();
    let same = found
        .iter()
        .find(|airspace| airspace.origin == sample.origin)
        .unwrap();
    assert_eq!(same.frequencies, sample.frequencies);
    assert!(same.frequencies[0].primary);
    assert!(same.frequencies[0].name.ends_with("RADAR"));
    drop(store);

    // Zurück auf den Stand von Version 2: Die Tabelle gab es dort nicht.
    let downgrade = rusqlite::Connection::open(&path).unwrap();
    downgrade
        .execute_batch(
            "DROP TABLE airspace_frequency; \
             UPDATE meta SET value = '2' WHERE key = 'schema_version';",
        )
        .unwrap();
    drop(downgrade);
    let store = NavStore::open(&path).unwrap();
    assert_eq!(store.schema_version(), 2);
    let loaded = store.load_all().unwrap();
    assert!(loaded.airspaces.iter().all(|a| a.frequencies.is_empty()));
    let mut expected = data.clone();
    for airspace in &mut expected.airspaces {
        airspace.frequencies.clear();
    }
    // Alles andere, auch die Flugplätze der Meldepunkte, steht da.
    assert_eq!(loaded, expected);
}

/// NAV-005: Fremde Dateien, andere Schema-Versionen und beschädigte Einträge
/// führen zu einem Fehler, nicht zu falschen Daten und nicht zum Absturz.
#[test]
fn nav_005_rejects_foreign_and_damaged_files() {
    assert!(matches!(
        NavStore::open(&temp_file("gibt-es-nicht.sqlite")),
        Err(NavdataError::Store { .. })
    ));

    let text = temp_file("nav-005-text.sqlite");
    std::fs::write(&text, "keine Datenbank, nur Text, aber lang genug für einen Dateikopf ........................................").unwrap();
    assert!(matches!(
        NavStore::open(&text),
        Err(NavdataError::Store { .. })
    ));

    let foreign = temp_file("nav-005-fremd.sqlite");
    rusqlite::Connection::open(&foreign)
        .unwrap()
        .execute_batch("CREATE TABLE notizen (text TEXT);")
        .unwrap();
    assert!(matches!(
        NavStore::open(&foreign),
        Err(NavdataError::Store { .. })
    ));

    let newer = temp_file("nav-005-neuer.sqlite");
    NavStore::create(&newer, &sample_data()).unwrap();
    let tamper = rusqlite::Connection::open(&newer).unwrap();
    tamper
        .execute(
            "UPDATE meta SET value = '99' WHERE key = 'schema_version'",
            [],
        )
        .unwrap();
    assert_eq!(
        NavStore::open(&newer).unwrap_err(),
        NavdataError::SchemaVersion {
            found: "99".to_owned(),
            expected: SCHEMA_VERSION,
        }
    );
    tamper.execute("DELETE FROM meta", []).unwrap();
    assert!(matches!(
        NavStore::open(&newer),
        Err(NavdataError::SchemaVersion { .. })
    ));
    drop(tamper);

    for (name, damage) in [
        ("klasse", "UPDATE airspace SET class = 'Z'"),
        ("grenze", "UPDATE airspace SET upper = 'AMSL:hoch'"),
        ("bezug", "UPDATE airspace SET lower = 'QFE:100'"),
        ("ecken", "UPDATE airspace SET corners = x'0102030405'"),
        (
            "verkehrt",
            "UPDATE airspace SET lower = 'AMSL:9000', upper = 'AMSL:100'",
        ),
        ("quelle", "UPDATE airspace SET source = 'irgendwer'"),
        ("stand", "UPDATE airspace SET as_of = 'gestern'"),
        ("befristung", "UPDATE airspace SET active_until = 'bald'"),
    ] {
        let path = temp_file(&format!("nav-005-kaputt-{name}.sqlite"));
        NavStore::create(&path, &sample_data()).unwrap();
        rusqlite::Connection::open(&path)
            .unwrap()
            .execute(damage, [])
            .unwrap();
        let store = NavStore::open(&path).unwrap();
        let result = store.airspaces_at(ll(52.25, 10.1));
        assert!(
            matches!(
                result,
                Err(NavdataError::StoreCorrupt {
                    table: "airspace",
                    ..
                })
            ),
            "{name}: {result:?}"
        );
        assert!(store.load_all().is_err());
        drop(store);
        std::fs::remove_file(&path).unwrap();
    }

    let path = temp_file("nav-005-kaputt-platz.sqlite");
    NavStore::create(&path, &sample_data()).unwrap();
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute("UPDATE runway SET surface = 'samt'", [])
        .unwrap();
    let store = NavStore::open(&path).unwrap();
    assert!(matches!(
        store.airports_near(ll(52.5, 10.5), Distance::from_nm(5.0).unwrap()),
        Err(NavdataError::StoreCorrupt {
            table: "runway",
            ..
        })
    ));
    for file in [text, foreign, newer, path] {
        let _ = std::fs::remove_file(file);
    }

    let error = NavdataError::SchemaVersion {
        found: "2".to_owned(),
        expected: 1,
    };
    assert!(error.to_string().contains("Schema-Version"));
}
