//! Luftfahrtlayer für die Karte (NAV-008).
//!
//! Aus einem Bestand entstehen Dateien mit einem GeoJSON-Objekt je Zeile, je
//! Objektart eine Datei. Ein Kachelwerkzeug (tippecanoe, siehe
//! `pipeline/karte/luftfahrtlayer.sh`) macht daraus die Vektorkacheln.
//!
//! # Festlegungen
//!
//! - **Luftraumflächen folgen der gerechneten Grenze.** Geschrieben werden
//!   die Ecken der zerlegten Grenze aus `ofd-geo`, nicht die rohen Ecken der
//!   Quelle. Was auf der Karte zu sehen ist, ist damit dieselbe Linie, gegen
//!   die der Kern rechnet.
//! - **Jedes Objekt trägt Kennung, Quelle und Datenstand** (`id`, `source`,
//!   `as_of`), damit die Karte bei „Was ist hier“ die Herkunft zeigen kann.
//! - **Höhen stehen doppelt drin:** als Text wie veröffentlicht (`lower`,
//!   `upper`) und als Bezug plus Zahl in Fuß (`lower_ref`, `lower_ft`), damit
//!   ein Kartenstil danach filtern kann.
//! - **Ab welcher Zoomstufe** ein Objekt erscheint, steht als Hinweis für
//!   tippecanoe im Objekt. Das ist eine erste Setzung; die Symbolik-Spezifikation
//!   legt sie später fest.

use std::fmt::Write as _;
use std::path::Path;

use ofd_geo::{LatLon, VerticalLimit};
use ofd_navdata::{
    Airport, AirportKind, Airspace, AirspaceKind, NavData, Navaid, Obstacle, Origin, ReportingPoint,
};
use serde_json::{Value, json};

use crate::{PipelineError, io_error};

/// Name des Layers und der Datei für Lufträume.
pub const AIRSPACES: &str = "airspaces";
/// Name des Layers und der Datei für Flugplätze.
pub const AIRPORTS: &str = "airports";
/// Name des Layers und der Datei für Funknavigationsanlagen.
pub const NAVAIDS: &str = "navaids";
/// Name des Layers und der Datei für Hindernisse.
pub const OBSTACLES: &str = "obstacles";
/// Name des Layers und der Datei für Meldepunkte.
pub const REPORTING_POINTS: &str = "reporting_points";

/// Alle Layer in der Reihenfolge, in der sie geschrieben werden.
pub const LAYER_NAMES: [&str; 5] = [AIRSPACES, AIRPORTS, NAVAIDS, OBSTACLES, REPORTING_POINTS];

/// Dateiendung der Layer-Dateien: ein GeoJSON-Objekt je Zeile.
pub const LAYER_EXTENSION: &str = "geojsonl";

/// Schreibt die Layer-Dateien für `data` in den neuen Ordner `directory`.
/// Fehler, wenn es den Ordner schon gibt.
pub fn write_layers(data: &NavData, directory: &Path) -> Result<(), PipelineError> {
    if directory.exists() {
        return Err(PipelineError::OutputExists {
            path: directory.to_owned(),
        });
    }
    std::fs::create_dir_all(directory).map_err(|err| io_error(directory, &err))?;
    let layers: [(&str, String); 5] = [
        (AIRSPACES, lines(&data.airspaces, airspace_feature)),
        (AIRPORTS, lines(&data.airports, airport_feature)),
        (NAVAIDS, lines(&data.navaids, navaid_feature)),
        (OBSTACLES, lines(&data.obstacles, obstacle_feature)),
        (
            REPORTING_POINTS,
            lines(&data.reporting_points, reporting_point_feature),
        ),
    ];
    for (name, text) in layers {
        let path = directory.join(format!("{name}.{LAYER_EXTENSION}"));
        std::fs::write(&path, text).map_err(|err| io_error(&path, &err))?;
    }
    Ok(())
}

fn lines<T>(records: &[T], feature: fn(&T) -> Value) -> String {
    let mut text = String::new();
    for record in records {
        // In einen String zu schreiben kann nicht fehlschlagen.
        let _ = writeln!(text, "{}", feature(record));
    }
    text
}

/// GeoJSON nennt die Länge zuerst.
fn coordinate(position: LatLon) -> Value {
    json!([position.lon(), position.lat()])
}

fn point(position: LatLon) -> Value {
    json!({ "type": "Point", "coordinates": coordinate(position) })
}

fn feature(geometry: Value, min_zoom: u8, origin: &Origin, mut properties: Value) -> Value {
    if let Some(map) = properties.as_object_mut() {
        map.insert("id".to_owned(), json!(origin.record_id));
        map.insert("source".to_owned(), json!(origin.source.code()));
        map.insert("as_of".to_owned(), json!(origin.as_of.to_string()));
    }
    json!({
        "type": "Feature",
        "tippecanoe": { "minzoom": min_zoom },
        "geometry": geometry,
        "properties": properties,
    })
}

