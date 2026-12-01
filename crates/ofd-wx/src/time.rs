//! Zeitpunkte in Wettermeldungen.
//!
//! METAR und TAF nennen nur den Tag des Monats und die Uhrzeit in UTC,
//! etwa `010650Z` oder `0106/0206`. Monat und Jahr ergeben sich erst aus
//! dem Zusammenhang: aus dem Augenblick, in dem die Meldung geholt wurde.
//! [`DayTime`] hält, was in der Meldung steht; [`UnixTime`] ist der
//! Zeitpunkt, der daraus wird.

use std::time::Duration;

const SECONDS_PER_DAY: i64 = 86_400;
const SECONDS_PER_HOUR: i64 = 3_600;
const SECONDS_PER_MINUTE: i64 = 60;

/// Ein Zeitpunkt in UTC als Sekunden seit dem 1.1.1970.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct UnixTime(i64);

/// Datum und Uhrzeit in UTC, wie ein Kalender sie zeigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CivilTime {
    /// Jahr.
    pub year: i64,
    /// Monat, 1 bis 12.
    pub month: u8,
    /// Tag, 1 bis 31.
    pub day: u8,
    /// Stunde, 0 bis 23.
    pub hour: u8,
    /// Minute, 0 bis 59.
    pub minute: u8,
    /// Sekunde, 0 bis 59.
    pub second: u8,
}

impl UnixTime {
    /// Zeitpunkt aus Sekunden seit dem 1.1.1970 UTC.
    #[must_use]
    pub const fn from_seconds(seconds: i64) -> Self {
        Self(seconds)
    }

    /// Sekunden seit dem 1.1.1970 UTC.
    #[must_use]
    pub const fn as_seconds(self) -> i64 {
        self.0
    }

    /// Zeitpunkt aus Datum und Uhrzeit in UTC; `None`, wenn es den Tag
    /// nicht gibt oder die Uhrzeit keine ist.
    #[must_use]
    pub fn from_civil(year: i64, month: u8, day: u8, hour: u8, minute: u8) -> Option<Self> {
        if !(1..=9999).contains(&year)
            || !(1..=12).contains(&month)
            || day == 0
            || day > days_in_month(year, month)
            || hour > 23
            || minute > 59
        {
            return None;
        }
        let days = days_from_civil(year, month, day);
        Some(Self(
            days * SECONDS_PER_DAY
                + i64::from(hour) * SECONDS_PER_HOUR
                + i64::from(minute) * SECONDS_PER_MINUTE,
        ))
    }

    /// Datum und Uhrzeit dieses Zeitpunkts in UTC.
    #[must_use]
    pub fn civil(self) -> CivilTime {
        let days = self.0.div_euclid(SECONDS_PER_DAY);
        let rest = self.0.rem_euclid(SECONDS_PER_DAY);
        let (year, month, day) = civil_from_days(days);
        // `rest` liegt in 0..86400; die Teile passen in ein Byte.
        CivilTime {
            year,
            month,
            day,
            hour: u8::try_from(rest / SECONDS_PER_HOUR).unwrap_or(0),
            minute: u8::try_from(rest % SECONDS_PER_HOUR / SECONDS_PER_MINUTE).unwrap_or(0),
            second: u8::try_from(rest % SECONDS_PER_MINUTE).unwrap_or(0),
        }
    }

    /// Dieser Zeitpunkt, um `seconds` verschoben; negativ heißt früher.
    #[must_use]
    pub const fn plus_seconds(self, seconds: i64) -> Self {
        Self(self.0.saturating_add(seconds))
    }

    /// Sekunden von `earlier` bis zu diesem Zeitpunkt; negativ, wenn
    /// `earlier` später liegt.
    #[must_use]
    pub const fn seconds_since(self, earlier: Self) -> i64 {
        self.0.saturating_sub(earlier.0)
    }

    /// Wie alt etwas von diesem Zeitpunkt zum Zeitpunkt `now` ist. Liegt
    /// der Zeitpunkt in der Zukunft, ist das Alter null.
    #[must_use]
    pub fn age_at(self, now: Self) -> Duration {
        Duration::from_secs(u64::try_from(now.seconds_since(self)).unwrap_or(0))
    }
}

/// Tag des Monats und Uhrzeit in UTC, wie eine Meldung sie nennt.
///
/// Die Stunde darf 24 sein: TAFs schreiben das Ende eines Zeitraums um
/// Mitternacht als `0124`, gemeint ist 00 Uhr des Folgetags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DayTime {
    day: u8,
    hour: u8,
    minute: u8,
}

