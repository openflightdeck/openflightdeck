//! Uhrzeit und Datum, wie der Kern sie von der App bekommt.
//!
//! Der Kern hat keine eigene Uhr. Die App nennt bei jedem Aufruf, der Zeit
//! braucht, zwei Dinge: den Zeitpunkt auf ihrer monotonen Uhr (für das Alter
//! der Position) und die Uhrzeit in UTC (für Datenalter, Befristungen und
//! Missweisung).

use std::time::Duration;

use ofd_geo::DecimalYear;
use ofd_navdata::{CalendarDate, UtcTime};

use crate::command::CoreError;

/// „Jetzt“ aus Sicht der App.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    /// Zeit seit dem Start der App auf einer Uhr, die nie zurückspringt.
    pub monotonic: Duration,
    /// Uhrzeit in UTC.
    pub utc: UtcTime,
}

impl Clock {
    /// Baut die Uhr aus Sekunden seit dem Start der App und Sekunden seit
    /// dem 1.1.1970 UTC, wie Betriebssysteme sie liefern.
    pub fn from_seconds(monotonic_s: f64, unix_s: f64) -> Result<Self, CoreError> {
        if !monotonic_s.is_finite() || monotonic_s < 0.0 || !unix_s.is_finite() || unix_s < 0.0 {
            return Err(CoreError::InvalidTime);
        }
        Ok(Self {
            monotonic: Duration::try_from_secs_f64(monotonic_s)
                .map_err(|_| CoreError::InvalidTime)?,
            utc: utc_from_unix(unix_s.floor())?,
        })
    }

    /// Dieselbe Uhr zu einem anderen Zeitpunkt auf der monotonen Uhr: Die
    /// Uhrzeit läuft um denselben Abstand weiter oder zurück. So bekommt ein
    /// Fix, der nur seinen Zeitpunkt auf der monotonen Uhr kennt, eine
    /// Uhrzeit.
    pub fn at(&self, monotonic: Duration) -> Result<Self, CoreError> {
        let shifted =
            unix_seconds(self.utc) + monotonic.as_secs_f64() - self.monotonic.as_secs_f64();
        Ok(Self {
            monotonic,
            utc: utc_from_unix(shifted.floor())?,
        })
    }

    /// Das Datum als Dezimaljahr, für die Missweisung.
    pub fn decimal_year(&self) -> Result<DecimalYear, CoreError> {
        let date = self.utc.date();
        DecimalYear::from_ymd(
            i32::from(date.year()),
            u32::from(date.month()),
            u32::from(date.day()),
        )
        .map_err(|_| CoreError::InvalidTime)
    }
}

const SECONDS_PER_DAY: f64 = 86_400.0;

/// Sekunden seit dem 1.1.1970 zu einer Uhrzeit in UTC.
#[must_use]
pub fn unix_seconds(utc: UtcTime) -> f64 {
    days_from_civil(utc.date()) as f64 * SECONDS_PER_DAY + f64::from(utc.seconds_of_day())
}

/// Uhrzeit in UTC zu ganzen Sekunden seit dem 1.1.1970.
pub fn utc_from_unix(seconds: f64) -> Result<UtcTime, CoreError> {
    let days = (seconds / SECONDS_PER_DAY).floor();
    let rest = seconds - days * SECONDS_PER_DAY;
    // Bis zum Jahr 9999; alles darüber ist keine Uhrzeit eines Geräts.
    if !(0.0..2_932_897.0).contains(&days) {
        return Err(CoreError::InvalidTime);
    }
    // Beide Werte sind ganzzahlig, nicht negativ und klein.
    let days = days as i64;
    let rest = rest as u32;
    let (year, month, day) = civil_from_days(days);
    let date = CalendarDate::new(
        u16::try_from(year).map_err(|_| CoreError::InvalidTime)?,
        month,
        day,
    )
    .map_err(|_| CoreError::InvalidTime)?;
    let part = |value: u32| u8::try_from(value).map_err(|_| CoreError::InvalidTime);
    UtcTime::new(
        date,
        part(rest / 3600)?,
        part(rest % 3600 / 60)?,
        part(rest % 60)?,
    )
    .map_err(|_| CoreError::InvalidTime)
}

/// Datum zu Tagen seit dem 1.1.1970 (gregorianisch), nach dem bekannten
/// Verfahren von Howard Hinnant.
fn civil_from_days(days: i64) -> (i64, u8, u8) {
    let z = days + 719_468;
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
    (year, month as u8, day as u8)
}

