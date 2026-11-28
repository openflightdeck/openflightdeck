//! Richtungen mit Bezug: rechtweisend (auf geografisch Nord bezogen) und
//! missweisend (auf magnetisch Nord bezogen).
//!
//! Die Typen gelten für jede Richtung, also Kurs, Peilung, Steuerkurs und
//! Kurs über Grund. Welche davon gemeint ist, sagt der Name des Felds.
//!
//! Der Wechsel des Bezugs geht nur mit der Missweisung (UNITS-003):
//!
//! ```compile_fail
//! use ofd_units::{MagneticCourse, TrueCourse};
//! let rw = TrueCourse::from_degrees(90.0).unwrap();
//! let mw: MagneticCourse = rw;
//! ```
//!
//! ```
//! use ofd_units::{MagneticCourse, MagneticVariation, TrueCourse};
//! let rw = TrueCourse::from_degrees(90.0).unwrap();
//! let variation = MagneticVariation::from_degrees_east(4.0).unwrap();
//! let mw: MagneticCourse = rw.to_magnetic(variation);
//! assert!((mw.as_degrees() - 86.0).abs() < 1e-12);
//! ```

use std::fmt;

use crate::{UnitsError, finite};

/// Bringt einen Winkel in Grad in den Bereich 0 (einschließlich) bis 360
/// (ausschließlich).
fn normalize_degrees(degrees: f64) -> f64 {
    let wrapped = degrees.rem_euclid(360.0);
    // rem_euclid kann bei winzigen negativen Werten auf genau 360 runden.
    if wrapped >= 360.0 { 0.0 } else { wrapped }
}

/// Differenz `to - from` zweier Richtungen in Grad, im Bereich über −180 bis
/// einschließlich 180. Positiv heißt Drehung nach rechts.
fn signed_difference(from: f64, to: f64) -> f64 {
    let diff = normalize_degrees(to - from);
    if diff > 180.0 { diff - 360.0 } else { diff }
}

/// Missweisung (Deklination): Winkel von geografisch Nord nach magnetisch
/// Nord. Ost ist positiv, West negativ.
///
/// In Deutschland liegt die Missweisung derzeit bei rund 2 bis 6 Grad Ost.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct MagneticVariation {
    degrees_east: f64,
}

impl MagneticVariation {
    /// Keine Missweisung.
    pub const ZERO: Self = Self { degrees_east: 0.0 };

    /// Missweisung aus Grad, Ost positiv. Zulässig sind −180 bis 180 Grad.
    pub fn from_degrees_east(degrees_east: f64) -> Result<Self, UnitsError> {
        let value = finite("Missweisung", degrees_east)?;
        if (-180.0..=180.0).contains(&value) {
            Ok(Self {
                degrees_east: value,
            })
        } else {
            Err(UnitsError::OutOfRange {
                quantity: "Missweisung in Grad Ost",
                value,
                min: -180.0,
                max: 180.0,
            })
        }
    }

    /// Missweisung aus Grad West (Vorzeichen wird umgedreht).
    pub fn from_degrees_west(degrees_west: f64) -> Result<Self, UnitsError> {
        Self::from_degrees_east(-finite("Missweisung", degrees_west)?)
    }

    /// Wert in Grad, Ost positiv.
    #[must_use]
    pub fn as_degrees_east(self) -> f64 {
        self.degrees_east
    }
}

impl fmt::Display for MagneticVariation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let side = if self.degrees_east < 0.0 { 'W' } else { 'E' };
        write!(f, "{:.1}°{side}", self.degrees_east.abs())
    }
}

/// Rechtweisende Richtung in Grad, bezogen auf geografisch Nord.
///
/// Immer im Bereich 0 (einschließlich) bis 360 (ausschließlich).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrueCourse {
    degrees: f64,
}

impl TrueCourse {
    /// Rechtweisend Nord.
    pub const NORTH: Self = Self { degrees: 0.0 };

    /// Rechtweisende Richtung aus Grad. Jeder endliche Wert wird auf 0 bis 360
    /// gebracht, −10 wird also zu 350.
    pub fn from_degrees(degrees: f64) -> Result<Self, UnitsError> {
        Ok(Self {
            degrees: normalize_degrees(finite("Rechtweisender Kurs", degrees)?),
        })
    }

    /// Wert in Grad, 0 bis unter 360.
    #[must_use]
    pub fn as_degrees(self) -> f64 {
        self.degrees
    }

    /// Dieselbe Richtung missweisend. Missweisung Ost wird abgezogen.
    #[must_use]
    pub fn to_magnetic(self, variation: MagneticVariation) -> MagneticCourse {
        MagneticCourse {
            degrees: normalize_degrees(self.degrees - variation.degrees_east),
        }
    }

    /// Gegenrichtung.
    #[must_use]
    pub fn reciprocal(self) -> Self {
        Self {
            degrees: normalize_degrees(self.degrees + 180.0),
        }
    }

    /// Drehung von `self` nach `other` in Grad, über −180 bis 180. Positiv
    /// heißt nach rechts.
    #[must_use]
    pub fn turn_to(self, other: Self) -> f64 {
        signed_difference(self.degrees, other.degrees)
    }
}

impl fmt::Display for TrueCourse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:03.0}°T", normalize_degrees(self.degrees.round()))
    }
}

/// Missweisende Richtung in Grad, bezogen auf magnetisch Nord.
///
/// Immer im Bereich 0 (einschließlich) bis 360 (ausschließlich).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagneticCourse {
    degrees: f64,
}

impl MagneticCourse {
    /// Missweisende Richtung aus Grad. Jeder endliche Wert wird auf 0 bis 360
    /// gebracht.
    pub fn from_degrees(degrees: f64) -> Result<Self, UnitsError> {
        Ok(Self {
            degrees: normalize_degrees(finite("Missweisender Kurs", degrees)?),
        })
    }

    /// Wert in Grad, 0 bis unter 360.
    #[must_use]
    pub fn as_degrees(self) -> f64 {
        self.degrees
    }

    /// Dieselbe Richtung rechtweisend. Missweisung Ost wird addiert.
    #[must_use]
    pub fn to_true(self, variation: MagneticVariation) -> TrueCourse {
        TrueCourse {
            degrees: normalize_degrees(self.degrees + variation.degrees_east),
        }
    }

    /// Gegenrichtung.
    #[must_use]
    pub fn reciprocal(self) -> Self {
        Self {
            degrees: normalize_degrees(self.degrees + 180.0),
        }
    }

    /// Drehung von `self` nach `other` in Grad, über −180 bis 180. Positiv
    /// heißt nach rechts.
    #[must_use]
    pub fn turn_to(self, other: Self) -> f64 {
        signed_difference(self.degrees, other.degrees)
    }
}

impl fmt::Display for MagneticCourse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:03.0}°M", normalize_degrees(self.degrees.round()))
    }
}
