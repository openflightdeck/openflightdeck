//! Prüft einen openAIP-Export gegen den Import und die Datenprüfungen und
//! misst die Abfrage „Was ist hier“.
//!
//! Aufruf:
//!
//! ```text
//! cargo run --release -p ofd-navdata --example openaip_check -- <ordner> <kürzel> <JJJJ-MM-TT> [<breite> <länge>]
//! ```
//!
//! `<ordner>` enthält die JSON-Dateien des Exports, z.B. `de_asp.json`,
//! `de_apt.json`, `de_nav.json`, `de_obs.json` und `de_rpp.json` für das
//! Kürzel `de`. Das Datum ist der Tag, an dem die Dateien geholt wurden.
//! Mit Breite und Länge (Grad, z.B. `52.2 13.16`) listet das Werkzeug
//! zusätzlich die Lufträume an diesem Punkt und die Flugplätze im Umkreis von
//! 10 NM.
//! Die Dateien gehören nicht ins Repository.

// Ein Werkzeug für die Konsole.
#![allow(clippy::print_stdout)]

use std::collections::BTreeMap;
use std::error::Error;
use std::path::Path;
use std::time::Instant;

use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, CheckLimits, Import, Issue, NavData, NavStore, Severity, check, is_publishable,
    openaip,
};
use ofd_units::Distance;

/// So viele Beispiele werden je Art von Mangel ausgegeben.
const EXAMPLES: usize = 4;

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(directory), Some(prefix), Some(date)) = (args.next(), args.next(), args.next())
    else {
        return Err("Aufruf: openaip_check <ordner> <kürzel> <JJJJ-MM-TT>".into());
    };
    let directory = Path::new(&directory);
    let as_of = CalendarDate::parse(&date)?;
    let read =
        |kind: &str| std::fs::read_to_string(directory.join(format!("{prefix}_{kind}.json")));

    let mut issues = Vec::new();
    let data = NavData {
        airspaces: take(
            "Lufträume",
            openaip::airspaces(&read("asp")?, as_of)?,
            &mut issues,
        ),
        airports: take(
            "Flugplätze",
            openaip::airports(&read("apt")?, as_of)?,
            &mut issues,
        ),
        navaids: take(
            "Navaids",
            openaip::navaids(&read("nav")?, as_of)?,
            &mut issues,
        ),
        obstacles: take(
            "Hindernisse",
            openaip::obstacles(&read("obs")?, as_of)?,
            &mut issues,
        ),
        reporting_points: take(
            "Meldepunkte",
            openaip::reporting_points(&read("rpp")?, as_of)?,
            &mut issues,
        ),
    };

    println!("\n== Mängel aus dem Import");
    summarize(&issues);

    let checked = check(&data, &CheckLimits::default());
    println!("\n== Mängel aus der Prüfung des Bestands");
    summarize(&checked);
    issues.extend(checked);
    println!(
        "\nVeröffentlichung: {}",
        if is_publishable(&issues) {
            "möglich"
        } else {
            "gestoppt"
        }
    );

    let obstacles_without_height = data.obstacles.iter().filter(|o| o.height.is_none()).count();
    println!(
        "Hindernisse ohne Höhenangabe: {obstacles_without_height} von {}",
        data.obstacles.len()
    );
    let limited = data
        .airspaces
        .iter()
        .filter(|a| a.active_from.is_some() || a.active_until.is_some())
        .count();
    println!(
        "Befristete Lufträume: {limited} von {}",
        data.airspaces.len()
    );

    measure(&data)?;

    if let (Some(lat), Some(lon)) = (args.next(), args.next()) {
        what_is_here(&data, LatLon::new(lat.parse()?, lon.parse()?)?)?;
    }
    Ok(())
}

