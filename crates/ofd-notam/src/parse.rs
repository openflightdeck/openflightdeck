//! Der Leser für den Wortlaut eines NOTAM nach ICAO Anhang 15.
//!
//! ```text
//! D4126/26 NOTAMN
//! Q) EDMM/QRRCA/IV/BO /W /000/045/5050N01051E002
//! A) EDMM B) 2612140700 C) 2612181500
//! D) DAILY 0700-1500
//! E) RESTRICTED AREA EDR95B (OHRDRUF B) ADDN ACTIVE.
//! F) GND G) 4500FT AMSL
//! ```
//!
//! Die Felder stehen in fester Reihenfolge. Der Leser sucht sie in dieser
//! Reihenfolge und nimmt eine Marke wie `D)` nur dort an, wo das Feld
//! stehen darf; ein „(BAUMHOLDER D) ADDN ACTIVE“ im Text ist kein Zeitplan.

use ofd_geo::VerticalLimit;
use ofd_units::{AltitudeAmsl, FlightLevel, HeightAgl};
use ofd_wx::UnixTime;

use crate::error::NotamError;
use crate::geometry::q_coordinate;
use crate::model::{
    Limit, Notam, NotamId, NotamKind, QLine, Scope, Traffic, Validity, ValidityEnd,
};
use crate::qcode::QCode;
use crate::schedule::Schedule;

/// Länger ist kein NOTAM. Die längsten echten sind Prüflisten mit einigen
/// tausend Zeichen.
pub const MAX_NOTAM_LENGTH: usize = 32_000;

/// So viele Ortskennungen stehen höchstens in Feld A.
pub const MAX_LOCATIONS: usize = 7;

/// Länger ist keine Höhengrenze in Feld F oder G.
const MAX_LIMIT_LENGTH: usize = 30;

/// Wo die Kopfzeile im Text steht und was sie sagt.
struct Header {
    id: NotamId,
    kind: NotamKind,
    /// Erstes Byte der Nummer.
    start: usize,
    /// Byte nach der Kopfzeile.
    end: usize,
}

impl Notam {
    /// Liest ein NOTAM aus seinem Wortlaut.
    ///
    /// Vor der Kopfzeile darf etwas stehen, etwa die Zeile „ORIGINAL NOTAM“
    /// oder eine öffnende Klammer; es wird überlesen. Fehlt die Q-Zeile,
    /// Feld A, B oder E, ist der Text kein NOTAM. Fehlt Feld C, bleibt das
    /// Ende offen ([`ValidityEnd::Unstated`]).
    pub fn parse(text: &str) -> Result<Self, NotamError> {
        if text.trim().is_empty() {
            return Err(NotamError::Empty);
        }
        if text.len() > MAX_NOTAM_LENGTH {
            return Err(NotamError::TooLong {
                length: text.len(),
                limit: MAX_NOTAM_LENGTH,
            });
        }
        let text = text.replace("\r\n", "\n").replace('\r', "\n");
        let header = find_header(&text).ok_or(NotamError::MissingHeader)?;
        let in_parentheses = text
            .get(..header.start)
            .is_some_and(|before| before.trim_end().ends_with('('));
        let mut end = text.trim_end().len();
        if in_parentheses && text.get(..end).is_some_and(|body| body.ends_with(')')) {
            end -= 1;
        }
        let raw = text
            .get(header.start..end)
            .ok_or(NotamError::MissingHeader)?
            .trim_end();
        let body = text.get(header.end..end).ok_or(NotamError::MissingHeader)?;

        let q_at = marker(body, 'Q', 0).ok_or(NotamError::MissingItem('Q'))?;
        let a_at = marker(body, 'A', q_at + 2).ok_or(NotamError::MissingItem('A'))?;
        let b_at = marker(body, 'B', a_at + 2).ok_or(NotamError::MissingItem('B'))?;
        let e_at = marker(body, 'E', b_at + 2).ok_or(NotamError::MissingItem('E'))?;
        let before_e = body.get(..e_at).unwrap_or_default();
        let c_at = marker(before_e, 'C', b_at + 2);
        let d_at = marker(before_e, 'D', c_at.unwrap_or(b_at) + 2);

        let field = |from: usize, to: usize| body.get(from + 2..to).unwrap_or_default().trim();
        let q = parse_q_line(field(q_at, a_at))?;
        let locations = parse_locations(field(a_at, b_at))?;
        let from = parse_time(field(b_at, c_at.or(d_at).unwrap_or(e_at)))
            .ok_or(NotamError::InvalidTime('B'))?;
        let until = match c_at {
            None => ValidityEnd::Unstated,
            Some(c_at) => {
                parse_end(field(c_at, d_at.unwrap_or(e_at))).ok_or(NotamError::InvalidTime('C'))?
            }
        };
        let schedule = d_at
            .map(|d_at| field(d_at, e_at))
            .filter(|raw| !raw.is_empty())
            .map(Schedule::parse);

        let after_e = body.get(e_at + 2..).unwrap_or_default();
        let (text_part, lower, upper) = match split_limits(after_e) {
            Some((text_part, lower, upper)) => (text_part, Some(lower), Some(upper)),
            None => (without_stray_parenthesis(after_e), None, None),
        };

        Ok(Self {
            id: header.id,
            kind: header.kind,
            q,
            locations,
            validity: Validity { from, until },
            schedule,
            text: text_part.trim().to_owned(),
            lower,
            upper,
            raw: raw.to_owned(),
        })
    }
}

