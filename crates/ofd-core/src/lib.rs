//! App-Zustand, Commands und Ereignisse an die Oberfläche.
//!
//! Jede Nutzeraktion ist ein Command mit ID, Parametern und Test. SwiftUI,
//! CLI und ein späterer MCP-Kanal rufen dieselben Commands auf.
//!
//! [`Core`] hält die geladenen Daten und die aktuelle Route. Er öffnet ein
//! Datenpaket nur, wenn dessen Signatur zu einem Schlüssel der App passt, und
//! jedes Ergebnis nennt mit [`DataStatus`], aus welchen Daten es stammt.

pub mod command;
pub mod labels;
pub mod packages;
pub mod plan;
pub mod spike;
pub mod state;

pub use command::{Command, CoreError, Outcome, PlanRoute, WaypointRef};
pub use plan::RoutePlan;
pub use state::{Core, DataStatus, NAVDATA_FILE};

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
