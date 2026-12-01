//! GDL90 lesen: das Datenformat, in dem Stratux, SkyEcho und viele andere
//! Empfänger die eigene Position und den Verkehr über WLAN senden.
//!
//! Grundlage ist die „GDL 90 Data Interface Specification“ (Garmin,
//! 560-1058-00 Rev A) und die Erweiterung von ForeFlight, mit der sich ein
//! Gerät vorstellt. Die Prüfwerte in den Tests sind die Beispiele aus der
//! Spezifikation.
//!
//! Ein Rahmen beginnt und endet mit `0x7E`. Dazwischen stehen die Kennung
//! der Meldung, ihre Daten und eine Prüfsumme (CRC-16-CCITT, niederwertiges
//! Byte zuerst). `0x7E` und `0x7D` im Inhalt sind mit `0x7D` maskiert und
//! mit `0x20` verknüpft.

use ofd_geo::LatLon;
use ofd_units::{Distance, FlightLevel, MagneticCourse, Speed, TrueCourse};

use crate::error::Gdl90Error;

const FLAG: u8 = 0x7E;
const ESCAPE: u8 = 0x7D;
const ESCAPE_XOR: u8 = 0x20;

/// Länger ist kein Rahmen. Die längste Meldung der Spezifikation (Uplink)
/// hat 436 Bytes.
pub const MAX_FRAME_BYTES: usize = 1024;

/// Mehr Rahmen liest [`decode_datagram`] nicht aus einem Datagramm.
pub const MAX_FRAMES_PER_DATAGRAM: usize = 256;

const ID_HEARTBEAT: u8 = 0;
const ID_OWNSHIP: u8 = 10;
const ID_OWNSHIP_GEOMETRIC_ALTITUDE: u8 = 11;
const ID_TRAFFIC: u8 = 20;
const ID_FOREFLIGHT: u8 = 0x65;

/// Fuß je Minute je Meter je Sekunde.
const FPM_PER_MPS: f64 = 60.0 / ofd_units::METERS_PER_FOOT;

/// Die Prüfsumme eines Rahmens: CRC-16-CCITT mit Polynom `0x1021` und
/// Startwert 0, gerechnet wie in der Spezifikation.
#[must_use]
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &byte in data {
        let mut entry = (crc >> 8) << 8;
        for _ in 0..8 {
            entry = if entry & 0x8000 == 0 {
                entry << 1
            } else {
                (entry << 1) ^ 0x1021
            };
        }
        crc = entry ^ (crc << 8) ^ u16::from(byte);
    }
    crc
}

/// Verpackt eine Meldung (Kennung und Daten) in einen Rahmen mit
/// Prüfsumme. Gebraucht für Tests und für nachgestellte Aufzeichnungen.
#[must_use]
pub fn encode_frame(message: &[u8]) -> Vec<u8> {
    let crc = crc16(message).to_le_bytes();
    let mut frame = Vec::with_capacity(message.len() + 6);
    frame.push(FLAG);
    for &byte in message.iter().chain(crc.iter()) {
        if byte == FLAG || byte == ESCAPE {
            frame.push(ESCAPE);
            frame.push(byte ^ ESCAPE_XOR);
        } else {
            frame.push(byte);
        }
    }
    frame.push(FLAG);
    frame
}

/// Wie die Adresse eines Ziels zu lesen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AddressKind {
    /// ADS-B mit ICAO-Adresse.
    AdsbIcao,
    /// ADS-B mit selbst vergebener Adresse.
    AdsbSelfAssigned,
    /// TIS-B mit ICAO-Adresse.
    TisbIcao,
    /// TIS-B mit Kennung der Bodenstation.
    TisbTrackFile,
    /// Bodenfahrzeug.
    SurfaceVehicle,
    /// Feste Bodenstation.
    GroundStation,
    /// Reserviert.
    Reserved(u8),
}

impl AddressKind {
    fn from_nibble(value: u8) -> Self {
        match value {
            0 => Self::AdsbIcao,
            1 => Self::AdsbSelfAssigned,
            2 => Self::TisbIcao,
            3 => Self::TisbTrackFile,
            4 => Self::SurfaceVehicle,
            5 => Self::GroundStation,
            other => Self::Reserved(other),
        }
    }

    /// Ob die Adresse eine ICAO-Adresse ist.
    #[must_use]
    pub fn is_icao(self) -> bool {
        matches!(self, Self::AdsbIcao | Self::TisbIcao)
    }
}

