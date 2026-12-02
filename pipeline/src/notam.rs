//! Aus den Antworten des NOTAM-Dienstes ein signiertes NOTAM-Paket bauen
//! (NTM-001).
//!
//! Die App hat keine Zugangsdaten für den Dienst. Ein Skript holt die
//! Antworten (`tools/notam/abruf.sh`), dieser Job macht daraus eine Datei
//! mit dem Wortlaut jedes NOTAM, mit Quelle und Zeitpunkt des Abrufs, und
//! signiert sie wie jedes andere Paket.
//!
//! Der Job liest jede Antwort mit demselben Leser wie die App und
//! berichtet, was er nicht lesen konnte. Ein Paket entsteht trotzdem: Ein
//! NOTAM, das der Leser nicht versteht, fehlt sonst still.

use std::collections::BTreeSet;
use std::path::PathBuf;

use ofd_navdata::{Manifest, PackageSource, open_package, public_key, sign_package};
use ofd_notam::{
    NOTAM_FILE_FORMAT, NotamFile, NotamRecord, RejectedNotam, Shape, read_nms, shape_from_text,
};

use crate::{PipelineError, date_from_unix_days, io_error};

/// Name der NOTAM-Datei im Paket.
pub const NOTAM_FILE: &str = "notam.json";

/// Alles, was der Bau eines NOTAM-Pakets wissen muss.
#[derive(Clone)]
pub struct NotamConfig {
    /// Ordner mit den Antworten des Dienstes, eine Abfrage je `.json`-Datei.
    pub input_dir: PathBuf,
    /// Gebiet, für das abgerufen wurde, z.B. „DE“.
    pub region: String,
    /// Zeitpunkt des Abrufs in Sekunden seit 1970 (UTC).
    pub fetched: i64,
    /// Name der Quelle für Manifest und Anzeige.
    pub source_name: String,
    /// Lizenz der Daten, wie mit der Quelle geklärt.
    pub source_license: String,
    /// Text der Namensnennung.
    pub source_attribution: String,
    /// Ordner, in dem das Paket entsteht. Darf noch nicht existieren.
    pub output_dir: PathBuf,
    /// Geheimer Signaturschlüssel der Pipeline.
    pub signing_key: [u8; 32],
}

/// Was beim Bau gelesen und gezählt wurde.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NotamReport {
    /// Gelesene Antworten.
    pub responses: usize,
    /// Einträge ohne Wortlaut nach ICAO; sie fehlen im Paket.
    pub without_wording: usize,
    /// Einträge, die wortgleich in mehreren Antworten standen.
    pub repeated: usize,
    /// Einträge im Paket.
    pub records: usize,
    /// Geltende NOTAMs, wie die App sie aus dem Paket lesen wird.
    pub valid: usize,
    /// Einträge, die der Leser ablehnt.
    pub rejected: Vec<RejectedNotam>,
    /// Ersetzte und aufgehobene NOTAMs.
    pub superseded: usize,
    /// Aufhebungen.
    pub cancellations: usize,
    /// Prüflisten.
    pub checklists: usize,
    /// Mehrfach gelieferte NOTAMs mit unterschiedlichem Wortlaut.
    pub duplicates: usize,
    /// NOTAMs, die eine zweite Stelle wortgleich weitergegeben hat.
    pub relayed: usize,
    /// Geltende NOTAMs mit Zeitplan.
    pub with_schedule: usize,
    /// Davon mit einem Zeitplan, den der Leser nicht versteht.
    pub schedule_unread: Vec<String>,
    /// Geltende NOTAMs mit Höhengrenzen in den Feldern F und G.
    pub with_limits: usize,
    /// Davon mit einer Grenze, die der Leser nicht versteht.
    pub limit_unread: Vec<String>,
    /// Geltende NOTAMs, deren Text einen Kreis nennt.
    pub circles: usize,
    /// Geltende NOTAMs, deren Text ein Vieleck nennt.
    pub polygons: usize,
    /// Geltende NOTAMs, deren Text einzelne Punkte nennt.
    pub points: usize,
}

/// Version eines NOTAM-Pakets zu einem Abruf: Tag und Uhrzeit in UTC, etwa
/// `2026-12-02.1034`.
pub fn notam_version(fetched: i64) -> Result<String, PipelineError> {
    let seconds = u64::try_from(fetched)
        .map_err(|_| PipelineError::Usage("der Abruf liegt vor 1970".to_owned()))?;
    let date = date_from_unix_days(seconds / 86_400)?;
    let minutes = seconds % 86_400 / 60;
    Ok(format!("{date}.{:02}{:02}", minutes / 60, minutes % 60))
}

