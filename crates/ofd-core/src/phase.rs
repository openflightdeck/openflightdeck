//! Die drei Bereiche der App nach Flugphase (M7b): Planung, Flug und
//! Nachbereitung.
//!
//! Der Bereich ist Zustand im Kern und wechselt nur über
//! [`crate::Command::SetPhase`] oder von selbst zu Flug, sobald das
//! Flugzeug rollt (PHASE-001, PHASE-002). Von selbst verlässt die App den
//! Bereich Flug nie (PHASE-003).
//!
//! Der Bereich bestimmt nur, was die Oberfläche zeigt; die Tabelle dazu ist
//! [`Phase::content`] (PHASE-006). Position, Warnungen und die Zeiten des
//! Flugs laufen mit jedem Fix, gleich in welchem Bereich (PHASE-005).
//!
//! Getrennt vom Bereich führt [`Session`] den Flug: wann das Flugzeug
//! losgerollt ist, abgehoben und aufgesetzt hat, mit Block- und Flugzeit
//! und Strecke (PHASE-004, PHASE-009). Die Erkennung selbst liegt in
//! `ofd_flight::flightstate`.

use std::fmt;
use std::time::Duration;

use ofd_flight::{
    FlightDetector, FlightEvent, FlightLog, FlightThresholds, FlightTimes, MotionSample,
    PositionFix,
};
use ofd_geo::LatLon;
use ofd_navdata::UtcTime;
use ofd_units::{AltitudeAmsl, Distance, Speed};
use serde::{Deserialize, Serialize};

use crate::command::CoreError;
use crate::time::{Clock, unix_seconds, utc_from_unix};
use crate::wording;

/// Steht das Flugzeug nach einem Flug so lange, bietet die App „Flug
/// beenden“ an. Ein Startwert wie die Schwellen des Flugzustands.
pub const STANDSTILL_BEFORE_OFFER: Duration = Duration::from_secs(120);

/// Ist ein gesicherter Stand älter, gilt sein laufender Flug als beendet,
/// und die App beginnt im Bereich Planung: Das ist ein neuer Tag und kein
/// Neustart im Flug.
pub const MAX_RESUME_AGE: Duration = Duration::from_secs(6 * 3600);

/// Fassung des gesicherten Stands.
const SNAPSHOT_FORMAT: u32 = 1;

/// Ein Bereich der App.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Phase {
    /// Planung, am Boden: Route, Navlog, Daten und Einstellungen.
    #[default]
    Plan,
    /// Flug, vom Losrollen bis zum Abstellen.
    Fly,
    /// Nachbereitung: Zeiten und Strecke, später Track und Logbuch.
    Debrief,
}

impl Phase {
    /// Alle Bereiche in der Reihenfolge eines Flugs.
    pub const ALL: [Self; 3] = [Self::Plan, Self::Fly, Self::Debrief];

