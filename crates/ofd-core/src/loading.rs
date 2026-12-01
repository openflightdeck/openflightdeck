//! Masse und Schwerpunkt des offenen Flugs (WB-002, WB-003).
//!
//! Das Beladeblatt kommt aus dem Flugzeug, die Beladung aus dem Flug, der
//! Kraftstoff aus der Angabe des Piloten und dem Navlog. Gerechnet wird in
//! `ofd-flight`; hier steht, wann sich nichts rechnen lässt und was der
//! Pilot zum Ergebnis wissen muss.
//!
//! Wie beim Kraftstoff gilt: Was fehlt, fehlt. Ohne Beladeblatt, ohne
//! Angabe zur Beladung oder ohne Kraftstoffmenge gibt es kein Urteil, und
//! der Grund steht da. Ein Ergebnis mit angenommenem vollem Tank oder ohne
//! Hüllkurve ist nie einfach „in Ordnung“.

use std::fmt;

use ofd_flight::{
    FuelLoad, FuelVolume, LoadIssue, LoadMoment, LoadPoint, LoadSheet, MassBalance, mass_balance,
};

use crate::flights::{FlightExtras, StoredAircraft};

/// Warum Masse und Schwerpunkt nicht beurteilt sind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadingGap {
    /// Es ist kein Flugzeug gewählt.
    NoAircraft,
    /// Das Flugzeug hat kein Beladeblatt.
    NoLoadSheet,
    /// Der Pilot hat für diesen Flug keine Beladung angegeben.
    NoLoading,
    /// Das Beladeblatt nennt für den Kraftstoff keinen Hebelarm.
    NoFuelArm,
    /// Der Kraftstoff an Bord ist nicht angegeben, und das Flugzeug nennt
    /// keinen Tankinhalt.
    NoFuelAmount,
    /// An Bord soll mehr Kraftstoff sein, als der Tank des Flugzeugs
    /// ausfliegbar fasst, etwa nach einem Wechsel des Flugzeugs. Mit einer
    /// Menge, die es nicht geben kann, wird nicht gerechnet; auch das Urteil
    /// zum Kraftstoff bleibt dann aus.
    MoreFuelThanTank,
}

impl fmt::Display for LoadingGap {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoAircraft => "kein Flugzeug gewählt",
            Self::NoLoadSheet => "das Flugzeug hat kein Beladeblatt",
            Self::NoLoading => "keine Beladung angegeben",
            Self::NoFuelArm => "das Beladeblatt nennt keinen Hebelarm für den Kraftstoff",
            Self::NoFuelAmount => {
                "weder Kraftstoff an Bord angegeben noch ein Tankinhalt im Flugzeug"
            }
            Self::MoreFuelThanTank => {
                "an Bord ist mehr Kraftstoff angegeben, als der Tank des Flugzeugs fasst"
            }
        })
    }
}

/// Eine Summe des Beladeplans.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoadTotal {
    /// Wofür sie gilt: „Ohne Kraftstoff“, „Abflug“ oder „Landung“.
    pub label: &'static str,
    /// Masse und Schwerpunkt.
    pub point: LoadPoint,
    /// Ob dafür eine Grenze verletzt ist.
    pub outside: bool,
}

/// Masse und Schwerpunkt eines Flugs mit dem, womit gerechnet wurde.
#[derive(Debug, Clone, PartialEq)]
pub struct LoadingReport {
    /// Das Beladeblatt, mit dem gerechnet wurde.
    pub sheet: LoadSheet,
    /// Das Ergebnis.
    pub result: MassBalance,
    /// Kraftstoff an Bord vor dem Anlassen.
    pub fuel_on_board: FuelVolume,
    /// Ob das der volle Tank aus dem Profil ist, weil der Pilot nichts
    /// angegeben hat.
    pub fuel_assumed_full: bool,
    /// Kraftstoff fürs Rollen, der vor dem Abheben abgezogen ist.
    pub taxi_fuel: Option<FuelVolume>,
}

impl LoadingReport {
    /// Was der Pilot zum Ergebnis wissen muss, ohne dass eine Grenze
    /// verletzt ist.
    #[must_use]
    pub fn notices(&self) -> Vec<String> {
        let mut notices = Vec::new();
        if self.fuel_assumed_full {
            notices.push(format!(
                "Mit vollem Tank gerechnet ({:.0} l); was an Bord ist, ist nicht angegeben",
                self.fuel_on_board.as_liters()
            ));
        }
        if !self.result.cg_checked {
            notices.push(
                "Schwerpunkt nicht beurteilt: Das Beladeblatt hat keine Hüllkurve".to_owned(),
            );
        }
        if self.result.landing.is_none() {
            notices.push(
                "Landung nicht beurteilt: Ohne Navlog fehlt der Kraftstoff für die Route"
                    .to_owned(),
            );
        }
        notices.extend(
            self.result
                .cautions
                .iter()
                .map(|issue| issue.text(self.sheet.mass_unit, self.sheet.arm_unit)),
        );
        notices
    }

