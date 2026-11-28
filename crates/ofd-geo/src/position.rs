//! Position auf dem WGS84-Ellipsoid.

use std::fmt;

use crate::GeoError;

/// Geografische Position in Grad auf dem WGS84-Ellipsoid.
///
/// Breite −90 bis 90 (Nord positiv), Länge −180 bis 180 (Ost positiv). Werte
/// außerhalb werden abgelehnt und nicht umgerechnet, damit vertauschte Breite
/// und Länge möglichst früh auffallen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    lat: f64,
    lon: f64,
}

impl LatLon {
    /// Position aus Breite und Länge in Grad.
    pub fn new(lat: f64, lon: f64) -> Result<Self, GeoError> {
        let valid = lat.is_finite()
            && lon.is_finite()
            && (-90.0..=90.0).contains(&lat)
            && (-180.0..=180.0).contains(&lon);
        if valid {
            Ok(Self { lat, lon })
        } else {
            Err(GeoError::InvalidCoordinate { lat, lon })
        }
    }

    /// Breite in Grad, Nord positiv.
    #[must_use]
    pub fn lat(self) -> f64 {
        self.lat
    }

    /// Länge in Grad, Ost positiv.
    #[must_use]
    pub fn lon(self) -> f64 {
        self.lon
    }
}

impl fmt::Display for LatLon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ns = if self.lat < 0.0 { 'S' } else { 'N' };
        let ew = if self.lon < 0.0 { 'W' } else { 'E' };
        write!(f, "{:.5}°{ns} {:.5}°{ew}", self.lat.abs(), self.lon.abs())
    }
}
