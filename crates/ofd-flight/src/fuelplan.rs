//! Urteil zum Kraftstoff (FUEL-001) und die Zeiten im Flug (FUEL-002).
//!
//! Aus Kraftstoff an Bord, Verbrauch und Reserve folgt, was bei der Landung
//! und an jedem Wegpunkt noch im Tank ist, und genau eines von drei
//! Ergebnissen: Es reicht, es reicht nur mit Griff in die Reserve, oder es
//! reicht nicht.
//!
//! Gerechnet wird mit dem Kraftstoff des Navlogs. Nennt das Flugzeugprofil
//! Steig- und Sinkflug und Kraftstoff fürs Rollen, sind sie enthalten
//! (FUEL-003): Was fürs Rollen gebraucht wird, ist beim Abheben schon weg.
//! Sonst gilt der Verbrauch im Reiseflug über die Flugzeit, und
//! [`FuelPlan::includes_climb`] und [`FuelPlan::taxi`] sagen, was fehlt. Ein
//! Ausweichplatz ist nie enthalten. Das Ergebnis ist gerechnet und nicht
//! gemessen, und die Anzeige sagt das.
//!
//! Gibt der Pilot nicht an, was er getankt hat, gilt der volle Tank aus dem
//! Flugzeugprofil, und [`FuelPlan::assumed_full`] hält das fest. Ohne
//! Angabe und ohne Tankinhalt gibt es kein Urteil.

use std::fmt;
use std::time::Duration;

use crate::fuel::{FuelFlow, FuelVolume};
use crate::navlog::Navlog;

/// Warum sich der Kraftstoff nicht beurteilen lässt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FuelError {
    /// An Bord soll mehr sein, als der Tank ausfliegbar fasst.
    MoreThanTank {
        /// Die angegebene Menge.
        on_board: FuelVolume,
        /// Der ausfliegbare Tankinhalt laut Profil.
        usable: FuelVolume,
    },
}

impl fmt::Display for FuelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MoreThanTank { on_board, usable } => write!(
                f,
                "{:.0} l an Bord sind mehr, als der Tank ausfliegbar fasst ({:.0} l)",
                on_board.as_liters(),
                usable.as_liters()
            ),
        }
    }
}

impl std::error::Error for FuelError {}

/// Das Ergebnis: genau eines von dreien.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FuelVerdict {
    /// Der Kraftstoff reicht für die Route, und die Reserve bleibt
    /// unangetastet.
    Sufficient,
    /// Der Kraftstoff reicht bis zum Ziel, aber nur mit Griff in die
    /// Reserve.
    IntoReserve {
        /// So viel der Reserve wird gebraucht.
        taken: FuelVolume,
    },
    /// Der Kraftstoff reicht nicht bis zum Ziel.
    Insufficient {
        /// So viel fehlt bis zum Ziel, ohne Reserve.
        missing: FuelVolume,
    },
}

/// Was an einem Wegpunkt noch im Tank ist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FuelAtWaypoint {
    /// So viel ist noch da.
    Left(FuelVolume),
    /// Der Tank ist vorher leer; so viel fehlt bis hierher.
    Short(FuelVolume),
}

