//! Die Commands des Kerns.
//!
//! Jede Nutzeraktion ist ein [`Command`] mit fester Kennung und Parametern.
//! Die Oberflächen (CLI, später SwiftUI und der MCP-Kanal) bauen nur
//! Commands und zeigen deren [`Outcome`]; sie rechnen nichts selbst.

use std::fmt;
use std::time::Duration;

use std::sync::Arc;

use ofd_alerts::AlertSettings;
use ofd_flight::{Performance, PositionError, PositionFix, RouteError, Wind};
use ofd_geo::LatLon;
use ofd_navdata::{Airport, NavdataError, PackageError, Source};
use ofd_units::{AltitudeAmsl, Distance, Qnh};

use crate::moving_map::{InspectMap, Inspection, Orientation, Theme};
use crate::phase::{Phase, PhaseChange};
use crate::plan::{RouteHit, RoutePlan, RouteStatus};
use crate::points::{NearbyAirport, PointKey, SearchHit};
use crate::profile::{Profile, ProfileRequest};
use crate::state::DataStatus;
use crate::time::Clock;

/// Eine Aktion, die der Kern ausführt.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Sagt, welche Daten geladen sind: Paket, Quellen, Datenstand.
    DescribeData,
    /// Plant eine Route und bestimmt die Lufträume entlang der Route.
    PlanRoute(PlanRoute),
    /// Liest die Paketablage neu, etwa nachdem ein Paket eingerichtet wurde.
    ReloadData,
    /// Ein Fix vom Empfänger des Geräts. Läuft die Simulation, wird er
    /// übergangen.
    ReportPosition(PositionFix),
    /// Der Empfänger meldet, dass er keine Position liefern kann.
    ReportPositionUnavailable {
        /// Zeitpunkt auf der monotonen Uhr der App.
        time: Duration,
    },
    /// Schaltet die Simulation ein oder aus. Sie ersetzt den Empfänger durch
    /// einen Kreisflug um Schönhagen.
    SetSimulation {
        /// Ein oder aus.
        on: bool,
        /// Zeitpunkt auf der monotonen Uhr der App.
        time: Duration,
    },
    /// Lässt die Simulation, wenn sie läuft, den Fix zum Zeitpunkt `time`
    /// liefern. Die App ruft das in ihrem Anzeigetakt auf.
    AdvanceSimulation {
        /// Zeitpunkt auf der monotonen Uhr der App.
        time: Duration,
    },
    /// Richtet die Karte nach dem Kurs oder nach Norden aus.
    SetOrientation(Orientation),
    /// Legt fest, ob die Karte der eigenen Position folgt.
    SetFollow(bool),
    /// Wählt das Farbschema.
    SetTheme(Theme),
    /// „Was ist hier“ für einen Ort auf der Karte.
    InspectMap(InspectMap),
    /// Schließt die Auskunft und nimmt die Marke von der Karte.
    ClearInspection,
    /// Legt fest, womit das Navlog rechnet: Reisegeschwindigkeit, Verbrauch,
    /// Reserve und Wind. Ohne `performance` gibt es kein Navlog.
    SetPlanning {
        /// Geschwindigkeit, Verbrauch und Reserve.
        performance: Option<Performance>,
        /// Wind für die ganze Route; `None` heißt Windstille.
        wind: Option<Wind>,
        /// Jetzt; das Datum bestimmt die Missweisung im Navlog.
        clock: Clock,
    },
    /// Ändert die Route. Nach jedem Schritt stehen Legs, Lufträume und
    /// Navlog neu da.
    EditRoute(RouteEdit),
    /// Sagt, wie die Route gerade aussieht.
    DescribeRoute,
    /// Was an einem Ort der Karte von der Route getroffen wird: ein
    /// Wegpunkt oder ein Leg. Damit beginnt das Ziehen am Gummiband.
    HitRoute {
        /// Der angetippte Ort.
        position: LatLon,
        /// Umkreis eines Fingers beim aktuellen Maßstab.
        radius: Distance,
    },
    /// Sucht Flugplätze, Funkfeuer und Meldepunkte über Kennung oder Namen.
    Search {
        /// Die Eingabe.
        text: String,
        /// Bezugsort für die Reihenfolge gleich guter Treffer, etwa die
        /// Mitte der Karte. Ohne ihn gilt die eigene Position, wenn es eine
        /// gibt.
        near: Option<LatLon>,
        /// Jetzt, für die eigene Position.
        clock: Clock,
    },
    /// Die nächsten Flugplätze, auf denen ein Flächenflugzeug landen kann.
    NearestAirports {
        /// Bezugsort; ohne ihn die eigene Position.
        from: Option<LatLon>,
        /// Jetzt, für die eigene Position.
        clock: Clock,
    },
    /// Alles, was die Daten über einen Flugplatz sagen: Pisten, Frequenzen,
    /// Höhe.
    DescribeAirport(WaypointRef),
    /// Legt die geplante Reiseflughöhe fest. Mit ihr trennt der Planer die
    /// Lufträume, die in dieser Höhe durchflogen werden, von denen darüber
    /// und darunter, und nennt den Abstand zum Gelände. `None` nimmt sie
    /// zurück.
    SetPlannedAltitude(Option<AltitudeAmsl>),
    /// Setzt das QNH für den Vergleich mit Grenzen als Flugfläche, beim
    /// Planen wie in den Warnungen. `None` nimmt es zurück; dann wird für
    /// Flugflächen mit dem ganzen Bereich üblicher Werte gerechnet.
    SetQnh(Option<Qnh>),
    /// Setzt die Schwellen der Luftraumwarnungen.
    SetAlertSettings(AlertSettings),
    /// Quittiert die Warnung vor einem Luftraum oder, ohne Angabe, alle
    /// gezeigten Warnungen.
    AcknowledgeAlerts {
        /// Herkunft des Luftraums: Quelle und Kennung des Datensatzes.
        airspace: Option<(Source, String)>,
    },
    /// Das Vertikalprofil: Gelände, Lufträume und Flughöhe entlang der
    /// Route oder, im Flug, voraus.
    DescribeProfile(ProfileRequest),
    /// Wechselt den Bereich der App: Planen, Fliegen, Nach dem Flug. Aus
    /// dem Bereich Fliegen heraus braucht es `confirmed`, solange sich das
    /// Flugzeug bewegt. Der Wechsel nach „Nach dem Flug“ beendet den
    /// laufenden Flug („Flug beenden“).
    SetPhase {
        /// Der gewünschte Bereich.
        phase: Phase,
        /// Ob der Pilot den Wechsel bestätigt hat.
        confirmed: bool,
        /// Jetzt.
        clock: Clock,
    },
    /// Stellt Bereich und Flug nach einem Neustart der App wieder her.
    RestoreSession {
        /// Der Text aus [`crate::Core::session_snapshot`].
        snapshot: String,
        /// Jetzt.
        clock: Clock,
    },
    /// Schaltet die Simulation eines ganzen Flugs ein: vom Stand über
    /// Rollen, Abheben, Reiseflug und Landung bis zum Abstellen, entlang der
    /// geplanten Route, ohne Route als Platzrunde in Schönhagen mit einem
    /// Touch-and-go. Ausgeschaltet wird sie mit [`Command::SetSimulation`].
    SimulateFlight {
        /// Zeitpunkt auf der monotonen Uhr der App.
        time: Duration,
    },
}

