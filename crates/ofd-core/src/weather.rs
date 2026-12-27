//! Wetter im Kern (M8): METAR und TAF laden, aufbewahren und zeigen.
//!
//! Der Kern hat kein Netz. Er sagt der App mit [`WeatherBook::plan`], was
//! sie jetzt laden soll, und liest mit [`WeatherBook::ingest`], was sie
//! bekommen hat. Schlägt ein Abruf fehl, sagt die App das mit
//! [`WeatherBook::failed`]; der Abstand bis zum nächsten Versuch wächst
//! dann, und nie wird schneller geladen als vorgesehen (WX-005).
//!
//! Quelle ist die Sammelabfrage von aviationweather.gov (NOAA/NWS) für
//! Deutschland und seinen Rand. Die letzten Meldungen bleiben mit ihrem
//! Alter erhalten, auch über einen Neustart; eine Meldung, die älter ist als
//! [`ofd_wx::METAR_STALE_AFTER`], ist überall als veraltet gekennzeichnet
//! (WX-003).
//!
//! Wo eine Station liegt, sagen die Navigationsdaten: der Flugplatz mit
//! ihrer ICAO-Ortskennung. Stationen, die es dort nicht oder mehrfach gibt,
//! stehen nicht auf der Karte; geraten wird nicht.
//!
//! Nichts hier ersetzt eine Flugwetterberatung.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use ofd_geo::LatLon;
use ofd_navdata::{Airport, UtcTime};
use ofd_units::{Distance, Qnh, TrueCourse};
use ofd_wx::{
    ChangeKind, Conditions, FlightCategory, Metar, RunwayWind, Taf, UnixTime, WindDirection,
    is_stale, parse_metars, parse_tafs, runway_wind,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::command::CoreError;
use crate::points::PointIndex;
use crate::time::{Clock, unix_seconds, utc_from_unix};

/// Die Quelle der Meldungen, wie sie neben jeder Meldung steht.
pub const WEATHER_SOURCE: &str = "aviationweather.gov (NOAA/NWS)";

/// Adresse der Sammelabfrage.
pub const WEATHER_ENDPOINT: &str = "https://aviationweather.gov/api/data";

/// Der Ausschnitt, für den geladen wird: Deutschland mit Rand, als
/// `Süd,West,Nord,Ost` in Grad.
pub const WEATHER_BBOX: &str = "47,5,55.5,15.5";

/// So oft werden METAR geladen. Sie erscheinen halbstündlich; zehn Minuten
/// halten die Verzögerung klein und die Last für die Quelle gering.
pub const METAR_REFRESH: Duration = Duration::from_secs(10 * 60);

/// So oft werden TAF geladen.
pub const TAF_REFRESH: Duration = Duration::from_secs(30 * 60);

/// Abstand bis zum nächsten Versuch nach dem ersten Fehler; er verdoppelt
/// sich mit jedem weiteren.
pub const RETRY_FIRST: Duration = Duration::from_secs(60);

/// Länger als so wird zwischen zwei Versuchen nicht gewartet, es sei denn,
/// die Quelle verlangt es.
pub const RETRY_MAX: Duration = Duration::from_secs(30 * 60);

/// Nach dieser Zeit gilt ein Abruf, auf den keine Antwort gemeldet wurde,
/// als gescheitert.
pub const PENDING_TIMEOUT: Duration = Duration::from_secs(90);

/// Bis zu dieser Entfernung gilt die Meldung einer anderen Station als
/// Wetter „in der Nähe“ eines Platzes, und bis dahin liefert eine Station
/// das QNH (WX-006, WX-008).
pub const NEARBY_STATION_NM: f64 = 50.0;

/// Stationen in diesem Abstand zur Route zählen als „entlang der Route“
/// (BRF-002).
pub const ROUTE_CORRIDOR_NM: f64 = 25.0;

/// Was geladen wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WeatherKind {
    /// Wettermeldungen der Flugplätze.
    Metar,
    /// Flugplatzvorhersagen.
    Taf,
}

impl WeatherKind {
    /// Beide Arten.
    pub const ALL: [Self; 2] = [Self::Metar, Self::Taf];

    /// Feste Kennung, auch der Name des Abrufs bei der Quelle.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Metar => "metar",
            Self::Taf => "taf",
        }
    }

    /// Liest die Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }

    /// Die Adresse, von der die App lädt.
    #[must_use]
    pub fn url(self) -> String {
        format!(
            "{WEATHER_ENDPOINT}/{}?bbox={WEATHER_BBOX}&format=raw",
            self.code()
        )
    }

    fn refresh(self) -> Duration {
        match self {
            Self::Metar => METAR_REFRESH,
            Self::Taf => TAF_REFRESH,
        }
    }
}

/// Ein Abruf, den die App jetzt machen soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeatherRequest {
    /// Was geladen wird.
    pub kind: WeatherKind,
    /// Die Adresse.
    pub url: String,
}

/// Antwort auf `weather.plan`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeatherPlan {
    /// Was jetzt zu laden ist; leer, wenn nichts fällig ist.
    pub requests: Vec<WeatherRequest>,
    /// Wann die App frühestens wieder fragen soll.
    pub next_check: Duration,
}

/// Was aus einer Antwort der Quelle geworden ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WeatherLoad {
    /// Was geladen wurde.
    pub kind: WeatherKind,
    /// Zahl der gelesenen Meldungen.
    pub reports: usize,
    /// Zahl der Meldungen, die sich nicht lesen ließen.
    pub rejected: usize,
    /// Zahl der Stationen, deren Lage die Navigationsdaten nicht nennen;
    /// sie stehen nicht auf der Karte.
    pub unplaced: usize,
}

/// Stand eines Abrufs für die Anzeige.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchStatus {
    /// Was geladen wird.
    pub kind: WeatherKind,
    /// Wann zuletzt mit Erfolg geladen wurde.
    pub fetched: Option<UtcTime>,
    /// Wie lange das her ist.
    pub age: Option<Duration>,
    /// Zahl der Meldungen im Bestand.
    pub reports: usize,
    /// Fehlversuche in Folge seit dem letzten Erfolg.
    pub failures: u32,
    /// Was beim letzten Versuch schiefging, wenn er scheiterte.
    pub problem: Option<String>,
}

/// Stand des Wetters insgesamt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WeatherStatus {
    /// Die Quelle.
    pub source: &'static str,
    /// Stand der METAR.
    pub metar: FetchStatus,
    /// Stand der TAF.
    pub taf: FetchStatus,
}

/// Von welcher Station eine Meldung stammt.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportOrigin {
    /// ICAO-Ortskennung der Station.
    pub station: String,
    /// Name des Platzes, wenn die Navigationsdaten ihn kennen.
    pub name: Option<String>,
    /// Entfernung zum gefragten Platz; `None`, wenn es dessen eigene
    /// Meldung ist.
    pub distance: Option<Distance>,
}

/// Ein METAR mit dem, was der Kern daraus liest.
#[derive(Debug, Clone, PartialEq)]
pub struct MetarView {
    /// Die Station.
    pub origin: ReportOrigin,
    /// Die Meldung, im Wortlaut und gelesen.
    pub metar: Metar,
    /// Die Flugkategorie nach FAA; `None`, wenn sie sich nicht bestimmen
    /// lässt.
    pub category: Option<FlightCategory>,
    /// Zeitpunkt der Beobachtung.
    pub observed: Option<UtcTime>,
    /// Alter der Meldung; `None`, wenn sich ihr Zeitpunkt nicht bestimmen
    /// lässt.
    pub age: Option<Duration>,
    /// Älter als 90 Minuten oder von unbekanntem Alter.
    pub stale: bool,
}

