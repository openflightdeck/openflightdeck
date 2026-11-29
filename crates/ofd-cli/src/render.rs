//! Ergebnisse des Kerns als Text. Hier wird nur formatiert, nichts gerechnet.

use std::fmt::Write as _;

use ofd_core::labels::{airspace_class, airspace_kind};
use ofd_core::{DataStatus, RoutePlan};
use ofd_geo::{Traversal, VerticalLimit};
use ofd_navdata::{AirspaceCrossing, CalendarDate};
use ofd_units::Distance;

/// Datum in deutscher Schreibweise.
fn german(date: CalendarDate) -> String {
    format!("{:02}.{:02}.{}", date.day(), date.month(), date.year())
}

/// Zahl mit einer Nachkommastelle und Dezimalkomma.
fn one_decimal(value: f64) -> String {
    format!("{value:.1}").replace('.', ",")
}

fn nautical_miles(distance: Distance) -> String {
    one_decimal(distance.as_nm())
}

/// Fußzeile mit Herkunft und Stand der Daten. Steht unter jeder Ausgabe, die
/// Daten zeigt.
fn data_footer(text: &mut String, status: &DataStatus) {
    // In einen String zu schreiben kann nicht fehlschlagen.
    let _ = writeln!(
        text,
        "Datenpaket {} {}, gebaut am {}",
        status.region,
        status.version,
        german(status.created)
    );
    for source in &status.sources {
        let _ = writeln!(
            text,
            "  {}, Stand {}, Lizenz {}",
            source.name,
            german(source.as_of),
            source.license
        );
        let _ = writeln!(text, "  {}", source.attribution);
    }
    let _ = writeln!(text, "Entwicklungsstand. Nicht für die Navigation.");
}

/// Ausgabe von `data.describe`.
pub(crate) fn data(status: &DataStatus) -> String {
    let mut text = String::new();
    data_footer(&mut text, status);
    text
}

/// Ausgabe von `route.plan`.
pub(crate) fn route_plan(plan: &RoutePlan) -> String {
    let mut text = String::new();
    let waypoints = plan.route.waypoints();
    let names: Vec<&str> = waypoints.iter().map(|w| w.name.as_str()).collect();
    let _ = writeln!(
        text,
        "Route {}: {} NM ({} km)",
        names.join(" – "),
        nautical_miles(plan.route.total_distance()),
        one_decimal(plan.route.total_distance().as_km())
    );
    let _ = writeln!(text);
    for (index, waypoint) in waypoints.iter().enumerate() {
        let airport = plan.airports.get(index).and_then(Option::as_ref);
        match airport {
            Some(airport) => {
                let _ = writeln!(
                    text,
                    "{:>3}  {}  {}  {}",
                    index + 1,
                    waypoint.name,
                    airport.name,
                    waypoint.position
                );
            }
            None => {
                let _ = writeln!(text, "{:>3}  {}", index + 1, waypoint.name);
            }
        }
        if let Some(leg) = plan.route.legs().get(index) {
            let _ = writeln!(
                text,
                "       {:03.0}° rechtweisend, {} NM",
                leg.initial_course.as_degrees().round() % 360.0,
                nautical_miles(leg.distance)
            );
        }
    }

    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Lufträume entlang der Route: {}",
        plan.airspaces.len()
    );
    let _ = writeln!(
        text,
        "Aufgeführt ist jeder Luftraum, dessen seitliche Grenze die Route kreuzt, \
         unabhängig von der Flughöhe."
    );
    let _ = writeln!(
        text,
        "Strecken in NM ab dem ersten Wegpunkt. „Start“ und „Ziel“ heißen: Die Route \
         beginnt oder endet im Luftraum."
    );
    let _ = writeln!(text);
    for crossing in &plan.airspaces {
        airspace_lines(&mut text, crossing);
    }
    if !plan.airspaces.is_empty() {
        let _ = writeln!(text);
    }
    data_footer(&mut text, &plan.data);
    text
}

fn airspace_lines(text: &mut String, crossing: &AirspaceCrossing) {
    let airspace = &crossing.airspace;
    let vertical = airspace.shape.vertical();
    let sections: Vec<String> = crossing.traversals.iter().map(section).collect();
    let _ = writeln!(text, "{}", airspace.name);
    let _ = writeln!(
        text,
        "    {}, Klasse {}, {} bis {}",
        airspace_kind(airspace.kind),
        airspace_class(airspace.class),
        limit(vertical.lower()),
        limit(vertical.upper())
    );
    let _ = writeln!(text, "    in der Route: {}", sections.join("; "));

    let mut notes = Vec::new();
    if let Some(minimum) = airspace.lower_minimum {
        notes.push(format!("Untergrenze mindestens {}", limit(minimum)));
    }
    if let Some(maximum) = airspace.upper_maximum {
        notes.push(format!("Obergrenze höchstens {}", limit(maximum)));
    }
    if airspace.activation.by_notam {
        notes.push("aktiv nach NOTAM".to_owned());
    }
    if airspace.activation.on_request {
        notes.push("aktiv auf Anfrage".to_owned());
    }
    if airspace.activation.on_demand {
        notes.push("aktiv bei Bedarf".to_owned());
    }
    if let Some(from) = airspace.active_from {
        notes.push(format!("gültig ab {from}"));
    }
    if let Some(until) = airspace.active_until {
        notes.push(format!("gültig bis {until}"));
    }
    if !notes.is_empty() {
        let _ = writeln!(text, "    {}", notes.join(", "));
    }
    let _ = writeln!(
        text,
        "    Quelle: {}, Stand {} ({})",
        airspace.origin.source,
        german(airspace.origin.as_of),
        airspace.origin.record_id
    );
}

fn section(traversal: &Traversal) -> String {
    let entry = if traversal.entry.crosses_boundary {
        nautical_miles(traversal.entry.distance)
    } else {
        "Start".to_owned()
    };
    let exit = if traversal.exit.crosses_boundary {
        nautical_miles(traversal.exit.distance)
    } else {
        "Ziel".to_owned()
    };
    format!(
        "{entry} bis {exit} ({} NM)",
        nautical_miles(traversal.length())
    )
}

fn limit(limit: VerticalLimit) -> String {
    limit.to_string()
}
