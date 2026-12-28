//! Planung als Seite (UX-010, UX-011).
//!
//! In der Planung steht der Flug auf einer Seite ohne Karte: oben der Flug
//! und sein Ergebnis in einem Feld, darunter vier Schritte, die der Pilot
//! der Reihe nach durchgeht: Route, Flugzeug, Navlog, Briefing. Die Karte
//! ist einen Tipp entfernt und führt mit „Plan“ in denselben Schritt zurück.
//!
//! Welche Seite offen ist und welcher Schritt, ist Zustand im Kern
//! ([`PlanPlace`]) und wird über [`crate::Command::SetPlanView`] und
//! [`crate::Command::SetPlanStep`] geändert, wie die Ebenen. Er übersteht
//! keinen Neustart: Die App öffnet mit der Karte, im Schritt Route
//! (UX-044). Wer in die Planung wechselt, einen Flug öffnet oder anlegt,
//! steht auf der Seite.
//!
//! Wie es um einen Schritt steht, sagt hier eine Tabelle
//! ([`open_points`]) in drei Stufen ([`StepState`]); die Oberfläche
//! zeichnet Haken, Kreis oder Warnzeichen und entscheidet nichts selbst.
//! Die Regel:
//!
//! - Ein Schritt hat einen Punkt, solange eine Angabe fehlt, die in ihm
//!   gemacht wird, oder solange eine Zeile der Liste „Briefing“, die zu ihm
//!   gehört, etwas meldet ([`BriefingTopic::keeps_step_open`]). Ist eine
//!   Zeile „nicht geprüft“, weil eine Angabe aus einem anderen Schritt
//!   fehlt, steht der Punkt dort und nicht hier.
//! - Im Schritt Briefing ist jede Zeile der Liste ein Punkt, die nicht „in
//!   Ordnung“ ist. Die Zeile NOTAMs ist das nie (BRF-004); der Schritt
//!   Briefing bekommt deshalb nie einen Haken. Ein Gesamturteil ist das
//!   nicht: Die Liste nennt weiter keines.
//! - Ein Punkt ist ein Problem ([`PointLevel::Problem`]), wenn etwas dem
//!   Flug entgegensteht: wenn die Zeile der Liste „Briefing“ ein Problem
//!   meldet (Kraftstoff nicht ausreichend, Gelände über der Flughöhe, ein
//!   gesperrtes Gebiet auf der Route) oder wenn sich mit einer Angabe nicht
//!   rechnen lässt (ein Wind, mit dem sich die Route nicht fliegen lässt).
//!   Alles andere ist offen: eine fehlende Angabe, ein Hinweis zum
//!   Durchsehen, eine Zeile, die sich nicht prüfen ließ. Die Stufe kommt
//!   von der Liste „Briefing“ und wird hier nicht neu beurteilt: Was dort
//!   „Hinweis“ ist, etwa „Reserve unterschritten“ oder eine Ankunft bei
//!   Nacht, ist hier offen und kein Problem.
//! - Der Schritt zeigt die höchste Stufe seiner Punkte: ein Problem, sonst
//!   offen, ohne Punkt vollständig.
//!
//! Gerechnet wird hier nichts. Strecke, Flugzeit, Kraftstoff und Tageslicht
//! kommen aus der Route, die Urteile aus der Liste „Briefing“.

use std::time::Duration;

use ofd_flight::FuelVerdict;
use ofd_geo::Daylight;
use ofd_navdata::UtcTime;

use crate::briefing::{Briefing, BriefingRow, BriefingState, BriefingTarget, BriefingTopic};
use crate::daylight::clock_text;
use crate::flights::FlightStatus;
use crate::pages::Page;
use crate::plan::{FuelState, NavlogState, PlannedWaypoint, RouteStatus};
use crate::time::{german_date, unix_seconds, utc_from_unix};
use crate::wording;

/// Ein Schritt der Planung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PlanStep {
    /// Suche, Wegpunkte, Flughöhe, Abflugzeit, Lufträume und Gelände.
    #[default]
    Route,
    /// Flugzeug, Beladung, Masse und Schwerpunkt, Kraftstoff.
    Aircraft,
    /// Legs, Etappen, Wind, Zeiten, Tageslicht und Frequenzen.
    Navlog,
    /// Die Liste „Briefing“ und „Flug starten“.
    Briefing,
}

impl PlanStep {
    /// Die Schritte in der Reihenfolge, in der der Pilot sie durchgeht.
    pub const ALL: [Self; 4] = [Self::Route, Self::Aircraft, Self::Navlog, Self::Briefing];

    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Route => "route",
            Self::Aircraft => "aircraft",
            Self::Navlog => "navlog",
            Self::Briefing => "briefing",
        }
    }

    /// Der Schritt zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|step| step.code() == code)
    }

    /// Die Nummer auf dem Reiter, ab 1.
    #[must_use]
    pub fn number(self) -> usize {
        match self {
            Self::Route => 1,
            Self::Aircraft => 2,
            Self::Navlog => 3,
            Self::Briefing => 4,
        }
    }

    /// Die Beschriftung des Reiters.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Route => wording::STEP_ROUTE,
            Self::Aircraft => wording::STEP_AIRCRAFT,
            Self::Navlog => wording::NAVLOG,
            Self::Briefing => wording::BRIEFING,
        }
    }

    /// Der Schritt danach; `None` nach dem letzten.
    #[must_use]
    pub fn next(self) -> Option<Self> {
        match self {
            Self::Route => Some(Self::Aircraft),
            Self::Aircraft => Some(Self::Navlog),
            Self::Navlog => Some(Self::Briefing),
            Self::Briefing => None,
        }
    }
}