impl DayTime {
    /// Baut die Angabe; `None`, wenn der Tag nicht 1 bis 31, die Stunde
    /// nicht 0 bis 24 oder die Minute nicht 0 bis 59 ist. Stunde 24 gibt es
    /// nur mit Minute 0.
    #[must_use]
    pub fn new(day: u8, hour: u8, minute: u8) -> Option<Self> {
        let valid =
            (1..=31).contains(&day) && minute <= 59 && (hour <= 23 || (hour == 24 && minute == 0));
        valid.then_some(Self { day, hour, minute })
    }

    /// Liest sechs Ziffern `TTSSMM`, wie in `010650Z`.
    #[must_use]
    pub fn parse_ddhhmm(text: &str) -> Option<Self> {
        if text.len() != 6 {
            return None;
        }
        Self::new(
            two_digits(text, 0)?,
            two_digits(text, 2)?,
            two_digits(text, 4)?,
        )
    }

    /// Liest vier Ziffern `TTSS`, wie in `0106/0206`.
    #[must_use]
    pub fn parse_ddhh(text: &str) -> Option<Self> {
        if text.len() != 4 {
            return None;
        }
        Self::new(two_digits(text, 0)?, two_digits(text, 2)?, 0)
    }

    /// Tag des Monats.
    #[must_use]
    pub fn day(self) -> u8 {
        self.day
    }

    /// Stunde, 0 bis 24.
    #[must_use]
    pub fn hour(self) -> u8 {
        self.hour
    }

    /// Minute.
    #[must_use]
    pub fn minute(self) -> u8 {
        self.minute
    }

    fn in_month(self, year: i64, month: u8) -> Option<UnixTime> {
        let midnight = UnixTime::from_civil(year, month, self.day, 0, 0)?;
        Some(midnight.plus_seconds(
            i64::from(self.hour) * SECONDS_PER_HOUR + i64::from(self.minute) * SECONDS_PER_MINUTE,
        ))
    }

    /// Der Zeitpunkt mit diesem Tag und dieser Uhrzeit, der `reference` am
    /// nächsten liegt: im selben Monat, im Monat davor oder im Monat danach.
    /// So bekommt eine Meldung vom 30., die am 1. gelesen wird, den Vormonat.
    #[must_use]
    pub fn nearest_to(self, reference: UnixTime) -> Option<UnixTime> {
        let civil = reference.civil();
        [-1_i64, 0, 1]
            .into_iter()
            .filter_map(|offset| {
                let (year, month) = shift_month(civil.year, civil.month, offset);
                self.in_month(year, month)
            })
            .min_by_key(|candidate| candidate.seconds_since(reference).unsigned_abs())
    }

    /// Der erste Zeitpunkt mit diesem Tag und dieser Uhrzeit, der nicht vor
    /// `start` liegt. So bekommt das Ende `0206` eines Zeitraums, der am
    /// 30. beginnt, den Folgemonat.
    #[must_use]
    pub fn first_at_or_after(self, start: UnixTime) -> Option<UnixTime> {
        let civil = start.civil();
        [0_i64, 1, 2]
            .into_iter()
            .filter_map(|offset| {
                let (year, month) = shift_month(civil.year, civil.month, offset);
                self.in_month(year, month)
            })
            .find(|candidate| *candidate >= start)
    }
}

fn two_digits(text: &str, at: usize) -> Option<u8> {
    let part = text.get(at..at + 2)?;
    if part.bytes().all(|b| b.is_ascii_digit()) {
        part.parse().ok()
    } else {
        None
    }
}