/// Ein Schritt beim Bearbeiten der Route.
#[derive(Debug, Clone, PartialEq)]
pub enum RouteEdit {
    /// Hängt einen Wegpunkt an.
    Append(WaypointRef),
    /// Fügt einen Wegpunkt vor dem Wegpunkt `index` ein; mit der Zahl der
    /// Wegpunkte als `index` wird angehängt.
    Insert {
        /// Stelle in der Route, ab 0.
        index: usize,
        /// Der neue Wegpunkt.
        waypoint: WaypointRef,
    },
    /// Ersetzt den Wegpunkt `index`.
    Replace {
        /// Stelle in der Route, ab 0.
        index: usize,
        /// Der neue Wegpunkt.
        waypoint: WaypointRef,
    },
    /// Entfernt den Wegpunkt `index`.
    Remove {
        /// Stelle in der Route, ab 0.
        index: usize,
    },
    /// Verschiebt den Wegpunkt `from` an die Stelle `to`.
    Move {
        /// Bisherige Stelle, ab 0.
        from: usize,
        /// Neue Stelle, ab 0.
        to: usize,
    },
    /// Kehrt die Route um.
    Reverse,
    /// Verwirft die Route.
    Clear,
    /// Direct-To: von der eigenen Position geradewegs zu `target`. Eine
    /// geplante Route bleibt dahinter erhalten.
    DirectTo {
        /// Das Ziel.
        target: WaypointRef,
        /// Jetzt, für die eigene Position.
        clock: Clock,
    },
    /// Beendet ein Direct-To und kehrt zur geplanten Route zurück.
    Resume,
    /// Macht den Wegpunkt `index` zum nächsten im Flug.
    SetTarget {
        /// Stelle in der Route, ab 1.
        index: usize,
    },
    /// Stellt eine gesicherte Route wieder her.
    Restore {
        /// Der Text aus [`crate::Core::route_snapshot`].
        snapshot: String,
    },
}

