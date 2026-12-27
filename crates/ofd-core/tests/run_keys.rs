//! Nachweise für NAV-016 (Schlüssel des Laufs) in `docs/parity.md`.
//!
//! Der Lauf ohne Mensch signiert mit einem eigenen Schlüssel, der nur für
//! Navigationsdaten, Luftfahrtlayer und NOTAMs gilt. Alle Inhalte sind
//! erfunden, die Schlüssel sind Testschlüssel.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use ofd_core::install::{Asset, DOWNLOAD_PREFIX, Release, install, next_step};
use ofd_core::library::{AERO_LAYER_FILE, HILLSHADE_FILE, TERRAIN_FILE};
use ofd_core::notams::NOTAM_FILE;
use ofd_core::packages::{
    RUN_KEY_FILES, RUN_PACKAGE_KEYS, TRUSTED_PACKAGE_KEYS, open_checked, open_checked_with,
    read_manifest, read_manifest_with, run_package_keys, trusted_package_keys,
};
use ofd_core::{CoreError, Library, NAVDATA_FILE, PackageId};
use ofd_navdata::{
    CalendarDate, FileCheck, MANIFEST_FILE, Manifest, PackageError, PackageSource, SIGNATURE_FILE,
    public_key, sign_package,
};

/// Schlüssel des Maintainers im Test: gilt für jedes Paket.
const FULL_KEY: [u8; 32] = [5; 32];
/// Schlüssel des Laufs im Test: gilt nur für [`RUN_KEY_FILES`].
const RUN_KEY: [u8; 32] = [7; 32];
/// Ein Schlüssel, dem niemand vertraut.
const FOREIGN_KEY: [u8; 32] = [6; 32];

const BASE_MAP_FILE: &str = "germany.pmtiles";

fn full() -> [[u8; 32]; 1] {
    [public_key(&FULL_KEY)]
}

fn run() -> [[u8; 32]; 1] {
    [public_key(&RUN_KEY)]
}

