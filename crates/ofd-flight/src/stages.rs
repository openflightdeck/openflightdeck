//! Etappen: eine Route mit Zwischenlandungen (FLT-006).
//!
//! Eine Zwischenlandung teilt die Route in Etappen. Jede Etappe ist ein
//! eigener Flug von Platz zu Platz: mit eigenem Steigflug vom Platz, eigenem
//! Sinkflug zum nächsten, eigenem Kraftstoff fürs Rollen und einem eigenen
//! Urteil zum Kraftstoff. Die Reserve muss bei jeder Landung da sein, nicht
//! erst bei der letzten.
//!
//! # Was gerechnet wird
//!
//! - Jede Etappe bekommt ihr eigenes [`Navlog`], gerechnet für ihren Teil
//!   der Route ([`crate::Route::section`]).
//! - Das Navlog des ganzen Flugs ([`StagedNavlog::whole`]) reiht die Legs
//!   aller Etappen aneinander. Seine Flugzeit ist die Summe der Flugzeiten;
//!   die Zeit am Boden zählt nicht dazu und steht an der Etappe
//!   ([`Stage::ground_time`]). Wann ein Leg endet, sagt
//!   [`StagedNavlog::elapsed_with_stops`] mit den Standzeiten davor.
//! - Der Kraftstoff ([`staged_fuel_plan`]) geht von Etappe zu Etappe: Was
//!   bei der Landung im Tank ist, ist beim nächsten Anlassen an Bord, es sei
//!   denn, der Pilot gibt an, was er dort tankt
//!   ([`Stopover::fuel_on_departure`]).
//!
//! Ohne Zwischenlandung gibt es genau eine Etappe, und ihr Navlog ist das
//! des ganzen Flugs.

use std::time::Duration;

use ofd_geo::LatLon;
use ofd_units::{AltitudeAmsl, Distance, MagneticVariation};

use crate::fuel::FuelVolume;
use crate::fuelplan::{FuelError, FuelPlan, FuelVerdict, fuel_plan};
use crate::navlog::{
    Navlog, NavlogError, Performance, PhaseTotals, VerticalMark, VerticalPlan, VerticalProfile,
    Wind,
};
use crate::route::Route;

/// Eine Zwischenlandung auf der Route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stopover {
    /// Nummer des Wegpunkts in der Route, ab 0. Weder der erste noch der
    /// letzte: Dort beginnt und endet der Flug ohnehin.
    pub waypoint: usize,
    /// Die Platzhöhe, wenn sie bekannt ist: Ziel des Sinkflugs dorthin und
    /// Beginn des Steigflugs von dort.
    pub elevation: Option<AltitudeAmsl>,
    /// Zeit am Boden zwischen Landung und Abheben.
    pub ground_time: Duration,
    /// Kraftstoff an Bord vor dem Anlassen zum Weiterflug, wenn dort getankt
    /// wird. `None` heißt: Es bleibt, was bei der Landung im Tank ist.
    pub fuel_on_departure: Option<FuelVolume>,
}

/// Eine Etappe: der Flug zwischen zwei Landungen.
#[derive(Debug, Clone, PartialEq)]
pub struct Stage {
    /// Nummer des ersten Wegpunkts der Etappe in der Route, ab 0.
    pub first_waypoint: usize,
    /// Nummer des letzten Wegpunkts der Etappe in der Route, ab 0.
    pub last_waypoint: usize,
    /// Das Navlog der Etappe. Strecken und Zeiten zählen ab ihrem ersten
    /// Wegpunkt.
    pub navlog: Navlog,
    /// Zeit vom Abheben zur ersten Etappe bis zum Abheben zu dieser: die
    /// Flug- und Standzeiten davor.
    pub departs_after: Duration,
    /// Zeit am Boden nach der Landung dieser Etappe; null bei der letzten.
    pub ground_time: Duration,
    /// Kraftstoff an Bord vor dem Anlassen zu dieser Etappe, wenn der Pilot
    /// angegeben hat, was er an dem Platz tankt. Bei der ersten Etappe
    /// `None`: Dort gilt die Angabe zum Flug.
    pub fuel_on_departure: Option<FuelVolume>,
}

impl Stage {
    /// Zeit vom Abheben zur ersten Etappe bis zur Landung dieser.
    #[must_use]
    pub fn lands_after(&self) -> Duration {
        self.departs_after.saturating_add(self.navlog.total_time)
    }
}

/// Das Navlog eines Flugs in Etappen.
#[derive(Debug, Clone, PartialEq)]
pub struct StagedNavlog {
    /// Das Navlog des ganzen Flugs: die Legs aller Etappen hintereinander.
    /// Zeiten sind Flugzeiten ohne die Zeit am Boden; der Kraftstoff fürs
    /// Rollen zählt je Etappe einmal, die Reserve einmal.
    pub whole: Navlog,
    /// Die Etappen in Flugrichtung, mindestens eine.
    pub stages: Vec<Stage>,
}

