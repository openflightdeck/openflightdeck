//! Die NMEA-Sätze eines FLARM lesen: Verkehr (`PFLAA`), Zustand und
//! dringendste Warnung (`PFLAU`), Druckhöhe (`PGRMZ`) und die eigene
//! Position (`GGA`, `RMC`).
//!
//! Ein FLARM sendet einmal je Sekunde einen Satz `PFLAU` und je Ziel einen
//! Satz `PFLAA`. Die Angaben zu einem Ziel sind relativ zum eigenen
//! Flugzeug: Meter nach Nord, nach Ost und nach oben. Stratux gibt
//! dieselben Sätze über TCP aus.
//!
//! Ziele, deren Besitzer nicht verfolgt werden will, tragen das Kennzeichen
//! `NoTrack`. Was das heißt, steht bei [`crate::Traffic`].

use ofd_geo::LatLon;
use ofd_units::{AltitudeAmsl, Distance, FlightLevel, Speed, TrueCourse};

use crate::error::NmeaError;
use crate::relative::RelativeVertical;

/// Länger ist kein Satz. NMEA erlaubt 82 Zeichen; manche Geräte halten
/// sich nicht daran.
pub const MAX_SENTENCE_BYTES: usize = 256;

/// Wie die Kennung eines FLARM-Ziels zu lesen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlarmIdKind {
    /// Zufällig gewählt und wechselnd.
    Random,
    /// ICAO-Adresse des Luftfahrzeugs.
    Icao,
    /// Feste Kennung des FLARM-Geräts.
    Flarm,
}

/// Die Kennung eines FLARM-Ziels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlarmId {
    /// Art der Kennung; `None`, wenn der Satz sie nicht nennt.
    pub kind: Option<FlarmIdKind>,
    /// Die Kennung, 24 Bit.
    pub address: u32,
}

/// Wo ein FLARM-Ziel relativ zum eigenen Flugzeug ist.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RelativePosition {
    /// Meter nach Nord und nach Ost (rechtweisend), negativ nach Süd und
    /// West.
    Offset {
        /// Nach Nord.
        north: Distance,
        /// Nach Ost.
        east: Distance,
    },
    /// Nur die geschätzte Entfernung ist bekannt, die Richtung nicht: ein
    /// Ziel, das nur über seinen Transponder gehört wird.
    DistanceOnly(Distance),
}

/// Ein Ziel aus `PFLAA`.
#[derive(Debug, Clone, PartialEq)]
pub struct FlarmTarget {
    /// Warnstufe, 0 (keine) bis 3 (Zusammenstoß in weniger als 9 s).
    pub alarm_level: u8,
    /// Die Lage zum eigenen Flugzeug.
    pub position: RelativePosition,
    /// Höhe über (positiv) oder unter (negativ) dem eigenen Flugzeug.
    pub relative_vertical: RelativeVertical,
    /// Die Kennung; `None`, wenn der Satz keine nennt.
    pub id: Option<FlarmId>,
    /// Kurs über Grund; `None`, wenn nicht gesendet.
    pub track: Option<TrueCourse>,
    /// Geschwindigkeit über Grund; `None`, wenn nicht gesendet.
    pub ground_speed: Option<Speed>,
    /// Steigen (positiv) oder Sinken; `None`, wenn nicht gesendet.
    pub climb_rate: Option<Speed>,
    /// Art des Luftfahrzeugs nach der Tabelle von FLARM, 0 bis 15.
    pub aircraft_type: u8,
    /// Der Besitzer will nicht verfolgt werden.
    pub no_track: bool,
}

/// Zustand des GPS im FLARM.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FlarmGps {
    /// Keine Position.
    None,
    /// Position, am Boden.
    OnGround,
    /// Position, in der Luft.
    Airborne,
}

