//! Zustand des Kerns: die geladenen Daten, die eigene Position, die
//! Einstellungen der Karte und die aktuelle Route.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ofd_flight::{PositionFix, PositionTracker, RouteTracker};
use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, FileCheck, Manifest, NavStore, PackageError, PackageSource, TerrainStore,
    open_package,
};
use ofd_units::{Distance, TrueCourse};

use crate::command::{Command, CoreError, Outcome, PlanRoute, RouteEdit, WaypointRef};
use crate::library::{InstalledPackage, Library, PackageKind, QUICK_CHECK_BYTES};
use crate::mapstyle::{StyleInputs, map_style};
use crate::moving_map::{
    DataNotice, DataSummary, DisplayState, InspectMap, InspectedTerrain, Inspection,
    MAX_INSPECT_AIRPORTS, MAX_INSPECT_RADIUS_M, MIN_INSPECT_RADIUS_M, MIN_TRACK_SPEED_KT,
    Orientation, Ownship, RouteDisplay, RouteGuidance, RouteOverlay, Theme, from_ownship,
    inspected_airspaces, magnetic_variation, overlay_geojson, position_display, reliable_track,
};
use crate::packages::trusted_package_keys;
use crate::plan::{PlanContext, PlannedWaypoint, Planning, RoutePlan, RouteState, RouteStatus};
use crate::points::{PointIndex, landable};
use crate::sim::SimulatedFlight;
use crate::time::Clock;

/// Datei mit den Navigationsdaten in einem Paket.
pub const NAVDATA_FILE: &str = "navdata.sqlite";

/// So viele Treffer liefert die Suche höchstens.
pub const MAX_SEARCH_HITS: usize = 30;

