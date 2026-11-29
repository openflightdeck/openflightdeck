//! Nachweise für NAV-001 (openAIP-Import), NAV-003 (Quellenkonflikte) und
//! NAV-004 (Datenprüfungen) in `docs/parity.md`.
//!
//! Alle Daten hier sind erfunden, siehe `tests/data/README.md`.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use ofd_geo::{LatLon, VerticalBounds, VerticalDatum, VerticalLimit};
use ofd_navdata::{
    Activation, Airport, AirportKind, Airspace, AirspaceClass, AirspaceKind, AirspaceShape,
    CalendarDate, CheckLimits, ConflictField, ConflictTolerances, Frequency, FrequencyKind, Import,
    Issue, IssueKind, NavData, Navaid, NavaidKind, NavdataError, Obstacle, ObstacleKind, Origin,
    RadioFrequency, ReportingPoint, RunwayStatus, Severity, Source, Surface, UtcTime, check,
    find_conflicts, is_publishable, openaip,
};
use ofd_units::{AltitudeAmsl, FlightLevel, HeightAgl, Qnh};

const AIRSPACES: &str = include_str!("data/openaip-airspaces.json");
const AIRPORTS: &str = include_str!("data/openaip-airports.json");
const NAVAIDS: &str = include_str!("data/openaip-navaids.json");
const OBSTACLES: &str = include_str!("data/openaip-obstacles.json");
const REPORTING_POINTS: &str = include_str!("data/openaip-reporting-points.json");

fn as_of() -> CalendarDate {
    CalendarDate::new(2026, 11, 28).unwrap()
}

fn ll(lat: f64, lon: f64) -> LatLon {
    LatLon::new(lat, lon).unwrap()
}

fn amsl(feet: f64) -> AltitudeAmsl {
    AltitudeAmsl::from_ft(feet).unwrap()
}

fn agl(feet: f64) -> HeightAgl {
    HeightAgl::from_ft(feet).unwrap()
}

fn by_name<'a>(airspaces: &'a [Airspace], name: &str) -> &'a Airspace {
    airspaces
        .iter()
        .find(|a| a.name == name)
        .unwrap_or_else(|| panic!("{name} fehlt"))
}

/// Der eine Mangel zu einer Kennung.
fn issue_for<'a>(issues: &'a [Issue], record_id: &str) -> &'a Issue {
    let matching: Vec<&Issue> = issues.iter().filter(|i| i.record_id == record_id).collect();
    assert_eq!(matching.len(), 1, "{record_id}: {matching:?}");
    matching[0]
}

fn count(issues: &[Issue], severity: Severity) -> usize {
    issues.iter().filter(|i| i.severity == severity).count()
}

// ---------------------------------------------------------------------------
// NAV-001 openAIP-Import
// ---------------------------------------------------------------------------

/// NAV-001: Lufträume kommen mit Klasse, Art, Grenzen samt Bezug, Geometrie,
/// Quelle und Datenstand ins gemeinsame Modell.
#[test]
fn nav_001_airspaces_into_common_model() {
    let Import { records, issues } = openaip::airspaces(AIRSPACES, as_of()).unwrap();
    assert_eq!(records.len(), 6);

    let ctr = by_name(&records, "TEST CTR ALPHA");
    assert_eq!(ctr.kind, AirspaceKind::Ctr);
    assert_eq!(ctr.class, AirspaceClass::D);
    assert_eq!(ctr.shape.vertical().lower(), VerticalLimit::Ground);
    assert_eq!(
        ctr.shape.vertical().upper(),
        VerticalLimit::Amsl(amsl(2500.0))
    );
    assert_eq!(ctr.activation, Activation::default());
    assert_eq!(
        ctr.origin,
        Origin {
            source: Source::OpenAip,
            record_id: "test-asp-01".to_owned(),
            as_of: as_of(),
        }
    );
    // Vier Ecken, die wiederholte erste ist entfernt; Länge und Breite sind
    // nicht vertauscht (GeoJSON nennt die Länge zuerst).
    assert_eq!(ctr.shape.corners().len(), 4);
    assert_eq!(ctr.shape.corners()[0], ll(52.2, 10.0));
    assert_eq!(ctr.shape.corners()[2], ll(52.3, 10.2));

    let tmz = by_name(&records, "TEST TMZ BRAVO");
    assert_eq!(tmz.kind, AirspaceKind::Tmz);
    assert_eq!(tmz.class, AirspaceClass::E);
    assert_eq!(
        tmz.shape.vertical().lower(),
        VerticalLimit::Agl(agl(1000.0))
    );
    assert_eq!(
        tmz.shape.vertical().upper(),
        VerticalLimit::FlightLevel(FlightLevel::new(100))
    );

    let restricted = by_name(&records, "TEST ED-R CHARLIE");
    assert_eq!(restricted.kind, AirspaceKind::Restricted);
    assert_eq!(restricted.class, AirspaceClass::Unclassified);
    assert!(restricted.activation.by_notam);
    assert!(!restricted.activation.on_request && !restricted.activation.on_demand);

    // Grenzen in Metern werden umgerechnet, der Bezug bleibt.
    let metric = by_name(&records, "TEST METER ECHO");
    let VerticalLimit::Agl(lower) = metric.shape.vertical().lower() else {
        panic!("Untergrenze nicht AGL");
    };
    let VerticalLimit::Amsl(upper) = metric.shape.vertical().upper() else {
        panic!("Obergrenze nicht AMSL");
    };
    assert!((lower.as_m() - 300.0).abs() < 1e-9);
    assert!((upper.as_m() - 1500.0).abs() < 1e-9);
    assert!(metric.activation.on_demand);

    // Fuß mit Bezug Standarddruck ist eine Flugfläche.
    let pressure = by_name(&records, "TEST DRUCKHOEHE FOXTROT");
    assert_eq!(pressure.kind, AirspaceKind::Tma);
    assert_eq!(pressure.class, AirspaceClass::C);
    assert_eq!(
        pressure.shape.vertical().lower(),
        VerticalLimit::Amsl(amsl(4500.0))
    );
    assert_eq!(
        pressure.shape.vertical().upper(),
        VerticalLimit::FlightLevel(FlightLevel::new(95))
    );

    assert_eq!(count(&issues, Severity::Blocking), 13);
    // Vier wie bisher, dazu die unlesbare Frequenz am Beschränkungsgebiet.
    assert_eq!(count(&issues, Severity::Warning), 5);
}

