//! Höhe eines Ziels relativ zum eigenen Flugzeug.

use std::fmt;

use ofd_units::METERS_PER_FOOT;

/// Wie viel höher (positiv) oder tiefer (negativ) ein Ziel ist als das
/// eigene Flugzeug.
///
/// Ein eigener Typ, weil der Wert weder eine Höhe über dem Meer noch eine
/// über Grund ist und mit keiner von beiden verrechnet werden darf.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct RelativeVertical {
    meters: f64,
}

impl RelativeVertical {
    /// Aus Metern; `None`, wenn der Wert nicht endlich ist.
    #[must_use]
    pub fn from_m(meters: f64) -> Option<Self> {
        meters.is_finite().then_some(Self { meters })
    }

    /// Aus Fuß; `None`, wenn der Wert nicht endlich ist.
    #[must_use]
    pub fn from_ft(feet: f64) -> Option<Self> {
        Self::from_m(feet * METERS_PER_FOOT)
    }

    /// Wert in Metern, positiv heißt höher.
    #[must_use]
    pub fn as_m(self) -> f64 {
        self.meters
    }

    /// Wert in Fuß, positiv heißt höher.
    #[must_use]
    pub fn as_ft(self) -> f64 {
        self.meters / METERS_PER_FOOT
    }

    /// Der Wert in Hundert Fuß, gerundet, wie Verkehrsanzeigen ihn
    /// schreiben: `+03` ist 300 ft höher, `-12` ist 1200 ft tiefer, `00`
    /// ist dieselbe Höhe.
    #[must_use]
    pub fn hundreds_of_feet(self) -> i32 {
        // Der Wert ist endlich; außerhalb des Zahlbereichs sättigt die
        // Umwandlung.
        (self.as_ft() / 100.0).round() as i32
    }
}

impl fmt::Display for RelativeVertical {
    /// Schreibt den Wert auf 100 ft gerundet mit Vorzeichen, etwa
    /// `+300 ft`, `−1200 ft` oder `±0 ft`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.hundreds_of_feet() {
            0 => f.write_str("±0 ft"),
            hundreds if hundreds > 0 => write!(f, "+{} ft", hundreds * 100),
            hundreds => write!(f, "−{} ft", hundreds.unsigned_abs() * 100),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::RelativeVertical;

    /// TRF-002: Die relative Höhe behält ihr Vorzeichen in Metern, in Fuß
    /// und in der Anzeige.
    #[test]
    fn trf_002_relative_height_keeps_its_sign() {
        let above = RelativeVertical::from_m(91.44).unwrap();
        assert!((above.as_ft() - 300.0).abs() < 1e-9);
        assert_eq!(above.hundreds_of_feet(), 3);
        assert_eq!(above.to_string(), "+300 ft");
        let below = RelativeVertical::from_ft(-1249.0).unwrap();
        assert_eq!(below.hundreds_of_feet(), -12);
        assert_eq!(below.to_string(), "−1200 ft");
        assert!(below.as_m() < 0.0);
        assert_eq!(
            RelativeVertical::from_ft(40.0).unwrap().to_string(),
            "±0 ft"
        );
        assert_eq!(
            RelativeVertical::from_ft(-40.0).unwrap().to_string(),
            "±0 ft"
        );
        assert_eq!(RelativeVertical::from_m(f64::NAN), None);
        assert_eq!(RelativeVertical::from_ft(f64::INFINITY), None);
        assert!(below < above);
    }
}
