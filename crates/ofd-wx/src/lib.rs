//! METAR/TAF-Parsing, Flugkategorien (VFR, MVFR, IFR, LIFR), Alter der Meldung, Radar-Metadaten
//! und Höhenwind aus einer Modellvorhersage.
//!
//! Die Crate liest Wettermeldungen und rechnet mit ihnen; sie holt nichts
//! aus dem Netz und kennt keine Uhr. Wer sie benutzt, gibt Text und
//! Zeitpunkte hinein.
//!
//! # Grundsätze
//!
//! - **Nichts wird geraten.** Fehlt die Sicht oder die Höhe einer
//!   Wolkenschicht, gibt es keine Flugkategorie. Unbekannte Gruppen stehen
//!   in der gelesenen Meldung unter `unknown`.
//! - **Kein Absturz bei beliebiger Eingabe.** Die Leser lehnen ab oder
//!   lesen; Länge und Zahl der Meldungen sind begrenzt.
//! - **Die Meldung bleibt im Wortlaut erhalten.** Wer anzeigt, zeigt immer
//!   auch das Original.
//!
//! # Beispiel
//!
//! ```
//! use ofd_wx::{FlightCategory, Metar};
//!
//! # fn main() -> Result<(), ofd_wx::WxError> {
//! let metar = Metar::parse("METAR EDDB 010650Z 17007KT 4600 BR OVC026 01/M00 Q1029")?;
//! assert_eq!(metar.station, "EDDB");
//! assert_eq!(metar.flight_category(), Some(FlightCategory::Ifr));
//! # Ok(())
//! # }
//! ```

mod aloft;
mod bulk;
mod category;
mod conditions;
mod error;
mod header;
mod metar;
pub mod radar;
mod taf;
mod time;
mod wind;

pub use aloft::{
    AloftGap, MAX_ALOFT_BYTES, MAX_ALOFT_COLUMNS, MAX_ALOFT_TIMES, WindAloft, WindColumn,
    WindsAloft,
};
pub use bulk::{Bulk, MAX_REPORTS, Rejected, parse_metars, parse_tafs, split_reports};
pub use category::{FlightCategory, ceiling_category, flight_category, visibility_category};
pub use conditions::{
    Bound, Ceiling, CloudCover, CloudKind, CloudLayer, Conditions, METERS_PER_STATUTE_MILE,
    SkyGroup, SurfaceWind, Visibility, Weather, WindDirection, parse_sky, parse_wind,
    parse_wind_variation,
};
pub use error::WxError;
pub use metar::{METAR_STALE_AFTER, Metar, ReportKind, is_stale};
pub use taf::{ChangeGroup, ChangeKind, Deviation, ForecastAt, Period, Taf};
pub use time::{CivilTime, DayTime, UnixTime};
pub use wind::{RunwayWind, runway_wind};