/// Für welchen Zeitpunkt die Vorhersage gelesen ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ForecastMoment {
    /// Jetzt.
    Now,
    /// Die geplante Abflugzeit; der Platz ist der Startplatz der Route.
    Departure,
    /// Die geplante Ankunft; der Platz ist das Ziel der Route.
    Arrival,
}

/// Eine Abweichung der Vorhersage mit ihrer Flugkategorie.
#[derive(Debug, Clone, PartialEq)]
pub struct DeviationView {
    /// `TEMPO` oder `PROB`.
    pub kind: ChangeKind,
    /// Wahrscheinlichkeit in Prozent, wenn genannt.
    pub probability: Option<u8>,
    /// Was dann gilt.
    pub conditions: Conditions,
    /// Die Flugkategorie dabei.
    pub category: Option<FlightCategory>,
}

/// Was ein TAF für einen Zeitpunkt vorhersagt (WX-010).
#[derive(Debug, Clone, PartialEq)]
pub struct ForecastView {
    /// Der Zeitpunkt.
    pub at: UtcTime,
    /// Was für ein Zeitpunkt das ist.
    pub moment: ForecastMoment,
    /// Was vorherrscht.
    pub prevailing: Conditions,
    /// Die Flugkategorie dabei.
    pub prevailing_category: Option<FlightCategory>,
    /// Was sich gerade einstellt (`BECMG`), je mit Flugkategorie.
    pub becoming: Vec<(Conditions, Option<FlightCategory>)>,
    /// Was zeitweise oder mit Wahrscheinlichkeit dazukommt.
    pub deviations: Vec<DeviationView>,
    /// Die schlechteste Flugkategorie aus allem; `None`, wenn sich keine
    /// bestimmen lässt.
    pub worst: Option<FlightCategory>,
}

/// Ein TAF mit dem, was der Kern daraus liest.
#[derive(Debug, Clone, PartialEq)]
pub struct TafView {
    /// Die Station.
    pub origin: ReportOrigin,
    /// Die Vorhersage, im Wortlaut und gelesen.
    pub taf: Taf,
    /// Zeitpunkt der Ausgabe.
    pub issued: Option<UtcTime>,
    /// Beginn und Ende der Gültigkeit.
    pub valid: Option<(UtcTime, UtcTime)>,
    /// Die Gültigkeit ist abgelaufen.
    pub expired: bool,
    /// Die Vorhersage zum gefragten Zeitpunkt; `None`, wenn er außerhalb
    /// der Gültigkeit liegt.
    pub forecast: Option<ForecastView>,
}

/// Der Wind auf einer Pistenrichtung (WX-009).
#[derive(Debug, Clone, PartialEq)]
pub struct RunwayWindLine {
    /// Bezeichnung der Piste.
    pub designator: String,
    /// Ihre rechtweisende Richtung.
    pub heading: TrueCourse,
    /// Gegen- und Seitenwind beim mittleren Wind.
    pub wind: RunwayWind,
    /// Gegen- und Seitenwind in Böen, wenn die Meldung Böen nennt.
    pub gust: Option<RunwayWind>,
}

/// Antwort auf `weather.describe`: das Wetter zu einem Flugplatz (WX-006).
#[derive(Debug, Clone, PartialEq)]
pub struct AirportWeather {
    /// Der Flugplatz.
    pub airport: Arc<Airport>,
    /// Das METAR des Platzes oder der nächsten Station.
    pub metar: Option<MetarView>,
    /// Der TAF des Platzes oder der nächsten Station.
    pub taf: Option<TafView>,
    /// Gegen- und Seitenwind je Pistenrichtung. Leer ohne aktuelles METAR,
    /// ohne Pistenrichtungen in den Daten und bei umlaufendem Wind.
    pub runway_winds: Vec<RunwayWindLine>,
    /// Warum es keine Komponenten gibt, wenn es ein aktuelles METAR gibt.
    pub runway_wind_note: Option<String>,
    /// Stand der Abrufe.
    pub status: WeatherStatus,
}

/// Das QNH aus einem METAR (WX-008).
#[derive(Debug, Clone, PartialEq)]
pub struct StationQnh {
    /// Der Wert.
    pub qnh: Qnh,
    /// Die Station.
    pub station: String,
    /// Wie weit sie vom Bezugsort entfernt ist.
    pub distance: Distance,
    /// Zeitpunkt der Beobachtung.
    pub observed: UnixTime,
}

/// Woher das QNH stammt, mit dem gerechnet wird.
#[derive(Debug, Clone, PartialEq)]
pub enum QnhSource {
    /// Vom Piloten eingegeben.
    Manual,
    /// Aus dem METAR einer Station.
    Station {
        /// ICAO-Ortskennung.
        station: String,
        /// Entfernung vom Bezugsort: der eigenen Position, ohne sie dem
        /// ersten Wegpunkt der Route.
        distance: Distance,
        /// Alter der Meldung.
        age: Duration,
    },
}

impl QnhSource {
    /// Die Herkunft in Worten: „eingegeben“ oder „von EDDB, 15 NM entfernt,
    /// Meldung 12 min alt“.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Manual => "eingegeben".to_owned(),
            Self::Station {
                station,
                distance,
                age,
            } => format!(
                "von {station}, {:.0} NM entfernt, Meldung {} alt",
                distance.as_nm(),
                age_text(*age)
            ),
        }
    }
}

impl WeatherStatus {
    /// Quelle und Alter des Wetters in einer Zeile, wie sie auf der Karte
    /// steht, solange Stationen darauf zu sehen sind: „Wetter:
    /// aviationweather.gov (NOAA/NWS), Abruf vor 4 min“. `None`, solange
    /// keine METAR geladen sind.
    #[must_use]
    pub fn map_label(&self) -> Option<String> {
        if self.metar.reports == 0 {
            return None;
        }
        let age = self.metar.age?;
        Some(format!(
            "Wetter: {}, Abruf vor {}",
            self.source,
            age_text(age)
        ))
    }
}

impl ReportOrigin {
    /// Die Station in Worten: bei der eigenen Meldung des Platzes nur die
    /// Kennung, sonst mit Name und Entfernung, etwa
    /// „EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt“.
    #[must_use]
    pub fn label(&self) -> String {
        match self.distance {
            None => self.station.clone(),
            Some(distance) => {
                let name = self
                    .name
                    .as_deref()
                    .map_or(String::new(), |name| format!(" {name}"));
                format!(
                    "{}{name}, {} NM entfernt",
                    self.station,
                    format!("{:.1}", distance.as_nm()).replace('.', ",")
                )
            }
        }
    }
}

impl MetarView {
    /// Alter und Zustand der Meldung in Worten: „15 min alt“ oder
    /// „1 h 35 min alt, veraltet“.
    #[must_use]
    pub fn age_label(&self) -> String {
        match (self.age, self.stale) {
            (Some(age), false) => format!("{} alt", age_text(age)),
            (Some(age), true) => format!("{} alt, veraltet", age_text(age)),
            (None, _) => "Alter unbekannt, veraltet".to_owned(),
        }
    }
}

impl ForecastMoment {
    /// Der Zeitpunkt in Worten, wie er hinter „Vorhersage für“ steht.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Now => "jetzt",
            Self::Departure => "den geplanten Abflug",
            Self::Arrival => "die geplante Ankunft",
        }
    }
}

