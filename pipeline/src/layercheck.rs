//! Vollständigkeit des Luftfahrtlayers (NAV-019).
//!
//! Die Vektorkacheln baut ein fremdes Werkzeug (tippecanoe). Je nach Version
//! und Aufruf lässt es Objekte weg, ohne einen Fehler zu melden: Derselbe
//! Aufruf, der mit Version 2.79 alle 32 389 Objekte für Deutschland in die
//! Kacheln schrieb, ließ mit Version 2.49 mehr als vier Fünftel davon aus.
//! Ein Lauf ohne Mensch darf so eine Datei nicht veröffentlichen. Darum
//! zählt die Pipeline selbst nach: Jede Kennung aus den Layer-Dateien muss in
//! der höchsten Zoomstufe der fertigen Datei im Layer gleichen Namens stehen.
//!
//! Gelesen wird von den Vektorkacheln (Mapbox Vector Tiles, Protocol Buffers)
//! nur, was dafür nötig ist: Name des Layers, Schlüssel, Werte und die
//! Verweise der Objekte darauf. Geometrie wird nicht geprüft.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::Path;

use flate2::read::GzDecoder;
use serde_json::Value;

use crate::layers::{LAYER_EXTENSION, LAYER_NAMES};
use crate::pmtiles::{PmTilesReader, read_varint};
use crate::{PipelineError, io_error};

/// Feld der Objekte, das die Kennung des Datensatzes trägt.
const ID_KEY: &str = "id";
/// Größte entpackte Kachel, die gelesen wird (256 MiB).
const MAX_TILE_BYTES: u64 = 256 << 20;

/// Ergebnis für einen Layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerCount {
    /// Name des Layers.
    pub layer: String,
    /// Zahl der Kennungen in der Layer-Datei.
    pub expected: usize,
    /// Kennungen, die in den Kacheln fehlen, sortiert.
    pub missing: Vec<String>,
}

/// Ergebnis der Prüfung einer Kacheldatei gegen die Layer-Dateien.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerCheck {
    /// Geprüfte Zoomstufe: die höchste der Datei.
    pub zoom: u8,
    /// Je Layer die Zahlen, in der Reihenfolge von [`LAYER_NAMES`].
    pub layers: Vec<LayerCount>,
}

impl LayerCheck {
    /// Ob jedes Objekt in den Kacheln steht.
    #[must_use]
    pub fn complete(&self) -> bool {
        self.layers.iter().all(|layer| layer.missing.is_empty())
    }
}

fn unreadable(path: &Path, detail: &str) -> PipelineError {
    PipelineError::Io {
        path: path.to_owned(),
        detail: detail.to_owned(),
    }
}

/// Ein Feld einer Nachricht in Protocol Buffers.
enum Field<'a> {
    Number(u64),
    Bytes(&'a [u8]),
    Fixed,
}

fn next_field<'a>(bytes: &'a [u8], at: &mut usize) -> Option<(u64, Field<'a>)> {
    let key = read_varint(bytes, at)?;
    let number = key >> 3;
    let skip = |at: &mut usize, width: usize| -> Option<()> {
        let end = at.checked_add(width)?;
        (end <= bytes.len()).then(|| *at = end)
    };
    match key & 7 {
        0 => Some((number, Field::Number(read_varint(bytes, at)?))),
        1 => skip(at, 8).map(|()| (number, Field::Fixed)),
        2 => {
            let length = usize::try_from(read_varint(bytes, at)?).ok()?;
            let end = at.checked_add(length)?;
            let payload = bytes.get(*at..end)?;
            *at = end;
            Some((number, Field::Bytes(payload)))
        }
        5 => skip(at, 4).map(|()| (number, Field::Fixed)),
        _ => None,
    }
}

/// Der Wert eines Felds als Text, soweit er eine Kennung sein kann: Text
/// oder ganze Zahl.
fn value_text(bytes: &[u8]) -> Option<String> {
    let mut at = 0;
    let mut text = None;
    while at < bytes.len() {
        match next_field(bytes, &mut at)? {
            (1, Field::Bytes(payload)) => {
                text = Some(String::from_utf8_lossy(payload).into_owned())
            }
            (4 | 5, Field::Number(number)) => text = Some(number.to_string()),
            _ => {}
        }
    }
    text
}

/// Die Verweise eines Objekts auf Schlüssel und Werte, immer paarweise.
fn feature_tags(bytes: &[u8]) -> Option<Vec<u64>> {
    let mut at = 0;
    let mut tags = Vec::new();
    while at < bytes.len() {
        match next_field(bytes, &mut at)? {
            (2, Field::Bytes(packed)) => {
                let mut inner = 0;
                while inner < packed.len() {
                    tags.push(read_varint(packed, &mut inner)?);
                }
            }
            (2, Field::Number(number)) => tags.push(number),
            _ => {}
        }
    }
    Some(tags)
}

