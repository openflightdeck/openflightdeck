//! Die Höhe des Flugzeugs gegen die Höhengrenzen eines Luftraums.
//!
//! Der Vergleich ist nur so gut wie seine Zutaten. Drei davon können fehlen:
//! die eigene Höhe, das QNH (für Grenzen als Flugfläche) und die Geländehöhe
//! (für Grenzen über Grund). Fehlt etwas, wird nicht geraten: Die Grenze gilt
//! dann als Bereich, in dem sie liegen kann, und das Ergebnis sagt, was
//! fehlt.

use std::time::Duration;

use ofd_geo::{VerticalBounds, VerticalLimit};
use ofd_units::{AltitudeAmsl, Distance, Qnh};

/// Tiefstes QNH, mit dem ohne Angabe gerechnet wird.
pub const QNH_LOW_HPA: f64 = 950.0;
/// Höchstes QNH, mit dem ohne Angabe gerechnet wird.
pub const QNH_HIGH_HPA: f64 = 1050.0;

/// So weit wird ein Steig- oder Sinkflug in die Zukunft verlängert.
pub const TREND: Duration = Duration::from_secs(30);

/// Unter dieser Rate in Fuß je Minute gilt der Flug als waagerecht. Die Höhe
/// aus dem Satellitenempfänger schwankt; kleinere Raten sind Rauschen.
pub const MIN_VERTICAL_SPEED_FPM: f64 = 200.0;

/// Wie die Höhe zu den Grenzen liegt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerticalFit {
    /// Die Höhe liegt nach allen Angaben zwischen den Grenzen.
    Within,
    /// Die Höhe liegt knapp über oder unter dem Luftraum, führt im Steig-
    /// oder Sinkflug gleich hinein, oder sie lässt sich nicht sicher
    /// vergleichen.
    Near,
    /// Die Höhe liegt deutlich über oder unter dem Luftraum.
    Clear,
}

/// Wo das Flugzeug senkrecht zum Luftraum steht, für die Anzeige.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VerticalRelation {
    /// Zwischen den Grenzen.
    Within,
    /// Unter der Untergrenze, mindestens um `by`.
    Below {
        /// Abstand zur Untergrenze.
        by: Distance,
    },
    /// Über der Obergrenze, mindestens um `by`.
    Above {
        /// Abstand zur Obergrenze.
        by: Distance,
    },
    /// Lässt sich nicht sagen, weil die Höhe fehlt oder eine Grenze nicht
    /// genau bestimmt ist.
    Unknown,
}

/// Was für einen sicheren Vergleich fehlt. Gesetzt ist nur, worauf es
/// ankommt: Liegt die Höhe bei jedem QNH und über jedem Gelände klar im
/// Luftraum oder klar daneben, fehlt nichts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Uncertain {
    /// Der Empfänger nennt keine Höhe.
    pub altitude: bool,
    /// Eine Grenze ist eine Flugfläche, und das QNH ist nicht gesetzt.
    pub qnh: bool,
    /// Eine Grenze gilt über Grund, und die Geländehöhe ist nicht bekannt.
    pub terrain: bool,
}

impl Uncertain {
    /// Ob irgendetwas fehlt.
    #[must_use]
    pub fn any(&self) -> bool {
        self.altitude || self.qnh || self.terrain
    }
}

/// Ergebnis von [`assess_vertical`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalAssessment {
    /// Wie die Höhe zu den Grenzen liegt.
    pub fit: VerticalFit,
    /// Dasselbe für die Anzeige, mit Abstand.
    pub relation: VerticalRelation,
    /// Untergrenze über dem Meer, wenn sie genau bestimmt ist. `None` bei
    /// „GND“ und wenn QNH oder Gelände fehlen.
    pub lower: Option<AltitudeAmsl>,
    /// Obergrenze über dem Meer, wenn sie genau bestimmt ist. `None` bei
    /// „UNL“ und wenn QNH oder Gelände fehlen.
    pub upper: Option<AltitudeAmsl>,
    /// Was für einen sicheren Vergleich fehlt.
    pub uncertain: Uncertain,
}

