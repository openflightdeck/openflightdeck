//! Der ICAO-Flugplan (FPL) für einen VFR-Flug (FPL-001).
//!
//! Aus dem, was zum Flug bekannt ist, entsteht das Formular nach ICAO
//! Doc 4444, Anhang 2, Feld für Feld, und daraus die Meldung, wie sie eine
//! Flugberatung annimmt:
//!
//! ```text
//! (FPL-DEABC-VG
//! -C172/L-SY/S
//! -EDAZ1200
//! -N0105VFR DCT
//! -EDDC0045 EDAB
//! -DOF/261205
//! -E/0430 P/2 R/E J/L A/WHITE BLUE C/MUSTER)
//! ```
//!
//! Dieses Modul baut nur den Text. Aufgegeben wird der Flugplan vom Piloten
//! bei der Flugberatung; eine offene Schnittstelle dafür gibt es in
//! Deutschland nicht (siehe `docs/decisions/0012`).
//!
//! **Nichts wird erfunden.** Fehlt eine Angabe, steht sie als Lücke im
//! Entwurf, und es gibt keine Meldung: Ein Flugplan mit geratenem
//! Kennzeichen oder geratener Höchstflugdauer wäre schlimmer als keiner,
//! weil die Suche nach einem überfälligen Flugzeug sich auf ihn stützt.
//!
//! Was dieses Modul nicht kann: IFR, Flugregelwechsel, Formationen,
//! Schlauchboote (Feld 19 D/) und die Angaben zu PBN. Ein VFR-Flug braucht
//! davon nichts außer im Einzelfall die Schlauchboote über Wasser; die
//! schreibt der Pilot dann in die Bemerkungen.

use std::time::Duration;

use ofd_geo::LatLon;
use ofd_units::Speed;

/// So viele Zeichen hat das Kennzeichen in Feld 7 höchstens.
pub const MAX_CALLSIGN_CHARS: usize = 7;

/// So viele Zeichen hat ein Freitext im Flugplan (Farbe, Bemerkungen,
/// Name) höchstens.
pub const MAX_FPL_TEXT_CHARS: usize = 60;

/// So viele Personen an Bord nennt Feld 19 höchstens.
pub const MAX_PERSONS: u16 = 999;

/// So viele Ausweichplätze nennt Feld 16 höchstens.
pub const MAX_ALTERNATES: usize = 2;

/// So viele Punkte nennt die Strecke in Feld 15 höchstens. Mehr nimmt eine
/// Meldung nicht sinnvoll auf; der Entwurf nennt dann die Lücke.
pub const MAX_ROUTE_POINTS: usize = 30;

/// Wirbelschleppenkategorie in Feld 9.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WakeCategory {
    /// Leicht: bis 7 000 kg Höchstabflugmasse.
    #[default]
    Light,
    /// Mittel: bis 136 000 kg.
    Medium,
    /// Schwer.
    Heavy,
    /// Super.
    Super,
}

impl WakeCategory {
    /// Der Buchstabe im Flugplan.
    #[must_use]
    pub fn letter(self) -> char {
        match self {
            Self::Light => 'L',
            Self::Medium => 'M',
            Self::Heavy => 'H',
            Self::Super => 'J',
        }
    }

    /// Kennung zum Sichern.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Light => "L",
            Self::Medium => "M",
            Self::Heavy => "H",
            Self::Super => "J",
        }
    }

    /// Liest die Kennung aus [`WakeCategory::code`].
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "L" => Some(Self::Light),
            "M" => Some(Self::Medium),
            "H" => Some(Self::Heavy),
            "J" => Some(Self::Super),
            _ => None,
        }
    }
}

/// Notfunk in Feld 19 R/.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EmergencyRadio {
    /// UHF auf 243,0 MHz.
    pub uhf: bool,
    /// VHF auf 121,5 MHz.
    pub vhf: bool,
    /// Notsender (ELT).
    pub elt: bool,
}

/// Überlebensausrüstung in Feld 19 S/.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SurvivalEquipment {
    /// Polar.
    pub polar: bool,
    /// Wüste.
    pub desert: bool,
    /// See.
    pub maritime: bool,
    /// Dschungel.
    pub jungle: bool,
}

/// Schwimmwesten in Feld 19 J/.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LifeJackets {
    /// Mit Licht.
    pub light: bool,
    /// Mit Fluoreszein.
    pub fluorescein: bool,
    /// Mit UHF-Funk.
    pub uhf: bool,
    /// Mit VHF-Funk.
    pub vhf: bool,
}

/// Was der Flugplan über das Flugzeug wissen will und das Flugzeugprofil
/// für das Rechnen nicht braucht.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FplAircraft {
    /// ICAO-Typenbezeichnung nach Doc 8643, z.B. `C172`. `ZZZZ`, wenn es
    /// keine gibt; dann nennt [`FplAircraft::type_name`] das Muster.
    pub type_designator: String,
    /// Das Muster in Worten, nur zu `ZZZZ` (Feld 18 TYP/).
    pub type_name: String,
    /// Wirbelschleppenkategorie.
    pub wake: WakeCategory,
    /// Feld 10a: Funk- und Navigationsausrüstung, z.B. `Y` für Sprechfunk
    /// mit 8,33 kHz, `N` für keine.
    pub equipment: String,
    /// Feld 10b: Transponder und ADS-B, z.B. `S`, `C`, `N` für keinen.
    pub surveillance: String,
    /// Feld 19 A/: Farbe und Markierungen.
    pub colour: String,
    /// Feld 19 R/: Notfunk.
    pub emergency_radio: EmergencyRadio,
    /// Feld 19 S/: Überlebensausrüstung.
    pub survival: SurvivalEquipment,
    /// Feld 19 J/: Schwimmwesten.
    pub jackets: LifeJackets,
}

/// Warum Angaben zum Flugzeug nicht in einen Flugplan passen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FplAircraftError {
    /// Die Typenbezeichnung hat nicht zwei bis vier Buchstaben und Ziffern.
    TypeDesignator,
    /// Feld 10a nennt eine Ausrüstung, die es im Flugplan nicht gibt.
    Equipment {
        /// Was nicht gelesen werden konnte.
        token: String,
    },
    /// Feld 10b nennt eine Ausrüstung, die es im Flugplan nicht gibt.
    Surveillance {
        /// Was nicht gelesen werden konnte.
        token: String,
    },
    /// Ein Text ist zu lang.
    TooLong {
        /// Welcher.
        what: &'static str,
    },
}

