//! Flugzeuge und Flüge (M7c).
//!
//! Ein **Flugzeug** wird einmal angelegt und danach nur noch ausgewählt
//! (ACFT-001). Ein **Flug** fasst zusammen, was zusammengehört: Flugzeug,
//! Route, geplante Höhe, Abflugzeit, Kraftstoff an Bord, dazu Wind und eine
//! eigene Reserve, wenn sie von der Vorgabe des Flugzeugs abweicht
//! (PLN-006). Es gibt immer genau einen offenen Flug; an ihm arbeiten die
//! Commands der Route und des Planens.
//!
//! Gespeichert wird auf dem Gerät, ohne Konto: Der Kern gibt alles als Text
//! heraus ([`crate::Core::flights_snapshot`]), die App legt ihn ab und gibt
//! ihn nach einem Neustart mit `flights.restore` zurück.
//!
//! Die Zahlen eines Profils gibt der Pilot ein. Der Kern liefert keine mit
//! und erfindet keine: Fehlt die Reisegeschwindigkeit, gibt es kein Navlog.

use std::time::Duration;

use ofd_flight::{AircraftKind, AircraftProfile, FuelFlow, FuelVolume, SpeedUnit, Wind};
use ofd_navdata::UtcTime;
use ofd_units::{AltitudeAmsl, Speed, TrueCourse};
use serde::{Deserialize, Serialize};

use crate::command::CoreError;
use crate::time::{unix_seconds, utc_from_unix};

/// Fassung des gesicherten Stands.
const SNAPSHOT_FORMAT: u32 = 1;

/// Name des Profils, das aus den Eingaben vor M7c entsteht (ACFT-004).
pub const LEGACY_AIRCRAFT_NAME: &str = "Mein Flugzeug";

/// Kennung eines Flugzeugs im Kern. Sie bleibt, solange es das Flugzeug
/// gibt, und wird nicht neu vergeben.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AircraftId(pub u64);

/// Kennung eines Flugs im Kern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FlightId(pub u64);

/// Ein angelegtes Flugzeug.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredAircraft {
    /// Die Kennung.
    pub id: AircraftId,
    /// Die Angaben des Piloten.
    pub profile: AircraftProfile,
    /// Wann die Angaben zuletzt geändert wurden.
    pub modified: UtcTime,
}

/// Was ein Flug außer seiner Route hält.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct FlightSetup {
    /// Das Flugzeug. Ohne Flugzeug gibt es Route, Lufträume und Gelände,
    /// aber kein Navlog.
    pub aircraft: Option<AircraftId>,
    /// Die geplante Reiseflughöhe.
    pub altitude: Option<AltitudeAmsl>,
    /// Die geplante Abflugzeit.
    pub departure: Option<UtcTime>,
    /// Kraftstoff an Bord beim Start. Ohne Angabe gilt für das Urteil der
    /// volle Tank des Flugzeugs.
    pub fuel_on_board: Option<FuelVolume>,
    /// Die Reserve dieses Flugs, wenn sie von der Vorgabe des Flugzeugs
    /// abweicht.
    pub reserve: Option<Duration>,
    /// Wind für die ganze Route; `None` heißt Windstille.
    pub wind: Option<Wind>,
}

/// Die Zeiten eines geflogenen Flugs in der Liste der Flüge.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FlownSummary {
    /// Wann der Pilot den Flug beendet hat.
    pub ended: Option<UtcTime>,
    /// Flugzeit.
    pub flight_time: Duration,
    /// Blockzeit.
    pub block_time: Duration,
    /// Zahl der Landungen.
    pub landings: u32,
}

/// Ein Flug in der Liste „Meine Flüge“.
#[derive(Debug, Clone, PartialEq)]
pub struct FlightEntry {
    /// Die Kennung.
    pub id: FlightId,
    /// Bezeichnung aus der Route, z.B. `EDAZ → EDDC`.
    pub title: String,
    /// Zahl der Wegpunkte.
    pub waypoints: usize,
    /// Was der Flug außer der Route hält.
    pub setup: FlightSetup,
    /// Name des Flugzeugs, wenn eines gewählt ist und es noch gibt.
    pub aircraft: Option<String>,
    /// Wann zuletzt etwas am Flug geändert wurde, wenn die App eine Uhrzeit
    /// genannt hat.
    pub modified: Option<UtcTime>,
    /// Die Zeiten, wenn der Flug geflogen ist.
    pub flown: Option<FlownSummary>,
    /// Ob das der offene Flug ist.
    pub current: bool,
}

