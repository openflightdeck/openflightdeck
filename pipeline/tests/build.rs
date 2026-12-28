//! Nachweise für NAV-007 (Paketbau), NAV-016 (Vergleich mit dem Paket
//! davor) und NAV-018 (strengere Regeln im Bau ohne Mensch) in
//! `docs/parity.md`.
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
    BuildConfig, Counts, DATABASE_FILE, Jump, MAX_CHANGE_PERCENT, MAX_LOSS_PERCENT, Outcome,
    PipelineError, StockLoss, Unattended, build_package, date_from_unix_days, parse_hex_key,
    public_key_hex, read_signing_key, report_path, stock_losses, today_utc, unattended_jumps,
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
        previous: None,
        previous_keys: Vec::new(),
        unattended: None,
        signing_key: TEST_KEY,
    }
}

/// Kopiert den sauberen Bestand `gut_*.json` unter dem Kürzel `neu` nach
/// `<bereich>/eingabe` und lässt `change` eine der Dateien als JSON ändern.
fn changed_input(
    workspace: &std::path::Path,
    kind: &str,
    change: impl FnOnce(&mut Vec<serde_json::Value>),
) -> PathBuf {
    let input = workspace.join("eingabe");
    fs::create_dir_all(&input).unwrap();
    for file in ["asp", "apt", "nav", "obs", "rpp"] {
        fs::copy(
            data_dir().join(format!("gut_{file}.json")),
            input.join(format!("neu_{file}.json")),
        )
        .unwrap();
    }
    let path = input.join(format!("neu_{kind}.json"));
    let mut records: Vec<serde_json::Value> =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    change(&mut records);
    fs::write(&path, serde_json::to_string(&records).unwrap()).unwrap();
    input
}

/// Der Bau eines zweiten Pakets aus `input` mit dem Paket in
/// `<bereich>/paket` als Vorgänger.
fn follow_up(workspace: &std::path::Path, input: PathBuf) -> BuildConfig {
    BuildConfig {
        input_dir: input,
        prefix: "neu".to_owned(),
        as_of: date("2026-12-27"),
        version: "2026-12-27.1".to_owned(),
        created: date("2026-12-27"),
        output_dir: workspace.join("folgepaket"),
        previous: Some(workspace.join("paket")),
        ..config("gut", workspace)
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
    assert!(text.contains("Kein Paket davor angegeben"), "{text}");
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

    // NAV-016: Ohne die Angabe zum Paket davor baut das Programm nicht.
    let unsaid = run("gut", "gut", &[]);
    assert_eq!(unsaid.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&unsaid.stderr).contains("--previous fehlt"));
    assert!(!workspace.join("gut").exists());

    let good = run("gut", "gut", &["--previous", "keiner"]);
    let stdout = String::from_utf8_lossy(&good.stdout);
    assert_eq!(good.status.code(), Some(0), "{stdout}");
    assert!(stdout.contains("2 Lufträume, 1 Flugplätze"), "{stdout}");
    assert!(stdout.contains("Ohne Vergleich mit einem Paket davor gebaut."));
    assert!(stdout.contains(&public_key_hex(&TEST_KEY)));
    assert!(!stdout.contains(&"2a".repeat(32)));
    // Ohne --created gilt der heutige Tag.
    let manifest = open_package(&workspace.join("gut"), &[public_key(&TEST_KEY)]).unwrap();
    assert!(manifest.created >= date("2026-11-28"));
    assert!(manifest.created <= today_utc().unwrap());

    // NAV-016: Mit dem ersten Paket als Vorgänger entsteht aus demselben
    // Bestand das nächste, und das Programm nennt den Vergleich.
    let previous = workspace.join("gut");
    let next = run("gut", "folge", &["--previous", previous.to_str().unwrap()]);
    let stdout = String::from_utf8_lossy(&next.stdout);
    assert_eq!(next.status.code(), Some(0), "{stdout}");
    assert!(
        stdout.contains("Gegenüber 2026-11-29.1: 0 entfallen, 0 neu"),
        "{stdout}"
    );

    let stopped = run("mangel", "mangel", &["--previous", "keiner"]);
    assert_eq!(stopped.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&stopped.stdout).contains("GESTOPPT"));
    assert!(!workspace.join("mangel").exists());

    let again = run("gut", "gut", &["--previous", "keiner"]);
    assert_eq!(again.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&again.stderr).contains("existiert bereits"));

    let unknown = run("gut", "neu", &["--previous", "keiner", "--farbe", "blau"]);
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

