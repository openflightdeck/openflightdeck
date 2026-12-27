//! Warnungen über die Zeit: Vorausschau je Fix, Stufen halten, quittieren.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use ofd_geo::{GeoError, LatLon, TerrainModel, VerticalLimit, direct};
use ofd_navdata::{Airspace, AirspaceCrossing, Source, UtcTime};
use ofd_units::{AltitudeAmsl, Distance, Qnh, Speed, TrueCourse};

use crate::category::{AlertLevel, highest_level};
use crate::settings::AlertSettings;
use crate::vertical::{VerticalAssessment, VerticalFit, assess_vertical};

/// So lange bleibt eine Stufe mindestens stehen, nachdem ihre Bedingung
/// entfallen ist. Hochgestuft wird sofort, heruntergestuft erst danach;
/// das verhindert Flackern, wenn der Kurs entlang einer Grenze pendelt.
pub const HOLD: Duration = Duration::from_secs(10);

/// So lange nach dem letzten Anlass merkt sich der Monitor einen Luftraum.
/// Kehrt der Anlass vorher zurück, bleibt eine Quittung gültig; danach ist
/// es eine neue Warnung.
pub const REARM: Duration = Duration::from_secs(300);

/// Frühestens nach dieser Zeit ertönt für denselben Luftraum wieder ein Ton.
pub const SOUND_REPEAT: Duration = Duration::from_secs(60);

/// Kommt so lange kein Fix, gilt die Überwachung als unterbrochen.
pub const STALE: Duration = Duration::from_secs(3);

/// Unter dieser Geschwindigkeit über Grund in Knoten gibt es keine
/// Vorausschau: Der Kurs über Grund ist dann nicht verlässlich.
pub const MIN_SPEED_KT: f64 = 5.0;

/// Ab dieser Geschwindigkeit über Grund in Knoten gilt schon ein einzelner
/// Fix als Bewegung. Darunter muss die Bewegung [`START_HOLD`] lang
/// anhalten, bevor die Vorausschau beginnt (ALR-011).
pub const SURE_SPEED_KT: f64 = 15.0;

/// So lange muss das Flugzeug aus dem Stand mindestens [`MIN_SPEED_KT`]
/// schnell sein, bevor die Vorausschau beginnt, solange es langsamer als
/// [`SURE_SPEED_KT`] ist. Ein Ausreißer der Ortung im Stand dauert einen
/// oder zwei Fixe; Rollen dauert länger.
pub const START_HOLD: Duration = Duration::from_secs(3);

/// Zeitraum, über den die Steig- oder Sinkrate bestimmt wird.
const RATE_WINDOW: Duration = Duration::from_secs(10);
/// Kürzester Zeitraum, aus dem eine Rate bestimmt wird.
const RATE_MIN_SPAN: Duration = Duration::from_secs(4);

/// Was der Monitor je Fix erfährt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Observation {
    /// Zeitpunkt des Fixes auf der monotonen Uhr der App.
    pub time: Duration,
    /// Ort.
    pub position: LatLon,
    /// Kurs über Grund, wenn der Empfänger ihn nennt.
    pub track: Option<TrueCourse>,
    /// Geschwindigkeit über Grund, wenn der Empfänger sie nennt.
    pub ground_speed: Option<Speed>,
    /// Höhe über dem Meer aus dem Satellitenempfänger.
    pub altitude: Option<AltitudeAmsl>,
    /// QNH, wenn der Pilot eines gesetzt hat.
    pub qnh: Option<Qnh>,
    /// Uhrzeit, für befristete Lufträume. Ohne Uhrzeit gilt jeder Luftraum
    /// als gültig; das ist die vorsichtige Seite.
    pub utc: Option<UtcTime>,
}

/// Die Linie der Vorausschau: von der Position entlang des Kurses über
/// Grund, so weit das Flugzeug bis zur Schwelle für einen Hinweis kommt.
/// `None` ohne Kurs, ohne Geschwindigkeit und unter [`MIN_SPEED_KT`].
///
/// Mit dieser Linie fragt die aufrufende Schicht die Navigationsdaten
/// (`NavStore::airspaces_along`) und gibt das Ergebnis an
/// [`AlertMonitor::update`].
pub fn lookahead_line(
    observation: &Observation,
    settings: &AlertSettings,
) -> Result<Option<[LatLon; 2]>, GeoError> {
    let (Some(track), Some(speed)) = (observation.track, observation.ground_speed) else {
        return Ok(None);
    };
    if speed.as_kt() < MIN_SPEED_KT {
        return Ok(None);
    }
    let reach = speed.distance_in(settings.notice());
    let ahead = direct(observation.position, track, reach)?;
    Ok(Some([observation.position, ahead]))
}

