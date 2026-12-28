//! Nachweise für APP-005 (Datenpakete im Takt), soweit sie sich ohne
//! openAIP, ohne GitHub und ohne tippecanoe führen lassen:
//! `tools/daten/lauf.sh` holt einen Export, baut Navigationsdaten und
//! Luftfahrtlayer, veröffentlicht beide, ruht bei unverändertem Export,
//! räumt alte Stände weg und veröffentlicht nichts, wenn ein Mangel
//! blockiert oder ein Schritt scheitert.
//!
//! Den Abruf ersetzt ein Skript, das erfundene Exportdateien
//! (`tests/data/gut_*.json`) hinlegt. Das Programm gh ersetzt
//! `tools/daten/probe-gh.sh`: Die Ablage ist ein Ordner im Testbereich. Die
//! Kacheln baut nicht tippecanoe, sondern der Test selbst; sie tragen nur
//! Kennungen. Schlüssel sind feste Bytes und schützen nichts.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{id_tile, write_tiles};
use ofd_navdata::{CalendarDate, NavData, NavStore, open_package, openaip, public_key};
use ofd_pipeline::layers::{LAYER_EXTENSION, LAYER_NAMES, write_layers};
use ofd_pipeline::{BuildConfig, DATABASE_FILE, Outcome, build_package, public_key_hex};
use serde_json::Value;

/// 64 Hex-Zeichen, wie `ofd-pipeline` die Schlüsseldatei erwartet.
const RUN_KEY_HEX: &str = "2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a2a";
const RUN_KEY: [u8; 32] = [0x2a; 32];
/// Steht für den Schlüssel des Maintainers, mit dem das erste Paket gebaut ist.
const MAINTAINER_KEY: [u8; 32] = [7; 32];
const FILES: [&str; 5] = ["asp", "apt", "nav", "obs", "rpp"];
/// Der Stand, den ein Mensch gebaut hat und den der Lauf als ersten
/// Vorgänger vorfindet.
const FIRST: &str = "2026-11-28.1";

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..")
}

fn data_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data")
}

