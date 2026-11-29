//! Rechnet ein Höhenmodell aus GeoTIFF-Kacheln in die kompakte Geländedatei
//! der App um (NAV-010).
//!
//! Eingabe sind die Kacheln von Copernicus DEM GLO-30, je Grad eine Datei,
//! wie `pipeline/karte/hoehenmodell.sh` sie lädt. Die Lage jedes Bildpunkts
//! kommt aus den Georeferenz-Angaben der Datei, nicht aus Annahmen über das
//! Raster.
//!
//! # Festlegungen
//!
//! - **Jede Zelle bekommt die höchste Höhe aller Bildpunkte, die in ihr oder
//!   auf ihrem Rand liegen**, auf ganze Meter aufgerundet. Ein Bildpunkt genau
//!   auf einer Zellgrenze zählt für beide Seiten, auch über die Grenze zweier
//!   Gradfelder hinweg.
//! - **Fehlende Kacheln sind nur dann Meer, wenn sie in der Liste
//!   `meer.txt` stehen**, die das Ladeskript schreibt. Fehlt eine Kachel
//!   ohne Eintrag, bricht die Umrechnung ab: Eine unvollständig geladene
//!   Kachel darf nicht als Meer mit 0 m enden.
//! - **Eine Zelle ohne einen einzigen Bildpunkt ist ein Fehler.**

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use ofd_navdata::{CalendarDate, TerrainBuilder, TerrainTile};
use tiff::decoder::{Decoder, DecodingResult};
use tiff::tags::Tag;

use crate::{PipelineError, io_error};

/// Name der Liste der Kacheln ohne Daten (nur Meer) im Eingabeordner.
pub const SEA_LIST: &str = "meer.txt";

/// Blöcke je Grad in der Geländedatei. Bei 3 Bogensekunden ergibt das Blöcke
/// von 300 mal 300 Zellen, gepackt je rund 100 KB.
const BLOCKS_PER_DEGREE: u16 = 4;
/// Höhen unter diesem Wert in Metern gelten als „keine Angabe“ in der Quelle.
pub(crate) const LOWEST_VALID_M: f32 = -1000.0;
/// Bruchteil einer Zelle, um den ein Bildpunkt an einer Zellgrenze als „auf
/// der Grenze“ gilt.
const EDGE: f64 = 1e-6;

/// Was die Umrechnung wissen muss.
#[derive(Debug, Clone)]
pub struct TerrainConfig {
    /// Ordner mit den GeoTIFF-Kacheln und `meer.txt`.
    pub input_dir: PathBuf,
    /// Südrand der Abdeckung in ganzen Grad.
    pub south: i16,
    /// Westrand der Abdeckung in ganzen Grad.
    pub west: i16,
    /// Zahl der Gradfelder nach Norden.
    pub rows: u16,
    /// Zahl der Gradfelder nach Osten.
    pub cols: u16,
    /// Zellgröße der Geländedatei in Bogensekunden.
    pub cell_arcsec: u16,
    /// Name der Quelle für die Geländedatei.
    pub source: String,
    /// Datenstand der Quelle.
    pub as_of: CalendarDate,
    /// Die Geländedatei, die entsteht. Darf noch nicht existieren.
    pub output: PathBuf,
}

/// Ergebnis der Umrechnung.
#[derive(Debug, Clone, PartialEq)]
pub struct TerrainReport {
    /// Gradfelder mit Höhen.
    pub tiles_with_heights: usize,
    /// Gradfelder, die als Meer eingetragen sind.
    pub sea_tiles: usize,
    /// Tiefste Höhe in Metern über alle Zellen.
    pub lowest_m: i16,
    /// Höchste Höhe in Metern über alle Zellen.
    pub highest_m: i16,
}

/// Dateiname der Kachel mit der Südwestecke `lat`, `lon`, ohne Endung.
#[must_use]
pub fn tile_name(lat: i16, lon: i16) -> String {
    let ns = if lat < 0 { 'S' } else { 'N' };
    let ew = if lon < 0 { 'W' } else { 'E' };
    format!(
        "Copernicus_DSM_COG_10_{ns}{:02}_00_{ew}{:03}_00_DEM",
        lat.unsigned_abs(),
        lon.unsigned_abs()
    )
}

pub(crate) fn terrain_error(path: &Path, detail: impl ToString) -> PipelineError {
    PipelineError::Io {
        path: path.to_owned(),
        detail: detail.to_string(),
    }
}

/// Höhen einer Kachel mit ihrer Georeferenz.
pub(crate) struct SourceTile {
    pub(crate) width: usize,
    pub(crate) height: usize,
    /// Länge der Mitte des ersten Bildpunkts und Abstand der Spalten in Grad.
    pub(crate) lon0: f64,
    pub(crate) lon_step: f64,
    /// Breite der Mitte des ersten Bildpunkts (oben) und Abstand der Zeilen.
    pub(crate) lat0: f64,
    pub(crate) lat_step: f64,
    pub(crate) values: Vec<f32>,
}

