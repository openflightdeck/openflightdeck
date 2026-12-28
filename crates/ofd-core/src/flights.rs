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
//!
//! Seit M9 gehören zum Flugzeug auch seine Checklisten (CHK-001) und, im
//! Profil, das Beladeblatt. Zum Flug gehören die Beladung (WB-002) und die
//! abgehakten Punkte der Checklisten (CHK-002); beides steht in
//! [`FlightExtras`] neben dem [`FlightSetup`].

use std::time::Duration;

use ofd_flight::{
    AircraftKind, AircraftProfile, ArmUnit, Checklist, ChecklistItem, ChecklistKind,
    EmergencyRadio, EnvelopePoint, FplAircraft, FuelFlow, FuelVolume, LifeJackets, LoadSheet,
    LoadStation, Loading, MAX_ALTERNATES, MAX_CHECKLISTS, MAX_PERSONS, MassUnit, SpeedUnit,
    SurvivalEquipment, VerticalPerformance, WakeCategory, Wind,
};
use ofd_navdata::UtcTime;
use ofd_units::{AltitudeAmsl, Distance, Mass, Speed, TrueCourse};
use serde::{Deserialize, Serialize};

use crate::command::CoreError;
use crate::flightplan::{FiledPlan, FplDetails, MAX_PILOT_CHARS, MAX_REMARK_CHARS, PilotInfo};
use crate::time::{unix_seconds, utc_from_unix};

/// Fassung des gesicherten Stands. Fassung 2 (M9) kennt zusätzlich Steig-
/// und Sinkflug, Beladeblatt und Checklisten am Flugzeug sowie Beladung und
/// abgehakte Punkte am Flug.
const SNAPSHOT_FORMAT: u32 = 2;

/// Die älteste Fassung, die noch gelesen wird: der Stand von M7c und M8.
/// Ihm fehlt nur, was M9 dazugebracht hat.
const OLDEST_SNAPSHOT_FORMAT: u32 = 1;

/// Name des Profils, das aus den Eingaben vor M7c entsteht (ACFT-004).
pub const LEGACY_AIRCRAFT_NAME: &str = "Mein Flugzeug";

/// Kennung eines Flugzeugs im Kern. Sie bleibt, solange es das Flugzeug
/// gibt, und wird nicht neu vergeben.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AircraftId(pub u64);

/// Kennung eines Flugs im Kern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FlightId(pub u64);

/// Kennung einer Checkliste im Kern. Sie bleibt, solange es die Checkliste
/// gibt, und wird nicht neu vergeben.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChecklistId(pub u64);

/// Eine Checkliste eines Flugzeugs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredChecklist {
    /// Die Kennung.
    pub id: ChecklistId,
    /// Name, Art und Punkte.
    pub checklist: Checklist,
}

/// Ein angelegtes Flugzeug.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredAircraft {
    /// Die Kennung.
    pub id: AircraftId,
    /// Die Angaben des Piloten.
    pub profile: AircraftProfile,
    /// Die Checklisten in der Reihenfolge, in der der Pilot sie abarbeitet.
    pub checklists: Vec<StoredChecklist>,
    /// Was der Flugplan über das Flugzeug wissen will (FPL-001), wenn der
    /// Pilot es angegeben hat.
    pub flight_plan: Option<FplAircraft>,
    /// Wann die Angaben zuletzt geändert wurden.
    pub modified: UtcTime,
}

/// Die abgehakten Punkte einer Checkliste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistTicks {
    /// Die Checkliste.
    pub checklist: ChecklistId,
    /// Die Nummern der abgehakten Punkte, ab 0, aufsteigend.
    pub items: Vec<usize>,
}

/// Was ein Flug außer Route und [`FlightSetup`] hält: die Beladung (WB-002)
/// und die abgehakten Punkte der Checklisten (CHK-002). Beides gehört zum
/// Flug und zum Flugzeug; wechselt das Flugzeug, beginnt beides leer.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct FlightExtras {
    /// Was an welcher Station des Beladeblatts liegt.
    pub loading: Loading,
    /// Die abgehakten Punkte je Checkliste.
    pub checks: Vec<ChecklistTicks>,
    /// Die Angaben des Piloten zum Flugplan (FPL-001). Sie gehören zum
    /// Flug, nicht zum Flugzeug, und bleiben bei einem anderen Flugzeug.
    pub flight_plan: FplDetails,
}

impl FlightExtras {
    /// Was bei einem anderen Flugzeug bleibt: die Angaben zum Flugplan.
    /// Beladung und Haken beginnen leer. Was als aufgegeben festgehalten
    /// ist, bleibt auch: Der Flugplan nennt dann ein anderes Flugzeug, und
    /// die App sagt, dass er nicht mehr stimmt.
    #[must_use]
    pub fn for_other_aircraft(&self) -> Self {
        Self {
            flight_plan: self.flight_plan.clone(),
            ..Self::default()
        }
    }

