//! Die Antwort des NOTAM-Dienstes der FAA (NMS) als Einträge der
//! NOTAM-Datei.
//!
//! Der Dienst liefert zu jedem NOTAM einzelne Felder und den Wortlaut nach
//! ICAO. Übernommen wird der Wortlaut; die einzelnen Felder des Dienstes
//! sind stellenweise falsch getrennt (ein „D)“ im Text landet im Zeitplan)
//! und dienen hier nur für die herausgebende Stelle und den Zeitpunkt der
//! letzten Änderung.
//!
//! Die Geometrie des Dienstes ist der Kreis der Q-Zeile als Vieleck und
//! bringt nichts, was nicht im Wortlaut steht; sie wird nicht gelesen.

use ofd_wx::UnixTime;
use serde::Deserialize;

use crate::error::NotamError;
use crate::file::{MAX_FILE_BYTES, MAX_NOTAMS, NotamRecord};

/// Was aus einer Antwort des Dienstes übernommen wurde.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NmsResponse {
    /// Die NOTAMs im Wortlaut.
    pub records: Vec<NotamRecord>,
    /// Einträge ohne Wortlaut nach ICAO; sie fehlen in `records`.
    pub without_wording: usize,
}

#[derive(Deserialize)]
struct Response {
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    data: Option<Data>,
}

#[derive(Deserialize)]
struct Data {
    #[serde(default)]
    geojson: Vec<Feature>,
}

#[derive(Deserialize)]
struct Feature {
    properties: Properties,
}

#[derive(Deserialize)]
struct Properties {
    #[serde(rename = "coreNOTAMData")]
    core: Core,
}

#[derive(Deserialize)]
struct Core {
    #[serde(default)]
    notam: Fields,
    #[serde(rename = "notamTranslation", default)]
    translations: Vec<Translation>,
}

#[derive(Deserialize, Default)]
struct Fields {
    #[serde(rename = "accountId", default)]
    account: Option<String>,
    #[serde(rename = "lastUpdated", default)]
    updated: Option<String>,
}

#[derive(Deserialize)]
struct Translation {
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(rename = "formattedText", default)]
    text: Option<String>,
}

/// Liest eine Antwort des Dienstes im Format `GEOJSON`.
///
/// Eine Antwort, deren `status` nicht `Success` ist, ist ein Fehler: Sonst
/// sähe eine abgelehnte Abfrage aus wie ein Gebiet ohne NOTAMs.
pub fn read_nms(json: &str) -> Result<NmsResponse, NotamError> {
    if json.len() > MAX_FILE_BYTES {
        return Err(NotamError::InvalidFile(format!(
            "{} Bytes, zulässig sind {MAX_FILE_BYTES}",
            json.len()
        )));
    }
    let response: Response =
        serde_json::from_str(json).map_err(|error| NotamError::InvalidFile(error.to_string()))?;
    if response.status.as_deref() != Some("Success") {
        return Err(NotamError::InvalidFile(format!(
            "der Dienst meldet den Status {}",
            response.status.as_deref().unwrap_or("(keiner)")
        )));
    }
    let data = response
        .data
        .ok_or_else(|| NotamError::InvalidFile("die Antwort hat keine Daten".to_owned()))?;
    let mut read = NmsResponse::default();
    for feature in data.geojson.into_iter().take(MAX_NOTAMS) {
        let core = feature.properties.core;
        let wording = core
            .translations
            .into_iter()
            .find(|translation| translation.kind.as_deref() == Some("ICAO"))
            .and_then(|translation| translation.text)
            .filter(|text| !text.trim().is_empty());
        let Some(text) = wording else {
            read.without_wording += 1;
            continue;
        };
        read.records.push(NotamRecord {
            text: text.replace("\r\n", "\n"),
            updated: core
                .notam
                .updated
                .as_deref()
                .and_then(iso_time)
                .map(UnixTime::as_seconds),
            office: core.notam.account.filter(|account| !account.is_empty()),
        });
    }
    Ok(read)
}

/// Ein Zeitpunkt wie `2026-11-26T14:07:00.000Z`. Nur UTC, also mit `Z`.
fn iso_time(text: &str) -> Option<UnixTime> {
    let (date, time) = text.strip_suffix('Z')?.split_once('T')?;
    let mut date = date.split('-');
    let year: i64 = date.next()?.parse().ok()?;
    let month: u8 = date.next()?.parse().ok()?;
    let day: u8 = date.next()?.parse().ok()?;
    if date.next().is_some() {
        return None;
    }
    let mut time = time.split(':');
    let hour: u8 = time.next()?.parse().ok()?;
    let minute: u8 = time.next()?.parse().ok()?;
    let seconds = time.next().unwrap_or("0");
    if time.next().is_some() {
        return None;
    }
    let whole_seconds: i64 = seconds.split('.').next()?.parse().ok()?;
    if !(0..=60).contains(&whole_seconds) {
        return None;
    }
    UnixTime::from_civil(year, month, day, hour, minute).map(|at| at.plus_seconds(whole_seconds))
}

#[cfg(test)]
mod tests {
    use ofd_wx::UnixTime;

    use super::{iso_time, read_nms};
    use crate::error::NotamError;

    /// NTM-001: Zeitpunkte des Dienstes.
    #[test]
    fn ntm_001_nms_times() {
        let at = UnixTime::from_civil(2026, 11, 26, 14, 7).unwrap();
        assert_eq!(iso_time("2026-11-26T14:07:00.000Z"), Some(at));
        assert_eq!(iso_time("2026-11-26T14:07:30Z"), Some(at.plus_seconds(30)));
        assert_eq!(iso_time("2026-11-26T14:07Z"), Some(at));
        for bad in [
            "",
            "2026-11-26",
            "2026-11-26T14:07:00",
            "2026-11-26T14:07:00+01:00",
            "2026-13-26T14:07:00Z",
            "2026-11-26T25:07:00Z",
            "2026-11-26T14:07:99Z",
            "2026-11-26-01T14:07:00Z",
        ] {
            assert_eq!(iso_time(bad), None, "{bad}");
        }
    }

    /// NTM-001: Eine abgelehnte Abfrage ist ein Fehler, keine leere Liste.
    #[test]
    fn ntm_001_nms_error_is_not_empty() {
        assert!(matches!(
            read_nms(r#"{"status":"Failure","errors":[{"message":"Radius must be"}]}"#),
            Err(NotamError::InvalidFile(detail)) if detail.contains("Failure")
        ));
        assert!(matches!(
            read_nms(r#"{"data":{"geojson":[]}}"#),
            Err(NotamError::InvalidFile(_))
        ));
        assert!(matches!(
            read_nms(r#"{"status":"Success"}"#),
            Err(NotamError::InvalidFile(_))
        ));
        assert!(matches!(
            read_nms("<html>"),
            Err(NotamError::InvalidFile(_))
        ));
        let empty = read_nms(r#"{"status":"Success","data":{"geojson":[]}}"#).unwrap();
        assert!(empty.records.is_empty());
        assert_eq!(empty.without_wording, 0);
    }
}
