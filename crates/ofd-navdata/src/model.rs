//! Das gemeinsame Datenmodell, in das alle Quellen überführt werden.

use std::fmt;

use ofd_geo::{AirspaceVolume, GeoError, LatLon, Ring, VerticalBounds, VerticalLimit};
use ofd_units::{AltitudeAmsl, Distance, HeightAgl, TrueCourse};

use crate::NavdataError;

/// Woher ein Datensatz stammt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Source {
    /// openAIP (<https://www.openaip.net>).
    OpenAip,
    /// open flightmaps (<https://www.openflightmaps.org>).
    OpenFlightmaps,
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenAip => write!(f, "openAIP"),
            Self::OpenFlightmaps => write!(f, "open flightmaps"),
        }
    }
}

/// Ein Kalendertag, z.B. der Datenstand einer Quelle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct CalendarDate {
    year: u16,
    month: u8,
    day: u8,
}

impl CalendarDate {
    /// Datum aus Jahr, Monat und Tag (gregorianisch).
    pub fn new(year: u16, month: u8, day: u8) -> Result<Self, NavdataError> {
        let leap =
            (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400);
        let days = match month {
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            4 | 6 | 9 | 11 => 30,
            2 if leap => 29,
            2 => 28,
            _ => 0,
        };
        if day >= 1 && day <= days {
            Ok(Self { year, month, day })
        } else {
            Err(NavdataError::InvalidDate {
                input: format!("{year}-{month}-{day}"),
            })
        }
    }

    /// Datum aus der Schreibweise `JJJJ-MM-TT`.
    pub fn parse(text: &str) -> Result<Self, NavdataError> {
        let invalid = || NavdataError::InvalidDate {
            input: text.to_owned(),
        };
        let mut parts = text.split('-');
        let (Some(year), Some(month), Some(day), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(invalid());
        };
        if year.len() != 4 || month.len() != 2 || day.len() != 2 {
            return Err(invalid());
        }
        Self::new(
            year.parse().map_err(|_| invalid())?,
            month.parse().map_err(|_| invalid())?,
            day.parse().map_err(|_| invalid())?,
        )
    }

    /// Jahr.
    #[must_use]
    pub fn year(self) -> u16 {
        self.year
    }

    /// Monat, 1 bis 12.
    #[must_use]
    pub fn month(self) -> u8 {
        self.month
    }

    /// Tag im Monat, ab 1.
    #[must_use]
    pub fn day(self) -> u8 {
        self.day
    }
}

impl fmt::Display for CalendarDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// Ein Zeitpunkt in koordinierter Weltzeit (UTC), auf die Sekunde genau.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UtcTime {
    date: CalendarDate,
    hour: u8,
    minute: u8,
    second: u8,
}

impl UtcTime {
    /// Zeitpunkt aus Datum und Uhrzeit in UTC.
    pub fn new(date: CalendarDate, hour: u8, minute: u8, second: u8) -> Result<Self, NavdataError> {
        if hour < 24 && minute < 60 && second < 60 {
            Ok(Self {
                date,
                hour,
                minute,
                second,
            })
        } else {
            Err(NavdataError::InvalidDate {
                input: format!("{date}T{hour}:{minute}:{second}Z"),
            })
        }
    }

