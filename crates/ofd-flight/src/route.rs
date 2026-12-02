//! Eine Route: Wegpunkte, verbunden durch Legs.
//!
//! Jedes Leg ist die kürzeste Verbindung auf dem WGS84-Ellipsoid. Sein Kurs
//! ändert sich unterwegs, weil die Meridiane zusammenlaufen; ein Leg nennt
//! ihn deshalb am Anfang, in der Mitte und am Ende. Das Navlog rechnet mit
//! dem Kurs in der Mitte: Das ist der Kurs, den man auf der Karte am
//! mittleren Meridian des Legs abgreift.

use std::fmt;

use ofd_geo::{GeoError, LatLon, direct, inverse};
use ofd_units::{Distance, TrueCourse};

/// Zwei Wegpunkte, die näher beieinander liegen, gelten als derselbe Ort. Ein
/// Leg dazwischen hätte keinen brauchbaren Kurs.
const MIN_LEG_M: f64 = 1.0;

/// Fehler beim Bauen einer Route.
#[derive(Debug, Clone, PartialEq)]
pub enum RouteError {
    /// Eine Route braucht mindestens zwei Wegpunkte.
    TooFewWaypoints {
        /// Zahl der übergebenen Wegpunkte.
        count: usize,
    },
    /// Zwei aufeinanderfolgende Wegpunkte liegen am selben Ort.
    RepeatedWaypoint {
        /// Name des zweiten der beiden Wegpunkte.
        name: String,
    },
    /// Distanz oder Kurs ließ sich nicht rechnen.
    Geo(GeoError),
}

impl fmt::Display for RouteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewWaypoints { count } => write!(
                f,
                "eine Route braucht mindestens zwei Wegpunkte, angegeben: {count}"
            ),
            Self::RepeatedWaypoint { name } => write!(
                f,
                "Wegpunkt „{name}“ liegt am selben Ort wie der Wegpunkt davor"
            ),
            Self::Geo(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for RouteError {}

impl From<GeoError> for RouteError {
    fn from(err: GeoError) -> Self {
        Self::Geo(err)
    }
}

/// Ein Wegpunkt der Route.
#[derive(Debug, Clone, PartialEq)]
pub struct Waypoint {
    /// Bezeichnung für Anzeige und Navlog, z.B. „EDAZ“.
    pub name: String,
    /// Lage.
    pub position: LatLon,
}

/// Ein Leg zwischen zwei aufeinanderfolgenden Wegpunkten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Leg {
    /// Länge des Legs.
    pub distance: Distance,
    /// Rechtweisender Kurs am Anfang des Legs.
    pub initial_course: TrueCourse,
    /// Rechtweisender Kurs in der Mitte des Legs.
    pub mid_course: TrueCourse,
    /// Rechtweisender Kurs bei Ankunft am Ende des Legs.
    pub final_course: TrueCourse,
    /// Der Ort in der Mitte des Legs.
    pub midpoint: LatLon,
    /// Strecke vom ersten Wegpunkt der Route bis zum Anfang dieses Legs.
    pub start_distance: Distance,
}

/// Eine Route aus mindestens zwei Wegpunkten.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    waypoints: Vec<Waypoint>,
    legs: Vec<Leg>,
    total: Distance,
}

impl Route {
    /// Baut die Route und rechnet Länge und Anfangskurs jedes Legs.
    pub fn new(waypoints: Vec<Waypoint>) -> Result<Self, RouteError> {
        if waypoints.len() < 2 {
            return Err(RouteError::TooFewWaypoints {
                count: waypoints.len(),
            });
        }
        let mut legs = Vec::with_capacity(waypoints.len() - 1);
        let mut total_m = 0.0;
        for (from, to) in waypoints.iter().zip(waypoints.iter().skip(1)) {
            let line = inverse(from.position, to.position)?;
            if line.distance.as_m() < MIN_LEG_M {
                return Err(RouteError::RepeatedWaypoint {
                    name: to.name.clone(),
                });
            }
            let half = line.distance.scaled(0.5).map_err(GeoError::Units)?;
            let midpoint = direct(from.position, line.initial_course, half)?;
            legs.push(Leg {
                distance: line.distance,
                initial_course: line.initial_course,
                mid_course: inverse(midpoint, to.position)?.initial_course,
                final_course: line.final_course,
                midpoint,
                start_distance: Distance::from_m(total_m).map_err(GeoError::Units)?,
            });
            total_m += line.distance.as_m();
        }
        Ok(Self {
            waypoints,
            legs,
            total: Distance::from_m(total_m).map_err(GeoError::Units)?,
        })
    }

    /// Die Wegpunkte in Flugrichtung.
    #[must_use]
    pub fn waypoints(&self) -> &[Waypoint] {
        &self.waypoints
    }

    /// Die Legs in Flugrichtung; Leg `i` führt von Wegpunkt `i` zu `i + 1`.
    #[must_use]
    pub fn legs(&self) -> &[Leg] {
        &self.legs
    }

    /// Gesamtlänge der Route.
    #[must_use]
    pub fn total_distance(&self) -> Distance {
        self.total
    }

    /// Die Lage der Wegpunkte, wie die Rechnungen in `ofd-geo` sie erwarten.
    #[must_use]
    pub fn positions(&self) -> Vec<LatLon> {
        self.waypoints.iter().map(|w| w.position).collect()
    }

