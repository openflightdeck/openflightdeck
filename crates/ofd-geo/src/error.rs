//! Fehlertyp der Crate.

use std::fmt;

use ofd_units::UnitsError;

/// Fehler bei geometrischen Rechnungen.
#[derive(Debug, Clone, PartialEq)]
pub enum GeoError {
    /// Breite oder Länge ist nicht endlich oder liegt außerhalb von ±90 bzw.
    /// ±180 Grad.
    InvalidCoordinate {
        /// Übergebene Breite in Grad.
        lat: f64,
        /// Übergebene Länge in Grad.
        lon: f64,
    },
    /// Ein Wert aus `ofd-units` ließ sich nicht bilden.
    Units(UnitsError),
    /// Eine Grenze hat nach dem Entfernen doppelter Punkte weniger als drei
    /// Ecken.
    TooFewVertices {
        /// Zahl der verbliebenen Ecken.
        count: usize,
    },
    /// Radius eines Kreises oder Bogens ist nicht positiv oder zu groß.
    InvalidRadius {
        /// Übergebener Radius in Metern.
        meters: f64,
    },
    /// Anfang und Ende eines Kreisbogens liegen unterschiedlich weit vom
    /// Mittelpunkt entfernt.
    ArcRadiusMismatch {
        /// Abstand Mittelpunkt–Anfang in Metern.
        start_m: f64,
        /// Abstand Mittelpunkt–Ende in Metern.
        end_m: f64,
    },
    /// Anfang und Ende eines Kreisbogens fallen zusammen. Für einen vollen
    /// Kreis gibt es [`crate::Ring::circle`].
    DegenerateArc,
    /// Die Grenze umschließt keine Fläche, z.B. weil alle Ecken auf einer
    /// Linie liegen.
    ZeroArea,
    /// Die Grenze ist größer, als die Verfahren dieser Crate zulassen.
    BoundaryTooLarge {
        /// Größter Abstand einer Ecke vom Schwerpunkt in Kilometern.
        extent_km: f64,
    },
    /// Unter- und Obergrenze passen nicht zusammen.
    InvalidVerticalBounds {
        /// Was nicht stimmt.
        reason: &'static str,
    },
    /// Eine Grenze „ft AGL“ lässt sich ohne Geländehöhe nicht auswerten.
    MissingTerrainElevation,
    /// Eine Route braucht mindestens zwei Wegpunkte.
    RouteTooShort,
    /// Die Schrittweite für das Profil ist nicht positiv oder ergäbe zu viele
    /// Stützstellen.
    InvalidProfileStep,
    /// Das Datum liegt außerhalb der Gültigkeit des Magnetfeldmodells.
    MagneticModelOutOfDate {
        /// Angefragtes Datum als Dezimaljahr.
        decimal_year: f64,
        /// Beginn der Gültigkeit.
        valid_from: f64,
        /// Ende der Gültigkeit.
        valid_until: f64,
    },
    /// Am angefragten Ort ist die Missweisung nicht zuverlässig bestimmbar
    /// (Pole und Umgebung der Magnetpole).
    MagneticVariationUnreliable,
    /// Die eingebetteten Modelldaten sind beschädigt.
    MagneticModelData {
        /// Zeile der Koeffizientendatei, ab 1 gezählt.
        line: usize,
    },
    /// Ein ungültiges Kalenderdatum.
    InvalidDate,
}

impl fmt::Display for GeoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidCoordinate { lat, lon } => {
                write!(f, "ungültige Koordinate: Breite {lat}, Länge {lon}")
            }
            Self::Units(err) => write!(f, "{err}"),
            Self::TooFewVertices { count } => {
                write!(
                    f,
                    "Grenze hat nur {count} verschiedene Ecken, nötig sind drei"
                )
            }
            Self::InvalidRadius { meters } => write!(f, "ungültiger Radius: {meters} m"),
            Self::ArcRadiusMismatch { start_m, end_m } => write!(
                f,
                "Kreisbogen: Anfang liegt {start_m:.0} m, Ende {end_m:.0} m vom Mittelpunkt"
            ),
            Self::DegenerateArc => write!(f, "Kreisbogen: Anfang und Ende fallen zusammen"),
            Self::ZeroArea => write!(f, "Grenze umschließt keine Fläche"),
            Self::BoundaryTooLarge { extent_km } => {
                write!(
                    f,
                    "Grenze ist zu groß: {extent_km:.0} km um den Schwerpunkt"
                )
            }
            Self::InvalidVerticalBounds { reason } => {
                write!(f, "ungültige Höhengrenzen: {reason}")
            }
            Self::MissingTerrainElevation => {
                write!(f, "Grenze in ft AGL braucht die Geländehöhe")
            }
            Self::RouteTooShort => write!(f, "eine Route braucht mindestens zwei Wegpunkte"),
            Self::InvalidProfileStep => write!(f, "ungültige Schrittweite für das Profil"),
            Self::MagneticModelOutOfDate {
                decimal_year,
                valid_from,
                valid_until,
            } => write!(
                f,
                "Magnetfeldmodell gilt von {valid_from:.1} bis {valid_until:.1}, angefragt {decimal_year:.2}"
            ),
            Self::MagneticVariationUnreliable => {
                write!(
                    f,
                    "Missweisung ist an diesem Ort nicht zuverlässig bestimmbar"
                )
            }
            Self::MagneticModelData { line } => {
                write!(
                    f,
                    "Magnetfeldmodell: Zeile {line} der Koeffizienten ist beschädigt"
                )
            }
            Self::InvalidDate => write!(f, "ungültiges Datum"),
        }
    }
}

impl std::error::Error for GeoError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Units(err) => Some(err),
            _ => None,
        }
    }
}

impl From<UnitsError> for GeoError {
    fn from(err: UnitsError) -> Self {
        Self::Units(err)
    }
}
