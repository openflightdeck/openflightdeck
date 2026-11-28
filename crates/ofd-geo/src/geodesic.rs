//! Kürzeste Verbindung zweier Punkte auf dem WGS84-Ellipsoid (Geodäte).
//!
//! Gerechnet wird mit `geographiclib-rs`, einer Portierung von Karneys
//! GeographicLib. Distanzen sind auf Bruchteile eines Millimeters genau.
//! „Großkreis“ meint in OpenFlightDeck immer diese Geodäte auf dem Ellipsoid,
//! nicht den Großkreis auf einer Kugel; der Unterschied beträgt bis zu 0,5 %.

use std::sync::OnceLock;

use geographiclib_rs::{DirectGeodesic, Geodesic, InverseGeodesic};
use ofd_units::{Distance, TrueCourse};

use crate::{GeoError, LatLon};

/// Das WGS84-Ellipsoid, einmal angelegt.
fn wgs84() -> &'static Geodesic {
    static WGS84: OnceLock<Geodesic> = OnceLock::new();
    WGS84.get_or_init(Geodesic::wgs84)
}

/// Ergebnis der Rechnung von Punkt zu Punkt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeodesicLine {
    /// Länge der kürzesten Verbindung.
    pub distance: Distance,
    /// Rechtweisender Kurs am Startpunkt in Richtung Ziel.
    ///
    /// Fallen beide Punkte zusammen, ist der Kurs ohne Bedeutung.
    pub initial_course: TrueCourse,
    /// Rechtweisender Kurs bei Ankunft am Ziel. Er weicht vom Anfangskurs ab,
    /// weil die Meridiane zusammenlaufen.
    pub final_course: TrueCourse,
}

/// Distanz und Kurse von `from` nach `to`.
pub fn inverse(from: LatLon, to: LatLon) -> Result<GeodesicLine, GeoError> {
    let (s12, azi1, azi2, _a12): (f64, f64, f64, f64) =
        wgs84().inverse(from.lat(), from.lon(), to.lat(), to.lon());
    Ok(GeodesicLine {
        distance: Distance::from_m(s12)?,
        initial_course: TrueCourse::from_degrees(azi1)?,
        final_course: TrueCourse::from_degrees(azi2)?,
    })
}

/// Distanz von `from` nach `to`.
pub fn distance(from: LatLon, to: LatLon) -> Result<Distance, GeoError> {
    Ok(inverse(from, to)?.distance)
}

/// Rechtweisende Peilung von `from` nach `to`.
pub fn bearing(from: LatLon, to: LatLon) -> Result<TrueCourse, GeoError> {
    Ok(inverse(from, to)?.initial_course)
}

/// Punkt, den man von `from` aus mit dem Anfangskurs `course` nach der Strecke
/// `distance` erreicht.
pub fn direct(from: LatLon, course: TrueCourse, distance: Distance) -> Result<LatLon, GeoError> {
    let (lat, lon): (f64, f64) =
        wgs84().direct(from.lat(), from.lon(), course.as_degrees(), distance.as_m());
    LatLon::new(lat, normalize_lon(lon))
}

/// Bringt eine Länge in den Bereich −180 bis 180 Grad.
fn normalize_lon(lon: f64) -> f64 {
    if (-180.0..=180.0).contains(&lon) {
        lon
    } else {
        let wrapped = (lon + 180.0).rem_euclid(360.0) - 180.0;
        // rem_euclid liefert für +180 den Wert −180; beide meinen denselben Meridian.
        wrapped.clamp(-180.0, 180.0)
    }
}
