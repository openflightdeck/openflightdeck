//! Das Vertikalprofil für die Anzeige: Gelände, Lufträume mit ihren Grenzen
//! über dem Meer, Flughöhe und Wegpunkte entlang einer Linie.
//!
//! Am Boden ist die Linie die ganze Route. Im Flug beginnt sie an der
//! eigenen Position und führt entlang der Route, ohne Route entlang des
//! Kurses über Grund.

use std::sync::Arc;

use ofd_alerts::{
    AlertLevel, AltitudePlan, CorridorSample, PlannedCrossing, TerrainClearance, highest_level,
    terrain_clearance,
};
use ofd_geo::{VerticalBounds, VerticalDatum, VerticalLimit};
use ofd_navdata::{Airspace, AirspaceCrossing, CalendarDate, UtcTime};
use ofd_units::{AltitudeAmsl, Distance, Qnh};

use crate::alerting::airspace_title;
use crate::state::DataStatus;
use crate::time::Clock;

/// Kleinste und größte Zahl von Spalten eines Profils.
pub const PROFILE_COLUMNS: std::ops::RangeInclusive<usize> = 20..=600;

/// So weit reicht das Profil im Flug höchstens, wenn nichts anderes verlangt
/// ist.
pub const DEFAULT_REACH_NM: f64 = 30.0;

/// Kürzeste und längste Strecke, die das Profil im Flug zeigt, in Seemeilen.
pub const REACH_NM: std::ops::RangeInclusive<f64> = 5.0..=200.0;

/// Parameter von `profile.describe`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileRequest {
    /// Jetzt, für die eigene Position und befristete Lufträume.
    pub clock: Clock,
    /// Zahl der Spalten, in die das Gelände zusammengefasst wird: so viele,
    /// wie die Anzeige breit ist. Der Kern hält sie in [`PROFILE_COLUMNS`].
    pub columns: usize,
    /// Wie weit das Profil im Flug vorausreicht. Der Kern hält den Wert in
    /// [`REACH_NM`].
    pub reach: Distance,
    /// Die ganze Route zeigen, auch im Flug.
    pub whole_route: bool,
}

/// Entlang welcher Linie das Profil gezeichnet ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProfileKind {
    /// Die ganze Route vom ersten bis zum letzten Wegpunkt.
    Route,
    /// Von der eigenen Position entlang der Route.
    RouteAhead,
    /// Von der eigenen Position entlang des Kurses über Grund.
    TrackAhead,
}

/// Eine Spalte des Geländes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileColumn {
    /// Anfang der Spalte, Strecke ab dem Beginn des Profils.
    pub from: Distance,
    /// Ende der Spalte.
    pub to: Distance,
    /// Höchstes Gelände in der Spalte im Streifen um die Linie; `None` ohne
    /// Geländedaten.
    pub terrain: Option<AltitudeAmsl>,
    /// Dasselbe mit dem Zuschlag für zu niedrige Gipfel im Höhenmodell.
    pub safe: Option<AltitudeAmsl>,
}

/// Ein Stück eines Luftraums im Profil: ein Rechteck aus Strecke und Höhe.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileBox {
    /// Anfang, Strecke ab dem Beginn des Profils.
    pub from: Distance,
    /// Ende.
    pub to: Distance,
    /// Untergrenze über dem Meer; `None` heißt ab dem Boden.
    pub lower: Option<AltitudeAmsl>,
    /// Obergrenze über dem Meer; `None` heißt unbegrenzt.
    pub upper: Option<AltitudeAmsl>,
}

/// Ein Luftraum im Profil.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileAirspace {
    /// Der Luftraum mit Grenzen wie veröffentlicht und Herkunft.
    pub airspace: Arc<Airspace>,
    /// Bezeichnung wie in den Warnungen.
    pub title: String,
    /// Die höchste Stufe, die eine Warnung vor ihm erreichen kann. Danach
    /// richtet sich, wie kräftig er gezeichnet wird.
    pub level: AlertLevel,
    /// Seine Flächen im Profil. Bei Grenzen über Grund eine je Spalte, weil
    /// die Grenze dem Gelände folgt.
    pub boxes: Vec<ProfileBox>,
    /// Wie die geplante Flughöhe zu ihm liegt; nur beim Profil der ganzen
    /// Route mit geplanter Flughöhe.
    pub planned: Option<PlannedCrossing>,
}