/// PHASE-007: Frequenzen und Rufnamen eines Luftraums kommen ins Modell, in
/// der Reihenfolge der Quelle und mit der Kennzeichnung der Hauptfrequenz.
/// Eine unlesbare Frequenz wird gemeldet und ausgelassen; der Luftraum
/// bleibt.
#[test]
fn phase_007_airspace_frequencies_are_imported() {
    let Import { records, issues } = openaip::airspaces(AIRSPACES, as_of()).unwrap();

    let tmz = by_name(&records, "TEST TMZ BRAVO");
    assert_eq!(tmz.frequencies.len(), 2);
    assert_eq!(tmz.frequencies[0].frequency.as_khz(), 125_875);
    // Leerzeichen um den Rufnamen fallen weg.
    assert_eq!(tmz.frequencies[0].name, "TEST RADAR");
    assert!(tmz.frequencies[0].primary);
    // Wofür die Frequenz dient, sagt die Quelle am Luftraum nicht.
    assert_eq!(tmz.frequencies[0].kind, FrequencyKind::Other);
    assert_eq!(tmz.frequencies[1].frequency.as_khz(), 132_650);
    assert_eq!(tmz.frequencies[1].name, "");
    assert!(!tmz.frequencies[1].primary);

    // Die unlesbare Frequenz fehlt, die lesbare daneben steht da.
    let restricted = by_name(&records, "TEST ED-R CHARLIE");
    assert_eq!(restricted.frequencies.len(), 1);
    assert_eq!(restricted.frequencies[0].name, "TEST RADIO");
    assert_eq!(restricted.frequencies[0].frequency.as_khz(), 130_655);
    let reported: Vec<&Issue> = issues
        .iter()
        .filter(|issue| issue.record_id == "test-asp-03")
        .collect();
    assert_eq!(reported.len(), 1);
    assert_eq!(reported[0].severity, Severity::Warning);
    assert_eq!(reported[0].kind, IssueKind::Malformed);
    assert!(
        reported[0].detail.contains("Frequenz ausgelassen"),
        "{}",
        reported[0].detail
    );

    // Ohne Angabe der Quelle bleibt die Liste leer.
    assert!(by_name(&records, "TEST CTR ALPHA").frequencies.is_empty());
}

/// NAV-001: Die importierten Lufträume rechnen mit `ofd-geo`.
#[test]
fn nav_001_imported_airspace_answers_point_queries() {
    let records = openaip::airspaces(AIRSPACES, as_of()).unwrap().records;
    let ctr = by_name(&records, "TEST CTR ALPHA");
    let datum = VerticalDatum {
        qnh: Qnh::STANDARD,
        terrain_elevation: None,
    };
    let volume = ctr.shape.volume();
    assert_eq!(
        volume.contains(ll(52.25, 10.1), amsl(1500.0), &datum),
        Ok(true)
    );
    assert_eq!(
        volume.contains(ll(52.25, 10.1), amsl(3000.0), &datum),
        Ok(false)
    );
    assert_eq!(
        volume.contains(ll(52.25, 10.3), amsl(1500.0), &datum),
        Ok(false)
    );
    assert_eq!(
        volume.contains(ll(52.35, 10.1), amsl(1500.0), &datum),
        Ok(false)
    );
}

/// NAV-001: Unbekannte Art und Klasse gehen nicht verloren, sondern bleiben
/// als „unbekannt“ im Modell, mit Hinweis.
#[test]
fn nav_001_unknown_codes_are_kept_and_reported() {
    let Import { records, issues } = openaip::airspaces(AIRSPACES, as_of()).unwrap();
    let odd = by_name(&records, "TEST METER ECHO");
    assert_eq!(odd.kind, AirspaceKind::Unknown);
    assert_eq!(odd.class, AirspaceClass::Unknown);
    let hints: Vec<&Issue> = issues
        .iter()
        .filter(|i| i.record_id == "test-asp-05")
        .collect();
    assert_eq!(hints.len(), 2);
    for hint in hints {
        assert_eq!(hint.kind, IssueKind::UnknownCode);
        assert_eq!(hint.severity, Severity::Warning);
        assert_eq!(hint.source, Source::OpenAip);
        assert_eq!(hint.name, "TEST METER ECHO");
    }
}

/// NAV-001: Zusätzliche Grenzen werden zur vorsichtigen Seite abgebildet: Als
/// Obergrenze gilt die Höchstgrenze, als Untergrenze die normale.
#[test]
fn nav_001_additional_limits_are_mapped_conservatively() {
    let Import { records, issues } = openaip::airspaces(AIRSPACES, as_of()).unwrap();
    let sector = by_name(&records, "TEST SEKTOR DELTA");
    assert_eq!(sector.kind, AirspaceKind::GlidingSector);
    assert_eq!(
        sector.shape.vertical().lower(),
        VerticalLimit::FlightLevel(FlightLevel::new(65))
    );
    assert_eq!(
        sector.shape.vertical().upper(),
        VerticalLimit::FlightLevel(FlightLevel::new(115))
    );
    assert_eq!(sector.lower_minimum, Some(VerticalLimit::Agl(agl(1000.0))));
    assert_eq!(
        sector.upper_maximum,
        Some(VerticalLimit::FlightLevel(FlightLevel::new(115)))
    );
    assert!(sector.activation.on_request);
    let hints: Vec<&Issue> = issues
        .iter()
        .filter(|i| i.record_id == "test-asp-04")
        .collect();
    assert_eq!(hints.len(), 2);
    assert!(
        hints
            .iter()
            .all(|h| h.kind == IssueKind::AdditionalLimit && h.severity == Severity::Warning)
    );
    assert!(hints.iter().any(|h| h.detail.contains("FL115")));
}

/// NAV-001: Befristete Lufträume behalten Anfang und Ende ihrer Gültigkeit.
/// Eine Befristung, die sich nicht lesen lässt, wird nicht stillschweigend
/// zu „unbefristet“.
#[test]
fn nav_001_validity_period() {
    let Import { records, issues } = openaip::airspaces(AIRSPACES, as_of()).unwrap();
    let time = |text: &str| UtcTime::parse(text).unwrap();

    let restricted = by_name(&records, "TEST ED-R CHARLIE");
    assert_eq!(restricted.active_from, Some(time("2026-06-15T02:00:00Z")));
    assert_eq!(restricted.active_until, Some(time("2026-12-31T17:00:00Z")));
    assert!(!restricted.is_valid_at(time("2026-06-15T01:59:59Z")));
    assert!(restricted.is_valid_at(time("2026-06-15T02:00:00Z")));
    assert!(restricted.is_valid_at(time("2026-11-28T12:00:00Z")));
    assert!(restricted.is_valid_at(time("2026-12-31T17:00:00Z")));
    assert!(!restricted.is_valid_at(time("2026-12-31T17:00:01Z")));

    let open_start = by_name(&records, "TEST TMZ BRAVO");
    assert_eq!(open_start.active_from, None);
    assert!(open_start.is_valid_at(time("2020-01-01T00:00:00Z")));
    assert!(!open_start.is_valid_at(time("2028-01-01T00:00:00Z")));

    let unlimited = by_name(&records, "TEST CTR ALPHA");
    assert_eq!(
        (unlimited.active_from, unlimited.active_until),
        (None, None)
    );
    assert!(unlimited.is_valid_at(time("2099-01-01T00:00:00Z")));

    let unreadable = issue_for(&issues, "test-asp-32");
    assert_eq!(unreadable.severity, Severity::Blocking);
    assert!(unreadable.detail.contains("Gültigkeit"), "{unreadable}");
    assert!(records.iter().all(|a| a.name != "TEST GUELTIGKEIT"));
}