/// Warum gerade nicht überwacht wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standby {
    /// Es kam noch kein Fix, oder der letzte ist älter als [`STALE`].
    NoFix,
    /// Das Flugzeug steht oder rollt langsamer als [`MIN_SPEED_KT`], oder
    /// der Empfänger nennt keinen Kurs.
    Stationary,
}

/// Ob der Monitor gerade Lufträume überwacht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Monitoring {
    /// Die Vorausschau läuft.
    Active,
    /// Es wird nicht überwacht.
    Standby(Standby),
}

/// Eine Warnung, wie die Anzeige sie zeigt.
#[derive(Debug, Clone, PartialEq)]
pub struct Alert {
    /// Der Luftraum mit Grenzen und Herkunft.
    pub airspace: Arc<Airspace>,
    /// Die Stufe.
    pub level: AlertLevel,
    /// Ob der Pilot die Warnung in dieser Stufe quittiert hat. Eine
    /// quittierte Warnung bleibt sichtbar, aber unauffällig und ohne Ton.
    pub acknowledged: bool,
    /// Ob das Flugzeug seitlich schon innerhalb der Grenze ist.
    pub inside: bool,
    /// Zeit bis zum seitlichen Eintritt auf dem jetzigen Kurs; null, wenn
    /// das Flugzeug schon innerhalb ist. `None`, solange die Warnung nur
    /// noch gehalten wird, weil der Kurs gerade am Luftraum vorbeiführt.
    pub time_to_entry: Option<Duration>,
    /// Strecke bis zum seitlichen Eintritt.
    pub distance_to_entry: Option<Distance>,
    /// Ort des seitlichen Eintritts.
    pub entry: Option<LatLon>,
    /// Die Höhe gegen die Grenzen des Luftraums; `None`, solange die
    /// Warnung nur noch gehalten wird.
    pub vertical: Option<VerticalAssessment>,
}

/// Was die Vorausschau in einem Takt für einen Luftraum ergibt.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Raw {
    level: AlertLevel,
    inside: bool,
    time: Duration,
    distance: Distance,
    entry: LatLon,
    vertical: VerticalAssessment,
}

/// Was sich der Monitor zu einem Luftraum merkt.
#[derive(Debug, Clone)]
struct Entry {
    source: Source,
    record_id: String,
    airspace: Arc<Airspace>,
    /// Die Stufe, die die Anzeige zeigt.
    shown: Option<AlertLevel>,
    /// Ergebnis des letzten Takts.
    raw: Option<Raw>,
    /// Seit wann die gerechnete Stufe unter der gezeigten liegt.
    lower_since: Option<Duration>,
    /// Wann zuletzt ein Anlass bestand.
    last_seen: Duration,
    /// Bis zu welcher Stufe der Pilot quittiert hat.
    acknowledged: Option<AlertLevel>,
    last_sound: Option<Duration>,
}

impl Entry {
    fn matches(&self, airspace: &Airspace) -> bool {
        self.source == airspace.origin.source && self.record_id == airspace.origin.record_id
    }

    fn quiet_at(&self, level: AlertLevel) -> bool {
        self.acknowledged.is_some_and(|up_to| level <= up_to)
    }
}

/// Überwacht die Lufträume voraus und führt die Warnungen über die Zeit.
#[derive(Debug, Clone)]
pub struct AlertMonitor {
    settings: AlertSettings,
    entries: Vec<Entry>,
    /// Höhen der letzten Sekunden, für die Steig- und Sinkrate.
    altitudes: VecDeque<(Duration, f64)>,
    last_update: Option<Duration>,
    /// Ob der letzte Fix für eine Vorausschau taugte.
    moving: bool,
    /// Seit wann jeder Fix einen Kurs und mindestens [`MIN_SPEED_KT`]
    /// nennt.
    fast_since: Option<Duration>,
    /// Wann zuletzt ein Fix für eine Vorausschau taugte.
    last_moving: Option<Duration>,
    /// Ob beim nächsten Takt mit Vorausschau die Lufträume, in denen das
    /// Flugzeug steht, als bekannt gelten.
    known_on_start: bool,
    sounds: u64,
}

impl Default for AlertMonitor {
    fn default() -> Self {
        Self::new(AlertSettings::DEFAULT)
    }
}

