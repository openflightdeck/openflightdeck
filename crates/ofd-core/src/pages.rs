//! Listen und Seiten (UX-020, UX-021): der dritte Schritt des Umbaus der
//! Bedienung nach `docs/bedienung-c3.md`.
//!
//! Flüge, Flugzeuge, Flugzeug, Beladeblatt, Checkliste, Logbuch, Eintrag,
//! Einstellungen, NOTAM und Flugplan sind Seiten im Aufbau der Seite
//! Planung: Überschrift links, davor „Zurück“, rechts oben „Menü“, die
//! wichtigste Aktion unten rechts. Welche Seite offen ist, hält der Kern
//! als Stapel ([`PageStack`]); die Oberfläche zeichnet ihn und entscheidet
//! nichts selbst. Was eine Seite im Kopf und unten rechts zeigt, steht hier
//! als Tabelle ([`PageKind`]).
//!
//! Was sich mit einer Zeile einer Liste tun lässt, steht ebenfalls hier
//! ([`RowOffer`]): die Hauptaktion als Knopf mit Wort, der Rest hinter
//! einem Knopf mit drei Punkten, Löschen mit Rückfrage. Wischen ist in der
//! Oberfläche eine Abkürzung zu denselben Aktionen und nie der einzige Weg.
//!
//! Die Nachbereitung ist die Seite ihres Bereichs wie die Planung die
//! ihre ([`DebriefPage`]): die Zahlen des letzten Flugs in einem Feld wie
//! das Ergebnis der Planung, darunter die Uhrzeiten, der Eintrag im Logbuch
//! und was daran offen ist.

use crate::briefing::BriefingState;
use crate::command::CoreError;
use crate::daylight::clock_text;
use crate::flights::{AircraftId, ChecklistId, FlightEntry, StoredAircraft};
use crate::logbook::{LogEntry, LogEntryId};
use crate::phase::FlightReport;
use crate::plan_page::{PlanView, ResultCell, ResultTone, distance_value, hours_minutes, missing};
use crate::time::german_date;
use crate::wording;

/// Ein Abschnitt der Einstellungen. Die Reihenfolge ist fest
/// ([`SettingsSection::ALL`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsSection {
    /// Pakete auf dem Gerät und auf der Ablage, mit Stand und Alter.
    Data,
    /// Quellen und Abruf von Wetter, Höhenwind und NOTAM.
    Weather,
    /// Der Empfänger für den Verkehr.
    Traffic,
    /// Schwellen und Ton der Luftraumwarnungen.
    Alerts,
    /// Die Namensnennungen im Wortlaut.
    Sources,
    /// Version und Stand der App.
    About,
}

impl SettingsSection {
    /// Die Abschnitte in der Reihenfolge, in der sie auf der Seite stehen.
    ///
    /// Einen Abschnitt „Simulation“ gibt es seit UX-040 nicht mehr: Sie
    /// startet im Briefing, und die Meldung hält sie an und beendet sie.
    pub const ALL: [Self; 6] = [
        Self::Data,
        Self::Weather,
        Self::Traffic,
        Self::Alerts,
        Self::Sources,
        Self::About,
    ];

    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Data => "data",
            Self::Weather => "weather",
            Self::Traffic => "traffic",
            Self::Alerts => "alerts",
            Self::Sources => "sources",
            Self::About => "about",
        }
    }

    /// Der Abschnitt zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|section| section.code() == code)
    }

    /// Die Überschrift des Abschnitts.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Data => wording::SETTINGS_DATA,
            Self::Weather => wording::SETTINGS_WEATHER,
            Self::Traffic => wording::SETTINGS_TRAFFIC,
            Self::Alerts => wording::SETTINGS_ALERTS,
            Self::Sources => wording::SETTINGS_SOURCES,
            Self::About => wording::SETTINGS_ABOUT,
        }
    }
}

/// Eine Seite, die über einem Bereich liegt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    /// Die Liste der Flüge.
    Flights,
    /// Die Liste der Flugzeuge.
    Aircraft,
    /// Die Angaben eines Flugzeugs; ohne Kennung ein neues.
    AircraftEdit {
        /// Das Flugzeug, das geändert wird.
        aircraft: Option<AircraftId>,
    },
    /// Das Beladeblatt des Flugzeugs, dessen Angaben auf der Seite darunter
    /// offen sind.
    LoadSheet,
    /// Name, Art und Punkte einer Checkliste; ohne Kennung eine neue.
    ChecklistEdit {
        /// Das Flugzeug, zu dem sie gehört.
        aircraft: AircraftId,
        /// Die Checkliste, die geändert wird.
        checklist: Option<ChecklistId>,
    },
    /// Das Logbuch.
    Logbook,
    /// Ein Flug des Logbuchs.
    LogEntry {
        /// Der Eintrag.
        entry: LogEntryId,
    },
    /// Die Einstellungen, auf Wunsch bei einem Abschnitt.
    Settings {
        /// Der Abschnitt, bei dem die Seite beginnt.
        section: Option<SettingsSection>,
    },
    /// Die NOTAM zum offenen Flug.
    Notams,
    /// Der Flugplan zum offenen Flug.
    FlightPlan,
}

