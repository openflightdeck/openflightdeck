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
    FlightPlanDraft, FlightPlanInput, FplAerodrome, FplAircraft, FplGap, FplPoint, OffBlockTime,
    flight_plan,
};
use ofd_navdata::UtcTime;

use crate::daylight::FlightDaylight;
use crate::flights::{AircraftId, FlightStatus};
use crate::plan::{PlannedStage, PlannedWaypoint, RoutePlan, WaypointKind};
use crate::plan_page::PlanStep;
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

/// Eine Eingabe auf der Seite „Flugplan“ (FPL-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FplField {
    /// Personen an Bord.
    Persons,
    /// Ausweichplätze.
    Alternates,
    /// Name des verantwortlichen Piloten.
    PilotName,
    /// ICAO-Typenbezeichnung des Flugzeugs.
    TypeDesignator,
    /// Muster in Worten, zu `ZZZZ`.
    TypeName,
    /// Feld 10a: Funk und Navigation.
    Equipment,
    /// Feld 10b: Transponder.
    Surveillance,
    /// Farbe und Markierungen.
    Colour,
}

impl FplField {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Persons => "persons",
            Self::Alternates => "alternates",
            Self::PilotName => "pilot-name",
            Self::TypeDesignator => "type-designator",
            Self::TypeName => "type-name",
            Self::Equipment => "equipment",
            Self::Surveillance => "surveillance",
            Self::Colour => "colour",
        }
    }

    /// Der Abschnitt der Seite, in dem die Eingabe steht.
    #[must_use]
    pub fn section(self) -> &'static str {
        match self {
            Self::Persons | Self::Alternates => "Angaben zu diesem Flug",
            Self::PilotName => "Pilot",
            Self::TypeDesignator
            | Self::TypeName
            | Self::Equipment
            | Self::Surveillance
            | Self::Colour => "Flugzeug",
        }
    }
}

/// Eine Eingabe in der Planung, zu der eine Lücke im Flugplan führt
/// (FPL-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanEntry {
    /// Die Wegpunkte der Route.
    Route,
    /// Die Abflugzeit.
    Departure,
    /// Die Auswahl des Flugzeugs.
    Aircraft,
    /// Kraftstoff an Bord.
    FuelOnBoard,
    /// Das Navlog: Dort steht, warum es keines gibt.
    Navlog,
}

impl PlanEntry {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Route => "route",
            Self::Departure => "departure",
            Self::Aircraft => "aircraft",
            Self::FuelOnBoard => "fuel-on-board",
            Self::Navlog => "navlog",
        }
    }

    /// Der Schritt der Planung, in dem die Eingabe steht.
    #[must_use]
    pub fn step(self) -> PlanStep {
        match self {
            Self::Route | Self::Departure => PlanStep::Route,
            Self::Aircraft | Self::FuelOnBoard => PlanStep::Aircraft,
            Self::Navlog => PlanStep::Navlog,
        }
    }
}

/// Eine Eingabe in den Angaben eines Flugzeugs, zu der eine Lücke im
/// Flugplan führt (FPL-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AircraftEntry {
    /// Das Kennzeichen.
    Registration,
    /// Die Reisegeschwindigkeit.
    CruiseSpeed,
    /// Der Verbrauch im Reiseflug.
    FuelFlow,
}

impl AircraftEntry {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Registration => "registration",
            Self::CruiseSpeed => "cruise-speed",
            Self::FuelFlow => "fuel-flow",
        }
    }
}

/// Wo der Pilot einträgt, was dem Flugplan fehlt (FPL-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FplTarget {
    /// Eine Eingabe auf der Seite „Flugplan“ selbst.
    Field(FplField),
    /// Eine Eingabe in der Planung; ihr Schritt ist [`PlanEntry::step`].
    Plan(PlanEntry),
    /// Eine Eingabe in den Angaben des gewählten Flugzeugs.
    Aircraft {
        /// Das Flugzeug.
        aircraft: AircraftId,
        /// Die Eingabe.
        entry: AircraftEntry,
    },
}

