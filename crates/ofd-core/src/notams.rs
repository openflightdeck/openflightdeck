//! NOTAMs im Kern (NTM-001, NTM-003, ARS-001).
//!
//! Der Kern holt nichts aus dem Netz. Die Pipeline baut aus den Antworten
//! des NOTAM-Dienstes ein signiertes Paket; der Kern prüft es wie jedes
//! Paket und liest es in das [`NotamBook`]. Jede Auskunft nennt Quelle und
//! Zeitpunkt des Abrufs.
//!
//! Für einen Flug wählt der Kern aus ([`NotamBook::for_flight`]):
//!
//! - die NOTAMs der Flugplätze der Route,
//! - NOTAMs für Strecke und Navigationswarnungen, deren Gebiet näher als
//!   [`NOTAM_ROUTE_CORRIDOR_NM`] an der Route liegt,
//! - NOTAMs ohne umgrenztes Gebiet für die Fluginformationsgebiete der
//!   Route, und NOTAMs, deren Gebiet nur ein sehr großer Kreis der Q-Zeile
//!   ist (über [`NOTAM_WIDE_Q_RADIUS_NM`]), wenn er die Route erreicht,
//!
//! jeweils für das Zeitfenster des Flugs. NOTAMs anderer Flugplätze zeigt
//! er nicht. Was der Kern nicht sicher ausschließen kann, zeigt er: Ein
//! Zeitplan, den er nicht versteht, schränkt nichts ein.
//!
//! Die Auswahl ersetzt keine Flugberatung. Der Dienst liefert nicht
//! nachweislich alle NOTAMs (NTM-002 ist offen), und Gebiete, die nicht per
//! NOTAM aktiviert werden, kennt der Kern nicht.

use std::sync::Arc;
use std::time::Duration;

use ofd_geo::{LatLon, VerticalLimit};
use ofd_navdata::Airspace;
use ofd_notam::{
    Activity, Category, Notam, NotamFile, Shape, SourcedNotam, ValidityEnd, area_designators,
    shape_from_text,
};
use ofd_units::{AltitudeAmsl, Distance};
use ofd_wx::UnixTime;
use serde_json::json;

use crate::weather::age_text;

/// Datei mit den NOTAMs in ihrem Paket.
pub const NOTAM_FILE: &str = "notam.json";

/// So beginnt der Name eines NOTAM-Pakets in der Paketablage.
pub const NOTAM_PACKAGE_PREFIX: &str = "notam-";

/// Ab diesem Alter des Abrufs gelten die NOTAMs als veraltet. Erste
/// Einstellung; der Dienst ändert sich im Minutentakt, ein Flug wird aber
/// selten kurz nach dem Abruf geplant.
pub const NOTAM_STALE_AFTER: Duration = Duration::from_secs(12 * 3600);

/// Näher an der Route zählt ein NOTAM für Strecke und Warnungen zum Flug.
pub const NOTAM_ROUTE_CORRIDOR_NM: f64 = 10.0;

/// Näher an der Route gilt ein Gebiet als durchflogen. Die Route wird alle
/// halbe Seemeile abgetastet.
const CROSSING_NM: f64 = 0.3;

/// Abstand der Stützstellen entlang der Route.
const ROUTE_SAMPLE_NM: f64 = 0.5;

/// Ohne Abflugzeit prüft der Kern die NOTAMs für diesen Zeitraum ab jetzt.
pub const NOTAM_WINDOW_WITHOUT_DEPARTURE: Duration = Duration::from_secs(24 * 3600);

/// Vor dem Abflug und nach der Ankunft zählt diese Zeit zum Zeitfenster
/// des Flugs.
pub const NOTAM_WINDOW_MARGIN: Duration = Duration::from_secs(3600);

/// Liegt die Untergrenze eines NOTAM so viele Fuß über der geplanten
/// Flughöhe, gilt es als „über der geplanten Höhe“.
pub const NOTAM_ABOVE_CRUISE_FT: f64 = 1000.0;

/// Größere Kreise der Q-Zeile stehen für ein ganzes Gebiet und sagen über
/// den Ort wenig: Die Karte zeichnet sie nicht, und für den Flug zählt ein
/// solches NOTAM als gebietsweit, wenn der Kreis die Route erreicht.
pub const NOTAM_WIDE_Q_RADIUS_NM: u16 = 60;

/// Mehr NOTAMs nennt eine Auskunft zu einem Ort nicht.
const MAX_AT_PLACE: usize = 25;

/// Der Satz, der an jeder Auskunft über NOTAMs steht.
pub const NO_NOTAM_BRIEFING: &str = "Ersetzt keine Flugberatung";

/// Was eine Liste von NOTAMs nicht leistet, in ganzen Sätzen.
pub const NOTAM_CAVEAT: &str = "Ersetzt keine Flugberatung. Ob die Quelle alle NOTAMs liefert, \
     ist nicht nachgewiesen; Gebiete, die nicht per NOTAM aktiviert werden, kennt der Kern nicht.";

/// Woher die NOTAMs kommen, wenn die App sie nicht selbst holt.
pub const NOTAM_NOTE_BY_HAND: &str = "Die App holt NOTAMs nicht selbst. Sie liest das neueste \
     signierte NOTAM-Paket aus ihrer Paketablage und nennt, wann es abgerufen wurde; nach zwölf \
     Stunden gilt es als veraltet.";