pub(crate) fn read_tile(path: &Path) -> Result<SourceTile, PipelineError> {
    let file = File::open(path).map_err(|err| io_error(path, &err))?;
    let bad = |detail: String| terrain_error(path, detail);
    let mut decoder =
        Decoder::new(BufReader::new(file)).map_err(|err| bad(format!("kein TIFF: {err}")))?;
    let (width, height) = decoder
        .dimensions()
        .map_err(|err| bad(format!("Bildgröße fehlt: {err}")))?;
    let scale = decoder
        .get_tag_f64_vec(Tag::ModelPixelScaleTag)
        .map_err(|err| bad(format!("Georeferenz (Maßstab) fehlt: {err}")))?;
    let tie = decoder
        .get_tag_f64_vec(Tag::ModelTiepointTag)
        .map_err(|err| bad(format!("Georeferenz (Passpunkt) fehlt: {err}")))?;
    let (Some(&lon_step), Some(&lat_step)) = (scale.first(), scale.get(1)) else {
        return Err(bad("Georeferenz (Maßstab) unvollständig".to_owned()));
    };
    let (Some(&tie_col), Some(&tie_row), Some(&tie_lon), Some(&tie_lat)) =
        (tie.first(), tie.get(1), tie.get(3), tie.get(4))
    else {
        return Err(bad("Georeferenz (Passpunkt) unvollständig".to_owned()));
    };
    let plausible = lon_step > 0.0
        && lat_step > 0.0
        && lon_step < 1.0
        && lat_step < 1.0
        && tie_lon.is_finite()
        && tie_lat.is_finite();
    if !plausible {
        return Err(bad("Georeferenz unplausibel".to_owned()));
    }
    let values = match decoder
        .read_image()
        .map_err(|err| bad(format!("Bild nicht lesbar: {err}")))?
    {
        DecodingResult::F32(values) => values,
        DecodingResult::I16(values) => values.into_iter().map(f32::from).collect(),
        _ => {
            return Err(bad(
                "Höhen sind weder 32-Bit-Gleitkomma noch 16-Bit-Ganzzahl".to_owned(),
            ));
        }
    };
    let (width, height) = (width as usize, height as usize);
    if values.len() != width * height {
        return Err(bad(
            "Bild hat mehr als einen Kanal oder die falsche Größe".to_owned()
        ));
    }
    // Der Passpunkt bezeichnet je nach Rasterart die Mitte eines Bildpunkts
    // („PixelIsPoint“, so liefert Copernicus) oder seine linke obere Ecke
    // („PixelIsArea“, der Standard, wenn die Angabe fehlt). Im zweiten Fall
    // liegt die Mitte einen halben Schritt weiter.
    let to_centre = if pixel_is_point(&mut decoder) {
        0.0
    } else {
        0.5
    };
    Ok(SourceTile {
        width,
        height,
        lon0: tie_lon + (to_centre - tie_col) * lon_step,
        lon_step,
        lat0: tie_lat - (to_centre - tie_row) * lat_step,
        lat_step,
        values,
    })
}

/// Schlüssel `GTRasterTypeGeoKey` im GeoTIFF und sein Wert für „der Passpunkt
/// ist die Mitte des Bildpunkts“.
const RASTER_TYPE_KEY: u16 = 1025;
const RASTER_PIXEL_IS_POINT: u16 = 2;

/// Ob die Datei ihre Bildpunkte als Punkte (Mitte) statt als Flächen (Ecke)
/// georeferenziert.
fn pixel_is_point(decoder: &mut Decoder<BufReader<File>>) -> bool {
    let Ok(Some(keys)) = decoder.find_tag_unsigned_vec::<u16>(Tag::GeoKeyDirectoryTag) else {
        return false;
    };
    // Vier Zahlen Kopf, dann je Schlüssel: Kennung, Ort, Anzahl, Wert.
    let (entries, _) = keys.get(4..).unwrap_or_default().as_chunks::<4>();
    entries.iter().any(|[key, location, _, value]| {
        *key == RASTER_TYPE_KEY && *location == 0 && *value == RASTER_PIXEL_IS_POINT
    })
}

/// Die ein oder zwei Zellen, zu denen eine Lage `position` (in Zellen ab dem
/// Rand der Abdeckung) gehört, begrenzt auf `0..total`.
fn cells_at(position: f64, total: usize) -> [Option<usize>; 2] {
    let pick = |value: f64| {
        let cell = value.floor();
        (cell >= 0.0 && cell < total as f64).then_some(cell as usize)
    };
    let low = pick(position - EDGE);
    let high = pick(position + EDGE);
    if low == high {
        [low, None]
    } else {
        [low, high]
    }
}

