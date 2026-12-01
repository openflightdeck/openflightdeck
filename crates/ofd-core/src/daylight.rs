//! Abflugzeit und Tageslicht (PLN-007): Mit der Abflugzeit und der Flugzeit
//! aus dem Navlog rechnet der Kern die Ankunft und hält sie gegen
//! Sonnenuntergang und Ende der bürgerlichen Dämmerung am Ziel. Ebenso hält
//! er den Abflug gegen die Dämmerung am Startplatz.
//!
//! Die Sonne rechnet `ofd_geo::sun_day`. Ohne Abflugzeit oder ohne Navlog
//! gibt es keine Angabe; geraten wird nichts.
//!
//! Die Ankunft ist Abflugzeit plus Flugzeit des Navlogs: ohne Rollen, ohne
//! Steig- und Sinkflug, ohne Platzrunde. Wer knapp vor Sonnenuntergang
//! ankommt, rechnet selbst nach.

use std::time::Duration;

use ofd_geo::{Daylight, LatLon, daylight, sun_day};
use ofd_navdata::UtcTime;

use crate::time::{unix_seconds, utc_from_unix};

/// Abflug und Ankunft gegen das Tageslicht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightDaylight {
    /// Die geplante Abflugzeit.
    pub departure: UtcTime,
    /// Die Ankunft: Abflugzeit plus Flugzeit des Navlogs.
    pub arrival: UtcTime,
    /// Wie hell es beim Abflug am Startplatz ist.
    pub departure_light: Daylight,
    /// Wie hell es bei der Ankunft am Ziel ist.
    pub arrival_light: Daylight,
    /// Beginn der bürgerlichen Dämmerung am Startplatz am Tag des Abflugs.
    pub civil_dawn: Option<UtcTime>,
    /// Sonnenaufgang am Startplatz am Tag des Abflugs.
    pub sunrise: Option<UtcTime>,
    /// Sonnenuntergang am Ziel am Tag der Ankunft.
    pub sunset: Option<UtcTime>,
    /// Ende der bürgerlichen Dämmerung am Ziel am Tag der Ankunft.
    pub civil_dusk: Option<UtcTime>,
}

/// Uhrzeit für einen Satz: mit `local_offset_s` (Sekunden östlich von UTC)
/// als Ortszeit mit der Weltzeit dahinter, sonst als Weltzeit.
#[must_use]
pub fn clock_text(time: UtcTime, local_offset_s: Option<i32>) -> String {
    let hours_minutes = |seconds_of_day: i64| {
        let seconds = seconds_of_day.rem_euclid(86_400);
        format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
    };
    let utc = hours_minutes(i64::from(time.seconds_of_day()));
    match local_offset_s {
        Some(offset) if offset != 0 => format!(
            "{} ({utc} UTC)",
            hours_minutes(i64::from(time.seconds_of_day()) + i64::from(offset))
        ),
        _ => format!("{utc} UTC"),
    }
}

/// Minuten zwischen zwei Zeitpunkten, auf ganze Minuten abgerundet.
fn minutes_between(earlier: UtcTime, later: UtcTime) -> i64 {
    ((unix_seconds(later) - unix_seconds(earlier)) / 60.0).floor() as i64
}

impl FlightDaylight {
    /// Ob der ganze Flug bei Tag stattfindet: Abflug nach Sonnenaufgang,
    /// Ankunft vor Sonnenuntergang.
    #[must_use]
    pub fn in_daylight(&self) -> bool {
        self.departure_light == Daylight::Day && self.arrival_light == Daylight::Day
    }

