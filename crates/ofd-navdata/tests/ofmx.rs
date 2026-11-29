//! Nachweise für NAV-002 (Import von open flightmaps) in `docs/parity.md`.
//!
//! Die erfundenen Beispiele haben die Form von OFMX und enthalten absichtlich
//! kaputte Datensätze. Die echten Meldepunkte für DE (AIRAC 2612) liegen in
//! `fixtures/ofm/`.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;

use ofd_navdata::{
    CalendarDate, ConflictField, ConflictTolerances, IssueKind, NavData, NavdataError, Severity,
    Source, find_conflicts, ofmx, openaip,
};

fn date(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn snapshot(points: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<OFMX-Snapshot version=\"0.1\" \
         effective=\"2026-11-22T10:03:30Z\" origin=\"test\" created=\"2026-11-22T10:03:30Z\" \
         namespace=\"00000000-0000-0000-0000-000000000000\">{points}</OFMX-Snapshot>"
    )
}

fn point(mid: &str, ident: &str, lat: &str, lon: &str, kind: &str, name: &str) -> String {
    let mid = if mid.is_empty() {
        String::new()
    } else {
        format!(" mid=\"{mid}\"")
    };
    format!(
        "<Dpn><DpnUid{mid} region=\"ED\"><codeId>{ident}</codeId><geoLat>{lat}</geoLat>\
         <geoLong>{lon}</geoLong></DpnUid><AhpUidAssoc region=\"ED\"><codeId>EDXX</codeId>\
         </AhpUidAssoc><codeDatum>WGE</codeDatum><codeType>{kind}</codeType>\
         <txtName>{name}</txtName></Dpn>"
    )
}

/// NAV-002: Meldepunkte kommen mit Name, Pflicht, Lage, Quelle, Kennung und
/// Datenstand ins gemeinsame Modell.
#[test]
fn nav_002_reporting_points_reach_the_common_model() {
    let xml = snapshot(
        &[
            point(
                "m-1",
                "N1",
                "52.50000000N",
                "013.25000000E",
                "VFR-MRP",
                "NOVEMBER1",
            ),
            point(
                "m-2",
                "W",
                "52.40000000N",
                "013.00000000E",
                "VFR-RP",
                " WHISKEY ",
            ),
            point("m-3", "HN", "48.36472222N", "007.79666667E", "VFR-ENR", ""),
            point(
                "",
                "S",
                "33.50000000S",
                "070.25000000W",
                "VFR-HELI",
                "SIERRA",
            ),
            point(
                "m-5",
                "G",
                "52.00000000N",
                "013.00000000E",
                "VFR-GLDR",
                "GOLF",
            ),
        ]
        .concat(),
    );
    let import = ofmx::reporting_points(&xml, date("2026-11-29")).unwrap();
    assert!(import.issues.is_empty(), "{:?}", import.issues);
    assert_eq!(import.records.len(), 5);

    let first = &import.records[0];
    assert_eq!(first.name, "NOVEMBER1");
    assert!(first.compulsory);
    assert!((first.position.lat() - 52.5).abs() < 1e-9);
    assert!((first.position.lon() - 13.25).abs() < 1e-9);
    assert_eq!(first.origin.source, Source::OpenFlightmaps);
    assert_eq!(first.origin.record_id, "m-1");
    assert_eq!(first.origin.as_of, date("2026-11-29"));

    assert_eq!(import.records[1].name, "WHISKEY");
    assert!(!import.records[1].compulsory);
    // Ohne vollen Namen gilt das Kürzel.
    assert_eq!(import.records[2].name, "HN");
    // Süd und West sind negativ; ohne `mid` bestimmen Kürzel und Lage den Punkt.
    let south = &import.records[3];
    assert!((south.position.lat() + 33.5).abs() < 1e-9);
    assert!((south.position.lon() + 70.25).abs() < 1e-9);
    assert_eq!(south.origin.record_id, "S@33.50000000S,070.25000000W");
    assert!(import.records.iter().skip(1).all(|p| !p.compulsory));
}

