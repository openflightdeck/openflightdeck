//! Geschwindigkeiten.

use std::fmt;
use std::time::Duration;

use crate::{
    Distance, METERS_PER_FOOT, METERS_PER_KILOMETER, METERS_PER_NAUTICAL_MILE, SECONDS_PER_HOUR,
    SECONDS_PER_MINUTE, UnitsError, finite,
};

/// Eine Geschwindigkeit, z.B. über Grund oder gegenüber der Luft.
///
/// Welche der beiden gemeint ist, sagt der Name des Felds, in dem der Wert
/// steht (`ground_speed`, `true_airspeed`). Intern in Metern je Sekunde.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct Speed {
    meters_per_second: f64,
}

impl Speed {
    /// Stillstand.
    pub const ZERO: Self = Self {
        meters_per_second: 0.0,
    };

    /// Geschwindigkeit aus Metern je Sekunde.
    pub fn from_mps(meters_per_second: f64) -> Result<Self, UnitsError> {
        Ok(Self {
            meters_per_second: finite("Geschwindigkeit", meters_per_second)?,
        })
    }

    /// Geschwindigkeit aus Knoten (1 kt = 1852 m je Stunde).
    pub fn from_kt(knots: f64) -> Result<Self, UnitsError> {
        Self::from_mps(
            finite("Geschwindigkeit", knots)? * METERS_PER_NAUTICAL_MILE / SECONDS_PER_HOUR,
        )
    }

    /// Geschwindigkeit aus Kilometern je Stunde.
    pub fn from_kmh(kilometers_per_hour: f64) -> Result<Self, UnitsError> {
        Self::from_mps(
            finite("Geschwindigkeit", kilometers_per_hour)? * METERS_PER_KILOMETER
                / SECONDS_PER_HOUR,
        )
    }

    /// Geschwindigkeit aus Fuß je Minute, z.B. eine Steig- oder Sinkrate.
    pub fn from_ft_per_min(feet_per_minute: f64) -> Result<Self, UnitsError> {
        Self::from_mps(
            finite("Geschwindigkeit", feet_per_minute)? * METERS_PER_FOOT / SECONDS_PER_MINUTE,
        )
    }

    /// Wert in Metern je Sekunde.
    #[must_use]
    pub fn as_mps(self) -> f64 {
        self.meters_per_second
    }

    /// Wert in Knoten.
    #[must_use]
    pub fn as_kt(self) -> f64 {
        self.meters_per_second * SECONDS_PER_HOUR / METERS_PER_NAUTICAL_MILE
    }

    /// Wert in Fuß je Minute.
    #[must_use]
    pub fn as_ft_per_min(self) -> f64 {
        self.meters_per_second * SECONDS_PER_MINUTE / METERS_PER_FOOT
    }

    /// Wert in Kilometern je Stunde.
    #[must_use]
    pub fn as_kmh(self) -> f64 {
        self.meters_per_second * SECONDS_PER_HOUR / METERS_PER_KILOMETER
    }

    /// Strecke, die in `time` mit dieser Geschwindigkeit zurückgelegt wird.
    #[must_use]
    pub fn distance_in(self, time: Duration) -> Distance {
        Distance::from_m_unchecked(self.meters_per_second * time.as_secs_f64())
    }

    /// Zeit für `distance` mit dieser Geschwindigkeit.
    ///
    /// Fehler, wenn die Geschwindigkeit nicht positiv ist, die Strecke negativ
    /// ist oder die Zeit nicht darstellbar wäre.
    pub fn time_for(self, distance: Distance) -> Result<Duration, UnitsError> {
        if self.meters_per_second <= 0.0 {
            return Err(UnitsError::NotMoving);
        }
        let seconds = distance.as_m() / self.meters_per_second;
        Duration::try_from_secs_f64(seconds).map_err(|_| UnitsError::OutOfRange {
            quantity: "Zeit in Sekunden",
            value: seconds,
            min: 0.0,
            max: Duration::MAX.as_secs_f64(),
        })
    }
}

impl fmt::Display for Speed {
    /// Schreibt die Geschwindigkeit in ganzen Knoten.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.0} kt", self.as_kt())
    }
}