/// NAV-001: Flugplätze mit Pisten und Frequenzen.
#[test]
fn nav_001_airports() {
    let Import { records, issues } = openaip::airports(AIRPORTS, as_of()).unwrap();
    assert_eq!(records.len(), 3);

    let field = &records[0];
    assert_eq!(field.name, "TESTFELD NORD");
    assert_eq!(field.icao.as_deref(), Some("XXAA"));
    assert_eq!(field.kind, AirportKind::AirfieldCivil);
    assert_eq!(field.position, ll(52.5, 10.5));
    assert!((field.elevation.unwrap().as_m() - 45.0).abs() < 1e-9);
    assert!(field.ppr && !field.private_use);
    assert_eq!(field.origin.record_id, "test-apt-01");
    assert_eq!(field.origin.as_of, as_of());
    assert_eq!(field.runways.len(), 2);
    let runway = &field.runways[0];
    assert_eq!(runway.designator, "07");
    assert_eq!(runway.true_heading.unwrap().as_degrees(), 68.0);
    assert_eq!(runway.length.unwrap().as_m(), 1200.0);
    assert_eq!(runway.width.unwrap().as_m(), 30.0);
    assert_eq!(runway.surface, Surface::Asphalt);
    assert_eq!(runway.status, RunwayStatus::Active);
    assert_eq!(field.frequencies.len(), 2);
    assert_eq!(field.frequencies[0].frequency.as_khz(), 122_505);
    assert_eq!(field.frequencies[0].kind, FrequencyKind::Information);
    assert_eq!(field.frequencies[0].name, "TESTFELD INFO");
    assert!(field.frequencies[0].primary);
    assert_eq!(field.frequencies[1].kind, FrequencyKind::Tower);
    assert_eq!(field.frequencies[1].frequency.to_string(), "118.300 MHz");

    // Fehlende Angaben bleiben leer und werden nicht geraten; unbrauchbare
    // Pisten und Frequenzen fallen mit Hinweis weg.
    let glider = &records[1];
    assert_eq!(glider.kind, AirportKind::GliderSite);
    assert_eq!(glider.icao, None);
    assert_eq!(glider.elevation, None);
    assert!(glider.private_use && !glider.ppr);
    assert_eq!(glider.runways.len(), 1);
    assert_eq!(glider.runways[0].designator, "27");
    assert_eq!(glider.runways[0].surface, Surface::Grass);
    assert_eq!(glider.runways[0].status, RunwayStatus::TemporarilyClosed);
    assert!(glider.frequencies.is_empty());
    let hints: Vec<&Issue> = issues
        .iter()
        .filter(|i| i.record_id == "test-apt-02")
        .collect();
    assert_eq!(hints.len(), 3);
    assert!(hints.iter().all(|h| h.severity == Severity::Warning));

    let odd = &records[2];
    assert_eq!(odd.kind, AirportKind::Unknown);
    assert_eq!(odd.icao, None);
    assert!((odd.elevation.unwrap().as_m() + 3.5).abs() < 1e-9);
    assert_eq!(
        issue_for(&issues, "test-apt-03").kind,
        IssueKind::UnknownCode
    );

    assert_eq!(
        issue_for(&issues, "test-apt-04").kind,
        IssueKind::InvalidGeometry
    );
    assert_eq!(issue_for(&issues, "test-apt-05").kind, IssueKind::Malformed);
    assert_eq!(issue_for(&issues, "test-apt-06").kind, IssueKind::Malformed);
    assert_eq!(count(&issues, Severity::Blocking), 3);
    assert_eq!(count(&issues, Severity::Warning), 4);
}

/// NAV-001: Navaids mit Kennung, Art, Frequenz in MHz oder kHz und Kanal.
#[test]
fn nav_001_navaids() {
    let Import { records, issues } = openaip::navaids(NAVAIDS, as_of()).unwrap();
    assert_eq!(records.len(), 3);

    let vor = &records[0];
    assert_eq!(vor.identifier, "TST");
    assert_eq!(vor.name, "TESTBURG");
    assert_eq!(vor.kind, NavaidKind::VorDme);
    assert_eq!(vor.position, ll(52.3, 10.7));
    assert!((vor.elevation.unwrap().as_m() - 88.0).abs() < 1e-9);
    assert_eq!(vor.frequency.unwrap().as_khz(), 115_150);
    assert_eq!(vor.channel.as_deref(), Some("98X"));
    assert_eq!(vor.origin.source, Source::OpenAip);

    let ndb = &records[1];
    assert_eq!(ndb.kind, NavaidKind::Ndb);
    assert_eq!(ndb.frequency.unwrap().as_khz(), 372);
    assert_eq!(ndb.frequency.unwrap().to_string(), "372 kHz");
    assert_eq!(ndb.elevation, None);
    assert_eq!(ndb.channel, None);

    assert_eq!(records[2].kind, NavaidKind::Unknown);
    assert_eq!(records[2].frequency, None);
    assert_eq!(
        issue_for(&issues, "test-nav-03").severity,
        Severity::Warning
    );
    assert_eq!(
        issue_for(&issues, "test-nav-04").severity,
        Severity::Blocking
    );
    assert_eq!(
        issue_for(&issues, "test-nav-05").severity,
        Severity::Blocking
    );
    assert_eq!(issues.len(), 3);
}

