//! Führung entlang der Route im Flug: Welcher Wegpunkt ist der nächste, wie
//! weit ist es dorthin und wie lange dauert es (FLT-005).
//!
//! # Wann ein Wegpunkt als passiert gilt
//!
//! Ein Wegpunkt ist passiert, sobald er querab oder dahinter liegt: wenn
//! die Peilung vom Flugzeug zum Wegpunkt um mehr als 90 Grad vom Kurs
//! abweicht, mit dem das Leg an diesem Wegpunkt ankommt. Dann gilt der
//! nächste Wegpunkt. So schaltet die Führung auch weiter, wenn der Pilot
//! den Wegpunkt nicht genau überfliegt. Der letzte Wegpunkt bleibt Ziel,
//! auch wenn er passiert ist.
//!
//! Weitergeschaltet wird nur vorwärts und nur auf Aufruf von
//! [`RouteTracker::update`]; wann das sinnvoll ist (etwa nur in Bewegung),
//! entscheidet der Aufrufer.

use std::time::Duration;

use ofd_geo::{GeoError, LatLon, inverse};
use ofd_units::{Distance, Speed, TrueCourse};

use crate::route::Route;

/// Näher als so viele Meter am Wegpunkt gilt er als erreicht; eine Peilung
/// dorthin hätte keine Bedeutung mehr.
const REACHED_M: f64 = 30.0;

/// Wohin es als Nächstes geht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guidance {
    /// Nummer des nächsten Wegpunkts in der Route, ab 0.
    pub target: usize,
    /// Entfernung vom Flugzeug zum nächsten Wegpunkt auf geradem Weg.
    pub distance: Distance,
    /// Rechtweisende Peilung vom Flugzeug zum nächsten Wegpunkt.
    pub bearing: TrueCourse,
    /// Flugzeit bis zum nächsten Wegpunkt bei der genannten Geschwindigkeit
    /// über Grund auf geradem Weg. Fehlt ohne Geschwindigkeit.
    pub time: Option<Duration>,
    /// Strecke bis zum letzten Wegpunkt: zum nächsten Wegpunkt und von dort
    /// über die übrigen Legs.
    pub remaining_distance: Distance,
    /// Flugzeit bis zum letzten Wegpunkt bei derselben Geschwindigkeit.
    pub remaining_time: Option<Duration>,
}

/// Merkt sich, welcher Wegpunkt einer Route der nächste ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteTracker {
    target: usize,
}

impl Default for RouteTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl RouteTracker {
    /// Am Anfang ist der zweite Wegpunkt das Ziel: Der erste ist der Start.
    #[must_use]
    pub fn new() -> Self {
        Self { target: 1 }
    }

    /// Nummer des nächsten Wegpunkts, ab 0. Für jede Route mit mindestens
    /// zwei Wegpunkten gültig, sobald [`RouteTracker::update`] oder
    /// [`RouteTracker::guidance`] mit ihr aufgerufen wurde.
    #[must_use]
    pub fn target(&self) -> usize {
        self.target
    }

    /// Macht den Wegpunkt `index` zum nächsten, etwa wenn der Pilot einen
    /// Wegpunkt überspringt. Der Start (0) und alles hinter dem letzten
    /// Wegpunkt werden auf den nächsten gültigen Wert gebracht.
    pub fn set_target(&mut self, route: &Route, index: usize) {
        self.target = index.clamp(1, last_index(route));
    }

    /// Schaltet weiter, wenn der nächste Wegpunkt von `position` aus querab
    /// oder dahinter liegt. Liefert, ob weitergeschaltet wurde.
    pub fn update(&mut self, route: &Route, position: LatLon) -> Result<bool, GeoError> {
        let last = last_index(route);
        self.target = self.target.clamp(1, last);
        let mut advanced = false;
        while self.target < last && passed(route, self.target, position)? {
            self.target += 1;
            advanced = true;
        }
        Ok(advanced)
    }