/// Die Liste der Flüge.
#[derive(Debug, Clone, PartialEq)]
pub struct FlightList {
    /// Die Flüge, der zuletzt geänderte zuerst.
    pub flights: Vec<FlightEntry>,
    /// Der offene Flug.
    pub current: FlightId,
}

/// Die Liste der Flugzeuge.
#[derive(Debug, Clone, PartialEq)]
pub struct Hangar {
    /// Die Flugzeuge in der Reihenfolge, in der sie angelegt wurden.
    pub aircraft: Vec<StoredAircraft>,
    /// Das Flugzeug, das der Command angelegt oder geändert hat.
    pub changed: Option<AircraftId>,
    /// Das Flugzeug des offenen Flugs.
    pub selected: Option<AircraftId>,
}

/// Der offene Flug für die Oberfläche.
#[derive(Debug, Clone, PartialEq)]
pub struct FlightStatus {
    /// Die Kennung.
    pub id: FlightId,
    /// Was der Flug außer der Route hält.
    pub setup: FlightSetup,
    /// Das gewählte Flugzeug, wenn es eines gibt.
    pub aircraft: Option<StoredAircraft>,
    /// Die Reserve, mit der gerechnet wird: die des Flugs, sonst die Vorgabe
    /// des Flugzeugs.
    pub reserve: Option<Duration>,
    /// Die Einheit, in der Geschwindigkeiten zu diesem Flug stehen
    /// (ACFT-005): die des Flugzeugs, ohne Flugzeug Knoten.
    pub speed_unit: SpeedUnit,
    /// Die Zeiten, wenn der Flug geflogen ist.
    pub flown: Option<FlownSummary>,
}

/// Die Angaben fürs Navlog, wie die App sie vor M7c gesichert hat
/// (ACFT-004): ein Satz Werte, der für jede Route galt.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LegacyPlanning {
    /// Reisegeschwindigkeit, wenn eine eingegeben war.
    pub true_airspeed: Option<Speed>,
    /// Verbrauch, wenn einer eingegeben war.
    pub fuel_flow: Option<FuelFlow>,
    /// Reserve; vor M7c stand sie immer da, mit 30 Minuten als Vorgabe.
    pub reserve: Duration,
    /// Wind, wenn einer eingegeben war.
    pub wind: Option<Wind>,
    /// Geplante Flughöhe, wenn eine eingegeben war.
    pub altitude: Option<AltitudeAmsl>,
    /// Die gesicherte Route, wenn es eine gab.
    pub route: Option<String>,
}

/// Ein Flug, wie der Kern ihn hält. Die Route liegt als gesicherter Text
/// vor und wird beim Öffnen gegen die geladenen Daten wiederhergestellt.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct StoredFlight {
    pub id: FlightId,
    pub setup: FlightSetup,
    pub route: Option<String>,
    pub modified: Option<UtcTime>,
    pub flown: Option<FlownSummary>,
}

/// Alle Flugzeuge und Flüge.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FlightBook {
    aircraft: Vec<StoredAircraft>,
    next_aircraft: u64,
    /// Alle Flüge samt dem offenen. Der Eintrag des offenen Flugs wird aus
    /// dem lebenden Stand des Kerns aufgefrischt, bevor er gebraucht wird.
    flights: Vec<StoredFlight>,
    next_flight: u64,
    current: FlightId,
    /// Das zuletzt gewählte Flugzeug; ein neuer Flug nimmt es (ACFT-003).
    last_aircraft: Option<AircraftId>,
}

impl Default for FlightBook {
    fn default() -> Self {
        Self {
            aircraft: Vec::new(),
            next_aircraft: 1,
            flights: vec![StoredFlight {
                id: FlightId(1),
                setup: FlightSetup::default(),
                route: None,
                modified: None,
                flown: None,
            }],
            next_flight: 2,
            current: FlightId(1),
            last_aircraft: None,
        }
    }
}

impl FlightBook {
    /// Die Flugzeuge.
    pub(crate) fn aircraft(&self) -> &[StoredAircraft] {
        &self.aircraft
    }

    /// Ein Flugzeug über seine Kennung.
    pub(crate) fn aircraft_by_id(&self, id: AircraftId) -> Option<&StoredAircraft> {
        self.aircraft.iter().find(|aircraft| aircraft.id == id)
    }

