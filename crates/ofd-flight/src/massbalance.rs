//! Masse und Schwerpunkt (WB-001, WB-003).
//!
//! Das **Beladeblatt** ([`LoadSheet`]) gehört zum Flugzeug: Leermasse mit
//! ihrem Schwerpunkt, die Stationen mit ihren Hebelarmen, der Kraftstoff,
//! die Höchstmassen und die Hüllkurve. Die **Beladung** ([`Loading`]) gehört
//! zum Flug: wie viel an welcher Station liegt. Aus beiden und dem
//! Kraftstoff rechnet [`mass_balance`] Masse und Schwerpunkt für den Abflug,
//! die Landung und den Fall ohne Kraftstoff und sagt, ob sie in der
//! Hüllkurve liegen.
//!
//! # Was gerechnet wird
//!
//! - **Moment** ist Masse mal Hebelarm, der **Schwerpunkt** die Summe der
//!   Momente durch die Summe der Massen. Das ist die Rechnung des
//!   Beladeplans im Flughandbuch.
//! - **Die Hüllkurve** ist ein Vieleck aus Punkten (Schwerpunktlage, Masse),
//!   wie im Diagramm „Schwerpunktgrenzen“ des Flughandbuchs. Zwischen zwei
//!   Punkten gilt die gerade Verbindung in diesem Diagramm. Der Rand zählt
//!   zum zulässigen Bereich.
//! - **Hebelarme wachsen nach hinten,** wie in den Flughandbüchern der
//!   Flugzeuge, für die diese App gedacht ist: Ein kleinerer Wert liegt
//!   weiter vorn.
//! - **Kraftstoff** geht mit seiner Dichte ein. Beim Abflug zählt, was nach
//!   dem Rollen an Bord ist, bei der Landung das abzüglich des Kraftstoffs
//!   für die Route.
//!
//! Alle Zahlen des Beladeblatts gibt der Pilot aus dem Flughandbuch und dem
//! Wägebericht seines Flugzeugs ein. Der Kern liefert keine mit und prüft
//! sie nicht gegen das Handbuch.

use std::fmt;

use ofd_units::{Distance, Mass, UnitsError};

use crate::fuel::FuelVolume;

/// So viele Stationen hat ein Beladeblatt höchstens.
pub const MAX_STATIONS: usize = 12;

/// So viele Punkte hat eine Hüllkurve höchstens.
pub const MAX_ENVELOPE_POINTS: usize = 24;

/// Längster Name einer Station in Zeichen.
pub const MAX_STATION_NAME_CHARS: usize = 40;

/// Größte Masse, die als brauchbar gilt, in Kilogramm.
pub const MAX_MASS_KG: f64 = 100_000.0;

/// Größter Betrag eines Hebelarms, der als brauchbar gilt, in Metern.
pub const MAX_ARM_M: f64 = 100.0;

/// Bereich, in dem eine Kraftstoffdichte als brauchbar gilt, in Kilogramm
/// je Liter. Avgas liegt bei 0,72, Kerosin bei 0,80.
pub const FUEL_DENSITY_KG_PER_L: std::ops::RangeInclusive<f64> = 0.5..=1.0;

/// In so vielen Schritten wird geprüft, ob der Schwerpunkt zwischen zwei
/// Kraftstoffständen in der Hüllkurve bleibt.
const BURN_STEPS: u32 = 200;

/// Näher als so viele Meter an einer Kante liegt ein Schwerpunkt auf dem
/// Rand der Hüllkurve: ein Hundertstel Millimeter.
const EDGE_ARM_M: f64 = 1e-5;

/// Näher als so viele Kilogramm an einer Kante liegt eine Masse auf dem
/// Rand der Hüllkurve: ein Gramm.
const EDGE_MASS_KG: f64 = 1e-3;

/// Einheit, in der ein Beladeblatt Massen nennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum MassUnit {
    /// Kilogramm.
    #[default]
    Kilograms,
    /// Pfund.
    Pounds,
}

impl MassUnit {
    /// Beide Einheiten in der Reihenfolge der Auswahl.
    pub const ALL: [Self; 2] = [Self::Kilograms, Self::Pounds];

    /// Feste Kennung, für den gesicherten Stand und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Kilograms => "kg",
            Self::Pounds => "lb",
        }
    }

    /// Die Einheit zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.code() == code)
    }

    /// Der Zahlenwert von `mass` in dieser Einheit.
    #[must_use]
    pub fn value(self, mass: Mass) -> f64 {
        match self {
            Self::Kilograms => mass.as_kg(),
            Self::Pounds => mass.as_lb(),
        }
    }

    /// Die Masse zu einem Zahlenwert in dieser Einheit.
    pub fn mass(self, value: f64) -> Result<Mass, UnitsError> {
        match self {
            Self::Kilograms => Mass::from_kg(value),
            Self::Pounds => Mass::from_lb(value),
        }
    }

    /// `mass` als Text mit Einheit und einer Nachkommastelle, z.B.
    /// `932,5 kg`.
    #[must_use]
    pub fn text(self, mass: Mass) -> String {
        format!("{:.1} {}", self.value(mass), self.code()).replace('.', ",")
    }
}

/// Einheit, in der ein Beladeblatt Hebelarme nennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ArmUnit {
    /// Meter.
    #[default]
    Meters,
    /// Millimeter.
    Millimeters,
    /// Zoll.
    Inches,
}

impl ArmUnit {
    /// Alle Einheiten in der Reihenfolge der Auswahl.
    pub const ALL: [Self; 3] = [Self::Meters, Self::Millimeters, Self::Inches];

    /// Feste Kennung, für den gesicherten Stand und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Meters => "m",
            Self::Millimeters => "mm",
            Self::Inches => "in",
        }
    }

    /// Die Einheit zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.code() == code)
    }

    /// Der Zahlenwert von `arm` in dieser Einheit.
    #[must_use]
    pub fn value(self, arm: Distance) -> f64 {
        match self {
            Self::Meters => arm.as_m(),
            Self::Millimeters => arm.as_mm(),
            Self::Inches => arm.as_in(),
        }
    }

    /// Der Hebelarm zu einem Zahlenwert in dieser Einheit.
    pub fn arm(self, value: f64) -> Result<Distance, UnitsError> {
        match self {
            Self::Meters => Distance::from_m(value),
            Self::Millimeters => Distance::from_mm(value),
            Self::Inches => Distance::from_in(value),
        }
    }

    /// Nachkommastellen, mit denen ein Hebelarm in dieser Einheit dasteht:
    /// Meter auf den Millimeter, Zoll auf ein Hundertstel.
    #[must_use]
    pub fn decimals(self) -> usize {
        match self {
            Self::Meters => 3,
            Self::Millimeters => 0,
            Self::Inches => 2,
        }
    }

    /// `arm` als Text mit Einheit, z.B. `2,408 m` oder `1092 mm`.
    #[must_use]
    pub fn text(self, arm: Distance) -> String {
        format!(
            "{:.*} {}",
            self.decimals(),
            self.value(arm) + 0.0,
            self.code()
        )
        .replace('.', ",")
    }
}

/// Eine Station des Beladeblatts: ein Ort im Flugzeug, an dem Zuladung
/// liegt, z.B. die vorderen Sitze oder das Gepäckfach.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadStation {
    /// Kennung innerhalb des Beladeblatts. Sie bleibt, wenn die Station
    /// umbenannt oder verschoben wird; die Beladung eines Flugs nennt sie.
    pub id: u32,
    /// Name, z.B. „Pilot und Copilot“.
    pub name: String,
    /// Hebelarm der Station.
    pub arm: Distance,
    /// Höchstlast der Station, wenn das Flughandbuch eine nennt.
    pub max_mass: Option<Mass>,
}

/// Ein Punkt der Hüllkurve: eine Schwerpunktlage bei einer Masse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnvelopePoint {
    /// Schwerpunktlage.
    pub arm: Distance,
    /// Masse.
    pub mass: Mass,
}

