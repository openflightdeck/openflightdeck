//! Nachweise für MAP-007 (Pakete laden) in `docs/parity.md`.
//!
//! Die „Ablage“ ist hier ein Ordner, aus dem der Test Dateien in den
//! Arbeitsordner kopiert, wie die App sie aus dem Netz lädt. Alle Inhalte
//! sind erfunden, der Schlüssel ist ein Testschlüssel. Nur die Liste der
//! Releases in `tests/data/` ist echt: die Antwort von GitHub vom 29.11.2026,
//! gekürzt auf die Felder, die hier eine Rolle spielen.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use ofd_core::install::{
    Asset, CATALOG_URL, DOWNLOAD_PREFIX, Download, InstallStep, Release, install, next_step,
    parse_catalog, staged_bytes,
};
use ofd_core::{CoreError, Library, PackageId, PackageKind};
use ofd_navdata::{
    CalendarDate, FileCheck, MANIFEST_FILE, Manifest, PackageError, PackageSource, SIGNATURE_FILE,
    public_key, sign_package, split_file,
};

const TEST_KEY: [u8; 32] = [5; 32];
const FOREIGN_KEY: [u8; 32] = [6; 32];

fn trusted() -> [[u8; 32]; 1] {
    [public_key(&TEST_KEY)]
}

fn fresh_dir(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Bytes, die sich nicht nach wenigen Zeichen wiederholen.
fn content(length: usize) -> Vec<u8> {
    (0..length)
        .map(|index| u8::try_from((index * 31 + index / 251) % 256).unwrap())
        .collect()
}

/// Ein Test mit eigener Ablage, eigenem Arbeitsordner und eigener
/// Paketablage.
struct Setup {
    /// Was auf der „Ablage“ liegt.
    remote: PathBuf,
    /// Arbeitsordner für dieses Paket.
    staging: PathBuf,
    /// Paketablage der App.
    library: PathBuf,
    release: Release,
}

/// Baut ein Release `name` mit der Datei `file` (`length` Byte), signiert mit
/// `key`. Mit `part_bytes` liegt die Datei in Teilen auf der Ablage.
fn setup(
    test: &str,
    name: &str,
    file: &str,
    length: usize,
    part_bytes: Option<u64>,
    key: &[u8; 32],
) -> Setup {
    let base = fresh_dir(test);
    let (remote, build) = (base.join("ablage"), base.join("bau"));
    std::fs::create_dir_all(&remote).unwrap();
    std::fs::create_dir_all(&build).unwrap();
    let id = PackageId::parse(name).unwrap();

    std::fs::write(build.join(file), content(length)).unwrap();
    let day = CalendarDate::new(2026, 11, 28).unwrap();
    let manifest = Manifest::describe(
        &build,
        &id.region.to_ascii_uppercase(),
        &id.version,
        day,
        vec![PackageSource {
            name: "Erfunden".to_owned(),
            as_of: day,
            license: "erfunden".to_owned(),
            attribution: "Erfundene Testdaten".to_owned(),
        }],
        &[file],
    )
    .unwrap();
    sign_package(&build, &manifest, key).unwrap();

    for small in [MANIFEST_FILE, SIGNATURE_FILE] {
        std::fs::copy(build.join(small), remote.join(small)).unwrap();
    }
    match part_bytes {
        Some(part_bytes) => {
            split_file(&build.join(file), &remote, part_bytes).unwrap();
        }
        None => {
            std::fs::copy(build.join(file), remote.join(file)).unwrap();
        }
    }
    let release = release_of(&remote, &id);
    Setup {
        remote,
        staging: base.join("arbeit").join(name),
        library: base.join("pakete"),
        release,
    }
}

/// Das Release, wie die Ablage es für den Ordner `remote` nennen würde.
fn release_of(remote: &Path, id: &PackageId) -> Release {
    let mut assets: Vec<Asset> = std::fs::read_dir(remote)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            Asset {
                url: format!("{DOWNLOAD_PREFIX}{}/{name}", id.name()),
                bytes: entry.metadata().unwrap().len(),
                name,
            }
        })
        .collect();
    assets.sort_by(|a, b| a.name.cmp(&b.name));
    Release {
        id: id.clone(),
        title: id.name(),
        assets,
    }
}

