//! METAR und SPECI lesen.
//!
//! Gelesen wird, was für den Sichtflug zählt: Station, Zeit, Wind, Sicht,
//! Wetter, Wolken, Temperatur, Taupunkt und QNH. Trend und Bemerkungen
//! bleiben im Wortlaut. Was der Leser nicht kennt, steht unter
//! [`Metar::unknown`]; verworfen oder geraten wird nichts.

use std::time::Duration;

use ofd_units::Qnh;

use crate::category::FlightCategory;
use crate::conditions::{Conditions, Taken, Weather, is_missing_group, take_group};
use crate::error::WxError;
use crate::header::{groups, is_colour_code, is_station, note_unknown, parse_report_time};
use crate::time::{DayTime, UnixTime};

/// Ab diesem Alter gilt ein METAR als veraltet und wird so gekennzeichnet.
/// METAR erscheinen halbstündlich oder stündlich; nach 90 Minuten fehlt
/// mindestens eine Meldung.
pub const METAR_STALE_AFTER: Duration = Duration::from_secs(90 * 60);

/// Ob die Meldung planmäßig oder außer der Reihe kam.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReportKind {
    /// Planmäßige Meldung.
    Metar,
    /// Sondermeldung bei einer wesentlichen Änderung.
    Speci,
}

/// Ein gelesenes METAR.
#[derive(Debug, Clone, PartialEq)]
pub struct Metar {
    /// Der Wortlaut, wie er gelesen wurde.
    pub raw: String,
    /// Planmäßig oder Sondermeldung.
    pub kind: ReportKind,
    /// ICAO-Kennung der Station.
    pub station: String,
    /// Tag und Uhrzeit der Beobachtung in UTC.
    pub time: DayTime,
    /// Automatisch erzeugt, ohne Beobachter (`AUTO`).
    pub auto: bool,
    /// Berichtigte Meldung (`COR`).
    pub corrected: bool,
    /// Die Meldung fehlt (`NIL`).
    pub nil: bool,
    /// Wind, Sicht, Wetter und Wolken.
    pub conditions: Conditions,
    /// Wetter der letzten Stunde, das inzwischen aufgehört hat (`RERA`).
    pub recent_weather: Vec<Weather>,
    /// Temperatur in Grad Celsius.
    pub temperature_c: Option<i16>,
    /// Taupunkt in Grad Celsius.
    pub dew_point_c: Option<i16>,
    /// QNH.
    pub qnh: Option<Qnh>,
    /// Der Trend im Wortlaut (`NOSIG`, `TEMPO 4000 BR BKN008`).
    pub trend: Option<String>,
    /// Die Bemerkungen nach `RMK` im Wortlaut.
    pub remarks: Option<String>,
    /// Gruppen, die der Leser nicht kennt.
    pub unknown: Vec<String>,
}

