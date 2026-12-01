//! Nachweis für PLN-007 in `docs/parity.md`, soweit er in dieser Crate
//! liegt: Sonnenuntergang und Ende der bürgerlichen Dämmerung stimmen für
//! Orte in Deutschland über ein Jahr auf eine Minute mit einer unabhängigen
//! Rechnung überein.
//!
//! Die Erwartungen in `fixtures/geo/sun-de.json` stammen aus PyEphem
//! (`tools/geo-fixtures/sun_reference.py`). Kein Mensch hat sie gegen eine
//! amtliche Tafel gehalten.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Nicht jeder Test benutzt jeden gemeinsamen Helfer.
#![allow(dead_code, unused_macros)]

mod common;

use common::{json, ll, number};
use ofd_geo::{Daylight, daylight, sun_day};

/// Sekunden seit 1970 zu `JJJJ-MM-TTThh:mm:ssZ`.
fn unix(text: &str) -> f64 {
    let part = |range: std::ops::Range<usize>| text[range].parse::<i64>().unwrap();
    let (year, month, day) = (part(0..4), part(5..7), part(8..10));
    // Tage seit dem 1.1.1970 nach Howard Hinnant.
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let year_of_era = y.rem_euclid(400);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * shifted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;
    (days * 86_400 + part(11..13) * 3600 + part(14..16) * 60 + part(17..19)) as f64
}

/// PLN-007: 600 Tage an acht Orten in Deutschland, von Dezember 2026 bis
/// Dezember 2027. Jeder der vier Zeitpunkte weicht um weniger als eine
/// Minute von der unabhängigen Rechnung ab.
#[test]
fn pln_007_sun_times_match_an_independent_calculation() {
    let fixture = json(fixture!("sun-de.json"));
    let cases = fixture["cases"].as_array().unwrap();
    assert!(cases.len() >= 500, "nur {} Fälle", cases.len());
    assert!(unix("1970-01-02T00:00:01Z") == 86_401.0);
    assert!(unix("2026-11-29T10:33:52Z") == 1_795_948_432.0);

    let mut worst: f64 = 0.0;
    for case in cases {
        let place = case["place"].as_str().unwrap();
        let date = case["date"].as_str().unwrap();
        let position = ll(number(&case["lat"]), number(&case["lon"]));
        // Jeder Zeitpunkt des Tages führt zum selben Sonnentag.
        let day = sun_day(position, unix(&format!("{date}T09:00:00Z")));
        assert_eq!(day, sun_day(position, unix(&format!("{date}T15:30:00Z"))));
        for (name, computed) in [
            ("civil_dawn", day.civil_dawn),
            ("sunrise", day.sunrise),
            ("sunset", day.sunset),
            ("civil_dusk", day.civil_dusk),
        ] {
            let expected = unix(case[name].as_str().unwrap());
            let error = (computed.unwrap() - expected).abs();
            assert!(
                error < 60.0,
                "{place} {date} {name}: {error} s neben der unabhängigen Rechnung"
            );
            worst = worst.max(error);
        }
        // Eine Minute nach dem Ende der Dämmerung ist Nacht, eine Minute
        // davor noch nicht; ebenso um den Sonnenuntergang.
        let dusk = unix(case["civil_dusk"].as_str().unwrap());
        let set = unix(case["sunset"].as_str().unwrap());
        assert_eq!(
            daylight(position, dusk + 60.0),
            Daylight::Night,
            "{place} {date}"
        );
        assert_eq!(
            daylight(position, dusk - 60.0),
            Daylight::CivilTwilight,
            "{place} {date}"
        );
        assert_eq!(
            daylight(position, set - 60.0),
            Daylight::Day,
            "{place} {date}"
        );
        assert_eq!(
            daylight(position, set + 60.0),
            Daylight::CivilTwilight,
            "{place} {date}"
        );
    }
    // Die tatsächliche Übereinstimmung ist deutlich besser als gefordert;
    // fällt sie darunter, hat sich an der Rechnung etwas geändert.
    assert!(worst < 20.0, "größte Abweichung {worst} s");
}
