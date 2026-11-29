//! Gelände in einem Streifen um die Route und der Abstand dazu.
//!
//! Niemand fliegt genau auf der Linie. Deshalb zählt nicht die Geländehöhe
//! unter der Linie, sondern die höchste in einem Streifen links und rechts
//! davon.
//!
//! # Zuschlag für das Höhenmodell
//!
//! Das Höhenmodell (Copernicus DEM) gibt schroffe Gipfel zu niedrig wieder:
//! gemessen 140 m am Großglockner, 54 m am Watzmann, 12 m an der Zugspitze;
//! runde Mittelgebirgsgipfel stimmen auf wenige Meter. Der Fehler wächst mit
//! der Schroffheit. [`allowance_for_relief`] schlägt deshalb einen Teil des
//! Höhenunterschieds in der Umgebung auf die Geländehöhe auf, höchstens
//! [`MAX_ALLOWANCE_M`]. Im Flachland ist der Zuschlag null, an einem
//! schroffen Grat erreicht er den Höchstwert.
//!
//! Hindernisse (Masten, Windkraftanlagen) sind nicht enthalten.

use ofd_geo::{GeoError, LatLon, TerrainModel, direct, inverse};
use ofd_units::{AltitudeAmsl, Distance};

use crate::vertical::Ground;

/// Halbe Breite des Streifens um die Route in Metern.
pub const CORRIDOR_HALF_WIDTH_M: f64 = 500.0;

/// Abstand der Stützstellen längs und quer in Metern. Die Geländedatei hat
/// Zellen von rund 90 m; mit 100 m wird kaum eine Zelle im Streifen
/// ausgelassen.
pub const CORRIDOR_STEP_M: f64 = 100.0;

/// So weit vor und hinter einer Stützstelle zählt das Gelände für den
/// Höhenunterschied, aus dem der Zuschlag folgt.
pub const RELIEF_WINDOW_M: f64 = 500.0;

/// Anteil des Höhenunterschieds in der Umgebung, der als Zuschlag gilt.
pub const ALLOWANCE_PER_RELIEF: f64 = 0.3;

/// Höchster Zuschlag in Metern: deutlich mehr als der größte gemessene Fehler
/// des Höhenmodells (140 m am Großglockner), weil drei gemessene Gipfel wenig
/// über die übrigen sagen. Mit der echten Geländedatei gerechnet liegt die
/// Geländehöhe samt Zuschlag am Großglockner 30 m, am Watzmann 146 m und an
/// der Zugspitze 177 m über dem wahren Gipfel.
pub const MAX_ALLOWANCE_M: f64 = 200.0;

/// Mindestabstand zum Gelände in Fuß, unter dem die Planung einen Hinweis
/// gibt: die Mindesthöhe über Grund für Flüge nach Sichtflugregeln außerhalb
/// von Städten und Menschenansammlungen (SERA.5005 f).
pub const MIN_TERRAIN_CLEARANCE_FT: f64 = 500.0;

/// Mehr Stützstellen längs der Route gibt es nicht; bei sehr langen Routen
/// wächst dafür ihr Abstand.
const MAX_SAMPLES: f64 = 60_000.0;

/// Meter je Grad Breite, für die kurzen Wege quer zur Route.
const METERS_PER_DEGREE: f64 = 111_320.0;

/// Das Gelände an einer Stelle der Route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CorridorSample {
    /// Strecke ab dem ersten Wegpunkt.
    pub distance: Distance,
    /// Ort auf der Route.
    pub position: LatLon,
    /// Nummer des Legs, ab 0.
    pub leg: usize,
    /// Höchste Geländehöhe quer über den Streifen; `None`, wenn dort keine
    /// Geländedaten vorliegen.
    pub highest: Option<AltitudeAmsl>,
    /// Tiefste Geländehöhe quer über den Streifen.
    pub lowest: Option<AltitudeAmsl>,
    /// Zuschlag für zu niedrige Gipfel im Höhenmodell an dieser Stelle.
    pub allowance: Distance,
}

impl CorridorSample {
    /// Geländehöhe mit Zuschlag: Darunter liegt das Gelände nach allem, was
    /// über das Höhenmodell bekannt ist.
    #[must_use]
    pub fn safe_height(&self) -> Option<AltitudeAmsl> {
        self.highest.map(|highest| highest + self.allowance)
    }
}

/// Zuschlag zum Gelände bei einem Höhenunterschied `relief` in der
/// Umgebung: [`ALLOWANCE_PER_RELIEF`] davon, höchstens [`MAX_ALLOWANCE_M`].
#[must_use]
pub fn allowance_for_relief(relief: Distance) -> Distance {
    let meters = (relief.as_m().max(0.0) * ALLOWANCE_PER_RELIEF).min(MAX_ALLOWANCE_M);
    Distance::from_m(meters).unwrap_or(Distance::ZERO)
}

