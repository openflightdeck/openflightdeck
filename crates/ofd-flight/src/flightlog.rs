//! Zeiten und Strecke eines Flugs aus den Ereignissen des Flugzustands
//! (PHASE-004, PHASE-009).
//!
//! - **Blockzeit:** vom Losrollen bis zum letzten Augenblick, in dem sich
//!   das Flugzeug bewegt hat. Ein Zwischenstopp zählt mit, sobald es danach
//!   weitergeht; der Stillstand am Ende zählt nicht.
//! - **Flugzeit:** die Summe der Zeiten zwischen Abheben und Aufsetzen. Ein
//!   Touch-and-go ist eine Landung und ein neues Abheben; die Sekunden am
//!   Boden dazwischen zählen nicht.
//! - **Strecke:** der Weg von Fix zu Fix, einmal über alles in Bewegung und
//!   einmal nur in der Luft.
//!
//! Das ist gerechnet aus dem, was der Empfänger liefert, und kein Ersatz
//! für die Uhr im Cockpit.

use std::collections::VecDeque;
use std::time::Duration;

use ofd_geo::LatLon;
use ofd_units::{Distance, Speed};

use crate::flightstate::{FlightEvent, MAX_BACKDATE, MotionSample, STANDSTILL_SPEED_KT};

/// So lange merkt sich das Protokoll den Weg, damit ein rückdatiertes
/// Abheben die Strecke seit seinem Zeitpunkt bekommt.
const TRAIL: Duration = Duration::from_secs(MAX_BACKDATE.as_secs() + 20);

/// Zeiten und Strecken eines Flugs zu einem Zeitpunkt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightTimes {
    /// Blockzeit: vom Losrollen bis zur letzten Bewegung.
    pub block_time: Duration,
    /// Flugzeit: Summe der Zeiten in der Luft.
    pub flight_time: Duration,
    /// Wie oft das Flugzeug abgehoben hat.
    pub takeoffs: u32,
    /// Wie oft es aufgesetzt hat; ein Touch-and-go zählt.
    pub landings: u32,
    /// Strecke in der Luft.
    pub flown: Distance,
    /// Strecke in Bewegung, am Boden und in der Luft.
    pub moved: Distance,
    /// Ob das Flugzeug gerade in der Luft ist.
    pub airborne: bool,
    /// Ob ein Abheben nicht gesehen wurde, etwa weil die App im Flug
    /// gestartet ist. Flugzeit und Strecke zählen dann erst ab der
    /// Erkennung und sind zu klein.
    pub takeoff_unseen: bool,
}

impl Default for FlightTimes {
    fn default() -> Self {
        Self {
            block_time: Duration::ZERO,
            flight_time: Duration::ZERO,
            takeoffs: 0,
            landings: 0,
            flown: Distance::ZERO,
            moved: Distance::ZERO,
            airborne: false,
            takeoff_unseen: false,
        }
    }
}

/// Führt Zeiten und Strecke eines Flugs.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlightLog {
    /// Was vor einem Neustart der App schon gezählt war.
    carried: FlightTimes,
    /// Ob beim ersten Fix nach einem Neustart im Flug weitergezählt wird.
    resume_airborne: bool,
    off_block: Option<Duration>,
    last_moving: Option<Duration>,
    airborne_since: Option<Duration>,
    closed_flight: Duration,
    takeoffs: u32,
    landings: u32,
    takeoff_unseen: bool,
    /// Weg in Bewegung seit Beginn der Beobachtung in Metern.
    moved_m: f64,
    /// Stand von `moved_m` beim Losrollen.
    moved_base_m: f64,
    /// Stand von `moved_m` beim letzten Abheben.
    flown_base_m: f64,
    /// Strecke der abgeschlossenen Flüge in Metern.
    flown_m: f64,
    last: Option<(Duration, LatLon)>,
    /// Zeit und Stand von `moved_m` der letzten Sekunden.
    trail: VecDeque<(Duration, f64)>,
}

impl FlightLog {
    /// Ein leeres Protokoll.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Setzt ein Protokoll nach einem Neustart der App fort. `carried` ist,
    /// was bis dahin gezählt war; war das Flugzeug in der Luft, zählt die
    /// Flugzeit ab dem ersten Fix weiter.
    #[must_use]
    pub fn resumed(carried: FlightTimes) -> Self {
        Self {
            resume_airborne: carried.airborne,
            carried: FlightTimes {
                airborne: false,
                ..carried
            },
            ..Self::default()
        }
    }

    /// Ob schon etwas gezählt wird: Das Flugzeug ist losgerollt, oder es
    /// gibt einen Stand von vor einem Neustart.
    #[must_use]
    pub fn is_started(&self) -> bool {
        self.off_block.is_some() || self.resume_airborne || self.carried != FlightTimes::default()
    }

