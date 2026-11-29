//! Geländehöhen als kompakte Datei für das Gerät (NAV-010).
//!
//! Die Pipeline rechnet ein Höhenmodell auf ein gröberes Raster um und
//! schreibt es mit [`TerrainBuilder`]; die App öffnet die Datei mit
//! [`TerrainStore`] und fragt Höhen ab. `TerrainStore` ist ein
//! [`ofd_geo::TerrainModel`] und passt damit direkt ins Vertikalprofil.
//!
//! # Festlegungen
//!
//! - **Raster in Bogensekunden.** Jedes volle Grad ist in quadratische Zellen
//!   geteilt, z.B. 3 Bogensekunden (rund 90 m in Nord-Süd-Richtung).
//! - **Jede Zelle nennt die höchste Höhe der Quelle in ihr**, auf ganze Meter
//!   aufgerundet. Eine Abfrage liefert den Wert der Zelle, in der der Punkt
//!   liegt, ohne Mittelung mit den Nachbarn. Das Gelände ist damit eher zu
//!   hoch als zu niedrig angegeben.
//! - **Drei Arten von Gradfeldern:** mit Höhen, „Meer“ (überall 0 m, die
//!   Quelle führt dafür keine Datei) und „keine Daten“. Außerhalb der
//!   Abdeckung und in Feldern ohne Daten gibt es keine Angabe statt einer
//!   geratenen Null.
//! - **Jedes Gradfeld ist in Blöcke geteilt**, die einzeln gepackt sind. Eine
//!   Abfrage entpackt nur den Block um den Punkt; so bleiben auch verstreute
//!   Abfragen schnell und der Speicherbedarf klein.
//! - **Quelle und Datenstand stehen in der Datei.**
//!
//! # Dateiformat, Version 1
//!
//! Alle Zahlen mit dem niederwertigen Byte zuerst.
//!
//! ```text
//! 8 Byte   Kennung "OFDTERR1"
//! u16      Zellgröße in Bogensekunden (Teiler von 3600)
//! u16      Blöcke je Grad in einer Richtung (Teiler der Zellen je Grad)
//! i16 i16  Südrand und Westrand der Abdeckung in ganzen Grad
//! u16 u16  Zahl der Gradfelder nach Norden und nach Osten
//! u16      Jahr, u8 Monat, u8 Tag des Datenstands
//! u16      Länge des Quellennamens, dann der Name in UTF-8
//! je Gradfeld (von Süd nach Nord, darin von West nach Ost)
//! und darin je Block (ebenso geordnet):
//!   u8     Art: 0 keine Daten, 1 Meer, 2 Höhen
//!   u64    Lage der Höhen in der Datei
//!   u32    Länge der Höhen in der Datei
//! danach die Höhen: je Block Deflate-komprimierte i16 in Metern,
//! zeilenweise von Süd nach Nord, darin von West nach Ost
//! ```

use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use ofd_geo::{LatLon, TerrainModel};
use ofd_units::AltitudeAmsl;

use crate::{CalendarDate, NavdataError};

const MAGIC: &[u8; 8] = b"OFDTERR1";
const KIND_NO_DATA: u8 = 0;
const KIND_SEA: u8 = 1;
const KIND_HEIGHTS: u8 = 2;
/// Bytes je Eintrag im Verzeichnis der Gradfelder.
const ENTRY_BYTES: usize = 13;
/// So viele entpackte Blöcke bleiben im Speicher. Bei 3 Bogensekunden und 4
/// Blöcken je Grad belegt ein Block 180 KB, zusammen also rund 12 MB.
const CACHED_BLOCKS: usize = 64;
/// Länge des festen Teils des Kopfs nach der Kennung.
const FIXED_HEADER: usize = 18;

fn corrupt(detail: impl ToString) -> NavdataError {
    NavdataError::StoreCorrupt {
        table: "terrain",
        detail: detail.to_string(),
    }
}

fn io(path: &Path, err: &std::io::Error) -> NavdataError {
    NavdataError::Store {
        detail: format!("{}: {err}", path.display()),
    }
}

