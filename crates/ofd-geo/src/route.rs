//! Schnitt einer Route mit einer seitlichen Grenze.
//!
//! Eine Route ist eine Folge von Wegpunkten, verbunden durch Geodäten. Das
//! Ergebnis sind die Abschnitte der Route, die innerhalb der Grenze liegen,
//! jeweils mit Eintritts- und Austrittspunkt.

use ofd_units::Distance;

use crate::ring::{COINCIDENT_RAD, MAX_SEGMENT_M, Ring};
use crate::vector::{Vec3, along_arc};
use crate::{GeoError, LatLon, geodesic};

/// Winkel im Bogenmaß, unterhalb dessen zwei Schnittpunkte auf einem
/// Abschnitt als derselbe gelten (weniger als ein Millimeter).
const SAME_PARAMETER_RAD: f64 = 1e-10;

/// Sinus des Winkels zwischen zwei Großkreisen, unterhalb dessen sie als
/// parallel gelten.
const PARALLEL_SINE: f64 = 1e-12;

/// Anfang oder Ende eines Abschnitts der Route innerhalb einer Grenze.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TraversalPoint {
    /// Position des Punkts.
    pub position: LatLon,
    /// Strecke ab dem ersten Wegpunkt der Route, entlang der Route gemessen.
    pub distance: Distance,
    /// Nummer des Legs, auf dem der Punkt liegt; das erste Leg hat die 0.
    pub leg: usize,
    /// `true`, wenn die Route hier die Grenze kreuzt. `false`, wenn die Route
    /// innerhalb der Grenze beginnt oder endet und der Punkt deshalb der erste
    /// oder letzte Wegpunkt ist.
    pub crosses_boundary: bool,
}

/// Ein zusammenhängender Abschnitt der Route innerhalb einer Grenze.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Traversal {
    /// Eintritt in die Fläche.
    pub entry: TraversalPoint,
    /// Austritt aus der Fläche.
    pub exit: TraversalPoint,
}

impl Traversal {
    /// Länge des Abschnitts entlang der Route.
    #[must_use]
    pub fn length(&self) -> Distance {
        self.exit.distance - self.entry.distance
    }
}

/// Ein Punkt auf der Route, an dem sich „innen“ und „außen“ ändern kann.
#[derive(Debug, Clone, Copy)]
struct Node {
    vector: Vec3,
    /// Strecke ab Routenbeginn in Metern.
    distance_m: f64,
    leg: usize,
}

/// Ein Stück der Route zwischen zwei Knoten, einheitlich innen oder außen.
#[derive(Debug, Clone, Copy)]
struct Span {
    start: Node,
    end: Node,
    inside: bool,
}

impl Ring {
    /// Abschnitte der Route `route`, die innerhalb dieser Grenze liegen, in
    /// Flugrichtung geordnet.
    ///
    /// Der Rand zählt zur Fläche. Eine Route, die die Grenze nur in einem
    /// Punkt berührt, ergibt keinen Abschnitt.
    pub fn traversals(&self, route: &[LatLon]) -> Result<Vec<Traversal>, GeoError> {
        if route.len() < 2 {
            return Err(GeoError::RouteTooShort);
        }

        let mut spans: Vec<Span> = Vec::new();
        let mut offset_m = 0.0;
        for (leg, pair) in route.windows(2).enumerate() {
            let [from, to] = pair else { continue };
            offset_m += self.leg_spans(*from, *to, leg, offset_m, &mut spans)?;
        }

        // Aufeinanderfolgende Stücke im Inneren zu Abschnitten verbinden.
        let mut traversals = Vec::new();
        // Offener Abschnitt: Eintritt, bisheriges Ende und ob er mit dem
        // ersten Stück der Route begann.
        let mut open: Option<(Node, Node, bool)> = None;
        for (index, span) in spans.iter().enumerate() {
            if span.inside {
                open = Some(match open {
                    Some((entry, _, from_start)) => (entry, span.end, from_start),
                    None => (span.start, span.end, index == 0),
                });
            } else if let Some((entry, exit, from_start)) = open.take() {
                traversals.push(Traversal {
                    entry: point(entry, !from_start)?,
                    exit: point(exit, true)?,
                });
            }
        }
        // Ein noch offener Abschnitt reicht bis zum letzten Wegpunkt.
        if let Some((entry, exit, from_start)) = open {
            traversals.push(Traversal {
                entry: point(entry, !from_start)?,
                exit: point(exit, false)?,
            });
        }
        Ok(traversals)
    }