/// NAV-016: Fehlt gegenüber dem Paket davor mehr als ein Zehntel einer
/// Objektart, entsteht kein Paket, und der Bericht nennt die Zahlen. So war
/// es am 27.12.2026 mit dem Export von openAIP: 5869 Hindernisse statt
/// 29 834, und jede andere Prüfung war zufrieden.
#[test]
fn nav_016_shrunken_stock_stops_the_build() {
    let workspace = workspace("nav-016-schwund");
    build_package(&config("gut", &workspace)).unwrap();

    // Eines von zwei Hindernissen fehlt; sonst ist der Bestand derselbe.
    let input = changed_input(&workspace, "obs", |records| {
        records.pop();
    });
    let config = follow_up(&workspace, input);
    let report = build_package(&config).unwrap();

    assert_eq!(report.outcome, Outcome::Stopped);
    assert!(report.issues.is_empty(), "{:?}", report.issues);
    assert_eq!(report.blocking(), 1);
    let comparison = report.comparison.as_ref().unwrap();
    assert_eq!(comparison.previous_version, "2026-11-29.1");
    assert_eq!(
        comparison.losses,
        [StockLoss {
            kind: "Hindernisse",
            before: 2,
            now: 1
        }]
    );
    // Nichts, das wie ein Paket aussieht; das Paket davor ist unberührt.
    assert!(!config.output_dir.exists());
    assert!(!workspace.join("folgepaket.unfertig").exists());
    open_package(&workspace.join("paket"), &[public_key(&TEST_KEY)]).unwrap();

    let text = fs::read_to_string(&report.report_path).unwrap();
    assert!(text.contains("Mängel: 1 blockierend, 0 Hinweise"), "{text}");
    assert!(text.contains("Ergebnis: GESTOPPT, kein Paket"), "{text}");
    assert!(
        text.contains("Vergleich mit dem Paket davor, DE 2026-11-29.1:"),
        "{text}"
    );
    assert!(text.contains("Hindernisse: 1, davor 2"), "{text}");
    assert!(
        text.contains(
            "STOPP: Hindernisse: 1 statt 2 im Paket davor, 50 % weniger (erlaubt sind höchstens 10 %)"
        ),
        "{text}"
    );
}

/// NAV-016: Ein Bestand, der gleich groß bleibt, wird ein Paket. Der Bericht
/// nennt beim Namen, welcher Luftraum entfallen und welcher neu ist, damit
/// ein Mensch es gegen die Karte halten kann.
#[test]
fn nav_016_report_names_what_came_and_went() {
    let workspace = workspace("nav-016-wechsel");
    build_package(&config("gut", &workspace)).unwrap();

    let mut gone = String::new();
    let input = changed_input(&workspace, "asp", |records| {
        let last = records.last_mut().unwrap();
        gone = format!(
            "Entfallen: Luftraum „{}“ ({})",
            last["name"].as_str().unwrap(),
            last["_id"].as_str().unwrap()
        );
        last["_id"] = "bau-asp-neu".into();
        last["name"] = "BAU NEU".into();
    });
    let config = follow_up(&workspace, input);
    let report = build_package(&config).unwrap();

    assert!(
        matches!(report.outcome, Outcome::Published(_)),
        "{:?}",
        report.outcome
    );
    assert_eq!(report.blocking(), 0);
    let comparison = report.comparison.as_ref().unwrap();
    assert!(comparison.losses.is_empty());
    assert_eq!(comparison.removed.len(), 1);
    assert_eq!(comparison.added, ["Luftraum „BAU NEU“ (bau-asp-neu)"]);
    open_package(&config.output_dir, &[public_key(&TEST_KEY)]).unwrap();

    let text = fs::read_to_string(&report.report_path).unwrap();
    assert!(text.contains("Ergebnis: Paket gebaut"), "{text}");
    assert!(text.contains("Lufträume: 2, davor 2"), "{text}");
    assert!(text.contains(&gone), "{text}");
    assert!(
        text.contains("Neu: Luftraum „BAU NEU“ (bau-asp-neu)"),
        "{text}"
    );
    assert!(!text.contains("STOPP"), "{text}");
}

