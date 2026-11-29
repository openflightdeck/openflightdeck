//! Ergebnisse des Kerns als Text. Hier wird nur formatiert, nichts gerechnet.

use std::fmt::Write as _;

use std::time::Duration;

use ofd_core::labels::{
    airport_kind, airspace_class, airspace_kind, airspace_notes, frequency_kind, is_wide_area,
    runway_status, surface,
};
use ofd_core::{DataStatus, NavlogState, NearbyAirport, RoutePlan, SearchHit};
use ofd_flight::Navlog;
use ofd_geo::{LatLon, Traversal, VerticalLimit};
use ofd_navdata::{Airport, AirspaceCrossing, CalendarDate};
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

    match &plan.navlog {
        NavlogState::NotRequested => {}
        NavlogState::Computed(log) => navlog(&mut text, plan, log),
        NavlogState::Failed(err) => {
            let _ = writeln!(text);
            let _ = writeln!(text, "Kein Navlog: {err}");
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
    // Großräumige Gebiete (FIR, FIS- und ACC-Sektoren) stehen am Ende, wie in
    // „Was ist hier“.
    let (wide, local): (Vec<_>, Vec<_>) = plan
        .airspaces
        .iter()
        .partition(|crossing| is_wide_area(crossing.airspace.kind));
    for crossing in &local {
        airspace_lines(&mut text, crossing);
    }
    if !wide.is_empty() {
        let _ = writeln!(text);
        let _ = writeln!(text, "Großräumig:");
        for crossing in &wide {
            airspace_lines(&mut text, crossing);
        }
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

    let notes = airspace_notes(airspace);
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

/// Kurs in ganzen Grad mit drei Stellen.
fn degrees(value: f64) -> String {
    format!("{:03.0}", value.round().rem_euclid(360.0))
}

/// Zeit als `h:mm`, auf die Minute gerundet.
fn hours_minutes(time: Duration) -> String {
    let minutes = (time.as_secs_f64() / 60.0).round() as u64;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

/// Das Navlog als Tabelle, ein Leg je Zeile.
fn navlog(text: &mut String, plan: &RoutePlan, log: &Navlog) {
    let _ = writeln!(text);
    let wind = match log.wind {
        Some(wind) => format!(
            "Wind {}°/{:.0} kt (rechtweisend)",
            degrees(wind.from.as_degrees()),
            wind.speed.as_kt()
        ),
        None => "Windstille".to_owned(),
    };
    let mut head = format!(
        "Navlog: TAS {:.0} kt, {wind}",
        log.performance.true_airspeed.as_kt()
    );
    if let Some(flow) = log.performance.fuel_flow {
        let _ = write!(
            head,
            ", Verbrauch {} l/h",
            one_decimal(flow.as_liters_per_hour())
        );
    }
    let _ = writeln!(text, "{head}");
    let _ = writeln!(
        text,
        "rwK und rwSK rechtweisend, mwK und mwSK missweisend; Kurs in der Mitte des Legs; \
         ohne Deviation, Steig- und Sinkflug."
    );
    let _ = writeln!(
        text,
        "  {:<22} {:>6} {:>4} {:>4} {:>5} {:>4} {:>4} {:>5} {:>6} {:>7}",
        "Leg", "NM", "rwK", "mwK", "Luv", "rwSK", "mwSK", "GS", "Zeit", "Liter"
    );
    let names: Vec<&str> = plan
        .route
        .waypoints()
        .iter()
        .map(|w| w.name.as_str())
        .collect();
    let magnetic = |course: Option<ofd_units::MagneticCourse>| {
        course.map_or_else(|| "–".to_owned(), |course| degrees(course.as_degrees()))
    };
    for (leg, pair) in log.legs.iter().zip(names.windows(2)) {
        let title: String = pair.join(" – ").chars().take(22).collect();
        let fuel = leg
            .fuel
            .map_or_else(|| "–".to_owned(), |fuel| one_decimal(fuel.as_liters()));
        let _ = writeln!(
            text,
            "  {:<22} {:>6} {:>4} {:>4} {:>+5.0} {:>4} {:>4} {:>5.0} {:>6} {:>7}",
            title,
            nautical_miles(leg.distance),
            degrees(leg.true_course.as_degrees()),
            magnetic(leg.magnetic_course),
            // Auf ganze Grad; aus −0,3 wird 0 und nicht −0.
            leg.wind_correction_deg.round() + 0.0,
            degrees(leg.true_heading.as_degrees()),
            magnetic(leg.magnetic_heading),
            leg.ground_speed.as_kt(),
            hours_minutes(leg.time),
            fuel,
        );
    }
    let total_fuel = log
        .trip_fuel
        .map_or_else(|| "–".to_owned(), |fuel| one_decimal(fuel.as_liters()));
    let _ = writeln!(
        text,
        "  {:<22} {:>6} {:>31} {:>6} {:>7}",
        "Summe",
        nautical_miles(log.total_distance),
        "",
        hours_minutes(log.total_time),
        total_fuel,
    );
    if let (Some(reserve), Some(required)) = (log.reserve_fuel, log.required_fuel) {
        let _ = writeln!(
            text,
            "Kraftstoff: Route {total_fuel} l, Reserve für {} min {} l, zusammen {} l. \
             Rollen, Steigflug und Ausweichplatz sind nicht enthalten.",
            (log.performance.reserve.as_secs_f64() / 60.0).round(),
            one_decimal(reserve.as_liters()),
            one_decimal(required.as_liters()),
        );
    }
}

/// Ausgabe von `search`.
pub(crate) fn found(hits: &[SearchHit], status: &DataStatus) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "Treffer: {}", hits.len());
    for hit in hits {
        let point = &hit.point;
        let origin = point.origin();
        let _ = writeln!(
            text,
            "{}  {}  {}",
            point.label(),
            point.description(),
            point.position()
        );
        let _ = writeln!(
            text,
            "    Quelle: {}, Stand {} ({})",
            origin.source,
            german(origin.as_of),
            origin.record_id
        );
    }
    let _ = writeln!(text);
    data_footer(&mut text, status);
    text
}

/// Die längste Piste eines Platzes als kurzer Text.
fn longest_runway(airport: &Airport) -> Option<String> {
    let runway = airport
        .runways
        .iter()
        .filter(|runway| runway.length.is_some())
        .max_by(|a, b| {
            let length = |r: &&ofd_navdata::Runway| r.length.map_or(0.0, Distance::as_m);
            length(a).total_cmp(&length(b))
        })?;
    Some(format!(
        "{:.0} m {}",
        runway.length?.as_m(),
        surface(runway.surface)
    ))
}

/// Ausgabe von `nearest`.
pub(crate) fn nearest(airports: &[NearbyAirport], from: LatLon, status: &DataStatus) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "Nächste Flugplätze zu {from}:");
    let _ = writeln!(
        text,
        "Ohne geschlossene Plätze, Hubschrauberlandeplätze und Wasserflugplätze. \
         Peilung rechtweisend."
    );
    for entry in airports {
        let airport = &entry.airport;
        let mut line = format!(
            "{:>6} NM  {}°  {}",
            nautical_miles(entry.distance),
            degrees(entry.bearing.as_degrees()),
            [airport.icao.as_deref(), Some(airport.name.as_str())]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" "),
        );
        let _ = write!(line, ", {}", airport_kind(airport.kind));
        if let Some(runway) = longest_runway(airport) {
            let _ = write!(line, ", {runway}");
        }
        let _ = writeln!(text, "{line}");
    }
    let _ = writeln!(text);
    data_footer(&mut text, status);
    text
}

