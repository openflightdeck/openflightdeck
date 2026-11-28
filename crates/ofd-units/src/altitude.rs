//! Höhen mit Bezug: über dem Meer (AMSL), über Grund (AGL) und als Flugfläche
//! (FL), dazu das QNH für den Wechsel zwischen Flugfläche und AMSL.
//!
//! Die drei Bezüge sind getrennte Typen ohne gemeinsame Rechenoperationen.
//! Wer von einem Bezug in den anderen will, braucht die fehlende Angabe:
//!
//! | von → nach | Methode | braucht |
//! | --- | --- | --- |
//! | FL → AMSL | [`FlightLevel::to_amsl`] | [`Qnh`] |
//! | AMSL → FL | [`AltitudeAmsl::to_flight_level`] | [`Qnh`] |
//! | AGL → AMSL | [`HeightAgl::to_amsl`] | Geländehöhe |
//! | AMSL → AGL | [`AltitudeAmsl::to_agl`] | Geländehöhe |
//!
//! Verschiedene Bezüge zu addieren kompiliert nicht (UNITS-001):
//!
//! ```compile_fail
//! use ofd_units::{AltitudeAmsl, HeightAgl};
//! let amsl = AltitudeAmsl::from_ft(2500.0).unwrap();
//! let agl = HeightAgl::from_ft(1000.0).unwrap();
//! let _ = amsl + agl;
//! ```
//!
//! ```compile_fail
//! use ofd_units::{AltitudeAmsl, FlightLevel};
//! let amsl = AltitudeAmsl::from_ft(2500.0).unwrap();
//! let _ = amsl < FlightLevel::new(65);
//! ```
//!
//! Mit der Geländehöhe geht es, und das Ergebnis trägt wieder einen Bezug:
//!
//! ```
//! use ofd_units::{AltitudeAmsl, HeightAgl};
//! let terrain = AltitudeAmsl::from_ft(1500.0).unwrap();
//! let agl = HeightAgl::from_ft(1000.0).unwrap();
//! assert_eq!(agl.to_amsl(terrain), AltitudeAmsl::from_ft(2500.0).unwrap());
//! ```

use std::fmt;
use std::ops::{Add, Sub};

use crate::{Distance, METERS_PER_FOOT, UnitsError, finite, keep_finite};

/// Temperatur der Standardatmosphäre in Meereshöhe in Kelvin (ICAO Doc 7488).
const ISA_SEA_LEVEL_TEMPERATURE_K: f64 = 288.15;
/// Temperaturabnahme der Standardatmosphäre in Kelvin je Meter bis 11 km.
const ISA_LAPSE_RATE_K_PER_M: f64 = 0.0065;
/// Spezifische Gaskonstante trockener Luft in J/(kg·K).
const ISA_GAS_CONSTANT: f64 = 287.052_87;
/// Normfallbeschleunigung in m/s².
const ISA_GRAVITY: f64 = 9.806_65;
/// Standarddruck in Meereshöhe in hPa.
const ISA_SEA_LEVEL_PRESSURE_HPA: f64 = 1013.25;
/// Hektopascal je Zoll Quecksilbersäule.
const HPA_PER_INHG: f64 = 33.863_886_666_667;

/// Höhe der Druckfläche `pressure_hpa` in der Standardatmosphäre, in Fuß über
/// der 1013,25-hPa-Fläche.
fn isa_pressure_altitude_ft(pressure_hpa: f64) -> f64 {
    let exponent = ISA_GAS_CONSTANT * ISA_LAPSE_RATE_K_PER_M / ISA_GRAVITY;
    let ratio = pressure_hpa / ISA_SEA_LEVEL_PRESSURE_HPA;
    let meters =
        ISA_SEA_LEVEL_TEMPERATURE_K / ISA_LAPSE_RATE_K_PER_M * (1.0 - ratio.powf(exponent));
    meters / METERS_PER_FOOT
}

/// Luftdruck in Meereshöhe (QNH), auf den ein Höhenmesser eingestellt wird.
///
/// Zulässig sind 800 bis 1100 hPa. Der Bereich deckt alle je gemessenen Werte
/// ab und fängt Verwechslungen von hPa und inHg ab (29,92 ist kein QNH in hPa).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Qnh {
    hectopascal: f64,
}

impl Qnh {
    /// Standarddruck 1013,25 hPa.
    pub const STANDARD: Self = Self {
        hectopascal: ISA_SEA_LEVEL_PRESSURE_HPA,
    };
    /// Kleinster zulässiger Wert in hPa.
    pub const MIN_HPA: f64 = 800.0;
    /// Größter zulässiger Wert in hPa.
    pub const MAX_HPA: f64 = 1100.0;

