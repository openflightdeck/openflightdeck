//! Mängel an einzelnen Datensätzen, gefunden beim Import oder bei der Prüfung.

use std::fmt;

use crate::Source;

/// Wie schwer ein Mangel wiegt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// Hinweis. Der Datensatz ist im Modell, die Veröffentlichung läuft weiter.
    Warning,
    /// Stoppt die Veröffentlichung des Pakets.
    Blocking,
}

/// Art des Mangels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueKind {
    /// Der Datensatz hat nicht die erwartete Form oder ein Pflichtfeld fehlt.
    Malformed,
    /// Der Linienzug eines Luftraums ist nicht geschlossen.
    OpenPolygon,
    /// Der Luftraum hat Löcher oder mehrere Teilflächen; das Modell kennt nur
    /// einen geschlossenen Linienzug.
    UnsupportedGeometry,
    /// Die Geometrie ist unbrauchbar, z.B. zu wenige Ecken oder keine Fläche.
    InvalidGeometry,
    /// Unter- und Obergrenze passen nicht zusammen oder nicht zu ihrem Bezug.
    InvalidVerticalLimits,
    /// Eine Höhe liegt außerhalb dessen, was vorkommen kann.
    ImplausibleAltitude,
    /// Derselbe Datensatz kommt mehrfach vor.
    Duplicate,
    /// Die Quelle nennt eine Art oder Klasse, die das Modell nicht kennt. Der
    /// Datensatz bleibt als „unbekannt“ erhalten.
    UnknownCode,
    /// Die Quelle nennt eine zusätzliche Grenze („mindestens“, „höchstens“),
    /// die vorsichtig abgebildet wurde.
    AdditionalLimit,
}

/// Ein Mangel an einem Datensatz.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    /// Gewicht des Mangels.
    pub severity: Severity,
    /// Art des Mangels.
    pub kind: IssueKind,
    /// Quelle des betroffenen Datensatzes.
    pub source: Source,
    /// Kennung des Datensatzes in der Quelle; leer, wenn sie nicht lesbar war.
    pub record_id: String,
    /// Name des Datensatzes, soweit lesbar.
    pub name: String,
    /// Was genau nicht stimmt.
    pub detail: String,
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let weight = match self.severity {
            Severity::Blocking => "STOPP",
            Severity::Warning => "Hinweis",
        };
        write!(
            f,
            "{weight}: {} „{}“ ({}): {}",
            self.source, self.name, self.record_id, self.detail
        )
    }
}

/// Ergebnis eines Imports: die übernommenen Datensätze und alle Mängel.
#[derive(Debug, Clone, PartialEq)]
pub struct Import<T> {
    /// Datensätze, die ins Modell übernommen wurden.
    pub records: Vec<T>,
    /// Mängel; ein Datensatz mit blockierendem Mangel ist nicht in `records`.
    pub issues: Vec<Issue>,
}

/// Ob ein Paket mit diesen Mängeln veröffentlicht werden darf: nur, wenn
/// keiner davon blockiert.
#[must_use]
pub fn is_publishable(issues: &[Issue]) -> bool {
    issues
        .iter()
        .all(|issue| issue.severity != Severity::Blocking)
}
