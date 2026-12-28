//! PMTiles (Version 3) schreiben und lesen, so weit die Pipeline es braucht.
//!
//! Die Vektorkacheln der Karte baut ein Kachelwerkzeug. Die Höhenkacheln für
//! die Geländeschummerung rechnet die Pipeline selbst ([`crate::relief`]) und
//! schreibt sie hier in eine PMTiles-Datei. Der Leser dient den Tests und
//! dem Nachsehen in fertigen Dateien; er liest auch Dateien mit
//! Unterverzeichnissen, wie tippecanoe und Planetiler sie schreiben.
//!
//! Aufbau einer Datei: Kopf (127 Byte), Hauptverzeichnis, Metadaten als
//! JSON, Unterverzeichnisse, Kacheldaten. Verzeichnisse und Metadaten sind
//! mit gzip gepackt. Das Hauptverzeichnis muss samt Kopf in die ersten 16 KiB
//! passen.

use std::collections::{BTreeSet, HashMap};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::Value;

use crate::{PipelineError, io_error};

const MAGIC: &[u8; 7] = b"PMTiles";
const VERSION: u8 = 3;
const HEADER_BYTES: usize = 127;
/// Kopf und Hauptverzeichnis müssen in so viele Byte passen.
const ROOT_LIMIT: usize = 16_384;
/// Höchste Zoomstufe, die das Format kennt.
const MAX_ZOOM: u8 = 26;
/// Kennzahl „gzip“ für Verzeichnisse und Metadaten.
const COMPRESSION_GZIP: u8 = 2;
/// Kennzahl „nicht gepackt“.
const COMPRESSION_NONE: u8 = 1;
/// Kennzahl des Kachelformats PNG.
const TILE_TYPE_PNG: u8 = 2;
/// Größte Verzeichnis- oder Metadatengröße, die der Leser annimmt (64 MiB).
const MAX_SECTION_BYTES: u64 = 64 << 20;

fn malformed(path: &Path, detail: impl ToString) -> PipelineError {
    PipelineError::Io {
        path: path.to_owned(),
        detail: format!("keine brauchbare PMTiles-Datei: {}", detail.to_string()),
    }
}

/// Kennung einer Kachel: alle Kacheln der kleineren Zoomstufen zuerst,
/// innerhalb einer Stufe entlang der Hilbert-Kurve. `None` für eine Kachel,
/// die es in der Zoomstufe nicht gibt.
#[must_use]
pub fn tile_id(zoom: u8, x: u32, y: u32) -> Option<u64> {
    if zoom > MAX_ZOOM {
        return None;
    }
    let side = 1_u64 << zoom;
    let (mut x, mut y) = (u64::from(x), u64::from(y));
    if x >= side || y >= side {
        return None;
    }
    // Zahl der Kacheln aller kleineren Zoomstufen: (4^zoom − 1) / 3.
    let before = ((1_u64 << (2 * u32::from(zoom))) - 1) / 3;
    let mut along = 0_u64;
    let mut step = side / 2;
    while step > 0 {
        let right = u64::from(x & step > 0);
        let down = u64::from(y & step > 0);
        along += step * step * ((3 * right) ^ down);
        if down == 0 {
            if right == 1 {
                x = step - 1 - (x & (step - 1));
                y = step - 1 - (y & (step - 1));
            }
            std::mem::swap(&mut x, &mut y);
        }
        x &= step - 1;
        y &= step - 1;
        step /= 2;
    }
    Some(before + along)
}

fn push_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub(crate) fn read_varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut value = 0_u64;
    let mut shift = 0_u32;
    loop {
        let byte = *bytes.get(*at)?;
        *at += 1;
        if shift >= 64 {
            return None;
        }
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
        shift += 7;
    }
}

/// Ein Eintrag eines Verzeichnisses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Entry {
    tile_id: u64,
    offset: u64,
    length: u32,
    /// Zahl der aufeinanderfolgenden Kacheln mit diesem Inhalt; 0 heißt, der
    /// Eintrag zeigt auf ein Unterverzeichnis.
    run_length: u32,
}

