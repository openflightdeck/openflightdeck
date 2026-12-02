//! NOTAMs lesen: der Wortlaut nach ICAO, der Q-Code in Klartext, der
//! Zeitplan und die Geometrie aus dem Text.
//!
//! Die Crate liest und rechnet; sie holt nichts aus dem Netz und kennt
//! keine Uhr. Wer sie benutzt, gibt Text und Zeitpunkte hinein.
//!
//! # Grundsätze
//!
//! - **Der Wortlaut ist die Wahrheit.** Jedes gelesene NOTAM behält seinen
//!   Wortlaut; wer anzeigt, zeigt ihn immer mit an. Klartext und Geometrie
//!   sind Lesehilfen.
//! - **Nichts wird geraten.** Ein Zeitplan in ungewohnter Form gilt als
//!   ungelesen, und das NOTAM zählt dann für seine ganze Gültigkeit. Eine
//!   Höhe ohne Bezug bleibt Wortlaut. Ein geschätztes Ende ist kein Ende.
//! - **Im Zweifel wirkt ein NOTAM.** Wo der Leser nicht sicher ist, ob ein
//!   NOTAM gilt, betrifft oder wirkt, zählt es mit.
//! - **Kein Absturz bei beliebiger Eingabe.** Die Leser lehnen ab oder
//!   lesen; Länge und Zahl der Einträge sind begrenzt.
//!
//! # Beispiel
//!
//! ```
//! use ofd_notam::{Notam, area_designators};
//!
//! # fn main() -> Result<(), ofd_notam::NotamError> {
//! let notam = Notam::parse(
//!     "D4126/26 NOTAMN\n\
//!      Q) EDMM/QRRCA/IV/BO /W /000/045/5050N01051E002\n\
//!      A) EDMM B) 2612140700 C) 2612181500\n\
//!      D) DAILY 0700-1500\n\
//!      E) RESTRICTED AREA EDR95B (OHRDRUF B) ADDN ACTIVE.\n\
//!      F) GND G) 4500FT AMSL",
//! )?;
//! assert_eq!(notam.id.to_string(), "D4126/26");
//! assert_eq!(notam.q.code.plain(), "Beschränkungsgebiet: aktiviert");
//! assert_eq!(area_designators(&notam.text), ["ED-R95B"]);
//! # Ok(())
//! # }
//! ```

mod error;
mod file;
mod geometry;
mod model;
mod nms;
mod parse;
mod qcode;
mod schedule;

pub use error::NotamError;
pub use file::{
    MAX_FILE_BYTES, MAX_NOTAMS, NOTAM_FILE_FORMAT, NotamFile, NotamRecord, NotamSet, RejectedNotam,
    SourcedNotam, read_records,
};
pub use geometry::{
    MAX_COORDINATES, MAX_TEXT_RADIUS_NM, Shape, TextCoordinate, area_designators, coordinates,
    q_coordinate, shape_from_text,
};
pub use model::{
    Activity, Limit, Notam, NotamId, NotamKind, Q_RADIUS_WHOLE_AREA, QLine, Scope, Traffic,
    Validity, ValidityEnd,
};
pub use nms::{NmsResponse, read_nms};
pub use parse::{MAX_LOCATIONS, MAX_NOTAM_LENGTH, parse_limit, replaced_by};
pub use qcode::{Category, QCode};
pub use schedule::{MAX_SCHEDULE_DAYS, Schedule};