/// Der Kraftstoff eines Flugs.
#[derive(Debug, Clone, PartialEq)]
pub struct FuelPlan {
    /// Kraftstoff an Bord vor dem Anlassen.
    pub on_board: FuelVolume,
    /// Ob das der volle Tank aus dem Profil ist, weil der Pilot nichts
    /// angegeben hat.
    pub assumed_full: bool,
    /// Verbrauch im Reiseflug, mit dem gerechnet wurde.
    pub fuel_flow: FuelFlow,
    /// Kraftstoff fürs Rollen; `None`, wenn das Flugzeugprofil keinen nennt.
    /// Dann ist das Rollen nicht eingerechnet.
    pub taxi: Option<FuelVolume>,
    /// Kraftstoff an Bord beim Abheben: was nach dem Rollen bleibt.
    pub at_takeoff: FuelVolume,
    /// Ob im Kraftstoff für die Route Steig- oder Sinkflug aus dem
    /// Flugzeugprofil enthalten sind.
    pub includes_climb: bool,
    /// Kraftstoff für die Route.
    pub trip: FuelVolume,
    /// Kraftstoff für die Reservezeit.
    pub reserve: FuelVolume,
    /// Die Reservezeit.
    pub reserve_time: Duration,
    /// Was an jedem Wegpunkt noch da ist, einer je Wegpunkt der Route; der
    /// erste ist der Start.
    pub at_waypoints: Vec<FuelAtWaypoint>,
    /// Der Rest bei der Landung; null, wenn der Kraftstoff nicht reicht.
    pub at_landing: FuelVolume,
    /// Wie lange der Rest bei der Landung im Reiseflug noch reicht.
    pub time_at_landing: Duration,
    /// Was fehlt, damit bei der Landung die volle Reserve da ist; null, wenn
    /// es reicht.
    pub short_of_reserve: FuelVolume,
    /// Das Ergebnis.
    pub verdict: FuelVerdict,
}

impl FuelPlan {
    /// Flugzeit ab dem Abheben, nach der der Tank im Reiseflug leer ist.
    #[must_use]
    pub fn endurance(&self) -> Duration {
        self.fuel_flow.time_for(self.at_takeoff)
    }

    /// Flugzeit ab dem Abheben, nach der die Reserve angegriffen wird;
    /// null, wenn schon beim Abheben weniger als die Reserve an Bord ist.
    #[must_use]
    pub fn endurance_before_reserve(&self) -> Duration {
        self.fuel_flow
            .time_for(self.at_takeoff.saturating_sub(self.reserve))
    }
}