impl Setup {
    fn step(&self) -> Result<InstallStep, CoreError> {
        next_step(&self.release, &self.staging, &trusted())
    }

    /// Die Namen der Dateien, die als Nächstes zu laden sind.
    fn wanted(&self) -> Vec<String> {
        match self.step().unwrap() {
            InstallStep::Download(downloads) => {
                downloads.into_iter().map(|d| d.file_name).collect()
            }
            InstallStep::Ready => Vec::new(),
        }
    }

    /// „Lädt“ eine Datei: kopiert sie von der Ablage in den Arbeitsordner.
    fn fetch(&self, download: &Download) {
        assert!(download.url.starts_with(DOWNLOAD_PREFIX));
        assert!(download.url.ends_with(&download.file_name));
        let source = self.remote.join(&download.file_name);
        assert_eq!(std::fs::metadata(&source).unwrap().len(), download.bytes);
        std::fs::copy(source, self.staging.join(&download.file_name)).unwrap();
    }

    /// Lädt, bis nichts mehr fehlt, und nennt die Schritte.
    fn fetch_all(&self) -> Vec<Vec<String>> {
        let mut rounds = Vec::new();
        loop {
            match self.step().unwrap() {
                InstallStep::Ready => return rounds,
                InstallStep::Download(downloads) => {
                    assert!(rounds.len() < 10, "kein Ende: {rounds:?}");
                    for download in &downloads {
                        self.fetch(download);
                    }
                    rounds.push(downloads.into_iter().map(|d| d.file_name).collect());
                }
            }
        }
    }

    fn install(&self) -> Result<ofd_core::InstalledPackage, CoreError> {
        install(&self.release.id, &self.staging, &self.library, &trusted())
    }

    /// Geprüfte Pakete in der Ablage der App.
    fn installed(&self) -> Vec<String> {
        Library::scan(&self.library, &trusted(), FileCheck::Full)
            .unwrap()
            .packages()
            .iter()
            .map(|package| package.id.name())
            .collect()
    }

    /// Ob in der Ablage der App irgendetwas liegt, geprüft oder nicht.
    fn library_is_empty(&self) -> bool {
        match std::fs::read_dir(&self.library) {
            Ok(mut entries) => entries.next().is_none(),
            Err(_) => true,
        }
    }
}

/// MAP-007: Ein Paket mit geteilter Datei wird Schritt für Schritt geladen:
/// erst Manifest und Signatur, dann die Teileliste, dann die Teile. Danach
/// liegt es zusammengesetzt und geprüft in der Ablage, ohne Teile und Liste.
#[test]
fn map_007_split_package_is_loaded_joined_and_checked() {
    let test = setup(
        "map-007-geteilt",
        "karte-de-2026-11-28.1",
        "germany.pmtiles",
        2500,
        Some(1000),
        &TEST_KEY,
    );
    let rounds = test.fetch_all();
    assert_eq!(
        rounds,
        [
            vec!["manifest.json", "manifest.sig"],
            vec!["germany.pmtiles.teile.json"],
            vec![
                "germany.pmtiles.teil-000",
                "germany.pmtiles.teil-001",
                "germany.pmtiles.teil-002"
            ],
        ]
    );
    let on_remote: u64 = std::fs::read_dir(&test.remote)
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .sum();
    assert_eq!(test.release.total_bytes(), on_remote);
    // Bis hierher liegt in der Ablage der App nichts.
    assert!(test.library_is_empty());

    let package = test.install().unwrap();
    assert_eq!(package.id.kind, PackageKind::BaseMap);
    assert!(package.fully_checked);
    assert_eq!(
        package.directory,
        test.library.join("karte-de-2026-11-28.1")
    );
    assert_eq!(
        std::fs::read(package.data_file().unwrap()).unwrap(),
        content(2500)
    );
    let mut files: Vec<String> = std::fs::read_dir(&package.directory)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(files, ["germany.pmtiles", "manifest.json", "manifest.sig"]);
    assert!(!test.staging.exists());
    assert_eq!(test.installed(), ["karte-de-2026-11-28.1"]);
}

