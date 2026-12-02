//! Die NOTAM-Datei: ein Abruf als JSON, und was der Leser daraus macht.
//!
//! Die Pipeline holt NOTAMs beim Dienst und schreibt sie in eine Datei mit
//! Quelle und Zeitpunkt des Abrufs. Die Datei enthält den Wortlaut jedes
//! NOTAM, sonst nichts Abgeleitetes; gelesen wird beim Laden, damit ein
//! besserer Leser alte Dateien besser liest.
//!
//! ```json
//! {
//!   "format": 1,
//!   "source": "FAA NMS",
//!   "region": "DE",
//!   "fetched": 1796209200,
//!   "notams": [
//!     { "text": "D4126/26 NOTAMN\nQ) …", "updated": 1796100000, "office": "EDDZYNYX" }
//!   ]
//! }
//! ```

use std::collections::BTreeMap;

use ofd_wx::UnixTime;
use serde::{Deserialize, Serialize};

use crate::error::NotamError;
use crate::model::{Notam, NotamId};
use crate::parse::replaced_by;

/// Das Format, das dieser Stand schreibt und liest.
pub const NOTAM_FILE_FORMAT: u32 = 1;

/// Größer ist keine NOTAM-Datei (Bytes).
pub const MAX_FILE_BYTES: usize = 64 * 1024 * 1024;

/// Mehr NOTAMs liest der Leser nicht aus einer Datei.
pub const MAX_NOTAMS: usize = 50_000;

/// Ein Abruf von NOTAMs mit Herkunft.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotamFile {
    /// Nummer des Formats, siehe [`NOTAM_FILE_FORMAT`].
    pub format: u32,
    /// Woher die NOTAMs stammen, zum Anzeigen.
    pub source: String,
    /// Für welches Gebiet abgerufen wurde, etwa `DE`.
    pub region: String,
    /// Zeitpunkt des Abrufs in Sekunden seit 1970 (UTC).
    pub fetched: i64,
    /// Die NOTAMs im Wortlaut.
    pub notams: Vec<NotamRecord>,
}

/// Ein NOTAM, wie der Dienst es geliefert hat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotamRecord {
    /// Der Wortlaut nach ICAO.
    pub text: String,
    /// Wann der Dienst das NOTAM zuletzt geändert hat (Sekunden seit 1970).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated: Option<i64>,
    /// Die herausgebende Stelle, etwa `EDDZYNYX`. Nummern sind nur
    /// innerhalb einer Stelle eindeutig.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub office: Option<String>,
}

/// Ein gelesenes NOTAM mit dem, was der Dienst dazu sagt.
#[derive(Debug, Clone, PartialEq)]
pub struct SourcedNotam {
    /// Das NOTAM.
    pub notam: Notam,
    /// Die herausgebende Stelle; leer, wenn der Dienst keine nennt.
    pub office: String,
    /// Wann der Dienst das NOTAM zuletzt geändert hat.
    pub updated: Option<UnixTime>,
}

/// Ein Eintrag, der sich nicht als NOTAM lesen ließ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedNotam {
    /// Der Anfang des Wortlauts, zum Wiederfinden.
    pub head: String,
    /// Warum er abgelehnt wurde.
    pub error: NotamError,
}

/// Was aus einer NOTAM-Datei gelesen wurde.
///
/// `notams` enthält nur, was als Meldung gilt: Ersetzte und aufgehobene
/// NOTAMs sind entfernt, ebenso die Aufhebungen selbst und die Prüflisten.
/// Wie viele es jeweils waren, steht in den Zählern; nichts verschwindet
/// ungezählt.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NotamSet {
    /// Die geltenden NOTAMs, nach Stelle und Nummer geordnet.
    pub notams: Vec<SourcedNotam>,
    /// Einträge, die sich nicht lesen ließen.
    pub rejected: Vec<RejectedNotam>,
    /// Einträge, die mehrfach in der Datei standen (über den ersten hinaus).
    pub duplicates: usize,
    /// NOTAMs, die eine zweite Stelle wortgleich weitergegeben hat (über
    /// den ersten Eintrag hinaus).
    pub relayed: usize,
    /// NOTAMs, die ein anderes der Datei ersetzt oder aufgehoben hat oder
    /// die der Dienst als ersetzt vermerkt.
    pub superseded: usize,
    /// Aufhebungen (`NOTAMC`); sie teilen selbst nichts mit.
    pub cancellations: usize,
    /// Prüflisten (`QKKKK`).
    pub checklists: usize,
}