/// Eine Flugkategorie in Worten; „nicht bestimmbar“, wenn Sicht oder
/// Wolken fehlen.
#[must_use]
pub fn category_label(category: Option<FlightCategory>) -> &'static str {
    category.map_or("nicht bestimmbar", FlightCategory::code)
}

/// Wo eine Station liegt.
#[derive(Debug, Clone, PartialEq)]
struct Site {
    position: LatLon,
    name: String,
}

#[derive(Debug, Clone, PartialEq)]
struct StoredMetar {
    metar: Metar,
    observed: Option<UnixTime>,
}

#[derive(Debug, Clone, PartialEq)]
struct StoredTaf {
    taf: Taf,
    /// Der Abruf, auf den sich die Tage im TAF beziehen.
    reference: UnixTime,
}

/// Der Stand eines Abrufs bei einer Quelle: letzter Erfolg, Fehlversuche
/// und die Frist bis zum nächsten Versuch. Wetter und Höhenwind führen ihn
/// gleich.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Fetch {
    /// Letzter Erfolg.
    pub(crate) fetched: Option<UnixTime>,
    /// Der Wortlaut der letzten Antwort, für die Sicherung.
    pub(crate) body: String,
    /// Vor diesem Zeitpunkt wird nicht wieder geladen.
    pub(crate) not_before: Option<UnixTime>,
    pub(crate) failures: u32,
    pub(crate) problem: Option<String>,
    /// Die App lädt gerade; seit wann.
    pub(crate) pending_since: Option<Duration>,
}

/// Was die App sichert und nach einem Neustart zurückgibt.
#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    version: u32,
    metar: SnapshotFetch,
    taf: SnapshotFetch,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SnapshotFetch {
    fetched: Option<i64>,
    not_before: Option<i64>,
    failures: u32,
    body: String,
}

const SNAPSHOT_VERSION: u32 = 1;

/// Der Bestand an Wettermeldungen.
#[derive(Debug, Clone, Default)]
pub struct WeatherBook {
    metars: BTreeMap<String, StoredMetar>,
    tafs: BTreeMap<String, StoredTaf>,
    sites: BTreeMap<String, Site>,
    metar_fetch: Fetch,
    taf_fetch: Fetch,
    /// Zählt jede Änderung am Bestand, damit die Oberfläche weiß, wann sie
    /// neu zeichnen muss.
    revision: u64,
}

fn now_unix(clock: &Clock) -> UnixTime {
    UnixTime::from_seconds(unix_seconds(clock.utc).floor() as i64)
}

fn to_utc(time: UnixTime) -> Option<UtcTime> {
    utc_from_unix(time.as_seconds() as f64).ok()
}

fn nautical_miles(value: f64) -> Distance {
    // Der Wert ist eine Konstante im gültigen Bereich.
    Distance::from_nm(value).unwrap_or(Distance::ZERO)
}

fn worst(categories: impl IntoIterator<Item = Option<FlightCategory>>) -> Option<FlightCategory> {
    categories.into_iter().flatten().max()
}

impl WeatherBook {
    fn fetch(&self, kind: WeatherKind) -> &Fetch {
        match kind {
            WeatherKind::Metar => &self.metar_fetch,
            WeatherKind::Taf => &self.taf_fetch,
        }
    }

    fn fetch_mut(&mut self, kind: WeatherKind) -> &mut Fetch {
        match kind {
            WeatherKind::Metar => &mut self.metar_fetch,
            WeatherKind::Taf => &mut self.taf_fetch,
        }
    }

    /// Zählt mit jeder Änderung am Bestand hoch.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Ob METAR geladen sind.
    #[must_use]
    pub fn has_metars(&self) -> bool {
        !self.metars.is_empty()
    }

    /// `weather.plan`: was jetzt zu laden ist (WX-005).
    ///
    /// Ein Abruf ist fällig, wenn noch nie geladen wurde oder die Frist
    /// seit dem letzten Erfolg oder Fehlversuch um ist. Was die App gerade
    /// lädt, wird nicht noch einmal verlangt.
    pub fn plan(&mut self, clock: &Clock) -> WeatherPlan {
        let now = now_unix(clock);
        let mut requests = Vec::new();
        let mut next_check = METAR_REFRESH;
        for kind in WeatherKind::ALL {
            let fetch = self.fetch_mut(kind);
            if let Some(since) = fetch.pending_since {
                let waited = clock.monotonic.saturating_sub(since);
                // Die monotone Uhr beginnt mit jedem Start der App neu:
                // Liegt der Beginn in der Zukunft, stammt er von früher.
                if since <= clock.monotonic && waited < PENDING_TIMEOUT {
                    next_check = next_check.min(PENDING_TIMEOUT - waited);
                    continue;
                }
                // Die App hat nie gemeldet, was aus dem Abruf wurde.
                fetch.pending_since = None;
                fetch.fail(None, None, now);
            }
            let wait = fetch
                .not_before
                .map_or(0, |not_before| not_before.seconds_since(now));
            if wait > 0 {
                next_check = next_check.min(Duration::from_secs(wait.unsigned_abs()));
                continue;
            }
            fetch.pending_since = Some(clock.monotonic);
            next_check = next_check.min(PENDING_TIMEOUT);
            requests.push(WeatherRequest {
                kind,
                url: kind.url(),
            });
        }
        WeatherPlan {
            requests,
            next_check: next_check.max(Duration::from_secs(1)),
        }
    }

    /// `weather.ingest`: liest die Antwort der Quelle.
    ///
    /// Eine Antwort ohne eine einzige lesbare Meldung zählt als Fehlversuch;
    /// der Bestand bleibt dann, wie er war.
    pub fn ingest(
        &mut self,
        kind: WeatherKind,
        body: &str,
        clock: &Clock,
        points: Option<&PointIndex>,
    ) -> Result<WeatherLoad, CoreError> {
        let now = now_unix(clock);
        let (reports, rejected) = self.read(kind, body, now);
        if reports == 0 {
            let fetch = self.fetch_mut(kind);
            fetch.pending_since = None;
            fetch.fail(
                None,
                Some("Die Antwort enthält keine lesbare Meldung".to_owned()),
                now,
            );
            return Err(CoreError::Weather {
                detail: "die Antwort enthält keine lesbare Meldung".to_owned(),
            });
        }
        let fetch = self.fetch_mut(kind);
        fetch.fetched = Some(now);
        fetch.body = body.to_owned();
        fetch.failures = 0;
        fetch.problem = None;
        fetch.pending_since = None;
        fetch.not_before = Some(now.plus_seconds(kind.refresh().as_secs() as i64));
        if let Some(points) = points {
            self.place(points);
        }
        self.revision += 1;
        Ok(WeatherLoad {
            kind,
            reports,
            rejected,
            unplaced: self.unplaced(kind),
        })
    }

