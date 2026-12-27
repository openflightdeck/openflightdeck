//! Luftraumwarnungen in der Anzeige: was der Monitor aus `ofd-alerts`
//! meldet, in Worten, und wen der Pilot rufen kann.
//!
//! Hier wird nichts entschieden. Ob und wie hoch gewarnt wird, steht in
//! `ofd-alerts`; dieses Modul formuliert und sucht die Frequenz dazu.

use std::fmt;
use std::time::Duration;

use ofd_alerts::{
    Alert, AlertLevel, Monitoring, PlannedCrossing, PlannedFit, Standby, VerticalRelation,
};
use ofd_geo::VerticalLimit;
use ofd_navdata::{
    Airport, AirportKind, Airspace, AirspaceClass, AirspaceKind, FrequencyKind, Origin,
    RadioFrequency,
};
use ofd_units::{AltitudeAmsl, Distance};

use crate::labels;
use crate::points::PointIndex;
use crate::wording;

/// Ob die Lufträume voraus gerade überwacht werden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertMonitoring {
    /// Die Vorausschau läuft.
    Active,
    /// Es sind keine Navigationsdaten geladen.
    NoData,
    /// Es gibt keine gültige Position.
    NoPosition,
    /// Das Flugzeug steht, oder der Empfänger nennt keinen Kurs über Grund.
    Stationary,
}

impl AlertMonitoring {
    pub(crate) fn of(monitoring: Monitoring) -> Self {
        match monitoring {
            Monitoring::Active => Self::Active,
            Monitoring::Standby(Standby::NoFix) => Self::NoPosition,
            Monitoring::Standby(Standby::Stationary) => Self::Stationary,
        }
    }

    /// Ob dem Piloten gesagt werden muss, dass nicht überwacht wird. Im
    /// Stand ist das der gewöhnliche Zustand und keine Meldung wert.
    #[must_use]
    pub fn needs_notice(&self) -> bool {
        matches!(self, Self::NoData | Self::NoPosition)
    }
}

impl fmt::Display for AlertMonitoring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Active => "Luftraumwarnung aktiv",
            Self::NoData => "Keine Luftraumwarnung: keine Navigationsdaten",
            Self::NoPosition => "Keine Luftraumwarnung: keine Position",
            Self::Stationary => "Luftraumwarnung wartet: Flugzeug steht",
        })
    }
}

/// Wen der Pilot vor dem Einflug rufen kann.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    /// Rufname oder Bezeichnung der Frequenz wie in der Quelle.
    pub callsign: String,
    /// Die Frequenz.
    pub frequency: RadioFrequency,
    /// Wofür sie dient, soweit die Quelle es sagt.
    pub kind: FrequencyKind,
    /// Der Flugplatz, zu dem sie gehört, wenn sie von einem Flugplatz im
    /// Luftraum stammt. `None`, wenn die Quelle sie am Luftraum selbst nennt.
    pub airport: Option<String>,
    /// Herkunft des Datensatzes, an dem die Frequenz steht: des Luftraums
    /// oder des Flugplatzes.
    pub origin: Origin,
}

/// Eine Warnung, wie die Anzeige sie zeigt.
#[derive(Debug, Clone, PartialEq)]
pub struct AlertDisplay {
    /// Die Warnung mit Luftraum, Stufe und Zahlen.
    pub alert: Alert,
    /// Bezeichnung des Luftraums, z.B. „CTR LEIPZIG“ oder „Luftraum C
    /// FRANKFURT“.
    pub title: String,
    /// Was gerade gilt, z.B. „Einflug in 0:45“.
    pub headline: String,
    /// Klasse und Grenzen, z.B. „Klasse D · GND bis 2500 ft AMSL“.
    pub detail: String,
    /// Was der Pilot zur Höhe wissen muss und was für einen sicheren
    /// Vergleich fehlt.
    pub notes: Vec<String>,
    /// Wen der Pilot rufen kann, wenn die Daten es hergeben.
    pub contact: Option<Contact>,
}

