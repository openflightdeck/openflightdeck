//! Das Verkehrsbild: Aus den Meldungen eines Empfängers werden Ziele mit
//! Entfernung, Richtung und relativer Höhe zum eigenen Flugzeug.
//!
//! [`Traffic`] hält den Stand im Arbeitsspeicher und nirgends sonst. Ein
//! Ziel, das der Empfänger zehn Sekunden nicht mehr meldet, verschwindet.
//!
//! # Ziele mit `NoTrack`
//!
//! FLARM kennzeichnet Ziele, deren Besitzer nicht verfolgt werden wollen.
//! Die Regel dazu verbietet, ihre Daten zu speichern oder an jemanden
//! weiterzugeben, der sich nicht an dieselbe Regel hält. Hier heißt das:
//! Ein solches Ziel wird wie jedes andere gezeigt, denn es ist Verkehr, dem
//! man ausweichen muss, aber ohne Kennung und Rufzeichen, und
//! [`Target::no_track`] sagt jedem, der Ziele aufzeichnen wollte, dass er
//! dieses auslassen muss.

use std::collections::BTreeMap;
use std::time::Duration;

use ofd_geo::LatLon;
use ofd_units::{AltitudeAmsl, Distance, FlightLevel, Qnh, Speed, TrueCourse};

use crate::error::{Gdl90Error, NmeaError};
use crate::gdl90::{
    self, DeviceInfo, Direction, GeometricAltitudeReport, Heartbeat, Message, TargetReport,
};
use crate::nmea::{
    self, FlarmGps, FlarmIdKind, FlarmStatus, FlarmTarget, RelativePosition, Sentence,
};
use crate::relative::RelativeVertical;

/// So lange nach seiner letzten Meldung gilt ein Ziel noch.
pub const TARGET_LIFETIME: Duration = Duration::from_secs(10);

/// So lange nach ihrer letzten Meldung gilt die eigene Position des
/// Empfängers als aktuell.
pub const OWN_POSITION_LIFETIME: Duration = Duration::from_secs(3);

/// So lange nach seinem letzten Lebenszeichen gilt der Empfänger als
/// verbunden. Lebenszeichen kommen einmal je Sekunde.
pub const RECEIVER_TIMEOUT: Duration = Duration::from_secs(5);

/// Mehr Ziele hält das Verkehrsbild nicht; weitere werden gezählt und
/// verworfen.
pub const MAX_TARGETS: usize = 512;

/// Ab diesem Steigen oder Sinken zeigt ein Ziel einen Pfeil, wie bei
/// Verkehrsanzeigen üblich: 500 ft/min.
const TREND_THRESHOLD_MPS: f64 = 500.0 * ofd_units::METERS_PER_FOOT / 60.0;

/// Woher ein Ziel stammt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetSource {
    /// Aus GDL90 (ADS-B, bei Stratux auch FLARM und OGN).
    Gdl90,
    /// Aus den NMEA-Sätzen eines FLARM.
    Flarm,
}

/// Ob ein Ziel steigt oder sinkt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VerticalTrend {
    /// Steigt mit mehr als 500 ft/min.
    Climbing,
    /// Sinkt mit mehr als 500 ft/min.
    Descending,
    /// Weder noch.
    Level,
    /// Nicht bekannt.
    Unknown,
}

/// Das eigene Flugzeug, auf das sich Entfernung und relative Höhe der
/// Ziele beziehen.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reference {
    /// Die eigene Position.
    pub position: Option<LatLon>,
    /// Die eigene Druckhöhe, wenn der Empfänger sie misst. Mit ihr ist die
    /// relative Höhe zu Zielen aus GDL90 genau, weil beide Werte denselben
    /// Bezug haben.
    pub pressure_altitude: Option<FlightLevel>,
    /// Die eigene Höhe über dem Meer, etwa vom GPS.
    pub altitude: Option<AltitudeAmsl>,
    /// Das QNH. Zusammen mit [`Reference::altitude`] der Ersatz, wenn die
    /// eigene Druckhöhe fehlt; die relative Höhe ist dann geschätzt.
    pub qnh: Option<Qnh>,
}

