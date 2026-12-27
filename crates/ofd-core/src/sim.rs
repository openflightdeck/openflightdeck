//! Simulierter Flug als Ersatz für den Empfänger, zum Ausprobieren der Karte
//! am Schreibtisch und für Tests.
//!
//! Die Simulation liefert Fixe wie ein Empfänger. Jede Anzeige, die aus ihr
//! stammt, ist als simuliert gekennzeichnet; sie darf nie mit einer echten
//! Position verwechselt werden.

use std::fmt;
use std::time::Duration;

use ofd_flight::PositionFix;
use ofd_geo::{GeoError, LatLon};
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};

/// So lange steht das Flugzeug in einem ganzen Flug, bevor es losrollt.
pub const STAND_BEFORE_ROLL: Duration = Duration::from_secs(10);
/// Beschleunigung im Startlauf und Verzögerung beim Ausrollen in m/s².
const GROUND_ACCELERATION_MPS2: f64 = 1.5;
/// Steigrate eines ganzen Flugs in Fuß je Minute.
const CLIMB_FPM: f64 = 700.0;
/// Sinkrate eines ganzen Flugs in Fuß je Minute.
const DESCENT_FPM: f64 = 500.0;
/// Geschwindigkeit beim Rollen zum Abstellplatz in Knoten.
const TAXI_KT: f64 = 12.0;
/// Strecke vom Ende des Ausrollens bis zum Abstellplatz in Metern.
const TAXI_M: f64 = 150.0;
/// Strecke, auf der das Flugzeug am Abstellplatz zum Stehen kommt.
const STOP_M: f64 = 15.0;
/// Langsamer hebt der simulierte Flug nicht ab, in Knoten.
const SLOWEST_LIFTOFF_KT: f64 = 45.0;
/// Die Platzrunde ohne Route: Höhe über dem Platz in Fuß.
const PATTERN_HEIGHT_FT: f64 = 1000.0;
/// Die Platzrunde ohne Route: Geschwindigkeit in Knoten.
const PATTERN_KT: f64 = 80.0;

/// Die laufende Simulation für die Anzeige (UX-040). Solange es sie gibt,
/// hat der ganze Bildschirm einen Rahmen mit diesem Wort, in jedem Bereich,
/// auf Seiten und über Blättern: Eine simulierte Position steht nie ohne
/// Kennzeichen da.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationDisplay {
    /// Ob sie angehalten ist.
    pub paused: bool,
    /// Das Wort am Rahmen und in der Meldung: `Simulation`, angehalten
    /// `Simulation angehalten`.
    pub title: &'static str,
    /// Der Satz dazu: `Die Position ist nicht echt`.
    pub detail: &'static str,
}

impl SimulationDisplay {
    /// Die Anzeige zu einer Simulation, die läuft oder angehalten ist.
    #[must_use]
    pub fn new(paused: bool) -> Self {
        Self {
            paused,
            title: if paused {
                crate::wording::SIMULATION_PAUSED
            } else {
                crate::wording::SIMULATION
            },
            detail: crate::wording::SIMULATION_NOT_REAL,
        }
    }
}

/// Ein Abschnitt eines simulierten Flugs von Stand zu Stand.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    /// Das Flugzeug steht.
    Hold {
        /// Wie lange.
        duration: Duration,
    },
    /// Das Flugzeug legt `distance` auf der Linie zurück. Geschwindigkeit
    /// und Höhe ändern sich dabei gleichmäßig bis zu den genannten Werten.
    Move {
        /// Strecke dieses Abschnitts.
        distance: Distance,
        /// Geschwindigkeit über Grund am Ende.
        speed: Speed,
        /// Höhe am Ende.
        altitude: AltitudeAmsl,
        /// Ob das Flugzeug dabei am Boden rollt.
        on_ground: bool,
    },
}

/// Warum sich ein simulierter Flug nicht bauen lässt.
#[derive(Debug, Clone, PartialEq)]
pub enum SimError {
    /// Eine Rechnung auf der Erdoberfläche ist gescheitert.
    Geo(GeoError),
    /// Die Abschnitte passen nicht zur Linie.
    Stages(&'static str),
}

impl fmt::Display for SimError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Geo(err) => write!(f, "{err}"),
            Self::Stages(detail) => f.write_str(detail),
        }
    }
}