    /// Feste Kennung, für Commands, den gesicherten Stand und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Plan => "plan",
            Self::Fly => "fly",
            Self::Debrief => "debrief",
        }
    }

    /// Der Bereich zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|phase| phase.code() == code)
    }

    /// Was dieser Bereich zeigt (PHASE-006). Die Oberfläche richtet sich
    /// danach und entscheidet nichts selbst.
    ///
    /// „Was ist hier“, Flugplatzinfos, Tag oder Nacht und die Checklisten
    /// gibt es in jedem Bereich; sie stehen deshalb nicht in der Tabelle.
    /// Bearbeitet werden Checklisten und Beladung beim Planen. Warnungen
    /// vor Lufträumen gibt es in jedem Bereich, sobald das Flugzeug rollt
    /// oder fliegt; im Stand nur im Bereich Flug (`airspace_alerts`,
    /// ALR-012).
    #[must_use]
    pub fn content(self) -> PhaseContent {
        match self {
            Self::Plan => PhaseContent {
                data_bar: false,
                guidance: false,
                next_zone: false,
                airspace_alerts: false,
                direct_to: false,
                position_notice: false,
                route_editing: true,
                route_changes: false,
                planning_inputs: true,
                navlog: true,
                data_and_settings: true,
                profile: true,
                flight_summary: false,
                plan_page: true,
            },
            Self::Fly => PhaseContent {
                data_bar: true,
                guidance: true,
                next_zone: true,
                airspace_alerts: true,
                direct_to: true,
                position_notice: true,
                route_editing: false,
                route_changes: true,
                planning_inputs: false,
                navlog: true,
                data_and_settings: false,
                profile: true,
                flight_summary: false,
                plan_page: false,
            },
            Self::Debrief => PhaseContent {
                data_bar: false,
                guidance: false,
                next_zone: false,
                airspace_alerts: false,
                direct_to: false,
                position_notice: false,
                route_editing: false,
                route_changes: false,
                planning_inputs: false,
                navlog: false,
                data_and_settings: true,
                profile: false,
                flight_summary: true,
                plan_page: false,
            },
        }
    }
}

impl fmt::Display for Phase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Plan => wording::PHASE_PLAN,
            Self::Fly => wording::PHASE_FLY,
            Self::Debrief => wording::PHASE_DEBRIEF,
        })
    }
}

/// Was ein Bereich zeigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PhaseContent {
    /// Die Datenleiste mit Geschwindigkeit, Kurs und Höhe.
    pub data_bar: bool,
    /// Der nächste Wegpunkt mit Entfernung, Peilung und Zeit.
    pub guidance: bool,
    /// Die Zeile „Nächste Zone“ (PHASE-008).
    pub next_zone: bool,
    /// Warnungen vor Lufträumen auch im Stand (ALR-012). Wo das nicht
    /// gilt, ruht die Luftraumwarnung, bis das Flugzeug rollt oder fliegt.
    pub airspace_alerts: bool,
    /// Direct-To und die nächsten Flugplätze.
    pub direct_to: bool,
    /// Die rote Meldung zur fehlenden Position. Am Boden beim Planen ist
    /// eine fehlende Position der gewöhnliche Zustand.
    pub position_notice: bool,
    /// Die Route bearbeiten: Suche, Wegpunkte, Gummiband auf der Karte.
    pub route_editing: bool,
    /// Im Navlog im Flug einen Wegpunkt entfernen, voraus einfügen und
    /// direkt anfliegen, jeder Schritt mit „Rückgängig“ (UX-031).
    pub route_changes: bool,
    /// Die Eingaben fürs Navlog: Geschwindigkeit, Verbrauch, Wind, Flughöhe.
    pub planning_inputs: bool,
    /// Navlog und Lufträume der Route, zum Lesen.
    pub navlog: bool,
    /// Daten laden und Einstellungen.
    pub data_and_settings: bool,
    /// Das Vertikalprofil.
    pub profile: bool,
    /// Zeiten und Strecke des beendeten Flugs.
    pub flight_summary: bool,
    /// Die Seite Planung mit ihren vier Schritten (UX-010). Wo es sie gibt,
    /// steht alles zur Route auf ihr und nicht in einer Spalte neben der
    /// Karte.
    pub plan_page: bool,
}

/// Antwort auf [`crate::Command::SetPhase`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseChange {
    /// Der Bereich gilt jetzt.
    Set(Phase),
    /// Das Flugzeug bewegt sich: Der Bereich Flug wird nur mit
    /// Bestätigung verlassen. Geändert ist nichts.
    ConfirmationNeeded {
        /// Wohin es gehen sollte.
        wanted: Phase,
    },
}