/// Ein Punkt `meters` Meter von `origin` in Richtung `bearing_deg`, in der
/// Ebene gerechnet. Für Wege bis zu wenigen Hundert Metern liegt der Fehler
/// unter einem Meter.
fn nearby(origin: LatLon, bearing_deg: f64, meters: f64) -> Option<LatLon> {
    let bearing = bearing_deg.to_radians();
    let narrowing = origin.lat().to_radians().cos();
    if narrowing < 1e-6 {
        return None;
    }
    let lat = origin.lat() + meters * bearing.cos() / METERS_PER_DEGREE;
    let lon = origin.lon() + meters * bearing.sin() / (METERS_PER_DEGREE * narrowing);
    LatLon::new(lat, (lon + 540.0).rem_euclid(360.0) - 180.0).ok()
}

/// Tastet das Gelände in einem Streifen von [`CORRIDOR_HALF_WIDTH_M`] links
/// und rechts der Route ab, mit einer Stützstelle alle [`CORRIDOR_STEP_M`]
/// (bei sehr langen Routen weiter auseinander). Jeder Wegpunkt ist eine
/// Stützstelle.
pub fn sample_corridor(
    route: &[LatLon],
    terrain: &dyn TerrainModel,
) -> Result<Vec<CorridorSample>, GeoError> {
    if route.len() < 2 {
        return Err(GeoError::RouteTooShort);
    }
    let mut legs = Vec::with_capacity(route.len() - 1);
    let mut total_m = 0.0;
    for pair in route.windows(2) {
        let [from, to] = pair else { continue };
        let line = inverse(*from, *to)?;
        total_m += line.distance.as_m();
        legs.push((*from, *to, line));
    }
    let step_m = CORRIDOR_STEP_M.max(total_m / MAX_SAMPLES);
    // So viele Stützstellen quer je Seite, dass der Abstand quer höchstens
    // der Abstand längs ist.
    let across = (CORRIDOR_HALF_WIDTH_M / CORRIDOR_STEP_M).ceil().max(1.0);

    let mut samples: Vec<CorridorSample> = Vec::new();
    let mut offset_m = 0.0;
    let measure = |position: LatLon, course_deg: f64, distance_m: f64, leg: usize| {
        let mut highest: Option<f64> = None;
        let mut lowest: Option<f64> = None;
        let mut side = -across;
        while side <= across {
            let sideways = side * CORRIDOR_HALF_WIDTH_M / across;
            let point = if side == 0.0 {
                Some(position)
            } else {
                nearby(position, course_deg + 90.0, sideways)
            };
            if let Some(elevation) = point.and_then(|point| terrain.elevation(point)) {
                let feet = elevation.as_ft();
                highest = Some(highest.map_or(feet, |h: f64| h.max(feet)));
                lowest = Some(lowest.map_or(feet, |l: f64| l.min(feet)));
            }
            side += 1.0;
        }
        Ok::<_, GeoError>(CorridorSample {
            distance: Distance::from_m(distance_m)?,
            position,
            leg,
            highest: highest.and_then(|feet| AltitudeAmsl::from_ft(feet).ok()),
            lowest: lowest.and_then(|feet| AltitudeAmsl::from_ft(feet).ok()),
            allowance: Distance::ZERO,
        })
    };
    for (leg, (from, to, line)) in legs.iter().enumerate() {
        let length_m = line.distance.as_m();
        let pieces = (length_m / step_m).ceil().max(1.0);
        let course = line.initial_course.as_degrees();
        let mut index = 0.0;
        while index < pieces {
            let along_m = length_m * index / pieces;
            let position = if index == 0.0 {
                *from
            } else {
                direct(*from, line.initial_course, Distance::from_m(along_m)?)?
            };
            samples.push(measure(position, course, offset_m + along_m, leg)?);
            index += 1.0;
        }
        offset_m += length_m;
        if leg + 1 == legs.len() {
            samples.push(measure(*to, line.final_course.as_degrees(), offset_m, leg)?);
        }
    }

    // Zuschlag aus dem Höhenunterschied in der Umgebung jeder Stützstelle.
    let heights: Vec<(f64, Option<f64>, Option<f64>)> = samples
        .iter()
        .map(|sample| {
            (
                sample.distance.as_m(),
                sample.highest.map(AltitudeAmsl::as_ft),
                sample.lowest.map(AltitudeAmsl::as_ft),
            )
        })
        .collect();
    let mut first = 0;
    let mut last = 0;
    for (index, sample) in samples.iter_mut().enumerate() {
        let here = sample.distance.as_m();
        while heights
            .get(first)
            .is_some_and(|(distance, _, _)| *distance < here - RELIEF_WINDOW_M)
        {
            first += 1;
        }
        last = last.max(index);
        while heights
            .get(last + 1)
            .is_some_and(|(distance, _, _)| *distance <= here + RELIEF_WINDOW_M)
        {
            last += 1;
        }
        let window = heights.get(first..=last).unwrap_or(&[]);
        let top = window
            .iter()
            .filter_map(|(_, highest, _)| *highest)
            .reduce(f64::max);
        let bottom = window
            .iter()
            .filter_map(|(_, _, lowest)| *lowest)
            .reduce(f64::min);
        if let (Some(top), Some(bottom)) = (top, bottom) {
            sample.allowance =
                allowance_for_relief(Distance::from_ft(top - bottom).unwrap_or(Distance::ZERO));
        }
    }
    Ok(samples)
}