/// Tage seit dem 1.1.1970 zu einem Datum.
fn days_from_civil(date: CalendarDate) -> i64 {
    let month = i64::from(date.month());
    let year = i64::from(date.year()) - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let shifted_month = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted_month + 2) / 5 + i64::from(date.day()) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// Ganze Tage von `from` bis `to`; negativ, wenn `to` früher liegt.
#[must_use]
pub fn days_between(from: CalendarDate, to: CalendarDate) -> i64 {
    days_from_civil(to) - days_from_civil(from)
}

/// Datum in der Schreibweise `28.11.2026`.
#[must_use]
pub fn german_date(date: CalendarDate) -> String {
    format!("{:02}.{:02}.{:04}", date.day(), date.month(), date.year())
}

/// Tag und Uhrzeit in UTC für einen Satz, z.B. `05.12.2026 um 11:02 UTC`.
#[must_use]
pub fn german_moment(time: UtcTime) -> String {
    let seconds = time.seconds_of_day();
    format!(
        "{} um {:02}:{:02} UTC",
        german_date(time.date()),
        seconds / 3600,
        seconds % 3600 / 60
    )
}

#[cfg(test)]
mod tests {
    use ofd_navdata::{CalendarDate, UtcTime};

    use super::{Clock, days_between, german_date};
    use crate::command::CoreError;

    fn date(text: &str) -> CalendarDate {
        CalendarDate::parse(text).unwrap()
    }

    /// MAP-005: Aus der Uhr des Geräts wird die richtige Zeit in UTC.
    #[test]
    fn map_005_unix_seconds_become_utc() {
        let cases = [
            (0.0, "1970-01-01T00:00:00Z"),
            (86_399.9, "1970-01-01T23:59:59Z"),
            (951_782_400.0, "2000-02-29T00:00:00Z"),
            (1_795_948_432.0, "2026-11-29T10:33:52Z"),
            (1_798_761_599.0, "2026-12-31T23:59:59Z"),
            (1_798_761_600.0, "2027-01-01T00:00:00Z"),
            (4_107_542_400.0, "2100-03-01T00:00:00Z"),
        ];
        for (unix, expected) in cases {
            let clock = Clock::from_seconds(1.5, unix).unwrap();
            assert_eq!(clock.utc, UtcTime::parse(expected).unwrap(), "{unix}");
        }
        for (monotonic, unix) in [
            (-1.0, 0.0),
            (f64::NAN, 0.0),
            (0.0, -1.0),
            (0.0, f64::INFINITY),
            (0.0, 1e15),
        ] {
            assert_eq!(
                Clock::from_seconds(monotonic, unix),
                Err(CoreError::InvalidTime)
            );
        }
    }

    /// ALR-006: Aus einer Uhr und einem anderen Zeitpunkt auf der monotonen
    /// Uhr wird die Uhrzeit zu diesem Zeitpunkt, auch über Mitternacht und
    /// rückwärts.
    #[test]
    fn alr_006_clock_carries_over_to_another_instant() {
        let clock = Clock::from_seconds(100.0, 1_798_761_590.0).unwrap();
        assert_eq!(clock.utc, UtcTime::parse("2026-12-31T23:59:50Z").unwrap());
        let later = clock.at(std::time::Duration::from_secs(115)).unwrap();
        assert_eq!(later.monotonic, std::time::Duration::from_secs(115));
        assert_eq!(later.utc, UtcTime::parse("2027-01-01T00:00:05Z").unwrap());
        let earlier = clock.at(std::time::Duration::from_secs(40)).unwrap();
        assert_eq!(earlier.utc, UtcTime::parse("2026-12-31T23:58:50Z").unwrap());
        assert_eq!(clock.at(clock.monotonic).unwrap(), clock);
    }

    /// MAP-005: Das Alter der Daten in Tagen stimmt über Monats-, Jahres-
    /// und Schaltjahresgrenzen.
    #[test]
    fn map_005_days_between_dates() {
        assert_eq!(days_between(date("2026-11-28"), date("2026-11-28")), 0);
        assert_eq!(days_between(date("2026-11-28"), date("2026-11-29")), 1);
        assert_eq!(days_between(date("2026-11-28"), date("2026-12-26")), 28);
        assert_eq!(days_between(date("2026-12-31"), date("2027-01-01")), 1);
        assert_eq!(days_between(date("2028-02-28"), date("2028-03-01")), 2);
        assert_eq!(days_between(date("2027-02-28"), date("2027-03-01")), 1);
        assert_eq!(days_between(date("2026-11-29"), date("2026-11-28")), -1);
        assert_eq!(days_between(date("2000-01-01"), date("2026-11-29")), 9829);
        assert_eq!(german_date(date("2026-01-05")), "05.01.2026");
    }
}
