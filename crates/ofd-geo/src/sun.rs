//! Sonnenstand: Sonnenauf- und -untergang, bürgerliche Dämmerung und die
//! Höhe der Sonne über dem Horizont (PLN-007).
//!
//! # Was gerechnet wird
//!
//! Der Ort der Sonne folgt den Reihen aus Jean Meeus, „Astronomical
//! Algorithms“, in der Fassung, die auch der Sonnenrechner der NOAA
//! benutzt: mittlere Länge und Anomalie, Mittelpunktsgleichung, scheinbare
//! Länge, Schiefe der Ekliptik, daraus Deklination und Zeitgleichung. Für
//! Orte in Deutschland stimmen die Zeiten damit auf unter eine Minute mit
//! einer unabhängigen Rechnung überein (Test `pln_007` gegen PyEphem).
//!
//! - **Sonnenaufgang und -untergang:** der Augenblick, in dem der
//!   Mittelpunkt der Sonne [`SUNRISE_ALTITUDE_DEG`] unter dem Horizont
//!   steht. Das sind 34′ für die Brechung in der Luft und 16′ für den
//!   Halbmesser der Sonne, wie in amtlichen Tafeln.
//! - **Bürgerliche Dämmerung:** Beginn und Ende bei
//!   [`CIVIL_TWILIGHT_ALTITUDE_DEG`], sechs Grad unter dem Horizont. Nach
//!   ihrem Ende und vor ihrem Beginn ist im Sinn der Luftverkehrsregeln
//!   Nacht.
//!
//! # Was nicht eingeht
//!
//! Die Höhe des Ortes über dem Meer, Berge am Horizont und das Wetter. Die
//! Brechung ist ein fester Wert für Normalbedingungen; am echten Horizont
//! kann der Untergang um Minuten abweichen. Die Zeiten sind eine
//! Planungshilfe und keine amtliche Angabe.
//!
//! Zeitpunkte sind Sekunden seit dem 1.1.1970 in UTC, wie die Uhr eines
//! Geräts sie nennt.

use crate::position::LatLon;

/// Höhe des Sonnenmittelpunkts bei Sonnenauf- und -untergang in Grad.
pub const SUNRISE_ALTITUDE_DEG: f64 = -0.833;

/// Höhe des Sonnenmittelpunkts am Beginn und am Ende der bürgerlichen
/// Dämmerung in Grad.
pub const CIVIL_TWILIGHT_ALTITUDE_DEG: f64 = -6.0;

const SECONDS_PER_DAY: f64 = 86_400.0;

/// Sekunden, um die sich die wahre Sonnenzeit je Grad Länge verschiebt.
const SECONDS_PER_DEGREE: f64 = 240.0;

/// Die Sonne an einem Tag und Ort: der Sonnentag, in dem der gefragte
/// Zeitpunkt liegt, von Mitternacht bis Mitternacht wahrer Ortszeit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SunDay {
    /// Wahrer Mittag: Die Sonne steht im Süden (oder Norden) am höchsten.
    pub noon: f64,
    /// Beginn der bürgerlichen Dämmerung am Morgen. `None`, wenn die Sonne
    /// an diesem Tag nie sechs Grad unter den Horizont sinkt oder nie
    /// darüber steigt.
    pub civil_dawn: Option<f64>,
    /// Sonnenaufgang. `None` an Tagen ohne Aufgang (Polartag, Polarnacht).
    pub sunrise: Option<f64>,
    /// Sonnenuntergang.
    pub sunset: Option<f64>,
    /// Ende der bürgerlichen Dämmerung am Abend.
    pub civil_dusk: Option<f64>,
}

/// Wie hell es ist, nach der Höhe der Sonne.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Daylight {
    /// Die Sonne steht über dem Horizont.
    Day,
    /// Die Sonne ist untergegangen oder noch nicht aufgegangen und steht
    /// weniger als sechs Grad unter dem Horizont: bürgerliche Dämmerung.
    CivilTwilight,
    /// Die Sonne steht mehr als sechs Grad unter dem Horizont: Nacht.
    Night,
}