/// Was über die Geländehöhe unter einem Luftraum bekannt ist. Gebraucht wird
/// sie für Grenzen über Grund.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ground {
    /// Nichts.
    Unknown,
    /// Die Höhe an dem einen Ort, um den es geht.
    At(AltitudeAmsl),
    /// Die tiefste und die höchste Geländehöhe entlang eines Abschnitts.
    Between(AltitudeAmsl, AltitudeAmsl),
}

impl From<Option<AltitudeAmsl>> for Ground {
    fn from(elevation: Option<AltitudeAmsl>) -> Self {
        elevation.map_or(Self::Unknown, Self::At)
    }
}

/// Bereich in Fuß über dem Meer, in dem eine Grenze liegen kann. Bei einer
/// genau bestimmten Grenze sind beide Enden gleich.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Span {
    pub min: f64,
    pub max: f64,
}

impl Span {
    fn exact(feet: f64) -> Self {
        Self {
            min: feet,
            max: feet,
        }
    }

    fn is_exact(self) -> bool {
        self.min.is_finite() && (self.max - self.min).abs() < 1e-6
    }

    pub(crate) fn altitude(self) -> Option<AltitudeAmsl> {
        if self.is_exact() {
            AltitudeAmsl::from_ft(self.min).ok()
        } else {
            None
        }
    }
}

/// Wo eine Grenze über dem Meer liegen kann, und was für eine genaue Angabe
/// fehlt.
fn span(limit: VerticalLimit, qnh: Option<Qnh>, ground: Ground) -> (Span, Uncertain) {
    let mut uncertain = Uncertain::default();
    let span = match limit {
        VerticalLimit::Ground => Span::exact(f64::NEG_INFINITY),
        VerticalLimit::Unlimited => Span::exact(f64::INFINITY),
        VerticalLimit::Amsl(altitude) => Span::exact(altitude.as_ft()),
        VerticalLimit::FlightLevel(level) => match qnh {
            Some(qnh) => Span::exact(level.to_amsl(qnh).as_ft()),
            None => {
                uncertain.qnh = true;
                let at = |hpa: f64| {
                    // Beide Werte liegen im zulässigen Bereich eines QNH.
                    level
                        .to_amsl(Qnh::from_hpa(hpa).unwrap_or(Qnh::STANDARD))
                        .as_ft()
                };
                Span {
                    min: at(QNH_LOW_HPA),
                    max: at(QNH_HIGH_HPA),
                }
            }
        },
        VerticalLimit::Agl(height) => match ground {
            Ground::At(terrain) => Span::exact(height.to_amsl(terrain).as_ft()),
            Ground::Between(lowest, highest) => Span {
                min: height.to_amsl(lowest).as_ft(),
                max: height.to_amsl(highest).as_ft(),
            },
            Ground::Unknown => {
                uncertain.terrain = true;
                // Das Gelände liegt nicht unter dem Meer; nach oben ist
                // ohne Geländehöhe alles möglich.
                Span {
                    min: height.as_ft(),
                    max: f64::INFINITY,
                }
            }
        },
    };
    (span, uncertain)
}

/// Unter- und Obergrenze als Bereiche über dem Meer.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LimitSpans {
    pub lower: Span,
    pub upper: Span,
    lower_missing: Uncertain,
    upper_missing: Uncertain,
}

impl LimitSpans {
    /// Was für einen sicheren Vergleich fehlt, wenn die Lage der Unter- oder
    /// der Obergrenze die Antwort offen lässt. Eine ungenau bestimmte
    /// Grenze, auf die es nicht ankommt, zählt nicht.
    pub(crate) fn missing(&self, lower_matters: bool, upper_matters: bool) -> Uncertain {
        let mut missing = Uncertain::default();
        for (matters, limit) in [
            (lower_matters, self.lower_missing),
            (upper_matters, self.upper_missing),
        ] {
            if matters {
                missing.qnh |= limit.qnh;
                missing.terrain |= limit.terrain;
            }
        }
        missing
    }
}

