//! Die Liste „Briefing“ (BRF-001).
//!
//! Vor „Flug starten“ steht eine Liste mit fünf Zeilen: Daten aktuell,
//! Abstand zum Gelände, Lufträume mit Freigabe oder Auflage, Kraftstoff und
//! Tageslicht. Jede Zeile hat genau einen von vier Zuständen mit Grund, und
//! ein Tipp führt an die Stelle, um die es geht.
//!
//! Die Liste nennt nie ein Gesamturteil. Sie sagt, was der Kern geprüft
//! hat, und ausdrücklich, was er nicht prüfen kann: Was sich nicht prüfen
//! lässt, ist „nicht geprüft“ und nie „in Ordnung“. NOTAMs stehen nicht in
//! der Liste, solange der Kern sie nicht kennt; jeder spätere Meilenstein
//! fügt seine Zeile hinzu.
//!
//! Seit M8 gibt es eine sechste Zeile „Wetter“ (BRF-002): die Flugkategorie
//! am Start, am Ziel zur Ankunft und an den Stationen entlang der Route. Sie
//! ersetzt keine Flugwetterberatung und sagt das in jedem Zustand.
//!
//! Seit M9 gibt es die Zeile „Masse und Schwerpunkt“ (BRF-003). Sie steht
//! nach dem Kraftstoff, weil sie von ihm abhängt. Ohne Beladeblatt, ohne
//! Angabe zur Beladung oder ohne Kraftstoffmenge ist sie „nicht geprüft“.
//!
//! Seit M10 gibt es die Zeile „NOTAMs“ (BRF-004). Sie ist nie „in
//! Ordnung“: Solange nicht nachgewiesen ist, dass die Quelle alle NOTAMs
//! liefert (NTM-002), kann der Kern nicht sagen, dass es keine gibt. Sie
//! ersetzt keine Flugberatung und sagt das in jedem Zustand.

use std::fmt;

use ofd_flight::FuelVerdict;
use ofd_navdata::{CalendarDate, Source};

use crate::daylight::clock_text;
use crate::flightplan::{FilingState, FlightPlanView, StageFlightPlan};
use crate::flights::FlightStatus;
use crate::frequencies::FrequencyRole;
use crate::loading::{LoadingGap, LoadingState};
use crate::moving_map::{DataNotice, OUTDATED_AFTER_DAYS};
use crate::next_zone::contact_line;
use crate::notams::{FlightNotams, NO_NOTAM_BRIEFING, NotamRelevance, NotamView};
use crate::plan::{FuelGap, FuelState, RoutePlan};
use crate::state::DataStatus;
use crate::time::{days_between, german_date};
use crate::weather::{MetarView, TafView, deviation_label};
use crate::wording;
use ofd_wx::FlightCategory;

/// Mehr Lufträume nennt die Zeile nicht beim Namen.
const MAX_NAMED_AIRSPACES: usize = 4;

/// Worum es in einer Zeile geht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BriefingTopic {
    /// Sind die Navigationsdaten geladen und aktuell?
    Data,
    /// Abstand der geplanten Flughöhe zum Gelände.
    Terrain,
    /// Lufträume mit Freigabe oder Auflage in der geplanten Höhe.
    Airspaces,
    /// Reicht der Kraftstoff?
    Fuel,
    /// Liegen Masse und Schwerpunkt im zulässigen Bereich?
    MassBalance,
    /// Liegen Abflug und Ankunft bei Tag?
    Daylight,
    /// Das Wetter am Start, am Ziel und entlang der Route.
    Weather,
    /// Die NOTAMs zu Start, Ziel und Route.
    Notams,
    /// Ist ein Flugplan aufgegeben, und stimmt er noch?
    FlightPlan,
}

impl BriefingTopic {
    /// Die Zeilen in der Reihenfolge der Liste.
    pub const ALL: [Self; 9] = [
        Self::Data,
        Self::Terrain,
        Self::Airspaces,
        Self::Fuel,
        Self::MassBalance,
        Self::Daylight,
        Self::Weather,
        Self::Notams,
        Self::FlightPlan,
    ];

    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Data => "data",
            Self::Terrain => "terrain",
            Self::Airspaces => "airspaces",
            Self::Fuel => "fuel",
            Self::MassBalance => "mass-balance",
            Self::Daylight => "daylight",
            Self::Weather => "weather",
            Self::Notams => "notams",
            Self::FlightPlan => "flight-plan",
        }
    }
}