/// Wohin ein Ziel fliegt oder zeigt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Direction {
    /// Kurs über Grund, rechtweisend.
    TrueTrack(TrueCourse),
    /// Steuerkurs, rechtweisend.
    TrueHeading(TrueCourse),
    /// Steuerkurs, missweisend.
    MagneticHeading(MagneticCourse),
}

/// Positionsmeldung zum eigenen Flugzeug (Kennung 10) oder zu einem Ziel
/// (Kennung 20). Beide haben denselben Aufbau.
#[derive(Debug, Clone, PartialEq)]
pub struct TargetReport {
    /// Das Gerät warnt vor diesem Ziel.
    pub alert: bool,
    /// Art der Adresse.
    pub address_kind: AddressKind,
    /// Die Adresse, 24 Bit.
    pub address: u32,
    /// Die Position; `None`, wenn das Gerät keine gültige hat (Breite und
    /// Länge null und Güte null).
    pub position: Option<LatLon>,
    /// Die Druckhöhe, bezogen auf 1013,25 hPa, auf 25 ft genau; `None`,
    /// wenn das Gerät keine kennt.
    pub pressure_altitude: Option<FlightLevel>,
    /// In der Luft (und nicht am Boden).
    pub airborne: bool,
    /// Die Position ist hochgerechnet, nicht frisch empfangen.
    pub extrapolated: bool,
    /// Kurs über Grund oder Steuerkurs; `None`, wenn nicht gültig.
    pub direction: Option<Direction>,
    /// Güte der Position (NIC), 0 bis 11; 0 heißt unbekannt.
    pub nic: u8,
    /// Genauigkeit der Position (NACp), 0 bis 11; 0 heißt unbekannt.
    pub nacp: u8,
    /// Geschwindigkeit über Grund; `None`, wenn unbekannt.
    pub ground_speed: Option<Speed>,
    /// Steigen (positiv) oder Sinken (negativ), auf 64 ft/min genau;
    /// `None`, wenn unbekannt.
    pub vertical_speed: Option<Speed>,
    /// Art des Luftfahrzeugs nach der Tabelle der Spezifikation.
    pub emitter_category: u8,
    /// Rufzeichen oder Kennzeichen; `None`, wenn leer.
    pub callsign: Option<String>,
    /// Notfallcode, 0 heißt kein Notfall.
    pub emergency: u8,
}

impl TargetReport {
    /// Die waagerechte Genauigkeit der Position nach NACp: Der wahre Ort
    /// liegt mit 95 % innerhalb dieses Abstands. `None`, wenn unbekannt.
    #[must_use]
    pub fn horizontal_accuracy(&self) -> Option<Distance> {
        let meters = match self.nacp {
            1 => 18_520.0,
            2 => 7_408.0,
            3 => 3_704.0,
            4 => 1_852.0,
            5 => 926.0,
            6 => 555.6,
            7 => 185.2,
            8 => 92.6,
            9 => 30.0,
            10 => 10.0,
            11 => 3.0,
            _ => return None,
        };
        Distance::from_m(meters).ok()
    }

    /// Steigen oder Sinken in Fuß je Minute.
    #[must_use]
    pub fn vertical_speed_fpm(&self) -> Option<f64> {
        self.vertical_speed
            .map(|speed| speed.as_mps() * FPM_PER_MPS)
    }
}

/// Lebenszeichen des Geräts (Kennung 0), einmal je Sekunde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Heartbeat {
    /// Das Gerät hat eine gültige eigene Position.
    pub gps_position_valid: bool,
    /// Das Gerät meldet einen Wartungsbedarf.
    pub maintenance_required: bool,
    /// Die Batterie des GPS ist schwach.
    pub gps_battery_low: bool,
    /// Die Uhr des Geräts ist mit UTC abgeglichen.
    pub utc_ok: bool,
    /// Sekunden seit Mitternacht UTC.
    pub seconds_since_midnight: u32,
}

/// Geometrische Höhe des eigenen Flugzeugs (Kennung 11).
///
/// Der Bezug steht nicht in der Meldung: Nach der Spezifikation ist es das
/// WGS84-Ellipsoid; Geräte, die sich über die Erweiterung von ForeFlight
/// vorstellen, können stattdessen die Höhe über dem Meer senden und sagen
/// das dort an ([`DeviceInfo::geometric_altitude_is_msl`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GeometricAltitudeReport {
    /// Die Höhe, auf 5 ft genau.
    pub altitude: GeometricAltitude,
    /// Das Gerät warnt, dass die Höhe unzuverlässig ist.
    pub vertical_warning: bool,
    /// Senkrechte Genauigkeit (95 %); `None`, wenn nicht verfügbar.
    pub vertical_accuracy: Option<Distance>,
}

