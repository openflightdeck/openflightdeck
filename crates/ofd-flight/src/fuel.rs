//! Kraftstoff: Menge und Verbrauch.
//!
//! Gerechnet wird in Litern, wie Flughandbücher und Tankuhren der
//! Flugzeuge, für die diese App gedacht ist, sie nennen. Die Einheit steht
//! im Namen jeder Methode.

use std::fmt;
use std::ops::Add;
use std::time::Duration;

use ofd_units::SECONDS_PER_HOUR;

use crate::navlog::NavlogError;

/// Größte Menge, die als Kraftstoff angenommen wird, in Litern. Alles darüber
/// ist ein Eingabefehler.
const MAX_LITERS: f64 = 1_000_000.0;

/// Eine Kraftstoffmenge.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct FuelVolume {
    liters: f64,
}

impl FuelVolume {
    /// Kein Kraftstoff.
    pub const ZERO: Self = Self { liters: 0.0 };

    /// Menge aus Litern. Fehler bei negativen, nicht endlichen oder
    /// unsinnig großen Werten.
    pub fn from_liters(liters: f64) -> Result<Self, NavlogError> {
        if liters.is_finite() && (0.0..=MAX_LITERS).contains(&liters) {
            Ok(Self { liters })
        } else {
            Err(NavlogError::InvalidFuel)
        }
    }

    /// Wert in Litern.
    #[must_use]
    pub fn as_liters(self) -> f64 {
        self.liters
    }

    /// Was von dieser Menge bleibt, wenn `used` verbraucht ist; null, wenn
    /// mehr verbraucht wird, als da ist.
    #[must_use]
    pub fn saturating_sub(self, used: Self) -> Self {
        Self {
            liters: (self.liters - used.liters).max(0.0),
        }
    }
}

impl Add for FuelVolume {
    type Output = Self;

    fn add(self, rhs: Self) -> Self {
        Self {
            liters: (self.liters + rhs.liters).min(f64::MAX),
        }
    }
}

impl fmt::Display for FuelVolume {
    /// Schreibt die Menge in Litern mit einer Nachkommastelle.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1} l", self.liters)
    }
}

/// Ein Verbrauch je Zeit.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct FuelFlow {
    liters_per_hour: f64,
}

impl FuelFlow {
    /// Verbrauch aus Litern je Stunde. Fehler, wenn der Wert nicht positiv,
    /// nicht endlich oder unsinnig groß ist.
    pub fn from_liters_per_hour(liters_per_hour: f64) -> Result<Self, NavlogError> {
        if liters_per_hour.is_finite() && liters_per_hour > 0.0 && liters_per_hour <= MAX_LITERS {
            Ok(Self { liters_per_hour })
        } else {
            Err(NavlogError::InvalidFuel)
        }
    }

    /// Wert in Litern je Stunde.
    #[must_use]
    pub fn as_liters_per_hour(self) -> f64 {
        self.liters_per_hour
    }

    /// Menge, die in `time` verbraucht wird.
    #[must_use]
    pub fn used_in(self, time: Duration) -> FuelVolume {
        FuelVolume {
            liters: (self.liters_per_hour * time.as_secs_f64() / SECONDS_PER_HOUR).min(f64::MAX),
        }
    }
}

impl FuelFlow {
    /// Zeit, für die `volume` bei diesem Verbrauch reicht.
    #[must_use]
    pub fn time_for(self, volume: FuelVolume) -> Duration {
        // Der Verbrauch ist größer als null, die Menge nicht negativ.
        Duration::try_from_secs_f64(volume.liters / self.liters_per_hour * SECONDS_PER_HOUR)
            .unwrap_or(Duration::MAX)
    }
}

impl fmt::Display for FuelFlow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1} l/h", self.liters_per_hour)
    }
}