/// Zahl der Zellen je Grad zu einer Zellgröße; Fehler, wenn die Größe kein
/// Teiler von 3600 ist oder die Blöcke die Zellen nicht ohne Rest teilen.
fn cells_per_degree(cell_arcsec: u16, blocks: u16) -> Result<usize, NavdataError> {
    if cell_arcsec == 0 || !3600_u16.is_multiple_of(cell_arcsec) {
        return Err(corrupt(format!(
            "Zellgröße {cell_arcsec} Bogensekunden teilt 3600 nicht"
        )));
    }
    let cells = 3600 / cell_arcsec;
    if blocks == 0 || blocks > 64 || !cells.is_multiple_of(blocks) {
        return Err(corrupt(format!(
            "{blocks} Blöcke je Grad teilen {cells} Zellen nicht"
        )));
    }
    Ok(usize::from(cells))
}

/// Inhalt eines Gradfelds beim Schreiben.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerrainTile {
    /// Für dieses Feld gibt es keine Angabe.
    NoData,
    /// Das Feld liegt ganz im Meer: überall 0 m.
    Sea,
    /// Höhen in Metern, zeilenweise von Süd nach Nord, darin von West nach
    /// Ost; Zellen je Grad im Quadrat.
    Heights(Vec<i16>),
}

/// Baut eine Geländedatei. Läuft in der Pipeline.
#[derive(Debug, Clone)]
pub struct TerrainBuilder {
    cell_arcsec: u16,
    blocks: u16,
    south: i16,
    west: i16,
    rows: u16,
    cols: u16,
    source: String,
    as_of: CalendarDate,
    tiles: Vec<TerrainTile>,
}