fn date(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

struct Rehearsal {
    base: PathBuf,
    store: PathBuf,
}

/// Legt Testbereich, Ablage mit dem ersten Stand, Schlüsseldatei und die
/// Ersatzskripte an.
fn rehearsal(name: &str) -> Rehearsal {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(base.join("bin")).unwrap();
    let store = base.join("ablage");
    fs::write(base.join("lauf.key"), format!("{RUN_KEY_HEX}\n")).unwrap();

    // Das Programm gh ist in der Probe das Ersatzskript.
    fs::write(
        base.join("bin/gh"),
        format!(
            "#!/usr/bin/env bash\nexec bash '{}' \"$@\"\n",
            repo_root().join("tools/daten/probe-gh.sh").display()
        ),
    )
    .unwrap();
    make_executable(&base.join("bin/gh"));

    fs::write(
        base.join("abruf.sh"),
        "#!/usr/bin/env bash\nset -euo pipefail\nmkdir -p \"$1\"\ncp \"$PROBE_EXPORT\"/de_*.json \"$1/\"\n\
         echo \"ok      de_asp.json: nachgestellt\"\n",
    )
    .unwrap();
    fs::write(
        base.join("abruf-schlecht.sh"),
        "#!/usr/bin/env bash\necho \"FEHLER  de_obs.json: HTTP 503, 0 Bytes\"\nexit 1\n",
    )
    .unwrap();
    fs::write(
        base.join("layerbau.sh"),
        "#!/usr/bin/env bash\nset -euo pipefail\ncp \"$PROBE_KACHELN\" \"$2\"\n",
    )
    .unwrap();
    make_executable(&base.join("layerbau.sh"));

    let rehearsal = Rehearsal { base, store };
    // Der erste Stand: von Hand gebaut, mit dem Schlüssel des Maintainers
    // signiert, ohne Prüfsumme des Exports im Text.
    let first = rehearsal.base.join("erstes-paket");
    let report = build_package(&BuildConfig {
        input_dir: data_dir(),
        prefix: "gut".to_owned(),
        as_of: date("2026-11-28"),
        region: "DE".to_owned(),
        version: FIRST.to_owned(),
        created: date("2026-11-28"),
        source_name: "openAIP".to_owned(),
        source_license: "erfunden".to_owned(),
        source_attribution: "Erfundene Beispieldaten".to_owned(),
        output_dir: first.clone(),
        previous: None,
        previous_keys: Vec::new(),
        unattended: None,
        signing_key: MAINTAINER_KEY,
    })
    .unwrap();
    assert!(matches!(report.outcome, Outcome::Published(_)));
    rehearsal.put_release(&format!("navdata-de-{FIRST}"), &first);
    for tag in [
        format!("luftfahrtlayer-de-{FIRST}"),
        "karte-de-2026-11-28.1".to_owned(),
        "gelaende-de-2026-11-29.1".to_owned(),
        "schummerung-de-2026-11-29.1".to_owned(),
    ] {
        let files = rehearsal.base.join("platzhalter").join(&tag);
        fs::create_dir_all(&files).unwrap();
        fs::write(files.join("manifest.json"), "{}").unwrap();
        rehearsal.put_release(&tag, &files);
    }
    rehearsal
}

#[cfg(unix)]
fn make_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// Die Exportdateien `gut_*.json` unter den Namen von openAIP in einem neuen
/// Ordner; `change` darf eine davon als JSON ändern.
fn export(
    rehearsal: &Rehearsal,
    name: &str,
    kind: &str,
    change: impl FnOnce(&mut Vec<Value>),
) -> PathBuf {
    let directory = rehearsal.base.join(name);
    fs::create_dir_all(&directory).unwrap();
    for file in FILES {
        fs::copy(
            data_dir().join(format!("gut_{file}.json")),
            directory.join(format!("de_{file}.json")),
        )
        .unwrap();
    }
    let path = directory.join(format!("de_{kind}.json"));
    let mut records: Vec<Value> =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    change(&mut records);
    fs::write(&path, serde_json::to_string(&records).unwrap()).unwrap();
    directory
}

/// Die Kennungen je Layer, wie die Pipeline sie aus dem Export schriebe.
fn layer_ids(rehearsal: &Rehearsal, export: &Path) -> Vec<(&'static str, Vec<String>)> {
    let as_of = date("2026-12-28");
    let read = |kind: &str| fs::read_to_string(export.join(format!("de_{kind}.json"))).unwrap();
    let data = NavData {
        airspaces: openaip::airspaces(&read("asp"), as_of).unwrap().records,
        airports: openaip::airports(&read("apt"), as_of).unwrap().records,
        navaids: openaip::navaids(&read("nav"), as_of).unwrap().records,
        obstacles: openaip::obstacles(&read("obs"), as_of).unwrap().records,
        reporting_points: openaip::reporting_points(&read("rpp"), as_of)
            .unwrap()
            .records,
    };
    let directory = rehearsal.base.join("layer-fuer-kacheln");
    let _ = fs::remove_dir_all(&directory);
    write_layers(&data, &directory).unwrap();
    LAYER_NAMES
        .iter()
        .map(|name| {
            let ids = fs::read_to_string(directory.join(format!("{name}.{LAYER_EXTENSION}")))
                .unwrap()
                .lines()
                .map(|line| {
                    let feature: Value = serde_json::from_str(line).unwrap();
                    feature["properties"]["id"].as_str().unwrap().to_owned()
                })
                .collect();
            (*name, ids)
        })
        .collect()
}

/// Kacheln mit jedem Objekt des Exports, wie ein richtiger Kachelbau sie
/// lieferte.
fn tiles(rehearsal: &Rehearsal, name: &str, export: &Path) -> PathBuf {
    let path = rehearsal.base.join(name);
    write_tiles(
        &path,
        vec![(12, 2151, 1340, id_tile(&layer_ids(rehearsal, export)))],
    );
    path
}

struct Run<'a> {
    work: &'a str,
    day: &'a str,
    export: &'a Path,
    tiles: &'a Path,
    extra: &'a [(&'a str, &'a str)],
}

