//! Nachweise für NAV-011 (Pakete für Karte und Gelände) in `docs/parity.md`.
//!
//! Die Dateien sind erfunden; der Schlüssel ist ein Testschlüssel aus festen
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
use std::path::PathBuf;
use std::process::Command;

use ofd_navdata::{
    CalendarDate, MANIFEST_FILE, PackageError, SIGNATURE_FILE, TerrainBuilder, TerrainStore,
    TerrainTile, open_package, public_key,
};
use ofd_pipeline::PipelineError;
use ofd_pipeline::seal::seal_package;

const TEST_KEY: [u8; 32] = [42; 32];

fn date(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

fn workspace(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

const MAP_SPEC: &str = r#"{
  "region": "DE",
  "version": "2026-11-29.1",
  "sources": [
    { "name": "Beispielkarte Daten", "as_of": "2026-11-28",
      "license": "erfunden A", "attribution": "© Beispiel A" },
    { "name": "Beispielkarte Schema", "as_of": "2026-03-28",
      "license": "erfunden B", "attribution": "© Beispiel B" }
  ],
  "files": ["basis.pmtiles", "luftfahrt.pmtiles"]
}"#;

/// NAV-011: Mehrere Dateien und mehrere Quellen werden zu einem signierten
/// Paket; es öffnet sich so, wie die App es tun wird.
#[test]
fn nav_011_files_with_several_sources_become_a_signed_package() {
    let directory = workspace("nav-011-karte");
    fs::write(directory.join("basis.pmtiles"), b"erfundene Basiskarte").unwrap();
    fs::write(
        directory.join("luftfahrt.pmtiles"),
        b"erfundene Luftfahrtlayer",
    )
    .unwrap();

    let manifest = seal_package(MAP_SPEC, &directory, &TEST_KEY, date("2026-11-30")).unwrap();
    assert_eq!(manifest.region, "DE");
    assert_eq!(manifest.version, "2026-11-29.1");
    // Ohne Angabe gilt der Tag des Aufrufs als Bautag.
    assert_eq!(manifest.created, date("2026-11-30"));
    assert_eq!(manifest.sources.len(), 2);
    assert_eq!(manifest.sources[1].name, "Beispielkarte Schema");
    assert_eq!(manifest.sources[1].license, "erfunden B");
    assert_eq!(manifest.sources[1].attribution, "© Beispiel B");
    assert_eq!(manifest.oldest_data(), Some(date("2026-03-28")));
    let files: Vec<&str> = manifest.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(files, ["basis.pmtiles", "luftfahrt.pmtiles"]);

    assert_eq!(
        open_package(&directory, &[public_key(&TEST_KEY)]).unwrap(),
        manifest
    );
    // Eine veränderte Kartendatei fällt auf.
    fs::write(directory.join("basis.pmtiles"), b"erfundene Basiskartf").unwrap();
    assert_eq!(
        open_package(&directory, &[public_key(&TEST_KEY)]),
        Err(PackageError::ChecksumMismatch {
            path: "basis.pmtiles".to_owned()
        })
    );
}

/// NAV-011: Karte, Gelände und Navigationsdaten sind getrennte Pakete mit
/// eigener Version und eigenen Quellen; das Geländepaket lässt sich nach der
/// Prüfung als Geländedatei öffnen.
#[test]
fn nav_011_terrain_is_its_own_package() {
    let directory = workspace("nav-011-gelaende");
    let mut builder = TerrainBuilder::new(
        900,
        2,
        50,
        9,
        1,
        1,
        "Erfundenes Höhenmodell",
        date("2026-11-29"),
    )
    .unwrap();
    builder
        .set_tile(50, 9, TerrainTile::Heights(vec![321; 16]))
        .unwrap();
    builder.write(&directory.join("gelaende.ofdterr")).unwrap();

    let spec = r#"{
      "region": "DE", "version": "2026-11-29.gelaende", "created": "2026-11-29",
      "sources": [{ "name": "Erfundenes Höhenmodell", "as_of": "2026-11-29",
                    "license": "erfunden", "attribution": "© Beispiel" }],
      "files": ["gelaende.ofdterr"]
    }"#;
    let manifest = seal_package(spec, &directory, &TEST_KEY, date("2030-01-01")).unwrap();
    assert_eq!(manifest.version, "2026-11-29.gelaende");
    assert_eq!(manifest.created, date("2026-11-29"));

    let opened = open_package(&directory, &[public_key(&TEST_KEY)]).unwrap();
    let store = TerrainStore::open(&directory.join(&opened.files[0].path)).unwrap();
    assert_eq!(store.source(), opened.sources[0].name);
    assert_eq!(store.as_of(), opened.sources[0].as_of);
}