/// Baut aus den Antworten in `config.input_dir` ein signiertes NOTAM-Paket
/// und öffnet es zur Gegenprüfung so, wie die App es tun wird.
pub fn build_notam_package(config: &NotamConfig) -> Result<(Manifest, NotamReport), PipelineError> {
    if config.output_dir.exists() {
        return Err(PipelineError::OutputExists {
            path: config.output_dir.clone(),
        });
    }
    if config.source_license.trim().is_empty() || config.source_attribution.trim().is_empty() {
        return Err(PipelineError::Usage(format!(
            "Quelle „{}“: Lizenz oder Namensnennung fehlt",
            config.source_name
        )));
    }
    let version = notam_version(config.fetched)?;
    let seconds = u64::try_from(config.fetched)
        .map_err(|_| PipelineError::Usage("der Abruf liegt vor 1970".to_owned()))?;
    let day = date_from_unix_days(seconds / 86_400)?;

    let mut report = NotamReport::default();
    let records = collect_records(config, &mut report)?;
    let file = NotamFile {
        format: NOTAM_FILE_FORMAT,
        source: config.source_name.clone(),
        region: config.region.clone(),
        fetched: config.fetched,
        notams: records,
    };
    summarize(&file, &mut report);

    let json = file.to_json()?;
    std::fs::create_dir_all(&config.output_dir)
        .map_err(|err| io_error(&config.output_dir, &err))?;
    let sealed = (|| {
        let path = config.output_dir.join(NOTAM_FILE);
        std::fs::write(&path, json).map_err(|err| io_error(&path, &err))?;
        let manifest = Manifest::describe(
            &config.output_dir,
            &config.region,
            &version,
            day,
            vec![PackageSource {
                name: config.source_name.clone(),
                as_of: day,
                license: config.source_license.clone(),
                attribution: config.source_attribution.clone(),
            }],
            &[NOTAM_FILE],
        )?;
        sign_package(&config.output_dir, &manifest, &config.signing_key)?;
        Ok::<Manifest, PipelineError>(open_package(
            &config.output_dir,
            &[public_key(&config.signing_key)],
        )?)
    })();
    match sealed {
        Ok(manifest) => Ok((manifest, report)),
        Err(error) => {
            // Ein halbes Paket bleibt nicht liegen.
            let _ = std::fs::remove_dir_all(&config.output_dir);
            Err(error)
        }
    }
}

/// Liest alle Antworten und legt wortgleiche Einträge zusammen.
fn collect_records(
    config: &NotamConfig,
    report: &mut NotamReport,
) -> Result<Vec<NotamRecord>, PipelineError> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(&config.input_dir)
        .map_err(|err| io_error(&config.input_dir, &err))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|extension| extension == "json")
        })
        .collect();
    files.sort();
    if files.is_empty() {
        return Err(PipelineError::Usage(format!(
            "{}: keine Antworten (*.json) gefunden",
            config.input_dir.display()
        )));
    }
    let mut seen: BTreeSet<(Option<String>, String)> = BTreeSet::new();
    let mut records = Vec::new();
    for path in files {
        let json = std::fs::read_to_string(&path).map_err(|err| io_error(&path, &err))?;
        let response = read_nms(&json).map_err(|error| PipelineError::Io {
            path: path.clone(),
            detail: error.to_string(),
        })?;
        report.responses += 1;
        report.without_wording += response.without_wording;
        for record in response.records {
            if seen.insert((record.office.clone(), record.text.clone())) {
                records.push(record);
            } else {
                report.repeated += 1;
            }
        }
    }
    report.records = records.len();
    Ok(records)
}

/// Liest die Datei so, wie die App es tun wird, und zählt.
fn summarize(file: &NotamFile, report: &mut NotamReport) {
    let set = file.read();
    report.valid = set.notams.len();
    report.superseded = set.superseded;
    report.cancellations = set.cancellations;
    report.checklists = set.checklists;
    report.duplicates = set.duplicates;
    report.relayed = set.relayed;
    report.rejected = set.rejected;
    for sourced in &set.notams {
        let notam = &sourced.notam;
        if let Some(schedule) = &notam.schedule {
            report.with_schedule += 1;
            if !schedule.is_read() {
                report
                    .schedule_unread
                    .push(format!("{}: {}", notam.id, schedule.raw()));
            }
        }
        if notam.lower.is_some() || notam.upper.is_some() {
            report.with_limits += 1;
            for limit in [&notam.lower, &notam.upper].into_iter().flatten() {
                if limit.value.is_none() {
                    report
                        .limit_unread
                        .push(format!("{}: {}", notam.id, limit.raw));
                }
            }
        }
        match shape_from_text(&notam.text) {
            Some(Shape::Circle { .. }) => report.circles += 1,
            Some(Shape::Polygon(_)) => report.polygons += 1,
            Some(Shape::Points(_)) => report.points += 1,
            None => {}
        }
    }
}