    /// Entfernung, Peilung und Zeit zum nächsten Wegpunkt und bis zum Ende
    /// der Route. `ground_speed` ist die Geschwindigkeit über Grund, wenn
    /// sie verlässlich ist; ohne sie gibt es keine Zeiten.
    pub fn guidance(
        &self,
        route: &Route,
        position: LatLon,
        ground_speed: Option<Speed>,
    ) -> Result<Guidance, GeoError> {
        let target = self.target.clamp(1, last_index(route));
        let waypoint = route
            .waypoints()
            .get(target)
            .ok_or(GeoError::RouteTooShort)?;
        let line = inverse(position, waypoint.position)?;
        let beyond_m: f64 = route
            .legs()
            .iter()
            .skip(target)
            .map(|leg| leg.distance.as_m())
            .sum();
        let remaining_distance = Distance::from_m(line.distance.as_m() + beyond_m)?;
        let time_for = |distance: Distance| {
            ground_speed
                .filter(|speed| speed.as_mps() > 0.0)
                .and_then(|speed| speed.time_for(distance).ok())
        };
        Ok(Guidance {
            target,
            distance: line.distance,
            bearing: line.initial_course,
            time: time_for(line.distance),
            remaining_distance,
            remaining_time: time_for(remaining_distance),
        })
    }
}

fn last_index(route: &Route) -> usize {
    route.waypoints().len().saturating_sub(1).max(1)
}

/// Ob der Wegpunkt `index` von `position` aus querab oder dahinter liegt.
fn passed(route: &Route, index: usize, position: LatLon) -> Result<bool, GeoError> {
    let (Some(waypoint), Some(leg)) = (
        route.waypoints().get(index),
        index.checked_sub(1).and_then(|leg| route.legs().get(leg)),
    ) else {
        return Ok(false);
    };
    let line = inverse(position, waypoint.position)?;
    if line.distance.as_m() < REACHED_M {
        return Ok(true);
    }
    Ok(leg.final_course.turn_to(line.initial_course).abs() > 90.0)
}

#[cfg(test)]
mod tests {
    use ofd_geo::{LatLon, direct};
    use ofd_units::{Distance, Speed, TrueCourse};

    use super::RouteTracker;
    use crate::route::{Route, Waypoint};

    fn ll(lat: f64, lon: f64) -> LatLon {
        LatLon::new(lat, lon).unwrap()
    }

    fn waypoint(name: &str, lat: f64, lon: f64) -> Waypoint {
        Waypoint {
            name: name.to_owned(),
            position: ll(lat, lon),
        }
    }

    /// A nach Norden zu B, dann nach Osten zu C.
    fn route() -> Route {
        Route::new(vec![
            waypoint("A", 52.0, 13.0),
            waypoint("B", 52.5, 13.0),
            waypoint("C", 52.5, 14.0),
        ])
        .unwrap()
    }

    /// FLT-005: Am Start ist der zweite Wegpunkt das Ziel. Entfernung und
    /// Peilung gelten vom Flugzeug aus, die Reststrecke läuft über die
    /// übrigen Legs. Vergleichswerte aus GeographicLib 2.1.
    #[test]
    fn flt_005_guidance_to_the_next_waypoint() {
        let route = route();
        let mut tracker = RouteTracker::new();
        assert_eq!(tracker.target(), 1);
        // 10 km östlich der Linie A–B, auf der Höhe von A.
        let position = ll(52.0, 13.145_667);
        assert!(!tracker.update(&route, position).unwrap());
        let speed = Speed::from_kt(100.0).unwrap();
        let guidance = tracker.guidance(&route, position, Some(speed)).unwrap();
        assert_eq!(guidance.target, 1);
        assert!(
            (guidance.distance.as_m() - 56_518.4).abs() < 0.1,
            "{guidance:?}"
        );
        assert!((guidance.bearing.as_degrees() - 349.9196).abs() < 0.0001);
        assert!((guidance.time.unwrap().as_secs_f64() - 1098.6).abs() < 0.1);
        // Dazu das Leg B–C mit 67 909,7 m.
        assert!((guidance.remaining_distance.as_m() - 124_428.1).abs() < 0.1);
        assert!((guidance.remaining_time.unwrap().as_secs_f64() - 2418.7).abs() < 0.1);

        // Ohne verlässliche Geschwindigkeit keine Zeiten.
        let still = tracker.guidance(&route, position, None).unwrap();
        assert_eq!((still.time, still.remaining_time), (None, None));
        let stopped = tracker
            .guidance(&route, position, Some(Speed::ZERO))
            .unwrap();
        assert_eq!(stopped.time, None);
    }

