//! Zustand des Kerns: die geladenen Daten, die eigene Position, die
//! Einstellungen der Karte und die aktuelle Route.

use std::cell::Cell;
use std::cmp::Ordering;
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ofd_alerts::{
    AlertMonitor, AlertSettings, Observation, highest_level, lookahead_line, sample_corridor,
};
use ofd_flight::{
    FlightDetector, FlightEvent, FlightThresholds, FuelError, MotionSample, PositionError,
    PositionFix, PositionState, PositionTracker, RouteError, RouteTracker,
};
use ofd_geo::LatLon;
use ofd_navdata::{
    Airport, Airspace, CalendarDate, FileCheck, Manifest, NavStore, PackageError, PackageSource,
    TerrainStore,
};
use ofd_units::{AltitudeAmsl, Distance, Qnh, Speed, TrueCourse};

use crate::airfield;
use crate::alerting::{AlertDisplay, AlertMonitoring, Contact, contact_for, describe};
use crate::arrival::{Approach, ArrivalStep, ArrivalWatch, Covered};
use crate::briefing::{Briefing, BriefingInputs, WeatherInputs, briefing};
use crate::checklists::ChecklistBoard;
use crate::command::{Command, CoreError, Outcome, PlanRoute, RouteEdit, WaypointRef};
use crate::flight_data::{flight_data, qnh_line};
use crate::flightplan::{FiledPlan, FilingMark, FlightPlanView, FplTarget, flight_plans};
use crate::flights::{
    AircraftId, ChecklistId, FlightBook, FlightEntry, FlightExtras, FlightId, FlightList,
    FlightSetup, FlightStatus, FlownSummary, Hangar, LEGACY_AIRCRAFT_NAME, LegacyPlanning,
    StoredChecklist, StoredFlight,
};
use crate::focus::{FocusTarget, Highlight, MapFocus};
use crate::layers::{self, Layer, LayerAvailability, LayerChoice};
use crate::library::{InstalledPackage, Library, PackageKind, QUICK_CHECK_BYTES, compare_versions};
use crate::loading::{LoadingState, loading_state};
use crate::logbook::{LogEntry, LogEntryId, Logbook, log_time};
use crate::mapstyle::{StyleInputs, hide_layers, map_style, switchable_layers};
use crate::menu::menu;
use crate::messages::{MessageInputs, messages};
use crate::moving_map::{
    DataNotice, DataSummary, DisplayState, FuelInFlight, InspectMap, InspectedTerrain, Inspection,
    MAX_INSPECT_AIRPORTS, MAX_INSPECT_RADIUS_M, MIN_INSPECT_RADIUS_M, MIN_TRACK_SPEED_KT,
    Orientation, Ownship, RadarDisplay, RouteDisplay, RouteGuidance, RouteOverlay, Theme,
    from_ownship, inspected_airspaces, magnetic_variation, overlay_geojson, position_display,
    reliable_track,
};
use crate::next_zone::{
    NEXT_ZONE_INTERVAL, NEXT_ZONE_SETTLE, NextZone, ZoneInput, destination_zone, next_zone,
};
use crate::notam_feed::{self, FeedPlan, FeedProgress, FeedStatus, NotamFeed};
use crate::notams::{
    FlightNotams, FlightQuery, NOTAM_FILE, NOTAM_PACKAGE_PREFIX, NotamBook, NotamStatus, NotamView,
};
use crate::packages::{open_checked, trusted_package_keys};
use crate::pages::{DebriefInputs, DebriefPage, Page, PageFrame, PageStack, debrief_page};
use crate::phase::{FlightReport, Phase, PhaseChange, Session};
use crate::plan::{
    PlanContext, PlannedWaypoint, Planning, RoutePlan, RouteState, RouteStatus, altitude_plan,
    snapshot_reversed, snapshot_title, snapshot_without_stop_fuel,
};
use crate::plan_page::{PlanPage, PlanPageInputs, PlanPlace, PlanStep, PlanView, plan_page};
use crate::points::{PointIndex, PointKey, PointKind, landable};
use crate::profile::{
    self, DEFAULT_REACH_NM, Profile, ProfileKind, ProfileParts, ProfileRequest, ProfileWaypoint,
    REACH_NM, TerrainSource,
};
use crate::route_changes::{self, RouteChanges, UNDO_DEPTH};
use crate::sheets::{Sheet, SheetFrame, SheetKind, SheetStack, place_text};
use crate::sim::{
    PathPoint, SimulatedFlight, SimulationDisplay, pattern_at_schoenhagen, whole_flight,
};
use crate::sources::{SourceInputs, source_line};
use crate::time::{Clock, german_date, unix_seconds, utc_from_unix};
use crate::traffic::{OwnState, Receiver, traffic_features};
use crate::updates::{self, UpdatePlan, UpdateStatus, Updates};
use crate::weather::{
    AirportWeather, ForecastMoment, MetarView, QnhSource, ROUTE_CORRIDOR_NM, StationQnh,
    WeatherBook,
};
use crate::winds::{WindsBook, WindsStatus};
use crate::wording;

/// Datei mit den Navigationsdaten in einem Paket.
pub const NAVDATA_FILE: &str = "navdata.sqlite";

/// Die Uhr als Zeitpunkt, wie Wetter und NOTAMs ihn rechnen.
fn unix_time(clock: &Clock) -> ofd_wx::UnixTime {
    unix_of(clock.utc)
}

/// Die Uhrzeit in ganzen Sekunden seit dem 1.1.1970.
fn unix_whole_seconds(clock: &Clock) -> i64 {
    unix_seconds(clock.utc).floor() as i64
}

fn unix_of(time: ofd_navdata::UtcTime) -> ofd_wx::UnixTime {
    ofd_wx::UnixTime::from_seconds(unix_seconds(time).floor() as i64)
}

/// So viele Treffer liefert die Suche höchstens.
pub const MAX_SEARCH_HITS: usize = 30;

/// So viele Plätze nennt die Liste der nächsten Flugplätze.
pub const NEAREST_AIRPORTS: usize = 15;

/// Kürzester Abstand zwischen zwei Rechnungen der Luftraumwarnungen.
/// Empfänger liefern einen Fix je Sekunde; kommt mehr (Simulation, später
/// externe Empfänger), wird nicht bei jedem Fix neu gerechnet.
pub const ALERT_INTERVAL: Duration = Duration::from_millis(900);

/// Älter als so darf die Zeile „Nächste Zone“ nicht sein, damit die Anzeige
/// sie zeigt. Kommt kein Fix mehr, verschwindet sie.
pub const NEXT_ZONE_MAX_AGE: Duration = Duration::from_secs(10);

/// So oft prüft der Kern im Flug, ob die Route noch mit dem geltenden QNH
/// gerechnet ist.
pub const QNH_CHECK_INTERVAL: Duration = Duration::from_secs(60);

/// Näher als so viele Meter liegt ein Flugplatz am Ort des Abhebens oder Aufsetzens,
/// damit das Logbuch ihn als Start- oder Landeort nennt (LOG-001).
pub const LOG_PLACE_REACH_M: f64 = 3000.0;

/// Platzhöhe von Schönhagen in Fuß, für die simulierte Platzrunde ohne
/// Geländepaket.
const SCHOENHAGEN_ELEVATION_FT: f64 = 131.0;

/// Höhe des simulierten Flugs entlang der Route in Fuß, wenn keine Flughöhe
/// geplant ist.
pub const SIMULATION_ALTITUDE_FT: f64 = 2500.0;

/// Geschwindigkeit des simulierten Flugs entlang der Route in Knoten, wenn
/// keine Reisegeschwindigkeit angegeben ist.
pub const SIMULATION_SPEED_KT: f64 = 100.0;

/// Welche Daten geladen sind. Gehört zu jeder Ausgabe, die Daten zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataStatus {
    /// Region des Pakets, z.B. `DE`.
    pub region: String,
    /// Version des Pakets.
    pub version: String,
    /// Tag, an dem das Paket gebaut wurde.
    pub created: CalendarDate,
    /// Quellen mit Datenstand, Lizenz und Namensnennung.
    pub sources: Vec<PackageSource>,
}

impl DataStatus {
    /// Ältester Datenstand unter den Quellen.
    #[must_use]
    pub fn oldest_data(&self) -> Option<CalendarDate> {
        self.sources.iter().map(|source| source.as_of).min()
    }
}

impl From<Manifest> for DataStatus {
    fn from(manifest: Manifest) -> Self {
        Self {
            region: manifest.region,
            version: manifest.version,
            created: manifest.created,
            sources: manifest.sources,
        }
    }
}

/// Geöffnete Navigationsdaten mit ihrer Herkunft.
#[derive(Debug)]
struct Nav {
    store: NavStore,
    data: DataStatus,
    /// Ordner des Pakets, aus dem die Daten stammen, wenn sie aus der Ablage
    /// kommen.
    directory: Option<PathBuf>,
    /// Die benannten Punkte für Suche und Route; gelesen, sobald sie zum
    /// ersten Mal gebraucht werden.
    points: Option<Arc<PointIndex>>,
}

/// Eine Route mit dem Stand der Führung im Flug.
#[derive(Debug, Clone, Default)]
struct TrackedRoute {
    state: RouteState,
    tracker: RouteTracker,
}

/// Der Stand der Route vor einer Änderung im Flug (UX-031): was
/// „Rückgängig“ wiederherstellt.
#[derive(Debug, Clone)]
struct RouteUndo {
    /// Was geändert wurde, z.B. `EDAK entfernt`.
    label: String,
    /// Die Route mit dem nächsten Wegpunkt, wie sie vorher war.
    route: TrackedRoute,
    /// Die geplante Route hinter einem Direct-To, wie sie vorher war.
    suspended: Option<TrackedRoute>,
    /// Wann geändert wurde, auf der monotonen Uhr der App.
    at: Option<Duration>,
    /// Ob die Meldung zum Direct-To schon den Weg zurück anbietet: bei
    /// einem Direct-To aus der geplanten Route heraus.
    direct_to: bool,
}

/// Wie lange nach einer Änderung der Route im Flug „Rückgängig“ bei den
/// Meldungen steht. Im Navlog bleibt es bis zur nächsten Änderung stehen.
const ROUTE_CHANGE_NOTICE: Duration = Duration::from_secs(120);
/// So lange steht die Meldung, dass die Simulation von selbst geendet hat
/// (UX-040).
const SIMULATION_ENDED_NOTICE: Duration = Duration::from_secs(120);
/// So weit zurück merkt sich die Simulation die echten Fixe. Das Losrollen
/// steht nach [`ofd_flight`]s Haltezeit von fünf Sekunden fest; mit diesen
/// Fixen sieht es der Kern danach noch einmal von Anfang an.
const REAL_FIX_MEMORY: Duration = Duration::from_secs(15);
/// Mehr echte Fixe merkt sich die Simulation nicht.
const REAL_FIX_LIMIT: usize = 256;

/// Die Simulation, solange sie läuft oder angehalten ist (UX-040).
#[derive(Debug, Clone)]
struct Simulation {
    /// Der simulierte Flug.
    flight: SimulatedFlight,
    /// Seit wann sie angehalten ist.
    paused_at: Option<Duration>,
    /// Sieht in den echten Fixen, ob das Flugzeug wirklich losrollt oder
    /// fliegt. Die echte Position zählt währenddessen sonst nicht.
    real: FlightDetector,
    /// Die letzten echten Fixe, der älteste zuerst.
    recent: VecDeque<PositionFix>,
}

impl Simulation {
    fn new(flight: SimulatedFlight) -> Self {
        Self {
            flight,
            paused_at: None,
            real: FlightDetector::new(),
            recent: VecDeque::new(),
        }
    }

    /// Nimmt einen echten Fix zur Kenntnis und sagt, ob das Flugzeug
    /// damit wirklich losgerollt ist oder fliegt. `ground` ist die
    /// Geländehöhe am Ort, `stall` die Überziehgeschwindigkeit des
    /// Flugzeugs, nach der sich die Schwellen richten.
    fn real_fix(
        &mut self,
        fix: &PositionFix,
        ground: Option<AltitudeAmsl>,
        stall: Option<Speed>,
    ) -> bool {
        while self.recent.len() >= REAL_FIX_LIMIT
            || self
                .recent
                .front()
                .is_some_and(|old| fix.time.saturating_sub(old.time) > REAL_FIX_MEMORY)
        {
            self.recent.pop_front();
        }
        // Nur was in der Reihenfolge der Zeit kommt, zählt: Der
        // Verkehrsempfänger nennt denselben Fix in jedem Takt wieder, und
        // nur ein neuer lässt sich später noch einmal annehmen.
        if self.recent.back().is_some_and(|last| fix.time <= last.time) {
            return false;
        }
        self.recent.push_back(*fix);
        self.real
            .set_thresholds(FlightThresholds::for_stall_speed(stall));
        self.real
            .update(&MotionSample {
                time: fix.time,
                position: fix.position,
                ground_speed: fix.ground_speed,
                altitude: fix.gnss_altitude,
                ground,
                horizontal_accuracy: fix.horizontal_accuracy,
            })
            .iter()
            .any(|event| {
                matches!(
                    event,
                    FlightEvent::RollStarted { .. } | FlightEvent::Airborne { .. }
                )
            })
    }
}

/// Ein Wechsel auf neuere Luftfahrtdaten (APP-008).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DataUpdated {
    /// Datenstand der neuen Navigationsdaten.
    as_of: Option<CalendarDate>,
    /// Wann gewechselt wurde, auf der monotonen Uhr; `None`, solange der
    /// Kern seit dem Wechsel keine Uhr gesehen hat.
    at: Option<Duration>,
}

/// Geöffnetes Gelände mit dem Ordner seines Pakets.
#[derive(Debug)]
struct Terrain {
    store: TerrainStore,
    directory: PathBuf,
}

/// Der Kern: geladene Daten, eigene Position, Karte und Route.
#[derive(Debug)]
pub struct Core {
    nav: Option<Nav>,
    terrain: Option<Terrain>,
    library: Library,
    library_root: Option<PathBuf>,
    trusted_keys: Vec<[u8; 32]>,
    /// Pakete, die geprüft sind, sich aber nicht öffnen ließen.
    load_problems: Vec<DataNotice>,
    route: TrackedRoute,
    /// Die geplante Route, die hinter einem Direct-To wartet.
    suspended: Option<TrackedRoute>,
    /// Alle Flugzeuge und Flüge.
    book: FlightBook,
    /// Was der offene Flug außer der Route hält: Flugzeug, Höhe, Abflugzeit,
    /// Kraftstoff an Bord, Reserve und Wind.
    flight: FlightSetup,
    /// Beladung und abgehakte Checklisten des offenen Flugs.
    extras: FlightExtras,
    /// Der Augenblick der letzten Angabe zum Flug. Ohne Abflugzeit bestimmt
    /// sein Datum die Missweisung im Navlog.
    plan_clock: Option<Clock>,
    /// Die gesicherte Route des offenen Flugs, solange sie sich noch nicht
    /// wiederherstellen ließ, etwa weil die Navigationsdaten fehlen.
    pending_route: Option<String>,
    /// Das QNH, wenn der Pilot eines gesetzt hat.
    qnh: Option<Qnh>,
    /// Die Wettermeldungen.
    weather: WeatherBook,
    /// Der Höhenwind aus der Vorhersage.
    winds: WindsBook,
    /// Das Logbuch.
    logbook: Logbook,
    /// Die NOTAMs.
    notams: NotamBook,
    /// Das Holen des NOTAM-Pakets von der Ablage des Laufs (NTM-006).
    notam_feed: NotamFeed,
    /// Das Nachsehen nach neuen Daten auf der Ablage (APP-008).
    updates: Updates,
    /// Der letzte Wechsel auf neuere Luftfahrtdaten, solange die Meldung
    /// dazu stehen soll.
    data_updated: Option<DataUpdated>,
    /// Was der Pilot unter „Ebenen“ gewählt hat, samt Farbschema (UX-004).
    layers: LayerChoice,
    /// Wo der Pilot in der Planung steht: Seite oder Karte, und welcher
    /// Schritt (UX-010).
    plan_place: PlanPlace,
    /// Die Seite, von der eine Lücke den Piloten in die Planung geschickt
    /// hat (FPL-002): Die Planung bietet den Weg zurück an, bis er eine
    /// Seite öffnet, die nicht zum Flugzeug gehört, den Flug wechselt oder
    /// die Planung verlässt.
    plan_return: Option<Page>,
    /// Ob der Pilot das Höhenprofil der Seite Planung aus- oder eingeklappt
    /// hat (UX-010); `None`, solange er nicht gewählt hat. Gehört zu keinem
    /// Flug und wird mit den Ebenen gesichert.
    plan_profile: Option<bool>,
    /// Die offenen Seiten über dem Bereich (UX-021).
    pages: PageStack,
    /// Die offenen Blätter über der Karte mit ihrer Höhe (UX-030).
    sheets: SheetStack,
    /// Wacht darüber, wann sich das Blatt zum Zielplatz von selbst öffnet
    /// (UX-041).
    arrival: ArrivalWatch,
    /// Der Stand der Route vor jeder Änderung im Flug, die älteste zuerst
    /// (UX-031).
    route_undo: Vec<RouteUndo>,
    /// In der Nachbereitung: Seite oder Karte (UX-021).
    debrief_view: PlanView,
    /// Der Verkehrsempfänger und sein Verkehrsbild.
    receiver: Receiver,
    /// Zeitpunkt des Fixes, bei dem zuletzt geprüft wurde, ob die Route mit
    /// dem geltenden QNH gerechnet ist.
    qnh_checked_at: Option<Duration>,
    position: PositionTracker,
    /// Die Simulation, solange sie läuft oder angehalten ist.
    simulation: Option<Simulation>,
    /// Wann die Simulation von selbst geendet hat, weil sich das Flugzeug
    /// wirklich bewegt (UX-040); die Meldung dazu steht kurz.
    simulation_ended_at: Option<Duration>,
    /// Die Luftraumwarnungen.
    alerts: AlertMonitor,
    /// Zeitpunkt des Fixes, mit dem die Warnungen zuletzt gerechnet wurden.
    alerts_at: Option<Duration>,
    /// Ob die Lufträume voraus beim letzten Fix nicht lesbar waren.
    alerts_failed: bool,
    /// Wen der Pilot vor einem Luftraum rufen kann, nach der Kennung des
    /// Luftraums; gesucht, sobald zum ersten Mal vor ihm gewarnt wird.
    contacts: HashMap<String, Option<Contact>>,
    /// Der Bereich der App und der Flug mit seinen Zeiten.
    session: Session,
    /// Die Zeile „Nächste Zone“ mit dem Zeitpunkt des Fixes, zu dem sie
    /// gerechnet wurde.
    next_zone: Option<(Duration, NextZone)>,
    /// Zeitpunkt des Fixes, mit dem die Zeile zuletzt gerechnet wurde.
    next_zone_at: Option<Duration>,
    /// Was die Rechnung seit wann anders ergibt, als die Zeile zeigt.
    next_zone_pending: Option<(Duration, NextZone)>,
    /// Die letzte Uhr, die die App genannt hat. Ein Fix kennt nur seinen
    /// Zeitpunkt auf der monotonen Uhr; die Uhrzeit dazu folgt hieraus.
    last_clock: Cell<Option<Clock>>,
    /// Der letzte verlässliche Kurs über Grund; bei Kurs oben zeigt die
    /// Karte dorthin, auch wenn gerade kein Kurs vorliegt.
    last_track: TrueCourse,
    orientation: Orientation,
    follow: bool,
    inspected: Option<LatLon>,
    /// Was eine angetippte Zeile auf der Karte hervorhebt.
    focus: Option<MapFocus>,
}

impl Core {
    /// Öffnet ein Navigationsdatenpaket. Angenommen wird es nur, wenn seine
    /// Signatur zu einem Schlüssel der App passt und jede Datei ihre
    /// Prüfsumme hat.
    pub fn open(package: &Path) -> Result<Self, CoreError> {
        Self::open_trusting(package, &[])
    }

    /// Wie [`Core::open`], vertraut aber zusätzlich den Schlüsseln in
    /// `also_trusted`. Gedacht für selbst gebaute Testpakete; die App benutzt
    /// das nicht.
    pub fn open_trusting(package: &Path, also_trusted: &[[u8; 32]]) -> Result<Self, CoreError> {
        let mut keys = trusted_package_keys()?;
        keys.extend_from_slice(also_trusted);
        let manifest = open_checked(package, &keys, FileCheck::Full)?;
        if !manifest.files.iter().any(|file| file.path == NAVDATA_FILE) {
            return Err(CoreError::NotNavdata);
        }
        let nav = NavStore::open(&package.join(NAVDATA_FILE))?;
        let mut core = Self::with_store(nav, manifest.into());
        core.trusted_keys = keys;
        Ok(core)
    }

    /// Öffnet zusätzlich ein Geländepaket, wie das CLI es mit `--terrain`
    /// tut. Angenommen wird es nur, wenn seine Signatur zu einem Schlüssel
    /// passt, dem dieser Kern vertraut, und jede Datei ihre Prüfsumme hat.
    /// Eine Route steht danach mit Gelände neu da.
    pub fn open_terrain(&mut self, package: &Path) -> Result<(), CoreError> {
        let manifest = open_checked(package, &self.trusted_keys, FileCheck::Full)?;
        if !manifest
            .files
            .iter()
            .any(|file| file.path == crate::library::TERRAIN_FILE)
        {
            return Err(CoreError::NotTerrain);
        }
        let store = TerrainStore::open(&package.join(crate::library::TERRAIN_FILE))?;
        self.terrain = Some(Terrain {
            store,
            directory: package.to_owned(),
        });
        self.replan()
    }