impl TerrainBuilder {
    /// Leere Abdeckung ab dem Südrand `south` und Westrand `west` (ganze
    /// Grad), `rows` Gradfelder nach Norden und `cols` nach Osten, mit Zellen
    /// von `cell_arcsec` Bogensekunden und `blocks` Blöcken je Grad in jeder
    /// Richtung. Alle Felder sind zunächst ohne Daten.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cell_arcsec: u16,
        blocks: u16,
        south: i16,
        west: i16,
        rows: u16,
        cols: u16,
        source: &str,
        as_of: CalendarDate,
    ) -> Result<Self, NavdataError> {
        cells_per_degree(cell_arcsec, blocks)?;
        let north = i32::from(south) + i32::from(rows);
        let east = i32::from(west) + i32::from(cols);
        if rows == 0 || cols == 0 || south < -90 || north > 90 || west < -180 || east > 180 {
            return Err(corrupt("Abdeckung liegt nicht auf der Erde"));
        }
        if source.trim().is_empty() || source.len() > usize::from(u16::MAX) {
            return Err(corrupt("Quelle fehlt oder ist zu lang"));
        }
        Ok(Self {
            cell_arcsec,
            blocks,
            south,
            west,
            rows,
            cols,
            source: source.to_owned(),
            as_of,
            tiles: vec![TerrainTile::NoData; usize::from(rows) * usize::from(cols)],
        })
    }

    /// Zellen je Grad in einer Richtung.
    #[must_use]
    pub fn cells(&self) -> usize {
        usize::from(3600 / self.cell_arcsec)
    }

    /// Setzt den Inhalt des Gradfelds mit der Südwestecke `lat`, `lon`.
    pub fn set_tile(&mut self, lat: i16, lon: i16, tile: TerrainTile) -> Result<(), NavdataError> {
        let cells = self.cells();
        if let TerrainTile::Heights(heights) = &tile
            && heights.len() != cells * cells
        {
            return Err(corrupt(format!(
                "Gradfeld {lat}/{lon} hat {} Höhen statt {}",
                heights.len(),
                cells * cells
            )));
        }
        let row = i32::from(lat) - i32::from(self.south);
        let col = i32::from(lon) - i32::from(self.west);
        let index = usize::try_from(row)
            .ok()
            .zip(usize::try_from(col).ok())
            .filter(|(row, col)| *row < usize::from(self.rows) && *col < usize::from(self.cols))
            .map(|(row, col)| row * usize::from(self.cols) + col)
            .ok_or_else(|| {
                corrupt(format!(
                    "Gradfeld {lat}/{lon} liegt außerhalb der Abdeckung"
                ))
            })?;
        match self.tiles.get_mut(index) {
            Some(slot) => {
                *slot = tile;
                Ok(())
            }
            None => Err(corrupt("Verzeichnis der Gradfelder ist zu kurz")),
        }
    }

    /// Schreibt die Datei. Fehler, wenn es sie schon gibt.
    pub fn write(&self, path: &Path) -> Result<(), NavdataError> {
        if path.exists() {
            return Err(NavdataError::Store {
                detail: format!("{} existiert bereits", path.display()),
            });
        }
        let mut header = Vec::new();
        header.extend_from_slice(MAGIC);
        header.extend_from_slice(&self.cell_arcsec.to_le_bytes());
        header.extend_from_slice(&self.blocks.to_le_bytes());
        header.extend_from_slice(&self.south.to_le_bytes());
        header.extend_from_slice(&self.west.to_le_bytes());
        header.extend_from_slice(&self.rows.to_le_bytes());
        header.extend_from_slice(&self.cols.to_le_bytes());
        header.extend_from_slice(&self.as_of.year().to_le_bytes());
        header.push(self.as_of.month());
        header.push(self.as_of.day());
        // Die Länge ist im Konstruktor geprüft.
        let source_length = u16::try_from(self.source.len()).map_err(corrupt)?;
        header.extend_from_slice(&source_length.to_le_bytes());
        header.extend_from_slice(self.source.as_bytes());

        let cells = self.cells();
        let blocks = usize::from(self.blocks);
        let block_cells = cells / blocks;
        let entries = self.tiles.len() * blocks * blocks;
        let mut offset = (header.len() + entries * ENTRY_BYTES) as u64;
        let mut directory = Vec::with_capacity(entries * ENTRY_BYTES);
        let mut payload: Vec<Vec<u8>> = Vec::new();
        for tile in &self.tiles {
            for block_row in 0..blocks {
                for block_col in 0..blocks {
                    let (kind, bytes) = match tile {
                        TerrainTile::NoData => (KIND_NO_DATA, Vec::new()),
                        TerrainTile::Sea => (KIND_SEA, Vec::new()),
                        TerrainTile::Heights(heights) => {
                            let mut encoder =
                                DeflateEncoder::new(Vec::new(), Compression::default());
                            for row in 0..block_cells {
                                let start = (block_row * block_cells + row) * cells
                                    + block_col * block_cells;
                                let line = heights
                                    .get(start..start + block_cells)
                                    .ok_or_else(|| corrupt("Gradfeld ist zu kurz"))?;
                                for height in line {
                                    encoder
                                        .write_all(&height.to_le_bytes())
                                        .map_err(|err| io(path, &err))?;
                                }
                            }
                            (
                                KIND_HEIGHTS,
                                encoder.finish().map_err(|err| io(path, &err))?,
                            )
                        }
                    };
                    let length = u32::try_from(bytes.len()).map_err(corrupt)?;
                    directory.push(kind);
                    directory.extend_from_slice(&offset.to_le_bytes());
                    directory.extend_from_slice(&length.to_le_bytes());
                    offset += u64::from(length);
                    payload.push(bytes);
                }
            }
        }

        let mut file = File::create_new(path).map_err(|err| io(path, &err))?;
        file.write_all(&header).map_err(|err| io(path, &err))?;
        file.write_all(&directory).map_err(|err| io(path, &err))?;
        for bytes in payload {
            file.write_all(&bytes).map_err(|err| io(path, &err))?;
        }
        file.sync_all().map_err(|err| io(path, &err))
    }
}

#[derive(Debug, Clone, Copy)]
struct Entry {
    kind: u8,
    offset: u64,
    length: u32,
}

/// Entpackte Blöcke nach ihrer Stelle im Verzeichnis, dazu die Reihenfolge
/// der letzten Nutzung.
#[derive(Debug, Default)]
struct TileCache {
    tiles: HashMap<usize, Arc<Vec<i16>>>,
    order: Vec<usize>,
}

/// Geöffnete Geländedatei.
#[derive(Debug)]
pub struct TerrainStore {
    file: Mutex<File>,
    cells: usize,
    blocks: usize,
    cell_arcsec: u16,
    south: i16,
    west: i16,
    rows: u16,
    cols: u16,
    source: String,
    as_of: CalendarDate,
    entries: Vec<Entry>,
    cache: Mutex<TileCache>,
}