impl std::fmt::Display for FplAircraftError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TypeDesignator => write!(
                f,
                "die ICAO-Typenbezeichnung hat zwei bis vier Buchstaben und Ziffern, z.B. C172; \
                 gibt es keine, ZZZZ"
            ),
            Self::Equipment { token } => write!(
                f,
                "„{token}“ gibt es in Feld 10a (Funk und Navigation) nicht"
            ),
            Self::Surveillance { token } => {
                write!(f, "„{token}“ gibt es in Feld 10b (Transponder) nicht")
            }
            Self::TooLong { what } => write!(f, "{what}: höchstens {MAX_FPL_TEXT_CHARS} Zeichen"),
        }
    }
}

impl std::error::Error for FplAircraftError {}

/// Die Kürzel, die Feld 10a kennt (ICAO Doc 4444, Anhang 2).
const EQUIPMENT_CODES: [&str; 43] = [
    "A", "B", "C", "D", "E1", "E2", "E3", "F", "G", "H", "I", "J1", "J2", "J3", "J4", "J5", "J6",
    "J7", "K", "L", "M1", "M2", "M3", "O", "P1", "P2", "P3", "P4", "P5", "P6", "P7", "P8", "P9",
    "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "N",
];

/// Die Kürzel, die Feld 10b kennt.
const SURVEILLANCE_CODES: [&str; 18] = [
    "A", "C", "E", "H", "I", "L", "P", "S", "X", "B1", "B2", "U1", "U2", "V1", "V2", "D1", "G1",
    "N",
];

/// Zerlegt ein Feld wie `SYG` oder `B1S` in seine Kürzel. `Err` nennt, was
/// sich nicht lesen ließ.
fn tokens<'a>(field: &'a str, known: &[&str]) -> Result<Vec<&'a str>, String> {
    let mut found = Vec::new();
    let mut rest = field;
    while !rest.is_empty() {
        let two = rest.get(..2).filter(|token| known.contains(token));
        let one = rest.get(..1).filter(|token| known.contains(token));
        let Some(token) = two.or(one) else {
            return Err(rest.chars().take(2).collect());
        };
        found.push(token);
        rest = rest.get(token.len()..).unwrap_or("");
    }
    // „N“ heißt „nichts“ und steht allein.
    if found.len() > 1 && found.contains(&"N") {
        return Err("N".to_owned());
    }
    Ok(found)
}

impl FplAircraft {
    /// Prüft die Angaben und bringt sie in die Schreibweise des Flugplans:
    /// Großbuchstaben, keine Umlaute, keine Zeichen, die im Flugplan Felder
    /// trennen.
    ///
    /// # Errors
    ///
    /// [`FplAircraftError`], wenn eine Angabe nicht in einen Flugplan passt.
    pub fn checked(self) -> Result<Self, FplAircraftError> {
        let type_designator = compact(&self.type_designator);
        if !(2..=4).contains(&type_designator.chars().count()) {
            return Err(FplAircraftError::TypeDesignator);
        }
        let equipment = compact(&self.equipment);
        tokens(&equipment, &EQUIPMENT_CODES)
            .map_err(|token| FplAircraftError::Equipment { token })?;
        let surveillance = compact(&self.surveillance);
        tokens(&surveillance, &SURVEILLANCE_CODES)
            .map_err(|token| FplAircraftError::Surveillance { token })?;
        let type_name = plain_text(&self.type_name);
        let colour = plain_text(&self.colour);
        for (what, text) in [("Muster", &type_name), ("Farbe", &colour)] {
            if text.chars().count() > MAX_FPL_TEXT_CHARS {
                return Err(FplAircraftError::TooLong { what });
            }
        }
        Ok(Self {
            type_designator,
            type_name,
            equipment,
            surveillance,
            colour,
            ..self
        })
    }
}

/// Ein Flugplatz im Flugplan.
#[derive(Debug, Clone, PartialEq)]
pub struct FplAerodrome {
    /// ICAO-Ortskennung, wenn der Platz eine hat.
    pub icao: Option<String>,
    /// Name des Platzes, für Feld 18, wenn er keine Ortskennung hat.
    pub name: String,
    /// Lage, für Feld 18, wenn er keine Ortskennung hat.
    pub position: LatLon,
}

impl FplAerodrome {
    /// Die vier Buchstaben für Feld 13 oder 16: die Ortskennung oder `ZZZZ`.
    fn designator(&self) -> String {
        self.code().unwrap_or_else(|| "ZZZZ".to_owned())
    }

    /// Die Ortskennung, wenn sie eine nach ICAO ist: vier Buchstaben.
    fn code(&self) -> Option<String> {
        let code = compact(self.icao.as_deref()?);
        (code.chars().count() == 4 && code.chars().all(|c| c.is_ascii_uppercase())).then_some(code)
    }

    /// Name und Lage für Feld 18 zu einem Platz ohne Ortskennung.
    fn described(&self) -> String {
        let name = plain_text(&self.name);
        let position = coordinates(self.position);
        if name.is_empty() {
            position
        } else {
            format!("{name} {position}")
        }
    }
}

/// Ein Punkt der Strecke in Feld 15.
#[derive(Debug, Clone, PartialEq)]
pub enum FplPoint {
    /// Ein Funkfeuer oder ein Punkt mit fünf Buchstaben, mit seiner
    /// Kennung.
    Named(String),
    /// Ein Ort, als Koordinate.
    Position(LatLon),
}

/// Tag und Uhrzeit in UTC, zu der das Flugzeug losrollt (EOBT).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffBlockTime {
    /// Jahr.
    pub year: i32,
    /// Monat, 1 bis 12.
    pub month: u8,
    /// Tag, 1 bis 31.
    pub day: u8,
    /// Stunde, 0 bis 23.
    pub hour: u8,
    /// Minute, 0 bis 59.
    pub minute: u8,
}