impl RouteEdit {
    /// Feste Kennung des Schritts.
    #[must_use]
    pub fn id(&self) -> &'static str {
        match self {
            Self::Append(_) => "route.append",
            Self::Insert { .. } => "route.insert",
            Self::Replace { .. } => "route.replace",
            Self::Remove { .. } => "route.remove",
            Self::Move { .. } => "route.move",
            Self::Reverse => "route.reverse",
            Self::Clear => "route.clear",
            Self::DirectTo { .. } => "route.direct-to",
            Self::Resume => "route.resume",
            Self::SetTarget { .. } => "route.target",
            Self::Restore { .. } => "route.restore",
        }
    }
}

impl Command {
    /// Kennungen aller Commands, in der Reihenfolge der Varianten; die
    /// Schritte von [`Command::EditRoute`] stehen an dessen Stelle.
    pub const IDS: [&'static str; 37] = [
        "data.describe",
        "route.plan",
        "data.reload",
        "position.report",
        "position.unavailable",
        "position.simulate",
        "position.simulate.advance",
        "map.orientation",
        "map.follow",
        "display.theme",
        "map.inspect",
        "map.inspect.clear",
        "plan.parameters",
        "route.append",
        "route.insert",
        "route.replace",
        "route.remove",
        "route.move",
        "route.reverse",
        "route.clear",
        "route.direct-to",
        "route.resume",
        "route.target",
        "route.restore",
        "route.describe",
        "route.hit",
        "search",
        "airports.nearest",
        "airport.describe",
        "plan.altitude",
        "altimeter.qnh",
        "alerts.settings",
        "alerts.acknowledge",
        "profile.describe",
        "phase.set",
        "phase.restore",
        "position.simulate.flight",
    ];

    /// Feste Kennung des Commands, z.B. für Protokolle und den MCP-Kanal.
    #[must_use]
    pub fn id(&self) -> &'static str {
        match self {
            Self::DescribeData => "data.describe",
            Self::PlanRoute(_) => "route.plan",
            Self::ReloadData => "data.reload",
            Self::ReportPosition(_) => "position.report",
            Self::ReportPositionUnavailable { .. } => "position.unavailable",
            Self::SetSimulation { .. } => "position.simulate",
            Self::AdvanceSimulation { .. } => "position.simulate.advance",
            Self::SetOrientation(_) => "map.orientation",
            Self::SetFollow(_) => "map.follow",
            Self::SetTheme(_) => "display.theme",
            Self::InspectMap(_) => "map.inspect",
            Self::ClearInspection => "map.inspect.clear",
            Self::SetPlanning { .. } => "plan.parameters",
            Self::EditRoute(edit) => edit.id(),
            Self::DescribeRoute => "route.describe",
            Self::HitRoute { .. } => "route.hit",
            Self::Search { .. } => "search",
            Self::NearestAirports { .. } => "airports.nearest",
            Self::DescribeAirport(_) => "airport.describe",
            Self::SetPlannedAltitude(_) => "plan.altitude",
            Self::SetQnh(_) => "altimeter.qnh",
            Self::SetAlertSettings(_) => "alerts.settings",
            Self::AcknowledgeAlerts { .. } => "alerts.acknowledge",
            Self::DescribeProfile(_) => "profile.describe",
            Self::SetPhase { .. } => "phase.set",
            Self::RestoreSession { .. } => "phase.restore",
            Self::SimulateFlight { .. } => "position.simulate.flight",
        }
    }
}