/// Wo Unter- und Obergrenze über dem Meer liegen können.
pub(crate) fn limit_spans(bounds: VerticalBounds, qnh: Option<Qnh>, ground: Ground) -> LimitSpans {
    let (lower, lower_missing) = span(bounds.lower(), qnh, ground);
    let (upper, upper_missing) = span(bounds.upper(), qnh, ground);
    LimitSpans {
        lower,
        upper,
        lower_missing,
        upper_missing,
    }
}

/// Vergleicht die Höhe eines Flugzeugs mit den Grenzen eines Luftraums.
///
/// - `altitude`: Höhe über dem Meer, wenn der Empfänger eine nennt.
/// - `vertical_speed_fpm`: Steig- oder Sinkrate in Fuß je Minute; Raten unter
///   [`MIN_VERTICAL_SPEED_FPM`] zählen als waagerecht. Eine Rate darüber
///   wird um [`TREND`] verlängert: Liegt die Höhe dann im Luftraum, gilt
///   sie als knapp.
/// - `margin`: senkrechter Abstand, der noch als knapp gilt.
/// - `qnh`: für Grenzen als Flugfläche. Ohne QNH wird mit dem ganzen Bereich
///   von [`QNH_LOW_HPA`] bis [`QNH_HIGH_HPA`] gerechnet; ein stiller
///   Standardwert wird nicht angenommen.
/// - `terrain`: Geländehöhe am Ort, für Grenzen über Grund.
///
/// [`VerticalFit::Within`] gibt es nur, wenn die Höhe unter jeder möglichen
/// Lage der Grenzen im Luftraum liegt. Der Rand zählt zum Luftraum.
#[must_use]
pub fn assess_vertical(
    bounds: VerticalBounds,
    altitude: Option<AltitudeAmsl>,
    vertical_speed_fpm: Option<f64>,
    margin: Distance,
    qnh: Option<Qnh>,
    terrain: Option<AltitudeAmsl>,
) -> VerticalAssessment {
    let spans = limit_spans(bounds, qnh, terrain.into());
    let (lower, upper) = (spans.lower, spans.upper);

    let Some(altitude) = altitude else {
        let mut uncertain = spans.missing(true, true);
        uncertain.altitude = true;
        return VerticalAssessment {
            fit: VerticalFit::Near,
            relation: VerticalRelation::Unknown,
            lower: lower.altitude(),
            upper: upper.altitude(),
            uncertain,
        };
    };
    let now = altitude.as_ft();
    let rate = vertical_speed_fpm
        .filter(|rate| rate.is_finite() && rate.abs() >= MIN_VERTICAL_SPEED_FPM)
        .unwrap_or(0.0);
    let soon = now + rate * TREND.as_secs_f64() / 60.0;
    let (band_low, band_high) = (now.min(soon), now.max(soon));
    let margin = margin.as_ft().max(0.0);

    let within = now >= lower.max && now <= upper.min;
    let possible = band_high + margin >= lower.min && band_low - margin <= upper.max;
    // Auf die genaue Lage einer Grenze kommt es an, wenn die Höhe in dem
    // Bereich liegt, in dem die Grenze liegen kann, samt Abstand.
    let uncertain = spans.missing(
        band_high + margin >= lower.min && now < lower.max,
        band_low - margin <= upper.max && now > upper.min,
    );
    let fit = if within {
        VerticalFit::Within
    } else if possible {
        VerticalFit::Near
    } else {
        VerticalFit::Clear
    };

    let gap = |feet: f64| Distance::from_ft(feet).unwrap_or(Distance::ZERO);
    let relation = if within {
        VerticalRelation::Within
    } else if now < lower.min {
        VerticalRelation::Below {
            by: gap(lower.min - now),
        }
    } else if now > upper.max {
        VerticalRelation::Above {
            by: gap(now - upper.max),
        }
    } else {
        VerticalRelation::Unknown
    };

    VerticalAssessment {
        fit,
        relation,
        lower: lower.altitude(),
        upper: upper.altitude(),
        uncertain,
    }
}