impl fmt::Display for BriefingTopic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Data => "Daten aktuell",
            Self::Terrain => "Abstand zum Gelände",
            Self::Airspaces => "Lufträume mit Freigabe",
            Self::Fuel => "Kraftstoff",
            Self::MassBalance => "Masse und Schwerpunkt",
            Self::Daylight => "Tageslicht",
            Self::Weather => "Wetter",
            Self::Notams => "NOTAMs",
            Self::FlightPlan => "Flugplan",
        })
    }
}

/// Der Zustand einer Zeile: genau einer von vieren.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BriefingState {
    /// Geprüft und in Ordnung.
    Ok,
    /// Geprüft; der Pilot muss etwas wissen oder tun.
    Notice,
    /// Geprüft; so geht es nicht.
    Problem,
    /// Nicht geprüft, weil eine Angabe oder Daten fehlen.
    NotChecked,
}

impl BriefingState {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Notice => "notice",
            Self::Problem => "problem",
            Self::NotChecked => "not-checked",
        }
    }
}

impl fmt::Display for BriefingState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ok => "in Ordnung",
            Self::Notice => "Hinweis",
            Self::Problem => "Problem",
            Self::NotChecked => "nicht geprüft",
        })
    }
}

/// Wohin ein Tipp auf die Zeile führt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BriefingTarget {
    /// Der Bildschirm „Daten“.
    Data,
    /// Das Vertikalprofil.
    Profile,
    /// Die Eingabe der Flughöhe.
    Altitude,
    /// Ein Luftraum auf der Karte.
    Airspace {
        /// Die Quelle.
        source: Source,
        /// Kennung des Datensatzes.
        record_id: String,
    },
    /// Die Eingabe des Kraftstoffs an Bord.
    Fuel,
    /// Die Beladung des Flugs.
    Loading,
    /// Die Auswahl des Flugzeugs.
    Aircraft,
    /// Die Eingabe der Abflugzeit.
    Departure,
    /// Die Route.
    Route,
    /// Das Wetter am Zielplatz, ohne Zielplatz am Startplatz.
    Weather,
    /// Die NOTAMs zum Flug.
    Notams,
    /// Der Flugplan zum Flug.
    FlightPlan,
}

/// Eine Zeile der Liste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BriefingRow {
    /// Worum es geht.
    pub topic: BriefingTopic,
    /// Der Zustand.
    pub state: BriefingState,
    /// Der Grund, in einem Satz.
    pub reason: String,
    /// Wohin ein Tipp führt.
    pub target: BriefingTarget,
}

/// Die Liste „Briefing“: eine Zeile je Thema, in fester Reihenfolge.
/// Ein Gesamturteil hat sie nicht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Briefing {
    /// Die Zeilen.
    pub rows: Vec<BriefingRow>,
}

/// Was der Kern für die Liste weiß.
pub(crate) struct BriefingInputs<'a> {
    /// Die Route mit allem, was dazu gerechnet ist.
    pub plan: Option<&'a RoutePlan>,
    /// Herkunft der geladenen Navigationsdaten.
    pub nav: Option<&'a DataStatus>,
    /// Hinweise zu den Paketen auf dem Gerät.
    pub notices: &'a [DataNotice],
    /// Seit so vielen Tagen konnte die App nicht nach neueren Daten sehen,
    /// wenn es mehr als eine Woche ist (APP-008).
    pub unchecked_days: Option<i64>,
    /// Heute.
    pub today: CalendarDate,
    /// Ob ein Geländepaket geladen ist.
    pub has_terrain: bool,
    /// Der offene Flug.
    pub flight: &'a FlightStatus,
    /// Sekunden östlich von UTC für Uhrzeiten als Ortszeit.
    pub local_offset_s: Option<i32>,
    /// Das Wetter zur Route.
    pub weather: WeatherInputs,
    /// Die NOTAMs zum Flug.
    pub notams: FlightNotams,
    /// Der Flugplan zum Flug.
    pub flight_plan: FlightPlanView,
}

/// Was der Kern vom Wetter zur Route weiß.
#[derive(Debug, Clone, Default)]
pub(crate) struct WeatherInputs {
    /// Ob überhaupt METAR geladen sind.
    pub loaded: bool,
    /// Das METAR am Startplatz oder der Station, die ihm am nächsten liegt.
    pub departure: Option<MetarView>,
    /// Das METAR am Ziel oder der Station, die ihm am nächsten liegt.
    pub destination: Option<MetarView>,
    /// Der TAF am Ziel, gelesen für die Ankunftszeit, wenn es eine gibt.
    pub arrival: Option<TafView>,
    /// Ob die Ankunftszeit bekannt ist: Abflugzeit und Navlog.
    pub arrival_known: bool,
    /// Die METAR der Stationen entlang der Route, ohne die beiden oben.
    pub en_route: Vec<MetarView>,
}

