//! Die Zeile „Nächste Zone“ im Flug (PHASE-008): der nächste Luftraum auf
//! dem Kurs und in der Flughöhe, in dem der Pilot etwas tun muss, mit Zeit
//! bis zum Eintritt, Rufname und Frequenz.
//!
//! # Was die Zeile zeigt
//!
//! 1. Den Luftraum, in den das Flugzeug auf dem jetzigen Kurs über Grund
//!    als Nächstes einfliegt, wenn dort etwas zu tun ist. Geschaut wird
//!    [`NEXT_ZONE_REACH`] voraus, weiter als die Warnungen. Wird es eng,
//!    übernimmt das Warnbanner: Solange es denselben Luftraum unbestätigt
//!    zeigt, steht die Zeile nicht da.
//! 2. Sonst den Luftraum dieser Art, in dem das Flugzeug gerade ist oder an
//!    dem es in der Höhe knapp vorbeifliegt.
//! 3. Sonst die Frequenz des FIS-Sektors, in dem es fliegt.
//!
//! „Etwas zu tun“ ist dort, wo die Warnungen bis Vorsicht oder Warnung
//! gehen ([`ofd_alerts::highest_level`]): Lufträume mit Freigabe und solche
//! mit einer Auflage wie TMZ und RMZ. Gebiete, die nur einen Hinweis geben,
//! stehen hier nicht.
//!
//! Die Höhe zählt wie bei den Warnungen: Liegt das Flugzeug deutlich über
//! oder unter einem Luftraum, steht er nicht da. Ohne Höhe steht er da.
//! Verglichen wird die Höhe im Augenblick. Einen Steig- oder Sinkflug, der
//! erst später in einen Luftraum führt, sieht die Zeile nicht; die Warnung
//! rechnet ihn ein.
//!
//! Damit die Zeile nicht flackert, wenn das Flugzeug an einer Grenze
//! entlangfliegt, wechselt sie erst, wenn dasselbe [`NEXT_ZONE_SETTLE`] lang
//! gilt. Ein Luftraum voraus steht sofort da.
//!
//! Wen der Pilot rufen kann, bestimmt dieselbe Regel wie in der Warnung
//! ([`crate::alerting::contact_for`], ALR-010). Nennen die Daten keine
//! Frequenz, steht das da; geraten wird nicht. Liegen mehrere FIS-Sektoren
//! mit verschiedenen Frequenzen übereinander und entscheidet die Höhe nicht
//! zwischen ihnen, nennt die Zeile keine Frequenz.
//!
//! Kurz vor dem Ziel wechselt die Zeile auf den Zielplatz (M7c): Ist der
//! letzte Wegpunkt der Route ein Flugplatz, das Flugzeug dorthin unterwegs
//! und näher als [`DESTINATION_REACH_NM`], nennt sie ihn mit Frequenz,
//! Pisten und Platzhöhe. Ein Luftraum voraus, in dem etwas zu tun ist, geht
//! weiter vor: Vor der Kontrollzone des Zielplatzes steht die Kontrollzone
//! da, im Anflug danach der Platz.
//!
//! Gegen das Luftfahrthandbuch hat die Frequenzen noch niemand gehalten.

use std::sync::Arc;
use std::time::Duration;

use ofd_alerts::{
    AlertLevel, AlertSettings, VerticalFit, VerticalRelation, assess_vertical, highest_level,
};
use ofd_flight::PositionFix;
use ofd_geo::{LatLon, VerticalLimit};
use ofd_navdata::{Airport, Airspace, AirspaceKind, NavStore, NavdataError, UtcTime};
use ofd_units::{AltitudeAmsl, Distance, Qnh};

use crate::alerting::{Contact, airspace_title, contact_for};
use crate::frequencies::{airport_contact, airport_title, runway_lines};
use crate::moving_map::reliable_track;
use crate::points::PointIndex;

/// So weit voraus schaut die Zeile: die Strecke, die das Flugzeug in dieser
/// Zeit über Grund zurücklegt.
pub const NEXT_ZONE_REACH: Duration = Duration::from_secs(600);

/// Näher am Zielplatz als so viele Seemeilen wechselt die Zeile auf ihn. Ein
/// Startwert: bei 100 kt sind das sechs Minuten.
pub const DESTINATION_REACH_NM: f64 = 10.0;

