//! Planen: Wegpunkte auflösen, Route bauen, Lufträume entlang der Route
//! bestimmen, Navlog rechnen, die Route bearbeiten, sichern und
//! wiederherstellen.
//!
//! Die Commands dazu stehen in [`crate::command`]; hier liegt, was sie tun.

use std::sync::Arc;
use std::time::Duration;

use ofd_alerts::{
    AltitudePlan, CorridorSample, Ground, PlannedCrossing, TerrainClearance, planned_crossing,
    sample_corridor, terrain_clearance, terrain_range,
};
use ofd_flight::{
    FuelError, FuelPlan, FuelVolume, Navlog, NavlogError, Performance, Route, RouteError,
    SpeedUnit, StagedNavlog, Stopover, VerticalPlan, Waypoint, Wind, staged_fuel_plan,
};
use ofd_geo::{LatLon, direct, inverse};
use ofd_navdata::{
    Airport, AirspaceCrossing, CalendarDate, NavStore, Origin, Source, TerrainStore, UtcTime,
};
use ofd_units::{AltitudeAmsl, Distance, Qnh};
use serde::{Deserialize, Serialize};

use crate::command::{CoreError, WaypointRef};
use crate::daylight::{FlightDaylight, flight_daylight};
use crate::frequencies::{FrequencyEntry, frequency_plan};
use crate::moving_map::magnetic_variation;
use crate::points::{NamedPoint, PointIndex, PointKey, PointKind};
use crate::state::DataStatus;
use crate::time::{Clock, unix_seconds};
use crate::winds::{WindsBook, WindsGap, WindsNeed, WindsOrigin, sample_points};
use crate::wording;

/// Längstes Stück, in das die Linie der Route für die Karte geteilt wird.
/// Die Karte verbindet zwei Stützpunkte gerade; bei dieser Länge weicht das
/// in Deutschland um weniger als drei Meter von der gerechneten Verbindung
/// ab (PLN-003 verlangt 50 m).
pub const ROUTE_LINE_STEP_M: f64 = 10_000.0;

/// Liegt ein wiederhergestellter Punkt in den neuen Daten weiter als so
/// viele Meter von seiner gesicherten Lage, wird das gemeldet.
pub const MOVED_POINT_M: f64 = 100.0;

/// Fassung des Formats, in dem eine Route gesichert wird.
const SNAPSHOT_FORMAT: u32 = 1;

/// Länger steht ein Flugzeug bei einer Zwischenlandung nicht am Boden:
/// Danach ist es ein neuer Flug.
pub const MAX_GROUND_TIME: Duration = Duration::from_secs(24 * 3600);

/// Eine Zwischenlandung an einem Wegpunkt der Route (FLT-006).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct PlannedStop {
    /// Zeit am Boden zwischen Landung und Abheben.
    pub ground_time: Duration,
    /// Kraftstoff an Bord vor dem Anlassen zum Weiterflug, wenn dort getankt
    /// wird. `None` heißt: Es bleibt, was bei der Landung im Tank ist.
    pub fuel_on_departure: Option<FuelVolume>,
}

/// Was ein Wegpunkt der Route ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaypointKind {
    /// Ein Flugplatz aus den Daten.
    Airport,
    /// Ein Funkfeuer aus den Daten.
    Navaid,
    /// Ein Meldepunkt aus den Daten.
    ReportingPoint,
    /// Ein Ort, der nur durch seine Koordinaten bestimmt ist.
    Position,
    /// Die eigene Position in dem Augenblick, in dem Direct-To gewählt
    /// wurde.
    Ownship,
}

/// Ein Wegpunkt der Route mit dem, was die Daten über ihn sagen.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedWaypoint {
    /// Kurze Bezeichnung für Route und Navlog, z.B. `EDAZ` oder
    /// `EDDB NOVEMBER 1`.
    pub name: String,
    /// Was der Punkt ist, in Worten.
    pub description: String,
    /// Lage.
    pub position: LatLon,
    /// Art des Wegpunkts.
    pub kind: WaypointKind,
    /// Bezeichnung des Datensatzes, wenn der Wegpunkt aus den Daten stammt.
    pub key: Option<PointKey>,
    /// Herkunft des Datensatzes, wenn der Wegpunkt aus den Daten stammt.
    pub origin: Option<Origin>,
    /// Der Flugplatz, wenn der Wegpunkt einer ist.
    pub airport: Option<Arc<Airport>>,
    /// Die Zwischenlandung, wenn der Pilot hier landet (FLT-006). Sie zählt
    /// nur an einem Flugplatz zwischen dem ersten und dem letzten Wegpunkt;
    /// siehe [`PlannedWaypoint::lands`].
    pub stop: Option<PlannedStop>,
}

impl PlannedWaypoint {
    /// Wegpunkt zu einem benannten Punkt der Daten.
    #[must_use]
    pub fn from_point(point: &NamedPoint) -> Self {
        Self {
            name: point.label(),
            description: point.description(),
            position: point.position(),
            kind: match point.kind() {
                PointKind::Airport => WaypointKind::Airport,
                PointKind::Navaid => WaypointKind::Navaid,
                PointKind::ReportingPoint => WaypointKind::ReportingPoint,
            },
            key: Some(point.key()),
            origin: Some(point.origin().clone()),
            airport: match point {
                NamedPoint::Airport(airport) => Some(Arc::clone(airport)),
                _ => None,
            },
            stop: None,
        }
    }

    /// Wegpunkt an einem Ort ohne Namen.
    #[must_use]
    pub fn at(position: LatLon) -> Self {
        Self {
            name: position.to_string(),
            description: "Koordinate".to_owned(),
            position,
            kind: WaypointKind::Position,
            key: None,
            origin: None,
            airport: None,
            stop: None,
        }
    }

    fn ownship(position: LatLon) -> Self {
        Self {
            name: "Position".to_owned(),
            description: "Eigene Position beim Start von Direct-To".to_owned(),
            position,
            kind: WaypointKind::Ownship,
            key: None,
            origin: None,
            airport: None,
            stop: None,
        }
    }

    /// Ob beide denselben Ort meinen: denselben Datensatz oder Orte, die
    /// weniger als einen Meter auseinanderliegen.
    pub(crate) fn same_place(&self, other: &Self) -> bool {
        match (&self.key, &other.key) {
            (Some(a), Some(b)) if a == b => true,
            _ => {
                inverse(self.position, other.position).is_ok_and(|line| line.distance.as_m() < 1.0)
            }
        }
    }
}

/// Die Zwischenlandungen einer Folge von Wegpunkten: jeder Flugplatz
/// zwischen dem ersten und dem letzten Wegpunkt, an dem der Pilot landet,
/// mit seiner Nummer ab 0.
pub(crate) fn landings(waypoints: &[PlannedWaypoint]) -> Vec<(usize, PlannedStop)> {
    let last = waypoints.len().saturating_sub(1);
    waypoints
        .iter()
        .enumerate()
        .filter(|(index, waypoint)| *index > 0 && *index < last && waypoint.airport.is_some())
        .filter_map(|(index, waypoint)| Some((index, waypoint.stop?)))
        .collect()
}

