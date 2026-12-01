//! Die Gruppen, die METAR und TAF gemeinsam haben: Wind, Sicht, Wetter und
//! Wolken.
//!
//! Gelesen wird Gruppe für Gruppe. Was keine bekannte Gruppe ist, bleibt
//! dem Aufrufer; geraten wird nicht.

use std::fmt;

use ofd_units::{Distance, HeightAgl, Speed, TrueCourse};

use crate::category::{FlightCategory, flight_category};

/// Meter je Landmeile (statute mile), exakt.
pub const METERS_PER_STATUTE_MILE: f64 = 1_609.344;

/// `9999` in einer Meldung heißt: zehn Kilometer oder mehr.
const TEN_KILOMETERS_M: f64 = 10_000.0;

/// Richtung, aus der der Wind kommt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindDirection {
    /// Rechtweisende Richtung, aus der der Wind kommt. METAR und TAF nennen
    /// den Wind rechtweisend.
    From(TrueCourse),
    /// Umlaufend (`VRB`).
    Variable,
}

/// Der Bodenwind einer Meldung.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceWind {
    /// Richtung; `None`, wenn die Meldung sie nicht nennt (`///`).
    pub direction: Option<WindDirection>,
    /// Mittlere Geschwindigkeit; `None`, wenn die Meldung sie nicht nennt.
    pub speed: Option<Speed>,
    /// Ob die Geschwindigkeit ein Mindestwert ist (`P99KT`).
    pub speed_is_minimum: bool,
    /// Böen, wenn gemeldet.
    pub gust: Option<Speed>,
    /// Die Grenzen, zwischen denen die Richtung schwankt (`120V200`).
    pub varying: Option<(TrueCourse, TrueCourse)>,
}

impl SurfaceWind {
    /// Windstille (`00000KT`).
    #[must_use]
    pub fn is_calm(&self) -> bool {
        self.speed.is_some_and(|speed| speed.as_kt() < 0.5) && self.gust.is_none()
    }
}

/// Ob eine Sichtangabe genau, ein Mindest- oder ein Höchstwert ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bound {
    /// Der gemeldete Wert.
    Exact,
    /// Der Wert oder mehr (`9999`, `P6SM`, CAVOK).
    AtLeast,
    /// Weniger als der Wert (`M1/4SM`).
    LessThan,
}

/// Die Sicht am Boden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Visibility {
    /// Die Sichtweite.
    pub distance: Distance,
    /// Wie der Wert zu lesen ist.
    pub bound: Bound,
}

impl Visibility {
    /// Zehn Kilometer oder mehr.
    #[must_use]
    pub fn ten_kilometers_or_more() -> Self {
        Self {
            distance: Distance::from_m(TEN_KILOMETERS_M).unwrap_or(Distance::ZERO),
            bound: Bound::AtLeast,
        }
    }
}

/// Bedeckungsgrad einer Wolkenschicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CloudCover {
    /// 1 bis 2 Achtel (`FEW`).
    Few,
    /// 3 bis 4 Achtel (`SCT`).
    Scattered,
    /// 5 bis 7 Achtel (`BKN`).
    Broken,
    /// 8 Achtel (`OVC`).
    Overcast,
}

impl CloudCover {
    /// Das Kürzel der Meldung.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Few => "FEW",
            Self::Scattered => "SCT",
            Self::Broken => "BKN",
            Self::Overcast => "OVC",
        }
    }

    /// Ob die Schicht eine Hauptwolkenuntergrenze bildet: mehr als die
    /// Hälfte des Himmels bedeckt.
    #[must_use]
    pub fn is_ceiling(self) -> bool {
        matches!(self, Self::Broken | Self::Overcast)
    }
}

/// Besondere Wolkenart einer Schicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CloudKind {
    /// Cumulonimbus (`CB`).
    Cumulonimbus,
    /// Hoch aufgetürmter Cumulus (`TCU`).
    ToweringCumulus,
}

/// Eine Wolkenschicht.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CloudLayer {
    /// Bedeckungsgrad; `None`, wenn die Station ihn nicht bestimmen konnte
    /// (`///`).
    pub cover: Option<CloudCover>,
    /// Untergrenze über dem Platz; `None`, wenn sie nicht bestimmt ist.
    pub base: Option<HeightAgl>,
    /// CB oder TCU, wenn gemeldet.
    pub kind: Option<CloudKind>,
}

/// Eine Gruppe zum Himmel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SkyGroup {
    /// Eine Wolkenschicht.
    Layer(CloudLayer),
    /// Himmel nicht erkennbar, Vertikalsicht (`VV`); die Höhe fehlt bei
    /// `VV///`.
    VerticalVisibility(Option<HeightAgl>),
    /// Keine Wolken unter 5000 ft oder der höchsten Sektormindesthöhe und
    /// kein CB oder TCU (`NSC`).
    NoSignificantCloud,
    /// Die automatische Station hat keine Wolken erkannt (`NCD`).
    NoCloudDetected,
    /// Wolkenlos (`SKC`, `CLR`).
    Clear,
}

