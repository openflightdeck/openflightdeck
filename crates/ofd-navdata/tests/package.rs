//! Nachweise für NAV-006 (signiertes Paket) in `docs/parity.md`.
//!
//! Die Schlüssel hier sind Testschlüssel aus festen Bytes und schützen nichts.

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

use ed25519_dalek::{Signer, SigningKey};
use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, FileCheck, MANIFEST_FILE, Manifest, NavData, NavStore, PACKAGE_FORMAT,
    PackageError, PackageSource, SIGNATURE_FILE, open_package, open_package_with, openaip,
    public_key, read_signed_manifest, sign_package,
};

/// Eine Änderung an einem Manifest, bevor es neu signiert wird.
type Change<'a> = &'a dyn Fn(&mut serde_json::Value);

/// Geheimer Testschlüssel der „Pipeline“.
const PIPELINE_KEY: [u8; 32] = [7; 32];
/// Ein fremder Schlüssel, dem die App nicht vertraut.
const FOREIGN_KEY: [u8; 32] = [9; 32];

fn date(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

/// Leerer Ordner für einen Test.
fn fresh_dir(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(path.join("karte")).unwrap();
    path
}

fn sources() -> Vec<PackageSource> {
    vec![
        PackageSource {
            name: "Beispielquelle Lufträume".to_owned(),
            as_of: date("2026-11-26"),
            license: "erfunden".to_owned(),
            attribution: "Erfundene Beispieldaten".to_owned(),
        },
        PackageSource {
            name: "Beispielquelle Karte".to_owned(),
            as_of: date("2026-11-20"),
            license: "erfunden".to_owned(),
            attribution: "Erfundene Beispielkarte".to_owned(),
        },
    ]
}

/// Baut ein vollständiges, signiertes Paket und liefert Ordner und Manifest.
fn signed_package(name: &str) -> (PathBuf, Manifest) {
    let directory = fresh_dir(name);
    let data = NavData {
        airspaces: openaip::airspaces(
            include_str!("data/openaip-airspaces.json"),
            date("2026-11-26"),
        )
        .unwrap()
        .records,
        ..NavData::default()
    };
    NavStore::create(&directory.join("navdata.sqlite"), &data).unwrap();
    fs::write(directory.join("karte/basis.txt"), "erfundene Kartendaten\n").unwrap();

    let manifest = Manifest::describe(
        &directory,
        "DE",
        "2026-11-28.1",
        date("2026-11-28"),
        sources(),
        &["navdata.sqlite", "karte/basis.txt"],
    )
    .unwrap();
    sign_package(&directory, &manifest, &PIPELINE_KEY).unwrap();
    (directory, manifest)
}

fn trusted() -> [[u8; 32]; 1] {
    [public_key(&PIPELINE_KEY)]
}

/// Ersetzt Manifest und Signatur durch `json`, signiert mit `key`.
fn replace_manifest(directory: &Path, json: &str, key: &[u8; 32]) {
    let signature = SigningKey::from_bytes(key).sign(json.as_bytes());
    let hex: String = signature
        .to_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    fs::write(directory.join(MANIFEST_FILE), json).unwrap();
    fs::write(directory.join(SIGNATURE_FILE), hex).unwrap();
}

/// NAV-006: Ein signiertes Paket lässt sich öffnen; das Manifest nennt
/// Version, Quellen mit Datenstand und Prüfsummen.
#[test]
fn nav_006_signed_package_opens() {
    let (directory, written) = signed_package("nav-006-gut");
    let manifest = open_package(&directory, &trusted()).unwrap();
    assert_eq!(manifest, written);

    assert_eq!(manifest.region, "DE");
    assert_eq!(manifest.version, "2026-11-28.1");
    assert_eq!(manifest.created, date("2026-11-28"));
    assert_eq!(manifest.sources.len(), 2);
    assert_eq!(manifest.sources[0].name, "Beispielquelle Lufträume");
    assert_eq!(manifest.sources[0].as_of, date("2026-11-26"));
    assert_eq!(manifest.oldest_data(), Some(date("2026-11-20")));
    assert_eq!(manifest.files.len(), 2);
    for file in &manifest.files {
        assert_eq!(file.sha256.len(), 64);
        assert_eq!(
            file.bytes,
            fs::metadata(directory.join(&file.path)).unwrap().len()
        );
    }

    // Das Manifest auf der Platte ist lesbares JSON mit allen Angaben.
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(directory.join(MANIFEST_FILE)).unwrap()).unwrap();
    assert_eq!(json["format"], PACKAGE_FORMAT);
    assert_eq!(json["sources"][1]["as_of"], "2026-11-20");
    assert_eq!(json["files"][0]["path"], "navdata.sqlite");
    assert_eq!(
        fs::read_to_string(directory.join(SIGNATURE_FILE))
            .unwrap()
            .trim()
            .len(),
        128
    );

    // Erst nach der Prüfung wird die Datenbank geöffnet.
    let store = NavStore::open(&directory.join("navdata.sqlite")).unwrap();
    let here = store
        .airspaces_at(LatLon::new(52.25, 10.1).unwrap())
        .unwrap();
    assert_eq!(here[0].name, "TEST CTR ALPHA");

    // Mehrere vertrauenswürdige Schlüssel: Einer davon muss passen.
    let rotated = [public_key(&FOREIGN_KEY), public_key(&PIPELINE_KEY)];
    assert!(open_package(&directory, &rotated).is_ok());
}