/// Ein Ziel, wie es angezeigt wird.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// Woher es stammt.
    pub source: TargetSource,
    /// Rufzeichen oder, wenn es keines gibt, die Adresse in
    /// Hexadezimalziffern. `None` bei Zielen mit `NoTrack` und bei Zielen
    /// ohne Kennung.
    pub label: Option<String>,
    /// Art des Luftfahrzeugs als Klartext, wenn bekannt.
    pub kind: Option<&'static str>,
    /// Wo es ist; `None`, wenn nur die Entfernung bekannt ist oder die
    /// eigene Position fehlt, auf die sich seine Lage bezieht.
    pub position: Option<LatLon>,
    /// Entfernung zum eigenen Flugzeug.
    pub distance: Option<Distance>,
    /// Rechtweisende Peilung vom eigenen Flugzeug zum Ziel.
    pub bearing: Option<TrueCourse>,
    /// Wie viel höher (positiv) oder tiefer es ist.
    pub relative_vertical: Option<RelativeVertical>,
    /// Die relative Höhe ist geschätzt: aus der Druckhöhe des Ziels, dem
    /// QNH und der eigenen GPS-Höhe statt aus zwei Druckhöhen.
    pub vertical_is_estimate: bool,
    /// Steigt oder sinkt es.
    pub trend: VerticalTrend,
    /// Kurs über Grund, rechtweisend.
    pub track: Option<TrueCourse>,
    /// Geschwindigkeit über Grund.
    pub ground_speed: Option<Speed>,
    /// Warnstufe des Empfängers: 0 keine, 1 bis 3 steigend dringend.
    pub alarm_level: u8,
    /// Das Ziel meldet sich als am Boden.
    pub on_ground: bool,
    /// Der Besitzer will nicht verfolgt werden: nicht aufzeichnen, nicht
    /// weitergeben.
    pub no_track: bool,
    /// Wie lange die letzte Meldung her ist.
    pub age: Duration,
}

/// Die eigene Position, wie der Empfänger sie meldet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ReceiverFix {
    /// Die Position.
    pub position: LatLon,
    /// Die Druckhöhe, wenn der Empfänger sie misst.
    pub pressure_altitude: Option<FlightLevel>,
    /// Die Höhe über dem Meer. `None`, wenn der Empfänger nur die Höhe
    /// über dem Ellipsoid sendet; umgerechnet wird sie nicht.
    pub altitude: Option<AltitudeAmsl>,
    /// Geschwindigkeit über Grund.
    pub ground_speed: Option<Speed>,
    /// Kurs über Grund, rechtweisend.
    pub track: Option<TrueCourse>,
    /// Waagerechte Genauigkeit (95 %), wenn der Empfänger sie nennt.
    pub horizontal_accuracy: Option<Distance>,
    /// Wie lange die Meldung her ist.
    pub age: Duration,
}

/// Zustand des Empfängers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReceiverStatus {
    /// In den letzten fünf Sekunden kam ein Lebenszeichen oder ein Satz.
    pub connected: bool,
    /// Wie lange das letzte Lebenszeichen her ist; `None`, wenn nie eines
    /// kam.
    pub last_heard: Option<Duration>,
    /// Name des Geräts, wenn es sich vorstellt.
    pub name: Option<String>,
    /// Der Empfänger hat eine eigene Position; `None`, wenn er es nicht
    /// sagt.
    pub gps_valid: Option<bool>,
    /// Zustand des FLARM, wenn eines angeschlossen ist.
    pub flarm: Option<FlarmStatus>,
    /// Zahl der Ziele im Verkehrsbild.
    pub targets: usize,
    /// Gelesene Meldungen und Sätze seit dem Start.
    pub messages: u64,
    /// Abgelehnte Rahmen und Sätze seit dem Start.
    pub rejected: u64,
    /// Ziele, die verworfen wurden, weil das Verkehrsbild voll war.
    pub dropped_targets: u64,
}

/// Wie ein Ziel im Verkehrsbild geführt wird. Dieselbe ICAO-Adresse aus
/// GDL90 und aus FLARM ist dasselbe Ziel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Icao(u32),
    Flarm(u32),
    /// Andere Adressarten aus GDL90, mit ihrer Art.
    Other(u8, u32),
    /// Ein FLARM-Ziel ohne Kennung. Es gibt höchstens eines; das jüngste
    /// zählt.
    Anonymous,
}

