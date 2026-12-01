//! Was METAR und TAF am Anfang gemeinsam haben, und die Grenzen, die das
//! Lesen gegen unsinnige Eingaben schützen.

use crate::error::WxError;
use crate::time::DayTime;

/// Länger ist keine Meldung. Echte METAR bleiben unter 500 Bytes, lange
/// TAF unter 2000.
pub(crate) const MAX_REPORT_BYTES: usize = 4096;

/// So viele unbekannte Gruppen werden je Meldung festgehalten; weitere
/// werden nur gezählt.
pub(crate) const MAX_UNKNOWN_GROUPS: usize = 32;

/// So lang darf eine festgehaltene unbekannte Gruppe sein; der Rest wird
/// abgeschnitten.
const MAX_UNKNOWN_CHARS: usize = 24;

/// Zerlegt den Text einer Meldung in Gruppen. Das Endezeichen `=` fällt
/// weg.
pub(crate) fn groups(text: &str) -> Result<Vec<&str>, WxError> {
    if text.len() > MAX_REPORT_BYTES {
        return Err(WxError::TooLong {
            length: text.len(),
            limit: MAX_REPORT_BYTES,
        });
    }
    let tokens: Vec<&str> = text
        .split_whitespace()
        .map(|token| token.trim_end_matches('='))
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return Err(WxError::Empty);
    }
    Ok(tokens)
}

/// Ob `token` die Kennung einer Station sein kann: vier Zeichen, Buchstaben
/// und Ziffern, vorn ein Buchstabe.
pub(crate) fn is_station(token: &str) -> bool {
    token.len() == 4
        && token
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
        && token.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
}

/// Liest die Zeit einer Meldung wie `010650Z`.
pub(crate) fn parse_report_time(token: &str) -> Option<DayTime> {
    let time = DayTime::parse_ddhhmm(token.strip_suffix('Z')?)?;
    (time.hour() <= 23).then_some(time)
}

/// Hält eine unbekannte Gruppe fest, gekürzt und in begrenzter Zahl.
pub(crate) fn note_unknown(unknown: &mut Vec<String>, token: &str) {
    if unknown.len() < MAX_UNKNOWN_GROUPS {
        unknown.push(token.chars().take(MAX_UNKNOWN_CHARS).collect());
    }
}

const COLOUR_CODES: [&str; 9] = [
    "BLACK", "BLU+", "BLU", "WHT", "GRN", "YLO1", "YLO2", "YLO", "AMB",
];

/// Ob `token` ein Farbcode militärischer Plätze ist (`BLU`, `WHT`, `GRN`,
/// `YLO1`, `AMB`, `RED`, `BLACK`), auch mehrere aneinander wie `BLU+BLU+`
/// oder `BLACKRED`. Die Farbcodes fassen Sicht und Wolken nach
/// militärischen Stufen zusammen und werden hier nicht ausgewertet.
pub(crate) fn is_colour_code(token: &str) -> bool {
    let mut rest = token;
    if rest.is_empty() {
        return false;
    }
    while !rest.is_empty() {
        let Some(after) = COLOUR_CODES
            .iter()
            .chain(std::iter::once(&"RED"))
            .find_map(|code| rest.strip_prefix(code))
        else {
            return false;
        };
        rest = after;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::{groups, is_colour_code, is_station, note_unknown, parse_report_time};
    use crate::error::WxError;

    /// WX-001: Kennung, Zeit und Farbcodes werden streng erkannt.
    #[test]
    fn wx_001_header_parts_are_recognised_strictly() {
        for text in ["EDDB", "ETNL", "LFSB", "K1V4"] {
            assert!(is_station(text), "{text}");
        }
        for text in ["", "EDD", "EDDBB", "eddb", "1DDB", "ED B", "EDDÄ"] {
            assert!(!is_station(text), "{text}");
        }
        assert!(parse_report_time("010650Z").is_some());
        for text in ["010650", "012400Z", "0106Z", "010650z", "320650Z", "Z"] {
            assert!(parse_report_time(text).is_none(), "{text}");
        }
        for text in [
            "BLU", "BLU+", "BLU+BLU+", "WHT", "GRN", "YLO", "YLO1", "YLO2", "AMB", "RED",
            "BLACKRED", "BLACKBLU",
        ] {
            assert!(is_colour_code(text), "{text}");
        }
        for text in ["", "BL", "BLUE", "REDS", "RA", "BR", "GREEN", "YLO3"] {
            assert!(!is_colour_code(text), "{text}");
        }
    }

    /// WX-001: Leere und überlange Texte werden abgelehnt, das Endezeichen
    /// fällt weg, unbekannte Gruppen bleiben begrenzt.
    #[test]
    fn wx_001_input_is_bounded() {
        assert_eq!(groups("  \n "), Err(WxError::Empty));
        assert_eq!(groups("="), Err(WxError::Empty));
        assert!(matches!(
            groups(&"A ".repeat(3000)),
            Err(WxError::TooLong { .. })
        ));
        assert_eq!(groups("EDDB 010650Z Q1028=").unwrap().len(), 3);

        let mut unknown = Vec::new();
        for _ in 0..100 {
            note_unknown(&mut unknown, &"X".repeat(500));
        }
        assert_eq!(unknown.len(), 32);
        assert!(unknown.iter().all(|group| group.len() == 24));
    }
}
