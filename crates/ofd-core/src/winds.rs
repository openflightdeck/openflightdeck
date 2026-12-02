//! Höhenwind im Kern (WX-004): die Vorhersage laden, aufbewahren und je Leg
//! den Wind in der geplanten Flughöhe nennen.
//!
//! Wie beim Wetter hat der Kern kein Netz. Er sagt der App mit
//! [`WindsBook::plan`], was sie laden soll, und liest mit
//! [`WindsBook::ingest`], was sie bekommen hat.
//!
//! # Quelle
//!
//! Die Vorhersage kommt von Open-Meteo (Modell ICON des Deutschen
//! Wetterdienstes), für Stützstellen entlang der Route: je Leg alle
//! [`SAMPLE_SPACING_NM`] eine. Geladen werden die Druckflächen
//! [`WINDS_LEVELS_HPA`] für den Zeitraum des Flugs mit Rand. Wie daraus der
//! Wind in einer Höhe wird, steht in [`ofd_wx::WindColumn::wind_at`].
//!
//! Die Abfrage nennt der Quelle die Stützstellen der Route und den
//! Zeitraum, sonst nichts.
//!
//! # Wann die Vorhersage gilt
//!
//! Der Planer rechnet nur dann mit der Vorhersage, wenn sie die ganze Route
//! deckt: Zu jeder Stützstelle gibt es einen Ort der Vorhersage im Umkreis
//! von [`SAMPLE_REACH_NM`], die Zeit jedes Legs liegt im geladenen Zeitraum,
//! und die Flughöhe liegt nicht über der höchsten Druckfläche. Fehlt etwas
//! davon, gibt es für das ganze Navlog keinen Wind aus der Vorhersage, und
//! der Grund steht da ([`WindsGap`]). Halb mit und halb ohne Wind wird nicht
//! gerechnet.
//!
//! Ein Wind, den der Pilot von Hand angibt, geht der Vorhersage vor.
//!
//! Nichts hier ersetzt eine Flugwetterberatung.

use std::time::Duration;

use ofd_flight::{Route, Wind};
use ofd_geo::{LatLon, direct, distance};
use ofd_navdata::UtcTime;
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};
use ofd_wx::{AloftGap, UnixTime, WindColumn, WindsAloft};
use serde::{Deserialize, Serialize};

use crate::command::CoreError;
use crate::time::{Clock, unix_seconds, utc_from_unix};
use crate::weather::{Fetch, PENDING_TIMEOUT, RETRY_MAX};

/// Die Quelle, wie sie neben dem Wind steht.
pub const WINDS_SOURCE: &str = "Open-Meteo";

/// Das Modell, aus dem die Vorhersage stammt, in Worten.
pub const WINDS_MODEL_NAME: &str = "ICON (Deutscher Wetterdienst)";

/// Die Kennung des Modells in der Abfrage.
pub const WINDS_MODEL: &str = "icon_seamless";

/// Namensnennung, wie die Lizenz der Quelle (CC BY 4.0) sie verlangt.
pub const WINDS_ATTRIBUTION: &str = "Wetterdaten: Open-Meteo (https://open-meteo.com), CC BY 4.0, Modell ICON des Deutschen \
     Wetterdienstes";

/// Adresse der Abfrage.
pub const WINDS_ENDPOINT: &str = "https://api.open-meteo.com/v1/forecast";

/// Die Druckflächen, die geladen werden, in Hektopascal: vom Boden bis rund
/// 18 000 ft.
pub const WINDS_LEVELS_HPA: [u32; 10] = [1000, 975, 950, 925, 900, 850, 800, 700, 600, 500];

/// Abstand der Stützstellen entlang eines Legs in Seemeilen. Höhenwind
/// ändert sich über diese Strecke wenig.
pub const SAMPLE_SPACING_NM: f64 = 30.0;

/// Mehr Stützstellen verlangt eine Abfrage nicht; bei langen Routen wächst
/// stattdessen ihr Abstand.
pub const MAX_SAMPLES: usize = 60;

