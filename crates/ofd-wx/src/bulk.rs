//! Sammlungen von Meldungen lesen, wie der Datendienst sie liefert: eine
//! Meldung je Zeile, die Änderungsgruppen eines TAF auf eingerückten
//! Folgezeilen.
//!
//! Eine unlesbare Meldung verdirbt die Sammlung nicht; sie steht mit ihrem
//! Fehler unter [`Bulk::rejected`].

use crate::error::WxError;
use crate::header::MAX_REPORT_BYTES;
use crate::metar::Metar;
use crate::taf::Taf;

/// Mehr Meldungen liest [`parse_metars`] oder [`parse_tafs`] nicht aus
/// einer Antwort. Europa hat einige tausend Stationen.
pub const MAX_REPORTS: usize = 20_000;

/// So viele abgelehnte Meldungen werden im Wortlaut festgehalten; weitere
/// werden nur gezählt.
const MAX_REJECTED: usize = 64;

/// So viel vom Wortlaut einer abgelehnten Meldung wird festgehalten.
const MAX_REJECTED_CHARS: usize = 120;

/// Eine Meldung, die sich nicht lesen ließ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    /// Der Anfang ihres Wortlauts.
    pub raw: String,
    /// Warum sie abgelehnt wurde.
    pub error: WxError,
}

/// Das Ergebnis einer gelesenen Sammlung.
#[derive(Debug, Clone, PartialEq)]
pub struct Bulk<T> {
    /// Die gelesenen Meldungen in der Reihenfolge der Sammlung.
    pub reports: Vec<T>,
    /// Abgelehnte Meldungen, höchstens die ersten 64.
    pub rejected: Vec<Rejected>,
    /// Wie viele Meldungen abgelehnt wurden.
    pub rejected_count: usize,
    /// Ob die Sammlung mehr Meldungen enthielt, als gelesen werden.
    pub truncated: bool,
}

/// Zerlegt eine Sammlung in einzelne Meldungen. Eine Zeile, die nicht mit
/// einem Leerzeichen beginnt, eröffnet eine Meldung; eingerückte Zeilen
/// setzen sie fort. Leere Zeilen trennen.
#[must_use]
pub fn split_reports(text: &str) -> Vec<String> {
    let mut reports: Vec<String> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let content = line.trim();
        if content.is_empty() {
            open = false;
            continue;
        }
        let continues = open && line.starts_with([' ', '\t']);
        match reports.last_mut() {
            Some(report) if continues => {
                // Überlange Meldungen wachsen nicht weiter; das Lesen lehnt
                // sie ohnehin ab.
                if report.len() <= MAX_REPORT_BYTES {
                    report.push(' ');
                    report.push_str(content);
                }
            }
            _ => {
                if reports.len() > MAX_REPORTS {
                    break;
                }
                reports.push(content.to_owned());
                open = true;
            }
        }
    }
    reports
}

fn parse_all<T>(text: &str, parse: impl Fn(&str) -> Result<T, WxError>) -> Bulk<T> {
    let mut bulk = Bulk {
        reports: Vec::new(),
        rejected: Vec::new(),
        rejected_count: 0,
        truncated: false,
    };
    for (index, raw) in split_reports(text).into_iter().enumerate() {
        if index >= MAX_REPORTS {
            bulk.truncated = true;
            break;
        }
        match parse(&raw) {
            Ok(report) => bulk.reports.push(report),
            Err(error) => {
                bulk.rejected_count += 1;
                if bulk.rejected.len() < MAX_REJECTED {
                    bulk.rejected.push(Rejected {
                        raw: raw.chars().take(MAX_REJECTED_CHARS).collect(),
                        error,
                    });
                }
            }
        }
    }
    bulk
}

/// Liest eine Sammlung von METAR und SPECI.
#[must_use]
pub fn parse_metars(text: &str) -> Bulk<Metar> {
    parse_all(text, Metar::parse)
}

/// Liest eine Sammlung von TAF.
#[must_use]
pub fn parse_tafs(text: &str) -> Bulk<Taf> {
    parse_all(text, Taf::parse)
}

#[cfg(test)]
mod tests {
    use super::{MAX_REPORTS, parse_metars, parse_tafs, split_reports};
    use crate::error::WxError;

    /// WX-001: Eine Zeile je Meldung, eingerückte Zeilen gehören zur
    /// Meldung davor; eine unlesbare Meldung verdirbt die anderen nicht.
    #[test]
    fn wx_001_collections_are_split_and_survive_bad_reports() {
        let text = "TAF EDDB 010500Z 0106/0206 20005KT 9999 SCT030\n  TEMPO 0110/0112 4000 RA\n\
                    \tBECMG 0118/0120 CAVOK\n\nKAPUTT\nTAF EDDH 010500Z 0106/0206 24010KT CAVOK\n";
        let reports = split_reports(text);
        assert_eq!(reports.len(), 3);
        assert!(reports[0].ends_with("TEMPO 0110/0112 4000 RA BECMG 0118/0120 CAVOK"));
        let tafs = parse_tafs(text);
        assert_eq!(tafs.reports.len(), 2);
        assert_eq!(tafs.reports[0].changes.len(), 2);
        assert_eq!(tafs.rejected_count, 1);
        assert_eq!(tafs.rejected[0].raw, "KAPUTT");
        assert_eq!(tafs.rejected[0].error, WxError::MissingStation);
        assert!(!tafs.truncated);

        // Eine eingerückte Zeile ohne Meldung davor ist eine eigene (und
        // unlesbare) Meldung, keine Fortsetzung über die Leerzeile hinweg.
        let orphan = split_reports("METAR EDDB 010650Z CAVOK\n\n  TEMPO 4000\n");
        assert_eq!(orphan.len(), 2);

        let metars = parse_metars("METAR EDDB 010650Z CAVOK\r\nMETAR EDDH 010650Z 9999\r\n");
        assert_eq!(metars.reports.len(), 2);
        assert_eq!(metars.reports[1].station, "EDDH");
        assert_eq!(parse_metars("").reports.len(), 0);
    }

    /// WX-001: Eine übergroße Antwort wird begrenzt gelesen.
    #[test]
    fn wx_001_oversized_collections_are_bounded() {
        let text = "METAR EDDB 010650Z CAVOK\n".repeat(MAX_REPORTS + 50);
        let metars = parse_metars(&text);
        assert_eq!(metars.reports.len(), MAX_REPORTS);
        assert!(metars.truncated);

        // Eine Meldung aus hunderttausend Folgezeilen wächst nicht
        // unbegrenzt und wird abgelehnt.
        let mut endless = String::from("TAF EDDB 010500Z 0106/0206 CAVOK\n");
        endless.push_str(&"  TEMPO 0110/0112 4000 RA\n".repeat(100_000));
        let tafs = parse_tafs(&endless);
        assert_eq!(tafs.reports.len(), 0);
        assert_eq!(tafs.rejected_count, 1);
        assert!(matches!(tafs.rejected[0].error, WxError::TooLong { .. }));
        assert!(tafs.rejected[0].raw.len() <= 120);
    }
}
