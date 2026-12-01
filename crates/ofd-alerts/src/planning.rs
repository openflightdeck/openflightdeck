//! Die geplante Flughöhe gegen die Lufträume entlang der Route.
//!
//! Beim Planen ist die Frage nicht „wann fliege ich ein“, sondern „welche
//! Lufträume berührt mein Flug überhaupt“. Bekannt ist die Reiseflughöhe;
//! wie Steig- und Sinkflug wirklich verlaufen, ist es nicht. Deshalb gilt um
//! Start und Ziel jeder Luftraum als möglich, den das Flugzeug zwischen
//! einem sehr flachen und einem beliebig steilen Verlauf treffen kann.
//!
//! Nennt das Flugzeugprofil Steig- und Sinkflug, kennt das Navlog den
//! geplanten Verlauf. Er macht den Bereich nie kleiner: Ist der geplante
//! Verlauf flacher als der flachste, mit dem sonst gerechnet wird, gilt der
//! geplante ([`AltitudePlan::with_planned_gradients`]). Ein Flugzeug, das
//! schlecht steigt, bleibt länger tief, und das muss die Planung sehen.

use ofd_navdata::AirspaceCrossing;
use ofd_units::{AltitudeAmsl, Distance, Qnh};

use crate::vertical::{Ground, Uncertain, limit_spans};

/// Flachster Steig- und Sinkflug, mit dem gerechnet wird, in Fuß je
/// Seemeile. 200 ft je Seemeile sind rund 330 ft/min bei 100 kt; flacher
/// steigt und sinkt kaum ein Motorflugzeug über längere Zeit.
pub const SHALLOWEST_GRADIENT_FT_PER_NM: f64 = 200.0;

/// Was über die Höhen eines geplanten Flugs bekannt ist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AltitudePlan {
    cruise: AltitudeAmsl,
    departure: Option<AltitudeAmsl>,
    destination: Option<AltitudeAmsl>,
    length: Distance,
    /// Flachster Steigflug in Fuß je Seemeile.
    climb_ft_per_nm: f64,
    /// Flachster Sinkflug in Fuß je Seemeile.
    descent_ft_per_nm: f64,
}

impl AltitudePlan {
    /// Plan aus der Reiseflughöhe `cruise` und der Länge der Route.
    ///
    /// `departure` und `destination` sind die Platzhöhen, wenn die Route an
    /// einem Flugplatz beginnt oder endet. Ohne sie gilt: Der Flug ist dort
    /// schon oder noch in Reiseflughöhe.
    #[must_use]
    pub fn new(
        cruise: AltitudeAmsl,
        departure: Option<AltitudeAmsl>,
        destination: Option<AltitudeAmsl>,
        length: Distance,
    ) -> Self {
        Self {
            cruise,
            departure,
            destination,
            length,
            climb_ft_per_nm: SHALLOWEST_GRADIENT_FT_PER_NM,
            descent_ft_per_nm: SHALLOWEST_GRADIENT_FT_PER_NM,
        }
    }

    /// Derselbe Plan mit dem geplanten Steig- und Sinkflug aus dem Navlog,
    /// je in Fuß je Seemeile über Grund. Gerechnet wird mit dem flacheren
    /// von beiden: dem geplanten oder
    /// [`SHALLOWEST_GRADIENT_FT_PER_NM`]. Steiler als dieser Wert wird der
    /// flachste Verlauf damit nie; eine Angabe, die nicht größer als null
    /// ist, zählt nicht.
    #[must_use]
    pub fn with_planned_gradients(mut self, climb: Option<f64>, descent: Option<f64>) -> Self {
        let flatter = |planned: Option<f64>| {
            planned
                .filter(|gradient| gradient.is_finite() && *gradient > 0.0)
                .map_or(SHALLOWEST_GRADIENT_FT_PER_NM, |gradient| {
                    gradient.min(SHALLOWEST_GRADIENT_FT_PER_NM)
                })
        };
        self.climb_ft_per_nm = flatter(climb);
        self.descent_ft_per_nm = flatter(descent);
        self
    }

    /// Die Reiseflughöhe.
    #[must_use]
    pub fn cruise(&self) -> AltitudeAmsl {
        self.cruise
    }

    /// Die tiefste Höhe, in der das Flugzeug bei `distance` ab dem ersten
    /// Wegpunkt sein kann: auf dem flachsten Steigflug vom Startplatz oder
    /// dem flachsten Sinkflug zum Zielplatz, höchstens die Reiseflughöhe.
    #[must_use]
    pub fn lowest_at(&self, distance: Distance) -> AltitudeAmsl {
        let cruise = self.cruise.as_ft();
        let slope = |elevation: Option<AltitudeAmsl>, away: Distance, gradient: f64| {
            elevation.map_or(cruise, |elevation| {
                elevation.as_ft() + away.as_nm().max(0.0) * gradient
            })
        };
        let climbing = slope(self.departure, distance, self.climb_ft_per_nm);
        let descending = slope(
            self.destination,
            self.length - distance,
            self.descent_ft_per_nm,
        );
        AltitudeAmsl::from_ft(cruise.min(climbing).min(descending)).unwrap_or(self.cruise)
    }
}

