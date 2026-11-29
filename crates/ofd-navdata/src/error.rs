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
    /// Die Datenbank ließ sich nicht öffnen, lesen oder schreiben.
    Store {
        /// Meldung von SQLite.
        detail: String,
    },
    /// Die Datenbank hat eine andere Schema-Version als diese Fassung der
    /// Crate.
    SchemaVersion {
        /// Version in der Datei; leer, wenn keine eingetragen ist.
        found: String,
        /// Version, die diese Fassung liest.
        expected: u32,
    },
    /// Eine Route ließ sich nicht mit den Lufträumen schneiden, etwa weil
    /// sie weniger als zwei Wegpunkte hat.
    Route {
        /// Meldung der Geometrie.
        detail: String,
    },
    /// In der Datenbank steht etwas, das sich nicht ins Modell zurücklesen
    /// lässt.
    StoreCorrupt {
        /// Tabelle des betroffenen Eintrags.
        table: &'static str,
        /// Was nicht stimmt.
        detail: String,
    },
}

impl fmt::Display for NavdataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Format { what, detail } => write!(f, "{what}: Datei nicht lesbar: {detail}"),
            Self::InvalidDate { input } => write!(f, "ungültiges Datum: {input}"),
            Self::InvalidFrequency { input } => write!(f, "ungültige Frequenz: {input}"),
            Self::Store { detail } => write!(f, "Datenbank: {detail}"),
            Self::SchemaVersion { found, expected } => write!(
                f,
                "Datenbank hat Schema-Version „{found}“, erwartet wird {expected}"
            ),
            Self::Route { detail } => write!(f, "Route nicht auswertbar: {detail}"),
            Self::StoreCorrupt { table, detail } => {
                write!(f, "Datenbank beschädigt, Tabelle {table}: {detail}")
            }
        }
    }
}

impl std::error::Error for NavdataError {}

impl From<rusqlite::Error> for NavdataError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Store {
            detail: err.to_string(),
        }
    }
}
