//! Route, Navlog (Kurs, Zeit, Kraftstoff, Wind), Flugzustand,
//! Track-Aufzeichnung und GPX-Export.
//!
//! Bisher gibt es die Route selbst (Wegpunkte und Legs mit Länge und
//! rechtweisendem Kurs), das Navlog mit Wind und Kraftstoff, das
//! Flugzeugprofil in seiner ersten Stufe, das Urteil zum Kraftstoff, die
//! Führung zum nächsten Wegpunkt, die eigene Position mit der Prüfung, ob
//! sie noch gilt, den Flugzustand (Rollen, Abheben, Aufsetzen) und die
//! Zeiten eines Flugs. Die Aufzeichnung des Tracks folgt mit M12.

mod aircraft;
mod flightlog;
pub mod flightstate;
mod fuel;
mod fuelplan;
mod guidance;
mod navlog;
mod position;
mod route;

pub use aircraft::{
    AircraftError, AircraftKind, AircraftProfile, CRUISE_SPEED_KT, DEFAULT_RESERVE, FUEL_FLOW_LPH,
    MAX_NAME_CHARS, MAX_REGISTRATION_CHARS, MAX_RESERVE, MAX_USABLE_FUEL_L, SpeedUnit,
};
pub use flightlog::{FlightLog, FlightTimes};
pub use flightstate::{FlightDetector, FlightEvent, MotionSample};
pub use fuel::{FuelFlow, FuelVolume};
pub use fuelplan::{FuelAtWaypoint, FuelError, FuelPlan, FuelVerdict, fuel_plan};
pub use guidance::{Guidance, RouteTracker};
pub use navlog::{Navlog, NavlogError, NavlogLeg, Performance, Wind, WindSolution, solve_wind};
pub use position::{LossReason, PositionError, PositionFix, PositionState, PositionTracker};
pub use route::{Leg, Route, RouteError, Waypoint};
