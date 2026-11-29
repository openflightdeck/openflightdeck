//! Nachweise für MAP-006, Teil Geländeschummerung, in `docs/parity.md`: aus
//! GeoTIFF-Kacheln eines Höhenmodells entstehen Höhenkacheln in einer
//! PMTiles-Datei. Die Kacheln der Quelle hier sind erfunden und werden im
//! Test geschrieben.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::f64::consts::PI;
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use ofd_pipeline::PipelineError;
use ofd_pipeline::pmtiles::PmTilesReader;
use ofd_pipeline::png::decode_rgb;
use ofd_pipeline::relief::{
    ReliefConfig, ReliefReport, TILE_PIXELS, build_relief, terrarium_elevation,
};
use ofd_pipeline::terrain::{SEA_LIST, tile_name};
use tiff::encoder::{TiffEncoder, colortype};
use tiff::tags::Tag;

/// Bildpunkte je Grad in den erfundenen Kacheln der Quelle.
const PIXELS: usize = 64;
/// Größte Zoomstufe im Test. Ein Bildpunkt ist dort 360/2048 Grad breit, also
/// rund elf Bildpunkte der Quelle.
const MAX_ZOOM: u8 = 3;

fn workspace(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(path.join("kacheln")).unwrap();
    path
}

/// Schreibt eine Kachel der Quelle: Die Mitten der Bildpunkte liegen
/// gleichmäßig im Gradfeld, `height(lat, lon)` liefert die Höhe an der Mitte.
fn write_tile(directory: &Path, lat: i16, lon: i16, height: impl Fn(f64, f64) -> f32) {
    let step = 1.0 / PIXELS as f64;
    let data: Vec<f32> = (0..PIXELS)
        .flat_map(|row| (0..PIXELS).map(move |col| (row, col)))
        .map(|(row, col)| {
            let pixel_lat = f64::from(lat) + 1.0 - (row as f64 + 0.5) * step;
            let pixel_lon = f64::from(lon) + (col as f64 + 0.5) * step;
            height(pixel_lat, pixel_lon)
        })
        .collect();
    let path = directory.join(format!("{}.tif", tile_name(lat, lon)));
    let mut encoder = TiffEncoder::new(File::create(path).unwrap()).unwrap();
    let mut image = encoder
        .new_image::<colortype::Gray32Float>(PIXELS as u32, PIXELS as u32)
        .unwrap();
    image
        .encoder()
        .write_tag(Tag::ModelPixelScaleTag, &[step, step, 0.0][..])
        .unwrap();
    // Der Passpunkt ist die Nordwestecke des ersten Bildpunkts.
    image
        .encoder()
        .write_tag(
            Tag::ModelTiepointTag,
            &[0.0, 0.0, 0.0, f64::from(lon), f64::from(lat) + 1.0, 0.0][..],
        )
        .unwrap();
    image.write_data(&data).unwrap();
}

/// Das erfundene Gelände: Es steigt nach Osten um 100 m je Grad und nach
/// Norden um 40 m je Grad.
fn slope(lat: f64, lon: f64) -> f32 {
    (500.0 + 100.0 * (lon - 9.0) + 40.0 * (lat - 50.0)) as f32
}

fn config(workspace: &Path) -> ReliefConfig {
    ReliefConfig {
        input_dir: workspace.join("kacheln"),
        south: 50,
        west: 9,
        rows: 2,
        cols: 2,
        min_zoom: 1,
        max_zoom: MAX_ZOOM,
        step_m: 0.25,
        source: "Erfundenes Höhenmodell".to_owned(),
        attribution: "Erfundene Höhen".to_owned(),
        output: workspace.join("schummerung.pmtiles"),
    }
}

/// Abdeckung 50° bis 52° Nord, 9° bis 11° Ost: drei Felder mit dem
/// erfundenen Gelände, das Feld im Nordosten ist Meer.
fn build(name: &str) -> (PathBuf, ReliefReport) {
    let workspace = workspace(name);
    let tiles = workspace.join("kacheln");
    write_tile(&tiles, 50, 9, slope);
    write_tile(&tiles, 50, 10, slope);
    write_tile(&tiles, 51, 9, slope);
    fs::write(tiles.join(SEA_LIST), format!("{}\n", tile_name(51, 10))).unwrap();
    let report = build_relief(&config(&workspace)).unwrap();
    (workspace, report)
}

/// Bildpunkt im Bild der ganzen Welt bei `zoom`.
fn world_pixel(lat: f64, lon: f64, zoom: u8) -> (usize, usize) {
    let world = TILE_PIXELS as f64 * f64::from(1_u32 << zoom);
    let x = (lon + 180.0) / 360.0 * world;
    let y = (1.0 - lat.to_radians().tan().asinh() / PI) / 2.0 * world;
    (x.floor() as usize, y.floor() as usize)
}

