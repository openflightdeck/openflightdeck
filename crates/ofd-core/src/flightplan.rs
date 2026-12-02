//! Der VFR-Flugplan zum offenen Flug (FPL-001).
//!
//! Der Kern baut aus dem Flug, was ein ICAO-Flugplan verlangt: je Etappe
//! einen Entwurf mit allen Feldern, die Meldung zum Aufgeben, sobald nichts
//! mehr fehlt, und die Liste dessen, was fehlt.
//!
//! **Aufgeben kann die App den Flugplan nicht.** Eine offene Schnittstelle
//! der Flugberatung gibt es in Deutschland nicht, und das AIS-Portal der
//! DFS verbietet automatische Zugriffe (siehe `docs/decisions/0012`). Der
//! Pilot gibt den Flugplan selbst auf, im AIS-Portal oder am Telefon, und
//! hält danach hier fest, dass er aufgegeben ist. Ändert sich der Flug
//! danach, sagt die App das: Der aufgegebene Flugplan gilt dann für einen
//! anderen Flug als den geplanten.
//!
//! Wer Pilot ist und wie er zu erreichen ist, bleibt auf dem Gerät. Es
//! steht nur im Flugplan, den der Pilot selbst weitergibt.

use std::time::Duration;

use ofd_flight::{
    FlightPlanDraft, FlightPlanInput, FplAerodrome, FplAircraft, FplPoint, OffBlockTime,
    flight_plan,
};
use ofd_navdata::UtcTime;

use crate::daylight::FlightDaylight;
use crate::flights::FlightStatus;
use crate::plan::{PlannedStage, PlannedWaypoint, RoutePlan, WaypointKind};
use crate::time::{german_moment, unix_seconds, utc_from_unix};

/// Wo der Pilot in Deutschland einen Flugplan aufgibt: das AIS-Portal der
/// DFS. Die App öffnet die Seite nur; sie liest und schreibt dort nichts.
pub const AIS_PORTAL_URL: &str = "https://secais.dfs.de/pilotservice/";

/// So viele Zeichen haben Name und Telefonnummer des Piloten höchstens.
pub const MAX_PILOT_CHARS: usize = 60;

/// So viele Zeichen haben die Bemerkungen zum Flugplan höchstens.
pub const MAX_REMARK_CHARS: usize = 120;

/// Der verantwortliche Pilot, wie er im Flugplan und im Logbuch steht.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PilotInfo {
    /// Name.
    pub name: String,
    /// Telefonnummer, unter der er zu erreichen ist.
    pub phone: String,
}

/// Was der Pilot zum Flugplan dieses Flugs angibt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FplDetails {
    /// Personen an Bord.
    pub persons: Option<u16>,
    /// Ausweichplätze mit ICAO-Ortskennung, höchstens zwei.
    pub alternates: Vec<String>,
    /// Bemerkungen für Feld 18.
    pub remarks: String,
    /// Was der Pilot als aufgegeben festgehalten hat, höchstens einer je
    /// Etappe.
    pub filed: Vec<FiledPlan>,
}

/// Ein Flugplan, den der Pilot als aufgegeben festgehalten hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FiledPlan {
    /// Nummer der Etappe, ab 0.
    pub stage: usize,
    /// Die Meldung, wie sie beim Aufgeben war.
    pub message: String,
    /// Wann der Pilot das festgehalten hat.
    pub at: UtcTime,
    /// Ob die Flugberatung den Flugplan bestätigt hat.
    pub acknowledged: bool,
}

/// Was der Pilot zu einem Flugplan festhält.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilingMark {
    /// Nicht aufgegeben, oder wieder zurückgenommen.
    NotFiled,
    /// Aufgegeben.
    Filed,
    /// Aufgegeben, und die Flugberatung hat bestätigt.
    Acknowledged,
}