    /// Zerlegt ein Leg in Stücke, die einheitlich innen oder außen liegen, und
    /// hängt sie an `spans` an. Liefert die Länge des Legs in Metern.
    fn leg_spans(
        &self,
        from: LatLon,
        to: LatLon,
        leg: usize,
        offset_m: f64,
        spans: &mut Vec<Span>,
    ) -> Result<f64, GeoError> {
        let line = geodesic::inverse(from, to)?;
        let length_m = line.distance.as_m();
        if Vec3::from_latlon(from).angle_to(Vec3::from_latlon(to)) < COINCIDENT_RAD {
            return Ok(length_m);
        }

        // Das Leg entlang der Geodäte in kurze Stücke teilen; jedes Stück wird
        // als Großkreis auf der Kugel behandelt.
        let pieces = (length_m / MAX_SEGMENT_M).ceil().max(1.0);
        let mut piece_start = from;
        let mut piece_start_m = 0.0;
        let mut index = 1.0;
        while index <= pieces {
            let piece_end_m = length_m * index / pieces;
            let piece_end = if index >= pieces {
                to
            } else {
                geodesic::direct(from, line.initial_course, Distance::from_m(piece_end_m)?)?
            };
            self.piece_spans(
                piece_start,
                piece_end,
                leg,
                offset_m + piece_start_m,
                offset_m + piece_end_m,
                spans,
            )?;
            piece_start = piece_end;
            piece_start_m = piece_end_m;
            index += 1.0;
        }
        Ok(length_m)
    }

    /// Wie [`Self::leg_spans`], für ein kurzes Stück eines Legs.
    fn piece_spans(
        &self,
        from: LatLon,
        to: LatLon,
        leg: usize,
        start_m: f64,
        end_m: f64,
        spans: &mut Vec<Span>,
    ) -> Result<(), GeoError> {
        let a = Vec3::from_latlon(from);
        let b = Vec3::from_latlon(to);
        let theta = a.angle_to(b);
        let start = Node {
            vector: a,
            distance_m: start_m,
            leg,
        };
        let end = Node {
            vector: b,
            distance_m: end_m,
            leg,
        };

        let mut parameters = vec![0.0, theta];
        // Liegt das ganze Stück weiter vom Schwerpunkt weg als jede Ecke, gibt
        // es keine Schnittpunkte.
        let near = a.angle_to(self.center()) <= self.extent() + theta + COINCIDENT_RAD;
        if near {
            if let Some(normal) = a.cross(b).normalized() {
                self.crossings(a, normal, theta, &mut parameters);
            }
        }
        parameters.sort_by(f64::total_cmp);
        parameters.dedup_by(|later, earlier| (*later - *earlier).abs() < SAME_PARAMETER_RAD);

        let mut previous = start;
        let count = parameters.len();
        for (position, pair) in parameters.windows(2).enumerate() {
            let [t0, t1] = pair else { continue };
            let next = if position + 2 == count {
                end
            } else {
                let vector = along_arc(a, b, theta, *t1);
                // Strecke bis zum Schnittpunkt auf dem Ellipsoid messen.
                let along = geodesic::distance(from, vector.to_latlon()?)?.as_m();
                Node {
                    vector,
                    distance_m: (start_m + along).min(end_m),
                    leg,
                }
            };
            let middle = along_arc(a, b, theta, (*t0 + *t1) / 2.0);
            spans.push(Span {
                start: previous,
                end: next,
                inside: self.contains_vector(middle),
            });
            previous = next;
        }
        Ok(())
    }

    /// Sammelt die Winkel ab `a`, bei denen der Großkreisbogen mit der Normalen
    /// `normal` und der Öffnung `theta` die Grenze schneidet oder eine Ecke
    /// der Grenze berührt.
    fn crossings(&self, a: Vec3, normal: Vec3, theta: f64, parameters: &mut Vec<f64>) {
        let parameter_of = |x: Vec3| a.cross(x).dot(normal).atan2(a.dot(x));
        let on_piece = |t: f64| (-COINCIDENT_RAD..=theta + COINCIDENT_RAD).contains(&t);

        // Ecken der Grenze, die auf dem Stück liegen. Das deckt auch den Fall
        // ab, dass die Route ein Stück weit genau auf der Grenze verläuft.
        for vertex in self.vectors() {
            if normal.dot(*vertex).abs() <= COINCIDENT_RAD {
                let t = parameter_of(*vertex);
                if on_piece(t) {
                    parameters.push(t.clamp(0.0, theta));
                }
            }
        }

        for (c, d) in self.edges() {
            let Some(edge_normal) = c.cross(d).normalized() else {
                continue;
            };
            // (Fast) parallele Großkreise haben keinen brauchbaren einzelnen
            // Schnittpunkt; gemeinsame Punkte liefern dann die Ecken oben.
            let crossing = normal.cross(edge_normal);
            if crossing.norm() < PARALLEL_SINE {
                continue;
            }
            let Some(direction) = crossing.normalized() else {
                continue;
            };
            let edge_theta = c.angle_to(d);
            for candidate in [direction, direction.scaled(-1.0)] {
                let t = parameter_of(candidate);
                if !on_piece(t) {
                    continue;
                }
                let u = c.cross(candidate).dot(edge_normal).atan2(c.dot(candidate));
                if (-COINCIDENT_RAD..=edge_theta + COINCIDENT_RAD).contains(&u) {
                    parameters.push(t.clamp(0.0, theta));
                }
            }
        }
    }
}

fn point(node: Node, crosses_boundary: bool) -> Result<TraversalPoint, GeoError> {
    Ok(TraversalPoint {
        position: node.vector.to_latlon()?,
        distance: Distance::from_m(node.distance_m)?,
        leg: node.leg,
        crosses_boundary,
    })
}