/// Beurteilt den Kraftstoff für ein Navlog.
///
/// `on_board` ist, was der Pilot als getankt angibt; ohne Angabe gilt
/// `usable`, der ausfliegbare Tankinhalt aus dem Profil. `Ok(None)`, wenn
/// das Navlog keinen Verbrauch kennt oder weder eine Angabe noch ein
/// Tankinhalt vorliegt: Dann wird nichts beurteilt. Mehr an Bord, als der
/// Tank fasst, ist ein Fehler.
pub fn fuel_plan(
    navlog: &Navlog,
    on_board: Option<FuelVolume>,
    usable: Option<FuelVolume>,
) -> Result<Option<FuelPlan>, FuelError> {
    if let (Some(on_board), Some(usable)) = (on_board, usable)
        && on_board > usable
    {
        return Err(FuelError::MoreThanTank { on_board, usable });
    }
    let (Some(fuel_flow), Some(trip), Some(reserve)) = (
        navlog.performance.fuel_flow,
        navlog.trip_fuel,
        navlog.reserve_fuel,
    ) else {
        return Ok(None);
    };
    let Some(start) = on_board.or(usable) else {
        return Ok(None);
    };
    let at = |used: FuelVolume| {
        if used > start {
            FuelAtWaypoint::Short(used.saturating_sub(start))
        } else {
            FuelAtWaypoint::Left(start.saturating_sub(used))
        }
    };
    // Was fürs Rollen gebraucht wird, ist am ersten Wegpunkt schon weg.
    let taxi = navlog.taxi_fuel;
    let before_takeoff = taxi.unwrap_or(FuelVolume::ZERO);
    let mut used = before_takeoff;
    let mut at_waypoints = vec![at(used)];
    for leg in &navlog.legs {
        used = used + leg.fuel.unwrap_or(FuelVolume::ZERO);
        at_waypoints.push(at(used));
    }
    let needed = before_takeoff + trip;
    let at_landing = start.saturating_sub(needed);
    let verdict = if needed > start {
        FuelVerdict::Insufficient {
            missing: needed.saturating_sub(start),
        }
    } else if at_landing < reserve {
        FuelVerdict::IntoReserve {
            taken: reserve.saturating_sub(at_landing),
        }
    } else {
        FuelVerdict::Sufficient
    };
    Ok(Some(FuelPlan {
        on_board: start,
        assumed_full: on_board.is_none(),
        fuel_flow,
        taxi,
        at_takeoff: start.saturating_sub(before_takeoff),
        includes_climb: navlog.vertical.is_some(),
        trip,
        reserve,
        reserve_time: navlog.performance.reserve,
        at_waypoints,
        at_landing,
        time_at_landing: fuel_flow.time_for(at_landing),
        short_of_reserve: (needed + reserve).saturating_sub(start),
        verdict,
    }))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_units::Speed;

    use super::{FuelAtWaypoint, FuelError, FuelVerdict, fuel_plan};
    use crate::fuel::{FuelFlow, FuelVolume};
    use crate::navlog::{Navlog, Performance};
    use crate::route::{Route, Waypoint};

    fn liters(value: f64) -> FuelVolume {
        FuelVolume::from_liters(value).unwrap()
    }

    /// Drei Wegpunkte auf dem Meridian 13° Ost, je ein Breitengrad
    /// auseinander: zwei Legs von 60,074 NM und 60,075 NM. Mit 120 kt ohne
    /// Wind sind das je rund 30 Minuten, mit 24 l/h je rund 12 Liter.
    fn navlog(fuel_flow: Option<f64>, reserve_min: u64) -> Navlog {
        let at = |lat: f64| Waypoint {
            name: format!("{lat}"),
            position: LatLon::new(lat, 13.0).unwrap(),
        };
        let route = Route::new(vec![at(51.0), at(52.0), at(53.0)]).unwrap();
        let performance = Performance::cruise(
            Speed::from_kt(120.0).unwrap(),
            fuel_flow.map(|flow| FuelFlow::from_liters_per_hour(flow).unwrap()),
            Duration::from_secs(reserve_min * 60),
        );
        Navlog::compute(&route, performance, None, &|_| None).unwrap()
    }

    fn left(at: FuelAtWaypoint) -> f64 {
        match at {
            FuelAtWaypoint::Left(volume) => volume.as_liters(),
            FuelAtWaypoint::Short(volume) => -volume.as_liters(),
        }
    }

    /// FUEL-001: Es reicht. Rest bei der Landung als Menge und Zeit, Rest an
    /// jedem Wegpunkt.
    #[test]
    fn fuel_001_sufficient_with_remaining_fuel_at_each_waypoint() {
        let log = navlog(Some(24.0), 30);
        let trip = log.trip_fuel.unwrap().as_liters();
        assert!((trip - 24.03).abs() < 0.01, "{trip}");
        let plan = fuel_plan(&log, Some(liters(60.0)), Some(liters(100.0)))
            .unwrap()
            .unwrap();
        assert_eq!(plan.verdict, FuelVerdict::Sufficient);
        assert!(!plan.assumed_full);
        assert_eq!(plan.on_board, liters(60.0));
        assert_eq!(plan.at_waypoints.len(), 3);
        assert!((left(plan.at_waypoints[0]) - 60.0).abs() < 1e-9);
        assert!((left(plan.at_waypoints[1]) - (60.0 - 12.015)).abs() < 0.01);
        assert!((left(plan.at_waypoints[2]) - (60.0 - trip)).abs() < 1e-9);
        assert!((plan.at_landing.as_liters() - (60.0 - trip)).abs() < 1e-9);
        // 35,97 l bei 24 l/h sind 1 h 29 min 55 s.
        assert!((plan.time_at_landing.as_secs_f64() - (60.0 - trip) / 24.0 * 3600.0).abs() < 1e-6);
        assert!((plan.reserve.as_liters() - 12.0).abs() < 1e-9);
        assert_eq!(plan.reserve_time, Duration::from_secs(1800));
        assert_eq!(plan.short_of_reserve, FuelVolume::ZERO);
        // Im Flug: 60 l reichen 2,5 h, die Reserve beginnt nach 2 h.
        assert!((plan.endurance().as_secs_f64() - 9000.0).abs() < 1e-6);
        assert!((plan.endurance_before_reserve().as_secs_f64() - 7200.0).abs() < 1e-6);
    }

    /// FUEL-001: Es reicht nur mit Griff in die Reserve, und es reicht
    /// nicht, mit der fehlenden Menge. Genau an der Grenze zählt die
    /// günstigere Seite: Mit genau Route plus Reserve reicht es.
    #[test]
    fn fuel_001_into_reserve_and_insufficient() {
        let log = navlog(Some(24.0), 30);
        let trip = log.trip_fuel.unwrap();
        let reserve = log.reserve_fuel.unwrap();

        let exact = fuel_plan(&log, Some(trip + reserve), None)
            .unwrap()
            .unwrap();
        assert_eq!(exact.verdict, FuelVerdict::Sufficient);

        let tight = fuel_plan(&log, Some(liters(30.0)), None).unwrap().unwrap();
        // 30 l an Bord, 24,03 l für die Route: 5,97 l bleiben, 6,03 l der
        // Reserve von 12 l werden gebraucht.
        match tight.verdict {
            FuelVerdict::IntoReserve { taken } => {
                assert!((taken.as_liters() - (trip.as_liters() + 12.0 - 30.0)).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
        assert!((tight.at_landing.as_liters() - (30.0 - trip.as_liters())).abs() < 1e-9);
        assert!((tight.short_of_reserve.as_liters() - (trip.as_liters() - 18.0)).abs() < 1e-9);

        let landing_dry = fuel_plan(&log, Some(trip), None).unwrap().unwrap();
        assert_eq!(
            landing_dry.verdict,
            FuelVerdict::IntoReserve { taken: reserve }
        );
        assert_eq!(landing_dry.at_landing, FuelVolume::ZERO);

        let short = fuel_plan(&log, Some(liters(20.0)), None).unwrap().unwrap();
        match short.verdict {
            FuelVerdict::Insufficient { missing } => {
                assert!((missing.as_liters() - (trip.as_liters() - 20.0)).abs() < 1e-9);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(short.at_landing, FuelVolume::ZERO);
        assert_eq!(short.time_at_landing, Duration::ZERO);
        // Am zweiten Wegpunkt sind noch knapp 8 l da, am Ziel fehlen 4.
        assert!((left(short.at_waypoints[1]) - (20.0 - 12.015)).abs() < 0.01);
        assert!((left(short.at_waypoints[2]) - (20.0 - trip.as_liters())).abs() < 1e-9);
        assert!(
            (short.short_of_reserve.as_liters() - (trip.as_liters() + 12.0 - 20.0)).abs() < 1e-9
        );
        // Weniger an Bord als die Reserve: Sie ist vom Start an angegriffen.
        let tiny = fuel_plan(&log, Some(liters(5.0)), None).unwrap().unwrap();
        assert_eq!(tiny.endurance_before_reserve(), Duration::ZERO);
    }

    /// FUEL-001: Ohne Angabe gilt der volle Tank, und das steht da; mehr an
    /// Bord, als der Tank fasst, wird abgelehnt; ohne Verbrauch oder ohne
    /// jede Menge gibt es kein Urteil.
    #[test]
    fn fuel_001_full_tank_by_default_and_no_guessing() {
        let log = navlog(Some(24.0), 30);
        let full = fuel_plan(&log, None, Some(liters(100.0))).unwrap().unwrap();
        assert!(full.assumed_full);
        assert_eq!(full.on_board, liters(100.0));
        assert_eq!(full.verdict, FuelVerdict::Sufficient);

        let too_much = fuel_plan(&log, Some(liters(100.5)), Some(liters(100.0)));
        assert_eq!(
            too_much,
            Err(FuelError::MoreThanTank {
                on_board: liters(100.5),
                usable: liters(100.0),
            })
        );
        assert!(
            too_much
                .unwrap_err()
                .to_string()
                .contains("mehr, als der Tank")
        );
        // Genau voll ist erlaubt.
        assert!(
            fuel_plan(&log, Some(liters(100.0)), Some(liters(100.0)))
                .unwrap()
                .is_some()
        );

        assert_eq!(fuel_plan(&log, None, None), Ok(None));
        let without_flow = navlog(None, 30);
        assert_eq!(
            fuel_plan(&without_flow, Some(liters(60.0)), Some(liters(100.0))),
            Ok(None)
        );
        // Ohne Reserve reicht es, sobald die Route gedeckt ist.
        let no_reserve = navlog(Some(24.0), 0);
        let plan = fuel_plan(&no_reserve, Some(liters(25.0)), None)
            .unwrap()
            .unwrap();
        assert_eq!(plan.verdict, FuelVerdict::Sufficient);
    }

    /// FUEL-003: Kraftstoff fürs Rollen ist beim Abheben schon weg. Mit 3 l
    /// fürs Rollen und 60 l an Bord sind am ersten Wegpunkt 57 l da; bei
    /// der Landung fehlen dieselben 3 l, und die Zeiten im Flug zählen ab
    /// dem Abheben mit 57 l.
    #[test]
    fn fuel_003_taxi_fuel_is_gone_at_takeoff() {
        let mut performance = navlog(Some(24.0), 30).performance;
        performance.taxi_fuel = Some(liters(3.0));
        let at = |lat: f64| Waypoint {
            name: format!("{lat}"),
            position: LatLon::new(lat, 13.0).unwrap(),
        };
        let route = Route::new(vec![at(51.0), at(52.0), at(53.0)]).unwrap();
        let log = Navlog::compute(&route, performance, None, &|_| None).unwrap();
        let trip = log.trip_fuel.unwrap().as_liters();
        let plan = fuel_plan(&log, Some(liters(60.0)), None).unwrap().unwrap();
        assert_eq!(plan.taxi, Some(liters(3.0)));
        assert_eq!(plan.at_takeoff, liters(57.0));
        assert!(!plan.includes_climb);
        assert!((left(plan.at_waypoints[0]) - 57.0).abs() < 1e-9);
        assert!((left(plan.at_waypoints[2]) - (57.0 - trip)).abs() < 1e-9);
        assert!((plan.at_landing.as_liters() - (57.0 - trip)).abs() < 1e-9);
        assert!((plan.endurance().as_secs_f64() - 57.0 / 24.0 * 3600.0).abs() < 1e-6);
        assert!(
            (plan.endurance_before_reserve().as_secs_f64() - 45.0 / 24.0 * 3600.0).abs() < 1e-6
        );
        // Genau Rollen plus Route plus Reserve reicht; ein Liter weniger
        // greift die Reserve an.
        let exact = fuel_plan(&log, Some(liters(3.0 + trip + 12.0)), None)
            .unwrap()
            .unwrap();
        assert_eq!(exact.verdict, FuelVerdict::Sufficient);
        let tight = fuel_plan(&log, Some(liters(2.0 + trip + 12.0)), None)
            .unwrap()
            .unwrap();
        assert!(matches!(tight.verdict, FuelVerdict::IntoReserve { taken }
            if (taken.as_liters() - 1.0).abs() < 1e-9));
        assert!((tight.short_of_reserve.as_liters() - 1.0).abs() < 1e-9);
        // Reicht es nicht einmal bis zum Ziel, zählt das Rollen mit.
        let short = fuel_plan(&log, Some(liters(20.0)), None).unwrap().unwrap();
        assert!(
            matches!(short.verdict, FuelVerdict::Insufficient { missing }
            if (missing.as_liters() - (3.0 + trip - 20.0)).abs() < 1e-9)
        );
        // Weniger an Bord, als das Rollen braucht: Schon am Start fehlt es.
        let none = fuel_plan(&log, Some(liters(2.0)), None).unwrap().unwrap();
        assert_eq!(none.at_takeoff, FuelVolume::ZERO);
        assert!((left(none.at_waypoints[0]) + 1.0).abs() < 1e-9);
        // Ohne Angabe im Profil ist das Rollen nicht eingerechnet, und das
        // steht da.
        let without = fuel_plan(&navlog(Some(24.0), 30), Some(liters(60.0)), None)
            .unwrap()
            .unwrap();
        assert_eq!((without.taxi, without.at_takeoff), (None, liters(60.0)));
    }
}