/// Warum ein Beladeblatt nicht angenommen wird.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadSheetError {
    /// Die Leermasse ist nicht größer als null oder unsinnig groß.
    EmptyMass,
    /// Ein Hebelarm ist unsinnig groß.
    Arm,
    /// Die höchstzulässige Abflugmasse ist kleiner als die Leermasse oder
    /// unsinnig groß.
    MaxTakeoffMass,
    /// Die höchstzulässige Landemasse ist kleiner als die Leermasse oder
    /// größer als die Abflugmasse.
    MaxLandingMass,
    /// Die höchstzulässige Masse ohne Kraftstoff ist kleiner als die
    /// Leermasse oder größer als die Abflugmasse.
    MaxZeroFuelMass,
    /// Es sind mehr als [`MAX_STATIONS`] Stationen.
    TooManyStations,
    /// Eine Station hat keinen Namen.
    StationNameMissing,
    /// Der Name einer Station ist länger als [`MAX_STATION_NAME_CHARS`].
    StationNameTooLong,
    /// Zwei Stationen tragen dieselbe Kennung.
    StationIdRepeated,
    /// Die Höchstlast einer Station ist nicht größer als null.
    StationMaxMass {
        /// Name der Station.
        station: String,
    },
    /// Vom Kraftstoff ist nur der Hebelarm oder nur die Dichte angegeben.
    FuelIncomplete,
    /// Die Dichte des Kraftstoffs liegt außerhalb von
    /// [`FUEL_DENSITY_KG_PER_L`].
    FuelDensity,
    /// Die Hüllkurve hat ein oder zwei Punkte; sie braucht mindestens drei.
    EnvelopeTooFewPoints,
    /// Die Hüllkurve hat mehr als [`MAX_ENVELOPE_POINTS`] Punkte.
    EnvelopeTooManyPoints,
    /// Ein Punkt der Hüllkurve hat eine Masse, die nicht größer als null
    /// ist.
    EnvelopeMass,
    /// Die Punkte der Hüllkurve umschließen keine Fläche.
    EnvelopeFlat,
    /// Die Kanten der Hüllkurve kreuzen sich; die Punkte stehen nicht in der
    /// Reihenfolge des Umlaufs.
    EnvelopeCrossing,
}

impl fmt::Display for LoadSheetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyMass => write!(
                f,
                "die Leermasse muss größer als null und höchstens {MAX_MASS_KG:.0} kg sein"
            ),
            Self::Arm => write!(
                f,
                "ein Hebelarm darf höchstens {MAX_ARM_M:.0} m vom Bezugspunkt entfernt liegen"
            ),
            Self::MaxTakeoffMass => write!(
                f,
                "die höchstzulässige Abflugmasse muss mindestens so groß wie die Leermasse \
                 und höchstens {MAX_MASS_KG:.0} kg sein"
            ),
            Self::MaxLandingMass => write!(
                f,
                "die höchstzulässige Landemasse muss zwischen der Leermasse und der \
                 höchstzulässigen Abflugmasse liegen"
            ),
            Self::MaxZeroFuelMass => write!(
                f,
                "die höchstzulässige Masse ohne Kraftstoff muss zwischen der Leermasse und \
                 der höchstzulässigen Abflugmasse liegen"
            ),
            Self::TooManyStations => {
                write!(f, "ein Beladeblatt hat höchstens {MAX_STATIONS} Stationen")
            }
            Self::StationNameMissing => write!(f, "jede Station braucht einen Namen"),
            Self::StationNameTooLong => write!(
                f,
                "der Name einer Station darf höchstens {MAX_STATION_NAME_CHARS} Zeichen haben"
            ),
            Self::StationIdRepeated => {
                write!(f, "zwei Stationen tragen dieselbe Kennung")
            }
            Self::StationMaxMass { station } => write!(
                f,
                "die Höchstlast der Station „{station}“ muss größer als null sein"
            ),
            Self::FuelIncomplete => write!(
                f,
                "für den Kraftstoff braucht es Hebelarm und Dichte, nicht nur eines von beiden"
            ),
            Self::FuelDensity => write!(
                f,
                "die Dichte des Kraftstoffs muss zwischen {} und {:.0} kg/l liegen \
                 (Avgas 0,72, Kerosin 0,80)",
                format!("{:.1}", FUEL_DENSITY_KG_PER_L.start()).replace('.', ","),
                FUEL_DENSITY_KG_PER_L.end()
            ),
            Self::EnvelopeTooFewPoints => {
                write!(f, "die Hüllkurve braucht mindestens drei Punkte")
            }
            Self::EnvelopeTooManyPoints => write!(
                f,
                "die Hüllkurve hat höchstens {MAX_ENVELOPE_POINTS} Punkte"
            ),
            Self::EnvelopeMass => write!(
                f,
                "jeder Punkt der Hüllkurve braucht eine Masse größer als null"
            ),
            Self::EnvelopeFlat => write!(f, "die Punkte der Hüllkurve umschließen keine Fläche"),
            Self::EnvelopeCrossing => write!(
                f,
                "die Kanten der Hüllkurve kreuzen sich; die Punkte müssen in der Reihenfolge \
                 des Umlaufs stehen"
            ),
        }
    }
}

impl std::error::Error for LoadSheetError {}

/// Das Beladeblatt eines Flugzeugs.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadSheet {
    /// Einheit, in der die Massen dastehen.
    pub mass_unit: MassUnit,
    /// Einheit, in der die Hebelarme dastehen.
    pub arm_unit: ArmUnit,
    /// Leermasse laut Wägebericht, mit nicht ausfliegbarem Kraftstoff und
    /// allem, was fest eingebaut ist.
    pub empty_mass: Mass,
    /// Schwerpunktlage der Leermasse.
    pub empty_arm: Distance,
    /// Höchstzulässige Abflugmasse.
    pub max_takeoff_mass: Mass,
    /// Höchstzulässige Landemasse, wenn sie von der Abflugmasse abweicht.
    pub max_landing_mass: Option<Mass>,
    /// Höchstzulässige Masse ohne Kraftstoff, wenn das Flughandbuch eine
    /// nennt.
    pub max_zero_fuel_mass: Option<Mass>,
    /// Die Stationen in der Reihenfolge des Beladeplans.
    pub stations: Vec<LoadStation>,
    /// Hebelarm des Kraftstoffs.
    pub fuel_arm: Option<Distance>,
    /// Dichte des Kraftstoffs in Kilogramm je Liter.
    pub fuel_density_kg_per_l: Option<f64>,
    /// Die Hüllkurve als Vieleck in der Reihenfolge des Umlaufs. Leer heißt:
    /// Es ist keine eingegeben, und die Schwerpunktlage wird nicht
    /// beurteilt.
    pub envelope: Vec<EnvelopePoint>,
}

impl LoadSheet {
    /// Ein Beladeblatt nur mit Leermasse und Abflugmasse, in Kilogramm und
    /// Metern.
    #[must_use]
    pub fn new(empty_mass: Mass, empty_arm: Distance, max_takeoff_mass: Mass) -> Self {
        Self {
            mass_unit: MassUnit::Kilograms,
            arm_unit: ArmUnit::Meters,
            empty_mass,
            empty_arm,
            max_takeoff_mass,
            max_landing_mass: None,
            max_zero_fuel_mass: None,
            stations: Vec::new(),
            fuel_arm: None,
            fuel_density_kg_per_l: None,
            envelope: Vec::new(),
        }
    }