impl StagedNavlog {
    /// Rechnet das Navlog für `route` mit den Zwischenlandungen `stops`.
    ///
    /// `winds` nennt den Wind je Leg der ganzen Route wie bei
    /// [`Navlog::compute_with_winds`]. `vertical` nennt die Reiseflughöhe
    /// und die Platzhöhen am ersten und letzten Wegpunkt; die Platzhöhen der
    /// Zwischenlandungen stehen in `stops`. Die Zwischenlandungen müssen in
    /// Flugrichtung geordnet sein und zwischen dem ersten und dem letzten
    /// Wegpunkt liegen.
    pub fn compute(
        route: &Route,
        stops: &[Stopover],
        performance: Performance,
        winds: &[Option<Wind>],
        vertical: Option<VerticalPlan>,
        variation_at: &dyn Fn(LatLon) -> Option<MagneticVariation>,
    ) -> Result<Self, NavlogError> {
        let last_waypoint = route.waypoints().len().saturating_sub(1);
        if winds.len() != route.legs().len() {
            return Err(NavlogError::WindCount {
                legs: route.legs().len(),
                winds: winds.len(),
            });
        }
        let mut previous = 0;
        for stop in stops {
            if stop.waypoint <= previous || stop.waypoint >= last_waypoint {
                return Err(NavlogError::InvalidStop {
                    waypoint: stop.waypoint,
                });
            }
            previous = stop.waypoint;
        }

        let mut stages = Vec::with_capacity(stops.len() + 1);
        let mut first = 0;
        let mut departs_after = Duration::ZERO;
        let mut departure_field = vertical.and_then(|plan| plan.departure);
        let mut refuelled = None;
        // Jede Zwischenlandung beendet eine Etappe, das Ziel die letzte.
        let ends = stops
            .iter()
            .map(Some)
            .chain(std::iter::once(None))
            .collect::<Vec<_>>();
        for end in ends {
            let last = end.map_or(last_waypoint, |stop| stop.waypoint);
            let section = route
                .section(first, last)
                .ok_or(NavlogError::InvalidStop { waypoint: last })?;
            let plan = vertical.map(|plan| VerticalPlan {
                cruise: plan.cruise,
                departure: departure_field,
                destination: match end {
                    Some(stop) => stop.elevation,
                    None => plan.destination,
                },
            });
            let navlog = Navlog::compute_with_winds(
                &section,
                performance,
                winds.get(first..last).unwrap_or(&[]),
                plan,
                variation_at,
            )
            .map_err(|err| err.with_leg_offset(first))?;
            let ground_time = end.map_or(Duration::ZERO, |stop| stop.ground_time);
            let next_departure = departs_after
                .saturating_add(navlog.total_time)
                .saturating_add(ground_time);
            stages.push(Stage {
                first_waypoint: first,
                last_waypoint: last,
                navlog,
                departs_after,
                ground_time,
                fuel_on_departure: refuelled,
            });
            departs_after = next_departure;
            first = last;
            departure_field = end.and_then(|stop| stop.elevation);
            refuelled = end.and_then(|stop| stop.fuel_on_departure);
        }
        let whole = join(route, &stages, performance, winds, vertical)?;
        Ok(Self { whole, stages })
    }

    /// Die Zeit am Boden bei allen Zwischenlandungen zusammen.
    #[must_use]
    pub fn ground_time(&self) -> Duration {
        self.stages.iter().fold(Duration::ZERO, |sum, stage| {
            sum.saturating_add(stage.ground_time)
        })
    }

    /// Zeit vom ersten Abheben bis zur letzten Landung: Flugzeiten und
    /// Standzeiten zusammen.
    #[must_use]
    pub fn duration(&self) -> Duration {
        self.whole.total_time.saturating_add(self.ground_time())
    }

    /// Die Nummer der Etappe (ab 0), zu der das Leg `leg` (ab 0) gehört.
    #[must_use]
    pub fn stage_of_leg(&self, leg: usize) -> Option<usize> {
        self.stages
            .iter()
            .position(|stage| leg >= stage.first_waypoint && leg < stage.last_waypoint)
    }

    /// Zeit vom ersten Abheben bis zum Ende des Legs `leg` (ab 0), mit den
    /// Standzeiten der Zwischenlandungen davor. Damit steht fest, wann der
    /// Flug an einem Wegpunkt ist.
    #[must_use]
    pub fn elapsed_with_stops(&self, leg: usize) -> Option<Duration> {
        let stage = self.stages.get(self.stage_of_leg(leg)?)?;
        let within = stage.navlog.legs.get(leg - stage.first_waypoint)?;
        Some(stage.departs_after.saturating_add(within.elapsed))
    }
}