/// Was in der Planung zu sehen ist: die Seite oder die Karte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PlanView {
    /// Die Seite mit den vier Schritten.
    #[default]
    Page,
    /// Die Karte; „Plan“ führt zurück.
    Map,
}

impl PlanView {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Page => "page",
            Self::Map => "map",
        }
    }

    /// Die Ansicht zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        [Self::Page, Self::Map]
            .into_iter()
            .find(|view| view.code() == code)
    }
}

/// Wo der Pilot in der Planung steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct PlanPlace {
    /// Seite oder Karte.
    pub view: PlanView,
    /// Der Schritt, der auf der Seite offen ist; von der Karte führt „Plan“
    /// in ihn zurück.
    pub step: PlanStep,
}

/// Der Stand eines Schritts: genau einer von dreien.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepState {
    /// Alles da, nichts gemeldet: Der Reiter zeigt einen Haken.
    Complete,
    /// Eine Angabe fehlt, oder es gibt einen Hinweis zum Durchsehen: Der
    /// Reiter zeigt ein ruhiges Zeichen ohne Warnfarbe.
    Open,
    /// Etwas steht dem Flug entgegen: Der Reiter zeigt ein Warnzeichen.
    Problem,
}

impl StepState {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Open => "open",
            Self::Problem => "problem",
        }
    }

    /// Das Wort zum Zeichen, für VoiceOver und das CLI.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Complete => wording::STEP_COMPLETE,
            Self::Open => wording::STEP_OPEN,
            Self::Problem => wording::STEP_PROBLEM,
        }
    }
}

/// Wie ein Punkt zu lesen ist, der in einem Schritt offen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PointLevel {
    /// Steht dem Flug entgegen; mit Warnzeichen, und zuerst genannt.
    Problem,
    /// Eine fehlende Angabe oder ein Hinweis zum Durchsehen; ruhig.
    Open,
}

impl PointLevel {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Problem => "problem",
            Self::Open => "open",
        }
    }
}

impl From<BriefingState> for PointLevel {
    /// Die Stufe einer Zeile der Liste „Briefing“, die nicht „in Ordnung“
    /// ist: Nur ihr „Problem“ ist hier eines.
    fn from(state: BriefingState) -> Self {
        match state {
            BriefingState::Problem => Self::Problem,
            BriefingState::Ok | BriefingState::Notice | BriefingState::NotChecked => Self::Open,
        }
    }
}

/// Ein Punkt, der in einem Schritt offen ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenPoint {
    /// Der Punkt in einem Satz.
    pub text: String,
    /// Problem oder offen.
    pub level: PointLevel,
}

/// Ein Reiter mit seinem Stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepStatus {
    /// Der Schritt.
    pub step: PlanStep,
    /// Vollständig, offen oder Problem: die höchste Stufe der Punkte.
    pub state: StepState,
    /// Was offen ist, ein Satz je Punkt, die Probleme zuerst; leer, wenn
    /// der Schritt vollständig ist.
    pub open: Vec<OpenPoint>,
}

impl StepStatus {
    /// Der Stand zu einer Liste von Punkten. Die Probleme rücken nach vorn,
    /// sonst bleibt die Reihenfolge.
    #[must_use]
    pub fn new(step: PlanStep, mut open: Vec<OpenPoint>) -> Self {
        open.sort_by_key(|point| point.level);
        let state = match open.first().map(|point| point.level) {
            None => StepState::Complete,
            Some(PointLevel::Problem) => StepState::Problem,
            Some(PointLevel::Open) => StepState::Open,
        };
        Self { step, state, open }
    }

    /// Wie viele Punkte ein Problem sind.
    #[must_use]
    pub fn problems(&self) -> usize {
        self.open
            .iter()
            .filter(|point| point.level == PointLevel::Problem)
            .count()
    }

    /// Der Stand in wenigen Worten: `vollständig`, `2 Punkte offen`,
    /// `1 Problem`, `1 Problem, 2 Punkte offen`. Steht über der Liste der
    /// Punkte und gehört zum gesprochenen Reiter.
    #[must_use]
    pub fn summary(&self) -> String {
        let problems = self.problems();
        let others = self.open.len() - problems;
        let problems_text = match problems {
            0 => None,
            1 => Some("1 Problem".to_owned()),
            count => Some(format!("{count} Probleme")),
        };
        let others_text = match others {
            0 => None,
            1 => Some("1 Punkt offen".to_owned()),
            count => Some(format!("{count} Punkte offen")),
        };
        match (problems_text, others_text) {
            (None, None) => self.state.label().to_owned(),
            (Some(text), None) | (None, Some(text)) => text,
            (Some(problems), Some(others)) => format!("{problems}, {others}"),
        }
    }

    /// Der Reiter in Worten, für VoiceOver: Nummer, Name und Stand.
    #[must_use]
    pub fn spoken(&self) -> String {
        format!(
            "Schritt {} von {}, {}, {}",
            self.step.number(),
            PlanStep::ALL.len(),
            self.step.label(),
            self.summary()
        )
    }
}

