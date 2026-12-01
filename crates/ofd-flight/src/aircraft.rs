//! Das Flugzeugprofil. Stufe 1 (ACFT-001): Name, Kennzeichen, Art,
//! Reisegeschwindigkeit, Verbrauch, ausfliegbarer Tankinhalt, Reserve und
//! die Einheit der Geschwindigkeit. Stufe 2 (ACFT-006): Steig- und Sinkflug,
//! Kraftstoff fürs Rollen, die Mindestgeschwindigkeit und das Beladeblatt
//! für Masse und Schwerpunkt.
//!
//! Jeder Pilot legt sein Flugzeug selbst an; mitgelieferte Zahlen für
//! bestimmte Muster gibt es nicht. Deshalb ist außer dem Namen jede Angabe
//! freiwillig: Was fehlt, fehlt, und der Kern rechnet dann das nicht, wofür
//! er es bräuchte. Ohne Reisegeschwindigkeit gibt es kein Navlog, ohne
//! Verbrauch keinen Kraftstoff, ohne Tankinhalt keine Vorgabe „voll“, ohne
//! Steigrate keinen Steigflug im Navlog, ohne Beladeblatt keine Masse und
//! keinen Schwerpunkt. Erfunden wird nichts.
//!
//! Die Zahlen der Stufe 2 stehen im Flughandbuch und im Wägebericht des
//! einzelnen Flugzeugs. Der Kern prüft nur, ob sie brauchbar sind, nicht ob
//! sie stimmen.

use std::fmt;
use std::time::Duration;

use ofd_units::{Speed, UnitsError};

use crate::fuel::{FuelFlow, FuelVolume};
use crate::massbalance::{LoadSheet, LoadSheetError};
use crate::navlog::{Performance, PhasePerformance};

/// Längster Name eines Flugzeugs in Zeichen.
pub const MAX_NAME_CHARS: usize = 60;

/// Längstes Kennzeichen in Zeichen.
pub const MAX_REGISTRATION_CHARS: usize = 12;

/// Bereich, in dem eine Reisegeschwindigkeit als brauchbar gilt, in Knoten.
pub const CRUISE_SPEED_KT: std::ops::RangeInclusive<f64> = 20.0..=500.0;

/// Bereich, in dem ein Verbrauch als brauchbar gilt, in Litern je Stunde.
pub const FUEL_FLOW_LPH: std::ops::RangeInclusive<f64> = 0.1..=2000.0;

/// Größter Tankinhalt, der als brauchbar gilt, in Litern.
pub const MAX_USABLE_FUEL_L: f64 = 20_000.0;

/// Längste Reserve, die als brauchbar gilt.
pub const MAX_RESERVE: Duration = Duration::from_secs(10 * 3600);

/// Reserve, die ein neues Profil vorschlägt: 30 Minuten.
pub const DEFAULT_RESERVE: Duration = Duration::from_secs(30 * 60);

/// Bereich, in dem eine Steig- oder Sinkrate als brauchbar gilt, in Fuß je
/// Minute.
pub const VERTICAL_RATE_FT_PER_MIN: std::ops::RangeInclusive<f64> = 50.0..=6000.0;

/// Größte Menge, die als Kraftstoff fürs Rollen brauchbar ist, in Litern.
pub const MAX_TAXI_FUEL_L: f64 = 200.0;

/// Bereich, in dem eine Mindestgeschwindigkeit als brauchbar gilt, in
/// Knoten.
pub const STALL_SPEED_KT: std::ops::RangeInclusive<f64> = 15.0..=150.0;

/// Steig- oder Sinkflug im Flugzeugprofil.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalPerformance {
    /// Steig- oder Sinkrate, immer positiv.
    pub rate: Speed,
    /// Wahre Eigengeschwindigkeit (TAS) in dieser Phase. Ohne sie gilt die
    /// Reisegeschwindigkeit.
    pub true_airspeed: Option<Speed>,
    /// Verbrauch in dieser Phase. Ohne ihn gilt der des Reiseflugs.
    pub fuel_flow: Option<FuelFlow>,
}

/// Art des Flugzeugs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AircraftKind {
    /// Motorflugzeug.
    Aeroplane,
    /// Ultraleichtflugzeug.
    Microlight,
    /// Motorsegler.
    MotorGlider,
}