    /// QNH aus Hektopascal.
    pub fn from_hpa(hectopascal: f64) -> Result<Self, UnitsError> {
        let value = finite("QNH", hectopascal)?;
        if (Self::MIN_HPA..=Self::MAX_HPA).contains(&value) {
            Ok(Self { hectopascal: value })
        } else {
            Err(UnitsError::OutOfRange {
                quantity: "QNH in hPa",
                value,
                min: Self::MIN_HPA,
                max: Self::MAX_HPA,
            })
        }
    }

    /// QNH aus Zoll Quecksilbersäule (29,92 inHg entsprechen 1013,25 hPa).
    pub fn from_inhg(inches_of_mercury: f64) -> Result<Self, UnitsError> {
        Self::from_hpa(finite("QNH", inches_of_mercury)? * HPA_PER_INHG)
    }

    /// Wert in Hektopascal.
    #[must_use]
    pub fn as_hpa(self) -> f64 {
        self.hectopascal
    }

    /// Wert in Zoll Quecksilbersäule.
    #[must_use]
    pub fn as_inhg(self) -> f64 {
        self.hectopascal / HPA_PER_INHG
    }

    /// Höhe der QNH-Druckfläche über der Standardfläche 1013,25 hPa in Fuß.
    /// Negativ bei hohem, positiv bei tiefem Druck.
    fn pressure_altitude_ft(self) -> f64 {
        isa_pressure_altitude_ft(self.hectopascal)
    }
}

impl fmt::Display for Qnh {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "QNH {:.0} hPa", self.hectopascal)
    }
}

/// Höhe über dem mittleren Meeresspiegel (AMSL).
///
/// Für Höhen aus der Karte, Geländehöhen und Luftraumgrenzen „ft AMSL“.
/// Intern in Fuß, weil Luftfahrtdaten in Fuß vorliegen.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct AltitudeAmsl {
    feet: f64,
}

impl AltitudeAmsl {
    /// Meereshöhe.
    pub const SEA_LEVEL: Self = Self { feet: 0.0 };

    /// Höhe AMSL aus Fuß.
    pub fn from_ft(feet: f64) -> Result<Self, UnitsError> {
        Ok(Self {
            feet: finite("Höhe AMSL", feet)?,
        })
    }

    /// Höhe AMSL aus Metern.
    pub fn from_m(meters: f64) -> Result<Self, UnitsError> {
        Self::from_ft(finite("Höhe AMSL", meters)? / METERS_PER_FOOT)
    }

    /// Wert in Fuß.
    #[must_use]
    pub fn as_ft(self) -> f64 {
        self.feet
    }

    /// Wert in Metern.
    #[must_use]
    pub fn as_m(self) -> f64 {
        self.feet * METERS_PER_FOOT
    }

    /// Höhe über Grund an einer Stelle mit der Geländehöhe `terrain_elevation`.
    #[must_use]
    pub fn to_agl(self, terrain_elevation: AltitudeAmsl) -> HeightAgl {
        HeightAgl {
            feet: keep_finite(self.feet - terrain_elevation.feet),
        }
    }

    /// Flugfläche, die ein Höhenmesser mit Standardeinstellung in dieser Höhe
    /// anzeigt, wenn das QNH `qnh` herrscht.
    ///
    /// Gerechnet wird wie ein Höhenmesser: mit der Standardatmosphäre, ohne
    /// Temperaturkorrektur.
    #[must_use]
    pub fn to_flight_level(self, qnh: Qnh) -> FlightLevel {
        FlightLevel {
            feet: keep_finite(self.feet + qnh.pressure_altitude_ft()),
        }
    }
}

impl Sub for AltitudeAmsl {
    type Output = Distance;

    /// Abstand zweier Höhen AMSL; positiv, wenn `self` höher liegt.
    fn sub(self, rhs: Self) -> Distance {
        Distance::from_m_unchecked((self.feet - rhs.feet) * METERS_PER_FOOT)
    }
}

impl Add<Distance> for AltitudeAmsl {
    type Output = Self;

    fn add(self, rhs: Distance) -> Self {
        Self {
            feet: keep_finite(self.feet + rhs.as_ft()),
        }
    }
}

impl Sub<Distance> for AltitudeAmsl {
    type Output = Self;

    fn sub(self, rhs: Distance) -> Self {
        Self {
            feet: keep_finite(self.feet - rhs.as_ft()),
        }
    }
}