    /// Zeitpunkt aus der Schreibweise `JJJJ-MM-TTThh:mm:ssZ`, wahlweise mit
    /// Sekundenbruchteilen (`…ss.sssZ`). Andere Zeitzonen als UTC werden
    /// abgelehnt und nicht umgerechnet.
    pub fn parse(text: &str) -> Result<Self, NavdataError> {
        let invalid = || NavdataError::InvalidDate {
            input: text.to_owned(),
        };
        let (date, time) = text.split_once('T').ok_or_else(invalid)?;
        let time = time.strip_suffix('Z').ok_or_else(invalid)?;
        let (clock, fraction) = match time.split_once('.') {
            Some((clock, fraction)) => (clock, Some(fraction)),
            None => (time, None),
        };
        if fraction.is_some_and(|f| f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit())) {
            return Err(invalid());
        }
        let mut parts = clock.split(':');
        let (Some(hour), Some(minute), Some(second), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(invalid());
        };
        if hour.len() != 2 || minute.len() != 2 || second.len() != 2 {
            return Err(invalid());
        }
        Self::new(
            CalendarDate::parse(date).map_err(|_| invalid())?,
            hour.parse().map_err(|_| invalid())?,
            minute.parse().map_err(|_| invalid())?,
            second.parse().map_err(|_| invalid())?,
        )
        .map_err(|_| invalid())
    }

    /// Kalendertag in UTC.
    #[must_use]
    pub fn date(self) -> CalendarDate {
        self.date
    }

    /// Sekunden seit Mitternacht UTC an diesem Tag.
    #[must_use]
    pub fn seconds_of_day(self) -> u32 {
        u32::from(self.hour) * 3600 + u32::from(self.minute) * 60 + u32::from(self.second)
    }
}

impl fmt::Display for UtcTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}T{:02}:{:02}:{:02}Z",
            self.date, self.hour, self.minute, self.second
        )
    }
}

/// Herkunft eines Datensatzes. Gehört in jede Anzeige der Daten.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Origin {
    /// Die Quelle.
    pub source: Source,
    /// Kennung des Datensatzes in der Quelle.
    pub record_id: String,
    /// Datenstand: der Tag, an dem die Daten von der Quelle geholt wurden.
    pub as_of: CalendarDate,
}

/// Luftraumklasse nach ICAO.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AirspaceClass {
    /// Klasse A.
    A,
    /// Klasse B.
    B,
    /// Klasse C.
    C,
    /// Klasse D.
    D,
    /// Klasse E.
    E,
    /// Klasse F.
    F,
    /// Klasse G.
    G,
    /// Ohne Klasse, z.B. Beschränkungsgebiete.
    Unclassified,
    /// Die Quelle nennt eine Klasse, die das Modell nicht kennt.
    Unknown,
}

/// Art eines Luftraums.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AirspaceKind {
    /// Sonstiger Luftraum.
    Other,
    /// Flugbeschränkungsgebiet (ED-R).
    Restricted,
    /// Gefahrengebiet (ED-D).
    Danger,
    /// Sperrgebiet (ED-P).
    Prohibited,
    /// Kontrollzone (CTR).
    Ctr,
    /// Zone mit Transponderpflicht (TMZ).
    Tmz,
    /// Zone mit Funkpflicht (RMZ).
    Rmz,
    /// Nahverkehrsbereich (TMA).
    Tma,
    /// Zeitweise reservierter Luftraum (TRA).
    Tra,
    /// Zeitweise abgetrennter Luftraum (TSA).
    Tsa,
    /// Fluginformationsgebiet (FIR).
    Fir,
    /// Oberes Fluginformationsgebiet (UIR).
    Uir,
    /// Luftverteidigungs-Identifizierungszone (ADIZ).
    Adiz,
    /// Flugplatzverkehrszone (ATZ).
    Atz,
    /// Militärische Flugplatzverkehrszone (MATZ).
    Matz,
    /// Luftstraße.
    Airway,
    /// Militärische Übungsstrecke (MTR).
    MilitaryTrainingRoute,
    /// Alert Area.
    AlertArea,
    /// Warning Area.
    WarningArea,
    /// Schutzgebiet, z.B. Naturschutz.
    ProtectedArea,
    /// Hubschrauberverkehrszone (HTZ).
    HelicopterTrafficZone,
    /// Segelflugsektor.
    GlidingSector,
    /// Gebiet mit vorgegebenem Transpondercode (TRP).
    TransponderSetting,
    /// Verkehrsinformationszone (TIZ).
    TrafficInformationZone,
    /// Verkehrsinformationsgebiet (TIA).
    TrafficInformationArea,
    /// Militärisches Übungsgebiet (MTA).
    MilitaryTrainingArea,
    /// Kontrollbezirk (CTA).
    ControlArea,
    /// Sektor einer Bezirkskontrolle (ACC).
    AccSector,
    /// Gebiet für Luftsport nach AIP ENR 5.5.
    SportingActivity,
    /// Überflugbeschränkung in niedriger Höhe.
    LowOverflightRestriction,
    /// Militärische Strecke (MRT).
    MilitaryRoute,
    /// Zubringerstrecke zu TSA oder TRA (TFR).
    FeedingRoute,
    /// VFR-Sektor.
    VfrSector,
    /// FIS-Sektor.
    FisSector,
    /// Unterer Verkehrsbereich (LTA).
    LowerTrafficArea,
    /// Oberer Verkehrsbereich (UTA).
    UpperTrafficArea,
    /// Militärische Kontrollzone (MCTR).
    MilitaryCtr,
    /// Die Quelle nennt eine Art, die das Modell nicht kennt.
    Unknown,
}