impl Page {
    /// Die Art der Seite: Sie bestimmt Kopf und Hauptaktion.
    #[must_use]
    pub fn kind(self) -> PageKind {
        match self {
            Self::Flights => PageKind::Flights,
            Self::Aircraft => PageKind::Aircraft,
            Self::AircraftEdit { .. } => PageKind::AircraftEdit,
            Self::LoadSheet => PageKind::LoadSheet,
            Self::ChecklistEdit { .. } => PageKind::ChecklistEdit,
            Self::Logbook => PageKind::Logbook,
            Self::LogEntry { .. } => PageKind::LogEntry,
            Self::Settings { .. } => PageKind::Settings,
            Self::Notams => PageKind::Notams,
            Self::FlightPlan => PageKind::FlightPlan,
        }
    }
}

/// Die Arten von Seiten mit dem, was sie im Kopf und unten rechts zeigen
/// (UX-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageKind {
    /// Die Liste der Flüge.
    Flights,
    /// Die Liste der Flugzeuge.
    Aircraft,
    /// Die Angaben eines Flugzeugs.
    AircraftEdit,
    /// Das Beladeblatt eines Flugzeugs.
    LoadSheet,
    /// Eine Checkliste eines Flugzeugs.
    ChecklistEdit,
    /// Das Logbuch.
    Logbook,
    /// Ein Flug des Logbuchs.
    LogEntry,
    /// Die Einstellungen.
    Settings,
    /// Die NOTAM zum Flug.
    Notams,
    /// Der Flugplan zum Flug.
    FlightPlan,
    /// Die Nachbereitung: die Seite ihres Bereichs.
    Debrief,
}

impl PageKind {
    /// Alle Arten, in der Reihenfolge der Tabelle in
    /// `docs/bedienung-c3.md`.
    pub const ALL: [Self; 11] = [
        Self::Flights,
        Self::Aircraft,
        Self::AircraftEdit,
        Self::LoadSheet,
        Self::ChecklistEdit,
        Self::Logbook,
        Self::LogEntry,
        Self::Settings,
        Self::Notams,
        Self::FlightPlan,
        Self::Debrief,
    ];

    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Flights => "flights",
            Self::Aircraft => "aircraft",
            Self::AircraftEdit => "aircraft-edit",
            Self::LoadSheet => "load-sheet",
            Self::ChecklistEdit => "checklist-edit",
            Self::Logbook => "logbook",
            Self::LogEntry => "log-entry",
            Self::Settings => "settings",
            Self::Notams => "notams",
            Self::FlightPlan => "flight-plan",
            Self::Debrief => "debrief",
        }
    }

    /// Die Überschrift: ein Substantiv.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Flights => wording::FLIGHTS,
            Self::Aircraft => wording::AIRCRAFT,
            Self::AircraftEdit => wording::PAGE_AIRCRAFT,
            Self::LoadSheet => wording::PAGE_LOAD_SHEET,
            Self::ChecklistEdit => wording::PAGE_CHECKLIST,
            Self::Logbook => wording::LOGBOOK,
            Self::LogEntry => wording::PAGE_LOG_ENTRY,
            Self::Settings => wording::SETTINGS,
            Self::Notams => wording::PAGE_NOTAMS,
            Self::FlightPlan => wording::PAGE_FLIGHT_PLAN,
            Self::Debrief => wording::PHASE_DEBRIEF,
        }
    }

    /// Die Beschriftung des Knopfs unten rechts. Die Einstellungen haben
    /// keinen: Dort wirkt jeder Schalter sofort. Die Nachbereitung nennt
    /// ihren mit dem Flug ([`DebriefPage::primary`]).
    #[must_use]
    pub fn primary(self) -> Option<&'static str> {
        match self {
            Self::Flights => Some(wording::NEW_FLIGHT),
            Self::Aircraft => Some(wording::NEW_AIRCRAFT),
            Self::AircraftEdit | Self::ChecklistEdit | Self::LogEntry => Some(wording::SAVE),
            Self::LoadSheet => Some(wording::APPLY),
            Self::Logbook => Some(wording::SHARE),
            Self::Notams => Some(wording::RELOAD),
            Self::FlightPlan => Some(wording::COPY_MESSAGE),
            Self::Settings | Self::Debrief => None,
        }
    }

    /// Ob links neben der Überschrift „Zurück“ steht. Die Nachbereitung
    /// ist die Seite ihres Bereichs; von ihr führt nichts zurück.
    #[must_use]
    pub fn has_back(self) -> bool {
        self != Self::Debrief
    }

    /// Ob die Seite zum Flugzeug gehört: die Liste der Flugzeuge, die
    /// Angaben eines Flugzeugs, sein Beladeblatt und seine Checklisten. Auf
    /// ihnen wählt und ändert der Pilot, was der Schritt „Flugzeug“ der
    /// Planung braucht.
    #[must_use]
    pub fn of_aircraft(self) -> bool {
        matches!(
            self,
            Self::Aircraft | Self::AircraftEdit | Self::LoadSheet | Self::ChecklistEdit
        )
    }

    /// Ob die Seite für sich steht: Flüge, Flugzeuge, Logbuch,
    /// Einstellungen, NOTAM und Flugplan. Wer eine solche Seite öffnet,
    /// verlässt die Seiten davor; „Zurück“ führt von ihr in den Bereich.
    /// Die übrigen sind Unterseiten und legen sich über die Seite, von der
    /// sie geöffnet wurden.
    #[must_use]
    pub fn stands_alone(self) -> bool {
        matches!(
            self,
            Self::Flights
                | Self::Aircraft
                | Self::Logbook
                | Self::Settings
                | Self::Notams
                | Self::FlightPlan
        )
    }
}