/// Eine geometrische Höhe aus GDL90, deren Bezug (Ellipsoid oder Meer) erst
/// das Gerät festlegt. Deshalb ist sie weder eine Höhe AMSL noch lässt sie
/// sich ohne den Bezug in eine umrechnen.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct GeometricAltitude {
    feet: f64,
}

impl GeometricAltitude {
    /// Der Wert in Fuß über dem Bezug des Geräts.
    #[must_use]
    pub fn as_ft(self) -> f64 {
        self.feet
    }
}

/// Wie ein Gerät sich über die Erweiterung von ForeFlight vorstellt
/// (Kennung `0x65`, Unterkennung 0).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    /// Seriennummer; `None`, wenn das Gerät keine nennt.
    pub serial: Option<u64>,
    /// Kurzer Name, höchstens 8 Zeichen.
    pub name: String,
    /// Langer Name, höchstens 16 Zeichen.
    pub long_name: String,
    /// Die geometrische Höhe (Kennung 11) ist Höhe über dem Meer und nicht
    /// über dem WGS84-Ellipsoid.
    pub geometric_altitude_is_msl: bool,
}

/// Eine gelesene Meldung.
#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    /// Lebenszeichen.
    Heartbeat(Heartbeat),
    /// Das eigene Flugzeug.
    Ownship(TargetReport),
    /// Geometrische Höhe des eigenen Flugzeugs.
    OwnshipGeometricAltitude(GeometricAltitudeReport),
    /// Ein Ziel.
    Traffic(TargetReport),
    /// Das Gerät stellt sich vor.
    Device(DeviceInfo),
    /// Eine Meldung, die hier nicht ausgewertet wird (Wetter über UAT,
    /// Lage, herstellereigene Meldungen).
    Other {
        /// Die Kennung der Meldung.
        id: u8,
    },
}

/// Zerlegt ein Datagramm in Rahmen und liest jede Meldung. Ein kaputter
/// Rahmen verdirbt die anderen nicht.
#[must_use]
pub fn decode_datagram(datagram: &[u8]) -> Vec<Result<Message, Gdl90Error>> {
    let mut results = Vec::new();
    let mut frame: Option<Vec<u8>> = None;
    let mut escaped = false;
    let mut overlong = false;
    for &byte in datagram {
        if byte == FLAG {
            // Ein Flag schließt den offenen Rahmen und öffnet den nächsten.
            // Zwei Flags hintereinander sind ein leerer Rahmen und kein
            // Fehler.
            if let Some(content) = frame.take()
                && (!content.is_empty() || overlong || escaped)
            {
                if results.len() >= MAX_FRAMES_PER_DATAGRAM {
                    return results;
                }
                results.push(if overlong {
                    Err(Gdl90Error::FrameTooLong)
                } else if escaped {
                    Err(Gdl90Error::DanglingEscape)
                } else {
                    decode_frame_content(&content)
                });
            }
            frame = Some(Vec::new());
            escaped = false;
            overlong = false;
            continue;
        }
        let Some(content) = frame.as_mut() else {
            // Bytes vor dem ersten Flag gehören zu keinem Rahmen.
            continue;
        };
        if overlong {
            continue;
        }
        if content.len() >= MAX_FRAME_BYTES {
            overlong = true;
            content.clear();
            continue;
        }
        if escaped {
            content.push(byte ^ ESCAPE_XOR);
            escaped = false;
        } else if byte == ESCAPE {
            escaped = true;
        } else {
            content.push(byte);
        }
    }
    // Ein Rahmen ohne schließendes Flag ist abgeschnitten.
    if frame.is_some_and(|content| !content.is_empty() || overlong || escaped)
        && results.len() < MAX_FRAMES_PER_DATAGRAM
    {
        results.push(Err(Gdl90Error::Truncated));
    }
    results
}

/// Prüft die Prüfsumme eines entmaskierten Rahmens und liest die Meldung.
fn decode_frame_content(content: &[u8]) -> Result<Message, Gdl90Error> {
    let Some((message, checksum)) = content.split_last_chunk::<2>() else {
        return Err(Gdl90Error::TooShort);
    };
    if message.is_empty() {
        return Err(Gdl90Error::TooShort);
    }
    let expected = u16::from_le_bytes(*checksum);
    let actual = crc16(message);
    if expected != actual {
        return Err(Gdl90Error::Checksum { expected, actual });
    }
    decode_message(message)
}