impl AlertMonitor {
    /// Ein Monitor ohne Warnungen.
    #[must_use]
    pub fn new(settings: AlertSettings) -> Self {
        Self {
            settings,
            entries: Vec::new(),
            altitudes: VecDeque::new(),
            last_update: None,
            moving: false,
            fast_since: None,
            last_moving: None,
            known_on_start: true,
            sounds: 0,
        }
    }

    /// Die Schwellen.
    #[must_use]
    pub fn settings(&self) -> &AlertSettings {
        &self.settings
    }

    /// Setzt neue Schwellen. Sie gelten ab dem nächsten Fix; Quittungen
    /// bleiben bestehen.
    pub fn set_settings(&mut self, settings: AlertSettings) {
        self.settings = settings;
    }

    /// Verwirft alle Warnungen und Quittungen, etwa wenn die Quelle der
    /// Position wechselt oder neue Navigationsdaten geladen sind.
    pub fn reset(&mut self) {
        *self = Self {
            sounds: self.sounds,
            ..Self::new(self.settings)
        };
    }

    /// Nimmt einen Fix an und rechnet die Warnungen neu.
    ///
    /// `crossings` sind die Lufträume, deren seitliche Grenze die Linie aus
    /// [`lookahead_line`] für genau diese Beobachtung kreuzt oder enthält;
    /// ohne Linie eine leere Liste. `terrain` liefert die Geländehöhe für
    /// Grenzen über Grund.
    ///
    /// Ein Fix, der älter ist als der letzte, wird übergangen.
    pub fn update(
        &mut self,
        observation: &Observation,
        crossings: &[AirspaceCrossing],
        terrain: &dyn TerrainModel,
    ) {
        let now = observation.time;
        if let Some(last) = self.last_update {
            if now < last {
                return;
            }
            if now - last > STALE {
                // Nach einer Lücke gilt nichts mehr als gehalten.
                self.interrupt();
            }
        }
        self.last_update = Some(now);
        let rate = self.vertical_speed(now, observation.altitude);

        let speed = observation
            .ground_speed
            .filter(|speed| speed.as_kt() >= MIN_SPEED_KT);
        let (Some(speed), Some(_)) = (speed, observation.track) else {
            self.fast_since = None;
            self.stand(now);
            return;
        };
        if !self.under_way(now, speed) {
            self.stand(now);
            return;
        }
        let starting = std::mem::take(&mut self.known_on_start);
        self.moving = true;
        self.last_moving = Some(now);

        for entry in &mut self.entries {
            entry.raw = None;
        }
        for crossing in crossings {
            let airspace = &crossing.airspace;
            let Some(cap) = highest_level(airspace) else {
                continue;
            };
            if observation
                .utc
                .is_some_and(|utc| !airspace.is_valid_at(utc))
            {
                continue;
            }
            let Some(raw) = evaluate(
                crossing,
                cap,
                speed,
                observation,
                rate,
                &self.settings,
                terrain,
            ) else {
                continue;
            };
            let index = match self.entries.iter().position(|e| e.matches(airspace)) {
                Some(index) => index,
                None => {
                    self.entries.push(Entry {
                        source: airspace.origin.source,
                        record_id: airspace.origin.record_id.clone(),
                        airspace: Arc::clone(airspace),
                        shown: None,
                        raw: None,
                        lower_since: None,
                        last_seen: now,
                        acknowledged: None,
                        last_sound: None,
                    });
                    self.entries.len() - 1
                }
            };
            let Some(entry) = self.entries.get_mut(index) else {
                continue;
            };
            // Derselbe Luftraum kann nach neuen Daten andere Grenzen haben.
            entry.airspace = Arc::clone(airspace);
            entry.raw = Some(raw);
            entry.last_seen = now;
            if starting && raw.inside {
                // Wer in einem Luftraum losrollt oder die App darin
                // startet, kennt ihn.
                entry.acknowledged = Some(AlertLevel::Warning);
            }
        }

        for entry in &mut self.entries {
            let computed = entry.raw.map(|raw| raw.level);
            if computed > entry.shown {
                entry.shown = computed;
                entry.lower_since = None;
                let unheard = entry
                    .last_sound
                    .is_none_or(|last| now.saturating_sub(last) >= SOUND_REPEAT);
                if computed == Some(AlertLevel::Warning)
                    && !entry.quiet_at(AlertLevel::Warning)
                    && unheard
                {
                    entry.last_sound = Some(now);
                    self.sounds += 1;
                }
            } else if computed == entry.shown {
                entry.lower_since = None;
            } else {
                let since = *entry.lower_since.get_or_insert(now);
                if now.saturating_sub(since) >= HOLD {
                    entry.shown = computed;
                    entry.lower_since = None;
                }
            }
        }
        self.forget(now);
    }