fn row(
    topic: BriefingTopic,
    state: BriefingState,
    reason: impl Into<String>,
    target: BriefingTarget,
) -> BriefingRow {
    BriefingRow {
        topic,
        state,
        reason: reason.into(),
        target,
    }
}

fn feet(value: f64) -> String {
    format!("{:.0} ft", (value / 10.0).round() * 10.0)
}

fn liters(value: f64) -> String {
    format!("{value:.0} l")
}

fn hours_minutes(time: std::time::Duration) -> String {
    let minutes = time.as_secs() / 60;
    format!("{}:{:02} h", minutes / 60, minutes % 60)
}

fn nautical_miles(value: f64) -> String {
    format!("{value:.0} NM")
}

fn data_row(inputs: &BriefingInputs<'_>) -> BriefingRow {
    use BriefingState::{Notice, Ok, Problem};
    let topic = BriefingTopic::Data;
    let Some(nav) = inputs.nav else {
        return row(
            topic,
            Problem,
            "Keine Navigationsdaten geladen",
            BriefingTarget::Data,
        );
    };
    // Ein abgelehntes Paket ist ein Problem: Die App rechnet dann mit
    // anderen Daten, als auf dem Gerät liegen sollten.
    if let Some(rejected) = inputs
        .notices
        .iter()
        .find(|notice| matches!(notice, DataNotice::Rejected { .. }))
    {
        return row(topic, Problem, rejected.to_string(), BriefingTarget::Data);
    }
    let names: Vec<&str> = nav
        .sources
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    let as_of = nav.oldest_data();
    let age = as_of.map(|as_of| days_between(as_of, inputs.today));
    let mut stand = format!("Luftfahrtdaten: {}", names.join(", "));
    if let (Some(as_of), Some(age)) = (as_of, age) {
        stand.push_str(&format!(", Stand {}", german_date(as_of)));
        stand.push_str(&match age {
            0 => " (von heute)".to_owned(),
            1 => " (1 Tag alt)".to_owned(),
            days => format!(" ({days} Tage alt)"),
        });
    }
    // Sieht die App selbst nach neueren Daten und kam lange nicht durch,
    // sagt die Zeile es: Der Stand kann dann älter sein, als er sein müsste.
    let unchecked = inputs
        .unchecked_days
        .map(|days| format!("Seit {days} Tagen nicht nach neueren Daten gesehen"));
    if age.is_some_and(|days| days > OUTDATED_AFTER_DAYS) {
        let mut text = format!("{stand}: älter als ein AIRAC-Zyklus");
        if let Some(unchecked) = &unchecked {
            text.push_str(&format!(". {unchecked}"));
        }
        return row(topic, Notice, text, BriefingTarget::Data);
    }
    if let Some(unchecked) = unchecked {
        return row(
            topic,
            Notice,
            format!("{stand}. {unchecked}"),
            BriefingTarget::Data,
        );
    }
    if let Some(notice) = inputs.notices.first() {
        return row(
            topic,
            Notice,
            format!("{stand}. {notice}"),
            BriefingTarget::Data,
        );
    }
    row(topic, Ok, stand, BriefingTarget::Data)
}