    /// Liest `body` in den Bestand, wenn es darin lesbare Meldungen gibt.
    /// Liefert die Zahl der gelesenen und der abgelehnten Meldungen.
    fn read(&mut self, kind: WeatherKind, body: &str, reference: UnixTime) -> (usize, usize) {
        match kind {
            WeatherKind::Metar => {
                let bulk = parse_metars(body);
                if bulk.reports.is_empty() {
                    return (0, bulk.rejected_count);
                }
                self.metars.clear();
                for metar in bulk.reports {
                    let observed = metar.observed_at(reference);
                    let newer = self
                        .metars
                        .get(&metar.station)
                        .is_none_or(|stored| stored.observed <= observed);
                    if newer {
                        self.metars
                            .insert(metar.station.clone(), StoredMetar { metar, observed });
                    }
                }
                (self.metars.len(), bulk.rejected_count)
            }
            WeatherKind::Taf => {
                let bulk = parse_tafs(body);
                if bulk.reports.is_empty() {
                    return (0, bulk.rejected_count);
                }
                self.tafs.clear();
                for taf in bulk.reports {
                    let issued = taf.issued_at(reference);
                    let newer = self
                        .tafs
                        .get(&taf.station)
                        .is_none_or(|stored| stored.taf.issued_at(reference) <= issued);
                    if newer {
                        self.tafs
                            .insert(taf.station.clone(), StoredTaf { taf, reference });
                    }
                }
                (self.tafs.len(), bulk.rejected_count)
            }
        }
    }

    /// `weather.failed`: Ein Abruf ist gescheitert. `status` ist der
    /// HTTP-Status, wenn es eine Antwort gab; `retry_after`, was die Quelle
    /// als Wartezeit verlangt.
    pub fn failed(
        &mut self,
        kind: WeatherKind,
        status: Option<u16>,
        retry_after: Option<Duration>,
        clock: &Clock,
    ) {
        let now = now_unix(clock);
        let problem = match status {
            Some(429) => "Die Quelle verlangt eine Pause (429)".to_owned(),
            Some(status) => format!("Die Quelle antwortet mit Fehler {status}"),
            None => "Keine Verbindung zur Quelle".to_owned(),
        };
        let fetch = self.fetch_mut(kind);
        fetch.pending_since = None;
        fetch.fail(retry_after, Some(problem), now);
        self.revision += 1;
    }

    /// Bestimmt die Lage der Stationen aus den Navigationsdaten.
    pub fn place(&mut self, points: &PointIndex) {
        let stations: Vec<String> = self
            .metars
            .keys()
            .chain(self.tafs.keys())
            .filter(|station| !self.sites.contains_key(*station))
            .cloned()
            .collect();
        for station in stations {
            // Genau ein Platz mit der Kennung, sonst bleibt die Lage offen.
            if let [airport] = points.airports_by_icao(&station).as_slice() {
                self.sites.insert(
                    station,
                    Site {
                        position: airport.position,
                        name: airport.name.clone(),
                    },
                );
            }
        }
    }

    /// Vergisst die Lage der Stationen, etwa wenn andere Navigationsdaten
    /// geladen wurden.
    pub fn forget_sites(&mut self) {
        self.sites.clear();
        self.revision += 1;
    }

    fn unplaced(&self, kind: WeatherKind) -> usize {
        let open = |station: &&String| !self.sites.contains_key(*station);
        match kind {
            WeatherKind::Metar => self.metars.keys().filter(open).count(),
            WeatherKind::Taf => self.tafs.keys().filter(open).count(),
        }
    }

    /// Stand der Abrufe.
    #[must_use]
    pub fn status(&self, clock: &Clock) -> WeatherStatus {
        let now = now_unix(clock);
        let status = |kind: WeatherKind, reports: usize| {
            let fetch = self.fetch(kind);
            FetchStatus {
                kind,
                fetched: fetch.fetched.and_then(to_utc),
                age: fetch.fetched.map(|fetched| fetched.age_at(now)),
                reports,
                failures: fetch.failures,
                problem: fetch.problem.clone(),
            }
        };
        WeatherStatus {
            source: WEATHER_SOURCE,
            metar: status(WeatherKind::Metar, self.metars.len()),
            taf: status(WeatherKind::Taf, self.tafs.len()),
        }
    }

    /// Sichert den Bestand als Text, den die App ablegt und nach einem
    /// Neustart mit `weather.restore` zurückgibt. `None`, solange nichts
    /// geladen wurde und kein Fehlversuch aussteht.
    #[must_use]
    pub fn snapshot(&self) -> Option<String> {
        let save = |fetch: &Fetch| SnapshotFetch {
            fetched: fetch.fetched.map(UnixTime::as_seconds),
            not_before: fetch.not_before.map(UnixTime::as_seconds),
            failures: fetch.failures,
            body: fetch.body.clone(),
        };
        if self.metar_fetch == Fetch::default() && self.taf_fetch == Fetch::default() {
            return None;
        }
        serde_json::to_string(&Snapshot {
            version: SNAPSHOT_VERSION,
            metar: save(&self.metar_fetch),
            taf: save(&self.taf_fetch),
        })
        .ok()
    }

    /// `weather.restore`: stellt den gesicherten Bestand wieder her. Die
    /// Meldungen behalten ihr Alter, und eine Frist bis zum nächsten Abruf
    /// läuft weiter.
    pub fn restore(
        &mut self,
        snapshot: &str,
        clock: &Clock,
        points: Option<&PointIndex>,
    ) -> Result<(), CoreError> {
        let unreadable = |detail: String| CoreError::Snapshot { detail };
        let saved: Snapshot =
            serde_json::from_str(snapshot).map_err(|err| unreadable(err.to_string()))?;
        if saved.version != SNAPSHOT_VERSION {
            return Err(unreadable(format!(
                "Version {} des gesicherten Wetters ist unbekannt",
                saved.version
            )));
        }
        let now = now_unix(clock);
        let mut book = Self {
            revision: self.revision + 1,
            ..Self::default()
        };
        for (kind, saved) in [
            (WeatherKind::Metar, saved.metar),
            (WeatherKind::Taf, saved.taf),
        ] {
            let fetched = saved.fetched.map(UnixTime::from_seconds);
            // Ein Abruf aus der Zukunft stammt von einer verstellten Uhr;
            // sein Alter ließe sich nicht nennen.
            let fetched = fetched.filter(|fetched| *fetched <= now);
            if let Some(fetched) = fetched {
                book.read(kind, &saved.body, fetched);
            }
            let refresh = kind.refresh().as_secs() as i64;
            let limit = now.plus_seconds(RETRY_MAX.as_secs().max(kind.refresh().as_secs()) as i64);
            let fetch = book.fetch_mut(kind);
            fetch.fetched = fetched;
            fetch.body = if fetched.is_some() {
                saved.body
            } else {
                String::new()
            };
            fetch.failures = saved.failures.min(MAX_COUNTED_FAILURES);
            // Die Frist läuft weiter, aber nie länger als die längste, die
            // der Kern selbst setzt: Eine verstellte Uhr sperrt das Laden
            // nicht auf Dauer.
            fetch.not_before = saved
                .not_before
                .map(UnixTime::from_seconds)
                .or(fetched.map(|fetched| fetched.plus_seconds(refresh)))
                .map(|not_before| not_before.min(limit));
        }
        if let Some(points) = points {
            book.place(points);
        }
        *self = book;
        Ok(())
    }

    fn metar_view(
        &self,
        station: &str,
        distance: Option<Distance>,
        now: UnixTime,
    ) -> Option<MetarView> {
        let stored = self.metars.get(station)?;
        let age = stored.observed.map(|observed| observed.age_at(now));
        Some(MetarView {
            origin: ReportOrigin {
                station: station.to_owned(),
                name: self.sites.get(station).map(|site| site.name.clone()),
                distance,
            },
            category: stored.metar.flight_category(),
            observed: stored.observed.and_then(to_utc),
            age,
            stale: age.is_none_or(is_stale),
            metar: stored.metar.clone(),
        })
    }