/// Die offenen Seiten: die unterste zuerst, die sichtbare zuletzt. Leer,
/// solange der Bereich selbst zu sehen ist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PageStack {
    pages: Vec<Page>,
}

impl PageStack {
    /// Die Seiten, die unterste zuerst.
    #[must_use]
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// Die sichtbare Seite.
    #[must_use]
    pub fn top(&self) -> Option<Page> {
        self.pages.last().copied()
    }

    /// Öffnet eine Seite. Eine Seite, die für sich steht, ersetzt alle
    /// offenen. Eine Unterseite legt sich über die sichtbare; ist eine
    /// derselben Art schon offen, tritt die neue an ihre Stelle, und was
    /// darüber lag, geht zu. Das Beladeblatt gibt es nur über den Angaben
    /// eines Flugzeugs.
    pub(crate) fn open(&mut self, page: Page) -> Result<(), CoreError> {
        let kind = page.kind();
        if kind.stands_alone() {
            self.pages.clear();
        } else if kind == PageKind::LoadSheet {
            if self.top().map(Page::kind) != Some(PageKind::AircraftEdit) {
                return Err(CoreError::PageUnavailable {
                    title: kind.title(),
                });
            }
        } else if let Some(place) = self.pages.iter().position(|open| open.kind() == kind) {
            self.pages.truncate(place);
        }
        self.pages.push(page);
        Ok(())
    }

    /// „Zurück“: schließt die sichtbare Seite. `false`, wenn keine offen
    /// war.
    pub(crate) fn back(&mut self) -> bool {
        self.pages.pop().is_some()
    }

    /// Schließt alle Seiten: Der Bereich ist zu sehen.
    pub(crate) fn clear(&mut self) {
        self.pages.clear();
    }

    /// Schließt die erste Seite, die es nicht mehr gibt, und alle über
    /// ihr: Ein gelöschtes Flugzeug nimmt seine Seite und deren Unterseiten
    /// mit.
    pub(crate) fn keep_while(&mut self, exists: impl Fn(Page) -> bool) {
        if let Some(place) = self.pages.iter().position(|page| !exists(*page)) {
            self.pages.truncate(place);
        }
    }
}

/// Eine offene Seite mit dem, was ihr Kopf zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageFrame {
    /// Die Seite.
    pub page: Page,
    /// Die Überschrift.
    pub title: &'static str,
    /// Klein darunter: wovon die Seite handelt, z.B. das Flugzeug oder die
    /// Zahl der Flüge. Leer, wenn es nichts zu sagen gibt.
    pub subtitle: String,
    /// Die Beschriftung des Knopfs unten rechts.
    pub primary: Option<&'static str>,
}

/// Was sich mit einer Zeile einer Liste tun lässt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowAction {
    /// Den Flug öffnen oder die Checkliste zum Abhaken.
    Open,
    /// Die Angaben ändern.
    Edit,
    /// Das Flugzeug für den offenen Flug wählen.
    Choose,
    /// Eine Kopie anlegen.
    Duplicate,
    /// Denselben Flug in Gegenrichtung anlegen.
    ReturnFlight,
    /// Eine Stelle nach oben.
    MoveUp,
    /// Eine Stelle nach unten.
    MoveDown,
    /// Löschen, nach einer Rückfrage.
    Delete,
}

impl RowAction {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Edit => "edit",
            Self::Choose => "choose",
            Self::Duplicate => "duplicate",
            Self::ReturnFlight => "return",
            Self::MoveUp => "up",
            Self::MoveDown => "down",
            Self::Delete => "delete",
        }
    }

    /// Das Wort auf dem Knopf.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => wording::ROW_OPEN,
            Self::Edit => wording::ROW_EDIT,
            Self::Choose => wording::ROW_CHOOSE,
            Self::Duplicate => wording::ROW_DUPLICATE,
            Self::ReturnFlight => wording::ROW_RETURN,
            Self::MoveUp => wording::ROW_UP,
            Self::MoveDown => wording::ROW_DOWN,
            Self::Delete => wording::ROW_DELETE,
        }
    }

    /// Ob die Aktion etwas wegnimmt, das sich nicht zurückholen lässt. Die
    /// Oberfläche fragt dann nach.
    #[must_use]
    pub fn destructive(self) -> bool {
        self == Self::Delete
    }
}