/// NAV-016: Was kein Vorgänger ist, bricht den Bau ab: ein Ordner ohne
/// Paket, ein Paket mit fremder Signatur, ein Paket einer anderen Region.
#[test]
fn nav_016_previous_must_be_a_package_of_ours() {
    let workspace = workspace("nav-016-vorgaenger");
    build_package(&config("gut", &workspace)).unwrap();
    let input = changed_input(&workspace, "obs", |_| {});

    let missing = BuildConfig {
        previous: Some(workspace.join("gibt-es-nicht")),
        ..follow_up(&workspace, input.clone())
    };
    assert!(build_package(&missing).is_err());

    let foreign = BuildConfig {
        signing_key: [7; 32],
        ..follow_up(&workspace, input.clone())
    };
    assert!(matches!(
        build_package(&foreign),
        Err(PipelineError::Package(_))
    ));

    let elsewhere = BuildConfig {
        region: "AT".to_owned(),
        ..follow_up(&workspace, input)
    };
    let Err(PipelineError::Usage(text)) = build_package(&elsewhere) else {
        panic!("ein Paket für DE ist kein Vorgänger für AT");
    };
    assert!(text.contains("Region DE"), "{text}");

    // In keinem der drei Fälle ist etwas entstanden.
    assert!(!workspace.join("folgepaket").exists());
    assert!(!workspace.join("folgepaket.unfertig").exists());
}