impl FplTarget {
    /// Wohin der Tipp führt, in Worten: So steht es an der Zeile, damit
    /// niemand rät, was passiert.
    #[must_use]
    pub fn place(self) -> String {
        match self {
            Self::Field(field) => format!("Eintragen unter „{}“", field.section()),
            Self::Plan(entry) => {
                format!(
                    "Eintragen in der Planung, Schritt „{}“",
                    entry.step().label()
                )
            }
            Self::Aircraft { .. } => "Eintragen in den Angaben des Flugzeugs".to_owned(),
        }
    }
}

/// Eine Lücke im Flugplan einer Etappe mit dem, was der Pilot dazu wissen
/// muss: was genau fehlt und wo er es einträgt (FPL-002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FplGapNote {
    /// Die Lücke.
    pub gap: FplGap,
    /// Die Angabe, die fehlt, in wenigen Worten, z.B. `Kraftstoff an Bord`:
    /// So steht sie am Feld des Formulars.
    pub subject: String,
    /// Was fehlt und warum, in einem Satz.
    pub text: String,
    /// Wo es eingetragen wird.
    pub target: FplTarget,
    /// Was dem Flugplan fehlt, wenn es mit anderem aufgezählt wird, z.B.
    /// `Flugzeit`.
    pub what: String,
    /// Der Grund, wenn ihn mehrere Lücken teilen können, als ganzer Satz
    /// ohne Punkt, z.B. `Für den Flug ist kein Flugzeug gewählt`.
    pub cause: Option<String>,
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
    /// Zu jeder Lücke aus `draft.gaps`, in derselben Reihenfolge: was
    /// genau fehlt und wo es eingetragen wird (FPL-002).
    pub notes: Vec<FplGapNote>,
    /// Was der Pilot zum Aufgeben festgehalten hat.
    pub filing: FilingState,
}

impl StageFlightPlan {
    /// Die Notiz zu einer Lücke; `None`, wenn der Etappe das nicht fehlt.
    #[must_use]
    pub fn note(&self, gap: FplGap) -> Option<&FplGapNote> {
        self.notes.iter().find(|note| note.gap == gap)
    }

    /// Die Zeilen, die oben auf der Seite „Flugplan“ sagen, was fehlt.
    /// Haben mehrere Lücken denselben Grund und denselben Ort der Eingabe,
    /// stehen sie in einer Zeile: der Grund, dann was davon abhängt. Die
    /// Zeile trägt die erste dieser Lücken; `flightplan.resolve` führt mit
    /// ihr dorthin, wohin jede von ihnen führt. Alle anderen Lücken stehen
    /// da wie in `notes`.
    #[must_use]
    pub fn warnings(&self) -> Vec<FplGapNote> {
        let shares = |a: &FplGapNote, b: &FplGapNote| {
            a.cause.is_some() && a.cause == b.cause && a.target == b.target
        };
        let mut warnings = Vec::new();
        for (index, note) in self.notes.iter().enumerate() {
            let group: Vec<&FplGapNote> = self
                .notes
                .iter()
                .filter(|other| shares(note, other))
                .collect();
            let Some(cause) = note.cause.as_deref().filter(|_| group.len() > 1) else {
                warnings.push(note.clone());
                continue;
            };
            // Nur an der Stelle der ersten Lücke der Gruppe.
            if self.notes.iter().position(|other| shares(note, other)) != Some(index) {
                continue;
            }
            let what: Vec<&str> = group.iter().map(|other| other.what.as_str()).collect();
            let what = what.join(", ");
            warnings.push(FplGapNote {
                text: format!("{cause}. Davon hängen ab: {what}"),
                what,
                ..note.clone()
            });
        }
        warnings
    }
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

/// Ob der Kraftstoff an Bord beim Abflug zu einer Etappe auf eine Angabe
/// des Piloten zurückgeht: bei der ersten auf „Kraftstoff an Bord“, bei
/// jeder weiteren auf das, was er für den Platz davor als getankt angegeben
/// hat, sonst auf den Rest der Etappe davor, wenn der seinerseits auf einer
/// Angabe beruht. Ein voller Tank, den die Planung nur annimmt, zählt nicht,
/// und auch nicht, was aus ihm gerechnet ist.
fn fuel_is_stated(plan: &RoutePlan, index: usize) -> bool {
    (0..=index).rev().find_map(|at| {
        let stage = plan.stages.get(at)?;
        if at == 0 {
            Some(stage.fuel.as_ref().is_some_and(|fuel| !fuel.assumed_full))
        } else {
            stage.fuel_on_departure.map(|_| true)
        }
    }) == Some(true)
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
    let fuel_stated = fuel_is_stated(plan, index);
    let endurance = stage
        .fuel
        .as_ref()
        .filter(|_| fuel_stated)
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
    let notes = draft
        .gaps
        .iter()
        .map(|gap| gap_note(*gap, index, stage, flight, fuel_stated))
        .collect();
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
        notes,
        filing,
    }
}