/// Liest aus einem Layer einer Kachel die Kennungen seiner Objekte.
fn layer_ids(bytes: &[u8]) -> Option<(String, Vec<String>)> {
    let mut at = 0;
    let mut name = String::new();
    let mut keys: Vec<&[u8]> = Vec::new();
    let mut values: Vec<&[u8]> = Vec::new();
    let mut features: Vec<&[u8]> = Vec::new();
    while at < bytes.len() {
        match next_field(bytes, &mut at)? {
            (1, Field::Bytes(payload)) => name = String::from_utf8_lossy(payload).into_owned(),
            (2, Field::Bytes(payload)) => features.push(payload),
            (3, Field::Bytes(payload)) => keys.push(payload),
            (4, Field::Bytes(payload)) => values.push(payload),
            _ => {}
        }
    }
    let Some(id_key) = keys.iter().position(|key| *key == ID_KEY.as_bytes()) else {
        return Some((name, Vec::new()));
    };
    let mut ids = Vec::new();
    for feature in features {
        let tags = feature_tags(feature)?;
        for [key, value] in tags.as_chunks::<2>().0 {
            if usize::try_from(*key).ok() != Some(id_key) {
                continue;
            }
            let value = usize::try_from(*value).ok().and_then(|at| values.get(at))?;
            ids.push(value_text(value)?);
        }
    }
    Some((name, ids))
}

/// Trägt die Kennungen aller Objekte einer Vektorkachel je Layer ein.
/// `None`, wenn die Kachel nicht lesbar ist.
#[must_use]
pub fn tile_ids(tile: &[u8], found: &mut BTreeMap<String, BTreeSet<String>>) -> Option<()> {
    let mut at = 0;
    while at < tile.len() {
        if let (3, Field::Bytes(layer)) = next_field(tile, &mut at)? {
            let (name, ids) = layer_ids(layer)?;
            found.entry(name).or_default().extend(ids);
        }
    }
    Some(())
}

/// Die Kennungen einer Layer-Datei, ein GeoJSON-Objekt je Zeile.
fn expected_ids(path: &Path) -> Result<BTreeSet<String>, PipelineError> {
    let text = std::fs::read_to_string(path).map_err(|err| io_error(path, &err))?;
    let mut ids = BTreeSet::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let feature: Value = serde_json::from_str(line)
            .map_err(|err| unreadable(path, &format!("Zeile ist kein JSON: {err}")))?;
        let id = feature
            .get("properties")
            .and_then(|properties| properties.get(ID_KEY))
            .and_then(Value::as_str)
            .ok_or_else(|| unreadable(path, "Objekt ohne Kennung"))?;
        ids.insert(id.to_owned());
    }
    Ok(ids)
}

/// Prüft, ob jedes Objekt der Layer-Dateien in `layer_dir` in der höchsten
/// Zoomstufe der Kacheldatei `tiles` steht.
pub fn check_layers(layer_dir: &Path, tiles: &Path) -> Result<LayerCheck, PipelineError> {
    let mut reader = PmTilesReader::open(tiles)?;
    let zoom = reader.header().max_zoom;
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for content in reader.zoom_contents(zoom)? {
        // Vektorkacheln liegen meist mit gzip gepackt in der Datei.
        let tile = if content.starts_with(&[0x1f, 0x8b]) {
            let mut unpacked = Vec::new();
            GzDecoder::new(content.as_slice())
                .take(MAX_TILE_BYTES)
                .read_to_end(&mut unpacked)
                .map_err(|err| unreadable(tiles, &format!("Kachel nicht entpackbar: {err}")))?;
            unpacked
        } else {
            content
        };
        tile_ids(&tile, &mut found)
            .ok_or_else(|| unreadable(tiles, "Kachel ist keine lesbare Vektorkachel"))?;
    }
    let mut layers = Vec::new();
    for name in LAYER_NAMES {
        let expected = expected_ids(&layer_dir.join(format!("{name}.{LAYER_EXTENSION}")))?;
        let present = found.get(name);
        let missing: Vec<String> = expected
            .iter()
            .filter(|id| !present.is_some_and(|present| present.contains(*id)))
            .cloned()
            .collect();
        layers.push(LayerCount {
            layer: name.to_owned(),
            expected: expected.len(),
            missing,
        });
    }
    Ok(LayerCheck { zoom, layers })
}