/// Mit welchem Wind das Navlog gerechnet ist (WX-004).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WindBasis {
    /// Mit dem Wind, den der Pilot für die ganze Route angegeben hat. Er
    /// geht der Vorhersage vor.
    Manual(Wind),
    /// Mit dem Höhenwind aus der Vorhersage in der geplanten Flughöhe, je
    /// Leg; die Winde stehen an den Legs des Navlogs.
    Forecast(WindsOrigin),
    /// Mit Windstille: Der Pilot hat keinen Wind angegeben, und mit der
    /// Vorhersage lässt sich nicht rechnen, aus dem genannten Grund.
    Calm(WindsGap),
}

impl WindBasis {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(&self) -> &'static str {
        match self {
            Self::Manual(_) => "manual",
            Self::Forecast(_) => "forecast",
            Self::Calm(_) => "calm",
        }
    }

    /// Womit gerechnet ist, in einem Satz, mit Quelle und Stand der
    /// Vorhersage. Er steht neben dem Navlog.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::Manual(wind) => format!(
                "Wind von Hand angegeben: {:03.0}°/{:.0} kt auf allen Legs",
                wind.from.as_degrees(),
                wind.speed.as_kt()
            ),
            Self::Forecast(origin) => format!(
                "Höhenwind je Leg aus der Vorhersage in der geplanten Flughöhe: {}, Modell {}, \
                 geladen am {}",
                crate::winds::WINDS_SOURCE,
                crate::winds::WINDS_MODEL_NAME,
                crate::time::german_moment(origin.fetched)
            ),
            Self::Calm(gap) => format!("Mit Windstille gerechnet: {gap}"),
        }
    }
}

/// Eine Etappe des geplanten Flugs (FLT-006): von einer Landung zur
/// nächsten.
#[derive(Debug, Clone, PartialEq)]
pub struct PlannedStage {
    /// Nummer des ersten Wegpunkts der Etappe, ab 0.
    pub first_waypoint: usize,
    /// Nummer des letzten Wegpunkts der Etappe, ab 0.
    pub last_waypoint: usize,
    /// Das Navlog der Etappe, wenn eines gerechnet ist.
    pub navlog: Option<Navlog>,
    /// Zeit vom ersten Abheben bis zum Abheben zu dieser Etappe, wenn ein
    /// Navlog gerechnet ist.
    pub departs_after: Option<Duration>,
    /// Zeit am Boden nach der Landung dieser Etappe; null bei der letzten.
    pub ground_time: Duration,
    /// Was der Pilot vor dieser Etappe als getankt angegeben hat; bei der
    /// ersten `None`.
    pub fuel_on_departure: Option<FuelVolume>,
    /// Das Urteil zum Kraftstoff dieser Etappe, wenn es eines gibt.
    pub fuel: Option<FuelPlan>,
}

/// Womit das Navlog rechnet. Seit M7c kommen Geschwindigkeit, Verbrauch und
/// Reserve aus dem gewählten Flugzeug, der Wind aus dem Flug.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Planning {
    /// Geschwindigkeit, Verbrauch und Reserve.
    pub performance: Performance,
    /// Wind für die ganze Route; `None` heißt Windstille.
    pub wind: Option<Wind>,
    /// Der Zeitpunkt, für den geplant wird: die Abflugzeit, sonst der
    /// Augenblick der letzten Angabe. Sein Datum bestimmt die Missweisung im
    /// Navlog.
    pub clock: Clock,
}

/// Warum der Kraftstoff nicht beurteilt ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FuelGap {
    /// Es gibt kein Navlog: kein Flugzeug gewählt, keine
    /// Reisegeschwindigkeit, oder der Wind lässt die Route nicht zu.
    NoNavlog,
    /// Das Flugzeug nennt keinen Verbrauch.
    NoFuelFlow,
    /// Der Pilot hat nicht angegeben, was an Bord ist, und das Flugzeug
    /// nennt keinen Tankinhalt.
    NoAmount,
}

impl std::fmt::Display for FuelGap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NoNavlog => "ohne Navlog keine Flugzeit",
            Self::NoFuelFlow => "das Flugzeug nennt keinen Verbrauch",
            Self::NoAmount => "weder Kraftstoff an Bord angegeben noch ein Tankinhalt im Flugzeug",
        })
    }
}

/// Der Kraftstoff eines geplanten Flugs (FUEL-001).
#[derive(Debug, Clone, PartialEq)]
pub enum FuelState {
    /// Nicht beurteilt, mit dem Grund.
    NotAssessed(FuelGap),
    /// Beurteilt.
    Assessed(FuelPlan),
    /// Die Angabe passt nicht zum Flugzeug: mehr an Bord, als der Tank
    /// fasst.
    Rejected(FuelError),
}

impl FuelState {
    /// Das Ergebnis in einem Satz, z.B. `Reserve eingehalten` oder
    /// `Kraftstoff nicht ausreichend: Bis zum Ziel fehlen 5 l, mit Reserve
    /// 26 l`. Fehlende Mengen sind auf ganze Liter aufgerundet. Die Begriffe
    /// stehen in [`crate::wording`] (UX-008).
    #[must_use]
    pub fn headline(&self) -> String {
        let up = |volume: FuelVolume| format!("{:.0} l", volume.as_liters().ceil());
        match self {
            Self::NotAssessed(gap) => format!("Nicht beurteilt: {gap}"),
            Self::Rejected(err) => format!("Nicht beurteilt: {err}"),
            Self::Assessed(plan) => match plan.verdict {
                ofd_flight::FuelVerdict::Sufficient => wording::FUEL_RESERVE_KEPT.to_owned(),
                ofd_flight::FuelVerdict::IntoReserve { .. } => format!(
                    "{}: für die volle Reserve fehlen {}",
                    wording::FUEL_RESERVE_USED,
                    up(plan.short_of_reserve)
                ),
                ofd_flight::FuelVerdict::Insufficient { missing } => format!(
                    "{}: Bis zum Ziel fehlen {}, mit Reserve {}",
                    wording::FUEL_INSUFFICIENT,
                    up(missing),
                    up(plan.short_of_reserve)
                ),
            },
        }
    }

    /// Das Urteil, wenn es eines gibt.
    #[must_use]
    pub fn assessed(&self) -> Option<&FuelPlan> {
        match self {
            Self::Assessed(plan) => Some(plan),
            Self::NotAssessed(_) | Self::Rejected(_) => None,
        }
    }
}

/// Das Navlog einer geplanten Route.
#[derive(Debug, Clone, PartialEq)]
pub enum NavlogState {
    /// Es sind keine Reisegeschwindigkeit und kein Wind angegeben.
    NotRequested,
    /// Das Navlog.
    Computed(Box<Navlog>),
    /// Mit den Angaben lässt sich die Route nicht fliegen, etwa weil der
    /// Wind stärker ist als die Reisegeschwindigkeit.
    Failed(NavlogError),
}

impl NavlogState {
    /// Das Navlog, wenn es gerechnet ist.
    #[must_use]
    pub fn computed(&self) -> Option<&Navlog> {
        match self {
            Self::Computed(navlog) => Some(navlog),
            Self::NotRequested | Self::Failed(_) => None,
        }
    }
}