/// Tiefste und höchste Geländehöhe im Streifen zwischen `from` und `to`
/// (Strecke ab dem ersten Wegpunkt), für Luftraumgrenzen über Grund.
/// Fehlen dort Geländedaten, ist das Gelände unbekannt.
#[must_use]
pub fn terrain_range(samples: &[CorridorSample], from: Distance, to: Distance) -> Ground {
    let start = samples.partition_point(|sample| sample.distance < from);
    let end = samples.partition_point(|sample| sample.distance <= to);
    // Die Stützstellen direkt vor und hinter dem Abschnitt gehören dazu,
    // damit auch ein kurzer Abschnitt zwischen zwei Stützstellen Gelände hat.
    let start = start.saturating_sub(1);
    let end = (end + 1).min(samples.len());
    let Some(window) = samples.get(start..end).filter(|window| !window.is_empty()) else {
        return Ground::Unknown;
    };
    let mut lowest: Option<AltitudeAmsl> = None;
    let mut highest: Option<AltitudeAmsl> = None;
    for sample in window {
        let (Some(low), Some(high)) = (sample.lowest, sample.highest) else {
            return Ground::Unknown;
        };
        lowest = Some(lowest.map_or(low, |current| if low < current { low } else { current }));
        highest = Some(highest.map_or(high, |current| if high > current { high } else { current }));
    }
    match (lowest, highest) {
        (Some(lowest), Some(highest)) => Ground::Between(lowest, highest),
        _ => Ground::Unknown,
    }
}

/// Der Abstand einer Flughöhe zum Gelände entlang der Route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TerrainClearance {
    /// Geringster Abstand zwischen der Flughöhe und dem Gelände samt
    /// Zuschlag. Negativ, wenn die Flughöhe darunter liegt.
    pub clearance: Distance,
    /// Die Stützstelle mit dem geringsten Abstand.
    pub at: CorridorSample,
    /// Die Stützstelle mit dem höchsten Gelände.
    pub highest: CorridorSample,
    /// Länge der Route ohne Geländedaten. Dort ist der Abstand unbekannt.
    pub without_data: Distance,
    /// Ob der geringste Abstand unter [`MIN_TERRAIN_CLEARANCE_FT`] liegt.
    pub below_minimum: bool,
}

/// Der geringste Abstand der Flughöhe `altitude` zum Gelände samt Zuschlag
/// über alle Stützstellen. `None`, wenn es nirgends Geländedaten gibt.
#[must_use]
pub fn terrain_clearance(
    samples: &[CorridorSample],
    altitude: AltitudeAmsl,
) -> Option<TerrainClearance> {
    let mut closest: Option<(f64, CorridorSample)> = None;
    let mut highest: Option<(f64, CorridorSample)> = None;
    let mut without_data_m = 0.0;
    for (index, sample) in samples.iter().enumerate() {
        let Some((terrain, safe)) = sample.highest.zip(sample.safe_height()) else {
            // Die Strecke bis zur nächsten Stützstelle zählt als unbekannt.
            if let Some(next) = samples.get(index + 1) {
                without_data_m += (next.distance - sample.distance).as_m();
            }
            continue;
        };
        let clearance = (altitude - safe).as_ft();
        if closest.is_none_or(|(least, _)| clearance < least) {
            closest = Some((clearance, *sample));
        }
        if highest.is_none_or(|(top, _)| terrain.as_ft() > top) {
            highest = Some((terrain.as_ft(), *sample));
        }
    }
    let ((clearance, at), (_, highest)) = closest.zip(highest)?;
    Some(TerrainClearance {
        clearance: Distance::from_ft(clearance).unwrap_or(Distance::ZERO),
        at,
        highest,
        without_data: Distance::from_m(without_data_m).unwrap_or(Distance::ZERO),
        below_minimum: clearance < MIN_TERRAIN_CLEARANCE_FT,
    })
}