/// Liest eine Meldung aus Kennung und Daten, ohne Rahmen und Prüfsumme.
///
/// # Errors
///
/// [`Gdl90Error::WrongLength`], wenn eine bekannte Meldung nicht ihre Länge
/// hat.
pub fn decode_message(message: &[u8]) -> Result<Message, Gdl90Error> {
    let Some((&id, _)) = message.split_first() else {
        return Err(Gdl90Error::TooShort);
    };
    match id {
        ID_HEARTBEAT => {
            let bytes: &[u8; 7] = exact(message, id)?;
            Ok(Message::Heartbeat(heartbeat(bytes)))
        }
        ID_OWNSHIP => Ok(Message::Ownship(target_report(exact(message, id)?))),
        ID_TRAFFIC => Ok(Message::Traffic(target_report(exact(message, id)?))),
        ID_OWNSHIP_GEOMETRIC_ALTITUDE => {
            let bytes: &[u8; 5] = exact(message, id)?;
            Ok(Message::OwnshipGeometricAltitude(geometric_altitude(bytes)))
        }
        ID_FOREFLIGHT => Ok(foreflight(message)),
        other => Ok(Message::Other { id: other }),
    }
}

fn exact<const N: usize>(message: &[u8], id: u8) -> Result<&[u8; N], Gdl90Error> {
    message.try_into().map_err(|_| Gdl90Error::WrongLength {
        id,
        expected: N,
        actual: message.len(),
    })
}

fn heartbeat(bytes: &[u8; 7]) -> Heartbeat {
    let [_, status1, status2, time_low, time_high, _, _] = *bytes;
    Heartbeat {
        gps_position_valid: status1 & 0x80 != 0,
        maintenance_required: status1 & 0x40 != 0,
        gps_battery_low: status1 & 0x08 != 0,
        utc_ok: status2 & 0x01 != 0,
        seconds_since_midnight: (u32::from(status2 >> 7) << 16)
            | (u32::from(time_high) << 8)
            | u32::from(time_low),
    }
}

/// Liest drei Bytes als Winkel: 24 Bit mit Vorzeichen, 180 Grad je 2^23.
fn semicircles(bytes: [u8; 3]) -> f64 {
    let [high, mid, low] = bytes;
    let raw = i32::from_be_bytes([high, mid, low, 0]) >> 8;
    f64::from(raw) * 180.0 / 8_388_608.0
}

fn target_report(bytes: &[u8; 28]) -> TargetReport {
    let [
        _,
        status,
        a0,
        a1,
        a2,
        lat0,
        lat1,
        lat2,
        lon0,
        lon1,
        lon2,
        alt_high,
        alt_misc,
        nic_nacp,
        hv_high,
        hv_vv,
        vv_low,
        track,
        emitter_category,
        callsign @ ..,
    ] = *bytes;
    let [c0, c1, c2, c3, c4, c5, c6, c7, emergency] = callsign;
    let nic = nic_nacp >> 4;
    let latitude = semicircles([lat0, lat1, lat2]);
    let longitude = semicircles([lon0, lon1, lon2]);
    // Breite, Länge und Güte null heißt: keine gültige Position.
    let position = if latitude == 0.0 && longitude == 0.0 && nic == 0 {
        None
    } else {
        LatLon::new(latitude, longitude).ok()
    };

    let altitude_raw = (u16::from(alt_high) << 4) | u16::from(alt_misc >> 4);
    let pressure_altitude = (altitude_raw != 0xFFF)
        .then(|| f64::from(altitude_raw) * 25.0 - 1000.0)
        .and_then(|feet| FlightLevel::from_pressure_altitude_ft(feet).ok());
    let misc = alt_misc & 0x0F;

    let speed_raw = (u16::from(hv_high) << 4) | u16::from(hv_vv >> 4);
    let ground_speed = (speed_raw != 0xFFF)
        .then(|| Speed::from_kt(f64::from(speed_raw)).ok())
        .flatten();
    // Zwölf Bit mit Vorzeichen in Schritten von 64 ft/min; 0x800 heißt
    // unbekannt.
    let vertical_raw = (u16::from(hv_vv & 0x0F) << 8) | u16::from(vv_low);
    let vertical_speed = (vertical_raw != 0x800)
        .then(|| {
            let signed = if vertical_raw & 0x800 == 0 {
                i32::from(vertical_raw)
            } else {
                i32::from(vertical_raw) - 0x1000
            };
            Speed::from_mps(f64::from(signed) * 64.0 / FPM_PER_MPS).ok()
        })
        .flatten();

    let degrees = f64::from(track) * 360.0 / 256.0;
    let direction = match misc & 0x03 {
        1 => TrueCourse::from_degrees(degrees)
            .ok()
            .map(Direction::TrueTrack),
        2 => MagneticCourse::from_degrees(degrees)
            .ok()
            .map(Direction::MagneticHeading),
        3 => TrueCourse::from_degrees(degrees)
            .ok()
            .map(Direction::TrueHeading),
        _ => None,
    };

    TargetReport {
        alert: status >> 4 == 1,
        address_kind: AddressKind::from_nibble(status & 0x0F),
        address: (u32::from(a0) << 16) | (u32::from(a1) << 8) | u32::from(a2),
        position,
        pressure_altitude,
        airborne: misc & 0x08 != 0,
        extrapolated: misc & 0x04 != 0,
        direction,
        nic,
        nacp: nic_nacp & 0x0F,
        ground_speed,
        vertical_speed,
        emitter_category,
        callsign: text(&[c0, c1, c2, c3, c4, c5, c6, c7]),
        emergency: emergency >> 4,
    }
}

