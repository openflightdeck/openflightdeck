//! Die Flugzeugdatei (CLI-009): ein Flugzeug mit seinem Beladeblatt und
//! seinen Checklisten als JSON, in den Einheiten, in denen der Pilot die
//! Zahlen im Flughandbuch findet.
//!
//! ```json
//! {
//!   "name": "Zweisitzer", "registration": "D-ETWO", "kind": "aeroplane",
//!   "speed_unit": "kt", "cruise_speed": 110, "fuel_flow_lph": 28,
//!   "usable_fuel_l": 100, "reserve_min": 45,
//!   "climb": {"rate_fpm": 600, "speed": 75, "fuel_flow_lph": 36},
//!   "descent": {"rate_fpm": 500, "speed": 115, "fuel_flow_lph": 18},
//!   "taxi_fuel_l": 3, "stall_speed": 45,
//!   "load_sheet": {
//!     "mass_unit": "kg", "arm_unit": "m",
//!     "empty_mass": 530, "empty_arm": 0.245, "max_takeoff_mass": 750,
//!     "stations": [{"name": "Pilot und Fluggast", "arm": 0.143},
//!                  {"name": "Gepäck", "arm": 0.824, "max_mass": 20}],
//!     "fuel_arm": 0.824, "fuel_density_kg_per_l": 0.72,
//!     "envelope": [[0.202, 520], [0.202, 730], [0.208, 750]]
//!   },
//!   "checklists": [{"name": "Vor dem Anlassen", "kind": "normal",
//!                   "items": ["Gurte .... angelegt", "Bremse .... gesetzt"]}],
//!   "flight_plan": {"type": "C172", "wake": "L", "equipment": "Y",
//!                   "surveillance": "S", "colour": "Weiß mit blauen Streifen",
//!                   "emergency_radio": ["elt"], "survival": [], "jackets": []}
//! }
//! ```
//!
//! Außer dem Namen ist jede Angabe freiwillig. Ein Schlüssel, den die Datei
//! nennt und das Programm nicht kennt, ist ein Fehler: Ein Tippfehler soll
//! nicht dazu führen, dass eine Angabe stillschweigend fehlt. Geprüft werden
//! die Werte im Kern wie die Eingaben der App.

use std::time::Duration;

use ofd_flight::{
    AircraftKind, AircraftProfile, ArmUnit, Checklist, ChecklistKind, EmergencyRadio,
    EnvelopePoint, FplAircraft, FuelFlow, FuelVolume, LifeJackets, LoadSheet, LoadStation,
    MassUnit, SpeedUnit, SurvivalEquipment, VerticalPerformance, WakeCategory,
};
use ofd_units::Speed;
use serde_json::{Map, Value};

/// Was eine Flugzeugdatei enthält.
pub struct AircraftFile {
    /// Das Flugzeug, vom Kern noch nicht geprüft.
    pub profile: AircraftProfile,
    /// Seine Checklisten.
    pub checklists: Vec<Checklist>,
    /// Was es für den Flugplan nennt (FPL-001), vom Kern noch nicht
    /// geprüft.
    pub flight_plan: Option<FplAircraft>,
}

/// Ein Objekt der Datei, aus dem jeder Schlüssel genau einmal gelesen wird.
struct Fields {
    /// Wo das Objekt steht, für Fehlermeldungen.
    at: String,
    map: Map<String, Value>,
}

impl Fields {
    fn new(at: &str, value: Value) -> Result<Self, String> {
        match value {
            Value::Object(map) => Ok(Self {
                at: at.to_owned(),
                map,
            }),
            _ => Err(format!("{at}: erwartet wird ein Objekt in {{ }}")),
        }
    }

    /// Nimmt einen Schlüssel heraus; `null` zählt wie nicht genannt.
    fn take(&mut self, key: &str) -> Option<Value> {
        self.map.remove(key).filter(|value| !value.is_null())
    }