/// NAV-002: Benannte Punkte anderer Art sind keine Meldepunkte. Eine
/// unbekannte Art wird nicht geraten, sondern gemeldet.
#[test]
fn nav_002_other_designated_points_are_not_reporting_points() {
    let xml = snapshot(
        &[
            point(
                "m-1",
                "ABAXA",
                "50.00000000N",
                "008.00000000E",
                "ICAO",
                "ABAXA",
            ),
            point(
                "m-2",
                "P1",
                "47.00000000N",
                "011.00000000E",
                "MOUNTAIN-PASS",
                "PASS",
            ),
            point("m-3", "T", "50.00000000N", "009.00000000E", "TOWN", "STADT"),
            point(
                "m-4",
                "X",
                "50.00000000N",
                "010.00000000E",
                "OTHER",
                "IRGENDWAS",
            ),
            point(
                "m-5",
                "Y",
                "50.00000000N",
                "011.00000000E",
                "VFR-NEU",
                "NEUE ART",
            ),
            point(
                "m-6",
                "N",
                "50.00000000N",
                "012.00000000E",
                "VFR-MRP",
                "NOVEMBER",
            ),
        ]
        .concat(),
    );
    let import = ofmx::reporting_points(&xml, date("2026-11-29")).unwrap();
    assert_eq!(import.records.len(), 1);
    assert_eq!(import.records[0].name, "NOVEMBER");
    assert_eq!(import.issues.len(), 2);
    for (issue, id) in import.issues.iter().zip(["m-4", "m-5"]) {
        assert_eq!(issue.severity, Severity::Warning);
        assert_eq!(issue.kind, IssueKind::UnknownCode);
        assert_eq!(issue.source, Source::OpenFlightmaps);
        assert_eq!(issue.record_id, id);
    }
}

/// NAV-002: Ein Meldepunkt, der sich nicht sicher abbilden lässt, kommt nicht
/// ins Modell und blockiert.
#[test]
fn nav_002_broken_records_are_reported_not_guessed() {
    let wrong_datum = point(
        "m-7",
        "D",
        "50.00000000N",
        "008.00000000E",
        "VFR-RP",
        "DELTA",
    )
    .replace("<codeDatum>WGE</codeDatum>", "<codeDatum>WGC</codeDatum>");
    let no_datum = point(
        "m-8",
        "E",
        "50.00000000N",
        "008.00000000E",
        "VFR-RP",
        "ECHO",
    )
    .replace("<codeDatum>WGE</codeDatum>", "");
    let xml = snapshot(&[
        // Grad, Minuten, Sekunden wie in AIXM: wird nicht geraten.
        point("m-1", "A", "503000N", "0083000E", "VFR-RP", "ALFA"),
        point("m-2", "B", "50.00000000", "008.00000000E", "VFR-RP", "BRAVO"),
        point("m-3", "C", "50.00000000E", "008.00000000N", "VFR-RP", "CHARLIE"),
        point("m-4", "F", "95.00000000N", "008.00000000E", "VFR-RP", "FOXTROT"),
        point("m-5", "G", "-50.00000000N", "008.00000000E", "VFR-RP", "GOLF"),
        point("m-6", "", "50.00000000N", "008.00000000E", "VFR-RP", ""),
        wrong_datum,
        no_datum,
        point("m-9", "H", "5e1N", "008.00000000E", "VFR-RP", "HOTEL"),
        "<Dpn><codeDatum>WGE</codeDatum><codeType>VFR-RP</codeType><txtName>OHNE UID</txtName></Dpn>"
            .to_owned(),
        point("m-10", "Z", "50.00000000N", "008.00000000E", "VFR-MRP", "ZULU"),
    ]
    .concat());
    let import = ofmx::reporting_points(&xml, date("2026-11-29")).unwrap();
    assert_eq!(import.records.len(), 1);
    assert_eq!(import.records[0].name, "ZULU");
    assert_eq!(import.issues.len(), 10, "{:#?}", import.issues);
    assert!(
        import
            .issues
            .iter()
            .all(|issue| issue.severity == Severity::Blocking)
    );
    let kinds: Vec<IssueKind> = import.issues.iter().map(|issue| issue.kind).collect();
    assert_eq!(
        kinds,
        [
            IssueKind::InvalidGeometry,
            IssueKind::InvalidGeometry,
            IssueKind::InvalidGeometry,
            IssueKind::InvalidGeometry,
            IssueKind::InvalidGeometry,
            IssueKind::Malformed,
            IssueKind::InvalidGeometry,
            IssueKind::InvalidGeometry,
            IssueKind::InvalidGeometry,
            IssueKind::Malformed,
        ]
    );
}