fn shift_month(year: i64, month: u8, offset: i64) -> (i64, u8) {
    let index = year * 12 + i64::from(month) - 1 + offset;
    let month = u8::try_from(index.rem_euclid(12) + 1).unwrap_or(1);
    (index.div_euclid(12), month)
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Tage seit dem 1.1.1970 zu einem Datum (gregorianisch), nach dem
/// bekannten Verfahren von Howard Hinnant.
fn days_from_civil(year: i64, month: u8, day: u8) -> i64 {
    let month = i64::from(month);
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Datum zu Tagen seit dem 1.1.1970.
fn civil_from_days(days: i64) -> (i64, u8, u8) {
    let z = days.saturating_add(719_468);
    let era = z.div_euclid(146_097);
    let day_of_era = z.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    // Monat und Tag liegen nach Konstruktion in 1..=12 und 1..=31.
    (
        year,
        u8::try_from(month).unwrap_or(1),
        u8::try_from(day).unwrap_or(1),
    )
}

#[cfg(test)]
mod tests {
    use super::{DayTime, UnixTime};

    fn at(year: i64, month: u8, day: u8, hour: u8, minute: u8) -> UnixTime {
        UnixTime::from_civil(year, month, day, hour, minute).unwrap()
    }

    /// WX-003: Aus Sekunden wird das richtige Datum und umgekehrt, über
    /// Monats-, Jahres- und Schaltjahresgrenzen.
    #[test]
    fn wx_003_unix_time_and_calendar_agree() {
        let cases = [
            (0, (1970, 1, 1, 0, 0)),
            (951_782_400, (2000, 2, 29, 0, 0)),
            (1_796_107_800, (2026, 12, 1, 6, 50)),
            (1_798_761_540, (2026, 12, 31, 23, 59)),
            (1_798_761_600, (2027, 1, 1, 0, 0)),
            (4_107_542_400, (2100, 3, 1, 0, 0)),
        ];
        for (seconds, (year, month, day, hour, minute)) in cases {
            let time = UnixTime::from_seconds(seconds);
            let civil = time.civil();
            assert_eq!(
                (civil.year, civil.month, civil.day, civil.hour, civil.minute),
                (year, month, day, hour, minute),
                "{seconds}"
            );
            assert_eq!(at(year, month, day, hour, minute), time);
        }
        assert_eq!(UnixTime::from_civil(2027, 2, 29, 0, 0), None);
        assert!(UnixTime::from_civil(2028, 2, 29, 0, 0).is_some());
        assert_eq!(UnixTime::from_civil(2026, 13, 1, 0, 0), None);
        assert_eq!(UnixTime::from_civil(2026, 4, 31, 0, 0), None);
        assert_eq!(UnixTime::from_civil(2026, 4, 30, 24, 0), None);
        // Auch unsinnige Sekunden ergeben ein Datum und keinen Absturz.
        let _ = UnixTime::from_seconds(i64::MAX).civil();
        let _ = UnixTime::from_seconds(i64::MIN).civil();
    }

    /// WX-003: Tag und Uhrzeit einer Meldung bekommen den Monat, der dem
    /// Abruf am nächsten liegt.
    #[test]
    fn wx_003_day_and_time_find_their_month() {
        let observed = DayTime::parse_ddhhmm("010650").unwrap();
        assert_eq!(
            observed.nearest_to(at(2026, 12, 1, 7, 5)),
            Some(at(2026, 12, 1, 6, 50))
        );
        // Meldung vom 30., gelesen am 1.: Vormonat.
        let late = DayTime::parse_ddhhmm("302350").unwrap();
        assert_eq!(
            late.nearest_to(at(2026, 12, 1, 0, 10)),
            Some(at(2026, 11, 30, 23, 50))
        );
        // Meldung vom 1., gelesen am 31. kurz vor Mitternacht: Folgemonat
        // und Folgejahr.
        let early = DayTime::parse_ddhhmm("010020").unwrap();
        assert_eq!(
            early.nearest_to(at(2026, 12, 31, 23, 55)),
            Some(at(2027, 1, 1, 0, 20))
        );
        // Den 31. gibt es im November nicht; im Dezember schon.
        let thirty_first = DayTime::parse_ddhhmm("311200").unwrap();
        assert_eq!(
            thirty_first.nearest_to(at(2026, 11, 30, 12, 0)),
            Some(at(2026, 10, 31, 12, 0))
        );
        // Den 30. gibt es im Februar nie.
        let thirtieth = DayTime::parse_ddhhmm("301200").unwrap();
        assert_eq!(
            thirtieth.nearest_to(at(2027, 2, 14, 0, 0)),
            Some(at(2027, 1, 30, 12, 0))
        );
    }

    /// WX-010: Das Ende eines Zeitraums liegt nie vor seinem Anfang, auch
    /// über den Monatswechsel, und `24` heißt Mitternacht des Folgetags.
    #[test]
    fn wx_010_period_end_follows_its_start() {
        let start = at(2026, 12, 31, 6, 0);
        let end = DayTime::parse_ddhh("0106").unwrap();
        assert_eq!(end.first_at_or_after(start), Some(at(2027, 1, 1, 6, 0)));
        let midnight = DayTime::parse_ddhh("3124").unwrap();
        assert_eq!(
            midnight.first_at_or_after(start),
            Some(at(2027, 1, 1, 0, 0))
        );
        let same = DayTime::parse_ddhh("3106").unwrap();
        assert_eq!(same.first_at_or_after(start), Some(start));
    }

    /// WX-001: Was keine Zeitangabe ist, wird abgelehnt.
    #[test]
    fn wx_001_invalid_day_times_are_rejected() {
        for text in [
            "", "0106", "0106500", "000650", "320650", "012560", "012460", "01065Z", "o10650",
            "01é650",
        ] {
            assert_eq!(DayTime::parse_ddhhmm(text), None, "{text}");
        }
        for text in ["", "010", "01060", "0025", "3206", "0125", "01é6"] {
            assert_eq!(DayTime::parse_ddhh(text), None, "{text}");
        }
        assert!(DayTime::parse_ddhh("0124").is_some());
        assert!(DayTime::new(1, 24, 30).is_none());
    }
}
