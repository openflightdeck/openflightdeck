//! Route, Navlog (Kurs, Zeit, Kraftstoff, Wind), Flugzustand,
//! Track-Aufzeichnung und GPX-Export.
//!
//! Bisher gibt es die Route selbst: Wegpunkte und Legs mit Länge und
//! rechtweisendem Kurs. Navlog, Flugzustand und Aufzeichnung folgen mit M6.

mod route;

pub use route::{Leg, Route, RouteError, Waypoint};