/// Alles, woraus ein Flugplan entsteht. Was fehlt, ist `None` oder leer.
#[derive(Debug, Clone, PartialEq)]
pub struct FlightPlanInput {
    /// Kennzeichen des Flugzeugs.
    pub registration: Option<String>,
    /// Die Angaben zum Flugzeug.
    pub aircraft: Option<FplAircraft>,
    /// Startplatz.
    pub departure: Option<FplAerodrome>,
    /// Zielplatz.
    pub destination: Option<FplAerodrome>,
    /// Wann das Flugzeug losrollt.
    pub off_block: Option<OffBlockTime>,
    /// Reisegeschwindigkeit (TAS).
    pub cruise_speed: Option<Speed>,
    /// Die Punkte zwischen Start und Ziel.
    pub route: Vec<FplPoint>,
    /// Flugzeit vom Abheben bis über dem Ziel.
    pub elapsed: Option<Duration>,
    /// Ausweichplätze mit ICAO-Ortskennung.
    pub alternates: Vec<String>,
    /// Höchstflugdauer mit dem Kraftstoff an Bord.
    pub endurance: Option<Duration>,
    /// Personen an Bord.
    pub persons: Option<u16>,
    /// Name des verantwortlichen Piloten.
    pub pilot: Option<String>,
    /// Telefonnummer, unter der der Pilot zu erreichen ist.
    pub phone: Option<String>,
    /// Bemerkungen für Feld 18 RMK/.
    pub remarks: Option<String>,
}

/// Was für einen Flugplan fehlt oder nicht passt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FplGap {
    /// Kein Kennzeichen, oder eines, das nicht in Feld 7 passt.
    Registration,
    /// Keine Angaben zum Flugzeug für den Flugplan.
    Aircraft,
    /// `ZZZZ` als Typ ohne das Muster in Worten.
    TypeName,
    /// Feld 10a ist leer.
    Equipment,
    /// Feld 10b ist leer.
    Surveillance,
    /// Kein Startplatz.
    Departure,
    /// Kein Zielplatz.
    Destination,
    /// Keine Abflugzeit.
    OffBlock,
    /// Keine Reisegeschwindigkeit.
    Speed,
    /// Keine Flugzeit, weil das Navlog fehlt.
    Elapsed,
    /// Ein Ausweichplatz ohne ICAO-Ortskennung, oder mehr als zwei.
    Alternate,
    /// Keine Höchstflugdauer, weil der Kraftstoff an Bord oder der
    /// Verbrauch fehlt.
    Endurance,
    /// Die Zahl der Personen an Bord fehlt.
    Persons,
    /// Der Name des Piloten fehlt.
    Pilot,
    /// Die Farbe des Flugzeugs fehlt.
    Colour,
    /// Mehr Punkte, als die Strecke in Feld 15 aufnimmt.
    RouteTooLong,
}

impl FplGap {
    /// Alle Lücken in der Reihenfolge der Felder des Formulars.
    pub const ALL: [Self; 16] = [
        Self::Registration,
        Self::Aircraft,
        Self::TypeName,
        Self::Equipment,
        Self::Surveillance,
        Self::Departure,
        Self::OffBlock,
        Self::Speed,
        Self::RouteTooLong,
        Self::Destination,
        Self::Elapsed,
        Self::Alternate,
        Self::Endurance,
        Self::Persons,
        Self::Pilot,
        Self::Colour,
    ];

    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Registration => "registration",
            Self::Aircraft => "aircraft",
            Self::TypeName => "type-name",
            Self::Equipment => "equipment",
            Self::Surveillance => "surveillance",
            Self::Departure => "departure",
            Self::Destination => "destination",
            Self::OffBlock => "off-block",
            Self::Speed => "speed",
            Self::Elapsed => "elapsed",
            Self::Alternate => "alternate",
            Self::Endurance => "endurance",
            Self::Persons => "persons",
            Self::Pilot => "pilot",
            Self::Colour => "colour",
            Self::RouteTooLong => "route-too-long",
        }
    }

    /// Die Lücke zu einer Kennung aus [`FplGap::code`].
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|gap| gap.code() == code)
    }

    /// Die Angabe, um die es geht, in wenigen Worten: So steht sie am Feld
    /// des Formulars, dem sie fehlt, z.B. `Personen an Bord`.
    #[must_use]
    pub fn subject(self) -> &'static str {
        match self {
            Self::Registration => "Kennzeichen",
            Self::Aircraft => "Angaben zum Flugzeug",
            Self::TypeName => "Muster in Worten",
            Self::Equipment => "Funk und Navigation (10a)",
            Self::Surveillance => "Transponder (10b)",
            Self::Departure => "Startplatz",
            Self::Destination => "Zielplatz",
            Self::OffBlock => "Abflugzeit",
            Self::Speed => "Reisegeschwindigkeit",
            Self::Elapsed => "Flugzeit",
            Self::Alternate => "Ausweichplätze",
            Self::Endurance => "Höchstflugdauer",
            Self::Persons => "Personen an Bord",
            Self::Pilot => "Name des Piloten",
            Self::Colour => "Farbe des Flugzeugs",
            Self::RouteTooLong => "Strecke",
        }
    }

    /// Die Nummern der Felder des Formulars, an denen die Lücke steht.
    /// `Aircraft` steht an jedem Feld, das vom Flugzeug kommt; die
    /// Abflugzeit steht auch an Feld 18, weil dort das Datum des Flugs
    /// steht.
    #[must_use]
    pub fn fields(self) -> &'static [&'static str] {
        match self {
            Self::Registration => &["7"],
            Self::Aircraft => &["9", "10", "19"],
            Self::TypeName => &["18"],
            Self::Equipment | Self::Surveillance => &["10"],
            Self::Departure => &["13"],
            Self::OffBlock => &["13", "18"],
            Self::Speed | Self::RouteTooLong => &["15"],
            Self::Destination | Self::Elapsed | Self::Alternate => &["16"],
            Self::Endurance | Self::Persons | Self::Pilot | Self::Colour => &["19"],
        }
    }
}

