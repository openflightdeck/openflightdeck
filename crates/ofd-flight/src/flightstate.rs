//! Flugzustand aus der Folge der Positionen: Rollt das Flugzeug, ist es in
//! der Luft, steht es wieder (PHASE-002, PHASE-004).
//!
//! [`FlightDetector`] bekommt jeden Fix als [`MotionSample`] und meldet,
//! was sich dabei ändert, als [`FlightEvent`]. Er entscheidet nichts über
//! die Anzeige; was aus einem Ereignis folgt, bestimmt die aufrufende
//! Schicht.
//!
//! # Losrollen
//!
//! Das Flugzeug rollt, sobald es [`ROLL_HOLD`] lang schneller als
//! [`ROLL_SPEED_KT`] war und in dieser Zeit auch wirklich vom Fleck
//! gekommen ist. Gehen mit dem Gerät in der Hand bleibt darunter. Ein
//! Sprung der Ortung im Stand ergibt höchstens einen einzelnen schnellen
//! Fix oder eine Geschwindigkeit ohne Weg; beides zählt nicht. Fixe mit
//! einer Unsicherheit über [`MAX_ACCURACY_M`] übergeht der Detektor ganz.
//!
//! # Abheben und Aufsetzen
//!
//! Kennt der Fix die Höhe aus dem Satellitenempfänger und nennt der
//! Aufrufer die Geländehöhe am Ort, entscheidet die Höhe über Grund. Der
//! Empfänger und das Höhenmodell weichen voneinander ab; den Unterschied
//! misst der Detektor, solange das Flugzeug langsamer als
//! [`CALIBRATION_SPEED_KT`] und damit sicher am Boden ist, und zieht ihn ab.
//!
//! - **Abheben:** [`LIFTOFF_HOLD`] lang mindestens [`LIFTOFF_HEIGHT_M`] über
//!   Grund und schneller als [`MIN_FLYING_SPEED_KT`]. Als Zeitpunkt gilt der
//!   letzte Fix, der noch im Band [`GROUND_BAND_M`] über Grund lag.
//! - **Aufsetzen:** [`TOUCHDOWN_HOLD`] lang im Band [`GROUND_BAND_M`] über
//!   Grund und langsamer als [`MAX_TOUCHDOWN_SPEED_KT`]. Ein Touch-and-go
//!   ist damit eine Landung und ein neues Abheben.
//!
//! Ohne Höhe oder ohne Gelände bleibt nur die Geschwindigkeit: Abheben nach
//! [`FALLBACK_HOLD`] über [`FALLBACK_TAKEOFF_SPEED_KT`], Aufsetzen nach
//! [`FALLBACK_HOLD`] unter [`LANDED_SPEED_KT`]. Ein Touch-and-go ist so
//! nicht zu erkennen, und ein Auto auf der Landstraße gilt als Flugzeug.
//! Die zweite Regel gilt auch mit Höhe: Wer so langsam ist, fliegt nicht.
//!
//! Alle Schwellen sind Startwerte (Implementierungsplan, „Wechsel zwischen
//! den Bereichen“).
//!
//! # Langsame Flugzeuge (PHASE-011)
//!
//! Drei der Schwellen hängen an der Geschwindigkeit und passen nicht zu
//! jedem Flugzeug: Ein UL mit 35 kt Mindestgeschwindigkeit fliegt bei
//! kräftigem Gegenwind mit weniger als 25 kt über Grund und gälte nach
//! [`LANDED_SPEED_KT`] als gelandet. Nennt das Flugzeugprofil die
//! Mindestgeschwindigkeit, setzt [`FlightThresholds::for_stall_speed`] diese
//! Schwellen tiefer, nie höher als die Startwerte.

use std::time::Duration;

use ofd_geo::LatLon;
use ofd_units::{AltitudeAmsl, Distance, Speed};

/// Schneller als so viele Knoten rollt ein Flugzeug; ein Mensch geht nicht
/// so schnell.
pub const ROLL_SPEED_KT: f64 = 10.0;
/// So lange muss das Flugzeug schneller als [`ROLL_SPEED_KT`] sein.
pub const ROLL_HOLD: Duration = Duration::from_secs(5);
/// Welchen Teil des Wegs, der zu [`ROLL_SPEED_KT`] gehört, das Flugzeug in
/// der Luftlinie mindestens zurückgelegt haben muss.
pub const ROLL_MIN_PROGRESS: f64 = 0.5;
/// Fixe mit einer größeren waagerechten Unsicherheit in Metern übergeht
/// der Detektor.
pub const MAX_ACCURACY_M: f64 = 100.0;
/// Liegen zwei Fixe weiter auseinander, beginnt jede laufende Beobachtung
/// von vorn.
pub const MAX_SAMPLE_GAP: Duration = Duration::from_secs(3);
/// Langsamer als so viele Knoten steht das Flugzeug.
pub const STANDSTILL_SPEED_KT: f64 = 5.0;
/// Nach so langem Stillstand gilt das Rollen als beendet; das nächste
/// Losrollen ist ein neues.
pub const STANDSTILL_REARM: Duration = Duration::from_secs(10);
/// Kommt nach einer Lücke der nächste Fix von einem Ort, der höchstens so
/// viele Meter entfernt liegt, hat das Flugzeug in der Lücke gestanden.
/// Empfänger liefern im Stand oft seltener.
pub const SAME_PLACE_M: f64 = 50.0;

