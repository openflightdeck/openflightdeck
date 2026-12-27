//! Verkehr im Kern (M8): Was ein Verkehrsempfänger sendet, wird hier zum
//! Verkehrsbild für Karte und Anzeige.
//!
//! Die App hält die Verbindung zum Empfänger und reicht durch, was ankommt:
//! GDL90-Datagramme mit `traffic.gdl90`, den NMEA-Strom eines FLARM mit
//! `traffic.nmea`. Gelesen und geführt wird es von `ofd-traffic`.
//!
//! Der Kern rechnet keine eigene Kollisionswarnung. Er zeigt, was der
//! Empfänger meldet, samt dessen Warnstufe, wenn er eine nennt.
//!
//! Der Kern zeichnet Verkehr nie auf und gibt ihn nicht weiter. Das gilt für
//! alle Ziele und ist die Bedingung dafür, dass Ziele mit `NoTrack` überhaupt
//! angezeigt werden dürfen (TRF-003).

use std::time::Duration;

use ofd_flight::PositionFix;
use ofd_geo::LatLon;
use ofd_traffic::nmea::LineBuffer;
use ofd_traffic::{
    OWN_POSITION_LIFETIME, ReceiverStatus, Reference, RelativeVertical, Target, Traffic,
    VerticalTrend,
};
use ofd_units::{AltitudeAmsl, Distance, Qnh, TrueCourse};
use serde_json::{Value, json};

use crate::mapstyle::label_text;

/// Der Empfänger für die Anzeige (TRF-005).
#[derive(Debug, Clone, PartialEq)]
pub struct TrafficStatus {
    /// In den letzten fünf Sekunden kam etwas vom Empfänger.
    pub connected: bool,
    /// Wie lange er schon stumm ist, wenn er es ist.
    pub silent_for: Option<Duration>,
    /// Name des Geräts, wenn es sich vorstellt.
    pub name: Option<String>,
    /// Ob der Empfänger eine eigene Position hat; `None`, wenn er es nicht
    /// sagt.
    pub gps_valid: Option<bool>,
    /// Die eigene Position auf der Karte stammt vom Empfänger (TRF-006).
    pub position_from_receiver: bool,
    /// Zahl der Ziele.
    pub targets: usize,
    /// Das nächste Ziel, von dem nur die Entfernung bekannt ist, mit seiner
    /// relativen Höhe. Es lässt sich nicht auf die Karte setzen.
    pub nearest_undirected: Option<(Distance, Option<RelativeVertical>)>,
    /// Höchste Warnstufe unter den Zielen: 0 keine, 1 bis 3 steigend
    /// dringend. Sie stammt vom Empfänger.
    pub alarm_level: u8,
}

impl TrafficStatus {
    /// Der Empfänger in einer Zeile, wie sie in der Flugansicht steht
    /// (TRF-005): wer er ist und wie viele Ziele er meldet, oder seit wann
    /// er stumm ist.
    #[must_use]
    pub fn line(&self) -> String {
        let name = self.name.as_deref().unwrap_or("Empfänger");
        if let Some(silent) = self.silent_for {
            let since = match silent.as_secs() {
                seconds @ 0..120 => format!("{seconds} s"),
                seconds => format!("{} min", seconds / 60),
            };
            return format!("Verkehr: {name} stumm seit {since}");
        }
        let mut line = match self.targets {
            0 => format!("Verkehr: {name}, kein Ziel"),
            1 => format!("Verkehr: {name}, 1 Ziel"),
            count => format!("Verkehr: {name}, {count} Ziele"),
        };
        if let Some((distance, vertical)) = self.nearest_undirected {
            let nm = format!("{:.1}", distance.as_nm()).replace('.', ",");
            line.push_str(&format!(", ohne Richtung in {nm} NM"));
            if let Some(vertical) = vertical {
                line.push_str(&format!(" {vertical}"));
            }
        }
        if self.gps_valid == Some(false) {
            line.push_str(", Empfänger ohne Position");
        }
        line
    }
}

/// Antwort auf `traffic.describe`: das Verkehrsbild (TRF-004).
#[derive(Debug, Clone, PartialEq)]
pub struct TrafficPicture {
    /// Der Empfänger in Kürze.
    pub status: TrafficStatus,
    /// Der Empfänger im Einzelnen.
    pub receiver: ReceiverStatus,
    /// Die Ziele, das nächste zuerst.
    pub targets: Vec<Target>,
}

