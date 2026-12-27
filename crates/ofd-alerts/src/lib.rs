//! Luftraum-Vorausschau (Zeit bis Eintritt), Stufen Hinweis, Vorsicht und
//! Warnung, Entprellung und Quittieren.
//!
//! # Überblick
//!
//! | Aufgabe | Einstieg |
//! | --- | --- |
//! | Welche Lufträume warnen und wie hoch höchstens | [`highest_level`] |
//! | Schwellen und Abstände | [`AlertSettings`] |
//! | Höhe gegen Höhengrenzen, mit allem, was fehlen kann | [`assess_vertical`] |
//! | Linie der Vorausschau | [`lookahead_line`] |
//! | Warnungen über die Zeit: Stufen halten, quittieren, Ton | [`AlertMonitor`] |
//! | Geplante Flughöhe gegen die Lufträume entlang der Route | [`planned_crossing`] |
//! | Gelände in einem Streifen um die Route, Abstand dazu | [`sample_corridor`], [`terrain_clearance`] |
//!
//! # Wie eine Warnung entsteht
//!
//! Einmal je Fix legt die aufrufende Schicht eine gerade Linie von der
//! eigenen Position entlang des Kurses über Grund ([`lookahead_line`]) und
//! fragt die Navigationsdaten, welche Lufträume diese Linie seitlich kreuzt.
//! [`AlertMonitor::update`] rechnet daraus für jeden Luftraum, der warnen
//! darf, die Zeit bis zum Eintritt und vergleicht die Höhe des Flugzeugs mit
//! den Höhengrenzen am Ort des Eintritts.
//!
//! Die Stufe folgt aus der Zeit bis zum Eintritt und den Schwellen in
//! [`AlertSettings`]. Sie ist nach oben begrenzt:
//!
//! - durch die Art des Luftraums ([`highest_level`]), und
//! - auf Vorsicht, solange die Höhe nicht sicher im Luftraum liegt, sondern
//!   nur knapp darüber oder darunter, oder sich nicht vergleichen lässt.
//!
//! Weit über oder unter einem Luftraum gibt es keine Warnung.
//!
//! # Grenzen
//!
//! Die Höhe stammt aus dem Satellitenempfänger. Luftraumgrenzen werden nach
//! dem Höhenmesser geflogen; beide weichen je nach Temperatur und Empfang um
//! einige Dutzend bis wenige Hundert Fuß voneinander ab. Der senkrechte
//! Abstand in [`AlertSettings`] fängt das ab, ersetzt aber nicht den Blick
//! auf den Höhenmesser. Betriebszeiten von Lufträumen kennt das Datenmodell
//! noch nicht: Ein Luftraum gilt innerhalb seiner Befristung als aktiv.

mod category;
mod monitor;
mod planning;
mod settings;
mod terrain;
mod vertical;

pub use category::{AlertLevel, highest_level};
pub use monitor::{
    Alert, AlertMonitor, HOLD, MIN_SPEED_KT, Monitoring, Observation, REARM, SOUND_REPEAT, STALE,
    START_HOLD, SURE_SPEED_KT, Standby, lookahead_line,
};
pub use planning::{
    AltitudePlan, PlannedCrossing, PlannedFit, SHALLOWEST_GRADIENT_FT_PER_NM, planned_crossing,
};
pub use settings::{AlertSettings, SettingsError};
pub use terrain::{
    ALLOWANCE_PER_RELIEF, CORRIDOR_HALF_WIDTH_M, CORRIDOR_STEP_M, CorridorSample, MAX_ALLOWANCE_M,
    MIN_TERRAIN_CLEARANCE_FT, RELIEF_WINDOW_M, TerrainClearance, allowance_for_relief,
    sample_corridor, terrain_clearance, terrain_range,
};
pub use vertical::{
    Ground, MIN_VERTICAL_SPEED_FPM, QNH_HIGH_HPA, QNH_LOW_HPA, TREND, Uncertain,
    VerticalAssessment, VerticalFit, VerticalRelation, assess_vertical,
};
