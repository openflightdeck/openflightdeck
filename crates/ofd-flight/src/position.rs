//! Eigene Position: Fixe eines Empfängers und die Frage, ob die Position
//! noch gilt.
//!
//! Ein Moving Map darf nie eine Position zeigen, die es nicht mehr gibt.
//! [`PositionTracker`] merkt sich den letzten Fix und sagt zu jedem Zeitpunkt,
//! ob er noch gilt. Kommt länger als [`PositionTracker::TIMEOUT`] kein neuer
//! Fix, gilt die Position als verloren.
//!
//! Zeiten sind Zeitpunkte auf einer monotonen Uhr der App (seit ihrem Start),
//! nicht die Uhrzeit. So kann ein Stellen der Uhr die Prüfung nicht täuschen.

use std::fmt;
use std::time::Duration;

use ofd_geo::LatLon;
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};

/// Ein Positionsfix eines Empfängers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PositionFix {
    /// Ort.
    pub position: LatLon,
    /// Höhe über dem Meer, wie der Empfänger sie aus Satelliten bestimmt.
    /// Das ist keine barometrische Höhe und darf nicht mit dem Höhenmesser
    /// verglichen werden.
    pub gnss_altitude: Option<AltitudeAmsl>,
    /// Kurs über Grund. Fehlt, wenn der Empfänger keinen nennt, etwa im
    /// Stand.
    pub track: Option<TrueCourse>,
    /// Geschwindigkeit über Grund, wenn der Empfänger sie nennt.
    pub ground_speed: Option<Speed>,
    /// Waagerechte Unsicherheit, wie der Empfänger sie angibt.
    pub horizontal_accuracy: Distance,
    /// Zeitpunkt der Messung auf der monotonen Uhr der App. Liefert der
    /// Empfänger einen älteren, zwischengespeicherten Fix, liegt dieser
    /// Zeitpunkt entsprechend in der Vergangenheit.
    pub time: Duration,
}

/// Warum ein Fix nicht angenommen wird.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PositionError {
    /// Die Unsicherheit ist negativ; so kennzeichnen Empfänger einen
    /// ungültigen Fix.
    InvalidAccuracy,
    /// Der Fix ist älter als der zuletzt angenommene.
    OutOfOrder,
}

impl fmt::Display for PositionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidAccuracy => write!(f, "Fix ohne gültige Genauigkeit"),
            Self::OutOfOrder => write!(f, "Fix ist älter als der letzte"),
        }
    }
}

impl std::error::Error for PositionError {}

/// Warum die Position als verloren gilt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossReason {
    /// Seit [`PositionTracker::TIMEOUT`] kam kein neuer Fix.
    Timeout,
    /// Der Empfänger meldet, dass er keine Position liefern kann, etwa weil
    /// die Ortung nicht erlaubt ist.
    ReceiverUnavailable,
}

/// Stand der eigenen Position zu einem Zeitpunkt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PositionState {
    /// Seit dem Start kam noch kein Fix.
    Waiting,
    /// Die Position gilt.
    Valid {
        /// Der letzte Fix.
        fix: PositionFix,
        /// Sein Alter.
        age: Duration,
    },
    /// Die Position ist verloren. Angezeigt werden darf sie nicht mehr.
    Lost {
        /// Der letzte Fix, wenn es je einen gab; nur zur Auskunft.
        last: Option<PositionFix>,
        /// Der Grund.
        reason: LossReason,
    },
}

impl PositionState {
    /// Der Fix, wenn die Position gilt.
    #[must_use]
    pub fn valid_fix(&self) -> Option<PositionFix> {
        match self {
            Self::Valid { fix, .. } => Some(*fix),
            Self::Waiting | Self::Lost { .. } => None,
        }
    }
}

/// Merkt sich den letzten Fix und beurteilt, ob er noch gilt.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PositionTracker {
    last: Option<PositionFix>,
    /// Zeitpunkt, zu dem der Empfänger sich abgemeldet hat, solange danach
    /// kein neuer Fix kam.
    unavailable_since: Option<Duration>,
}

impl PositionTracker {
    /// Ab diesem Alter gilt ein Fix nicht mehr. Bewusst etwas unter zwei
    /// Sekunden: Die Oberfläche fragt den Stand in einem festen Takt ab, und
    /// zusammen mit diesem Takt soll der Verlust nach höchstens zwei Sekunden
    /// sichtbar sein (MAP-004). Empfänger liefern mindestens einen Fix je
    /// Sekunde; ein einzelner verspäteter Fix löst noch nichts aus.
    pub const TIMEOUT: Duration = Duration::from_millis(1800);

    /// Ein Tracker ohne Fix.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Nimmt einen Fix an.
    pub fn report(&mut self, fix: PositionFix) -> Result<(), PositionError> {
        if fix.horizontal_accuracy < Distance::ZERO {
            return Err(PositionError::InvalidAccuracy);
        }
        if self.last.is_some_and(|last| fix.time < last.time) {
            return Err(PositionError::OutOfOrder);
        }
        if self
            .unavailable_since
            .is_some_and(|since| fix.time >= since)
        {
            self.unavailable_since = None;
        }
        self.last = Some(fix);
        Ok(())
    }

    /// Der Empfänger meldet zum Zeitpunkt `time`, dass er keine Position
    /// liefern kann. Die Position gilt ab sofort als verloren, bis ein neuer
    /// Fix kommt.
    pub fn report_unavailable(&mut self, time: Duration) {
        self.unavailable_since = Some(time);
    }