/// Die Rückfrage vor dem Löschen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteQuestion {
    /// Die Frage, z.B. `Flug EDAZ → EDDC löschen?`.
    pub question: String,
    /// Was dabei verloren geht und was bleibt.
    pub consequence: String,
}

/// Was eine Zeile einer Liste anbietet (UX-020).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowOffer {
    /// Die Hauptaktion: ein Knopf mit Wort in der Zeile.
    pub main: RowAction,
    /// Eine zweite Aktion, die ebenfalls als Knopf mit Wort in der Zeile
    /// steht: „Wählen“ bei einem Flugzeug, das der offene Flug nicht hat.
    pub also: Option<RowAction>,
    /// Was hinter dem Knopf mit den drei Punkten steht, in dieser
    /// Reihenfolge; Löschen zuletzt.
    pub more: Vec<RowAction>,
    /// Woran die gewählte Zeile zu erkennen ist: `geöffnet` beim offenen
    /// Flug, `gewählt` beim Flugzeug des offenen Flugs.
    pub mark: Option<&'static str>,
    /// Die Rückfrage, wenn die Zeile „Löschen“ anbietet.
    pub delete: Option<DeleteQuestion>,
}

impl RowOffer {
    /// Alle Aktionen der Zeile, die sichtbaren zuerst.
    #[must_use]
    pub fn actions(&self) -> Vec<RowAction> {
        let mut actions = vec![self.main];
        actions.extend(self.also);
        actions.extend(self.more.iter().copied());
        actions
    }

    /// Ob die Zeile eine Aktion anbietet.
    #[must_use]
    pub fn offers(&self, action: RowAction) -> bool {
        self.actions().contains(&action)
    }
}

/// Die Listen, deren Zeilen etwas anbieten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListKind {
    /// Die Liste der Flüge.
    Flights,
    /// Die Liste der Flugzeuge.
    Aircraft,
    /// Die Checklisten des offenen Flugs, zum Abhaken.
    Checklists,
    /// Die Checklisten in den Angaben eines Flugzeugs.
    AircraftChecklists,
    /// Die Einträge des Logbuchs.
    Logbook,
}

impl ListKind {
    /// Alle Listen.
    pub const ALL: [Self; 5] = [
        Self::Flights,
        Self::Aircraft,
        Self::Checklists,
        Self::AircraftChecklists,
        Self::Logbook,
    ];

    /// Was eine Zeile dieser Liste höchstens anbietet: die Hauptaktion
    /// zuerst, Löschen zuletzt. Die Tabelle aus `docs/bedienung-c3.md`; was
    /// eine einzelne Zeile davon zeigt, sagt ihr [`RowOffer`].
    #[must_use]
    pub fn actions(self) -> &'static [RowAction] {
        match self {
            Self::Flights => &[
                RowAction::Open,
                RowAction::Duplicate,
                RowAction::ReturnFlight,
                RowAction::Delete,
            ],
            Self::Aircraft => &[
                RowAction::Edit,
                RowAction::Choose,
                RowAction::Duplicate,
                RowAction::Delete,
            ],
            Self::Checklists => &[RowAction::Open, RowAction::Edit, RowAction::Delete],
            Self::AircraftChecklists => &[
                RowAction::Edit,
                RowAction::MoveUp,
                RowAction::MoveDown,
                RowAction::Delete,
            ],
            Self::Logbook => &[RowAction::Edit, RowAction::Delete],
        }
    }
}

const NOT_UNDOABLE: &str = "Das lässt sich nicht zurücknehmen.";

/// Was die Zeile eines Flugs anbietet: „Öffnen“, dahinter Duplizieren,
/// Rückflug und Löschen. Einen Rückflug gibt es erst mit einer Route aus
/// zwei Wegpunkten.
#[must_use]
pub fn flight_row(flight: &FlightEntry) -> RowOffer {
    let mut more = vec![RowAction::Duplicate];
    if flight.waypoints >= 2 {
        more.push(RowAction::ReturnFlight);
    }
    more.push(RowAction::Delete);
    let kept = if flight.flown.is_some() {
        " Was im Logbuch steht, bleibt."
    } else {
        ""
    };
    RowOffer {
        main: RowAction::Open,
        also: None,
        more,
        mark: flight.current.then_some(wording::MARK_OPEN_FLIGHT),
        delete: Some(DeleteQuestion {
            question: format!("Flug {} löschen?", flight.title),
            consequence: format!(
                "Route und Eingaben des Flugs gehen verloren.{kept} {NOT_UNDOABLE}"
            ),
        }),
    }
}

