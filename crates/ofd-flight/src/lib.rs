//! Route, Navlog (Kurs, Zeit, Kraftstoff, Wind), Flugzustand,
//! Track-Aufzeichnung und GPX-Export.
//!
//! Bisher gibt es die Route selbst (Wegpunkte und Legs mit Länge und
//! rechtweisendem Kurs), das Navlog mit Wind und Kraftstoff, die Führung zum
//! nächsten Wegpunkt, die eigene Position mit der Prüfung, ob sie noch
//! gilt, den Flugzustand (Rollen, Abheben, Aufsetzen) und die Zeiten eines
//! Flugs. Die Aufzeichnung des Tracks folgt mit M12.

mod flightlog;
pub mod flightstate;
mod fuel;
mod guidance;
mod navlog;
mod position;
mod route;

pub use flightlog::{FlightLog, FlightTimes};
pub use flightstate::{FlightDetector, FlightEvent, MotionSample};
pub use fuel::{FuelFlow, FuelVolume};
pub use guidance::{Guidance, RouteTracker};
pub use navlog::{Navlog, NavlogError, NavlogLeg, Performance, Wind, WindSolution, solve_wind};
pub use position::{LossReason, PositionError, PositionFix, PositionState, PositionTracker};
pub use route::{Leg, Route, RouteError, Waypoint};