    /// Die Station mit einer Meldung aus `stations`, die `position` am
    /// nächsten liegt, bis [`NEARBY_STATION_NM`].
    fn nearest<'a>(
        &self,
        position: LatLon,
        stations: impl Iterator<Item = &'a String>,
    ) -> Option<(String, Distance)> {
        let limit = nautical_miles(NEARBY_STATION_NM);
        stations
            .filter_map(|station| {
                let site = self.sites.get(station)?;
                let apart = ofd_geo::distance(position, site.position).ok()?;
                (apart <= limit).then(|| (station.clone(), apart))
            })
            .min_by(|a, b| a.1.as_m().total_cmp(&b.1.as_m()))
    }

    /// Das METAR zu einem Platz: sein eigenes, sonst das der nächsten
    /// Station mit Entfernung (WX-006).
    #[must_use]
    pub fn metar_for(&self, airport: &Airport, clock: &Clock) -> Option<MetarView> {
        let now = now_unix(clock);
        if let Some(icao) = airport.icao.as_deref()
            && self.metars.contains_key(icao)
        {
            return self.metar_view(icao, None, now);
        }
        let (station, distance) = self.nearest(airport.position, self.metars.keys())?;
        self.metar_view(&station, Some(distance), now)
    }

    /// Das METAR der Station, die `position` am nächsten liegt.
    #[must_use]
    pub fn metar_near(&self, position: LatLon, clock: &Clock) -> Option<MetarView> {
        let (station, distance) = self.nearest(position, self.metars.keys())?;
        self.metar_view(&station, Some(distance), now_unix(clock))
    }

    /// Der TAF zu einem Platz: sein eigener, sonst der der nächsten
    /// Station mit Entfernung. `at` ist der Zeitpunkt, für den die
    /// Vorhersage gelesen wird.
    #[must_use]
    pub fn taf_for(
        &self,
        airport: &Airport,
        at: UtcTime,
        moment: ForecastMoment,
        clock: &Clock,
    ) -> Option<TafView> {
        let (station, distance) = match airport.icao.as_deref() {
            Some(icao) if self.tafs.contains_key(icao) => (icao.to_owned(), None),
            _ => {
                let (station, distance) = self.nearest(airport.position, self.tafs.keys())?;
                (station, Some(distance))
            }
        };
        let stored = self.tafs.get(&station)?;
        let now = now_unix(clock);
        let valid = stored.taf.valid_between(stored.reference);
        let at_unix = UnixTime::from_seconds(unix_seconds(at).floor() as i64);
        let forecast = stored
            .taf
            .forecast_at(at_unix, stored.reference)
            .map(|forecast| {
                let becoming: Vec<_> = forecast
                    .becoming
                    .into_iter()
                    .map(|conditions| {
                        let category = conditions.flight_category();
                        (conditions, category)
                    })
                    .collect();
                let deviations: Vec<_> = forecast
                    .deviations
                    .into_iter()
                    .map(|deviation| DeviationView {
                        kind: deviation.kind,
                        probability: deviation.probability,
                        category: deviation.conditions.flight_category(),
                        conditions: deviation.conditions,
                    })
                    .collect();
                let prevailing_category = forecast.prevailing.flight_category();
                ForecastView {
                    at,
                    moment,
                    worst: worst(
                        std::iter::once(prevailing_category)
                            .chain(becoming.iter().map(|(_, category)| *category))
                            .chain(deviations.iter().map(|deviation| deviation.category)),
                    ),
                    prevailing: forecast.prevailing,
                    prevailing_category,
                    becoming,
                    deviations,
                }
            });
        Some(TafView {
            origin: ReportOrigin {
                name: self.sites.get(&station).map(|site| site.name.clone()),
                station,
                distance,
            },
            issued: stored.taf.issued_at(stored.reference).and_then(to_utc),
            valid: valid.and_then(|(from, to)| Some((to_utc(from)?, to_utc(to)?))),
            expired: valid.is_none_or(|(_, to)| to < now),
            forecast,
            taf: stored.taf.clone(),
        })
    }

    /// Das Wetter zu einem Flugplatz (WX-006, WX-009, WX-010).
    #[must_use]
    pub fn describe(
        &self,
        airport: Arc<Airport>,
        at: UtcTime,
        moment: ForecastMoment,
        clock: &Clock,
    ) -> AirportWeather {
        let metar = self.metar_for(&airport, clock);
        let taf = self.taf_for(&airport, at, moment, clock);
        let (runway_winds, runway_wind_note) = match &metar {
            Some(view) if !view.stale => runway_winds(&airport, &view.metar),
            _ => (Vec::new(), None),
        };
        AirportWeather {
            airport,
            metar,
            taf,
            runway_winds,
            runway_wind_note,
            status: self.status(clock),
        }
    }

    /// Das QNH der Station, die `position` am nächsten liegt, wenn ihre
    /// Meldung eines nennt und nicht veraltet ist (WX-008).
    ///
    /// Es zählt die nächste Station mit METAR: Nennt gerade sie kein QNH
    /// oder ist ihre Meldung veraltet, gibt es keines. Auf eine fernere
    /// Station auszuweichen hieße, einen Wert zu zeigen, der schlechter
    /// passt, ohne dass man es ihm ansieht.
    #[must_use]
    pub fn qnh_near(&self, position: LatLon, now: UnixTime) -> Option<StationQnh> {
        let (station, distance) = self.nearest(position, self.metars.keys())?;
        let stored = self.metars.get(&station)?;
        let observed = stored.observed?;
        if is_stale(observed.age_at(now)) {
            return None;
        }
        Some(StationQnh {
            qnh: stored.metar.qnh?,
            station,
            distance,
            observed,
        })
    }

    /// Alle METAR im Bestand, nach Station geordnet, auch die von
    /// Stationen ohne bekannte Lage.
    #[must_use]
    pub fn reports(&self, clock: &Clock) -> Vec<MetarView> {
        let now = now_unix(clock);
        self.metars
            .keys()
            .filter_map(|station| self.metar_view(station, None, now))
            .collect()
    }

    /// Die Stationen mit METAR und bekannter Lage, mit Flugkategorie und
    /// Alter.
    #[must_use]
    pub fn stations(&self, clock: &Clock) -> Vec<(LatLon, MetarView)> {
        let now = now_unix(clock);
        self.metars
            .keys()
            .filter_map(|station| {
                let site = self.sites.get(station)?;
                Some((site.position, self.metar_view(station, None, now)?))
            })
            .collect()
    }

    /// GeoJSON der Stationen für die Karte (WX-007): je Station ein Punkt
    /// mit `station`, `category` (`vfr`, `mvfr`, `ifr`, `lifr` oder
    /// `unknown`) und `stale`.
    #[must_use]
    pub fn geojson(&self, clock: &Clock) -> String {
        let features: Vec<_> = self
            .stations(clock)
            .into_iter()
            .map(|(position, view)| {
                json!({
                    "type": "Feature",
                    "geometry": {
                        "type": "Point",
                        "coordinates": [position.lon(), position.lat()],
                    },
                    "properties": {
                        "kind": "metar",
                        "station": view.origin.station,
                        "category": view.category.map_or("unknown", category_code),
                        "stale": view.stale,
                    },
                })
            })
            .collect();
        json!({ "type": "FeatureCollection", "features": features }).to_string()
    }
}

/// Mehr Fehlversuche in Folge zählt der Kern nicht; der Abstand ist dann
/// längst an seiner Obergrenze.
const MAX_COUNTED_FAILURES: u32 = 16;