/// Die Hauptwolkenuntergrenze, wie sie sich aus den Gruppen ergibt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ceiling {
    /// Es gibt keine: wolkenlos, nur FEW und SCT, oder CAVOK.
    None,
    /// Die tiefste Schicht mit BKN oder OVC oder die Vertikalsicht.
    At(HeightAgl),
    /// Es gibt eine Schicht oder der Himmel ist nicht erkennbar, aber die
    /// Höhe fehlt (`BKN///`, `VV///`).
    Unknown,
    /// Die Meldung sagt nichts zum Himmel.
    NotReported,
}

/// Eine Wettererscheinung im Wortlaut der Meldung, z.B. `-RA`, `FZFG`,
/// `VCSH`. Gehalten wird nur, was sich als Wettergruppe lesen lässt.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Weather {
    code: String,
}

const DESCRIPTORS: [(&str, &str); 8] = [
    ("MI", "flach"),
    ("PR", "teilweise"),
    ("BC", "in Schwaden"),
    ("DR", "fegend"),
    ("BL", "treibend"),
    ("SH", "Schauer"),
    ("TS", "Gewitter"),
    ("FZ", "gefrierend"),
];

const PHENOMENA: [(&str, &str); 22] = [
    ("DZ", "Sprühregen"),
    ("RA", "Regen"),
    ("SN", "Schnee"),
    ("SG", "Schneegriesel"),
    ("IC", "Eisnadeln"),
    ("PL", "Eiskörner"),
    ("GR", "Hagel"),
    ("GS", "Graupel"),
    ("UP", "unbekannter Niederschlag"),
    ("BR", "feuchter Dunst"),
    ("FG", "Nebel"),
    ("FU", "Rauch"),
    ("VA", "Vulkanasche"),
    ("DU", "Staub"),
    ("SA", "Sand"),
    ("HZ", "trockener Dunst"),
    ("PY", "Sprühnebel"),
    ("PO", "Staubwirbel"),
    ("SQ", "Böen"),
    ("FC", "Trombe"),
    ("SS", "Sandsturm"),
    ("DS", "Staubsturm"),
];

fn lookup(table: &[(&'static str, &'static str)], code: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(known, _)| *known == code)
        .map(|(_, text)| *text)
}

/// Die Teile einer Wettergruppe: Stärke oder Nähe, Beschreibungen und
/// Erscheinungen als Klartext.
fn weather_parts(code: &str) -> Option<(Option<&'static str>, Vec<&'static str>)> {
    let (prefix, mut rest) = if let Some(rest) = code.strip_prefix('-') {
        (Some("leichter"), rest)
    } else if let Some(rest) = code.strip_prefix('+') {
        (Some("starker"), rest)
    } else if let Some(rest) = code.strip_prefix("VC") {
        (Some("in der Nähe"), rest)
    } else {
        (None, code)
    };
    let mut parts = Vec::new();
    let mut in_phenomena = false;
    if rest.is_empty() || rest.len() > 12 {
        return None;
    }
    while !rest.is_empty() {
        let pair = rest.get(..2)?;
        if !in_phenomena && let Some(text) = lookup(&DESCRIPTORS, pair) {
            parts.push(text);
        } else {
            let text = lookup(&PHENOMENA, pair)?;
            in_phenomena = true;
            parts.push(text);
        }
        rest = rest.get(2..)?;
    }
    Some((prefix, parts))
}

impl Weather {
    /// Liest eine Wettergruppe; `None`, wenn `token` keine ist.
    #[must_use]
    pub fn parse(token: &str) -> Option<Self> {
        weather_parts(token).map(|_| Self {
            code: token.to_owned(),
        })
    }

    /// Die Gruppe im Wortlaut der Meldung.
    #[must_use]
    pub fn code(&self) -> &str {
        &self.code
    }

    /// Ob die Gruppe Gewitter nennt.
    #[must_use]
    pub fn is_thunderstorm(&self) -> bool {
        self.code.contains("TS")
    }

    /// Ob die Gruppe gefrierenden Niederschlag oder gefrierenden Nebel
    /// nennt.
    #[must_use]
    pub fn is_freezing(&self) -> bool {
        self.code.contains("FZ")
    }
}

impl fmt::Display for Weather {
    /// Schreibt die Gruppe als Klartext, z.B. „leichter Regen“ oder
    /// „gefrierend Nebel“. Die Wörter stehen in der Reihenfolge der Gruppe.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some((prefix, parts)) = weather_parts(&self.code) else {
            return f.write_str(&self.code);
        };
        let mut words: Vec<&str> = Vec::new();
        match prefix {
            Some("in der Nähe") => {
                words.extend(parts);
                words.push("in der Nähe");
            }
            Some(strength) => {
                words.push(strength);
                words.extend(parts);
            }
            None => words.extend(parts),
        }
        f.write_str(&words.join(" "))
    }
}