    /// Die abgehakten Punkte der Checkliste `id`.
    #[must_use]
    pub fn ticked(&self, id: ChecklistId) -> &[usize] {
        self.checks
            .iter()
            .find(|ticks| ticks.checklist == id)
            .map_or(&[], |ticks| ticks.items.as_slice())
    }

    /// Hakt den Punkt `item` der Checkliste `id` ab oder nimmt den Haken
    /// zurück.
    pub(crate) fn set_tick(&mut self, id: ChecklistId, item: usize, on: bool) {
        let position = self.checks.iter().position(|ticks| ticks.checklist == id);
        let index = match (position, on) {
            (Some(index), _) => index,
            (None, false) => return,
            (None, true) => {
                self.checks.push(ChecklistTicks {
                    checklist: id,
                    items: Vec::new(),
                });
                self.checks.len() - 1
            }
        };
        let Some(ticks) = self.checks.get_mut(index) else {
            return;
        };
        ticks.items.retain(|ticked| *ticked != item);
        if on {
            ticks.items.push(item);
            ticks.items.sort_unstable();
        }
        if ticks.items.is_empty() {
            self.checks.remove(index);
        }
    }

    /// Nimmt alle Haken der Checkliste `id` zurück, ohne Angabe die aller
    /// Checklisten.
    pub(crate) fn reset_ticks(&mut self, id: Option<ChecklistId>) {
        match id {
            Some(id) => self.checks.retain(|ticks| ticks.checklist != id),
            None => self.checks.clear(),
        }
    }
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

/// Ein Flug in der Liste „Flüge“.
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
    /// Die Beladung, wie der Pilot sie angegeben hat.
    pub extras: FlightExtras,
    /// Masse und Schwerpunkt des Flugs (WB-003).
    pub loading: crate::loading::LoadingState,
}

/// Das Angebot „Voll getankt“ neben „Kraftstoff an Bord“ (FUEL-004).
#[derive(Debug, Clone, PartialEq)]
pub struct FullTankOffer {
    /// Der ausfliegbare Tankinhalt des gewählten Flugzeugs: Das wird mit
    /// [`crate::Command::FillTank`] zur Angabe des Piloten.
    pub fuel: FuelVolume,
    /// Die Beschriftung des Knopfs mit der Menge, z.B. `Voll getankt
    /// (150 l)`: Der Pilot sieht, was er übernimmt.
    pub label: String,
}

/// Der Knopf „Voll getankt“ in der Zeile „Kraftstoff an Bord“ (FUEL-004):
/// Er steht da, solange das gewählte Flugzeug seinen Tankinhalt nennt, und
/// zeigt, ob der volle Tank die Angabe des Piloten ist.
#[derive(Debug, Clone, PartialEq)]
pub struct FullTank {
    /// Der ausfliegbare Tankinhalt des gewählten Flugzeugs.
    pub fuel: FuelVolume,
    /// Die Beschriftung des Knopfs; die Menge steht im Feld daneben.
    pub label: String,
    /// Ob der Pilot genau den vollen Tank angegeben hat, mit dem Knopf oder
    /// von Hand. Ein voller Tank, den die Planung ohne Angabe nur annimmt,
    /// ist keine Angabe.
    pub stated: bool,
}

impl FlightStatus {
    /// Der Knopf „Voll getankt“ mit seinem Zustand (FUEL-004). Ohne
    /// Flugzeug und ohne Tankinhalt im Profil gibt es ihn nicht. Ist er an,
    /// nimmt ein Tipp die Angabe zurück ([`crate::Command::SetFuelOnBoard`]
    /// ohne Menge), sonst trägt er den vollen Tank ein
    /// ([`crate::Command::FillTank`]).
    #[must_use]
    pub fn full_tank(&self) -> Option<FullTank> {
        let fuel = self.aircraft.as_ref()?.profile.usable_fuel?;
        Some(FullTank {
            fuel,
            label: crate::wording::FULL_TANK.to_owned(),
            stated: self.setup.fuel_on_board == Some(fuel),
        })
    }

    /// „Voll getankt“ (FUEL-004): Das Angebot gibt es, wenn das gewählte
    /// Flugzeug seinen ausfliegbaren Tankinhalt nennt und der Pilot nicht
    /// schon genau diese Menge angegeben hat. Ein voller Tank, den die
    /// Planung ohne Angabe nur annimmt, ist keine Angabe: Dann steht das
    /// Angebot da.
    #[must_use]
    pub fn full_tank_offer(&self) -> Option<FullTankOffer> {
        let fuel = self.aircraft.as_ref()?.profile.usable_fuel?;
        (self.setup.fuel_on_board != Some(fuel)).then(|| FullTankOffer {
            fuel,
            label: format!("{} ({:.0} l)", crate::wording::FULL_TANK, fuel.as_liters()),
        })
    }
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
    pub extras: FlightExtras,
    pub route: Option<String>,
    pub modified: Option<UtcTime>,
    pub flown: Option<FlownSummary>,
}

