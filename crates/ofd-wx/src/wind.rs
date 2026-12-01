//! Gegen- und Seitenwind an einer Piste.

use ofd_units::{Speed, TrueCourse};

/// Der Wind, zerlegt in die Richtung einer Piste.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunwayWind {
    /// Der Anteil längs der Piste. Positiv ist Gegenwind, negativ
    /// Rückenwind.
    pub headwind: Speed,
    /// Der Anteil quer zur Piste. Positiv kommt von rechts, negativ von
    /// links.
    pub crosswind: Speed,
}

impl RunwayWind {
    /// Der Rückenwind als positiver Wert; null, wenn es Gegenwind ist.
    #[must_use]
    pub fn tailwind(self) -> Speed {
        Speed::from_mps((-self.headwind.as_mps()).max(0.0)).unwrap_or(Speed::ZERO)
    }

    /// Der Betrag des Seitenwinds, gleich von welcher Seite.
    #[must_use]
    pub fn crosswind_magnitude(self) -> Speed {
        Speed::from_mps(self.crosswind.as_mps().abs()).unwrap_or(Speed::ZERO)
    }
}

/// Zerlegt den Wind in Gegen- und Seitenwind für eine Piste.
///
/// `wind_from` ist die rechtweisende Richtung, aus der der Wind kommt, wie
/// METAR und TAF sie nennen; `runway_heading` die rechtweisende Richtung
/// der Piste. Beide müssen denselben Bezug haben; die Zahl im Pistennamen
/// ist missweisend und taugt hierfür nicht.
#[must_use]
pub fn runway_wind(wind_from: TrueCourse, speed: Speed, runway_heading: TrueCourse) -> RunwayWind {
    let angle = (wind_from.as_degrees() - runway_heading.as_degrees()).to_radians();
    let component = |factor: f64| Speed::from_mps(speed.as_mps() * factor).unwrap_or(Speed::ZERO);
    RunwayWind {
        headwind: component(angle.cos()),
        crosswind: component(angle.sin()),
    }
}

#[cfg(test)]
mod tests {
    use ofd_units::{Speed, TrueCourse};

    use super::runway_wind;

    fn wind(from: f64, kt: f64, runway: f64) -> (f64, f64) {
        let result = runway_wind(
            TrueCourse::from_degrees(from).unwrap(),
            Speed::from_kt(kt).unwrap(),
            TrueCourse::from_degrees(runway).unwrap(),
        );
        (result.headwind.as_kt(), result.crosswind.as_kt())
    }

    fn close(actual: (f64, f64), expected: (f64, f64)) {
        assert!(
            (actual.0 - expected.0).abs() < 0.01 && (actual.1 - expected.1).abs() < 0.01,
            "{actual:?} statt {expected:?}"
        );
    }

    /// WX-009: Gegenwind positiv, Rückenwind negativ, Seitenwind von rechts
    /// positiv; über Nord hinweg gerechnet.
    #[test]
    fn wx_009_wind_is_split_along_and_across_the_runway() {
        close(wind(250.0, 10.0, 250.0), (10.0, 0.0));
        close(wind(70.0, 10.0, 250.0), (-10.0, 0.0));
        // Wind aus Ost auf Piste Nord: von rechts.
        close(wind(90.0, 10.0, 0.0), (0.0, 10.0));
        // Wind aus West auf Piste Nord: von links.
        close(wind(270.0, 10.0, 0.0), (0.0, -10.0));
        // 30 Grad von rechts: 20 kt werden 17,32 kt Gegen- und 10 kt
        // Seitenwind.
        close(wind(280.0, 20.0, 250.0), (17.32, 10.0));
        // Über Nord: Wind aus 350 auf Piste 010 kommt 20 Grad von links.
        close(wind(350.0, 15.0, 10.0), (14.10, -5.13));
        close(wind(10.0, 15.0, 350.0), (14.10, 5.13));
        close(wind(0.0, 0.0, 123.0), (0.0, 0.0));

        let tail = runway_wind(
            TrueCourse::from_degrees(100.0).unwrap(),
            Speed::from_kt(8.0).unwrap(),
            TrueCourse::from_degrees(250.0).unwrap(),
        );
        assert!((tail.tailwind().as_kt() - 6.93).abs() < 0.01);
        assert!((tail.crosswind_magnitude().as_kt() - 4.0).abs() < 0.01);
        let head = runway_wind(
            TrueCourse::from_degrees(250.0).unwrap(),
            Speed::from_kt(8.0).unwrap(),
            TrueCourse::from_degrees(250.0).unwrap(),
        );
        assert_eq!(head.tailwind().as_kt(), 0.0);
    }
}