/// Was die Zeile eines Flugzeugs anbietet: „Ändern“, dazu „Wählen“, wenn
/// der offene Flug ein anderes oder keines hat; dahinter Duplizieren und
/// Löschen.
#[must_use]
pub fn aircraft_row(aircraft: &StoredAircraft, selected: bool) -> RowOffer {
    RowOffer {
        main: RowAction::Edit,
        also: (!selected).then_some(RowAction::Choose),
        more: vec![RowAction::Duplicate, RowAction::Delete],
        mark: selected.then_some(wording::MARK_CHOSEN),
        delete: Some(DeleteQuestion {
            question: format!("Flugzeug {} löschen?", aircraft.profile.title()),
            consequence: format!(
                "Seine Angaben und seine Checklisten gehen verloren. Flüge mit diesem Flugzeug \
                 bleiben und haben danach keines. {NOT_UNDOABLE}"
            ),
        }),
    }
}

fn checklist_moves(position: usize, count: usize) -> Vec<RowAction> {
    let mut more = Vec::new();
    if position > 0 {
        more.push(RowAction::MoveUp);
    }
    if position + 1 < count {
        more.push(RowAction::MoveDown);
    }
    more
}

fn checklist_delete(name: &str) -> DeleteQuestion {
    DeleteQuestion {
        question: format!("Checkliste „{name}“ löschen?"),
        consequence: format!("Ihre Punkte und ihre Haken gehen verloren. {NOT_UNDOABLE}"),
    }
}

/// Was die Zeile einer Checkliste des offenen Flugs anbietet: „Öffnen“
/// zum Abhaken. In der Planung (`editable`) stehen dahinter Ändern und
/// Löschen; im Flug und danach bietet die Zeile nur das Öffnen an.
///
/// Die Reihenfolge ändert sich hier nicht: Unter „Checklisten“ stehen
/// Notfall und Normal getrennt, und „Nach oben“ über die Grenze hinweg
/// bewegte dort nichts Sichtbares. Geordnet wird in den Angaben des
/// Flugzeugs, wo alle Checklisten in einer Reihe stehen
/// ([`checklist_edit_row`]).
#[must_use]
pub fn checklist_run_row(name: &str, editable: bool) -> RowOffer {
    let mut more = Vec::new();
    if editable {
        more.push(RowAction::Edit);
        more.push(RowAction::Delete);
    }
    RowOffer {
        main: RowAction::Open,
        also: None,
        more,
        mark: None,
        delete: editable.then(|| checklist_delete(name)),
    }
}

/// Was die Zeile einer Checkliste in den Angaben eines Flugzeugs anbietet:
/// „Ändern“, dahinter Nach oben, Nach unten und Löschen.
#[must_use]
pub fn checklist_edit_row(name: &str, position: usize, count: usize) -> RowOffer {
    let mut more = checklist_moves(position, count);
    more.push(RowAction::Delete);
    RowOffer {
        main: RowAction::Edit,
        also: None,
        more,
        mark: None,
        delete: Some(checklist_delete(name)),
    }
}

/// Was die Zeile eines Flugs im Logbuch anbietet: „Ändern“, dahinter
/// Löschen.
#[must_use]
pub fn log_row(entry: &LogEntry) -> RowOffer {
    let what = entry.moment().map_or_else(
        || "Eintrag".to_owned(),
        |moment| format!("Eintrag vom {}", german_date(moment.date())),
    );
    RowOffer {
        main: RowAction::Edit,
        also: None,
        more: vec![RowAction::Delete],
        mark: None,
        delete: Some(DeleteQuestion {
            question: format!("{what} löschen?"),
            consequence: format!(
                "Der Flug fehlt danach im Logbuch und in seinen Summen. {NOT_UNDOABLE}"
            ),
        }),
    }
}

/// Eine Zeile aus Beschriftung und Wert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebriefLine {
    /// Was der Wert ist, z.B. `Abheben`.
    pub label: &'static str,
    /// Der Wert, z.B. `11:42 (10:42 UTC)`; `–`, wenn es keinen gibt.
    pub value: String,
}

/// Wohin der Knopf unten rechts in der Nachbereitung führt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DebriefTarget {
    /// Zum Eintrag des letzten Flugs im Logbuch.
    Entry(LogEntryId),
    /// Zum Logbuch.
    Logbook,
}

/// Der Knopf unten rechts in der Nachbereitung.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebriefPrimary {
    /// Die Beschriftung: `Ins Logbuch`, wenn der letzte Flug dort steht,
    /// sonst `Logbuch`.
    pub label: &'static str,
    /// Wohin er führt.
    pub target: DebriefTarget,
}

