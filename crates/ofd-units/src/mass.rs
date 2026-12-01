//! Massen.

use std::fmt;
use std::ops::{Add, Sub};

use crate::{KILOGRAMS_PER_POUND, UnitsError, finite, keep_finite};

/// Eine Masse, z.B. die Leermasse eines Flugzeugs oder eine Zuladung.
///
/// Der Wert darf negativ sein (z.B. der Abstand zu einer Höchstmasse, die
/// überschritten ist). Intern in Kilogramm.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Mass {
    kilograms: f64,
}

impl Mass {
    /// Die Masse null.
    pub const ZERO: Self = Self { kilograms: 0.0 };

    /// Masse aus Kilogramm.
    pub fn from_kg(kilograms: f64) -> Result<Self, UnitsError> {
        Ok(Self {
            kilograms: finite("Masse", kilograms)?,
        })
    }

    /// Masse aus Pfund (1 lb = 0,453 592 37 kg, exakt).
    pub fn from_lb(pounds: f64) -> Result<Self, UnitsError> {
        Self::from_kg(finite("Masse", pounds)? * KILOGRAMS_PER_POUND)
    }

    /// Wert in Kilogramm.
    #[must_use]
    pub fn as_kg(self) -> f64 {
        self.kilograms
    }

    /// Wert in Pfund.
    #[must_use]
    pub fn as_lb(self) -> f64 {
        self.kilograms / KILOGRAMS_PER_POUND
    }
}

impl Add for Mass {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            kilograms: keep_finite(self.kilograms + rhs.kilograms),
        }
    }
}

impl Sub for Mass {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self {
            kilograms: keep_finite(self.kilograms - rhs.kilograms),
        }
    }
}

impl fmt::Display for Mass {
    /// Schreibt die Masse in Kilogramm mit einer Nachkommastelle.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1} kg", self.kilograms)
    }
}
