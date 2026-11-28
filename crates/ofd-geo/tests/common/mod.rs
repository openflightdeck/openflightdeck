//! Gemeinsame Helfer für die Tests von `ofd-geo`.
// Nicht jede Testdatei nutzt jeden Helfer; `unwrap` ist in Tests erlaubt.
#![allow(dead_code, clippy::unwrap_used)]

use ofd_geo::LatLon;
use serde_json::Value;

/// Liest eine Fixture-Datei aus `fixtures/geo/` im Wurzelverzeichnis.
#[macro_export]
macro_rules! fixture {
    ($name:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/geo/",
            $name
        ))
    };
}

pub fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

pub fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

/// Liest `[Breite, Länge]`.
pub fn latlon(value: &Value) -> LatLon {
    LatLon::new(number(&value[0]), number(&value[1])).unwrap()
}

pub fn ll(lat: f64, lon: f64) -> LatLon {
    LatLon::new(lat, lon).unwrap()
}

pub fn assert_close(actual: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "{what}: erwartet {expected} ± {tolerance}, erhalten {actual}"
    );
}

/// Unterschied zweier Richtungen in Grad, 0 bis 180.
pub fn course_difference(a: f64, b: f64) -> f64 {
    let diff = (a - b).rem_euclid(360.0);
    diff.min(360.0 - diff)
}

/// Einfacher, fester Zufallsgenerator für Stichproben ohne weitere Crate.
pub struct Lcg(pub u64);

impl Lcg {
    /// Gleichverteilter Wert in `[0, 1)`.
    pub fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn range(&mut self, min: f64, max: f64) -> f64 {
        min + (max - min) * self.unit()
    }
}