/// Wie ein Wert im Ergebnis zu lesen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ResultTone {
    /// Ein Wert ohne Urteil.
    Plain,
    /// Geprüft und in Ordnung.
    Good,
    /// Der Pilot muss etwas wissen.
    Caution,
    /// So geht es nicht.
    Problem,
}

impl ResultTone {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Good => "good",
            Self::Caution => "caution",
            Self::Problem => "problem",
        }
    }
}

/// Ein Wert im Feld mit dem Ergebnis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultCell {
    /// Was der Wert ist, z.B. `Strecke`.
    pub label: &'static str,
    /// Der Wert, z.B. `68,2`; `–`, wenn es keinen gibt.
    pub value: String,
    /// Die Einheit, z.B. `NM`; leer, wenn der Wert keine hat.
    pub unit: &'static str,
    /// Was klein darunter steht: das Urteil in einem Wort oder der Grund,
    /// warum der Wert fehlt. Leer, wenn es nichts zu sagen gibt.
    pub note: String,
    /// Wie die Notiz zu lesen ist.
    pub tone: ResultTone,
}

impl ResultCell {
    /// Der Wert in Worten, für VoiceOver.
    #[must_use]
    pub fn spoken(&self) -> String {
        let value = if self.value == NO_VALUE {
            "kein Wert".to_owned()
        } else if self.unit.is_empty() {
            self.value.clone()
        } else {
            format!("{} {}", self.value, self.unit)
        };
        if self.note.is_empty() {
            format!("{} {value}", self.label)
        } else {
            format!("{} {value}, {}", self.label, self.note)
        }
    }
}

/// Der Knopf unten rechts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlanPrimary {
    /// „Weiter“ zum genannten Schritt.
    Next(PlanStep),
    /// „Flug starten“ im letzten Schritt.
    StartFlight,
}

impl PlanPrimary {
    /// Die Beschriftung des Knopfs.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Next(_) => wording::NEXT,
            Self::StartFlight => wording::START_FLIGHT,
        }
    }
}

/// Die Seite Planung, wie die Oberfläche sie zeichnet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanPage {
    /// Seite oder Karte, und welcher Schritt.
    pub place: PlanPlace,
    /// Der Flug als Überschrift: `EDAZ → EDDC`, ohne Route `Neuer Flug`.
    pub title: String,
    /// Klein darunter: Datum, Abflugzeit und Flugzeug.
    pub subtitle: String,
    /// Das Ergebnis in einem Feld, von links nach rechts.
    pub result: Vec<ResultCell>,
    /// Die vier Reiter mit ihrem Stand.
    pub steps: Vec<StepStatus>,
    /// Der Knopf unten rechts.
    pub primary: PlanPrimary,
    /// Der graue Knopf links daneben im letzten Schritt: `Simulieren`
    /// (UX-040, [`crate::Command::StartSimulation`]). Fehlt in den anderen
    /// Schritten und solange die Simulation läuft.
    pub simulate: Option<&'static str>,
    /// Der Weg zurück auf eine Seite, von der der Pilot in die Planung
    /// geschickt wurde, um eine Angabe nachzutragen (FPL-002): `Zurück zum
    /// Flugplan`. Fehlt, wenn er von selbst in der Planung ist.
    pub back_to: Option<PlanReturn>,
}

/// Der Knopf, der aus der Planung zurück auf eine Seite führt (FPL-002).
/// Er öffnet sie mit [`crate::Command::OpenPage`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlanReturn {
    /// Die Seite.
    pub page: Page,
    /// Die Beschriftung.
    pub label: &'static str,
}

impl PlanPage {
    /// Der Stand eines Schritts.
    #[must_use]
    pub fn step(&self, step: PlanStep) -> Option<&StepStatus> {
        self.steps.iter().find(|status| status.step == step)
    }
}

/// Was an der Stelle eines Werts steht, den es nicht gibt.
pub const NO_VALUE: &str = "–";

impl BriefingTopic {
    /// Der Schritt, zu dem die Zeile gehört: Dort wird behoben, was sie
    /// meldet.
    #[must_use]
    pub fn step(self) -> PlanStep {
        match self {
            Self::Terrain | Self::Airspaces => PlanStep::Route,
            Self::Fuel | Self::MassBalance => PlanStep::Aircraft,
            Self::Daylight => PlanStep::Navlog,
            Self::Data | Self::Weather | Self::Notams | Self::FlightPlan => PlanStep::Briefing,
        }
    }

    /// Ob eine Zeile in diesem Zustand ihren Schritt offen hält.
    ///
    /// - Gelände: nur ein Problem. Fehlen Geländedaten, ist das eine Sache
    ///   der Daten und steht im Briefing.
    /// - Lufträume: nie. Ein Luftraum mit Freigabe auf der Route ist der
    ///   gewöhnliche Fall und steht im Briefing.
    /// - Kraftstoff, Masse und Schwerpunkt: alles außer „in Ordnung“, auch
    ///   „Reserve unterschritten“ und ein angenommener voller Tank.
    /// - Tageslicht: Hinweis und Problem. Fehlt die Abflugzeit, steht das
    ///   im Schritt Route.
    /// - Daten, Wetter, NOTAMs, Flugplan: alles außer „in Ordnung“.
    #[must_use]
    pub fn keeps_step_open(self, state: BriefingState) -> bool {
        match self {
            Self::Terrain => state == BriefingState::Problem,
            Self::Airspaces => false,
            Self::Daylight => matches!(state, BriefingState::Notice | BriefingState::Problem),
            Self::Fuel
            | Self::MassBalance
            | Self::Data
            | Self::Weather
            | Self::Notams
            | Self::FlightPlan => state != BriefingState::Ok,
        }
    }
}

