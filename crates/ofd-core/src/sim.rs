//! Simulierter Flug als Ersatz für den Empfänger, zum Ausprobieren der Karte
//! am Schreibtisch und für Tests.
//!
//! Die Simulation liefert Fixe wie ein Empfänger. Jede Anzeige, die aus ihr
//! stammt, ist als simuliert gekennzeichnet; sie darf nie mit einer echten
//! Position verwechselt werden.

use std::time::Duration;

use ofd_flight::PositionFix;
use ofd_geo::{GeoError, LatLon};
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};

/// Ein Punkt eines simulierten Flugs entlang einer Linie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PathPoint {
    /// Ort.
    pub position: LatLon,
    /// Höhe an diesem Ort; dazwischen ändert sie sich gleichmäßig.
    pub altitude: AltitudeAmsl,
}

/// Wohin ein simulierter Flug führt.
#[derive(Debug, Clone, PartialEq)]
enum Course {
    /// Im Uhrzeigersinn um einen Mittelpunkt.
    Circle { center: LatLon, radius: Distance },
    /// Von Punkt zu Punkt; `ends` nennt zu jedem Punkt die Strecke ab dem
    /// ersten in Metern.
    Path {
        points: Vec<PathPoint>,
        ends: Vec<f64>,
    },
}

/// Ein simulierter Flug mit fester Geschwindigkeit über Grund: ein Kreis in
/// fester Höhe oder eine Linie von Punkt zu Punkt.
#[derive(Debug, Clone, PartialEq)]
pub struct SimulatedFlight {
    course: Course,
    ground_speed: Speed,
    altitude: AltitudeAmsl,
    started: Duration,
}

impl SimulatedFlight {
    /// Kreisflug im Uhrzeigersinn um `center`, beginnend zum Zeitpunkt
    /// `started` nördlich des Mittelpunkts.
    #[must_use]
    pub fn circle(
        center: LatLon,
        radius: Distance,
        ground_speed: Speed,
        altitude: AltitudeAmsl,
        started: Duration,
    ) -> Self {
        Self {
            course: Course::Circle { center, radius },
            ground_speed,
            altitude,
            started,
        }
    }

    /// Der Flug, den die App ohne Route zum Ausprobieren anbietet: 5 km um
    /// den Flugplatz Schönhagen (EDAZ) mit 100 kt in 2500 ft.
    pub fn around_schoenhagen(started: Duration) -> Result<Self, GeoError> {
        Ok(Self::circle(
            LatLon::new(52.2036, 13.1586)?,
            Distance::from_m(5000.0)?,
            Speed::from_kt(100.0)?,
            AltitudeAmsl::from_ft(2500.0)?,
            started,
        ))
    }

    /// Flug von Punkt zu Punkt entlang `points`, beginnend zum Zeitpunkt
    /// `started` am ersten Punkt. Zwischen zwei Punkten geht es auf der
    /// kürzesten Verbindung; die Höhe ändert sich dabei gleichmäßig. Am
    /// letzten Punkt bleibt das Flugzeug stehen.
    ///
    /// Fehler bei weniger als zwei Punkten.
    pub fn along(
        points: Vec<PathPoint>,
        ground_speed: Speed,
        started: Duration,
    ) -> Result<Self, GeoError> {
        let (Some(first), true) = (points.first().copied(), points.len() >= 2) else {
            return Err(GeoError::RouteTooShort);
        };
        let mut ends = Vec::with_capacity(points.len());
        let mut total = 0.0;
        ends.push(total);
        for pair in points.windows(2) {
            let [from, to] = pair else { continue };
            total += ofd_geo::distance(from.position, to.position)?.as_m();
            ends.push(total);
        }
        Ok(Self {
            course: Course::Path { points, ends },
            ground_speed,
            altitude: first.altitude,
            started,
        })
    }

    /// Wie lange der Flug dauert; `None` beim Kreisflug, der nicht endet,
    /// und im Stand.
    #[must_use]
    pub fn duration(&self) -> Option<Duration> {
        match &self.course {
            Course::Circle { .. } => None,
            Course::Path { ends, .. } => {
                let total = Distance::from_m(*ends.last()?).ok()?;
                self.ground_speed.time_for(total).ok()
            }
        }
    }

