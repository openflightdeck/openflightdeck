//! Nachweise für NTM-005 (NOTAM-Lauf ohne Mensch), soweit sie sich ohne den
//! Dienst und ohne GitHub führen lassen: `tools/notam/lauf.sh` baut aus
//! einem Abruf ein signiertes Paket und legt es in einer Ablage ab, sein
//! Protokoll enthält keinen Wortlaut, und ein gescheiterter Lauf lässt den
//! letzten Stand stehen.
//!
//! Den Abruf ersetzt ein Skript, das die nachgestellte Antwort
//! (`fixtures/notam/nms-nachgestellt.json`, alle NOTAMs erfunden) hinlegt.
//! Die Ablage ist ein leeres git-Repository im Testordner. Schlüssel sind
//! feste Bytes und schützen nichts.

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
use std::process::{Command, Output};

use ofd_navdata::{open_package, public_key};
use ofd_notam::NotamFile;

/// 64 Hex-Zeichen, wie `ofd-pipeline` die Schlüsseldatei erwartet.
const RUN_KEY_HEX: &str = "2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a";
const RUN_KEY: [u8; 32] = [0x2a; 32];

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn fixture_path() -> PathBuf {
    repo_root().join("fixtures/notam/nms-nachgestellt.json")
}

struct Rehearsal {
    base: PathBuf,
    store: PathBuf,
}

/// Legt Testordner, leere Ablage, Schlüsseldateien und die beiden
/// Ersatzskripte für den Abruf an.
fn rehearsal(name: &str) -> Rehearsal {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let store = base.join("ablage.git");
    let init = Command::new("git")
        .args(["init", "--quiet", "--bare"])
        .arg(&store)
        .output()
        .unwrap();
    assert!(init.status.success(), "git init: {init:?}");
    fs::write(base.join("lauf.key"), format!("{RUN_KEY_HEX}\n")).unwrap();
    // Für eine Ablage im Dateisystem braucht git keinen SSH-Schlüssel; die
    // Datei muss es nur geben.
    fs::write(base.join("ablage-schluessel"), "nicht benutzt\n").unwrap();

    fs::write(
        base.join("abruf-gut.sh"),
        format!(
            "#!/usr/bin/env bash\nset -euo pipefail\nout=\"$1/antworten-$STAMP\"\nmkdir -p \"$out\"\n\
             cp '{}' \"$out/ort-EDWW.json\"\necho \"$FETCHED\" > \"$out/abruf.txt\"\n\
             echo \"ok      ort-EDWW (location=EDWW): 1 Bytes\"\n",
            fixture_path().display()
        ),
    )
    .unwrap();
    fs::write(
        base.join("abruf-schlecht.sh"),
        "#!/usr/bin/env bash\necho \"FEHLER  ort-EDWW (location=EDWW): HTTP 500, 0 Bytes\" >&2\nexit 1\n",
    )
    .unwrap();
    Rehearsal { base, store }
}

impl Rehearsal {
    /// Ein Lauf mit dem genannten Ersatz für den Abruf. `stamp` und
    /// `fetched` gibt der Test vor, damit zwei Läufe verschieden heißen.
    fn run(&self, fetch_script: &str, work: &str, stamp: &str, fetched: i64) -> Output {
        Command::new("bash")
            .arg(repo_root().join("tools/notam/lauf.sh"))
            .arg(env!("CARGO_BIN_EXE_ofd-pipeline"))
            .arg(self.base.join(work))
            .env("NOTAM_ABRUF", self.base.join(fetch_script))
            .env("STAMP", stamp)
            .env("FETCHED", fetched.to_string())
            .env("LAUF_SCHLUESSEL_DATEI", self.base.join("lauf.key"))
            .env("NOTAM_ABLAGE", &self.store)
            .env(
                "NOTAM_ABLAGE_SCHLUESSEL_DATEI",
                self.base.join("ablage-schluessel"),
            )
            .env("NOTAM_QUELLE", "Nachgestellt")
            .output()
            .unwrap()
    }

    fn git(&self, args: &[&str]) -> Output {
        Command::new("git")
            .arg("--git-dir")
            .arg(&self.store)
            .args(args)
            .output()
            .unwrap()
    }

    fn stored(&self, spec: &str) -> Vec<u8> {
        let out = self.git(&["show", spec]);
        assert!(out.status.success(), "git show {spec}: {out:?}");
        out.stdout
    }

    /// Holt das Paket aus dem Zweig `aktuell` in einen Ordner.
    fn checkout_package(&self, into: &Path) {
        fs::create_dir_all(into).unwrap();
        for file in ["manifest.json", "manifest.sig", "notam.json"] {
            fs::write(
                into.join(file),
                self.stored(&format!("aktuell:notam-de/{file}")),
            )
            .unwrap();
        }
    }
}

