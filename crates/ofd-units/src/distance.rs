//! Horizontale und vertikale Strecken.

use std::fmt;
use std::ops::{Add, Neg, Sub};

use crate::{
    METERS_PER_FOOT, METERS_PER_INCH, METERS_PER_KILOMETER, METERS_PER_MILLIMETER,
    METERS_PER_NAUTICAL_MILE, UnitsError, finite, keep_finite,
};

/// Eine Strecke ohne Bezugssystem, z.B. eine Entfernung über Grund oder der
/// Abstand zweier Höhen mit gleichem Bezug.
///
/// Der Wert darf negativ sein (z.B. Ablage links vom Kurs). Intern in Metern.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Distance {
    meters: f64,
}

impl Distance {
    /// Die Strecke null.
    pub const ZERO: Self = Self { meters: 0.0 };

    /// Strecke aus Metern.
    pub fn from_m(meters: f64) -> Result<Self, UnitsError> {
        Ok(Self {
            meters: finite("Distanz", meters)?,
        })
    }

    /// Strecke aus Kilometern.
    pub fn from_km(kilometers: f64) -> Result<Self, UnitsError> {
        Self::from_m(finite("Distanz", kilometers)? * METERS_PER_KILOMETER)
    }

    /// Strecke aus Seemeilen (1 NM = 1852 m).
    pub fn from_nm(nautical_miles: f64) -> Result<Self, UnitsError> {
        Self::from_m(finite("Distanz", nautical_miles)? * METERS_PER_NAUTICAL_MILE)
    }

    /// Strecke aus Fuß (1 ft = 0,3048 m).
    pub fn from_ft(feet: f64) -> Result<Self, UnitsError> {
        Self::from_m(finite("Distanz", feet)? * METERS_PER_FOOT)
    }

    /// Strecke aus Millimetern, z.B. ein Hebelarm aus einem Wägebericht.
    pub fn from_mm(millimeters: f64) -> Result<Self, UnitsError> {
        Self::from_m(finite("Distanz", millimeters)? * METERS_PER_MILLIMETER)
    }

    /// Strecke aus Zoll (1 in = 0,0254 m), z.B. ein Hebelarm aus einem
    /// Flughandbuch in angloamerikanischen Einheiten.
    pub fn from_in(inches: f64) -> Result<Self, UnitsError> {
        Self::from_m(finite("Distanz", inches)? * METERS_PER_INCH)
    }

    /// Wert in Metern.
    #[must_use]
    pub fn as_m(self) -> f64 {
        self.meters
    }

    /// Wert in Kilometern.
    #[must_use]
    pub fn as_km(self) -> f64 {
        self.meters / METERS_PER_KILOMETER
    }

    /// Wert in Seemeilen.
    #[must_use]
    pub fn as_nm(self) -> f64 {
        self.meters / METERS_PER_NAUTICAL_MILE
    }

    /// Wert in Fuß.
    #[must_use]
    pub fn as_ft(self) -> f64 {
        self.meters / METERS_PER_FOOT
    }

    /// Wert in Millimetern.
    #[must_use]
    pub fn as_mm(self) -> f64 {
        self.meters / METERS_PER_MILLIMETER
    }

    /// Wert in Zoll.
    #[must_use]
    pub fn as_in(self) -> f64 {
        self.meters / METERS_PER_INCH
    }

    /// Betrag der Strecke.
    #[must_use]
    pub fn abs(self) -> Self {
        Self {
            meters: self.meters.abs(),
        }
    }

    /// Die kleinere von zwei Strecken.
    #[must_use]
    pub fn min(self, other: Self) -> Self {
        if other.meters < self.meters {
            other
        } else {
            self
        }
    }

    /// Die größere von zwei Strecken.
    #[must_use]
    pub fn max(self, other: Self) -> Self {
        if other.meters > self.meters {
            other
        } else {
            self
        }
    }

    /// Strecke mal Faktor. Fehler, wenn der Faktor oder das Ergebnis nicht
    /// endlich ist.
    pub fn scaled(self, factor: f64) -> Result<Self, UnitsError> {
        Self::from_m(self.meters * finite("Faktor", factor)?)
    }

    /// Interner Konstruktor für Werte, die bereits endlich sind.
    pub(crate) fn from_m_unchecked(meters: f64) -> Self {
        Self {
            meters: keep_finite(meters),
        }
    }
}

impl Add for Distance {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self::from_m_unchecked(self.meters + rhs.meters)
    }
}

impl Sub for Distance {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self {
        Self::from_m_unchecked(self.meters - rhs.meters)
    }
}

impl Neg for Distance {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            meters: -self.meters,
        }
    }
}

impl fmt::Display for Distance {
    /// Schreibt die Strecke in Seemeilen mit einer Nachkommastelle.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1} NM", self.as_nm())
    }
}