    /// Kern über einer schon geöffneten Datenbank, für Tests und Werkzeuge.
    /// `data` sagt, woher die Daten stammen.
    #[must_use]
    pub fn with_store(nav: NavStore, data: DataStatus) -> Self {
        let mut core = Self::without_data(Vec::new());
        core.nav = Some(Nav {
            store: nav,
            data,
            directory: None,
            points: None,
        });
        core
    }

    fn without_data(trusted_keys: Vec<[u8; 32]>) -> Self {
        Self {
            nav: None,
            terrain: None,
            library: Library::empty(),
            library_root: None,
            trusted_keys,
            load_problems: Vec::new(),
            route: TrackedRoute::default(),
            suspended: None,
            book: FlightBook::default(),
            flight: FlightSetup::default(),
            extras: FlightExtras::default(),
            plan_clock: None,
            pending_route: None,
            qnh: None,
            weather: WeatherBook::default(),
            winds: WindsBook::default(),
            logbook: Logbook::default(),
            notams: NotamBook::default(),
            notam_feed: NotamFeed::default(),
            updates: Updates::default(),
            data_updated: None,
            layers: LayerChoice::default(),
            // Die App öffnet mit der Karte (UX-044).
            plan_place: PlanPlace {
                view: PlanView::Map,
                step: PlanStep::default(),
            },
            plan_return: None,
            plan_profile: None,
            pages: PageStack::default(),
            sheets: SheetStack::default(),
            arrival: ArrivalWatch::default(),
            route_undo: Vec::new(),
            debrief_view: PlanView::Map,
            receiver: Receiver::default(),
            qnh_checked_at: None,
            position: PositionTracker::new(),
            simulation: None,
            simulation_ended_at: None,
            alerts: AlertMonitor::default(),
            alerts_at: None,
            alerts_failed: false,
            contacts: HashMap::new(),
            session: Session::default(),
            next_zone: None,
            next_zone_at: None,
            next_zone_pending: None,
            last_clock: Cell::new(None),
            last_track: TrueCourse::NORTH,
            orientation: Orientation::default(),
            follow: true,
            inspected: None,
            focus: None,
        }
    }

    /// Startet den Kern über der Paketablage `library_root`, wie die App es
    /// tut. Die Ablage darf leer sein oder fehlen; dann gibt es keine Daten,
    /// und die Anzeige sagt das.
    ///
    /// Benutzt werden nur Pakete, deren Signatur zu einem Schlüssel der App
    /// passt. Dateien bis [`QUICK_CHECK_BYTES`] werden dabei mit Prüfsumme
    /// geprüft, größere gegen ihre Größe; die volle Prüfung leistet
    /// [`Library::scan`] mit [`FileCheck::Full`] und danach
    /// [`Core::adopt_library`]. Pakete, zu denen ein neueres geprüftes
    /// vorliegt, werden entfernt.
    pub fn start(library_root: &Path) -> Result<Self, CoreError> {
        Self::start_trusting(library_root, &[])
    }

    /// Wie [`Core::start`], vertraut aber zusätzlich den Schlüsseln in
    /// `also_trusted`. Für Tests mit selbst gebauten Paketen.
    pub fn start_trusting(
        library_root: &Path,
        also_trusted: &[[u8; 32]],
    ) -> Result<Self, CoreError> {
        let mut keys = trusted_package_keys()?;
        keys.extend_from_slice(also_trusted);
        let mut core = Self::without_data(keys);
        core.library_root = Some(library_root.to_owned());

        let library = core.scan_library()?;
        core.adopt_library(library);
        // Aufgeräumt wird erst, nachdem die Navigationsdaten sich öffnen
        // ließen: Ein neuer Stand, den diese App nicht lesen kann, kostet
        // so nie den davor (APP-008).
        let superseded: Vec<PathBuf> = core
            .library
            .superseded()
            .into_iter()
            .map(|package| package.directory.clone())
            .collect();
        for directory in &superseded {
            // Bleibt ein alter Ordner liegen, schadet das nicht: Er wird
            // nicht benutzt.
            let _ = std::fs::remove_dir_all(directory);
        }
        core.library.forget(&superseded);
        // Ein NOTAM-Paket, das schon in der Ablage liegt, gilt ab dem Start.
        core.load_notams();
        Ok(core)
    }

    /// Öffnet ein NOTAM-Paket, wie das CLI es mit `--notams` tut.
    /// Angenommen wird es nur, wenn seine Signatur zu einem Schlüssel
    /// passt, dem dieser Kern vertraut, und jede Datei ihre Prüfsumme hat.
    pub fn open_notams(&mut self, package: &Path) -> Result<(), CoreError> {
        let (file, manifest) = self.read_notam_package(package)?;
        self.adopt_notams(&file, &manifest);
        Ok(())
    }

    /// Prüft ein NOTAM-Paket und liest seine Datei.
    fn read_notam_package(
        &self,
        package: &Path,
    ) -> Result<(ofd_notam::NotamFile, Manifest), CoreError> {
        let manifest = open_checked(package, &self.trusted_keys, FileCheck::Full)?;
        if !manifest.files.iter().any(|file| file.path == NOTAM_FILE) {
            return Err(CoreError::NotNotams);
        }
        let path = package.join(NOTAM_FILE);
        let json = std::fs::read_to_string(&path).map_err(|err| PackageError::Io {
            path,
            detail: err.to_string(),
        })?;
        Ok((ofd_notam::NotamFile::parse(&json)?, manifest))
    }

    fn adopt_notams(&mut self, file: &ofd_notam::NotamFile, manifest: &Manifest) {
        let license = manifest
            .sources
            .first()
            .map(|source| source.license.clone())
            .unwrap_or_default();
        self.adopt_notam_file(file, &manifest.version, &license);
    }

    /// Übernimmt NOTAMs aus einer schon gelesenen Datei, ohne Paket und
    /// ohne Prüfung der Signatur. Für Tests und Werkzeuge, wie
    /// [`Core::with_store`]; die App lädt nur geprüfte Pakete.
    pub fn adopt_notam_file(&mut self, file: &ofd_notam::NotamFile, version: &str, license: &str) {
        self.notams.load(file, version, license);
        self.resolve_notam_areas();
    }

    /// Sucht zu den Gebieten, die die NOTAMs nennen, die Lufträume der
    /// Navigationsdaten (ARS-001).
    fn resolve_notam_areas(&mut self) {
        let Some(nav) = &self.nav else {
            self.notams.resolve_areas(|_| Vec::new());
            return;
        };
        let store = &nav.store;
        self.notams
            .resolve_areas(|designator| store.airspaces_named(designator).unwrap_or_default());
    }

    /// Liest das neueste geprüfte NOTAM-Paket der Paketablage, wenn es
    /// neuer ist als der Bestand, und räumt ältere weg. Ein Paket, das die
    /// Prüfung nicht besteht, wird nie benutzt; der Grund steht im Stand.
    fn load_notams(&mut self) {
        let Some(root) = self.library_root.clone() else {
            return;
        };
        let Ok(entries) = std::fs::read_dir(&root) else {
            return;
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.starts_with(NOTAM_PACKAGE_PREFIX))
            .collect();
        names.sort();

        let mut newest: Option<(String, ofd_notam::NotamFile, Manifest)> = None;
        let mut older: Vec<String> = Vec::new();
        let mut problem = None;
        for name in names {
            match self.read_notam_package(&root.join(&name)) {
                Ok((file, manifest)) => {
                    let is_newer = newest
                        .as_ref()
                        .is_none_or(|(_, best, _)| file.fetched > best.fetched);
                    if is_newer {
                        older.extend(newest.take().map(|(name, _, _)| name));
                        newest = Some((name, file, manifest));
                    } else {
                        older.push(name);
                    }
                }
                Err(err) => problem = Some(format!("Paket {name} abgelehnt: {err}")),
            }
        }
        if let Some((_, file, manifest)) = &newest
            && self.notams.fetched() != Some(file.fetched_at())
        {
            self.adopt_notams(file, manifest);
        }
        self.notams.note_problem(problem);
        for name in older {
            // Bleibt ein alter Ordner liegen, schadet das nicht: Benutzt
            // wird immer der neueste Abruf.
            let _ = std::fs::remove_dir_all(root.join(name));
        }
    }

    fn scan_library(&self) -> Result<Library, PackageError> {
        match &self.library_root {
            Some(root) => Library::scan(
                root,
                &self.trusted_keys,
                FileCheck::Quick {
                    full_up_to: QUICK_CHECK_BYTES,
                },
            ),
            None => Ok(Library::empty()),
        }
    }

    /// Die Schlüssel, denen dieser Kern vertraut.
    #[must_use]
    pub fn trusted_keys(&self) -> &[[u8; 32]] {
        &self.trusted_keys
    }

    /// Der Ordner der Paketablage, wenn der Kern über einer gestartet ist.
    #[must_use]
    pub fn library_root(&self) -> Option<&Path> {
        self.library_root.as_deref()
    }

    /// Übernimmt einen neu gelesenen Stand der Ablage und öffnet
    /// Navigationsdaten und Gelände neu, wenn sich ihr Paket geändert hat.
    /// Fällt ein Paket weg, etwa weil die volle Prüfung es abgelehnt hat,
    /// wird es ab sofort nicht mehr benutzt.
    ///
    /// Zwei Regeln gelten dabei (APP-008). Im Bereich Flug und solange das
    /// Flugzeug rollt oder fliegt, bleibt jedes Paket in Gebrauch, das es
    /// war; ein neueres wartet, bis [`Core::settle_data`] es nach dem Flug
    /// übernimmt. Und lassen sich neue Navigationsdaten nicht öffnen, etwa
    /// weil diese App ihr Schema nicht kennt, bleibt der Stand davor.
    pub fn adopt_library(&mut self, mut library: Library) {
        self.load_problems.clear();
        if self.session.holds_data() {
            let in_use: Vec<_> = PackageKind::ALL
                .into_iter()
                .filter_map(|kind| self.library.current(kind))
                .map(|package| package.id.clone())
                .collect();
            library.hold(in_use);
        }

        // Die Navigationsdaten, die jetzt gelten sollen: die offenen, wenn
        // ihr Paket gewählt bleibt, sonst das erste gewählte Paket, das sich
        // öffnen lässt.
        let mut opened = None;
        let same_nav = loop {
            let Some(package) = library.current(PackageKind::Navdata) else {
                break self.nav.is_none();
            };
            if self
                .nav
                .as_ref()
                .is_some_and(|nav| nav.directory.as_deref() == Some(&*package.directory))
            {
                break true;
            }
            match NavStore::open(&package.directory.join(NAVDATA_FILE)) {
                Ok(store) => {
                    opened = Some((store, package.clone()));
                    break false;
                }
                Err(err) => {
                    self.load_problems.push(unusable(package, &err));
                    let id = package.id.clone();
                    library.mark_unusable(&id);
                }
            }
        };
        if !same_nav {
            let version_before = self
                .library
                .current(PackageKind::Navdata)
                .filter(|_| self.nav.is_some())
                .map(|package| package.id.version.clone());
            // Die Route überlebt den Wechsel der Daten: Sie wird gesichert
            // und gegen die neuen Daten wiederhergestellt. Was sich dabei
            // geändert hat, steht danach in ihren Hinweisen.
            let saved = self.route.state.snapshot();
            let saved_behind = self
                .suspended
                .as_ref()
                .and_then(|route| route.state.snapshot());
            self.nav = None;
            self.route = TrackedRoute::default();
            self.suspended = None;
            // Der Stand vor einer Änderung gehörte zu den alten Daten.
            self.route_undo.clear();
            // Warnungen und Frequenzen gehören zu den alten Daten.
            self.alerts.reset();
            self.alerts_at = None;
            self.alerts_failed = false;
            self.contacts.clear();
            self.next_zone = None;
            self.next_zone_at = None;
            self.next_zone_pending = None;
            // Eine Hervorhebung zeigt einen Luftraum der alten Daten.
            self.focus = None;
            if let Some((store, package)) = opened {
                // Ein neuerer Stand hat einen älteren abgelöst: Das sagt
                // die App dem Piloten einmal (APP-008).
                if version_before.is_some_and(|before| {
                    compare_versions(&package.id.version, &before) == Ordering::Greater
                }) {
                    self.data_updated = Some(DataUpdated {
                        as_of: package.manifest.oldest_data(),
                        at: self.last_clock.get().map(|clock| clock.monotonic),
                    });
                }
                self.nav = Some(Nav {
                    store,
                    data: package.manifest.clone().into(),
                    directory: Some(package.directory.clone()),
                    points: None,
                });
            }
            // Lässt sich die Route mit den neuen Daten nicht mehr bauen,
            // bleibt sie leer; der Pilot sieht das an der Karte.
            if let Some(snapshot) = saved_behind.or(saved).or(self.pending_route.clone()) {
                // Gelingt es jetzt, wartet nichts mehr.
                if self.edit_route(RouteEdit::Restore { snapshot }).is_ok() {
                    self.pending_route = None;
                }
            }
        }

        let terrain = library.current(PackageKind::Terrain);
        let same_terrain = match (&self.terrain, terrain) {
            (Some(open), Some(package)) => open.directory == package.directory,
            (None, None) => true,
            _ => false,
        };
        if !same_terrain {
            self.terrain = None;
            if let Some(package) = terrain
                && let Some(file) = package.data_file()
            {
                match TerrainStore::open(&file) {
                    Ok(store) => {
                        self.terrain = Some(Terrain {
                            store,
                            directory: package.directory.clone(),
                        });
                    }
                    Err(err) => self.load_problems.push(unusable(package, &err)),
                }
            }
            // Mit neuem Gelände stehen Abstand und Grenzen über Grund der
            // Route neu da. Scheitert das, bleibt die Route, wie sie war.
            let _ = self.replan();
        }
        self.library = library;
        if !same_nav {
            // Die Gebiete der NOTAMs gehören zu den alten Daten.
            self.resolve_notam_areas();
        }
    }

    /// Übernimmt einen geladenen Stand, der gewartet hat, wenn die Daten
    /// jetzt wechseln dürfen (APP-008), und merkt sich die Uhr zu einem
    /// Wechsel, der ohne Uhr geschah.
    fn settle_data(&mut self, clock: &Clock) {
        if !self.library.waiting().is_empty() && !self.session.holds_data() {
            let mut library = self.library.clone();
            library.release();
            self.adopt_library(library);
        }
        if let Some(update) = &mut self.data_updated
            && update.at.is_none()
        {
            update.at = Some(clock.monotonic);
        }
    }

    /// Die Meldungen zum Nachsehen nach neuen Daten (APP-008): der Wechsel
    /// auf neuere Luftfahrtdaten, kurz, und die Angebote großer Pakete.
    /// Angeboten wird nur in Planung und Nachbereitung und nur, solange das
    /// Flugzeug steht.
    fn update_messages(&self, now: Duration) -> Vec<crate::messages::Message> {
        let mut list = Vec::new();
        if let Some(update) = self.data_updated
            && update
                .at
                .is_none_or(|at| now.saturating_sub(at) <= updates::UPDATED_NOTICE)
        {
            list.push(updates::updated_message(update.as_of));
        }
        if !self.session.holds_data() {
            list.extend(self.updates.offers().iter().map(updates::offer_message));
        }
        list
    }

    /// Stand des Nachsehens nach neuen Daten für die Anzeige unter
    /// „Einstellungen“ (APP-008).
    #[must_use]
    pub fn update_status(&self, clock: Clock, expensive: bool) -> UpdateStatus {
        let waiting = self.library.waiting();
        let waiting = waiting
            .iter()
            .find(|package| package.id.kind == PackageKind::Navdata)
            .or(waiting.first())
            .map(|package| package.id.version.as_str());
        self.updates
            .status(unix_whole_seconds(&clock), expensive, waiting)
    }

    /// Sichert die Wahl „Nur im WLAN laden“, das letzte Nachsehen und was
    /// der Pilot auf später verschoben hat, für
    /// [`Command::RestoreUpdates`] nach einem Neustart.
    #[must_use]
    pub fn updates_snapshot(&self) -> String {
        self.updates.snapshot()
    }

    /// Führt einen Command aus.
    pub fn execute(&mut self, command: Command) -> Result<Outcome, CoreError> {
        let outcome = self.run(command);
        // Was ein Command gelöscht oder gewechselt hat, nimmt sein Blatt
        // mit (UX-030).
        self.settle_sheets();
        outcome
    }