    /// Ob ein Fix mit Kurs und mindestens [`MIN_SPEED_KT`] als Bewegung
    /// gilt (ALR-011). Im Stand nennt der Empfänger für einzelne Fixe ein
    /// paar Knoten; das ist kein Rollen. Ab [`SURE_SPEED_KT`] zählt jeder
    /// Fix sofort, ebenso, wenn die Vorausschau eben noch lief. Sonst muss
    /// die Bewegung [`START_HOLD`] lang anhalten.
    fn under_way(&mut self, now: Duration, speed: Speed) -> bool {
        let since = *self.fast_since.get_or_insert(now);
        speed.as_kt() >= SURE_SPEED_KT
            || self
                .last_moving
                .is_some_and(|last| now.saturating_sub(last) <= STALE)
            || now.saturating_sub(since) >= START_HOLD
    }

    /// Der Fix taugt nicht für eine Vorausschau: Das Flugzeug steht, oder
    /// der Empfänger nennt keinen Kurs.
    fn stand(&mut self, now: Duration) {
        self.moving = false;
        self.known_on_start = true;
        self.interrupt();
        self.forget(now);
    }

    /// Beendet alles Gehaltene: Was die Anzeige zeigt, muss der nächste
    /// Takt neu begründen. Quittungen bleiben.
    fn interrupt(&mut self) {
        self.altitudes.clear();
        for entry in &mut self.entries {
            entry.shown = None;
            entry.raw = None;
            entry.lower_since = None;
        }
    }

    /// Vergisst Lufträume, für die seit [`REARM`] kein Anlass mehr bestand.
    fn forget(&mut self, now: Duration) {
        self.entries.retain(|entry| {
            entry.shown.is_some()
                || entry.raw.is_some()
                || now.saturating_sub(entry.last_seen) < REARM
        });
    }

    /// Steig- oder Sinkrate in Fuß je Minute aus den Höhen der letzten
    /// Sekunden.
    fn vertical_speed(&mut self, now: Duration, altitude: Option<AltitudeAmsl>) -> Option<f64> {
        let Some(altitude) = altitude else {
            self.altitudes.clear();
            return None;
        };
        self.altitudes.push_back((now, altitude.as_ft()));
        while self
            .altitudes
            .front()
            .is_some_and(|(time, _)| now.saturating_sub(*time) > RATE_WINDOW)
        {
            self.altitudes.pop_front();
        }
        let (first_time, first_feet) = *self.altitudes.front()?;
        let span = now.saturating_sub(first_time);
        if span < RATE_MIN_SPAN {
            return None;
        }
        Some((altitude.as_ft() - first_feet) / span.as_secs_f64() * 60.0)
    }

    /// Ob zum Zeitpunkt `now` überwacht wird.
    #[must_use]
    pub fn monitoring(&self, now: Duration) -> Monitoring {
        match self.last_update {
            None => Monitoring::Standby(Standby::NoFix),
            Some(last) if now.saturating_sub(last) > STALE => Monitoring::Standby(Standby::NoFix),
            Some(_) if !self.moving => Monitoring::Standby(Standby::Stationary),
            Some(_) => Monitoring::Active,
        }
    }

    /// Die Warnungen zum Zeitpunkt `now`: zuerst die nicht quittierten, die
    /// höchste Stufe und der früheste Eintritt vorn. Leer, wenn nicht
    /// überwacht wird.
    #[must_use]
    pub fn alerts(&self, now: Duration) -> Vec<Alert> {
        if self.monitoring(now) != Monitoring::Active {
            return Vec::new();
        }
        let elapsed = self
            .last_update
            .map_or(Duration::ZERO, |last| now.saturating_sub(last));
        let mut alerts: Vec<Alert> = self
            .entries
            .iter()
            .filter_map(|entry| {
                let level = entry.shown?;
                Some(Alert {
                    airspace: Arc::clone(&entry.airspace),
                    level,
                    acknowledged: entry.quiet_at(level),
                    inside: entry.raw.is_some_and(|raw| raw.inside),
                    time_to_entry: entry.raw.map(|raw| raw.time.saturating_sub(elapsed)),
                    distance_to_entry: entry.raw.map(|raw| raw.distance),
                    entry: entry.raw.map(|raw| raw.entry),
                    vertical: entry.raw.map(|raw| raw.vertical),
                })
            })
            .collect();
        alerts.sort_by(|a, b| {
            a.acknowledged
                .cmp(&b.acknowledged)
                .then(b.level.cmp(&a.level))
                .then_with(|| {
                    let time = |alert: &Alert| alert.time_to_entry.unwrap_or(Duration::MAX);
                    time(a).cmp(&time(b))
                })
                .then_with(|| a.airspace.name.cmp(&b.airspace.name))
                .then_with(|| {
                    a.airspace
                        .origin
                        .record_id
                        .cmp(&b.airspace.origin.record_id)
                })
        });
        alerts
    }