/// Was eine Meldung oder eine Gruppe einer Vorhersage über Wind, Sicht,
/// Wetter und Wolken sagt.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Conditions {
    /// Der Bodenwind.
    pub wind: Option<SurfaceWind>,
    /// Die vorherrschende Sicht.
    pub visibility: Option<Visibility>,
    /// Die geringste Sicht in einer Richtung, wenn die Meldung sie eigens
    /// nennt (`0550NW`).
    pub minimum_visibility: Option<Distance>,
    /// CAVOK: Sicht 10 km oder mehr, keine Wolken unter 5000 ft, kein CB
    /// oder TCU, kein signifikantes Wetter.
    pub cavok: bool,
    /// Wettererscheinungen.
    pub weather: Vec<Weather>,
    /// `NSW`: Das zuvor genannte Wetter endet.
    pub no_significant_weather: bool,
    /// Die Gruppen zum Himmel, in der Reihenfolge der Meldung.
    pub sky: Vec<SkyGroup>,
}

impl Conditions {
    /// Ob die Gruppe gar nichts sagt.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Die Sicht, mit der gerechnet wird: die gemeldete, bei CAVOK zehn
    /// Kilometer oder mehr.
    #[must_use]
    pub fn effective_visibility(&self) -> Option<Visibility> {
        if self.cavok {
            Some(Visibility::ten_kilometers_or_more())
        } else {
            self.visibility
        }
    }

    /// Die Hauptwolkenuntergrenze.
    #[must_use]
    pub fn ceiling(&self) -> Ceiling {
        if self.cavok {
            return Ceiling::None;
        }
        if self.sky.is_empty() {
            return Ceiling::NotReported;
        }
        let mut lowest: Option<HeightAgl> = None;
        let mut unknown = false;
        for group in &self.sky {
            let base = match group {
                SkyGroup::Layer(layer) => match (layer.cover, layer.base) {
                    (Some(cover), Some(base)) if cover.is_ceiling() => Some(base),
                    (Some(cover), None) if cover.is_ceiling() => {
                        unknown = true;
                        None
                    }
                    // Eine Schicht, deren Bedeckung fehlt, kann eine
                    // Untergrenze sein.
                    (None, _) => {
                        unknown = true;
                        None
                    }
                    _ => None,
                },
                SkyGroup::VerticalVisibility(Some(height)) => Some(*height),
                SkyGroup::VerticalVisibility(None) => {
                    unknown = true;
                    None
                }
                SkyGroup::NoSignificantCloud | SkyGroup::NoCloudDetected | SkyGroup::Clear => None,
            };
            if let Some(base) = base
                && lowest.is_none_or(|lowest| base.as_ft() < lowest.as_ft())
            {
                lowest = Some(base);
            }
        }
        match (lowest, unknown) {
            // Eine bekannte Schicht unter 500 ft ist schon die schlechteste
            // Stufe; eine unbekannte ändert daran nichts. Darüber kann die
            // unbekannte tiefer liegen.
            (Some(base), false) => Ceiling::At(base),
            (Some(base), true) if base.as_ft() < 500.0 => Ceiling::At(base),
            (_, true) => Ceiling::Unknown,
            (None, false) => Ceiling::None,
        }
    }

    /// Die Flugkategorie aus Sicht und Hauptwolkenuntergrenze; `None`, wenn
    /// sie sich aus der Meldung nicht bestimmen lässt.
    #[must_use]
    pub fn flight_category(&self) -> Option<FlightCategory> {
        flight_category(self.effective_visibility(), self.ceiling())
    }

    /// Diese Angaben, geändert durch `change`, wie eine Änderungsgruppe
    /// einer Vorhersage es verlangt: Was die Gruppe nennt, ersetzt das
    /// Bisherige; was sie nicht nennt, bleibt.
    #[must_use]
    pub fn changed_by(&self, change: &Self) -> Self {
        let mut result = self.clone();
        if change.wind.is_some() {
            result.wind = change.wind;
        }
        if change.cavok {
            result.cavok = true;
            result.visibility = None;
            result.minimum_visibility = None;
            result.weather.clear();
            result.no_significant_weather = false;
            result.sky.clear();
            return result;
        }
        let leaves_cavok = self.cavok
            && (change.visibility.is_some()
                || !change.sky.is_empty()
                || !change.weather.is_empty());
        if leaves_cavok {
            // CAVOK endet: Was die Gruppe nicht neu nennt, gilt weiter wie
            // unter CAVOK.
            result.cavok = false;
            result.visibility = Some(Visibility::ten_kilometers_or_more());
            result.sky = vec![SkyGroup::NoSignificantCloud];
        }
        if change.visibility.is_some() {
            result.visibility = change.visibility;
            result.minimum_visibility = change.minimum_visibility;
        }
        if !change.weather.is_empty() {
            result.weather.clone_from(&change.weather);
            result.no_significant_weather = false;
        } else if change.no_significant_weather {
            result.weather.clear();
            result.no_significant_weather = true;
        }
        if !change.sky.is_empty() {
            result.sky.clone_from(&change.sky);
        }
        result
    }
}