impl Rehearsal {
    /// Legt ein Release so in die Ablage, wie das Ersatzskript es täte.
    fn put_release(&self, tag: &str, files: &Path) {
        let target = self.store.join(tag);
        fs::create_dir_all(target.join("dateien")).unwrap();
        fs::write(target.join("text.md"), "Von Hand gebaut.\n").unwrap();
        for entry in fs::read_dir(files).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), target.join("dateien").join(entry.file_name())).unwrap();
        }
    }

    fn run(&self, run: &Run) -> Output {
        let path = format!(
            "{}:{}",
            self.base.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        let mut command = Command::new("bash");
        command
            .arg(repo_root().join("tools/daten/lauf.sh"))
            .arg(env!("CARGO_BIN_EXE_ofd-pipeline"))
            .arg(self.base.join(run.work))
            .env("PATH", path)
            .env("GH_ABLAGE", &self.store)
            .env("LAUF_SCHLUESSEL_DATEI", self.base.join("lauf.key"))
            // Die App kennt die Schlüssel der Probe nicht.
            .env("DATEN_PRUEFER", "keiner")
            .env(
                "DATEN_VORGAENGER_SCHLUESSEL",
                public_key_hex(&MAINTAINER_KEY),
            )
            .env("DATEN_ABRUF", self.base.join("abruf.sh"))
            .env("DATEN_LAYERBAU", self.base.join("layerbau.sh"))
            .env("DATEN_TAG", run.day)
            .env("PROBE_EXPORT", run.export)
            .env("PROBE_KACHELN", run.tiles)
            .env_remove("DATEN_BESTAETIGT")
            .env_remove("DATEN_ERZWINGEN")
            .env_remove("DATEN_BEHALTEN")
            .env_remove("DATEN_REPO")
            .env_remove("GH_SCHEITERT");
        for (key, value) in run.extra {
            command.env(key, value);
        }
        command.output().unwrap()
    }

    /// Die Tags auf der Ablage, sortiert.
    fn tags(&self) -> Vec<String> {
        let mut tags: Vec<String> = fs::read_dir(&self.store)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        tags.sort();
        tags
    }

    fn release_text(&self, tag: &str) -> String {
        fs::read_to_string(self.store.join(tag).join("text.md")).unwrap()
    }

    fn result(&self, work: &str) -> String {
        fs::read_to_string(self.base.join(work).join("ergebnis.txt"))
            .unwrap_or_default()
            .trim()
            .to_owned()
    }

    fn note(&self, work: &str) -> String {
        fs::read_to_string(self.base.join(work).join("meldung.md")).unwrap()
    }
}

