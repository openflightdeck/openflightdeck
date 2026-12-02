//! Route, Navlog (Kurs, Zeit, Kraftstoff, Wind), Flugzustand,
//! Track-Aufzeichnung und GPX-Export.
//!
//! Bisher gibt es die Route selbst (Wegpunkte und Legs mit Länge und
//! rechtweisendem Kurs), das Navlog mit Wind, Steig- und Sinkflug und
//! Kraftstoff, das Flugzeugprofil mit Beladeblatt, Masse und Schwerpunkt,
//! eigene Checklisten, das Urteil zum Kraftstoff, die Führung zum nächsten
//! Wegpunkt, die eigene Position mit der Prüfung, ob sie noch gilt, den
//! Flugzustand (Rollen, Abheben, Aufsetzen) und die Zeiten eines Flugs. Die
//! Aufzeichnung des Tracks folgt mit M12.

mod aircraft;
mod checklist;
mod flightlog;
mod flightplan;
pub mod flightstate;
mod fuel;
mod fuelplan;
mod guidance;
mod massbalance;
mod navlog;
mod position;
mod route;
mod stages;

pub use aircraft::{
    AircraftError, AircraftKind, AircraftProfile, CRUISE_SPEED_KT, DEFAULT_RESERVE, FUEL_FLOW_LPH,
    MAX_NAME_CHARS, MAX_REGISTRATION_CHARS, MAX_RESERVE, MAX_TAXI_FUEL_L, MAX_USABLE_FUEL_L,
    STALL_SPEED_KT, SpeedUnit, VERTICAL_RATE_FT_PER_MIN, VerticalPerformance,
};
pub use checklist::{
    Checklist, ChecklistError, ChecklistItem, ChecklistKind, MAX_CHECKLIST_ITEMS,
    MAX_CHECKLIST_NAME_CHARS, MAX_CHECKLISTS, MAX_ITEM_CHARS, MAX_RESPONSE_CHARS,
};
pub use flightlog::{FlightLog, FlightTimes};
pub use flightplan::{
    EmergencyRadio, FlightPlanDraft, FlightPlanInput, FplAerodrome, FplAircraft, FplAircraftError,
    FplGap, FplItem, FplPoint, LifeJackets, MAX_ALTERNATES, MAX_CALLSIGN_CHARS, MAX_FPL_TEXT_CHARS,
    MAX_PERSONS, MAX_ROUTE_POINTS, OffBlockTime, SurvivalEquipment, WakeCategory, coordinates,
    flight_plan, plain_text,
};
pub use flightstate::{FlightDetector, FlightEvent, FlightThresholds, MotionSample};
pub use fuel::{FuelFlow, FuelVolume};
pub use fuelplan::{FuelAtWaypoint, FuelError, FuelPlan, FuelVerdict, fuel_plan};
pub use guidance::{Guidance, RouteTracker};
pub use massbalance::{
    ArmUnit, CgDeviation, EnvelopePoint, FuelLoad, LoadIssue, LoadLine, LoadMoment, LoadPoint,
    LoadSheet, LoadSheetError, LoadStation, Loading, MAX_ENVELOPE_POINTS,
    MAX_MASS_KG as MAX_LOAD_KG, MAX_STATIONS, MassBalance, MassUnit, StationLoad, mass_balance,
};
pub use navlog::{
    Navlog, NavlogError, NavlogLeg, Performance, PhasePerformance, PhaseTotals, VerticalMark,
    VerticalPlan, VerticalProfile, Wind, WindSolution, solve_wind,
};
pub use position::{LossReason, PositionError, PositionFix, PositionState, PositionTracker};
pub use route::{Leg, Route, RouteError, Waypoint};
pub use stages::{Stage, StagedFuel, StagedNavlog, Stopover, staged_fuel_plan};