/// Zustand und dringendste Warnung aus `PFLAU`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlarmStatus {
    /// Zahl der Geräte, die gerade empfangen werden.
    pub received: u8,
    /// Das Gerät sendet.
    pub transmitting: bool,
    /// Zustand des GPS.
    pub gps: FlarmGps,
    /// Die Stromversorgung ist in Ordnung.
    pub power_ok: bool,
    /// Warnstufe der dringendsten Warnung, 0 bis 3.
    pub alarm_level: u8,
    /// Art der Warnung: 0 keine, 2 Luftfahrzeug, 3 Hindernis oder Zone,
    /// 4 Verkehrshinweis.
    pub alarm_type: u8,
    /// Richtung der Warnung relativ zum eigenen Kurs über Grund in Grad,
    /// −180 bis 180, positiv nach rechts.
    pub relative_bearing_deg: Option<f64>,
    /// Höhe der Warnung über oder unter dem eigenen Flugzeug.
    pub relative_vertical: Option<RelativeVertical>,
    /// Entfernung der Warnung.
    pub relative_distance: Option<Distance>,
}

/// Die eigene Position aus `GGA`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GgaFix {
    /// Die Position.
    pub position: LatLon,
    /// Die Höhe über dem Meer (über dem Geoid, wie das GPS sie rechnet).
    pub altitude: Option<AltitudeAmsl>,
    /// Zahl der genutzten Satelliten.
    pub satellites: Option<u8>,
    /// Waagerechte Verschlechterung der Genauigkeit (HDOP).
    pub hdop: Option<f64>,
}

/// Die eigene Position und Bewegung aus `RMC`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RmcFix {
    /// Die Position.
    pub position: LatLon,
    /// Geschwindigkeit über Grund.
    pub ground_speed: Option<Speed>,
    /// Kurs über Grund, rechtweisend.
    pub track: Option<TrueCourse>,
}

/// Ein gelesener Satz.
#[derive(Debug, Clone, PartialEq)]
pub enum Sentence {
    /// Ein Ziel.
    Target(FlarmTarget),
    /// Zustand des FLARM.
    Status(FlarmStatus),
    /// Die eigene Druckhöhe, bezogen auf 1013,25 hPa.
    PressureAltitude(FlightLevel),
    /// Die eigene Position mit Höhe; `None`, wenn das GPS keine hat.
    Gga(Option<GgaFix>),
    /// Die eigene Position mit Bewegung; `None`, wenn das GPS keine hat.
    Rmc(Option<RmcFix>),
    /// Ein Satz, der hier nicht ausgewertet wird.
    Other,
}

/// Prüft Aufbau und Prüfsumme eines Satzes und gibt seine Felder zurück,
/// das erste ist der Name des Satzes.
fn fields(line: &str) -> Result<Vec<&str>, NmeaError> {
    let line = line.trim_end_matches(['\r', '\n']);
    if line.len() > MAX_SENTENCE_BYTES {
        return Err(NmeaError::TooLong);
    }
    let body = line
        .strip_prefix('$')
        .or_else(|| line.strip_prefix('!'))
        .ok_or(NmeaError::NoStart)?;
    if !body.bytes().all(|b| (0x20..0x7F).contains(&b)) {
        return Err(NmeaError::InvalidCharacter);
    }
    let (data, checksum) = body.rsplit_once('*').ok_or(NmeaError::MissingChecksum)?;
    let expected = (checksum.len() == 2)
        .then(|| u8::from_str_radix(checksum, 16).ok())
        .flatten()
        .ok_or(NmeaError::MissingChecksum)?;
    let actual = data.bytes().fold(0, |sum, byte| sum ^ byte);
    if expected != actual {
        return Err(NmeaError::Checksum { expected, actual });
    }
    Ok(data.split(',').collect())
}

/// Die Prüfsumme eines Satzes anhängen. Gebraucht für Tests und für
/// nachgestellte Aufzeichnungen: `with_checksum("PFLAU,…")` ergibt
/// `$PFLAU,…*hh`.
#[must_use]
pub fn with_checksum(data: &str) -> String {
    let checksum = data.bytes().fold(0, |sum, byte| sum ^ byte);
    format!("${data}*{checksum:02X}")
}

