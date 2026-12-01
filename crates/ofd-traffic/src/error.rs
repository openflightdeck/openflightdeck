//! Fehler beim Lesen der Daten eines Verkehrsempfängers.

use std::fmt;

/// Warum sich ein GDL90-Rahmen nicht lesen ließ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gdl90Error {
    /// Der Rahmen ist kürzer als Kennung und Prüfsumme.
    TooShort,
    /// Der Rahmen hat kein schließendes Flag.
    Truncated,
    /// Der Rahmen ist länger, als eine Meldung sein kann.
    FrameTooLong,
    /// Der Rahmen endet mitten in einer Maskierung.
    DanglingEscape,
    /// Die Prüfsumme stimmt nicht.
    Checksum {
        /// Die Prüfsumme im Rahmen.
        expected: u16,
        /// Die gerechnete Prüfsumme.
        actual: u16,
    },
    /// Eine bekannte Meldung hat nicht ihre Länge.
    WrongLength {
        /// Kennung der Meldung.
        id: u8,
        /// Die Länge nach der Spezifikation, mit Kennung.
        expected: usize,
        /// Die Länge im Rahmen.
        actual: usize,
    },
}

impl fmt::Display for Gdl90Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooShort => f.write_str("Der GDL90-Rahmen ist zu kurz."),
            Self::Truncated => f.write_str("Der GDL90-Rahmen ist abgeschnitten."),
            Self::FrameTooLong => f.write_str("Der GDL90-Rahmen ist zu lang."),
            Self::DanglingEscape => {
                f.write_str("Der GDL90-Rahmen endet mitten in einer Maskierung.")
            }
            Self::Checksum { expected, actual } => write!(
                f,
                "Die Prüfsumme des GDL90-Rahmens stimmt nicht: {expected:04X} im Rahmen, \
                 {actual:04X} gerechnet."
            ),
            Self::WrongLength {
                id,
                expected,
                actual,
            } => write!(
                f,
                "Die GDL90-Meldung {id} hat {actual} statt {expected} Bytes."
            ),
        }
    }
}

impl std::error::Error for Gdl90Error {}

/// Warum sich ein NMEA-Satz nicht lesen ließ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NmeaError {
    /// Der Satz beginnt nicht mit `$` oder `!`.
    NoStart,
    /// Der Satz ist länger, als ein Satz sein kann.
    TooLong,
    /// Der Satz enthält Zeichen, die in NMEA nicht vorkommen.
    InvalidCharacter,
    /// Die Prüfsumme fehlt.
    MissingChecksum,
    /// Die Prüfsumme stimmt nicht.
    Checksum {
        /// Die Prüfsumme im Satz.
        expected: u8,
        /// Die gerechnete Prüfsumme.
        actual: u8,
    },
    /// Ein Feld fehlt oder ist nicht zu lesen.
    Field {
        /// Der Satz, etwa `PFLAA`.
        sentence: &'static str,
        /// Das Feld.
        field: &'static str,
    },
}

impl fmt::Display for NmeaError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoStart => f.write_str("Der NMEA-Satz beginnt nicht mit $."),
            Self::TooLong => f.write_str("Der NMEA-Satz ist zu lang."),
            Self::InvalidCharacter => f.write_str("Der NMEA-Satz enthält ungültige Zeichen."),
            Self::MissingChecksum => f.write_str("Dem NMEA-Satz fehlt die Prüfsumme."),
            Self::Checksum { expected, actual } => write!(
                f,
                "Die Prüfsumme des NMEA-Satzes stimmt nicht: {expected:02X} im Satz, \
                 {actual:02X} gerechnet."
            ),
            Self::Field { sentence, field } => {
                write!(
                    f,
                    "Im Satz {sentence} fehlt das Feld {field} oder ist nicht zu lesen."
                )
            }
        }
    }
}

impl std::error::Error for NmeaError {}