/// Die Nummer des NOTAM, das diesen Text ersetzt hat, wenn der Dienst das
/// vor dem Wortlaut vermerkt („NOTAM REPLACED BY C2727/26“).
///
/// Ein so gekennzeichnetes NOTAM gilt nicht mehr; der Dienst liefert es
/// trotzdem noch eine Weile aus.
#[must_use]
pub fn replaced_by(text: &str) -> Option<NotamId> {
    const NOTE: &str = "NOTAM REPLACED BY";
    let before_header = match find_header(text) {
        Some(header) => text.get(..header.start)?,
        None => text,
    };
    let after = before_header.get(before_header.find(NOTE)? + NOTE.len()..)?;
    NotamId::parse(after.split_whitespace().next()?)
}

/// Sucht die Kopfzeile: Nummer, dann `NOTAMN`, `NOTAMR` oder `NOTAMC`.
fn find_header(text: &str) -> Option<Header> {
    let bytes = text.as_bytes();
    for start in 0..bytes.len() {
        if !bytes.get(start).is_some_and(u8::is_ascii_uppercase) {
            continue;
        }
        let at_word_start = start == 0
            || bytes
                .get(start - 1)
                .is_some_and(|b| b.is_ascii_whitespace() || *b == b'(');
        if !at_word_start {
            continue;
        }
        let Some(id) = text.get(start..start + 8).and_then(NotamId::parse) else {
            continue;
        };
        let rest = text.get(start + 8..)?;
        let word = rest.trim_start_matches(' ');
        let skipped = rest.len() - word.len();
        if skipped == 0 {
            continue;
        }
        let Some(kind_letter) = word.strip_prefix("NOTAM").and_then(|w| w.chars().next()) else {
            continue;
        };
        let mut end = start + 8 + skipped + 6;
        // Die Nummer des ersetzten oder aufgehobenen NOTAM auf derselben Zeile.
        let line_rest = text.get(end..)?.split('\n').next().unwrap_or_default();
        let referenced = line_rest.split_whitespace().next().and_then(NotamId::parse);
        let kind = match kind_letter {
            'N' => NotamKind::New,
            'R' => NotamKind::Replace(referenced),
            'C' => NotamKind::Cancel(referenced),
            _ => continue,
        };
        if referenced.is_some() && !matches!(kind, NotamKind::New) {
            let trimmed = line_rest.trim_start();
            end += line_rest.len() - trimmed.len() + 8;
        }
        return Some(Header {
            id,
            kind,
            start,
            end,
        });
    }
    None
}

/// Die Stelle der Marke `X)` ab `from`: am Anfang, nach Leerraum oder nach
/// einer Klammer.
fn marker(body: &str, letter: char, from: usize) -> Option<usize> {
    let bytes = body.as_bytes();
    let letter = u8::try_from(letter).ok()?;
    let mut index = from;
    while index + 1 < bytes.len() {
        if bytes.get(index) == Some(&letter)
            && bytes.get(index + 1) == Some(&b')')
            && (index == 0
                || bytes
                    .get(index - 1)
                    .is_some_and(|b| b.is_ascii_whitespace() || *b == b'('))
        {
            return Some(index);
        }
        index += 1;
    }
    None
}

