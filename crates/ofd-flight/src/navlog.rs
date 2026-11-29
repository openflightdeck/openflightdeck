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
//! Ein Wind für die ganze Route und eine feste Reisegeschwindigkeit: Steig-
//! und Sinkflug, Wind je Höhe und Leg kommen mit den Flugzeugprofilen (M9)
//! und dem Höhenwind (M11).

use std::fmt;
use std::time::Duration;

use ofd_geo::LatLon;
use ofd_units::{Distance, MagneticCourse, MagneticVariation, Speed, TrueCourse, UnitsError};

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
            Self::Units(err) => write!(f, "{err}"),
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

/// Womit das Navlog rechnet: Geschwindigkeit und Verbrauch im Reiseflug.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Performance {
    /// Wahre Eigengeschwindigkeit (TAS) im Reiseflug.
    pub true_airspeed: Speed,
    /// Verbrauch im Reiseflug. Ohne ihn hat das Navlog keinen Kraftstoff.
    pub fuel_flow: Option<FuelFlow>,
    /// Flugzeit, für die über die Route hinaus Kraftstoff an Bord sein soll
    /// (Reserve). Null heißt: keine Reserve gerechnet.
    pub reserve: Duration,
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
}

/// Das Navlog einer Route.
#[derive(Debug, Clone, PartialEq)]
pub struct Navlog {
    /// Die Legs in Flugrichtung, eines je Leg der Route.
    pub legs: Vec<NavlogLeg>,
    /// Womit gerechnet wurde.
    pub performance: Performance,
    /// Der Wind, mit dem gerechnet wurde; `None` heißt Windstille.
    pub wind: Option<Wind>,
    /// Gesamtlänge der Route.
    pub total_distance: Distance,
    /// Flugzeit für die ganze Route.
    pub total_time: Duration,
    /// Kraftstoff für die Route ohne Reserve.
    pub trip_fuel: Option<FuelVolume>,
    /// Kraftstoff für die Reservezeit.
    pub reserve_fuel: Option<FuelVolume>,
    /// Kraftstoff für Route und Reserve zusammen. Rollen, Steigflug und
    /// Ausweichplatz sind darin nicht enthalten.
    pub required_fuel: Option<FuelVolume>,
}

impl Navlog {
    /// Rechnet das Navlog für `route`. `variation_at` liefert die
    /// Missweisung an einem Ort oder `None`, wenn sie sich nicht bestimmen
    /// lässt.
    pub fn compute(
        route: &Route,
        performance: Performance,
        wind: Option<Wind>,
        variation_at: &dyn Fn(LatLon) -> Option<MagneticVariation>,
    ) -> Result<Self, NavlogError> {
        if performance.true_airspeed.as_mps() <= 0.0 {
            return Err(NavlogError::InvalidAirspeed);
        }
        let calm = Wind {
            from: TrueCourse::NORTH,
            speed: Speed::ZERO,
        };
        let mut legs = Vec::with_capacity(route.legs().len());
        let mut elapsed = Duration::ZERO;
        let mut trip_fuel = performance.fuel_flow.map(|_| FuelVolume::ZERO);
        for (number, leg) in (1..).zip(route.legs()) {
            let solution = solve_wind(
                leg.mid_course,
                performance.true_airspeed,
                wind.unwrap_or(calm),
                number,
            )?;
            let time = solution.ground_speed.time_for(leg.distance)?;
            elapsed = elapsed.saturating_add(time);
            let fuel = performance.fuel_flow.map(|flow| flow.used_in(time));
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
                ground_speed: solution.ground_speed,
                time,
                elapsed,
                fuel,
            });
        }
        let reserve_fuel = performance
            .fuel_flow
            .map(|flow| flow.used_in(performance.reserve));
        let required_fuel = match (trip_fuel, reserve_fuel) {
            (Some(trip), Some(reserve)) => Some(trip + reserve),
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
            required_fuel,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_units::{MagneticVariation, Speed, TrueCourse};

    use super::{Navlog, NavlogError, Performance, Wind, solve_wind};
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
        let performance = Performance {
            true_airspeed: kt(120.0),
            fuel_flow: Some(FuelFlow::from_liters_per_hour(24.0).unwrap()),
            reserve: Duration::from_secs(30 * 60),
        };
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
}