/// Ein Wegpunkt im Profil.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileWaypoint {
    /// Bezeichnung.
    pub name: String,
    /// Strecke ab dem Beginn des Profils.
    pub distance: Distance,
}

/// Woher die Geländedaten des Profils stammen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TerrainSource {
    /// Name der Quelle.
    pub name: String,
    /// Datenstand.
    pub as_of: CalendarDate,
}

/// Das Vertikalprofil (PRF-001, PRF-002).
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    /// Entlang welcher Linie.
    pub kind: ProfileKind,
    /// Länge der Linie.
    pub length: Distance,
    /// Das Gelände, zusammengefasst in gleich breite Spalten. Leer, wenn
    /// kein Geländepaket geladen ist.
    pub terrain: Vec<ProfileColumn>,
    /// Die Lufträume, vor denen gewarnt werden kann, in der Reihenfolge des
    /// ersten Eintritts.
    pub airspaces: Vec<ProfileAirspace>,
    /// Die Wegpunkte auf der Linie.
    pub waypoints: Vec<ProfileWaypoint>,
    /// Die eigene Höhe aus dem Satellitenempfänger am Beginn der Linie, bei
    /// einem Profil im Flug.
    pub own_altitude: Option<AltitudeAmsl>,
    /// Die geplante Reiseflughöhe.
    pub cruise: Option<AltitudeAmsl>,
    /// Die tiefste Höhe, in der das Flugzeug entlang der ganzen Route sein
    /// kann (flachster Steig- und Sinkflug), als Linienzug. Leer ohne
    /// geplante Flughöhe und im Flug.
    pub lowest: Vec<(Distance, AltitudeAmsl)>,
    /// Der geplante Höhenverlauf mit Steig- und Sinkflug aus dem
    /// Flugzeugprofil (ACFT-002), als Linienzug. Leer, wenn das Flugzeug
    /// keine Steig- oder Sinkrate nennt, ohne Navlog und im Flug.
    pub planned_altitude: Vec<(Distance, AltitudeAmsl)>,
    /// Der geringste Abstand zum Gelände samt Zuschlag: im Flug von der
    /// eigenen Höhe aus, sonst von der geplanten Flughöhe.
    pub clearance: Option<TerrainClearance>,
    /// Quelle der Geländedaten.
    pub terrain_source: Option<TerrainSource>,
    /// Das QNH, mit dem Flugflächen umgerechnet sind.
    pub qnh: Option<Qnh>,
    /// Ob Grenzen als Flugfläche mit 1013 hPa gezeichnet sind, weil kein QNH
    /// gesetzt ist. Die Anzeige muss das sagen.
    pub flight_levels_at_standard: bool,
    /// Ob Lufträume mit Grenzen über Grund fehlen oder Lücken haben, weil
    /// dort keine Geländedaten vorliegen.
    pub ground_limits_incomplete: bool,
    /// Höhe, bis zu der die Anzeige sinnvoll zeichnet: über Flughöhe und
    /// Gelände, auf 1000 ft gerundet.
    pub top: AltitudeAmsl,
    /// Aus welchen Navigationsdaten die Lufträume stammen.
    pub data: DataStatus,
}

/// Was zum Bau eines Profils gebraucht wird.
pub(crate) struct ProfileParts<'a> {
    pub kind: ProfileKind,
    pub length: Distance,
    pub samples: Option<&'a [CorridorSample]>,
    pub crossings: &'a [AirspaceCrossing],
    pub planned: Option<&'a [PlannedCrossing]>,
    pub waypoints: Vec<ProfileWaypoint>,
    pub own_altitude: Option<AltitudeAmsl>,
    pub cruise: Option<AltitudeAmsl>,
    pub altitude_plan: Option<AltitudePlan>,
    pub planned_altitude: Vec<(Distance, AltitudeAmsl)>,
    pub terrain_source: Option<TerrainSource>,
    pub qnh: Option<Qnh>,
    pub utc: UtcTime,
    pub columns: usize,
    pub data: DataStatus,
}

