//! Gemeinsames für die Tests der Pipeline: Vektorkacheln, die nur die
//! Kennungen ihrer Objekte tragen. Die echten Kacheln baut tippecanoe, das
//! es auf den Maschinen der Tests nicht gibt.

// Nicht jeder Test braucht jeden Helfer.
#![allow(dead_code)]

use std::io::Write;
use std::path::Path;

use flate2::Compression;
use flate2::write::GzEncoder;
use ofd_pipeline::pmtiles::{PmTilesWriter, TileSetInfo};
use serde_json::json;

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// Ein Feld mit Längenangabe (Protocol Buffers, Drahttyp 2).
fn bytes_field(out: &mut Vec<u8>, number: u64, payload: &[u8]) {
    varint(out, number << 3 | 2);
    varint(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

fn number_field(out: &mut Vec<u8>, number: u64, value: u64) {
    varint(out, number << 3);
    varint(out, value);
}

/// Eine Vektorkachel (Mapbox Vector Tile): je Layer ein Punkt je Kennung mit
/// den Feldern `kind` und `id`.
pub fn id_tile(layers: &[(&str, Vec<String>)]) -> Vec<u8> {
    let mut tile = Vec::new();
    for (name, ids) in layers {
        let mut layer = Vec::new();
        bytes_field(&mut layer, 1, name.as_bytes());
        for index in 0..ids.len() {
            // Schlüssel 0 (kind) zeigt auf Wert 0, Schlüssel 1 (id) auf die Kennung.
            let mut tags = Vec::new();
            for tag in [0, 0, 1, index as u64 + 1] {
                varint(&mut tags, tag);
            }
            let mut feature = Vec::new();
            bytes_field(&mut feature, 2, &tags);
            number_field(&mut feature, 3, 1);
            bytes_field(&mut layer, 2, &feature);
        }
        bytes_field(&mut layer, 3, b"kind");
        bytes_field(&mut layer, 3, b"id");
        for text in std::iter::once("probe").chain(ids.iter().map(String::as_str)) {
            let mut value = Vec::new();
            bytes_field(&mut value, 1, text.as_bytes());
            bytes_field(&mut layer, 4, &value);
        }
        number_field(&mut layer, 15, 2);
        bytes_field(&mut tile, 3, &layer);
    }
    tile
}

/// Packt einen Kachelinhalt mit gzip, wie tippecanoe es tut.
pub fn gzip(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

/// Schreibt die Kacheln `tiles` (Zoom, x, y, Inhalt) als PMTiles-Datei.
pub fn write_tiles(path: &Path, tiles: Vec<(u8, u32, u32, Vec<u8>)>) {
    let mut writer = PmTilesWriter::new();
    let max_zoom = tiles.iter().map(|tile| tile.0).max().unwrap();
    let min_zoom = tiles.iter().map(|tile| tile.0).min().unwrap();
    for (zoom, x, y, content) in tiles {
        writer.add(zoom, x, y, content).unwrap();
    }
    writer
        .write(
            path,
            &TileSetInfo {
                min_zoom,
                max_zoom,
                west: 5.0,
                south: 47.0,
                east: 16.0,
                north: 56.0,
                metadata: json!({ "name": "Probe" }),
            },
        )
        .unwrap();
}
