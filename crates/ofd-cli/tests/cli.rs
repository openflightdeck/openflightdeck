//! Nachweise für M4 am fertigen Programm `ofd`: CLI-001, CLI-002, CLI-003 und
//! CLI-004 in `docs/parity.md`.
//!
//! Das Testpaket entsteht aus dem echten Export von openAIP für DE vom
//! 28.11.2026 (`fixtures/openaip/`, CC BY-NC 4.0) und ist mit einem
//! Testschlüssel aus festen Bytes signiert, der nichts schützt.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fmt::Write as _;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::OnceLock;

use flate2::read::GzDecoder;
use ofd_navdata::{
    CalendarDate, Manifest, NavData, NavStore, PackageSource, openaip, public_key, sign_package,
};

const TEST_KEY: [u8; 32] = [23; 32];

fn export(kind: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../fixtures/openaip/de-2026-11-28/de_{kind}.json.gz"
    ));
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Ein signiertes Navigationsdatenpaket für DE, einmal je Testlauf gebaut.
fn package() -> &'static PathBuf {
    static PACKAGE: OnceLock<PathBuf> = OnceLock::new();
    PACKAGE.get_or_init(|| {
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-paket");
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let as_of = CalendarDate::new(2026, 11, 28).unwrap();
        let data = NavData {
            airspaces: openaip::airspaces(&export("asp"), as_of).unwrap().records,
            airports: openaip::airports(&export("apt"), as_of).unwrap().records,
            ..NavData::default()
        };
        NavStore::create(&directory.join("navdata.sqlite"), &data).unwrap();
        let manifest = Manifest::describe(
            &directory,
            "DE",
            "2026-11-28.test",
            CalendarDate::new(2026, 11, 29).unwrap(),
            vec![PackageSource {
                name: "openAIP".to_owned(),
                as_of,
                license: "CC BY-NC 4.0".to_owned(),
                attribution: "Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0".to_owned(),
            }],
            &["navdata.sqlite"],
        )
        .unwrap();
        sign_package(&directory, &manifest, &TEST_KEY).unwrap();
        directory
    })
}

