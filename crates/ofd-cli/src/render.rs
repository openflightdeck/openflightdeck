//! Ergebnisse des Kerns als Text. Hier wird nur formatiert, nichts gerechnet.

use std::fmt::Write as _;

use std::time::Duration;

use ofd_alerts::{
    MIN_TERRAIN_CLEARANCE_FT, PlannedCrossing, PlannedFit, QNH_HIGH_HPA, QNH_LOW_HPA,
    SHALLOWEST_GRADIENT_FT_PER_NM,
};
use ofd_core::alerting::level_label;
use ofd_core::daylight::clock_text;
use ofd_core::labels::{
    airport_kind, airspace_class, airspace_frequencies, airspace_kind, airspace_notes,
    frequency_kind, is_wide_area, runway_status, surface,
};
use ofd_core::next_zone::contact_line;
use ofd_core::{
    AlertDisplay, Briefing, DataStatus, DisplayState, FlightReport, FrequencyRole, FuelState,
    NavlogState, NearbyAirport, NextZone, RoutePlan, SearchHit,
};
use ofd_flight::{FuelAtWaypoint, FuelVerdict, Navlog};
use ofd_geo::{LatLon, Traversal, VerticalLimit};
use ofd_navdata::{Airport, AirspaceCrossing, CalendarDate};
use ofd_units::{AltitudeAmsl, Distance, Qnh, Speed};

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

    fuel_lines(&mut text, plan);
    daylight_lines(&mut text, plan);
    terrain_lines(&mut text, plan);
    match (&plan.altitudes, plan.cruise) {
        (Some(altitudes), Some(cruise)) => by_altitude(&mut text, plan, altitudes, cruise),
        _ => all_airspaces(&mut text, plan),
    }
    frequency_lines(&mut text, plan);
    if !plan.airspaces.is_empty() || !plan.frequencies.is_empty() {
        let _ = writeln!(text);
    }
    data_footer(&mut text, &plan.data);
    text
}

/// Das Urteil zum Kraftstoff (FUEL-001), wenn es eines gibt oder die
/// Angabe nicht zum Flugzeug passt.
fn fuel_lines(text: &mut String, plan: &RoutePlan) {
    let liters = |volume: ofd_flight::FuelVolume| one_decimal(volume.as_liters());
    match &plan.fuel {
        // Ohne Navlog oder ohne Verbrauch steht schon oben nichts zum
        // Kraftstoff; fehlt nur die Menge, sagt das eine Zeile.
        FuelState::NotAssessed(gap) => {
            if plan
                .navlog
                .computed()
                .is_some_and(|log| log.trip_fuel.is_some())
            {
                let _ = writeln!(text, "Kraftstoff nicht beurteilt: {gap}.");
            }
        }
        FuelState::Rejected(err) => {
            let _ = writeln!(text, "Kraftstoff nicht beurteilt: {err}.");
        }
        FuelState::Assessed(fuel) => {
            let on_board = if fuel.assumed_full {
                format!(
                    "{} l (voller Tank angenommen, nichts angegeben)",
                    liters(fuel.on_board)
                )
            } else {
                format!("{} l", liters(fuel.on_board))
            };
            let verdict = match fuel.verdict {
                FuelVerdict::Sufficient => "reicht".to_owned(),
                FuelVerdict::IntoReserve { taken } => format!(
                    "reicht nur mit Griff in die Reserve ({} l davon gebraucht)",
                    liters(taken)
                ),
                FuelVerdict::Insufficient { missing } => format!(
                    "reicht nicht: Bis zum Ziel fehlen {} l, mit Reserve {} l",
                    liters(missing),
                    liters(fuel.short_of_reserve)
                ),
            };
            let _ = writeln!(text, "An Bord {on_board}: {verdict}.");
            let _ = writeln!(
                text,
                "Rest bei der Landung {} l, das sind {} h im Reiseflug. Gerechnet, nicht gemessen.",
                liters(fuel.at_landing),
                hours_minutes(fuel.time_at_landing)
            );
            let names = plan.route.waypoints().iter().map(|w| w.name.as_str());
            let rest: Vec<String> = names
                .zip(&fuel.at_waypoints)
                .map(|(name, at)| match at {
                    FuelAtWaypoint::Left(left) => format!("{name} {} l", liters(*left)),
                    FuelAtWaypoint::Short(short) => {
                        format!("{name} leer, es fehlen {} l", liters(*short))
                    }
                })
                .collect();
            let _ = writeln!(text, "Rest an den Wegpunkten: {}.", rest.join(", "));
        }
    }
}