/// Bezeichnung eines Luftraums für Warnungen und Profil.
///
/// Die meisten Namen der Quelle beginnen schon mit der Art („CTR LEIPZIG“,
/// „ED-R77 …“). Lufträume der Klassen A bis D ohne besondere Art heißen
/// „Luftraum C FRANKFURT“, alle übrigen bekommen ihre Art vorangestellt.
#[must_use]
pub fn airspace_title(airspace: &Airspace) -> String {
    let kind = labels::airspace_kind(airspace.kind);
    let name = airspace.name.trim();
    let upper = name.to_uppercase();
    if upper.starts_with(&kind.to_uppercase()) {
        return name.to_owned();
    }
    let controlled = matches!(
        airspace.class,
        AirspaceClass::A | AirspaceClass::B | AirspaceClass::C | AirspaceClass::D
    );
    let plain = matches!(
        airspace.kind,
        AirspaceKind::Tma
            | AirspaceKind::Other
            | AirspaceKind::ControlArea
            | AirspaceKind::LowerTrafficArea
            | AirspaceKind::UpperTrafficArea
    );
    if controlled && plain {
        format!("Luftraum {} {name}", labels::airspace_class(airspace.class))
    } else {
        format!("{kind} {name}")
    }
}

/// Zeit als `m:ss`.
#[must_use]
pub fn minutes_seconds(time: Duration) -> String {
    let seconds = time.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// Seemeilen mit einer Nachkommastelle und Komma, unter zehn; darüber ganz.
pub(crate) fn nautical_miles(distance: Distance) -> String {
    let miles = distance.as_nm();
    if miles < 10.0 {
        format!("{miles:.1} NM").replace('.', ",")
    } else {
        format!("{miles:.0} NM")
    }
}

/// Fuß auf zehn gerundet.
fn feet(distance: Distance) -> String {
    format!("{:.0} ft", (distance.as_ft() / 10.0).round() * 10.0)
}

/// Eine Grenze wie veröffentlicht; liegt sie als Flugfläche oder über Grund
/// vor und ist ihre Höhe über dem Meer bestimmt, steht die dabei.
fn limit_text(limit: VerticalLimit, resolved: Option<AltitudeAmsl>) -> String {
    let published = limit.to_string();
    match (limit, resolved) {
        (VerticalLimit::FlightLevel(_) | VerticalLimit::Agl(_), Some(altitude)) => {
            format!(
                "{published} (≈ {:.0} ft AMSL)",
                (altitude.as_ft() / 10.0).round() * 10.0
            )
        }
        _ => published,
    }
}

/// Formuliert eine Warnung.
#[must_use]
pub fn describe(alert: Alert, contact: Option<Contact>) -> AlertDisplay {
    let airspace = &alert.airspace;
    let relation = alert.vertical.map(|vertical| vertical.relation);
    let headline = match (alert.inside, alert.time_to_entry, relation) {
        (_, None, _) => "Kurs führt knapp vorbei".to_owned(),
        (true, _, Some(VerticalRelation::Within)) => "Im Luftraum".to_owned(),
        (true, _, Some(VerticalRelation::Below { by })) => {
            format!("Untergrenze {} über dir", feet(by))
        }
        (true, _, Some(VerticalRelation::Above { by })) => {
            format!("Obergrenze {} unter dir", feet(by))
        }
        (true, _, _) => "Seitlich im Luftraum".to_owned(),
        (false, Some(time), _) => {
            let mut text = format!("Einflug in {}", minutes_seconds(time));
            if let Some(distance) = alert.distance_to_entry {
                text.push_str(&format!(" · {}", nautical_miles(distance)));
            }
            text
        }
    };

    let bounds = airspace.shape.vertical();
    let (lower, upper) = alert
        .vertical
        .map_or((None, None), |vertical| (vertical.lower, vertical.upper));
    let mut detail = String::new();
    if !matches!(
        airspace.class,
        AirspaceClass::Unclassified | AirspaceClass::Unknown
    ) {
        detail.push_str(&format!(
            "Klasse {} · ",
            labels::airspace_class(airspace.class)
        ));
    }
    detail.push_str(&format!(
        "{} bis {}",
        limit_text(bounds.lower(), lower),
        limit_text(bounds.upper(), upper)
    ));

    let mut notes = Vec::new();
    if let Some(vertical) = alert.vertical {
        // Vor dem Eintritt sagt die Überschrift die Zeit; der Abstand in
        // der Höhe steht dann hier.
        if !alert.inside {
            match vertical.relation {
                VerticalRelation::Below { by } => {
                    notes.push(format!("Du fliegst {} unter der Untergrenze", feet(by)));
                }
                VerticalRelation::Above { by } => {
                    notes.push(format!("Du fliegst {} über der Obergrenze", feet(by)));
                }
                VerticalRelation::Within | VerticalRelation::Unknown => {}
            }
        }
        if vertical.uncertain.altitude {
            notes.push("Höhe unbekannt: Der Empfänger nennt keine".to_owned());
        }
        if vertical.uncertain.qnh {
            notes.push("QNH nicht gesetzt: Flugflächen sind nicht sicher vergleichbar".to_owned());
        }
        if vertical.uncertain.terrain {
            notes.push(
                "Geländehöhe fehlt: Grenzen über Grund sind nicht sicher vergleichbar".to_owned(),
            );
        }
    }
    notes.extend(labels::airspace_notes(airspace));

    AlertDisplay {
        title: airspace_title(airspace),
        headline,
        detail,
        notes,
        contact,
        alert,
    }
}

/// Wie die geplante Flughöhe zu einem Luftraum liegt, in Worten.
#[must_use]
pub fn planned_text(planned: &PlannedCrossing) -> String {
    let mut text = match planned.fit {
        PlannedFit::Cruise => "in Reiseflughöhe durchflogen".to_owned(),
        PlannedFit::ClimbOrDescent => "im Steig- oder Sinkflug möglich".to_owned(),
        PlannedFit::Uncertain => "nicht sicher zu sagen".to_owned(),
        PlannedFit::Below { by } => format!("Untergrenze {} über der Flughöhe", feet(by)),
        PlannedFit::Above { by } => format!("Obergrenze {} unter der Flughöhe", feet(by)),
    };
    if planned.uncertain.qnh {
        text.push_str(": hängt vom QNH ab");
    }
    if planned.uncertain.terrain {
        text.push_str(": Geländehöhe für die Grenze über Grund fehlt");
    }
    text
}

/// Die Bezeichnung einer Stufe.
#[must_use]
pub fn level_label(level: AlertLevel) -> &'static str {
    match level {
        AlertLevel::Notice => wording::LEVEL_NOTICE,
        AlertLevel::Caution => wording::LEVEL_CAUTION,
        AlertLevel::Warning => wording::LEVEL_WARNING,
    }
}