fn public_log(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// Jede Zeile Wortlaut aus der nachgestellten Antwort, dazu die Nummern
/// der NOTAMs.
fn wording_of_the_fixture() -> Vec<String> {
    let json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(fixture_path()).unwrap()).unwrap();
    let mut pieces = Vec::new();
    for feature in json["data"]["geojson"].as_array().unwrap() {
        let core = &feature["properties"]["coreNOTAMData"];
        let number = core["notam"]["number"].as_str().unwrap_or_default();
        if number.contains('/') {
            pieces.push(number.to_owned());
        }
        for translation in core["notamTranslation"].as_array().into_iter().flatten() {
            let text = translation["formattedText"].as_str().unwrap_or_default();
            pieces.extend(
                text.lines()
                    .map(str::trim)
                    .filter(|line| line.len() >= 8)
                    .map(str::to_owned),
            );
        }
    }
    assert!(
        pieces.len() > 50,
        "die Antwort enthält Wortlaut zum Vergleichen"
    );
    pieces
}

/// NTM-005: Ein Lauf legt ein Paket ab, das sich mit dem Schlüssel des
/// Laufs öffnen lässt, und schreibt eine Zeile ins Protokoll der Ablage.
/// Der zweite Lauf überschreibt den Stand und behält das Protokoll.
#[test]
fn ntm_005_run_stores_a_signed_package_and_a_protocol() {
    let rehearsal = rehearsal("ntm-005-ablegen");

    let first = rehearsal.run("abruf-gut.sh", "lauf-1", "2026-12-02.0900", 1_796_202_000);
    assert!(first.status.success(), "{}", public_log(&first));
    let second = rehearsal.run("abruf-gut.sh", "lauf-2", "2026-12-02.1000", 1_796_205_600);
    assert!(second.status.success(), "{}", public_log(&second));

    // Der Zweig besteht aus genau einem Stand.
    let history = rehearsal.git(&["rev-list", "--count", "aktuell"]);
    assert_eq!(String::from_utf8_lossy(&history.stdout).trim(), "1");

    let package = rehearsal.base.join("geholt");
    rehearsal.checkout_package(&package);
    let manifest = open_package(&package, &[public_key(&RUN_KEY)]).unwrap();
    assert_eq!(manifest.version, "2026-12-02.1000");
    let file = NotamFile::parse(&fs::read_to_string(package.join("notam.json")).unwrap());
    assert!(file.is_ok(), "die Datei des Pakets ist lesbar");
    // Ein fremder Schlüssel öffnet es nicht.
    assert!(open_package(&package, &[public_key(&[9; 32])]).is_err());

    let protocol = String::from_utf8(rehearsal.stored("aktuell:protokoll.csv")).unwrap();
    let lines: Vec<&str> = protocol.lines().collect();
    assert_eq!(lines.len(), 3, "{protocol}");
    assert_eq!(
        lines[0],
        "abruf_utc,abgelegt_utc,geltende_notams,paket_bytes"
    );
    assert!(lines[1].starts_with("2026-12-02T09:00:00Z,"), "{protocol}");
    assert!(lines[2].starts_with("2026-12-02T10:00:00Z,"), "{protocol}");
    let fields: Vec<&str> = lines[2].split(',').collect();
    assert_eq!(fields.len(), 4);
    assert!(
        fields[2].parse::<u32>().unwrap() > 0,
        "Zahl der geltenden NOTAMs"
    );
    assert!(fields[3].parse::<u64>().unwrap() > 0, "Größe des Pakets");
}

/// NTM-005: Was der Lauf ausgibt, steht bei GitHub öffentlich. Es enthält
/// keine Zeile Wortlaut und keine Nummer eines NOTAM; die Ausgabe der
/// Pipeline liegt nur in der Ablage.
#[test]
fn ntm_005_public_log_has_no_wording() {
    let rehearsal = rehearsal("ntm-005-protokoll");
    let run = rehearsal.run("abruf-gut.sh", "lauf", "2026-12-02.0900", 1_796_202_000);
    assert!(run.status.success(), "{}", public_log(&run));

    let log = public_log(&run);
    assert!(
        log.contains("geltende NOTAMs"),
        "die Zusammenfassung steht da: {log}"
    );
    for piece in wording_of_the_fixture() {
        assert!(!log.contains(&piece), "Wortlaut im Protokoll: {piece}");
    }
    // In der Ablage steht die ganze Ausgabe, auch die Einzelheiten.
    let build_log = String::from_utf8(rehearsal.stored("aktuell:bau.log")).unwrap();
    assert!(
        build_log.lines().any(|line| line.starts_with("  ")),
        "{build_log}"
    );
}

/// NTM-005: Scheitert der Abruf, bleibt das letzte Paket in der Ablage,
/// wie es war, der Lauf endet mit einem Fehler, und der Fehlerbericht
/// liegt im Zweig `fehler`.
#[test]
fn ntm_005_failed_run_keeps_the_last_package() {
    let rehearsal = rehearsal("ntm-005-scheitern");
    let good = rehearsal.run("abruf-gut.sh", "lauf-1", "2026-12-02.0900", 1_796_202_000);
    assert!(good.status.success(), "{}", public_log(&good));
    let before = rehearsal.git(&["rev-parse", "aktuell"]).stdout;

    let bad = rehearsal.run(
        "abruf-schlecht.sh",
        "lauf-2",
        "2026-12-02.1000",
        1_796_205_600,
    );
    assert!(
        !bad.status.success(),
        "ein gescheiterter Abruf ist ein gescheiterter Lauf"
    );
    assert_eq!(rehearsal.git(&["rev-parse", "aktuell"]).stdout, before);
    let report = rehearsal.git(&["ls-tree", "--name-only", "fehler"]);
    assert!(String::from_utf8_lossy(&report.stdout).contains("abruf.log"));
}

