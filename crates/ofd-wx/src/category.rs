//! Flugkategorien VFR, MVFR, IFR und LIFR nach der Definition der FAA.
//!
//! Die Kategorie ist eine grobe Einordnung des Wetters an einem Platz aus
//! zwei Werten: der Sicht und der Hauptwolkenuntergrenze. Sie ersetzt keine
//! Flugwetterberatung und sagt nichts über die Mindestwerte eines Luftraums.
//!
//! | Kategorie | Hauptwolkenuntergrenze | Sicht            |
//! |-----------|------------------------|------------------|
//! | LIFR      | unter 500 ft           | unter 1 SM       |
//! | IFR       | 500 bis unter 1000 ft  | 1 bis unter 3 SM |
//! | MVFR      | 1000 bis 3000 ft       | 3 bis 5 SM       |
//! | VFR       | über 3000 ft           | über 5 SM        |
//!
//! Es gilt der schlechtere der beiden Werte.

use std::fmt;

use crate::conditions::{Bound, Ceiling, METERS_PER_STATUTE_MILE, Visibility};

/// Die Flugkategorie einer Meldung, von gut nach schlecht geordnet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FlightCategory {
    /// Sichtflugbedingungen: Untergrenze über 3000 ft und Sicht über 5 SM.
    Vfr,
    /// Grenzwertige Sichtflugbedingungen: Untergrenze 1000 bis 3000 ft oder
    /// Sicht 3 bis 5 SM.
    Mvfr,
    /// Instrumentenflugbedingungen: Untergrenze 500 bis unter 1000 ft oder
    /// Sicht 1 bis unter 3 SM.
    Ifr,
    /// Schlechte Instrumentenflugbedingungen: Untergrenze unter 500 ft oder
    /// Sicht unter 1 SM.
    Lifr,
}

impl FlightCategory {
    /// Alle Kategorien, von gut nach schlecht.
    pub const ALL: [Self; 4] = [Self::Vfr, Self::Mvfr, Self::Ifr, Self::Lifr];

    /// Das übliche Kürzel.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Vfr => "VFR",
            Self::Mvfr => "MVFR",
            Self::Ifr => "IFR",
            Self::Lifr => "LIFR",
        }
    }
}

impl fmt::Display for FlightCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

/// Die Kategorie, die sich allein aus der Sicht ergibt.
///
/// Ein Mindestwert (`9999`, `P6SM`) zählt wie der Wert selbst; mehr ist
/// nicht bekannt. Bei „weniger als“ (`M1/4SM`) zählt der Wert schon zur
/// schlechteren Seite.
#[must_use]
pub fn visibility_category(visibility: Visibility) -> FlightCategory {
    let meters = visibility.distance.as_m();
    let below = |miles: f64| match visibility.bound {
        Bound::LessThan => meters <= miles * METERS_PER_STATUTE_MILE,
        Bound::Exact | Bound::AtLeast => meters < miles * METERS_PER_STATUTE_MILE,
    };
    if below(1.0) {
        FlightCategory::Lifr
    } else if below(3.0) {
        FlightCategory::Ifr
    } else if meters <= 5.0 * METERS_PER_STATUTE_MILE {
        FlightCategory::Mvfr
    } else {
        FlightCategory::Vfr
    }
}

/// Die Kategorie, die sich allein aus der Hauptwolkenuntergrenze ergibt;
/// `None`, wenn die Untergrenze nicht bekannt ist.
#[must_use]
pub fn ceiling_category(ceiling: Ceiling) -> Option<FlightCategory> {
    match ceiling {
        Ceiling::None => Some(FlightCategory::Vfr),
        Ceiling::At(height) => {
            let feet = height.as_ft();
            Some(if feet < 500.0 {
                FlightCategory::Lifr
            } else if feet < 1000.0 {
                FlightCategory::Ifr
            } else if feet <= 3000.0 {
                FlightCategory::Mvfr
            } else {
                FlightCategory::Vfr
            })
        }
        Ceiling::Unknown | Ceiling::NotReported => None,
    }
}