impl FilingMark {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::NotFiled => "not-filed",
            Self::Filed => "filed",
            Self::Acknowledged => "acknowledged",
        }
    }

    /// Liest die Kennung aus [`FilingMark::code`].
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "not-filed" => Some(Self::NotFiled),
            "filed" => Some(Self::Filed),
            "acknowledged" => Some(Self::Acknowledged),
            _ => None,
        }
    }
}

/// Wie es um den Flugplan einer Etappe steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilingState {
    /// Der Pilot hat nichts festgehalten.
    NotFiled,
    /// Aufgegeben; die Bestätigung steht aus.
    Filed {
        /// Wann.
        at: UtcTime,
    },
    /// Aufgegeben und bestätigt.
    Acknowledged {
        /// Wann.
        at: UtcTime,
    },
    /// Aufgegeben, aber der Flug ist seitdem geändert: Der Flugplan bei der
    /// Flugberatung stimmt nicht mehr mit dem geplanten Flug überein.
    ChangedSinceFiling {
        /// Wann aufgegeben wurde.
        at: UtcTime,
    },
}

impl FilingState {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::NotFiled => "not-filed",
            Self::Filed { .. } => "filed",
            Self::Acknowledged { .. } => "acknowledged",
            Self::ChangedSinceFiling { .. } => "changed",
        }
    }

    /// Der Stand in Worten.
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Self::NotFiled => "Nicht aufgegeben".to_owned(),
            Self::Filed { at } => {
                format!("Aufgegeben am {}, Bestätigung steht aus", german_moment(at))
            }
            Self::Acknowledged { at } => {
                format!("Aufgegeben am {} und bestätigt", german_moment(at))
            }
            Self::ChangedSinceFiling { at } => format!(
                "Aufgegeben am {}, aber der Flug ist seitdem geändert: Der aufgegebene \
                 Flugplan stimmt nicht mehr. Bei der Flugberatung ändern oder aufheben",
                german_moment(at)
            ),
        }
    }
}

/// Der Flugplan einer Etappe.
#[derive(Debug, Clone, PartialEq)]
pub struct StageFlightPlan {
    /// Nummer der Etappe, ab 0.
    pub stage: usize,
    /// Wo die Etappe beginnt.
    pub from: String,
    /// Wo sie endet.
    pub to: String,
    /// Wann das Flugzeug zu dieser Etappe losrollt, wenn eine Abflugzeit
    /// geplant ist.
    pub off_block: Option<UtcTime>,
    /// Die Felder, die Lücken und die Meldung.
    pub draft: FlightPlanDraft,
    /// Was der Pilot zum Aufgeben festgehalten hat.
    pub filing: FilingState,
}

/// Alles zum Flugplan des offenen Flugs.
#[derive(Debug, Clone, PartialEq)]
pub struct FlightPlanView {
    /// Ein Flugplan je Etappe; leer ohne Route.
    pub stages: Vec<StageFlightPlan>,
    /// Was der Pilot zum Flugplan wissen muss: wo er ihn aufgibt, bis wann,
    /// und wann er nach dem, was die App sieht, Pflicht ist.
    pub hints: Vec<String>,
    /// Ob nach dem, was die App sieht, ein Flugplan Pflicht ist: Flug über
    /// die Grenze oder bei Nacht. `false` heißt nicht, dass keiner nötig
    /// ist.
    pub required: bool,
    /// Die Angaben des Piloten zu diesem Flug.
    pub details: FplDetails,
    /// Die Angaben des Flugzeugs für den Flugplan, wenn es welche gibt.
    pub aircraft: Option<FplAircraft>,
    /// Der Pilot.
    pub pilot: PilotInfo,
    /// Wo aufgegeben wird.
    pub portal_url: &'static str,
}

/// Ein Zeitpunkt, um `after` verschoben.
fn later(time: UtcTime, after: Duration) -> Option<UtcTime> {
    utc_from_unix((unix_seconds(time) + after.as_secs_f64()).floor()).ok()
}