    /// FLT-005: Liegt der Wegpunkt querab oder dahinter, gilt der nächste;
    /// davor nicht. Der letzte Wegpunkt bleibt Ziel.
    #[test]
    fn flt_005_passing_abeam_switches_to_the_next_waypoint() {
        let route = route();
        let b = ll(52.5, 13.0);
        let east = TrueCourse::from_degrees(90.0).unwrap();
        let km = |value: f64| Distance::from_km(value).unwrap();
        let mut tracker = RouteTracker::new();

        // 3 km seitlich der Linie und noch 200 m vor querab B: B bleibt Ziel.
        let before = direct(ll(52.4982, 13.0), east, km(3.0)).unwrap();
        assert!(!tracker.update(&route, before).unwrap());
        assert_eq!(tracker.target(), 1);
        // 200 m hinter querab: C gilt, obwohl B nie überflogen wurde.
        let after = direct(ll(52.5018, 13.0), east, km(3.0)).unwrap();
        assert!(tracker.update(&route, after).unwrap());
        assert_eq!(tracker.target(), 2);
        // Zurück vor B: Es wird nie rückwärts geschaltet.
        assert!(!tracker.update(&route, before).unwrap());
        assert_eq!(tracker.target(), 2);

        // Genau über dem Wegpunkt gilt er als erreicht.
        let mut over = RouteTracker::new();
        assert!(over.update(&route, b).unwrap());
        assert_eq!(over.target(), 2);

        // Hinter dem letzten Wegpunkt bleibt er das Ziel.
        let beyond = ll(52.5, 14.5);
        assert!(!tracker.update(&route, beyond).unwrap());
        assert_eq!(tracker.target(), 2);
        let guidance = tracker.guidance(&route, beyond, None).unwrap();
        assert_eq!(guidance.target, 2);
        assert!((guidance.bearing.as_degrees() - 270.0).abs() < 0.5);
        assert_eq!(guidance.distance, guidance.remaining_distance);

        // Weit hinter allem: mehrere Wegpunkte auf einmal.
        let mut far = RouteTracker::new();
        assert!(far.update(&route, ll(53.5, 15.0)).unwrap());
        assert_eq!(far.target(), 2);
    }

    /// FLT-005: Der Pilot kann einen Wegpunkt zum nächsten machen; der
    /// Start und Nummern hinter dem Ende sind dabei nicht wählbar.
    #[test]
    fn flt_005_target_can_be_set() {
        let route = route();
        let mut tracker = RouteTracker::new();
        tracker.set_target(&route, 2);
        assert_eq!(tracker.target(), 2);
        tracker.set_target(&route, 0);
        assert_eq!(tracker.target(), 1);
        tracker.set_target(&route, 9);
        assert_eq!(tracker.target(), 2);
        // Hin und zurück: Am Start ist der Umkehrpunkt das Ziel, nicht der
        // Start selbst.
        let there_and_back = Route::new(vec![
            waypoint("A", 52.0, 13.0),
            waypoint("B", 52.5, 13.0),
            waypoint("A", 52.0, 13.0),
        ])
        .unwrap();
        let mut tracker = RouteTracker::new();
        assert!(!tracker.update(&there_and_back, ll(52.0, 13.0)).unwrap());
        assert_eq!(tracker.target(), 1);
        assert!(tracker.update(&there_and_back, ll(52.5001, 13.0)).unwrap());
        assert_eq!(tracker.target(), 2);
    }
}
