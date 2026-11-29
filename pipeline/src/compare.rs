//! Zwei Quellen vergleichen und das Ergebnis als Protokoll ablegen (NAV-003).
//!
//! Verglichen werden die Meldepunkte aus dem Export von openAIP und aus dem
//! OFMX-Export von open flightmaps. Das Protokoll nennt jeden Unterschied mit
//! Quelle und Kennung auf beiden Seiten. Aufgelöst wird nichts: Kein Punkt
//! wird verschoben, ergänzt oder gestrichen. Welche Quelle ins Paket geht,
//! steht in `docs/decisions/`.

use std::fmt::Write as _;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use ofd_navdata::{
    CalendarDate, Conflict, ConflictField, ConflictTolerances, Issue, NavData, find_conflicts,
    ofmx, openaip,
};

use crate::{PipelineError, io_error};

/// Was der Vergleich wissen muss.
#[derive(Debug, Clone)]
pub struct CompareConfig {
    /// Meldepunkte aus dem Export von openAIP, z.B. `de_rpp.json`.
    pub openaip_file: PathBuf,
    /// Tag, an dem diese Datei geholt wurde.
    pub openaip_as_of: CalendarDate,
    /// OFMX-Export von open flightmaps, z.B. `ofmx_ed.ofmx`.
    pub ofmx_file: PathBuf,
    /// Tag, an dem diese Datei geholt wurde.
    pub ofmx_as_of: CalendarDate,
    /// Protokolldatei; darf noch nicht existieren.
    pub output: PathBuf,
}

/// Ergebnis eines Vergleichs.
#[derive(Debug, Clone, PartialEq)]
pub struct CompareReport {
    /// Meldepunkte aus openAIP.
    pub openaip_points: usize,
    /// Meldepunkte aus open flightmaps.
    pub ofmx_points: usize,
    /// Mängel aus beiden Importen.
    pub issues: Vec<Issue>,
    /// Alle Unterschiede; links openAIP, rechts open flightmaps.
    pub conflicts: Vec<Conflict>,
}

impl CompareReport {
    /// Zahl der Einträge zu einer Angabe.
    #[must_use]
    pub fn count(&self, field: ConflictField) -> usize {
        self.conflicts.iter().filter(|c| c.field == field).count()
    }

    /// Punkte, die es nur in openAIP gibt.
    #[must_use]
    pub fn only_openaip(&self) -> usize {
        self.conflicts
            .iter()
            .filter(|c| c.field == ConflictField::Missing && c.right.is_none())
            .count()
    }

    /// Punkte, die es nur bei open flightmaps gibt.
    #[must_use]
    pub fn only_ofmx(&self) -> usize {
        self.conflicts
            .iter()
            .filter(|c| c.field == ConflictField::Missing && c.left.is_none())
            .count()
    }
}

/// Liest beide Dateien, vergleicht die Meldepunkte und schreibt das Protokoll
/// nach `config.output`. Eine vorhandene Datei wird nicht überschrieben.
pub fn compare_reporting_points(config: &CompareConfig) -> Result<CompareReport, PipelineError> {
    if config.output.exists() {
        return Err(PipelineError::OutputExists {
            path: config.output.clone(),
        });
    }
    let read = |path: &Path| std::fs::read_to_string(path).map_err(|err| io_error(path, &err));
    let left = openaip::reporting_points(&read(&config.openaip_file)?, config.openaip_as_of)?;
    let right = ofmx::reporting_points(&read(&config.ofmx_file)?, config.ofmx_as_of)?;

    let tolerances = ConflictTolerances::default();
    let conflicts = find_conflicts(
        &NavData {
            reporting_points: left.records.clone(),
            ..NavData::default()
        },
        &NavData {
            reporting_points: right.records.clone(),
            ..NavData::default()
        },
        &tolerances,
    );
    let report = CompareReport {
        openaip_points: left.records.len(),
        ofmx_points: right.records.len(),
        issues: left.issues.into_iter().chain(right.issues).collect(),
        conflicts,
    };

    let text = render(config, &report, &tolerances);
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&config.output)
        .map_err(|err| io_error(&config.output, &err))?;
    file.write_all(text.as_bytes())
        .map_err(|err| io_error(&config.output, &err))?;
    Ok(report)
}

fn render(
    config: &CompareConfig,
    report: &CompareReport,
    tolerances: &ConflictTolerances,
) -> String {
    let mut text = String::new();
    // In einen String zu schreiben kann nicht fehlschlagen.
    let _ = writeln!(text, "Vergleich der Meldepunkte zweier Quellen");
    let _ = writeln!(
        text,
        "Erste Quelle:  openAIP, Datenstand {}, {} Meldepunkte",
        config.openaip_as_of, report.openaip_points
    );
    let _ = writeln!(
        text,
        "Zweite Quelle: open flightmaps, Datenstand {}, {} Meldepunkte",
        config.ofmx_as_of, report.ofmx_points
    );
    let _ = writeln!(
        text,
        "Gleichnamige Punkte bis {:.0} km Abstand gelten als derselbe Punkt; \
         als Widerspruch gilt eine Lage, die mehr als {:.0} m abweicht.",
        tolerances.match_radius_m / 1000.0,
        tolerances.point_position_m
    );
    let _ = writeln!(
        text,
        "Aufgelöst wird hier nichts. Kein Punkt wurde verschoben, ergänzt oder gestrichen."
    );
    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Lage weicht ab:              {}",
        report.count(ConflictField::Position)
    );
    let _ = writeln!(
        text,
        "Pflicht oder nicht strittig: {}",
        report.count(ConflictField::Compulsory)
    );
    let _ = writeln!(
        text,
        "Nur bei openAIP:             {}",
        report.only_openaip()
    );
    let _ = writeln!(text, "Nur bei open flightmaps:     {}", report.only_ofmx());
    let _ = writeln!(text, "Mängel beim Einlesen:        {}", report.issues.len());
    if !report.issues.is_empty() {
        let _ = writeln!(text);
        for issue in &report.issues {
            let _ = writeln!(text, "{issue}");
        }
    }
    let _ = writeln!(text);
    for conflict in &report.conflicts {
        let _ = writeln!(text, "{conflict}");
    }
    text
}
