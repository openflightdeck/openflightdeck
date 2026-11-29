//! Nachweis für NAV-003 im Paketbau: Der Vergleich zweier Quellen landet als
//! Protokoll in einer Datei. Die Eingabedateien sind erfunden.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

use ofd_navdata::{CalendarDate, ConflictField};
use ofd_pipeline::PipelineError;
use ofd_pipeline::compare::{CompareConfig, compare_reporting_points};

const OPENAIP: &str = r#"[
  {"_id": "a-1", "name": "SIERRA", "compulsory": true,
   "geometry": {"type": "Point", "coordinates": [9.1, 51.0]}},
  {"_id": "a-2", "name": "NOVEMBER", "compulsory": true,
   "geometry": {"type": "Point", "coordinates": [9.1, 51.2]}},
  {"_id": "a-3", "name": "WHISKEY", "compulsory": false,
   "geometry": {"type": "Point", "coordinates": [8.9, 51.1]}},
  {"_id": "a-4", "name": "NUR HIER", "compulsory": false,
   "geometry": {"type": "Point", "coordinates": [8.0, 50.0]}}
]"#;

fn ofmx_point(mid: &str, lat: &str, lon: &str, kind: &str, name: &str) -> String {
    format!(
        "<Dpn><DpnUid mid=\"{mid}\" region=\"ED\"><codeId>{name}</codeId><geoLat>{lat}</geoLat>\
         <geoLong>{lon}</geoLong></DpnUid><codeDatum>WGE</codeDatum><codeType>{kind}</codeType>\
         <txtName>{name}</txtName></Dpn>"
    )
}

fn ofmx() -> String {
    format!(
        "<OFMX-Snapshot version=\"0.1\">{}{}{}{}{}</OFMX-Snapshot>",
        // Gleiche Lage, gleiche Pflicht: kein Eintrag.
        ofmx_point("b-1", "51.00000000N", "009.10000000E", "VFR-MRP", "SIERRA"),
        // Rund 550 m weiter nördlich.
        ofmx_point(
            "b-2",
            "51.20500000N",
            "009.10000000E",
            "VFR-MRP",
            "NOVEMBER"
        ),
        // Gleiche Lage, aber Pflicht.
        ofmx_point("b-3", "51.10000000N", "008.90000000E", "VFR-MRP", "WHISKEY"),
        ofmx_point("b-4", "50.50000000N", "010.00000000E", "VFR-RP", "NUR DORT"),
        // Kaputt: wird als Mangel gemeldet.
        ofmx_point("b-5", "kaputt", "010.00000000E", "VFR-RP", "KAPUTT"),
    )
}

fn date(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

fn config(name: &str) -> CompareConfig {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("de_rpp.json"), OPENAIP).unwrap();
    fs::write(directory.join("ofmx_ed.ofmx"), ofmx()).unwrap();
    CompareConfig {
        openaip_file: directory.join("de_rpp.json"),
        openaip_as_of: date("2026-11-28"),
        ofmx_file: directory.join("ofmx_ed.ofmx"),
        ofmx_as_of: date("2026-11-29"),
        output: directory.join("konflikte.txt"),
    }
}

/// NAV-003: Jeder Unterschied steht im Protokoll, mit Quelle und Kennung
/// beider Seiten; die Eingabedateien bleiben, wie sie sind.
#[test]
fn nav_003_differences_end_up_in_the_protocol() {
    let config = config("nav-003-protokoll");
    let report = compare_reporting_points(&config).unwrap();
    assert_eq!((report.openaip_points, report.ofmx_points), (4, 4));
    assert_eq!(report.count(ConflictField::Position), 1);
    assert_eq!(report.count(ConflictField::Compulsory), 1);
    assert_eq!((report.only_openaip(), report.only_ofmx()), (1, 1));
    assert_eq!(report.conflicts.len(), 4);
    assert_eq!(report.issues.len(), 1);

    let text = fs::read_to_string(&config.output).unwrap();
    for expected in [
        "openAIP, Datenstand 2026-11-28, 4 Meldepunkte",
        "open flightmaps, Datenstand 2026-11-29, 4 Meldepunkte",
        "Aufgelöst wird hier nichts",
        "Meldepunkt NOVEMBER, Position: openAIP (a-2)",
        "open flightmaps (b-2)",
        "Meldepunkt WHISKEY, Compulsory: openAIP (a-3): Bedarf | open flightmaps (b-3): Pflicht",
        "Meldepunkt NUR HIER, Missing: openAIP (a-4): vorhanden | fehlt",
        "Meldepunkt NUR DORT, Missing: fehlt | open flightmaps (b-4): vorhanden",
        "b-5",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert!(!text.contains("Meldepunkt SIERRA"));
    assert_eq!(fs::read_to_string(&config.openaip_file).unwrap(), OPENAIP);
    assert_eq!(fs::read_to_string(&config.ofmx_file).unwrap(), ofmx());
}

/// NAV-003: Ein vorhandenes Protokoll wird nicht überschrieben, und eine
/// unlesbare Quelle ist ein Fehler, kein leeres Protokoll.
#[test]
fn nav_003_protocol_is_never_overwritten() {
    let config = config("nav-003-vorhanden");
    fs::write(&config.output, "alt").unwrap();
    assert!(matches!(
        compare_reporting_points(&config),
        Err(PipelineError::OutputExists { .. })
    ));
    assert_eq!(fs::read_to_string(&config.output).unwrap(), "alt");

    fs::remove_file(&config.output).unwrap();
    fs::write(&config.ofmx_file, "kein XML").unwrap();
    assert!(matches!(
        compare_reporting_points(&config),
        Err(PipelineError::Navdata(_))
    ));
    assert!(!config.output.exists());
}

/// NAV-003: Der Vergleich läuft auch über das Programm.
#[test]
fn nav_003_compare_command() {
    let config = config("nav-003-befehl");
    let output = Command::new(env!("CARGO_BIN_EXE_ofd-pipeline"))
        .args(["compare", "--openaip"])
        .arg(&config.openaip_file)
        .args(["--openaip-as-of", "2026-11-28", "--ofmx"])
        .arg(&config.ofmx_file)
        .args(["--ofmx-as-of", "2026-11-29", "--out"])
        .arg(&config.output)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("4 Unterschiede, 1 Mängel"), "{stdout}");
    assert!(config.output.exists());
}