fn encode_directory(entries: &[Entry]) -> Vec<u8> {
    let mut out = Vec::new();
    push_varint(&mut out, entries.len() as u64);
    let mut last = 0_u64;
    for entry in entries {
        push_varint(&mut out, entry.tile_id - last);
        last = entry.tile_id;
    }
    for entry in entries {
        push_varint(&mut out, u64::from(entry.run_length));
    }
    for entry in entries {
        push_varint(&mut out, u64::from(entry.length));
    }
    let mut expected = None;
    for entry in entries {
        // 0 heißt: schließt direkt an den vorigen Eintrag an.
        if expected == Some(entry.offset) {
            push_varint(&mut out, 0);
        } else {
            push_varint(&mut out, entry.offset + 1);
        }
        expected = Some(entry.offset + u64::from(entry.length));
    }
    out
}

fn decode_directory(bytes: &[u8]) -> Option<Vec<Entry>> {
    let mut at = 0;
    let count = usize::try_from(read_varint(bytes, &mut at)?).ok()?;
    // Jeder Eintrag braucht mindestens vier Byte.
    if count > bytes.len() / 4 + 1 {
        return None;
    }
    let mut entries = vec![
        Entry {
            tile_id: 0,
            offset: 0,
            length: 0,
            run_length: 0
        };
        count
    ];
    let mut last = 0_u64;
    for entry in &mut entries {
        last = last.checked_add(read_varint(bytes, &mut at)?)?;
        entry.tile_id = last;
    }
    for entry in &mut entries {
        entry.run_length = u32::try_from(read_varint(bytes, &mut at)?).ok()?;
    }
    for entry in &mut entries {
        entry.length = u32::try_from(read_varint(bytes, &mut at)?).ok()?;
    }
    let mut expected = 0_u64;
    for (index, entry) in entries.iter_mut().enumerate() {
        let raw = read_varint(bytes, &mut at)?;
        entry.offset = if raw == 0 && index > 0 {
            expected
        } else {
            raw.checked_sub(1)?
        };
        expected = entry.offset.checked_add(u64::from(entry.length))?;
    }
    Some(entries)
}

fn gzip(bytes: &[u8], path: &Path) -> Result<Vec<u8>, PipelineError> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::best());
    encoder
        .write_all(bytes)
        .map_err(|err| io_error(path, &err))?;
    encoder.finish().map_err(|err| io_error(path, &err))
}

/// Angaben zu einem Kachelsatz, die im Kopf der Datei stehen.
#[derive(Debug, Clone, PartialEq)]
pub struct TileSetInfo {
    /// Kleinste Zoomstufe mit Kacheln.
    pub min_zoom: u8,
    /// Größte Zoomstufe mit Kacheln.
    pub max_zoom: u8,
    /// Westrand in Grad.
    pub west: f64,
    /// Südrand in Grad.
    pub south: f64,
    /// Ostrand in Grad.
    pub east: f64,
    /// Nordrand in Grad.
    pub north: f64,
    /// Metadaten als JSON-Objekt, z.B. Name und Namensnennung.
    pub metadata: Value,
}

/// Schreibt PNG-Kacheln in eine PMTiles-Datei.
#[derive(Debug, Default)]
pub struct PmTilesWriter {
    /// Kennung und Inhalt jeder Kachel.
    tiles: Vec<(u64, Vec<u8>)>,
}

impl PmTilesWriter {
    /// Ein leerer Kachelsatz.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Nimmt die Kachel `zoom`/`x`/`y` mit dem Inhalt `png` auf.
    pub fn add(&mut self, zoom: u8, x: u32, y: u32, png: Vec<u8>) -> Result<(), PipelineError> {
        let id = tile_id(zoom, x, y)
            .ok_or_else(|| PipelineError::Usage(format!("Kachel {zoom}/{x}/{y} gibt es nicht")))?;
        self.tiles.push((id, png));
        Ok(())
    }

