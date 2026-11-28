//! Prüfungen über einen ganzen Datenbestand. Was hier auffällt, stoppt die
//! Veröffentlichung (NAV-004).
//!
//! Der Import meldet bereits offene Polygone, unbrauchbare Geometrien und
//! widersprüchliche Höhengrenzen an einzelnen Datensätzen. Hier kommen die
//! Prüfungen dazu, die den ganzen Bestand brauchen: doppelte Objekte und
//! Höhen außerhalb dessen, was vorkommen kann.

use std::collections::HashMap;
use std::hash::Hash;

use ofd_geo::{LatLon, VerticalLimit};
use ofd_units::AltitudeAmsl;

use crate::{Issue, IssueKind, NavData, Origin, Severity};

/// Grenzen, außerhalb derer eine Höhe als unplausibel gilt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CheckLimits {
    /// Tiefste plausible Höhe über dem Meer in Fuß. Das Tote Meer liegt bei
    /// rund −1400 ft.
    pub min_amsl_ft: f64,
    /// Höchste plausible Höhe einer Luftraumgrenze in Fuß (FL660).
    pub max_airspace_ft: f64,
    /// Höchste plausible Geländehöhe eines Flugplatzes, einer Funkanlage oder
    /// eines Hindernisfußes in Fuß (rund 6000 m).
    pub max_ground_ft: f64,
    /// Höchstes plausibles Hindernis über Grund in Fuß (rund 1000 m; das
    /// höchste Bauwerk der Welt misst 828 m).
    pub max_obstacle_height_ft: f64,
}

impl Default for CheckLimits {
    fn default() -> Self {
        Self {
            min_amsl_ft: -1500.0,
            max_airspace_ft: 66_000.0,
            max_ground_ft: 19_700.0,
            max_obstacle_height_ft: 3300.0,
        }
    }
}

/// Prüft den Bestand und liefert alle Mängel. Jeder davon blockiert.
#[must_use]
pub fn check(data: &NavData, limits: &CheckLimits) -> Vec<Issue> {
    let mut issues = Vec::new();
    duplicates(data, &mut issues);
    altitudes(data, limits, &mut issues);
    issues
}

fn blocking(kind: IssueKind, origin: &Origin, name: &str, detail: String) -> Issue {
    Issue {
        severity: Severity::Blocking,
        kind,
        source: origin.source,
        record_id: origin.record_id.clone(),
        name: name.to_owned(),
        detail,
    }
}

/// Position auf rund einen Meter gerundet, als Schlüssel für Vergleiche.
fn rounded(position: LatLon) -> (i64, i64) {
    // Breite und Länge sind auf ±90 und ±180 begrenzt, die Umwandlung passt.
    (
        (position.lat() * 1e5).round() as i64,
        (position.lon() * 1e5).round() as i64,
    )
}

/// Meldet jeden Eintrag, dessen Schlüssel schon einmal vorkam.
fn report_repeats<'a, K, I>(entries: I, what: &str, issues: &mut Vec<Issue>)
where
    K: Hash + Eq,
    I: Iterator<Item = (K, &'a Origin, &'a str)>,
{
    let mut seen: HashMap<K, &'a Origin> = HashMap::new();
    for (key, origin, name) in entries {
        if let Some(first) = seen.get(&key) {
            issues.push(blocking(
                IssueKind::Duplicate,
                origin,
                name,
                format!("{what} doppelt, schon vorhanden als {}", first.record_id),
            ));
        } else {
            seen.insert(key, origin);
        }
    }
}