/// Ergebnis von `route.plan` und der Stand einer Route mit mindestens zwei
/// Wegpunkten.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutePlan {
    /// Die Route mit Legs.
    pub route: Route,
    /// Die Wegpunkte mit dem, was die Daten über sie sagen; einer je
    /// Wegpunkt der Route.
    pub waypoints: Vec<PlannedWaypoint>,
    /// Zu jedem Wegpunkt der Route der Flugplatz, wenn er einer ist.
    pub airports: Vec<Option<Airport>>,
    /// Alle Lufträume, deren seitliche Grenze die Route kreuzt oder enthält,
    /// ohne Rücksicht auf die Flughöhe, geordnet nach dem ersten Eintritt.
    /// Jeder trägt seine Herkunft.
    pub airspaces: Vec<AirspaceCrossing>,
    /// Das Navlog, wenn Angaben dafür vorliegen.
    pub navlog: NavlogState,
    /// Das Urteil zum Kraftstoff (FUEL-001). Bei mehreren Etappen das
    /// schlechteste aller Etappen; je Etappe steht es in `stages`.
    pub fuel: FuelState,
    /// Die Etappen des Flugs (FLT-006), mindestens eine. Ohne
    /// Zwischenlandung ist die eine Etappe der ganze Flug.
    pub stages: Vec<PlannedStage>,
    /// Mit welchem Wind das Navlog gerechnet ist (WX-004).
    pub wind: WindBasis,
    /// Zeit vom ersten Abheben bis zur letzten Landung: Flugzeit und die
    /// Zeit am Boden bei den Zwischenlandungen. `None` ohne Navlog.
    pub duration: Option<Duration>,
    /// Die Einheit, in der Geschwindigkeiten zu diesem Plan stehen
    /// (ACFT-005): die des gewählten Flugzeugs, ohne Flugzeug Knoten. Das
    /// Navlog selbst hängt nicht von ihr ab.
    pub speed_unit: SpeedUnit,
    /// Die geplante Reiseflughöhe, wenn eine angegeben ist.
    pub cruise: Option<AltitudeAmsl>,
    /// Das QNH, mit dem Grenzen als Flugfläche verglichen sind, wenn eines
    /// gesetzt ist.
    pub qnh: Option<Qnh>,
    /// Zu jedem Luftraum in `airspaces`, wie die geplante Flughöhe zu ihm
    /// liegt (PLN-005). `None` ohne geplante Flughöhe: Dann sind die
    /// Lufträume nicht nach Höhe beurteilt.
    pub altitudes: Option<Vec<PlannedCrossing>>,
    /// Das Gelände entlang der Route, wenn ein Geländepaket geladen ist.
    pub terrain: Option<RouteTerrain>,
    /// Abflug und Ankunft gegen das Tageslicht (PLN-007). `None` ohne
    /// Abflugzeit und ohne Navlog.
    pub daylight: Option<FlightDaylight>,
    /// Die Frequenzen in Flugreihenfolge (PLN-008): Startplatz,
    /// FIS-Sektoren, Lufträume mit Kontakt, Zielplatz.
    pub frequencies: Vec<FrequencyEntry>,
    /// Aus welchen Daten das Ergebnis stammt.
    pub data: DataStatus,
}

/// Das Gelände entlang einer Route (PRF-001, PRF-003).
#[derive(Debug, Clone, PartialEq)]
pub struct RouteTerrain {
    /// Das Gelände in einem Streifen um die Route, eine Stützstelle alle
    /// 100 m.
    pub samples: Arc<Vec<CorridorSample>>,
    /// Der geringste Abstand der geplanten Flughöhe zum Gelände samt
    /// Zuschlag. `None` ohne geplante Flughöhe und wenn die Geländedatei die
    /// Route nirgends abdeckt.
    pub clearance: Option<TerrainClearance>,
    /// Name der Quelle der Geländedaten.
    pub source: String,
    /// Datenstand der Quelle.
    pub as_of: CalendarDate,
}

/// Der Stand der Route, wie die Oberfläche ihn nach jedem Schritt bekommt.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RouteStatus {
    /// Die Wegpunkte in Flugrichtung; auch einer allein oder keiner.
    pub waypoints: Vec<PlannedWaypoint>,
    /// Legs, Lufträume und Navlog, sobald es mindestens zwei Wegpunkte
    /// gibt.
    pub plan: Option<RoutePlan>,
    /// Ob die Route ein Direct-To von der eigenen Position ist.
    pub direct_to: bool,
    /// Ob hinter einem Direct-To eine geplante Route wartet, zu der der
    /// Pilot zurückkehren kann.
    pub can_resume: bool,
    /// Nummer des nächsten Wegpunkts im Flug, ab 0, sobald es eine Route
    /// gibt.
    pub target: Option<usize>,
    /// Was dem Piloten zur Route gesagt werden muss, etwa dass ein
    /// wiederhergestellter Punkt nicht mehr in den Daten steht.
    pub notices: Vec<String>,
    /// Das QNH, mit dem Flugflächen verglichen sind, wenn eines gesetzt ist.
    pub qnh: Option<Qnh>,
}

/// Was beim Antippen der Route getroffen wurde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteHit {
    /// Der Wegpunkt mit dieser Nummer, ab 0.
    Waypoint(usize),
    /// Das Leg mit dieser Nummer, ab 0; es führt von Wegpunkt `n` zu
    /// `n + 1`.
    Leg(usize),
}

/// Die Route, wie der Kern sie hält.
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct RouteState {
    pub waypoints: Vec<PlannedWaypoint>,
    pub plan: Option<RoutePlan>,
    pub direct_to: bool,
    pub notices: Vec<String>,
    /// Die Linie jedes Legs für die Karte, in Stücken von höchstens
    /// [`ROUTE_LINE_STEP_M`].
    pub lines: Vec<Vec<LatLon>>,
}

/// Was zum Auflösen und Rechnen gebraucht wird.
pub(crate) struct PlanContext<'a> {
    pub nav: &'a NavStore,
    pub points: &'a PointIndex,
    pub data: &'a DataStatus,
    pub planning: Option<Planning>,
    /// Kraftstoff an Bord, wenn der Pilot ihn angegeben hat.
    pub fuel_on_board: Option<FuelVolume>,
    /// Ausfliegbarer Tankinhalt des gewählten Flugzeugs.
    pub usable_fuel: Option<FuelVolume>,
    /// Die geplante Abflugzeit.
    pub departure: Option<UtcTime>,
    /// Die Einheit der Geschwindigkeit des gewählten Flugzeugs.
    pub speed_unit: SpeedUnit,
    /// Geöffnetes Gelände, wenn ein Geländepaket geladen ist.
    pub terrain: Option<&'a TerrainStore>,
    /// Die geplante Reiseflughöhe.
    pub altitude: Option<AltitudeAmsl>,
    /// Das QNH, wenn der Pilot eines gesetzt hat.
    pub qnh: Option<Qnh>,
    /// Die geladenen Höhenwinde, wenn der Aufrufer welche hat.
    pub winds: Option<&'a WindsBook>,
}

/// Rechnet das Navlog mit einem Wind je Leg; `None` heißt Windstille.
type NavlogWith<'a> = dyn Fn(&[Option<Wind>]) -> Result<StagedNavlog, NavlogError> + 'a;