/// Bis zu dieser Entfernung zählt ein Ort der Vorhersage für eine
/// Stützstelle. Das Gitter des Modells liegt bis zu vier Seemeilen neben
/// dem verlangten Ort; der Rest ist Spielraum für eine leicht verschobene
/// Route.
pub const SAMPLE_REACH_NM: f64 = 10.0;

/// So oft wird die Vorhersage erneuert. Das Modell rechnet alle drei
/// Stunden neu.
pub const WINDS_REFRESH: Duration = Duration::from_secs(3 * 3600);

/// Älter als so gilt eine geladene Vorhersage als veraltet. Gerechnet wird
/// weiter mit ihr, aber überall steht, dass sie alt ist.
pub const WINDS_STALE_AFTER: Duration = Duration::from_secs(6 * 3600);

/// Kürzer nacheinander wird nicht geladen, auch wenn sich die Route
/// ändert.
pub const WINDS_MIN_SPACING: Duration = Duration::from_secs(30);

/// So viel früher als der Abflug beginnt der geladene Zeitraum.
const WINDOW_BEFORE_S: i64 = 3600;

/// So viel später als die Landung endet der geladene Zeitraum: Platz für
/// einen späteren Abflug und eine längere Flugzeit.
const WINDOW_AFTER_S: i64 = 4 * 3600;

/// Weiter in die Zukunft reicht das Modell nicht verlässlich.
const HORIZON_S: i64 = 7 * 86_400;

/// Ein Flug, dessen Landung länger zurückliegt, braucht keine Vorhersage
/// mehr.
const PAST_S: i64 = 6 * 3600;

/// Wofür der Planer Höhenwind braucht.
#[derive(Debug, Clone, PartialEq)]
pub struct WindsNeed {
    /// Die Stützstellen entlang der Route.
    pub points: Vec<LatLon>,
    /// Beginn des Flugs.
    pub from: UnixTime,
    /// Ende des Flugs: die letzte Landung.
    pub until: UnixTime,
}

/// Der Abruf, den die App jetzt machen soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindsRequest {
    /// Die Adresse.
    pub url: String,
}

/// Antwort auf `winds.plan`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindsPlan {
    /// Was jetzt zu laden ist; `None`, wenn nichts fällig ist.
    pub request: Option<WindsRequest>,
    /// Wann die App frühestens wieder fragen soll.
    pub next_check: Duration,
}

/// Stand der Höhenwinde für die Anzeige.
#[derive(Debug, Clone, PartialEq)]
pub struct WindsStatus {
    /// Die Quelle.
    pub source: &'static str,
    /// Das Modell.
    pub model: &'static str,
    /// Die Namensnennung, die neben den Daten stehen muss.
    pub attribution: &'static str,
    /// Wann zuletzt mit Erfolg geladen wurde.
    pub fetched: Option<UtcTime>,
    /// Wie lange das her ist.
    pub age: Option<Duration>,
    /// Ob die Vorhersage älter ist als [`WINDS_STALE_AFTER`].
    pub stale: bool,
    /// Zahl der Orte, für die eine Vorhersage geladen ist.
    pub columns: usize,
    /// Der Zeitraum, für den sie geladen ist.
    pub span: Option<(UtcTime, UtcTime)>,
    /// Fehlversuche in Folge seit dem letzten Erfolg.
    pub failures: u32,
    /// Was beim letzten Versuch schiefging, wenn er scheiterte.
    pub problem: Option<String>,
}

/// Was aus einer Antwort der Quelle geworden ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindsLoad {
    /// Zahl der Orte, für die eine Vorhersage gelesen wurde.
    pub columns: usize,
}

/// Warum der Planer nicht mit der Vorhersage rechnet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WindsGap {
    /// Es ist keine Vorhersage geladen.
    NotLoaded,
    /// Für den Flug ist keine Flughöhe geplant.
    NoAltitude,
    /// Die geladene Vorhersage deckt die Route nicht: Für das Leg mit
    /// dieser Nummer (ab 1) gibt es keinen Ort in der Nähe.
    RouteNotCovered {
        /// Nummer des Legs, ab 1.
        leg: usize,
    },
    /// Die Zeit des Flugs liegt außerhalb des geladenen Zeitraums.
    OutsideTime,
    /// Die geplante Flughöhe liegt über der höchsten geladenen Druckfläche.
    AboveTop,
    /// Die Vorhersage nennt für die Zeit des Flugs keine Werte.
    NoData,
}

