//! Seitliche Grenze eines Luftraums: ein geschlossener Linienzug aus geraden
//! Stücken und Kreisbögen.
//!
//! # Festlegungen
//!
//! - **Gerade Stücke sind Geodäten** zwischen den Ecken, also kürzeste
//!   Verbindungen auf dem WGS84-Ellipsoid. Grenzen, die einem Breitenkreis
//!   oder einer Staatsgrenze folgen, muss die Datenaufbereitung vorher in
//!   genügend viele Ecken zerlegen.
//! - **Kreisbögen und Kreise werden in Sehnen zerlegt.** Die Sehnen weichen
//!   höchstens [`ARC_TOLERANCE_M`] Meter vom wahren Bogen ab und liegen innen;
//!   die Fläche ist also um höchstens diesen Betrag zu klein.
//! - **Der Rand gehört zur Fläche.** Ein Punkt genau auf der Grenze (innerhalb
//!   etwa eines Zentimeters) gilt als innen. Für Warnungen ist das die
//!   vorsichtige Seite.
//! - **Die Umlaufrichtung ist egal.** Innen ist die kleinere der beiden
//!   Flächen, in die der Linienzug die Erde teilt.

use ofd_units::{Distance, TrueCourse};

use crate::vector::Vec3;
use crate::{GeoError, LatLon, geodesic};

/// Größte Abweichung der Sehnen vom wahren Kreisbogen in Metern.
pub const ARC_TOLERANCE_M: f64 = 1.0;

/// Größte Länge eines Abschnitts in Metern, der als Großkreis auf der Kugel
/// gerechnet wird. Längere Stücke werden entlang der Geodäte unterteilt.
pub const MAX_SEGMENT_M: f64 = 20_000.0;

/// Anfang und Ende eines Kreisbogens dürfen höchstens so viele Meter
/// unterschiedlich weit vom Mittelpunkt liegen. Kleinere Abweichungen
/// entstehen durch gerundete Koordinaten und werden linear ausgeglichen.
pub const ARC_RADIUS_TOLERANCE_M: f64 = 200.0;

/// Größter zulässiger Radius eines Kreises oder Bogens in Metern.
const MAX_RADIUS_M: f64 = 1_000_000.0;

/// Größte Ausdehnung einer Grenze um ihren Schwerpunkt im Bogenmaß (rund
/// 2200 km). Darüber wäre „die kleinere Fläche“ nicht mehr eindeutig genug.
const MAX_EXTENT_RAD: f64 = 0.35;

/// Kleinste Fläche einer Grenze im Bogenmaß zum Quadrat (rund 100 m²).
const MIN_AREA_RAD2: f64 = 2.5e-12;

/// Mittlerer Erdradius in Metern, nur für Größenangaben in Fehlermeldungen.
const MEAN_EARTH_RADIUS_M: f64 = 6_371_008.8;

/// Winkel im Bogenmaß, unterhalb dessen zwei Punkte als derselbe gelten und
/// ein Punkt als „auf der Grenze“ zählt (rund ein Zentimeter).
pub(crate) const COINCIDENT_RAD: f64 = 1.5e-9;

/// Drehsinn eines Kreisbogens, von oben auf die Karte gesehen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArcDirection {
    /// Im Uhrzeigersinn (rechtsherum).
    Clockwise,
    /// Gegen den Uhrzeigersinn (linksherum).
    CounterClockwise,
}

/// Ein Baustein einer Grenze.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BoundaryElement {
    /// Eine Ecke. Sie wird mit dem vorigen Punkt durch eine Geodäte verbunden.
    Point(LatLon),
    /// Ein Kreisbogen um `center` von `start` nach `end`. `start` wird mit dem
    /// vorigen Punkt durch eine Geodäte verbunden.
    Arc {
        /// Mittelpunkt des Bogens.
        center: LatLon,
        /// Anfangspunkt.
        start: LatLon,
        /// Endpunkt.
        end: LatLon,
        /// Drehsinn von `start` nach `end`.
        direction: ArcDirection,
    },
}

/// Geschlossene seitliche Grenze, fertig zerlegt in kurze Geodätenstücke.
#[derive(Debug, Clone, PartialEq)]
pub struct Ring {
    /// Ecken ohne Wiederholung der ersten am Ende.
    vertices: Vec<LatLon>,
    /// Dieselben Ecken als Einheitsvektoren.
    vectors: Vec<Vec3>,
    /// Schwerpunkt der Ecken.
    center: Vec3,
    /// Größter Winkel zwischen Schwerpunkt und einer Ecke im Bogenmaß.
    extent: f64,
}

impl Ring {
    /// Vieleck aus Ecken, verbunden durch Geodäten. Die erste Ecke darf am
    /// Ende wiederholt sein.
    pub fn polygon(corners: &[LatLon]) -> Result<Self, GeoError> {
        Self::from_corners(corners.to_vec())
    }