/// Ankunft und Tageslicht (PLN-007), wenn eine Abflugzeit angegeben ist.
fn daylight_lines(text: &mut String, plan: &RoutePlan) {
    let Some(daylight) = &plan.daylight else {
        return;
    };
    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Abflug {}. {}.",
        clock_text(daylight.departure, None),
        daylight.summary(None)
    );
    if let Some(dusk) = daylight.civil_dusk {
        let _ = writeln!(
            text,
            "Ende der bürgerlichen Dämmerung am Ziel {}.",
            clock_text(dusk, None)
        );
    }
    for notice in daylight.notices(None) {
        let _ = writeln!(text, "Hinweis: {notice}.");
    }
}

/// Die Frequenzen in Flugreihenfolge (PLN-008).
fn frequency_lines(text: &mut String, plan: &RoutePlan) {
    if plan.frequencies.is_empty() {
        return;
    }
    let _ = writeln!(text);
    let _ = writeln!(text, "Frequenzen in Flugreihenfolge:");
    for entry in &plan.frequencies {
        let role = match entry.role {
            FrequencyRole::Departure => "Start",
            FrequencyRole::Fis => "FIS",
            FrequencyRole::Airspace => "Zone",
            FrequencyRole::Destination => "Ziel",
        };
        let contact = match &entry.contact {
            Some(contact) => {
                let mut line = contact_line(contact);
                if let Some(airport) = &contact.airport
                    && entry.airport.is_none()
                {
                    let _ = write!(line, " (vom Flugplatz {airport})");
                }
                let _ = write!(
                    line,
                    "; {}, Stand {}",
                    contact.origin.source,
                    german(contact.origin.as_of)
                );
                line
            }
            None => "Frequenz nicht in den Daten".to_owned(),
        };
        let _ = writeln!(
            text,
            "  {:>5} NM  {:<5} {}: {}",
            nautical_miles(entry.distance),
            role,
            entry.title,
            contact
        );
    }
    let _ = writeln!(
        text,
        "Strecken in NM ab dem ersten Wegpunkt. Gegen das Luftfahrthandbuch sind die \
         Frequenzen nicht geprüft."
    );
}

/// Ausgabe von `flight.briefing`: die Liste „Bereit zum Flug“ (BRF-001).
pub(crate) fn briefing(
    briefing: &Briefing,
    plan: Option<&RoutePlan>,
    status: Option<&DataStatus>,
) -> String {
    let mut text = String::new();
    if let Some(plan) = plan {
        let names: Vec<&str> = plan
            .route
            .waypoints()
            .iter()
            .map(|w| w.name.as_str())
            .collect();
        let _ = writeln!(
            text,
            "Bereit zum Flug {}: {} NM",
            names.join(" – "),
            nautical_miles(plan.route.total_distance())
        );
        let _ = writeln!(text);
    }
    for row in &briefing.rows {
        let _ = writeln!(
            text,
            "  {:<24} {:<14} {}",
            row.topic.to_string(),
            row.state.to_string(),
            row.reason
        );
    }
    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Die Liste nennt, was der Kern geprüft hat, und kein Gesamturteil. Wetter, NOTAMs, \
         Masse und Schwerpunkt prüft er nicht."
    );
    if let Some(status) = status {
        let _ = writeln!(text);
        data_footer(&mut text, status);
    }
    text
}

/// Die Lufträume ohne geplante Flughöhe: alle, deren seitliche Grenze die
/// Route kreuzt.
fn all_airspaces(text: &mut String, plan: &RoutePlan) {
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
        airspace_lines(text, crossing);
    }
    if !wide.is_empty() {
        let _ = writeln!(text);
        let _ = writeln!(text, "Großräumig:");
        for crossing in &wide {
            airspace_lines(text, crossing);
        }
    }
}