/// Ein Flug mit seinen Zeiten, laufend oder beendet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlightReport {
    /// Block- und Flugzeit, Landungen und Strecken.
    pub times: FlightTimes,
    /// Uhrzeit des Losrollens, wenn die App sie kannte.
    pub off_block: Option<UtcTime>,
    /// Uhrzeit des ersten Abhebens.
    pub takeoff: Option<UtcTime>,
    /// Uhrzeit des letzten Aufsetzens.
    pub landing: Option<UtcTime>,
    /// Uhrzeit, zu der das Flugzeug zuletzt zum Stehen kam.
    pub on_block: Option<UtcTime>,
    /// Uhrzeit, zu der der Pilot den Flug beendet hat; `None`, solange er
    /// läuft.
    pub ended: Option<UtcTime>,
    /// Ob der Flug aus der Simulation stammt.
    pub simulated: bool,
    /// Wo das Flugzeug zuerst abgehoben hat, wenn das Abheben gesehen
    /// wurde. Daraus liest das Logbuch den Startort (LOG-001).
    pub takeoff_position: Option<LatLon>,
    /// Wo es zuletzt aufgesetzt hat.
    pub landing_position: Option<LatLon>,
}

/// Der Bereich und der Flug für die Anzeige.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhaseStatus {
    /// Der Bereich.
    pub phase: Phase,
    /// Was er zeigt.
    pub content: PhaseContent,
    /// Ob sich das Flugzeug bewegt. Dann verlangt der Wechsel aus dem
    /// Bereich Flug eine Bestätigung.
    pub moving: bool,
    /// Der laufende Flug, sobald das Flugzeug losgerollt ist.
    pub flight: Option<FlightReport>,
    /// Ob die App „Flug beenden“ anbietet: im Bereich Flug, nach einer
    /// Landung, wenn das Flugzeug [`STANDSTILL_BEFORE_OFFER`] steht.
    pub offer_end: bool,
    /// Der zuletzt beendete Flug.
    pub last_flight: Option<FlightReport>,
}

/// Uhrzeiten eines Flugs.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Stamps {
    off_block: Option<UtcTime>,
    takeoff: Option<UtcTime>,
    landing: Option<UtcTime>,
    on_block: Option<UtcTime>,
    takeoff_position: Option<LatLon>,
    landing_position: Option<LatLon>,
}

/// Bereich und Flug über die Zeit.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Session {
    phase: Phase,
    detector: FlightDetector,
    log: FlightLog,
    stamps: Stamps,
    /// Ob der laufende Flug aus der Simulation stammt.
    simulated: bool,
    last_flight: Option<FlightReport>,
}

impl Session {
    /// Der Bereich.
    pub(crate) fn phase(&self) -> Phase {
        self.phase
    }

    /// Setzt die Schwellen für Abheben und Aufsetzen, die vom Flugzeug des
    /// offenen Flugs abhängen (PHASE-011).
    pub(crate) fn set_thresholds(&mut self, thresholds: FlightThresholds) {
        self.detector.set_thresholds(thresholds);
    }

    /// Nimmt einen Fix an: Flugzustand und Zeiten laufen in jedem Bereich
    /// mit. `ground` ist die Geländehöhe am Ort, `utc_at` nennt die Uhrzeit
    /// zu einem Zeitpunkt der monotonen Uhr, wenn die App eine genannt hat.
    pub(crate) fn observe(
        &mut self,
        fix: &PositionFix,
        ground: Option<AltitudeAmsl>,
        simulated: bool,
        utc_at: &dyn Fn(Duration) -> Option<UtcTime>,
    ) {
        let sample = MotionSample {
            time: fix.time,
            position: fix.position,
            ground_speed: fix.ground_speed,
            altitude: fix.gnss_altitude,
            ground,
            horizontal_accuracy: fix.horizontal_accuracy,
        };
        let events = self.detector.update(&sample);
        let started_before = self.log.is_started();
        self.log.record(&sample, &events);
        if !started_before && self.log.is_started() {
            self.simulated = simulated;
        }
        for event in events {
            match event {
                FlightEvent::RollStarted { at } => {
                    // Der einzige Wechsel, den die App von selbst macht.
                    self.phase = Phase::Fly;
                    if self.stamps.off_block.is_none() {
                        self.stamps.off_block = utc_at(at);
                    }
                    self.stamps.on_block = None;
                }
                FlightEvent::Airborne { takeoff } => {
                    if self.stamps.takeoff.is_none() {
                        self.stamps.takeoff = takeoff.and_then(utc_at);
                    }
                    // Ein Abheben, das nicht gesehen wurde, hat keinen Ort:
                    // Wo die App es bemerkt, ist das Flugzeug schon weg.
                    if self.stamps.takeoff_position.is_none() && takeoff.is_some() {
                        self.stamps.takeoff_position = Some(fix.position);
                    }
                    self.stamps.on_block = None;
                }
                FlightEvent::Landed { at } => {
                    self.stamps.landing = utc_at(at);
                    self.stamps.landing_position = Some(fix.position);
                }
                FlightEvent::Stopped { at } => self.stamps.on_block = utc_at(at),
            }
        }
    }