impl NotamFile {
    /// Liest eine NOTAM-Datei aus JSON.
    pub fn parse(json: &str) -> Result<Self, NotamError> {
        if json.len() > MAX_FILE_BYTES {
            return Err(NotamError::InvalidFile(format!(
                "{} Bytes, zulässig sind {MAX_FILE_BYTES}",
                json.len()
            )));
        }
        // Erst das Format prüfen: Eine Datei eines neueren Formats soll als
        // solche gemeldet werden, nicht als kaputt.
        #[derive(Deserialize)]
        struct Probe {
            format: u32,
        }
        let probe: Probe = serde_json::from_str(json)
            .map_err(|error| NotamError::InvalidFile(error.to_string()))?;
        if probe.format != NOTAM_FILE_FORMAT {
            return Err(NotamError::UnknownFormat(probe.format));
        }
        let file: Self = serde_json::from_str(json)
            .map_err(|error| NotamError::InvalidFile(error.to_string()))?;
        if file.notams.len() > MAX_NOTAMS {
            return Err(NotamError::InvalidFile(format!(
                "{} NOTAMs, zulässig sind {MAX_NOTAMS}",
                file.notams.len()
            )));
        }
        Ok(file)
    }

    /// Schreibt die Datei als JSON.
    pub fn to_json(&self) -> Result<String, NotamError> {
        serde_json::to_string(self).map_err(|error| NotamError::InvalidFile(error.to_string()))
    }

    /// Zeitpunkt des Abrufs.
    #[must_use]
    pub fn fetched_at(&self) -> UnixTime {
        UnixTime::from_seconds(self.fetched)
    }

    /// Liest die NOTAMs der Datei und räumt auf, siehe [`NotamSet`].
    #[must_use]
    pub fn read(&self) -> NotamSet {
        read_records(&self.notams)
    }
}

/// Liest Einträge und entfernt, was nicht mehr gilt.
#[must_use]
pub fn read_records(records: &[NotamRecord]) -> NotamSet {
    let mut set = NotamSet::default();
    let mut by_key: BTreeMap<(String, NotamId), SourcedNotam> = BTreeMap::new();
    for record in records.iter().take(MAX_NOTAMS) {
        if replaced_by(&record.text).is_some() {
            set.superseded += 1;
            continue;
        }
        let notam = match Notam::parse(&record.text) {
            Ok(notam) => notam,
            Err(error) => {
                set.rejected.push(RejectedNotam {
                    head: head(&record.text),
                    error,
                });
                continue;
            }
        };
        let sourced = SourcedNotam {
            office: record.office.clone().unwrap_or_default(),
            updated: record.updated.map(UnixTime::from_seconds),
            notam,
        };
        let key = (sourced.office.clone(), sourced.notam.id);
        match by_key.get(&key) {
            // Derselbe Eintrag zweimal: der zuletzt geänderte bleibt.
            Some(existing) if existing.updated >= sourced.updated => set.duplicates += 1,
            Some(_) => {
                set.duplicates += 1;
                by_key.insert(key, sourced);
            }
            None => {
                by_key.insert(key, sourced);
            }
        }
    }

    // Dasselbe NOTAM, von einer zweiten Stelle wortgleich weitergegeben,
    // zählt einmal: Es bleibt der Eintrag der Stelle, die im Alphabet
    // zuerst kommt. Gleiche Nummer mit anderem Wortlaut ist ein anderes
    // NOTAM und bleibt.
    let mut first_office: BTreeMap<(NotamId, String), String> = BTreeMap::new();
    let mut relayed: BTreeMap<(String, NotamId), (String, NotamId)> = BTreeMap::new();
    for (key, sourced) in &by_key {
        let wording = (sourced.notam.id, flat(&sourced.notam.raw));
        match first_office.get(&wording) {
            Some(office) => {
                relayed.insert(key.clone(), (office.clone(), sourced.notam.id));
            }
            None => {
                first_office.insert(wording, sourced.office.clone());
            }
        }
    }
    for key in relayed.keys() {
        if by_key.remove(key).is_some() {
            set.relayed += 1;
        }
    }

    // Was ein anderes NOTAM derselben Stelle ersetzt oder aufhebt, gilt nicht
    // mehr. Nennt es einen Eintrag, der nur weitergegeben war, ist der
    // verbliebene gemeint.
    let gone: Vec<(String, NotamId)> = by_key
        .values()
        .filter_map(|sourced| {
            sourced
                .notam
                .supersedes()
                .map(|old| (sourced.office.clone(), old))
        })
        .map(|key| relayed.get(&key).cloned().unwrap_or(key))
        .collect();
    for key in gone {
        if by_key.remove(&key).is_some() {
            set.superseded += 1;
        }
    }

    for sourced in by_key.into_values() {
        if sourced.notam.is_cancellation() {
            set.cancellations += 1;
        } else if sourced.notam.q.code.is_checklist() {
            set.checklists += 1;
        } else {
            set.notams.push(sourced);
        }
    }
    set
}