#[derive(Debug, Clone)]
struct Entry {
    source: TargetSource,
    address: Option<u32>,
    callsign: Option<String>,
    kind: Option<&'static str>,
    /// Absolute Position (GDL90).
    position: Option<LatLon>,
    /// Lage zum eigenen Flugzeug (FLARM) und dessen Position beim Empfang,
    /// wenn der Empfänger sie kannte.
    offset: Option<(RelativePosition, Option<LatLon>)>,
    pressure_altitude: Option<FlightLevel>,
    relative_vertical: Option<RelativeVertical>,
    track: Option<TrueCourse>,
    ground_speed: Option<Speed>,
    vertical_speed: Option<Speed>,
    alarm_level: u8,
    on_ground: bool,
    no_track: bool,
    seen: Duration,
}

#[derive(Debug, Clone, Copy)]
struct OwnPosition {
    position: LatLon,
    ground_speed: Option<Speed>,
    track: Option<TrueCourse>,
    horizontal_accuracy: Option<Distance>,
    seen: Duration,
}

/// Das Verkehrsbild eines Empfängers.
#[derive(Debug, Clone, Default)]
pub struct Traffic {
    targets: BTreeMap<Key, Entry>,
    own_address: Option<u32>,
    own_position: Option<OwnPosition>,
    own_pressure_altitude: Option<(FlightLevel, Duration)>,
    own_altitude: Option<(AltitudeAmsl, Duration)>,
    own_geometric: Option<(GeometricAltitudeReport, Duration)>,
    device: Option<DeviceInfo>,
    heartbeat: Option<Heartbeat>,
    flarm: Option<(FlarmStatus, Duration)>,
    last_heard: Option<Duration>,
    messages: u64,
    rejected: u64,
    dropped_targets: u64,
}

fn fresh(seen: Duration, now: Duration, lifetime: Duration) -> bool {
    now.saturating_sub(seen) <= lifetime
}

impl Traffic {
    /// Ein leeres Verkehrsbild.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Nimmt ein GDL90-Datagramm auf. `now` ist der Zeitpunkt des Empfangs
    /// auf der monotonen Uhr der App. Zurück kommen die Fehler der Rahmen,
    /// die sich nicht lesen ließen.
    pub fn ingest_gdl90(&mut self, datagram: &[u8], now: Duration) -> Vec<Gdl90Error> {
        let mut errors = Vec::new();
        for result in gdl90::decode_datagram(datagram) {
            match result {
                Ok(message) => {
                    self.messages += 1;
                    self.last_heard = Some(now);
                    self.apply_gdl90(message, now);
                }
                Err(error) => {
                    self.rejected += 1;
                    errors.push(error);
                }
            }
        }
        self.expire(now);
        errors
    }

    fn apply_gdl90(&mut self, message: Message, now: Duration) {
        match message {
            Message::Heartbeat(heartbeat) => self.heartbeat = Some(heartbeat),
            Message::Device(device) => self.device = Some(device),
            Message::Ownship(report) => {
                if report.address != 0 {
                    self.own_address = Some(report.address);
                }
                if let Some(level) = report.pressure_altitude {
                    self.own_pressure_altitude = Some((level, now));
                }
                if let Some(position) = report.position {
                    self.own_position = Some(OwnPosition {
                        position,
                        ground_speed: report.ground_speed,
                        track: true_track(report.direction),
                        horizontal_accuracy: report.horizontal_accuracy(),
                        seen: now,
                    });
                }
            }
            Message::OwnshipGeometricAltitude(report) => {
                self.own_geometric = Some((report, now));
            }
            Message::Traffic(report) => self.apply_report(report, now),
            Message::Other { .. } => {}
        }
    }

    fn apply_report(&mut self, report: TargetReport, now: Duration) {
        let key = if report.address_kind.is_icao() {
            Key::Icao(report.address)
        } else {
            Key::Other(address_kind_code(report.address_kind), report.address)
        };
        let entry = Entry {
            source: TargetSource::Gdl90,
            address: Some(report.address),
            kind: gdl90::emitter_category_name(report.emitter_category),
            position: report.position,
            offset: None,
            pressure_altitude: report.pressure_altitude,
            relative_vertical: None,
            track: true_track(report.direction),
            ground_speed: report.ground_speed,
            vertical_speed: report.vertical_speed,
            alarm_level: u8::from(report.alert),
            on_ground: !report.airborne,
            no_track: false,
            seen: now,
            callsign: report.callsign,
        };
        self.insert(key, entry);
    }