/// MAP-007: Der Fortschritt eines Downloads zählt, was schon vollständig im
/// Arbeitsordner liegt. Er beginnt bei null, wächst mit jeder Datei um ihre
/// Größe und endet genau bei der Größe des Pakets, nie darüber. Früher
/// rechnete die App selbst und zeigte bei der Basiskarte nach dem ersten
/// Schritt einen vollen Balken und am Ende mehr als die Paketgröße.
#[test]
fn map_007_progress_counts_what_is_staged_and_never_exceeds_the_total() {
    let test = setup(
        "map-007-fortschritt",
        "karte-de-2026-11-28.1",
        "germany.pmtiles",
        2500,
        Some(1000),
        &TEST_KEY,
    );
    let total = test.release.total_bytes();
    assert_eq!(staged_bytes(&test.release, &test.staging), 0);

    let mut seen = vec![0];
    loop {
        let InstallStep::Download(downloads) = test.step().unwrap() else {
            break;
        };
        for download in &downloads {
            let before = staged_bytes(&test.release, &test.staging);
            test.fetch(download);
            let after = staged_bytes(&test.release, &test.staging);
            assert_eq!(after, before + download.bytes, "{}", download.file_name);
            assert!(after <= total);
            seen.push(after);
        }
    }
    // Nach Manifest und Signatur ist der Balken noch fast leer.
    assert!(seen[2] < total / 4, "{seen:?}");
    assert_eq!(*seen.last().unwrap(), total);

    // Ein angefangenes Teil zählt nicht, ein fremdes auch nicht.
    let part = test.staging.join("germany.pmtiles.teil-001");
    std::fs::write(&part, vec![0_u8; 400]).unwrap();
    std::fs::write(test.staging.join("fremd.bin"), vec![0_u8; 5000]).unwrap();
    assert_eq!(staged_bytes(&test.release, &test.staging), total - 1000);
    // Ohne Arbeitsordner ist nichts geladen.
    assert_eq!(staged_bytes(&test.release, &test.staging.join("fehlt")), 0);
}

/// MAP-007: Ein Paket mit ungeteilter Datei kommt in zwei Schritten.
#[test]
fn map_007_plain_package_is_loaded_and_checked() {
    let test = setup(
        "map-007-ungeteilt",
        "navdata-de-2026-11-28.1",
        "navdata.sqlite",
        700,
        None,
        &TEST_KEY,
    );
    assert_eq!(
        test.fetch_all(),
        [
            vec!["manifest.json", "manifest.sig"],
            vec!["navdata.sqlite"]
        ]
    );
    let package = test.install().unwrap();
    assert_eq!(package.id.kind, PackageKind::Navdata);
    assert_eq!(test.installed(), ["navdata-de-2026-11-28.1"]);

    // Ein zweites Mal dasselbe Paket: Das geprüfte bleibt stehen.
    let rounds = test.fetch_all();
    assert_eq!(rounds.len(), 2);
    assert_eq!(
        test.install(),
        Err(CoreError::AlreadyInstalled {
            package: "navdata-de-2026-11-28.1".to_owned()
        })
    );
    assert_eq!(test.installed(), ["navdata-de-2026-11-28.1"]);
}

