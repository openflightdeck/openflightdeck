//! App-Zustand, Commands und Ereignisse an die Oberfläche.
//!
//! Jede Nutzeraktion ist ein Command mit ID, Parametern und Test. SwiftUI,
//! CLI und ein späterer MCP-Kanal rufen dieselben Commands auf.
//!
//! [`Core`] hält die geladenen Daten und die aktuelle Route. Er öffnet ein
//! Datenpaket nur, wenn dessen Signatur zu einem Schlüssel der App passt, und
//! jedes Ergebnis nennt mit [`DataStatus`], aus welchen Daten es stammt.

pub mod airfield;
pub mod alerting;
pub mod arrival;
pub mod briefing;
pub mod checklists;
pub mod command;
pub mod daylight;
pub mod flight_data;
pub mod flightplan;
pub mod flights;
pub mod focus;
pub mod frequencies;
pub mod install;
pub mod labels;
pub mod layers;
pub mod library;
pub mod loading;
pub mod logbook;
pub mod mapstyle;
pub mod menu;
pub mod messages;
pub mod moving_map;
pub mod next_zone;
pub mod notam_feed;
pub mod notams;
pub mod packages;
pub mod pages;
pub mod phase;
pub mod plan;
pub mod plan_page;
pub mod points;
pub mod profile;
pub mod route_changes;
pub mod sheets;
pub mod sim;
pub mod sources;
pub mod state;
pub mod time;
pub mod traffic;
pub mod updates;
pub mod weather;
pub mod winds;
pub mod wording;

pub use airfield::{AirfieldSketch, IntoWind, SketchPoint, SketchWind, Strip, StripEnd};
pub use alerting::{AlertDisplay, AlertMonitoring, Contact};
pub use arrival::{ARRIVAL_REACH_NM, ARRIVAL_REACH_TIME, ArrivalOffer};
pub use briefing::{Briefing, BriefingRow, BriefingState, BriefingTarget, BriefingTopic};
pub use checklists::{ChecklistBoard, ChecklistProgress};
pub use command::{Command, CoreError, Outcome, PlanRoute, RouteEdit, WaypointRef};
pub use daylight::FlightDaylight;
pub use flight_data::{DataCell, FlightDataField, QnhLine};
pub use flights::{
    AircraftId, ChecklistId, ChecklistTicks, FlightEntry, FlightExtras, FlightId, FlightList,
    FlightSetup, FlightStatus, FlownSummary, FullTank, FullTankOffer, Hangar, LegacyPlanning,
    StoredAircraft, StoredChecklist,
};
pub use focus::{FocusTarget, Highlight, MapFocus};
pub use frequencies::{FrequencyEntry, FrequencyRole};
pub use layers::{
    Layer, LayerAvailability, LayerChoice, LayerDisplay, LayerGroup, LayerTile, ThemeChoice,
};
pub use library::{InstalledPackage, Library, PackageId, PackageKind};
pub use loading::{LoadTotal, LoadingGap, LoadingReport, LoadingState};
pub use menu::{Menu, MenuEntry, MenuItem, MenuPhase};
pub use messages::{
    MIN_MESSAGE_CAPACITY, Message, MessageAction, MessageButton, MessageFit, MessageKind,
    MessageTone, fields_over_sheet, fit, fit_over_sheet, rest_title,
};
pub use moving_map::{DisplayState, FuelInFlight, InspectMap, Inspection, Orientation, Theme};
pub use next_zone::NextZone;
pub use notams::{
    FlightNotams, NO_NOTAM_BRIEFING, NOTAM_CAVEAT, NOTAM_FILE, NOTAM_MINOR_LABEL, NotamBook,
    NotamGroup, NotamOrigin, NotamRelevance, NotamStatus, NotamView,
};
pub use pages::{
    DebriefLine, DebriefPage, DebriefPoint, DebriefPrimary, DebriefTarget, DeleteQuestion,
    ListKind, Page, PageFrame, PageKind, PageStack, RowAction, RowOffer, SettingsSection,
};
pub use phase::{FlightReport, Phase, PhaseChange, PhaseContent, PhaseStatus};
pub use plan::{
    FuelGap, FuelState, MAX_GROUND_TIME, NavlogState, PlannedStage, PlannedStop, PlannedWaypoint,
    Planning, RouteHit, RoutePlan, RouteStatus, RouteTerrain, WaypointKind, WindBasis,
    calculation_basis, climb_assumption, plan_vertical_lines, vertical_lines,
};
pub use plan_page::{
    OpenPoint, PlanPage, PlanPlace, PlanPrimary, PlanReturn, PlanStep, PlanView, PointLevel,
    ResultCell, ResultTone, StepState, StepStatus,
};
pub use points::{NamedPoint, NearbyAirport, PointIndex, PointKey, PointKind, SearchHit};
pub use profile::{
    Profile, ProfileAirspace, ProfileBox, ProfileColumn, ProfileKind, ProfileRequest,
    ProfileWaypoint, TerrainSource,
};
pub use route_changes::{RouteChanges, WaypointOffer};
pub use sheets::{
    Sheet, SheetFrame, SheetHeight, SheetKind, SheetRoom, SheetSpace, SheetStack, room_over_sheet,
};
pub use sim::SimulationDisplay;
pub use sources::SourceLine;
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

pub use flightplan::{
    AIS_PORTAL_URL, AircraftEntry, FiledPlan, FilingMark, FilingState, FlightPlanView, FplDetails,
    FplField, FplGapNote, FplTarget, PilotInfo, PlanEntry, StageFlightPlan,
};
pub use logbook::{LogEdit, LogEntry, LogEntryId, LogTotals, LogbookView, log_time};
pub use winds::{
    WINDS_ATTRIBUTION, WINDS_MODEL_NAME, WINDS_SOURCE, WINDS_STALE_AFTER, WindsBook, WindsGap,
    WindsLoad, WindsNeed, WindsOrigin, WindsPlan, WindsRequest, WindsStatus,
};

#[cfg(test)]
mod tests {
    use super::VERSION;

    #[test]
    fn version_is_set() {
        assert!(!VERSION.is_empty());
    }
}