    /// Nimmt einen NMEA-Satz auf. `now` ist der Zeitpunkt des Empfangs auf
    /// der monotonen Uhr der App.
    ///
    /// # Errors
    ///
    /// [`NmeaError`], wenn sich der Satz nicht lesen ließ. Das
    /// Verkehrsbild bleibt dann, wie es war.
    pub fn ingest_nmea(&mut self, line: &str, now: Duration) -> Result<(), NmeaError> {
        let sentence = match nmea::parse_sentence(line) {
            Ok(sentence) => sentence,
            Err(error) => {
                self.rejected += 1;
                return Err(error);
            }
        };
        self.messages += 1;
        self.last_heard = Some(now);
        match sentence {
            Sentence::Target(target) => self.apply_flarm(target, now),
            Sentence::Status(status) => self.flarm = Some((status, now)),
            Sentence::PressureAltitude(level) => self.own_pressure_altitude = Some((level, now)),
            Sentence::Gga(Some(fix)) => {
                if let Some(altitude) = fix.altitude {
                    self.own_altitude = Some((altitude, now));
                }
                let previous = self.own_position.filter(|own| own.position == fix.position);
                self.own_position = Some(OwnPosition {
                    position: fix.position,
                    // `GGA` kennt keine Bewegung; die aus `RMC` zur selben
                    // Position bleibt.
                    ground_speed: previous.and_then(|own| own.ground_speed),
                    track: previous.and_then(|own| own.track),
                    horizontal_accuracy: None,
                    seen: now,
                });
            }
            Sentence::Rmc(Some(fix)) => {
                self.own_position = Some(OwnPosition {
                    position: fix.position,
                    ground_speed: fix.ground_speed,
                    track: fix.track,
                    horizontal_accuracy: None,
                    seen: now,
                });
            }
            Sentence::Gga(None) | Sentence::Rmc(None) | Sentence::Other => {}
        }
        self.expire(now);
        Ok(())
    }

    fn apply_flarm(&mut self, target: FlarmTarget, now: Duration) {
        let key = match target.id {
            Some(id) if id.kind == Some(FlarmIdKind::Icao) => Key::Icao(id.address),
            Some(id) => Key::Flarm(id.address),
            None => Key::Anonymous,
        };
        let origin = self
            .own_position
            .filter(|own| fresh(own.seen, now, OWN_POSITION_LIFETIME))
            .map(|own| own.position);
        let entry = Entry {
            source: TargetSource::Flarm,
            address: target.id.map(|id| id.address),
            callsign: None,
            kind: nmea::aircraft_type_name(target.aircraft_type)
                .filter(|_| target.aircraft_type != 0x0A),
            position: None,
            offset: Some((target.position, origin)),
            pressure_altitude: None,
            relative_vertical: Some(target.relative_vertical),
            track: target.track,
            ground_speed: target.ground_speed,
            vertical_speed: target.climb_rate,
            alarm_level: target.alarm_level,
            on_ground: false,
            no_track: target.no_track,
            seen: now,
        };
        self.insert(key, entry);
    }

    fn insert(&mut self, key: Key, entry: Entry) {
        if self.targets.len() >= MAX_TARGETS && !self.targets.contains_key(&key) {
            self.dropped_targets += 1;
            return;
        }
        self.targets.insert(key, entry);
    }

    /// Entfernt Ziele, die länger als [`TARGET_LIFETIME`] nicht gemeldet
    /// wurden.
    pub fn expire(&mut self, now: Duration) {
        self.targets
            .retain(|_, entry| fresh(entry.seen, now, TARGET_LIFETIME));
    }

