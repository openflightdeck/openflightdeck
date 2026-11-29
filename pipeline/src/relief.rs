//! Höhenkacheln für die Geländeschummerung der Karte (MAP-006).
//!
//! Aus den GeoTIFF-Kacheln des Höhenmodells entstehen Bildkacheln, in denen
//! jeder Bildpunkt eine Höhe trägt. Die Karte der App rechnet daraus die
//! Schummerung selbst und kann sie so für Tag und Nacht verschieden zeichnen.
//!
//! # Festlegungen
//!
//! - **Jeder Bildpunkt trägt die mittlere Höhe** aller Bildpunkte der Quelle,
//!   die in ihn fallen. Für ein ruhiges Schattenbild ist das Mittel richtig.
//!   Die Geländedatei für Abfragen und Profil ([`crate::terrain`]) nimmt
//!   dagegen die höchste Höhe; die beiden Dateien dienen verschiedenen
//!   Zwecken und dürfen nicht verwechselt werden. **Diese Kacheln sind nur
//!   zum Zeichnen da, nie für eine Aussage über Hindernisfreiheit.**
//! - **Kodierung „Terrarium“:** Höhe in Metern = Rot · 256 + Grün +
//!   Blau / 256 − 32768. Die Höhe wird vorher auf ein festes Raster
//!   gerundet, damit sich die Kacheln gut packen lassen.
//! - **Kacheln von 256 Bildpunkten** im üblichen Schema der Webkarten
//!   (Mercator). Die größte Zoomstufe wird aus der Quelle gerechnet, jede
//!   kleinere aus der nächstgrößeren durch Mitteln von je vier Bildpunkten.
//! - **Am Rand der Abdeckung** setzt sich die letzte bekannte Höhe fort,
//!   damit dort keine Scheinklippe im Schattenbild entsteht.
//! - **Fehlende Kacheln der Quelle sind nur Meer, wenn sie in `meer.txt`
//!   stehen**, wie bei der Geländedatei.

use std::collections::HashSet;
use std::f64::consts::PI;
use std::path::PathBuf;

use serde_json::json;

use crate::pmtiles::{PmTilesWriter, TileSetInfo};
use crate::png::encode_rgb;
use crate::terrain::{LOWEST_VALID_M, SEA_LIST, read_tile, terrain_error, tile_name};
use crate::{PipelineError, io_error};

/// Kantenlänge einer Kachel in Bildpunkten.
pub const TILE_PIXELS: usize = 256;
/// Mehr Kacheln in der größten Zoomstufe rechnet ein Lauf nicht; das
/// begrenzt den Arbeitsspeicher auf rund 3 GB.
const MAX_TILES: usize = 8192;
/// Höhe, die in der Kodierung als Null gilt.
const TERRARIUM_OFFSET: f64 = 32_768.0;

/// Was der Bau der Höhenkacheln wissen muss.
#[derive(Debug, Clone)]
pub struct ReliefConfig {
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
    /// Kleinste Zoomstufe der Kacheln.
    pub min_zoom: u8,
    /// Größte Zoomstufe der Kacheln.
    pub max_zoom: u8,
    /// Raster in Metern, auf das Höhen gerundet werden, z.B. 0,25.
    pub step_m: f64,
    /// Name der Quelle für die Metadaten der Datei.
    pub source: String,
    /// Namensnennung der Quelle für die Metadaten der Datei.
    pub attribution: String,
    /// Die PMTiles-Datei, die entsteht. Darf noch nicht existieren.
    pub output: PathBuf,
}

/// Ergebnis des Baus.
#[derive(Debug, Clone, PartialEq)]
pub struct ReliefReport {
    /// Zahl der Kacheln je Zoomstufe, die kleinste zuerst.
    pub tiles_per_zoom: Vec<(u8, usize)>,
    /// Tiefste mittlere Höhe eines Bildpunkts der größten Zoomstufe in Metern.
    pub lowest_m: f32,
    /// Höchste mittlere Höhe eines Bildpunkts der größten Zoomstufe in Metern.
    pub highest_m: f32,
}

