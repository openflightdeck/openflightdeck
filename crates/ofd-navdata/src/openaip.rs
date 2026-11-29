//! Import aus openAIP (<https://www.openaip.net>).
//!
//! Gelesen wird das JSON der openAIP-Core-API, Version 1: entweder die
//! Antwort einer Listenabfrage (`{"items": [...]}`) oder eine Datei, die nur
//! das Array der Datensätze enthält. Die Feldnamen und Schlüsselzahlen folgen
//! der veröffentlichten Schnittstellenbeschreibung
//! (<https://docs.openaip.net>, Stand 28.11.2026).
//!
//! # Was der Import festlegt
//!
//! - **Unbekannte Art oder Klasse:** Der Datensatz bleibt mit „unbekannt“
//!   erhalten, dazu ein Hinweis.
//! - **Zusätzliche Grenzen** (`lowerLimitMin`, `upperLimitMax`): Als
//!   Obergrenze gilt die Höchstgrenze, als Untergrenze die normale. Der
//!   Luftraum wird dadurch eher zu groß als zu klein; dazu ein Hinweis.
//! - **„Unbegrenzt“** kennt die Schnittstelle nicht als eigenen Wert. Sehr
//!   hohe Obergrenzen werden unverändert übernommen und fallen in der
//!   Plausibilitätsprüfung auf, statt geraten zu werden.
//! - **Löcher und mehrteilige Flächen** bildet das Modell nicht ab. Solche
//!   Lufträume werden nicht übernommen und stoppen die Veröffentlichung.
//! - **Befristungen** (`activeFrom`, `activeUntil`) werden übernommen. Die
//!   Betriebszeiten je Wochentag (`hoursOfOperation`) noch nicht; ein
//!   Luftraum gilt innerhalb seiner Befristung als durchgehend aktiv.
//! - **Hindernisse ohne Höhenangabe** bleiben im Bestand, ihre Höhe ist dann
//!   unbekannt. Im Export für Deutschland vom 28.11.2026 betrifft das rund
//!   vier von fünf Hindernissen.

use ofd_geo::{LatLon, VerticalBounds, VerticalLimit};
use ofd_units::{AltitudeAmsl, Distance, FlightLevel, HeightAgl, TrueCourse};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::{
    Activation, Airport, AirportKind, Airspace, AirspaceClass, AirspaceKind, AirspaceShape,
    CalendarDate, Frequency, FrequencyKind, Import, Issue, IssueKind, Navaid, NavaidKind,
    NavdataError, Obstacle, ObstacleKind, Origin, RadioFrequency, ReportingPoint, Runway,
    RunwayStatus, Severity, Source, Surface, UtcTime,
};

// Schlüsselzahlen der Schnittstelle.
const UNIT_METER: i64 = 0;
const UNIT_FEET: i64 = 1;
const UNIT_FLIGHT_LEVEL: i64 = 6;
const DATUM_GND: i64 = 0;
const DATUM_MSL: i64 = 1;
const DATUM_STD: i64 = 2;
const FREQUENCY_KHZ: i64 = 1;
const FREQUENCY_MHZ: i64 = 2;

/// Liest Lufträume. `as_of` ist der Tag, an dem die Daten geholt wurden.
pub fn airspaces(json: &str, as_of: CalendarDate) -> Result<Import<Airspace>, NavdataError> {
    import(json, "openAIP-Lufträume", as_of, convert_airspace)
}

/// Liest Flugplätze.
pub fn airports(json: &str, as_of: CalendarDate) -> Result<Import<Airport>, NavdataError> {
    import(json, "openAIP-Flugplätze", as_of, convert_airport)
}

/// Liest Funknavigationsanlagen.
pub fn navaids(json: &str, as_of: CalendarDate) -> Result<Import<Navaid>, NavdataError> {
    import(json, "openAIP-Navaids", as_of, convert_navaid)
}

/// Liest Hindernisse.
pub fn obstacles(json: &str, as_of: CalendarDate) -> Result<Import<Obstacle>, NavdataError> {
    import(json, "openAIP-Hindernisse", as_of, convert_obstacle)
}