    /// Die Quelle der Position hat gewechselt (Empfänger oder Simulation):
    /// Was die eine gezeigt hat, gilt für die andere nicht. Ein laufender
    /// Flug wird verworfen; der Bereich bleibt.
    pub(crate) fn source_changed(&mut self) {
        self.detector = FlightDetector::new();
        self.log = FlightLog::new();
        self.stamps = Stamps::default();
        self.simulated = false;
    }

    fn report(&self, now: Duration) -> Option<FlightReport> {
        self.log.is_started().then(|| FlightReport {
            times: self.log.times(now),
            off_block: self.stamps.off_block,
            takeoff: self.stamps.takeoff,
            landing: self.stamps.landing,
            on_block: self.stamps.on_block,
            ended: None,
            simulated: self.simulated,
            takeoff_position: self.stamps.takeoff_position,
            landing_position: self.stamps.landing_position,
        })
    }

    /// `phase.set`: wechselt den Bereich. Aus dem Bereich Flug heraus
    /// braucht es in Bewegung `confirmed`. Der Wechsel nach „Nachbereitung“
    /// beendet den laufenden Flug.
    pub(crate) fn set_phase(
        &mut self,
        wanted: Phase,
        confirmed: bool,
        clock: &Clock,
    ) -> PhaseChange {
        if wanted == self.phase {
            return PhaseChange::Set(wanted);
        }
        if self.phase == Phase::Fly && self.detector.is_moving() && !confirmed {
            return PhaseChange::ConfirmationNeeded { wanted };
        }
        if wanted == Phase::Debrief {
            self.end_flight(clock);
        }
        self.phase = wanted;
        PhaseChange::Set(wanted)
    }

    /// Beendet den laufenden Flug zum Zeitpunkt `clock`: Er ist danach der
    /// zuletzt beendete. Ohne laufenden Flug geschieht nichts. Der Bereich
    /// bleibt.
    pub(crate) fn end_flight(&mut self, clock: &Clock) {
        let Some(mut report) = self.report(clock.monotonic) else {
            return;
        };
        report.ended = Some(clock.utc);
        // Was danach kommt, ist ein neuer Flug. Der Flugzustand bleibt:
        // Ein Flugzeug, das noch rollt, rollt nicht neu los.
        report.times.airborne = false;
        self.last_flight = Some(report);
        self.log = FlightLog::new();
        self.stamps = Stamps::default();
        self.simulated = false;
    }

    /// Der zuletzt beendete Flug.
    pub(crate) fn last_flight(&self) -> Option<FlightReport> {
        self.last_flight
    }

    /// Ob die Daten gerade nicht wechseln dürfen (APP-008): im Bereich Flug
    /// und solange das Flugzeug rollt oder fliegt. Ein neuer Stand der
    /// Luftfahrtdaten oder eine neue Karte wartet dann.
    pub(crate) fn holds_data(&self) -> bool {
        self.phase == Phase::Fly || self.detector.is_moving()
    }