/// NTM-005: Ohne den Schlüssel des Laufs entsteht nichts, und die Ablage
/// bleibt leer.
#[test]
fn ntm_005_no_run_without_the_key() {
    let rehearsal = rehearsal("ntm-005-ohne-schluessel");
    fs::write(rehearsal.base.join("lauf.key"), "").unwrap();
    let run = rehearsal.run("abruf-gut.sh", "lauf", "2026-12-02.0900", 1_796_202_000);
    assert!(!run.status.success());
    let branches = rehearsal.git(&["for-each-ref"]);
    assert!(branches.stdout.is_empty(), "{branches:?}");
}

/// Ruft `tools/notam/faellig.sh` mit einer festen Uhr auf und gibt „ja“ oder
/// „nein“ zurück.
fn due(now: i64, gap_min: &str, last: Option<&str>) -> String {
    let mut command = Command::new("bash");
    command
        .arg(repo_root().join("tools/notam/faellig.sh"))
        .arg(gap_min)
        .env("NOTAM_JETZT", now.to_string());
    if let Some(last) = last {
        command.arg(last);
    }
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// NTM-005: Der Lauf hat mehrere Startzeiten je Stunde, ruft den Dienst aber
/// erst wieder ab, wenn der letzte erfolgreiche Lauf mindestens den
/// Mindestabstand zurückliegt. Im Zweifel ist der Abruf fällig.
#[test]
fn ntm_005_fetch_is_due_only_after_the_gap() {
    // 28.12.2026 08:00:00 UTC.
    let now = 1_798_444_800;
    // Vor 49 Minuten und 59 Sekunden: noch nicht.
    assert_eq!(due(now, "50", Some("2026-12-28T07:10:01Z")), "nein");
    assert_eq!(due(now, "50", Some("2026-12-28T07:59:59Z")), "nein");
    // Genau 50 Minuten und länger: fällig.
    assert_eq!(due(now, "50", Some("2026-12-28T07:10:00Z")), "ja");
    assert_eq!(due(now, "50", Some("2026-12-27T23:48:59Z")), "ja");
    // Kein Lauf bekannt, leer oder nicht lesbar: fällig.
    assert_eq!(due(now, "50", None), "ja");
    assert_eq!(due(now, "50", Some("")), "ja");
    assert_eq!(due(now, "50", Some("gestern")), "ja");
    assert_eq!(due(now, "50", Some("2026-12-28 07:59:59")), "ja");
    // Ein Zeitpunkt in der Zukunft hält den Lauf nicht auf.
    assert_eq!(due(now, "50", Some("2026-12-28T09:00:00Z")), "ja");

    // Ein falscher Aufruf ist ein Fehler und keine Antwort.
    let wrong = Command::new("bash")
        .arg(repo_root().join("tools/notam/faellig.sh"))
        .arg("bald")
        .output()
        .unwrap();
    assert!(!wrong.status.success());
    assert!(wrong.stdout.is_empty(), "{wrong:?}");
}

/// NTM-005: Die Prüfung, ob ein Abruf fällig ist, sucht den Job, der abruft
/// und ablegt, an seinem Namen. Heißt der Job anders als dort eingetragen,
/// fände sie nie einen erfolgreichen Lauf, und jeder der vier Starts je
/// Stunde riefe den Dienst ab.
#[test]
fn ntm_005_due_check_names_the_job_that_stores() {
    let workflow =
        fs::read_to_string(repo_root().join(".github/workflows/notam-lauf.yml")).unwrap();
    let value_after = |key: &str| -> Vec<String> {
        workflow
            .lines()
            .filter_map(|line| line.trim().strip_prefix(key))
            .map(|value| value.trim().to_owned())
            .collect()
    };
    let searched = value_after("JOB:");
    assert_eq!(searched.len(), 1, "{searched:?}");
    let names = value_after("name:");
    // Der Job „lauf“ ist der mit der Umgebung der Geheimnisse; sein Name
    // steht in der Zeile direkt unter „lauf:“.
    let lines: Vec<&str> = workflow.lines().collect();
    let at = lines.iter().position(|line| *line == "  lauf:").unwrap();
    let name = lines[at + 1].trim().strip_prefix("name:").unwrap().trim();
    assert_eq!(searched[0], name);
    assert!(names.iter().filter(|n| n.as_str() == name).count() == 1);

    // Vier Startzeiten je Stunde, keine zur vollen Stunde.
    assert!(workflow.contains("- cron: \"7,23,37,53 * * * *\""));
}