/// Kodiert eine Höhe in Metern als Rot, Grün und Blau, gerundet auf das
/// Raster `step_m`.
#[must_use]
pub fn terrarium(elevation_m: f64, step_m: f64) -> [u8; 3] {
    let step = if step_m > 0.0 { step_m } else { 1.0 };
    let value = ((elevation_m / step).round() * step + TERRARIUM_OFFSET).clamp(0.0, 65_535.996);
    let whole = value.floor();
    // Alle drei Werte liegen nach dem Begrenzen in 0..=255.
    [
        (whole / 256.0).floor() as u8,
        (whole % 256.0) as u8,
        ((value - whole) * 256.0).floor() as u8,
    ]
}

/// Die Höhe in Metern, die ein Bildpunkt kodiert.
#[must_use]
pub fn terrarium_elevation(rgb: [u8; 3]) -> f64 {
    let [red, green, blue] = rgb.map(f64::from);
    red * 256.0 + green + blue / 256.0 - TERRARIUM_OFFSET
}

/// Spalte eines Ortes im Bild der ganzen Welt bei `zoom`, in Bildpunkten.
fn pixel_x(lon: f64, zoom: u8) -> f64 {
    (lon + 180.0) / 360.0 * world_pixels(zoom)
}

/// Zeile eines Ortes im Bild der ganzen Welt bei `zoom`, in Bildpunkten von
/// Norden.
fn pixel_y(lat: f64, zoom: u8) -> f64 {
    let stretched = lat.to_radians().tan().asinh();
    (1.0 - stretched / PI) / 2.0 * world_pixels(zoom)
}

fn world_pixels(zoom: u8) -> f64 {
    TILE_PIXELS as f64 * f64::from(1_u32 << zoom.min(30))
}

/// Höhen als Bild über einem Rechteck von Kacheln einer Zoomstufe.
struct Grid {
    zoom: u8,
    /// Spalte der westlichsten und Zeile der nördlichsten Kachel.
    tile_x: usize,
    tile_y: usize,
    tiles_x: usize,
    tiles_y: usize,
    /// Mittlere Höhe je Bildpunkt, zeilenweise von Norden.
    values: Vec<f32>,
}

impl Grid {
    fn width(&self) -> usize {
        self.tiles_x * TILE_PIXELS
    }

    fn height(&self) -> usize {
        self.tiles_y * TILE_PIXELS
    }

    /// Wert an einer Stelle; außerhalb gilt der nächste Wert am Rand.
    fn clamped(&self, x: i64, y: i64) -> f32 {
        let x = x.clamp(0, self.width() as i64 - 1) as usize;
        let y = y.clamp(0, self.height() as i64 - 1) as usize;
        self.values
            .get(y * self.width() + x)
            .copied()
            .unwrap_or(0.0)
    }

    /// Dieselben Höhen eine Zoomstufe kleiner: je vier Bildpunkte gemittelt.
    fn halved(&self) -> Self {
        let (tile_x, tile_y) = (self.tile_x / 2, self.tile_y / 2);
        let tiles_x = (self.tile_x + self.tiles_x - 1) / 2 - tile_x + 1;
        let tiles_y = (self.tile_y + self.tiles_y - 1) / 2 - tile_y + 1;
        // Um so viele Bildpunkte liegt das alte Bild im doppelt so großen
        // neuen nach Osten und Süden versetzt.
        let shift_x = ((self.tile_x - tile_x * 2) * TILE_PIXELS) as i64;
        let shift_y = ((self.tile_y - tile_y * 2) * TILE_PIXELS) as i64;
        let (width, height) = (tiles_x * TILE_PIXELS, tiles_y * TILE_PIXELS);
        let mut values = Vec::with_capacity(width * height);
        for y in 0..height as i64 {
            for x in 0..width as i64 {
                let (old_x, old_y) = (2 * x - shift_x, 2 * y - shift_y);
                let sum = self.clamped(old_x, old_y)
                    + self.clamped(old_x + 1, old_y)
                    + self.clamped(old_x, old_y + 1)
                    + self.clamped(old_x + 1, old_y + 1);
                values.push(sum / 4.0);
            }
        }
        Self {
            zoom: self.zoom - 1,
            tile_x,
            tile_y,
            tiles_x,
            tiles_y,
            values,
        }
    }