/// NAV-001: Hindernisse mit Fußhöhe, Höhe über Grund und Höhe der Spitze;
/// die Höhe über Grund darf fehlen.
#[test]
fn nav_001_obstacles() {
    let Import { records, issues } = openaip::obstacles(OBSTACLES, as_of()).unwrap();
    assert_eq!(records.len(), 4);

    let turbine = &records[0];
    assert_eq!(turbine.kind, ObstacleKind::WindTurbine);
    assert_eq!(turbine.name, None);
    assert_eq!(turbine.position, ll(52.31, 10.71));
    assert!((turbine.base_elevation.as_m() - 80.0).abs() < 1e-9);
    assert!((turbine.height.unwrap().as_m() - 150.0).abs() < 1e-9);
    assert!((turbine.top().unwrap().as_m() - 230.0).abs() < 1e-9);
    assert_eq!(turbine.origin.record_id, "test-obs-01");

    let chimney = &records[1];
    assert_eq!(chimney.kind, ObstacleKind::Chimney);
    assert_eq!(chimney.name.as_deref(), Some("TESTWERK SCHORNSTEIN"));
    assert!((chimney.top().unwrap().as_m() - 183.0).abs() < 1e-9);

    assert_eq!(records[2].kind, ObstacleKind::Unknown);
    assert_eq!(
        issue_for(&issues, "test-obs-03").kind,
        IssueKind::UnknownCode
    );
    // Eine Höhe „über dem Meer“ statt über Grund wird nicht umgedeutet.
    assert_eq!(
        issue_for(&issues, "test-obs-04").severity,
        Severity::Blocking
    );
    // Ein Hindernis ohne Höhenangabe bleibt im Bestand; seine Höhe ist
    // unbekannt und wird nicht geraten. In echten Daten ist das die Mehrheit.
    let unknown_height = &records[3];
    assert_eq!(unknown_height.origin.record_id, "test-obs-05");
    assert_eq!(unknown_height.height, None);
    assert_eq!(unknown_height.top(), None);
    assert!((unknown_height.base_elevation.as_m() - 50.0).abs() < 1e-9);
    assert_eq!(issues.len(), 2);
}

/// NAV-001: Meldepunkte.
#[test]
fn nav_001_reporting_points() {
    let Import { records, issues } = openaip::reporting_points(REPORTING_POINTS, as_of()).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].name, "NOVEMBER 1");
    assert!(records[0].compulsory);
    assert_eq!(records[0].position, ll(52.55, 10.45));
    assert_eq!(records[1].name, "WHISKEY");
    assert!(!records[1].compulsory);
    assert_eq!(issue_for(&issues, "test-rep-03").kind, IssueKind::Malformed);
    assert_eq!(
        issue_for(&issues, "test-rep-04").kind,
        IssueKind::InvalidGeometry
    );
    assert!(!is_publishable(&issues));
}