impl std::fmt::Display for FplGap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Registration => {
                "Kennzeichen fehlt oder passt nicht: zwei bis sieben Buchstaben und Ziffern"
            }
            Self::Aircraft => {
                "Angaben zum Flugzeug für den Flugplan fehlen (Typ, Ausrüstung, Farbe)"
            }
            Self::TypeName => "zum Typ ZZZZ fehlt das Muster in Worten",
            Self::Equipment => "Funk- und Navigationsausrüstung (Feld 10a) fehlt",
            Self::Surveillance => "Transponder (Feld 10b) fehlt",
            Self::Departure => "Startplatz fehlt: Die Etappe beginnt nicht an einem Flugplatz",
            Self::Destination => "Zielplatz fehlt: Die Etappe endet nicht an einem Flugplatz",
            Self::OffBlock => "Abflugzeit fehlt",
            Self::Speed => "Reisegeschwindigkeit fehlt",
            Self::Elapsed => "Flugzeit fehlt, weil es kein Navlog gibt",
            Self::Alternate => {
                "Ausweichplatz: höchstens zwei, jeder mit ICAO-Ortskennung aus vier Buchstaben"
            }
            Self::Endurance => {
                "Höchstflugdauer fehlt, weil der Kraftstoff an Bord oder der Verbrauch fehlt"
            }
            Self::Persons => "Zahl der Personen an Bord fehlt",
            Self::Pilot => "Name des verantwortlichen Piloten fehlt",
            Self::Colour => "Farbe des Flugzeugs fehlt",
            Self::RouteTooLong => "die Strecke hat mehr Punkte, als ein Flugplan aufnimmt",
        })
    }
}

/// Ein Feld des Formulars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FplItem {
    /// Nummer des Felds im ICAO-Formular, z.B. `13`.
    pub number: &'static str,
    /// Was das Feld sagt, in Worten.
    pub label: &'static str,
    /// Der Inhalt, wie er im Flugplan steht; `None`, wenn er fehlt.
    pub value: Option<String>,
    /// Was diesem Feld fehlt oder an ihm nicht passt, in der Reihenfolge
    /// von [`FlightPlanDraft::gaps`]. Ein Feld ohne Inhalt nennt hier immer
    /// mindestens einen Grund; ein Feld mit Inhalt kann trotzdem einen
    /// nennen (Feld 18, wenn zu `ZZZZ` das Muster fehlt).
    pub missing: Vec<FplGap>,
}

/// Der Entwurf eines Flugplans.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlightPlanDraft {
    /// Die Felder des Formulars in ihrer Reihenfolge.
    pub items: Vec<FplItem>,
    /// Was fehlt. Ist die Liste leer, gibt es die Meldung.
    pub gaps: Vec<FplGap>,
    /// Die Meldung zum Aufgeben; `None`, solange etwas fehlt.
    pub message: Option<String>,
}

/// Nur Großbuchstaben und Ziffern: für Kennzeichen, Typ und Kürzel.
fn compact(text: &str) -> String {
    plain_text(text)
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect()
}