/// Reiht die Navlogs der Etappen zum Navlog des ganzen Flugs.
fn join(
    route: &Route,
    stages: &[Stage],
    performance: Performance,
    winds: &[Option<Wind>],
    vertical: Option<VerticalPlan>,
) -> Result<Navlog, NavlogError> {
    if let [only] = stages {
        return Ok(only.navlog.clone());
    }
    let sum = |pick: &dyn Fn(&Navlog) -> Option<FuelVolume>| {
        stages
            .iter()
            .filter_map(|stage| pick(&stage.navlog))
            .reduce(|sum, fuel| sum + fuel)
    };
    let trip_fuel = sum(&|navlog| navlog.trip_fuel);
    let taxi_fuel = sum(&|navlog| navlog.taxi_fuel);
    let reserve_fuel = stages.first().and_then(|stage| stage.navlog.reserve_fuel);
    let required_fuel = match (trip_fuel, reserve_fuel) {
        (Some(trip), Some(reserve)) => Some(trip + reserve + taxi_fuel.unwrap_or(FuelVolume::ZERO)),
        _ => None,
    };

    let mut legs = Vec::with_capacity(route.legs().len());
    let mut flown = Duration::ZERO;
    for stage in stages {
        for leg in &stage.navlog.legs {
            let mut leg = *leg;
            leg.elapsed = leg.elapsed.saturating_add(flown);
            legs.push(leg);
        }
        flown = flown.saturating_add(stage.navlog.total_time);
    }

    let wind = winds
        .first()
        .copied()
        .flatten()
        .filter(|first| winds.iter().all(|other| *other == Some(*first)));
    Ok(Navlog {
        legs,
        performance,
        wind,
        total_distance: route.total_distance(),
        total_time: flown,
        trip_fuel,
        reserve_fuel,
        taxi_fuel,
        required_fuel,
        vertical: joined_profile(route, stages, vertical)?,
    })
}

/// Der Höhenverlauf des ganzen Flugs: die Verläufe der Etappen
/// hintereinander. An jeder Zwischenlandung führt er bis auf die Platzhöhe.
fn joined_profile(
    route: &Route,
    stages: &[Stage],
    vertical: Option<VerticalPlan>,
) -> Result<Option<VerticalProfile>, NavlogError> {
    let Some(plan) = vertical else {
        return Ok(None);
    };
    if stages.iter().all(|stage| stage.navlog.vertical.is_none()) {
        return Ok(None);
    }
    let mut points: Vec<VerticalMark> = Vec::new();
    let mut top_of_climb = None;
    let mut top_of_descent = None;
    let mut reaches_cruise = true;
    let mut totals: [Option<PhaseTotals>; 2] = [None, None];
    let mut flown = Duration::ZERO;
    let add = |total: &mut Option<PhaseTotals>, phase: Option<PhaseTotals>| {
        let Some(phase) = phase else { return };
        *total = Some(match *total {
            None => phase,
            Some(sum) => PhaseTotals {
                distance: sum.distance + phase.distance,
                time: sum.time.saturating_add(phase.time),
                fuel: match (sum.fuel, phase.fuel) {
                    (Some(a), Some(b)) => Some(a + b),
                    (a, b) => a.or(b),
                },
                shallowest_ft_per_nm: sum.shallowest_ft_per_nm.min(phase.shallowest_ft_per_nm),
            },
        });
    };
    for (number, stage) in stages.iter().enumerate() {
        let start = route
            .legs()
            .get(stage.first_waypoint)
            .map_or(Distance::ZERO, |leg| leg.start_distance);
        let shifted = |mark: VerticalMark| VerticalMark {
            distance: start + mark.distance,
            elapsed: flown.saturating_add(mark.elapsed),
            leg: mark.leg + stage.first_waypoint,
            altitude: mark.altitude,
        };
        let marks: Vec<VerticalMark> = match &stage.navlog.vertical {
            Some(profile) => {
                reaches_cruise &= profile.reaches_cruise;
                if number == 0 {
                    top_of_climb = profile.top_of_climb.map(shifted);
                }
                if number + 1 == stages.len() {
                    top_of_descent = profile.top_of_descent.map(shifted);
                }
                if let Some(total) = totals.first_mut() {
                    add(total, profile.climb);
                }
                if let Some(total) = totals.get_mut(1) {
                    add(total, profile.descent);
                }
                profile.points.iter().copied().map(shifted).collect()
            }
            // Eine Etappe ohne Steig- und Sinkflug liegt ganz in
            // Reiseflughöhe.
            None => vec![
                shifted(VerticalMark {
                    distance: Distance::ZERO,
                    elapsed: Duration::ZERO,
                    leg: 1,
                    altitude: plan.cruise,
                }),
                shifted(VerticalMark {
                    distance: stage.navlog.total_distance,
                    elapsed: stage.navlog.total_time,
                    leg: stage.navlog.legs.len().max(1),
                    altitude: plan.cruise,
                }),
            ],
        };
        for mark in marks {
            // Der Platz der Zwischenlandung steht am Ende der einen und am
            // Anfang der nächsten Etappe; einmal genügt.
            let repeated = points.last().is_some_and(|last| {
                last.distance == mark.distance && last.altitude == mark.altitude
            });
            if !repeated {
                points.push(mark);
            }
        }
        flown = flown.saturating_add(stage.navlog.total_time);
    }
    let highest = points
        .iter()
        .map(|point| point.altitude)
        .reduce(|highest, altitude| {
            if altitude.as_ft() > highest.as_ft() {
                altitude
            } else {
                highest
            }
        })
        .unwrap_or(plan.cruise);
    let [climb, descent] = totals;
    Ok(Some(VerticalProfile {
        plan,
        points,
        top_of_climb,
        top_of_descent,
        reaches_cruise,
        highest,
        climb,
        descent,
    }))
}