/// Wie die geplante Flughöhe zu einem Luftraum entlang der Route liegt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PlannedFit {
    /// Die Reiseflughöhe liegt im Luftraum.
    Cruise,
    /// Die Reiseflughöhe liegt darüber, aber im Steig- oder Sinkflug kann
    /// das Flugzeug den Luftraum treffen.
    ClimbOrDescent,
    /// Es lässt sich nicht sagen: Eine Grenze hängt vom QNH oder vom Gelände
    /// ab, und die Reiseflughöhe liegt in dem Bereich, in dem die Grenze
    /// liegen kann.
    Uncertain,
    /// Die Reiseflughöhe liegt mindestens um `by` unter der Untergrenze.
    Below {
        /// Abstand zur Untergrenze.
        by: Distance,
    },
    /// Der ganze Flug liegt über der Obergrenze; die Reiseflughöhe um `by`.
    Above {
        /// Abstand der Reiseflughöhe zur Obergrenze.
        by: Distance,
    },
}

impl PlannedFit {
    /// Ob der Flug den Luftraum berührt oder berühren kann.
    #[must_use]
    pub fn affected(&self) -> bool {
        matches!(self, Self::Cruise | Self::ClimbOrDescent | Self::Uncertain)
    }

    fn rank(&self) -> u8 {
        match self {
            Self::Cruise => 3,
            Self::ClimbOrDescent => 2,
            Self::Uncertain => 1,
            Self::Below { .. } | Self::Above { .. } => 0,
        }
    }

    fn gap_ft(&self) -> f64 {
        match self {
            Self::Below { by } | Self::Above { by } => by.as_ft(),
            Self::Cruise | Self::ClimbOrDescent | Self::Uncertain => 0.0,
        }
    }
}

/// Ergebnis von [`planned_crossing`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlannedCrossing {
    /// Wie die geplante Flughöhe zum Luftraum liegt. Bei mehreren
    /// Abschnitten zählt der, der den Flug am stärksten betrifft.
    pub fit: PlannedFit,
    /// Was für einen sicheren Vergleich fehlt.
    pub uncertain: Uncertain,
}

/// Vergleicht die geplanten Höhen mit einem Luftraum entlang der Route.
///
/// `ground` nennt zu einem Abschnitt der Route (Strecke ab dem ersten
/// Wegpunkt, von und bis) die tiefste und höchste Geländehöhe; gebraucht
/// wird das nur für Grenzen über Grund. Ohne QNH wird für Flugflächen mit
/// dem ganzen Bereich von 950 bis 1050 hPa gerechnet. Der Rand zählt zum
/// Luftraum.
pub fn planned_crossing(
    crossing: &AirspaceCrossing,
    plan: &AltitudePlan,
    qnh: Option<Qnh>,
    ground: &dyn Fn(Distance, Distance) -> Ground,
) -> PlannedCrossing {
    let bounds = crossing.airspace.shape.vertical();
    let cruise = plan.cruise().as_ft();
    let gap = |feet: f64| Distance::from_ft(feet).unwrap_or(Distance::ZERO);
    let mut result: Option<PlannedCrossing> = None;
    for traversal in &crossing.traversals {
        let (from, to) = (traversal.entry.distance, traversal.exit.distance);
        let spans = limit_spans(bounds, qnh, ground(from, to));
        let (lower, upper) = (spans.lower, spans.upper);
        // Die tiefste mögliche Höhe im Abschnitt liegt an einem seiner Enden.
        let lowest = plan.lowest_at(from).as_ft().min(plan.lowest_at(to).as_ft());

        let fit = if cruise >= lower.max && cruise <= upper.min {
            PlannedFit::Cruise
        } else if cruise >= lower.min && cruise <= upper.max {
            PlannedFit::Uncertain
        } else if cruise < lower.min {
            PlannedFit::Below {
                by: gap(lower.min - cruise),
            }
        } else if lowest <= upper.max {
            // Die Reiseflughöhe liegt darüber, der Steig- oder Sinkflug
            // führt durch die Höhen des Luftraums.
            PlannedFit::ClimbOrDescent
        } else {
            PlannedFit::Above {
                by: gap(cruise - upper.max),
            }
        };
        // Was fehlt, zählt nur, wenn es die Antwort offen lässt.
        let uncertain = if fit == PlannedFit::Uncertain {
            spans.missing(cruise < lower.max, cruise > upper.min)
        } else {
            Uncertain::default()
        };
        let candidate = PlannedCrossing { fit, uncertain };
        let better = result.is_none_or(|current| {
            fit.rank() > current.fit.rank()
                || (fit.rank() == current.fit.rank() && fit.gap_ft() < current.fit.gap_ft())
        });
        if better {
            result = Some(candidate);
        }
    }
    result.unwrap_or(PlannedCrossing {
        fit: PlannedFit::Uncertain,
        uncertain: Uncertain::default(),
    })
}