/// Die Seite Nachbereitung (UX-021).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebriefPage {
    /// Seite oder Karte.
    pub view: PlanView,
    /// Die Überschrift.
    pub title: &'static str,
    /// Klein darunter: Strecke, Flugzeug und wann der Flug beendet wurde.
    pub subtitle: String,
    /// Die Zahlen des letzten Flugs in einem Feld, von links nach rechts:
    /// Flugzeit, Strecke, Blockzeit, Landungen.
    pub result: Vec<ResultCell>,
    /// Die Uhrzeiten des Flugs; leer ohne Flug.
    pub times: Vec<DebriefLine>,
    /// Der Eintrag des Flugs im Logbuch; leer, wenn es keinen gibt.
    pub entry: Vec<DebriefLine>,
    /// Was am Eintrag offen ist.
    pub open: Vec<DebriefPoint>,
    /// Was der Pilot zu den Zahlen wissen muss, in ganzen Sätzen.
    pub notes: Vec<String>,
    /// Der Knopf unten rechts.
    pub primary: DebriefPrimary,
}

/// Woraus die Seite Nachbereitung gebaut wird.
pub(crate) struct DebriefInputs<'a> {
    /// Seite oder Karte.
    pub view: PlanView,
    /// Der zuletzt beendete Flug.
    pub report: Option<&'a FlightReport>,
    /// Sein Eintrag im Logbuch, wenn es einen gibt.
    pub entry: Option<&'a LogEntry>,
    /// Sekunden östlich von UTC, wenn die App die Ortszeit kennt.
    pub local_offset_s: Option<i32>,
}

const NO_VALUE: &str = crate::plan_page::NO_VALUE;

/// Ein Punkt, der am Eintrag im Logbuch offen ist, mit seiner Stufe aus der
/// Liste „Briefing“: Die Oberfläche zeichnet ihn mit demselben Zeichen wie
/// dort.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebriefPoint {
    /// Der Punkt in einem Satz.
    pub text: String,
    /// Die Stufe. Eine fehlende Angabe im Eintrag ist ein Hinweis: Der Flug
    /// ist vorbei, ihm steht nichts mehr entgegen.
    pub state: BriefingState,
}

fn open_point(text: &str) -> DebriefPoint {
    DebriefPoint {
        text: text.to_owned(),
        state: BriefingState::Notice,
    }
}

fn plain(label: &'static str, value: String, unit: &'static str, note: &str) -> ResultCell {
    ResultCell {
        label,
        value,
        unit,
        note: note.to_owned(),
        tone: ResultTone::Plain,
    }
}

fn entry_aircraft(entry: &LogEntry) -> String {
    match (&entry.registration, entry.aircraft.is_empty()) {
        (Some(registration), false) => format!("{} ({registration})", entry.aircraft),
        (Some(registration), true) => registration.clone(),
        (None, _) => entry.aircraft.clone(),
    }
}