impl Metar {
    /// Liest ein METAR oder SPECI.
    ///
    /// # Errors
    ///
    /// [`WxError`], wenn der Text leer oder zu lang ist oder Station oder
    /// Zeit fehlen. Unbekannte Gruppen sind kein Fehler.
    pub fn parse(text: &str) -> Result<Self, WxError> {
        let tokens = groups(text)?;
        let mut rest = tokens.iter().copied().peekable();

        let mut kind = ReportKind::Metar;
        let mut corrected = false;
        match rest.peek().copied() {
            Some("METAR") => {
                rest.next();
            }
            Some("SPECI") => {
                kind = ReportKind::Speci;
                rest.next();
            }
            _ => {}
        }
        if rest.peek().copied() == Some("COR") {
            corrected = true;
            rest.next();
        }
        let station = rest
            .next()
            .filter(|token| is_station(token))
            .ok_or(WxError::MissingStation)?;
        let time = rest
            .next()
            .and_then(parse_report_time)
            .ok_or(WxError::MissingTime)?;

        let mut metar = Self {
            raw: tokens.join(" "),
            kind,
            station: station.to_owned(),
            time,
            auto: false,
            corrected,
            nil: false,
            conditions: Conditions::default(),
            recent_weather: Vec::new(),
            temperature_c: None,
            dew_point_c: None,
            qnh: None,
            trend: None,
            remarks: None,
            unknown: Vec::new(),
        };

        while let Some(token) = rest.next() {
            match token {
                "AUTO" => metar.auto = true,
                "COR" => metar.corrected = true,
                "NIL" => metar.nil = true,
                "RMK" => {
                    metar.remarks = Some(rest.by_ref().collect::<Vec<_>>().join(" "));
                }
                "NOSIG" | "BECMG" | "TEMPO" => {
                    // Der Trend reicht bis zu den Bemerkungen oder zum Ende.
                    let mut trend = vec![token];
                    while let Some(next) = rest.next_if(|next| *next != "RMK") {
                        trend.push(next);
                    }
                    metar.trend = Some(trend.join(" "));
                }
                "WS" => {
                    // Windscherung an einer Piste: `WS R24`, `WS ALL RWY`.
                    while rest
                        .next_if(|next| *next == "ALL" || is_runway_name(next))
                        .is_some()
                    {}
                }
                "$" => {}
                _ => metar.take(token, &mut rest),
            }
        }
        Ok(metar)
    }

    fn take<'a>(
        &mut self,
        token: &'a str,
        rest: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>,
    ) {
        match take_group(token, rest.peek().copied(), &mut self.conditions) {
            Taken::Yes => return,
            Taken::WithNext => {
                rest.next();
                return;
            }
            Taken::No => {}
        }
        if let Some((temperature, dew_point)) = parse_temperatures(token) {
            self.temperature_c = temperature;
            self.dew_point_c = dew_point;
        } else if let Some(pressure) = parse_pressure(token) {
            match pressure {
                Pressure::Known(qnh) => self.qnh = Some(qnh),
                Pressure::NotReported => {}
                Pressure::OutOfRange => note_unknown(&mut self.unknown, token),
            }
        } else if let Some(weather) = token.strip_prefix("RE").and_then(Weather::parse) {
            self.recent_weather.push(weather);
        } else if is_missing_group(token)
            || is_colour_code(token)
            || is_sea_state(token)
            || is_missing_recent_weather(token)
        {
            // Bewusst übergangen: nicht gemeldet oder für den Sichtflug in
            // Deutschland ohne Belang.
        } else {
            note_unknown(&mut self.unknown, token);
        }
    }

    /// Die Flugkategorie der Meldung; `None`, wenn Sicht oder
    /// Hauptwolkenuntergrenze fehlen.
    #[must_use]
    pub fn flight_category(&self) -> Option<FlightCategory> {
        self.conditions.flight_category()
    }

    /// Der Zeitpunkt der Beobachtung. Monat und Jahr stehen nicht in der
    /// Meldung; es gilt der Zeitpunkt mit Tag und Uhrzeit der Meldung, der
    /// `reference` (dem Abruf) am nächsten liegt.
    #[must_use]
    pub fn observed_at(&self, reference: UnixTime) -> Option<UnixTime> {
        self.time.nearest_to(reference)
    }

    /// Wie alt die Meldung zum Zeitpunkt `now` ist. `reference` ist der
    /// Abruf, siehe [`Metar::observed_at`].
    #[must_use]
    pub fn age_at(&self, now: UnixTime, reference: UnixTime) -> Option<Duration> {
        self.observed_at(reference)
            .map(|observed| observed.age_at(now))
    }
}

/// Ob ein METAR mit diesem Alter als veraltet zu kennzeichnen ist.
#[must_use]
pub fn is_stale(age: Duration) -> bool {
    age > METAR_STALE_AFTER
}

/// Liest eine Temperatur wie `04`, `M02` oder `//` (nicht gemeldet).
fn parse_temperature(text: &str) -> Option<Option<i16>> {
    if text == "//" {
        return Some(None);
    }
    let (digits, sign) = match text.strip_prefix('M') {
        Some(digits) => (digits, -1),
        None => (text, 1),
    };
    if digits.len() != 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse::<i16>().ok().map(|value| Some(sign * value))
}

