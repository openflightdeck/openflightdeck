//! Schwellen der Warnungen.

use std::fmt;
use std::time::Duration;

use ofd_units::Distance;

/// Wann welche Stufe erreicht ist und wie viel senkrechter Abstand als
/// „knapp“ gilt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AlertSettings {
    notice: Duration,
    caution: Duration,
    warning: Duration,
    /// In Fuß; immer endlich und zwischen 0 und [`Self::MAX_MARGIN_FT`].
    vertical_margin_ft: f64,
}

/// Warum Schwellen abgelehnt werden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SettingsError {
    /// Die Schwellen sind nicht geordnet: Warnung höchstens so früh wie
    /// Vorsicht, Vorsicht höchstens so früh wie Hinweis.
    NotOrdered,
    /// Eine Schwelle liegt außerhalb des zulässigen Bereichs.
    ThresholdOutOfRange,
    /// Der senkrechte Abstand liegt außerhalb des zulässigen Bereichs.
    MarginOutOfRange,
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOrdered => write!(
                f,
                "die Schwellen müssen geordnet sein: Warnung, dann Vorsicht, dann Hinweis"
            ),
            Self::ThresholdOutOfRange => write!(
                f,
                "eine Schwelle muss zwischen {} Sekunden und {} Minuten liegen",
                AlertSettings::MIN_THRESHOLD.as_secs(),
                AlertSettings::MAX_THRESHOLD.as_secs() / 60
            ),
            Self::MarginOutOfRange => write!(
                f,
                "der senkrechte Abstand muss zwischen 0 und {:.0} ft liegen",
                AlertSettings::MAX_MARGIN_FT
            ),
        }
    }
}

impl std::error::Error for SettingsError {}

impl AlertSettings {
    /// Kürzeste zulässige Schwelle. Darunter bliebe keine Zeit zu handeln.
    pub const MIN_THRESHOLD: Duration = Duration::from_secs(15);
    /// Längste zulässige Schwelle.
    pub const MAX_THRESHOLD: Duration = Duration::from_secs(600);
    /// Größter zulässiger senkrechter Abstand in Fuß.
    pub const MAX_MARGIN_FT: f64 = 1000.0;

    /// Die Vorgabe: Hinweis drei Minuten, Vorsicht zwei Minuten, Warnung
    /// eine Minute vor dem Eintritt; als knapp gelten 200 ft über oder unter
    /// einer Grenze.
    pub const DEFAULT: Self = Self {
        notice: Duration::from_secs(180),
        caution: Duration::from_secs(120),
        warning: Duration::from_secs(60),
        vertical_margin_ft: 200.0,
    };

    /// Schwellen aus der Zeit vor dem Eintritt je Stufe und dem senkrechten
    /// Abstand, der noch als knapp gilt.
    pub fn new(
        notice: Duration,
        caution: Duration,
        warning: Duration,
        vertical_margin: Distance,
    ) -> Result<Self, SettingsError> {
        let range = Self::MIN_THRESHOLD..=Self::MAX_THRESHOLD;
        if ![notice, caution, warning]
            .iter()
            .all(|threshold| range.contains(threshold))
        {
            return Err(SettingsError::ThresholdOutOfRange);
        }
        if warning > caution || caution > notice {
            return Err(SettingsError::NotOrdered);
        }
        let vertical_margin_ft = vertical_margin.as_ft();
        if !(0.0..=Self::MAX_MARGIN_FT + 1e-6).contains(&vertical_margin_ft) {
            return Err(SettingsError::MarginOutOfRange);
        }
        Ok(Self {
            notice,
            caution,
            warning,
            vertical_margin_ft,
        })
    }

    /// Zeit vor dem Eintritt, ab der ein Hinweis erscheint. So weit reicht
    /// die Vorausschau.
    #[must_use]
    pub fn notice(&self) -> Duration {
        self.notice
    }

    /// Zeit vor dem Eintritt, ab der Vorsicht gilt.
    #[must_use]
    pub fn caution(&self) -> Duration {
        self.caution
    }

    /// Zeit vor dem Eintritt, ab der gewarnt wird.
    #[must_use]
    pub fn warning(&self) -> Duration {
        self.warning
    }

    /// Senkrechter Abstand zu einer Grenze, der noch als knapp gilt.
    #[must_use]
    pub fn vertical_margin(&self) -> Distance {
        // Der Wert ist nach Konstruktion endlich.
        Distance::from_ft(self.vertical_margin_ft).unwrap_or(Distance::ZERO)
    }
}

impl Default for AlertSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_units::Distance;

    use super::{AlertSettings, SettingsError};

    fn secs(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    fn ft(value: f64) -> Distance {
        Distance::from_ft(value).unwrap()
    }

    /// ALR-002: Die Schwellen lassen sich einstellen, aber nur geordnet und
    /// in einem Bereich, in dem eine Warnung noch etwas nützt.
    #[test]
    fn alr_002_thresholds_are_configurable_within_limits() {
        let default = AlertSettings::default();
        assert_eq!(default.notice(), secs(180));
        assert_eq!(default.caution(), secs(120));
        assert_eq!(default.warning(), secs(60));
        assert!((default.vertical_margin().as_ft() - 200.0).abs() < 1e-9);

        let custom = AlertSettings::new(secs(300), secs(90), secs(30), ft(500.0)).unwrap();
        assert_eq!(custom.notice(), secs(300));
        assert_eq!(custom.caution(), secs(90));
        assert_eq!(custom.warning(), secs(30));
        assert!((custom.vertical_margin().as_ft() - 500.0).abs() < 1e-9);
        // Gleiche Schwellen sind erlaubt: Dann entfällt eine Stufe.
        assert!(AlertSettings::new(secs(60), secs(60), secs(60), ft(0.0)).is_ok());

        assert_eq!(
            AlertSettings::new(secs(60), secs(120), secs(30), ft(200.0)),
            Err(SettingsError::NotOrdered)
        );
        assert_eq!(
            AlertSettings::new(secs(180), secs(60), secs(90), ft(200.0)),
            Err(SettingsError::NotOrdered)
        );
        assert_eq!(
            AlertSettings::new(secs(180), secs(120), secs(5), ft(200.0)),
            Err(SettingsError::ThresholdOutOfRange)
        );
        assert_eq!(
            AlertSettings::new(secs(3600), secs(120), secs(60), ft(200.0)),
            Err(SettingsError::ThresholdOutOfRange)
        );
        assert_eq!(
            AlertSettings::new(secs(180), secs(120), secs(60), ft(-1.0)),
            Err(SettingsError::MarginOutOfRange)
        );
        assert_eq!(
            AlertSettings::new(secs(180), secs(120), secs(60), ft(1500.0)),
            Err(SettingsError::MarginOutOfRange)
        );
    }
}