/// Bringt einen Freitext in die Schreibweise des Flugplans: Großbuchstaben
/// ohne Umlaute, Ziffern und einzelne Leerzeichen. Alles andere wird zu
/// einem Leerzeichen, auch Bindestrich, Schrägstrich und Klammern, weil sie
/// im Flugplan Felder trennen.
#[must_use]
pub fn plain_text(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars() {
        match c {
            'ä' | 'Ä' => out.push_str("AE"),
            'ö' | 'Ö' => out.push_str("OE"),
            'ü' | 'Ü' => out.push_str("UE"),
            'ß' => out.push_str("SS"),
            c if c.is_ascii_alphanumeric() => out.push(c.to_ascii_uppercase()),
            _ => out.push(' '),
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Eine Telefonnummer in der Schreibweise des Flugplans: nur Ziffern, ein
/// führendes `+` als `00`.
fn phone_text(phone: &str) -> String {
    let trimmed = phone.trim();
    let digits: String = trimmed.chars().filter(char::is_ascii_digit).collect();
    if trimmed.starts_with('+') {
        format!("00{digits}")
    } else {
        digits
    }
}

/// Eine Koordinate in Grad und Minuten, wie Feld 15 sie schreibt:
/// `5211N01312E`.
#[must_use]
pub fn coordinates(position: LatLon) -> String {
    fn part(value: f64, width: usize, positive: char, negative: char) -> String {
        let minutes = (value.abs() * 60.0).round() as u32;
        let hemisphere = if value < 0.0 { negative } else { positive };
        format!(
            "{:0width$}{:02}{hemisphere}",
            minutes / 60,
            minutes % 60,
            width = width
        )
    }
    format!(
        "{}{}",
        part(position.lat(), 2, 'N', 'S'),
        part(position.lon(), 3, 'E', 'W')
    )
}

/// Eine Dauer als `HHMM`, auf die volle Minute aufgerundet. `None`, wenn
/// sie nicht in vier Ziffern passt.
fn hours_minutes(time: Duration) -> Option<String> {
    let minutes = time.as_secs().div_ceil(60);
    (minutes < 100 * 60).then(|| format!("{:02}{:02}", minutes / 60, minutes % 60))
}

fn item(number: &'static str, label: &'static str, value: Option<String>) -> FplItem {
    FplItem {
        number,
        label,
        value,
        missing: Vec::new(),
    }
}

/// Baut den Entwurf eines VFR-Flugplans.
///
/// Flugregeln sind `V` (VFR), die Art des Flugs ist `G` (allgemeine
/// Luftfahrt), die Flughöhe steht als `VFR`. Punkte der Strecke sind mit
/// `DCT` verbunden.
#[must_use]
pub fn flight_plan(input: &FlightPlanInput) -> FlightPlanDraft {
    let mut gaps = Vec::new();
    let mut gap = |gap: FplGap| {
        if !gaps.contains(&gap) {
            gaps.push(gap);
        }
    };

    // Feld 7.
    let callsign = input
        .registration
        .as_deref()
        .map(compact)
        .filter(|sign| (2..=MAX_CALLSIGN_CHARS).contains(&sign.chars().count()));
    if callsign.is_none() {
        gap(FplGap::Registration);
    }

    // Feld 9, 10 und die Teile von Feld 18 und 19, die vom Flugzeug kommen.
    let aircraft = input
        .aircraft
        .clone()
        .and_then(|aircraft| aircraft.checked().ok());
    if aircraft.is_none() {
        gap(FplGap::Aircraft);
    }
    let type_field = aircraft
        .as_ref()
        .map(|aircraft| format!("{}/{}", aircraft.type_designator, aircraft.wake.letter()));
    let type_name = aircraft
        .as_ref()
        .filter(|aircraft| aircraft.type_designator == "ZZZZ")
        .map(|aircraft| aircraft.type_name.clone());
    if type_name.as_deref() == Some("") {
        gap(FplGap::TypeName);
    }
    let equipment_field = aircraft.as_ref().and_then(|aircraft| {
        if aircraft.equipment.is_empty() {
            gap(FplGap::Equipment);
        }
        if aircraft.surveillance.is_empty() {
            gap(FplGap::Surveillance);
        }
        (!aircraft.equipment.is_empty() && !aircraft.surveillance.is_empty())
            .then(|| format!("{}/{}", aircraft.equipment, aircraft.surveillance))
    });

    // Feld 13.
    if input.departure.is_none() {
        gap(FplGap::Departure);
    }
    if input.off_block.is_none() {
        gap(FplGap::OffBlock);
    }
    let departure_field = match (&input.departure, input.off_block) {
        (Some(departure), Some(time)) => Some(format!(
            "{}{:02}{:02}",
            departure.designator(),
            time.hour,
            time.minute
        )),
        _ => None,
    };

    // Feld 15.
    let speed = input
        .cruise_speed
        .map(|speed| speed.as_kt().round())
        .filter(|knots| (1.0..=9999.0).contains(knots));
    if speed.is_none() {
        gap(FplGap::Speed);
    }
    if input.route.len() > MAX_ROUTE_POINTS {
        gap(FplGap::RouteTooLong);
    }
    let route_field = speed
        .filter(|_| input.route.len() <= MAX_ROUTE_POINTS)
        .map(|knots| {
            let mut text = format!("N{:04}VFR DCT", knots as u32);
            for point in &input.route {
                let name = match point {
                    FplPoint::Named(name) => compact(name),
                    FplPoint::Position(position) => coordinates(*position),
                };
                text.push_str(&format!(" {name} DCT"));
            }
            text
        });

    // Feld 16.
    if input.destination.is_none() {
        gap(FplGap::Destination);
    }
    let elapsed = input.elapsed.and_then(hours_minutes);
    if elapsed.is_none() {
        gap(FplGap::Elapsed);
    }
    let alternates: Vec<String> = input
        .alternates
        .iter()
        .map(|alternate| compact(alternate))
        .filter(|alternate| !alternate.is_empty())
        .collect();
    let alternates_fit = alternates.len() <= MAX_ALTERNATES
        && alternates.iter().all(|alternate| {
            alternate.chars().count() == 4 && alternate.chars().all(|c| c.is_ascii_uppercase())
        });
    if !alternates_fit {
        gap(FplGap::Alternate);
    }
    let destination_field = match (&input.destination, &elapsed) {
        (Some(destination), Some(elapsed)) if alternates_fit => {
            let mut text = format!("{}{elapsed}", destination.designator());
            for alternate in &alternates {
                text.push_str(&format!(" {alternate}"));
            }
            Some(text)
        }
        _ => None,
    };

    // Feld 18, in der Reihenfolge, die Doc 4444 verlangt.
    let mut other = Vec::new();
    if let Some(departure) = input.departure.as_ref().filter(|a| a.code().is_none()) {
        other.push(format!("DEP/{}", departure.described()));
    }
    if let Some(destination) = input.destination.as_ref().filter(|a| a.code().is_none()) {
        other.push(format!("DEST/{}", destination.described()));
    }
    if let Some(time) = input.off_block {
        other.push(format!(
            "DOF/{:02}{:02}{:02}",
            time.year.rem_euclid(100),
            time.month,
            time.day
        ));
    }
    if let Some(name) = type_name.as_deref().filter(|name| !name.is_empty()) {
        other.push(format!("TYP/{name}"));
    }
    if let Some(remarks) = input
        .remarks
        .as_deref()
        .map(plain_text)
        .filter(|remarks| !remarks.is_empty())
    {
        other.push(format!("RMK/{remarks}"));
    }
    let other_field = input.off_block.map(|_| other.join(" "));

    // Feld 19.
    let endurance = input.endurance.and_then(hours_minutes);
    if endurance.is_none() {
        gap(FplGap::Endurance);
    }
    let persons = input
        .persons
        .filter(|persons| (1..=MAX_PERSONS).contains(persons));
    if persons.is_none() {
        gap(FplGap::Persons);
    }
    let pilot = input
        .pilot
        .as_deref()
        .map(plain_text)
        .filter(|pilot| !pilot.is_empty());
    if pilot.is_none() {
        gap(FplGap::Pilot);
    }
    let colour = aircraft
        .as_ref()
        .map(|aircraft| aircraft.colour.clone())
        .filter(|colour| !colour.is_empty());
    if aircraft.is_some() && colour.is_none() {
        gap(FplGap::Colour);
    }
    let flags = |entries: &[(bool, char)]| -> String {
        entries
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, letter)| *letter)
            .collect()
    };
    let supplementary_field = match (&endurance, persons, &pilot, &colour, &aircraft) {
        (Some(endurance), Some(persons), Some(pilot), Some(colour), Some(aircraft)) => {
            let mut parts = vec![format!("E/{endurance}"), format!("P/{persons}")];
            let radio = flags(&[
                (aircraft.emergency_radio.uhf, 'U'),
                (aircraft.emergency_radio.vhf, 'V'),
                (aircraft.emergency_radio.elt, 'E'),
            ]);
            if !radio.is_empty() {
                parts.push(format!("R/{radio}"));
            }
            let survival = flags(&[
                (aircraft.survival.polar, 'P'),
                (aircraft.survival.desert, 'D'),
                (aircraft.survival.maritime, 'M'),
                (aircraft.survival.jungle, 'J'),
            ]);
            if !survival.is_empty() {
                parts.push(format!("S/{survival}"));
            }
            let jackets = flags(&[
                (aircraft.jackets.light, 'L'),
                (aircraft.jackets.fluorescein, 'F'),
                (aircraft.jackets.uhf, 'U'),
                (aircraft.jackets.vhf, 'V'),
            ]);
            if !jackets.is_empty() {
                parts.push(format!("J/{jackets}"));
            }
            parts.push(format!("A/{colour}"));
            let phone = input
                .phone
                .as_deref()
                .map(phone_text)
                .filter(|phone| !phone.is_empty());
            parts.push(match phone {
                Some(phone) => format!("C/{pilot} TEL {phone}"),
                None => format!("C/{pilot}"),
            });
            Some(parts.join(" "))
        }
        _ => None,
    };

    let message = match (
        &callsign,
        &type_field,
        &equipment_field,
        &departure_field,
        &route_field,
        &destination_field,
        &other_field,
        &supplementary_field,
    ) {
        (
            Some(callsign),
            Some(type_field),
            Some(equipment),
            Some(departure),
            Some(route),
            Some(destination),
            Some(other),
            Some(supplementary),
        ) if gaps.is_empty() => Some(format!(
            "(FPL-{callsign}-VG\n-{type_field}-{equipment}\n-{departure}\n-{route}\n\
             -{destination}\n-{other}\n-{supplementary})"
        )),
        _ => None,
    };

    let mut items = vec![
        item("7", "Kennzeichen", callsign),
        item(
            "8",
            "Flugregeln und Art des Flugs",
            Some("VG (VFR, allgemeine Luftfahrt)".to_owned()),
        ),
        item("9", "Typ und Wirbelschleppenkategorie", type_field),
        item("10", "Ausrüstung", equipment_field),
        item("13", "Startplatz und Abflugzeit (UTC)", departure_field),
        item("15", "Geschwindigkeit, Höhe und Strecke", route_field),
        item(
            "16",
            "Zielplatz, Flugzeit und Ausweichplätze",
            destination_field,
        ),
        item("18", "Andere Angaben", other_field),
        item("19", "Ergänzende Angaben", supplementary_field),
    ];
    for item in &mut items {
        item.missing = gaps
            .iter()
            .copied()
            .filter(|gap| gap.fields().contains(&item.number))
            .collect();
    }
    FlightPlanDraft {
        items,
        gaps,
        message,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c172() -> FplAircraft {
        FplAircraft {
            type_designator: "c172".to_owned(),
            type_name: String::new(),
            wake: WakeCategory::Light,
            equipment: "sy".to_owned(),
            surveillance: "S".to_owned(),
            colour: "weiß-blau".to_owned(),
            emergency_radio: EmergencyRadio {
                uhf: false,
                vhf: false,
                elt: true,
            },
            survival: SurvivalEquipment::default(),
            jackets: LifeJackets {
                light: true,
                ..LifeJackets::default()
            },
        }
    }

    fn airport(icao: Option<&str>, name: &str, lat: f64, lon: f64) -> FplAerodrome {
        FplAerodrome {
            icao: icao.map(str::to_owned),
            name: name.to_owned(),
            position: LatLon::new(lat, lon).unwrap(),
        }
    }

    fn complete() -> FlightPlanInput {
        FlightPlanInput {
            registration: Some("D-EABC".to_owned()),
            aircraft: Some(c172()),
            departure: Some(airport(Some("EDAZ"), "Schönhagen", 52.2036, 13.1564)),
            destination: Some(airport(Some("EDDC"), "Dresden", 51.1344, 13.7681)),
            off_block: Some(OffBlockTime {
                year: 2026,
                month: 12,
                day: 5,
                hour: 12,
                minute: 0,
            }),
            cruise_speed: Some(Speed::from_kt(105.0).unwrap()),
            route: Vec::new(),
            elapsed: Some(Duration::from_secs(44 * 60 + 10)),
            alternates: vec!["edab".to_owned()],
            endurance: Some(Duration::from_secs(4 * 3600 + 30 * 60)),
            persons: Some(2),
            pilot: Some("Muster".to_owned()),
            phone: None,
            remarks: None,
        }
    }

    /// FPL-001: Aus vollständigen Angaben entsteht die Meldung nach ICAO
    /// Doc 4444, Feld für Feld von Hand nachgeschrieben.
    #[test]
    fn fpl_001_complete_flight_gives_the_icao_message() {
        let draft = flight_plan(&complete());
        assert_eq!(draft.gaps, Vec::new());
        assert_eq!(
            draft.message.as_deref(),
            Some(
                "(FPL-DEABC-VG\n-C172/L-SY/S\n-EDAZ1200\n-N0105VFR DCT\n-EDDC0045 EDAB\n\
                 -DOF/261205\n-E/0430 P/2 R/E J/L A/WEISS BLAU C/MUSTER)"
            )
        );
        let field = |number: &str| {
            draft
                .items
                .iter()
                .find(|item| item.number == number)
                .and_then(|item| item.value.clone())
        };
        assert_eq!(field("7").as_deref(), Some("DEABC"));
        assert_eq!(field("13").as_deref(), Some("EDAZ1200"));
        // Die Flugzeit ist auf die volle Minute aufgerundet.
        assert_eq!(field("16").as_deref(), Some("EDDC0045 EDAB"));
    }

    /// FPL-001: Punkte der Strecke stehen mit DCT dazwischen; ein Funkfeuer
    /// mit seiner Kennung, ein Ort als Koordinate in Grad und Minuten.
    #[test]
    fn fpl_001_route_points_and_coordinates() {
        let mut input = complete();
        input.route = vec![
            FplPoint::Named("fwe".to_owned()),
            FplPoint::Position(LatLon::new(51.7495, 13.5005).unwrap()),
        ];
        let draft = flight_plan(&input);
        let route = draft
            .items
            .iter()
            .find(|item| item.number == "15")
            .and_then(|item| item.value.clone());
        assert_eq!(
            route.as_deref(),
            Some("N0105VFR DCT FWE DCT 5145N01330E DCT")
        );

        assert_eq!(
            coordinates(LatLon::new(52.2036, 13.1564).unwrap()),
            "5212N01309E"
        );
        assert_eq!(
            coordinates(LatLon::new(-33.95, -70.7).unwrap()),
            "3357S07042W"
        );
        // Minuten laufen nicht auf 60: 51°59,7′ ist 52°00′.
        assert_eq!(
            coordinates(LatLon::new(51.995, 9.9999).unwrap()),
            "5200N01000E"
        );
    }

    /// FPL-001: Ein Platz ohne ICAO-Ortskennung steht als ZZZZ, mit Namen
    /// und Lage in Feld 18. Ein Typ ohne Bezeichnung ebenso mit TYP/.
    #[test]
    fn fpl_001_places_and_types_without_designator() {
        let mut input = complete();
        input.departure = Some(airport(None, "Segelfluggelände Reinsdorf", 51.9, 13.2));
        input.destination = Some(airport(Some("XYZ1"), "Wiese (privat)", 51.5, 13.5));
        let mut aircraft = c172();
        aircraft.type_designator = "ZZZZ".to_owned();
        aircraft.type_name = "Eigenbau/Kiebitz".to_owned();
        input.aircraft = Some(aircraft);
        input.remarks = Some("Fallschirmabsetzen (2 Anflüge)".to_owned());
        input.phone = Some("+49 171 1234567".to_owned());
        let draft = flight_plan(&input);
        assert_eq!(draft.gaps, Vec::new());
        assert_eq!(
            draft.message.as_deref(),
            Some(
                "(FPL-DEABC-VG\n-ZZZZ/L-SY/S\n-ZZZZ1200\n-N0105VFR DCT\n-ZZZZ0045 EDAB\n\
                 -DEP/SEGELFLUGGELAENDE REINSDORF 5154N01312E DEST/WIESE PRIVAT 5130N01330E \
                 DOF/261205 TYP/EIGENBAU KIEBITZ RMK/FALLSCHIRMABSETZEN 2 ANFLUEGE\n\
                 -E/0430 P/2 R/E J/L A/WEISS BLAU C/MUSTER TEL 00491711234567)"
            )
        );

        // ZZZZ ohne Muster in Worten ist eine Lücke.
        let mut aircraft = c172();
        aircraft.type_designator = "ZZZZ".to_owned();
        input.aircraft = Some(aircraft);
        let draft = flight_plan(&input);
        assert_eq!(draft.gaps, vec![FplGap::TypeName]);
        assert_eq!(draft.message, None);
    }

    /// FPL-001: Was fehlt, wird genannt und nicht erfunden; ohne alle
    /// Angaben gibt es keine Meldung.
    #[test]
    fn fpl_001_gaps_are_named_never_filled() {
        let empty = FlightPlanInput {
            registration: None,
            aircraft: None,
            departure: None,
            destination: None,
            off_block: None,
            cruise_speed: None,
            route: Vec::new(),
            elapsed: None,
            alternates: Vec::new(),
            endurance: None,
            persons: None,
            pilot: None,
            phone: None,
            remarks: None,
        };
        let draft = flight_plan(&empty);
        assert_eq!(draft.message, None);
        assert_eq!(
            draft.gaps,
            vec![
                FplGap::Registration,
                FplGap::Aircraft,
                FplGap::Departure,
                FplGap::OffBlock,
                FplGap::Speed,
                FplGap::Destination,
                FplGap::Elapsed,
                FplGap::Endurance,
                FplGap::Persons,
                FplGap::Pilot,
            ]
        );
        // Nur Feld 8 steht fest.
        assert!(
            draft
                .items
                .iter()
                .all(|item| item.number == "8" || item.value.is_none())
        );

        // Jede einzelne Lücke verhindert die Meldung.
        type Spoil = Box<dyn Fn(&mut FlightPlanInput)>;
        let single: Vec<(Spoil, FplGap)> = vec![
            (
                Box::new(|input| input.registration = Some("D".to_owned())),
                FplGap::Registration,
            ),
            (Box::new(|input| input.off_block = None), FplGap::OffBlock),
            (Box::new(|input| input.elapsed = None), FplGap::Elapsed),
            (Box::new(|input| input.endurance = None), FplGap::Endurance),
            (Box::new(|input| input.persons = Some(0)), FplGap::Persons),
            (
                Box::new(|input| input.pilot = Some(" - ".to_owned())),
                FplGap::Pilot,
            ),
            (
                Box::new(|input| input.alternates = vec!["Leipzig".to_owned()]),
                FplGap::Alternate,
            ),
            (
                Box::new(|input| {
                    input.alternates =
                        vec!["EDAB".to_owned(), "EDAC".to_owned(), "EDAD".to_owned()];
                }),
                FplGap::Alternate,
            ),
            (
                Box::new(|input| {
                    if let Some(aircraft) = input.aircraft.as_mut() {
                        aircraft.colour = String::new();
                    }
                }),
                FplGap::Colour,
            ),
            (
                Box::new(|input| {
                    if let Some(aircraft) = input.aircraft.as_mut() {
                        aircraft.surveillance = String::new();
                    }
                }),
                FplGap::Surveillance,
            ),
        ];
        for (change, expected) in single {
            let mut input = complete();
            change(&mut input);
            let draft = flight_plan(&input);
            assert_eq!(draft.gaps, vec![expected]);
            assert_eq!(draft.message, None, "{expected:?}");
        }
    }

    /// FPL-002: Jedes Feld ohne Inhalt nennt, was ihm fehlt, und jede
    /// Lücke steht an mindestens einem Feld. In Feld 19 können mehrere
    /// Angaben zugleich fehlen; das Feld nennt jede einzeln.
    #[test]
    fn fpl_002_every_field_names_what_it_lacks() {
        // Vollständig: Kein Feld nennt etwas.
        let draft = flight_plan(&complete());
        assert!(draft.items.iter().all(|item| item.missing.is_empty()));

        let empty = FlightPlanInput {
            registration: None,
            aircraft: None,
            departure: None,
            destination: None,
            off_block: None,
            cruise_speed: None,
            route: Vec::new(),
            elapsed: None,
            alternates: Vec::new(),
            endurance: None,
            persons: None,
            pilot: None,
            phone: None,
            remarks: None,
        };
        let mut two_missing = complete();
        two_missing.persons = None;
        two_missing.pilot = None;
        let mut no_fuel = complete();
        no_fuel.endurance = None;
        let mut unnamed_type = complete();
        if let Some(aircraft) = unnamed_type.aircraft.as_mut() {
            aircraft.type_designator = "ZZZZ".to_owned();
            aircraft.type_name = String::new();
        }
        for input in [&empty, &two_missing, &no_fuel, &unnamed_type] {
            let draft = flight_plan(input);
            for item in &draft.items {
                // Ohne Inhalt immer ein Grund.
                assert!(
                    item.value.is_some() || !item.missing.is_empty(),
                    "Feld {} sagt nicht, was fehlt",
                    item.number
                );
                // Nur Lücken des Entwurfs, in dessen Reihenfolge, und nur
                // solche, die zu diesem Feld gehören.
                let expected: Vec<FplGap> = draft
                    .gaps
                    .iter()
                    .copied()
                    .filter(|gap| gap.fields().contains(&item.number))
                    .collect();
                assert_eq!(item.missing, expected, "Feld {}", item.number);
            }
            // Keine Lücke ohne Feld.
            for gap in &draft.gaps {
                assert!(
                    draft.items.iter().any(|item| item.missing.contains(gap)),
                    "{gap:?} steht an keinem Feld"
                );
            }
        }

        let field = |draft: &FlightPlanDraft, number: &str| {
            draft
                .items
                .iter()
                .find(|item| item.number == number)
                .unwrap()
                .clone()
        };
        // Feld 19 nennt beide Angaben, die fehlen, und nur sie.
        let draft = flight_plan(&two_missing);
        let supplementary = field(&draft, "19");
        assert_eq!(supplementary.value, None);
        assert_eq!(supplementary.missing, vec![FplGap::Persons, FplGap::Pilot]);
        assert!(field(&draft, "16").missing.is_empty());
        // Nur die Höchstflugdauer.
        let draft = flight_plan(&no_fuel);
        assert_eq!(field(&draft, "19").missing, vec![FplGap::Endurance]);
        // Zu ZZZZ fehlt das Muster: Feld 18 hat einen Inhalt und nennt die
        // Lücke trotzdem.
        let draft = flight_plan(&unnamed_type);
        let other = field(&draft, "18");
        assert!(other.value.is_some());
        assert_eq!(other.missing, vec![FplGap::TypeName]);
        // Ohne Flugzeug steht das an jedem Feld, das vom Flugzeug kommt.
        let draft = flight_plan(&empty);
        for number in ["9", "10", "19"] {
            assert!(field(&draft, number).missing.contains(&FplGap::Aircraft));
        }
        assert_eq!(
            field(&draft, "13").missing,
            vec![FplGap::Departure, FplGap::OffBlock]
        );
    }

    /// FPL-002: Jede Lücke hat eine eigene Kennung, einen Namen für das
    /// Feld und mindestens ein Feld, das es im Formular gibt.
    #[test]
    fn fpl_002_gaps_have_codes_names_and_fields() {
        let draft = flight_plan(&complete());
        let numbers: Vec<&str> = draft.items.iter().map(|item| item.number).collect();
        let mut codes = Vec::new();
        for gap in FplGap::ALL {
            assert_eq!(FplGap::from_code(gap.code()), Some(gap));
            assert!(!codes.contains(&gap.code()), "{} doppelt", gap.code());
            codes.push(gap.code());
            assert!(!gap.subject().is_empty());
            assert!(!gap.fields().is_empty());
            assert!(gap.fields().iter().all(|field| numbers.contains(field)));
            // `ALL` ist vollständig: Der Vergleich übersetzt nur, wenn
            // jede Variante genannt ist.
            match gap {
                FplGap::Registration
                | FplGap::Aircraft
                | FplGap::TypeName
                | FplGap::Equipment
                | FplGap::Surveillance
                | FplGap::Departure
                | FplGap::Destination
                | FplGap::OffBlock
                | FplGap::Speed
                | FplGap::Elapsed
                | FplGap::Alternate
                | FplGap::Endurance
                | FplGap::Persons
                | FplGap::Pilot
                | FplGap::Colour
                | FplGap::RouteTooLong => {}
            }
        }
        assert_eq!(codes.len(), 16);
        assert_eq!(FplGap::from_code("nichts"), None);
    }

    /// FPL-001: Die Ausrüstung kennt nur die Kürzel des ICAO-Formulars;
    /// „N“ steht allein.
    #[test]
    fn fpl_001_equipment_codes_are_checked() {
        let with = |equipment: &str, surveillance: &str| {
            FplAircraft {
                equipment: equipment.to_owned(),
                surveillance: surveillance.to_owned(),
                ..c172()
            }
            .checked()
        };
        assert!(with("SDFGY", "S").is_ok());
        assert!(with("YE2J1", "LB1").is_ok());
        assert!(with("N", "N").is_ok());
        assert_eq!(
            with("SQ", "S"),
            Err(FplAircraftError::Equipment {
                token: "Q".to_owned()
            })
        );
        assert_eq!(
            with("E4", "S"),
            Err(FplAircraftError::Equipment {
                token: "E4".to_owned()
            })
        );
        assert_eq!(
            with("NS", "S"),
            Err(FplAircraftError::Equipment {
                token: "N".to_owned()
            })
        );
        assert_eq!(
            with("S", "B3"),
            Err(FplAircraftError::Surveillance {
                token: "B3".to_owned()
            })
        );
        let bad_type = FplAircraft {
            type_designator: "Cessna".to_owned(),
            ..c172()
        };
        assert_eq!(bad_type.checked(), Err(FplAircraftError::TypeDesignator));

        assert_eq!(WakeCategory::from_code("L"), Some(WakeCategory::Light));
        for wake in [
            WakeCategory::Light,
            WakeCategory::Medium,
            WakeCategory::Heavy,
            WakeCategory::Super,
        ] {
            assert_eq!(WakeCategory::from_code(wake.code()), Some(wake));
        }
    }
}
