//! Namen der Luftfahrtlayer in den Vektorkacheln.
//!
//! Die Pipeline schreibt die Layer unter diesen Namen, der Kartenstil der App
//! liest sie unter denselben. Stehen sie an einer Stelle, kann keiner der
//! beiden einen Layer umbenennen, ohne dass der andere es merkt.

/// Lufträume als Flächen.
pub const AIRSPACES: &str = "airspaces";
/// Flugplätze als Punkte.
pub const AIRPORTS: &str = "airports";
/// Funknavigationsanlagen als Punkte.
pub const NAVAIDS: &str = "navaids";
/// Hindernisse als Punkte.
pub const OBSTACLES: &str = "obstacles";
/// Meldepunkte als Punkte.
pub const REPORTING_POINTS: &str = "reporting_points";

/// Alle Layer in der Reihenfolge, in der die Pipeline sie schreibt.
pub const ALL: [&str; 5] = [AIRSPACES, AIRPORTS, NAVAIDS, OBSTACLES, REPORTING_POINTS];
