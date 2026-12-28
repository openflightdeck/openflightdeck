//! `ofd-pipeline`: Datenpakete bauen, prüfen und signieren.

// Ein Werkzeug für die Konsole.
#![allow(clippy::print_stdout)]

use std::collections::HashMap;
use std::path::PathBuf;
use std::process::ExitCode;

use ofd_navdata::{CalendarDate, DEFAULT_PART_BYTES, NavStore, Severity, join_parts, split_file};
use ofd_pipeline::compare::{CompareConfig, compare_reporting_points};
use ofd_pipeline::layercheck::check_layers;
use ofd_pipeline::layers::write_layers;
use ofd_pipeline::notam::{NotamConfig, build_notam_package};
use ofd_pipeline::relief::{ReliefConfig, build_relief};
use ofd_pipeline::seal::seal_package;
use ofd_pipeline::terrain::{TerrainConfig, build_terrain};
use ofd_pipeline::{
    BuildConfig, Outcome, PipelineError, Unattended, build_package, parse_hex_key, public_key_hex,
    read_signing_key, today_utc,
};

const HELP: &str = "ofd-pipeline <befehl> [optionen]

Befehle:
  build        Aus Exportdateien ein geprüftes, signiertes Paket bauen
  public-key   Öffentlichen Schlüssel zu einer Schlüsseldatei ausgeben
  layers       Aus einer Datenbank die Luftfahrtlayer für die Karte schreiben
  layer-check  Prüfen, ob jedes Objekt der Layer-Dateien in den fertigen Kacheln steht
  terrain      Aus den Kacheln eines Höhenmodells die Geländedatei rechnen
  relief       Aus den Kacheln eines Höhenmodells die Höhenkacheln der Schummerung rechnen
  seal         Dateien in einem Ordner zu einem signierten Paket machen
  split        Eine große Datei für die Ablage in Teile schneiden
  join         Teile wieder zur Datei zusammensetzen und prüfen
  compare      Meldepunkte von openAIP und open flightmaps vergleichen
  notam        Aus den Antworten des NOTAM-Dienstes ein signiertes NOTAM-Paket bauen

Optionen für build (alle nötig, wenn nicht anders vermerkt):
  --input <ordner>        Ordner mit den Exportdateien
  --prefix <kürzel>       Kürzel der Dateien, z.B. de für de_asp.json
  --as-of <JJJJ-MM-TT>    Tag, an dem die Dateien geholt wurden
  --region <name>         Region des Pakets, z.B. DE
  --version <text>        Version des Pakets, z.B. 2026-11-28.1
  --source <name>         Name der Quelle, z.B. openAIP
  --license <text>        Lizenz der Daten, wie mit der Quelle geklärt
  --attribution <text>    Namensnennung, wie die Quelle sie verlangt
  --out <ordner>          Ausgabeordner, darf noch nicht existieren
  --previous <ordner>     Paket davor zum Vergleich: Fehlt mehr als ein Zehntel einer
                          Objektart, entsteht kein Paket. „keiner“ nur für das erste
                          Paket einer Region oder nach Prüfung durch einen Menschen
  --key-file <datei>      Geheimer Schlüssel, 64 Hex-Zeichen
  --created <JJJJ-MM-TT>  Bautag, sonst heute (UTC)
  --previous-keys <hex,…> Öffentliche Schlüssel, mit denen das Paket davor außer dem
                          eigenen signiert sein darf (nicht nötig)
  --unattended <kennungen> Bau ohne Mensch (nicht nötig): Zusätzlich stoppt jeder entfallene
                          Luftraum, den ein Pilot nicht übersehen darf, und jede Änderung der
                          Zahl der Lufträume oder Flugplätze um mehr als 5 %. Der Wert nennt,
                          durch Komma getrennt, die Kennungen entfallener Lufträume, die ein
                          Mensch bestätigt hat, oder „keine“

Option für public-key:
  --key-file <datei>