/// NAV-001: Die Antwort einer Listenabfrage und das nackte Array werden
/// gleich gelesen; alles andere ist ein Fehler für die ganze Datei.
#[test]
fn nav_001_file_forms() {
    let page = openaip::navaids(NAVAIDS, as_of()).unwrap();
    let value: serde_json::Value = serde_json::from_str(NAVAIDS).unwrap();
    let plain = serde_json::to_string(&value["items"]).unwrap();
    assert_eq!(openaip::navaids(&plain, as_of()).unwrap(), page);

    let empty = openaip::airspaces("[]", as_of()).unwrap();
    assert!(empty.records.is_empty() && empty.issues.is_empty());
    let empty_page = openaip::airspaces(r#"{"items": []}"#, as_of()).unwrap();
    assert!(empty_page.records.is_empty());

    for broken in [
        "",
        "kein JSON",
        "{}",
        r#"{"items": 5}"#,
        "42",
        r#"{"data": []}"#,
    ] {
        assert!(
            matches!(
                openaip::airspaces(broken, as_of()),
                Err(NavdataError::Format { .. })
            ),
            "{broken}"
        );
    }
    let error = openaip::airports("{", as_of()).unwrap_err().to_string();
    assert!(error.contains("openAIP-Flugplätze"), "{error}");
}

// ---------------------------------------------------------------------------
// NAV-004 Datenprüfungen
// ---------------------------------------------------------------------------

/// NAV-004: Offene Polygone, Löcher, verkehrte und unsinnige Grenzen und
/// unbrauchbare Geometrien werden nicht übernommen und stoppen die
/// Veröffentlichung.
#[test]
fn nav_004_import_rejects_broken_airspaces() {
    let Import { records, issues } = openaip::airspaces(AIRSPACES, as_of()).unwrap();
    assert!(!is_publishable(&issues));

    let expected = [
        ("test-asp-20", IssueKind::OpenPolygon),
        ("test-asp-21", IssueKind::UnsupportedGeometry),
        ("test-asp-22", IssueKind::UnsupportedGeometry),
        ("test-asp-23", IssueKind::InvalidVerticalLimits),
        ("test-asp-24", IssueKind::InvalidVerticalLimits),
        ("test-asp-25", IssueKind::InvalidGeometry),
        ("test-asp-26", IssueKind::Malformed),
        ("test-asp-27", IssueKind::InvalidGeometry),
        ("test-asp-28", IssueKind::InvalidVerticalLimits),
        ("test-asp-29", IssueKind::InvalidVerticalLimits),
        ("test-asp-31", IssueKind::Malformed),
        ("test-asp-32", IssueKind::Malformed),
    ];
    for (record_id, kind) in expected {
        let issue = issue_for(&issues, record_id);
        assert_eq!(issue.kind, kind, "{record_id}: {issue}");
        assert_eq!(issue.severity, Severity::Blocking, "{record_id}");
        assert!(!issue.detail.is_empty());
        assert!(
            records.iter().all(|a| a.origin.record_id != record_id),
            "{record_id} wurde trotzdem übernommen"
        );
    }
    // Der Datensatz ohne Kennung ist ebenfalls gemeldet.
    let nameless = issue_for(&issues, "");
    assert_eq!(nameless.kind, IssueKind::Malformed);
    assert_eq!(nameless.name, "TEST OHNE KENNUNG");

    let text = issue_for(&issues, "test-asp-20").to_string();
    assert!(
        text.starts_with("STOPP: openAIP „TEST OFFEN“ (test-asp-20)"),
        "{text}"
    );
}

/// Ein sauberer Bestand aus den Beispieldateien, ohne die kaputten Datensätze.
fn clean_data() -> NavData {
    NavData {
        airspaces: openaip::airspaces(AIRSPACES, as_of()).unwrap().records,
        airports: openaip::airports(AIRPORTS, as_of()).unwrap().records,
        navaids: openaip::navaids(NAVAIDS, as_of()).unwrap().records,
        obstacles: openaip::obstacles(OBSTACLES, as_of()).unwrap().records,
        reporting_points: openaip::reporting_points(REPORTING_POINTS, as_of())
            .unwrap()
            .records,
    }
}

/// NAV-004: Ein sauberer Bestand besteht die Prüfung; Hinweise allein stoppen
/// die Veröffentlichung nicht.
#[test]
fn nav_004_clean_data_is_publishable() {
    let issues = check(&clean_data(), &CheckLimits::default());
    assert!(issues.is_empty(), "{issues:?}");
    assert!(is_publishable(&issues));

    let warnings: Vec<Issue> = openaip::navaids(NAVAIDS, as_of())
        .unwrap()
        .issues
        .into_iter()
        .filter(|i| i.severity == Severity::Warning)
        .collect();
    assert!(!warnings.is_empty());
    assert!(is_publishable(&warnings));
    assert!(warnings[0].to_string().starts_with("Hinweis:"));
    assert!(Severity::Blocking > Severity::Warning);
}

/// NAV-004: Doppelte Objekte stoppen die Veröffentlichung: dieselbe Kennung
/// zweimal oder derselbe Inhalt unter zwei Kennungen.
#[test]
fn nav_004_duplicates_block_publication() {
    let clean = clean_data();

    // Dieselbe Kennung zweimal, je Objektart.
    let mut data = clean.clone();
    data.airspaces.push(clean.airspaces[0].clone());
    data.airports.push(clean.airports[0].clone());
    data.navaids.push(clean.navaids[0].clone());
    data.obstacles.push(clean.obstacles[0].clone());
    data.reporting_points
        .push(clean.reporting_points[0].clone());
    let issues = check(&data, &CheckLimits::default());
    assert!(!is_publishable(&issues));
    assert!(
        issues
            .iter()
            .all(|i| i.kind == IssueKind::Duplicate && i.severity == Severity::Blocking)
    );
    for record_id in [
        "test-asp-01",
        "test-apt-01",
        "test-nav-01",
        "test-obs-01",
        "test-rep-01",
    ] {
        assert!(
            issues
                .iter()
                .any(|i| i.record_id == record_id && i.detail.contains("Kennung")),
            "{record_id}"
        );
    }

    // Derselbe Inhalt unter anderer Kennung.
    let renamed = |origin: &Origin| Origin {
        record_id: format!("{}-kopie", origin.record_id),
        ..origin.clone()
    };
    let mut data = clean.clone();
    let mut airspace = clean.airspaces[0].clone();
    airspace.origin = renamed(&airspace.origin);
    data.airspaces.push(airspace);
    let mut airport = clean.airports[0].clone();
    airport.origin = renamed(&airport.origin);
    airport.name = "ANDERER NAME".to_owned();
    data.airports.push(airport);
    let mut navaid = clean.navaids[0].clone();
    navaid.origin = renamed(&navaid.origin);
    data.navaids.push(navaid);
    let mut obstacle = clean.obstacles[0].clone();
    obstacle.origin = renamed(&obstacle.origin);
    data.obstacles.push(obstacle);
    let mut point = clean.reporting_points[0].clone();
    point.origin = renamed(&point.origin);
    data.reporting_points.push(point);
    let issues = check(&data, &CheckLimits::default());
    assert_eq!(issues.len(), 5, "{issues:?}");
    for (record_id, what) in [
        ("test-asp-01-kopie", "Luftraum"),
        ("test-apt-01-kopie", "ICAO-Kennung"),
        ("test-nav-01-kopie", "Navaid"),
        ("test-obs-01-kopie", "Hindernis"),
        ("test-rep-01-kopie", "Meldepunkt"),
    ] {
        let issue = issue_for(&issues, record_id);
        assert_eq!(issue.kind, IssueKind::Duplicate);
        assert!(issue.detail.starts_with(what), "{issue}");
        assert!(issue.detail.contains(record_id.trim_end_matches("-kopie")));
    }

    // Gleicher Name, aber andere Grenzen oder andere Lage: kein Duplikat.
    let mut data = clean.clone();
    let mut upper_layer = clean.airspaces[0].clone();
    upper_layer.origin = renamed(&upper_layer.origin);
    upper_layer.shape = AirspaceShape::new(
        upper_layer.shape.corners().to_vec(),
        VerticalBounds::new(
            VerticalLimit::Amsl(amsl(2500.0)),
            VerticalLimit::Amsl(amsl(4500.0)),
        )
        .unwrap(),
    )
    .unwrap();
    data.airspaces.push(upper_layer);
    let mut second_turbine = clean.obstacles[0].clone();
    second_turbine.origin = renamed(&second_turbine.origin);
    second_turbine.position = ll(52.3105, 10.71);
    data.obstacles.push(second_turbine);
    assert!(check(&data, &CheckLimits::default()).is_empty());
}

/// NAV-004: Unplausible Höhen stoppen die Veröffentlichung.
#[test]
fn nav_004_implausible_altitudes_block_publication() {
    let clean = clean_data();
    let limits = CheckLimits::default();
    let implausible = |data: &NavData| -> Vec<Issue> {
        let issues = check(data, &limits);
        assert!(
            issues
                .iter()
                .all(|i| i.kind == IssueKind::ImplausibleAltitude
                    && i.severity == Severity::Blocking)
        );
        issues
    };

    // Luftraumgrenzen: FL999 als Ersatz für „unbegrenzt“, 99 999 ft, negative Höhe AGL.
    for (lower, upper) in [
        (
            VerticalLimit::Ground,
            VerticalLimit::FlightLevel(FlightLevel::new(999)),
        ),
        (VerticalLimit::Ground, VerticalLimit::Amsl(amsl(99_999.0))),
        (
            VerticalLimit::Agl(agl(-500.0)),
            VerticalLimit::Amsl(amsl(2500.0)),
        ),
        (
            VerticalLimit::Amsl(amsl(-2000.0)),
            VerticalLimit::Amsl(amsl(2500.0)),
        ),
        (VerticalLimit::Ground, VerticalLimit::Agl(agl(70_000.0))),
    ] {
        let mut data = clean.clone();
        let airspace = &mut data.airspaces[0];
        airspace.shape = AirspaceShape::new(
            airspace.shape.corners().to_vec(),
            VerticalBounds::new(lower, upper).unwrap(),
        )
        .unwrap();
        let issues = implausible(&data);
        assert_eq!(issues.len(), 1, "{lower} bis {upper}: {issues:?}");
        assert_eq!(issues[0].record_id, "test-asp-01");
    }
    // Auch die zusätzlichen Grenzen werden geprüft.
    let mut data = clean.clone();
    data.airspaces[0].upper_maximum = Some(VerticalLimit::FlightLevel(FlightLevel::new(800)));
    assert_eq!(implausible(&data).len(), 1);
    // „Unbegrenzt“ und FL660 sind in Ordnung.
    let mut data = clean.clone();
    data.airspaces[0].shape = AirspaceShape::new(
        data.airspaces[0].shape.corners().to_vec(),
        VerticalBounds::new(
            VerticalLimit::FlightLevel(FlightLevel::new(660)),
            VerticalLimit::Unlimited,
        )
        .unwrap(),
    )
    .unwrap();
    assert!(check(&data, &limits).is_empty());

    // Platzhöhe: Meter und Fuß verwechselt oder Vorzeichenfehler.
    for meters in [-600.0, 7000.0] {
        let mut data = clean.clone();
        data.airports[0].elevation = Some(AltitudeAmsl::from_m(meters).unwrap());
        assert_eq!(implausible(&data).len(), 1, "{meters} m");
    }
    let mut data = clean.clone();
    data.navaids[0].elevation = Some(AltitudeAmsl::from_m(9000.0).unwrap());
    assert_eq!(implausible(&data).len(), 1);

    // Hindernisse: Höhe null, negativ oder höher als jedes Bauwerk; Fuß im Nirgendwo.
    for meters in [0.0, -5.0, 1500.0] {
        let mut data = clean.clone();
        data.obstacles[0].height = Some(HeightAgl::from_m(meters).unwrap());
        assert_eq!(implausible(&data).len(), 1, "{meters} m");
    }
    let mut data = clean.clone();
    data.obstacles[0].base_elevation = AltitudeAmsl::from_m(-1000.0).unwrap();
    assert_eq!(implausible(&data).len(), 1);
    // Eine unbekannte Höhe ist kein Mangel; zwei Hindernisse ohne Höhe an
    // derselben Stelle sind trotzdem ein Duplikat.
    let mut data = clean.clone();
    data.obstacles[0].height = None;
    assert!(check(&data, &limits).is_empty());
    let mut twin = data.obstacles[0].clone();
    twin.origin.record_id = "zwilling".to_owned();
    data.obstacles.push(twin);
    let issues = check(&data, &limits);
    assert_eq!(issues.len(), 1);
    assert_eq!(issues[0].kind, IssueKind::Duplicate);

    // Engere Grenzen lassen sich vorgeben, z.B. für ein Paket nur für Deutschland.
    let germany = CheckLimits {
        max_ground_ft: 9800.0,
        ..CheckLimits::default()
    };
    let mut data = clean.clone();
    data.airports[0].elevation = Some(AltitudeAmsl::from_m(3500.0).unwrap());
    assert!(check(&data, &limits).is_empty());
    assert_eq!(check(&data, &germany).len(), 1);
}

// ---------------------------------------------------------------------------
// NAV-003 Quellenkonflikte
// ---------------------------------------------------------------------------

fn origin(source: Source, record_id: &str) -> Origin {
    Origin {
        source,
        record_id: record_id.to_owned(),
        as_of: as_of(),
    }
}

fn airport(source: Source, id: &str, icao: Option<&str>, name: &str, position: LatLon) -> Airport {
    Airport {
        name: name.to_owned(),
        icao: icao.map(str::to_owned),
        kind: AirportKind::AirfieldCivil,
        position,
        elevation: Some(amsl(150.0)),
        runways: Vec::new(),
        frequencies: vec![Frequency {
            frequency: RadioFrequency::from_mhz(122.505).unwrap(),
            kind: FrequencyKind::Information,
            name: "INFO".to_owned(),
            primary: true,
        }],
        ppr: false,
        private_use: false,
        origin: origin(source, id),
    }
}

fn navaid(source: Source, id: &str, identifier: &str, mhz: f64, position: LatLon) -> Navaid {
    Navaid {
        identifier: identifier.to_owned(),
        name: identifier.to_owned(),
        kind: NavaidKind::Vor,
        position,
        elevation: None,
        frequency: Some(RadioFrequency::from_mhz(mhz).unwrap()),
        channel: None,
        origin: origin(source, id),
    }
}

fn reporting_point(
    source: Source,
    id: &str,
    name: &str,
    compulsory: bool,
    position: LatLon,
) -> ReportingPoint {
    ReportingPoint {
        name: name.to_owned(),
        compulsory,
        position,
        airports: Vec::new(),
        origin: origin(source, id),
    }
}

fn airspace(
    source: Source,
    id: &str,
    name: &str,
    class: AirspaceClass,
    upper_ft: f64,
    corners: &[(f64, f64)],
) -> Airspace {
    let corners: Vec<LatLon> = corners.iter().map(|(lat, lon)| ll(*lat, *lon)).collect();
    Airspace {
        name: name.to_owned(),
        class,
        kind: AirspaceKind::Ctr,
        shape: AirspaceShape::new(
            corners,
            VerticalBounds::new(VerticalLimit::Ground, VerticalLimit::Amsl(amsl(upper_ft)))
                .unwrap(),
        )
        .unwrap(),
        lower_minimum: None,
        upper_maximum: None,
        activation: Activation::default(),
        active_from: None,
        active_until: None,
        frequencies: Vec::new(),
        origin: origin(source, id),
    }
}

const BOX: [(f64, f64); 4] = [(52.0, 10.0), (52.0, 10.2), (52.1, 10.2), (52.1, 10.0)];

fn obstacle(source: Source, id: &str) -> Obstacle {
    Obstacle {
        name: None,
        kind: ObstacleKind::Tower,
        position: ll(52.0, 10.0),
        base_elevation: amsl(100.0),
        height: Some(agl(300.0)),
        origin: origin(source, id),
    }
}

/// Bestand der ersten Quelle für die Vergleiche.
fn left_data() -> NavData {
    NavData {
        airspaces: vec![airspace(
            Source::OpenAip,
            "a-1",
            "TEST CTR",
            AirspaceClass::D,
            2500.0,
            &BOX,
        )],
        airports: vec![airport(
            Source::OpenAip,
            "p-1",
            Some("XXAA"),
            "Testfeld",
            ll(52.5, 10.5),
        )],
        navaids: vec![navaid(
            Source::OpenAip,
            "n-1",
            "TST",
            115.15,
            ll(52.3, 10.7),
        )],
        obstacles: vec![obstacle(Source::OpenAip, "o-1")],
        reporting_points: vec![reporting_point(
            Source::OpenAip,
            "r-1",
            "November 1",
            true,
            ll(52.55, 10.45),
        )],
    }
}

/// Derselbe Bestand aus der zweiten Quelle, mit eigenen Kennungen und leicht
/// anderer Schreibweise.
fn right_data() -> NavData {
    NavData {
        airspaces: vec![airspace(
            Source::OpenFlightmaps,
            "A1",
            "Test-CTR",
            AirspaceClass::D,
            2500.0,
            &BOX,
        )],
        airports: vec![airport(
            Source::OpenFlightmaps,
            "P1",
            Some("xxaa"),
            "TESTFELD NORD",
            ll(52.5, 10.5),
        )],
        navaids: vec![navaid(
            Source::OpenFlightmaps,
            "N1",
            "tst",
            115.15,
            ll(52.3, 10.7),
        )],
        obstacles: Vec::new(),
        reporting_points: vec![reporting_point(
            Source::OpenFlightmaps,
            "R1",
            "NOVEMBER 1",
            true,
            ll(52.55, 10.45),
        )],
    }
}

/// NAV-003: Stimmen zwei Quellen überein, bleibt das Protokoll leer, auch bei
/// anderer Schreibweise der Namen und kleinen Abweichungen in der Lage.
#[test]
fn nav_003_agreeing_sources_have_no_conflicts() {
    let tolerances = ConflictTolerances::default();
    assert!(find_conflicts(&left_data(), &right_data(), &tolerances).is_empty());

    let mut right = right_data();
    right.airports[0].position = ll(52.5005, 10.5); // rund 55 m
    right.airports[0].elevation = Some(amsl(160.0));
    right.navaids[0].position = ll(52.3003, 10.7); // rund 33 m
    right.airspaces[0] = airspace(
        Source::OpenFlightmaps,
        "A1",
        "Test-CTR",
        AirspaceClass::D,
        2500.0,
        &[
            (52.0003, 10.0),
            (52.0, 10.2),
            (52.1, 10.2),
            (52.1, 10.0),
            (52.05, 10.0),
        ],
    );
    let log = find_conflicts(&left_data(), &right, &tolerances);
    assert!(log.is_empty(), "{log:?}");

    // Eine Quelle ohne Hindernisse widerspricht keiner anderen.
    assert!(left_data().obstacles.len() == 1 && right_data().obstacles.is_empty());
}

/// NAV-003: Jeder Widerspruch landet mit beiden Angaben und beiden Herkünften
/// im Protokoll.
#[test]
fn nav_003_conflicts_are_logged_with_both_sides() {
    let tolerances = ConflictTolerances::default();
    let mut right = right_data();
    right.airports[0].position = ll(52.505, 10.5); // rund 550 m
    right.airports[0].elevation = Some(amsl(190.0));
    right.airports[0].frequencies[0].frequency = RadioFrequency::from_mhz(123.655).unwrap();
    right.navaids[0].frequency = Some(RadioFrequency::from_mhz(116.2).unwrap());
    right.navaids[0].position = ll(52.31, 10.7);
    right.reporting_points[0].compulsory = false;
    right.reporting_points[0].position = ll(52.56, 10.45);
    right.airspaces[0] = airspace(
        Source::OpenFlightmaps,
        "A1",
        "Test-CTR",
        AirspaceClass::C,
        3500.0,
        &[(52.0, 10.0), (52.0, 10.25), (52.1, 10.25), (52.1, 10.0)],
    );

    let log = find_conflicts(&left_data(), &right, &tolerances);
    let fields = |subject: &str| -> Vec<ConflictField> {
        log.iter()
            .filter(|c| c.subject.starts_with(subject))
            .map(|c| c.field)
            .collect()
    };
    assert_eq!(
        fields("Flugplatz XXAA"),
        [
            ConflictField::Position,
            ConflictField::Elevation,
            ConflictField::Frequency
        ]
    );
    assert_eq!(
        fields("Navaid TST"),
        [ConflictField::Position, ConflictField::Frequency]
    );
    assert_eq!(
        fields("Meldepunkt November 1"),
        [ConflictField::Position, ConflictField::Compulsory]
    );
    assert_eq!(
        fields("Luftraum TEST CTR"),
        [
            ConflictField::Class,
            ConflictField::UpperLimit,
            ConflictField::Boundary
        ]
    );
    assert_eq!(log.len(), 10);

    for conflict in &log {
        let (left_origin, left_value) = conflict.left.as_ref().unwrap();
        let (right_origin, right_value) = conflict.right.as_ref().unwrap();
        assert_eq!(left_origin.source, Source::OpenAip);
        assert_eq!(right_origin.source, Source::OpenFlightmaps);
        assert!(!left_value.is_empty() && !right_value.is_empty());
        let line = conflict.to_string();
        assert!(
            line.contains("openAIP") && line.contains("open flightmaps"),
            "{line}"
        );
    }
    let upper = log
        .iter()
        .find(|c| c.field == ConflictField::UpperLimit)
        .unwrap();
    assert_eq!(upper.left.as_ref().unwrap().1, "2500 ft AMSL");
    assert_eq!(upper.right.as_ref().unwrap().1, "3500 ft AMSL");
    assert_eq!(upper.left.as_ref().unwrap().0.record_id, "a-1");
    assert_eq!(upper.right.as_ref().unwrap().0.record_id, "A1");

    // Der Vergleich ändert keinen der beiden Bestände und wählt keine Seite.
    assert_eq!(right.airspaces[0].class, AirspaceClass::C);
    assert_eq!(left_data().airspaces[0].class, AirspaceClass::D);
}

/// NAV-003: Auch die Untergrenze wird verglichen.
#[test]
fn nav_003_lower_limit_conflict() {
    let mut right = right_data();
    right.airspaces[0].shape = AirspaceShape::new(
        right.airspaces[0].shape.corners().to_vec(),
        VerticalBounds::new(
            VerticalLimit::Agl(agl(1000.0)),
            VerticalLimit::Amsl(amsl(2500.0)),
        )
        .unwrap(),
    )
    .unwrap();
    let log = find_conflicts(&left_data(), &right, &ConflictTolerances::default());
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].field, ConflictField::LowerLimit);
    assert_eq!(log[0].left.as_ref().unwrap().1, "GND");
    assert_eq!(log[0].right.as_ref().unwrap().1, "1000 ft AGL");
}