/// NAV-006: Eine ungültige Signatur wird abgelehnt: verändertes Manifest,
/// fremder Schlüssel, vertauschte oder kaputte Signatur.
#[test]
fn nav_006_invalid_signature_is_rejected() {
    let (directory, _) = signed_package("nav-006-signatur");
    let manifest_path = directory.join(MANIFEST_FILE);
    let signature_path = directory.join(SIGNATURE_FILE);
    let original_manifest = fs::read_to_string(&manifest_path).unwrap();
    let original_signature = fs::read_to_string(&signature_path).unwrap();

    // Ein einziges geändertes Zeichen im Manifest genügt.
    for (from, to) in [
        ("2026-11-28.1", "2026-11-28.2"),
        ("2026-11-20", "2026-11-27"),
        ("DE", "AT"),
    ] {
        assert!(original_manifest.contains(from));
        fs::write(&manifest_path, original_manifest.replacen(from, to, 1)).unwrap();
        assert_eq!(
            open_package(&directory, &trusted()),
            Err(PackageError::SignatureInvalid),
            "{from} → {to}"
        );
    }
    // Auch ein angehängtes Leerzeichen ändert die signierten Bytes.
    fs::write(&manifest_path, format!("{original_manifest} ")).unwrap();
    assert_eq!(
        open_package(&directory, &trusted()),
        Err(PackageError::SignatureInvalid)
    );
    fs::write(&manifest_path, &original_manifest).unwrap();
    assert!(open_package(&directory, &trusted()).is_ok());

    // Die App vertraut nur einem anderen Schlüssel.
    assert_eq!(
        open_package(&directory, &[public_key(&FOREIGN_KEY)]),
        Err(PackageError::SignatureInvalid)
    );
    // Gar kein Schlüssel ist ein eigener Fehler, kein „alles erlaubt“.
    assert_eq!(
        open_package(&directory, &[]),
        Err(PackageError::NoTrustedKey)
    );

    // Manifest unverändert, aber von einem Fremden signiert.
    replace_manifest(&directory, &original_manifest, &FOREIGN_KEY);
    assert_eq!(
        open_package(&directory, &trusted()),
        Err(PackageError::SignatureInvalid)
    );

    // Ein Bit der Signatur gekippt.
    let mut flipped = original_signature.trim().to_owned();
    let last = if flipped.ends_with('0') { "1" } else { "0" };
    flipped.replace_range(flipped.len() - 1.., last);
    fs::write(&signature_path, &flipped).unwrap();
    assert_eq!(
        open_package(&directory, &trusted()),
        Err(PackageError::SignatureInvalid)
    );

    // Signaturdatei in falscher Form oder gar nicht vorhanden.
    for broken in [
        "",
        "abc",
        &"g".repeat(128),
        &"ab".repeat(63),
        &"ab".repeat(65),
        "ä",
    ] {
        fs::write(&signature_path, broken).unwrap();
        assert_eq!(
            open_package(&directory, &trusted()),
            Err(PackageError::SignatureMalformed),
            "{broken}"
        );
    }
    fs::remove_file(&signature_path).unwrap();
    assert!(matches!(
        open_package(&directory, &trusted()),
        Err(PackageError::Io { .. })
    ));

    fs::write(&signature_path, &original_signature).unwrap();
    assert!(open_package(&directory, &trusted()).is_ok());
}