/// Ein Wortlaut auf einer Zeile, Leerraum zu je einem Leerzeichen.
fn flat(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Der Anfang eines Wortlauts auf einer Zeile.
fn head(text: &str) -> String {
    let flat: String = flat(text).chars().take(60).collect();
    flat
}

#[cfg(test)]
mod tests {
    use super::{MAX_NOTAMS, NOTAM_FILE_FORMAT, NotamFile, NotamRecord, read_records};
    use crate::error::NotamError;

    fn record(text: &str, updated: Option<i64>, office: &str) -> NotamRecord {
        NotamRecord {
            text: text.to_owned(),
            updated,
            office: Some(office.to_owned()),
        }
    }

    fn notam(header: &str, code: &str, text: &str) -> String {
        format!(
            "{header}\nQ) EDGG/{code}/IV/BO /A /000/999/5002N00834E005\nA) EDDF B) 2612010000 C) \
             2612312359\nE) {text}"
        )
    }

    /// NTM-001: Die Datei schreibt und liest sich ohne Verlust.
    #[test]
    fn ntm_001_file_round_trip() {
        let file = NotamFile {
            format: NOTAM_FILE_FORMAT,
            source: "nachgestellt".to_owned(),
            region: "DE".to_owned(),
            fetched: 1_796_209_200,
            notams: vec![
                record(
                    &notam("A0001/26 NOTAMN", "QFAXX", "X."),
                    Some(5),
                    "EDDZYNYX",
                ),
                NotamRecord {
                    text: notam("A0002/26 NOTAMN", "QFAXX", "Y."),
                    updated: None,
                    office: None,
                },
            ],
        };
        let json = file.to_json().unwrap();
        assert_eq!(NotamFile::parse(&json).unwrap(), file);
        assert_eq!(file.fetched_at().as_seconds(), 1_796_209_200);
        let set = file.read();
        assert_eq!(set.notams.len(), 2);
        assert_eq!(set.notams[0].office, "");
        assert_eq!(set.notams[1].office, "EDDZYNYX");
        assert_eq!(set.notams[1].updated.unwrap().as_seconds(), 5);
    }

    /// NTM-001: Ein unbekanntes Format wird als solches gemeldet, kaputtes
    /// JSON als unlesbar.
    #[test]
    fn ntm_001_file_rejects_unknown_format() {
        assert_eq!(
            NotamFile::parse(r#"{"format":2,"quelle":"x"}"#),
            Err(NotamError::UnknownFormat(2))
        );
        assert!(matches!(
            NotamFile::parse(r#"{"format":1,"source":"x"}"#),
            Err(NotamError::InvalidFile(_))
        ));
        assert!(matches!(
            NotamFile::parse("kein json"),
            Err(NotamError::InvalidFile(_))
        ));
        assert!(matches!(
            NotamFile::parse("[]"),
            Err(NotamError::InvalidFile(_))
        ));
        let many = format!(
            r#"{{"format":1,"source":"x","region":"DE","fetched":0,"notams":[{}]}}"#,
            vec![r#"{"text":""}"#; MAX_NOTAMS + 1].join(",")
        );
        assert!(matches!(
            NotamFile::parse(&many),
            Err(NotamError::InvalidFile(_))
        ));
    }

    /// NTM-001: Ersetzte und aufgehobene NOTAMs fallen heraus, gezählt;
    /// Nummern gelten je Stelle.
    #[test]
    fn ntm_001_supersession_within_office() {
        let records = [
            record(
                &notam("A0001/26 NOTAMN", "QFAXX", "ALT."),
                Some(1),
                "EDDZYNYX",
            ),
            record(
                &notam("A0002/26 NOTAMR A0001/26", "QFAXX", "NEU."),
                Some(2),
                "EDDZYNYX",
            ),
            // Dieselbe Nummer bei einer anderen Stelle bleibt.
            record(
                &notam("A0001/26 NOTAMN", "QFAXX", "POLEN."),
                Some(1),
                "EPWWYNYX",
            ),
            record(
                &notam("A0003/26 NOTAMN", "QFAXX", "WEG."),
                Some(1),
                "EDDZYNYX",
            ),
            record(
                &notam("A0004/26 NOTAMC A0003/26", "QFAXX", "CNL."),
                Some(3),
                "EDDZYNYX",
            ),
            // Ersatz für ein NOTAM, das nicht in der Datei steht.
            record(
                &notam("A0006/26 NOTAMR A0005/26", "QFAXX", "ALLEIN."),
                Some(1),
                "EDDZYNYX",
            ),
            record(
                &notam("A0007/26 NOTAMN", "QKKKK", "CHECKLIST"),
                Some(1),
                "EDDZYNYX",
            ),
            record(
                &format!(
                    "010607 EUECYIYN\nNOTAM REPLACED BY A0009/26\nORIGINAL NOTAM\n({})",
                    notam("A0008/26 NOTAMN", "QFAXX", "ERSETZT.")
                ),
                Some(1),
                "EDDZYNYX",
            ),
            record(
                "KEIN NOTAM, nur    Text\nüber zwei Zeilen",
                None,
                "EDDZYNYX",
            ),
        ];
        let set = read_records(&records);
        let kept: Vec<String> = set
            .notams
            .iter()
            .map(|sourced| format!("{} {}", sourced.office, sourced.notam.id))
            .collect();
        assert_eq!(
            kept,
            [
                "EDDZYNYX A0002/26",
                "EDDZYNYX A0006/26",
                "EPWWYNYX A0001/26"
            ]
        );
        assert_eq!(set.superseded, 3);
        assert_eq!(set.cancellations, 1);
        assert_eq!(set.checklists, 1);
        assert_eq!(set.duplicates, 0);
        assert_eq!(set.rejected.len(), 1);
        assert_eq!(
            set.rejected[0].head,
            "KEIN NOTAM, nur Text über zwei Zeilen"
        );
        assert_eq!(set.rejected[0].error, NotamError::MissingHeader);
    }

    /// NTM-001: Steht ein NOTAM mehrfach in der Datei, bleibt der zuletzt
    /// geänderte Eintrag.
    #[test]
    fn ntm_001_duplicates_keep_latest() {
        let records = [
            record(
                &notam("A0001/26 NOTAMN", "QFAXX", "ERSTER."),
                Some(10),
                "EDDZYNYX",
            ),
            record(
                &notam("A0001/26 NOTAMN", "QFAXX", "ZWEITER."),
                Some(20),
                "EDDZYNYX",
            ),
            record(
                &notam("A0001/26 NOTAMN", "QFAXX", "DRITTER."),
                Some(15),
                "EDDZYNYX",
            ),
            record(
                &notam("A0001/26 NOTAMN", "QFAXX", "OHNE ZEIT."),
                None,
                "EDDZYNYX",
            ),
        ];
        let set = read_records(&records);
        assert_eq!(set.notams.len(), 1);
        assert_eq!(set.notams[0].notam.text, "ZWEITER.");
        assert_eq!(set.duplicates, 3);
    }

    /// NTM-001: Gibt eine zweite Stelle ein NOTAM wortgleich weiter, zählt
    /// es einmal. Gleiche Nummer mit anderem Wortlaut bleibt ein eigenes
    /// NOTAM, und ein Ersatz trifft auch den weitergegebenen Eintrag.
    #[test]
    fn ntm_001_relayed_by_a_second_office_counts_once() {
        let same = notam("B0001/26 NOTAMN", "QAFXX", "GLEICH.");
        let records = [
            record(&same, Some(1), "EUECYIYN"),
            // Derselbe Wortlaut, nur anders umbrochen.
            record(&same.replace(' ', "  "), Some(1), "EDDZYNYX"),
            record(
                &notam("B0002/26 NOTAMN", "QAFXX", "HIER."),
                Some(1),
                "EDDZYNYX",
            ),
            record(
                &notam("B0002/26 NOTAMN", "QAFXX", "DORT."),
                Some(1),
                "EUECYIYN",
            ),
            // Ersetzt wird über die Stelle, deren Eintrag nicht blieb.
            record(
                &notam("B0003/26 NOTAMN", "QAFXX", "ALT."),
                Some(1),
                "EDDZYNYX",
            ),
            record(
                &notam("B0003/26 NOTAMN", "QAFXX", "ALT."),
                Some(1),
                "EUECYIYN",
            ),
            record(
                &notam("B0004/26 NOTAMR B0003/26", "QAFXX", "NEU."),
                Some(2),
                "EUECYIYN",
            ),
        ];
        let set = read_records(&records);
        let kept: Vec<String> = set
            .notams
            .iter()
            .map(|sourced| format!("{} {}", sourced.office, sourced.notam.id))
            .collect();
        assert_eq!(
            kept,
            [
                "EDDZYNYX B0001/26",
                "EDDZYNYX B0002/26",
                "EUECYIYN B0002/26",
                "EUECYIYN B0004/26"
            ]
        );
        assert_eq!(set.relayed, 2);
        assert_eq!(set.superseded, 1);
        assert_eq!(set.duplicates, 0);
    }
}