    /// Ob die Luftraumwarnung mit einem Fix dieser Geschwindigkeit läuft
    /// (ALR-012): im Bereich Flug immer, in den anderen Bereichen, sobald
    /// das Flugzeug rollt oder fliegt.
    ///
    /// Rollen und Fliegen erkennt die App nur aus Fixen, die genau genug
    /// sind (PHASE-002). Damit eine ungenaue Ortung im Flug keine Warnung
    /// kostet, gilt auch ein einzelner Fix als Flug, der schneller ist, als
    /// ohne Höhe über Grund als Flug gilt (PHASE-011).
    pub(crate) fn watches_airspace(&self, ground_speed: Option<Speed>) -> bool {
        self.phase.content().airspace_alerts
            || self.detector.is_moving()
            || ground_speed.is_some_and(|speed| {
                speed.as_kt() > self.detector.thresholds().fallback_takeoff_speed_kt
            })
    }

    /// Bereich und Flug zum Zeitpunkt `now`.
    pub(crate) fn status(&self, now: Duration) -> PhaseStatus {
        let flight = self.report(now);
        let landed =
            flight.is_some_and(|flight| flight.times.landings > 0 && !flight.times.airborne);
        let offer_end = self.phase == Phase::Fly
            && landed
            && self
                .detector
                .standing_for()
                .is_some_and(|standing| standing >= STANDSTILL_BEFORE_OFFER);
        PhaseStatus {
            phase: self.phase,
            content: self.phase.content(),
            moving: self.detector.is_moving(),
            flight,
            offer_end,
            last_flight: self.last_flight,
        }
    }

    /// Sichert Bereich und Flug als Text, den [`Session::restored`] wieder
    /// liest. `None`, solange die Simulation läuft: Ein simulierter Flug
    /// übersteht keinen Neustart, und der Stand von davor soll stehen
    /// bleiben.
    pub(crate) fn snapshot(&self, clock: &Clock, simulating: bool) -> Option<String> {
        if simulating || self.simulated {
            return None;
        }
        let snapshot = Snapshot {
            format: SNAPSHOT_FORMAT,
            phase: self.phase.code().to_owned(),
            saved_unix: unix_seconds(clock.utc),
            flight: self.report(clock.monotonic).map(SavedFlight::from),
            last_flight: self
                .last_flight
                .filter(|flight| !flight.simulated)
                .map(SavedFlight::from),
        };
        serde_json::to_string(&snapshot).ok()
    }