    /// Der Teil der Route vom Wegpunkt `first` bis zum Wegpunkt `last`
    /// (beide ab 0, beide eingeschlossen) als eigene Route, etwa eine Etappe
    /// zwischen zwei Landungen (FLT-006). Die Legs sind dieselben; ihre
    /// Strecke zählt ab dem Wegpunkt `first`. `None`, wenn der Teil keine
    /// zwei Wegpunkte hat oder über die Route hinausreicht.
    #[must_use]
    pub fn section(&self, first: usize, last: usize) -> Option<Self> {
        if first >= last {
            return None;
        }
        let waypoints = self.waypoints.get(first..=last)?.to_vec();
        let offset = self.legs.get(first)?.start_distance;
        let mut total = Distance::ZERO;
        let legs = self
            .legs
            .get(first..last)?
            .iter()
            .map(|leg| {
                total = total + leg.distance;
                Leg {
                    start_distance: leg.start_distance - offset,
                    ..*leg
                }
            })
            .collect();
        Some(Self {
            waypoints,
            legs,
            total,
        })
    }
}

#[cfg(test)]
mod tests {
    use ofd_geo::LatLon;

    use super::{Route, RouteError, Waypoint};

    fn waypoint(name: &str, lat: f64, lon: f64) -> Waypoint {
        Waypoint {
            name: name.to_owned(),
            position: LatLon::new(lat, lon).unwrap(),
        }
    }

    /// FLT-004: Legs tragen Länge, Anfangskurs und die Strecke bis zu ihrem
    /// Anfang. Vergleichswerte aus GeographicLib (Python-Paket 2.1) für drei
    /// frei gewählte Punkte in Ostdeutschland.
    #[test]
    fn flt_004_legs_have_distance_and_initial_course() {
        let route = Route::new(vec![
            waypoint("A", 52.203_611, 13.158_611),
            waypoint("B", 51.134_344, 13.768_000),
            waypoint("C", 51.423_889, 12.236_389),
        ])
        .unwrap();
        assert_eq!(route.waypoints().len(), 3);
        assert_eq!(route.positions().len(), 3);
        let legs = route.legs();
        assert_eq!(legs.len(), 2);
        let expected = [
            (126_215.897, 160.2473, 0.0),
            (111_616.048, 287.3706, 126_215.897),
        ];
        // Kurs in der Mitte und am Ende sowie der Ort der Mitte, ebenfalls
        // aus GeographicLib 2.1 (FLT-001 rechnet mit dem Kurs in der Mitte).
        let midway = [
            (160.4900, 160.7254, 51.669_397, 13.466_892),
            (286.7756, 286.1756, 51.281_623, 13.004_602),
        ];
        for (leg, (mid, last, lat, lon)) in legs.iter().zip(midway) {
            assert!(
                (leg.mid_course.as_degrees() - mid).abs() < 0.0001,
                "{leg:?}"
            );
            assert!(
                (leg.final_course.as_degrees() - last).abs() < 0.0001,
                "{leg:?}"
            );
            assert!((leg.midpoint.lat() - lat).abs() < 1e-6, "{leg:?}");
            assert!((leg.midpoint.lon() - lon).abs() < 1e-6, "{leg:?}");
        }
        for (leg, (distance_m, course, start_m)) in legs.iter().zip(expected) {
            assert!((leg.distance.as_m() - distance_m).abs() < 0.01, "{leg:?}");
            assert!(
                (leg.initial_course.as_degrees() - course).abs() < 0.0001,
                "{leg:?}"
            );
            assert!(
                (leg.start_distance.as_m() - start_m).abs() < 0.01,
                "{leg:?}"
            );
        }
        assert!((route.total_distance().as_m() - 237_831.946).abs() < 0.01);
    }

    /// FLT-004: Zu wenige Wegpunkte und ein doppelter Wegpunkt sind Fehler.
    #[test]
    fn flt_004_degenerate_routes_are_rejected() {
        assert_eq!(
            Route::new(vec![]),
            Err(RouteError::TooFewWaypoints { count: 0 })
        );
        assert_eq!(
            Route::new(vec![waypoint("A", 52.0, 13.0)]),
            Err(RouteError::TooFewWaypoints { count: 1 })
        );
        assert_eq!(
            Route::new(vec![
                waypoint("A", 52.0, 13.0),
                waypoint("B", 52.5, 13.0),
                waypoint("B2", 52.500_001, 13.0),
            ]),
            Err(RouteError::RepeatedWaypoint {
                name: "B2".to_owned()
            })
        );
        // Derselbe Ort darf später wieder vorkommen (Hin und zurück).
        let there_and_back = Route::new(vec![
            waypoint("A", 52.0, 13.0),
            waypoint("B", 52.5, 13.0),
            waypoint("A", 52.0, 13.0),
        ])
        .unwrap();
        let legs = there_and_back.legs();
        assert!((legs[0].distance.as_m() - legs[1].distance.as_m()).abs() < 0.001);
        assert!((legs[0].initial_course.as_degrees() - 0.0).abs() < 1e-9);
        assert!((legs[1].initial_course.as_degrees() - 180.0).abs() < 1e-9);
    }
}