impl PlanContext<'_> {
    /// Macht aus einer Angabe einen Wegpunkt.
    pub(crate) fn resolve(&self, reference: &WaypointRef) -> Result<PlannedWaypoint, CoreError> {
        match reference {
            WaypointRef::Airport(code) => {
                let mut found = self.points.airports_by_icao(code);
                match (found.pop(), found.len()) {
                    (Some(airport), 0) => {
                        Ok(PlannedWaypoint::from_point(&NamedPoint::Airport(airport)))
                    }
                    (None, _) => Err(CoreError::UnknownAirport { code: code.clone() }),
                    (Some(_), others) => Err(CoreError::AmbiguousAirport {
                        code: code.clone(),
                        count: others + 1,
                    }),
                }
            }
            WaypointRef::Position(position) => Ok(PlannedWaypoint::at(*position)),
            WaypointRef::Record(key) => self
                .points
                .get(key)
                .map(PlannedWaypoint::from_point)
                .ok_or_else(|| CoreError::UnknownPoint {
                    record_id: key.record_id.clone(),
                }),
            WaypointRef::Near { position, radius } => {
                Ok(self.points.nearest_within(*position, *radius).map_or_else(
                    || PlannedWaypoint::at(*position),
                    |(point, _)| PlannedWaypoint::from_point(point),
                ))
            }
        }
    }

    /// Baut aus Wegpunkten den Stand der Route: mit Legs, Lufträumen und
    /// Navlog, sobald es mindestens zwei sind.
    pub(crate) fn build(
        &self,
        waypoints: Vec<PlannedWaypoint>,
        direct_to: bool,
        notices: Vec<String>,
    ) -> Result<RouteState, CoreError> {
        if waypoints.len() < 2 {
            return Ok(RouteState {
                waypoints,
                plan: None,
                direct_to,
                notices,
                lines: Vec::new(),
            });
        }
        let plan = self.plan(&waypoints)?;
        let lines = route_lines(&plan.route)?;
        Ok(RouteState {
            waypoints,
            plan: Some(plan),
            direct_to,
            notices,
            lines,
        })
    }

    /// Rechnet Legs, Lufträume und Navlog für mindestens zwei Wegpunkte.
    pub(crate) fn plan(&self, waypoints: &[PlannedWaypoint]) -> Result<RoutePlan, CoreError> {
        let route = Route::new(
            waypoints
                .iter()
                .map(|waypoint| Waypoint {
                    name: waypoint.name.clone(),
                    position: waypoint.position,
                })
                .collect(),
        )?;
        let airspaces = self.nav.airspaces_along(&route.positions())?;
        // Die Zwischenlandungen: An jeder endet eine Etappe.
        let stops: Vec<Stopover> = landings(waypoints)
            .into_iter()
            .map(|(index, stop)| Stopover {
                waypoint: index,
                elevation: waypoints
                    .get(index)
                    .and_then(|waypoint| field_elevation(waypoint, self.terrain)),
                ground_time: stop.ground_time,
                fuel_on_departure: stop.fuel_on_departure,
            })
            .collect();
        let legs = route.legs().len();
        let mut wind = WindBasis::Calm(WindsGap::NotLoaded);
        let staged = match self.planning {
            None => None,
            Some(planning) => {
                let variation =
                    |position: LatLon| magnetic_variation(position, None, &planning.clock);
                // Steig- und Sinkflug brauchen die geplante Flughöhe und die
                // Platzhöhen; ohne sie rechnet das Navlog von Platz zu Platz.
                let vertical = self.altitude.map(|cruise| {
                    let (departure, destination) = field_elevations(waypoints, self.terrain);
                    VerticalPlan {
                        cruise,
                        departure,
                        destination,
                    }
                });
                let compute = |winds: &[Option<Wind>]| {
                    StagedNavlog::compute(
                        &route,
                        &stops,
                        planning.performance,
                        winds,
                        vertical,
                        &variation,
                    )
                };
                let winds = match planning.wind {
                    // Der Wind des Piloten geht der Vorhersage vor.
                    Some(manual) => {
                        wind = WindBasis::Manual(manual);
                        vec![Some(manual); legs]
                    }
                    None => match self.forecast_winds(&route, &planning, &compute) {
                        Ok((winds, origin)) => {
                            wind = WindBasis::Forecast(origin);
                            winds.into_iter().map(Some).collect()
                        }
                        Err(gap) => {
                            wind = WindBasis::Calm(gap);
                            vec![None; legs]
                        }
                    },
                };
                Some(compute(&winds))
            }
        };
        // Der Kraftstoff je Etappe, solange es ein Urteil gibt.
        let mut stage_fuel = Vec::new();
        let fuel = match &staged {
            None | Some(Err(_)) => FuelState::NotAssessed(FuelGap::NoNavlog),
            Some(Ok(staged)) if staged.whole.performance.fuel_flow.is_none() => {
                FuelState::NotAssessed(FuelGap::NoFuelFlow)
            }
            Some(Ok(staged)) => {
                match staged_fuel_plan(staged, self.fuel_on_board, self.usable_fuel) {
                    Ok(Some(plan)) => {
                        stage_fuel = plan.stages;
                        FuelState::Assessed(plan.whole)
                    }
                    Ok(None) => FuelState::NotAssessed(FuelGap::NoAmount),
                    Err(err) => FuelState::Rejected(err),
                }
            }
        };
        let stages = planned_stages(waypoints, staged.as_ref(), stage_fuel);
        let duration = match &staged {
            Some(Ok(staged)) => Some(staged.duration()),
            _ => None,
        };
        let navlog = match staged {
            None => NavlogState::NotRequested,
            Some(Ok(staged)) => NavlogState::Computed(Box::new(staged.whole)),
            Some(Err(err)) => NavlogState::Failed(err),
        };
        let terrain = self.terrain.and_then(|store| {
            let model = |position: LatLon| store.elevation_at(position).ok().flatten();
            // Lässt sich das Gelände nicht abtasten, gibt es keine Angabe
            // dazu; die Route selbst steht trotzdem.
            let samples = sample_corridor(&route.positions(), &model).ok()?;
            Some(RouteTerrain {
                clearance: self
                    .altitude
                    .and_then(|cruise| terrain_clearance(&samples, cruise)),
                samples: Arc::new(samples),
                source: store.source().to_owned(),
                as_of: store.as_of(),
            })
        });
        let altitudes: Option<Vec<PlannedCrossing>> = self.altitude.map(|cruise| {
            let plan = altitude_plan(
                cruise,
                waypoints,
                route.total_distance(),
                self.terrain,
                navlog.computed(),
            )
            .with_stops(
                stops
                    .iter()
                    .filter_map(|stop| {
                        Some((
                            route.legs().get(stop.waypoint)?.start_distance,
                            stop.elevation?,
                        ))
                    })
                    .collect(),
            );
            let ground = |from: Distance, to: Distance| {
                terrain.as_ref().map_or(Ground::Unknown, |terrain| {
                    terrain_range(&terrain.samples, from, to)
                })
            };
            airspaces
                .iter()
                .map(|crossing| planned_crossing(crossing, &plan, self.qnh, &ground))
                .collect()
        });
        // Die Ankunft am Ziel liegt um Flugzeit und Standzeiten nach dem
        // Abflug.
        let daylight = match (self.departure, duration) {
            (Some(departure), Some(duration)) => {
                let positions = route.positions();
                match (positions.first(), positions.last()) {
                    (Some(from), Some(to)) => flight_daylight(departure, duration, *from, *to),
                    _ => None,
                }
            }
            _ => None,
        };
        let stop_distances: Vec<(usize, Distance)> = stops
            .iter()
            .filter_map(|stop| {
                Some((
                    stop.waypoint,
                    route.legs().get(stop.waypoint)?.start_distance,
                ))
            })
            .collect();
        let frequencies = frequency_plan(
            waypoints,
            &stop_distances,
            &airspaces,
            altitudes.as_deref(),
            route.total_distance(),
            self.points,
        );
        Ok(RoutePlan {
            route,
            daylight,
            frequencies,
            airports: waypoints
                .iter()
                .map(|waypoint| waypoint.airport.as_deref().cloned())
                .collect(),
            waypoints: waypoints.to_vec(),
            airspaces,
            navlog,
            fuel,
            stages,
            wind,
            duration,
            speed_unit: self.speed_unit,
            cruise: self.altitude,
            qnh: self.qnh,
            altitudes,
            terrain,
            data: self.data.clone(),
        })
    }

    /// Der Höhenwind je Leg aus der geladenen Vorhersage (WX-004).
    ///
    /// Wann der Flug auf einem Leg ist, folgt aus einem ersten Navlog ohne
    /// Wind: Abflugzeit (ohne sie der Augenblick der letzten Angabe) plus
    /// Flug- und Standzeiten bis dorthin. Der Wind verschiebt diese Zeiten
    /// um Minuten; über Minuten ändert sich der Höhenwind nicht merklich.
    fn forecast_winds(
        &self,
        route: &Route,
        planning: &Planning,
        compute: &NavlogWith,
    ) -> Result<(Vec<Wind>, WindsOrigin), WindsGap> {
        let book = self.winds.ok_or(WindsGap::NotLoaded)?;
        let origin = book.origin().ok_or(WindsGap::NotLoaded)?;
        let altitude = self.altitude.ok_or(WindsGap::NoAltitude)?;
        // Lässt sich schon ohne Wind nicht rechnen, sagt das Navlog selbst,
        // warum.
        let calm = compute(&vec![None; route.legs().len()]).map_err(|_| WindsGap::NoData)?;
        let winds = book.leg_winds(route, altitude, &leg_times(&calm, &planning.clock))?;
        Ok((winds, origin))
    }

    /// Wofür der offene Flug Höhenwind braucht: die Stützstellen der Route
    /// und der Zeitraum des Flugs ab `start`. `None` ohne Navlog.
    pub(crate) fn winds_need(plan: &RoutePlan, start: UtcTime) -> Option<WindsNeed> {
        let duration = plan.duration?;
        let from = ofd_wx::UnixTime::from_seconds(unix_seconds(start).floor() as i64);
        Some(WindsNeed {
            points: sample_points(&plan.route)
                .into_iter()
                .flatten()
                .map(|(position, _)| position)
                .collect(),
            from,
            until: from.plus_seconds(duration.as_secs() as i64),
        })
    }

    /// Stellt eine gesicherte Route wieder her. Punkte aus den Daten werden
    /// über ihre Kennung neu gesucht; fehlt einer oder liegt er woanders,
    /// steht das in den Hinweisen des Ergebnisses.
    pub(crate) fn restore(&self, snapshot: &str) -> Result<RouteState, CoreError> {
        let unreadable = |detail: String| CoreError::Snapshot { detail };
        let saved: Snapshot =
            serde_json::from_str(snapshot).map_err(|err| unreadable(err.to_string()))?;
        if saved.format != SNAPSHOT_FORMAT {
            return Err(unreadable(format!(
                "Format {} statt {SNAPSHOT_FORMAT}",
                saved.format
            )));
        }
        let mut waypoints = Vec::with_capacity(saved.waypoints.len());
        let mut notices = Vec::new();
        for entry in saved.waypoints {
            let position = LatLon::new(entry.lat, entry.lon)
                .map_err(|err| unreadable(format!("{}: {err}", entry.name)))?;
            let key = match (&entry.kind, &entry.source, &entry.record) {
                (Some(kind), Some(source), Some(record)) => Some(PointKey {
                    kind: PointKind::from_code(kind)
                        .ok_or_else(|| unreadable(format!("unbekannte Art „{kind}“")))?,
                    source: Source::from_code(source)
                        .ok_or_else(|| unreadable(format!("unbekannte Quelle „{source}“")))?,
                    record_id: record.clone(),
                }),
                _ => None,
            };
            let Some(key) = key else {
                let mut waypoint = PlannedWaypoint::at(position);
                if !entry.name.is_empty() {
                    waypoint.name = entry.name;
                }
                waypoints.push(waypoint);
                continue;
            };
            match self.points.get(&key) {
                Some(point) => {
                    let stop = entry.stop.as_ref().and_then(SnapshotStop::planned);
                    let moved = inverse(position, point.position())
                        .map_or(f64::INFINITY, |line| line.distance.as_m());
                    if moved > MOVED_POINT_M {
                        notices.push(format!(
                            "{} liegt in den aktuellen Daten {} von der Stelle entfernt, \
                             für die die Route geplant wurde",
                            point.label(),
                            metres(moved)
                        ));
                    }
                    let mut waypoint = PlannedWaypoint::from_point(point);
                    // Gelandet wird nur an einem Flugplatz.
                    waypoint.stop = stop.filter(|_| waypoint.airport.is_some());
                    waypoints.push(waypoint);
                }
                None => {
                    notices.push(format!(
                        "{} steht nicht mehr in den Daten und ist als Koordinate übernommen",
                        entry.name
                    ));
                    let mut waypoint = PlannedWaypoint::at(position);
                    waypoint.name = entry.name;
                    waypoint.description = "Koordinate, früher ein Punkt aus den Daten".to_owned();
                    waypoints.push(waypoint);
                }
            }
        }
        collapse_repeats(&mut waypoints);
        self.build(waypoints, false, notices)
    }
}