fn terrain_row(inputs: &BriefingInputs<'_>) -> BriefingRow {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    let topic = BriefingTopic::Terrain;
    let Some(plan) = inputs.plan else {
        return row(topic, NotChecked, "Keine Route", BriefingTarget::Route);
    };
    if !inputs.has_terrain {
        return row(
            topic,
            NotChecked,
            "Kein Geländepaket geladen",
            BriefingTarget::Data,
        );
    }
    if plan.cruise.is_none() {
        return row(
            topic,
            NotChecked,
            "Keine Flughöhe geplant",
            BriefingTarget::Altitude,
        );
    }
    let Some(clearance) = plan.terrain.as_ref().and_then(|terrain| terrain.clearance) else {
        return row(
            topic,
            NotChecked,
            "Die Geländedatei deckt die Route nicht ab",
            BriefingTarget::Profile,
        );
    };
    let closest = format!(
        "Geringster Abstand {} bei {}",
        feet(clearance.clearance.as_ft()),
        nautical_miles(clearance.at.distance.as_nm())
    );
    let without_obstacles = "Hindernisse sind nicht berücksichtigt";
    if clearance.below_minimum {
        return row(
            topic,
            Problem,
            format!(
                "{closest}: weniger als {:.0} ft über dem Gelände. {without_obstacles}",
                ofd_alerts::MIN_TERRAIN_CLEARANCE_FT
            ),
            BriefingTarget::Profile,
        );
    }
    if clearance.without_data.as_nm() > 0.05 {
        return row(
            topic,
            Notice,
            format!(
                "{closest}; für {} der Route fehlen Geländedaten. {without_obstacles}",
                nautical_miles(clearance.without_data.as_nm())
            ),
            BriefingTarget::Profile,
        );
    }
    row(
        topic,
        Ok,
        format!("{closest}. {without_obstacles}"),
        BriefingTarget::Profile,
    )
}

fn airspaces_row(inputs: &BriefingInputs<'_>) -> BriefingRow {
    use BriefingState::{NotChecked, Notice, Ok};
    let topic = BriefingTopic::Airspaces;
    let Some(plan) = inputs.plan else {
        return row(topic, NotChecked, "Keine Route", BriefingTarget::Route);
    };
    let zones: Vec<_> = plan
        .frequencies
        .iter()
        .filter(|entry| entry.role == FrequencyRole::Airspace)
        .collect();
    if plan.cruise.is_none() {
        return row(
            topic,
            NotChecked,
            format!(
                "Keine Flughöhe geplant; seitlich kreuzt die Route {} mit Freigabe oder Auflage",
                match zones.len() {
                    1 => "einen Luftraum".to_owned(),
                    count => format!("{count} Lufträume"),
                }
            ),
            BriefingTarget::Altitude,
        );
    }
    let Some(first) = zones.first() else {
        return row(
            topic,
            Ok,
            "Kein Luftraum mit Freigabe oder Auflage in der geplanten Höhe",
            BriefingTarget::Route,
        );
    };
    let mut named: Vec<String> = zones
        .iter()
        .take(MAX_NAMED_AIRSPACES)
        .map(|entry| match &entry.contact {
            Some(contact) => format!("{} ({})", entry.title, contact_line(contact)),
            None => format!("{} (Frequenz nicht in den Daten)", entry.title),
        })
        .collect();
    if zones.len() > MAX_NAMED_AIRSPACES {
        named.push(format!("und {} weitere", zones.len() - MAX_NAMED_AIRSPACES));
    }
    row(
        topic,
        Notice,
        format!(
            "{} mit Freigabe oder Auflage in der geplanten Höhe: {}",
            match zones.len() {
                1 => "Ein Luftraum".to_owned(),
                count => format!("{count} Lufträume"),
            },
            named.join(", ")
        ),
        BriefingTarget::Airspace {
            source: first.origin.source,
            record_id: first.origin.record_id.clone(),
        },
    )
}