impl std::error::Error for SimError {}

impl From<GeoError> for SimError {
    fn from(err: GeoError) -> Self {
        Self::Geo(err)
    }
}

impl From<ofd_units::UnitsError> for SimError {
    fn from(err: ofd_units::UnitsError) -> Self {
        Self::Geo(err.into())
    }
}

/// Ein Abschnitt mit allem, was zum Rechnen eines Fixes gebraucht wird.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    /// Beginn in Sekunden seit dem Start des Flugs.
    start_s: f64,
    duration_s: f64,
    /// Strecke ab dem ersten Punkt in Metern.
    start_m: f64,
    length_m: f64,
    /// Geschwindigkeit am Anfang und am Ende in m/s.
    from_mps: f64,
    to_mps: f64,
    from_altitude: AltitudeAmsl,
    to_altitude: AltitudeAmsl,
    on_ground: bool,
}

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
    /// Entlang einer Linie in Abschnitten mit wechselnder Geschwindigkeit
    /// und Höhe; `ends` wie bei `Path`.
    Staged {
        points: Vec<LatLon>,
        ends: Vec<f64>,
        steps: Vec<Step>,
    },
}

/// Strecke ab dem ersten Punkt zu jedem Punkt einer Linie in Metern.
fn cumulative(points: &[LatLon]) -> Result<Vec<f64>, GeoError> {
    let mut ends = Vec::with_capacity(points.len());
    let mut total = 0.0;
    ends.push(total);
    for pair in points.windows(2) {
        let [from, to] = pair else { continue };
        total += ofd_geo::distance(*from, *to)?.as_m();
        ends.push(total);
    }
    Ok(ends)
}