#[cfg(test)]
mod tests {
    use ofd_geo::{VerticalBounds, VerticalLimit};
    use ofd_units::{AltitudeAmsl, Distance, FlightLevel, HeightAgl, Qnh};

    use super::{Uncertain, VerticalFit, VerticalRelation, assess_vertical};

    fn amsl(feet: f64) -> AltitudeAmsl {
        AltitudeAmsl::from_ft(feet).unwrap()
    }

    fn margin() -> Distance {
        Distance::from_ft(200.0).unwrap()
    }

    fn bounds(lower: VerticalLimit, upper: VerticalLimit) -> VerticalBounds {
        VerticalBounds::new(lower, upper).unwrap()
    }

    fn below(relation: VerticalRelation) -> f64 {
        match relation {
            VerticalRelation::Below { by } => by.as_ft(),
            other => panic!("erwartet darunter, ist {other:?}"),
        }
    }

    fn above(relation: VerticalRelation) -> f64 {
        match relation {
            VerticalRelation::Above { by } => by.as_ft(),
            other => panic!("erwartet darüber, ist {other:?}"),
        }
    }

    /// ALR-007: Zwischen den Grenzen ist „im Luftraum“, knapp darunter und
    /// darüber ist „knapp“, weiter weg ist frei. Der Rand zählt zum Luftraum.
    #[test]
    fn alr_007_altitude_against_fixed_limits() {
        // Luftraum C über Frankfurt als Muster: 2500 ft bis 4500 ft AMSL.
        let tma = bounds(
            VerticalLimit::Amsl(amsl(2500.0)),
            VerticalLimit::Amsl(amsl(4500.0)),
        );
        let at = |feet: f64| assess_vertical(tma, Some(amsl(feet)), None, margin(), None, None);

        for feet in [2500.0, 2501.0, 3500.0, 4500.0] {
            let result = at(feet);
            assert_eq!(result.fit, VerticalFit::Within, "{feet}");
            assert_eq!(result.relation, VerticalRelation::Within, "{feet}");
            assert_eq!(result.uncertain, Uncertain::default());
        }
        // Wer 100 ft unter der Untergrenze fliegt, ist knapp darunter.
        let result = at(2400.0);
        assert_eq!(result.fit, VerticalFit::Near);
        assert!((below(result.relation) - 100.0).abs() < 1e-6);
        assert_eq!(at(2300.0).fit, VerticalFit::Near);
        // 201 ft darunter ist frei.
        let result = at(2299.0);
        assert_eq!(result.fit, VerticalFit::Clear);
        assert!((below(result.relation) - 201.0).abs() < 1e-6);
        assert_eq!(at(1000.0).fit, VerticalFit::Clear);

        let result = at(4600.0);
        assert_eq!(result.fit, VerticalFit::Near);
        assert!((above(result.relation) - 100.0).abs() < 1e-6);
        assert_eq!(at(4701.0).fit, VerticalFit::Clear);

        assert_eq!(at(3000.0).lower, Some(amsl(2500.0)));
        assert_eq!(at(3000.0).upper, Some(amsl(4500.0)));
    }

