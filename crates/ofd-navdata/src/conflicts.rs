//! Vergleich zweier Quellen (NAV-003).
//!
//! Beschreiben zwei Quellen dasselbe Objekt unterschiedlich, kommt der
//! Unterschied ins Protokoll. Aufgelöst wird hier nichts: Es gibt keine
//! Funktion, die aus zwei Quellen einen gemischten Bestand baut. Welche
//! Quelle für welche Objektart gilt, legt die Pipeline ausdrücklich fest;
//! das Protokoll zeigt, wo diese Festlegung strittig ist.

use std::collections::HashMap;
use std::fmt;

use ofd_geo::{LatLon, distance};

use crate::{Airport, Airspace, NavData, Navaid, Origin, ReportingPoint};

/// Ab welcher Abweichung zwei Angaben als Widerspruch gelten.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConflictTolerances {
    /// Lage eines Flugplatzbezugspunkts in Metern.
    pub airport_position_m: f64,
    /// Platzhöhe in Fuß.
    pub airport_elevation_ft: f64,
    /// Lage einer Funkanlage oder eines Meldepunkts in Metern.
    pub point_position_m: f64,
    /// Größter Abstand zwischen den seitlichen Grenzen zweier Lufträume in
    /// Metern.
    pub airspace_boundary_m: f64,
    /// Umkreis in Metern, in dem gleichnamige Punkte als dasselbe Objekt
    /// gelten.
    pub match_radius_m: f64,
}

impl Default for ConflictTolerances {
    fn default() -> Self {
        Self {
            airport_position_m: 200.0,
            airport_elevation_ft: 15.0,
            point_position_m: 100.0,
            airspace_boundary_m: 100.0,
            match_radius_m: 10_000.0,
        }
    }
}

/// Welche Angabe sich unterscheidet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictField {
    /// Das Objekt gibt es nur in einer der beiden Quellen.
    Missing,
    /// Lage.
    Position,
    /// Höhe über dem Meer.
    Elevation,
    /// Luftraumklasse.
    Class,
    /// Untergrenze.
    LowerLimit,
    /// Obergrenze.
    UpperLimit,
    /// Seitliche Grenze.
    Boundary,
    /// Frequenz.
    Frequency,
    /// Pflichtmeldepunkt oder nicht.
    Compulsory,
}

/// Ein Widerspruch zwischen zwei Quellen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conflict {
    /// Um welches Objekt es geht, z.B. „Flugplatz EDXX“.
    pub subject: String,
    /// Welche Angabe sich unterscheidet.
    pub field: ConflictField,
    /// Herkunft und Angabe der ersten Quelle; `None`, wenn das Objekt dort
    /// fehlt.
    pub left: Option<(Origin, String)>,
    /// Herkunft und Angabe der zweiten Quelle; `None`, wenn das Objekt dort
    /// fehlt.
    pub right: Option<(Origin, String)>,
}

impl fmt::Display for Conflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let side = |side: &Option<(Origin, String)>| match side {
            Some((origin, value)) => format!("{} ({}): {value}", origin.source, origin.record_id),
            None => "fehlt".to_owned(),
        };
        write!(
            f,
            "{}, {:?}: {} | {}",
            self.subject,
            self.field,
            side(&self.left),
            side(&self.right)
        )
    }
}

/// Vergleicht zwei Bestände und liefert alle Widersprüche.
///
/// Verglichen wird je Objektart nur, wenn beide Bestände dazu etwas
/// enthalten; eine Quelle ohne Hindernisse widerspricht keiner anderen.
#[must_use]
pub fn find_conflicts(
    left: &NavData,
    right: &NavData,
    tolerances: &ConflictTolerances,
) -> Vec<Conflict> {
    let mut log = Vec::new();
    if !left.airports.is_empty() && !right.airports.is_empty() {
        airports(&left.airports, &right.airports, tolerances, &mut log);
    }
    if !left.navaids.is_empty() && !right.navaids.is_empty() {
        navaids(&left.navaids, &right.navaids, tolerances, &mut log);
    }
    if !left.reporting_points.is_empty() && !right.reporting_points.is_empty() {
        reporting_points(
            &left.reporting_points,
            &right.reporting_points,
            tolerances,
            &mut log,
        );
    }
    if !left.airspaces.is_empty() && !right.airspaces.is_empty() {
        airspaces(&left.airspaces, &right.airspaces, tolerances, &mut log);
    }
    log
}