fn fuel_row(inputs: &BriefingInputs<'_>) -> BriefingRow {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    let topic = BriefingTopic::Fuel;
    let Some(plan) = inputs.plan else {
        return row(topic, NotChecked, "Keine Route", BriefingTarget::Route);
    };
    let aircraft = inputs.flight.aircraft.as_ref();
    match &plan.fuel {
        FuelState::NotAssessed(gap) => {
            let (reason, target) = match (gap, aircraft) {
                (_, None) => ("Kein Flugzeug gewählt".to_owned(), BriefingTarget::Aircraft),
                (FuelGap::NoNavlog, Some(aircraft)) if aircraft.profile.cruise_speed.is_none() => (
                    "Das Flugzeug nennt keine Reisegeschwindigkeit".to_owned(),
                    BriefingTarget::Aircraft,
                ),
                (FuelGap::NoNavlog, Some(_)) => (
                    "Kein Navlog: Mit dem angegebenen Wind lässt sich die Route nicht fliegen"
                        .to_owned(),
                    BriefingTarget::Route,
                ),
                (FuelGap::NoFuelFlow, Some(_)) => (
                    "Das Flugzeug nennt keinen Verbrauch".to_owned(),
                    BriefingTarget::Aircraft,
                ),
                (FuelGap::NoAmount, Some(_)) => (
                    "Kraftstoff an Bord nicht angegeben, und das Flugzeug nennt keinen Tankinhalt"
                        .to_owned(),
                    BriefingTarget::Fuel,
                ),
            };
            row(topic, NotChecked, reason, target)
        }
        FuelState::Rejected(err) => {
            let mut reason = err.to_string();
            if let Some(first) = reason.get(..1) {
                reason = first.to_uppercase() + reason.get(1..).unwrap_or_default();
            }
            row(topic, Problem, reason, BriefingTarget::Fuel)
        }
        FuelState::Assessed(fuel) => {
            let rest = format!(
                "Rest bei der Landung {} ({})",
                liters(fuel.at_landing.as_liters()),
                hours_minutes(fuel.time_at_landing)
            );
            let calculated = match (fuel.taxi.is_some(), fuel.includes_climb) {
                (true, true) => "gerechnet, mit Rollen und Steigflug",
                (true, false) => "gerechnet, mit Rollen, ohne Steigflug",
                (false, true) => "gerechnet, mit Steigflug, ohne Rollen",
                (false, false) => "gerechnet, ohne Rollen und Steigflug",
            };
            match fuel.verdict {
                FuelVerdict::Insufficient { missing } => row(
                    topic,
                    Problem,
                    format!(
                        "{}: Bis zum Ziel fehlen {}, mit Reserve {}",
                        wording::FUEL_INSUFFICIENT,
                        liters(missing.as_liters().ceil()),
                        liters(fuel.short_of_reserve.as_liters().ceil())
                    ),
                    BriefingTarget::Fuel,
                ),
                FuelVerdict::IntoReserve { .. } => row(
                    topic,
                    Notice,
                    format!(
                        "{}: {rest}, für die volle Reserve fehlen {}",
                        wording::FUEL_RESERVE_USED,
                        liters(fuel.short_of_reserve.as_liters().ceil())
                    ),
                    BriefingTarget::Fuel,
                ),
                // Mit einem angenommenen vollen Tank ist nicht geprüft, was
                // wirklich an Bord ist.
                FuelVerdict::Sufficient if fuel.assumed_full => row(
                    topic,
                    Notice,
                    format!(
                        "{} mit vollem Tank ({}): {rest}. Was an Bord ist, ist nicht \
                         angegeben",
                        wording::FUEL_RESERVE_KEPT,
                        liters(fuel.on_board.as_liters())
                    ),
                    BriefingTarget::Fuel,
                ),
                FuelVerdict::Sufficient => row(
                    topic,
                    Ok,
                    format!("{}: {rest}, {calculated}", wording::FUEL_RESERVE_KEPT),
                    BriefingTarget::Fuel,
                ),
            }
        }
    }
}

/// Schreibt den ersten Buchstaben groß.
fn capitalized(text: &str) -> String {
    let mut chars = text.chars();
    chars.next().map_or_else(String::new, |first| {
        first.to_uppercase().collect::<String>() + chars.as_str()
    })
}

fn mass_balance_row(inputs: &BriefingInputs<'_>) -> BriefingRow {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    let topic = BriefingTopic::MassBalance;
    let report = match &inputs.flight.loading {
        LoadingState::NotAssessed(gap) => {
            let target = match gap {
                LoadingGap::NoAircraft | LoadingGap::NoLoadSheet | LoadingGap::NoFuelArm => {
                    BriefingTarget::Aircraft
                }
                LoadingGap::NoLoading => BriefingTarget::Loading,
                LoadingGap::NoFuelAmount | LoadingGap::MoreFuelThanTank => BriefingTarget::Fuel,
            };
            return row(topic, NotChecked, capitalized(&gap.to_string()), target);
        }
        LoadingState::Assessed(report) => report,
    };
    let problems = report.problems();
    if !problems.is_empty() {
        return row(topic, Problem, problems.join(". "), BriefingTarget::Loading);
    }
    let sheet = &report.sheet;
    let result = &report.result;
    let point = |label: &str, point: &ofd_flight::LoadPoint| {
        if result.cg_checked {
            format!(
                "{label} {}, Schwerpunkt {}",
                sheet.mass_unit.text(point.mass),
                sheet.arm_unit.text(point.arm)
            )
        } else {
            format!("{label} {}", sheet.mass_unit.text(point.mass))
        }
    };
    let mut values = vec![point("Abflug", &result.takeoff)];
    if let Some(landing) = &result.landing {
        values.push(point("Landung", landing));
    }
    let values = values.join("; ");
    let notices = report.notices();
    if notices.is_empty() {
        row(
            topic,
            Ok,
            format!("Im zulässigen Bereich: {values}"),
            BriefingTarget::Loading,
        )
    } else {
        row(
            topic,
            Notice,
            format!("{values}. {}", notices.join(". ")),
            BriefingTarget::Loading,
        )
    }
}