impl AircraftKind {
    /// Alle Arten in der Reihenfolge der Auswahl.
    pub const ALL: [Self; 3] = [Self::Aeroplane, Self::Microlight, Self::MotorGlider];

    /// Feste Kennung, für den gesicherten Stand und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Aeroplane => "aeroplane",
            Self::Microlight => "microlight",
            Self::MotorGlider => "motor-glider",
        }
    }

    /// Die Art zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

impl fmt::Display for AircraftKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Aeroplane => "Motorflugzeug",
            Self::Microlight => "UL",
            Self::MotorGlider => "Motorsegler",
        })
    }
}

/// Die Einheit, in der ein Flugzeug Geschwindigkeiten nennt, wie auf seinem
/// Fahrtmesser (ACFT-005). Gerechnet wird immer mit [`Speed`]; die Einheit
/// bestimmt nur, was die Anzeige schreibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SpeedUnit {
    /// Knoten.
    #[default]
    Knots,
    /// Kilometer je Stunde.
    KilometersPerHour,
}

impl SpeedUnit {
    /// Beide Einheiten in der Reihenfolge der Auswahl.
    pub const ALL: [Self; 2] = [Self::Knots, Self::KilometersPerHour];

    /// Feste Kennung, für den gesicherten Stand und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Knots => "kt",
            Self::KilometersPerHour => "kmh",
        }
    }

    /// Die Einheit zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|unit| unit.code() == code)
    }

    /// Das Kürzel, wie es hinter einer Zahl steht.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Knots => "kt",
            Self::KilometersPerHour => "km/h",
        }
    }

    /// Der Zahlenwert von `speed` in dieser Einheit. Umgerechnet wird über
    /// `ofd-units`.
    #[must_use]
    pub fn value(self, speed: Speed) -> f64 {
        match self {
            Self::Knots => speed.as_kt(),
            Self::KilometersPerHour => speed.as_kmh(),
        }
    }

    /// Die Geschwindigkeit zu einem Zahlenwert in dieser Einheit.
    pub fn speed(self, value: f64) -> Result<Speed, UnitsError> {
        match self {
            Self::Knots => Speed::from_kt(value),
            Self::KilometersPerHour => Speed::from_kmh(value),
        }
    }

    /// `speed` als Text mit Einheit, auf ganze Zahlen gerundet, z.B.
    /// `185 km/h`.
    #[must_use]
    pub fn text(self, speed: Speed) -> String {
        format!("{:.0} {}", self.value(speed), self.label())
    }
}

/// Warum ein Profil nicht angenommen wird.
#[derive(Debug, Clone, PartialEq)]
pub enum AircraftError {
    /// Der Name fehlt.
    NameMissing,
    /// Der Name ist länger als [`MAX_NAME_CHARS`].
    NameTooLong,
    /// Das Kennzeichen ist länger als [`MAX_REGISTRATION_CHARS`].
    RegistrationTooLong,
    /// Die Reisegeschwindigkeit liegt außerhalb von [`CRUISE_SPEED_KT`].
    CruiseSpeed,
    /// Der Verbrauch liegt außerhalb von [`FUEL_FLOW_LPH`].
    FuelFlow,
    /// Der Tankinhalt ist null oder größer als [`MAX_USABLE_FUEL_L`].
    UsableFuel,
    /// Die Reserve ist länger als [`MAX_RESERVE`].
    Reserve,
    /// Die Steigrate liegt außerhalb von [`VERTICAL_RATE_FT_PER_MIN`].
    ClimbRate,
    /// Die Sinkrate liegt außerhalb von [`VERTICAL_RATE_FT_PER_MIN`].
    DescentRate,
    /// Die Geschwindigkeit im Steig- oder Sinkflug liegt außerhalb von
    /// [`CRUISE_SPEED_KT`].
    VerticalSpeed,
    /// Der Kraftstoff fürs Rollen ist größer als [`MAX_TAXI_FUEL_L`].
    TaxiFuel,
    /// Die Mindestgeschwindigkeit liegt außerhalb von [`STALL_SPEED_KT`]
    /// oder nicht unter der Reisegeschwindigkeit.
    StallSpeed,
    /// Das Beladeblatt ist unbrauchbar.
    LoadSheet(LoadSheetError),
}