    /// Schreibt jede Kachel des Bilds als PNG in `writer`.
    fn write_tiles(&self, step_m: f64, writer: &mut PmTilesWriter) -> Result<usize, PipelineError> {
        let width = self.width();
        let mut rgb = Vec::with_capacity(TILE_PIXELS * TILE_PIXELS * 3);
        for row in 0..self.tiles_y {
            for col in 0..self.tiles_x {
                rgb.clear();
                for y in 0..TILE_PIXELS {
                    let start = (row * TILE_PIXELS + y) * width + col * TILE_PIXELS;
                    let line = self
                        .values
                        .get(start..start + TILE_PIXELS)
                        .unwrap_or_default();
                    for value in line {
                        rgb.extend_from_slice(&terrarium(f64::from(*value), step_m));
                    }
                }
                let png =
                    encode_rgb(TILE_PIXELS as u32, TILE_PIXELS as u32, &rgb).ok_or_else(|| {
                        PipelineError::Usage("Kachel ließ sich nicht packen".to_owned())
                    })?;
                // Die Zahl der Kacheln ist begrenzt und passt in u32.
                writer.add(
                    self.zoom,
                    (self.tile_x + col) as u32,
                    (self.tile_y + row) as u32,
                    png,
                )?;
            }
        }
        Ok(self.tiles_x * self.tiles_y)
    }
}

/// Setzt in jeder Zeile und danach in jeder Spalte Lücken mit dem nächsten
/// bekannten Wert fort. Liefert `false`, wenn es keinen einzigen Wert gibt.
fn fill_gaps(values: &mut [f32], width: usize) -> bool {
    let fill_line = |line: &mut [&mut f32]| -> bool {
        let Some(first) = line.iter().find(|v| !v.is_nan()).map(|v| **v) else {
            return false;
        };
        let mut last = first;
        for value in line.iter_mut() {
            if value.is_nan() {
                **value = last;
            } else {
                last = **value;
            }
        }
        true
    };
    let mut any = false;
    for row in values.chunks_mut(width) {
        let mut line: Vec<&mut f32> = row.iter_mut().collect();
        any |= fill_line(&mut line);
    }
    if !any {
        return false;
    }
    for col in 0..width {
        let mut line: Vec<&mut f32> = values.iter_mut().skip(col).step_by(width).collect();
        fill_line(&mut line);
    }
    true
}

