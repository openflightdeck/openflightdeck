//! Gemeinsames Werkzeug der Tests: erfundene Lufträume, ein simuliertes
//! Flugzeug und der Weg vom Fix zur Warnung, wie der Kern ihn geht.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;
use std::time::Duration;

use ofd_alerts::{Alert, AlertLevel, AlertMonitor, Observation, lookahead_line};
use ofd_geo::{LatLon, VerticalBounds, VerticalLimit, direct};
use ofd_navdata::{
    Activation, Airspace, AirspaceClass, AirspaceCrossing, AirspaceKind, AirspaceShape,
    CalendarDate, Origin, Source, UtcTime,
};
use ofd_units::{AltitudeAmsl, Distance, Qnh, Speed, TrueCourse};

pub fn ll(lat: f64, lon: f64) -> LatLon {
    LatLon::new(lat, lon).unwrap()
}

pub fn meters(value: f64) -> Distance {
    Distance::from_m(value).unwrap()
}

pub fn kt(value: f64) -> Speed {
    Speed::from_kt(value).unwrap()
}

pub fn amsl(feet: f64) -> AltitudeAmsl {
    AltitudeAmsl::from_ft(feet).unwrap()
}

pub fn course(degrees: f64) -> TrueCourse {
    TrueCourse::from_degrees(degrees.rem_euclid(360.0)).unwrap()
}

pub fn secs(value: f64) -> Duration {
    Duration::from_secs_f64(value)
}

pub fn utc() -> UtcTime {
    UtcTime::parse("2026-11-29T12:00:00Z").unwrap()
}

/// Mittelpunkt der erfundenen Lufträume, südwestlich von Berlin.
pub fn center() -> LatLon {
    ll(52.0, 13.0)
}

/// Ein Punkt `east` Meter östlich und `north` Meter nördlich von `origin`.
pub fn offset(origin: LatLon, east: f64, north: f64) -> LatLon {
    let north_point = direct(
        origin,
        course(if north >= 0.0 { 0.0 } else { 180.0 }),
        meters(north.abs()),
    )
    .unwrap();
    direct(
        north_point,
        course(if east >= 0.0 { 90.0 } else { 270.0 }),
        meters(east.abs()),
    )
    .unwrap()
}

/// Ein Quadrat um `middle` mit der halben Kantenlänge `half` in Metern.
pub fn square(middle: LatLon, half: f64) -> Vec<LatLon> {
    vec![
        offset(middle, -half, -half),
        offset(middle, half, -half),
        offset(middle, half, half),
        offset(middle, -half, half),
    ]
}

/// Ein Vieleck, das einem Kreis um `middle` mit dem Radius `radius` in
/// Metern von innen folgt.
pub fn circle(middle: LatLon, radius: f64) -> Vec<LatLon> {
    (0..72)
        .map(|step| direct(middle, course(f64::from(step) * 5.0), meters(radius)).unwrap())
        .collect()
}

pub fn airspace(
    name: &str,
    kind: AirspaceKind,
    class: AirspaceClass,
    corners: Vec<LatLon>,
    lower: VerticalLimit,
    upper: VerticalLimit,
) -> Arc<Airspace> {
    Arc::new(Airspace {
        name: name.to_owned(),
        class,
        kind,
        shape: AirspaceShape::new(corners, VerticalBounds::new(lower, upper).unwrap()).unwrap(),
        lower_minimum: None,
        upper_maximum: None,
        activation: Activation::default(),
        active_from: None,
        active_until: None,
        frequencies: Vec::new(),
        origin: Origin {
            source: Source::OpenAip,
            record_id: format!("test-{name}"),
            as_of: CalendarDate::parse("2026-11-28").unwrap(),
        },
    })
}

/// Eine Kontrollzone der Klasse D von GND bis 2500 ft.
pub fn ctr(name: &str, corners: Vec<LatLon>) -> Arc<Airspace> {
    airspace(
        name,
        AirspaceKind::Ctr,
        AirspaceClass::D,
        corners,
        VerticalLimit::Ground,
        VerticalLimit::Amsl(amsl(2500.0)),
    )
}

/// Die Lufträume der Testwelt und, was die Navigationsdaten dazu sagen
/// würden.
pub struct World {
    pub airspaces: Vec<Arc<Airspace>>,
}

impl World {
    pub fn new(airspaces: Vec<Arc<Airspace>>) -> Self {
        Self { airspaces }
    }

    /// Wie `NavStore::airspaces_along`: alle Lufträume, deren seitliche
    /// Grenze die Linie kreuzt oder enthält.
    pub fn along(&self, line: &[LatLon]) -> Vec<AirspaceCrossing> {
        self.airspaces
            .iter()
            .filter_map(|airspace| {
                let traversals = airspace.shape.volume().boundary().traversals(line).unwrap();
                (!traversals.is_empty()).then(|| AirspaceCrossing {
                    airspace: Arc::clone(airspace),
                    traversals,
                })
            })
            .collect()
    }

    /// Ein Fix durch den Monitor, wie der Kern es tut.
    pub fn feed(&self, monitor: &mut AlertMonitor, observation: &Observation) {
        let crossings = match lookahead_line(observation, monitor.settings()).unwrap() {
            Some(line) => self.along(&line),
            None => Vec::new(),
        };
        // Ebenes Gelände auf 150 ft, wie südlich von Berlin.
        let terrain = |_: LatLon| Some(amsl(150.0));
        monitor.update(observation, &crossings, &terrain);
    }
}

/// Ein Flugzeugzustand für einen Fix.
#[derive(Debug, Clone, Copy)]
pub struct Aircraft {
    pub position: LatLon,
    pub track: f64,
    pub speed_kt: f64,
    pub altitude_ft: Option<f64>,
    pub qnh: Option<Qnh>,
}

impl Aircraft {
    pub fn at(position: LatLon, track: f64, speed_kt: f64, altitude_ft: f64) -> Self {
        Self {
            position,
            track,
            speed_kt,
            altitude_ft: Some(altitude_ft),
            qnh: None,
        }
    }

    pub fn observation(&self, time: f64) -> Observation {
        Observation {
            time: secs(time),
            position: self.position,
            track: Some(course(self.track)),
            ground_speed: Some(kt(self.speed_kt)),
            altitude: self.altitude_ft.map(amsl),
            qnh: self.qnh,
            utc: Some(utc()),
        }
    }

    /// Fliegt `seconds` Sekunden auf dem jetzigen Kurs weiter.
    pub fn advance(&mut self, seconds: f64) {
        self.position = direct(
            self.position,
            course(self.track),
            kt(self.speed_kt).distance_in(secs(seconds)),
        )
        .unwrap();
    }
}

/// Die Warnung vor dem Luftraum `name`, wenn eine gezeigt wird.
pub fn alert_for(monitor: &AlertMonitor, time: f64, name: &str) -> Option<Alert> {
    monitor
        .alerts(secs(time))
        .into_iter()
        .find(|alert| alert.airspace.name == name)
}

pub fn level_of(monitor: &AlertMonitor, time: f64, name: &str) -> Option<AlertLevel> {
    alert_for(monitor, time, name).map(|alert| alert.level)
}