/// NAV-006: Die Signatur wird geprüft, bevor das Manifest gelesen wird.
/// Unsignierter Inhalt erreicht den Parser nicht.
#[test]
fn nav_006_signature_is_checked_before_parsing() {
    let (directory, _) = signed_package("nav-006-reihenfolge");
    fs::write(directory.join(MANIFEST_FILE), "{ kein gültiges JSON").unwrap();
    assert_eq!(
        open_package(&directory, &trusted()),
        Err(PackageError::SignatureInvalid)
    );

    // Dasselbe kaputte Manifest mit gültiger Signatur: Jetzt meldet der Parser.
    replace_manifest(&directory, "{ kein gültiges JSON", &PIPELINE_KEY);
    assert!(matches!(
        open_package(&directory, &trusted()),
        Err(PackageError::ManifestMalformed { .. })
    ));
}

/// NAV-006: Veränderte, abgeschnittene oder fehlende Datendateien fallen an
/// Größe und Prüfsumme auf.
#[test]
fn nav_006_tampered_files_are_rejected() {
    let (directory, manifest) = signed_package("nav-006-dateien");
    let database = directory.join("navdata.sqlite");
    let original = fs::read(&database).unwrap();

    // Ein Byte geändert, Größe gleich.
    let mut changed = original.clone();
    let middle = changed.len() / 2;
    changed[middle] ^= 0x01;
    fs::write(&database, &changed).unwrap();
    assert_eq!(
        open_package(&directory, &trusted()),
        Err(PackageError::ChecksumMismatch {
            path: "navdata.sqlite".to_owned()
        })
    );

    // Abgeschnitten und verlängert.
    fs::write(&database, &original[..original.len() - 10]).unwrap();
    assert_eq!(
        open_package(&directory, &trusted()),
        Err(PackageError::SizeMismatch {
            path: "navdata.sqlite".to_owned(),
            expected: manifest.files[0].bytes,
            found: manifest.files[0].bytes - 10,
        })
    );
    let mut longer = original.clone();
    longer.push(0);
    fs::write(&database, &longer).unwrap();
    assert!(matches!(
        open_package(&directory, &trusted()),
        Err(PackageError::SizeMismatch { .. })
    ));

    fs::remove_file(&database).unwrap();
    assert!(matches!(
        open_package(&directory, &trusted()),
        Err(PackageError::Io { .. })
    ));

    fs::write(&database, &original).unwrap();
    assert!(open_package(&directory, &trusted()).is_ok());

    // Die zweite Datei wird genauso geprüft.
    fs::write(directory.join("karte/basis.txt"), "erfundene Kartendatem\n").unwrap();
    assert_eq!(
        open_package(&directory, &trusted()),
        Err(PackageError::ChecksumMismatch {
            path: "karte/basis.txt".to_owned()
        })
    );
}