fn off_block_time(time: UtcTime) -> OffBlockTime {
    let seconds = time.seconds_of_day();
    OffBlockTime {
        year: i32::from(time.date().year()),
        month: time.date().month(),
        day: time.date().day(),
        hour: u8::try_from(seconds / 3600).unwrap_or(0),
        minute: u8::try_from(seconds % 3600 / 60).unwrap_or(0),
    }
}

fn aerodrome(waypoint: &PlannedWaypoint) -> Option<FplAerodrome> {
    let airport = waypoint.airport.as_ref()?;
    Some(FplAerodrome {
        icao: airport.icao.clone(),
        name: airport.name.clone(),
        position: airport.position,
    })
}

/// Ein Punkt der Strecke: ein Funkfeuer mit seiner Kennung, alles andere
/// als Koordinate. Meldepunkte heißen an vielen Plätzen gleich und stehen
/// deshalb nicht mit Namen im Flugplan.
fn route_point(waypoint: &PlannedWaypoint) -> FplPoint {
    let ident_like = (2..=3).contains(&waypoint.name.chars().count())
        && waypoint.name.chars().all(|c| c.is_ascii_uppercase());
    if waypoint.kind == WaypointKind::Navaid && ident_like {
        FplPoint::Named(waypoint.name.clone())
    } else {
        FplPoint::Position(waypoint.position)
    }
}

/// Der Staat nach den ersten Buchstaben der ICAO-Ortskennung. Deutschland
/// hat zwei Gruppen, `ED` und `ET`.
fn state_of(icao: &str) -> Option<String> {
    let prefix: String = icao.chars().take(2).collect();
    (prefix.chars().count() == 2).then(|| match prefix.as_str() {
        "ED" | "ET" => "ED".to_owned(),
        _ => prefix,
    })
}

/// Ob der Flug nach den Ortskennungen der Plätze, an denen er landet, über
/// eine Staatsgrenze führt.
fn crosses_border(plan: &RoutePlan) -> bool {
    let states: Vec<String> = plan
        .stages
        .iter()
        .flat_map(|stage| [stage.first_waypoint, stage.last_waypoint])
        .filter_map(|index| plan.waypoints.get(index))
        .filter_map(|waypoint| {
            waypoint
                .airport
                .as_ref()?
                .icao
                .as_deref()
                .and_then(state_of)
        })
        .collect();
    states
        .first()
        .is_some_and(|first| states.iter().any(|state| state != first))
}

fn at_night(daylight: Option<&FlightDaylight>) -> bool {
    daylight.is_some_and(|daylight| {
        daylight.departure_light == ofd_geo::Daylight::Night
            || daylight.arrival_light == ofd_geo::Daylight::Night
    })
}