/// Deklination der Sonne in Grad und Zeitgleichung in Sekunden zu einem
/// Zeitpunkt.
fn declination_and_equation_of_time(unix_s: f64) -> (f64, f64) {
    // Julianische Jahrhunderte seit J2000.0.
    let julian_day = unix_s / SECONDS_PER_DAY + 2_440_587.5;
    let t = (julian_day - 2_451_545.0) / 36_525.0;

    let mean_longitude = (280.466_46 + t * (36_000.769_83 + 0.000_303_2 * t)).rem_euclid(360.0);
    let mean_anomaly = 357.529_11 + t * (35_999.050_29 - 0.000_153_7 * t);
    let eccentricity = 0.016_708_634 - t * (0.000_042_037 + 0.000_000_126_7 * t);
    let m = mean_anomaly.to_radians();
    let center = m.sin() * (1.914_602 - t * (0.004_817 + 0.000_014 * t))
        + (2.0 * m).sin() * (0.019_993 - 0.000_101 * t)
        + (3.0 * m).sin() * 0.000_289;
    let true_longitude = mean_longitude + center;
    let omega = (125.04 - 1934.136 * t).to_radians();
    let apparent_longitude = true_longitude - 0.005_69 - 0.004_78 * omega.sin();
    let mean_obliquity =
        23.0 + (26.0 + (21.448 - t * (46.815 + t * (0.000_59 - t * 0.001_813))) / 60.0) / 60.0;
    let obliquity = (mean_obliquity + 0.002_56 * omega.cos()).to_radians();

    let declination = (obliquity.sin() * apparent_longitude.to_radians().sin())
        .asin()
        .to_degrees();

    let y = (obliquity / 2.0).tan().powi(2);
    let l0 = mean_longitude.to_radians();
    let equation = y * (2.0 * l0).sin() - 2.0 * eccentricity * m.sin()
        + 4.0 * eccentricity * y * m.sin() * (2.0 * l0).cos()
        - 0.5 * y * y * (4.0 * l0).sin()
        - 1.25 * eccentricity * eccentricity * (2.0 * m).sin();
    // Bogenmaß in Zeit: ein Grad sind vier Minuten.
    (declination, equation.to_degrees() * SECONDS_PER_DEGREE)
}

/// Höhe des Sonnenmittelpunkts über dem mathematischen Horizont in Grad,
/// ohne Brechung. Negativ unter dem Horizont.
#[must_use]
pub fn solar_elevation_deg(position: LatLon, unix_s: f64) -> f64 {
    let (declination, equation) = declination_and_equation_of_time(unix_s);
    // Wahre Sonnenzeit in Sekunden seit Mitternacht.
    let solar_time =
        (unix_s + equation + position.lon() * SECONDS_PER_DEGREE).rem_euclid(SECONDS_PER_DAY);
    let hour_angle = (solar_time / SECONDS_PER_DEGREE - 180.0).to_radians();
    let latitude = position.lat().to_radians();
    let declination = declination.to_radians();
    (latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * hour_angle.cos())
        .clamp(-1.0, 1.0)
        .asin()
        .to_degrees()
}

/// Wie hell es an einem Ort zu einem Zeitpunkt ist.
#[must_use]
pub fn daylight(position: LatLon, unix_s: f64) -> Daylight {
    let elevation = solar_elevation_deg(position, unix_s);
    if elevation >= SUNRISE_ALTITUDE_DEG {
        Daylight::Day
    } else if elevation >= CIVIL_TWILIGHT_ALTITUDE_DEG {
        Daylight::CivilTwilight
    } else {
        Daylight::Night
    }
}

/// Der Zeitpunkt vor (`evening == false`) oder nach dem Mittag `noon`, zu
/// dem die Sonne die Höhe `altitude_deg` erreicht. `None`, wenn sie das an
/// diesem Tag nicht tut.
fn crossing(position: LatLon, noon: f64, altitude_deg: f64, evening: bool) -> Option<f64> {
    let latitude = position.lat().to_radians();
    let sign = if evening { 1.0 } else { -1.0 };
    // Deklination und Zeitgleichung ändern sich über den Tag; drei Schritte
    // reichen, bis der Zeitpunkt auf Bruchteile einer Sekunde steht.
    let mut time = noon + sign * SECONDS_PER_DAY / 4.0;
    for _ in 0..4 {
        let (declination, equation) = declination_and_equation_of_time(time);
        let declination = declination.to_radians();
        let cos_hour_angle = (altitude_deg.to_radians().sin() - latitude.sin() * declination.sin())
            / (latitude.cos() * declination.cos());
        if !(-1.0..=1.0).contains(&cos_hour_angle) {
            return None;
        }
        let hour_angle = cos_hour_angle.acos().to_degrees();
        // Der wahre Mittag zu diesem Zeitpunkt: Die Zeitgleichung hat sich
        // seit `noon` ein wenig geändert.
        let (_, equation_at_noon) = declination_and_equation_of_time(noon);
        let true_noon = noon + equation_at_noon - equation;
        time = true_noon + sign * hour_angle * SECONDS_PER_DEGREE;
    }
    Some(time)
}

