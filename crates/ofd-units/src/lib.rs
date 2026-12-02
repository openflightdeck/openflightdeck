//! Typen für Höhen (AMSL, AGL, FL), Kurse (rechtweisend, missweisend),
//! Distanzen, Geschwindigkeiten und Massen mit explizitem Bezugssystem.
//!
//! Unterste Schicht des Kerns, ohne interne Abhängigkeiten. Verwechslungen von
//! Bezugssystemen sind die gefährlichsten Fehler eines EFB, deshalb gibt es hier
//! keine nackten Zahlen für Höhen oder Winkel.
//!
//! # Grundsätze
//!
//! - **Jeder Bezug ist ein eigener Typ.** [`AltitudeAmsl`], [`HeightAgl`] und
//!   [`FlightLevel`] lassen sich nicht addieren oder vergleichen; ebenso
//!   [`TrueCourse`] und [`MagneticCourse`]. Der Wechsel des Bezugs geht nur über
//!   eine benannte Methode, die den fehlenden Wert verlangt (QNH,
//!   Geländehöhe, Missweisung).
//! - **Jeder Wert ist endlich.** Die Konstruktoren lehnen `NaN` und Unendlich
//!   mit [`UnitsError`] ab, damit kein Vergleich stillschweigend `false` liefert.
//! - **Die Einheit steht im Namen.** Es gibt kein `new(f64)`, sondern
//!   `from_ft`, `from_nm`, `as_kt` und so weiter.
//!
//! # Beispiel
//!
//! ```
//! use ofd_units::{FlightLevel, Qnh};
//!
//! # fn main() -> Result<(), ofd_units::UnitsError> {
//! let amsl = FlightLevel::new(65).to_amsl(Qnh::STANDARD);
//! assert!((amsl.as_ft() - 6500.0).abs() < 1e-9);
//! # Ok(())
//! # }
//! ```

mod altitude;
mod course;
mod distance;
mod error;
mod mass;
mod speed;

pub use altitude::{AltitudeAmsl, FlightLevel, HeightAgl, Qnh};
pub use course::{MagneticCourse, MagneticVariation, TrueCourse};
pub use distance::Distance;
pub use error::UnitsError;
pub use mass::Mass;
pub use speed::Speed;

/// Meter je Fuß (international, exakt).
pub const METERS_PER_FOOT: f64 = 0.3048;
/// Meter je Seemeile (exakt).
pub const METERS_PER_NAUTICAL_MILE: f64 = 1852.0;
/// Meter je Kilometer.
pub const METERS_PER_KILOMETER: f64 = 1000.0;
/// Meter je Millimeter.
pub const METERS_PER_MILLIMETER: f64 = 0.001;
/// Meter je Zoll (international, exakt).
pub const METERS_PER_INCH: f64 = 0.0254;
/// Kilogramm je Pfund (international, exakt).
pub const KILOGRAMS_PER_POUND: f64 = 0.453_592_37;
/// Sekunden je Minute.
pub const SECONDS_PER_MINUTE: f64 = 60.0;
/// Sekunden je Stunde.
pub const SECONDS_PER_HOUR: f64 = 3600.0;

/// Prüft, dass ein Rohwert endlich ist.
pub(crate) fn finite(quantity: &'static str, value: f64) -> Result<f64, UnitsError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(UnitsError::NonFinite { quantity })
    }
}

/// Hält das Ergebnis einer Rechnung mit endlichen Werten endlich.
///
/// Summen endlicher `f64` können nur durch Überlauf unendlich werden. Das ist
/// bei physikalisch sinnvollen Werten ausgeschlossen; die Begrenzung sorgt
/// dafür, dass die Zusage „jeder Wert ist endlich“ auch dann gilt.
pub(crate) fn keep_finite(value: f64) -> f64 {
    if value.is_nan() {
        0.0
    } else {
        value.clamp(-f64::MAX, f64::MAX)
    }
}