/// Woher die NOTAMs kommen, wenn die App sie selbst holt (NTM-006).
pub const NOTAM_NOTE_FETCHED: &str = "Die App sieht selbst nach einem neuen signierten \
     NOTAM-Paket: beim Start, alle 15 Minuten und wenn sie wieder nach vorn kommt. Sie nennt, \
     wann es abgerufen wurde; nach zwölf Stunden gilt es als veraltet.";

/// Überschrift der NOTAMs, die für den Flug voraussichtlich nichts bedeuten.
pub const NOTAM_MINOR_LABEL: &str = "Voraussichtlich ohne Bedeutung für diesen Flug";

/// Woher die geladenen NOTAMs stammen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotamOrigin {
    /// Name der Quelle.
    pub source: String,
    /// Gebiet des Abrufs.
    pub region: String,
    /// Zeitpunkt des Abrufs.
    pub fetched: UnixTime,
    /// Version des Pakets.
    pub package: String,
    /// Lizenz der Daten laut Manifest.
    pub license: String,
}

/// Stand der NOTAMs im Kern.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NotamStatus {
    /// Herkunft; `None`, solange keine NOTAMs geladen sind.
    pub origin: Option<NotamOrigin>,
    /// Alter des Abrufs.
    pub age: Option<Duration>,
    /// Ob der Abruf älter ist als [`NOTAM_STALE_AFTER`].
    pub stale: bool,
    /// Zahl der geltenden NOTAMs im Bestand.
    pub count: usize,
    /// Einträge des Pakets, die sich nicht lesen ließen.
    pub rejected: usize,
    /// Warum das letzte Laden scheiterte, wenn es scheiterte.
    pub problem: Option<String>,
    /// Wann die App zuletzt selbst nach einem neuen Paket gesehen hat oder
    /// warum das scheiterte (NTM-006); `None`, solange sie es nie tat.
    pub feed: Option<String>,
    /// Ob die App das Paket selbst von der Ablage des Laufs holt
    /// (NTM-006). Das tut nur ein Bau, der den Zugang dazu mitbringt.
    pub fetches: bool,
}

impl NotamStatus {
    /// Quelle und Alter in einer Zeile, etwa „FAA NMS, Abruf vor 3 h“.
    #[must_use]
    pub fn label(&self) -> String {
        match (&self.origin, self.age) {
            (Some(origin), Some(age)) => {
                let mut text = format!("{}, Abruf vor {}", origin.source, age_text(age));
                if self.stale {
                    text.push_str(", veraltet");
                }
                text
            }
            _ => match &self.problem {
                Some(problem) => format!("Keine NOTAMs geladen: {problem}"),
                None => "Keine NOTAMs geladen".to_owned(),
            },
        }
    }

    /// Woher die NOTAMs auf das Gerät kommen und wann sie als veraltet
    /// gelten, in ganzen Sätzen.
    #[must_use]
    pub fn note(&self) -> &'static str {
        if self.fetches {
            NOTAM_NOTE_FETCHED
        } else {
            NOTAM_NOTE_BY_HAND
        }
    }

    /// Paket, Lizenz und Umfang, je eine Zeile, und zuletzt, wann die App
    /// selbst nach einem neuen Paket gesehen hat; leer, solange nichts
    /// geladen ist und nie nachgesehen wurde.
    #[must_use]
    pub fn detail_lines(&self) -> Vec<String> {
        let mut lines = self.origin_lines();
        lines.extend(self.feed.clone());
        lines
    }

    fn origin_lines(&self) -> Vec<String> {
        let Some(origin) = &self.origin else {
            return Vec::new();
        };
        let mut count = format!("{} geltende NOTAMs im Bestand", self.count);
        if self.rejected > 0 {
            let entries = if self.rejected == 1 {
                "Eintrag"
            } else {
                "Einträge"
            };
            count.push_str(&format!(", {} {entries} nicht lesbar", self.rejected));
        }
        vec![
            format!(
                "Paket {} {}, Lizenz {}",
                origin.region, origin.package, origin.license
            ),
            count,
        ]
    }
}

/// Warum ein NOTAM zu einem Flug oder Ort gehört.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NotamRelevance {
    /// Es nennt den Startplatz.
    Departure,
    /// Es nennt den Zielplatz.
    Destination,
    /// Es nennt einen anderen Flugplatz der Route.
    Aerodrome,
    /// Sein Gebiet liegt an der Route.
    EnRoute,
    /// Es gilt für ein Fluginformationsgebiet der Route, ohne umgrenztes
    /// Gebiet.
    Fir,
    /// Es gehört zu dem Ort oder Flugplatz, nach dem gefragt wurde.
    Local,
}

impl NotamRelevance {
    /// Feste Kennung, für die Oberfläche und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Departure => "departure",
            Self::Destination => "destination",
            Self::Aerodrome => "aerodrome",
            Self::EnRoute => "en-route",
            Self::Fir => "fir",
            Self::Local => "local",
        }
    }

    /// Überschrift der Gruppe.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Departure => "Startplatz",
            Self::Destination => "Zielplatz",
            Self::Aerodrome => "Flugplätze der Route",
            Self::EnRoute => "Entlang der Route",
            Self::Fir => "Gebietsweit",
            Self::Local => "Hier",
        }
    }
}