/// NAV-011: Ein vorhandenes Manifest wird nicht überschrieben, und eine
/// unvollständige Beschreibung ergibt kein Paket.
#[test]
fn nav_011_never_overwrites_and_validates_the_description() {
    let directory = workspace("nav-011-pruefung");
    fs::write(directory.join("basis.pmtiles"), b"x").unwrap();
    fs::write(directory.join("luftfahrt.pmtiles"), b"y").unwrap();
    let today = date("2026-11-30");
    let seal = |spec: &str| seal_package(spec, &directory, &TEST_KEY, today);
    let untouched =
        || !directory.join(MANIFEST_FILE).exists() && !directory.join(SIGNATURE_FILE).exists();

    let cases: [(&str, String); 9] = [
        ("kein JSON", "{".to_owned()),
        (
            "unbekanntes Feld",
            MAP_SPEC.replacen("\"region\"", "\"farbe\": 1, \"region\"", 1),
        ),
        ("Lizenz fehlt", MAP_SPEC.replace("\"erfunden A\"", "\"\"")),
        (
            "Namensnennung fehlt",
            MAP_SPEC.replace("\"© Beispiel B\"", "\" \""),
        ),
        (
            "Datenstand kein Datum",
            MAP_SPEC.replace("2026-03-28", "im März"),
        ),
        (
            "Bautag kein Datum",
            MAP_SPEC.replacen("\"region\"", "\"created\": \"heute\", \"region\"", 1),
        ),
        (
            "Datei fehlt",
            MAP_SPEC.replace("basis.pmtiles", "fehlt.pmtiles"),
        ),
        (
            "Datei außerhalb",
            MAP_SPEC.replace("basis.pmtiles", "../basis.pmtiles"),
        ),
        ("Version leer", MAP_SPEC.replace("2026-11-29.1", " ")),
    ];
    for (what, spec) in cases {
        assert!(seal(&spec).is_err(), "{what}");
        assert!(untouched(), "{what}");
    }
    let no_sources =
        r#"{"region": "DE", "version": "1", "sources": [], "files": ["basis.pmtiles"]}"#;
    assert!(seal(no_sources).is_err());
    let no_files = MAP_SPEC.replace("[\"basis.pmtiles\", \"luftfahrt.pmtiles\"]", "[]");
    assert!(seal(&no_files).is_err());
    assert!(untouched());

    seal(MAP_SPEC).unwrap();
    let before = fs::read(directory.join(MANIFEST_FILE)).unwrap();
    assert!(matches!(
        seal(MAP_SPEC),
        Err(PipelineError::OutputExists { path }) if path.ends_with(MANIFEST_FILE)
    ));
    assert_eq!(fs::read(directory.join(MANIFEST_FILE)).unwrap(), before);
}

/// NAV-011: Das Programm signiert einen Ordner nach einer Beschreibungsdatei.
#[test]
fn nav_011_command_line() {
    let workspace = workspace("nav-011-programm");
    let directory = workspace.join("karte");
    fs::create_dir_all(&directory).unwrap();
    fs::write(directory.join("basis.pmtiles"), b"x").unwrap();
    fs::write(directory.join("luftfahrt.pmtiles"), b"y").unwrap();
    let spec = workspace.join("karte.json");
    fs::write(&spec, MAP_SPEC).unwrap();
    let key = workspace.join("pipeline.key");
    fs::write(&key, "2a".repeat(32)).unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_ofd-pipeline"))
            .arg("seal")
            .args(["--spec", spec.to_str().unwrap()])
            .args(["--dir", directory.to_str().unwrap()])
            .args(["--key-file", key.to_str().unwrap()])
            .output()
            .unwrap()
    };
    let first = run();
    let stdout = String::from_utf8_lossy(&first.stdout);
    assert_eq!(
        first.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&first.stderr)
    );
    assert!(
        stdout.contains("Paket DE 2026-11-29.1 mit 2 Dateien signiert"),
        "{stdout}"
    );
    assert!(!stdout.contains(&"2a".repeat(32)));
    assert!(open_package(&directory, &[public_key(&TEST_KEY)]).is_ok());

    let again = run();
    assert_eq!(again.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&again.stderr).contains("existiert bereits"));
}