/// Baut die Seite Nachbereitung.
pub(crate) fn debrief_page(inputs: &DebriefInputs<'_>) -> DebriefPage {
    let primary = inputs.entry.map_or(
        DebriefPrimary {
            label: wording::LOGBOOK,
            target: DebriefTarget::Logbook,
        },
        |entry| DebriefPrimary {
            label: wording::TO_LOGBOOK,
            target: DebriefTarget::Entry(entry.id),
        },
    );
    let Some(report) = inputs.report else {
        return DebriefPage {
            view: inputs.view,
            title: PageKind::Debrief.title(),
            subtitle: "Noch kein Flug beendet".to_owned(),
            result: ["Flugzeit", "Strecke", "Blockzeit", "Landungen"]
                .into_iter()
                .map(|label| missing(label, "kein Flug"))
                .collect(),
            times: Vec::new(),
            entry: Vec::new(),
            open: Vec::new(),
            notes: vec![
                "Sobald das Flugzeug rollt, wechselt die App in den Bereich Flug und zählt Block- \
                 und Flugzeit mit. „Flug beenden“ schreibt den Flug ins Logbuch."
                    .to_owned(),
            ],
            primary,
        };
    };

    let clock = |time: Option<ofd_navdata::UtcTime>| {
        time.map_or_else(
            || NO_VALUE.to_owned(),
            |time| clock_text(time, inputs.local_offset_s),
        )
    };
    let ended = report.ended.map(|time| {
        format!(
            "{}, {}",
            german_date(time.date()),
            clock_text(time, inputs.local_offset_s)
        )
    });

    let mut subtitle = Vec::new();
    if let Some(entry) = inputs.entry {
        if let (Some(from), Some(to)) = (&entry.from, &entry.to) {
            subtitle.push(format!("{from} → {to}"));
        }
        let aircraft = entry_aircraft(entry);
        if !aircraft.is_empty() {
            subtitle.push(aircraft);
        }
    }
    if let Some(ended) = &ended {
        subtitle.push(format!("beendet {ended}"));
    }
    if report.simulated {
        subtitle.push("Simulation".to_owned());
    }

    let times = report.times;
    let result = vec![
        plain(
            "Flugzeit",
            hours_minutes(times.flight_time),
            "h",
            if times.takeoff_unseen {
                "Abheben nicht gesehen"
            } else {
                ""
            },
        ),
        plain(
            "Strecke",
            distance_value(times.flown.as_nm()),
            "NM",
            "in der Luft",
        ),
        plain("Blockzeit", hours_minutes(times.block_time), "h", ""),
        plain("Landungen", times.landings.to_string(), "", ""),
    ];

    let lines = vec![
        DebriefLine {
            label: "Losrollen",
            value: clock(report.off_block),
        },
        DebriefLine {
            label: "Abheben",
            value: clock(report.takeoff),
        },
        DebriefLine {
            label: "Aufsetzen",
            value: clock(report.landing),
        },
        DebriefLine {
            label: "Stillstand",
            value: clock(report.on_block),
        },
        DebriefLine {
            label: "Beendet",
            value: ended.unwrap_or_else(|| NO_VALUE.to_owned()),
        },
        DebriefLine {
            label: "Strecke mit Rollen",
            value: format!("{} NM", distance_value(times.moved.as_nm())),
        },
    ];

    let mut open = Vec::new();
    let mut notes = Vec::new();
    let entry = match inputs.entry {
        Some(entry) => {
            let or_missing = |text: &str| {
                if text.is_empty() {
                    NO_VALUE.to_owned()
                } else {
                    text.to_owned()
                }
            };
            if entry.from.is_none() {
                open.push(open_point("Der Startort fehlt im Eintrag"));
            }
            if entry.to.is_none() {
                open.push(open_point("Der Landeort fehlt im Eintrag"));
            }
            if entry.pilot.is_empty() {
                open.push(open_point("Der Pilot fehlt im Eintrag"));
            }
            let mut lines = vec![
                DebriefLine {
                    label: "Von",
                    value: or_missing(entry.from.as_deref().unwrap_or_default()),
                },
                DebriefLine {
                    label: "Nach",
                    value: or_missing(entry.to.as_deref().unwrap_or_default()),
                },
                DebriefLine {
                    label: "Flugzeug",
                    value: or_missing(&entry_aircraft(entry)),
                },
                DebriefLine {
                    label: "Pilot",
                    value: or_missing(&entry.pilot),
                },
            ];
            if !entry.remarks.is_empty() {
                lines.push(DebriefLine {
                    label: "Bemerkungen",
                    value: entry.remarks.clone(),
                });
            }
            lines
        }
        None => {
            notes.push(
                if times.takeoffs == 0 && !times.takeoff_unseen {
                    "Das Flugzeug hat nicht abgehoben. Ins Logbuch kommt nur, was geflogen ist."
                } else {
                    "Zu diesem Flug steht kein Eintrag im Logbuch."
                }
                .to_owned(),
            );
            Vec::new()
        }
    };
    if times.takeoff_unseen {
        notes.push(
            "Das Abheben hat die App nicht gesehen. Flugzeit und Strecke zählen erst ab da, wo \
             sie den Flug erkannt hat."
                .to_owned(),
        );
    }
    if report.simulated {
        notes.push(
            "Simulierter Flug: Er zählt in keiner Summe des Logbuchs und steht nicht in der \
             Tabelle."
                .to_owned(),
        );
    }
    notes.push(
        "Gerechnet aus den Positionen des Empfängers, nicht gemessen. Für das Bordbuch zählt \
         die Uhr im Cockpit."
            .to_owned(),
    );

    DebriefPage {
        view: inputs.view,
        title: PageKind::Debrief.title(),
        subtitle: subtitle.join(" · "),
        result,
        times: lines,
        entry,
        open,
        notes,
        primary,
    }
}

#[cfg(test)]
mod tests {
    use super::{ListKind, Page, PageKind, PageStack, RowAction, SettingsSection};
    use crate::command::CoreError;
    use crate::flights::{AircraftId, ChecklistId};
    use crate::logbook::LogEntryId;

    /// UX-021: Jede Seite hat eine schlichte Überschrift, „Zurück“ und eine
    /// Hauptaktion; die Tabelle aus `docs/bedienung-c3.md`.
    #[test]
    fn ux_021_every_page_has_a_frame() {
        let table: Vec<(&str, &str, Option<&str>, bool)> = PageKind::ALL
            .into_iter()
            .map(|kind| (kind.code(), kind.title(), kind.primary(), kind.has_back()))
            .collect();
        assert_eq!(
            table,
            [
                ("flights", "Flüge", Some("Neuer Flug"), true),
                ("aircraft", "Flugzeuge", Some("Neues Flugzeug"), true),
                ("aircraft-edit", "Flugzeug", Some("Sichern"), true),
                ("load-sheet", "Beladeblatt", Some("Übernehmen"), true),
                ("checklist-edit", "Checkliste", Some("Sichern"), true),
                ("logbook", "Logbuch", Some("Weitergeben"), true),
                ("log-entry", "Eintrag", Some("Sichern"), true),
                ("settings", "Einstellungen", None, true),
                ("notams", "NOTAM", Some("Neu einlesen"), true),
                ("flight-plan", "Flugplan", Some("Meldung kopieren"), true),
                ("debrief", "Nachbereitung", None, false),
            ]
        );
        // Überschriften sind ein Wort, kein Satz.
        for kind in PageKind::ALL {
            assert!(!kind.title().contains(' '), "{}", kind.title());
        }
    }