impl BriefingTarget {
    /// Der Schritt, in den ein Tipp auf die Zeile führt; `None`, wenn er
    /// auf die Karte, in ein Blatt oder in die Einstellungen führt.
    #[must_use]
    pub fn step(&self) -> Option<PlanStep> {
        match self {
            Self::Altitude | Self::Departure | Self::Route | Self::Profile => Some(PlanStep::Route),
            Self::Fuel | Self::Loading | Self::Aircraft => Some(PlanStep::Aircraft),
            Self::Data
            | Self::Airspace { .. }
            | Self::Weather
            | Self::Notams
            | Self::FlightPlan => None,
        }
    }
}

/// Was der Kern für die Seite weiß.
pub(crate) struct PlanPageInputs<'a> {
    /// Seite oder Karte, und welcher Schritt.
    pub place: PlanPlace,
    /// Die Route mit allem, was dazu gerechnet ist.
    pub route: &'a RouteStatus,
    /// Der offene Flug.
    pub flight: &'a FlightStatus,
    /// Die Liste „Briefing“ zum selben Augenblick.
    pub briefing: &'a Briefing,
    /// Sekunden östlich von UTC für Uhrzeiten als Ortszeit.
    pub local_offset_s: Option<i32>,
    /// Ob die Simulation läuft oder angehalten ist.
    pub simulating: bool,
    /// Die Seite, von der der Pilot in die Planung geschickt wurde.
    pub back_to: Option<Page>,
}

/// Baut die Seite.
pub(crate) fn plan_page(inputs: &PlanPageInputs<'_>) -> PlanPage {
    PlanPage {
        place: inputs.place,
        title: title(inputs.route),
        subtitle: subtitle(inputs.flight, inputs.local_offset_s),
        result: result(inputs),
        steps: PlanStep::ALL
            .into_iter()
            .map(|step| StepStatus::new(step, open_points(step, inputs)))
            .collect(),
        primary: inputs
            .place
            .step
            .next()
            .map_or(PlanPrimary::StartFlight, PlanPrimary::Next),
        simulate: (inputs.place.step.next().is_none() && !inputs.simulating)
            .then_some(wording::SIMULATE),
        back_to: inputs.back_to.map(|page| PlanReturn {
            page,
            label: match page {
                Page::FlightPlan => wording::BACK_TO_FLIGHT_PLAN,
                _ => wording::BACK,
            },
        }),
    }
}

/// Der Flug als Überschrift: Start und Ziel, dazwischen die
/// Zwischenlandungen, wie in der Liste der Flüge.
pub(crate) fn title(route: &RouteStatus) -> String {
    title_of(&route.waypoints)
}

/// Dieselbe Überschrift aus den Wegpunkten allein.
pub(crate) fn title_of(waypoints: &[PlannedWaypoint]) -> String {
    let (Some(first), Some(last)) = (waypoints.first(), waypoints.last()) else {
        return wording::NEW_FLIGHT.to_owned();
    };
    if waypoints.len() < 2 {
        return first.name.clone();
    }
    let mut names = vec![first.name.as_str()];
    names.extend(
        waypoints
            .iter()
            .take(waypoints.len() - 1)
            .skip(1)
            .filter(|waypoint| waypoint.stop.is_some())
            .map(|waypoint| waypoint.name.as_str()),
    );
    names.push(last.name.as_str());
    names.join(" → ")
}

/// Datum, Abflugzeit und Flugzeug. Das Datum ist das am Ort, wenn die
/// Ortszeit bekannt ist.
fn subtitle(flight: &FlightStatus, local_offset_s: Option<i32>) -> String {
    let departure = match flight.setup.departure {
        Some(departure) => {
            let local = local_offset_s
                .and_then(|offset| utc_from_unix(unix_seconds(departure) + f64::from(offset)).ok())
                .unwrap_or(departure);
            format!(
                "{} · Abflug {}",
                german_date(local.date()),
                clock_text(departure, local_offset_s)
            )
        }
        None => "Abflugzeit offen".to_owned(),
    };
    let aircraft = flight.aircraft.as_ref().map_or_else(
        || "kein Flugzeug gewählt".to_owned(),
        |aircraft| aircraft.profile.title(),
    );
    format!("{departure} · {aircraft}")
}

/// Strecke mit einer Nachkommastelle unter 100 NM, wie im Feld Flugdaten.
pub(crate) fn distance_value(miles: f64) -> String {
    if miles < 100.0 {
        format!("{miles:.1}").replace('.', ",")
    } else {
        format!("{miles:.0}")
    }
}