    /// Prüft das Beladeblatt und räumt es auf: Leerraum um die Namen der
    /// Stationen fällt weg. Unbrauchbare Werte werden mit Grund abgelehnt
    /// (ACFT-006).
    pub fn checked(mut self) -> Result<Self, LoadSheetError> {
        let arm_ok = |arm: Distance| arm.as_m().abs() <= MAX_ARM_M;
        let empty = self.empty_mass.as_kg();
        if empty <= 0.0 || empty > MAX_MASS_KG {
            return Err(LoadSheetError::EmptyMass);
        }
        if !arm_ok(self.empty_arm) {
            return Err(LoadSheetError::Arm);
        }
        let max_takeoff = self.max_takeoff_mass.as_kg();
        if max_takeoff < empty || max_takeoff > MAX_MASS_KG {
            return Err(LoadSheetError::MaxTakeoffMass);
        }
        let between = |mass: Mass| (empty..=max_takeoff).contains(&mass.as_kg());
        if self.max_landing_mass.is_some_and(|mass| !between(mass)) {
            return Err(LoadSheetError::MaxLandingMass);
        }
        if self.max_zero_fuel_mass.is_some_and(|mass| !between(mass)) {
            return Err(LoadSheetError::MaxZeroFuelMass);
        }
        if self.stations.len() > MAX_STATIONS {
            return Err(LoadSheetError::TooManyStations);
        }
        for index in 0..self.stations.len() {
            let Some(station) = self.stations.get_mut(index) else {
                continue;
            };
            station.name = station.name.trim().to_owned();
            if station.name.is_empty() {
                return Err(LoadSheetError::StationNameMissing);
            }
            if station.name.chars().count() > MAX_STATION_NAME_CHARS {
                return Err(LoadSheetError::StationNameTooLong);
            }
            if !arm_ok(station.arm) {
                return Err(LoadSheetError::Arm);
            }
            if station
                .max_mass
                .is_some_and(|mass| mass.as_kg() <= 0.0 || mass.as_kg() > MAX_MASS_KG)
            {
                return Err(LoadSheetError::StationMaxMass {
                    station: station.name.clone(),
                });
            }
            let id = station.id;
            if self
                .stations
                .iter()
                .take(index)
                .any(|earlier| earlier.id == id)
            {
                return Err(LoadSheetError::StationIdRepeated);
            }
        }
        match (self.fuel_arm, self.fuel_density_kg_per_l) {
            (None, None) => {}
            (Some(arm), Some(density)) => {
                if !arm_ok(arm) {
                    return Err(LoadSheetError::Arm);
                }
                if !density.is_finite() || !FUEL_DENSITY_KG_PER_L.contains(&density) {
                    return Err(LoadSheetError::FuelDensity);
                }
            }
            _ => return Err(LoadSheetError::FuelIncomplete),
        }
        check_envelope(&self.envelope)?;
        Ok(self)
    }

    /// Die nächste freie Kennung für eine neue Station.
    #[must_use]
    pub fn next_station_id(&self) -> u32 {
        self.stations
            .iter()
            .map(|station| station.id)
            .max()
            .map_or(1, |highest| highest.saturating_add(1))
    }

    /// Die Station mit dieser Kennung.
    #[must_use]
    pub fn station(&self, id: u32) -> Option<&LoadStation> {
        self.stations.iter().find(|station| station.id == id)
    }

    /// Die Masse von `fuel` mit der Dichte des Beladeblatts; `None` ohne
    /// Dichte.
    #[must_use]
    pub fn fuel_mass(&self, fuel: FuelVolume) -> Option<Mass> {
        let density = self.fuel_density_kg_per_l?;
        Mass::from_kg(fuel.as_liters() * density).ok()
    }
}

/// Prüft die Punkte einer Hüllkurve.
fn check_envelope(points: &[EnvelopePoint]) -> Result<(), LoadSheetError> {
    if points.is_empty() {
        return Ok(());
    }
    if points.len() < 3 {
        return Err(LoadSheetError::EnvelopeTooFewPoints);
    }
    if points.len() > MAX_ENVELOPE_POINTS {
        return Err(LoadSheetError::EnvelopeTooManyPoints);
    }
    for point in points {
        if point.arm.as_m().abs() > MAX_ARM_M {
            return Err(LoadSheetError::Arm);
        }
        if point.mass.as_kg() <= 0.0 || point.mass.as_kg() > MAX_MASS_KG {
            return Err(LoadSheetError::EnvelopeMass);
        }
    }
    let xy: Vec<(f64, f64)> = points
        .iter()
        .map(|point| (point.arm.as_m(), point.mass.as_kg()))
        .collect();
    // Die Fläche nach der Schuhband-Formel; ohne Fläche liegen alle Punkte
    // auf einer Linie.
    let area: f64 = edges(&xy)
        .map(|((ax, ay), (bx, by))| ax * by - bx * ay)
        .sum::<f64>()
        / 2.0;
    if area.abs() < EDGE_ARM_M * EDGE_MASS_KG {
        return Err(LoadSheetError::EnvelopeFlat);
    }
    // Zwei Kanten, die nicht benachbart sind, dürfen sich nicht treffen.
    let all: Vec<((f64, f64), (f64, f64))> = edges(&xy).collect();
    let count = all.len();
    for (i, first) in all.iter().enumerate() {
        for (j, second) in all.iter().enumerate().skip(i + 1) {
            let adjacent = j == i + 1 || (i == 0 && j + 1 == count);
            if !adjacent && segments_touch(*first, *second) {
                return Err(LoadSheetError::EnvelopeCrossing);
            }
        }
    }
    Ok(())
}

/// Die Kanten eines Vielecks, die letzte zurück zum ersten Punkt.
fn edges(points: &[(f64, f64)]) -> impl Iterator<Item = ((f64, f64), (f64, f64))> + '_ {
    points
        .iter()
        .zip(points.iter().cycle().skip(1))
        .map(|(a, b)| (*a, *b))
}

/// Ob zwei Strecken einen Punkt gemeinsam haben.
fn segments_touch(first: ((f64, f64), (f64, f64)), second: ((f64, f64), (f64, f64))) -> bool {
    let turn = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        (b.0 - a.0) * (c.1 - a.1) - (b.1 - a.1) * (c.0 - a.0)
    };
    let within = |a: (f64, f64), b: (f64, f64), c: (f64, f64)| {
        c.0 >= a.0.min(b.0) && c.0 <= a.0.max(b.0) && c.1 >= a.1.min(b.1) && c.1 <= a.1.max(b.1)
    };
    let (a, b) = first;
    let (c, d) = second;
    let (d1, d2, d3, d4) = (turn(c, d, a), turn(c, d, b), turn(a, b, c), turn(a, b, d));
    if ((d1 > 0.0 && d2 < 0.0) || (d1 < 0.0 && d2 > 0.0))
        && ((d3 > 0.0 && d4 < 0.0) || (d3 < 0.0 && d4 > 0.0))
    {
        return true;
    }
    (d1 == 0.0 && within(c, d, a))
        || (d2 == 0.0 && within(c, d, b))
        || (d3 == 0.0 && within(a, b, c))
        || (d4 == 0.0 && within(a, b, d))
}

/// Was an einer Station liegt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StationLoad {
    /// Kennung der Station im Beladeblatt.
    pub station: u32,
    /// Die Masse dort.
    pub mass: Mass,
}

/// Die Beladung eines Flugs: je Station höchstens eine Angabe.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Loading {
    /// Die Angaben; Stationen ohne Angabe sind leer.
    pub loads: Vec<StationLoad>,
}

impl Loading {
    /// Ob nichts angegeben ist.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.loads.is_empty()
    }

    /// Was an der Station `id` liegt.
    #[must_use]
    pub fn at(&self, id: u32) -> Option<Mass> {
        self.loads
            .iter()
            .find(|load| load.station == id)
            .map(|load| load.mass)
    }

    /// Setzt, was an der Station `id` liegt; `None` nimmt die Angabe zurück.
    pub fn set(&mut self, id: u32, mass: Option<Mass>) {
        self.loads.retain(|load| load.station != id);
        if let Some(mass) = mass {
            self.loads.push(StationLoad { station: id, mass });
            self.loads.sort_by_key(|load| load.station);
        }
    }
}