/// MAP-007: Ein abgebrochener Download hinterlässt kein halbes Paket. Die
/// Ablage der App bleibt leer, und der nächste Versuch lädt nur, was fehlt.
#[test]
fn map_007_aborted_download_leaves_no_half_package() {
    let test = setup(
        "map-007-abgebrochen",
        "karte-de-2026-11-28.1",
        "germany.pmtiles",
        2500,
        Some(1000),
        &TEST_KEY,
    );
    // Manifest, Signatur und Liste sind da, dazu ein ganzes Teil und der
    // Anfang eines zweiten.
    for _ in 0..2 {
        let InstallStep::Download(downloads) = test.step().unwrap() else {
            panic!("zu früh fertig");
        };
        for download in &downloads {
            test.fetch(download);
        }
    }
    let InstallStep::Download(parts) = test.step().unwrap() else {
        panic!("zu früh fertig");
    };
    test.fetch(&parts[0]);
    std::fs::write(test.staging.join(&parts[1].file_name), vec![0_u8; 400]).unwrap();

    // Einrichten geht jetzt nicht, und in der Ablage der App liegt nichts.
    assert_eq!(
        test.install(),
        Err(CoreError::Package(PackageError::SizeMismatch {
            path: "germany.pmtiles.teil-001".to_owned(),
            expected: 1000,
            found: 400
        }))
    );
    assert!(test.library_is_empty());
    assert!(test.installed().is_empty());
    assert!(!test.staging.join("germany.pmtiles").exists());

    // Der nächste Versuch verlangt das angefangene und das fehlende Teil,
    // nicht das ganze Paket; der Rest des angefangenen ist entfernt.
    assert_eq!(
        test.wanted(),
        ["germany.pmtiles.teil-001", "germany.pmtiles.teil-002"]
    );
    assert!(!test.staging.join("germany.pmtiles.teil-001").exists());
    assert!(test.staging.join("germany.pmtiles.teil-000").exists());

    test.fetch_all();
    test.install().unwrap();
    assert_eq!(test.installed(), ["karte-de-2026-11-28.1"]);
}

/// MAP-007: Ein beschädigtes Teil wird benannt und allein neu geladen; die
/// Ablage der App bleibt bis zum Erfolg leer.
#[test]
fn map_007_damaged_part_is_loaded_again() {
    let test = setup(
        "map-007-teil-beschaedigt",
        "karte-de-2026-11-28.1",
        "germany.pmtiles",
        2500,
        Some(1000),
        &TEST_KEY,
    );
    test.fetch_all();
    let damaged = test.staging.join("germany.pmtiles.teil-001");
    let mut bytes = std::fs::read(&damaged).unwrap();
    bytes[10] ^= 0x01;
    std::fs::write(&damaged, bytes).unwrap();

    assert_eq!(
        test.install(),
        Err(CoreError::Package(PackageError::ChecksumMismatch {
            path: "germany.pmtiles.teil-001".to_owned()
        }))
    );
    assert!(test.library_is_empty());
    assert_eq!(test.wanted(), ["germany.pmtiles.teil-001"]);

    test.fetch_all();
    test.install().unwrap();
    assert_eq!(test.installed(), ["karte-de-2026-11-28.1"]);
}

/// MAP-007: Eine ungeteilte Datei mit richtiger Größe und falschem Inhalt
/// fällt bei der Prüfung auf, wird entfernt und neu geladen.
#[test]
fn map_007_damaged_file_is_loaded_again() {
    let test = setup(
        "map-007-datei-beschaedigt",
        "navdata-de-2026-11-28.1",
        "navdata.sqlite",
        700,
        None,
        &TEST_KEY,
    );
    test.fetch_all();
    let damaged = test.staging.join("navdata.sqlite");
    let mut bytes = std::fs::read(&damaged).unwrap();
    bytes[10] ^= 0x01;
    std::fs::write(&damaged, bytes).unwrap();

    assert_eq!(
        test.install(),
        Err(CoreError::Package(PackageError::ChecksumMismatch {
            path: "navdata.sqlite".to_owned()
        }))
    );
    assert!(test.library_is_empty());
    assert_eq!(test.wanted(), ["navdata.sqlite"]);
    test.fetch_all();
    test.install().unwrap();
    assert_eq!(test.installed(), ["navdata-de-2026-11-28.1"]);
}