    /// Stellt Bereich und Flug nach einem Neustart der App wieder her. War
    /// das Flugzeug in der Luft, zählen die Zeiten über die Lücke weiter.
    /// Ein Stand, der älter ist als [`MAX_RESUME_AGE`], beginnt im Bereich
    /// Planen; sein laufender Flug gilt als beendet.
    pub(crate) fn restored(snapshot: &str, clock: &Clock) -> Result<Self, CoreError> {
        let unreadable = |detail: String| CoreError::Snapshot { detail };
        let saved: Snapshot =
            serde_json::from_str(snapshot).map_err(|err| unreadable(err.to_string()))?;
        if saved.format != SNAPSHOT_FORMAT {
            return Err(unreadable(format!("unbekannte Fassung {}", saved.format)));
        }
        let phase = Phase::from_code(&saved.phase)
            .ok_or_else(|| unreadable(format!("unbekannter Bereich „{}“", saved.phase)))?;
        let gap_s = unix_seconds(clock.utc) - saved.saved_unix;
        if !gap_s.is_finite() {
            return Err(unreadable("Zeitpunkt nicht lesbar".to_owned()));
        }
        // Eine Uhr, die inzwischen zurückgestellt wurde, ergibt keine Lücke.
        let gap = Duration::try_from_secs_f64(gap_s.max(0.0)).unwrap_or(Duration::MAX);
        let last_flight = saved
            .last_flight
            .map(|flight| flight.report())
            .transpose()?;
        let Some(flight) = saved.flight else {
            return Ok(Self {
                phase: if gap > MAX_RESUME_AGE && phase == Phase::Fly {
                    Phase::Plan
                } else {
                    phase
                },
                last_flight,
                ..Self::default()
            });
        };
        let mut report = flight.report()?;
        if gap > MAX_RESUME_AGE {
            // Kein Neustart im Flug: Der Flug von damals ist vorbei.
            report.times.airborne = false;
            report.ended = utc_from_unix(saved.saved_unix.floor()).ok();
            return Ok(Self {
                phase: Phase::Plan,
                last_flight: Some(report),
                ..Self::default()
            });
        }
        let mut carried = report.times;
        if carried.airborne {
            carried.flight_time += gap;
            carried.block_time += gap;
        }
        Ok(Self {
            phase,
            detector: if carried.airborne {
                FlightDetector::resumed_airborne()
            } else {
                FlightDetector::new()
            },
            log: FlightLog::resumed(carried),
            stamps: Stamps {
                off_block: report.off_block,
                takeoff: report.takeoff,
                landing: report.landing,
                on_block: report.on_block,
                takeoff_position: report.takeoff_position,
                landing_position: report.landing_position,
            },
            simulated: false,
            last_flight,
        })
    }
}

/// Der gesicherte Stand.
#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    format: u32,
    phase: String,
    /// Sekunden seit 1970 in UTC, als gesichert wurde.
    saved_unix: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flight: Option<SavedFlight>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_flight: Option<SavedFlight>,
}

/// Ein Flug im gesicherten Stand. Uhrzeiten sind Sekunden seit 1970 in UTC.
#[derive(Debug, Serialize, Deserialize)]
struct SavedFlight {
    block_s: f64,
    flight_s: f64,
    takeoffs: u32,
    landings: u32,
    flown_m: f64,
    moved_m: f64,
    airborne: bool,
    takeoff_unseen: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    off_block_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    takeoff_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    landing_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    on_block_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ended_unix: Option<f64>,
    /// Ort des ersten Abhebens: Breite und Länge in Grad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    takeoff_at: Option<[f64; 2]>,
    /// Ort des letzten Aufsetzens: Breite und Länge in Grad.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    landing_at: Option<[f64; 2]>,
}

impl From<FlightReport> for SavedFlight {
    fn from(report: FlightReport) -> Self {
        Self {
            block_s: report.times.block_time.as_secs_f64(),
            flight_s: report.times.flight_time.as_secs_f64(),
            takeoffs: report.times.takeoffs,
            landings: report.times.landings,
            flown_m: report.times.flown.as_m(),
            moved_m: report.times.moved.as_m(),
            airborne: report.times.airborne,
            takeoff_unseen: report.times.takeoff_unseen,
            off_block_unix: report.off_block.map(unix_seconds),
            takeoff_unix: report.takeoff.map(unix_seconds),
            landing_unix: report.landing.map(unix_seconds),
            on_block_unix: report.on_block.map(unix_seconds),
            ended_unix: report.ended.map(unix_seconds),
            takeoff_at: report
                .takeoff_position
                .map(|position| [position.lat(), position.lon()]),
            landing_at: report
                .landing_position
                .map(|position| [position.lat(), position.lon()]),
        }
    }
}