/// NAV-003: Ein Objekt, das nur eine Quelle kennt, ist ebenfalls ein Eintrag.
#[test]
fn nav_003_objects_missing_in_one_source() {
    let tolerances = ConflictTolerances::default();
    let mut left = left_data();
    let mut right = right_data();
    left.airports.push(airport(
        Source::OpenAip,
        "p-2",
        None,
        "Nur links",
        ll(53.0, 11.0),
    ));
    right.airports.push(airport(
        Source::OpenFlightmaps,
        "P2",
        Some("XXBB"),
        "Nur rechts",
        ll(51.0, 9.0),
    ));
    // Gleiche Kennung, aber 300 km entfernt: nicht dasselbe Objekt.
    right.navaids[0].position = ll(49.6, 10.7);
    right.reporting_points.push(reporting_point(
        Source::OpenFlightmaps,
        "R2",
        "Whiskey",
        false,
        ll(52.4, 10.3),
    ));
    right.airspaces.push(airspace(
        Source::OpenFlightmaps,
        "A2",
        "Test TMZ",
        AirspaceClass::E,
        4500.0,
        &BOX,
    ));

    let log = find_conflicts(&left, &right, &tolerances);
    assert!(
        log.iter().all(|c| c.field == ConflictField::Missing),
        "{log:?}"
    );
    let only_left: Vec<&str> = log
        .iter()
        .filter(|c| c.right.is_none())
        .map(|c| c.subject.as_str())
        .collect();
    let only_right: Vec<&str> = log
        .iter()
        .filter(|c| c.left.is_none())
        .map(|c| c.subject.as_str())
        .collect();
    assert_eq!(only_left, ["Flugplatz Nur links", "Navaid TST (Vor)"]);
    assert_eq!(
        only_right,
        [
            "Flugplatz XXBB",
            "Navaid tst (Vor)",
            "Meldepunkt Whiskey",
            "Luftraum Test TMZ (Ctr)"
        ]
    );
    assert!(log[0].to_string().contains("fehlt"));
}