/// Parameter von [`Command::PlanRoute`].
#[derive(Debug, Clone, PartialEq)]
pub struct PlanRoute {
    /// Wegpunkte in Flugrichtung, mindestens zwei.
    pub waypoints: Vec<WaypointRef>,
}

/// Wie ein Wegpunkt angegeben wird.
#[derive(Debug, Clone, PartialEq)]
pub enum WaypointRef {
    /// Ein Flugplatz über seine ICAO-Ortskennung, z.B. `EDAZ`.
    Airport(String),
    /// Ein Ort über Breite und Länge.
    Position(LatLon),
    /// Ein Flugplatz, Funkfeuer oder Meldepunkt über seine Kennung in den
    /// Daten, wie die Suche sie liefert.
    Record(PointKey),
    /// Ein Ort auf der Karte: der benannte Punkt, der `position` am
    /// nächsten liegt, wenn einer innerhalb von `radius` liegt, sonst die
    /// Koordinate selbst.
    Near {
        /// Der Ort.
        position: LatLon,
        /// Umkreis eines Fingers beim aktuellen Maßstab.
        radius: Distance,
    },
}

impl WaypointRef {
    /// Liest eine Angabe: vier Buchstaben oder Ziffern als ICAO-Ortskennung,
    /// oder `Breite,Länge` in Dezimalgrad (Süd und West negativ), z.B.
    /// `52.2036,13.1586`.
    pub fn parse(text: &str) -> Result<Self, CoreError> {
        let invalid = || CoreError::InvalidWaypoint {
            text: text.to_owned(),
        };
        let trimmed = text.trim();
        if let Some((lat, lon)) = trimmed.split_once(',') {
            let number = |part: &str| part.trim().parse::<f64>().map_err(|_| invalid());
            let position = LatLon::new(number(lat)?, number(lon)?).map_err(|_| invalid())?;
            return Ok(Self::Position(position));
        }
        let is_code = trimmed.len() == 4 && trimmed.bytes().all(|b| b.is_ascii_alphanumeric());
        if is_code {
            Ok(Self::Airport(trimmed.to_ascii_uppercase()))
        } else {
            Err(invalid())
        }
    }
}

/// Ergebnis eines Commands.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Antwort auf [`Command::DescribeData`].
    Data(DataStatus),
    /// Antwort auf [`Command::PlanRoute`].
    RoutePlanned(Box<RoutePlan>),
    /// Der Command ist ausgeführt; der neue Stand steht in der Anzeige.
    Done,
    /// Der Command hatte keine Wirkung, etwa ein Fix des Empfängers während
    /// der Simulation.
    Ignored,
    /// Antwort auf [`Command::InspectMap`].
    Inspected(Box<Inspection>),
    /// Der Stand der Route nach [`Command::EditRoute`],
    /// [`Command::SetPlanning`] und [`Command::DescribeRoute`].
    Route(Box<RouteStatus>),
    /// Antwort auf [`Command::HitRoute`]; `None`, wenn dort nichts von der
    /// Route liegt.
    RouteHit(Option<RouteHit>),
    /// Antwort auf [`Command::Search`], der beste Treffer zuerst.
    Found {
        /// Die Treffer.
        hits: Vec<SearchHit>,
        /// Aus welchen Daten sie stammen.
        data: DataStatus,
    },
    /// Antwort auf [`Command::NearestAirports`], der nächste zuerst.
    Nearest {
        /// Die Plätze mit Entfernung und Peilung.
        airports: Vec<NearbyAirport>,
        /// Der Bezugsort.
        from: LatLon,
        /// Aus welchen Daten sie stammen.
        data: DataStatus,
    },
    /// Antwort auf [`Command::DescribeAirport`].
    Airport {
        /// Der Flugplatz mit Pisten und Frequenzen.
        airport: Arc<Airport>,
        /// Aus welchen Daten er stammt.
        data: DataStatus,
    },
    /// Antwort auf [`Command::AcknowledgeAlerts`]: wie viele Warnungen
    /// dadurch quittiert wurden.
    Acknowledged(usize),
    /// Antwort auf [`Command::DescribeProfile`].
    Profile(Box<Profile>),
    /// Antwort auf [`Command::SetPhase`] und [`Command::RestoreSession`].
    Phase(PhaseChange),
}

