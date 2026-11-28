//! Unter- und Obergrenzen von Lufträumen.
//!
//! Grenzen stehen in den Daten mit unterschiedlichem Bezug: „GND“, „1000 ft
//! AGL“, „2500 ft AMSL“, „FL100“, „UNL“. Um sie mit der Höhe eines Flugzeugs
//! zu vergleichen, müssen alle auf AMSL gebracht werden. Dafür braucht es das
//! QNH (für Flugflächen) und die Geländehöhe am Ort (für AGL).

use std::fmt;

use ofd_units::{AltitudeAmsl, FlightLevel, HeightAgl, Qnh};

use crate::GeoError;

/// Eine Unter- oder Obergrenze, so wie sie veröffentlicht ist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VerticalLimit {
    /// Erdoberfläche (GND, SFC). Nur als Untergrenze zulässig.
    Ground,
    /// Höhe über Grund.
    Agl(HeightAgl),
    /// Höhe über dem Meer.
    Amsl(AltitudeAmsl),
    /// Flugfläche.
    FlightLevel(FlightLevel),
    /// Unbegrenzt (UNL). Nur als Obergrenze zulässig.
    Unlimited,
}

impl fmt::Display for VerticalLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Ground => write!(f, "GND"),
            Self::Agl(height) => write!(f, "{height}"),
            Self::Amsl(altitude) => write!(f, "{altitude}"),
            Self::FlightLevel(level) => write!(f, "{level}"),
            Self::Unlimited => write!(f, "UNL"),
        }
    }
}

/// Was am Ort der Auswertung bekannt sein muss, um Grenzen auf AMSL zu
/// bringen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalDatum {
    /// Aktuelles QNH. Ohne QNH lassen sich Flugflächen nicht mit Höhen AMSL
    /// vergleichen; einen Standardwert gibt es bewusst nicht.
    pub qnh: Qnh,
    /// Geländehöhe am Ort, wenn bekannt. Nötig für Grenzen in ft AGL.
    pub terrain_elevation: Option<AltitudeAmsl>,
}

/// Grenzen eines Luftraums, an einem Ort auf AMSL gebracht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedBounds {
    /// Untergrenze; `None` heißt ab der Erdoberfläche.
    pub lower: Option<AltitudeAmsl>,
    /// Obergrenze; `None` heißt unbegrenzt.
    pub upper: Option<AltitudeAmsl>,
}

impl ResolvedBounds {
    /// Ob `altitude` zwischen den Grenzen liegt. Beide Grenzen zählen dazu;
    /// für Warnungen ist das die vorsichtige Seite.
    #[must_use]
    pub fn contains(&self, altitude: AltitudeAmsl) -> bool {
        let above_lower = self.lower.is_none_or(|lower| altitude >= lower);
        let below_upper = self.upper.is_none_or(|upper| altitude <= upper);
        above_lower && below_upper
    }

    /// Ob die Untergrenze über der Obergrenze liegt, der Luftraum an diesem
    /// Ort also keine Ausdehnung hat. Das kommt vor, wenn z.B. das Gelände
    /// eine AGL-Untergrenze über eine feste Obergrenze hebt.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        match (self.lower, self.upper) {
            (Some(lower), Some(upper)) => lower > upper,
            _ => false,
        }
    }
}

/// Unter- und Obergrenze eines Luftraums, so wie veröffentlicht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalBounds {
    lower: VerticalLimit,
    upper: VerticalLimit,
}

impl VerticalBounds {
    /// Grenzen aus Unter- und Obergrenze.
    ///
    /// Abgelehnt werden „UNL“ als Untergrenze, „GND“ als Obergrenze und
    /// Grenzen mit gleichem Bezug, bei denen die untere nicht unter der oberen
    /// liegt. Grenzen mit verschiedenem Bezug (z.B. 2500 ft AMSL bis FL100)
    /// lassen sich erst mit QNH und Gelände vergleichen.
    pub fn new(lower: VerticalLimit, upper: VerticalLimit) -> Result<Self, GeoError> {
        let invalid = |reason| Err(GeoError::InvalidVerticalBounds { reason });
        if lower == VerticalLimit::Unlimited {
            return invalid("Untergrenze darf nicht UNL sein");
        }
        if upper == VerticalLimit::Ground {
            return invalid("Obergrenze darf nicht GND sein");
        }
        let ordered = match (lower, upper) {
            (VerticalLimit::Agl(low), VerticalLimit::Agl(high)) => low < high,
            (VerticalLimit::Amsl(low), VerticalLimit::Amsl(high)) => low < high,
            (VerticalLimit::FlightLevel(low), VerticalLimit::FlightLevel(high)) => low < high,
            _ => true,
        };
        if !ordered {
            return invalid("Untergrenze liegt nicht unter der Obergrenze");
        }
        Ok(Self { lower, upper })
    }

    /// Untergrenze wie veröffentlicht.
    #[must_use]
    pub fn lower(&self) -> VerticalLimit {
        self.lower
    }

    /// Obergrenze wie veröffentlicht.
    #[must_use]
    pub fn upper(&self) -> VerticalLimit {
        self.upper
    }

    /// Bringt beide Grenzen am Ort von `datum` auf AMSL.
    ///
    /// Flugflächen werden wie von einem Höhenmesser umgerechnet, also ohne
    /// Temperaturkorrektur. Fehler, wenn eine Grenze in ft AGL angegeben ist
    /// und die Geländehöhe fehlt.
    pub fn resolve(&self, datum: &VerticalDatum) -> Result<ResolvedBounds, GeoError> {
        Ok(ResolvedBounds {
            lower: resolve_limit(self.lower, datum)?,
            upper: resolve_limit(self.upper, datum)?,
        })
    }

    /// Ob `altitude` am Ort von `datum` zwischen den Grenzen liegt, beide
    /// Grenzen eingeschlossen.
    pub fn contains(
        &self,
        altitude: AltitudeAmsl,
        datum: &VerticalDatum,
    ) -> Result<bool, GeoError> {
        Ok(self.resolve(datum)?.contains(altitude))
    }
}

impl fmt::Display for VerticalBounds {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} bis {}", self.lower, self.upper)
    }
}

/// Eine Grenze auf AMSL; `None` für GND und UNL.
fn resolve_limit(
    limit: VerticalLimit,
    datum: &VerticalDatum,
) -> Result<Option<AltitudeAmsl>, GeoError> {
    match limit {
        VerticalLimit::Ground | VerticalLimit::Unlimited => Ok(None),
        VerticalLimit::Amsl(altitude) => Ok(Some(altitude)),
        VerticalLimit::FlightLevel(level) => Ok(Some(level.to_amsl(datum.qnh))),
        VerticalLimit::Agl(height) => datum
            .terrain_elevation
            .map(|terrain| Some(height.to_amsl(terrain)))
            .ok_or(GeoError::MissingTerrainElevation),
    }
}