/// Der Kraftstoff eines Flugs in Etappen.
#[derive(Debug, Clone, PartialEq)]
pub struct StagedFuel {
    /// Der Kraftstoff über den ganzen Flug: an Bord beim ersten Anlassen,
    /// Rest an jedem Wegpunkt und bei der letzten Landung. Das Ergebnis ist
    /// das schlechteste aller Etappen, denn die Reserve muss bei jeder
    /// Landung da sein.
    pub whole: FuelPlan,
    /// Der Kraftstoff je Etappe, eine je Etappe des Navlogs.
    pub stages: Vec<FuelPlan>,
}

impl StagedFuel {
    /// Die Nummer der Etappe (ab 0) mit dem schlechtesten Ergebnis; bei
    /// gleichem Ergebnis die frühere.
    #[must_use]
    pub fn worst_stage(&self) -> usize {
        let mut worst = 0;
        let mut rank = 0;
        for (index, plan) in self.stages.iter().enumerate() {
            let this = verdict_rank(plan.verdict);
            if this > rank {
                rank = this;
                worst = index;
            }
        }
        worst
    }
}

fn verdict_rank(verdict: FuelVerdict) -> u8 {
    match verdict {
        FuelVerdict::Sufficient => 0,
        FuelVerdict::IntoReserve { .. } => 1,
        FuelVerdict::Insufficient { .. } => 2,
    }
}

