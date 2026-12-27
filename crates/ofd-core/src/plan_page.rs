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
//! keinen Neustart: Die App öffnet die Planung immer auf der Seite, im
//! Schritt Route.
//!
//! Ob ein Schritt vollständig ist oder etwas offen hat, steht hier als
//! Tabelle ([`open_points`]); die Oberfläche zeichnet Haken oder
//! Warnzeichen und entscheidet nichts selbst. Die Regel:
//!
//! - Ein Schritt ist offen, solange eine Angabe fehlt, die in ihm gemacht
//!   wird, oder solange eine Zeile der Liste „Briefing“, die zu ihm gehört,
//!   etwas meldet ([`BriefingTopic::keeps_step_open`]). Ist eine Zeile
//!   „nicht geprüft“, weil eine Angabe aus einem anderen Schritt fehlt,
//!   steht der Punkt dort und nicht hier.
//! - Der Schritt Briefing ist offen, solange nicht jede Zeile der Liste „in
//!   Ordnung“ ist. Die Zeile NOTAMs ist das nie (BRF-004); der Schritt
//!   Briefing bekommt deshalb nie einen Haken. Ein Gesamturteil ist das
//!   nicht: Die Liste nennt weiter keines.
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
use crate::plan::{FuelState, NavlogState, RouteStatus};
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

/// Der Stand eines Schritts: genau einer von zweien.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StepState {
    /// Alles da, nichts gemeldet: Der Reiter zeigt einen Haken.
    Complete,
    /// Etwas fehlt oder ist gemeldet: Der Reiter zeigt ein Warnzeichen.
    Open,
}

impl StepState {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Open => "open",
        }
    }

    /// Das Wort zum Zeichen, für VoiceOver und das CLI.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Complete => wording::STEP_COMPLETE,
            Self::Open => wording::STEP_OPEN,
        }
    }
}

/// Ein Reiter mit seinem Stand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StepStatus {
    /// Der Schritt.
    pub step: PlanStep,
    /// Vollständig oder offen.
    pub state: StepState,
    /// Was offen ist, ein Satz je Punkt; leer, wenn der Schritt vollständig
    /// ist.
    pub open: Vec<String>,
}

impl StepStatus {
    /// Der Reiter in Worten, für VoiceOver: Nummer, Name und Stand.
    #[must_use]
    pub fn spoken(&self) -> String {
        let head = format!(
            "Schritt {} von {}, {}, {}",
            self.step.number(),
            PlanStep::ALL.len(),
            self.step.label(),
            self.state.label()
        );
        match self.open.len() {
            0 => head,
            1 => format!("{head}, 1 Punkt"),
            count => format!("{head}, {count} Punkte"),
        }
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
            .map(|step| {
                let open = open_points(step, inputs);
                StepStatus {
                    step,
                    state: if open.is_empty() {
                        StepState::Complete
                    } else {
                        StepState::Open
                    },
                    open,
                }
            })
            .collect(),
        primary: inputs
            .place
            .step
            .next()
            .map_or(PlanPrimary::StartFlight, PlanPrimary::Next),
    }
}