fn daylight_row(inputs: &BriefingInputs<'_>) -> BriefingRow {
    use BriefingState::{NotChecked, Notice, Ok};
    let topic = BriefingTopic::Daylight;
    let Some(plan) = inputs.plan else {
        return row(topic, NotChecked, "Keine Route", BriefingTarget::Route);
    };
    if inputs.flight.setup.departure.is_none() {
        return row(
            topic,
            NotChecked,
            "Keine Abflugzeit angegeben",
            BriefingTarget::Departure,
        );
    }
    let Some(daylight) = &plan.daylight else {
        return row(
            topic,
            NotChecked,
            "Ohne Navlog keine Ankunftszeit",
            BriefingTarget::Aircraft,
        );
    };
    let notices = daylight.notices(inputs.local_offset_s);
    if notices.is_empty() {
        row(
            topic,
            Ok,
            daylight.summary(inputs.local_offset_s),
            BriefingTarget::Departure,
        )
    } else {
        row(topic, Notice, notices.join(". "), BriefingTarget::Departure)
    }
}

/// Der Satz, der in jedem Zustand der Zeile „Wetter“ steht.
pub const NO_WEATHER_BRIEFING: &str = "Ersetzt keine Flugwetterberatung";

/// Eine Station mit Entfernung, wenn es nicht die des Platzes ist.
fn station_text(view: &MetarView) -> String {
    match view.origin.distance {
        Some(distance) => format!(
            "{} ({} entfernt)",
            view.origin.station,
            nautical_miles(distance.as_nm())
        ),
        None => view.origin.station.clone(),
    }
}

fn category_text(category: Option<FlightCategory>) -> &'static str {
    category.map_or("Flugkategorie nicht bestimmbar", FlightCategory::code)
}