/// Liest eine Zahl; `None`, wenn das Feld leer ist oder keine Zahl.
fn number(field: &str) -> Option<f64> {
    if field.is_empty()
        || field.len() > 12
        || !field
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'-' || b == b'.')
    {
        return None;
    }
    field.parse::<f64>().ok().filter(|value| value.is_finite())
}

/// Liest eine kleine ganze Zahl ohne Vorzeichen.
fn small(field: &str) -> Option<u8> {
    if field.is_empty() || field.len() > 3 || !field.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    field.parse().ok()
}

/// Liest eine Kennung aus sechs Hexadezimalziffern. Manche Geräte hängen
/// nach `!` einen Namen an; er wird nicht gelesen.
fn address(field: &str) -> Option<u32> {
    let hex = field.split('!').next()?;
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

struct Fields<'a> {
    sentence: &'static str,
    fields: &'a [&'a str],
}

impl<'a> Fields<'a> {
    fn get(&self, index: usize) -> &'a str {
        self.fields.get(index).copied().unwrap_or("")
    }

    fn error(&self, field: &'static str) -> NmeaError {
        NmeaError::Field {
            sentence: self.sentence,
            field,
        }
    }

    fn required(&self, index: usize, field: &'static str) -> Result<f64, NmeaError> {
        number(self.get(index)).ok_or_else(|| self.error(field))
    }

    fn level(&self, index: usize, field: &'static str) -> Result<u8, NmeaError> {
        small(self.get(index))
            .filter(|level| *level <= 3)
            .ok_or_else(|| self.error(field))
    }
}

fn meters(value: f64) -> Option<Distance> {
    Distance::from_m(value).ok()
}

fn parse_pflaa(fields: &[&str]) -> Result<FlarmTarget, NmeaError> {
    let f = Fields {
        sentence: "PFLAA",
        fields,
    };
    if fields.len() < 12 {
        return Err(f.error("Anzahl"));
    }
    let alarm_level = f.level(1, "AlarmLevel")?;
    let north = f.required(2, "RelativeNorth")?;
    let east = f.get(3);
    let position = if east.is_empty() {
        // Ohne Ost-Anteil ist das erste Feld die geschätzte Entfernung.
        RelativePosition::DistanceOnly(meters(north.abs()).ok_or_else(|| f.error("RelativeNorth"))?)
    } else {
        let east = number(east).ok_or_else(|| f.error("RelativeEast"))?;
        RelativePosition::Offset {
            north: meters(north).ok_or_else(|| f.error("RelativeNorth"))?,
            east: meters(east).ok_or_else(|| f.error("RelativeEast"))?,
        }
    };
    let relative_vertical = RelativeVertical::from_m(f.required(4, "RelativeVertical")?)
        .ok_or_else(|| f.error("RelativeVertical"))?;
    let id_kind = match f.get(5) {
        "0" => Some(FlarmIdKind::Random),
        "1" => Some(FlarmIdKind::Icao),
        "2" => Some(FlarmIdKind::Flarm),
        _ => None,
    };
    let id = address(f.get(6)).map(|address| FlarmId {
        kind: id_kind,
        address,
    });
    let track = number(f.get(7))
        .filter(|degrees| (0.0..=360.0).contains(degrees))
        .and_then(|degrees| TrueCourse::from_degrees(degrees % 360.0).ok());
    let ground_speed = number(f.get(9)).and_then(|mps| Speed::from_mps(mps).ok());
    let climb_rate = number(f.get(10)).and_then(|mps| Speed::from_mps(mps).ok());
    let aircraft_type = u8::from_str_radix(f.get(11), 16)
        .ok()
        .filter(|kind| *kind <= 0x0F && f.get(11).len() == 1)
        .ok_or_else(|| f.error("AcftType"))?;
    Ok(FlarmTarget {
        alarm_level,
        position,
        relative_vertical,
        id,
        track,
        ground_speed,
        climb_rate,
        aircraft_type,
        no_track: f.get(12) == "1",
    })
}