    fn known(&self, id: AircraftId) -> Result<usize, CoreError> {
        self.aircraft
            .iter()
            .position(|aircraft| aircraft.id == id)
            .ok_or(CoreError::UnknownAircraft { id })
    }

    /// `aircraft.create`: legt ein Flugzeug an.
    pub(crate) fn create_aircraft(
        &mut self,
        profile: AircraftProfile,
        now: UtcTime,
    ) -> Result<AircraftId, CoreError> {
        let profile = profile.checked().map_err(CoreError::Aircraft)?;
        let id = AircraftId(self.next_aircraft);
        self.next_aircraft += 1;
        self.aircraft.push(StoredAircraft {
            id,
            profile,
            modified: now,
        });
        Ok(id)
    }

    /// `aircraft.update`: ersetzt die Angaben eines Flugzeugs. Ändert sich
    /// nichts, bleibt auch der Zeitpunkt der letzten Änderung.
    pub(crate) fn update_aircraft(
        &mut self,
        id: AircraftId,
        profile: AircraftProfile,
        now: UtcTime,
    ) -> Result<(), CoreError> {
        let index = self.known(id)?;
        let profile = profile.checked().map_err(CoreError::Aircraft)?;
        if let Some(stored) = self.aircraft.get_mut(index)
            && stored.profile != profile
        {
            stored.profile = profile;
            stored.modified = now;
        }
        Ok(())
    }

    /// `aircraft.duplicate`: legt eine Kopie an. Sie heißt wie das Vorbild
    /// mit dem Zusatz „(Kopie)“ und hat kein Kennzeichen, weil zwei
    /// Flugzeuge nicht dasselbe tragen.
    pub(crate) fn duplicate_aircraft(
        &mut self,
        id: AircraftId,
        now: UtcTime,
    ) -> Result<AircraftId, CoreError> {
        let index = self.known(id)?;
        let mut profile = self
            .aircraft
            .get(index)
            .map(|aircraft| aircraft.profile.clone())
            .ok_or(CoreError::UnknownAircraft { id })?;
        let suffix = " (Kopie)";
        let room = ofd_flight::MAX_NAME_CHARS.saturating_sub(suffix.chars().count());
        profile.name = profile.name.chars().take(room).collect::<String>() + suffix;
        profile.registration = None;
        self.create_aircraft(profile, now)
    }

    /// `aircraft.delete`: entfernt ein Flugzeug. Flüge, die es benutzt
    /// haben, haben danach keines.
    pub(crate) fn delete_aircraft(&mut self, id: AircraftId) -> Result<(), CoreError> {
        let index = self.known(id)?;
        self.aircraft.remove(index);
        for flight in &mut self.flights {
            if flight.setup.aircraft == Some(id) {
                flight.setup.aircraft = None;
            }
        }
        if self.last_aircraft == Some(id) {
            self.last_aircraft = None;
        }
        Ok(())
    }

    /// Der offene Flug.
    pub(crate) fn current(&self) -> FlightId {
        self.current
    }

    /// Das zuletzt gewählte Flugzeug.
    pub(crate) fn last_aircraft(&self) -> Option<AircraftId> {
        self.last_aircraft
    }

    /// Merkt, welches Flugzeug zuletzt gewählt wurde.
    pub(crate) fn remember_aircraft(&mut self, id: AircraftId) {
        self.last_aircraft = Some(id);
    }

    /// Ein Flug über seine Kennung.
    pub(crate) fn flight(&self, id: FlightId) -> Result<&StoredFlight, CoreError> {
        self.flights
            .iter()
            .find(|flight| flight.id == id)
            .ok_or(CoreError::UnknownFlight { id })
    }

    /// Der Eintrag des offenen Flugs.
    pub(crate) fn current_flight(&self) -> Option<&StoredFlight> {
        self.flights.iter().find(|flight| flight.id == self.current)
    }

    /// Frischt den Eintrag des offenen Flugs aus dem lebenden Stand auf.
    /// Ändert sich etwas und ist `now` bekannt, gilt der Flug als jetzt
    /// geändert.
    pub(crate) fn store_current(
        &mut self,
        setup: FlightSetup,
        route: Option<String>,
        now: Option<UtcTime>,
    ) {
        let current = self.current;
        if let Some(flight) = self.flights.iter_mut().find(|flight| flight.id == current)
            && (flight.setup != setup || flight.route != route)
        {
            flight.setup = setup;
            flight.route = route;
            if now.is_some() {
                flight.modified = now;
            }
        }
    }