fn parse_q_line(text: &str) -> Result<QLine, NotamError> {
    let fields: Vec<&str> = text.split('/').map(str::trim).collect();
    let (fir, code, traffic, purpose, scope, lower, upper, area) = match fields.as_slice() {
        [fir, code, traffic, purpose, scope, lower, upper, area] => {
            (fir, code, traffic, purpose, scope, lower, upper, Some(area))
        }
        [fir, code, traffic, purpose, scope, lower, upper] => {
            (fir, code, traffic, purpose, scope, lower, upper, None)
        }
        _ => return Err(NotamError::InvalidQLine),
    };
    if fir.len() != 4 || !fir.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(NotamError::InvalidQLine);
    }
    let code = QCode::parse(code).ok_or(NotamError::InvalidQLine)?;
    let mut read_traffic = Traffic::default();
    for letter in traffic.chars() {
        match letter {
            'I' => read_traffic.ifr = true,
            'V' => read_traffic.vfr = true,
            'K' => read_traffic.checklist = true,
            _ => return Err(NotamError::InvalidQLine),
        }
    }
    if purpose.len() > 4 || !purpose.bytes().all(|b| b.is_ascii_uppercase()) {
        return Err(NotamError::InvalidQLine);
    }
    let mut read_scope = Scope::default();
    for letter in scope.chars() {
        match letter {
            'A' => read_scope.aerodrome = true,
            'E' => read_scope.en_route = true,
            'W' => read_scope.warning = true,
            'K' => read_scope.checklist = true,
            _ => return Err(NotamError::InvalidQLine),
        }
    }
    let level = |text: &str| -> Result<u16, NotamError> {
        if text.len() == 3 && text.bytes().all(|b| b.is_ascii_digit()) {
            text.parse().map_err(|_| NotamError::InvalidQLine)
        } else {
            Err(NotamError::InvalidQLine)
        }
    };
    let (center, radius_nm) = match area {
        None | Some(&"") => (None, None),
        Some(area) => {
            let split = area.len().checked_sub(3).ok_or(NotamError::InvalidQLine)?;
            let (coordinate, radius) = area
                .split_at_checked(split)
                .ok_or(NotamError::InvalidQLine)?;
            let center = q_coordinate(coordinate).ok_or(NotamError::InvalidQLine)?;
            (Some(center), Some(level(radius)?))
        }
    };
    Ok(QLine {
        fir: (*fir).to_owned(),
        code,
        traffic: read_traffic,
        purpose: (*purpose).to_owned(),
        scope: read_scope,
        lower_fl: level(lower)?,
        upper_fl: level(upper)?,
        center,
        radius_nm,
    })
}

fn parse_locations(text: &str) -> Result<Vec<String>, NotamError> {
    let mut words: Vec<&str> = text.split_whitespace().collect();
    // Ein NOTAM in mehreren Teilen vermerkt das hinter den Kennungen:
    // `EDDF PART 1 OF 2`. Der Dienst liefert die Teile zusammengesetzt.
    let is_number = |word: &str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
    if let [.., "PART", part, "OF", parts] = words.as_slice()
        && is_number(part)
        && is_number(parts)
    {
        words.truncate(words.len() - 4);
    }
    let locations: Vec<String> = words.into_iter().map(str::to_owned).collect();
    let well_formed = |location: &String| {
        location.len() == 4
            && location
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    };
    if locations.is_empty() || locations.len() > MAX_LOCATIONS || !locations.iter().all(well_formed)
    {
        return Err(NotamError::MissingItem('A'));
    }
    Ok(locations)
}

/// Ein Zeitpunkt `YYMMDDHHMM` in UTC. Das Jahr zählt ab 2000. `2400` steht
/// für das Ende des Tages.
fn parse_time(text: &str) -> Option<UnixTime> {
    if text.len() != 10 || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number = |from: usize| -> Option<u8> { text.get(from..from + 2)?.parse().ok() };
    let year = 2000 + i64::from(number(0)?);
    let (month, day, hour, minute) = (number(2)?, number(4)?, number(6)?, number(8)?);
    if hour == 24 && minute == 0 {
        return UnixTime::from_civil(year, month, day, 0, 0).map(|time| time.plus_seconds(86_400));
    }
    UnixTime::from_civil(year, month, day, hour, minute)
}

fn parse_end(text: &str) -> Option<ValidityEnd> {
    if text == "PERM" {
        return Some(ValidityEnd::Permanent);
    }
    match text.strip_suffix("EST") {
        Some(time) => parse_time(time.trim_end()).map(ValidityEnd::Estimated),
        None => parse_time(text).map(ValidityEnd::At),
    }
}

/// Manche Einträge enden auf die schließende Klammer der Hülle, ohne dass
/// die öffnende mitgeliefert ist. Sie gehört nicht zum NOTAM.
fn without_stray_parenthesis(value: &str) -> &str {
    let trimmed = value.trim_end();
    match trimmed.strip_suffix(')') {
        Some(stripped) if trimmed.matches(')').count() > trimmed.matches('(').count() => stripped,
        _ => value,
    }
}