Optionen für layers:
  --database <datei>      navdata.sqlite aus einem Paket
  --out <ordner>          Ausgabeordner, darf noch nicht existieren

Optionen für layer-check (Endstatus 2, wenn ein Objekt fehlt):
  --layers <ordner>       Ordner mit den Layer-Dateien von layers
  --tiles <datei>         Die daraus gebauten Kacheln, luftfahrt.pmtiles

Optionen für terrain:
  --input <ordner>        Ordner mit den GeoTIFF-Kacheln und meer.txt
  --south <grad>          Südrand der Abdeckung, ganze Grad
  --west <grad>           Westrand der Abdeckung, ganze Grad
  --rows <zahl>           Gradfelder nach Norden
  --cols <zahl>           Gradfelder nach Osten
  --cell <bogensekunden>  Zellgröße, sonst 3
  --source <name>         Name der Quelle
  --as-of <JJJJ-MM-TT>    Datenstand der Quelle
  --out <datei>           Geländedatei, darf noch nicht existieren

Optionen für relief:
  --input <ordner>        Ordner mit den GeoTIFF-Kacheln und meer.txt
  --south <grad>          Südrand der Abdeckung, ganze Grad
  --west <grad>           Westrand der Abdeckung, ganze Grad
  --rows <zahl>           Gradfelder nach Norden
  --cols <zahl>           Gradfelder nach Osten
  --min-zoom <zahl>       Kleinste Zoomstufe, sonst 4
  --max-zoom <zahl>       Größte Zoomstufe, sonst 10
  --step <meter>          Raster, auf das Höhen gerundet werden, sonst 0.25
  --source <name>         Name der Quelle
  --attribution <text>    Namensnennung der Quelle
  --out <datei>           PMTiles-Datei, darf noch nicht existieren

Optionen für seal:
  --spec <datei>          Paketbeschreibung als JSON (Region, Version, Quellen, Dateien)
  --dir <ordner>          Ordner mit den Dateien; dort entstehen Manifest und Signatur
  --key-file <datei>      Geheimer Schlüssel, 64 Hex-Zeichen

Optionen für split:
  --file <datei>          Datei, die geteilt wird; sie bleibt unverändert
  --out <ordner>          Ordner für die Teile und die Teileliste
  --part-bytes <zahl>     Größe eines Teils in Byte, sonst 1 GiB

Optionen für join:
  --list <datei>          Teileliste (<datei>.teile.json) im Ordner der Teile
  --out <datei>           Zieldatei, darf noch nicht existieren

Optionen für compare:
  --openaip <datei>              Meldepunkte von openAIP, z.B. de_rpp.json
  --openaip-as-of <JJJJ-MM-TT>   Tag, an dem diese Datei geholt wurde
  --ofmx <datei>                 OFMX-Export von open flightmaps
  --ofmx-as-of <JJJJ-MM-TT>      Tag, an dem diese Datei geholt wurde
  --out <datei>                  Protokoll, darf noch nicht existieren

Optionen für notam:
  --input <ordner>        Ordner mit den Antworten des Dienstes (*.json, Format GEOJSON)
  --region <name>         Gebiet des Abrufs, z.B. DE
  --fetched <sekunden>    Zeitpunkt des Abrufs in Sekunden seit 1970 (date +%s)
  --source <name>         Name der Quelle, z.B. FAA NMS
  --license <text>        Lizenz der Daten, wie mit der Quelle geklärt
  --attribution <text>    Namensnennung der Quelle
  --out <ordner>          Ausgabeordner, darf noch nicht existieren
  --key-file <datei>      Geheimer Schlüssel, 64 Hex-Zeichen

Schlüssel anlegen:  openssl rand -hex 32 > pipeline.key
Die Schlüsseldatei gehört nie ins Repository.

