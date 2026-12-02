//! Navlog: je Leg Kurs, Steuerkurs, Geschwindigkeit über Grund, Zeit und
//! Kraftstoff, mit Wind (FLT-001).
//!
//! # Was gerechnet wird
//!
//! - **Kurs über Grund** ist der rechtweisende Kurs in der Mitte des Legs
//!   ([`crate::Leg::mid_course`]).
//! - **Winddreieck:** Der Wind kommt aus der Richtung [`Wind::from`]
//!   (rechtweisend, wie in METAR und Windvorhersage). Mit dem Winkel
//!   `w = Windrichtung − Kurs` gilt für den Luvwinkel
//!   `sin(L) = Windgeschwindigkeit / TAS · sin(w)`, für den Steuerkurs
//!   `Kurs + L` und für die Geschwindigkeit über Grund
//!   `TAS · cos(L) − Windgeschwindigkeit · cos(w)`.
//! - **Missweisend** wird ein Kurs nur mit der Missweisung, die der Aufrufer
//!   für die Mitte des Legs liefert. Fehlt sie, bleiben die missweisenden
//!   Angaben leer; geraten wird nicht.
//! - **Zeit** ist Strecke durch Geschwindigkeit über Grund, **Kraftstoff**
//!   Zeit mal Verbrauch.
//!
//! - **Steig- und Sinkflug** (ACFT-002) kommen aus dem Flugzeugprofil:
//!   Rate, wahre Eigengeschwindigkeit und Verbrauch je Phase. Vom Startplatz
//!   steigt das Flugzeug mit der Steigrate bis zur Reiseflughöhe, zum
//!   Zielplatz sinkt es mit der Sinkrate so, dass es am Platz in Platzhöhe
//!   ankommt. Der Wind geht in beide ein: Bei Gegenwind ist die Strecke bis
//!   zur Reiseflughöhe kürzer. Ist die Route zu kurz, um die Reiseflughöhe
//!   zu erreichen, geht der Steigflug dort in den Sinkflug über, wo sich
//!   beide treffen. Ohne diese Angaben rechnet das Navlog wie bisher mit
//!   der Reisegeschwindigkeit von Platz zu Platz.
//!
//! - **Wind je Leg** (WX-004): [`Navlog::compute_with_winds`] nimmt für
//!   jedes Leg einen eigenen Wind, etwa den Höhenwind aus der Vorhersage in
//!   der Reiseflughöhe. Derselbe Wind gilt auf dem Leg auch im Steig- und
//!   Sinkflug: Unterhalb der Reiseflughöhe weht der Wind meist schwächer
//!   und aus anderer Richtung, das bildet das Navlog nicht ab.
//!   [`Navlog::compute_with_profile`] rechnet mit einem Wind für die ganze
//!   Route.
//!
//! Im Steig- und Sinkflug gilt eine Rate und eine Geschwindigkeit für alle
//! Höhen; dass ein Flugzeug oben schlechter steigt, bildet der Pilot mit
//! einem mittleren Wert aus dem Flughandbuch ab.

use std::fmt;
use std::time::Duration;

use ofd_geo::LatLon;
use ofd_units::{
    AltitudeAmsl, Distance, MagneticCourse, MagneticVariation, SECONDS_PER_HOUR, Speed, TrueCourse,
    UnitsError,
};

use crate::fuel::{FuelFlow, FuelVolume};
use crate::route::Route;

/// Langsamer über Grund gilt ein Leg als nicht fliegbar: Der Wind steht dann
/// praktisch auf der Nase und ist so stark wie das Flugzeug schnell.
const MIN_GROUND_SPEED_KT: f64 = 1.0;

/// Fehler beim Rechnen des Navlogs.
#[derive(Debug, Clone, PartialEq)]
pub enum NavlogError {
    /// Die Reisegeschwindigkeit ist nicht positiv.
    InvalidAirspeed,
    /// Die Windgeschwindigkeit ist negativ.
    InvalidWind,
    /// Eine Kraftstoffangabe ist negativ, null als Verbrauch oder unsinnig
    /// groß.
    InvalidFuel,
    /// Der Seitenwind ist so stark, dass kein Steuerkurs das Flugzeug auf
    /// dem Kurs hält.
    WindTooStrong {
        /// Nummer des Legs, ab 1.
        leg: usize,
    },
    /// Der Gegenwind lässt keine Fahrt über Grund übrig.
    NoProgress {
        /// Nummer des Legs, ab 1.
        leg: usize,
    },
    /// Die Zahl der Winde passt nicht zur Zahl der Legs.
    WindCount {
        /// Legs der Route.
        legs: usize,
        /// Angegebene Winde.
        winds: usize,
    },
    /// Eine Zwischenlandung liegt nicht zwischen dem ersten und dem letzten
    /// Wegpunkt oder nicht hinter der Zwischenlandung davor.
    InvalidStop {
        /// Nummer des Wegpunkts, ab 0.
        waypoint: usize,
    },
    /// Eine Zeit oder Strecke ließ sich nicht darstellen.
    Units(UnitsError),
}

impl fmt::Display for NavlogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAirspeed => {
                write!(f, "die Reisegeschwindigkeit muss größer als null sein")
            }
            Self::InvalidWind => write!(f, "die Windgeschwindigkeit darf nicht negativ sein"),
            Self::InvalidFuel => write!(f, "die Kraftstoffangabe ist unbrauchbar"),
            Self::WindTooStrong { leg } => write!(
                f,
                "Leg {leg}: Der Seitenwind ist stärker als die Reisegeschwindigkeit; \
                 der Kurs lässt sich nicht halten"
            ),
            Self::NoProgress { leg } => write!(
                f,
                "Leg {leg}: Der Gegenwind ist so stark wie die Reisegeschwindigkeit; \
                 es bleibt keine Fahrt über Grund"
            ),
            Self::WindCount { legs, winds } => write!(
                f,
                "für {legs} Legs sind {winds} Winde angegeben; es braucht einen je Leg"
            ),
            Self::InvalidStop { waypoint } => write!(
                f,
                "Wegpunkt {} kann keine Zwischenlandung sein: Sie muss zwischen Start und \
                 Ziel liegen, und die Zwischenlandungen müssen in Flugrichtung geordnet sein",
                waypoint + 1
            ),
            Self::Units(err) => write!(f, "{err}"),
        }
    }
}

impl NavlogError {
    /// Derselbe Fehler mit um `offset` verschobener Nummer des Legs: für
    /// ein Navlog, das für einen Teil einer längeren Route gerechnet wurde.
    #[must_use]
    pub fn with_leg_offset(self, offset: usize) -> Self {
        match self {
            Self::WindTooStrong { leg } => Self::WindTooStrong { leg: leg + offset },
            Self::NoProgress { leg } => Self::NoProgress { leg: leg + offset },
            other => other,
        }
    }
}

impl std::error::Error for NavlogError {}

impl From<UnitsError> for NavlogError {
    fn from(err: UnitsError) -> Self {
        Self::Units(err)
    }
}

/// Wind: Richtung, aus der er kommt, und Geschwindigkeit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wind {
    /// Richtung, aus der der Wind kommt, rechtweisend.
    pub from: TrueCourse,
    /// Windgeschwindigkeit.
    pub speed: Speed,
}

/// Lösung des Winddreiecks für einen Kurs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindSolution {
    /// Luvwinkel in Grad: so viel wird gegen den Wind vorgehalten. Positiv
    /// heißt nach rechts.
    pub correction_deg: f64,
    /// Rechtweisender Steuerkurs.
    pub heading: TrueCourse,
    /// Geschwindigkeit über Grund.
    pub ground_speed: Speed,
}