fn parse_pflau(fields: &[&str]) -> Result<FlarmStatus, NmeaError> {
    let f = Fields {
        sentence: "PFLAU",
        fields,
    };
    if fields.len() < 10 {
        return Err(f.error("Anzahl"));
    }
    let received = small(f.get(1)).ok_or_else(|| f.error("RX"))?;
    let gps = match f.get(3) {
        "0" => FlarmGps::None,
        "1" => FlarmGps::OnGround,
        "2" => FlarmGps::Airborne,
        _ => return Err(f.error("GPS")),
    };
    Ok(FlarmStatus {
        received,
        transmitting: f.get(2) == "1",
        gps,
        power_ok: f.get(4) == "1",
        alarm_level: f.level(5, "AlarmLevel")?,
        relative_bearing_deg: number(f.get(6)).filter(|degrees| degrees.abs() <= 180.0),
        alarm_type: u8::from_str_radix(f.get(7), 16)
            .ok()
            .filter(|_| f.get(7).len() <= 2)
            .ok_or_else(|| f.error("AlarmType"))?,
        relative_vertical: number(f.get(8)).and_then(RelativeVertical::from_m),
        relative_distance: number(f.get(9)).and_then(meters),
    })
}

/// Liest eine Breite oder Länge wie `4807.038,N` oder `01131.000,E`:
/// Grad, dann Minuten mit Nachkommastellen.
fn coordinate(value: &str, hemisphere: &str, degree_digits: usize) -> Option<f64> {
    let degrees = value.get(..degree_digits)?;
    if !degrees.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let degrees: f64 = degrees.parse().ok()?;
    let minutes = number(value.get(degree_digits..)?).filter(|m| (0.0..60.0).contains(m))?;
    let magnitude = degrees + minutes / 60.0;
    match (hemisphere, degree_digits) {
        ("N", 2) | ("E", 3) => Some(magnitude),
        ("S", 2) | ("W", 3) => Some(-magnitude),
        _ => None,
    }
}

fn position(lat: &str, ns: &str, lon: &str, ew: &str) -> Option<LatLon> {
    LatLon::new(coordinate(lat, ns, 2)?, coordinate(lon, ew, 3)?).ok()
}

fn parse_gga(fields: &[&str]) -> Option<GgaFix> {
    let get = |index: usize| fields.get(index).copied().unwrap_or("");
    // Güte 0 heißt: keine Position.
    if matches!(get(6), "" | "0") {
        return None;
    }
    let position = position(get(2), get(3), get(4), get(5))?;
    let altitude = (get(10) == "M")
        .then(|| number(get(9)))
        .flatten()
        .and_then(|m| AltitudeAmsl::from_m(m).ok());
    Some(GgaFix {
        position,
        altitude,
        satellites: small(get(7)),
        hdop: number(get(8)).filter(|hdop| *hdop >= 0.0),
    })
}

fn parse_rmc(fields: &[&str]) -> Option<RmcFix> {
    let get = |index: usize| fields.get(index).copied().unwrap_or("");
    // `A` heißt gültig, `V` Warnung.
    if get(2) != "A" {
        return None;
    }
    Some(RmcFix {
        position: position(get(3), get(4), get(5), get(6))?,
        ground_speed: number(get(7))
            .filter(|kt| *kt >= 0.0)
            .and_then(|kt| Speed::from_kt(kt).ok()),
        track: number(get(8))
            .filter(|degrees| (0.0..=360.0).contains(degrees))
            .and_then(|degrees| TrueCourse::from_degrees(degrees % 360.0).ok()),
    })
}