impl Fetch {
    /// Vermerkt einen Fehlversuch und setzt die Frist bis zum nächsten.
    pub(crate) fn fail(
        &mut self,
        retry_after: Option<Duration>,
        problem: Option<String>,
        now: UnixTime,
    ) {
        self.failures = (self.failures + 1).min(MAX_COUNTED_FAILURES);
        let doubled = RETRY_FIRST
            .checked_mul(1u32 << (self.failures - 1).min(15))
            .unwrap_or(RETRY_MAX)
            .min(RETRY_MAX);
        // Was die Quelle verlangt, gilt, auch über die Obergrenze hinaus;
        // mehr als ein Tag ist aber ein Fehler in der Antwort.
        let asked = retry_after
            .unwrap_or_default()
            .min(Duration::from_secs(86_400));
        let wait = doubled.max(asked);
        let until = now.plus_seconds(wait.as_secs() as i64);
        // Nie früher als ohnehin vorgesehen: Ein Fehlversuch kurz nach
        // einem Erfolg verkürzt die Frist nicht.
        self.not_before = Some(self.not_before.map_or(until, |planned| planned.max(until)));
        self.problem = problem.or(Some("Der Abruf blieb ohne Antwort".to_owned()));
    }
}

/// Eine gelesene Angabe einer Meldung: Bezeichnung und Wert als Klartext.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadLine {
    /// Was die Zeile nennt, etwa „Wind“.
    pub label: &'static str,
    /// Der Wert.
    pub text: String,
}

fn hundreds_of_feet(height: ofd_units::HeightAgl) -> String {
    format!("{:.0} ft", (height.as_ft() / 100.0).round() * 100.0)
}

pub(crate) fn wind_text(wind: &ofd_wx::SurfaceWind) -> String {
    let knots = |speed: ofd_units::Speed| format!("{:.0} kt", speed.as_kt());
    if wind.is_calm() {
        return "Windstille".to_owned();
    }
    let mut text = match wind.direction {
        Some(WindDirection::From(course)) => {
            // Nord steht im METAR als 360.
            let degrees = match course.as_degrees().round() {
                degrees if degrees < 0.5 => 360.0,
                degrees => degrees,
            };
            format!("aus {degrees:03.0}°")
        }
        Some(WindDirection::Variable) => "umlaufend".to_owned(),
        None => "Richtung nicht gemeldet".to_owned(),
    };
    match wind.speed {
        Some(speed) if wind.speed_is_minimum => {
            text.push_str(&format!(" mit mehr als {}", knots(speed)));
        }
        Some(speed) => text.push_str(&format!(" mit {}", knots(speed))),
        None => text.push_str(", Geschwindigkeit nicht gemeldet"),
    }
    if let Some(gust) = wind.gust {
        text.push_str(&format!(", in Böen {}", knots(gust)));
    }
    if let Some((from, to)) = wind.varying {
        text.push_str(&format!(
            ", wechselnd zwischen {:03.0}° und {:03.0}°",
            from.as_degrees(),
            to.as_degrees()
        ));
    }
    text
}

fn visibility_text(visibility: ofd_wx::Visibility) -> String {
    let meters = visibility.distance.as_m();
    let value = if meters >= 5000.0 {
        format!("{:.0} km", meters / 1000.0)
    } else {
        format!("{:.0} m", (meters / 50.0).round() * 50.0)
    };
    match visibility.bound {
        ofd_wx::Bound::Exact => value,
        ofd_wx::Bound::AtLeast => format!("{value} oder mehr"),
        ofd_wx::Bound::LessThan => format!("weniger als {value}"),
    }
}

fn sky_text(group: &ofd_wx::SkyGroup) -> String {
    use ofd_wx::{CloudKind, SkyGroup};
    match group {
        SkyGroup::Layer(layer) => {
            let mut text = layer
                .cover
                .map_or("Wolken", ofd_wx::CloudCover::code)
                .to_owned();
            match layer.base {
                Some(base) => text.push_str(&format!(" in {}", hundreds_of_feet(base))),
                None => text.push_str(", Untergrenze nicht gemeldet"),
            }
            match layer.kind {
                Some(CloudKind::Cumulonimbus) => text.push_str(" CB"),
                Some(CloudKind::ToweringCumulus) => text.push_str(" TCU"),
                None => {}
            }
            text
        }
        SkyGroup::VerticalVisibility(Some(height)) => {
            format!(
                "Himmel nicht erkennbar, Vertikalsicht {}",
                hundreds_of_feet(*height)
            )
        }
        SkyGroup::VerticalVisibility(None) => "Himmel nicht erkennbar".to_owned(),
        SkyGroup::NoSignificantCloud => "keine signifikanten Wolken".to_owned(),
        SkyGroup::NoCloudDetected => "keine Wolken erkannt".to_owned(),
        SkyGroup::Clear => "wolkenlos".to_owned(),
    }
}

/// Wind, Sicht, Wetter und Wolken als Zeilen im Klartext.
#[must_use]
pub fn conditions_lines(conditions: &Conditions) -> Vec<ReadLine> {
    let mut lines = Vec::new();
    let mut line = |label, text: String| lines.push(ReadLine { label, text });
    if let Some(wind) = &conditions.wind {
        line("Wind", wind_text(wind));
    }
    if conditions.cavok {
        line(
            "Sicht und Wolken",
            "CAVOK: Sicht 10 km oder mehr, keine Wolken unter 5000 ft, kein CB oder TCU, kein \
             signifikantes Wetter"
                .to_owned(),
        );
    }
    if let Some(visibility) = conditions.visibility {
        let mut text = visibility_text(visibility);
        if let Some(minimum) = conditions.minimum_visibility {
            text.push_str(&format!(", in einer Richtung nur {:.0} m", minimum.as_m()));
        }
        line("Sicht", text);
    }
    if !conditions.weather.is_empty() {
        let words: Vec<String> = conditions.weather.iter().map(ToString::to_string).collect();
        line("Wetter", words.join(", "));
    } else if conditions.no_significant_weather {
        line("Wetter", "kein signifikantes Wetter mehr".to_owned());
    }
    if !conditions.sky.is_empty() {
        let layers: Vec<String> = conditions.sky.iter().map(sky_text).collect();
        line("Wolken", layers.join(", "));
    }
    lines
}

/// Ein METAR als Zeilen im Klartext: Wind, Sicht, Wetter, Wolken,
/// Temperatur, QNH und Trend.
#[must_use]
pub fn metar_lines(metar: &Metar) -> Vec<ReadLine> {
    let mut lines = conditions_lines(&metar.conditions);
    let mut line = |label, text: String| lines.push(ReadLine { label, text });
    let celsius = |value: i16| format!("{value} °C").replace('-', "−");
    match (metar.temperature_c, metar.dew_point_c) {
        (Some(temperature), Some(dew_point)) => line(
            "Temperatur",
            format!("{}, Taupunkt {}", celsius(temperature), celsius(dew_point)),
        ),
        (Some(temperature), None) => line("Temperatur", celsius(temperature)),
        _ => {}
    }
    if let Some(qnh) = metar.qnh {
        line("QNH", format!("{:.0} hPa", qnh.as_hpa()));
    }
    if !metar.recent_weather.is_empty() {
        let words: Vec<String> = metar
            .recent_weather
            .iter()
            .map(ToString::to_string)
            .collect();
        line("Zuletzt", words.join(", "));
    }
    if let Some(trend) = &metar.trend {
        line(
            "Trend",
            match trend.as_str() {
                "NOSIG" => "keine wesentliche Änderung in den nächsten zwei Stunden".to_owned(),
                other => other.to_owned(),
            },
        );
    }
    if metar.auto {
        line("Art", "automatisch erzeugt, ohne Beobachter".to_owned());
    }
    lines
}

