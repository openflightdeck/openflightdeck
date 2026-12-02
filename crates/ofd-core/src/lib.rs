//! App-Zustand, Commands und Ereignisse an die Oberfläche.
//!
//! Jede Nutzeraktion ist ein Command mit ID, Parametern und Test. SwiftUI,
//! CLI und ein späterer MCP-Kanal rufen dieselben Commands auf.
//!
//! [`Core`] hält die geladenen Daten und die aktuelle Route. Er öffnet ein
//! Datenpaket nur, wenn dessen Signatur zu einem Schlüssel der App passt, und
//! jedes Ergebnis nennt mit [`DataStatus`], aus welchen Daten es stammt.

pub mod alerting;
pub mod briefing;
pub mod checklists;
pub mod command;
pub mod daylight;
pub mod flights;
pub mod focus;
pub mod frequencies;
pub mod install;
pub mod labels;
pub mod library;
pub mod loading;
pub mod mapstyle;
pub mod moving_map;
pub mod next_zone;
pub mod notams;
pub mod packages;
pub mod phase;
pub mod plan;
pub mod points;
pub mod profile;
pub mod sim;
pub mod state;
pub mod time;
pub mod traffic;
pub mod weather;

pub use alerting::{AlertDisplay, AlertMonitoring, Contact};
pub use briefing::{Briefing, BriefingRow, BriefingState, BriefingTarget, BriefingTopic};
pub use checklists::{ChecklistBoard, ChecklistProgress};
pub use command::{Command, CoreError, Outcome, PlanRoute, RouteEdit, WaypointRef};
pub use daylight::FlightDaylight;
pub use flights::{
    AircraftId, ChecklistId, ChecklistTicks, FlightEntry, FlightExtras, FlightId, FlightList,
    FlightSetup, FlightStatus, FlownSummary, Hangar, LegacyPlanning, StoredAircraft,
    StoredChecklist,
};
pub use focus::{FocusTarget, Highlight, MapFocus};
pub use frequencies::{FrequencyEntry, FrequencyRole};
pub use library::{InstalledPackage, Library, PackageId, PackageKind};
pub use loading::{LoadTotal, LoadingGap, LoadingReport, LoadingState};
pub use moving_map::{DisplayState, FuelInFlight, InspectMap, Inspection, Orientation, Theme};
pub use next_zone::NextZone;
pub use notams::{
    FlightNotams, NO_NOTAM_BRIEFING, NOTAM_CAVEAT, NOTAM_FILE, NOTAM_MINOR_LABEL, NotamBook,
    NotamGroup, NotamOrigin, NotamRelevance, NotamStatus, NotamView,
};
pub use phase::{FlightReport, Phase, PhaseChange, PhaseContent, PhaseStatus};
pub use plan::{
    FuelGap, FuelState, NavlogState, PlannedWaypoint, Planning, RouteHit, RoutePlan, RouteStatus,
    RouteTerrain, WaypointKind, calculation_basis, climb_assumption, vertical_lines,
};
pub use points::{NamedPoint, NearbyAirport, PointIndex, PointKey, PointKind, SearchHit};
pub use profile::{
    Profile, ProfileAirspace, ProfileBox, ProfileColumn, ProfileKind, ProfileRequest,
    ProfileWaypoint, TerrainSource,
};
pub use state::{Core, DataStatus, NAVDATA_FILE};
pub use time::Clock;
pub use traffic::{TrafficPicture, TrafficStatus, height_label};
pub use weather::{
    AirportWeather, DeviationView, FetchStatus, ForecastMoment, ForecastView, MetarView, QnhSource,
    ReadLine, ReportOrigin, RunwayWindLine, TafView, WeatherKind, WeatherLoad, WeatherPlan,
    WeatherRequest, WeatherStatus, age_text, category_label, conditions_lines, deviation_label,
    metar_lines, runway_wind_text,
};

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