    /// ALR-007: „GND“ ist nach unten offen, „UNL“ nach oben.
    #[test]
    fn alr_007_ground_and_unlimited() {
        let ctr = bounds(VerticalLimit::Ground, VerticalLimit::Amsl(amsl(2500.0)));
        let at = |feet: f64| assess_vertical(ctr, Some(amsl(feet)), None, margin(), None, None);
        assert_eq!(at(0.0).fit, VerticalFit::Within);
        assert_eq!(at(-50.0).fit, VerticalFit::Within);
        assert_eq!(at(2600.0).fit, VerticalFit::Near);
        assert_eq!(at(3000.0).fit, VerticalFit::Clear);
        assert_eq!(at(1000.0).lower, None);

        let upper = bounds(VerticalLimit::Amsl(amsl(5000.0)), VerticalLimit::Unlimited);
        let at = |feet: f64| assess_vertical(upper, Some(amsl(feet)), None, margin(), None, None);
        assert_eq!(at(60_000.0).fit, VerticalFit::Within);
        assert_eq!(at(4000.0).fit, VerticalFit::Clear);
        assert_eq!(at(6000.0).upper, None);
    }

    /// ALR-007: Ein Steigflug, der in 30 Sekunden in den Luftraum führt,
    /// gilt als knapp; ein Steigflug weit darunter nicht. Kleine Raten sind
    /// Rauschen.
    #[test]
    fn alr_007_climb_and_descent_are_extended() {
        let tma = bounds(
            VerticalLimit::Amsl(amsl(2500.0)),
            VerticalLimit::Amsl(amsl(4500.0)),
        );
        let at = |feet: f64, rate: f64| {
            assess_vertical(tma, Some(amsl(feet)), Some(rate), margin(), None, None).fit
        };
        // 600 ft darunter, 1000 ft/min Steigen: in 30 s 500 ft höher, also
        // 100 ft unter der Grenze und damit innerhalb des Abstands.
        assert_eq!(at(1900.0, 1000.0), VerticalFit::Near);
        assert_eq!(at(1900.0, 0.0), VerticalFit::Clear);
        assert_eq!(at(1900.0, 150.0), VerticalFit::Clear);
        assert_eq!(at(1900.0, -1000.0), VerticalFit::Clear);
        // Von oben: 600 ft darüber im Sinkflug mit 1000 ft/min.
        assert_eq!(at(5100.0, -1000.0), VerticalFit::Near);
        assert_eq!(at(5100.0, 1000.0), VerticalFit::Clear);
        // Im Luftraum bleibt im Luftraum, auch wenn es gleich hinausgeht.
        assert_eq!(at(4400.0, 1000.0), VerticalFit::Within);
        // Unbrauchbare Raten zählen nicht.
        assert_eq!(at(1900.0, f64::NAN), VerticalFit::Clear);
    }

    /// ALR-007: Ohne Höhe lässt sich nichts ausschließen, aber auch nichts
    /// behaupten.
    #[test]
    fn alr_007_without_altitude_everything_is_possible() {
        let tma = bounds(
            VerticalLimit::Amsl(amsl(2500.0)),
            VerticalLimit::Amsl(amsl(4500.0)),
        );
        let result = assess_vertical(tma, None, None, margin(), None, None);
        assert_eq!(result.fit, VerticalFit::Near);
        assert_eq!(result.relation, VerticalRelation::Unknown);
        assert!(result.uncertain.altitude);
        assert!(result.uncertain.any());
        assert_eq!(result.lower, Some(amsl(2500.0)));
    }