fn geometric_altitude(bytes: &[u8; 5]) -> GeometricAltitudeReport {
    let [_, alt_high, alt_low, metrics_high, metrics_low] = *bytes;
    let feet = f64::from(i16::from_be_bytes([alt_high, alt_low])) * 5.0;
    let metrics = u16::from_be_bytes([metrics_high, metrics_low]);
    let figure_of_merit = metrics & 0x7FFF;
    // 0x7FFF: nicht verfügbar; 0x7EEE: mehr als 32766 m.
    let vertical_accuracy = (figure_of_merit < 0x7EEE)
        .then(|| Distance::from_m(f64::from(figure_of_merit)).ok())
        .flatten();
    GeometricAltitudeReport {
        altitude: GeometricAltitude { feet },
        vertical_warning: metrics & 0x8000 != 0,
        vertical_accuracy,
    }
}

/// Liest die Vorstellung eines Geräts. Andere Meldungen der Erweiterung
/// (Lage) und andere Versionen werden nicht ausgewertet.
fn foreflight(message: &[u8]) -> Message {
    let other = Message::Other { id: ID_FOREFLIGHT };
    let Ok(bytes) = <&[u8; 39]>::try_from(message) else {
        return other;
    };
    let [_, sub_id, version, rest @ ..] = *bytes;
    if sub_id != 0 || version != 1 {
        return other;
    }
    let Some((serial, rest)) = rest.split_first_chunk::<8>() else {
        return other;
    };
    let Some((name, rest)) = rest.split_first_chunk::<8>() else {
        return other;
    };
    let Some((long_name, rest)) = rest.split_first_chunk::<16>() else {
        return other;
    };
    let Ok(capabilities) = <[u8; 4]>::try_from(rest) else {
        return other;
    };
    let serial = u64::from_be_bytes(*serial);
    Message::Device(DeviceInfo {
        serial: (serial != u64::MAX).then_some(serial),
        name: text(name).unwrap_or_default(),
        long_name: text(long_name).unwrap_or_default(),
        geometric_altitude_is_msl: u32::from_be_bytes(capabilities) & 1 != 0,
    })
}