/// Ab dieser Höhe über Grund in Metern (rund 100 ft) ist das Flugzeug in
/// der Luft.
pub const LIFTOFF_HEIGHT_M: f64 = 30.0;
/// Bis zu dieser Höhe über Grund in Metern gilt das Flugzeug als am Boden.
/// Darunter liegt, was Empfänger und Höhenmodell an Abweichung übrig
/// lassen.
pub const GROUND_BAND_M: f64 = 8.0;
/// So lange muss die Höhe für ein Abheben über [`LIFTOFF_HEIGHT_M`] liegen.
pub const LIFTOFF_HOLD: Duration = Duration::from_secs(3);
/// So lange muss die Höhe für ein Aufsetzen im Band [`GROUND_BAND_M`]
/// liegen.
pub const TOUCHDOWN_HOLD: Duration = Duration::from_secs(2);
/// Langsamer als so viele Knoten über Grund hebt nichts ab.
pub const MIN_FLYING_SPEED_KT: f64 = 25.0;
/// Schneller als so viele Knoten über Grund setzt kein Flugzeug im Umfang
/// des MVP auf; ein tiefer Überflug mit Reisegeschwindigkeit ist keine
/// Landung.
pub const MAX_TOUCHDOWN_SPEED_KT: f64 = 90.0;
/// Ohne Höhe über Grund: Schneller als so viele Knoten gilt als Flug.
pub const FALLBACK_TAKEOFF_SPEED_KT: f64 = 40.0;
/// So lange muss die Geschwindigkeit für die Regeln ohne Höhe anliegen.
pub const FALLBACK_HOLD: Duration = Duration::from_secs(5);
/// Langsamer als so viele Knoten über Grund fliegt nichts.
pub const LANDED_SPEED_KT: f64 = 25.0;
/// Langsamer als so viele Knoten ist das Flugzeug sicher am Boden; nur dann
/// wird der Unterschied zwischen Empfänger und Höhenmodell gemessen.
pub const CALIBRATION_SPEED_KT: f64 = 15.0;
/// Zeit, über die dieser Unterschied geglättet wird.
pub const CALIBRATION_TIME: Duration = Duration::from_secs(10);
/// Um so viele Meter liegen die Schwellen höher, solange der Unterschied
/// noch nie gemessen wurde, etwa nach einem Start der App im Flug.
pub const UNCALIBRATED_EXTRA_M: f64 = 30.0;
/// Weiter als so lange vor seiner Erkennung wird ein Abheben nie datiert.
pub const MAX_BACKDATE: Duration = Duration::from_secs(20);

/// Welchen Teil der Mindestgeschwindigkeit ein Flugzeug über Grund noch
/// haben kann, wenn es fliegt: Bei Gegenwind von 30 % der
/// Mindestgeschwindigkeit bleiben 70 %.
pub const STALL_SPEED_SHARE_IN_FLIGHT: f64 = 0.7;
/// Ohne Höhe über Grund gilt als Flug, was schneller ist als die
/// Mindestgeschwindigkeit mal diesem Wert.
pub const STALL_SPEED_SHARE_FOR_TAKEOFF: f64 = 1.1;

/// Die Schwellen, die vom Flugzeug abhängen (PHASE-011).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightThresholds {
    /// Langsamer als so viele Knoten über Grund hebt nichts ab.
    pub min_flying_speed_kt: f64,
    /// Langsamer als so viele Knoten über Grund fliegt nichts.
    pub landed_speed_kt: f64,
    /// Ohne Höhe über Grund: Schneller als so viele Knoten gilt als Flug.
    pub fallback_takeoff_speed_kt: f64,
}

impl FlightThresholds {
    /// Die Startwerte, für ein Flugzeug ohne Angabe.
    pub const DEFAULT: Self = Self {
        min_flying_speed_kt: MIN_FLYING_SPEED_KT,
        landed_speed_kt: LANDED_SPEED_KT,
        fallback_takeoff_speed_kt: FALLBACK_TAKEOFF_SPEED_KT,
    };

    /// Die Schwellen für ein Flugzeug mit der Mindestgeschwindigkeit
    /// `stall` (VS0). Sie liegen nie über den Startwerten und nie unter
    /// [`CALIBRATION_SPEED_KT`]: Wer so langsam ist, steht oder rollt.
    #[must_use]
    pub fn for_stall_speed(stall: Option<Speed>) -> Self {
        let Some(stall) = stall else {
            return Self::DEFAULT;
        };
        let in_flight = (stall.as_kt() * STALL_SPEED_SHARE_IN_FLIGHT).max(CALIBRATION_SPEED_KT);
        Self {
            min_flying_speed_kt: in_flight.min(MIN_FLYING_SPEED_KT),
            landed_speed_kt: in_flight.min(LANDED_SPEED_KT),
            fallback_takeoff_speed_kt: (stall.as_kt() * STALL_SPEED_SHARE_FOR_TAKEOFF)
                .max(in_flight)
                .min(FALLBACK_TAKEOFF_SPEED_KT),
        }
    }
}

impl Default for FlightThresholds {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Was der Detektor je Fix erfährt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MotionSample {
    /// Zeitpunkt des Fixes auf der monotonen Uhr der App.
    pub time: Duration,
    /// Ort.
    pub position: LatLon,
    /// Geschwindigkeit über Grund, wenn der Empfänger sie nennt.
    pub ground_speed: Option<Speed>,
    /// Höhe über dem Meer aus dem Satellitenempfänger.
    pub altitude: Option<AltitudeAmsl>,
    /// Geländehöhe am Ort, wenn ein Höhenmodell geladen ist und den Ort
    /// abdeckt.
    pub ground: Option<AltitudeAmsl>,
    /// Waagerechte Unsicherheit laut Empfänger.
    pub horizontal_accuracy: Distance,
}

/// Was sich mit einem Fix geändert hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FlightEvent {
    /// Das Flugzeug rollt los.
    RollStarted {
        /// Seit wann es schneller als [`ROLL_SPEED_KT`] ist.
        at: Duration,
    },
    /// Das Flugzeug steht nach dem Rollen oder nach einem Flug wieder.
    Stopped {
        /// Seit wann es steht.
        at: Duration,
    },
    /// Das Flugzeug ist in der Luft.
    Airborne {
        /// Zeitpunkt des Abhebens. `None`, wenn der Detektor das Abheben
        /// nicht gesehen hat, etwa weil die App im Flug gestartet wurde.
        takeoff: Option<Duration>,
    },
    /// Das Flugzeug hat aufgesetzt.
    Landed {
        /// Zeitpunkt des Aufsetzens.
        at: Duration,
    },
}