    /// ALR-007: Flugflächen brauchen das QNH. Ohne QNH gilt der ganze
    /// Bereich von 950 bis 1050 hPa; ein Standardwert wird nicht angenommen.
    #[test]
    fn alr_007_flight_levels_need_qnh() {
        // Luftraum C ab FL65.
        let upper = bounds(
            VerticalLimit::FlightLevel(FlightLevel::new(65)),
            VerticalLimit::FlightLevel(FlightLevel::new(100)),
        );
        let standard = Qnh::STANDARD;
        let with = |feet: f64, qnh: Option<Qnh>| {
            assess_vertical(upper, Some(amsl(feet)), None, margin(), qnh, None)
        };

        let result = with(6400.0, Some(standard));
        assert_eq!(result.fit, VerticalFit::Near);
        assert!((below(result.relation) - 100.0).abs() < 1e-6);
        assert_eq!(result.uncertain, Uncertain::default());
        assert!((result.lower.unwrap().as_ft() - 6500.0).abs() < 1e-6);
        assert_eq!(with(6600.0, Some(standard)).fit, VerticalFit::Within);
        assert_eq!(with(6000.0, Some(standard)).fit, VerticalFit::Clear);

        // Bei QNH 983 liegt FL65 rund 820 ft tiefer: Dieselbe Höhe ist dann
        // im Luftraum.
        let low = Qnh::from_hpa(983.0).unwrap();
        assert_eq!(with(6000.0, Some(low)).fit, VerticalFit::Within);

        // Ohne QNH: 6000 ft können im Luftraum liegen oder nicht.
        let result = with(6000.0, None);
        assert_eq!(result.fit, VerticalFit::Near);
        assert_eq!(result.relation, VerticalRelation::Unknown);
        assert!(result.uncertain.qnh);
        assert_eq!(result.lower, None);
        assert_eq!(result.upper, None);
        // 8000 ft liegen bei jedem QNH zwischen FL65 und FL100: Dann fehlt
        // auch nichts.
        let result = with(8000.0, None);
        assert_eq!(result.fit, VerticalFit::Within);
        assert!(!result.uncertain.any());
        assert_eq!(result.lower, None);
        // 3000 ft liegen bei jedem QNH darunter.
        let result = with(3000.0, None);
        assert_eq!(result.fit, VerticalFit::Clear);
        assert!(below(result.relation) > 1500.0);
        assert!(!result.uncertain.any());
    }

    /// ALR-007: Grenzen über Grund brauchen die Geländehöhe. Ohne sie bleibt
    /// der Luftraum möglich, sicher ist er nie.
    #[test]
    fn alr_007_limits_above_ground_need_terrain() {
        // RMZ: GND bis 1000 ft über Grund.
        let rmz = bounds(
            VerticalLimit::Ground,
            VerticalLimit::Agl(HeightAgl::from_ft(1000.0).unwrap()),
        );
        let with = |feet: f64, terrain: Option<f64>| {
            assess_vertical(
                rmz,
                Some(amsl(feet)),
                None,
                margin(),
                None,
                terrain.map(amsl),
            )
        };
        // Platz auf 400 ft: Obergrenze 1400 ft AMSL.
        let result = with(1200.0, Some(400.0));
        assert_eq!(result.fit, VerticalFit::Within);
        assert_eq!(result.upper, Some(amsl(1400.0)));
        assert_eq!(with(1500.0, Some(400.0)).fit, VerticalFit::Near);
        assert_eq!(with(2000.0, Some(400.0)).fit, VerticalFit::Clear);

        // Ohne Gelände: Unter 1000 ft AMSL ist man sicher darin, darüber
        // lässt es sich nicht sagen.
        let result = with(800.0, None);
        assert_eq!(result.fit, VerticalFit::Within);
        assert!(!result.uncertain.any());
        let result = with(5000.0, None);
        assert_eq!(result.fit, VerticalFit::Near);
        assert_eq!(result.relation, VerticalRelation::Unknown);
        assert!(result.uncertain.terrain);
        assert_eq!(result.upper, None);

        // Untergrenze über Grund, Obergrenze fest.
        let shelf = bounds(
            VerticalLimit::Agl(HeightAgl::from_ft(1000.0).unwrap()),
            VerticalLimit::Amsl(amsl(4500.0)),
        );
        let result = assess_vertical(shelf, Some(amsl(500.0)), None, margin(), None, None);
        assert_eq!(result.fit, VerticalFit::Clear);
        assert!((below(result.relation) - 500.0).abs() < 1e-6);
        let result = assess_vertical(shelf, Some(amsl(3000.0)), None, margin(), None, None);
        assert_eq!(result.fit, VerticalFit::Near);
        assert!(result.uncertain.terrain);
    }
}