    /// Vergisst alles, etwa wenn der Empfänger getrennt wird.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Die eigene Position, wie der Empfänger sie meldet; `None`, wenn er
    /// seit drei Sekunden keine gemeldet hat.
    #[must_use]
    pub fn receiver_fix(&self, now: Duration) -> Option<ReceiverFix> {
        let own = self
            .own_position
            .filter(|own| fresh(own.seen, now, OWN_POSITION_LIFETIME))?;
        let current = |seen: Duration| fresh(seen, now, OWN_POSITION_LIFETIME);
        // Die geometrische Höhe aus GDL90 ist nur dann eine Höhe über dem
        // Meer, wenn das Gerät es sagt.
        let geometric_msl = self
            .own_geometric
            .filter(|(report, seen)| current(*seen) && !report.vertical_warning)
            .filter(|_| {
                self.device
                    .as_ref()
                    .is_some_and(|device| device.geometric_altitude_is_msl)
            })
            .and_then(|(report, _)| AltitudeAmsl::from_ft(report.altitude.as_ft()).ok());
        let altitude = self
            .own_altitude
            .filter(|(_, seen)| current(*seen))
            .map(|(altitude, _)| altitude)
            .or(geometric_msl);
        Some(ReceiverFix {
            position: own.position,
            pressure_altitude: self
                .own_pressure_altitude
                .filter(|(_, seen)| current(*seen))
                .map(|(level, _)| level),
            altitude,
            ground_speed: own.ground_speed,
            track: own.track,
            horizontal_accuracy: own.horizontal_accuracy,
            age: now.saturating_sub(own.seen),
        })
    }

    /// Der Bezug für Entfernung und relative Höhe, soweit der Empfänger
    /// ihn selbst liefert. Wer mehr weiß (QNH, Höhe vom GPS des Geräts),
    /// ergänzt es.
    #[must_use]
    pub fn reference(&self, now: Duration) -> Reference {
        let fix = self.receiver_fix(now);
        Reference {
            position: fix.map(|fix| fix.position),
            pressure_altitude: fix.and_then(|fix| fix.pressure_altitude),
            altitude: fix.and_then(|fix| fix.altitude),
            qnh: None,
        }
    }

    /// Zustand des Empfängers.
    #[must_use]
    pub fn status(&self, now: Duration) -> ReceiverStatus {
        let flarm = self
            .flarm
            .filter(|(_, seen)| fresh(*seen, now, RECEIVER_TIMEOUT))
            .map(|(status, _)| status);
        let gps_valid = self
            .heartbeat
            .map(|heartbeat| heartbeat.gps_position_valid)
            .or(flarm.map(|status| status.gps != FlarmGps::None));
        ReceiverStatus {
            connected: self
                .last_heard
                .is_some_and(|seen| fresh(seen, now, RECEIVER_TIMEOUT)),
            last_heard: self.last_heard.map(|seen| now.saturating_sub(seen)),
            name: self
                .device
                .as_ref()
                .map(|device| {
                    if device.long_name.is_empty() {
                        device.name.clone()
                    } else {
                        device.long_name.clone()
                    }
                })
                .filter(|name| !name.is_empty()),
            gps_valid,
            flarm,
            targets: self
                .targets
                .values()
                .filter(|entry| fresh(entry.seen, now, TARGET_LIFETIME))
                .count(),
            messages: self.messages,
            rejected: self.rejected,
            dropped_targets: self.dropped_targets,
        }
    }

    /// Die Ziele zum Zeitpunkt `now`, bezogen auf `reference`, das nächste
    /// zuerst; Ziele ohne Entfernung am Ende.
    ///
    /// Das eigene Flugzeug ist nicht dabei, wenn der Empfänger dessen
    /// ICAO-Adresse kennt. Geraten wird das nicht: Ein Ziel am eigenen Ort
    /// mit fremder Adresse bleibt ein Ziel.
    #[must_use]
    pub fn targets(&self, reference: &Reference, now: Duration) -> Vec<Target> {
        let mut targets: Vec<Target> = self
            .targets
            .iter()
            .filter(|(_, entry)| fresh(entry.seen, now, TARGET_LIFETIME))
            .filter(|(key, _)| match (key, self.own_address) {
                (Key::Icao(address), Some(own)) => *address != own,
                _ => true,
            })
            .map(|(_, entry)| view(entry, reference, now))
            .collect();
        targets.sort_by(|a, b| {
            let distance = |target: &Target| target.distance.map_or(f64::INFINITY, Distance::as_m);
            distance(a)
                .total_cmp(&distance(b))
                .then_with(|| a.label.cmp(&b.label))
        });
        targets
    }
}

fn true_track(direction: Option<Direction>) -> Option<TrueCourse> {
    match direction {
        Some(Direction::TrueTrack(course)) => Some(course),
        // Ein Steuerkurs ist kein Kurs über Grund; als Flugrichtung wird er
        // nicht ausgegeben.
        Some(Direction::TrueHeading(_) | Direction::MagneticHeading(_)) | None => None,
    }
}