impl SavedFlight {
    fn report(&self) -> Result<FlightReport, CoreError> {
        let unreadable = |what: &str| CoreError::Snapshot {
            detail: format!("{what} nicht lesbar"),
        };
        let time = |seconds: f64, what: &str| {
            Duration::try_from_secs_f64(seconds).map_err(|_| unreadable(what))
        };
        let distance =
            |meters: f64, what: &str| Distance::from_m(meters).map_err(|_| unreadable(what));
        // Eine Uhrzeit, die sich nicht lesen lässt, fehlt; die Zeiten des
        // Flugs hängen nicht an ihr.
        let utc = |seconds: Option<f64>| seconds.and_then(|unix| utc_from_unix(unix.floor()).ok());
        Ok(FlightReport {
            times: FlightTimes {
                block_time: time(self.block_s, "Blockzeit")?,
                flight_time: time(self.flight_s, "Flugzeit")?,
                takeoffs: self.takeoffs,
                landings: self.landings,
                flown: distance(self.flown_m, "Flugstrecke")?,
                moved: distance(self.moved_m, "Strecke")?,
                airborne: self.airborne,
                takeoff_unseen: self.takeoff_unseen,
            },
            off_block: utc(self.off_block_unix),
            takeoff: utc(self.takeoff_unix),
            landing: utc(self.landing_unix),
            on_block: utc(self.on_block_unix),
            ended: utc(self.ended_unix),
            simulated: false,
            // Ein Ort, der sich nicht lesen lässt, fehlt.
            takeoff_position: self
                .takeoff_at
                .and_then(|[lat, lon]| LatLon::new(lat, lon).ok()),
            landing_position: self
                .landing_at
                .and_then(|[lat, lon]| LatLon::new(lat, lon).ok()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Phase;

    /// PHASE-006: Was jeder Bereich zeigt und was er bewusst nicht zeigt,
    /// nach der Tabelle im Implementierungsplan.
    #[test]
    fn phase_006_content_of_each_phase() {
        let plan = Phase::Plan.content();
        // Planen zeigt weder Datenleiste noch Direct-To, Nearest oder die
        // rote Meldung zur fehlenden Position.
        assert!(!plan.data_bar && !plan.guidance && !plan.next_zone);
        assert!(!plan.direct_to && !plan.position_notice);
        assert!(plan.route_editing && plan.planning_inputs && plan.navlog);
        assert!(plan.data_and_settings && plan.profile && !plan.flight_summary);
        // Die Seite Planung gibt es nur in der Planung (UX-010).
        assert!(plan.plan_page);
        assert!(!Phase::Fly.content().plan_page && !Phase::Debrief.content().plan_page);

        let fly = Phase::Fly.content();
        // Fliegen zeigt weder Routeneingabe noch Eingaben fürs Navlog,
        // Daten oder Einstellungen.
        assert!(!fly.route_editing && !fly.planning_inputs && !fly.data_and_settings);
        assert!(fly.data_bar && fly.guidance && fly.next_zone);
        assert!(fly.direct_to && fly.position_notice && fly.profile);
        // Das Navlog bleibt im Flug lesbar.
        assert!(fly.navlog && !fly.flight_summary);

        let debrief = Phase::Debrief.content();
        // Nach dem Flug: nichts aus Planen und Fliegen, dafür die Zeiten.
        assert!(debrief.flight_summary && debrief.data_and_settings);
        assert!(!debrief.data_bar && !debrief.guidance && !debrief.next_zone);
        assert!(!debrief.direct_to && !debrief.position_notice);
        // UX-031: Im Flug lässt sich die Route im Navlog ändern, jeder
        // Schritt mit „Rückgängig“; geplant wird dort nicht.
        assert!(fly.route_changes && !plan.route_changes && !debrief.route_changes);
        assert!(!debrief.route_editing && !debrief.planning_inputs);
        assert!(!debrief.navlog && !debrief.profile);
    }

    #[test]
    fn phase_001_codes_are_fixed() {
        for phase in Phase::ALL {
            assert_eq!(Phase::from_code(phase.code()), Some(phase));
        }
        assert_eq!(Phase::ALL.map(Phase::code), ["plan", "fly", "debrief"]);
        assert_eq!(Phase::from_code("flug"), None);
        assert_eq!(Phase::default(), Phase::Plan);
        assert_eq!(Phase::Debrief.to_string(), "Nachbereitung");
    }
}