/// MAP-007: Passt die Signatur nicht zu einem Schlüssel der App, endet das
/// Laden nach den ersten beiden kleinen Dateien. Die große Datei wird gar
/// nicht erst verlangt.
#[test]
fn map_007_foreign_signature_stops_before_the_big_files() {
    let test = setup(
        "map-007-fremd-signiert",
        "karte-de-2026-11-28.1",
        "germany.pmtiles",
        2500,
        Some(1000),
        &FOREIGN_KEY,
    );
    assert_eq!(test.wanted(), ["manifest.json", "manifest.sig"]);
    let InstallStep::Download(first) = test.step().unwrap() else {
        panic!("zu früh fertig");
    };
    for download in &first {
        test.fetch(download);
    }
    assert_eq!(
        test.step(),
        Err(CoreError::Package(PackageError::SignatureInvalid))
    );
    // Manifest und Signatur sind wieder weg; mehr wurde nie verlangt.
    assert!(std::fs::read_dir(&test.staging).unwrap().next().is_none());
    assert!(matches!(
        test.install(),
        Err(CoreError::Package(PackageError::Io { .. }))
    ));
    assert!(test.library_is_empty());
}

/// MAP-007: Ein gültig signiertes Paket unter falschem Namen wird nicht
/// eingerichtet: andere Version, andere Region oder andere Art.
#[test]
fn map_007_valid_package_under_the_wrong_name_is_refused() {
    for (test_name, wrong) in [
        ("map-007-falsche-version", "karte-de-2026-12-24.1"),
        ("map-007-falsche-region", "karte-at-2026-11-28.1"),
        ("map-007-falsche-art", "luftfahrtlayer-de-2026-11-28.1"),
    ] {
        let mut test = setup(
            test_name,
            "karte-de-2026-11-28.1",
            "germany.pmtiles",
            700,
            None,
            &TEST_KEY,
        );
        // Die Ablage bietet das Paket unter einem anderen Namen an.
        let wrong_id = PackageId::parse(wrong).unwrap();
        test.release = release_of(&test.remote, &wrong_id);
        let InstallStep::Download(first) = test.step().unwrap() else {
            panic!("zu früh fertig");
        };
        for download in &first {
            test.fetch(download);
        }
        assert_eq!(
            test.step(),
            Err(CoreError::WrongPackage {
                expected: wrong.to_owned()
            }),
            "{wrong}"
        );
        assert!(std::fs::read_dir(&test.staging).unwrap().next().is_none());

        // Auch wer die Dateien am Kern vorbei in den Arbeitsordner legt,
        // bekommt das Paket nicht unter dem falschen Namen eingerichtet.
        for name in [MANIFEST_FILE, SIGNATURE_FILE, "germany.pmtiles"] {
            std::fs::copy(test.remote.join(name), test.staging.join(name)).unwrap();
        }
        assert_eq!(
            test.install(),
            Err(CoreError::WrongPackage {
                expected: wrong.to_owned()
            }),
            "{wrong}"
        );
        assert!(test.library_is_empty());
    }
}

/// MAP-007: Nennt das Manifest eine Datei, die es auf der Ablage weder ganz
/// noch in Teilen gibt, oder mit anderer Größe, wird das gesagt.
#[test]
fn map_007_incomplete_release_is_named() {
    let mut test = setup(
        "map-007-release-unvollstaendig",
        "karte-de-2026-11-28.1",
        "germany.pmtiles",
        2500,
        Some(1000),
        &TEST_KEY,
    );
    let complete = test.release.clone();

    // Ein Teil fehlt auf der Ablage.
    test.release
        .assets
        .retain(|asset| asset.name != "germany.pmtiles.teil-001");
    for _ in 0..2 {
        let InstallStep::Download(downloads) = test.step().unwrap() else {
            panic!("zu früh fertig");
        };
        for download in &downloads {
            test.fetch(download);
        }
    }
    assert_eq!(
        test.step(),
        Err(CoreError::ReleaseIncomplete {
            release: "karte-de-2026-11-28.1".to_owned(),
            file: "germany.pmtiles.teil-001".to_owned()
        })
    );

    // Ein Teil hat auf der Ablage eine andere Größe als in der Liste.
    test.release = complete.clone();
    for asset in &mut test.release.assets {
        if asset.name == "germany.pmtiles.teil-002" {
            asset.bytes += 1;
        }
    }
    assert_eq!(
        test.step(),
        Err(CoreError::ReleaseIncomplete {
            release: "karte-de-2026-11-28.1".to_owned(),
            file: "germany.pmtiles.teil-002".to_owned()
        })
    );

    // Weder die Datei noch ihre Teileliste liegt auf der Ablage.
    test.release = complete;
    test.release
        .assets
        .retain(|asset| !asset.name.contains("teil"));
    std::fs::remove_file(test.staging.join("germany.pmtiles.teile.json")).unwrap();
    assert_eq!(
        test.step(),
        Err(CoreError::ReleaseIncomplete {
            release: "karte-de-2026-11-28.1".to_owned(),
            file: "germany.pmtiles".to_owned()
        })
    );

    // Ohne Manifest gibt es gar nichts zu laden.
    test.release
        .assets
        .retain(|asset| asset.name != MANIFEST_FILE);
    std::fs::remove_file(test.staging.join(MANIFEST_FILE)).unwrap();
    assert_eq!(
        test.step(),
        Err(CoreError::ReleaseIncomplete {
            release: "karte-de-2026-11-28.1".to_owned(),
            file: MANIFEST_FILE.to_owned()
        })
    );
    assert!(test.library_is_empty());
}