/// Beginn einer Folge von Fixen, die alle dieselbe Bedingung erfüllen.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    since: Duration,
    start: LatLon,
}

/// Erkennt Rollen, Abheben, Aufsetzen und Stillstand.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlightDetector {
    last_time: Option<Duration>,
    last_position: Option<LatLon>,
    /// Ob das Flugzeug seit dem letzten Stillstand rollt oder fliegt.
    moving: bool,
    airborne: bool,
    /// Schnelle Fixe in Folge, für das Losrollen.
    fast: Option<Run>,
    /// Seit wann das Flugzeug langsamer als [`STANDSTILL_SPEED_KT`] ist.
    standing_since: Option<Duration>,
    /// Gemessener Unterschied zwischen Empfängerhöhe und Geländehöhe am
    /// Boden in Metern.
    bias_m: Option<f64>,
    /// Letzter Fix am Boden im Band [`GROUND_BAND_M`].
    last_low: Option<Duration>,
    /// Seit wann die Höhe über [`LIFTOFF_HEIGHT_M`] liegt.
    high_since: Option<Duration>,
    /// Seit wann die Höhe im Flug im Band [`GROUND_BAND_M`] liegt.
    low_since: Option<Duration>,
    /// Seit wann die Geschwindigkeit über [`FALLBACK_TAKEOFF_SPEED_KT`]
    /// liegt, ohne dass eine Höhe über Grund vorliegt.
    quick_since: Option<Duration>,
    /// Seit wann die Geschwindigkeit im Flug unter [`LANDED_SPEED_KT`]
    /// liegt.
    slow_since: Option<Duration>,
    /// Die Schwellen, die vom Flugzeug abhängen.
    thresholds: FlightThresholds,
}

impl FlightDetector {
    /// Ein Detektor für ein Flugzeug, das am Boden steht.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Ein Detektor für ein Flugzeug, das beim letzten Lauf der App in der
    /// Luft war. Er meldet erst wieder etwas, wenn die Fixe ein Aufsetzen
    /// zeigen.
    #[must_use]
    pub fn resumed_airborne() -> Self {
        Self {
            moving: true,
            airborne: true,
            ..Self::default()
        }
    }

    /// Setzt die Schwellen, die vom Flugzeug abhängen. Was der Detektor
    /// schon erkannt hat, bleibt.
    pub fn set_thresholds(&mut self, thresholds: FlightThresholds) {
        self.thresholds = thresholds;
    }

    /// Die Schwellen, mit denen der Detektor arbeitet.
    #[must_use]
    pub fn thresholds(&self) -> FlightThresholds {
        self.thresholds
    }

    /// Ob das Flugzeug in der Luft ist.
    #[must_use]
    pub fn is_airborne(&self) -> bool {
        self.airborne
    }

    /// Ob das Flugzeug rollt oder fliegt. Gilt weiter, wenn die Position
    /// verloren geht: Ohne Fix weiß niemand, dass es steht.
    #[must_use]
    pub fn is_moving(&self) -> bool {
        self.moving || self.airborne
    }

    /// Wie lange das Flugzeug nach den Fixen schon steht. Gezählt wird bis
    /// zum letzten Fix: Ohne Fix ist kein Stillstand belegt.
    #[must_use]
    pub fn standing_for(&self) -> Option<Duration> {
        let since = self.standing_since?;
        Some(self.last_time?.saturating_sub(since))
    }

    /// Nimmt einen Fix an und meldet, was sich geändert hat, in der
    /// Reihenfolge des Geschehens. Ein Fix, der älter ist als der letzte
    /// oder ungenauer als [`MAX_ACCURACY_M`], wird übergangen.
    pub fn update(&mut self, sample: &MotionSample) -> Vec<FlightEvent> {
        let now = sample.time;
        let mut events = Vec::new();
        if sample.horizontal_accuracy.as_m() > MAX_ACCURACY_M {
            return events;
        }
        if let Some(last) = self.last_time {
            if now < last {
                return events;
            }
            if now - last > MAX_SAMPLE_GAP {
                // Was vor der Lücke begann, ist nicht durchgehend belegt.
                self.fast = None;
                self.high_since = None;
                self.low_since = None;
                self.quick_since = None;
                self.slow_since = None;
                // Der Stillstand gilt über die Lücke weiter, wenn das
                // Flugzeug danach am selben Ort steht.
                let same_place = self.last_position.is_some_and(|before| {
                    ofd_geo::distance(before, sample.position)
                        .is_ok_and(|apart| apart.as_m() <= SAME_PLACE_M)
                });
                if !same_place {
                    self.standing_since = None;
                }
            }
        }
        self.last_position = Some(sample.position);
        let elapsed = self
            .last_time
            .map_or(Duration::ZERO, |last| now.saturating_sub(last));
        self.last_time = Some(now);

        let speed_kt = sample.ground_speed.map(Speed::as_kt);
        self.watch_roll(sample, speed_kt, &mut events);
        self.watch_flight(sample, speed_kt, elapsed, &mut events);
        self.watch_standstill(now, speed_kt, &mut events);
        events
    }

    /// Losrollen: schnell genug, lange genug, und dabei vom Fleck gekommen.
    fn watch_roll(
        &mut self,
        sample: &MotionSample,
        speed_kt: Option<f64>,
        events: &mut Vec<FlightEvent>,
    ) {
        if !speed_kt.is_some_and(|speed| speed > ROLL_SPEED_KT) {
            self.fast = None;
            return;
        }
        let run = *self.fast.get_or_insert(Run {
            since: sample.time,
            start: sample.position,
        });
        if self.moving {
            return;
        }
        let lasted = sample.time.saturating_sub(run.since);
        if lasted < ROLL_HOLD {
            return;
        }
        let needed_m = ROLL_SPEED_KT * 1852.0 / 3600.0 * lasted.as_secs_f64() * ROLL_MIN_PROGRESS;
        // Lässt sich der Weg nicht rechnen, gilt er als nicht belegt.
        let moved_m =
            ofd_geo::distance(run.start, sample.position).map_or(0.0, |distance| distance.as_m());
        if moved_m >= needed_m {
            self.moving = true;
            events.push(FlightEvent::RollStarted { at: run.since });
        }
    }

