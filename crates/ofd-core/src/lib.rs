//! App-Zustand, Commands und Ereignisse an die Oberfläche.
//!
//! Jede Nutzeraktion ist ein Command mit ID, Parametern und Test. SwiftUI,
//! CLI und ein späterer MCP-Kanal rufen dieselben Commands auf.
//!
//! [`Core`] hält die geladenen Daten und die aktuelle Route. Er öffnet ein
//! Datenpaket nur, wenn dessen Signatur zu einem Schlüssel der App passt, und
//! jedes Ergebnis nennt mit [`DataStatus`], aus welchen Daten es stammt.

pub mod alerting;
pub mod command;
pub mod install;
pub mod labels;
pub mod library;
pub mod mapstyle;
pub mod moving_map;
pub mod next_zone;
pub mod packages;
pub mod phase;
pub mod plan;
pub mod points;
pub mod profile;
pub mod sim;
pub mod state;
pub mod time;

pub use alerting::{AlertDisplay, AlertMonitoring, Contact};
pub use command::{Command, CoreError, Outcome, PlanRoute, RouteEdit, WaypointRef};
pub use library::{InstalledPackage, Library, PackageId, PackageKind};
pub use moving_map::{DisplayState, InspectMap, Inspection, Orientation, Theme};
pub use next_zone::NextZone;
pub use phase::{FlightReport, Phase, PhaseChange, PhaseContent, PhaseStatus};
pub use plan::{
    NavlogState, PlannedWaypoint, Planning, RouteHit, RoutePlan, RouteStatus, RouteTerrain,
    WaypointKind,
};
pub use points::{NamedPoint, NearbyAirport, PointIndex, PointKey, PointKind, SearchHit};
pub use profile::{
    Profile, ProfileAirspace, ProfileBox, ProfileColumn, ProfileKind, ProfileRequest,
    ProfileWaypoint, TerrainSource,
};
pub use state::{Core, DataStatus, NAVDATA_FILE};
pub use time::Clock;

/// Version des Kerns, wie sie in der App und im CLI angezeigt wird.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_is_set() {
        assert!(!VERSION.is_empty());
    }
}