fn digits(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 4 || !text.bytes().all(|b| b.is_ascii_digit()) {
        None
    } else {
        text.parse().ok()
    }
}

fn course(degrees: u32) -> Option<TrueCourse> {
    if degrees > 360 {
        return None;
    }
    TrueCourse::from_degrees(f64::from(degrees % 360)).ok()
}

/// Liest eine Windgruppe wie `17007KT`, `VRB02KT`, `19010G20KT`,
/// `/////KT` oder `24008MPS`.
#[must_use]
pub fn parse_wind(token: &str) -> Option<SurfaceWind> {
    let (body, unit) = if let Some(body) = token.strip_suffix("KT") {
        (body, WindUnit::Knots)
    } else if let Some(body) = token.strip_suffix("MPS") {
        (body, WindUnit::MetersPerSecond)
    } else {
        (token.strip_suffix("KMH")?, WindUnit::KilometersPerHour)
    };
    let direction_text = body.get(..3)?;
    let rest = body.get(3..)?;
    let direction = match direction_text {
        "VRB" => Some(WindDirection::Variable),
        "///" => None,
        text => Some(WindDirection::From(course(digits(text)?)?)),
    };
    let (speed_text, gust_text) = match rest.split_once('G') {
        Some((speed, gust)) => (speed, Some(gust)),
        None => (rest, None),
    };
    let (speed, speed_is_minimum) = if speed_text == "//" {
        (None, false)
    } else {
        let (text, minimum) = match speed_text.strip_prefix('P') {
            Some(text) => (text, true),
            None => (speed_text, false),
        };
        if !(2..=3).contains(&text.len()) {
            return None;
        }
        (Some(unit.speed(digits(text)?)?), minimum)
    };
    let gust = match gust_text {
        Some(text) => {
            let text = text.strip_prefix('P').unwrap_or(text);
            if !(2..=3).contains(&text.len()) {
                return None;
            }
            Some(unit.speed(digits(text)?)?)
        }
        None => None,
    };
    Some(SurfaceWind {
        direction,
        speed,
        speed_is_minimum,
        gust,
        varying: None,
    })
}

#[derive(Clone, Copy)]
enum WindUnit {
    Knots,
    MetersPerSecond,
    KilometersPerHour,
}

impl WindUnit {
    fn speed(self, value: u32) -> Option<Speed> {
        let value = f64::from(value);
        match self {
            Self::Knots => Speed::from_kt(value),
            Self::MetersPerSecond => Speed::from_mps(value),
            Self::KilometersPerHour => Speed::from_kmh(value),
        }
        .ok()
    }
}

/// Liest die Grenzen einer schwankenden Windrichtung wie `120V200`.
#[must_use]
pub fn parse_wind_variation(token: &str) -> Option<(TrueCourse, TrueCourse)> {
    if token.len() != 7 {
        return None;
    }
    let (from, to) = token.split_once('V')?;
    if from.len() != 3 || to.len() != 3 {
        return None;
    }
    Some((course(digits(from)?)?, course(digits(to)?)?))
}

const COMPASS_POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

/// Eine Sichtgruppe in Metern.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum MetricVisibility {
    /// Die vorherrschende Sicht (`4600`, `9999`, `0600NDV`).
    Prevailing(Visibility),
    /// Die geringste Sicht in einer Richtung (`0550NW`).
    Directional(Distance),
}

pub(crate) fn parse_metric_visibility(token: &str) -> Option<MetricVisibility> {
    let value = digits(token.get(..4)?)?;
    let suffix = token.get(4..)?;
    let distance = Distance::from_m(f64::from(value)).ok()?;
    if suffix.is_empty() || suffix == "NDV" {
        if value == 9999 {
            return Some(MetricVisibility::Prevailing(
                Visibility::ten_kilometers_or_more(),
            ));
        }
        return Some(MetricVisibility::Prevailing(Visibility {
            distance,
            bound: Bound::Exact,
        }));
    }
    COMPASS_POINTS
        .contains(&suffix)
        .then_some(MetricVisibility::Directional(distance))
}

/// Liest einen Bruch oder eine ganze Zahl von Landmeilen, etwa `10`,
/// `1/2` oder `3/4`.
fn statute_miles(text: &str) -> Option<f64> {
    match text.split_once('/') {
        Some((numerator, denominator)) => {
            let numerator = digits(numerator)?;
            let denominator = digits(denominator)?;
            (denominator != 0 && numerator <= 99 && denominator <= 16)
                .then(|| f64::from(numerator) / f64::from(denominator))
        }
        None => digits(text).filter(|miles| *miles <= 999).map(f64::from),
    }
}