/// NAV-006: Auch ein gültig signiertes Manifest wird nicht blind befolgt:
/// Dateinamen dürfen nicht aus dem Paket herausführen, Format und Inhalt
/// müssen stimmen.
#[test]
fn nav_006_signed_manifest_is_still_validated() {
    let (directory, _) = signed_package("nav-006-inhalt");
    let good: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(directory.join(MANIFEST_FILE)).unwrap()).unwrap();
    let open_with = |change: &dyn Fn(&mut serde_json::Value)| {
        let mut manifest = good.clone();
        change(&mut manifest);
        replace_manifest(&directory, &manifest.to_string(), &PIPELINE_KEY);
        open_package(&directory, &trusted())
    };
    assert!(open_with(&|_| {}).is_ok());

    // Außerhalb des Paketordners liegt eine Datei, auf die ein Manifest zeigen könnte.
    fs::write(directory.parent().unwrap().join("nav-006-fremd.txt"), "x").unwrap();
    for path in [
        "../nav-006-fremd.txt",
        "karte/../../nav-006-fremd.txt",
        "/etc/hosts",
        "karte\\basis.txt",
        "./navdata.sqlite",
        "",
        MANIFEST_FILE,
        SIGNATURE_FILE,
    ] {
        let result = open_with(&|m| m["files"][0]["path"] = path.into());
        assert_eq!(
            result,
            Err(PackageError::UnsafePath {
                path: path.to_owned()
            }),
            "{path}"
        );
    }

    assert_eq!(
        open_with(&|m| m["format"] = 2.into()),
        Err(PackageError::UnsupportedFormat { found: 2 })
    );
    // Ein neueres Format darf anders aussehen und wird trotzdem als solches erkannt.
    replace_manifest(
        &directory,
        r#"{"format": 3, "inhalt": "ganz anders"}"#,
        &PIPELINE_KEY,
    );
    assert_eq!(
        open_package(&directory, &trusted()),
        Err(PackageError::UnsupportedFormat { found: 3 })
    );

    let malformed: [(&str, Change); 11] = [
        ("keine Quelle", &|m| m["sources"] = serde_json::json!([])),
        ("Quelle ohne Namen", &|m| {
            m["sources"][0]["name"] = " ".into()
        }),
        ("Datenstand kein Datum", &|m| {
            m["sources"][0]["as_of"] = "neulich".into()
        }),
        ("Datenstand fehlt", &|m| {
            m["sources"][0].as_object_mut().unwrap().remove("as_of");
        }),
        ("keine Datei", &|m| m["files"] = serde_json::json!([])),
        ("Prüfsumme zu kurz", &|m| {
            m["files"][0]["sha256"] = "abc".into()
        }),
        ("Prüfsumme groß geschrieben", &|m| {
            let upper = m["files"][0]["sha256"].as_str().unwrap().to_uppercase();
            m["files"][0]["sha256"] = upper.into();
        }),
        ("Datei doppelt", &|m| {
            let first = m["files"][0].clone();
            m["files"].as_array_mut().unwrap().push(first);
        }),
        ("Version leer", &|m| m["version"] = "".into()),
        ("Erstellt kein Datum", &|m| {
            m["created"] = "2026-13-01".into()
        }),
        ("unbekanntes Feld", &|m| m["zusatz"] = true.into()),
    ];
    for (what, change) in malformed {
        let result = open_with(change);
        assert!(
            matches!(result, Err(PackageError::ManifestMalformed { .. })),
            "{what}: {result:?}"
        );
    }
    fs::remove_file(directory.parent().unwrap().join("nav-006-fremd.txt")).unwrap();
}

/// NAV-006: Schon beim Bauen werden unbrauchbare Angaben abgelehnt.
#[test]
fn nav_006_describe_and_sign_validate_input() {
    let directory = fresh_dir("nav-006-bauen");
    fs::write(directory.join("daten.bin"), b"abc").unwrap();
    let describe = |sources: Vec<PackageSource>, files: &[&str]| {
        Manifest::describe(&directory, "DE", "1", date("2026-11-28"), sources, files)
    };

    // SHA-256 von „abc“ ist ein bekannter Wert (FIPS 180-4, Anhang B.1).
    let manifest = describe(sources(), &["daten.bin"]).unwrap();
    assert_eq!(manifest.files[0].bytes, 3);
    assert_eq!(
        manifest.files[0].sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );

    assert!(matches!(
        describe(sources(), &["fehlt.bin"]),
        Err(PackageError::Io { .. })
    ));
    assert!(matches!(
        describe(sources(), &["../daten.bin"]),
        Err(PackageError::UnsafePath { .. })
    ));
    assert!(matches!(
        describe(Vec::new(), &["daten.bin"]),
        Err(PackageError::ManifestMalformed { .. })
    ));
    assert!(matches!(
        describe(sources(), &[]),
        Err(PackageError::ManifestMalformed { .. })
    ));
    assert!(matches!(
        describe(sources(), &["daten.bin", "daten.bin"]),
        Err(PackageError::ManifestMalformed { .. })
    ));

    // Ein von Hand gebautes Manifest ohne Quelle wird nicht signiert.
    let mut without_source = manifest.clone();
    without_source.sources.clear();
    assert!(matches!(
        sign_package(&directory, &without_source, &PIPELINE_KEY),
        Err(PackageError::ManifestMalformed { .. })
    ));
    assert!(!directory.join(SIGNATURE_FILE).exists());
    assert_eq!(without_source.oldest_data(), None);

    // Eine große Datei wird stückweise gelesen und ergibt dieselbe Prüfsumme
    // wie am Stück gerechnet.
    use sha2::{Digest, Sha256};
    let big: Vec<u8> = (0..300_000_u32).map(|i| (i % 251) as u8).collect();
    fs::write(directory.join("gross.bin"), &big).unwrap();
    let manifest = describe(sources(), &["gross.bin"]).unwrap();
    let expected: String = Sha256::digest(&big)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(manifest.files[0].sha256, expected);
    assert_eq!(manifest.files[0].bytes, 300_000);
}

