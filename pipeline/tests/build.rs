//! Nachweise für NAV-007 (Paketbau) in `docs/parity.md`.
//!
//! Die Eingabedateien sind erfunden, siehe `tests/data/README.md`. Der
//! Schlüssel ist ein Testschlüssel aus festen Bytes und schützt nichts.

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

use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, IssueKind, MANIFEST_FILE, NavStore, SIGNATURE_FILE, open_package, public_key,
};
use ofd_pipeline::{
    BuildConfig, DATABASE_FILE, Outcome, PipelineError, build_package, date_from_unix_days,
    public_key_hex, read_signing_key, report_path, today_utc,
};
use ofd_units::Distance;

const TEST_KEY: [u8; 32] = [42; 32];

fn date(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

/// Leerer Arbeitsbereich für einen Test; das Paket entsteht in `<bereich>/paket`.
fn workspace(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn config(prefix: &str, workspace: &std::path::Path) -> BuildConfig {
    BuildConfig {
        input_dir: data_dir(),
        prefix: prefix.to_owned(),
        as_of: date("2026-11-28"),
        region: "DE".to_owned(),
        version: "2026-11-29.1".to_owned(),
        created: date("2026-11-29"),
        source_name: "Beispielquelle".to_owned(),
        source_license: "erfunden".to_owned(),
        source_attribution: "Erfundene Beispieldaten".to_owned(),
        output_dir: workspace.join("paket"),
        signing_key: TEST_KEY,
    }
}

/// NAV-007: Aus einem sauberen Bestand entsteht ein signiertes Paket, das
/// sich so öffnen lässt, wie die App es tun wird.
#[test]
fn nav_007_clean_input_becomes_signed_package() {
    let workspace = workspace("nav-007-gut");
    let config = config("gut", &workspace);
    let report = build_package(&config).unwrap();

    assert_eq!(report.counts.airspaces, 2);
    assert_eq!(report.counts.airports, 1);
    assert_eq!(report.counts.navaids, 1);
    assert_eq!(report.counts.obstacles, 2);
    assert_eq!(report.counts.reporting_points, 1);
    assert!(report.issues.is_empty(), "{:?}", report.issues);
    assert_eq!(report.blocking(), 0);
    let Outcome::Published(manifest) = &report.outcome else {
        panic!("kein Paket: {:?}", report.outcome);
    };

    // Der Ordner enthält genau das Paket; der Arbeitsordner ist weg.
    let mut names: Vec<String> = fs::read_dir(&config.output_dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, [MANIFEST_FILE, SIGNATURE_FILE, DATABASE_FILE]);
    assert!(!workspace.join("paket.unfertig").exists());

    // Öffnen wie die App: Signatur und Prüfsummen, dann die Datenbank.
    let opened = open_package(&config.output_dir, &[public_key(&TEST_KEY)]).unwrap();
    assert_eq!(&opened, manifest);
    assert_eq!(opened.region, "DE");
    assert_eq!(opened.version, "2026-11-29.1");
    assert_eq!(opened.created, date("2026-11-29"));
    assert_eq!(opened.sources.len(), 1);
    assert_eq!(opened.sources[0].name, "Beispielquelle");
    assert_eq!(opened.sources[0].as_of, date("2026-11-28"));
    assert_eq!(opened.sources[0].license, "erfunden");
    assert_eq!(opened.files.len(), 1);
    assert_eq!(opened.files[0].path, DATABASE_FILE);
    assert!(open_package(&config.output_dir, &[public_key(&[1; 32])]).is_err());

    let store = NavStore::open(&config.output_dir.join(DATABASE_FILE)).unwrap();
    let here = store
        .airspaces_at(LatLon::new(51.07, 9.15).unwrap())
        .unwrap();
    let mut found: Vec<&str> = here.iter().map(|a| a.name.as_str()).collect();
    found.sort();
    assert_eq!(found, ["BAU CTR EINS", "BAU TMZ ZWEI"]);
    assert!(here.iter().all(|a| a.origin.as_of == date("2026-11-28")));
    let near = store
        .airports_near(
            LatLon::new(51.05, 9.1).unwrap(),
            Distance::from_nm(5.0).unwrap(),
        )
        .unwrap();
    assert_eq!(near[0].0.icao.as_deref(), Some("XXBA"));

    // Der Bericht liegt neben dem Paket und nennt Stand und Ergebnis.
    assert_eq!(report.report_path, workspace.join("paket-bericht.txt"));
    assert_eq!(report.report_path, report_path(&config.output_dir));
    let text = fs::read_to_string(&report.report_path).unwrap();
    assert!(
        text.contains("Paket DE 2026-11-29.1 vom 2026-11-29"),
        "{text}"
    );
    assert!(text.contains("Quelle: Beispielquelle, Datenstand 2026-11-28"));
    assert!(text.contains("Lufträume:   2"));
    assert!(text.contains("Mängel: 0 blockierend, 0 Hinweise"));
    assert!(text.contains("Ergebnis: Paket gebaut"));
}

/// NAV-007: Blockiert ein Mangel, entsteht kein Paket. Der Bericht liegt
/// trotzdem vor und nennt jeden Mangel.
#[test]
fn nav_007_blocking_issue_stops_the_build() {
    let workspace = workspace("nav-007-mangel");
    let config = config("mangel", &workspace);
    let report = build_package(&config).unwrap();

    assert_eq!(report.outcome, Outcome::Stopped);
    // Das offene Polygon, dazu der doppelte Flugplatz zweimal: gleiche
    // Kennung und gleiche ICAO-Kennung.
    assert_eq!(report.blocking(), 3);
    let kinds: Vec<IssueKind> = report.issues.iter().map(|issue| issue.kind).collect();
    assert!(kinds.contains(&IssueKind::OpenPolygon));
    assert!(kinds.contains(&IssueKind::Duplicate));

    // Nichts, das wie ein Paket aussieht.
    assert!(!config.output_dir.exists());
    assert!(!workspace.join("paket.unfertig").exists());
    let left: Vec<String> = fs::read_dir(&workspace)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(left, ["paket-bericht.txt"]);

    let text = fs::read_to_string(&report.report_path).unwrap();
    assert!(text.contains("Mängel: 3 blockierend, 0 Hinweise"), "{text}");
    assert!(text.contains("Ergebnis: GESTOPPT, kein Paket"));
    assert!(text.contains("STOPP: openAIP „BAU OFFEN“ (bau-asp-3)"));
    assert!(text.contains("bau-apt-1"));
}

/// NAV-007: Ein vorhandenes Paket oder ein vorhandener Bericht wird nie
/// überschrieben.
#[test]
fn nav_007_never_overwrites() {
    let workspace = workspace("nav-007-ueberschreiben");
    let config = config("gut", &workspace);
    build_package(&config).unwrap();
    let manifest_before = fs::read(config.output_dir.join(MANIFEST_FILE)).unwrap();

    assert_eq!(
        build_package(&config),
        Err(PipelineError::OutputExists {
            path: config.output_dir.clone()
        })
    );
    assert_eq!(
        fs::read(config.output_dir.join(MANIFEST_FILE)).unwrap(),
        manifest_before
    );

    // Auch ein übrig gebliebener Bericht oder Arbeitsordner hält den Bau an.
    fs::remove_dir_all(&config.output_dir).unwrap();
    assert!(matches!(
        build_package(&config),
        Err(PipelineError::OutputExists { path }) if path.ends_with("paket-bericht.txt")
    ));
    fs::remove_file(workspace.join("paket-bericht.txt")).unwrap();
    fs::create_dir_all(workspace.join("paket.unfertig")).unwrap();
    assert!(matches!(
        build_package(&config),
        Err(PipelineError::OutputExists { path }) if path.ends_with("paket.unfertig")
    ));
}

/// NAV-007: Fehlende Eingaben und fehlende Angaben zur Quelle sind Fehler,
/// bevor irgendetwas geschrieben wird.
#[test]
fn nav_007_missing_input_and_missing_source_details() {
    let workspace = workspace("nav-007-eingabe");
    let missing = config("gibt-es-nicht", &workspace);
    assert!(matches!(
        build_package(&missing),
        Err(PipelineError::Io { path, .. }) if path.ends_with("gibt-es-nicht_asp.json")
    ));

    for clear in [
        |c: &mut BuildConfig| c.region.clear(),
        |c: &mut BuildConfig| c.version = "  ".to_owned(),
        |c: &mut BuildConfig| c.source_name.clear(),
        |c: &mut BuildConfig| c.source_license.clear(),
        |c: &mut BuildConfig| c.source_attribution.clear(),
    ] {
        let mut incomplete = config("gut", &workspace);
        clear(&mut incomplete);
        assert!(matches!(
            build_package(&incomplete),
            Err(PipelineError::Usage(_))
        ));
    }
    assert_eq!(fs::read_dir(&workspace).unwrap().count(), 0);

    // Eine Datei, die kein JSON ist, bricht den Bau ab.
    let broken_input = workspace.join("eingabe");
    fs::create_dir_all(&broken_input).unwrap();
    for kind in ["asp", "apt", "nav", "obs", "rpp"] {
        fs::copy(
            data_dir().join(format!("gut_{kind}.json")),
            broken_input.join(format!("gut_{kind}.json")),
        )
        .unwrap();
    }
    fs::write(broken_input.join("gut_nav.json"), "kein JSON").unwrap();
    let mut broken = config("gut", &workspace);
    broken.input_dir = broken_input;
    assert!(matches!(
        build_package(&broken),
        Err(PipelineError::Navdata(_))
    ));
    assert!(!broken.output_dir.exists());
}

/// NAV-007: Die Schlüsseldatei wird streng gelesen, und ihr Inhalt erscheint
/// in keiner Meldung.
#[test]
fn nav_007_signing_key_file() {
    let workspace = workspace("nav-007-schluessel");
    let path = workspace.join("pipeline.key");
    let hex = "2a".repeat(32);
    fs::write(&path, format!("{hex}\n")).unwrap();
    assert_eq!(read_signing_key(&path).unwrap(), TEST_KEY);
    assert_eq!(public_key_hex(&TEST_KEY).len(), 64);
    assert_ne!(public_key_hex(&TEST_KEY), hex);

    for bad in [
        "",
        "abc",
        &"zz".repeat(32),
        &"2a".repeat(31),
        &"2a".repeat(33),
        &"ä".repeat(32),
    ] {
        fs::write(&path, bad).unwrap();
        let error = read_signing_key(&path).unwrap_err();
        assert!(matches!(error, PipelineError::KeyFile { .. }), "{bad}");
        if !bad.is_empty() {
            assert!(!error.to_string().contains(bad));
        }
    }
    assert!(matches!(
        read_signing_key(&workspace.join("fehlt.key")),
        Err(PipelineError::Io { .. })
    ));

    // Auch die Debug-Ausgabe der Einstellungen verrät den Schlüssel nicht.
    let debug = format!("{:?}", config("gut", &workspace));
    assert!(debug.contains("(geheim)"));
    assert!(!debug.contains("42, 42"));
}

/// NAV-007: Das Programm selbst: Ende mit 0 bei gebautem Paket, mit 2 bei
/// blockierenden Mängeln, mit 1 bei falschem Aufruf.
#[test]
fn nav_007_command_line() {
    let workspace = workspace("nav-007-programm");
    let key_file = workspace.join("pipeline.key");
    fs::write(&key_file, "2a".repeat(32)).unwrap();
    let run = |prefix: &str, out: &str, extra: &[&str]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ofd-pipeline"));
        command
            .arg("build")
            .args(["--input", data_dir().to_str().unwrap()])
            .args(["--prefix", prefix])
            .args(["--as-of", "2026-11-28"])
            .args(["--region", "DE"])
            .args(["--version", "2026-11-29.1"])
            .args(["--source", "Beispielquelle"])
            .args(["--license", "erfunden"])
            .args(["--attribution", "Erfundene Beispieldaten"])
            .args(["--out", workspace.join(out).to_str().unwrap()])
            .args(["--key-file", key_file.to_str().unwrap()])
            .args(extra);
        command.output().unwrap()
    };

    let good = run("gut", "gut", &[]);
    let stdout = String::from_utf8_lossy(&good.stdout);
    assert_eq!(good.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("2 Lufträume, 1 Flugplätze"), "{stdout}");
    assert!(stdout.contains(&public_key_hex(&TEST_KEY)));
    assert!(!stdout.contains(&"2a".repeat(32)));
    // Ohne --created gilt der heutige Tag.
    let manifest = open_package(&workspace.join("gut"), &[public_key(&TEST_KEY)]).unwrap();
    assert!(manifest.created >= date("2026-11-28"));
    assert!(manifest.created <= today_utc().unwrap());

    let stopped = run("mangel", "mangel", &[]);
    assert_eq!(stopped.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&stopped.stdout).contains("GESTOPPT"));
    assert!(!workspace.join("mangel").exists());

    let again = run("gut", "gut", &[]);
    assert_eq!(again.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&again.stderr).contains("existiert bereits"));

    let unknown = run("gut", "neu", &["--farbe", "blau"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("--farbe"));
    assert!(!workspace.join("neu").exists());

    let bin = env!("CARGO_BIN_EXE_ofd-pipeline");
    let public = Command::new(bin)
        .args(["public-key", "--key-file", key_file.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&public.stdout).trim(),
        public_key_hex(&TEST_KEY)
    );
    let help = Command::new(bin).output().unwrap();
    assert_eq!(help.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&help.stdout).contains("public-key"));
    let nonsense = Command::new(bin).arg("backen").output().unwrap();
    assert_eq!(nonsense.status.code(), Some(1));
    let incomplete = Command::new(bin)
        .args(["build", "--prefix", "gut"])
        .output()
        .unwrap();
    assert_eq!(incomplete.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&incomplete.stderr).contains("fehlt"));
}