/// Listet Lufträume am Punkt und Flugplätze im Umkreis, jeweils mit Herkunft.
fn what_is_here(data: &NavData, position: LatLon) -> Result<(), Box<dyn Error>> {
    let store = NavStore::in_memory(data)?;
    println!("\n== Was ist hier: {position}");
    for airspace in store.airspaces_at(position)? {
        println!(
            "  {} | {:?}, Klasse {:?} | {} | {} {} vom {}",
            airspace.name,
            airspace.kind,
            airspace.class,
            airspace.shape.vertical(),
            airspace.origin.source,
            airspace.origin.record_id,
            airspace.origin.as_of
        );
    }
    println!("Flugplätze im Umkreis von 10 NM:");
    for (airport, apart) in store.airports_near(position, Distance::from_nm(10.0)?)? {
        let elevation = airport
            .elevation
            .map_or_else(|| "Höhe unbekannt".to_owned(), |e| e.to_string());
        println!(
            "  {} {} | {:?} | {apart} | {elevation} | {} Pisten, {} Frequenzen | {} vom {}",
            airport.icao.as_deref().unwrap_or("----"),
            airport.name,
            airport.kind,
            airport.runways.len(),
            airport.frequencies.len(),
            airport.origin.source,
            airport.origin.as_of
        );
    }
    Ok(())
}

fn take<T>(what: &str, import: Import<T>, issues: &mut Vec<Issue>) -> Vec<T> {
    let blocking = import
        .issues
        .iter()
        .filter(|issue| issue.severity == Severity::Blocking)
        .count();
    println!(
        "{what}: {} übernommen, {blocking} abgelehnt, {} Hinweise",
        import.records.len(),
        import.issues.len() - blocking
    );
    issues.extend(import.issues);
    import.records
}

fn summarize(issues: &[Issue]) {
    if issues.is_empty() {
        println!("keine");
        return;
    }
    let mut groups: BTreeMap<String, Vec<&Issue>> = BTreeMap::new();
    for issue in issues {
        let key = format!("{:?} / {:?}", issue.severity, issue.kind);
        groups.entry(key).or_default().push(issue);
    }
    for (key, group) in groups {
        println!("{key}: {}", group.len());
        for issue in group.iter().take(EXAMPLES) {
            println!("    {issue}");
        }
    }
}

/// Misst „Was ist hier“ an einem Raster von Punkten über dem Gebiet der
/// Lufträume.
fn measure(data: &NavData) -> Result<(), Box<dyn Error>> {
    let corners = data.airspaces.iter().flat_map(|a| a.shape.corners());
    let (mut south, mut north, mut west, mut east) = (90.0_f64, -90.0_f64, 180.0_f64, -180.0_f64);
    for corner in corners {
        south = south.min(corner.lat());
        north = north.max(corner.lat());
        west = west.min(corner.lon());
        east = east.max(corner.lon());
    }
    if data.airspaces.is_empty() {
        println!("\nKeine Lufträume, keine Messung.");
        return Ok(());
    }

    let started = Instant::now();
    let store = NavStore::in_memory(data)?;
    let written = started.elapsed();
    let started = Instant::now();
    store.preload_airspaces()?;
    let loaded = started.elapsed();

    let steps = 40;
    let mut times = Vec::with_capacity(steps * steps);
    let mut most = 0;
    let mut total = 0;
    for row in 0..steps {
        for column in 0..steps {
            let lat = south + (north - south) * (row as f64 + 0.5) / steps as f64;
            let lon = west + (east - west) * (column as f64 + 0.5) / steps as f64;
            let position = LatLon::new(lat, lon)?;
            let started = Instant::now();
            let found = store.airspaces_at(position)?;
            times.push(started.elapsed());
            most = most.max(found.len());
            total += found.len();
        }
    }
    times.sort();
    let at = |fraction: f64| {
        let index = ((times.len() - 1) as f64 * fraction).round() as usize;
        times.get(index).copied().unwrap_or_default()
    };
    println!("\n== Abfrage „Was ist hier“");
    println!(
        "{} Lufträume; Datenbank geschrieben in {written:.1?}, alle Lufträume aufgebaut in {loaded:.1?}",
        data.airspaces.len()
    );
    println!(
        "{} Abfragen von {south:.1}°N {west:.1}°O bis {north:.1}°N {east:.1}°O: \
         Median {:.1?}, 99 % unter {:.1?}, langsamste {:.1?}",
        times.len(),
        at(0.5),
        at(0.99),
        at(1.0)
    );
    println!(
        "im Mittel {:.1} Lufträume je Punkt, höchstens {most}",
        total as f64 / times.len() as f64
    );
    Ok(())
}