/// Ein NOTAM, wie die Oberfläche es zeigt: Klartext als Lesehilfe und
/// immer der Wortlaut.
#[derive(Debug, Clone, PartialEq)]
pub struct NotamView {
    /// Eindeutige Bezeichnung im Bestand: Stelle und Nummer.
    pub key: String,
    /// Nummer, etwa `D4126/26`.
    pub id: String,
    /// Herausgebende Stelle; leer, wenn die Quelle keine nennt.
    pub office: String,
    /// Der Q-Code, etwa `QRRCA`.
    pub code: String,
    /// Sachgebiet.
    pub category: Category,
    /// Der Q-Code in Worten.
    pub title: String,
    /// Feld A: Ortskennungen.
    pub locations: Vec<String>,
    /// Warum es zum Flug oder Ort gehört.
    pub relevance: NotamRelevance,
    /// Ob es ein Sperr- oder Beschränkungsgebiet meldet, das nicht
    /// aufgehoben ist.
    pub restricted: bool,
    /// Ob die Route durch sein Gebiet führt.
    pub crosses_route: bool,
    /// Abstand seines Gebiets zur Route oder zum Ort in Seemeilen.
    pub distance_nm: Option<f64>,
    /// Die Gültigkeit in Worten, in UTC.
    pub valid: String,
    /// Der Zeitplan im Wortlaut, wenn es einen gibt.
    pub schedule: Option<String>,
    /// Ob der Kern den Zeitplan versteht. `true` ohne Zeitplan.
    pub schedule_read: bool,
    /// Ob es im gefragten Zeitraum wirkt.
    pub activity: Activity,
    /// Die Höhengrenzen in Worten, wenn das NOTAM welche nennt.
    pub limits: Option<String>,
    /// Feld E im Wortlaut.
    pub text: String,
    /// Das ganze NOTAM im Wortlaut.
    pub raw: String,
    /// Ob es nur für Instrumentenflüge gilt.
    pub ifr_only: bool,
    /// Ob seine Untergrenze über der geplanten Flughöhe liegt.
    pub above_cruise: bool,
    /// Die Gebiete, die es nennt: der Name aus den Navigationsdaten, wo der
    /// Kern das Gebiet kennt, sonst die Kennung.
    pub areas: Vec<String>,
    /// Ein Ort, an dem die Karte das NOTAM zeigen kann.
    pub anchor: Option<LatLon>,
    /// Wann die Quelle das NOTAM zuletzt geändert hat.
    pub updated: Option<UnixTime>,
}

impl NotamView {
    /// Ob das NOTAM für einen Sichtflug in der geplanten Höhe und Zeit
    /// voraussichtlich nichts bedeutet. Es steht trotzdem in der Liste,
    /// nur hinten.
    #[must_use]
    pub fn minor(&self) -> bool {
        self.ifr_only || self.above_cruise || self.activity == Activity::OutsideSchedule
    }

    /// Wofür das NOTAM gilt: die Ortskennungen aus Feld A und die Gebiete,
    /// die es nennt. Leer, wenn es nichts davon nennt.
    #[must_use]
    pub fn place(&self) -> String {
        let mut place = self.locations.join(" ");
        if !self.areas.is_empty() {
            if !place.is_empty() {
                place.push_str("; ");
            }
            place.push_str(&self.areas.join(", "));
        }
        place
    }

    /// Gültigkeit und Zeitplan in einer Zeile.
    #[must_use]
    pub fn valid_line(&self) -> String {
        match &self.schedule {
            Some(schedule) => format!("Gültig {}, Zeitplan: {schedule}", self.valid),
            None => format!("Gültig {}", self.valid),
        }
    }

    /// Woher das NOTAM stammt und wie nah sein Gebiet liegt, in einer
    /// Zeile. Mit `with_group` steht vorn, warum es zum Flug gehört.
    #[must_use]
    pub fn origin_line(&self, with_group: bool) -> String {
        let mut parts = Vec::new();
        if with_group {
            parts.push(self.relevance.label().to_owned());
        }
        if !self.office.is_empty() {
            parts.push(format!("Stelle {}", self.office));
        }
        // Ein NOTAM zu einem Flugplatz der Route hat keinen Abstand zu ihr.
        let at_aerodrome = matches!(
            self.relevance,
            NotamRelevance::Departure | NotamRelevance::Destination | NotamRelevance::Aerodrome
        );
        if let Some(distance) = self.distance_nm.filter(|_| !at_aerodrome) {
            let subject = if self.relevance == NotamRelevance::Local {
                "Abstand"
            } else {
                "Abstand zur Route"
            };
            let distance = format!("{distance:.1}").replace('.', ",");
            parts.push(format!("{subject} {distance} NM"));
        }
        parts.join(", ")
    }

    /// Hinweise zur Einordnung, je einer pro Zeile.
    #[must_use]
    pub fn notes(&self) -> Vec<String> {
        let mut notes = Vec::new();
        if self.restricted && self.crosses_route {
            notes.push("Die Route führt durch das Gebiet".to_owned());
        }
        if self.ifr_only {
            notes.push("Gilt nur für Instrumentenflüge".to_owned());
        }
        if self.above_cruise {
            notes.push("Untergrenze über der geplanten Flughöhe".to_owned());
        }
        match self.activity {
            Activity::OutsideSchedule => {
                notes.push("Gilt, wirkt laut Zeitplan im Zeitfenster aber nicht".to_owned());
            }
            Activity::ActiveScheduleUnread => notes
                .push("Zeitplan nicht sicher gelesen: zählt für die ganze Gültigkeit".to_owned()),
            Activity::Active | Activity::NotValid => {}
        }
        notes
    }
}