    /// Zahl der aufgenommenen Kacheln.
    #[must_use]
    pub fn len(&self) -> usize {
        self.tiles.len()
    }

    /// Ob noch keine Kachel aufgenommen ist.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tiles.is_empty()
    }

    /// Schreibt die Datei `path`. Fehler, wenn es sie schon gibt, wenn keine
    /// Kachel da ist oder eine doppelt vorkommt.
    pub fn write(mut self, path: &Path, info: &TileSetInfo) -> Result<(), PipelineError> {
        if path.exists() {
            return Err(PipelineError::OutputExists {
                path: path.to_owned(),
            });
        }
        if self.tiles.is_empty() {
            return Err(PipelineError::Usage("keine Kachel zu schreiben".to_owned()));
        }
        self.tiles.sort_by_key(|(id, _)| *id);
        if self.tiles.windows(2).any(|pair| match pair {
            [a, b] => a.0 == b.0,
            _ => false,
        }) {
            return Err(PipelineError::Usage(
                "Kachel doppelt aufgenommen".to_owned(),
            ));
        }

        // Gleiche Inhalte nur einmal ablegen: Folgen gleicher Kacheln als ein
        // Eintrag mit Länge, alle anderen Wiederholungen als Verweis auf die
        // erste Ablage.
        let mut data: Vec<u8> = Vec::new();
        let mut entries: Vec<Entry> = Vec::new();
        let mut stored: HashMap<&[u8], (u64, u32)> = HashMap::new();
        let mut contents = 0_u64;
        for (id, bytes) in &self.tiles {
            let length = u32::try_from(bytes.len())
                .map_err(|_| PipelineError::Usage("Kachel ist zu groß".to_owned()))?;
            let (offset, length) = match stored.get(bytes.as_slice()) {
                Some(place) => *place,
                None => {
                    let offset = data.len() as u64;
                    data.extend_from_slice(bytes);
                    stored.insert(bytes.as_slice(), (offset, length));
                    contents += 1;
                    (offset, length)
                }
            };
            match entries.last_mut() {
                Some(last)
                    if last.offset == offset
                        && last.length == length
                        && last.tile_id + u64::from(last.run_length) == *id =>
                {
                    last.run_length += 1;
                }
                _ => entries.push(Entry {
                    tile_id: *id,
                    offset,
                    length,
                    run_length: 1,
                }),
            }
        }

        let root = gzip(&encode_directory(&entries), path)?;
        if HEADER_BYTES + root.len() > ROOT_LIMIT {
            return Err(PipelineError::Usage(format!(
                "Verzeichnis mit {} Einträgen passt nicht in die ersten 16 KiB",
                entries.len()
            )));
        }
        let metadata = serde_json::to_vec(&info.metadata).map_err(|err| PipelineError::Io {
            path: path.to_owned(),
            detail: err.to_string(),
        })?;
        let metadata = gzip(&metadata, path)?;

        let root_offset = HEADER_BYTES as u64;
        let metadata_offset = root_offset + root.len() as u64;
        let data_offset = metadata_offset + metadata.len() as u64;
        let degrees = |value: f64| ((value * 1e7).round() as i32).to_le_bytes();

        let mut header = Vec::with_capacity(HEADER_BYTES);
        header.extend_from_slice(MAGIC);
        header.push(VERSION);
        for value in [
            root_offset,
            root.len() as u64,
            metadata_offset,
            metadata.len() as u64,
            // Keine Unterverzeichnisse: Abschnitt der Länge null vor den Kacheln.
            data_offset,
            0,
            data_offset,
            data.len() as u64,
            self.tiles.len() as u64,
            entries.len() as u64,
            contents,
        ] {
            header.extend_from_slice(&value.to_le_bytes());
        }
        // Die Kacheln liegen in der Reihenfolge ihrer Kennungen.
        header.push(1);
        header.push(COMPRESSION_GZIP);
        // PNG ist in sich gepackt.
        header.push(COMPRESSION_NONE);
        header.push(TILE_TYPE_PNG);
        header.push(info.min_zoom);
        header.push(info.max_zoom);
        for value in [info.west, info.south, info.east, info.north] {
            header.extend_from_slice(&degrees(value));
        }
        header.push(info.min_zoom);
        header.extend_from_slice(&degrees((info.west + info.east) / 2.0));
        header.extend_from_slice(&degrees((info.south + info.north) / 2.0));
        if header.len() != HEADER_BYTES {
            return Err(malformed(path, "Kopf hat die falsche Länge"));
        }

        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
            .map_err(|err| io_error(path, &err))?;
        for section in [&header, &root, &metadata, &data] {
            file.write_all(section)
                .map_err(|err| io_error(path, &err))?;
        }
        file.flush().map_err(|err| io_error(path, &err))
    }
}