/// Was der Kern vom Gerät weiß, um die Lücken des Empfängers zu füllen.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct OwnState {
    /// Die eigene Position, wie die Karte sie zeigt.
    pub position: Option<LatLon>,
    /// Die eigene Höhe über dem Meer.
    pub altitude: Option<AltitudeAmsl>,
    /// Das QNH, mit dem gerechnet wird.
    pub qnh: Option<Qnh>,
}

/// Der Empfänger im Kern.
#[derive(Debug, Default)]
pub(crate) struct Receiver {
    picture: Traffic,
    lines: LineBuffer,
    /// Zeitpunkt der letzten Position des Empfängers, die zur eigenen
    /// Position wurde.
    last_fix: Option<Duration>,
    /// Die letzte Höhe vom Empfänger des Geräts.
    device_altitude: Option<(AltitudeAmsl, Duration)>,
}

impl Receiver {
    /// Liest ein GDL90-Datagramm.
    pub fn ingest_gdl90(&mut self, datagram: &[u8], now: Duration) {
        // Abgelehnte Rahmen zählt das Verkehrsbild; sie stehen im Zustand
        // des Empfängers.
        let _ = self.picture.ingest_gdl90(datagram, now);
    }

    /// Liest ein Stück aus dem NMEA-Strom; Zeilen dürfen über mehrere
    /// Stücke gehen.
    pub fn ingest_nmea(&mut self, bytes: &[u8], now: Duration) {
        for line in self.lines.push(bytes) {
            // Wie bei GDL90: Abgelehntes wird gezählt.
            let _ = self.picture.ingest_nmea(&line, now);
        }
    }

    /// Vergisst Empfänger und Ziele, etwa wenn die Verbindung getrennt
    /// wird.
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Merkt sich die Höhe vom Empfänger des Geräts.
    pub fn note_device_altitude(&mut self, altitude: Option<AltitudeAmsl>, time: Duration) {
        if let Some(altitude) = altitude {
            self.device_altitude = Some((altitude, time));
        }
    }

    /// Ob die Position des Empfängers zum Zeitpunkt `now` gilt und damit
    /// der des Geräts vorgeht (TRF-006).
    pub fn leads(&self, now: Duration) -> bool {
        self.last_fix
            .is_some_and(|last| now.saturating_sub(last) < OWN_POSITION_LIFETIME)
    }

    /// Die nächste Position des Empfängers, die zur eigenen Position wird,
    /// wenn es eine neue gibt.
    ///
    /// Genommen wird sie nur, wenn der Empfänger ihre Genauigkeit nennt:
    /// Ohne sie könnte die Anzeige nicht sagen, wie gut die Position ist.
    /// Nennt er seine Höhe nicht über dem Meer, gilt die Höhe vom Gerät.
    pub fn next_fix(&mut self, now: Duration) -> Option<PositionFix> {
        let fix = self.newest_fix(now)?;
        if self.last_fix.is_some_and(|last| fix.time <= last) {
            return None;
        }
        self.last_fix = Some(fix.time);
        Some(fix)
    }

    /// Die Position, die der Empfänger zum Zeitpunkt `now` nennt, ohne
    /// dass sie zur eigenen Position wird. So sieht der Kern, während die
    /// Simulation läuft, ob sich das Flugzeug wirklich bewegt (UX-040).
    pub fn newest_fix(&self, now: Duration) -> Option<PositionFix> {
        let fix = self.picture.receiver_fix(now)?;
        let horizontal_accuracy = fix.horizontal_accuracy?;
        let time = now.saturating_sub(fix.age);
        let device_altitude = self
            .device_altitude
            .filter(|(_, seen)| now.saturating_sub(*seen) < OWN_POSITION_LIFETIME)
            .map(|(altitude, _)| altitude);
        Some(PositionFix {
            position: fix.position,
            gnss_altitude: fix.altitude.or(device_altitude),
            track: fix.track,
            ground_speed: fix.ground_speed,
            horizontal_accuracy,
            time,
        })
    }

    /// Ob je etwas vom Empfänger kam.
    pub fn heard(&self, now: Duration) -> bool {
        self.picture.status(now).last_heard.is_some()
    }