/// MAP-007: Eine Teileliste, die etwas anderes beschreibt als das signierte
/// Manifest, wird verworfen.
#[test]
fn map_007_part_list_must_match_the_signed_manifest() {
    let test = setup(
        "map-007-liste-passt-nicht",
        "karte-de-2026-11-28.1",
        "germany.pmtiles",
        2500,
        Some(1000),
        &TEST_KEY,
    );
    // Auf der Ablage liegt die Liste einer anderen Datei gleicher Größe.
    let other = fresh_dir("map-007-liste-passt-nicht-andere");
    let mut bytes = content(2500);
    bytes[0] ^= 0x01;
    std::fs::write(other.join("germany.pmtiles"), bytes).unwrap();
    let parts = fresh_dir("map-007-liste-passt-nicht-teile");
    split_file(&other.join("germany.pmtiles"), &parts, 1000).unwrap();
    std::fs::copy(
        parts.join("germany.pmtiles.teile.json"),
        test.remote.join("germany.pmtiles.teile.json"),
    )
    .unwrap();

    for _ in 0..2 {
        let InstallStep::Download(downloads) = test.step().unwrap() else {
            panic!("zu früh fertig");
        };
        for download in &downloads {
            test.fetch(download);
        }
    }
    assert!(matches!(
        test.step(),
        Err(CoreError::Package(PackageError::PartListMalformed { .. }))
    ));
    assert!(!test.staging.join("germany.pmtiles.teile.json").exists());
    assert!(test.library_is_empty());
}

/// MAP-007: Aus der Liste der Releases von GitHub liest der Kern die vier
/// veröffentlichten Pakete für DE mit ihren Dateien.
#[test]
fn map_007_catalog_lists_the_published_packages() {
    assert!(CATALOG_URL.starts_with("https://api.github.com/repos/openflightdeck/"));
    let json = include_bytes!("data/releases-2026-11-29.json");
    let releases = parse_catalog(json).unwrap();
    let names: Vec<String> = releases.iter().map(|r| r.id.name()).collect();
    assert_eq!(
        names,
        [
            "navdata-de-2026-11-28.1",
            "luftfahrtlayer-de-2026-11-28.1",
            "karte-de-2026-11-28.1",
            "gelaende-de-2026-11-29.1",
        ]
    );
    let base = &releases[2];
    assert_eq!(base.title, "Basiskarte DE 2026-11-28.1");
    let assets: Vec<(&str, u64)> = base
        .assets
        .iter()
        .map(|asset| (asset.name.as_str(), asset.bytes))
        .collect();
    assert_eq!(
        assets,
        [
            ("germany.pmtiles.teil-000", 1_073_741_824),
            ("germany.pmtiles.teil-001", 1_073_741_824),
            ("germany.pmtiles.teil-002", 988_320_398),
            ("germany.pmtiles.teile.json", 660),
            ("manifest.json", 578),
            ("manifest.sig", 129),
        ]
    );
    assert_eq!(base.total_bytes(), 3_135_805_413);
    for release in &releases {
        for asset in &release.assets {
            assert_eq!(
                asset.url,
                format!("{DOWNLOAD_PREFIX}{}/{}", release.id.name(), asset.name)
            );
        }
    }
}

