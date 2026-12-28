//! Die Commands des Kerns.
//!
//! Jede Nutzeraktion ist ein [`Command`] mit fester Kennung und Parametern.
//! Die Oberflächen (CLI, später SwiftUI und der MCP-Kanal) bauen nur
//! Commands und zeigen deren [`Outcome`]; sie rechnen nichts selbst.

use std::fmt;
use std::path::PathBuf;
use std::time::Duration;

use std::sync::Arc;

use ofd_alerts::AlertSettings;
use ofd_flight::{
    AircraftError, AircraftProfile, Checklist, ChecklistError, FplAircraft, FplAircraftError,
    FplGap, FuelError, FuelVolume, PositionError, PositionFix, RouteError, Wind,
};
use ofd_geo::LatLon;
use ofd_navdata::{Airport, NavdataError, PackageError, Source, UtcTime};
use ofd_units::{AltitudeAmsl, Distance, Mass, Qnh};

use crate::airfield::AirfieldSketch;
use crate::briefing::Briefing;
use crate::checklists::ChecklistBoard;
use crate::flightplan::{FilingMark, FlightPlanView, FplTarget, PilotInfo};
use crate::flights::{AircraftId, ChecklistId, FlightId, FlightList, Hangar, LegacyPlanning};
use crate::focus::{FocusTarget, MapFocus};
use crate::layers::{Layer, ThemeChoice};
use crate::loading::LoadingState;
use crate::logbook::{LogEdit, LogEntryId, LogbookView};
use crate::moving_map::{InspectMap, Inspection, Orientation};
use crate::notam_feed::{FeedPlan, FeedProgress};
use crate::notams::{FlightNotams, NotamStatus, NotamView};
use crate::pages::{DebriefPage, Page};
use crate::phase::{Phase, PhaseChange};
use crate::plan::{PlannedStop, RouteHit, RoutePlan, RouteStatus};
use crate::plan_page::{PlanPage, PlanStep, PlanView};
use crate::points::{NearbyAirport, PointKey, SearchHit};
use crate::profile::{Profile, ProfileRequest};
use crate::sheets::{Sheet, SheetHeight};
use crate::state::DataStatus;
use crate::time::Clock;
use crate::traffic::TrafficPicture;
use crate::updates::UpdatePlan;
use crate::weather::{AirportWeather, WeatherKind, WeatherLoad, WeatherPlan};
use crate::winds::{WindsLoad, WindsPlan};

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
    /// Wählt das Farbschema: Tag, Nacht oder nach dem Stand der Sonne
    /// (UX-006).
    SetTheme(ThemeChoice),
    /// „Was ist hier“ für einen Ort auf der Karte.
    InspectMap(InspectMap),
    /// Schließt die Auskunft und nimmt die Marke von der Karte.
    ClearInspection,
    /// Zeigt den Ort einer Zeile auf der Karte (PLN-009): liefert den
    /// Kartenausschnitt und hebt den Luftraum, den Wegpunkt, das Leg oder
    /// den Flugplatz hervor, bis eine andere Zeile gewählt oder die
    /// Hervorhebung zurückgenommen wird.
    FocusMap(FocusTarget),
    /// Nimmt die Hervorhebung von der Karte.
    ClearFocus,
    /// Legt ein Flugzeug an (ACFT-001). Unbrauchbare Werte werden mit Grund
    /// abgelehnt.
    CreateAircraft {
        /// Die Angaben des Piloten.
        profile: AircraftProfile,
        /// Jetzt; das Profil nennt, wann es zuletzt geändert wurde.
        clock: Clock,
    },
    /// Ändert die Angaben eines Flugzeugs. Benutzt der offene Flug es,
    /// stehen Navlog und Kraftstoff danach neu da.
    UpdateAircraft {
        /// Das Flugzeug.
        id: AircraftId,
        /// Die neuen Angaben.
        profile: AircraftProfile,
        /// Jetzt.
        clock: Clock,
    },
    /// Legt eine Kopie eines Flugzeugs an.
    DuplicateAircraft {
        /// Das Vorbild.
        id: AircraftId,
        /// Jetzt.
        clock: Clock,
    },
    /// Entfernt ein Flugzeug. Flüge, die es benutzt haben, haben danach
    /// keines und damit kein Navlog.
    DeleteAircraft {
        /// Das Flugzeug.
        id: AircraftId,
    },
    /// Nennt die angelegten Flugzeuge.
    ListAircraft,
    /// Wählt das Flugzeug des offenen Flugs (ACFT-003). Navlog und
    /// Kraftstoff rechnen sofort neu; `None` nimmt das Flugzeug zurück.
    SetFlightAircraft {
        /// Das Flugzeug.
        aircraft: Option<AircraftId>,
        /// Jetzt.
        clock: Clock,
    },
    /// Setzt die geplante Abflugzeit des offenen Flugs. Ihr Datum bestimmt
    /// die Missweisung im Navlog, und mit ihr rechnet der Kern Ankunft und
    /// Tageslicht. `None` nimmt sie zurück.
    SetDeparture {
        /// Die Abflugzeit in UTC.
        time: Option<UtcTime>,
        /// Jetzt.
        clock: Clock,
    },
    /// Sagt, wie viel Kraftstoff beim Start an Bord ist. Mehr, als der Tank
    /// des gewählten Flugzeugs fasst, wird abgelehnt. `None` nimmt die
    /// Angabe zurück; dann gilt für das Urteil der volle Tank.
    SetFuelOnBoard {
        /// Die Menge.
        fuel: Option<FuelVolume>,
        /// Jetzt.
        clock: Clock,
    },
    /// „Voll getankt“ (FUEL-004): Der ausfliegbare Tankinhalt des gewählten
    /// Flugzeugs wird zur Angabe des Piloten für den Kraftstoff an Bord.
    /// Ohne Flugzeug oder ohne Tankinhalt im Profil abgelehnt.
    FillTank {
        /// Jetzt.
        clock: Clock,
    },
    /// Setzt die Reserve des offenen Flugs. `None` nimmt sie zurück; dann
    /// gilt die Vorgabe des Flugzeugs.
    SetFlightReserve {
        /// Die Reservezeit.
        reserve: Option<Duration>,
        /// Jetzt.
        clock: Clock,
    },
    /// Setzt den Wind des offenen Flugs für die ganze Route; `None` heißt
    /// Windstille.
    SetWind {
        /// Der Wind.
        wind: Option<Wind>,
        /// Jetzt.
        clock: Clock,
    },
    /// Legt einen neuen, leeren Flug an und öffnet ihn. Er nimmt das zuletzt
    /// gewählte Flugzeug.
    NewFlight {
        /// Jetzt.
        clock: Clock,
    },
    /// Öffnet einen Flug aus der Liste: Seine Route wird gegen die geladenen
    /// Daten wiederhergestellt wie bei `route.restore`.
    OpenFlight {
        /// Der Flug.
        id: FlightId,
        /// Jetzt.
        clock: Clock,
    },
    /// „Noch einmal fliegen“: legt eine Kopie eines Flugs an und öffnet sie.
    /// Flugzeug, Route, Höhe und Reserve kommen mit; Abflugzeit, Kraftstoff
    /// an Bord und Wind gehören zum Tag und bleiben leer.
    DuplicateFlight {
        /// Das Vorbild.
        id: FlightId,
        /// Jetzt.
        clock: Clock,
    },
    /// „Rückflug“: wie [`Command::DuplicateFlight`], mit der Route in
    /// umgekehrter Richtung.
    ReturnFlight {
        /// Der Hinflug.
        id: FlightId,
        /// Jetzt.
        clock: Clock,
    },
    /// Löscht einen Flug. War es der offene, wird der zuletzt geänderte
    /// andere geöffnet oder, wenn es keinen gibt, ein neuer angelegt.
    DeleteFlight {
        /// Der Flug.
        id: FlightId,
        /// Jetzt.
        clock: Clock,
    },
    /// Nennt die Flüge, der zuletzt geänderte zuerst.
    ListFlights,
    /// Stellt Flugzeuge und Flüge nach einem Neustart der App wieder her.
    RestoreFlights {
        /// Der Text aus [`crate::Core::flights_snapshot`].
        snapshot: String,
        /// Jetzt.
        clock: Clock,
    },
    /// Übernimmt, was die App vor M7c fürs Navlog gesichert hat (ACFT-004):
    /// Aus Geschwindigkeit, Verbrauch und Reserve wird ein Flugzeug, aus
    /// Route, Wind und Flughöhe der erste Flug. Wirkt nur, solange noch kein
    /// Flugzeug und kein Flug angelegt ist.
    AdoptLegacyPlanning {
        /// Die alten Angaben.
        legacy: LegacyPlanning,
        /// Jetzt.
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
    /// Bestätigt die Warnung vor einem Luftraum oder, ohne Angabe, alle
    /// gezeigten Warnungen.
    AcknowledgeAlerts {
        /// Herkunft des Luftraums: Quelle und Kennung des Datensatzes.
        airspace: Option<(Source, String)>,
    },
    /// Das Vertikalprofil: Gelände, Lufträume und Flughöhe entlang der
    /// Route oder, im Flug, voraus.
    DescribeProfile(ProfileRequest),
    /// Wechselt den Bereich der App: Planen, Fliegen, Nach dem Flug. Aus
    /// dem Bereich Flug heraus braucht es `confirmed`, solange sich das
    /// Flugzeug bewegt. Der Wechsel nach „Nachbereitung“ beendet den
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
    /// Die Liste „Briefing“ (BRF-001): was der Kern am offenen Flug
    /// geprüft hat und was er nicht prüfen kann. Ein Gesamturteil gibt es
    /// nicht.
    DescribeBriefing {
        /// Jetzt, für das Alter der Daten.
        clock: Clock,
        /// Sekunden östlich von UTC, wenn Uhrzeiten als Ortszeit dastehen
        /// sollen; sonst stehen sie in UTC da.
        local_offset_s: Option<i32>,
    },
    /// Schaltet die Simulation eines ganzen Flugs ein: vom Stand über
    /// Rollen, Abheben, Reiseflug und Landung bis zum Abstellen, entlang der
    /// geplanten Route, ohne Route als Platzrunde in Schönhagen mit einem
    /// Touch-and-go. Ausgeschaltet wird sie mit [`Command::SetSimulation`].
    SimulateFlight {
        /// Zeitpunkt auf der monotonen Uhr der App.
        time: Duration,
    },
    /// Fragt, welches Wetter jetzt zu laden ist (WX-005). Die App lädt, was
    /// die Antwort nennt, und meldet das Ergebnis mit
    /// [`Command::IngestWeather`] oder [`Command::WeatherFailed`].
    PlanWeather {
        /// Jetzt.
        clock: Clock,
    },
    /// Liest, was die Quelle geantwortet hat.
    IngestWeather {
        /// Was geladen wurde.
        kind: WeatherKind,
        /// Der Text der Antwort.
        body: String,
        /// Jetzt; der Zeitpunkt des Abrufs.
        clock: Clock,
    },
    /// Ein Abruf des Wetters ist gescheitert. Der Abstand bis zum nächsten
    /// Versuch wächst.
    WeatherFailed {
        /// Was geladen werden sollte.
        kind: WeatherKind,
        /// Der HTTP-Status, wenn es eine Antwort gab.
        status: Option<u16>,
        /// Die Wartezeit, die die Quelle verlangt (`Retry-After`).
        retry_after: Option<Duration>,
        /// Jetzt.
        clock: Clock,
    },
    /// Stellt das Wetter nach einem Neustart der App wieder her.
    RestoreWeather {
        /// Der Text aus [`crate::Core::weather_snapshot`].
        snapshot: String,
        /// Jetzt.
        clock: Clock,
    },
    /// Das Wetter zu einem Flugplatz (WX-006): METAR und TAF im Wortlaut
    /// und gelesen, mit Quelle und Alter, dazu der Wind je Piste.
    DescribeWeather {
        /// Der Flugplatz.
        airport: WaypointRef,
        /// Jetzt.
        clock: Clock,
    },
    /// Fragt, ob jetzt Höhenwind zu laden ist (WX-004). Die App lädt, was
    /// die Antwort nennt, und meldet das Ergebnis mit
    /// [`Command::IngestWinds`] oder [`Command::WindsFailed`]. Geladen wird
    /// für den offenen Flug: Stützstellen entlang der Route für den
    /// Zeitraum des Flugs.
    PlanWinds {
        /// Jetzt.
        clock: Clock,
    },
    /// Liest die Antwort der Windvorhersage. Danach rechnet das Navlog des
    /// offenen Flugs mit dem Höhenwind je Leg, solange der Pilot keinen
    /// Wind von Hand angegeben hat.
    IngestWinds {
        /// Der Text der Antwort.
        body: String,
        /// Jetzt; der Zeitpunkt des Abrufs.
        clock: Clock,
    },
    /// Der Abruf der Windvorhersage ist gescheitert. Der Abstand bis zum
    /// nächsten Versuch wächst.
    WindsFailed {
        /// Der HTTP-Status, wenn es eine Antwort gab.
        status: Option<u16>,
        /// Die Wartezeit, die die Quelle verlangt (`Retry-After`).
        retry_after: Option<Duration>,
        /// Jetzt.
        clock: Clock,
    },
    /// Stellt die Windvorhersage nach einem Neustart der App wieder her.
    RestoreWinds {
        /// Der Text aus [`crate::Core::winds_snapshot`].
        snapshot: String,
        /// Jetzt.
        clock: Clock,
    },
    /// Liest das neueste geprüfte NOTAM-Paket der Paketablage (NTM-001).
    /// Die App ruft das beim Start und danach regelmäßig auf; liegt nichts
    /// Neues vor, ändert sich nichts.
    LoadNotams {
        /// Jetzt.
        clock: Clock,
    },
    /// Fragt, was vom NOTAM-Paket der Ablage jetzt zu laden ist (NTM-006).
    /// Die App lädt, was die Antwort nennt, in den Arbeitsordner und meldet
    /// sich mit [`Command::AdvanceNotamFeed`] oder
    /// [`Command::NotamFeedFailed`].
    PlanNotamFeed {
        /// Der Arbeitsordner; er gehört dem Holen allein.
        staging: PathBuf,
        /// Ob die App gerade wieder nach vorn gekommen ist. Dann wird
        /// sofort nachgesehen, nicht erst zur nächsten Frist.
        eager: bool,
        /// Jetzt.
        clock: Clock,
    },
    /// Liest, was die App in den Arbeitsordner gelegt hat. Ein neues Paket
    /// kommt nach voller Prüfung in die Paketablage und gilt sofort.
    AdvanceNotamFeed {
        /// Derselbe Arbeitsordner wie bei [`Command::PlanNotamFeed`].
        staging: PathBuf,
        /// Jetzt.
        clock: Clock,
    },
    /// Ein Abruf der Ablage ist gescheitert. Der Abstand bis zum nächsten
    /// Versuch wächst.
    NotamFeedFailed {
        /// Der HTTP-Status, wenn es eine Antwort gab.
        status: Option<u16>,
        /// Die Wartezeit, die die Ablage verlangt (`Retry-After`).
        retry_after: Option<Duration>,
        /// Jetzt.
        clock: Clock,
    },
    /// Fragt, ob nach neuen Daten zu sehen oder etwas zu laden ist
    /// (APP-008). Die App ruft das beim Start, beim Zurückkommen nach vorn
    /// und danach regelmäßig auf. Ein geladener Stand, der auf das Ende
    /// eines Flugs gewartet hat, gilt ab diesem Aufruf, wenn das Flugzeug
    /// steht und der Bereich nicht „Flug“ ist.
    PlanUpdates {
        /// Ob das Gerät gerade Netz hat. Ohne Netz verlangt der Kern
        /// nichts und zählt auch keinen Fehlversuch.
        online: bool,
        /// Ob die Verbindung nach Menge kostet (Mobilfunk, Hotspot).
        expensive: bool,
        /// Jetzt.
        clock: Clock,
    },
    /// Die Liste der Ablage, wie die App sie geholt hat. Die Antwort nennt,
    /// welche Pakete die App jetzt lädt.
    ReadUpdateCatalog {
        /// Die Antwort der Ablage.
        json: Vec<u8>,
        /// Ob die Verbindung nach Menge kostet.
        expensive: bool,
        /// Jetzt.
        clock: Clock,
    },
    /// Die App hat geladen und eingerichtet, was der Kern genannt hat.
    UpdatesLoaded {
        /// Jetzt.
        clock: Clock,
    },
    /// Das Holen der Liste oder das Laden eines Pakets ist gescheitert. Der
    /// Abstand bis zum nächsten Versuch wächst.
    UpdatesFailed {
        /// Der HTTP-Status, wenn es eine Antwort gab.
        status: Option<u16>,
        /// Die Wartezeit, die die Ablage verlangt (`Retry-After`).
        retry_after: Option<Duration>,
        /// Der Grund, wenn der Kern ein Paket abgelehnt hat.
        detail: Option<String>,
        /// Jetzt.
        clock: Clock,
    },
    /// „Laden“ an einem angebotenen Paket: Die App lädt es, das Angebot ist
    /// erledigt.
    AcceptUpdate {
        /// Name des Pakets.
        package: String,
    },
    /// „Später“ an einem angebotenen Paket: Es wird eine Woche nicht wieder
    /// angeboten.
    PostponeUpdate {
        /// Name des Pakets.
        package: String,
        /// Jetzt.
        clock: Clock,
    },
    /// Setzt „Nur im WLAN laden“.
    SetUpdatesWifiOnly {
        /// Ob Pakete nur im WLAN geladen werden.
        on: bool,
    },
    /// Stellt wieder her, was [`crate::Core::updates_snapshot`] gesichert
    /// hat.
    RestoreUpdates {
        /// Der gesicherte Stand.
        snapshot: String,
    },
    /// Die NOTAMs zum offenen Flug (NTM-003): Flugplätze der Route, Gebiete
    /// an der Route und gebietsweite, für das Zeitfenster des Flugs.
    DescribeFlightNotams {
        /// Jetzt.
        clock: Clock,
    },
    /// Die NOTAMs, die einen Flugplatz nennen.
    DescribeAirportNotams {
        /// ICAO-Kennung des Flugplatzes.
        icao: String,
        /// Jetzt.
        clock: Clock,
    },
    /// Schaltet eine Kachel unter „Ebenen“ (UX-004): was die Karte zeichnet
    /// und was über ihr steht. Jede Ebene hat ihre eigene Kennung
    /// ([`Layer::command_id`]); das Niederschlagsradar behält `weather.radar`
    /// (WX-011). An Warnungen und Rechnungen ändert keine Ebene etwas.
    SetLayer {
        /// Die Ebene.
        layer: Layer,
        /// Ein oder aus.
        on: bool,
    },
    /// Stellt die Wahl unter „Ebenen“ nach einem Neustart der App wieder her
    /// (UX-004).
    RestoreLayers {
        /// Der Text aus [`crate::Core::layers_snapshot`].
        snapshot: String,
    },
    /// Ein GDL90-Datagramm vom Verkehrsempfänger.
    IngestGdl90 {
        /// Die Bytes des Datagramms.
        datagram: Vec<u8>,
        /// Zeitpunkt des Empfangs auf der monotonen Uhr der App.
        time: Duration,
    },
    /// Ein Stück aus dem NMEA-Strom eines FLARM. Zeilen dürfen über mehrere
    /// Stücke gehen.
    IngestNmea {
        /// Die Bytes.
        bytes: Vec<u8>,
        /// Zeitpunkt des Empfangs auf der monotonen Uhr der App.
        time: Duration,
    },
    /// Das Verkehrsbild (TRF-004): der Empfänger und die Ziele mit
    /// Entfernung, Peilung und relativer Höhe.
    DescribeTraffic {
        /// Jetzt.
        clock: Clock,
    },
    /// Vergisst Empfänger und Ziele, etwa wenn der Pilot die Verbindung
    /// trennt.
    ClearTraffic,
    /// Sagt, was an einer Station des Beladeblatts liegt (WB-002). Die
    /// Beladung gehört zum offenen Flug; `None` nimmt die Angabe zurück.
    SetStationLoad {
        /// Kennung der Station im Beladeblatt des gewählten Flugzeugs.
        station: u32,
        /// Die Masse dort.
        mass: Option<Mass>,
        /// Jetzt.
        clock: Clock,
    },
    /// Hängt einem Flugzeug eine Checkliste an (CHK-001).
    CreateChecklist {
        /// Das Flugzeug.
        aircraft: AircraftId,
        /// Name, Art und Punkte.
        checklist: Checklist,
        /// Jetzt.
        clock: Clock,
    },
    /// Ersetzt Name, Art und Punkte einer Checkliste. Ändern sich die
    /// Punkte, sind ihre Haken zurückgenommen.
    UpdateChecklist {
        /// Die Checkliste.
        id: ChecklistId,
        /// Name, Art und Punkte.
        checklist: Checklist,
        /// Jetzt.
        clock: Clock,
    },
    /// Entfernt eine Checkliste.
    DeleteChecklist {
        /// Die Checkliste.
        id: ChecklistId,
        /// Jetzt.
        clock: Clock,
    },
    /// Stellt eine Checkliste an eine andere Stelle in der Reihenfolge
    /// ihres Flugzeugs.
    MoveChecklist {
        /// Die Checkliste.
        id: ChecklistId,
        /// Die neue Stelle, ab 0.
        to: usize,
        /// Jetzt.
        clock: Clock,
    },
    /// Hakt einen Punkt einer Checkliste im offenen Flug ab oder nimmt den
    /// Haken zurück (CHK-002).
    CheckItem {
        /// Die Checkliste; sie gehört zum Flugzeug des offenen Flugs.
        checklist: ChecklistId,
        /// Nummer des Punkts, ab 0.
        item: usize,
        /// Abgehakt oder nicht.
        checked: bool,
        /// Jetzt.
        clock: Clock,
    },
    /// Hakt den ersten offenen Punkt einer Checkliste ab: der große Knopf
    /// im Flug.
    CheckNextItem {
        /// Die Checkliste.
        checklist: ChecklistId,
        /// Jetzt.
        clock: Clock,
    },
    /// Nimmt die Haken einer Checkliste zurück, ohne Angabe die aller
    /// Checklisten des offenen Flugs.
    ResetChecklist {
        /// Die Checkliste.
        checklist: Option<ChecklistId>,
        /// Jetzt.
        clock: Clock,
    },
    /// Die Checklisten des offenen Flugs mit ihrem Stand.
    DescribeChecklists,
    /// Setzt, was der Flugplan über ein Flugzeug wissen will (FPL-001):
    /// Typ, Wirbelschleppenkategorie, Ausrüstung, Farbe, Notausrüstung.
    /// `None` nimmt die Angaben zurück.
    SetAircraftFlightPlan {
        /// Das Flugzeug.
        id: AircraftId,
        /// Die Angaben.
        data: Option<FplAircraft>,
        /// Jetzt.
        clock: Clock,
    },
    /// Setzt, was der Pilot zum Flugplan des offenen Flugs angibt
    /// (FPL-001): Personen an Bord, Ausweichplätze, Bemerkungen.
    SetFlightPlanDetails {
        /// Personen an Bord.
        persons: Option<u16>,
        /// Ausweichplätze mit ICAO-Ortskennung, höchstens zwei.
        alternates: Vec<String>,
        /// Bemerkungen.
        remarks: String,
        /// Jetzt.
        clock: Clock,
    },
    /// Setzt Name und Telefonnummer des verantwortlichen Piloten. Beides
    /// bleibt auf dem Gerät und steht nur im Flugplan und im Logbuch.
    SetPilot(PilotInfo),
    /// Hält fest, ob der Flugplan einer Etappe aufgegeben ist (FPL-001).
    /// Die App gibt ihn nicht auf; der Pilot sagt ihr, dass er es getan
    /// hat. Festgehalten wird die Meldung, wie sie in dem Augenblick ist.
    MarkFlightPlan {
        /// Nummer der Etappe, ab 0.
        stage: usize,
        /// Was gilt.
        mark: FilingMark,
        /// Jetzt.
        clock: Clock,
    },
    /// Der Flugplan zum offenen Flug: je Etappe die Felder, die Lücken und
    /// die Meldung.
    DescribeFlightPlan,
    /// Führt von einer Lücke im Flugplan einer Etappe dorthin, wo der Pilot
    /// die Angabe einträgt (FPL-002). Steht die Eingabe auf der Seite
    /// „Flugplan“, ändert sich nichts; die Antwort nennt sie. Steht sie in
    /// der Planung, schließt sich die Seite, die Planung zeigt den Schritt,
    /// und sie bietet den Weg zurück zum Flugplan an. Steht sie beim
    /// Flugzeug, legen sich dessen Angaben über die Seite; „Zurück“ führt
    /// wieder zum Flugplan.
    ResolveFlightPlanGap {
        /// Nummer der Etappe, ab 0.
        stage: usize,
        /// Die Lücke.
        gap: FplGap,
    },
    /// Das Logbuch (LOG-001).
    ListLogbook,
    /// Ändert an einem Eintrag des Logbuchs, was der Pilot ändern kann.
    UpdateLogEntry {
        /// Der Eintrag.
        id: LogEntryId,
        /// Die neuen Angaben.
        edit: LogEdit,
    },
    /// Löscht einen Eintrag des Logbuchs.
    DeleteLogEntry {
        /// Der Eintrag.
        id: LogEntryId,
    },
    /// Stellt das gesicherte Logbuch wieder her.
    RestoreLogbook {
        /// Der Text aus [`crate::Core::logbook_snapshot`].
        snapshot: String,
    },
    /// Das Logbuch als Tabelle zum Herausgeben.
    ExportLogbook,
    /// Wechselt in der Planung zwischen der Seite und der Karte (UX-010).
    /// Der Schritt bleibt, wie er ist: „Plan“ führt von der Karte in ihn
    /// zurück.
    SetPlanView(PlanView),
    /// Öffnet einen Schritt der Planung (UX-010) und zeigt die Seite.
    SetPlanStep(PlanStep),
    /// Klappt das Höhenprofil der Seite Planung aus oder ein (UX-010). Die
    /// Wahl gilt für jeden Flug und wird mit den Ebenen gesichert.
    SetPlanProfile {
        /// Ausgeklappt oder schmal.
        open: bool,
    },
    /// Die Seite Planung (UX-010, UX-011): der Flug als Überschrift, das
    /// Ergebnis in einem Feld und die vier Schritte mit ihrem Stand.
    DescribePlanPage {
        /// Jetzt, für das Alter der Daten.
        clock: Clock,
        /// Sekunden östlich von UTC, wenn Uhrzeiten als Ortszeit dastehen
        /// sollen; sonst stehen sie in UTC da.
        local_offset_s: Option<i32>,
    },
    /// Öffnet eine Seite über dem Bereich (UX-021): Flüge, Flugzeuge,
    /// Logbuch, Einstellungen, NOTAM und Flugplan stehen für sich und
    /// ersetzen, was offen ist; die Angaben eines Flugzeugs, sein
    /// Beladeblatt, eine Checkliste und ein Eintrag des Logbuchs legen sich
    /// über die sichtbare Seite.
    OpenPage(Page),
    /// „Zurück“ (UX-021): schließt die sichtbare Seite. Ohne offene Seite
    /// ändert sich nichts.
    PageBack,
    /// Schließt alle Seiten (UX-021): Der Bereich ist zu sehen.
    ClosePages,
    /// Öffnet ein Blatt über der Karte (UX-030): Die nächsten Flugplätze,
    /// das Navlog und die Checklisten ersetzen, was offen ist; ein
    /// Flugplatz und eine einzelne Checkliste legen sich über das sichtbare
    /// Blatt. „Was ist hier“ öffnet [`Command::InspectMap`]. Eine offene
    /// Seite geht zu.
    OpenSheet(Sheet),
    /// „Zurück“ im Kopf eines Blatts (UX-030): schließt das sichtbare
    /// Blatt, das darunter steht wieder da. Ohne offenes Blatt ändert sich
    /// nichts.
    SheetBack,
    /// „Schließen“ (UX-030): schließt alle Blätter.
    CloseSheets,
    /// Stellt die Höhe des sichtbaren Blatts (UX-030). Sie gilt für seine
    /// Art, bis der Pilot sie wieder ändert.
    SetSheetHeight(SheetHeight),
    /// „Rückgängig“ (UX-031): nimmt die letzte Änderung der Route im Flug
    /// zurück. Route, nächster Wegpunkt und eine wartende geplante Route
    /// stehen danach wie vor der Änderung da.
    UndoRouteChange,
    /// Wechselt in der Nachbereitung zwischen der Seite und der Karte
    /// (UX-021); „Übersicht“ führt von der Karte zurück.
    SetDebriefView(PlanView),
    /// Die Seite Nachbereitung (UX-021): die Zahlen des letzten Flugs in
    /// einem Feld, die Uhrzeiten, der Eintrag im Logbuch und was daran
    /// offen ist.
    DescribeDebrief {
        /// Sekunden östlich von UTC, wenn Uhrzeiten als Ortszeit dastehen
        /// sollen; sonst stehen sie in UTC da.
        local_offset_s: Option<i32>,
    },
    /// „Simulieren“ im Briefing (UX-040): schaltet die Simulation des
    /// ganzen Flugs ein, wie [`Command::SimulateFlight`], und wechselt in
    /// den Bereich Flug. Rollt das Flugzeug nach seiner echten Position
    /// ([`CoreError::SimulationWhileMoving`]) oder ist ein echter Flug in
    /// der Luft ([`CoreError::SimulationDuringFlight`]), gibt es keine
    /// Simulation: Eine echte Position darf nie hinter einer simulierten
    /// verschwinden. Läuft die
    /// Simulation schon, bleibt sie.
    StartSimulation {
        /// Jetzt.
        clock: Clock,
    },
    /// „Anhalten“: Das simulierte Flugzeug bleibt stehen, wo es ist, auch
    /// in der Luft. Die Simulation liefert weiter Fixe mit diesem Ort,
    /// damit die Anzeige stehen bleibt.
    PauseSimulation {
        /// Zeitpunkt auf der monotonen Uhr der App.
        time: Duration,
    },
    /// „Fortsetzen“: Die Simulation läuft dort weiter, wo sie angehalten
    /// wurde.
    ResumeSimulation {
        /// Zeitpunkt auf der monotonen Uhr der App.
        time: Duration,
    },
    /// „Beenden“: schaltet die Simulation aus und führt in die Planung auf
    /// das Briefing. Der simulierte Flug endet damit; ist er abgehoben,
    /// steht er als simuliert im Logbuch.
    EndSimulation {
        /// Jetzt.
        clock: Clock,
    },
    /// Die Skizze eines Flugplatzes aus seinen Pistendaten (UX-041): die
    /// Pisten mit Richtung und Länge, der Wind mit Quelle und Alter und die
    /// Piste, die gegen den Wind liegt. Keine Anflugkarte.
    DescribeAirfield {
        /// Der Flugplatz.
        airport: WaypointRef,
        /// Jetzt.
        clock: Clock,
    },
    /// Stellt an oder ab, ob sich das Blatt zum Zielplatz kurz vor dem Ziel
    /// von selbst öffnet (UX-041). Die Regel steht in [`crate::arrival`].
    SetArrivalSheet {
        /// Ob es sich von selbst öffnet.
        automatic: bool,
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
    /// Fügt einen Wegpunkt voraus ein, ohne dass der Pilot die Stelle
    /// nennt (UX-031): in das Leg ab dem nächsten Wegpunkt, in dem der Umweg
    /// am kleinsten ist. Im Leg zum nächsten Wegpunkt zählt der Weg von der
    /// eigenen Position, wenn sie gilt.
    InsertAhead {
        /// Der neue Wegpunkt.
        waypoint: WaypointRef,
        /// Jetzt, für die eigene Position.
        clock: Clock,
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
    /// Macht den Wegpunkt `index` zu einer Zwischenlandung oder nimmt sie
    /// zurück (FLT-006). Gelandet wird nur an einem Flugplatz zwischen
    /// Start und Ziel. Die Route hat danach eine Etappe mehr oder weniger,
    /// jede mit eigenem Navlog und Kraftstoff.
    SetStop {
        /// Stelle in der Route, ab 0.
        index: usize,
        /// Die Zwischenlandung; `None` nimmt sie zurück.
        stop: Option<PlannedStop>,
    },
}

impl RouteEdit {
    /// Feste Kennung des Schritts.
    #[must_use]
    pub fn id(&self) -> &'static str {
        match self {
            Self::Append(_) => "route.append",
            Self::Insert { .. } => "route.insert",
            Self::InsertAhead { .. } => "route.insert-ahead",
            Self::Replace { .. } => "route.replace",
            Self::Remove { .. } => "route.remove",
            Self::Move { .. } => "route.move",
            Self::Reverse => "route.reverse",
            Self::Clear => "route.clear",
            Self::DirectTo { .. } => "route.direct-to",
            Self::Resume => "route.resume",
            Self::SetTarget { .. } => "route.target",
            Self::Restore { .. } => "route.restore",
            Self::SetStop { .. } => "route.stop",
        }
    }
}

impl Command {
    /// Kennungen aller Commands, in der Reihenfolge der Varianten; die
    /// Schritte von [`Command::EditRoute`] und die Ebenen von
    /// [`Command::SetLayer`] stehen an deren Stelle.
    pub const IDS: [&'static str; 137] = [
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
        "map.focus",
        "map.focus.clear",
        "aircraft.create",
        "aircraft.update",
        "aircraft.duplicate",
        "aircraft.delete",
        "aircraft.list",
        "flight.aircraft",
        "flight.departure",
        "flight.fuel",
        "flight.fuel-full",
        "flight.reserve",
        "flight.wind",
        "flight.new",
        "flight.open",
        "flight.duplicate",
        "flight.return",
        "flight.delete",
        "flight.list",
        "flights.restore",
        "flights.adopt-legacy",
        "route.append",
        "route.insert",
        "route.insert-ahead",
        "route.replace",
        "route.remove",
        "route.move",
        "route.reverse",
        "route.clear",
        "route.direct-to",
        "route.resume",
        "route.target",
        "route.restore",
        "route.stop",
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
        "flight.briefing",
        "position.simulate.flight",
        "weather.plan",
        "weather.ingest",
        "weather.failed",
        "weather.restore",
        "weather.describe",
        "winds.plan",
        "winds.ingest",
        "winds.failed",
        "winds.restore",
        "notam.load",
        "notam.feed.plan",
        "notam.feed.advance",
        "notam.feed.failed",
        "updates.plan",
        "updates.catalog",
        "updates.loaded",
        "updates.failed",
        "updates.accept",
        "updates.later",
        "updates.wifi-only",
        "updates.restore",
        "notam.flight",
        "notam.airport",
        "weather.radar",
        "layer.metar",
        "layer.traffic",
        "layer.notam",
        "layer.airspaces",
        "layer.terrain",
        "layer.flight-data",
        "layer.waypoint",
        "layer.profile",
        "layers.restore",
        "traffic.gdl90",
        "traffic.nmea",
        "traffic.describe",
        "traffic.clear",
        "flight.loading",
        "checklist.create",
        "checklist.update",
        "checklist.delete",
        "checklist.move",
        "checklist.check",
        "checklist.check-next",
        "checklist.reset",
        "checklist.describe",
        "aircraft.flight-plan",
        "flightplan.details",
        "pilot.set",
        "flightplan.filed",
        "flightplan.describe",
        "flightplan.resolve",
        "logbook.list",
        "logbook.update",
        "logbook.delete",
        "logbook.restore",
        "logbook.export",
        "plan.view",
        "plan.step",
        "plan.profile",
        "plan.page",
        "page.open",
        "page.back",
        "page.close",
        "sheet.open",
        "sheet.back",
        "sheet.close",
        "sheet.height",
        "route.undo",
        "debrief.view",
        "debrief.page",
        "simulation.start",
        "simulation.pause",
        "simulation.resume",
        "simulation.end",
        "airport.sketch",
        "arrival.automatic",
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
            Self::FocusMap(_) => "map.focus",
            Self::ClearFocus => "map.focus.clear",
            Self::CreateAircraft { .. } => "aircraft.create",
            Self::UpdateAircraft { .. } => "aircraft.update",
            Self::DuplicateAircraft { .. } => "aircraft.duplicate",
            Self::DeleteAircraft { .. } => "aircraft.delete",
            Self::ListAircraft => "aircraft.list",
            Self::SetFlightAircraft { .. } => "flight.aircraft",
            Self::SetDeparture { .. } => "flight.departure",
            Self::SetFuelOnBoard { .. } => "flight.fuel",
            Self::FillTank { .. } => "flight.fuel-full",
            Self::SetFlightReserve { .. } => "flight.reserve",
            Self::SetWind { .. } => "flight.wind",
            Self::NewFlight { .. } => "flight.new",
            Self::OpenFlight { .. } => "flight.open",
            Self::DuplicateFlight { .. } => "flight.duplicate",
            Self::ReturnFlight { .. } => "flight.return",
            Self::DeleteFlight { .. } => "flight.delete",
            Self::ListFlights => "flight.list",
            Self::RestoreFlights { .. } => "flights.restore",
            Self::AdoptLegacyPlanning { .. } => "flights.adopt-legacy",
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
            Self::DescribeBriefing { .. } => "flight.briefing",
            Self::SimulateFlight { .. } => "position.simulate.flight",
            Self::PlanWeather { .. } => "weather.plan",
            Self::IngestWeather { .. } => "weather.ingest",
            Self::WeatherFailed { .. } => "weather.failed",
            Self::RestoreWeather { .. } => "weather.restore",
            Self::DescribeWeather { .. } => "weather.describe",
            Self::PlanWinds { .. } => "winds.plan",
            Self::IngestWinds { .. } => "winds.ingest",
            Self::WindsFailed { .. } => "winds.failed",
            Self::RestoreWinds { .. } => "winds.restore",
            Self::LoadNotams { .. } => "notam.load",
            Self::PlanNotamFeed { .. } => "notam.feed.plan",
            Self::AdvanceNotamFeed { .. } => "notam.feed.advance",
            Self::NotamFeedFailed { .. } => "notam.feed.failed",
            Self::PlanUpdates { .. } => "updates.plan",
            Self::ReadUpdateCatalog { .. } => "updates.catalog",
            Self::UpdatesLoaded { .. } => "updates.loaded",
            Self::UpdatesFailed { .. } => "updates.failed",
            Self::AcceptUpdate { .. } => "updates.accept",
            Self::PostponeUpdate { .. } => "updates.later",
            Self::SetUpdatesWifiOnly { .. } => "updates.wifi-only",
            Self::RestoreUpdates { .. } => "updates.restore",
            Self::DescribeFlightNotams { .. } => "notam.flight",
            Self::DescribeAirportNotams { .. } => "notam.airport",
            Self::SetLayer { layer, .. } => layer.command_id(),
            Self::RestoreLayers { .. } => "layers.restore",
            Self::IngestGdl90 { .. } => "traffic.gdl90",
            Self::IngestNmea { .. } => "traffic.nmea",
            Self::DescribeTraffic { .. } => "traffic.describe",
            Self::ClearTraffic => "traffic.clear",
            Self::SetStationLoad { .. } => "flight.loading",
            Self::CreateChecklist { .. } => "checklist.create",
            Self::UpdateChecklist { .. } => "checklist.update",
            Self::DeleteChecklist { .. } => "checklist.delete",
            Self::MoveChecklist { .. } => "checklist.move",
            Self::CheckItem { .. } => "checklist.check",
            Self::CheckNextItem { .. } => "checklist.check-next",
            Self::ResetChecklist { .. } => "checklist.reset",
            Self::DescribeChecklists => "checklist.describe",
            Self::SetAircraftFlightPlan { .. } => "aircraft.flight-plan",
            Self::SetFlightPlanDetails { .. } => "flightplan.details",
            Self::SetPilot(_) => "pilot.set",
            Self::MarkFlightPlan { .. } => "flightplan.filed",
            Self::DescribeFlightPlan => "flightplan.describe",
            Self::ResolveFlightPlanGap { .. } => "flightplan.resolve",
            Self::ListLogbook => "logbook.list",
            Self::UpdateLogEntry { .. } => "logbook.update",
            Self::DeleteLogEntry { .. } => "logbook.delete",
            Self::RestoreLogbook { .. } => "logbook.restore",
            Self::ExportLogbook => "logbook.export",
            Self::SetPlanView(_) => "plan.view",
            Self::SetPlanStep(_) => "plan.step",
            Self::SetPlanProfile { .. } => "plan.profile",
            Self::DescribePlanPage { .. } => "plan.page",
            Self::OpenPage(_) => "page.open",
            Self::PageBack => "page.back",
            Self::ClosePages => "page.close",
            Self::OpenSheet(_) => "sheet.open",
            Self::SheetBack => "sheet.back",
            Self::CloseSheets => "sheet.close",
            Self::SetSheetHeight(_) => "sheet.height",
            Self::UndoRouteChange => "route.undo",
            Self::SetDebriefView(_) => "debrief.view",
            Self::DescribeDebrief { .. } => "debrief.page",
            Self::StartSimulation { .. } => "simulation.start",
            Self::PauseSimulation { .. } => "simulation.pause",
            Self::ResumeSimulation { .. } => "simulation.resume",
            Self::EndSimulation { .. } => "simulation.end",
            Self::DescribeAirfield { .. } => "airport.sketch",
            Self::SetArrivalSheet { .. } => "arrival.automatic",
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
    /// [`Command::DescribeRoute`] und jedem Command, der den offenen Flug
    /// ändert oder wechselt.
    Route(Box<RouteStatus>),
    /// Die Flugzeuge nach einem Command, der sie nennt oder ändert.
    Hangar(Hangar),
    /// Antwort auf [`Command::ListFlights`].
    Flights(FlightList),
    /// Antwort auf [`Command::DescribeBriefing`].
    Briefing(Briefing),
    /// Antwort auf [`Command::FocusMap`].
    Focus(Box<MapFocus>),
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
    /// dadurch bestätigt wurden.
    Acknowledged(usize),
    /// Antwort auf [`Command::DescribeProfile`].
    Profile(Box<Profile>),
    /// Antwort auf [`Command::SetPhase`] und [`Command::RestoreSession`].
    Phase(PhaseChange),
    /// Antwort auf [`Command::PlanWeather`].
    WeatherPlan(WeatherPlan),
    /// Antwort auf [`Command::IngestWeather`].
    WeatherLoaded(WeatherLoad),
    /// Antwort auf [`Command::DescribeWeather`].
    Weather(Box<AirportWeather>),
    /// Antwort auf [`Command::PlanWinds`].
    WindsPlan(WindsPlan),
    /// Antwort auf [`Command::IngestWinds`].
    WindsLoaded(WindsLoad),
    /// Antwort auf [`Command::LoadNotams`]: der Stand danach.
    NotamsLoaded(NotamStatus),
    /// Antwort auf [`Command::PlanNotamFeed`].
    NotamFeedPlan(FeedPlan),
    /// Antwort auf [`Command::AdvanceNotamFeed`].
    NotamFeedProgress(FeedProgress),
    /// Antwort auf [`Command::PlanUpdates`] und
    /// [`Command::ReadUpdateCatalog`].
    UpdatePlan(UpdatePlan),
    /// Antwort auf [`Command::DescribeFlightNotams`].
    FlightNotams(Box<FlightNotams>),
    /// Antwort auf [`Command::DescribeAirportNotams`].
    Notams(Vec<NotamView>),
    /// Antwort auf [`Command::DescribeTraffic`]; `None`, solange nie etwas
    /// von einem Empfänger kam.
    Traffic(Option<Box<TrafficPicture>>),
    /// Masse und Schwerpunkt nach [`Command::SetStationLoad`].
    Loading(Box<LoadingState>),
    /// Die Checklisten des offenen Flugs nach jedem Command, der sie nennt
    /// oder einen Haken ändert.
    Checklists(ChecklistBoard),
    /// Der Flugplan zum offenen Flug nach jedem Command, der ihn nennt
    /// oder ändert.
    FlightPlan(Box<FlightPlanView>),
    /// Antwort auf [`Command::ResolveFlightPlanGap`]: wo die Angabe
    /// eingetragen wird.
    FlightPlanTarget(FplTarget),
    /// Das Logbuch nach jedem Command, der es nennt oder ändert.
    Logbook(LogbookView),
    /// Antwort auf [`Command::ExportLogbook`]: die Tabelle als Text.
    Export(String),
    /// Antwort auf [`Command::DescribePlanPage`].
    PlanPage(Box<PlanPage>),
    /// Antwort auf [`Command::DescribeDebrief`].
    DebriefPage(Box<DebriefPage>),
    /// Antwort auf [`Command::DescribeAirfield`].
    Airfield(Box<AirfieldSketch>),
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
    /// Das Flugzeug rollt nach seiner echten Position: Die Simulation
    /// startet nur im Stand (UX-040).
    SimulationWhileMoving,
    /// Ein echter Flug ist in der Luft und nicht beendet, auch wenn gerade
    /// keine Position da ist: Solange gibt es keine Simulation (UX-040).
    SimulationDuringFlight,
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
    /// Start und Ziel können keine Zwischenlandung sein.
    StopAtEnd,
    /// Die Angaben zur Zwischenlandung sind unbrauchbar.
    InvalidStop,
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
    /// Die Angaben zu einem Flugzeug sind unbrauchbar.
    Aircraft(AircraftError),
    /// Ein Flugzeug mit dieser Kennung gibt es nicht.
    UnknownAircraft {
        /// Die Kennung.
        id: AircraftId,
    },
    /// Einen Flug mit dieser Kennung gibt es nicht.
    UnknownFlight {
        /// Die Kennung.
        id: FlightId,
    },
    /// Die Kraftstoffangabe passt nicht zum Flugzeug.
    Fuel(FuelError),
    /// Die Reserve ist länger, als ein Flugzeugprofil sie zulässt.
    InvalidReserve,
    /// Die angetippte Zeile gibt es nicht mehr, oder ihr Ort lässt sich
    /// nicht bestimmen.
    NothingToFocus,
    /// Die Antwort der Wetterquelle ließ sich nicht verwenden.
    Weather {
        /// Was nicht stimmt.
        detail: String,
    },
    /// Das Paket ist in Ordnung, enthält aber keine NOTAMs.
    NotNotams,
    /// Die Ablage der NOTAM-Pakete hat etwas geantwortet, das kein Stand
    /// ist.
    FeedAnswer,
    /// Der Kern läuft ohne Paketablage; ein geholtes Paket hätte keinen
    /// Platz.
    NoLibrary,
    /// Die NOTAM-Datei eines geprüften Pakets ließ sich nicht lesen.
    Notam(ofd_notam::NotamError),
    /// Eine Checkliste ist unbrauchbar.
    Checklist(ChecklistError),
    /// Eine Checkliste mit dieser Kennung gibt es nicht, oder sie gehört
    /// nicht zum Flugzeug des offenen Flugs.
    UnknownChecklist {
        /// Die Kennung.
        id: ChecklistId,
    },
    /// Das Flugzeug hat schon so viele Checklisten, wie es haben darf.
    TooManyChecklists,
    /// Angaben zum Flugzeug passen nicht in einen Flugplan.
    FlightPlanAircraft(FplAircraftError),
    /// Angaben zum Flugplan sind unbrauchbar: zu viele Personen, zu viele
    /// oder unlesbare Ausweichplätze, zu lange Bemerkungen.
    FlightPlanDetails {
        /// Was nicht passt.
        detail: String,
    },
    /// Der Flug hat keine Etappe mit dieser Nummer.
    UnknownStage {
        /// Die Nummer, ab 0.
        stage: usize,
    },
    /// Der Flugplan der Etappe ist nicht vollständig und kann deshalb nicht
    /// als aufgegeben festgehalten werden.
    FlightPlanIncomplete,
    /// Diese Angabe fehlt dem Flugplan der Etappe nicht (mehr).
    FlightPlanGapClosed,
    /// „Voll getankt“ geht nicht: Es ist kein Flugzeug gewählt, oder es
    /// nennt keinen ausfliegbaren Tankinhalt.
    TankUnknown,
    /// Einen Eintrag mit dieser Kennung gibt es im Logbuch nicht.
    UnknownLogEntry {
        /// Die Kennung.
        id: LogEntryId,
    },
    /// Ein Text im Logbuch ist zu lang.
    LogTextTooLong,
    /// Die Seite lässt sich von hier aus nicht öffnen: Das Beladeblatt
    /// gehört zu den Angaben eines Flugzeugs und öffnet sich nur von dort.
    PageUnavailable {
        /// Die Überschrift der Seite.
        title: &'static str,
    },
    /// Das Blatt gibt es in diesem Bereich nicht: Das Navlog als Blatt
    /// gehört zum Flug, die nächsten Flugplätze gibt es mit Direct-To.
    SheetUnavailable {
        /// Die Überschrift des Blatts.
        title: &'static str,
    },
    /// Es ist kein Blatt offen, dessen Höhe sich stellen ließe.
    NoSheet,
    /// Es gibt keine Änderung der Route im Flug, die sich zurücknehmen
    /// ließe.
    NothingToUndo,
    /// Der Wegpunkt lässt sich im Flug nicht entfernen: Er liegt schon
    /// hinter dem Flugzeug, oder die Route hätte danach kein Leg mehr.
    WaypointFixedInFlight {
        /// Bezeichnung des Wegpunkts.
        name: String,
    },
    /// Voraus lässt sich nichts einfügen: Es gibt keine Route mit einem
    /// Leg.
    NoRouteAhead,
    /// Die Checkliste hat keinen Punkt mit dieser Nummer.
    ChecklistItem {
        /// Die Nummer, ab 0.
        item: usize,
        /// Zahl der Punkte.
        count: usize,
    },
    /// Für die Beladung fehlt das Beladeblatt: Es ist kein Flugzeug
    /// gewählt, oder das Flugzeug hat keines.
    NoLoadSheet,
    /// Das Beladeblatt hat keine Station mit dieser Kennung.
    UnknownStation {
        /// Die Kennung.
        station: u32,
    },
    /// Eine Masse der Beladung ist negativ oder unsinnig groß.
    InvalidLoad,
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
            Self::SimulationWhileMoving => write!(
                f,
                "Simulation nicht möglich: Das Flugzeug rollt. Sie startet nur im Stand"
            ),
            Self::SimulationDuringFlight => write!(
                f,
                "Simulation nicht möglich: Ein Flug läuft noch. Zuerst den Flug beenden"
            ),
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
            Self::StopAtEnd => write!(
                f,
                "eine Zwischenlandung liegt zwischen Start und Ziel; der erste und der \
                 letzte Wegpunkt sind es ohnehin"
            ),
            Self::InvalidStop => write!(
                f,
                "die Zeit am Boden bei einer Zwischenlandung darf höchstens 24 Stunden betragen"
            ),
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
            Self::Aircraft(err) => write!(f, "{err}"),
            Self::UnknownAircraft { id } => {
                write!(f, "ein Flugzeug mit der Kennung {} gibt es nicht", id.0)
            }
            Self::UnknownFlight { id } => {
                write!(f, "einen Flug mit der Kennung {} gibt es nicht", id.0)
            }
            Self::Fuel(err) => write!(f, "{err}"),
            Self::NothingToFocus => write!(f, "zu dieser Zeile gibt es keinen Ort auf der Karte"),
            Self::InvalidReserve => write!(
                f,
                "die Reserve darf höchstens {} Stunden betragen",
                ofd_flight::MAX_RESERVE.as_secs() / 3600
            ),
            Self::Weather { detail } => write!(f, "Wetter nicht geladen: {detail}"),
            Self::NotNotams => f.write_str("das Paket enthält keine NOTAMs"),
            Self::FeedAnswer => f.write_str("die Antwort der NOTAM-Ablage ist unbrauchbar"),
            Self::NoLibrary => f.write_str("keine Paketablage; ein Paket hätte keinen Platz"),
            Self::Notam(err) => write!(f, "{err}"),
            Self::Checklist(err) => write!(f, "{err}"),
            Self::UnknownChecklist { id } => write!(
                f,
                "eine Checkliste mit der Kennung {} gibt es bei diesem Flugzeug nicht",
                id.0
            ),
            Self::FlightPlanAircraft(err) => write!(f, "{err}"),
            Self::FlightPlanDetails { detail } => write!(f, "{detail}"),
            Self::UnknownStage { stage } => {
                write!(f, "der Flug hat keine Etappe {}", stage + 1)
            }
            Self::FlightPlanGapClosed => {
                f.write_str("Diese Angabe fehlt dem Flugplan der Etappe nicht mehr.")
            }
            Self::TankUnknown => f.write_str(
                "Voll getankt lässt sich nur übernehmen, wenn ein Flugzeug gewählt ist, das \
                 seinen ausfliegbaren Tankinhalt nennt.",
            ),
            Self::FlightPlanIncomplete => f.write_str(
                "dem Flugplan fehlen noch Angaben; erst ein vollständiger Flugplan kann \
                 aufgegeben sein",
            ),
            Self::UnknownLogEntry { id } => write!(
                f,
                "einen Eintrag mit der Kennung {} gibt es im Logbuch nicht",
                id.0
            ),
            Self::SheetUnavailable { title } => {
                write!(f, "„{title}“ gibt es in diesem Bereich nicht")
            }
            Self::NoSheet => write!(f, "es ist kein Blatt offen"),
            Self::NothingToUndo => write!(
                f,
                "es gibt keine Änderung der Route, die sich zurücknehmen ließe"
            ),
            Self::WaypointFixedInFlight { name } => write!(
                f,
                "{name} lässt sich im Flug nicht entfernen: Der Wegpunkt liegt schon hinter dem Flugzeug, oder die Route hätte danach kein Leg mehr"
            ),
            Self::NoRouteAhead => write!(
                f,
                "es gibt keine Route, in die sich voraus ein Wegpunkt einfügen ließe; Direct-To führt geradewegs dorthin"
            ),
            Self::PageUnavailable { title } => {
                write!(
                    f,
                    "die Seite „{title}“ lässt sich von hier aus nicht öffnen"
                )
            }
            Self::LogTextTooLong => write!(
                f,
                "ein Text im Logbuch hat höchstens {} Zeichen",
                crate::logbook::MAX_LOG_TEXT_CHARS
            ),
            Self::TooManyChecklists => write!(
                f,
                "ein Flugzeug hat höchstens {} Checklisten",
                ofd_flight::MAX_CHECKLISTS
            ),
            Self::ChecklistItem { item, count } => write!(
                f,
                "die Checkliste hat {count} Punkte; Punkt {} gibt es nicht",
                item + 1
            ),
            Self::NoLoadSheet => write!(
                f,
                "für die Beladung braucht der Flug ein Flugzeug mit Beladeblatt"
            ),
            Self::UnknownStation { station } => write!(
                f,
                "das Beladeblatt hat keine Station mit der Kennung {station}"
            ),
            Self::InvalidLoad => write!(
                f,
                "eine Masse der Beladung darf nicht negativ und höchstens {:.0} kg sein",
                ofd_flight::MAX_LOAD_KG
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

impl From<ofd_notam::NotamError> for CoreError {
    fn from(err: ofd_notam::NotamError) -> Self {
        Self::Notam(err)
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
    use std::path::PathBuf;
    use std::time::Duration;

    use ofd_alerts::AlertSettings;
    use ofd_flight::{AircraftProfile, Checklist, ChecklistKind, PositionFix};
    use ofd_geo::LatLon;
    use ofd_units::Distance;

    use super::{Command, CoreError, PlanRoute, RouteEdit, WaypointRef};
    use crate::flights::{AircraftId, ChecklistId, FlightId, LegacyPlanning};
    use crate::focus::FocusTarget;
    use crate::layers::{Layer, ThemeChoice};
    use crate::moving_map::{InspectMap, Orientation};
    use crate::phase::Phase;
    use crate::profile::ProfileRequest;
    use crate::time::Clock;
    use crate::weather::WeatherKind;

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
        let checklist = Checklist::from_text("Test", ChecklistKind::Normal, "Punkt").unwrap();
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
            Command::SetTheme(ThemeChoice::Night),
            Command::InspectMap(InspectMap {
                position: LatLon::new(52.0, 13.0).unwrap(),
                radius: Distance::from_m(500.0).unwrap(),
                clock: Clock::from_seconds(0.0, 0.0).unwrap(),
            }),
            Command::ClearInspection,
            Command::FocusMap(FocusTarget::Waypoint(0)),
            Command::ClearFocus,
            Command::CreateAircraft {
                profile: AircraftProfile::named("Test"),
                clock,
            },
            Command::UpdateAircraft {
                id: AircraftId(1),
                profile: AircraftProfile::named("Test"),
                clock,
            },
            Command::DuplicateAircraft {
                id: AircraftId(1),
                clock,
            },
            Command::DeleteAircraft { id: AircraftId(1) },
            Command::ListAircraft,
            Command::SetFlightAircraft {
                aircraft: None,
                clock,
            },
            Command::SetDeparture { time: None, clock },
            Command::SetFuelOnBoard { fuel: None, clock },
            Command::FillTank { clock },
            Command::SetFlightReserve {
                reserve: None,
                clock,
            },
            Command::SetWind { wind: None, clock },
            Command::NewFlight { clock },
            Command::OpenFlight {
                id: FlightId(1),
                clock,
            },
            Command::DuplicateFlight {
                id: FlightId(1),
                clock,
            },
            Command::ReturnFlight {
                id: FlightId(1),
                clock,
            },
            Command::DeleteFlight {
                id: FlightId(1),
                clock,
            },
            Command::ListFlights,
            Command::RestoreFlights {
                snapshot: String::new(),
                clock,
            },
            Command::AdoptLegacyPlanning {
                legacy: LegacyPlanning::default(),
                clock,
            },
            Command::EditRoute(RouteEdit::Append(here.clone())),
            Command::EditRoute(RouteEdit::Insert {
                index: 0,
                waypoint: here.clone(),
            }),
            Command::EditRoute(RouteEdit::InsertAhead {
                waypoint: here.clone(),
                clock,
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
            Command::EditRoute(RouteEdit::SetStop {
                index: 1,
                stop: None,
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
            Command::DescribeBriefing {
                clock,
                local_offset_s: None,
            },
            Command::SimulateFlight {
                time: Duration::ZERO,
            },
            Command::PlanWeather { clock },
            Command::IngestWeather {
                kind: WeatherKind::Metar,
                body: String::new(),
                clock,
            },
            Command::WeatherFailed {
                kind: WeatherKind::Taf,
                status: None,
                retry_after: None,
                clock,
            },
            Command::RestoreWeather {
                snapshot: String::new(),
                clock,
            },
            Command::DescribeWeather {
                airport: WaypointRef::Airport("EDAZ".to_owned()),
                clock,
            },
            Command::PlanWinds { clock },
            Command::IngestWinds {
                body: String::new(),
                clock,
            },
            Command::WindsFailed {
                status: None,
                retry_after: None,
                clock,
            },
            Command::RestoreWinds {
                snapshot: String::new(),
                clock,
            },
            Command::LoadNotams { clock },
            Command::PlanNotamFeed {
                staging: PathBuf::new(),
                eager: false,
                clock,
            },
            Command::AdvanceNotamFeed {
                staging: PathBuf::new(),
                clock,
            },
            Command::NotamFeedFailed {
                status: None,
                retry_after: None,
                clock,
            },
            Command::PlanUpdates {
                online: true,
                expensive: false,
                clock,
            },
            Command::ReadUpdateCatalog {
                json: Vec::new(),
                expensive: false,
                clock,
            },
            Command::UpdatesLoaded { clock },
            Command::UpdatesFailed {
                status: None,
                retry_after: None,
                detail: None,
                clock,
            },
            Command::AcceptUpdate {
                package: String::new(),
            },
            Command::PostponeUpdate {
                package: String::new(),
                clock,
            },
            Command::SetUpdatesWifiOnly { on: true },
            Command::RestoreUpdates {
                snapshot: String::new(),
            },
            Command::DescribeFlightNotams { clock },
            Command::DescribeAirportNotams {
                icao: "EDAZ".to_owned(),
                clock,
            },
            Command::SetLayer {
                layer: Layer::Radar,
                on: true,
            },
            Command::SetLayer {
                layer: Layer::Metar,
                on: false,
            },
            Command::SetLayer {
                layer: Layer::Traffic,
                on: false,
            },
            Command::SetLayer {
                layer: Layer::Notam,
                on: false,
            },
            Command::SetLayer {
                layer: Layer::Airspaces,
                on: false,
            },
            Command::SetLayer {
                layer: Layer::Terrain,
                on: false,
            },
            Command::SetLayer {
                layer: Layer::FlightData,
                on: false,
            },
            Command::SetLayer {
                layer: Layer::Waypoint,
                on: false,
            },
            Command::SetLayer {
                layer: Layer::Profile,
                on: false,
            },
            Command::RestoreLayers {
                snapshot: String::new(),
            },
            Command::IngestGdl90 {
                datagram: Vec::new(),
                time: Duration::ZERO,
            },
            Command::IngestNmea {
                bytes: Vec::new(),
                time: Duration::ZERO,
            },
            Command::DescribeTraffic { clock },
            Command::ClearTraffic,
            Command::SetStationLoad {
                station: 1,
                mass: None,
                clock,
            },
            Command::CreateChecklist {
                aircraft: AircraftId(1),
                checklist: checklist.clone(),
                clock,
            },
            Command::UpdateChecklist {
                id: ChecklistId(1),
                checklist,
                clock,
            },
            Command::DeleteChecklist {
                id: ChecklistId(1),
                clock,
            },
            Command::MoveChecklist {
                id: ChecklistId(1),
                to: 0,
                clock,
            },
            Command::CheckItem {
                checklist: ChecklistId(1),
                item: 0,
                checked: true,
                clock,
            },
            Command::CheckNextItem {
                checklist: ChecklistId(1),
                clock,
            },
            Command::ResetChecklist {
                checklist: None,
                clock,
            },
            Command::DescribeChecklists,
            Command::SetAircraftFlightPlan {
                id: AircraftId(1),
                data: None,
                clock,
            },
            Command::SetFlightPlanDetails {
                persons: None,
                alternates: Vec::new(),
                remarks: String::new(),
                clock,
            },
            Command::SetPilot(crate::flightplan::PilotInfo::default()),
            Command::MarkFlightPlan {
                stage: 0,
                mark: crate::flightplan::FilingMark::Filed,
                clock,
            },
            Command::DescribeFlightPlan,
            Command::ResolveFlightPlanGap {
                stage: 0,
                gap: ofd_flight::FplGap::Persons,
            },
            Command::ListLogbook,
            Command::UpdateLogEntry {
                id: crate::logbook::LogEntryId(1),
                edit: crate::logbook::LogEdit {
                    from: String::new(),
                    to: String::new(),
                    landings: 0,
                    pilot: String::new(),
                    remarks: String::new(),
                },
            },
            Command::DeleteLogEntry {
                id: crate::logbook::LogEntryId(1),
            },
            Command::RestoreLogbook {
                snapshot: String::new(),
            },
            Command::ExportLogbook,
            Command::SetPlanView(crate::PlanView::Map),
            Command::SetPlanStep(crate::PlanStep::Navlog),
            Command::SetPlanProfile { open: true },
            Command::DescribePlanPage {
                clock,
                local_offset_s: None,
            },
            Command::OpenPage(crate::Page::Flights),
            Command::PageBack,
            Command::ClosePages,
            Command::OpenSheet(crate::Sheet::Nearest),
            Command::SheetBack,
            Command::CloseSheets,
            Command::SetSheetHeight(crate::SheetHeight::High),
            Command::UndoRouteChange,
            Command::SetDebriefView(crate::PlanView::Map),
            Command::DescribeDebrief {
                local_offset_s: None,
            },
            Command::StartSimulation { clock },
            Command::PauseSimulation {
                time: Duration::ZERO,
            },
            Command::ResumeSimulation {
                time: Duration::ZERO,
            },
            Command::EndSimulation { clock },
            Command::DescribeAirfield {
                airport: WaypointRef::Position(LatLon::new(52.0, 13.0).unwrap()),
                clock,
            },
            Command::SetArrivalSheet { automatic: false },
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
