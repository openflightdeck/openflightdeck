//! Nachweise für NAV-010 (Geländehöhe) in `docs/parity.md`: Umrechnung von
//! GeoTIFF-Kacheln in die Geländedatei. Die Kacheln hier sind erfunden und
//! werden im Test geschrieben.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::Command;

use ofd_geo::LatLon;
use ofd_navdata::{CalendarDate, TerrainStore};
use ofd_pipeline::PipelineError;
use ofd_pipeline::terrain::{SEA_LIST, TerrainConfig, TerrainReport, build_terrain, tile_name};
use tiff::encoder::{TiffEncoder, colortype};
use tiff::tags::Tag;

/// Bildpunkte je Grad in den erfundenen Kacheln: 8, also alle 450 Bogensekunden.
const PIXELS: usize = 8;
/// Zellgröße der Geländedatei im Test: 900 Bogensekunden, 4 Zellen je Grad.
/// Auf jede Zelle kommen damit 2 mal 2 Bildpunkte im Inneren und weitere auf
/// dem Rand.
const CELL: u16 = 900;

fn workspace(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(path.join("kacheln")).unwrap();
    path
}

/// Wie die Lage der Bildpunkte in der Datei steht.
#[derive(Clone, Copy)]
enum Georeference {
    /// Der Passpunkt ist die Ecke des ersten Bildpunkts (Standard im GeoTIFF).
    Corner,
    /// Der Passpunkt ist die Mitte des ersten Bildpunkts, mit dem Schlüssel
    /// „PixelIsPoint“. So liefert Copernicus seine Kacheln.
    Centre,
}

/// Schreibt eine Kachel im Raster des Copernicus-Höhenmodells: Die Mitte des
/// ersten Bildpunkts liegt genau auf der Nordwestecke des Gradfelds, die
/// Zeilen laufen nach Süden, die Spalten nach Osten. `height(row, col)`
/// liefert die Höhe eines Bildpunkts.
fn write_tile(directory: &Path, lat: i16, lon: i16, height: impl Fn(usize, usize) -> f32) {
    write_tile_as(directory, lat, lon, Georeference::Corner, height);
}

fn write_tile_as(
    directory: &Path,
    lat: i16,
    lon: i16,
    georeference: Georeference,
    height: impl Fn(usize, usize) -> f32,
) {
    let step = 1.0 / PIXELS as f64;
    let data: Vec<f32> = (0..PIXELS)
        .flat_map(|row| (0..PIXELS).map(move |col| (row, col)))
        .map(|(row, col)| height(row, col))
        .collect();
    let path = directory.join(format!("{}.tif", tile_name(lat, lon)));
    let mut encoder = TiffEncoder::new(File::create(path).unwrap()).unwrap();
    let mut image = encoder
        .new_image::<colortype::Gray32Float>(PIXELS as u32, PIXELS as u32)
        .unwrap();
    // Die Mitte des ersten Bildpunkts liegt auf der Nordwestecke des
    // Gradfelds; als Ecke angegeben ist das einen halben Schritt nordwestlich.
    let shift = match georeference {
        Georeference::Corner => step / 2.0,
        Georeference::Centre => 0.0,
    };
    let corner_lon = f64::from(lon) - shift;
    let corner_lat = f64::from(lat) + 1.0 + shift;
    if matches!(georeference, Georeference::Centre) {
        // Kopf (Version 1.1.0, zwei Schlüssel), Modelltyp geografisch,
        // Rasterart „PixelIsPoint“.
        let keys: [u16; 12] = [1, 1, 0, 2, 1024, 0, 1, 2, 1025, 0, 1, 2];
        image
            .encoder()
            .write_tag(Tag::GeoKeyDirectoryTag, &keys[..])
            .unwrap();
    }
    image
        .encoder()
        .write_tag(Tag::ModelPixelScaleTag, &[step, step, 0.0][..])
        .unwrap();
    image
        .encoder()
        .write_tag(
            Tag::ModelTiepointTag,
            &[0.0, 0.0, 0.0, corner_lon, corner_lat, 0.0][..],
        )
        .unwrap();
    image.write_data(&data).unwrap();
}

fn config(workspace: &Path, south: i16, west: i16, rows: u16, cols: u16) -> TerrainConfig {
    TerrainConfig {
        input_dir: workspace.join("kacheln"),
        south,
        west,
        rows,
        cols,
        cell_arcsec: CELL,
        source: "Erfundenes Höhenmodell".to_owned(),
        as_of: CalendarDate::parse("2026-11-29").unwrap(),
        output: workspace.join("gelaende.ofdterr"),
    }
}