impl fmt::Display for AircraftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameMissing => write!(f, "das Flugzeug braucht einen Namen"),
            Self::NameTooLong => write!(
                f,
                "der Name des Flugzeugs darf höchstens {MAX_NAME_CHARS} Zeichen haben"
            ),
            Self::RegistrationTooLong => write!(
                f,
                "das Kennzeichen darf höchstens {MAX_REGISTRATION_CHARS} Zeichen haben"
            ),
            Self::CruiseSpeed => write!(
                f,
                "die Reisegeschwindigkeit muss zwischen {:.0} und {:.0} kt liegen \
                 ({:.0} bis {:.0} km/h)",
                CRUISE_SPEED_KT.start(),
                CRUISE_SPEED_KT.end(),
                Speed::from_kt(*CRUISE_SPEED_KT.start()).map_or(0.0, Speed::as_kmh),
                Speed::from_kt(*CRUISE_SPEED_KT.end()).map_or(0.0, Speed::as_kmh),
            ),
            Self::FuelFlow => write!(
                f,
                "der Verbrauch muss zwischen {} und {:.0} l/h liegen",
                FUEL_FLOW_LPH.start(),
                FUEL_FLOW_LPH.end()
            ),
            Self::UsableFuel => write!(
                f,
                "der ausfliegbare Tankinhalt muss größer als null und höchstens \
                 {MAX_USABLE_FUEL_L:.0} l sein"
            ),
            Self::Reserve => write!(
                f,
                "die Reserve darf höchstens {} Stunden betragen",
                MAX_RESERVE.as_secs() / 3600
            ),
            Self::ClimbRate => write!(
                f,
                "die Steigrate muss zwischen {:.0} und {:.0} ft/min liegen",
                VERTICAL_RATE_FT_PER_MIN.start(),
                VERTICAL_RATE_FT_PER_MIN.end()
            ),
            Self::DescentRate => write!(
                f,
                "die Sinkrate muss zwischen {:.0} und {:.0} ft/min liegen",
                VERTICAL_RATE_FT_PER_MIN.start(),
                VERTICAL_RATE_FT_PER_MIN.end()
            ),
            Self::VerticalSpeed => write!(
                f,
                "die Geschwindigkeit im Steig- und Sinkflug muss zwischen {:.0} und {:.0} kt \
                 liegen",
                CRUISE_SPEED_KT.start(),
                CRUISE_SPEED_KT.end()
            ),
            Self::TaxiFuel => write!(
                f,
                "der Kraftstoff fürs Rollen darf höchstens {MAX_TAXI_FUEL_L:.0} l betragen"
            ),
            Self::StallSpeed => write!(
                f,
                "die Mindestgeschwindigkeit muss zwischen {:.0} und {:.0} kt und unter der \
                 Reisegeschwindigkeit liegen",
                STALL_SPEED_KT.start(),
                STALL_SPEED_KT.end()
            ),
            Self::LoadSheet(err) => write!(f, "Beladeblatt: {err}"),
        }
    }
}

impl std::error::Error for AircraftError {}

impl From<LoadSheetError> for AircraftError {
    fn from(err: LoadSheetError) -> Self {
        Self::LoadSheet(err)
    }
}

/// Ein Flugzeug, wie der Pilot es angelegt hat.
#[derive(Debug, Clone, PartialEq)]
pub struct AircraftProfile {
    /// Name, unter dem der Pilot das Flugzeug auswählt, z.B. „DA 40 vom
    /// Verein“.
    pub name: String,
    /// Kennzeichen, z.B. `D-EABC`.
    pub registration: Option<String>,
    /// Art des Flugzeugs.
    pub kind: Option<AircraftKind>,
    /// Wahre Eigengeschwindigkeit (TAS) im Reiseflug. Ohne sie gibt es kein
    /// Navlog.
    pub cruise_speed: Option<Speed>,
    /// Verbrauch im Reiseflug. Ohne ihn gibt es keinen Kraftstoff.
    pub fuel_flow: Option<FuelFlow>,
    /// Ausfliegbarer Tankinhalt. Ohne ihn gibt es keine Vorgabe „voll“.
    pub usable_fuel: Option<FuelVolume>,
    /// Flugzeit, für die über die Route hinaus Kraftstoff an Bord sein soll.
    /// Eine Vorgabe; der Flug kann eine andere setzen.
    pub reserve: Duration,
    /// Einheit der Geschwindigkeit, wie auf dem Fahrtmesser.
    pub speed_unit: SpeedUnit,
    /// Der Steigflug. Ohne ihn rechnet das Navlog vom Start an mit der
    /// Reisegeschwindigkeit.
    pub climb: Option<VerticalPerformance>,
    /// Der Sinkflug. Ohne ihn rechnet das Navlog bis zum Ziel mit der
    /// Reisegeschwindigkeit.
    pub descent: Option<VerticalPerformance>,
    /// Kraftstoff für Anlassen, Rollen und Abbremsen.
    pub taxi_fuel: Option<FuelVolume>,
    /// Mindestgeschwindigkeit in Landestellung (VS0). Mit ihr erkennt die
    /// App Abheben und Aufsetzen auch bei langsamen Flugzeugen (PHASE-011).
    pub stall_speed: Option<Speed>,
    /// Das Beladeblatt für Masse und Schwerpunkt.
    pub load_sheet: Option<LoadSheet>,
}