    /// Was dem Piloten gesagt werden muss, wenn Abflug oder Ankunft nicht
    /// bei Tag liegen; leer, wenn beides bei Tag liegt.
    #[must_use]
    pub fn notices(&self, local_offset_s: Option<i32>) -> Vec<String> {
        let at = |time: UtcTime| clock_text(time, local_offset_s);
        let mut notices = Vec::new();
        match (self.arrival_light, self.sunset, self.civil_dusk) {
            (Daylight::Day, _, _) => {}
            (Daylight::CivilTwilight, Some(sunset), _) if sunset <= self.arrival => {
                notices.push(format!(
                    "Ankunft {} nach Sonnenuntergang am Ziel um {}, in der bürgerlichen Dämmerung",
                    span(minutes_between(sunset, self.arrival)),
                    at(sunset)
                ));
            }
            (Daylight::Night, _, Some(dusk)) if dusk <= self.arrival => {
                notices.push(format!(
                    "Ankunft {} nach dem Ende der bürgerlichen Dämmerung am Ziel um {}: Nacht",
                    span(minutes_between(dusk, self.arrival)),
                    at(dusk)
                ));
            }
            (Daylight::CivilTwilight, _, _) => {
                notices.push("Ankunft in der Dämmerung vor Sonnenaufgang am Ziel".to_owned());
            }
            (Daylight::Night, _, _) => notices.push("Ankunft bei Nacht".to_owned()),
        }
        match (self.departure_light, self.sunrise, self.civil_dawn) {
            (Daylight::Day, _, _) => {}
            (Daylight::CivilTwilight, Some(sunrise), _) if self.departure <= sunrise => {
                notices.push(format!(
                    "Abflug {} vor Sonnenaufgang am Startplatz um {}, in der bürgerlichen Dämmerung",
                    span(minutes_between(self.departure, sunrise)),
                    at(sunrise)
                ));
            }
            (Daylight::Night, _, Some(dawn)) if self.departure <= dawn => {
                notices.push(format!(
                    "Abflug {} vor Beginn der bürgerlichen Dämmerung am Startplatz um {}: Nacht",
                    span(minutes_between(self.departure, dawn)),
                    at(dawn)
                ));
            }
            (Daylight::CivilTwilight, _, _) => {
                notices.push("Abflug in der Dämmerung nach Sonnenuntergang".to_owned());
            }
            (Daylight::Night, _, _) => notices.push("Abflug bei Nacht".to_owned()),
        }
        notices
    }

    /// Ankunft und Sonnenuntergang in einem Satz, z.B. `Ankunft 14:10 UTC,
    /// 52 min vor Sonnenuntergang am Ziel um 15:02 UTC`.
    #[must_use]
    pub fn summary(&self, local_offset_s: Option<i32>) -> String {
        let at = |time: UtcTime| clock_text(time, local_offset_s);
        match self.sunset {
            Some(sunset) if self.arrival <= sunset => format!(
                "Ankunft {}, {} vor Sonnenuntergang am Ziel um {}",
                at(self.arrival),
                span(minutes_between(self.arrival, sunset)),
                at(sunset)
            ),
            Some(sunset) => format!(
                "Ankunft {}, {} nach Sonnenuntergang am Ziel um {}",
                at(self.arrival),
                span(minutes_between(sunset, self.arrival)),
                at(sunset)
            ),
            None => format!(
                "Ankunft {}; am Ziel geht die Sonne an diesem Tag nicht unter",
                at(self.arrival)
            ),
        }
    }
}

/// Eine Zeitspanne in Minuten oder Stunden und Minuten.
fn span(minutes: i64) -> String {
    match minutes {
        ..60 => format!("{minutes} min"),
        _ => format!("{} h {:02} min", minutes / 60, minutes % 60),
    }
}

/// Hält Abflug und Ankunft gegen das Tageslicht. `None`, wenn sich die
/// Ankunftszeit nicht darstellen lässt.
pub(crate) fn flight_daylight(
    departure: UtcTime,
    flight_time: Duration,
    from: LatLon,
    to: LatLon,
) -> Option<FlightDaylight> {
    let departure_unix = unix_seconds(departure);
    let arrival_unix = departure_unix + flight_time.as_secs_f64();
    let utc = |unix: Option<f64>| unix.and_then(|unix| utc_from_unix(unix.floor()).ok());
    let start = sun_day(from, departure_unix);
    let end = sun_day(to, arrival_unix);
    Some(FlightDaylight {
        departure,
        arrival: utc(Some(arrival_unix))?,
        departure_light: daylight(from, departure_unix),
        arrival_light: daylight(to, arrival_unix),
        civil_dawn: utc(start.civil_dawn),
        sunrise: utc(start.sunrise),
        sunset: utc(end.sunset),
        civil_dusk: utc(end.civil_dusk),
    })
}

#[cfg(test)]
mod tests {
    use ofd_navdata::UtcTime;

    use super::{clock_text, span};

    #[test]
    fn pln_007_times_are_written_as_local_time_with_utc() {
        let time = UtcTime::parse("2026-12-05T15:02:40Z").unwrap();
        assert_eq!(clock_text(time, None), "15:02 UTC");
        assert_eq!(clock_text(time, Some(0)), "15:02 UTC");
        assert_eq!(clock_text(time, Some(3600)), "16:02 (15:02 UTC)");
        // Über Mitternacht hinweg.
        let late = UtcTime::parse("2026-06-21T22:30:00Z").unwrap();
        assert_eq!(clock_text(late, Some(7200)), "00:30 (22:30 UTC)");
        assert_eq!(clock_text(late, Some(-23 * 3600)), "23:30 (22:30 UTC)");
        assert_eq!(span(0), "0 min");
        assert_eq!(span(59), "59 min");
        assert_eq!(span(60), "1 h 00 min");
        assert_eq!(span(135), "2 h 15 min");
    }
}