/// Liest eine Sicht in Landmeilen wie `10SM`, `1/2SM`, `M1/4SM` oder
/// `P6SM`. `whole` sind ganze Meilen aus der Gruppe davor (`1 1/2SM`).
pub(crate) fn parse_statute_visibility(token: &str, whole: Option<u32>) -> Option<Visibility> {
    let body = token.strip_suffix("SM")?;
    let (body, bound) = if let Some(body) = body.strip_prefix('M') {
        (body, Bound::LessThan)
    } else if let Some(body) = body.strip_prefix('P') {
        (body, Bound::AtLeast)
    } else {
        (body, Bound::Exact)
    };
    let miles = statute_miles(body)? + whole.map_or(0.0, f64::from);
    Some(Visibility {
        distance: Distance::from_m(miles * METERS_PER_STATUTE_MILE).ok()?,
        bound,
    })
}

/// Höhe einer Wolkengruppe: drei Ziffern in Hunderten von Fuß über dem
/// Platz.
fn hundreds_of_feet(text: &str) -> Option<HeightAgl> {
    if text.len() != 3 {
        return None;
    }
    HeightAgl::from_ft(f64::from(digits(text)?) * 100.0).ok()
}

/// Liest eine Gruppe zum Himmel wie `BKN005`, `OVC003///`, `SCT020CB`,
/// `VV002`, `VV///`, `NSC`, `NCD`, `SKC`, `CLR` oder `//////TCU`.
#[must_use]
pub fn parse_sky(token: &str) -> Option<SkyGroup> {
    match token {
        "NSC" => return Some(SkyGroup::NoSignificantCloud),
        "NCD" => return Some(SkyGroup::NoCloudDetected),
        "SKC" | "CLR" => return Some(SkyGroup::Clear),
        _ => {}
    }
    if let Some(height) = token.strip_prefix("VV") {
        return match height {
            "///" => Some(SkyGroup::VerticalVisibility(None)),
            text => hundreds_of_feet(text).map(|height| SkyGroup::VerticalVisibility(Some(height))),
        };
    }
    let cover = match token.get(..3)? {
        "FEW" => Some(CloudCover::Few),
        "SCT" => Some(CloudCover::Scattered),
        "BKN" => Some(CloudCover::Broken),
        "OVC" => Some(CloudCover::Overcast),
        "///" => None,
        _ => return None,
    };
    let base = match token.get(3..6)? {
        "///" => None,
        text => Some(hundreds_of_feet(text)?),
    };
    let kind = match token.get(6..)? {
        "" | "///" => None,
        "CB" => Some(CloudKind::Cumulonimbus),
        "TCU" => Some(CloudKind::ToweringCumulus),
        _ => return None,
    };
    Some(SkyGroup::Layer(CloudLayer { cover, base, kind }))
}

/// Ob `token` nur sagt, dass eine Gruppe fehlt: zwei oder mehr
/// Schrägstriche und sonst nichts.
pub(crate) fn is_missing_group(token: &str) -> bool {
    token.len() >= 2 && token.bytes().all(|b| b == b'/')
}

/// Ob `token` eine Pistensichtweite oder ein Pistenzustand ist
/// (`R33/0750N`, `R24/290062`, `R/SNOCLO`).
pub(crate) fn is_runway_group(token: &str) -> bool {
    let Some(rest) = token.strip_prefix('R') else {
        return false;
    };
    if rest.starts_with("/SNOCLO") {
        return true;
    }
    let Some((runway, state)) = rest.split_once('/') else {
        return false;
    };
    let number = runway.trim_end_matches(['L', 'C', 'R']);
    number.len() == 2
        && number.bytes().all(|b| b.is_ascii_digit())
        && runway.len() <= 3
        && !state.is_empty()
        && state
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'/')
}

/// Was beim Lesen einer Gruppe herauskam.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Taken {
    /// Die Gruppe gehört zu Wind, Sicht, Wetter oder Wolken und ist
    /// übernommen.
    Yes,
    /// Wie [`Taken::Yes`], und die folgende Gruppe gehört dazu und ist
    /// mitgelesen (`1 1/2SM`).
    WithNext,
    /// Die Gruppe ist keine davon.
    No,
}