/// Fehler des Kerns.
#[derive(Debug, Clone, PartialEq)]
pub enum CoreError {
    /// Das Datenpaket ist nicht signiert, beschädigt oder unlesbar.
    Package(PackageError),
    /// Das Paket ist in Ordnung, enthält aber keine Navigationsdaten.
    NotNavdata,
    /// Das Paket ist in Ordnung, enthält aber kein Gelände.
    NotTerrain,
    /// Die Navigationsdaten ließen sich nicht lesen.
    Navdata(NavdataError),
    /// Eine Wegpunktangabe ist weder ICAO-Kennung noch Koordinate.
    InvalidWaypoint {
        /// Die Angabe.
        text: String,
    },
    /// Zu der ICAO-Kennung gibt es in den Daten keinen Flugplatz.
    UnknownAirport {
        /// Die Kennung.
        code: String,
    },
    /// Zu der ICAO-Kennung gibt es mehrere Flugplätze; geraten wird nicht.
    AmbiguousAirport {
        /// Die Kennung.
        code: String,
        /// Zahl der Treffer.
        count: usize,
    },
    /// Aus den Wegpunkten ließ sich keine Route bauen.
    Route(RouteError),
    /// Es sind keine Navigationsdaten geladen.
    NoNavdata,
    /// Ein Fix wurde nicht angenommen.
    Position(PositionError),
    /// Eine Zeitangabe der App ist unbrauchbar.
    InvalidTime,
    /// Die Simulation ließ sich nicht rechnen.
    Simulation {
        /// Was nicht ging.
        detail: String,
    },
    /// Die Liste der Releases auf der Ablage ist nicht lesbar.
    Catalog {
        /// Was nicht stimmt.
        detail: String,
    },
    /// Einem Release fehlt eine Datei, die sein Manifest oder seine
    /// Teileliste nennt, oder sie hat dort eine andere Größe.
    ReleaseIncomplete {
        /// Name des Releases.
        release: String,
        /// Die Datei.
        file: String,
    },
    /// Das geladene Paket ist gültig signiert, aber nicht das erwartete:
    /// andere Region, andere Version oder andere Art.
    WrongPackage {
        /// Name des erwarteten Pakets.
        expected: String,
    },
    /// Das Paket liegt schon geprüft in der Ablage.
    AlreadyInstalled {
        /// Name des Pakets.
        package: String,
    },
    /// Zu der Kennung gibt es in den Daten keinen Punkt.
    UnknownPoint {
        /// Die Kennung des Datensatzes.
        record_id: String,
    },
    /// Der angegebene Punkt ist kein Flugplatz.
    NotAnAirport,
    /// Die Route hat keinen Wegpunkt mit dieser Nummer.
    WaypointIndex {
        /// Die Nummer, ab 0.
        index: usize,
        /// Zahl der Wegpunkte.
        count: usize,
    },
    /// Die Aktion braucht die eigene Position, und es gibt gerade keine.
    NoPosition,
    /// Es gibt keine geplante Route, zu der sich zurückkehren ließe.
    NothingToResume,
    /// Eine gesicherte Route oder ein gesicherter Bereich ist nicht lesbar.
    Snapshot {
        /// Was nicht stimmt.
        detail: String,
    },
    /// Für ein Vertikalprofil fehlt die Linie: Es gibt keine Route, und das
    /// Flugzeug hat keine Position oder steht.
    NoProfile,
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Package(err) => write!(f, "Datenpaket abgelehnt: {err}"),
            Self::NotNavdata => write!(f, "das Paket enthält keine Navigationsdaten"),
            Self::NotTerrain => write!(f, "das Paket enthält kein Gelände"),
            Self::Navdata(err) => write!(f, "{err}"),
            Self::InvalidWaypoint { text } => write!(
                f,
                "„{text}“ ist kein Wegpunkt; erwartet wird eine ICAO-Kennung wie EDAZ \
                 oder Breite,Länge wie 52.2036,13.1586"
            ),
            Self::UnknownAirport { code } => {
                write!(f, "kein Flugplatz mit der Kennung {code} in den Daten")
            }
            Self::AmbiguousAirport { code, count } => write!(
                f,
                "{count} Flugplätze mit der Kennung {code} in den Daten; bitte Koordinaten angeben"
            ),
            Self::Route(err) => write!(f, "{err}"),
            Self::NoNavdata => write!(f, "keine Navigationsdaten geladen"),
            Self::Position(err) => write!(f, "{err}"),
            Self::InvalidTime => write!(f, "Zeitangabe der App ist unbrauchbar"),
            Self::Simulation { detail } => write!(f, "Simulation nicht möglich: {detail}"),
            Self::Catalog { detail } => {
                write!(f, "Liste der Pakete auf der Ablage nicht lesbar: {detail}")
            }
            Self::ReleaseIncomplete { release, file } => {
                write!(
                    f,
                    "{release}: {file} fehlt auf der Ablage oder hat die falsche Größe"
                )
            }
            Self::WrongPackage { expected } => {
                write!(f, "geladenes Paket ist nicht {expected}")
            }
            Self::AlreadyInstalled { package } => write!(f, "{package} ist schon eingerichtet"),
            Self::UnknownPoint { record_id } => {
                write!(f, "kein Punkt mit der Kennung {record_id} in den Daten")
            }
            Self::NotAnAirport => write!(f, "der Punkt ist kein Flugplatz"),
            Self::WaypointIndex { index, count } => write!(
                f,
                "die Route hat {count} Wegpunkte; Wegpunkt {} gibt es nicht",
                index + 1
            ),
            Self::NoPosition => write!(f, "keine eigene Position"),
            Self::NothingToResume => write!(f, "es gibt keine geplante Route zum Fortsetzen"),
            Self::Snapshot { detail } => {
                write!(f, "gesicherter Stand nicht lesbar: {detail}")
            }
            Self::NoProfile => write!(
                f,
                "kein Profil: Es gibt keine Route, und das Flugzeug fliegt nicht"
            ),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<PackageError> for CoreError {
    fn from(err: PackageError) -> Self {
        Self::Package(err)
    }
}

impl From<NavdataError> for CoreError {
    fn from(err: NavdataError) -> Self {
        Self::Navdata(err)
    }
}

impl From<RouteError> for CoreError {
    fn from(err: RouteError) -> Self {
        Self::Route(err)
    }
}

impl From<PositionError> for CoreError {
    fn from(err: PositionError) -> Self {
        Self::Position(err)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_alerts::AlertSettings;
    use ofd_flight::PositionFix;
    use ofd_geo::LatLon;
    use ofd_units::Distance;

    use super::{Command, CoreError, PlanRoute, RouteEdit, WaypointRef};
    use crate::moving_map::{InspectMap, Orientation, Theme};
    use crate::phase::Phase;
    use crate::profile::ProfileRequest;
    use crate::time::Clock;

    /// CLI-002: Jeder Command hat eine feste, eindeutige Kennung.
    #[test]
    fn cli_002_command_ids_are_fixed_and_unique() {
        let fix = PositionFix {
            position: LatLon::new(52.0, 13.0).unwrap(),
            gnss_altitude: None,
            track: None,
            ground_speed: None,
            horizontal_accuracy: Distance::from_m(5.0).unwrap(),
            time: Duration::ZERO,
        };
        let clock = Clock::from_seconds(0.0, 0.0).unwrap();
        let here = WaypointRef::Position(LatLon::new(52.0, 13.0).unwrap());
        let commands = [
            Command::DescribeData,
            Command::PlanRoute(PlanRoute { waypoints: vec![] }),
            Command::ReloadData,
            Command::ReportPosition(fix),
            Command::ReportPositionUnavailable {
                time: Duration::ZERO,
            },
            Command::SetSimulation {
                on: true,
                time: Duration::ZERO,
            },
            Command::AdvanceSimulation {
                time: Duration::ZERO,
            },
            Command::SetOrientation(Orientation::NorthUp),
            Command::SetFollow(false),
            Command::SetTheme(Theme::Night),
            Command::InspectMap(InspectMap {
                position: LatLon::new(52.0, 13.0).unwrap(),
                radius: Distance::from_m(500.0).unwrap(),
                clock: Clock::from_seconds(0.0, 0.0).unwrap(),
            }),
            Command::ClearInspection,
            Command::SetPlanning {
                performance: None,
                wind: None,
                clock,
            },
            Command::EditRoute(RouteEdit::Append(here.clone())),
            Command::EditRoute(RouteEdit::Insert {
                index: 0,
                waypoint: here.clone(),
            }),
            Command::EditRoute(RouteEdit::Replace {
                index: 0,
                waypoint: here.clone(),
            }),
            Command::EditRoute(RouteEdit::Remove { index: 0 }),
            Command::EditRoute(RouteEdit::Move { from: 0, to: 1 }),
            Command::EditRoute(RouteEdit::Reverse),
            Command::EditRoute(RouteEdit::Clear),
            Command::EditRoute(RouteEdit::DirectTo {
                target: here.clone(),
                clock,
            }),
            Command::EditRoute(RouteEdit::Resume),
            Command::EditRoute(RouteEdit::SetTarget { index: 1 }),
            Command::EditRoute(RouteEdit::Restore {
                snapshot: String::new(),
            }),
            Command::DescribeRoute,
            Command::HitRoute {
                position: LatLon::new(52.0, 13.0).unwrap(),
                radius: Distance::from_m(500.0).unwrap(),
            },
            Command::Search {
                text: String::new(),
                near: None,
                clock,
            },
            Command::NearestAirports { from: None, clock },
            Command::DescribeAirport(here),
            Command::SetPlannedAltitude(None),
            Command::SetQnh(None),
            Command::SetAlertSettings(AlertSettings::default()),
            Command::AcknowledgeAlerts { airspace: None },
            Command::DescribeProfile(ProfileRequest {
                clock,
                columns: 100,
                reach: Distance::from_nm(30.0).unwrap(),
                whole_route: false,
            }),
            Command::SetPhase {
                phase: Phase::Fly,
                confirmed: false,
                clock,
            },
            Command::RestoreSession {
                snapshot: String::new(),
                clock,
            },
            Command::SimulateFlight {
                time: Duration::ZERO,
            },
        ];
        let ids: Vec<&str> = commands.iter().map(Command::id).collect();
        assert_eq!(ids, Command::IDS);
        for (index, id) in ids.iter().enumerate() {
            assert!(!id.is_empty());
            assert!(ids.iter().skip(index + 1).all(|other| other != id));
        }
    }

    /// CLI-003: Wegpunkte sind ICAO-Kennungen oder Koordinaten; alles andere
    /// wird abgelehnt, nicht gedeutet.
    #[test]
    fn cli_003_waypoint_references() {
        assert_eq!(
            WaypointRef::parse("EDAZ").unwrap(),
            WaypointRef::Airport("EDAZ".to_owned())
        );
        assert_eq!(
            WaypointRef::parse(" edaz ").unwrap(),
            WaypointRef::Airport("EDAZ".to_owned())
        );
        assert_eq!(
            WaypointRef::parse("52.2036,13.1586").unwrap(),
            WaypointRef::Position(LatLon::new(52.2036, 13.1586).unwrap())
        );
        assert_eq!(
            WaypointRef::parse(" -33.5 , -70.25 ").unwrap(),
            WaypointRef::Position(LatLon::new(-33.5, -70.25).unwrap())
        );
        for text in [
            "",
            "EDA",
            "EDAZX",
            "ED-Z",
            "ÄDAZ",
            "52.2036",
            "52.2036,",
            "52,2036,13,1586",
            "91.0,13.0",
            "52.0,181.0",
            "NaN,13.0",
            "nord,ost",
        ] {
            assert_eq!(
                WaypointRef::parse(text),
                Err(CoreError::InvalidWaypoint {
                    text: text.to_owned()
                }),
                "{text}"
            );
        }
    }
}