/// NAV-002: Was kein OFMX-Export ist, ist ein Fehler der ganzen Datei.
#[test]
fn nav_002_other_files_are_rejected() {
    for text in [
        "",
        "kein XML",
        "<OFMX-Snapshot>",
        "<AIXM-Snapshot></AIXM-Snapshot>",
        "[{\"_id\": \"1\"}]",
        // Eine DTD wird nicht verarbeitet.
        "<!DOCTYPE x [<!ENTITY a \"b\">]><OFMX-Snapshot>&a;</OFMX-Snapshot>",
    ] {
        assert!(
            matches!(
                ofmx::reporting_points(text, date("2026-11-29")),
                Err(NavdataError::Format { .. })
            ),
            "{text}"
        );
    }
    // Leerer Export und Byte-Order-Mark sind in Ordnung.
    let empty = format!("\u{feff}{}", snapshot(""));
    let import = ofmx::reporting_points(&empty, date("2026-11-29")).unwrap();
    assert!(import.records.is_empty() && import.issues.is_empty());
}

fn real_ofm_points() -> ofd_navdata::Import<ofd_navdata::ReportingPoint> {
    let xml = std::fs::read_to_string(fixtures().join("ofm/ed-2612/ofmx_ed_dpn.ofmx")).unwrap();
    ofmx::reporting_points(&xml, date("2026-11-29")).unwrap()
}

/// NAV-002: Die echten Meldepunkte für DE gehen ohne Mangel durch.
#[test]
fn nav_002_real_export_for_germany() {
    let import = real_ofm_points();
    assert!(import.issues.is_empty(), "{:#?}", import.issues);
    assert_eq!(import.records.len(), 376);
    assert_eq!(import.records.iter().filter(|p| p.compulsory).count(), 269);
    let ids: HashSet<&str> = import
        .records
        .iter()
        .map(|p| p.origin.record_id.as_str())
        .collect();
    assert_eq!(ids.len(), 376);
    for point in &import.records {
        assert!(!point.name.is_empty());
        assert_eq!(point.origin.source, Source::OpenFlightmaps);
        let (lat, lon) = (point.position.lat(), point.position.lon());
        assert!(
            (47.0..=55.5).contains(&lat) && (5.5..=16.0).contains(&lon),
            "{} liegt nicht im deutschen Fluginformationsgebiet: {lat} {lon}",
            point.name
        );
    }
}

/// NAV-003 mit zwei echten Quellen: Der Vergleich der Meldepunkte von openAIP
/// und open flightmaps landet im Protokoll, und kein Bestand wird verändert.
#[test]
fn nav_003_real_sources_are_compared_not_merged() {
    let mut json = String::new();
    flate2::read::GzDecoder::new(
        std::fs::File::open(fixtures().join("openaip/de-2026-11-28/de_rpp.json.gz")).unwrap(),
    )
    .read_to_string(&mut json)
    .unwrap();
    let left = NavData {
        reporting_points: openaip::reporting_points(&json, date("2026-11-28"))
            .unwrap()
            .records,
        ..NavData::default()
    };
    let right = NavData {
        reporting_points: real_ofm_points().records,
        ..NavData::default()
    };
    let (left_before, right_before) = (left.clone(), right.clone());

    let log = find_conflicts(&left, &right, &ConflictTolerances::default());
    assert_eq!((&left, &right), (&left_before, &right_before));

    let count = |field: ConflictField| log.iter().filter(|c| c.field == field).count();
    let only_left = log
        .iter()
        .filter(|c| c.field == ConflictField::Missing && c.right.is_none())
        .count();
    let only_right = count(ConflictField::Missing) - only_left;
    // Stand der beiden Exporte in `fixtures/`: 238 Meldepunkte gibt es in
    // beiden Quellen; bei 142 davon liegen die Angaben mehr als 100 m
    // auseinander, bei 6 ist strittig, ob der Punkt Pflicht ist.
    assert_eq!(count(ConflictField::Position), 142);
    assert_eq!(count(ConflictField::Compulsory), 6);
    assert_eq!((only_left, only_right), (29, 69));
    assert_eq!(log.len(), 246);
    // Jeder Eintrag nennt beide Seiten mit Quelle und Kennung, oder sagt,
    // auf welcher Seite der Punkt fehlt.
    for conflict in &log {
        if let Some((origin, _)) = &conflict.left {
            assert_eq!(origin.source, Source::OpenAip);
        }
        if let Some((origin, _)) = &conflict.right {
            assert_eq!(origin.source, Source::OpenFlightmaps);
        }
        assert!(conflict.left.is_some() || conflict.right.is_some());
    }
}