impl std::fmt::Display for WindsGap {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotLoaded => f.write_str("es ist keine Windvorhersage geladen"),
            Self::NoAltitude => f.write_str("für den Höhenwind fehlt die geplante Flughöhe"),
            Self::RouteNotCovered { leg } => write!(
                f,
                "die geladene Windvorhersage deckt die Route nicht (Leg {leg})"
            ),
            Self::OutsideTime => {
                f.write_str("die Zeit des Flugs liegt außerhalb der geladenen Windvorhersage")
            }
            Self::AboveTop => {
                f.write_str("die geplante Flughöhe liegt über der höchsten geladenen Höhe")
            }
            Self::NoData => f.write_str("die Windvorhersage nennt für die Zeit des Flugs nichts"),
        }
    }
}

impl From<AloftGap> for WindsGap {
    fn from(gap: AloftGap) -> Self {
        match gap {
            AloftGap::OutsideTime => Self::OutsideTime,
            AloftGap::AboveTop => Self::AboveTop,
            AloftGap::NoData => Self::NoData,
        }
    }
}

/// Woher die Winde eines Navlogs stammen, für die Anzeige neben ihm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindsOrigin {
    /// Wann die Vorhersage geladen wurde.
    pub fetched: UtcTime,
}

/// Was die App sichert und nach einem Neustart zurückgibt.
#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    version: u32,
    fetched: Option<i64>,
    not_before: Option<i64>,
    failures: u32,
    body: String,
}

const SNAPSHOT_VERSION: u32 = 1;

/// Der Bestand an Höhenwinden.
#[derive(Debug, Clone, Default)]
pub struct WindsBook {
    winds: Option<WindsAloft>,
    fetch: Fetch,
    /// Zählt jede Änderung am Bestand.
    revision: u64,
}

fn now_unix(clock: &Clock) -> UnixTime {
    UnixTime::from_seconds(unix_seconds(clock.utc).floor() as i64)
}

fn to_utc(time: UnixTime) -> Option<UtcTime> {
    utc_from_unix(time.as_seconds() as f64).ok()
}

/// Die Stützstellen eines Legs: Anteile seiner Länge, an denen der Wind
/// abgegriffen wird, jeweils in der Mitte eines Stücks von höchstens
/// `spacing_nm`.
fn leg_fractions(length_nm: f64, spacing_nm: f64) -> Vec<f64> {
    let pieces = (length_nm / spacing_nm).ceil().max(1.0);
    let mut fractions = Vec::new();
    let mut piece = 0.0;
    while piece < pieces {
        fractions.push((piece + 0.5) / pieces);
        piece += 1.0;
    }
    fractions
}

/// Der Abstand der Stützstellen für `route`: [`SAMPLE_SPACING_NM`], bei
/// langen Routen so viel mehr, dass es höchstens [`MAX_SAMPLES`] werden
/// (aber immer mindestens eine je Leg).
fn spacing_for(route: &Route) -> f64 {
    let count = |spacing: f64| -> usize {
        route
            .legs()
            .iter()
            .map(|leg| leg_fractions(leg.distance.as_nm(), spacing).len())
            .sum()
    };
    let mut spacing = SAMPLE_SPACING_NM;
    // Verdoppeln endet spätestens, wenn jedes Leg nur noch eine hat.
    while count(spacing) > MAX_SAMPLES && spacing < 100_000.0 {
        spacing *= 2.0;
    }
    spacing
}

/// Die Stützstellen entlang `route`, je Leg in Flugrichtung: der Ort und
/// der Anteil der Länge des Legs, an dem er liegt.
pub(crate) fn sample_points(route: &Route) -> Vec<Vec<(LatLon, f64)>> {
    let spacing = spacing_for(route);
    route
        .legs()
        .iter()
        .zip(route.waypoints())
        .map(|(leg, from)| {
            leg_fractions(leg.distance.as_nm(), spacing)
                .into_iter()
                .filter_map(|fraction| {
                    let along = leg.distance.scaled(fraction).ok()?;
                    let position = direct(from.position, leg.initial_course, along).ok()?;
                    Some((position, fraction))
                })
                .collect()
        })
        .collect()
}