    /// Quittiert die Warnung vor dem Luftraum mit dieser Herkunft, oder mit
    /// `None` alle Warnungen, die gerade gezeigt werden. Liefert, wie viele
    /// Warnungen dadurch quittiert wurden.
    ///
    /// Quittiert wird die Stufe, die gerade gezeigt wird. Steigt die
    /// Warnung danach in eine höhere Stufe, meldet sie sich wieder; eine
    /// quittierte Warnung der höchsten Stufe bleibt still, bis für den
    /// Luftraum [`REARM`] lang kein Anlass mehr bestand.
    pub fn acknowledge(&mut self, airspace: Option<(Source, &str)>) -> usize {
        let mut count = 0;
        for entry in &mut self.entries {
            let wanted = airspace.is_none_or(|(source, record_id)| {
                entry.source == source && entry.record_id == record_id
            });
            let Some(level) = entry.shown.filter(|_| wanted) else {
                continue;
            };
            if !entry.quiet_at(level) {
                entry.acknowledged = Some(level);
                count += 1;
            }
        }
        count
    }

    /// Zählt, wie oft bisher ein Ton fällig wurde. Die Oberfläche spielt
    /// einen Ton, wenn sich der Wert ändert.
    #[must_use]
    pub fn sounds(&self) -> u64 {
        self.sounds
    }
}

/// Ob eine der Grenzen über Grund gilt.
fn needs_terrain(airspace: &Airspace) -> bool {
    let vertical = airspace.shape.vertical();
    matches!(vertical.lower(), VerticalLimit::Agl(_))
        || matches!(vertical.upper(), VerticalLimit::Agl(_))
}

/// Die Vorausschau für einen Luftraum: der Abschnitt der Linie mit der
/// höchsten Stufe, bei gleicher Stufe der früheste.
fn evaluate(
    crossing: &AirspaceCrossing,
    cap: AlertLevel,
    speed: Speed,
    observation: &Observation,
    rate: Option<f64>,
    settings: &AlertSettings,
    terrain: &dyn TerrainModel,
) -> Option<Raw> {
    let airspace = &crossing.airspace;
    let agl = needs_terrain(airspace);
    let mut best: Option<Raw> = None;
    for traversal in &crossing.traversals {
        // Beginnt der Abschnitt nicht an der Grenze, liegt die Position
        // schon innerhalb.
        let inside = !traversal.entry.crosses_boundary;
        let (distance, entry) = if inside {
            (Distance::ZERO, observation.position)
        } else {
            (traversal.entry.distance, traversal.entry.position)
        };
        let Ok(time) = speed.time_for(distance) else {
            continue;
        };
        if time > settings.notice() {
            continue;
        }
        let ground = if agl { terrain.elevation(entry) } else { None };
        let vertical = assess_vertical(
            airspace.shape.vertical(),
            observation.altitude,
            rate,
            settings.vertical_margin(),
            observation.qnh,
            ground,
        );
        let by_time = if time <= settings.warning() {
            AlertLevel::Warning
        } else if time <= settings.caution() {
            AlertLevel::Caution
        } else {
            AlertLevel::Notice
        };
        let level = match vertical.fit {
            VerticalFit::Clear => continue,
            // Nur knapp oder nicht sicher: höchstens Vorsicht.
            VerticalFit::Near => by_time.min(AlertLevel::Caution),
            VerticalFit::Within => by_time,
        }
        .min(cap);
        let candidate = Raw {
            level,
            inside,
            time,
            distance,
            entry,
            vertical,
        };
        let better = best.is_none_or(|current| {
            candidate.level > current.level
                || (candidate.level == current.level && candidate.time < current.time)
        });
        if better {
            best = Some(candidate);
        }
    }
    best
}