/// NAV-003: Gleichnamige Objekte werden dem jeweils nächstgelegenen
/// zugeordnet, nicht dem erstbesten.
#[test]
fn nav_003_same_name_pairs_by_distance() {
    let left = NavData {
        reporting_points: vec![
            reporting_point(Source::OpenAip, "r-1", "Sierra", true, ll(52.0, 10.0)),
            reporting_point(Source::OpenAip, "r-2", "Sierra", true, ll(52.05, 10.0)),
        ],
        ..NavData::default()
    };
    let right = NavData {
        reporting_points: vec![
            reporting_point(
                Source::OpenFlightmaps,
                "R2",
                "SIERRA",
                true,
                ll(52.0501, 10.0),
            ),
            reporting_point(
                Source::OpenFlightmaps,
                "R1",
                "SIERRA",
                true,
                ll(52.0001, 10.0),
            ),
        ],
        ..NavData::default()
    };
    assert!(find_conflicts(&left, &right, &ConflictTolerances::default()).is_empty());
}

// ---------------------------------------------------------------------------
// Bausteine des Modells
// ---------------------------------------------------------------------------

/// Datenstand: gültige und ungültige Kalendertage, Schreibweise JJJJ-MM-TT.
#[test]
fn model_calendar_date() {
    let date = CalendarDate::parse("2026-11-28").unwrap();
    assert_eq!(date, as_of());
    assert_eq!((date.year(), date.month(), date.day()), (2026, 11, 28));
    assert_eq!(date.to_string(), "2026-11-28");
    assert_eq!(
        CalendarDate::new(2026, 1, 5).unwrap().to_string(),
        "2026-01-05"
    );
    assert!(CalendarDate::new(2028, 2, 29).is_ok());
    assert!(CalendarDate::new(2026, 2, 29).is_err());
    assert!(CalendarDate::new(2100, 2, 29).is_err());
    assert!(CalendarDate::new(2026, 13, 1).is_err());
    assert!(CalendarDate::new(2026, 0, 1).is_err());
    assert!(CalendarDate::new(2026, 4, 31).is_err());
    assert!(CalendarDate::new(2026, 4, 0).is_err());
    for text in [
        "",
        "2026",
        "2026-11",
        "2026-11-28-1",
        "26-11-28",
        "2026-1-5",
        "2026-11-2x",
        "28.11.2026",
    ] {
        assert!(
            matches!(
                CalendarDate::parse(text),
                Err(NavdataError::InvalidDate { .. })
            ),
            "{text}"
        );
    }
    assert!(CalendarDate::new(2026, 11, 28).unwrap() > CalendarDate::new(2026, 10, 30).unwrap());
    assert!(CalendarDate::new(2027, 1, 1).unwrap() > CalendarDate::new(2026, 12, 31).unwrap());
}