    fn reference(&self, own: &OwnState, now: Duration) -> Reference {
        let receiver = self.picture.reference(now);
        Reference {
            position: receiver.position.or(own.position),
            pressure_altitude: receiver.pressure_altitude,
            altitude: receiver.altitude.or(own.altitude),
            qnh: own.qnh,
        }
    }

    /// Die Ziele, das nächste zuerst.
    pub fn targets(&self, own: &OwnState, now: Duration) -> Vec<Target> {
        self.picture.targets(&self.reference(own, now), now)
    }

    /// Der Empfänger für die Anzeige; `None`, solange nie etwas von einem
    /// Empfänger kam.
    pub fn status(&self, targets: &[Target], now: Duration) -> Option<TrafficStatus> {
        let receiver = self.picture.status(now);
        let last_heard = receiver.last_heard?;
        let nearest_undirected = targets
            .iter()
            .filter(|target| target.position.is_none())
            .filter_map(|target| Some((target.distance?, target.relative_vertical)))
            .min_by(|a, b| a.0.as_m().total_cmp(&b.0.as_m()));
        Some(TrafficStatus {
            connected: receiver.connected,
            silent_for: (!receiver.connected).then_some(last_heard),
            name: receiver.name,
            gps_valid: receiver.gps_valid,
            position_from_receiver: self.leads(now),
            targets: targets.len(),
            nearest_undirected,
            alarm_level: targets
                .iter()
                .map(|target| target.alarm_level)
                .max()
                .unwrap_or(0),
        })
    }

    /// Das Verkehrsbild; `None`, solange nie etwas von einem Empfänger kam.
    pub fn picture(&self, own: &OwnState, now: Duration) -> Option<TrafficPicture> {
        let targets = self.targets(own, now);
        Some(TrafficPicture {
            status: self.status(&targets, now)?,
            receiver: self.picture.status(now),
            targets,
        })
    }
}

/// Die relative Höhe eines Ziels als Text: auf 100 ft gerundet mit
/// Vorzeichen, mit `≈` davor, wenn sie geschätzt ist, und mit einem Pfeil
/// dahinter, wenn das Ziel steigt oder sinkt. Leer, wenn sie nicht bekannt
/// ist (TRF-007).
///
/// So steht sie in Listen. Auf der Karte steht sie in den Zeichen, die die
/// Schrift der Karte mitbringt, siehe [`label_text`].
#[must_use]
pub fn height_label(target: &Target) -> String {
    let Some(relative) = target.relative_vertical else {
        return String::new();
    };
    let estimate = if target.vertical_is_estimate {
        "≈"
    } else {
        ""
    };
    let trend = match target.trend {
        VerticalTrend::Climbing => " ↑",
        VerticalTrend::Descending => " ↓",
        VerticalTrend::Level | VerticalTrend::Unknown => "",
    };
    format!("{estimate}{relative}{trend}")
}

/// Die Ziele als Punkte der Art `traffic` für das GeoJSON der Karte
/// (TRF-007). Ziele ohne Ort stehen nicht darin.
///
/// Jeder Punkt nennt `has_track` und `track` für die Richtung des Symbols,
/// `height` als Text der relativen Höhe (leer, wenn sie nicht bekannt ist),
/// `name` (leer bei Zielen ohne Kennung und mit `NoTrack`), `alarm` als
/// Warnstufe des Empfängers und `on_ground`. Beide Texte enthalten nur
/// Zeichen, die die Schrift der Karte mitbringt.
pub(crate) fn traffic_features(targets: &[Target]) -> Vec<Value> {
    targets
        .iter()
        .filter_map(|target| {
            let position = target.position?;
            Some(json!({
                "type": "Feature",
                "geometry": {
                    "type": "Point",
                    "coordinates": [position.lon(), position.lat()],
                },
                "properties": {
                    "kind": "traffic",
                    "has_track": target.track.is_some(),
                    "track": target.track.map_or(0.0, TrueCourse::as_degrees),
                    "height": label_text(&height_label(target)),
                    "name": label_text(target.label.as_deref().unwrap_or_default()),
                    "alarm": target.alarm_level,
                    "on_ground": target.on_ground,
                },
            }))
        })
        .collect()
}
