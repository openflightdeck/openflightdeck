//! Geodäsie und Luftraumgeometrie: Großkreis, Peilung, Luftraum-Polygone,
//! Schnitt Route–Luftraum, Profil entlang des Tracks, Missweisung.
//!
//! # Überblick
//!
//! | Aufgabe | Einstieg |
//! | --- | --- |
//! | Distanz und Peilung zwischen zwei Punkten | [`inverse`], [`distance`], [`bearing`] |
//! | Punkt aus Kurs und Strecke | [`direct`] |
//! | Missweisung | [`MagneticModel::wmm2025`] |
//! | Seitliche Grenze mit Kreisbögen | [`Ring`], [`BoundaryElement`] |
//! | Höhengrenzen GND, AGL, AMSL, FL, UNL | [`VerticalBounds`] |
//! | Punkt in Luftraum | [`AirspaceVolume::contains`] |
//! | Schnitt Route–Luftraum | [`Ring::traversals`] |
//! | Vertikalprofil | [`vertical_profile`] |
//! | Sonnenuntergang und Dämmerung | [`sun_day`], [`daylight`] |
//!
//! # Genauigkeit
//!
//! Distanzen und Kurse kommen aus der Geodätenrechnung auf dem
//! WGS84-Ellipsoid. Lagebeziehungen (innen oder außen, Schnittpunkte) werden
//! auf einer Kugel gerechnet, nachdem alle Linien in Stücke von höchstens
//! [`MAX_SEGMENT_M`] Metern zerlegt sind; der Fehler daraus liegt im Bereich
//! von Zentimetern. Kreisbögen werden durch Sehnen ersetzt, die höchstens
//! [`ARC_TOLERANCE_M`] Meter vom Bogen abweichen.
//!
//! Alle Flächen dieser Crate sind Geometrie, keine Luftfahrtdaten. Ob eine
//! Grenze stimmt, entscheidet die Quelle und die Prüfung gegen die ICAO-Karte.

mod airspace;
mod error;
mod geodesic;
mod magvar;
mod position;
mod profile;
mod ring;
mod route;
mod sun;
mod vector;
mod vertical;

pub use airspace::AirspaceVolume;
pub use error::GeoError;
pub use geodesic::{GeodesicLine, bearing, direct, distance, inverse};
pub use magvar::{DecimalYear, MagneticField, MagneticModel};
pub use position::LatLon;
pub use profile::{ProfileSample, ProfileSection, TerrainModel, VerticalProfile, vertical_profile};
pub use ring::{
    ARC_RADIUS_TOLERANCE_M, ARC_TOLERANCE_M, ArcDirection, BoundaryElement, MAX_SEGMENT_M, Ring,
};
pub use route::{Traversal, TraversalPoint};
pub use sun::{
    CIVIL_TWILIGHT_ALTITUDE_DEG, Daylight, SUNRISE_ALTITUDE_DEG, SunDay, daylight,
    solar_elevation_deg, sun_day,
};
pub use vertical::{ResolvedBounds, VerticalBounds, VerticalDatum, VerticalLimit};