    fn number(&mut self, key: &str) -> Result<Option<f64>, String> {
        match self.take(key) {
            None => Ok(None),
            Some(value) => value
                .as_f64()
                .filter(|number| number.is_finite())
                .map(Some)
                .ok_or_else(|| format!("{}: „{key}“ erwartet eine Zahl", self.at)),
        }
    }

    fn required_number(&mut self, key: &str) -> Result<f64, String> {
        self.number(key)?
            .ok_or_else(|| format!("{}: „{key}“ fehlt", self.at))
    }

    fn text(&mut self, key: &str) -> Result<Option<String>, String> {
        match self.take(key) {
            None => Ok(None),
            Some(Value::String(text)) => Ok(Some(text)),
            Some(_) => Err(format!("{}: „{key}“ erwartet einen Text", self.at)),
        }
    }

    fn list(&mut self, key: &str) -> Result<Vec<Value>, String> {
        match self.take(key) {
            None => Ok(Vec::new()),
            Some(Value::Array(list)) => Ok(list),
            Some(_) => Err(format!("{}: „{key}“ erwartet eine Liste in [ ]", self.at)),
        }
    }

    /// Am Ende darf nichts übrig sein.
    fn done(self) -> Result<(), String> {
        match self.map.keys().next() {
            None => Ok(()),
            Some(key) => Err(format!("{}: unbekannte Angabe „{key}“", self.at)),
        }
    }
}

fn unusable(at: &str, err: &dyn std::fmt::Display) -> String {
    format!("{at}: {err}")
}

fn vertical(
    at: &str,
    unit: SpeedUnit,
    value: Option<Value>,
) -> Result<Option<VerticalPerformance>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let mut fields = Fields::new(at, value)?;
    let performance = VerticalPerformance {
        rate: Speed::from_ft_per_min(fields.required_number("rate_fpm")?)
            .map_err(|err| unusable(at, &err))?,
        true_airspeed: fields
            .number("speed")?
            .map(|value| unit.speed(value))
            .transpose()
            .map_err(|err| unusable(at, &err))?,
        fuel_flow: fields
            .number("fuel_flow_lph")?
            .map(FuelFlow::from_liters_per_hour)
            .transpose()
            .map_err(|err| unusable(at, &err))?,
    };
    fields.done()?;
    Ok(Some(performance))
}

fn load_sheet(value: Value) -> Result<LoadSheet, String> {
    let at = "load_sheet";
    let mut fields = Fields::new(at, value)?;
    let mass_unit = match fields.text("mass_unit")? {
        None => MassUnit::Kilograms,
        Some(code) => MassUnit::from_code(&code)
            .ok_or_else(|| format!("{at}: „mass_unit“ erwartet kg oder lb, nicht „{code}“"))?,
    };
    let arm_unit = match fields.text("arm_unit")? {
        None => ArmUnit::Meters,
        Some(code) => ArmUnit::from_code(&code)
            .ok_or_else(|| format!("{at}: „arm_unit“ erwartet m, mm oder in, nicht „{code}“"))?,
    };
    let mass = |value: f64| mass_unit.mass(value).map_err(|err| unusable(at, &err));
    let arm = |value: f64| arm_unit.arm(value).map_err(|err| unusable(at, &err));
    let mut stations = Vec::new();
    for (index, value) in fields.list("stations")?.into_iter().enumerate() {
        let place = format!("{at}, Station {}", index + 1);
        let mut station = Fields::new(&place, value)?;
        stations.push(LoadStation {
            // Die Stationen sind in der Reihenfolge der Datei nummeriert.
            id: u32::try_from(index + 1).map_err(|err| unusable(&place, &err))?,
            name: station
                .text("name")?
                .ok_or_else(|| format!("{place}: „name“ fehlt"))?,
            arm: arm(station.required_number("arm")?)?,
            max_mass: station.number("max_mass")?.map(mass).transpose()?,
        });
        station.done()?;
    }
    let mut envelope = Vec::new();
    for (index, value) in fields.list("envelope")?.into_iter().enumerate() {
        let pair = value
            .as_array()
            .map(|pair| pair.iter().map(Value::as_f64).collect::<Option<Vec<f64>>>());
        let Some(Some(&[at_arm, at_mass])) = pair.as_ref().map(|pair| pair.as_deref()) else {
            return Err(format!(
                "{at}: Punkt {} der Hüllkurve erwartet [Schwerpunktlage, Masse]",
                index + 1
            ));
        };
        envelope.push(EnvelopePoint {
            arm: arm(at_arm)?,
            mass: mass(at_mass)?,
        });
    }
    let sheet = LoadSheet {
        mass_unit,
        arm_unit,
        max_landing_mass: fields.number("max_landing_mass")?.map(mass).transpose()?,
        max_zero_fuel_mass: fields.number("max_zero_fuel_mass")?.map(mass).transpose()?,
        stations,
        fuel_arm: fields.number("fuel_arm")?.map(arm).transpose()?,
        fuel_density_kg_per_l: fields.number("fuel_density_kg_per_l")?,
        envelope,
        ..LoadSheet::new(
            mass(fields.required_number("empty_mass")?)?,
            arm(fields.required_number("empty_arm")?)?,
            mass(fields.required_number("max_takeoff_mass")?)?,
        )
    };
    fields.done()?;
    Ok(sheet)
}