/// Gegen- und Seitenwind an einer Piste in Worten, auf ganze Knoten
/// gerundet: „Gegenwind 2 kt, Seitenwind 7 kt von rechts“.
#[must_use]
pub fn runway_wind_text(wind: RunwayWind) -> String {
    let along = wind.headwind.as_kt().round();
    let across = wind.crosswind.as_kt().round();
    let along = if along < 0.0 {
        format!("Rückenwind {:.0} kt", -along)
    } else {
        format!("Gegenwind {along:.0} kt")
    };
    let across = if across == 0.0 {
        "kein Seitenwind".to_owned()
    } else if across > 0.0 {
        format!("Seitenwind {across:.0} kt von rechts")
    } else {
        format!("Seitenwind {:.0} kt von links", -across)
    };
    format!("{along}, {across}")
}

/// Wie eine Abweichung der Vorhersage gilt, in Worten: „zeitweise“,
/// „mit 30 % zeitweise“ oder „mit 40 %“.
#[must_use]
pub fn deviation_label(kind: ChangeKind, probability: Option<u8>) -> String {
    match (kind, probability) {
        (ChangeKind::Temporary, Some(probability)) => format!("mit {probability} % zeitweise"),
        (_, Some(probability)) => format!("mit {probability} %"),
        _ => "zeitweise".to_owned(),
    }
}

/// Das Alter einer Meldung in Worten: „15 min“, „1 h 35 min“, „2 Tage“.
#[must_use]
pub fn age_text(age: Duration) -> String {
    let minutes = age.as_secs() / 60;
    match minutes {
        0..60 => format!("{minutes} min"),
        60..2880 => format!("{} h {:02} min", minutes / 60, minutes % 60),
        _ => format!("{} Tage", minutes / 1440),
    }
}

/// Kennung einer Flugkategorie im GeoJSON der Karte.
#[must_use]
pub fn category_code(category: FlightCategory) -> &'static str {
    match category {
        FlightCategory::Vfr => "vfr",
        FlightCategory::Mvfr => "mvfr",
        FlightCategory::Ifr => "ifr",
        FlightCategory::Lifr => "lifr",
    }
}