    /// Hält die Zeiten des geflogenen Flugs am offenen Flug fest.
    pub(crate) fn mark_flown(&mut self, flown: FlownSummary) {
        let current = self.current;
        if let Some(flight) = self.flights.iter_mut().find(|flight| flight.id == current) {
            flight.flown = Some(flown);
        }
    }

    /// Legt einen Flug an und macht ihn zum offenen.
    pub(crate) fn add_and_open(
        &mut self,
        setup: FlightSetup,
        route: Option<String>,
        now: Option<UtcTime>,
    ) -> FlightId {
        let id = FlightId(self.next_flight);
        self.next_flight += 1;
        self.flights.push(StoredFlight {
            id,
            setup,
            route,
            modified: now,
            flown: None,
        });
        self.current = id;
        id
    }

    /// Macht einen vorhandenen Flug zum offenen.
    pub(crate) fn open(&mut self, id: FlightId) -> Result<&StoredFlight, CoreError> {
        self.flight(id)?;
        self.current = id;
        self.flight(id)
    }

    /// Entfernt einen Flug. War es der offene, ist danach keiner offen; der
    /// Aufrufer öffnet einen anderen oder legt einen neuen an.
    pub(crate) fn remove(&mut self, id: FlightId) -> Result<(), CoreError> {
        let index = self
            .flights
            .iter()
            .position(|flight| flight.id == id)
            .ok_or(CoreError::UnknownFlight { id })?;
        self.flights.remove(index);
        Ok(())
    }

    /// Der zuletzt geänderte Flug außer `except`.
    pub(crate) fn most_recent(&self, except: FlightId) -> Option<FlightId> {
        self.flights
            .iter()
            .filter(|flight| flight.id != except)
            .max_by_key(|flight| (flight.modified, flight.id))
            .map(|flight| flight.id)
    }

    /// Alle Flüge, der zuletzt geänderte zuerst.
    pub(crate) fn flights(&self) -> Vec<&StoredFlight> {
        let mut flights: Vec<&StoredFlight> = self.flights.iter().collect();
        flights.sort_by_key(|flight| std::cmp::Reverse((flight.modified, flight.id)));
        flights
    }

    /// Ob noch nichts angelegt ist: kein Flugzeug und nur der leere Flug,
    /// mit dem der Kern beginnt.
    pub(crate) fn is_untouched(&self) -> bool {
        self.aircraft.is_empty()
            && matches!(self.flights.as_slice(), [only]
                if only.setup == FlightSetup::default() && only.route.is_none() && only.flown.is_none())
    }

    /// Sichert alles als Text, den [`FlightBook::restored`] wieder liest.
    pub(crate) fn snapshot(&self) -> Option<String> {
        let snapshot = Snapshot {
            format: SNAPSHOT_FORMAT,
            aircraft: self.aircraft.iter().map(SavedAircraft::from).collect(),
            next_aircraft: self.next_aircraft,
            flights: self.flights.iter().map(SavedFlight::from).collect(),
            next_flight: self.next_flight,
            current: self.current.0,
            last_aircraft: self.last_aircraft.map(|id| id.0),
        };
        serde_json::to_string(&snapshot).ok()
    }

