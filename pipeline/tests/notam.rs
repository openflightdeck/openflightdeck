//! Nachweise für NTM-001 (NOTAMs laden), soweit sie in der Pipeline liegen:
//! aus den Antworten des NOTAM-Dienstes wird ein signiertes Paket mit
//! Quelle und Zeitpunkt des Abrufs.
//!
//! Die Antwort ist nachgestellt (`fixtures/notam/nms-nachgestellt.json`,
//! alle NOTAMs erfunden); der Schlüssel ist ein Testschlüssel aus festen
//! Bytes und schützt nichts.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::{Path, PathBuf};

use ofd_navdata::{CalendarDate, PackageError, open_package, public_key};
use ofd_notam::NotamFile;
use ofd_pipeline::PipelineError;
use ofd_pipeline::notam::{NOTAM_FILE, NotamConfig, build_notam_package, notam_version};

const TEST_KEY: [u8; 32] = [42; 32];

/// Der gedachte Abruf: 2.12.2026, 09:00 UTC.
const FETCHED: i64 = 1_796_202_000;

fn workspace(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn fixture() -> String {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../fixtures/notam/nms-nachgestellt.json");
    fs::read_to_string(path).unwrap()
}

fn config(base: &Path) -> NotamConfig {
    NotamConfig {
        input_dir: base.join("antworten"),
        region: "DE".to_owned(),
        fetched: FETCHED,
        source_name: "Nachgestellt".to_owned(),
        source_license: "erfunden".to_owned(),
        source_attribution: "Erfundene Testdaten".to_owned(),
        output_dir: base.join("notam-de-2026-12-02.0900"),
        signing_key: TEST_KEY,
    }
}

/// NTM-001: Aus den Antworten des Dienstes wird ein signiertes Paket. Es
/// nennt Quelle, Lizenz und Zeitpunkt des Abrufs, öffnet sich so, wie die
/// App es tun wird, und der Bericht zählt, was der Leser nicht versteht.
#[test]
fn ntm_001_responses_become_a_signed_package() {
    let base = workspace("ntm-001-paket");
    let config = config(&base);
    fs::create_dir_all(&config.input_dir).unwrap();
    // Zwei Abfragen, die sich überschneiden: Jeder Eintrag steht in beiden.
    fs::write(config.input_dir.join("gebiet.json"), fixture()).unwrap();
    fs::write(config.input_dir.join("stelle.json"), fixture()).unwrap();
    // Was keine Antwort ist, bleibt liegen.
    fs::write(config.input_dir.join("notiz.txt"), "keine Antwort").unwrap();

    assert_eq!(notam_version(FETCHED).unwrap(), "2026-12-02.0900");
    let (manifest, report) = build_notam_package(&config).unwrap();
    assert_eq!(manifest.region, "DE");
    assert_eq!(manifest.version, "2026-12-02.0900");
    assert_eq!(manifest.created, CalendarDate::new(2026, 12, 2).unwrap());
    assert_eq!(manifest.sources.len(), 1);
    assert_eq!(manifest.sources[0].name, "Nachgestellt");
    assert_eq!(manifest.sources[0].license, "erfunden");
    assert_eq!(manifest.sources[0].attribution, "Erfundene Testdaten");
    assert_eq!(manifest.sources[0].as_of, manifest.created);
    let files: Vec<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(files, [NOTAM_FILE]);
    assert_eq!(
        open_package(&config.output_dir, &[public_key(&TEST_KEY)]).unwrap(),
        manifest
    );

    // Der Bericht: 28 verschiedene Einträge aus zwei Antworten mit je 30.
    assert_eq!(report.responses, 2);
    assert_eq!(report.without_wording, 2);
    assert_eq!(report.records, 28);
    assert_eq!(report.repeated, 2 * 29 - 28);
    assert_eq!(report.valid, 22);
    assert_eq!(report.superseded, 2);
    assert_eq!(report.cancellations, 1);
    assert_eq!(report.checklists, 1);
    assert_eq!(report.duplicates, 0);
    // B8027/26 gibt eine zweite Stelle wortgleich weiter.
    assert_eq!(report.relayed, 1);
    assert_eq!(report.rejected.len(), 1);
    assert!(report.rejected[0].head.starts_with("A8040/26 NOTAMN"));
    assert_eq!(report.with_schedule, 4);
    assert_eq!(
        report.schedule_unread,
        ["B8026/26: WED 0400-1200 EXC DEC 09"]
    );
    assert_eq!(report.with_limits, 8);
    assert!(report.limit_unread.is_empty());
    assert_eq!((report.circles, report.polygons, report.points), (4, 1, 1));

    // Die Datei im Paket: Quelle, Gebiet, Abruf und jeder Wortlaut samt
    // herausgebender Stelle, auch der, den der Leser ablehnt.
    let json = fs::read_to_string(config.output_dir.join(NOTAM_FILE)).unwrap();
    let file = NotamFile::parse(&json).unwrap();
    assert_eq!(file.source, "Nachgestellt");
    assert_eq!(file.region, "DE");
    assert_eq!(file.fetched, FETCHED);
    assert_eq!(file.notams.len(), 28);
    assert!(
        file.notams
            .iter()
            .any(|record| record.text.starts_with("A8040/26 NOTAMN"))
    );
    let military = file
        .notams
        .iter()
        .find(|record| record.office.as_deref() == Some("ETCZYOYX"))
        .unwrap();
    assert!(military.text.starts_with("D8010/26 NOTAMN"));
    assert_eq!(military.updated, Some(1_796_119_200));
    // Die Zeilenenden des Dienstes sind vereinheitlicht.
    assert!(!json.contains("\\r"));

    // Der Bau ist wiederholbar: gleiche Eingabe, gleiche Datei.
    let again = NotamConfig {
        output_dir: base.join("noch-einmal"),
        ..config.clone()
    };
    build_notam_package(&again).unwrap();
    assert_eq!(
        fs::read_to_string(again.output_dir.join(NOTAM_FILE)).unwrap(),
        json
    );

    // Ein fremder Schlüssel öffnet das Paket nicht.
    assert!(matches!(
        open_package(&config.output_dir, &[public_key(&[1; 32])]),
        Err(PackageError::SignatureInvalid)
    ));
}

/// NTM-001: Ein Paket entsteht nur aus brauchbaren Antworten. Eine
/// abgelehnte Abfrage, ein leerer Ordner, ein Paket ohne Lizenz oder ein
/// schon vorhandener Ordner sind Fehler, und ein halbes Paket bleibt nicht
/// liegen.
#[test]
fn ntm_001_no_package_from_unusable_input() {
    let base = workspace("ntm-001-fehler");
    let config = config(&base);
    fs::create_dir_all(&config.input_dir).unwrap();

    // Ohne Antworten.
    assert!(matches!(
        build_notam_package(&config),
        Err(PipelineError::Usage(detail)) if detail.contains("keine Antworten")
    ));
    assert!(!config.output_dir.exists());

    // Eine abgelehnte Abfrage ist kein Gebiet ohne NOTAMs.
    fs::write(config.input_dir.join("gebiet.json"), fixture()).unwrap();
    fs::write(
        config.input_dir.join("stelle.json"),
        r#"{"status":"Failure","errors":[{"message":"Too many requests"}]}"#,
    )
    .unwrap();
    assert!(matches!(
        build_notam_package(&config),
        Err(PipelineError::Io { path, detail })
            if path.ends_with("stelle.json") && detail.contains("Failure")
    ));
    assert!(!config.output_dir.exists());
    fs::remove_file(config.input_dir.join("stelle.json")).unwrap();

    // Ohne Lizenz oder Namensnennung der Quelle.
    for (license, attribution) in [("", "Erfundene Testdaten"), ("erfunden", " ")] {
        let incomplete = NotamConfig {
            source_license: license.to_owned(),
            source_attribution: attribution.to_owned(),
            ..config.clone()
        };
        assert!(matches!(
            build_notam_package(&incomplete),
            Err(PipelineError::Usage(detail)) if detail.contains("Lizenz oder Namensnennung")
        ));
    }
    // Ein Abruf vor 1970.
    let early = NotamConfig {
        fetched: -1,
        ..config.clone()
    };
    assert!(matches!(
        build_notam_package(&early),
        Err(PipelineError::Usage(_))
    ));
    assert!(!config.output_dir.exists());

    // Ein vorhandener Ordner wird nicht überschrieben.
    build_notam_package(&config).unwrap();
    assert!(matches!(
        build_notam_package(&config),
        Err(PipelineError::OutputExists { .. })
    ));
    assert!(config.output_dir.join(NOTAM_FILE).exists());

    // Eine Antwort ohne Einträge ergibt ein Paket ohne NOTAMs: Der Dienst
    // hat geantwortet, und es gibt nichts.
    let empty = NotamConfig {
        input_dir: base.join("leer"),
        output_dir: base.join("notam-de-leer"),
        ..config.clone()
    };
    fs::create_dir_all(&empty.input_dir).unwrap();
    fs::write(
        empty.input_dir.join("gebiet.json"),
        r#"{"status":"Success","data":{"geojson":[]}}"#,
    )
    .unwrap();
    let (_, report) = build_notam_package(&empty).unwrap();
    assert_eq!((report.responses, report.records, report.valid), (1, 0, 0));
}