/// Kopf einer PMTiles-Datei, so weit er hier gebraucht wird.
#[derive(Debug, Clone, PartialEq)]
pub struct PmTilesHeader {
    /// Kleinste Zoomstufe.
    pub min_zoom: u8,
    /// Größte Zoomstufe.
    pub max_zoom: u8,
    /// Westrand in Grad.
    pub west: f64,
    /// Südrand in Grad.
    pub south: f64,
    /// Ostrand in Grad.
    pub east: f64,
    /// Nordrand in Grad.
    pub north: f64,
    /// Zahl der Kacheln, die die Datei kennt.
    pub addressed_tiles: u64,
    /// Zahl der verschiedenen Kachelinhalte.
    pub tile_contents: u64,
    /// Kennzahl des Kachelformats: 1 Vektorkacheln, 2 PNG, 3 JPEG, 4 WebP.
    pub tile_type: u8,
    /// Kennzahl, wie die Kacheln gepackt sind: 1 gar nicht, 2 gzip.
    pub tile_compression: u8,
}

/// Liest Kacheln aus einer PMTiles-Datei.
#[derive(Debug)]
pub struct PmTilesReader {
    file: File,
    path: std::path::PathBuf,
    header: PmTilesHeader,
    internal_compression: u8,
    root: Vec<Entry>,
    metadata_offset: u64,
    metadata_length: u64,
    leaf_offset: u64,
    data_offset: u64,
}

impl PmTilesReader {
    /// Öffnet eine Datei und liest Kopf und Hauptverzeichnis.
    pub fn open(path: &Path) -> Result<Self, PipelineError> {
        let mut file = File::open(path).map_err(|err| io_error(path, &err))?;
        let mut head = [0_u8; HEADER_BYTES];
        file.read_exact(&mut head)
            .map_err(|_| malformed(path, "kürzer als der Kopf"))?;
        if head.get(..7) != Some(MAGIC.as_slice()) || head.get(7) != Some(&VERSION) {
            return Err(malformed(path, "Kennung oder Version stimmt nicht"));
        }
        let word = |at: usize| -> Result<u64, PipelineError> {
            head.get(at..at + 8)
                .and_then(|bytes| <[u8; 8]>::try_from(bytes).ok())
                .map(u64::from_le_bytes)
                .ok_or_else(|| malformed(path, "Kopf unvollständig"))
        };
        let byte = |at: usize| -> Result<u8, PipelineError> {
            head.get(at)
                .copied()
                .ok_or_else(|| malformed(path, "Kopf unvollständig"))
        };
        let degrees = |at: usize| -> Result<f64, PipelineError> {
            head.get(at..at + 4)
                .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
                .map(|bytes| f64::from(i32::from_le_bytes(bytes)) / 1e7)
                .ok_or_else(|| malformed(path, "Kopf unvollständig"))
        };
        let header = PmTilesHeader {
            min_zoom: byte(100)?,
            max_zoom: byte(101)?,
            west: degrees(102)?,
            south: degrees(106)?,
            east: degrees(110)?,
            north: degrees(114)?,
            addressed_tiles: word(72)?,
            tile_contents: word(88)?,
            tile_type: byte(99)?,
            tile_compression: byte(98)?,
        };
        let mut reader = Self {
            file,
            path: path.to_owned(),
            header,
            internal_compression: byte(97)?,
            root: Vec::new(),
            metadata_offset: word(24)?,
            metadata_length: word(32)?,
            leaf_offset: word(40)?,
            data_offset: word(56)?,
        };
        let (root_offset, root_length) = (word(8)?, word(16)?);
        reader.root = reader.directory(root_offset, root_length)?;
        Ok(reader)
    }