/// Der Flug als Überschrift: Start und Ziel, dazwischen die
/// Zwischenlandungen, wie in der Liste der Flüge.
fn title(route: &RouteStatus) -> String {
    let waypoints = &route.waypoints;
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
fn distance_value(miles: f64) -> String {
    if miles < 100.0 {
        format!("{miles:.1}").replace('.', ",")
    } else {
        format!("{miles:.0}")
    }
}

/// Flugzeit in Stunden und Minuten, auf ganze Minuten gerundet.
fn hours_minutes(time: Duration) -> String {
    let minutes = (time.as_secs_f64() / 60.0).round() as u64;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

fn missing(label: &'static str, note: impl Into<String>) -> ResultCell {
    ResultCell {
        label,
        value: NO_VALUE.to_owned(),
        unit: "",
        note: note.into(),
        tone: ResultTone::Plain,
    }
}

/// Warum es kein Navlog gibt, in wenigen Worten.
fn navlog_gap(inputs: &PlanPageInputs<'_>) -> Option<String> {
    let Some(plan) = &inputs.route.plan else {
        return Some("Ohne Route kein Navlog".to_owned());
    };
    match &plan.navlog {
        NavlogState::Computed(_) => None,
        NavlogState::Failed(err) => Some(capitalized(&err.to_string())),
        NavlogState::NotRequested => Some(match &inputs.flight.aircraft {
            None => "Ohne Flugzeug kein Navlog".to_owned(),
            Some(aircraft) if aircraft.profile.cruise_speed.is_none() => NO_CRUISE_SPEED.to_owned(),
            Some(_) => "Kein Navlog gerechnet".to_owned(),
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
            let (value, tone) = match darkest {
                Daylight::Day => ("bei Tag", ResultTone::Good),
                Daylight::CivilTwilight => ("Dämmerung", ResultTone::Caution),
                Daylight::Night => ("Nacht", ResultTone::Problem),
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
    let fine = rows
        .iter()
        .filter(|row| row.state == BriefingState::Ok)
        .count();
    let briefing = ResultCell {
        label: wording::BRIEFING,
        value: format!("{fine} von {}", rows.len()),
        unit: "",
        note: BriefingState::Ok.to_string(),
        tone: ResultTone::Plain,
    };

    vec![distance, time, at_landing, reserve, daylight, briefing]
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
/// Punkt. Leer heißt: Der Schritt ist vollständig.
pub(crate) fn open_points(step: PlanStep, inputs: &PlanPageInputs<'_>) -> Vec<String> {
    let mut points: Vec<String> = Vec::new();
    let add = |points: &mut Vec<String>, point: String| {
        if !points.contains(&point) {
            points.push(point);
        }
    };
    let setup = &inputs.flight.setup;
    match step {
        PlanStep::Route => {
            match inputs.route.waypoints.len() {
                0 => add(&mut points, "Start und Ziel fehlen".to_owned()),
                1 => add(&mut points, "Das Ziel fehlt".to_owned()),
                _ => {}
            }
            for notice in &inputs.route.notices {
                add(&mut points, notice.clone());
            }
            if setup.altitude.is_none() {
                add(&mut points, "Flughöhe fehlt".to_owned());
            }
            if setup.departure.is_none() {
                add(&mut points, "Abflugzeit fehlt".to_owned());
            }
        }
        PlanStep::Aircraft => match &inputs.flight.aircraft {
            None => add(&mut points, NO_AIRCRAFT.to_owned()),
            Some(aircraft) => {
                if aircraft.profile.cruise_speed.is_none() {
                    add(&mut points, NO_CRUISE_SPEED.to_owned());
                }
            }
        },
        PlanStep::Navlog => {
            if let Some(gap) = navlog_gap(inputs) {
                add(&mut points, gap);
            }
        }
        PlanStep::Briefing => {}
    }
    if step == PlanStep::Briefing {
        // Im Schritt Briefing zählt die ganze Liste, auch die Zeilen der
        // früheren Schritte.
        for row in &inputs.briefing.rows {
            if row.state != BriefingState::Ok {
                add(&mut points, format!("{}: {}", row.topic, row.state));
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
        if points.contains(&row.reason) {
            continue;
        }
        // Nennt der Grund die Sache schon selbst („Kraftstoff nicht
        // ausreichend: …“), steht sie nicht noch einmal davor.
        let topic = row.topic.to_string();
        if row.reason.starts_with(&topic) {
            add(&mut points, row.reason.clone());
        } else {
            add(&mut points, format!("{topic}: {}", row.reason));
        }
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
    use super::{PlanPrimary, PlanStep, PlanView, StepState, StepStatus};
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

    /// UX-011: Der Reiter in Worten nennt Nummer, Name, Stand und die Zahl
    /// der offenen Punkte.
    #[test]
    fn ux_011_tab_is_spoken_with_its_state() {
        let status = |step, open: &[&str]| StepStatus {
            step,
            state: if open.is_empty() {
                StepState::Complete
            } else {
                StepState::Open
            },
            open: open.iter().map(|point| (*point).to_owned()).collect(),
        };
        assert_eq!(
            status(PlanStep::Route, &[]).spoken(),
            "Schritt 1 von 4, Route, vollständig"
        );
        assert_eq!(
            status(PlanStep::Aircraft, &["Kein Flugzeug gewählt"]).spoken(),
            "Schritt 2 von 4, Flugzeug, offen, 1 Punkt"
        );
        assert_eq!(
            status(PlanStep::Briefing, &["Wetter: Hinweis", "NOTAMs: Hinweis"]).spoken(),
            "Schritt 4 von 4, Briefing, offen, 2 Punkte"
        );
    }
}