/// Versucht, `token` als Gruppe zu Wind, Sicht, Wetter oder Wolken zu lesen,
/// und trägt sie in `conditions` ein. `next` ist die Gruppe danach.
pub(crate) fn take_group(token: &str, next: Option<&str>, conditions: &mut Conditions) -> Taken {
    if token == "CAVOK" {
        conditions.cavok = true;
        return Taken::Yes;
    }
    if token == "NSW" {
        conditions.no_significant_weather = true;
        return Taken::Yes;
    }
    if let Some(wind) = parse_wind(token) {
        // Die Grenzen der Schwankung kommen in einer eigenen Gruppe danach.
        let varying = conditions.wind.and_then(|wind| wind.varying);
        conditions.wind = Some(SurfaceWind { varying, ..wind });
        return Taken::Yes;
    }
    if let Some(varying) = parse_wind_variation(token) {
        if let Some(wind) = &mut conditions.wind {
            wind.varying = Some(varying);
        }
        return Taken::Yes;
    }
    if let Some(visibility) = parse_metric_visibility(token) {
        match visibility {
            MetricVisibility::Prevailing(value) if conditions.visibility.is_none() => {
                conditions.visibility = Some(value);
            }
            // Eine zweite Sicht ohne Richtung ist die geringste Sicht.
            MetricVisibility::Prevailing(value) => {
                conditions.minimum_visibility = Some(value.distance);
            }
            MetricVisibility::Directional(distance) => {
                conditions.minimum_visibility = Some(distance);
            }
        }
        return Taken::Yes;
    }
    if token == "////" {
        // Sicht nicht gemeldet.
        return Taken::Yes;
    }
    if let Some(visibility) = parse_statute_visibility(token, None) {
        conditions.visibility = Some(visibility);
        return Taken::Yes;
    }
    // Ganze Meilen vor einem Bruch: `1 1/2SM`.
    if let Some(whole) = digits(token).filter(|_| token.len() <= 2)
        && let Some(next) = next
        && next.contains('/')
        && let Some(visibility) = parse_statute_visibility(next, Some(whole))
    {
        conditions.visibility = Some(visibility);
        return Taken::WithNext;
    }
    if let Some(group) = parse_sky(token) {
        conditions.sky.push(group);
        return Taken::Yes;
    }
    if let Some(weather) = Weather::parse(token) {
        conditions.weather.push(weather);
        return Taken::Yes;
    }
    if is_runway_group(token) {
        return Taken::Yes;
    }
    Taken::No
}

#[cfg(test)]
mod tests {
    use ofd_units::HeightAgl;

    use super::{
        Bound, Ceiling, CloudCover, CloudKind, CloudLayer, Conditions, SkyGroup, Taken, Weather,
        WindDirection, is_runway_group, parse_sky, parse_wind, parse_wind_variation, take_group,
    };

    fn read(text: &str) -> Conditions {
        let tokens: Vec<&str> = text.split_whitespace().collect();
        let mut conditions = Conditions::default();
        let mut index = 0;
        while index < tokens.len() {
            match take_group(
                tokens[index],
                tokens.get(index + 1).copied(),
                &mut conditions,
            ) {
                Taken::Yes => index += 1,
                Taken::WithNext => index += 2,
                Taken::No => panic!("{} nicht gelesen", tokens[index]),
            }
        }
        conditions
    }

    /// WX-001: Windgruppen mit Richtung, umlaufend, Böen, in Knoten und in
    /// Metern je Sekunde.
    #[test]
    fn wx_001_wind_groups() {
        let wind = parse_wind("17007KT").unwrap();
        let WindDirection::From(from) = wind.direction.unwrap() else {
            panic!("Richtung erwartet");
        };
        assert_eq!(from.as_degrees(), 170.0);
        assert!((wind.speed.unwrap().as_kt() - 7.0).abs() < 1e-9);
        assert_eq!(wind.gust, None);
        assert!(!wind.is_calm());

        let gusty = parse_wind("19010G20KT").unwrap();
        assert!((gusty.gust.unwrap().as_kt() - 20.0).abs() < 1e-9);

        let variable = parse_wind("VRB02KT").unwrap();
        assert_eq!(variable.direction, Some(WindDirection::Variable));

        assert!(parse_wind("00000KT").unwrap().is_calm());
        // 360 Grad ist Nord.
        let north = parse_wind("36010KT").unwrap();
        assert_eq!(
            north.direction,
            Some(WindDirection::From(ofd_units::TrueCourse::NORTH))
        );

        let metric = parse_wind("24008MPS").unwrap();
        assert!((metric.speed.unwrap().as_mps() - 8.0).abs() < 1e-9);

        let strong = parse_wind("270P99KT").unwrap();
        assert!(strong.speed_is_minimum);

        let missing = parse_wind("/////KT").unwrap();
        assert_eq!(missing.direction, None);
        assert_eq!(missing.speed, None);

        let three = parse_wind("120105G120KT").unwrap();
        assert!((three.speed.unwrap().as_kt() - 105.0).abs() < 1e-9);

        for text in [
            "",
            "KT",
            "17007",
            "1707KT",
            "37007KT",
            "170007KTS",
            "17007G5KT",
            "ABC07KT",
            "17O07KT",
            "1700007KT",
            "170G20KT",
            "VRBKT",
            "17007GKT",
            "é7007KT",
        ] {
            assert_eq!(parse_wind(text), None, "{text}");
        }

        let (from, to) = parse_wind_variation("120V200").unwrap();
        assert_eq!((from.as_degrees(), to.as_degrees()), (120.0, 200.0));
        for text in ["120V20", "120200", "120V2000", "400V200", "12VV200"] {
            assert_eq!(parse_wind_variation(text), None, "{text}");
        }
    }