/// Der Kraftstoff, mit dem Masse und Schwerpunkt gerechnet werden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuelLoad {
    /// Kraftstoff an Bord beim Abheben, also nach dem Rollen.
    pub at_takeoff: FuelVolume,
    /// Kraftstoff für die Route, wenn ein Navlog ihn nennt. Ohne ihn wird
    /// die Landung nicht beurteilt.
    pub trip: Option<FuelVolume>,
}

/// Eine Masse mit ihrem Schwerpunkt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadPoint {
    /// Die Masse.
    pub mass: Mass,
    /// Die Schwerpunktlage.
    pub arm: Distance,
}

impl LoadPoint {
    /// Das Moment in Kilogramm mal Meter.
    #[must_use]
    pub fn moment_kg_m(&self) -> f64 {
        self.mass.as_kg() * self.arm.as_m()
    }
}

/// Eine Zeile des Beladeplans: was wo liegt, mit Moment.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadLine {
    /// Name: „Leermasse“, der Name einer Station oder „Kraftstoff“.
    pub name: String,
    /// Masse.
    pub mass: Mass,
    /// Hebelarm.
    pub arm: Distance,
}

impl LoadLine {
    /// Das Moment in Kilogramm mal Meter.
    #[must_use]
    pub fn moment_kg_m(&self) -> f64 {
        self.mass.as_kg() * self.arm.as_m()
    }
}

/// Für welchen Augenblick des Flugs eine Angabe gilt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LoadMoment {
    /// Beim Abheben.
    Takeoff,
    /// Bei der Landung.
    Landing,
    /// Ohne Kraftstoff.
    ZeroFuel,
    /// Unterwegs, bei diesem Kraftstoff an Bord.
    EnRoute {
        /// Kraftstoff an Bord.
        fuel: FuelVolume,
    },
}

impl fmt::Display for LoadMoment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Takeoff => write!(f, "beim Abflug"),
            Self::Landing => write!(f, "bei der Landung"),
            Self::ZeroFuel => write!(f, "ohne Kraftstoff"),
            Self::EnRoute { fuel } => write!(f, "mit {:.0} l Kraftstoff", fuel.as_liters()),
        }
    }
}

/// Wie ein Schwerpunkt außerhalb der Hüllkurve liegt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CgDeviation {
    /// Vor der vorderen Grenze, um diese Strecke.
    Forward(Distance),
    /// Hinter der hinteren Grenze, um diese Strecke.
    Aft(Distance),
    /// Bei dieser Masse hat die Hüllkurve keinen zulässigen Bereich: Die
    /// Masse liegt über ihrem höchsten oder unter ihrem tiefsten Punkt.
    NoRangeAtMass,
}

/// Was an einer Beladung nicht stimmt.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadIssue {
    /// An einer Station liegt mehr als ihre Höchstlast.
    StationOverMax {
        /// Name der Station.
        station: String,
        /// So viel zu viel.
        by: Mass,
    },
    /// Eine Angabe gehört zu einer Station, die es im Beladeblatt nicht
    /// mehr gibt. Sie ist nicht eingerechnet.
    UnknownStation {
        /// Die Masse der Angabe.
        mass: Mass,
    },
    /// Die Abflugmasse liegt über der höchstzulässigen.
    OverMaxTakeoff {
        /// So viel zu viel.
        by: Mass,
    },
    /// Die Landemasse liegt über der höchstzulässigen.
    OverMaxLanding {
        /// So viel zu viel.
        by: Mass,
    },
    /// Die Masse ohne Kraftstoff liegt über der höchstzulässigen.
    OverMaxZeroFuel {
        /// So viel zu viel.
        by: Mass,
    },
    /// Der Schwerpunkt liegt außerhalb der Hüllkurve.
    CgOutside {
        /// Wann.
        when: LoadMoment,
        /// Wie.
        deviation: CgDeviation,
    },
}

/// Schreibt eine Abweichung des Schwerpunkts in der Einheit `unit`.
fn deviation_text(deviation: CgDeviation, unit: ArmUnit) -> String {
    // Unter einem Millimeter steht „weniger als 1 mm“ da, damit nie eine
    // Überschreitung von null dasteht.
    let by = |distance: Distance| {
        let shown = unit.text(distance.abs());
        let zero = unit.text(Distance::ZERO);
        if shown == zero {
            "weniger als 1 mm".to_owned()
        } else {
            shown
        }
    };
    match deviation {
        CgDeviation::Forward(distance) => format!("{} vor der vorderen Grenze", by(distance)),
        CgDeviation::Aft(distance) => format!("{} hinter der hinteren Grenze", by(distance)),
        CgDeviation::NoRangeAtMass => {
            "bei dieser Masse hat die Hüllkurve keinen zulässigen Bereich".to_owned()
        }
    }
}

impl LoadIssue {
    /// Der Mangel in einem Satz, mit Massen und Strecken in den Einheiten
    /// des Beladeblatts.
    #[must_use]
    pub fn text(&self, mass_unit: MassUnit, arm_unit: ArmUnit) -> String {
        match self {
            Self::StationOverMax { station, by } => {
                format!("{station}: {} über der Höchstlast", mass_unit.text(*by))
            }
            Self::UnknownStation { mass } => format!(
                "{} sind einer Station zugeordnet, die es im Beladeblatt nicht mehr gibt; \
                 sie sind nicht eingerechnet",
                mass_unit.text(*mass)
            ),
            Self::OverMaxTakeoff { by } => format!(
                "Abflugmasse {} über der höchstzulässigen",
                mass_unit.text(*by)
            ),
            Self::OverMaxLanding { by } => format!(
                "Landemasse {} über der höchstzulässigen",
                mass_unit.text(*by)
            ),
            Self::OverMaxZeroFuel { by } => format!(
                "Masse ohne Kraftstoff {} über der höchstzulässigen",
                mass_unit.text(*by)
            ),
            Self::CgOutside { when, deviation } => {
                let text = when.to_string();
                let mut chars = text.chars();
                let when = chars.next().map_or_else(String::new, |first| {
                    first.to_uppercase().collect::<String>() + chars.as_str()
                });
                format!(
                    "{when} liegt der Schwerpunkt außerhalb: {}",
                    deviation_text(*deviation, arm_unit)
                )
            }
        }
    }
}

/// Masse und Schwerpunkt eines Flugs.
#[derive(Debug, Clone, PartialEq)]
pub struct MassBalance {
    /// Der Beladeplan Zeile für Zeile: Leermasse, die beladenen Stationen,
    /// Kraftstoff beim Abflug.
    pub lines: Vec<LoadLine>,
    /// Masse und Schwerpunkt ohne Kraftstoff.
    pub zero_fuel: LoadPoint,
    /// Masse und Schwerpunkt beim Abflug.
    pub takeoff: LoadPoint,
    /// Masse und Schwerpunkt bei der Landung; `None`, wenn kein Navlog den
    /// Kraftstoff für die Route nennt.
    pub landing: Option<LoadPoint>,
    /// Kraftstoff beim Abflug, mit dem gerechnet wurde.
    pub fuel_at_takeoff: FuelVolume,
    /// Kraftstoff bei der Landung, wenn sie beurteilt ist.
    pub fuel_at_landing: Option<FuelVolume>,
    /// Was nicht zulässig ist.
    pub problems: Vec<LoadIssue>,
    /// Was der Pilot wissen muss, ohne dass es eine Grenze verletzt: etwa
    /// dass der Schwerpunkt mit weniger Kraftstoff aus dem Bereich wandert.
    pub cautions: Vec<LoadIssue>,
    /// Ob die Schwerpunktlage gegen eine Hüllkurve beurteilt ist. Ohne
    /// Hüllkurve im Beladeblatt sind nur die Massen geprüft.
    pub cg_checked: bool,
}

impl MassBalance {
    /// Ob nichts zu beanstanden ist: keine Grenze verletzt.
    #[must_use]
    pub fn within_limits(&self) -> bool {
        self.problems.is_empty()
    }
}