    /// Nimmt einen Fix und die Ereignisse an, die der Flugzustand zu ihm
    /// gemeldet hat.
    pub fn record(&mut self, sample: &MotionSample, events: &[FlightEvent]) {
        let now = sample.time;
        if self.last.is_some_and(|(last, _)| now < last) {
            return;
        }
        if std::mem::take(&mut self.resume_airborne) {
            self.off_block = Some(now);
            self.airborne_since = Some(now);
            self.flown_base_m = self.moved_m;
        }
        let moving = self.airborne_since.is_some()
            || sample
                .ground_speed
                .map(Speed::as_kt)
                .is_some_and(|speed| speed >= STANDSTILL_SPEED_KT);
        if moving {
            if let Some((_, from)) = self.last {
                // Lässt sich der Weg nicht rechnen, fehlt dieses Stück.
                self.moved_m += ofd_geo::distance(from, sample.position)
                    .map_or(0.0, |distance| distance.as_m());
            }
            self.last_moving = Some(now);
        }
        self.last = Some((now, sample.position));
        self.trail.push_back((now, self.moved_m));
        while self
            .trail
            .front()
            .is_some_and(|(time, _)| now.saturating_sub(*time) > TRAIL)
        {
            self.trail.pop_front();
        }

        for event in events {
            match *event {
                FlightEvent::RollStarted { at } => {
                    if self.off_block.is_none() {
                        self.off_block = Some(at);
                        self.moved_base_m = self.moved_at(at);
                    }
                    self.last_moving = Some(now);
                }
                FlightEvent::Airborne { takeoff } => {
                    let since = takeoff.unwrap_or(now);
                    self.takeoffs += 1;
                    self.takeoff_unseen |= takeoff.is_none();
                    self.airborne_since = Some(since);
                    self.flown_base_m = self.moved_at(since);
                    if self.off_block.is_none() {
                        self.off_block = Some(since);
                        self.moved_base_m = self.flown_base_m;
                    }
                    self.last_moving = Some(now);
                }
                FlightEvent::Landed { at } => {
                    // Eine Landung ohne Flug in diesem Protokoll gehört zu
                    // einem Flug, der schon beendet wurde.
                    if let Some(since) = self.airborne_since.take() {
                        self.landings += 1;
                        self.closed_flight += at.saturating_sub(since);
                        self.flown_m += (self.moved_at(at) - self.flown_base_m).max(0.0);
                    }
                }
                FlightEvent::Stopped { .. } => {}
            }
        }
    }

    /// Stand von `moved_m` zum Zeitpunkt `time`, soweit der gemerkte Weg
    /// zurückreicht.
    fn moved_at(&self, time: Duration) -> f64 {
        self.trail
            .iter()
            .rev()
            .find(|(at, _)| *at <= time)
            .or_else(|| self.trail.front())
            .map_or(self.moved_m, |(_, moved)| *moved)
    }