/// Was Navlog und Kraftstoff enthalten und was nicht, in einem Satz, z.B.
/// `Eingerechnet: Steigflug, Sinkflug, Rollen. Nicht eingerechnet:
/// Ausweichplatz.` (ACFT-002, FUEL-003). Ein Ausweichplatz ist nie
/// eingerechnet.
#[must_use]
pub fn calculation_basis(navlog: &Navlog) -> String {
    let vertical = navlog.vertical.as_ref();
    let parts = [
        (
            "Steigflug",
            vertical.is_some_and(|vertical| vertical.climb.is_some()),
        ),
        (
            "Sinkflug",
            vertical.is_some_and(|vertical| vertical.descent.is_some()),
        ),
        ("Rollen", navlog.taxi_fuel.is_some()),
        ("Ausweichplatz", false),
    ];
    let named = |wanted: bool| {
        parts
            .iter()
            .filter(|(_, included)| *included == wanted)
            .map(|(name, _)| *name)
            .collect::<Vec<_>>()
            .join(", ")
    };
    let included = named(true);
    if included.is_empty() {
        format!("Nicht eingerechnet: {}.", named(false))
    } else {
        format!(
            "Eingerechnet: {included}. Nicht eingerechnet: {}.",
            named(false)
        )
    }
}

/// Womit die Planung um Start und Ziel rechnet, wenn sie die Lufträume nach
/// der Flughöhe ordnet (PLN-005), in einem Satz mit Punkt. Mit Steig- und
/// Sinkflug aus dem Flugzeugprofil macht der geplante Verlauf den Bereich
/// nie kleiner, nur größer, wenn er flacher ist.
#[must_use]
pub fn climb_assumption(navlog: Option<&Navlog>) -> String {
    let gradient = ofd_alerts::SHALLOWEST_GRADIENT_FT_PER_NM;
    if navlog.is_some_and(|navlog| navlog.vertical.is_some()) {
        format!(
            "Wie Steig- und Sinkflug wirklich verlaufen, ist offen: An Start- und Zielplatz \
             gilt jeder Luftraum als möglich, den ein Flug mit mindestens {gradient:.0} ft je \
             NM treffen kann, oder mit dem Steig- und Sinkflug aus dem Flugzeugprofil, wenn \
             der flacher ist."
        )
    } else {
        format!(
            "Steig- und Sinkflug sind nicht geplant: An Start- und Zielplatz gilt jeder \
             Luftraum als möglich, den ein Flug mit mindestens {gradient:.0} ft je NM treffen \
             kann."
        )
    }
}