/// Flugzeit in Stunden und Minuten, auf ganze Minuten gerundet.
pub(crate) fn hours_minutes(time: Duration) -> String {
    let minutes = (time.as_secs_f64() / 60.0).round() as u64;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

pub(crate) fn missing(label: &'static str, note: impl Into<String>) -> ResultCell {
    ResultCell {
        label,
        value: NO_VALUE.to_owned(),
        unit: "",
        note: note.into(),
        tone: ResultTone::Plain,
    }
}

/// Warum es kein Navlog gibt, in wenigen Worten. Lässt sich mit einer
/// Angabe nicht rechnen, etwa mit einem Wind, der keine Fahrt über Grund
/// übrig lässt, ist das ein Problem; fehlt nur etwas, ist der Punkt offen.
fn navlog_gap(inputs: &PlanPageInputs<'_>) -> Option<OpenPoint> {
    let open = |text: &str| OpenPoint {
        text: text.to_owned(),
        level: PointLevel::Open,
    };
    let Some(plan) = &inputs.route.plan else {
        return Some(open("Ohne Route kein Navlog"));
    };
    match &plan.navlog {
        NavlogState::Computed(_) => None,
        NavlogState::Failed(err) => Some(OpenPoint {
            text: capitalized(&err.to_string()),
            level: PointLevel::Problem,
        }),
        NavlogState::NotRequested => Some(match &inputs.flight.aircraft {
            None => open("Ohne Flugzeug kein Navlog"),
            Some(aircraft) if aircraft.profile.cruise_speed.is_none() => open(NO_CRUISE_SPEED),
            Some(_) => open("Kein Navlog gerechnet"),
        }),
    }
}

/// Der Satz zu einem Flugzeug ohne Reisegeschwindigkeit, wie in der Liste
/// „Briefing“.
const NO_CRUISE_SPEED: &str = "Das Flugzeug nennt keine Reisegeschwindigkeit";
/// Der Satz ohne Flugzeug, wie in der Liste „Briefing“.
const NO_AIRCRAFT: &str = "Kein Flugzeug gewählt";

/// Schreibt den ersten Buchstaben groß.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

/// Das Ergebnis in einem Feld: Strecke, Flugzeit, Kraftstoff bei der
/// Landung, Reserve mit dem Urteil in einem Wort, Tageslicht und der Stand
/// der Liste „Briefing“.
fn result(inputs: &PlanPageInputs<'_>) -> Vec<ResultCell> {
    let plan = inputs.route.plan.as_ref();
    let navlog = plan.and_then(|plan| plan.navlog.computed());
    let fuel = plan.and_then(|plan| plan.fuel.assessed());

    let distance = match plan {
        Some(plan) => ResultCell {
            label: "Strecke",
            value: distance_value(plan.route.total_distance().as_nm()),
            unit: "NM",
            note: String::new(),
            tone: ResultTone::Plain,
        },
        None => missing("Strecke", "ohne Route"),
    };

    let time = match (plan, navlog) {
        (Some(plan), Some(navlog)) => ResultCell {
            label: "Flugzeit",
            value: hours_minutes(navlog.total_time),
            unit: "h",
            note: match plan.stages.len() {
                0 | 1 => String::new(),
                count => format!("{count} Etappen"),
            },
            tone: ResultTone::Plain,
        },
        _ => missing("Flugzeit", "ohne Navlog"),
    };

    let at_landing = match fuel {
        Some(fuel) => ResultCell {
            label: "Kraftstoff bei Landung",
            value: format!("{:.0}", fuel.at_landing.as_liters()),
            unit: "l",
            note: if fuel.assumed_full {
                "mit vollem Tank gerechnet".to_owned()
            } else {
                String::new()
            },
            tone: if fuel.assumed_full {
                ResultTone::Caution
            } else {
                ResultTone::Plain
            },
        },
        None => missing("Kraftstoff bei Landung", "nicht beurteilt"),
    };

    let reserve_value = |time: Duration| format!("{:.0}", (time.as_secs_f64() / 60.0).round());
    let reserve = match (fuel, plan.map(|plan| &plan.fuel)) {
        (Some(fuel), _) => {
            let (note, tone) = match fuel.verdict {
                FuelVerdict::Sufficient => (wording::RESERVE_KEPT, ResultTone::Good),
                FuelVerdict::IntoReserve { .. } => (wording::RESERVE_USED, ResultTone::Caution),
                FuelVerdict::Insufficient { .. } => {
                    (wording::FUEL_INSUFFICIENT, ResultTone::Problem)
                }
            };
            ResultCell {
                label: "Reserve",
                value: reserve_value(fuel.reserve_time),
                unit: "min",
                note: note.to_owned(),
                tone,
            }
        }
        // Eine Angabe, mit der sich nicht rechnen lässt, ist ein Problem
        // und keine Lücke.
        (None, Some(FuelState::Rejected(_))) => ResultCell {
            tone: ResultTone::Problem,
            ..reserve_without_verdict(inputs.flight, reserve_value)
        },
        (None, _) => reserve_without_verdict(inputs.flight, reserve_value),
    };

    let daylight = match plan.and_then(|plan| plan.daylight.as_ref()) {
        Some(daylight) => {
            let darkest = [daylight.departure_light, daylight.arrival_light]
                .into_iter()
                .max_by_key(|light| match light {
                    Daylight::Day => 0,
                    Daylight::CivilTwilight => 1,
                    Daylight::Night => 2,
                })
                .unwrap_or(Daylight::Day);
            // Dämmerung und Nacht sind in der Liste „Briefing“ ein Hinweis
            // und kein Problem (ein Flug bei Nacht ist erlaubt). Das Feld
            // sagt dasselbe wie die Liste und der Reiter.
            let (value, tone) = match darkest {
                Daylight::Day => ("bei Tag", ResultTone::Good),
                Daylight::CivilTwilight => ("Dämmerung", ResultTone::Caution),
                Daylight::Night => ("Nacht", ResultTone::Caution),
            };
            ResultCell {
                label: "Tageslicht",
                value: value.to_owned(),
                unit: "",
                note: format!("Ankunft {}", arrival_text(daylight.arrival, inputs)),
                tone,
            }
        }
        None if inputs.flight.setup.departure.is_none() => missing("Tageslicht", "ohne Abflugzeit"),
        None => missing("Tageslicht", "ohne Navlog"),
    };

    let rows = &inputs.briefing.rows;
    let count = |state: BriefingState| rows.iter().filter(|row| row.state == state).count();
    let problems = count(BriefingState::Problem);
    let briefing = ResultCell {
        label: wording::BRIEFING,
        value: format!("{} von {}", count(BriefingState::Ok), rows.len()),
        unit: "",
        note: briefing_note(
            problems,
            count(BriefingState::Notice),
            count(BriefingState::NotChecked),
        ),
        // Ein Urteil über das Ganze ist das nicht: Die Farbe sagt nur, ob
        // eine Zeile ein Problem meldet.
        tone: if problems > 0 {
            ResultTone::Problem
        } else {
            ResultTone::Plain
        },
    };

    vec![distance, time, at_landing, reserve, daylight, briefing]
}

/// Was der Liste „Briefing“ zu „in Ordnung“ fehlt, in ihren drei Stufen:
/// `1 Problem, 4 Hinweise, 2 nicht geprüft`; Stufen ohne Zeile fallen weg.
/// Ist jede Zeile in Ordnung, steht das da, als Aussage über die Zeilen und
/// nicht über den Flug.
fn briefing_note(problems: usize, notices: usize, not_checked: usize) -> String {
    let mut parts = Vec::new();
    match problems {
        0 => {}
        1 => parts.push("1 Problem".to_owned()),
        count => parts.push(format!("{count} Probleme")),
    }
    match notices {
        0 => {}
        1 => parts.push("1 Hinweis".to_owned()),
        count => parts.push(format!("{count} Hinweise")),
    }
    if not_checked > 0 {
        parts.push(format!("{not_checked} {}", BriefingState::NotChecked));
    }
    if parts.is_empty() {
        wording::BRIEFING_ALL_FINE.to_owned()
    } else {
        parts.join(", ")
    }
}

/// Die Ankunft als Uhrzeit: am Ort, wenn die Ortszeit bekannt ist, sonst
/// in UTC und so bezeichnet.
fn arrival_text(arrival: UtcTime, inputs: &PlanPageInputs<'_>) -> String {
    clock_text(arrival, inputs.local_offset_s)
}

/// Die Reserve ohne Urteil: die Zeit, mit der gerechnet würde, und dass sie
/// nicht beurteilt ist.
fn reserve_without_verdict(
    flight: &FlightStatus,
    value: impl Fn(Duration) -> String,
) -> ResultCell {
    ResultCell {
        label: "Reserve",
        value: flight.reserve.map_or_else(|| NO_VALUE.to_owned(), value),
        unit: if flight.reserve.is_some() { "min" } else { "" },
        note: "nicht beurteilt".to_owned(),
        tone: ResultTone::Plain,
    }
}

/// Die Tabelle zu UX-011: was in einem Schritt offen ist, ein Satz je
/// Punkt mit seiner Stufe, in der Reihenfolge, in der die Sachen im Schritt
/// stehen. Leer heißt: Der Schritt ist vollständig.
pub(crate) fn open_points(step: PlanStep, inputs: &PlanPageInputs<'_>) -> Vec<OpenPoint> {
    let mut points: Vec<OpenPoint> = Vec::new();
    let add = |points: &mut Vec<OpenPoint>, text: String, level: PointLevel| {
        if !points.iter().any(|point| point.text == text) {
            points.push(OpenPoint { text, level });
        }
    };
    // Eine Angabe, die fehlt, ist offen und kein Problem.
    let missing = |points: &mut Vec<OpenPoint>, text: &str| {
        add(points, text.to_owned(), PointLevel::Open);
    };
    let setup = &inputs.flight.setup;
    match step {
        PlanStep::Route => {
            match inputs.route.waypoints.len() {
                0 => missing(&mut points, "Start und Ziel fehlen"),
                1 => missing(&mut points, "Das Ziel fehlt"),
                _ => {}
            }
            for notice in &inputs.route.notices {
                add(&mut points, notice.clone(), PointLevel::Open);
            }
            if setup.altitude.is_none() {
                missing(&mut points, "Flughöhe fehlt");
            }
            if setup.departure.is_none() {
                missing(&mut points, "Abflugzeit fehlt");
            }
        }
        PlanStep::Aircraft => match &inputs.flight.aircraft {
            None => missing(&mut points, NO_AIRCRAFT),
            Some(aircraft) => {
                if aircraft.profile.cruise_speed.is_none() {
                    missing(&mut points, NO_CRUISE_SPEED);
                }
            }
        },
        PlanStep::Navlog => {
            if let Some(gap) = navlog_gap(inputs) {
                add(&mut points, gap.text, gap.level);
            }
        }
        PlanStep::Briefing => {}
    }
    if step == PlanStep::Briefing {
        // Im Schritt Briefing zählt die ganze Liste, auch die Zeilen der
        // früheren Schritte.
        for row in &inputs.briefing.rows {
            if row.state != BriefingState::Ok {
                add(
                    &mut points,
                    format!("{}: {}", row.topic, row.state),
                    row.state.into(),
                );
            }
        }
        return points;
    }
    for row in &inputs.briefing.rows {
        if row.topic.step() != step || !row.topic.keeps_step_open(row.state) {
            continue;
        }
        if row.state == BriefingState::NotChecked && !checkable_in(step, row) {
            continue;
        }
        // Was schon als fehlende Angabe dasteht, steht nicht noch einmal
        // als Grund einer Zeile da.
        if points.iter().any(|point| point.text == row.reason) {
            continue;
        }
        // Nennt der Grund die Sache schon selbst („Kraftstoff nicht
        // ausreichend: …“), steht sie nicht noch einmal davor.
        let topic = row.topic.to_string();
        let text = if row.reason.starts_with(&topic) {
            row.reason.clone()
        } else {
            format!("{topic}: {}", row.reason)
        };
        add(&mut points, text, row.state.into());
    }
    points
}

/// Ob eine Zeile, die „nicht geprüft“ ist, in diesem Schritt prüfbar wird.
/// Führt ihr Tipp in einen anderen Schritt, fehlt dort eine Voraussetzung,
/// etwa die Route, und der Punkt steht dort. Was geprüft ist und etwas
/// meldet, steht immer im eigenen Schritt der Zeile.
fn checkable_in(step: PlanStep, row: &BriefingRow) -> bool {
    row.target.step().is_none_or(|target| target == step)
}

#[cfg(test)]
mod tests {
    use super::{
        OpenPoint, PlanPrimary, PlanStep, PlanView, PointLevel, StepState, StepStatus,
        briefing_note,
    };
    use crate::briefing::{BriefingState, BriefingTarget, BriefingTopic};

    /// UX-010: vier Schritte in fester Reihenfolge, mit Nummer, Kennung und
    /// Beschriftung.
    #[test]
    fn ux_010_four_steps_in_order() {
        assert_eq!(
            PlanStep::ALL.map(|step| (step.number(), step.code(), step.label())),
            [
                (1, "route", "Route"),
                (2, "aircraft", "Flugzeug"),
                (3, "navlog", "Navlog"),
                (4, "briefing", "Briefing")
            ]
        );
        for step in PlanStep::ALL {
            assert_eq!(PlanStep::from_code(step.code()), Some(step));
        }
        assert_eq!(PlanStep::from_code("karte"), None);
        for view in [PlanView::Page, PlanView::Map] {
            assert_eq!(PlanView::from_code(view.code()), Some(view));
        }
        // „Weiter“ führt zum nächsten Schritt, im letzten steht „Flug
        // starten“.
        assert_eq!(
            PlanStep::ALL.map(PlanStep::next),
            [
                Some(PlanStep::Aircraft),
                Some(PlanStep::Navlog),
                Some(PlanStep::Briefing),
                None
            ]
        );
        assert_eq!(PlanPrimary::Next(PlanStep::Navlog).label(), "Weiter");
        assert_eq!(PlanPrimary::StartFlight.label(), "Flug starten");
    }

    /// UX-011: Jede Zeile der Liste „Briefing“ gehört zu genau einem
    /// Schritt, und die Tabelle sagt, in welchem Zustand sie ihn offen
    /// hält.
    #[test]
    fn ux_011_briefing_rows_belong_to_steps() {
        use BriefingState::{NotChecked, Notice, Ok, Problem};
        use BriefingTopic::{
            Airspaces, Data, Daylight, FlightPlan, Fuel, MassBalance, Notams, Terrain, Weather,
        };
        assert_eq!(
            BriefingTopic::ALL.map(BriefingTopic::step),
            [
                PlanStep::Briefing, // Daten
                PlanStep::Route,    // Gelände
                PlanStep::Route,    // Lufträume
                PlanStep::Aircraft, // Kraftstoff
                PlanStep::Aircraft, // Masse und Schwerpunkt
                PlanStep::Navlog,   // Tageslicht
                PlanStep::Briefing, // Wetter
                PlanStep::Briefing, // NOTAMs
                PlanStep::Briefing, // Flugplan
            ]
        );
        let open = |topic: BriefingTopic| {
            [Ok, Notice, Problem, NotChecked].map(|state| topic.keeps_step_open(state))
        };
        // „In Ordnung“ hält nie etwas offen.
        for topic in BriefingTopic::ALL {
            assert!(!topic.keeps_step_open(Ok), "{topic}");
        }
        assert_eq!(open(Terrain), [false, false, true, false]);
        assert_eq!(open(Airspaces), [false, false, false, false]);
        assert_eq!(open(Fuel), [false, true, true, true]);
        assert_eq!(open(MassBalance), [false, true, true, true]);
        assert_eq!(open(Daylight), [false, true, true, false]);
        for topic in [Data, Weather, Notams, FlightPlan] {
            assert_eq!(open(topic), [false, true, true, true], "{topic}");
        }
    }

    /// UX-010: Ein Tipp auf eine Zeile der Liste führt in den Schritt, in
    /// dem die Angabe gemacht wird, sonst auf die Karte, in ein Blatt oder
    /// in die Einstellungen.
    #[test]
    fn ux_010_briefing_targets_lead_into_steps() {
        use BriefingTarget as T;
        for target in [T::Altitude, T::Departure, T::Route, T::Profile] {
            assert_eq!(target.step(), Some(PlanStep::Route), "{target:?}");
        }
        for target in [T::Fuel, T::Loading, T::Aircraft] {
            assert_eq!(target.step(), Some(PlanStep::Aircraft), "{target:?}");
        }
        for target in [T::Data, T::Weather, T::Notams, T::FlightPlan] {
            assert_eq!(target.step(), None, "{target:?}");
        }
    }

    /// UX-011: Der Stand hat drei Stufen und ist die höchste Stufe der
    /// Punkte. Die Probleme stehen zuerst. Der Reiter in Worten nennt
    /// Nummer, Name und den Stand mit der Zahl der Punkte.
    #[test]
    fn ux_011_tab_has_three_states_and_is_spoken() {
        use PointLevel::{Open, Problem};
        let status = |step, open: &[(&str, PointLevel)]| {
            StepStatus::new(
                step,
                open.iter()
                    .map(|(text, level)| OpenPoint {
                        text: (*text).to_owned(),
                        level: *level,
                    })
                    .collect(),
            )
        };
        assert_eq!(
            [StepState::Complete, StepState::Open, StepState::Problem].map(StepState::label),
            ["vollständig", "offen", "Problem"]
        );
        assert_eq!(
            [StepState::Complete, StepState::Open, StepState::Problem].map(StepState::code),
            ["complete", "open", "problem"]
        );

        let complete = status(PlanStep::Route, &[]);
        assert_eq!(complete.state, StepState::Complete);
        assert_eq!(complete.summary(), "vollständig");
        assert_eq!(complete.spoken(), "Schritt 1 von 4, Route, vollständig");

        let open = status(PlanStep::Aircraft, &[("Kein Flugzeug gewählt", Open)]);
        assert_eq!(open.state, StepState::Open);
        assert_eq!(open.spoken(), "Schritt 2 von 4, Flugzeug, 1 Punkt offen");
        let open = status(
            PlanStep::Briefing,
            &[("Wetter: Hinweis", Open), ("NOTAMs: Hinweis", Open)],
        );
        assert_eq!(open.state, StepState::Open);
        assert_eq!(open.spoken(), "Schritt 4 von 4, Briefing, 2 Punkte offen");

        // Ein Problem genügt für das Warnzeichen und rückt nach vorn; die
        // übrigen Punkte behalten ihre Reihenfolge.
        let problem = status(
            PlanStep::Aircraft,
            &[
                ("Masse und Schwerpunkt: Keine Beladung angegeben", Open),
                ("Kraftstoff nicht ausreichend", Problem),
                ("Noch ein Punkt", Open),
            ],
        );
        assert_eq!(problem.state, StepState::Problem);
        assert_eq!(
            problem
                .open
                .iter()
                .map(|point| point.text.as_str())
                .collect::<Vec<_>>(),
            [
                "Kraftstoff nicht ausreichend",
                "Masse und Schwerpunkt: Keine Beladung angegeben",
                "Noch ein Punkt"
            ]
        );
        assert_eq!(problem.problems(), 1);
        assert_eq!(
            problem.spoken(),
            "Schritt 2 von 4, Flugzeug, 1 Problem, 2 Punkte offen"
        );
        let problems = status(
            PlanStep::Navlog,
            &[("Leg 1: kein Vorankommen", Problem), ("Noch eins", Problem)],
        );
        assert_eq!(problems.summary(), "2 Probleme");
    }

    /// UX-011: Die Stufe eines Punkts kommt von der Liste „Briefing“: Nur
    /// ihr „Problem“ ist eines. Ein Hinweis und eine Zeile, die sich nicht
    /// prüfen ließ, sind offen.
    #[test]
    fn ux_011_point_level_follows_the_briefing_state() {
        assert_eq!(
            [
                BriefingState::Notice,
                BriefingState::Problem,
                BriefingState::NotChecked
            ]
            .map(PointLevel::from),
            [PointLevel::Open, PointLevel::Problem, PointLevel::Open]
        );
        assert_eq!(
            [PointLevel::Problem, PointLevel::Open].map(PointLevel::code),
            ["problem", "open"]
        );
    }

    /// UX-011: Die kleine Zeile unter „Briefing“ im Ergebnis sagt, was der
    /// Liste fehlt, in ihren drei Stufen, und lässt Stufen ohne Zeile weg.
    #[test]
    fn ux_011_briefing_note_says_what_is_missing() {
        assert_eq!(briefing_note(1, 4, 0), "1 Problem, 4 Hinweise");
        assert_eq!(
            briefing_note(2, 1, 3),
            "2 Probleme, 1 Hinweis, 3 nicht geprüft"
        );
        assert_eq!(briefing_note(0, 3, 2), "3 Hinweise, 2 nicht geprüft");
        assert_eq!(briefing_note(0, 0, 1), "1 nicht geprüft");
        assert_eq!(briefing_note(0, 0, 0), "alles in Ordnung");
    }
}