impl AircraftProfile {
    /// Ein Profil, das nur einen Namen hat. Die Reserve steht auf
    /// [`DEFAULT_RESERVE`], die Einheit auf Knoten.
    #[must_use]
    pub fn named(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            registration: None,
            kind: None,
            cruise_speed: None,
            fuel_flow: None,
            usable_fuel: None,
            reserve: DEFAULT_RESERVE,
            speed_unit: SpeedUnit::Knots,
            climb: None,
            descent: None,
            taxi_fuel: None,
            stall_speed: None,
            load_sheet: None,
        }
    }

    /// Prüft das Profil und räumt es auf: Leerraum um Name und Kennzeichen
    /// fällt weg, ein leeres Kennzeichen gilt als keines. Unbrauchbare Werte
    /// werden mit Grund abgelehnt (ACFT-001).
    pub fn checked(mut self) -> Result<Self, AircraftError> {
        self.name = self.name.trim().to_owned();
        if self.name.is_empty() {
            return Err(AircraftError::NameMissing);
        }
        if self.name.chars().count() > MAX_NAME_CHARS {
            return Err(AircraftError::NameTooLong);
        }
        self.registration = self
            .registration
            .map(|registration| registration.trim().to_owned())
            .filter(|registration| !registration.is_empty());
        if self
            .registration
            .as_ref()
            .is_some_and(|registration| registration.chars().count() > MAX_REGISTRATION_CHARS)
        {
            return Err(AircraftError::RegistrationTooLong);
        }
        if self
            .cruise_speed
            .is_some_and(|speed| !CRUISE_SPEED_KT.contains(&speed.as_kt()))
        {
            return Err(AircraftError::CruiseSpeed);
        }
        if self
            .fuel_flow
            .is_some_and(|flow| !FUEL_FLOW_LPH.contains(&flow.as_liters_per_hour()))
        {
            return Err(AircraftError::FuelFlow);
        }
        if self
            .usable_fuel
            .is_some_and(|fuel| fuel.as_liters() <= 0.0 || fuel.as_liters() > MAX_USABLE_FUEL_L)
        {
            return Err(AircraftError::UsableFuel);
        }
        if self.reserve > MAX_RESERVE {
            return Err(AircraftError::Reserve);
        }
        for (phase, rate_error) in [
            (self.climb, AircraftError::ClimbRate),
            (self.descent, AircraftError::DescentRate),
        ] {
            let Some(phase) = phase else {
                continue;
            };
            if !VERTICAL_RATE_FT_PER_MIN.contains(&phase.rate.as_ft_per_min()) {
                return Err(rate_error);
            }
            if phase
                .true_airspeed
                .is_some_and(|speed| !CRUISE_SPEED_KT.contains(&speed.as_kt()))
            {
                return Err(AircraftError::VerticalSpeed);
            }
            if phase
                .fuel_flow
                .is_some_and(|flow| !FUEL_FLOW_LPH.contains(&flow.as_liters_per_hour()))
            {
                return Err(AircraftError::FuelFlow);
            }
        }
        if self
            .taxi_fuel
            .is_some_and(|fuel| fuel.as_liters() > MAX_TAXI_FUEL_L)
        {
            return Err(AircraftError::TaxiFuel);
        }
        if self.stall_speed.is_some_and(|stall| {
            !STALL_SPEED_KT.contains(&stall.as_kt())
                || self
                    .cruise_speed
                    .is_some_and(|cruise| stall.as_kt() >= cruise.as_kt())
        }) {
            return Err(AircraftError::StallSpeed);
        }
        self.load_sheet = self.load_sheet.map(LoadSheet::checked).transpose()?;
        Ok(self)
    }

    /// Womit das Navlog für dieses Flugzeug rechnet. `reserve` ist die
    /// Reserve des Flugs, wenn er eine eigene setzt; sonst gilt die Vorgabe
    /// des Profils. `None` ohne Reisegeschwindigkeit: Dann gibt es kein
    /// Navlog. Nennt Steig- oder Sinkflug keine eigene Geschwindigkeit,
    /// gilt die Reisegeschwindigkeit.
    #[must_use]
    pub fn performance(&self, reserve: Option<Duration>) -> Option<Performance> {
        let cruise = self.cruise_speed?;
        let phase = |phase: Option<VerticalPerformance>| {
            phase.map(|phase| PhasePerformance {
                rate: phase.rate,
                true_airspeed: phase.true_airspeed.unwrap_or(cruise),
                fuel_flow: phase.fuel_flow,
            })
        };
        Some(Performance {
            climb: phase(self.climb),
            descent: phase(self.descent),
            taxi_fuel: self.taxi_fuel,
            ..Performance::cruise(cruise, self.fuel_flow, reserve.unwrap_or(self.reserve))
        })
    }

    /// Name mit Kennzeichen, wie er in einer Liste steht, z.B.
    /// `DA 40 (D-EABC)`.
    #[must_use]
    pub fn title(&self) -> String {
        match &self.registration {
            Some(registration) => format!("{} ({registration})", self.name),
            None => self.name.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_units::Speed;

    use super::{
        AircraftError, AircraftKind, AircraftProfile, DEFAULT_RESERVE, SpeedUnit,
        VerticalPerformance,
    };
    use crate::fuel::{FuelFlow, FuelVolume};
    use crate::massbalance::{LoadSheet, LoadSheetError};
    use ofd_units::{Distance, Mass};

    fn complete() -> AircraftProfile {
        AircraftProfile {
            name: "  Testflugzeug ".to_owned(),
            registration: Some(" D-ETST ".to_owned()),
            kind: Some(AircraftKind::Aeroplane),
            cruise_speed: Some(Speed::from_kt(110.0).unwrap()),
            fuel_flow: Some(FuelFlow::from_liters_per_hour(28.0).unwrap()),
            usable_fuel: Some(FuelVolume::from_liters(150.0).unwrap()),
            reserve: Duration::from_secs(45 * 60),
            speed_unit: SpeedUnit::Knots,
            ..AircraftProfile::named("")
        }
    }

    fn climbing(rate: f64, speed: Option<f64>, flow: Option<f64>) -> VerticalPerformance {
        VerticalPerformance {
            rate: Speed::from_ft_per_min(rate).unwrap(),
            true_airspeed: speed.map(|kt| Speed::from_kt(kt).unwrap()),
            fuel_flow: flow.map(|lph| FuelFlow::from_liters_per_hour(lph).unwrap()),
        }
    }

    /// ACFT-006: Die Angaben der Stufe 2 werden angenommen und gehen ins
    /// Navlog ein; was fehlt, übernimmt den Wert des Reiseflugs oder fehlt.
    #[test]
    fn acft_006_stage_two_is_checked_and_feeds_the_navlog() {
        let sheet = LoadSheet::new(
            Mass::from_kg(750.0).unwrap(),
            Distance::from_m(2.44).unwrap(),
            Mass::from_kg(1150.0).unwrap(),
        );
        let profile = AircraftProfile {
            climb: Some(climbing(650.0, Some(75.0), Some(38.0))),
            descent: Some(climbing(500.0, None, None)),
            taxi_fuel: Some(FuelVolume::from_liters(4.0).unwrap()),
            stall_speed: Some(Speed::from_kt(49.0).unwrap()),
            load_sheet: Some(sheet.clone()),
            ..complete()
        }
        .checked()
        .unwrap();
        assert_eq!(profile.load_sheet, Some(sheet));
        let performance = profile.performance(None).unwrap();
        let climb = performance.climb.unwrap();
        assert!((climb.rate.as_ft_per_min() - 650.0).abs() < 1e-9);
        assert!((climb.true_airspeed.as_kt() - 75.0).abs() < 1e-9);
        assert!((climb.fuel_flow.unwrap().as_liters_per_hour() - 38.0).abs() < 1e-9);
        // Der Sinkflug nennt nur die Rate: Geschwindigkeit wie im Reiseflug,
        // und für den Verbrauch nimmt das Navlog den des Reiseflugs.
        let descent = performance.descent.unwrap();
        assert!((descent.true_airspeed.as_kt() - 110.0).abs() < 1e-9);
        assert_eq!(descent.fuel_flow, None);
        assert_eq!(performance.taxi_fuel, profile.taxi_fuel);
        // Ohne Angaben bleibt es beim Reiseflug.
        let plain = complete().checked().unwrap().performance(None).unwrap();
        assert_eq!(
            (plain.climb, plain.descent, plain.taxi_fuel),
            (None, None, None)
        );

        let cases: Vec<(AircraftProfile, AircraftError, &str)> = vec![
            (
                AircraftProfile {
                    climb: Some(climbing(20.0, None, None)),
                    ..complete()
                },
                AircraftError::ClimbRate,
                "Steigrate",
            ),
            (
                AircraftProfile {
                    descent: Some(climbing(7000.0, None, None)),
                    ..complete()
                },
                AircraftError::DescentRate,
                "Sinkrate",
            ),
            (
                AircraftProfile {
                    climb: Some(climbing(600.0, Some(10.0), None)),
                    ..complete()
                },
                AircraftError::VerticalSpeed,
                "Steig- und Sinkflug",
            ),
            (
                AircraftProfile {
                    climb: Some(climbing(600.0, None, Some(3000.0))),
                    ..complete()
                },
                AircraftError::FuelFlow,
                "Verbrauch",
            ),
            (
                AircraftProfile {
                    taxi_fuel: Some(FuelVolume::from_liters(250.0).unwrap()),
                    ..complete()
                },
                AircraftError::TaxiFuel,
                "Rollen",
            ),
            (
                AircraftProfile {
                    stall_speed: Some(Speed::from_kt(10.0).unwrap()),
                    ..complete()
                },
                AircraftError::StallSpeed,
                "Mindestgeschwindigkeit",
            ),
            (
                // Nicht unter der Reisegeschwindigkeit von 110 kt.
                AircraftProfile {
                    stall_speed: Some(Speed::from_kt(120.0).unwrap()),
                    ..complete()
                },
                AircraftError::StallSpeed,
                "unter der Reisegeschwindigkeit",
            ),
            (
                AircraftProfile {
                    load_sheet: Some(LoadSheet::new(
                        Mass::ZERO,
                        Distance::ZERO,
                        Mass::from_kg(600.0).unwrap(),
                    )),
                    ..complete()
                },
                AircraftError::LoadSheet(LoadSheetError::EmptyMass),
                "Beladeblatt: die Leermasse",
            ),
        ];
        for (profile, expected, reason) in cases {
            let err = profile.checked().unwrap_err();
            assert_eq!(err, expected);
            assert!(err.to_string().contains(reason), "{err}");
        }
    }

    /// ACFT-001: Ein vollständiges Profil wird angenommen und aufgeräumt;
    /// eines nur mit Namen auch, und dann fehlt eben der Rest.
    #[test]
    fn acft_001_profile_is_checked_and_tidied() {
        let profile = complete().checked().unwrap();
        assert_eq!(profile.name, "Testflugzeug");
        assert_eq!(profile.registration.as_deref(), Some("D-ETST"));
        assert_eq!(profile.title(), "Testflugzeug (D-ETST)");
        let performance = profile.performance(None).unwrap();
        assert!((performance.true_airspeed.as_kt() - 110.0).abs() < 1e-9);
        assert_eq!(performance.fuel_flow, profile.fuel_flow);
        assert_eq!(performance.reserve, Duration::from_secs(45 * 60));
        // Der Flug kann eine eigene Reserve setzen.
        let own = profile
            .performance(Some(Duration::from_secs(3600)))
            .unwrap();
        assert_eq!(own.reserve, Duration::from_secs(3600));

        let bare = AircraftProfile::named("Nur ein Name").checked().unwrap();
        assert_eq!(bare.reserve, DEFAULT_RESERVE);
        assert_eq!(bare.title(), "Nur ein Name");
        // Ohne Reisegeschwindigkeit kein Navlog, und nichts Erfundenes.
        assert_eq!(bare.performance(None), None);
        assert_eq!(
            (bare.kind, bare.fuel_flow, bare.usable_fuel),
            (None, None, None)
        );

        let blank_registration = AircraftProfile {
            registration: Some("   ".to_owned()),
            ..complete()
        }
        .checked()
        .unwrap();
        assert_eq!(blank_registration.registration, None);
    }

    /// ACFT-001: Unbrauchbare Werte werden mit Grund abgelehnt.
    #[test]
    fn acft_001_unusable_values_are_rejected_with_a_reason() {
        let cases: Vec<(AircraftProfile, AircraftError, &str)> = vec![
            (
                AircraftProfile {
                    name: "   ".to_owned(),
                    ..complete()
                },
                AircraftError::NameMissing,
                "Namen",
            ),
            (
                AircraftProfile {
                    name: "x".repeat(61),
                    ..complete()
                },
                AircraftError::NameTooLong,
                "60 Zeichen",
            ),
            (
                AircraftProfile {
                    registration: Some("D-EABCDEFGHIJK".to_owned()),
                    ..complete()
                },
                AircraftError::RegistrationTooLong,
                "Kennzeichen",
            ),
            (
                AircraftProfile {
                    cruise_speed: Some(Speed::from_kt(19.0).unwrap()),
                    ..complete()
                },
                AircraftError::CruiseSpeed,
                "20 und 500 kt",
            ),
            (
                AircraftProfile {
                    cruise_speed: Some(Speed::from_kt(501.0).unwrap()),
                    ..complete()
                },
                AircraftError::CruiseSpeed,
                "Reisegeschwindigkeit",
            ),
            (
                AircraftProfile {
                    fuel_flow: Some(FuelFlow::from_liters_per_hour(2500.0).unwrap()),
                    ..complete()
                },
                AircraftError::FuelFlow,
                "Verbrauch",
            ),
            (
                AircraftProfile {
                    usable_fuel: Some(FuelVolume::ZERO),
                    ..complete()
                },
                AircraftError::UsableFuel,
                "Tankinhalt",
            ),
            (
                AircraftProfile {
                    usable_fuel: Some(FuelVolume::from_liters(20_001.0).unwrap()),
                    ..complete()
                },
                AircraftError::UsableFuel,
                "Tankinhalt",
            ),
            (
                AircraftProfile {
                    reserve: Duration::from_secs(11 * 3600),
                    ..complete()
                },
                AircraftError::Reserve,
                "Reserve",
            ),
        ];
        for (profile, expected, reason) in cases {
            let err = profile.checked().unwrap_err();
            assert_eq!(err, expected);
            assert!(err.to_string().contains(reason), "{err}");
        }
    }

    /// ACFT-005: Die Einheit bestimmt nur die Zahl in der Anzeige; die
    /// Geschwindigkeit bleibt dieselbe, und umgerechnet wird über
    /// `ofd-units`.
    #[test]
    fn acft_005_speed_unit_only_changes_the_number_shown() {
        let speed = Speed::from_kt(100.0).unwrap();
        assert!((SpeedUnit::Knots.value(speed) - 100.0).abs() < 1e-9);
        assert!((SpeedUnit::KilometersPerHour.value(speed) - 185.2).abs() < 1e-9);
        assert_eq!(SpeedUnit::Knots.text(speed), "100 kt");
        assert_eq!(SpeedUnit::KilometersPerHour.text(speed), "185 km/h");
        // Hin und zurück kommt dieselbe Geschwindigkeit heraus.
        for unit in SpeedUnit::ALL {
            let back = unit.speed(unit.value(speed)).unwrap();
            assert!((back.as_mps() - speed.as_mps()).abs() < 1e-9);
            assert_eq!(SpeedUnit::from_code(unit.code()), Some(unit));
        }
        assert_eq!(
            SpeedUnit::KilometersPerHour.speed(200.0).unwrap(),
            Speed::from_kmh(200.0).unwrap()
        );
        assert_eq!(SpeedUnit::from_code("mph"), None);
        assert_eq!(SpeedUnit::default(), SpeedUnit::Knots);
        for kind in AircraftKind::ALL {
            assert_eq!(AircraftKind::from_code(kind.code()), Some(kind));
        }
        assert_eq!(AircraftKind::Microlight.to_string(), "UL");
        assert_eq!(AircraftKind::from_code("jet"), None);
    }
}
