//! Fehlertyp der Crate.

use std::fmt;

/// Fehler beim Anlegen oder Umrechnen eines Werts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnitsError {
    /// Der Rohwert ist `NaN` oder unendlich.
    NonFinite {
        /// Name der Größe, z.B. „Höhe AMSL“.
        quantity: &'static str,
    },
    /// Der Rohwert liegt außerhalb des zulässigen Bereichs.
    OutOfRange {
        /// Name der Größe.
        quantity: &'static str,
        /// Übergebener Wert.
        value: f64,
        /// Kleinster zulässiger Wert.
        min: f64,
        /// Größter zulässiger Wert.
        max: f64,
    },
    /// Eine Geschwindigkeit ist null oder negativ, wo eine Zeit daraus
    /// berechnet werden soll.
    NotMoving,
}

impl fmt::Display for UnitsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonFinite { quantity } => {
                write!(f, "{quantity}: Wert ist nicht endlich (NaN oder unendlich)")
            }
            Self::OutOfRange {
                quantity,
                value,
                min,
                max,
            } => write!(f, "{quantity}: {value} liegt außerhalb von {min} bis {max}"),
            Self::NotMoving => write!(
                f,
                "Geschwindigkeit ist null oder negativ, daraus lässt sich keine Zeit berechnen"
            ),
        }
    }
}

impl std::error::Error for UnitsError {}
