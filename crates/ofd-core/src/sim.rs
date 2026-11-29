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

/// Ein Kreisflug mit festem Radius, fester Geschwindigkeit und fester Höhe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SimulatedFlight {
    center: LatLon,
    radius: Distance,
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
            center,
            radius,
            ground_speed,
            altitude,
            started,
        }
    }

    /// Der Flug, den die App zum Ausprobieren anbietet: 5 km um den
    /// Flugplatz Schönhagen (EDAZ) mit 100 kt in 2500 ft.
    pub fn around_schoenhagen(started: Duration) -> Result<Self, GeoError> {
        Ok(Self::circle(
            LatLon::new(52.2036, 13.1586)?,
            Distance::from_m(5000.0)?,
            Speed::from_kt(100.0)?,
            AltitudeAmsl::from_ft(2500.0)?,
            started,
        ))
    }

    /// Der Fix zum Zeitpunkt `time`.
    pub fn fix_at(&self, time: Duration) -> Result<PositionFix, GeoError> {
        let elapsed = time.saturating_sub(self.started);
        let flown = self.ground_speed.distance_in(elapsed);
        // Winkel vom Mittelpunkt zur Position, von Nord im Uhrzeigersinn.
        let angle = (flown.as_m() / self.radius.as_m())
            .to_degrees()
            .rem_euclid(360.0);
        let position = ofd_geo::direct(self.center, TrueCourse::from_degrees(angle)?, self.radius)?;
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
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;

    use super::SimulatedFlight;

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
}