/// Kürzester Abstand zwischen zwei Rechnungen.
pub const NEXT_ZONE_INTERVAL: Duration = Duration::from_secs(2);

/// So lange muss etwas anderes gelten, bevor die Zeile dorthin wechselt.
/// Ein Luftraum voraus wartet nicht.
pub const NEXT_ZONE_SETTLE: Duration = Duration::from_secs(6);

/// Wie das Flugzeug in der Höhe zu dem Luftraum liegt, in dessen seitlicher
/// Grenze es ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZonePlace {
    /// Zwischen den Grenzen.
    Within,
    /// Knapp unter der Untergrenze.
    JustBelow,
    /// Knapp über der Obergrenze.
    JustAbove,
    /// Nicht sicher zu sagen, etwa ohne Höhe oder ohne QNH.
    Unclear,
}

/// Was die Zeile „Nächste Zone“ zeigt.
#[derive(Debug, Clone, PartialEq)]
pub enum NextZone {
    /// Ein Luftraum voraus, in dem etwas zu tun ist.
    Ahead {
        /// Der Luftraum.
        airspace: Arc<Airspace>,
        /// Seine Bezeichnung, z.B. `RMZ EDAB`.
        title: String,
        /// Zeit bis zum seitlichen Eintritt auf dem jetzigen Kurs.
        time: Duration,
        /// Strecke bis dorthin.
        distance: Distance,
        /// Wen der Pilot rufen kann, wenn die Daten es hergeben.
        contact: Option<Contact>,
    },
    /// Das Flugzeug ist seitlich in einem solchen Luftraum und in der Höhe
    /// darin oder knapp daneben, und voraus kommt kein weiterer.
    Inside {
        /// Der Luftraum.
        airspace: Arc<Airspace>,
        /// Seine Bezeichnung.
        title: String,
        /// Wie das Flugzeug in der Höhe zu ihm liegt.
        place: ZonePlace,
        /// Wen der Pilot rufen kann, wenn die Daten es hergeben.
        contact: Option<Contact>,
    },
    /// Keine Zone: der FIS-Sektor, in dem das Flugzeug fliegt.
    Fis {
        /// Der Sektor.
        airspace: Arc<Airspace>,
        /// Seine Bezeichnung.
        title: String,
        /// Die Frequenz des Sektors, wenn die Daten eine nennen.
        contact: Option<Contact>,
    },
    /// Keine Zone, und mehrere FIS-Sektoren mit verschiedenen Frequenzen
    /// kommen in Frage. Eine Frequenz wird nicht genannt.
    FisUnclear {
        /// Die Bezeichnungen der Sektoren.
        titles: Vec<String>,
    },
    /// Keine Zone, und die Daten kennen hier keinen FIS-Sektor.
    NoFis,
    /// Kurz vor dem Ziel: der Zielplatz.
    Destination {
        /// Der Flugplatz.
        airport: Arc<Airport>,
        /// Seine Bezeichnung, z.B. `EDDC DRESDEN`.
        title: String,
        /// Entfernung von der eigenen Position.
        distance: Distance,
        /// Flugzeit dorthin bei der jetzigen Geschwindigkeit über Grund.
        time: Option<Duration>,
        /// Turm oder Flugplatzinformation, wenn die Daten sie nennen.
        contact: Option<Contact>,
    },
}

impl NextZone {
    /// Der Luftraum, um den es geht.
    #[must_use]
    pub fn airspace(&self) -> Option<&Arc<Airspace>> {
        match self {
            Self::Ahead { airspace, .. }
            | Self::Inside { airspace, .. }
            | Self::Fis { airspace, .. } => Some(airspace),
            Self::FisUnclear { .. } | Self::NoFis | Self::Destination { .. } => None,
        }
    }

    /// Wen der Pilot rufen kann.
    #[must_use]
    pub fn contact(&self) -> Option<&Contact> {
        match self {
            Self::Ahead { contact, .. }
            | Self::Inside { contact, .. }
            | Self::Fis { contact, .. }
            | Self::Destination { contact, .. } => contact.as_ref(),
            Self::FisUnclear { .. } | Self::NoFis => None,
        }
    }