/// Liest Temperatur und Taupunkt wie `04/04`, `M00/M01`, `05/` oder
/// `03///`. `None`, wenn `token` keine solche Gruppe ist oder gar nichts
/// meldet.
fn parse_temperatures(token: &str) -> Option<(Option<i16>, Option<i16>)> {
    let (left, right) = match token.strip_prefix("///") {
        Some(right) => ("//", right),
        None => token.split_once('/')?,
    };
    let temperature = parse_temperature(left)?;
    let dew_point = if right.is_empty() {
        None
    } else {
        parse_temperature(right)?
    };
    (temperature.is_some() || dew_point.is_some()).then_some((temperature, dew_point))
}

enum Pressure {
    Known(Qnh),
    NotReported,
    OutOfRange,
}

/// Liest den Luftdruck wie `Q1028` (hPa), `A3042` (hundertstel Zoll
/// Quecksilber) oder `Q////`.
fn parse_pressure(token: &str) -> Option<Pressure> {
    let (unit, value) = token.split_at_checked(1)?;
    if unit != "Q" && unit != "A" {
        return None;
    }
    if value == "////" {
        return Some(Pressure::NotReported);
    }
    if value.len() != 4 || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number: f64 = value.parse().ok()?;
    let qnh = if unit == "Q" {
        Qnh::from_hpa(number)
    } else {
        Qnh::from_inhg(number / 100.0)
    };
    Some(qnh.map_or(Pressure::OutOfRange, Pressure::Known))
}

/// Ob `token` eine Piste nennt: `R24`, `R06L`, `RWY24`, `RWY`.
fn is_runway_name(token: &str) -> bool {
    let Some(rest) = token
        .strip_prefix("RWY")
        .or_else(|| token.strip_prefix('R'))
    else {
        return false;
    };
    if rest.is_empty() {
        return token == "RWY";
    }
    let number = rest.trim_end_matches(['L', 'C', 'R']);
    number.len() == 2 && number.bytes().all(|b| b.is_ascii_digit()) && rest.len() <= 3
}

/// Ob `token` Wassertemperatur und Seegang meldet (`W15/S2`, `W12/H15`).
fn is_sea_state(token: &str) -> bool {
    let Some((water, sea)) = token.strip_prefix('W').and_then(|t| t.split_once('/')) else {
        return false;
    };
    let water = water.strip_prefix('M').unwrap_or(water);
    water.len() == 2
        && water.bytes().all(|b| b.is_ascii_digit() || b == b'/')
        && (sea.starts_with('S') || sea.starts_with('H'))
        && sea.len() <= 4
        && sea.bytes().skip(1).all(|b| b.is_ascii_digit() || b == b'/')
}