/// Fuß auf zehn gerundet.
fn feet(distance: Distance) -> String {
    format!("{:.0} ft", (distance.as_ft() / 10.0).round() * 10.0)
}

fn altitude(altitude: AltitudeAmsl) -> String {
    format!("{:.0} ft", (altitude.as_ft() / 10.0).round() * 10.0)
}

/// Was der Plan über das Gelände sagt (PRF-003), wenn ein Geländepaket
/// geladen ist.
fn terrain_lines(text: &mut String, plan: &RoutePlan) {
    let Some(terrain) = &plan.terrain else {
        return;
    };
    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Gelände im Streifen von 500 m um die Route ({}, Stand {}):",
        terrain.source,
        german(terrain.as_of)
    );
    let highest = terrain
        .samples
        .iter()
        .filter(|sample| sample.highest.is_some())
        .max_by(|a, b| {
            let height = |sample: &&ofd_alerts::CorridorSample| {
                sample.highest.map_or(f64::MIN, AltitudeAmsl::as_ft)
            };
            height(a).total_cmp(&height(b))
        });
    match highest.and_then(|sample| sample.highest.map(|top| (top, sample))) {
        Some((top, sample)) => {
            let _ = writeln!(
                text,
                "    höchstes Gelände {} bei {} NM",
                altitude(top),
                nautical_miles(sample.distance)
            );
        }
        None => {
            let _ = writeln!(text, "    keine Geländedaten entlang der Route");
        }
    }
    if let Some(clearance) = &terrain.clearance {
        let _ = writeln!(
            text,
            "    geringster Abstand der Flughöhe: {} bei {} NM (Gelände {}, Zuschlag für das \
             Höhenmodell {})",
            feet(clearance.clearance),
            nautical_miles(clearance.at.distance),
            clearance.at.highest.map_or_else(String::new, altitude),
            feet(clearance.at.allowance)
        );
        if clearance.below_minimum {
            let _ = writeln!(
                text,
                "    ACHTUNG: weniger als {MIN_TERRAIN_CLEARANCE_FT:.0} ft über dem Gelände"
            );
        }
        if clearance.without_data.as_m() > 0.0 {
            let _ = writeln!(
                text,
                "    ohne Geländedaten: {} NM der Route",
                nautical_miles(clearance.without_data)
            );
        }
    }
    let _ = writeln!(text, "    Hindernisse sind nicht berücksichtigt.");
}