/// Liest einen NMEA-Satz.
///
/// # Errors
///
/// [`NmeaError`], wenn Aufbau oder Prüfsumme nicht stimmen oder einem
/// Satz von FLARM ein Pflichtfeld fehlt.
pub fn parse_sentence(line: &str) -> Result<Sentence, NmeaError> {
    let fields = fields(line)?;
    let name = fields.first().copied().unwrap_or("");
    match name {
        "PFLAA" => parse_pflaa(&fields).map(Sentence::Target),
        "PFLAU" => parse_pflau(&fields).map(Sentence::Status),
        "PGRMZ" => {
            let error = NmeaError::Field {
                sentence: "PGRMZ",
                field: "Value",
            };
            let get = |index: usize| fields.get(index).copied().unwrap_or("");
            let feet = match (number(get(1)), get(2)) {
                (Some(value), "F" | "f") => value,
                (Some(value), "M" | "m") => value / ofd_units::METERS_PER_FOOT,
                _ => return Err(error),
            };
            FlightLevel::from_pressure_altitude_ft(feet)
                .map(Sentence::PressureAltitude)
                .map_err(|_| error)
        }
        // Der Absender (GP, GN, GL, GA) spielt keine Rolle.
        _ if name.len() == 5 && name.ends_with("GGA") => Ok(Sentence::Gga(parse_gga(&fields))),
        _ if name.len() == 5 && name.ends_with("RMC") => Ok(Sentence::Rmc(parse_rmc(&fields))),
        _ => Ok(Sentence::Other),
    }
}

/// Sammelt Bytes aus einem Datenstrom und gibt vollständige Zeilen heraus.
/// Überlange Zeilen werden verworfen.
#[derive(Debug, Default)]
pub struct LineBuffer {
    pending: Vec<u8>,
    discarding: bool,
}

impl LineBuffer {
    /// Ein leerer Puffer.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Nimmt Bytes auf und gibt die Zeilen zurück, die damit vollständig
    /// sind, ohne Zeilenende. Leere Zeilen fallen weg.
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        let mut lines = Vec::new();
        for &byte in bytes {
            if byte == b'\n' {
                if !self.discarding && !self.pending.is_empty() {
                    let line = String::from_utf8_lossy(&self.pending);
                    let line = line.trim_end_matches('\r');
                    if !line.is_empty() {
                        lines.push(line.to_owned());
                    }
                }
                self.pending.clear();
                self.discarding = false;
            } else if !self.discarding {
                if self.pending.len() >= MAX_SENTENCE_BYTES {
                    self.pending.clear();
                    self.discarding = true;
                } else {
                    self.pending.push(byte);
                }
            }
        }
        lines
    }
}

