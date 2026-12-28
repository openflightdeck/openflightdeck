//! Nachweise für M5 in `docs/parity.md`, soweit sie im Kern liegen: MAP-002
//! (Ausrichtung), MAP-003 (Was ist hier), MAP-004 (Positionsverlust) und
//! MAP-005 (Datenstand sichtbar).
//!
//! Lufträume und Flugplätze sind der echte Export von openAIP für DE vom
//! 28.11.2026 aus `fixtures/openaip/` (CC BY-NC 4.0). Die erwarteten
//! Lufträume am Flughafen Berlin Brandenburg stammen aus einer eigenen
//! Rechnung über die rohen Ecken des Exports, Entfernung und Peilung aus
//! GeographicLib; kein Mensch hat sie gegen die ICAO-Karte geprüft. Karte,
//! Luftfahrtlayer, Schummerung und Gelände in den Testpaketen sind erfunden.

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
use ofd_core::moving_map::{DataNotice, PositionNotice};
use ofd_core::{
    BriefingTopic, Clock, Command, Core, CoreError, DisplayState, InspectMap, Inspection, Layer,
    Message, MessageKind, MessageTone, Orientation, Outcome, PackageKind, Page, Phase, PlanRoute,
    PlanStep, PlanView, Sheet, SheetHeight, SheetSpace, Theme, ThemeChoice, WaypointRef,
    fields_over_sheet, fit, fit_over_sheet, labels, room_over_sheet,
};
use ofd_flight::{PositionError, PositionFix};
use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, Manifest, NavData, NavStore, PackageSource, TerrainBuilder, TerrainTile, openaip,
    public_key, sign_package,
};
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};
use serde_json::Value;

/// Geheimer Testschlüssel; schützt nichts.
const TEST_KEY: [u8; 32] = [5; 32];
/// Sekunden seit 1970 am 29.11.2026 um 10:33:52 UTC.
const UNIX_2026_11_29: f64 = 1_795_948_432.0;
const DAY_S: f64 = 86_400.0;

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

fn source(name: &str, as_of: &str, attribution: &str) -> PackageSource {
    PackageSource {
        name: name.to_owned(),
        as_of: date(as_of),
        license: "Testlizenz".to_owned(),
        attribution: attribution.to_owned(),
    }
}

fn openaip_source() -> PackageSource {
    source(
        "openAIP",
        "2026-11-28",
        "Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0",
    )
}

fn copernicus_source() -> PackageSource {
    source(
        "Copernicus DEM GLO-30",
        "2026-11-29",
        "© DLR e.V. 2010-2014 and © Airbus Defence and Space GmbH 2014-2018 provided under \
         COPERNICUS by the European Union and ESA; all rights reserved",
    )
}

/// Signiert die Dateien `files` in `directory` als Paket.
fn seal(directory: &Path, version: &str, sources: Vec<PackageSource>, files: &[&str]) {
    let manifest =
        Manifest::describe(directory, "DE", version, date("2026-11-29"), sources, files).unwrap();
    sign_package(directory, &manifest, &TEST_KEY).unwrap();
}

/// Die echte Navigationsdatenbank für DE, einmal je Testlauf gebaut.
fn navdata_file() -> &'static Path {
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    FILE.get_or_init(|| {
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("map-navdata-vorlage");
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let as_of = date("2026-11-28");
        let data = NavData {
            airspaces: openaip::airspaces(&export("asp"), as_of).unwrap().records,
            airports: openaip::airports(&export("apt"), as_of).unwrap().records,
            ..NavData::default()
        };
        let file = directory.join("navdata.sqlite");
        NavStore::create(&file, &data).unwrap();
        file
    })
}

/// Legt ein Paket der Art `kind` mit der Version `version` in `root` an.
fn add_package(root: &Path, kind: PackageKind, version: &str) -> PathBuf {
    let directory = root.join(format!("{}-de-{version}", kind.tag()));
    std::fs::create_dir_all(&directory).unwrap();
    match kind {
        PackageKind::Navdata => {
            std::fs::copy(navdata_file(), directory.join("navdata.sqlite")).unwrap();
            seal(
                &directory,
                version,
                vec![openaip_source()],
                &["navdata.sqlite"],
            );
        }
        PackageKind::AeroLayer => {
            std::fs::write(directory.join("luftfahrt.pmtiles"), b"erfundene Kacheln").unwrap();
            seal(
                &directory,
                version,
                vec![openaip_source()],
                &["luftfahrt.pmtiles"],
            );
        }
        PackageKind::BaseMap => {
            std::fs::write(directory.join("germany.pmtiles"), b"erfundene Karte").unwrap();
            seal(
                &directory,
                version,
                vec![
                    source("OpenStreetMap", "2026-11-28", "© OpenStreetMap-Mitwirkende"),
                    source("OpenMapTiles", "2026-03-28", "© OpenMapTiles"),
                ],
                &["germany.pmtiles"],
            );
        }
        PackageKind::Terrain => {
            // Ein Gradfeld um Berlin, 4 mal 4 Zellen: Zeile r von Süd und
            // Spalte c von West haben die Höhe 30 + 10·r + c Meter.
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
            builder.write(&directory.join("gelaende.ofdterr")).unwrap();
            seal(
                &directory,
                version,
                vec![copernicus_source()],
                &["gelaende.ofdterr"],
            );
        }
        PackageKind::Hillshade => {
            std::fs::write(
                directory.join("schummerung.pmtiles"),
                b"erfundene Hoehenkacheln",
            )
            .unwrap();
            seal(
                &directory,
                version,
                vec![copernicus_source()],
                &["schummerung.pmtiles"],
            );
        }
    }
    directory
}