/// Name ohne Groß- und Kleinschreibung, Leerzeichen und Satzzeichen.
fn normalized(name: &str) -> String {
    name.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_uppercase)
        .collect()
}

fn meters_between(a: LatLon, b: LatLon) -> f64 {
    distance(a, b).map_or(f64::INFINITY, |d| d.as_m())
}

/// Abstand zweier Orte; unendlich, wenn einer davon unbekannt ist.
fn apart(a: Option<LatLon>, b: Option<LatLon>) -> f64 {
    match (a, b) {
        (Some(a), Some(b)) => meters_between(a, b),
        _ => f64::INFINITY,
    }
}

/// Ordnet Objekte mit gleichem Schlüssel einander zu, bei mehreren Kandidaten
/// das jeweils nächstgelegene innerhalb von `radius_m`. Liefert die Paare und
/// die Objekte ohne Gegenstück auf beiden Seiten.
fn pair_up<'a, T, K>(
    left: &'a [T],
    right: &'a [T],
    key: impl Fn(&T) -> Option<K>,
    place: impl Fn(&T) -> Option<LatLon>,
    radius_m: f64,
) -> (Vec<(&'a T, &'a T)>, Vec<&'a T>, Vec<&'a T>)
where
    K: std::hash::Hash + Eq,
{
    let mut candidates: HashMap<K, Vec<(usize, &'a T)>> = HashMap::new();
    let mut unkeyed_right = Vec::new();
    for (index, item) in right.iter().enumerate() {
        match key(item) {
            Some(k) => candidates.entry(k).or_default().push((index, item)),
            None => unkeyed_right.push(item),
        }
    }
    let mut taken = vec![false; right.len()];
    let mut pairs = Vec::new();
    let mut only_left = Vec::new();
    for item in left {
        let best = key(item).and_then(|k| {
            candidates
                .get(&k)?
                .iter()
                .filter(|(index, _)| !taken.get(*index).copied().unwrap_or(true))
                .map(|(index, other)| (*index, *other, apart(place(item), place(other))))
                .filter(|(_, _, meters)| *meters <= radius_m)
                .min_by(|a, b| a.2.total_cmp(&b.2))
        });
        match best {
            Some((index, other, _)) => {
                if let Some(flag) = taken.get_mut(index) {
                    *flag = true;
                }
                pairs.push((item, other));
            }
            None => only_left.push(item),
        }
    }
    let mut only_right: Vec<&T> = right
        .iter()
        .zip(&taken)
        .filter(|(item, taken)| !**taken && key(item).is_some())
        .map(|(item, _)| item)
        .collect();
    only_right.extend(unkeyed_right);
    (pairs, only_left, only_right)
}

fn missing(subject: String, origin: &Origin, present_left: bool) -> Conflict {
    let side = Some((origin.clone(), "vorhanden".to_owned()));
    Conflict {
        subject,
        field: ConflictField::Missing,
        left: if present_left { side.clone() } else { None },
        right: if present_left { None } else { side },
    }
}

fn differing(
    subject: &str,
    field: ConflictField,
    left: (&Origin, String),
    right: (&Origin, String),
) -> Conflict {
    Conflict {
        subject: subject.to_owned(),
        field,
        left: Some((left.0.clone(), left.1)),
        right: Some((right.0.clone(), right.1)),
    }
}

fn airports(
    left: &[Airport],
    right: &[Airport],
    tolerances: &ConflictTolerances,
    log: &mut Vec<Conflict>,
) {
    // Flugplätze mit ICAO-Kennung über die Kennung, die übrigen über den Namen.
    let key = |a: &Airport| {
        Some(match &a.icao {
            Some(icao) => format!("ICAO:{}", normalized(icao)),
            None => format!("NAME:{}", normalized(&a.name)),
        })
    };
    let label = |a: &Airport| format!("Flugplatz {}", a.icao.as_deref().unwrap_or(&a.name));
    let (pairs, only_left, only_right) = pair_up(
        left,
        right,
        key,
        |a| Some(a.position),
        tolerances.match_radius_m,
    );

    for (a, b) in pairs {
        let subject = label(a);
        let apart = meters_between(a.position, b.position);
        if apart > tolerances.airport_position_m {
            log.push(differing(
                &subject,
                ConflictField::Position,
                (&a.origin, a.position.to_string()),
                (&b.origin, format!("{} ({apart:.0} m entfernt)", b.position)),
            ));
        }
        if let (Some(ea), Some(eb)) = (a.elevation, b.elevation) {
            if (ea - eb).as_ft().abs() > tolerances.airport_elevation_ft {
                log.push(differing(
                    &subject,
                    ConflictField::Elevation,
                    (&a.origin, ea.to_string()),
                    (&b.origin, eb.to_string()),
                ));
            }
        }
        // Frequenzen: Jede Hauptfrequenz der einen Quelle muss die andere kennen.
        let all = |x: &Airport| -> Vec<u32> {
            x.frequencies.iter().map(|f| f.frequency.as_khz()).collect()
        };
        let primaries = |x: &Airport| -> Vec<u32> {
            x.frequencies
                .iter()
                .filter(|f| f.primary)
                .map(|f| f.frequency.as_khz())
                .collect()
        };
        let unknown_to = |from: &Airport, to: &Airport| {
            let known = all(to);
            !known.is_empty() && primaries(from).iter().any(|f| !known.contains(f))
        };
        if unknown_to(a, b) || unknown_to(b, a) {
            let list = |x: &Airport| {
                let mut texts: Vec<String> = x
                    .frequencies
                    .iter()
                    .map(|f| f.frequency.to_string())
                    .collect();
                texts.sort();
                texts.join(", ")
            };
            log.push(differing(
                &subject,
                ConflictField::Frequency,
                (&a.origin, list(a)),
                (&b.origin, list(b)),
            ));
        }
    }
    for a in only_left {
        log.push(missing(label(a), &a.origin, true));
    }
    for b in only_right {
        log.push(missing(label(b), &b.origin, false));
    }
}

fn navaids(
    left: &[Navaid],
    right: &[Navaid],
    tolerances: &ConflictTolerances,
    log: &mut Vec<Conflict>,
) {
    let key = |n: &Navaid| Some((normalized(&n.identifier), n.kind));
    let label = |n: &Navaid| format!("Navaid {} ({:?})", n.identifier, n.kind);
    let (pairs, only_left, only_right) = pair_up(
        left,
        right,
        key,
        |n| Some(n.position),
        tolerances.match_radius_m,
    );
    for (a, b) in pairs {
        let subject = label(a);
        let apart = meters_between(a.position, b.position);
        if apart > tolerances.point_position_m {
            log.push(differing(
                &subject,
                ConflictField::Position,
                (&a.origin, a.position.to_string()),
                (&b.origin, format!("{} ({apart:.0} m entfernt)", b.position)),
            ));
        }
        if let (Some(fa), Some(fb)) = (a.frequency, b.frequency) {
            if fa != fb {
                log.push(differing(
                    &subject,
                    ConflictField::Frequency,
                    (&a.origin, fa.to_string()),
                    (&b.origin, fb.to_string()),
                ));
            }
        }
    }
    for a in only_left {
        log.push(missing(label(a), &a.origin, true));
    }
    for b in only_right {
        log.push(missing(label(b), &b.origin, false));
    }
}

fn reporting_points(
    left: &[ReportingPoint],
    right: &[ReportingPoint],
    tolerances: &ConflictTolerances,
    log: &mut Vec<Conflict>,
) {
    let key = |p: &ReportingPoint| Some(normalized(&p.name));
    let label = |p: &ReportingPoint| format!("Meldepunkt {}", p.name);
    let (pairs, only_left, only_right) = pair_up(
        left,
        right,
        key,
        |p| Some(p.position),
        tolerances.match_radius_m,
    );
    for (a, b) in pairs {
        let subject = label(a);
        let apart = meters_between(a.position, b.position);
        if apart > tolerances.point_position_m {
            log.push(differing(
                &subject,
                ConflictField::Position,
                (&a.origin, a.position.to_string()),
                (&b.origin, format!("{} ({apart:.0} m entfernt)", b.position)),
            ));
        }
        if a.compulsory != b.compulsory {
            let text = |c: bool| if c { "Pflicht" } else { "Bedarf" }.to_owned();
            log.push(differing(
                &subject,
                ConflictField::Compulsory,
                (&a.origin, text(a.compulsory)),
                (&b.origin, text(b.compulsory)),
            ));
        }
    }
    for a in only_left {
        log.push(missing(label(a), &a.origin, true));
    }
    for b in only_right {
        log.push(missing(label(b), &b.origin, false));
    }
}

/// Mittelpunkt der Ecken, nur um gleichnamige Lufträume einander zuzuordnen.
fn middle(airspace: &Airspace) -> Option<LatLon> {
    let corners = airspace.shape.corners();
    let count = corners.len() as f64;
    let lat = corners.iter().map(|c| c.lat()).sum::<f64>() / count;
    let lon = corners.iter().map(|c| c.lon()).sum::<f64>() / count;
    LatLon::new(lat, lon).ok()
}

fn airspaces(
    left: &[Airspace],
    right: &[Airspace],
    tolerances: &ConflictTolerances,
    log: &mut Vec<Conflict>,
) {
    let key = |a: &Airspace| Some((normalized(&a.name), a.kind));
    let label = |a: &Airspace| format!("Luftraum {} ({:?})", a.name, a.kind);
    // Gleichnamige Lufträume gelten als derselbe, wenn ihre Mittelpunkte
    // höchstens das Zehnfache des Punktradius auseinanderliegen.
    let radius = tolerances.match_radius_m * 10.0;
    let (pairs, only_left, only_right) = pair_up(left, right, key, middle, radius);
    for (a, b) in pairs {
        let subject = label(a);
        if a.class != b.class {
            log.push(differing(
                &subject,
                ConflictField::Class,
                (&a.origin, format!("{:?}", a.class)),
                (&b.origin, format!("{:?}", b.class)),
            ));
        }
        let (va, vb) = (a.shape.vertical(), b.shape.vertical());
        if va.lower() != vb.lower() {
            log.push(differing(
                &subject,
                ConflictField::LowerLimit,
                (&a.origin, va.lower().to_string()),
                (&b.origin, vb.lower().to_string()),
            ));
        }
        if va.upper() != vb.upper() {
            log.push(differing(
                &subject,
                ConflictField::UpperLimit,
                (&a.origin, va.upper().to_string()),
                (&b.origin, vb.upper().to_string()),
            ));
        }
        let apart = outline_gap_m(a.shape.corners(), b.shape.corners())
            .max(outline_gap_m(b.shape.corners(), a.shape.corners()));
        if apart > tolerances.airspace_boundary_m {
            log.push(differing(
                &subject,
                ConflictField::Boundary,
                (&a.origin, format!("{} Ecken", a.shape.corners().len())),
                (
                    &b.origin,
                    format!(
                        "{} Ecken, bis zu {apart:.0} m entfernt",
                        b.shape.corners().len()
                    ),
                ),
            ));
        }
    }
    for a in only_left {
        log.push(missing(label(a), &a.origin, true));
    }
    for b in only_right {
        log.push(missing(label(b), &b.origin, false));
    }
}

/// Größter Abstand einer Ecke von `from` zum Linienzug `to` in Metern.
///
/// Gerechnet in einer Ebene um die jeweilige Ecke; das genügt, um Abstände
/// von einigen hundert Metern zu erkennen, und ist keine Vermessung.
fn outline_gap_m(from: &[LatLon], to: &[LatLon]) -> f64 {
    const METERS_PER_DEGREE: f64 = 111_320.0;
    let mut worst: f64 = 0.0;
    for corner in from {
        let scale_lon = METERS_PER_DEGREE * corner.lat().to_radians().cos();
        let local = |p: &LatLon| {
            (
                (p.lon() - corner.lon()) * scale_lon,
                (p.lat() - corner.lat()) * METERS_PER_DEGREE,
            )
        };
        let mut nearest = f64::INFINITY;
        let following = to.iter().cycle().skip(1);
        for (start, end) in to.iter().zip(following) {
            let (ax, ay) = local(start);
            let (bx, by) = local(end);
            let (dx, dy) = (bx - ax, by - ay);
            let length_squared = dx * dx + dy * dy;
            // Fußpunkt des Lots vom Ursprung (der Ecke) auf die Strecke.
            let t = if length_squared > 0.0 {
                (-(ax * dx + ay * dy) / length_squared).clamp(0.0, 1.0)
            } else {
                0.0
            };
            nearest = nearest.min((ax + t * dx).hypot(ay + t * dy));
        }
        worst = worst.max(nearest);
    }
    worst
}