    /// Kreis mit dem Radius `radius` um `center`.
    pub fn circle(center: LatLon, radius: Distance) -> Result<Self, GeoError> {
        let radius_m = checked_radius(radius.as_m())?;
        let steps = arc_steps(radius_m, 360.0);
        let mut corners = Vec::with_capacity(steps);
        for index in 0..steps {
            let azimuth = 360.0 * index as f64 / steps as f64;
            corners.push(geodesic::direct(
                center,
                TrueCourse::from_degrees(azimuth)?,
                radius,
            )?);
        }
        Self::from_corners(corners)
    }

    /// Grenze aus Ecken und Kreisbögen in der Reihenfolge des Umlaufs.
    pub fn from_elements(elements: &[BoundaryElement]) -> Result<Self, GeoError> {
        let mut corners = Vec::new();
        for element in elements {
            match *element {
                BoundaryElement::Point(point) => corners.push(point),
                BoundaryElement::Arc {
                    center,
                    start,
                    end,
                    direction,
                } => append_arc(&mut corners, center, start, end, direction)?,
            }
        }
        Self::from_corners(corners)
    }

    /// Ecken der zerlegten Grenze, ohne Wiederholung der ersten am Ende.
    #[must_use]
    pub fn vertices(&self) -> &[LatLon] {
        &self.vertices
    }

    /// Ob `position` innerhalb der Grenze oder auf ihr liegt.
    #[must_use]
    pub fn contains(&self, position: LatLon) -> bool {
        self.contains_vector(Vec3::from_latlon(position))
    }

    pub(crate) fn contains_vector(&self, point: Vec3) -> bool {
        if point.angle_to(self.center) > self.extent + COINCIDENT_RAD {
            return false;
        }
        // Summe der Winkel, unter denen die Kanten vom Punkt aus erscheinen:
        // ±2π, wenn der Linienzug den Punkt umschließt, sonst 0.
        let mut winding = 0.0;
        for (a, b) in self.edges() {
            if on_arc(point, a, b) {
                return true;
            }
            let sine = point.dot(a.cross(b));
            let cosine = a.dot(b) - a.dot(point) * b.dot(point);
            winding += sine.atan2(cosine);
        }
        winding.abs() > std::f64::consts::PI
    }

    /// Kanten als Paare von Einheitsvektoren, einschließlich der schließenden.
    pub(crate) fn edges(&self) -> impl Iterator<Item = (Vec3, Vec3)> + '_ {
        let shifted = self.vectors.iter().cycle().skip(1);
        self.vectors.iter().zip(shifted).map(|(a, b)| (*a, *b))
    }

    pub(crate) fn vectors(&self) -> &[Vec3] {
        &self.vectors
    }

    pub(crate) fn center(&self) -> Vec3 {
        self.center
    }

    pub(crate) fn extent(&self) -> f64 {
        self.extent
    }

    fn from_corners(corners: Vec<LatLon>) -> Result<Self, GeoError> {
        // Doppelte Punkte hintereinander und die wiederholte erste Ecke entfernen.
        let mut distinct: Vec<LatLon> = Vec::with_capacity(corners.len());
        for corner in corners {
            let duplicate = distinct
                .last()
                .is_some_and(|last| same_point(*last, corner));
            if !duplicate {
                distinct.push(corner);
            }
        }
        while distinct.len() > 1 {
            let closes = match (distinct.first(), distinct.last()) {
                (Some(first), Some(last)) => same_point(*first, *last),
                _ => false,
            };
            if closes {
                distinct.pop();
            } else {
                break;
            }
        }
        if distinct.len() < 3 {
            return Err(GeoError::TooFewVertices {
                count: distinct.len(),
            });
        }

        // Lange Kanten entlang der Geodäte unterteilen.
        let mut vertices = Vec::with_capacity(distinct.len());
        let following = distinct.iter().cycle().skip(1);
        for (from, to) in distinct.iter().zip(following) {
            vertices.push(*from);
            let line = geodesic::inverse(*from, *to)?;
            let length = line.distance.as_m();
            let pieces = (length / MAX_SEGMENT_M).ceil();
            if pieces > 1.0 {
                let mut index = 1.0;
                while index < pieces {
                    let along = Distance::from_m(length * index / pieces)?;
                    vertices.push(geodesic::direct(*from, line.initial_course, along)?);
                    index += 1.0;
                }
            }
        }

        let vectors: Vec<Vec3> = vertices.iter().map(|v| Vec3::from_latlon(*v)).collect();
        let sum = vectors.iter().fold(
            Vec3 {
                x: 0.0,
                y: 0.0,
                z: 0.0,
            },
            |acc, v| acc.plus(*v),
        );
        let center = sum.normalized().ok_or(GeoError::BoundaryTooLarge {
            extent_km: std::f64::consts::PI * MEAN_EARTH_RADIUS_M / 1000.0,
        })?;
        let extent = vectors
            .iter()
            .map(|v| v.angle_to(center))
            .fold(0.0, f64::max);
        if extent > MAX_EXTENT_RAD {
            return Err(GeoError::BoundaryTooLarge {
                extent_km: extent * MEAN_EARTH_RADIUS_M / 1000.0,
            });
        }

        let ring = Self {
            vertices,
            vectors,
            center,
            extent,
        };
        if ring.projected_area().abs() < MIN_AREA_RAD2 {
            return Err(GeoError::ZeroArea);
        }
        Ok(ring)
    }

    /// Fläche des Linienzugs im Bogenmaß zum Quadrat, mit Vorzeichen je nach
    /// Umlaufrichtung. Gerechnet in der Ebene, die die Kugel im Schwerpunkt
    /// berührt; genau genug, um „keine Fläche“ zu erkennen.
    fn projected_area(&self) -> f64 {
        // Zwei Achsen senkrecht zum Schwerpunkt aufspannen.
        let pole = if self.center.z.abs() < 0.9 {
            Vec3 {
                x: 0.0,
                y: 0.0,
                z: 1.0,
            }
        } else {
            Vec3 {
                x: 1.0,
                y: 0.0,
                z: 0.0,
            }
        };
        let Some(east) = pole.cross(self.center).normalized() else {
            return 0.0;
        };
        let north = self.center.cross(east);
        let twice_area: f64 = self
            .edges()
            .map(|(a, b)| a.dot(east) * b.dot(north) - b.dot(east) * a.dot(north))
            .sum();
        twice_area / 2.0
    }
}

