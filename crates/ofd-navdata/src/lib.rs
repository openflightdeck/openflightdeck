//! Import von openAIP und open flightmaps in ein gemeinsames Modell,
//! SQLite-Schema mit R*Tree und räumliche Abfragen („Was ist hier“,
//! Flugplätze im Umkreis, Lufträume entlang der Route).
//!
//! # Grundsätze
//!
//! - **Jeder Datensatz trägt seine Herkunft.** [`Origin`] nennt Quelle,
//!   Kennung in der Quelle und Datenstand. Ohne Herkunft gibt es keinen
//!   Datensatz im Modell.
//! - **Nichts verschwindet stillschweigend.** Was der Import nicht sicher
//!   abbilden kann, landet als [`Issue`] im Bericht. Unbekannte Arten und
//!   Klassen bleiben als „unbekannt“ erhalten, damit ein Luftraum eher zu
//!   viel als zu wenig angezeigt wird.
//! - **Prüfungen stoppen die Veröffentlichung.** Ein [`Issue`] mit
//!   [`Severity::Blocking`] heißt: Dieses Paket geht nicht raus.
//! - **Quellen werden verglichen, nicht gemischt.** [`find_conflicts`]
//!   schreibt Widersprüche ins Protokoll; welche Quelle gilt, entscheidet ein
//!   Mensch.
//! - **Die App nimmt nur signierte Pakete.** [`open_package`] prüft Signatur
//!   und Prüfsummen, bevor eine Datei benutzt wird.
//!
//! Dieses Modell ist Geometrie und Beschriftung. Ob ein Luftraum stimmt,
//! entscheidet die Quelle und die Prüfung gegen die ICAO-Karte.

mod checks;
mod conflicts;
mod error;
mod issue;
pub mod map_layers;
mod model;
pub mod ofmx;
pub mod openaip;
mod package;
mod parts;
mod store;
mod terrain;

pub use checks::{CheckLimits, check};
pub use conflicts::{Conflict, ConflictField, ConflictTolerances, find_conflicts};
pub use error::NavdataError;
pub use issue::{Import, Issue, IssueKind, Severity, is_publishable};
pub use model::{
    Activation, Airport, AirportKind, Airspace, AirspaceClass, AirspaceKind, AirspaceShape,
    CalendarDate, Frequency, FrequencyKind, NavData, Navaid, NavaidKind, Obstacle, ObstacleKind,
    Origin, RadioFrequency, ReportingPoint, Runway, RunwayStatus, Source, Surface, UtcTime,
};
pub use package::{
    FileCheck, MANIFEST_FILE, Manifest, PACKAGE_FORMAT, PackageError, PackageFile, PackageSource,
    SIGNATURE_FILE, open_package, open_package_with, public_key, read_signed_manifest,
    sign_package,
};
pub use parts::{
    DEFAULT_PART_BYTES, PART_LIST_FORMAT, PART_LIST_SUFFIX, Part, PartList, join_parts,
    join_parts_removing, read_part_list, split_file,
};
pub use store::{AirspaceCrossing, NavStore, OLDEST_READABLE_SCHEMA, SCHEMA_VERSION};
pub use terrain::{TerrainBuilder, TerrainStore, TerrainTile};