    /// Liest einen gesicherten Stand. Ein Stand, der sich nicht vollständig
    /// lesen lässt, wird ganz abgelehnt: Ein halbes Flugzeug wäre ein
    /// anderes Flugzeug.
    pub(crate) fn restored(snapshot: &str) -> Result<Self, CoreError> {
        let unreadable = |detail: String| CoreError::Snapshot { detail };
        let saved: Snapshot =
            serde_json::from_str(snapshot).map_err(|err| unreadable(err.to_string()))?;
        if saved.format != SNAPSHOT_FORMAT {
            return Err(unreadable(format!(
                "Format {} statt {SNAPSHOT_FORMAT}",
                saved.format
            )));
        }
        let aircraft = saved
            .aircraft
            .iter()
            .map(SavedAircraft::stored)
            .collect::<Result<Vec<_>, _>>()?;
        let mut flights = saved
            .flights
            .iter()
            .map(SavedFlight::stored)
            .collect::<Result<Vec<_>, _>>()?;
        let unique = |ids: Vec<u64>| {
            let mut sorted = ids.clone();
            sorted.sort_unstable();
            sorted.dedup();
            sorted.len() == ids.len()
        };
        if !unique(aircraft.iter().map(|aircraft| aircraft.id.0).collect())
            || !unique(flights.iter().map(|flight| flight.id.0).collect())
        {
            return Err(unreadable("eine Kennung kommt doppelt vor".to_owned()));
        }
        // Ein Flug nennt nur ein Flugzeug, das es gibt.
        for flight in &mut flights {
            if flight
                .setup
                .aircraft
                .is_some_and(|id| !aircraft.iter().any(|aircraft| aircraft.id == id))
            {
                flight.setup.aircraft = None;
            }
        }
        let highest = |ids: &mut dyn Iterator<Item = u64>| ids.max().unwrap_or(0);
        let mut book = Self {
            next_aircraft: saved
                .next_aircraft
                .max(highest(&mut aircraft.iter().map(|aircraft| aircraft.id.0)) + 1),
            next_flight: saved
                .next_flight
                .max(highest(&mut flights.iter().map(|flight| flight.id.0)) + 1),
            last_aircraft: saved
                .last_aircraft
                .map(AircraftId)
                .filter(|id| aircraft.iter().any(|aircraft| aircraft.id == *id)),
            aircraft,
            flights,
            current: FlightId(saved.current),
        };
        if book.current_flight().is_none() {
            // Ohne offenen Flug beginnt ein neuer, leerer.
            book.add_and_open(FlightSetup::default(), None, None);
        }
        Ok(book)
    }
}

/// Der gesicherte Stand.
#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    format: u32,
    aircraft: Vec<SavedAircraft>,
    next_aircraft: u64,
    flights: Vec<SavedFlight>,
    next_flight: u64,
    current: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_aircraft: Option<u64>,
}

/// Ein Flugzeug im gesicherten Stand. Die Geschwindigkeit steht in Metern
/// je Sekunde, wie der Kern sie hält, damit beim Sichern und Lesen nichts
/// gerundet wird.
#[derive(Debug, Serialize, Deserialize)]
struct SavedAircraft {
    id: u64,
    name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    registration: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cruise_mps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fuel_flow_lph: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    usable_fuel_l: Option<f64>,
    reserve_s: f64,
    speed_unit: String,
    modified_unix: f64,
}

impl From<&StoredAircraft> for SavedAircraft {
    fn from(aircraft: &StoredAircraft) -> Self {
        let profile = &aircraft.profile;
        Self {
            id: aircraft.id.0,
            name: profile.name.clone(),
            registration: profile.registration.clone(),
            kind: profile.kind.map(|kind| kind.code().to_owned()),
            cruise_mps: profile.cruise_speed.map(Speed::as_mps),
            fuel_flow_lph: profile.fuel_flow.map(FuelFlow::as_liters_per_hour),
            usable_fuel_l: profile.usable_fuel.map(FuelVolume::as_liters),
            reserve_s: profile.reserve.as_secs_f64(),
            speed_unit: profile.speed_unit.code().to_owned(),
            modified_unix: unix_seconds(aircraft.modified),
        }
    }
}

fn unreadable(what: &str) -> CoreError {
    CoreError::Snapshot {
        detail: format!("{what} nicht lesbar"),
    }
}

fn duration(seconds: f64, what: &str) -> Result<Duration, CoreError> {
    Duration::try_from_secs_f64(seconds).map_err(|_| unreadable(what))
}

impl SavedAircraft {
    fn stored(&self) -> Result<StoredAircraft, CoreError> {
        let profile = AircraftProfile {
            name: self.name.clone(),
            registration: self.registration.clone(),
            kind: self
                .kind
                .as_deref()
                .map(|code| AircraftKind::from_code(code).ok_or_else(|| unreadable("Art")))
                .transpose()?,
            cruise_speed: self
                .cruise_mps
                .map(|mps| Speed::from_mps(mps).map_err(|_| unreadable("Reisegeschwindigkeit")))
                .transpose()?,
            fuel_flow: self
                .fuel_flow_lph
                .map(|flow| {
                    FuelFlow::from_liters_per_hour(flow).map_err(|_| unreadable("Verbrauch"))
                })
                .transpose()?,
            usable_fuel: self
                .usable_fuel_l
                .map(|liters| FuelVolume::from_liters(liters).map_err(|_| unreadable("Tankinhalt")))
                .transpose()?,
            reserve: duration(self.reserve_s, "Reserve")?,
            speed_unit: SpeedUnit::from_code(&self.speed_unit)
                .ok_or_else(|| unreadable("Einheit der Geschwindigkeit"))?,
        }
        .checked()
        .map_err(|err| CoreError::Snapshot {
            detail: format!("{}: {err}", self.name),
        })?;
        Ok(StoredAircraft {
            id: AircraftId(self.id),
            profile,
            modified: utc_from_unix(self.modified_unix.floor())
                .map_err(|_| unreadable("Zeitpunkt der Änderung"))?,
        })
    }
}