/// NAV-006: Der öffentliche Schlüssel folgt aus dem geheimen wie in RFC 8032
/// (Testvektor 1), und die Fehlermeldungen sind lesbar.
#[test]
fn nav_006_known_key_and_messages() {
    let secret = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    let public: String = public_key(&secret)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        public,
        "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a"
    );
    assert_ne!(public_key(&PIPELINE_KEY), public_key(&FOREIGN_KEY));

    let errors = [
        PackageError::Io {
            path: PathBuf::from("x"),
            detail: "weg".to_owned(),
        },
        PackageError::SignatureMalformed,
        PackageError::SignatureInvalid,
        PackageError::NoTrustedKey,
        PackageError::InvalidKey,
        PackageError::ManifestMalformed {
            detail: "x".to_owned(),
        },
        PackageError::UnsupportedFormat { found: 2 },
        PackageError::UnsafePath {
            path: "../x".to_owned(),
        },
        PackageError::SizeMismatch {
            path: "x".to_owned(),
            expected: 1,
            found: 2,
        },
        PackageError::ChecksumMismatch {
            path: "x".to_owned(),
        },
    ];
    for error in errors {
        assert!(!error.to_string().is_empty());
        let _: &dyn std::error::Error = &error;
    }
}

/// MAP-007: Das signierte Manifest lässt sich lesen, bevor die Dateien da
/// sind. Die App erfährt so aus geprüfter Quelle, was sie laden muss.
#[test]
fn map_007_signed_manifest_is_readable_before_the_files() {
    let (directory, manifest) = signed_package("map-007-manifest-zuerst");
    fs::remove_file(directory.join("navdata.sqlite")).unwrap();
    assert_eq!(
        read_signed_manifest(&directory, &trusted()).unwrap(),
        manifest
    );
    assert!(matches!(
        open_package(&directory, &trusted()),
        Err(PackageError::Io { .. })
    ));
    assert_eq!(
        read_signed_manifest(&directory, &[public_key(&FOREIGN_KEY)]),
        Err(PackageError::SignatureInvalid)
    );
    assert_eq!(
        read_signed_manifest(&directory, &[]),
        Err(PackageError::NoTrustedKey)
    );
}

/// MAP-007: Die schnelle Prüfung beim Start rechnet die Prüfsumme nur für
/// kleine Dateien. Eine falsche Größe fällt immer auf, eine veränderte kleine
/// Datei auch; eine veränderte große Datei findet erst die volle Prüfung.
#[test]
fn map_007_quick_check_always_checks_sizes() {
    let (directory, manifest) = signed_package("map-007-schnelle-pruefung");
    let small = directory.join("karte/basis.txt");
    let small_bytes = fs::metadata(&small).unwrap().len();
    let quick = FileCheck::Quick {
        full_up_to: small_bytes,
    };
    assert_eq!(
        open_package_with(&directory, &trusted(), quick).unwrap(),
        manifest
    );

    // Große Datei gleicher Größe, anderer Inhalt.
    let large = directory.join("navdata.sqlite");
    let mut bytes = fs::read(&large).unwrap();
    assert!(bytes.len() as u64 > small_bytes);
    bytes[100] ^= 0x01;
    fs::write(&large, &bytes).unwrap();
    assert!(open_package_with(&directory, &trusted(), quick).is_ok());
    assert_eq!(
        open_package_with(&directory, &trusted(), FileCheck::Full),
        Err(PackageError::ChecksumMismatch {
            path: "navdata.sqlite".to_owned()
        })
    );

    // Große Datei mit anderer Größe.
    bytes.push(0);
    fs::write(&large, &bytes).unwrap();
    assert!(matches!(
        open_package_with(&directory, &trusted(), quick),
        Err(PackageError::SizeMismatch { .. })
    ));
    bytes.pop();
    bytes[100] ^= 0x01;
    fs::write(&large, &bytes).unwrap();

    // Kleine Datei gleicher Größe, anderer Inhalt.
    let mut text = fs::read(&small).unwrap();
    text[0] ^= 0x01;
    fs::write(&small, text).unwrap();
    assert_eq!(
        open_package_with(&directory, &trusted(), quick),
        Err(PackageError::ChecksumMismatch {
            path: "karte/basis.txt".to_owned()
        })
    );
}
