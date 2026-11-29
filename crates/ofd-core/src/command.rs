//! Die Commands des Kerns.
//!
//! Jede Nutzeraktion ist ein [`Command`] mit fester Kennung und Parametern.
//! Die Oberflächen (CLI, später SwiftUI und der MCP-Kanal) bauen nur
//! Commands und zeigen deren [`Outcome`]; sie rechnen nichts selbst.

use std::fmt;
use std::time::Duration;

use ofd_flight::{PositionError, PositionFix, RouteError};
use ofd_geo::LatLon;
use ofd_navdata::{NavdataError, PackageError};

use crate::moving_map::{InspectMap, Inspection, Orientation, Theme};
use crate::plan::RoutePlan;
use crate::state::DataStatus;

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
}

impl Command {
    /// Kennungen aller Commands, in der Reihenfolge der Varianten.
    pub const IDS: [&'static str; 12] = [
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
}

/// Fehler des Kerns.
#[derive(Debug, Clone, PartialEq)]
pub enum CoreError {
    /// Das Datenpaket ist nicht signiert, beschädigt oder unlesbar.
    Package(PackageError),
    /// Das Paket ist in Ordnung, enthält aber keine Navigationsdaten.
    NotNavdata,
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
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Package(err) => write!(f, "Datenpaket abgelehnt: {err}"),
            Self::NotNavdata => write!(f, "das Paket enthält keine Navigationsdaten"),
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

    use ofd_flight::PositionFix;
    use ofd_geo::LatLon;
    use ofd_units::Distance;

    use super::{Command, CoreError, PlanRoute, WaypointRef};
    use crate::moving_map::{InspectMap, Orientation, Theme};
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
