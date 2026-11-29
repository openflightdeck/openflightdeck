//! Zustand des Kerns: die geladenen Daten, die eigene Position, die
//! Einstellungen der Karte und die aktuelle Route.

use std::path::{Path, PathBuf};

use ofd_flight::{PositionFix, PositionTracker};
use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, FileCheck, Manifest, NavStore, PackageError, PackageSource, TerrainStore,
    open_package,
};
use ofd_units::{Distance, TrueCourse};

use crate::command::{Command, CoreError, Outcome};
use crate::library::{InstalledPackage, Library, PackageKind, QUICK_CHECK_BYTES};
use crate::mapstyle::{StyleInputs, map_style};
use crate::moving_map::{
    DataNotice, DataSummary, DisplayState, InspectMap, InspectedTerrain, Inspection,
    MAX_INSPECT_AIRPORTS, MAX_INSPECT_RADIUS_M, MIN_INSPECT_RADIUS_M, Orientation, Theme,
    from_ownship, inspected_airspaces, overlay_geojson, position_display, reliable_track,
};
use crate::packages::trusted_package_keys;
use crate::plan::{RoutePlan, plan_route};
use crate::sim::SimulatedFlight;
use crate::time::Clock;

/// Datei mit den Navigationsdaten in einem Paket.
pub const NAVDATA_FILE: &str = "navdata.sqlite";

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
    route: Option<RoutePlan>,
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
            route: None,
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
            self.nav = None;
            self.route = None;
            if let Some(package) = navdata {
                match NavStore::open(&package.directory.join(NAVDATA_FILE)) {
                    Ok(store) => {
                        self.nav = Some(Nav {
                            store,
                            data: package.manifest.clone().into(),
                            directory: Some(package.directory.clone()),
                        });
                    }
                    Err(err) => self.load_problems.push(unusable(package, &err)),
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
                let nav = self.nav.as_ref().ok_or(CoreError::NoNavdata)?;
                let plan = plan_route(&nav.store, &nav.data, &parameters)?;
                self.route = Some(plan.clone());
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
                let inspection = self.inspect(&parameters)?;
                self.inspected = Some(parameters.position);
                Ok(Outcome::Inspected(Box::new(inspection)))
            }
            Command::ClearInspection => {
                self.inspected = None;
                Ok(Outcome::Done)
            }
        }
    }

    fn take_fix(&mut self, fix: PositionFix) -> Result<(), CoreError> {
        self.position.report(fix)?;
        if let Some((track, _)) = reliable_track(&fix) {
            self.last_track = track;
        }
        Ok(())
    }

    fn inspect(&self, parameters: &InspectMap) -> Result<Inspection, CoreError> {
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
        DisplayState {
            overlay_geojson: overlay_geojson(
                position.ownship.as_ref(),
                position.last_known,
                self.inspected,
            ),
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

    /// Die zuletzt geplante Route, wenn es eine gibt.
    #[must_use]
    pub fn route(&self) -> Option<&RoutePlan> {
        self.route.as_ref()
    }
}

/// Hinweis zu einem geprüften Paket, das sich nicht öffnen ließ.
fn unusable(package: &InstalledPackage, err: &dyn std::fmt::Display) -> DataNotice {
    DataNotice::Rejected {
        name: package.id.name(),
        reason: err.to_string(),
    }
}
