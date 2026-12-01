//! GDL90- und FLARM-NMEA-Parser, Verkehrsziele mit relativer Höhe und der
//! Zustand des Empfängers.
//!
//! Die Crate liest, was ein Verkehrsempfänger (Stratux, SkyEcho, FLARM)
//! sendet, und führt daraus ein Verkehrsbild. Sie öffnet keine Verbindung
//! und kennt keine Uhr: Wer sie benutzt, gibt Bytes und Zeitpunkte hinein.
//!
//! # Grundsätze
//!
//! - **Verkehr ist nie vollständig.** Gezeigt wird, was der Empfänger
//!   hört. Flugzeuge ohne Transponder, ohne ADS-B und ohne FLARM fehlen.
//!   Das Verkehrsbild ersetzt nicht den Blick nach draußen.
//! - **Die relative Höhe hat einen ehrlichen Bezug.** Genau ist sie nur
//!   aus zwei Druckhöhen oder vom FLARM selbst; alles andere ist als
//!   Schätzung gekennzeichnet oder fehlt.
//! - **Nichts wird gespeichert.** Das Verkehrsbild lebt im Arbeitsspeicher;
//!   Ziele mit `NoTrack` tragen dazu ein Kennzeichen und keine Kennung.
//! - **Kein Absturz bei beliebiger Eingabe.** Rahmen und Sätze werden
//!   gelesen oder abgelehnt; Längen und die Zahl der Ziele sind begrenzt.
//!
//! # Beispiel
//!
//! ```
//! use std::time::Duration;
//! use ofd_traffic::{Reference, Traffic, nmea::with_checksum};
//!
//! let mut traffic = Traffic::new();
//! let now = Duration::from_secs(1);
//! traffic
//!     .ingest_nmea(&with_checksum("PFLAA,0,-500,800,-120,2,DD8F12,90,,30,0.0,1"), now)
//!     .unwrap();
//! let targets = traffic.targets(&Reference::default(), now);
//! assert_eq!(targets[0].relative_vertical.unwrap().to_string(), "−400 ft");
//! ```

pub mod capture;
mod error;
pub mod gdl90;
pub mod nmea;
mod relative;
mod targets;

pub use error::{Gdl90Error, NmeaError};
pub use relative::RelativeVertical;
pub use targets::{
    MAX_TARGETS, OWN_POSITION_LIFETIME, RECEIVER_TIMEOUT, ReceiverFix, ReceiverStatus, Reference,
    TARGET_LIFETIME, Target, TargetSource, Traffic, VerticalTrend,
};