/// Alle Flugzeuge und Flüge.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FlightBook {
    aircraft: Vec<StoredAircraft>,
    next_aircraft: u64,
    next_checklist: u64,
    /// Alle Flüge samt dem offenen. Der Eintrag des offenen Flugs wird aus
    /// dem lebenden Stand des Kerns aufgefrischt, bevor er gebraucht wird.
    flights: Vec<StoredFlight>,
    next_flight: u64,
    current: FlightId,
    /// Das zuletzt gewählte Flugzeug; ein neuer Flug nimmt es (ACFT-003).
    last_aircraft: Option<AircraftId>,
    /// Der verantwortliche Pilot, für Flugplan und Logbuch.
    pilot: PilotInfo,
}

impl Default for FlightBook {
    fn default() -> Self {
        Self {
            aircraft: Vec::new(),
            next_aircraft: 1,
            next_checklist: 1,
            flights: vec![StoredFlight {
                id: FlightId(1),
                setup: FlightSetup::default(),
                extras: FlightExtras::default(),
                route: None,
                modified: None,
                flown: None,
            }],
            next_flight: 2,
            current: FlightId(1),
            last_aircraft: None,
            pilot: PilotInfo::default(),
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
            checklists: Vec::new(),
            flight_plan: None,
            modified: now,
        });
        Ok(id)
    }

    /// `aircraft.flight-plan`: setzt, was der Flugplan über das Flugzeug
    /// wissen will.
    pub(crate) fn set_aircraft_flight_plan(
        &mut self,
        id: AircraftId,
        data: Option<FplAircraft>,
        now: UtcTime,
    ) -> Result<(), CoreError> {
        let index = self.known(id)?;
        let data = data
            .map(FplAircraft::checked)
            .transpose()
            .map_err(CoreError::FlightPlanAircraft)?;
        if let Some(stored) = self.aircraft.get_mut(index)
            && stored.flight_plan != data
        {
            stored.flight_plan = data;
            stored.modified = now;
        }
        Ok(())
    }

    /// Der verantwortliche Pilot.
    pub(crate) fn pilot(&self) -> &PilotInfo {
        &self.pilot
    }

    /// `pilot.set`: setzt Name und Telefonnummer des Piloten.
    pub(crate) fn set_pilot(&mut self, pilot: PilotInfo) -> Result<(), CoreError> {
        let tidy = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        let pilot = PilotInfo {
            name: tidy(&pilot.name),
            phone: tidy(&pilot.phone),
        };
        if pilot.name.chars().count() > MAX_PILOT_CHARS
            || pilot.phone.chars().count() > MAX_PILOT_CHARS
        {
            return Err(CoreError::FlightPlanDetails {
                detail: format!("Name und Telefonnummer haben höchstens {MAX_PILOT_CHARS} Zeichen"),
            });
        }
        self.pilot = pilot;
        Ok(())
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
    /// Flugzeuge nicht dasselbe tragen. Beladeblatt und Checklisten kommen
    /// mit; der Pilot prüft sie für das andere Flugzeug.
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
        let lists: Vec<Checklist> = self
            .aircraft
            .get(index)
            .map(|aircraft| {
                aircraft
                    .checklists
                    .iter()
                    .map(|stored| stored.checklist.clone())
                    .collect()
            })
            .unwrap_or_default();
        let flight_plan = self
            .aircraft
            .get(index)
            .and_then(|aircraft| aircraft.flight_plan.clone());
        let copy = self.create_aircraft(profile, now)?;
        for checklist in lists {
            self.create_checklist(copy, checklist, now)?;
        }
        // Typ, Ausrüstung und Farbe kommen mit; der Pilot prüft sie für das
        // andere Flugzeug.
        if let Some(stored) = self
            .aircraft
            .iter_mut()
            .find(|aircraft| aircraft.id == copy)
        {
            stored.flight_plan = flight_plan;
        }
        Ok(copy)
    }

    /// `aircraft.delete`: entfernt ein Flugzeug. Flüge, die es benutzt
    /// haben, haben danach keines und damit auch keine Beladung und keine
    /// abgehakten Checklisten mehr.
    pub(crate) fn delete_aircraft(&mut self, id: AircraftId) -> Result<(), CoreError> {
        let index = self.known(id)?;
        self.aircraft.remove(index);
        for flight in &mut self.flights {
            if flight.setup.aircraft == Some(id) {
                flight.setup.aircraft = None;
                flight.extras = flight.extras.for_other_aircraft();
            }
        }
        if self.last_aircraft == Some(id) {
            self.last_aircraft = None;
        }
        Ok(())
    }

    /// Das Flugzeug, zu dem die Checkliste `id` gehört, und ihre Stelle
    /// dort.
    fn checklist_place(&self, id: ChecklistId) -> Result<(usize, usize), CoreError> {
        self.aircraft
            .iter()
            .enumerate()
            .find_map(|(aircraft, stored)| {
                stored
                    .checklists
                    .iter()
                    .position(|list| list.id == id)
                    .map(|list| (aircraft, list))
            })
            .ok_or(CoreError::UnknownChecklist { id })
    }

    /// Die Checkliste `id` mit dem Flugzeug, zu dem sie gehört.
    pub(crate) fn checklist(
        &self,
        id: ChecklistId,
    ) -> Result<(&StoredAircraft, &StoredChecklist), CoreError> {
        let (aircraft, list) = self.checklist_place(id)?;
        self.aircraft
            .get(aircraft)
            .and_then(|aircraft| Some((aircraft, aircraft.checklists.get(list)?)))
            .ok_or(CoreError::UnknownChecklist { id })
    }

    /// `checklist.create`: hängt dem Flugzeug eine Checkliste an.
    pub(crate) fn create_checklist(
        &mut self,
        aircraft: AircraftId,
        checklist: Checklist,
        now: UtcTime,
    ) -> Result<ChecklistId, CoreError> {
        let index = self.known(aircraft)?;
        let checklist = checklist.checked().map_err(CoreError::Checklist)?;
        let id = ChecklistId(self.next_checklist);
        let stored = self
            .aircraft
            .get_mut(index)
            .ok_or(CoreError::UnknownAircraft { id: aircraft })?;
        if stored.checklists.len() >= MAX_CHECKLISTS {
            return Err(CoreError::TooManyChecklists);
        }
        stored.checklists.push(StoredChecklist { id, checklist });
        stored.modified = now;
        self.next_checklist += 1;
        Ok(id)
    }

    /// `checklist.update`: ersetzt Name, Art und Punkte einer Checkliste.
    /// Ändert sich etwas, gelten ihre Haken in keinem Flug mehr: Die Punkte
    /// sind andere. Liefert, ob sich etwas geändert hat.
    pub(crate) fn update_checklist(
        &mut self,
        id: ChecklistId,
        checklist: Checklist,
        now: UtcTime,
    ) -> Result<bool, CoreError> {
        let (aircraft, list) = self.checklist_place(id)?;
        let checklist = checklist.checked().map_err(CoreError::Checklist)?;
        let Some(owner) = self.aircraft.get_mut(aircraft) else {
            return Err(CoreError::UnknownChecklist { id });
        };
        let Some(stored) = owner.checklists.get_mut(list) else {
            return Err(CoreError::UnknownChecklist { id });
        };
        if stored.checklist == checklist {
            return Ok(false);
        }
        let items_changed = stored.checklist.items != checklist.items;
        stored.checklist = checklist;
        owner.modified = now;
        if items_changed {
            for flight in &mut self.flights {
                flight.extras.reset_ticks(Some(id));
            }
        }
        Ok(items_changed)
    }

    /// `checklist.delete`: entfernt eine Checkliste samt ihren Haken.
    pub(crate) fn delete_checklist(
        &mut self,
        id: ChecklistId,
        now: UtcTime,
    ) -> Result<AircraftId, CoreError> {
        let (aircraft, list) = self.checklist_place(id)?;
        let owner = self
            .aircraft
            .get_mut(aircraft)
            .ok_or(CoreError::UnknownChecklist { id })?;
        owner.checklists.remove(list);
        owner.modified = now;
        let owner = owner.id;
        for flight in &mut self.flights {
            flight.extras.reset_ticks(Some(id));
        }
        Ok(owner)
    }

    /// `checklist.move`: stellt eine Checkliste an die Stelle `to` in der
    /// Reihenfolge ihres Flugzeugs, ab 0; hinter dem Ende heißt ans Ende.
    pub(crate) fn move_checklist(
        &mut self,
        id: ChecklistId,
        to: usize,
        now: UtcTime,
    ) -> Result<AircraftId, CoreError> {
        let (aircraft, list) = self.checklist_place(id)?;
        let owner = self
            .aircraft
            .get_mut(aircraft)
            .ok_or(CoreError::UnknownChecklist { id })?;
        let to = to.min(owner.checklists.len().saturating_sub(1));
        if to != list {
            let moved = owner.checklists.remove(list);
            owner.checklists.insert(to, moved);
            owner.modified = now;
        }
        Ok(owner.id)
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
        extras: &FlightExtras,
        route: Option<String>,
        now: Option<UtcTime>,
    ) {
        let current = self.current;
        if let Some(flight) = self.flights.iter_mut().find(|flight| flight.id == current)
            && (flight.setup != setup || flight.route != route || flight.extras != *extras)
        {
            flight.setup = setup;
            flight.extras = extras.clone();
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
            extras: FlightExtras::default(),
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
                if only.setup == FlightSetup::default()
                    && only.extras == FlightExtras::default()
                    && only.route.is_none()
                    && only.flown.is_none())
    }

    /// Sichert alles als Text, den [`FlightBook::restored`] wieder liest.
    pub(crate) fn snapshot(&self) -> Option<String> {
        let snapshot = Snapshot {
            format: SNAPSHOT_FORMAT,
            aircraft: self.aircraft.iter().map(SavedAircraft::from).collect(),
            next_aircraft: self.next_aircraft,
            next_checklist: self.next_checklist,
            flights: self.flights.iter().map(SavedFlight::from).collect(),
            next_flight: self.next_flight,
            current: self.current.0,
            last_aircraft: self.last_aircraft.map(|id| id.0),
            pilot: Some(SavedPilot {
                name: self.pilot.name.clone(),
                phone: self.pilot.phone.clone(),
            })
            .filter(|pilot| !pilot.name.is_empty() || !pilot.phone.is_empty()),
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
        if !(OLDEST_SNAPSHOT_FORMAT..=SNAPSHOT_FORMAT).contains(&saved.format) {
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
        let checklist_ids: Vec<u64> = aircraft
            .iter()
            .flat_map(|aircraft| aircraft.checklists.iter().map(|list| list.id.0))
            .collect();
        if !unique(aircraft.iter().map(|aircraft| aircraft.id.0).collect())
            || !unique(flights.iter().map(|flight| flight.id.0).collect())
            || !unique(checklist_ids.clone())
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
                flight.extras = flight.extras.for_other_aircraft();
            }
            // Haken gelten nur für Checklisten, die es gibt.
            flight
                .extras
                .checks
                .retain(|ticks| checklist_ids.contains(&ticks.checklist.0));
        }
        let highest = |ids: &mut dyn Iterator<Item = u64>| ids.max().unwrap_or(0);
        let mut book = Self {
            next_checklist: saved
                .next_checklist
                .max(highest(&mut checklist_ids.iter().copied()) + 1),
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
            pilot: saved
                .pilot
                .map(|pilot| PilotInfo {
                    name: pilot.name,
                    phone: pilot.phone,
                })
                .unwrap_or_default(),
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
    #[serde(default)]
    next_checklist: u64,
    flights: Vec<SavedFlight>,
    next_flight: u64,
    current: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_aircraft: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pilot: Option<SavedPilot>,
}

/// Der Pilot im gesicherten Stand.
#[derive(Debug, Serialize, Deserialize)]
struct SavedPilot {
    #[serde(default)]
    name: String,
    #[serde(default)]
    phone: String,
}

/// Die Angaben eines Flugzeugs für den Flugplan im gesicherten Stand.
#[derive(Debug, Serialize, Deserialize)]
struct SavedFplAircraft {
    type_designator: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    type_name: String,
    wake: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    equipment: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    surveillance: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    colour: String,
    /// Notfunk: UHF, VHF, ELT.
    #[serde(default)]
    radio: [bool; 3],
    /// Überlebensausrüstung: Polar, Wüste, See, Dschungel.
    #[serde(default)]
    survival: [bool; 4],
    /// Schwimmwesten: Licht, Fluoreszein, UHF, VHF.
    #[serde(default)]
    jackets: [bool; 4],
}

impl From<&FplAircraft> for SavedFplAircraft {
    fn from(data: &FplAircraft) -> Self {
        Self {
            type_designator: data.type_designator.clone(),
            type_name: data.type_name.clone(),
            wake: data.wake.code().to_owned(),
            equipment: data.equipment.clone(),
            surveillance: data.surveillance.clone(),
            colour: data.colour.clone(),
            radio: [
                data.emergency_radio.uhf,
                data.emergency_radio.vhf,
                data.emergency_radio.elt,
            ],
            survival: [
                data.survival.polar,
                data.survival.desert,
                data.survival.maritime,
                data.survival.jungle,
            ],
            jackets: [
                data.jackets.light,
                data.jackets.fluorescein,
                data.jackets.uhf,
                data.jackets.vhf,
            ],
        }
    }
}

impl SavedFplAircraft {
    fn stored(&self) -> Result<FplAircraft, CoreError> {
        let [uhf, vhf, elt] = self.radio;
        let [polar, desert, maritime, jungle] = self.survival;
        let [light, fluorescein, jacket_uhf, jacket_vhf] = self.jackets;
        FplAircraft {
            type_designator: self.type_designator.clone(),
            type_name: self.type_name.clone(),
            wake: WakeCategory::from_code(&self.wake)
                .ok_or_else(|| unreadable("Wirbelschleppenkategorie"))?,
            equipment: self.equipment.clone(),
            surveillance: self.surveillance.clone(),
            colour: self.colour.clone(),
            emergency_radio: EmergencyRadio { uhf, vhf, elt },
            survival: SurvivalEquipment {
                polar,
                desert,
                maritime,
                jungle,
            },
            jackets: LifeJackets {
                light,
                fluorescein,
                uhf: jacket_uhf,
                vhf: jacket_vhf,
            },
        }
        .checked()
        .map_err(|err| CoreError::Snapshot {
            detail: format!("Angaben zum Flugplan: {err}"),
        })
    }
}

/// Die Angaben eines Flugs zum Flugplan im gesicherten Stand.
#[derive(Debug, Default, Serialize, Deserialize)]
struct SavedFplDetails {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    persons: Option<u16>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    alternates: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    remarks: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    filed: Vec<SavedFiled>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SavedFiled {
    stage: usize,
    message: String,
    at_unix: f64,
    #[serde(default)]
    acknowledged: bool,
}

/// Prüft die Angaben des Piloten zum Flugplan und bringt sie in Form.
pub(crate) fn checked_fpl_details(
    persons: Option<u16>,
    alternates: &[String],
    remarks: &str,
) -> Result<(Option<u16>, Vec<String>, String), CoreError> {
    let invalid = |detail: String| CoreError::FlightPlanDetails { detail };
    if persons.is_some_and(|persons| !(1..=MAX_PERSONS).contains(&persons)) {
        return Err(invalid(format!("Personen an Bord: 1 bis {MAX_PERSONS}")));
    }
    let alternates: Vec<String> = alternates
        .iter()
        .map(|alternate| alternate.trim().to_uppercase())
        .filter(|alternate| !alternate.is_empty())
        .collect();
    if alternates.len() > MAX_ALTERNATES
        || alternates.iter().any(|alternate| {
            alternate.chars().count() != 4 || !alternate.chars().all(|c| c.is_ascii_uppercase())
        })
    {
        return Err(invalid(format!(
            "Ausweichplätze: höchstens {MAX_ALTERNATES}, jeder mit ICAO-Ortskennung aus vier \
             Buchstaben"
        )));
    }
    let remarks = remarks.split_whitespace().collect::<Vec<_>>().join(" ");
    if remarks.chars().count() > MAX_REMARK_CHARS {
        return Err(invalid(format!(
            "Bemerkungen: höchstens {MAX_REMARK_CHARS} Zeichen"
        )));
    }
    Ok((persons, alternates, remarks))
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    climb: Option<SavedPhase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    descent: Option<SavedPhase>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    taxi_fuel_l: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stall_mps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    load_sheet: Option<SavedLoadSheet>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    checklists: Vec<SavedChecklist>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flight_plan: Option<SavedFplAircraft>,
}

/// Steig- oder Sinkflug im gesicherten Stand.
#[derive(Debug, Serialize, Deserialize)]
struct SavedPhase {
    rate_mps: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tas_mps: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fuel_flow_lph: Option<f64>,
}

impl From<VerticalPerformance> for SavedPhase {
    fn from(phase: VerticalPerformance) -> Self {
        Self {
            rate_mps: phase.rate.as_mps(),
            tas_mps: phase.true_airspeed.map(Speed::as_mps),
            fuel_flow_lph: phase.fuel_flow.map(FuelFlow::as_liters_per_hour),
        }
    }
}

impl SavedPhase {
    fn stored(&self, what: &str) -> Result<VerticalPerformance, CoreError> {
        Ok(VerticalPerformance {
            rate: Speed::from_mps(self.rate_mps).map_err(|_| unreadable(what))?,
            true_airspeed: self
                .tas_mps
                .map(|mps| Speed::from_mps(mps).map_err(|_| unreadable(what)))
                .transpose()?,
            fuel_flow: self
                .fuel_flow_lph
                .map(|flow| FuelFlow::from_liters_per_hour(flow).map_err(|_| unreadable(what)))
                .transpose()?,
        })
    }
}

/// Das Beladeblatt im gesicherten Stand: Massen in Kilogramm, Hebelarme in
/// Metern, wie der Kern sie hält. Die Einheiten nennen nur, wie der Pilot
/// sie sieht.
#[derive(Debug, Serialize, Deserialize)]
struct SavedLoadSheet {
    mass_unit: String,
    arm_unit: String,
    empty_kg: f64,
    empty_arm_m: f64,
    max_takeoff_kg: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_landing_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_zero_fuel_kg: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    stations: Vec<SavedStation>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fuel_arm_m: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    fuel_density_kg_per_l: Option<f64>,
    /// Die Punkte der Hüllkurve, je Schwerpunktlage in Metern und Masse in
    /// Kilogramm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    envelope: Vec<[f64; 2]>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SavedStation {
    id: u32,
    name: String,
    arm_m: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    max_kg: Option<f64>,
}

impl From<&LoadSheet> for SavedLoadSheet {
    fn from(sheet: &LoadSheet) -> Self {
        Self {
            mass_unit: sheet.mass_unit.code().to_owned(),
            arm_unit: sheet.arm_unit.code().to_owned(),
            empty_kg: sheet.empty_mass.as_kg(),
            empty_arm_m: sheet.empty_arm.as_m(),
            max_takeoff_kg: sheet.max_takeoff_mass.as_kg(),
            max_landing_kg: sheet.max_landing_mass.map(Mass::as_kg),
            max_zero_fuel_kg: sheet.max_zero_fuel_mass.map(Mass::as_kg),
            stations: sheet
                .stations
                .iter()
                .map(|station| SavedStation {
                    id: station.id,
                    name: station.name.clone(),
                    arm_m: station.arm.as_m(),
                    max_kg: station.max_mass.map(Mass::as_kg),
                })
                .collect(),
            fuel_arm_m: sheet.fuel_arm.map(Distance::as_m),
            fuel_density_kg_per_l: sheet.fuel_density_kg_per_l,
            envelope: sheet
                .envelope
                .iter()
                .map(|point| [point.arm.as_m(), point.mass.as_kg()])
                .collect(),
        }
    }
}

impl SavedLoadSheet {
    fn stored(&self) -> Result<LoadSheet, CoreError> {
        let what = "Beladeblatt";
        let mass = |kg: f64| Mass::from_kg(kg).map_err(|_| unreadable(what));
        let arm = |m: f64| Distance::from_m(m).map_err(|_| unreadable(what));
        Ok(LoadSheet {
            mass_unit: MassUnit::from_code(&self.mass_unit).ok_or_else(|| unreadable(what))?,
            arm_unit: ArmUnit::from_code(&self.arm_unit).ok_or_else(|| unreadable(what))?,
            empty_mass: mass(self.empty_kg)?,
            empty_arm: arm(self.empty_arm_m)?,
            max_takeoff_mass: mass(self.max_takeoff_kg)?,
            max_landing_mass: self.max_landing_kg.map(mass).transpose()?,
            max_zero_fuel_mass: self.max_zero_fuel_kg.map(mass).transpose()?,
            stations: self
                .stations
                .iter()
                .map(|station| {
                    Ok(LoadStation {
                        id: station.id,
                        name: station.name.clone(),
                        arm: arm(station.arm_m)?,
                        max_mass: station.max_kg.map(mass).transpose()?,
                    })
                })
                .collect::<Result<Vec<_>, CoreError>>()?,
            fuel_arm: self.fuel_arm_m.map(arm).transpose()?,
            fuel_density_kg_per_l: self.fuel_density_kg_per_l,
            envelope: self
                .envelope
                .iter()
                .map(|[arm_m, kg]| {
                    Ok(EnvelopePoint {
                        arm: arm(*arm_m)?,
                        mass: mass(*kg)?,
                    })
                })
                .collect::<Result<Vec<_>, CoreError>>()?,
        })
    }
}

/// Eine Checkliste im gesicherten Stand.
#[derive(Debug, Serialize, Deserialize)]
struct SavedChecklist {
    id: u64,
    name: String,
    kind: String,
    items: Vec<SavedItem>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SavedItem {
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    response: Option<String>,
}

impl From<&StoredChecklist> for SavedChecklist {
    fn from(stored: &StoredChecklist) -> Self {
        Self {
            id: stored.id.0,
            name: stored.checklist.name.clone(),
            kind: stored.checklist.kind.code().to_owned(),
            items: stored
                .checklist
                .items
                .iter()
                .map(|item| SavedItem {
                    text: item.text.clone(),
                    response: item.response.clone(),
                })
                .collect(),
        }
    }
}

impl SavedChecklist {
    fn stored(&self) -> Result<StoredChecklist, CoreError> {
        let checklist = Checklist {
            name: self.name.clone(),
            kind: ChecklistKind::from_code(&self.kind)
                .ok_or_else(|| unreadable("Art der Checkliste"))?,
            items: self
                .items
                .iter()
                .map(|item| ChecklistItem {
                    text: item.text.clone(),
                    response: item.response.clone(),
                })
                .collect(),
        }
        .checked()
        .map_err(|err| CoreError::Snapshot {
            detail: format!("Checkliste „{}“: {err}", self.name),
        })?;
        Ok(StoredChecklist {
            id: ChecklistId(self.id),
            checklist,
        })
    }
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
            climb: profile.climb.map(SavedPhase::from),
            descent: profile.descent.map(SavedPhase::from),
            taxi_fuel_l: profile.taxi_fuel.map(FuelVolume::as_liters),
            stall_mps: profile.stall_speed.map(Speed::as_mps),
            load_sheet: profile.load_sheet.as_ref().map(SavedLoadSheet::from),
            checklists: aircraft
                .checklists
                .iter()
                .map(SavedChecklist::from)
                .collect(),
            flight_plan: aircraft.flight_plan.as_ref().map(SavedFplAircraft::from),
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
            climb: self
                .climb
                .as_ref()
                .map(|phase| phase.stored("Steigflug"))
                .transpose()?,
            descent: self
                .descent
                .as_ref()
                .map(|phase| phase.stored("Sinkflug"))
                .transpose()?,
            taxi_fuel: self
                .taxi_fuel_l
                .map(|liters| {
                    FuelVolume::from_liters(liters)
                        .map_err(|_| unreadable("Kraftstoff fürs Rollen"))
                })
                .transpose()?,
            stall_speed: self
                .stall_mps
                .map(|mps| Speed::from_mps(mps).map_err(|_| unreadable("Mindestgeschwindigkeit")))
                .transpose()?,
            load_sheet: self
                .load_sheet
                .as_ref()
                .map(SavedLoadSheet::stored)
                .transpose()?,
        }
        .checked()
        .map_err(|err| CoreError::Snapshot {
            detail: format!("{}: {err}", self.name),
        })?;
        Ok(StoredAircraft {
            id: AircraftId(self.id),
            profile,
            checklists: self
                .checklists
                .iter()
                .map(SavedChecklist::stored)
                .collect::<Result<Vec<_>, _>>()?,
            flight_plan: self
                .flight_plan
                .as_ref()
                .map(SavedFplAircraft::stored)
                .transpose()?,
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
    /// Die Beladung: je Station die Masse in Kilogramm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    loading: Vec<SavedLoad>,
    /// Die abgehakten Punkte je Checkliste.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    checks: Vec<SavedTicks>,
    /// Die Angaben zum Flugplan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    flight_plan: Option<SavedFplDetails>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SavedLoad {
    station: u32,
    kg: f64,
}

#[derive(Debug, Serialize, Deserialize)]
struct SavedTicks {
    checklist: u64,
    items: Vec<usize>,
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
            loading: flight
                .extras
                .loading
                .loads
                .iter()
                .map(|load| SavedLoad {
                    station: load.station,
                    kg: load.mass.as_kg(),
                })
                .collect(),
            checks: flight
                .extras
                .checks
                .iter()
                .map(|ticks| SavedTicks {
                    checklist: ticks.checklist.0,
                    items: ticks.items.clone(),
                })
                .collect(),
            flight_plan: Some(&flight.extras.flight_plan)
                .filter(|details| **details != FplDetails::default())
                .map(|details| SavedFplDetails {
                    persons: details.persons,
                    alternates: details.alternates.clone(),
                    remarks: details.remarks.clone(),
                    filed: details
                        .filed
                        .iter()
                        .map(|filed| SavedFiled {
                            stage: filed.stage,
                            message: filed.message.clone(),
                            at_unix: unix_seconds(filed.at),
                            acknowledged: filed.acknowledged,
                        })
                        .collect(),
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
        let mut extras = FlightExtras::default();
        for load in &self.loading {
            let mass = Mass::from_kg(load.kg).map_err(|_| unreadable("Beladung"))?;
            if mass.as_kg() < 0.0 {
                return Err(unreadable("Beladung"));
            }
            extras.loading.set(load.station, Some(mass));
        }
        for ticks in &self.checks {
            for item in &ticks.items {
                extras.set_tick(ChecklistId(ticks.checklist), *item, true);
            }
        }
        if let Some(saved) = &self.flight_plan {
            let (persons, alternates, remarks) =
                checked_fpl_details(saved.persons, &saved.alternates, &saved.remarks).map_err(
                    |err| CoreError::Snapshot {
                        detail: format!("Angaben zum Flugplan: {err}"),
                    },
                )?;
            extras.flight_plan = FplDetails {
                persons,
                alternates,
                remarks,
                filed: saved
                    .filed
                    .iter()
                    .filter_map(|filed| {
                        // Ohne lesbaren Zeitpunkt gilt nichts als aufgegeben.
                        Some(FiledPlan {
                            stage: filed.stage,
                            message: filed.message.clone(),
                            at: utc_from_unix(filed.at_unix.floor()).ok()?,
                            acknowledged: filed.acknowledged,
                        })
                    })
                    .collect(),
            };
        }
        Ok(StoredFlight {
            id: FlightId(self.id),
            extras,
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