/// Beurteilt den Kraftstoff für einen Flug in Etappen.
///
/// Für die erste Etappe gilt, was [`fuel_plan`] sagt: `on_board` ist die
/// Angabe des Piloten, ohne sie gilt der volle Tank `usable`. Für jede
/// weitere Etappe ist an Bord, was bei der Landung davor im Tank war, oder
/// was der Pilot für den Platz als getankt angegeben hat. `Ok(None)`, wenn
/// sich schon die erste Etappe nicht beurteilen lässt.
pub fn staged_fuel_plan(
    navlog: &StagedNavlog,
    on_board: Option<FuelVolume>,
    usable: Option<FuelVolume>,
) -> Result<Option<StagedFuel>, FuelError> {
    let mut stages: Vec<FuelPlan> = Vec::with_capacity(navlog.stages.len());
    for stage in &navlog.stages {
        let aboard = match stages.last() {
            None => on_board,
            Some(previous) => Some(stage.fuel_on_departure.unwrap_or(previous.at_landing)),
        };
        let Some(plan) = fuel_plan(&stage.navlog, aboard, usable)? else {
            return Ok(None);
        };
        stages.push(plan);
    }
    let (Some(first), Some(last)) = (stages.first(), stages.last()) else {
        return Ok(None);
    };
    if stages.len() == 1 {
        return Ok(Some(StagedFuel {
            whole: first.clone(),
            stages,
        }));
    }
    let total = |pick: &dyn Fn(&FuelPlan) -> FuelVolume| {
        stages
            .iter()
            .map(pick)
            .fold(FuelVolume::ZERO, |sum, fuel| sum + fuel)
    };
    // Ein Eintrag je Wegpunkt der Route: An einer Zwischenlandung steht,
    // was bei der Landung dort im Tank ist.
    let mut at_waypoints = Vec::new();
    for (index, plan) in stages.iter().enumerate() {
        at_waypoints.extend(plan.at_waypoints.iter().skip(usize::from(index > 0)));
    }
    let worst = stages
        .iter()
        .map(|plan| plan.verdict)
        .reduce(|worst, verdict| match (worst, verdict) {
            (FuelVerdict::IntoReserve { taken }, FuelVerdict::IntoReserve { taken: other })
                if other > taken =>
            {
                verdict
            }
            _ if verdict_rank(verdict) > verdict_rank(worst) => verdict,
            _ => worst,
        })
        .unwrap_or(first.verdict);
    let short_of_reserve =
        stages
            .iter()
            .map(|plan| plan.short_of_reserve)
            .fold(
                FuelVolume::ZERO,
                |most, short| if short > most { short } else { most },
            );
    let whole = FuelPlan {
        on_board: first.on_board,
        assumed_full: first.assumed_full,
        fuel_flow: first.fuel_flow,
        taxi: first
            .taxi
            .map(|_| total(&|plan| plan.taxi.unwrap_or(FuelVolume::ZERO))),
        at_takeoff: first.at_takeoff,
        includes_climb: stages.iter().any(|plan| plan.includes_climb),
        trip: total(&|plan| plan.trip),
        reserve: first.reserve,
        reserve_time: first.reserve_time,
        at_waypoints,
        at_landing: last.at_landing,
        time_at_landing: last.time_at_landing,
        short_of_reserve,
        verdict: worst,
    };
    Ok(Some(StagedFuel { whole, stages }))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_units::{AltitudeAmsl, Speed, TrueCourse};

    use super::{StagedNavlog, Stopover, staged_fuel_plan};
    use crate::fuel::{FuelFlow, FuelVolume};
    use crate::fuelplan::{FuelAtWaypoint, FuelVerdict};
    use crate::navlog::{Navlog, NavlogError, Performance, PhasePerformance, VerticalPlan, Wind};
    use crate::route::{Route, Waypoint};

    fn kt(knots: f64) -> Speed {
        Speed::from_kt(knots).unwrap()
    }

    fn ft(feet: f64) -> AltitudeAmsl {
        AltitudeAmsl::from_ft(feet).unwrap()
    }

    fn liters(value: f64) -> FuelVolume {
        FuelVolume::from_liters(value).unwrap()
    }

    /// Wegpunkte auf dem Meridian 13° Ost.
    fn meridian(latitudes: &[f64]) -> Route {
        Route::new(
            latitudes
                .iter()
                .enumerate()
                .map(|(index, lat)| Waypoint {
                    name: format!("P{index}"),
                    position: LatLon::new(*lat, 13.0).unwrap(),
                })
                .collect(),
        )
        .unwrap()
    }

    /// Reise 120 kt mit 24 l/h, 30 Minuten Reserve, 3 l fürs Rollen.
    fn cruise_only() -> Performance {
        Performance {
            taxi_fuel: Some(liters(3.0)),
            ..Performance::cruise(
                kt(120.0),
                Some(FuelFlow::from_liters_per_hour(24.0).unwrap()),
                Duration::from_secs(30 * 60),
            )
        }
    }

    /// Dazu Steigflug 500 ft/min bei 80 kt mit 36 l/h und Sinkflug
    /// 500 ft/min bei 110 kt mit 15 l/h.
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
            ..cruise_only()
        }
    }

    fn stop(waypoint: usize, minutes: u64) -> Stopover {
        Stopover {
            waypoint,
            elevation: None,
            ground_time: Duration::from_secs(minutes * 60),
            fuel_on_departure: None,
        }
    }

    /// FLT-006: Hin und zurück über einen Breitengrad mit einer
    /// Zwischenlandung am Wendepunkt. Jedes Leg ist 60,074 NM lang, bei
    /// 120 kt also 30 min 2,2 s und 12,015 l. Die Flugzeit des ganzen Flugs
    /// ist die Summe; die 45 Minuten am Boden zählen nicht zur Flugzeit,
    /// aber zur Dauer. Rollen zählt je Etappe, die Reserve einmal.
    #[test]
    fn flt_006_stages_by_hand() {
        let route = meridian(&[51.0, 52.0, 51.0]);
        let staged = StagedNavlog::compute(
            &route,
            &[stop(1, 45)],
            cruise_only(),
            &[None, None],
            None,
            &|_| None,
        )
        .unwrap();
        assert_eq!(staged.stages.len(), 2);
        let (out, back) = (&staged.stages[0], &staged.stages[1]);
        assert_eq!((out.first_waypoint, out.last_waypoint), (0, 1));
        assert_eq!((back.first_waypoint, back.last_waypoint), (1, 2));
        assert!((out.navlog.total_time.as_secs_f64() - 1802.2).abs() < 0.1);
        assert!((back.navlog.total_time.as_secs_f64() - 1802.2).abs() < 0.1);
        assert_eq!(out.departs_after, Duration::ZERO);
        assert_eq!(out.ground_time, Duration::from_secs(45 * 60));
        assert_eq!(back.ground_time, Duration::ZERO);
        // Die zweite Etappe hebt nach Flugzeit und Standzeit der ersten ab.
        assert!((back.departs_after.as_secs_f64() - (1802.2 + 2700.0)).abs() < 0.1);
        assert!((back.lands_after().as_secs_f64() - (3604.5 + 2700.0)).abs() < 0.2);

        let whole = &staged.whole;
        assert_eq!(whole.legs.len(), 2);
        assert!((whole.total_time.as_secs_f64() - 3604.5).abs() < 0.2);
        assert_eq!(whole.legs[1].elapsed, whole.total_time);
        assert_eq!(whole.total_distance, route.total_distance());
        assert!((whole.trip_fuel.unwrap().as_liters() - 24.030).abs() < 0.002);
        assert!((whole.taxi_fuel.unwrap().as_liters() - 6.0).abs() < 1e-9);
        assert!((whole.reserve_fuel.unwrap().as_liters() - 12.0).abs() < 1e-9);
        assert!((whole.required_fuel.unwrap().as_liters() - 42.030).abs() < 0.002);
        assert_eq!(staged.ground_time(), Duration::from_secs(45 * 60));
        assert!((staged.duration().as_secs_f64() - (3604.5 + 2700.0)).abs() < 0.2);
        assert_eq!(staged.stage_of_leg(0), Some(0));
        assert_eq!(staged.stage_of_leg(1), Some(1));
        assert_eq!(staged.stage_of_leg(2), None);
        // Am Ende des zweiten Legs sind Flugzeit und Standzeit vergangen.
        assert_eq!(staged.elapsed_with_stops(0), Some(out.navlog.total_time));
        assert_eq!(staged.elapsed_with_stops(1), Some(back.lands_after()));
    }

    /// FLT-006: Ohne Zwischenlandung gibt es eine Etappe, und das Navlog
    /// ist dasselbe wie ohne Etappen.
    #[test]
    fn flt_006_no_stop_is_the_plain_navlog() {
        let route = meridian(&[51.0, 51.5, 52.0]);
        let plan = VerticalPlan {
            cruise: ft(5000.0),
            departure: Some(ft(0.0)),
            destination: Some(ft(1000.0)),
        };
        let wind = Some(Wind {
            from: TrueCourse::from_degrees(300.0).unwrap(),
            speed: kt(15.0),
        });
        let staged = StagedNavlog::compute(
            &route,
            &[],
            with_climb(),
            &[wind, None],
            Some(plan),
            &|_| None,
        )
        .unwrap();
        let plain =
            Navlog::compute_with_winds(&route, with_climb(), &[wind, None], Some(plan), &|_| None)
                .unwrap();
        assert_eq!(staged.stages.len(), 1);
        assert_eq!(staged.whole, plain);
        assert_eq!(staged.stages[0].navlog, plain);
        assert_eq!(staged.duration(), plain.total_time);
    }

    /// FLT-006: Jede Etappe hat ihren eigenen Steig- und Sinkflug. Drei
    /// Plätze auf Meereshöhe, je einen Breitengrad auseinander, Reise in
    /// 5000 ft: Jede Etappe steigt 10 Minuten (13,333 NM, 6 l) und sinkt
    /// 10 Minuten (18,333 NM, 2,5 l). Der Verlauf des ganzen Flugs führt an
    /// der Zwischenlandung bis auf die Platzhöhe, und jede Etappe ist
    /// dasselbe wie ein eigener Flug über ihren Teil der Route.
    #[test]
    fn flt_006_each_stage_climbs_and_descends() {
        let route = meridian(&[51.0, 52.0, 53.0]);
        let plan = VerticalPlan {
            cruise: ft(5000.0),
            departure: Some(ft(0.0)),
            destination: Some(ft(0.0)),
        };
        let landing = Stopover {
            elevation: Some(ft(0.0)),
            ..stop(1, 30)
        };
        let staged = StagedNavlog::compute(
            &route,
            &[landing],
            with_climb(),
            &[None, None],
            Some(plan),
            &|_| None,
        )
        .unwrap();
        for (index, stage) in staged.stages.iter().enumerate() {
            let own = Navlog::compute_with_profile(
                &meridian(&[51.0 + index as f64, 52.0 + index as f64]),
                with_climb(),
                None,
                Some(plan),
                &|_| None,
            )
            .unwrap();
            assert_eq!(stage.navlog.legs, own.legs, "Etappe {}", index + 1);
            let vertical = stage.navlog.vertical.as_ref().unwrap();
            let climb = vertical.climb.unwrap();
            assert!((climb.time.as_secs_f64() - 600.0).abs() < 1e-6);
            assert!((climb.distance.as_nm() - 13.333).abs() < 0.001);
            assert!((climb.fuel.unwrap().as_liters() - 6.0).abs() < 1e-6);
            let descent = vertical.descent.unwrap();
            assert!((descent.distance.as_nm() - 18.333).abs() < 0.001);
            assert!((descent.fuel.unwrap().as_liters() - 2.5).abs() < 1e-6);
        }
        let whole = staged.whole.vertical.as_ref().unwrap();
        // Start, Ende des Steigflugs, Beginn des Sinkflugs und Landung, das
        // Ganze zweimal; der Platz der Zwischenlandung steht einmal da.
        let heights: Vec<f64> = whole
            .points
            .iter()
            .map(|point| point.altitude.as_ft().round())
            .collect();
        assert_eq!(
            heights,
            [0.0, 5000.0, 5000.0, 0.0, 5000.0, 5000.0, 0.0],
            "{:?}",
            whole.points
        );
        let first_leg = route.legs()[0].distance.as_nm();
        assert!((whole.points[3].distance.as_nm() - first_leg).abs() < 1e-6);
        assert_eq!(whole.points[3].leg, 1);
        assert_eq!(whole.points[4].leg, 2);
        assert!((whole.points[4].distance.as_nm() - (first_leg + 13.333)).abs() < 0.001);
        // Die Zeiten im Verlauf sind Flugzeiten und laufen über die
        // Zwischenlandung weiter.
        let first_time = staged.stages[0].navlog.total_time;
        assert_eq!(whole.points[3].elapsed, first_time);
        assert!(
            (whole.points[4].elapsed.as_secs_f64() - (first_time.as_secs_f64() + 600.0)).abs()
                < 1e-6
        );
        assert!(whole.reaches_cruise);
        assert_eq!(whole.highest, ft(5000.0));
        // Steig- und Sinkflug im Ganzen sind die Summen der Etappen.
        assert!((whole.climb.unwrap().time.as_secs_f64() - 1200.0).abs() < 1e-6);
        assert!((whole.climb.unwrap().fuel.unwrap().as_liters() - 12.0).abs() < 1e-6);
        assert!((whole.descent.unwrap().distance.as_nm() - 36.667).abs() < 0.001);
        assert_eq!(whole.top_of_climb.unwrap().leg, 1);
        assert_eq!(whole.top_of_descent.unwrap().leg, 2);
        assert_eq!(staged.whole.legs[0].end_altitude, Some(ft(0.0)));
        // Die Summen im Navlog des ganzen Flugs.
        let sum: f64 = staged
            .stages
            .iter()
            .map(|stage| stage.navlog.trip_fuel.unwrap().as_liters())
            .sum();
        assert!((staged.whole.trip_fuel.unwrap().as_liters() - sum).abs() < 1e-9);
    }

    /// FLT-006: Der Kraftstoff geht von Etappe zu Etappe, und die Reserve
    /// muss bei jeder Landung da sein. Zwei Etappen von je 12,015 l und 3 l
    /// Rollen, Reserve 12 l. Mit 40 l an Bord: nach der ersten Landung
    /// 24,985 l, das reicht; ohne zu tanken hebt die zweite mit 21,985 l ab
    /// und landet mit 9,970 l, also 2,030 l unter der Reserve.
    #[test]
    fn flt_006_fuel_from_stage_to_stage() {
        let route = meridian(&[51.0, 52.0, 51.0]);
        let compute = |refuel: Option<f64>| {
            StagedNavlog::compute(
                &route,
                &[Stopover {
                    fuel_on_departure: refuel.map(liters),
                    ..stop(1, 45)
                }],
                cruise_only(),
                &[None, None],
                None,
                &|_| None,
            )
            .unwrap()
        };
        let staged = compute(None);
        let fuel = staged_fuel_plan(&staged, Some(liters(40.0)), Some(liters(100.0)))
            .unwrap()
            .unwrap();
        assert_eq!(fuel.stages.len(), 2);
        let (out, back) = (&fuel.stages[0], &fuel.stages[1]);
        assert_eq!(out.verdict, FuelVerdict::Sufficient);
        assert!((out.at_takeoff.as_liters() - 37.0).abs() < 1e-9);
        assert!((out.at_landing.as_liters() - 24.985).abs() < 0.001);
        assert!((back.on_board.as_liters() - 24.985).abs() < 0.001);
        assert!(!back.assumed_full);
        assert!((back.at_takeoff.as_liters() - 21.985).abs() < 0.001);
        assert!((back.at_landing.as_liters() - 9.970).abs() < 0.002);
        match back.verdict {
            FuelVerdict::IntoReserve { taken } => {
                assert!((taken.as_liters() - 2.030).abs() < 0.002);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(fuel.worst_stage(), 1);
        // Der ganze Flug: das schlechteste Ergebnis, Rest an jedem
        // Wegpunkt, Summen für Route und Rollen.
        let whole = &fuel.whole;
        assert_eq!(whole.verdict, back.verdict);
        assert!((whole.on_board.as_liters() - 40.0).abs() < 1e-9);
        assert!((whole.trip.as_liters() - 24.030).abs() < 0.002);
        assert!((whole.taxi.unwrap().as_liters() - 6.0).abs() < 1e-9);
        assert_eq!(whole.at_landing, back.at_landing);
        assert!((whole.short_of_reserve.as_liters() - 2.030).abs() < 0.002);
        let left = |at: FuelAtWaypoint| match at {
            FuelAtWaypoint::Left(fuel) => fuel.as_liters(),
            FuelAtWaypoint::Short(fuel) => -fuel.as_liters(),
        };
        assert_eq!(whole.at_waypoints.len(), 3);
        assert!((left(whole.at_waypoints[0]) - 37.0).abs() < 1e-9);
        assert!((left(whole.at_waypoints[1]) - 24.985).abs() < 0.001);
        assert!((left(whole.at_waypoints[2]) - 9.970).abs() < 0.002);

        // Mit 60 l getankt an der Zwischenlandung reicht auch die zweite.
        let refuelled = staged_fuel_plan(
            &compute(Some(60.0)),
            Some(liters(40.0)),
            Some(liters(100.0)),
        )
        .unwrap()
        .unwrap();
        assert_eq!(refuelled.stages[1].verdict, FuelVerdict::Sufficient);
        assert!((refuelled.stages[1].on_board.as_liters() - 60.0).abs() < 1e-9);
        assert_eq!(refuelled.whole.verdict, FuelVerdict::Sufficient);
        assert_eq!(refuelled.worst_stage(), 0);
        assert!((refuelled.whole.at_landing.as_liters() - (60.0 - 3.0 - 12.015)).abs() < 0.001);

        // Reicht es schon auf der ersten Etappe nicht, ist das das Ergebnis
        // des Flugs, auch wenn danach getankt wird.
        let short = staged_fuel_plan(
            &compute(Some(60.0)),
            Some(liters(10.0)),
            Some(liters(100.0)),
        )
        .unwrap()
        .unwrap();
        assert!(matches!(
            short.stages[0].verdict,
            FuelVerdict::Insufficient { .. }
        ));
        assert_eq!(short.whole.verdict, short.stages[0].verdict);
        assert_eq!(short.worst_stage(), 0);

        // Mehr getankt, als der Tank fasst, wird abgelehnt.
        assert!(
            staged_fuel_plan(
                &compute(Some(120.0)),
                Some(liters(40.0)),
                Some(liters(100.0))
            )
            .is_err()
        );
        // Ohne Angabe und ohne Tankinhalt gibt es kein Urteil.
        assert_eq!(staged_fuel_plan(&staged, None, None), Ok(None));
        // Ohne Angabe gilt für die erste Etappe der volle Tank, danach der
        // Rest der Landung.
        let full = staged_fuel_plan(&staged, None, Some(liters(100.0)))
            .unwrap()
            .unwrap();
        assert!(full.stages[0].assumed_full && full.whole.assumed_full);
        assert!(!full.stages[1].assumed_full);
    }

    /// FLT-006: Eine Zwischenlandung am ersten oder letzten Wegpunkt, in
    /// falscher Reihenfolge oder außerhalb der Route ist ein Fehler. Ein
    /// Wind, mit dem sich ein Leg nicht fliegen lässt, nennt die Nummer des
    /// Legs in der ganzen Route.
    #[test]
    fn flt_006_invalid_stops_and_leg_numbers() {
        let route = meridian(&[51.0, 51.5, 52.0, 52.5]);
        let compute = |stops: &[Stopover], winds: &[Option<Wind>]| {
            StagedNavlog::compute(&route, stops, cruise_only(), winds, None, &|_| None)
        };
        let calm = [None, None, None];
        for waypoint in [0, 3, 7] {
            assert_eq!(
                compute(&[stop(waypoint, 0)], &calm).unwrap_err(),
                NavlogError::InvalidStop { waypoint }
            );
        }
        assert_eq!(
            compute(&[stop(2, 0), stop(1, 0)], &calm).unwrap_err(),
            NavlogError::InvalidStop { waypoint: 1 }
        );
        assert_eq!(
            compute(&[stop(1, 0), stop(1, 0)], &calm).unwrap_err(),
            NavlogError::InvalidStop { waypoint: 1 }
        );
        assert_eq!(
            compute(&[stop(1, 0), stop(2, 0)], &calm)
                .unwrap()
                .stages
                .len(),
            3
        );
        let storm = Some(Wind {
            from: TrueCourse::from_degrees(90.0).unwrap(),
            speed: kt(130.0),
        });
        assert_eq!(
            compute(&[stop(1, 0)], &[None, None, storm]).unwrap_err(),
            NavlogError::WindTooStrong { leg: 3 }
        );
        assert_eq!(
            compute(&[stop(1, 0)], &[None]).unwrap_err(),
            NavlogError::WindCount { legs: 3, winds: 1 }
        );
    }
}