/// Löst das Winddreieck: Welcher Steuerkurs hält das Flugzeug mit der
/// wahren Eigengeschwindigkeit `true_airspeed` bei `wind` auf `course`, und
/// wie schnell ist es dann über Grund? `leg` ist die Nummer des Legs für
/// Fehlermeldungen.
pub fn solve_wind(
    course: TrueCourse,
    true_airspeed: Speed,
    wind: Wind,
    leg: usize,
) -> Result<WindSolution, NavlogError> {
    let tas = true_airspeed.as_mps();
    let wind_speed = wind.speed.as_mps();
    if tas <= 0.0 {
        return Err(NavlogError::InvalidAirspeed);
    }
    if wind_speed < 0.0 {
        return Err(NavlogError::InvalidWind);
    }
    let angle = (wind.from.as_degrees() - course.as_degrees()).to_radians();
    let cross = wind_speed * angle.sin();
    let head = wind_speed * angle.cos();
    let ratio = cross / tas;
    if ratio.abs() >= 1.0 {
        return Err(NavlogError::WindTooStrong { leg });
    }
    let correction = ratio.asin();
    let ground_speed = tas * correction.cos() - head;
    let slowest = Speed::from_kt(MIN_GROUND_SPEED_KT)?.as_mps();
    if ground_speed < slowest {
        return Err(NavlogError::NoProgress { leg });
    }
    // Ohne Seitenwind soll der Luvwinkel null sein, nicht minus null.
    let correction_deg = correction.to_degrees() + 0.0;
    Ok(WindSolution {
        correction_deg,
        heading: TrueCourse::from_degrees(course.as_degrees() + correction_deg)?,
        ground_speed: Speed::from_mps(ground_speed)?,
    })
}

/// Steig- oder Sinkflug, wie das Navlog damit rechnet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhasePerformance {
    /// Steig- oder Sinkrate, immer positiv.
    pub rate: Speed,
    /// Wahre Eigengeschwindigkeit (TAS) in dieser Phase.
    pub true_airspeed: Speed,
    /// Verbrauch in dieser Phase; ohne ihn gilt der des Reiseflugs.
    pub fuel_flow: Option<FuelFlow>,
}

/// Womit das Navlog rechnet: Geschwindigkeit und Verbrauch im Reiseflug,
/// dazu Steig- und Sinkflug und der Kraftstoff fürs Rollen, wenn das
/// Flugzeugprofil sie nennt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Performance {
    /// Wahre Eigengeschwindigkeit (TAS) im Reiseflug.
    pub true_airspeed: Speed,
    /// Verbrauch im Reiseflug. Ohne ihn hat das Navlog keinen Kraftstoff.
    pub fuel_flow: Option<FuelFlow>,
    /// Flugzeit, für die über die Route hinaus Kraftstoff an Bord sein soll
    /// (Reserve). Null heißt: keine Reserve gerechnet.
    pub reserve: Duration,
    /// Der Steigflug, wenn das Profil ihn nennt.
    pub climb: Option<PhasePerformance>,
    /// Der Sinkflug, wenn das Profil ihn nennt.
    pub descent: Option<PhasePerformance>,
    /// Kraftstoff für Anlassen, Rollen und Abbremsen, wenn das Profil ihn
    /// nennt.
    pub taxi_fuel: Option<FuelVolume>,
}

impl Performance {
    /// Nur der Reiseflug: ohne Steig- und Sinkflug und ohne Kraftstoff fürs
    /// Rollen.
    #[must_use]
    pub fn cruise(true_airspeed: Speed, fuel_flow: Option<FuelFlow>, reserve: Duration) -> Self {
        Self {
            true_airspeed,
            fuel_flow,
            reserve,
            climb: None,
            descent: None,
            taxi_fuel: None,
        }
    }
}

/// Die Höhen eines geplanten Flugs, für Steig- und Sinkflug.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalPlan {
    /// Die Reiseflughöhe.
    pub cruise: AltitudeAmsl,
    /// Die Platzhöhe am ersten Wegpunkt, wenn er ein Flugplatz ist. Ohne sie
    /// beginnt der Flug in Reiseflughöhe.
    pub departure: Option<AltitudeAmsl>,
    /// Die Platzhöhe am letzten Wegpunkt, wenn er ein Flugplatz ist. Ohne
    /// sie endet der Flug in Reiseflughöhe.
    pub destination: Option<AltitudeAmsl>,
}

/// Ein Punkt des geplanten Höhenverlaufs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalMark {
    /// Strecke ab dem ersten Wegpunkt.
    pub distance: Distance,
    /// Flugzeit ab dem ersten Wegpunkt.
    pub elapsed: Duration,
    /// Nummer des Legs, auf dem der Punkt liegt, ab 1. Ein Punkt auf einem
    /// Wegpunkt zählt zum Leg davor, der Start zum ersten.
    pub leg: usize,
    /// Die geplante Höhe dort.
    pub altitude: AltitudeAmsl,
}

/// Was ein Steig- oder Sinkflug im Ganzen braucht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhaseTotals {
    /// Strecke über Grund.
    pub distance: Distance,
    /// Flugzeit.
    pub time: Duration,
    /// Kraftstoff, wenn ein Verbrauch bekannt ist.
    pub fuel: Option<FuelVolume>,
    /// Der flachste Verlauf über Grund in Fuß je Seemeile: auf dem Leg mit
    /// der höchsten Geschwindigkeit über Grund.
    pub shallowest_ft_per_nm: f64,
}

/// Der geplante Höhenverlauf eines Flugs mit Steig- und Sinkflug.
#[derive(Debug, Clone, PartialEq)]
pub struct VerticalProfile {
    /// Die Höhen, mit denen gerechnet wurde.
    pub plan: VerticalPlan,
    /// Der Verlauf als Linienzug: Start, jeder Wegpunkt, das Ende des
    /// Steigflugs, der Beginn des Sinkflugs, Ziel.
    pub points: Vec<VerticalMark>,
    /// Wo der Steigflug endet, wenn es einen gibt.
    pub top_of_climb: Option<VerticalMark>,
    /// Wo der Sinkflug beginnt, wenn es einen gibt.
    pub top_of_descent: Option<VerticalMark>,
    /// Ob der Flug die Reiseflughöhe erreicht. Wenn nicht, ist die Route
    /// dafür zu kurz, und [`Self::highest`] nennt, wie hoch er kommt.
    pub reaches_cruise: bool,
    /// Die größte geplante Höhe.
    pub highest: AltitudeAmsl,
    /// Der Steigflug im Ganzen.
    pub climb: Option<PhaseTotals>,
    /// Der Sinkflug im Ganzen.
    pub descent: Option<PhaseTotals>,
}

/// Ein Leg im Navlog.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NavlogLeg {
    /// Länge des Legs.
    pub distance: Distance,
    /// Rechtweisender Kurs über Grund in der Mitte des Legs.
    pub true_course: TrueCourse,
    /// Missweisung in der Mitte des Legs, wenn der Aufrufer sie kennt.
    pub variation: Option<MagneticVariation>,
    /// Derselbe Kurs missweisend.
    pub magnetic_course: Option<MagneticCourse>,
    /// Luvwinkel in Grad, positiv nach rechts. Ohne Wind null.
    pub wind_correction_deg: f64,
    /// Rechtweisender Steuerkurs.
    pub true_heading: TrueCourse,
    /// Missweisender Steuerkurs. Die Deviation des Kompasses ist nicht
    /// eingerechnet; sie steht in der Tabelle im Flugzeug.
    pub magnetic_heading: Option<MagneticCourse>,
    /// Geschwindigkeit über Grund.
    pub ground_speed: Speed,
    /// Flugzeit für das Leg.
    pub time: Duration,
    /// Flugzeit vom ersten Wegpunkt bis zum Ende dieses Legs.
    pub elapsed: Duration,
    /// Kraftstoff für das Leg, wenn ein Verbrauch angegeben ist.
    pub fuel: Option<FuelVolume>,
    /// So viel des Legs liegt im Steigflug. Kurs, Steuerkurs und
    /// Geschwindigkeit über Grund stehen für die Phase, die den größten
    /// Teil des Legs ausmacht; die Geschwindigkeit ist bei gemischten Legs
    /// der Mittelwert, also Strecke durch Zeit.
    pub climb: Distance,
    /// So viel des Legs liegt im Sinkflug.
    pub descent: Distance,
    /// Die geplante Höhe am Ende des Legs, wenn mit Steig- und Sinkflug
    /// gerechnet ist.
    pub end_altitude: Option<AltitudeAmsl>,
    /// Der Wind, mit dem auf diesem Leg gerechnet wurde; `None` heißt
    /// Windstille.
    pub wind: Option<Wind>,
}