    /// WX-001: Sicht in Metern und in Landmeilen, mit Mindest- und
    /// Höchstwerten.
    #[test]
    fn wx_001_visibility_groups() {
        let metric = read("4600").visibility.unwrap();
        assert_eq!(
            (metric.distance.as_m(), metric.bound),
            (4600.0, Bound::Exact)
        );
        let far = read("9999").visibility.unwrap();
        assert_eq!((far.distance.as_m(), far.bound), (10_000.0, Bound::AtLeast));
        let ndv = read("0600NDV").visibility.unwrap();
        assert_eq!(ndv.distance.as_m(), 600.0);

        let directional = read("0600 0550NW");
        assert_eq!(directional.visibility.unwrap().distance.as_m(), 600.0);
        assert_eq!(directional.minimum_visibility.unwrap().as_m(), 550.0);
        let second = read("0450 0400");
        assert_eq!(second.visibility.unwrap().distance.as_m(), 450.0);
        assert_eq!(second.minimum_visibility.unwrap().as_m(), 400.0);

        let ten = read("10SM").visibility.unwrap();
        assert!((ten.distance.as_m() - 16_093.44).abs() < 1e-6);
        let half = read("1/2SM").visibility.unwrap();
        assert!((half.distance.as_m() - 804.672).abs() < 1e-6);
        let mixed = read("1 1/2SM").visibility.unwrap();
        assert!((mixed.distance.as_m() - 2414.016).abs() < 1e-6);
        let below = read("M1/4SM").visibility.unwrap();
        assert_eq!(below.bound, Bound::LessThan);
        let above = read("P6SM").visibility.unwrap();
        assert_eq!(above.bound, Bound::AtLeast);

        assert!(read("CAVOK").cavok);
        assert_eq!(
            read("CAVOK").effective_visibility().unwrap().bound,
            Bound::AtLeast
        );
        // Nicht gemeldete Sicht wird gelesen und bleibt leer.
        assert_eq!(read("////").visibility, None);
    }

    /// WX-001: Wolkengruppen, Vertikalsicht und die Kürzel für „keine
    /// Wolken“; daraus die Hauptwolkenuntergrenze.
    #[test]
    fn wx_001_sky_groups_and_ceiling() {
        let feet = |value: f64| HeightAgl::from_ft(value).unwrap();
        assert_eq!(
            parse_sky("BKN005"),
            Some(SkyGroup::Layer(CloudLayer {
                cover: Some(CloudCover::Broken),
                base: Some(feet(500.0)),
                kind: None,
            }))
        );
        assert_eq!(
            parse_sky("SCT020CB"),
            Some(SkyGroup::Layer(CloudLayer {
                cover: Some(CloudCover::Scattered),
                base: Some(feet(2000.0)),
                kind: Some(CloudKind::Cumulonimbus),
            }))
        );
        assert_eq!(
            parse_sky("OVC003///"),
            Some(SkyGroup::Layer(CloudLayer {
                cover: Some(CloudCover::Overcast),
                base: Some(feet(300.0)),
                kind: None,
            }))
        );
        assert_eq!(
            parse_sky("//////TCU"),
            Some(SkyGroup::Layer(CloudLayer {
                cover: None,
                base: None,
                kind: Some(CloudKind::ToweringCumulus),
            }))
        );
        assert_eq!(
            parse_sky("VV002"),
            Some(SkyGroup::VerticalVisibility(Some(feet(200.0))))
        );
        assert_eq!(parse_sky("VV///"), Some(SkyGroup::VerticalVisibility(None)));
        for text in [
            "", "BKN", "BKN05", "BKN0055", "BKNABC", "XXX005", "BKN005XX", "VV", "VV02", "OVCé05",
        ] {
            assert_eq!(parse_sky(text), None, "{text}");
        }

        assert_eq!(read("FEW007 OVC026").ceiling(), Ceiling::At(feet(2600.0)));
        assert_eq!(read("BKN005 OVC017").ceiling(), Ceiling::At(feet(500.0)));
        assert_eq!(read("FEW003").ceiling(), Ceiling::None);
        assert_eq!(read("NSC").ceiling(), Ceiling::None);
        assert_eq!(read("NCD").ceiling(), Ceiling::None);
        assert_eq!(read("CAVOK").ceiling(), Ceiling::None);
        assert_eq!(read("VV002").ceiling(), Ceiling::At(feet(200.0)));
        assert_eq!(read("VV///").ceiling(), Ceiling::Unknown);
        assert_eq!(read("BKN///").ceiling(), Ceiling::Unknown);
        assert_eq!(read("9999").ceiling(), Ceiling::NotReported);
        // Eine bekannte Schicht unter 500 ft entscheidet auch neben einer
        // unbekannten; eine höhere nicht.
        assert_eq!(read("OVC003 //////CB").ceiling(), Ceiling::At(feet(300.0)));
        assert_eq!(read("OVC030 //////CB").ceiling(), Ceiling::Unknown);
    }