/// `YYYY-MM-DDTHH:00` für die Abfrage.
fn hour_text(time: UnixTime) -> String {
    let civil = time.civil();
    format!(
        "{:04}-{:02}-{:02}T{:02}:00",
        civil.year, civil.month, civil.day, civil.hour
    )
}

/// Die Adresse der Abfrage für `need`.
#[must_use]
pub fn winds_url(need: &WindsNeed) -> String {
    let list = |pick: &dyn Fn(&LatLon) -> f64| {
        need.points
            .iter()
            .map(|point| format!("{:.3}", pick(point)))
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut hourly = vec!["wind_speed_10m".to_owned(), "wind_direction_10m".to_owned()];
    for level in WINDS_LEVELS_HPA {
        hourly.push(format!("wind_speed_{level}hPa"));
        hourly.push(format!("wind_direction_{level}hPa"));
        hourly.push(format!("geopotential_height_{level}hPa"));
    }
    // Auf volle Stunden: der Beginn ab-, das Ende aufgerundet.
    let start = need.from.plus_seconds(-WINDOW_BEFORE_S);
    let end = need.until.plus_seconds(WINDOW_AFTER_S + 3599);
    format!(
        "{WINDS_ENDPOINT}?latitude={}&longitude={}&hourly={}&wind_speed_unit=kn\
         &models={WINDS_MODEL}&timeformat=unixtime&start_hour={}&end_hour={}",
        list(&|point| point.lat()),
        list(&|point| point.lon()),
        hourly.join(","),
        hour_text(start),
        hour_text(end),
    )
}

impl WindsBook {
    /// Zählt mit jeder Änderung am Bestand hoch.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Der Ort der Vorhersage, der `position` am nächsten liegt, wenn einer
    /// in Reichweite ist.
    fn column_near(&self, position: LatLon) -> Option<&WindColumn> {
        let reach = Distance::from_nm(SAMPLE_REACH_NM).ok()?;
        self.winds
            .as_ref()?
            .columns
            .iter()
            .filter_map(|column| {
                let place = LatLon::new(column.latitude, column.longitude).ok()?;
                let apart = distance(position, place).ok()?;
                (apart <= reach).then_some((column, apart))
            })
            .min_by(|a, b| a.1.as_m().total_cmp(&b.1.as_m()))
            .map(|(column, _)| column)
    }

    /// Ob die geladene Vorhersage `need` deckt: jeden Ort und den ganzen
    /// Zeitraum des Flugs.
    fn covers(&self, need: &WindsNeed) -> bool {
        let Some(span) = self.winds.as_ref().and_then(WindsAloft::time_span) else {
            return false;
        };
        span.0 <= need.from
            && need.until <= span.1
            && need
                .points
                .iter()
                .all(|point| self.column_near(*point).is_some())
    }

    /// `winds.plan`: ob die App jetzt laden soll.
    ///
    /// Fällig ist ein Abruf, wenn die geladene Vorhersage den Flug nicht
    /// deckt oder älter ist als [`WINDS_REFRESH`]. Ohne Bedarf (`need` ist
    /// `None`: keine Route oder kein Navlog) wird nichts geladen, ebenso
    /// für einen Flug, der zu weit in der Zukunft oder in der Vergangenheit
    /// liegt.
    pub fn plan(&mut self, need: Option<&WindsNeed>, clock: &Clock) -> WindsPlan {
        let now = now_unix(clock);
        let idle = Duration::from_secs(60);
        let nothing = |next_check: Duration| WindsPlan {
            request: None,
            next_check: next_check.max(Duration::from_secs(1)),
        };
        if let Some(since) = self.fetch.pending_since {
            let waited = clock.monotonic.saturating_sub(since);
            if since <= clock.monotonic && waited < PENDING_TIMEOUT {
                return nothing(PENDING_TIMEOUT - waited);
            }
            self.fetch.pending_since = None;
            self.fetch.fail(None, None, now);
        }
        let Some(need) = need else {
            return nothing(idle);
        };
        if need.points.is_empty()
            || need.from.seconds_since(now) > HORIZON_S
            || now.seconds_since(need.until) > PAST_S
        {
            return nothing(idle);
        }
        let fresh = self
            .fetch
            .fetched
            .is_some_and(|fetched| fetched.age_at(now) < WINDS_REFRESH);
        if fresh && self.covers(need) {
            return nothing(idle);
        }
        let wait = self
            .fetch
            .not_before
            .map_or(0, |not_before| not_before.seconds_since(now));
        if wait > 0 {
            return nothing(Duration::from_secs(wait.unsigned_abs()).min(idle));
        }
        self.fetch.pending_since = Some(clock.monotonic);
        WindsPlan {
            request: Some(WindsRequest {
                url: winds_url(need),
            }),
            next_check: PENDING_TIMEOUT,
        }
    }

    /// `winds.ingest`: liest die Antwort der Quelle. Eine Antwort, die sich
    /// nicht lesen lässt, zählt als Fehlversuch; der Bestand bleibt dann,
    /// wie er war.
    pub fn ingest(&mut self, body: &str, clock: &Clock) -> Result<WindsLoad, CoreError> {
        let now = now_unix(clock);
        self.fetch.pending_since = None;
        match WindsAloft::parse(body) {
            Ok(winds) => {
                let columns = winds.columns.len();
                self.winds = Some(winds);
                self.fetch.fetched = Some(now);
                self.fetch.body = body.to_owned();
                self.fetch.failures = 0;
                self.fetch.problem = None;
                self.fetch.not_before = Some(now.plus_seconds(WINDS_MIN_SPACING.as_secs() as i64));
                self.revision += 1;
                Ok(WindsLoad { columns })
            }
            Err(err) => {
                self.fetch.fail(None, Some(err.to_string()), now);
                self.revision += 1;
                Err(CoreError::Weather {
                    detail: err.to_string(),
                })
            }
        }
    }

    /// `winds.failed`: Der Abruf ist gescheitert.
    pub fn failed(&mut self, status: Option<u16>, retry_after: Option<Duration>, clock: &Clock) {
        let problem = match status {
            Some(429) => "Die Quelle verlangt eine Pause (429)".to_owned(),
            Some(status) => format!("Die Quelle antwortet mit Fehler {status}"),
            None => "Keine Verbindung zur Quelle".to_owned(),
        };
        self.fetch.pending_since = None;
        self.fetch.fail(retry_after, Some(problem), now_unix(clock));
        self.revision += 1;
    }

    /// Der Stand für die Anzeige.
    #[must_use]
    pub fn status(&self, clock: &Clock) -> WindsStatus {
        let now = now_unix(clock);
        let age = self.fetch.fetched.map(|fetched| fetched.age_at(now));
        let span = self
            .winds
            .as_ref()
            .and_then(WindsAloft::time_span)
            .and_then(|(from, until)| Some((to_utc(from)?, to_utc(until)?)));
        WindsStatus {
            source: WINDS_SOURCE,
            model: WINDS_MODEL_NAME,
            attribution: WINDS_ATTRIBUTION,
            fetched: self.fetch.fetched.and_then(to_utc),
            age,
            stale: age.is_some_and(|age| age > WINDS_STALE_AFTER),
            columns: self.winds.as_ref().map_or(0, |winds| winds.columns.len()),
            span,
            failures: self.fetch.failures,
            problem: self.fetch.problem.clone(),
        }
    }

    /// Wann die geladene Vorhersage abgerufen wurde.
    #[must_use]
    pub fn origin(&self) -> Option<WindsOrigin> {
        self.winds.as_ref()?;
        Some(WindsOrigin {
            fetched: self.fetch.fetched.and_then(to_utc)?,
        })
    }

    /// Sichert den Bestand als Text für `winds.restore`. `None`, solange
    /// nichts geladen wurde und kein Fehlversuch aussteht.
    #[must_use]
    pub fn snapshot(&self) -> Option<String> {
        if self.fetch == Fetch::default() {
            return None;
        }
        serde_json::to_string(&Snapshot {
            version: SNAPSHOT_VERSION,
            fetched: self.fetch.fetched.map(UnixTime::as_seconds),
            not_before: self.fetch.not_before.map(UnixTime::as_seconds),
            failures: self.fetch.failures,
            body: self.fetch.body.clone(),
        })
        .ok()
    }

    /// `winds.restore`: stellt den gesicherten Bestand wieder her. Die
    /// Vorhersage behält ihr Alter.
    pub fn restore(&mut self, snapshot: &str, clock: &Clock) -> Result<(), CoreError> {
        let unreadable = |detail: String| CoreError::Snapshot { detail };
        let saved: Snapshot =
            serde_json::from_str(snapshot).map_err(|err| unreadable(err.to_string()))?;
        if saved.version != SNAPSHOT_VERSION {
            return Err(unreadable(format!(
                "Version {} der gesicherten Windvorhersage ist unbekannt",
                saved.version
            )));
        }
        let now = now_unix(clock);
        // Ein Abruf aus der Zukunft stammt von einer verstellten Uhr.
        let fetched = saved
            .fetched
            .map(UnixTime::from_seconds)
            .filter(|fetched| *fetched <= now);
        let winds = fetched.and_then(|_| WindsAloft::parse(&saved.body).ok());
        let limit = now.plus_seconds(RETRY_MAX.as_secs() as i64);
        self.fetch = Fetch {
            fetched: fetched.filter(|_| winds.is_some()),
            body: if winds.is_some() {
                saved.body
            } else {
                String::new()
            },
            not_before: saved
                .not_before
                .map(UnixTime::from_seconds)
                .map(|not_before| not_before.min(limit)),
            failures: saved.failures.min(16),
            problem: None,
            pending_since: None,
        };
        self.winds = winds;
        self.revision += 1;
        Ok(())
    }

    /// Der Wind je Leg von `route` in der Höhe `altitude` (WX-004).
    ///
    /// `leg_times` nennt für jedes Leg, wann es beginnt und endet. Je
    /// Stützstelle des Legs wird der Wind zu der Zeit abgegriffen, zu der
    /// der Flug dort ist; der Wind des Legs ist das Mittel seiner
    /// Stützstellen, gebildet über die Ost- und die Nordkomponente.
    ///
    /// Fehlt für eine einzige Stützstelle der Wind, gibt es für die ganze
    /// Route keinen aus der Vorhersage; der Fehler nennt den Grund.
    pub fn leg_winds(
        &self,
        route: &Route,
        altitude: AltitudeAmsl,
        leg_times: &[(UnixTime, UnixTime)],
    ) -> Result<Vec<Wind>, WindsGap> {
        if self.winds.is_none() {
            return Err(WindsGap::NotLoaded);
        }
        let samples = sample_points(route);
        let mut winds = Vec::with_capacity(samples.len());
        for (index, points) in samples.iter().enumerate() {
            let covered = WindsGap::RouteNotCovered { leg: index + 1 };
            let (start, end) = leg_times.get(index).copied().ok_or(covered)?;
            let span = end.seconds_since(start) as f64;
            let (mut east, mut north, mut count) = (0.0_f64, 0.0_f64, 0.0_f64);
            for (position, fraction) in points {
                let column = self.column_near(*position).ok_or(covered)?;
                let at = start.plus_seconds((span * fraction).round() as i64);
                let wind = column.wind_at(altitude, at)?;
                let angle = wind.from.as_degrees().to_radians();
                east += -wind.speed.as_kt() * angle.sin();
                north += -wind.speed.as_kt() * angle.cos();
                count += 1.0;
            }
            if count == 0.0 {
                return Err(covered);
            }
            let (east, north) = (east / count, north / count);
            let speed = east.hypot(north);
            let from = if speed > 0.0 {
                (-east).atan2(-north).to_degrees().rem_euclid(360.0)
            } else {
                0.0
            };
            winds.push(Wind {
                from: TrueCourse::from_degrees(from).map_err(|_| WindsGap::NoData)?,
                speed: Speed::from_kt(speed).map_err(|_| WindsGap::NoData)?,
            });
        }
        Ok(winds)
    }
}