/// Eine Gruppe der Liste nach Flughöhe: Überschrift und wer dazugehört.
type Group = (&'static str, fn(&PlannedFit) -> bool);

/// Die Lufträume mit geplanter Flughöhe (PLN-005): zuerst, was der Flug
/// berührt oder berühren kann, dann, was darüber und darunter bleibt.
fn by_altitude(
    text: &mut String,
    plan: &RoutePlan,
    fits: &[PlannedCrossing],
    cruise: AltitudeAmsl,
) {
    let _ = writeln!(text);
    match plan.qnh {
        Some(qnh) => {
            let _ = writeln!(
                text,
                "Geplante Flughöhe {} über dem Meer, {qnh}.",
                altitude(cruise)
            );
        }
        None => {
            let _ = writeln!(
                text,
                "Geplante Flughöhe {} über dem Meer, ohne QNH: Grenzen als Flugfläche gelten \
                 für jedes QNH von {QNH_LOW_HPA:.0} bis {QNH_HIGH_HPA:.0} hPa.",
                altitude(cruise)
            );
        }
    }
    let _ = writeln!(
        text,
        "Steig- und Sinkflug sind nicht geplant: An Start- und Zielplatz gilt jeder Luftraum \
         als möglich, den ein Flug mit mindestens {SHALLOWEST_GRADIENT_FT_PER_NM:.0} ft je NM \
         treffen kann."
    );
    let _ = writeln!(
        text,
        "Strecken in NM ab dem ersten Wegpunkt. „Start“ und „Ziel“ heißen: Die Route \
         beginnt oder endet im Luftraum."
    );

    let local: Vec<(&AirspaceCrossing, &PlannedCrossing)> = plan
        .airspaces
        .iter()
        .zip(fits)
        .filter(|(crossing, _)| !is_wide_area(crossing.airspace.kind))
        .collect();
    let groups: [Group; 4] = [
        ("In Reiseflughöhe durchflogen", |fit| {
            matches!(fit, PlannedFit::Cruise)
        }),
        ("Im Steig- oder Sinkflug möglich", |fit| {
            matches!(fit, PlannedFit::ClimbOrDescent)
        }),
        ("Nicht sicher zu sagen", |fit| {
            matches!(fit, PlannedFit::Uncertain)
        }),
        ("Darüber oder darunter, nicht berührt", |fit| {
            !fit.affected()
        }),
    ];
    for (title, belongs) in groups {
        let members: Vec<_> = local
            .iter()
            .filter(|(_, planned)| belongs(&planned.fit))
            .collect();
        let _ = writeln!(text);
        let _ = writeln!(text, "{title}: {}", members.len());
        for (crossing, planned) in members {
            airspace_lines(text, crossing);
            match planned.fit {
                PlannedFit::Below { by } => {
                    let _ = writeln!(text, "    Untergrenze {} über der Flughöhe", feet(by));
                }
                PlannedFit::Above { by } => {
                    let _ = writeln!(text, "    Obergrenze {} unter der Flughöhe", feet(by));
                }
                PlannedFit::Cruise | PlannedFit::ClimbOrDescent | PlannedFit::Uncertain => {}
            }
            if planned.uncertain.qnh {
                let _ = writeln!(text, "    hängt vom QNH ab");
            }
            if planned.uncertain.terrain {
                let _ = writeln!(text, "    Geländehöhe für die Grenze über Grund fehlt");
            }
        }
    }
    let wide: Vec<_> = plan
        .airspaces
        .iter()
        .filter(|crossing| is_wide_area(crossing.airspace.kind))
        .collect();
    if !wide.is_empty() {
        let _ = writeln!(text);
        let _ = writeln!(text, "Großräumig:");
        for crossing in wide {
            airspace_lines(text, crossing);
        }
    }
}

/// Sekunden eines nachgespielten Flugs als `mm:ss`.
pub(crate) fn clock_time(second: u64) -> String {
    format!("{:02}:{:02}", second / 60, second % 60)
}

/// Kopf eines nachgespielten Flugs.
pub(crate) fn replay_header(
    name: &str,
    speed: Speed,
    qnh: Option<Qnh>,
    duration: Duration,
) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "{name}");
    let _ = writeln!(
        text,
        "  {:.0} kt über Grund, {}, Dauer {}",
        speed.as_kt(),
        qnh.map_or_else(|| "ohne QNH".to_owned(), |qnh| qnh.to_string()),
        clock_time(duration.as_secs())
    );
    text
}

/// Was sich in einer Sekunde eines nachgespielten Flugs an den Warnungen
/// geändert hat: neue Warnungen, andere Stufen und Warnungen, die enden.
pub(crate) fn replay_changes(second: u64, before: &[AlertDisplay], now: &[AlertDisplay]) -> String {
    let mut text = String::new();
    let key = |display: &AlertDisplay| display.alert.airspace.origin.record_id.clone();
    for display in now {
        let earlier = before.iter().find(|other| key(other) == key(display));
        if earlier.is_some_and(|other| other.alert.level == display.alert.level) {
            continue;
        }
        let _ = writeln!(
            text,
            "  {}  {:<8}  {}: {} ({})",
            clock_time(second),
            level_label(display.alert.level),
            display.title,
            display.headline,
            display.detail
        );
        for note in &display.notes {
            let _ = writeln!(text, "                   {note}");
        }
        if let (Some(contact), None) = (&display.contact, earlier) {
            // Woher die Frequenz stammt: vom Flugplatz im Luftraum oder vom
            // Luftraum selbst.
            let from = contact
                .airport
                .as_deref()
                .map_or_else(|| "am Luftraum".to_owned(), ToOwned::to_owned);
            let _ = writeln!(
                text,
                "                   rufen: {} {:.3} MHz ({from})",
                contact.callsign,
                contact.frequency.as_mhz(),
            );
        }
    }
    for display in before {
        if !now.iter().any(|other| key(other) == key(display)) {
            let _ = writeln!(
                text,
                "  {}  {:<8}  {}",
                clock_time(second),
                "vorbei",
                display.title
            );
        }
    }
    text
}