/// Der geplante Steig- und Sinkflug in Sätzen (ACFT-002): wie lange und
/// wie weit der Steigflug dauert, wo der Sinkflug beginnt, und ob die Route
/// für die Reiseflughöhe reicht. Leer, wenn das Navlog keinen kennt.
///
/// Gilt für ein Navlog von einem Start zu einer Landung. Für einen Flug mit
/// Zwischenlandung nennt [`plan_vertical_lines`] die Sätze je Etappe.
#[must_use]
pub fn vertical_lines(navlog: &Navlog) -> Vec<String> {
    vertical_lines_of(navlog, None)
}

/// Steig- und Sinkflug des geplanten Flugs in Sätzen. Mit einer
/// Zwischenlandung (FLT-006) hat jede Etappe ihren eigenen Steig- und
/// Sinkflug; dann steht vor jedem Satz, zu welcher Etappe er gehört.
/// Zusammengezählt wären die Angaben falsch: Zwei Steigflüge sind nicht
/// einer, und „vor dem Ziel“ gilt für jede Landung einzeln.
#[must_use]
pub fn plan_vertical_lines(plan: &RoutePlan) -> Vec<String> {
    if plan.stages.len() > 1 {
        return plan
            .stages
            .iter()
            .enumerate()
            .filter_map(|(index, stage)| Some((index + 1, stage.navlog.as_ref()?)))
            .flat_map(|(number, navlog)| vertical_lines_of(navlog, Some(number)))
            .collect();
    }
    plan.navlog
        .computed()
        .map_or_else(Vec::new, |navlog| vertical_lines_of(navlog, None))
}

/// Die Sätze zu einem Navlog; `stage` nennt die Nummer der Etappe ab 1,
/// wenn der Flug mehrere hat.
fn vertical_lines_of(navlog: &Navlog, stage: Option<usize>) -> Vec<String> {
    let Some(vertical) = &navlog.vertical else {
        return Vec::new();
    };
    let minutes = |time: std::time::Duration| (time.as_secs_f64() / 60.0).round().max(1.0);
    let fuel = |fuel: Option<ofd_flight::FuelVolume>| {
        fuel.map_or_else(String::new, |fuel| {
            format!(", {:.0} l", fuel.as_liters().round())
        })
    };
    let (subject, lead, landing) = match stage {
        Some(number) => (
            format!("Etappe {number}"),
            format!("Etappe {number}, "),
            "der Landung",
        ),
        None => ("Die Route".to_owned(), String::new(), "dem Ziel"),
    };
    let mut lines = Vec::new();
    if !vertical.reaches_cruise {
        lines.push(format!(
            "{subject} ist zu kurz für {:.0} ft: höchste Höhe {:.0} ft",
            vertical.plan.cruise.as_ft(),
            (vertical.highest.as_ft() / 10.0).round() * 10.0
        ));
    }
    if let Some(climb) = vertical.climb {
        lines.push(format!(
            "{lead}Steigflug auf {:.0} ft: {:.0} min, {:.0} NM{}",
            (vertical.highest.as_ft() / 10.0).round() * 10.0,
            minutes(climb.time),
            climb.distance.as_nm().round(),
            fuel(climb.fuel)
        ));
    }
    if let Some(descent) = vertical.descent {
        lines.push(format!(
            "{lead}Sinkflug ab {:.0} NM vor {landing}: {:.0} min{}",
            descent.distance.as_nm().round(),
            minutes(descent.time),
            fuel(descent.fuel)
        ));
    }
    lines
}

/// Die Platzhöhe an einem Wegpunkt, wenn er ein Flugplatz ist.
pub(crate) fn field_elevation(
    waypoint: &PlannedWaypoint,
    terrain: Option<&TerrainStore>,
) -> Option<AltitudeAmsl> {
    let airport = waypoint.airport.as_ref()?;
    // Nennt die Quelle keine Platzhöhe, gilt das Gelände am Platz, sonst
    // das Meer: So bleibt jeder Luftraum bis zum Boden möglich.
    Some(
        airport
            .elevation
            .or_else(|| {
                terrain.and_then(|store| store.elevation_at(waypoint.position).ok().flatten())
            })
            .unwrap_or(AltitudeAmsl::SEA_LEVEL),
    )
}

/// Die Platzhöhen am ersten und am letzten Wegpunkt, wenn die Route dort an
/// einem Flugplatz beginnt oder endet.
pub(crate) fn field_elevations(
    waypoints: &[PlannedWaypoint],
    terrain: Option<&TerrainStore>,
) -> (Option<AltitudeAmsl>, Option<AltitudeAmsl>) {
    let field = |waypoint: Option<&PlannedWaypoint>| field_elevation(waypoint?, terrain);
    (field(waypoints.first()), field(waypoints.last()))
}

/// Wann jedes Leg beginnt und endet: der Zeitpunkt `start` plus Flug- und
/// Standzeiten bis dorthin.
fn leg_times(staged: &StagedNavlog, start: &Clock) -> Vec<(ofd_wx::UnixTime, ofd_wx::UnixTime)> {
    let base = unix_seconds(start.utc);
    let at = |after: Duration| {
        ofd_wx::UnixTime::from_seconds((base + after.as_secs_f64()).round() as i64)
    };
    staged
        .stages
        .iter()
        .flat_map(|stage| {
            stage.navlog.legs.iter().map(|leg| {
                let end = stage.departs_after.saturating_add(leg.elapsed);
                (at(end.saturating_sub(leg.time)), at(end))
            })
        })
        .collect()
}

/// Die Etappen für die Anzeige: aus dem Navlog, wenn es eines gibt, sonst
/// aus den Zwischenlandungen allein.
fn planned_stages(
    waypoints: &[PlannedWaypoint],
    staged: Option<&Result<StagedNavlog, NavlogError>>,
    fuel: Vec<FuelPlan>,
) -> Vec<PlannedStage> {
    if let Some(Ok(staged)) = staged {
        let mut fuel = fuel.into_iter();
        return staged
            .stages
            .iter()
            .map(|stage| PlannedStage {
                first_waypoint: stage.first_waypoint,
                last_waypoint: stage.last_waypoint,
                navlog: Some(stage.navlog.clone()),
                departs_after: Some(stage.departs_after),
                ground_time: stage.ground_time,
                fuel_on_departure: stage.fuel_on_departure,
                fuel: fuel.next(),
            })
            .collect();
    }
    let last = waypoints.len().saturating_sub(1);
    let stops = landings(waypoints);
    let mut stages = Vec::with_capacity(stops.len() + 1);
    let mut first = 0;
    let mut refuelled = None;
    for end in stops.iter().map(Some).chain(std::iter::once(None)) {
        let last_waypoint = end.map_or(last, |(index, _)| *index);
        stages.push(PlannedStage {
            first_waypoint: first,
            last_waypoint,
            navlog: None,
            departs_after: None,
            ground_time: end.map_or(Duration::ZERO, |(_, stop)| stop.ground_time),
            fuel_on_departure: refuelled,
            fuel: None,
        });
        first = last_waypoint;
        refuelled = end.and_then(|(_, stop)| stop.fuel_on_departure);
    }
    stages
}