/// Die NOTAMs zu einem Flug.
#[derive(Debug, Clone, PartialEq)]
pub struct FlightNotams {
    /// Stand des Bestands.
    pub status: NotamStatus,
    /// Beginn des geprüften Zeitfensters.
    pub from: UnixTime,
    /// Ende des geprüften Zeitfensters.
    pub until: UnixTime,
    /// Ob das Zeitfenster aus Abflugzeit und Navlog stammt. Sonst sind es
    /// die nächsten 24 Stunden.
    pub planned: bool,
    /// Die NOTAMs: zuerst, was zählt, dann, was voraussichtlich nichts
    /// bedeutet; darin nach Gruppe.
    pub notams: Vec<NotamView>,
}

impl FlightNotams {
    /// Das Zeitfenster in Worten.
    #[must_use]
    pub fn window_label(&self) -> String {
        let span = format!("{} bis {}", time_text(self.from), time_text(self.until));
        if self.planned {
            format!("Zeitfenster des Flugs: {span}")
        } else {
            format!("Ohne Abflugzeit geprüft für die nächsten 24 Stunden: {span}")
        }
    }

    /// Die NOTAMs in Gruppen, wie eine Liste sie zeigt: nach dem Grund,
    /// warum sie zum Flug gehören, und am Ende, was voraussichtlich nichts
    /// bedeutet ([`NOTAM_MINOR_LABEL`]). Leere Gruppen fehlen.
    #[must_use]
    pub fn groups(&self) -> Vec<NotamGroup<'_>> {
        let mut groups = Vec::new();
        for relevance in [
            NotamRelevance::Departure,
            NotamRelevance::Destination,
            NotamRelevance::Aerodrome,
            NotamRelevance::EnRoute,
            NotamRelevance::Fir,
        ] {
            let notams: Vec<&NotamView> = self
                .notams
                .iter()
                .filter(|notam| !notam.minor() && notam.relevance == relevance)
                .collect();
            if !notams.is_empty() {
                groups.push(NotamGroup {
                    label: relevance.label(),
                    minor: false,
                    notams,
                });
            }
        }
        let minor: Vec<&NotamView> = self.notams.iter().filter(|notam| notam.minor()).collect();
        if !minor.is_empty() {
            groups.push(NotamGroup {
                label: NOTAM_MINOR_LABEL,
                minor: true,
                notams: minor,
            });
        }
        groups
    }
}

/// Eine Gruppe in der Liste der NOTAMs zum Flug.
#[derive(Debug, Clone, PartialEq)]
pub struct NotamGroup<'a> {
    /// Überschrift.
    pub label: &'static str,
    /// Ob die Gruppe sammelt, was voraussichtlich nichts bedeutet. Ihre
    /// NOTAMs nennen dann selbst, warum sie zum Flug gehören.
    pub minor: bool,
    /// Die NOTAMs der Gruppe.
    pub notams: Vec<&'a NotamView>,
}

/// Was der Kern vom Flug wissen muss, um NOTAMs auszuwählen.
#[derive(Debug, Clone, Default)]
pub(crate) struct FlightQuery {
    /// Die Wegpunkte der Route.
    pub route: Vec<LatLon>,
    /// ICAO-Kennung des Startplatzes.
    pub departure: Option<String>,
    /// ICAO-Kennung des Zielplatzes.
    pub destination: Option<String>,
    /// ICAO-Kennungen der übrigen Flugplätze der Route.
    pub aerodromes: Vec<String>,
    /// Fluginformationsgebiete, durch die die Route führt. Leer heißt:
    /// nicht bekannt; dann zählt jedes.
    pub firs: Vec<String>,
    /// Namen der Lufträume, deren seitliche Grenze die Route kreuzt.
    pub crossed: Vec<String>,
    /// Geplante Flughöhe.
    pub cruise: Option<AltitudeAmsl>,
    /// Zeitfenster.
    pub from: Option<UnixTime>,
    /// Zeitfenster.
    pub until: Option<UnixTime>,
}

/// Ein NOTAM im Bestand mit dem, was der Kern daraus abgeleitet hat.
#[derive(Debug, Clone)]
struct Entry {
    sourced: SourcedNotam,
    /// Die Form aus dem Text, wenn er eine nennt.
    shape: Option<Shape>,
    /// Kennungen von Beschränkungs- und Gefahrengebieten im Text.
    designators: Vec<String>,
    /// Die Lufträume der Navigationsdaten zu diesen Kennungen.
    areas: Vec<Arc<Airspace>>,
}

/// Die NOTAMs im Kern.
#[derive(Debug, Clone, Default)]
pub struct NotamBook {
    origin: Option<NotamOrigin>,
    entries: Vec<Entry>,
    rejected: usize,
    problem: Option<String>,
    revision: u64,
}

/// Ob der Name eines Luftraums zu einer Kennung gehört: `ED-R95B OHRDRUF B`
/// und `ED-R37B_2 NORDHORN` gehören zu `ED-R95B` und `ED-R37B`, `ED-R95BA`
/// nicht.
#[must_use]
pub fn airspace_has_designator(name: &str, designator: &str) -> bool {
    name.strip_prefix(designator).is_some_and(|rest| {
        rest.chars()
            .next()
            .is_none_or(|next| !next.is_ascii_alphanumeric())
    })
}

/// Zeitpunkt als `14.12.2026 07:00 UTC`.
#[must_use]
pub fn time_text(time: UnixTime) -> String {
    let civil = time.civil();
    format!(
        "{:02}.{:02}.{:04} {:02}:{:02} UTC",
        civil.day, civil.month, civil.year, civil.hour, civil.minute
    )
}