/// Rechnet die Höhenkacheln und schreibt die PMTiles-Datei.
pub fn build_relief(config: &ReliefConfig) -> Result<ReliefReport, PipelineError> {
    if config.output.exists() {
        return Err(PipelineError::OutputExists {
            path: config.output.clone(),
        });
    }
    let usage = |text: &str| PipelineError::Usage(text.to_owned());
    if config.min_zoom > config.max_zoom || config.max_zoom > 14 {
        return Err(usage("Zoomstufen: 0 bis 14, die kleinste zuerst"));
    }
    if !(config.step_m > 0.0 && config.step_m <= 16.0) {
        return Err(usage("Raster der Höhen: über 0 bis 16 Meter"));
    }
    let (south, west) = (f64::from(config.south), f64::from(config.west));
    let (north, east) = (
        south + f64::from(config.rows),
        west + f64::from(config.cols),
    );
    if config.rows == 0
        || config.cols == 0
        || south < -85.0
        || north > 85.0
        || west < -180.0
        || east > 180.0
    {
        return Err(usage("Abdeckung liegt nicht im Bereich der Kartenkacheln"));
    }
    let zoom = config.max_zoom;
    let tile = TILE_PIXELS as f64;
    // Rechteck von Kacheln, das die Abdeckung enthält.
    let tile_x = (pixel_x(west, zoom) / tile).floor() as usize;
    let tile_y = (pixel_y(north, zoom) / tile).floor() as usize;
    let last_x = ((pixel_x(east, zoom) / tile).ceil() as usize).max(tile_x + 1) - 1;
    let last_y = ((pixel_y(south, zoom) / tile).ceil() as usize).max(tile_y + 1) - 1;
    let (tiles_x, tiles_y) = (last_x - tile_x + 1, last_y - tile_y + 1);
    if tiles_x * tiles_y > MAX_TILES {
        return Err(usage(
            "zu viele Kacheln in der größten Zoomstufe; Abdeckung oder Zoomstufe verkleinern",
        ));
    }
    let (width, height) = (tiles_x * TILE_PIXELS, tiles_y * TILE_PIXELS);
    let (origin_x, origin_y) = ((tile_x * TILE_PIXELS) as f64, (tile_y * TILE_PIXELS) as f64);

    let sea_path = config.input_dir.join(SEA_LIST);
    let sea: HashSet<String> = match std::fs::read_to_string(&sea_path) {
        Ok(text) => text.lines().map(|line| line.trim().to_owned()).collect(),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => HashSet::new(),
        Err(err) => return Err(io_error(&sea_path, &err)),
    };

    // Erst feststellen, was da ist, bevor gerechnet wird.
    let mut present = Vec::new();
    let mut sea_cells = Vec::new();
    for row in 0..config.rows {
        for col in 0..config.cols {
            // Die Abdeckung ist oben geprüft und passt in i16.
            let lat = config.south + row as i16;
            let lon = config.west + col as i16;
            let name = tile_name(lat, lon);
            let path = config.input_dir.join(format!("{name}.tif"));
            if path.exists() {
                present.push(path);
            } else if sea.contains(&name) {
                sea_cells.push((f64::from(lat), f64::from(lon)));
            } else {
                return Err(terrain_error(
                    &path,
                    format!("Kachel fehlt und steht nicht in {SEA_LIST}"),
                ));
            }
        }
    }

    // Stelle eines Ortes im Bild, wenn er darin liegt.
    let column = |lon: f64| -> Option<usize> {
        let x = (pixel_x(lon, zoom) - origin_x).floor();
        (x >= 0.0 && x < width as f64).then_some(x as usize)
    };
    let line = |lat: f64| -> Option<usize> {
        let y = (pixel_y(lat, zoom) - origin_y).floor();
        (y >= 0.0 && y < height as f64).then_some(y as usize)
    };

    let mut sums = vec![0.0_f32; width * height];
    let mut counts = vec![0_u16; width * height];
    for path in &present {
        let source = read_tile(path)?;
        let columns: Vec<Option<usize>> = (0..source.width)
            .map(|col| column(source.lon0 + col as f64 * source.lon_step))
            .collect();
        for row in 0..source.height {
            let Some(y) = line(source.lat0 - row as f64 * source.lat_step) else {
                continue;
            };
            let start = row * source.width;
            let Some(heights) = source.values.get(start..start + source.width) else {
                continue;
            };
            for (value, x) in heights.iter().zip(&columns) {
                let Some(x) = x else { continue };
                if !value.is_finite() || *value < LOWEST_VALID_M {
                    continue;
                }
                let at = y * width + x;
                if let (Some(sum), Some(count)) = (sums.get_mut(at), counts.get_mut(at))
                    && *count < u16::MAX
                {
                    *sum += *value;
                    *count += 1;
                }
            }
        }
    }

    // Mittel je Bildpunkt; ohne Bildpunkt der Quelle bleibt eine Lücke.
    let mut values: Vec<f32> = sums
        .iter()
        .zip(&counts)
        .map(|(sum, count)| {
            if *count == 0 {
                f32::NAN
            } else {
                sum / f32::from(*count)
            }
        })
        .collect();
    drop(sums);
    drop(counts);

    // Gradfelder, die als Meer eingetragen sind, liegen auf 0 m.
    for (lat, lon) in sea_cells {
        let x_range = (
            pixel_x(lon, zoom) - origin_x,
            pixel_x(lon + 1.0, zoom) - origin_x,
        );
        let y_range = (
            pixel_y(lat + 1.0, zoom) - origin_y,
            pixel_y(lat, zoom) - origin_y,
        );
        // Bildpunkte, deren Mitte im Gradfeld liegt.
        let span = |(from, to): (f64, f64), limit: usize| {
            let first = (from - 0.5).ceil().max(0.0) as usize;
            let end = ((to - 0.5).ceil().max(0.0) as usize).min(limit);
            first..end
        };
        for y in span(y_range, height) {
            for x in span(x_range, width) {
                if let Some(value) = values.get_mut(y * width + x)
                    && value.is_nan()
                {
                    *value = 0.0;
                }
            }
        }
    }

    let known = values.iter().filter(|value| !value.is_nan());
    let lowest_m = known.clone().fold(f32::INFINITY, |low, v| low.min(*v));
    let highest_m = known.fold(f32::NEG_INFINITY, |high, v| high.max(*v));
    if !fill_gaps(&mut values, width) {
        return Err(terrain_error(
            &config.input_dir,
            "kein einziger Bildpunkt mit Höhe in der Abdeckung",
        ));
    }

    let mut writer = PmTilesWriter::new();
    let mut tiles_per_zoom = Vec::new();
    let mut grid = Grid {
        zoom,
        tile_x,
        tile_y,
        tiles_x,
        tiles_y,
        values,
    };
    loop {
        tiles_per_zoom.push((grid.zoom, grid.write_tiles(config.step_m, &mut writer)?));
        if grid.zoom == config.min_zoom {
            break;
        }
        grid = grid.halved();
    }
    tiles_per_zoom.reverse();

    let info = TileSetInfo {
        min_zoom: config.min_zoom,
        max_zoom: config.max_zoom,
        west,
        south,
        east,
        north,
        metadata: json!({
            "name": "OpenFlightDeck Geländeschummerung",
            "description": "Mittlere Geländehöhe je Bildpunkt, nur zum Zeichnen der Schummerung. \
                            Nicht für Aussagen über Hindernisfreiheit.",
            "type": "overlay",
            "format": "png",
            "encoding": "terrarium",
            "tile_pixels": TILE_PIXELS,
            "elevation_step_m": config.step_m,
            "source": config.source,
            "attribution": config.attribution,
        }),
    };
    writer.write(&config.output, &info)?;
    Ok(ReliefReport {
        tiles_per_zoom,
        lowest_m,
        highest_m,
    })
}