/// Die Zeile „Wetter“ (BRF-002).
///
/// Beurteilt wird nach der Flugkategorie der FAA aus Sicht und
/// Hauptwolkenuntergrenze: am Start und am Ziel aus dem METAR, am Ziel zur
/// Ankunft aus dem TAF, dazwischen aus den METAR der Stationen entlang der
/// Route. „In Ordnung“ steht nur da, wenn alles davon vorliegt, aktuell ist
/// und VFR meldet. IFR oder LIFR irgendwo ist ein Problem, MVFR ein Hinweis.
/// Fehlt ein Teil, ist es höchstens ein Hinweis, der sagt, was fehlt.
fn weather_row(inputs: &BriefingInputs<'_>) -> BriefingRow {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    let topic = BriefingTopic::Weather;
    let done = |state, reason: String| {
        row(
            topic,
            state,
            format!("{reason}. {NO_WEATHER_BRIEFING}"),
            BriefingTarget::Weather,
        )
    };
    if inputs.plan.is_none() {
        return row(
            topic,
            NotChecked,
            format!("Keine Route. {NO_WEATHER_BRIEFING}"),
            BriefingTarget::Route,
        );
    }
    let weather = &inputs.weather;
    if !weather.loaded {
        return done(NotChecked, "Kein Wetter geladen".to_owned());
    }
    let current = |view: &&MetarView| !view.stale;
    let reports: Vec<&MetarView> = weather
        .departure
        .iter()
        .chain(weather.destination.iter())
        .chain(weather.en_route.iter())
        .collect();
    if reports.is_empty() {
        return done(
            NotChecked,
            "Keine Wetterstation in der Nähe der Route".to_owned(),
        );
    }
    if !reports.iter().any(current) {
        return done(
            NotChecked,
            "Das geladene Wetter ist veraltet: Alle Meldungen an der Route sind älter als \
             90 Minuten"
                .to_owned(),
        );
    }

    let mut parts = Vec::new();
    let mut categories: Vec<Option<FlightCategory>> = Vec::new();
    let mut incomplete = false;
    let mut place = |title: &str, view: Option<&MetarView>| match view {
        Some(view) if !view.stale => {
            categories.push(view.category);
            format!(
                "{title} {}: {}",
                station_text(view),
                category_text(view.category)
            )
        }
        Some(view) => {
            incomplete = true;
            format!("{title} {}: Meldung veraltet", station_text(view))
        }
        None => {
            incomplete = true;
            format!("{title}: keine Station in der Nähe")
        }
    };
    parts.push(place("Start", weather.departure.as_ref()));
    let mut destination = place("Ziel", weather.destination.as_ref());

    // Die Vorhersage zur Ankunft.
    let forecast = weather
        .arrival
        .as_ref()
        .and_then(|taf| Some((taf, taf.forecast.as_ref()?)));
    match (forecast, weather.arrival_known) {
        (Some((taf, forecast)), true) => {
            categories.push(forecast.prevailing_category);
            let mut text = format!(
                ", zur Ankunft {} laut TAF {} {}",
                clock_text(forecast.at, inputs.local_offset_s),
                taf.origin.station,
                category_text(forecast.prevailing_category)
            );
            for (_, category) in &forecast.becoming {
                categories.push(*category);
                text.push_str(&format!(", wird {}", category_text(*category)));
            }
            for deviation in &forecast.deviations {
                categories.push(deviation.category);
                let how = deviation_label(deviation.kind, deviation.probability);
                text.push_str(&format!(", {how} {}", category_text(deviation.category)));
            }
            destination.push_str(&text);
        }
        (_, false) => {
            incomplete = true;
            destination.push_str(", Vorhersage zur Ankunft nicht geprüft: keine Ankunftszeit");
        }
        (None, true) => {
            incomplete = true;
            destination.push_str(", keine Vorhersage zur Ankunftszeit");
        }
    }
    parts.push(destination);

    let along: Vec<&MetarView> = weather.en_route.iter().filter(current).collect();
    if let Some(worst) = along.iter().max_by_key(|view| view.category) {
        categories.extend(along.iter().map(|view| view.category));
        parts.push(format!(
            "Entlang der Route {}, schlechteste {} ({})",
            match along.len() {
                1 => "eine Station".to_owned(),
                count => format!("{count} Stationen"),
            },
            category_text(worst.category),
            worst.origin.station
        ));
    }

    let undetermined = categories.iter().any(Option::is_none);
    let state = match categories.iter().flatten().max() {
        Some(FlightCategory::Ifr | FlightCategory::Lifr) => Problem,
        Some(FlightCategory::Mvfr) => Notice,
        Some(FlightCategory::Vfr) if !incomplete && !undetermined => Ok,
        _ => Notice,
    };
    done(state, parts.join(". "))
}

/// Stellt die Liste zusammen.
/// Die Zeile „NOTAMs“ (BRF-004).
fn notam_row(inputs: &BriefingInputs<'_>) -> BriefingRow {
    use BriefingState::{NotChecked, Notice, Problem};
    let topic = BriefingTopic::Notams;
    if inputs.plan.is_none() {
        return row(
            topic,
            NotChecked,
            format!("Keine Route. {NO_NOTAM_BRIEFING}"),
            BriefingTarget::Route,
        );
    }
    let notams = &inputs.notams;
    let source = notams.status.label();
    let done = |state, reason: String| {
        row(
            topic,
            state,
            format!("{reason}. {NO_NOTAM_BRIEFING}"),
            BriefingTarget::Notams,
        )
    };
    if notams.status.origin.is_none() {
        return done(NotChecked, source);
    }
    if notams.status.stale {
        return done(
            NotChecked,
            format!("Die geladenen NOTAMs sind veraltet: {source}"),
        );
    }

    let major: Vec<&NotamView> = notams.notams.iter().filter(|view| !view.minor()).collect();
    let minor = notams.notams.len() - major.len();
    let count = |relevance: NotamRelevance| {
        major
            .iter()
            .filter(|view| view.relevance == relevance)
            .count()
    };
    let parts: Vec<String> = [
        ("Start", NotamRelevance::Departure),
        ("Ziel", NotamRelevance::Destination),
        ("Flugplätze der Route", NotamRelevance::Aerodrome),
        ("entlang der Route", NotamRelevance::EnRoute),
        ("gebietsweit", NotamRelevance::Fir),
    ]
    .into_iter()
    .filter_map(|(title, relevance)| match count(relevance) {
        0 => None,
        found => Some(format!("{title} {found}")),
    })
    .collect();
    let crossed: Vec<String> = major
        .iter()
        .filter(|view| view.restricted && view.crosses_route)
        .map(|view| match view.areas.first() {
            Some(area) => format!("{area} ({})", view.id),
            None => view.id.clone(),
        })
        .collect();

    let mut reason = match (crossed.as_slice(), major.len()) {
        ([], 0) => "Keine NOTAMs zu Start, Ziel und Route gefunden; ob die Quelle alle NOTAMs \
                    liefert, ist nicht nachgewiesen"
            .to_owned(),
        ([], 1) => format!("1 NOTAM zum Flug: {}", parts.join(", ")),
        ([], found) => format!("{found} NOTAMs zum Flug: {}", parts.join(", ")),
        (areas, found) => format!(
            "Die Route führt durch ein per NOTAM gemeldetes Sperr- oder Beschränkungsgebiet: \
             {}. {found} NOTAMs zum Flug: {}",
            areas.join(", "),
            parts.join(", ")
        ),
    };
    if minor > 0 {
        reason.push_str(&format!(
            ", dazu {minor}, die voraussichtlich nicht betreffen"
        ));
    }
    if !notams.planned {
        reason.push_str(". Ohne Abflugzeit für die nächsten 24 Stunden geprüft");
    }
    reason.push_str(&format!(". {source}"));
    done(if crossed.is_empty() { Notice } else { Problem }, reason)
}