Ende mit 0: Paket gebaut. 2: Mängel blockieren, kein Paket. 1: Fehler.";

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let command = args.next().unwrap_or_default();
    let rest: Vec<String> = args.collect();
    let result = match command.as_str() {
        "build" => build(&rest),
        "public-key" => show_public_key(&rest),
        "layers" => layers(&rest),
        "layer-check" => layer_check(&rest),
        "terrain" => terrain(&rest),
        "relief" => relief(&rest),
        "seal" => seal(&rest),
        "split" => split(&rest),
        "join" => join(&rest),
        "compare" => compare(&rest),
        "notam" => notam(&rest),
        "" | "help" | "--help" | "-h" => {
            println!("{HELP}");
            Ok(ExitCode::SUCCESS)
        }
        other => Err(PipelineError::Usage(format!(
            "unbekannter Befehl „{other}“\n\n{HELP}"
        ))),
    };
    match result {
        Ok(code) => code,
        Err(err) => {
            eprintln!("ofd-pipeline: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Liest `--name wert`-Paare.
fn options(args: &[String]) -> Result<HashMap<String, String>, PipelineError> {
    let mut found = HashMap::new();
    let mut iter = args.iter();
    while let Some(name) = iter.next() {
        let key = name
            .strip_prefix("--")
            .ok_or_else(|| PipelineError::Usage(format!("unerwartetes Argument „{name}“")))?;
        let value = iter
            .next()
            .ok_or_else(|| PipelineError::Usage(format!("Wert für --{key} fehlt")))?;
        if found.insert(key.to_owned(), value.clone()).is_some() {
            return Err(PipelineError::Usage(format!("--{key} doppelt angegeben")));
        }
    }
    Ok(found)
}

fn required(options: &mut HashMap<String, String>, key: &str) -> Result<String, PipelineError> {
    options
        .remove(key)
        .ok_or_else(|| PipelineError::Usage(format!("--{key} fehlt")))
}

fn no_leftovers(options: &HashMap<String, String>) -> Result<(), PipelineError> {
    match options.keys().next() {
        Some(key) => Err(PipelineError::Usage(format!("unbekannte Option --{key}"))),
        None => Ok(()),
    }
}

fn build(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let key_file = PathBuf::from(required(&mut options, "key-file")?);
    let created = match options.remove("created") {
        Some(text) => CalendarDate::parse(&text)?,
        None => today_utc()?,
    };
    let config = BuildConfig {
        input_dir: PathBuf::from(required(&mut options, "input")?),
        prefix: required(&mut options, "prefix")?,
        as_of: CalendarDate::parse(&required(&mut options, "as-of")?)?,
        region: required(&mut options, "region")?,
        version: required(&mut options, "version")?,
        created,
        source_name: required(&mut options, "source")?,
        source_license: required(&mut options, "license")?,
        source_attribution: required(&mut options, "attribution")?,
        output_dir: PathBuf::from(required(&mut options, "out")?),
        // Pflicht, damit der Vergleich nie aus Versehen ausfällt.
        previous: match required(&mut options, "previous")?.as_str() {
            "keiner" => None,
            directory => Some(PathBuf::from(directory)),
        },
        previous_keys: match options.remove("previous-keys") {
            Some(list) => list
                .split(',')
                .map(|hex| {
                    parse_hex_key(hex.trim()).ok_or_else(|| {
                        PipelineError::Usage(
                            "--previous-keys: kein Schlüssel aus 64 Hex-Zeichen".to_owned(),
                        )
                    })
                })
                .collect::<Result<_, _>>()?,
            None => Vec::new(),
        },
        unattended: options.remove("unattended").map(|list| Unattended {
            confirmed_removed: match list.trim() {
                "keine" => Vec::new(),
                ids => ids
                    .split(',')
                    .map(|id| id.trim().to_owned())
                    .filter(|id| !id.is_empty())
                    .collect(),
            },
        }),
        signing_key: read_signing_key(&key_file)?,
    };
    no_leftovers(&options)?;

    let report = build_package(&config)?;
    println!(
        "{} Lufträume, {} Flugplätze, {} Navaids, {} Hindernisse, {} Meldepunkte",
        report.counts.airspaces,
        report.counts.airports,
        report.counts.navaids,
        report.counts.obstacles,
        report.counts.reporting_points
    );
    println!(
        "{} blockierende Mängel, {} Hinweise; Bericht: {}",
        report.blocking(),
        report
            .issues
            .iter()
            .filter(|issue| issue.severity != Severity::Blocking)
            .count(),
        report.report_path.display()
    );
    match &report.comparison {
        Some(comparison) => {
            for loss in &comparison.losses {
                println!("{loss}");
            }
            for jump in &comparison.jumps {
                println!("{jump}");
            }
            for line in &comparison.confirmed {
                println!("Entfallen und von einem Menschen bestätigt: {line}");
            }
            println!(
                "Gegenüber {}: {} entfallen, {} neu (ohne Hindernisse; Einzelheiten im Bericht)",
                comparison.previous_version,
                comparison.removed.len(),
                comparison.added.len()
            );
        }
        None => println!("Ohne Vergleich mit einem Paket davor gebaut."),
    }
    match report.outcome {
        Outcome::Published(manifest) => {
            println!(
                "Paket {} {} gebaut und gegengeprüft: {}",
                manifest.region,
                manifest.version,
                config.output_dir.display()
            );
            println!(
                "Öffentlicher Schlüssel: {}",
                public_key_hex(&config.signing_key)
            );
            Ok(ExitCode::SUCCESS)
        }
        Outcome::Stopped => {
            println!("GESTOPPT: Es ist kein Paket entstanden.");
            Ok(ExitCode::from(2))
        }
    }
}

fn show_public_key(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let key_file = PathBuf::from(required(&mut options, "key-file")?);
    no_leftovers(&options)?;
    println!("{}", public_key_hex(&read_signing_key(&key_file)?));
    Ok(ExitCode::SUCCESS)
}

fn layer_check(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let layer_dir = PathBuf::from(required(&mut options, "layers")?);
    let tiles = PathBuf::from(required(&mut options, "tiles")?);
    no_leftovers(&options)?;

    let check = check_layers(&layer_dir, &tiles)?;
    for layer in &check.layers {
        println!(
            "{}: {} von {} Objekten bei Zoom {}",
            layer.layer,
            layer.expected - layer.missing.len(),
            layer.expected,
            check.zoom
        );
        // Die ersten Kennungen reichen, um nachzusehen; die Zahl steht oben.
        for id in layer.missing.iter().take(10) {
            println!("  fehlt: {id}");
        }
    }
    if check.complete() {
        println!("Vollständig: Jedes Objekt steht in den Kacheln.");
        Ok(ExitCode::SUCCESS)
    } else {
        println!("STOPP: In den Kacheln fehlen Objekte.");
        Ok(ExitCode::from(2))
    }
}

fn layers(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let database = PathBuf::from(required(&mut options, "database")?);
    let out = PathBuf::from(required(&mut options, "out")?);
    no_leftovers(&options)?;

    let data = NavStore::open(&database)?.load_all()?;
    write_layers(&data, &out)?;
    println!(
        "{} Lufträume, {} Flugplätze, {} Navaids, {} Hindernisse, {} Meldepunkte nach {}",
        data.airspaces.len(),
        data.airports.len(),
        data.navaids.len(),
        data.obstacles.len(),
        data.reporting_points.len(),
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn number<T: std::str::FromStr>(
    options: &mut HashMap<String, String>,
    key: &str,
) -> Result<T, PipelineError> {
    let text = required(options, key)?;
    text.parse()
        .map_err(|_| PipelineError::Usage(format!("--{key}: „{text}“ ist keine passende Zahl")))
}

fn terrain(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let cell_arcsec = match options.remove("cell") {
        Some(text) => text
            .parse()
            .map_err(|_| PipelineError::Usage(format!("--cell: „{text}“ ist keine Zahl")))?,
        None => 3,
    };
    let config = TerrainConfig {
        input_dir: PathBuf::from(required(&mut options, "input")?),
        south: number(&mut options, "south")?,
        west: number(&mut options, "west")?,
        rows: number(&mut options, "rows")?,
        cols: number(&mut options, "cols")?,
        cell_arcsec,
        source: required(&mut options, "source")?,
        as_of: CalendarDate::parse(&required(&mut options, "as-of")?)?,
        output: PathBuf::from(required(&mut options, "out")?),
    };
    no_leftovers(&options)?;

    let report = build_terrain(&config)?;
    println!(
        "{} Gradfelder mit Höhen, {} als Meer; Höhen von {} m bis {} m; geschrieben nach {}",
        report.tiles_with_heights,
        report.sea_tiles,
        report.lowest_m,
        report.highest_m,
        config.output.display()
    );
    Ok(ExitCode::SUCCESS)
}

/// Liest eine Zahl aus einer Option, die fehlen darf.
fn number_or<T: std::str::FromStr>(
    options: &mut HashMap<String, String>,
    key: &str,
    default: T,
) -> Result<T, PipelineError> {
    match options.remove(key) {
        Some(text) => text.parse().map_err(|_| {
            PipelineError::Usage(format!("--{key}: „{text}“ ist keine passende Zahl"))
        }),
        None => Ok(default),
    }
}

fn relief(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let config = ReliefConfig {
        input_dir: PathBuf::from(required(&mut options, "input")?),
        south: number(&mut options, "south")?,
        west: number(&mut options, "west")?,
        rows: number(&mut options, "rows")?,
        cols: number(&mut options, "cols")?,
        min_zoom: number_or(&mut options, "min-zoom", 4)?,
        max_zoom: number_or(&mut options, "max-zoom", 10)?,
        step_m: number_or(&mut options, "step", 0.25)?,
        source: required(&mut options, "source")?,
        attribution: required(&mut options, "attribution")?,
        output: PathBuf::from(required(&mut options, "out")?),
    };
    no_leftovers(&options)?;

    let report = build_relief(&config)?;
    for (zoom, tiles) in &report.tiles_per_zoom {
        println!("Zoom {zoom}: {tiles} Kacheln");
    }
    println!(
        "mittlere Höhen von {:.0} m bis {:.0} m; geschrieben nach {}",
        report.lowest_m,
        report.highest_m,
        config.output.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn seal(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let spec_file = PathBuf::from(required(&mut options, "spec")?);
    let directory = PathBuf::from(required(&mut options, "dir")?);
    let key = read_signing_key(&PathBuf::from(required(&mut options, "key-file")?))?;
    no_leftovers(&options)?;

    let spec = std::fs::read_to_string(&spec_file).map_err(|err| PipelineError::Io {
        path: spec_file.clone(),
        detail: err.to_string(),
    })?;
    let manifest = seal_package(&spec, &directory, &key, today_utc()?)?;
    println!(
        "Paket {} {} mit {} Dateien signiert und gegengeprüft: {}",
        manifest.region,
        manifest.version,
        manifest.files.len(),
        directory.display()
    );
    println!("Öffentlicher Schlüssel: {}", public_key_hex(&key));
    Ok(ExitCode::SUCCESS)
}

fn split(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let file = PathBuf::from(required(&mut options, "file")?);
    let out = PathBuf::from(required(&mut options, "out")?);
    let part_bytes = match options.remove("part-bytes") {
        Some(text) => text
            .parse()
            .map_err(|_| PipelineError::Usage(format!("--part-bytes: „{text}“ ist keine Zahl")))?,
        None => DEFAULT_PART_BYTES,
    };
    no_leftovers(&options)?;

    let list = split_file(&file, &out, part_bytes)?;
    println!(
        "{} ({} Byte) in {} Teile geschnitten: {}",
        list.file,
        list.bytes,
        list.parts.len(),
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn join(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let list_file = PathBuf::from(required(&mut options, "list")?);
    let out = PathBuf::from(required(&mut options, "out")?);
    no_leftovers(&options)?;

    let usage =
        || PipelineError::Usage(format!("--list: „{}“ ist keine Datei", list_file.display()));
    let list_name = list_file
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(usage)?;
    let directory = match list_file.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let list = join_parts(&directory, list_name, &out)?;
    println!(
        "{} Teile zu {} ({} Byte) zusammengesetzt, Prüfsummen stimmen: {}",
        list.parts.len(),
        list.file,
        list.bytes,
        out.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn compare(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let config = CompareConfig {
        openaip_file: PathBuf::from(required(&mut options, "openaip")?),
        openaip_as_of: CalendarDate::parse(&required(&mut options, "openaip-as-of")?)?,
        ofmx_file: PathBuf::from(required(&mut options, "ofmx")?),
        ofmx_as_of: CalendarDate::parse(&required(&mut options, "ofmx-as-of")?)?,
        output: PathBuf::from(required(&mut options, "out")?),
    };
    no_leftovers(&options)?;

    let report = compare_reporting_points(&config)?;
    println!(
        "{} Meldepunkte bei openAIP, {} bei open flightmaps",
        report.openaip_points, report.ofmx_points
    );
    println!(
        "{} Unterschiede, {} Mängel beim Einlesen; Protokoll: {}",
        report.conflicts.len(),
        report.issues.len(),
        config.output.display()
    );
    Ok(ExitCode::SUCCESS)
}

fn notam(args: &[String]) -> Result<ExitCode, PipelineError> {
    let mut options = options(args)?;
    let config = NotamConfig {
        input_dir: PathBuf::from(required(&mut options, "input")?),
        region: required(&mut options, "region")?,
        fetched: number(&mut options, "fetched")?,
        source_name: required(&mut options, "source")?,
        source_license: required(&mut options, "license")?,
        source_attribution: required(&mut options, "attribution")?,
        output_dir: PathBuf::from(required(&mut options, "out")?),
        signing_key: read_signing_key(&PathBuf::from(required(&mut options, "key-file")?))?,
    };
    no_leftovers(&options)?;

    let (manifest, report) = build_notam_package(&config)?;
    println!(
        "{} Antworten gelesen, {} Einträge im Paket ({} wortgleich mehrfach, {} ohne Wortlaut).",
        report.responses, report.records, report.repeated, report.without_wording
    );
    println!(
        "{} geltende NOTAMs. Nicht dabei: {} ersetzt oder aufgehoben, {} Aufhebungen, {} \
         Prüflisten, {} doppelt, {} von einer zweiten Stelle wortgleich weitergegeben, {} \
         nicht lesbar.",
        report.valid,
        report.superseded,
        report.cancellations,
        report.checklists,
        report.duplicates,
        report.relayed,
        report.rejected.len()
    );
    for rejected in &report.rejected {
        println!("  nicht lesbar: {} ({})", rejected.head, rejected.error);
    }
    println!(
        "Zeitplan: {} NOTAMs, davon {} nicht gelesen (sie zählen für ihre ganze Gültigkeit).",
        report.with_schedule,
        report.schedule_unread.len()
    );
    for unread in &report.schedule_unread {
        println!("  Zeitplan nicht gelesen: {unread}");
    }
    println!(
        "Höhengrenzen: {} NOTAMs, {} Grenzen nicht gelesen.",
        report.with_limits,
        report.limit_unread.len()
    );
    for unread in &report.limit_unread {
        println!("  Grenze nicht gelesen: {unread}");
    }
    println!(
        "Geometrie aus dem Text: {} Kreise, {} Vielecke, {} mit einzelnen Punkten.",
        report.circles, report.polygons, report.points
    );
    println!(
        "Paket {} {} signiert und gegengeprüft: {}",
        manifest.region,
        manifest.version,
        config.output_dir.display()
    );
    Ok(ExitCode::SUCCESS)
}