/// Was über die Höhen des Flugs bekannt ist: die Reiseflughöhe und die Höhe
/// von Start- und Zielplatz, wenn die Route an Flugplätzen beginnt und
/// endet. Kennt das Navlog den geplanten Steig- und Sinkflug, gilt der
/// flachere Verlauf (ACFT-002): der geplante oder der, mit dem ohne
/// Flugzeugprofil gerechnet wird.
pub(crate) fn altitude_plan(
    cruise: AltitudeAmsl,
    waypoints: &[PlannedWaypoint],
    length: Distance,
    terrain: Option<&TerrainStore>,
    navlog: Option<&Navlog>,
) -> AltitudePlan {
    let (departure, destination) = field_elevations(waypoints, terrain);
    let vertical = navlog.and_then(|navlog| navlog.vertical.as_ref());
    let gradient =
        |phase: Option<ofd_flight::PhaseTotals>| phase.map(|phase| phase.shallowest_ft_per_nm);
    AltitudePlan::new(cruise, departure, destination, length).with_planned_gradients(
        vertical.and_then(|vertical| gradient(vertical.climb)),
        vertical.and_then(|vertical| gradient(vertical.descent)),
    )
}

/// Entfernung für einen Hinweis: unter einem Kilometer in Metern, sonst in
/// Kilometern mit einer Nachkommastelle.
fn metres(value: f64) -> String {
    if value < 1000.0 {
        format!("{value:.0} m")
    } else {
        format!("{:.1} km", value / 1000.0).replace('.', ",")
    }
}

/// Entfernt Wegpunkte, die am selben Ort liegen wie ihr Vorgänger. Das
/// entsteht, wenn zwischen zwei gleichen Punkten einer entfernt wird.
fn collapse_repeats(waypoints: &mut Vec<PlannedWaypoint>) {
    waypoints.dedup_by(|later, earlier| later.same_place(earlier));
}

fn index_error(index: usize, count: usize) -> CoreError {
    CoreError::WaypointIndex { index, count }
}

impl RouteState {
    /// Die Wegpunkte nach einem Bearbeitungsschritt, ohne dass schon
    /// gerechnet wäre.
    pub(crate) fn appended(&self, waypoint: PlannedWaypoint) -> Vec<PlannedWaypoint> {
        let mut waypoints = self.waypoints.clone();
        waypoints.push(waypoint);
        waypoints
    }

    pub(crate) fn inserted(
        &self,
        index: usize,
        waypoint: PlannedWaypoint,
    ) -> Result<Vec<PlannedWaypoint>, CoreError> {
        if index > self.waypoints.len() {
            return Err(index_error(index, self.waypoints.len()));
        }
        let mut waypoints = self.waypoints.clone();
        waypoints.insert(index, waypoint);
        Ok(waypoints)
    }

    pub(crate) fn replaced(
        &self,
        index: usize,
        waypoint: PlannedWaypoint,
    ) -> Result<Vec<PlannedWaypoint>, CoreError> {
        let mut waypoints = self.waypoints.clone();
        let count = waypoints.len();
        *waypoints
            .get_mut(index)
            .ok_or_else(|| index_error(index, count))? = waypoint;
        Ok(waypoints)
    }

    pub(crate) fn removed(&self, index: usize) -> Result<Vec<PlannedWaypoint>, CoreError> {
        if index >= self.waypoints.len() {
            return Err(index_error(index, self.waypoints.len()));
        }
        let mut waypoints = self.waypoints.clone();
        waypoints.remove(index);
        collapse_repeats(&mut waypoints);
        Ok(waypoints)
    }

    pub(crate) fn moved(&self, from: usize, to: usize) -> Result<Vec<PlannedWaypoint>, CoreError> {
        let count = self.waypoints.len();
        if from >= count {
            return Err(index_error(from, count));
        }
        if to >= count {
            return Err(index_error(to, count));
        }
        let mut waypoints = self.waypoints.clone();
        let waypoint = waypoints.remove(from);
        waypoints.insert(to, waypoint);
        collapse_repeats(&mut waypoints);
        Ok(waypoints)
    }

    /// Die Wegpunkte mit einer Zwischenlandung am Wegpunkt `index`, oder
    /// ohne sie, wenn `stop` `None` ist (FLT-006). Gelandet wird nur an
    /// einem Flugplatz zwischen Start und Ziel.
    pub(crate) fn with_stop(
        &self,
        index: usize,
        stop: Option<PlannedStop>,
    ) -> Result<Vec<PlannedWaypoint>, CoreError> {
        let mut waypoints = self.waypoints.clone();
        let count = waypoints.len();
        let waypoint = waypoints
            .get_mut(index)
            .ok_or_else(|| index_error(index, count))?;
        if stop.is_some() {
            if waypoint.airport.is_none() {
                return Err(CoreError::NotAnAirport);
            }
            if index == 0 || index + 1 >= count {
                return Err(CoreError::StopAtEnd);
            }
        }
        if stop.is_some_and(|stop| stop.ground_time > MAX_GROUND_TIME) {
            return Err(CoreError::InvalidStop);
        }
        waypoint.stop = stop;
        Ok(waypoints)
    }

    pub(crate) fn reversed(&self) -> Vec<PlannedWaypoint> {
        let mut waypoints = self.waypoints.clone();
        waypoints.reverse();
        waypoints
    }

    /// Die Wegpunkte eines Direct-To von `ownship` zu `target`. Steht das
    /// Ziel schon in der Route, geht es von dort auf der Route weiter.
    pub(crate) fn direct_to(
        &self,
        ownship: LatLon,
        target: PlannedWaypoint,
    ) -> Vec<PlannedWaypoint> {
        let mut waypoints = vec![PlannedWaypoint::ownship(ownship)];
        let on_route = self
            .waypoints
            .iter()
            .enumerate()
            .skip(1)
            .find(|(_, waypoint)| waypoint.same_place(&target))
            .map(|(index, _)| index);
        match on_route {
            Some(index) => waypoints.extend(self.waypoints.iter().skip(index).cloned()),
            None => waypoints.push(target),
        }
        waypoints
    }

    /// Sichert die Wegpunkte als Text, den [`PlanContext::restore`] wieder
    /// liest. Leer, wenn es keine Wegpunkte gibt.
    pub(crate) fn snapshot(&self) -> Option<String> {
        if self.waypoints.is_empty() {
            return None;
        }
        let snapshot = Snapshot {
            format: SNAPSHOT_FORMAT,
            waypoints: self
                .waypoints
                .iter()
                .map(|waypoint| SnapshotWaypoint {
                    name: waypoint.name.clone(),
                    lat: waypoint.position.lat(),
                    lon: waypoint.position.lon(),
                    kind: waypoint.key.as_ref().map(|key| key.kind.code().to_owned()),
                    source: waypoint
                        .key
                        .as_ref()
                        .map(|key| key.source.code().to_owned()),
                    record: waypoint.key.as_ref().map(|key| key.record_id.clone()),
                    stop: waypoint.stop.map(|stop| SnapshotStop {
                        ground_s: stop.ground_time.as_secs(),
                        fuel_l: stop.fuel_on_departure.map(FuelVolume::as_liters),
                    }),
                })
                .collect(),
        };
        serde_json::to_string(&snapshot).ok()
    }

