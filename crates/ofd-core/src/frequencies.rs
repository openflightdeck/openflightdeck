//! Frequenzen in Flugreihenfolge (PLN-008) und was der Zielplatz in der
//! Zeile „Nächste Zone“ nennt.
//!
//! Aus der Route entsteht eine Liste vom Startplatz über die FIS-Sektoren,
//! jeden Luftraum, in dem jemand zu rufen ist, und die Plätze der
//! Zwischenlandungen bis zum Zielplatz, mit
//! Rufname, Frequenz, Herkunft und Strecke ab Start.
//!
//! - **Lufträume:** dieselben, die in der Zeile „Nächste Zone“ stehen, also
//!   die, vor denen die Warnungen bis Vorsicht oder Warnung gehen, dazu die
//!   FIS-Sektoren. Wen der Pilot ruft, bestimmt dieselbe Regel wie in der
//!   Warnung ([`crate::alerting::contact_for`], ALR-010).
//! - **Höhe:** Mit geplanter Flughöhe fehlen die Lufträume, die der Flug
//!   nach PLN-005 klar über- oder unterfliegt. Ohne Flughöhe stehen alle da,
//!   deren seitliche Grenze die Route kreuzt.
//! - **Flugplätze:** der Turm, sonst die Flugplatzinformation („Info“,
//!   „Radio“), jeweils die Hauptfrequenz vor den übrigen. Andere Frequenzen
//!   des Platzes stehen in den Flugplatzinfos.
//!
//! Fehlt eine Frequenz in den Daten, steht die Zeile trotzdem da und sagt
//! das; geraten wird nicht. Gegen das Luftfahrthandbuch hat die Frequenzen
//! noch niemand gehalten.

use std::sync::Arc;

use ofd_alerts::{PlannedCrossing, PlannedFit};
use ofd_navdata::{Airport, Airspace, AirspaceCrossing, AirspaceKind, FrequencyKind, Origin};
use ofd_units::Distance;

use crate::alerting::{Contact, airspace_title, contact_for};
use crate::labels;
use crate::next_zone::needs_action;
use crate::plan::PlannedWaypoint;
use crate::points::PointIndex;

/// Welche Rolle eine Zeile der Liste hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrequencyRole {
    /// Der Startplatz.
    Departure,
    /// Ein FIS-Sektor entlang der Route.
    Fis,
    /// Ein Luftraum, in dem etwas zu tun ist.
    Airspace,
    /// Der Platz einer Zwischenlandung (FLT-006).
    Stop,
    /// Der Zielplatz.
    Destination,
}

/// Eine Zeile der Liste.
#[derive(Debug, Clone, PartialEq)]
pub struct FrequencyEntry {
    /// Die Rolle.
    pub role: FrequencyRole,
    /// Bezeichnung, z.B. `EDAZ SCHOENHAGEN` oder `CTR DRESDEN`.
    pub title: String,
    /// Wen der Pilot ruft. `None`: Die Daten nennen hier keine Frequenz.
    pub contact: Option<Contact>,
    /// Strecke ab dem ersten Wegpunkt bis zum Platz oder bis zum Eintritt
    /// in den Luftraum; null, wenn die Route darin beginnt.
    pub distance: Distance,
    /// Herkunft des Flugplatzes oder Luftraums.
    pub origin: Origin,
    /// Der Luftraum, wenn die Zeile einer ist.
    pub airspace: Option<Arc<Airspace>>,
    /// Der Flugplatz, wenn die Zeile einer ist.
    pub airport: Option<Arc<Airport>>,
}

/// Bezeichnung eines Flugplatzes: Ortskennung und Name.
#[must_use]
pub fn airport_title(airport: &Airport) -> String {
    match &airport.icao {
        Some(code) => format!("{code} {}", airport.name.trim()),
        None => airport.name.trim().to_owned(),
    }
}

/// Wen der Pilot an einem Flugplatz ruft: der Turm, sonst die
/// Flugplatzinformation, jeweils die Hauptfrequenz vor den übrigen. `None`,
/// wenn die Daten weder das eine noch das andere nennen.
#[must_use]
pub fn airport_contact(airport: &Airport) -> Option<Contact> {
    [FrequencyKind::Tower, FrequencyKind::Information]
        .into_iter()
        .find_map(|kind| {
            let mut matching: Vec<_> = airport
                .frequencies
                .iter()
                .filter(|frequency| frequency.kind == kind)
                .collect();
            matching.sort_by_key(|frequency| !frequency.primary);
            matching.first().map(|frequency| Contact {
                callsign: frequency.name.clone(),
                frequency: frequency.frequency,
                kind: frequency.kind,
                airport: Some(airport.icao.clone().unwrap_or_else(|| airport.name.clone())),
                origin: airport.origin.clone(),
            })
        })
}

