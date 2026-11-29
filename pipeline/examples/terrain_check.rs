//! Prüft eine Geländedatei gegen bekannte Höhen: einige Gipfel und, wenn ein
//! openAIP-Export angegeben ist, die Platzhöhen aller Flugplätze darin.
//!
//! Aufruf:
//!
//! ```text
//! cargo run --release -p ofd-pipeline --example terrain_check -- <gelaende.ofdterr> [<de_apt.json>]
//! ```
//!
//! Die Dateien liegen außerhalb des Repositorys.

// Ein Werkzeug für die Konsole.
#![allow(clippy::print_stdout)]

use std::error::Error;
use std::path::Path;
use std::time::Instant;

use ofd_geo::LatLon;
use ofd_navdata::{CalendarDate, TerrainStore, openaip};

/// Gipfel mit ungefährer Lage und veröffentlichter Höhe in Metern. Die Lage
/// dient nur dazu, die Umgebung abzusuchen.
const SUMMITS: [(&str, f64, f64, f64); 9] = [
    ("Zugspitze", 47.4211, 10.9853, 2962.0),
    ("Watzmann", 47.5544, 12.9219, 2713.0),
    ("Großglockner", 47.0742, 12.6947, 3798.0),
    ("Feldberg im Schwarzwald", 47.8742, 8.0044, 1493.0),
    ("Großer Arber", 49.1125, 13.1361, 1456.0),
    ("Fichtelberg", 50.4294, 12.9542, 1215.0),
    ("Brocken", 51.7991, 10.6156, 1141.0),
    ("Wasserkuppe", 50.4983, 9.9378, 950.0),
    ("Kahler Asten", 51.1803, 8.4892, 842.0),
];

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let terrain_file = args
        .next()
        .ok_or("Aufruf: terrain_check <gelaende.ofdterr> [<de_apt.json>]")?;
    let store = TerrainStore::open(Path::new(&terrain_file))?;
    println!(
        "Quelle: {}, Datenstand {}, Zellen von {} Bogensekunden",
        store.source(),
        store.as_of(),
        store.cell_arcsec()
    );

    println!("\n== Gipfel: höchste Zelle im Umkreis von rund 500 m");
    for (name, lat, lon, published) in SUMMITS {
        let mut highest: Option<f64> = None;
        for dy in -5..=5 {
            for dx in -8..=8 {
                let position =
                    LatLon::new(lat + f64::from(dy) / 1200.0, lon + f64::from(dx) / 1200.0)?;
                if let Some(elevation) = store.elevation_at(position)? {
                    highest = Some(highest.map_or(elevation.as_m(), |h| h.max(elevation.as_m())));
                }
            }
        }
        match highest {
            Some(found) => println!(
                "  {name}: Geländedatei {found:.0} m, veröffentlicht {published:.0} m, Unterschied {:+.0} m",
                found - published
            ),
            None => println!("  {name}: keine Angabe"),
        }
    }

    if let Some(airports_file) = args.next() {
        // Der Datenstand spielt für den Vergleich keine Rolle.
        let as_of = CalendarDate::new(2000, 1, 1)?;
        let airports = openaip::airports(&std::fs::read_to_string(airports_file)?, as_of)?.records;
        let started = Instant::now();
        let mut differences = Vec::new();
        let mut without = 0;
        for airport in &airports {
            let (Some(published), Some(terrain)) =
                (airport.elevation, store.elevation_at(airport.position)?)
            else {
                without += 1;
                continue;
            };
            differences.push((terrain.as_m() - published.as_m(), airport.name.as_str()));
        }
        let elapsed = started.elapsed();
        differences.sort_by(|a, b| a.0.total_cmp(&b.0));
        let at = |fraction: f64| {
            let index = ((differences.len().saturating_sub(1)) as f64 * fraction).round() as usize;
            differences.get(index).map_or(0.0, |d| d.0)
        };
        println!("\n== Flugplätze: Geländedatei minus Platzhöhe aus openAIP");
        println!(
            "  {} verglichen, {without} ohne Angabe; {} Abfragen in {elapsed:.1?}",
            differences.len(),
            airports.len()
        );
        println!(
            "  Mitte {:+.1} m; die mittleren 90 % zwischen {:+.1} m und {:+.1} m; Grenzen {:+.1} m und {:+.1} m",
            at(0.5),
            at(0.05),
            at(0.95),
            at(0.0),
            at(1.0)
        );
        let below = differences.iter().filter(|d| d.0 < -10.0).count();
        println!("  Gelände mehr als 10 m unter der Platzhöhe: {below}");
        for (difference, name) in differences.iter().take(5) {
            println!("    {difference:+.0} m  {name}");
        }
        println!("  Gelände am weitesten über der Platzhöhe:");
        for (difference, name) in differences.iter().rev().take(5) {
            println!("    {difference:+.0} m  {name}");
        }
    }
    Ok(())
}