/// Die Gültigkeit eines NOTAM in Worten.
#[must_use]
pub fn validity_text(notam: &Notam) -> String {
    let from = time_text(notam.validity.from);
    match notam.validity.until {
        ValidityEnd::At(end) => format!("{from} bis {}", time_text(end)),
        ValidityEnd::Estimated(end) => {
            format!("ab {from}, Ende geschätzt {}", time_text(end))
        }
        ValidityEnd::Permanent => format!("seit {from}, dauerhaft"),
        ValidityEnd::Unstated => format!("ab {from}, Ende nicht genannt"),
    }
}

/// Die Höhengrenzen eines NOTAM in Worten: die Felder F und G, sonst die
/// Flugflächen der Q-Zeile, wenn sie etwas eingrenzen.
#[must_use]
pub fn limits_text(notam: &Notam) -> Option<String> {
    let text = |limit: &ofd_notam::Limit| match limit.value {
        Some(value) => value.to_string(),
        None => limit.raw.clone(),
    };
    match (&notam.lower, &notam.upper) {
        (Some(lower), Some(upper)) => Some(format!("{} bis {}", text(lower), text(upper))),
        _ if notam.q.lower_fl == 0 && notam.q.upper_fl >= 999 => None,
        _ => Some(format!(
            "FL{:03} bis FL{:03} laut Q-Zeile",
            notam.q.lower_fl, notam.q.upper_fl
        )),
    }
}

/// Ungefähre Höhe einer Untergrenze in Fuß über dem Meer, für den
/// Vergleich mit der geplanten Flughöhe. Eine Höhe über Grund ergibt
/// keine: Der Kern kennt das Gelände unter dem NOTAM nicht.
fn lower_ft(notam: &Notam) -> Option<f64> {
    match notam.lower.as_ref().and_then(|limit| limit.value) {
        Some(VerticalLimit::Amsl(altitude)) => Some(altitude.as_ft()),
        Some(VerticalLimit::FlightLevel(level)) => Some(level.as_pressure_altitude_ft()),
        Some(VerticalLimit::Ground | VerticalLimit::Agl(_) | VerticalLimit::Unlimited) => None,
        // Ohne Feld F die Q-Zeile; sie ist auf volle Flugflächen abgerundet.
        None if notam.lower.is_none() && notam.q.lower_fl > 0 => {
            Some(f64::from(notam.q.lower_fl) * 100.0)
        }
        None => None,
    }
}

/// Ob ein NOTAM ein Sperr- oder Beschränkungsgebiet meldet, das nicht
/// aufgehoben oder abgeschaltet ist.
fn is_restriction(notam: &Notam) -> bool {
    let code = notam.q.code;
    ["RP", "RR", "RT"]
        .iter()
        .any(|subject| code.has_subject(subject))
        && !code.has_condition("CD")
        && !code.has_condition("CN")
}

/// Ob ein NOTAM nur einen Flugplatz betrifft, der eine eigene Kennung hat.
/// Plätze ohne Kennung stehen mit `EDXX` in Feld A; ihre NOTAMs findet man
/// nur über den Ort.
fn aerodrome_only(notam: &Notam) -> bool {
    let scope = notam.q.scope;
    scope.aerodrome
        && !scope.en_route
        && !scope.warning
        && !notam
            .locations
            .iter()
            .all(|location| location.ends_with("XX"))
}

/// Zugabe zum Radius der Q-Zeile beim Abgleich mit einem Luftraum. Der
/// Radius ist auf volle Seemeilen gerundet und der Mittelpunkt auf volle
/// Minuten.
const Q_AREA_MARGIN_NM: f64 = 2.0;

/// Ob ein Luftraum den Kreis der Q-Zeile berührt: Der Mittelpunkt liegt
/// im Luftraum, oder eine Ecke des Luftraums liegt im Kreis.
fn touches(area: &Airspace, center: LatLon, radius_nm: u16) -> bool {
    area.shape.volume().contains_lateral(center)
        || area.shape.corners().iter().any(|corner| {
            ofd_geo::distance(center, *corner)
                .is_ok_and(|distance| distance.as_nm() <= f64::from(radius_nm) + Q_AREA_MARGIN_NM)
        })
}

impl Entry {
    fn new(sourced: SourcedNotam) -> Self {
        Self {
            shape: shape_from_text(&sourced.notam.text),
            designators: area_designators(&sourced.notam.text),
            areas: Vec::new(),
            sourced,
        }
    }

    fn key(&self) -> String {
        format!("{} {}", self.sourced.office, self.sourced.notam.id)
            .trim()
            .to_owned()
    }

    /// Das Gebiet für die Frage „wie nah“: die Form aus dem Text, sonst der
    /// Kreis der Q-Zeile. `None`, wenn das NOTAM kein umgrenztes Gebiet hat.
    fn footprint(&self) -> Option<Shape> {
        if let Some(shape) = &self.shape {
            return Some(shape.clone());
        }
        let (center, radius) = self.sourced.notam.q.bounded_area()?;
        Some(Shape::Circle {
            center,
            radius: Distance::from_nm(f64::from(radius)).ok()?,
        })
    }

    /// Ob das NOTAM nur den groben Kreis der Q-Zeile hat und dieser so
    /// groß ist, dass er für ein ganzes Gebiet steht.
    fn is_wide(&self) -> bool {
        self.shape.is_none()
            && self.areas.is_empty()
            && self
                .sourced
                .notam
                .q
                .bounded_area()
                .is_some_and(|(_, radius)| radius > NOTAM_WIDE_Q_RADIUS_NM)
    }