    /// Der erste Teil der Zeile, z.B. `RMZ EDAB in 4 min`.
    #[must_use]
    pub fn headline(&self) -> String {
        match self {
            Self::Ahead { title, time, .. } => format!("{title} {}", minutes(*time)),
            Self::Inside { title, place, .. } => match place {
                ZonePlace::Within => format!("In {title}"),
                ZonePlace::JustBelow => format!("Knapp unter {title}"),
                ZonePlace::JustAbove => format!("Knapp über {title}"),
                ZonePlace::Unclear => format!("Bei {title}, Höhe nicht vergleichbar"),
            },
            Self::Fis { title, .. } => title.clone(),
            Self::FisUnclear { titles } => format!("FIS nicht eindeutig: {}", titles.join(", ")),
            Self::NoFis => "Kein FIS-Sektor in den Daten".to_owned(),
            Self::Destination { title, time, .. } => match time {
                Some(time) => format!("Ziel {title} {}", arrival_minutes(*time)),
                None => format!("Ziel {title}"),
            },
        }
    }

    /// Eine dritte Angabe, wenn die Zeile den Zielplatz nennt: Pisten und
    /// Platzhöhe, z.B. `04/22 Asphalt 2850 m · Platzhöhe 755 ft`.
    #[must_use]
    pub fn detail_text(&self) -> Option<String> {
        let Self::Destination { airport, .. } = self else {
            return None;
        };
        let mut parts = runway_lines(airport);
        match airport.elevation {
            Some(elevation) => parts.push(format!("Platzhöhe {:.0} ft", elevation.as_ft())),
            None => parts.push("Platzhöhe nicht in den Daten".to_owned()),
        }
        Some(parts.join(" · "))
    }

    /// Ob beide Zeilen von demselben handeln: derselbe Luftraum in derselben
    /// Rolle. Die Zeit bis zum Eintritt zählt nicht.
    #[must_use]
    pub fn same_subject(&self, other: &Self) -> bool {
        let same_airspace = || {
            self.airspace().map(|airspace| &airspace.origin)
                == other.airspace().map(|airspace| &airspace.origin)
        };
        match (self, other) {
            (Self::Ahead { .. }, Self::Ahead { .. }) | (Self::Fis { .. }, Self::Fis { .. }) => {
                same_airspace()
            }
            (Self::Inside { place, .. }, Self::Inside { place: other, .. }) => {
                place == other && same_airspace()
            }
            (Self::FisUnclear { titles }, Self::FisUnclear { titles: other }) => titles == other,
            (Self::NoFis, Self::NoFis) => true,
            (Self::Destination { airport, .. }, Self::Destination { airport: other, .. }) => {
                airport.origin == other.origin
            }
            _ => false,
        }
    }

    /// Der zweite Teil der Zeile: Rufname und Frequenz, z.B. `BAUTZEN
    /// INFORMATION 120,605`, oder der Satz, dass die Daten keine nennen.
    #[must_use]
    pub fn contact_text(&self) -> Option<String> {
        match self {
            Self::FisUnclear { .. } => Some("keine Frequenz genannt".to_owned()),
            Self::NoFis => None,
            _ => Some(match self.contact() {
                Some(contact) => contact_line(contact),
                None => "Frequenz nicht in den Daten".to_owned(),
            }),
        }
    }
}

/// Die Zeile für den Zielplatz, wenn das Flugzeug nah genug ist: `distance`
/// ist die Entfernung von der eigenen Position, `time` die Flugzeit bei der
/// jetzigen Geschwindigkeit.
pub(crate) fn destination_zone(
    airport: &Arc<Airport>,
    distance: Distance,
    time: Option<Duration>,
) -> Option<NextZone> {
    (distance.as_nm() <= DESTINATION_REACH_NM).then(|| NextZone::Destination {
        title: airport_title(airport),
        contact: airport_contact(airport),
        airport: Arc::clone(airport),
        distance,
        time,
    })
}

/// Rufname und Frequenz, wie sie in der Anzeige stehen.
#[must_use]
pub fn contact_line(contact: &Contact) -> String {
    // Manche Frequenzen stehen in der Quelle ohne Rufnamen.
    format!("{} {}", contact.callsign, frequency_text(contact))
        .trim()
        .to_owned()
}