    /// Stand der Position zum Zeitpunkt `now`.
    #[must_use]
    pub fn state(&self, now: Duration) -> PositionState {
        if self.unavailable_since.is_some() {
            return PositionState::Lost {
                last: self.last,
                reason: LossReason::ReceiverUnavailable,
            };
        }
        let Some(fix) = self.last else {
            return PositionState::Waiting;
        };
        let age = now.saturating_sub(fix.time);
        if age >= Self::TIMEOUT {
            PositionState::Lost {
                last: Some(fix),
                reason: LossReason::Timeout,
            }
        } else {
            PositionState::Valid { fix, age }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};

    use super::{LossReason, PositionError, PositionFix, PositionState, PositionTracker};

    fn fix(seconds: f64) -> PositionFix {
        PositionFix {
            position: LatLon::new(52.2036, 13.1586).unwrap(),
            gnss_altitude: Some(AltitudeAmsl::from_ft(2500.0).unwrap()),
            track: Some(TrueCourse::from_degrees(90.0).unwrap()),
            ground_speed: Some(Speed::from_kt(100.0).unwrap()),
            horizontal_accuracy: Distance::from_m(5.0).unwrap(),
            time: Duration::from_secs_f64(seconds),
        }
    }

    fn at(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    /// MAP-004: Ohne Fix gibt es keine Position, und ein Fix gilt nur, bis
    /// er 1,8 Sekunden alt ist.
    #[test]
    fn map_004_position_expires_without_new_fix() {
        let mut tracker = PositionTracker::new();
        assert_eq!(tracker.state(at(5.0)), PositionState::Waiting);
        assert_eq!(tracker.state(at(5.0)).valid_fix(), None);

        tracker.report(fix(10.0)).unwrap();
        assert_eq!(
            tracker.state(at(10.0)),
            PositionState::Valid {
                fix: fix(10.0),
                age: Duration::ZERO
            }
        );
        assert_eq!(tracker.state(at(11.79)).valid_fix(), Some(fix(10.0)));
        assert_eq!(
            tracker.state(at(11.8)),
            PositionState::Lost {
                last: Some(fix(10.0)),
                reason: LossReason::Timeout
            }
        );
        assert_eq!(tracker.state(at(60.0)).valid_fix(), None);

        // Ein neuer Fix bringt die Position zurück.
        tracker.report(fix(61.0)).unwrap();
        assert_eq!(tracker.state(at(61.5)).valid_fix(), Some(fix(61.0)));
    }

    /// MAP-004: Bei einem Fix je Sekunde bleibt die Position durchgehend
    /// gültig, auch wenn ein einzelner Fix 0,7 Sekunden zu spät kommt.
    #[test]
    fn map_004_steady_fixes_never_flicker() {
        let mut tracker = PositionTracker::new();
        let mut time = 0.0;
        for step in 0..600 {
            let delay = if step % 50 == 49 { 0.7 } else { 0.0 };
            // Kurz vor dem (verspäteten) nächsten Fix gilt der alte noch.
            if step > 0 {
                let before = f64::from(step) + delay - 0.01;
                assert!(
                    tracker.state(at(before)).valid_fix().is_some(),
                    "Schritt {step}"
                );
            }
            time = f64::from(step) + delay;
            tracker.report(fix(time)).unwrap();
        }
        assert!(tracker.state(at(time + 1.0)).valid_fix().is_some());
    }

    /// MAP-004: Ein zwischengespeicherter, alter Fix gilt nicht als aktuelle
    /// Position.
    #[test]
    fn map_004_stale_fix_is_not_a_position() {
        let mut tracker = PositionTracker::new();
        tracker.report(fix(100.0)).unwrap();
        assert_eq!(
            tracker.state(at(130.0)),
            PositionState::Lost {
                last: Some(fix(100.0)),
                reason: LossReason::Timeout
            }
        );
    }

    /// MAP-004: Meldet sich der Empfänger ab, ist die Position sofort
    /// verloren, auch wenn der letzte Fix noch frisch ist.
    #[test]
    fn map_004_receiver_unavailable_is_immediate() {
        let mut tracker = PositionTracker::new();
        tracker.report_unavailable(at(1.0));
        assert_eq!(
            tracker.state(at(1.0)),
            PositionState::Lost {
                last: None,
                reason: LossReason::ReceiverUnavailable
            }
        );

        tracker.report(fix(10.0)).unwrap();
        assert!(tracker.state(at(10.1)).valid_fix().is_some());
        tracker.report_unavailable(at(10.2));
        assert_eq!(
            tracker.state(at(10.2)),
            PositionState::Lost {
                last: Some(fix(10.0)),
                reason: LossReason::ReceiverUnavailable
            }
        );
        // Ein Fix von vor der Abmeldung ändert daran nichts.
        tracker.report(fix(10.1)).unwrap();
        assert_eq!(tracker.state(at(10.3)).valid_fix(), None);
        // Ein Fix danach schon.
        tracker.report(fix(11.0)).unwrap();
        assert_eq!(tracker.state(at(11.1)).valid_fix(), Some(fix(11.0)));
    }

    /// MAP-004: Ungültige und veraltete Fixe werden abgelehnt und ändern den
    /// Stand nicht.
    #[test]
    fn map_004_bad_fixes_are_rejected() {
        let mut tracker = PositionTracker::new();
        tracker.report(fix(10.0)).unwrap();

        let mut invalid = fix(11.0);
        invalid.horizontal_accuracy = -Distance::from_m(1.0).unwrap();
        assert_eq!(tracker.report(invalid), Err(PositionError::InvalidAccuracy));
        assert_eq!(tracker.report(fix(9.0)), Err(PositionError::OutOfOrder));
        assert_eq!(tracker.state(at(10.5)).valid_fix(), Some(fix(10.0)));
    }
}