fn duplicates(data: &NavData, issues: &mut Vec<Issue>) {
    // Dieselbe Kennung derselben Quelle darf je Objektart nur einmal vorkommen.
    let by_id = |origin: &Origin| (origin.source, origin.record_id.clone());
    report_repeats(
        data.airspaces
            .iter()
            .map(|a| (by_id(&a.origin), &a.origin, a.name.as_str())),
        "Kennung",
        issues,
    );
    report_repeats(
        data.airports
            .iter()
            .map(|a| (by_id(&a.origin), &a.origin, a.name.as_str())),
        "Kennung",
        issues,
    );
    report_repeats(
        data.navaids
            .iter()
            .map(|n| (by_id(&n.origin), &n.origin, n.name.as_str())),
        "Kennung",
        issues,
    );
    report_repeats(
        data.obstacles
            .iter()
            .map(|o| (by_id(&o.origin), &o.origin, o.name.as_deref().unwrap_or(""))),
        "Kennung",
        issues,
    );
    report_repeats(
        data.reporting_points
            .iter()
            .map(|p| (by_id(&p.origin), &p.origin, p.name.as_str())),
        "Kennung",
        issues,
    );

    // Inhaltlich gleiche Objekte unter verschiedenen Kennungen.
    report_repeats(
        data.airspaces.iter().map(|a| {
            let corners: Vec<(i64, i64)> = a.shape.corners().iter().map(|c| rounded(*c)).collect();
            let key = (
                a.name.clone(),
                a.kind,
                a.class,
                a.shape.vertical().to_string(),
                corners,
            );
            (key, &a.origin, a.name.as_str())
        }),
        "Luftraum",
        issues,
    );
    report_repeats(
        data.airports
            .iter()
            .filter_map(|a| Some((a.icao.clone()?, &a.origin, a.name.as_str()))),
        "ICAO-Kennung",
        issues,
    );
    report_repeats(
        data.navaids.iter().map(|n| {
            (
                (n.identifier.clone(), n.kind, rounded(n.position)),
                &n.origin,
                n.name.as_str(),
            )
        }),
        "Navaid",
        issues,
    );
    report_repeats(
        data.obstacles.iter().map(|o| {
            // Höhe auf ganze Fuß; der Bereich ist durch die Typen endlich.
            let height = o.height.map(|height| height.as_ft().round() as i64);
            let key = (rounded(o.position), height);
            (key, &o.origin, o.name.as_deref().unwrap_or(""))
        }),
        "Hindernis",
        issues,
    );
    report_repeats(
        data.reporting_points.iter().map(|p| {
            (
                (p.name.clone(), rounded(p.position)),
                &p.origin,
                p.name.as_str(),
            )
        }),
        "Meldepunkt",
        issues,
    );
}

fn altitudes(data: &NavData, limits: &CheckLimits, issues: &mut Vec<Issue>) {
    let ground_ok = |altitude: AltitudeAmsl| {
        (limits.min_amsl_ft..=limits.max_ground_ft).contains(&altitude.as_ft())
    };

    for airspace in &data.airspaces {
        let vertical = airspace.shape.vertical();
        let all = [
            Some(vertical.lower()),
            Some(vertical.upper()),
            airspace.lower_minimum,
            airspace.upper_maximum,
        ];
        for limit in all.into_iter().flatten() {
            let plausible = match limit {
                VerticalLimit::Ground | VerticalLimit::Unlimited => true,
                VerticalLimit::Agl(height) => {
                    (0.0..=limits.max_airspace_ft).contains(&height.as_ft())
                }
                VerticalLimit::Amsl(altitude) => {
                    (limits.min_amsl_ft..=limits.max_airspace_ft).contains(&altitude.as_ft())
                }
                VerticalLimit::FlightLevel(level) => {
                    (0.0..=limits.max_airspace_ft).contains(&level.as_pressure_altitude_ft())
                }
            };
            if !plausible {
                issues.push(blocking(
                    IssueKind::ImplausibleAltitude,
                    &airspace.origin,
                    &airspace.name,
                    format!("Grenze {limit} ist nicht plausibel"),
                ));
            }
        }
    }

    for airport in &data.airports {
        if let Some(elevation) = airport.elevation
            && !ground_ok(elevation)
        {
            issues.push(blocking(
                IssueKind::ImplausibleAltitude,
                &airport.origin,
                &airport.name,
                format!("Platzhöhe {elevation} ist nicht plausibel"),
            ));
        }
    }
    for navaid in &data.navaids {
        if let Some(elevation) = navaid.elevation
            && !ground_ok(elevation)
        {
            issues.push(blocking(
                IssueKind::ImplausibleAltitude,
                &navaid.origin,
                &navaid.name,
                format!("Höhe {elevation} ist nicht plausibel"),
            ));
        }
    }
    for obstacle in &data.obstacles {
        let name = obstacle.name.as_deref().unwrap_or("");
        if !ground_ok(obstacle.base_elevation) {
            issues.push(blocking(
                IssueKind::ImplausibleAltitude,
                &obstacle.origin,
                name,
                format!(
                    "Geländehöhe {} ist nicht plausibel",
                    obstacle.base_elevation
                ),
            ));
        }
        if let Some(height) = obstacle.height {
            let feet = height.as_ft();
            if feet <= 0.0 || feet > limits.max_obstacle_height_ft {
                issues.push(blocking(
                    IssueKind::ImplausibleAltitude,
                    &obstacle.origin,
                    name,
                    format!("Hindernishöhe {height} ist nicht plausibel"),
                ));
            }
        }
    }
}