/// Das Navlog einer Route.
#[derive(Debug, Clone, PartialEq)]
pub struct Navlog {
    /// Die Legs in Flugrichtung, eines je Leg der Route.
    pub legs: Vec<NavlogLeg>,
    /// Womit gerechnet wurde.
    pub performance: Performance,
    /// Der Wind, wenn auf allen Legs mit demselben gerechnet wurde. `None`
    /// heißt Windstille oder, bei Wind je Leg, dass er an den Legs steht
    /// ([`NavlogLeg::wind`]).
    pub wind: Option<Wind>,
    /// Gesamtlänge der Route.
    pub total_distance: Distance,
    /// Flugzeit für die ganze Route.
    pub total_time: Duration,
    /// Kraftstoff für die Route ohne Reserve.
    pub trip_fuel: Option<FuelVolume>,
    /// Kraftstoff für die Reservezeit.
    pub reserve_fuel: Option<FuelVolume>,
    /// Kraftstoff fürs Rollen, wenn das Profil ihn nennt und ein Verbrauch
    /// bekannt ist.
    pub taxi_fuel: Option<FuelVolume>,
    /// Kraftstoff für Rollen, Route und Reserve zusammen. Ein Ausweichplatz
    /// ist darin nicht enthalten, Rollen und Steigflug nur, wenn das Profil
    /// sie nennt.
    pub required_fuel: Option<FuelVolume>,
    /// Der Höhenverlauf, wenn mit Steig- oder Sinkflug gerechnet ist.
    /// `None` heißt: Reisegeschwindigkeit von Platz zu Platz.
    pub vertical: Option<VerticalProfile>,
}

/// Eine Flugphase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Climb,
    Cruise,
    Descent,
}

/// Der Verlauf über Grund in Fuß je Seemeile bei der Rate `rate` und der
/// Geschwindigkeit über Grund `ground_speed`.
fn gradient_ft_per_nm(rate: Speed, ground_speed: Speed) -> f64 {
    rate.as_ft_per_min() * 60.0 / ground_speed.as_kt()
}

/// Eine Seite des Höhenverlaufs: der Steigflug vom Start oder, rückwärts
/// gerechnet, der Sinkflug zum Ziel.
struct Slope {
    /// Womit gerechnet wird.
    performance: PhasePerformance,
    /// Das Winddreieck je Leg, soweit die Phase dorthin reicht.
    solutions: Vec<Option<WindSolution>>,
    /// Die Höhe an jedem Wegpunkt in Fuß, höchstens die Reiseflughöhe.
    at_waypoints: Vec<f64>,
    /// Strecke ab dem ersten Wegpunkt in Seemeilen, an der die Phase die
    /// Reiseflughöhe trifft; `None`, wenn sie das auf der Route nicht tut.
    meets_cruise_nm: Option<f64>,
}

impl Slope {
    /// Der Verlauf über Grund auf dem Leg `index` in Fuß je Seemeile.
    fn gradient(&self, index: usize) -> Option<f64> {
        let solution = self.solutions.get(index).copied().flatten()?;
        Some(gradient_ft_per_nm(
            self.performance.rate,
            solution.ground_speed,
        ))
    }
}

impl Navlog {
    /// Rechnet das Navlog für `route` mit der Reisegeschwindigkeit von Platz
    /// zu Platz. `variation_at` liefert die Missweisung an einem Ort oder
    /// `None`, wenn sie sich nicht bestimmen lässt.
    pub fn compute(
        route: &Route,
        performance: Performance,
        wind: Option<Wind>,
        variation_at: &dyn Fn(LatLon) -> Option<MagneticVariation>,
    ) -> Result<Self, NavlogError> {
        Self::compute_with_profile(route, performance, wind, None, variation_at)
    }

    /// Rechnet das Navlog für `route` mit Steig- und Sinkflug (ACFT-002),
    /// soweit `performance` sie nennt und `vertical` die Höhen dazu: Ein
    /// Steigflug braucht die Platzhöhe am Start, ein Sinkflug die am Ziel.
    /// Fehlt etwas davon, gilt für diesen Teil die Reisegeschwindigkeit.
    pub fn compute_with_profile(
        route: &Route,
        performance: Performance,
        wind: Option<Wind>,
        vertical: Option<VerticalPlan>,
        variation_at: &dyn Fn(LatLon) -> Option<MagneticVariation>,
    ) -> Result<Self, NavlogError> {
        let winds = vec![wind; route.legs().len()];
        Self::compute_with_winds(route, performance, &winds, vertical, variation_at)
    }