    /// Abheben und Aufsetzen.
    fn watch_flight(
        &mut self,
        sample: &MotionSample,
        speed_kt: Option<f64>,
        elapsed: Duration,
        events: &mut Vec<FlightEvent>,
    ) {
        let now = sample.time;
        let raw_m = match (sample.altitude, sample.ground) {
            (Some(altitude), Some(ground)) => Some((altitude - ground).as_m()),
            _ => None,
        };

        if !self.airborne
            && let (Some(raw), Some(speed)) = (raw_m, speed_kt)
            && speed < CALIBRATION_SPEED_KT
        {
            // Sicher am Boden: Was jetzt an Höhe über Grund übrig bleibt,
            // ist der Unterschied zwischen Empfänger und Höhenmodell.
            let weight = (elapsed.as_secs_f64() / CALIBRATION_TIME.as_secs_f64()).clamp(0.0, 1.0);
            self.bias_m = Some(match self.bias_m {
                Some(bias) => bias + (raw - bias) * weight,
                None => raw,
            });
        }
        let extra = if self.bias_m.is_some() {
            0.0
        } else {
            UNCALIBRATED_EXTRA_M
        };
        let height_m = raw_m.map(|raw| raw - self.bias_m.unwrap_or(0.0));

        if self.airborne {
            self.high_since = None;
            self.quick_since = None;
            // Aufsetzen nach der Höhe.
            let low = height_m.is_some_and(|height| height < GROUND_BAND_M)
                && speed_kt.is_none_or(|speed| speed < MAX_TOUCHDOWN_SPEED_KT);
            let touched = hold(&mut self.low_since, low, now, TOUCHDOWN_HOLD);
            // Aufsetzen nach der Geschwindigkeit: Wer so langsam ist, fliegt
            // nicht.
            let slow = speed_kt.is_some_and(|speed| speed < self.thresholds.landed_speed_kt);
            let slowed = hold(&mut self.slow_since, slow, now, FALLBACK_HOLD);
            if let Some(at) = touched.or(slowed) {
                self.airborne = false;
                self.low_since = None;
                self.slow_since = None;
                self.last_low = Some(now);
                events.push(FlightEvent::Landed { at });
            }
            return;
        }

        self.low_since = None;
        self.slow_since = None;
        let flying_speed =
            speed_kt.is_some_and(|speed| speed >= self.thresholds.min_flying_speed_kt);
        match height_m {
            Some(height) => {
                self.quick_since = None;
                if height < GROUND_BAND_M + extra {
                    self.last_low = Some(now);
                }
                let high = height >= LIFTOFF_HEIGHT_M + extra && flying_speed;
                if let Some(since) = hold(&mut self.high_since, high, now, LIFTOFF_HOLD) {
                    let earliest = since.saturating_sub(MAX_BACKDATE);
                    // Hat der Detektor das Flugzeug nie am Boden gesehen,
                    // bleibt der Zeitpunkt offen.
                    let takeoff = self.last_low.map(|low| low.max(earliest));
                    self.lift_off(now, takeoff, events);
                }
            }
            None => {
                self.high_since = None;
                let quick = speed_kt
                    .is_some_and(|speed| speed >= self.thresholds.fallback_takeoff_speed_kt);
                if let Some(since) = hold(&mut self.quick_since, quick, now, FALLBACK_HOLD) {
                    self.lift_off(now, Some(since), events);
                }
            }
        }
    }

    fn lift_off(
        &mut self,
        now: Duration,
        takeoff: Option<Duration>,
        events: &mut Vec<FlightEvent>,
    ) {
        self.airborne = true;
        self.high_since = None;
        self.quick_since = None;
        if !self.moving {
            // In der Luft, bevor das Rollen erkannt war: Wer fliegt, bewegt
            // sich. So hat der Aufrufer ein Ereignis für „in Bewegung“.
            self.moving = true;
            let at = self.fast.map_or(now, |run| run.since);
            events.push(FlightEvent::RollStarted {
                at: takeoff.map_or(at, |takeoff| takeoff.min(at)),
            });
        }
        events.push(FlightEvent::Airborne { takeoff });
    }

    /// Stillstand: langsam, und das lange genug, damit das nächste
    /// Losrollen ein neues ist.
    fn watch_standstill(
        &mut self,
        now: Duration,
        speed_kt: Option<f64>,
        events: &mut Vec<FlightEvent>,
    ) {
        match speed_kt {
            Some(speed) if speed < STANDSTILL_SPEED_KT && !self.airborne => {
                let since = *self.standing_since.get_or_insert(now);
                if self.moving && now.saturating_sub(since) >= STANDSTILL_REARM {
                    self.moving = false;
                    events.push(FlightEvent::Stopped { at: since });
                }
            }
            // Ohne Geschwindigkeit ist nichts belegt: Der Stand bleibt.
            None => {}
            Some(_) => self.standing_since = None,
        }
    }
}