    /// Der Kopf der Datei.
    #[must_use]
    pub fn header(&self) -> &PmTilesHeader {
        &self.header
    }

    fn section(&mut self, offset: u64, length: u64) -> Result<Vec<u8>, PipelineError> {
        if length > MAX_SECTION_BYTES {
            return Err(malformed(&self.path, "Abschnitt ist zu groß"));
        }
        self.file
            .seek(SeekFrom::Start(offset))
            .map_err(|err| io_error(&self.path, &err))?;
        let mut bytes = vec![0_u8; length as usize];
        self.file
            .read_exact(&mut bytes)
            .map_err(|_| malformed(&self.path, "Abschnitt reicht über das Dateiende"))?;
        Ok(bytes)
    }

    /// Liest einen Abschnitt, der wie Verzeichnisse und Metadaten gepackt ist.
    fn unpacked(&mut self, offset: u64, length: u64) -> Result<Vec<u8>, PipelineError> {
        let bytes = self.section(offset, length)?;
        match self.internal_compression {
            COMPRESSION_NONE => Ok(bytes),
            COMPRESSION_GZIP => {
                let mut unpacked = Vec::new();
                GzDecoder::new(bytes.as_slice())
                    .take(MAX_SECTION_BYTES)
                    .read_to_end(&mut unpacked)
                    .map_err(|err| malformed(&self.path, err))?;
                Ok(unpacked)
            }
            other => Err(malformed(
                &self.path,
                format!("Packverfahren {other} wird nicht gelesen"),
            )),
        }
    }

    fn directory(&mut self, offset: u64, length: u64) -> Result<Vec<Entry>, PipelineError> {
        let bytes = self.unpacked(offset, length)?;
        decode_directory(&bytes).ok_or_else(|| malformed(&self.path, "Verzeichnis nicht lesbar"))
    }

    /// Die Metadaten der Datei als JSON.
    pub fn metadata(&mut self) -> Result<Value, PipelineError> {
        let bytes = self.unpacked(self.metadata_offset, self.metadata_length)?;
        serde_json::from_slice(&bytes).map_err(|err| malformed(&self.path, err))
    }

    /// Der Inhalt der Kachel `zoom`/`x`/`y`, so wie er in der Datei liegt
    /// (Vektorkacheln also meist noch mit gzip gepackt). `None`, wenn die
    /// Datei die Kachel nicht enthält.
    pub fn tile(&mut self, zoom: u8, x: u32, y: u32) -> Result<Option<Vec<u8>>, PipelineError> {
        let Some(id) = tile_id(zoom, x, y) else {
            return Ok(None);
        };
        let mut entries = self.root.clone();
        // Höchstens drei Ebenen von Unterverzeichnissen, wie die
        // Spezifikation sie vorsieht.
        for _ in 0..4 {
            let index = entries.partition_point(|entry| entry.tile_id <= id);
            let Some(entry) = index.checked_sub(1).and_then(|at| entries.get(at)).copied() else {
                return Ok(None);
            };
            if entry.run_length == 0 {
                entries =
                    self.directory(self.leaf_offset + entry.offset, u64::from(entry.length))?;
                continue;
            }
            if id - entry.tile_id >= u64::from(entry.run_length) {
                return Ok(None);
            }
            return self
                .section(self.data_offset + entry.offset, u64::from(entry.length))
                .map(Some);
        }
        Err(malformed(&self.path, "Verzeichnisse zu tief verschachtelt"))
    }