/// Wann ein Luftraum aktiv ist, soweit die Quelle es als Merkmal liefert.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Activation {
    /// Aktivierung per NOTAM.
    pub by_notam: bool,
    /// Aktivierung auf Anfrage.
    pub on_request: bool,
    /// Aktivierung bei Bedarf.
    pub on_demand: bool,
}

/// Geometrie eines Luftraums: die Ecken, wie die Quelle sie liefert, und der
/// daraus gebaute Körper für die Rechnung.
#[derive(Debug, Clone, PartialEq)]
pub struct AirspaceShape {
    corners: Vec<LatLon>,
    volume: AirspaceVolume,
}

impl AirspaceShape {
    /// Baut die Geometrie aus den Ecken eines Vielecks und den Höhengrenzen.
    /// Die Ecken werden durch Geodäten verbunden (siehe `ofd-geo`).
    pub fn new(corners: Vec<LatLon>, vertical: VerticalBounds) -> Result<Self, GeoError> {
        let ring = Ring::polygon(&corners)?;
        Ok(Self {
            corners,
            volume: AirspaceVolume::new(ring, vertical),
        })
    }

    /// Ecken, wie von der Quelle geliefert.
    #[must_use]
    pub fn corners(&self) -> &[LatLon] {
        &self.corners
    }

    /// Körper für Lage- und Schnittrechnungen.
    #[must_use]
    pub fn volume(&self) -> &AirspaceVolume {
        &self.volume
    }

    /// Unter- und Obergrenze wie veröffentlicht.
    #[must_use]
    pub fn vertical(&self) -> VerticalBounds {
        self.volume.vertical()
    }
}

/// Ein Luftraum.
#[derive(Debug, Clone, PartialEq)]
pub struct Airspace {
    /// Name wie in der Quelle.
    pub name: String,
    /// Luftraumklasse.
    pub class: AirspaceClass,
    /// Art des Luftraums.
    pub kind: AirspaceKind,
    /// Seitliche Grenze und Höhengrenzen.
    pub shape: AirspaceShape,
    /// Zusätzliche Mindest-Untergrenze der Quelle („aber mindestens …“). Die
    /// Geometrie in `shape` berücksichtigt sie nicht und ist dadurch eher zu
    /// groß als zu klein.
    pub lower_minimum: Option<VerticalLimit>,
    /// Zusätzliche Höchst-Obergrenze der Quelle („aber höchstens …“). Ist sie
    /// gesetzt, ist sie bereits die Obergrenze in `shape`.
    pub upper_maximum: Option<VerticalLimit>,
    /// Aktivierung, soweit bekannt.
    pub activation: Activation,
    /// Beginn der Gültigkeit, wenn der Luftraum erst ab einem Zeitpunkt
    /// besteht. Die Betriebszeiten je Wochentag sind noch nicht im Modell.
    pub active_from: Option<UtcTime>,
    /// Ende der Gültigkeit, wenn der Luftraum befristet ist.
    pub active_until: Option<UtcTime>,
    /// Sprechfunkfrequenzen, die die Quelle am Luftraum nennt, mit Rufnamen:
    /// wen der Pilot dort ruft oder hört. Leer, wenn die Quelle keine nennt;
    /// bei Kontrollzonen steht die Frequenz des Turms meist nur am Flugplatz.
    /// Wofür eine Frequenz dient, sagt die Quelle hier nicht.
    pub frequencies: Vec<Frequency>,
    /// Herkunft.
    pub origin: Origin,
}