impl TerrainStore {
    /// Öffnet eine Geländedatei und liest Kopf und Verzeichnis.
    pub fn open(path: &Path) -> Result<Self, NavdataError> {
        let mut file = File::open(path).map_err(|err| io(path, &err))?;
        let mut fixed = [0_u8; 8 + FIXED_HEADER];
        file.read_exact(&mut fixed)
            .map_err(|_| corrupt("Datei ist kürzer als der Kopf"))?;
        let (magic, rest) = fixed.split_at(8);
        if magic != MAGIC {
            return Err(corrupt("keine Geländedatei oder unbekannte Version"));
        }
        let word = |at: usize| -> Result<[u8; 2], NavdataError> {
            rest.get(at..at + 2)
                .and_then(|bytes| <[u8; 2]>::try_from(bytes).ok())
                .ok_or_else(|| corrupt("Kopf unvollständig"))
        };
        let cell_arcsec = u16::from_le_bytes(word(0)?);
        let blocks = u16::from_le_bytes(word(2)?);
        let south = i16::from_le_bytes(word(4)?);
        let west = i16::from_le_bytes(word(6)?);
        let rows = u16::from_le_bytes(word(8)?);
        let cols = u16::from_le_bytes(word(10)?);
        let year = u16::from_le_bytes(word(12)?);
        let (month, day) = match rest.get(14..16) {
            Some([month, day]) => (*month, *day),
            _ => return Err(corrupt("Kopf unvollständig")),
        };
        let source_length = usize::from(u16::from_le_bytes(word(16)?));
        let cells = cells_per_degree(cell_arcsec, blocks)?;
        let blocks = usize::from(blocks);
        let as_of = CalendarDate::new(year, month, day).map_err(corrupt)?;
        let north = i32::from(south) + i32::from(rows);
        let east = i32::from(west) + i32::from(cols);
        if rows == 0 || cols == 0 || south < -90 || north > 90 || west < -180 || east > 180 {
            return Err(corrupt("Abdeckung liegt nicht auf der Erde"));
        }

        let mut source = vec![0_u8; source_length];
        file.read_exact(&mut source)
            .map_err(|_| corrupt("Quellenname unvollständig"))?;
        let source =
            String::from_utf8(source).map_err(|_| corrupt("Quellenname ist kein UTF-8"))?;

        let count = usize::from(rows) * usize::from(cols) * blocks * blocks;
        let mut directory = vec![0_u8; count * ENTRY_BYTES];
        file.read_exact(&mut directory)
            .map_err(|_| corrupt("Verzeichnis der Blöcke unvollständig"))?;
        let file_length = file.metadata().map_err(|err| io(path, &err))?.len();
        let (chunks, _) = directory.as_chunks::<ENTRY_BYTES>();
        let mut entries = Vec::with_capacity(count);
        for chunk in chunks {
            let (kind, tail) = chunk.split_at(1);
            let (offset, length) = tail.split_at(8);
            let entry = Entry {
                kind: kind.first().copied().unwrap_or(KIND_NO_DATA),
                offset: u64::from_le_bytes(
                    <[u8; 8]>::try_from(offset).map_err(|_| corrupt("Verzeichnis beschädigt"))?,
                ),
                length: u32::from_le_bytes(
                    <[u8; 4]>::try_from(length).map_err(|_| corrupt("Verzeichnis beschädigt"))?,
                ),
            };
            let end = entry.offset.checked_add(u64::from(entry.length));
            let valid = match entry.kind {
                KIND_NO_DATA | KIND_SEA => true,
                KIND_HEIGHTS => end.is_some_and(|end| end <= file_length),
                _ => false,
            };
            if !valid {
                return Err(corrupt("Verzeichnis der Blöcke beschädigt"));
            }
            entries.push(entry);
        }

        Ok(Self {
            file: Mutex::new(file),
            cells,
            blocks,
            cell_arcsec,
            south,
            west,
            rows,
            cols,
            source,
            as_of,
            entries,
            cache: Mutex::new(TileCache::default()),
        })
    }

    /// Name der Quelle, z.B. „Copernicus DEM GLO-30“. Gehört in jede Anzeige
    /// der Geländedaten.
    #[must_use]
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Datenstand der Quelle.
    #[must_use]
    pub fn as_of(&self) -> CalendarDate {
        self.as_of
    }

    /// Zellgröße in Bogensekunden.
    #[must_use]
    pub fn cell_arcsec(&self) -> u16 {
        self.cell_arcsec
    }