    /// Rechnet das Navlog wie [`Self::compute_with_profile`], aber mit
    /// einem Wind je Leg (WX-004): `winds` nennt für jedes Leg der Route
    /// den Wind, `None` heißt Windstille auf diesem Leg. Der Wind eines
    /// Legs gilt dort auch im Steig- und Sinkflug.
    pub fn compute_with_winds(
        route: &Route,
        performance: Performance,
        winds: &[Option<Wind>],
        vertical: Option<VerticalPlan>,
        variation_at: &dyn Fn(LatLon) -> Option<MagneticVariation>,
    ) -> Result<Self, NavlogError> {
        if performance.true_airspeed.as_mps() <= 0.0 {
            return Err(NavlogError::InvalidAirspeed);
        }
        let calm = Wind {
            from: TrueCourse::NORTH,
            speed: Speed::ZERO,
        };
        let route_legs = route.legs();
        let count = route_legs.len();
        if winds.len() != count {
            return Err(NavlogError::WindCount {
                legs: count,
                winds: winds.len(),
            });
        }
        let wind_on = |index: usize| winds.get(index).copied().flatten().unwrap_or(calm);
        // Derselbe Wind auf allen Legs steht auch am Navlog im Ganzen.
        let wind = winds
            .first()
            .copied()
            .flatten()
            .filter(|first| winds.iter().all(|other| *other == Some(*first)));
        // Die Wegpunkte als Strecke ab dem ersten, in Seemeilen.
        let mut stations = Vec::with_capacity(count + 1);
        stations.push(0.0_f64);
        let mut along = 0.0_f64;
        for leg in route_legs {
            along += leg.distance.as_nm();
            stations.push(along);
        }
        let length = along;

        // Der Steigflug vom Startplatz und der Sinkflug zum Zielplatz, jeder
        // nur, wenn Profil und Platzhöhe ihn hergeben und der Platz unter
        // der Reiseflughöhe liegt.
        let cruise_ft = vertical.map(|plan| plan.cruise.as_ft());
        let side = |phase: Option<PhasePerformance>, field: Option<AltitudeAmsl>| {
            let (performance, field, cruise) = (phase?, field?, cruise_ft?);
            (performance.rate.as_mps() > 0.0 && field.as_ft() < cruise).then_some((
                performance,
                field.as_ft(),
                cruise,
            ))
        };
        let climb = match side(performance.climb, vertical.and_then(|plan| plan.departure)) {
            None => None,
            Some((phase, field, cruise)) => {
                if phase.true_airspeed.as_mps() <= 0.0 {
                    return Err(NavlogError::InvalidAirspeed);
                }
                let mut solutions = vec![None; count];
                let mut at_waypoints = vec![cruise; count + 1];
                let mut height = field;
                let mut meets = None;
                if let Some(first) = at_waypoints.first_mut() {
                    *first = field;
                }
                for (index, leg) in route_legs.iter().enumerate() {
                    let solution = solve_wind(
                        leg.mid_course,
                        phase.true_airspeed,
                        wind_on(index),
                        index + 1,
                    )?;
                    if let Some(slot) = solutions.get_mut(index) {
                        *slot = Some(solution);
                    }
                    let gradient = gradient_ft_per_nm(phase.rate, solution.ground_speed);
                    let needed = (cruise - height) / gradient;
                    if needed <= leg.distance.as_nm() {
                        meets = Some(stations.get(index).copied().unwrap_or(0.0) + needed);
                        break;
                    }
                    height += gradient * leg.distance.as_nm();
                    if let Some(slot) = at_waypoints.get_mut(index + 1) {
                        *slot = height;
                    }
                }
                Some(Slope {
                    performance: phase,
                    solutions,
                    at_waypoints,
                    meets_cruise_nm: meets,
                })
            }
        };
        let descent = match side(
            performance.descent,
            vertical.and_then(|plan| plan.destination),
        ) {
            None => None,
            Some((phase, field, cruise)) => {
                if phase.true_airspeed.as_mps() <= 0.0 {
                    return Err(NavlogError::InvalidAirspeed);
                }
                let mut solutions = vec![None; count];
                let mut at_waypoints = vec![cruise; count + 1];
                let mut height = field;
                let mut meets = None;
                if let Some(last) = at_waypoints.last_mut() {
                    *last = field;
                }
                for (index, leg) in route_legs.iter().enumerate().rev() {
                    let solution = solve_wind(
                        leg.mid_course,
                        phase.true_airspeed,
                        wind_on(index),
                        index + 1,
                    )?;
                    if let Some(slot) = solutions.get_mut(index) {
                        *slot = Some(solution);
                    }
                    let gradient = gradient_ft_per_nm(phase.rate, solution.ground_speed);
                    let needed = (cruise - height) / gradient;
                    if needed <= leg.distance.as_nm() {
                        meets = Some(stations.get(index + 1).copied().unwrap_or(length) - needed);
                        break;
                    }
                    height += gradient * leg.distance.as_nm();
                    if let Some(slot) = at_waypoints.get_mut(index) {
                        *slot = height;
                    }
                }
                Some(Slope {
                    performance: phase,
                    solutions,
                    at_waypoints,
                    meets_cruise_nm: meets,
                })
            }
        };

        // Wo der Steigflug endet und der Sinkflug beginnt, als Strecke ab
        // dem ersten Wegpunkt.
        let climb_reach = climb
            .as_ref()
            .map_or(0.0, |slope| slope.meets_cruise_nm.unwrap_or(length));
        let descent_reach = descent
            .as_ref()
            .map_or(length, |slope| slope.meets_cruise_nm.unwrap_or(0.0));
        let met = |slope: &Option<Slope>| {
            slope
                .as_ref()
                .is_none_or(|slope| slope.meets_cruise_nm.is_some())
        };
        let mut reaches_cruise = met(&climb) && met(&descent);
        let (climb_end, descent_start) = match (&climb, &descent) {
            (Some(up), Some(down)) if climb_reach > descent_reach => {
                // Die Route ist zu kurz für die Reiseflughöhe: Der Steigflug
                // geht in den Sinkflug über, wo beide dieselbe Höhe haben.
                reaches_cruise = false;
                let mut meeting = length;
                for (index, leg) in route_legs.iter().enumerate() {
                    let at = |heights: &[f64], index: usize| heights.get(index).copied();
                    let (Some(up_start), Some(up_end), Some(down_start), Some(down_end)) = (
                        at(&up.at_waypoints, index),
                        at(&up.at_waypoints, index + 1),
                        at(&down.at_waypoints, index),
                        at(&down.at_waypoints, index + 1),
                    ) else {
                        continue;
                    };
                    if up_start >= down_start {
                        // Schon am Anfang des Legs über dem Sinkflug.
                        meeting = stations.get(index).copied().unwrap_or(0.0);
                        break;
                    }
                    if up_end < down_end {
                        continue;
                    }
                    // Auf diesem Leg kreuzen sich die beiden Geraden.
                    let (Some(rising), Some(falling)) = (up.gradient(index), down.gradient(index))
                    else {
                        continue;
                    };
                    let distance = leg.distance.as_nm();
                    let local = ((down_end + falling * distance - up_start) / (rising + falling))
                        .clamp(0.0, distance);
                    meeting = stations.get(index).copied().unwrap_or(0.0) + local;
                    break;
                }
                (meeting, meeting)
            }
            _ => (climb_reach, descent_reach),
        };

        // Die geplante Höhe an einer Stelle des Legs `index`, `local`
        // Seemeilen hinter seinem Anfang.
        let altitude_at = |index: usize, local: f64| -> Option<f64> {
            let cruise = cruise_ft?;
            let rising = climb.as_ref().map_or(cruise, |slope| {
                let start = slope.at_waypoints.get(index).copied().unwrap_or(cruise);
                slope
                    .gradient(index)
                    .map_or(cruise, |gradient| start + gradient * local)
            });
            let falling = descent.as_ref().map_or(cruise, |slope| {
                let end = slope.at_waypoints.get(index + 1).copied().unwrap_or(cruise);
                let distance = route_legs
                    .get(index)
                    .map_or(0.0, |leg| leg.distance.as_nm());
                slope
                    .gradient(index)
                    .map_or(cruise, |gradient| end + gradient * (distance - local))
            });
            Some(cruise.min(rising).min(falling))
        };
        let mark = |index: usize, local: f64, elapsed: Duration| -> Option<VerticalMark> {
            let start = stations.get(index).copied()?;
            Some(VerticalMark {
                distance: Distance::from_nm(start + local).ok()?,
                elapsed,
                leg: index + 1,
                altitude: AltitudeAmsl::from_ft(altitude_at(index, local)?).ok()?,
            })
        };

        let with_profile = climb.is_some() || descent.is_some();
        let mut legs = Vec::with_capacity(count);
        let mut elapsed = Duration::ZERO;
        let mut trip_fuel = performance.fuel_flow.map(|_| FuelVolume::ZERO);
        let mut points = Vec::new();
        let mut top_of_climb = None;
        let mut top_of_descent = None;
        // Strecke, Zeit, Kraftstoff und flachster Verlauf je Phase.
        let mut totals = [(0.0_f64, Duration::ZERO, FuelVolume::ZERO, f64::INFINITY); 2];
        if with_profile && let Some(start) = mark(0, 0.0, Duration::ZERO) {
            points.push(start);
        }
        for (index, leg) in route_legs.iter().enumerate() {
            let number = index + 1;
            let (from, to) = (
                stations.get(index).copied().unwrap_or(0.0),
                stations.get(index + 1).copied().unwrap_or(length),
            );
            // Das Leg in Stücken gleicher Phase.
            let mut cuts = vec![0.0_f64];
            let mut inner: Vec<f64> = [climb_end, descent_start]
                .into_iter()
                .filter(|cut| with_profile && *cut > from && *cut < to)
                .map(|cut| cut - from)
                .collect();
            inner.sort_by(f64::total_cmp);
            inner.dedup();
            cuts.extend(inner);
            cuts.push(to - from);
            let whole = cuts.len() == 2;

            let cruise_solution = |number: usize| {
                solve_wind(
                    leg.mid_course,
                    performance.true_airspeed,
                    wind_on(index),
                    number,
                )
            };
            let mut time = Duration::ZERO;
            let mut fuel = performance.fuel_flow.map(|_| FuelVolume::ZERO);
            let (mut climbed, mut descended) = (0.0_f64, 0.0_f64);
            // Die Phase mit dem größten Anteil bestimmt, was als Steuerkurs
            // dasteht.
            let mut main: Option<(f64, WindSolution)> = None;
            for pair in cuts.windows(2) {
                let (Some(&start), Some(&end)) = (pair.first(), pair.get(1)) else {
                    continue;
                };
                let middle = from + (start + end) / 2.0;
                let phase = if with_profile && middle < climb_end {
                    Phase::Climb
                } else if with_profile && middle > descent_start {
                    Phase::Descent
                } else {
                    Phase::Cruise
                };
                let slope = match phase {
                    Phase::Climb => climb.as_ref(),
                    Phase::Descent => descent.as_ref(),
                    Phase::Cruise => None,
                };
                let solution = match slope.and_then(|slope| slope.solutions.get(index).copied()) {
                    Some(Some(solution)) => solution,
                    _ => match slope {
                        Some(slope) => solve_wind(
                            leg.mid_course,
                            slope.performance.true_airspeed,
                            wind_on(index),
                            number,
                        )?,
                        None => cruise_solution(number)?,
                    },
                };
                let piece = if whole {
                    leg.distance
                } else {
                    Distance::from_nm(end - start)?
                };
                let piece_time = solution.ground_speed.time_for(piece)?;
                let flow = slope
                    .and_then(|slope| slope.performance.fuel_flow)
                    .or(performance.fuel_flow)
                    .filter(|_| performance.fuel_flow.is_some());
                let piece_fuel = flow.map(|flow| flow.used_in(piece_time));
                time = time.saturating_add(piece_time);
                if let (Some(total), Some(used)) = (fuel, piece_fuel) {
                    fuel = Some(total + used);
                }
                let slot = match phase {
                    Phase::Climb => {
                        climbed += piece.as_nm();
                        totals.first_mut()
                    }
                    Phase::Descent => {
                        descended += piece.as_nm();
                        totals.get_mut(1)
                    }
                    Phase::Cruise => None,
                };
                if let (Some(total), Some(slope)) = (slot, slope) {
                    total.0 += piece.as_nm();
                    total.1 = total.1.saturating_add(piece_time);
                    total.2 = total.2 + piece_fuel.unwrap_or(FuelVolume::ZERO);
                    total.3 = total.3.min(gradient_ft_per_nm(
                        slope.performance.rate,
                        solution.ground_speed,
                    ));
                }
                if main.is_none_or(|(longest, _)| piece.as_nm() > longest) {
                    main = Some((piece.as_nm(), solution));
                }
                // Das Ende des Stücks als Punkt des Höhenverlaufs.
                if with_profile && let Some(point) = mark(index, end, elapsed.saturating_add(time))
                {
                    let at = from + end;
                    if climb.is_some() && top_of_climb.is_none() && at >= climb_end && climbed > 0.0
                    {
                        top_of_climb = Some(point);
                    }
                    if descent.is_some() && top_of_descent.is_none() && at >= descent_start {
                        top_of_descent = Some(point);
                    }
                    points.push(point);
                }
            }
            let solution = match main {
                Some((_, solution)) => solution,
                None => cruise_solution(number)?,
            };
            let ground_speed = if whole {
                solution.ground_speed
            } else {
                Speed::from_kt(leg.distance.as_nm() / time.as_secs_f64() * SECONDS_PER_HOUR)?
            };
            elapsed = elapsed.saturating_add(time);
            if let (Some(total), Some(used)) = (trip_fuel, fuel) {
                trip_fuel = Some(total + used);
            }
            let variation = variation_at(leg.midpoint);
            legs.push(NavlogLeg {
                distance: leg.distance,
                true_course: leg.mid_course,
                variation,
                magnetic_course: variation.map(|v| leg.mid_course.to_magnetic(v)),
                wind_correction_deg: solution.correction_deg,
                true_heading: solution.heading,
                magnetic_heading: variation.map(|v| solution.heading.to_magnetic(v)),
                ground_speed,
                time,
                elapsed,
                fuel,
                climb: Distance::from_nm(climbed)?,
                descent: Distance::from_nm(descended)?,
                end_altitude: if with_profile {
                    altitude_at(index, to - from).and_then(|feet| AltitudeAmsl::from_ft(feet).ok())
                } else {
                    None
                },
                wind: winds.get(index).copied().flatten(),
            });
        }
        // Beginnt der Sinkflug am ersten Wegpunkt, hat ihn kein Stückende
        // gemeldet.
        if descent.is_some() && top_of_descent.is_none() {
            top_of_descent = points.first().copied();
        }
        let vertical = match (vertical, with_profile) {
            (Some(plan), true) => {
                let phase = |slope: &Option<Slope>, index: usize| {
                    let (distance, time, fuel, shallowest) = totals.get(index).copied()?;
                    slope.as_ref()?;
                    (distance > 0.0).then_some(())?;
                    Some(PhaseTotals {
                        distance: Distance::from_nm(distance).ok()?,
                        time,
                        fuel: performance.fuel_flow.map(|_| fuel),
                        shallowest_ft_per_nm: shallowest,
                    })
                };
                let highest = points
                    .iter()
                    .map(|point| point.altitude)
                    .fold(None, |highest: Option<AltitudeAmsl>, altitude| {
                        Some(highest.map_or(altitude, |highest| {
                            if altitude.as_ft() > highest.as_ft() {
                                altitude
                            } else {
                                highest
                            }
                        }))
                    })
                    .unwrap_or(plan.cruise);
                Some(VerticalProfile {
                    plan,
                    top_of_climb,
                    top_of_descent,
                    reaches_cruise,
                    highest,
                    climb: phase(&climb, 0),
                    descent: phase(&descent, 1),
                    points,
                })
            }
            _ => None,
        };
        let reserve_fuel = performance
            .fuel_flow
            .map(|flow| flow.used_in(performance.reserve));
        let taxi_fuel = performance.fuel_flow.and(performance.taxi_fuel);
        let required_fuel = match (trip_fuel, reserve_fuel) {
            (Some(trip), Some(reserve)) => {
                Some(trip + reserve + taxi_fuel.unwrap_or(FuelVolume::ZERO))
            }
            _ => None,
        };
        Ok(Self {
            legs,
            performance,
            wind,
            total_distance: route.total_distance(),
            total_time: elapsed,
            trip_fuel,
            reserve_fuel,
            taxi_fuel,
            required_fuel,
            vertical,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_units::{AltitudeAmsl, MagneticVariation, Speed, TrueCourse};

    use super::{
        Navlog, NavlogError, Performance, PhasePerformance, VerticalPlan, Wind, solve_wind,
    };
    use crate::fuel::{FuelFlow, FuelVolume};
    use crate::route::{Route, Waypoint};

    fn kt(knots: f64) -> Speed {
        Speed::from_kt(knots).unwrap()
    }

    fn course(degrees: f64) -> TrueCourse {
        TrueCourse::from_degrees(degrees).unwrap()
    }

    fn wind(from: f64, knots: f64) -> Wind {
        Wind {
            from: course(from),
            speed: kt(knots),
        }
    }

    /// FLT-001: Das Winddreieck in Fällen, die sich im Kopf nachrechnen
    /// lassen. Reiner Seitenwind von links: vorhalten nach links, über Grund
    /// bleibt die Kathete (Wurzel aus 100² − 20²). Reiner Gegen- und
    /// Rückenwind ändern nur die Geschwindigkeit.
    #[test]
    fn flt_001_wind_triangle_by_hand() {
        let cross = solve_wind(course(90.0), kt(100.0), wind(360.0, 20.0), 1).unwrap();
        assert!((cross.correction_deg - -11.537).abs() < 0.001, "{cross:?}");
        assert!((cross.heading.as_degrees() - 78.463).abs() < 0.001);
        assert!((cross.ground_speed.as_kt() - 97.980).abs() < 0.001);

        let from_right = solve_wind(course(90.0), kt(100.0), wind(180.0, 20.0), 1).unwrap();
        assert!((from_right.correction_deg - 11.537).abs() < 0.001);
        assert!((from_right.heading.as_degrees() - 101.537).abs() < 0.001);

        let head = solve_wind(course(270.0), kt(100.0), wind(270.0, 25.0), 1).unwrap();
        assert!(head.correction_deg.abs() < 1e-9);
        assert!((head.ground_speed.as_kt() - 75.0).abs() < 1e-9);
        let tail = solve_wind(course(270.0), kt(100.0), wind(90.0, 25.0), 1).unwrap();
        assert!(tail.correction_deg.abs() < 1e-9);
        assert!((tail.ground_speed.as_kt() - 125.0).abs() < 1e-9);

        // Über Nord hinweg: Kurs 350, Wind aus 020 mit 30 kt bei 90 kt TAS.
        // sin(L) = 30/90 · sin(30°) = 1/6, L = 9,594°; GS = 90·cos(L) − 30·cos(30°).
        let north = solve_wind(course(350.0), kt(90.0), wind(20.0, 30.0), 1).unwrap();
        assert!((north.correction_deg - 9.594).abs() < 0.001);
        assert!((north.heading.as_degrees() - 359.594).abs() < 0.001);
        assert!((north.ground_speed.as_kt() - 62.760).abs() < 0.001);

        let calm = solve_wind(course(123.0), kt(100.0), wind(0.0, 0.0), 1).unwrap();
        assert_eq!(calm.correction_deg, 0.0);
        assert_eq!(calm.heading, course(123.0));
        assert!((calm.ground_speed.as_kt() - 100.0).abs() < 1e-9);
    }

    /// FLT-001: Wind, gegen den sich der Kurs nicht halten lässt, und
    /// unbrauchbare Eingaben sind Fehler, kein erfundenes Ergebnis.
    #[test]
    fn flt_001_impossible_wind_is_an_error() {
        assert_eq!(
            solve_wind(course(90.0), kt(60.0), wind(360.0, 60.0), 3),
            Err(NavlogError::WindTooStrong { leg: 3 })
        );
        assert_eq!(
            solve_wind(course(90.0), kt(60.0), wind(0.0, 80.0), 2),
            Err(NavlogError::WindTooStrong { leg: 2 })
        );
        assert_eq!(
            solve_wind(course(90.0), kt(60.0), wind(90.0, 60.0), 1),
            Err(NavlogError::NoProgress { leg: 1 })
        );
        assert_eq!(
            solve_wind(course(90.0), kt(60.0), wind(90.0, 75.0), 1),
            Err(NavlogError::NoProgress { leg: 1 })
        );
        assert_eq!(
            solve_wind(course(90.0), kt(0.0), wind(90.0, 5.0), 1),
            Err(NavlogError::InvalidAirspeed)
        );
        assert_eq!(
            solve_wind(course(90.0), kt(100.0), wind(90.0, -5.0), 1),
            Err(NavlogError::InvalidWind)
        );
        assert_eq!(
            FuelFlow::from_liters_per_hour(0.0),
            Err(NavlogError::InvalidFuel)
        );
        assert_eq!(
            FuelFlow::from_liters_per_hour(f64::NAN),
            Err(NavlogError::InvalidFuel)
        );
        assert_eq!(FuelVolume::from_liters(-1.0), Err(NavlogError::InvalidFuel));
        assert_eq!(FuelVolume::from_liters(40.0).unwrap().to_string(), "40.0 l");
        assert!(
            NavlogError::WindTooStrong { leg: 3 }
                .to_string()
                .contains("Leg 3")
        );
    }

    /// FLT-001: Zeit, Kraftstoff und Summen. Ein Leg genau nach Norden über
    /// einen Breitengrad am Meridian 13° Ost ist 111 257,8 m lang
    /// (GeographicLib), also 60,074 NM: bei 120 kt ohne Wind 30 min 2,2 s,
    /// bei 24 l/h 12,01 l. Die Missweisung dreht nur die missweisenden
    /// Angaben.
    #[test]
    fn flt_001_time_fuel_and_totals() {
        let route = Route::new(vec![
            Waypoint {
                name: "A".to_owned(),
                position: LatLon::new(51.0, 13.0).unwrap(),
            },
            Waypoint {
                name: "B".to_owned(),
                position: LatLon::new(52.0, 13.0).unwrap(),
            },
            Waypoint {
                name: "A".to_owned(),
                position: LatLon::new(51.0, 13.0).unwrap(),
            },
        ])
        .unwrap();
        let performance = Performance::cruise(
            kt(120.0),
            Some(FuelFlow::from_liters_per_hour(24.0).unwrap()),
            Duration::from_secs(30 * 60),
        );
        let east_4 = |_: LatLon| MagneticVariation::from_degrees_east(4.0).ok();
        let log = Navlog::compute(&route, performance, None, &east_4).unwrap();
        assert_eq!(log.legs.len(), 2);
        let out = &log.legs[0];
        assert!((out.distance.as_m() - 111_257.8).abs() < 0.1, "{out:?}");
        assert!(out.true_course.as_degrees().abs() < 1e-9);
        assert!((out.magnetic_course.unwrap().as_degrees() - 356.0).abs() < 1e-9);
        assert!((out.magnetic_heading.unwrap().as_degrees() - 356.0).abs() < 1e-9);
        assert!((out.time.as_secs_f64() - 1802.2).abs() < 0.1);
        assert!((out.fuel.unwrap().as_liters() - 12.015).abs() < 0.001);
        assert_eq!(out.elapsed, out.time);
        let back = &log.legs[1];
        assert!((back.true_course.as_degrees() - 180.0).abs() < 1e-9);
        assert!((back.magnetic_course.unwrap().as_degrees() - 176.0).abs() < 1e-9);
        assert!((log.total_time.as_secs_f64() - 3604.5).abs() < 0.2);
        assert_eq!(back.elapsed, log.total_time);
        assert!((log.trip_fuel.unwrap().as_liters() - 24.030).abs() < 0.002);
        assert!((log.reserve_fuel.unwrap().as_liters() - 12.0).abs() < 1e-9);
        assert!((log.required_fuel.unwrap().as_liters() - 36.030).abs() < 0.002);
        assert_eq!(log.total_distance, route.total_distance());

        // Mit 20 kt aus Nord: hin 100 kt, zurück 140 kt über Grund.
        let north_wind =
            Navlog::compute(&route, performance, Some(wind(0.0, 20.0)), &east_4).unwrap();
        assert!((north_wind.legs[0].ground_speed.as_kt() - 100.0).abs() < 1e-6);
        assert!((north_wind.legs[1].ground_speed.as_kt() - 140.0).abs() < 1e-6);
        assert!((north_wind.legs[0].time.as_secs_f64() - 2162.7).abs() < 0.1);
        // Hin und zurück dauert mit Wind länger als ohne.
        assert!(north_wind.total_time > log.total_time);

        // Ohne Verbrauch kein Kraftstoff, ohne Missweisung nichts Missweisendes.
        let bare = Navlog::compute(
            &route,
            Performance {
                fuel_flow: None,
                ..performance
            },
            None,
            &|_| None,
        )
        .unwrap();
        assert!(bare.legs.iter().all(|leg| leg.fuel.is_none()
            && leg.magnetic_course.is_none()
            && leg.magnetic_heading.is_none()));
        assert_eq!(
            (bare.trip_fuel, bare.reserve_fuel, bare.required_fuel),
            (None, None, None)
        );
        assert_eq!(
            Navlog::compute(
                &route,
                Performance {
                    true_airspeed: Speed::ZERO,
                    ..performance
                },
                None,
                &|_| None
            ),
            Err(NavlogError::InvalidAirspeed)
        );
        // Zu starker Wind nennt das Leg, auf dem es nicht geht.
        assert_eq!(
            Navlog::compute(&route, performance, Some(wind(180.0, 130.0)), &|_| None),
            Err(NavlogError::NoProgress { leg: 2 })
        );
    }

    fn ft(feet: f64) -> AltitudeAmsl {
        AltitudeAmsl::from_ft(feet).unwrap()
    }

    fn meridian(latitudes: &[f64]) -> Route {
        Route::new(
            latitudes
                .iter()
                .map(|lat| Waypoint {
                    name: format!("{lat}"),
                    position: LatLon::new(*lat, 13.0).unwrap(),
                })
                .collect(),
        )
        .unwrap()
    }

    /// Reise 120 kt mit 24 l/h, Steigflug 500 ft/min bei 80 kt mit 36 l/h,
    /// Sinkflug 500 ft/min bei 110 kt mit 15 l/h, 3 l fürs Rollen.
    fn with_climb() -> Performance {
        let flow = |liters: f64| Some(FuelFlow::from_liters_per_hour(liters).unwrap());
        Performance {
            climb: Some(PhasePerformance {
                rate: Speed::from_ft_per_min(500.0).unwrap(),
                true_airspeed: kt(80.0),
                fuel_flow: flow(36.0),
            }),
            descent: Some(PhasePerformance {
                rate: Speed::from_ft_per_min(500.0).unwrap(),
                true_airspeed: kt(110.0),
                fuel_flow: flow(15.0),
            }),
            taxi_fuel: Some(FuelVolume::from_liters(3.0).unwrap()),
            ..Performance::cruise(kt(120.0), flow(24.0), Duration::from_secs(30 * 60))
        }
    }

    fn heights(cruise: f64, departure: Option<f64>, destination: Option<f64>) -> VerticalPlan {
        VerticalPlan {
            cruise: ft(cruise),
            departure: departure.map(ft),
            destination: destination.map(ft),
        }
    }

    /// ACFT-002: Steig- und Sinkflug von Hand. Vom Platz in Meereshöhe auf
    /// 5000 ft mit 500 ft/min sind 10 Minuten; bei 80 kt ohne Wind 13,333 NM
    /// und mit 36 l/h 6,0 l. Zum Platz in 1000 ft sinken 4000 ft in
    /// 8 Minuten; bei 110 kt 14,667 NM und mit 15 l/h 2,0 l. Dazwischen
    /// Reiseflug mit 120 kt und 24 l/h über den Rest des Legs.
    #[test]
    fn acft_002_climb_and_descent_by_hand() {
        let route = meridian(&[51.0, 52.0]);
        let log = Navlog::compute_with_profile(
            &route,
            with_climb(),
            None,
            Some(heights(5000.0, Some(0.0), Some(1000.0))),
            &|_| None,
        )
        .unwrap();
        let length = route.total_distance().as_nm();
        let cruise_s = (length - 28.0) / 120.0 * 3600.0;
        let leg = &log.legs[0];
        assert!((leg.time.as_secs_f64() - (600.0 + cruise_s + 480.0)).abs() < 1e-6);
        let fuel = 6.0 + cruise_s / 3600.0 * 24.0 + 2.0;
        assert!((leg.fuel.unwrap().as_liters() - fuel).abs() < 1e-9);
        assert!((leg.climb.as_nm() - 40.0 / 3.0).abs() < 1e-9);
        assert!((leg.descent.as_nm() - 44.0 / 3.0).abs() < 1e-9);
        assert_eq!(leg.end_altitude, Some(ft(1000.0)));
        // Über Grund im Mittel: Strecke durch Zeit.
        let mean = length / (600.0 + cruise_s + 480.0) * 3600.0;
        assert!((leg.ground_speed.as_kt() - mean).abs() < 1e-9);
        // Der größte Teil ist Reiseflug: Dessen Steuerkurs steht da.
        assert!(leg.true_heading.as_degrees().abs() < 1e-9);

        let vertical = log.vertical.as_ref().unwrap();
        assert!(vertical.reaches_cruise);
        assert_eq!(vertical.highest, ft(5000.0));
        let top = vertical.top_of_climb.unwrap();
        assert!((top.distance.as_nm() - 40.0 / 3.0).abs() < 1e-9);
        assert!((top.elapsed.as_secs_f64() - 600.0).abs() < 1e-6);
        assert_eq!((top.leg, top.altitude), (1, ft(5000.0)));
        let down = vertical.top_of_descent.unwrap();
        assert!((down.distance.as_nm() - (length - 44.0 / 3.0)).abs() < 1e-9);
        assert!((down.elapsed.as_secs_f64() - (600.0 + cruise_s)).abs() < 1e-6);
        assert_eq!(down.altitude, ft(5000.0));
        let profile: Vec<f64> = vertical.points.iter().map(|p| p.altitude.as_ft()).collect();
        assert_eq!(profile.len(), 4);
        assert!(
            profile
                .iter()
                .zip([0.0, 5000.0, 5000.0, 1000.0])
                .all(|(got, want)| (got - want).abs() < 1e-6),
            "{profile:?}"
        );
        let climb = vertical.climb.unwrap();
        assert!((climb.time.as_secs_f64() - 600.0).abs() < 1e-6);
        assert!((climb.fuel.unwrap().as_liters() - 6.0).abs() < 1e-9);
        assert!((climb.shallowest_ft_per_nm - 375.0).abs() < 1e-9);
        let descent = vertical.descent.unwrap();
        assert!((descent.time.as_secs_f64() - 480.0).abs() < 1e-6);
        assert!((descent.fuel.unwrap().as_liters() - 2.0).abs() < 1e-9);
        assert!((descent.shallowest_ft_per_nm - 500.0 * 60.0 / 110.0).abs() < 1e-9);

        // FUEL-003: Rollen, Route und Reserve zusammen. Die Reserve rechnet
        // mit dem Verbrauch im Reiseflug: 30 Minuten sind 12 l.
        assert_eq!(log.taxi_fuel, Some(FuelVolume::from_liters(3.0).unwrap()));
        assert!((log.trip_fuel.unwrap().as_liters() - fuel).abs() < 1e-9);
        assert!((log.required_fuel.unwrap().as_liters() - (3.0 + fuel + 12.0)).abs() < 1e-9);

        // Mit Steigflug dauert der Flug länger und braucht mehr als von
        // Platz zu Platz mit Reisegeschwindigkeit.
        let flat = Navlog::compute(&route, with_climb(), None, &|_| None).unwrap();
        assert!(log.total_time > flat.total_time);
        assert!(log.trip_fuel.unwrap() > flat.trip_fuel.unwrap());
    }

    /// ACFT-002: Der Wind geht in Steig- und Sinkflug ein. Hin und zurück
    /// über einen Breitengrad mit 20 kt aus Nord: Im Steigflug nach Norden
    /// bleiben 60 kt über Grund, 10 Minuten sind 10 NM (500 ft/NM). Im
    /// Sinkflug nach Süden sind es 130 kt, 10 Minuten sind 21,667 NM
    /// (230,8 ft/NM). Reiseflug hin mit 100 kt, zurück mit 140 kt.
    #[test]
    fn acft_002_wind_shapes_climb_and_descent() {
        let route = meridian(&[51.0, 52.0, 51.0]);
        let log = Navlog::compute_with_profile(
            &route,
            with_climb(),
            Some(wind(0.0, 20.0)),
            Some(heights(5000.0, Some(0.0), Some(0.0))),
            &|_| None,
        )
        .unwrap();
        let out = route.legs()[0].distance.as_nm();
        let back = route.legs()[1].distance.as_nm();
        let out_s = 600.0 + (out - 10.0) / 100.0 * 3600.0;
        let back_s = (back - 130.0 / 6.0) / 140.0 * 3600.0 + 600.0;
        assert!((log.legs[0].time.as_secs_f64() - out_s).abs() < 1e-6);
        assert!((log.legs[1].time.as_secs_f64() - back_s).abs() < 1e-6);
        assert!((log.legs[0].climb.as_nm() - 10.0).abs() < 1e-9);
        assert_eq!(log.legs[0].descent.as_nm(), 0.0);
        assert!((log.legs[1].descent.as_nm() - 130.0 / 6.0).abs() < 1e-9);
        assert_eq!(log.legs[0].end_altitude, Some(ft(5000.0)));
        let fuel_out = 6.0 + (out - 10.0) / 100.0 * 24.0;
        let fuel_back = (back - 130.0 / 6.0) / 140.0 * 24.0 + 2.5;
        assert!((log.legs[0].fuel.unwrap().as_liters() - fuel_out).abs() < 1e-9);
        assert!((log.legs[1].fuel.unwrap().as_liters() - fuel_back).abs() < 1e-9);
        let vertical = log.vertical.unwrap();
        assert!((vertical.climb.unwrap().shallowest_ft_per_nm - 500.0).abs() < 1e-9);
        assert!((vertical.descent.unwrap().shallowest_ft_per_nm - 3000.0 / 13.0).abs() < 1e-9);
        assert_eq!(vertical.top_of_descent.unwrap().leg, 2);
        // Start, Ende des Steigflugs, Wendepunkt, Beginn des Sinkflugs, Ziel.
        assert_eq!(vertical.points.len(), 5);
    }

    /// ACFT-002: Ist die Route zu kurz für die Reiseflughöhe, geht der
    /// Steigflug in den Sinkflug über, wo beide gleich hoch sind. Ohne Wind
    /// steigt das Flugzeug mit 375 ft/NM und sinkt mit 272,73 ft/NM; die
    /// Geraden treffen sich bei 272,73 / 647,73 = 42,105 % der Strecke.
    #[test]
    fn acft_002_short_route_never_reaches_cruise() {
        let route = meridian(&[51.0, 51.1]);
        let length = route.total_distance().as_nm();
        let log = Navlog::compute_with_profile(
            &route,
            with_climb(),
            None,
            Some(heights(5000.0, Some(0.0), Some(0.0))),
            &|_| None,
        )
        .unwrap();
        let meeting = length * (3000.0 / 11.0) / (375.0 + 3000.0 / 11.0);
        let vertical = log.vertical.as_ref().unwrap();
        assert!(!vertical.reaches_cruise);
        assert!((vertical.highest.as_ft() - 375.0 * meeting).abs() < 1e-6);
        assert!(vertical.highest.as_ft() < 1000.0);
        let top = vertical.top_of_climb.unwrap();
        assert!((top.distance.as_nm() - meeting).abs() < 1e-9);
        assert_eq!(vertical.top_of_descent.unwrap().distance, top.distance);
        let time = meeting / 80.0 * 3600.0 + (length - meeting) / 110.0 * 3600.0;
        assert!((log.total_time.as_secs_f64() - time).abs() < 1e-6);
        assert!((log.legs[0].climb.as_nm() - meeting).abs() < 1e-9);
        assert!((log.legs[0].descent.as_nm() - (length - meeting)).abs() < 1e-9);
        assert_eq!(vertical.points.len(), 3);
    }

    /// ACFT-002: Ein Steigflug über mehrere Legs, und was ohne Angaben gilt.
    /// Das erste Leg (ein Zehntel Breitengrad, rund 6 NM) liegt ganz im
    /// Steigflug: 80 kt über Grund, am Ende 375 ft/NM mal seine Länge hoch.
    #[test]
    fn acft_002_climb_over_several_legs_and_missing_data() {
        let route = meridian(&[51.0, 51.1, 52.0]);
        let first = route.legs()[0].distance.as_nm();
        let plan = heights(5000.0, Some(0.0), None);
        let log = Navlog::compute_with_profile(&route, with_climb(), None, Some(plan), &|_| None)
            .unwrap();
        assert!((log.legs[0].ground_speed.as_kt() - 80.0).abs() < 1e-9);
        assert_eq!(log.legs[0].climb, log.legs[0].distance);
        assert!((log.legs[0].end_altitude.unwrap().as_ft() - 375.0 * first).abs() < 1e-6);
        assert!((log.legs[1].climb.as_nm() - (40.0 / 3.0 - first)).abs() < 1e-9);
        let vertical = log.vertical.as_ref().unwrap();
        assert_eq!(vertical.top_of_climb.unwrap().leg, 2);
        // Das Ziel ist kein Flugplatz: kein Sinkflug, der Flug endet in
        // Reiseflughöhe.
        assert_eq!((vertical.top_of_descent, vertical.descent), (None, None));
        assert_eq!(log.legs[1].end_altitude, Some(ft(5000.0)));
        assert!(vertical.reaches_cruise);

        // Ohne Höhen, ohne Platzhöhen oder ohne Steig- und Sinkflug im
        // Profil: dasselbe Navlog wie von Platz zu Platz (FLT-001).
        let flat = Navlog::compute(&route, with_climb(), None, &|_| None).unwrap();
        assert_eq!(flat.vertical, None);
        assert!(flat.legs.iter().all(|leg| leg.end_altitude.is_none()
            && leg.climb.as_m() == 0.0
            && leg.descent.as_m() == 0.0));
        let no_fields = Navlog::compute_with_profile(
            &route,
            with_climb(),
            None,
            Some(heights(5000.0, None, None)),
            &|_| None,
        )
        .unwrap();
        assert_eq!(no_fields, flat);
        let cruise_only = Performance {
            climb: None,
            descent: None,
            ..with_climb()
        };
        let no_profile =
            Navlog::compute_with_profile(&route, cruise_only, None, Some(plan), &|_| None).unwrap();
        assert_eq!(
            no_profile.legs,
            Navlog::compute(&route, cruise_only, None, &|_| None)
                .unwrap()
                .legs
        );
        assert_eq!(no_profile.vertical, None);
        // Ein Platz über der Reiseflughöhe: Von dort wird nicht gestiegen.
        let high_field = Navlog::compute_with_profile(
            &route,
            with_climb(),
            None,
            Some(heights(1500.0, Some(2000.0), None)),
            &|_| None,
        )
        .unwrap();
        assert_eq!(high_field.vertical, None);

        // Nennt der Steigflug keinen eigenen Verbrauch, gilt der des
        // Reiseflugs; ohne Verbrauch im Reiseflug gibt es keinen Kraftstoff.
        let mut same_flow = with_climb();
        same_flow.climb.as_mut().unwrap().fuel_flow = None;
        let log =
            Navlog::compute_with_profile(&route, same_flow, None, Some(plan), &|_| None).unwrap();
        assert!(
            (log.vertical
                .unwrap()
                .climb
                .unwrap()
                .fuel
                .unwrap()
                .as_liters()
                - 4.0)
                .abs()
                < 1e-9
        );
        let no_flow = Performance {
            fuel_flow: None,
            ..with_climb()
        };
        let log =
            Navlog::compute_with_profile(&route, no_flow, None, Some(plan), &|_| None).unwrap();
        assert_eq!(
            (log.trip_fuel, log.taxi_fuel, log.required_fuel),
            (None, None, None)
        );
        assert!(log.legs.iter().all(|leg| leg.fuel.is_none()));
        assert_eq!(log.vertical.unwrap().climb.unwrap().fuel, None);
        // Wind, gegen den sich im Steigflug der Kurs nicht halten lässt.
        assert_eq!(
            Navlog::compute_with_profile(
                &route,
                with_climb(),
                Some(wind(90.0, 90.0)),
                Some(plan),
                &|_| None
            ),
            Err(NavlogError::WindTooStrong { leg: 1 })
        );
    }

    /// WX-004: Ein Wind je Leg. Hin und zurück über einen Breitengrad mit
    /// 120 kt: auf dem Hinweg 20 kt aus Nord, also 100 kt über Grund, auf
    /// dem Rückweg Windstille, also 120 kt. Jedes Leg nennt seinen Wind;
    /// derselbe Wind auf allen Legs steht auch am Navlog.
    #[test]
    fn wx_004_one_wind_per_leg() {
        let route = meridian(&[51.0, 52.0, 51.0]);
        let performance = Performance::cruise(
            kt(120.0),
            Some(FuelFlow::from_liters_per_hour(24.0).unwrap()),
            Duration::ZERO,
        );
        let north = wind(0.0, 20.0);
        let log =
            Navlog::compute_with_winds(&route, performance, &[Some(north), None], None, &|_| None)
                .unwrap();
        assert!((log.legs[0].ground_speed.as_kt() - 100.0).abs() < 1e-6);
        assert!((log.legs[1].ground_speed.as_kt() - 120.0).abs() < 1e-6);
        assert_eq!(log.legs[0].wind, Some(north));
        assert_eq!(log.legs[1].wind, None);
        assert_eq!(log.wind, None, "zwei verschiedene Winde");
        // 60,074 NM mit 100 kt und mit 120 kt.
        assert!((log.legs[0].time.as_secs_f64() - 2162.7).abs() < 0.1);
        assert!((log.legs[1].time.as_secs_f64() - 1802.2).abs() < 0.1);
        assert!((log.total_time.as_secs_f64() - 3964.9).abs() < 0.2);

        // Seitenwind nur auf dem zweiten Leg: Nur dort wird vorgehalten.
        let west = wind(270.0, 30.0);
        let crossed =
            Navlog::compute_with_winds(&route, performance, &[None, Some(west)], None, &|_| None)
                .unwrap();
        assert!(crossed.legs[0].wind_correction_deg.abs() < 1e-9);
        // Kurs 180 mit Wind von rechts: Luvwinkel nach rechts, asin(30/120).
        assert!((crossed.legs[1].wind_correction_deg - 14.4775).abs() < 1e-3);

        // Derselbe Wind auf beiden Legs ist dasselbe wie ein Wind für die
        // ganze Route.
        let both = Navlog::compute_with_winds(
            &route,
            performance,
            &[Some(north), Some(north)],
            None,
            &|_| None,
        )
        .unwrap();
        let whole = Navlog::compute(&route, performance, Some(north), &|_| None).unwrap();
        assert_eq!(both, whole);
        assert_eq!(both.wind, Some(north));

        // Ein Wind zu wenig oder zu viel ist ein Fehler, kein stilles Raten.
        assert_eq!(
            Navlog::compute_with_winds(&route, performance, &[Some(north)], None, &|_| None),
            Err(NavlogError::WindCount { legs: 2, winds: 1 })
        );
        // Der Fehler nennt das Leg, auf dem der Wind zu stark ist.
        assert_eq!(
            Navlog::compute_with_winds(
                &route,
                performance,
                &[None, Some(wind(90.0, 130.0))],
                None,
                &|_| None
            ),
            Err(NavlogError::WindTooStrong { leg: 2 })
        );
        assert_eq!(
            NavlogError::WindTooStrong { leg: 2 }.with_leg_offset(3),
            NavlogError::WindTooStrong { leg: 5 }
        );
    }

    /// WX-004: Der Wind eines Legs gilt dort auch im Steigflug. Von einem
    /// Platz auf Meereshöhe auf 3000 ft mit 500 ft/min und 80 kt: bei
    /// Windstille 6 min und 8 NM; mit 20 kt Gegenwind auf dem ersten Leg
    /// dieselben 6 min, aber nur 6 NM.
    #[test]
    fn wx_004_leg_wind_applies_in_the_climb() {
        let route = meridian(&[51.0, 52.0, 53.0]);
        let plan = heights(3000.0, Some(0.0), None);
        let calm =
            Navlog::compute_with_winds(&route, with_climb(), &[None, None], Some(plan), &|_| None)
                .unwrap();
        let climb = calm.vertical.unwrap().climb.unwrap();
        assert!((climb.distance.as_nm() - 8.0).abs() < 1e-6);
        let headwind = Navlog::compute_with_winds(
            &route,
            with_climb(),
            &[Some(wind(0.0, 20.0)), None],
            Some(plan),
            &|_| None,
        )
        .unwrap();
        let climb = headwind.vertical.unwrap().climb.unwrap();
        assert!((climb.distance.as_nm() - 6.0).abs() < 1e-6);
        assert!((climb.time.as_secs_f64() - 360.0).abs() < 1e-6);
    }
}