fn checklist(index: usize, value: Value) -> Result<Checklist, String> {
    let at = format!("Checkliste {}", index + 1);
    let mut fields = Fields::new(&at, value)?;
    let name = fields
        .text("name")?
        .ok_or_else(|| format!("{at}: „name“ fehlt"))?;
    let kind = match fields.text("kind")? {
        None => ChecklistKind::Normal,
        Some(code) => ChecklistKind::from_code(&code).ok_or_else(|| {
            format!("{at}: „kind“ erwartet normal oder emergency, nicht „{code}“")
        })?,
    };
    let mut lines = Vec::new();
    for item in fields.list("items")? {
        match item {
            Value::String(line) => lines.push(line),
            _ => return Err(format!("{at}: jeder Punkt in „items“ ist ein Text")),
        }
    }
    fields.done()?;
    Checklist::from_text(&name, kind, &lines.join("\n")).map_err(|err| unusable(&at, &err))
}

/// Liest, welche der Wörter in `known` eine Liste nennt; ein anderes Wort
/// ist ein Fehler.
fn flags<const N: usize>(
    fields: &mut Fields,
    key: &str,
    known: [&str; N],
) -> Result<[bool; N], String> {
    let mut set = [false; N];
    for value in fields.list(key)? {
        let slot = value
            .as_str()
            .and_then(|word| known.iter().position(|name| *name == word))
            .and_then(|index| set.get_mut(index));
        match slot {
            Some(slot) => *slot = true,
            None => {
                return Err(format!(
                    "{}: „{key}“ kennt {}, nicht {value}",
                    fields.at,
                    known.join(", ")
                ));
            }
        }
    }
    Ok(set)
}