impl Airspace {
    /// Ob der Luftraum zum Zeitpunkt `now` gültig ist. Ohne Befristung gilt
    /// er immer; Anfang und Ende zählen dazu.
    #[must_use]
    pub fn is_valid_at(&self, now: UtcTime) -> bool {
        self.active_from.is_none_or(|from| now >= from)
            && self.active_until.is_none_or(|until| now <= until)
    }
}

/// Funkfrequenz, intern in Kilohertz.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RadioFrequency {
    kilohertz: u32,
}

impl RadioFrequency {
    /// Größte darstellbare Frequenz in kHz (1 GHz deckt alle Funk- und
    /// Navigationsfrequenzen der Luftfahrt bis zum DME ab).
    const MAX_KHZ: f64 = 1_300_000.0;

    /// Frequenz aus Kilohertz.
    pub fn from_khz(kilohertz: f64) -> Result<Self, NavdataError> {
        if kilohertz.is_finite() && kilohertz > 0.0 && kilohertz <= Self::MAX_KHZ {
            // Der Bereich ist geprüft, die Umwandlung kann nicht überlaufen.
            Ok(Self {
                kilohertz: kilohertz.round() as u32,
            })
        } else {
            Err(NavdataError::InvalidFrequency {
                input: format!("{kilohertz} kHz"),
            })
        }
    }

    /// Frequenz aus Megahertz, z.B. `118.505`.
    pub fn from_mhz(megahertz: f64) -> Result<Self, NavdataError> {
        Self::from_khz(megahertz * 1000.0)
    }

    /// Wert in Kilohertz.
    #[must_use]
    pub fn as_khz(self) -> u32 {
        self.kilohertz
    }

    /// Wert in Megahertz.
    #[must_use]
    pub fn as_mhz(self) -> f64 {
        f64::from(self.kilohertz) / 1000.0
    }
}

impl fmt::Display for RadioFrequency {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.kilohertz < 2000 {
            write!(f, "{} kHz", self.kilohertz)
        } else {
            write!(f, "{:.3} MHz", self.as_mhz())
        }
    }
}

/// Wofür eine Frequenz an einem Flugplatz dient.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrequencyKind {
    /// Turm.
    Tower,
    /// Rollkontrolle.
    Ground,
    /// Vorfeld.
    Apron,
    /// Freigabe.
    Delivery,
    /// Anflugkontrolle.
    Approach,
    /// Abflugkontrolle.
    Departure,
    /// Flugplatzinformation: „Info“, „Radio“, AFIS.
    Information,
    /// ATIS.
    Atis,
    /// Fluginformationsdienst (FIS).
    Fis,
    /// Segelflug.
    Gliding,
    /// Alles Übrige.
    Other,
}

/// Eine Sprechfunkfrequenz an einem Flugplatz.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Frequency {
    /// Die Frequenz.
    pub frequency: RadioFrequency,
    /// Verwendung.
    pub kind: FrequencyKind,
    /// Rufname oder Bezeichnung wie in der Quelle.
    pub name: String,
    /// Ob die Quelle sie als Hauptfrequenz kennzeichnet.
    pub primary: bool,
}

