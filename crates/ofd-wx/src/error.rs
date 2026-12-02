//! Fehler beim Lesen von Wettermeldungen.

use std::fmt;

/// Warum sich ein Text nicht als Meldung lesen ließ.
///
/// Unbekannte Gruppen in einer Meldung sind kein Fehler; sie stehen in der
/// gelesenen Meldung unter `unknown`. Ein Fehler heißt: Es fehlt, ohne das
/// die Meldung keinem Platz und keiner Zeit zuzuordnen ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WxError {
    /// Der Text ist leer.
    Empty,
    /// Der Text ist länger, als eine Meldung sein kann.
    TooLong {
        /// Länge in Bytes.
        length: usize,
        /// Zulässige Länge in Bytes.
        limit: usize,
    },
    /// Die Kennung der Station fehlt oder ist keine.
    MissingStation,
    /// Die Zeit der Meldung fehlt oder ist keine.
    MissingTime,
    /// Der Gültigkeitszeitraum der Vorhersage fehlt oder ist keiner.
    MissingValidity,
    /// Die Antwort der Windvorhersage lässt sich nicht lesen oder nennt
    /// nicht, was verlangt war.
    Forecast {
        /// Was nicht stimmt.
        detail: String,
    },
    /// Die Quelle der Windvorhersage hat die Abfrage abgelehnt.
    ForecastRefused {
        /// Der Grund, wie die Quelle ihn nennt.
        reason: String,
    },
}

impl fmt::Display for WxError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => f.write_str("Die Meldung ist leer."),
            Self::TooLong { length, limit } => write!(
                f,
                "Die Meldung ist mit {length} Bytes länger als die zulässigen {limit}."
            ),
            Self::MissingStation => f.write_str("Die Kennung der Station fehlt."),
            Self::MissingTime => f.write_str("Die Zeit der Meldung fehlt."),
            Self::MissingValidity => f.write_str("Der Gültigkeitszeitraum der Vorhersage fehlt."),
            Self::Forecast { detail } => write!(
                f,
                "Die Antwort der Windvorhersage ist nicht lesbar: {detail}."
            ),
            Self::ForecastRefused { reason } => write!(
                f,
                "Die Quelle der Windvorhersage hat die Abfrage abgelehnt: {reason}."
            ),
        }
    }
}

impl std::error::Error for WxError {}