/// Trennt die Felder F und G vom Ende des Textes ab, wenn sie dort stehen.
fn split_limits(after_e: &str) -> Option<(&str, Limit, Limit)> {
    let trimmed = after_e.trim_end();
    let mut search_end = trimmed.len();
    // Von hinten: das letzte `F)`, hinter dem nur noch F und G stehen.
    while let Some(f_at) = trimmed.get(..search_end)?.rfind("F)") {
        search_end = f_at;
        let at_boundary = f_at == 0
            || trimmed
                .as_bytes()
                .get(f_at - 1)
                .is_some_and(u8::is_ascii_whitespace);
        if !at_boundary {
            continue;
        }
        let rest = trimmed.get(f_at + 2..)?;
        let Some(g_at) = marker(rest, 'G', 0) else {
            continue;
        };
        let lower = rest.get(..g_at)?.trim();
        let upper = without_stray_parenthesis(rest.get(g_at + 2..)?.trim());
        let plausible = |value: &str| {
            !value.is_empty() && value.len() <= MAX_LIMIT_LENGTH && !value.contains('\n')
        };
        if !plausible(lower) || !plausible(upper) {
            continue;
        }
        let at_line_start = f_at == 0 || trimmed.as_bytes().get(f_at - 1) == Some(&b'\n');
        let (lower, upper) = (parse_limit(lower), parse_limit(upper));
        // Mitten in einer Zeile zählt das Paar nur, wenn beide Grenzen
        // gelesen sind; sonst ist es Text, der zufällig so aussieht.
        if at_line_start || (lower.value.is_some() && upper.value.is_some()) {
            return Some((trimmed.get(..f_at)?, lower, upper));
        }
    }
    None
}

/// Liest eine Höhengrenze aus Feld F oder G.
///
/// Verstanden werden `GND` und `SFC`, `UNL`, Flugflächen (`FL100`) und Höhen
/// in Fuß oder Metern mit Bezug (`4500FT AMSL`, `300M AGL`). Eine Höhe ohne
/// Bezug bleibt ungelesen; der Leser rät keinen.
#[must_use]
pub fn parse_limit(raw: &str) -> Limit {
    let text = raw.trim().to_ascii_uppercase();
    let value = match text.as_str() {
        "GND" | "SFC" => Some(VerticalLimit::Ground),
        "UNL" => Some(VerticalLimit::Unlimited),
        _ => flight_level(&text).or_else(|| height(&text)),
    };
    Limit {
        raw: raw.trim().to_owned(),
        value,
    }
}

fn flight_level(text: &str) -> Option<VerticalLimit> {
    let digits = text.strip_prefix("FL")?.trim_start();
    if digits.len() != 3 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(VerticalLimit::FlightLevel(FlightLevel::new(
        digits.parse().ok()?,
    )))
}