fn log(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// APP-005: Der Lauf veröffentlicht aus einem neuen Export beide Pakete mit
/// derselben Version, signiert mit dem Schlüssel des Laufs. Bei unverändertem
/// Export ruht er. Ein geänderter Export gibt am selben Tag die nächste
/// Nummer. Nach sieben Tagen erscheint ein Stand auch ohne Änderung. Von
/// beiden Arten bleiben die drei neuesten Releases; Karte, Gelände und
/// Schummerung rührt der Lauf nicht an.
#[test]
fn app_005_run_publishes_rests_and_cleans_up() {
    let rehearsal = rehearsal("app005-takt");
    let same = export(&rehearsal, "export-gleich", "obs", |_| {});
    let same_tiles = tiles(&rehearsal, "gleich.pmtiles", &same);

    // Erster Lauf: Der Vorgänger nennt keine Prüfsumme, also gilt der Export als neu.
    let output = rehearsal.run(&Run {
        work: "lauf1",
        day: "2026-12-28",
        export: &same,
        tiles: &same_tiles,
        extra: &[],
    });
    assert_eq!(output.status.code(), Some(0), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf1"), "veroeffentlicht 2026-12-28.1");
    let nav = rehearsal.store.join("navdata-de-2026-12-28.1/dateien");
    let layer = rehearsal
        .store
        .join("luftfahrtlayer-de-2026-12-28.1/dateien");
    let manifest = open_package(&nav, &[public_key(&RUN_KEY)]).unwrap();
    assert_eq!(manifest.version, "2026-12-28.1");
    assert_eq!(manifest.region, "DE");
    let source = manifest.sources.first().unwrap();
    assert_eq!(source.name, "openAIP");
    assert_eq!(source.as_of, date("2026-12-28"));
    assert_eq!(source.license, "CC BY-NC 4.0");
    let data = NavStore::open(&nav.join(DATABASE_FILE))
        .unwrap()
        .load_all()
        .unwrap();
    assert_eq!(data.airspaces.len(), 2);
    assert_eq!(data.obstacles.len(), 2);
    // Mit dem Schlüssel des Maintainers ist es nicht signiert.
    assert!(open_package(&nav, &[public_key(&MAINTAINER_KEY)]).is_err());
    let layer_manifest = open_package(&layer, &[public_key(&RUN_KEY)]).unwrap();
    assert_eq!(layer_manifest.version, "2026-12-28.1");
    assert_eq!(
        fs::read(layer.join("luftfahrt.pmtiles")).unwrap(),
        fs::read(&same_tiles).unwrap()
    );
    for tag in ["navdata-de-2026-12-28.1", "luftfahrtlayer-de-2026-12-28.1"] {
        let text = rehearsal.release_text(tag);
        assert!(text.contains("nicht für die Navigation"), "{text}");
        assert!(text.contains("openAIP"), "{text}");
        assert!(text.contains("CC BY-NC 4.0"), "{text}");
        assert!(text.contains("Prüfsumme des Exports: "), "{text}");
        assert!(text.contains("Kein Mensch hat diesen Stand"), "{text}");
        assert!(
            text.contains(&format!("Änderungen gegenüber dem Stand {FIRST}")),
            "{text}"
        );
    }
    assert!(
        rehearsal.note("lauf1").contains("Veröffentlicht"),
        "{}",
        rehearsal.note("lauf1")
    );

    // Zweiter Lauf am selben und am nächsten Tag: derselbe Export, nichts Neues.
    for (work, day) in [("lauf2", "2026-12-28"), ("lauf3", "2026-12-29")] {
        let before = rehearsal.tags();
        let output = rehearsal.run(&Run {
            work,
            day,
            export: &same,
            tiles: &same_tiles,
            extra: &[],
        });
        assert_eq!(output.status.code(), Some(0), "{}", log(&output));
        assert_eq!(rehearsal.result(work), "unveraendert");
        assert_eq!(rehearsal.tags(), before);
    }

    // Die Quelle hat ein Hindernis geändert: neuer Stand mit der nächsten Nummer.
    let changed = export(&rehearsal, "export-anders", "obs", |records| {
        records[0]["name"] = "Neuer Mast".into();
    });
    let changed_tiles = tiles(&rehearsal, "anders.pmtiles", &changed);
    let output = rehearsal.run(&Run {
        work: "lauf4",
        day: "2026-12-28",
        export: &changed,
        tiles: &changed_tiles,
        extra: &[],
    });
    assert_eq!(output.status.code(), Some(0), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf4"), "veroeffentlicht 2026-12-28.2");
    // Drei Stände je Art: Noch ist nichts gelöscht.
    assert_eq!(
        rehearsal.tags(),
        [
            "gelaende-de-2026-11-29.1",
            "karte-de-2026-11-28.1",
            "luftfahrtlayer-de-2026-11-28.1",
            "luftfahrtlayer-de-2026-12-28.1",
            "luftfahrtlayer-de-2026-12-28.2",
            "navdata-de-2026-11-28.1",
            "navdata-de-2026-12-28.1",
            "navdata-de-2026-12-28.2",
            "schummerung-de-2026-11-29.1",
        ]
    );

    // Sechs Tage später ruht der Lauf noch, am siebten Tag erscheint derselbe
    // Export als neuer Stand, damit das Alter in der App stimmt.
    let output = rehearsal.run(&Run {
        work: "lauf5",
        day: "2027-01-03",
        export: &changed,
        tiles: &changed_tiles,
        extra: &[],
    });
    assert_eq!(output.status.code(), Some(0), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf5"), "unveraendert");
    let output = rehearsal.run(&Run {
        work: "lauf6",
        day: "2027-01-04",
        export: &changed,
        tiles: &changed_tiles,
        extra: &[],
    });
    assert_eq!(output.status.code(), Some(0), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf6"), "veroeffentlicht 2027-01-04.1");
    // Der älteste Stand beider Arten ist weg, alles andere steht.
    assert_eq!(
        rehearsal.tags(),
        [
            "gelaende-de-2026-11-29.1",
            "karte-de-2026-11-28.1",
            "luftfahrtlayer-de-2026-12-28.1",
            "luftfahrtlayer-de-2026-12-28.2",
            "luftfahrtlayer-de-2027-01-04.1",
            "navdata-de-2026-12-28.1",
            "navdata-de-2026-12-28.2",
            "navdata-de-2027-01-04.1",
            "schummerung-de-2026-11-29.1",
        ]
    );
    let note = rehearsal.note("lauf6");
    assert!(note.contains("navdata-de-2026-11-28.1"), "{note}");

    // Auf Wunsch erscheint auch ein unveränderter Export sofort.
    let output = rehearsal.run(&Run {
        work: "lauf7",
        day: "2027-01-04",
        export: &changed,
        tiles: &changed_tiles,
        extra: &[("DATEN_ERZWINGEN", "ja")],
    });
    assert_eq!(output.status.code(), Some(0), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf7"), "veroeffentlicht 2027-01-04.2");
}

/// APP-005: Fehlt im Export eine Kontrollzone, endet der Lauf mit 3 und
/// veröffentlicht nichts. Die Meldung nennt den Luftraum und den Aufruf, mit
/// dem ein Mensch den Wegfall bestätigt; mit der Bestätigung erscheint der
/// Stand, und das Release nennt sie. Ein Export mit blockierendem Mangel
/// endet genauso.
#[test]
fn app_005_blocking_finding_stops_the_run() {
    let rehearsal = rehearsal("app005-stopp");
    let export_without = export(&rehearsal, "export-ohne-ctr", "asp", |records| {
        let first = records.first_mut().unwrap();
        assert_eq!(first["_id"], "bau-asp-1");
        first["_id"] = "bau-asp-neu".into();
        first["name"] = "BAU SEKTOR NEU".into();
        first["type"] = 0.into();
        first["icaoClass"] = 6.into();
    });
    let tiles_without = tiles(&rehearsal, "ohne-ctr.pmtiles", &export_without);
    let before = rehearsal.tags();

    let output = rehearsal.run(&Run {
        work: "lauf1",
        day: "2026-12-28",
        export: &export_without,
        tiles: &tiles_without,
        extra: &[],
    });
    assert_eq!(output.status.code(), Some(3), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf1"), "gestoppt");
    assert_eq!(rehearsal.tags(), before);
    let note = rehearsal.note("lauf1");
    assert!(note.contains("Es ist nichts veröffentlicht"), "{note}");
    assert!(
        note.contains("STOPP: Kontrollzone „BAU CTR EINS“ (bau-asp-1) fehlt"),
        "{note}"
    );
    assert!(
        note.contains("gh workflow run daten-lauf.yml --repo openflightdeck/openflightdeck -f bestaetigt=bau-asp-1"),
        "{note}"
    );

    let output = rehearsal.run(&Run {
        work: "lauf2",
        day: "2026-12-28",
        export: &export_without,
        tiles: &tiles_without,
        extra: &[("DATEN_BESTAETIGT", "bau-asp-1")],
    });
    assert_eq!(output.status.code(), Some(0), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf2"), "veroeffentlicht 2026-12-28.1");
    let text = rehearsal.release_text("navdata-de-2026-12-28.1");
    assert!(
        text.contains(
            "Entfallen und von einem Menschen bestätigt: Kontrollzone „BAU CTR EINS“ (bau-asp-1)"
        ),
        "{text}"
    );

    // Ein Export mit blockierendem Mangel (NAV-007).
    let broken = rehearsal.base.join("export-mangel");
    fs::create_dir_all(&broken).unwrap();
    for file in FILES {
        fs::copy(
            data_dir().join(format!("mangel_{file}.json")),
            broken.join(format!("de_{file}.json")),
        )
        .unwrap();
    }
    let before = rehearsal.tags();
    let output = rehearsal.run(&Run {
        work: "lauf3",
        day: "2026-12-29",
        export: &broken,
        tiles: &tiles_without,
        extra: &[],
    });
    assert_eq!(output.status.code(), Some(3), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf3"), "gestoppt");
    assert_eq!(rehearsal.tags(), before);
}

/// APP-005: Scheitert der Abruf, fehlen im Luftfahrtlayer Objekte oder lässt
/// sich das zweite Release nicht anlegen, endet der Lauf mit 1, und auf der
/// Ablage liegt, was vorher dort lag. Ein Stand, zu dem der Layer fehlt, gilt
/// beim nächsten Lauf nicht als „unverändert“.
#[test]
fn app_005_failed_step_publishes_nothing() {
    let rehearsal = rehearsal("app005-fehler");
    let good = export(&rehearsal, "export-gut", "obs", |records| {
        records[0]["name"] = "Neuer Mast".into();
    });
    let good_tiles = tiles(&rehearsal, "gut.pmtiles", &good);
    let before = rehearsal.tags();

    // Der Abruf scheitert.
    let failing = rehearsal.base.join("abruf-schlecht.sh");
    let output = rehearsal.run(&Run {
        work: "lauf1",
        day: "2026-12-28",
        export: &good,
        tiles: &good_tiles,
        extra: &[("DATEN_ABRUF", failing.to_str().unwrap())],
    });
    assert_eq!(output.status.code(), Some(1), "{}", log(&output));
    assert_eq!(rehearsal.tags(), before);
    let note = rehearsal.note("lauf1");
    assert!(note.contains("Der Lauf ist gescheitert"), "{note}");
    assert!(note.contains("de_obs.json: HTTP 503"), "{note}");

    // Der Kachelbau hat ein Hindernis weggelassen (NAV-019).
    let mut thinned = layer_ids(&rehearsal, &good);
    let lost = thinned
        .iter_mut()
        .find(|(name, _)| *name == "obstacles")
        .unwrap()
        .1
        .remove(0);
    let thin_tiles = rehearsal.base.join("duenn.pmtiles");
    write_tiles(&thin_tiles, vec![(12, 2151, 1340, id_tile(&thinned))]);
    let output = rehearsal.run(&Run {
        work: "lauf2",
        day: "2026-12-28",
        export: &good,
        tiles: &thin_tiles,
        extra: &[],
    });
    assert_eq!(output.status.code(), Some(1), "{}", log(&output));
    assert_eq!(rehearsal.tags(), before);
    let note = rehearsal.note("lauf2");
    assert!(note.contains("Im Luftfahrtlayer fehlen Objekte"), "{note}");
    assert!(note.contains("obstacles: 1 von 2 Objekten"), "{note}");
    assert!(
        log(&output).contains(&format!("fehlt: {lost}")),
        "{}",
        log(&output)
    );

    // Das Release der Navigationsdaten lässt sich nicht anlegen: Der Layer,
    // der schon lag, verschwindet wieder.
    let output = rehearsal.run(&Run {
        work: "lauf3",
        day: "2026-12-28",
        export: &good,
        tiles: &good_tiles,
        extra: &[("GH_SCHEITERT", "navdata-de-2026-12-28")],
    });
    assert_eq!(output.status.code(), Some(1), "{}", log(&output));
    assert_eq!(rehearsal.tags(), before);

    // Danach geht es: Der Stand erscheint.
    let output = rehearsal.run(&Run {
        work: "lauf4",
        day: "2026-12-28",
        export: &good,
        tiles: &good_tiles,
        extra: &[],
    });
    assert_eq!(output.status.code(), Some(0), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf4"), "veroeffentlicht 2026-12-28.1");

    // Jemand hat den Layer dieses Stands gelöscht. Der Export ist derselbe,
    // aber „unverändert“ wäre falsch: Die App hätte keinen Layer zum Stand.
    fs::remove_dir_all(rehearsal.store.join("luftfahrtlayer-de-2026-12-28.1")).unwrap();
    let output = rehearsal.run(&Run {
        work: "lauf5",
        day: "2026-12-28",
        export: &good,
        tiles: &good_tiles,
        extra: &[],
    });
    assert_eq!(output.status.code(), Some(0), "{}", log(&output));
    assert_eq!(rehearsal.result("lauf5"), "veroeffentlicht 2026-12-28.2");
    assert!(
        rehearsal
            .tags()
            .contains(&"luftfahrtlayer-de-2026-12-28.2".to_owned())
    );
}