/// Die Frequenz allein, wie sie in der Anzeige steht, z.B. `121,105`.
#[must_use]
pub fn frequency_text(contact: &Contact) -> String {
    format!("{:.3}", contact.frequency.as_mhz()).replace('.', ",")
}

/// Zeit bis zum Eintritt in ganzen Minuten, abgerundet: lieber zu früh
/// handeln als zu spät.
fn minutes(time: Duration) -> String {
    match time.as_secs() / 60 {
        0 => "in unter 1 min".to_owned(),
        minutes => format!("in {minutes} min"),
    }
}

/// Zeit bis zum Zielplatz in ganzen Minuten, gerundet wie in der Zeile zum
/// Ziel direkt darüber. Dieselbe Zeit steht dort schon; zwei verschiedene
/// Zahlen für dasselbe Ziel wären eine Frage zu viel im Anflug.
fn arrival_minutes(time: Duration) -> String {
    match (time.as_secs() + 30) / 60 {
        0 => "in unter 1 min".to_owned(),
        minutes => format!("in {minutes} min"),
    }
}

/// Was für die Rechnung bekannt sein muss.
pub(crate) struct ZoneInput<'a> {
    /// Der Fix.
    pub fix: &'a PositionFix,
    /// Das QNH, wenn der Pilot eines gesetzt hat.
    pub qnh: Option<Qnh>,
    /// Die Uhrzeit, für befristete Lufträume.
    pub utc: Option<UtcTime>,
    /// Die Schwellen der Warnungen; von ihnen kommt der senkrechte Abstand.
    pub settings: &'a AlertSettings,
}

/// Ob in diesem Luftraum etwas zu tun ist.
pub(crate) fn needs_action(airspace: &Airspace) -> bool {
    highest_level(airspace).is_some_and(|level| level >= AlertLevel::Caution)
}

fn needs_terrain(airspace: &Airspace) -> bool {
    let vertical = airspace.shape.vertical();
    matches!(vertical.lower(), VerticalLimit::Agl(_))
        || matches!(vertical.upper(), VerticalLimit::Agl(_))
}