fn test_key_hex() -> String {
    let mut hex = String::new();
    for byte in public_key(&TEST_KEY) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn ofd(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ofd"))
        .args(args)
        .output()
        .unwrap()
}

/// `ofd <befehl> --data <testpaket> --also-trust <testschlüssel> <rest>`.
fn ofd_with_data(command: &str, rest: &[&str]) -> Output {
    let key = test_key_hex();
    let mut args = vec![
        command,
        "--data",
        package().to_str().unwrap(),
        "--also-trust",
        &key,
    ];
    args.extend_from_slice(rest);
    ofd(&args)
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// CLI-001: `ofd plan` nennt für Schönhagen–Dresden die Route und jeden
/// Luftraum entlang der Route mit Art, Klasse, Grenzen und Abschnitt.
#[test]
fn cli_001_plan_lists_route_and_airspaces() {
    let output = ofd_with_data("plan", &["EDAZ", "EDDC"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Route EDAZ – EDDC: 68,2 NM (126,2 km)",
        "  1  EDAZ  SCHOENHAGEN  52.20389°N 13.16000°E",
        "       160° rechtweisend, 68,2 NM",
        "  2  EDDC  DRESDEN  51.13420°N 13.76780°E",
        "Lufträume entlang der Route: 17",
        "unabhängig von der Flughöhe",
        "RMZ EDAZ\n    RMZ, Klasse –, GND bis 1000 ft AGL\n    in der Route: Start bis 3,0 (3,0 NM)",
        "DRESDEN\n    TMA, Klasse D, 2500 ft AMSL bis FL075\n    in der Route: 56,5 bis Ziel (11,7 NM)",
        "HOLZDORF A\n    Sonstiger, Klasse E, 1000 ft AGL bis 2500 ft AGL\n    in der Route: 22,2 bis 32,6 (10,4 NM)",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Jeder der 17 Lufträume nennt seine Quelle.
    assert_eq!(
        text.matches("    Quelle: openAIP, Stand 28.11.2026 (")
            .count(),
        17
    );
}

/// CLI-001: Mehrere Legs und ein freier Punkt als Wegpunkt.
#[test]
fn cli_001_plan_with_several_legs_and_a_free_point() {
    let output = ofd_with_data("plan", &["EDAZ", "52.0,12.0", "EDDP"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Route EDAZ – 52.00000°N 12.00000°E – EDDP: 80,3 NM",
        "  2  52.00000°N 12.00000°E\n",
        "  3  EDDP  LEIPZIG/HALLE",
        "Lufträume entlang der Route: 19",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert_eq!(text.matches("° rechtweisend, ").count(), 2);
}

/// CLI-004: Jede Ausgabe mit Daten nennt Paket, Quelle, Datenstand, Lizenz
/// und Namensnennung und sagt, dass sie nicht für die Navigation gedacht ist.
#[test]
fn cli_004_every_output_names_source_and_age_of_data() {
    let footer = "Datenpaket DE 2026-11-28.test, gebaut am 29.11.2026\n  \
                  openAIP, Stand 28.11.2026, Lizenz CC BY-NC 4.0\n  \
                  Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0\n\
                  Entwicklungsstand. Nicht für die Navigation.\n";
    let data = ofd_with_data("data", &[]);
    assert!(data.status.success(), "{}", stderr(&data));
    assert_eq!(stdout(&data), footer);

    let plan = ofd_with_data("plan", &["EDAZ", "EDDC"]);
    assert!(stdout(&plan).ends_with(footer), "{}", stdout(&plan));
}

/// NAV-006 am Programm: Ohne passenden Schlüssel wird das Paket abgelehnt
/// und nichts aus ihm ausgegeben.
#[test]
fn nav_006_untrusted_package_is_rejected() {
    let output = ofd(&[
        "plan",
        "--data",
        package().to_str().unwrap(),
        "EDAZ",
        "EDDC",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(
        stderr(&output).contains("Datenpaket abgelehnt: Signatur des Pakets ist ungültig"),
        "{}",
        stderr(&output)
    );

    let missing = ofd(&["plan", "--data", "/gibt/es/nicht", "EDAZ", "EDDC"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(stdout(&missing).is_empty());
}

/// CLI-003: Fehler des Kerns enden mit 1 und Klartext, ein falscher Aufruf
/// mit 2 und der Hilfe. In beiden Fällen steht nichts auf der
/// Standardausgabe.
#[test]
fn cli_003_errors_are_plain_and_distinct() {
    let unknown = ofd_with_data("plan", &["EDAZ", "XXXX"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(stdout(&unknown).is_empty());
    assert!(stderr(&unknown).contains("kein Flugplatz mit der Kennung XXXX in den Daten"));

    let single = ofd_with_data("plan", &["EDAZ"]);
    assert_eq!(single.status.code(), Some(1));
    assert!(stderr(&single).contains("mindestens zwei Wegpunkte"));

    for args in [
        vec!["plan", "EDAZ", "EDDC"],
        vec!["plan", "--data"],
        vec!["plan", "--data", "x", "--unbekannt", "EDAZ", "EDDC"],
        vec!["plan", "--data", "x", "--also-trust", "abc", "EDAZ", "EDDC"],
        vec!["plan", "--data", "x"],
        vec!["plan", "--data", "x", "EDAZ", "Dresden"],
        vec!["data", "--data", "x", "zuviel"],
        vec!["fliegen"],
    ] {
        let output = ofd(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stdout(&output).is_empty(), "{args:?}");
        assert!(stderr(&output).contains("Befehle:"), "{args:?}");
    }

    // Eine negative Koordinate ist ein Wegpunkt, keine Option.
    let negative = ofd_with_data("plan", &["EDAZ", "-33.5,-70.25"]);
    assert_eq!(negative.status.code(), Some(0), "{}", stderr(&negative));

    let help = ofd(&["help"]);
    assert!(help.status.success());
    assert!(stdout(&help).contains("plan --data <paketordner>"));
}