/// Gegen- und Seitenwind je Pistenrichtung aus dem Wind eines METAR
/// (WX-009). Der Wind im METAR ist rechtweisend, die Pistenrichtung aus den
/// Daten auch.
fn runway_winds(airport: &Airport, metar: &Metar) -> (Vec<RunwayWindLine>, Option<String>) {
    let note = |text: &str| (Vec::new(), Some(text.to_owned()));
    let Some(wind) = metar.conditions.wind else {
        return note("Die Meldung nennt keinen Wind");
    };
    let Some(speed) = wind.speed else {
        return note("Die Meldung nennt keine Windgeschwindigkeit");
    };
    let from = match wind.direction {
        Some(WindDirection::From(course)) => course,
        Some(WindDirection::Variable) => {
            return note("Wind umlaufend: keine Komponenten je Piste");
        }
        None if wind.is_calm() => TrueCourse::NORTH,
        None => return note("Die Meldung nennt keine Windrichtung"),
    };
    let lines: Vec<RunwayWindLine> = airport
        .runways
        .iter()
        .filter_map(|runway| {
            let heading = runway.true_heading?;
            Some(RunwayWindLine {
                designator: runway.designator.clone(),
                heading,
                wind: runway_wind(from, speed, heading),
                gust: wind.gust.map(|gust| runway_wind(from, gust, heading)),
            })
        })
        .collect();
    if lines.is_empty() {
        return note("Die Daten nennen keine Pistenrichtung");
    }
    (lines, None)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{
        METAR_REFRESH, PENDING_TIMEOUT, RETRY_FIRST, RETRY_MAX, TAF_REFRESH, WeatherBook,
        WeatherKind,
    };
    use crate::time::Clock;

    /// WX-006: Eine Meldung steht auch gelesen da, in Worten.
    #[test]
    fn wx_006_reports_in_plain_words() {
        let text = |raw: &str| -> Vec<String> {
            super::metar_lines(&ofd_wx::Metar::parse(raw).unwrap())
                .into_iter()
                .map(|line| format!("{}: {}", line.label, line.text))
                .collect()
        };
        assert_eq!(
            text("METAR EDDB 010650Z AUTO 17007KT CAVOK M01/M02 Q1030 NOSIG"),
            [
                "Wind: aus 170° mit 7 kt",
                "Sicht und Wolken: CAVOK: Sicht 10 km oder mehr, keine Wolken unter 5000 ft, \
                 kein CB oder TCU, kein signifikantes Wetter",
                "Temperatur: −1 °C, Taupunkt −2 °C",
                "QNH: 1030 hPa",
                "Trend: keine wesentliche Änderung in den nächsten zwei Stunden",
                "Art: automatisch erzeugt, ohne Beobachter",
            ]
        );
        assert_eq!(
            text("METAR EDDH 010720Z 27012G22KT 240V300 4000 -RA BKN008 SCT020CB 06/05 Q1015"),
            [
                "Wind: aus 270° mit 12 kt, in Böen 22 kt, wechselnd zwischen 240° und 300°",
                "Sicht: 4000 m",
                "Wetter: leichter Regen",
                "Wolken: BKN in 800 ft, SCT in 2000 ft CB",
                "Temperatur: 6 °C, Taupunkt 5 °C",
                "QNH: 1015 hPa",
            ]
        );
        assert_eq!(
            text("METAR EDDE 010650Z VRB02KT 0200 FZFG VV001 M02/M02 Q1029"),
            [
                "Wind: umlaufend mit 2 kt",
                "Sicht: 200 m",
                "Wetter: gefrierend Nebel",
                "Wolken: Himmel nicht erkennbar, Vertikalsicht 100 ft",
                "Temperatur: −2 °C, Taupunkt −2 °C",
                "QNH: 1029 hPa",
            ]
        );
        assert_eq!(
            text("METAR EDHL 010650Z 00000KT 9999 NSC 02/02 Q1026"),
            [
                "Wind: Windstille",
                "Sicht: 10 km oder mehr",
                "Wolken: keine signifikanten Wolken",
                "Temperatur: 2 °C, Taupunkt 2 °C",
                "QNH: 1026 hPa",
            ]
        );
    }

    const START: f64 = 1_796_112_000.0;

    fn clock(seconds: f64) -> Clock {
        Clock::from_seconds(seconds, START + seconds).unwrap()
    }

    const METARS: &str = "METAR EDDB 010720Z 24008KT 9999 FEW030 05/02 Q1021 NOSIG\n\
                          METAR EDDH 010720Z 27012G22KT 4000 -RA BKN008 06/05 Q1015\n";

    fn kinds(book: &mut WeatherBook, at: f64) -> Vec<WeatherKind> {
        book.plan(&clock(at))
            .requests
            .into_iter()
            .map(|request| request.kind)
            .collect()
    }

    /// WX-005: Fällig ist, was noch nie geladen wurde; was gerade lädt,
    /// wird nicht noch einmal verlangt; nach einem Erfolg erst nach der
    /// Frist wieder.
    #[test]
    fn wx_005_loads_when_due_and_never_twice() {
        let mut book = WeatherBook::default();
        let plan = book.plan(&clock(0.0));
        assert_eq!(
            plan.requests
                .iter()
                .map(|request| request.url.as_str())
                .collect::<Vec<_>>(),
            [
                "https://aviationweather.gov/api/data/metar?bbox=47,5,55.5,15.5&format=raw",
                "https://aviationweather.gov/api/data/taf?bbox=47,5,55.5,15.5&format=raw",
            ]
        );
        // Solange die App lädt, kommt nichts dazu.
        assert!(kinds(&mut book, 5.0).is_empty());
        let load = book
            .ingest(WeatherKind::Metar, METARS, &clock(6.0), None)
            .unwrap();
        assert_eq!((load.reports, load.rejected, load.unplaced), (2, 0, 2));
        // Der TAF lädt noch; das METAR ist gerade geladen.
        assert!(kinds(&mut book, 7.0).is_empty());
        let refresh = METAR_REFRESH.as_secs_f64();
        assert!(kinds(&mut book, 6.0 + refresh - 1.0).is_empty());
        // Der Abruf des TAF blieb ohne Antwort: Er gilt nach der Wartezeit
        // als gescheitert und wird erst nach der Frist wieder verlangt.
        assert_eq!(
            kinds(&mut book, 6.0 + refresh),
            [WeatherKind::Metar],
            "nach der Frist nur das METAR"
        );
        assert_eq!(book.status(&clock(700.0)).taf.failures, 1);
    }

    /// WX-005: Nach einem Fehler wächst der Abstand bis zum nächsten
    /// Versuch, bis zur Obergrenze; was die Quelle verlangt, gilt.
    #[test]
    fn wx_005_backs_off_after_errors() {
        let mut book = WeatherBook::default();
        let mut now = 0.0;
        let mut waits = Vec::new();
        for _ in 0..8 {
            assert_eq!(
                kinds(&mut book, now),
                [WeatherKind::Metar, WeatherKind::Taf]
            );
            book.failed(WeatherKind::Metar, Some(503), None, &clock(now));
            book.failed(WeatherKind::Taf, None, None, &clock(now));
            // Sekunde für Sekunde bis zum nächsten Abruf.
            let mut waited = 0.0;
            loop {
                waited += 1.0;
                let mut probe = book.clone();
                if !kinds(&mut probe, now + waited).is_empty() {
                    break;
                }
                assert!(waited < 7200.0);
            }
            waits.push(waited);
            now += waited;
        }
        assert_eq!(
            waits,
            [60.0, 120.0, 240.0, 480.0, 960.0, 1800.0, 1800.0, 1800.0]
        );
        assert_eq!(RETRY_FIRST.as_secs_f64(), 60.0);
        assert_eq!(RETRY_MAX.as_secs_f64(), 1800.0);

        // 429 mit Wartezeit: mindestens so lange, wie die Quelle verlangt.
        let mut book = WeatherBook::default();
        assert_eq!(kinds(&mut book, 0.0).len(), 2);
        book.failed(
            WeatherKind::Metar,
            Some(429),
            Some(Duration::from_secs(3000)),
            &clock(1.0),
        );
        book.ingest(
            WeatherKind::Taf,
            "TAF EDDB 010500Z 0106/0212 24008KT 9999 SCT030",
            &clock(1.0),
            None,
        )
        .unwrap();
        assert_eq!(kinds(&mut book, 3000.0), [WeatherKind::Taf]);
        assert_eq!(kinds(&mut book, 3001.0), [WeatherKind::Metar]);
        let status = book.status(&clock(3001.0));
        assert_eq!(status.metar.failures, 1);
        assert!(status.metar.problem.unwrap().contains("429"));
        assert_eq!(status.taf.failures, 0);
        assert_eq!(TAF_REFRESH.as_secs(), 1800);
    }

    /// WX-005: Ein Fehlversuch kurz nach einem Erfolg verkürzt die Frist
    /// nicht, und eine leere Antwort ist ein Fehlversuch, der den Bestand
    /// lässt.
    #[test]
    fn wx_005_never_faster_than_planned() {
        let mut book = WeatherBook::default();
        assert_eq!(kinds(&mut book, 0.0).len(), 2);
        book.ingest(WeatherKind::Metar, METARS, &clock(1.0), None)
            .unwrap();
        book.failed(WeatherKind::Taf, None, None, &clock(1.0));
        // Fällig wird das METAR nach zehn Minuten; dann scheitert es mit
        // einer leeren Antwort.
        assert_eq!(
            kinds(&mut book, 601.0),
            [WeatherKind::Metar, WeatherKind::Taf]
        );
        assert!(
            book.ingest(
                WeatherKind::Metar,
                "<html>Wartung</html>",
                &clock(602.0),
                None
            )
            .is_err()
        );
        book.failed(WeatherKind::Taf, None, None, &clock(602.0));
        let status = book.status(&clock(602.0));
        assert_eq!(status.metar.reports, 2, "der Bestand bleibt");
        assert_eq!(status.metar.failures, 1);
        assert_eq!(status.metar.age, Some(Duration::from_secs(601)));
        assert!(kinds(&mut book, 661.0).is_empty());
        assert_eq!(kinds(&mut book, 662.0), [WeatherKind::Metar]);
        assert!(PENDING_TIMEOUT < RETRY_FIRST * 2);
    }

    /// WX-005: Die Meldungen bleiben über einen Neustart erhalten, mit
    /// ihrem Alter, und die Frist läuft weiter.
    #[test]
    fn wx_005_survives_a_restart() {
        let mut book = WeatherBook::default();
        assert!(book.snapshot().is_none());
        assert_eq!(kinds(&mut book, 0.0).len(), 2);
        book.ingest(WeatherKind::Metar, METARS, &clock(0.0), None)
            .unwrap();
        book.failed(WeatherKind::Taf, Some(500), None, &clock(0.0));
        let snapshot = book.snapshot().unwrap();

        // Neustart drei Minuten später: Die monotone Uhr beginnt bei null.
        let restarted =
            |monotonic: f64| Clock::from_seconds(monotonic, START + 180.0 + monotonic).unwrap();
        let mut restored = WeatherBook::default();
        restored.restore(&snapshot, &restarted(0.0), None).unwrap();
        let status = restored.status(&restarted(0.0));
        assert_eq!(status.metar.reports, 2);
        assert_eq!(status.metar.age, Some(Duration::from_secs(180)));
        assert_eq!(status.taf.failures, 1);
        // Der TAF durfte nach einer Minute wieder; das METAR erst nach zehn.
        let due = |book: &mut WeatherBook, monotonic: f64| -> Vec<WeatherKind> {
            book.plan(&restarted(monotonic))
                .requests
                .into_iter()
                .map(|request| request.kind)
                .collect()
        };
        assert_eq!(due(&mut restored, 0.0), [WeatherKind::Taf]);
        restored.failed(WeatherKind::Taf, None, None, &restarted(1.0));
        assert!(
            due(&mut restored, 419.0)
                .iter()
                .all(|kind| *kind != WeatherKind::Metar)
        );
        assert!(due(&mut restored, 420.0).contains(&WeatherKind::Metar));

        // Unlesbares wird abgelehnt und ändert nichts.
        let before = restored.status(&restarted(500.0));
        assert!(restored.restore("{", &restarted(500.0), None).is_err());
        assert!(
            restored
                .restore(r#"{"version":9,"metar":{"failures":0,"body":""},"taf":{"failures":0,"body":""}}"#, &restarted(500.0), None)
                .is_err()
        );
        assert_eq!(restored.status(&restarted(500.0)), before);
    }
}
