//! Mitschnitte eines Empfängers lesen und abspielen.
//!
//! Ein Mitschnitt ist eine Textdatei mit einer Zeile je Datagramm oder
//! Satz: Sekunden seit Beginn, die Art (`gdl90` oder `nmea`) und der
//! Inhalt, bei GDL90 in Hexadezimalziffern. Zeilen mit `#` sind
//! Kommentare.
//!
//! ```text
//! 0.000 gdl90 7E00810170620000AF8C7E
//! 0.000 nmea $PFLAU,4,1,2,1,0,,0,,,*48
//! ```
//!
//! Wer Mitschnitte schreibt, darf Ziele mit `NoTrack` nicht hineinschreiben
//! (siehe [`crate::Traffic`]).

use std::fmt;
use std::time::Duration;

use crate::targets::Traffic;

/// Größer ist kein Mitschnitt, den diese Crate liest: eine Stunde mit
/// hundert Zeilen je Sekunde.
pub const MAX_RECORDS: usize = 360_000;

/// Der Inhalt einer Zeile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Payload {
    /// Ein GDL90-Datagramm.
    Gdl90(Vec<u8>),
    /// Ein NMEA-Satz.
    Nmea(String),
}

/// Eine Zeile eines Mitschnitts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    /// Zeit seit Beginn des Mitschnitts.
    pub time: Duration,
    /// Was empfangen wurde.
    pub payload: Payload,
}

/// Warum sich ein Mitschnitt nicht lesen ließ.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureError {
    /// Die Zeile, ab 1 gezählt.
    pub line: usize,
    /// Was an ihr nicht stimmt.
    pub reason: &'static str,
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Zeile {} des Mitschnitts: {}", self.line, self.reason)
    }
}

impl std::error::Error for CaptureError {}

fn hex(text: &str) -> Option<Vec<u8>> {
    if text.is_empty() || !text.len().is_multiple_of(2) || !text.is_ascii() {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| {
            text.get(at..at + 2)
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
        })
        .collect()
}

/// Liest einen Mitschnitt.
///
/// # Errors
///
/// [`CaptureError`] mit der ersten Zeile, die sich nicht lesen ließ. Ob
/// der Inhalt der Zeilen gültiges GDL90 oder NMEA ist, zeigt sich erst
/// beim Abspielen.
pub fn parse_capture(text: &str) -> Result<Vec<Record>, CaptureError> {
    let mut records = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let error = |reason| CaptureError {
            line: index + 1,
            reason,
        };
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if records.len() >= MAX_RECORDS {
            return Err(error("Der Mitschnitt ist zu lang."));
        }
        let mut parts = line.splitn(3, ' ');
        let time = parts
            .next()
            .filter(|text| text.len() <= 16)
            .and_then(|text| text.parse::<f64>().ok())
            .filter(|seconds| seconds.is_finite() && (0.0..=1.0e9).contains(seconds))
            .ok_or_else(|| error("Die Zeit fehlt oder ist keine."))?;
        let kind = parts.next().ok_or_else(|| error("Die Art fehlt."))?;
        let content = parts
            .next()
            .map(str::trim)
            .ok_or_else(|| error("Der Inhalt fehlt."))?;
        let payload = match kind {
            "gdl90" => Payload::Gdl90(
                hex(content).ok_or_else(|| error("Der Inhalt ist nicht hexadezimal."))?,
            ),
            "nmea" => Payload::Nmea(content.to_owned()),
            _ => return Err(error("Die Art ist weder gdl90 noch nmea.")),
        };
        records.push(Record {
            time: Duration::from_secs_f64(time),
            payload,
        });
    }
    Ok(records)
}

impl Traffic {
    /// Nimmt eine Zeile eines Mitschnitts auf, als wäre sie zu ihrer Zeit
    /// empfangen worden. Was sich nicht lesen lässt, zählt als abgelehnt.
    pub fn ingest_record(&mut self, record: &Record) {
        match &record.payload {
            Payload::Gdl90(datagram) => {
                self.ingest_gdl90(datagram, record.time);
            }
            Payload::Nmea(line) => {
                // Der Fehler ist im Zustand des Empfängers gezählt.
                let _ = self.ingest_nmea(line, record.time);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{Payload, parse_capture};

    /// TRF-001: Ein Mitschnitt wird Zeile für Zeile gelesen; kaputte
    /// Zeilen werden mit ihrer Nummer abgelehnt.
    #[test]
    fn trf_001_capture_files_are_read_line_by_line() {
        let records = parse_capture(
            "# Kommentar\n\n0.000 gdl90 7E00810170620000AF8C7E\n1.250 nmea $PFLAU,4,1,2,1,0,,0,,,*48\n",
        )
        .unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(records[0].time, Duration::ZERO);
        assert!(matches!(&records[0].payload, Payload::Gdl90(bytes) if bytes.len() == 11));
        assert_eq!(records[1].time, Duration::from_millis(1250));
        assert_eq!(
            records[1].payload,
            Payload::Nmea("$PFLAU,4,1,2,1,0,,0,,,*48".to_owned())
        );
        for (text, line) in [
            ("x gdl90 7E7E", 1),
            ("-1 gdl90 7E7E", 1),
            ("NaN gdl90 7E7E", 1),
            ("0.0", 1),
            ("0.0 gdl90", 1),
            ("0.0 gdl90 7E7", 1),
            ("0.0 gdl90 ZZ", 1),
            ("0.0 gdl90 ÄÄ", 1),
            ("# gut\n0.0 nmea $X\n0.0 udp 7E", 3),
        ] {
            assert_eq!(parse_capture(text).unwrap_err().line, line, "{text}");
        }
        assert!(parse_capture("").unwrap().is_empty());
    }
}