/// Die Art eines Luftfahrzeugs nach der Tabelle von FLARM als Klartext.
/// `None` für nicht vergebene Werte.
#[must_use]
pub fn aircraft_type_name(aircraft_type: u8) -> Option<&'static str> {
    Some(match aircraft_type {
        1 => "Segelflugzeug oder Motorsegler",
        2 => "Schleppflugzeug",
        3 => "Hubschrauber",
        4 => "Fallschirmspringer",
        5 => "Absetzflugzeug",
        6 => "Hängegleiter",
        7 => "Gleitschirm",
        8 => "Flugzeug mit Kolbenmotor",
        9 => "Flugzeug mit Strahl- oder Turbopropantrieb",
        0xA => "unbekannt",
        0xB => "Ballon",
        0xC => "Luftschiff",
        0xD => "unbemanntes Luftfahrzeug",
        0xF => "Hindernis",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        FlarmGps, FlarmIdKind, LineBuffer, RelativePosition, Sentence, parse_sentence,
        with_checksum,
    };
    use crate::error::NmeaError;

    fn target(data: &str) -> super::FlarmTarget {
        match parse_sentence(&with_checksum(data)) {
            Ok(Sentence::Target(target)) => target,
            other => panic!("{data}: {other:?}"),
        }
    }

    /// TRF-002: `PFLAA` mit relativer Lage und relativer Höhe mit
    /// Vorzeichen: negativ heißt, das Ziel ist tiefer.
    #[test]
    fn trf_002_pflaa_relative_position_and_signed_height() {
        let lower = target("PFLAA,0,-1234,1234,-220,2,DD8F12,180,,30,-1.4,1");
        assert_eq!(lower.alarm_level, 0);
        let RelativePosition::Offset { north, east } = lower.position else {
            panic!("Lage erwartet");
        };
        assert_eq!((north.as_m(), east.as_m()), (-1234.0, 1234.0));
        assert_eq!(lower.relative_vertical.as_m(), -220.0);
        assert!((lower.relative_vertical.as_ft() + 721.78).abs() < 0.01);
        let id = lower.id.unwrap();
        assert_eq!(id.kind, Some(FlarmIdKind::Flarm));
        assert_eq!(id.address, 0x00DD_8F12);
        assert_eq!(lower.track.unwrap().as_degrees(), 180.0);
        assert_eq!(lower.ground_speed.unwrap().as_mps(), 30.0);
        assert_eq!(lower.climb_rate.unwrap().as_mps(), -1.4);
        assert_eq!(lower.aircraft_type, 1);
        assert!(!lower.no_track);

        let higher = target("PFLAA,2,500,-300,85,1,3D1234,270,,55,2.5,8,0,1,-62.5");
        assert_eq!(higher.alarm_level, 2);
        assert_eq!(higher.relative_vertical.as_m(), 85.0);
        assert_eq!(higher.id.unwrap().kind, Some(FlarmIdKind::Icao));
        assert_eq!(higher.aircraft_type, 8);
        assert!(!higher.no_track);
    }

    /// TRF-002: Ein Ziel ohne Richtung nennt nur die Entfernung; Kurs und
    /// Kennung dürfen fehlen.
    #[test]
    fn trf_002_pflaa_without_direction() {
        let transponder = target("PFLAA,0,2500,,310,1,4B1A2C,,,,,A");
        assert_eq!(
            transponder.position,
            RelativePosition::DistanceOnly(ofd_units::Distance::from_m(2500.0).unwrap())
        );
        assert_eq!(transponder.relative_vertical.as_m(), 310.0);
        assert_eq!(transponder.track, None);
        assert_eq!(transponder.ground_speed, None);
        assert_eq!(transponder.climb_rate, None);
        assert_eq!(transponder.aircraft_type, 0xA);

        let anonymous = target("PFLAA,0,100,200,10,,,90,,20,0.0,7");
        assert_eq!(anonymous.id, None);
    }

    /// TRF-003: Das Kennzeichen `NoTrack` wird gelesen.
    #[test]
    fn trf_003_no_track_flag_is_read() {
        assert!(target("PFLAA,0,100,200,10,2,DD8F12,90,,20,0.0,1,1").no_track);
        assert!(!target("PFLAA,0,100,200,10,2,DD8F12,90,,20,0.0,1,0").no_track);
        // Ältere Geräte senden das Feld nicht.
        assert!(!target("PFLAA,0,100,200,10,2,DD8F12,90,,20,0.0,1").no_track);
    }

    /// TRF-002: `PFLAU` mit Zustand und dringendster Warnung.
    #[test]
    fn trf_002_pflau_status_and_alarm() {
        let Ok(Sentence::Status(quiet)) = parse_sentence(&with_checksum("PFLAU,3,1,2,1,0,,0,,,"))
        else {
            panic!("Zustand erwartet");
        };
        assert_eq!(quiet.received, 3);
        assert!(quiet.transmitting && quiet.power_ok);
        assert_eq!(quiet.gps, FlarmGps::Airborne);
        assert_eq!(quiet.alarm_level, 0);
        assert_eq!(quiet.relative_bearing_deg, None);
        assert_eq!(quiet.relative_vertical, None);
        assert_eq!(quiet.relative_distance, None);

        let Ok(Sentence::Status(alarm)) =
            parse_sentence(&with_checksum("PFLAU,2,1,2,1,2,-30,2,-32,755,DD8F12"))
        else {
            panic!("Zustand erwartet");
        };
        assert_eq!(alarm.alarm_level, 2);
        assert_eq!(alarm.alarm_type, 2);
        assert_eq!(alarm.relative_bearing_deg, Some(-30.0));
        assert_eq!(alarm.relative_vertical.unwrap().as_m(), -32.0);
        assert_eq!(alarm.relative_distance.unwrap().as_m(), 755.0);

        let Ok(Sentence::Status(ground)) = parse_sentence(&with_checksum("PFLAU,0,0,1,1,0,,0,,,"))
        else {
            panic!("Zustand erwartet");
        };
        assert_eq!(ground.gps, FlarmGps::OnGround);
        assert!(!ground.transmitting);
    }

    /// TRF-006: Eigene Position, Höhe über dem Meer, Bewegung und
    /// Druckhöhe aus den Sätzen des Empfängers.
    #[test]
    fn trf_006_own_position_from_nmea() {
        // Das bekannte Beispiel: 48°07,038' N, 11°31,000' E, 545,4 m.
        let Ok(Sentence::Gga(Some(fix))) =
            parse_sentence("$GPGGA,123519,4807.038,N,01131.000,E,1,08,0.9,545.4,M,46.9,M,,*47")
        else {
            panic!("Position erwartet");
        };
        assert!((fix.position.lat() - 48.1173).abs() < 1e-6);
        assert!((fix.position.lon() - 11.516_667).abs() < 1e-6);
        assert!((fix.altitude.unwrap().as_m() - 545.4).abs() < 1e-9);
        assert_eq!(fix.satellites, Some(8));
        assert_eq!(fix.hdop, Some(0.9));

        let Ok(Sentence::Rmc(Some(fix))) =
            parse_sentence("$GPRMC,123519,A,4807.038,N,01131.000,E,022.4,084.4,230394,003.1,W*6A")
        else {
            panic!("Position erwartet");
        };
        assert!((fix.position.lat() - 48.1173).abs() < 1e-6);
        assert!((fix.ground_speed.unwrap().as_kt() - 22.4).abs() < 1e-9);
        assert_eq!(fix.track.unwrap().as_degrees(), 84.4);

        // Süd und West sind negativ; ein anderer Absender zählt auch.
        let Ok(Sentence::Gga(Some(south))) = parse_sentence(&with_checksum(
            "GNGGA,000000,3351.000,S,07030.000,W,1,05,1.5,10.0,M,0.0,M,,",
        )) else {
            panic!("Position erwartet");
        };
        assert!((south.position.lat() + 33.85).abs() < 1e-9);
        assert!((south.position.lon() + 70.5).abs() < 1e-9);

        // Ohne Position: Güte 0 oder Status V.
        assert_eq!(
            parse_sentence(&with_checksum("GPGGA,123519,,,,,0,00,,,M,,M,,")),
            Ok(Sentence::Gga(None))
        );
        assert_eq!(
            parse_sentence(&with_checksum("GPRMC,123519,V,,,,,,,230394,,")),
            Ok(Sentence::Rmc(None))
        );

        let Ok(Sentence::PressureAltitude(level)) =
            parse_sentence(&with_checksum("PGRMZ,2500,F,2"))
        else {
            panic!("Druckhöhe erwartet");
        };
        assert_eq!(level.as_pressure_altitude_ft(), 2500.0);
        let Ok(Sentence::PressureAltitude(below)) =
            parse_sentence(&with_checksum("PGRMZ,-120,F,2"))
        else {
            panic!("Druckhöhe erwartet");
        };
        assert_eq!(below.as_pressure_altitude_ft(), -120.0);
    }

    /// TRF-002: Kaputte Sätze werden abgelehnt, fremde übergangen.
    #[test]
    fn trf_002_broken_sentences_are_rejected() {
        assert_eq!(parse_sentence(""), Err(NmeaError::NoStart));
        assert_eq!(parse_sentence("PFLAU,0"), Err(NmeaError::NoStart));
        assert_eq!(
            parse_sentence("$PFLAU,3,1,2,1,0,,0,,,"),
            Err(NmeaError::MissingChecksum)
        );
        assert_eq!(
            parse_sentence("$PFLAU,3,1,2,1,0,,0,,,*ZZ"),
            Err(NmeaError::MissingChecksum)
        );
        assert!(matches!(
            parse_sentence("$PFLAU,3,1,2,1,0,,0,,,*00"),
            Err(NmeaError::Checksum { .. })
        ));
        assert_eq!(
            parse_sentence(&format!("${}*00", "A".repeat(300))),
            Err(NmeaError::TooLong)
        );
        assert_eq!(
            parse_sentence("$PFLAÜ,3*00"),
            Err(NmeaError::InvalidCharacter)
        );
        for data in [
            "PFLAA,0,100",
            "PFLAA,9,100,200,10,2,DD8F12,90,,20,0.0,1",
            "PFLAA,0,abc,200,10,2,DD8F12,90,,20,0.0,1",
            "PFLAA,0,100,x,10,2,DD8F12,90,,20,0.0,1",
            "PFLAA,0,100,200,,2,DD8F12,90,,20,0.0,1",
            "PFLAA,0,100,200,10,2,DD8F12,90,,20,0.0,Z",
            "PFLAA,0,100,200,10,2,DD8F12,90,,20,0.0,10",
            "PFLAU,3,1",
            "PFLAU,3,1,7,1,0,,0,,,",
            "PFLAU,x,1,2,1,0,,0,,,",
            "PGRMZ,abc,F,2",
            "PGRMZ,100,X,2",
        ] {
            assert!(
                matches!(
                    parse_sentence(&with_checksum(data)),
                    Err(NmeaError::Field { .. })
                ),
                "{data}"
            );
        }
        // Eine unlesbare Kennung macht das Ziel namenlos, nicht ungültig.
        assert_eq!(target("PFLAA,0,100,200,10,2,XYZ,90,,20,0.0,1").id, None);
        // Ein Kurs außerhalb von 0 bis 360 fehlt einfach.
        assert_eq!(
            target("PFLAA,0,100,200,10,2,DD8F12,999,,20,0.0,1").track,
            None
        );
        assert_eq!(
            parse_sentence(&with_checksum("GPGSA,A,3,,,,,,,,,,,,,1.0,1.0,1.0")),
            Ok(Sentence::Other)
        );
        assert_eq!(
            parse_sentence(&with_checksum("PFLAE,A,0,0")),
            Ok(Sentence::Other)
        );
    }

    /// TRF-002: Aus einem Datenstrom werden Zeilen, auch wenn sie über
    /// mehrere Pakete verteilt ankommen; überlange Zeilen fallen weg.
    #[test]
    fn trf_002_lines_from_a_byte_stream() {
        let mut buffer = LineBuffer::new();
        assert!(buffer.push(b"$PFLAU,3,1,2,1,0").is_empty());
        assert_eq!(
            buffer.push(b",,0,,,*4F\r\n$GPGGA"),
            ["$PFLAU,3,1,2,1,0,,0,,,*4F"]
        );
        assert_eq!(buffer.push(b",x\n\r\n\n"), ["$GPGGA,x"]);
        let mut long = vec![b'A'; 1000];
        long.extend_from_slice(b"\n$OK\n");
        assert_eq!(buffer.push(&long), ["$OK"]);
        // Kein gültiges UTF-8: Die Zeile kommt an und wird später
        // abgelehnt.
        let lines = buffer.push(&[b'$', 0xFF, 0xFE, b'\n']);
        assert_eq!(lines.len(), 1);
        assert!(parse_sentence(&lines[0]).is_err());
    }
}