/// Liest Meldepunkte.
pub fn reporting_points(
    json: &str,
    as_of: CalendarDate,
) -> Result<Import<ReportingPoint>, NavdataError> {
    import(json, "openAIP-Meldepunkte", as_of, convert_reporting_point)
}

// ---------------------------------------------------------------------------
// Gemeinsames Gerüst
// ---------------------------------------------------------------------------

/// Antwort einer Listenabfrage oder das nackte Array.
#[derive(Deserialize)]
#[serde(untagged)]
enum Listing {
    Page { items: Vec<Value> },
    Plain(Vec<Value>),
}

/// Was beim Umwandeln eines Datensatzes bekannt ist, und wohin Mängel gehen.
struct Context<'a> {
    record_id: String,
    name: String,
    as_of: CalendarDate,
    issues: &'a mut Vec<Issue>,
}

impl Context<'_> {
    fn origin(&self) -> Origin {
        Origin {
            source: Source::OpenAip,
            record_id: self.record_id.clone(),
            as_of: self.as_of,
        }
    }

    fn report(&mut self, severity: Severity, kind: IssueKind, detail: impl Into<String>) {
        self.issues.push(Issue {
            severity,
            kind,
            source: Source::OpenAip,
            record_id: self.record_id.clone(),
            name: self.name.clone(),
            detail: detail.into(),
        });
    }

    /// Meldet einen Mangel, wegen dem der Datensatz nicht übernommen wird.
    fn reject<T>(&mut self, kind: IssueKind, detail: impl Into<String>) -> Option<T> {
        self.report(Severity::Blocking, kind, detail);
        None
    }

    fn warn(&mut self, kind: IssueKind, detail: impl Into<String>) {
        self.report(Severity::Warning, kind, detail);
    }
}