/// Führt eine Folge: Gilt `holds`, läuft sie seit `since`, sonst endet sie.
/// Liefert ihren Beginn, sobald sie `needed` lang läuft.
fn hold(
    since: &mut Option<Duration>,
    holds: bool,
    now: Duration,
    needed: Duration,
) -> Option<Duration> {
    if !holds {
        *since = None;
        return None;
    }
    let start = *since.get_or_insert(now);
    (now.saturating_sub(start) >= needed).then_some(start)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};

    use super::{FlightDetector, FlightEvent, FlightThresholds, MotionSample};

    const FIELD_M: f64 = 40.0;

    fn at(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    fn start() -> LatLon {
        LatLon::new(52.2036, 13.1586).unwrap()
    }

    /// Ein Ort `meters` östlich des Starts.
    fn east(meters: f64) -> LatLon {
        ofd_geo::direct(
            start(),
            TrueCourse::from_degrees(90.0).unwrap(),
            Distance::from_m(meters).unwrap(),
        )
        .unwrap()
    }

    fn sample(seconds: f64, east_m: f64, speed_kt: f64, height_m: Option<f64>) -> MotionSample {
        MotionSample {
            time: at(seconds),
            position: east(east_m),
            ground_speed: Some(Speed::from_kt(speed_kt).unwrap()),
            altitude: height_m.map(|height| AltitudeAmsl::from_m(FIELD_M + height).unwrap()),
            ground: height_m.map(|_| AltitudeAmsl::from_m(FIELD_M).unwrap()),
            horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        }
    }

    /// Fährt mit `speed_kt` von Sekunde `from` bis `to` nach Osten und
    /// sammelt die Ereignisse.
    fn drive(
        detector: &mut FlightDetector,
        from: u32,
        to: u32,
        speed_kt: f64,
        height_m: Option<f64>,
        way_m: &mut f64,
    ) -> Vec<FlightEvent> {
        let mut events = Vec::new();
        for second in from..=to {
            *way_m += speed_kt * 1852.0 / 3600.0;
            events.extend(detector.update(&sample(f64::from(second), *way_m, speed_kt, height_m)));
        }
        events
    }

    /// PHASE-002: Schneller als 10 kt für 5 s ist Losrollen; gemeldet wird
    /// es einmal, mit dem Beginn der Bewegung.
    #[test]
    fn phase_002_rolling_is_detected_after_five_seconds() {
        let mut detector = FlightDetector::new();
        let mut way = 0.0;
        assert!(drive(&mut detector, 0, 20, 0.0, Some(0.0), &mut way).is_empty());
        assert!(!detector.is_moving());
        // Vier Sekunden reichen nicht.
        assert!(drive(&mut detector, 21, 25, 12.0, Some(0.0), &mut way).is_empty());
        assert_eq!(
            drive(&mut detector, 26, 26, 12.0, Some(0.0), &mut way),
            vec![FlightEvent::RollStarted { at: at(21.0) }]
        );
        assert!(detector.is_moving());
        assert!(!detector.is_airborne());
        // Weiterrollen meldet nichts mehr.
        assert!(drive(&mut detector, 27, 90, 15.0, Some(0.0), &mut way).is_empty());
    }

    /// PHASE-002: Genau 10 kt und alles darunter ist kein Rollen, auch
    /// nicht über Minuten: So schnell geht und läuft niemand mit dem Gerät.
    #[test]
    fn phase_002_walking_and_running_are_not_rolling() {
        for speed in [2.5, 4.0, 7.5, 10.0] {
            let mut detector = FlightDetector::new();
            let mut way = 0.0;
            assert!(
                drive(&mut detector, 0, 600, speed, Some(0.0), &mut way).is_empty(),
                "{speed} kt"
            );
            assert!(!detector.is_moving(), "{speed} kt");
        }
    }

    /// PHASE-002: Sprünge der Ortung im Stand lösen nichts aus: ein
    /// einzelner schneller Fix, eine Geschwindigkeit ohne Weg, ein Sprung
    /// ohne Geschwindigkeit, ein ungenauer Fix.
    #[test]
    fn phase_002_position_jumps_are_not_rolling() {
        // Jeder zehnte Fix springt 300 m weit und nennt 60 kt.
        let mut detector = FlightDetector::new();
        for second in 0..600 {
            let jump = second % 10 == 0;
            let fix = sample(
                f64::from(second),
                if jump { 300.0 } else { 0.0 },
                if jump { 60.0 } else { 0.0 },
                Some(0.0),
            );
            assert!(detector.update(&fix).is_empty(), "{second}");
        }
        assert!(!detector.is_moving());

        // Der Empfänger nennt eine Minute lang 20 kt, der Ort wandert aber
        // nur um wenige Meter.
        let mut detector = FlightDetector::new();
        for second in 0..60 {
            let wander = f64::from(second % 5) * 2.0;
            let fix = sample(f64::from(second), wander, 20.0, Some(0.0));
            assert!(detector.update(&fix).is_empty(), "{second}");
        }
        assert!(!detector.is_moving());

        // Sprünge ohne Geschwindigkeit, wie die Ortung über WLAN sie
        // liefert.
        let mut detector = FlightDetector::new();
        for second in 0..60 {
            let mut fix = sample(
                f64::from(second) * 15.0,
                f64::from(second) * 400.0,
                0.0,
                None,
            );
            fix.ground_speed = None;
            assert!(detector.update(&fix).is_empty(), "{second}");
        }
        assert!(!detector.is_moving());

        // Schnell und mit Weg, aber mit 500 m Unsicherheit.
        let mut detector = FlightDetector::new();
        let mut way = 0.0;
        for second in 0..60 {
            way += 20.0;
            let mut fix = sample(f64::from(second), way, 40.0, None);
            fix.horizontal_accuracy = Distance::from_m(500.0).unwrap();
            assert!(detector.update(&fix).is_empty(), "{second}");
        }
        assert!(!detector.is_moving());
    }

    /// PHASE-002: Nach 10 s Stillstand ist das nächste Losrollen ein neues;
    /// ein kurzer Halt ist keiner.
    #[test]
    fn phase_002_rolling_again_after_a_stop() {
        let mut detector = FlightDetector::new();
        let mut way = 0.0;
        drive(&mut detector, 0, 10, 0.0, Some(0.0), &mut way);
        let events = drive(&mut detector, 11, 40, 15.0, Some(0.0), &mut way);
        assert_eq!(events, vec![FlightEvent::RollStarted { at: at(11.0) }]);
        // Fünf Sekunden Halt am Rollhalt: weiter „in Bewegung“.
        assert!(drive(&mut detector, 41, 45, 0.0, Some(0.0), &mut way).is_empty());
        assert!(drive(&mut detector, 46, 60, 15.0, Some(0.0), &mut way).is_empty());
        // Zwei Minuten Halt.
        let events = drive(&mut detector, 61, 180, 0.0, Some(0.0), &mut way);
        assert_eq!(events, vec![FlightEvent::Stopped { at: at(61.0) }]);
        assert!(!detector.is_moving());
        assert_eq!(detector.standing_for(), Some(at(119.0)));
        let events = drive(&mut detector, 181, 200, 15.0, Some(0.0), &mut way);
        assert_eq!(events, vec![FlightEvent::RollStarted { at: at(181.0) }]);
        assert_eq!(detector.standing_for(), None);
    }

    /// Schreibt einen Flug Sekunde für Sekunde nach Osten und sammelt die
    /// Ereignisse. `bias_m` ist der Unterschied zwischen Empfänger und
    /// Höhenmodell, `noise_m` das Rauschen der Höhe.
    struct Script {
        detector: FlightDetector,
        events: Vec<FlightEvent>,
        way_m: f64,
        second: f64,
        bias_m: f64,
        noise_m: f64,
        seed: u32,
    }

    impl Script {
        fn new(bias_m: f64, noise_m: f64) -> Self {
            Self {
                detector: FlightDetector::new(),
                events: Vec::new(),
                way_m: 0.0,
                second: 0.0,
                bias_m,
                noise_m,
                seed: 12345,
            }
        }

        /// Rauschen, das sich wiederholen lässt.
        fn noise(&mut self) -> f64 {
            self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (f64::from((self.seed >> 16) & 0x7fff) / 32767.0 - 0.5) * 2.0 * self.noise_m
        }

        fn step(&mut self, speed_kt: f64, height_m: f64) {
            self.way_m += speed_kt * 1852.0 / 3600.0;
            let shown = height_m + self.bias_m + self.noise();
            let fix = sample(self.second, self.way_m, speed_kt, Some(shown));
            self.events.extend(self.detector.update(&fix));
            self.second += 1.0;
        }

        fn hold(&mut self, seconds: u32, speed_kt: f64, height_m: f64) {
            for _ in 0..seconds {
                self.step(speed_kt, height_m);
            }
        }

        /// Steigt oder sinkt mit `rate_mps` bis `to_m` über Grund.
        fn change_height(&mut self, from_m: f64, to_m: f64, rate_mps: f64, speed_kt: f64) {
            let mut height = from_m;
            while (to_m - height).abs() > 1e-9 {
                height = if to_m > height {
                    (height + rate_mps).min(to_m)
                } else {
                    (height - rate_mps).max(to_m)
                };
                self.step(speed_kt, height);
            }
        }
    }

    /// Ein Flug mit Höhe über Grund: Stand, Rollen, Startlauf, Steigflug
    /// mit 3,5 m/s, Reiseflug, Sinkflug mit 2,5 m/s, Ausrollen. Liefert die
    /// Ereignisse und die wahren Zeiten von Abheben und Aufsetzen.
    fn flight(bias_m: f64, noise_m: f64) -> (Vec<FlightEvent>, f64, f64) {
        let mut script = Script::new(bias_m, noise_m);
        script.hold(30, 0.0, 0.0);
        script.hold(60, 12.0, 0.0);
        // Startlauf: in 20 s auf 60 kt.
        for tick in 0..20 {
            script.step(12.0 + 2.4 * f64::from(tick), 0.0);
        }
        let liftoff = script.second;
        script.change_height(0.0, 600.0, 3.5, 75.0);
        script.hold(300, 100.0, 600.0);
        script.change_height(600.0, 0.0, 2.5, 70.0);
        let touchdown = script.second;
        // Ausrollen: in 20 s auf 10 kt, dann zum Abstellplatz und stehen.
        for tick in 0..20 {
            script.step(55.0 - 2.25 * f64::from(tick), 0.0);
        }
        script.hold(60, 10.0, 0.0);
        script.hold(150, 0.0, 0.0);
        (script.events, liftoff, touchdown)
    }

    fn seconds(time: Duration) -> f64 {
        time.as_secs_f64()
    }

    /// PHASE-004: Abheben und Aufsetzen auf 10 s genau, auch wenn der
    /// Empfänger 25 m neben dem Höhenmodell liegt und die Höhe rauscht.
    #[test]
    fn phase_004_takeoff_and_landing_within_ten_seconds() {
        for (bias, noise) in [
            (0.0, 0.0),
            (25.0, 0.0),
            (-25.0, 0.0),
            (12.0, 4.0),
            (-8.0, 4.0),
        ] {
            let (events, liftoff, touchdown) = flight(bias, noise);
            let label = format!("Unterschied {bias} m, Rauschen {noise} m: {events:?}");
            assert_eq!(events.len(), 4, "{label}");
            assert_eq!(
                events[0],
                FlightEvent::RollStarted { at: at(30.0) },
                "{label}"
            );
            let FlightEvent::Airborne {
                takeoff: Some(takeoff),
            } = events[1]
            else {
                panic!("{label}");
            };
            assert!((seconds(takeoff) - liftoff).abs() <= 10.0, "{label}");
            let FlightEvent::Landed { at: landed } = events[2] else {
                panic!("{label}");
            };
            assert!((seconds(landed) - touchdown).abs() <= 10.0, "{label}");
            assert!(matches!(events[3], FlightEvent::Stopped { .. }), "{label}");
        }
    }

    /// PHASE-004: Ein Touch-and-go ist eine Landung und ein neues Abheben;
    /// das Flugzeug wird dabei nie langsamer als 45 kt.
    #[test]
    fn phase_004_touch_and_go_is_a_landing() {
        let mut script = Script::new(0.0, 0.0);
        script.hold(20, 0.0, 0.0);
        for tick in 0..20 {
            script.step(3.0 * f64::from(tick), 0.0);
        }
        script.change_height(0.0, 300.0, 3.5, 70.0);
        script.change_height(300.0, 0.0, 2.5, 65.0);
        let touchdown = script.second;
        // Sechs Sekunden am Boden, nie unter 45 kt.
        for speed in [55.0, 50.0, 45.0, 48.0, 54.0, 60.0] {
            script.step(speed, 0.0);
        }
        let second_liftoff = script.second;
        script.change_height(0.0, 300.0, 3.5, 70.0);
        let detector = &script.detector;
        let events = &script.events;
        let landed: Vec<f64> = events
            .iter()
            .filter_map(|event| match event {
                FlightEvent::Landed { at } => Some(seconds(*at)),
                _ => None,
            })
            .collect();
        let airborne: Vec<f64> = events
            .iter()
            .filter_map(|event| match event {
                FlightEvent::Airborne { takeoff } => Some(seconds(takeoff.unwrap())),
                _ => None,
            })
            .collect();
        assert_eq!(landed.len(), 1, "{events:?}");
        assert!((landed[0] - touchdown).abs() <= 10.0, "{events:?}");
        assert_eq!(airborne.len(), 2, "{events:?}");
        assert!((airborne[1] - second_liftoff).abs() <= 10.0, "{events:?}");
        assert!(detector.is_airborne());
        // Dazwischen stand das Flugzeug nie.
        assert!(
            !events
                .iter()
                .any(|event| matches!(event, FlightEvent::Stopped { .. }))
        );
    }

    /// PHASE-004: Ein tiefer Überflug mit Reisegeschwindigkeit und ein
    /// Flug dicht über einem Wald, den das Höhenmodell als Grund führt,
    /// sind keine Landung.
    #[test]
    fn phase_004_fast_low_pass_is_not_a_landing() {
        let mut detector = FlightDetector::new();
        let mut way = 0.0;
        drive(&mut detector, 0, 20, 0.0, Some(0.0), &mut way);
        drive(&mut detector, 21, 40, 30.0, Some(0.0), &mut way);
        let events = drive(&mut detector, 41, 80, 80.0, Some(200.0), &mut way);
        assert!(matches!(events[..], [FlightEvent::Airborne { .. }]));
        assert!(drive(&mut detector, 81, 140, 110.0, Some(4.0), &mut way).is_empty());
        assert!(detector.is_airborne());
    }

    /// PHASE-004: Ohne Höhe über Grund entscheidet die Geschwindigkeit.
    #[test]
    fn phase_004_without_height_speed_decides() {
        let mut detector = FlightDetector::new();
        let mut way = 0.0;
        drive(&mut detector, 0, 10, 0.0, None, &mut way);
        let events = drive(&mut detector, 11, 30, 20.0, None, &mut way);
        assert_eq!(events, vec![FlightEvent::RollStarted { at: at(11.0) }]);
        let events = drive(&mut detector, 31, 60, 80.0, None, &mut way);
        assert_eq!(
            events,
            vec![FlightEvent::Airborne {
                takeoff: Some(at(31.0))
            }]
        );
        // 30 kt im Gegenwind sind noch Flug.
        assert!(drive(&mut detector, 61, 120, 30.0, None, &mut way).is_empty());
        let events = drive(&mut detector, 121, 140, 15.0, None, &mut way);
        assert_eq!(events, vec![FlightEvent::Landed { at: at(121.0) }]);
        assert!(!detector.is_airborne());
    }

    /// PHASE-004: Auch mit Höhe gilt: Wer langsamer als 25 kt ist, fliegt
    /// nicht. So endet der Flug, wenn der Empfänger am Ziel 20 m neben dem
    /// Höhenmodell liegt.
    #[test]
    fn phase_004_slow_means_landed_even_with_wrong_height() {
        let mut detector = FlightDetector::new();
        let mut way = 0.0;
        drive(&mut detector, 0, 20, 0.0, Some(0.0), &mut way);
        drive(&mut detector, 21, 40, 30.0, Some(0.0), &mut way);
        drive(&mut detector, 41, 100, 80.0, Some(300.0), &mut way);
        assert!(detector.is_airborne());
        // Am Ziel steht das Flugzeug, die Höhe über Grund zeigt 20 m.
        assert!(drive(&mut detector, 101, 104, 30.0, Some(20.0), &mut way).is_empty());
        let events = drive(&mut detector, 105, 112, 12.0, Some(20.0), &mut way);
        assert_eq!(events, vec![FlightEvent::Landed { at: at(105.0) }]);
    }

    /// PHASE-004: Startet die App im Flug, ist das Flugzeug in der Luft,
    /// aber der Zeitpunkt des Abhebens bleibt offen. Erfunden wird keiner.
    #[test]
    fn phase_004_started_in_flight_has_no_takeoff_time() {
        let mut detector = FlightDetector::new();
        let mut way = 0.0;
        let events = drive(&mut detector, 0, 30, 100.0, Some(600.0), &mut way);
        assert_eq!(
            events,
            vec![
                FlightEvent::RollStarted { at: at(0.0) },
                FlightEvent::Airborne { takeoff: None },
            ]
        );
    }

    /// PHASE-003: Ohne Fix ändert sich nichts. Nach einer Lücke ist das
    /// Flugzeug weiter in der Luft. Ein Stillstand zählt über eine Lücke
    /// weiter, wenn das Flugzeug danach am selben Ort steht, sonst erst ab
    /// dem ersten Fix danach.
    #[test]
    fn phase_003_no_fix_changes_nothing() {
        let mut detector = FlightDetector::new();
        let mut way = 0.0;
        drive(&mut detector, 0, 20, 0.0, Some(0.0), &mut way);
        drive(&mut detector, 21, 40, 30.0, Some(0.0), &mut way);
        drive(&mut detector, 41, 100, 80.0, Some(300.0), &mut way);
        assert!(detector.is_airborne());
        // Zehn Minuten ohne Fix.
        assert!(drive(&mut detector, 700, 760, 80.0, Some(300.0), &mut way).is_empty());
        assert!(detector.is_airborne());
        assert!(detector.is_moving());

        // Am Boden: Empfänger liefern im Stand oft seltener. Steht das
        // Flugzeug nach der Lücke am selben Ort, hat es gestanden.
        let mut detector = FlightDetector::new();
        let mut way = 0.0;
        drive(&mut detector, 0, 50, 0.0, Some(0.0), &mut way);
        assert_eq!(detector.standing_for(), Some(at(50.0)));
        drive(&mut detector, 500, 520, 0.0, Some(0.0), &mut way);
        assert_eq!(detector.standing_for(), Some(at(520.0)));
        // Steht es danach woanders, zählt der Stillstand neu.
        way += 400.0;
        drive(&mut detector, 900, 930, 0.0, Some(0.0), &mut way);
        assert_eq!(detector.standing_for(), Some(at(30.0)));
    }

    /// Ein Detektor, der nach einem Neustart im Flug weitermacht, meldet
    /// das Aufsetzen.
    #[test]
    fn phase_004_resumed_airborne_reports_the_landing() {
        let mut detector = FlightDetector::resumed_airborne();
        assert!(detector.is_airborne());
        let mut way = 0.0;
        assert!(drive(&mut detector, 0, 60, 90.0, Some(400.0), &mut way).is_empty());
        let events = drive(&mut detector, 61, 70, 50.0, Some(1.0), &mut way);
        assert_eq!(events, vec![FlightEvent::Landed { at: at(61.0) }]);
    }

    /// PHASE-011: Ein langsames Flugzeug im Gegenwind ist nicht gelandet.
    /// Mit den Startwerten gilt nach 5 s unter 25 kt über Grund als
    /// gelandet, wer in 300 m Höhe fliegt; mit der Mindestgeschwindigkeit
    /// 30 kt aus dem Profil liegt die Schwelle bei 21 kt, und der Flug
    /// bleibt ein Flug.
    #[test]
    fn phase_011_slow_aircraft_in_headwind_is_not_landed() {
        let fly = |thresholds: Option<FlightThresholds>| {
            let mut detector = FlightDetector::new();
            if let Some(thresholds) = thresholds {
                detector.set_thresholds(thresholds);
            }
            let mut way = 0.0;
            drive(&mut detector, 0, 10, 0.0, Some(0.0), &mut way);
            drive(&mut detector, 11, 30, 35.0, Some(0.0), &mut way);
            let up = drive(&mut detector, 31, 60, 45.0, Some(300.0), &mut way);
            assert!(up.iter().any(|e| matches!(e, FlightEvent::Airborne { .. })));
            // Eine Minute gegen den Wind: 23 kt über Grund in 300 m Höhe.
            let slow = drive(&mut detector, 61, 120, 23.0, Some(300.0), &mut way);
            (detector.is_airborne(), slow)
        };
        let (airborne, events) = fly(None);
        assert!(!airborne);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, FlightEvent::Landed { .. }))
        );

        let stall = Speed::from_kt(30.0).unwrap();
        let slow_aircraft = FlightThresholds::for_stall_speed(Some(stall));
        assert!((slow_aircraft.landed_speed_kt - 21.0).abs() < 1e-9);
        assert!((slow_aircraft.min_flying_speed_kt - 21.0).abs() < 1e-9);
        assert!((slow_aircraft.fallback_takeoff_speed_kt - 33.0).abs() < 1e-9);
        let (airborne, events) = fly(Some(slow_aircraft));
        assert!(airborne);
        assert!(events.is_empty(), "{events:?}");
    }

    /// PHASE-011: Die Schwellen liegen nie über den Startwerten und nie
    /// unter der Geschwindigkeit, bei der ein Flugzeug sicher am Boden ist.
    /// Ohne Höhe über Grund hebt ein langsames Flugzeug nach den Schwellen
    /// seines Profils ab.
    #[test]
    fn phase_011_thresholds_stay_within_the_defaults() {
        assert_eq!(
            FlightThresholds::for_stall_speed(None),
            FlightThresholds::DEFAULT
        );
        assert_eq!(
            FlightDetector::new().thresholds(),
            FlightThresholds::DEFAULT
        );
        // Ein schnelleres Flugzeug (VS0 49 kt): alles bleibt beim Startwert.
        let tourer = FlightThresholds::for_stall_speed(Speed::from_kt(49.0).ok());
        assert_eq!(tourer, FlightThresholds::DEFAULT);
        // Ein sehr langsames (VS0 16 kt): nicht unter 15 kt.
        let slowest = FlightThresholds::for_stall_speed(Speed::from_kt(16.0).ok());
        assert!((slowest.landed_speed_kt - 15.0).abs() < 1e-9);
        assert!((slowest.min_flying_speed_kt - 15.0).abs() < 1e-9);
        assert!((slowest.fallback_takeoff_speed_kt - 17.6).abs() < 1e-9);

        // Ohne Höhe: 36 kt über Grund sind mit den Startwerten (40 kt) kein
        // Flug, mit VS0 30 kt (Schwelle 33 kt) nach 5 s schon.
        let mut plain = FlightDetector::new();
        let mut way = 0.0;
        let events = drive(&mut plain, 0, 30, 36.0, None, &mut way);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, FlightEvent::Airborne { .. }))
        );
        let mut slow = FlightDetector::new();
        slow.set_thresholds(FlightThresholds::for_stall_speed(Speed::from_kt(30.0).ok()));
        let mut way = 0.0;
        let events = drive(&mut slow, 0, 30, 36.0, None, &mut way);
        assert!(events.contains(&FlightEvent::Airborne {
            takeoff: Some(at(0.0))
        }));
    }
}