/// Die Pisten eines Flugplatzes in Worten, eine Zeile je Piste: beide
/// Richtungen zusammen, Belag und Länge, z.B. `07/25 Asphalt 1200 m`.
/// Geschlossene Pisten sind so bezeichnet.
#[must_use]
pub fn runway_lines(airport: &Airport) -> Vec<String> {
    // Die Quelle führt jede Richtung einzeln; zwei Richtungen mit derselben
    // Länge und demselben Belag, deren Zahlen sich um 18 unterscheiden, sind
    // eine Piste.
    let number = |designator: &str| -> Option<i32> {
        designator
            .chars()
            .take_while(char::is_ascii_digit)
            .collect::<String>()
            .parse()
            .ok()
    };
    let mut used = vec![false; airport.runways.len()];
    let mut lines = Vec::new();
    for (index, runway) in airport.runways.iter().enumerate() {
        if used.get(index).copied().unwrap_or(true) {
            continue;
        }
        let other = airport
            .runways
            .iter()
            .enumerate()
            .skip(index + 1)
            .find(|(later, candidate)| {
                !used.get(*later).copied().unwrap_or(true)
                    && candidate.length == runway.length
                    && candidate.surface == runway.surface
                    && matches!(
                        (number(&runway.designator), number(&candidate.designator)),
                        (Some(a), Some(b)) if (a - b).abs() == 18
                    )
            })
            .map(|(later, candidate)| {
                if let Some(flag) = used.get_mut(later) {
                    *flag = true;
                }
                candidate
            });
        let mut line = match other {
            Some(other) => format!("{}/{}", runway.designator, other.designator),
            None => runway.designator.clone(),
        };
        line.push(' ');
        line.push_str(labels::surface(runway.surface));
        if let Some(length) = runway.length {
            line.push_str(&format!(" {:.0} m", length.as_m()));
        }
        let status = labels::runway_status(runway.status);
        if !status.is_empty() {
            line.push_str(&format!(" ({status})"));
        }
        lines.push(line);
    }
    lines
}

/// Baut die Liste für eine Route. `altitudes` ist die Beurteilung der
/// Lufträume nach der geplanten Flughöhe, eine je Luftraum in `crossings`,
/// wenn eine Flughöhe geplant ist.
pub(crate) fn frequency_plan(
    waypoints: &[PlannedWaypoint],
    stops: &[(usize, Distance)],
    crossings: &[AirspaceCrossing],
    altitudes: Option<&[PlannedCrossing]>,
    total: Distance,
    points: &PointIndex,
) -> Vec<FrequencyEntry> {
    let field = |waypoint: Option<&PlannedWaypoint>, role, distance| {
        let airport = waypoint?.airport.as_ref()?;
        Some(FrequencyEntry {
            role,
            title: airport_title(airport),
            contact: airport_contact(airport),
            distance,
            origin: airport.origin.clone(),
            airspace: None,
            airport: Some(Arc::clone(airport)),
        })
    };
    let mut entries = Vec::new();
    entries.extend(field(
        waypoints.first(),
        FrequencyRole::Departure,
        Distance::ZERO,
    ));

    let mut zones: Vec<FrequencyEntry> = crossings
        .iter()
        .enumerate()
        .filter_map(|(index, crossing)| {
            let airspace = &crossing.airspace;
            let fis = airspace.kind == AirspaceKind::FisSector;
            if !fis && !needs_action(airspace) {
                return None;
            }
            // Was der Flug klar über- oder unterfliegt, ruft er nicht.
            let untouched = altitudes
                .and_then(|altitudes| altitudes.get(index))
                .is_some_and(|planned| {
                    matches!(
                        planned.fit,
                        PlannedFit::Below { .. } | PlannedFit::Above { .. }
                    )
                });
            if untouched {
                return None;
            }
            let entry = crossing.traversals.first()?.entry;
            Some(FrequencyEntry {
                role: if fis {
                    FrequencyRole::Fis
                } else {
                    FrequencyRole::Airspace
                },
                title: if fis {
                    // Die Sektoren heißen in der Quelle schon „FIS …“.
                    airspace.name.trim().to_owned()
                } else {
                    airspace_title(airspace)
                },
                contact: contact_for(airspace, points),
                distance: if entry.crosses_boundary {
                    entry.distance
                } else {
                    Distance::ZERO
                },
                origin: airspace.origin.clone(),
                airspace: Some(Arc::clone(airspace)),
                airport: None,
            })
        })
        .collect();
    // Die Plätze der Zwischenlandungen stehen dort, wo der Flug sie
    // erreicht; ein Luftraum, der am Platz beginnt, steht vor ihm.
    zones.extend(stops.iter().filter_map(|(index, distance)| {
        field(waypoints.get(*index), FrequencyRole::Stop, *distance)
    }));
    // In der Reihenfolge des Flugs; bei gleicher Strecke bleibt die
    // Reihenfolge der Daten.
    zones.sort_by(|a, b| a.distance.as_m().total_cmp(&b.distance.as_m()));
    entries.extend(zones);

    if waypoints.len() > 1 {
        entries.extend(field(waypoints.last(), FrequencyRole::Destination, total));
    }
    entries
}