/// Bezug und Höhe in Fuß einer Grenze. Flugflächen stehen als Druckhöhe.
fn limit_parts(limit: VerticalLimit) -> (&'static str, Option<f64>) {
    match limit {
        VerticalLimit::Ground => ("gnd", None),
        VerticalLimit::Unlimited => ("unl", None),
        VerticalLimit::Agl(height) => ("agl", Some(height.as_ft())),
        VerticalLimit::Amsl(altitude) => ("amsl", Some(altitude.as_ft())),
        VerticalLimit::FlightLevel(level) => ("fl", Some(level.as_pressure_altitude_ft())),
    }
}

/// Ein Luftraum als geschlossene Fläche.
#[must_use]
pub fn airspace_feature(airspace: &Airspace) -> Value {
    let vertices = airspace.shape.volume().boundary().vertices();
    let mut ring: Vec<Value> = vertices.iter().map(|v| coordinate(*v)).collect();
    if let Some(first) = vertices.first() {
        ring.push(coordinate(*first));
    }
    let vertical = airspace.shape.vertical();
    let (lower_ref, lower_ft) = limit_parts(vertical.lower());
    let (upper_ref, upper_ft) = limit_parts(vertical.upper());
    // Großräumige Gebiete schon in der Übersicht, kleine Sektoren erst später.
    let min_zoom = match airspace.kind {
        AirspaceKind::Fir | AirspaceKind::Uir | AirspaceKind::FisSector => 3,
        AirspaceKind::GlidingSector | AirspaceKind::SportingActivity => 7,
        _ => 5,
    };
    feature(
        json!({ "type": "Polygon", "coordinates": [ring] }),
        min_zoom,
        &airspace.origin,
        json!({
            "name": airspace.name,
            "class": airspace.class.code(),
            "kind": airspace.kind.code(),
            "lower": vertical.lower().to_string(),
            "lower_ref": lower_ref,
            "lower_ft": lower_ft,
            "upper": vertical.upper().to_string(),
            "upper_ref": upper_ref,
            "upper_ft": upper_ft,
            "by_notam": airspace.activation.by_notam,
            "on_request": airspace.activation.on_request,
            "on_demand": airspace.activation.on_demand,
            "active_from": airspace.active_from.map(|time| time.to_string()),
            "active_until": airspace.active_until.map(|time| time.to_string()),
        }),
    )
}

/// Ein Flugplatz als Punkt, mit der längsten Piste für das Symbol.
#[must_use]
pub fn airport_feature(airport: &Airport) -> Value {
    let longest = airport.runways.iter().max_by(|a, b| {
        let length = |runway: &ofd_navdata::Runway| runway.length.map_or(0.0, |l| l.as_m());
        length(a).total_cmp(&length(b))
    });
    let min_zoom = match airport.kind {
        AirportKind::InternationalAirport | AirportKind::Airport | AirportKind::AirfieldIfr => 4,
        AirportKind::HeliportCivil | AirportKind::HeliportMilitary | AirportKind::Closed => 9,
        _ => 6,
    };
    feature(
        point(airport.position),
        min_zoom,
        &airport.origin,
        json!({
            "name": airport.name,
            "icao": airport.icao,
            "kind": airport.kind.code(),
            "elevation_ft": airport.elevation.map(|e| e.as_ft().round()),
            "ppr": airport.ppr,
            "private": airport.private_use,
            "runway_heading": longest
                .and_then(|runway| runway.true_heading)
                .map(|heading| heading.as_degrees()),
            "runway_length_m": longest
                .and_then(|runway| runway.length)
                .map(|length| length.as_m()),
            "runway_surface": longest.map(|runway| runway.surface.code()),
        }),
    )
}

/// Eine Funknavigationsanlage als Punkt.
#[must_use]
pub fn navaid_feature(navaid: &Navaid) -> Value {
    feature(
        point(navaid.position),
        6,
        &navaid.origin,
        json!({
            "ident": navaid.identifier,
            "name": navaid.name,
            "kind": navaid.kind.code(),
            "khz": navaid.frequency.map(|frequency| frequency.as_khz()),
            "channel": navaid.channel,
        }),
    )
}

/// Ein Hindernis als Punkt. Fehlt die Höhe in der Quelle, fehlen `height_ft`
/// und `top_ft`; der Kartenstil muss das als „Höhe unbekannt“ zeigen.
#[must_use]
pub fn obstacle_feature(obstacle: &Obstacle) -> Value {
    feature(
        point(obstacle.position),
        9,
        &obstacle.origin,
        json!({
            "name": obstacle.name,
            "kind": obstacle.kind.code(),
            "base_ft": obstacle.base_elevation.as_ft().round(),
            "height_ft": obstacle.height.map(|height| height.as_ft().round()),
            "top_ft": obstacle.top().map(|top| top.as_ft().round()),
        }),
    )
}

/// Ein Meldepunkt als Punkt.
#[must_use]
pub fn reporting_point_feature(point_record: &ReportingPoint) -> Value {
    feature(
        point(point_record.position),
        8,
        &point_record.origin,
        json!({
            "name": point_record.name,
            "compulsory": point_record.compulsory,
        }),
    )
}