/// Art eines Flugplatzes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AirportKind {
    /// Flughafen, zivil oder militärisch.
    Airport,
    /// Segelfluggelände.
    GliderSite,
    /// Ziviler Flugplatz.
    AirfieldCivil,
    /// Internationaler Flughafen.
    InternationalAirport,
    /// Militärischer Hubschrauberlandeplatz.
    HeliportMilitary,
    /// Militärflugplatz.
    MilitaryAerodrome,
    /// UL-Gelände.
    UltralightSite,
    /// Ziviler Hubschrauberlandeplatz.
    HeliportCivil,
    /// Geschlossener Flugplatz.
    Closed,
    /// Flugplatz mit IFR-Verfahren.
    AirfieldIfr,
    /// Wasserflugplatz.
    AirfieldWater,
    /// Landestreifen.
    LandingStrip,
    /// Landwirtschaftlicher Landestreifen.
    AgriculturalStrip,
    /// Gebirgsflugplatz.
    Altiport,
    /// Die Quelle nennt eine Art, die das Modell nicht kennt.
    Unknown,
}

/// Belag einer Piste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// Asphalt.
    Asphalt,
    /// Beton.
    Concrete,
    /// Gras.
    Grass,
    /// Sand.
    Sand,
    /// Wasser.
    Water,
    /// Schotter.
    Gravel,
    /// Erde.
    Earth,
    /// Ein anderer Belag.
    Other,
    /// Unbekannt.
    Unknown,
}

/// Betriebszustand einer Piste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RunwayStatus {
    /// In Betrieb.
    Active,
    /// Vorübergehend geschlossen.
    TemporarilyClosed,
    /// Geschlossen.
    Closed,
    /// Unbekannt.
    Unknown,
}

/// Eine Pistenrichtung.
#[derive(Debug, Clone, PartialEq)]
pub struct Runway {
    /// Bezeichnung, z.B. „07“ oder „25L“.
    pub designator: String,
    /// Rechtweisende Richtung, wenn bekannt.
    pub true_heading: Option<TrueCourse>,
    /// Länge, wenn bekannt.
    pub length: Option<Distance>,
    /// Breite, wenn bekannt.
    pub width: Option<Distance>,
    /// Belag.
    pub surface: Surface,
    /// Betriebszustand.
    pub status: RunwayStatus,
}

/// Ein Flugplatz.
#[derive(Debug, Clone, PartialEq)]
pub struct Airport {
    /// Name wie in der Quelle.
    pub name: String,
    /// ICAO-Ortskennung, wenn vorhanden.
    pub icao: Option<String>,
    /// Art des Platzes.
    pub kind: AirportKind,
    /// Flugplatzbezugspunkt.
    pub position: LatLon,
    /// Platzhöhe, wenn die Quelle sie nennt.
    pub elevation: Option<AltitudeAmsl>,
    /// Pistenrichtungen.
    pub runways: Vec<Runway>,
    /// Sprechfunkfrequenzen.
    pub frequencies: Vec<Frequency>,
    /// Vorherige Genehmigung nötig (PPR).
    pub ppr: bool,
    /// Privatplatz.
    pub private_use: bool,
    /// Herkunft.
    pub origin: Origin,
}

/// Art einer Funknavigationsanlage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavaidKind {
    /// DME.
    Dme,
    /// TACAN.
    Tacan,
    /// NDB.
    Ndb,
    /// VOR.
    Vor,
    /// VOR mit DME.
    VorDme,
    /// VORTAC.
    Vortac,
    /// Doppler-VOR.
    Dvor,
    /// Doppler-VOR mit DME.
    DvorDme,
    /// Doppler-VORTAC.
    Dvortac,
    /// Die Quelle nennt eine Art, die das Modell nicht kennt.
    Unknown,
}