    /// WX-001: Wettergruppen werden nur gelesen, wenn sie aus bekannten
    /// Kürzeln bestehen, und stehen als Klartext da.
    #[test]
    fn wx_001_weather_groups() {
        let cases = [
            ("BR", "feuchter Dunst"),
            ("FG", "Nebel"),
            ("FZFG", "gefrierend Nebel"),
            ("-RA", "leichter Regen"),
            ("+TSRA", "starker Gewitter Regen"),
            ("-FZDZ", "leichter gefrierend Sprühregen"),
            ("BCFG", "in Schwaden Nebel"),
            ("MIFG", "flach Nebel"),
            ("DZRA", "Sprühregen Regen"),
            ("-RADZ", "leichter Regen Sprühregen"),
            ("VCSH", "Schauer in der Nähe"),
            ("SHSN", "Schauer Schnee"),
            ("TS", "Gewitter"),
        ];
        for (code, text) in cases {
            let weather = Weather::parse(code).unwrap_or_else(|| panic!("{code}"));
            assert_eq!(weather.code(), code);
            assert_eq!(weather.to_string(), text, "{code}");
        }
        assert!(Weather::parse("+TSRA").unwrap().is_thunderstorm());
        assert!(Weather::parse("FZFG").unwrap().is_freezing());
        for text in [
            "", "-", "+", "VC", "BLU", "RED", "AMB", "WHT", "GRN", "NOSIG", "RAX", "R", "RAFZ",
            "Q1028", "AUTO", "RMK", "ÄRA", "-é",
        ] {
            assert_eq!(Weather::parse(text), None, "{text}");
        }
    }

    /// WX-001: Pistensichtweite und Pistenzustand werden erkannt und
    /// übergangen.
    #[test]
    fn wx_001_runway_groups_are_recognised() {
        for text in [
            "R33/0750N",
            "R15/0800N",
            "R28/0800U",
            "R27/0550D",
            "R08L/1100N",
            "R24/290062",
            "R/SNOCLO",
            "R06/P2000",
        ] {
            assert!(is_runway_group(text), "{text}");
        }
        for text in [
            "RA",
            "RMK",
            "R3/0750",
            "R33",
            "R33/",
            "RED",
            "R334/0750",
            "R33/07é0",
        ] {
            assert!(!is_runway_group(text), "{text}");
        }
    }

    /// WX-010: Eine Änderungsgruppe ersetzt, was sie nennt, und lässt den
    /// Rest stehen; CAVOK räumt alles ab, und nach CAVOK gilt weiter, was
    /// CAVOK bedeutet.
    #[test]
    fn wx_010_change_groups_replace_what_they_name() {
        let base = read("19005KT 6000 BR OVC005");
        let cleared = base.changed_by(&read("CAVOK"));
        assert!(cleared.cavok);
        assert!(cleared.weather.is_empty());
        assert_eq!(cleared.ceiling(), Ceiling::None);
        assert_eq!(cleared.wind, base.wind);

        let lower = base.changed_by(&read("1200 BCFG OVC001"));
        assert_eq!(lower.visibility.unwrap().distance.as_m(), 1200.0);
        assert_eq!(lower.weather[0].code(), "BCFG");
        assert_eq!(
            lower.ceiling(),
            Ceiling::At(HeightAgl::from_ft(100.0).unwrap())
        );

        let only_cloud = base.changed_by(&read("SCT005"));
        assert_eq!(only_cloud.visibility, base.visibility);
        assert_eq!(only_cloud.weather, base.weather);
        assert_eq!(only_cloud.ceiling(), Ceiling::None);

        let dry = base.changed_by(&read("9999 NSW"));
        assert!(dry.weather.is_empty());
        assert!(dry.no_significant_weather);

        let from_cavok = read("17010KT CAVOK").changed_by(&read("BKN012"));
        assert!(!from_cavok.cavok);
        assert_eq!(from_cavok.visibility.unwrap().bound, Bound::AtLeast);
        assert_eq!(
            from_cavok.ceiling(),
            Ceiling::At(HeightAgl::from_ft(1200.0).unwrap())
        );
        let rain = read("17010KT CAVOK").changed_by(&read("4000 RA"));
        assert_eq!(rain.visibility.unwrap().distance.as_m(), 4000.0);
        assert_eq!(rain.sky, vec![SkyGroup::NoSignificantCloud]);
    }
}
