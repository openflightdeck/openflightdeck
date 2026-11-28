//! Einheitsvektoren für Lagebeziehungen auf der Kugel.
//!
//! Punkt-in-Fläche und Schnittpunkte werden mit Großkreisen auf einer Kugel
//! gerechnet, auf die Breite und Länge unverändert abgebildet werden. Solange
//! kein Abschnitt länger als [`crate::MAX_SEGMENT_M`] Meter ist, weicht ein solcher
//! Großkreis höchstens wenige Zentimeter von der Geodäte auf dem Ellipsoid ab
//! (nachgewiesen im Test `geo_004_great_circle_stays_on_geodesic`).

use crate::{GeoError, LatLon};

/// Vektor im Raum; für Positionen auf Länge 1 normiert.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Vec3 {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) z: f64,
}

impl Vec3 {
    /// Einheitsvektor zu einer Position.
    pub(crate) fn from_latlon(position: LatLon) -> Self {
        let (sin_lat, cos_lat) = position.lat().to_radians().sin_cos();
        let (sin_lon, cos_lon) = position.lon().to_radians().sin_cos();
        Self {
            x: cos_lat * cos_lon,
            y: cos_lat * sin_lon,
            z: sin_lat,
        }
    }

    /// Position zu einem Vektor beliebiger Länge.
    pub(crate) fn to_latlon(self) -> Result<LatLon, GeoError> {
        let lat = self.z.atan2(self.x.hypot(self.y)).to_degrees();
        let lon = self.y.atan2(self.x).to_degrees();
        LatLon::new(lat, lon)
    }

    pub(crate) fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub(crate) fn cross(self, other: Self) -> Self {
        Self {
            x: self.y * other.z - self.z * other.y,
            y: self.z * other.x - self.x * other.z,
            z: self.x * other.y - self.y * other.x,
        }
    }

    pub(crate) fn norm(self) -> f64 {
        self.dot(self).sqrt()
    }

    pub(crate) fn scaled(self, factor: f64) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
            z: self.z * factor,
        }
    }

    pub(crate) fn plus(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }

    /// Auf Länge 1 gebracht; `None`, wenn der Vektor (fast) null ist.
    pub(crate) fn normalized(self) -> Option<Self> {
        let norm = self.norm();
        if norm > 1e-300 && norm.is_finite() {
            Some(self.scaled(1.0 / norm))
        } else {
            None
        }
    }

    /// Winkel zwischen zwei Einheitsvektoren im Bogenmaß, 0 bis π.
    pub(crate) fn angle_to(self, other: Self) -> f64 {
        self.cross(other).norm().atan2(self.dot(other))
    }
}

/// Punkt auf dem Großkreisbogen von `a` nach `b` beim Winkel `t` ab `a`.
/// `theta` ist der Winkel zwischen `a` und `b`.
pub(crate) fn along_arc(a: Vec3, b: Vec3, theta: f64, t: f64) -> Vec3 {
    let sin_theta = theta.sin();
    if sin_theta.abs() < 1e-15 {
        return a;
    }
    let point = a
        .scaled((theta - t).sin() / sin_theta)
        .plus(b.scaled(t.sin() / sin_theta));
    point.normalized().unwrap_or(a)
}

#[cfg(test)]
mod tests {
    use ofd_units::{Distance, TrueCourse};

    use super::Vec3;
    use crate::ring::MAX_SEGMENT_M;
    use crate::{LatLon, geodesic};

    /// GEO-004: Ein Großkreis auf der Kugel weicht auf Stücken bis
    /// `MAX_SEGMENT_M` höchstens 5 cm von der Geodäte auf dem Ellipsoid ab.
    /// Darauf beruht, dass Lage und Schnitte auf der Kugel gerechnet werden.
    #[test]
    fn geo_004_great_circle_stays_on_geodesic() {
        let mut worst: f64 = 0.0;
        let mut seed: u64 = 4;
        let mut unit = || {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 11) as f64 / (1u64 << 53) as f64
        };
        for _ in 0..5_000 {
            let from = LatLon::new(46.0 + 10.0 * unit(), 4.0 + 12.0 * unit()).unwrap();
            let course = TrueCourse::from_degrees(360.0 * unit()).unwrap();
            let length = Distance::from_m(MAX_SEGMENT_M).unwrap();
            let to = geodesic::direct(from, course, length).unwrap();
            let a = Vec3::from_latlon(from);
            let b = Vec3::from_latlon(to);
            let normal = a.cross(b).normalized().unwrap();
            for fraction in [0.25, 0.5, 0.75] {
                let on_geodesic =
                    geodesic::direct(from, course, length.scaled(fraction).unwrap()).unwrap();
                let off = normal.dot(Vec3::from_latlon(on_geodesic)).asin().abs() * 6_371_008.8;
                worst = worst.max(off);
            }
        }
        assert!(worst < 0.05, "größte Abweichung {worst} m");
    }

    #[test]
    fn vector_round_trip() {
        for (lat, lon) in [(52.5, 13.4), (-33.9, 151.2), (0.0, -180.0), (89.9, 45.0)] {
            let position = LatLon::new(lat, lon).unwrap();
            let back = Vec3::from_latlon(position).to_latlon().unwrap();
            assert!((back.lat() - lat).abs() < 1e-12);
            assert!((back.lon() - lon).abs() < 1e-12 || (back.lon() - lon).abs() > 359.999);
        }
    }
}