/// Ort und Kurs auf einer Linie nach `along_m` Metern. Hinter dem Ende der
/// Linie ist es ihr letzter Punkt, ohne Kurs.
fn point_along(
    points: &[LatLon],
    ends: &[f64],
    along_m: f64,
) -> Result<(LatLon, Option<TrueCourse>), GeoError> {
    let leg = ends.iter().skip(1).position(|end| along_m < *end);
    let Some(leg) = leg else {
        let last = points.last().ok_or(GeoError::RouteTooShort)?;
        return Ok((*last, None));
    };
    let (Some(from), Some(to), Some(start)) = (points.get(leg), points.get(leg + 1), ends.get(leg))
    else {
        return Err(GeoError::RouteTooShort);
    };
    let rest_m = (along_m - start).max(0.0);
    let position = if rest_m <= 0.0 {
        *from
    } else {
        let line = ofd_geo::inverse(*from, *to)?;
        ofd_geo::direct(*from, line.initial_course, Distance::from_m(rest_m)?)?
    };
    // Der Kurs an dieser Stelle der Verbindung, nicht der am Anfang.
    let track = ofd_geo::inverse(position, *to)?.initial_course;
    Ok((position, Some(track)))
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
        let positions: Vec<LatLon> = points.iter().map(|point| point.position).collect();
        let ends = cumulative(&positions)?;
        Ok(Self {
            course: Course::Path { points, ends },
            ground_speed,
            altitude: first.altitude,
            started,
        })
    }

    /// Flug in Abschnitten entlang der Linie `points`, beginnend zum
    /// Zeitpunkt `started` am ersten Punkt in der Höhe `altitude` im Stand.
    /// Nach dem letzten Abschnitt steht das Flugzeug, wo es ist.
    ///
    /// Fehler bei weniger als zwei Punkten, bei einem Abschnitt, der sich
    /// im Stand bewegen soll, und wenn die Abschnitte zusammen länger sind
    /// als die Linie.
    pub fn staged(
        points: Vec<LatLon>,
        altitude: AltitudeAmsl,
        stages: &[Stage],
        started: Duration,
    ) -> Result<Self, SimError> {
        if points.len() < 2 {
            return Err(GeoError::RouteTooShort.into());
        }
        let ends = cumulative(&points)?;
        let length_m = ends.last().copied().unwrap_or(0.0);
        let mut steps = Vec::with_capacity(stages.len());
        let (mut time_s, mut way_m, mut speed_mps, mut height) = (0.0, 0.0, 0.0, altitude);
        for stage in stages {
            let step = match *stage {
                Stage::Hold { duration } => {
                    if speed_mps > 0.0 {
                        return Err(SimError::Stages("Halt aus der Bewegung heraus"));
                    }
                    Step {
                        start_s: time_s,
                        duration_s: duration.as_secs_f64(),
                        start_m: way_m,
                        length_m: 0.0,
                        from_mps: 0.0,
                        to_mps: 0.0,
                        from_altitude: height,
                        to_altitude: height,
                        on_ground: true,
                    }
                }
                Stage::Move {
                    distance,
                    speed,
                    altitude,
                    on_ground,
                } => {
                    let mean_mps = (speed_mps + speed.as_mps()) / 2.0;
                    if distance.as_m() <= 0.0 || mean_mps <= 0.0 {
                        return Err(SimError::Stages("Abschnitt ohne Strecke oder im Stand"));
                    }
                    Step {
                        start_s: time_s,
                        duration_s: distance.as_m() / mean_mps,
                        start_m: way_m,
                        length_m: distance.as_m(),
                        from_mps: speed_mps,
                        to_mps: speed.as_mps(),
                        from_altitude: height,
                        to_altitude: altitude,
                        on_ground,
                    }
                }
            };
            time_s += step.duration_s;
            way_m += step.length_m;
            speed_mps = step.to_mps;
            height = step.to_altitude;
            steps.push(step);
        }
        if way_m > length_m + 1.0 {
            return Err(SimError::Stages("Abschnitte sind länger als die Linie"));
        }
        Ok(Self {
            course: Course::Staged {
                points,
                ends,
                steps,
            },
            ground_speed: Speed::ZERO,
            altitude,
            started,
        })
    }

    /// Verschiebt den Flug um `by` nach hinten: Alles, was noch kommt,
    /// geschieht um so viel später. So setzt die Simulation nach dem
    /// Anhalten dort fort, wo sie stand (UX-040).
    pub fn delay(&mut self, by: Duration) {
        self.started = self.started.saturating_add(by);
    }

    /// Ob das Flugzeug zum Zeitpunkt `time` am Boden ist. Kreisflug und
    /// Flug von Punkt zu Punkt sind immer in der Luft.
    #[must_use]
    pub fn on_ground_at(&self, time: Duration) -> bool {
        let Course::Staged { steps, .. } = &self.course else {
            return false;
        };
        let elapsed_s = time.saturating_sub(self.started).as_secs_f64();
        steps
            .iter()
            .rev()
            .find(|step| step.start_s <= elapsed_s)
            .or(steps.first())
            .is_none_or(|step| step.on_ground)
    }

    /// Wann das Flugzeug abhebt und aufsetzt: die Zeitpunkte, zu denen ein
    /// Abschnitt in der Luft auf einen am Boden folgt (`true`) oder
    /// umgekehrt (`false`). Leer außer bei einem Flug in Abschnitten.
    #[must_use]
    pub fn ground_contacts(&self) -> Vec<(Duration, bool)> {
        let Course::Staged { steps, .. } = &self.course else {
            return Vec::new();
        };
        steps
            .windows(2)
            .filter_map(|pair| {
                let [before, after] = pair else { return None };
                (before.on_ground != after.on_ground).then(|| {
                    let at = Duration::try_from_secs_f64(after.start_s).unwrap_or(Duration::ZERO);
                    (self.started + at, before.on_ground)
                })
            })
            .collect()
    }

    /// Wie lange der Flug dauert; `None` beim Kreisflug, der nicht endet,
    /// und im Stand.
    #[must_use]
    pub fn duration(&self) -> Option<Duration> {
        match &self.course {
            Course::Circle { .. } => None,
            Course::Staged { steps, .. } => {
                let last = steps.last()?;
                Duration::try_from_secs_f64(last.start_s + last.duration_s).ok()
            }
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
            Course::Staged {
                points,
                ends,
                steps,
            } => self.staged_fix(points, ends, steps, elapsed.as_secs_f64(), time),
        }
    }

    fn staged_fix(
        &self,
        points: &[LatLon],
        ends: &[f64],
        steps: &[Step],
        elapsed_s: f64,
        time: Duration,
    ) -> Result<PositionFix, GeoError> {
        let accuracy = Distance::from_m(5.0)?;
        let step = steps.iter().rev().find(|step| step.start_s <= elapsed_s);
        // Wo das Flugzeug ist, wie schnell und wie hoch.
        let (way_m, speed_mps, altitude) = match step {
            None => (0.0, 0.0, self.altitude),
            Some(step) if elapsed_s >= step.start_s + step.duration_s => {
                // Hinter dem letzten Abschnitt: Das Flugzeug steht.
                (step.start_m + step.length_m, 0.0, step.to_altitude)
            }
            Some(step) => {
                let into_s = elapsed_s - step.start_s;
                let part = if step.duration_s > 0.0 {
                    into_s / step.duration_s
                } else {
                    0.0
                };
                let gain_mps = step.to_mps - step.from_mps;
                let way_m = step.start_m + step.from_mps * into_s + gain_mps * part * into_s / 2.0;
                let altitude =
                    step.from_altitude + (step.to_altitude - step.from_altitude).scaled(part)?;
                (way_m, step.from_mps + gain_mps * part, altitude)
            }
        };
        let (position, track) = point_along(points, ends, way_m)?;
        Ok(PositionFix {
            position,
            gnss_altitude: Some(altitude),
            track: track.filter(|_| speed_mps > 0.0),
            ground_speed: Some(Speed::from_mps(speed_mps)?),
            horizontal_accuracy: accuracy,
            time,
        })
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

/// Geschwindigkeit, mit der ein ganzer Flug abhebt und aufsetzt.
fn liftoff_speed(cruise: Speed) -> Result<Speed, SimError> {
    let knots = (cruise.as_kt() * 0.6)
        .max(SLOWEST_LIFTOFF_KT)
        .min(cruise.as_kt());
    Ok(Speed::from_kt(knots)?)
}

/// Strecke eines Steig- oder Sinkflugs über `height` mit `rate_fpm` bei
/// einer Geschwindigkeit, die sich gleichmäßig von `from` nach `to` ändert.
fn slope_m(height: Distance, rate_fpm: f64, from: Speed, to: Speed) -> f64 {
    let seconds = height.as_ft().abs() / rate_fpm * 60.0;
    (from.as_mps() + to.as_mps()) / 2.0 * seconds
}

/// Strecke, auf der sich die Geschwindigkeit am Boden von `from` nach `to`
/// ändert.
fn ground_run_m(from: Speed, to: Speed) -> f64 {
    ((from.as_mps().powi(2) - to.as_mps().powi(2)).abs() / (2.0 * GROUND_ACCELERATION_MPS2))
        .max(1.0)
}

/// Ein ganzer Flug entlang `points` von Stand zu Stand (SIM-002): stehen,
/// losrollen, abheben, auf `cruise` steigen, mit `speed` fliegen, sinken,
/// aufsetzen, ausrollen, zum Abstellplatz rollen und stehen.
///
/// `ground` nennt die Geländehöhe an einem Ort; wo es keine nennt, gilt am
/// Anfang `start_elevation` und am Ende `end_elevation`. Reicht die Strecke
/// für Steig- und Sinkflug nicht, fliegt die Simulation entsprechend
/// niedriger.
pub fn whole_flight(
    points: Vec<LatLon>,
    ground: &dyn Fn(LatLon) -> Option<AltitudeAmsl>,
    start_elevation: AltitudeAmsl,
    end_elevation: AltitudeAmsl,
    cruise: AltitudeAmsl,
    speed: Speed,
    started: Duration,
) -> Result<SimulatedFlight, SimError> {
    if points.len() < 2 {
        return Err(GeoError::RouteTooShort.into());
    }
    let ends = cumulative(&points)?;
    let total_m = ends.last().copied().unwrap_or(0.0);
    let liftoff = liftoff_speed(speed)?;
    let taxi = Speed::from_kt(TAXI_KT)?;
    let roll_m = ground_run_m(Speed::ZERO, liftoff);
    let rollout_m = ground_run_m(liftoff, taxi);
    let after_touchdown_m = rollout_m + TAXI_M + STOP_M;
    let touchdown_m = total_m - after_touchdown_m;
    let air_m = touchdown_m - roll_m;
    if air_m < 500.0 {
        return Err(SimError::Stages(
            "die Route ist für Start und Landung zu kurz",
        ));
    }
    let elevation = |along_m: f64, fallback: AltitudeAmsl| -> Result<AltitudeAmsl, SimError> {
        let (position, _) = point_along(&points, &ends, along_m)?;
        Ok(ground(position).unwrap_or(fallback))
    };
    let stand = ground(*points.first().ok_or(GeoError::RouteTooShort)?).unwrap_or(start_elevation);
    let from = elevation(roll_m, start_elevation)?;
    let to = elevation(touchdown_m, end_elevation)?;
    let parked = ground(*points.last().ok_or(GeoError::RouteTooShort)?).unwrap_or(end_elevation);

    // Mindestens 500 ft über dem höheren der beiden Plätze.
    let floor_ft = from.as_ft().max(to.as_ft()) + 500.0;
    let mut top = AltitudeAmsl::from_ft(cruise.as_ft().max(floor_ft))?;
    let slopes = |top: AltitudeAmsl| {
        (
            slope_m(top - from, CLIMB_FPM, liftoff, speed),
            slope_m(top - to, DESCENT_FPM, speed, liftoff),
        )
    };
    let (mut climb_m, mut descent_m) = slopes(top);
    if climb_m + descent_m > air_m * 0.9 {
        // Zu kurz für die volle Höhe: so hoch, wie es auf 90 % der Strecke
        // geht.
        let part = air_m * 0.9 / (climb_m + descent_m);
        let base_ft = from.as_ft().max(to.as_ft());
        top = AltitudeAmsl::from_ft(base_ft + (top.as_ft() - base_ft) * part)?;
        (climb_m, descent_m) = slopes(top);
    }
    let level_m = air_m - climb_m - descent_m;
    let meters = |value: f64| Distance::from_m(value);
    let mut stages = vec![
        Stage::Hold {
            duration: STAND_BEFORE_ROLL,
        },
        Stage::Move {
            distance: meters(roll_m)?,
            speed: liftoff,
            altitude: from,
            on_ground: true,
        },
        Stage::Move {
            distance: meters(climb_m)?,
            speed,
            altitude: top,
            on_ground: false,
        },
    ];
    if level_m > 1.0 {
        stages.push(Stage::Move {
            distance: meters(level_m)?,
            speed,
            altitude: top,
            on_ground: false,
        });
    }
    stages.extend([
        Stage::Move {
            distance: meters(descent_m)?,
            speed: liftoff,
            altitude: to,
            on_ground: false,
        },
        Stage::Move {
            distance: meters(rollout_m)?,
            speed: taxi,
            altitude: to,
            on_ground: true,
        },
        Stage::Move {
            distance: meters(TAXI_M)?,
            speed: taxi,
            altitude: parked,
            on_ground: true,
        },
        Stage::Move {
            distance: meters(STOP_M)?,
            speed: Speed::ZERO,
            altitude: parked,
            on_ground: true,
        },
    ]);
    SimulatedFlight::staged(points, stand, &stages, started)
}

/// Der ganze Flug, den die App ohne Route anbietet (SIM-002): zwei
/// Platzrunden in Schönhagen (EDAZ), die erste endet mit einem
/// Touch-and-go, die zweite mit Landung und Abstellen. `elevation` ist die
/// Höhe des Platzes.
pub fn pattern_at_schoenhagen(
    elevation: AltitudeAmsl,
    started: Duration,
) -> Result<SimulatedFlight, SimError> {
    let field = LatLon::new(52.2036, 13.1586)?;
    let leg = |from: LatLon, degrees: f64, meters: f64| -> Result<LatLon, SimError> {
        Ok(ofd_geo::direct(
            from,
            TrueCourse::from_degrees(degrees)?,
            Distance::from_m(meters)?,
        )?)
    };
    // Piste 07: Abflug, Querabflug nach Süden, Gegenanflug, Queranflug,
    // Endanflug zurück zum Platz.
    let upwind = leg(field, 70.0, 2500.0)?;
    let crosswind = leg(upwind, 160.0, 1800.0)?;
    let downwind = leg(crosswind, 250.0, 5000.0)?;
    let base = leg(downwind, 340.0, 1800.0)?;
    let parked = leg(field, 70.0, 700.0)?;
    let points = vec![
        field, upwind, crosswind, downwind, base, field, upwind, crosswind, downwind, base, field,
        parked,
    ];
    let ends = cumulative(&points)?;
    // Eine Runde endet am Platz: beim sechsten und beim elften Punkt.
    let (Some(first_round_m), Some(second_round_m)) = (ends.get(5), ends.get(10)) else {
        return Err(GeoError::RouteTooShort.into());
    };

    let speed = Speed::from_kt(PATTERN_KT)?;
    let liftoff = liftoff_speed(speed)?;
    let slow = Speed::from_kt(liftoff.as_kt() - 6.0)?;
    let taxi = Speed::from_kt(TAXI_KT)?;
    let top = AltitudeAmsl::from_ft(elevation.as_ft() + PATTERN_HEIGHT_FT)?;
    let height = top - elevation;
    let climb_m = slope_m(height, CLIMB_FPM, liftoff, speed);
    let descent_m = slope_m(height, DESCENT_FPM, speed, liftoff);
    let roll_m = ground_run_m(Speed::ZERO, liftoff);
    // Touch-and-go: kurz langsamer, dann wieder Gas.
    let touch_m = ground_run_m(liftoff, slow) + 60.0;
    let go_m = ground_run_m(slow, liftoff) + 60.0;
    let rollout_m = ground_run_m(liftoff, taxi);
    let meters = |value: f64| Distance::from_m(value);
    let on_ground = |distance: f64, speed: Speed| -> Result<Stage, SimError> {
        Ok(Stage::Move {
            distance: meters(distance)?,
            speed,
            altitude: elevation,
            on_ground: true,
        })
    };
    let round = |from_m: f64, to_m: f64| -> Result<[Stage; 3], SimError> {
        Ok([
            Stage::Move {
                distance: meters(climb_m)?,
                speed,
                altitude: top,
                on_ground: false,
            },
            Stage::Move {
                distance: meters(to_m - from_m - climb_m - descent_m)?,
                speed,
                altitude: top,
                on_ground: false,
            },
            Stage::Move {
                distance: meters(descent_m)?,
                speed: liftoff,
                altitude: elevation,
                on_ground: false,
            },
        ])
    };
    let mut stages = vec![
        Stage::Hold {
            duration: STAND_BEFORE_ROLL,
        },
        on_ground(roll_m, liftoff)?,
    ];
    stages.extend(round(roll_m, *first_round_m)?);
    stages.push(on_ground(touch_m, slow)?);
    stages.push(on_ground(go_m, liftoff)?);
    stages.extend(round(first_round_m + touch_m + go_m, *second_round_m)?);
    stages.push(on_ground(rollout_m, taxi)?);
    let rest_m = ends.last().copied().unwrap_or(0.0) - second_round_m - rollout_m - STOP_M;
    stages.push(on_ground(rest_m, taxi)?);
    stages.push(on_ground(STOP_M, Speed::ZERO)?);
    SimulatedFlight::staged(points, elevation, &stages, started)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_units::{AltitudeAmsl, Speed};

    use ofd_units::Distance;

    use super::{
        PathPoint, SimError, SimulatedFlight, Stage, pattern_at_schoenhagen, whole_flight,
    };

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

    fn stage(meters: f64, knots: f64, feet: f64, on_ground: bool) -> Stage {
        Stage::Move {
            distance: Distance::from_m(meters).unwrap(),
            speed: Speed::from_kt(knots).unwrap(),
            altitude: AltitudeAmsl::from_ft(feet).unwrap(),
            on_ground,
        }
    }

    /// SIM-002: Ein Flug in Abschnitten steht, beschleunigt gleichmäßig,
    /// steigt gleichmäßig und bleibt am Ende stehen. Der Weg zwischen zwei
    /// Fixen passt zur genannten Geschwindigkeit, der Kurs zur Linie.
    #[test]
    fn sim_002_staged_flight_is_consistent() {
        let points = vec![
            LatLon::new(52.2036, 13.1586).unwrap(),
            LatLon::new(52.2036, 13.4586).unwrap(),
            LatLon::new(52.4036, 13.4586).unwrap(),
        ];
        let stages = [
            Stage::Hold {
                duration: Duration::from_secs(10),
            },
            stage(400.0, 60.0, 100.0, true),
            stage(6000.0, 100.0, 2100.0, false),
            stage(25_000.0, 100.0, 2100.0, false),
            stage(8000.0, 60.0, 300.0, false),
            stage(500.0, 0.0, 300.0, true),
        ];
        let ground = AltitudeAmsl::from_ft(100.0).unwrap();
        let flight =
            SimulatedFlight::staged(points.clone(), ground, &stages, Duration::from_secs(50))
                .unwrap();
        // 10 s Stand, dann je Abschnitt Strecke durch mittlere
        // Geschwindigkeit.
        let mps = |knots: f64| knots * 1852.0 / 3600.0;
        let roll = 400.0 / mps(30.0);
        let climb = 6000.0 / mps(80.0);
        let level = 25_000.0 / mps(100.0);
        let descent = 8000.0 / mps(80.0);
        let stop = 500.0 / mps(30.0);
        let total = 10.0 + roll + climb + level + descent + stop;
        assert!((flight.duration().unwrap().as_secs_f64() - total).abs() < 1e-6);
        let contacts = flight.ground_contacts();
        assert_eq!(contacts.len(), 2);
        assert!((contacts[0].0.as_secs_f64() - (60.0 + roll)).abs() < 1e-6);
        assert!(contacts[0].1);
        let touchdown = 60.0 + roll + climb + level + descent;
        assert!((contacts[1].0.as_secs_f64() - touchdown).abs() < 1e-6);
        assert!(!contacts[1].1);

        // Vor dem Start und im Stand: am ersten Punkt, ohne Kurs.
        for second in [0, 50, 59] {
            let fix = flight.fix_at(Duration::from_secs(second)).unwrap();
            assert_eq!(fix.position, points[0]);
            assert_eq!(fix.ground_speed, Some(Speed::ZERO));
            assert_eq!(fix.track, None);
            assert_eq!(fix.gnss_altitude, Some(ground));
            assert!(flight.on_ground_at(Duration::from_secs(second)));
        }
        // Mitten im Startlauf: halbe Zeit, halbe Geschwindigkeit, ein
        // Viertel der Strecke.
        let fix = flight
            .fix_at(Duration::from_secs_f64(60.0 + roll / 2.0))
            .unwrap();
        assert!((fix.ground_speed.unwrap().as_kt() - 30.0).abs() < 1e-9);
        let rolled = ofd_geo::distance(points[0], fix.position).unwrap().as_m();
        assert!((rolled - 100.0).abs() < 1e-3, "{rolled}");
        // Mitten im Steigflug: halbe Höhe.
        let half = Duration::from_secs_f64(60.0 + roll + climb / 2.0);
        let fix = flight.fix_at(half).unwrap();
        assert!((fix.gnss_altitude.unwrap().as_ft() - 1100.0).abs() < 1e-6);
        assert!(!flight.on_ground_at(half));

        // Sekunde für Sekunde: Der Weg passt zur mittleren Geschwindigkeit
        // der beiden Fixe, auch um die Ecke der Linie auf wenige Meter.
        let mut previous = flight.fix_at(Duration::from_secs(50)).unwrap();
        for second in 51..=(50 + total.ceil() as u64 + 20) {
            let fix = flight.fix_at(Duration::from_secs(second)).unwrap();
            let moved = ofd_geo::distance(previous.position, fix.position)
                .unwrap()
                .as_m();
            let mean = (previous.ground_speed.unwrap().as_mps()
                + fix.ground_speed.unwrap().as_mps())
                / 2.0;
            assert!((moved - mean).abs() < 4.0, "{second}: {moved} statt {mean}");
            previous = fix;
        }
        // Am Ende steht das Flugzeug nach 39 900 m auf der Linie.
        let fix = flight
            .fix_at(Duration::from_secs_f64(50.0 + total + 60.0))
            .unwrap();
        assert_eq!(fix.ground_speed, Some(Speed::ZERO));
        assert_eq!(fix.track, None);
        assert!((fix.gnss_altitude.unwrap().as_ft() - 300.0).abs() < 1e-9);
        let first = ofd_geo::distance(points[0], points[1]).unwrap().as_m();
        let on_second = ofd_geo::distance(points[1], fix.position).unwrap().as_m();
        assert!((first + on_second - 39_900.0).abs() < 0.01);
        assert!(flight.on_ground_at(Duration::from_secs(5000)));
    }

    /// SIM-002: Abschnitte, die nicht zur Linie passen, werden abgelehnt.
    #[test]
    fn sim_002_impossible_stages_are_rejected() {
        let points = vec![
            LatLon::new(52.2036, 13.1586).unwrap(),
            LatLon::new(52.2036, 13.1686).unwrap(),
        ];
        let ground = AltitudeAmsl::from_ft(100.0).unwrap();
        let build = |stages: &[Stage]| {
            SimulatedFlight::staged(points.clone(), ground, stages, Duration::ZERO)
        };
        // Länger als die Linie von rund 680 m.
        assert!(matches!(
            build(&[stage(900.0, 60.0, 100.0, true)]),
            Err(SimError::Stages(_))
        ));
        // Strecke im Stand.
        assert!(matches!(
            build(&[stage(100.0, 0.0, 100.0, true)]),
            Err(SimError::Stages(_))
        ));
        // Halt aus voller Fahrt.
        assert!(matches!(
            build(&[
                stage(100.0, 60.0, 100.0, true),
                Stage::Hold {
                    duration: Duration::from_secs(5)
                }
            ]),
            Err(SimError::Stages(_))
        ));
        assert!(matches!(
            SimulatedFlight::staged(points[..1].to_vec(), ground, &[], Duration::ZERO),
            Err(SimError::Geo(_))
        ));
    }

    /// SIM-002: Die Platzrunden in Schönhagen heben zweimal ab und setzen
    /// zweimal auf; beim Touch-and-go bleibt das Flugzeug schnell. Ein
    /// ganzer Flug über eine kurze Strecke fliegt niedriger als geplant,
    /// statt die Strecke zu überziehen.
    #[test]
    fn sim_002_pattern_and_short_flights() {
        let elevation = AltitudeAmsl::from_ft(131.0).unwrap();
        let flight = pattern_at_schoenhagen(elevation, Duration::ZERO).unwrap();
        let contacts = flight.ground_contacts();
        assert_eq!(
            contacts.iter().map(|(_, up)| *up).collect::<Vec<_>>(),
            [true, false, true, false]
        );
        let (touch, go) = (contacts[1].0, contacts[2].0);
        assert!(go - touch > Duration::from_secs(5));
        let mut second = touch;
        while second <= go {
            let fix = flight.fix_at(second).unwrap();
            assert!(fix.ground_speed.unwrap().as_kt() >= 40.0);
            let above = (fix.gnss_altitude.unwrap() - elevation).as_ft();
            assert!(above.abs() < 1e-6, "{above}");
            second += Duration::from_secs(1);
        }

        // 6 km: zu kurz für 5000 ft.
        let points = vec![
            LatLon::new(52.2036, 13.1586).unwrap(),
            LatLon::new(52.2036, 13.2466).unwrap(),
        ];
        let none = |_: LatLon| None;
        let short = whole_flight(
            points.clone(),
            &none,
            elevation,
            elevation,
            AltitudeAmsl::from_ft(5000.0).unwrap(),
            Speed::from_kt(100.0).unwrap(),
            Duration::ZERO,
        )
        .unwrap();
        let end = short.duration().unwrap().as_secs();
        let highest = (0..=end)
            .map(|second| {
                short
                    .fix_at(Duration::from_secs(second))
                    .unwrap()
                    .gnss_altitude
                    .unwrap()
                    .as_ft()
            })
            .fold(f64::MIN, f64::max);
        assert!(highest > 500.0 && highest < 2500.0, "{highest}");
        let last = short.fix_at(Duration::from_secs(end + 10)).unwrap();
        assert!(ofd_geo::distance(last.position, points[1]).unwrap().as_m() < 0.01);
        assert_eq!(last.gnss_altitude, Some(elevation));

        // 500 m reichen für Start und Landung nicht.
        let tiny = vec![points[0], LatLon::new(52.2036, 13.1660).unwrap()];
        assert!(matches!(
            whole_flight(
                tiny,
                &none,
                elevation,
                elevation,
                AltitudeAmsl::from_ft(2000.0).unwrap(),
                Speed::from_kt(100.0).unwrap(),
                Duration::ZERO,
            ),
            Err(SimError::Stages(_))
        ));
    }
}