/// Eine Funknavigationsanlage.
#[derive(Debug, Clone, PartialEq)]
pub struct Navaid {
    /// Kennung, z.B. „FWE“.
    pub identifier: String,
    /// Name wie in der Quelle.
    pub name: String,
    /// Art der Anlage.
    pub kind: NavaidKind,
    /// Standort.
    pub position: LatLon,
    /// Höhe des Standorts, wenn bekannt.
    pub elevation: Option<AltitudeAmsl>,
    /// Frequenz, wenn vorhanden.
    pub frequency: Option<RadioFrequency>,
    /// DME- oder TACAN-Kanal, wenn vorhanden.
    pub channel: Option<String>,
    /// Herkunft.
    pub origin: Origin,
}

/// Art eines Hindernisses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObstacleKind {
    /// Hindernis ohne nähere Angabe.
    Generic,
    /// Schornstein.
    Chimney,
    /// Gebäude.
    Building,
    /// Windkraftanlage.
    WindTurbine,
    /// Turm oder Mast.
    Tower,
    /// Die Quelle nennt eine Art, die das Modell nicht kennt.
    Unknown,
}

/// Ein Luftfahrthindernis.
#[derive(Debug, Clone, PartialEq)]
pub struct Obstacle {
    /// Name, wenn vorhanden.
    pub name: Option<String>,
    /// Art des Hindernisses.
    pub kind: ObstacleKind,
    /// Standort.
    pub position: LatLon,
    /// Geländehöhe am Fuß des Hindernisses.
    pub base_elevation: AltitudeAmsl,
    /// Höhe des Hindernisses über Grund, wenn die Quelle sie nennt. Viele
    /// Hindernisse, vor allem Windkraftanlagen aus OpenStreetMap, haben keine
    /// Höhenangabe; sie bleiben trotzdem im Bestand.
    pub height: Option<HeightAgl>,
    /// Herkunft.
    pub origin: Origin,
}

impl Obstacle {
    /// Höhe der Spitze über dem Meer; `None`, wenn die Höhe des Hindernisses
    /// unbekannt ist.
    #[must_use]
    pub fn top(&self) -> Option<AltitudeAmsl> {
        self.height
            .map(|height| height.to_amsl(self.base_elevation))
    }
}

/// Ein Meldepunkt.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportingPoint {
    /// Name, z.B. „NOVEMBER 1“.
    pub name: String,
    /// Pflichtmeldepunkt.
    pub compulsory: bool,
    /// Lage.
    pub position: LatLon,
    /// Die Flugplätze, zu denen die Quelle den Punkt zählt: die Kennungen
    /// (`record_id`) der Flugplätze in derselben Quelle. Leer, wenn die
    /// Quelle keinen nennt.
    pub airports: Vec<String>,
    /// Herkunft.
    pub origin: Origin,
}

/// Alle Navigationsdaten einer Quelle oder eines Pakets.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct NavData {
    /// Lufträume.
    pub airspaces: Vec<Airspace>,
    /// Flugplätze.
    pub airports: Vec<Airport>,
    /// Funknavigationsanlagen.
    pub navaids: Vec<Navaid>,
    /// Hindernisse.
    pub obstacles: Vec<Obstacle>,
    /// Meldepunkte.
    pub reporting_points: Vec<ReportingPoint>,
}

/// Gibt einer Aufzählung feste Kurzzeichen, mit denen ihre Werte in Dateien
/// und in der Datenbank stehen. Die Zeichen ändern sich nie; ein neuer Wert
/// bekommt ein neues Zeichen.
macro_rules! codes {
    ($ty:ty { $($variant:ident => $code:literal),+ $(,)? }) => {
        impl $ty {
            /// Alle Werte in fester Reihenfolge.
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];

            /// Festes Kurzzeichen dieses Werts für Dateien und Datenbank.
            #[must_use]
            pub fn code(self) -> &'static str {
                match self {
                    $(Self::$variant => $code),+
                }
            }

            /// Wert zu einem Kurzzeichen; `None`, wenn es das Zeichen nicht gibt.
            #[must_use]
            pub fn from_code(code: &str) -> Option<Self> {
                match code {
                    $($code => Some(Self::$variant),)+
                    _ => None,
                }
            }
        }
    };
}