/// Wen der Pilot vor dem Einflug in `airspace` rufen kann (ALR-010).
///
/// Nennt die Quelle am Luftraum selbst eine Frequenz (PHASE-007), gilt
/// diese: die Hauptfrequenz, sonst die erste in der Reihenfolge der Quelle.
/// So ist es bei allen TMZ und RMZ und bei vielen Lufträumen C und D.
///
/// Sonst gibt es eine Angabe nur für Lufträume, die zu einem Flugplatz
/// gehören: Kontrollzonen (Turm), RMZ und Flugplatzverkehrszonen (Info,
/// sonst Turm). Bei Kontrollzonen steht der Turm fast immer nur am
/// Flugplatz. Die Regel, nach der der Flugplatz bestimmt wird:
///
/// 1. In Frage kommen die Flugplätze, die seitlich im Luftraum liegen und
///    eine passende Frequenz haben. Hubschrauberlandeplätze und geschlossene
///    Plätze zählen nur, wenn es sonst keinen gibt.
/// 2. Nennt der Name des Luftraums die Ortskennung eines dieser Plätze
///    („RMZ EDAZ“), ist es dieser.
/// 3. Sonst, wenn alle dieselbe Frequenz nennen, ist es diese Frequenz.
/// 4. Sonst, wenn genau einer von ihnen im Namen des Luftraums vorkommt
///    („CTR HANNOVER“ und der Flughafen Hannover), ist es dieser.
/// 5. Sonst gibt es keine Angabe. Geraten wird nicht.
///
/// Je Platz zählt die Hauptfrequenz der passenden Art, sonst die erste in
/// der Reihenfolge der Quelle.
#[must_use]
pub fn contact_for(airspace: &Airspace, points: &PointIndex) -> Option<Contact> {
    let own = airspace
        .frequencies
        .iter()
        .find(|frequency| frequency.primary)
        .or_else(|| airspace.frequencies.first());
    if let Some(frequency) = own {
        return Some(Contact {
            callsign: frequency.name.clone(),
            frequency: frequency.frequency,
            kind: frequency.kind,
            airport: None,
            origin: airspace.origin.clone(),
        });
    }
    let wanted: &[FrequencyKind] = match airspace.kind {
        AirspaceKind::Ctr | AirspaceKind::MilitaryCtr => &[FrequencyKind::Tower],
        AirspaceKind::Rmz
        | AirspaceKind::Atz
        | AirspaceKind::Matz
        | AirspaceKind::TrafficInformationZone => {
            &[FrequencyKind::Information, FrequencyKind::Tower]
        }
        _ => return None,
    };
    let volume = airspace.shape.volume();
    let pick = |airport: &Airport| {
        wanted.iter().find_map(|kind| {
            let mut matching: Vec<_> = airport
                .frequencies
                .iter()
                .filter(|frequency| frequency.kind == *kind)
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
    };
    let minor = |airport: &Airport| {
        matches!(
            airport.kind,
            AirportKind::HeliportCivil | AirportKind::HeliportMilitary | AirportKind::Closed
        )
    };
    let mut candidates: Vec<(&Airport, Contact)> = points
        .airports()
        .filter(|airport| volume.contains_lateral(airport.position))
        .filter_map(|airport| pick(airport).map(|contact| (airport.as_ref(), contact)))
        .collect();
    if candidates.iter().any(|(airport, _)| !minor(airport)) {
        candidates.retain(|(airport, _)| !minor(airport));
    }

    let words: Vec<String> = airspace
        .name
        .to_uppercase()
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    let by_code = candidates.iter().position(|(airport, _)| {
        airport
            .icao
            .as_ref()
            .is_some_and(|code| words.contains(&code.to_uppercase()))
    });
    if let Some(index) = by_code {
        return Some(candidates.swap_remove(index).1);
    }
    let first = candidates.first()?.1.frequency;
    if candidates
        .iter()
        .all(|(_, contact)| contact.frequency == first)
    {
        // Der Platz mit Ortskennung zuerst: Er ist der, den der Pilot kennt.
        let index = candidates
            .iter()
            .position(|(airport, _)| airport.icao.is_some())
            .unwrap_or(0);
        return Some(candidates.swap_remove(index).1);
    }
    let named = |airport: &Airport| {
        airport
            .name
            .to_uppercase()
            .split(|character: char| !character.is_alphanumeric())
            .any(|word| word.len() >= 4 && words.iter().any(|other| other == word))
    };
    let mut by_name = candidates.into_iter().filter(|(airport, _)| named(airport));
    let only = by_name.next()?;
    by_name.next().is_none().then_some(only.1)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::minutes_seconds;

    #[test]
    fn alr_002_time_is_written_as_minutes_and_seconds() {
        assert_eq!(minutes_seconds(Duration::from_secs(0)), "0:00");
        assert_eq!(minutes_seconds(Duration::from_secs_f64(45.9)), "0:45");
        assert_eq!(minutes_seconds(Duration::from_secs(60)), "1:00");
        assert_eq!(minutes_seconds(Duration::from_secs(179)), "2:59");
        assert_eq!(minutes_seconds(Duration::from_secs(605)), "10:05");
    }
}