/// Die Flugkategorie aus Sicht und Hauptwolkenuntergrenze: der schlechtere
/// der beiden Werte.
///
/// Fehlt einer der beiden, gibt es keine Kategorie; geraten wird nicht.
/// Einzige Ausnahme: Ist der bekannte Wert schon LIFR, kann der fehlende
/// daran nichts ändern.
#[must_use]
pub fn flight_category(visibility: Option<Visibility>, ceiling: Ceiling) -> Option<FlightCategory> {
    let from_visibility = visibility.map(visibility_category);
    let from_ceiling = ceiling_category(ceiling);
    match (from_visibility, from_ceiling) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (Some(FlightCategory::Lifr), None) | (None, Some(FlightCategory::Lifr)) => {
            Some(FlightCategory::Lifr)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use ofd_units::{Distance, HeightAgl};

    use super::{FlightCategory, ceiling_category, flight_category, visibility_category};
    use crate::conditions::{Bound, Ceiling, METERS_PER_STATUTE_MILE, Visibility};

    fn miles(value: f64, bound: Bound) -> Visibility {
        Visibility {
            distance: Distance::from_m(value * METERS_PER_STATUTE_MILE).unwrap(),
            bound,
        }
    }

    fn meters(value: f64) -> Visibility {
        Visibility {
            distance: Distance::from_m(value).unwrap(),
            bound: Bound::Exact,
        }
    }

    fn feet(value: f64) -> Ceiling {
        Ceiling::At(HeightAgl::from_ft(value).unwrap())
    }

    /// WX-002: Die Grenzen der Sicht nach FAA: unter 1 SM LIFR, 1 bis unter
    /// 3 SM IFR, 3 bis 5 SM MVFR, darüber VFR.
    #[test]
    fn wx_002_visibility_thresholds() {
        use FlightCategory::{Ifr, Lifr, Mvfr, Vfr};
        let cases = [
            (0.0, Lifr),
            (0.25, Lifr),
            (0.99, Lifr),
            (1.0, Ifr),
            (2.99, Ifr),
            (3.0, Mvfr),
            (5.0, Mvfr),
            (5.01, Vfr),
            (10.0, Vfr),
        ];
        for (value, expected) in cases {
            assert_eq!(
                visibility_category(miles(value, Bound::Exact)),
                expected,
                "{value} SM"
            );
        }
        // Metrische Meldungen: 1600 m liegt unter einer Landmeile, 4800 m
        // unter dreien, 8000 m unter fünfen.
        assert_eq!(visibility_category(meters(1600.0)), Lifr);
        assert_eq!(visibility_category(meters(1700.0)), Ifr);
        assert_eq!(visibility_category(meters(4800.0)), Ifr);
        assert_eq!(visibility_category(meters(5000.0)), Mvfr);
        assert_eq!(visibility_category(meters(8000.0)), Mvfr);
        assert_eq!(visibility_category(meters(9000.0)), Vfr);
        assert_eq!(
            visibility_category(Visibility::ten_kilometers_or_more()),
            Vfr
        );
        // „Weniger als 1 SM“ ist LIFR, „weniger als 3 SM“ IFR; „6 SM oder
        // mehr“ ist VFR.
        assert_eq!(visibility_category(miles(1.0, Bound::LessThan)), Lifr);
        assert_eq!(visibility_category(miles(3.0, Bound::LessThan)), Ifr);
        assert_eq!(visibility_category(miles(6.0, Bound::AtLeast)), Vfr);
    }

    /// WX-002: Die Grenzen der Hauptwolkenuntergrenze nach FAA: unter
    /// 500 ft LIFR, 500 bis unter 1000 ft IFR, 1000 bis 3000 ft MVFR,
    /// darüber oder ohne Untergrenze VFR.
    #[test]
    fn wx_002_ceiling_thresholds() {
        use FlightCategory::{Ifr, Lifr, Mvfr, Vfr};
        let cases = [
            (0.0, Lifr),
            (400.0, Lifr),
            (500.0, Ifr),
            (900.0, Ifr),
            (1000.0, Mvfr),
            (3000.0, Mvfr),
            (3100.0, Vfr),
            (12_000.0, Vfr),
        ];
        for (value, expected) in cases {
            assert_eq!(ceiling_category(feet(value)), Some(expected), "{value} ft");
        }
        assert_eq!(ceiling_category(Ceiling::None), Some(Vfr));
        assert_eq!(ceiling_category(Ceiling::Unknown), None);
        assert_eq!(ceiling_category(Ceiling::NotReported), None);
    }

    /// WX-002: Es gilt der schlechtere Wert; fehlt einer, gibt es keine
    /// Kategorie, außer der bekannte ist schon LIFR.
    #[test]
    fn wx_002_the_worse_value_decides_and_nothing_is_guessed() {
        use FlightCategory::{Ifr, Lifr, Mvfr, Vfr};
        let good = Some(Visibility::ten_kilometers_or_more());
        assert_eq!(flight_category(good, Ceiling::None), Some(Vfr));
        assert_eq!(flight_category(good, feet(2600.0)), Some(Mvfr));
        assert_eq!(flight_category(good, feet(700.0)), Some(Ifr));
        assert_eq!(flight_category(good, feet(300.0)), Some(Lifr));
        assert_eq!(
            flight_category(Some(meters(3500.0)), feet(1500.0)),
            Some(Ifr)
        );
        assert_eq!(
            flight_category(Some(meters(600.0)), Ceiling::None),
            Some(Lifr)
        );
        assert_eq!(
            flight_category(Some(meters(6000.0)), Ceiling::None),
            Some(Mvfr)
        );

        // Unbekannte Untergrenze: keine Kategorie, auch bei guter Sicht.
        assert_eq!(flight_category(good, Ceiling::Unknown), None);
        assert_eq!(flight_category(good, Ceiling::NotReported), None);
        assert_eq!(flight_category(None, Ceiling::None), None);
        assert_eq!(flight_category(None, feet(2000.0)), None);
        assert_eq!(flight_category(None, Ceiling::NotReported), None);
        // LIFR bleibt LIFR, was auch immer fehlt.
        assert_eq!(
            flight_category(Some(meters(500.0)), Ceiling::Unknown),
            Some(Lifr)
        );
        assert_eq!(flight_category(None, feet(200.0)), Some(Lifr));
    }

    /// WX-002: Die Kategorien sind von gut nach schlecht geordnet und haben
    /// feste Kürzel.
    #[test]
    fn wx_002_categories_are_ordered_and_named() {
        let codes: Vec<&str> = FlightCategory::ALL.iter().map(|c| c.code()).collect();
        assert_eq!(codes, ["VFR", "MVFR", "IFR", "LIFR"]);
        assert!(FlightCategory::Vfr < FlightCategory::Lifr);
        assert_eq!(FlightCategory::Mvfr.to_string(), "MVFR");
    }
}