    /// Geländehöhe an `position`: die höchste Höhe der Quelle in der Zelle,
    /// in der der Punkt liegt. `Ok(None)` außerhalb der Abdeckung und in
    /// Gradfeldern ohne Daten.
    pub fn elevation_at(&self, position: LatLon) -> Result<Option<AltitudeAmsl>, NavdataError> {
        let lat = position.lat() - f64::from(self.south);
        let lon = position.lon() - f64::from(self.west);
        let (rows, cols) = (f64::from(self.rows), f64::from(self.cols));
        if !(0.0..=rows).contains(&lat) || !(0.0..=cols).contains(&lon) {
            return Ok(None);
        }
        // Der Nord- und der Ostrand der Abdeckung gehören zum letzten Feld.
        let cells_total_lat = usize::from(self.rows) * self.cells;
        let cells_total_lon = usize::from(self.cols) * self.cells;
        // Die Werte sind nicht negativ und durch die Abdeckung begrenzt.
        let cell_lat = ((lat * self.cells as f64).floor() as usize).min(cells_total_lat - 1);
        let cell_lon = ((lon * self.cells as f64).floor() as usize).min(cells_total_lon - 1);
        let tile = (cell_lat / self.cells) * usize::from(self.cols) + cell_lon / self.cells;
        let block_cells = self.cells / self.blocks;
        let (in_tile_lat, in_tile_lon) = (cell_lat % self.cells, cell_lon % self.cells);
        let block = tile * self.blocks * self.blocks
            + (in_tile_lat / block_cells) * self.blocks
            + in_tile_lon / block_cells;
        let within = (in_tile_lat % block_cells) * block_cells + in_tile_lon % block_cells;

        let entry = self
            .entries
            .get(block)
            .ok_or_else(|| corrupt("Verzeichnis der Blöcke ist zu kurz"))?;
        let meters = match entry.kind {
            KIND_NO_DATA => return Ok(None),
            KIND_SEA => 0,
            _ => {
                let heights = self.block(block, *entry)?;
                *heights
                    .get(within)
                    .ok_or_else(|| corrupt("Block ist zu kurz"))?
            }
        };
        AltitudeAmsl::from_m(f64::from(meters))
            .map(Some)
            .map_err(corrupt)
    }

    /// Ein entpackter Block, aus dem Speicher oder frisch gelesen.
    fn block(&self, index: usize, entry: Entry) -> Result<Arc<Vec<i16>>, NavdataError> {
        {
            let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(heights) = cache.tiles.get(&index) {
                let heights = Arc::clone(heights);
                cache.order.retain(|used| *used != index);
                cache.order.push(index);
                return Ok(heights);
            }
        }

        let mut packed = vec![0_u8; entry.length as usize];
        {
            let mut file = self.file.lock().unwrap_or_else(PoisonError::into_inner);
            file.seek(SeekFrom::Start(entry.offset))
                .and_then(|_| file.read_exact(&mut packed))
                .map_err(|err| corrupt(format!("Block nicht lesbar: {err}")))?;
        }
        let block_cells = self.cells / self.blocks;
        let expected = block_cells * block_cells * 2;
        let mut bytes = Vec::with_capacity(expected);
        // Höchstens ein Byte mehr lesen als erwartet, damit eine beschädigte
        // Datei den Speicher nicht füllt.
        DeflateDecoder::new(packed.as_slice())
            .take(expected as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|err| corrupt(format!("Block nicht entpackbar: {err}")))?;
        if bytes.len() != expected {
            return Err(corrupt("Block hat die falsche Größe"));
        }
        let (pairs, _) = bytes.as_chunks::<2>();
        let heights: Arc<Vec<i16>> =
            Arc::new(pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect());

        let mut cache = self.cache.lock().unwrap_or_else(PoisonError::into_inner);
        cache.tiles.insert(index, Arc::clone(&heights));
        cache.order.retain(|used| *used != index);
        cache.order.push(index);
        while cache.order.len() > CACHED_BLOCKS {
            let oldest = cache.order.remove(0);
            cache.tiles.remove(&oldest);
        }
        Ok(heights)
    }
}

impl TerrainModel for TerrainStore {
    /// Wie [`TerrainStore::elevation_at`]; ein Lesefehler ergibt hier „keine
    /// Angabe“, damit das Profil die Lücke zeigt, statt abzubrechen.
    fn elevation(&self, position: LatLon) -> Option<AltitudeAmsl> {
        self.elevation_at(position).ok().flatten()
    }
}