/// MAP-007: Die Liste der Releases ist nicht signiert. Der Kern nimmt daraus
/// nur, was nach einem Paket der eigenen Ablage aussieht, und je Art das
/// neueste.
#[test]
fn map_007_catalog_is_read_defensively() {
    let asset = |release: &str, name: &str| {
        format!(
            r#"{{"name":"{name}","size":10,"browser_download_url":"{DOWNLOAD_PREFIX}{release}/{name}"}}"#
        )
    };
    let release = |tag: &str, extra: &str, assets: &[String]| {
        format!(
            r#"{{"tag_name":"{tag}","name":"Titel {tag}"{extra},"assets":[{}]}}"#,
            assets.join(",")
        )
    };
    let json = format!(
        "[{}]",
        [
            // Zwei Fassungen der Navigationsdaten: Die mit der höheren
            // Nummer gewinnt, auch wenn sie als Text kleiner wäre.
            release(
                "navdata-de-2026-11-28.9",
                "",
                &[asset("navdata-de-2026-11-28.9", "manifest.json")]
            ),
            release(
                "navdata-de-2026-11-28.10",
                "",
                &[asset("navdata-de-2026-11-28.10", "manifest.json")]
            ),
            // Ein Entwurf zählt nicht.
            release(
                "navdata-de-2026-12-31.1",
                r#","draft":true"#,
                &[asset("navdata-de-2026-12-31.1", "manifest.json")]
            ),
            // Kein Paket: ein Release der App.
            release("v1.0.0", "", &[asset("v1.0.0", "OpenFlightDeck.ipa")]),
            // Eine Datei von einer fremden Adresse macht das Release unbrauchbar.
            r#"{"tag_name":"karte-de-2026-11-28.1","assets":[{"name":"manifest.json","size":10,"browser_download_url":"https://example.org/manifest.json"}]}"#
                .to_owned(),
            // Ebenso eine Datei, die unter einem anderen Release liegt.
            release(
                "gelaende-de-2026-11-29.1",
                "",
                &[asset("gelaende-de-2026-11-29.2", "manifest.json")]
            ),
            // Und ein Dateiname, der aus dem Arbeitsordner herausführen würde.
            format!(
                r#"{{"tag_name":"schummerung-de-2026-11-29.1","assets":[{{"name":"../manifest.json","size":10,"browser_download_url":"{DOWNLOAD_PREFIX}schummerung-de-2026-11-29.1/../manifest.json"}}]}}"#
            ),
            // Eine zweite Region steht für sich.
            release(
                "navdata-at-2026-11-20.1",
                "",
                &[asset("navdata-at-2026-11-20.1", "manifest.json")]
            ),
        ]
        .join(",")
    );
    let releases = parse_catalog(json.as_bytes()).unwrap();
    let names: Vec<String> = releases.iter().map(|r| r.id.name()).collect();
    assert_eq!(
        names,
        ["navdata-at-2026-11-20.1", "navdata-de-2026-11-28.10"]
    );
    assert_eq!(releases[1].title, "Titel navdata-de-2026-11-28.10");

    for bad in ["", "{}", "[1]", r#"[{"name":"ohne tag"}]"#, "kein json"] {
        assert!(
            matches!(
                parse_catalog(bad.as_bytes()),
                Err(CoreError::Catalog { .. })
            ),
            "{bad}"
        );
    }
    assert_eq!(parse_catalog(b"[]").unwrap(), []);
    let huge = vec![b' '; (4 << 20) + 1];
    assert!(matches!(
        parse_catalog(&huge),
        Err(CoreError::Catalog { .. })
    ));
}