/// So viele Plätze nennt die Liste der nächsten Flugplätze.
pub const NEAREST_AIRPORTS: usize = 15;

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
    planning: Option<Planning>,
    position: PositionTracker,
    simulation: Option<SimulatedFlight>,
    /// Der letzte verlässliche Kurs über Grund; bei Kurs oben zeigt die
    /// Karte dorthin, auch wenn gerade kein Kurs vorliegt.
    last_track: TrueCourse,
    orientation: Orientation,
    follow: bool,
    theme: Theme,
    inspected: Option<LatLon>,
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
        let manifest = open_package(package, &keys)?;
        if !manifest.files.iter().any(|file| file.path == NAVDATA_FILE) {
            return Err(CoreError::NotNavdata);
        }
        let nav = NavStore::open(&package.join(NAVDATA_FILE))?;
        let mut core = Self::with_store(nav, manifest.into());
        core.trusted_keys = keys;
        Ok(core)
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
            planning: None,
            position: PositionTracker::new(),
            simulation: None,
            last_track: TrueCourse::NORTH,
            orientation: Orientation::default(),
            follow: true,
            theme: Theme::default(),
            inspected: None,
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

        let mut library = core.scan_library()?;
        let superseded: Vec<PathBuf> = library
            .superseded()
            .into_iter()
            .map(|package| package.directory.clone())
            .collect();
        if !superseded.is_empty() {
            for directory in superseded {
                // Bleibt ein alter Ordner liegen, schadet das nicht: Benutzt
                // wird immer das neueste Paket.
                let _ = std::fs::remove_dir_all(directory);
            }
            library = core.scan_library()?;
        }
        core.adopt_library(library);
        Ok(core)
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
    pub fn adopt_library(&mut self, library: Library) {
        self.load_problems.clear();

        let navdata = library.current(PackageKind::Navdata);
        let same_nav = match (&self.nav, navdata) {
            (Some(nav), Some(package)) => nav.directory.as_deref() == Some(&*package.directory),
            (None, None) => true,
            _ => false,
        };
        if !same_nav {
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
            if let Some(package) = navdata {
                match NavStore::open(&package.directory.join(NAVDATA_FILE)) {
                    Ok(store) => {
                        self.nav = Some(Nav {
                            store,
                            data: package.manifest.clone().into(),
                            directory: Some(package.directory.clone()),
                            points: None,
                        });
                    }
                    Err(err) => self.load_problems.push(unusable(package, &err)),
                }
            }
            // Lässt sich die Route mit den neuen Daten nicht mehr bauen,
            // bleibt sie leer; der Pilot sieht das an der Karte.
            if let Some(snapshot) = saved_behind.or(saved) {
                let _ = self.edit_route(RouteEdit::Restore { snapshot });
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
        }
        self.library = library;
    }

    /// Führt einen Command aus.
    pub fn execute(&mut self, command: Command) -> Result<Outcome, CoreError> {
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
                if self.simulation.is_some() {
                    return Ok(Outcome::Ignored);
                }
                self.take_fix(fix)?;
                Ok(Outcome::Done)
            }
            Command::ReportPositionUnavailable { time } => {
                if self.simulation.is_some() {
                    return Ok(Outcome::Ignored);
                }
                self.position.report_unavailable(time);
                Ok(Outcome::Done)
            }
            Command::SetSimulation { on, time } => {
                if on == self.simulation.is_some() {
                    return Ok(Outcome::Ignored);
                }
                // Ein Fix der einen Quelle darf nie als Position der anderen
                // weitergelten.
                self.position = PositionTracker::new();
                self.simulation = if on {
                    let flight = SimulatedFlight::around_schoenhagen(time).map_err(|err| {
                        CoreError::Simulation {
                            detail: err.to_string(),
                        }
                    })?;
                    Some(flight)
                } else {
                    None
                };
                Ok(Outcome::Done)
            }
            Command::AdvanceSimulation { time } => {
                let Some(flight) = self.simulation else {
                    return Ok(Outcome::Ignored);
                };
                let fix = flight.fix_at(time).map_err(|err| CoreError::Simulation {
                    detail: err.to_string(),
                })?;
                self.take_fix(fix)?;
                Ok(Outcome::Done)
            }
            Command::SetOrientation(orientation) => {
                self.orientation = orientation;
                Ok(Outcome::Done)
            }
            Command::SetFollow(follow) => {
                self.follow = follow;
                Ok(Outcome::Done)
            }
            Command::SetTheme(theme) => {
                self.theme = theme;
                Ok(Outcome::Done)
            }
            Command::InspectMap(parameters) => {
                let points = self.points()?;
                let inspection = self.inspect(&parameters, &points)?;
                self.inspected = Some(parameters.position);
                Ok(Outcome::Inspected(Box::new(inspection)))
            }
            Command::ClearInspection => {
                self.inspected = None;
                Ok(Outcome::Done)
            }
            Command::SetPlanning {
                performance,
                wind,
                clock,
            } => {
                self.planning = performance.map(|performance| Planning {
                    performance,
                    wind,
                    clock,
                });
                self.replan()?;
                Ok(Outcome::Route(Box::new(self.route_status())))
            }
            Command::EditRoute(edit) => {
                self.edit_route(edit)?;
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
        }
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
            planning: self.planning.as_ref(),
        };
        work(&context, self)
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
        Ok(plan)
    }

    /// Führt einen Schritt an der Route aus. Scheitert er, bleibt die Route,
    /// wie sie war.
    fn edit_route(&mut self, edit: RouteEdit) -> Result<(), CoreError> {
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
                RouteEdit::Reverse => current.reversed(),
                RouteEdit::DirectTo { target, clock } => {
                    let ownship = core.ownship(clock).ok_or(CoreError::NoPosition)?;
                    current.direct_to(ownship.position, context.resolve(target)?)
                }
                RouteEdit::Restore { snapshot } => return context.restore(snapshot),
                RouteEdit::Clear | RouteEdit::Resume | RouteEdit::SetTarget { .. } => {
                    current.waypoints.clone()
                }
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
        Ok(())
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
            data: nav.data.clone(),
        })
    }

    /// Der Stand, den die Karte zum Zeitpunkt `clock` zeigt.
    #[must_use]
    pub fn display(&self, clock: Clock) -> DisplayState {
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
        DisplayState {
            overlay_geojson: overlay_geojson(
                position.ownship.as_ref(),
                position.last_known,
                self.inspected,
                &RouteOverlay {
                    waypoints: &self.route.state.waypoints,
                    lines: &self.route.state.lines,
                    target: route.as_ref().map(|route| route.target),
                },
            ),
            route,
            last_known: position.last_known,
            ownship: position.ownship,
            position_notice: position.notice,
            last_fix_age: position.last_fix_age,
            orientation: self.orientation,
            map_bearing,
            follow: self.follow,
            theme: self.theme,
            simulating: self.simulation.is_some(),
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
    /// gewählten Farbschema. `glyphs_dir` ist der Ordner mit den Schriften
    /// der App; ohne ihn hat die Karte keine Beschriftung.
    #[must_use]
    pub fn map_style(&self, glyphs_dir: Option<&Path>) -> String {
        let file = |kind: PackageKind| {
            self.library
                .current(kind)
                .and_then(InstalledPackage::data_file)
        };
        map_style(&StyleInputs {
            theme: self.theme,
            base_map: file(PackageKind::BaseMap),
            aero_layer: file(PackageKind::AeroLayer),
            relief: file(PackageKind::Hillshade),
            glyphs_dir: glyphs_dir.map(Path::to_owned),
        })
        .to_string()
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

    /// Das gewählte Farbschema.
    #[must_use]
    pub fn theme(&self) -> Theme {
        self.theme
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