/// Rechnet die Zeile zu einem Fix.
pub(crate) fn next_zone(
    nav: &NavStore,
    points: &PointIndex,
    input: &ZoneInput<'_>,
    ground: &dyn Fn(LatLon) -> Option<AltitudeAmsl>,
) -> Result<NextZone, NavdataError> {
    let fix = input.fix;
    let valid = |airspace: &Airspace| input.utc.is_none_or(|utc| airspace.is_valid_at(utc));
    let assess = |airspace: &Airspace, at: LatLon| {
        let terrain = if needs_terrain(airspace) {
            ground(at)
        } else {
            None
        };
        assess_vertical(
            airspace.shape.vertical(),
            fix.gnss_altitude,
            None,
            input.settings.vertical_margin(),
            input.qnh,
            terrain,
        )
    };
    let fit = |airspace: &Airspace, at: LatLon| assess(airspace, at).fit;

    if let Some((track, speed)) = reliable_track(fix) {
        let unusable = |err: ofd_geo::GeoError| NavdataError::Route {
            detail: err.to_string(),
        };
        let ahead = ofd_geo::direct(fix.position, track, speed.distance_in(NEXT_ZONE_REACH))
            .map_err(unusable)?;
        let crossings = nav.airspaces_along_where(&[fix.position, ahead], &|airspace| {
            needs_action(airspace) && valid(airspace)
        })?;
        let mut next: Option<(Distance, Arc<Airspace>)> = None;
        for crossing in &crossings {
            for traversal in &crossing.traversals {
                // Beginnt die Linie im Luftraum, ist er nicht der nächste.
                if !traversal.entry.crosses_boundary
                    || fit(&crossing.airspace, traversal.entry.position) == VerticalFit::Clear
                {
                    continue;
                }
                let distance = traversal.entry.distance;
                if next.as_ref().is_none_or(|(nearest, _)| distance < *nearest) {
                    next = Some((distance, Arc::clone(&crossing.airspace)));
                }
            }
        }
        if let Some((distance, airspace)) = next
            && let Ok(time) = speed.time_for(distance)
        {
            return Ok(NextZone::Ahead {
                title: airspace_title(&airspace),
                contact: contact_for(&airspace, points),
                time,
                distance,
                airspace,
            });
        }
    }

    // Kein Luftraum voraus, im Stand oder ohne Kurs: wo das Flugzeug ist.
    let here = nav.airspaces_at(fix.position)?;
    // Sicher darin vor knapp daneben, dann die strengere Art.
    let inside = here
        .iter()
        .filter(|airspace| needs_action(airspace) && valid(airspace))
        .filter_map(|airspace| {
            let vertical = assess(airspace, fix.position);
            let place = match (vertical.fit, vertical.relation) {
                (VerticalFit::Clear, _) => return None,
                (VerticalFit::Within, _) => ZonePlace::Within,
                (VerticalFit::Near, VerticalRelation::Below { .. }) => ZonePlace::JustBelow,
                (VerticalFit::Near, VerticalRelation::Above { .. }) => ZonePlace::JustAbove,
                (VerticalFit::Near, _) => ZonePlace::Unclear,
            };
            Some((airspace, place))
        })
        .max_by_key(|(airspace, place)| (*place == ZonePlace::Within, highest_level(airspace)));
    if let Some((airspace, place)) = inside {
        return Ok(NextZone::Inside {
            title: airspace_title(airspace),
            contact: contact_for(airspace, points),
            place,
            airspace: Arc::clone(airspace),
        });
    }

    // Kein Luftraum, in dem etwas zu tun ist: der FIS-Sektor.
    let sectors: Vec<&Arc<Airspace>> = here
        .iter()
        .filter(|airspace| airspace.kind == AirspaceKind::FisSector && valid(airspace))
        .collect();
    let within: Vec<&Arc<Airspace>> = sectors
        .iter()
        .copied()
        .filter(|airspace| fit(airspace, fix.position) == VerticalFit::Within)
        .collect();
    // Entscheidet die Höhe nicht, kommen alle in Frage, die nicht klar
    // darüber oder darunter liegen.
    let candidates: Vec<&Arc<Airspace>> = if within.is_empty() {
        sectors
            .into_iter()
            .filter(|airspace| fit(airspace, fix.position) != VerticalFit::Clear)
            .collect()
    } else {
        within
    };
    let Some(first) = candidates.first() else {
        return Ok(NextZone::NoFis);
    };
    let contact = contact_for(first, points);
    let frequency = contact.as_ref().map(|contact| contact.frequency);
    let agree = candidates.iter().all(|airspace| {
        contact_for(airspace, points).map(|contact| contact.frequency) == frequency
    });
    if !agree {
        return Ok(NextZone::FisUnclear {
            titles: candidates
                .iter()
                .map(|airspace| airspace.name.trim().to_owned())
                .collect(),
        });
    }
    Ok(NextZone::Fis {
        // Die Sektoren heißen in der Quelle schon „FIS …“.
        title: first.name.trim().to_owned(),
        contact,
        airspace: Arc::clone(first),
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{arrival_minutes, minutes};

    /// PHASE-010: Die Zeit bis zum Zielplatz ist gerundet wie in der Zeile
    /// zum Ziel darüber, nicht abgerundet wie vor einem Luftraum. 8,6
    /// Seemeilen mit 105 kt sind 4 min 55 s: beide Zeilen sagen 5 min.
    #[test]
    fn phase_010_arrival_time_is_rounded_like_the_target_row() {
        assert_eq!(arrival_minutes(Duration::from_secs(295)), "in 5 min");
        assert_eq!(arrival_minutes(Duration::from_secs(269)), "in 4 min");
        assert_eq!(arrival_minutes(Duration::from_secs(270)), "in 5 min");
        assert_eq!(arrival_minutes(Duration::from_secs(30)), "in 1 min");
        assert_eq!(arrival_minutes(Duration::from_secs(29)), "in unter 1 min");
    }

    #[test]
    fn phase_008_time_is_rounded_down_to_minutes() {
        assert_eq!(minutes(Duration::from_secs(0)), "in unter 1 min");
        assert_eq!(minutes(Duration::from_secs(59)), "in unter 1 min");
        assert_eq!(minutes(Duration::from_secs(60)), "in 1 min");
        assert_eq!(minutes(Duration::from_secs(239)), "in 3 min");
        assert_eq!(minutes(Duration::from_secs(240)), "in 4 min");
        assert_eq!(minutes(Duration::from_secs(599)), "in 9 min");
    }
}