    /// Der Fix zum Zeitpunkt `time`.
    pub fn fix_at(&self, time: Duration) -> Result<PositionFix, GeoError> {
        let elapsed = time.saturating_sub(self.started);
        let flown = self.ground_speed.distance_in(elapsed);
        match &self.course {
            Course::Circle { center, radius } => {
                // Winkel vom Mittelpunkt zur Position, von Nord im
                // Uhrzeigersinn.
                let angle = (flown.as_m() / radius.as_m())
                    .to_degrees()
                    .rem_euclid(360.0);
                let position = ofd_geo::direct(*center, TrueCourse::from_degrees(angle)?, *radius)?;
                // Im Uhrzeigersinn zeigt der Kurs 90° rechts vom Radius.
                let track = TrueCourse::from_degrees((angle + 90.0).rem_euclid(360.0))?;
                Ok(PositionFix {
                    position,
                    gnss_altitude: Some(self.altitude),
                    track: Some(track),
                    ground_speed: Some(self.ground_speed),
                    horizontal_accuracy: Distance::from_m(5.0)?,
                    time,
                })
            }
            Course::Path { points, ends } => self.path_fix(points, ends, flown.as_m(), time),
        }
    }

    fn path_fix(
        &self,
        points: &[PathPoint],
        ends: &[f64],
        flown_m: f64,
        time: Duration,
    ) -> Result<PositionFix, GeoError> {
        // Das Leg, auf dem das Flugzeug gerade ist: das erste, dessen Ende
        // noch vor ihm liegt.
        let leg = ends.iter().skip(1).position(|end| flown_m < *end);
        let accuracy = Distance::from_m(5.0)?;
        let Some(leg) = leg else {
            // Angekommen: Das Flugzeug steht am letzten Punkt.
            let last = points.last().ok_or(GeoError::RouteTooShort)?;
            return Ok(PositionFix {
                position: last.position,
                gnss_altitude: Some(last.altitude),
                track: None,
                ground_speed: Some(Speed::from_kt(0.0)?),
                horizontal_accuracy: accuracy,
                time,
            });
        };
        let (Some(from), Some(to), Some(start), Some(end)) = (
            points.get(leg),
            points.get(leg + 1),
            ends.get(leg),
            ends.get(leg + 1),
        ) else {
            return Err(GeoError::RouteTooShort);
        };
        let along_m = flown_m - start;
        let line = ofd_geo::inverse(from.position, to.position)?;
        let position = if along_m <= 0.0 {
            from.position
        } else {
            ofd_geo::direct(
                from.position,
                line.initial_course,
                Distance::from_m(along_m)?,
            )?
        };
        // Der Kurs an dieser Stelle der Verbindung, nicht der am Anfang.
        let track = ofd_geo::inverse(position, to.position)?.initial_course;
        let length_m = end - start;
        let fraction = if length_m > 0.0 {
            along_m / length_m
        } else {
            0.0
        };
        let altitude = from.altitude + (to.altitude - from.altitude).scaled(fraction)?;
        Ok(PositionFix {
            position,
            gnss_altitude: Some(altitude),
            track: Some(track),
            ground_speed: Some(self.ground_speed),
            horizontal_accuracy: accuracy,
            time,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_units::{AltitudeAmsl, Speed};

    use super::{PathPoint, SimulatedFlight};

    /// MAP-002: Der simulierte Flug bleibt auf seinem Kreis, fliegt mit der
    /// genannten Geschwindigkeit und nennt den Kurs, der dazu passt.
    #[test]
    fn map_002_simulated_flight_is_consistent() {
        let flight = SimulatedFlight::around_schoenhagen(Duration::from_secs(10)).unwrap();
        let center = LatLon::new(52.2036, 13.1586).unwrap();
        let mut previous = flight.fix_at(Duration::from_secs(10)).unwrap();
        // Start nördlich des Mittelpunkts mit Kurs Ost.
        assert!(previous.position.lat() > center.lat());
        assert!((previous.track.unwrap().as_degrees() - 90.0).abs() < 1e-9);
        for second in 11..=400 {
            let fix = flight.fix_at(Duration::from_secs(second)).unwrap();
            let radius = ofd_geo::distance(center, fix.position).unwrap().as_m();
            assert!((radius - 5000.0).abs() < 0.01, "{second}: {radius}");
            let step = ofd_geo::inverse(previous.position, fix.position).unwrap();
            // 100 kt sind 51,44 m/s; die Sehne ist unmerklich kürzer als der Bogen.
            assert!((step.distance.as_m() - 51.44).abs() < 0.05, "{second}");
            // Der genannte Kurs liegt zwischen den Kursen der beiden Sehnen.
            let turn = step.initial_course.turn_to(fix.track.unwrap());
            assert!((0.0..1.0).contains(&turn), "{second}: {turn}");
            assert_eq!(fix.time, Duration::from_secs(second));
            previous = fix;
        }
    }

    /// SIM-001: Ein Flug von Punkt zu Punkt bleibt auf der Verbindung, hält
    /// die Geschwindigkeit, nennt den Kurs zum nächsten Punkt, ändert die
    /// Höhe gleichmäßig und bleibt am Ende stehen.
    #[test]
    fn sim_001_flight_along_points() {
        let point = |lat: f64, lon: f64, feet: f64| PathPoint {
            position: LatLon::new(lat, lon).unwrap(),
            altitude: AltitudeAmsl::from_ft(feet).unwrap(),
        };
        // Schönhagen, dann nach Osten, dann nach Norden.
        let points = vec![
            point(52.2036, 13.1586, 1000.0),
            point(52.2036, 13.4586, 3000.0),
            point(52.4036, 13.4586, 3000.0),
        ];
        let first = ofd_geo::inverse(points[0].position, points[1].position).unwrap();
        let second = ofd_geo::inverse(points[1].position, points[2].position).unwrap();
        let speed = Speed::from_kt(120.0).unwrap();
        let flight =
            SimulatedFlight::along(points.clone(), speed, Duration::from_secs(100)).unwrap();
        let total = first.distance.as_m() + second.distance.as_m();
        let duration = flight.duration().unwrap().as_secs_f64();
        assert!((duration - total / speed.as_mps()).abs() < 1e-6);

        // Vor dem Start und im ersten Augenblick: am ersten Punkt.
        let fix = flight.fix_at(Duration::from_secs(50)).unwrap();
        assert_eq!(fix.position, points[0].position);
        let fix = flight.fix_at(Duration::from_secs(100)).unwrap();
        assert_eq!(fix.position, points[0].position);
        assert!((fix.track.unwrap().as_degrees() - first.initial_course.as_degrees()).abs() < 1e-9);
        assert!((fix.gnss_altitude.unwrap().as_ft() - 1000.0).abs() < 1e-9);

        // Auf halbem Weg des ersten Legs: halbe Höhe, auf der Verbindung.
        let half = first.distance.as_m() / 2.0 / speed.as_mps();
        let fix = flight
            .fix_at(Duration::from_secs_f64(100.0 + half))
            .unwrap();
        assert!((fix.gnss_altitude.unwrap().as_ft() - 2000.0).abs() < 1e-6);
        let to_start = ofd_geo::distance(points[0].position, fix.position)
            .unwrap()
            .as_m();
        let to_end = ofd_geo::distance(fix.position, points[1].position)
            .unwrap()
            .as_m();
        assert!((to_start + to_end - first.distance.as_m()).abs() < 1e-3);
        assert_eq!(fix.ground_speed, Some(speed));

        // Im zweiten Leg: Kurs Nord, Höhe 3000 ft.
        let later = (first.distance.as_m() + 5000.0) / speed.as_mps();
        let fix = flight
            .fix_at(Duration::from_secs_f64(100.0 + later))
            .unwrap();
        assert!(
            fix.track
                .unwrap()
                .as_degrees()
                .min(360.0 - fix.track.unwrap().as_degrees())
                < 0.01
        );
        assert!((fix.gnss_altitude.unwrap().as_ft() - 3000.0).abs() < 1e-6);
        let from_corner = ofd_geo::distance(points[1].position, fix.position)
            .unwrap()
            .as_m();
        assert!((from_corner - 5000.0).abs() < 1e-3);

        // Am Ende steht das Flugzeug am letzten Punkt.
        let fix = flight
            .fix_at(Duration::from_secs_f64(100.0 + duration + 30.0))
            .unwrap();
        assert_eq!(fix.position, points[2].position);
        assert_eq!(fix.track, None);
        assert_eq!(fix.ground_speed.unwrap().as_kt(), 0.0);

        assert!(SimulatedFlight::along(points[..1].to_vec(), speed, Duration::ZERO).is_err());
        assert_eq!(
            SimulatedFlight::around_schoenhagen(Duration::ZERO)
                .unwrap()
                .duration(),
            None
        );
    }
}