codes!(Source {
    OpenAip => "openaip",
    OpenFlightmaps => "openflightmaps",
});

codes!(AirspaceClass {
    A => "A",
    B => "B",
    C => "C",
    D => "D",
    E => "E",
    F => "F",
    G => "G",
    Unclassified => "unclassified",
    Unknown => "unknown",
});

codes!(AirspaceKind {
    Other => "other",
    Restricted => "restricted",
    Danger => "danger",
    Prohibited => "prohibited",
    Ctr => "ctr",
    Tmz => "tmz",
    Rmz => "rmz",
    Tma => "tma",
    Tra => "tra",
    Tsa => "tsa",
    Fir => "fir",
    Uir => "uir",
    Adiz => "adiz",
    Atz => "atz",
    Matz => "matz",
    Airway => "airway",
    MilitaryTrainingRoute => "mtr",
    AlertArea => "alert",
    WarningArea => "warning",
    ProtectedArea => "protected",
    HelicopterTrafficZone => "htz",
    GlidingSector => "gliding",
    TransponderSetting => "trp",
    TrafficInformationZone => "tiz",
    TrafficInformationArea => "tia",
    MilitaryTrainingArea => "mta",
    ControlArea => "cta",
    AccSector => "acc",
    SportingActivity => "sport",
    LowOverflightRestriction => "overflight",
    MilitaryRoute => "mrt",
    FeedingRoute => "tfr",
    VfrSector => "vfr-sector",
    FisSector => "fis-sector",
    LowerTrafficArea => "lta",
    UpperTrafficArea => "uta",
    MilitaryCtr => "mctr",
    Unknown => "unknown",
});

codes!(FrequencyKind {
    Tower => "tower",
    Ground => "ground",
    Apron => "apron",
    Delivery => "delivery",
    Approach => "approach",
    Departure => "departure",
    Information => "information",
    Atis => "atis",
    Fis => "fis",
    Gliding => "gliding",
    Other => "other",
});

codes!(AirportKind {
    Airport => "airport",
    GliderSite => "glider",
    AirfieldCivil => "airfield",
    InternationalAirport => "international",
    HeliportMilitary => "heliport-mil",
    MilitaryAerodrome => "military",
    UltralightSite => "ultralight",
    HeliportCivil => "heliport",
    Closed => "closed",
    AirfieldIfr => "airfield-ifr",
    AirfieldWater => "water",
    LandingStrip => "strip",
    AgriculturalStrip => "strip-agri",
    Altiport => "altiport",
    Unknown => "unknown",
});

codes!(Surface {
    Asphalt => "asphalt",
    Concrete => "concrete",
    Grass => "grass",
    Sand => "sand",
    Water => "water",
    Gravel => "gravel",
    Earth => "earth",
    Other => "other",
    Unknown => "unknown",
});

codes!(RunwayStatus {
    Active => "active",
    TemporarilyClosed => "temporarily-closed",
    Closed => "closed",
    Unknown => "unknown",
});

codes!(NavaidKind {
    Dme => "dme",
    Tacan => "tacan",
    Ndb => "ndb",
    Vor => "vor",
    VorDme => "vor-dme",
    Vortac => "vortac",
    Dvor => "dvor",
    DvorDme => "dvor-dme",
    Dvortac => "dvortac",
    Unknown => "unknown",
});

codes!(ObstacleKind {
    Generic => "obstacle",
    Chimney => "chimney",
    Building => "building",
    WindTurbine => "wind-turbine",
    Tower => "tower",
    Unknown => "unknown",
});