/// Worum es in der Zeile „Nächste Zone“ geht, ohne die laufende Zeit.
fn zone_subject(zone: &NextZone) -> String {
    match zone {
        NextZone::Ahead { title, .. } => format!("voraus {title}"),
        other => other.headline(),
    }
}

/// Was sich in einer Sekunde eines simulierten ganzen Flugs geändert hat:
/// der Bereich, Abheben und Aufsetzen, die Zeile „Nächste Zone“, das
/// Angebot „Flug beenden“ und die Luftraumwarnungen.
pub(crate) fn flight_changes(
    second: u64,
    before: Option<&DisplayState>,
    now: &DisplayState,
) -> String {
    let mut text = String::new();
    let time = clock_time(second);
    if before.is_none_or(|before| before.phase.phase != now.phase.phase) {
        let _ = writeln!(text, "  {time}  {:<9} {}", "Bereich", now.phase.phase);
    }
    let count = |state: &DisplayState| {
        state.phase.flight.map_or((0, 0), |flight| {
            (flight.times.takeoffs, flight.times.landings)
        })
    };
    let (takeoffs, landings) = count(now);
    let (takeoffs_before, landings_before) = before.map_or((0, 0), count);
    if takeoffs > takeoffs_before {
        let _ = writeln!(text, "  {time}  {:<9} erkannt", "Abheben");
    }
    if landings > landings_before {
        let _ = writeln!(text, "  {time}  {:<9} erkannt", "Aufsetzen");
    }
    let subject = now.next_zone.as_ref().map(zone_subject);
    if before.is_none_or(|before| before.next_zone.as_ref().map(zone_subject) != subject)
        && let Some(zone) = &now.next_zone
    {
        let _ = write!(text, "  {time}  {:<9} {}", "Zone", zone.headline());
        if let Some(contact) = zone.contact_text() {
            let _ = write!(text, " · {contact}");
        }
        let _ = writeln!(text);
    }
    if now.phase.offer_end && !before.is_some_and(|before| before.phase.offer_end) {
        let _ = writeln!(text, "  {time}  {:<9} Flug beenden", "Angebot");
    }
    text.push_str(&replay_changes(
        second,
        before.map_or(&[][..], |before| &before.alerts),
        &now.alerts,
    ));
    text
}

/// Die Zeiten eines beendeten Flugs.
pub(crate) fn flight_summary(report: &FlightReport) -> String {
    let mut text = String::new();
    let _ = writeln!(
        text,
        "Flug beendet{}",
        if report.simulated {
            " (Simulation)"
        } else {
            ""
        }
    );
    let times = &report.times;
    let _ = writeln!(
        text,
        "  Blockzeit  {}",
        clock_time(times.block_time.as_secs())
    );
    let _ = writeln!(
        text,
        "  Flugzeit   {}",
        clock_time(times.flight_time.as_secs())
    );
    let _ = writeln!(text, "  Landungen  {}", times.landings);
    let _ = writeln!(
        text,
        "  Strecke    {} NM in der Luft, {} NM in Bewegung",
        nautical_miles(times.flown),
        nautical_miles(times.moved)
    );
    if times.takeoff_unseen {
        let _ = writeln!(
            text,
            "  Das Abheben wurde nicht gesehen; Flugzeit und Strecke sind zu klein."
        );
    }
    let _ = writeln!(text, "  Gerechnet aus den Positionen, nicht gemessen.\n");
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

    let frequencies = airspace_frequencies(airspace);
    if !frequencies.is_empty() {
        let _ = writeln!(text, "    Frequenz: {}", frequencies.join("; "));
    }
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
    let unit = plan.speed_unit;
    let mut head = format!(
        "Navlog: TAS {}, {wind}",
        unit.text(log.performance.true_airspeed)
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
        "Leg",
        "NM",
        "rwK",
        "mwK",
        "Luv",
        "rwSK",
        "mwSK",
        // Über Grund in der Einheit des Flugzeugs (ACFT-005).
        match unit {
            ofd_flight::SpeedUnit::Knots => "GS",
            ofd_flight::SpeedUnit::KilometersPerHour => "km/h",
        },
        "Zeit",
        "Liter"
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
            unit.value(leg.ground_speed),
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