fn fresh_dir(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Baut im Ordner `directory` ein Paket mit den Dateien `files`, signiert
/// mit `key`.
fn build(directory: &Path, files: &[&str], key: &[u8; 32]) {
    std::fs::create_dir_all(directory).unwrap();
    for (index, file) in files.iter().enumerate() {
        let content: Vec<u8> = (0..2000_usize)
            .map(|byte| u8::try_from((byte * 31 + index * 7) % 256).unwrap())
            .collect();
        std::fs::write(directory.join(file), content).unwrap();
    }
    let day = CalendarDate::new(2026, 12, 27).unwrap();
    let manifest = Manifest::describe(
        directory,
        "DE",
        "2026-12-27.1",
        day,
        vec![PackageSource {
            name: "Erfunden".to_owned(),
            as_of: day,
            license: "erfunden".to_owned(),
            attribution: "Erfundene Testdaten".to_owned(),
        }],
        files,
    )
    .unwrap();
    sign_package(directory, &manifest, key).unwrap();
}

/// NAV-016: Der Schlüssel des Laufs gilt für Navigationsdaten,
/// Luftfahrtlayer und NOTAMs, jeweils allein und zusammen.
#[test]
fn nav_016_run_key_signs_the_packages_of_the_run() {
    assert_eq!(RUN_KEY_FILES, [NAVDATA_FILE, AERO_LAYER_FILE, NOTAM_FILE]);
    let base = fresh_dir("nav_016_erlaubt");
    let cases: [&[&str]; 4] = [
        &[NAVDATA_FILE],
        &[AERO_LAYER_FILE],
        &[NOTAM_FILE],
        &[NAVDATA_FILE, AERO_LAYER_FILE],
    ];
    for (index, files) in cases.iter().enumerate() {
        let directory = base.join(format!("paket-{index}"));
        build(&directory, files, &RUN_KEY);
        let manifest = read_manifest_with(&directory, &full(), &run()).unwrap();
        assert_eq!(manifest.files.len(), files.len(), "{files:?}");
        assert_eq!(
            open_checked_with(&directory, &full(), &run(), FileCheck::Full).unwrap(),
            manifest,
            "{files:?}"
        );
    }
}

/// NAV-016: Karte, Gelände und Schummerung mit der Signatur des Laufs lehnt
/// die Prüfung ab und nennt die Datei, für die der Schlüssel nicht gilt.
/// Das gilt auch, wenn eine erlaubte Datei daneben liegt.
#[test]
fn nav_016_run_key_does_not_sign_map_or_terrain() {
    let base = fresh_dir("nav_016_verboten");
    let cases: [(&[&str], &str); 5] = [
        (&[BASE_MAP_FILE], BASE_MAP_FILE),
        (&[TERRAIN_FILE], TERRAIN_FILE),
        (&[HILLSHADE_FILE], HILLSHADE_FILE),
        (&[NAVDATA_FILE, BASE_MAP_FILE], BASE_MAP_FILE),
        (&[TERRAIN_FILE, NOTAM_FILE], TERRAIN_FILE),
    ];
    for (index, (files, outside)) in cases.iter().enumerate() {
        let directory = base.join(format!("paket-{index}"));
        build(&directory, files, &RUN_KEY);
        let expected = Err(PackageError::KeyNotAllowed {
            path: (*outside).to_owned(),
        });
        assert_eq!(
            read_manifest_with(&directory, &full(), &run()),
            expected,
            "{files:?}"
        );
        assert_eq!(
            open_checked_with(&directory, &full(), &run(), FileCheck::Full),
            expected,
            "{files:?}"
        );
        // Dieselben Dateien mit dem Schlüssel des Maintainers gelten.
        let by_hand = base.join(format!("von-hand-{index}"));
        build(&by_hand, files, &FULL_KEY);
        assert!(
            open_checked_with(&by_hand, &full(), &run(), FileCheck::Full).is_ok(),
            "{files:?}"
        );
    }
}

/// NAV-016: Ohne eingetragenen Schlüssel des Laufs ist seine Signatur
/// ungültig, und ein fremder Schlüssel bleibt fremd, mit und ohne Schlüssel
/// des Laufs.
#[test]
fn nav_016_unknown_keys_stay_rejected() {
    let base = fresh_dir("nav_016_fremd");
    let by_run = base.join("lauf");
    build(&by_run, &[NOTAM_FILE], &RUN_KEY);
    assert_eq!(
        read_manifest_with(&by_run, &full(), &[]),
        Err(PackageError::SignatureInvalid)
    );
    assert_eq!(
        open_checked_with(&by_run, &full(), &[], FileCheck::Full),
        Err(PackageError::SignatureInvalid)
    );

    let foreign = base.join("fremd");
    build(&foreign, &[NOTAM_FILE], &FOREIGN_KEY);
    assert_eq!(
        read_manifest_with(&foreign, &full(), &run()),
        Err(PackageError::SignatureInvalid)
    );
    assert_eq!(
        read_manifest_with(&foreign, &[], &run()),
        Err(PackageError::SignatureInvalid)
    );
    assert_eq!(
        read_manifest_with(&foreign, &[], &[]),
        Err(PackageError::NoTrustedKey)
    );

    // Nur mit dem Schlüssel des Laufs gilt weiter dessen Einschränkung.
    assert!(read_manifest_with(&by_run, &[], &run()).is_ok());
    let map = base.join("karte");
    build(&map, &[BASE_MAP_FILE], &RUN_KEY);
    assert_eq!(
        read_manifest_with(&map, &[], &run()),
        Err(PackageError::KeyNotAllowed {
            path: BASE_MAP_FILE.to_owned()
        })
    );
}

/// NAV-016: Auch ein Paket des Laufs wird Datei für Datei geprüft. Eine
/// veränderte Datei und ein verändertes Manifest fallen auf.
#[test]
fn nav_016_run_packages_are_checked_like_any_other() {
    let base = fresh_dir("nav_016_veraendert");
    let directory = base.join("paket");
    build(&directory, &[NOTAM_FILE], &RUN_KEY);

    let file = directory.join(NOTAM_FILE);
    let mut bytes = std::fs::read(&file).unwrap();
    bytes[10] ^= 1;
    std::fs::write(&file, &bytes).unwrap();
    assert_eq!(
        open_checked_with(&directory, &full(), &run(), FileCheck::Full),
        Err(PackageError::ChecksumMismatch {
            path: NOTAM_FILE.to_owned()
        })
    );

    // Wer im Manifest den Dateinamen austauscht, um die Einschränkung zu
    // umgehen, macht die Signatur ungültig.
    build(&directory, &[BASE_MAP_FILE], &RUN_KEY);
    let manifest = std::fs::read_to_string(directory.join(MANIFEST_FILE)).unwrap();
    assert!(manifest.contains(BASE_MAP_FILE));
    std::fs::write(
        directory.join(MANIFEST_FILE),
        manifest.replace(BASE_MAP_FILE, NOTAM_FILE),
    )
    .unwrap();
    std::fs::rename(directory.join(BASE_MAP_FILE), directory.join(NOTAM_FILE)).unwrap();
    assert_eq!(
        open_checked_with(&directory, &full(), &run(), FileCheck::Full),
        Err(PackageError::SignatureInvalid)
    );
}

/// NAV-016: Die Listen der App sind lesbar, und kein Schlüssel steht in
/// beiden. Stünde der Schlüssel des Laufs auch bei den Schlüsseln für alles,
/// gälte die Einschränkung nicht.
#[test]
fn nav_016_key_lists_of_the_app_do_not_overlap() {
    let trusted = trusted_package_keys().unwrap();
    let run = run_package_keys().unwrap();
    assert_eq!(trusted.len(), TRUSTED_PACKAGE_KEYS.len());
    assert_eq!(run.len(), RUN_PACKAGE_KEYS.len());
    for key in &run {
        assert!(!trusted.contains(key));
        assert!(key.iter().any(|byte| *byte != 0));
    }
    for (index, key) in run.iter().enumerate() {
        assert!(run.iter().skip(index + 1).all(|other| other != key));
    }
}

/// NAV-016: Ablage und Einrichten der App prüfen mit denselben Regeln. Ein
/// Paket mit einer Signatur, der die App nicht vertraut, kommt weder beim
/// Lesen der Ablage noch beim Einrichten durch; mit dem Schlüssel des
/// Maintainers kommt es durch.
#[test]
fn nav_016_library_and_install_use_the_scoped_check() {
    let base = fresh_dir("nav_016_ablage");
    let root = base.join("Pakete");
    let name = "navdata-de-2026-12-27.1";
    build(&root.join(name), &[NAVDATA_FILE], &RUN_KEY);

    // Die App kennt den Testschlüssel des Laufs nicht.
    assert!(!run_package_keys().unwrap().contains(&public_key(&RUN_KEY)));
    let library = Library::scan(&root, &full(), FileCheck::Full).unwrap();
    assert!(library.packages().is_empty());
    assert_eq!(
        read_manifest(&root.join(name), &full()),
        Err(PackageError::SignatureInvalid)
    );
    assert_eq!(
        open_checked(&root.join(name), &full(), FileCheck::Full),
        Err(PackageError::SignatureInvalid)
    );

    let id = PackageId::parse(name).unwrap();
    let staging = base.join("arbeit");
    build(&staging, &[NAVDATA_FILE], &RUN_KEY);
    let release = Release {
        id: id.clone(),
        title: name.to_owned(),
        assets: [MANIFEST_FILE, SIGNATURE_FILE, NAVDATA_FILE]
            .into_iter()
            .map(|file| Asset {
                name: file.to_owned(),
                bytes: std::fs::metadata(staging.join(file)).unwrap().len(),
                url: format!("{DOWNLOAD_PREFIX}{name}/{file}"),
            })
            .collect(),
    };
    assert_eq!(
        next_step(&release, &staging, &full()),
        Err(CoreError::Package(PackageError::SignatureInvalid))
    );
    build(&staging, &[NAVDATA_FILE], &RUN_KEY);
    assert_eq!(
        install(&id, &staging, &base.join("ziel"), &full()).map(|_| ()),
        Err(CoreError::Package(PackageError::SignatureInvalid))
    );

    // Derselbe Weg mit dem Schlüssel des Maintainers.
    let by_hand = base.join("von-hand");
    build(&by_hand.join(name), &[NAVDATA_FILE], &FULL_KEY);
    let library = Library::scan(&by_hand, &full(), FileCheck::Full).unwrap();
    assert_eq!(library.packages().len(), 1);
}