fn meters(store: &TerrainStore, lat: f64, lon: f64) -> Option<f64> {
    store
        .elevation_at(LatLon::new(lat, lon).unwrap())
        .unwrap()
        .map(|altitude| (altitude.as_m() * 1000.0).round() / 1000.0)
}

/// NAV-010: Jede Zelle bekommt die höchste Höhe der Bildpunkte in ihr und auf
/// ihrem Rand, aufgerundet auf ganze Meter.
#[test]
fn nav_010_cell_takes_the_highest_pixel_rounded_up() {
    let workspace = workspace("nav-010-umrechnung");
    // Höhe = 100 + 10·Zeile + Spalte, dazu ein einzelner Gipfel und eine Senke.
    write_tile(&workspace.join("kacheln"), 50, 9, |row, col| {
        match (row, col) {
            (5, 5) => 987.2,
            (2, 6) => -12.7,
            _ => 100.0 + 10.0 * row as f32 + col as f32,
        }
    });
    let config = config(&workspace, 50, 9, 1, 1);
    let report = build_terrain(&config).unwrap();
    assert_eq!(
        report,
        TerrainReport {
            tiles_with_heights: 1,
            sea_tiles: 0,
            lowest_m: 122,
            highest_m: 988,
        }
    );

    let store = TerrainStore::open(&config.output).unwrap();
    assert_eq!(store.source(), "Erfundenes Höhenmodell");
    assert_eq!(store.cell_arcsec(), CELL);

    // Zeile 0 der Kachel liegt auf 51° (Nordrand), Zeile 7 auf 50,125°.
    // Die nördlichste Zelle (50,75° bis 51°) umfasst die Zeilen 0, 1 und 2,
    // die westlichste (9° bis 9,25°) die Spalten 0, 1 und 2.
    // Höchster Wert darin: Zeile 2, Spalte 2 = 122.
    assert_eq!(meters(&store, 50.9, 9.1), Some(122.0));
    // Südlichste Zelle (50° bis 50,25°): Zeilen 6 und 7; der Bildpunkt auf 50°
    // liegt in der Nachbarkachel. Östlichste Zelle: Spalten 6 und 7.
    assert_eq!(meters(&store, 50.1, 9.9), Some(177.0));
    assert_eq!(meters(&store, 50.1, 9.1), Some(172.0));
    // Der Gipfel (Zeile 5 = 50,375°, Spalte 5 = 9,625°) bestimmt seine Zelle,
    // aufgerundet von 987,2 auf 988.
    assert_eq!(meters(&store, 50.3, 9.6), Some(988.0));
    // Die Senke (Zeile 2 = 50,75°, Spalte 6 = 9,75°) liegt genau auf einer
    // Zellgrenze und drückt keine der Zellen daneben: Dort zählt der höchste Wert.
    assert_eq!(meters(&store, 50.8, 9.8), Some(127.0));
    assert_eq!(meters(&store, 50.7, 9.7), Some(146.0));
}

/// NAV-010: Die Lage der Bildpunkte kommt aus der Georeferenz der Datei. Ob
/// der Passpunkt die Ecke oder, wie bei Copernicus, die Mitte eines
/// Bildpunkts bezeichnet, ändert nichts am Ergebnis, solange die Datei es
/// richtig angibt.
#[test]
fn nav_010_pixel_is_point_and_pixel_is_area_give_the_same_cells() {
    let pattern = |row: usize, col: usize| 100.0 + ((row * 37 + col * 91) % 53) as f32;
    let mut results = Vec::new();
    for (name, georeference) in [
        ("ecke", Georeference::Corner),
        ("mitte", Georeference::Centre),
    ] {
        let workspace = workspace(&format!("nav-010-georeferenz-{name}"));
        write_tile_as(&workspace.join("kacheln"), 50, 9, georeference, pattern);
        let config = config(&workspace, 50, 9, 1, 1);
        build_terrain(&config).unwrap();
        let store = TerrainStore::open(&config.output).unwrap();
        let cells: Vec<Option<f64>> = (0..4)
            .flat_map(|row| (0..4).map(move |col| (row, col)))
            .map(|(row, col)| {
                meters(
                    &store,
                    50.125 + 0.25 * f64::from(row),
                    9.125 + 0.25 * f64::from(col),
                )
            })
            .collect();
        results.push(cells);
    }
    assert_eq!(results[0], results[1]);
    // Die nordwestliche Zelle umfasst die Zeilen und Spalten 0 bis 2.
    let expected = (0..3)
        .flat_map(|row| (0..3).map(move |col| pattern(row, col)))
        .fold(f32::MIN, f32::max);
    assert_eq!(results[0][12], Some(f64::from(expected)));
}