/// Der Grund, aus dem es ohne Reisegeschwindigkeit kein Navlog gibt.
const NO_CRUISE_SPEED: &str = "Beim Flugzeug fehlt die Reisegeschwindigkeit";

/// Was zu einer Lücke zu sagen ist: Der Kern weiß, warum die Angabe fehlt,
/// und nennt genau das und den Ort, an dem sie eingetragen wird (FPL-002).
/// Was vom Flugzeug kommt, führt ohne gewähltes Flugzeug zur Auswahl des
/// Flugzeugs.
fn gap_note(
    gap: FplGap,
    index: usize,
    stage: &PlannedStage,
    flight: &FlightStatus,
    fuel_stated: bool,
) -> FplGapNote {
    let aircraft = flight.aircraft.as_ref();
    let note = |subject: &str, what: &str, cause: Option<&str>, text: String, target: FplTarget| {
        FplGapNote {
            gap,
            subject: subject.to_owned(),
            text,
            target,
            what: what.to_owned(),
            cause: cause.map(str::to_owned),
        }
    };
    let plain =
        |target: FplTarget| note(gap.subject(), gap.subject(), None, gap.to_string(), target);
    // Kein Flugzeug gewählt: Dann fehlt nicht die einzelne Angabe, sondern
    // das Flugzeug, und dorthin führt der Tipp.
    let choose = |what: &str| {
        let cause = "Für den Flug ist kein Flugzeug gewählt";
        note(
            "Flugzeug",
            what,
            Some(cause),
            format!("{what} fehlt: {cause}"),
            FplTarget::Plan(PlanEntry::Aircraft),
        )
    };
    // Kein Navlog: Fehlt die Reisegeschwindigkeit, liegt es an ihr; sonst
    // sagt das Navlog selbst, warum es keines gibt.
    let no_navlog = |what: &str| match aircraft {
        None => choose(what),
        Some(aircraft) if aircraft.profile.cruise_speed.is_none() => note(
            "Reisegeschwindigkeit",
            what,
            Some(NO_CRUISE_SPEED),
            format!("{what} fehlt, weil es kein Navlog gibt: {NO_CRUISE_SPEED}"),
            FplTarget::Aircraft {
                aircraft: aircraft.id,
                entry: AircraftEntry::CruiseSpeed,
            },
        ),
        Some(_) => note(
            "Navlog",
            what,
            Some("Es gibt kein Navlog"),
            format!("{what} fehlt, weil es kein Navlog gibt"),
            FplTarget::Plan(PlanEntry::Navlog),
        ),
    };
    match gap {
        FplGap::Registration => match aircraft {
            None => choose("Kennzeichen"),
            Some(aircraft) => plain(FplTarget::Aircraft {
                aircraft: aircraft.id,
                entry: AircraftEntry::Registration,
            }),
        },
        FplGap::Aircraft => match aircraft {
            None => choose("Typ, Ausrüstung und Farbe"),
            Some(_) => plain(FplTarget::Field(FplField::TypeDesignator)),
        },
        FplGap::TypeName => plain(FplTarget::Field(FplField::TypeName)),
        FplGap::Equipment => plain(FplTarget::Field(FplField::Equipment)),
        FplGap::Surveillance => plain(FplTarget::Field(FplField::Surveillance)),
        FplGap::Colour => plain(FplTarget::Field(FplField::Colour)),
        FplGap::Alternate => plain(FplTarget::Field(FplField::Alternates)),
        FplGap::Persons => plain(FplTarget::Field(FplField::Persons)),
        FplGap::Pilot => plain(FplTarget::Field(FplField::PilotName)),
        FplGap::Departure | FplGap::Destination | FplGap::RouteTooLong => {
            plain(FplTarget::Plan(PlanEntry::Route))
        }
        FplGap::OffBlock => {
            if flight.setup.departure.is_none() {
                plain(FplTarget::Plan(PlanEntry::Departure))
            } else {
                // Die Abflugzeit des Flugs steht; die dieser Etappe ergibt
                // sich erst aus dem Navlog davor.
                no_navlog("Abflugzeit dieser Etappe")
            }
        }
        FplGap::Speed => match aircraft {
            None => choose("Reisegeschwindigkeit"),
            Some(aircraft) => note(
                gap.subject(),
                "Geschwindigkeit in Feld 15",
                Some(NO_CRUISE_SPEED),
                "Reisegeschwindigkeit fehlt beim Flugzeug".to_owned(),
                FplTarget::Aircraft {
                    aircraft: aircraft.id,
                    entry: AircraftEntry::CruiseSpeed,
                },
            ),
        },
        FplGap::Elapsed => no_navlog("Flugzeit"),
        FplGap::Endurance => {
            let what = "Höchstflugdauer";
            match aircraft {
                None => choose(what),
                Some(aircraft) if aircraft.profile.fuel_flow.is_none() => note(
                    "Verbrauch im Reiseflug",
                    what,
                    None,
                    format!("{what} fehlt: Beim Flugzeug fehlt der Verbrauch im Reiseflug"),
                    FplTarget::Aircraft {
                        aircraft: aircraft.id,
                        entry: AircraftEntry::FuelFlow,
                    },
                ),
                Some(_) if stage.navlog.is_none() => no_navlog(what),
                // Angegeben, aber nicht zu gebrauchen: mehr, als der Tank
                // des inzwischen gewählten Flugzeugs fasst, oder eine
                // Dauer, die nicht in vier Ziffern passt.
                Some(_) if fuel_stated || (index == 0 && flight.setup.fuel_on_board.is_some()) => {
                    note(
                        "Kraftstoff an Bord",
                        what,
                        None,
                        format!(
                            "{what} fehlt: Mit dem angegebenen Kraftstoff an Bord lässt sie \
                             sich nicht rechnen. Die Angabe prüfen"
                        ),
                        FplTarget::Plan(PlanEntry::FuelOnBoard),
                    )
                }
                // Verbrauch und Navlog sind da: Es fehlt die Angabe des
                // Piloten, wie viel Kraftstoff an Bord ist. Der volle Tank,
                // mit dem die Planung ersatzweise rechnet, gilt im Flugplan
                // nicht.
                Some(_) => note(
                    "Kraftstoff an Bord",
                    what,
                    None,
                    if index == 0 {
                        format!(
                            "{what} fehlt: Kraftstoff an Bord ist nicht angegeben. Einen \
                             vollen Tank nimmt die App für den Flugplan nicht an"
                        )
                    } else {
                        format!(
                            "{what} fehlt: Kraftstoff an Bord ist weder für den Abflug noch \
                             für diese Etappe angegeben. Einen vollen Tank nimmt die App für \
                             den Flugplan nicht an"
                        )
                    },
                    FplTarget::Plan(PlanEntry::FuelOnBoard),
                ),
            }
        }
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
