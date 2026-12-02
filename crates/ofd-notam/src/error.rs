//! Fehler beim Lesen von NOTAMs.

use std::fmt;

/// Warum sich ein Text nicht als NOTAM lesen ließ.
///
/// Ein Fehler heißt: Es fehlt, ohne das die Meldung keiner Nummer, keinem
/// Ort oder keiner Zeit zuzuordnen ist. Was der Leser nur nicht versteht
/// (ein Zeitplan in ungewohnter Form, eine Höhengrenze in freiem Text),
/// ist kein Fehler; es bleibt im Wortlaut stehen und ist als ungelesen
/// gekennzeichnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotamError {
    /// Der Text ist leer.
    Empty,
    /// Der Text ist länger, als ein NOTAM sein kann.
    TooLong {
        /// Länge in Bytes.
        length: usize,
        /// Zulässige Länge in Bytes.
        limit: usize,
    },
    /// Die Kopfzeile mit Serie, Nummer und Art (`A1234/26 NOTAMN`) fehlt.
    MissingHeader,
    /// Ein Pflichtfeld fehlt; genannt ist sein Buchstabe.
    MissingItem(char),
    /// Die Q-Zeile hat nicht die Form nach ICAO.
    InvalidQLine,
    /// Beginn oder Ende der Gültigkeit ist kein Zeitpunkt.
    InvalidTime(char),
    /// Die Datei oder Antwort ist kein lesbares JSON der erwarteten Form.
    InvalidFile(String),
    /// Die Datei hat ein Format, das dieser Stand nicht kennt.
    UnknownFormat(u32),
}

impl fmt::Display for NotamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Das NOTAM ist leer."),
            Self::TooLong { length, limit } => write!(
                f,
                "Das NOTAM ist mit {length} Bytes länger als die zulässigen {limit}."
            ),
            Self::MissingHeader => {
                f.write_str("Die Kopfzeile mit Serie, Nummer und Art des NOTAM fehlt.")
            }
            Self::MissingItem(item) => write!(f, "Das Feld {item}) fehlt."),
            Self::InvalidQLine => f.write_str("Die Q-Zeile ist nicht lesbar."),
            Self::InvalidTime(item) => write!(f, "Das Feld {item}) nennt keinen Zeitpunkt."),
            Self::InvalidFile(detail) => write!(f, "Die NOTAM-Datei ist nicht lesbar: {detail}"),
            Self::UnknownFormat(format) => {
                write!(f, "Die NOTAM-Datei hat das unbekannte Format {format}.")
            }
        }
    }
}

impl std::error::Error for NotamError {}