impl fmt::Display for AltitudeAmsl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.0} ft AMSL", self.feet)
    }
}

/// Höhe über Grund (AGL).
///
/// Für Luftraumgrenzen „ft AGL“ und Hindernishöhen. Der Wert darf negativ
/// sein, wenn eine Position rechnerisch unter dem Gelände liegt.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct HeightAgl {
    feet: f64,
}

impl HeightAgl {
    /// Am Boden.
    pub const GROUND: Self = Self { feet: 0.0 };

    /// Höhe AGL aus Fuß.
    pub fn from_ft(feet: f64) -> Result<Self, UnitsError> {
        Ok(Self {
            feet: finite("Höhe AGL", feet)?,
        })
    }

    /// Höhe AGL aus Metern.
    pub fn from_m(meters: f64) -> Result<Self, UnitsError> {
        Self::from_ft(finite("Höhe AGL", meters)? / METERS_PER_FOOT)
    }

    /// Wert in Fuß.
    #[must_use]
    pub fn as_ft(self) -> f64 {
        self.feet
    }

    /// Wert in Metern.
    #[must_use]
    pub fn as_m(self) -> f64 {
        self.feet * METERS_PER_FOOT
    }

    /// Höhe AMSL an einer Stelle mit der Geländehöhe `terrain_elevation`.
    #[must_use]
    pub fn to_amsl(self, terrain_elevation: AltitudeAmsl) -> AltitudeAmsl {
        AltitudeAmsl {
            feet: keep_finite(self.feet + terrain_elevation.feet),
        }
    }
}

impl Sub for HeightAgl {
    type Output = Distance;

    /// Abstand zweier Höhen AGL; positiv, wenn `self` höher liegt.
    fn sub(self, rhs: Self) -> Distance {
        Distance::from_m_unchecked((self.feet - rhs.feet) * METERS_PER_FOOT)
    }
}

impl Add<Distance> for HeightAgl {
    type Output = Self;

    fn add(self, rhs: Distance) -> Self {
        Self {
            feet: keep_finite(self.feet + rhs.as_ft()),
        }
    }
}

impl Sub<Distance> for HeightAgl {
    type Output = Self;

    fn sub(self, rhs: Distance) -> Self {
        Self {
            feet: keep_finite(self.feet - rhs.as_ft()),
        }
    }
}

impl fmt::Display for HeightAgl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.0} ft AGL", self.feet)
    }
}

/// Flugfläche: Druckhöhe bezogen auf 1013,25 hPa, in Hundert Fuß gezählt.
///
/// FL065 ist die Fläche, auf der ein Höhenmesser mit Standardeinstellung
/// 6500 ft anzeigt. Wie hoch das über dem Meer ist, hängt vom QNH ab; deshalb
/// gibt es keine Umrechnung ohne [`Qnh`].
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct FlightLevel {
    /// Druckhöhe in Fuß.
    feet: f64,
}

impl FlightLevel {
    /// Flugfläche aus ihrer Nummer, `FlightLevel::new(65)` ist FL065.
    #[must_use]
    pub const fn new(level: u16) -> Self {
        Self {
            feet: level as f64 * 100.0,
        }
    }

    /// Flugfläche aus einer Druckhöhe in Fuß, z.B. vom Transponder oder aus
    /// GDL90.
    pub fn from_pressure_altitude_ft(feet: f64) -> Result<Self, UnitsError> {
        Ok(Self {
            feet: finite("Druckhöhe", feet)?,
        })
    }

    /// Nummer der Flugfläche, also die Druckhöhe in Hundert Fuß.
    #[must_use]
    pub fn level(self) -> f64 {
        self.feet / 100.0
    }

    /// Druckhöhe in Fuß.
    #[must_use]
    pub fn as_pressure_altitude_ft(self) -> f64 {
        self.feet
    }

    /// Höhe AMSL dieser Flugfläche beim QNH `qnh`.
    ///
    /// Gerechnet wird wie ein Höhenmesser: mit der Standardatmosphäre, ohne
    /// Temperaturkorrektur. Bei 1013,25 hPa ist FL065 genau 6500 ft AMSL; je
    /// hPa darunter liegt die Fläche rund 27 ft tiefer.
    #[must_use]
    pub fn to_amsl(self, qnh: Qnh) -> AltitudeAmsl {
        AltitudeAmsl {
            feet: keep_finite(self.feet - qnh.pressure_altitude_ft()),
        }
    }
}

impl fmt::Display for FlightLevel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FL{:03.0}", self.level())
    }
}