/// Ob `token` sagt, dass das Wetter der letzten Stunde nicht bestimmt ist
/// (`RE//`).
fn is_missing_recent_weather(token: &str) -> bool {
    token
        .strip_prefix("RE")
        .is_some_and(|rest| !rest.is_empty() && rest.bytes().all(|b| b == b'/'))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_units::HeightAgl;

    use super::{METAR_STALE_AFTER, Metar, ReportKind, is_stale};
    use crate::category::FlightCategory;
    use crate::conditions::{Bound, Ceiling, WindDirection};
    use crate::error::WxError;
    use crate::time::UnixTime;

    fn at(day: u8, hour: u8, minute: u8) -> UnixTime {
        UnixTime::from_civil(2026, 12, day, hour, minute).unwrap()
    }

    /// WX-001: Ein gewöhnliches METAR mit allen Teilen.
    #[test]
    fn wx_001_metar_is_read_completely() {
        let metar = Metar::parse(
            "METAR EDDB 010650Z 17007KT 140V200 4600 BR FEW007 OVC026 01/M00 Q1029 \
             TEMPO 4000 BR BKN008",
        )
        .unwrap();
        assert_eq!(metar.kind, ReportKind::Metar);
        assert_eq!(metar.station, "EDDB");
        assert_eq!(
            (metar.time.day(), metar.time.hour(), metar.time.minute()),
            (1, 6, 50)
        );
        assert!(!metar.auto && !metar.corrected && !metar.nil);
        let wind = metar.conditions.wind.unwrap();
        let WindDirection::From(from) = wind.direction.unwrap() else {
            panic!("Richtung erwartet");
        };
        assert_eq!(from.as_degrees(), 170.0);
        assert!((wind.speed.unwrap().as_kt() - 7.0).abs() < 1e-9);
        let (low, high) = wind.varying.unwrap();
        assert_eq!((low.as_degrees(), high.as_degrees()), (140.0, 200.0));
        assert_eq!(metar.conditions.visibility.unwrap().distance.as_m(), 4600.0);
        assert_eq!(metar.conditions.weather[0].code(), "BR");
        assert_eq!(
            metar.conditions.ceiling(),
            Ceiling::At(HeightAgl::from_ft(2600.0).unwrap())
        );
        assert_eq!(metar.temperature_c, Some(1));
        assert_eq!(metar.dew_point_c, Some(0));
        assert_eq!(metar.qnh.unwrap().as_hpa(), 1029.0);
        assert_eq!(metar.trend.as_deref(), Some("TEMPO 4000 BR BKN008"));
        assert_eq!(metar.remarks, None);
        assert!(metar.unknown.is_empty());
        // Der Trend ändert die gemeldeten Werte nicht.
        assert_eq!(metar.conditions.weather.len(), 1);
        assert_eq!(metar.flight_category(), Some(FlightCategory::Ifr));
    }

    /// WX-001: Formen, wie sie am 1.12.2026 wirklich gemeldet wurden:
    /// automatische Station, Pistensichtweite, fehlende Werte, Farbcodes
    /// und die amerikanische Schreibweise.
    #[test]
    fn wx_001_real_world_forms() {
        let fog = Metar::parse(
            "METAR LFSB 010700Z AUTO 32005KT 0600 0550NW R33/0750N R15/0800N FG VV/// \
             04/04 Q1028 TEMPO VV///",
        )
        .unwrap();
        assert!(fog.auto);
        assert_eq!(fog.conditions.visibility.unwrap().distance.as_m(), 600.0);
        assert_eq!(fog.conditions.minimum_visibility.unwrap().as_m(), 550.0);
        assert_eq!(fog.conditions.ceiling(), Ceiling::Unknown);
        // Sicht unter einer Landmeile: LIFR, auch ohne Höhe der
        // Vertikalsicht.
        assert_eq!(fog.flight_category(), Some(FlightCategory::Lifr));
        assert!(fog.unknown.is_empty());

        let military =
            Metar::parse("METAR ETNL 010720Z 20005KT 2000 BR OVC002 03/03 Q1028 AMB RED TEMPO AMB")
                .unwrap();
        assert!(military.unknown.is_empty(), "{:?}", military.unknown);
        assert_eq!(military.trend.as_deref(), Some("TEMPO AMB"));
        assert_eq!(military.flight_category(), Some(FlightCategory::Lifr));

        let american = Metar::parse(
            "METAR ETIH 010656Z AUTO 00000KT 10SM CLR 00/M00 A3042 RMK AO2 SLP320 \
             T00031004 RVRNO TSNO $",
        )
        .unwrap();
        assert!(american.conditions.wind.unwrap().is_calm());
        assert_eq!(american.conditions.visibility.unwrap().bound, Bound::Exact);
        assert!((american.qnh.unwrap().as_hpa() - 1030.1).abs() < 0.1);
        assert_eq!(
            american.remarks.as_deref(),
            Some("AO2 SLP320 T00031004 RVRNO TSNO $")
        );
        assert_eq!(american.flight_category(), Some(FlightCategory::Vfr));

        let partly =
            Metar::parse("METAR EDXX 010650Z AUTO /////KT //// // ////// 05/// Q//// RE// W12/S3")
                .unwrap();
        assert_eq!(partly.temperature_c, Some(5));
        assert_eq!(partly.dew_point_c, None);
        assert_eq!(partly.qnh, None);
        assert_eq!(partly.flight_category(), None);
        assert!(partly.unknown.is_empty(), "{:?}", partly.unknown);

        let recent = Metar::parse(
            "SPECI COR EDDH 311450Z 27015G28KT 9999 -SHRA SCT020CB 08/05 Q0998 RETS \
             WS R23 WS ALL RWY NOSIG RMK WHT",
        )
        .unwrap();
        assert_eq!(recent.kind, ReportKind::Speci);
        assert!(recent.corrected);
        assert_eq!(recent.recent_weather[0].code(), "TS");
        assert_eq!(recent.trend.as_deref(), Some("NOSIG"));
        assert_eq!(recent.remarks.as_deref(), Some("WHT"));
        assert!(recent.unknown.is_empty(), "{:?}", recent.unknown);
    }

    /// WX-001: Unbekanntes wird festgehalten und nicht geraten; ohne
    /// Station oder Zeit gibt es keine Meldung.
    #[test]
    fn wx_001_unknown_groups_are_kept_and_broken_reports_rejected() {
        let metar = Metar::parse("EDDB 010650Z 17007KT XYZZY 9999 Q9999 A0001 NSC").unwrap();
        assert_eq!(metar.unknown, ["XYZZY", "Q9999", "A0001"]);
        assert_eq!(metar.qnh, None);
        assert_eq!(metar.flight_category(), Some(FlightCategory::Vfr));

        assert_eq!(Metar::parse(""), Err(WxError::Empty));
        assert_eq!(Metar::parse("METAR"), Err(WxError::MissingStation));
        assert_eq!(
            Metar::parse("METAR 010650Z EDDB"),
            Err(WxError::MissingStation)
        );
        assert_eq!(Metar::parse("METAR EDDB"), Err(WxError::MissingTime));
        assert_eq!(
            Metar::parse("METAR EDDB 17007KT 9999"),
            Err(WxError::MissingTime)
        );
        let nil = Metar::parse("METAR EDDB 010650Z NIL=").unwrap();
        assert!(nil.nil);
        assert_eq!(nil.flight_category(), None);
    }

    /// WX-003: Das Alter ergibt sich aus der Zeit der Meldung und dem
    /// Abruf; älter als 90 Minuten heißt veraltet.
    #[test]
    fn wx_003_age_and_stale_mark() {
        let metar = Metar::parse("METAR EDDB 010650Z 17007KT CAVOK 01/M00 Q1029").unwrap();
        let fetched = at(1, 7, 5);
        assert_eq!(metar.observed_at(fetched), Some(at(1, 6, 50)));
        assert_eq!(
            metar.age_at(at(1, 7, 5), fetched),
            Some(Duration::from_secs(15 * 60))
        );
        // Später gefragt, mit demselben Abruf: Das Alter wächst mit.
        let later = metar.age_at(at(1, 8, 21), fetched).unwrap();
        assert_eq!(later, Duration::from_secs(91 * 60));
        assert!(is_stale(later));
        assert!(!is_stale(METAR_STALE_AFTER));
        assert!(!is_stale(Duration::from_secs(89 * 60)));
        // Eine Meldung aus der Zukunft (Uhr des Geräts geht nach) ist null
        // Minuten alt, nicht negativ.
        assert_eq!(metar.age_at(at(1, 6, 40), fetched), Some(Duration::ZERO));
        // Eine Meldung vom Vortag bleibt eine vom Vortag.
        let old = Metar::parse("METAR EDDB 302350Z 17007KT CAVOK 01/M00 Q1029").unwrap();
        assert_eq!(
            old.age_at(at(1, 7, 5), fetched),
            Some(Duration::from_secs((7 * 60 + 15) * 60))
        );
    }
}