fn height(text: &str) -> Option<VerticalLimit> {
    let split = text.find(|c: char| !c.is_ascii_digit())?;
    let (digits, rest) = text.split_at_checked(split)?;
    if digits.is_empty() || digits.len() > 6 {
        return None;
    }
    let value: f64 = digits.parse().ok()?;
    let mut words = rest.split_whitespace();
    let (unit, reference) = match (words.next()?, words.next(), words.next()) {
        (unit, Some(reference), None) => (unit, reference),
        // `4500FTAMSL` schreibt niemand, `4500 FT AMSL` schon; beides kommt
        // hier als Einheit und Bezug an. Alles andere bleibt ungelesen.
        _ => return None,
    };
    let in_feet = match unit {
        "FT" => true,
        "M" => false,
        _ => return None,
    };
    match reference {
        "AMSL" | "MSL" => {
            let altitude = if in_feet {
                AltitudeAmsl::from_ft(value)
            } else {
                AltitudeAmsl::from_m(value)
            };
            altitude.ok().map(VerticalLimit::Amsl)
        }
        "AGL" | "ASFC" => {
            let height = if in_feet {
                HeightAgl::from_ft(value)
            } else {
                HeightAgl::from_m(value)
            };
            height.ok().map(VerticalLimit::Agl)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use ofd_geo::VerticalLimit;
    use ofd_units::{AltitudeAmsl, FlightLevel, HeightAgl};
    use ofd_wx::UnixTime;

    use super::{MAX_NOTAM_LENGTH, parse_limit, replaced_by};
    use crate::error::NotamError;
    use crate::model::{Notam, NotamId, NotamKind, ValidityEnd};

    const RESTRICTED: &str = "D4126/26 NOTAMN\n\
        Q) EDMM/QRRCA/IV/BO /W /000/045/5050N01051E002\n\
        A) EDMM B) 2612140700 C) 2612181500\n\
        D) DAILY 0700-1500\n\
        E) RESTRICTED AREA EDR95B (OHRDRUF B) ADDN ACTIVE.\n\
        F) GND G) 4500FT AMSL";

    fn utc(year: i64, month: u8, day: u8, hour: u8, minute: u8) -> UnixTime {
        UnixTime::from_civil(year, month, day, hour, minute).unwrap()
    }

    /// NTM-001: Ein NOTAM mit allen Feldern.
    #[test]
    fn ntm_001_reads_all_items() {
        let notam = Notam::parse(RESTRICTED).unwrap();
        assert_eq!(notam.id.to_string(), "D4126/26");
        assert_eq!(notam.kind, NotamKind::New);
        assert_eq!(notam.q.fir, "EDMM");
        assert_eq!(notam.q.code.to_string(), "QRRCA");
        assert!(notam.q.traffic.ifr && notam.q.traffic.vfr && !notam.q.traffic.checklist);
        assert_eq!(notam.q.purpose, "BO");
        assert!(notam.q.scope.warning && !notam.q.scope.aerodrome && !notam.q.scope.en_route);
        assert_eq!((notam.q.lower_fl, notam.q.upper_fl), (0, 45));
        let (center, radius) = notam.q.bounded_area().unwrap();
        assert!((center.lat() - (50.0 + 50.0 / 60.0)).abs() < 1e-9);
        assert!((center.lon() - (10.0 + 51.0 / 60.0)).abs() < 1e-9);
        assert_eq!(radius, 2);
        assert_eq!(notam.locations, ["EDMM"]);
        assert_eq!(notam.validity.from, utc(2026, 12, 14, 7, 0));
        assert_eq!(
            notam.validity.until,
            ValidityEnd::At(utc(2026, 12, 18, 15, 0))
        );
        let schedule = notam.schedule.as_ref().unwrap();
        assert_eq!(schedule.raw(), "DAILY 0700-1500");
        assert!(schedule.is_read());
        assert_eq!(
            notam.text,
            "RESTRICTED AREA EDR95B (OHRDRUF B) ADDN ACTIVE."
        );
        assert_eq!(
            notam.lower.as_ref().unwrap().value,
            Some(VerticalLimit::Ground)
        );
        assert_eq!(
            notam.upper.as_ref().unwrap().value,
            Some(VerticalLimit::Amsl(AltitudeAmsl::from_ft(4500.0).unwrap()))
        );
        assert_eq!(notam.upper.as_ref().unwrap().raw, "4500FT AMSL");
        assert_eq!(notam.raw, RESTRICTED);
    }

    /// NTM-001: Ein „D)“ im Text ist kein Zeitplan, ein „F)“ mitten im Text
    /// keine Höhengrenze.
    #[test]
    fn ntm_001_markers_only_where_items_belong() {
        let notam = Notam::parse(
            "D4301/26 NOTAMN\nQ) EDGG/QRRCA/IV/BO /W /000/100/4939N00717E010\nA) EDGG B) \
             2612010600 C) 2612012200\nE) RESTRICTED AREA EDR116 (BAUMHOLDER D) ADDN ACTIVE.\nSEE \
             ITEM F) OF AIP ENR 5.1 AND TABLE G) FOR DETAILS OF THE AREA WHICH IS LONG.\nF) GND \
             G) FL100",
        )
        .unwrap();
        assert_eq!(notam.schedule, None);
        assert!(
            notam
                .text
                .starts_with("RESTRICTED AREA EDR116 (BAUMHOLDER D) ADDN ACTIVE.")
        );
        assert!(notam.text.ends_with("WHICH IS LONG."));
        assert_eq!(
            notam.upper.as_ref().unwrap().value,
            Some(VerticalLimit::FlightLevel(FlightLevel::new(100)))
        );
        // Ohne die letzte Zeile bleibt alles Text.
        let without = Notam::parse(
            "D4301/26 NOTAMN\nQ) EDGG/QRRCA/IV/BO /W /000/100/4939N00717E010\nA) EDGG B) \
             2612010600 C) 2612012200\nE) SEE ITEM F) OF AIP ENR 5.1 AND TABLE G) FOR DETAILS OF \
             THE AREA WHICH IS LONG.",
        )
        .unwrap();
        assert_eq!((without.lower, without.upper), (None, None));
        assert!(without.text.contains("ITEM F) OF AIP"));
    }

    /// NTM-001: Ersatz und Aufhebung nennen das betroffene NOTAM; eine
    /// Aufhebung hat kein Feld C.
    #[test]
    fn ntm_001_replacement_and_cancellation() {
        let replace = Notam::parse(
            "F3686/26 NOTAMR F3547/26\r\nQ) EDGG/QOLAS/IV/M  /E /000/017/4941N00908E001\r\nA) \
             EDGG B) 2611240743 C) 2612082359\r\nE) OBST LGT HIGH-TENSION LINE MAST 484103N \
             \r\n0090806E OUT OF SERVICE.",
        )
        .unwrap();
        let old = NotamId::parse("F3547/26").unwrap();
        assert_eq!(replace.kind, NotamKind::Replace(Some(old)));
        assert_eq!(replace.supersedes(), Some(old));
        assert!(!replace.is_cancellation());
        assert!(!replace.raw.contains('\r'));
        assert_eq!(replace.q.purpose, "M");

        let cancel = Notam::parse(
            "E4776/26 NOTAMC E4775/26\r\nQ) EDMM/QFPAK/IV/BO /A /000/999/5120N01223E005\r\nA) \
             EDXX B) 2611292147\r\nE) HELIPORT UKL 1 RESUMED NORMAL OPERATION.",
        )
        .unwrap();
        assert!(cancel.is_cancellation());
        assert_eq!(cancel.supersedes(), NotamId::parse("E4775/26"));
        assert_eq!(cancel.validity.until, ValidityEnd::Unstated);
        assert_eq!(cancel.validity.from, utc(2026, 11, 29, 21, 47));
        assert_eq!(cancel.text, "HELIPORT UKL 1 RESUMED NORMAL OPERATION.");
    }

    /// NTM-001: Dauerhaft, geschätzt und das Ende des Tages als `2400`.
    #[test]
    fn ntm_001_end_of_validity() {
        let with_end = |end: &str| {
            Notam::parse(&format!(
                "C0684/25 NOTAMN\nQ) EDGG/QNMXX/IV/BO /A /000/999/4913N00724E005\nA) EDRZ B) \
                 2502251200 C) {end}\nE) ZWEIBRUECKEN DVOR/DME ZWN RADIAL 081 USABLE."
            ))
        };
        assert_eq!(
            with_end("PERM").unwrap().validity.until,
            ValidityEnd::Permanent
        );
        assert_eq!(
            with_end("2611122359EST").unwrap().validity.until,
            ValidityEnd::Estimated(utc(2026, 11, 12, 23, 59))
        );
        assert_eq!(
            with_end("2611122359 EST").unwrap().validity.until,
            ValidityEnd::Estimated(utc(2026, 11, 12, 23, 59))
        );
        assert_eq!(
            with_end("2612312400").unwrap().validity.until,
            ValidityEnd::At(utc(2027, 1, 1, 0, 0))
        );
        for bad in [
            "2613011200",
            "2612011260",
            "261201120",
            "UFN",
            "2612321200",
            "",
        ] {
            assert_eq!(
                with_end(bad).unwrap_err(),
                NotamError::InvalidTime('C'),
                "{bad}"
            );
        }
    }

    /// NTM-001: Der Dienst liefert manche NOTAMs in einer Hülle; ersetzte
    /// sind als solche vermerkt.
    #[test]
    fn ntm_001_wrapped_wording() {
        let wrapped = "081204 EUECYIYN\r\nNOTAM REPLACED BY C2727/26\r\nORIGINAL NOTAM\r\n(C2032/26 \
                       NOTAMN\r\nQ) EDMM/QPOCH/I /NBO/A /000/999/4805N01117E005\r\nA) EDMO B) \
                       2606050600 C) 2606191600EST\r\nD) MON-FRI 0600-1600\r\nE) OCA(H) VALUES \
                       RAISED.\r\nMARKED AND LIGHTED.)";
        let notam = Notam::parse(wrapped).unwrap();
        assert_eq!(notam.id.to_string(), "C2032/26");
        assert!(notam.q.traffic.ifr_only());
        assert_eq!(notam.schedule.as_ref().unwrap().raw(), "MON-FRI 0600-1600");
        assert_eq!(notam.text, "OCA(H) VALUES RAISED.\nMARKED AND LIGHTED.");
        assert!(notam.raw.starts_with("C2032/26 NOTAMN"));
        assert!(notam.raw.ends_with("LIGHTED."));
        assert_eq!(replaced_by(wrapped), NotamId::parse("C2727/26"));

        let original = "ORIGINAL NOTAM\n(E3168/26 NOTAMN\nQ) EDMM/QOBCE/IV/M  \
                        /AE/000/004/5149N01212E001\nA) EDXX B) 2608040500 C) 2611022359EST\nE) \
                        CRANE 151M SW ROOF HELIPORT. ELEV 311FT/147FT AGL.\nDAY AND NIGHT \
                        MARKED.\nF) GND G) 394FT AGL)";
        let notam = Notam::parse(original).unwrap();
        assert!(notam.q.scope.aerodrome && notam.q.scope.en_route);
        assert_eq!(
            notam.upper.as_ref().unwrap().value,
            Some(VerticalLimit::Agl(HeightAgl::from_ft(394.0).unwrap()))
        );
        assert_eq!(replaced_by(original), None);
        assert_eq!(replaced_by(RESTRICTED), None);
        // Ein Verweis im Text ist kein Vermerk des Dienstes.
        assert_eq!(
            replaced_by(
                "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /000/999/5002N00834E005\nA) EDDF B) \
                 2601010000 C) PERM\nE) THIS NOTAM REPLACED BY A0002/26 LATER."
            ),
            None
        );
    }

    /// NTM-001: Ein NOTAM in mehreren Teilen, vom Dienst zusammengesetzt,
    /// und eine schließende Klammer ohne öffnende.
    #[test]
    fn ntm_001_parts_and_stray_parenthesis() {
        let notam = Notam::parse(
            "A5844/26 NOTAMN Q) EDGG/QPOCH/I /NBO/A /000/999/5002N00834E005 A) EDDF  PART 1 OF \
             2  B) 2611120628  C) 2702122359EST  E) OCA(H) VALUES RAISED AS FOLLOWS: \nLPV APCH \
             Z RWY 07L: A 1057 \n(753),B-D 1084 (780)FT. END PART 2 OF 2",
        )
        .unwrap();
        assert_eq!(notam.locations, ["EDDF"]);
        assert_eq!(
            notam.validity.until,
            ValidityEnd::Estimated(utc(2027, 2, 12, 23, 59))
        );
        assert!(notam.text.ends_with("END PART 2 OF 2"));

        let stray = Notam::parse(
            "M3164/26 NOTAMN\r\nQ) EDWW/QWULW/IV/BO /AW/000/010/5432N00908E002\r\nA) EDXJ B) \
             2610010000 C) 2612312359\r\nD) MON-THU 0000-2359, FRI 0500-1100\r\nE) UAS OPERATION \
             2NM RADIUS CENTERED ON 543150N 0090827E \r\nHUSUM-SCHWESING (46.3NM NNE NORDHOLZ NDB \
             NOR)\r\nF) GND G) 394FT AGL)",
        )
        .unwrap();
        assert_eq!(stray.upper.as_ref().unwrap().raw, "394FT AGL");
        assert!(stray.text.ends_with("NDB NOR)"));
        // Eine Klammer, die zum Text gehört, bleibt.
        let balanced = Notam::parse(
            "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /000/999/5002N00834E005\nA) EDDF B) \
             2601010000 C) PERM\nE) TWY N CLSD (WIP)",
        )
        .unwrap();
        assert_eq!(balanced.text, "TWY N CLSD (WIP)");
        for bad in ["EDDF PART 1 OF", "EDDF PART X OF 2", "PART 1 OF 2"] {
            assert_eq!(
                Notam::parse(&format!(
                    "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /000/999/5002N00834E005\nA) {bad} \
                     B) 2601010000 C) PERM\nE) X."
                ))
                .unwrap_err(),
                NotamError::MissingItem('A'),
                "{bad}"
            );
        }
    }

    /// NTM-001: Eine Prüfliste, mit Feld E auf der Zeile von Feld C.
    #[test]
    fn ntm_001_checklist_on_one_line() {
        let notam = Notam::parse(
            "C4293/26 NOTAMR C3890/26 \nQ) EDXX/QKKKK/K /K /K /000/999/5123N01019E999 \nA) EDGG \
             EDMM EDWW B) 2610010641 C) 2611010641EST E) CHECKLIST \nYEAR=2025 0303 0683 \n",
        )
        .unwrap();
        assert!(notam.q.code.is_checklist());
        assert!(notam.q.traffic.checklist && notam.q.scope.checklist);
        assert_eq!(notam.locations, ["EDGG", "EDMM", "EDWW"]);
        assert_eq!(notam.q.bounded_area(), None);
        assert_eq!(notam.q.radius_nm, Some(999));
        assert!(notam.text.starts_with("CHECKLIST"));
    }

    /// NTM-001: Was kein NOTAM ist, wird abgelehnt, mit Grund.
    #[test]
    fn ntm_001_rejects_what_is_not_a_notam() {
        assert_eq!(Notam::parse("  \n"), Err(NotamError::Empty));
        assert_eq!(
            Notam::parse(&"A".repeat(MAX_NOTAM_LENGTH + 1)),
            Err(NotamError::TooLong {
                length: MAX_NOTAM_LENGTH + 1,
                limit: MAX_NOTAM_LENGTH
            })
        );
        assert_eq!(
            Notam::parse("METAR EDDB 010650Z 17007KT 4600 BR OVC026 01/M00 Q1029"),
            Err(NotamError::MissingHeader)
        );
        assert_eq!(
            Notam::parse("!DCA 12/045 DCA RWY 01/19 CLSD 2612011200-2612011800"),
            Err(NotamError::MissingHeader)
        );
        let cases = [
            (
                "A0001/26 NOTAMN\nA) EDDF B) 2601010000 C) PERM\nE) X.",
                NotamError::MissingItem('Q'),
            ),
            (
                "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /000/999/5002N00834E005\nB) 2601010000 \
                 C) PERM\nE) X.",
                NotamError::MissingItem('A'),
            ),
            (
                "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /000/999/5002N00834E005\nA) EDDF C) \
                 PERM\nE) X.",
                NotamError::MissingItem('B'),
            ),
            (
                "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /000/999/5002N00834E005\nA) EDDF B) \
                 2601010000 C) PERM",
                NotamError::MissingItem('E'),
            ),
            (
                "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /000/999/5002N00834E005\nA) FRANKFURT \
                 B) 2601010000 C) PERM\nE) X.",
                NotamError::MissingItem('A'),
            ),
            (
                "M1239/26 NOTAMN Q) DGFC/QKKKK/IV/NBO/A/000/999/4025N00404W999 A) EDXJ B) \
                 2604018000 C) 2605018000 E) CHECKLIST YEAR=2026 0261",
                NotamError::InvalidTime('B'),
            ),
            (
                "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /000\nA) EDDF B) 2601010000 C) PERM\nE) X.",
                NotamError::InvalidQLine,
            ),
            (
                "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /000/999/5002N00834E05\nA) EDDF B) \
                 2601010000 C) PERM\nE) X.",
                NotamError::InvalidQLine,
            ),
            (
                "A0001/26 NOTAMN\nQ) EDGG/FAXX/IV/NBO/A /000/999/5002N00834E005\nA) EDDF B) \
                 2601010000 C) PERM\nE) X.",
                NotamError::InvalidQLine,
            ),
            (
                "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IX/NBO/A /000/999/5002N00834E005\nA) EDDF B) \
                 2601010000 C) PERM\nE) X.",
                NotamError::InvalidQLine,
            ),
            (
                "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A /00/999/5002N00834E005\nA) EDDF B) \
                 2601010000 C) PERM\nE) X.",
                NotamError::InvalidQLine,
            ),
        ];
        for (text, error) in cases {
            assert_eq!(Notam::parse(text).unwrap_err(), error, "{text}");
        }
    }

    /// NTM-001: Eine Q-Zeile ohne Koordinate ist zulässig; das Gebiet ist
    /// dann nicht umgrenzt.
    #[test]
    fn ntm_001_q_line_without_area() {
        let notam = Notam::parse(
            "A0001/26 NOTAMN\nQ) EDGG/QFAXX/IV/NBO/A/000/999\nA) EDDF B) 2601010000 C) PERM\nE) \
             X.",
        )
        .unwrap();
        assert_eq!((notam.q.center, notam.q.radius_nm), (None, None));
    }

    /// NTM-001: Höhengrenzen mit Bezug; ohne Bezug bleibt der Wortlaut.
    #[test]
    fn ntm_001_vertical_limits() {
        let value = |raw: &str| parse_limit(raw).value;
        assert_eq!(value("GND"), Some(VerticalLimit::Ground));
        assert_eq!(value("SFC"), Some(VerticalLimit::Ground));
        assert_eq!(value("UNL"), Some(VerticalLimit::Unlimited));
        assert_eq!(
            value("FL065"),
            Some(VerticalLimit::FlightLevel(FlightLevel::new(65)))
        );
        assert_eq!(
            value("1800FT AMSL"),
            Some(VerticalLimit::Amsl(AltitudeAmsl::from_ft(1800.0).unwrap()))
        );
        assert_eq!(
            value("1800 FT AMSL"),
            Some(VerticalLimit::Amsl(AltitudeAmsl::from_ft(1800.0).unwrap()))
        );
        assert_eq!(
            value("990FT AGL"),
            Some(VerticalLimit::Agl(HeightAgl::from_ft(990.0).unwrap()))
        );
        assert_eq!(
            value("300M AGL"),
            Some(VerticalLimit::Agl(HeightAgl::from_m(300.0).unwrap()))
        );
        assert_eq!(
            value("600M AMSL"),
            Some(VerticalLimit::Amsl(AltitudeAmsl::from_m(600.0).unwrap()))
        );
        for unread in [
            "4500FT",
            "4500",
            "FL65",
            "FL1000",
            "4500FT QNH",
            "ABOVE 4500FT AMSL",
            "",
        ] {
            let limit = parse_limit(unread);
            assert_eq!(limit.value, None, "{unread}");
            assert_eq!(limit.raw, unread);
        }
    }
}