/// Leere Ablage für einen Test.
fn fresh_root(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

/// Ablage mit allen fünf Paketen.
fn full_library(name: &str) -> PathBuf {
    let root = fresh_root(name);
    add_package(&root, PackageKind::Navdata, "2026-11-28.1");
    add_package(&root, PackageKind::AeroLayer, "2026-11-28.1");
    add_package(&root, PackageKind::BaseMap, "2026-11-28.1");
    add_package(&root, PackageKind::Terrain, "2026-11-29.1");
    add_package(&root, PackageKind::Hillshade, "2026-11-29.1");
    root
}

fn start(root: &Path) -> Core {
    Core::start_trusting(root, &[public_key(&TEST_KEY)]).unwrap()
}

/// Die Uhr `seconds` nach dem Start der App, am 29.11.2026.
fn clock(seconds: f64) -> Clock {
    Clock::from_seconds(seconds, UNIX_2026_11_29 + seconds).unwrap()
}

fn at(seconds: f64) -> Duration {
    Duration::from_secs_f64(seconds)
}

/// Fix über Schönhagen mit Kurs Ost und 100 kt.
fn fix(seconds: f64) -> PositionFix {
    PositionFix {
        position: ll(52.20389, 13.16),
        gnss_altitude: Some(AltitudeAmsl::from_ft(2500.0).unwrap()),
        track: Some(TrueCourse::from_degrees(90.0).unwrap()),
        ground_speed: Some(Speed::from_kt(100.0).unwrap()),
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: at(seconds),
    }
}

fn done(core: &mut Core, command: Command) {
    assert_eq!(core.execute(command), Ok(Outcome::Done));
}

fn inspect(core: &mut Core, position: LatLon, seconds: f64) -> Result<Inspection, CoreError> {
    let command = Command::InspectMap(InspectMap {
        position,
        radius: Distance::from_m(1500.0).unwrap(),
        clock: clock(seconds),
    });
    match core.execute(command)? {
        Outcome::Inspected(inspection) => Ok(*inspection),
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

/// Die Arten der Punkte im GeoJSON der Anzeige.
fn overlay_kinds(state: &DisplayState) -> Vec<String> {
    let overlay: Value = serde_json::from_str(&state.overlay_geojson).unwrap();
    assert_eq!(overlay["type"], "FeatureCollection");
    overlay["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|feature| feature["properties"]["kind"].as_str().unwrap().to_owned())
        .collect()
}

/// MAP-002: Die Karte zeigt mit dem Kurs über Grund nach oben oder nach
/// Norden; umgeschaltet wird mit einem Command. Ohne verlässlichen Kurs
/// bleibt sie stehen, statt zu springen.
#[test]
fn map_002_track_up_and_north_up() {
    let mut core = start(&fresh_root("map-002-ausrichtung"));
    let state = core.display(clock(0.0));
    assert_eq!(state.orientation, Orientation::TrackUp);
    assert_eq!(state.map_bearing, TrueCourse::NORTH);
    assert!(state.follow);

    done(&mut core, Command::ReportPosition(fix(1.0)));
    let state = core.display(clock(1.0));
    assert_eq!(state.map_bearing.as_degrees(), 90.0);
    assert_eq!(state.ownship.unwrap().track.unwrap().as_degrees(), 90.0);

    done(&mut core, Command::SetOrientation(Orientation::NorthUp));
    let state = core.display(clock(1.1));
    assert_eq!(state.orientation, Orientation::NorthUp);
    assert_eq!(state.map_bearing, TrueCourse::NORTH);
    // Der Kurs des Flugzeugsymbols bleibt der Kurs über Grund.
    assert_eq!(state.ownship.unwrap().track.unwrap().as_degrees(), 90.0);

    done(&mut core, Command::SetOrientation(Orientation::TrackUp));
    assert_eq!(core.display(clock(1.2)).map_bearing.as_degrees(), 90.0);

    // Neuer Kurs, die Karte dreht mit.
    let mut south = fix(2.0);
    south.track = Some(TrueCourse::from_degrees(180.0).unwrap());
    done(&mut core, Command::ReportPosition(south));
    assert_eq!(core.display(clock(2.0)).map_bearing.as_degrees(), 180.0);

    // Im Stand nennt der Empfänger beliebige Kurse: Die Karte bleibt, und
    // das Symbol hat keinen Kurs.
    let mut slow = fix(3.0);
    slow.track = Some(TrueCourse::from_degrees(10.0).unwrap());
    slow.ground_speed = Some(Speed::from_kt(4.9).unwrap());
    done(&mut core, Command::ReportPosition(slow));
    let state = core.display(clock(3.0));
    assert_eq!(state.map_bearing.as_degrees(), 180.0);
    assert_eq!(state.ownship.unwrap().track, None);

    let mut no_track = fix(4.0);
    no_track.track = None;
    done(&mut core, Command::ReportPosition(no_track));
    assert_eq!(core.display(clock(4.0)).map_bearing.as_degrees(), 180.0);

    // Auch nach dem Verlust der Position bleibt die Karte ausgerichtet.
    let state = core.display(clock(60.0));
    assert!(state.ownship.is_none());
    assert_eq!(state.map_bearing.as_degrees(), 180.0);

    done(&mut core, Command::SetFollow(false));
    assert!(!core.display(clock(60.0)).follow);
    done(&mut core, Command::SetTheme(Theme::Night.into()));
    assert_eq!(core.display(clock(60.0)).theme, Theme::Night);
}

/// MAP-002: Zwischen zwei Fixen rechnet die Anzeige die Position mit Kurs
/// und Geschwindigkeit weiter, damit sich die Karte gleichmäßig bewegt. Der
/// missweisende Kurs folgt aus dem WMM.
#[test]
fn map_002_position_moves_between_fixes() {
    let mut core = start(&fresh_root("map-002-hochrechnen"));
    done(&mut core, Command::ReportPosition(fix(10.0)));
    let start_position = core.display(clock(10.0)).ownship.unwrap().position;
    assert_eq!(start_position, ll(52.20389, 13.16));

    let later = core.display(clock(11.0)).ownship.unwrap();
    let moved = ofd_geo::inverse(start_position, later.position).unwrap();
    // 100 kt sind 51,44 m in einer Sekunde, mit Kurs Ost.
    assert!((moved.distance.as_m() - 51.444).abs() < 0.01, "{moved:?}");
    assert!((moved.initial_course.as_degrees() - 90.0).abs() < 0.01);
    assert_eq!(later.fix_age, at(1.0));
    assert!(!later.simulated);
    assert!(!later.poor_accuracy);

    // Missweisung bei Berlin Ende 2026: gut fünf Grad Ost.
    let magnetic = later.magnetic_track.unwrap().as_degrees();
    assert!((83.5..85.5).contains(&magnetic), "{magnetic}");

    // Im Stand wird nichts weitergerechnet.
    let mut parked = fix(20.0);
    parked.ground_speed = Some(Speed::from_kt(2.0).unwrap());
    parked.horizontal_accuracy = Distance::from_m(150.0).unwrap();
    done(&mut core, Command::ReportPosition(parked));
    let shown = core.display(clock(21.0)).ownship.unwrap();
    assert_eq!(shown.position, ll(52.20389, 13.16));
    assert!(shown.poor_accuracy);
}

/// MAP-003: Ein Tipp auf den Flughafen Berlin Brandenburg nennt alle
/// Lufträume dort mit Grenzen, den Flugplatz und den Weg von der eigenen
/// Position mit Entfernung, Peilung und Zeit.
#[test]
fn map_003_what_is_here() {
    let mut core = start(&full_library("map-003-was-ist-hier"));
    let eddb = ll(52.35228, 13.49726);

    // Ohne eigene Position: Lufträume und Flugplatz, aber kein Weg.
    let inspection = inspect(&mut core, eddb, 1.0).unwrap();
    assert_eq!(inspection.from_ownship, None);

    let listed: Vec<(String, &str, &str, String, String, bool)> = inspection
        .airspaces
        .iter()
        .map(|entry| {
            let airspace = &entry.airspace;
            let vertical = airspace.shape.vertical();
            (
                airspace.name.clone(),
                labels::airspace_kind(airspace.kind),
                labels::airspace_class(airspace.class),
                vertical.lower().to_string(),
                vertical.upper().to_string(),
                entry.wide_area,
            )
        })
        .collect();
    let expected = [
        ("CTR BERLIN", "CTR", "D", "GND", "2500 ft AMSL", false),
        (
            "BERLIN",
            "Sonstiger",
            "E",
            "1000 ft AGL",
            "2500 ft AGL",
            false,
        ),
        ("AREA", "Sonstiger", "E", "2500 ft AGL", "FL100", false),
        ("BERLIN", "TMA", "C", "2500 ft AMSL", "FL100", false),
        ("FIS LANGEN", "FIS-Sektor", "–", "GND", "FL100", true),
        ("EDWW", "FIR", "–", "GND", "FL245", true),
    ];
    assert_eq!(listed.len(), expected.len(), "{listed:#?}");
    for (found, wanted) in listed.iter().zip(expected) {
        assert_eq!(
            (
                found.0.as_str(),
                found.1,
                found.2,
                found.3.as_str(),
                found.4.as_str(),
                found.5
            ),
            wanted
        );
    }
    for entry in &inspection.airspaces {
        assert!(entry.valid_now);
        assert_eq!(entry.airspace.origin.as_of, date("2026-11-28"));
        assert!(!entry.airspace.origin.record_id.is_empty());
    }

    let (airport, apart) = &inspection.airports[0];
    assert_eq!(airport.icao.as_deref(), Some("EDDB"));
    assert_eq!(airport.name, "BERLIN-BRANDENBURG");
    assert!(apart.as_m() < 1.0);
    assert_eq!(airport.origin.as_of, date("2026-11-28"));
    assert!(inspection.airports.len() <= 5);

    // Die Auskunft nennt, aus welchen Daten sie stammt.
    assert_eq!(inspection.data.version, "2026-11-28.1");
    assert_eq!(inspection.data.sources[0].name, "openAIP");

    // Gelände aus dem erfundenen Testpaket: Zeile 1, Spalte 1 des Feldes.
    let terrain = inspection.terrain.unwrap();
    assert!((terrain.elevation.as_m() - 41.0).abs() < 0.01);
    assert_eq!(terrain.source, "Erfundenes Höhenmodell");
    assert_eq!(terrain.as_of, date("2026-11-29"));

    // Die Karte zeigt die Marke am Ort der Auskunft, bis sie geschlossen wird.
    let state = core.display(clock(1.0));
    assert_eq!(state.inspected, Some(eddb));
    assert_eq!(overlay_kinds(&state), ["inspected"]);
    done(&mut core, Command::ClearInspection);
    let state = core.display(clock(1.0));
    assert_eq!(state.inspected, None);
    assert!(overlay_kinds(&state).is_empty());

    // Mit eigener Position über Schönhagen: Entfernung, Peilung und Zeit,
    // verglichen mit GeographicLib (28 328,23 m, 54,2139°).
    done(&mut core, Command::ReportPosition(fix(5.0)));
    let inspection = inspect(&mut core, eddb, 5.0).unwrap();
    let way = inspection.from_ownship.unwrap();
    assert!((way.distance.as_m() - 28_328.23).abs() < 1.0, "{way:?}");
    assert!(
        (way.bearing.as_degrees() - 54.2139).abs() < 0.001,
        "{way:?}"
    );
    // Bei 100 kt sind das 550,7 Sekunden.
    assert!((way.time.unwrap().as_secs_f64() - 550.66).abs() < 0.05);
    let magnetic = way.magnetic_bearing.unwrap().as_degrees();
    assert!((47.7..49.7).contains(&magnetic), "{magnetic}");
    // Über Schönhagen liegt in den Daten das Beschränkungsgebiet ED-R12A
    // (GND bis 3500 ft): Die Karte hebt seine Grenze hervor (M7).
    assert_eq!(
        overlay_kinds(&core.display(clock(5.0))),
        ["alert-airspace", "ownship", "inspected"]
    );

    // Im Stand gibt es eine Peilung, aber keine Zeit.
    let mut parked = fix(6.0);
    parked.ground_speed = Some(Speed::from_kt(0.0).unwrap());
    done(&mut core, Command::ReportPosition(parked));
    let way = inspect(&mut core, eddb, 6.0).unwrap().from_ownship.unwrap();
    assert_eq!(way.time, None);
    assert!((way.distance.as_m() - 28_328.23).abs() < 1.0);

    // Ist die Position verloren, gibt es keinen Weg mehr.
    assert_eq!(inspect(&mut core, eddb, 60.0).unwrap().from_ownship, None);
}

/// MAP-003: Über freiem Feld gibt es keinen Flugplatz, und der Umkreis der
/// Suche bleibt in festen Grenzen, was immer die Oberfläche nennt.
#[test]
fn map_003_airport_search_radius_is_bounded() {
    let mut core = start(&full_library("map-003-umkreis"));
    // Rund 4,5 km nördlich von Schönhagen.
    let field = ll(52.2445, 13.16);
    let radius = |core: &mut Core, meters: f64| {
        let command = Command::InspectMap(InspectMap {
            position: field,
            radius: Distance::from_m(meters).unwrap(),
            clock: clock(1.0),
        });
        match core.execute(command).unwrap() {
            Outcome::Inspected(inspection) => inspection.airports,
            other => panic!("unerwartetes Ergebnis: {other:?}"),
        }
    };
    assert!(radius(&mut core, 1500.0).is_empty());
    let near = radius(&mut core, 5000.0);
    assert_eq!(near[0].0.icao.as_deref(), Some("EDAZ"));
    assert!((near[0].1.as_m() - 4513.0).abs() < 20.0, "{:?}", near[0].1);
    // Ein winziger Umkreis wird auf 200 m angehoben, ein riesiger auf 20 km
    // begrenzt, und es bleiben höchstens fünf Plätze.
    assert!(radius(&mut core, 0.0).is_empty());
    let far = radius(&mut core, 1.0e9);
    assert_eq!(far.len(), 5);
    assert!(far.iter().all(|(_, apart)| apart.as_m() <= 20_000.0));
    assert!(far.windows(2).all(|pair| pair[0].1 <= pair[1].1));
}

/// MAP-003: Ohne Navigationsdaten gibt es keine Auskunft, und das wird
/// gesagt statt einer leeren Liste.
#[test]
fn map_003_no_answer_without_navdata() {
    let mut core = start(&fresh_root("map-003-ohne-daten"));
    assert_eq!(
        inspect(&mut core, ll(52.35228, 13.49726), 1.0),
        Err(CoreError::NoNavdata)
    );
    assert_eq!(core.display(clock(1.0)).inspected, None);
    assert_eq!(
        core.execute(Command::DescribeData),
        Err(CoreError::NoNavdata)
    );
}

/// MAP-004: Ohne gültige Position gibt es kein Flugzeugsymbol und dafür
/// einen Hinweis. Der Verlust zeigt sich 1,8 Sekunden nach dem letzten Fix;
/// mit dem Anzeigetakt der App von 0,1 Sekunden also innerhalb von zwei
/// Sekunden.
#[test]
fn map_004_symbol_disappears_and_notice_appears() {
    let mut core = start(&fresh_root("map-004-positionsverlust"));

    let state = core.display(clock(0.5));
    assert!(state.ownship.is_none());
    assert_eq!(state.position_notice, Some(PositionNotice::Waiting));
    assert_eq!(state.last_fix_age, None);
    assert!(overlay_kinds(&state).is_empty());

    done(&mut core, Command::ReportPosition(fix(10.0)));
    // Die App fragt alle 0,1 s. Bis 1,7 s nach dem Fix gilt die Position,
    // ab 1,8 s nicht mehr.
    for tick in 0..=40 {
        let seconds = 10.0 + f64::from(tick) * 0.1;
        let state = core.display(clock(seconds));
        let valid = tick < 18;
        assert_eq!(state.ownship.is_some(), valid, "{seconds}");
        assert_eq!(
            state.position_notice,
            (!valid).then_some(PositionNotice::Lost),
            "{seconds}"
        );
        // Nach dem Verlust steht dort, wo das Flugzeug zuletzt war, eine
        // eigene Marke; das Flugzeugsymbol ist weg.
        assert_eq!(
            overlay_kinds(&state),
            if valid {
                vec!["ownship"]
            } else {
                vec!["last-known"]
            },
            "{seconds}"
        );
        assert_eq!(
            state.last_known,
            (!valid).then_some(ll(52.20389, 13.16)),
            "{seconds}"
        );
    }
    // Die Marke bleibt fünf Minuten. Danach sagt der Ort nichts mehr; der
    // Hinweis mit dem Alter des letzten Fixes bleibt.
    let state = core.display(clock(10.0 + 299.9));
    assert_eq!(overlay_kinds(&state), ["last-known"]);
    let state = core.display(clock(10.0 + 300.0));
    assert!(overlay_kinds(&state).is_empty());
    assert_eq!(state.last_known, None);
    assert_eq!(state.position_notice, Some(PositionNotice::Lost));
    assert_eq!(state.last_fix_age, Some(at(300.0)));
    assert_eq!(PositionNotice::Lost.to_string(), "Keine Position");
    // Der Hinweis kann sagen, wie alt der letzte Fix ist; solange die
    // Position gilt oder es nie einen Fix gab, gibt es kein solches Alter.
    assert_eq!(core.display(clock(11.0)).last_fix_age, None);
    assert_eq!(core.display(clock(24.5)).last_fix_age, Some(at(14.5)));

    // Ein neuer Fix bringt das Symbol zurück.
    done(&mut core, Command::ReportPosition(fix(20.0)));
    let state = core.display(clock(20.1));
    assert!(state.ownship.is_some());
    assert_eq!(state.position_notice, None);

    // Meldet sich der Empfänger ab, ist das Symbol sofort weg.
    done(
        &mut core,
        Command::ReportPositionUnavailable { time: at(20.2) },
    );
    let state = core.display(clock(20.2));
    assert!(state.ownship.is_none());
    assert_eq!(state.position_notice, Some(PositionNotice::Unavailable));
    assert_eq!(overlay_kinds(&state), ["last-known"]);

    // Ein Fix ohne gültige Genauigkeit wird abgelehnt und ändert nichts.
    let mut invalid = fix(21.0);
    invalid.horizontal_accuracy = -Distance::from_m(1.0).unwrap();
    assert_eq!(
        core.execute(Command::ReportPosition(invalid)),
        Err(CoreError::Position(PositionError::InvalidAccuracy))
    );
    assert!(core.display(clock(21.0)).ownship.is_none());
}

/// MAP-004: Die Simulation ersetzt den Empfänger. Ihre Position ist als
/// simuliert gekennzeichnet, Fixe des Empfängers zählen währenddessen nicht,
/// und beim Ausschalten bleibt keine simulierte Position stehen.
#[test]
fn map_004_simulation_is_marked_and_separate() {
    let mut core = start(&fresh_root("map-004-simulation"));
    done(&mut core, Command::ReportPosition(fix(1.0)));
    done(
        &mut core,
        Command::SetSimulation {
            on: true,
            time: at(1.5),
        },
    );
    // Der echte Fix von eben gilt nicht als simulierte Position.
    let state = core.display(clock(1.5));
    assert!(state.simulating);
    assert!(state.ownship.is_none());

    done(&mut core, Command::AdvanceSimulation { time: at(1.6) });
    let shown = core.display(clock(1.6)).ownship.unwrap();
    assert!(shown.simulated);
    // Start nördlich von Schönhagen mit Kurs Ost.
    assert!(shown.position.lat() > 52.24);
    assert!((shown.track.unwrap().as_degrees() - 90.1).abs() < 0.2);
    let overlay: Value = serde_json::from_str(&core.display(clock(1.6)).overlay_geojson).unwrap();
    assert_eq!(overlay["features"][0]["properties"]["simulated"], true);

    assert_eq!(
        core.execute(Command::ReportPosition(fix(1.7))),
        Ok(Outcome::Ignored)
    );
    assert_eq!(
        core.execute(Command::ReportPositionUnavailable { time: at(1.7) }),
        Ok(Outcome::Ignored)
    );
    assert!(core.display(clock(1.7)).ownship.unwrap().simulated);

    done(
        &mut core,
        Command::SetSimulation {
            on: false,
            time: at(2.0),
        },
    );
    let state = core.display(clock(2.0));
    assert!(!state.simulating);
    assert!(state.ownship.is_none());
    assert_eq!(state.position_notice, Some(PositionNotice::Waiting));
    assert_eq!(
        core.execute(Command::AdvanceSimulation { time: at(2.1) }),
        Ok(Outcome::Ignored)
    );
    done(&mut core, Command::ReportPosition(fix(2.2)));
    assert!(!core.display(clock(2.2)).ownship.unwrap().simulated);
}

/// MAP-005: Die Anzeige nennt zu jedem Zeitpunkt Quelle und Stand der
/// Luftfahrtdaten und die Namensnennungen aller benutzten Pakete.
#[test]
fn map_005_data_age_and_sources_are_always_in_the_display() {
    let core = start(&full_library("map-005-datenstand"));
    let state = core.display(clock(0.0));
    assert_eq!(
        state.data.map_label(),
        "Luftfahrtdaten: openAIP, Stand 28.11.2026 (1 Tag alt)"
    );
    assert_eq!(
        state.data.map_credits(),
        [
            "openAIP",
            "© OpenStreetMap-Mitwirkende",
            "© OpenMapTiles",
            "Copernicus DEM GLO-30"
        ]
    );
    assert!(state.data.notices.is_empty(), "{:?}", state.data.notices);

    let kinds: Vec<PackageKind> = state.data.packages.iter().map(|line| line.kind).collect();
    assert_eq!(kinds, PackageKind::ALL);
    for line in &state.data.packages {
        assert_eq!(line.region, "DE");
        assert!(!line.sources.is_empty());
        assert!(line.sources.iter().all(|s| !s.attribution.is_empty()));
        assert!(line.as_of.is_some());
        assert!(!line.outdated);
        assert!(line.fully_checked);
    }
    let base = &state.data.packages[2];
    // Der älteste Stand zählt: das Schema von OpenMapTiles vom 28.03.2026.
    assert_eq!(base.as_of, Some(date("2026-03-28")));
    assert_eq!(base.age_days, Some(246));

    // Am selben Tag und Wochen später.
    let same_day = Clock::from_seconds(0.0, UNIX_2026_11_29 - DAY_S).unwrap();
    assert_eq!(
        core.display(same_day).data.map_label(),
        "Luftfahrtdaten: openAIP, Stand 28.11.2026 (von heute)"
    );
    let on_day_28 = Clock::from_seconds(0.0, UNIX_2026_11_29 + 27.0 * DAY_S).unwrap();
    let state = core.display(on_day_28);
    assert_eq!(
        state.data.map_label(),
        "Luftfahrtdaten: openAIP, Stand 28.11.2026 (28 Tage alt)"
    );
    assert!(state.data.notices.is_empty());

    // Nach einem AIRAC-Zyklus gelten Navigationsdaten und Luftfahrtlayer als
    // veraltet; Karte und Gelände nicht.
    let on_day_29 = Clock::from_seconds(0.0, UNIX_2026_11_29 + 28.0 * DAY_S).unwrap();
    let state = core.display(on_day_29);
    assert_eq!(
        state.data.notices,
        [
            DataNotice::Outdated {
                kind: PackageKind::Navdata,
                age_days: 29
            },
            DataNotice::Outdated {
                kind: PackageKind::AeroLayer,
                age_days: 29
            },
        ]
    );
    assert_eq!(
        state.data.notices[0].to_string(),
        "Navigationsdaten sind 29 Tage alt"
    );
    let outdated: Vec<bool> = state.data.packages.iter().map(|l| l.outdated).collect();
    assert_eq!(outdated, [true, true, false, false, false]);
}

/// UX-003: Sind Navigationsdaten und Luftfahrtlayer gleich alt, steht auf
/// der Karte ein Satz dazu und darunter, wo sie sich erneuern lassen. Die
/// Hinweise selbst und die Liste der Pakete nennen weiter jedes Paket.
#[test]
fn ux_003_equally_old_data_is_one_message() {
    let core = start(&full_library("ux-003-gleich-alt"));
    // Frisch: keine Meldung zu den Daten.
    let fresh = core.display(clock(0.0));
    assert!(
        fresh
            .messages
            .iter()
            .all(|message| message.kind != MessageKind::Data)
    );
    let on_day_29 = Clock::from_seconds(0.0, UNIX_2026_11_29 + 28.0 * DAY_S).unwrap();
    let state = core.display(on_day_29);
    let data: Vec<_> = state
        .messages
        .iter()
        .filter(|message| message.kind == MessageKind::Data)
        .collect();
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].title, "Luftfahrtdaten sind 29 Tage alt");
    assert_eq!(
        data[0].detail.as_deref(),
        Some("Aktualisieren unter Einstellungen")
    );
    assert_eq!(data[0].note, None);
    // Dahinter stehen weiter zwei Hinweise, und die Pakete sind in den
    // Einstellungen einzeln benannt und einzeln als veraltet markiert.
    assert_eq!(state.data.notices.len(), 2);
    let outdated: Vec<PackageKind> = state
        .data
        .packages
        .iter()
        .filter(|line| line.outdated)
        .map(|line| line.kind)
        .collect();
    assert_eq!(outdated, [PackageKind::Navdata, PackageKind::AeroLayer]);
}

/// UX-043: Wie alt die Daten sind, steht als Meldung da, wenn die Karte zu
/// sehen ist. Auf der Seite Planung und auf jeder anderen Seite steht die
/// Meldung nicht; Stand und Alter nennt dort die Zeile der Quellen, im
/// Briefing die Zeile „Daten“ der Liste, und die Hinweise selbst bleiben.
#[test]
fn ux_043_data_age_is_a_message_on_the_map_only() {
    let mut core = start(&full_library("ux-043-alter-der-daten"));
    let on_day_29 = Clock::from_seconds(0.0, UNIX_2026_11_29 + 28.0 * DAY_S).unwrap();
    let shown = |core: &Core| {
        let state = core.display(on_day_29);
        // Was dahinter steht, ist überall gleich.
        assert_eq!(state.data.notices.len(), 2);
        assert!(
            state
                .sources
                .main
                .starts_with("openAIP, Stand 28.11.2026 (29 Tage alt)"),
            "{}",
            state.sources.main
        );
        let data: Vec<&Message> = state
            .messages
            .iter()
            .filter(|message| message.kind == MessageKind::Data)
            .collect();
        assert!(data.len() <= 1);
        data.first()
            .is_some_and(|message| message.title == "Luftfahrtdaten sind 29 Tage alt")
    };
    let phase = |core: &mut Core, phase| {
        core.execute(Command::SetPhase {
            phase,
            confirmed: true,
            clock: clock(0.0),
        })
        .unwrap();
    };
    let settings = Page::Settings { section: None };

    // Die App öffnet mit der Karte: Dort steht die Meldung.
    assert!(shown(&core));

    // Seite Planung: in keinem Schritt. Im Briefing nennt die Liste das
    // Alter in ihrer Zeile „Daten“.
    for step in PlanStep::ALL {
        done(&mut core, Command::SetPlanStep(step));
        assert!(!shown(&core), "{step:?}");
    }
    let Ok(Outcome::Briefing(briefing)) = core.execute(Command::DescribeBriefing {
        clock: on_day_29,
        local_offset_s: None,
    }) else {
        panic!("kein Briefing");
    };
    let row = briefing
        .rows
        .iter()
        .find(|row| row.topic == BriefingTopic::Data)
        .unwrap();
    assert!(row.reason.contains("(29 Tage alt)"), "{}", row.reason);
    // Eine Seite über der Planung: nicht. Zurück auf der Karte steht die
    // Meldung wieder da.
    done(&mut core, Command::OpenPage(settings));
    assert!(!shown(&core));
    done(&mut core, Command::ClosePages);
    assert!(!shown(&core));
    done(&mut core, Command::SetPlanView(PlanView::Map));
    assert!(shown(&core));

    // Im Flug ist die Karte zu sehen, außer unter einer Seite.
    phase(&mut core, Phase::Fly);
    assert!(shown(&core));
    done(&mut core, Command::OpenPage(settings));
    assert!(!shown(&core));
    done(&mut core, Command::ClosePages);
    assert!(shown(&core));

    // Nachbereitung: auf der Seite nicht, auf der Karte ja.
    phase(&mut core, Phase::Debrief);
    assert!(!shown(&core));
    done(&mut core, Command::SetDebriefView(PlanView::Map));
    assert!(shown(&core));
}

/// UX-043: Fehlt ein Paket, steht das weiter auf jeder Seite; nur der Satz
/// zum Alter tritt dort zurück.
#[test]
fn ux_043_missing_data_is_a_message_everywhere() {
    let root = fresh_root("ux-043-fehlende-daten");
    add_package(&root, PackageKind::Navdata, "2026-11-28.1");
    add_package(&root, PackageKind::AeroLayer, "2026-11-28.1");
    let mut core = start(&root);
    let on_day_29 = Clock::from_seconds(0.0, UNIX_2026_11_29 + 28.0 * DAY_S).unwrap();
    let lines = |core: &Core| -> Vec<String> {
        let state = core.display(on_day_29);
        state
            .messages
            .iter()
            .filter(|message| message.kind == MessageKind::Data)
            .flat_map(|message| {
                std::iter::once(message.title.clone())
                    .chain(message.detail.clone())
                    .chain(message.note.clone())
            })
            .collect()
    };
    // Auf der Karte: das Alter und das fehlende Paket.
    assert_eq!(
        lines(&core),
        [
            "Luftfahrtdaten sind 29 Tage alt",
            "Basiskarte nicht geladen"
        ]
    );
    // Auf der Seite Planung, Schritt Route: nur das fehlende Paket.
    done(&mut core, Command::SetPlanStep(PlanStep::Route));
    assert_eq!(lines(&core), ["Basiskarte nicht geladen"]);
}

/// MAP-005: Fehlt ein Paket, sagt die Anzeige das, statt eine leere Karte
/// für vollständig auszugeben.
#[test]
fn map_005_missing_data_is_named() {
    let root = fresh_root("map-005-fehlende-daten");
    let core = start(&root);
    let state = core.display(clock(0.0));
    assert_eq!(state.data.map_label(), "Keine Luftfahrtdaten geladen");
    assert!(state.data.map_credits().is_empty());
    assert_eq!(
        state.data.notices,
        [
            DataNotice::Missing(PackageKind::Navdata),
            DataNotice::Missing(PackageKind::AeroLayer),
            DataNotice::Missing(PackageKind::BaseMap),
        ]
    );
    assert_eq!(
        state.data.notices[2].to_string(),
        "Basiskarte nicht geladen"
    );

    // Nach dem Einrichten eines Pakets liest der Kern die Ablage neu.
    add_package(&root, PackageKind::Navdata, "2026-11-28.1");
    let mut core = core;
    done(&mut core, Command::ReloadData);
    let state = core.display(clock(0.0));
    assert_eq!(
        state.data.notices,
        [
            DataNotice::Missing(PackageKind::AeroLayer),
            DataNotice::Missing(PackageKind::BaseMap),
        ]
    );
    assert!(inspect(&mut core, ll(52.35228, 13.49726), 1.0).is_ok());
}

/// MAP-005: Haben Luftfahrtlayer und Navigationsdaten verschiedene Stände,
/// zeichnet die Karte etwas anderes, als der Kern rechnet. Das steht in der
/// Anzeige.
#[test]
fn map_005_layer_and_navdata_must_match() {
    let root = fresh_root("map-005-staende");
    add_package(&root, PackageKind::Navdata, "2026-12-05.1");
    add_package(&root, PackageKind::AeroLayer, "2026-11-28.1");
    add_package(&root, PackageKind::BaseMap, "2026-11-28.1");
    let core = start(&root);
    let notices = core.display(clock(0.0)).data.notices;
    assert_eq!(
        notices,
        [DataNotice::LayerMismatch {
            navdata: "2026-12-05.1".to_owned(),
            layer: "2026-11-28.1".to_owned()
        }]
    );
    assert_eq!(
        notices[0].to_string(),
        "Luftfahrtlayer (2026-11-28.1) und Navigationsdaten (2026-12-05.1) haben verschiedene Stände"
    );
}

/// MAP-005 und NAV-006: Ein Paket, das die Prüfung nicht besteht, wird nicht
/// benutzt, und die Anzeige nennt es. Von zwei geprüften Paketen einer Art
/// gilt das neuere; das ältere wird beim Start entfernt.
#[test]
fn map_005_only_checked_packages_are_used() {
    let root = fresh_root("map-005-geprueft");
    let old = add_package(&root, PackageKind::Navdata, "2026-11-28.1");
    let new = add_package(&root, PackageKind::Navdata, "2026-11-28.2");
    let layer = add_package(&root, PackageKind::AeroLayer, "2026-11-28.2");
    add_package(&root, PackageKind::BaseMap, "2026-11-28.1");
    // Der Luftfahrtlayer wird nach dem Signieren verändert.
    std::fs::write(layer.join("luftfahrt.pmtiles"), b"veraenderte Kacheln").unwrap();
    // Ein Ordner, der kein Paket ist, stört nicht.
    std::fs::create_dir_all(root.join("notizen")).unwrap();

    let core = start(&root);
    assert!(!old.exists());
    assert!(new.exists());
    assert_eq!(core.data().unwrap().version, "2026-11-28.2");
    let state = core.display(clock(0.0));
    assert!(
        state
            .data
            .packages
            .iter()
            .all(|line| line.kind != PackageKind::AeroLayer)
    );
    assert_eq!(state.data.notices.len(), 2, "{:?}", state.data.notices);
    assert_eq!(
        state.data.notices[0],
        DataNotice::Missing(PackageKind::AeroLayer)
    );
    let DataNotice::Rejected { name, reason } = &state.data.notices[1] else {
        panic!("{:?}", state.data.notices[1]);
    };
    assert_eq!(name, "luftfahrtlayer-de-2026-11-28.2");
    assert!(reason.contains("luftfahrt.pmtiles"), "{reason}");

    // Ein Paket unter falschem Namen wird ebenfalls nicht benutzt.
    let wrong = root.join("karte-de-2026-12-01.1");
    std::fs::create_dir_all(&wrong).unwrap();
    std::fs::write(wrong.join("luftfahrt.pmtiles"), b"erfundene Kacheln").unwrap();
    seal(
        &wrong,
        "2026-12-01.1",
        vec![openaip_source()],
        &["luftfahrt.pmtiles"],
    );
    let core = start(&root);
    let state = core.display(clock(0.0));
    let base = state
        .data
        .packages
        .iter()
        .find(|line| line.kind == PackageKind::BaseMap)
        .unwrap();
    assert_eq!(base.version, "2026-11-28.1");
    assert!(state.data.notices.iter().any(|notice| matches!(
        notice,
        DataNotice::Rejected { name, .. } if name == "karte-de-2026-12-01.1"
    )));

    // Ein fremd signiertes Paket auch nicht: Ohne den Testschlüssel bleibt
    // von der ganzen Ablage nichts übrig.
    let strict = Core::start(&root).unwrap();
    assert!(strict.data().is_none());
    assert!(strict.display(clock(0.0)).data.packages.is_empty());
}

/// PLN-004: Kommen neue Navigationsdaten aufs Gerät, bleibt die Route
/// stehen. Sie ist danach aus den neuen Daten gerechnet und nennt deren
/// Paket.
#[test]
fn pln_004_route_survives_new_navdata() {
    use ofd_core::{PlanRoute, RouteEdit, WaypointRef};

    let root = full_library("pln-004-neue-daten");
    let mut core = start(&root);
    let waypoints = ["EDAZ", "EDDC"]
        .iter()
        .map(|code| WaypointRef::parse(code).unwrap())
        .collect();
    let Outcome::RoutePlanned(before) = core
        .execute(Command::PlanRoute(PlanRoute { waypoints }))
        .unwrap()
    else {
        panic!();
    };
    assert_eq!(before.data.version, "2026-11-28.1");

    add_package(&root, PackageKind::Navdata, "2026-12-26.1");
    add_package(&root, PackageKind::AeroLayer, "2026-12-26.1");
    done(&mut core, Command::ReloadData);
    let status = core.route_status();
    let names: Vec<&str> = status.waypoints.iter().map(|w| w.name.as_str()).collect();
    assert_eq!(names, ["EDAZ", "EDDC"]);
    assert!(status.notices.is_empty());
    let after = status.plan.unwrap();
    assert_eq!(after.data.version, "2026-12-26.1");
    assert_eq!(after.route, before.route);
    assert_eq!(after.airspaces.len(), before.airspaces.len());

    // Fällt das Navigationsdatenpaket weg, gibt es keine Route mehr, statt
    // einer, hinter der keine Daten stehen.
    for package in ["navdata-de-2026-11-28.1", "navdata-de-2026-12-26.1"] {
        std::fs::remove_dir_all(root.join(package)).unwrap();
    }
    done(&mut core, Command::ReloadData);
    assert!(core.route_status().waypoints.is_empty());
    assert_eq!(
        core.execute(Command::EditRoute(RouteEdit::Append(
            WaypointRef::parse("EDAZ").unwrap()
        ))),
        Err(CoreError::NoNavdata)
    );
}

// ---------------------------------------------------------------------------
// Bedienung nach Entwurf C3, Schritt 1: UX-004, UX-006, UX-009
// ---------------------------------------------------------------------------

/// Farbe des Lands im Tagstil.
const DAY_LAND: &str = "#f3f0e4";

/// Stellt die App in den Bereich Flug.
fn fly(core: &mut Core) {
    let command = Command::SetPhase {
        phase: Phase::Fly,
        confirmed: false,
        clock: clock(0.0),
    };
    assert!(matches!(core.execute(command), Ok(Outcome::Phase(_))));
}

fn set_layer(core: &mut Core, layer: Layer, on: bool) {
    done(core, Command::SetLayer { layer, on });
}

/// Die Schichten des Stils, die nicht zu sehen sind.
fn invisible(style: &str) -> Vec<String> {
    let style: Value = serde_json::from_str(style).unwrap();
    style["layers"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|layer| layer["layout"]["visibility"] == "none")
        .map(|layer| layer["id"].as_str().unwrap().to_owned())
        .collect()
}

/// UX-004: Jede Kachel ist ein Command. Der Stand kommt mit der Anzeige
/// zurück, die Karte zeichnet die Ebene nicht mehr, und die Wahl übersteht
/// einen Neustart.
#[test]
fn ux_004_layers_are_commands_and_survive_a_restart() {
    let root = full_library("ux-004-ebenen");
    let mut core = start(&root);
    fly(&mut core);
    let tiles = |core: &Core| -> Vec<(Layer, bool)> {
        core.display(clock(1.0))
            .layers
            .tiles
            .iter()
            .map(|tile| (tile.layer, tile.on))
            .collect()
    };
    // Am Anfang ist alles zu sehen außer dem Radar, und mit allen Paketen
    // gibt es im Flug jede Kachel, zu der es etwas gibt. NOTAMs sind hier
    // nicht geladen, und kein Verkehrsempfänger hat sich gemeldet: Ihre
    // Kacheln kommen erst damit (NTM-001 und TRF-005 prüfen das).
    let expected: Vec<(Layer, bool)> = Layer::ALL
        .into_iter()
        .filter(|layer| !matches!(layer, Layer::Notam | Layer::Traffic))
        .map(|layer| (layer, layer != Layer::Radar))
        .collect();
    assert_eq!(tiles(&core), expected);
    assert!(invisible(&core.map_style(None)).is_empty());
    let before = core.display(clock(1.0)).layers.map_stamp;

    // Jede Kachel einzeln: Der Command schaltet genau sie.
    for layer in Layer::ALL {
        let was = core.layer_choice().is_on(layer);
        set_layer(&mut core, layer, !was);
        for (other, on) in tiles(&core) {
            assert_eq!(on, (other == layer) != (other != Layer::Radar), "{layer:?}");
        }
        set_layer(&mut core, layer, was);
    }
    assert_eq!(tiles(&core), expected);

    // Lufträume, Gelände und NOTAM von der Karte: Ihre Schichten bleiben im
    // Stil und sind unsichtbar. Die Grenze eines Luftraums, vor dem gewarnt
    // wird, gehört zu keiner Ebene.
    for layer in [Layer::Airspaces, Layer::Terrain, Layer::Notam] {
        set_layer(&mut core, layer, false);
    }
    let hidden = invisible(&core.map_style(None));
    assert!(hidden.contains(&"schummerung".to_owned()), "{hidden:?}");
    assert!(hidden.contains(&"notam-flaeche".to_owned()), "{hidden:?}");
    assert!(hidden.iter().any(|id| id.starts_with("luftraum")));
    assert!(hidden.iter().all(|id| !id.starts_with("warnung")));
    assert!(hidden.iter().all(|id| !id.starts_with("verkehr")));
    assert!(hidden.iter().all(|id| !id.starts_with("wetter")));
    // Die Oberfläche bekommt dieselbe Auskunft je Schicht, ohne neuen Stil.
    let listed = core.map_layer_visibility(None);
    let off: Vec<String> = listed
        .iter()
        .filter(|(_, visible)| !visible)
        .map(|(id, _)| id.clone())
        .collect();
    assert_eq!(off, hidden);
    assert!(
        listed
            .iter()
            .any(|(id, visible)| id == "verkehr" && *visible)
    );
    assert!(listed.iter().all(|(id, _)| !id.starts_with("warnung")));
    assert!(
        listed
            .iter()
            .all(|(id, _)| id != "flugzeug" && id != "land")
    );
    // Die Anzeige sagt, dass sich das Bild der Karte geändert hat.
    assert_ne!(core.display(clock(1.0)).layers.map_stamp, before);

    // Radar an, Nacht, Nord oben, Höhenprofil aus: alles übersteht den
    // Neustart.
    set_layer(&mut core, Layer::Radar, true);
    set_layer(&mut core, Layer::Profile, false);
    done(&mut core, Command::SetTheme(ThemeChoice::Night));
    done(&mut core, Command::SetOrientation(Orientation::NorthUp));
    let saved = core.layers_snapshot();
    let wanted = tiles(&core);

    let mut again = start(&root);
    fly(&mut again);
    assert_eq!(tiles(&again), expected);
    done(
        &mut again,
        Command::RestoreLayers {
            snapshot: saved.clone(),
        },
    );
    assert_eq!(tiles(&again), wanted);
    let state = again.display(clock(1.0));
    assert_eq!(state.layers.theme_choice, ThemeChoice::Night);
    assert_eq!(state.theme, Theme::Night);
    assert_eq!(state.orientation, Orientation::NorthUp);
    assert!(state.radar.is_some());
    assert!(!state.layers.profile);
    assert_eq!(invisible(&again.map_style(None)), hidden);
    assert_eq!(again.layers_snapshot(), saved);

    // Ein unlesbarer Stand ändert nichts.
    assert!(matches!(
        again.execute(Command::RestoreLayers {
            snapshot: "kaputt".to_owned()
        }),
        Err(CoreError::Snapshot { .. })
    ));
    assert_eq!(tiles(&again), wanted);

    // Ohne die Pakete gibt es die Kacheln Lufträume und Gelände nicht.
    let bare = start(&fresh_root("ux-004-ohne-pakete"));
    let layers: Vec<Layer> = bare
        .display(clock(0.0))
        .layers
        .tiles
        .iter()
        .map(|tile| tile.layer)
        .collect();
    assert!(!layers.contains(&Layer::Airspaces) && !layers.contains(&Layer::Terrain));
    assert!(layers.contains(&Layer::Metar) && layers.contains(&Layer::Radar));
}

/// UX-006: „Automatisch“ nimmt im Kern den Nachtstil von Sonnenuntergang
/// bis Sonnenaufgang am Ort des Flugzeugs. Ohne Position gilt der Tagstil;
/// fällt die Position nachts aus, bleibt die Karte dunkel.
#[test]
fn ux_006_auto_theme_follows_sun_and_position() {
    // Die Uhr der Tests steht am 29.11.2026 um 10:33 UTC; in Schönhagen geht
    // die Sonne an dem Tag gegen 14:58 UTC unter.
    let hours = 3600.0;
    let mut core = start(&full_library("ux-006-automatisch"));
    let shown = |core: &Core, seconds: f64| core.display(clock(seconds)).theme;
    assert_eq!(
        core.display(clock(0.0)).layers.theme_choice,
        ThemeChoice::Auto
    );
    // Ohne Position: Tagstil, mittags wie nachts.
    assert_eq!(shown(&core, 0.0), Theme::Day);
    assert_eq!(shown(&core, 10.0 * hours), Theme::Day);

    // Mit Position über Schönhagen: mittags Tag, nach Sonnenuntergang Nacht.
    done(&mut core, Command::ReportPosition(fix(0.0)));
    assert_eq!(shown(&core, 1.0), Theme::Day);
    assert!(core.map_style(None).contains(DAY_LAND));
    done(&mut core, Command::ReportPosition(fix(4.0 * hours)));
    assert_eq!(shown(&core, 4.0 * hours), Theme::Day, "14:33 UTC");
    done(&mut core, Command::ReportPosition(fix(5.0 * hours)));
    assert_eq!(shown(&core, 5.0 * hours), Theme::Night, "15:33 UTC");
    // Der Kartenstil folgt der Anzeige.
    assert!(!core.map_style(None).contains(DAY_LAND));

    // Die Position fällt aus: Es bleibt dunkel, und am Morgen wird es mit
    // dem letzten bekannten Ort wieder hell.
    let lost = core.display(clock(5.0 * hours + 120.0));
    assert!(lost.ownship.is_none());
    assert_eq!(lost.theme, Theme::Night);
    assert_eq!(
        shown(&core, 24.0 * hours),
        Theme::Day,
        "10:33 UTC am Folgetag"
    );

    // Tag und Nacht gelten fest.
    done(&mut core, Command::ReportPosition(fix(29.0 * hours)));
    assert_eq!(shown(&core, 29.0 * hours), Theme::Night);
    done(&mut core, Command::SetTheme(ThemeChoice::Day));
    assert_eq!(shown(&core, 29.0 * hours), Theme::Day);
    done(&mut core, Command::SetTheme(ThemeChoice::Night));
    assert_eq!(shown(&core, 24.0 * hours), Theme::Night);
    done(&mut core, Command::SetTheme(ThemeChoice::Auto));
    assert_eq!(shown(&core, 29.0 * hours), Theme::Night);
}

/// UX-009: Quelle und Stand der Luftfahrtdaten stehen als eine Zeile in
/// jedem Zustand da, mit dem Vermerk zum Stand der App. Keine Ebene und
/// kein Bereich nimmt sie weg; ohne Daten sagt sie das.
#[test]
fn ux_009_source_line_is_always_there() {
    const NOTE: &str = "Entwicklungsstand, nicht für die Navigation";
    let mut core = start(&full_library("ux-009-quellenzeile"));
    let line =
        "openAIP, Stand 28.11.2026 (1 Tag alt) · Entwicklungsstand, nicht für die Navigation";
    assert_eq!(core.display(clock(0.0)).sources.main, line);

    // In jedem Bereich, mit und ohne Position, mit allen Ebenen aus.
    for layer in Layer::ALL {
        set_layer(&mut core, layer, false);
    }
    for phase in Phase::ALL {
        let _ = core
            .execute(Command::SetPhase {
                phase,
                confirmed: true,
                clock: clock(0.0),
            })
            .unwrap();
        let state = core.display(clock(0.0));
        assert_eq!(state.sources.main, line, "{phase}");
        assert!(state.sources.extras.is_empty(), "{phase}");
    }
    done(&mut core, Command::ReportPosition(fix(1.0)));
    assert_eq!(core.display(clock(1.0)).sources.main, line);

    // Der Stand altert mit: Vier Wochen später steht das Alter da.
    let later = Clock::from_seconds(2.0, UNIX_2026_11_29 + 27.0 * DAY_S).unwrap();
    assert_eq!(
        core.display(later).sources.main,
        format!("openAIP, Stand 28.11.2026 (28 Tage alt) · {NOTE}")
    );

    // Ohne Daten steht die Zeile auch da und sagt es.
    let bare = start(&fresh_root("ux-009-ohne-daten"));
    assert_eq!(
        bare.display(clock(0.0)).sources.main,
        format!("Keine Luftfahrtdaten geladen · {NOTE}")
    );
    assert_eq!(
        bare.display(clock(0.0)).sources.spoken(),
        format!("Keine Luftfahrtdaten geladen · {NOTE}")
    );
}

/// UX-030: Über einem offenen Blatt wird keine Luftraummeldung
/// zusammengefasst oder verdeckt. Der Fall aus der Durchsicht von Schritt 4:
/// das Navlog im Querformat in der höchsten Stellung, dazu gleichzeitig eine
/// Luftraumwarnung, „Simulation“ und „Luftfahrtdaten sind 29 Tage alt“. Das
/// Blatt wird niedriger, die Warnung bleibt ganz stehen, und was sonst
/// keinen Platz hat, nennt die letzte Zeile.
#[test]
fn ux_030_an_airspace_message_is_never_folded_over_a_sheet() {
    let mut core = start(&full_library("ux-030-meldung-ueber-blatt"));
    // Am 29. Tag nach dem Stand der Daten.
    let clock = |seconds: f64| {
        Clock::from_seconds(seconds, UNIX_2026_11_29 + 28.0 * DAY_S + seconds).unwrap()
    };
    // Von Westen in die Kontrollzone Leipzig, in 2000 ft; die Simulation
    // fliegt diese Route mit 100 kt.
    core.execute(Command::SetPlannedAltitude(Some(
        AltitudeAmsl::from_ft(2000.0).unwrap(),
    )))
    .unwrap();
    let route = Command::PlanRoute(PlanRoute {
        waypoints: ["51.42,11.70", "51.42,12.20"]
            .iter()
            .map(|text| WaypointRef::parse(text).unwrap())
            .collect(),
    });
    assert!(matches!(
        core.execute(route).unwrap(),
        Outcome::RoutePlanned(_)
    ));
    done(
        &mut core,
        Command::SetSimulation {
            on: true,
            time: at(0.0),
        },
    );
    let fly = Command::SetPhase {
        phase: Phase::Fly,
        confirmed: true,
        clock: clock(0.0),
    };
    assert!(matches!(core.execute(fly), Ok(Outcome::Phase(_))));
    done(&mut core, Command::OpenSheet(Sheet::Navlog));
    done(&mut core, Command::SetSheetHeight(SheetHeight::High));

    // Bis vor der Kontrollzone gewarnt wird.
    let warned = |state: &DisplayState| {
        state
            .messages
            .iter()
            .any(|message| message.is_airspace() && message.tone == MessageTone::Warning)
    };
    let (time, state) = (1..500)
        .map(|second| {
            let time = f64::from(second);
            done(&mut core, Command::AdvanceSimulation { time: at(time) });
            (time, core.display(clock(time)))
        })
        .find(|(_, state)| warned(state))
        .expect("keine Warnung vor der Kontrollzone Leipzig");

    // Alle drei stehen gleichzeitig an.
    let messages: &[Message] = &state.messages;
    let of = |kind: MessageKind| messages.iter().filter(move |message| message.kind == kind);
    assert_eq!(of(MessageKind::Simulation).count(), 1);
    let data: Vec<&Message> = of(MessageKind::Data).collect();
    assert_eq!(data.len(), 1);
    assert_eq!(data[0].title, "Luftfahrtdaten sind 29 Tage alt");
    assert!(messages.len() >= 3);

    // Das Blatt: im Hochformat wie bisher, neben der Karte höher.
    let frame = state.sheet.as_ref().unwrap();
    assert_eq!(frame.sheet, Sheet::Navlog);
    assert_eq!(frame.height, SheetHeight::High);
    assert_eq!(frame.fraction, SheetHeight::LIMIT);
    assert_eq!(frame.fraction_beside_map, SheetHeight::LIMIT_BESIDE_MAP);

    // Ein iPad mit 11 Zoll im Querformat: 820 Punkte hoch, oben und unten
    // 12 Punkte Rand; ein Feld ist 78 Punkte hoch, der Abstand 12. Über den
    // Meldungen steht das Feld Flugdaten.
    let space = SheetSpace {
        height: 796.0,
        above: 90.0,
        between: 12.0,
        field: 90.0,
        wanted: (820.0 * frame.fraction_beside_map).round(),
        least: 94.0,
        limit: None,
    };
    let ranks: Vec<u8> = messages.iter().map(|message| message.rank).collect();
    let airspace: Vec<bool> = messages.iter().map(Message::is_airspace).collect();
    let fields = fields_over_sheet(&airspace);
    let room = room_over_sheet(&space, fields);
    // In voller Höhe wäre über dem Blatt nur ein Feld frei: Das Blatt wird
    // niedriger.
    assert_eq!(room_over_sheet(&space, 0).capacity, 1);
    assert!(room.height < space.wanted, "{room:?}");
    assert!(room.height >= 0.5 * 820.0, "{room:?}");
    assert_eq!(room.capacity, fields);

    // Jede Luftraummeldung steht selbst da; „Simulation“ und die Daten
    // nennt die letzte Zeile, wenn sie keinen Platz haben.
    let fit_over = fit_over_sheet(&ranks, &airspace, room.capacity);
    for (index, message) in messages.iter().enumerate() {
        assert!(
            !message.is_airspace() || fit_over.shown.contains(&index),
            "{} fehlt",
            message.title
        );
    }
    assert_eq!(fit_over.shown.len() + fit_over.rest, messages.len());
    let used = fit_over.shown.len() + usize::from(fit_over.rest > 0);
    assert!(used <= room.capacity);
    // Flugdaten, Meldungen, Abstand und Blatt haben zusammen Platz.
    assert!(space.above + used as f64 * space.field + space.between + room.height <= space.height);

    // Bestätigt bleibt die Warnung über dem Blatt stehen. Nach dem Rang
    // allein träte sie hinter „Simulation“ zurück.
    core.execute(Command::AcknowledgeAlerts { airspace: None })
        .unwrap();
    let state = core.display(clock(time));
    let ranks: Vec<u8> = state.messages.iter().map(|message| message.rank).collect();
    let airspace: Vec<bool> = state.messages.iter().map(Message::is_airspace).collect();
    let first = airspace.iter().position(|kept| *kept).unwrap();
    assert!(state.messages[first].acknowledged);
    let room = room_over_sheet(&space, fields_over_sheet(&airspace));
    assert!(
        fit_over_sheet(&ranks, &airspace, room.capacity)
            .shown
            .contains(&first)
    );
    if state.messages.len() > 2 {
        assert!(!fit(&ranks, 2).shown.contains(&first));
    }
}