    /// Abstand zum nächsten der Punkte in Seemeilen. Liegt ein Punkt in
    /// einem der bekannten Lufträume des NOTAM, ist der Abstand null.
    fn distance_nm(&self, points: &[LatLon]) -> Option<f64> {
        let in_area = self.areas.iter().any(|area| {
            points
                .iter()
                .any(|point| area.shape.volume().contains_lateral(*point))
        });
        if in_area {
            return Some(0.0);
        }
        let footprint = self.footprint()?;
        points
            .iter()
            .map(|point| footprint.distance_nm(*point))
            .min_by(f64::total_cmp)
    }

    fn view(&self, relevance: NotamRelevance, activity: Activity) -> NotamView {
        let notam = &self.sourced.notam;
        let areas = self
            .designators
            .iter()
            .map(|designator| {
                self.areas
                    .iter()
                    .find(|area| airspace_has_designator(&area.name, designator))
                    .map_or_else(|| designator.clone(), |area| area.name.clone())
            })
            .collect();
        let anchor = self
            .areas
            .first()
            .and_then(|area| area.shape.corners().first().copied())
            .or_else(|| self.shape.as_ref().and_then(Shape::anchor))
            .or(notam.q.bounded_area().map(|(center, _)| center));
        NotamView {
            key: self.key(),
            id: notam.id.to_string(),
            office: self.sourced.office.clone(),
            code: notam.q.code.to_string(),
            category: notam.q.code.category(),
            title: notam.q.code.plain(),
            locations: notam.locations.clone(),
            relevance,
            restricted: is_restriction(notam),
            crosses_route: false,
            distance_nm: None,
            valid: validity_text(notam),
            schedule: notam
                .schedule
                .as_ref()
                .map(|schedule| schedule.raw().to_owned()),
            schedule_read: notam
                .schedule
                .as_ref()
                .is_none_or(|schedule| schedule.is_read() && !schedule.is_approximate()),
            activity,
            limits: limits_text(notam),
            text: notam.text.clone(),
            raw: notam.raw.clone(),
            ifr_only: notam.q.traffic.ifr_only(),
            above_cruise: false,
            areas,
            anchor,
            updated: self.sourced.updated,
        }
    }
}

/// Stützstellen entlang einer Route, alle [`ROUTE_SAMPLE_NM`].
fn route_samples(route: &[LatLon]) -> Vec<LatLon> {
    let mut samples = Vec::new();
    if let [only] = route {
        samples.push(*only);
    }
    for pair in route.windows(2) {
        let [from, to] = pair else { continue };
        samples.push(*from);
        let Ok(line) = ofd_geo::inverse(*from, *to) else {
            continue;
        };
        let mut along = ROUTE_SAMPLE_NM;
        while along < line.distance.as_nm() {
            if let Some(position) = Distance::from_nm(along)
                .ok()
                .and_then(|step| ofd_geo::direct(*from, line.initial_course, step).ok())
            {
                samples.push(position);
            }
            along += ROUTE_SAMPLE_NM;
        }
        samples.push(*to);
    }
    samples
}

impl NotamBook {
    /// Ersetzt den Bestand durch die NOTAMs einer geprüften Datei.
    /// `package` ist die Version des Pakets, `license` die Lizenz aus
    /// seinem Manifest.
    pub fn load(&mut self, file: &NotamFile, package: &str, license: &str) {
        let set = file.read();
        self.origin = Some(NotamOrigin {
            source: file.source.clone(),
            region: file.region.clone(),
            fetched: file.fetched_at(),
            package: package.to_owned(),
            license: license.to_owned(),
        });
        self.rejected = set.rejected.len();
        self.entries = set.notams.into_iter().map(Entry::new).collect();
        self.problem = None;
        self.revision = self.revision.wrapping_add(1);
    }

    /// Vermerkt, warum das Laden scheiterte. Ein schon geladener Bestand
    /// bleibt; er nennt weiter sein Alter.
    pub fn note_problem(&mut self, problem: Option<String>) {
        if self.problem != problem {
            self.problem = problem;
            self.revision = self.revision.wrapping_add(1);
        }
    }

    /// Zählt mit jeder Änderung des Bestands hoch.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Version des Pakets, aus dem die geladenen NOTAMs stammen.
    #[must_use]
    pub fn package(&self) -> Option<&str> {
        self.origin.as_ref().map(|origin| origin.package.as_str())
    }

    /// Zeitpunkt des Abrufs der geladenen NOTAMs.
    #[must_use]
    pub fn fetched(&self) -> Option<UnixTime> {
        self.origin.as_ref().map(|origin| origin.fetched)
    }

