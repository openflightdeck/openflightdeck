//! Luftraum als Körper: seitliche Grenze plus Unter- und Obergrenze.
//!
//! Klasse, Name, Quelle und Gültigkeit gehören nicht hierher, sondern in das
//! Datenmodell von `ofd-navdata`.

use ofd_units::AltitudeAmsl;

use crate::{GeoError, LatLon, Ring, VerticalBounds, VerticalDatum};

/// Ein Luftraum als Körper.
#[derive(Debug, Clone, PartialEq)]
pub struct AirspaceVolume {
    boundary: Ring,
    vertical: VerticalBounds,
}

impl AirspaceVolume {
    /// Luftraum aus seitlicher Grenze und Höhengrenzen.
    #[must_use]
    pub fn new(boundary: Ring, vertical: VerticalBounds) -> Self {
        Self { boundary, vertical }
    }

    /// Seitliche Grenze.
    #[must_use]
    pub fn boundary(&self) -> &Ring {
        &self.boundary
    }

    /// Höhengrenzen wie veröffentlicht.
    #[must_use]
    pub fn vertical(&self) -> VerticalBounds {
        self.vertical
    }

    /// Ob `position` seitlich innerhalb des Luftraums liegt, ohne Rücksicht
    /// auf die Höhe.
    #[must_use]
    pub fn contains_lateral(&self, position: LatLon) -> bool {
        self.boundary.contains(position)
    }

    /// Ob ein Flugzeug an `position` in der Höhe `altitude` im Luftraum ist.
    ///
    /// Seitlich zählt der Rand dazu, in der Höhe zählen beide Grenzen dazu.
    /// `altitude` muss zum QNH in `datum` passen; eine GNSS-Höhe weicht davon
    /// ab, das zu berücksichtigen ist Sache der aufrufenden Schicht.
    ///
    /// Fehler, wenn der Luftraum eine Grenze in ft AGL hat, die Position
    /// seitlich innen liegt und die Geländehöhe in `datum` fehlt.
    pub fn contains(
        &self,
        position: LatLon,
        altitude: AltitudeAmsl,
        datum: &VerticalDatum,
    ) -> Result<bool, GeoError> {
        if !self.boundary.contains(position) {
            return Ok(false);
        }
        self.vertical.contains(altitude, datum)
    }
}