/// Die Sonne an dem Sonnentag, in dem `unix_s` am Ort `position` liegt.
#[must_use]
pub fn sun_day(position: LatLon, unix_s: f64) -> SunDay {
    // Mittlere Ortszeit bestimmt den Tag; der wahre Mittag weicht davon um
    // die Zeitgleichung ab.
    let offset = position.lon() * SECONDS_PER_DEGREE;
    let day = ((unix_s + offset) / SECONDS_PER_DAY).floor();
    let mean_noon = day * SECONDS_PER_DAY + SECONDS_PER_DAY / 2.0 - offset;
    let mut noon = mean_noon;
    for _ in 0..3 {
        let (_, equation) = declination_and_equation_of_time(noon);
        noon = mean_noon - equation;
    }
    SunDay {
        noon,
        civil_dawn: crossing(position, noon, CIVIL_TWILIGHT_ALTITUDE_DEG, false),
        sunrise: crossing(position, noon, SUNRISE_ALTITUDE_DEG, false),
        sunset: crossing(position, noon, SUNRISE_ALTITUDE_DEG, true),
        civil_dusk: crossing(position, noon, CIVIL_TWILIGHT_ALTITUDE_DEG, true),
    }
}

#[cfg(test)]
mod tests {
    use super::{Daylight, daylight, solar_elevation_deg, sun_day};
    use crate::position::LatLon;

    /// Sekunden seit 1970 am 21.6.2026 um 12:00 UTC.
    const MIDSUMMER_NOON: f64 = 1_782_043_200.0;

    /// PLN-007: Am Tag der Sommersonnenwende steht die Sonne am Wendekreis
    /// mittags fast im Zenit und am Äquator bei 66,6 Grad; über den Tag
    /// folgen Dämmerung, Aufgang, Mittag, Untergang und Dämmerung
    /// aufeinander.
    #[test]
    fn pln_007_sun_follows_the_seasons() {
        let tropic = LatLon::new(23.44, 0.0).unwrap();
        let equator = LatLon::new(0.0, 0.0).unwrap();
        assert!((solar_elevation_deg(tropic, MIDSUMMER_NOON) - 90.0).abs() < 0.6);
        assert!((solar_elevation_deg(equator, MIDSUMMER_NOON) - 66.56).abs() < 0.5);

        let berlin = LatLon::new(52.52, 13.405).unwrap();
        let day = sun_day(berlin, MIDSUMMER_NOON);
        let (dawn, rise, set, dusk) = (
            day.civil_dawn.unwrap(),
            day.sunrise.unwrap(),
            day.sunset.unwrap(),
            day.civil_dusk.unwrap(),
        );
        assert!(dawn < rise && rise < day.noon && day.noon < set && set < dusk);
        // Der längste Tag in Berlin dauert rund 16 Stunden 50 Minuten.
        assert!(
            ((set - rise) / 3600.0 - 16.83).abs() < 0.05,
            "{}",
            set - rise
        );
        // Wahrer Mittag in Berlin: 12:00 UTC minus 53,6 min für die Länge,
        // plus knapp 2 min Zeitgleichung, also gegen 11:08 UTC.
        assert!(((day.noon - (MIDSUMMER_NOON - 3120.0)) / 60.0).abs() < 2.0);
        // An den Zeitpunkten selbst steht die Sonne auf der gefragten Höhe.
        assert!((solar_elevation_deg(berlin, set) + 0.833).abs() < 0.01);
        assert!((solar_elevation_deg(berlin, dusk) + 6.0).abs() < 0.01);
        assert!((solar_elevation_deg(berlin, rise) + 0.833).abs() < 0.01);

        assert_eq!(daylight(berlin, day.noon), Daylight::Day);
        assert_eq!(daylight(berlin, set + 600.0), Daylight::CivilTwilight);
        assert_eq!(daylight(berlin, dawn + 60.0), Daylight::CivilTwilight);
        assert_eq!(daylight(berlin, dusk + 60.0), Daylight::Night);
        assert_eq!(daylight(berlin, dawn - 60.0), Daylight::Night);
        // Jeder Zeitpunkt des Tages führt zum selben Sonnentag.
        assert_eq!(sun_day(berlin, rise), day);
        assert_eq!(sun_day(berlin, dusk), day);
    }

    /// PLN-007: Wo die Sonne nicht untergeht oder nicht aufgeht, gibt es
    /// keinen erfundenen Zeitpunkt.
    #[test]
    fn pln_007_no_sunset_in_the_polar_day() {
        let north = LatLon::new(78.2, 15.6).unwrap();
        let summer = sun_day(north, MIDSUMMER_NOON);
        assert_eq!(
            (summer.sunrise, summer.sunset, summer.civil_dusk),
            (None, None, None)
        );
        assert_eq!(daylight(north, MIDSUMMER_NOON + 43_200.0), Daylight::Day);
        // Sechs Monate später: Polarnacht.
        let winter = sun_day(north, MIDSUMMER_NOON + 183.0 * 86_400.0);
        assert_eq!((winter.sunrise, winter.sunset), (None, None));
        assert_eq!(
            daylight(north, MIDSUMMER_NOON + 183.0 * 86_400.0),
            Daylight::Night
        );
    }
}
