//! Fehlertyp der Crate.

use std::fmt;

/// Fehler, die eine ganze Datei oder einen ganzen Vorgang betreffen. Mängel
/// an einzelnen Datensätzen sind kein Fehler, sondern ein
/// [`crate::Issue`] im Bericht.
#[derive(Debug, Clone, PartialEq)]
pub enum NavdataError {
    /// Die Datei ist kein gültiges JSON oder hat nicht die erwartete Form.
    Format {
        /// Was gelesen werden sollte, z.B. „openAIP-Lufträume“.
        what: &'static str,
        /// Meldung des Parsers.
        detail: String,
    },
    /// Ein ungültiges Kalenderdatum.
    InvalidDate {
        /// Der übergebene Text oder die übergebenen Zahlen.
        input: String,
    },
    /// Eine Funkfrequenz außerhalb des darstellbaren Bereichs.
    InvalidFrequency {
        /// Der übergebene Text.
        input: String,
    },
}

impl fmt::Display for NavdataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format { what, detail } => write!(f, "{what}: Datei nicht lesbar: {detail}"),
            Self::InvalidDate { input } => write!(f, "ungültiges Datum: {input}"),
            Self::InvalidFrequency { input } => write!(f, "ungültige Frequenz: {input}"),
        }
    }
}

impl std::error::Error for NavdataError {}