    /// Was an `position` von der Route getroffen wird, wenn etwas innerhalb
    /// von `radius` liegt. Ein Wegpunkt geht vor; unter mehreren gewinnt der
    /// nächste.
    pub(crate) fn hit(&self, position: LatLon, radius: Distance) -> Option<RouteHit> {
        let reach = radius.as_m().max(0.0);
        let nearest_waypoint = self
            .waypoints
            .iter()
            .enumerate()
            .filter_map(|(index, waypoint)| {
                let apart = inverse(position, waypoint.position).ok()?.distance.as_m();
                (apart <= reach).then_some((index, apart))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((index, _)) = nearest_waypoint {
            return Some(RouteHit::Waypoint(index));
        }
        self.lines
            .iter()
            .enumerate()
            .filter_map(|(index, line)| {
                let apart = line
                    .iter()
                    .zip(line.iter().skip(1))
                    .map(|(from, to)| distance_to_segment(position, *from, *to))
                    .min_by(f64::total_cmp)?;
                (apart <= reach).then_some((index, apart))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| RouteHit::Leg(index))
    }
}

/// Abstand von `position` zum kurzen, geraden Stück von `from` nach `to` in
/// Metern. Gerechnet wird in der Ebene um `position`; für Stücke von
/// höchstens [`ROUTE_LINE_STEP_M`] und Abstände von wenigen Kilometern liegt
/// der Fehler weit unter der Breite eines Fingers auf der Karte.
fn distance_to_segment(position: LatLon, from: LatLon, to: LatLon) -> f64 {
    const METERS_PER_DEGREE: f64 = 111_195.0;
    let narrowing = position.lat().to_radians().cos();
    let plane = |point: LatLon| {
        let mut east = point.lon() - position.lon();
        if east > 180.0 {
            east -= 360.0;
        } else if east < -180.0 {
            east += 360.0;
        }
        (
            east * narrowing * METERS_PER_DEGREE,
            (point.lat() - position.lat()) * METERS_PER_DEGREE,
        )
    };
    let (ax, ay) = plane(from);
    let (bx, by) = plane(to);
    let (dx, dy) = (bx - ax, by - ay);
    let length_squared = dx * dx + dy * dy;
    let along = if length_squared > 0.0 {
        (-(ax * dx + ay * dy) / length_squared).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (ax + along * dx).hypot(ay + along * dy)
}

/// Die Linie jedes Legs als Folge von Stützpunkten auf der gerechneten
/// Verbindung, höchstens [`ROUTE_LINE_STEP_M`] auseinander.
fn route_lines(route: &Route) -> Result<Vec<Vec<LatLon>>, CoreError> {
    let geo = |err: ofd_geo::GeoError| CoreError::Route(RouteError::Geo(err));
    let mut lines = Vec::with_capacity(route.legs().len());
    for (leg, pair) in route.legs().iter().zip(route.waypoints().windows(2)) {
        let [from, to] = pair else { continue };
        let length = leg.distance.as_m();
        let pieces = (length / ROUTE_LINE_STEP_M).ceil().max(1.0);
        let mut line = vec![from.position];
        let mut piece = 1.0;
        while piece < pieces {
            let along = Distance::from_m(length * piece / pieces)
                .map_err(|err| geo(ofd_geo::GeoError::Units(err)))?;
            line.push(direct(from.position, leg.initial_course, along).map_err(geo)?);
            piece += 1.0;
        }
        line.push(to.position);
        lines.push(line);
    }
    Ok(lines)
}

/// Bezeichnung und Zahl der Wegpunkte einer gesicherten Route, für die
/// Liste der Flüge: erster und letzter Wegpunkt, dazwischen die
/// Zwischenlandungen, z.B. `EDAZ → EDDC` oder `EDAZ → EDCY → EDDC`. `None`,
/// wenn der Text nicht lesbar ist oder keine Wegpunkte hat.
pub(crate) fn snapshot_title(snapshot: &str) -> Option<(String, usize)> {
    let saved: Snapshot = serde_json::from_str(snapshot).ok()?;
    let first = saved.waypoints.first()?;
    let count = saved.waypoints.len();
    let title = match saved.waypoints.last() {
        Some(last) if count > 1 => {
            // Zwischenlandungen stehen zwischen Start und Ziel.
            let mut names = vec![first.name.as_str()];
            names.extend(
                saved
                    .waypoints
                    .iter()
                    .take(count - 1)
                    .skip(1)
                    .filter(|waypoint| waypoint.stop.is_some())
                    .map(|waypoint| waypoint.name.as_str()),
            );
            names.push(last.name.as_str());
            names.join(" → ")
        }
        _ => first.name.clone(),
    };
    Some((title, saved.waypoints.len()))
}

/// Dieselbe gesicherte Route in umgekehrter Richtung, für den Rückflug.
pub(crate) fn snapshot_reversed(snapshot: &str) -> Option<String> {
    let mut saved: Snapshot = serde_json::from_str(snapshot).ok()?;
    saved.waypoints.reverse();
    serde_json::to_string(&saved).ok()
}

/// Die gesicherte Route.
#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    format: u32,
    waypoints: Vec<SnapshotWaypoint>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SnapshotWaypoint {
    name: String,
    lat: f64,
    lon: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    record: Option<String>,
    /// Die Zwischenlandung an diesem Wegpunkt (seit M11). Fehlt sie, wird
    /// hier nicht gelandet; so bleibt eine ältere Sicherung lesbar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stop: Option<SnapshotStop>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotStop {
    /// Zeit am Boden in Sekunden.
    #[serde(default)]
    ground_s: u64,
    /// Kraftstoff an Bord vor dem Weiterflug in Litern, wenn dort getankt
    /// wird.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fuel_l: Option<f64>,
}

impl SnapshotStop {
    /// Die Zwischenlandung, wenn die gesicherten Werte brauchbar sind.
    fn planned(&self) -> Option<PlannedStop> {
        let ground_time = Duration::from_secs(self.ground_s);
        (ground_time <= MAX_GROUND_TIME).then_some(PlannedStop {
            ground_time,
            fuel_on_departure: self
                .fuel_l
                .and_then(|liters| FuelVolume::from_liters(liters).ok()),
        })
    }
}

/// Dieselbe gesicherte Route ohne die Angaben, was an den Zwischenlandungen
/// getankt wird: Sie gehören zum Tag wie der Kraftstoff an Bord.
pub(crate) fn snapshot_without_stop_fuel(snapshot: &str) -> Option<String> {
    let mut saved: Snapshot = serde_json::from_str(snapshot).ok()?;
    for waypoint in &mut saved.waypoints {
        if let Some(stop) = &mut waypoint.stop {
            stop.fuel_l = None;
        }
    }
    serde_json::to_string(&saved).ok()
}

/// Reserve, die ein neues Flugzeugprofil vorschlägt: 30 Minuten.
pub const DEFAULT_RESERVE: Duration = ofd_flight::DEFAULT_RESERVE;