    /// Sucht zu den Kennungen in den NOTAMs die Lufträume der
    /// Navigationsdaten. `named` liefert die Lufträume, deren Name mit
    /// einer Kennung beginnt.
    ///
    /// Ein Luftraum zählt nur, wenn er zum Ort des NOTAM passt: Nennt die
    /// Q-Zeile ein umgrenztes Gebiet, muss der Luftraum es berühren. So
    /// wird aus einer gleichen Kennung an anderer Stelle kein Treffer.
    pub(crate) fn resolve_areas(&mut self, named: impl Fn(&str) -> Vec<Arc<Airspace>>) {
        for entry in &mut self.entries {
            entry.areas.clear();
            let place = entry.sourced.notam.q.bounded_area();
            for designator in &entry.designators {
                for area in named(designator) {
                    if airspace_has_designator(&area.name, designator)
                        && place.is_none_or(|(center, radius)| touches(&area, center, radius))
                        && !entry.areas.iter().any(|known| Arc::ptr_eq(known, &area))
                    {
                        entry.areas.push(area);
                    }
                }
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }

    /// Stand des Bestands.
    #[must_use]
    pub fn status(&self, now: UnixTime) -> NotamStatus {
        let age = self
            .origin
            .as_ref()
            .map(|origin| origin.fetched.age_at(now));
        NotamStatus {
            origin: self.origin.clone(),
            age,
            stale: age.is_some_and(|age| age > NOTAM_STALE_AFTER),
            count: self.entries.len(),
            rejected: self.rejected,
            problem: self.problem.clone(),
            feed: None,
            fetches: false,
        }
    }

    /// Die NOTAMs zu einem Flug, siehe die Beschreibung des Moduls.
    pub(crate) fn for_flight(&self, query: &FlightQuery, now: UnixTime) -> FlightNotams {
        let planned = query.from.is_some() && query.until.is_some();
        let margin = i64::try_from(NOTAM_WINDOW_MARGIN.as_secs()).unwrap_or(0);
        let open = i64::try_from(NOTAM_WINDOW_WITHOUT_DEPARTURE.as_secs()).unwrap_or(0);
        let (from, until) = match (query.from, query.until) {
            (Some(from), Some(until)) => (from.plus_seconds(-margin), until.plus_seconds(margin)),
            _ => (now, now.plus_seconds(open)),
        };
        let samples = route_samples(&query.route);
        let names = |code: &Option<String>, notam: &Notam| {
            code.as_ref()
                .is_some_and(|code| notam.locations.iter().any(|location| location == code))
        };

        let mut notams = Vec::new();
        for entry in &self.entries {
            let notam = &entry.sourced.notam;
            let activity = notam.activity(from, until);
            if activity == Activity::NotValid {
                continue;
            }
            let near = || entry.distance_nm(&samples);
            let crossed_by_name = entry.designators.iter().any(|designator| {
                query
                    .crossed
                    .iter()
                    .any(|name| airspace_has_designator(name, designator))
            });
            let (relevance, distance) = if names(&query.departure, notam) {
                (NotamRelevance::Departure, near())
            } else if names(&query.destination, notam) {
                (NotamRelevance::Destination, near())
            } else if notam
                .locations
                .iter()
                .any(|location| query.aerodromes.contains(location))
            {
                (NotamRelevance::Aerodrome, near())
            } else if aerodrome_only(notam) {
                continue;
            } else if crossed_by_name {
                (NotamRelevance::EnRoute, Some(0.0))
            } else if entry.footprint().is_some() || !entry.areas.is_empty() {
                match near() {
                    // Ein sehr großer Kreis der Q-Zeile nennt keinen Ort an
                    // der Route: gebietsweit, ohne Abstand.
                    Some(distance) if distance <= NOTAM_ROUTE_CORRIDOR_NM && entry.is_wide() => {
                        (NotamRelevance::Fir, None)
                    }
                    Some(distance) if distance <= NOTAM_ROUTE_CORRIDOR_NM => {
                        (NotamRelevance::EnRoute, Some(distance))
                    }
                    _ => continue,
                }
            } else if query.firs.is_empty()
                || notam
                    .locations
                    .iter()
                    .chain(std::iter::once(&notam.q.fir))
                    .any(|fir| query.firs.contains(fir))
            {
                (NotamRelevance::Fir, None)
            } else {
                continue;
            };
            let mut view = entry.view(relevance, activity);
            view.distance_nm = distance;
            // Durchflogen ist ein Gebiet nur, wenn seine Grenze bekannt ist:
            // aus dem Text oder aus den Navigationsdaten. Der Kreis der
            // Q-Zeile ist dafür zu grob.
            let has_outline = matches!(entry.shape, Some(Shape::Circle { .. } | Shape::Polygon(_)))
                || !entry.areas.is_empty();
            view.crosses_route = crossed_by_name
                || (has_outline && distance.is_some_and(|distance| distance <= CROSSING_NM));
            view.above_cruise = match (query.cruise, lower_ft(notam)) {
                (Some(cruise), Some(lower)) => lower > cruise.as_ft() + NOTAM_ABOVE_CRUISE_FT,
                _ => false,
            };
            notams.push(view);
        }
        notams.sort_by(|a, b| {
            a.minor()
                .cmp(&b.minor())
                .then(a.relevance.cmp(&b.relevance))
                .then(b.restricted.cmp(&a.restricted))
                .then(b.crosses_route.cmp(&a.crosses_route))
                .then(
                    a.distance_nm
                        .unwrap_or(f64::INFINITY)
                        .total_cmp(&b.distance_nm.unwrap_or(f64::INFINITY)),
                )
                .then(a.key.cmp(&b.key))
        });
        FlightNotams {
            status: self.status(now),
            from,
            until,
            planned,
            notams,
        }
    }

    /// Die NOTAMs, die einen Flugplatz nennen und in den nächsten 24
    /// Stunden gelten.
    #[must_use]
    pub fn for_airport(&self, icao: &str, now: UnixTime) -> Vec<NotamView> {
        let until =
            now.plus_seconds(i64::try_from(NOTAM_WINDOW_WITHOUT_DEPARTURE.as_secs()).unwrap_or(0));
        let mut views: Vec<NotamView> = self
            .entries
            .iter()
            .filter(|entry| {
                entry
                    .sourced
                    .notam
                    .locations
                    .iter()
                    .any(|location| location == icao)
            })
            .filter_map(|entry| {
                let activity = entry.sourced.notam.activity(now, until);
                (activity != Activity::NotValid)
                    .then(|| entry.view(NotamRelevance::Local, activity))
            })
            .collect();
        views.sort_by(|a, b| {
            a.minor()
                .cmp(&b.minor())
                .then(a.category.code().cmp(b.category.code()))
                .then(a.key.cmp(&b.key))
        });
        views
    }

    /// Die NOTAMs, deren Gebiet an einem Ort liegt und die in den nächsten
    /// 24 Stunden gelten, das nächste zuerst. NOTAMs, die nur einen
    /// Flugplatz betreffen, stehen beim Flugplatz und nicht hier; NOTAMs
    /// für ein ganzes Gebiet stehen bei den NOTAMs zum Flug.
    #[must_use]
    pub fn at(&self, position: LatLon, radius: Distance, now: UnixTime) -> Vec<NotamView> {
        let until =
            now.plus_seconds(i64::try_from(NOTAM_WINDOW_WITHOUT_DEPARTURE.as_secs()).unwrap_or(0));
        let reach = radius.as_nm();
        let mut views: Vec<NotamView> = self
            .entries
            .iter()
            .filter(|entry| !aerodrome_only(&entry.sourced.notam) && !entry.is_wide())
            .filter_map(|entry| {
                let distance = entry.distance_nm(&[position])?;
                if distance > reach {
                    return None;
                }
                let activity = entry.sourced.notam.activity(now, until);
                if activity == Activity::NotValid {
                    return None;
                }
                let mut view = entry.view(NotamRelevance::Local, activity);
                view.distance_nm = Some(distance);
                Some(view)
            })
            .collect();
        views.sort_by(|a, b| {
            a.distance_nm
                .unwrap_or(f64::INFINITY)
                .total_cmp(&b.distance_nm.unwrap_or(f64::INFINITY))
                .then(a.key.cmp(&b.key))
        });
        views.truncate(MAX_AT_PLACE);
        views
    }

    /// Die Gebiete und Punkte der NOTAMs als GeoJSON für die Karte: was in
    /// den nächsten 24 Stunden gilt und ein umgrenztes Gebiet hat.
    ///
    /// Eigenschaften je Objekt: `shape` (`area` für eine Grenze aus dem
    /// Text oder den Navigationsdaten, `circle` für den groben Kreis der
    /// Q-Zeile, `point`), `key`, `id`, `category`, `restricted`, `active`
    /// (wirkt jetzt) und `ifr` (nur für Instrumentenflüge).
    #[must_use]
    pub fn geojson(&self, now: UnixTime) -> String {
        let until =
            now.plus_seconds(i64::try_from(NOTAM_WINDOW_WITHOUT_DEPARTURE.as_secs()).unwrap_or(0));
        let ring = |corners: &[LatLon]| -> Option<serde_json::Value> {
            let first = corners.first()?;
            let mut ring: Vec<[f64; 2]> = corners
                .iter()
                .map(|corner| [corner.lon(), corner.lat()])
                .collect();
            ring.push([first.lon(), first.lat()]);
            Some(json!({ "type": "Polygon", "coordinates": [ring] }))
        };
        let point = |position: LatLon| json!({ "type": "Point", "coordinates": [position.lon(), position.lat()] });
        let mut features = Vec::new();
        for entry in &self.entries {
            let notam = &entry.sourced.notam;
            if notam.activity(now, until) == Activity::NotValid {
                continue;
            }
            let properties = |shape: &str| {
                json!({
                    "shape": shape,
                    "key": entry.key(),
                    "id": notam.id.to_string(),
                    "category": notam.q.code.category().code(),
                    "restricted": is_restriction(notam),
                    "active": notam.activity_at(now).counts(),
                    "ifr": notam.q.traffic.ifr_only(),
                })
            };
            let mut push = |geometry: Option<serde_json::Value>, shape: &str| {
                if let Some(geometry) = geometry {
                    features.push(json!({
                        "type": "Feature",
                        "geometry": geometry,
                        "properties": properties(shape),
                    }));
                }
            };
            if !entry.areas.is_empty() {
                for area in &entry.areas {
                    push(ring(area.shape.corners()), "area");
                }
                continue;
            }
            match &entry.shape {
                Some(shape @ (Shape::Circle { .. } | Shape::Polygon(_))) => {
                    push(
                        shape.outline().ok().and_then(|outline| ring(&outline)),
                        "area",
                    );
                }
                Some(Shape::Points(points)) => {
                    for position in points {
                        push(Some(point(*position)), "point");
                    }
                }
                None => {
                    if aerodrome_only(notam) {
                        continue;
                    }
                    let Some((center, radius)) = notam.q.bounded_area() else {
                        continue;
                    };
                    // Ein Hindernis ohne Koordinate im Text ist ein Punkt,
                    // kein Gebiet.
                    if notam.q.code.category() == Category::Obstacle {
                        push(Some(point(center)), "point");
                    } else if radius <= NOTAM_WIDE_Q_RADIUS_NM {
                        let circle = Distance::from_nm(f64::from(radius))
                            .ok()
                            .map(|radius| Shape::Circle { center, radius });
                        push(
                            circle
                                .and_then(|circle| circle.outline().ok())
                                .and_then(|outline| ring(&outline)),
                            "circle",
                        );
                    }
                }
            }
        }
        json!({ "type": "FeatureCollection", "features": features }).to_string()
    }
}