    /// Alle verschiedenen Kachelinhalte einer Zoomstufe, so wie sie in der
    /// Datei liegen. Ein Inhalt, auf den mehrere Kacheln zeigen, kommt einmal.
    pub fn zoom_contents(&mut self, zoom: u8) -> Result<Vec<Vec<u8>>, PipelineError> {
        if zoom > MAX_ZOOM {
            return Ok(Vec::new());
        }
        // Kennungen einer Zoomstufe: von (4^zoom − 1) / 3 bis vor (4^(zoom+1) − 1) / 3.
        let first = ((1_u64 << (2 * u32::from(zoom))) - 1) / 3;
        let end = ((1_u64 << (2 * (u32::from(zoom) + 1))) - 1) / 3;
        let mut found: BTreeSet<(u64, u32)> = BTreeSet::new();
        let mut pending = vec![(self.root.clone(), 0_u8)];
        while let Some((entries, depth)) = pending.pop() {
            for (index, entry) in entries.iter().enumerate() {
                if entry.tile_id >= end {
                    continue;
                }
                if entry.run_length == 0 {
                    // Ein Unterverzeichnis reicht bis vor den nächsten Eintrag.
                    let next = entries.get(index + 1).map(|next| next.tile_id);
                    if next.is_some_and(|next| next <= first) {
                        continue;
                    }
                    if depth >= 3 {
                        return Err(malformed(
                            &self.path,
                            "Verzeichnisse zu tief verschachtelt",
                        ));
                    }
                    let leaf = self
                        .directory(self.leaf_offset + entry.offset, u64::from(entry.length))?;
                    pending.push((leaf, depth + 1));
                } else if entry.tile_id + u64::from(entry.run_length) > first {
                    found.insert((entry.offset, entry.length));
                }
            }
        }
        found
            .into_iter()
            .map(|(offset, length)| self.section(self.data_offset + offset, u64::from(length)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Entry, decode_directory, encode_directory, tile_id};

    /// MAP-006: Die Kennungen der Kacheln folgen der Spezifikation von
    /// PMTiles; die Werte stammen aus deren Beispielen.
    #[test]
    fn map_006_tile_ids_follow_the_specification() {
        assert_eq!(tile_id(0, 0, 0), Some(0));
        assert_eq!(tile_id(1, 0, 0), Some(1));
        assert_eq!(tile_id(1, 0, 1), Some(2));
        assert_eq!(tile_id(1, 1, 1), Some(3));
        assert_eq!(tile_id(1, 1, 0), Some(4));
        assert_eq!(tile_id(2, 0, 0), Some(5));
        assert_eq!(tile_id(12, 3423, 1763), Some(19_078_479));
        assert_eq!(tile_id(1, 2, 0), None);
        assert_eq!(tile_id(27, 0, 0), None);
        // Jede Kachel einer Zoomstufe hat ihre eigene Kennung, lückenlos.
        let mut ids: Vec<u64> = (0..16)
            .flat_map(|x| (0..16).map(move |y| tile_id(4, x, y).unwrap()))
            .collect();
        ids.sort_unstable();
        let first = tile_id(4, 0, 0).unwrap();
        assert_eq!(ids, (first..first + 256).collect::<Vec<u64>>());
    }

    /// MAP-006: Ein Verzeichnis kommt so zurück, wie es geschrieben wurde.
    #[test]
    fn map_006_directory_round_trip() {
        let entries = vec![
            Entry {
                tile_id: 5,
                offset: 0,
                length: 100,
                run_length: 1,
            },
            Entry {
                tile_id: 6,
                offset: 100,
                length: 70_000,
                run_length: 3,
            },
            Entry {
                tile_id: 40,
                offset: 0,
                length: 100,
                run_length: 1,
            },
            Entry {
                tile_id: 1_000_000,
                offset: 70_100,
                length: 1,
                run_length: 0,
            },
        ];
        assert_eq!(decode_directory(&encode_directory(&entries)), Some(entries));
        assert_eq!(decode_directory(&[]), None);
        assert_eq!(decode_directory(&[200, 1]), None);
        assert_eq!(decode_directory(&encode_directory(&[])), Some(Vec::new()));
    }
}