/// NAV-016: Die Grenze liegt bei mehr als einem Zehntel, ganzzahlig und ohne
/// Rundung. Zuwachs und kleiner Schwund sind kein Befund.
#[test]
fn nav_016_limit_is_more_than_a_tenth() {
    assert_eq!(MAX_LOSS_PERCENT, 10);
    let stock = |airspaces, obstacles| Counts {
        airspaces,
        airports: 1369,
        navaids: 86,
        obstacles,
        reporting_points: 336,
    };
    // Der Export vom 27.12.2026 gegen das Paket vom 28.11.2026.
    let real = stock_losses(stock(764, 29_834), stock(769, 5_869));
    assert_eq!(
        real,
        [StockLoss {
            kind: "Hindernisse",
            before: 29_834,
            now: 5_869
        }]
    );
    assert_eq!(real.first().unwrap().percent(), 80);

    // Genau ein Zehntel geht durch, eines mehr nicht.
    assert!(stock_losses(stock(100, 1000), stock(90, 900)).is_empty());
    let over = stock_losses(stock(100, 1000), stock(89, 899));
    let kinds: Vec<&str> = over.iter().map(|loss| loss.kind).collect();
    assert_eq!(kinds, ["Lufträume", "Hindernisse"]);

    // Zuwachs, Gleichstand und ein leerer Vorgänger.
    assert!(stock_losses(stock(764, 29_834), stock(764, 40_000)).is_empty());
    assert!(stock_losses(Counts::default(), stock(1, 1)).is_empty());
    // Eine Objektart, die ganz verschwindet.
    let all_gone = stock_losses(stock(764, 29_834), stock(764, 0));
    assert_eq!(all_gone.first().unwrap().percent(), 100);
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

/// Der Bau ohne Mensch mit den genannten bestätigten Kennungen.
fn unattended(confirmed: &[&str]) -> Option<Unattended> {
    Some(Unattended {
        confirmed_removed: confirmed.iter().map(|id| (*id).to_owned()).collect(),
    })
}

/// NAV-018: Fehlt im Bau ohne Mensch eine Kontrollzone, entsteht kein Paket,
/// auch wenn der Bestand gleich groß bleibt. Von Hand gebaut steht dasselbe
/// nur im Bericht. Hat ein Mensch den Wegfall bestätigt, entsteht das Paket,
/// und der Bericht nennt die Bestätigung.
#[test]
fn nav_018_missing_control_zone_stops_the_unattended_build() {
    let workspace = workspace("nav-018-kontrollzone");
    build_package(&config("gut", &workspace)).unwrap();
    // Die Kontrollzone ist weg, dafür gibt es einen anderen Luftraum.
    let input = changed_input(&workspace, "asp", |records| {
        let first = records.first_mut().unwrap();
        assert_eq!(first["_id"], "bau-asp-1");
        first["_id"] = "bau-asp-neu".into();
        first["name"] = "BAU SEKTOR NEU".into();
        first["type"] = 0.into();
        first["icaoClass"] = 6.into();
    });

    let stopped = BuildConfig {
        unattended: unattended(&[]),
        ..follow_up(&workspace, input.clone())
    };
    let report = build_package(&stopped).unwrap();
    assert_eq!(report.outcome, Outcome::Stopped);
    assert_eq!(report.blocking(), 1);
    let comparison = report.comparison.as_ref().unwrap();
    assert!(comparison.losses.is_empty());
    assert_eq!(
        comparison.jumps,
        [Jump::AirspaceGone {
            kind: "Kontrollzone".to_owned(),
            name: "BAU CTR EINS".to_owned(),
            id: "bau-asp-1".to_owned(),
        }]
    );
    assert!(!stopped.output_dir.exists());
    let text = fs::read_to_string(&report.report_path).unwrap();
    assert!(text.contains("Ergebnis: GESTOPPT, kein Paket"), "{text}");
    assert!(
        text.contains(
            "STOPP: Kontrollzone „BAU CTR EINS“ (bau-asp-1) fehlt gegenüber dem Paket davor und ist nicht bestätigt"
        ),
        "{text}"
    );
    fs::remove_file(&report.report_path).unwrap();

    // Eine Bestätigung für einen anderen Luftraum hilft nicht.
    let other = BuildConfig {
        unattended: unattended(&["bau-asp-2"]),
        ..follow_up(&workspace, input.clone())
    };
    let report = build_package(&other).unwrap();
    assert_eq!(report.outcome, Outcome::Stopped);
    fs::remove_file(&report.report_path).unwrap();

    let confirmed = BuildConfig {
        unattended: unattended(&["bau-asp-1"]),
        ..follow_up(&workspace, input.clone())
    };
    let report = build_package(&confirmed).unwrap();
    assert!(
        matches!(report.outcome, Outcome::Published(_)),
        "{:?}",
        report.outcome
    );
    assert_eq!(report.blocking(), 0);
    let text = fs::read_to_string(&report.report_path).unwrap();
    assert!(
        text.contains(
            "Entfallen und von einem Menschen bestätigt: Kontrollzone „BAU CTR EINS“ (bau-asp-1)"
        ),
        "{text}"
    );
    fs::remove_dir_all(&confirmed.output_dir).unwrap();
    fs::remove_file(&report.report_path).unwrap();

    // Von Hand gebaut liest ein Mensch den Bericht; der Bau stoppt nicht.
    let by_hand = follow_up(&workspace, input);
    let report = build_package(&by_hand).unwrap();
    assert!(matches!(report.outcome, Outcome::Published(_)));
    assert!(report.comparison.as_ref().unwrap().jumps.is_empty());
}

/// NAV-018: Was nicht als entfallen gilt. Ein Luftraum, den die Quelle unter
/// neuer Kennung, aber mit demselben Namen und derselben Art führt, ist noch
/// da. Ein befristeter Luftraum, dessen Ende vor dem neuen Datenstand liegt,
/// ist abgelaufen. Ein Luftraum, den niemand übersehen kann, weil er keine
/// Freigabe verlangt, stoppt nicht.
#[test]
fn nav_018_what_does_not_count_as_gone() {
    let workspace = workspace("nav-018-nicht-entfallen");
    build_package(&config("gut", &workspace)).unwrap();
    let before = NavStore::open(&workspace.join("paket").join(DATABASE_FILE))
        .unwrap()
        .load_all()
        .unwrap();
    let rules = Unattended::default();
    let as_of = date("2026-12-27");
    assert_eq!(before.airspaces.len(), 2);

    // Unverändert: kein Befund.
    assert_eq!(
        unattended_jumps(&before, &before, as_of, &rules),
        (vec![], vec![])
    );

    // Neue Kennung, derselbe Name, dieselbe Art.
    let mut renewed = before.clone();
    renewed.airspaces[0].origin.record_id = "andere-kennung".to_owned();
    assert_eq!(
        unattended_jumps(&before, &renewed, as_of, &rules).0,
        vec![]
    );

    // Derselbe Name, aber keine Kontrollzone mehr: Das ist nicht derselbe.
    let mut downgraded = renewed.clone();
    downgraded.airspaces[0].kind = ofd_navdata::AirspaceKind::Other;
    assert_eq!(
        unattended_jumps(&before, &downgraded, as_of, &rules).0,
        [Jump::AirspaceGone {
            kind: "Kontrollzone".to_owned(),
            name: "BAU CTR EINS".to_owned(),
            id: "bau-asp-1".to_owned(),
        }]
    );

    // Die Zone mit Transponderpflicht ist bis Ende 2027 befristet. Fehlt
    // sie vorher, stoppt das; fehlt sie danach, ist sie abgelaufen.
    let mut without_tmz = before.clone();
    without_tmz.airspaces[1].origin.record_id = "ersatz".to_owned();
    without_tmz.airspaces[1].name = "BAU ERSATZ".to_owned();
    assert_eq!(
        unattended_jumps(&before, &without_tmz, as_of, &rules).0,
        [Jump::AirspaceGone {
            kind: "Zone mit Transponderpflicht".to_owned(),
            name: "BAU TMZ ZWEI".to_owned(),
            id: "bau-asp-2".to_owned(),
        }]
    );
    assert_eq!(
        unattended_jumps(&before, &without_tmz, date("2027-12-31"), &rules).0,
        [Jump::AirspaceGone {
            kind: "Zone mit Transponderpflicht".to_owned(),
            name: "BAU TMZ ZWEI".to_owned(),
            id: "bau-asp-2".to_owned(),
        }],
        "am letzten Tag gilt sie noch"
    );
    assert_eq!(
        unattended_jumps(&before, &without_tmz, date("2028-01-01"), &rules).0,
        vec![]
    );

    // Ein Luftraum ohne Freigabe, Gerätepflicht oder Sperre darf fehlen.
    let mut harmless = before.clone();
    harmless.airspaces[1].kind = ofd_navdata::AirspaceKind::Other;
    harmless.airspaces[1].active_until = None;
    assert_eq!(
        unattended_jumps(&harmless, &without_tmz, as_of, &rules).0,
        vec![]
    );
}

/// NAV-018: Ändert sich die Zahl der Lufträume oder der Flugplätze um mehr
/// als fünf Prozent, stoppt der Bau ohne Mensch, nach unten wie nach oben.
/// Die Grenze ist ganzzahlig und ohne Rundung.
#[test]
fn nav_018_count_jump_stops_the_unattended_build() {
    assert_eq!(MAX_CHANGE_PERCENT, 5);
    let workspace = workspace("nav-018-sprung");
    build_package(&config("gut", &workspace)).unwrap();
    let base = NavStore::open(&workspace.join("paket").join(DATABASE_FILE))
        .unwrap()
        .load_all()
        .unwrap();
    let with_airports = |count: usize| {
        let mut data = base.clone();
        let airport = data.airports[0].clone();
        data.airports = vec![airport; count];
        data
    };
    let rules = Unattended::default();
    let as_of = date("2026-12-27");
    let before = with_airports(100);
    for (now, stops) in [
        (100, false),
        (95, false),
        (94, true),
        (105, false),
        (106, true),
        (0, true),
    ] {
        let jumps = unattended_jumps(&before, &with_airports(now), as_of, &rules).0;
        let expected = if stops {
            vec![Jump::CountChanged {
                kind: "Flugplätze",
                before: 100,
                now,
            }]
        } else {
            vec![]
        };
        assert_eq!(jumps, expected, "{now} statt 100");
    }
    assert_eq!(
        Jump::CountChanged {
            kind: "Flugplätze",
            before: 100,
            now: 94
        }
        .to_string(),
        "STOPP: Flugplätze: 94 statt 100 im Paket davor (ohne Mensch sind höchstens 5 % Änderung erlaubt)"
    );
}

/// NAV-018: Der Bau ohne Mensch signiert mit seinem eigenen Schlüssel. Ein
/// Paket davor mit einem anderen Schlüssel gilt nur, wenn dieser Schlüssel
/// genannt ist; und ohne Paket davor baut er gar nicht.
#[test]
fn nav_018_previous_may_carry_a_named_key() {
    let workspace = workspace("nav-018-schluessel");
    build_package(&config("gut", &workspace)).unwrap();
    let input = changed_input(&workspace, "obs", |_| {});
    let run_key = [7; 32];

    let unnamed = BuildConfig {
        signing_key: run_key,
        unattended: unattended(&[]),
        ..follow_up(&workspace, input.clone())
    };
    assert!(matches!(
        build_package(&unnamed),
        Err(PipelineError::Package(_))
    ));

    let named = BuildConfig {
        previous_keys: vec![public_key(&TEST_KEY)],
        ..unnamed.clone()
    };
    let report = build_package(&named).unwrap();
    assert!(
        matches!(report.outcome, Outcome::Published(_)),
        "{:?}",
        report.outcome
    );
    open_package(&named.output_dir, &[public_key(&run_key)]).unwrap();
    fs::remove_dir_all(&named.output_dir).unwrap();
    fs::remove_file(&report.report_path).unwrap();

    let alone = BuildConfig {
        previous: None,
        ..named
    };
    let Err(PipelineError::Usage(text)) = build_package(&alone) else {
        panic!("ohne Paket davor baut der Lauf ohne Mensch nicht");
    };
    assert!(text.contains("Paket davor"), "{text}");
    assert!(!alone.output_dir.exists());

    let hex = public_key_hex(&TEST_KEY);
    assert_eq!(parse_hex_key(&hex), Some(public_key(&TEST_KEY)));
    assert_eq!(parse_hex_key("kein schlüssel"), None);
}