/// Rechnet die Kacheln um und schreibt die Geländedatei.
pub fn build_terrain(config: &TerrainConfig) -> Result<TerrainReport, PipelineError> {
    if config.output.exists() {
        return Err(PipelineError::OutputExists {
            path: config.output.clone(),
        });
    }
    let mut builder = TerrainBuilder::new(
        config.cell_arcsec,
        BLOCKS_PER_DEGREE,
        config.south,
        config.west,
        config.rows,
        config.cols,
        &config.source,
        config.as_of,
    )?;
    let cells = builder.cells();
    let (rows, cols) = (usize::from(config.rows), usize::from(config.cols));
    let (total_lat, total_lon) = (rows * cells, cols * cells);

    let sea_path = config.input_dir.join(SEA_LIST);
    let sea: HashSet<String> = match std::fs::read_to_string(&sea_path) {
        Ok(text) => text.lines().map(|line| line.trim().to_owned()).collect(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => HashSet::new(),
        Err(err) => return Err(io_error(&sea_path, &err)),
    };

    // Erst feststellen, was da ist, bevor gerechnet wird.
    let mut present = Vec::new();
    let mut sea_tiles = Vec::new();
    for row in 0..config.rows {
        for col in 0..config.cols {
            // Die Abdeckung ist im Builder geprüft und passt in i16.
            let lat = config.south + row as i16;
            let lon = config.west + col as i16;
            let name = tile_name(lat, lon);
            let path = config.input_dir.join(format!("{name}.tif"));
            if path.exists() {
                present.push((lat, lon, path));
            } else if sea.contains(&name) {
                sea_tiles.push((lat, lon));
            } else {
                return Err(terrain_error(
                    &path,
                    format!("Kachel fehlt und steht nicht in {SEA_LIST}"),
                ));
            }
        }
    }

    // Höchste Höhe je Zelle, je Gradfeld; i16::MIN heißt „noch kein Bildpunkt“.
    let mut heights: HashMap<(usize, usize), Vec<i16>> = present
        .iter()
        .map(|(lat, lon, _)| {
            let key = ((lat - config.south) as usize, (lon - config.west) as usize);
            (key, vec![i16::MIN; cells * cells])
        })
        .collect();

    for (_, _, path) in &present {
        let tile = read_tile(path)?;
        for row in 0..tile.height {
            let lat = tile.lat0 - row as f64 * tile.lat_step;
            let lat_cells = cells_at((lat - f64::from(config.south)) * cells as f64, total_lat);
            if lat_cells == [None, None] {
                continue;
            }
            let start = row * tile.width;
            let Some(line) = tile.values.get(start..start + tile.width) else {
                continue;
            };
            for (col, value) in line.iter().enumerate() {
                if !value.is_finite() || *value < LOWEST_VALID_M {
                    continue;
                }
                // Aufrunden; der Bereich von i16 reicht für jede Höhe der Erde.
                let meters = value.ceil().clamp(-32_000.0, 32_000.0) as i16;
                let lon = tile.lon0 + col as f64 * tile.lon_step;
                let lon_cells = cells_at((lon - f64::from(config.west)) * cells as f64, total_lon);
                for cell_lat in lat_cells.into_iter().flatten() {
                    for cell_lon in lon_cells.into_iter().flatten() {
                        let key = (cell_lat / cells, cell_lon / cells);
                        let within = (cell_lat % cells) * cells + cell_lon % cells;
                        if let Some(slot) = heights.get_mut(&key).and_then(|t| t.get_mut(within))
                            && meters > *slot
                        {
                            *slot = meters;
                        }
                    }
                }
            }
        }
    }

    let mut lowest = i16::MAX;
    let mut highest = i16::MIN;
    for (lat, lon, path) in &present {
        let key = ((lat - config.south) as usize, (lon - config.west) as usize);
        let tile = heights
            .remove(&key)
            .ok_or_else(|| terrain_error(path, "Gradfeld doppelt"))?;
        if tile.contains(&i16::MIN) {
            return Err(terrain_error(path, "Zelle ohne einen einzigen Bildpunkt"));
        }
        for height in &tile {
            lowest = lowest.min(*height);
            highest = highest.max(*height);
        }
        builder.set_tile(*lat, *lon, TerrainTile::Heights(tile))?;
    }
    for (lat, lon) in &sea_tiles {
        builder.set_tile(*lat, *lon, TerrainTile::Sea)?;
        lowest = lowest.min(0);
        highest = highest.max(0);
    }
    builder.write(&config.output)?;

    Ok(TerrainReport {
        tiles_with_heights: present.len(),
        sea_tiles: sea_tiles.len(),
        lowest_m: lowest,
        highest_m: highest,
    })
}