/// Ort der Mitte eines Bildpunkts im Bild der ganzen Welt.
fn pixel_centre(x: usize, y: usize, zoom: u8) -> (f64, f64) {
    let world = TILE_PIXELS as f64 * f64::from(1_u32 << zoom);
    let lon = (x as f64 + 0.5) / world * 360.0 - 180.0;
    let stretched = PI * (1.0 - 2.0 * (y as f64 + 0.5) / world);
    (stretched.sinh().atan().to_degrees(), lon)
}

/// Liest die Höhe eines Bildpunkts der ganzen Welt aus der Datei.
fn elevation(reader: &mut PmTilesReader, zoom: u8, x: usize, y: usize) -> f64 {
    let tile = reader
        .tile(zoom, (x / TILE_PIXELS) as u32, (y / TILE_PIXELS) as u32)
        .unwrap()
        .unwrap_or_else(|| panic!("Kachel für {zoom}/{x}/{y} fehlt"));
    let (width, height, rgb) = decode_rgb(&tile).unwrap();
    assert_eq!(
        (width as usize, height as usize),
        (TILE_PIXELS, TILE_PIXELS)
    );
    let at = ((y % TILE_PIXELS) * TILE_PIXELS + x % TILE_PIXELS) * 3;
    terrarium_elevation([rgb[at], rgb[at + 1], rgb[at + 2]])
}

/// MAP-006: Jeder Bildpunkt trägt die mittlere Höhe der Quelle an seinem
/// Ort, kodiert als Terrarium und auf das Raster gerundet.
#[test]
fn map_006_pixels_carry_the_mean_elevation() {
    let (workspace, report) = build("map-006-mittlere-hoehe");
    let mut reader = PmTilesReader::open(&workspace.join("schummerung.pmtiles")).unwrap();

    // Bildpunkte, die ganz im Gelände liegen: Die Ebene ist dort linear, das
    // Mittel also die Höhe an der Mitte. Die Krümmung der Karte verschiebt
    // das Mittel um weniger als einen Meter.
    let mut checked = 0;
    for (lat, lon) in [
        (50.5, 9.5),
        (50.2, 10.7),
        (51.6, 9.3),
        (50.9, 9.9),
        (51.3, 9.6),
    ] {
        let (x, y) = world_pixel(lat, lon, MAX_ZOOM);
        let (centre_lat, centre_lon) = pixel_centre(x, y, MAX_ZOOM);
        let expected = f64::from(slope(centre_lat, centre_lon));
        let found = elevation(&mut reader, MAX_ZOOM, x, y);
        assert!(
            (found - expected).abs() < 1.0,
            "{lat}/{lon}: {found} statt {expected}"
        );
        // Auf das Raster von 0,25 m gerundet.
        assert!(((found * 4.0).round() / 4.0 - found).abs() < 1e-9);
        checked += 1;
    }
    assert_eq!(checked, 5);

    // Das Feld im Nordosten ist als Meer eingetragen: 0 m.
    let (x, y) = world_pixel(51.5, 10.5, MAX_ZOOM);
    assert_eq!(elevation(&mut reader, MAX_ZOOM, x, y), 0.0);

    assert!((report.lowest_m - 0.0).abs() < 1e-6);
    // Die höchste Stelle liegt im Südosten kurz vor 11° Ost.
    assert!(
        (690.0..=740.0).contains(&report.highest_m),
        "{}",
        report.highest_m
    );
}

/// MAP-006: Außerhalb der Abdeckung setzt sich die letzte bekannte Höhe
/// fort. So entsteht am Rand keine Scheinklippe im Schattenbild.
#[test]
fn map_006_edge_of_coverage_has_no_cliff() {
    let (workspace, _) = build("map-006-rand");
    let mut reader = PmTilesReader::open(&workspace.join("schummerung.pmtiles")).unwrap();
    // Am Westrand bei 9° Ost: der letzte Bildpunkt im Gelände und seine
    // Nachbarn weiter westlich in derselben Zeile.
    let (inside_x, y) = world_pixel(50.5, 9.3, MAX_ZOOM);
    let inside = elevation(&mut reader, MAX_ZOOM, inside_x, y);
    let (edge_x, _) = world_pixel(50.5, 9.0, MAX_ZOOM);
    let mut previous = inside;
    for x in (edge_x - 6..inside_x).rev() {
        let found = elevation(&mut reader, MAX_ZOOM, x, y);
        // Nie ein Sprung, und nach Westen hin nicht höher als weiter östlich.
        assert!(
            (found - previous).abs() < 25.0,
            "{x}: {found} nach {previous}"
        );
        assert!(found <= previous + 1e-9);
        assert!(found > 450.0, "{x}: {found}");
        previous = found;
    }
    // Weit außerhalb steht genau der Wert vom Rand.
    let far = elevation(&mut reader, MAX_ZOOM, edge_x - 6, y);
    let at_edge = elevation(&mut reader, MAX_ZOOM, edge_x, y);
    assert_eq!(far, at_edge);
}

