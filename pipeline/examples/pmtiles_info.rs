//! Zeigt, was in einer PMTiles-Datei steckt: Kopf, Layer und ihre Felder und
//! auf Wunsch eine einzelne Kachel.
//!
//! ```text
//! cargo run --release -p ofd-pipeline --example pmtiles_info -- <datei> [zoom x y]
//! ```

// Ein Werkzeug für die Konsole.
#![allow(clippy::print_stdout)]

use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;

use flate2::read::GzDecoder;
use ofd_pipeline::PipelineError;
use ofd_pipeline::pmtiles::PmTilesReader;

fn run(args: &[String]) -> Result<(), PipelineError> {
    let usage = || PipelineError::Usage("Aufruf: pmtiles_info <datei> [zoom x y]".to_owned());
    let path = PathBuf::from(args.first().ok_or_else(usage)?);
    let mut reader = PmTilesReader::open(&path)?;
    let header = reader.header().clone();
    println!(
        "Zoom {} bis {}, {}° bis {}° Ost, {}° bis {}° Nord",
        header.min_zoom, header.max_zoom, header.west, header.east, header.south, header.north
    );
    println!(
        "{} Kacheln, {} verschiedene Inhalte, Kachelformat {}, gepackt mit {}",
        header.addressed_tiles, header.tile_contents, header.tile_type, header.tile_compression
    );

    let metadata = reader.metadata()?;
    if let Some(layers) = metadata.get("vector_layers").and_then(|v| v.as_array()) {
        for layer in layers {
            let name = layer.get("id").and_then(|v| v.as_str()).unwrap_or("?");
            let zoom = |key: &str| layer.get(key).and_then(serde_json::Value::as_u64);
            let fields: Vec<&str> = layer
                .get("fields")
                .and_then(|v| v.as_object())
                .map(|fields| fields.keys().map(String::as_str).collect())
                .unwrap_or_default();
            println!(
                "Layer {name} (Zoom {:?} bis {:?}): {}",
                zoom("minzoom"),
                zoom("maxzoom"),
                fields.join(", ")
            );
        }
    } else {
        println!("Metadaten: {metadata}");
    }

    if let [zoom, x, y] = args.get(1..).unwrap_or_default() {
        let number = |text: &String| text.parse::<u32>().map_err(|_| usage());
        let zoom = u8::try_from(number(zoom)?).map_err(|_| usage())?;
        let (x, y) = (number(x)?, number(y)?);
        match reader.tile(zoom, x, y)? {
            None => println!("Kachel {zoom}/{x}/{y}: nicht enthalten"),
            Some(bytes) => {
                let mut unpacked = Vec::new();
                let note = match GzDecoder::new(bytes.as_slice()).read_to_end(&mut unpacked) {
                    Ok(size) => format!(", entpackt {size} Byte"),
                    Err(_) => String::new(),
                };
                println!("Kachel {zoom}/{x}/{y}: {} Byte{note}", bytes.len());
            }
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("pmtiles_info: {err}");
            ExitCode::FAILURE
        }
    }
}