/// Liest ein Textfeld fester Länge: druckbare ASCII-Zeichen, ohne
/// Leerzeichen und Nullbytes am Rand. `None`, wenn nichts übrig bleibt.
fn text(bytes: &[u8]) -> Option<String> {
    let text: String = bytes
        .iter()
        .take_while(|&&byte| byte != 0)
        .map(|&byte| {
            if byte.is_ascii_graphic() || byte == b' ' {
                char::from(byte)
            } else {
                '?'
            }
        })
        .collect();
    let trimmed = text.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Die Art eines Luftfahrzeugs nach der Tabelle „Emitter Category“ der
/// Spezifikation, als Klartext. `None` für „keine Angabe“ und nicht
/// vergebene Werte.
#[must_use]
pub fn emitter_category_name(category: u8) -> Option<&'static str> {
    Some(match category {
        1 => "leichtes Flugzeug",
        2 => "kleines Flugzeug",
        3 => "großes Flugzeug",
        4 => "großes Flugzeug mit starken Wirbelschleppen",
        5 => "schweres Flugzeug",
        6 => "sehr wendiges Flugzeug",
        7 => "Hubschrauber",
        9 => "Segelflugzeug",
        10 => "Ballon oder Luftschiff",
        11 => "Fallschirmspringer",
        12 => "Ultraleicht, Hängegleiter oder Gleitschirm",
        14 => "unbemanntes Luftfahrzeug",
        15 => "Raumfahrzeug",
        17 => "Einsatzfahrzeug am Boden",
        18 => "Fahrzeug am Boden",
        19 => "Hindernis",
        20 => "Hindernisgruppe",
        21 => "Hindernislinie",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{
        AddressKind, Direction, Message, crc16, decode_datagram, decode_message, encode_frame,
    };
    use crate::error::Gdl90Error;

    /// Das Lebenszeichen aus der Spezifikation, Abschnitt 2.2.4.
    const HEARTBEAT_FRAME: [u8; 11] = [
        0x7E, 0x00, 0x81, 0x41, 0xDB, 0xD0, 0x08, 0x02, 0xB3, 0x8B, 0x7E,
    ];

    /// Die Verkehrsmeldung aus der Spezifikation, Abschnitt 3.5.4.
    const TRAFFIC_MESSAGE: [u8; 28] = [
        0x14, 0x00, 0xAB, 0x45, 0x49, 0x1F, 0xEF, 0x15, 0xA8, 0x89, 0x78, 0x0F, 0x09, 0xA9, 0x07,
        0xB0, 0x01, 0x20, 0x01, 0x4E, 0x38, 0x32, 0x35, 0x56, 0x20, 0x20, 0x20, 0x00,
    ];

    /// TRF-001: Die Prüfsumme und das Lebenszeichen stimmen mit dem
    /// Beispiel der Spezifikation überein.
    #[test]
    fn trf_001_heartbeat_of_the_specification() {
        assert_eq!(crc16(&HEARTBEAT_FRAME[1..8]), 0x8BB3);
        let messages = decode_datagram(&HEARTBEAT_FRAME);
        assert_eq!(messages.len(), 1);
        let Ok(Message::Heartbeat(heartbeat)) = &messages[0] else {
            panic!("{messages:?}");
        };
        assert!(heartbeat.gps_position_valid);
        assert!(heartbeat.utc_ok);
        assert!(!heartbeat.maintenance_required);
        assert!(!heartbeat.gps_battery_low);
        // 0xD0DB Sekunden nach Mitternacht: 14:51:07 UTC.
        assert_eq!(heartbeat.seconds_since_midnight, 53_467);
        assert_eq!(encode_frame(&HEARTBEAT_FRAME[1..8]), HEARTBEAT_FRAME);
    }

    /// TRF-001: Die Verkehrsmeldung aus der Spezifikation: Adresse,
    /// Position, Höhe, Geschwindigkeit, Kurs, Steigen und Rufzeichen.
    #[test]
    fn trf_001_traffic_report_of_the_specification() {
        let Ok(Message::Traffic(report)) = decode_message(&TRAFFIC_MESSAGE) else {
            panic!("Verkehrsmeldung erwartet");
        };
        assert!(!report.alert);
        assert_eq!(report.address_kind, AddressKind::AdsbIcao);
        // Oktal 52642511.
        assert_eq!(report.address, 0o52_642_511);
        assert_eq!(report.address, 0x00AB_4549);
        let position = report.position.unwrap();
        // Die Spezifikation nennt 44,90708 und −122,99488; ein Schritt der
        // 24 Bit sind 0,0000215 Grad.
        assert!((position.lat() - 44.907_08).abs() < 2.2e-5);
        assert!((position.lon() + 122.994_88).abs() < 2.2e-5);
        assert_eq!(
            report.pressure_altitude.unwrap().as_pressure_altitude_ft(),
            5000.0
        );
        assert!(report.airborne);
        assert!(!report.extrapolated);
        assert_eq!((report.nic, report.nacp), (10, 9));
        assert_eq!(report.horizontal_accuracy().unwrap().as_m(), 30.0);
        assert!((report.ground_speed.unwrap().as_kt() - 123.0).abs() < 1e-9);
        assert!((report.vertical_speed_fpm().unwrap() - 64.0).abs() < 1e-9);
        let Some(Direction::TrueTrack(track)) = report.direction else {
            panic!("Kurs über Grund erwartet");
        };
        assert_eq!(track.as_degrees(), 45.0);
        assert_eq!(report.emitter_category, 1);
        assert_eq!(report.callsign.as_deref(), Some("N825V"));
        assert_eq!(report.emergency, 0);

        // Dieselbe Meldung mit Kennung 10 ist das eigene Flugzeug.
        let mut ownship = TRAFFIC_MESSAGE;
        ownship[0] = 10;
        assert!(matches!(decode_message(&ownship), Ok(Message::Ownship(_))));
    }

    /// TRF-001: Sonderwerte: keine Position, keine Höhe, keine
    /// Geschwindigkeit, Sinken, Warnung, Steuerkurs.
    #[test]
    fn trf_001_special_values_are_not_numbers() {
        let mut message = TRAFFIC_MESSAGE;
        message[1] = 0x12;
        message[5..11].fill(0);
        message[11] = 0xFF;
        message[12] = 0xF2;
        message[13] = 0x00;
        message[14] = 0xFF;
        message[15] = 0xF8;
        message[16] = 0x00;
        message[19..27].fill(b' ');
        let Ok(Message::Traffic(report)) = decode_message(&message) else {
            panic!("Verkehrsmeldung erwartet");
        };
        assert!(report.alert);
        assert_eq!(report.address_kind, AddressKind::TisbIcao);
        assert_eq!(report.position, None);
        assert_eq!(report.pressure_altitude, None);
        assert_eq!(report.ground_speed, None);
        assert_eq!(report.vertical_speed, None);
        assert_eq!(report.callsign, None);
        assert_eq!(report.horizontal_accuracy(), None);
        assert!(!report.airborne);
        assert!(matches!(
            report.direction,
            Some(Direction::MagneticHeading(_))
        ));

        // Tiefste Druckhöhe −1000 ft; Sinken mit 64 ft/min ist 0xFFF.
        let mut low = TRAFFIC_MESSAGE;
        low[11] = 0x00;
        low[12] = 0x00;
        low[15] = 0xBF;
        low[16] = 0xFF;
        let Ok(Message::Traffic(report)) = decode_message(&low) else {
            panic!("Verkehrsmeldung erwartet");
        };
        assert_eq!(
            report.pressure_altitude.unwrap().as_pressure_altitude_ft(),
            -1000.0
        );
        assert!((report.vertical_speed_fpm().unwrap() + 64.0).abs() < 1e-9);
        assert_eq!(report.direction, None);
        // Die Position null mit Güte ist eine Position (Golf von Guinea),
        // keine fehlende.
        let mut zero = TRAFFIC_MESSAGE;
        zero[5..11].fill(0);
        let Ok(Message::Traffic(report)) = decode_message(&zero) else {
            panic!("Verkehrsmeldung erwartet");
        };
        assert!(report.position.is_some());
    }

    /// TRF-001: Geometrische Höhe und die Vorstellung des Geräts.
    #[test]
    fn trf_001_geometric_altitude_and_device_info() {
        // 3280 ft in Schritten von 5 ft: 0x0290; Genauigkeit 50 m.
        let Ok(Message::OwnshipGeometricAltitude(report)) =
            decode_message(&[0x0B, 0x02, 0x90, 0x00, 0x32])
        else {
            panic!("geometrische Höhe erwartet");
        };
        assert_eq!(report.altitude.as_ft(), 3280.0);
        assert!(!report.vertical_warning);
        assert_eq!(report.vertical_accuracy.unwrap().as_m(), 50.0);
        // −1000 ft: 0xFF38; Warnung gesetzt, Genauigkeit nicht verfügbar.
        let Ok(Message::OwnshipGeometricAltitude(report)) =
            decode_message(&[0x0B, 0xFF, 0x38, 0xFF, 0xFF])
        else {
            panic!("geometrische Höhe erwartet");
        };
        assert_eq!(report.altitude.as_ft(), -1000.0);
        assert!(report.vertical_warning);
        assert_eq!(report.vertical_accuracy, None);

        let mut device = vec![0x65, 0x00, 0x01];
        device.extend_from_slice(&0x0102_0304_0506_0708_u64.to_be_bytes());
        device.extend_from_slice(b"Stratux\0");
        device.extend_from_slice(b"Stratux v1.6r1\0\0");
        device.extend_from_slice(&1_u32.to_be_bytes());
        let Ok(Message::Device(info)) = decode_message(&device) else {
            panic!("Vorstellung erwartet");
        };
        assert_eq!(info.serial, Some(0x0102_0304_0506_0708));
        assert_eq!(info.name, "Stratux");
        assert_eq!(info.long_name, "Stratux v1.6r1");
        assert!(info.geometric_altitude_is_msl);

        // Ohne Seriennummer, Höhe über dem Ellipsoid.
        device[3..11].fill(0xFF);
        device[38] = 0;
        let Ok(Message::Device(info)) = decode_message(&device) else {
            panic!("Vorstellung erwartet");
        };
        assert_eq!(info.serial, None);
        assert!(!info.geometric_altitude_is_msl);
        // Die Lagemeldung derselben Erweiterung wird nicht ausgewertet.
        assert_eq!(
            decode_message(&[0x65, 0x01, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
            Ok(Message::Other { id: 0x65 })
        );
        // Eine andere Version auch nicht.
        device[2] = 2;
        assert_eq!(decode_message(&device), Ok(Message::Other { id: 0x65 }));
    }

    /// TRF-001: Maskierte Bytes, mehrere Rahmen in einem Datagramm, und
    /// was kaputt ist, wird einzeln abgelehnt.
    #[test]
    fn trf_001_framing_and_broken_frames() {
        // Eine Adresse mit 0x7E und 0x7D muss maskiert übertragen werden.
        let mut message = TRAFFIC_MESSAGE;
        message[2] = 0x7E;
        message[3] = 0x7D;
        let frame = encode_frame(&message);
        assert!(frame.len() > message.len() + 4);
        assert_eq!(frame.iter().filter(|&&byte| byte == 0x7E).count(), 2);
        let decoded = decode_datagram(&frame);
        let Ok(Message::Traffic(report)) = &decoded[0] else {
            panic!("{decoded:?}");
        };
        assert_eq!(report.address, 0x007E_7D49);

        // Zwei Rahmen und Müll davor in einem Datagramm.
        let mut datagram = vec![0x01, 0x02];
        datagram.extend_from_slice(&HEARTBEAT_FRAME);
        datagram.extend_from_slice(&frame);
        let decoded = decode_datagram(&datagram);
        assert_eq!(decoded.len(), 2);
        assert!(matches!(decoded[0], Ok(Message::Heartbeat(_))));
        assert!(matches!(decoded[1], Ok(Message::Traffic(_))));
        // Rahmen, die sich ein Flag teilen.
        let mut shared = HEARTBEAT_FRAME.to_vec();
        shared.extend_from_slice(&HEARTBEAT_FRAME[1..]);
        assert_eq!(decode_datagram(&shared).len(), 2);

        // Ein gekipptes Bit: Prüfsumme falsch.
        let mut flipped = HEARTBEAT_FRAME;
        flipped[3] ^= 0x01;
        assert!(matches!(
            decode_datagram(&flipped)[0],
            Err(Gdl90Error::Checksum { .. })
        ));
        // Abgeschnitten: kein schließendes Flag.
        assert_eq!(
            decode_datagram(&HEARTBEAT_FRAME[..6]),
            [Err(Gdl90Error::Truncated)]
        );
        // Zu kurz für eine Prüfsumme.
        assert_eq!(
            decode_datagram(&[0x7E, 0x00, 0x7E]),
            [Err(Gdl90Error::TooShort)]
        );
        // Falsche Länge bei richtiger Prüfsumme.
        assert_eq!(
            decode_datagram(&encode_frame(&[0x14, 0x00])),
            [Err(Gdl90Error::WrongLength {
                id: 0x14,
                expected: 28,
                actual: 2
            })]
        );
        // Maskierung am Ende des Rahmens.
        assert_eq!(
            decode_datagram(&[0x7E, 0x00, 0x7D, 0x7E]),
            [Err(Gdl90Error::DanglingEscape)]
        );
        // Unbekannte Meldungen sind kein Fehler.
        assert_eq!(
            decode_datagram(&encode_frame(&[0xCC, 0x01, 0x02])),
            [Ok(Message::Other { id: 0xCC })]
        );
        // Leere Eingaben und einzelne Flags.
        assert!(decode_datagram(&[]).is_empty());
        assert!(decode_datagram(&[0x7E]).is_empty());
        assert!(decode_datagram(&[0x7E, 0x7E, 0x7E]).is_empty());
        // Ein endloser Rahmen wird abgelehnt und frisst keinen Speicher.
        let mut endless = vec![0x7E];
        endless.extend(std::iter::repeat_n(0x55, 100_000));
        endless.push(0x7E);
        assert_eq!(decode_datagram(&endless), [Err(Gdl90Error::FrameTooLong)]);
    }
}