/// NAV-007: Der Bautag aus der Systemuhr: Umrechnung von Tagen seit 1970 in
/// ein Kalenderdatum.
#[test]
fn nav_007_date_from_unix_days() {
    for (days, expected) in [
        (0, "1970-01-01"),
        (58, "1970-02-28"),
        (59, "1970-03-01"),
        (365, "1971-01-01"),
        (789, "1972-02-29"),
        (790, "1972-03-01"),
        (10_957, "2000-01-01"),
        (11_016, "2000-02-29"),
        (11_017, "2000-03-01"),
        (19_358, "2023-01-01"),
        (20_785, "2026-11-28"),
        (20_819, "2027-01-01"),
        (47_540, "2100-02-28"),
        (47_541, "2100-03-01"),
    ] {
        assert_eq!(date_from_unix_days(days).unwrap(), date(expected), "{days}");
    }
    // Lückenlos und ohne Wiederholung über 140 Jahre.
    let mut previous = date_from_unix_days(0).unwrap();
    for days in 1..51_000 {
        let current = date_from_unix_days(days).unwrap();
        assert!(current > previous, "{days}");
        previous = current;
    }
    assert!(date_from_unix_days(u64::MAX / 2).is_err());
    assert!(today_utc().unwrap() >= date("2026-11-28"));
}