/// Die Zeile „Flugplan“ (BRF-005). „In Ordnung“ steht sie nur, wenn der
/// Pilot zu jeder Etappe festgehalten hat, dass der Flugplan aufgegeben und
/// bestätigt ist, und der Flug seitdem nicht geändert wurde. Ob ein Flugplan
/// nötig ist, entscheidet der Pilot; die App sagt nur, was sie sieht: Flug
/// über die Grenze, Flug bei Nacht.
fn flight_plan_row(inputs: &BriefingInputs<'_>) -> BriefingRow {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    let topic = BriefingTopic::FlightPlan;
    let target = BriefingTarget::FlightPlan;
    let view = &inputs.flight_plan;
    if view.stages.is_empty() {
        return row(topic, NotChecked, "Keine Route", BriefingTarget::Route);
    }
    let several = view.stages.len() > 1;
    let named = |stage: &StageFlightPlan, text: String| {
        if several {
            format!(
                "Etappe {} ({} → {}): {text}",
                stage.stage + 1,
                stage.from,
                stage.to
            )
        } else {
            text
        }
    };
    let changed: Vec<String> = view
        .stages
        .iter()
        .filter(|stage| matches!(stage.filing, FilingState::ChangedSinceFiling { .. }))
        .map(|stage| named(stage, stage.filing.text()))
        .collect();
    if !changed.is_empty() {
        return row(topic, Problem, changed.join(". "), target);
    }
    let open: Vec<&StageFlightPlan> = view
        .stages
        .iter()
        .filter(|stage| stage.filing == FilingState::NotFiled)
        .collect();
    if open.len() == view.stages.len() {
        let duty = view
            .hints
            .iter()
            .take(usize::from(view.required))
            .cloned()
            .collect::<Vec<_>>();
        return match duty.first() {
            Some(duty) => row(
                topic,
                Notice,
                format!("Kein Flugplan aufgegeben. {duty}"),
                target,
            ),
            None => row(
                topic,
                NotChecked,
                "Kein Flugplan aufgegeben. Nötig ist einer unter anderem über die Grenze und \
                 bei Nacht; das entscheidet der Pilot",
                target,
            ),
        };
    }
    if let Some(stage) = open.first() {
        return row(
            topic,
            Notice,
            named(stage, "Flugplan nicht aufgegeben".to_owned()),
            target,
        );
    }
    let waiting = view
        .stages
        .iter()
        .find(|stage| matches!(stage.filing, FilingState::Filed { .. }));
    match (waiting, view.stages.first()) {
        (Some(stage), _) => row(topic, Notice, named(stage, stage.filing.text()), target),
        (None, Some(stage)) if !several => row(topic, Ok, stage.filing.text(), target),
        _ => row(
            topic,
            Ok,
            format!("{} Flugpläne aufgegeben und bestätigt", view.stages.len()),
            target,
        ),
    }
}

pub(crate) fn briefing(inputs: &BriefingInputs<'_>) -> Briefing {
    Briefing {
        rows: vec![
            data_row(inputs),
            terrain_row(inputs),
            airspaces_row(inputs),
            fuel_row(inputs),
            mass_balance_row(inputs),
            daylight_row(inputs),
            weather_row(inputs),
            notam_row(inputs),
            flight_plan_row(inputs),
        ],
    }
}