fn has_flight_level(bounds: VerticalBounds) -> bool {
    matches!(bounds.lower(), VerticalLimit::FlightLevel(_))
        || matches!(bounds.upper(), VerticalLimit::FlightLevel(_))
}

fn has_ground_limit(bounds: VerticalBounds) -> bool {
    matches!(bounds.lower(), VerticalLimit::Agl(_))
        || matches!(bounds.upper(), VerticalLimit::Agl(_))
}

/// Baut das Profil aus Gelände und Lufträumen entlang einer Linie.
pub(crate) fn build(parts: ProfileParts<'_>) -> Profile {
    let length_m = parts.length.as_m().max(1.0);
    let count = parts
        .columns
        .clamp(*PROFILE_COLUMNS.start(), *PROFILE_COLUMNS.end());
    let width_m = length_m / count as f64;
    let at = |meters: f64| Distance::from_m(meters).unwrap_or(Distance::ZERO);

    // Gelände: je Spalte das Höchste, was eine Stützstelle darin nennt.
    let mut heights: Vec<(Option<f64>, Option<f64>)> = vec![(None, None); count];
    for sample in parts.samples.unwrap_or(&[]) {
        // Der Wert ist nicht negativ und durch die Länge begrenzt.
        let index = ((sample.distance.as_m() / width_m).floor() as usize).min(count - 1);
        let Some(slot) = heights.get_mut(index) else {
            continue;
        };
        let raise = |current: Option<f64>, value: Option<AltitudeAmsl>| match (current, value) {
            (Some(current), Some(value)) => Some(current.max(value.as_ft())),
            (None, Some(value)) => Some(value.as_ft()),
            (current, None) => current,
        };
        slot.0 = raise(slot.0, sample.highest);
        slot.1 = raise(slot.1, sample.safe_height());
    }
    // Ist eine Spalte schmaler als der Abstand der Stützstellen, fällt keine
    // hinein. Sie bekommt das Höhere der beiden Stützstellen links und rechts
    // von ihrer Mitte; eine Lücke gäbe es sonst, wo Daten vorliegen.
    if let Some(samples) = parts.samples {
        let mut hit = vec![false; count];
        for sample in samples {
            let index = ((sample.distance.as_m() / width_m).floor() as usize).min(count - 1);
            if let Some(slot) = hit.get_mut(index) {
                *slot = true;
            }
        }
        for (index, slot) in heights.iter_mut().enumerate() {
            if hit.get(index).copied().unwrap_or(true) {
                continue;
            }
            let middle = at((index as f64 + 0.5) * width_m);
            let after = samples.partition_point(|sample| sample.distance < middle);
            let around = [after.checked_sub(1), Some(after)];
            let near = |pick: fn(&CorridorSample) -> Option<AltitudeAmsl>| {
                around
                    .iter()
                    .flatten()
                    .filter_map(|position| samples.get(*position))
                    .filter_map(pick)
                    .map(AltitudeAmsl::as_ft)
                    .reduce(f64::max)
            };
            *slot = (
                near(|sample| sample.highest),
                near(CorridorSample::safe_height),
            );
        }
    }
    let feet = |value: Option<f64>| value.and_then(|feet| AltitudeAmsl::from_ft(feet).ok());
    let terrain: Vec<ProfileColumn> = if parts.samples.is_some() {
        heights
            .iter()
            .enumerate()
            .map(|(index, (highest, safe))| ProfileColumn {
                from: at(index as f64 * width_m),
                to: at((index + 1) as f64 * width_m),
                terrain: feet(*highest),
                safe: feet(*safe),
            })
            .collect()
    } else {
        Vec::new()
    };

    let mut flight_levels_at_standard = false;
    let mut ground_limits_incomplete = false;
    let mut airspaces = Vec::new();
    for (index, crossing) in parts.crossings.iter().enumerate() {
        let airspace = &crossing.airspace;
        let Some(level) = highest_level(airspace) else {
            continue;
        };
        if !airspace.is_valid_at(parts.utc) {
            continue;
        }
        let bounds = airspace.shape.vertical();
        if parts.qnh.is_none() && has_flight_level(bounds) {
            flight_levels_at_standard = true;
        }
        let qnh = parts.qnh.unwrap_or(Qnh::STANDARD);
        let follows_ground = has_ground_limit(bounds);
        let mut boxes = Vec::new();
        for traversal in &crossing.traversals {
            let from_m = traversal.entry.distance.as_m().clamp(0.0, length_m);
            let to_m = traversal.exit.distance.as_m().clamp(0.0, length_m);
            if to_m <= from_m {
                continue;
            }
            if !follows_ground {
                let datum = VerticalDatum {
                    qnh,
                    terrain_elevation: None,
                };
                if let Ok(resolved) = bounds.resolve(&datum)
                    && !resolved.is_empty()
                {
                    boxes.push(ProfileBox {
                        from: at(from_m),
                        to: at(to_m),
                        lower: resolved.lower,
                        upper: resolved.upper,
                    });
                }
                continue;
            }
            // Die Grenze folgt dem Gelände: eine Fläche je Spalte.
            let first = (from_m / width_m).floor() as usize;
            let last = ((to_m / width_m).ceil() as usize).min(count);
            for column in first..last {
                let ground = heights.get(column).and_then(|(highest, _)| feet(*highest));
                let Some(ground) = ground else {
                    ground_limits_incomplete = true;
                    continue;
                };
                let datum = VerticalDatum {
                    qnh,
                    terrain_elevation: Some(ground),
                };
                let Ok(resolved) = bounds.resolve(&datum) else {
                    continue;
                };
                if resolved.is_empty() {
                    continue;
                }
                boxes.push(ProfileBox {
                    from: at((column as f64 * width_m).max(from_m)),
                    to: at(((column + 1) as f64 * width_m).min(to_m)),
                    lower: resolved.lower,
                    upper: resolved.upper,
                });
            }
        }
        if boxes.is_empty() {
            continue;
        }
        airspaces.push(ProfileAirspace {
            title: airspace_title(airspace),
            airspace: Arc::clone(airspace),
            level,
            boxes,
            planned: parts
                .planned
                .and_then(|planned| planned.get(index))
                .copied(),
        });
    }

    let reference = parts.own_altitude.or(parts.cruise);
    let clearance = parts
        .samples
        .zip(reference)
        .and_then(|(samples, altitude)| terrain_clearance(samples, altitude));

    // Der Linienzug der tiefsten möglichen Höhe: an den Enden und dort, wo
    // der flachste Steig- oder Sinkflug die Reiseflughöhe erreicht.
    let lowest = parts.altitude_plan.map_or_else(Vec::new, |plan| {
        let mut points = Vec::new();
        let steps = 200.0_f64;
        let mut step = 0.0;
        while step <= steps {
            let distance = at(length_m * step / steps);
            points.push((distance, plan.lowest_at(distance)));
            step += 1.0;
        }
        // Stücke auf einer Geraden zusammenfassen.
        let mut line: Vec<(Distance, AltitudeAmsl)> = Vec::new();
        for point in points {
            if let [.., before, last] = line.as_slice() {
                let run = (last.0 - before.0).as_m();
                let next = (point.0 - last.0).as_m();
                let straight = run > 0.0
                    && next > 0.0
                    && (((last.1 - before.1).as_ft() / run) - ((point.1 - last.1).as_ft() / next))
                        .abs()
                        < 1e-9;
                if straight {
                    line.pop();
                }
            }
            line.push(point);
        }
        line
    });

    let highest_terrain = heights
        .iter()
        .filter_map(|(_, safe)| *safe)
        .fold(0.0, f64::max);
    let flown = [parts.own_altitude, parts.cruise]
        .iter()
        .flatten()
        .map(|altitude| altitude.as_ft())
        .fold(0.0, f64::max);
    let top = ((flown + 1500.0).max(highest_terrain + 1000.0).max(3000.0) / 1000.0).ceil() * 1000.0;

    Profile {
        kind: parts.kind,
        length: parts.length,
        terrain,
        airspaces,
        waypoints: parts.waypoints,
        own_altitude: parts.own_altitude,
        cruise: parts.cruise,
        lowest,
        planned_altitude: parts.planned_altitude,
        clearance,
        terrain_source: parts.terrain_source,
        qnh: parts.qnh,
        flight_levels_at_standard,
        ground_limits_incomplete,
        top: AltitudeAmsl::from_ft(top).unwrap_or(AltitudeAmsl::SEA_LEVEL),
        data: parts.data,
    }
}