#[cfg(test)]
mod tests {
    use super::{fill_gaps, pixel_x, pixel_y, terrarium, terrarium_elevation};

    /// MAP-006: Eine Höhe kommt aus der Kodierung auf das Raster genau
    /// zurück, auch unter dem Meeresspiegel.
    #[test]
    fn map_006_terrarium_round_trip() {
        for elevation in [-286.0, -0.3, 0.0, 0.1, 41.37, 1141.9, 2962.0, 8848.86] {
            for step in [0.25, 0.5, 1.0] {
                let decoded = terrarium_elevation(terrarium(elevation, step));
                assert!(
                    (decoded - elevation).abs() <= step / 2.0 + 1e-9,
                    "{elevation} mit Raster {step}: {decoded}"
                );
                // Der kodierte Wert liegt genau auf dem Raster.
                assert!(((decoded / step).round() * step - decoded).abs() < 1e-9);
            }
        }
        assert_eq!(terrarium(0.0, 1.0), [128, 0, 0]);
        assert_eq!(terrarium(1.5, 0.5), [128, 1, 128]);
        assert_eq!(terrarium(-1.0, 1.0), [127, 255, 0]);
        // Unsinnige Werte bleiben im darstellbaren Bereich.
        assert_eq!(terrarium(-1.0e9, 1.0), [0, 0, 0]);
        assert_eq!(terrarium(1.0e9, 1.0)[0], 255);
    }

    /// MAP-006: Die Lage im Kachelschema stimmt an bekannten Stellen.
    #[test]
    fn map_006_web_mercator_pixels() {
        assert_eq!(pixel_x(-180.0, 0), 0.0);
        assert_eq!(pixel_x(0.0, 0), 128.0);
        assert!((pixel_y(0.0, 0) - 128.0).abs() < 1e-9);
        // Der Nordrand des Kachelschemas liegt bei 85,0511° Nord.
        assert!(pixel_y(85.051_128_78, 0).abs() < 1e-6);
        // Kachel 10/550/335 liegt über Berlin (52,52° Nord, 13,40° Ost).
        assert_eq!((pixel_x(13.40, 10) / 256.0).floor(), 550.0);
        assert_eq!((pixel_y(52.52, 10) / 256.0).floor(), 335.0);
    }

    /// MAP-006: Lücken am Rand übernehmen den nächsten bekannten Wert.
    #[test]
    fn map_006_gaps_take_the_nearest_known_value() {
        let n = f32::NAN;
        let mut values = vec![
            n, n, n, n, //
            n, 5.0, 7.0, n, //
            n, n, 9.0, n, //
        ];
        assert!(fill_gaps(&mut values, 4));
        assert_eq!(
            values,
            [
                5.0, 5.0, 7.0, 7.0, //
                5.0, 5.0, 7.0, 7.0, //
                9.0, 9.0, 9.0, 9.0, //
            ]
        );
        let mut empty = vec![n; 6];
        assert!(!fill_gaps(&mut empty, 3));
    }
}