/// NAV-010: Ein Bildpunkt genau auf der Grenze zweier Gradfelder zählt für
/// beide. Der Nordrand einer Kachel hebt so auch die südlichste Zelle der
/// Kachel darüber.
#[test]
fn nav_010_pixels_on_tile_borders_count_for_both_tiles() {
    let workspace = workspace("nav-010-grenze");
    let tiles = workspace.join("kacheln");
    // Untere Kachel: überall 50 m, nur am Nordrand (Zeile 0 = 51°) 400 m.
    write_tile(&tiles, 50, 9, |row, _| if row == 0 { 400.0 } else { 50.0 });
    // Obere Kachel: überall 60 m.
    write_tile(&tiles, 51, 9, |_, _| 60.0);
    // Östliche Kachel: überall 70 m, nur am Westrand (Spalte 0 = 10°) 300 m.
    write_tile(&tiles, 50, 10, |_, col| if col == 0 { 300.0 } else { 70.0 });
    write_tile(&tiles, 51, 10, |_, _| 80.0);

    let config = config(&workspace, 50, 9, 2, 2);
    let report = build_terrain(&config).unwrap();
    assert_eq!(report.tiles_with_heights, 4);
    let store = TerrainStore::open(&config.output).unwrap();

    // Südlichste Zellen der oberen Kachel sehen den 400-m-Rand der unteren.
    assert_eq!(meters(&store, 51.1, 9.5), Some(400.0));
    assert_eq!(meters(&store, 51.4, 9.5), Some(60.0));
    assert_eq!(meters(&store, 50.9, 9.5), Some(400.0));
    assert_eq!(meters(&store, 50.6, 9.5), Some(50.0));
    // Östlichste Zellen der westlichen Kachel sehen den 300-m-Rand der östlichen.
    assert_eq!(meters(&store, 50.5, 9.9), Some(300.0));
    assert_eq!(meters(&store, 50.5, 9.6), Some(50.0));
    assert_eq!(meters(&store, 50.5, 10.1), Some(300.0));
    assert_eq!(meters(&store, 50.5, 10.4), Some(70.0));
}

/// NAV-010: Eine fehlende Kachel ist nur dann Meer, wenn sie in `meer.txt`
/// steht. Sonst bricht die Umrechnung ab, statt 0 m einzutragen.
#[test]
fn nav_010_missing_tile_is_sea_only_when_listed() {
    let workspace = workspace("nav-010-meer");
    let tiles = workspace.join("kacheln");
    write_tile(&tiles, 54, 8, |_, _| 3.0);
    let config = config(&workspace, 54, 7, 1, 2);

    let error = build_terrain(&config).unwrap_err();
    assert!(
        matches!(&error, PipelineError::Io { path, detail }
            if path.ends_with(format!("{}.tif", tile_name(54, 7))) && detail.contains(SEA_LIST)),
        "{error}"
    );
    assert!(!config.output.exists());

    fs::write(tiles.join(SEA_LIST), format!("{}\n", tile_name(54, 7))).unwrap();
    let report = build_terrain(&config).unwrap();
    assert_eq!(report.sea_tiles, 1);
    assert_eq!(report.tiles_with_heights, 1);
    assert_eq!(report.lowest_m, 0);
    let store = TerrainStore::open(&config.output).unwrap();
    assert_eq!(meters(&store, 54.5, 7.5), Some(0.0));
    assert_eq!(meters(&store, 54.5, 8.5), Some(3.0));

    // Eine vorhandene Geländedatei wird nicht überschrieben.
    assert_eq!(
        build_terrain(&config),
        Err(PipelineError::OutputExists {
            path: config.output.clone()
        })
    );
}