fn address_kind_code(kind: gdl90::AddressKind) -> u8 {
    match kind {
        gdl90::AddressKind::AdsbIcao => 0,
        gdl90::AddressKind::AdsbSelfAssigned => 1,
        gdl90::AddressKind::TisbIcao => 2,
        gdl90::AddressKind::TisbTrackFile => 3,
        gdl90::AddressKind::SurfaceVehicle => 4,
        gdl90::AddressKind::GroundStation => 5,
        gdl90::AddressKind::Reserved(code) => code,
    }
}

/// Der Punkt, der von `origin` um `north` und `east` versetzt liegt.
fn offset_position(origin: LatLon, north: Distance, east: Distance) -> Option<LatLon> {
    let distance = Distance::from_m(north.as_m().hypot(east.as_m())).ok()?;
    if distance.as_m() < 0.01 {
        return Some(origin);
    }
    let degrees = east
        .as_m()
        .atan2(north.as_m())
        .to_degrees()
        .rem_euclid(360.0);
    ofd_geo::direct(origin, TrueCourse::from_degrees(degrees).ok()?, distance).ok()
}

fn view(entry: &Entry, reference: &Reference, now: Duration) -> Target {
    let mut position = entry.position;
    let mut distance = None;
    let mut bearing = None;
    match entry.offset {
        Some((RelativePosition::Offset { north, east }, origin)) => {
            // Die Lage bezieht sich auf das FLARM, also auf das eigene
            // Flugzeug: Entfernung und Peilung gelten auch ohne Position.
            distance = Distance::from_m(north.as_m().hypot(east.as_m())).ok();
            bearing = (distance.is_some_and(|d| d.as_m() >= 0.01))
                .then(|| {
                    east.as_m()
                        .atan2(north.as_m())
                        .to_degrees()
                        .rem_euclid(360.0)
                })
                .and_then(|degrees| TrueCourse::from_degrees(degrees).ok());
            position = origin
                .or(reference.position)
                .and_then(|origin| offset_position(origin, north, east));
        }
        Some((RelativePosition::DistanceOnly(estimated), _)) => distance = Some(estimated),
        None => {
            if let (Some(own), Some(target)) = (reference.position, entry.position)
                && let Ok(line) = ofd_geo::inverse(own, target)
            {
                distance = Some(line.distance);
                bearing = Some(line.initial_course);
            }
        }
    }

    let (relative_vertical, vertical_is_estimate) = match entry.relative_vertical {
        Some(relative) => (Some(relative), false),
        None => relative_from_pressure(entry.pressure_altitude, reference),
    };
    let trend = match entry.vertical_speed.map(Speed::as_mps) {
        Some(rate) if rate > TREND_THRESHOLD_MPS => VerticalTrend::Climbing,
        Some(rate) if rate < -TREND_THRESHOLD_MPS => VerticalTrend::Descending,
        Some(_) => VerticalTrend::Level,
        None => VerticalTrend::Unknown,
    };
    let label = if entry.no_track {
        None
    } else {
        entry
            .callsign
            .clone()
            .or_else(|| entry.address.map(|address| format!("{address:06X}")))
    };
    Target {
        source: entry.source,
        label,
        kind: entry.kind,
        position,
        distance,
        bearing,
        relative_vertical,
        vertical_is_estimate,
        trend,
        track: entry.track,
        ground_speed: entry.ground_speed,
        alarm_level: entry.alarm_level,
        on_ground: entry.on_ground,
        no_track: entry.no_track,
        age: now.saturating_sub(entry.seen),
    }
}

/// Die relative Höhe eines Ziels mit Druckhöhe: genau aus zwei Druckhöhen,
/// sonst geschätzt über das QNH gegen die eigene Höhe über dem Meer.
fn relative_from_pressure(
    target: Option<FlightLevel>,
    reference: &Reference,
) -> (Option<RelativeVertical>, bool) {
    let Some(target) = target else {
        return (None, false);
    };
    if let Some(own) = reference.pressure_altitude {
        let feet = target.as_pressure_altitude_ft() - own.as_pressure_altitude_ft();
        return (RelativeVertical::from_ft(feet), false);
    }
    if let (Some(own), Some(qnh)) = (reference.altitude, reference.qnh) {
        let feet = target.to_amsl(qnh).as_ft() - own.as_ft();
        return (RelativeVertical::from_ft(feet), true);
    }
    (None, false)
}
