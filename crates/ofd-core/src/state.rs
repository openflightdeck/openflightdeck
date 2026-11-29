//! Zustand des Kerns: die geladenen Daten und die aktuelle Route.

use std::path::Path;

use ofd_navdata::{CalendarDate, Manifest, NavStore, PackageSource, open_package};

use crate::command::{Command, CoreError, Outcome};
use crate::packages::trusted_package_keys;
use crate::plan::{RoutePlan, plan_route};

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

/// Der Kern mit geladenen Navigationsdaten.
#[derive(Debug)]
pub struct Core {
    nav: NavStore,
    data: DataStatus,
    route: Option<RoutePlan>,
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
        Ok(Self::with_store(nav, manifest.into()))
    }

    /// Kern über einer schon geöffneten Datenbank, für Tests und Werkzeuge.
    /// `data` sagt, woher die Daten stammen.
    #[must_use]
    pub fn with_store(nav: NavStore, data: DataStatus) -> Self {
        Self {
            nav,
            data,
            route: None,
        }
    }

    /// Führt einen Command aus.
    pub fn execute(&mut self, command: Command) -> Result<Outcome, CoreError> {
        match command {
            Command::DescribeData => Ok(Outcome::Data(self.data.clone())),
            Command::PlanRoute(parameters) => {
                let plan = plan_route(&self.nav, &self.data, &parameters)?;
                self.route = Some(plan.clone());
                Ok(Outcome::RoutePlanned(Box::new(plan)))
            }
        }
    }

    /// Die geladenen Daten.
    #[must_use]
    pub fn data(&self) -> &DataStatus {
        &self.data
    }

    /// Die zuletzt geplante Route, wenn es eine gibt.
    #[must_use]
    pub fn route(&self) -> Option<&RoutePlan> {
        self.route.as_ref()
    }
}