    fn run(&mut self, command: Command) -> Result<Outcome, CoreError> {
        match command {
            Command::DescribeData => {
                let nav = self.nav.as_ref().ok_or(CoreError::NoNavdata)?;
                Ok(Outcome::Data(nav.data.clone()))
            }
            Command::PlanRoute(parameters) => {
                let plan = self.plan_route(&parameters)?;
                Ok(Outcome::RoutePlanned(Box::new(plan)))
            }
            Command::ReloadData => {
                let library = self.scan_library()?;
                self.adopt_library(library);
                Ok(Outcome::Done)
            }
            Command::ReportPosition(fix) => {
                // Die Höhe vom Gerät füllt die Lücke, wenn der Empfänger
                // seine nicht über dem Meer nennt.
                self.receiver
                    .note_device_altitude(fix.gnss_altitude, fix.time);
                // Die Position des Empfängers geht der des Geräts vor
                // (TRF-006); bleibt sie aus, zählt dieser Fix wieder.
                if self.receiver.leads(fix.time) {
                    return Ok(Outcome::Ignored);
                }
                // Läuft die Simulation, wird der Fix nicht zur Position.
                // Zeigt er, dass das Flugzeug wirklich rollt oder fliegt,
                // endet die Simulation von selbst (UX-040).
                if self.simulation.is_some() {
                    return Ok(if self.watch_real_movement(fix) {
                        Outcome::Done
                    } else {
                        Outcome::Ignored
                    });
                }
                match self.take_fix(fix) {
                    // Der Fix ist älter als der letzte vom Empfänger.
                    Err(CoreError::Position(PositionError::OutOfOrder))
                        if self.receiver.heard(fix.time) =>
                    {
                        Ok(Outcome::Ignored)
                    }
                    other => other.map(|()| Outcome::Done),
                }
            }
            Command::ReportPositionUnavailable { time } => {
                if self.simulation.is_some() || self.receiver.leads(time) {
                    return Ok(Outcome::Ignored);
                }
                self.position.report_unavailable(time);
                Ok(Outcome::Done)
            }
            Command::StartSimulation { clock } => {
                self.last_clock.set(Some(clock));
                if self.simulation.is_some() {
                    return Ok(Outcome::Ignored);
                }
                // Eine echte Position darf nie hinter einer simulierten
                // verschwinden: Rollt oder fliegt das Flugzeug, gibt es
                // keine Simulation. Ein Flug in der Luft gilt dabei auch
                // ohne Position weiter; er muss erst beendet sein. Dass das
                // Flugzeug rollt, zählt nur, solange eine echte Position
                // gilt: Ohne sie gibt es nichts zu verdecken, und kehrt sie
                // zurück, endet die Simulation von selbst.
                let status = self.session.status(clock.monotonic);
                let in_flight = status.flight.is_some_and(|flight| flight.times.airborne);
                let position_known = self.position.state(clock.monotonic).valid_fix().is_some();
                if in_flight {
                    return Err(CoreError::SimulationDuringFlight);
                }
                if status.moving && position_known {
                    return Err(CoreError::SimulationWhileMoving);
                }
                let flight = self.simulated_whole_flight(clock.monotonic)?;
                self.change_source(Some(flight));
                let phase_before = self.session.phase();
                self.session.set_phase(Phase::Fly, true, &clock);
                if self.session.phase() != phase_before {
                    self.phase_changed();
                }
                Ok(Outcome::Done)
            }
            Command::PauseSimulation { time } => match &mut self.simulation {
                Some(simulation) if simulation.paused_at.is_none() => {
                    simulation.paused_at = Some(time);
                    Ok(Outcome::Done)
                }
                _ => Ok(Outcome::Ignored),
            },
            Command::ResumeSimulation { time } => {
                let Some(simulation) = &mut self.simulation else {
                    return Ok(Outcome::Ignored);
                };
                let Some(paused_at) = simulation.paused_at.take() else {
                    return Ok(Outcome::Ignored);
                };
                // Alles Weitere geschieht um die Pause später.
                simulation.flight.delay(time.saturating_sub(paused_at));
                Ok(Outcome::Done)
            }
            Command::EndSimulation { clock } => {
                self.last_clock.set(Some(clock));
                if self.simulation.is_none() {
                    return Ok(Outcome::Ignored);
                }
                // Der simulierte Flug endet hier und steht, wenn er
                // abgehoben ist, als simuliert im Logbuch.
                self.end_flight(&clock);
                self.change_source(None);
                // Zurück in die Planung, auf das Briefing, wo die
                // Simulation gestartet wurde.
                let phase_before = self.session.phase();
                self.session.set_phase(Phase::Plan, true, &clock);
                if self.session.phase() != phase_before {
                    self.phase_changed();
                }
                self.pages.clear();
                self.sheets.clear();
                self.plan_place = PlanPlace {
                    view: PlanView::Page,
                    step: PlanStep::Briefing,
                };
                self.focus = None;
                Ok(Outcome::Done)
            }
            Command::SetSimulation { on, time } => {
                if on == self.simulation.is_some() {
                    return Ok(Outcome::Ignored);
                }
                let flight = if on {
                    Some(self.simulated_flight(time)?)
                } else {
                    None
                };
                self.change_source(flight);
                Ok(Outcome::Done)
            }
            Command::SimulateFlight { time } => {
                let flight = self.simulated_whole_flight(time)?;
                self.change_source(Some(flight));
                Ok(Outcome::Done)
            }
            Command::AdvanceSimulation { time } => {
                let Some(simulation) = &self.simulation else {
                    return Ok(Outcome::Ignored);
                };
                // Angehalten steht das Flugzeug, wo es beim Anhalten war.
                // Der Fix kommt trotzdem mit der Zeit von jetzt: Die
                // Position bleibt gültig, und die Anzeige bleibt stehen.
                let at = simulation.paused_at.unwrap_or(time);
                let flight = &simulation.flight;
                let mut fix = flight.fix_at(at).map_err(|err| CoreError::Simulation {
                    detail: err.to_string(),
                })?;
                fix.time = time;
                // Am Boden folgt das simulierte Flugzeug dem Gelände, wie
                // ein echtes es tut.
                if flight.on_ground_at(at)
                    && let Some(ground) = self.ground_at(fix.position)
                {
                    fix.gnss_altitude = Some(ground);
                }
                self.take_fix(fix)?;
                Ok(Outcome::Done)
            }
            Command::SetPhase {
                phase,
                confirmed,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                let before = self.session.last_flight();
                let phase_before = self.session.phase();
                let change = self.session.set_phase(phase, confirmed, &clock);
                if self.session.phase() != phase_before {
                    self.phase_changed();
                }
                // „Flug beenden“.
                self.keep_ended_flight(before);
                // Wer in die Planung wechselt, steht auf der Seite, im
                // Schritt von zuletzt (UX-010).
                if change == PhaseChange::Set(Phase::Plan) {
                    self.plan_place.view = PlanView::Page;
                }
                Ok(Outcome::Phase(change))
            }
            Command::RestoreSession { snapshot, clock } => {
                self.last_clock.set(Some(clock));
                self.session = Session::restored(&snapshot, &clock)?;
                Ok(Outcome::Phase(crate::phase::PhaseChange::Set(
                    self.session.phase(),
                )))
            }
            Command::SetOrientation(orientation) => {
                self.orientation = orientation;
                Ok(Outcome::Done)
            }
            Command::SetFollow(follow) => {
                self.follow = follow;
                Ok(Outcome::Done)
            }
            Command::SetTheme(choice) => {
                self.layers.theme = choice;
                Ok(Outcome::Done)
            }
            Command::InspectMap(parameters) => {
                self.last_clock.set(Some(parameters.clock));
                let points = self.points()?;
                let inspection = self.inspect(&parameters, &points)?;
                self.inspected = Some(parameters.position);
                // „Was ist hier“ ist ein Blatt über der Karte (UX-030); es
                // legt sich über das sichtbare.
                self.sheets.open(Sheet::Inspection, String::new());
                Ok(Outcome::Inspected(Box::new(inspection)))
            }
            Command::ClearInspection => {
                self.inspected = None;
                self.sheets.close_kind(SheetKind::Inspection);
                Ok(Outcome::Done)
            }
            Command::FocusMap(target) => {
                let focus = self.focus_on(&target)?;
                self.focus = Some(focus.clone());
                // In der Planung zeigt die Karte, was gewählt ist; „Plan“
                // führt in denselben Schritt zurück (UX-010, PLN-009).
                if self.session.phase() == Phase::Plan {
                    self.plan_place.view = PlanView::Map;
                }
                // Was eine Zeile zeigt, liegt auf der Karte: Die Seiten
                // gehen zu, und in der Nachbereitung kommt die Karte hervor
                // (UX-021).
                self.pages.clear();
                self.debrief_view = PlanView::Map;
                Ok(Outcome::Focus(Box::new(focus)))
            }
            Command::ClearFocus => {
                self.focus = None;
                Ok(Outcome::Done)
            }
            Command::CreateAircraft { profile, clock } => {
                self.last_clock.set(Some(clock));
                let id = self.book.create_aircraft(profile, clock.utc)?;
                Ok(Outcome::Hangar(self.hangar(Some(id))))
            }
            Command::UpdateAircraft { id, profile, clock } => {
                self.last_clock.set(Some(clock));
                self.book.update_aircraft(id, profile, clock.utc)?;
                if self.flight.aircraft == Some(id) {
                    self.plan_clock = Some(clock);
                    self.replan()?;
                }
                Ok(Outcome::Hangar(self.hangar(Some(id))))
            }
            Command::DuplicateAircraft { id, clock } => {
                self.last_clock.set(Some(clock));
                let copy = self.book.duplicate_aircraft(id, clock.utc)?;
                Ok(Outcome::Hangar(self.hangar(Some(copy))))
            }
            Command::DeleteAircraft { id } => {
                self.book.delete_aircraft(id)?;
                self.close_missing_pages();
                if self.flight.aircraft == Some(id) {
                    self.flight.aircraft = None;
                    self.extras = self.extras.for_other_aircraft();
                    self.replan()?;
                }
                Ok(Outcome::Hangar(self.hangar(None)))
            }
            Command::ListAircraft => Ok(Outcome::Hangar(self.hangar(None))),
            Command::SetFlightAircraft { aircraft, clock } => {
                if let Some(id) = aircraft {
                    self.book
                        .aircraft_by_id(id)
                        .ok_or(CoreError::UnknownAircraft { id })?;
                    self.book.remember_aircraft(id);
                }
                // Beladung und Haken gehören zum Flugzeug: Mit einem anderen
                // beginnen sie leer.
                let before = self.extras.clone();
                if self.flight.aircraft != aircraft {
                    self.extras = self.extras.for_other_aircraft();
                }
                let changed = self.change_flight(clock, |flight| flight.aircraft = aircraft);
                if changed.is_err() {
                    self.extras = before;
                }
                changed
            }
            Command::SetDeparture { time, clock } => {
                self.change_flight(clock, |flight| flight.departure = time)
            }
            Command::SetFuelOnBoard { fuel, clock } => {
                let usable = self
                    .flight
                    .aircraft
                    .and_then(|id| self.book.aircraft_by_id(id))
                    .and_then(|aircraft| aircraft.profile.usable_fuel);
                if let (Some(on_board), Some(usable)) = (fuel, usable)
                    && on_board > usable
                {
                    return Err(CoreError::Fuel(FuelError::MoreThanTank {
                        on_board,
                        usable,
                    }));
                }
                self.change_flight(clock, |flight| flight.fuel_on_board = fuel)
            }
            Command::FillTank { clock } => {
                let usable = self
                    .flight
                    .aircraft
                    .and_then(|id| self.book.aircraft_by_id(id))
                    .and_then(|aircraft| aircraft.profile.usable_fuel)
                    .ok_or(CoreError::TankUnknown)?;
                self.change_flight(clock, |flight| flight.fuel_on_board = Some(usable))
            }
            Command::SetFlightReserve { reserve, clock } => {
                if reserve.is_some_and(|reserve| reserve > ofd_flight::MAX_RESERVE) {
                    return Err(CoreError::InvalidReserve);
                }
                self.change_flight(clock, |flight| flight.reserve = reserve)
            }
            Command::SetWind { wind, clock } => {
                self.change_flight(clock, |flight| flight.wind = wind)
            }
            Command::NewFlight { clock } => {
                self.begin_flight_change(clock);
                let setup = FlightSetup {
                    aircraft: self.book.last_aircraft(),
                    ..FlightSetup::default()
                };
                self.book.add_and_open(setup, None, Some(clock.utc));
                self.load_current_flight();
                self.flight_opened(&clock);
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::OpenFlight { id, clock } => {
                self.begin_flight_change(clock);
                self.book.open(id)?;
                self.load_current_flight();
                self.flight_opened(&clock);
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::DuplicateFlight { id, clock } => self.copy_flight(id, clock, false),
            Command::ReturnFlight { id, clock } => self.copy_flight(id, clock, true),
            Command::DeleteFlight { id, clock } => {
                self.begin_flight_change(clock);
                self.book.flight(id)?;
                let was_current = self.book.current() == id;
                let next = self.book.most_recent(id);
                self.book.remove(id)?;
                if was_current {
                    match next {
                        Some(next) => {
                            self.book.open(next)?;
                        }
                        None => {
                            let setup = FlightSetup {
                                aircraft: self.book.last_aircraft(),
                                ..FlightSetup::default()
                            };
                            self.book.add_and_open(setup, None, Some(clock.utc));
                        }
                    }
                    self.load_current_flight();
                }
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::ListFlights => Ok(Outcome::Flights(self.flight_list())),
            Command::RestoreFlights { snapshot, clock } => {
                let book = FlightBook::restored(&snapshot)?;
                self.last_clock.set(Some(clock));
                self.plan_clock = Some(clock);
                self.book = book;
                // Was die App beim Start wiederherstellt, wählt keine
                // Ansicht: Die Karte bleibt stehen (UX-044).
                let view = self.plan_place.view;
                self.load_current_flight();
                self.plan_place.view = view;
                self.close_missing_pages();
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::AdoptLegacyPlanning { legacy, clock } => {
                self.begin_flight_change(clock);
                if !self.book.is_untouched() {
                    return Ok(Outcome::Ignored);
                }
                let view = self.plan_place.view;
                self.adopt_legacy(legacy, &clock)?;
                self.plan_place.view = view;
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::EditRoute(edit) => {
                if self.session.phase().content().route_changes {
                    self.change_route_in_flight(edit)?;
                } else {
                    self.edit_route(edit)?;
                    // Zurücknehmen lässt sich nur, was im Flug geändert
                    // wurde (UX-031).
                    self.route_undo.clear();
                }
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::UndoRouteChange => {
                let undo = self.route_undo.pop().ok_or(CoreError::NothingToUndo)?;
                self.route = undo.route;
                self.suspended = undo.suspended;
                // Inzwischen können sich Wind, QNH oder Flughöhe geändert
                // haben. Lässt sich nicht neu rechnen, gilt der Stand von
                // vorher.
                let _ = self.replan();
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::DescribeRoute => Ok(Outcome::Route(Box::new(self.route_status()))),
            Command::HitRoute { position, radius } => {
                Ok(Outcome::RouteHit(self.route.state.hit(position, radius)))
            }
            Command::Search { text, near, clock } => {
                let near = near.or_else(|| self.ownship(&clock).map(|ownship| ownship.position));
                let points = self.points()?;
                let nav = self.nav.as_ref().ok_or(CoreError::NoNavdata)?;
                Ok(Outcome::Found {
                    hits: points.search(&text, near, MAX_SEARCH_HITS),
                    data: nav.data.clone(),
                })
            }
            Command::NearestAirports { from, clock } => {
                let ownship = self.ownship(&clock);
                // Flugzeiten gibt es nur von der eigenen Position aus.
                let speed = ownship
                    .filter(|_| from.is_none())
                    .and_then(|ownship| ownship.ground_speed)
                    .filter(|speed| speed.as_kt() >= MIN_TRACK_SPEED_KT);
                let altitude = ownship.and_then(|ownship| ownship.gnss_altitude);
                let from = from
                    .or(ownship.map(|ownship| ownship.position))
                    .ok_or(CoreError::NoPosition)?;
                let points = self.points()?;
                let nav = self.nav.as_ref().ok_or(CoreError::NoNavdata)?;
                let variation = magnetic_variation(from, altitude, &clock);
                let mut airports = points.nearest_airports(from, NEAREST_AIRPORTS, &landable);
                for entry in &mut airports {
                    entry.magnetic_bearing =
                        variation.map(|variation| entry.bearing.to_magnetic(variation));
                    entry.time = speed.and_then(|speed| speed.time_for(entry.distance).ok());
                }
                Ok(Outcome::Nearest {
                    airports,
                    from,
                    data: nav.data.clone(),
                })
            }
            Command::DescribeAirport(reference) => {
                let waypoint = self.resolve(&reference)?;
                let nav = self.nav.as_ref().ok_or(CoreError::NoNavdata)?;
                Ok(Outcome::Airport {
                    airport: waypoint.airport.ok_or(CoreError::NotAnAirport)?,
                    data: nav.data.clone(),
                })
            }
            Command::SetPlannedAltitude(altitude) => {
                self.flight.altitude = altitude;
                self.replan()?;
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::SetQnh(qnh) => {
                self.qnh = qnh;
                self.replan()?;
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::SetAlertSettings(settings) => {
                self.alerts.set_settings(settings);
                Ok(Outcome::Done)
            }
            Command::AcknowledgeAlerts { airspace } => {
                let airspace = airspace
                    .as_ref()
                    .map(|(source, record_id)| (*source, record_id.as_str()));
                Ok(Outcome::Acknowledged(self.alerts.acknowledge(airspace)))
            }
            Command::DescribeBriefing {
                clock,
                local_offset_s,
            } => {
                self.last_clock.set(Some(clock));
                Ok(Outcome::Briefing(self.briefing(&clock, local_offset_s)))
            }
            Command::DescribeProfile(request) => {
                self.last_clock.set(Some(request.clock));
                Ok(Outcome::Profile(Box::new(self.profile(&request)?)))
            }
            Command::PlanWeather { clock } => {
                self.last_clock.set(Some(clock));
                Ok(Outcome::WeatherPlan(self.weather.plan(&clock)))
            }
            Command::IngestWeather { kind, body, clock } => {
                self.last_clock.set(Some(clock));
                let points = self.points().ok();
                let load = self
                    .weather
                    .ingest(kind, &body, &clock, points.as_deref())?;
                self.qnh_may_have_changed();
                Ok(Outcome::WeatherLoaded(load))
            }
            Command::WeatherFailed {
                kind,
                status,
                retry_after,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                self.weather.failed(kind, status, retry_after, &clock);
                Ok(Outcome::Done)
            }
            Command::RestoreWeather { snapshot, clock } => {
                self.last_clock.set(Some(clock));
                let points = self.points().ok();
                self.weather.restore(&snapshot, &clock, points.as_deref())?;
                self.qnh_may_have_changed();
                Ok(Outcome::Done)
            }
            Command::SetAircraftFlightPlan { id, data, clock } => {
                self.last_clock.set(Some(clock));
                self.book.set_aircraft_flight_plan(id, data, clock.utc)?;
                Ok(Outcome::Hangar(self.hangar(Some(id))))
            }
            Command::SetFlightPlanDetails {
                persons,
                alternates,
                remarks,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                let (persons, alternates, remarks) =
                    crate::flights::checked_fpl_details(persons, &alternates, &remarks)?;
                let details = &mut self.extras.flight_plan;
                details.persons = persons;
                details.alternates = alternates;
                details.remarks = remarks;
                Ok(Outcome::FlightPlan(Box::new(self.flight_plan())))
            }
            Command::SetPilot(pilot) => {
                self.book.set_pilot(pilot)?;
                Ok(Outcome::FlightPlan(Box::new(self.flight_plan())))
            }
            Command::ResolveFlightPlanGap { stage, gap } => {
                let view = self.flight_plan();
                let target = view
                    .stages
                    .get(stage)
                    .ok_or(CoreError::UnknownStage { stage })?
                    .note(gap)
                    .ok_or(CoreError::FlightPlanGapClosed)?
                    .target;
                match target {
                    // Die Eingabe steht auf der Seite selbst.
                    FplTarget::Field(_) => {}
                    FplTarget::Plan(entry) => {
                        self.pages.clear();
                        self.plan_place = PlanPlace {
                            view: PlanView::Page,
                            step: entry.step(),
                        };
                        self.focus = None;
                        self.plan_return = Some(Page::FlightPlan);
                    }
                    // Die Angaben des Flugzeugs legen sich über die Seite:
                    // „Zurück“ führt wieder zum Flugplan.
                    FplTarget::Aircraft { aircraft, .. } => {
                        let page = Page::AircraftEdit {
                            aircraft: Some(aircraft),
                        };
                        self.check_page(page)?;
                        self.pages.open(page)?;
                    }
                }
                Ok(Outcome::FlightPlanTarget(target))
            }
            Command::MarkFlightPlan { stage, mark, clock } => {
                self.last_clock.set(Some(clock));
                let view = self.flight_plan();
                let current = view
                    .stages
                    .get(stage)
                    .ok_or(CoreError::UnknownStage { stage })?;
                let filed = &mut self.extras.flight_plan.filed;
                match mark {
                    FilingMark::NotFiled => filed.retain(|plan| plan.stage != stage),
                    FilingMark::Filed | FilingMark::Acknowledged => {
                        // Aufgegeben sein kann nur, was vollständig ist.
                        let message = current
                            .draft
                            .message
                            .clone()
                            .ok_or(CoreError::FlightPlanIncomplete)?;
                        // Wird nur die Bestätigung nachgetragen, bleibt der
                        // Zeitpunkt des Aufgebens.
                        let at = filed
                            .iter()
                            .find(|plan| plan.stage == stage && plan.message == message)
                            .map_or(clock.utc, |plan| plan.at);
                        filed.retain(|plan| plan.stage != stage);
                        filed.push(FiledPlan {
                            stage,
                            message,
                            at,
                            acknowledged: mark == FilingMark::Acknowledged,
                        });
                        filed.sort_by_key(|plan| plan.stage);
                    }
                }
                Ok(Outcome::FlightPlan(Box::new(self.flight_plan())))
            }
            Command::DescribeFlightPlan => Ok(Outcome::FlightPlan(Box::new(self.flight_plan()))),
            Command::ListLogbook => Ok(Outcome::Logbook(self.logbook.view())),
            Command::UpdateLogEntry { id, edit } => {
                self.logbook.update(id, &edit)?;
                Ok(Outcome::Logbook(self.logbook.view()))
            }
            Command::DeleteLogEntry { id } => {
                self.logbook.delete(id)?;
                self.close_missing_pages();
                Ok(Outcome::Logbook(self.logbook.view()))
            }
            Command::RestoreLogbook { snapshot } => {
                self.logbook = Logbook::restored(&snapshot)?;
                self.close_missing_pages();
                Ok(Outcome::Logbook(self.logbook.view()))
            }
            Command::ExportLogbook => Ok(Outcome::Export(self.logbook.csv())),
            Command::SetPlanView(view) => {
                self.plan_place.view = view;
                // Was die Karte hervorhebt, gehört zur Karte: Zurück auf
                // der Seite ist es zurückgenommen.
                if view == PlanView::Page {
                    self.focus = None;
                }
                Ok(Outcome::Done)
            }
            Command::SetPlanStep(step) => {
                self.plan_place = PlanPlace {
                    view: PlanView::Page,
                    step,
                };
                self.focus = None;
                Ok(Outcome::Done)
            }
            Command::SetPlanProfile { open } => {
                self.plan_profile = Some(open);
                Ok(Outcome::Done)
            }
            Command::DescribePlanPage {
                clock,
                local_offset_s,
            } => {
                self.last_clock.set(Some(clock));
                Ok(Outcome::PlanPage(Box::new(
                    self.plan_page(&clock, local_offset_s),
                )))
            }
            Command::OpenPage(page) => {
                self.check_page(page)?;
                self.pages.open(page)?;
                // Wer eine Seite öffnet, ist nicht mehr auf dem Weg zurück
                // zu einer anderen (FPL-002). Die Seiten des Flugzeugs
                // gehören zum Schritt „Flugzeug“ der Planung: Wer dort ein
                // Flugzeug wählt oder ändert, schließt die Lücke und behält
                // den Weg zurück.
                if !page.kind().of_aircraft() {
                    self.plan_return = None;
                }
                // Eine Seite, die für sich steht, lässt kein Blatt unter
                // sich zurück (UX-030). Unter einer Unterseite bleibt es:
                // Nach „Zurück“ stehen die Checklisten wieder da.
                if page.kind().stands_alone() {
                    self.sheets.clear();
                }
                Ok(Outcome::Done)
            }
            Command::OpenSheet(sheet) => {
                let name = self.check_sheet(&sheet)?;
                // Wer das Blatt zum Zielplatz selbst öffnet, braucht die
                // Meldung nicht mehr, die es anbietet (UX-041).
                if let Sheet::Airport { key } = &sheet {
                    self.arrival.opened(key);
                }
                // Ein Blatt liegt über dem Bereich, nicht über einer Seite.
                self.pages.clear();
                self.sheets.open(sheet, name);
                Ok(Outcome::Done)
            }
            Command::SheetBack => {
                self.sheets.back();
                Ok(Outcome::Done)
            }
            Command::CloseSheets => {
                self.sheets.clear();
                Ok(Outcome::Done)
            }
            Command::SetSheetHeight(height) => {
                self.sheets.set_height(height)?;
                Ok(Outcome::Done)
            }
            Command::PageBack => {
                self.pages.back();
                Ok(Outcome::Done)
            }
            Command::ClosePages => {
                self.pages.clear();
                Ok(Outcome::Done)
            }
            Command::SetDebriefView(view) => {
                self.debrief_view = view;
                // Wie in der Planung: Was die Karte hervorhebt, gehört zur
                // Karte.
                if view == PlanView::Page {
                    self.focus = None;
                }
                Ok(Outcome::Done)
            }
            Command::DescribeDebrief { local_offset_s } => Ok(Outcome::DebriefPage(Box::new(
                self.debrief_page(local_offset_s),
            ))),
            Command::PlanWinds { clock } => {
                self.last_clock.set(Some(clock));
                let need = self.winds_need(&clock);
                Ok(Outcome::WindsPlan(self.winds.plan(need.as_ref(), &clock)))
            }
            Command::IngestWinds { body, clock } => {
                self.last_clock.set(Some(clock));
                let load = self.winds.ingest(&body, &clock)?;
                self.winds_changed(clock);
                Ok(Outcome::WindsLoaded(load))
            }
            Command::WindsFailed {
                status,
                retry_after,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                self.winds.failed(status, retry_after, &clock);
                Ok(Outcome::Done)
            }
            Command::RestoreWinds { snapshot, clock } => {
                self.last_clock.set(Some(clock));
                self.winds.restore(&snapshot, &clock)?;
                self.winds_changed(clock);
                Ok(Outcome::Done)
            }
            Command::LoadNotams { clock } => {
                self.last_clock.set(Some(clock));
                self.load_notams();
                Ok(Outcome::NotamsLoaded(self.notam_status(clock)))
            }
            Command::PlanNotamFeed {
                staging,
                eager,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                if self.library_root.is_none() {
                    // Ohne Paketablage hätte ein geholtes Paket keinen
                    // Platz; dann wird auch nichts verlangt.
                    return Ok(Outcome::NotamFeedPlan(FeedPlan {
                        requests: Vec::new(),
                        next_check: notam_feed::CHECK_EVERY,
                    }));
                }
                let plan = self.notam_feed.plan(clock.monotonic, &staging, eager)?;
                Ok(Outcome::NotamFeedPlan(plan))
            }
            Command::AdvanceNotamFeed { staging, clock } => {
                self.last_clock.set(Some(clock));
                let root = self.library_root.clone().ok_or(CoreError::NoLibrary)?;
                let current = self.notams.package().map(str::to_owned);
                let progress = self.notam_feed.advance(
                    clock.monotonic,
                    &staging,
                    &root,
                    &self.trusted_keys,
                    current.as_deref(),
                )?;
                if matches!(progress, FeedProgress::Installed { .. }) {
                    self.load_notams();
                }
                Ok(Outcome::NotamFeedProgress(progress))
            }
            Command::NotamFeedFailed {
                status,
                retry_after,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                self.notam_feed.failed(status, retry_after, clock.monotonic);
                Ok(Outcome::Done)
            }
            Command::PlanUpdates {
                online,
                expensive,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                self.settle_data(&clock);
                if self.library_root.is_none() {
                    // Ohne Paketablage gibt es nichts zu holen.
                    return Ok(Outcome::UpdatePlan(UpdatePlan {
                        next_check: updates::CHECK_EVERY,
                        ..UpdatePlan::default()
                    }));
                }
                if !online {
                    // Ohne Netz ist nichts zu holen, und es ist auch kein
                    // Fehlversuch: Sobald es Netz gibt, fragt die App
                    // wieder.
                    self.updates.asked();
                    return Ok(Outcome::UpdatePlan(UpdatePlan {
                        next_check: updates::ASK_AGAIN,
                        ..UpdatePlan::default()
                    }));
                }
                let mut plan =
                    self.updates
                        .plan(clock.monotonic, unix_whole_seconds(&clock), expensive);
                // Wartet ein geladener Stand auf das Ende des Flugs, fragt
                // die App bald wieder und nicht erst zum nächsten
                // Nachsehen: Mit ihrer Frage gilt er.
                if !self.library.waiting().is_empty() {
                    plan.next_check = plan.next_check.min(updates::ASK_AGAIN);
                }
                Ok(Outcome::UpdatePlan(plan))
            }
            Command::ReadUpdateCatalog {
                json,
                expensive,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                let releases = match crate::install::parse_catalog(&json) {
                    Ok(releases) => releases,
                    Err(err) => {
                        self.updates
                            .failed(None, None, Some(err.to_string()), clock.monotonic);
                        return Err(err);
                    }
                };
                let unix = unix_whole_seconds(&clock);
                self.updates.catalog(&releases, &self.library, unix);
                Ok(Outcome::UpdatePlan(self.updates.plan(
                    clock.monotonic,
                    unix,
                    expensive,
                )))
            }
            Command::UpdatesLoaded { clock } => {
                self.last_clock.set(Some(clock));
                self.updates.loaded(&self.library, clock.monotonic);
                self.settle_data(&clock);
                Ok(Outcome::Done)
            }
            Command::UpdatesFailed {
                status,
                retry_after,
                detail,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                self.updates
                    .failed(status, retry_after, detail, clock.monotonic);
                Ok(Outcome::Done)
            }
            Command::AcceptUpdate { package } => {
                self.updates.take_offer(&package);
                Ok(Outcome::Done)
            }
            Command::PostponeUpdate { package, clock } => {
                self.last_clock.set(Some(clock));
                self.updates.postpone(&package, unix_whole_seconds(&clock));
                Ok(Outcome::Done)
            }
            Command::SetUpdatesWifiOnly { on } => {
                self.updates.set_wifi_only(on);
                Ok(Outcome::Done)
            }
            Command::RestoreUpdates { snapshot } => {
                self.updates.restore(Updates::restored(&snapshot)?);
                Ok(Outcome::Done)
            }
            Command::DescribeFlightNotams { clock } => {
                self.last_clock.set(Some(clock));
                Ok(Outcome::FlightNotams(Box::new(self.flight_notams(&clock))))
            }
            Command::DescribeAirportNotams { icao, clock } => {
                self.last_clock.set(Some(clock));
                Ok(Outcome::Notams(self.notams.for_airport(
                    icao.trim().to_ascii_uppercase().as_str(),
                    unix_time(&clock),
                )))
            }
            Command::DescribeWeather { airport, clock } => {
                self.last_clock.set(Some(clock));
                let waypoint = self.resolve(&airport)?;
                let airport = waypoint.airport.ok_or(CoreError::NotAnAirport)?;
                Ok(Outcome::Weather(Box::new(
                    self.airport_weather(airport, &clock),
                )))
            }
            Command::DescribeAirfield { airport, clock } => {
                self.last_clock.set(Some(clock));
                let waypoint = self.resolve(&airport)?;
                let airport = waypoint.airport.ok_or(CoreError::NotAnAirport)?;
                // Die Missweisung am Platz, in Platzhöhe: Mit ihr hält die
                // Skizze Bezeichnung und Richtung der Pisten gegeneinander.
                let variation = magnetic_variation(airport.position, airport.elevation, &clock);
                // Der Wind je Piste ist der aus M8; hier wird nichts neu
                // gerechnet.
                let weather = self.airport_weather(airport, &clock);
                Ok(Outcome::Airfield(Box::new(airfield::sketch(
                    &weather, variation,
                ))))
            }
            Command::SetArrivalSheet { automatic } => {
                self.arrival.set_automatic(automatic);
                Ok(Outcome::Done)
            }
            Command::SetLayer { layer, on } => {
                // Nur was gezeichnet wird: Warnungen, nächste Zone und alle
                // Rechnungen fragen nie nach einer Ebene (UX-005).
                self.layers.set(layer, on);
                Ok(Outcome::Done)
            }
            Command::RestoreLayers { snapshot } => {
                let (choice, orientation, plan_profile) = LayerChoice::restored(&snapshot)?;
                self.layers = choice;
                self.orientation = orientation;
                self.plan_profile = plan_profile;
                Ok(Outcome::Done)
            }
            Command::IngestGdl90 { datagram, time } => {
                self.receiver.ingest_gdl90(&datagram, time);
                self.take_receiver_fix(time);
                Ok(Outcome::Done)
            }
            Command::IngestNmea { bytes, time } => {
                self.receiver.ingest_nmea(&bytes, time);
                self.take_receiver_fix(time);
                Ok(Outcome::Done)
            }
            Command::DescribeTraffic { clock } => {
                self.last_clock.set(Some(clock));
                let own = self.own_state(&clock);
                Ok(Outcome::Traffic(
                    self.receiver.picture(&own, clock.monotonic).map(Box::new),
                ))
            }
            Command::ClearTraffic => {
                self.receiver.clear();
                Ok(Outcome::Done)
            }
            Command::SetStationLoad {
                station,
                mass,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                let sheet = self
                    .flight_aircraft()
                    .and_then(|aircraft| aircraft.profile.load_sheet.as_ref())
                    .ok_or(CoreError::NoLoadSheet)?;
                if sheet.station(station).is_none() {
                    // Eine Angabe zu einer Station, die es nicht mehr gibt,
                    // lässt sich nur noch zurücknehmen.
                    if mass.is_some() || self.extras.loading.at(station).is_none() {
                        return Err(CoreError::UnknownStation { station });
                    }
                }
                if mass.is_some_and(|mass| !(0.0..=ofd_flight::MAX_LOAD_KG).contains(&mass.as_kg()))
                {
                    return Err(CoreError::InvalidLoad);
                }
                self.extras.loading.set(station, mass);
                Ok(Outcome::Loading(Box::new(self.loading_state())))
            }
            Command::CreateChecklist {
                aircraft,
                checklist,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                self.book.create_checklist(aircraft, checklist, clock.utc)?;
                Ok(Outcome::Hangar(self.hangar(Some(aircraft))))
            }
            Command::UpdateChecklist {
                id,
                checklist,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                let owner = self.book.checklist(id)?.0.id;
                if self.book.update_checklist(id, checklist, clock.utc)? {
                    self.extras.reset_ticks(Some(id));
                }
                Ok(Outcome::Hangar(self.hangar(Some(owner))))
            }
            Command::DeleteChecklist { id, clock } => {
                self.last_clock.set(Some(clock));
                let owner = self.book.delete_checklist(id, clock.utc)?;
                self.close_missing_pages();
                self.extras.reset_ticks(Some(id));
                Ok(Outcome::Hangar(self.hangar(Some(owner))))
            }
            Command::MoveChecklist { id, to, clock } => {
                self.last_clock.set(Some(clock));
                let owner = self.book.move_checklist(id, to, clock.utc)?;
                Ok(Outcome::Hangar(self.hangar(Some(owner))))
            }
            Command::CheckItem {
                checklist,
                item,
                checked,
                clock,
            } => {
                self.last_clock.set(Some(clock));
                let count = self.flight_checklist(checklist)?.checklist.items.len();
                if item >= count {
                    return Err(CoreError::ChecklistItem { item, count });
                }
                self.extras.set_tick(checklist, item, checked);
                Ok(Outcome::Checklists(self.checklist_board()))
            }
            Command::CheckNextItem { checklist, clock } => {
                self.last_clock.set(Some(clock));
                let count = self.flight_checklist(checklist)?.checklist.items.len();
                let ticked = self.extras.ticked(checklist);
                // Ist alles abgehakt, ändert sich nichts.
                if let Some(next) = (0..count).find(|item| !ticked.contains(item)) {
                    self.extras.set_tick(checklist, next, true);
                }
                Ok(Outcome::Checklists(self.checklist_board()))
            }
            Command::ResetChecklist { checklist, clock } => {
                self.last_clock.set(Some(clock));
                if let Some(id) = checklist {
                    self.flight_checklist(id)?;
                }
                self.extras.reset_ticks(checklist);
                Ok(Outcome::Checklists(self.checklist_board()))
            }
            Command::DescribeChecklists => Ok(Outcome::Checklists(self.checklist_board())),
        }
    }

    /// Die Checkliste `id`, wenn sie zum Flugzeug des offenen Flugs gehört.
    fn flight_checklist(&self, id: ChecklistId) -> Result<&StoredChecklist, CoreError> {
        self.flight_aircraft()
            .and_then(|aircraft| aircraft.checklists.iter().find(|list| list.id == id))
            .ok_or(CoreError::UnknownChecklist { id })
    }

    /// Die Checklisten des offenen Flugs mit ihrem Stand (CHK-002).
    #[must_use]
    pub fn checklist_board(&self) -> ChecklistBoard {
        crate::checklists::board(
            self.flight_aircraft(),
            &self.extras,
            self.session.phase() == Phase::Plan,
        )
    }

    /// Masse und Schwerpunkt des offenen Flugs (WB-003).
    #[must_use]
    pub fn loading_state(&self) -> LoadingState {
        let trip = self
            .route
            .state
            .plan
            .as_ref()
            .and_then(|plan| plan.navlog.computed())
            .and_then(|navlog| navlog.trip_fuel);
        loading_state(
            self.flight_aircraft(),
            &self.extras,
            self.flight.fuel_on_board,
            trip,
        )
    }

    /// Macht die Position des Empfängers zur eigenen, wenn er eine neue
    /// liefert (TRF-006). Läuft die Simulation, bleibt es bei ihr.
    fn take_receiver_fix(&mut self, now: Duration) {
        if self.simulation.is_some() {
            // Auch der Empfänger kann zeigen, dass das Flugzeug wirklich
            // rollt: Dann endet die Simulation (UX-040).
            // Zur eigenen Position wird sein Fix dabei nicht.
            if let Some(fix) = self.receiver.newest_fix(now) {
                self.watch_real_movement(fix);
            }
            return;
        }
        if let Some(fix) = self.receiver.next_fix(now) {
            // Ein Fix, der sich nicht annehmen lässt, etwa weil er älter
            // ist als der letzte, wird übergangen; der nächste kommt gleich.
            let _ = self.take_fix(fix);
        }
    }

    /// Was der Kern selbst über das eigene Flugzeug weiß, als Bezug für
    /// Entfernung und relative Höhe der Ziele.
    fn own_state(&self, clock: &Clock) -> OwnState {
        let ownship = self.ownship(clock);
        OwnState {
            position: ownship.as_ref().map(|ownship| ownship.position),
            altitude: ownship.as_ref().and_then(|ownship| ownship.gnss_altitude),
            qnh: self.effective_qnh(),
        }
    }

    /// Das QNH der nächsten Station, wenn es eines gibt (WX-008). Bezugsort
    /// ist die eigene Position, ohne sie der erste Wegpunkt der Route.
    fn station_qnh(&self) -> Option<StationQnh> {
        let clock = self.last_clock.get()?;
        let position = self
            .ownship(&clock)
            .map(|ownship| ownship.position)
            .or_else(|| {
                self.route
                    .state
                    .waypoints
                    .first()
                    .map(|waypoint| waypoint.position)
            })?;
        let now = ofd_wx::UnixTime::from_seconds(unix_seconds(clock.utc).floor() as i64);
        self.weather.qnh_near(position, now)
    }

    /// Das QNH, mit dem gerechnet wird: die Eingabe des Piloten, ohne sie
    /// das der nächsten Station (WX-008).
    fn effective_qnh(&self) -> Option<Qnh> {
        self.qnh
            .or_else(|| self.station_qnh().map(|station| station.qnh))
    }

    /// Woher das geltende QNH stammt.
    fn qnh_source(&self, clock: &Clock) -> Option<QnhSource> {
        if self.qnh.is_some() {
            return Some(QnhSource::Manual);
        }
        let station = self.station_qnh()?;
        let now = ofd_wx::UnixTime::from_seconds(unix_seconds(clock.utc).floor() as i64);
        Some(QnhSource::Station {
            station: station.station,
            distance: station.distance,
            age: station.observed.age_at(now),
        })
    }

    /// Rechnet die Route neu, wenn sie mit einem anderen QNH gerechnet ist
    /// als dem, das jetzt gilt: nach neuem Wetter und wenn im Flug eine
    /// andere Station die nächste wird.
    fn qnh_may_have_changed(&mut self) {
        let planned = match &self.route.state.plan {
            Some(plan) => plan.qnh,
            None => return,
        };
        if planned != self.effective_qnh() {
            // Scheitert das Rechnen, bleibt die Route, wie sie war.
            let _ = self.replan();
        }
    }

    /// Das Wetter zu einem Flugplatz. Die Vorhersage wird für die Ankunft
    /// gelesen, wenn der Platz das Ziel der Route ist und die Ankunftszeit
    /// bekannt ist; für den Abflug, wenn er ihr Startplatz ist und eine
    /// Abflugzeit gesetzt ist; sonst für jetzt.
    fn airport_weather(&self, airport: Arc<Airport>, clock: &Clock) -> AirportWeather {
        let same = |waypoint: Option<&PlannedWaypoint>| {
            waypoint
                .and_then(|waypoint| waypoint.airport.as_ref())
                .is_some_and(|other| other.origin == airport.origin)
        };
        let waypoints = &self.route.state.waypoints;
        let arrival = self
            .route
            .state
            .plan
            .as_ref()
            .and_then(|plan| plan.daylight)
            .map(|daylight| daylight.arrival);
        let (at, moment) = match (arrival, self.flight.departure) {
            (Some(arrival), _) if waypoints.len() > 1 && same(waypoints.last()) => {
                (arrival, ForecastMoment::Arrival)
            }
            (_, Some(departure)) if same(waypoints.first()) => {
                (departure, ForecastMoment::Departure)
            }
            _ => (clock.utc, ForecastMoment::Now),
        };
        self.weather.describe(airport, at, moment, clock)
    }

    /// Das Wetter zur Route für die Liste „Briefing“ (BRF-002).
    fn weather_inputs(&self, clock: &Clock) -> WeatherInputs {
        let state = &self.route.state;
        let (Some(plan), Some(first), Some(last)) =
            (&state.plan, state.waypoints.first(), state.waypoints.last())
        else {
            return WeatherInputs::default();
        };
        let at_waypoint = |waypoint: &PlannedWaypoint| match &waypoint.airport {
            Some(airport) => self.weather.metar_for(airport, clock),
            None => self.weather.metar_near(waypoint.position, clock),
        };
        let departure = at_waypoint(first);
        let destination = at_waypoint(last);
        let arrival_time = plan.daylight.map(|daylight| daylight.arrival);
        let arrival = last.airport.as_ref().and_then(|airport| {
            self.weather.taf_for(
                airport,
                arrival_time.unwrap_or(clock.utc),
                ForecastMoment::Arrival,
                clock,
            )
        });
        // Stützstellen alle fünf Seemeilen entlang der Legs; eine Station
        // zählt, wenn sie einer davon nah genug ist.
        let mut samples = Vec::new();
        for pair in state.waypoints.windows(2) {
            let [from, to] = pair else { continue };
            samples.push(from.position);
            let Ok(line) = ofd_geo::inverse(from.position, to.position) else {
                continue;
            };
            let mut along = 5.0;
            while along < line.distance.as_nm() {
                if let Some(position) = Distance::from_nm(along)
                    .ok()
                    .and_then(|step| ofd_geo::direct(from.position, line.initial_course, step).ok())
                {
                    samples.push(position);
                }
                along += 5.0;
            }
            samples.push(to.position);
        }
        let taken = |view: &MetarView| {
            [&departure, &destination]
                .into_iter()
                .flatten()
                .any(|other| other.origin.station == view.origin.station)
        };
        let en_route = self
            .weather
            .stations(clock)
            .into_iter()
            .filter(|(position, view)| {
                !taken(view)
                    && samples.iter().any(|sample| {
                        ofd_geo::distance(*sample, *position)
                            .is_ok_and(|apart| apart.as_nm() <= ROUTE_CORRIDOR_NM)
                    })
            })
            .map(|(_, view)| view)
            .collect();
        WeatherInputs {
            loaded: self.weather.has_metars(),
            departure,
            destination,
            arrival,
            arrival_known: arrival_time.is_some(),
            en_route,
        }
    }

    /// Die NOTAMs zum offenen Flug (NTM-003).
    fn flight_notams(&self, clock: &Clock) -> FlightNotams {
        let now = unix_time(clock);
        let state = &self.route.state;
        let icao = |waypoint: &PlannedWaypoint| {
            waypoint
                .airport
                .as_ref()
                .and_then(|airport| airport.icao.clone())
        };
        let Some(first) = state.waypoints.first() else {
            // Ohne Route gibt es keinen Flug, zu dem etwas auszuwählen wäre.
            let mut none = NotamBook::default().for_flight(&FlightQuery::default(), now);
            none.status = self.notams.status(now);
            return none;
        };
        let last = state.waypoints.last().filter(|_| state.waypoints.len() > 1);
        let middle = state
            .waypoints
            .get(1..state.waypoints.len().saturating_sub(1))
            .unwrap_or_default();
        // Die Lufträume an der Route: aus dem Plan, bei einem einzelnen
        // Wegpunkt die an seinem Ort.
        let around: Vec<Arc<Airspace>> = match (&state.plan, &self.nav) {
            (Some(plan), _) => plan
                .airspaces
                .iter()
                .map(|crossing| crossing.airspace.clone())
                .collect(),
            (None, Some(nav)) => nav.store.airspaces_at(first.position).unwrap_or_default(),
            (None, None) => Vec::new(),
        };
        let firs = around
            .iter()
            .filter(|airspace| airspace.kind == ofd_navdata::AirspaceKind::Fir)
            .flat_map(|airspace| {
                airspace
                    .name
                    .split(|c: char| !c.is_ascii_uppercase())
                    .filter(|word| word.len() == 4)
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect();
        let window = state
            .plan
            .as_ref()
            .and_then(|plan| plan.daylight)
            .map(|daylight| (unix_of(daylight.departure), unix_of(daylight.arrival)));
        self.notams.for_flight(
            &FlightQuery {
                route: state.waypoints.iter().map(|point| point.position).collect(),
                departure: icao(first),
                destination: last.and_then(icao),
                aerodromes: middle.iter().filter_map(icao).collect(),
                firs,
                crossed: around
                    .iter()
                    .map(|airspace| airspace.name.clone())
                    .collect(),
                cruise: state.plan.as_ref().and_then(|plan| plan.cruise),
                from: window.map(|(from, _)| from),
                until: window.map(|(_, until)| until),
            },
            now,
        )
    }

    /// Stand des Holens der NOTAMs von der Ablage (NTM-006).
    #[must_use]
    pub fn notam_feed_status(&self, clock: Clock) -> FeedStatus {
        self.notam_feed.status(clock.monotonic)
    }

    /// Stand der NOTAMs: Quelle, Alter des Abrufs, Zahl.
    #[must_use]
    pub fn notam_status(&self, clock: Clock) -> NotamStatus {
        let mut status = self.notams.status(unix_time(&clock));
        status.feed = self.notam_feed.status(clock.monotonic).line();
        status.fetches = self.notam_feed.asked();
        status
    }

    /// Die Gebiete und Punkte der NOTAMs als GeoJSON für die Karte
    /// (NTM-003). Die Anzeige nennt mit `notam_stamp`, wann es sich geändert
    /// haben kann.
    #[must_use]
    pub fn notam_geojson(&self, clock: Clock) -> String {
        self.notams.geojson(unix_time(&clock))
    }

    /// Die NOTAMs, die einen Flugplatz nennen und in den nächsten 24
    /// Stunden gelten.
    #[must_use]
    pub fn airport_notams(&self, icao: &str, clock: Clock) -> Vec<NotamView> {
        self.notams.for_airport(icao, unix_time(&clock))
    }

    /// Sichert das Wetter als Text, den die App ablegt und nach einem
    /// Neustart mit `weather.restore` wieder übergibt (WX-005).
    #[must_use]
    pub fn weather_snapshot(&self) -> Option<String> {
        self.weather.snapshot()
    }

    /// Die Wetterstationen als GeoJSON für die Karte (WX-007). Die Anzeige
    /// nennt mit `weather_stamp`, wann es sich geändert haben kann.
    #[must_use]
    pub fn weather_geojson(&self, clock: Clock) -> String {
        self.weather.geojson(&clock)
    }

    /// Alle METAR im Bestand mit Flugkategorie und Alter, nach Station
    /// geordnet.
    #[must_use]
    pub fn weather_reports(&self, clock: Clock) -> Vec<MetarView> {
        self.weather.reports(&clock)
    }

    /// Stand der Abrufe des Wetters.
    #[must_use]
    pub fn weather_status(&self, clock: Clock) -> crate::weather::WeatherStatus {
        self.weather.status(&clock)
    }

    /// Wechselt die Quelle der Position: Empfänger, Simulation oder eine
    /// andere Simulation. Ein Fix der einen Quelle darf nie als Position der
    /// anderen weitergelten, eine Warnung der einen nicht für die andere,
    /// und ein Flug der einen ist keiner der anderen.
    fn change_source(&mut self, simulation: Option<SimulatedFlight>) {
        self.position = PositionTracker::new();
        self.alerts.reset();
        self.alerts_at = None;
        self.next_zone = None;
        self.next_zone_at = None;
        self.next_zone_pending = None;
        self.session.source_changed();
        self.simulation = simulation.map(Simulation::new);
        self.simulation_ended_at = None;
    }

    /// Beendet den laufenden Flug zum Zeitpunkt `clock` und hält ihn fest,
    /// ohne den Bereich zu wechseln.
    fn end_flight(&mut self, clock: &Clock) {
        let before = self.session.last_flight();
        self.session.end_flight(clock);
        self.keep_ended_flight(before);
    }

    /// Hält einen eben beendeten Flug fest; `before` ist der zuletzt
    /// beendete Flug von vorher. Der Flug, der geplant und geflogen wurde,
    /// steht mit seinen Zeiten in der Liste der Flüge; ein simulierter wird
    /// dort nicht festgehalten.
    fn keep_ended_flight(&mut self, before: Option<FlightReport>) {
        let Some(report) = self.session.last_flight() else {
            return;
        };
        if Some(report) == before {
            return;
        }
        if !report.simulated {
            self.book.mark_flown(FlownSummary {
                ended: report.ended,
                flight_time: report.times.flight_time,
                block_time: report.times.block_time,
                landings: report.times.landings,
            });
        }
        // Ins Logbuch kommt, was geflogen ist (LOG-001). Wer nur gerollt
        // ist, hat keinen Flug gemacht.
        if report.times.takeoffs > 0 || report.times.takeoff_unseen {
            let entry = self.log_entry(&report);
            self.logbook.add(entry);
        }
    }

    /// Ein echter Fix, während die Simulation läuft (UX-040). Er wird
    /// nicht zur Position. Zeigt er aber, dass das Flugzeug wirklich
    /// losrollt oder fliegt, endet die Simulation von selbst: Der
    /// simulierte Flug ist vorbei, die Quelle ist wieder der Empfänger, und
    /// die letzten echten Fixe gelten von Anfang an, sodass Losrollen und
    /// Blockzeit des echten Flugs stimmen. Sagt, ob die Simulation geendet
    /// hat.
    fn watch_real_movement(&mut self, fix: PositionFix) -> bool {
        let ground = self.ground_at(fix.position);
        let stall = self
            .flight_aircraft()
            .and_then(|aircraft| aircraft.profile.stall_speed);
        let Some(simulation) = self.simulation.as_mut() else {
            return false;
        };
        if !simulation.real_fix(&fix, ground, stall) {
            return false;
        }
        let recent: Vec<PositionFix> = simulation.recent.drain(..).collect();
        // Die Uhrzeit zum Fix, wenn die App eine genannt hat. Ohne sie
        // lässt sich der simulierte Flug nicht festhalten; er entfällt.
        if let Some(clock) = self
            .last_clock
            .get()
            .and_then(|clock| clock.at(fix.time).ok())
        {
            self.end_flight(&clock);
        }
        self.change_source(None);
        self.simulation_ended_at = Some(fix.time);
        for fix in recent {
            // Ein Fix, der sich nicht annehmen lässt, wird übergangen; der
            // nächste kommt gleich.
            let _ = self.take_fix(fix);
        }
        true
    }

    /// Die Simulation für die Anzeige, solange sie läuft oder angehalten
    /// ist.
    fn simulation_display(&self) -> Option<SimulationDisplay> {
        self.simulation
            .as_ref()
            .map(|simulation| SimulationDisplay::new(simulation.paused_at.is_some()))
    }

    /// Ob die Meldung dasteht, dass die Simulation von selbst geendet hat.
    fn simulation_ended_notice(&self, now: Duration) -> bool {
        self.simulation_ended_at
            .is_some_and(|at| now.saturating_sub(at) <= SIMULATION_ENDED_NOTICE)
    }

    /// Geländehöhe an `position`, wenn ein Geländepaket geladen ist und den
    /// Ort abdeckt.
    fn ground_at(&self, position: LatLon) -> Option<AltitudeAmsl> {
        self.terrain
            .as_ref()
            .and_then(|terrain| terrain.store.elevation_at(position).ok().flatten())
    }

    /// Der simulierte ganze Flug von Stand zu Stand (SIM-002): entlang der
    /// geplanten Route, ohne Route zwei Platzrunden in Schönhagen.
    fn simulated_whole_flight(&self, started: Duration) -> Result<SimulatedFlight, CoreError> {
        let failed = |err: &dyn std::fmt::Display| CoreError::Simulation {
            detail: err.to_string(),
        };
        let ground = |position: LatLon| self.ground_at(position);
        let Some(plan) = &self.route.state.plan else {
            let field = LatLon::new(52.2036, 13.1586).map_err(|err| failed(&err))?;
            let elevation = match ground(field) {
                Some(elevation) => elevation,
                None => {
                    AltitudeAmsl::from_ft(SCHOENHAGEN_ELEVATION_FT).map_err(|err| failed(&err))?
                }
            };
            return pattern_at_schoenhagen(elevation, started).map_err(|err| failed(&err));
        };
        // Ohne Gelände gilt die Platzhöhe aus den Daten, sonst Meereshöhe.
        let elevation = |waypoint: Option<&PlannedWaypoint>| {
            waypoint
                .and_then(|waypoint| waypoint.airport.as_ref())
                .and_then(|airport| airport.elevation)
                .unwrap_or(AltitudeAmsl::SEA_LEVEL)
        };
        let waypoints = &self.route.state.waypoints;
        let cruise = match self.flight.altitude {
            Some(altitude) => altitude,
            None => AltitudeAmsl::from_ft(SIMULATION_ALTITUDE_FT).map_err(|err| failed(&err))?,
        };
        let speed = match self.cruise_speed() {
            Some(speed) => speed,
            None => Speed::from_kt(SIMULATION_SPEED_KT).map_err(|err| failed(&err))?,
        };
        whole_flight(
            plan.route.positions(),
            &ground,
            elevation(waypoints.first()),
            elevation(waypoints.last()),
            cruise,
            speed,
            started,
        )
        .map_err(|err| failed(&err))
    }

    /// Der simulierte Flug: entlang der geplanten Route in der geplanten
    /// Höhe, ohne Route der Kreis um Schönhagen (SIM-001).
    fn simulated_flight(&self, started: Duration) -> Result<SimulatedFlight, CoreError> {
        let failed = |err: &dyn std::fmt::Display| CoreError::Simulation {
            detail: err.to_string(),
        };
        let Some(plan) = &self.route.state.plan else {
            return SimulatedFlight::around_schoenhagen(started).map_err(|err| failed(&err));
        };
        let altitude = match self.flight.altitude {
            Some(altitude) => altitude,
            None => AltitudeAmsl::from_ft(SIMULATION_ALTITUDE_FT).map_err(|err| failed(&err))?,
        };
        let speed = match self.cruise_speed() {
            Some(speed) => speed,
            None => Speed::from_kt(SIMULATION_SPEED_KT).map_err(|err| failed(&err))?,
        };
        let points = plan
            .route
            .positions()
            .into_iter()
            .map(|position| PathPoint { position, altitude })
            .collect();
        SimulatedFlight::along(points, speed, started).map_err(|err| failed(&err))
    }

    /// Die benannten Punkte der geladenen Daten; beim ersten Aufruf werden
    /// sie aus der Datenbank gelesen.
    fn points(&mut self) -> Result<Arc<PointIndex>, CoreError> {
        let nav = self.nav.as_mut().ok_or(CoreError::NoNavdata)?;
        match &nav.points {
            Some(points) => Ok(Arc::clone(points)),
            None => {
                let points = Arc::new(PointIndex::build(&nav.store)?);
                nav.points = Some(Arc::clone(&points));
                Ok(points)
            }
        }
    }

    /// Die eigene Position, wenn sie zum Zeitpunkt `clock` gilt.
    fn ownship(&self, clock: &Clock) -> Option<Ownship> {
        position_display(
            &self.position.state(clock.monotonic),
            clock,
            self.simulation.is_some(),
        )
        .ownship
    }

    /// Führt `work` mit allem aus, was zum Auflösen und Rechnen gebraucht
    /// wird.
    fn with_plan_context<T>(
        &mut self,
        work: impl FnOnce(&PlanContext<'_>, &Self) -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let points = self.points()?;
        let nav = self.nav.as_ref().ok_or(CoreError::NoNavdata)?;
        let context = PlanContext {
            nav: &nav.store,
            points: &points,
            data: &nav.data,
            planning: self.planning(),
            fuel_on_board: self.flight.fuel_on_board,
            usable_fuel: self
                .flight_aircraft()
                .and_then(|aircraft| aircraft.profile.usable_fuel),
            departure: self.flight.departure,
            speed_unit: self
                .flight_aircraft()
                .map(|aircraft| aircraft.profile.speed_unit)
                .unwrap_or_default(),
            terrain: self.terrain.as_ref().map(|terrain| &terrain.store),
            altitude: self.flight.altitude,
            qnh: self.effective_qnh(),
            winds: Some(&self.winds),
        };
        work(&context, self)
    }

    /// Wofür der offene Flug Höhenwind braucht: die Punkte entlang der
    /// Route und die Zeit des Flugs. `None` ohne Route oder ohne Navlog.
    fn winds_need(&self, clock: &Clock) -> Option<crate::winds::WindsNeed> {
        let plan = self.route.state.plan.as_ref()?;
        PlanContext::winds_need(plan, self.flight.departure.unwrap_or(clock.utc))
    }

    /// Neuer Höhenwind ändert das Navlog: Die Route wird neu gerechnet.
    /// Ohne Abflugzeit gilt der Wind für jetzt. Scheitert das Rechnen,
    /// bleibt die Route, wie sie war; der geladene Wind bleibt.
    fn winds_changed(&mut self, clock: Clock) {
        if self.flight.departure.is_none() {
            self.plan_clock = Some(clock);
        }
        let _ = self.replan();
    }

    /// Der geladene Höhenwind als Text, den die App sichern und nach einem
    /// Neustart mit `winds.restore` wieder übergeben kann (WX-004).
    #[must_use]
    pub fn winds_snapshot(&self) -> Option<String> {
        self.winds.snapshot()
    }

    /// Der Stand des Höhenwinds: Quelle, Alter, letzter Fehler.
    #[must_use]
    pub fn winds_status(&self, clock: Clock) -> WindsStatus {
        self.winds.status(&clock)
    }

    /// Der Flugplan zum offenen Flug (FPL-001).
    #[must_use]
    pub fn flight_plan(&self) -> FlightPlanView {
        flight_plans(
            self.route.state.plan.as_ref(),
            &self.flight_status(),
            self.book.pilot(),
        )
    }

    /// Das Logbuch als Text, den die App sichern und nach einem Neustart
    /// mit `logbook.restore` wieder übergeben kann (LOG-001).
    #[must_use]
    pub fn logbook_snapshot(&self) -> Option<String> {
        self.logbook.snapshot()
    }

    /// Der Flugplatz, an dem das Flugzeug an `position` gestartet oder
    /// gelandet ist: der nächste landbare innerhalb von
    /// [`LOG_PLACE_REACH_M`]. Seine ICAO-Ortskennung, sonst sein Name.
    fn log_place(&mut self, position: Option<LatLon>) -> Option<String> {
        let position = position?;
        let points = self.points().ok()?;
        let nearest = points
            .nearest_airports(position, 1, &landable)
            .into_iter()
            .next()?;
        (nearest.distance.as_m() <= LOG_PLACE_REACH_M).then(|| {
            nearest
                .airport
                .icao
                .clone()
                .unwrap_or_else(|| nearest.airport.name.clone())
        })
    }

    /// Der Eintrag im Logbuch zu einem beendeten Flug.
    fn log_entry(&mut self, report: &FlightReport) -> LogEntry {
        let from = self.log_place(report.takeoff_position);
        let to = self.log_place(report.landing_position);
        let aircraft = self.flight_aircraft();
        LogEntry {
            id: LogEntryId(0),
            aircraft: aircraft
                .map(|aircraft| aircraft.profile.name.clone())
                .unwrap_or_default(),
            registration: aircraft.and_then(|aircraft| aircraft.profile.registration.clone()),
            aircraft_type: aircraft
                .and_then(|aircraft| aircraft.flight_plan.as_ref())
                .map(|data| data.type_designator.clone()),
            from,
            to,
            off_block: report.off_block,
            takeoff: report.takeoff,
            landing: report.landing,
            on_block: report.on_block,
            ended: report.ended,
            block_time: report.times.block_time,
            flight_time: report.times.flight_time,
            landings: report.times.landings,
            distance: report.times.flown,
            pilot: self.book.pilot().name.clone(),
            remarks: String::new(),
            takeoff_unseen: report.times.takeoff_unseen,
            simulated: report.simulated,
            edited: false,
        }
    }

    /// Das Flugzeug des offenen Flugs, wenn eines gewählt ist.
    fn flight_aircraft(&self) -> Option<&crate::flights::StoredAircraft> {
        self.flight
            .aircraft
            .and_then(|id| self.book.aircraft_by_id(id))
    }

    /// Die Reisegeschwindigkeit des gewählten Flugzeugs.
    fn cruise_speed(&self) -> Option<Speed> {
        self.flight_aircraft()
            .and_then(|aircraft| aircraft.profile.cruise_speed)
    }

    /// Womit das Navlog des offenen Flugs rechnet: Geschwindigkeit,
    /// Verbrauch und Reserve aus dem gewählten Flugzeug, der Wind aus dem
    /// Flug. `None` ohne Flugzeug und ohne Reisegeschwindigkeit; ein
    /// Standardflugzeug gibt es nicht (ACFT-003).
    fn planning(&self) -> Option<Planning> {
        let performance = self
            .flight_aircraft()?
            .profile
            .performance(self.flight.reserve)?;
        // Geplant wird für den Tag des Abflugs; ohne Abflugzeit für den Tag
        // der letzten Angabe.
        let clock = match self.flight.departure {
            Some(departure) => Clock {
                monotonic: Duration::ZERO,
                utc: departure,
            },
            None => self.plan_clock.or(self.last_clock.get())?,
        };
        Some(Planning {
            performance,
            wind: self.flight.wind,
            clock,
        })
    }

    /// Die angelegten Flugzeuge.
    fn hangar(&self, changed: Option<AircraftId>) -> Hangar {
        Hangar {
            aircraft: self.book.aircraft().to_vec(),
            changed,
            selected: self.flight.aircraft,
        }
    }

    /// Der offene Flug für die Oberfläche.
    #[must_use]
    pub fn flight_status(&self) -> FlightStatus {
        let aircraft = self.flight_aircraft().cloned();
        FlightStatus {
            id: self.book.current(),
            setup: self.flight,
            reserve: self
                .flight
                .reserve
                .or(aircraft.as_ref().map(|aircraft| aircraft.profile.reserve)),
            speed_unit: aircraft
                .as_ref()
                .map(|aircraft| aircraft.profile.speed_unit)
                .unwrap_or_default(),
            aircraft,
            flown: self.book.current_flight().and_then(|flight| flight.flown),
            extras: self.extras.clone(),
            loading: self.loading_state(),
        }
    }

    /// Ändert eine Angabe des offenen Flugs und rechnet die Route neu.
    /// Scheitert das Rechnen, bleibt der Flug, wie er war.
    fn change_flight(
        &mut self,
        clock: Clock,
        change: impl FnOnce(&mut FlightSetup),
    ) -> Result<Outcome, CoreError> {
        self.last_clock.set(Some(clock));
        let before = (self.flight, self.plan_clock);
        change(&mut self.flight);
        self.plan_clock = Some(clock);
        if let Err(err) = self.replan() {
            (self.flight, self.plan_clock) = before;
            return Err(err);
        }
        Ok(Outcome::Route(Box::new(self.route_status())))
    }

    /// Hält den offenen Flug in der Liste fest, bevor ein anderer geöffnet
    /// oder einer angelegt wird.
    fn begin_flight_change(&mut self, clock: Clock) {
        self.last_clock.set(Some(clock));
        self.plan_clock = Some(clock);
        self.store_current_flight();
    }

    /// Frischt den Eintrag des offenen Flugs in der Liste aus dem lebenden
    /// Stand auf.
    fn store_current_flight(&mut self) {
        let route = self.route_snapshot().or_else(|| self.pending_route.clone());
        let now = self.last_clock.get().map(|clock| clock.utc);
        self.book
            .store_current(self.flight, &self.extras, route, now);
    }

    /// Macht den Eintrag des offenen Flugs zum lebenden Stand: seine
    /// Angaben und seine Route, wiederhergestellt gegen die geladenen Daten
    /// wie bei `route.restore` (PLN-004). Geht das noch nicht, etwa ohne
    /// Navigationsdaten, wartet die Route, bis Daten da sind.
    fn load_current_flight(&mut self) {
        let stored: Option<StoredFlight> = self.book.current_flight().cloned();
        self.route = TrackedRoute::default();
        self.suspended = None;
        self.route_undo.clear();
        self.pending_route = None;
        // Was die Karte hervorhebt, gehörte zum Flug von eben.
        self.focus = None;
        // Ein anderer Flug beginnt auf der Seite Planung im ersten Schritt.
        self.plan_place = PlanPlace::default();
        self.plan_return = None;
        let Some(stored) = stored else {
            self.flight = FlightSetup::default();
            self.extras = FlightExtras::default();
            return;
        };
        self.flight = stored.setup;
        self.extras = stored.extras;
        if let Some(snapshot) = stored.route
            && self
                .edit_route(RouteEdit::Restore {
                    snapshot: snapshot.clone(),
                })
                .is_err()
        {
            self.pending_route = Some(snapshot);
        }
    }

    /// `flight.duplicate` und `flight.return`: legt eine Kopie an und öffnet
    /// sie. Abflugzeit, Kraftstoff an Bord, Wind, Beladung und die Haken der
    /// Checklisten gehören zum Tag und kommen nicht mit.
    fn copy_flight(
        &mut self,
        id: FlightId,
        clock: Clock,
        reversed: bool,
    ) -> Result<Outcome, CoreError> {
        self.begin_flight_change(clock);
        let source = self.book.flight(id)?.clone();
        let route = if reversed {
            source.route.as_deref().and_then(snapshot_reversed)
        } else {
            source.route
        };
        // Was bei einer Zwischenlandung getankt wird, gehört zum Tag wie
        // der Kraftstoff an Bord.
        let route = route.map(|route| snapshot_without_stop_fuel(&route).unwrap_or(route));
        let setup = FlightSetup {
            aircraft: source.setup.aircraft,
            altitude: source.setup.altitude,
            reserve: source.setup.reserve,
            ..FlightSetup::default()
        };
        self.book.add_and_open(setup, route, Some(clock.utc));
        self.load_current_flight();
        self.flight_opened(&clock);
        Ok(Outcome::Route(Box::new(self.route_status())))
    }

    /// Ein Flug ist geöffnet oder angelegt: Die Seiten gehen zu, und die
    /// Planung zeigt ihn (UX-021). Aus der Nachbereitung führt das in die
    /// Planung; im Flug bleibt der Bereich.
    fn flight_opened(&mut self, clock: &Clock) {
        self.pages.clear();
        self.sheets.clear();
        if self.session.phase() == Phase::Debrief {
            self.session.set_phase(Phase::Plan, false, clock);
            self.plan_place.view = PlanView::Page;
        }
    }

    /// Ob der Hinweis zum Alter der Daten bei den Meldungen steht (UX-043):
    /// nur, wenn die Karte zu sehen ist. Auf jeder Seite nennt die Zeile der
    /// Quellen Stand und Alter, und im Briefing steht es in der Zeile
    /// „Daten“ der Liste.
    fn shows_data_age(&self) -> bool {
        if self.pages.top().is_some() {
            return false;
        }
        match self.session.phase() {
            Phase::Fly => true,
            Phase::Plan => self.plan_place.view == PlanView::Map,
            Phase::Debrief => self.debrief_view == PlanView::Map,
        }
    }

    /// Der Bereich hat gewechselt, auf einen Tipp oder von selbst beim
    /// Losrollen: Keine Seite liegt mehr über ihm (UX-021). Die Planung und
    /// die Nachbereitung beginnen mit ihrer Seite.
    fn phase_changed(&mut self) {
        self.pages.clear();
        self.plan_return = None;
        self.debrief_view = PlanView::Page;
        // Ein Blatt bleibt, wo es den neuen Bereich gibt: Die Checkliste
        // steht beim Losrollen weiter da. Das Navlog als Blatt und die
        // nächsten Flugplätze gehören zum Flug (UX-030).
        let content = self.session.phase().content();
        self.sheets
            .keep_while(|sheet| sheet.kind().available(&content));
        // „Rückgängig“ gilt für Änderungen in diesem Flug (UX-031).
        self.route_undo.clear();
        // Im Flug folgt die Karte wieder dem Flugzeug, auch wenn der Pilot
        // sie in der Planung verschoben oder sich die Route angesehen hat
        // (UX-045).
        if self.session.phase() == Phase::Fly {
            self.follow = true;
        }
    }

    /// Ob sich ein Blatt hier öffnen lässt, und der Name, mit dem es
    /// dasteht (UX-030).
    fn check_sheet(&mut self, sheet: &Sheet) -> Result<String, CoreError> {
        let kind = sheet.kind();
        let unavailable = || CoreError::SheetUnavailable {
            title: kind.title(),
        };
        if !kind.available(&self.session.phase().content()) {
            return Err(unavailable());
        }
        match sheet {
            Sheet::Airport { key } => {
                let waypoint = self.resolve(&WaypointRef::Record(key.clone()))?;
                let airport = waypoint.airport.ok_or(CoreError::NotAnAirport)?;
                let mut name = airport.icao.clone().unwrap_or_default();
                if !airport.name.is_empty() {
                    if !name.is_empty() {
                        name.push_str("  ");
                    }
                    name.push_str(&airport.name);
                }
                Ok(name)
            }
            Sheet::Checklist { checklist } => self
                .checklist_board()
                .lists
                .iter()
                .any(|list| list.id == *checklist)
                .then(String::new)
                .ok_or(CoreError::UnknownChecklist { id: *checklist }),
            // „Was ist hier“ öffnet sich mit dem Ort, den `map.inspect`
            // nennt.
            Sheet::Inspection if self.inspected.is_none() => Err(unavailable()),
            Sheet::Inspection | Sheet::Nearest | Sheet::Navlog | Sheet::Checklists => {
                Ok(String::new())
            }
        }
    }

    /// Schließt Blätter, die von etwas handeln, das es nicht mehr gibt, und
    /// nimmt die Marke von der Karte, wenn „Was ist hier“ zu ist (UX-030).
    fn settle_sheets(&mut self) {
        if self.sheets.is_open(SheetKind::Checklist) {
            let board = self.checklist_board();
            self.sheets.keep_while(|sheet| match sheet {
                Sheet::Checklist { checklist } => {
                    board.lists.iter().any(|list| list.id == *checklist)
                }
                _ => true,
            });
        }
        if !self.sheets.is_open(SheetKind::Inspection) {
            self.inspected = None;
        }
    }

    /// Ob sich das Blatt zum Zielplatz kurz vor dem Ziel von selbst öffnet
    /// (UX-041); siehe [`Command::SetArrivalSheet`].
    #[must_use]
    pub fn arrival_sheet_automatic(&self) -> bool {
        self.arrival.automatic()
    }

    /// Die offenen Blätter, das unterste zuerst (UX-030).
    #[must_use]
    pub fn sheets(&self) -> &SheetStack {
        &self.sheets
    }

    /// Das sichtbare Blatt mit dem, was sein Kopf zeigt (UX-030). Unter
    /// einer Seite ist keines zu sehen.
    fn sheet_frame(&self) -> Option<SheetFrame> {
        if self.pages.top().is_some() {
            return None;
        }
        let sheet = self.sheets.top()?.clone();
        let kind = sheet.kind();
        let named = self.sheets.top_name();
        let (title, subtitle) = match &sheet {
            Sheet::Airport { .. } | Sheet::Nearest => (named.to_owned(), String::new()),
            Sheet::Inspection => (
                String::new(),
                self.inspected
                    .map_or_else(String::new, |place| place_text(place.lat(), place.lon())),
            ),
            Sheet::Navlog => {
                let state = &self.route.state;
                let subtitle = match state.waypoints.get(1) {
                    Some(target) if state.direct_to => {
                        format!("{} {}", wording::DIRECT_TO, target.name)
                    }
                    _ if state.waypoints.is_empty() => "Keine Route".to_owned(),
                    _ => crate::plan_page::title_of(&state.waypoints),
                };
                (String::new(), subtitle)
            }
            Sheet::Checklists => (
                String::new(),
                self.checklist_board().aircraft.unwrap_or_default(),
            ),
            Sheet::Checklist { checklist } => self
                .checklist_board()
                .lists
                .iter()
                .find(|list| list.id == *checklist)
                .map_or_else(
                    || (String::new(), String::new()),
                    |list| (list.checklist.name.clone(), list.progress_text()),
                ),
        };
        let height = self
            .sheets
            .top_height()
            .unwrap_or_else(|| self.sheets.height(kind));
        // Über der Seite Planung und der Seite Nachbereitung gibt es keine
        // Karte, die sichtbar bleiben muss.
        let over_page = match self.session.phase() {
            Phase::Plan => self.plan_place.view == PlanView::Page,
            Phase::Debrief => self.debrief_view == PlanView::Page,
            Phase::Fly => false,
        };
        Some(SheetFrame {
            sheet,
            title: if title.is_empty() {
                kind.title().to_owned()
            } else {
                title
            },
            subtitle,
            height,
            fraction: if over_page {
                height.fraction_over_page()
            } else {
                height.fraction()
            },
            fraction_beside_map: if over_page {
                height.fraction_over_page()
            } else {
                height.fraction_beside_map()
            },
            has_back: self.sheets.has_back(),
        })
    }

    /// Was sich an der Route im Flug ändern lässt (UX-031); `None` in
    /// einem Bereich, in dem geplant oder nur gelesen wird.
    #[must_use]
    pub fn route_changes(&self) -> Option<RouteChanges> {
        if !self.session.phase().content().route_changes {
            return None;
        }
        let state = &self.route.state;
        let planned = state.plan.is_some();
        Some(RouteChanges {
            waypoints: if planned {
                route_changes::offers(
                    &state.waypoints,
                    self.route.tracker.target(),
                    state.direct_to,
                )
            } else {
                Vec::new()
            },
            insert: planned,
            undo: self.route_undo.last().map(|undo| undo.label.clone()),
        })
    }

    /// Ändert die Route im Flug (UX-031) und merkt sich den Stand davor für
    /// „Rückgängig“. Entfernen lässt sich nur ein Wegpunkt voraus, und nur
    /// solange die Route danach noch ein Leg hat.
    fn change_route_in_flight(&mut self, edit: RouteEdit) -> Result<(), CoreError> {
        let edit = self.settle_edit(edit)?;
        if let RouteEdit::Remove { index } = edit {
            let state = &self.route.state;
            let count = state.waypoints.len();
            let target = self.route.tracker.target();
            let waypoint = state
                .waypoints
                .get(index)
                .ok_or(CoreError::WaypointIndex { index, count })?;
            if state.plan.is_none() || !route_changes::removable(count, target, index) {
                return Err(CoreError::WaypointFixedInFlight {
                    name: waypoint.name.clone(),
                });
            }
        }
        let at = match &edit {
            RouteEdit::DirectTo { clock, .. } => Some(clock.monotonic),
            _ => self.last_clock.get().map(|clock| clock.monotonic),
        };
        let direct_to = matches!(edit, RouteEdit::DirectTo { .. }) && !self.route.state.direct_to;
        let route = self.route.clone();
        let suspended = self.suspended.clone();
        self.edit_route(edit.clone())?;
        let unchanged = route.state.waypoints == self.route.state.waypoints
            && route.tracker == self.route.tracker
            && suspended.is_some() == self.suspended.is_some();
        if !unchanged {
            let label =
                route_changes::label(&edit, &route.state.waypoints, &self.route.state.waypoints);
            if self.route_undo.len() >= UNDO_DEPTH {
                self.route_undo.remove(0);
            }
            self.route_undo.push(RouteUndo {
                label,
                route,
                suspended,
                at,
                direct_to,
            });
        }
        Ok(())
    }

    /// Macht aus „voraus einfügen“ die Stelle in der Route (UX-031): das
    /// Leg ab dem nächsten Wegpunkt, in dem der Umweg am kleinsten ist.
    fn settle_edit(&mut self, edit: RouteEdit) -> Result<RouteEdit, CoreError> {
        let RouteEdit::InsertAhead { waypoint, clock } = edit else {
            return Ok(edit);
        };
        self.last_clock.set(Some(clock));
        let new = self.resolve(&waypoint)?;
        let ownship = self.ownship(&clock).map(|ownship| ownship.position);
        let state = &self.route.state;
        let index = state
            .plan
            .as_ref()
            .and_then(|_| {
                route_changes::place_ahead(
                    &state.waypoints,
                    self.route.tracker.target(),
                    ownship,
                    new.position,
                )
            })
            .ok_or(CoreError::NoRouteAhead)?;
        Ok(RouteEdit::Insert { index, waypoint })
    }

    /// Was nach einer Änderung der Route im Flug bei den Meldungen steht
    /// (UX-031): solange das Navlog nicht offen ist, und nur kurz. Ein
    /// Direct-To aus der geplanten Route hat seine eigene Meldung mit dem
    /// Weg zurück.
    fn route_change_notice(&self, now: Duration) -> Option<&str> {
        let undo = self.route_undo.last()?;
        let fresh = undo
            .at
            .is_some_and(|at| now.saturating_sub(at) <= ROUTE_CHANGE_NOTICE);
        let shown_in_navlog =
            self.pages.top().is_none() && self.sheets.top() == Some(&Sheet::Navlog);
        let shown_by_direct_to = undo.direct_to && self.route.state.direct_to;
        (fresh && !shown_in_navlog && !shown_by_direct_to).then_some(undo.label.as_str())
    }

    /// Ob es gibt, wovon eine Seite handelt.
    fn check_page(&self, page: Page) -> Result<(), CoreError> {
        match page {
            Page::AircraftEdit { aircraft: Some(id) } => self
                .book
                .aircraft_by_id(id)
                .map(|_| ())
                .ok_or(CoreError::UnknownAircraft { id }),
            Page::ChecklistEdit {
                aircraft,
                checklist,
            } => {
                self.book
                    .aircraft_by_id(aircraft)
                    .ok_or(CoreError::UnknownAircraft { id: aircraft })?;
                match checklist {
                    Some(id) => {
                        let (owner, _) = self.book.checklist(id)?;
                        if owner.id == aircraft {
                            Ok(())
                        } else {
                            Err(CoreError::UnknownChecklist { id })
                        }
                    }
                    None => Ok(()),
                }
            }
            Page::LogEntry { entry } => self.logbook.entry(entry).map(|_| ()),
            _ => Ok(()),
        }
    }

    /// Schließt Seiten, die von etwas handeln, das es nicht mehr gibt.
    fn close_missing_pages(&mut self) {
        let mut pages = std::mem::take(&mut self.pages);
        pages.keep_while(|page| self.check_page(page).is_ok());
        self.pages = pages;
    }

    /// Die offenen Seiten mit dem, was ihr Kopf zeigt (UX-021).
    fn page_frames(&self) -> Vec<PageFrame> {
        let count = |number: usize, one: &str, many: &str| match number {
            1 => format!("1 {one}"),
            number => format!("{number} {many}"),
        };
        let aircraft_title = |id: AircraftId| {
            self.book
                .aircraft_by_id(id)
                .map(|aircraft| aircraft.profile.title())
                .unwrap_or_default()
        };
        // Das Beladeblatt gehört zum Flugzeug der Seite darunter.
        let mut edited = wording::NEW_AIRCRAFT.to_owned();
        self.pages
            .pages()
            .iter()
            .map(|page| {
                let subtitle = match *page {
                    Page::Flights => count(self.book.flights().len(), "Flug", "Flüge"),
                    Page::Aircraft => match self.book.aircraft().len() {
                        0 => "Noch keines angelegt".to_owned(),
                        number => count(number, "Flugzeug", "Flugzeuge"),
                    },
                    Page::AircraftEdit { aircraft } => {
                        edited = aircraft
                            .map_or_else(|| wording::NEW_AIRCRAFT.to_owned(), aircraft_title);
                        edited.clone()
                    }
                    Page::LoadSheet => edited.clone(),
                    Page::ChecklistEdit {
                        aircraft,
                        checklist,
                    } => {
                        let name = checklist
                            .and_then(|id| self.book.checklist(id).ok())
                            .map_or_else(
                                || wording::NEW_CHECKLIST.to_owned(),
                                |(_, stored)| stored.checklist.name.clone(),
                            );
                        format!("{name} · {}", aircraft_title(aircraft))
                    }
                    Page::Logbook => {
                        let totals = self.logbook.totals();
                        match totals.flights {
                            0 => "Noch kein Flug".to_owned(),
                            number => format!(
                                "{} · {} h Flugzeit",
                                count(number, "Flug", "Flüge"),
                                log_time(totals.flight_time)
                            ),
                        }
                    }
                    Page::LogEntry { entry } => self
                        .logbook
                        .entry(entry)
                        .map(|entry| {
                            let mut parts = Vec::new();
                            parts.extend(entry.moment().map(|moment| german_date(moment.date())));
                            if let (Some(from), Some(to)) = (&entry.from, &entry.to) {
                                parts.push(format!("{from} → {to}"));
                            }
                            parts.join(" · ")
                        })
                        .unwrap_or_default(),
                    Page::Settings { .. } => String::new(),
                    Page::Notams | Page::FlightPlan => {
                        crate::plan_page::title(&self.route_status())
                    }
                };
                let kind = page.kind();
                PageFrame {
                    page: *page,
                    title: kind.title(),
                    subtitle,
                    primary: kind.primary(),
                }
            })
            .collect()
    }

    /// `debrief.page`: die Seite Nachbereitung (UX-021).
    #[must_use]
    pub fn debrief_page(&self, local_offset_s: Option<i32>) -> DebriefPage {
        let report = self.session.last_flight();
        let entry = report
            .and_then(|report| report.ended)
            .and_then(|ended| self.logbook.entry_ended_at(ended));
        debrief_page(&DebriefInputs {
            view: self.debrief_view,
            report: report.as_ref(),
            entry,
            local_offset_s,
        })
    }

    /// `flights.adopt-legacy`: Aus den Angaben von vor M7c wird ein
    /// Flugzeug und der erste Flug (ACFT-004, PLN-006). Übernommen wird, was
    /// eingegeben war, und nichts dazu: Tankinhalt, Art und Kennzeichen
    /// bleiben leer.
    fn adopt_legacy(&mut self, legacy: LegacyPlanning, clock: &Clock) -> Result<(), CoreError> {
        let entered = legacy.true_airspeed.is_some()
            || legacy.fuel_flow.is_some()
            || legacy.reserve != ofd_flight::DEFAULT_RESERVE;
        let mut setup = FlightSetup {
            altitude: legacy.altitude,
            wind: legacy.wind,
            ..FlightSetup::default()
        };
        if entered {
            let mut profile = ofd_flight::AircraftProfile::named(LEGACY_AIRCRAFT_NAME);
            profile.cruise_speed = legacy.true_airspeed;
            profile.fuel_flow = legacy.fuel_flow;
            profile.reserve = legacy.reserve;
            let id = self.book.create_aircraft(profile, clock.utc)?;
            self.book.remember_aircraft(id);
            setup.aircraft = Some(id);
        }
        self.book.store_current(
            setup,
            &FlightExtras::default(),
            legacy.route,
            Some(clock.utc),
        );
        self.load_current_flight();
        Ok(())
    }

    /// Die Liste der Flüge, der zuletzt geänderte zuerst.
    fn flight_list(&mut self) -> FlightList {
        self.store_current_flight();
        let current = self.book.current();
        let flights = self
            .book
            .flights()
            .into_iter()
            .map(|flight| {
                let (title, waypoints) = flight
                    .route
                    .as_deref()
                    .and_then(snapshot_title)
                    .unwrap_or_else(|| ("Ohne Route".to_owned(), 0));
                FlightEntry {
                    id: flight.id,
                    title,
                    waypoints,
                    setup: flight.setup,
                    aircraft: flight
                        .setup
                        .aircraft
                        .and_then(|id| self.book.aircraft_by_id(id))
                        .map(|aircraft| aircraft.profile.title()),
                    modified: flight.modified,
                    flown: flight.flown,
                    current: flight.id == current,
                }
            })
            .collect();
        FlightList { flights, current }
    }

    /// Flugzeuge und Flüge als Text, den die App ablegt und nach einem
    /// Neustart mit `flights.restore` wieder übergibt (ACFT-001, PLN-006).
    pub fn flights_snapshot(&mut self) -> Option<String> {
        self.store_current_flight();
        self.book.snapshot()
    }

    fn resolve(&mut self, reference: &WaypointRef) -> Result<PlannedWaypoint, CoreError> {
        self.with_plan_context(|context, _| context.resolve(reference))
    }

    /// `route.plan`: ersetzt die Route durch die angegebenen Wegpunkte.
    fn plan_route(&mut self, parameters: &PlanRoute) -> Result<RoutePlan, CoreError> {
        let (state, plan) = self.with_plan_context(|context, _| {
            let waypoints = parameters
                .waypoints
                .iter()
                .map(|reference| context.resolve(reference))
                .collect::<Result<Vec<_>, _>>()?;
            // Mit weniger als zwei Wegpunkten gibt es keinen Plan; der
            // Fehler der Route sagt das.
            let plan = context.plan(&waypoints)?;
            Ok((context.build(waypoints, false, Vec::new())?, plan))
        })?;
        self.route = TrackedRoute {
            state,
            tracker: RouteTracker::new(),
        };
        self.suspended = None;
        self.route_undo.clear();
        Ok(plan)
    }

    /// Führt einen Schritt an der Route aus. Scheitert er, bleibt die Route,
    /// wie sie war.
    fn edit_route(&mut self, edit: RouteEdit) -> Result<(), CoreError> {
        let edit = self.settle_edit(edit)?;
        match edit {
            RouteEdit::Clear => {
                self.route = TrackedRoute::default();
                self.suspended = None;
                return Ok(());
            }
            RouteEdit::Resume => {
                self.route = self.suspended.take().ok_or(CoreError::NothingToResume)?;
                // Inzwischen können sich die Angaben für das Navlog geändert
                // haben.
                return self.replan();
            }
            RouteEdit::SetTarget { index } => {
                let plan = self.route.state.plan.as_ref();
                let count = self.route.state.waypoints.len();
                let plan = plan.ok_or(CoreError::WaypointIndex { index, count })?;
                if index == 0 || index >= count {
                    return Err(CoreError::WaypointIndex { index, count });
                }
                self.route.tracker.set_target(&plan.route, index);
                return Ok(());
            }
            _ => {}
        }

        if let RouteEdit::SetStop {
            stop: Some(stop), ..
        } = &edit
        {
            let usable = self
                .flight_aircraft()
                .and_then(|aircraft| aircraft.profile.usable_fuel);
            if let (Some(on_board), Some(usable)) = (stop.fuel_on_departure, usable)
                && on_board > usable
            {
                return Err(CoreError::Fuel(FuelError::MoreThanTank {
                    on_board,
                    usable,
                }));
            }
        }

        let direct_to = matches!(edit, RouteEdit::DirectTo { .. });
        let restore = matches!(edit, RouteEdit::Restore { .. });
        let state = self.with_plan_context(|context, core| {
            let current = &core.route.state;
            let waypoints = match &edit {
                RouteEdit::Append(waypoint) => current.appended(context.resolve(waypoint)?),
                RouteEdit::Insert { index, waypoint } => {
                    current.inserted(*index, context.resolve(waypoint)?)?
                }
                RouteEdit::Replace { index, waypoint } => {
                    current.replaced(*index, context.resolve(waypoint)?)?
                }
                RouteEdit::Remove { index } => current.removed(*index)?,
                RouteEdit::Move { from, to } => current.moved(*from, *to)?,
                RouteEdit::SetStop { index, stop } => current.with_stop(*index, *stop)?,
                RouteEdit::Reverse => current.reversed(),
                RouteEdit::DirectTo { target, clock } => {
                    let ownship = core.ownship(clock).ok_or(CoreError::NoPosition)?;
                    current.direct_to(ownship.position, context.resolve(target)?)
                }
                RouteEdit::Restore { snapshot } => return context.restore(snapshot),
                RouteEdit::Clear
                | RouteEdit::Resume
                | RouteEdit::SetTarget { .. }
                | RouteEdit::InsertAhead { .. } => current.waypoints.clone(),
            };
            context.build(waypoints, current.direct_to || direct_to, Vec::new())
        })?;

        // Der nächste Wegpunkt bleibt der nächste, wenn es ihn nach dem
        // Schritt noch gibt; sonst beginnt die Führung von vorn. Ein
        // Wegpunkt, der in das Leg zum nächsten Wegpunkt eingefügt wird,
        // ist selbst der nächste: Dorthin soll es jetzt zuerst gehen.
        let mut tracker = RouteTracker::new();
        if !direct_to && !restore && !matches!(edit, RouteEdit::Reverse) {
            let old_index = self.route.tracker.target();
            let old_target = self
                .route
                .state
                .plan
                .as_ref()
                .and_then(|_| self.route.state.waypoints.get(old_index));
            let kept = match (&edit, old_target) {
                (RouteEdit::Insert { index, .. }, Some(_)) if *index == old_index => {
                    Some(old_index)
                }
                (_, Some(target)) => state
                    .waypoints
                    .iter()
                    .enumerate()
                    .skip(1)
                    .find(|(_, waypoint)| waypoint.same_place(target))
                    .map(|(index, _)| index),
                (_, None) => None,
            };
            if let (Some(index), Some(plan)) = (kept, state.plan.as_ref()) {
                tracker.set_target(&plan.route, index);
            }
        }

        if direct_to && !self.route.state.direct_to && !self.route.state.waypoints.is_empty() {
            self.suspended = Some(std::mem::take(&mut self.route));
        }
        if restore {
            self.suspended = None;
        }
        self.route = TrackedRoute { state, tracker };
        Ok(())
    }

    /// Rechnet Legs, Lufträume und Navlog der Route neu, etwa nach neuen
    /// Angaben für das Navlog.
    fn replan(&mut self) -> Result<(), CoreError> {
        if self.nav.is_none() {
            return Ok(());
        }
        let rebuild = |context: &PlanContext<'_>, route: &RouteState| {
            context.build(
                route.waypoints.clone(),
                route.direct_to,
                route.notices.clone(),
            )
        };
        let (state, behind) = self.with_plan_context(|context, core| {
            let behind = core
                .suspended
                .as_ref()
                .map(|route| rebuild(context, &route.state))
                .transpose()?;
            Ok((rebuild(context, &core.route.state)?, behind))
        })?;
        self.route.state = state;
        if let (Some(route), Some(state)) = (self.suspended.as_mut(), behind) {
            route.state = state;
        }
        Ok(())
    }

    /// Der Stand der Route für die Oberfläche.
    #[must_use]
    pub fn route_status(&self) -> RouteStatus {
        let state = &self.route.state;
        RouteStatus {
            waypoints: state.waypoints.clone(),
            plan: state.plan.clone(),
            direct_to: state.direct_to,
            can_resume: self.suspended.is_some(),
            target: state.plan.as_ref().map(|_| self.route.tracker.target()),
            notices: state.notices.clone(),
            qnh: self.effective_qnh(),
        }
    }

    /// Die Route als Text, den die App sichern und nach einem Neustart mit
    /// `route.restore` wieder übergeben kann. `None`, wenn es keine
    /// Wegpunkte gibt. Hinter einem Direct-To wird die geplante Route
    /// gesichert: Das Direct-To galt für eine Position, die es beim
    /// nächsten Start nicht mehr gibt.
    #[must_use]
    pub fn route_snapshot(&self) -> Option<String> {
        match &self.suspended {
            Some(planned) => planned.state.snapshot(),
            None if self.route.state.direct_to => None,
            None => self.route.state.snapshot(),
        }
    }

    fn take_fix(&mut self, fix: PositionFix) -> Result<(), CoreError> {
        self.position.report(fix)?;
        if let Some((track, _)) = reliable_track(&fix) {
            self.last_track = track;
            // Nur in Bewegung wird zum nächsten Wegpunkt weitergeschaltet:
            // Wer am Boden plant, steht oft „hinter“ einem Wegpunkt.
            if let Some(plan) = &self.route.state.plan {
                // Lässt sich die Lage nicht rechnen, bleibt der Wegpunkt
                // stehen.
                let _ = self.route.tracker.update(&plan.route, fix.position);
            }
        }
        // Flugzustand und Zeiten des Flugs laufen mit jedem Fix, gleich in
        // welchem Bereich die App ist (PHASE-005).
        let clock = self.last_clock.get();
        let utc_at = |time: Duration| {
            clock
                .and_then(|clock| clock.at(time).ok())
                .map(|clock| clock.utc)
        };
        let ground = self.ground_at(fix.position);
        // Die Schwellen für Abheben und Aufsetzen folgen dem Flugzeug des
        // offenen Flugs (PHASE-011).
        let stall = self
            .flight_aircraft()
            .and_then(|aircraft| aircraft.profile.stall_speed);
        self.session
            .set_thresholds(FlightThresholds::for_stall_speed(stall));
        let phase_before = self.session.phase();
        self.session
            .observe(&fix, ground, self.simulation.is_some(), &utc_at);
        // Rollt das Flugzeug los, wechselt die App von selbst in den
        // Bereich Flug: Die Karte steht da, keine Seite darüber.
        if self.session.phase() != phase_before {
            self.phase_changed();
        }
        self.watch_airspace(&fix);
        self.watch_next_zone(&fix);
        self.watch_arrival(&fix);
        // Im Flug wird eine andere Station die nächste; ihr QNH gilt dann
        // auch für die Route.
        if self
            .qnh_checked_at
            .is_none_or(|last| fix.time < last || fix.time - last >= QNH_CHECK_INTERVAL)
        {
            self.qnh_checked_at = Some(fix.time);
            self.qnh_may_have_changed();
        }
        Ok(())
    }

    /// Rechnet die Zeile „Nächste Zone“ mit einem Fix neu (PHASE-008).
    fn watch_next_zone(&mut self, fix: &PositionFix) {
        if self
            .next_zone_at
            .is_some_and(|last| fix.time >= last && fix.time - last < NEXT_ZONE_INTERVAL)
        {
            return;
        }
        let previous = self.next_zone_at.replace(fix.time);
        let computed = self.compute_next_zone(fix);
        let Some(computed) = computed else {
            // Ohne Daten gibt es keine Zeile; das sagt schon der Hinweis zu
            // den Daten. Lässt sie sich nicht rechnen, steht auch keine da.
            self.next_zone = None;
            self.next_zone_pending = None;
            return;
        };
        // Nach einer Lücke gilt, was jetzt gerechnet ist.
        let continuous =
            previous.is_some_and(|last| fix.time.saturating_sub(last) <= NEXT_ZONE_SETTLE);
        let accept = match &self.next_zone {
            Some((_, shown)) if continuous => {
                if matches!(computed, NextZone::Ahead { .. }) || shown.same_subject(&computed) {
                    true
                } else {
                    // Etwas anderes als gezeigt: erst, wenn es eine Weile
                    // gilt. So flackert die Zeile an einer Grenze nicht.
                    let since = match &self.next_zone_pending {
                        Some((since, pending)) if pending.same_subject(&computed) => *since,
                        _ => fix.time,
                    };
                    self.next_zone_pending = Some((since, computed.clone()));
                    fix.time.saturating_sub(since) >= NEXT_ZONE_SETTLE
                }
            }
            _ => true,
        };
        if accept {
            self.next_zone = Some((fix.time, computed));
            self.next_zone_pending = None;
        }
    }

    fn compute_next_zone(&mut self, fix: &PositionFix) -> Option<NextZone> {
        let points = self.points().ok()?;
        let nav = self.nav.as_ref()?;
        let utc = self
            .last_clock
            .get()
            .and_then(|clock| clock.at(fix.time).ok())
            .map(|clock| clock.utc);
        let input = ZoneInput {
            fix,
            qnh: self.effective_qnh(),
            utc,
            settings: self.alerts.settings(),
        };
        let ground = |position: LatLon| self.ground_at(position);
        let zone = next_zone(&nav.store, &points, &input, &ground).ok()?;
        // Kurz vor dem Ziel der Zielplatz, solange voraus kein Luftraum
        // liegt, in dem etwas zu tun ist.
        if !matches!(zone, NextZone::Ahead { .. })
            && let Some(destination) = self.destination_ahead(fix)
        {
            return Some(destination);
        }
        Some(zone)
    }

    /// Öffnet kurz vor dem Ziel das Blatt zum Zielplatz, niedrig und einmal
    /// je Anflug (UX-041). Die Regel steht in [`crate::arrival`].
    fn watch_arrival(&mut self, fix: &PositionFix) {
        let in_flight_area = self.session.phase() == Phase::Fly;
        let airborne = self
            .session
            .status(fix.time)
            .flight
            .is_some_and(|flight| flight.times.airborne);
        let approach = self.approach(fix);
        let covered = match &approach {
            Some(approach)
                if self.sheets.sheets().iter().any(
                    |sheet| matches!(sheet, Sheet::Airport { key } if *key == approach.key),
                ) =>
            {
                Covered::ThisAirport
            }
            _ if self.sheets.top().is_some() || self.pages.top().is_some() => Covered::Other,
            _ => Covered::Free,
        };
        let step = self
            .arrival
            .observe(in_flight_area, airborne, approach.as_ref(), covered);
        if let ArrivalStep::Open(key) = step {
            let sheet = Sheet::Airport { key };
            if let Ok(name) = self.check_sheet(&sheet) {
                self.sheets.open_low(sheet, name);
            }
        }
    }

    /// Der Flugplatz, zu dem das Flugzeug unterwegs ist und an dem es
    /// landet: der letzte Wegpunkt der Route oder ein Flugplatz mit
    /// Zwischenlandung, wenn er der nächste Wegpunkt ist.
    fn approach(&self, fix: &PositionFix) -> Option<Approach> {
        let state = &self.route.state;
        state.plan.as_ref()?;
        let last = state.waypoints.len().checked_sub(1)?;
        let target = self.route.tracker.target().clamp(1, last.max(1));
        let waypoint = state.waypoints.get(target)?;
        let airport = waypoint.airport.as_ref()?;
        if target != last && waypoint.stop.is_none() {
            return None;
        }
        let distance = ofd_geo::distance(fix.position, airport.position).ok()?;
        let time = reliable_track(fix).and_then(|(_, speed)| speed.time_for(distance).ok());
        Some(Approach {
            key: PointKey {
                kind: PointKind::Airport,
                source: airport.origin.source,
                record_id: airport.origin.record_id.clone(),
            },
            name: airport
                .icao
                .clone()
                .filter(|icao| !icao.is_empty())
                .unwrap_or_else(|| airport.name.clone()),
            distance,
            time,
        })
    }

    /// Der Zielplatz für die Zeile „Nächste Zone“: wenn der letzte Wegpunkt
    /// der Route ein Flugplatz ist, das Flugzeug dorthin unterwegs und nah
    /// genug.
    fn destination_ahead(&self, fix: &PositionFix) -> Option<NextZone> {
        let state = &self.route.state;
        state.plan.as_ref()?;
        let last = state.waypoints.len().checked_sub(1)?;
        if self.route.tracker.target().clamp(1, last.max(1)) != last {
            return None;
        }
        let airport = state.waypoints.last()?.airport.as_ref()?;
        let (_, speed) = reliable_track(fix)?;
        let distance = ofd_geo::distance(fix.position, airport.position).ok()?;
        destination_zone(airport, distance, speed.time_for(distance).ok())
    }

    /// `map.focus`: der Ort einer Zeile auf der Karte (PLN-009).
    fn focus_on(&self, target: &FocusTarget) -> Result<MapFocus, CoreError> {
        let nothing = CoreError::NothingToFocus;
        let state = &self.route.state;
        let area = |airspace: &Airspace| {
            MapFocus::around(
                crate::alerting::airspace_title(airspace),
                Highlight::Area(airspace.shape.corners().to_vec()),
            )
        };
        let focus = match target {
            FocusTarget::Airspace { source, record_id } => {
                let wanted = |airspace: &Airspace| {
                    airspace.origin.source == *source && airspace.origin.record_id == *record_id
                };
                // Zuerst die Lufträume der Route, dann die der offenen
                // Auskunft, der Warnungen und der Zeile „Nächste Zone“.
                let on_route = state.plan.as_ref().and_then(|plan| {
                    plan.airspaces
                        .iter()
                        .map(|crossing| &crossing.airspace)
                        .find(|airspace| wanted(airspace))
                        .cloned()
                });
                let inspected = || {
                    let nav = self.nav.as_ref()?;
                    nav.store
                        .airspaces_at(self.inspected?)
                        .ok()?
                        .into_iter()
                        .find(|airspace| wanted(airspace))
                };
                let alerted = || {
                    self.alerts_at.and_then(|at| {
                        self.alerts
                            .alerts(at)
                            .into_iter()
                            .map(|alert| alert.airspace)
                            .find(|airspace| wanted(airspace))
                    })
                };
                let zone = || {
                    self.next_zone
                        .as_ref()
                        .and_then(|(_, zone)| zone.airspace())
                        .filter(|airspace| wanted(airspace))
                        .cloned()
                };
                let airspace = on_route
                    .or_else(inspected)
                    .or_else(alerted)
                    .or_else(zone)
                    .ok_or(nothing.clone())?;
                area(&airspace)
            }
            FocusTarget::Waypoint(index) => state.waypoints.get(*index).and_then(|waypoint| {
                MapFocus::around(waypoint.name.clone(), Highlight::Point(waypoint.position))
            }),
            FocusTarget::Leg(index) => state.lines.get(*index).and_then(|line| {
                let from = state.waypoints.get(*index)?;
                let to = state.waypoints.get(index + 1)?;
                MapFocus::around(
                    format!("{} → {}", from.name, to.name),
                    Highlight::Line(line.clone()),
                )
            }),
            FocusTarget::Frequency(index) => state
                .plan
                .as_ref()
                .and_then(|plan| plan.frequencies.get(*index))
                .and_then(|entry| match (&entry.airspace, &entry.airport) {
                    (Some(airspace), _) => area(airspace),
                    (None, Some(airport)) => {
                        MapFocus::around(entry.title.clone(), Highlight::Point(airport.position))
                    }
                    (None, None) => None,
                }),
        };
        focus.ok_or(nothing)
    }

    /// `plan.page`: die Seite Planung (UX-010, UX-011).
    fn plan_page(&self, clock: &Clock, local_offset_s: Option<i32>) -> PlanPage {
        plan_page(&PlanPageInputs {
            place: self.plan_place,
            route: &self.route_status(),
            flight: &self.flight_status(),
            briefing: &self.briefing(clock, local_offset_s),
            local_offset_s,
            simulating: self.simulation.is_some(),
            back_to: self.plan_return,
        })
    }

    /// `flight.briefing`: die Liste „Briefing“ (BRF-001).
    fn briefing(&self, clock: &Clock, local_offset_s: Option<i32>) -> Briefing {
        // Hinweise zu den Paketen gibt es nur über einer Paketablage; ein
        // Kern über einem einzelnen Paket hat keine.
        let mut notices = match self.library_root {
            Some(_) => DataSummary::of(&self.library, clock.utc.date()).notices,
            None => Vec::new(),
        };
        notices.extend(self.load_problems.iter().cloned());
        // Die Basiskarte prüft die Liste nicht: Ohne sie fehlt der
        // Hintergrund, die Rechnung nicht.
        notices.retain(|notice| !matches!(notice, DataNotice::Missing(PackageKind::BaseMap)));
        briefing(&BriefingInputs {
            plan: self.route.state.plan.as_ref(),
            nav: self.nav.as_ref().map(|nav| &nav.data),
            notices: &notices,
            unchecked_days: self.updates.unchecked_days(unix_whole_seconds(clock)),
            today: clock.utc.date(),
            has_terrain: self.terrain.is_some(),
            flight: &self.flight_status(),
            local_offset_s,
            weather: self.weather_inputs(clock),
            notams: self.flight_notams(clock),
            flight_plan: self.flight_plan(),
        })
    }

    /// Kraftstoff im Flug (FUEL-002): ab dem ersten Abheben die Uhrzeit, bis
    /// zu der der Kraftstoff reicht, und die, ab der die Reserve angegriffen
    /// wird. Nur mit einer Angabe des Piloten zum Kraftstoff an Bord: Eine
    /// Uhrzeit aus einem angenommenen vollen Tank stünde im Flug fester da,
    /// als sie ist.
    fn fuel_in_flight(&self, phase: &crate::phase::PhaseStatus) -> Option<FuelInFlight> {
        let flight = phase.flight?;
        if flight.times.takeoff_unseen {
            return None;
        }
        let takeoff = flight.takeoff?;
        let on_board = self.flight.fuel_on_board?;
        let aircraft = self.flight_aircraft()?;
        let flow = aircraft.profile.fuel_flow?;
        if aircraft
            .profile
            .usable_fuel
            .is_some_and(|usable| on_board > usable)
        {
            return None;
        }
        let reserve = flow.used_in(self.flight.reserve.unwrap_or(aircraft.profile.reserve));
        let at = |after: Duration| {
            utc_from_unix((unix_seconds(takeoff) + after.as_secs_f64()).floor()).ok()
        };
        Some(FuelInFlight {
            dry_at: at(flow.time_for(on_board))?,
            reserve_at: at(flow.time_for(on_board.saturating_sub(reserve)))?,
            on_board,
        })
    }

    /// Die Zeile „Nächste Zone“ zum Zeitpunkt `now`: mit der Zeit, die bis
    /// zum Eintritt noch bleibt. `None` ohne gültige Position und wenn der
    /// letzte Fix zu lange her ist.
    fn next_zone_display(&self, has_position: bool, now: Duration) -> Option<NextZone> {
        let (at, zone) = self.next_zone.as_ref()?;
        let computed = self.next_zone_at?;
        if !has_position || now.saturating_sub(computed) > NEXT_ZONE_MAX_AGE {
            return None;
        }
        let elapsed = now.saturating_sub(*at);
        Some(match zone {
            NextZone::Ahead {
                airspace,
                title,
                time,
                distance,
                contact,
            } => NextZone::Ahead {
                airspace: Arc::clone(airspace),
                title: title.clone(),
                time: time.saturating_sub(elapsed),
                distance: *distance,
                contact: contact.clone(),
            },
            NextZone::Destination {
                airport,
                title,
                distance,
                time,
                contact,
            } => NextZone::Destination {
                airport: Arc::clone(airport),
                title: title.clone(),
                distance: *distance,
                time: time.map(|time| time.saturating_sub(elapsed)),
                contact: contact.clone(),
            },
            other => other.clone(),
        })
    }

    /// Sichert Bereich und Flug als Text, den die App ablegt und nach einem
    /// Neustart mit `phase.restore` wieder übergibt (PHASE-001). `None`,
    /// solange die Simulation läuft.
    #[must_use]
    pub fn session_snapshot(&self, clock: Clock) -> Option<String> {
        self.session.snapshot(&clock, self.simulation.is_some())
    }

    /// Der Bereich, in dem die App ist.
    #[must_use]
    pub fn phase(&self) -> crate::phase::Phase {
        self.session.phase()
    }

    /// Rechnet die Luftraumwarnungen mit einem Fix neu: Linie der
    /// Vorausschau legen, Lufträume daran aus den Daten holen, an den
    /// Monitor geben. Das läuft mit jedem Fix, auch wenn die Oberfläche
    /// nichts zeichnet, etwa bei gesperrtem Bildschirm (ALR-009).
    fn watch_airspace(&mut self, fix: &PositionFix) {
        if self
            .alerts_at
            .is_some_and(|last| fix.time >= last && fix.time - last < ALERT_INTERVAL)
        {
            return;
        }
        let Some(nav) = self.nav.as_ref() else {
            return;
        };
        self.alerts_at = Some(fix.time);
        let utc = self
            .last_clock
            .get()
            .and_then(|clock| clock.at(fix.time).ok())
            .map(|clock| clock.utc);
        // In Planung und Nachbereitung ruht die Luftraumwarnung, solange
        // das Flugzeug nicht rollt oder fliegt (ALR-012): Der Monitor
        // erfährt dann keine Geschwindigkeit, für ihn steht das Flugzeug.
        // Er zeigt nichts, zählt keinen Ton, und was er sich gemerkt hat,
        // bleibt: Beim Losrollen gelten die Lufträume am Ort als bekannt.
        let watching = self.session.watches_airspace(fix.ground_speed);
        let observation = Observation {
            time: fix.time,
            position: fix.position,
            track: fix.track,
            ground_speed: fix.ground_speed.filter(|_| watching),
            altitude: fix.gnss_altitude,
            qnh: self.effective_qnh(),
            utc,
        };
        let crossings = lookahead_line(&observation, self.alerts.settings())
            .map_err(|err| err.to_string())
            .and_then(|line| match line {
                // Nur Lufträume, vor denen gewarnt werden kann.
                Some(line) => nav
                    .store
                    .airspaces_along_where(&line, &|airspace| highest_level(airspace).is_some())
                    .map_err(|err| err.to_string()),
                None => Ok(Vec::new()),
            });
        let crossings = match crossings {
            Ok(crossings) => crossings,
            Err(_) => {
                // Lieber keine Warnung als eine, auf die kein Verlass ist;
                // die Anzeige sagt, dass nicht überwacht wird.
                self.alerts_failed = true;
                self.alerts.reset();
                return;
            }
        };
        self.alerts_failed = false;
        let terrain = self.terrain.as_ref();
        let ground = |position: LatLon| {
            terrain.and_then(|terrain| terrain.store.elevation_at(position).ok().flatten())
        };
        self.alerts.update(&observation, &crossings, &ground);

        // Wen rufen: einmal je Luftraum suchen, sobald vor ihm gewarnt wird.
        let unknown: Vec<Arc<Airspace>> = self
            .alerts
            .alerts(fix.time)
            .into_iter()
            .map(|alert| alert.airspace)
            .filter(|airspace| !self.contacts.contains_key(&airspace.origin.record_id))
            .collect();
        if !unknown.is_empty()
            && let Ok(points) = self.points()
        {
            for airspace in unknown {
                self.contacts.insert(
                    airspace.origin.record_id.clone(),
                    contact_for(&airspace, &points),
                );
            }
        }
    }

    /// Die Warnungen für die Anzeige zum Zeitpunkt `clock`.
    fn alert_display(
        &self,
        has_position: bool,
        clock: &Clock,
    ) -> (Vec<AlertDisplay>, AlertMonitoring) {
        if self.nav.is_none() {
            return (Vec::new(), AlertMonitoring::NoData);
        }
        if self.alerts_failed {
            return (Vec::new(), AlertMonitoring::NoData);
        }
        if !has_position {
            return (Vec::new(), AlertMonitoring::NoPosition);
        }
        let monitoring = AlertMonitoring::of(self.alerts.monitoring(clock.monotonic));
        let alerts = self
            .alerts
            .alerts(clock.monotonic)
            .into_iter()
            .map(|alert| {
                let contact = self
                    .contacts
                    .get(&alert.airspace.origin.record_id)
                    .cloned()
                    .flatten();
                describe(alert, contact)
            })
            .collect();
        (alerts, monitoring)
    }

    /// Die Schwellen der Luftraumwarnungen.
    #[must_use]
    pub fn alert_settings(&self) -> &AlertSettings {
        self.alerts.settings()
    }

    /// Das QNH, wenn der Pilot eines gesetzt hat.
    #[must_use]
    pub fn qnh(&self) -> Option<Qnh> {
        self.qnh
    }

    /// Das QNH, mit dem gerechnet wird: die Eingabe des Piloten, ohne sie
    /// das der nächsten Wetterstation (WX-008).
    #[must_use]
    pub fn qnh_in_use(&self) -> Option<Qnh> {
        self.effective_qnh()
    }

    /// Die geplante Reiseflughöhe.
    #[must_use]
    pub fn planned_altitude(&self) -> Option<AltitudeAmsl> {
        self.flight.altitude
    }

    /// `profile.describe`: das Vertikalprofil entlang der Route oder, im
    /// Flug, voraus.
    fn profile(&mut self, request: &ProfileRequest) -> Result<Profile, CoreError> {
        let geo = |err: ofd_geo::GeoError| CoreError::Route(RouteError::Geo(err));
        let nav = self.nav.as_ref().ok_or(CoreError::NoNavdata)?;
        let terrain = self.terrain.as_ref().map(|terrain| &terrain.store);
        let terrain_source = terrain.map(|store| TerrainSource {
            name: store.source().to_owned(),
            as_of: store.as_of(),
        });
        // Im Flug: mit gültiger Position und verlässlichem Kurs.
        let flying = self
            .ownship(&request.clock)
            .and_then(|ownship| ownship.track.map(|track| (ownship, track)));
        let state = &self.route.state;
        let plan = state.plan.as_ref();

        let (ownship, track) = match (flying, plan) {
            (Some(flying), _) if !(request.whole_route && plan.is_some()) => flying,
            (_, Some(plan)) => {
                // Die ganze Route, mit dem, was der Plan schon gerechnet hat.
                let length = plan.route.total_distance();
                let waypoints = plan
                    .route
                    .legs()
                    .iter()
                    .map(|leg| leg.start_distance)
                    .chain(std::iter::once(length))
                    .zip(&plan.waypoints)
                    .map(|(distance, waypoint)| ProfileWaypoint {
                        name: waypoint.name.clone(),
                        distance,
                    })
                    .collect();
                return Ok(profile::build(ProfileParts {
                    kind: ProfileKind::Route,
                    length,
                    samples: plan
                        .terrain
                        .as_ref()
                        .map(|terrain| terrain.samples.as_slice()),
                    crossings: &plan.airspaces,
                    planned: plan.altitudes.as_deref(),
                    waypoints,
                    own_altitude: None,
                    cruise: plan.cruise,
                    altitude_plan: plan.cruise.map(|cruise| {
                        altitude_plan(
                            cruise,
                            &plan.waypoints,
                            length,
                            terrain,
                            plan.navlog.computed(),
                        )
                    }),
                    planned_altitude: plan
                        .navlog
                        .computed()
                        .and_then(|navlog| navlog.vertical.as_ref())
                        .map_or_else(Vec::new, |vertical| {
                            vertical
                                .points
                                .iter()
                                .map(|mark| (mark.distance, mark.altitude))
                                .collect()
                        }),
                    terrain_source,
                    qnh: self.effective_qnh(),
                    utc: request.clock.utc,
                    columns: request.columns,
                    data: nav.data.clone(),
                }));
            }
            (_, None) => return Err(CoreError::NoProfile),
        };

        let reach_nm = if request.reach.as_nm().is_finite() && request.reach.as_nm() > 0.0 {
            request.reach.as_nm()
        } else {
            DEFAULT_REACH_NM
        };
        let reach_m = Distance::from_nm(reach_nm.clamp(*REACH_NM.start(), *REACH_NM.end()))
            .map_err(|err| geo(err.into()))?
            .as_m();
        let mut path = vec![ownship.position];
        let mut waypoints = Vec::new();
        let kind = match plan {
            Some(_) => {
                // Von der eigenen Position zum nächsten Wegpunkt und weiter
                // auf der Route, bis die Reichweite erreicht ist.
                let last = state.waypoints.len().saturating_sub(1);
                let target = self.route.tracker.target().clamp(1, last.max(1));
                let mut flown_m = 0.0;
                let mut from = ownship.position;
                for waypoint in state.waypoints.iter().skip(target) {
                    let line = ofd_geo::inverse(from, waypoint.position).map_err(geo)?;
                    let leg_m = line.distance.as_m();
                    if leg_m < 1.0 {
                        continue;
                    }
                    if flown_m + leg_m > reach_m {
                        let rest =
                            Distance::from_m(reach_m - flown_m).map_err(|err| geo(err.into()))?;
                        path.push(ofd_geo::direct(from, line.initial_course, rest).map_err(geo)?);
                        break;
                    }
                    flown_m += leg_m;
                    path.push(waypoint.position);
                    waypoints.push(ProfileWaypoint {
                        name: waypoint.name.clone(),
                        distance: Distance::from_m(flown_m).map_err(|err| geo(err.into()))?,
                    });
                    from = waypoint.position;
                }
                ProfileKind::RouteAhead
            }
            None => ProfileKind::TrackAhead,
        };
        if path.len() < 2 {
            // Ohne Route oder schon am letzten Wegpunkt: geradeaus.
            let reach = Distance::from_m(reach_m).map_err(|err| geo(err.into()))?;
            path.push(ofd_geo::direct(ownship.position, track, reach).map_err(geo)?);
        }
        let mut length_m = 0.0;
        for pair in path.windows(2) {
            if let [from, to] = pair {
                length_m += ofd_geo::distance(*from, *to).map_err(geo)?.as_m();
            }
        }
        let crossings = nav.store.airspaces_along(&path)?;
        let samples = terrain.and_then(|store| {
            let model = |position: LatLon| store.elevation_at(position).ok().flatten();
            sample_corridor(&path, &model).ok()
        });
        Ok(profile::build(ProfileParts {
            kind,
            length: Distance::from_m(length_m).map_err(|err| geo(err.into()))?,
            samples: samples.as_deref(),
            crossings: &crossings,
            planned: None,
            waypoints,
            own_altitude: ownship.gnss_altitude,
            cruise: self.flight.altitude,
            altitude_plan: None,
            planned_altitude: Vec::new(),
            terrain_source,
            qnh: self.effective_qnh(),
            utc: request.clock.utc,
            columns: request.columns,
            data: nav.data.clone(),
        }))
    }

    fn inspect(
        &self,
        parameters: &InspectMap,
        points: &PointIndex,
    ) -> Result<Inspection, CoreError> {
        let nav = self.nav.as_ref().ok_or(CoreError::NoNavdata)?;
        let position = parameters.position;
        let airspaces = inspected_airspaces(nav.store.airspaces_at(position)?, &parameters.clock);

        let radius = parameters
            .radius
            .as_m()
            .clamp(MIN_INSPECT_RADIUS_M, MAX_INSPECT_RADIUS_M);
        // Der Wert liegt nach dem Begrenzen sicher im gültigen Bereich.
        let radius = Distance::from_m(radius).unwrap_or(Distance::ZERO);
        let mut airports = nav.store.airports_near(position, radius)?;
        airports.truncate(MAX_INSPECT_AIRPORTS);
        let point = points
            .nearest_within(position, radius)
            .map(|(point, apart)| (point.clone(), apart));

        let display = position_display(
            &self.position.state(parameters.clock.monotonic),
            &parameters.clock,
            self.simulation.is_some(),
        );
        let from_ownship = display
            .ownship
            .as_ref()
            .and_then(|ownship| from_ownship(ownship, position, &parameters.clock));

        let terrain = self.terrain.as_ref().and_then(|terrain| {
            let elevation = terrain.store.elevation_at(position).ok().flatten()?;
            Some(InspectedTerrain {
                elevation,
                source: terrain.store.source().to_owned(),
                as_of: terrain.store.as_of(),
            })
        });

        Ok(Inspection {
            position,
            airspaces,
            airports,
            point,
            from_ownship,
            terrain,
            notams: self
                .notams
                .at(position, radius, unix_time(&parameters.clock)),
            notam_source: self
                .notams
                .fetched()
                .map(|_| self.notams.status(unix_time(&parameters.clock)).label()),
            data: nav.data.clone(),
        })
    }

    /// Der Stand, den die Karte zum Zeitpunkt `clock` zeigt.
    #[must_use]
    pub fn display(&self, clock: Clock) -> DisplayState {
        self.last_clock.set(Some(clock));
        let position = position_display(
            &self.position.state(clock.monotonic),
            &clock,
            self.simulation.is_some(),
        );
        let map_bearing = match self.orientation {
            Orientation::TrackUp => self.last_track,
            Orientation::NorthUp => TrueCourse::NORTH,
        };
        let mut data = DataSummary::of(&self.library, clock.utc.date());
        data.notices.extend(self.load_problems.iter().cloned());
        let route = self.route_display(position.ownship.as_ref(), &clock);
        let (alerts, alert_monitoring) = self.alert_display(position.ownship.is_some(), &clock);
        // Wird es eng, übernimmt das Warnbanner: Solange es denselben
        // Luftraum unbestätigt zeigt, tritt die Zeile zurück. Nach dem
        // Bestätigen steht sie mit der Frequenz wieder da.
        let next_zone = self
            .next_zone_display(position.ownship.is_some(), clock.monotonic)
            .filter(|zone| match zone {
                NextZone::Ahead { airspace, .. } => !alerts.iter().any(|display| {
                    !display.alert.acknowledged && display.alert.airspace.origin == airspace.origin
                }),
                _ => true,
            });
        let phase = self.session.status(clock.monotonic);
        let own = OwnState {
            position: position.ownship.as_ref().map(|ownship| ownship.position),
            altitude: position
                .ownship
                .as_ref()
                .and_then(|ownship| ownship.gnss_altitude),
            qnh: self.effective_qnh(),
        };
        let targets = self.receiver.targets(&own, clock.monotonic);
        let now = ofd_wx::UnixTime::from_seconds(unix_seconds(clock.utc).floor() as i64);
        let radar = self
            .layers
            .is_on(Layer::Radar)
            .then(|| RadarDisplay::at(now))
            .flatten();
        let traffic = self.receiver.status(&targets, clock.monotonic);
        let speed_unit = self
            .flight_aircraft()
            .map(|aircraft| aircraft.profile.speed_unit)
            .unwrap_or_default();
        let notam_status = self.notams.status(unix_time(&clock));
        let layers = layers::display(
            phase.content,
            self.layer_availability(notam_status.origin.is_some(), traffic.is_some()),
            &self.layers,
        );
        // Hat die App selbst nachgesehen und nichts Neueres gefunden, sagt
        // die Meldung zu alten Daten das, statt auf die Einstellungen zu
        // zeigen. Wartet ein geladener Stand, gibt es Neueres.
        let data_hint = self
            .library
            .waiting()
            .is_empty()
            .then(|| self.updates.nothing_newer(unix_whole_seconds(&clock)))
            .flatten();
        let messages = messages(&MessageInputs {
            content: phase.content,
            alerts: &alerts,
            next_zone: next_zone.as_ref(),
            position_notice: position.notice,
            last_fix_age: position.last_fix_age,
            ownship: position.ownship.as_ref(),
            monitoring: alert_monitoring,
            simulation: self.simulation_display(),
            simulation_ended: self.simulation_ended_notice(clock.monotonic),
            traffic: traffic.as_ref(),
            data: &data.notices,
            data_age: self.shows_data_age(),
            data_hint: data_hint.as_deref(),
            route: route.as_ref(),
            highlight: self.focus.as_ref().map(|focus| focus.title.as_str()),
            route_change: self.route_change_notice(clock.monotonic),
            offer_end: phase.offer_end,
            arrival: self.arrival.offer(),
        });
        // Was das Nachsehen nach neuen Daten zu sagen hat, steht zuletzt.
        let messages = {
            let mut all = messages;
            all.extend(self.update_messages(clock.monotonic));
            all
        };
        let flight_data = layers.flight_data.then(|| {
            flight_data(
                position.ownship.as_ref(),
                speed_unit,
                route.as_ref().filter(|_| phase.content.guidance),
                layers.waypoint,
            )
        });
        let sources = source_line(&SourceInputs {
            data: &data,
            choice: &self.layers,
            weather: &self.weather.status(&clock),
            notams: &notam_status,
            radar: radar.as_ref(),
            traffic: traffic.as_ref(),
        });
        let qnh_source = self.qnh_source(&clock);
        DisplayState {
            menu: menu(phase.phase, &self.checklist_board()),
            plan: self.plan_place,
            plan_profile_open: self.plan_profile,
            pages: self.page_frames(),
            sheet: self.sheet_frame(),
            route_changes: self.route_changes(),
            debrief_view: self.debrief_view,
            layers,
            messages,
            flight_data,
            sources,
            qnh_line: qnh_line(self.effective_qnh(), qnh_source.as_ref()),
            qnh_source,
            // Der Bestand zählt mit jeder Änderung hoch; dazu kommt die
            // Minute, weil eine Meldung mit der Zeit veraltet.
            weather_stamp: self
                .weather
                .revision()
                .wrapping_mul(100_000)
                .wrapping_add((now.as_seconds() / 60).rem_euclid(100_000).unsigned_abs()),
            // Was wirkt, ändert sich mit der Zeit; die Karte zeichnet alle
            // zehn Minuten neu.
            notam_stamp: self
                .notams
                .revision()
                .wrapping_mul(100_000)
                .wrapping_add((now.as_seconds() / 600).rem_euclid(100_000).unsigned_abs()),
            radar,
            traffic,
            fuel: self.fuel_in_flight(&phase),
            speed_unit,
            focus: self.focus.clone(),
            phase,
            next_zone,
            overlay_geojson: overlay_geojson(
                position.ownship.as_ref(),
                position.last_known,
                self.inspected,
                &RouteOverlay {
                    waypoints: &self.route.state.waypoints,
                    lines: &self.route.state.lines,
                    target: route.as_ref().map(|route| route.target),
                },
                &alerts,
                self.focus.as_ref(),
                traffic_features(&targets),
            ),
            alerts,
            alert_monitoring,
            alert_sounds: self.alerts.sounds(),
            qnh: self.effective_qnh(),
            route,
            last_known: position.last_known,
            ownship: position.ownship,
            position_notice: position.notice,
            last_fix_age: position.last_fix_age,
            orientation: self.orientation,
            map_bearing,
            follow: self.follow,
            theme: self.theme_at(&clock),
            simulating: self.simulation.is_some(),
            simulation: self.simulation_display(),
            data,
            inspected: self.inspected,
        }
    }

    /// Die Route in der Anzeige: der nächste Wegpunkt und, mit gültiger
    /// Position, die Führung dorthin.
    fn route_display(&self, ownship: Option<&Ownship>, clock: &Clock) -> Option<RouteDisplay> {
        let state = &self.route.state;
        let plan = state.plan.as_ref()?;
        let last = state.waypoints.len().checked_sub(1)?;
        let target = self.route.tracker.target().clamp(1, last.max(1));
        let guidance = ownship.and_then(|ownship| {
            let speed = ownship
                .ground_speed
                .filter(|speed| speed.as_kt() >= MIN_TRACK_SPEED_KT);
            let guidance = self
                .route
                .tracker
                .guidance(&plan.route, ownship.position, speed)
                .ok()?;
            Some(RouteGuidance {
                distance: guidance.distance,
                bearing: guidance.bearing,
                magnetic_bearing: magnetic_variation(
                    ownship.position,
                    ownship.gnss_altitude,
                    clock,
                )
                .map(|variation| guidance.bearing.to_magnetic(variation)),
                time: guidance.time,
                remaining_distance: guidance.remaining_distance,
                remaining_time: guidance.remaining_time,
            })
        });
        Some(RouteDisplay {
            direct_to: state.direct_to,
            can_resume: self.suspended.is_some(),
            waypoints: state.waypoints.len(),
            target,
            target_name: state
                .waypoints
                .get(target)
                .map(|waypoint| waypoint.name.clone())
                .unwrap_or_default(),
            target_is_last: target == last,
            guidance,
        })
    }

    /// Der Kartenstil für MapLibre als JSON: aus den geladenen Paketen, im
    /// geltenden Farbschema und ohne die Ebenen, die der Pilot von der Karte
    /// genommen hat (UX-004). `glyphs_dir` ist der Ordner mit den Schriften
    /// der App; ohne ihn hat die Karte keine Beschriftung.
    #[must_use]
    pub fn map_style(&self, glyphs_dir: Option<&Path>) -> String {
        let mut style = self.full_map_style(glyphs_dir);
        hide_layers(&mut style, &self.layers.hidden_map_content());
        style.to_string()
    }

    /// Der Kartenstil mit allen Schichten.
    fn full_map_style(&self, glyphs_dir: Option<&Path>) -> serde_json::Value {
        let file = |kind: PackageKind| {
            self.library
                .current(kind)
                .and_then(InstalledPackage::data_file)
        };
        map_style(&StyleInputs {
            theme: self.theme(),
            base_map: file(PackageKind::BaseMap),
            aero_layer: file(PackageKind::AeroLayer),
            relief: file(PackageKind::Hillshade),
            glyphs_dir: glyphs_dir.map(Path::to_owned),
        })
    }

    /// Die Schichten des Kartenstils, die zu einer Ebene gehören, mit der
    /// Angabe, ob sie zu sehen sind (UX-004). Damit schaltet die Oberfläche
    /// eine Ebene, ohne den ganzen Stil neu zu laden. Die Grenze eines
    /// Luftraums, vor dem gewarnt wird, gehört zu keiner Ebene und bleibt
    /// stehen.
    #[must_use]
    pub fn map_layer_visibility(&self, glyphs_dir: Option<&Path>) -> Vec<(String, bool)> {
        switchable_layers(&self.full_map_style(glyphs_dir))
            .into_iter()
            .map(|(id, layer)| (id, self.layers.is_on(layer)))
            .collect()
    }

    /// Was der Pilot unter „Ebenen“ gewählt hat.
    #[must_use]
    pub fn layer_choice(&self) -> &LayerChoice {
        &self.layers
    }

    /// Sichert die Wahl unter „Ebenen“ samt Farbschema und Ausrichtung, für
    /// [`Command::RestoreLayers`] nach einem Neustart (UX-004). Im selben
    /// Stand steht, ob das Höhenprofil der Seite Planung aus- oder
    /// eingeklappt ist (UX-010).
    #[must_use]
    pub fn layers_snapshot(&self) -> String {
        self.layers.snapshot(self.orientation, self.plan_profile)
    }

    /// Wozu es etwas zu zeigen gibt: ohne das gibt es die Kachel nicht.
    /// `notams` sagt, ob NOTAMs geladen sind, `traffic`, ob ein
    /// Verkehrsempfänger etwas gemeldet hat.
    fn layer_availability(&self, notams: bool, traffic: bool) -> LayerAvailability {
        let loaded = |kind: PackageKind| {
            self.library
                .current(kind)
                .and_then(InstalledPackage::data_file)
                .is_some()
        };
        LayerAvailability {
            airspaces: loaded(PackageKind::AeroLayer),
            terrain: loaded(PackageKind::Hillshade),
            notams,
            traffic,
        }
    }

    /// Das Farbschema, das zum Zeitpunkt `clock` gilt (UX-006). Bei der Wahl
    /// „Automatisch“ zählt der Ort des Flugzeugs: der gültige Fix, sonst der
    /// letzte, den der Empfänger genannt hat. Fällt die Position nachts aus,
    /// springt die Karte so nicht auf den hellen Tagstil. Gab es noch nie
    /// eine Position, gilt der Tagstil.
    fn theme_at(&self, clock: &Clock) -> Theme {
        let position = match self.position.state(clock.monotonic) {
            PositionState::Valid { fix, .. } => Some(fix.position),
            PositionState::Lost { last, .. } => last.map(|fix| fix.position),
            PositionState::Waiting => None,
        };
        self.layers.theme.theme_at(position, clock.utc)
    }

    /// Herkunft der geladenen Navigationsdaten, wenn welche geladen sind.
    #[must_use]
    pub fn data(&self) -> Option<&DataStatus> {
        self.nav.as_ref().map(|nav| &nav.data)
    }

    /// Die Paketablage, wie sie zuletzt gelesen wurde.
    #[must_use]
    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Das Farbschema, das gilt: nach der Wahl des Piloten und, bei
    /// „Automatisch“, nach der letzten Uhr, die die App genannt hat. Ohne
    /// Uhr gilt der Tagstil.
    #[must_use]
    pub fn theme(&self) -> Theme {
        match self.last_clock.get() {
            Some(clock) => self.theme_at(&clock),
            None => self.layers.theme.without_position(),
        }
    }

    /// Die Route mit Legs, Lufträumen und Navlog, sobald sie mindestens
    /// zwei Wegpunkte hat.
    #[must_use]
    pub fn route(&self) -> Option<&RoutePlan> {
        self.route.state.plan.as_ref()
    }
}

/// Hinweis zu einem geprüften Paket, das sich nicht öffnen ließ.
fn unusable(package: &InstalledPackage, err: &dyn std::fmt::Display) -> DataNotice {
    DataNotice::Rejected {
        name: package.id.name(),
        reason: err.to_string(),
    }
}