    /// UX-021: Die Abschnitte der Einstellungen stehen in fester
    /// Reihenfolge.
    #[test]
    fn ux_021_settings_sections_are_in_fixed_order() {
        assert_eq!(
            SettingsSection::ALL.map(SettingsSection::title),
            [
                "Daten",
                "Wetter und NOTAM",
                "Verkehrsempfänger",
                "Luftraumwarnungen",
                "Quellen und Lizenzen",
                "Über die App",
            ]
        );
        for section in SettingsSection::ALL {
            assert_eq!(SettingsSection::from_code(section.code()), Some(section));
        }
        assert_eq!(SettingsSection::from_code("x"), None);
        // UX-040: Die Simulation startet im Briefing; in den Einstellungen
        // gibt es sie nicht mehr.
        assert_eq!(SettingsSection::from_code("simulation"), None);
    }

    /// UX-021: Der Stapel der Seiten. Eine Seite, die für sich steht,
    /// ersetzt alle offenen; eine Unterseite legt sich darüber; „Zurück“
    /// nimmt die sichtbare weg.
    #[test]
    fn ux_021_pages_stack() {
        let edit = |id| Page::AircraftEdit {
            aircraft: Some(AircraftId(id)),
        };
        let checklist = Page::ChecklistEdit {
            aircraft: AircraftId(1),
            checklist: Some(ChecklistId(7)),
        };
        let mut stack = PageStack::default();
        assert_eq!(stack.top(), None);
        assert!(!stack.back());

        stack.open(Page::Aircraft).unwrap();
        stack.open(edit(1)).unwrap();
        stack.open(Page::LoadSheet).unwrap();
        assert_eq!(stack.pages(), [Page::Aircraft, edit(1), Page::LoadSheet]);
        // Zurück vom Beladeblatt führt zu den Angaben des Flugzeugs.
        assert!(stack.back());
        stack.open(checklist).unwrap();
        assert_eq!(stack.pages(), [Page::Aircraft, edit(1), checklist]);
        // Ein anderes Flugzeug tritt an die Stelle des ersten; seine
        // Unterseiten gehen zu.
        stack.open(edit(2)).unwrap();
        assert_eq!(stack.pages(), [Page::Aircraft, edit(2)]);
        // Das Menü führt zu einer Seite, die für sich steht.
        stack.open(Page::Flights).unwrap();
        assert_eq!(stack.pages(), [Page::Flights]);
        assert!(stack.back());
        assert_eq!(stack.top(), None);

        // Das Beladeblatt gibt es nur über den Angaben eines Flugzeugs.
        assert_eq!(
            stack.open(Page::LoadSheet),
            Err(CoreError::PageUnavailable {
                title: "Beladeblatt"
            })
        );
        stack.open(Page::Logbook).unwrap();
        assert!(stack.open(Page::LoadSheet).is_err());
        assert_eq!(stack.pages(), [Page::Logbook]);

        // Was es nicht mehr gibt, nimmt seine Unterseiten mit.
        stack
            .open(Page::LogEntry {
                entry: LogEntryId(3),
            })
            .unwrap();
        stack.keep_while(|page| !matches!(page, Page::LogEntry { .. }));
        assert_eq!(stack.pages(), [Page::Logbook]);
        stack.clear();
        assert!(stack.pages().is_empty());
    }

    /// UX-020: Was die Zeilen der Listen höchstens anbieten; die Tabelle
    /// aus `docs/bedienung-c3.md`. Die Hauptaktion steht vorn, Löschen
    /// hinten.
    #[test]
    fn ux_020_lists_say_what_a_row_offers() {
        let labels = |list: ListKind| -> Vec<&str> {
            list.actions().iter().map(|action| action.label()).collect()
        };
        assert_eq!(
            labels(ListKind::Flights),
            ["Öffnen", "Duplizieren", "Rückflug", "Löschen"]
        );
        assert_eq!(
            labels(ListKind::Aircraft),
            ["Ändern", "Wählen", "Duplizieren", "Löschen"]
        );
        assert_eq!(
            labels(ListKind::Checklists),
            ["Öffnen", "Ändern", "Löschen"]
        );
        assert_eq!(
            labels(ListKind::AircraftChecklists),
            ["Ändern", "Nach oben", "Nach unten", "Löschen"]
        );
        assert_eq!(labels(ListKind::Logbook), ["Ändern", "Löschen"]);
        for list in ListKind::ALL {
            let actions = list.actions();
            assert_eq!(actions.last(), Some(&RowAction::Delete));
            assert!(
                actions
                    .iter()
                    .all(|action| action.destructive() == (*action == RowAction::Delete))
            );
        }
    }
}