/// NAV-010: Unbrauchbare Kacheln brechen die Umrechnung ab: Bildpunkte ohne
/// Angabe dürfen keine Zelle leer lassen, und eine Datei ohne Georeferenz
/// wird nicht nach Gutdünken eingeordnet.
#[test]
fn nav_010_unusable_tiles_stop_the_conversion() {
    // Eine ganze Zelle ohne gültigen Bildpunkt.
    let workspace_a = workspace("nav-010-luecke");
    write_tile(&workspace_a.join("kacheln"), 50, 9, |row, col| {
        if (3..=5).contains(&row) && (3..=5).contains(&col) {
            f32::NAN
        } else {
            10.0
        }
    });
    let config_a = config(&workspace_a, 50, 9, 1, 1);
    // Zeilen 3 bis 5 und Spalten 3 bis 5 lassen keine Zelle ganz leer: Jede
    // Zelle hat noch Bildpunkte auf ihrem Rand.
    assert!(build_terrain(&config_a).is_ok());

    let workspace_b = workspace("nav-010-leer");
    write_tile(&workspace_b.join("kacheln"), 50, 9, |row, col| {
        if (2..=6).contains(&row) && (2..=6).contains(&col) {
            -32767.0
        } else {
            10.0
        }
    });
    let config_b = config(&workspace_b, 50, 9, 1, 1);
    let error = build_terrain(&config_b).unwrap_err();
    assert!(
        error.to_string().contains("ohne einen einzigen Bildpunkt"),
        "{error}"
    );
    assert!(!config_b.output.exists());

    // Kein TIFF.
    let workspace_c = workspace("nav-010-kein-tiff");
    fs::write(
        workspace_c
            .join("kacheln")
            .join(format!("{}.tif", tile_name(50, 9))),
        "kein Bild",
    )
    .unwrap();
    assert!(matches!(
        build_terrain(&config(&workspace_c, 50, 9, 1, 1)),
        Err(PipelineError::Io { .. })
    ));

    // TIFF ohne Georeferenz.
    let workspace_d = workspace("nav-010-ohne-georeferenz");
    let path = workspace_d
        .join("kacheln")
        .join(format!("{}.tif", tile_name(50, 9)));
    let mut encoder = TiffEncoder::new(File::create(path).unwrap()).unwrap();
    encoder
        .write_image::<colortype::Gray32Float>(2, 2, &[1.0, 2.0, 3.0, 4.0])
        .unwrap();
    let error = build_terrain(&config(&workspace_d, 50, 9, 1, 1)).unwrap_err();
    assert!(error.to_string().contains("Georeferenz"), "{error}");
}

/// NAV-010: Dateinamen der Kacheln, auch auf der Süd- und Westhalbkugel.
#[test]
fn nav_010_tile_names() {
    assert_eq!(
        tile_name(52, 13),
        "Copernicus_DSM_COG_10_N52_00_E013_00_DEM"
    );
    assert_eq!(tile_name(47, 5), "Copernicus_DSM_COG_10_N47_00_E005_00_DEM");
    assert_eq!(
        tile_name(-34, -71),
        "Copernicus_DSM_COG_10_S34_00_W071_00_DEM"
    );
    assert_eq!(tile_name(0, 0), "Copernicus_DSM_COG_10_N00_00_E000_00_DEM");
}

/// NAV-010: Das Programm rechnet die Kacheln um.
#[test]
fn nav_010_command_line() {
    let workspace = workspace("nav-010-programm");
    write_tile(&workspace.join("kacheln"), 50, 9, |row, col| {
        200.0 + (row * 8 + col) as f32
    });
    let out = workspace.join("gelaende.ofdterr");
    let run = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_ofd-pipeline"))
            .arg("terrain")
            .args(["--input", workspace.join("kacheln").to_str().unwrap()])
            .args(["--south", "50", "--west", "9", "--rows", "1", "--cols", "1"])
            .args([
                "--source",
                "Erfundenes Höhenmodell",
                "--as-of",
                "2026-11-29",
            ])
            .args(["--out", out.to_str().unwrap()])
            .args(extra)
            .output()
            .unwrap()
    };
    let wrong = run(&["--cell", "sieben"]);
    assert_eq!(wrong.status.code(), Some(1));
    let unfit = run(&["--cell", "7"]);
    assert_eq!(unfit.status.code(), Some(1));
    assert!(!out.exists());

    let good = run(&["--cell", "900"]);
    let stdout = String::from_utf8_lossy(&good.stdout);
    assert_eq!(
        good.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&good.stderr)
    );
    assert!(
        stdout.contains("1 Gradfelder mit Höhen, 0 als Meer"),
        "{stdout}"
    );
    assert!(stdout.contains("bis 263 m"), "{stdout}");
    let store = TerrainStore::open(&out).unwrap();
    assert_eq!(meters(&store, 50.1, 9.9), Some(263.0));

    let again = run(&["--cell", "900"]);
    assert_eq!(again.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&again.stderr).contains("existiert bereits"));
}