fn stage_plan(
    index: usize,
    stage: &PlannedStage,
    plan: &RoutePlan,
    flight: &FlightStatus,
    pilot: &PilotInfo,
) -> StageFlightPlan {
    let first = plan.waypoints.get(stage.first_waypoint);
    let last = plan.waypoints.get(stage.last_waypoint);
    let profile = flight.aircraft.as_ref().map(|aircraft| &aircraft.profile);
    let details = &flight.extras.flight_plan;
    let off_block = match (flight.setup.departure, stage.departs_after) {
        (Some(departure), Some(after)) => later(departure, after),
        // Die erste Etappe beginnt zur Abflugzeit, auch ohne Navlog.
        (Some(departure), None) if index == 0 => Some(departure),
        _ => None,
    };
    let route = plan
        .waypoints
        .iter()
        .enumerate()
        .filter(|(at, _)| *at > stage.first_waypoint && *at < stage.last_waypoint)
        .map(|(_, waypoint)| route_point(waypoint))
        .collect();
    // Die Höchstflugdauer gilt nur mit dem, was der Pilot als Kraftstoff an
    // Bord angegeben hat. Ein angenommener voller Tank wäre geraten.
    let endurance = stage
        .fuel
        .as_ref()
        .filter(|fuel| !fuel.assumed_full)
        .map(ofd_flight::FuelPlan::endurance);
    let input = FlightPlanInput {
        registration: profile.and_then(|profile| profile.registration.clone()),
        aircraft: flight
            .aircraft
            .as_ref()
            .and_then(|aircraft| aircraft.flight_plan.clone()),
        departure: first.and_then(aerodrome),
        destination: last.and_then(aerodrome),
        off_block: off_block.map(off_block_time),
        cruise_speed: profile.and_then(|profile| profile.cruise_speed),
        route,
        elapsed: stage.navlog.as_ref().map(|navlog| navlog.total_time),
        alternates: details.alternates.clone(),
        endurance,
        persons: details.persons,
        pilot: Some(pilot.name.clone()).filter(|name| !name.trim().is_empty()),
        phone: Some(pilot.phone.clone()).filter(|phone| !phone.trim().is_empty()),
        remarks: Some(details.remarks.clone()).filter(|remarks| !remarks.trim().is_empty()),
    };
    let draft = flight_plan(&input);
    let filing = match details.filed.iter().find(|filed| filed.stage == index) {
        None => FilingState::NotFiled,
        Some(filed) if draft.message.as_deref() != Some(filed.message.as_str()) => {
            FilingState::ChangedSinceFiling { at: filed.at }
        }
        Some(filed) if filed.acknowledged => FilingState::Acknowledged { at: filed.at },
        Some(filed) => FilingState::Filed { at: filed.at },
    };
    let name = |waypoint: Option<&PlannedWaypoint>| {
        waypoint.map_or_else(|| "?".to_owned(), |waypoint| waypoint.name.clone())
    };
    StageFlightPlan {
        stage: index,
        from: name(first),
        to: name(last),
        off_block,
        draft,
        filing,
    }
}

/// Der Flugplan zum offenen Flug: je Etappe ein Entwurf.
#[must_use]
pub(crate) fn flight_plans(
    plan: Option<&RoutePlan>,
    flight: &FlightStatus,
    pilot: &PilotInfo,
) -> FlightPlanView {
    let stages: Vec<StageFlightPlan> = plan
        .map(|plan| {
            plan.stages
                .iter()
                .enumerate()
                .map(|(index, stage)| stage_plan(index, stage, plan, flight, pilot))
                .collect()
        })
        .unwrap_or_default();
    let border = plan.is_some_and(crosses_border);
    let night = at_night(plan.and_then(|plan| plan.daylight.as_ref()));
    let mut hints = Vec::new();
    if border {
        hints.push(
            "Der Flug führt über eine Staatsgrenze: Dafür ist in der Regel ein Flugplan \
             Pflicht (SERA.4001)."
                .to_owned(),
        );
    }
    if night {
        hints.push(
            "Abflug oder Ankunft liegen in der Nacht: Für einen VFR-Flug bei Nacht, der die \
             Umgebung des Flugplatzes verlässt, ist ein Flugplan Pflicht (SERA.5005)."
                .to_owned(),
        );
    }
    hints.push(
        "Aufgegeben wird der Flugplan bei der Flugberatung der DFS, im AIS-Portal oder am \
         Telefon. Die App gibt ihn nicht auf; sie stellt ihn zusammen."
            .to_owned(),
    );
    hints.push(
        "Ein Flugplan für einen Flug über die Grenze oder mit Flugverkehrskontrolle muss \
         mindestens 60 Minuten vor dem Abflug aufgegeben sein (SERA.4001). Alle Uhrzeiten \
         im Flugplan sind UTC; die Abflugzeit im Flugplan ist die geplante Abflugzeit."
            .to_owned(),
    );
    if stages.len() > 1 {
        hints.push(
            "Jede Etappe ist ein eigener Flug und braucht ihren eigenen Flugplan.".to_owned(),
        );
    }
    FlightPlanView {
        stages,
        hints,
        required: border || night,
        details: flight.extras.flight_plan.clone(),
        aircraft: flight
            .aircraft
            .as_ref()
            .and_then(|aircraft| aircraft.flight_plan.clone()),
        pilot: pilot.clone(),
        portal_url: AIS_PORTAL_URL,
    }
}