/// Ausgabe von `airport`.
pub(crate) fn airport(airport: &Airport, status: &DataStatus) -> String {
    let mut text = String::new();
    let _ = writeln!(
        text,
        "{}",
        [airport.icao.as_deref(), Some(airport.name.as_str())]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("  ")
    );
    let mut facts = vec![airport_kind(airport.kind).to_owned()];
    if let Some(elevation) = airport.elevation {
        facts.push(format!(
            "Platzhöhe {:.0} ft ({:.0} m)",
            elevation.as_ft(),
            elevation.as_m()
        ));
    }
    if airport.ppr {
        facts.push("PPR".to_owned());
    }
    if airport.private_use {
        facts.push("Privatplatz".to_owned());
    }
    let _ = writeln!(text, "{}", facts.join(", "));
    let _ = writeln!(text, "{}", airport.position);

    let _ = writeln!(text);
    let _ = writeln!(text, "Pisten: {}", airport.runways.len());
    for runway in &airport.runways {
        let mut line = format!("  {:<4}", runway.designator);
        if let Some(heading) = runway.true_heading {
            let _ = write!(line, " {}° rechtweisend", degrees(heading.as_degrees()));
        }
        match (runway.length, runway.width) {
            (Some(length), Some(width)) => {
                let _ = write!(line, ", {:.0} × {:.0} m", length.as_m(), width.as_m());
            }
            (Some(length), None) => {
                let _ = write!(line, ", {:.0} m", length.as_m());
            }
            _ => {}
        }
        let _ = write!(line, ", {}", surface(runway.surface));
        let state = runway_status(runway.status);
        if !state.is_empty() {
            let _ = write!(line, ", {state}");
        }
        let _ = writeln!(text, "{line}");
    }

    let _ = writeln!(text);
    let _ = writeln!(text, "Frequenzen: {}", airport.frequencies.len());
    for frequency in &airport.frequencies {
        let _ = writeln!(
            text,
            "  {}  {}  {}{}",
            frequency.frequency,
            frequency_kind(frequency.kind),
            frequency.name,
            if frequency.primary {
                "  (Hauptfrequenz)"
            } else {
                ""
            }
        );
    }
    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Platzrunde: nicht in den Daten. Maßgeblich sind AIP und Sichtanflugkarte."
    );
    let _ = writeln!(
        text,
        "Quelle: {}, Stand {} ({})",
        airport.origin.source,
        german(airport.origin.as_of),
        airport.origin.record_id
    );
    let _ = writeln!(text);
    data_footer(&mut text, status);
    text
}