fn import<R, T>(
    json: &str,
    what: &'static str,
    as_of: CalendarDate,
    convert: fn(R, &mut Context<'_>) -> Option<T>,
) -> Result<Import<T>, NavdataError>
where
    R: DeserializeOwned,
{
    let listing: Listing = serde_json::from_str(json).map_err(|err| NavdataError::Format {
        what,
        detail: err.to_string(),
    })?;
    let values = match listing {
        Listing::Page { items } | Listing::Plain(items) => items,
    };

    let mut records = Vec::with_capacity(values.len());
    let mut issues = Vec::new();
    for value in values {
        let text = |key: &str| {
            value
                .get(key)
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let mut context = Context {
            record_id: text("_id"),
            name: text("name"),
            as_of,
            issues: &mut issues,
        };
        if context.record_id.is_empty() {
            context.report(
                Severity::Blocking,
                IssueKind::Malformed,
                "Kennung `_id` fehlt",
            );
            continue;
        }
        match serde_json::from_value::<R>(value) {
            Ok(raw) => {
                if let Some(record) = convert(raw, &mut context) {
                    records.push(record);
                }
            }
            Err(err) => context.report(Severity::Blocking, IssueKind::Malformed, err.to_string()),
        }
    }
    Ok(Import { records, issues })
}

/// GeoJSON-Geometrie, noch ungeprüft.
#[derive(Deserialize)]
struct RawGeometry {
    #[serde(rename = "type")]
    kind: String,
    coordinates: Value,
}

/// Wert mit Einheit und Bezug, wie ihn die Schnittstelle für Höhen liefert.
#[derive(Deserialize, Clone, Copy)]
struct RawMeasure {
    value: f64,
    unit: Option<i64>,
    #[serde(rename = "referenceDatum")]
    reference_datum: Option<i64>,
}

/// Liest `[Länge, Breite]` (GeoJSON-Reihenfolge).
fn position(value: &Value) -> Result<LatLon, String> {
    let pair = value.as_array().ok_or("Koordinate ist kein Array")?;
    let lon = pair.first().and_then(Value::as_f64);
    let lat = pair.get(1).and_then(Value::as_f64);
    match (lat, lon) {
        (Some(lat), Some(lon)) => LatLon::new(lat, lon).map_err(|err| err.to_string()),
        _ => Err("Koordinate ohne Länge und Breite".to_owned()),
    }
}

fn point(geometry: &RawGeometry) -> Result<LatLon, String> {
    if geometry.kind != "Point" {
        return Err(format!(
            "Geometrie ist „{}“, erwartet „Point“",
            geometry.kind
        ));
    }
    position(&geometry.coordinates)
}

/// Höhe in Metern über dem Meer, wie bei Flugplätzen, Navaids und Hindernissen.
fn elevation_amsl(raw: RawMeasure) -> Result<AltitudeAmsl, String> {
    if raw.unit.unwrap_or(UNIT_METER) != UNIT_METER
        || raw.reference_datum.unwrap_or(DATUM_MSL) != DATUM_MSL
    {
        return Err("Höhe nicht in Metern über dem Meer".to_owned());
    }
    AltitudeAmsl::from_m(raw.value).map_err(|err| err.to_string())
}

fn non_empty(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

// ---------------------------------------------------------------------------
// Lufträume
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RawAirspace {
    #[serde(rename = "type")]
    kind: i64,
    #[serde(rename = "icaoClass")]
    icao_class: i64,
    geometry: RawGeometry,
    #[serde(rename = "upperLimit")]
    upper_limit: RawMeasure,
    #[serde(rename = "lowerLimit")]
    lower_limit: RawMeasure,
    #[serde(rename = "upperLimitMax")]
    upper_limit_max: Option<RawMeasure>,
    #[serde(rename = "lowerLimitMin")]
    lower_limit_min: Option<RawMeasure>,
    #[serde(rename = "onDemand", default)]
    on_demand: bool,
    #[serde(rename = "onRequest", default)]
    on_request: bool,
    #[serde(rename = "byNotam", default)]
    by_notam: bool,
    #[serde(default)]
    frequencies: Vec<RawFrequency>,
    #[serde(rename = "activeFrom")]
    active_from: Option<String>,
    #[serde(rename = "activeUntil")]
    active_until: Option<String>,
}

fn convert_airspace(raw: RawAirspace, context: &mut Context<'_>) -> Option<Airspace> {
    if context.name.is_empty() {
        return context.reject(IssueKind::Malformed, "Name fehlt");
    }
    let corners = match polygon(&raw.geometry) {
        Ok(corners) => corners,
        Err((kind, detail)) => return context.reject(kind, detail),
    };

    let limit = |raw: RawMeasure, what: &str| {
        vertical_limit(raw).map_err(|detail| format!("{what}: {detail}"))
    };
    let lower = match limit(raw.lower_limit, "Untergrenze") {
        Ok(limit) => limit,
        Err(detail) => return context.reject(IssueKind::InvalidVerticalLimits, detail),
    };
    let mut upper = match limit(raw.upper_limit, "Obergrenze") {
        Ok(limit) => limit,
        Err(detail) => return context.reject(IssueKind::InvalidVerticalLimits, detail),
    };

    let mut upper_maximum = None;
    if let Some(extra) = raw.upper_limit_max {
        match limit(extra, "Höchst-Obergrenze") {
            Ok(maximum) => {
                context.warn(
                    IssueKind::AdditionalLimit,
                    format!("Obergrenze {upper}, höchstens {maximum}; übernommen wird {maximum}"),
                );
                upper = maximum;
                upper_maximum = Some(maximum);
            }
            Err(detail) => return context.reject(IssueKind::InvalidVerticalLimits, detail),
        }
    }
    let mut lower_minimum = None;
    if let Some(extra) = raw.lower_limit_min {
        match limit(extra, "Mindest-Untergrenze") {
            Ok(minimum) => {
                context.warn(
                    IssueKind::AdditionalLimit,
                    format!("Untergrenze {lower}, mindestens {minimum}; übernommen wird {lower}"),
                );
                lower_minimum = Some(minimum);
            }
            Err(detail) => return context.reject(IssueKind::InvalidVerticalLimits, detail),
        }
    }

    let vertical = match VerticalBounds::new(lower, upper) {
        Ok(vertical) => vertical,
        Err(err) => {
            return context.reject(
                IssueKind::InvalidVerticalLimits,
                format!("{lower} bis {upper}: {err}"),
            );
        }
    };
    let shape = match AirspaceShape::new(corners, vertical) {
        Ok(shape) => shape,
        Err(err) => return context.reject(IssueKind::InvalidGeometry, err.to_string()),
    };

    // Eine Befristung, die sich nicht lesen lässt, wird nicht verworfen: Der
    // Luftraum würde sonst unbefristet erscheinen.
    let time = |text: Option<&str>| text.map(UtcTime::parse).transpose();
    let (active_from, active_until) = match (
        time(raw.active_from.as_deref()),
        time(raw.active_until.as_deref()),
    ) {
        (Ok(from), Ok(until)) => (from, until),
        (Err(err), _) | (_, Err(err)) => {
            return context.reject(IssueKind::Malformed, format!("Gültigkeit: {err}"));
        }
    };

    let kind = airspace_kind(raw.kind);
    if kind == AirspaceKind::Unknown {
        context.warn(
            IssueKind::UnknownCode,
            format!("unbekannte Luftraumart {}", raw.kind),
        );
    }
    let class = airspace_class(raw.icao_class);
    if class == AirspaceClass::Unknown {
        context.warn(
            IssueKind::UnknownCode,
            format!("unbekannte Luftraumklasse {}", raw.icao_class),
        );
    }

    // Eine Frequenz, die sich nicht lesen lässt, fehlt lieber, als dass der
    // ganze Luftraum fehlt.
    let mut frequencies = Vec::with_capacity(raw.frequencies.len());
    for frequency in raw.frequencies {
        match convert_frequency(frequency) {
            Ok(frequency) => frequencies.push(frequency),
            Err(detail) => {
                context.warn(
                    IssueKind::Malformed,
                    format!("Frequenz ausgelassen: {detail}"),
                );
            }
        }
    }

    Some(Airspace {
        name: context.name.clone(),
        class,
        kind,
        shape,
        lower_minimum,
        upper_maximum,
        activation: Activation {
            by_notam: raw.by_notam,
            on_request: raw.on_request,
            on_demand: raw.on_demand,
        },
        active_from,
        active_until,
        frequencies,
        origin: context.origin(),
    })
}

/// Ecken eines GeoJSON-Polygons mit genau einem geschlossenen Ring, ohne die
/// wiederholte erste Ecke.
fn polygon(geometry: &RawGeometry) -> Result<Vec<LatLon>, (IssueKind, String)> {
    if geometry.kind != "Polygon" {
        return Err((
            IssueKind::UnsupportedGeometry,
            format!("Geometrie ist „{}“, erwartet „Polygon“", geometry.kind),
        ));
    }
    let malformed = |detail: &str| (IssueKind::Malformed, detail.to_owned());
    let rings = geometry
        .coordinates
        .as_array()
        .ok_or_else(|| malformed("Polygon ohne Ringe"))?;
    let [ring] = rings.as_slice() else {
        return Err((
            IssueKind::UnsupportedGeometry,
            format!(
                "Polygon mit {} Ringen; Löcher werden nicht abgebildet",
                rings.len()
            ),
        ));
    };
    let positions = ring
        .as_array()
        .ok_or_else(|| malformed("Ring ist kein Array"))?;

    let mut corners = Vec::with_capacity(positions.len());
    for value in positions {
        corners.push(position(value).map_err(|detail| (IssueKind::InvalidGeometry, detail))?);
    }
    let closed = match (corners.first(), corners.last()) {
        (Some(first), Some(last)) => corners.len() >= 2 && first == last,
        _ => false,
    };
    if !closed {
        return Err((
            IssueKind::OpenPolygon,
            "erste und letzte Ecke sind nicht gleich".to_owned(),
        ));
    }
    corners.pop();
    Ok(corners)
}

fn vertical_limit(raw: RawMeasure) -> Result<VerticalLimit, String> {
    let (Some(unit), Some(datum)) = (raw.unit, raw.reference_datum) else {
        return Err("Einheit oder Bezug fehlt".to_owned());
    };
    let units = |err: ofd_units::UnitsError| err.to_string();
    match (unit, datum) {
        (UNIT_FEET | UNIT_METER, DATUM_GND) if raw.value == 0.0 => Ok(VerticalLimit::Ground),
        (UNIT_FEET, DATUM_GND) => Ok(VerticalLimit::Agl(
            HeightAgl::from_ft(raw.value).map_err(units)?,
        )),
        (UNIT_METER, DATUM_GND) => Ok(VerticalLimit::Agl(
            HeightAgl::from_m(raw.value).map_err(units)?,
        )),
        (UNIT_FEET, DATUM_MSL) => Ok(VerticalLimit::Amsl(
            AltitudeAmsl::from_ft(raw.value).map_err(units)?,
        )),
        (UNIT_METER, DATUM_MSL) => Ok(VerticalLimit::Amsl(
            AltitudeAmsl::from_m(raw.value).map_err(units)?,
        )),
        (UNIT_FLIGHT_LEVEL, DATUM_STD) => Ok(VerticalLimit::FlightLevel(
            FlightLevel::from_pressure_altitude_ft(raw.value * 100.0).map_err(units)?,
        )),
        (UNIT_FEET, DATUM_STD) => Ok(VerticalLimit::FlightLevel(
            FlightLevel::from_pressure_altitude_ft(raw.value).map_err(units)?,
        )),
        (UNIT_FLIGHT_LEVEL, _) => Err(format!(
            "Flugfläche {} mit Bezug {datum} statt Standarddruck",
            raw.value
        )),
        _ => Err(format!(
            "unbekannte Einheit {unit} oder unbekannter Bezug {datum}"
        )),
    }
}

fn airspace_class(code: i64) -> AirspaceClass {
    match code {
        0 => AirspaceClass::A,
        1 => AirspaceClass::B,
        2 => AirspaceClass::C,
        3 => AirspaceClass::D,
        4 => AirspaceClass::E,
        5 => AirspaceClass::F,
        6 => AirspaceClass::G,
        8 => AirspaceClass::Unclassified,
        _ => AirspaceClass::Unknown,
    }
}

fn airspace_kind(code: i64) -> AirspaceKind {
    match code {
        0 => AirspaceKind::Other,
        1 => AirspaceKind::Restricted,
        2 => AirspaceKind::Danger,
        3 => AirspaceKind::Prohibited,
        4 => AirspaceKind::Ctr,
        5 => AirspaceKind::Tmz,
        6 => AirspaceKind::Rmz,
        7 => AirspaceKind::Tma,
        8 => AirspaceKind::Tra,
        9 => AirspaceKind::Tsa,
        10 => AirspaceKind::Fir,
        11 => AirspaceKind::Uir,
        12 => AirspaceKind::Adiz,
        13 => AirspaceKind::Atz,
        14 => AirspaceKind::Matz,
        15 => AirspaceKind::Airway,
        16 => AirspaceKind::MilitaryTrainingRoute,
        17 => AirspaceKind::AlertArea,
        18 => AirspaceKind::WarningArea,
        19 => AirspaceKind::ProtectedArea,
        20 => AirspaceKind::HelicopterTrafficZone,
        21 => AirspaceKind::GlidingSector,
        22 => AirspaceKind::TransponderSetting,
        23 => AirspaceKind::TrafficInformationZone,
        24 => AirspaceKind::TrafficInformationArea,
        25 => AirspaceKind::MilitaryTrainingArea,
        26 => AirspaceKind::ControlArea,
        27 => AirspaceKind::AccSector,
        28 => AirspaceKind::SportingActivity,
        29 => AirspaceKind::LowOverflightRestriction,
        30 => AirspaceKind::MilitaryRoute,
        31 => AirspaceKind::FeedingRoute,
        32 => AirspaceKind::VfrSector,
        33 => AirspaceKind::FisSector,
        34 => AirspaceKind::LowerTrafficArea,
        35 => AirspaceKind::UpperTrafficArea,
        36 => AirspaceKind::MilitaryCtr,
        _ => AirspaceKind::Unknown,
    }
}

// ---------------------------------------------------------------------------
// Flugplätze
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RawAirport {
    #[serde(rename = "type")]
    kind: i64,
    #[serde(rename = "icaoCode")]
    icao_code: Option<String>,
    geometry: RawGeometry,
    elevation: Option<RawMeasure>,
    #[serde(default)]
    ppr: bool,
    #[serde(default)]
    private: bool,
    #[serde(default)]
    runways: Vec<RawRunway>,
    #[serde(default)]
    frequencies: Vec<RawFrequency>,
}

#[derive(Deserialize)]
struct RawRunway {
    designator: Option<String>,
    #[serde(rename = "trueHeading")]
    true_heading: Option<f64>,
    operations: Option<i64>,
    surface: Option<RawSurface>,
    dimension: Option<RawDimension>,
}

#[derive(Deserialize)]
struct RawSurface {
    #[serde(rename = "mainComposite")]
    main_composite: Option<i64>,
}

#[derive(Deserialize)]
struct RawDimension {
    length: Option<RawMeasure>,
    width: Option<RawMeasure>,
}

#[derive(Deserialize)]
struct RawFrequency {
    value: Option<String>,
    unit: Option<i64>,
    #[serde(rename = "type")]
    kind: Option<i64>,
    name: Option<String>,
    #[serde(default)]
    primary: bool,
}

fn convert_airport(raw: RawAirport, context: &mut Context<'_>) -> Option<Airport> {
    if context.name.is_empty() {
        return context.reject(IssueKind::Malformed, "Name fehlt");
    }
    let position = match point(&raw.geometry) {
        Ok(position) => position,
        Err(detail) => return context.reject(IssueKind::InvalidGeometry, detail),
    };
    let elevation = match raw.elevation.map(elevation_amsl).transpose() {
        Ok(elevation) => elevation,
        Err(detail) => return context.reject(IssueKind::Malformed, detail),
    };
    let kind = airport_kind(raw.kind);
    if kind == AirportKind::Unknown {
        context.warn(
            IssueKind::UnknownCode,
            format!("unbekannte Flugplatzart {}", raw.kind),
        );
    }

    let mut runways = Vec::with_capacity(raw.runways.len());
    for runway in raw.runways {
        match convert_runway(runway) {
            Ok(runway) => runways.push(runway),
            Err(detail) => {
                context.warn(IssueKind::Malformed, format!("Piste ausgelassen: {detail}"))
            }
        }
    }
    let mut frequencies = Vec::with_capacity(raw.frequencies.len());
    for frequency in raw.frequencies {
        match convert_frequency(frequency) {
            Ok(frequency) => frequencies.push(frequency),
            Err(detail) => {
                context.warn(
                    IssueKind::Malformed,
                    format!("Frequenz ausgelassen: {detail}"),
                );
            }
        }
    }

    Some(Airport {
        name: context.name.clone(),
        icao: non_empty(raw.icao_code),
        kind,
        position,
        elevation,
        runways,
        frequencies,
        ppr: raw.ppr,
        private_use: raw.private,
        origin: context.origin(),
    })
}

fn convert_runway(raw: RawRunway) -> Result<Runway, String> {
    let designator = non_empty(raw.designator).ok_or("Bezeichnung fehlt")?;
    let true_heading = match raw.true_heading {
        Some(degrees) if (0.0..=360.0).contains(&degrees) => {
            Some(TrueCourse::from_degrees(degrees).map_err(|err| err.to_string())?)
        }
        Some(degrees) => {
            return Err(format!(
                "{designator}: Richtung {degrees}° außerhalb 0 bis 360"
            ));
        }
        None => None,
    };
    let meters = |measure: Option<RawMeasure>, what: &str| -> Result<Option<Distance>, String> {
        match measure {
            None => Ok(None),
            Some(raw) if raw.unit.unwrap_or(UNIT_METER) == UNIT_METER && raw.value > 0.0 => Ok(
                Some(Distance::from_m(raw.value).map_err(|err| err.to_string())?),
            ),
            Some(raw) => Err(format!("{designator}: {what} {} unbrauchbar", raw.value)),
        }
    };
    let (length, width) = match raw.dimension {
        Some(dimension) => (
            meters(dimension.length, "Länge")?,
            meters(dimension.width, "Breite")?,
        ),
        None => (None, None),
    };
    let surface = match raw.surface.and_then(|surface| surface.main_composite) {
        Some(0 | 5) => Surface::Asphalt,
        Some(1) => Surface::Concrete,
        Some(2) => Surface::Grass,
        Some(3) => Surface::Sand,
        Some(4) => Surface::Water,
        Some(12) => Surface::Gravel,
        Some(13) => Surface::Earth,
        Some(22) | None => Surface::Unknown,
        Some(_) => Surface::Other,
    };
    let status = match raw.operations {
        Some(0) => RunwayStatus::Active,
        Some(1) => RunwayStatus::TemporarilyClosed,
        Some(2) => RunwayStatus::Closed,
        _ => RunwayStatus::Unknown,
    };
    Ok(Runway {
        designator,
        true_heading,
        length,
        width,
        surface,
        status,
    })
}

fn radio_frequency(value: Option<&str>, unit: Option<i64>) -> Result<RadioFrequency, String> {
    let text = value.ok_or("Wert fehlt")?;
    let number: f64 = text
        .trim()
        .parse()
        .map_err(|_| format!("„{text}“ ist keine Zahl"))?;
    let frequency = match unit.unwrap_or(FREQUENCY_MHZ) {
        FREQUENCY_MHZ => RadioFrequency::from_mhz(number),
        FREQUENCY_KHZ => RadioFrequency::from_khz(number),
        other => return Err(format!("unbekannte Frequenzeinheit {other}")),
    };
    frequency.map_err(|err| err.to_string())
}

fn convert_frequency(raw: RawFrequency) -> Result<Frequency, String> {
    let frequency = radio_frequency(raw.value.as_deref(), raw.unit)?;
    let kind = match raw.kind {
        Some(14) => FrequencyKind::Tower,
        Some(9) => FrequencyKind::Ground,
        Some(1) => FrequencyKind::Apron,
        Some(5 | 26) => FrequencyKind::Delivery,
        Some(0 | 2) => FrequencyKind::Approach,
        Some(6) => FrequencyKind::Departure,
        Some(10 | 16 | 22) => FrequencyKind::Information,
        Some(15) => FrequencyKind::Atis,
        Some(7) => FrequencyKind::Fis,
        Some(8) => FrequencyKind::Gliding,
        _ => FrequencyKind::Other,
    };
    Ok(Frequency {
        frequency,
        kind,
        name: raw.name.unwrap_or_default().trim().to_owned(),
        primary: raw.primary,
    })
}

fn airport_kind(code: i64) -> AirportKind {
    match code {
        0 => AirportKind::Airport,
        1 => AirportKind::GliderSite,
        2 => AirportKind::AirfieldCivil,
        3 => AirportKind::InternationalAirport,
        4 => AirportKind::HeliportMilitary,
        5 => AirportKind::MilitaryAerodrome,
        6 => AirportKind::UltralightSite,
        7 => AirportKind::HeliportCivil,
        8 => AirportKind::Closed,
        9 => AirportKind::AirfieldIfr,
        10 => AirportKind::AirfieldWater,
        11 => AirportKind::LandingStrip,
        12 => AirportKind::AgriculturalStrip,
        13 => AirportKind::Altiport,
        _ => AirportKind::Unknown,
    }
}

// ---------------------------------------------------------------------------
// Navaids, Hindernisse, Meldepunkte
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct RawNavaid {
    #[serde(rename = "type")]
    kind: i64,
    identifier: Option<String>,
    geometry: RawGeometry,
    elevation: Option<RawMeasure>,
    channel: Option<String>,
    frequency: Option<RawNavaidFrequency>,
}

#[derive(Deserialize)]
struct RawNavaidFrequency {
    value: Option<String>,
    unit: Option<i64>,
}

fn convert_navaid(raw: RawNavaid, context: &mut Context<'_>) -> Option<Navaid> {
    let Some(identifier) = non_empty(raw.identifier) else {
        return context.reject(IssueKind::Malformed, "Kennung fehlt");
    };
    let position = match point(&raw.geometry) {
        Ok(position) => position,
        Err(detail) => return context.reject(IssueKind::InvalidGeometry, detail),
    };
    let elevation = match raw.elevation.map(elevation_amsl).transpose() {
        Ok(elevation) => elevation,
        Err(detail) => return context.reject(IssueKind::Malformed, detail),
    };
    let frequency = match raw.frequency {
        None => None,
        Some(raw) => match radio_frequency(raw.value.as_deref(), raw.unit) {
            Ok(frequency) => Some(frequency),
            Err(detail) => {
                return context.reject(IssueKind::Malformed, format!("Frequenz: {detail}"));
            }
        },
    };
    let kind = match raw.kind {
        0 => NavaidKind::Dme,
        1 => NavaidKind::Tacan,
        2 => NavaidKind::Ndb,
        3 => NavaidKind::Vor,
        4 => NavaidKind::VorDme,
        5 => NavaidKind::Vortac,
        6 => NavaidKind::Dvor,
        7 => NavaidKind::DvorDme,
        8 => NavaidKind::Dvortac,
        other => {
            context.warn(
                IssueKind::UnknownCode,
                format!("unbekannte Navaid-Art {other}"),
            );
            NavaidKind::Unknown
        }
    };
    Some(Navaid {
        identifier,
        name: context.name.clone(),
        kind,
        position,
        elevation,
        frequency,
        channel: non_empty(raw.channel),
        origin: context.origin(),
    })
}

#[derive(Deserialize)]
struct RawObstacle {
    #[serde(rename = "type")]
    kind: i64,
    geometry: RawGeometry,
    elevation: RawMeasure,
    height: Option<RawMeasure>,
}

fn convert_obstacle(raw: RawObstacle, context: &mut Context<'_>) -> Option<Obstacle> {
    let position = match point(&raw.geometry) {
        Ok(position) => position,
        Err(detail) => return context.reject(IssueKind::InvalidGeometry, detail),
    };
    let base_elevation = match elevation_amsl(raw.elevation) {
        Ok(elevation) => elevation,
        Err(detail) => return context.reject(IssueKind::Malformed, detail),
    };
    // Fehlt die Höhe, bleibt sie unbekannt. Ist sie da, muss sie in Metern
    // über Grund stehen; eine Höhe „über dem Meer“ wird nicht umgedeutet.
    let height = match raw.height {
        None => None,
        Some(raw) => {
            let height_ok = raw.unit.unwrap_or(UNIT_METER) == UNIT_METER
                && raw.reference_datum.unwrap_or(DATUM_GND) == DATUM_GND;
            match HeightAgl::from_m(raw.value) {
                Ok(height) if height_ok => Some(height),
                _ => {
                    return context.reject(IssueKind::Malformed, "Höhe nicht in Metern über Grund");
                }
            }
        }
    };
    let kind = match raw.kind {
        0 => ObstacleKind::Generic,
        1 => ObstacleKind::Chimney,
        2 => ObstacleKind::Building,
        3 => ObstacleKind::WindTurbine,
        4 => ObstacleKind::Tower,
        other => {
            context.warn(
                IssueKind::UnknownCode,
                format!("unbekannte Hindernisart {other}"),
            );
            ObstacleKind::Unknown
        }
    };
    Some(Obstacle {
        name: non_empty(Some(context.name.clone())),
        kind,
        position,
        base_elevation,
        height,
        origin: context.origin(),
    })
}

#[derive(Deserialize)]
struct RawReportingPoint {
    geometry: RawGeometry,
    #[serde(default)]
    compulsory: bool,
    /// Kennungen der Flugplätze, zu denen der Punkt gehört.
    #[serde(default)]
    airports: Vec<String>,
}

fn convert_reporting_point(
    raw: RawReportingPoint,
    context: &mut Context<'_>,
) -> Option<ReportingPoint> {
    if context.name.is_empty() {
        return context.reject(IssueKind::Malformed, "Name fehlt");
    }
    let position = match point(&raw.geometry) {
        Ok(position) => position,
        Err(detail) => return context.reject(IssueKind::InvalidGeometry, detail),
    };
    Some(ReportingPoint {
        name: context.name.clone(),
        compulsory: raw.compulsory,
        position,
        airports: raw
            .airports
            .into_iter()
            .map(|id| id.trim().to_owned())
            .filter(|id| !id.is_empty())
            .collect(),
        origin: context.origin(),
    })
}