/// Die Angaben des Flugzeugs für den Flugplan (FPL-001).
fn flight_plan(value: Value) -> Result<FplAircraft, String> {
    let at = "flight_plan";
    let mut fields = Fields::new(at, value)?;
    let text =
        |fields: &mut Fields, key: &str| Ok::<_, String>(fields.text(key)?.unwrap_or_default());
    let wake = match fields.text("wake")? {
        None => WakeCategory::Light,
        Some(code) => WakeCategory::from_code(&code)
            .ok_or_else(|| format!("{at}: „wake“ erwartet L, M, H oder J, nicht „{code}“"))?,
    };
    let [radio_uhf, radio_vhf, elt] = flags(&mut fields, "emergency_radio", ["uhf", "vhf", "elt"])?;
    let [polar, desert, maritime, jungle] = flags(
        &mut fields,
        "survival",
        ["polar", "desert", "maritime", "jungle"],
    )?;
    let [light, fluorescein, uhf, vhf] = flags(
        &mut fields,
        "jackets",
        ["light", "fluorescein", "uhf", "vhf"],
    )?;
    let data = FplAircraft {
        type_designator: text(&mut fields, "type")?,
        type_name: text(&mut fields, "type_name")?,
        wake,
        equipment: text(&mut fields, "equipment")?,
        surveillance: text(&mut fields, "surveillance")?,
        colour: text(&mut fields, "colour")?,
        emergency_radio: EmergencyRadio {
            uhf: radio_uhf,
            vhf: radio_vhf,
            elt,
        },
        survival: SurvivalEquipment {
            polar,
            desert,
            maritime,
            jungle,
        },
        jackets: LifeJackets {
            light,
            fluorescein,
            uhf,
            vhf,
        },
    };
    fields.done()?;
    Ok(data)
}

/// Liest eine Flugzeugdatei.
pub fn parse(text: &str) -> Result<AircraftFile, String> {
    let value: Value = serde_json::from_str(text).map_err(|err| format!("kein JSON: {err}"))?;
    let at = "Flugzeug";
    let mut fields = Fields::new(at, value)?;
    let name = fields
        .text("name")?
        .ok_or_else(|| format!("{at}: „name“ fehlt"))?;
    let unit = match fields.text("speed_unit")? {
        None => SpeedUnit::Knots,
        Some(code) => SpeedUnit::from_code(&code)
            .ok_or_else(|| format!("{at}: „speed_unit“ erwartet kt oder kmh, nicht „{code}“"))?,
    };
    let speed = |value: Option<f64>| {
        value
            .map(|value| unit.speed(value))
            .transpose()
            .map_err(|err| unusable(at, &err))
    };
    let liters = |value: Option<f64>| {
        value
            .map(FuelVolume::from_liters)
            .transpose()
            .map_err(|err| unusable(at, &err))
    };
    let mut profile = AircraftProfile::named(&name);
    profile.speed_unit = unit;
    profile.registration = fields.text("registration")?;
    profile.kind = match fields.text("kind")? {
        None => None,
        Some(code) => Some(
            AircraftKind::from_code(&code)
                .ok_or_else(|| format!("{at}: unbekannte Art „{code}“"))?,
        ),
    };
    profile.cruise_speed = speed(fields.number("cruise_speed")?)?;
    profile.fuel_flow = fields
        .number("fuel_flow_lph")?
        .map(FuelFlow::from_liters_per_hour)
        .transpose()
        .map_err(|err| unusable(at, &err))?;
    profile.usable_fuel = liters(fields.number("usable_fuel_l")?)?;
    if let Some(minutes) = fields.number("reserve_min")? {
        profile.reserve = Duration::try_from_secs_f64(minutes * 60.0)
            .map_err(|_| format!("{at}: „reserve_min“ erwartet Minuten"))?;
    }
    profile.climb = vertical("climb", unit, fields.take("climb"))?;
    profile.descent = vertical("descent", unit, fields.take("descent"))?;
    profile.taxi_fuel = liters(fields.number("taxi_fuel_l")?)?;
    profile.stall_speed = speed(fields.number("stall_speed")?)?;
    profile.load_sheet = fields.take("load_sheet").map(load_sheet).transpose()?;
    let checklists = fields
        .list("checklists")?
        .into_iter()
        .enumerate()
        .map(|(index, value)| checklist(index, value))
        .collect::<Result<Vec<_>, _>>()?;
    let flight_plan = fields.take("flight_plan").map(flight_plan).transpose()?;
    fields.done()?;
    Ok(AircraftFile {
        profile,
        checklists,
        flight_plan,
    })
}