/// Ein Flug im gesicherten Stand. Uhrzeiten sind Sekunden seit 1970 in UTC.
#[derive(Debug, Serialize, Deserialize)]
struct SavedFlight {
    id: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aircraft: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    altitude_ft: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    departure_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fuel_on_board_l: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reserve_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wind_from_deg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    wind_mps: Option<f64>,
    /// Die Route, wie `route.restore` sie liest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    route: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    modified_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flown: Option<SavedFlown>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SavedFlown {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ended_unix: Option<f64>,
    flight_s: f64,
    block_s: f64,
    landings: u32,
}

impl From<&StoredFlight> for SavedFlight {
    fn from(flight: &StoredFlight) -> Self {
        let setup = &flight.setup;
        Self {
            id: flight.id.0,
            aircraft: setup.aircraft.map(|id| id.0),
            altitude_ft: setup.altitude.map(AltitudeAmsl::as_ft),
            departure_unix: setup.departure.map(unix_seconds),
            fuel_on_board_l: setup.fuel_on_board.map(FuelVolume::as_liters),
            reserve_s: setup.reserve.map(|reserve| reserve.as_secs_f64()),
            wind_from_deg: setup.wind.map(|wind| wind.from.as_degrees()),
            wind_mps: setup.wind.map(|wind| wind.speed.as_mps()),
            route: flight.route.clone(),
            modified_unix: flight.modified.map(unix_seconds),
            flown: flight.flown.map(|flown| SavedFlown {
                ended_unix: flown.ended.map(unix_seconds),
                flight_s: flown.flight_time.as_secs_f64(),
                block_s: flown.block_time.as_secs_f64(),
                landings: flown.landings,
            }),
        }
    }
}

impl SavedFlight {
    fn stored(&self) -> Result<StoredFlight, CoreError> {
        // Eine Uhrzeit, die sich nicht lesen lässt, fehlt.
        let utc = |seconds: Option<f64>| seconds.and_then(|unix| utc_from_unix(unix.floor()).ok());
        let wind = match (self.wind_from_deg, self.wind_mps) {
            (Some(from), Some(speed)) => Some(Wind {
                from: TrueCourse::from_degrees(from).map_err(|_| unreadable("Windrichtung"))?,
                speed: Speed::from_mps(speed).map_err(|_| unreadable("Windgeschwindigkeit"))?,
            }),
            _ => None,
        };
        Ok(StoredFlight {
            id: FlightId(self.id),
            setup: FlightSetup {
                aircraft: self.aircraft.map(AircraftId),
                altitude: self
                    .altitude_ft
                    .map(|feet| AltitudeAmsl::from_ft(feet).map_err(|_| unreadable("Flughöhe")))
                    .transpose()?,
                departure: utc(self.departure_unix),
                fuel_on_board: self
                    .fuel_on_board_l
                    .map(|liters| {
                        FuelVolume::from_liters(liters)
                            .map_err(|_| unreadable("Kraftstoff an Bord"))
                    })
                    .transpose()?,
                reserve: self
                    .reserve_s
                    .map(|seconds| duration(seconds, "Reserve"))
                    .transpose()?,
                wind,
            },
            route: self.route.clone(),
            modified: utc(self.modified_unix),
            flown: self
                .flown
                .as_ref()
                .map(|flown| -> Result<FlownSummary, CoreError> {
                    Ok(FlownSummary {
                        ended: utc(flown.ended_unix),
                        flight_time: duration(flown.flight_s, "Flugzeit")?,
                        block_time: duration(flown.block_s, "Blockzeit")?,
                        landings: flown.landings,
                    })
                })
                .transpose()?,
        })
    }
}