    /// Die Summen des Beladeplans in der Reihenfolge des Flugs: ohne
    /// Kraftstoff, beim Abflug und, wenn sie beurteilt ist, bei der
    /// Landung.
    #[must_use]
    pub fn totals(&self) -> Vec<LoadTotal> {
        let total = |label: &'static str, point: LoadPoint, moment: LoadMoment| LoadTotal {
            label,
            point,
            outside: self.outside_at(moment),
        };
        let result = &self.result;
        let mut totals = vec![
            total("Ohne Kraftstoff", result.zero_fuel, LoadMoment::ZeroFuel),
            total("Abflug", result.takeoff, LoadMoment::Takeoff),
        ];
        if let Some(landing) = result.landing {
            totals.push(total("Landung", landing, LoadMoment::Landing));
        }
        totals
    }

    /// Ob für diesen Augenblick eine Grenze verletzt ist: die Masse oder
    /// die Schwerpunktlage.
    fn outside_at(&self, moment: LoadMoment) -> bool {
        self.result.problems.iter().any(|issue| match issue {
            LoadIssue::CgOutside { when, .. } => *when == moment,
            LoadIssue::OverMaxTakeoff { .. } => moment == LoadMoment::Takeoff,
            LoadIssue::OverMaxLanding { .. } => moment == LoadMoment::Landing,
            LoadIssue::OverMaxZeroFuel { .. } => moment == LoadMoment::ZeroFuel,
            LoadIssue::StationOverMax { .. } | LoadIssue::UnknownStation { .. } => false,
        })
    }

    /// Der Kraftstoff, mit dem gerechnet wurde, in einem Satz ohne Punkt,
    /// z.B. `80 l an Bord, 3 l fürs Rollen, 77 l beim Abheben`.
    #[must_use]
    pub fn fuel_text(&self) -> String {
        let liters = |fuel: FuelVolume| format!("{:.0} l", fuel.as_liters());
        let on_board = if self.fuel_assumed_full {
            format!("{} (voller Tank angenommen)", liters(self.fuel_on_board))
        } else {
            format!("{} an Bord", liters(self.fuel_on_board))
        };
        match self.taxi_fuel {
            Some(taxi) => format!(
                "{on_board}, {} fürs Rollen, {} beim Abheben",
                liters(taxi),
                liters(self.result.fuel_at_takeoff)
            ),
            None => on_board,
        }
    }

    /// Was nicht zulässig ist, je ein Satz.
    #[must_use]
    pub fn problems(&self) -> Vec<String> {
        self.result
            .problems
            .iter()
            .map(|issue| issue.text(self.sheet.mass_unit, self.sheet.arm_unit))
            .collect()
    }
}

/// Masse und Schwerpunkt des offenen Flugs.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadingState {
    /// Nicht beurteilt, mit dem Grund.
    NotAssessed(LoadingGap),
    /// Beurteilt.
    Assessed(Box<LoadingReport>),
}

impl LoadingState {
    /// Das Ergebnis, wenn es eines gibt.
    #[must_use]
    pub fn assessed(&self) -> Option<&LoadingReport> {
        match self {
            Self::Assessed(report) => Some(report),
            Self::NotAssessed(_) => None,
        }
    }

    /// Das Ergebnis in einem Satz.
    #[must_use]
    pub fn headline(&self) -> String {
        match self {
            Self::NotAssessed(gap) => format!("Nicht beurteilt: {gap}"),
            Self::Assessed(report) => {
                let problems = report.problems();
                match (problems.first(), problems.len()) {
                    (Some(first), 1) => format!("Nicht zulässig: {first}"),
                    (Some(first), count) => {
                        format!("Nicht zulässig: {first}, und {} weitere", count - 1)
                    }
                    (None, _) if report.result.cg_checked => {
                        "Masse und Schwerpunkt im zulässigen Bereich".to_owned()
                    }
                    (None, _) => "Massen im zulässigen Bereich".to_owned(),
                }
            }
        }
    }
}

/// Rechnet Masse und Schwerpunkt für den offenen Flug.
///
/// `fuel_on_board` ist die Angabe des Piloten; ohne sie gilt der volle Tank
/// des Flugzeugs. `trip` ist der Kraftstoff für die Route aus dem Navlog.
pub(crate) fn loading_state(
    aircraft: Option<&StoredAircraft>,
    extras: &FlightExtras,
    fuel_on_board: Option<FuelVolume>,
    trip: Option<FuelVolume>,
) -> LoadingState {
    let Some(aircraft) = aircraft else {
        return LoadingState::NotAssessed(LoadingGap::NoAircraft);
    };
    let Some(sheet) = &aircraft.profile.load_sheet else {
        return LoadingState::NotAssessed(LoadingGap::NoLoadSheet);
    };
    if extras.loading.is_empty() {
        return LoadingState::NotAssessed(LoadingGap::NoLoading);
    }
    if sheet.fuel_arm.is_none() {
        return LoadingState::NotAssessed(LoadingGap::NoFuelArm);
    }
    let Some(on_board) = fuel_on_board.or(aircraft.profile.usable_fuel) else {
        return LoadingState::NotAssessed(LoadingGap::NoFuelAmount);
    };
    if let (Some(given), Some(usable)) = (fuel_on_board, aircraft.profile.usable_fuel)
        && given.as_liters() > usable.as_liters()
    {
        return LoadingState::NotAssessed(LoadingGap::MoreFuelThanTank);
    }
    let taxi_fuel = aircraft.profile.taxi_fuel;
    let at_takeoff = on_board.saturating_sub(taxi_fuel.unwrap_or(FuelVolume::ZERO));
    let result = mass_balance(sheet, &extras.loading, FuelLoad { at_takeoff, trip });
    LoadingState::Assessed(Box::new(LoadingReport {
        sheet: sheet.clone(),
        result,
        fuel_on_board: on_board,
        fuel_assumed_full: fuel_on_board.is_none(),
        taxi_fuel,
    }))
}