    /// Zeiten und Strecken zum Zeitpunkt `now`. In der Luft läuft die Zeit
    /// bis `now` weiter, auch wenn gerade kein Fix kommt.
    #[must_use]
    pub fn times(&self, now: Duration) -> FlightTimes {
        let last = self.last.map_or(now, |(time, _)| time);
        let now = now.max(last);
        let airborne = self.airborne_since.is_some() || self.resume_airborne;
        let open_flight = self
            .airborne_since
            .map_or(Duration::ZERO, |since| now.saturating_sub(since));
        let block = self.off_block.map_or(Duration::ZERO, |start| {
            let end = if airborne {
                now
            } else {
                self.last_moving.unwrap_or(start)
            };
            end.saturating_sub(start)
        });
        let open_flown_m = if self.airborne_since.is_some() {
            (self.moved_m - self.flown_base_m).max(0.0)
        } else {
            0.0
        };
        let moved_m = if self.off_block.is_some() {
            (self.moved_m - self.moved_base_m).max(0.0)
        } else {
            0.0
        };
        // Die Werte sind endlich und nicht negativ; scheitert die Umrechnung
        // trotzdem, bleibt die Strecke von vor dem Neustart stehen.
        let add = |carried: Distance, meters: f64| {
            Distance::from_m(carried.as_m() + meters).unwrap_or(carried)
        };
        FlightTimes {
            block_time: self.carried.block_time + block,
            flight_time: self.carried.flight_time + self.closed_flight + open_flight,
            takeoffs: self.carried.takeoffs + self.takeoffs,
            landings: self.carried.landings + self.landings,
            flown: add(self.carried.flown, self.flown_m + open_flown_m),
            moved: add(self.carried.moved, moved_m),
            airborne,
            takeoff_unseen: self.carried.takeoff_unseen || self.takeoff_unseen,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};

    use super::{FlightLog, FlightTimes};
    use crate::flightstate::{FlightDetector, FlightEvent, MotionSample};

    fn at(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    /// Fährt und fliegt nach Osten und führt Detektor und Protokoll.
    struct Trip {
        detector: FlightDetector,
        log: FlightLog,
        second: f64,
        way_m: f64,
        events: Vec<FlightEvent>,
    }

    impl Trip {
        fn new(detector: FlightDetector, log: FlightLog) -> Self {
            Self {
                detector,
                log,
                second: 0.0,
                way_m: 0.0,
                events: Vec::new(),
            }
        }

        fn run(&mut self, seconds: u32, speed_kt: f64, height_m: f64) {
            for _ in 0..seconds {
                self.way_m += speed_kt * 1852.0 / 3600.0;
                let sample = MotionSample {
                    time: at(self.second),
                    position: ofd_geo::direct(
                        LatLon::new(52.2036, 13.1586).unwrap(),
                        TrueCourse::from_degrees(90.0).unwrap(),
                        Distance::from_m(self.way_m).unwrap(),
                    )
                    .unwrap(),
                    ground_speed: Some(Speed::from_kt(speed_kt).unwrap()),
                    altitude: Some(AltitudeAmsl::from_m(40.0 + height_m).unwrap()),
                    ground: Some(AltitudeAmsl::from_m(40.0).unwrap()),
                    horizontal_accuracy: Distance::from_m(5.0).unwrap(),
                };
                let events = self.detector.update(&sample);
                self.log.record(&sample, &events);
                self.events.extend(events);
                self.second += 1.0;
            }
        }

        fn times(&self) -> FlightTimes {
            self.log.times(at(self.second))
        }
    }

    /// PHASE-004: Block- und Flugzeit eines Flugs mit Touch-and-go und
    /// Zwischenstopp. Die Blockzeit läuft vom Losrollen bis zur letzten
    /// Bewegung, die Flugzeit ist die Summe der Zeiten in der Luft.
    #[test]
    fn phase_004_block_and_flight_time() {
        let mut trip = Trip::new(FlightDetector::new(), FlightLog::new());
        trip.run(30, 0.0, 0.0);
        assert!(!trip.log.is_started());
        assert_eq!(trip.times(), FlightTimes::default());

        // Rollen ab Sekunde 30, Startlauf ab 90, Abheben bei 110.
        trip.run(60, 12.0, 0.0);
        assert!(trip.log.is_started());
        trip.run(20, 50.0, 0.0);
        trip.run(300, 80.0, 300.0);
        let times = trip.times();
        assert!(times.airborne);
        assert_eq!((times.takeoffs, times.landings), (1, 0));
        // 300 s in der Luft; das Abheben ist auf den letzten Fix am Boden
        // datiert.
        assert!(
            (times.flight_time.as_secs_f64() - 301.0).abs() <= 2.0,
            "{times:?}"
        );
        assert!(
            (times.block_time.as_secs_f64() - 380.0).abs() <= 1.0,
            "{times:?}"
        );

        // Touch-and-go bei Sekunde 410: sechs Sekunden am Boden.
        trip.run(6, 55.0, 0.0);
        trip.run(200, 80.0, 300.0);
        let times = trip.times();
        assert_eq!((times.takeoffs, times.landings), (2, 1));
        assert!(
            (times.flight_time.as_secs_f64() - 500.0).abs() <= 6.0,
            "{times:?}"
        );

        // Landung bei 616, Ausrollen, fünf Minuten Zwischenstopp.
        trip.run(20, 30.0, 0.0);
        trip.run(40, 10.0, 0.0);
        let rolled_in = trip.second;
        trip.run(300, 0.0, 0.0);
        let stopped = trip.times();
        assert!(!stopped.airborne);
        assert_eq!((stopped.takeoffs, stopped.landings), (2, 2));
        // Der Stillstand zählt nicht zur Blockzeit, solange es nicht
        // weitergeht.
        assert!(
            (stopped.block_time.as_secs_f64() - (rolled_in - 30.0)).abs() <= 1.0,
            "{stopped:?}"
        );
        let flight_before = stopped.flight_time;

        // Es geht weiter: Der Zwischenstopp gehört jetzt zur Blockzeit.
        trip.run(30, 12.0, 0.0);
        trip.run(20, 50.0, 0.0);
        trip.run(100, 80.0, 300.0);
        trip.run(30, 20.0, 0.0);
        trip.run(60, 0.0, 0.0);
        let end = trip.times();
        assert_eq!((end.takeoffs, end.landings), (3, 3));
        assert!(
            (end.flight_time.as_secs_f64() - flight_before.as_secs_f64() - 100.0).abs() <= 6.0,
            "{end:?}"
        );
        assert!(
            (end.block_time.as_secs_f64() - (trip.second - 60.0 - 30.0)).abs() <= 2.0,
            "{end:?}"
        );
        assert!(!end.takeoff_unseen);
        // Ohne neuen Fix ändert sich am Boden nichts mehr.
        assert_eq!(trip.log.times(at(trip.second + 3600.0)), end);
    }

    /// PHASE-009: Die Strecke in der Luft ist der Weg zwischen Abheben und
    /// Aufsetzen, die Strecke in Bewegung der Weg seit dem Losrollen. Im
    /// Stand wächst nichts, auch wenn die Ortung wandert.
    #[test]
    fn phase_009_distance_flown_and_moved() {
        let mut trip = Trip::new(FlightDetector::new(), FlightLog::new());
        trip.run(30, 0.0, 0.0);
        let before = trip.way_m;
        trip.run(60, 12.0, 0.0);
        trip.run(20, 50.0, 0.0);
        let liftoff = trip.way_m;
        trip.run(600, 100.0, 500.0);
        let touchdown = trip.way_m;
        trip.run(30, 20.0, 0.0);
        trip.run(60, 0.0, 0.0);
        let times = trip.times();
        let flown = touchdown - liftoff;
        assert!((times.flown.as_m() - flown).abs() < 300.0, "{times:?}");
        assert!(
            (times.flown.as_m() - flown).abs() / flown < 0.01,
            "{times:?}"
        );
        let moved = trip.way_m - before;
        assert!((times.moved.as_m() - moved).abs() < 100.0, "{times:?}");

        // Wandert die Ortung im Stand, bleibt die Strecke stehen.
        let mut log = trip.log.clone();
        for second in 0..120 {
            let sample = MotionSample {
                time: at(trip.second + f64::from(second)),
                position: LatLon::new(52.2036 + f64::from(second % 7) * 1e-4, 13.3).unwrap(),
                ground_speed: Some(Speed::from_kt(0.5).unwrap()),
                altitude: None,
                ground: None,
                horizontal_accuracy: Distance::from_m(5.0).unwrap(),
            };
            log.record(&sample, &[]);
        }
        assert_eq!(log.times(at(trip.second + 120.0)).moved, times.moved);
    }

    /// PHASE-004: Nach einem Neustart der App im Flug zählt das Protokoll
    /// weiter, was bis dahin gezählt war.
    #[test]
    fn phase_004_resumed_log_keeps_counting() {
        let carried = FlightTimes {
            block_time: at(1800.0),
            flight_time: at(1500.0),
            takeoffs: 1,
            landings: 0,
            flown: Distance::from_nm(40.0).unwrap(),
            moved: Distance::from_nm(41.0).unwrap(),
            airborne: true,
            takeoff_unseen: false,
        };
        let log = FlightLog::resumed(carried);
        assert!(log.is_started());
        assert!(log.times(at(5.0)).airborne);
        let mut trip = Trip::new(FlightDetector::resumed_airborne(), log);
        trip.run(600, 100.0, 500.0);
        let flying = trip.times();
        assert!(flying.airborne);
        assert!((flying.flight_time.as_secs_f64() - 2100.0).abs() <= 1.0);
        assert!((flying.block_time.as_secs_f64() - 2400.0).abs() <= 1.0);
        trip.run(30, 40.0, 0.0);
        trip.run(60, 0.0, 0.0);
        let end = trip.times();
        assert_eq!((end.takeoffs, end.landings), (1, 1));
        assert!(!end.airborne);
        assert!(
            (end.flight_time.as_secs_f64() - 2100.0).abs() <= 3.0,
            "{end:?}"
        );
        let flown_nm = 40.0 + 600.0 * 100.0 / 3600.0;
        assert!((end.flown.as_nm() - flown_nm).abs() < 0.2, "{end:?}");
    }

    /// PHASE-004: Startet die App im Flug ohne Stand von vorher, zählt die
    /// Flugzeit ab der Erkennung, und das Protokoll sagt, dass das Abheben
    /// fehlt.
    #[test]
    fn phase_004_unseen_takeoff_is_marked() {
        let mut trip = Trip::new(FlightDetector::new(), FlightLog::new());
        trip.run(120, 100.0, 500.0);
        let times = trip.times();
        assert!(times.airborne);
        assert!(times.takeoff_unseen);
        assert_eq!(times.takeoffs, 1);
        assert!(times.flight_time <= at(120.0));
        assert!(times.flight_time >= at(110.0));
    }
}
