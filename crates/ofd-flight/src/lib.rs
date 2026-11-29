//! Route, Navlog (Kurs, Zeit, Kraftstoff, Wind), Flugzustand,
//! Track-Aufzeichnung und GPX-Export.
//!
//! Bisher gibt es die Route selbst (Wegpunkte und Legs mit Länge und
//! rechtweisendem Kurs) und die eigene Position mit der Prüfung, ob sie noch
//! gilt. Navlog und Aufzeichnung folgen mit M6.

mod position;
mod route;

pub use position::{LossReason, PositionError, PositionFix, PositionState, PositionTracker};
pub use route::{Leg, Route, RouteError, Waypoint};