/// MAP-006: Jede kleinere Zoomstufe ist das Mittel aus je vier Bildpunkten
/// der nächstgrößeren, und die Datei nennt Zoomstufen, Abdeckung und
/// Kodierung.
#[test]
fn map_006_lower_zooms_average_and_header_describes_the_set() {
    let (workspace, report) = build("map-006-zoomstufen");
    let mut reader = PmTilesReader::open(&workspace.join("schummerung.pmtiles")).unwrap();

    let header = reader.header().clone();
    assert_eq!((header.min_zoom, header.max_zoom), (1, MAX_ZOOM));
    assert_eq!(
        (header.west, header.south, header.east, header.north),
        (9.0, 50.0, 11.0, 52.0)
    );
    // PNG, nicht noch einmal gepackt.
    assert_eq!((header.tile_type, header.tile_compression), (2, 1));
    assert_eq!(report.tiles_per_zoom, [(1, 1), (2, 1), (3, 1)]);
    assert_eq!(header.addressed_tiles, 3);

    let metadata = reader.metadata().unwrap();
    assert_eq!(metadata["encoding"], "terrarium");
    assert_eq!(metadata["format"], "png");
    assert_eq!(metadata["attribution"], "Erfundene Höhen");
    assert_eq!(metadata["source"], "Erfundenes Höhenmodell");
    assert_eq!(metadata["elevation_step_m"], 0.25);

    // Die Abdeckung liegt in der Kachel 3/4/2, darunter 2/2/1 und 1/1/0.
    assert!(reader.tile(3, 4, 2).unwrap().is_some());
    assert!(reader.tile(2, 2, 1).unwrap().is_some());
    assert!(reader.tile(1, 1, 0).unwrap().is_some());
    assert!(reader.tile(3, 3, 2).unwrap().is_none());
    assert!(reader.tile(0, 0, 0).unwrap().is_none());

    for (lat, lon) in [(50.5, 9.5), (51.4, 9.4), (50.3, 10.6)] {
        for zoom in [2, 1] {
            let (x, y) = world_pixel(lat, lon, zoom);
            let mut sum = 0.0;
            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                sum += elevation(&mut reader, zoom + 1, 2 * x + dx, 2 * y + dy);
            }
            let found = elevation(&mut reader, zoom, x, y);
            // Bis auf die Rundung auf das Raster in beiden Stufen.
            assert!(
                (found - sum / 4.0).abs() <= 0.26,
                "{zoom} {lat}/{lon}: {found} statt {}",
                sum / 4.0
            );
        }
    }
}

/// MAP-006: Eine fehlende Kachel der Quelle ist nur Meer, wenn sie in der
/// Liste steht; sonst bricht der Bau ab. Vorhandenes wird nicht überschrieben.
#[test]
fn map_006_missing_source_tiles_and_existing_output_stop_the_build() {
    let workspace = workspace("map-006-fehlende-kachel");
    let tiles = workspace.join("kacheln");
    write_tile(&tiles, 50, 9, slope);
    write_tile(&tiles, 50, 10, slope);
    write_tile(&tiles, 51, 9, slope);
    let missing = build_relief(&config(&workspace)).unwrap_err();
    let PipelineError::Io { path, detail } = missing else {
        panic!("{missing:?}");
    };
    assert!(path.ends_with(format!("{}.tif", tile_name(51, 10))));
    assert!(detail.contains(SEA_LIST), "{detail}");
    assert!(!workspace.join("schummerung.pmtiles").exists());

    fs::write(tiles.join(SEA_LIST), format!("{}\n", tile_name(51, 10))).unwrap();
    build_relief(&config(&workspace)).unwrap();
    assert_eq!(
        build_relief(&config(&workspace)),
        Err(PipelineError::OutputExists {
            path: workspace.join("schummerung.pmtiles")
        })
    );

    // Unbrauchbare Angaben.
    for change in [
        (|c: &mut ReliefConfig| c.min_zoom = 4) as fn(&mut ReliefConfig),
        |c| c.max_zoom = 15,
        |c| c.step_m = 0.0,
        |c| c.rows = 0,
        |c| c.south = 86,
    ] {
        let mut bad = config(&workspace);
        bad.output = workspace.join("anders.pmtiles");
        change(&mut bad);
        assert!(
            matches!(build_relief(&bad), Err(PipelineError::Usage(_))),
            "{bad:?}"
        );
    }
}
