//! Der Command `route.plan`: Wegpunkte auflösen, Route bauen, Lufträume
//! entlang der Route bestimmen.

use ofd_flight::{Route, Waypoint};
use ofd_navdata::{Airport, AirspaceCrossing, NavStore};

use crate::command::{CoreError, PlanRoute, WaypointRef};
use crate::state::DataStatus;

/// Ergebnis von `route.plan`.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutePlan {
    /// Die Route mit Legs.
    pub route: Route,
    /// Zu jedem Wegpunkt der Route der Flugplatz, wenn er über eine
    /// ICAO-Kennung angegeben wurde.
    pub airports: Vec<Option<Airport>>,
    /// Alle Lufträume, deren seitliche Grenze die Route kreuzt oder enthält,
    /// ohne Rücksicht auf die Flughöhe, geordnet nach dem ersten Eintritt.
    /// Jeder trägt seine Herkunft.
    pub airspaces: Vec<AirspaceCrossing>,
    /// Aus welchen Daten das Ergebnis stammt.
    pub data: DataStatus,
}

pub(crate) fn plan_route(
    nav: &NavStore,
    data: &DataStatus,
    parameters: &PlanRoute,
) -> Result<RoutePlan, CoreError> {
    let mut waypoints = Vec::with_capacity(parameters.waypoints.len());
    let mut airports = Vec::with_capacity(parameters.waypoints.len());
    for reference in &parameters.waypoints {
        match reference {
            WaypointRef::Airport(code) => {
                let mut found = nav.airports_by_icao(code)?;
                let airport = match (found.pop(), found.len()) {
                    (Some(airport), 0) => airport,
                    (None, _) => return Err(CoreError::UnknownAirport { code: code.clone() }),
                    (Some(_), others) => {
                        return Err(CoreError::AmbiguousAirport {
                            code: code.clone(),
                            count: others + 1,
                        });
                    }
                };
                waypoints.push(Waypoint {
                    name: code.clone(),
                    position: airport.position,
                });
                airports.push(Some(airport));
            }
            WaypointRef::Position(position) => {
                waypoints.push(Waypoint {
                    name: position.to_string(),
                    position: *position,
                });
                airports.push(None);
            }
        }
    }
    let route = Route::new(waypoints)?;
    let airspaces = nav.airspaces_along(&route.positions())?;
    Ok(RoutePlan {
        route,
        airports,
        airspaces,
        data: data.clone(),
    })
}