/// Ob zwei Positionen innerhalb der Toleranz zusammenfallen.
fn same_point(a: LatLon, b: LatLon) -> bool {
    Vec3::from_latlon(a).angle_to(Vec3::from_latlon(b)) < COINCIDENT_RAD
}

/// Ob `point` auf dem Großkreisbogen von `a` nach `b` liegt.
pub(crate) fn on_arc(point: Vec3, a: Vec3, b: Vec3) -> bool {
    if point.angle_to(a) < COINCIDENT_RAD || point.angle_to(b) < COINCIDENT_RAD {
        return true;
    }
    let Some(normal) = a.cross(b).normalized() else {
        return false;
    };
    if normal.dot(point).abs() > COINCIDENT_RAD {
        return false;
    }
    a.cross(point).dot(normal) >= 0.0 && point.cross(b).dot(normal) >= 0.0
}

fn checked_radius(meters: f64) -> Result<f64, GeoError> {
    if meters > 0.0 && meters <= MAX_RADIUS_M {
        Ok(meters)
    } else {
        Err(GeoError::InvalidRadius { meters })
    }
}

/// Zahl der Sehnen für einen Bogen mit `sweep_degrees` Öffnung, sodass keine
/// Sehne mehr als [`ARC_TOLERANCE_M`] vom Bogen abweicht.
fn arc_steps(radius_m: f64, sweep_degrees: f64) -> usize {
    let max_step = if radius_m <= ARC_TOLERANCE_M {
        15.0
    } else {
        // Pfeilhöhe s = r·(1 − cos(θ/2))  ⇒  θ = 2·acos(1 − s/r)
        (2.0 * (1.0 - ARC_TOLERANCE_M / radius_m).acos())
            .to_degrees()
            .min(15.0)
    };
    let steps = (sweep_degrees / max_step).ceil();
    if steps.is_finite() && steps >= 1.0 {
        // Der Radius ist begrenzt, die Zahl bleibt damit weit unter usize::MAX.
        steps as usize
    } else {
        1
    }
}

/// Hängt einen Kreisbogen als Folge von Punkten an `corners` an.
fn append_arc(
    corners: &mut Vec<LatLon>,
    center: LatLon,
    start: LatLon,
    end: LatLon,
    direction: ArcDirection,
) -> Result<(), GeoError> {
    if same_point(start, end) {
        return Err(GeoError::DegenerateArc);
    }
    let to_start = geodesic::inverse(center, start)?;
    let to_end = geodesic::inverse(center, end)?;
    let start_m = checked_radius(to_start.distance.as_m())?;
    let end_m = checked_radius(to_end.distance.as_m())?;
    if (start_m - end_m).abs() > ARC_RADIUS_TOLERANCE_M {
        return Err(GeoError::ArcRadiusMismatch { start_m, end_m });
    }

    // `turn_to` liefert −180 bis 180; daraus die Öffnung im gewünschten Drehsinn.
    let turn = to_start.initial_course.turn_to(to_end.initial_course);
    let sweep = match direction {
        ArcDirection::Clockwise => turn.rem_euclid(360.0),
        ArcDirection::CounterClockwise => -((-turn).rem_euclid(360.0)),
    };

    corners.push(start);
    let steps = arc_steps(start_m.max(end_m), sweep.abs());
    for index in 1..steps {
        let fraction = index as f64 / steps as f64;
        let azimuth = to_start.initial_course.as_degrees() + sweep * fraction;
        let radius = start_m + (end_m - start_m) * fraction;
        corners.push(geodesic::direct(
            center,
            TrueCourse::from_degrees(azimuth)?,
            Distance::from_m(radius)?,
        )?);
    }
    corners.push(end);
    Ok(())
}
