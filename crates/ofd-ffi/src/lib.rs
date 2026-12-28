//! UniFFI-Schnittstelle des Kerns für Swift (später Kotlin).
//!
//! Die App hält genau ein [`FlightDeck`]-Objekt. Jede Nutzeraktion ruft eine
//! Methode auf, die einen Command des Kerns ausführt; in ihrem Anzeigetakt
//! fragt die App mit [`FlightDeck::frame`] den Stand ab und zeichnet ihn.
//! Kartengeometrie fließt nicht durch diese Brücke: MapLibre liest die
//! Kacheln direkt aus den Paketen, der Kern liefert den Kartenstil und ein
//! kleines GeoJSON mit Flugzeugsymbol und Marke.
//!
//! Zahlen tragen hier ihre Einheit und ihren Bezug im Namen
//! (`track_true_deg`, `gnss_altitude_ft`), weil an dieser Grenze die Typen
//! des Kerns enden.

// UniFFI erzeugt in den Export-Makros unsafe-Code für die C-Schnittstelle.
// Eigener unsafe-Code ist hier weiterhin nicht erlaubt.
#![allow(unsafe_code)]

use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use ofd_alerts::{AlertLevel, AlertSettings, PlannedFit};
use ofd_core::alerting::{airspace_title, planned_text};
use ofd_core::install::{self, InstallStep, Release};
use ofd_core::library::compare_versions;
use ofd_core::moving_map::{DataLine, InspectedAirspace};
use ofd_core::next_zone::contact_line;
use ofd_core::notam_feed::FeedProgress;
use ofd_core::pages::{aircraft_row, checklist_edit_row, checklist_run_row, flight_row, log_row};
use ofd_core::time::{german_date, german_moment, unix_seconds, utc_from_unix};
use ofd_core::updates::{self, UpdatePlan};
use ofd_core::weather::category_code;
use ofd_core::{
    AircraftEntry, FilingMark, FlightPlanView, FplField, FplGapNote, FplTarget, LogEdit, LogEntry,
    LogEntryId, LogbookView, PilotInfo, PlanEntry, PlannedStop, WindsStatus, log_time,
};
use ofd_core::{
    AircraftId, AlertDisplay, BriefingRow, BriefingState, BriefingTarget, ChecklistBoard,
    ChecklistId, Clock, Command, Core, CoreError, DataStatus, DisplayState, FlightEntry, FlightId,
    FlightReport, FlightStatus, FocusTarget, FrequencyEntry, FrequencyRole, FuelState, InspectMap,
    Inspection, LegacyPlanning, Library, MapFocus, NamedPoint, NavlogState, NearbyAirport,
    NextZone, Orientation, Outcome, PackageId, Phase, PhaseChange, PhaseContent, PhaseStatus,
    PlannedWaypoint, PointKey, PointKind, Profile, ProfileKind, ProfileRequest, RouteEdit,
    RouteHit, RoutePlan, RouteStatus, SearchHit, StoredAircraft, Theme, WaypointKind, WaypointRef,
    calculation_basis, labels, plan_vertical_lines, vertical_lines,
};
use ofd_core::{AirfieldSketch, SketchPoint, Strip};
use ofd_core::{
    AirportWeather, FetchStatus, MetarView, ReadLine, TafView, TrafficPicture, TrafficStatus,
    WeatherKind, WeatherStatus, age_text, category_label, conditions_lines, deviation_label,
    height_label, metar_lines, runway_wind_text,
};
use ofd_core::{
    DataCell, Layer, LayerDisplay, LayerGroup, Menu, MenuEntry, MenuItem, Message, MessageAction,
    MessageKind, MessageTone, ThemeChoice, fields_over_sheet, fit, fit_over_sheet, rest_title,
    wording,
};
use ofd_core::{
    DebriefLine, DebriefPage, DebriefPoint, DebriefTarget, Page, PageFrame, RowAction, RowOffer,
    SettingsSection,
};
use ofd_core::{FlightNotams, NOTAM_CAVEAT, NotamStatus, NotamView};
use ofd_core::{
    OpenPoint, PlanPage, PlanPrimary, PlanStep, PlanView, PointLevel, ResultCell, ResultTone,
    StepState, StepStatus,
};
use ofd_core::{RouteChanges, Sheet, SheetFrame, SheetHeight, SheetSpace, room_over_sheet};
use ofd_flight::{
    AircraftKind, AircraftProfile, ArmUnit, Checklist, ChecklistKind, EmergencyRadio,
    EnvelopePoint, FplAircraft, FplGap, FuelAtWaypoint, FuelFlow, FuelVerdict, FuelVolume,
    LifeJackets, LoadSheet, LoadStation, MassUnit, PositionFix, SpeedUnit, SurvivalEquipment,
    VerticalPerformance, WakeCategory, Wind,
};
use ofd_geo::LatLon;
use ofd_navdata::{Airport, AirspaceCrossing, FileCheck, Origin, Source, Surface, UtcTime};
use ofd_traffic::{Target, TargetSource};
use ofd_units::{AltitudeAmsl, Distance, Qnh, Speed, TrueCourse};
use ofd_wx::{Conditions, FlightCategory};

uniffi::setup_scaffolding!();

/// Version des Kerns.
#[uniffi::export]
pub fn core_version() -> String {
    ofd_core::VERSION.to_owned()
}

/// Namen der Bilder, die der Kartenstil erwartet. Die App zeichnet sie und
/// meldet sie unter diesen Namen bei der Karte an.
#[uniffi::export]
pub fn map_icon_names() -> Vec<String> {
    ofd_core::mapstyle::ICONS
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}

/// Fehler in Klartext, wie die App ihn anzeigen kann.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
#[uniffi(flat_error)]
pub enum AppError {
    /// Der Kern hat die Aktion abgelehnt oder konnte sie nicht ausführen.
    Failed(String),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for AppError {}

impl From<CoreError> for AppError {
    fn from(err: CoreError) -> Self {
        Self::Failed(err.to_string())
    }
}

fn failed(err: impl fmt::Display) -> AppError {
    AppError::Failed(err.to_string())
}

/// Ein Fix des Empfängers, wie das Gerät ihn meldet. Felder, die der
/// Empfänger nicht kennt, bleiben leer; ungültige Platzhalter wie negative
/// Kurse gehören nicht hinein.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Fix {
    /// Breite in Grad (WGS84).
    pub lat: f64,
    /// Länge in Grad (WGS84).
    pub lon: f64,
    /// Höhe über dem Meer aus dem Satellitenempfänger in Metern.
    pub gnss_altitude_m: Option<f64>,
    /// Rechtweisender Kurs über Grund in Grad.
    pub track_true_deg: Option<f64>,
    /// Geschwindigkeit über Grund in Metern je Sekunde.
    pub ground_speed_mps: Option<f64>,
    /// Waagerechte Unsicherheit in Metern.
    pub horizontal_accuracy_m: f64,
    /// Zeitpunkt der Messung in Sekunden auf der monotonen Uhr der App.
    pub monotonic_s: f64,
}

/// Die eigene Position in der Anzeige.
#[derive(Debug, Clone, uniffi::Record)]
pub struct OwnshipView {
    /// Breite des Symbols in Grad.
    pub lat: f64,
    /// Länge des Symbols in Grad.
    pub lon: f64,
    /// Rechtweisender Kurs über Grund in Grad, wenn er verlässlich ist.
    pub track_true_deg: Option<f64>,
    /// Missweisender Kurs über Grund in Grad, wenn er sich bestimmen lässt.
    pub track_magnetic_deg: Option<f64>,
    /// Geschwindigkeit über Grund in Knoten.
    pub ground_speed_kt: Option<f64>,
    /// Dieselbe Geschwindigkeit als Text in der Einheit des gewählten
    /// Flugzeugs, z.B. `185 km/h` (ACFT-005).
    pub ground_speed_text: Option<String>,
    /// Höhe aus dem Satellitenempfänger in Fuß über dem Meer; keine
    /// barometrische Höhe.
    pub gnss_altitude_ft: Option<f64>,
    /// Waagerechte Unsicherheit in Metern.
    pub accuracy_m: f64,
    /// Ob die Unsicherheit so groß ist, dass die Anzeige darauf hinweist.
    pub poor_accuracy: bool,
    /// Ob die Position aus der Simulation stammt.
    pub simulated: bool,
}

/// Der Stand, den die App in einem Takt zeichnet.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Frame {
    /// Die eigene Position; ohne sie gibt es kein Flugzeugsymbol.
    pub ownship: Option<OwnshipView>,
    /// Text des Hinweises, warum es keine Position gibt.
    pub position_notice: Option<String>,
    /// Alter des letzten Fixes in Sekunden, wenn die Position verloren ist
    /// und es je einen Fix gab.
    pub last_fix_age_s: Option<f64>,
    /// Ob der Kurs über Grund oben ist; sonst Norden.
    pub track_up: bool,
    /// Richtung, die auf der Karte oben ist, rechtweisend in Grad.
    pub map_bearing_true_deg: f64,
    /// Ob die Karte der eigenen Position folgt.
    pub follow: bool,
    /// Ob das Farbschema für die Nacht gilt: gewählt oder, bei der Wahl
    /// „Automatisch“, weil die Sonne am Ort des Flugzeugs unter dem
    /// Horizont steht (UX-006). Ändert es sich, lädt die App den Kartenstil
    /// neu.
    pub night: bool,
    /// Ob die Simulation läuft.
    pub simulating: bool,
    /// Die Simulation, solange sie läuft oder angehalten ist (UX-040).
    /// Dann zieht die App einen Rahmen um den ganzen Bildschirm, mit
    /// diesem Wort, über allem anderen.
    pub simulation: Option<SimulationView>,
    /// GeoJSON für die Quelle `overlay` des Kartenstils.
    pub overlay_geojson: String,
    /// Die Zeile mit Quelle und Stand der Luftfahrtdaten, die dauerhaft auf
    /// der Karte steht.
    pub data_label: String,
    /// Die Namensnennungen, die dauerhaft auf der Karte stehen.
    pub data_credits: Vec<String>,
    /// Hinweise zu den Daten, die sichtbar sein müssen.
    pub data_notices: Vec<String>,
    /// Die Route im Flug, sobald sie mindestens zwei Wegpunkte hat.
    pub route: Option<RouteFrameView>,
    /// Die Luftraumwarnungen: nicht bestätigte zuerst, die höchste Stufe und
    /// der früheste Eintritt vorn.
    pub alerts: Vec<AlertView>,
    /// Hinweis, dass die Lufträume voraus gerade nicht überwacht werden und
    /// warum. Fehlt, solange überwacht wird, und im Stand.
    pub alert_notice: Option<String>,
    /// Zählt, wie oft bisher ein Warnton fällig wurde. Die App spielt einen
    /// Ton, wenn sich der Wert ändert.
    pub alert_sounds: u64,
    /// Das QNH in Hektopascal, mit dem gerechnet wird: die Eingabe des
    /// Piloten, ohne sie das der nächsten Wetterstation (WX-008).
    pub qnh_hpa: Option<f64>,
    /// Der Bereich der App, was er zeigt, und der Flug mit seinen Zeiten.
    pub phase: PhaseView,
    /// Die Zeile „Nächste Zone“. Fehlt ohne gültige Position und ohne
    /// Navigationsdaten.
    pub next_zone: Option<NextZoneView>,
    /// Kraftstoff im Flug (FUEL-002): bis wann er reicht. Fehlt vor dem
    /// Abheben und ohne Angabe zum Kraftstoff an Bord.
    pub fuel: Option<FuelInFlightView>,
    /// Bezeichnung dessen, was eine angetippte Zeile auf der Karte
    /// hervorhebt (PLN-009); fehlt, wenn nichts hervorgehoben ist.
    pub focus: Option<String>,
    /// Woher das QNH stammt, in Worten: `eingegeben` oder
    /// `von EDDB, 15 NM entfernt, Meldung 12 min alt`.
    pub qnh_source: Option<String>,
    /// Die Station, von der das QNH stammt, wenn es nicht eingegeben ist.
    pub qnh_station: Option<String>,
    /// Das QNH, mit dem gerechnet wird, in Worten, wie es im Navlog im
    /// Flug unter „Laufender Flug“ steht (UX-002).
    pub qnh_line: QnhLineView,
    /// Quelle und Alter des Wetters, wie sie auf der Karte stehen, solange
    /// Stationen darauf zu sehen sind; fehlt ohne geladenes Wetter.
    pub weather_label: Option<String>,
    /// Ändert sich, wann immer sich das Bild der Wetterstationen geändert
    /// haben kann. Dann holt die App [`FlightDeck::weather_geojson`] neu
    /// (WX-007).
    pub weather_stamp: u64,
    /// Quelle und Alter der NOTAMs, wie sie auf der Karte stehen, solange
    /// Gebiete aus NOTAMs darauf zu sehen sind; fehlt ohne geladene NOTAMs.
    pub notam_label: Option<String>,
    /// Ändert sich, wann immer sich das Bild der NOTAMs auf der Karte
    /// geändert haben kann. Dann holt die App
    /// [`FlightDeck::notam_geojson`] neu (NTM-003).
    pub notam_stamp: u64,
    /// Das Niederschlagsradar, wenn es eingeschaltet ist (WX-011).
    pub radar: Option<RadarView>,
    /// Der Verkehrsempfänger (TRF-005); fehlt, solange nie etwas von einem
    /// kam.
    pub traffic: Option<TrafficStatusView>,
    /// Die Ebenen (UX-004): Kacheln, Farbschema und Ausrichtung.
    pub layers: LayersView,
    /// Das Menü dieses Bereichs (UX-007).
    pub menu: MenuView,
    /// In der Planung: ob die Seite oder die Karte zu sehen ist (UX-010).
    pub plan_view: PlanViewKind,
    /// In der Planung: der offene Schritt; von der Karte führt „Plan“ in
    /// ihn zurück.
    pub plan_step: PlanStepKind,
    /// Ob der Pilot das Höhenprofil der Seite Planung aus- oder eingeklappt
    /// hat (UX-010); fehlt, solange er nicht gewählt hat: Dann richtet sich
    /// die Seite nach dem Format.
    pub plan_profile_open: Option<bool>,
    /// Die offenen Seiten über dem Bereich (UX-021), die unterste zuerst,
    /// die sichtbare zuletzt. Leer, solange der Bereich selbst zu sehen
    /// ist.
    pub pages: Vec<PageFrameView>,
    /// Das sichtbare Blatt über der Karte (UX-030) mit seiner Höhe; fehlt,
    /// solange keines offen ist oder eine Seite darüber liegt.
    pub sheet: Option<SheetFrameView>,
    /// Was sich an der Route im Flug ändern lässt (UX-031): je Wegpunkt,
    /// was seine Zeile im Navlog anbietet, und was „Rückgängig“
    /// zurücknimmt. Fehlt außerhalb des Flugs.
    pub route_changes: Option<RouteChangesView>,
    /// In der Nachbereitung: ob die Seite oder die Karte zu sehen ist
    /// (UX-021).
    pub debrief_view: PlanViewKind,
    /// Die Meldungen links oben, von oben nach unten (UX-003).
    pub messages: Vec<MessageView>,
    /// Das Feld Flugdaten (UX-002); fehlt in Bereichen ohne es und wenn die
    /// Ebene „Flugdaten“ aus ist.
    pub flight_data: Option<FlightDataView>,
    /// Die Quellenzeile unten links (UX-009). Sie steht immer da.
    pub sources: SourceLineView,
}

/// Eine Kachel unter „Ebenen“.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LayerKind {
    /// Das Niederschlagsradar.
    Radar,
    /// Die Wetterstationen.
    Metar,
    /// Der Verkehr vom Empfänger.
    Traffic,
    /// Gebiete und Punkte aus NOTAM.
    Notam,
    /// Die Lufträume.
    Airspaces,
    /// Die Schummerung des Geländes.
    Terrain,
    /// Das Feld Flugdaten.
    FlightData,
    /// Der nächste Wegpunkt im Feld Flugdaten.
    Waypoint,
    /// Das Band mit dem Höhenprofil.
    Profile,
}

impl From<Layer> for LayerKind {
    fn from(layer: Layer) -> Self {
        match layer {
            Layer::Radar => Self::Radar,
            Layer::Metar => Self::Metar,
            Layer::Traffic => Self::Traffic,
            Layer::Notam => Self::Notam,
            Layer::Airspaces => Self::Airspaces,
            Layer::Terrain => Self::Terrain,
            Layer::FlightData => Self::FlightData,
            Layer::Waypoint => Self::Waypoint,
            Layer::Profile => Self::Profile,
        }
    }
}

impl From<LayerKind> for Layer {
    fn from(layer: LayerKind) -> Self {
        match layer {
            LayerKind::Radar => Self::Radar,
            LayerKind::Metar => Self::Metar,
            LayerKind::Traffic => Self::Traffic,
            LayerKind::Notam => Self::Notam,
            LayerKind::Airspaces => Self::Airspaces,
            LayerKind::Terrain => Self::Terrain,
            LayerKind::FlightData => Self::FlightData,
            LayerKind::Waypoint => Self::Waypoint,
            LayerKind::Profile => Self::Profile,
        }
    }
}

/// Die Wahl des Farbschemas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ThemeChoiceKind {
    /// Immer die helle Karte.
    Day,
    /// Immer die dunkle Karte.
    Night,
    /// Nach dem Stand der Sonne am Ort des Flugzeugs.
    Auto,
}

impl From<ThemeChoice> for ThemeChoiceKind {
    fn from(choice: ThemeChoice) -> Self {
        match choice {
            ThemeChoice::Day => Self::Day,
            ThemeChoice::Night => Self::Night,
            ThemeChoice::Auto => Self::Auto,
        }
    }
}

impl From<ThemeChoiceKind> for ThemeChoice {
    fn from(choice: ThemeChoiceKind) -> Self {
        match choice {
            ThemeChoiceKind::Day => Self::Day,
            ThemeChoiceKind::Night => Self::Night,
            ThemeChoiceKind::Auto => Self::Auto,
        }
    }
}

/// Das QNH, mit dem gerechnet wird, als Zeile im Navlog im Flug.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct QnhLineView {
    /// Der Wert mit Einheit: `1016 hPa`, ohne QNH `nicht gesetzt`.
    pub value: String,
    /// Woher er stammt: `eingegeben` oder `von EDDB, 15 NM entfernt,
    /// Meldung 12 min alt`; ohne QNH, was dann gilt.
    pub origin: String,
    /// Ob der Pilot es eingegeben hat und es sich zurücknehmen lässt.
    pub entered: bool,
    /// Wert und Herkunft als ein Satz für die Sprachausgabe.
    pub spoken: String,
}

/// Eine Kachel, wie die App sie zeichnet.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LayerTileView {
    /// Die Ebene.
    pub layer: LayerKind,
    /// Ihre Beschriftung, z.B. `Lufträume`.
    pub label: String,
    /// Ob sie gewählt ist.
    pub on: bool,
    /// Ob ein Tipp auf sie gerade etwas ändert; sonst ist sie blass.
    pub enabled: bool,
}

/// Eine Gruppe von Kacheln mit ihrer Beschriftung.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LayerGroupView {
    /// Die Beschriftung: `Karteninhalt` oder `Anzeige`.
    pub label: String,
    /// Die Kacheln der Gruppe.
    pub tiles: Vec<LayerTileView>,
}

/// Eine Wahl des Farbschemas in der Auswahl.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ThemeOptionView {
    /// Die Wahl.
    pub choice: ThemeChoiceKind,
    /// Ihre Beschriftung: `Tag`, `Nacht`, `Automatisch`.
    pub label: String,
    /// Ob sie gewählt ist.
    pub selected: bool,
}

/// Eine Ausrichtung der Karte in der Auswahl.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct OrientationOptionView {
    /// Ob der Kurs über Grund oben ist; sonst Norden.
    pub track_up: bool,
    /// Die Beschriftung: `Kurs oben` oder `Nord oben`.
    pub label: String,
    /// Ob sie gewählt ist.
    pub selected: bool,
}

/// Was hinter dem Knopf „Ebenen“ liegt (UX-004).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LayersView {
    /// Die Gruppen mit ihren Kacheln: Karteninhalt, Anzeige. Eine Gruppe
    /// ohne Kachel in diesem Bereich fehlt.
    pub groups: Vec<LayerGroupView>,
    /// Beschriftung der dritten Gruppe: `Darstellung`.
    pub appearance_label: String,
    /// Die Auswahl des Farbschemas.
    pub themes: Vec<ThemeOptionView>,
    /// Die Auswahl der Ausrichtung.
    pub orientations: Vec<OrientationOptionView>,
    /// Ob das Band mit dem Höhenprofil zu sehen ist.
    pub profile: bool,
    /// Ändert sich, wann immer sich ändert, was die Karte zeichnet. Dann
    /// holt die App [`FlightDeck::map_layers`] neu.
    pub map_stamp: u64,
}

/// Eine Schicht des Kartenstils, die zu einer Ebene gehört.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MapLayerView {
    /// Name der Schicht im Stil.
    pub id: String,
    /// Ob sie zu sehen ist.
    pub visible: bool,
}

/// Eine Zeile im Menü unter den drei Bereichen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MenuEntryKind {
    /// Die Liste der Flüge.
    Flights,
    /// Die Liste der Flugzeuge.
    Aircraft,
    /// Die Checklisten.
    Checklists,
    /// Das Navlog im Flug.
    Navlog,
    /// Das Logbuch.
    Logbook,
    /// Die Einstellungen.
    Settings,
}

impl From<MenuEntry> for MenuEntryKind {
    fn from(entry: MenuEntry) -> Self {
        match entry {
            MenuEntry::Flights => Self::Flights,
            MenuEntry::Aircraft => Self::Aircraft,
            MenuEntry::Checklists => Self::Checklists,
            MenuEntry::Navlog => Self::Navlog,
            MenuEntry::Logbook => Self::Logbook,
            MenuEntry::Settings => Self::Settings,
        }
    }
}

/// Ein Schritt der Planung (UX-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PlanStepKind {
    /// Wegpunkte, Flughöhe, Abflugzeit, Lufträume und Gelände.
    Route,
    /// Flugzeug, Beladung, Masse und Schwerpunkt, Kraftstoff.
    Aircraft,
    /// Legs, Etappen, Wind, Zeiten, Tageslicht und Frequenzen.
    Navlog,
    /// Die Liste „Briefing“ und „Flug starten“.
    Briefing,
}

impl From<PlanStep> for PlanStepKind {
    fn from(step: PlanStep) -> Self {
        match step {
            PlanStep::Route => Self::Route,
            PlanStep::Aircraft => Self::Aircraft,
            PlanStep::Navlog => Self::Navlog,
            PlanStep::Briefing => Self::Briefing,
        }
    }
}

impl From<PlanStepKind> for PlanStep {
    fn from(step: PlanStepKind) -> Self {
        match step {
            PlanStepKind::Route => Self::Route,
            PlanStepKind::Aircraft => Self::Aircraft,
            PlanStepKind::Navlog => Self::Navlog,
            PlanStepKind::Briefing => Self::Briefing,
        }
    }
}

/// Was in der Planung zu sehen ist (UX-010).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PlanViewKind {
    /// Die Seite mit den vier Schritten.
    Page,
    /// Die Karte; „Plan“ führt zurück.
    Map,
}

impl From<PlanView> for PlanViewKind {
    fn from(view: PlanView) -> Self {
        match view {
            PlanView::Page => Self::Page,
            PlanView::Map => Self::Map,
        }
    }
}

impl From<PlanViewKind> for PlanView {
    fn from(view: PlanViewKind) -> Self {
        match view {
            PlanViewKind::Page => Self::Page,
            PlanViewKind::Map => Self::Map,
        }
    }
}

/// Wie ein Wert im Ergebnis der Planung zu lesen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ResultToneKind {
    /// Ein Wert ohne Urteil.
    Plain,
    /// Geprüft und in Ordnung.
    Good,
    /// Der Pilot muss etwas wissen.
    Caution,
    /// So geht es nicht.
    Problem,
}

/// Ein Wert im Feld mit dem Ergebnis der Planung.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ResultCellView {
    /// Was der Wert ist, z.B. `Strecke`.
    pub label: String,
    /// Der Wert, z.B. `68,2`; `–`, wenn es keinen gibt.
    pub value: String,
    /// Die Einheit, z.B. `NM`; leer, wenn der Wert keine hat.
    pub unit: String,
    /// Was klein darunter steht: das Urteil in einem Wort oder der Grund,
    /// warum der Wert fehlt. Leer, wenn es nichts zu sagen gibt.
    pub note: String,
    /// Wie die Notiz zu lesen ist.
    pub tone: ResultToneKind,
    /// Der Wert in Worten, für VoiceOver.
    pub spoken: String,
}

impl From<&ResultCell> for ResultCellView {
    fn from(cell: &ResultCell) -> Self {
        Self {
            label: cell.label.to_owned(),
            value: cell.value.clone(),
            unit: cell.unit.to_owned(),
            note: cell.note.clone(),
            tone: match cell.tone {
                ResultTone::Plain => ResultToneKind::Plain,
                ResultTone::Good => ResultToneKind::Good,
                ResultTone::Caution => ResultToneKind::Caution,
                ResultTone::Problem => ResultToneKind::Problem,
            },
            spoken: cell.spoken(),
        }
    }
}

/// Der Stand eines Schritts der Planung in drei Stufen (UX-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum StepStateKind {
    /// Alles da, nichts gemeldet: ein Haken.
    Complete,
    /// Eine Angabe fehlt oder es gibt einen Hinweis zum Durchsehen: ein
    /// ruhiges Zeichen ohne Warnfarbe.
    Open,
    /// Etwas steht dem Flug entgegen: ein Warnzeichen.
    Problem,
}

impl From<StepState> for StepStateKind {
    fn from(state: StepState) -> Self {
        match state {
            StepState::Complete => Self::Complete,
            StepState::Open => Self::Open,
            StepState::Problem => Self::Problem,
        }
    }
}

/// Ein Punkt, der in einem Schritt offen ist (UX-011).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct OpenPointView {
    /// Der Punkt in einem Satz.
    pub text: String,
    /// Ob er dem Flug entgegensteht: Dann steht er mit Warnzeichen da,
    /// sonst ruhig.
    pub problem: bool,
}

impl From<&OpenPoint> for OpenPointView {
    fn from(point: &OpenPoint) -> Self {
        Self {
            text: point.text.clone(),
            problem: point.level == PointLevel::Problem,
        }
    }
}

/// Ein Reiter der Planung mit seinem Stand (UX-011).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlanStepView {
    /// Der Schritt.
    pub step: PlanStepKind,
    /// Die Nummer auf dem Reiter, ab 1.
    pub number: u32,
    /// Die Beschriftung.
    pub label: String,
    /// Der Stand: Haken, ruhiges Zeichen oder Warnzeichen.
    pub state: StepStateKind,
    /// Das Wort zum Zeichen: `vollständig`, `offen` oder `Problem`.
    pub state_label: String,
    /// Was offen ist, ein Satz je Punkt, die Probleme zuerst.
    pub open: Vec<OpenPointView>,
    /// Der Stand in wenigen Worten, als Überschrift über den Punkten:
    /// `1 Problem, 2 Punkte offen`.
    pub summary: String,
    /// Der Reiter in Worten, für VoiceOver.
    pub spoken: String,
}

impl From<&StepStatus> for PlanStepView {
    fn from(status: &StepStatus) -> Self {
        Self {
            step: status.step.into(),
            number: u32::try_from(status.step.number()).unwrap_or(u32::MAX),
            label: status.step.label().to_owned(),
            state: status.state.into(),
            state_label: status.state.label().to_owned(),
            open: status.open.iter().map(OpenPointView::from).collect(),
            summary: status.summary(),
            spoken: status.spoken(),
        }
    }
}

/// Die Seite Planung (UX-010, UX-011).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlanPageView {
    /// Seite oder Karte.
    pub view: PlanViewKind,
    /// Der offene Schritt.
    pub step: PlanStepKind,
    /// Der Flug als Überschrift: `EDAZ → EDDC`, ohne Route `Neuer Flug`.
    pub title: String,
    /// Klein darunter: Datum, Abflugzeit und Flugzeug.
    pub subtitle: String,
    /// Das Ergebnis in einem Feld, von links nach rechts.
    pub result: Vec<ResultCellView>,
    /// Die vier Reiter mit ihrem Stand.
    pub steps: Vec<PlanStepView>,
    /// Die Beschriftung des Knopfs unten rechts: `Weiter` oder `Flug
    /// starten`.
    pub primary_label: String,
    /// Wohin „Weiter“ führt; fehlt im letzten Schritt: Dann startet der
    /// Knopf den Flug.
    pub next_step: Option<PlanStepKind>,
    /// Der graue Knopf links neben „Flug starten“: `Simulieren` (UX-040,
    /// [`FlightDeck::start_simulation`]). Fehlt in den anderen Schritten
    /// und solange die Simulation läuft.
    pub simulate_label: Option<String>,
    /// Der Weg zurück auf die Seite, von der eine fehlende Angabe in die
    /// Planung geführt hat (FPL-002); fehlt, wenn der Pilot von selbst in
    /// der Planung ist.
    pub back_to: Option<PlanReturnView>,
}

impl From<&PlanPage> for PlanPageView {
    fn from(page: &PlanPage) -> Self {
        Self {
            view: page.place.view.into(),
            step: page.place.step.into(),
            title: page.title.clone(),
            subtitle: page.subtitle.clone(),
            result: page.result.iter().map(Into::into).collect(),
            steps: page.steps.iter().map(Into::into).collect(),
            primary_label: page.primary.label().to_owned(),
            next_step: match page.primary {
                PlanPrimary::Next(step) => Some(step.into()),
                PlanPrimary::StartFlight => None,
            },
            simulate_label: page.simulate.map(str::to_owned),
            back_to: page.back_to.map(|back| PlanReturnView {
                page: back.page.into(),
                label: back.label.to_owned(),
            }),
        }
    }
}

/// Der Knopf, der aus der Planung zurück auf eine Seite führt (FPL-002):
/// Er öffnet `page` mit `page_open`.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PlanReturnView {
    /// Die Seite.
    pub page: PageRef,
    /// Die Beschriftung, z.B. `Zurück zum Flugplan`.
    pub label: String,
}

/// Die Simulation, solange sie läuft oder angehalten ist (UX-040).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SimulationView {
    /// Ob sie angehalten ist.
    pub paused: bool,
    /// Das Wort am Rahmen: `Simulation`, angehalten `Simulation
    /// angehalten`.
    pub title: String,
    /// Der Satz dazu: `Die Position ist nicht echt`.
    pub detail: String,
}

/// Ein Abschnitt der Einstellungen (UX-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum SettingsSectionKind {
    /// Pakete auf dem Gerät und auf der Ablage.
    Data,
    /// Wetter, Höhenwind und NOTAM.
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

impl From<SettingsSection> for SettingsSectionKind {
    fn from(section: SettingsSection) -> Self {
        match section {
            SettingsSection::Data => Self::Data,
            SettingsSection::Weather => Self::Weather,
            SettingsSection::Traffic => Self::Traffic,
            SettingsSection::Alerts => Self::Alerts,
            SettingsSection::Sources => Self::Sources,
            SettingsSection::About => Self::About,
        }
    }
}

impl From<SettingsSectionKind> for SettingsSection {
    fn from(section: SettingsSectionKind) -> Self {
        match section {
            SettingsSectionKind::Data => Self::Data,
            SettingsSectionKind::Weather => Self::Weather,
            SettingsSectionKind::Traffic => Self::Traffic,
            SettingsSectionKind::Alerts => Self::Alerts,
            SettingsSectionKind::Sources => Self::Sources,
            SettingsSectionKind::About => Self::About,
        }
    }
}

/// Ein Abschnitt der Einstellungen mit seiner Überschrift.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SettingsSectionView {
    /// Der Abschnitt.
    pub section: SettingsSectionKind,
    /// Seine Überschrift, z.B. `Wetter und NOTAM`.
    pub title: String,
}

/// Die Abschnitte der Einstellungen in ihrer festen Reihenfolge (UX-021).
#[uniffi::export]
#[must_use]
pub fn settings_sections() -> Vec<SettingsSectionView> {
    SettingsSection::ALL
        .into_iter()
        .map(|section| SettingsSectionView {
            section: section.into(),
            title: section.title().to_owned(),
        })
        .collect()
}

/// Eine Seite über dem Bereich (UX-021).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum PageRef {
    /// Die Liste der Flüge.
    Flights,
    /// Die Liste der Flugzeuge.
    Aircraft,
    /// Die Angaben eines Flugzeugs; ohne Kennung ein neues.
    AircraftEdit {
        /// Das Flugzeug.
        aircraft: Option<u64>,
    },
    /// Das Beladeblatt des Flugzeugs der Seite darunter.
    LoadSheet,
    /// Eine Checkliste eines Flugzeugs; ohne Kennung eine neue.
    ChecklistEdit {
        /// Das Flugzeug.
        aircraft: u64,
        /// Die Checkliste.
        checklist: Option<u64>,
    },
    /// Das Logbuch.
    Logbook,
    /// Ein Flug des Logbuchs.
    LogEntry {
        /// Der Eintrag.
        entry: u64,
    },
    /// Die Einstellungen, auf Wunsch bei einem Abschnitt.
    Settings {
        /// Der Abschnitt, bei dem die Seite beginnt.
        section: Option<SettingsSectionKind>,
    },
    /// Die NOTAM zum offenen Flug.
    Notams,
    /// Der Flugplan zum offenen Flug.
    FlightPlan,
}

impl From<Page> for PageRef {
    fn from(page: Page) -> Self {
        match page {
            Page::Flights => Self::Flights,
            Page::Aircraft => Self::Aircraft,
            Page::AircraftEdit { aircraft } => Self::AircraftEdit {
                aircraft: aircraft.map(|id| id.0),
            },
            Page::LoadSheet => Self::LoadSheet,
            Page::ChecklistEdit {
                aircraft,
                checklist,
            } => Self::ChecklistEdit {
                aircraft: aircraft.0,
                checklist: checklist.map(|id| id.0),
            },
            Page::Logbook => Self::Logbook,
            Page::LogEntry { entry } => Self::LogEntry { entry: entry.0 },
            Page::Settings { section } => Self::Settings {
                section: section.map(Into::into),
            },
            Page::Notams => Self::Notams,
            Page::FlightPlan => Self::FlightPlan,
        }
    }
}

impl From<PageRef> for Page {
    fn from(page: PageRef) -> Self {
        match page {
            PageRef::Flights => Self::Flights,
            PageRef::Aircraft => Self::Aircraft,
            PageRef::AircraftEdit { aircraft } => Self::AircraftEdit {
                aircraft: aircraft.map(AircraftId),
            },
            PageRef::LoadSheet => Self::LoadSheet,
            PageRef::ChecklistEdit {
                aircraft,
                checklist,
            } => Self::ChecklistEdit {
                aircraft: AircraftId(aircraft),
                checklist: checklist.map(ChecklistId),
            },
            PageRef::Logbook => Self::Logbook,
            PageRef::LogEntry { entry } => Self::LogEntry {
                entry: LogEntryId(entry),
            },
            PageRef::Settings { section } => Self::Settings {
                section: section.map(Into::into),
            },
            PageRef::Notams => Self::Notams,
            PageRef::FlightPlan => Self::FlightPlan,
        }
    }
}

/// Eine offene Seite mit dem, was ihr Kopf zeigt (UX-021).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PageFrameView {
    /// Die Seite.
    pub page: PageRef,
    /// Die Überschrift: ein Substantiv.
    pub title: String,
    /// Klein darunter: wovon die Seite handelt; leer, wenn es nichts zu
    /// sagen gibt.
    pub subtitle: String,
    /// Die Beschriftung des Knopfs unten rechts; fehlt, wenn die Seite
    /// keinen hat.
    pub primary: Option<String>,
}

impl From<&PageFrame> for PageFrameView {
    fn from(frame: &PageFrame) -> Self {
        Self {
            page: frame.page.into(),
            title: frame.title.to_owned(),
            subtitle: frame.subtitle.clone(),
            primary: frame.primary.map(str::to_owned),
        }
    }
}

/// Ein Blatt über der Karte (UX-030).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum SheetRef {
    /// Die Auskunft zu einem Flugplatz.
    Airport {
        /// Der Flugplatz in den Daten.
        key: PointKeyView,
    },
    /// Die nächsten Flugplätze zur eigenen Position.
    Nearest,
    /// „Was ist hier“ zum angetippten Ort.
    Inspection,
    /// Das Navlog im Flug.
    Navlog,
    /// Die Checklisten des offenen Flugs.
    Checklists,
    /// Eine Checkliste zum Abhaken.
    Checklist {
        /// Die Checkliste.
        checklist: u64,
    },
}

impl From<&Sheet> for SheetRef {
    fn from(sheet: &Sheet) -> Self {
        match sheet {
            Sheet::Airport { key } => Self::Airport { key: key.into() },
            Sheet::Nearest => Self::Nearest,
            Sheet::Inspection => Self::Inspection,
            Sheet::Navlog => Self::Navlog,
            Sheet::Checklists => Self::Checklists,
            Sheet::Checklist { checklist } => Self::Checklist {
                checklist: checklist.0,
            },
        }
    }
}

impl TryFrom<SheetRef> for Sheet {
    type Error = AppError;

    fn try_from(sheet: SheetRef) -> Result<Self, AppError> {
        Ok(match sheet {
            SheetRef::Airport { key } => Self::Airport {
                key: key.try_into()?,
            },
            SheetRef::Nearest => Self::Nearest,
            SheetRef::Inspection => Self::Inspection,
            SheetRef::Navlog => Self::Navlog,
            SheetRef::Checklists => Self::Checklists,
            SheetRef::Checklist { checklist } => Self::Checklist {
                checklist: ChecklistId(checklist),
            },
        })
    }
}

/// Wie hoch ein Blatt steht (UX-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum SheetHeightKind {
    /// Niedrig.
    Low,
    /// Die mittlere Höhe.
    Half,
    /// Hoch; auch dann bleibt oben Platz für Karte und Meldungen.
    High,
}

impl From<SheetHeight> for SheetHeightKind {
    fn from(height: SheetHeight) -> Self {
        match height {
            SheetHeight::Low => Self::Low,
            SheetHeight::Half => Self::Half,
            SheetHeight::High => Self::High,
        }
    }
}

impl From<SheetHeightKind> for SheetHeight {
    fn from(height: SheetHeightKind) -> Self {
        match height {
            SheetHeightKind::Low => Self::Low,
            SheetHeightKind::Half => Self::Half,
            SheetHeightKind::High => Self::High,
        }
    }
}

/// Das sichtbare Blatt mit dem, was sein Kopf zeigt (UX-030).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SheetFrameView {
    /// Das Blatt.
    pub sheet: SheetRef,
    /// Die Überschrift.
    pub title: String,
    /// Klein darunter: wovon das Blatt handelt; leer, wenn es nichts zu
    /// sagen gibt.
    pub subtitle: String,
    /// Wie hoch das Blatt steht.
    pub height: SheetHeightKind,
    /// Der Anteil an der Höhe des Bildschirms, den es einnimmt, wenn es
    /// die ganze Breite hat: im Hochformat.
    pub fraction: f64,
    /// Der Anteil, wenn es neben der Karte steht: im Querformat unten
    /// links.
    pub fraction_beside_map: f64,
    /// Die nächste Höhe nach oben; fehlt beim höchsten.
    pub higher: Option<SheetHeightKind>,
    /// Die nächste Höhe nach unten; fehlt beim niedrigsten.
    pub lower: Option<SheetHeightKind>,
    /// Ob unter ihm noch ein Blatt liegt: Dann steht davor „Zurück“.
    pub has_back: bool,
}

impl From<&SheetFrame> for SheetFrameView {
    fn from(frame: &SheetFrame) -> Self {
        Self {
            sheet: (&frame.sheet).into(),
            title: frame.title.clone(),
            subtitle: frame.subtitle.clone(),
            height: frame.height.into(),
            fraction: frame.fraction,
            fraction_beside_map: frame.fraction_beside_map,
            higher: frame.height.higher().map(Into::into),
            lower: frame.height.lower().map(Into::into),
            has_back: frame.has_back,
        }
    }
}

/// Was das Navlog im Flug zu einem Wegpunkt anbietet (UX-031).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct WaypointOfferView {
    /// „Direct-To“: geradewegs von der eigenen Position dorthin.
    pub direct: bool,
    /// „Entfernen“: nur voraus, und nur solange ein Leg bleibt.
    pub remove: bool,
}

/// Was sich an der Route im Flug ändern lässt (UX-031).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RouteChangesView {
    /// Je Wegpunkt der Route, was seine Zeile anbietet.
    pub waypoints: Vec<WaypointOfferView>,
    /// Ob sich voraus ein Wegpunkt einfügen lässt.
    pub insert: bool,
    /// Was „Rückgängig“ zurücknimmt, z.B. `EDAK entfernt`; fehlt, wenn es
    /// nichts zurückzunehmen gibt.
    pub undo: Option<String>,
}

impl From<&RouteChanges> for RouteChangesView {
    fn from(changes: &RouteChanges) -> Self {
        Self {
            waypoints: changes
                .waypoints
                .iter()
                .map(|offer| WaypointOfferView {
                    direct: offer.direct,
                    remove: offer.remove,
                })
                .collect(),
            insert: changes.insert,
            undo: changes.undo.clone(),
        }
    }
}

/// Was sich mit einer Zeile einer Liste tun lässt (UX-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum RowActionKind {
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

/// Eine Aktion einer Zeile mit ihrem Wort.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RowActionView {
    /// Die Aktion.
    pub action: RowActionKind,
    /// Das Wort auf dem Knopf, z.B. `Ändern`.
    pub label: String,
    /// Ob sie etwas wegnimmt, das sich nicht zurückholen lässt.
    pub destructive: bool,
}

impl From<RowAction> for RowActionView {
    fn from(action: RowAction) -> Self {
        Self {
            action: match action {
                RowAction::Open => RowActionKind::Open,
                RowAction::Edit => RowActionKind::Edit,
                RowAction::Choose => RowActionKind::Choose,
                RowAction::Duplicate => RowActionKind::Duplicate,
                RowAction::ReturnFlight => RowActionKind::ReturnFlight,
                RowAction::MoveUp => RowActionKind::MoveUp,
                RowAction::MoveDown => RowActionKind::MoveDown,
                RowAction::Delete => RowActionKind::Delete,
            },
            label: action.label().to_owned(),
            destructive: action.destructive(),
        }
    }
}

/// Was eine Zeile einer Liste anbietet (UX-020): die Hauptaktion als Knopf
/// mit Wort, der Rest hinter dem Knopf mit den drei Punkten.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RowOfferView {
    /// Die Hauptaktion.
    pub main: RowActionView,
    /// Eine zweite Aktion, die ebenfalls als Knopf mit Wort in der Zeile
    /// steht.
    pub also: Option<RowActionView>,
    /// Was hinter dem Knopf mit den drei Punkten steht; Löschen zuletzt.
    pub more: Vec<RowActionView>,
    /// Woran die gewählte Zeile zu erkennen ist: `geöffnet` oder `gewählt`.
    pub mark: Option<String>,
    /// Die Rückfrage vor dem Löschen, z.B. `Flug EDAZ → EDDC löschen?`.
    pub delete_question: Option<String>,
    /// Was beim Löschen verloren geht und was bleibt.
    pub delete_consequence: Option<String>,
}

impl From<RowOffer> for RowOfferView {
    fn from(offer: RowOffer) -> Self {
        Self {
            main: offer.main.into(),
            also: offer.also.map(Into::into),
            more: offer.more.iter().copied().map(Into::into).collect(),
            mark: offer.mark.map(str::to_owned),
            delete_question: offer.delete.as_ref().map(|ask| ask.question.clone()),
            delete_consequence: offer.delete.map(|ask| ask.consequence),
        }
    }
}

/// Eine Zeile aus Beschriftung und Wert in der Nachbereitung.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DebriefLineView {
    /// Was der Wert ist, z.B. `Abheben`.
    pub label: String,
    /// Der Wert; `–`, wenn es keinen gibt.
    pub value: String,
}

impl From<&DebriefLine> for DebriefLineView {
    fn from(line: &DebriefLine) -> Self {
        Self {
            label: line.label.to_owned(),
            value: line.value.clone(),
        }
    }
}

/// Die Seite Nachbereitung (UX-021).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DebriefPageView {
    /// Seite oder Karte.
    pub view: PlanViewKind,
    /// Die Überschrift.
    pub title: String,
    /// Klein darunter: Strecke, Flugzeug und wann der Flug beendet wurde.
    pub subtitle: String,
    /// Die Zahlen des letzten Flugs in einem Feld: Flugzeit, Strecke,
    /// Blockzeit, Landungen.
    pub result: Vec<ResultCellView>,
    /// Die Uhrzeiten des Flugs; leer ohne Flug.
    pub times: Vec<DebriefLineView>,
    /// Der Eintrag des Flugs im Logbuch; leer, wenn es keinen gibt.
    pub entry: Vec<DebriefLineView>,
    /// Was am Eintrag offen ist, mit der Stufe aus der Liste „Briefing“.
    pub open: Vec<DebriefPointView>,
    /// Was der Pilot zu den Zahlen wissen muss, in ganzen Sätzen.
    pub notes: Vec<String>,
    /// Die Beschriftung des Knopfs unten rechts: `Ins Logbuch` oder
    /// `Logbuch`.
    pub primary_label: String,
    /// Die Seite, die er öffnet: der Eintrag des Flugs oder das Logbuch.
    pub primary_page: PageRef,
}

/// Ein Punkt, der am Eintrag im Logbuch offen ist (UX-021).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DebriefPointView {
    /// Der Punkt in einem Satz.
    pub text: String,
    /// Die Stufe, wie in der Liste „Briefing“: Die Oberfläche zeichnet
    /// dasselbe Zeichen.
    pub state: BriefingStateView,
    /// Die Stufe als Wort, für VoiceOver: `Hinweis`.
    pub state_label: String,
}

impl From<&DebriefPoint> for DebriefPointView {
    fn from(point: &DebriefPoint) -> Self {
        Self {
            text: point.text.clone(),
            state: point.state.into(),
            state_label: point.state.to_string(),
        }
    }
}

impl From<&DebriefPage> for DebriefPageView {
    fn from(page: &DebriefPage) -> Self {
        Self {
            view: page.view.into(),
            title: page.title.to_owned(),
            subtitle: page.subtitle.clone(),
            result: page.result.iter().map(Into::into).collect(),
            times: page.times.iter().map(Into::into).collect(),
            entry: page.entry.iter().map(Into::into).collect(),
            open: page.open.iter().map(Into::into).collect(),
            notes: page.notes.clone(),
            primary_label: page.primary.label.to_owned(),
            primary_page: match page.primary.target {
                DebriefTarget::Entry(entry) => PageRef::LogEntry { entry: entry.0 },
                DebriefTarget::Logbook => PageRef::Logbook,
            },
        }
    }
}

/// Ein Bereich im Menü.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MenuPhaseView {
    /// Der Bereich.
    pub phase: PhaseKind,
    /// Sein Name.
    pub label: String,
    /// Ob die App in diesem Bereich ist: Er hat den Haken.
    pub current: bool,
}

/// Eine Zeile im Menü.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MenuItemView {
    /// Wohin sie führt.
    pub entry: MenuEntryKind,
    /// Ihre Beschriftung.
    pub label: String,
    /// Was klein darunter steht, z.B. `Reiseflug, 2 von 6`.
    pub detail: Option<String>,
}

impl From<&MenuItem> for MenuItemView {
    fn from(item: &MenuItem) -> Self {
        Self {
            entry: item.entry.into(),
            label: item.entry.label().to_owned(),
            detail: item.detail.clone(),
        }
    }
}

/// Das Menü (UX-007): drei Gruppen ohne Überschriften.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MenuView {
    /// Die drei Bereiche.
    pub phases: Vec<MenuPhaseView>,
    /// Was zum jetzigen Bereich gehört.
    pub items: Vec<MenuItemView>,
    /// Die Einstellungen.
    pub settings: MenuItemView,
}

impl From<&Menu> for MenuView {
    fn from(menu: &Menu) -> Self {
        Self {
            phases: menu
                .phases
                .iter()
                .map(|entry| MenuPhaseView {
                    phase: entry.phase.into(),
                    label: entry.phase.to_string(),
                    current: entry.current,
                })
                .collect(),
            items: menu.items.iter().map(Into::into).collect(),
            settings: (&menu.settings).into(),
        }
    }
}

/// Was eine Meldung ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MessageKindView {
    /// Eine Luftraumwarnung.
    Alert,
    /// Die nächste Zone.
    NextZone,
    /// Keine Position.
    Position,
    /// Die Position stammt aus der Simulation.
    Simulation,
    /// Die Position ist ungenau.
    Accuracy,
    /// Die Lufträume werden nicht überwacht.
    Monitoring,
    /// Der Verkehrsempfänger ist stumm.
    Traffic,
    /// Ein Hinweis zu den Daten.
    Data,
    /// Ein laufendes Direct-To.
    DirectTo,
    /// Eine Änderung der Route im Flug, die sich zurücknehmen lässt.
    RouteChange,
    /// Die Hervorhebung auf der Karte.
    Highlight,
    /// Das Angebot, den Flug zu beenden.
    EndFlight,
    /// Die Zeile mit der Zahl der übrigen Meldungen.
    More,
    /// Die Simulation hat von selbst geendet, weil sich das Flugzeug
    /// wirklich bewegt (UX-040).
    SimulationEnded,
    /// Das Angebot, das Blatt zum Zielplatz zu öffnen (UX-041).
    Arrival,
}

impl From<MessageKind> for MessageKindView {
    fn from(kind: MessageKind) -> Self {
        match kind {
            MessageKind::Alert => Self::Alert,
            MessageKind::NextZone => Self::NextZone,
            MessageKind::Position => Self::Position,
            MessageKind::Simulation => Self::Simulation,
            MessageKind::Accuracy => Self::Accuracy,
            MessageKind::Monitoring => Self::Monitoring,
            MessageKind::Traffic => Self::Traffic,
            MessageKind::Data => Self::Data,
            MessageKind::DirectTo => Self::DirectTo,
            MessageKind::RouteChange => Self::RouteChange,
            MessageKind::Highlight => Self::Highlight,
            MessageKind::EndFlight => Self::EndFlight,
            MessageKind::More => Self::More,
            MessageKind::SimulationEnded => Self::SimulationEnded,
            MessageKind::Arrival => Self::Arrival,
        }
    }
}

/// Wie dringend eine Meldung ist; danach richtet sich die Farbe des Felds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MessageToneView {
    /// Rot.
    Warning,
    /// Amber.
    Caution,
    /// Blau.
    Notice,
    /// Ohne Farbe.
    Plain,
}

impl From<MessageTone> for MessageToneView {
    fn from(tone: MessageTone) -> Self {
        match tone {
            MessageTone::Warning => Self::Warning,
            MessageTone::Caution => Self::Caution,
            MessageTone::Notice => Self::Notice,
            MessageTone::Plain => Self::Plain,
        }
    }
}

/// Was ein Tipp auf eine Meldung tut.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum MessageActionView {
    /// Nichts.
    None,
    /// Bestätigt die Warnung zu diesem Luftraum.
    Acknowledge {
        /// Kürzel der Quelle des Luftraums.
        source: String,
        /// Seine Kennung in der Quelle.
        record_id: String,
    },
    /// Zeigt den Luftraum auf der Karte.
    ShowAirspace {
        /// Kürzel der Quelle des Luftraums.
        source: String,
        /// Seine Kennung in der Quelle.
        record_id: String,
    },
    /// Nimmt den Hinweis auf den stummen Empfänger weg.
    ForgetReceiver,
    /// Beendet das Direct-To oder kehrt zur Route zurück.
    EndDirectTo,
    /// Nimmt die letzte Änderung der Route im Flug zurück.
    UndoRouteChange,
    /// Nimmt die Hervorhebung von der Karte.
    ClearHighlight,
    /// Beendet den Flug.
    EndFlight,
    /// Zeigt alle Meldungen.
    ShowAll,
    /// Hält die Simulation an ([`FlightDeck::pause_simulation`]).
    PauseSimulation,
    /// Setzt die Simulation fort ([`FlightDeck::resume_simulation`]).
    ResumeSimulation,
    /// Beendet die Simulation ([`FlightDeck::end_simulation`]).
    EndSimulation,
    /// Öffnet das Blatt zu diesem Flugplatz ([`FlightDeck::open_sheet`]):
    /// das Angebot kurz vor dem Ziel (UX-041).
    OpenAirport {
        /// Der Flugplatz.
        key: PointKeyView,
    },
    /// „Laden“ an einem angebotenen Paket (APP-008): Die App meldet es mit
    /// [`FlightDeck::updates_accept`] und lädt es wie unter
    /// „Einstellungen“.
    LoadPackage {
        /// Name des Pakets.
        package: String,
    },
    /// „Später“ an einem angebotenen Paket
    /// ([`FlightDeck::updates_later`]).
    PostponePackage {
        /// Name des Pakets.
        package: String,
    },
}

impl From<&MessageAction> for MessageActionView {
    fn from(action: &MessageAction) -> Self {
        match action {
            MessageAction::None => Self::None,
            MessageAction::Acknowledge { source, record_id } => Self::Acknowledge {
                source: source.code().to_owned(),
                record_id: record_id.clone(),
            },
            MessageAction::ShowAirspace { source, record_id } => Self::ShowAirspace {
                source: source.code().to_owned(),
                record_id: record_id.clone(),
            },
            MessageAction::ForgetReceiver => Self::ForgetReceiver,
            MessageAction::EndDirectTo => Self::EndDirectTo,
            MessageAction::UndoRouteChange => Self::UndoRouteChange,
            MessageAction::ClearHighlight => Self::ClearHighlight,
            MessageAction::EndFlight => Self::EndFlight,
            MessageAction::ShowAll => Self::ShowAll,
            MessageAction::PauseSimulation => Self::PauseSimulation,
            MessageAction::ResumeSimulation => Self::ResumeSimulation,
            MessageAction::EndSimulation => Self::EndSimulation,
            MessageAction::OpenAirport { key } => Self::OpenAirport { key: key.into() },
            MessageAction::LoadPackage { package } => Self::LoadPackage {
                package: package.clone(),
            },
            MessageAction::PostponePackage { package } => Self::PostponePackage {
                package: package.clone(),
            },
        }
    }
}

/// Eine Meldung links oben (UX-003).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MessageView {
    /// Was sie ist.
    pub kind: MessageKindView,
    /// Woran die App dieselbe Meldung im nächsten Takt wiedererkennt.
    pub key: String,
    /// Wie dringend sie ist.
    pub tone: MessageToneView,
    /// Ob der Pilot sie bestätigt hat.
    pub acknowledged: bool,
    /// Die erste Zeile.
    pub title: String,
    /// Die zweite Zeile.
    pub detail: Option<String>,
    /// Eine dritte, kleine Zeile.
    pub note: Option<String>,
    /// Rechts: der Rufname, oder der Satz, dass die Daten keine Frequenz
    /// nennen.
    pub contact: Option<String>,
    /// Rechts: die Frequenz zum Rufnamen, z.B. `121,105`. Sie steht für
    /// sich, damit ein langer Rufname sie nie verdrängt.
    pub frequency: Option<String>,
    /// Was klein unter der Frequenz steht: `Frequenz`.
    pub frequency_caption: Option<String>,
    /// Was ein Tipp tut.
    pub action: MessageActionView,
    /// Beschriftung des Knopfs im Feld, z.B. `Zur Route`.
    pub action_label: Option<String>,
    /// Beschriftung eines zweiten Knopfs rechts daneben, z.B. `Beenden` in
    /// der Meldung zur Simulation (UX-040).
    pub second_label: Option<String>,
    /// Was der zweite Knopf tut; ohne ihn nichts.
    pub second_action: MessageActionView,
    /// Wie wichtig die Meldung ist, wenn nicht alle Platz haben: je kleiner,
    /// desto wichtiger. Für [`message_fit`].
    pub rank: u8,
    /// Ob die Meldung von einem Luftraum handelt, vor dem der Kern warnt.
    /// Über einem offenen Blatt wird eine solche nie zusammengefasst; für
    /// [`sheet_room`] und [`message_fit_over_sheet`].
    pub airspace: bool,
    /// Die Meldung in einem Stück, wie VoiceOver sie liest.
    pub spoken: String,
}

impl From<&Message> for MessageView {
    fn from(message: &Message) -> Self {
        let mut spoken = vec![message.title.clone()];
        spoken.extend(message.detail.clone());
        spoken.extend(message.note.clone());
        match (&message.contact, &message.frequency) {
            (contact, Some(frequency)) => spoken.push(
                [
                    Some(wording::FREQUENCY),
                    contact.as_deref(),
                    Some(frequency.as_str()),
                ]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" "),
            ),
            (Some(contact), None) => spoken.push(contact.clone()),
            (None, None) => {}
        }
        Self {
            kind: message.kind.into(),
            key: message.key.clone(),
            tone: message.tone.into(),
            acknowledged: message.acknowledged,
            title: message.title.clone(),
            detail: message.detail.clone(),
            note: message.note.clone(),
            contact: message.contact.clone(),
            frequency: message.frequency.clone(),
            frequency_caption: message
                .frequency
                .as_ref()
                .map(|_| wording::FREQUENCY.to_owned()),
            action: (&message.action).into(),
            action_label: message.action_label.map(str::to_owned),
            second_label: message
                .second
                .as_ref()
                .map(|button| button.label.to_owned()),
            second_action: message
                .second
                .as_ref()
                .map_or(MessageActionView::None, |button| (&button.action).into()),
            rank: message.rank,
            airspace: message.is_airspace(),
            spoken: spoken.join(", "),
        }
    }
}

/// Welche Meldungen stehen bleiben, wenn nicht alle Platz haben.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MessageFitView {
    /// Die Nummern der Meldungen, die stehen bleiben, in ihrer Reihenfolge.
    pub shown: Vec<u32>,
    /// Die letzte Zeile, z.B. `3 weitere Meldungen`; fehlt, wenn alle Platz
    /// haben.
    pub rest_title: Option<String>,
    /// Die Nummer der wichtigsten Meldung ohne Platz; die letzte Zeile
    /// nimmt ihre Farbe an.
    pub top_hidden: Option<u32>,
}

/// Wählt aus den Meldungen eines Takts die aus, die bei `capacity` Feldern
/// stehen bleiben (UX-003). `ranks` sind die Ränge der Meldungen in der
/// Reihenfolge der Anzeige.
#[uniffi::export]
#[must_use]
pub fn message_fit(ranks: Vec<u8>, capacity: u32) -> MessageFitView {
    let narrow = |index: usize| u32::try_from(index).unwrap_or(u32::MAX);
    let fit = fit(&ranks, usize::try_from(capacity).unwrap_or(usize::MAX));
    MessageFitView {
        shown: fit.shown.into_iter().map(narrow).collect(),
        rest_title: (fit.rest > 0).then(|| rest_title(fit.rest)),
        top_hidden: fit.top_hidden.map(narrow),
    }
}

/// Wie [`message_fit`], über einem offenen Blatt (UX-030): Die
/// Luftraummeldungen (`airspace`, je Meldung ob sie eine ist) bleiben vor
/// allen anderen stehen.
#[uniffi::export]
#[must_use]
pub fn message_fit_over_sheet(
    ranks: Vec<u8>,
    airspace: Vec<bool>,
    capacity: u32,
) -> MessageFitView {
    let narrow = |index: usize| u32::try_from(index).unwrap_or(u32::MAX);
    let fit = fit_over_sheet(
        &ranks,
        &airspace,
        usize::try_from(capacity).unwrap_or(usize::MAX),
    );
    MessageFitView {
        shown: fit.shown.into_iter().map(narrow).collect(),
        rest_title: (fit.rest > 0).then(|| rest_title(fit.rest)),
        top_hidden: fit.top_hidden.map(narrow),
    }
}

/// Der Platz, den sich die Meldungen links oben und ein Blatt darunter
/// teilen, in Punkten des Bildschirms (UX-030). Die App misst ihn aus.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct SheetSpaceView {
    /// Höhe der Fläche, in der oben die Meldungen und unten das Blatt
    /// stehen.
    pub height: f64,
    /// Was über den Meldungen fest steht: das Feld Flugdaten, in einem
    /// schmalen Fenster die Reihe der Knöpfe.
    pub above: f64,
    /// Was zwischen den Meldungen und dem Blatt frei bleibt.
    pub between: f64,
    /// Höhe eines Felds mit seinem Abstand zum nächsten.
    pub field: f64,
    /// So hoch soll das Blatt nach seiner Stellung sein.
    pub wanted: f64,
    /// Niedriger wird das Blatt nicht.
    pub least: f64,
    /// Bis wohin die Meldungen von oben höchstens reichen; fehlt, wenn das
    /// Blatt neben der Karte steht.
    pub limit: Option<f64>,
}

/// Wie hoch ein Blatt wirklich wird und wie viele Felder darüber für
/// Meldungen bleiben.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct SheetRoomView {
    /// Höhe des Blatts in Punkten.
    pub height: f64,
    /// Zahl der Felder für Meldungen über dem Blatt; für
    /// [`message_fit_over_sheet`].
    pub capacity: u32,
}

/// Teilt den Platz zwischen Meldungen und Blatt (UX-030): Das Blatt wird
/// so hoch, wie seine Stellung sagt, aber nie so hoch, dass darüber eine
/// Luftraummeldung zusammengefasst werden müsste. `airspace` nennt je
/// Meldung des Takts, ob sie eine ist.
#[uniffi::export]
#[must_use]
pub fn sheet_room(space: SheetSpaceView, airspace: Vec<bool>) -> SheetRoomView {
    let room = room_over_sheet(
        &SheetSpace {
            height: space.height,
            above: space.above,
            between: space.between,
            field: space.field,
            wanted: space.wanted,
            least: space.least,
            limit: space.limit,
        },
        fields_over_sheet(&airspace),
    );
    SheetRoomView {
        height: room.height,
        capacity: u32::try_from(room.capacity).unwrap_or(u32::MAX),
    }
}

/// Eine Angabe im Feld Flugdaten.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct DataCellView {
    /// Die Beschriftung, z.B. `GS`.
    pub label: String,
    /// Der Wert, z.B. `98`, oder ein Strich.
    pub value: String,
    /// Die Einheit oder der Bezug, z.B. `kt` oder `mw`; leer ohne.
    pub unit: String,
    /// Die Angabe in einem Stück, wie VoiceOver sie liest.
    pub spoken: String,
}

impl From<&DataCell> for DataCellView {
    fn from(cell: &DataCell) -> Self {
        Self {
            label: cell.label.to_owned(),
            value: cell.value.clone(),
            unit: cell.unit.to_owned(),
            spoken: cell.spoken(),
        }
    }
}

/// Das Feld Flugdaten (UX-002).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FlightDataView {
    /// Geschwindigkeit über Grund, Kurs über Grund, Höhe.
    pub flight: Vec<DataCellView>,
    /// Der nächste Wegpunkt mit Strecke und Zeit; leer ohne Route und wenn
    /// die Ebene „Wegpunkt“ aus ist.
    pub waypoint: Vec<DataCellView>,
}

/// Die Quellenzeile unten links (UX-009).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SourceLineView {
    /// Quelle und Stand der Luftfahrtdaten mit dem Vermerk zum Stand der
    /// App.
    pub main: String,
    /// Quelle und Alter von METAR, Radar, NOTAM und Verkehr, solange sie
    /// auf der Karte zu sehen sind.
    pub extras: Vec<String>,
    /// Alles in einem Stück, wie VoiceOver es liest.
    pub spoken: String,
}

/// Die Wörter auf den Knöpfen des Rahmens (UX-008). Sie stehen im Kern an
/// einer Stelle; die App schreibt keines selbst.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WordsView {
    /// `Ebenen`.
    pub layers: String,
    /// `Menü`.
    pub menu: String,
    /// `Nearest`.
    pub nearest: String,
    /// `Zentrieren`.
    pub center: String,
    /// `Einstellungen`.
    pub settings: String,
    /// `Briefing`.
    pub briefing: String,
    /// `Flüge`.
    pub flights: String,
    /// `Flugzeuge`.
    pub aircraft: String,
    /// `Checklisten`.
    pub checklists: String,
    /// `Navlog`.
    pub navlog: String,
    /// `Logbuch`.
    pub logbook: String,
    /// `Frequenz`.
    pub frequency: String,
    /// `bestätigt`.
    pub acknowledged: String,
    /// `Planung`.
    pub phase_plan: String,
    /// `Flug`.
    pub phase_fly: String,
    /// `Nachbereitung`.
    pub phase_debrief: String,
    /// `Karte`: führt in der Planung von der Seite zur Karte.
    pub map: String,
    /// `Plan`: führt in der Planung von der Karte zur Seite zurück.
    pub plan: String,
    /// `Übersicht`: führt in der Nachbereitung von der Karte zur Seite
    /// zurück.
    pub overview: String,
    /// `Zurück`: links neben der Überschrift einer Seite.
    pub back: String,
    /// `Neue Checkliste`.
    pub new_checklist: String,
    /// `Beladeblatt`.
    pub load_sheet: String,
    /// `Sichern`.
    pub save: String,
    /// `Meldung kopieren`.
    pub copy_message: String,
    /// `Weitergeben`.
    pub share: String,
    /// `Schließen`: rechts im Kopf eines Blatts.
    pub close: String,
    /// `Höher`: stellt ein Blatt höher.
    pub sheet_higher: String,
    /// `Niedriger`: stellt ein Blatt niedriger.
    pub sheet_lower: String,
    /// `Direct-To`.
    pub direct_to: String,
    /// `Entfernen`: nimmt einen Wegpunkt aus der Route.
    pub remove: String,
    /// `Einfügen`: fügt im Flug einen Wegpunkt voraus ein.
    pub insert: String,
    /// `Zur Route`: hängt beim Planen einen Punkt an die Route.
    pub to_route: String,
    /// `Rückgängig`.
    pub undo: String,
    /// `Route geändert`: steht über „Rückgängig“.
    pub route_changed: String,
}

/// Die Wörter auf den Knöpfen des Rahmens.
#[uniffi::export]
#[must_use]
pub fn words() -> WordsView {
    WordsView {
        layers: wording::LAYERS.to_owned(),
        menu: wording::MENU.to_owned(),
        nearest: wording::NEAREST.to_owned(),
        center: wording::CENTER.to_owned(),
        settings: wording::SETTINGS.to_owned(),
        briefing: wording::BRIEFING.to_owned(),
        flights: wording::FLIGHTS.to_owned(),
        aircraft: wording::AIRCRAFT.to_owned(),
        checklists: wording::CHECKLISTS.to_owned(),
        navlog: wording::NAVLOG.to_owned(),
        logbook: wording::LOGBOOK.to_owned(),
        frequency: wording::FREQUENCY.to_owned(),
        acknowledged: wording::ACKNOWLEDGED.to_owned(),
        phase_plan: wording::PHASE_PLAN.to_owned(),
        phase_fly: wording::PHASE_FLY.to_owned(),
        phase_debrief: wording::PHASE_DEBRIEF.to_owned(),
        map: wording::MAP.to_owned(),
        plan: wording::PLAN.to_owned(),
        overview: wording::OVERVIEW.to_owned(),
        back: wording::BACK.to_owned(),
        new_checklist: wording::NEW_CHECKLIST.to_owned(),
        load_sheet: wording::PAGE_LOAD_SHEET.to_owned(),
        save: wording::SAVE.to_owned(),
        copy_message: wording::COPY_MESSAGE.to_owned(),
        share: wording::SHARE.to_owned(),
        close: wording::CLOSE.to_owned(),
        sheet_higher: wording::SHEET_HIGHER.to_owned(),
        sheet_lower: wording::SHEET_LOWER.to_owned(),
        direct_to: wording::DIRECT_TO.to_owned(),
        remove: wording::REMOVE.to_owned(),
        insert: wording::INSERT.to_owned(),
        to_route: wording::TO_ROUTE.to_owned(),
        undo: wording::UNDO.to_owned(),
        route_changed: wording::ROUTE_CHANGED.to_owned(),
    }
}

/// Baut die Ebenen für die App: Gruppen mit Kacheln, Farbschema und
/// Ausrichtung.
fn layers_view(display: &LayerDisplay, orientation: Orientation) -> LayersView {
    let groups = [LayerGroup::MapContent, LayerGroup::Display]
        .into_iter()
        .map(|group| LayerGroupView {
            label: group.label().to_owned(),
            tiles: display
                .tiles
                .iter()
                .filter(|tile| tile.layer.group() == group)
                .map(|tile| LayerTileView {
                    layer: tile.layer.into(),
                    label: tile.layer.label().to_owned(),
                    on: tile.on,
                    enabled: tile.enabled,
                })
                .collect(),
        })
        .filter(|group| !group.tiles.is_empty())
        .collect();
    LayersView {
        groups,
        appearance_label: wording::GROUP_APPEARANCE.to_owned(),
        themes: ThemeChoice::ALL
            .into_iter()
            .map(|choice| ThemeOptionView {
                choice: choice.into(),
                label: choice.label().to_owned(),
                selected: choice == display.theme_choice,
            })
            .collect(),
        orientations: [
            (Orientation::TrackUp, wording::TRACK_UP),
            (Orientation::NorthUp, wording::NORTH_UP),
        ]
        .into_iter()
        .map(|(option, label)| OrientationOptionView {
            track_up: option == Orientation::TrackUp,
            label: label.to_owned(),
            selected: option == orientation,
        })
        .collect(),
        profile: display.profile,
        map_stamp: display.map_stamp,
    }
}

/// Das Niederschlagsradar des DWD als Rasterebene der Karte (WX-011).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RadarView {
    /// Adresse der Kacheln mit dem Platzhalter `{bbox-epsg-3857}`.
    pub tiles: String,
    /// Zeitpunkt des Bildes in Sekunden seit 1970. Ändert er sich, ersetzt
    /// die App die Quelle der Ebene.
    pub frame_unix_s: f64,
    /// Zeit und Alter des Bildes, wie sie auf der Karte stehen:
    /// `Radar 06:55 UTC, 12 min alt`.
    pub label: String,
    /// Die Quelle, wie sie auf der Karte stehen muss.
    pub attribution: String,
    /// Kantenlänge einer Kachel in Pixeln.
    pub tile_size: u32,
    /// Tiefste Zoomstufe, für die Kacheln geladen werden.
    pub max_zoom: u32,
    /// Westrand des Bereichs in Grad.
    pub west: f64,
    /// Südrand des Bereichs in Grad.
    pub south: f64,
    /// Ostrand des Bereichs in Grad.
    pub east: f64,
    /// Nordrand des Bereichs in Grad.
    pub north: f64,
    /// Deckkraft der Ebene, 0 bis 1.
    pub opacity: f64,
    /// Name der Schicht des Kartenstils, über der die Ebene eingefügt wird.
    pub above_layer: String,
}

/// Der Verkehrsempfänger in der Anzeige (TRF-005).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TrafficStatusView {
    /// In den letzten fünf Sekunden kam etwas vom Empfänger.
    pub connected: bool,
    /// Der Empfänger in einer Zeile: wer er ist und wie viele Ziele er
    /// meldet, oder seit wann er stumm ist.
    pub line: String,
    /// Zahl der Ziele.
    pub targets: u32,
    /// Höchste Warnstufe unter den Zielen: 0 keine, 1 bis 3 steigend
    /// dringend. Sie stammt vom Empfänger, nicht vom Kern.
    pub alarm_level: u8,
    /// Die eigene Position auf der Karte stammt vom Empfänger (TRF-006).
    pub position_from_receiver: bool,
}

impl From<&TrafficStatus> for TrafficStatusView {
    fn from(status: &TrafficStatus) -> Self {
        Self {
            connected: status.connected,
            line: status.line(),
            targets: u32::try_from(status.targets).unwrap_or(u32::MAX),
            alarm_level: status.alarm_level,
            position_from_receiver: status.position_from_receiver,
        }
    }
}

/// Kraftstoff im Flug: gerechnet ab dem ersten Abheben mit dem Verbrauch im
/// Reiseflug, nicht gemessen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FuelInFlightView {
    /// Bis zu dieser Uhrzeit reicht der Kraftstoff, in Sekunden seit 1970.
    pub dry_at_unix_s: f64,
    /// Ab dieser Uhrzeit wird die Reserve angegriffen, in Sekunden seit
    /// 1970.
    pub reserve_at_unix_s: f64,
    /// Die Menge beim Start in Litern, mit der gerechnet wurde.
    pub on_board_l: f64,
}

/// Ein Bereich der App.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PhaseKind {
    /// Planung, am Boden.
    Plan,
    /// Flug, vom Losrollen bis zum Abstellen.
    Fly,
    /// Nachbereitung.
    Debrief,
}

impl From<Phase> for PhaseKind {
    fn from(phase: Phase) -> Self {
        match phase {
            Phase::Plan => Self::Plan,
            Phase::Fly => Self::Fly,
            Phase::Debrief => Self::Debrief,
        }
    }
}

impl From<PhaseKind> for Phase {
    fn from(phase: PhaseKind) -> Self {
        match phase {
            PhaseKind::Plan => Self::Plan,
            PhaseKind::Fly => Self::Fly,
            PhaseKind::Debrief => Self::Debrief,
        }
    }
}

/// Was ein Bereich zeigt. Die App richtet sich danach und entscheidet
/// nichts selbst.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct PhaseContentView {
    /// Die Datenleiste mit Geschwindigkeit, Kurs und Höhe.
    pub data_bar: bool,
    /// Der nächste Wegpunkt mit Entfernung, Peilung und Zeit.
    pub guidance: bool,
    /// Die Zeile „Nächste Zone“.
    pub next_zone: bool,
    /// Direct-To und die nächsten Flugplätze.
    pub direct_to: bool,
    /// Die rote Meldung zur fehlenden Position.
    pub position_notice: bool,
    /// Die Route bearbeiten.
    pub route_editing: bool,
    /// Im Navlog im Flug einen Wegpunkt entfernen, voraus einfügen und
    /// direkt anfliegen, mit „Rückgängig“ (UX-031).
    pub route_changes: bool,
    /// Die Eingaben fürs Navlog.
    pub planning_inputs: bool,
    /// Navlog und Lufträume der Route, zum Lesen.
    pub navlog: bool,
    /// Daten laden und Einstellungen.
    pub data_and_settings: bool,
    /// Das Vertikalprofil.
    pub profile: bool,
    /// Zeiten und Strecke des beendeten Flugs.
    pub flight_summary: bool,
    /// Die Seite Planung mit ihren vier Schritten (UX-010).
    pub plan_page: bool,
}

impl From<PhaseContent> for PhaseContentView {
    fn from(content: PhaseContent) -> Self {
        Self {
            data_bar: content.data_bar,
            guidance: content.guidance,
            next_zone: content.next_zone,
            direct_to: content.direct_to,
            position_notice: content.position_notice,
            route_editing: content.route_editing,
            route_changes: content.route_changes,
            planning_inputs: content.planning_inputs,
            navlog: content.navlog,
            data_and_settings: content.data_and_settings,
            profile: content.profile,
            flight_summary: content.flight_summary,
            plan_page: content.plan_page,
        }
    }
}

/// Ein Flug mit seinen Zeiten, laufend oder beendet. Gerechnet aus den
/// Fixen des Empfängers, nicht gemessen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FlightReportView {
    /// Blockzeit in Sekunden: vom Losrollen bis zur letzten Bewegung.
    pub block_time_s: f64,
    /// Flugzeit in Sekunden: Summe der Zeiten in der Luft.
    pub flight_time_s: f64,
    /// Wie oft das Flugzeug abgehoben hat.
    pub takeoffs: u32,
    /// Wie oft es aufgesetzt hat; ein Touch-and-go zählt.
    pub landings: u32,
    /// Strecke in der Luft in Seemeilen.
    pub flown_nm: f64,
    /// Strecke in Bewegung, am Boden und in der Luft, in Seemeilen.
    pub moved_nm: f64,
    /// Ob das Flugzeug gerade in der Luft ist.
    pub airborne: bool,
    /// Ob ein Abheben nicht gesehen wurde; Flugzeit und Strecke sind dann
    /// zu klein.
    pub takeoff_unseen: bool,
    /// Uhrzeit des Losrollens, z.B. `10:42 UTC`.
    pub off_block: Option<String>,
    /// Uhrzeit des ersten Abhebens.
    pub takeoff: Option<String>,
    /// Uhrzeit des letzten Aufsetzens.
    pub landing: Option<String>,
    /// Uhrzeit, zu der das Flugzeug zuletzt zum Stehen kam.
    pub on_block: Option<String>,
    /// Tag und Uhrzeit, zu der der Pilot den Flug beendet hat, z.B.
    /// `29.11.2026, 11:15 UTC`. Fehlt, solange der Flug läuft.
    pub ended: Option<String>,
    /// Ob der Flug aus der Simulation stammt.
    pub simulated: bool,
}

/// Uhrzeit als `10:42 UTC`.
fn utc_text(time: UtcTime) -> String {
    let seconds = time.seconds_of_day();
    format!("{:02}:{:02} UTC", seconds / 3600, seconds % 3600 / 60)
}

impl From<FlightReport> for FlightReportView {
    fn from(report: FlightReport) -> Self {
        Self {
            block_time_s: report.times.block_time.as_secs_f64(),
            flight_time_s: report.times.flight_time.as_secs_f64(),
            takeoffs: report.times.takeoffs,
            landings: report.times.landings,
            flown_nm: report.times.flown.as_nm(),
            moved_nm: report.times.moved.as_nm(),
            airborne: report.times.airborne,
            takeoff_unseen: report.times.takeoff_unseen,
            off_block: report.off_block.map(utc_text),
            takeoff: report.takeoff.map(utc_text),
            landing: report.landing.map(utc_text),
            on_block: report.on_block.map(utc_text),
            ended: report
                .ended
                .map(|time| format!("{}, {}", german_date(time.date()), utc_text(time))),
            simulated: report.simulated,
        }
    }
}

/// Der Bereich der App und der Flug.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PhaseView {
    /// Der Bereich.
    pub phase: PhaseKind,
    /// Sein Name: `Planung`, `Flug`, `Nachbereitung`.
    pub label: String,
    /// Was er zeigt.
    pub content: PhaseContentView,
    /// Ob sich das Flugzeug bewegt. Dann verlangt der Wechsel aus dem
    /// Bereich Flug eine Bestätigung.
    pub moving: bool,
    /// Der laufende Flug, sobald das Flugzeug losgerollt ist.
    pub flight: Option<FlightReportView>,
    /// Ob die App „Flug beenden“ anbietet: Das Flugzeug steht nach einer
    /// Landung seit zwei Minuten.
    pub offer_end: bool,
    /// Der zuletzt beendete Flug.
    pub last_flight: Option<FlightReportView>,
}

impl From<PhaseStatus> for PhaseView {
    fn from(status: PhaseStatus) -> Self {
        Self {
            phase: status.phase.into(),
            label: status.phase.to_string(),
            content: status.content.into(),
            moving: status.moving,
            flight: status.flight.map(Into::into),
            offer_end: status.offer_end,
            last_flight: status.last_flight.map(Into::into),
        }
    }
}

/// Was die Zeile „Nächste Zone“ gerade nennt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum NextZoneKind {
    /// Ein Luftraum voraus, in dem etwas zu tun ist.
    Ahead,
    /// Der Luftraum, in dem das Flugzeug ist.
    Inside,
    /// Kein solcher Luftraum: der FIS-Sektor.
    Fis,
    /// Kein solcher Luftraum, und kein eindeutiger FIS-Sektor.
    Unknown,
    /// Kurz vor dem Ziel: der Zielplatz.
    Destination,
}

/// Die Zeile „Nächste Zone“ im Flug.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NextZoneView {
    /// Was die Zeile nennt.
    pub kind: NextZoneKind,
    /// Der erste Teil, z.B. `RMZ EDAB in 4 min`.
    pub headline: String,
    /// Rufname und Frequenz, z.B. `BAUTZEN INFORMATION 120,605`, oder der
    /// Satz, dass die Daten keine Frequenz nennen.
    pub contact: Option<String>,
    /// Ob die Daten eine Frequenz nennen.
    pub has_frequency: bool,
    /// Quelle und Datenstand des Luftraums oder, wenn die Frequenz von
    /// einem Flugplatz stammt, des Flugplatzes.
    pub origin: Option<String>,
    /// Beim Zielplatz: Pisten und Platzhöhe, z.B. `04/22 Asphalt 2850 m ·
    /// Platzhöhe 755 ft`.
    pub detail: Option<String>,
    /// Kürzel der Quelle des Luftraums, wenn die Zeile einen nennt; mit
    /// `record_id` zeigt ein Tipp ihn auf der Karte.
    pub source: Option<String>,
    /// Kennung des Luftraums in der Quelle.
    pub record_id: Option<String>,
}

impl From<&NextZone> for NextZoneView {
    fn from(zone: &NextZone) -> Self {
        Self {
            kind: match zone {
                NextZone::Ahead { .. } => NextZoneKind::Ahead,
                NextZone::Inside { .. } => NextZoneKind::Inside,
                NextZone::Fis { .. } => NextZoneKind::Fis,
                NextZone::FisUnclear { .. } | NextZone::NoFis => NextZoneKind::Unknown,
                NextZone::Destination { .. } => NextZoneKind::Destination,
            },
            detail: zone.detail_text(),
            source: zone
                .airspace()
                .map(|airspace| airspace.origin.source.code().to_owned()),
            record_id: zone
                .airspace()
                .map(|airspace| airspace.origin.record_id.clone()),
            headline: zone.headline(),
            contact: zone.contact_text(),
            has_frequency: zone.contact().is_some(),
            origin: zone
                .contact()
                .map(|contact| &contact.origin)
                .or(zone.airspace().map(|airspace| &airspace.origin))
                .map(origin_text),
        }
    }
}

/// Stufe einer Luftraumwarnung.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AlertLevelView {
    /// Hinweis.
    Notice,
    /// Vorsicht (Amber).
    Caution,
    /// Warnung (Rot, mit Ton).
    Warning,
}

impl From<AlertLevel> for AlertLevelView {
    fn from(level: AlertLevel) -> Self {
        match level {
            AlertLevel::Notice => Self::Notice,
            AlertLevel::Caution => Self::Caution,
            AlertLevel::Warning => Self::Warning,
        }
    }
}

/// Eine Luftraumwarnung in der Anzeige.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AlertView {
    /// Kürzel der Quelle des Luftraums; zusammen mit `record_id` die
    /// Kennung, mit der die Warnung bestätigt wird.
    pub source: String,
    /// Kennung des Luftraums in der Quelle.
    pub record_id: String,
    /// Die Stufe.
    pub level: AlertLevelView,
    /// Ob der Pilot die Warnung in dieser Stufe bestätigt hat. Sie bleibt
    /// sichtbar, tritt aber zurück.
    pub acknowledged: bool,
    /// Bezeichnung des Luftraums, z.B. `CTR LEIPZIG`.
    pub title: String,
    /// Was gerade gilt, z.B. `Einflug in 0:45 · 1,2 NM`.
    pub headline: String,
    /// Klasse und Grenzen wie veröffentlicht.
    pub detail: String,
    /// Was zur Höhe zu sagen ist und was für einen sicheren Vergleich fehlt.
    pub notes: Vec<String>,
    /// Wen der Pilot rufen kann, z.B. `LEIPZIG TOWER SOUTH 121,105`, wenn die
    /// Daten es hergeben.
    pub contact: Option<String>,
    /// Quelle und Datenstand des Luftraums.
    pub origin: String,
}

impl From<&AlertDisplay> for AlertView {
    fn from(display: &AlertDisplay) -> Self {
        let origin = &display.alert.airspace.origin;
        Self {
            source: origin.source.code().to_owned(),
            record_id: origin.record_id.clone(),
            level: display.alert.level.into(),
            acknowledged: display.alert.acknowledged,
            title: display.title.clone(),
            headline: display.headline.clone(),
            detail: display.detail.clone(),
            notes: display.notes.clone(),
            contact: display.contact.as_ref().map(contact_line),
            origin: origin_text(origin),
        }
    }
}

/// Die Route in der Anzeige im Flug: der nächste Wegpunkt und die Führung
/// dorthin.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteFrameView {
    /// Ob die Route ein Direct-To von der eigenen Position ist.
    pub direct_to: bool,
    /// Ob hinter einem Direct-To eine geplante Route wartet.
    pub can_resume: bool,
    /// Bezeichnung des nächsten Wegpunkts.
    pub target_name: String,
    /// Ob der nächste Wegpunkt der letzte der Route ist.
    pub target_is_last: bool,
    /// Entfernung zum nächsten Wegpunkt in Seemeilen. Fehlt wie alle
    /// folgenden Angaben ohne gültige eigene Position.
    pub distance_nm: Option<f64>,
    /// Rechtweisende Peilung zum nächsten Wegpunkt in Grad.
    pub bearing_true_deg: Option<f64>,
    /// Missweisende Peilung in Grad, wenn sie sich bestimmen lässt.
    pub bearing_magnetic_deg: Option<f64>,
    /// Flugzeit zum nächsten Wegpunkt in Sekunden bei der aktuellen
    /// Geschwindigkeit über Grund.
    pub time_s: Option<f64>,
    /// Strecke bis zum letzten Wegpunkt in Seemeilen.
    pub remaining_distance_nm: Option<f64>,
    /// Flugzeit bis zum letzten Wegpunkt in Sekunden.
    pub remaining_time_s: Option<f64>,
}

impl From<DisplayState> for Frame {
    fn from(state: DisplayState) -> Self {
        Self {
            layers: layers_view(&state.layers, state.orientation),
            menu: (&state.menu).into(),
            plan_view: state.plan.view.into(),
            plan_step: state.plan.step.into(),
            plan_profile_open: state.plan_profile_open,
            pages: state.pages.iter().map(Into::into).collect(),
            sheet: state.sheet.as_ref().map(Into::into),
            route_changes: state.route_changes.as_ref().map(Into::into),
            debrief_view: state.debrief_view.into(),
            messages: state.messages.iter().map(Into::into).collect(),
            flight_data: state.flight_data.as_ref().map(|field| FlightDataView {
                flight: field.flight.iter().map(Into::into).collect(),
                waypoint: field.waypoint.iter().map(Into::into).collect(),
            }),
            sources: SourceLineView {
                spoken: state.sources.spoken(),
                main: state.sources.main,
                extras: state.sources.extras,
            },
            ownship: state.ownship.map(|ownship| OwnshipView {
                lat: ownship.position.lat(),
                lon: ownship.position.lon(),
                track_true_deg: ownship.track.map(TrueCourse::as_degrees),
                track_magnetic_deg: ownship.magnetic_track.map(|track| track.as_degrees()),
                ground_speed_kt: ownship.ground_speed.map(Speed::as_kt),
                ground_speed_text: ownship
                    .ground_speed
                    .map(|speed| state.speed_unit.text(speed)),
                gnss_altitude_ft: ownship.gnss_altitude.map(AltitudeAmsl::as_ft),
                accuracy_m: ownship.accuracy.as_m(),
                poor_accuracy: ownship.poor_accuracy,
                simulated: ownship.simulated,
            }),
            position_notice: state.position_notice.map(|notice| notice.to_string()),
            last_fix_age_s: state.last_fix_age.map(|age| age.as_secs_f64()),
            track_up: state.orientation == Orientation::TrackUp,
            map_bearing_true_deg: state.map_bearing.as_degrees(),
            follow: state.follow,
            night: state.theme == Theme::Night,
            simulating: state.simulating,
            simulation: state.simulation.map(|simulation| SimulationView {
                paused: simulation.paused,
                title: simulation.title.to_owned(),
                detail: simulation.detail.to_owned(),
            }),
            overlay_geojson: state.overlay_geojson,
            data_label: state.data.map_label(),
            data_credits: state.data.map_credits(),
            data_notices: state.data.notices.iter().map(ToString::to_string).collect(),
            alerts: state.alerts.iter().map(Into::into).collect(),
            alert_notice: state
                .alert_monitoring
                .needs_notice()
                .then(|| state.alert_monitoring.to_string()),
            alert_sounds: state.alert_sounds,
            qnh_hpa: state.qnh.map(Qnh::as_hpa),
            phase: state.phase.into(),
            next_zone: state.next_zone.as_ref().map(Into::into),
            fuel: state.fuel.map(|fuel| FuelInFlightView {
                dry_at_unix_s: unix_seconds(fuel.dry_at),
                reserve_at_unix_s: unix_seconds(fuel.reserve_at),
                on_board_l: fuel.on_board.as_liters(),
            }),
            focus: state.focus.map(|focus| focus.title),
            qnh_source: state.qnh_source.as_ref().map(ofd_core::QnhSource::label),
            qnh_station: match &state.qnh_source {
                Some(ofd_core::QnhSource::Station { station, .. }) => Some(station.clone()),
                _ => None,
            },
            qnh_line: QnhLineView {
                spoken: state.qnh_line.spoken(),
                value: state.qnh_line.value,
                origin: state.qnh_line.origin,
                entered: state.qnh_line.entered,
            },
            // Den Stand des Wetters kennt nur der Kern; `frame` trägt ihn nach.
            weather_label: None,
            weather_stamp: state.weather_stamp,
            // Ebenso den Stand der NOTAMs.
            notam_label: None,
            notam_stamp: state.notam_stamp,
            radar: state.radar.map(|radar| RadarView {
                tiles: radar.tiles,
                frame_unix_s: unix_seconds(radar.frame),
                label: format!(
                    "Radar {}, {} alt",
                    ofd_core::daylight::clock_text(radar.frame, None),
                    age_text(radar.age)
                ),
                attribution: radar.attribution.to_owned(),
                tile_size: u32::from(radar.tile_size),
                max_zoom: u32::from(radar.max_zoom),
                west: radar.bounds[0],
                south: radar.bounds[1],
                east: radar.bounds[2],
                north: radar.bounds[3],
                opacity: ofd_core::mapstyle::RADAR_OPACITY,
                above_layer: ofd_core::mapstyle::LAYER_RADAR_ANCHOR.to_owned(),
            }),
            traffic: state.traffic.as_ref().map(Into::into),
            route: state.route.map(|route| {
                let guidance = route.guidance;
                RouteFrameView {
                    direct_to: route.direct_to,
                    can_resume: route.can_resume,
                    target_name: route.target_name,
                    target_is_last: route.target_is_last,
                    distance_nm: guidance.map(|g| g.distance.as_nm()),
                    bearing_true_deg: guidance.map(|g| g.bearing.as_degrees()),
                    bearing_magnetic_deg: guidance
                        .and_then(|g| g.magnetic_bearing)
                        .map(|bearing| bearing.as_degrees()),
                    time_s: guidance.and_then(|g| g.time).map(|time| time.as_secs_f64()),
                    remaining_distance_nm: guidance.map(|g| g.remaining_distance.as_nm()),
                    remaining_time_s: guidance
                        .and_then(|g| g.remaining_time)
                        .map(|time| time.as_secs_f64()),
                }
            }),
        }
    }
}

/// Ein Luftraum in der Auskunft „Was ist hier“.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AirspaceView {
    /// Name wie in der Quelle.
    pub name: String,
    /// Kurzbezeichnung der Art, z.B. `CTR`.
    pub kind: String,
    /// Kurzzeichen der Klasse, z.B. `D`.
    pub class: String,
    /// Untergrenze wie veröffentlicht, z.B. `GND` oder `1000 ft AGL`.
    pub lower: String,
    /// Obergrenze wie veröffentlicht, z.B. `2500 ft AMSL` oder `FL100`.
    pub upper: String,
    /// Zusätze: Aktivierung, Befristung, Zusätze zu den Grenzen.
    pub notes: Vec<String>,
    /// Frequenzen, die die Quelle am Luftraum nennt, mit Rufnamen, z.B.
    /// `LANGEN INFORMATION 132,650`; die Hauptfrequenz vorn.
    pub frequencies: Vec<String>,
    /// Ob der Luftraum jetzt gilt; `false` außerhalb einer Befristung.
    pub valid_now: bool,
    /// Ob es ein großräumiges Gebiet ist, das die Anzeige ans Ende stellt.
    pub wide_area: bool,
    /// Quelle und Datenstand, z.B. `openAIP, Stand 28.11.2026`.
    pub origin: String,
    /// Kürzel der Quelle; mit `record_id` zeigt ein Tipp den Luftraum auf
    /// der Karte (PLN-009).
    pub source: String,
    /// Kennung des Luftraums in der Quelle.
    pub record_id: String,
}

impl From<&InspectedAirspace> for AirspaceView {
    fn from(entry: &InspectedAirspace) -> Self {
        let airspace = &entry.airspace;
        let vertical = airspace.shape.vertical();
        Self {
            name: airspace.name.clone(),
            kind: labels::airspace_kind(airspace.kind).to_owned(),
            class: labels::airspace_class(airspace.class).to_owned(),
            lower: vertical.lower().to_string(),
            upper: vertical.upper().to_string(),
            notes: labels::airspace_notes(airspace),
            frequencies: labels::airspace_frequencies(airspace),
            valid_now: entry.valid_now,
            wide_area: entry.wide_area,
            source: airspace.origin.source.code().to_owned(),
            record_id: airspace.origin.record_id.clone(),
            origin: format!(
                "{}, Stand {}",
                airspace.origin.source,
                german_date(airspace.origin.as_of)
            ),
        }
    }
}

/// Quelle und Datenstand eines Datensatzes, z.B. `openAIP, Stand 28.11.2026`.
fn origin_text(origin: &Origin) -> String {
    format!("{}, Stand {}", origin.source, german_date(origin.as_of))
}

/// Aus welchen Daten ein Ergebnis stammt, z.B.
/// `openAIP, Stand 28.11.2026 (Paket DE 2026-11-28.1)`.
fn data_text(data: &DataStatus) -> String {
    let sources: Vec<String> = data
        .sources
        .iter()
        .map(|source| format!("{}, Stand {}", source.name, german_date(source.as_of)))
        .collect();
    format!(
        "{} (Paket {} {})",
        sources.join("; "),
        data.region,
        data.version
    )
}

/// Eindeutige Bezeichnung eines Flugplatzes, Funkfeuers oder Meldepunkts in
/// den Daten. Die App bekommt sie aus Suche und Auskunft und gibt sie
/// unverändert zurück.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PointKeyView {
    /// Art: `airport`, `navaid` oder `reporting-point`.
    pub kind: String,
    /// Kurzzeichen der Quelle, z.B. `openaip`.
    pub source: String,
    /// Kennung des Datensatzes in der Quelle.
    pub record_id: String,
}

impl From<&PointKey> for PointKeyView {
    fn from(key: &PointKey) -> Self {
        Self {
            kind: key.kind.code().to_owned(),
            source: key.source.code().to_owned(),
            record_id: key.record_id.clone(),
        }
    }
}

impl TryFrom<PointKeyView> for PointKey {
    type Error = AppError;

    fn try_from(key: PointKeyView) -> Result<Self, AppError> {
        Ok(Self {
            kind: PointKind::from_code(&key.kind)
                .ok_or_else(|| failed(format!("unbekannte Art „{}“", key.kind)))?,
            source: Source::from_code(&key.source)
                .ok_or_else(|| failed(format!("unbekannte Quelle „{}“", key.source)))?,
            record_id: key.record_id,
        })
    }
}

fn airport_key(airport: &Airport) -> PointKeyView {
    PointKeyView {
        kind: PointKind::Airport.code().to_owned(),
        source: airport.origin.source.code().to_owned(),
        record_id: airport.origin.record_id.clone(),
    }
}

/// Wie die App einen Wegpunkt angibt.
#[derive(Debug, Clone, uniffi::Enum)]
pub enum WaypointInput {
    /// Ein Punkt aus den Daten, wie Suche oder Auskunft ihn nennen.
    Record {
        /// Seine Bezeichnung.
        key: PointKeyView,
    },
    /// Ein Ort, der nur durch seine Koordinaten bestimmt ist.
    Position {
        /// Breite in Grad.
        lat: f64,
        /// Länge in Grad.
        lon: f64,
    },
    /// Ein Ort auf der Karte: Liegt ein benannter Punkt unter dem Finger,
    /// gilt der, sonst die Koordinate.
    Near {
        /// Breite in Grad.
        lat: f64,
        /// Länge in Grad.
        lon: f64,
        /// Umkreis eines Fingers beim aktuellen Maßstab in Metern.
        radius_m: f64,
    },
}

impl TryFrom<WaypointInput> for WaypointRef {
    type Error = AppError;

    fn try_from(input: WaypointInput) -> Result<Self, AppError> {
        Ok(match input {
            WaypointInput::Record { key } => Self::Record(key.try_into()?),
            WaypointInput::Position { lat, lon } => {
                Self::Position(LatLon::new(lat, lon).map_err(failed)?)
            }
            WaypointInput::Near { lat, lon, radius_m } => Self::Near {
                position: LatLon::new(lat, lon).map_err(failed)?,
                radius: Distance::from_m(radius_m).map_err(failed)?,
            },
        })
    }
}

/// Ein benannter Punkt in Suche und Auskunft.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct PointView {
    /// Seine Bezeichnung in den Daten.
    pub key: PointKeyView,
    /// Kurze Bezeichnung, z.B. `EDAZ` oder `EDDB NOVEMBER`.
    pub title: String,
    /// Was der Punkt ist, z.B. `SCHOENHAGEN · Flugplatz mit IFR-Verfahren`.
    pub subtitle: String,
    /// Ob der Punkt ein Flugplatz ist.
    pub is_airport: bool,
    /// Breite in Grad.
    pub lat: f64,
    /// Länge in Grad.
    pub lon: f64,
    /// Entfernung vom Bezugsort in Seemeilen, wenn es einen gab.
    pub distance_nm: Option<f64>,
    /// Quelle und Datenstand.
    pub origin: String,
}

fn point_view(point: &NamedPoint, distance: Option<Distance>) -> PointView {
    PointView {
        key: (&point.key()).into(),
        title: point.label(),
        subtitle: point.description(),
        is_airport: point.kind() == PointKind::Airport,
        lat: point.position().lat(),
        lon: point.position().lon(),
        distance_nm: distance.map(Distance::as_nm),
        origin: origin_text(point.origin()),
    }
}

impl From<&SearchHit> for PointView {
    fn from(hit: &SearchHit) -> Self {
        point_view(&hit.point, hit.distance)
    }
}

/// Ein Flugplatz in der Auskunft „Was ist hier“.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AirportView {
    /// Seine Bezeichnung in den Daten, für Flugplatzinfos, Direct-To und
    /// Route.
    pub key: PointKeyView,
    /// Name wie in der Quelle.
    pub name: String,
    /// ICAO-Ortskennung, wenn vorhanden.
    pub icao: Option<String>,
    /// Bezeichnung der Art, z.B. `Flugplatz`.
    pub kind: String,
    /// Platzhöhe in Fuß über dem Meer, wenn die Quelle sie nennt.
    pub elevation_ft: Option<f64>,
    /// Entfernung vom angetippten Ort in Metern.
    pub distance_m: f64,
    /// Quelle und Datenstand.
    pub origin: String,
}

/// Weg von der eigenen Position zum angetippten Ort.
#[derive(Debug, Clone, uniffi::Record)]
pub struct WayView {
    /// Entfernung in Seemeilen.
    pub distance_nm: f64,
    /// Rechtweisende Peilung in Grad.
    pub bearing_true_deg: f64,
    /// Missweisende Peilung in Grad, wenn sie sich bestimmen lässt.
    pub bearing_magnetic_deg: Option<f64>,
    /// Flugzeit in Sekunden bei der aktuellen Geschwindigkeit über Grund.
    pub time_s: Option<f64>,
}

/// Geländehöhe am angetippten Ort.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TerrainView {
    /// Höhe in Fuß über dem Meer.
    pub elevation_ft: f64,
    /// Höhe in Metern über dem Meer.
    pub elevation_m: f64,
    /// Quelle und Datenstand.
    pub origin: String,
}

/// Antwort auf „Was ist hier“.
#[derive(Debug, Clone, uniffi::Record)]
pub struct InspectionView {
    /// Breite des angetippten Ortes in Grad.
    pub lat: f64,
    /// Länge des angetippten Ortes in Grad.
    pub lon: f64,
    /// Lufträume am Ort, ohne Rücksicht auf die Höhe.
    pub airspaces: Vec<AirspaceView>,
    /// Flugplätze im Umkreis, der nächste zuerst.
    pub airports: Vec<AirportView>,
    /// Der benannte Punkt unter dem Finger, wenn dort einer liegt. Auf ihn
    /// rastet die Route ein, wenn der Pilot den Ort zum Wegpunkt macht.
    pub point: Option<PointView>,
    /// Weg von der eigenen Position, wenn sie gilt.
    pub from_ownship: Option<WayView>,
    /// Geländehöhe, wenn bekannt.
    pub terrain: Option<TerrainView>,
    /// NOTAMs, deren Gebiet am Ort liegt, das nächste zuerst (NTM-003).
    pub notams: Vec<NotamItemView>,
    /// Quelle und Alter der NOTAMs; fehlt, solange keine geladen sind.
    pub notam_source: Option<String>,
    /// Aus welchen Daten die Auskunft stammt, z.B.
    /// `openAIP, Stand 28.11.2026 (Paket DE 2026-11-28.1)`.
    pub data: String,
}

impl From<Inspection> for InspectionView {
    fn from(inspection: Inspection) -> Self {
        Self {
            lat: inspection.position.lat(),
            lon: inspection.position.lon(),
            airspaces: inspection.airspaces.iter().map(Into::into).collect(),
            airports: inspection
                .airports
                .iter()
                .map(|(airport, apart)| AirportView {
                    key: airport_key(airport),
                    name: airport.name.clone(),
                    icao: airport.icao.clone(),
                    kind: labels::airport_kind(airport.kind).to_owned(),
                    elevation_ft: airport.elevation.map(AltitudeAmsl::as_ft),
                    distance_m: apart.as_m(),
                    origin: origin_text(&airport.origin),
                })
                .collect(),
            point: inspection
                .point
                .as_ref()
                .map(|(point, apart)| point_view(point, Some(*apart))),
            from_ownship: inspection.from_ownship.map(|way| WayView {
                distance_nm: way.distance.as_nm(),
                bearing_true_deg: way.bearing.as_degrees(),
                bearing_magnetic_deg: way.magnetic_bearing.map(|bearing| bearing.as_degrees()),
                time_s: way.time.map(|time| time.as_secs_f64()),
            }),
            terrain: inspection.terrain.map(|terrain| TerrainView {
                elevation_ft: terrain.elevation.as_ft(),
                elevation_m: terrain.elevation.as_m(),
                origin: format!("{}, Stand {}", terrain.source, german_date(terrain.as_of)),
            }),
            notams: inspection
                .notams
                .iter()
                .map(|notam| notam_item(notam, false))
                .collect(),
            notam_source: inspection.notam_source.clone(),
            data: data_text(&inspection.data),
        }
    }
}

/// Ein Wegpunkt der Route.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteWaypointView {
    /// Kurze Bezeichnung, z.B. `EDAZ`.
    pub name: String,
    /// Was der Punkt ist, in Worten.
    pub description: String,
    /// Art: `airport`, `navaid`, `reporting-point`, `position` oder
    /// `ownship` (eigene Position beim Start von Direct-To).
    pub kind: String,
    /// Breite in Grad.
    pub lat: f64,
    /// Länge in Grad.
    pub lon: f64,
    /// Bezeichnung des Datensatzes, wenn der Wegpunkt aus den Daten stammt.
    pub key: Option<PointKeyView>,
    /// Quelle und Datenstand, wenn der Wegpunkt aus den Daten stammt.
    pub origin: Option<String>,
    /// Ob hier eine Zwischenlandung geplant werden kann (FLT-006): ein
    /// Flugplatz zwischen Start und Ziel.
    pub can_stop: bool,
    /// Die geplante Zwischenlandung, wenn hier eine geplant ist.
    pub stop: Option<StopView>,
}

/// Eine geplante Zwischenlandung (FLT-006).
#[derive(Debug, Clone, Copy, PartialEq, Default, uniffi::Record)]
pub struct StopView {
    /// Zeit am Boden in Minuten.
    pub ground_min: f64,
    /// Kraftstoff an Bord beim Weiterflug in Litern, wenn dort getankt
    /// wird; ohne Angabe fliegt der Rest der vorigen Etappe weiter.
    pub fuel_on_departure_l: Option<f64>,
}

impl From<&PlannedWaypoint> for RouteWaypointView {
    fn from(waypoint: &PlannedWaypoint) -> Self {
        Self {
            name: waypoint.name.clone(),
            description: waypoint.description.clone(),
            kind: match waypoint.kind {
                WaypointKind::Airport => "airport",
                WaypointKind::Navaid => "navaid",
                WaypointKind::ReportingPoint => "reporting-point",
                WaypointKind::Position => "position",
                WaypointKind::Ownship => "ownship",
            }
            .to_owned(),
            lat: waypoint.position.lat(),
            lon: waypoint.position.lon(),
            key: waypoint.key.as_ref().map(Into::into),
            origin: waypoint.origin.as_ref().map(origin_text),
            can_stop: false,
            stop: waypoint.stop.map(|stop| StopView {
                ground_min: stop.ground_time.as_secs_f64() / 60.0,
                fuel_on_departure_l: stop.fuel_on_departure.map(FuelVolume::as_liters),
            }),
        }
    }
}

/// Ein Leg der Route mit dem, was das Navlog dazu sagt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteLegView {
    /// Bezeichnung des Wegpunkts am Anfang.
    pub from: String,
    /// Bezeichnung des Wegpunkts am Ende.
    pub to: String,
    /// Länge in Seemeilen.
    pub distance_nm: f64,
    /// Rechtweisender Kurs in der Mitte des Legs in Grad.
    pub true_course_deg: f64,
    /// Derselbe Kurs missweisend, wenn ein Navlog gerechnet ist und die
    /// Missweisung sich bestimmen lässt.
    pub magnetic_course_deg: Option<f64>,
    /// Luvwinkel in Grad, positiv nach rechts; nur mit Navlog.
    pub wind_correction_deg: Option<f64>,
    /// Rechtweisender Steuerkurs in Grad; nur mit Navlog.
    pub true_heading_deg: Option<f64>,
    /// Missweisender Steuerkurs in Grad, ohne Deviation; nur mit Navlog.
    pub magnetic_heading_deg: Option<f64>,
    /// Geschwindigkeit über Grund in Knoten; nur mit Navlog.
    pub ground_speed_kt: Option<f64>,
    /// Dieselbe Geschwindigkeit in der Einheit des gewählten Flugzeugs
    /// (ACFT-005); die Einheit nennt [`FlightView::speed_unit_label`].
    pub ground_speed: Option<f64>,
    /// Flugzeit für das Leg in Sekunden; nur mit Navlog.
    pub time_s: Option<f64>,
    /// Flugzeit vom ersten Wegpunkt bis zum Ende des Legs in Sekunden.
    pub elapsed_s: Option<f64>,
    /// Kraftstoff für das Leg in Litern, wenn ein Verbrauch angegeben ist.
    pub fuel_l: Option<f64>,
    /// Rest im Tank am Ende des Legs in Litern, wenn der Kraftstoff
    /// beurteilt ist; negativ, wenn er vorher ausgeht: So viel fehlt dann.
    pub fuel_left_l: Option<f64>,
    /// Richtung, aus der der Wind auf diesem Leg kommt, rechtweisend in
    /// Grad (WX-004); fehlt bei Windstille und ohne Navlog.
    pub wind_from_deg: Option<f64>,
    /// Windgeschwindigkeit auf diesem Leg in Knoten.
    pub wind_speed_kt: Option<f64>,
    /// Nummer der Etappe, zu der das Leg gehört, ab 0 (FLT-006).
    pub stage: u32,
}

/// Eine Etappe des Flugs (FLT-006): von einer Landung zur nächsten.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteStageView {
    /// Bezeichnung des Wegpunkts, an dem die Etappe beginnt.
    pub from: String,
    /// Bezeichnung des Wegpunkts, an dem sie endet.
    pub to: String,
    /// Nummer des ersten Wegpunkts, ab 0.
    pub first_waypoint: u32,
    /// Nummer des letzten Wegpunkts, ab 0.
    pub last_waypoint: u32,
    /// Länge in Seemeilen.
    pub distance_nm: f64,
    /// Flugzeit der Etappe in Sekunden; nur mit Navlog.
    pub time_s: Option<f64>,
    /// Abflug der Etappe in Sekunden seit 1970, wenn eine Abflugzeit
    /// geplant ist.
    pub departure_unix_s: Option<f64>,
    /// Landung der Etappe in Sekunden seit 1970.
    pub arrival_unix_s: Option<f64>,
    /// Zeit am Boden nach der Landung in Sekunden; null bei der letzten
    /// Etappe.
    pub ground_time_s: f64,
    /// Kraftstoff für die Etappe ohne Reserve in Litern.
    pub trip_fuel_l: Option<f64>,
    /// Das Urteil zum Kraftstoff dieser Etappe, wenn es beurteilt ist.
    pub fuel: Option<FuelView>,
}

/// Summen des Navlogs.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NavlogTotalsView {
    /// Flugzeit für die ganze Route in Sekunden.
    pub time_s: f64,
    /// Kraftstoff für die Route ohne Reserve in Litern.
    pub trip_fuel_l: Option<f64>,
    /// Kraftstoff für die Reservezeit in Litern.
    pub reserve_fuel_l: Option<f64>,
    /// Kraftstoff fürs Rollen in Litern, wenn das Flugzeug ihn nennt
    /// (FUEL-003).
    pub taxi_fuel_l: Option<f64>,
    /// Kraftstoff für Rollen, Route und Reserve in Litern. Was eingerechnet
    /// ist, sagt `basis`.
    pub required_fuel_l: Option<f64>,
    /// Reservezeit in Minuten.
    pub reserve_min: f64,
    /// Der geplante Steig- und Sinkflug in Sätzen (ACFT-002); leer, wenn
    /// das Flugzeug keine Steig- oder Sinkrate nennt oder die Höhen fehlen.
    pub vertical: Vec<String>,
    /// Was eingerechnet ist und was nicht, in einem Satz.
    pub basis: String,
}

/// Ein Abschnitt der Route innerhalb eines Luftraums.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteSectionView {
    /// Strecke ab dem ersten Wegpunkt bis zum Eintritt in Seemeilen; fehlt,
    /// wenn die Route im Luftraum beginnt.
    pub entry_nm: Option<f64>,
    /// Strecke ab dem ersten Wegpunkt bis zum Austritt in Seemeilen; fehlt,
    /// wenn die Route im Luftraum endet.
    pub exit_nm: Option<f64>,
    /// Länge des Abschnitts in Seemeilen.
    pub length_nm: f64,
}

/// Ein Luftraum entlang der Route.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteAirspaceView {
    /// Name wie in der Quelle.
    pub name: String,
    /// Kurzbezeichnung der Art, z.B. `CTR`.
    pub kind: String,
    /// Kurzzeichen der Klasse, z.B. `D`.
    pub class: String,
    /// Untergrenze wie veröffentlicht.
    pub lower: String,
    /// Obergrenze wie veröffentlicht.
    pub upper: String,
    /// Zusätze: Aktivierung, Befristung, Zusätze zu den Grenzen.
    pub notes: Vec<String>,
    /// Frequenzen, die die Quelle am Luftraum nennt, mit Rufnamen; die
    /// Hauptfrequenz vorn.
    pub frequencies: Vec<String>,
    /// Ob es ein großräumiges Gebiet ist, das die Anzeige ans Ende stellt.
    pub wide_area: bool,
    /// Die Abschnitte der Route im Luftraum, in Flugrichtung.
    pub sections: Vec<RouteSectionView>,
    /// Quelle und Datenstand.
    pub origin: String,
    /// Wie die geplante Flughöhe zum Luftraum liegt; fehlt ohne geplante
    /// Flughöhe.
    pub altitude: Option<AltitudeFitView>,
    /// Dasselbe in Worten, mit Abstand und dem, was für eine sichere Antwort
    /// fehlt.
    pub altitude_text: Option<String>,
    /// Die höchste Stufe, die eine Warnung vor diesem Luftraum erreichen
    /// kann; fehlt, wenn er nie warnt.
    pub alert_level: Option<AlertLevelView>,
    /// Kürzel der Quelle; mit `record_id` zeigt ein Tipp den Luftraum auf
    /// der Karte (PLN-009).
    pub source: String,
    /// Kennung des Luftraums in der Quelle.
    pub record_id: String,
}

/// Wie die geplante Flughöhe zu einem Luftraum entlang der Route liegt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AltitudeFitView {
    /// Die Reiseflughöhe liegt im Luftraum.
    Cruise,
    /// Nur im Steig- oder Sinkflug möglich.
    ClimbOrDescent,
    /// Lässt sich nicht sicher sagen (QNH oder Gelände fehlt).
    Uncertain,
    /// Der Luftraum liegt über der Flughöhe.
    Below,
    /// Der Luftraum liegt unter dem ganzen Flug.
    Above,
}

impl From<PlannedFit> for AltitudeFitView {
    fn from(fit: PlannedFit) -> Self {
        match fit {
            PlannedFit::Cruise => Self::Cruise,
            PlannedFit::ClimbOrDescent => Self::ClimbOrDescent,
            PlannedFit::Uncertain => Self::Uncertain,
            PlannedFit::Below { .. } => Self::Below,
            PlannedFit::Above { .. } => Self::Above,
        }
    }
}

/// Was der Plan über das Gelände entlang der Route sagt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteTerrainView {
    /// Quelle und Datenstand der Geländedaten.
    pub source: String,
    /// Höchstes Gelände im Streifen um die Route in Fuß über dem Meer; fehlt,
    /// wenn die Geländedatei die Route nirgends abdeckt.
    pub highest_ft: Option<f64>,
    /// Wo es liegt, in Seemeilen ab dem ersten Wegpunkt.
    pub highest_at_nm: Option<f64>,
    /// Geringster Abstand der geplanten Flughöhe zum Gelände samt Zuschlag in
    /// Fuß; fehlt ohne geplante Flughöhe.
    pub clearance_ft: Option<f64>,
    /// Wo er liegt, in Seemeilen ab dem ersten Wegpunkt.
    pub clearance_at_nm: Option<f64>,
    /// Ob der Abstand unter der Mindesthöhe über Grund liegt.
    pub below_minimum: bool,
    /// Länge der Route ohne Geländedaten in Seemeilen.
    pub without_data_nm: f64,
}

fn route_terrain(plan: &RoutePlan) -> Option<RouteTerrainView> {
    let terrain = plan.terrain.as_ref()?;
    let highest = terrain
        .samples
        .iter()
        .filter_map(|sample| sample.highest.map(|top| (top, sample.distance)))
        .max_by(|a, b| a.0.as_ft().total_cmp(&b.0.as_ft()));
    let clearance = terrain.clearance.as_ref();
    Some(RouteTerrainView {
        source: format!("{}, Stand {}", terrain.source, german_date(terrain.as_of)),
        highest_ft: highest.map(|(top, _)| top.as_ft()),
        highest_at_nm: highest.map(|(_, distance)| distance.as_nm()),
        clearance_ft: clearance.map(|clearance| clearance.clearance.as_ft()),
        clearance_at_nm: clearance.map(|clearance| clearance.at.distance.as_nm()),
        below_minimum: clearance.is_some_and(|clearance| clearance.below_minimum),
        without_data_nm: clearance.map_or(0.0, |clearance| clearance.without_data.as_nm()),
    })
}

impl From<&AirspaceCrossing> for RouteAirspaceView {
    fn from(crossing: &AirspaceCrossing) -> Self {
        let airspace = &crossing.airspace;
        let vertical = airspace.shape.vertical();
        Self {
            name: airspace.name.clone(),
            kind: labels::airspace_kind(airspace.kind).to_owned(),
            class: labels::airspace_class(airspace.class).to_owned(),
            lower: vertical.lower().to_string(),
            upper: vertical.upper().to_string(),
            notes: labels::airspace_notes(airspace),
            frequencies: labels::airspace_frequencies(airspace),
            wide_area: labels::is_wide_area(airspace.kind),
            sections: crossing
                .traversals
                .iter()
                .map(|traversal| RouteSectionView {
                    entry_nm: traversal
                        .entry
                        .crosses_boundary
                        .then(|| traversal.entry.distance.as_nm()),
                    exit_nm: traversal
                        .exit
                        .crosses_boundary
                        .then(|| traversal.exit.distance.as_nm()),
                    length_nm: traversal.length().as_nm(),
                })
                .collect(),
            origin: origin_text(&airspace.origin),
            altitude: None,
            altitude_text: None,
            alert_level: ofd_alerts::highest_level(airspace).map(Into::into),
            source: airspace.origin.source.code().to_owned(),
            record_id: airspace.origin.record_id.clone(),
        }
    }
}

/// Der Stand der Route nach jedem Schritt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteView {
    /// Die Wegpunkte in Flugrichtung; auch einer allein oder keiner.
    pub waypoints: Vec<RouteWaypointView>,
    /// Die Legs, sobald es mindestens zwei Wegpunkte gibt.
    pub legs: Vec<RouteLegView>,
    /// Gesamtlänge in Seemeilen.
    pub total_distance_nm: f64,
    /// Summen des Navlogs, wenn eines gerechnet ist.
    pub navlog: Option<NavlogTotalsView>,
    /// Warum es kein Navlog gibt, obwohl Angaben vorliegen, etwa zu starker
    /// Wind.
    pub navlog_problem: Option<String>,
    /// Alle Lufträume, deren seitliche Grenze die Route kreuzt, ohne
    /// Rücksicht auf die Flughöhe, geordnet nach dem ersten Eintritt.
    pub airspaces: Vec<RouteAirspaceView>,
    /// Ob die Route ein Direct-To von der eigenen Position ist.
    pub direct_to: bool,
    /// Ob hinter einem Direct-To eine geplante Route wartet.
    pub can_resume: bool,
    /// Nummer des nächsten Wegpunkts im Flug, ab 0.
    pub target: Option<u32>,
    /// Was dem Piloten zur Route gesagt werden muss.
    pub notices: Vec<String>,
    /// Aus welchen Daten die Route gerechnet ist; fehlt ohne Legs.
    pub data: Option<String>,
    /// Die geplante Reiseflughöhe in Fuß über dem Meer, wenn die Lufträume
    /// danach beurteilt sind.
    pub cruise_ft: Option<f64>,
    /// Womit die Planung um Start und Ziel rechnet, wenn sie die Lufträume
    /// nach der Flughöhe ordnet (PLN-005), in einem Satz.
    pub climb_assumption: String,
    /// Das QNH in Hektopascal, wenn eines gesetzt ist.
    pub qnh_hpa: Option<f64>,
    /// Das Gelände entlang der Route, wenn ein Geländepaket geladen ist.
    pub terrain: Option<RouteTerrainView>,
    /// Der offene Flug: Flugzeug, Abflugzeit, Kraftstoff an Bord, Reserve
    /// und Wind.
    pub flight: FlightView,
    /// Das Urteil zum Kraftstoff (FUEL-001); fehlt ohne Legs.
    pub fuel: Option<FuelView>,
    /// Abflug und Ankunft gegen das Tageslicht (PLN-007); fehlt ohne
    /// Abflugzeit und ohne Navlog.
    pub daylight: Option<DaylightView>,
    /// Die Frequenzen in Flugreihenfolge (PLN-008).
    pub frequencies: Vec<RouteFrequencyView>,
    /// Die Etappen des Flugs (FLT-006); eine ohne Zwischenlandung, keine
    /// ohne Legs.
    pub stages: Vec<RouteStageView>,
    /// Womit beim Wind gerechnet ist (WX-004): `manual`, `forecast` oder
    /// `calm`; fehlt ohne Navlog.
    pub wind_basis: Option<String>,
    /// Dasselbe in einem Satz, mit Quelle und Stand der Vorhersage.
    pub wind_text: Option<String>,
    /// Dauer des ganzen Flugs samt Zeit am Boden in Sekunden; nur mit
    /// Navlog.
    pub duration_s: Option<f64>,
}

/// Einheit der Geschwindigkeit eines Flugzeugs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SpeedUnitView {
    /// Knoten.
    Knots,
    /// Kilometer je Stunde.
    KilometersPerHour,
}

impl From<SpeedUnit> for SpeedUnitView {
    fn from(unit: SpeedUnit) -> Self {
        match unit {
            SpeedUnit::Knots => Self::Knots,
            SpeedUnit::KilometersPerHour => Self::KilometersPerHour,
        }
    }
}

impl From<SpeedUnitView> for SpeedUnit {
    fn from(unit: SpeedUnitView) -> Self {
        match unit {
            SpeedUnitView::Knots => Self::Knots,
            SpeedUnitView::KilometersPerHour => Self::KilometersPerHour,
        }
    }
}

/// Art eines Flugzeugs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AircraftKindView {
    /// Motorflugzeug.
    Aeroplane,
    /// Ultraleichtflugzeug.
    Microlight,
    /// Motorsegler.
    MotorGlider,
}

impl From<AircraftKind> for AircraftKindView {
    fn from(kind: AircraftKind) -> Self {
        match kind {
            AircraftKind::Aeroplane => Self::Aeroplane,
            AircraftKind::Microlight => Self::Microlight,
            AircraftKind::MotorGlider => Self::MotorGlider,
        }
    }
}

impl From<AircraftKindView> for AircraftKind {
    fn from(kind: AircraftKindView) -> Self {
        match kind {
            AircraftKindView::Aeroplane => Self::Aeroplane,
            AircraftKindView::Microlight => Self::Microlight,
            AircraftKindView::MotorGlider => Self::MotorGlider,
        }
    }
}

/// Die Angaben zu einem Flugzeug, wie der Pilot sie eingibt (ACFT-001).
/// Außer dem Namen ist jede Angabe freiwillig.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AircraftInput {
    /// Name, unter dem der Pilot das Flugzeug auswählt.
    pub name: String,
    /// Kennzeichen.
    pub registration: Option<String>,
    /// Art des Flugzeugs.
    pub kind: Option<AircraftKindView>,
    /// Reisegeschwindigkeit (TAS) in der Einheit `speed_unit`.
    pub cruise_speed: Option<f64>,
    /// Verbrauch im Reiseflug in Litern je Stunde.
    pub fuel_flow_lph: Option<f64>,
    /// Ausfliegbarer Tankinhalt in Litern.
    pub usable_fuel_l: Option<f64>,
    /// Reserve in Minuten.
    pub reserve_min: f64,
    /// Einheit der Geschwindigkeit, wie auf dem Fahrtmesser.
    pub speed_unit: SpeedUnitView,
    /// Steigrate in Fuß je Minute (ACFT-006). Ohne sie rechnet das Navlog
    /// vom Start an mit der Reisegeschwindigkeit.
    pub climb_rate_fpm: Option<f64>,
    /// Geschwindigkeit (TAS) im Steigflug in der Einheit `speed_unit`.
    pub climb_speed: Option<f64>,
    /// Verbrauch im Steigflug in Litern je Stunde.
    pub climb_fuel_flow_lph: Option<f64>,
    /// Sinkrate in Fuß je Minute.
    pub descent_rate_fpm: Option<f64>,
    /// Geschwindigkeit (TAS) im Sinkflug in der Einheit `speed_unit`.
    pub descent_speed: Option<f64>,
    /// Verbrauch im Sinkflug in Litern je Stunde.
    pub descent_fuel_flow_lph: Option<f64>,
    /// Kraftstoff für Anlassen, Rollen und Abbremsen in Litern.
    pub taxi_fuel_l: Option<f64>,
    /// Mindestgeschwindigkeit in Landestellung (VS0) in der Einheit
    /// `speed_unit`.
    pub stall_speed: Option<f64>,
    /// Das Beladeblatt für Masse und Schwerpunkt.
    pub load_sheet: Option<LoadSheetInput>,
}

/// Einheit der Massen eines Beladeblatts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum MassUnitView {
    /// Kilogramm.
    Kilograms,
    /// Pfund.
    Pounds,
}

impl From<MassUnit> for MassUnitView {
    fn from(unit: MassUnit) -> Self {
        match unit {
            MassUnit::Kilograms => Self::Kilograms,
            MassUnit::Pounds => Self::Pounds,
        }
    }
}

impl From<MassUnitView> for MassUnit {
    fn from(unit: MassUnitView) -> Self {
        match unit {
            MassUnitView::Kilograms => Self::Kilograms,
            MassUnitView::Pounds => Self::Pounds,
        }
    }
}

/// Einheit der Hebelarme eines Beladeblatts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ArmUnitView {
    /// Meter.
    Meters,
    /// Millimeter.
    Millimeters,
    /// Zoll.
    Inches,
}

impl From<ArmUnit> for ArmUnitView {
    fn from(unit: ArmUnit) -> Self {
        match unit {
            ArmUnit::Meters => Self::Meters,
            ArmUnit::Millimeters => Self::Millimeters,
            ArmUnit::Inches => Self::Inches,
        }
    }
}

impl From<ArmUnitView> for ArmUnit {
    fn from(unit: ArmUnitView) -> Self {
        match unit {
            ArmUnitView::Meters => Self::Meters,
            ArmUnitView::Millimeters => Self::Millimeters,
            ArmUnitView::Inches => Self::Inches,
        }
    }
}

/// Eine Station eines Beladeblatts: ein Ort, an dem Masse liegen kann.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LoadStationInput {
    /// Die Kennung; 0 für eine neue Station, der Kern vergibt dann eine.
    pub id: u32,
    /// Name, z.B. `Pilot und Fluggast`.
    pub name: String,
    /// Hebelarm in der Einheit des Beladeblatts.
    pub arm: f64,
    /// Höchstlast in der Einheit des Beladeblatts.
    pub max_mass: Option<f64>,
}

/// Ein Punkt der Hüllkurve.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct EnvelopePointInput {
    /// Schwerpunktlage in der Einheit des Beladeblatts.
    pub arm: f64,
    /// Masse in der Einheit des Beladeblatts.
    pub mass: f64,
}

/// Das Beladeblatt eines Flugzeugs, wie der Pilot es aus Flughandbuch und
/// Wägebericht eingibt (ACFT-006). Massen und Hebelarme stehen in den
/// Einheiten `mass_unit` und `arm_unit`.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LoadSheetInput {
    /// Einheit der Massen.
    pub mass_unit: MassUnitView,
    /// Einheit der Hebelarme.
    pub arm_unit: ArmUnitView,
    /// Leermasse.
    pub empty_mass: f64,
    /// Schwerpunktlage der Leermasse.
    pub empty_arm: f64,
    /// Höchstzulässige Abflugmasse.
    pub max_takeoff_mass: f64,
    /// Höchstzulässige Landemasse.
    pub max_landing_mass: Option<f64>,
    /// Höchstzulässige Masse ohne Kraftstoff.
    pub max_zero_fuel_mass: Option<f64>,
    /// Die Stationen.
    pub stations: Vec<LoadStationInput>,
    /// Hebelarm des Kraftstoffs.
    pub fuel_arm: Option<f64>,
    /// Dichte des Kraftstoffs in Kilogramm je Liter.
    pub fuel_density_kg_per_l: Option<f64>,
    /// Die Hüllkurve als Vieleck; leer, wenn nur die Massen geprüft werden
    /// sollen.
    pub envelope: Vec<EnvelopePointInput>,
}

impl TryFrom<LoadSheetInput> for LoadSheet {
    type Error = AppError;

    fn try_from(input: LoadSheetInput) -> Result<Self, AppError> {
        let mass_unit = MassUnit::from(input.mass_unit);
        let arm_unit = ArmUnit::from(input.arm_unit);
        let mass = |value: f64| mass_unit.mass(value).map_err(failed);
        let arm = |value: f64| arm_unit.arm(value).map_err(failed);
        // Neue Stationen bekommen Kennungen hinter der höchsten vergebenen.
        let mut next = input
            .stations
            .iter()
            .map(|station| station.id)
            .max()
            .unwrap_or(0);
        let mut stations = Vec::with_capacity(input.stations.len());
        for station in input.stations {
            let id = if station.id == 0 {
                next = next.saturating_add(1);
                next
            } else {
                station.id
            };
            stations.push(LoadStation {
                id,
                name: station.name,
                arm: arm(station.arm)?,
                max_mass: station.max_mass.map(mass).transpose()?,
            });
        }
        let mut envelope = Vec::with_capacity(input.envelope.len());
        for point in input.envelope {
            envelope.push(EnvelopePoint {
                arm: arm(point.arm)?,
                mass: mass(point.mass)?,
            });
        }
        Ok(Self {
            mass_unit,
            arm_unit,
            max_landing_mass: input.max_landing_mass.map(mass).transpose()?,
            max_zero_fuel_mass: input.max_zero_fuel_mass.map(mass).transpose()?,
            stations,
            fuel_arm: input.fuel_arm.map(arm).transpose()?,
            fuel_density_kg_per_l: input.fuel_density_kg_per_l,
            envelope,
            ..Self::new(
                mass(input.empty_mass)?,
                arm(input.empty_arm)?,
                mass(input.max_takeoff_mass)?,
            )
        })
    }
}

impl From<&LoadSheet> for LoadSheetInput {
    fn from(sheet: &LoadSheet) -> Self {
        let mass = |value| sheet.mass_unit.value(value);
        let arm = |value| sheet.arm_unit.value(value);
        Self {
            mass_unit: sheet.mass_unit.into(),
            arm_unit: sheet.arm_unit.into(),
            empty_mass: mass(sheet.empty_mass),
            empty_arm: arm(sheet.empty_arm),
            max_takeoff_mass: mass(sheet.max_takeoff_mass),
            max_landing_mass: sheet.max_landing_mass.map(mass),
            max_zero_fuel_mass: sheet.max_zero_fuel_mass.map(mass),
            stations: sheet
                .stations
                .iter()
                .map(|station| LoadStationInput {
                    id: station.id,
                    name: station.name.clone(),
                    arm: arm(station.arm),
                    max_mass: station.max_mass.map(mass),
                })
                .collect(),
            fuel_arm: sheet.fuel_arm.map(arm),
            fuel_density_kg_per_l: sheet.fuel_density_kg_per_l,
            envelope: sheet
                .envelope
                .iter()
                .map(|point| EnvelopePointInput {
                    arm: arm(point.arm),
                    mass: mass(point.mass),
                })
                .collect(),
        }
    }
}

/// Steig- oder Sinkflug aus den Eingaben: Ohne Rate gibt es keinen, und
/// eine Geschwindigkeit oder ein Verbrauch ohne Rate ist ein Fehler, damit
/// keine Eingabe stillschweigend wegfällt.
fn vertical_performance(
    what: &str,
    unit: SpeedUnit,
    rate_fpm: Option<f64>,
    speed: Option<f64>,
    fuel_flow_lph: Option<f64>,
) -> Result<Option<VerticalPerformance>, AppError> {
    let Some(rate) = rate_fpm else {
        if speed.is_some() || fuel_flow_lph.is_some() {
            return Err(failed(format!(
                "{what}: Ohne Rate in ft/min lassen sich Geschwindigkeit und Verbrauch nicht \
                 verwenden"
            )));
        }
        return Ok(None);
    };
    Ok(Some(VerticalPerformance {
        rate: Speed::from_ft_per_min(rate).map_err(failed)?,
        true_airspeed: speed
            .map(|value| unit.speed(value))
            .transpose()
            .map_err(failed)?,
        fuel_flow: fuel_flow_lph
            .map(FuelFlow::from_liters_per_hour)
            .transpose()
            .map_err(failed)?,
    }))
}

impl TryFrom<AircraftInput> for AircraftProfile {
    type Error = AppError;

    fn try_from(input: AircraftInput) -> Result<Self, AppError> {
        let unit = SpeedUnit::from(input.speed_unit);
        Ok(Self {
            name: input.name,
            registration: input.registration,
            kind: input.kind.map(Into::into),
            cruise_speed: input
                .cruise_speed
                .map(|value| unit.speed(value))
                .transpose()
                .map_err(failed)?,
            fuel_flow: input
                .fuel_flow_lph
                .map(FuelFlow::from_liters_per_hour)
                .transpose()
                .map_err(failed)?,
            usable_fuel: input
                .usable_fuel_l
                .map(FuelVolume::from_liters)
                .transpose()
                .map_err(failed)?,
            reserve: seconds(input.reserve_min * 60.0)?,
            speed_unit: unit,
            climb: vertical_performance(
                "Steigflug",
                unit,
                input.climb_rate_fpm,
                input.climb_speed,
                input.climb_fuel_flow_lph,
            )?,
            descent: vertical_performance(
                "Sinkflug",
                unit,
                input.descent_rate_fpm,
                input.descent_speed,
                input.descent_fuel_flow_lph,
            )?,
            taxi_fuel: input
                .taxi_fuel_l
                .map(FuelVolume::from_liters)
                .transpose()
                .map_err(failed)?,
            stall_speed: input
                .stall_speed
                .map(|value| unit.speed(value))
                .transpose()
                .map_err(failed)?,
            load_sheet: input.load_sheet.map(TryInto::try_into).transpose()?,
        })
    }
}

/// Art einer Checkliste.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ChecklistKindView {
    /// Für den normalen Ablauf.
    Normal,
    /// Für den Notfall.
    Emergency,
}

impl From<ChecklistKind> for ChecklistKindView {
    fn from(kind: ChecklistKind) -> Self {
        match kind {
            ChecklistKind::Normal => Self::Normal,
            ChecklistKind::Emergency => Self::Emergency,
        }
    }
}

impl From<ChecklistKindView> for ChecklistKind {
    fn from(kind: ChecklistKindView) -> Self {
        match kind {
            ChecklistKindView::Normal => Self::Normal,
            ChecklistKindView::Emergency => Self::Emergency,
        }
    }
}

/// Ein Punkt einer Checkliste.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChecklistItemView {
    /// Was zu prüfen ist, z.B. `Bremse`.
    pub text: String,
    /// Was dabei herauskommen soll, z.B. `gesetzt`.
    pub response: Option<String>,
    /// Ob der Punkt im offenen Flug abgehakt ist; am Flugzeug immer `false`.
    pub done: bool,
}

/// Eine Checkliste eines Flugzeugs (CHK-001), im Flug mit ihrem Stand
/// (CHK-002).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChecklistView {
    /// Die Kennung im Kern.
    pub id: u64,
    /// Der Name, z.B. `Vor dem Anlassen`.
    pub name: String,
    /// Die Art.
    pub kind: ChecklistKindView,
    /// Die Punkte.
    pub items: Vec<ChecklistItemView>,
    /// Die Punkte als Text zum Bearbeiten, ein Punkt je Zeile.
    pub text: String,
    /// Zahl der abgehakten Punkte im offenen Flug.
    pub checked: u32,
    /// Der erste offene Punkt, ab 0; fehlt, wenn alle abgehakt sind.
    pub next_item: Option<u32>,
    /// Der Stand in Worten, z.B. `2 von 7` oder `fertig`.
    pub progress: String,
    /// Was die Zeile anbietet (UX-020): unter „Checklisten“ das Öffnen und
    /// in der Planung dahinter das Ändern, in den Angaben des Flugzeugs das
    /// Ändern.
    pub offer: RowOfferView,
}

fn checklist_view(
    id: ChecklistId,
    checklist: &Checklist,
    done: &[bool],
    offer: RowOffer,
) -> ChecklistView {
    let checked = done.iter().filter(|done| **done).count();
    let count = checklist.items.len();
    ChecklistView {
        id: id.0,
        name: checklist.name.clone(),
        kind: checklist.kind.into(),
        items: checklist
            .items
            .iter()
            .enumerate()
            .map(|(index, item)| ChecklistItemView {
                text: item.text.clone(),
                response: item.response.clone(),
                done: done.get(index).copied().unwrap_or(false),
            })
            .collect(),
        text: checklist.to_text(),
        checked: u32::try_from(checked).unwrap_or(u32::MAX),
        next_item: done
            .iter()
            .position(|done| !done)
            .or((done.len() < count).then_some(done.len()))
            .and_then(|item| u32::try_from(item).ok()),
        progress: if checked == count {
            "fertig".to_owned()
        } else if checked == 0 {
            if count == 1 {
                "1 Punkt".to_owned()
            } else {
                format!("{count} Punkte")
            }
        } else {
            format!("{checked} von {count}")
        },
        offer: offer.into(),
    }
}

/// Die Checklisten eines Flugzeugs, wie sie in seinen Angaben stehen.
fn aircraft_checklists(aircraft: &StoredAircraft) -> Vec<ChecklistView> {
    let count = aircraft.checklists.len();
    aircraft
        .checklists
        .iter()
        .enumerate()
        .map(|(position, stored)| {
            checklist_view(
                stored.id,
                &stored.checklist,
                &[],
                checklist_edit_row(&stored.checklist.name, position, count),
            )
        })
        .collect()
}

/// Die Checklisten des offenen Flugs (CHK-002).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ChecklistBoardView {
    /// Name des Flugzeugs, wenn eines gewählt ist.
    pub aircraft: Option<String>,
    /// Die Checklisten in der Reihenfolge des Flugzeugs.
    pub lists: Vec<ChecklistView>,
    /// Die erste Checkliste für den normalen Ablauf, die noch nicht fertig
    /// ist.
    pub next: Option<u64>,
    /// Ob sich die Checklisten gerade ändern lassen: in der Planung.
    pub editable: bool,
}

impl From<&ChecklistBoard> for ChecklistBoardView {
    fn from(board: &ChecklistBoard) -> Self {
        Self {
            aircraft: board.aircraft.clone(),
            lists: board
                .lists
                .iter()
                .map(|list| {
                    checklist_view(
                        list.id,
                        &list.checklist,
                        &list.done,
                        checklist_run_row(&list.checklist.name, board.editable),
                    )
                })
                .collect(),
            next: board.next.map(|id| id.0),
            editable: board.editable,
        }
    }
}

/// Wie Masse und Schwerpunkt des offenen Flugs ausfallen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum LoadingVerdictView {
    /// Nicht beurteilt: Etwas fehlt.
    NotAssessed,
    /// Beurteilt, nichts zu beanstanden.
    WithinLimits,
    /// Beurteilt und zulässig; der Pilot muss etwas wissen.
    Notice,
    /// Eine Grenze ist verletzt.
    Problem,
}

/// Eine Station mit dem, was im offenen Flug dort liegt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StationLoadView {
    /// Die Kennung der Station.
    pub id: u32,
    /// Ihr Name.
    pub name: String,
    /// Hebelarm und Höchstlast in Worten, z.B. `0,143 m · höchstens 20 kg`.
    pub detail: String,
    /// Die Masse dort in der Einheit des Beladeblatts; fehlt ohne Angabe.
    pub mass: Option<f64>,
}

/// Eine Zeile des Beladeplans.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LoadLineView {
    /// Was die Zeile nennt, z.B. `Leermasse` oder `Abflug`.
    pub name: String,
    /// Die Masse mit Einheit.
    pub mass: String,
    /// Der Hebelarm oder die Schwerpunktlage mit Einheit.
    pub arm: String,
    /// Ob die Zeile eine Summe ist: ohne Kraftstoff, Abflug, Landung.
    pub total: bool,
    /// Ob bei dieser Summe eine Grenze verletzt ist.
    pub outside: bool,
}

/// Ein Punkt im Diagramm der Schwerpunktgrenzen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LoadPointView {
    /// Was der Punkt zeigt: `Ohne Kraftstoff`, `Abflug` oder `Landung`.
    pub label: String,
    /// Schwerpunktlage in der Einheit des Beladeblatts.
    pub arm: f64,
    /// Masse in der Einheit des Beladeblatts.
    pub mass: f64,
    /// Ob der Schwerpunkt dort außerhalb der Hüllkurve liegt.
    pub outside: bool,
}

/// Masse und Schwerpunkt des offenen Flugs (WB-002, WB-003).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LoadingView {
    /// Das Ergebnis.
    pub verdict: LoadingVerdictView,
    /// Das Ergebnis in einem Satz.
    pub headline: String,
    /// Ob das Flugzeug des Flugs ein Beladeblatt hat: Nur dann gibt es
    /// Stationen zum Beladen.
    pub has_sheet: bool,
    /// Kürzel der Masseneinheit, z.B. `kg`.
    pub mass_unit: String,
    /// Kürzel der Einheit der Hebelarme, z.B. `mm`.
    pub arm_unit: String,
    /// Die Stationen des Beladeblatts mit dem, was dort liegt.
    pub stations: Vec<StationLoadView>,
    /// Der Beladeplan Zeile für Zeile mit den Summen; leer, solange nichts
    /// beurteilt ist.
    pub lines: Vec<LoadLineView>,
    /// Die Punkte fürs Diagramm; leer ohne Ergebnis.
    pub points: Vec<LoadPointView>,
    /// Die Hüllkurve fürs Diagramm in den Einheiten des Beladeblatts.
    pub envelope: Vec<EnvelopePointInput>,
    /// Was nicht zulässig ist, je ein Satz.
    pub problems: Vec<String>,
    /// Was der Pilot zum Ergebnis wissen muss.
    pub notices: Vec<String>,
    /// Mit welchem Kraftstoff gerechnet ist, z.B. `70 l an Bord, 3 l fürs
    /// Rollen, 67 l beim Abheben`.
    pub fuel: Option<String>,
}

/// Baut die Ansicht von Masse und Schwerpunkt für den offenen Flug.
fn loading_view(flight: &FlightStatus) -> LoadingView {
    let sheet = flight
        .aircraft
        .as_ref()
        .and_then(|aircraft| aircraft.profile.load_sheet.as_ref());
    let report = flight.loading.assessed();
    let (mass_unit, arm_unit) = sheet.map_or((MassUnit::Kilograms, ArmUnit::Meters), |sheet| {
        (sheet.mass_unit, sheet.arm_unit)
    });
    let problems = report.map_or_else(Vec::new, |report| report.problems());
    let notices = report.map_or_else(Vec::new, |report| report.notices());
    let mut lines = Vec::new();
    let mut points = Vec::new();
    if let Some(report) = report {
        let result = &report.result;
        lines.extend(result.lines.iter().map(|line| LoadLineView {
            name: line.name.clone(),
            mass: mass_unit.text(line.mass),
            arm: arm_unit.text(line.arm),
            total: false,
            outside: false,
        }));
        for total in report.totals() {
            lines.push(LoadLineView {
                name: total.label.to_owned(),
                mass: mass_unit.text(total.point.mass),
                arm: arm_unit.text(total.point.arm),
                total: true,
                outside: total.outside,
            });
            points.push(LoadPointView {
                label: total.label.to_owned(),
                arm: arm_unit.value(total.point.arm),
                mass: mass_unit.value(total.point.mass),
                outside: total.outside,
            });
        }
    }
    LoadingView {
        verdict: match report {
            None => LoadingVerdictView::NotAssessed,
            Some(_) if !problems.is_empty() => LoadingVerdictView::Problem,
            Some(_) if !notices.is_empty() => LoadingVerdictView::Notice,
            Some(_) => LoadingVerdictView::WithinLimits,
        },
        headline: flight.loading.headline(),
        has_sheet: sheet.is_some(),
        mass_unit: mass_unit.code().to_owned(),
        arm_unit: arm_unit.code().to_owned(),
        stations: sheet.map_or_else(Vec::new, |sheet| {
            sheet
                .stations
                .iter()
                .map(|station| StationLoadView {
                    id: station.id,
                    name: station.name.clone(),
                    detail: match station.max_mass {
                        Some(max) => format!(
                            "{} · höchstens {}",
                            arm_unit.text(station.arm),
                            mass_unit.text(max)
                        ),
                        None => arm_unit.text(station.arm),
                    },
                    mass: flight
                        .extras
                        .loading
                        .at(station.id)
                        .map(|mass| mass_unit.value(mass)),
                })
                .collect()
        }),
        lines,
        points,
        envelope: sheet.map_or_else(Vec::new, |sheet| {
            sheet
                .envelope
                .iter()
                .map(|point| EnvelopePointInput {
                    arm: arm_unit.value(point.arm),
                    mass: mass_unit.value(point.mass),
                })
                .collect()
        }),
        problems,
        notices,
        fuel: report.map(|report| report.fuel_text()),
    }
}

/// Ein angelegtes Flugzeug.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AircraftView {
    /// Die Kennung im Kern.
    pub id: u64,
    /// Die Angaben, wie sie eingegeben wurden.
    pub input: AircraftInput,
    /// Name mit Kennzeichen, z.B. `DA 40 (D-EABC)`.
    pub title: String,
    /// Die Zahlen in einer Zeile, z.B. `110 kt · 28 l/h · 150 l · UL`; was
    /// fehlt, steht nicht da.
    pub summary: String,
    /// Was fehlt und was daraus folgt, z.B. `Ohne Reisegeschwindigkeit kein
    /// Navlog`.
    pub gaps: Vec<String>,
    /// Kürzel der Einheit, z.B. `km/h`.
    pub speed_unit_label: String,
    /// Die Checklisten des Flugzeugs (CHK-001).
    pub checklists: Vec<ChecklistView>,
    /// Was die Zeile in der Liste der Flugzeuge anbietet (UX-020). Ob der
    /// offene Flug das Flugzeug hat, weiß nur [`FlightDeck::aircraft`];
    /// überall sonst steht hier, was ein nicht gewähltes anbietet.
    pub offer: RowOfferView,
    /// Wann die Angaben zuletzt geändert wurden, in Sekunden seit 1970.
    pub modified_unix_s: f64,
    /// Was das Flugzeug für den Flugplan nennt (FPL-001), wenn es etwas
    /// nennt.
    pub flight_plan: Option<FplAircraftInput>,
}

/// Was der Flugplan über ein Flugzeug wissen will (FPL-001).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FplAircraftInput {
    /// ICAO-Typenbezeichnung, z.B. `C172`; `ZZZZ`, wenn es keine gibt.
    pub type_designator: String,
    /// Das Muster in Worten, nur zu `ZZZZ`.
    pub type_name: String,
    /// Wirbelschleppenkategorie: `L`, `M`, `H` oder `J`.
    pub wake: String,
    /// Feld 10a: Funk- und Navigationsausrüstung, z.B. `Y`.
    pub equipment: String,
    /// Feld 10b: Transponder, z.B. `S`.
    pub surveillance: String,
    /// Farbe und Markierungen.
    pub colour: String,
    /// Notfunk UHF auf 243,0 MHz.
    pub radio_uhf: bool,
    /// Notfunk VHF auf 121,5 MHz.
    pub radio_vhf: bool,
    /// Notsender (ELT).
    pub radio_elt: bool,
    /// Überlebensausrüstung Polar.
    pub survival_polar: bool,
    /// Überlebensausrüstung Wüste.
    pub survival_desert: bool,
    /// Überlebensausrüstung See.
    pub survival_maritime: bool,
    /// Überlebensausrüstung Dschungel.
    pub survival_jungle: bool,
    /// Schwimmwesten mit Licht.
    pub jackets_light: bool,
    /// Schwimmwesten mit Fluoreszein.
    pub jackets_fluorescein: bool,
    /// Schwimmwesten mit UHF-Funk.
    pub jackets_uhf: bool,
    /// Schwimmwesten mit VHF-Funk.
    pub jackets_vhf: bool,
}

impl From<&FplAircraft> for FplAircraftInput {
    fn from(data: &FplAircraft) -> Self {
        Self {
            type_designator: data.type_designator.clone(),
            type_name: data.type_name.clone(),
            wake: data.wake.code().to_owned(),
            equipment: data.equipment.clone(),
            surveillance: data.surveillance.clone(),
            colour: data.colour.clone(),
            radio_uhf: data.emergency_radio.uhf,
            radio_vhf: data.emergency_radio.vhf,
            radio_elt: data.emergency_radio.elt,
            survival_polar: data.survival.polar,
            survival_desert: data.survival.desert,
            survival_maritime: data.survival.maritime,
            survival_jungle: data.survival.jungle,
            jackets_light: data.jackets.light,
            jackets_fluorescein: data.jackets.fluorescein,
            jackets_uhf: data.jackets.uhf,
            jackets_vhf: data.jackets.vhf,
        }
    }
}

impl TryFrom<FplAircraftInput> for FplAircraft {
    type Error = AppError;

    fn try_from(input: FplAircraftInput) -> Result<Self, AppError> {
        Ok(Self {
            type_designator: input.type_designator,
            type_name: input.type_name,
            wake: WakeCategory::from_code(&input.wake).ok_or_else(|| {
                failed(format!(
                    "unbekannte Wirbelschleppenkategorie „{}“",
                    input.wake
                ))
            })?,
            equipment: input.equipment,
            surveillance: input.surveillance,
            colour: input.colour,
            emergency_radio: EmergencyRadio {
                uhf: input.radio_uhf,
                vhf: input.radio_vhf,
                elt: input.radio_elt,
            },
            survival: SurvivalEquipment {
                polar: input.survival_polar,
                desert: input.survival_desert,
                maritime: input.survival_maritime,
                jungle: input.survival_jungle,
            },
            jackets: LifeJackets {
                light: input.jackets_light,
                fluorescein: input.jackets_fluorescein,
                uhf: input.jackets_uhf,
                vhf: input.jackets_vhf,
            },
        })
    }
}

impl From<&StoredAircraft> for AircraftView {
    fn from(aircraft: &StoredAircraft) -> Self {
        let profile = &aircraft.profile;
        let unit = profile.speed_unit;
        let decimal = |value: f64| {
            if (value - value.round()).abs() < 0.05 {
                format!("{value:.0}")
            } else {
                format!("{value:.1}").replace('.', ",")
            }
        };
        let mut summary = Vec::new();
        summary.extend(profile.cruise_speed.map(|speed| unit.text(speed)));
        summary.extend(
            profile
                .fuel_flow
                .map(|flow| format!("{} l/h", decimal(flow.as_liters_per_hour()))),
        );
        summary.extend(
            profile
                .usable_fuel
                .map(|fuel| format!("{} l", decimal(fuel.as_liters()))),
        );
        summary.extend(profile.kind.map(|kind| kind.to_string()));
        let mut gaps = Vec::new();
        if profile.cruise_speed.is_none() {
            gaps.push("Ohne Reisegeschwindigkeit kein Navlog".to_owned());
        }
        if profile.fuel_flow.is_none() {
            gaps.push("Ohne Verbrauch kein Kraftstoff".to_owned());
        }
        if profile.usable_fuel.is_none() {
            gaps.push("Ohne Tankinhalt keine Vorgabe „voller Tank“".to_owned());
        }
        Self {
            id: aircraft.id.0,
            input: AircraftInput {
                name: profile.name.clone(),
                registration: profile.registration.clone(),
                kind: profile.kind.map(Into::into),
                cruise_speed: profile.cruise_speed.map(|speed| unit.value(speed)),
                fuel_flow_lph: profile.fuel_flow.map(FuelFlow::as_liters_per_hour),
                usable_fuel_l: profile.usable_fuel.map(FuelVolume::as_liters),
                reserve_min: profile.reserve.as_secs_f64() / 60.0,
                speed_unit: unit.into(),
                climb_rate_fpm: profile.climb.map(|climb| climb.rate.as_ft_per_min()),
                climb_speed: profile
                    .climb
                    .and_then(|climb| climb.true_airspeed)
                    .map(|speed| unit.value(speed)),
                climb_fuel_flow_lph: profile
                    .climb
                    .and_then(|climb| climb.fuel_flow)
                    .map(FuelFlow::as_liters_per_hour),
                descent_rate_fpm: profile.descent.map(|descent| descent.rate.as_ft_per_min()),
                descent_speed: profile
                    .descent
                    .and_then(|descent| descent.true_airspeed)
                    .map(|speed| unit.value(speed)),
                descent_fuel_flow_lph: profile
                    .descent
                    .and_then(|descent| descent.fuel_flow)
                    .map(FuelFlow::as_liters_per_hour),
                taxi_fuel_l: profile.taxi_fuel.map(FuelVolume::as_liters),
                stall_speed: profile.stall_speed.map(|speed| unit.value(speed)),
                load_sheet: profile.load_sheet.as_ref().map(Into::into),
            },
            title: profile.title(),
            summary: summary.join(" · "),
            gaps,
            speed_unit_label: unit.label().to_owned(),
            checklists: aircraft_checklists(aircraft),
            offer: aircraft_row(aircraft, false).into(),
            modified_unix_s: unix_seconds(aircraft.modified),
            flight_plan: aircraft.flight_plan.as_ref().map(Into::into),
        }
    }
}

/// Der offene Flug.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FlightView {
    /// Die Kennung im Kern.
    pub id: u64,
    /// Das gewählte Flugzeug.
    pub aircraft: Option<AircraftView>,
    /// Warum es kein Navlog gibt, wenn das am Flugzeug liegt: Es ist keines
    /// gewählt, oder es nennt keine Reisegeschwindigkeit.
    pub navlog_gap: Option<String>,
    /// Die geplante Abflugzeit in Sekunden seit 1970.
    pub departure_unix_s: Option<f64>,
    /// Kraftstoff an Bord in Litern, wenn der Pilot ihn angegeben hat.
    pub fuel_on_board_l: Option<f64>,
    /// Die Reserve in Minuten, mit der gerechnet wird.
    pub reserve_min: Option<f64>,
    /// Die eigene Reserve des Flugs in Minuten, wenn sie von der Vorgabe des
    /// Flugzeugs abweicht.
    pub own_reserve_min: Option<f64>,
    /// Richtung, aus der der Wind kommt, rechtweisend in Grad.
    pub wind_from_deg: Option<f64>,
    /// Windgeschwindigkeit in Knoten.
    pub wind_speed_kt: Option<f64>,
    /// Die geplante Reiseflughöhe in Fuß über dem Meer.
    pub altitude_ft: Option<f64>,
    /// Kürzel der Einheit, in der Geschwindigkeiten zu diesem Flug stehen.
    pub speed_unit_label: String,
    /// Flugzeit des geflogenen Flugs in Sekunden, wenn er beendet ist.
    pub flown_time_s: Option<f64>,
    /// Die Beschriftung des Knopfs „Voll getankt“ neben „Kraftstoff an
    /// Bord“ mit der Menge, z.B. `Voll getankt (150 l)` (FUEL-004); fehlt
    /// ohne Flugzeug, ohne Tankinhalt im Profil und wenn genau diese Menge
    /// schon angegeben ist. Der Knopf ruft `flight_fill_tank`.
    pub full_tank_label: Option<String>,
    /// Der Knopf „Voll getankt“ in der Zeile „Kraftstoff an Bord“ mit
    /// seinem Zustand (FUEL-004); fehlt ohne Flugzeug und ohne Tankinhalt
    /// im Profil. Die App zeichnet diesen Knopf.
    pub full_tank: Option<FullTankView>,
}

/// Der Knopf „Voll getankt“ (FUEL-004).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FullTankView {
    /// Die Beschriftung, `Voll getankt`.
    pub label: String,
    /// Der ausfliegbare Tankinhalt in Litern, für die Sprachausgabe.
    pub liters: f64,
    /// Ob der volle Tank die Angabe des Piloten ist: Dann ist der Knopf an,
    /// und ein Tipp nimmt die Angabe zurück (`flight_set_fuel` ohne Menge).
    /// Sonst trägt ein Tipp den vollen Tank ein (`flight_fill_tank`).
    pub stated: bool,
}

impl From<&FlightStatus> for FlightView {
    fn from(flight: &FlightStatus) -> Self {
        let setup = &flight.setup;
        Self {
            id: flight.id.0,
            aircraft: flight.aircraft.as_ref().map(Into::into),
            navlog_gap: match &flight.aircraft {
                None => Some("Kein Flugzeug gewählt".to_owned()),
                Some(aircraft) if aircraft.profile.cruise_speed.is_none() => {
                    Some("Das Flugzeug nennt keine Reisegeschwindigkeit".to_owned())
                }
                Some(_) => None,
            },
            departure_unix_s: setup.departure.map(unix_seconds),
            fuel_on_board_l: setup.fuel_on_board.map(FuelVolume::as_liters),
            reserve_min: flight.reserve.map(|reserve| reserve.as_secs_f64() / 60.0),
            own_reserve_min: setup.reserve.map(|reserve| reserve.as_secs_f64() / 60.0),
            wind_from_deg: setup.wind.map(|wind| wind.from.as_degrees()),
            wind_speed_kt: setup.wind.map(|wind| wind.speed.as_kt()),
            altitude_ft: setup.altitude.map(AltitudeAmsl::as_ft),
            speed_unit_label: flight.speed_unit.label().to_owned(),
            flown_time_s: flight.flown.map(|flown| flown.flight_time.as_secs_f64()),
            full_tank_label: flight.full_tank_offer().map(|offer| offer.label),
            full_tank: flight.full_tank().map(|button| FullTankView {
                label: button.label,
                liters: button.fuel.as_liters(),
                stated: button.stated,
            }),
        }
    }
}

/// Wie das Urteil zum Kraftstoff ausfällt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FuelVerdictView {
    /// Es reicht, und die Reserve bleibt unangetastet.
    Sufficient,
    /// Es reicht nur mit Griff in die Reserve.
    IntoReserve,
    /// Es reicht nicht bis zum Ziel.
    Insufficient,
    /// Nicht beurteilt: Eine Angabe fehlt.
    NotAssessed,
    /// Nicht beurteilt: Die Angabe passt nicht zum Flugzeug.
    Rejected,
}

/// Das Urteil zum Kraftstoff (FUEL-001). Gerechnet, nicht gemessen.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FuelView {
    /// Das Ergebnis.
    pub verdict: FuelVerdictView,
    /// Das Ergebnis in einem Satz.
    pub headline: String,
    /// Kraftstoff an Bord beim Start in Litern, mit dem gerechnet wurde.
    pub on_board_l: Option<f64>,
    /// Ob das der volle Tank aus dem Profil ist, weil nichts angegeben ist.
    pub assumed_full: bool,
    /// Rest bei der Landung in Litern.
    pub at_landing_l: Option<f64>,
    /// Wie lange der Rest im Reiseflug reicht, in Sekunden.
    pub time_at_landing_s: Option<f64>,
    /// Was fehlt, damit bei der Landung die volle Reserve da ist, in Litern.
    pub short_of_reserve_l: Option<f64>,
    /// Kraftstoff fürs Rollen in Litern, der vor dem Abheben abgezogen ist
    /// (FUEL-003).
    pub taxi_l: Option<f64>,
}

impl From<&FuelState> for FuelView {
    fn from(state: &FuelState) -> Self {
        let plan = state.assessed();
        Self {
            verdict: match state {
                FuelState::NotAssessed(_) => FuelVerdictView::NotAssessed,
                FuelState::Rejected(_) => FuelVerdictView::Rejected,
                FuelState::Assessed(plan) => match plan.verdict {
                    FuelVerdict::Sufficient => FuelVerdictView::Sufficient,
                    FuelVerdict::IntoReserve { .. } => FuelVerdictView::IntoReserve,
                    FuelVerdict::Insufficient { .. } => FuelVerdictView::Insufficient,
                },
            },
            headline: state.headline(),
            on_board_l: plan.map(|plan| plan.on_board.as_liters()),
            assumed_full: plan.is_some_and(|plan| plan.assumed_full),
            at_landing_l: plan.map(|plan| plan.at_landing.as_liters()),
            time_at_landing_s: plan.map(|plan| plan.time_at_landing.as_secs_f64()),
            short_of_reserve_l: plan.map(|plan| plan.short_of_reserve.as_liters()),
            taxi_l: plan.and_then(|plan| plan.taxi).map(FuelVolume::as_liters),
        }
    }
}

/// Abflug und Ankunft gegen das Tageslicht (PLN-007).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DaylightView {
    /// Die Ankunft in Sekunden seit 1970: Abflugzeit plus Flugzeit des
    /// Navlogs.
    pub arrival_unix_s: f64,
    /// Sonnenuntergang am Ziel am Tag der Ankunft, in Sekunden seit 1970.
    pub sunset_unix_s: Option<f64>,
    /// Ende der bürgerlichen Dämmerung am Ziel, in Sekunden seit 1970.
    pub civil_dusk_unix_s: Option<f64>,
    /// Ob Abflug und Ankunft bei Tag liegen.
    pub in_daylight: bool,
    /// Ankunft und Sonnenuntergang in einem Satz.
    pub summary: String,
    /// Was dem Piloten gesagt werden muss, wenn Abflug oder Ankunft nicht
    /// bei Tag liegen.
    pub notices: Vec<String>,
}

/// Eine Zeile der Frequenzen in Flugreihenfolge (PLN-008).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RouteFrequencyView {
    /// Die Rolle in einem Wort: `Start`, `FIS`, `Zone`, `Zwischenlandung`
    /// oder `Ziel`.
    pub role: String,
    /// Bezeichnung, z.B. `EDAZ SCHOENHAGEN` oder `CTR DRESDEN`.
    pub title: String,
    /// Rufname und Frequenz, z.B. `DRESDEN TOWER 122,930`, oder der Satz,
    /// dass die Daten keine Frequenz nennen.
    pub contact: String,
    /// Ob die Daten eine Frequenz nennen.
    pub has_frequency: bool,
    /// Der Flugplatz, von dem die Frequenz eines Luftraums stammt, wenn sie
    /// nicht am Luftraum selbst steht.
    pub from_airport: Option<String>,
    /// Strecke ab dem ersten Wegpunkt in Seemeilen.
    pub distance_nm: f64,
    /// Quelle und Datenstand des Datensatzes, an dem die Frequenz steht,
    /// sonst des Flugplatzes oder Luftraums.
    pub origin: String,
    /// Der Flugplatz, wenn die Zeile einer ist, für die Flugplatzinfos.
    pub airport: Option<PointKeyView>,
}

impl From<&FrequencyEntry> for RouteFrequencyView {
    fn from(entry: &FrequencyEntry) -> Self {
        Self {
            role: match entry.role {
                FrequencyRole::Departure => "Start",
                FrequencyRole::Fis => "FIS",
                FrequencyRole::Airspace => "Zone",
                FrequencyRole::Destination => "Ziel",
                FrequencyRole::Stop => "Zwischenlandung",
            }
            .to_owned(),
            title: entry.title.clone(),
            contact: entry
                .contact
                .as_ref()
                .map_or_else(|| "Frequenz nicht in den Daten".to_owned(), contact_line),
            has_frequency: entry.contact.is_some(),
            from_airport: entry
                .contact
                .as_ref()
                .filter(|_| entry.airport.is_none())
                .and_then(|contact| contact.airport.clone()),
            distance_nm: entry.distance.as_nm(),
            origin: origin_text(
                entry
                    .contact
                    .as_ref()
                    .map_or(&entry.origin, |contact| &contact.origin),
            ),
            airport: entry.airport.as_deref().map(airport_key),
        }
    }
}

/// Ein Flug in der Liste „Flüge“.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FlightEntryView {
    /// Die Kennung im Kern.
    pub id: u64,
    /// Bezeichnung aus der Route, z.B. `EDAZ → EDDC`.
    pub title: String,
    /// Zahl der Wegpunkte.
    pub waypoints: u32,
    /// Name des Flugzeugs, wenn eines gewählt ist.
    pub aircraft: Option<String>,
    /// Die geplante Abflugzeit in Sekunden seit 1970.
    pub departure_unix_s: Option<f64>,
    /// Wann zuletzt etwas geändert wurde, in Sekunden seit 1970.
    pub modified_unix_s: Option<f64>,
    /// Ob der Flug geflogen ist.
    pub flown: bool,
    /// Flugzeit in Sekunden, wenn der Flug geflogen ist.
    pub flight_time_s: Option<f64>,
    /// Zahl der Landungen, wenn der Flug geflogen ist.
    pub landings: Option<u32>,
    /// Wann der Flug beendet wurde, in Sekunden seit 1970.
    pub ended_unix_s: Option<f64>,
    /// Ob das der offene Flug ist.
    pub current: bool,
    /// Was die Zeile anbietet (UX-020).
    pub offer: RowOfferView,
}

impl From<&FlightEntry> for FlightEntryView {
    fn from(entry: &FlightEntry) -> Self {
        Self {
            id: entry.id.0,
            title: entry.title.clone(),
            waypoints: u32::try_from(entry.waypoints).unwrap_or(u32::MAX),
            aircraft: entry.aircraft.clone(),
            departure_unix_s: entry.setup.departure.map(unix_seconds),
            modified_unix_s: entry.modified.map(unix_seconds),
            flown: entry.flown.is_some(),
            flight_time_s: entry.flown.map(|flown| flown.flight_time.as_secs_f64()),
            landings: entry.flown.map(|flown| flown.landings),
            ended_unix_s: entry.flown.and_then(|flown| flown.ended).map(unix_seconds),
            current: entry.current,
            offer: flight_row(entry).into(),
        }
    }
}

/// Der Zustand einer Zeile der Liste „Briefing“.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum BriefingStateView {
    /// Geprüft und in Ordnung.
    Ok,
    /// Geprüft; der Pilot muss etwas wissen oder tun.
    Notice,
    /// Geprüft; so geht es nicht.
    Problem,
    /// Nicht geprüft.
    NotChecked,
}

/// Wohin ein Tipp auf eine Zeile der Liste „Briefing“ führt.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum BriefingTargetView {
    /// Der Bildschirm „Daten“.
    Data,
    /// Das Vertikalprofil.
    Profile,
    /// Die Eingabe der Flughöhe.
    Altitude,
    /// Ein Luftraum auf der Karte.
    Airspace {
        /// Kürzel der Quelle.
        source: String,
        /// Kennung des Luftraums.
        record_id: String,
    },
    /// Die Eingabe des Kraftstoffs an Bord.
    Fuel,
    /// Die Beladung des Flugs (BRF-003).
    Loading,
    /// Die Auswahl des Flugzeugs.
    Aircraft,
    /// Die Eingabe der Abflugzeit.
    Departure,
    /// Die Route.
    Route,
    /// Das Wetter zu Start und Ziel.
    Weather,
    /// Die NOTAMs zum Flug (BRF-004).
    Notams,
    /// Der Flugplan zum Flug (BRF-005).
    FlightPlan,
}

/// Eine Zeile der Liste „Briefing“ (BRF-001).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct BriefingRowView {
    /// Worum es geht, z.B. `Kraftstoff`.
    pub topic: String,
    /// Der Zustand.
    pub state: BriefingStateView,
    /// Der Zustand in Worten, z.B. `nicht geprüft`.
    pub state_label: String,
    /// Der Grund in einem Satz.
    pub reason: String,
    /// Wohin ein Tipp führt.
    pub target: BriefingTargetView,
    /// Der Schritt der Planung, in den der Tipp führt, wenn die Angabe dort
    /// gemacht wird (UX-010); sonst führt er auf die Karte, in ein Blatt
    /// oder in die Einstellungen.
    pub step: Option<PlanStepKind>,
}

impl From<BriefingState> for BriefingStateView {
    fn from(state: BriefingState) -> Self {
        match state {
            BriefingState::Ok => Self::Ok,
            BriefingState::Notice => Self::Notice,
            BriefingState::Problem => Self::Problem,
            BriefingState::NotChecked => Self::NotChecked,
        }
    }
}

impl From<&BriefingRow> for BriefingRowView {
    fn from(row: &BriefingRow) -> Self {
        Self {
            topic: row.topic.to_string(),
            state: row.state.into(),
            state_label: row.state.to_string(),
            reason: row.reason.clone(),
            target: match &row.target {
                BriefingTarget::Data => BriefingTargetView::Data,
                BriefingTarget::Profile => BriefingTargetView::Profile,
                BriefingTarget::Altitude => BriefingTargetView::Altitude,
                BriefingTarget::Airspace { source, record_id } => BriefingTargetView::Airspace {
                    source: source.code().to_owned(),
                    record_id: record_id.clone(),
                },
                BriefingTarget::Fuel => BriefingTargetView::Fuel,
                BriefingTarget::Loading => BriefingTargetView::Loading,
                BriefingTarget::Aircraft => BriefingTargetView::Aircraft,
                BriefingTarget::Departure => BriefingTargetView::Departure,
                BriefingTarget::Route => BriefingTargetView::Route,
                BriefingTarget::Weather => BriefingTargetView::Weather,
                BriefingTarget::Notams => BriefingTargetView::Notams,
                BriefingTarget::FlightPlan => BriefingTargetView::FlightPlan,
            },
            step: row.target.step().map(Into::into),
        }
    }
}

/// Welche Zeile angetippt wurde (PLN-009).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum FocusInput {
    /// Ein Luftraum über Quelle und Kennung.
    Airspace {
        /// Kürzel der Quelle.
        source: String,
        /// Kennung des Luftraums.
        record_id: String,
    },
    /// Ein Wegpunkt der Route.
    Waypoint {
        /// Seine Nummer, ab 0.
        index: u32,
    },
    /// Ein Leg der Route.
    Leg {
        /// Seine Nummer, ab 0.
        index: u32,
    },
    /// Eine Zeile der Frequenzliste.
    Frequency {
        /// Ihre Nummer, ab 0.
        index: u32,
    },
}

/// Der Kartenausschnitt zu einer angetippten Zeile. Was hervorgehoben wird,
/// steht im Overlay der Karte.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FocusView {
    /// Was die Zeile meint, z.B. `CTR DRESDEN`.
    pub title: String,
    /// Südrand des Ausschnitts in Grad Breite.
    pub south: f64,
    /// Westrand in Grad Länge.
    pub west: f64,
    /// Nordrand in Grad Breite.
    pub north: f64,
    /// Ostrand in Grad Länge.
    pub east: f64,
}

impl From<MapFocus> for FocusView {
    fn from(focus: MapFocus) -> Self {
        Self {
            title: focus.title,
            south: focus.south_west.lat(),
            west: focus.south_west.lon(),
            north: focus.north_east.lat(),
            east: focus.north_east.lon(),
        }
    }
}

/// Was die App vor M7c fürs Navlog gesichert hat (ACFT-004).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LegacyPlanningInput {
    /// Wahre Eigengeschwindigkeit im Reiseflug in Knoten.
    pub true_airspeed_kt: Option<f64>,
    /// Richtung, aus der der Wind kommt, rechtweisend in Grad.
    pub wind_from_deg: Option<f64>,
    /// Windgeschwindigkeit in Knoten.
    pub wind_speed_kt: Option<f64>,
    /// Verbrauch im Reiseflug in Litern je Stunde.
    pub fuel_flow_lph: Option<f64>,
    /// Reserve in Minuten.
    pub reserve_min: f64,
    /// Geplante Reiseflughöhe in Fuß über dem Meer.
    pub altitude_ft: Option<f64>,
    /// Die gesicherte Route.
    pub route: Option<String>,
}

/// Baut den Stand der Route für die Oberfläche: die Route selbst, der offene
/// Flug und was dazu gerechnet ist. `local_offset_s` sind Sekunden östlich
/// von UTC für Uhrzeiten in Sätzen.
fn route_view(
    status: RouteStatus,
    flight: &FlightStatus,
    local_offset_s: Option<i32>,
) -> RouteView {
    let plan = status.plan.as_ref();
    let navlog = plan.and_then(|plan| plan.navlog.computed());
    let names: Vec<&str> = status.waypoints.iter().map(|w| w.name.as_str()).collect();
    let legs = plan.map_or_else(Vec::new, |plan| {
        plan.route
            .legs()
            .iter()
            .enumerate()
            .map(|(index, leg)| {
                let log = navlog.and_then(|navlog| navlog.legs.get(index));
                RouteLegView {
                    from: names.get(index).copied().unwrap_or_default().to_owned(),
                    to: names.get(index + 1).copied().unwrap_or_default().to_owned(),
                    distance_nm: leg.distance.as_nm(),
                    true_course_deg: leg.mid_course.as_degrees(),
                    magnetic_course_deg: log
                        .and_then(|log| log.magnetic_course)
                        .map(|course| course.as_degrees()),
                    wind_correction_deg: log.map(|log| log.wind_correction_deg),
                    true_heading_deg: log.map(|log| log.true_heading.as_degrees()),
                    magnetic_heading_deg: log
                        .and_then(|log| log.magnetic_heading)
                        .map(|course| course.as_degrees()),
                    ground_speed_kt: log.map(|log| log.ground_speed.as_kt()),
                    ground_speed: log.map(|log| plan.speed_unit.value(log.ground_speed)),
                    fuel_left_l: plan
                        .fuel
                        .assessed()
                        .and_then(|fuel| fuel.at_waypoints.get(index + 1))
                        .map(|at| match at {
                            FuelAtWaypoint::Left(left) => left.as_liters(),
                            FuelAtWaypoint::Short(short) => -short.as_liters(),
                        }),
                    time_s: log.map(|log| log.time.as_secs_f64()),
                    elapsed_s: log.map(|log| log.elapsed.as_secs_f64()),
                    fuel_l: log.and_then(|log| log.fuel).map(|fuel| fuel.as_liters()),
                    wind_from_deg: log
                        .and_then(|log| log.wind)
                        .map(|wind| wind.from.as_degrees()),
                    wind_speed_kt: log.and_then(|log| log.wind).map(|wind| wind.speed.as_kt()),
                    stage: count(
                        plan.stages
                            .iter()
                            .position(|stage| index < stage.last_waypoint)
                            .unwrap_or(0),
                    ),
                }
            })
            .collect()
    });
    let departure = flight.setup.departure.map(unix_seconds);
    let stages = plan.map_or_else(Vec::new, |plan| {
        plan.stages
            .iter()
            .map(|stage| {
                let after = stage.departs_after.map(|after| after.as_secs_f64());
                let time = stage
                    .navlog
                    .as_ref()
                    .map(|navlog| navlog.total_time.as_secs_f64());
                let departs = departure.zip(after).map(|(start, after)| start + after);
                RouteStageView {
                    from: names
                        .get(stage.first_waypoint)
                        .copied()
                        .unwrap_or_default()
                        .to_owned(),
                    to: names
                        .get(stage.last_waypoint)
                        .copied()
                        .unwrap_or_default()
                        .to_owned(),
                    first_waypoint: count(stage.first_waypoint),
                    last_waypoint: count(stage.last_waypoint),
                    distance_nm: plan
                        .route
                        .legs()
                        .iter()
                        .skip(stage.first_waypoint)
                        .take(stage.last_waypoint.saturating_sub(stage.first_waypoint))
                        .map(|leg| leg.distance.as_nm())
                        .sum(),
                    time_s: time,
                    departure_unix_s: departs,
                    arrival_unix_s: departs.zip(time).map(|(departs, time)| departs + time),
                    ground_time_s: stage.ground_time.as_secs_f64(),
                    trip_fuel_l: stage
                        .navlog
                        .as_ref()
                        .and_then(|navlog| navlog.trip_fuel)
                        .map(|fuel| fuel.as_liters()),
                    fuel: stage
                        .fuel
                        .as_ref()
                        .map(|fuel| (&FuelState::Assessed(fuel.clone())).into()),
                }
            })
            .collect()
    });
    let last = status.waypoints.len().saturating_sub(1);
    RouteView {
        waypoints: status
            .waypoints
            .iter()
            .enumerate()
            .map(|(index, waypoint)| {
                let mut view = RouteWaypointView::from(waypoint);
                view.can_stop = index > 0 && index < last && waypoint.kind == WaypointKind::Airport;
                view
            })
            .collect(),
        legs,
        total_distance_nm: plan.map_or(0.0, |plan| plan.route.total_distance().as_nm()),
        navlog: navlog.map(|navlog| NavlogTotalsView {
            time_s: navlog.total_time.as_secs_f64(),
            trip_fuel_l: navlog.trip_fuel.map(|fuel| fuel.as_liters()),
            reserve_fuel_l: navlog.reserve_fuel.map(|fuel| fuel.as_liters()),
            taxi_fuel_l: navlog.taxi_fuel.map(|fuel| fuel.as_liters()),
            required_fuel_l: navlog.required_fuel.map(|fuel| fuel.as_liters()),
            reserve_min: navlog.performance.reserve.as_secs_f64() / 60.0,
            vertical: plan.map_or_else(|| vertical_lines(navlog), plan_vertical_lines),
            basis: calculation_basis(navlog),
        }),
        navlog_problem: plan.and_then(|plan| match &plan.navlog {
            NavlogState::Failed(err) => Some(err.to_string()),
            NavlogState::NotRequested | NavlogState::Computed(_) => None,
        }),
        airspaces: plan.map_or_else(Vec::new, |plan| {
            plan.airspaces
                .iter()
                .enumerate()
                .map(|(index, crossing)| {
                    let mut view = RouteAirspaceView::from(crossing);
                    let planned = plan
                        .altitudes
                        .as_ref()
                        .and_then(|altitudes| altitudes.get(index));
                    view.altitude = planned.map(|planned| planned.fit.into());
                    view.altitude_text = planned.map(planned_text);
                    view
                })
                .collect()
        }),
        direct_to: status.direct_to,
        can_resume: status.can_resume,
        target: status.target.and_then(|target| u32::try_from(target).ok()),
        cruise_ft: plan.and_then(|plan| plan.cruise).map(AltitudeAmsl::as_ft),
        climb_assumption: ofd_core::climb_assumption(plan.and_then(|plan| plan.navlog.computed())),
        qnh_hpa: status.qnh.map(Qnh::as_hpa),
        terrain: plan.and_then(route_terrain),
        flight: flight.into(),
        fuel: plan.map(|plan| (&plan.fuel).into()),
        daylight: plan
            .and_then(|plan| plan.daylight.as_ref())
            .map(|daylight| DaylightView {
                arrival_unix_s: unix_seconds(daylight.arrival),
                sunset_unix_s: daylight.sunset.map(unix_seconds),
                civil_dusk_unix_s: daylight.civil_dusk.map(unix_seconds),
                in_daylight: daylight.in_daylight(),
                summary: daylight.summary(local_offset_s),
                notices: daylight.notices(local_offset_s),
            }),
        frequencies: plan.map_or_else(Vec::new, |plan| {
            plan.frequencies.iter().map(Into::into).collect()
        }),
        notices: status.notices,
        data: plan.map(|plan| data_text(&plan.data)),
        stages,
        wind_basis: plan
            .filter(|_| navlog.is_some())
            .map(|plan| plan.wind.code().to_owned()),
        wind_text: plan
            .filter(|_| navlog.is_some())
            .map(|plan| plan.wind.text()),
        duration_s: plan
            .and_then(|plan| plan.duration)
            .map(|duration| duration.as_secs_f64()),
    }
}

/// Die Schwellen der Luftraumwarnungen.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct AlertSettingsView {
    /// Sekunden vor dem Eintritt, ab denen ein Hinweis erscheint.
    pub notice_s: f64,
    /// Sekunden vor dem Eintritt, ab denen Vorsicht gilt.
    pub caution_s: f64,
    /// Sekunden vor dem Eintritt, ab denen gewarnt wird.
    pub warning_s: f64,
    /// Senkrechter Abstand zu einer Grenze in Fuß, der noch als knapp gilt.
    pub vertical_margin_ft: f64,
}

impl From<&AlertSettings> for AlertSettingsView {
    fn from(settings: &AlertSettings) -> Self {
        Self {
            notice_s: settings.notice().as_secs_f64(),
            caution_s: settings.caution().as_secs_f64(),
            warning_s: settings.warning().as_secs_f64(),
            vertical_margin_ft: settings.vertical_margin().as_ft(),
        }
    }
}

/// Entlang welcher Linie das Profil gezeichnet ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ProfileKindView {
    /// Die ganze Route.
    Route,
    /// Von der eigenen Position entlang der Route.
    RouteAhead,
    /// Von der eigenen Position entlang des Kurses über Grund.
    TrackAhead,
}

/// Eine Spalte des Geländes im Profil.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ProfileColumnView {
    /// Anfang in Seemeilen ab dem Beginn des Profils.
    pub from_nm: f64,
    /// Ende in Seemeilen.
    pub to_nm: f64,
    /// Höchstes Gelände in Fuß über dem Meer; fehlt ohne Geländedaten.
    pub terrain_ft: Option<f64>,
    /// Dasselbe mit dem Zuschlag für zu niedrige Gipfel im Höhenmodell.
    pub safe_ft: Option<f64>,
}

/// Ein Stück eines Luftraums im Profil.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ProfileBoxView {
    /// Anfang in Seemeilen ab dem Beginn des Profils.
    pub from_nm: f64,
    /// Ende in Seemeilen.
    pub to_nm: f64,
    /// Untergrenze in Fuß über dem Meer; fehlt bei „ab dem Boden“.
    pub lower_ft: Option<f64>,
    /// Obergrenze in Fuß über dem Meer; fehlt bei „unbegrenzt“.
    pub upper_ft: Option<f64>,
}

/// Ein Luftraum im Profil.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProfileAirspaceView {
    /// Bezeichnung wie in den Warnungen.
    pub title: String,
    /// Die höchste Stufe, die eine Warnung vor ihm erreichen kann.
    pub level: AlertLevelView,
    /// Grenzen wie veröffentlicht, z.B. `GND bis 2500 ft AMSL`.
    pub limits: String,
    /// Seine Flächen im Profil.
    pub boxes: Vec<ProfileBoxView>,
    /// Wie die geplante Flughöhe zu ihm liegt; nur beim Profil der ganzen
    /// Route mit geplanter Flughöhe.
    pub altitude: Option<AltitudeFitView>,
}

/// Ein Wegpunkt im Profil.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProfileWaypointView {
    /// Bezeichnung.
    pub name: String,
    /// Strecke ab dem Beginn des Profils in Seemeilen.
    pub distance_nm: f64,
}

/// Ein Punkt der Linie der tiefsten möglichen Höhe.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct ProfilePointView {
    /// Strecke ab dem Beginn des Profils in Seemeilen.
    pub distance_nm: f64,
    /// Höhe in Fuß über dem Meer.
    pub altitude_ft: f64,
}

/// Das Vertikalprofil.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ProfileView {
    /// Entlang welcher Linie.
    pub kind: ProfileKindView,
    /// Länge der Linie in Seemeilen.
    pub length_nm: f64,
    /// Das Gelände in gleich breiten Spalten; leer ohne Geländepaket.
    pub terrain: Vec<ProfileColumnView>,
    /// Die Lufträume, vor denen gewarnt werden kann.
    pub airspaces: Vec<ProfileAirspaceView>,
    /// Die Wegpunkte auf der Linie.
    pub waypoints: Vec<ProfileWaypointView>,
    /// Die eigene Höhe aus dem Satellitenempfänger in Fuß über dem Meer, bei
    /// einem Profil im Flug.
    pub own_altitude_ft: Option<f64>,
    /// Die geplante Reiseflughöhe in Fuß über dem Meer.
    pub cruise_ft: Option<f64>,
    /// Die tiefste Höhe, in der das Flugzeug entlang der Route sein kann.
    pub lowest: Vec<ProfilePointView>,
    /// Der geplante Höhenverlauf mit Steig- und Sinkflug aus dem
    /// Flugzeugprofil (ACFT-002); leer, wenn es keinen gibt.
    pub planned: Vec<ProfilePointView>,
    /// Geringster Abstand zum Gelände samt Zuschlag in Fuß: im Flug von der
    /// eigenen Höhe aus, sonst von der geplanten Flughöhe.
    pub clearance_ft: Option<f64>,
    /// Wo er liegt, in Seemeilen ab dem Beginn des Profils.
    pub clearance_at_nm: Option<f64>,
    /// Ob er unter der Mindesthöhe über Grund liegt.
    pub below_minimum: bool,
    /// Quelle und Datenstand der Geländedaten.
    pub terrain_source: Option<String>,
    /// Was zum Profil gesagt werden muss: angenommenes QNH, fehlende
    /// Geländedaten, fehlende Hindernisse.
    pub notes: Vec<String>,
    /// Höhe in Fuß, bis zu der die Anzeige sinnvoll zeichnet.
    pub top_ft: f64,
    /// Aus welchen Navigationsdaten die Lufträume stammen.
    pub data: String,
}

impl From<Profile> for ProfileView {
    fn from(profile: Profile) -> Self {
        let feet = |altitude: Option<AltitudeAmsl>| altitude.map(AltitudeAmsl::as_ft);
        let mut notes = Vec::new();
        if profile.flight_levels_at_standard {
            notes.push("QNH nicht gesetzt: Flugflächen sind mit 1013 hPa gezeichnet".to_owned());
        }
        if profile.terrain.is_empty() {
            notes.push("Kein Geländepaket geladen: Profil ohne Gelände".to_owned());
        } else {
            if profile
                .terrain
                .iter()
                .any(|column| column.terrain.is_none())
            {
                notes.push("Für einen Teil der Strecke gibt es keine Geländedaten".to_owned());
            }
            notes.push("Gelände ohne Hindernisse".to_owned());
        }
        if profile.ground_limits_incomplete {
            notes.push(
                "Lufträume mit Grenzen über Grund sind ohne Geländedaten unvollständig".to_owned(),
            );
        }
        Self {
            kind: match profile.kind {
                ProfileKind::Route => ProfileKindView::Route,
                ProfileKind::RouteAhead => ProfileKindView::RouteAhead,
                ProfileKind::TrackAhead => ProfileKindView::TrackAhead,
            },
            length_nm: profile.length.as_nm(),
            terrain: profile
                .terrain
                .iter()
                .map(|column| ProfileColumnView {
                    from_nm: column.from.as_nm(),
                    to_nm: column.to.as_nm(),
                    terrain_ft: feet(column.terrain),
                    safe_ft: feet(column.safe),
                })
                .collect(),
            airspaces: profile
                .airspaces
                .iter()
                .map(|entry| ProfileAirspaceView {
                    title: airspace_title(&entry.airspace),
                    level: entry.level.into(),
                    limits: entry.airspace.shape.vertical().to_string(),
                    boxes: entry
                        .boxes
                        .iter()
                        .map(|area| ProfileBoxView {
                            from_nm: area.from.as_nm(),
                            to_nm: area.to.as_nm(),
                            lower_ft: feet(area.lower),
                            upper_ft: feet(area.upper),
                        })
                        .collect(),
                    altitude: entry.planned.map(|planned| planned.fit.into()),
                })
                .collect(),
            waypoints: profile
                .waypoints
                .iter()
                .map(|waypoint| ProfileWaypointView {
                    name: waypoint.name.clone(),
                    distance_nm: waypoint.distance.as_nm(),
                })
                .collect(),
            own_altitude_ft: feet(profile.own_altitude),
            cruise_ft: feet(profile.cruise),
            lowest: profile
                .lowest
                .iter()
                .map(|(distance, altitude)| ProfilePointView {
                    distance_nm: distance.as_nm(),
                    altitude_ft: altitude.as_ft(),
                })
                .collect(),
            planned: profile
                .planned_altitude
                .iter()
                .map(|(distance, altitude)| ProfilePointView {
                    distance_nm: distance.as_nm(),
                    altitude_ft: altitude.as_ft(),
                })
                .collect(),
            clearance_ft: profile
                .clearance
                .map(|clearance| clearance.clearance.as_ft()),
            clearance_at_nm: profile
                .clearance
                .map(|clearance| clearance.at.distance.as_nm()),
            below_minimum: profile
                .clearance
                .is_some_and(|clearance| clearance.below_minimum),
            terrain_source: profile
                .terrain_source
                .as_ref()
                .map(|source| format!("{}, Stand {}", source.name, german_date(source.as_of))),
            notes,
            top_ft: profile.top.as_ft(),
            data: data_text(&profile.data),
        }
    }
}

/// Was beim Antippen der Route getroffen wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum RouteHitView {
    /// Ein Wegpunkt.
    Waypoint {
        /// Seine Nummer, ab 0.
        index: u32,
    },
    /// Ein Leg.
    Leg {
        /// Seine Nummer, ab 0; es führt von Wegpunkt `index` zu `index + 1`.
        index: u32,
    },
}

/// Ein Flugplatz in der Liste der nächsten Plätze.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NearbyAirportView {
    /// Seine Bezeichnung in den Daten.
    pub key: PointKeyView,
    /// ICAO-Ortskennung, wenn vorhanden.
    pub icao: Option<String>,
    /// Name wie in der Quelle.
    pub name: String,
    /// Bezeichnung der Art, z.B. `Flugplatz`.
    pub kind: String,
    /// Entfernung in Seemeilen.
    pub distance_nm: f64,
    /// Rechtweisende Peilung in Grad.
    pub bearing_true_deg: f64,
    /// Missweisende Peilung in Grad, wenn sie sich bestimmen lässt.
    pub bearing_magnetic_deg: Option<f64>,
    /// Flugzeit in Sekunden bei der aktuellen Geschwindigkeit über Grund.
    pub time_s: Option<f64>,
    /// Länge der längsten Piste in Metern, wenn die Quelle eine nennt.
    pub longest_runway_m: Option<f64>,
    /// Belag der längsten Piste.
    pub longest_runway_surface: Option<String>,
    /// Platzhöhe in Fuß über dem Meer.
    pub elevation_ft: Option<f64>,
    /// Hauptfrequenz als Text, z.B. `131.155 MHz`, wenn die Quelle eine
    /// kennzeichnet.
    pub primary_frequency: Option<String>,
}

impl From<&NearbyAirport> for NearbyAirportView {
    fn from(entry: &NearbyAirport) -> Self {
        let airport = &entry.airport;
        let longest = airport
            .runways
            .iter()
            .filter_map(|runway| Some((runway.length?.as_m(), runway.surface)))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            key: airport_key(airport),
            icao: airport.icao.clone(),
            name: airport.name.clone(),
            kind: labels::airport_kind(airport.kind).to_owned(),
            distance_nm: entry.distance.as_nm(),
            bearing_true_deg: entry.bearing.as_degrees(),
            bearing_magnetic_deg: entry.magnetic_bearing.map(|bearing| bearing.as_degrees()),
            time_s: entry.time.map(|time| time.as_secs_f64()),
            longest_runway_m: longest.map(|(length, _)| length),
            longest_runway_surface: longest.map(|(_, surface)| labels::surface(surface).to_owned()),
            elevation_ft: airport.elevation.map(AltitudeAmsl::as_ft),
            primary_frequency: airport
                .frequencies
                .iter()
                .find(|frequency| frequency.primary)
                .map(|frequency| frequency.frequency.to_string()),
        }
    }
}

/// Eine Pistenrichtung.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RunwayView {
    /// Bezeichnung, z.B. `07` oder `25L`.
    pub designator: String,
    /// Rechtweisende Richtung in Grad, wenn bekannt.
    pub heading_true_deg: Option<f64>,
    /// Länge in Metern, wenn bekannt.
    pub length_m: Option<f64>,
    /// Breite in Metern, wenn bekannt.
    pub width_m: Option<f64>,
    /// Belag in Worten.
    pub surface: String,
    /// Was zum Betriebszustand gesagt werden muss; leer, wenn die Piste in
    /// Betrieb ist.
    pub status: String,
}

/// Eine Sprechfunkfrequenz.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FrequencyView {
    /// Die Frequenz als Text, z.B. `131.155 MHz`.
    pub frequency: String,
    /// Verwendung in Worten, z.B. `Info`.
    pub kind: String,
    /// Rufname oder Bezeichnung wie in der Quelle.
    pub name: String,
    /// Ob die Quelle sie als Hauptfrequenz kennzeichnet.
    pub primary: bool,
}

/// Alles, was die Daten über einen Flugplatz sagen (APT-001).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AirportDetailView {
    /// Seine Bezeichnung in den Daten.
    pub key: PointKeyView,
    /// Name wie in der Quelle.
    pub name: String,
    /// ICAO-Ortskennung, wenn vorhanden.
    pub icao: Option<String>,
    /// Bezeichnung der Art.
    pub kind: String,
    /// Breite des Flugplatzbezugspunkts in Grad.
    pub lat: f64,
    /// Länge des Flugplatzbezugspunkts in Grad.
    pub lon: f64,
    /// Platzhöhe in Fuß über dem Meer, wenn die Quelle sie nennt.
    pub elevation_ft: Option<f64>,
    /// Platzhöhe in Metern über dem Meer.
    pub elevation_m: Option<f64>,
    /// Vorherige Genehmigung nötig (PPR).
    pub ppr: bool,
    /// Privatplatz.
    pub private_use: bool,
    /// Die Pistenrichtungen.
    pub runways: Vec<RunwayView>,
    /// Die Sprechfunkfrequenzen.
    pub frequencies: Vec<FrequencyView>,
    /// Quelle und Datenstand des Datensatzes.
    pub origin: String,
    /// Aus welchem Paket er stammt.
    pub data: String,
}

fn airport_detail(airport: &Airport, data: &DataStatus) -> AirportDetailView {
    AirportDetailView {
        key: airport_key(airport),
        name: airport.name.clone(),
        icao: airport.icao.clone(),
        kind: labels::airport_kind(airport.kind).to_owned(),
        lat: airport.position.lat(),
        lon: airport.position.lon(),
        elevation_ft: airport.elevation.map(AltitudeAmsl::as_ft),
        elevation_m: airport.elevation.map(AltitudeAmsl::as_m),
        ppr: airport.ppr,
        private_use: airport.private_use,
        runways: airport
            .runways
            .iter()
            .map(|runway| RunwayView {
                designator: runway.designator.clone(),
                heading_true_deg: runway.true_heading.map(TrueCourse::as_degrees),
                length_m: runway.length.map(Distance::as_m),
                width_m: runway.width.map(Distance::as_m),
                surface: labels::surface(runway.surface).to_owned(),
                status: labels::runway_status(runway.status).to_owned(),
            })
            .collect(),
        frequencies: airport
            .frequencies
            .iter()
            .map(|frequency| FrequencyView {
                frequency: frequency.frequency.to_string(),
                kind: labels::frequency_kind(frequency.kind).to_owned(),
                name: frequency.name.clone(),
                primary: frequency.primary,
            })
            .collect(),
        origin: origin_text(&airport.origin),
        data: data_text(data),
    }
}

/// Eine Quelle eines Pakets mit allem, was in die Credits gehört.
#[derive(Debug, Clone, uniffi::Record)]
pub struct SourceView {
    /// Name der Quelle.
    pub name: String,
    /// Datenstand, z.B. `28.11.2026`.
    pub as_of: String,
    /// Lizenz der Daten.
    pub license: String,
    /// Namensnennung im vollen Wortlaut.
    pub attribution: String,
}

/// Ein Paket auf dem Gerät.
#[derive(Debug, Clone, uniffi::Record)]
pub struct InstalledPackageView {
    /// Bezeichnung der Art, z.B. `Basiskarte`.
    pub label: String,
    /// Region, z.B. `DE`.
    pub region: String,
    /// Version, z.B. `2026-11-28.1`.
    pub version: String,
    /// Quellen des Pakets.
    pub sources: Vec<SourceView>,
    /// Alter des ältesten Datenstands in Tagen.
    pub age_days: Option<i64>,
    /// Ob das Paket als veraltet gilt.
    pub outdated: bool,
    /// Ob in dieser Sitzung jede Datei mit Prüfsumme geprüft wurde.
    pub fully_checked: bool,
}

impl From<&DataLine> for InstalledPackageView {
    fn from(line: &DataLine) -> Self {
        Self {
            label: line.kind.label().to_owned(),
            region: line.region.clone(),
            version: line.version.clone(),
            sources: line
                .sources
                .iter()
                .map(|source| SourceView {
                    name: source.name.clone(),
                    as_of: german_date(source.as_of),
                    license: source.license.clone(),
                    attribution: source.attribution.clone(),
                })
                .collect(),
            age_days: line.age_days,
            outdated: line.outdated,
            fully_checked: line.fully_checked,
        }
    }
}

/// Ob ein Paket der Ablage schon auf dem Gerät ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PackageState {
    /// Auf dem Gerät gibt es kein Paket dieser Art und Region.
    NotInstalled,
    /// Auf dem Gerät liegt eine ältere Version.
    UpdateAvailable,
    /// Auf dem Gerät liegt diese oder eine neuere Version.
    Installed,
}

/// Ein Paket, wie die Ablage es anbietet.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AvailablePackageView {
    /// Name des Pakets, z.B. `karte-de-2026-11-28.1`. Damit ruft die App die
    /// Schritte zum Laden auf.
    pub name: String,
    /// Bezeichnung der Art, z.B. `Basiskarte`.
    pub label: String,
    /// Region, z.B. `DE`.
    pub region: String,
    /// Version auf der Ablage.
    pub version: String,
    /// So viele Byte werden höchstens geladen.
    pub total_bytes: u64,
    /// Stand auf dem Gerät.
    pub state: PackageState,
    /// Version auf dem Gerät, wenn es eine gibt.
    pub installed_version: Option<String>,
}

/// Eine Datei, die die App laden und im Arbeitsordner ablegen soll.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DownloadView {
    /// Adresse.
    pub url: String,
    /// Wohin die fertig geladene Datei gehört. Erst dorthin schieben, wenn
    /// sie ganz da ist und die Größe stimmt.
    pub target_path: String,
    /// Erwartete Größe in Byte.
    pub bytes: u64,
}

/// Was beim Laden eines Pakets als Nächstes zu tun ist.
#[derive(Debug, Clone, uniffi::Record)]
pub struct InstallStepView {
    /// Dateien, die noch fehlen. Leer, wenn alles da ist.
    pub downloads: Vec<DownloadView>,
    /// Ob alles da ist und das Paket eingerichtet werden kann.
    pub ready: bool,
    /// So viele Byte des Pakets liegen schon vollständig im Arbeitsordner.
    /// Für die Fortschrittsanzeige: dazu kommt, was von der gerade
    /// laufenden Datei angekommen ist.
    pub staged_bytes: u64,
    /// Größe des ganzen Pakets auf der Ablage in Byte.
    pub total_bytes: u64,
}

/// Ein Abruf, den die App jetzt ausführen soll (WX-005).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WeatherRequestView {
    /// Was geladen wird: `metar` oder `taf`. Mit dieser Kennung meldet die
    /// App das Ergebnis.
    pub kind: String,
    /// Die Adresse.
    pub url: String,
}

/// Was die App vom Wetter jetzt laden soll und wann sie wieder fragt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WeatherPlanView {
    /// Was jetzt zu laden ist; leer, wenn nichts fällig ist.
    pub requests: Vec<WeatherRequestView>,
    /// In wie vielen Sekunden die App frühestens wieder fragen soll.
    pub next_check_s: f64,
}

/// Was aus einer Antwort der Quelle geworden ist.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WeatherLoadView {
    /// Gelesene Meldungen.
    pub reports: u32,
    /// Meldungen, die sich nicht lesen ließen.
    pub rejected: u32,
    /// Meldungen von Stationen, deren Lage die Navigationsdaten nicht
    /// kennen; sie stehen nicht auf der Karte.
    pub unplaced: u32,
}

/// Eine gelesene Angabe einer Meldung: Bezeichnung und Wert im Klartext.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ReadLineView {
    /// Was die Zeile nennt, etwa `Wind`.
    pub label: String,
    /// Der Wert.
    pub text: String,
}

fn read_lines(lines: Vec<ReadLine>) -> Vec<ReadLineView> {
    lines
        .into_iter()
        .map(|line| ReadLineView {
            label: line.label.to_owned(),
            text: line.text,
        })
        .collect()
}

/// Kennung einer Flugkategorie für die Farbe: `vfr`, `mvfr`, `ifr`, `lifr`
/// oder `unknown`.
fn category_key(category: Option<FlightCategory>) -> String {
    category.map_or("unknown", category_code).to_owned()
}

/// Datum und Uhrzeit in UTC, etwa `01.12.2026 06:50 UTC`. Wetter steht in
/// UTC da, wie in den Meldungen selbst.
fn date_time(time: UtcTime) -> String {
    format!(
        "{} {}",
        german_date(time.date()),
        ofd_core::daylight::clock_text(time, None)
    )
}

/// Ein METAR im Wortlaut und gelesen (WX-006).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct MetarDetailView {
    /// Die Station: bei der eigenen Meldung des Platzes nur die Kennung,
    /// sonst mit Name und Entfernung.
    pub station: String,
    /// Die Meldung stammt von einer anderen Station als dem Platz selbst.
    pub from_other_station: bool,
    /// Die Meldung im Wortlaut.
    pub raw: String,
    /// Kennung der Flugkategorie für die Farbe.
    pub category: String,
    /// Die Flugkategorie in Worten.
    pub category_label: String,
    /// Zeitpunkt der Beobachtung, wenn er sich bestimmen lässt.
    pub observed: Option<String>,
    /// Alter und Zustand in Worten: `15 min alt` oder
    /// `1 h 35 min alt, veraltet`.
    pub age: String,
    /// Älter als 90 Minuten oder von unbekanntem Alter.
    pub stale: bool,
    /// Die Meldung Zeile für Zeile im Klartext.
    pub lines: Vec<ReadLineView>,
}

impl From<&MetarView> for MetarDetailView {
    fn from(view: &MetarView) -> Self {
        Self {
            station: view.origin.label(),
            from_other_station: view.origin.distance.is_some(),
            raw: view.metar.raw.clone(),
            category: category_key(view.category),
            category_label: category_label(view.category).to_owned(),
            observed: view.observed.map(date_time),
            age: view.age_label(),
            stale: view.stale,
            lines: read_lines(metar_lines(&view.metar)),
        }
    }
}

/// Der Wind auf einer Pistenrichtung (WX-009).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RunwayWindView {
    /// Bezeichnung der Piste.
    pub designator: String,
    /// Ihre rechtweisende Richtung in Grad.
    pub heading_true_deg: f64,
    /// Gegen- und Seitenwind in Worten.
    pub text: String,
    /// Dasselbe in Böen, wenn die Meldung Böen nennt.
    pub gust_text: Option<String>,
    /// Der Anteil längs der Piste in Knoten; positiv ist Gegenwind.
    pub headwind_kt: f64,
    /// Der Anteil quer zur Piste in Knoten; positiv kommt von rechts.
    pub crosswind_kt: f64,
}

/// Ein Teil der Vorhersage zu einem Zeitpunkt: was vorherrscht, was sich
/// einstellt oder was zeitweise dazukommt.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ForecastPartView {
    /// Wie der Teil gilt: `vorherrschend`, `stellt sich ein`,
    /// `mit 30 % zeitweise`.
    pub title: String,
    /// Kennung der Flugkategorie für die Farbe.
    pub category: String,
    /// Die Flugkategorie in Worten.
    pub category_label: String,
    /// Wind, Sicht, Wetter und Wolken im Klartext.
    pub lines: Vec<ReadLineView>,
}

fn forecast_part(
    title: String,
    conditions: &Conditions,
    category: Option<FlightCategory>,
) -> ForecastPartView {
    ForecastPartView {
        title,
        category: category_key(category),
        category_label: category_label(category).to_owned(),
        lines: read_lines(conditions_lines(conditions)),
    }
}

/// Ein TAF im Wortlaut und mit der Vorhersage zu einem Zeitpunkt (WX-010).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TafDetailView {
    /// Die Station, wie beim METAR.
    pub station: String,
    /// Die Vorhersage im Wortlaut.
    pub raw: String,
    /// Zeitpunkt der Ausgabe.
    pub issued: Option<String>,
    /// Die Gültigkeit in Worten.
    pub valid: Option<String>,
    /// Die Gültigkeit ist abgelaufen.
    pub expired: bool,
    /// Für welchen Zeitpunkt die Vorhersage gelesen ist, etwa
    /// `Vorhersage für die geplante Ankunft (01.12.2026 11:18 UTC)`. Fehlt,
    /// wenn der Zeitpunkt außerhalb der Gültigkeit liegt.
    pub forecast_title: Option<String>,
    /// Kennung der schlechtesten Flugkategorie der Vorhersage.
    pub worst_category: String,
    /// Die schlechteste Flugkategorie in Worten.
    pub worst_category_label: String,
    /// Die Teile der Vorhersage: was vorherrscht, was sich einstellt, was
    /// zeitweise dazukommt.
    pub parts: Vec<ForecastPartView>,
}

impl From<&TafView> for TafDetailView {
    fn from(view: &TafView) -> Self {
        let forecast = view.forecast.as_ref();
        let mut parts = Vec::new();
        if let Some(forecast) = forecast {
            parts.push(forecast_part(
                "vorherrschend".to_owned(),
                &forecast.prevailing,
                forecast.prevailing_category,
            ));
            for (conditions, category) in &forecast.becoming {
                parts.push(forecast_part(
                    "stellt sich ein".to_owned(),
                    conditions,
                    *category,
                ));
            }
            for deviation in &forecast.deviations {
                parts.push(forecast_part(
                    deviation_label(deviation.kind, deviation.probability),
                    &deviation.conditions,
                    deviation.category,
                ));
            }
        }
        let worst = forecast.and_then(|forecast| forecast.worst);
        Self {
            station: view.origin.label(),
            raw: view.taf.raw.clone(),
            issued: view.issued.map(date_time),
            valid: view
                .valid
                .map(|(from, to)| format!("{} bis {}", date_time(from), date_time(to))),
            expired: view.expired,
            forecast_title: forecast.map(|forecast| {
                format!(
                    "Vorhersage für {} ({})",
                    forecast.moment.label(),
                    date_time(forecast.at)
                )
            }),
            worst_category: category_key(worst),
            worst_category_label: category_label(worst).to_owned(),
            parts,
        }
    }
}

/// Stand des Wetters für die Anzeige: Quelle und Abrufe.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct WeatherStatusView {
    /// Die Quelle der Meldungen.
    pub source: String,
    /// Ob METAR geladen sind.
    pub loaded: bool,
    /// Je Art eine Zeile: wie viele Meldungen, wann abgerufen, was beim
    /// letzten Versuch schiefging.
    pub lines: Vec<String>,
    /// Der feste Hinweis, dass die Anzeige keine Flugwetterberatung ersetzt.
    pub disclaimer: String,
}

fn fetch_line(name: &str, status: &FetchStatus) -> String {
    let mut line = match (status.fetched, status.age) {
        (Some(fetched), Some(age)) => format!(
            "{name}: {} im Bestand, Abruf {}, vor {}",
            status.reports,
            date_time(fetched),
            age_text(age)
        ),
        (Some(fetched), None) => format!(
            "{name}: {} im Bestand, Abruf {}",
            status.reports,
            date_time(fetched)
        ),
        (None, _) => format!("{name}: nicht geladen"),
    };
    if let Some(problem) = &status.problem {
        line.push_str(&format!(". Letzter Versuch gescheitert: {problem}"));
    }
    line
}

impl From<&WeatherStatus> for WeatherStatusView {
    fn from(status: &WeatherStatus) -> Self {
        Self {
            source: status.source.to_owned(),
            loaded: status.metar.reports > 0,
            lines: vec![
                fetch_line("METAR", &status.metar),
                fetch_line("TAF", &status.taf),
            ],
            disclaimer: format!("{}.", ofd_core::briefing::NO_WEATHER_BRIEFING),
        }
    }
}

/// Das Wetter zu einem Flugplatz (WX-006, WX-009, WX-010).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AirportWeatherView {
    /// Das METAR des Platzes oder der nächsten Station im Umkreis.
    pub metar: Option<MetarDetailView>,
    /// Der Wind je Pistenrichtung; leer ohne aktuelles METAR.
    pub runway_winds: Vec<RunwayWindView>,
    /// Warum es keine Komponenten gibt, wenn es ein aktuelles METAR gibt.
    pub runway_wind_note: Option<String>,
    /// Der TAF des Platzes oder der nächsten Station im Umkreis.
    pub taf: Option<TafDetailView>,
    /// Quelle und Stand der Abrufe.
    pub status: WeatherStatusView,
}

impl From<&AirportWeather> for AirportWeatherView {
    fn from(weather: &AirportWeather) -> Self {
        Self {
            metar: weather.metar.as_ref().map(Into::into),
            runway_winds: weather
                .runway_winds
                .iter()
                .map(|line| RunwayWindView {
                    designator: line.designator.clone(),
                    heading_true_deg: line.heading.as_degrees(),
                    text: runway_wind_text(line.wind),
                    gust_text: line.gust.map(runway_wind_text),
                    headwind_kt: line.wind.headwind.as_kt(),
                    crosswind_kt: line.wind.crosswind.as_kt(),
                })
                .collect(),
            runway_wind_note: weather.runway_wind_note.clone(),
            taf: weather.taf.as_ref().map(Into::into),
            status: (&weather.status).into(),
        }
    }
}

/// Der Schalter in den Einstellungen, der das Öffnen des Blatts zum
/// Zielplatz von selbst anstellt oder abstellt (UX-041).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ArrivalSettingView {
    /// Ob sich das Blatt von selbst öffnet.
    pub automatic: bool,
    /// Die Überschrift über dem Schalter.
    pub header: String,
    /// Die Beschriftung des Schalters.
    pub label: String,
    /// Der Satz darunter: wann sich das Blatt öffnet und wann nicht.
    pub note: String,
}

/// Ein Punkt der Skizze eines Flugplatzes: Meter nach Osten und nach
/// Norden von ihrer Mitte.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct SketchPointView {
    /// Meter nach Osten; nach Westen negativ.
    pub east_m: f64,
    /// Meter nach Norden; nach Süden negativ.
    pub north_m: f64,
}

impl From<SketchPoint> for SketchPointView {
    fn from(point: SketchPoint) -> Self {
        Self {
            east_m: point.east_m,
            north_m: point.north_m,
        }
    }
}

/// Wie die Skizze eine Piste zeichnet: nach ihrem Belag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum SketchSurfaceKind {
    /// Asphalt oder Beton: eine feste Fläche.
    Paved,
    /// Gras.
    Grass,
    /// Sand, Schotter, Erde oder ein anderer loser Belag.
    Loose,
    /// Wasser.
    Water,
    /// Der Belag steht nicht in den Daten.
    Unknown,
}

impl From<Surface> for SketchSurfaceKind {
    fn from(surface: Surface) -> Self {
        match surface {
            Surface::Asphalt | Surface::Concrete => Self::Paved,
            Surface::Grass => Self::Grass,
            Surface::Sand | Surface::Gravel | Surface::Earth | Surface::Other => Self::Loose,
            Surface::Water => Self::Water,
            Surface::Unknown => Self::Unknown,
        }
    }
}

/// Ein Ende einer Piste in der Skizze.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SketchEndView {
    /// Bezeichnung, z.B. `07` oder `25L`.
    pub designator: String,
    /// Die Richtung aus den Daten, rechtweisend.
    pub heading_true_deg: f64,
    /// Wo die Piste in dieser Richtung beginnt; dort steht die Bezeichnung.
    pub threshold: SketchPointView,
    /// Gegen- und Seitenwind dort, z.B. `Gegenwind 2 kt, Seitenwind 7 kt
    /// von links`; `None`, wenn die Skizze keinen Wind zeigt.
    pub wind: Option<String>,
    /// Ob dieses Ende gegen den Wind liegt: Die Oberfläche hebt es hervor.
    pub into_wind: bool,
    /// Ob Bezeichnung und Richtung in den Daten nicht zusammenpassen.
    pub doubtful: bool,
}

/// Eine Piste der Skizze.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SketchStripView {
    /// Die Bezeichnung, z.B. `07/25`.
    pub name: String,
    /// Maße und Belag in einer Zeile, z.B. `07/25 · 1510 × 23 m · Asphalt`.
    pub line: String,
    /// Das eine Ende der Piste.
    pub from: SketchPointView,
    /// Das andere Ende.
    pub to: SketchPointView,
    /// Die Breite aus den Daten in Metern.
    pub width_m: Option<f64>,
    /// Der Belag, für die Art der Zeichnung.
    pub surface: SketchSurfaceKind,
    /// Ob die Piste nach den Daten geschlossen ist.
    pub closed: bool,
    /// Ob die Länge in den Daten fehlt und die Piste in angenommener Länge
    /// gezeichnet ist.
    pub length_assumed: bool,
    /// Die Enden, ein oder zwei.
    pub ends: Vec<SketchEndView>,
}

/// Der Wind in der Skizze.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SketchWindView {
    /// In Zahlen, z.B. `Wind aus 170° mit 7 kt`.
    pub text: String,
    /// Woher der Wind weht, rechtweisend, für den Pfeil; `None` bei
    /// Windstille, umlaufendem Wind und ohne Richtung in der Meldung.
    pub from_true_deg: Option<f64>,
    /// Quelle und Alter, z.B. `METAR EDDB · 15 min alt · aviationweather.gov
    /// (NOAA/NWS)`.
    pub source: String,
    /// Der Satz, dass der Wind nicht vom Platz stammt, mit Station und
    /// Entfernung; `None`, wenn es die Meldung des Platzes ist.
    pub elsewhere: Option<String>,
}

/// Die Piste gegen den Wind.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct IntoWindView {
    /// Die Überschrift, z.B. `Piste 25 liegt gegen den Wind`.
    pub title: String,
    /// Die Anteile, z.B. `Gegenwind 10 kt, Seitenwind 1 kt von links`.
    pub components: String,
    /// Die Anteile in Böen, wenn die Meldung Böen nennt.
    pub gust: Option<String>,
}

/// Die Skizze eines Flugplatzes aus seinen Pistendaten (UX-041). Alles,
/// was sie zeigt, kommt aus dem Kern; die Oberfläche zeichnet nur. Sie ist
/// keine Anflugkarte.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AirfieldSketchView {
    /// Die Pisten; leer, wenn die Daten keine mit Richtung nennen.
    pub strips: Vec<SketchStripView>,
    /// Der größte Abstand eines Pistenendes von der Mitte in Metern; danach
    /// richtet sich der Maßstab.
    pub reach_m: f64,
    /// Was fehlt, wenn es keine Skizze gibt.
    pub missing: Option<String>,
    /// Der Wind, wenn es eine aktuelle Meldung mit Wind gibt.
    pub wind: Option<SketchWindView>,
    /// Warum die Skizze keinen Wind zeigt.
    pub wind_missing: Option<String>,
    /// Die Piste gegen den Wind.
    pub into_wind: Option<IntoWindView>,
    /// Warum keine Piste gegen den Wind genannt ist, obwohl es einen Wind
    /// gibt.
    pub into_wind_missing: Option<String>,
    /// Der Hinweis, dass Bezeichnung und Richtung einer Piste in den Daten
    /// nicht zusammenpassen.
    pub doubt: Option<String>,
    /// Weitere Hinweise zur Skizze.
    pub hints: Vec<String>,
    /// Quelle und Stand der Pistendaten.
    pub runway_source: String,
    /// Der Satz, dass die Skizze keine Anflugkarte ist. Fehlt, wo es keine
    /// Skizze gibt.
    pub caveat: Option<String>,
    /// Was stattdessen maßgeblich ist.
    pub authority: String,
}

impl From<&AirfieldSketch> for AirfieldSketchView {
    fn from(sketch: &AirfieldSketch) -> Self {
        let strip = |strip: &Strip| SketchStripView {
            name: strip.name(),
            line: strip.line(),
            from: strip.from.into(),
            to: strip.to.into(),
            width_m: strip.width.map(Distance::as_m),
            surface: strip.surface.into(),
            closed: strip.closed(),
            length_assumed: strip.length.is_none(),
            ends: strip
                .ends
                .iter()
                .map(|end| SketchEndView {
                    designator: end.designator.clone(),
                    heading_true_deg: end.heading.as_degrees(),
                    threshold: end.threshold.into(),
                    wind: end.wind.map(runway_wind_text),
                    into_wind: end.into_wind,
                    doubtful: end.doubtful,
                })
                .collect(),
        };
        Self {
            strips: sketch.strips.iter().map(strip).collect(),
            reach_m: sketch.reach_m,
            missing: sketch.missing.clone(),
            wind: sketch.wind.as_ref().map(|wind| SketchWindView {
                text: wind.text.clone(),
                from_true_deg: wind.from.map(TrueCourse::as_degrees),
                source: wind.source.clone(),
                elsewhere: wind.elsewhere.clone(),
            }),
            wind_missing: sketch.wind_missing.clone(),
            into_wind: sketch.into_wind.as_ref().map(|into| IntoWindView {
                title: into.title(),
                components: into.components(),
                gust: into.gust_components(),
            }),
            into_wind_missing: sketch.into_wind_missing.clone(),
            doubt: sketch.doubt.clone(),
            hints: sketch.hints.clone(),
            runway_source: sketch.runway_source.clone(),
            caveat: sketch.caveat.map(str::to_owned),
            authority: sketch.authority.to_owned(),
        }
    }
}

/// Ein NOTAM für die Anzeige (NTM-003): der Klartext als Lesehilfe und
/// immer der Wortlaut.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NotamItemView {
    /// Eindeutige Bezeichnung im Bestand: Stelle und Nummer.
    pub key: String,
    /// Nummer, etwa `D4126/26`.
    pub id: String,
    /// Der Q-Code in Worten, etwa `Beschränkungsgebiet: aktiviert`.
    pub title: String,
    /// Wofür es gilt: Ortskennungen und Gebiete. Leer, wenn es nichts
    /// davon nennt.
    pub place: String,
    /// Hinweise zur Einordnung, je einer pro Zeile.
    pub notes: Vec<String>,
    /// Gültigkeit und Zeitplan in einer Zeile, in UTC.
    pub valid: String,
    /// Die Höhengrenzen in Worten, wenn das NOTAM welche nennt.
    pub limits: Option<String>,
    /// Herausgebende Stelle und Abstand in einer Zeile; in der Gruppe
    /// dessen, was voraussichtlich nichts bedeutet, auch der Grund, warum
    /// es zum Flug gehört.
    pub origin: String,
    /// Das ganze NOTAM im Wortlaut.
    pub raw: String,
    /// Ob es ein Sperr- oder Beschränkungsgebiet meldet.
    pub restricted: bool,
    /// Ob die Route durch sein Gebiet führt.
    pub crosses_route: bool,
    /// Ob es für den Flug voraussichtlich nichts bedeutet.
    pub minor: bool,
    /// Breite eines Ortes, an dem die Karte das NOTAM zeigen kann.
    pub lat: Option<f64>,
    /// Länge dazu.
    pub lon: Option<f64>,
}

fn notam_item(notam: &NotamView, with_group: bool) -> NotamItemView {
    NotamItemView {
        key: notam.key.clone(),
        id: notam.id.clone(),
        title: notam.title.clone(),
        place: notam.place(),
        notes: notam.notes(),
        valid: notam.valid_line(),
        limits: notam.limits.clone(),
        origin: notam.origin_line(with_group),
        raw: notam.raw.clone(),
        restricted: notam.restricted,
        crosses_route: notam.crosses_route,
        minor: notam.minor(),
        lat: notam.anchor.map(|anchor| anchor.lat()),
        lon: notam.anchor.map(|anchor| anchor.lon()),
    }
}

/// Etwas, das die App von der Ablage der NOTAM-Pakete laden soll
/// (NTM-006).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NotamFeedRequestView {
    /// Die Adresse.
    pub url: String,
    /// Wert für den Kopf `Accept` der Anfrage.
    pub accept: String,
    /// Wohin die Antwort gehört.
    pub target_path: String,
    /// Eine größere Antwort gehört nicht auf das Gerät; sie zählt als
    /// Fehlversuch.
    pub max_bytes: u64,
}

/// Was die App von der Ablage jetzt laden soll und wann sie wieder fragt.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NotamFeedPlanView {
    /// Was jetzt zu laden ist; leer, wenn nichts fällig ist.
    pub requests: Vec<NotamFeedRequestView>,
    /// In wie vielen Sekunden die App frühestens wieder fragen soll.
    pub next_check_s: f64,
}

/// Was die App für neue Daten jetzt tun soll (APP-008).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct UpdatePlanView {
    /// Ob die App jetzt die Liste der Ablage von
    /// [`FlightDeck::catalog_url`] holen und mit
    /// [`FlightDeck::updates_catalog`] zurückgeben soll.
    pub fetch_catalog: bool,
    /// Die Pakete, die die App jetzt lädt und einrichtet, in dieser
    /// Reihenfolge, jedes mit [`FlightDeck::next_install_step`] und
    /// [`FlightDeck::install_package`]; danach
    /// [`FlightDeck::updates_loaded`].
    pub load: Vec<String>,
    /// In wie vielen Sekunden die App frühestens wieder fragen soll.
    pub next_check_s: f64,
    /// Ob mit dieser Frage ein geladener Stand in Gebrauch gekommen ist,
    /// der auf das Ende eines Flugs gewartet hat. Die App lädt dann den
    /// Kartenstil neu.
    pub data_changed: bool,
}

impl From<UpdatePlan> for UpdatePlanView {
    fn from(plan: UpdatePlan) -> Self {
        Self {
            fetch_catalog: plan.fetch_catalog,
            load: plan.load,
            next_check_s: plan.next_check.as_secs_f64(),
            data_changed: false,
        }
    }
}

/// Stand des Nachsehens nach neuen Daten, für „Einstellungen“ (APP-008).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct UpdateStatusView {
    /// Überschrift des Abschnitts.
    pub header: String,
    /// Der Stand in einem Satz.
    pub line: String,
    /// Ob der letzte Versuch scheiterte.
    pub failed: bool,
    /// Der Name des Schalters: „Nur im WLAN laden“.
    pub label: String,
    /// Ob die App nur im WLAN lädt.
    pub wifi_only: bool,
    /// Was unter dem Schalter steht.
    pub note: String,
}

/// Was aus dem Geladenen geworden ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Record)]
pub struct NotamFeedProgressView {
    /// Ob noch etwas fehlt; die App fragt dann gleich wieder.
    pub more: bool,
    /// Ob ein neues Paket eingerichtet ist und gilt.
    pub installed: bool,
}

/// Stand der NOTAMs für die Anzeige (NTM-001): Quelle, Alter des Abrufs,
/// Umfang.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct NotamStatusView {
    /// Ob NOTAMs geladen sind.
    pub loaded: bool,
    /// Ob der Abruf so alt ist, dass die NOTAMs als veraltet gelten.
    pub stale: bool,
    /// Quelle und Alter in einer Zeile, etwa `FAA NMS, Abruf vor 3 h`.
    pub label: String,
    /// Paket, Lizenz und Umfang, je eine Zeile.
    pub lines: Vec<String>,
    /// Warum das letzte Laden scheiterte, wenn es scheiterte.
    pub problem: Option<String>,
    /// Woher die NOTAMs auf das Gerät kommen und wann sie als veraltet
    /// gelten, in ganzen Sätzen.
    pub note: String,
    /// Was eine Liste von NOTAMs nicht leistet, in ganzen Sätzen.
    pub caveat: String,
}

impl From<&NotamStatus> for NotamStatusView {
    fn from(status: &NotamStatus) -> Self {
        Self {
            loaded: status.origin.is_some(),
            stale: status.stale,
            label: status.label(),
            lines: status.detail_lines(),
            problem: status.problem.clone(),
            note: status.note().to_owned(),
            caveat: NOTAM_CAVEAT.to_owned(),
        }
    }
}

/// Eine Gruppe in der Liste der NOTAMs zum Flug.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct NotamGroupView {
    /// Überschrift, etwa `Entlang der Route`.
    pub label: String,
    /// Ob die Gruppe sammelt, was voraussichtlich nichts bedeutet.
    pub minor: bool,
    /// Die NOTAMs der Gruppe.
    pub notams: Vec<NotamItemView>,
}

/// Die NOTAMs zum offenen Flug (NTM-003).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FlightNotamsView {
    /// Das geprüfte Zeitfenster in Worten.
    pub window: String,
    /// Die NOTAMs in Gruppen; leere Gruppen fehlen.
    pub groups: Vec<NotamGroupView>,
    /// Zahl der NOTAMs über alle Gruppen.
    pub count: u32,
    /// Quelle und Stand.
    pub status: NotamStatusView,
}

impl From<&FlightNotams> for FlightNotamsView {
    fn from(notams: &FlightNotams) -> Self {
        Self {
            window: notams.window_label(),
            groups: notams
                .groups()
                .into_iter()
                .map(|group| NotamGroupView {
                    label: group.label.to_owned(),
                    minor: group.minor,
                    notams: group
                        .notams
                        .into_iter()
                        .map(|notam| notam_item(notam, group.minor))
                        .collect(),
                })
                .collect(),
            count: u32::try_from(notams.notams.len()).unwrap_or(u32::MAX),
            status: (&notams.status).into(),
        }
    }
}

/// Ein Ziel im Verkehrsbild (TRF-004).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrafficTargetView {
    /// Rufzeichen oder Adresse; fehlt bei Zielen ohne Kennung und bei
    /// Zielen, die nicht verfolgt werden wollen.
    pub label: Option<String>,
    /// Art des Luftfahrzeugs in Worten, wenn bekannt.
    pub kind: Option<String>,
    /// Entfernung in Seemeilen.
    pub distance_nm: Option<f64>,
    /// Rechtweisende Peilung vom eigenen Flugzeug in Grad.
    pub bearing_true_deg: Option<f64>,
    /// Die relative Höhe als Text für die Liste: `+800 ft ↓`, geschätzt mit
    /// `≈` davor; leer, wenn sie nicht bekannt ist.
    pub height: String,
    /// Rechtweisender Kurs über Grund in Grad.
    pub track_true_deg: Option<f64>,
    /// Geschwindigkeit über Grund in Knoten.
    pub ground_speed_kt: Option<f64>,
    /// Warnstufe des Empfängers: 0 keine, 1 bis 3 steigend dringend.
    pub alarm_level: u8,
    /// Das Ziel meldet sich als am Boden.
    pub on_ground: bool,
    /// Woher es stammt: `GDL90` oder `FLARM`.
    pub source: String,
    /// Wie lange die letzte Meldung her ist, in Sekunden.
    pub age_s: f64,
}

impl From<&Target> for TrafficTargetView {
    fn from(target: &Target) -> Self {
        Self {
            label: target.label.clone(),
            kind: target.kind.map(str::to_owned),
            distance_nm: target.distance.map(Distance::as_nm),
            bearing_true_deg: target.bearing.map(TrueCourse::as_degrees),
            height: height_label(target),
            track_true_deg: target.track.map(TrueCourse::as_degrees),
            ground_speed_kt: target.ground_speed.map(Speed::as_kt),
            alarm_level: target.alarm_level,
            on_ground: target.on_ground,
            source: match target.source {
                TargetSource::Gdl90 => "GDL90",
                TargetSource::Flarm => "FLARM",
            }
            .to_owned(),
            age_s: target.age.as_secs_f64(),
        }
    }
}

/// Das Verkehrsbild: der Empfänger und die Ziele, das nächste zuerst
/// (TRF-004).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrafficView {
    /// Der Empfänger.
    pub status: TrafficStatusView,
    /// Gelesene Meldungen und Sätze seit dem Start.
    pub messages: u64,
    /// Abgelehnte Rahmen und Sätze seit dem Start.
    pub rejected: u64,
    /// Die Ziele.
    pub targets: Vec<TrafficTargetView>,
}

impl From<&TrafficPicture> for TrafficView {
    fn from(picture: &TrafficPicture) -> Self {
        Self {
            status: (&picture.status).into(),
            messages: picture.receiver.messages,
            rejected: picture.receiver.rejected,
            targets: picture.targets.iter().map(Into::into).collect(),
        }
    }
}

/// Der Abruf der Windvorhersage, den die App jetzt machen soll (WX-004).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WindsPlanView {
    /// Die Adresse; fehlt, wenn nichts fällig ist.
    pub url: Option<String>,
    /// Wann die App frühestens wieder fragen soll, in Sekunden.
    pub next_check_s: f64,
}

/// Der Stand des Höhenwinds (WX-004): Quelle, Alter, letzter Fehler.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct WindsStatusView {
    /// Ob eine Vorhersage geladen ist.
    pub loaded: bool,
    /// Quelle, Modell und Alter in einer Zeile; fehlt, solange nichts
    /// geladen ist.
    pub label: Option<String>,
    /// Die Namensnennung, die neben den Daten stehen muss.
    pub attribution: String,
    /// Der Zeitraum, für den die Vorhersage geladen ist, in Worten.
    pub span: Option<String>,
    /// Ob die Vorhersage veraltet ist.
    pub stale: bool,
    /// Was beim letzten Versuch schiefging, wenn er scheiterte.
    pub problem: Option<String>,
}

impl From<&WindsStatus> for WindsStatusView {
    fn from(status: &WindsStatus) -> Self {
        Self {
            loaded: status.columns > 0,
            label: status.age.filter(|_| status.columns > 0).map(|age| {
                format!(
                    "Höhenwind: {}, Modell {}, Abruf vor {}{}",
                    status.source,
                    status.model,
                    age_text(age),
                    if status.stale { " (veraltet)" } else { "" }
                )
            }),
            attribution: status.attribution.to_owned(),
            span: status.span.map(|(from, until)| {
                format!(
                    "Vorhersage vom {} bis {}",
                    german_moment(from),
                    german_moment(until)
                )
            }),
            stale: status.stale,
            problem: status.problem.clone(),
        }
    }
}

/// Ein Feld des Flugplans (FPL-001).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FplItemView {
    /// Nummer des Felds im ICAO-Formular, z.B. `13`.
    pub number: String,
    /// Was das Feld sagt, in Worten.
    pub label: String,
    /// Der Inhalt, wie er im Flugplan steht; fehlt, wenn er fehlt.
    pub value: Option<String>,
    /// Was diesem Feld fehlt (FPL-002): die Kennungen der Einträge in
    /// `notes` der Etappe, in deren Reihenfolge. Ein Feld ohne Inhalt nennt
    /// immer mindestens eine; in Feld 19 können es mehrere sein.
    pub missing: Vec<String>,
}

/// Eine Eingabe auf der Seite „Flugplan“ (FPL-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FplFieldKind {
    /// Personen an Bord.
    Persons,
    /// Ausweichplätze.
    Alternates,
    /// Name des verantwortlichen Piloten.
    PilotName,
    /// ICAO-Typenbezeichnung des Flugzeugs.
    TypeDesignator,
    /// Muster in Worten, zu `ZZZZ`.
    TypeName,
    /// Feld 10a: Funk und Navigation.
    Equipment,
    /// Feld 10b: Transponder.
    Surveillance,
    /// Farbe und Markierungen.
    Colour,
}

impl From<FplField> for FplFieldKind {
    fn from(field: FplField) -> Self {
        match field {
            FplField::Persons => Self::Persons,
            FplField::Alternates => Self::Alternates,
            FplField::PilotName => Self::PilotName,
            FplField::TypeDesignator => Self::TypeDesignator,
            FplField::TypeName => Self::TypeName,
            FplField::Equipment => Self::Equipment,
            FplField::Surveillance => Self::Surveillance,
            FplField::Colour => Self::Colour,
        }
    }
}

/// Eine Eingabe in der Planung, zu der eine Lücke im Flugplan führt
/// (FPL-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PlanEntryKind {
    /// Die Wegpunkte der Route.
    Route,
    /// Die Abflugzeit.
    Departure,
    /// Die Auswahl des Flugzeugs.
    Aircraft,
    /// Kraftstoff an Bord.
    FuelOnBoard,
    /// Das Navlog: Dort steht, warum es keines gibt.
    Navlog,
}

impl From<PlanEntry> for PlanEntryKind {
    fn from(entry: PlanEntry) -> Self {
        match entry {
            PlanEntry::Route => Self::Route,
            PlanEntry::Departure => Self::Departure,
            PlanEntry::Aircraft => Self::Aircraft,
            PlanEntry::FuelOnBoard => Self::FuelOnBoard,
            PlanEntry::Navlog => Self::Navlog,
        }
    }
}

/// Eine Eingabe in den Angaben eines Flugzeugs, zu der eine Lücke im
/// Flugplan führt (FPL-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum AircraftEntryKind {
    /// Das Kennzeichen.
    Registration,
    /// Die Reisegeschwindigkeit.
    CruiseSpeed,
    /// Der Verbrauch im Reiseflug.
    FuelFlow,
}

impl From<AircraftEntry> for AircraftEntryKind {
    fn from(entry: AircraftEntry) -> Self {
        match entry {
            AircraftEntry::Registration => Self::Registration,
            AircraftEntry::CruiseSpeed => Self::CruiseSpeed,
            AircraftEntry::FuelFlow => Self::FuelFlow,
        }
    }
}

/// Wo der Pilot einträgt, was dem Flugplan fehlt (FPL-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum FplTargetView {
    /// Eine Eingabe auf der Seite „Flugplan“ selbst: Die Seite rollt hin
    /// und setzt die Schreibmarke hinein.
    Field {
        /// Die Eingabe.
        field: FplFieldKind,
    },
    /// Eine Eingabe in der Planung. `flight_plan_resolve` hat die Seite
    /// geschlossen und den Schritt gewählt; die Planung zeigt die Eingabe.
    Plan {
        /// Der Schritt.
        step: PlanStepKind,
        /// Die Eingabe.
        entry: PlanEntryKind,
    },
    /// Eine Eingabe in den Angaben des Flugzeugs. `flight_plan_resolve`
    /// hat sie über die Seite gelegt.
    Aircraft {
        /// Das Flugzeug.
        aircraft: u64,
        /// Die Eingabe.
        entry: AircraftEntryKind,
    },
}

impl From<FplTarget> for FplTargetView {
    fn from(target: FplTarget) -> Self {
        match target {
            FplTarget::Field(field) => Self::Field {
                field: field.into(),
            },
            FplTarget::Plan(entry) => Self::Plan {
                step: entry.step().into(),
                entry: entry.into(),
            },
            FplTarget::Aircraft { aircraft, entry } => Self::Aircraft {
                aircraft: aircraft.0,
                entry: entry.into(),
            },
        }
    }
}

/// Eine Angabe, die dem Flugplan einer Etappe fehlt (FPL-002).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct FplGapView {
    /// Feste Kennung der Lücke, für `flight_plan_resolve`.
    pub code: String,
    /// Die Angabe, die fehlt, in wenigen Worten, z.B. `Kraftstoff an Bord`:
    /// So steht sie am Feld des Formulars.
    pub subject: String,
    /// Was fehlt und warum, in einem Satz.
    pub text: String,
    /// Wohin der Tipp führt, in Worten, z.B. `Eintragen in der Planung,
    /// Schritt „Flugzeug“`.
    pub place: String,
    /// Wo es eingetragen wird.
    pub target: FplTargetView,
}

impl From<&FplGapNote> for FplGapView {
    fn from(note: &FplGapNote) -> Self {
        Self {
            code: note.gap.code().to_owned(),
            subject: note.subject.clone(),
            text: note.text.clone(),
            place: note.target.place(),
            target: note.target.into(),
        }
    }
}

/// Der Flugplan einer Etappe (FPL-001).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StageFlightPlanView {
    /// Nummer der Etappe, ab 0.
    pub stage: u32,
    /// Wo die Etappe beginnt.
    pub from: String,
    /// Wo sie endet.
    pub to: String,
    /// Wann das Flugzeug zu dieser Etappe losrollt, in Sekunden seit 1970.
    pub off_block_unix_s: Option<f64>,
    /// Die Felder des Formulars in ihrer Reihenfolge.
    pub items: Vec<FplItemView>,
    /// Was fehlt, in Sätzen. Ist die Liste leer, gibt es die Meldung.
    /// Dieselben Sätze stehen in `notes`.
    pub gaps: Vec<String>,
    /// Was fehlt, mit dem Ort, an dem es eingetragen wird (FPL-002): ein
    /// Eintrag je Lücke, in der Reihenfolge von `gaps`.
    pub notes: Vec<FplGapView>,
    /// Die Zeilen, die oben auf der Seite sagen, was fehlt (FPL-002):
    /// Lücken mit demselben Grund und demselben Ort der Eingabe stehen in
    /// einer Zeile. `code` ist die erste Lücke der Zeile; ein Tipp führt
    /// mit ihr über `flight_plan_resolve` zur Eingabe.
    pub warnings: Vec<FplGapView>,
    /// Die Meldung zum Aufgeben; fehlt, solange etwas fehlt.
    pub message: Option<String>,
    /// Was der Pilot festgehalten hat: `not-filed`, `filed`,
    /// `acknowledged` oder `changed` (aufgegeben, aber der Flug ist seitdem
    /// geändert).
    pub filing: String,
    /// Dasselbe in Worten.
    pub filing_text: String,
}

/// Alles zum Flugplan des offenen Flugs (FPL-001). Aufgeben kann die App
/// ihn nicht; das tut der Pilot selbst.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct FlightPlanScreenView {
    /// Ein Flugplan je Etappe; leer ohne Route.
    pub stages: Vec<StageFlightPlanView>,
    /// Was der Pilot zum Flugplan wissen muss.
    pub hints: Vec<String>,
    /// Ob nach dem, was die App sieht, ein Flugplan Pflicht ist. `false`
    /// heißt nicht, dass keiner nötig ist.
    pub required: bool,
    /// Personen an Bord.
    pub persons: Option<u16>,
    /// Ausweichplätze mit ICAO-Ortskennung.
    pub alternates: Vec<String>,
    /// Bemerkungen.
    pub remarks: String,
    /// Name des gewählten Flugzeugs, wenn eines gewählt ist.
    pub aircraft_title: Option<String>,
    /// Kennung des gewählten Flugzeugs.
    pub aircraft_id: Option<u64>,
    /// Was das Flugzeug für den Flugplan nennt.
    pub aircraft: Option<FplAircraftInput>,
    /// Name des verantwortlichen Piloten.
    pub pilot_name: String,
    /// Seine Telefonnummer.
    pub pilot_phone: String,
    /// Wo in Deutschland aufgegeben wird: das AIS-Portal der DFS.
    pub portal_url: String,
}

fn flight_plan_view(plan: &FlightPlanView, flight: &FlightStatus) -> FlightPlanScreenView {
    FlightPlanScreenView {
        stages: plan
            .stages
            .iter()
            .map(|stage| StageFlightPlanView {
                stage: count(stage.stage),
                from: stage.from.clone(),
                to: stage.to.clone(),
                off_block_unix_s: stage.off_block.map(unix_seconds),
                items: stage
                    .draft
                    .items
                    .iter()
                    .map(|item| FplItemView {
                        number: item.number.to_owned(),
                        label: item.label.to_owned(),
                        value: item.value.clone(),
                        missing: item
                            .missing
                            .iter()
                            .map(|gap| gap.code().to_owned())
                            .collect(),
                    })
                    .collect(),
                gaps: stage.notes.iter().map(|note| note.text.clone()).collect(),
                notes: stage.notes.iter().map(Into::into).collect(),
                warnings: stage.warnings().iter().map(Into::into).collect(),
                message: stage.draft.message.clone(),
                filing: stage.filing.code().to_owned(),
                filing_text: stage.filing.text(),
            })
            .collect(),
        hints: plan.hints.clone(),
        required: plan.required,
        persons: plan.details.persons,
        alternates: plan.details.alternates.clone(),
        remarks: plan.details.remarks.clone(),
        aircraft_title: flight
            .aircraft
            .as_ref()
            .map(|aircraft| aircraft.profile.title()),
        aircraft_id: flight.aircraft.as_ref().map(|aircraft| aircraft.id.0),
        aircraft: plan.aircraft.as_ref().map(Into::into),
        pilot_name: plan.pilot.name.clone(),
        pilot_phone: plan.pilot.phone.clone(),
        portal_url: plan.portal_url.to_owned(),
    }
}

/// Ein Flug im Logbuch (LOG-001).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LogEntryView {
    /// Die Kennung.
    pub id: u64,
    /// Das Datum des Flugs, z.B. `03.12.2026`; leer, wenn keine Uhrzeit
    /// bekannt ist.
    pub date: String,
    /// Name des Flugzeugs mit Kennzeichen; leer ohne Flugzeug.
    pub aircraft: String,
    /// Startort; leer heißt unbekannt.
    pub from: String,
    /// Landeort; leer heißt unbekannt.
    pub to: String,
    /// Die vier Uhrzeiten in einer Zeile, in UTC.
    pub times: String,
    /// Blockzeit als `H:MM`.
    pub block_time: String,
    /// Flugzeit als `H:MM`.
    pub flight_time: String,
    /// Landungen.
    pub landings: u32,
    /// Strecke in der Luft in Seemeilen.
    pub distance_nm: f64,
    /// Name des verantwortlichen Piloten.
    pub pilot: String,
    /// Bemerkungen des Piloten.
    pub remarks: String,
    /// Ob der Flug aus der Simulation stammt. Er zählt dann in keiner
    /// Summe und steht nicht in der Tabelle.
    pub simulated: bool,
    /// Was der Pilot zu diesem Eintrag wissen muss, in Sätzen.
    pub notes: Vec<String>,
    /// Was die Zeile anbietet (UX-020).
    pub offer: RowOfferView,
}

fn clock_text(time: Option<UtcTime>) -> String {
    time.map_or_else(
        || "--:--".to_owned(),
        |time| {
            let seconds = time.seconds_of_day();
            format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
        },
    )
}

impl From<&LogEntry> for LogEntryView {
    fn from(entry: &LogEntry) -> Self {
        let mut notes = Vec::new();
        if entry.simulated {
            notes.push(
                "Simulierter Flug: Er zählt in keiner Summe und steht nicht in der Tabelle"
                    .to_owned(),
            );
        }
        if entry.takeoff_unseen {
            notes.push(
                "Das Abheben wurde nicht gesehen: Flugzeit und Strecke sind zu klein".to_owned(),
            );
        }
        if entry.edited {
            notes.push("Vom Piloten von Hand geändert".to_owned());
        }
        Self {
            id: entry.id.0,
            date: entry
                .moment()
                .map_or_else(String::new, |moment| german_date(moment.date())),
            aircraft: match (&entry.registration, entry.aircraft.is_empty()) {
                (Some(registration), false) => format!("{} ({registration})", entry.aircraft),
                (Some(registration), true) => registration.clone(),
                (None, _) => entry.aircraft.clone(),
            },
            from: entry.from.clone().unwrap_or_default(),
            to: entry.to.clone().unwrap_or_default(),
            times: format!(
                "Losrollen {} · Start {} · Landung {} · Stillstand {} UTC",
                clock_text(entry.off_block),
                clock_text(entry.takeoff),
                clock_text(entry.landing),
                clock_text(entry.on_block)
            ),
            block_time: log_time(entry.block_time),
            flight_time: log_time(entry.flight_time),
            landings: entry.landings,
            distance_nm: entry.distance.as_nm(),
            pilot: entry.pilot.clone(),
            remarks: entry.remarks.clone(),
            simulated: entry.simulated,
            notes,
            offer: log_row(entry).into(),
        }
    }
}

/// Das Logbuch (LOG-001). Die Zeiten kommen aus dem, was der Empfänger
/// geliefert hat; das persönliche Flugbuch führt der Pilot selbst.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LogbookScreenView {
    /// Die Einträge, der jüngste zuerst.
    pub entries: Vec<LogEntryView>,
    /// Zahl der Flüge ohne simulierte.
    pub flights: u32,
    /// Summe der Blockzeit als `H:MM`.
    pub block_time: String,
    /// Summe der Flugzeit als `H:MM`.
    pub flight_time: String,
    /// Summe der Landungen.
    pub landings: u32,
}

impl From<&LogbookView> for LogbookScreenView {
    fn from(logbook: &LogbookView) -> Self {
        Self {
            entries: logbook.entries.iter().map(Into::into).collect(),
            flights: count(logbook.totals.flights),
            block_time: log_time(logbook.totals.block_time),
            flight_time: log_time(logbook.totals.flight_time),
            landings: logbook.totals.landings,
        }
    }
}

/// Was der Pilot an einem Eintrag des Logbuchs ändert.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LogEditInput {
    /// Startort; leer heißt unbekannt.
    pub from: String,
    /// Landeort; leer heißt unbekannt.
    pub to: String,
    /// Landungen.
    pub landings: u32,
    /// Name des verantwortlichen Piloten.
    pub pilot: String,
    /// Bemerkungen.
    pub remarks: String,
}

fn weather_kind(kind: &str) -> Result<WeatherKind, AppError> {
    WeatherKind::from_code(kind).ok_or_else(|| failed(format!("unbekannte Art von Wetter: {kind}")))
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// Die Brücke zwischen App und Kern.
#[derive(Debug, uniffi::Object)]
pub struct FlightDeck {
    core: Mutex<Core>,
    packages_dir: PathBuf,
    staging_dir: PathBuf,
    glyphs_dir: Option<PathBuf>,
    /// Die Pakete der Ablage, wie sie zuletzt gelesen wurden.
    releases: Mutex<Vec<Release>>,
    /// Sekunden östlich von UTC, in denen Uhrzeiten in Sätzen als Ortszeit
    /// stehen; [`NO_LOCAL_OFFSET`], solange die App keine genannt hat.
    local_offset_s: AtomicI32,
}

/// Kennzeichnet, dass die App keine Ortszeit genannt hat.
const NO_LOCAL_OFFSET: i32 = i32::MIN;

impl FlightDeck {
    /// Der Arbeitsordner für das Holen der NOTAMs (NTM-006). Er liegt
    /// neben den Arbeitsordnern der Pakete und damit auf demselben
    /// Laufwerk wie die Paketablage.
    fn notam_feed_dir(&self) -> PathBuf {
        self.staging_dir.join("notam-abruf")
    }

    /// Ein vergifteter Mutex kann nur nach einem Panic entstehen; der Zustand
    /// des Kerns ist trotzdem brauchbar, also weiterarbeiten statt abbrechen.
    fn core(&self) -> MutexGuard<'_, Core> {
        self.core
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn releases(&self) -> MutexGuard<'_, Vec<Release>> {
        self.releases
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn execute(&self, command: Command) -> Result<Outcome, AppError> {
        Ok(self.core().execute(command)?)
    }

    /// Führt einen Schritt an der Route aus und liefert ihren neuen Stand.
    fn edit(&self, edit: RouteEdit) -> Result<RouteView, AppError> {
        self.route_command(Command::EditRoute(edit))
    }

    fn local_offset(&self) -> Option<i32> {
        match self.local_offset_s.load(Ordering::Relaxed) {
            NO_LOCAL_OFFSET => None,
            offset => Some(offset),
        }
    }

    /// Führt einen Command aus, der den Stand der Route liefert, und baut
    /// daraus die Ansicht samt offenem Flug.
    fn route_command(&self, command: Command) -> Result<RouteView, AppError> {
        let mut core = self.core();
        match core.execute(command)? {
            Outcome::Route(status) => Ok(route_view(
                *status,
                &core.flight_status(),
                self.local_offset(),
            )),
            other => Err(unexpected(&other)),
        }
    }

    /// Führt einen Command aus, der die Flugzeuge liefert, und nennt das
    /// angelegte oder geänderte.
    fn aircraft_command(&self, command: Command) -> Result<AircraftView, AppError> {
        match self.execute(command)? {
            Outcome::Hangar(hangar) => hangar
                .aircraft
                .iter()
                .find(|aircraft| Some(aircraft.id) == hangar.changed)
                .map(Into::into)
                .ok_or_else(|| failed("das Flugzeug steht nicht in der Liste")),
            other => Err(unexpected(&other)),
        }
    }

    /// Führt einen Command aus, der die Checklisten des offenen Flugs
    /// liefert.
    fn checklist_command(&self, command: Command) -> Result<ChecklistBoardView, AppError> {
        match self.execute(command)? {
            Outcome::Checklists(board) => Ok((&board).into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Führt einen Command aus, der den Flugplan des offenen Flugs liefert.
    fn flight_plan_command(&self, command: Command) -> Result<FlightPlanScreenView, AppError> {
        let mut core = self.core();
        match core.execute(command)? {
            Outcome::FlightPlan(plan) => Ok(flight_plan_view(&plan, &core.flight_status())),
            other => Err(unexpected(&other)),
        }
    }

    /// Führt einen Command aus, der das Logbuch liefert.
    fn logbook_command(&self, command: Command) -> Result<LogbookScreenView, AppError> {
        match self.execute(command)? {
            Outcome::Logbook(logbook) => Ok((&logbook).into()),
            other => Err(unexpected(&other)),
        }
    }

    fn release(&self, name: &str) -> Result<Release, AppError> {
        self.releases()
            .iter()
            .find(|release| release.id.name() == name)
            .cloned()
            .ok_or_else(|| failed(format!("{name} steht nicht in der Liste der Ablage")))
    }
}

fn unexpected(outcome: &Outcome) -> AppError {
    failed(format!("unerwartetes Ergebnis: {outcome:?}"))
}

/// Nummer eines Wegpunkts, wie die App sie nennt.
fn index(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

fn seconds(value: f64) -> Result<Duration, AppError> {
    Duration::try_from_secs_f64(value).map_err(|_| AppError::from(CoreError::InvalidTime))
}

#[uniffi::export]
impl FlightDeck {
    /// Startet den Kern über der Paketablage `packages_dir`. `staging_dir`
    /// ist der Arbeitsordner für Downloads auf demselben Laufwerk,
    /// `glyphs_dir` der Ordner mit den Schriften der Karte.
    #[uniffi::constructor]
    pub fn new(
        packages_dir: String,
        staging_dir: String,
        glyphs_dir: Option<String>,
    ) -> Result<Arc<Self>, AppError> {
        let packages_dir = PathBuf::from(packages_dir);
        let core = Core::start(&packages_dir)?;
        Ok(Arc::new(Self {
            core: Mutex::new(core),
            packages_dir,
            staging_dir: PathBuf::from(staging_dir),
            glyphs_dir: glyphs_dir.map(PathBuf::from),
            releases: Mutex::new(Vec::new()),
            local_offset_s: AtomicI32::new(NO_LOCAL_OFFSET),
        }))
    }

    /// Der Stand für diesen Takt. `monotonic_s` sind Sekunden auf der
    /// monotonen Uhr der App, `unix_s` Sekunden seit 1970 in UTC. Läuft die
    /// Simulation, liefert sie hier ihren nächsten Fix.
    pub fn frame(&self, monotonic_s: f64, unix_s: f64) -> Result<Frame, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let mut core = self.core();
        core.execute(Command::AdvanceSimulation {
            time: clock.monotonic,
        })?;
        let mut frame: Frame = core.display(clock).into();
        frame.weather_label = core.weather_status(clock).map_label();
        let notams = core.notam_status(clock);
        frame.notam_label = notams
            .origin
            .is_some()
            .then(|| format!("NOTAMs: {}", notams.label()));
        Ok(frame)
    }

    /// Meldet einen Fix des Empfängers.
    pub fn report_position(&self, fix: Fix) -> Result<(), AppError> {
        let fix = PositionFix {
            position: LatLon::new(fix.lat, fix.lon).map_err(failed)?,
            gnss_altitude: fix
                .gnss_altitude_m
                .map(AltitudeAmsl::from_m)
                .transpose()
                .map_err(failed)?,
            track: fix
                .track_true_deg
                .map(TrueCourse::from_degrees)
                .transpose()
                .map_err(failed)?,
            ground_speed: fix
                .ground_speed_mps
                .map(Speed::from_mps)
                .transpose()
                .map_err(failed)?,
            horizontal_accuracy: Distance::from_m(fix.horizontal_accuracy_m).map_err(failed)?,
            time: seconds(fix.monotonic_s)?,
        };
        self.execute(Command::ReportPosition(fix)).map(|_| ())
    }

    /// Meldet, dass der Empfänger keine Position liefern kann.
    pub fn report_position_unavailable(&self, monotonic_s: f64) -> Result<(), AppError> {
        let time = seconds(monotonic_s)?;
        self.execute(Command::ReportPositionUnavailable { time })
            .map(|_| ())
    }

    /// Schaltet die Simulation ein oder aus.
    pub fn set_simulation(&self, on: bool, monotonic_s: f64) -> Result<(), AppError> {
        let time = seconds(monotonic_s)?;
        self.execute(Command::SetSimulation { on, time })
            .map(|_| ())
    }

    /// Schaltet die Simulation eines ganzen Flugs ein: vom Stand über
    /// Rollen, Abheben und Landung bis zum Abstellen, entlang der geplanten
    /// Route, ohne Route als Platzrunde in Schönhagen. Ausgeschaltet wird
    /// sie mit [`FlightDeck::set_simulation`].
    pub fn simulate_flight(&self, monotonic_s: f64) -> Result<(), AppError> {
        let time = seconds(monotonic_s)?;
        self.execute(Command::SimulateFlight { time }).map(|_| ())
    }

    /// „Simulieren“ im Briefing (UX-040): schaltet die Simulation des
    /// ganzen Flugs ein und wechselt in den Bereich Flug. Bewegt sich das
    /// Flugzeug wirklich, gibt es einen Fehler und keine Simulation. Liefert
    /// `false`, wenn sie schon lief.
    pub fn start_simulation(&self, monotonic_s: f64, unix_s: f64) -> Result<bool, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        self.execute(Command::StartSimulation { clock })
            .map(|outcome| outcome == Outcome::Done)
    }

    /// „Anhalten“: Das simulierte Flugzeug bleibt stehen, wo es ist.
    /// Liefert `false`, wenn nichts anzuhalten war.
    pub fn pause_simulation(&self, monotonic_s: f64) -> Result<bool, AppError> {
        let time = seconds(monotonic_s)?;
        self.execute(Command::PauseSimulation { time })
            .map(|outcome| outcome == Outcome::Done)
    }

    /// „Fortsetzen“: Die Simulation läuft dort weiter, wo sie angehalten
    /// wurde. Liefert `false`, wenn sie nicht angehalten war.
    pub fn resume_simulation(&self, monotonic_s: f64) -> Result<bool, AppError> {
        let time = seconds(monotonic_s)?;
        self.execute(Command::ResumeSimulation { time })
            .map(|outcome| outcome == Outcome::Done)
    }

    /// „Beenden“: schaltet die Simulation aus und führt in die Planung auf
    /// das Briefing. Der simulierte Flug steht, wenn er abgehoben ist, als
    /// simuliert im Logbuch; die App legt Flüge und Logbuch danach ab.
    /// Liefert `false`, wenn keine Simulation lief.
    pub fn end_simulation(&self, monotonic_s: f64, unix_s: f64) -> Result<bool, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        self.execute(Command::EndSimulation { clock })
            .map(|outcome| outcome == Outcome::Done)
    }

    /// Wechselt den Bereich der App. Aus dem Bereich Flug heraus braucht
    /// es `confirmed`, solange sich das Flugzeug bewegt; ohne liefert der
    /// Aufruf dann `false`, und nichts ändert sich. Der Wechsel nach „Nach
    /// dem Flug“ beendet den laufenden Flug.
    pub fn set_phase(
        &self,
        phase: PhaseKind,
        confirmed: bool,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<bool, AppError> {
        let command = Command::SetPhase {
            phase: phase.into(),
            confirmed,
            clock: Clock::from_seconds(monotonic_s, unix_s)?,
        };
        match self.execute(command)? {
            Outcome::Phase(PhaseChange::Set(_)) => Ok(true),
            Outcome::Phase(PhaseChange::ConfirmationNeeded { .. }) => Ok(false),
            other => Err(unexpected(&other)),
        }
    }

    /// Bereich und Flug als Text, den die App ablegt und nach einem Neustart
    /// mit [`FlightDeck::restore_session`] wieder übergibt. Fehlt, solange
    /// die Simulation läuft.
    pub fn session_snapshot(
        &self,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<Option<String>, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        Ok(self.core().session_snapshot(clock))
    }

    /// Stellt Bereich und Flug nach einem Neustart der App wieder her.
    pub fn restore_session(
        &self,
        snapshot: String,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<(), AppError> {
        let command = Command::RestoreSession {
            snapshot,
            clock: Clock::from_seconds(monotonic_s, unix_s)?,
        };
        self.execute(command).map(|_| ())
    }

    /// Richtet die Karte nach dem Kurs (`true`) oder nach Norden aus.
    pub fn set_track_up(&self, track_up: bool) -> Result<(), AppError> {
        let orientation = if track_up {
            Orientation::TrackUp
        } else {
            Orientation::NorthUp
        };
        self.execute(Command::SetOrientation(orientation))
            .map(|_| ())
    }

    /// Legt fest, ob die Karte der eigenen Position folgt.
    pub fn set_follow(&self, follow: bool) -> Result<(), AppError> {
        self.execute(Command::SetFollow(follow)).map(|_| ())
    }

    /// Wählt das Farbschema für die Nacht (`true`) oder den Tag.
    pub fn set_night(&self, night: bool) -> Result<(), AppError> {
        let theme = if night { Theme::Night } else { Theme::Day };
        self.execute(Command::SetTheme(theme.into())).map(|_| ())
    }

    /// „Was ist hier“ für einen Ort. `radius_m` ist der Umkreis, in dem ein
    /// Flugplatz noch als angetippt gilt.
    pub fn inspect(
        &self,
        lat: f64,
        lon: f64,
        radius_m: f64,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<InspectionView, AppError> {
        let command = Command::InspectMap(InspectMap {
            position: LatLon::new(lat, lon).map_err(failed)?,
            radius: Distance::from_m(radius_m).map_err(failed)?,
            clock: Clock::from_seconds(monotonic_s, unix_s)?,
        });
        match self.execute(command)? {
            Outcome::Inspected(inspection) => Ok((*inspection).into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Schließt die Auskunft und nimmt die Marke von der Karte.
    pub fn clear_inspection(&self) -> Result<(), AppError> {
        self.execute(Command::ClearInspection).map(|_| ())
    }

    /// Nennt die Ortszeit der App: Sekunden östlich von UTC. Uhrzeiten in
    /// Sätzen stehen danach als Ortszeit mit der Weltzeit dahinter.
    pub fn set_local_offset(&self, seconds_east: i32) {
        self.local_offset_s.store(seconds_east, Ordering::Relaxed);
    }

    // --- Flugzeuge (ACFT-001) ---

    /// Die angelegten Flugzeuge in der Reihenfolge, in der sie angelegt
    /// wurden.
    pub fn aircraft(&self) -> Result<Vec<AircraftView>, AppError> {
        match self.execute(Command::ListAircraft)? {
            Outcome::Hangar(hangar) => Ok(hangar
                .aircraft
                .iter()
                .map(|aircraft| {
                    let mut view = AircraftView::from(aircraft);
                    view.offer =
                        aircraft_row(aircraft, hangar.selected == Some(aircraft.id)).into();
                    view
                })
                .collect()),
            other => Err(unexpected(&other)),
        }
    }

    /// Legt ein Flugzeug an. Unbrauchbare Werte werden mit Grund abgelehnt.
    pub fn aircraft_create(
        &self,
        input: AircraftInput,
        unix_s: f64,
    ) -> Result<AircraftView, AppError> {
        self.aircraft_command(Command::CreateAircraft {
            profile: input.try_into()?,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Ändert die Angaben eines Flugzeugs. Benutzt der offene Flug es,
    /// rechnet der Kern Navlog und Kraftstoff neu; die App holt die Route
    /// danach mit [`FlightDeck::route`].
    pub fn aircraft_update(
        &self,
        id: u64,
        input: AircraftInput,
        unix_s: f64,
    ) -> Result<AircraftView, AppError> {
        self.aircraft_command(Command::UpdateAircraft {
            id: AircraftId(id),
            profile: input.try_into()?,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Legt eine Kopie eines Flugzeugs an.
    pub fn aircraft_duplicate(&self, id: u64, unix_s: f64) -> Result<AircraftView, AppError> {
        self.aircraft_command(Command::DuplicateAircraft {
            id: AircraftId(id),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Entfernt ein Flugzeug. Flüge, die es benutzt haben, haben danach
    /// keines.
    pub fn aircraft_delete(&self, id: u64) -> Result<(), AppError> {
        self.execute(Command::DeleteAircraft { id: AircraftId(id) })?;
        Ok(())
    }

    // --- Checklisten am Flugzeug (CHK-001) ---

    /// Legt eine Checkliste für ein Flugzeug an. `text` nennt die Punkte,
    /// einen je Zeile; was hinter Punkten, einem Doppelpunkt oder einem
    /// Gedankenstrich steht, ist das, was herauskommen soll.
    pub fn checklist_create(
        &self,
        aircraft: u64,
        name: String,
        kind: ChecklistKindView,
        text: String,
        unix_s: f64,
    ) -> Result<AircraftView, AppError> {
        self.aircraft_command(Command::CreateChecklist {
            aircraft: AircraftId(aircraft),
            checklist: Checklist::from_text(&name, kind.into(), &text).map_err(failed)?,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Ändert Name, Art und Punkte einer Checkliste. Ändern sich die
    /// Punkte, gelten ihre Haken in keinem Flug mehr.
    pub fn checklist_update(
        &self,
        id: u64,
        name: String,
        kind: ChecklistKindView,
        text: String,
        unix_s: f64,
    ) -> Result<AircraftView, AppError> {
        self.aircraft_command(Command::UpdateChecklist {
            id: ChecklistId(id),
            checklist: Checklist::from_text(&name, kind.into(), &text).map_err(failed)?,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Löscht eine Checkliste.
    pub fn checklist_delete(&self, id: u64, unix_s: f64) -> Result<AircraftView, AppError> {
        self.aircraft_command(Command::DeleteChecklist {
            id: ChecklistId(id),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Verschiebt eine Checkliste an die Stelle `to`, ab 0.
    pub fn checklist_move(&self, id: u64, to: u32, unix_s: f64) -> Result<AircraftView, AppError> {
        self.aircraft_command(Command::MoveChecklist {
            id: ChecklistId(id),
            to: index(to),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    // --- Checklisten im Flug (CHK-002) ---

    /// Die Checklisten des offenen Flugs mit ihrem Stand.
    pub fn checklists(&self) -> Result<ChecklistBoardView, AppError> {
        self.checklist_command(Command::DescribeChecklists)
    }

    /// Hakt einen Punkt ab oder nimmt den Haken zurück.
    pub fn checklist_check(
        &self,
        id: u64,
        item: u32,
        checked: bool,
        unix_s: f64,
    ) -> Result<ChecklistBoardView, AppError> {
        self.checklist_command(Command::CheckItem {
            checklist: ChecklistId(id),
            item: index(item),
            checked,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Bestätigt den nächsten offenen Punkt einer Checkliste.
    pub fn checklist_check_next(
        &self,
        id: u64,
        unix_s: f64,
    ) -> Result<ChecklistBoardView, AppError> {
        self.checklist_command(Command::CheckNextItem {
            checklist: ChecklistId(id),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Nimmt alle Haken einer Checkliste zurück, ohne `id` die aller
    /// Checklisten des Flugs.
    pub fn checklist_reset(
        &self,
        id: Option<u64>,
        unix_s: f64,
    ) -> Result<ChecklistBoardView, AppError> {
        self.checklist_command(Command::ResetChecklist {
            checklist: id.map(ChecklistId),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    // --- Masse und Schwerpunkt (WB-002, WB-003) ---

    /// Masse und Schwerpunkt des offenen Flugs.
    pub fn loading(&self) -> LoadingView {
        loading_view(&self.core().flight_status())
    }

    /// Sagt, wie viel im offenen Flug an einer Station liegt, in der
    /// Masseneinheit des Beladeblatts; ohne `mass` wird die Angabe
    /// zurückgenommen.
    pub fn loading_set(
        &self,
        station: u32,
        mass: Option<f64>,
        unix_s: f64,
    ) -> Result<LoadingView, AppError> {
        let mut core = self.core();
        let unit = core
            .flight_status()
            .aircraft
            .and_then(|aircraft| aircraft.profile.load_sheet.map(|sheet| sheet.mass_unit))
            .unwrap_or(MassUnit::Kilograms);
        let mass = mass
            .map(|value| unit.mass(value))
            .transpose()
            .map_err(failed)?;
        core.execute(Command::SetStationLoad {
            station,
            mass,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })?;
        Ok(loading_view(&core.flight_status()))
    }

    // --- Der offene Flug (ACFT-003, PLN-006, FUEL-001) ---

    /// Wählt das Flugzeug des offenen Flugs oder nimmt es zurück. Navlog und
    /// Kraftstoff stehen sofort neu da.
    pub fn flight_set_aircraft(&self, id: Option<u64>, unix_s: f64) -> Result<RouteView, AppError> {
        self.route_command(Command::SetFlightAircraft {
            aircraft: id.map(AircraftId),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Setzt die geplante Abflugzeit in Sekunden seit 1970 oder nimmt sie
    /// zurück.
    pub fn flight_set_departure(
        &self,
        departure_unix_s: Option<f64>,
        unix_s: f64,
    ) -> Result<RouteView, AppError> {
        let time = departure_unix_s
            .map(|unix| utc_from_unix(unix.floor()))
            .transpose()?;
        self.route_command(Command::SetDeparture {
            time,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Sagt, wie viele Liter Kraftstoff beim Start an Bord sind, oder nimmt
    /// die Angabe zurück. Mehr, als der Tank des Flugzeugs fasst, wird
    /// abgelehnt.
    pub fn flight_set_fuel(&self, liters: Option<f64>, unix_s: f64) -> Result<RouteView, AppError> {
        let fuel = liters
            .map(FuelVolume::from_liters)
            .transpose()
            .map_err(failed)?;
        self.route_command(Command::SetFuelOnBoard {
            fuel,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Setzt die Reserve des offenen Flugs in Minuten oder nimmt sie zurück;
    /// dann gilt die Vorgabe des Flugzeugs.
    pub fn flight_set_reserve(
        &self,
        minutes: Option<f64>,
        unix_s: f64,
    ) -> Result<RouteView, AppError> {
        let reserve = minutes.map(|minutes| seconds(minutes * 60.0)).transpose()?;
        self.route_command(Command::SetFlightReserve {
            reserve,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// „Voll getankt“ (FUEL-004): Der ausfliegbare Tankinhalt des
    /// gewählten Flugzeugs wird zur Angabe für den Kraftstoff an Bord.
    pub fn flight_fill_tank(&self, unix_s: f64) -> Result<RouteView, AppError> {
        self.route_command(Command::FillTank {
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Setzt den Wind des offenen Flugs: Richtung, aus der er kommt
    /// (rechtweisend in Grad), und Geschwindigkeit in Knoten. Wind gibt es
    /// nur mit beidem; sonst gilt Windstille.
    pub fn flight_set_wind(
        &self,
        from_deg: Option<f64>,
        speed_kt: Option<f64>,
        unix_s: f64,
    ) -> Result<RouteView, AppError> {
        let wind = match (from_deg, speed_kt) {
            (Some(from), Some(speed)) => Some(Wind {
                from: TrueCourse::from_degrees(from).map_err(failed)?,
                speed: Speed::from_kt(speed).map_err(failed)?,
            }),
            _ => None,
        };
        self.route_command(Command::SetWind {
            wind,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    // --- Flüge (PLN-006) ---

    /// Die Flüge, der zuletzt geänderte zuerst.
    pub fn flights(&self) -> Result<Vec<FlightEntryView>, AppError> {
        match self.execute(Command::ListFlights)? {
            Outcome::Flights(list) => Ok(list.flights.iter().map(Into::into).collect()),
            other => Err(unexpected(&other)),
        }
    }

    /// Legt einen neuen, leeren Flug an und öffnet ihn. Er nimmt das zuletzt
    /// gewählte Flugzeug.
    pub fn flight_new(&self, unix_s: f64) -> Result<RouteView, AppError> {
        self.route_command(Command::NewFlight {
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Öffnet einen Flug aus der Liste.
    pub fn flight_open(&self, id: u64, unix_s: f64) -> Result<RouteView, AppError> {
        self.route_command(Command::OpenFlight {
            id: FlightId(id),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// „Noch einmal fliegen“: legt eine Kopie an und öffnet sie.
    pub fn flight_duplicate(&self, id: u64, unix_s: f64) -> Result<RouteView, AppError> {
        self.route_command(Command::DuplicateFlight {
            id: FlightId(id),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// „Rückflug“: legt eine Kopie mit umgekehrter Route an und öffnet sie.
    pub fn flight_return(&self, id: u64, unix_s: f64) -> Result<RouteView, AppError> {
        self.route_command(Command::ReturnFlight {
            id: FlightId(id),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Löscht einen Flug.
    pub fn flight_delete(&self, id: u64, unix_s: f64) -> Result<RouteView, AppError> {
        self.route_command(Command::DeleteFlight {
            id: FlightId(id),
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Flugzeuge und Flüge als Text, den die App ablegt und nach einem
    /// Neustart mit [`FlightDeck::flights_restore`] wieder übergibt.
    pub fn flights_snapshot(&self) -> Option<String> {
        self.core().flights_snapshot()
    }

    /// Stellt Flugzeuge und Flüge nach einem Neustart wieder her.
    pub fn flights_restore(&self, snapshot: String, unix_s: f64) -> Result<RouteView, AppError> {
        self.route_command(Command::RestoreFlights {
            snapshot,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Übernimmt, was die App vor M7c fürs Navlog gesichert hat (ACFT-004):
    /// Daraus wird ein Flugzeug und der erste Flug. Liefert `false`, wenn
    /// schon etwas angelegt ist; dann ändert sich nichts.
    pub fn adopt_legacy_planning(
        &self,
        input: LegacyPlanningInput,
        unix_s: f64,
    ) -> Result<bool, AppError> {
        let wind = match (input.wind_from_deg, input.wind_speed_kt) {
            (Some(from), Some(speed)) => Some(Wind {
                from: TrueCourse::from_degrees(from).map_err(failed)?,
                speed: Speed::from_kt(speed).map_err(failed)?,
            }),
            _ => None,
        };
        let legacy = LegacyPlanning {
            true_airspeed: input
                .true_airspeed_kt
                .map(Speed::from_kt)
                .transpose()
                .map_err(failed)?,
            fuel_flow: input
                .fuel_flow_lph
                .map(FuelFlow::from_liters_per_hour)
                .transpose()
                .map_err(failed)?,
            reserve: seconds(input.reserve_min * 60.0)?,
            wind,
            altitude: input
                .altitude_ft
                .map(AltitudeAmsl::from_ft)
                .transpose()
                .map_err(failed)?,
            route: input.route,
        };
        let command = Command::AdoptLegacyPlanning {
            legacy,
            clock: Clock::from_seconds(0.0, unix_s)?,
        };
        Ok(!matches!(self.execute(command)?, Outcome::Ignored))
    }

    // --- Briefing (BRF-001) und Zeile zeigt Ort (PLN-009) ---

    /// Die Liste „Briefing“ für den offenen Flug. Ein Gesamturteil
    /// hat sie nicht.
    pub fn briefing(&self, unix_s: f64) -> Result<Vec<BriefingRowView>, AppError> {
        let command = Command::DescribeBriefing {
            clock: Clock::from_seconds(0.0, unix_s)?,
            local_offset_s: self.local_offset(),
        };
        match self.execute(command)? {
            Outcome::Briefing(briefing) => Ok(briefing.rows.iter().map(Into::into).collect()),
            other => Err(unexpected(&other)),
        }
    }

    /// Die Seite Planung für den offenen Flug (UX-010, UX-011): der Flug
    /// als Überschrift, das Ergebnis in einem Feld und die vier Schritte
    /// mit ihrem Stand.
    pub fn plan_page(&self, unix_s: f64) -> Result<PlanPageView, AppError> {
        let command = Command::DescribePlanPage {
            clock: Clock::from_seconds(0.0, unix_s)?,
            local_offset_s: self.local_offset(),
        };
        match self.execute(command)? {
            Outcome::PlanPage(page) => Ok(page.as_ref().into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Wechselt in der Planung zwischen der Seite und der Karte (UX-010).
    /// Der Schritt bleibt.
    pub fn set_plan_view(&self, view: PlanViewKind) -> Result<(), AppError> {
        self.execute(Command::SetPlanView(view.into())).map(|_| ())
    }

    /// Öffnet eine Seite über dem Bereich (UX-021). Welche Seiten danach
    /// offen sind, steht im nächsten [`Frame`].
    pub fn open_page(&self, page: PageRef) -> Result<(), AppError> {
        self.execute(Command::OpenPage(page.into())).map(|_| ())
    }

    /// „Zurück“: schließt die sichtbare Seite (UX-021).
    pub fn page_back(&self) -> Result<(), AppError> {
        self.execute(Command::PageBack).map(|_| ())
    }

    /// Schließt alle Seiten: Der Bereich ist zu sehen (UX-021).
    pub fn close_pages(&self) -> Result<(), AppError> {
        self.execute(Command::ClosePages).map(|_| ())
    }

    /// Öffnet ein Blatt über der Karte (UX-030). Welches danach zu sehen
    /// ist und in welcher Höhe, steht im nächsten [`Frame`].
    pub fn open_sheet(&self, sheet: SheetRef) -> Result<(), AppError> {
        self.execute(Command::OpenSheet(sheet.try_into()?))
            .map(|_| ())
    }

    /// „Zurück“ im Kopf eines Blatts: schließt das sichtbare, das darunter
    /// steht wieder da (UX-030).
    pub fn sheet_back(&self) -> Result<(), AppError> {
        self.execute(Command::SheetBack).map(|_| ())
    }

    /// „Schließen“: schließt alle Blätter (UX-030).
    pub fn close_sheets(&self) -> Result<(), AppError> {
        self.execute(Command::CloseSheets).map(|_| ())
    }

    /// Stellt die Höhe des sichtbaren Blatts (UX-030).
    pub fn set_sheet_height(&self, height: SheetHeightKind) -> Result<(), AppError> {
        self.execute(Command::SetSheetHeight(height.into()))
            .map(|_| ())
    }

    /// Wechselt in der Nachbereitung zwischen der Seite und der Karte
    /// (UX-021).
    pub fn set_debrief_view(&self, view: PlanViewKind) -> Result<(), AppError> {
        self.execute(Command::SetDebriefView(view.into()))
            .map(|_| ())
    }

    /// Die Seite Nachbereitung (UX-021): die Zahlen des letzten Flugs, die
    /// Uhrzeiten, der Eintrag im Logbuch und was daran offen ist.
    pub fn debrief_page(&self) -> Result<DebriefPageView, AppError> {
        match self.execute(Command::DescribeDebrief {
            local_offset_s: self.local_offset(),
        })? {
            Outcome::DebriefPage(page) => Ok(page.as_ref().into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Öffnet einen Schritt der Planung und zeigt die Seite (UX-010).
    pub fn set_plan_step(&self, step: PlanStepKind) -> Result<(), AppError> {
        self.execute(Command::SetPlanStep(step.into())).map(|_| ())
    }

    /// Klappt das Höhenprofil der Seite Planung aus oder ein (UX-010). Die
    /// Wahl steht im Stand von [`FlightDeck::layers_snapshot`] und
    /// übersteht so einen Neustart.
    pub fn set_plan_profile(&self, open: bool) -> Result<(), AppError> {
        self.execute(Command::SetPlanProfile { open }).map(|_| ())
    }

    /// Zeigt den Ort einer Zeile auf der Karte: liefert den Kartenausschnitt
    /// und hebt den Luftraum, Wegpunkt, das Leg oder den Flugplatz im
    /// Overlay hervor.
    pub fn focus(&self, target: FocusInput) -> Result<FocusView, AppError> {
        let target = match target {
            FocusInput::Airspace { source, record_id } => FocusTarget::Airspace {
                source: Source::from_code(&source)
                    .ok_or_else(|| failed(format!("unbekannte Quelle „{source}“")))?,
                record_id,
            },
            FocusInput::Waypoint { index: at } => FocusTarget::Waypoint(index(at)),
            FocusInput::Leg { index: at } => FocusTarget::Leg(index(at)),
            FocusInput::Frequency { index: at } => FocusTarget::Frequency(index(at)),
        };
        match self.execute(Command::FocusMap(target))? {
            Outcome::Focus(focus) => Ok((*focus).into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Nimmt die Hervorhebung von der Karte.
    pub fn clear_focus(&self) -> Result<(), AppError> {
        self.execute(Command::ClearFocus)?;
        Ok(())
    }

    /// Legt die geplante Reiseflughöhe in Fuß über dem Meer fest oder nimmt
    /// sie zurück, und liefert die neu beurteilte Route.
    pub fn set_planned_altitude(&self, altitude_ft: Option<f64>) -> Result<RouteView, AppError> {
        let altitude = altitude_ft
            .map(AltitudeAmsl::from_ft)
            .transpose()
            .map_err(failed)?;
        self.route_command(Command::SetPlannedAltitude(altitude))
    }

    /// Setzt das QNH in Hektopascal oder nimmt es zurück, und liefert die neu
    /// beurteilte Route. Es gilt beim Planen und in den Warnungen.
    pub fn set_qnh(&self, qnh_hpa: Option<f64>) -> Result<RouteView, AppError> {
        let qnh = qnh_hpa.map(Qnh::from_hpa).transpose().map_err(failed)?;
        self.route_command(Command::SetQnh(qnh))
    }

    /// Die Schwellen der Luftraumwarnungen.
    pub fn alert_settings(&self) -> AlertSettingsView {
        self.core().alert_settings().into()
    }

    /// Setzt die Schwellen der Luftraumwarnungen. Abgelehnt werden
    /// ungeordnete Schwellen und Werte außerhalb des zulässigen Bereichs.
    pub fn set_alert_settings(&self, settings: AlertSettingsView) -> Result<(), AppError> {
        let settings = AlertSettings::new(
            seconds(settings.notice_s)?,
            seconds(settings.caution_s)?,
            seconds(settings.warning_s)?,
            Distance::from_ft(settings.vertical_margin_ft).map_err(failed)?,
        )
        .map_err(failed)?;
        self.execute(Command::SetAlertSettings(settings))
            .map(|_| ())
    }

    /// Bestätigt die Warnung vor dem Luftraum mit dieser Kennung. Liefert,
    /// ob dadurch eine Warnung bestätigt wurde.
    pub fn acknowledge_alert(&self, source: String, record_id: String) -> Result<bool, AppError> {
        let source = Source::from_code(&source)
            .ok_or_else(|| failed(format!("unbekannte Quelle „{source}“")))?;
        let command = Command::AcknowledgeAlerts {
            airspace: Some((source, record_id)),
        };
        match self.execute(command)? {
            Outcome::Acknowledged(count) => Ok(count > 0),
            other => Err(unexpected(&other)),
        }
    }

    /// Bestätigt alle Warnungen, die gerade gezeigt werden, und liefert ihre
    /// Zahl.
    pub fn acknowledge_all_alerts(&self) -> Result<u32, AppError> {
        match self.execute(Command::AcknowledgeAlerts { airspace: None })? {
            Outcome::Acknowledged(count) => Ok(u32::try_from(count).unwrap_or(u32::MAX)),
            other => Err(unexpected(&other)),
        }
    }

    /// Das Vertikalprofil: am Boden entlang der ganzen Route, im Flug von der
    /// eigenen Position voraus. `columns` ist die Zahl der Spalten für das
    /// Gelände, `reach_nm` die Strecke, die das Profil im Flug zeigt.
    pub fn profile(
        &self,
        monotonic_s: f64,
        unix_s: f64,
        columns: u32,
        reach_nm: f64,
        whole_route: bool,
    ) -> Result<ProfileView, AppError> {
        let request = ProfileRequest {
            clock: Clock::from_seconds(monotonic_s, unix_s)?,
            columns: usize::try_from(columns).unwrap_or(usize::MAX),
            reach: Distance::from_nm(reach_nm).map_err(failed)?,
            whole_route,
        };
        match self.execute(Command::DescribeProfile(request))? {
            Outcome::Profile(profile) => Ok((*profile).into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Der Stand der Route.
    pub fn route(&self) -> Result<RouteView, AppError> {
        self.route_command(Command::DescribeRoute)
    }

    /// Hängt einen Wegpunkt an die Route an.
    pub fn route_append(&self, waypoint: WaypointInput) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::Append(waypoint.try_into()?))
    }

    /// Fügt einen Wegpunkt vor dem Wegpunkt `at` ein.
    pub fn route_insert(&self, at: u32, waypoint: WaypointInput) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::Insert {
            index: index(at),
            waypoint: waypoint.try_into()?,
        })
    }

    /// Fügt im Flug einen Wegpunkt voraus ein (UX-031): in das Leg ab dem
    /// nächsten Wegpunkt, in dem der Umweg am kleinsten ist.
    pub fn route_insert_ahead(
        &self,
        waypoint: WaypointInput,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::InsertAhead {
            waypoint: waypoint.try_into()?,
            clock: Clock::from_seconds(monotonic_s, unix_s)?,
        })
    }

    /// „Rückgängig“ (UX-031): nimmt die letzte Änderung der Route im Flug
    /// zurück.
    pub fn route_undo(&self) -> Result<RouteView, AppError> {
        self.route_command(Command::UndoRouteChange)
    }

    /// Ersetzt den Wegpunkt `at`.
    pub fn route_replace(&self, at: u32, waypoint: WaypointInput) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::Replace {
            index: index(at),
            waypoint: waypoint.try_into()?,
        })
    }

    /// Entfernt den Wegpunkt `at`.
    pub fn route_remove(&self, at: u32) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::Remove { index: index(at) })
    }

    /// Verschiebt den Wegpunkt `from` an die Stelle `to`.
    pub fn route_move(&self, from: u32, to: u32) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::Move {
            from: index(from),
            to: index(to),
        })
    }

    /// Kehrt die Route um.
    pub fn route_reverse(&self) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::Reverse)
    }

    /// Verwirft die Route.
    pub fn route_clear(&self) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::Clear)
    }

    /// Direct-To: von der eigenen Position geradewegs zu `target`.
    pub fn direct_to(
        &self,
        target: WaypointInput,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::DirectTo {
            target: target.try_into()?,
            clock: Clock::from_seconds(monotonic_s, unix_s)?,
        })
    }

    /// Beendet ein Direct-To und kehrt zur geplanten Route zurück.
    pub fn route_resume(&self) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::Resume)
    }

    /// Macht den Wegpunkt `at` zum nächsten im Flug.
    pub fn route_set_target(&self, at: u32) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::SetTarget { index: index(at) })
    }

    /// Plant am Wegpunkt `at` eine Zwischenlandung (FLT-006) oder nimmt sie
    /// zurück. Das geht nur an einem Flugplatz zwischen Start und Ziel.
    /// `ground_min` ist die Zeit am Boden, `fuel_on_departure_l` der
    /// Kraftstoff an Bord beim Weiterflug, wenn dort getankt wird.
    pub fn route_set_stop(&self, at: u32, stop: Option<StopView>) -> Result<RouteView, AppError> {
        let stop = stop
            .map(|stop| {
                Ok::<_, AppError>(PlannedStop {
                    ground_time: seconds(stop.ground_min * 60.0)?,
                    fuel_on_departure: stop
                        .fuel_on_departure_l
                        .map(FuelVolume::from_liters)
                        .transpose()
                        .map_err(failed)?,
                })
            })
            .transpose()?;
        self.edit(RouteEdit::SetStop {
            index: index(at),
            stop,
        })
    }

    /// Die Route als Text zum Sichern; `None`, wenn es nichts zu sichern
    /// gibt.
    pub fn route_snapshot(&self) -> Option<String> {
        self.core().route_snapshot()
    }

    /// Stellt eine gesicherte Route wieder her.
    pub fn route_restore(&self, snapshot: String) -> Result<RouteView, AppError> {
        self.edit(RouteEdit::Restore { snapshot })
    }

    /// Was an einem Ort der Karte von der Route getroffen wird. `radius_m`
    /// ist der Umkreis eines Fingers beim aktuellen Maßstab.
    pub fn route_hit(
        &self,
        lat: f64,
        lon: f64,
        radius_m: f64,
    ) -> Result<Option<RouteHitView>, AppError> {
        let command = Command::HitRoute {
            position: LatLon::new(lat, lon).map_err(failed)?,
            radius: Distance::from_m(radius_m).map_err(failed)?,
        };
        let number = |value: usize| u32::try_from(value).map_err(failed);
        match self.execute(command)? {
            Outcome::RouteHit(None) => Ok(None),
            Outcome::RouteHit(Some(RouteHit::Waypoint(at))) => {
                Ok(Some(RouteHitView::Waypoint { index: number(at)? }))
            }
            Outcome::RouteHit(Some(RouteHit::Leg(at))) => {
                Ok(Some(RouteHitView::Leg { index: number(at)? }))
            }
            other => Err(unexpected(&other)),
        }
    }

    /// Sucht Flugplätze, Funkfeuer und Meldepunkte. `near_lat` und
    /// `near_lon` nennen den Bezugsort für die Reihenfolge, etwa die Mitte
    /// der Karte; ohne sie gilt die eigene Position.
    pub fn search(
        &self,
        text: String,
        near_lat: Option<f64>,
        near_lon: Option<f64>,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<Vec<PointView>, AppError> {
        let near = match (near_lat, near_lon) {
            (Some(lat), Some(lon)) => Some(LatLon::new(lat, lon).map_err(failed)?),
            _ => None,
        };
        let command = Command::Search {
            text,
            near,
            clock: Clock::from_seconds(monotonic_s, unix_s)?,
        };
        match self.execute(command)? {
            Outcome::Found { hits, .. } => Ok(hits.iter().map(Into::into).collect()),
            other => Err(unexpected(&other)),
        }
    }

    /// Die nächsten Flugplätze zur eigenen Position, der nächste zuerst.
    /// Ohne gültige Position ein Fehler.
    pub fn nearest_airports(
        &self,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<Vec<NearbyAirportView>, AppError> {
        let command = Command::NearestAirports {
            from: None,
            clock: Clock::from_seconds(monotonic_s, unix_s)?,
        };
        match self.execute(command)? {
            Outcome::Nearest { airports, .. } => Ok(airports.iter().map(Into::into).collect()),
            other => Err(unexpected(&other)),
        }
    }

    /// Pisten, Frequenzen und Höhe eines Flugplatzes.
    pub fn airport(&self, key: PointKeyView) -> Result<AirportDetailView, AppError> {
        let command = Command::DescribeAirport(WaypointRef::Record(key.try_into()?));
        match self.execute(command)? {
            Outcome::Airport { airport, data } => Ok(airport_detail(&airport, &data)),
            other => Err(unexpected(&other)),
        }
    }

    /// Der Kartenstil für MapLibre als JSON, passend zu den geladenen
    /// Paketen und zum Farbschema.
    pub fn map_style(&self) -> String {
        self.core().map_style(self.glyphs_dir.as_deref())
    }

    /// Die Pakete auf dem Gerät mit Quellen und Datenstand, für den
    /// Bildschirm „Daten“ und die Credits.
    pub fn installed_packages(&self, unix_s: f64) -> Result<Vec<InstalledPackageView>, AppError> {
        let clock = Clock::from_seconds(0.0, unix_s)?;
        let state = self.core().display(clock);
        Ok(state.data.packages.iter().map(Into::into).collect())
    }

    /// Adresse, von der die App die Liste der Pakete auf der Ablage holt.
    pub fn catalog_url(&self) -> String {
        install::CATALOG_URL.to_owned()
    }

    /// Liest die Liste der Ablage, wie die App sie geladen hat, und sagt zu
    /// jedem Paket, ob es schon auf dem Gerät ist.
    pub fn read_catalog(&self, json: Vec<u8>) -> Result<Vec<AvailablePackageView>, AppError> {
        let releases = install::parse_catalog(&json)?;
        *self.releases() = releases;
        Ok(self.available_packages())
    }

    /// Die Pakete der zuletzt gelesenen Liste mit ihrem Stand auf dem Gerät.
    pub fn available_packages(&self) -> Vec<AvailablePackageView> {
        let releases = self.releases().clone();
        let core = self.core();
        releases
            .iter()
            .map(|release| {
                let installed = core
                    .library()
                    .packages()
                    .iter()
                    .filter(|package| {
                        package.id.kind == release.id.kind && package.id.region == release.id.region
                    })
                    .max_by(|a, b| compare_versions(&a.id.version, &b.id.version));
                let state = match installed {
                    None => PackageState::NotInstalled,
                    Some(package)
                        if compare_versions(&package.id.version, &release.id.version).is_lt() =>
                    {
                        PackageState::UpdateAvailable
                    }
                    Some(_) => PackageState::Installed,
                };
                AvailablePackageView {
                    name: release.id.name(),
                    label: release.id.kind.label().to_owned(),
                    region: release.id.region.to_ascii_uppercase(),
                    version: release.id.version.clone(),
                    total_bytes: release.total_bytes(),
                    state,
                    installed_version: installed.map(|package| package.id.version.clone()),
                }
            })
            .collect()
    }

    /// Sagt, welche Dateien des Pakets `name` noch zu laden sind. Die App
    /// lädt sie, legt sie unter `target_path` ab und fragt erneut, bis
    /// `ready` gesetzt ist.
    pub fn next_install_step(&self, name: String) -> Result<InstallStepView, AppError> {
        let release = self.release(&name)?;
        let staging = self.staging_dir.join(&name);
        let keys = self.core().trusted_keys().to_vec();
        let step = install::next_step(&release, &staging, &keys)?;
        let staged_bytes = install::staged_bytes(&release, &staging);
        let total_bytes = release.total_bytes();
        match step {
            InstallStep::Ready => Ok(InstallStepView {
                downloads: Vec::new(),
                ready: true,
                staged_bytes,
                total_bytes,
            }),
            InstallStep::Download(downloads) => Ok(InstallStepView {
                downloads: downloads
                    .into_iter()
                    .map(|download| DownloadView {
                        url: download.url,
                        target_path: staging
                            .join(&download.file_name)
                            .to_string_lossy()
                            .into_owned(),
                        bytes: download.bytes,
                    })
                    .collect(),
                ready: false,
                staged_bytes,
                total_bytes,
            }),
        }
    }

    /// Richtet das fertig geladene Paket `name` ein: Teile zusammensetzen,
    /// Signatur und Prüfsummen prüfen, in die Ablage schieben. Das kann bei
    /// der Basiskarte eine Weile dauern und gehört nicht auf den Hauptfaden
    /// der App. Danach benutzt der Kern das Paket.
    pub fn install_package(&self, name: String) -> Result<(), AppError> {
        let id = PackageId::parse(&name).ok_or_else(|| failed(format!("{name} ist kein Paket")))?;
        let keys = self.core().trusted_keys().to_vec();
        // Ohne die Sperre des Kerns, damit die Anzeige weiterläuft.
        install::install(
            &id,
            &self.staging_dir.join(&name),
            &self.packages_dir,
            &keys,
        )?;
        self.execute(Command::ReloadData).map(|_| ())
    }

    /// Prüft jede Datei jedes Pakets mit Prüfsumme und übernimmt das
    /// Ergebnis. Beim Start prüft der Kern große Dateien nur gegen ihre
    /// Größe; diese Prüfung holt den Rest nach. Sie dauert bei der
    /// Basiskarte einige Sekunden und gehört nicht auf den Hauptfaden.
    pub fn verify_packages(&self) -> Result<(), AppError> {
        let keys = self.core().trusted_keys().to_vec();
        let library = Library::scan(&self.packages_dir, &keys, FileCheck::Full).map_err(failed)?;
        self.core().adopt_library(library);
        Ok(())
    }

    /// Was die App vom Wetter jetzt laden soll (WX-005). Die App lädt jede
    /// genannte Adresse und meldet das Ergebnis mit
    /// [`FlightDeck::weather_ingest`] oder [`FlightDeck::weather_failed`].
    /// Öfter als der Kern es verlangt, lädt sie nicht.
    pub fn weather_plan(&self, monotonic_s: f64, unix_s: f64) -> Result<WeatherPlanView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        match self.execute(Command::PlanWeather { clock })? {
            Outcome::WeatherPlan(plan) => Ok(WeatherPlanView {
                requests: plan
                    .requests
                    .into_iter()
                    .map(|request| WeatherRequestView {
                        kind: request.kind.code().to_owned(),
                        url: request.url,
                    })
                    .collect(),
                next_check_s: plan.next_check.as_secs_f64(),
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Übergibt die Antwort der Quelle auf einen Abruf. `kind` ist die
    /// Kennung aus dem Plan.
    pub fn weather_ingest(
        &self,
        kind: String,
        body: String,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<WeatherLoadView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let command = Command::IngestWeather {
            kind: weather_kind(&kind)?,
            body,
            clock,
        };
        match self.execute(command)? {
            Outcome::WeatherLoaded(load) => Ok(WeatherLoadView {
                reports: count(load.reports),
                rejected: count(load.rejected),
                unplaced: count(load.unplaced),
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Meldet, dass ein Abruf gescheitert ist. `status` ist der Status der
    /// Antwort, wenn es eine gab, `retry_after_s` die Wartezeit, die der
    /// Server nennt (`Retry-After`). Der Kern wartet danach länger, bevor
    /// er den Abruf wieder verlangt.
    pub fn weather_failed(
        &self,
        kind: String,
        status: Option<u16>,
        retry_after_s: Option<f64>,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<(), AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let retry_after = retry_after_s.map(seconds).transpose()?;
        self.execute(Command::WeatherFailed {
            kind: weather_kind(&kind)?,
            status,
            retry_after,
            clock,
        })
        .map(|_| ())
    }

    /// Das geladene Wetter als Text, den die App ablegt; `None`, solange
    /// keines geladen ist.
    pub fn weather_snapshot(&self) -> Option<String> {
        self.core().weather_snapshot()
    }

    /// Stellt das Wetter nach einem Neustart aus dem abgelegten Text wieder
    /// her. Was dabei alt geworden ist, heißt in der Anzeige veraltet.
    pub fn weather_restore(
        &self,
        snapshot: String,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<(), AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        self.execute(Command::RestoreWeather { snapshot, clock })
            .map(|_| ())
    }

    /// Die Wetterstationen als GeoJSON für die Quelle `wetter` des
    /// Kartenstils (WX-007).
    pub fn weather_geojson(&self, monotonic_s: f64, unix_s: f64) -> Result<String, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        Ok(self.core().weather_geojson(clock))
    }

    /// Quelle und Stand der Abrufe des Wetters.
    pub fn weather_status(
        &self,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<WeatherStatusView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        Ok((&self.core().weather_status(clock)).into())
    }

    /// Das Wetter zu einem Flugplatz: METAR, Wind auf den Pisten und TAF
    /// (WX-006, WX-009, WX-010).
    pub fn airport_weather(
        &self,
        key: PointKeyView,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<AirportWeatherView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let command = Command::DescribeWeather {
            airport: WaypointRef::Record(key.try_into()?),
            clock,
        };
        match self.execute(command)? {
            Outcome::Weather(weather) => Ok((&*weather).into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Die Skizze eines Flugplatzes aus seinen Pistendaten, mit Wind und
    /// der Piste gegen den Wind (UX-041). Keine Anflugkarte.
    pub fn airfield_sketch(
        &self,
        key: PointKeyView,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<AirfieldSketchView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let command = Command::DescribeAirfield {
            airport: WaypointRef::Record(key.try_into()?),
            clock,
        };
        match self.execute(command)? {
            Outcome::Airfield(sketch) => Ok((&*sketch).into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Ob sich das Blatt zum Zielplatz kurz vor dem Ziel von selbst öffnet
    /// (UX-041).
    pub fn arrival_sheet_automatic(&self) -> bool {
        self.core().arrival_sheet_automatic()
    }

    /// Stellt an oder ab, ob sich das Blatt zum Zielplatz kurz vor dem
    /// Ziel von selbst öffnet (UX-041). Die App merkt sich die Wahl und
    /// nennt sie dem Kern bei jedem Start.
    pub fn set_arrival_sheet_automatic(&self, automatic: bool) -> Result<(), AppError> {
        self.execute(Command::SetArrivalSheet { automatic })
            .map(|_| ())
    }

    /// Der Schalter dazu in den Einstellungen: Überschrift, Beschriftung
    /// und der Satz darunter.
    pub fn arrival_sheet_setting(&self) -> ArrivalSettingView {
        ArrivalSettingView {
            automatic: self.core().arrival_sheet_automatic(),
            header: wording::ARRIVAL_SETTING.to_owned(),
            label: wording::ARRIVAL_AUTOMATIC.to_owned(),
            note: wording::ARRIVAL_AUTOMATIC_NOTE.to_owned(),
        }
    }

    /// Liest das neueste geprüfte NOTAM-Paket aus der Paketablage
    /// (NTM-001) und liefert den Stand danach.
    pub fn load_notams(&self, monotonic_s: f64, unix_s: f64) -> Result<NotamStatusView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        match self.execute(Command::LoadNotams { clock })? {
            Outcome::NotamsLoaded(status) => Ok((&status).into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Was die App von der Ablage der NOTAM-Pakete jetzt laden soll
    /// (NTM-006). Die App lädt jede genannte Adresse nach `target_path`
    /// und meldet sich mit [`FlightDeck::notam_feed_advance`], oder mit
    /// [`FlightDeck::notam_feed_failed`], wenn ein Abruf scheitert. `eager`
    /// setzt sie, wenn sie gerade wieder nach vorn gekommen ist.
    pub fn notam_feed_plan(
        &self,
        eager: bool,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<NotamFeedPlanView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let staging = self.notam_feed_dir();
        let command = Command::PlanNotamFeed {
            staging: staging.clone(),
            eager,
            clock,
        };
        match self.execute(command)? {
            Outcome::NotamFeedPlan(plan) => Ok(NotamFeedPlanView {
                requests: plan
                    .requests
                    .into_iter()
                    .map(|request| NotamFeedRequestView {
                        url: request.url,
                        accept: request.accept.to_owned(),
                        target_path: staging
                            .join(&request.file_name)
                            .to_string_lossy()
                            .into_owned(),
                        max_bytes: request.max_bytes,
                    })
                    .collect(),
                next_check_s: plan.next_check.as_secs_f64(),
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Liest, was die App seit [`FlightDeck::notam_feed_plan`] geladen
    /// hat. Ein neues Paket kommt erst nach voller Prüfung in die
    /// Paketablage und gilt dann sofort.
    pub fn notam_feed_advance(
        &self,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<NotamFeedProgressView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let command = Command::AdvanceNotamFeed {
            staging: self.notam_feed_dir(),
            clock,
        };
        match self.execute(command)? {
            Outcome::NotamFeedProgress(progress) => Ok(NotamFeedProgressView {
                more: progress == FeedProgress::Continue,
                installed: matches!(progress, FeedProgress::Installed { .. }),
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Meldet einen gescheiterten Abruf der Ablage. `status` ist der
    /// HTTP-Status, wenn es eine Antwort gab, `retry_after_s` die
    /// Wartezeit, die die Ablage nennt.
    pub fn notam_feed_failed(
        &self,
        status: Option<u16>,
        retry_after_s: Option<f64>,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<(), AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let retry_after = retry_after_s.map(seconds).transpose()?;
        self.execute(Command::NotamFeedFailed {
            status,
            retry_after,
            clock,
        })
        .map(|_| ())
    }

    /// Fragt den Kern, ob nach neuen Daten zu sehen oder etwas zu laden ist
    /// (APP-008). Die App ruft das beim Start, beim Zurückkommen nach vorn
    /// und danach nach `next_check_s` auf, auch ohne Netz: Mit dieser Frage
    /// gilt ein geladener Stand, der auf das Ende eines Flugs gewartet
    /// hat. `online` sagt, ob das Gerät Netz hat, `expensive`, ob die
    /// Verbindung nach Menge kostet (Mobilfunk, persönlicher Hotspot).
    pub fn updates_plan(
        &self,
        online: bool,
        expensive: bool,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<UpdatePlanView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let in_use = |core: &Core| -> Vec<String> {
            ofd_core::PackageKind::ALL
                .into_iter()
                .filter_map(|kind| core.library().current(kind))
                .map(|package| package.id.name())
                .collect()
        };
        let mut core = self.core();
        let before = in_use(&core);
        let command = Command::PlanUpdates {
            online,
            expensive,
            clock,
        };
        match core.execute(command)? {
            Outcome::UpdatePlan(plan) => Ok(UpdatePlanView {
                data_changed: in_use(&core) != before,
                ..plan.into()
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Gibt dem Kern die Liste der Ablage, wie die App sie geholt hat. Die
    /// Antwort nennt die Pakete, die die App jetzt von selbst lädt. Die
    /// Liste gilt danach auch für [`FlightDeck::available_packages`] und
    /// [`FlightDeck::next_install_step`].
    pub fn updates_catalog(
        &self,
        json: Vec<u8>,
        expensive: bool,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<UpdatePlanView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let command = Command::ReadUpdateCatalog {
            json: json.clone(),
            expensive,
            clock,
        };
        let plan = match self.execute(command)? {
            Outcome::UpdatePlan(plan) => plan,
            other => return Err(unexpected(&other)),
        };
        // Der Kern hat die Liste gelesen; sie ist also lesbar.
        *self.releases() = install::parse_catalog(&json)?;
        Ok(plan.into())
    }

    /// Meldet, dass die App geladen und eingerichtet hat, was
    /// [`UpdatePlanView::load`] nannte.
    pub fn updates_loaded(&self, monotonic_s: f64, unix_s: f64) -> Result<(), AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        self.execute(Command::UpdatesLoaded { clock }).map(|_| ())
    }

    /// Meldet, dass das Holen der Liste oder das Laden eines Pakets
    /// gescheitert ist. `status` ist der HTTP-Status, wenn es eine Antwort
    /// gab, `retry_after_s` die Wartezeit, die die Ablage nennt, `detail`
    /// der Grund, wenn der Kern ein Paket abgelehnt hat.
    pub fn updates_failed(
        &self,
        status: Option<u16>,
        retry_after_s: Option<f64>,
        detail: Option<String>,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<(), AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let retry_after = retry_after_s.map(seconds).transpose()?;
        self.execute(Command::UpdatesFailed {
            status,
            retry_after,
            detail,
            clock,
        })
        .map(|_| ())
    }

    /// „Laden“ an einem angebotenen Paket: Das Angebot ist erledigt, die
    /// App lädt das Paket.
    pub fn updates_accept(&self, package: String) -> Result<(), AppError> {
        self.execute(Command::AcceptUpdate { package }).map(|_| ())
    }

    /// „Später“ an einem angebotenen Paket: Es wird eine Woche nicht
    /// wieder angeboten.
    pub fn updates_later(
        &self,
        package: String,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<(), AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        self.execute(Command::PostponeUpdate { package, clock })
            .map(|_| ())
    }

    /// Setzt „Nur im WLAN laden“.
    pub fn set_updates_wifi_only(&self, on: bool) -> Result<(), AppError> {
        self.execute(Command::SetUpdatesWifiOnly { on }).map(|_| ())
    }

    /// Sichert die Wahl „Nur im WLAN laden“, das letzte Nachsehen und was
    /// auf später verschoben ist, für [`FlightDeck::restore_updates`].
    pub fn updates_snapshot(&self) -> String {
        self.core().updates_snapshot()
    }

    /// Stellt nach einem Neustart wieder her, was
    /// [`FlightDeck::updates_snapshot`] gesichert hat.
    pub fn restore_updates(&self, snapshot: String) -> Result<(), AppError> {
        self.execute(Command::RestoreUpdates { snapshot })
            .map(|_| ())
    }

    /// Stand des Nachsehens nach neuen Daten für „Einstellungen“.
    pub fn update_status(
        &self,
        expensive: bool,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<UpdateStatusView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let status = self.core().update_status(clock, expensive);
        Ok(UpdateStatusView {
            header: updates::SETTING_HEADER.to_owned(),
            line: status.line,
            failed: status.problem.is_some(),
            label: updates::WIFI_ONLY_LABEL.to_owned(),
            wifi_only: status.wifi_only,
            note: updates::SETTING_NOTE.to_owned(),
        })
    }

    /// Quelle und Stand der NOTAMs.
    pub fn notam_status(&self, monotonic_s: f64, unix_s: f64) -> Result<NotamStatusView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        Ok((&self.core().notam_status(clock)).into())
    }

    /// Die NOTAMs zum offenen Flug, in Gruppen (NTM-003).
    pub fn flight_notams(
        &self,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<FlightNotamsView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        match self.execute(Command::DescribeFlightNotams { clock })? {
            Outcome::FlightNotams(notams) => Ok((&*notams).into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Die NOTAMs, die einen Flugplatz nennen und in den nächsten 24
    /// Stunden gelten (NTM-003).
    pub fn airport_notams(
        &self,
        icao: String,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<Vec<NotamItemView>, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        match self.execute(Command::DescribeAirportNotams { icao, clock })? {
            Outcome::Notams(notams) => Ok(notams
                .iter()
                .map(|notam| notam_item(notam, false))
                .collect()),
            other => Err(unexpected(&other)),
        }
    }

    /// Die Gebiete und Punkte der NOTAMs als GeoJSON für die Quelle `notam`
    /// des Kartenstils (NTM-003).
    pub fn notam_geojson(&self, monotonic_s: f64, unix_s: f64) -> Result<String, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        Ok(self.core().notam_geojson(clock))
    }

    // --- Höhenwind (WX-004) ---

    /// Sagt, ob die App jetzt die Windvorhersage für den offenen Flug laden
    /// soll und von welcher Adresse. Die Antwort der Quelle geht an
    /// [`FlightDeck::winds_ingest`], ein Fehlschlag an
    /// [`FlightDeck::winds_failed`]. Die Adresse nennt Stützstellen entlang
    /// der Route und den Zeitraum des Flugs, sonst nichts.
    pub fn winds_plan(&self, monotonic_s: f64, unix_s: f64) -> Result<WindsPlanView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        match self.execute(Command::PlanWinds { clock })? {
            Outcome::WindsPlan(plan) => Ok(WindsPlanView {
                url: plan.request.map(|request| request.url),
                next_check_s: plan.next_check.as_secs_f64(),
            }),
            other => Err(unexpected(&other)),
        }
    }

    /// Liest die Antwort der Windvorhersage. Danach rechnet das Navlog mit
    /// dem Höhenwind je Leg; die App holt die Route mit
    /// [`FlightDeck::route`] neu. Liefert die Zahl der gelesenen Orte.
    pub fn winds_ingest(
        &self,
        body: String,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<u32, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        match self.execute(Command::IngestWinds { body, clock })? {
            Outcome::WindsLoaded(load) => Ok(count(load.columns)),
            other => Err(unexpected(&other)),
        }
    }

    /// Meldet, dass der Abruf der Windvorhersage gescheitert ist.
    pub fn winds_failed(
        &self,
        status: Option<u16>,
        retry_after_s: Option<f64>,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<(), AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        self.execute(Command::WindsFailed {
            status,
            retry_after: retry_after_s.map(seconds).transpose()?,
            clock,
        })?;
        Ok(())
    }

    /// Der geladene Höhenwind als Text zum Sichern.
    pub fn winds_snapshot(&self) -> Option<String> {
        self.core().winds_snapshot()
    }

    /// Stellt den gesicherten Höhenwind nach einem Neustart wieder her.
    pub fn winds_restore(
        &self,
        snapshot: String,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<(), AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        self.execute(Command::RestoreWinds { snapshot, clock })?;
        Ok(())
    }

    /// Quelle, Alter und letzter Fehler des Höhenwinds.
    pub fn winds_status(&self, monotonic_s: f64, unix_s: f64) -> Result<WindsStatusView, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        Ok((&self.core().winds_status(clock)).into())
    }

    // --- Flugplan (FPL-001) ---

    /// Der Flugplan zum offenen Flug: je Etappe die Felder, die Lücken und
    /// die Meldung. Aufgeben kann die App ihn nicht.
    pub fn flight_plan(&self) -> Result<FlightPlanScreenView, AppError> {
        self.flight_plan_command(Command::DescribeFlightPlan)
    }

    /// Setzt, was der Pilot zum Flugplan des offenen Flugs angibt: Personen
    /// an Bord, Ausweichplätze und Bemerkungen.
    pub fn flight_plan_set_details(
        &self,
        persons: Option<u16>,
        alternates: Vec<String>,
        remarks: String,
        unix_s: f64,
    ) -> Result<FlightPlanScreenView, AppError> {
        self.flight_plan_command(Command::SetFlightPlanDetails {
            persons,
            alternates,
            remarks,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Setzt Name und Telefonnummer des verantwortlichen Piloten. Beides
    /// bleibt auf dem Gerät.
    pub fn pilot_set(&self, name: String, phone: String) -> Result<FlightPlanScreenView, AppError> {
        self.flight_plan_command(Command::SetPilot(PilotInfo { name, phone }))
    }

    /// Führt von einer Lücke im Flugplan der Etappe `stage` dorthin, wo
    /// die Angabe eingetragen wird (FPL-002). `gap` ist die Kennung aus
    /// `notes`. Die Antwort nennt das Ziel: eine Eingabe auf der Seite
    /// selbst, einen Schritt der Planung (die Seite ist dann geschlossen,
    /// und die Planung bietet den Weg zurück an) oder die Angaben des
    /// Flugzeugs (sie liegen dann über der Seite).
    pub fn flight_plan_resolve(&self, stage: u32, gap: String) -> Result<FplTargetView, AppError> {
        let gap =
            FplGap::from_code(&gap).ok_or_else(|| failed(format!("unbekannte Angabe „{gap}“")))?;
        match self.execute(Command::ResolveFlightPlanGap {
            stage: index(stage),
            gap,
        })? {
            Outcome::FlightPlanTarget(target) => Ok(target.into()),
            other => Err(unexpected(&other)),
        }
    }

    /// Hält fest, ob der Flugplan der Etappe `stage` aufgegeben ist:
    /// `not-filed`, `filed` oder `acknowledged`.
    pub fn flight_plan_mark(
        &self,
        stage: u32,
        mark: String,
        unix_s: f64,
    ) -> Result<FlightPlanScreenView, AppError> {
        let mark = FilingMark::from_code(&mark)
            .ok_or_else(|| failed(format!("unbekannter Stand „{mark}“")))?;
        self.flight_plan_command(Command::MarkFlightPlan {
            stage: index(stage),
            mark,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    /// Setzt, was ein Flugzeug für den Flugplan nennt, oder nimmt es zurück.
    pub fn aircraft_set_flight_plan(
        &self,
        id: u64,
        data: Option<FplAircraftInput>,
        unix_s: f64,
    ) -> Result<AircraftView, AppError> {
        self.aircraft_command(Command::SetAircraftFlightPlan {
            id: AircraftId(id),
            data: data.map(TryInto::try_into).transpose()?,
            clock: Clock::from_seconds(0.0, unix_s)?,
        })
    }

    // --- Logbuch (LOG-001) ---

    /// Das Logbuch, der jüngste Flug zuerst, mit den Summen.
    pub fn logbook(&self) -> Result<LogbookScreenView, AppError> {
        self.logbook_command(Command::ListLogbook)
    }

    /// Ändert an einem Eintrag, was der Pilot ändern kann.
    pub fn logbook_update(
        &self,
        id: u64,
        edit: LogEditInput,
    ) -> Result<LogbookScreenView, AppError> {
        self.logbook_command(Command::UpdateLogEntry {
            id: LogEntryId(id),
            edit: LogEdit {
                from: edit.from,
                to: edit.to,
                landings: edit.landings,
                pilot: edit.pilot,
                remarks: edit.remarks,
            },
        })
    }

    /// Löscht einen Eintrag.
    pub fn logbook_delete(&self, id: u64) -> Result<LogbookScreenView, AppError> {
        self.logbook_command(Command::DeleteLogEntry { id: LogEntryId(id) })
    }

    /// Das Logbuch als Text zum Sichern.
    pub fn logbook_snapshot(&self) -> Option<String> {
        self.core().logbook_snapshot()
    }

    /// Stellt das gesicherte Logbuch nach einem Neustart wieder her.
    pub fn logbook_restore(&self, snapshot: String) -> Result<LogbookScreenView, AppError> {
        self.logbook_command(Command::RestoreLogbook { snapshot })
    }

    /// Das Logbuch als Tabelle (CSV mit Semikolon) zum Herausgeben, ohne
    /// simulierte Flüge.
    pub fn logbook_csv(&self) -> Result<String, AppError> {
        match self.execute(Command::ExportLogbook)? {
            Outcome::Export(text) => Ok(text),
            other => Err(unexpected(&other)),
        }
    }

    /// Schaltet das Niederschlagsradar ein oder aus (WX-011). Dasselbe wie
    /// [`FlightDeck::set_layer`] mit der Ebene Radar.
    pub fn set_radar(&self, on: bool) -> Result<(), AppError> {
        self.set_layer(LayerKind::Radar, on)
    }

    /// Schaltet eine Kachel unter „Ebenen“ (UX-004). An Warnungen und
    /// Rechnungen ändert das nichts.
    pub fn set_layer(&self, layer: LayerKind, on: bool) -> Result<(), AppError> {
        self.execute(Command::SetLayer {
            layer: layer.into(),
            on,
        })
        .map(|_| ())
    }

    /// Wählt das Farbschema: Tag, Nacht oder nach dem Stand der Sonne
    /// (UX-006).
    pub fn set_theme(&self, choice: ThemeChoiceKind) -> Result<(), AppError> {
        self.execute(Command::SetTheme(choice.into())).map(|_| ())
    }

    /// Die Wahl unter „Ebenen“ samt Farbschema und Ausrichtung als Text,
    /// den die App sichert und nach einem Neustart mit
    /// [`FlightDeck::restore_layers`] zurückgibt (UX-004).
    pub fn layers_snapshot(&self) -> String {
        self.core().layers_snapshot()
    }

    /// Stellt die Wahl unter „Ebenen“ nach einem Neustart wieder her. Ein
    /// unlesbarer Stand ändert nichts und wird gemeldet.
    pub fn restore_layers(&self, snapshot: String) -> Result<(), AppError> {
        self.execute(Command::RestoreLayers { snapshot })
            .map(|_| ())
    }

    /// Die Schichten des Kartenstils, die zu einer Ebene gehören, mit der
    /// Angabe, ob sie zu sehen sind. Die App setzt danach ihre Sichtbarkeit,
    /// ohne den Stil neu zu laden.
    pub fn map_layers(&self) -> Vec<MapLayerView> {
        self.core()
            .map_layer_visibility(self.glyphs_dir.as_deref())
            .into_iter()
            .map(|(id, visible)| MapLayerView { id, visible })
            .collect()
    }

    /// Übergibt ein GDL90-Datagramm vom Verkehrsempfänger, wie es per UDP
    /// ankam (TRF-001).
    pub fn traffic_gdl90(&self, datagram: Vec<u8>, monotonic_s: f64) -> Result<(), AppError> {
        let time = seconds(monotonic_s)?;
        self.execute(Command::IngestGdl90 { datagram, time })
            .map(|_| ())
    }

    /// Übergibt ein Stück aus dem NMEA-Strom eines FLARM, wie es ankam;
    /// Zeilen dürfen über mehrere Stücke gehen (TRF-002).
    pub fn traffic_nmea(&self, bytes: Vec<u8>, monotonic_s: f64) -> Result<(), AppError> {
        let time = seconds(monotonic_s)?;
        self.execute(Command::IngestNmea { bytes, time })
            .map(|_| ())
    }

    /// Vergisst Empfänger und Ziele, etwa wenn die App die Verbindung
    /// trennt.
    pub fn traffic_clear(&self) -> Result<(), AppError> {
        self.execute(Command::ClearTraffic).map(|_| ())
    }

    /// Das Verkehrsbild: der Empfänger und die Ziele, das nächste zuerst;
    /// `None`, solange nie etwas von einem Empfänger kam (TRF-004).
    pub fn traffic(&self, monotonic_s: f64, unix_s: f64) -> Result<Option<TrafficView>, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        match self.execute(Command::DescribeTraffic { clock })? {
            Outcome::Traffic(picture) => Ok(picture.as_deref().map(Into::into)),
            other => Err(unexpected(&other)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> Arc<FlightDeck> {
        let base = std::env::temp_dir().join(format!("ofd-ffi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        FlightDeck::new(
            base.join("pakete").to_string_lossy().into_owned(),
            base.join("arbeit").to_string_lossy().into_owned(),
            None,
        )
        .unwrap()
    }

    fn fix(monotonic_s: f64) -> Fix {
        Fix {
            lat: 52.20389,
            lon: 13.16,
            gnss_altitude_m: Some(762.0),
            track_true_deg: Some(90.0),
            ground_speed_mps: Some(51.4),
            horizontal_accuracy_m: 5.0,
            monotonic_s,
        }
    }

    /// MAP-004: Auch durch die Brücke verschwindet die Position 1,8 Sekunden
    /// nach dem letzten Fix, und der Hinweis erscheint.
    #[test]
    fn map_004_position_through_the_bridge() {
        let app = app("position");
        let unix = 1_795_948_432.0;
        let frame = app.frame(0.0, unix).unwrap();
        assert!(frame.ownship.is_none());
        assert_eq!(frame.position_notice.as_deref(), Some("Warte auf Position"));
        assert!(frame.track_up);
        assert!(frame.follow);
        assert!(!frame.night);

        app.report_position(fix(1.0)).unwrap();
        let frame = app.frame(1.5, unix + 1.5).unwrap();
        let ownship = frame.ownship.unwrap();
        assert_eq!(ownship.track_true_deg, Some(90.0));
        assert!((ownship.gnss_altitude_ft.unwrap() - 2500.0).abs() < 0.1);
        assert!((ownship.ground_speed_kt.unwrap() - 99.9).abs() < 0.1);
        assert!(ownship.track_magnetic_deg.is_some());
        assert_eq!(frame.map_bearing_true_deg, 90.0);
        assert_eq!(frame.position_notice, None);
        assert!(frame.overlay_geojson.contains("ownship"));

        let frame = app.frame(2.8, unix + 2.8).unwrap();
        assert!(frame.ownship.is_none());
        assert_eq!(frame.position_notice.as_deref(), Some("Keine Position"));
        assert!((frame.last_fix_age_s.unwrap() - 1.8).abs() < 1e-9);
        assert!(!frame.overlay_geojson.contains("ownship"));

        // Unbrauchbare Angaben werden abgelehnt, nicht gedeutet.
        let mut bad = fix(3.0);
        bad.lat = 91.0;
        assert!(app.report_position(bad).is_err());
        let mut bad = fix(3.0);
        bad.track_true_deg = Some(f64::NAN);
        assert!(app.report_position(bad).is_err());
        assert!(app.frame(-1.0, unix).is_err());
    }

    /// MAP-002 und MAP-005: Ausrichtung, Farbschema und Simulation laufen
    /// als Commands durch die Brücke, und der Datenstand steht in jedem Takt.
    #[test]
    fn map_002_settings_through_the_bridge() {
        let app = app("einstellungen");
        let unix = 1_795_948_432.0;
        app.set_track_up(false).unwrap();
        app.set_night(true).unwrap();
        app.set_follow(false).unwrap();
        app.set_simulation(true, 1.0).unwrap();
        let frame = app.frame(1.1, unix).unwrap();
        assert!(!frame.track_up);
        assert!(frame.night);
        assert!(!frame.follow);
        assert!(frame.simulating);
        assert!(frame.ownship.unwrap().simulated);
        assert_eq!(frame.map_bearing_true_deg, 0.0);
        assert_eq!(frame.data_label, "Keine Luftfahrtdaten geladen");
        assert_eq!(frame.data_notices.len(), 3);

        // Ohne Pakete: ein Stil nur mit Hintergrund, Marke und Flugzeug.
        let style = app.map_style();
        assert!(style.contains("OpenFlightDeck Nacht"));
        assert!(!style.contains("pmtiles://"));
        // Seit M8 mit den beiden Symbolen für Verkehr.
        assert_eq!(map_icon_names().len(), 15);
        assert!(!core_version().is_empty());
        assert!(app.inspect(52.0, 13.0, 500.0, 1.2, unix).is_err());
        assert!(app.installed_packages(unix).unwrap().is_empty());
    }

    /// UX-001: Was an den festen Plätzen steht, kommt in jedem Bereich aus
    /// dem Kern: das Menü mit den drei Bereichen, die Ebenen mit der
    /// Darstellung und die Quellenzeile immer, die Flugdaten und Nearest
    /// nur im Flug. Wie es angeordnet ist, zeigen die Bilder in
    /// `docs/bedienung-c3.md`.
    #[test]
    fn ux_001_fixed_places_have_their_content_in_every_phase() {
        let app = app("bedienung-c3-rahmen");
        let unix = 1_795_948_432.0;
        for (phase, in_flight) in [
            (PhaseKind::Plan, false),
            (PhaseKind::Fly, true),
            (PhaseKind::Debrief, false),
        ] {
            app.set_phase(phase, true, 0.0, unix).unwrap();
            let frame = app.frame(1.0, unix).unwrap();
            // Rechts oben: Menü und Ebenen.
            assert_eq!(frame.menu.phases.len(), 3);
            assert_eq!(
                frame
                    .menu
                    .phases
                    .iter()
                    .filter(|entry| entry.current)
                    .map(|entry| entry.phase)
                    .collect::<Vec<_>>(),
                [phase]
            );
            assert!(!frame.menu.settings.label.is_empty());
            assert!(!frame.layers.groups.is_empty());
            assert_eq!(frame.layers.themes.len(), 3);
            assert_eq!(frame.layers.orientations.len(), 2);
            // Links unten: die Quellenzeile.
            assert!(frame.sources.main.contains("Entwicklungsstand"));
            // Links oben die Flugdaten und rechts unten Nearest: nur im Flug.
            assert_eq!(frame.flight_data.is_some(), in_flight);
            assert_eq!(frame.phase.content.direct_to, in_flight);
        }
    }

    /// UX-002 bis UX-009 durch die Brücke: Ebenen, Menü, Meldungen,
    /// Flugdaten und Quellenzeile stehen in jedem Takt, die Kacheln sind
    /// Commands, und die Wahl übersteht einen Neustart.
    #[test]
    fn ux_004_frame_of_the_new_layout_through_the_bridge() {
        let app = app("bedienung-c3");
        let unix = 1_795_948_432.0;
        let frame = app.frame(0.0, unix).unwrap();
        // Planung: Menü mit Haken an der Planung, Ebenen ohne Flugdaten.
        let phases: Vec<(&str, bool)> = frame
            .menu
            .phases
            .iter()
            .map(|phase| (phase.label.as_str(), phase.current))
            .collect();
        assert_eq!(
            phases,
            [("Planung", true), ("Flug", false), ("Nachbereitung", false)]
        );
        let items: Vec<&str> = frame
            .menu
            .items
            .iter()
            .map(|item| item.label.as_str())
            .collect();
        // Route und Navlog stehen auf der Seite Planung (UX-010) und haben
        // keine Zeile im Menü.
        assert_eq!(items, ["Flüge", "Flugzeuge", "Checklisten"]);
        assert_eq!(frame.menu.settings.label, "Einstellungen");
        assert!(frame.flight_data.is_none());
        assert_eq!(
            frame.sources.main,
            "Keine Luftfahrtdaten geladen · Entwicklungsstand, nicht für die Navigation"
        );

        // Flug: beide Gruppen von Kacheln, das Feld Flugdaten mit Strichen,
        // die fehlende Position als Meldung.
        app.set_phase(PhaseKind::Fly, false, 0.0, unix).unwrap();
        let frame = app.frame(1.0, unix).unwrap();
        let groups: Vec<(&str, Vec<&str>)> = frame
            .layers
            .groups
            .iter()
            .map(|group| {
                (
                    group.label.as_str(),
                    group.tiles.iter().map(|tile| tile.label.as_str()).collect(),
                )
            })
            .collect();
        // Ohne Pakete, NOTAMs und Empfänger gibt es weder Lufträume noch
        // Gelände, NOTAM oder Verkehr zu schalten.
        assert_eq!(
            groups,
            [
                ("Karteninhalt", vec!["Radar", "METAR"]),
                ("Anzeige", vec!["Flugdaten", "Wegpunkt", "Höhenprofil"]),
            ]
        );
        assert_eq!(frame.layers.appearance_label, "Darstellung");
        let themes: Vec<(&str, bool)> = frame
            .layers
            .themes
            .iter()
            .map(|theme| (theme.label.as_str(), theme.selected))
            .collect();
        assert_eq!(
            themes,
            [("Tag", false), ("Nacht", false), ("Automatisch", true)]
        );
        let orientations: Vec<(&str, bool)> = frame
            .layers
            .orientations
            .iter()
            .map(|option| (option.label.as_str(), option.selected))
            .collect();
        assert_eq!(orientations, [("Kurs oben", true), ("Nord oben", false)]);
        let field = frame.flight_data.unwrap();
        let spoken: Vec<&str> = field
            .flight
            .iter()
            .map(|cell| cell.spoken.as_str())
            .collect();
        assert_eq!(spoken, ["GS –", "TRK –", "ALT GPS –"]);
        assert_eq!(frame.messages[0].kind, MessageKindView::Position);
        assert_eq!(frame.messages[0].tone, MessageToneView::Warning);
        assert_eq!(frame.messages[0].title, "Warte auf Position");
        assert_eq!(
            frame.messages[0].spoken,
            "Warte auf Position, keine Luftraumwarnung"
        );

        // Kacheln und Farbschema sind Commands; der Stand kommt zurück.
        app.set_layer(LayerKind::Radar, true).unwrap();
        app.set_layer(LayerKind::FlightData, false).unwrap();
        app.set_theme(ThemeChoiceKind::Night).unwrap();
        app.set_track_up(false).unwrap();
        let frame = app.frame(2.0, unix).unwrap();
        assert!(frame.radar.is_some());
        assert!(frame.flight_data.is_none());
        assert!(frame.night);
        let on: Vec<&str> = frame
            .layers
            .groups
            .iter()
            .flat_map(|group| &group.tiles)
            .filter(|tile| tile.on)
            .map(|tile| tile.label.as_str())
            .collect();
        assert_eq!(on, ["Radar", "METAR", "Wegpunkt", "Höhenprofil"]);
        assert_eq!(frame.sources.extras.len(), 1);
        assert!(frame.sources.extras[0].starts_with("Radar "));
        // Die Schichten der Karte, die zu einer Ebene gehören.
        let layers = app.map_layers();
        assert!(
            layers
                .iter()
                .any(|layer| layer.id == "verkehr" && layer.visible)
        );
        assert!(layers.iter().any(|layer| layer.id == "notam-flaeche"));
        app.set_layer(LayerKind::Notam, false).unwrap();
        assert!(
            app.map_layers()
                .iter()
                .any(|layer| layer.id == "notam-flaeche" && !layer.visible)
        );
        assert_ne!(
            app.frame(2.5, unix).unwrap().layers.map_stamp,
            frame.layers.map_stamp
        );

        // Die Wahl übersteht den Neustart.
        let saved = app.layers_snapshot();
        let again = self::app("bedienung-c3-neustart");
        again.restore_layers(saved.clone()).unwrap();
        let frame = again.frame(0.0, unix).unwrap();
        assert!(frame.night && !frame.track_up && frame.radar.is_some());
        assert_eq!(again.layers_snapshot(), saved);
        assert!(again.restore_layers("kaputt".to_owned()).is_err());
        assert_eq!(again.layers_snapshot(), saved);

        // Haben nicht alle Meldungen Platz, wählt der Kern aus.
        let fit = message_fit(vec![10, 0, 6, 1, 12], 3);
        assert_eq!(fit.shown, [1, 3]);
        assert_eq!(fit.rest_title.as_deref(), Some("3 weitere Meldungen"));
        assert_eq!(fit.top_hidden, Some(2));
        assert_eq!(message_fit(vec![6, 12], 4).rest_title, None);
        // Die Wörter der Knöpfe stehen im Kern.
        let words = words();
        assert_eq!(
            (
                words.layers.as_str(),
                words.menu.as_str(),
                words.nearest.as_str()
            ),
            ("Ebenen", "Menü", "Nearest")
        );
        assert_eq!(words.center, "Zentrieren");
    }

    /// MAP-007: Die Liste der Ablage läuft durch die Brücke; ohne Pakete auf
    /// dem Gerät ist jedes als nicht geladen gemeldet, und der erste Schritt
    /// verlangt Manifest und Signatur in den Arbeitsordner.
    #[test]
    fn map_007_catalog_through_the_bridge() {
        let app = app("ablage");
        assert!(app.catalog_url().starts_with("https://api.github.com/"));
        let json = br#"[{"tag_name":"navdata-de-2026-11-28.1","name":"Navigationsdaten","assets":[
            {"name":"manifest.json","size":457,"browser_download_url":"https://github.com/openflightdeck/openflightdeck/releases/download/navdata-de-2026-11-28.1/manifest.json"},
            {"name":"manifest.sig","size":129,"browser_download_url":"https://github.com/openflightdeck/openflightdeck/releases/download/navdata-de-2026-11-28.1/manifest.sig"}]}]"#;
        let packages = app.read_catalog(json.to_vec()).unwrap();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "navdata-de-2026-11-28.1");
        assert_eq!(packages[0].label, "Navigationsdaten");
        assert_eq!(packages[0].region, "DE");
        assert_eq!(packages[0].total_bytes, 586);
        assert_eq!(packages[0].state, PackageState::NotInstalled);
        assert_eq!(packages[0].installed_version, None);

        let step = app
            .next_install_step("navdata-de-2026-11-28.1".to_owned())
            .unwrap();
        assert!(!step.ready);
        assert_eq!(step.downloads.len(), 2);
        assert!(
            step.downloads[0]
                .target_path
                .ends_with("arbeit/navdata-de-2026-11-28.1/manifest.json")
        );
        assert_eq!(step.downloads[0].bytes, 457);
        assert_eq!((step.staged_bytes, step.total_bytes), (0, 586));
        assert!(app.next_install_step("karte-de-1".to_owned()).is_err());
        assert!(app.install_package("kein paket".to_owned()).is_err());
        assert!(app.read_catalog(b"kein json".to_vec()).is_err());
    }

    /// APP-008: Das Nachsehen nach neuen Daten läuft durch die Brücke: Die
    /// App fragt, gibt die Liste zurück und erfährt, was sie von selbst
    /// lädt; ein großes Paket kommt als Meldung mit „Laden“ und „Später“.
    /// Alle Paketinhalte sind erfunden.
    #[test]
    fn app_008_updates_through_the_bridge() {
        use ofd_navdata::{CalendarDate, Manifest, PackageSource, public_key, sign_package};

        const KEY: [u8; 32] = [7; 32];
        let root = std::env::temp_dir().join(format!("ofd-app-008-bruecke-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let packages = root.join("Pakete");
        // Auf dem Gerät liegt nur eine Basiskarte.
        let map = packages.join("karte-de-2026-11-28.1");
        std::fs::create_dir_all(&map).unwrap();
        std::fs::write(map.join("germany.pmtiles"), b"erfundene Karte").unwrap();
        let day = CalendarDate::new(2026, 11, 28).unwrap();
        let manifest = Manifest::describe(
            &map,
            "DE",
            "2026-11-28.1",
            day,
            vec![PackageSource {
                name: "Erfunden".to_owned(),
                as_of: day,
                license: "erfunden".to_owned(),
                attribution: "Erfundene Testdaten".to_owned(),
            }],
            &["germany.pmtiles"],
        )
        .unwrap();
        sign_package(&map, &manifest, &KEY).unwrap();
        let start = || FlightDeck {
            core: Mutex::new(Core::start_trusting(&packages, &[public_key(&KEY)]).unwrap()),
            packages_dir: packages.clone(),
            staging_dir: root.join("Pakete-Arbeit"),
            glyphs_dir: None,
            releases: Mutex::new(Vec::new()),
            local_offset_s: AtomicI32::new(NO_LOCAL_OFFSET),
        };
        let app = start();
        let unix = 1_798_416_000.0;

        let status = app.update_status(false, 0.0, unix).unwrap();
        assert_eq!(status.line, "Noch nicht nach neuen Daten gesehen");
        assert!(!status.failed && !status.wifi_only);
        let plan = app.updates_plan(true, false, 0.0, unix).unwrap();
        assert!(plan.fetch_catalog && plan.load.is_empty());

        // Scheitert das Holen, sagt der Stand es, und die App wartet.
        app.updates_failed(Some(502), None, None, 1.0, unix + 1.0)
            .unwrap();
        let status = app.update_status(false, 1.0, unix + 1.0).unwrap();
        assert!(status.failed);
        assert_eq!(
            status.line,
            "Nachsehen gescheitert: Die Ablage antwortet mit Status 502."
        );
        let wait = app.updates_plan(true, false, 2.0, unix + 2.0).unwrap();
        assert!(!wait.fetch_catalog);
        assert_eq!(wait.next_check_s, 59.0);
        assert!(
            app.updates_plan(true, false, 61.0, unix + 61.0)
                .unwrap()
                .fetch_catalog
        );

        let asset = |package: &str, file: &str, bytes: u64| {
            format!(
                r#"{{"name":"{file}","size":{bytes},"browser_download_url":"https://github.com/openflightdeck/openflightdeck/releases/download/{package}/{file}"}}"#
            )
        };
        let release = |package: &str, file: &str, bytes: u64| {
            format!(
                r#"{{"tag_name":"{package}","name":"{package}","assets":[{},{},{}]}}"#,
                asset(package, "manifest.json", 600),
                asset(package, "manifest.sig", 64),
                asset(package, file, bytes)
            )
        };
        let json = format!(
            "[{},{},{}]",
            release("navdata-de-2026-12-27.1", "navdata.sqlite", 9_800_000),
            release(
                "luftfahrtlayer-de-2026-12-27.1",
                "luftfahrt.pmtiles",
                12_537_532
            ),
            release("karte-de-2026-12-20.1", "germany.pmtiles", 3_084_999_336),
        );
        let plan = app
            .updates_catalog(json.into_bytes(), false, 62.0, unix + 62.0)
            .unwrap();
        assert!(!plan.fetch_catalog);
        assert_eq!(
            plan.load,
            ["luftfahrtlayer-de-2026-12-27.1", "navdata-de-2026-12-27.1"]
        );
        // Die Liste gilt auch für das Laden selbst.
        let step = app.next_install_step(plan.load[0].clone()).unwrap();
        assert!(!step.ready);
        assert_eq!(step.downloads.len(), 2);
        assert_eq!(app.available_packages().len(), 3);
        assert_eq!(
            app.update_status(false, 63.0, unix + 63.0).unwrap().line,
            "Gerade nach neuen Daten gesehen · Stand 27.12.2026 wird geladen"
        );

        // Die Basiskarte lädt die App nicht von selbst: Sie bietet sie an.
        let offer = |app: &FlightDeck, monotonic_s: f64| {
            app.frame(monotonic_s, unix + monotonic_s)
                .unwrap()
                .messages
                .into_iter()
                .find(|message| message.key == "offer:karte-de-2026-12-20.1")
        };
        let message = offer(&app, 64.0).unwrap();
        assert_eq!(message.title, "Neue Basiskarte verfügbar");
        assert_eq!(message.detail.as_deref(), Some("3,1 GB · Stand 20.12.2026"));
        assert_eq!(message.action_label.as_deref(), Some("Laden"));
        assert_eq!(
            message.action,
            MessageActionView::LoadPackage {
                package: "karte-de-2026-12-20.1".to_owned()
            }
        );
        assert_eq!(message.second_label.as_deref(), Some("Später"));
        assert_eq!(
            message.second_action,
            MessageActionView::PostponePackage {
                package: "karte-de-2026-12-20.1".to_owned()
            }
        );
        app.updates_later("karte-de-2026-12-20.1".to_owned(), 65.0, unix + 65.0)
            .unwrap();
        assert!(offer(&app, 66.0).is_none());
        // Ein Angebot, das es nicht gibt, ist kein Fehler.
        app.updates_accept("karte-de-1".to_owned()).unwrap();

        // Schalter und Stand überstehen den Neustart.
        app.set_updates_wifi_only(true).unwrap();
        let saved = app.updates_snapshot();
        let again = start();
        assert!(!again.update_status(false, 0.0, unix).unwrap().wifi_only);
        again.restore_updates(saved.clone()).unwrap();
        assert!(again.update_status(false, 0.0, unix).unwrap().wifi_only);
        assert_eq!(again.updates_snapshot(), saved);
        assert!(again.restore_updates("kaputt".to_owned()).is_err());
        assert_eq!(again.updates_snapshot(), saved);
        // Über Mobilfunk bleibt mit dem Schalter alles liegen.
        let plan = again.updates_plan(true, true, 100.0, unix + 100.0).unwrap();
        assert!(plan.fetch_catalog);
        app.updates_loaded(200.0, unix + 200.0).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }

    /// Ein Flugzeug ohne jede Angabe, als Grundlage für die Eingaben der
    /// Tests.
    fn plain_aircraft() -> AircraftInput {
        AircraftInput {
            name: String::new(),
            registration: None,
            kind: None,
            cruise_speed: None,
            fuel_flow_lph: None,
            usable_fuel_l: None,
            reserve_min: 30.0,
            speed_unit: SpeedUnitView::Knots,
            climb_rate_fpm: None,
            climb_speed: None,
            climb_fuel_flow_lph: None,
            descent_rate_fpm: None,
            descent_speed: None,
            descent_fuel_flow_lph: None,
            taxi_fuel_l: None,
            stall_speed: None,
            load_sheet: None,
        }
    }

    /// Eine Brücke über dem echten Export von openAIP für DE vom 28.11.2026
    /// (`fixtures/openaip/`, CC BY-NC 4.0), ohne Paketablage.
    fn app_over_germany() -> Arc<FlightDeck> {
        use std::io::Read as _;

        use ofd_navdata::{CalendarDate, NavData, NavStore, PackageSource, openaip};

        let export = |kind: &str| {
            let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
                "../../fixtures/openaip/de-2026-11-28/de_{kind}.json.gz"
            ));
            let mut text = String::new();
            flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
                .read_to_string(&mut text)
                .unwrap();
            text
        };
        let as_of = CalendarDate::new(2026, 11, 28).unwrap();
        let data = NavData {
            airspaces: openaip::airspaces(&export("asp"), as_of).unwrap().records,
            airports: openaip::airports(&export("apt"), as_of).unwrap().records,
            navaids: openaip::navaids(&export("nav"), as_of).unwrap().records,
            reporting_points: openaip::reporting_points(&export("rpp"), as_of)
                .unwrap()
                .records,
            ..NavData::default()
        };
        let status = DataStatus {
            region: "DE".to_owned(),
            version: "test".to_owned(),
            created: as_of,
            sources: vec![PackageSource {
                name: "openAIP".to_owned(),
                as_of,
                license: "CC BY-NC 4.0".to_owned(),
                attribution: "Daten: openAIP".to_owned(),
            }],
        };
        Arc::new(FlightDeck {
            core: Mutex::new(Core::with_store(
                NavStore::in_memory(&data).unwrap(),
                status,
            )),
            packages_dir: PathBuf::new(),
            staging_dir: PathBuf::new(),
            glyphs_dir: None,
            releases: Mutex::new(Vec::new()),
            local_offset_s: AtomicI32::new(NO_LOCAL_OFFSET),
        })
    }

    /// Womit das Navlog rechnen soll, wie es vor M7c ein einziger Aufruf
    /// war. Seit M7c entsteht daraus ein Flugzeug, das der offene Flug
    /// wählt; der Wind gehört zum Flug.
    #[derive(Clone)]
    struct PlanningInput {
        true_airspeed_kt: Option<f64>,
        wind_from_deg: Option<f64>,
        wind_speed_kt: Option<f64>,
        fuel_flow_lph: Option<f64>,
        reserve_min: f64,
    }

    fn set_planning(
        app: &FlightDeck,
        input: PlanningInput,
        unix_s: f64,
    ) -> Result<RouteView, AppError> {
        let aircraft = app.aircraft_create(
            AircraftInput {
                name: "Testflugzeug".to_owned(),
                registration: None,
                kind: None,
                cruise_speed: input.true_airspeed_kt,
                fuel_flow_lph: input.fuel_flow_lph,
                usable_fuel_l: None,
                reserve_min: input.reserve_min,
                speed_unit: SpeedUnitView::Knots,
                ..plain_aircraft()
            },
            unix_s,
        )?;
        app.flight_set_aircraft(Some(aircraft.id), unix_s)?;
        app.flight_set_wind(input.wind_from_deg, input.wind_speed_kt, unix_s)
    }

    /// PLN-001, PLN-002, FLT-001 und APT-001 durch die Brücke: suchen, die
    /// Route Schritt für Schritt bauen, das Navlog dazu und die Auskunft zu
    /// einem Flugplatz. Die Zahlen des Navlogs sind die der unabhängigen
    /// Rechnung in `fixtures/flight/navlog-de.json`.
    #[test]
    fn pln_002_planning_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;
        assert_eq!(app.route().unwrap().waypoints.len(), 0);

        let hits = app
            .search("edaz".to_owned(), None, None, 0.0, unix)
            .unwrap();
        assert_eq!(hits[0].title, "EDAZ");
        assert_eq!(
            hits[0].subtitle,
            "SCHOENHAGEN · Flugplatz mit IFR-Verfahren"
        );
        assert!(hits[0].is_airport);
        assert_eq!(hits[0].origin, "openAIP, Stand 28.11.2026");
        assert_eq!(hits[0].distance_nm, None);
        let schoenhagen = hits[0].key.clone();
        assert_eq!(schoenhagen.kind, "airport");
        assert_eq!(schoenhagen.source, "openaip");
        // Mit Bezugsort kommt die Entfernung dazu.
        let near = app
            .search("november".to_owned(), Some(52.35), Some(13.5), 0.0, unix)
            .unwrap();
        assert_eq!(near[0].title, "EDDB NOVEMBER");
        assert!((near[0].distance_nm.unwrap() - 5.7).abs() < 0.2);
        assert!(!near[0].is_airport);

        let route = app
            .route_append(WaypointInput::Record {
                key: schoenhagen.clone(),
            })
            .unwrap();
        assert_eq!((route.waypoints.len(), route.legs.len()), (1, 0));
        assert_eq!(route.data, None);
        let dresden = app
            .search("EDDC".to_owned(), None, None, 0.0, unix)
            .unwrap()[0]
            .key
            .clone();
        let route = app
            .route_append(WaypointInput::Record { key: dresden })
            .unwrap();
        assert_eq!(route.legs.len(), 1);
        assert_eq!(
            (route.legs[0].from.as_str(), route.legs[0].to.as_str()),
            ("EDAZ", "EDDC")
        );
        assert!((route.total_distance_nm - 68.155).abs() < 0.001);
        assert_eq!(route.navlog, None);
        assert_eq!(route.legs[0].ground_speed_kt, None);
        assert_eq!(route.target, Some(1));
        assert_eq!(route.airspaces.len(), 17);
        assert_eq!(
            route.data.as_deref(),
            Some("openAIP, Stand 28.11.2026 (Paket DE test)")
        );
        let rmz = route
            .airspaces
            .iter()
            .find(|airspace| airspace.name == "RMZ EDAZ")
            .unwrap();
        assert_eq!((rmz.kind.as_str(), rmz.lower.as_str()), ("RMZ", "GND"));
        assert_eq!(rmz.sections[0].entry_nm, None);
        assert!((rmz.sections[0].exit_nm.unwrap() - 3.0).abs() < 0.05);
        assert!(route.airspaces.iter().any(|airspace| airspace.wide_area));

        // Das Navlog: 100 kt, Wind 240/15, 20 l/h, 30 min Reserve.
        let planning = PlanningInput {
            true_airspeed_kt: Some(100.0),
            wind_from_deg: Some(240.0),
            wind_speed_kt: Some(15.0),
            fuel_flow_lph: Some(20.0),
            reserve_min: 30.0,
        };
        let route = set_planning(&app, planning.clone(), unix).unwrap();
        let leg = &route.legs[0];
        assert!((leg.true_course_deg - 160.544).abs() < 0.001);
        assert!((leg.wind_correction_deg.unwrap() - 8.480).abs() < 0.001);
        assert!((leg.true_heading_deg.unwrap() - 169.024).abs() < 0.001);
        assert!((leg.ground_speed_kt.unwrap() - 96.162).abs() < 0.001);
        assert!((leg.time_s.unwrap() - 2551.5).abs() < 0.1);
        assert!((leg.fuel_l.unwrap() - 14.175).abs() < 0.001);
        assert_eq!(leg.elapsed_s, leg.time_s);
        let turned = leg.true_course_deg - leg.magnetic_course_deg.unwrap();
        assert!((2.0..6.5).contains(&turned), "{turned}");
        let totals = route.navlog.unwrap();
        assert!((totals.time_s - 2551.5).abs() < 0.1);
        assert!((totals.required_fuel_l.unwrap() - 24.175).abs() < 0.001);
        assert_eq!(totals.reserve_min, 30.0);
        assert_eq!(route.navlog_problem, None);

        // Zu starker Wind: kein Navlog, aber der Grund.
        let storm = PlanningInput {
            true_airspeed_kt: Some(60.0),
            wind_speed_kt: Some(70.0),
            wind_from_deg: Some(250.0),
            ..planning.clone()
        };
        let route = set_planning(&app, storm, unix).unwrap();
        assert_eq!(route.navlog, None);
        assert!(route.navlog_problem.unwrap().contains("Seitenwind"));
        // Unbrauchbare Eingaben werden abgelehnt.
        let bad = PlanningInput {
            fuel_flow_lph: Some(0.0),
            ..planning.clone()
        };
        assert!(set_planning(&app, bad, unix).is_err());
        set_planning(&app, planning, unix).unwrap();

        // Ein Ort auf der Karte neben dem Funkfeuer Klasdorf rastet ein.
        let route = app
            .route_insert(
                1,
                WaypointInput::Near {
                    lat: 52.0215,
                    lon: 13.566,
                    radius_m: 1000.0,
                },
            )
            .unwrap();
        let names: Vec<&str> = route.waypoints.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["EDAZ", "KLF", "EDDC"]);
        assert_eq!(route.waypoints[1].kind, "navaid");
        assert_eq!(route.legs.len(), 2);
        assert!(route.legs[1].elapsed_s.unwrap() > route.legs[0].elapsed_s.unwrap());
        // Treffer für das Gummiband.
        assert_eq!(
            app.route_hit(52.01917, 13.56333, 500.0).unwrap(),
            Some(RouteHitView::Waypoint { index: 1 })
        );
        assert_eq!(app.route_hit(53.5, 10.0, 500.0).unwrap(), None);

        // Ersetzen, verschieben, umkehren, entfernen.
        let route = app
            .route_replace(
                1,
                WaypointInput::Position {
                    lat: 51.9,
                    lon: 13.3,
                },
            )
            .unwrap();
        assert_eq!(route.waypoints[1].kind, "position");
        assert_eq!(route.waypoints[1].key, None);
        let route = app.route_move(0, 2).unwrap();
        assert_eq!(route.waypoints[2].name, "EDAZ");
        let route = app.route_reverse().unwrap();
        assert_eq!(route.waypoints[0].name, "EDAZ");
        let route = app.route_remove(1).unwrap();
        assert_eq!(route.waypoints.len(), 2);
        assert!(app.route_remove(7).is_err());
        assert!(app.route_set_target(0).is_err());
        assert_eq!(app.route_set_target(1).unwrap().target, Some(1));

        // Sichern und wiederherstellen.
        let snapshot = app.route_snapshot().unwrap();
        assert_eq!(app.route_clear().unwrap().waypoints.len(), 0);
        assert_eq!(app.route_snapshot(), None);
        let restored = app.route_restore(snapshot).unwrap();
        assert_eq!(restored.waypoints.len(), 2);
        assert!(restored.notices.is_empty());
        assert!(app.route_restore("kaputt".to_owned()).is_err());

        // Flugplatzinfos.
        let field = app.airport(schoenhagen.clone()).unwrap();
        assert_eq!(field.icao.as_deref(), Some("EDAZ"));
        assert_eq!(field.kind, "Flugplatz mit IFR-Verfahren");
        assert!((field.elevation_m.unwrap() - 41.0).abs() < 1e-9);
        assert!((field.elevation_ft.unwrap() - 134.5).abs() < 0.1);
        assert_eq!(field.runways.len(), 2);
        let runway = &field.runways[0];
        assert_eq!(runway.designator, "07");
        assert_eq!(runway.heading_true_deg, Some(72.0));
        assert_eq!(
            (runway.length_m, runway.width_m),
            (Some(1510.0), Some(23.0))
        );
        assert_eq!(
            (runway.surface.as_str(), runway.status.as_str()),
            ("Asphalt", "")
        );
        assert_eq!(field.frequencies[0].frequency, "131.155 MHz");
        assert_eq!(field.frequencies[0].kind, "Info");
        assert!(field.frequencies[0].primary);
        assert_eq!(field.origin, "openAIP, Stand 28.11.2026");
        assert_eq!(field.key, schoenhagen);

        // Eine Bezeichnung, die es nicht gibt, ist ein Fehler in Klartext.
        let mut unknown = schoenhagen.clone();
        unknown.record_id = "gibt-es-nicht".to_owned();
        assert!(app.airport(unknown).is_err());
        let mut wrong_kind = schoenhagen;
        wrong_kind.kind = "wolke".to_owned();
        assert!(app.airport(wrong_kind.clone()).is_err());
        assert!(
            app.route_append(WaypointInput::Record { key: wrong_kind })
                .is_err()
        );
        assert!(
            app.route_append(WaypointInput::Position {
                lat: 95.0,
                lon: 0.0
            })
            .is_err()
        );
    }

    /// FLT-002 und FLT-005 durch die Brücke: die nächsten Flugplätze, mit
    /// zwei Aufrufen Direct-To zum nächsten, die Führung im Takt der Anzeige
    /// und der Weg zurück zur geplanten Route.
    #[test]
    fn flt_002_direct_to_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;
        // Ohne Position gibt es weder die Liste noch ein Direct-To.
        assert!(app.nearest_airports(0.5, unix).is_err());
        assert!(
            app.direct_to(
                WaypointInput::Position {
                    lat: 52.0,
                    lon: 13.0
                },
                0.5,
                unix
            )
            .is_err()
        );
        assert_eq!(app.frame(0.5, unix).unwrap().route, None);

        // Eine geplante Route, dann unterwegs westlich von Schönhagen.
        for code in ["EDAZ", "EDDC"] {
            let key = app.search(code.to_owned(), None, None, 0.0, unix).unwrap()[0]
                .key
                .clone();
            app.route_append(WaypointInput::Record { key }).unwrap();
        }
        let mut here = fix(1.0);
        here.lat = 52.2;
        here.lon = 13.0;
        app.report_position(here).unwrap();

        // Tipp 1: die Liste. Tipp 2: der erste Eintrag.
        let nearest = app.nearest_airports(1.2, unix + 1.2).unwrap();
        assert_eq!(nearest.len(), 15);
        let first = &nearest[0];
        assert_eq!(first.icao.as_deref(), Some("EDAZ"));
        assert!(
            (first.distance_nm - 5.9).abs() < 0.1,
            "{}",
            first.distance_nm
        );
        assert!((first.bearing_true_deg - 87.5).abs() < 1.0);
        let turned = first.bearing_true_deg - first.bearing_magnetic_deg.unwrap();
        assert!((2.0..6.5).contains(&turned));
        // 5,9 NM bei 99,9 kt: rund 3,5 Minuten.
        assert!((first.time_s.unwrap() - 212.0).abs() < 5.0);
        assert_eq!(first.longest_runway_m, Some(1510.0));
        assert_eq!(first.longest_runway_surface.as_deref(), Some("Asphalt"));
        assert_eq!(first.primary_frequency.as_deref(), Some("131.155 MHz"));
        assert!(
            nearest
                .windows(2)
                .all(|pair| pair[0].distance_nm <= pair[1].distance_nm)
        );

        let route = app
            .direct_to(
                WaypointInput::Record {
                    key: first.key.clone(),
                },
                1.2,
                unix + 1.2,
            )
            .unwrap();
        assert!(route.direct_to && route.can_resume);
        let names: Vec<&str> = route.waypoints.iter().map(|w| w.name.as_str()).collect();
        assert_eq!(names, ["Position", "EDAZ"]);
        assert_eq!(route.waypoints[0].kind, "ownship");

        // Die Führung steht im Takt der Anzeige.
        let frame = app.frame(1.5, unix + 1.5).unwrap();
        let guidance = frame.route.unwrap();
        assert!(guidance.direct_to && guidance.can_resume && guidance.target_is_last);
        assert_eq!(guidance.target_name, "EDAZ");
        assert!((guidance.distance_nm.unwrap() - 5.9).abs() < 0.1);
        assert!(guidance.bearing_magnetic_deg.is_some());
        assert!(guidance.time_s.is_some());
        assert_eq!(guidance.remaining_distance_nm, guidance.distance_nm);
        assert!(frame.overlay_geojson.contains("route-waypoint"));

        // Position verloren: keine Führung mehr, das Ziel bleibt genannt.
        let lost = app.frame(4.0, unix + 4.0).unwrap().route.unwrap();
        assert_eq!(lost.target_name, "EDAZ");
        assert_eq!((lost.distance_nm, lost.time_s), (None, None));

        // Zurück zur geplanten Route.
        let route = app.route_resume().unwrap();
        assert!(!route.direct_to && !route.can_resume);
        assert_eq!(route.waypoints.len(), 2);
        assert_eq!(route.waypoints[1].name, "EDDC");
        assert!(app.route_resume().is_err());
    }

    /// PLN-002: Ohne Navigationsdaten sagt jede Aktion des Planens, woran es
    /// liegt, statt nichts zu tun.
    #[test]
    fn pln_002_no_planning_without_navdata() {
        let app = app("planen-ohne-daten");
        let unix = 1_795_948_432.0;
        let here = WaypointInput::Position {
            lat: 52.0,
            lon: 13.0,
        };
        for result in [
            app.route_append(here.clone()).map(|_| ()),
            app.search("EDAZ".to_owned(), None, None, 0.0, unix)
                .map(|_| ()),
            app.route_restore(r#"{"format":1,"waypoints":[]}"#.to_owned())
                .map(|_| ()),
        ] {
            assert_eq!(
                result,
                Err(AppError::Failed(
                    "keine Navigationsdaten geladen".to_owned()
                ))
            );
        }
        // Der leere Stand und das Leeren gehen immer.
        assert_eq!(app.route().unwrap().waypoints.len(), 0);
        assert_eq!(app.route_clear().unwrap().legs.len(), 0);
        assert_eq!(app.route_snapshot(), None);
        assert_eq!(app.frame(0.0, unix).unwrap().route, None);
    }

    /// ALR-002, ALR-005, PLN-005 und PRF-001 durch die Brücke: die Warnung
    /// mit Stufe, Worten und Frequenz in jedem Takt, Bestätigen, Schwellen,
    /// QNH, geplante Flughöhe und das Profil.
    #[test]
    fn alr_002_warnings_and_profile_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;
        // 2572 m (50 s bei 100 kt) westlich der Kontrollzone Leipzig, Kurs
        // Ost, 2000 ft.
        let towards = |monotonic_s: f64| Fix {
            lat: 51.42,
            lon: 11.9845 - 2572.0 / 69_540.0,
            gnss_altitude_m: Some(609.6),
            track_true_deg: Some(90.0),
            ground_speed_mps: Some(100.0 * 1852.0 / 3600.0),
            horizontal_accuracy_m: 5.0,
            monotonic_s,
        };

        // Vor dem ersten Fix sagt der Takt, dass nicht überwacht wird.
        let frame = app.frame(0.5, unix).unwrap();
        assert_eq!(
            frame.alert_notice.as_deref(),
            Some("Keine Luftraumwarnung: keine Position")
        );
        assert!(frame.alerts.is_empty());
        assert_eq!(frame.alert_sounds, 0);
        assert_eq!(frame.qnh_hpa, None);

        app.report_position(towards(1.0)).unwrap();
        let frame = app.frame(1.0, unix + 1.0).unwrap();
        assert_eq!(frame.alert_notice, None);
        assert_eq!(frame.alert_sounds, 1);
        assert_eq!(frame.alerts.len(), 1);
        let alert = frame.alerts[0].clone();
        assert_eq!(alert.level, AlertLevelView::Warning);
        assert_eq!(alert.title, "CTR LEIPZIG");
        assert_eq!(alert.headline, "Einflug in 0:50 · 1,4 NM");
        assert_eq!(alert.detail, "Klasse D · GND bis 2500 ft AMSL");
        assert_eq!(
            alert.contact.as_deref(),
            Some("LEIPZIG TOWER SOUTH 121,105")
        );
        assert_eq!(alert.source, "openaip");
        assert!(alert.origin.contains("openAIP"));
        assert!(!alert.acknowledged);
        assert!(frame.overlay_geojson.contains("alert-airspace"));

        // Bestätigen mit der Kennung aus dem Takt.
        assert!(
            app.acknowledge_alert(alert.source.clone(), alert.record_id.clone())
                .unwrap()
        );
        assert!(
            !app.acknowledge_alert(alert.source, alert.record_id)
                .unwrap()
        );
        assert_eq!(app.acknowledge_all_alerts().unwrap(), 0);
        assert!(
            app.acknowledge_alert("wolke".to_owned(), "x".to_owned())
                .is_err()
        );
        let frame = app.frame(1.2, unix + 1.2).unwrap();
        assert!(frame.alerts[0].acknowledged);
        assert_eq!(frame.alert_sounds, 1);

        // Die Schwellen lassen sich lesen und setzen; Unsinn wird abgelehnt.
        let settings = app.alert_settings();
        assert_eq!(
            (settings.notice_s, settings.caution_s, settings.warning_s),
            (180.0, 120.0, 60.0)
        );
        assert!((settings.vertical_margin_ft - 200.0).abs() < 1e-9);
        let wider = AlertSettingsView {
            notice_s: 300.0,
            caution_s: 150.0,
            warning_s: 45.0,
            vertical_margin_ft: 500.0,
        };
        app.set_alert_settings(wider).unwrap();
        assert_eq!(app.alert_settings(), wider);
        let unordered = AlertSettingsView {
            warning_s: 200.0,
            ..wider
        };
        assert!(app.set_alert_settings(unordered).is_err());
        assert_eq!(app.alert_settings(), wider);

        // QNH und geplante Flughöhe: Die Route kommt neu beurteilt zurück.
        let here = |code: &str| {
            let hits = app.search(code.to_owned(), None, None, 0.0, unix).unwrap();
            WaypointInput::Record {
                key: hits[0].key.clone(),
            }
        };
        app.route_append(here("EDAZ")).unwrap();
        let route = app.route_append(here("EDDC")).unwrap();
        assert_eq!(route.cruise_ft, None);
        assert!(
            route
                .airspaces
                .iter()
                .all(|airspace| airspace.altitude.is_none())
        );
        let route = app.set_planned_altitude(Some(3000.0)).unwrap();
        assert_eq!(route.cruise_ft, Some(3000.0));
        assert_eq!(route.qnh_hpa, None);
        // Ohne Geländepaket sagt die Route nichts über das Gelände.
        assert_eq!(route.terrain, None);
        let zone = route
            .airspaces
            .iter()
            .find(|airspace| airspace.name == "CTR DRESDEN")
            .unwrap();
        assert_eq!(zone.altitude, Some(AltitudeFitView::ClimbOrDescent));
        assert_eq!(
            zone.altitude_text.as_deref(),
            Some("im Steig- oder Sinkflug möglich")
        );
        assert_eq!(zone.alert_level, Some(AlertLevelView::Warning));
        let tmz = route
            .airspaces
            .iter()
            .find(|airspace| airspace.name == "TMZ-EDDC")
            .unwrap();
        assert_eq!(tmz.altitude, Some(AltitudeFitView::Below));
        assert_eq!(tmz.alert_level, Some(AlertLevelView::Caution));
        // PHASE-007: Die Frequenz am Luftraum steht in der Liste der Route
        // und in „Was ist hier“.
        assert_eq!(tmz.frequencies, ["MUENCHEN RADAR 125,875"]);
        assert!(zone.frequencies.is_empty());
        let here = app
            .inspect(52.2036, 13.1586, 500.0, 1.25, unix + 1.25)
            .unwrap();
        let fis = here
            .airspaces
            .iter()
            .find(|airspace| airspace.kind == "FIS-Sektor")
            .unwrap();
        assert_eq!(fis.frequencies, ["LANGEN INFORMATION 132,650"]);
        app.clear_inspection().unwrap();
        let fir = route
            .airspaces
            .iter()
            .find(|airspace| airspace.kind == "FIR")
            .unwrap();
        assert_eq!(fir.alert_level, None);
        let route = app.set_qnh(Some(1013.25)).unwrap();
        assert_eq!(route.qnh_hpa, Some(1013.25));
        let tmz = route
            .airspaces
            .iter()
            .find(|airspace| airspace.name == "TMZ-EDDC")
            .unwrap();
        assert_eq!(
            tmz.altitude_text.as_deref(),
            Some("Untergrenze 4500 ft über der Flughöhe")
        );
        assert_eq!(app.frame(1.3, unix + 1.3).unwrap().qnh_hpa, Some(1013.25));
        assert!(app.set_qnh(Some(29.92)).is_err());
        assert!(app.set_planned_altitude(Some(f64::NAN)).is_err());

        // Das Profil der ganzen Route.
        let profile = app.profile(1.4, unix + 1.4, 120, 30.0, true).unwrap();
        assert_eq!(profile.kind, ProfileKindView::Route);
        assert!((profile.length_nm - 68.2).abs() < 0.05);
        assert_eq!(profile.cruise_ft, Some(3000.0));
        assert_eq!(profile.own_altitude_ft, None);
        assert_eq!(profile.waypoints.len(), 2);
        assert_eq!(profile.waypoints[1].name, "EDDC");
        // Ohne Geländepaket gibt es kein Gelände, die RMZ Schönhagen (bis
        // 1000 ft über Grund) lässt sich nicht zeichnen, und das Profil sagt
        // beides.
        assert!(profile.terrain.is_empty());
        assert_eq!(
            profile.notes,
            [
                "Kein Geländepaket geladen: Profil ohne Gelände",
                "Lufträume mit Grenzen über Grund sind ohne Geländedaten unvollständig"
            ]
        );
        assert!(
            profile
                .airspaces
                .iter()
                .all(|airspace| airspace.title != "RMZ EDAZ")
        );
        assert_eq!(profile.clearance_ft, None);
        assert!(!profile.lowest.is_empty());
        let zone = profile
            .airspaces
            .iter()
            .find(|airspace| airspace.title == "CTR DRESDEN")
            .unwrap();
        assert_eq!(zone.level, AlertLevelView::Warning);
        assert_eq!(zone.limits, "GND bis 2500 ft AMSL");
        assert_eq!(zone.boxes.len(), 1);
        assert_eq!(zone.boxes[0].lower_ft, None);
        assert_eq!(zone.boxes[0].upper_ft, Some(2500.0));
        assert!((zone.boxes[0].to_nm - profile.length_nm).abs() < 1e-6);
        assert_eq!(zone.altitude, Some(AltitudeFitView::ClimbOrDescent));
        // Die TMZ ab FL75 steht mit QNH 1013 auf 7500 ft.
        let tmz = profile
            .airspaces
            .iter()
            .find(|airspace| airspace.title == "TMZ-EDDC")
            .unwrap();
        assert!((tmz.boxes[0].lower_ft.unwrap() - 7500.0).abs() < 1e-6);
        assert!(profile.data.contains("openAIP"));

        // Im Flug beginnt das Profil an der eigenen Position.
        app.report_position(towards(2.0)).unwrap();
        let ahead = app.profile(2.0, unix + 2.0, 120, 20.0, false).unwrap();
        assert_eq!(ahead.kind, ProfileKindView::RouteAhead);
        assert!((ahead.own_altitude_ft.unwrap() - 2000.0).abs() < 1e-6);
        assert!((ahead.length_nm - 20.0).abs() < 1e-3);
        assert!(app.profile(2.0, unix + 2.0, 120, f64::NAN, false).is_err());
    }

    /// PHASE-001, PHASE-002, PHASE-006 und PHASE-009 durch die Brücke: Der
    /// Bereich steht in jedem Takt, wechselt beim Losrollen von selbst und
    /// sonst über `set_phase`, verlangt in Bewegung eine Bestätigung und
    /// übersteht einen Neustart.
    #[test]
    fn phase_001_phases_through_the_bridge() {
        let app = app("bereiche");
        let unix = 1_795_948_432.0;
        let frame = app.frame(0.0, unix).unwrap();
        assert_eq!(frame.phase.phase, PhaseKind::Plan);
        assert_eq!(frame.phase.label, "Planung");
        assert!(frame.phase.content.route_editing && frame.phase.content.data_and_settings);
        assert!(!frame.phase.content.data_bar && !frame.phase.content.position_notice);
        assert!(!frame.phase.moving && !frame.phase.offer_end);
        assert_eq!(frame.phase.flight, None);
        assert_eq!(frame.next_zone, None);

        // Von Hand, im Stand ohne Bestätigung.
        assert!(
            app.set_phase(PhaseKind::Fly, false, 1.0, unix + 1.0)
                .unwrap()
        );
        let frame = app.frame(1.0, unix + 1.0).unwrap();
        assert_eq!(frame.phase.label, "Flug");
        assert!(frame.phase.content.data_bar && frame.phase.content.next_zone);
        assert!(!frame.phase.content.planning_inputs);
        assert!(
            app.set_phase(PhaseKind::Plan, false, 2.0, unix + 2.0)
                .unwrap()
        );

        // Fixe mit 100 kt nach Osten: nach fünf Sekunden Fliegen.
        let mut moving = fix(0.0);
        for second in 3..=20 {
            let time = f64::from(second);
            moving.lon += 51.4 / 68_000.0;
            moving.monotonic_s = time;
            app.frame(time, unix + time).unwrap();
            app.report_position(moving.clone()).unwrap();
        }
        let frame = app.frame(20.0, unix + 20.0).unwrap();
        assert_eq!(frame.phase.phase, PhaseKind::Fly);
        assert!(frame.phase.moving);
        let flight = frame.phase.flight.clone().unwrap();
        assert!(flight.airborne && !flight.simulated);
        assert_eq!(flight.off_block.as_deref(), Some("10:33 UTC"));
        assert!(flight.flight_time_s > 10.0 && flight.flown_nm > 0.3);
        assert_eq!(flight.ended, None);

        // In Bewegung nur mit Bestätigung.
        assert!(
            !app.set_phase(PhaseKind::Plan, false, 20.5, unix + 20.5)
                .unwrap()
        );
        assert_eq!(
            app.frame(20.5, unix + 20.5).unwrap().phase.phase,
            PhaseKind::Fly
        );

        // Der Stand übersteht einen Neustart im Flug.
        let snapshot = app.session_snapshot(20.5, unix + 20.5).unwrap().unwrap();
        let restarted = self::app("bereiche-neu");
        restarted
            .restore_session(snapshot, 0.0, unix + 80.0)
            .unwrap();
        let frame = restarted.frame(0.5, unix + 80.5).unwrap();
        assert_eq!(frame.phase.phase, PhaseKind::Fly);
        let resumed = frame.phase.flight.unwrap();
        assert!(resumed.airborne);
        assert!(resumed.flight_time_s > flight.flight_time_s + 55.0);
        assert!(
            restarted
                .restore_session("kaputt".to_owned(), 1.0, unix)
                .is_err()
        );

        // „Flug beenden“ mit Bestätigung: Der Flug steht danach da.
        assert!(
            app.set_phase(PhaseKind::Debrief, true, 21.0, unix + 21.0)
                .unwrap()
        );
        let frame = app.frame(21.0, unix + 21.0).unwrap();
        assert_eq!(frame.phase.label, "Nachbereitung");
        assert!(frame.phase.content.flight_summary);
        assert_eq!(frame.phase.flight, None);
        let summary = frame.phase.last_flight.unwrap();
        assert_eq!(summary.ended.as_deref(), Some("29.11.2026, 10:34 UTC"));
        assert!(!summary.airborne);
    }

    /// PHASE-008 und SIM-002 durch die Brücke: Die Zeile „Nächste Zone“
    /// steht mit Rufname, Frequenz und Herkunft im Takt, und die Simulation
    /// eines ganzen Flugs beginnt im Stand.
    #[test]
    fn phase_008_next_zone_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;
        // 20 km westlich der Kontrollzone Leipzig mit Kurs Ost in 2000 ft.
        let towards = Fix {
            lat: 51.42,
            lon: 11.9845 - 20_000.0 / 69_540.0,
            gnss_altitude_m: Some(609.6),
            track_true_deg: Some(90.0),
            ground_speed_mps: Some(51.444),
            horizontal_accuracy_m: 5.0,
            monotonic_s: 1.0,
        };
        app.frame(1.0, unix + 1.0).unwrap();
        app.report_position(towards).unwrap();
        let zone = app.frame(1.0, unix + 1.0).unwrap().next_zone.unwrap();
        assert_eq!(zone.kind, NextZoneKind::Ahead);
        assert_eq!(zone.headline, "CTR LEIPZIG in 6 min");
        assert_eq!(zone.contact.as_deref(), Some("LEIPZIG TOWER SOUTH 121,105"));
        assert!(zone.has_frequency);
        assert_eq!(zone.origin.as_deref(), Some("openAIP, Stand 28.11.2026"));

        // Vor dem Luftraum C über Frankfurt nennen die Daten keine Frequenz.
        let frankfurt = Fix {
            lat: 50.0,
            lon: 8.0,
            gnss_altitude_m: Some(762.0),
            track_true_deg: Some(90.0),
            ground_speed_mps: Some(51.444),
            horizontal_accuracy_m: 5.0,
            monotonic_s: 10.0,
        };
        app.report_position(frankfurt).unwrap();
        let zone = app.frame(10.0, unix + 10.0).unwrap().next_zone.unwrap();
        assert_eq!(zone.headline, "Luftraum C FRANKFURT in 3 min");
        assert_eq!(zone.contact.as_deref(), Some("Frequenz nicht in den Daten"));
        assert!(!zone.has_frequency);
        assert_eq!(zone.origin.as_deref(), Some("openAIP, Stand 28.11.2026"));

        // Ein ganzer Flug ohne Route: die Platzrunde in Schönhagen, zuerst
        // im Stand in der RMZ.
        app.simulate_flight(20.0).unwrap();
        let frame = app.frame(22.0, unix + 22.0).unwrap();
        assert!(frame.simulating);
        let ownship = frame.ownship.unwrap();
        assert!(ownship.simulated);
        assert_eq!(ownship.ground_speed_kt, Some(0.0));
        assert_eq!(frame.phase.phase, PhaseKind::Plan);
        let zone = frame.next_zone.unwrap();
        assert_eq!(zone.kind, NextZoneKind::Inside);
        assert_eq!(zone.headline, "In RMZ EDAZ");
        assert_eq!(
            zone.contact.as_deref(),
            Some("SCHOENHAGEN INFORMATION 131,155")
        );
        // Eine Minute später rollt und fliegt sie; die App ist im Bereich
        // Fliegen, und der Flug ist als simuliert gekennzeichnet.
        let mut frame = app.frame(22.0, unix + 22.0).unwrap();
        for tenth in 221..=900 {
            let time = f64::from(tenth) / 10.0;
            frame = app.frame(time, unix + time).unwrap();
        }
        assert_eq!(frame.phase.phase, PhaseKind::Fly);
        let flight = frame.phase.flight.unwrap();
        assert!(flight.simulated && flight.airborne);
        assert_eq!(flight.takeoffs, 1);
        // Ein simulierter Flug wird nicht gesichert.
        assert_eq!(app.session_snapshot(90.0, unix + 90.0).unwrap(), None);
        app.set_simulation(false, 91.0).unwrap();
        assert_eq!(app.frame(91.0, unix + 91.0).unwrap().phase.flight, None);
    }

    /// Hängt den Flugplatz mit der Ortskennung `code` an die Route an, wie
    /// die App es über die Suche tut.
    /// UX-041 durch die Brücke: Die Skizze eines Flugplatzes kommt fertig
    /// aus dem Kern (Pisten, Wind mit Quelle und Alter, die Piste gegen den
    /// Wind), das Blatt zum Zielplatz öffnet sich in der Simulation kurz
    /// vor dem Ziel von selbst und niedrig, und der Schalter stellt das ab.
    #[test]
    fn ux_041_destination_through_the_bridge() {
        let app = app_over_germany();
        let metar = fixture("wx/aviationweather-2026-12-01/metar.txt");
        app.weather_ingest("metar".to_owned(), metar, 0.0, WX_UNIX)
            .unwrap();
        let key = |code: &str| {
            app.search(code.to_owned(), None, None, 0.0, WX_UNIX)
                .unwrap()[0]
                .key
                .clone()
        };

        // EDDB: zwei parallele Pisten, Wind vom Platz.
        let berlin = app
            .airfield_sketch(key("EDDB"), 1.0, WX_UNIX + 1.0)
            .unwrap();
        let names: Vec<&str> = berlin.strips.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["06R/24L", "06L/24R"]);
        assert_eq!(berlin.strips[0].line, "06R/24L · 4000 × 60 m · Beton");
        assert_eq!(berlin.strips[0].surface, SketchSurfaceKind::Paved);
        assert_eq!(berlin.strips[0].width_m, Some(60.0));
        assert!(!berlin.strips[0].closed && !berlin.strips[0].length_assumed);
        // Die Zeichnung passt in den Kreis um die Mitte.
        assert!(berlin.reach_m > 2000.0);
        for strip in &berlin.strips {
            for point in [strip.from, strip.to] {
                assert!(point.east_m.hypot(point.north_m) <= berlin.reach_m + 0.01);
            }
            assert_eq!(strip.ends.len(), 2);
            assert_eq!(strip.ends[0].threshold, strip.from);
            assert_eq!(strip.ends[1].threshold, strip.to);
        }
        let wind = berlin.wind.as_ref().unwrap();
        assert_eq!(wind.text, "Wind aus 170° mit 7 kt");
        assert_eq!(wind.from_true_deg, Some(170.0));
        assert_eq!(
            wind.source,
            "METAR EDDB · 15 min alt · aviationweather.gov (NOAA/NWS)"
        );
        assert_eq!(wind.elsewhere, None);
        let into = berlin.into_wind.as_ref().unwrap();
        assert_eq!(into.title, "Pisten 24L und 24R liegen gegen den Wind");
        assert_eq!(into.components, "Gegenwind 2 kt, Seitenwind 7 kt von links");
        assert_eq!(into.gust, None);
        let highlighted: Vec<&str> = berlin
            .strips
            .iter()
            .flat_map(|strip| &strip.ends)
            .filter(|end| end.into_wind)
            .map(|end| end.designator.as_str())
            .collect();
        assert_eq!(highlighted, ["24L", "24R"]);
        assert_eq!(
            berlin.strips[0].ends[1].wind.as_deref(),
            Some("Gegenwind 2 kt, Seitenwind 7 kt von links")
        );
        assert_eq!(berlin.runway_source, "Pisten: openAIP, Stand 28.11.2026");
        assert_eq!(
            berlin.caveat.as_deref(),
            Some("Skizze aus Pistendaten, keine Anflugkarte")
        );
        assert_eq!(
            berlin.authority,
            "Maßgeblich sind das Luftfahrthandbuch (AIP) und die Sichtanflugkarte"
        );
        assert_eq!(
            berlin.hints,
            ["Wo die Pisten zueinander liegen, steht nicht in den Daten"]
        );
        assert_eq!((&berlin.missing, &berlin.doubt), (&None, &None));

        // Schönhagen hat keine eigene Meldung: Der Wind stammt aus Berlin,
        // und das steht da.
        let field = app
            .airfield_sketch(key("EDAZ"), 1.0, WX_UNIX + 1.0)
            .unwrap();
        assert_eq!(
            field.wind.as_ref().unwrap().elsewhere.as_deref(),
            Some("Wind nicht vom Platz: EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt")
        );
        // Uslar: Bezeichnung und Richtung passen nicht zusammen.
        let uslar = app
            .airfield_sketch(key("EDVD"), 1.0, WX_UNIX + 1.0)
            .unwrap();
        assert!(uslar.doubt.is_some() && uslar.into_wind.is_none());
        assert_eq!(
            uslar.into_wind_missing.as_deref(),
            Some("Keine Piste gegen den Wind genannt: Die Richtung ist fraglich")
        );
        // Zwei Stunden später ist die Meldung veraltet: kein Wind.
        let later = app
            .airfield_sketch(key("EDAZ"), 7200.0, WX_UNIX + 7200.0)
            .unwrap();
        assert_eq!(later.wind, None);
        assert_eq!(
            later.wind_missing.as_deref(),
            Some("Kein Wind: Die Meldung von EDDB ist veraltet (2 h 15 min alt)")
        );
        assert_eq!(later.strips.len(), 1);

        // Der Schalter.
        let setting = app.arrival_sheet_setting();
        assert!(setting.automatic && app.arrival_sheet_automatic());
        assert_eq!(setting.header, "Zielplatz");
        assert_eq!(setting.label, "Zielplatz vor der Ankunft von selbst öffnen");
        assert!(
            setting
                .note
                .starts_with("Im Flug öffnet sich 10 NM oder 5 Minuten vor")
        );
        app.set_arrival_sheet_automatic(false).unwrap();
        assert!(!app.arrival_sheet_setting().automatic);
        app.set_arrival_sheet_automatic(true).unwrap();

        // In der Simulation von Schönhagen nach Strausberg öffnet sich das
        // Blatt zu Strausberg von selbst, niedrig, und nur einmal.
        for code in ["EDAZ", "EDAY"] {
            append_airport(&app, code);
        }
        app.set_plan_step(PlanStepKind::Briefing).unwrap();
        assert!(app.start_simulation(0.0, WX_UNIX).unwrap());
        let goal = SheetRef::Airport { key: key("EDAY") };
        let mut opened = 0;
        let mut closed = false;
        for second in 1..=2400 {
            let time = f64::from(second);
            let frame = app.frame(time, WX_UNIX + time).unwrap();
            assert!(
                frame
                    .messages
                    .iter()
                    .all(|message| message.kind != MessageKindView::Arrival
                        && !matches!(message.action, MessageActionView::OpenAirport { .. }))
            );
            let Some(sheet) = frame.sheet else {
                continue;
            };
            assert!(!closed, "nach dem Schließen wieder offen");
            assert_eq!(sheet.sheet, goal);
            assert_eq!(sheet.height, SheetHeightKind::Low);
            assert_eq!(sheet.title, "EDAY  STRAUSBERG");
            assert!(frame.simulating && frame.phase.phase == PhaseKind::Fly);
            opened += 1;
            // Zehn Sekunden steht es da, dann schließt der Pilot es.
            if opened == 10 {
                app.close_sheets().unwrap();
                closed = true;
            }
        }
        assert_eq!(opened, 10);
    }

    fn append_airport(app: &FlightDeck, code: &str) {
        let key = app
            .search(code.to_owned(), None, None, 0.0, 1_795_948_432.0)
            .unwrap()[0]
            .key
            .clone();
        app.route_append(WaypointInput::Record { key }).unwrap();
    }

    /// UX-030 und UX-031 durch die Brücke: welches Blatt offen ist und in
    /// welcher Höhe, steht im Takt der Anzeige; im Flug lässt sich ein
    /// Wegpunkt entfernen, voraus einfügen und direkt anfliegen, und
    /// „Rückgängig“ stellt die Route wieder her.
    #[test]
    fn ux_030_ux_031_sheets_and_route_changes_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;
        for code in ["EDAZ", "EDAK", "EDDC"] {
            append_airport(&app, code);
        }
        let frame = app.frame(0.0, unix).unwrap();
        assert_eq!(frame.sheet, None);
        assert_eq!(frame.route_changes, None);
        assert!(!frame.phase.content.route_changes);
        // In der Planung steht das Navlog auf der Seite Planung.
        assert!(app.open_sheet(SheetRef::Navlog).is_err());

        app.set_phase(PhaseKind::Fly, true, 0.5, unix + 0.5)
            .unwrap();
        app.report_position(fix(1.0)).unwrap();
        app.open_sheet(SheetRef::Navlog).unwrap();
        let frame = app.frame(1.1, unix + 1.1).unwrap();
        assert!(frame.phase.content.route_changes);
        let sheet = frame.sheet.unwrap();
        assert_eq!(sheet.sheet, SheetRef::Navlog);
        assert_eq!(
            (sheet.title.as_str(), sheet.subtitle.as_str()),
            ("Navlog", "EDAZ → EDDC")
        );
        assert_eq!(sheet.height, SheetHeightKind::Half);
        assert_eq!(
            (sheet.higher, sheet.lower),
            (Some(SheetHeightKind::High), Some(SheetHeightKind::Low))
        );
        assert!(!sheet.has_back && sheet.fraction < 0.5);
        // Neben der Karte, im Querformat, steht es höher.
        assert!(sheet.fraction_beside_map > sheet.fraction);
        // Über dem Blatt bleibt eine Luftraummeldung stehen, und das Blatt
        // macht ihr Platz: zwei Felder für eine Warnung und die Zeile mit
        // den übrigen.
        let space = SheetSpaceView {
            height: 796.0,
            above: 90.0,
            between: 12.0,
            field: 90.0,
            wanted: 574.0,
            least: 94.0,
            limit: None,
        };
        let room = sheet_room(space, vec![false, true, false]);
        assert_eq!((room.height, room.capacity), (514.0, 2));
        let fit = message_fit_over_sheet(vec![2, 11, 13], vec![false, true, false], room.capacity);
        assert_eq!(fit.shown, [1]);
        assert_eq!(fit.rest_title.as_deref(), Some("2 weitere Meldungen"));
        assert_eq!(fit.top_hidden, Some(0));
        let changes = frame.route_changes.unwrap();
        assert!(changes.insert && changes.undo.is_none());
        assert_eq!(
            changes
                .waypoints
                .iter()
                .map(|offer| (offer.direct, offer.remove))
                .collect::<Vec<_>>(),
            [(true, false), (true, true), (true, true)]
        );

        // Die Höhe hält der Kern; die höchste lässt oben Platz.
        app.set_sheet_height(SheetHeightKind::High).unwrap();
        let sheet = app.frame(1.2, unix + 1.2).unwrap().sheet.unwrap();
        assert_eq!((sheet.height, sheet.higher), (SheetHeightKind::High, None));
        assert!(sheet.fraction < 0.5);

        // Entfernen und „Rückgängig“.
        let planned = app.route().unwrap();
        let shorter = app.route_remove(1).unwrap();
        assert_eq!(shorter.waypoints.len(), 2);
        let frame = app.frame(1.3, unix + 1.3).unwrap();
        assert_eq!(
            frame.route_changes.as_ref().unwrap().undo.as_deref(),
            Some("EDAK entfernt")
        );
        // Im offenen Navlog steht „Rückgängig“ schon da; die Meldung kommt,
        // wenn das Blatt zu ist.
        let change = |frame: &Frame| {
            frame
                .messages
                .iter()
                .find(|message| message.kind == MessageKindView::RouteChange)
                .cloned()
        };
        assert_eq!(change(&frame), None);
        app.close_sheets().unwrap();
        let frame = app.frame(1.4, unix + 1.4).unwrap();
        assert_eq!(frame.sheet, None);
        let message = change(&frame).unwrap();
        assert_eq!(message.action, MessageActionView::UndoRouteChange);
        assert_eq!(message.action_label.as_deref(), Some("Rückgängig"));
        assert_eq!(app.route_undo().unwrap(), planned);
        assert!(app.route_undo().is_err());

        // Voraus einfügen: Lüsse gehört an den Anfang der Route.
        let key = app
            .search("EDOJ".to_owned(), None, None, 1.5, unix)
            .unwrap()[0]
            .key
            .clone();
        let longer = app
            .route_insert_ahead(WaypointInput::Record { key: key.clone() }, 1.5, unix + 1.5)
            .unwrap();
        assert_eq!(
            longer
                .waypoints
                .iter()
                .map(|waypoint| waypoint.name.as_str())
                .collect::<Vec<_>>(),
            ["EDAZ", "EDOJ", "EDAK", "EDDC"]
        );
        assert_eq!(app.route_undo().unwrap(), planned);

        // Ein Flugplatz über den nächsten Flugplätzen, „Was ist hier“ über
        // dem Navlog.
        app.open_sheet(SheetRef::Nearest).unwrap();
        app.open_sheet(SheetRef::Airport { key }).unwrap();
        let sheet = app.frame(1.6, unix + 1.6).unwrap().sheet.unwrap();
        assert!(sheet.title.starts_with("EDOJ"), "{}", sheet.title);
        assert!(sheet.has_back);
        app.sheet_back().unwrap();
        assert_eq!(
            app.frame(1.7, unix + 1.7).unwrap().sheet.unwrap().sheet,
            SheetRef::Nearest
        );
        app.open_sheet(SheetRef::Navlog).unwrap();
        app.inspect(52.2034, 13.1564, 800.0, 1.8, unix + 1.8)
            .unwrap();
        let sheet = app.frame(1.9, unix + 1.9).unwrap().sheet.unwrap();
        assert_eq!(sheet.sheet, SheetRef::Inspection);
        assert_eq!(sheet.subtitle, "52,2034° N  13,1564° O");
        assert_eq!(sheet.height, SheetHeightKind::Low);
        app.clear_inspection().unwrap();
        assert_eq!(
            app.frame(2.0, unix + 2.0).unwrap().sheet.unwrap().sheet,
            SheetRef::Navlog
        );

        // Die Wörter kommen aus dem Kern.
        let words = words();
        assert_eq!(
            (
                words.close.as_str(),
                words.route_changed.as_str(),
                words.undo.as_str(),
                words.direct_to.as_str(),
                words.remove.as_str(),
                words.insert.as_str()
            ),
            (
                "Schließen",
                "Route geändert",
                "Rückgängig",
                "Direct-To",
                "Entfernen",
                "Einfügen"
            )
        );
    }

    /// UX-040 durch die Brücke: „Simulieren“ steht im Briefing, startet die
    /// Simulation im Bereich Flug, die App sieht in jedem Takt den Rahmen
    /// und die Meldung mit ihren Knöpfen, „Anhalten“ hält das Flugzeug,
    /// „Beenden“ führt in die Planung, und der Flug steht als simuliert im
    /// Logbuch. Die Einstellungen haben keinen Abschnitt dazu mehr.
    #[test]
    fn ux_040_simulation_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;
        for code in ["EDAZ", "EDAK", "EDDC"] {
            append_airport(&app, code);
        }
        // Der Knopf steht nur im Briefing.
        app.set_plan_step(PlanStepKind::Route).unwrap();
        assert_eq!(app.plan_page(unix).unwrap().simulate_label, None);
        app.set_plan_step(PlanStepKind::Briefing).unwrap();
        let page = app.plan_page(unix).unwrap();
        assert_eq!(page.simulate_label.as_deref(), Some("Simulieren"));
        assert_eq!(page.primary_label, "Flug starten");
        let frame = app.frame(0.0, unix).unwrap();
        assert!(!frame.simulating && frame.simulation.is_none());

        assert!(app.start_simulation(0.0, unix).unwrap());
        assert!(!app.start_simulation(0.5, unix + 0.5).unwrap());
        let frame = app.frame(1.0, unix + 1.0).unwrap();
        assert_eq!(frame.phase.phase, PhaseKind::Fly);
        assert!(frame.simulating && frame.ownship.as_ref().unwrap().simulated);
        let simulation = frame.simulation.clone().unwrap();
        assert!(!simulation.paused);
        assert_eq!(simulation.title, "Simulation");
        assert_eq!(simulation.detail, "Die Position ist nicht echt");
        let message = frame
            .messages
            .iter()
            .find(|message| message.kind == MessageKindView::Simulation)
            .unwrap();
        assert_eq!(message.action, MessageActionView::PauseSimulation);
        assert_eq!(message.action_label.as_deref(), Some("Anhalten"));
        assert_eq!(message.second_action, MessageActionView::EndSimulation);
        assert_eq!(message.second_label.as_deref(), Some("Beenden"));
        // Die anderen Meldungen haben keinen zweiten Knopf.
        assert!(
            frame
                .messages
                .iter()
                .filter(|message| message.kind != MessageKindView::Simulation)
                .all(|message| message.second_label.is_none()
                    && message.second_action == MessageActionView::None)
        );
        assert_eq!(app.plan_page(unix + 1.0).unwrap().simulate_label, None);

        // Bis in die Luft, dann anhalten: Das Flugzeug bleibt, wo es ist.
        let mut frame = frame;
        for tenth in 11..=900 {
            let time = f64::from(tenth) / 10.0;
            frame = app.frame(time, unix + time).unwrap();
            assert!(frame.simulation.is_some());
        }
        assert!(frame.phase.flight.as_ref().unwrap().airborne);
        assert!(app.pause_simulation(90.0).unwrap());
        assert!(!app.pause_simulation(90.5).unwrap());
        let held = app.frame(91.0, unix + 91.0).unwrap();
        let later = app.frame(120.0, unix + 120.0).unwrap();
        let simulation = later.simulation.clone().unwrap();
        assert!(simulation.paused);
        assert_eq!(simulation.title, "Simulation angehalten");
        let (before, after) = (held.ownship.unwrap(), later.ownship.unwrap());
        assert_eq!((before.lat, before.lon), (after.lat, after.lon));
        let message = later
            .messages
            .iter()
            .find(|message| message.kind == MessageKindView::Simulation)
            .unwrap();
        assert_eq!(message.title, "Simulation angehalten");
        assert_eq!(message.action, MessageActionView::ResumeSimulation);
        assert_eq!(message.action_label.as_deref(), Some("Fortsetzen"));
        assert!(app.resume_simulation(120.0).unwrap());
        assert!(!app.resume_simulation(120.5).unwrap());
        let moved = app.frame(125.0, unix + 125.0).unwrap();
        assert!(!moved.simulation.unwrap().paused);
        let after = moved.ownship.unwrap();
        assert_ne!((before.lat, before.lon), (after.lat, after.lon));

        // Über einem Blatt bleibt der Rahmen; „Beenden“ schließt das Blatt
        // und führt in die Planung auf das Briefing.
        app.open_sheet(SheetRef::Navlog).unwrap();
        let frame = app.frame(126.0, unix + 126.0).unwrap();
        assert!(frame.sheet.is_some() && frame.simulation.is_some());
        assert!(app.end_simulation(127.0, unix + 127.0).unwrap());
        assert!(!app.end_simulation(127.5, unix + 127.5).unwrap());
        let frame = app.frame(128.0, unix + 128.0).unwrap();
        assert_eq!(frame.phase.phase, PhaseKind::Plan);
        assert!(!frame.simulating && frame.simulation.is_none());
        assert!(frame.sheet.is_none() && frame.ownship.is_none());
        assert!(
            frame
                .messages
                .iter()
                .all(|message| message.kind != MessageKindView::Simulation)
        );
        let page = app.plan_page(unix + 128.0).unwrap();
        assert_eq!(page.step, PlanStepKind::Briefing);
        assert_eq!(page.simulate_label.as_deref(), Some("Simulieren"));
        let book = app.logbook().unwrap();
        assert_eq!(book.entries.len(), 1);
        assert!(book.entries[0].simulated);
        assert_eq!(book.flights, 0);

        // Die Einstellungen kennen den Abschnitt nicht mehr.
        let sections = settings_sections();
        assert_eq!(sections.len(), 6);
        assert!(
            sections
                .iter()
                .all(|section| !section.title.contains("Simulation"))
        );
    }

    /// UX-020 und UX-021 durch die Brücke: die offenen Seiten mit Kopf und
    /// Hauptaktion im Takt der Anzeige, was die Zeilen der Listen anbieten,
    /// die Abschnitte der Einstellungen und die Seite Nachbereitung.
    #[test]
    fn ux_021_pages_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;
        let frame = app.frame(0.0, unix).unwrap();
        assert!(frame.pages.is_empty());
        // Die App öffnet mit der Karte, in jedem Bereich (UX-044).
        assert_eq!(frame.debrief_view, PlanViewKind::Map);

        // Die Flüge: eine Seite, die für sich steht.
        app.open_page(PageRef::Flights).unwrap();
        let frame = app.frame(0.1, unix).unwrap();
        assert_eq!(frame.pages.len(), 1);
        let page = &frame.pages[0];
        assert_eq!(page.page, PageRef::Flights);
        assert_eq!(
            (
                page.title.as_str(),
                page.subtitle.as_str(),
                page.primary.as_deref()
            ),
            ("Flüge", "1 Flug", Some("Neuer Flug"))
        );
        // Die Zeile des offenen Flugs: „Öffnen“, dahinter Duplizieren und
        // Löschen mit Rückfrage; markiert als geöffnet.
        for code in ["EDAZ", "EDDC"] {
            append_airport(&app, code);
        }
        let flights = app.flights().unwrap();
        let offer = &flights[0].offer;
        assert_eq!(offer.main.action, RowActionKind::Open);
        assert_eq!(offer.main.label, "Öffnen");
        assert_eq!(
            offer
                .more
                .iter()
                .map(|action| (action.label.as_str(), action.destructive))
                .collect::<Vec<_>>(),
            [
                ("Duplizieren", false),
                ("Rückflug", false),
                ("Löschen", true)
            ]
        );
        assert_eq!(offer.mark.as_deref(), Some("geöffnet"));
        assert_eq!(
            offer.delete_question.as_deref(),
            Some("Flug EDAZ → EDDC löschen?")
        );
        assert!(offer.delete_consequence.is_some());

        // Flugzeuge: Das gewählte ist markiert, das andere lässt sich
        // wählen.
        let input = |name: &str| AircraftInput {
            name: name.to_owned(),
            ..AircraftView::from(&StoredAircraft {
                id: AircraftId(0),
                profile: ofd_flight::AircraftProfile::named(name),
                checklists: Vec::new(),
                flight_plan: None,
                modified: utc_from_unix(unix).unwrap(),
            })
            .input
        };
        let first = app.aircraft_create(input("Zweisitzer"), unix).unwrap();
        let second = app.aircraft_create(input("Reiseflugzeug"), unix).unwrap();
        app.flight_set_aircraft(Some(second.id), unix).unwrap();
        let list = app.aircraft().unwrap();
        let offers: Vec<_> = list
            .iter()
            .map(|aircraft| {
                (
                    aircraft.id,
                    aircraft.offer.main.label.as_str(),
                    aircraft.offer.also.as_ref().map(|also| also.label.as_str()),
                    aircraft.offer.mark.as_deref(),
                )
            })
            .collect();
        assert_eq!(
            offers,
            [
                (first.id, "Ändern", Some("Wählen"), None),
                (second.id, "Ändern", None, Some("gewählt")),
            ]
        );

        // Die Angaben des Flugzeugs, seine Checkliste und „Zurück“.
        app.open_page(PageRef::Aircraft).unwrap();
        app.open_page(PageRef::AircraftEdit {
            aircraft: Some(first.id),
        })
        .unwrap();
        let with_list = app
            .checklist_create(
                first.id,
                "Vor dem Start".to_owned(),
                ChecklistKindView::Normal,
                "Bremsen: fest".to_owned(),
                unix,
            )
            .unwrap();
        let checklist = &with_list.checklists[0];
        assert_eq!(checklist.offer.main.label, "Ändern");
        assert_eq!(
            checklist
                .offer
                .more
                .iter()
                .map(|action| action.action)
                .collect::<Vec<_>>(),
            [RowActionKind::Delete]
        );
        app.open_page(PageRef::ChecklistEdit {
            aircraft: first.id,
            checklist: Some(checklist.id),
        })
        .unwrap();
        let frame = app.frame(0.2, unix).unwrap();
        assert_eq!(
            frame
                .pages
                .iter()
                .map(|page| (page.title.as_str(), page.subtitle.as_str()))
                .collect::<Vec<_>>(),
            [
                ("Flugzeuge", "2 Flugzeuge"),
                ("Flugzeug", "Zweisitzer"),
                ("Checkliste", "Vor dem Start · Zweisitzer"),
            ]
        );
        app.page_back().unwrap();
        assert_eq!(app.frame(0.3, unix).unwrap().pages.len(), 2);
        // Was es nicht gibt, hat keine Seite.
        assert!(
            app.open_page(PageRef::AircraftEdit { aircraft: Some(99) })
                .is_err()
        );
        assert!(app.open_page(PageRef::LoadSheet).is_ok());
        app.close_pages().unwrap();
        assert!(app.open_page(PageRef::LoadSheet).is_err());
        assert!(app.frame(0.4, unix).unwrap().pages.is_empty());

        // Die Checklisten des offenen Flugs: in der Planung mit „Ändern“
        // hinter den drei Punkten.
        app.flight_set_aircraft(Some(first.id), unix).unwrap();
        let board = app.checklists().unwrap();
        assert!(board.editable);
        assert_eq!(board.lists[0].offer.main.label, "Öffnen");
        assert_eq!(
            board.lists[0]
                .offer
                .more
                .iter()
                .map(|action| action.label.as_str())
                .collect::<Vec<_>>(),
            ["Ändern", "Löschen"]
        );

        // Die Abschnitte der Einstellungen in fester Reihenfolge. Den
        // Abschnitt „Simulation“ gibt es seit UX-040 nicht mehr: Sie
        // startet aus dem Briefing.
        assert_eq!(
            settings_sections()
                .iter()
                .map(|section| section.title.as_str())
                .collect::<Vec<_>>(),
            [
                "Daten",
                "Wetter und NOTAM",
                "Verkehrsempfänger",
                "Luftraumwarnungen",
                "Quellen und Lizenzen",
                "Über die App",
            ]
        );
        app.open_page(PageRef::Settings {
            section: Some(SettingsSectionKind::Sources),
        })
        .unwrap();
        let frame = app.frame(0.5, unix).unwrap();
        assert_eq!(
            frame.pages[0].page,
            PageRef::Settings {
                section: Some(SettingsSectionKind::Sources)
            }
        );
        assert_eq!(frame.pages[0].primary, None);

        // Die Nachbereitung ohne Flug: vier Werte ohne Zahl, „Logbuch“
        // unten rechts. Der Wechsel des Bereichs schließt die Seiten.
        assert!(
            app.set_phase(PhaseKind::Debrief, true, 1.0, unix + 1.0)
                .unwrap()
        );
        let frame = app.frame(1.0, unix + 1.0).unwrap();
        assert!(frame.pages.is_empty());
        let debrief = app.debrief_page().unwrap();
        assert_eq!(debrief.title, "Nachbereitung");
        assert_eq!(debrief.subtitle, "Noch kein Flug beendet");
        assert_eq!(
            debrief
                .result
                .iter()
                .map(|cell| cell.spoken.as_str())
                .collect::<Vec<_>>(),
            [
                "Flugzeit kein Wert, kein Flug",
                "Strecke kein Wert, kein Flug",
                "Blockzeit kein Wert, kein Flug",
                "Landungen kein Wert, kein Flug",
            ]
        );
        assert_eq!(debrief.primary_label, "Logbuch");
        assert_eq!(debrief.primary_page, PageRef::Logbook);
        app.set_debrief_view(PlanViewKind::Map).unwrap();
        assert_eq!(
            app.frame(1.1, unix + 1.0).unwrap().debrief_view,
            PlanViewKind::Map
        );
        assert_eq!(app.debrief_page().unwrap().view, PlanViewKind::Map);
        let words = words();
        assert_eq!(
            (
                words.overview.as_str(),
                words.back.as_str(),
                words.save.as_str()
            ),
            ("Übersicht", "Zurück", "Sichern")
        );
    }

    /// UX-010 und UX-011 durch die Brücke: die Seite Planung mit
    /// Überschrift, Ergebnis und vier Reitern, der Wechsel zwischen Seite
    /// und Karte und der Schritt, in den eine Zeile der Liste „Briefing“
    /// führt.
    #[test]
    fn ux_010_plan_page_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;

        // Die App öffnet mit der Karte (UX-044); „Plan“ führt auf die
        // Seite. Ohne Route: „Neuer Flug“, alle vier Reiter offen, die
        // Seite im Schritt Route.
        let frame = app.frame(0.0, unix).unwrap();
        assert!(frame.phase.content.plan_page);
        assert_eq!(frame.plan_view, PlanViewKind::Map);
        assert_eq!(frame.plan_step, PlanStepKind::Route);
        app.set_plan_view(PlanViewKind::Page).unwrap();
        assert_eq!(app.frame(0.0, unix).unwrap().plan_view, PlanViewKind::Page);
        let empty = app.plan_page(unix).unwrap();
        assert_eq!(empty.title, "Neuer Flug");
        assert_eq!(empty.subtitle, "Abflugzeit offen · kein Flugzeug gewählt");
        assert_eq!(
            empty
                .steps
                .iter()
                .map(|step| (step.number, step.label.as_str(), step.state))
                .collect::<Vec<_>>(),
            [
                (1, "Route", StepStateKind::Open),
                (2, "Flugzeug", StepStateKind::Open),
                (3, "Navlog", StepStateKind::Open),
                (4, "Briefing", StepStateKind::Open)
            ]
        );
        assert_eq!(empty.steps[0].state_label, "offen");
        assert_eq!(empty.steps[0].summary, "3 Punkte offen");
        assert!(
            empty
                .steps
                .iter()
                .all(|step| step.open.iter().all(|point| !point.problem))
        );
        assert_eq!(
            empty.steps[0]
                .open
                .iter()
                .map(|point| point.text.as_str())
                .collect::<Vec<_>>(),
            [
                "Start und Ziel fehlen",
                "Flughöhe fehlt",
                "Abflugzeit fehlt"
            ]
        );
        assert_eq!(
            empty.steps[0].spoken,
            "Schritt 1 von 4, Route, 3 Punkte offen"
        );
        assert_eq!(empty.primary_label, "Weiter");
        assert_eq!(empty.next_step, Some(PlanStepKind::Aircraft));
        assert_eq!(
            (words().map.as_str(), words().plan.as_str()),
            ("Karte", "Plan")
        );

        // Schönhagen – Dresden mit Flugzeug, Flughöhe, Abflugzeit und
        // Kraftstoff: 68,2 NM, bei 200 km/h (108 kt) 38 min, 20 l/h.
        for code in ["EDAZ", "EDDC"] {
            append_airport(&app, code);
        }
        let aircraft = app
            .aircraft_create(
                AircraftInput {
                    name: "Testflugzeug".to_owned(),
                    registration: Some("D-MTST".to_owned()),
                    kind: Some(AircraftKindView::Microlight),
                    cruise_speed: Some(200.0),
                    fuel_flow_lph: Some(20.0),
                    usable_fuel_l: Some(100.0),
                    reserve_min: 30.0,
                    speed_unit: SpeedUnitView::KilometersPerHour,
                    ..plain_aircraft()
                },
                unix,
            )
            .unwrap();
        app.flight_set_aircraft(Some(aircraft.id), unix).unwrap();
        app.set_planned_altitude(Some(3500.0)).unwrap();
        app.set_local_offset(3600);
        // 5.12.2026, 13:30 UTC.
        app.flight_set_departure(Some(1_796_477_400.0), unix)
            .unwrap();
        app.flight_set_fuel(Some(40.0), unix).unwrap();
        let page = app.plan_page(unix).unwrap();
        assert_eq!(page.title, "EDAZ → EDDC");
        assert_eq!(
            page.subtitle,
            "05.12.2026 · Abflug 14:30 (13:30 UTC) · Testflugzeug (D-MTST)"
        );
        let cells: Vec<(&str, &str, &str, &str)> = page
            .result
            .iter()
            .map(|cell| {
                (
                    cell.label.as_str(),
                    cell.value.as_str(),
                    cell.unit.as_str(),
                    cell.note.as_str(),
                )
            })
            .collect();
        assert_eq!(cells[0], ("Strecke", "68,2", "NM", ""));
        assert_eq!(cells[1], ("Flugzeit", "0:38", "h", ""));
        // 40 l an Bord, 12,6 l für die Route.
        assert_eq!(cells[2], ("Kraftstoff bei Landung", "27", "l", ""));
        assert_eq!(cells[3], ("Reserve", "30", "min", "eingehalten"));
        assert_eq!(
            cells[4],
            ("Tageslicht", "bei Tag", "", "Ankunft 15:07 (14:07 UTC)")
        );
        assert_eq!(cells[5].0, "Briefing");
        assert!(cells[5].1.ends_with(" von 9"), "{:?}", cells[5]);
        assert_eq!(page.result[3].tone, ResultToneKind::Good);
        assert_eq!(page.result[3].spoken, "Reserve 30 min, eingehalten");
        // Route und Navlog sind vollständig; dem Flugzeug fehlt das
        // Beladeblatt, und das Briefing bekommt nie einen Haken.
        assert_eq!(
            page.steps.iter().map(|step| step.state).collect::<Vec<_>>(),
            [
                StepStateKind::Complete,
                StepStateKind::Open,
                StepStateKind::Complete,
                StepStateKind::Open
            ]
        );
        assert_eq!(
            page.steps[1].open,
            [OpenPointView {
                text: "Masse und Schwerpunkt: Das Flugzeug hat kein Beladeblatt".to_owned(),
                problem: false
            }]
        );
        assert_eq!(page.steps[0].state_label, "vollständig");
        // Die kleine Zeile unter „Briefing“ sagt, was der Liste fehlt; ein
        // Problem ist nicht dabei.
        assert!(cells[5].3.contains("Hinweis"), "{:?}", cells[5]);
        assert!(!cells[5].3.contains("Problem"), "{:?}", cells[5]);
        assert_eq!(page.result[5].tone, ResultToneKind::Plain);

        // 5 l an Bord genügen nicht bis zum Ziel: Der Schritt Flugzeug
        // zeigt das Warnzeichen, das Problem steht vor dem offenen Punkt,
        // und die kleine Zeile unter „Briefing“ nennt es.
        app.flight_set_fuel(Some(5.0), unix).unwrap();
        let short = app.plan_page(unix).unwrap();
        assert_eq!(short.steps[1].state, StepStateKind::Problem);
        assert_eq!(short.steps[1].state_label, "Problem");
        assert_eq!(short.steps[1].summary, "1 Problem, 1 Punkt offen");
        assert_eq!(
            short.steps[1].spoken,
            "Schritt 2 von 4, Flugzeug, 1 Problem, 1 Punkt offen"
        );
        assert_eq!(
            short.steps[1]
                .open
                .iter()
                .map(|point| point.problem)
                .collect::<Vec<_>>(),
            [true, false]
        );
        assert!(
            short.steps[1].open[0]
                .text
                .starts_with("Kraftstoff nicht ausreichend"),
            "{:?}",
            short.steps[1].open
        );
        assert_eq!(short.steps[3].state, StepStateKind::Problem);
        assert!(
            short.result[5].note.starts_with("1 Problem, "),
            "{:?}",
            short.result[5]
        );
        assert_eq!(short.result[5].tone, ResultToneKind::Problem);
        app.flight_set_fuel(Some(40.0), unix).unwrap();

        // Eine Zeile der Liste „Briefing“ nennt den Schritt, in dem die
        // Angabe gemacht wird.
        let rows = app.briefing(unix).unwrap();
        let step_of = |topic: &str| rows.iter().find(|row| row.topic == topic).unwrap().step;
        assert_eq!(step_of("Kraftstoff"), Some(PlanStepKind::Aircraft));
        assert_eq!(
            step_of("Masse und Schwerpunkt"),
            Some(PlanStepKind::Aircraft)
        );
        assert_eq!(step_of("Tageslicht"), Some(PlanStepKind::Route));
        assert_eq!(step_of("Lufträume mit Freigabe"), None);
        assert_eq!(step_of("NOTAMs"), None);

        // Schritt und Ansicht sind Commands; der Takt nennt den Stand.
        app.set_plan_step(PlanStepKind::Briefing).unwrap();
        let last = app.plan_page(unix).unwrap();
        assert_eq!(last.step, PlanStepKind::Briefing);
        assert_eq!(last.primary_label, "Flug starten");
        assert_eq!(last.next_step, None);
        app.set_plan_view(PlanViewKind::Map).unwrap();
        let frame = app.frame(1.0, unix).unwrap();
        assert_eq!(
            (frame.plan_view, frame.plan_step),
            (PlanViewKind::Map, PlanStepKind::Briefing)
        );
        app.set_plan_view(PlanViewKind::Page).unwrap();
        // Ein Ort auf der Karte wechselt zur Karte (PLN-009); „Plan“ führt
        // in denselben Schritt zurück.
        app.focus(FocusInput::Waypoint { index: 1 }).unwrap();
        let frame = app.frame(2.0, unix).unwrap();
        assert_eq!(
            (frame.plan_view, frame.plan_step),
            (PlanViewKind::Map, PlanStepKind::Briefing)
        );
        app.set_plan_view(PlanViewKind::Page).unwrap();
        assert_eq!(app.plan_page(unix).unwrap().view, PlanViewKind::Page);

        // Das Höhenprofil der Seite: ohne Wahl nach dem Format, mit Wahl
        // so, auch nach „Karte“ und „Plan“ und nach einem Neustart.
        assert_eq!(frame.plan_profile_open, None);
        app.set_plan_profile(false).unwrap();
        app.set_plan_view(PlanViewKind::Map).unwrap();
        app.set_plan_step(PlanStepKind::Route).unwrap();
        assert_eq!(app.frame(2.5, unix).unwrap().plan_profile_open, Some(false));
        let again = self::app("planung-profil-neustart");
        again.restore_layers(app.layers_snapshot()).unwrap();
        assert_eq!(
            again.frame(0.0, unix).unwrap().plan_profile_open,
            Some(false)
        );

        // Im Flug gibt es die Seite nicht.
        app.set_phase(PhaseKind::Fly, false, 3.0, unix).unwrap();
        assert!(!app.frame(3.0, unix).unwrap().phase.content.plan_page);
    }

    /// ACFT-001, ACFT-003, ACFT-005, PLN-006 bis PLN-009, FUEL-001 und
    /// BRF-001 durch die Brücke: ein Flugzeug anlegen und wählen, die
    /// Einheit der Anzeige, Kraftstoff, Tageslicht, Frequenzen, die Liste
    /// „Briefing“, der Ort einer Zeile auf der Karte, die Liste der
    /// Flüge und der gesicherte Stand.
    #[test]
    fn acft_001_aircraft_and_flights_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;
        assert!(app.aircraft().unwrap().is_empty());
        for code in ["EDAZ", "EDDC"] {
            append_airport(&app, code);
        }
        // Ohne Flugzeug: kein Navlog, und der Grund steht da.
        let bare = app.route().unwrap();
        assert_eq!(bare.navlog, None);
        assert_eq!(
            bare.flight.navlog_gap.as_deref(),
            Some("Kein Flugzeug gewählt")
        );
        assert_eq!(bare.flight.speed_unit_label, "kt");
        assert_eq!(
            bare.fuel.as_ref().unwrap().verdict,
            FuelVerdictView::NotAssessed
        );

        // Ein Flugzeug mit km/h auf dem Fahrtmesser: 200 km/h, 20 l/h, 100 l.
        let input = AircraftInput {
            name: " Testflugzeug ".to_owned(),
            registration: Some("D-MTST".to_owned()),
            kind: Some(AircraftKindView::Microlight),
            cruise_speed: Some(200.0),
            fuel_flow_lph: Some(20.0),
            usable_fuel_l: Some(100.0),
            reserve_min: 30.0,
            speed_unit: SpeedUnitView::KilometersPerHour,
            ..plain_aircraft()
        };
        let aircraft = app.aircraft_create(input.clone(), unix).unwrap();
        assert_eq!(aircraft.title, "Testflugzeug (D-MTST)");
        assert_eq!(aircraft.summary, "200 km/h · 20 l/h · 100 l · UL");
        assert!(aircraft.gaps.is_empty());
        assert_eq!(aircraft.speed_unit_label, "km/h");
        assert_eq!(aircraft.modified_unix_s, unix);
        assert!((aircraft.input.cruise_speed.unwrap() - 200.0).abs() < 1e-9);
        // Unbrauchbare Werte werden mit Grund abgelehnt.
        let mut bad = input.clone();
        bad.cruise_speed = Some(5.0);
        let err = app.aircraft_create(bad, unix).unwrap_err();
        assert!(err.to_string().contains("Reisegeschwindigkeit"), "{err}");
        // Ein Profil nur mit Namen sagt, was fehlt.
        let nameplate = app
            .aircraft_create(
                AircraftInput {
                    name: "Nur ein Name".to_owned(),
                    registration: None,
                    kind: None,
                    cruise_speed: None,
                    fuel_flow_lph: None,
                    usable_fuel_l: None,
                    reserve_min: 30.0,
                    speed_unit: SpeedUnitView::Knots,
                    ..plain_aircraft()
                },
                unix,
            )
            .unwrap();
        assert_eq!(nameplate.summary, "");
        assert_eq!(nameplate.gaps.len(), 3);
        let copy = app.aircraft_duplicate(aircraft.id, unix + 5.0).unwrap();
        assert_eq!(copy.input.name, "Testflugzeug (Kopie)");
        app.aircraft_delete(copy.id).unwrap();
        assert_eq!(app.aircraft().unwrap().len(), 2);

        // Wählen: Das Navlog steht da, Geschwindigkeiten in km/h.
        let route = app.flight_set_aircraft(Some(aircraft.id), unix).unwrap();
        assert_eq!(route.flight.aircraft.as_ref().unwrap().id, aircraft.id);
        assert_eq!(route.flight.navlog_gap, None);
        assert_eq!(route.flight.speed_unit_label, "km/h");
        let leg = &route.legs[0];
        assert!((leg.ground_speed.unwrap() - 200.0).abs() < 1e-6);
        assert!((leg.ground_speed_kt.unwrap() - 107.991).abs() < 0.001);
        // 68,2 NM mit 200 km/h sind knapp 38 Minuten und 12,6 Liter.
        assert!((leg.time_s.unwrap() - 2272.0).abs() < 1.0);
        assert!((leg.fuel_l.unwrap() - 12.62).abs() < 0.01);
        // Ohne Angabe gilt der volle Tank, und das steht da.
        let fuel = route.fuel.as_ref().unwrap();
        assert_eq!(fuel.verdict, FuelVerdictView::Sufficient);
        assert!(fuel.assumed_full);
        assert_eq!(fuel.on_board_l, Some(100.0));
        assert_eq!(fuel.headline, "Reserve eingehalten");
        assert!((leg.fuel_left_l.unwrap() - (100.0 - 12.62)).abs() < 0.01);

        // Kraftstoff an Bord: nicht ausreichend, mit der fehlenden Menge; mehr
        // als der Tank fasst, wird abgelehnt.
        let short = app.flight_set_fuel(Some(10.0), unix).unwrap();
        let fuel = short.fuel.as_ref().unwrap();
        assert_eq!(fuel.verdict, FuelVerdictView::Insufficient);
        assert_eq!(
            fuel.headline,
            "Kraftstoff nicht ausreichend: Bis zum Ziel fehlen 3 l, mit Reserve 13 l"
        );
        assert!(short.legs[0].fuel_left_l.unwrap() < 0.0);
        assert!(!fuel.assumed_full);
        let err = app.flight_set_fuel(Some(101.0), unix).unwrap_err();
        assert!(err.to_string().contains("mehr, als der Tank"), "{err}");
        let enough = app.flight_set_fuel(Some(40.0), unix).unwrap();
        assert_eq!(enough.flight.fuel_on_board_l, Some(40.0));
        assert_eq!(
            enough.fuel.as_ref().unwrap().verdict,
            FuelVerdictView::Sufficient
        );
        // Die eigene Reserve des Flugs.
        let reserve = app.flight_set_reserve(Some(90.0), unix).unwrap();
        assert_eq!(reserve.flight.reserve_min, Some(90.0));
        assert_eq!(reserve.flight.own_reserve_min, Some(90.0));
        assert_eq!(
            reserve.fuel.as_ref().unwrap().verdict,
            FuelVerdictView::IntoReserve
        );
        let reserve = app.flight_set_reserve(None, unix).unwrap();
        assert_eq!(reserve.flight.reserve_min, Some(30.0));
        assert_eq!(reserve.flight.own_reserve_min, None);

        // Abflugzeit: Ankunft und Tageslicht am Ziel, mit Ortszeit in den
        // Sätzen, sobald die App sie nennt. 5.12.2026, 13:30 UTC.
        assert_eq!(reserve.daylight, None);
        app.set_local_offset(3600);
        let departure = 1_796_477_400.0;
        let day = app.flight_set_departure(Some(departure), unix).unwrap();
        assert_eq!(day.flight.departure_unix_s, Some(departure));
        let daylight = day.daylight.as_ref().unwrap();
        assert!(daylight.in_daylight);
        assert!((daylight.arrival_unix_s - (departure + 2272.0)).abs() < 2.0);
        // Sonnenuntergang in Dresden an diesem Tag: 14:59:02 UTC (PyEphem).
        assert!((daylight.sunset_unix_s.unwrap() - (departure + 5342.0)).abs() < 60.0);
        assert!(
            daylight
                .summary
                .starts_with("Ankunft 15:07 (14:07 UTC), 51 min vor Sonnenuntergang"),
            "{}",
            daylight.summary
        );
        assert!(daylight.notices.is_empty());
        let late = app
            .flight_set_departure(Some(departure + 2.0 * 3600.0), unix)
            .unwrap();
        let daylight = late.daylight.as_ref().unwrap();
        assert!(!daylight.in_daylight);
        assert!(
            daylight.notices[0].ends_with("Nacht"),
            "{:?}",
            daylight.notices
        );
        app.flight_set_departure(Some(departure), unix).unwrap();

        // Die Frequenzen in Flugreihenfolge.
        let list = &day.frequencies;
        let first = list.first().unwrap();
        assert_eq!(
            (first.role.as_str(), first.title.as_str()),
            ("Start", "EDAZ SCHOENHAGEN")
        );
        assert_eq!(first.contact, "SCHÖNHAGEN INFORMATION 131,155");
        assert!(first.airport.is_some());
        let last = list.last().unwrap();
        assert_eq!(
            (last.role.as_str(), last.title.as_str()),
            ("Ziel", "EDDC DRESDEN")
        );
        assert!((last.distance_nm - 68.155).abs() < 0.001);
        let ctr = list
            .iter()
            .find(|entry| entry.title == "CTR DRESDEN")
            .unwrap();
        assert_eq!(ctr.contact, "DRESDEN TOWER 122,930");
        assert_eq!(ctr.from_airport.as_deref(), Some("EDDC"));
        assert_eq!(ctr.origin, "openAIP, Stand 28.11.2026");
        let berlin = list
            .iter()
            .find(|entry| entry.title == "Luftraum C BERLIN")
            .unwrap();
        assert!(!berlin.has_frequency);
        assert_eq!(berlin.contact, "Frequenz nicht in den Daten");
        assert!(list.iter().any(|entry| entry.role == "FIS"));

        // Briefing: neun Zeilen (seit M8 mit dem Wetter, BRF-002,
        // seit M9 mit Masse und Schwerpunkt, BRF-003, seit M10 mit den
        // NOTAMs, BRF-004, seit M11 mit dem Flugplan, BRF-005), jede mit
        // Zustand, Grund und Ziel.
        let rows = app.briefing(unix).unwrap();
        assert_eq!(
            rows.iter()
                .map(|row| row.topic.as_str())
                .collect::<Vec<_>>(),
            [
                "Daten aktuell",
                "Abstand zum Gelände",
                "Lufträume mit Freigabe",
                "Kraftstoff",
                "Masse und Schwerpunkt",
                "Tageslicht",
                "Wetter",
                "NOTAMs",
                "Flugplan"
            ]
        );
        assert_eq!(rows[0].state, BriefingStateView::Ok);
        assert_eq!(rows[1].state, BriefingStateView::NotChecked);
        assert_eq!(rows[1].state_label, "nicht geprüft");
        assert_eq!(rows[1].target, BriefingTargetView::Data);
        assert_eq!(rows[2].state, BriefingStateView::NotChecked);
        assert_eq!(rows[2].target, BriefingTargetView::Altitude);
        assert_eq!(rows[3].state, BriefingStateView::Ok);
        assert!(
            rows[3]
                .reason
                .starts_with("Reserve eingehalten: Rest bei der Landung 27 l")
        );
        // Das Flugzeug hat kein Beladeblatt: nicht geprüft, nie in Ordnung.
        assert_eq!(rows[4].state, BriefingStateView::NotChecked);
        assert_eq!(rows[4].reason, "Das Flugzeug hat kein Beladeblatt");
        assert_eq!(rows[4].target, BriefingTargetView::Aircraft);
        assert_eq!(rows[5].state, BriefingStateView::Ok);
        assert!(
            rows[5].reason.contains("15:07 (14:07 UTC)"),
            "{}",
            rows[5].reason
        );
        // Mit Flughöhe führt der Tipp zum ersten Luftraum auf der Karte.
        app.set_planned_altitude(Some(3500.0)).unwrap();
        let rows = app.briefing(unix).unwrap();
        assert_eq!(rows[2].state, BriefingStateView::Notice);
        let BriefingTargetView::Airspace { source, record_id } = rows[2].target.clone() else {
            panic!("{:?}", rows[2].target);
        };

        // Zeile und Karte: Der Luftraum leuchtet auf, und der Ausschnitt
        // steht da.
        assert_eq!(app.frame(0.0, unix).unwrap().focus, None);
        let shown = app
            .focus(FocusInput::Airspace { source, record_id })
            .unwrap();
        assert_eq!(shown.title, "Luftraum C BERLIN");
        assert!(shown.south < shown.north && shown.west < shown.east);
        let frame = app.frame(0.0, unix).unwrap();
        assert_eq!(frame.focus.as_deref(), Some("Luftraum C BERLIN"));
        assert!(frame.overlay_geojson.contains("focus-area"));
        let airspace = &day.airspaces[0];
        let via_row = app
            .focus(FocusInput::Airspace {
                source: airspace.source.clone(),
                record_id: airspace.record_id.clone(),
            })
            .unwrap();
        assert!(!via_row.title.is_empty());
        let waypoint = app.focus(FocusInput::Waypoint { index: 1 }).unwrap();
        assert_eq!(waypoint.title, "EDDC");
        assert!(
            app.frame(0.0, unix)
                .unwrap()
                .overlay_geojson
                .contains("focus-point")
        );
        assert_eq!(
            app.focus(FocusInput::Leg { index: 0 }).unwrap().title,
            "EDAZ → EDDC"
        );
        // Mit der Flughöhe ist die Liste kürzer geworden.
        let last_row = u32::try_from(app.route().unwrap().frequencies.len() - 1).unwrap();
        assert_eq!(
            app.focus(FocusInput::Frequency { index: last_row })
                .unwrap()
                .title,
            "EDDC DRESDEN"
        );
        assert!(app.focus(FocusInput::Waypoint { index: 9 }).is_err());
        app.clear_focus().unwrap();
        let frame = app.frame(0.0, unix).unwrap();
        assert_eq!(frame.focus, None);
        assert!(!frame.overlay_geojson.contains("focus-"));

        // Flüge: Rückflug, neuer Flug, öffnen, löschen.
        let first_flight = day.flight.id;
        let back = app.flight_return(first_flight, unix + 60.0).unwrap();
        assert_eq!(
            back.waypoints
                .iter()
                .map(|w| w.name.as_str())
                .collect::<Vec<_>>(),
            ["EDDC", "EDAZ"]
        );
        assert_eq!(back.flight.aircraft.as_ref().unwrap().id, aircraft.id);
        assert_eq!(back.flight.departure_unix_s, None);
        assert_eq!(back.flight.altitude_ft, Some(3500.0));
        let fresh = app.flight_new(unix + 120.0).unwrap();
        assert!(fresh.waypoints.is_empty());
        assert_eq!(fresh.flight.aircraft.as_ref().unwrap().id, aircraft.id);
        let list = app.flights().unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(
            list.iter()
                .map(|flight| flight.title.as_str())
                .collect::<Vec<_>>(),
            ["Ohne Route", "EDDC → EDAZ", "EDAZ → EDDC"]
        );
        assert!(list[0].current && !list[1].current);
        assert_eq!(list[2].departure_unix_s, Some(departure));
        assert_eq!(list[2].aircraft.as_deref(), Some("Testflugzeug (D-MTST)"));
        assert!(!list[2].flown);
        let again = app.flight_duplicate(first_flight, unix + 180.0).unwrap();
        assert_eq!(again.waypoints.len(), 2);
        app.flight_delete(again.flight.id, unix + 200.0).unwrap();
        let opened = app.flight_open(first_flight, unix + 240.0).unwrap();
        assert_eq!(opened.flight.fuel_on_board_l, Some(40.0));
        assert_eq!(opened.flight.departure_unix_s, Some(departure));
        assert!(app.flight_open(999, unix).is_err());

        // Der gesicherte Stand ergibt in einer neuen Brücke dasselbe.
        let saved = app.flights_snapshot().unwrap();
        let restarted = app_over_germany();
        restarted.set_local_offset(3600);
        let restored = restarted
            .flights_restore(saved.clone(), unix + 240.0)
            .unwrap();
        assert_eq!(restored, opened);
        assert_eq!(restarted.aircraft().unwrap(), app.aircraft().unwrap());
        assert_eq!(restarted.flights().unwrap(), app.flights().unwrap());
        assert!(
            restarted
                .flights_restore("kaputt".to_owned(), unix)
                .is_err()
        );
        assert_eq!(restarted.flights_snapshot().unwrap(), saved);

        // Ändert sich das gewählte Flugzeug, steht die Route neu da.
        let mut faster = input;
        faster.cruise_speed = Some(240.0);
        let changed = app
            .aircraft_update(aircraft.id, faster, unix + 300.0)
            .unwrap();
        assert_eq!(changed.modified_unix_s, unix + 300.0);
        let route = app.route().unwrap();
        assert!((route.legs[0].ground_speed.unwrap() - 240.0).abs() < 1e-6);
        // Wird es gelöscht, hat der Flug keines mehr.
        app.aircraft_delete(aircraft.id).unwrap();
        let route = app.route().unwrap();
        assert_eq!(route.flight.aircraft, None);
        assert_eq!(route.navlog, None);
    }

    /// ACFT-004 durch die Brücke: Was die App vor M7c gesichert hat, wird
    /// zu einem Flugzeug und zum ersten Flug, und nur einmal.
    #[test]
    fn acft_004_legacy_planning_through_the_bridge() {
        let old = app_over_germany();
        let unix = 1_795_948_432.0;
        for code in ["EDAZ", "EDDC"] {
            append_airport(&old, code);
        }
        let legacy = LegacyPlanningInput {
            true_airspeed_kt: Some(100.0),
            wind_from_deg: Some(240.0),
            wind_speed_kt: Some(15.0),
            fuel_flow_lph: Some(20.0),
            reserve_min: 30.0,
            altitude_ft: Some(3000.0),
            route: old.route_snapshot(),
        };
        let app = app_over_germany();
        assert!(app.adopt_legacy_planning(legacy.clone(), unix).unwrap());
        let route = app.route().unwrap();
        // Dieselben Zahlen wie vorher: 100 kt, Wind 240/15, 20 l/h.
        let leg = &route.legs[0];
        assert!((leg.ground_speed_kt.unwrap() - 96.162).abs() < 0.001);
        assert!((leg.time_s.unwrap() - 2551.5).abs() < 0.1);
        assert!((leg.fuel_l.unwrap() - 14.175).abs() < 0.001);
        assert_eq!(route.cruise_ft, Some(3000.0));
        assert_eq!(route.flight.wind_from_deg, Some(240.0));
        let aircraft = route.flight.aircraft.unwrap();
        assert_eq!(aircraft.input.name, "Mein Flugzeug");
        assert_eq!(aircraft.input.usable_fuel_l, None);
        assert_eq!(aircraft.input.kind, None);
        assert_eq!(
            aircraft.gaps,
            ["Ohne Tankinhalt keine Vorgabe „voller Tank“"]
        );
        // Ohne Tankinhalt und ohne Angabe kein Urteil zum Kraftstoff.
        assert_eq!(route.fuel.unwrap().verdict, FuelVerdictView::NotAssessed);
        // Ein zweites Mal ändert nichts.
        assert!(!app.adopt_legacy_planning(legacy, unix).unwrap());
        assert_eq!(app.aircraft().unwrap().len(), 1);
        assert_eq!(app.flights().unwrap().len(), 1);
    }

    /// ACFT-006, ACFT-002, WB-002, BRF-003, CHK-001, CHK-002 durch die
    /// Brücke: Flugzeug mit Stufe 2 und Beladeblatt anlegen, beladen,
    /// Checklisten anlegen und abhaken, und alles übersteht einen Neustart.
    #[test]
    fn acft_006_aircraft_loading_and_checklists_through_the_bridge() {
        let app = app_over_germany();
        let unix = 1_795_948_432.0;
        let sheet = LoadSheetInput {
            mass_unit: MassUnitView::Kilograms,
            arm_unit: ArmUnitView::Millimeters,
            empty_mass: 530.0,
            empty_arm: 245.0,
            max_takeoff_mass: 750.0,
            max_landing_mass: None,
            max_zero_fuel_mass: None,
            stations: vec![
                LoadStationInput {
                    id: 0,
                    name: "Pilot und Fluggast".to_owned(),
                    arm: 143.0,
                    max_mass: None,
                },
                LoadStationInput {
                    id: 0,
                    name: "Gepäck".to_owned(),
                    arm: 824.0,
                    max_mass: Some(20.0),
                },
            ],
            fuel_arm: Some(824.0),
            fuel_density_kg_per_l: Some(0.72),
            envelope: [
                (202.0, 520.0),
                (202.0, 730.0),
                (208.0, 750.0),
                (386.0, 750.0),
                (386.0, 520.0),
            ]
            .iter()
            .map(|(arm, mass)| EnvelopePointInput {
                arm: *arm,
                mass: *mass,
            })
            .collect(),
        };
        let input = AircraftInput {
            name: "Zweisitzer".to_owned(),
            cruise_speed: Some(110.0),
            fuel_flow_lph: Some(28.0),
            usable_fuel_l: Some(100.0),
            reserve_min: 45.0,
            climb_rate_fpm: Some(600.0),
            climb_speed: Some(75.0),
            climb_fuel_flow_lph: Some(36.0),
            descent_rate_fpm: Some(500.0),
            taxi_fuel_l: Some(3.0),
            stall_speed: Some(45.0),
            load_sheet: Some(sheet),
            ..plain_aircraft()
        };
        // Eine Geschwindigkeit ohne Rate fällt nicht stillschweigend weg.
        let mut no_rate = input.clone();
        no_rate.climb_rate_fpm = None;
        let err = app.aircraft_create(no_rate, unix).unwrap_err();
        assert!(err.to_string().starts_with("Steigflug: Ohne Rate"), "{err}");
        let mut slow = input.clone();
        slow.stall_speed = Some(5.0);
        assert!(app.aircraft_create(slow, unix).is_err());

        let aircraft = app.aircraft_create(input.clone(), unix).unwrap();
        // Die Eingaben kommen so zurück, wie sie eingegeben wurden; neue
        // Stationen haben Kennungen bekommen.
        let stored = aircraft.input.load_sheet.clone().unwrap();
        assert_eq!(
            stored.stations.iter().map(|s| s.id).collect::<Vec<_>>(),
            [1, 2]
        );
        assert!((stored.empty_arm - 245.0).abs() < 1e-9);
        assert!((stored.envelope[2].arm - 208.0).abs() < 1e-9);
        assert!((aircraft.input.climb_rate_fpm.unwrap() - 600.0).abs() < 1e-9);
        assert!((aircraft.input.climb_speed.unwrap() - 75.0).abs() < 1e-9);
        assert_eq!(aircraft.input.descent_speed, None);
        assert!((aircraft.input.stall_speed.unwrap() - 45.0).abs() < 1e-9);
        assert!(aircraft.checklists.is_empty());

        // Checklisten am Flugzeug.
        let with_list = app
            .checklist_create(
                aircraft.id,
                "Vor dem Anlassen".to_owned(),
                ChecklistKindView::Normal,
                "Gurte .... angelegt\nBremse: gesetzt\n\nHauptschalter".to_owned(),
                unix,
            )
            .unwrap();
        let list = &with_list.checklists[0];
        assert_eq!(list.items.len(), 3);
        assert_eq!(list.items[1].response.as_deref(), Some("gesetzt"));
        assert_eq!(list.items[2].response, None);
        assert_eq!(list.progress, "3 Punkte");
        assert_eq!(
            list.text,
            "Gurte .... angelegt\nBremse .... gesetzt\nHauptschalter"
        );
        let err = app
            .checklist_create(
                aircraft.id,
                "Leer".to_owned(),
                ChecklistKindView::Normal,
                " \n".to_owned(),
                unix,
            )
            .unwrap_err();
        assert!(err.to_string().contains("Punkt"), "{err}");
        let two = app
            .checklist_create(
                aircraft.id,
                "Motorausfall".to_owned(),
                ChecklistKindView::Emergency,
                "Geschwindigkeit – 68 kt".to_owned(),
                unix,
            )
            .unwrap();
        let emergency = two.checklists[1].id;
        let moved = app.checklist_move(emergency, 0, unix).unwrap();
        assert_eq!(moved.checklists[0].id, emergency);
        let renamed = app
            .checklist_update(
                emergency,
                "Motorausfall im Flug".to_owned(),
                ChecklistKindView::Emergency,
                "Geschwindigkeit – 68 kt\nLandefeld wählen".to_owned(),
                unix,
            )
            .unwrap();
        assert_eq!(renamed.checklists[0].name, "Motorausfall im Flug");
        assert_eq!(renamed.checklists[0].items.len(), 2);

        // Der Flug: Navlog mit Steig- und Sinkflug, Kraftstoff mit Rollen.
        for code in ["EDAZ", "EDDC"] {
            append_airport(&app, code);
        }
        app.set_planned_altitude(Some(5000.0)).unwrap();
        let route = app.flight_set_aircraft(Some(aircraft.id), unix).unwrap();
        let navlog = route.navlog.as_ref().unwrap();
        assert_eq!(navlog.taxi_fuel_l, Some(3.0));
        assert_eq!(
            navlog.basis,
            "Eingerechnet: Steigflug, Sinkflug, Rollen. Nicht eingerechnet: Ausweichplatz."
        );
        assert_eq!(navlog.vertical.len(), 2);
        assert!(
            navlog.vertical[0].starts_with("Steigflug auf 5000 ft: 8 min, 10 NM, 5 l"),
            "{:?}",
            navlog.vertical
        );
        assert!(
            navlog.vertical[1].starts_with("Sinkflug ab 16 NM vor dem Ziel: 9 min"),
            "{:?}",
            navlog.vertical
        );
        assert_eq!(route.fuel.as_ref().unwrap().taxi_l, Some(3.0));
        let profile = app.profile(0.0, unix, 40, 20.0, true).unwrap();
        assert_eq!(profile.planned.len(), 4);
        assert!((profile.planned[1].altitude_ft - 5000.0).abs() < 1e-9);

        // Beladen: erst nichts beurteilt, dann mit Zahlen.
        let empty = app.loading();
        assert_eq!(empty.verdict, LoadingVerdictView::NotAssessed);
        assert!(empty.has_sheet);
        assert_eq!(
            (empty.mass_unit.as_str(), empty.arm_unit.as_str()),
            ("kg", "mm")
        );
        assert_eq!(empty.stations.len(), 2);
        assert_eq!(empty.stations[1].detail, "824 mm · höchstens 20,0 kg");
        assert_eq!(empty.envelope.len(), 5);
        assert!(empty.lines.is_empty() && empty.points.is_empty());
        app.flight_set_fuel(Some(70.0), unix).unwrap();
        app.loading_set(1, Some(150.0), unix).unwrap();
        let loaded = app.loading_set(2, Some(10.0), unix).unwrap();
        assert_eq!(loaded.verdict, LoadingVerdictView::WithinLimits);
        assert_eq!(
            loaded.headline,
            "Masse und Schwerpunkt im zulässigen Bereich"
        );
        assert_eq!(loaded.stations[0].mass, Some(150.0));
        assert_eq!(
            loaded.fuel.as_deref(),
            Some("70 l an Bord, 3 l fürs Rollen, 67 l beim Abheben")
        );
        assert_eq!(
            loaded
                .lines
                .iter()
                .map(|line| (line.name.as_str(), line.total))
                .collect::<Vec<_>>(),
            [
                ("Leermasse", false),
                ("Pilot und Fluggast", false),
                ("Gepäck", false),
                ("Kraftstoff", false),
                ("Ohne Kraftstoff", true),
                ("Abflug", true),
                ("Landung", true)
            ]
        );
        assert_eq!(loaded.points.len(), 3);
        assert!((loaded.points[1].mass - 738.24).abs() < 1e-6);
        assert!(loaded.points.iter().all(|point| !point.outside));
        let rows = app.briefing(unix).unwrap();
        assert_eq!(rows[4].state, BriefingStateView::Ok);
        assert_eq!(rows[4].target, BriefingTargetView::Loading);
        // Zu viel Gepäck: ein Problem mit Betrag.
        let heavy = app.loading_set(2, Some(40.0), unix).unwrap();
        assert_eq!(heavy.verdict, LoadingVerdictView::Problem);
        assert!(
            heavy.problems[0].starts_with("Gepäck: 20,0 kg über der Höchstlast"),
            "{:?}",
            heavy.problems
        );
        assert!(heavy.lines.iter().any(|line| line.outside));
        assert!(app.loading_set(9, Some(1.0), unix).is_err());
        app.loading_set(2, Some(10.0), unix).unwrap();

        // Checklisten im Flug.
        let board = app.checklists().unwrap();
        assert_eq!(board.aircraft.as_deref(), Some("Zweisitzer"));
        assert_eq!(board.lists.len(), 2);
        let normal = board.next.unwrap();
        assert_ne!(normal, emergency);
        let one = app.checklist_check_next(normal, unix).unwrap();
        let list = one.lists.iter().find(|list| list.id == normal).unwrap();
        assert_eq!((list.checked, list.next_item), (1, Some(1)));
        assert_eq!(list.progress, "1 von 3");
        assert!(list.items[0].done && !list.items[1].done);
        let two = app.checklist_check(normal, 2, true, unix).unwrap();
        let list = two.lists.iter().find(|list| list.id == normal).unwrap();
        assert_eq!((list.checked, list.next_item), (2, Some(1)));
        assert!(app.checklist_check(normal, 3, true, unix).is_err());
        let done = app.checklist_check_next(normal, unix).unwrap();
        let list = done.lists.iter().find(|list| list.id == normal).unwrap();
        assert_eq!(list.progress, "fertig");
        assert_eq!(list.next_item, None);
        assert_eq!(done.next, None);

        // Über einen Neustart: Flugzeug, Beladung und Haken sind wieder da.
        let saved = app.flights_snapshot().unwrap();
        let restarted = app_over_germany();
        restarted.flights_restore(saved, unix).unwrap();
        assert_eq!(restarted.aircraft().unwrap(), app.aircraft().unwrap());
        assert_eq!(restarted.loading(), app.loading());
        assert_eq!(restarted.checklists().unwrap(), app.checklists().unwrap());

        let reset = app.checklist_reset(None, unix).unwrap();
        assert!(reset.lists.iter().all(|list| list.checked == 0));
        assert_eq!(reset.next, Some(normal));
        let left = app.checklist_delete(emergency, unix).unwrap();
        assert_eq!(left.checklists.len(), 1);
    }

    fn fixture(path: &str) -> String {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(path);
        std::fs::read_to_string(path).unwrap()
    }

    /// Sekunden seit 1970 am 1.12.2026 um 07:05 UTC: der Abruf der
    /// Meldungen in `fixtures/wx/aviationweather-2026-12-01`.
    const WX_UNIX: f64 = 1_796_108_700.0;

    /// WX-005 bis WX-011 durch die Brücke: Die App fragt, was zu laden ist,
    /// übergibt die Antworten, und bekommt die Stationen für die Karte, das
    /// Wetter zu einem Platz, das QNH, das Radar und den Stand, der einen
    /// Neustart übersteht.
    #[test]
    fn wx_006_weather_through_the_bridge() {
        let app = app_over_germany();
        let frame = app.frame(0.0, WX_UNIX).unwrap();
        assert_eq!((frame.qnh_hpa, frame.qnh_source), (None, None));
        assert_eq!(frame.weather_label, None);
        assert_eq!(frame.radar, None);
        let stamp = frame.weather_stamp;
        assert!(!app.weather_status(0.0, WX_UNIX).unwrap().loaded);
        assert_eq!(app.weather_snapshot(), None);

        // Fällig sind beide; ein zweiter Aufruf verlangt nichts noch einmal.
        let plan = app.weather_plan(0.0, WX_UNIX).unwrap();
        let kinds: Vec<&str> = plan.requests.iter().map(|r| r.kind.as_str()).collect();
        assert_eq!(kinds, ["metar", "taf"]);
        assert!(
            plan.requests[0]
                .url
                .starts_with("https://aviationweather.gov/api/data/metar?")
        );
        assert!(
            app.weather_plan(1.0, WX_UNIX + 1.0)
                .unwrap()
                .requests
                .is_empty()
        );

        let metar = fixture("wx/aviationweather-2026-12-01/metar.txt");
        let taf = fixture("wx/aviationweather-2026-12-01/taf.txt");
        let load = app
            .weather_ingest("metar".to_owned(), metar, 2.0, WX_UNIX + 2.0)
            .unwrap();
        // 27 der 68 Stationen liegen in den Nachbarländern; die Daten des
        // Tests kennen nur Plätze in Deutschland.
        assert_eq!((load.reports, load.rejected, load.unplaced), (68, 0, 27));
        // Ein gescheiterter Abruf lässt den Bestand stehen und steht im Stand.
        app.weather_failed("taf".to_owned(), Some(429), Some(120.0), 2.0, WX_UNIX + 2.0)
            .unwrap();
        let status = app.weather_status(3.0, WX_UNIX + 3.0).unwrap();
        assert!(status.loaded);
        assert_eq!(status.source, "aviationweather.gov (NOAA/NWS)");
        assert_eq!(
            status.lines[0],
            "METAR: 68 im Bestand, Abruf 01.12.2026 07:05 UTC, vor 0 min"
        );
        assert!(
            status.lines[1].starts_with("TAF: nicht geladen. Letzter Versuch gescheitert: "),
            "{}",
            status.lines[1]
        );
        assert_eq!(status.disclaimer, "Ersetzt keine Flugwetterberatung.");
        // Vor Ablauf der Wartezeit des Servers verlangt der Kern nichts.
        assert!(
            app.weather_plan(60.0, WX_UNIX + 60.0)
                .unwrap()
                .requests
                .is_empty()
        );
        let plan = app.weather_plan(125.0, WX_UNIX + 125.0).unwrap();
        assert_eq!(plan.requests.len(), 1);
        assert_eq!(plan.requests[0].kind, "taf");
        app.weather_ingest("taf".to_owned(), taf, 126.0, WX_UNIX + 126.0)
            .unwrap();
        assert!(
            app.weather_ingest("sigmet".to_owned(), String::new(), 0.0, WX_UNIX)
                .is_err()
        );

        // Die Karte: Der Stempel hat sich geändert, die Stationen stehen im
        // GeoJSON mit Flugkategorie.
        let frame = app.frame(130.0, WX_UNIX + 130.0).unwrap();
        assert_ne!(frame.weather_stamp, stamp);
        let geojson: serde_json::Value =
            serde_json::from_str(&app.weather_geojson(130.0, WX_UNIX + 130.0).unwrap()).unwrap();
        let features = geojson["features"].as_array().unwrap();
        assert_eq!(features.len(), 41);
        let eddb = features
            .iter()
            .find(|feature| feature["properties"]["station"] == "EDDB")
            .unwrap();
        assert_eq!(eddb["properties"]["category"], "vfr");
        assert_eq!(eddb["properties"]["stale"], false);

        // Das Wetter zu Berlin.
        let hits = app
            .search("eddb".to_owned(), None, None, 130.0, WX_UNIX + 130.0)
            .unwrap();
        let weather = app
            .airport_weather(hits[0].key.clone(), 130.0, WX_UNIX + 130.0)
            .unwrap();
        let metar = weather.metar.unwrap();
        assert_eq!(metar.station, "EDDB");
        assert!(!metar.from_other_station);
        assert_eq!(
            metar.raw,
            "METAR EDDB 010650Z AUTO 17007KT CAVOK M01/M02 Q1030 NOSIG"
        );
        assert_eq!(
            (metar.category.as_str(), metar.category_label.as_str()),
            ("vfr", "VFR")
        );
        assert_eq!(metar.observed.as_deref(), Some("01.12.2026 06:50 UTC"));
        assert_eq!(metar.age, "17 min alt");
        assert!(!metar.stale);
        assert_eq!(metar.lines[0].label, "Wind");
        assert_eq!(metar.lines[0].text, "aus 170° mit 7 kt");
        // Piste 06R, 064° rechtweisend: 1,9 kt Rückenwind, 6,7 kt von rechts.
        let runway = &weather.runway_winds[0];
        assert_eq!(runway.designator, "06R");
        assert_eq!(runway.text, "Rückenwind 2 kt, Seitenwind 7 kt von rechts");
        assert!((runway.headwind_kt + 1.93).abs() < 0.05, "{runway:?}");
        assert!((runway.crosswind_kt - 6.73).abs() < 0.05, "{runway:?}");
        let taf = weather.taf.unwrap();
        assert_eq!(
            taf.valid.as_deref(),
            Some("01.12.2026 06:00 UTC bis 02.12.2026 06:00 UTC")
        );
        assert_eq!(
            taf.forecast_title.as_deref(),
            Some("Vorhersage für jetzt (01.12.2026 07:07 UTC)")
        );
        assert_eq!(taf.worst_category, "vfr");
        assert_eq!(taf.parts.len(), 1);
        assert_eq!(taf.parts[0].title, "vorherrschend");

        // Schönhagen hat keine eigene Meldung: die von Berlin mit Entfernung.
        let hits = app
            .search("edaz".to_owned(), None, None, 130.0, WX_UNIX + 130.0)
            .unwrap();
        let weather = app
            .airport_weather(hits[0].key.clone(), 130.0, WX_UNIX + 130.0)
            .unwrap();
        let metar = weather.metar.unwrap();
        assert_eq!(metar.station, "EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt");
        assert!(metar.from_other_station);

        // Das QNH der nächsten Station gilt, solange der Pilot keines setzt.
        app.report_position(fix(131.0)).unwrap();
        let frame = app.frame(131.5, WX_UNIX + 131.5).unwrap();
        assert_eq!(frame.qnh_hpa, Some(1030.0));
        assert_eq!(
            frame.qnh_source.as_deref(),
            Some("von EDDB, 15 NM entfernt, Meldung 17 min alt")
        );
        assert_eq!(frame.qnh_station.as_deref(), Some("EDDB"));
        // Dasselbe als Zeile für das Navlog im Flug (UX-002).
        assert_eq!(frame.qnh_line.value, "1030 hPa");
        assert_eq!(Some(&frame.qnh_line.origin), frame.qnh_source.as_ref());
        assert!(!frame.qnh_line.entered);
        assert_eq!(
            frame.qnh_line.spoken,
            "QNH 1030 hPa, von EDDB, 15 NM entfernt, Meldung 17 min alt"
        );
        // Solange Stationen auf der Karte stehen, stehen Quelle und Alter
        // des Wetters dabei.
        assert_eq!(
            frame.weather_label.as_deref(),
            Some("Wetter: aviationweather.gov (NOAA/NWS), Abruf vor 2 min")
        );
        app.set_qnh(Some(1013.0)).unwrap();
        let frame = app.frame(132.0, WX_UNIX + 132.0).unwrap();
        assert_eq!(frame.qnh_hpa, Some(1013.0));
        assert_eq!(frame.qnh_source.as_deref(), Some("eingegeben"));
        assert_eq!(frame.qnh_station, None);
        assert_eq!(
            (
                frame.qnh_line.value.as_str(),
                frame.qnh_line.origin.as_str()
            ),
            ("1013 hPa", "eingegeben")
        );
        assert!(frame.qnh_line.entered);
        app.set_qnh(None).unwrap();

        // Das Radar: das Bild von 06:55, zwölf Minuten alt, mit Quelle.
        app.set_radar(true).unwrap();
        let radar = app.frame(133.0, WX_UNIX + 133.0).unwrap().radar.unwrap();
        assert_eq!(radar.label, "Radar 06:55 UTC, 12 min alt");
        assert_eq!(radar.attribution, "Quelle: Deutscher Wetterdienst");
        assert!(radar.tiles.contains("{bbox-epsg-3857}"), "{}", radar.tiles);
        assert!(
            radar.tiles.ends_with("&time=2026-12-01T06:55:00.000Z"),
            "{}",
            radar.tiles
        );
        assert_eq!(radar.above_layer, "radar-anker");
        assert!(app.map_style().contains("\"radar-anker\""));
        app.set_radar(false).unwrap();
        assert_eq!(app.frame(134.0, WX_UNIX + 134.0).unwrap().radar, None);

        // Nach einem Neustart steht das Wetter wieder da; zwei Stunden
        // später heißt es veraltet.
        let snapshot = app.weather_snapshot().unwrap();
        let restarted = app_over_germany();
        let later = WX_UNIX + 7200.0;
        restarted.weather_restore(snapshot, 0.0, later).unwrap();
        let hits = restarted
            .search("eddb".to_owned(), None, None, 0.0, later)
            .unwrap();
        let weather = restarted
            .airport_weather(hits[0].key.clone(), 0.0, later)
            .unwrap();
        let metar = weather.metar.unwrap();
        assert_eq!(metar.age, "2 h 15 min alt, veraltet");
        assert!(metar.stale);
        assert!(weather.runway_winds.is_empty());
        assert!(
            restarted
                .weather_restore("kein json".to_owned(), 0.0, later)
                .is_err()
        );
    }

    /// BRF-002 durch die Brücke: Die Liste „Briefing“ hat die Zeile
    /// „Wetter“, und ein Tipp darauf führt zum Wetter.
    #[test]
    fn brf_002_weather_row_through_the_bridge() {
        let app = app_over_germany();
        let rows = app.briefing(WX_UNIX).unwrap();
        let weather = rows.iter().find(|row| row.topic == "Wetter").unwrap();
        assert_eq!(weather.state, BriefingStateView::NotChecked);
        assert_eq!(
            weather.reason,
            "Keine Route. Ersetzt keine Flugwetterberatung"
        );
        assert_eq!(weather.target, BriefingTargetView::Route);

        for code in ["edaz", "eddb"] {
            let hits = app
                .search(code.to_owned(), None, None, 0.0, WX_UNIX)
                .unwrap();
            app.route_append(WaypointInput::Record {
                key: hits[0].key.clone(),
            })
            .unwrap();
        }
        let rows = app.briefing(WX_UNIX).unwrap();
        let weather = rows.iter().find(|row| row.topic == "Wetter").unwrap();
        assert_eq!(weather.state, BriefingStateView::NotChecked);
        assert_eq!(
            weather.reason,
            "Kein Wetter geladen. Ersetzt keine Flugwetterberatung"
        );
        assert_eq!(weather.target, BriefingTargetView::Weather);
    }

    /// Sekunden seit 1970 am 2.12.2026 um 13:40 UTC: der Abruf der
    /// Windvorhersage in `fixtures/wx/open-meteo-2026-12-02`.
    const WINDS_UNIX: f64 = 1_796_218_800.0;

    /// FPL-002 und FUEL-004 durch die Brücke: Der Flugplan nennt je Lücke,
    /// was genau fehlt und wo es eingetragen wird, jedes Feld nennt seine
    /// Lücken, ein Tipp führt zur Eingabe, die Planung bietet den Weg
    /// zurück an, und „Voll getankt“ übernimmt den Tankinhalt.
    #[test]
    fn fpl_002_gaps_lead_to_their_input_through_the_bridge() {
        let app = app_over_germany();
        let now = WINDS_UNIX;
        for code in ["EDAZ", "EDDC"] {
            append_airport(&app, code);
        }
        let aircraft = app
            .aircraft_create(
                AircraftInput {
                    name: "Reiseflugzeug".to_owned(),
                    registration: Some("D-EABC".to_owned()),
                    cruise_speed: Some(110.0),
                    fuel_flow_lph: Some(28.0),
                    usable_fuel_l: Some(150.0),
                    reserve_min: 45.0,
                    ..plain_aircraft()
                },
                now,
            )
            .unwrap();
        let route = app.flight_set_aircraft(Some(aircraft.id), now).unwrap();
        assert_eq!(
            route.flight.full_tank_label.as_deref(),
            Some("Voll getankt (150 l)")
        );
        assert_eq!(
            route.flight.full_tank,
            Some(FullTankView {
                label: "Voll getankt".to_owned(),
                liters: 150.0,
                stated: false,
            })
        );
        app.flight_set_departure(Some(now + 73_200.0), now).unwrap();
        app.open_page(PageRef::FlightPlan).unwrap();
        assert_eq!(app.plan_page(now).unwrap().back_to, None);

        let plan = app.flight_plan().unwrap();
        let stage = &plan.stages[0];
        assert_eq!(
            stage.gaps,
            stage
                .notes
                .iter()
                .map(|note| note.text.clone())
                .collect::<Vec<_>>()
        );
        // Tankinhalt und Verbrauch stehen beim Flugzeug; es fehlt nur die
        // Angabe für diesen Flug, und genau das steht da.
        let endurance = stage
            .notes
            .iter()
            .find(|note| note.code == "endurance")
            .unwrap();
        assert_eq!(endurance.subject, "Kraftstoff an Bord");
        assert_eq!(
            endurance.text,
            "Höchstflugdauer fehlt: Kraftstoff an Bord ist nicht angegeben. Einen vollen Tank \
             nimmt die App für den Flugplan nicht an"
        );
        assert_eq!(
            endurance.place,
            "Eintragen in der Planung, Schritt „Flugzeug“"
        );
        assert_eq!(
            endurance.target,
            FplTargetView::Plan {
                step: PlanStepKind::Aircraft,
                entry: PlanEntryKind::FuelOnBoard
            }
        );
        // Feld 19 nennt jede Angabe, die ihm fehlt, und jede Kennung an
        // einem Feld gibt es unter den Lücken der Etappe.
        let supplementary = stage.items.iter().find(|item| item.number == "19").unwrap();
        assert_eq!(supplementary.value, None);
        for code in ["endurance", "persons", "pilot"] {
            assert!(
                supplementary.missing.contains(&code.to_owned()),
                "{code}: {:?}",
                supplementary.missing
            );
        }
        for item in &stage.items {
            assert!(item.value.is_some() || !item.missing.is_empty());
            for code in &item.missing {
                assert!(stage.notes.iter().any(|note| &note.code == code), "{code}");
            }
        }
        // Oben auf der Seite steht jede Lücke einmal; jede Zeile trägt eine
        // Lücke, die es gibt.
        assert!(!stage.warnings.is_empty() && stage.warnings.len() <= stage.notes.len());
        for warning in &stage.warnings {
            assert!(
                stage.notes.iter().any(|note| note.code == warning.code),
                "{}",
                warning.code
            );
        }

        // Eine Eingabe auf der Seite: Die Seite bleibt.
        assert_eq!(
            app.flight_plan_resolve(0, "persons".to_owned()).unwrap(),
            FplTargetView::Field {
                field: FplFieldKind::Persons
            }
        );
        assert_eq!(app.frame(0.0, now).unwrap().pages.len(), 1);
        assert!(app.flight_plan_resolve(0, "nichts".to_owned()).is_err());
        assert!(app.flight_plan_resolve(0, "colour".to_owned()).is_err());

        // Kraftstoff an Bord steht in der Planung: Die Seite schließt sich,
        // die Planung zeigt den Schritt und bietet den Weg zurück an.
        assert_eq!(
            app.flight_plan_resolve(0, "endurance".to_owned()).unwrap(),
            endurance.target
        );
        let frame = app.frame(0.0, now).unwrap();
        assert!(frame.pages.is_empty());
        assert_eq!(frame.plan_view, PlanViewKind::Page);
        assert_eq!(frame.plan_step, PlanStepKind::Aircraft);
        let back = app.plan_page(now).unwrap().back_to.unwrap();
        assert_eq!(back.label, "Zurück zum Flugplan");
        assert_eq!(back.page, PageRef::FlightPlan);

        // „Voll getankt“ übernimmt die 150 l als Angabe.
        let filled = app.flight_fill_tank(now).unwrap();
        assert_eq!(filled.flight.fuel_on_board_l, Some(150.0));
        assert_eq!(filled.flight.full_tank_label, None);
        // Der Knopf bleibt stehen und ist an; ein zweiter Tipp nimmt die
        // Angabe zurück, die Angabe von Hand schaltet ihn wieder ein.
        assert!(filled.flight.full_tank.as_ref().unwrap().stated);
        let cleared = app.flight_set_fuel(None, now).unwrap();
        assert_eq!(cleared.flight.fuel_on_board_l, None);
        assert!(!cleared.flight.full_tank.as_ref().unwrap().stated);
        let typed = app.flight_set_fuel(Some(150.0), now).unwrap();
        assert!(typed.flight.full_tank.as_ref().unwrap().stated);
        app.open_page(back.page).unwrap();
        assert_eq!(app.plan_page(now).unwrap().back_to, None);
        let plan = app.flight_plan().unwrap();
        assert!(
            plan.stages[0]
                .notes
                .iter()
                .all(|note| note.code != "endurance")
        );
    }

    /// WX-004, FLT-006, FPL-001, BRF-005 und LOG-001 durch die Brücke: Die
    /// App fragt, was an Wind zu laden ist, übergibt die Antwort und
    /// bekommt den Wind je Leg mit Quelle und Stand; eine Zwischenlandung
    /// teilt den Flug in Etappen; der Flugplan entsteht aus dem Flug und
    /// wird als aufgegeben festgehalten; ein beendeter Flug steht im
    /// Logbuch. Die Vorhersage ist die echte Antwort von Open-Meteo.
    #[test]
    fn wx_004_trip_through_the_bridge() {
        let app = app_over_germany();
        let now = WINDS_UNIX;
        // Abflug am 3.12.2026 um 10:00 UTC.
        let departure = WINDS_UNIX + 73_200.0;
        for code in ["EDAZ", "EDAK", "EDDC"] {
            append_airport(&app, code);
        }
        let aircraft = app
            .aircraft_create(
                AircraftInput {
                    name: "Reiseflugzeug".to_owned(),
                    registration: Some("D-EABC".to_owned()),
                    cruise_speed: Some(110.0),
                    fuel_flow_lph: Some(28.0),
                    usable_fuel_l: Some(150.0),
                    reserve_min: 45.0,
                    ..plain_aircraft()
                },
                now,
            )
            .unwrap();
        assert_eq!(aircraft.flight_plan, None);
        app.flight_set_aircraft(Some(aircraft.id), now).unwrap();
        app.set_planned_altitude(Some(3500.0)).unwrap();
        let calm = app.flight_set_departure(Some(departure), now).unwrap();

        // Ohne Vorhersage: Windstille, und der Grund steht da.
        assert_eq!(calm.wind_basis.as_deref(), Some("calm"));
        assert_eq!(
            calm.wind_text.as_deref(),
            Some("Mit Windstille gerechnet: es ist keine Windvorhersage geladen")
        );
        assert!(calm.legs.iter().all(|leg| leg.wind_from_deg.is_none()));
        let status = app.winds_status(0.0, now).unwrap();
        assert!(!status.loaded);
        assert_eq!(status.label, None);
        assert_eq!(app.winds_snapshot(), None);

        // Die App fragt, was zu laden ist, und übergibt die Antwort.
        let plan = app.winds_plan(0.0, now).unwrap();
        let url = plan.url.unwrap();
        assert!(
            url.starts_with(
                "https://api.open-meteo.com/v1/forecast?latitude=51.980,51.531,51.220&"
            ),
            "{url}"
        );
        assert!(url.contains("models=icon_seamless"));
        let winds = fixture("wx/open-meteo-2026-12-02/winds.json");
        assert_eq!(app.winds_ingest(winds, 1.0, now + 1.0).unwrap(), 3);
        assert_eq!(app.winds_plan(2.0, now + 2.0).unwrap().url, None);
        let route = app.route().unwrap();
        assert_eq!(route.wind_basis.as_deref(), Some("forecast"));
        assert_eq!(
            route.wind_text.as_deref(),
            Some(
                "Höhenwind je Leg aus der Vorhersage in der geplanten Flughöhe: Open-Meteo, \
                 Modell ICON (Deutscher Wetterdienst), geladen am 02.12.2026 um 13:40 UTC"
            )
        );
        assert_eq!(route.legs.len(), 2);
        assert!(
            route
                .legs
                .iter()
                .all(|leg| leg.wind_from_deg.is_some() && leg.wind_speed_kt.is_some())
        );
        // Mit Wind dauert der Flug anders als bei Windstille.
        let with_wind = route.navlog.as_ref().unwrap().time_s;
        assert!((with_wind - calm.navlog.as_ref().unwrap().time_s).abs() > 1.0);
        let status = app.winds_status(301.0, now + 301.0).unwrap();
        assert!(status.loaded && !status.stale);
        assert_eq!(
            status.label.as_deref(),
            Some("Höhenwind: Open-Meteo, Modell ICON (Deutscher Wetterdienst), Abruf vor 5 min")
        );
        assert!(status.attribution.contains("open-meteo.com"));
        assert!(status.attribution.contains("CC BY 4.0"));
        assert!(
            status
                .span
                .unwrap()
                .starts_with("Vorhersage vom 03.12.2026")
        );
        let late = app.winds_status(0.0, now + 7.0 * 3600.0).unwrap();
        assert!(late.stale);
        assert!(late.label.unwrap().ends_with("(veraltet)"));
        // Der Wind des Piloten geht der Vorhersage vor.
        let manual = app.flight_set_wind(Some(270.0), Some(20.0), now).unwrap();
        assert_eq!(manual.wind_basis.as_deref(), Some("manual"));
        assert_eq!(
            manual.wind_text.as_deref(),
            Some("Wind von Hand angegeben: 270°/20 kt auf allen Legs")
        );
        app.flight_set_wind(None, None, now).unwrap();
        // Der Stand übersteht einen Neustart.
        let restarted = app_over_germany();
        restarted
            .winds_restore(app.winds_snapshot().unwrap(), 0.0, now + 600.0)
            .unwrap();
        assert!(restarted.winds_status(0.0, now + 600.0).unwrap().loaded);
        assert!(
            restarted
                .winds_restore("kein json".to_owned(), 0.0, now)
                .is_err()
        );

        // FLT-006: Eine Zwischenlandung in Großenhain teilt den Flug.
        assert_eq!(route.stages.len(), 1);
        assert_eq!(
            route
                .waypoints
                .iter()
                .map(|waypoint| waypoint.can_stop)
                .collect::<Vec<_>>(),
            [false, true, false]
        );
        assert!(app.route_set_stop(0, Some(StopView::default())).is_err());
        let staged = app
            .route_set_stop(
                1,
                Some(StopView {
                    ground_min: 30.0,
                    fuel_on_departure_l: None,
                }),
            )
            .unwrap();
        assert_eq!(
            staged.waypoints[1].stop,
            Some(StopView {
                ground_min: 30.0,
                fuel_on_departure_l: None
            })
        );
        assert_eq!(staged.stages.len(), 2);
        let (first, second) = (&staged.stages[0], &staged.stages[1]);
        assert_eq!((first.from.as_str(), first.to.as_str()), ("EDAZ", "EDAK"));
        assert_eq!((second.from.as_str(), second.to.as_str()), ("EDAK", "EDDC"));
        assert_eq!(first.ground_time_s, 1800.0);
        assert_eq!(second.ground_time_s, 0.0);
        assert_eq!(first.departure_unix_s, Some(departure));
        // Die zweite Etappe beginnt nach der Landung und der Zeit am Boden.
        assert_eq!(
            second.departure_unix_s,
            Some(first.arrival_unix_s.unwrap() + 1800.0)
        );
        assert_eq!(
            staged.legs.iter().map(|leg| leg.stage).collect::<Vec<_>>(),
            [0, 1]
        );
        let flying: f64 = staged
            .stages
            .iter()
            .map(|stage| stage.time_s.unwrap())
            .sum();
        assert!((staged.duration_s.unwrap() - flying - 1800.0).abs() < 1.0);
        assert!((first.distance_nm + second.distance_nm - staged.total_distance_nm).abs() < 1e-6);
        assert!(
            staged
                .frequencies
                .iter()
                .any(|line| line.role == "Zwischenlandung" && line.title.starts_with("EDAK"))
        );

        // FPL-001: Je Etappe ein Flugplan; erst fehlt etwas, und was.
        let draft = app.flight_plan().unwrap();
        assert_eq!(draft.stages.len(), 2);
        assert_eq!(draft.portal_url, "https://secais.dfs.de/pilotservice/");
        assert_eq!(draft.aircraft_id, Some(aircraft.id));
        assert_eq!(draft.stages[0].message, None);
        assert!(
            draft.stages[0]
                .gaps
                .contains(&"Zahl der Personen an Bord fehlt".to_owned()),
            "{:?}",
            draft.stages[0].gaps
        );
        assert_eq!(draft.stages[0].filing, "not-filed");
        // Aufgeben lässt sich nichts festhalten, solange etwas fehlt.
        assert!(app.flight_plan_mark(0, "filed".to_owned(), now).is_err());
        let data = FplAircraftInput {
            type_designator: "C172".to_owned(),
            type_name: String::new(),
            wake: "L".to_owned(),
            equipment: "Y".to_owned(),
            surveillance: "S".to_owned(),
            colour: "Weiß mit blauen Streifen".to_owned(),
            radio_uhf: false,
            radio_vhf: false,
            radio_elt: true,
            survival_polar: false,
            survival_desert: false,
            survival_maritime: false,
            survival_jungle: false,
            jackets_light: false,
            jackets_fluorescein: false,
            jackets_uhf: false,
            jackets_vhf: false,
        };
        assert!(
            app.aircraft_set_flight_plan(
                aircraft.id,
                Some(FplAircraftInput {
                    equipment: "Q9".to_owned(),
                    ..data.clone()
                }),
                now
            )
            .is_err()
        );
        let stored = app
            .aircraft_set_flight_plan(aircraft.id, Some(data), now)
            .unwrap();
        assert_eq!(stored.flight_plan.unwrap().type_designator, "C172");
        app.pilot_set("Erika Muster".to_owned(), "0049 30 1234567".to_owned())
            .unwrap();
        app.flight_plan_set_details(Some(2), vec!["EDAB".to_owned()], String::new(), now)
            .unwrap();
        app.flight_set_fuel(Some(112.0), now).unwrap();
        let ready = app.flight_plan().unwrap();
        assert_eq!(ready.persons, Some(2));
        assert_eq!(ready.pilot_name, "Erika Muster");
        assert_eq!(ready.stages[0].gaps, Vec::<String>::new());
        let message = ready.stages[0].message.clone().unwrap();
        assert!(
            message.starts_with("(FPL-DEABC-VG\n-C172/L-Y/S\n-EDAZ1000\n"),
            "{message}"
        );
        assert!(message.contains("-DOF/261203"), "{message}");
        assert!(message.ends_with(')'));
        assert_eq!(ready.stages[0].off_block_unix_s, Some(departure));
        assert!(
            ready.stages[0]
                .items
                .iter()
                .any(|item| item.number == "13" && item.value.as_deref() == Some("EDAZ1000"))
        );

        // Der Pilot hält fest, dass er aufgegeben hat; BRF-005 sieht es.
        let filed = app.flight_plan_mark(0, "filed".to_owned(), now).unwrap();
        assert_eq!(filed.stages[0].filing, "filed");
        assert_eq!(
            filed.stages[0].filing_text,
            "Aufgegeben am 02.12.2026 um 13:40 UTC, Bestätigung steht aus"
        );
        assert!(
            app.flight_plan_mark(0, "irgendwas".to_owned(), now)
                .is_err()
        );
        let rows = app.briefing(now).unwrap();
        let row = rows.iter().find(|row| row.topic == "Flugplan").unwrap();
        assert_eq!(row.target, BriefingTargetView::FlightPlan);
        assert_eq!(row.state, BriefingStateView::Notice);
        // Ändert sich der Flug, stimmt der aufgegebene Flugplan nicht mehr.
        app.flight_set_departure(Some(departure + 1800.0), now)
            .unwrap();
        let changed = app.flight_plan().unwrap();
        assert_eq!(changed.stages[0].filing, "changed");
        let rows = app.briefing(now).unwrap();
        let row = rows.iter().find(|row| row.topic == "Flugplan").unwrap();
        assert_eq!(row.state, BriefingStateView::Problem);

        // LOG-001: Ein beendeter Flug steht im Logbuch.
        let empty = app.logbook().unwrap();
        assert!(empty.entries.is_empty());
        assert_eq!(empty.flights, 0);
        assert_eq!(app.logbook_snapshot(), None);
        // Fünf Sekunden stehen, dann mit 100 kt von Schönhagen nach Osten.
        let mut moving = fix(0.0);
        moving.ground_speed_mps = Some(0.0);
        for second in 0..=40 {
            let time = f64::from(second);
            if second == 5 {
                moving.ground_speed_mps = Some(51.4);
            }
            if second >= 5 {
                moving.lon += 51.4 / 68_000.0;
            }
            moving.monotonic_s = time;
            app.frame(time, departure + time).unwrap();
            app.report_position(moving.clone()).unwrap();
        }
        assert!(app.logbook().unwrap().entries.is_empty());
        assert!(
            app.set_phase(PhaseKind::Debrief, true, 41.0, departure + 41.0)
                .unwrap()
        );
        let logbook = app.logbook().unwrap();
        assert_eq!(logbook.entries.len(), 1);
        assert_eq!(logbook.flights, 1);
        let entry = logbook.entries[0].clone();
        assert_eq!(entry.date, "03.12.2026");
        assert_eq!(entry.aircraft, "Reiseflugzeug (D-EABC)");
        assert_eq!(entry.from, "EDAZ");
        assert_eq!(entry.pilot, "Erika Muster");
        assert!(!entry.simulated);
        assert!(
            entry.times.starts_with("Losrollen 10:00 · Start 10:00"),
            "{}",
            entry.times
        );
        assert!(entry.distance_nm > 0.5);
        // Der Pilot ergänzt, was die App nicht wissen kann.
        let edited = app
            .logbook_update(
                entry.id,
                LogEditInput {
                    from: entry.from.clone(),
                    to: "EDAK".to_owned(),
                    landings: 1,
                    pilot: entry.pilot.clone(),
                    remarks: "Platzrunde; mit Fluglehrer".to_owned(),
                },
            )
            .unwrap();
        assert_eq!(edited.entries[0].to, "EDAK");
        assert_eq!(edited.landings, 1);
        assert!(
            edited.entries[0]
                .notes
                .contains(&"Vom Piloten von Hand geändert".to_owned())
        );
        let csv = app.logbook_csv().unwrap();
        assert!(csv.starts_with("Datum;Kennzeichen;Muster;Flugzeug;Von;Nach;"));
        assert!(csv.contains("03.12.2026;D-EABC;C172;Reiseflugzeug;EDAZ;EDAK;"));
        assert!(csv.contains("\"Platzrunde; mit Fluglehrer\""));
        // Das Logbuch übersteht einen Neustart.
        let restored = restarted
            .logbook_restore(app.logbook_snapshot().unwrap())
            .unwrap();
        assert_eq!(restored, edited);
        assert!(restarted.logbook_restore("kein json".to_owned()).is_err());
        assert!(app.logbook_delete(entry.id + 1).is_err());
        assert!(app.logbook_delete(entry.id).unwrap().entries.is_empty());
    }

    /// Sekunden seit 1970 am 2.12.2026 um 09:00 UTC: der gedachte Abruf der
    /// nachgestellten NOTAMs in `fixtures/notam/nms-nachgestellt.json`.
    const NOTAM_UNIX: f64 = 1_796_202_000.0;

    /// NTM-006 durch die Brücke: Die App bekommt gesagt, was sie von der
    /// Ablage laden soll und wohin, meldet sich wieder, und das geprüfte
    /// Paket gilt. Der Stand nennt, wann zuletzt nachgesehen wurde oder
    /// warum es scheiterte. Die NOTAMs sind erfunden.
    #[test]
    fn ntm_006_feed_through_the_bridge() {
        use ofd_navdata::{CalendarDate, Manifest, PackageSource, public_key, sign_package};

        const KEY: [u8; 32] = [7; 32];
        const HEAD: &str = "fbc8482b1f6f0a3d2c4e5a6b7c8d9e0f1a2b3c4d";

        let root = std::env::temp_dir().join(format!("ofd-ntm-006-bruecke-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let packages = root.join("Pakete");
        let staging = root.join("Pakete-Arbeit");
        let store = root.join("ablage");
        std::fs::create_dir_all(&packages).unwrap();
        std::fs::create_dir_all(&store).unwrap();

        // Die Ablage: ein signiertes Paket mit zwei erfundenen NOTAMs.
        let response = ofd_notam::read_nms(&fixture("notam/nms-nachgestellt.json")).unwrap();
        let file = ofd_notam::NotamFile {
            format: ofd_notam::NOTAM_FILE_FORMAT,
            source: "Nachgestellt".to_owned(),
            region: "DE".to_owned(),
            fetched: 1_796_202_000,
            notams: response.records,
        };
        std::fs::write(store.join("notam.json"), file.to_json().unwrap()).unwrap();
        let day = CalendarDate::new(2026, 12, 2).unwrap();
        let manifest = Manifest::describe(
            &store,
            "DE",
            "2026-12-02.0900",
            day,
            vec![PackageSource {
                name: "Nachgestellt".to_owned(),
                as_of: day,
                license: "erfunden".to_owned(),
                attribution: "Erfundene Testdaten".to_owned(),
            }],
            &["notam.json"],
        )
        .unwrap();
        sign_package(&store, &manifest, &KEY).unwrap();

        let app = FlightDeck {
            core: Mutex::new(Core::start_trusting(&packages, &[public_key(&KEY)]).unwrap()),
            packages_dir: packages.clone(),
            staging_dir: staging.clone(),
            glyphs_dir: None,
            releases: Mutex::new(Vec::new()),
            local_offset_s: AtomicI32::new(NO_LOCAL_OFFSET),
        };
        let now = NOTAM_UNIX + 1800.0;
        // Solange die App nicht fragt, sagt der Stand, dass sie nicht holt.
        let before = app.notam_status(0.0, now).unwrap();
        assert_eq!(before.lines, [] as [&str; 0]);
        assert!(before.note.starts_with("Die App holt NOTAMs nicht selbst."));

        // Scheitert der erste Abruf, steht der Grund im Stand.
        let plan = app.notam_feed_plan(false, 0.0, now).unwrap();
        assert_eq!(plan.requests.len(), 1);
        app.notam_feed_failed(Some(401), None, 0.0, now).unwrap();
        let status = app.notam_status(0.0, now).unwrap();
        assert!(!status.loaded);
        assert_eq!(
            status.lines,
            ["Holen gescheitert: Die Ablage lehnt den Zugang ab (Status 401)."]
        );
        let wait = app.notam_feed_plan(true, 1.0, now).unwrap();
        assert!(wait.requests.is_empty());
        assert!((wait.next_check_s - 3599.0).abs() < 1e-6);

        // Eine Stunde später klappt es: Stand, dann Manifest und Signatur,
        // dann die NOTAMs, jeweils in den Arbeitsordner.
        let later = 3600.0;
        let mut loaded = Vec::new();
        let progress = loop {
            let plan = app.notam_feed_plan(false, later, now + later).unwrap();
            assert!(!plan.requests.is_empty());
            for request in plan.requests {
                let target = PathBuf::from(&request.target_path);
                assert_eq!(target.parent(), Some(staging.join("notam-abruf").as_path()));
                let name = target.file_name().unwrap().to_str().unwrap().to_owned();
                let body = if name == "stand.txt" {
                    assert_eq!(request.accept, "application/vnd.github.sha");
                    HEAD.as_bytes().to_vec()
                } else {
                    assert_eq!(request.accept, "application/vnd.github.raw+json");
                    assert!(request.url.ends_with(&format!("{name}?ref={HEAD}")));
                    std::fs::read(store.join(&name)).unwrap()
                };
                assert!(body.len() as u64 <= request.max_bytes);
                std::fs::write(target, body).unwrap();
                loaded.push(name);
            }
            let progress = app.notam_feed_advance(later, now + later).unwrap();
            if !progress.more {
                break progress;
            }
        };
        assert!(progress.installed);
        assert_eq!(
            loaded,
            ["stand.txt", "manifest.json", "manifest.sig", "notam.json"]
        );

        // Das Paket gilt ohne weiteren Aufruf, mit Quelle und Alter.
        let status = app
            .notam_status(later + 120.0, now + later + 120.0)
            .unwrap();
        assert!(status.loaded);
        assert!(status.note.starts_with("Die App sieht selbst nach"));
        assert_eq!(status.label, "Nachgestellt, Abruf vor 1 h 32 min");
        assert_eq!(
            status.lines,
            [
                "Paket DE 2026-12-02.0900, Lizenz erfunden",
                "22 geltende NOTAMs im Bestand, 1 Eintrag nicht lesbar",
                "Zuletzt nach neuen NOTAMs gesehen vor 2 min",
            ]
        );
        assert!(packages.join("notam-de-2026-12-02.0900").is_dir());

        // Kommt die App wieder nach vorn, sieht sie sofort nach; sonst
        // erst zur nächsten Frist.
        let calm = app
            .notam_feed_plan(false, later + 120.0, now + later + 120.0)
            .unwrap();
        assert!(calm.requests.is_empty());
        let eager = app
            .notam_feed_plan(true, later + 120.0, now + later + 120.0)
            .unwrap();
        assert_eq!(eager.requests.len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    /// NTM-004 durch die Brücke: Die App bekommt den Stand der NOTAMs, die
    /// NOTAMs zum Flug in Gruppen, die eines Flugplatzes, die Gebiete für
    /// die Karte, die NOTAMs an einem Ort und die Zeile in „Bereit zum
    /// Flug“, jeweils mit Quelle und Alter.
    #[test]
    fn ntm_004_notams_through_the_bridge() {
        let app = app_over_germany();
        let now = NOTAM_UNIX + 1800.0;

        // Ohne NOTAMs: Der Stand sagt es, und die Karte nennt keine Quelle.
        let status = app.load_notams(0.0, now).unwrap();
        assert!(!status.loaded && !status.stale);
        assert_eq!(status.label, "Keine NOTAMs geladen");
        assert!(status.lines.is_empty());
        assert!(status.caveat.starts_with("Ersetzt keine Flugberatung."));
        let frame = app.frame(0.0, now).unwrap();
        assert_eq!(frame.notam_label, None);
        let stamp = frame.notam_stamp;
        let empty: serde_json::Value =
            serde_json::from_str(&app.notam_geojson(0.0, now).unwrap()).unwrap();
        assert_eq!(empty["features"].as_array().unwrap().len(), 0);

        let response = ofd_notam::read_nms(&fixture("notam/nms-nachgestellt.json")).unwrap();
        let file = ofd_notam::NotamFile {
            format: ofd_notam::NOTAM_FILE_FORMAT,
            source: "Nachgestellt".to_owned(),
            region: "DE".to_owned(),
            fetched: 1_796_202_000,
            notams: response.records,
        };
        app.core()
            .adopt_notam_file(&file, "2026-12-02.0900", "erfunden");

        let status = app.notam_status(1.0, now).unwrap();
        assert!(status.loaded && !status.stale);
        assert_eq!(status.label, "Nachgestellt, Abruf vor 30 min");
        assert_eq!(
            status.lines,
            [
                "Paket DE 2026-12-02.0900, Lizenz erfunden",
                "22 geltende NOTAMs im Bestand, 1 Eintrag nicht lesbar"
            ]
        );
        assert_eq!(status.problem, None);
        let frame = app.frame(1.0, now).unwrap();
        assert_eq!(
            frame.notam_label.as_deref(),
            Some("NOTAMs: Nachgestellt, Abruf vor 30 min")
        );
        assert_ne!(frame.notam_stamp, stamp);
        // Nach zwölf Stunden gelten sie als veraltet.
        let late = app.notam_status(2.0, NOTAM_UNIX + 13.0 * 3600.0).unwrap();
        assert!(late.stale);
        assert_eq!(late.label, "Nachgestellt, Abruf vor 13 h 00 min, veraltet");

        // Ohne Route gibt es nichts auszuwählen.
        let none = app.flight_notams(1.0, now).unwrap();
        assert!(none.groups.is_empty());
        assert_eq!(none.count, 0);
        assert!(none.status.loaded);

        for code in ["edaz", "edbm"] {
            let hits = app.search(code.to_owned(), None, None, 1.0, now).unwrap();
            app.route_append(WaypointInput::Record {
                key: hits[0].key.clone(),
            })
            .unwrap();
        }
        // Ohne Abflugzeit prüft der Kern die nächsten 24 Stunden.
        let flight = app.flight_notams(2.0, now).unwrap();
        assert!(
            flight.window.starts_with(
                "Ohne Abflugzeit geprüft für die nächsten 24 Stunden: 02.12.2026 09:30 UTC"
            ),
            "{}",
            flight.window
        );
        let labels: Vec<(&str, bool, usize)> = flight
            .groups
            .iter()
            .map(|group| (group.label.as_str(), group.minor, group.notams.len()))
            .collect();
        assert_eq!(
            labels,
            [
                ("Startplatz", false, 3),
                ("Zielplatz", false, 2),
                ("Entlang der Route", false, 7),
                ("Gebietsweit", false, 2),
                ("Voraussichtlich ohne Bedeutung für diesen Flug", true, 1),
            ]
        );
        assert_eq!(flight.count, 15);
        let departure = &flight.groups[0].notams[0];
        assert_eq!(departure.key, "EDDZYNYX A8001/26");
        assert_eq!(departure.id, "A8001/26");
        assert_eq!(departure.title, "Piste: geschlossen");
        assert_eq!(departure.place, "EDAZ");
        assert_eq!(
            departure.valid,
            "Gültig 01.12.2026 06:00 UTC bis 20.12.2026 16:00 UTC"
        );
        assert_eq!(departure.origin, "Stelle EDDZYNYX");
        assert!(departure.raw.starts_with("A8001/26 NOTAMN\nQ) EDWW/QMRLC/"));
        assert!(!departure.minor && !departure.restricted);
        // Jedes NOTAM hat seinen Wortlaut.
        assert!(
            flight
                .groups
                .iter()
                .flat_map(|group| &group.notams)
                .all(|notam| notam.raw.contains("Q) ") && notam.raw.contains("E) "))
        );
        // Was voraussichtlich nichts bedeutet, sagt selbst, warum und wozu
        // es gehört.
        let minor = &flight.groups[4].notams[0];
        assert_eq!(minor.id, "B8025/26");
        assert!(minor.minor);
        assert_eq!(minor.notes, ["Gilt nur für Instrumentenflüge"]);
        assert!(
            minor
                .origin
                .starts_with("Entlang der Route, Stelle EDDZYNYX")
        );

        // Die NOTAMs eines Flugplatzes.
        let airport = app.airport_notams("EDAZ".to_owned(), 2.0, now).unwrap();
        let ids: Vec<&str> = airport.iter().map(|notam| notam.id.as_str()).collect();
        assert_eq!(ids, ["A8001/26", "A8006/26", "A8034/26"]);
        assert!(
            app.airport_notams("EDDC".to_owned(), 2.0, now)
                .unwrap()
                .is_empty()
        );

        // Die Karte.
        let map: serde_json::Value =
            serde_json::from_str(&app.notam_geojson(2.0, now).unwrap()).unwrap();
        let features = map["features"].as_array().unwrap();
        assert!(!features.is_empty());
        assert!(features.iter().all(|feature| {
            let shape = feature["properties"]["shape"].as_str().unwrap();
            ["area", "circle", "point"].contains(&shape) && feature["properties"]["key"].is_string()
        }));

        // „Was ist hier“ im Beschränkungsgebiet ED-R73C, das am 3.12. per
        // NOTAM aktiv ist.
        let day_later = NOTAM_UNIX + 20.0 * 3600.0;
        let here = app.inspect(52.132, 12.313, 500.0, 3.0, day_later).unwrap();
        let area = here
            .notams
            .iter()
            .find(|notam| notam.id == "D8010/26")
            .unwrap();
        assert!(area.restricted);
        assert_eq!(area.title, "Beschränkungsgebiet: aktiviert");
        assert_eq!(area.place, "EDWW; ED-R73C ALTENGRABOW NOTAM");
        assert_eq!(area.limits.as_deref(), Some("GND bis 10700 ft AMSL"));
        assert_eq!(area.origin, "Stelle EDDZYNYX, Abstand 0,0 NM");
        assert_eq!(
            here.notam_source.as_deref(),
            Some("Nachgestellt, Abruf vor 20 h 00 min, veraltet")
        );

        // Die Zeile in „Briefing“ führt zu den NOTAMs.
        let rows = app.briefing(now).unwrap();
        let row = rows.iter().find(|row| row.topic == "NOTAMs").unwrap();
        // Ohne Abflugzeit zählen die nächsten 24 Stunden, und darin ist das
        // Beschränkungsgebiet auf der Route aktiv.
        assert_eq!(row.state, BriefingStateView::Problem);
        assert_eq!(row.target, BriefingTargetView::Notams);
        assert!(
            row.reason.starts_with(
                "Die Route führt durch ein per NOTAM gemeldetes Sperr- oder \
                 Beschränkungsgebiet: ED-R73C ALTENGRABOW NOTAM (D8010/26). 14 NOTAMs zum Flug: \
                 Start 3, Ziel 2, entlang der Route 7, gebietsweit 2, dazu 1, die \
                 voraussichtlich nicht betreffen."
            ),
            "{}",
            row.reason
        );
        assert!(
            row.reason
                .ends_with("Nachgestellt, Abruf vor 30 min. Ersetzt keine Flugberatung"),
            "{}",
            row.reason
        );
    }

    /// TRF-004 bis TRF-007 durch die Brücke: Die App reicht durch, was vom
    /// Empfänger kommt, und bekommt die Zeile zum Empfänger, die Ziele auf
    /// der Karte und das Verkehrsbild. Die Werte stehen in
    /// `fixtures/traffic/gdl90-nachgestellt.expected.json`.
    #[test]
    fn trf_004_traffic_through_the_bridge() {
        use ofd_traffic::capture::{Payload, parse_capture};

        let app = app("verkehr");
        let unix = WX_UNIX;
        assert_eq!(app.frame(0.0, unix).unwrap().traffic, None);
        assert_eq!(app.traffic(0.0, unix).unwrap(), None);

        let records = parse_capture(&fixture("traffic/gdl90-nachgestellt.capture")).unwrap();
        for record in records
            .iter()
            .filter(|record| record.time.as_secs_f64() <= 2.5)
        {
            let at = record.time.as_secs_f64();
            match &record.payload {
                Payload::Gdl90(datagram) => app.traffic_gdl90(datagram.clone(), at).unwrap(),
                Payload::Nmea(sentence) => app
                    .traffic_nmea(format!("{sentence}\r\n").into_bytes(), at)
                    .unwrap(),
            }
        }
        let frame = app.frame(2.5, unix + 2.5).unwrap();
        let status = frame.traffic.unwrap();
        assert!(status.connected);
        assert_eq!(status.line, "Verkehr: Nachgestellt, 5 Ziele");
        assert_eq!(status.targets, 5);
        assert_eq!(status.alarm_level, 0);
        // Der Empfänger nennt Position und Genauigkeit: Sie ist die eigene.
        assert!(status.position_from_receiver);
        let ownship = frame.ownship.unwrap();
        assert!((ownship.lat - 52.2036).abs() < 1e-4, "{ownship:?}");
        // Die Ziele mit Ort stehen im GeoJSON der Karte.
        let overlay: serde_json::Value = serde_json::from_str(&frame.overlay_geojson).unwrap();
        let traffic: Vec<&serde_json::Value> = overlay["features"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|feature| feature["properties"]["kind"] == "traffic")
            .collect();
        assert_eq!(traffic.len(), 4);
        let airliner = traffic
            .iter()
            .find(|feature| feature["properties"]["name"] == "DLH4AB")
            .unwrap();
        assert_eq!(airliner["properties"]["height"], "+1000 ft ↓");

        let picture = app.traffic(2.5, unix + 2.5).unwrap().unwrap();
        assert_eq!(picture.rejected, 0);
        assert_eq!(picture.targets.len(), 5);
        // Das nächste zuerst: das Fahrzeug am Boden in 103 m.
        let first = &picture.targets[0];
        assert_eq!(first.label.as_deref(), Some("FOLLOWME"));
        assert!(first.on_ground);
        assert!(
            (first.distance_nm.unwrap() * 1852.0 - 102.69).abs() < 5.0,
            "{first:?}"
        );
        let airliner = picture
            .targets
            .iter()
            .find(|target| target.label.as_deref() == Some("DLH4AB"))
            .unwrap();
        assert!((airliner.distance_nm.unwrap() * 1852.0 - 5227.21).abs() < 5.0);
        assert!((airliner.bearing_true_deg.unwrap() - 44.2).abs() < 0.1);
        assert_eq!(airliner.height, "+1000 ft ↓");
        assert_eq!(airliner.track_true_deg, Some(225.0));
        assert_eq!(airliner.source, "GDL90");

        // Getrennt: Empfänger und Ziele sind vergessen.
        app.traffic_clear().unwrap();
        assert_eq!(app.frame(3.0, unix + 3.0).unwrap().traffic, None);
        assert_eq!(app.traffic(3.0, unix + 3.0).unwrap(), None);
    }
}