/// Zeitpunkte in UTC: Schreibweise, Reihenfolge und ungültige Eingaben.
#[test]
fn model_utc_time() {
    let time = UtcTime::parse("2026-06-15T02:00:00.000Z").unwrap();
    assert_eq!(time, UtcTime::parse("2026-06-15T02:00:00Z").unwrap());
    assert_eq!(time.to_string(), "2026-06-15T02:00:00Z");
    assert_eq!(time.date(), CalendarDate::new(2026, 6, 15).unwrap());
    assert_eq!(UtcTime::new(time.date(), 2, 0, 0).unwrap(), time);
    assert!(UtcTime::parse("2026-06-15T02:00:01Z").unwrap() > time);
    assert!(UtcTime::parse("2026-06-14T23:59:59Z").unwrap() < time);
    assert!(UtcTime::parse("2027-01-01T00:00:00Z").unwrap() > time);
    for text in [
        "",
        "bald",
        "2026-06-15",
        "2026-06-15T02:00:00",
        "2026-06-15T02:00:00+02:00",
        "2026-06-15T24:00:00Z",
        "2026-06-15T02:60:00Z",
        "2026-06-15T02:00:60Z",
        "2026-06-15T2:00:00Z",
        "2026-06-15T02:00Z",
        "2026-06-15T02:00:00.Z",
        "2026-06-15T02:00:00.1x3Z",
        "2026-02-30T02:00:00Z",
        "2026-06-15 02:00:00Z",
    ] {
        assert!(
            matches!(UtcTime::parse(text), Err(NavdataError::InvalidDate { .. })),
            "{text}"
        );
    }
    assert!(UtcTime::new(time.date(), 24, 0, 0).is_err());
}

/// Funkfrequenzen: exakt in Kilohertz, auch im 8,33-kHz-Raster.
#[test]
fn model_radio_frequency() {
    let frequency = RadioFrequency::from_mhz(118.505).unwrap();
    assert_eq!(frequency.as_khz(), 118_505);
    assert!((frequency.as_mhz() - 118.505).abs() < 1e-9);
    assert_eq!(frequency.to_string(), "118.505 MHz");
    assert_eq!(
        RadioFrequency::from_khz(372.0).unwrap().to_string(),
        "372 kHz"
    );
    assert_eq!(RadioFrequency::from_mhz(134.675).unwrap().as_khz(), 134_675);
    assert!(RadioFrequency::from_mhz(118.0).unwrap() < frequency);
    for bad in [0.0, -1.0, f64::NAN, f64::INFINITY, 5000.0] {
        assert!(
            matches!(
                RadioFrequency::from_mhz(bad),
                Err(NavdataError::InvalidFrequency { .. })
            ),
            "{bad}"
        );
    }
    assert_eq!(Source::OpenAip.to_string(), "openAIP");
    assert_eq!(Source::OpenFlightmaps.to_string(), "open flightmaps");
    let error = NavdataError::InvalidFrequency {
        input: "x".to_owned(),
    };
    assert!(error.to_string().contains("Frequenz"));
    let _: &dyn std::error::Error = &error;
}