/// Wo eine waagerechte Linie bei der Masse `mass_kg` die Kanten der
/// Hüllkurve trifft, als Schwerpunktlagen in Metern.
fn crossings(envelope: &[(f64, f64)], mass_kg: f64) -> Vec<f64> {
    let mut found = Vec::new();
    for ((ax, ay), (bx, by)) in edges(envelope) {
        let (low, high) = (ay.min(by), ay.max(by));
        if mass_kg < low - EDGE_MASS_KG || mass_kg > high + EDGE_MASS_KG {
            continue;
        }
        if (by - ay).abs() <= EDGE_MASS_KG {
            // Eine waagerechte Kante bei dieser Masse: beide Enden.
            found.push(ax);
            found.push(bx);
        } else {
            let t = ((mass_kg - ay) / (by - ay)).clamp(0.0, 1.0);
            found.push(ax + t * (bx - ax));
        }
    }
    found
}

/// Ob der Punkt auf einer Kante der Hüllkurve liegt.
fn on_edge(envelope: &[(f64, f64)], arm_m: f64, mass_kg: f64) -> bool {
    edges(envelope).any(|((ax, ay), (bx, by))| {
        // Abstand zur Strecke, mit Schwerpunktlage und Masse so skaliert,
        // dass ein Hundertstel Millimeter und ein Gramm gleich viel zählen.
        let scale = |x: f64, y: f64| (x / EDGE_ARM_M, y / EDGE_MASS_KG);
        let (px, py) = scale(arm_m, mass_kg);
        let (ax, ay) = scale(ax, ay);
        let (bx, by) = scale(bx, by);
        let (dx, dy) = (bx - ax, by - ay);
        let length = dx * dx + dy * dy;
        let t = if length > 0.0 {
            (((px - ax) * dx + (py - ay) * dy) / length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (cx, cy) = (ax + t * dx, ay + t * dy);
        (px - cx).hypot(py - cy) <= 1.0
    })
}

/// Ob der Punkt in der Hüllkurve liegt. Der Rand zählt dazu.
fn inside(envelope: &[(f64, f64)], arm_m: f64, mass_kg: f64) -> bool {
    if on_edge(envelope, arm_m, mass_kg) {
        return true;
    }
    // Strahl nach hinten: Eine Kante zählt, wenn sie die Masse halboffen
    // überspannt, damit eine Ecke nicht doppelt zählt.
    let mut hits = 0_u32;
    for ((ax, ay), (bx, by)) in edges(envelope) {
        if (ay <= mass_kg) != (by <= mass_kg) {
            let x = ax + (mass_kg - ay) / (by - ay) * (bx - ax);
            if x > arm_m {
                hits += 1;
            }
        }
    }
    hits % 2 == 1
}

/// Wie `point` zur Hüllkurve liegt: `None`, wenn er darin liegt.
fn deviation(envelope: &[(f64, f64)], point: LoadPoint) -> Option<CgDeviation> {
    let (arm, mass) = (point.arm.as_m(), point.mass.as_kg());
    if inside(envelope, arm, mass) {
        return None;
    }
    let nearest = crossings(envelope, mass)
        .into_iter()
        .min_by(|a, b| (a - arm).abs().total_cmp(&(b - arm).abs()));
    Some(match nearest {
        None => CgDeviation::NoRangeAtMass,
        Some(limit) => {
            let by = Distance::from_m((limit - arm).abs()).unwrap_or(Distance::ZERO);
            if arm < limit {
                CgDeviation::Forward(by)
            } else {
                CgDeviation::Aft(by)
            }
        }
    })
}

/// Rechnet Masse und Schwerpunkt für `loading` und `fuel` nach dem
/// Beladeblatt `sheet` (WB-001, WB-003).
///
/// Enthält `fuel` Kraftstoff und nennt das Beladeblatt für ihn keinen
/// Hebelarm, geht er nicht ein; ob das zulässig ist, entscheidet der
/// Aufrufer, bevor er rechnet.
#[must_use]
pub fn mass_balance(sheet: &LoadSheet, loading: &Loading, fuel: FuelLoad) -> MassBalance {
    let mut problems = Vec::new();
    let mut cautions = Vec::new();
    let mut lines = vec![LoadLine {
        name: "Leermasse".to_owned(),
        mass: sheet.empty_mass,
        arm: sheet.empty_arm,
    }];
    for station in &sheet.stations {
        let Some(mass) = loading.at(station.id) else {
            continue;
        };
        if let Some(max) = station.max_mass
            && mass.as_kg() > max.as_kg() + EDGE_MASS_KG
        {
            problems.push(LoadIssue::StationOverMax {
                station: station.name.clone(),
                by: mass - max,
            });
        }
        lines.push(LoadLine {
            name: station.name.clone(),
            mass,
            arm: station.arm,
        });
    }
    for load in &loading.loads {
        if sheet.station(load.station).is_none() {
            problems.push(LoadIssue::UnknownStation { mass: load.mass });
        }
    }
    let sum = |lines: &[LoadLine]| {
        let mass: f64 = lines.iter().map(|line| line.mass.as_kg()).sum();
        let moment: f64 = lines.iter().map(LoadLine::moment_kg_m).sum();
        (mass, moment)
    };
    let point = |mass_kg: f64, moment_kg_m: f64| LoadPoint {
        mass: Mass::from_kg(mass_kg).unwrap_or(Mass::ZERO),
        arm: Distance::from_m(if mass_kg > 0.0 {
            moment_kg_m / mass_kg
        } else {
            0.0
        })
        .unwrap_or(Distance::ZERO),
    };
    let (dry_mass, dry_moment) = sum(&lines);
    let zero_fuel = point(dry_mass, dry_moment);
    // Der Kraftstoff mit seinem Hebelarm, wenn das Beladeblatt ihn kennt.
    let fuel_station = sheet.fuel_arm.zip(sheet.fuel_density_kg_per_l);
    let with_fuel = |fuel: FuelVolume| match fuel_station {
        Some((arm, density)) => {
            let mass = fuel.as_liters() * density;
            point(dry_mass + mass, dry_moment + mass * arm.as_m())
        }
        None => zero_fuel,
    };
    if let Some((arm, density)) = fuel_station
        && fuel.at_takeoff.as_liters() > 0.0
    {
        lines.push(LoadLine {
            name: "Kraftstoff".to_owned(),
            mass: Mass::from_kg(fuel.at_takeoff.as_liters() * density).unwrap_or(Mass::ZERO),
            arm,
        });
    }
    let takeoff = with_fuel(fuel.at_takeoff);
    let fuel_at_landing = fuel.trip.map(|trip| fuel.at_takeoff.saturating_sub(trip));
    let landing = fuel_at_landing.map(with_fuel);

    let over =
        |mass: Mass, max: Mass| (mass.as_kg() > max.as_kg() + EDGE_MASS_KG).then(|| mass - max);
    if let Some(by) = over(takeoff.mass, sheet.max_takeoff_mass) {
        problems.push(LoadIssue::OverMaxTakeoff { by });
    }
    if let (Some(landing), Some(max)) = (landing, sheet.max_landing_mass)
        && let Some(by) = over(landing.mass, max)
    {
        problems.push(LoadIssue::OverMaxLanding { by });
    }
    if let Some(max) = sheet.max_zero_fuel_mass
        && let Some(by) = over(zero_fuel.mass, max)
    {
        problems.push(LoadIssue::OverMaxZeroFuel { by });
    }

    let envelope: Vec<(f64, f64)> = sheet
        .envelope
        .iter()
        .map(|point| (point.arm.as_m(), point.mass.as_kg()))
        .collect();
    let cg_checked = envelope.len() >= 3;
    if cg_checked {
        let takeoff_out = deviation(&envelope, takeoff);
        if let Some(deviation) = takeoff_out {
            problems.push(LoadIssue::CgOutside {
                when: LoadMoment::Takeoff,
                deviation,
            });
        }
        let landing_out = landing.and_then(|landing| deviation(&envelope, landing));
        if let Some(deviation) = landing_out {
            problems.push(LoadIssue::CgOutside {
                when: LoadMoment::Landing,
                deviation,
            });
        }
        // Der erste Kraftstoffstand zwischen `from` und `to`, bei dem der
        // Schwerpunkt außerhalb liegt.
        let first_outside = |from: FuelVolume, to: FuelVolume| {
            (1..BURN_STEPS).find_map(|step| {
                let share = f64::from(step) / f64::from(BURN_STEPS);
                let liters = from.as_liters() + (to.as_liters() - from.as_liters()) * share;
                let fuel = FuelVolume::from_liters(liters).ok()?;
                deviation(&envelope, with_fuel(fuel)).map(|deviation| (fuel, deviation))
            })
        };
        // Zwischen Abflug und Landung: Liegen beide Enden darin und ein
        // Stand dazwischen nicht, ist das eine Verletzung im geplanten Flug.
        if takeoff_out.is_none()
            && landing_out.is_none()
            && let Some(at_landing) = fuel_at_landing
            && let Some((fuel, deviation)) = first_outside(fuel.at_takeoff, at_landing)
        {
            problems.push(LoadIssue::CgOutside {
                when: LoadMoment::EnRoute { fuel },
                deviation,
            });
        }
        // Unterhalb des geplanten Rests: Wandert der Schwerpunkt hinaus,
        // wenn mehr verbraucht wird als geplant, soll der Pilot das wissen.
        let planned_low = fuel_at_landing.unwrap_or(fuel.at_takeoff);
        let low_clear = landing_out.is_none() && (landing.is_some() || takeoff_out.is_none());
        if low_clear && planned_low.as_liters() > 0.0 {
            if let Some((fuel, deviation)) = first_outside(planned_low, FuelVolume::ZERO) {
                cautions.push(LoadIssue::CgOutside {
                    when: LoadMoment::EnRoute { fuel },
                    deviation,
                });
            } else if let Some(deviation) = deviation(&envelope, zero_fuel) {
                cautions.push(LoadIssue::CgOutside {
                    when: LoadMoment::ZeroFuel,
                    deviation,
                });
            }
        }
    }

    MassBalance {
        lines,
        zero_fuel,
        takeoff,
        landing,
        fuel_at_takeoff: fuel.at_takeoff,
        fuel_at_landing,
        problems,
        cautions,
        cg_checked,
    }
}

#[cfg(test)]
mod tests {
    use ofd_units::{Distance, Mass};

    use super::{
        ArmUnit, CgDeviation, EnvelopePoint, FuelLoad, LoadIssue, LoadMoment, LoadSheet,
        LoadSheetError, LoadStation, Loading, MassUnit, mass_balance,
    };
    use crate::fuel::FuelVolume;

    fn kg(value: f64) -> Mass {
        Mass::from_kg(value).unwrap()
    }

    fn m(value: f64) -> Distance {
        Distance::from_m(value).unwrap()
    }

    fn liters(value: f64) -> FuelVolume {
        FuelVolume::from_liters(value).unwrap()
    }

    /// Ein erfundenes Viersitzer-Beladeblatt in Kilogramm und Metern.
    fn sheet() -> LoadSheet {
        LoadSheet {
            max_landing_mass: Some(kg(1100.0)),
            max_zero_fuel_mass: Some(kg(1080.0)),
            stations: vec![
                LoadStation {
                    id: 1,
                    name: " Vordere Sitze ".to_owned(),
                    arm: m(2.30),
                    max_mass: None,
                },
                LoadStation {
                    id: 2,
                    name: "Hintere Sitze".to_owned(),
                    arm: m(3.25),
                    max_mass: None,
                },
                LoadStation {
                    id: 3,
                    name: "Gepäck".to_owned(),
                    arm: m(3.65),
                    max_mass: Some(kg(30.0)),
                },
            ],
            fuel_arm: Some(m(2.63)),
            fuel_density_kg_per_l: Some(0.72),
            envelope: vec![
                EnvelopePoint {
                    arm: m(2.40),
                    mass: kg(780.0),
                },
                EnvelopePoint {
                    arm: m(2.40),
                    mass: kg(980.0),
                },
                EnvelopePoint {
                    arm: m(2.46),
                    mass: kg(1150.0),
                },
                EnvelopePoint {
                    arm: m(2.59),
                    mass: kg(1150.0),
                },
                EnvelopePoint {
                    arm: m(2.59),
                    mass: kg(780.0),
                },
            ],
            ..LoadSheet::new(kg(750.0), m(2.44), kg(1150.0))
        }
        .checked()
        .unwrap()
    }

    fn loading(loads: &[(u32, f64)]) -> Loading {
        let mut loading = Loading::default();
        for (station, mass) in loads {
            loading.set(*station, Some(kg(*mass)));
        }
        loading
    }

    /// WB-001: Der Beladeplan von Hand. Leermasse 750 kg bei 2,44 m
    /// (Moment 1830,0), vorn 160 kg bei 2,30 m (368,0), Gepäck 20 kg bei
    /// 3,65 m (73,0): ohne Kraftstoff 930 kg, Moment 2271,0, Schwerpunkt
    /// 2,44194 m. Mit 100 l zu 0,72 kg/l bei 2,63 m (72 kg, Moment 189,36):
    /// 1002 kg, Moment 2460,36, Schwerpunkt 2,45545 m. Nach 40 l Verbrauch
    /// bleiben 60 l (43,2 kg, Moment 113,616): 973,2 kg, 2384,616,
    /// Schwerpunkt 2,45028 m.
    #[test]
    fn wb_001_loading_plan_by_hand() {
        let result = mass_balance(
            &sheet(),
            &loading(&[(1, 160.0), (3, 20.0)]),
            FuelLoad {
                at_takeoff: liters(100.0),
                trip: Some(liters(40.0)),
            },
        );
        assert!((result.zero_fuel.mass.as_kg() - 930.0).abs() < 1e-9);
        assert!((result.zero_fuel.moment_kg_m() - 2271.0).abs() < 1e-9);
        assert!((result.zero_fuel.arm.as_m() - 2.441_935_483_870_968).abs() < 1e-12);
        assert!((result.takeoff.mass.as_kg() - 1002.0).abs() < 1e-9);
        assert!((result.takeoff.moment_kg_m() - 2460.36).abs() < 1e-9);
        assert!((result.takeoff.arm.as_m() - 2.455_449_101_796_407).abs() < 1e-12);
        let landing = result.landing.unwrap();
        assert!((landing.mass.as_kg() - 973.2).abs() < 1e-9);
        assert!((landing.moment_kg_m() - 2384.616).abs() < 1e-9);
        assert!((landing.arm.as_m() - 2.450_283_600_493_218).abs() < 1e-12);
        assert_eq!(result.fuel_at_landing, Some(liters(60.0)));
        assert!(result.within_limits(), "{:?}", result.problems);
        assert!(result.cautions.is_empty(), "{:?}", result.cautions);
        assert!(result.cg_checked);
        // Der Beladeplan Zeile für Zeile, in der Reihenfolge des Blatts.
        let names: Vec<&str> = result.lines.iter().map(|line| line.name.as_str()).collect();
        assert_eq!(
            names,
            ["Leermasse", "Vordere Sitze", "Gepäck", "Kraftstoff"]
        );
        assert!((result.lines[3].mass.as_kg() - 72.0).abs() < 1e-9);
        assert!((result.lines[3].moment_kg_m() - 189.36).abs() < 1e-9);
    }

    /// WB-003: Jede Überschreitung steht mit Betrag da. Vier Personen und
    /// volle Tanks: 750 + 160 + 170 + 30 = 1110 kg ohne Kraftstoff (30 kg
    /// über 1080), mit 150 l (108 kg) 1218 kg beim Abflug (68 kg über 1150),
    /// nach 20 l bei der Landung 1203,6 kg (103,6 kg über 1100).
    #[test]
    fn wb_003_every_exceedance_is_named_with_its_amount() {
        let result = mass_balance(
            &sheet(),
            &loading(&[(1, 160.0), (2, 170.0), (3, 30.0)]),
            FuelLoad {
                at_takeoff: liters(150.0),
                trip: Some(liters(20.0)),
            },
        );
        let by = |issue: &LoadIssue| match issue {
            LoadIssue::OverMaxTakeoff { by }
            | LoadIssue::OverMaxLanding { by }
            | LoadIssue::OverMaxZeroFuel { by } => by.as_kg(),
            _ => f64::NAN,
        };
        let takeoff = result
            .problems
            .iter()
            .find(|issue| matches!(issue, LoadIssue::OverMaxTakeoff { .. }))
            .unwrap();
        assert!((by(takeoff) - 68.0).abs() < 1e-9);
        let landing = result
            .problems
            .iter()
            .find(|issue| matches!(issue, LoadIssue::OverMaxLanding { .. }))
            .unwrap();
        assert!((by(landing) - 103.6).abs() < 1e-9);
        let dry = result
            .problems
            .iter()
            .find(|issue| matches!(issue, LoadIssue::OverMaxZeroFuel { .. }))
            .unwrap();
        assert!((by(dry) - 30.0).abs() < 1e-9);
        assert_eq!(
            takeoff.text(MassUnit::Kilograms, ArmUnit::Meters),
            "Abflugmasse 68,0 kg über der höchstzulässigen"
        );
        // Über dem höchsten Punkt der Hüllkurve gibt es keinen Bereich.
        assert!(result.problems.contains(&LoadIssue::CgOutside {
            when: LoadMoment::Takeoff,
            deviation: CgDeviation::NoRangeAtMass,
        }));
        assert!(!result.within_limits());

        // Zu viel im Gepäckfach: 35 kg bei 30 kg Höchstlast.
        let baggage = mass_balance(
            &sheet(),
            &loading(&[(1, 80.0), (3, 35.0)]),
            FuelLoad {
                at_takeoff: liters(50.0),
                trip: None,
            },
        );
        assert!(baggage.problems.iter().any(|issue| matches!(
            issue,
            LoadIssue::StationOverMax { station, by }
                if station == "Gepäck" && (by.as_kg() - 5.0).abs() < 1e-9
        )));
        // Ohne Navlog keine Landung, und nichts Erfundenes.
        assert_eq!(baggage.landing, None);
        assert_eq!(baggage.fuel_at_landing, None);
    }

    /// WB-003: Der Schwerpunkt hinter der hinteren Grenze, mit Betrag.
    /// Leermasse 1830,0, hinten 180 kg bei 3,25 m (585,0), Gepäck 30 kg bei
    /// 3,65 m (109,5): 960 kg, Moment 2524,5, Schwerpunkt 2,62969 m; die
    /// hintere Grenze liegt bei 2,59 m, also 39,7 mm dahinter.
    #[test]
    fn wb_003_cg_behind_the_aft_limit() {
        let result = mass_balance(
            &sheet(),
            &loading(&[(2, 180.0), (3, 30.0)]),
            FuelLoad {
                at_takeoff: FuelVolume::ZERO,
                trip: None,
            },
        );
        assert!((result.takeoff.arm.as_m() - 2.629_687_5).abs() < 1e-9);
        let Some(LoadIssue::CgOutside {
            when: LoadMoment::Takeoff,
            deviation: CgDeviation::Aft(by),
        }) = result.problems.first()
        else {
            panic!("{:?}", result.problems);
        };
        assert!((by.as_mm() - 39.6875).abs() < 1e-6);
        assert_eq!(
            result.problems[0].text(MassUnit::Kilograms, ArmUnit::Millimeters),
            "Beim Abflug liegt der Schwerpunkt außerhalb: 40 mm hinter der hinteren Grenze"
        );

        // Vor der vorderen Grenze: nur vorn beladen, 1830,0 + 200 · 2,30 =
        // 2290,0 bei 950 kg, Schwerpunkt 2,41053 m. Die vordere Grenze ist
        // bis 980 kg 2,40 m: darin. Mit einem Leerschwerpunkt von 2,38 m
        // liegt er bei (1785 + 460) / 950 = 2,36316 m, 36,8 mm davor.
        let nose = LoadSheet {
            empty_arm: m(2.38),
            ..sheet()
        };
        let forward = mass_balance(
            &nose,
            &loading(&[(1, 200.0)]),
            FuelLoad {
                at_takeoff: FuelVolume::ZERO,
                trip: None,
            },
        );
        let Some(LoadIssue::CgOutside {
            deviation: CgDeviation::Forward(by),
            ..
        }) = forward.problems.first()
        else {
            panic!("{:?}", forward.problems);
        };
        assert!((by.as_mm() - 36.842_105).abs() < 1e-3);
    }

    /// WB-003: Der Rand zählt zum Bereich, an den Ecken wie auf den Kanten,
    /// auch auf der schrägen vorderen Grenze. Und der Schwerpunkt wird für
    /// jeden Stand des Kraftstoffs geprüft.
    #[test]
    fn wb_003_edge_counts_and_fuel_burn_is_followed() {
        // Genau die höchstzulässige Abflugmasse an der hinteren Ecke:
        // Leermasse 400 kg bei 2,59 m, also bleibt jeder Punkt bei 2,59 m.
        let on_corner = LoadSheet {
            empty_arm: m(2.59),
            max_landing_mass: None,
            max_zero_fuel_mass: None,
            stations: vec![LoadStation {
                id: 1,
                name: "Last".to_owned(),
                arm: m(2.59),
                max_mass: None,
            }],
            fuel_arm: Some(m(2.59)),
            ..sheet()
        };
        let exact = mass_balance(
            &on_corner,
            &loading(&[(1, 400.0)]),
            FuelLoad {
                at_takeoff: FuelVolume::ZERO,
                trip: None,
            },
        );
        assert!((exact.takeoff.mass.as_kg() - 1150.0).abs() < 1e-9);
        assert!(exact.within_limits(), "{:?}", exact.problems);
        // Auf der schrägen Kante zwischen (2,40; 980) und (2,46; 1150): bei
        // 1065 kg liegt sie bei 2,43 m.
        let slanted = LoadSheet {
            empty_arm: m(2.43),
            stations: vec![LoadStation {
                id: 1,
                name: "Last".to_owned(),
                arm: m(2.43),
                max_mass: None,
            }],
            max_zero_fuel_mass: None,
            ..sheet()
        };
        let on_edge = mass_balance(
            &slanted,
            &loading(&[(1, 315.0)]),
            FuelLoad {
                at_takeoff: FuelVolume::ZERO,
                trip: None,
            },
        );
        assert!(on_edge.within_limits(), "{:?}", on_edge.problems);
        // Ein Kilogramm mehr, und der Punkt liegt vor der Kante.
        let beyond = mass_balance(
            &slanted,
            &loading(&[(1, 316.0)]),
            FuelLoad {
                at_takeoff: FuelVolume::ZERO,
                trip: None,
            },
        );
        assert!(matches!(
            beyond.problems.first(),
            Some(LoadIssue::CgOutside {
                deviation: CgDeviation::Forward(_),
                ..
            })
        ));

        // Kraftstoff weit vor dem Schwerpunkt (1,20 m): Beim Verbrauch
        // wandert der Schwerpunkt nach hinten. Hinten 170 kg bei 3,25 m
        // (552,5) und 30 kg Gepäck bei 3,65 m (109,5): ohne Kraftstoff
        // 950 kg, Moment 2492,0, Schwerpunkt 2,62316 m, hinter der Grenze
        // 2,59 m. Mit l Litern: (2492 + 0,864·l) / (950 + 0,72·l). Das ist
        // 2,59 bei l = 31,5 / 1,0008 = 31,47 l; mit mehr liegt er darin.
        let tail_heavy = LoadSheet {
            fuel_arm: Some(m(1.20)),
            ..sheet()
        };
        let load = loading(&[(2, 170.0), (3, 30.0)]);
        // Abflug mit 150 l (1058 kg, 2,47788 m), Landung mit 120 l
        // (1036,4 kg, 2,50452 m): beides darin. Der Hinweis nennt den ersten
        // geprüften Stand unter 31,47 l; geprüft wird in Schritten von
        // 120 l / 200 = 0,6 l, also 31,2 l.
        let burn = mass_balance(
            &tail_heavy,
            &load,
            FuelLoad {
                at_takeoff: liters(150.0),
                trip: Some(liters(30.0)),
            },
        );
        assert!((burn.takeoff.arm.as_m() - 2.477_882_797).abs() < 1e-8);
        assert!(burn.within_limits(), "{:?}", burn.problems);
        let [
            LoadIssue::CgOutside {
                when: LoadMoment::EnRoute { fuel },
                deviation: CgDeviation::Aft(_),
            },
        ] = burn.cautions.as_slice()
        else {
            panic!("{:?}", burn.cautions);
        };
        assert!((fuel.as_liters() - 31.2).abs() < 1e-6, "{fuel:?}");
        // Mit 130 l für die Route bleiben 20 l: 964,4 kg, Moment 2509,28,
        // Schwerpunkt 2,60191 m, 11,9 mm hinter der Grenze. Das ist keine
        // Warnung mehr, sondern ein Mangel der Landung.
        let short = mass_balance(
            &tail_heavy,
            &load,
            FuelLoad {
                at_takeoff: liters(150.0),
                trip: Some(liters(130.0)),
            },
        );
        let [
            LoadIssue::CgOutside {
                when: LoadMoment::Landing,
                deviation: CgDeviation::Aft(by),
            },
        ] = short.problems.as_slice()
        else {
            panic!("{:?}", short.problems);
        };
        assert!((by.as_mm() - 11.908).abs() < 0.01, "{by:?}");
        assert!(short.cautions.is_empty(), "{:?}", short.cautions);
    }

    /// ACFT-006: Unbrauchbare Beladeblätter werden mit Grund abgelehnt.
    #[test]
    fn acft_006_unusable_load_sheets_are_rejected() {
        let cases: Vec<(LoadSheet, LoadSheetError, &str)> = vec![
            (
                LoadSheet {
                    empty_mass: Mass::ZERO,
                    ..sheet()
                },
                LoadSheetError::EmptyMass,
                "Leermasse",
            ),
            (
                LoadSheet {
                    max_takeoff_mass: kg(700.0),
                    ..sheet()
                },
                LoadSheetError::MaxTakeoffMass,
                "Abflugmasse",
            ),
            (
                LoadSheet {
                    max_landing_mass: Some(kg(1200.0)),
                    ..sheet()
                },
                LoadSheetError::MaxLandingMass,
                "Landemasse",
            ),
            (
                LoadSheet {
                    fuel_density_kg_per_l: None,
                    ..sheet()
                },
                LoadSheetError::FuelIncomplete,
                "Hebelarm und Dichte",
            ),
            (
                LoadSheet {
                    fuel_density_kg_per_l: Some(7.2),
                    ..sheet()
                },
                LoadSheetError::FuelDensity,
                "0,5 und 1 kg/l",
            ),
            (
                LoadSheet {
                    envelope: sheet().envelope.into_iter().take(2).collect(),
                    ..sheet()
                },
                LoadSheetError::EnvelopeTooFewPoints,
                "drei Punkte",
            ),
            (
                LoadSheet {
                    empty_arm: m(250.0),
                    ..sheet()
                },
                LoadSheetError::Arm,
                "Hebelarm",
            ),
        ];
        for (sheet, expected, reason) in cases {
            let err = sheet.checked().unwrap_err();
            assert_eq!(err, expected);
            assert!(err.to_string().contains(reason), "{err}");
        }
        // Punkte in falscher Reihenfolge: Die Kanten kreuzen sich.
        let mut crossed = sheet();
        crossed.envelope.swap(1, 3);
        assert_eq!(
            crossed.checked().unwrap_err(),
            LoadSheetError::EnvelopeCrossing
        );
        // Alle Punkte auf einer Linie.
        let flat = LoadSheet {
            envelope: vec![
                EnvelopePoint {
                    arm: m(2.4),
                    mass: kg(800.0),
                },
                EnvelopePoint {
                    arm: m(2.4),
                    mass: kg(900.0),
                },
                EnvelopePoint {
                    arm: m(2.4),
                    mass: kg(1000.0),
                },
            ],
            ..sheet()
        };
        assert_eq!(flat.checked().unwrap_err(), LoadSheetError::EnvelopeFlat);
        // Zwei Stationen mit derselben Kennung.
        let mut twice = sheet();
        twice.stations[1].id = 1;
        assert_eq!(
            twice.checked().unwrap_err(),
            LoadSheetError::StationIdRepeated
        );
        let mut unnamed = sheet();
        unnamed.stations[0].name = "  ".to_owned();
        assert_eq!(
            unnamed.checked().unwrap_err(),
            LoadSheetError::StationNameMissing
        );
        // Aufgeräumt: Leerraum um den Namen fällt weg.
        assert_eq!(sheet().stations[0].name, "Vordere Sitze");
        assert_eq!(sheet().next_station_id(), 4);
        // Ohne Hüllkurve ist das Blatt brauchbar; dann sind nur Massen
        // beurteilt.
        let bare = LoadSheet {
            envelope: Vec::new(),
            ..sheet()
        }
        .checked()
        .unwrap();
        let result = mass_balance(
            &bare,
            &loading(&[(1, 80.0)]),
            FuelLoad {
                at_takeoff: liters(50.0),
                trip: None,
            },
        );
        assert!(!result.cg_checked);
        assert!(result.within_limits());
    }

    /// WB-001: Einheiten des Beladeblatts. Pfund und Zoll gehen über
    /// `ofd-units`; die Anzeige rundet Meter auf den Millimeter.
    #[test]
    fn wb_001_units_of_the_load_sheet() {
        assert_eq!(MassUnit::Pounds.text(kg(453.592_37)), "1000,0 lb");
        assert_eq!(MassUnit::Kilograms.text(kg(932.46)), "932,5 kg");
        assert_eq!(ArmUnit::Meters.text(m(2.4084)), "2,408 m");
        assert_eq!(ArmUnit::Millimeters.text(m(2.4084)), "2408 mm");
        assert_eq!(ArmUnit::Inches.text(m(1.016)), "40,00 in");
        for unit in MassUnit::ALL {
            assert_eq!(MassUnit::from_code(unit.code()), Some(unit));
            let back = unit.mass(unit.value(kg(600.0))).unwrap();
            assert!((back.as_kg() - 600.0).abs() < 1e-9);
        }
        for unit in ArmUnit::ALL {
            assert_eq!(ArmUnit::from_code(unit.code()), Some(unit));
            let back = unit.arm(unit.value(m(2.5))).unwrap();
            assert!((back.as_m() - 2.5).abs() < 1e-12);
        }
        assert_eq!(MassUnit::from_code("t"), None);
        assert_eq!(ArmUnit::from_code("cm"), None);
        // Eine Angabe für eine Station, die es nicht gibt, wird gemeldet
        // und nicht eingerechnet.
        let stale = mass_balance(
            &sheet(),
            &loading(&[(1, 80.0), (9, 25.0)]),
            FuelLoad {
                at_takeoff: FuelVolume::ZERO,
                trip: None,
            },
        );
        assert!((stale.takeoff.mass.as_kg() - 830.0).abs() < 1e-9);
        assert!(stale.problems.iter().any(|issue| matches!(
            issue,
            LoadIssue::UnknownStation { mass } if (mass.as_kg() - 25.0).abs() < 1e-9
        )));
    }
}
