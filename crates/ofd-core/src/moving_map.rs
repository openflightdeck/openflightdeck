//! Was die Karte im Flug zeigt: eigene Position, Ausrichtung, Datenstand
//! und die Auskunft „Was ist hier“.
//!
//! Die Oberfläche fragt diesen Stand in festem Takt ab und zeichnet ihn. Sie
//! entscheidet nichts selbst: ob die Position noch gilt, wohin die Karte
//! zeigt und was an einem Ort liegt, steht hier.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use ofd_alerts::AlertLevel;
use ofd_flight::{FuelVolume, LossReason, PositionFix, PositionState, SpeedUnit};
use ofd_geo::{LatLon, MagneticModel, VerticalLimit};
use ofd_navdata::{Airport, Airspace, CalendarDate, PackageSource, UtcTime};
use ofd_units::{AltitudeAmsl, Distance, MagneticCourse, Qnh, Speed, TrueCourse};
use serde_json::json;

use crate::alerting::{AlertDisplay, AlertMonitoring};
use crate::flight_data::{FlightDataField, QnhLine};
use crate::focus::MapFocus;
use crate::layers::LayerDisplay;
use crate::library::{Library, PackageKind};
use crate::mapstyle::label_text;
use crate::menu::Menu;
use crate::messages::Message;
use crate::next_zone::NextZone;
use crate::pages::PageFrame;
use crate::phase::PhaseStatus;
use crate::plan::{PlannedWaypoint, WaypointKind};
use crate::plan_page::{PlanPlace, PlanView};
use crate::points::NamedPoint;
use crate::route_changes::RouteChanges;
use crate::sheets::SheetFrame;
use crate::sim::SimulationDisplay;
use crate::sources::SourceLine;
use crate::state::DataStatus;
use crate::time::{Clock, days_between, german_date};
use crate::traffic::TrafficStatus;
use crate::weather::QnhSource;

/// Wie die Karte ausgerichtet ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Orientation {
    /// Der Kurs über Grund zeigt nach oben.
    #[default]
    TrackUp,
    /// Norden ist oben.
    NorthUp,
}

/// Farbschema der Anzeige.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Theme {
    /// Helle Karte für den Tag.
    #[default]
    Day,
    /// Dunkle Karte für die Nacht.
    Night,
}

/// Unter dieser Geschwindigkeit gilt der Kurs über Grund als unzuverlässig:
/// Die Karte dreht sich dann nicht mit, und die Position wird nicht
/// hochgerechnet.
pub const MIN_TRACK_SPEED_KT: f64 = 5.0;

/// Ab dieser Unsicherheit weist die Anzeige auf eine ungenaue Position hin.
pub const POOR_ACCURACY_M: f64 = 100.0;

/// Älter als so viele Tage gelten Navigationsdaten und Luftfahrtlayer als
/// veraltet: ein AIRAC-Zyklus.
pub const OUTDATED_AFTER_DAYS: i64 = 28;

/// So lange zeigt die Karte nach dem Verlust der Position noch eine Marke am
/// Ort des letzten Fixes. Danach sagt der Ort nichts mehr darüber, wo das
/// Flugzeug ist.
pub const LAST_KNOWN_MAX_AGE: Duration = Duration::from_secs(300);

/// Größter Umkreis, in dem „Was ist hier“ Flugplätze sucht.
pub const MAX_INSPECT_RADIUS_M: f64 = 20_000.0;
/// Kleinster Umkreis, in dem „Was ist hier“ Flugplätze sucht.
pub const MIN_INSPECT_RADIUS_M: f64 = 200.0;
/// Mehr Flugplätze nennt „Was ist hier“ nicht.
pub const MAX_INSPECT_AIRPORTS: usize = 5;

/// Die eigene Position, wie die Karte sie zeigt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ownship {
    /// Ort des Symbols. Zwischen zwei Fixen wird er mit Kurs und
    /// Geschwindigkeit des letzten Fixes hochgerechnet, damit sich die Karte
    /// gleichmäßig bewegt.
    pub position: LatLon,
    /// Kurs über Grund, wenn der Empfänger ihn nennt und das Flugzeug sich
    /// schnell genug bewegt.
    pub track: Option<TrueCourse>,
    /// Derselbe Kurs missweisend, wenn sich die Missweisung bestimmen lässt.
    pub magnetic_track: Option<MagneticCourse>,
    /// Geschwindigkeit über Grund.
    pub ground_speed: Option<Speed>,
    /// Höhe aus dem Satellitenempfänger; keine barometrische Höhe.
    pub gnss_altitude: Option<AltitudeAmsl>,
    /// Waagerechte Unsicherheit laut Empfänger.
    pub accuracy: Distance,
    /// Ob die Unsicherheit über [`POOR_ACCURACY_M`] liegt.
    pub poor_accuracy: bool,
    /// Alter des letzten Fixes.
    pub fix_age: Duration,
    /// Ob die Position aus der Simulation stammt und nicht vom Empfänger.
    pub simulated: bool,
}

/// Warum die Karte keine eigene Position zeigt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PositionNotice {
    /// Seit dem Start kam noch kein Fix.
    Waiting,
    /// Seit zu langer Zeit kam kein Fix mehr.
    Lost,
    /// Der Empfänger kann keine Position liefern, etwa weil die Ortung nicht
    /// erlaubt ist.
    Unavailable,
}

impl fmt::Display for PositionNotice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Waiting => "Warte auf Position",
            Self::Lost => "Keine Position",
            Self::Unavailable => "Keine Position: Ortung nicht verfügbar",
        })
    }
}

/// Ein Paket in der Übersicht des Datenstands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataLine {
    /// Art des Pakets.
    pub kind: PackageKind,
    /// Region in Großbuchstaben, z.B. `DE`.
    pub region: String,
    /// Version des Pakets.
    pub version: String,
    /// Quellen mit Datenstand, Lizenz und Namensnennung.
    pub sources: Vec<PackageSource>,
    /// Ältester Datenstand unter den Quellen.
    pub as_of: Option<CalendarDate>,
    /// Alter dieses Datenstands in Tagen.
    pub age_days: Option<i64>,
    /// Ob das Paket als veraltet gilt. Nur Navigationsdaten und
    /// Luftfahrtlayer können veralten.
    pub outdated: bool,
    /// Ob jede Datei des Pakets in dieser Sitzung mit Prüfsumme geprüft ist.
    pub fully_checked: bool,
}

/// Ein Hinweis zu den Daten, der auf der Karte stehen muss.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataNotice {
    /// Ein Paket, ohne das die Karte nicht vollständig ist, fehlt.
    Missing(PackageKind),
    /// Navigationsdaten und Luftfahrtlayer haben verschiedene Stände. Was
    /// die Karte zeichnet, ist dann nicht das, womit der Kern rechnet.
    LayerMismatch {
        /// Version der Navigationsdaten.
        navdata: String,
        /// Version des Luftfahrtlayers.
        layer: String,
    },
    /// Ein Paket ist älter als [`OUTDATED_AFTER_DAYS`].
    Outdated {
        /// Art des Pakets.
        kind: PackageKind,
        /// Alter in Tagen.
        age_days: i64,
    },
    /// Ein Ordner in der Ablage besteht die Paketprüfung nicht und wird
    /// nicht benutzt.
    Rejected {
        /// Name des Ordners.
        name: String,
        /// Der Grund in Klartext.
        reason: String,
    },
}

impl fmt::Display for DataNotice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing(kind) => write!(f, "{kind} nicht geladen"),
            Self::LayerMismatch { navdata, layer } => write!(
                f,
                "Luftfahrtlayer ({layer}) und Navigationsdaten ({navdata}) haben verschiedene Stände"
            ),
            Self::Outdated { kind, age_days } => {
                write!(f, "{kind} sind {age_days} Tage alt")
            }
            Self::Rejected { name, reason } => {
                write!(f, "Paket {name} wird nicht benutzt: {reason}")
            }
        }
    }
}

/// Datenstand aller Pakete, die die Karte benutzt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DataSummary {
    /// Die benutzten Pakete, eines je Art.
    pub packages: Vec<DataLine>,
    /// Hinweise, die sichtbar sein müssen.
    pub notices: Vec<DataNotice>,
}

/// Was dasteht, solange keine Luftfahrtdaten geladen sind.
const NO_AERO_DATA: &str = "Keine Luftfahrtdaten geladen";

/// Pakete, ohne die die Karte nicht vollständig ist.
const NEEDED_FOR_MAP: [PackageKind; 3] = [
    PackageKind::BaseMap,
    PackageKind::AeroLayer,
    PackageKind::Navdata,
];

impl DataSummary {
    /// Stellt den Datenstand der Ablage zum Tag `today` zusammen.
    #[must_use]
    pub fn of(library: &Library, today: CalendarDate) -> Self {
        let mut packages = Vec::new();
        let mut notices = Vec::new();
        for kind in PackageKind::ALL {
            let Some(package) = library.current(kind) else {
                if NEEDED_FOR_MAP.contains(&kind) {
                    notices.push(DataNotice::Missing(kind));
                }
                continue;
            };
            let as_of = package.manifest.oldest_data();
            let age_days = as_of.map(|as_of| days_between(as_of, today));
            let can_expire = matches!(kind, PackageKind::Navdata | PackageKind::AeroLayer);
            let outdated = can_expire && age_days.is_some_and(|days| days > OUTDATED_AFTER_DAYS);
            if let (true, Some(age_days)) = (outdated, age_days) {
                notices.push(DataNotice::Outdated { kind, age_days });
            }
            packages.push(DataLine {
                kind,
                region: package.manifest.region.clone(),
                version: package.id.version.clone(),
                sources: package.manifest.sources.clone(),
                as_of,
                age_days,
                outdated,
                fully_checked: package.fully_checked,
            });
        }
        if let (Some(navdata), Some(layer)) = (
            library.current(PackageKind::Navdata),
            library.current(PackageKind::AeroLayer),
        ) && (navdata.id.version != layer.id.version || navdata.id.region != layer.id.region)
        {
            notices.push(DataNotice::LayerMismatch {
                navdata: navdata.id.version.clone(),
                layer: layer.id.version.clone(),
            });
        }
        for rejected in library.rejected() {
            notices.push(DataNotice::Rejected {
                name: rejected.name.clone(),
                reason: rejected.reason.to_string(),
            });
        }
        Self { packages, notices }
    }

    /// Quelle und Stand der Luftfahrtdaten mit dem Wort davor, was es ist:
    /// `Luftfahrtdaten: openAIP, Stand 28.11.2026 (2 Tage alt)`. So steht
    /// es im CLI und im Briefing.
    #[must_use]
    pub fn map_label(&self) -> String {
        match self.source_and_age() {
            Some(text) => format!("Luftfahrtdaten: {text}"),
            None => NO_AERO_DATA.to_owned(),
        }
    }

    /// Quelle und Stand der Luftfahrtdaten, wie sie dauerhaft unten links
    /// auf der Karte stehen (UX-009): `openAIP, Stand 28.11.2026 (2 Tage
    /// alt)`. Ohne Daten steht da, dass keine geladen sind.
    #[must_use]
    pub fn source_text(&self) -> String {
        self.source_and_age()
            .unwrap_or_else(|| NO_AERO_DATA.to_owned())
    }

    /// Namen der Quellen, Stand und Alter; `None` ohne Luftfahrtdaten.
    fn source_and_age(&self) -> Option<String> {
        let line = self
            .packages
            .iter()
            .find(|line| line.kind == PackageKind::Navdata)
            .or_else(|| {
                self.packages
                    .iter()
                    .find(|line| line.kind == PackageKind::AeroLayer)
            })?;
        let names: Vec<&str> = line.sources.iter().map(|s| s.name.as_str()).collect();
        let mut text = names.join(", ");
        if let Some(as_of) = line.as_of {
            text.push_str(&format!(", Stand {}", german_date(as_of)));
        }
        match line.age_days {
            Some(0) => text.push_str(" (von heute)"),
            Some(1) => text.push_str(" (1 Tag alt)"),
            Some(days) if days > 1 => text.push_str(&format!(" ({days} Tage alt)")),
            _ => {}
        }
        Some(text)
    }

    /// Die Namensnennungen, die dauerhaft auf der Karte stehen, ohne
    /// Wiederholungen. Kurze Vermerke der Quelle stehen wörtlich da, lange
    /// mit dem Namen der Quelle; der volle Wortlaut gehört in die Credits.
    #[must_use]
    pub fn map_credits(&self) -> Vec<String> {
        let mut credits: Vec<String> = Vec::new();
        for line in &self.packages {
            for source in &line.sources {
                let short = source.attribution.trim();
                let credit = if short.starts_with('©') && short.chars().count() <= 40 {
                    short.to_owned()
                } else {
                    source.name.clone()
                };
                if !credits.contains(&credit) {
                    credits.push(credit);
                }
            }
        }
        credits
    }
}

/// Der Stand, den die Oberfläche in jedem Takt zeichnet.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayState {
    /// Die eigene Position. `None` heißt: kein Flugzeugsymbol.
    pub ownship: Option<Ownship>,
    /// Hinweis, warum es keine Position gibt. Genau dann gesetzt, wenn
    /// `ownship` fehlt.
    pub position_notice: Option<PositionNotice>,
    /// Alter des letzten Fixes, wenn die Position verloren ist und es je
    /// einen Fix gab. Die Anzeige nennt es im Hinweis, damit der Pilot
    /// sieht, ob der Empfänger selten oder gar nicht mehr liefert.
    pub last_fix_age: Option<Duration>,
    /// Ort des letzten Fixes, solange die Position verloren und der Fix
    /// jünger als [`LAST_KNOWN_MAX_AGE`] ist. Die Karte zeigt dort eine
    /// Marke, die sich vom Flugzeugsymbol deutlich unterscheidet: Sie sagt,
    /// wo das Flugzeug zuletzt war, nicht wo es ist.
    pub last_known: Option<LatLon>,
    /// Ausrichtung der Karte.
    pub orientation: Orientation,
    /// Richtung, die auf der Karte oben ist. Bei Norden oben immer Nord; bei
    /// Kurs oben der letzte verlässliche Kurs über Grund.
    pub map_bearing: TrueCourse,
    /// Ob die Karte der eigenen Position folgt.
    pub follow: bool,
    /// Das Farbschema, das gilt. Bei der Wahl „Automatisch“ richtet es sich
    /// nach dem Stand der Sonne am Ort des Flugzeugs (UX-006); die Wahl
    /// selbst steht in `layers`.
    pub theme: Theme,
    /// Ob die Simulation läuft.
    pub simulating: bool,
    /// Die Simulation, solange sie läuft oder angehalten ist (UX-040): Die
    /// Oberfläche zieht dann einen Rahmen um den ganzen Bildschirm, mit
    /// diesem Wort, über allem anderen.
    pub simulation: Option<SimulationDisplay>,
    /// Datenstand und Hinweise zu den Daten.
    pub data: DataSummary,
    /// Der Ort der letzten Auskunft „Was ist hier“, solange sie offen ist.
    pub inspected: Option<LatLon>,
    /// Die Route, sobald sie mindestens zwei Wegpunkte hat.
    pub route: Option<RouteDisplay>,
    /// Die Luftraumwarnungen: nicht bestätigte zuerst, die höchste Stufe
    /// und der früheste Eintritt vorn. Leer, wenn nicht überwacht wird.
    pub alerts: Vec<AlertDisplay>,
    /// Ob die Lufträume voraus gerade überwacht werden.
    pub alert_monitoring: AlertMonitoring,
    /// Zählt, wie oft bisher ein Warnton fällig wurde. Die Oberfläche
    /// spielt einen Ton, wenn sich der Wert ändert.
    pub alert_sounds: u64,
    /// Das QNH, mit dem gerechnet wird: die Eingabe des Piloten, ohne sie
    /// das der nächsten Wetterstation (WX-008). Woher es stammt, sagt
    /// `qnh_source`.
    pub qnh: Option<Qnh>,
    /// Der Bereich der App, was er zeigt, und der Flug mit seinen Zeiten.
    pub phase: PhaseStatus,
    /// Die Zeile „Nächste Zone“: der nächste Luftraum auf dem Kurs, in dem
    /// etwas zu tun ist, sonst der FIS-Sektor. `None` ohne gültige Position
    /// und ohne Navigationsdaten.
    pub next_zone: Option<NextZone>,
    /// Kraftstoff im Flug (FUEL-002): bis wann er reicht und ab wann die
    /// Reserve angegriffen wird. `None` vor dem Abheben, ohne Angabe zum
    /// Kraftstoff an Bord und ohne Verbrauch.
    pub fuel: Option<FuelInFlight>,
    /// Die Einheit, in der Geschwindigkeiten zum offenen Flug stehen
    /// (ACFT-005).
    pub speed_unit: SpeedUnit,
    /// Was eine angetippte Zeile auf der Karte hervorhebt (PLN-009).
    pub focus: Option<MapFocus>,
    /// GeoJSON für die Karte: die Route mit ihren Wegpunkten, die Grenzen
    /// der Lufträume, vor denen gewarnt wird, das Flugzeugsymbol, die Marke
    /// der letzten bekannten Position und die Marke am Ort der Auskunft.
    /// Ohne gültige Position enthält es kein Flugzeugsymbol.
    pub overlay_geojson: String,
    /// Woher das QNH stammt, mit dem gerechnet wird (WX-008): vom Piloten
    /// oder aus dem METAR einer Station, dann mit Station, Entfernung und
    /// Alter. `None` ohne QNH.
    pub qnh_source: Option<QnhSource>,
    /// Dasselbe QNH in Worten, wie es im Navlog im Flug steht (UX-002):
    /// Wert und Herkunft, ohne QNH der Satz dazu.
    pub qnh_line: QnhLine,
    /// Ändert sich, wann immer sich das Bild der Wetterstationen geändert
    /// haben kann: Dann holt die Oberfläche das GeoJSON der Stationen neu
    /// (WX-007).
    pub weather_stamp: u64,
    /// Ändert sich, wann immer sich das Bild der NOTAMs auf der Karte
    /// geändert haben kann: Dann holt die Oberfläche ihr GeoJSON neu
    /// (NTM-003).
    pub notam_stamp: u64,
    /// Das Niederschlagsradar, wenn es eingeschaltet ist (WX-011).
    pub radar: Option<RadarDisplay>,
    /// Der Verkehrsempfänger (TRF-005); `None`, solange nie etwas von einem
    /// kam.
    pub traffic: Option<TrafficStatus>,
    /// Die Ebenen (UX-004): die Kacheln dieses Bereichs und was von der
    /// Anzeige zu sehen ist.
    pub layers: LayerDisplay,
    /// Das Menü dieses Bereichs (UX-007).
    pub menu: Menu,
    /// Wo der Pilot in der Planung steht (UX-010): Seite oder Karte, und
    /// welcher Schritt. Außerhalb der Planung ohne Bedeutung.
    pub plan: PlanPlace,
    /// Ob der Pilot das Höhenprofil der Seite Planung aus- oder eingeklappt
    /// hat (UX-010); `None`, solange er nicht gewählt hat: Dann richtet
    /// sich die Seite nach dem Format.
    pub plan_profile_open: Option<bool>,
    /// Die offenen Seiten über dem Bereich (UX-021), die unterste zuerst,
    /// die sichtbare zuletzt. Leer, solange der Bereich selbst zu sehen
    /// ist.
    pub pages: Vec<PageFrame>,
    /// Das sichtbare Blatt über der Karte (UX-030) mit seiner Höhe;
    /// `None`, solange keines offen ist oder eine Seite darüber liegt.
    pub sheet: Option<SheetFrame>,
    /// Was sich an der Route im Flug ändern lässt (UX-031): je Wegpunkt,
    /// was seine Zeile im Navlog anbietet, und was „Rückgängig“
    /// zurücknimmt. `None` außerhalb des Flugs.
    pub route_changes: Option<RouteChanges>,
    /// In der Nachbereitung: ob die Seite oder die Karte zu sehen ist
    /// (UX-021). Außerhalb ohne Bedeutung.
    pub debrief_view: PlanView,
    /// Die Meldungen links oben, von oben nach unten (UX-003).
    pub messages: Vec<Message>,
    /// Das Feld Flugdaten (UX-002); `None` in Bereichen ohne es und wenn
    /// die Ebene „Flugdaten“ aus ist.
    pub flight_data: Option<FlightDataField>,
    /// Die Quellenzeile unten links (UX-009). Sie steht immer da.
    pub sources: SourceLine,
}

/// Das Niederschlagsradar des DWD als Schicht über der Karte (WX-011).
///
/// Die Oberfläche legt eine Rasterquelle mit `tiles` an und zeichnet sie
/// über der Schicht [`crate::mapstyle::LAYER_RADAR_ANCHOR`]. Ändert sich
/// `frame`, ersetzt sie die Quelle. Zeit des Bildes und Quelle stehen immer
/// dabei.
///
/// Verlangt wird ein Bild, das mindestens zehn Minuten alt ist. Der Dienst
/// des DWD führt unter demselben Namen auch die Vorhersage der nächsten zwei
/// Stunden; mit dem Abstand ist das Bild gemessen und nicht vorhergesagt.
/// Liefert der DWD verspätet, kann die Oberfläche das dem Bild nicht
/// ansehen.
#[derive(Debug, Clone, PartialEq)]
pub struct RadarDisplay {
    /// Adresse der Kacheln mit dem Platzhalter `{bbox-epsg-3857}`.
    pub tiles: String,
    /// Zeitpunkt des Bildes.
    pub frame: UtcTime,
    /// Wie alt das Bild ist.
    pub age: Duration,
    /// Die Quelle, wie sie auf der Karte stehen muss.
    pub attribution: &'static str,
    /// Kantenlänge einer Kachel in Pixeln.
    pub tile_size: u16,
    /// Tiefste Zoomstufe, für die Kacheln geladen werden.
    pub max_zoom: u8,
    /// Der Bereich, den das Radar abdeckt: West, Süd, Ost, Nord in Grad.
    pub bounds: [f64; 4],
}

impl RadarDisplay {
    /// Das Bild, das zum Zeitpunkt `now` gezeigt wird.
    #[must_use]
    pub fn at(now: ofd_wx::UnixTime) -> Option<Self> {
        let frame = ofd_wx::radar::frame_at(now);
        Some(Self {
            tiles: ofd_wx::radar::tile_url_template(frame),
            frame: crate::time::utc_from_unix(frame.as_seconds() as f64).ok()?,
            age: frame.age_at(now),
            attribution: ofd_wx::radar::DWD_ATTRIBUTION,
            tile_size: ofd_wx::radar::TILE_SIZE_PX,
            max_zoom: ofd_wx::radar::MAX_ZOOM,
            bounds: ofd_wx::radar::BOUNDS_DEG,
        })
    }
}

/// Kraftstoff im Flug (FUEL-002). Gerechnet und nicht gemessen: ab dem
/// ersten Abheben mit dem Verbrauch im Reiseflug aus dem Flugzeugprofil und
/// der Menge, die der Pilot als getankt angegeben hat. Rollen und Steigflug
/// sind nicht eingerechnet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FuelInFlight {
    /// Bis zu dieser Uhrzeit reicht der Kraftstoff.
    pub dry_at: UtcTime,
    /// Ab dieser Uhrzeit wird die Reserve angegriffen.
    pub reserve_at: UtcTime,
    /// Die Menge beim Start, mit der gerechnet wurde.
    pub on_board: FuelVolume,
}

/// Die Route in der Anzeige im Flug.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteDisplay {
    /// Ob die Route ein Direct-To von der eigenen Position ist.
    pub direct_to: bool,
    /// Ob hinter einem Direct-To eine geplante Route wartet.
    pub can_resume: bool,
    /// Zahl der Wegpunkte.
    pub waypoints: usize,
    /// Nummer des nächsten Wegpunkts, ab 0.
    pub target: usize,
    /// Bezeichnung des nächsten Wegpunkts.
    pub target_name: String,
    /// Ob der nächste Wegpunkt der letzte der Route ist.
    pub target_is_last: bool,
    /// Entfernung, Peilung und Zeit zum nächsten Wegpunkt. Fehlt ohne
    /// gültige eigene Position: Dann gibt es keine Führung.
    pub guidance: Option<RouteGuidance>,
}

/// Führung zum nächsten Wegpunkt (FLT-005).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RouteGuidance {
    /// Entfernung von der eigenen Position zum nächsten Wegpunkt.
    pub distance: Distance,
    /// Rechtweisende Peilung dorthin.
    pub bearing: TrueCourse,
    /// Missweisende Peilung, wenn sich die Missweisung bestimmen lässt.
    pub magnetic_bearing: Option<MagneticCourse>,
    /// Flugzeit dorthin bei der aktuellen Geschwindigkeit über Grund. Fehlt
    /// im Stand und ohne Geschwindigkeit.
    pub time: Option<Duration>,
    /// Strecke bis zum letzten Wegpunkt der Route.
    pub remaining_distance: Distance,
    /// Flugzeit bis zum letzten Wegpunkt bei derselben Geschwindigkeit.
    pub remaining_time: Option<Duration>,
}

/// Was die Karte von der Route zeichnet.
pub(crate) struct RouteOverlay<'a> {
    /// Die Wegpunkte; auch ein einzelner, bevor es eine Route gibt.
    pub waypoints: &'a [PlannedWaypoint],
    /// Die Linie jedes Legs.
    pub lines: &'a [Vec<LatLon>],
    /// Nummer des nächsten Wegpunkts, wenn es eine Route gibt.
    pub target: Option<usize>,
}

/// Was die Karte über die eigene Position zeigt.
pub(crate) struct PositionDisplay {
    pub ownship: Option<Ownship>,
    pub notice: Option<PositionNotice>,
    pub last_fix_age: Option<Duration>,
    pub last_known: Option<LatLon>,
}

/// Leitet aus dem Stand der Position ab, was die Karte zeigt.
pub(crate) fn position_display(
    state: &PositionState,
    clock: &Clock,
    simulated: bool,
) -> PositionDisplay {
    match state {
        PositionState::Waiting => PositionDisplay {
            ownship: None,
            notice: Some(PositionNotice::Waiting),
            last_fix_age: None,
            last_known: None,
        },
        PositionState::Lost { reason, last } => {
            let last_fix_age = last.map(|fix| clock.monotonic.saturating_sub(fix.time));
            PositionDisplay {
                ownship: None,
                notice: Some(match reason {
                    LossReason::Timeout => PositionNotice::Lost,
                    LossReason::ReceiverUnavailable => PositionNotice::Unavailable,
                }),
                last_fix_age,
                last_known: last
                    .filter(|_| last_fix_age.is_some_and(|age| age < LAST_KNOWN_MAX_AGE))
                    .map(|fix| fix.position),
            }
        }
        PositionState::Valid { fix, age } => PositionDisplay {
            ownship: Some(ownship(fix, *age, clock, simulated)),
            notice: None,
            last_fix_age: None,
            last_known: None,
        },
    }
}

/// Kurs über Grund, wenn er verlässlich ist: vom Empfänger genannt und bei
/// einer Geschwindigkeit ab [`MIN_TRACK_SPEED_KT`].
pub(crate) fn reliable_track(fix: &PositionFix) -> Option<(TrueCourse, Speed)> {
    let (track, speed) = (fix.track?, fix.ground_speed?);
    (speed.as_kt() >= MIN_TRACK_SPEED_KT).then_some((track, speed))
}

fn ownship(fix: &PositionFix, age: Duration, clock: &Clock, simulated: bool) -> Ownship {
    let moving = reliable_track(fix);
    // Zwischen zwei Fixen weiterrechnen; gelingt das nicht, bleibt der Ort
    // des Fixes stehen.
    let position = moving
        .filter(|_| !age.is_zero())
        .and_then(|(track, speed)| {
            ofd_geo::direct(fix.position, track, speed.distance_in(age)).ok()
        })
        .unwrap_or(fix.position);
    let track = moving.map(|(track, _)| track);
    let magnetic_track = track.and_then(|track| {
        magnetic_variation(position, fix.gnss_altitude, clock)
            .map(|variation| track.to_magnetic(variation))
    });
    Ownship {
        position,
        track,
        magnetic_track,
        ground_speed: fix.ground_speed,
        gnss_altitude: fix.gnss_altitude,
        accuracy: fix.horizontal_accuracy,
        poor_accuracy: fix.horizontal_accuracy.as_m() > POOR_ACCURACY_M,
        fix_age: age,
        simulated,
    }
}

/// Missweisung am Ort, wenn das Magnetfeldmodell für das Datum gilt.
pub(crate) fn magnetic_variation(
    position: LatLon,
    altitude: Option<AltitudeAmsl>,
    clock: &Clock,
) -> Option<ofd_units::MagneticVariation> {
    let date = clock.decimal_year().ok()?;
    MagneticModel::wmm2025()
        .ok()?
        .variation(position, altitude.unwrap_or(AltitudeAmsl::SEA_LEVEL), date)
        .ok()
}

/// Kennung einer Stufe im GeoJSON der Karte.
pub(crate) fn level_code(level: AlertLevel) -> &'static str {
    match level {
        AlertLevel::Notice => "notice",
        AlertLevel::Caution => "caution",
        AlertLevel::Warning => "warning",
    }
}

/// GeoJSON mit Route, Warnungen, Flugzeugsymbol, Marke der letzten bekannten
/// Position und Marke der Auskunft.
///
/// Die Lufträume, vor denen gewarnt wird, sind Linien der Art
/// `alert-airspace` mit ihrer Stufe (`level`) und der Angabe, ob die Warnung
/// bestätigt ist (`acknowledged`).
///
/// Die Hervorhebung einer angetippten Zeile (PLN-009) ist eine Fläche der
/// Art `focus-area`, eine Linie `focus-line` oder ein Punkt `focus-point`.
///
/// Die Legs der Route sind Linien der Art `route`; `active` kennzeichnet das
/// Leg zum nächsten Wegpunkt, `passed` die Legs davor. Die Wegpunkte sind
/// Punkte der Art `route-waypoint` mit ihrem Namen; die eigene Position am
/// Anfang eines Direct-To bekommt keinen.
///
/// Die Ziele des Verkehrsempfängers sind Punkte der Art `traffic`, siehe
/// [`crate::traffic`].
pub(crate) fn overlay_geojson(
    ownship: Option<&Ownship>,
    last_known: Option<LatLon>,
    inspected: Option<LatLon>,
    route: &RouteOverlay<'_>,
    alerts: &[AlertDisplay],
    focus: Option<&MapFocus>,
    traffic: Vec<serde_json::Value>,
) -> String {
    let point = |position: LatLon| json!({ "type": "Point", "coordinates": [position.lon(), position.lat()] });
    let mut features = Vec::new();
    // Die Hervorhebung einer angetippten Zeile liegt unter allem anderen.
    features.extend(focus.map(MapFocus::feature));
    // Die schwächste Stufe zuerst, damit die stärkste oben liegt.
    for display in alerts.iter().rev() {
        let corners = display.alert.airspace.shape.corners();
        let mut ring: Vec<[f64; 2]> = corners
            .iter()
            .map(|corner| [corner.lon(), corner.lat()])
            .collect();
        if let Some(first) = ring.first().copied() {
            ring.push(first);
        }
        features.push(json!({
            "type": "Feature",
            "geometry": { "type": "LineString", "coordinates": ring },
            "properties": {
                "kind": "alert-airspace",
                "level": level_code(display.alert.level),
                "acknowledged": display.alert.acknowledged,
            },
        }));
    }
    for (index, line) in route.lines.iter().enumerate() {
        let coordinates: Vec<[f64; 2]> = line
            .iter()
            .map(|position| [position.lon(), position.lat()])
            .collect();
        features.push(json!({
            "type": "Feature",
            "geometry": { "type": "LineString", "coordinates": coordinates },
            "properties": {
                "kind": "route",
                "active": route.target == Some(index + 1),
                "passed": route.target.is_some_and(|target| index + 1 < target),
            },
        }));
    }
    for (index, waypoint) in route.waypoints.iter().enumerate() {
        // Der Anfang eines Direct-To ist die Stelle, an der das Flugzeug
        // war; dort steht kein Wegpunkt, nur der Anfang der Linie.
        if waypoint.kind == WaypointKind::Ownship {
            continue;
        }
        features.push(json!({
            "type": "Feature",
            "geometry": point(waypoint.position),
            "properties": {
                "kind": "route-waypoint",
                "name": label_text(&waypoint.name),
                "active": route.target == Some(index),
                "passed": route.target.is_some_and(|target| index < target),
            },
        }));
    }
    // Der Verkehr liegt über der Route und unter dem eigenen Flugzeug.
    features.extend(traffic);
    if let Some(ownship) = ownship {
        features.push(json!({
            "type": "Feature",
            "geometry": point(ownship.position),
            "properties": {
                "kind": "ownship",
                "has_track": ownship.track.is_some(),
                "track": ownship.track.map_or(0.0, TrueCourse::as_degrees),
                "simulated": ownship.simulated,
            },
        }));
    }
    if let Some(position) = last_known {
        features.push(json!({
            "type": "Feature",
            "geometry": point(position),
            "properties": { "kind": "last-known" },
        }));
    }
    if let Some(position) = inspected {
        features.push(json!({
            "type": "Feature",
            "geometry": point(position),
            "properties": { "kind": "inspected" },
        }));
    }
    json!({ "type": "FeatureCollection", "features": features }).to_string()
}

/// Parameter von „Was ist hier“.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InspectMap {
    /// Der angetippte Ort.
    pub position: LatLon,
    /// Umkreis, in dem ein Flugplatz noch als „hier“ gilt. Die Oberfläche
    /// leitet ihn aus der Größe eines Fingers beim aktuellen Maßstab ab; der
    /// Kern hält ihn zwischen [`MIN_INSPECT_RADIUS_M`] und
    /// [`MAX_INSPECT_RADIUS_M`].
    pub radius: Distance,
    /// Jetzt.
    pub clock: Clock,
}

/// Ein Luftraum in der Auskunft.
#[derive(Debug, Clone, PartialEq)]
pub struct InspectedAirspace {
    /// Der Luftraum mit Grenzen und Herkunft.
    pub airspace: Arc<Airspace>,
    /// Ob er jetzt gilt. `false` bei einem befristeten Luftraum außerhalb
    /// seiner Befristung; angezeigt wird er trotzdem.
    pub valid_now: bool,
    /// Ob es ein großräumiges Gebiet ist (FIR, UIR, FIS- oder ACC-Sektor),
    /// das die Anzeige hinter die übrigen stellt.
    pub wide_area: bool,
}

/// Weg von der eigenen Position zum angetippten Ort.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FromOwnship {
    /// Entfernung.
    pub distance: Distance,
    /// Rechtweisende Peilung.
    pub bearing: TrueCourse,
    /// Missweisende Peilung, wenn sich die Missweisung bestimmen lässt.
    pub magnetic_bearing: Option<MagneticCourse>,
    /// Flugzeit bei der aktuellen Geschwindigkeit über Grund auf geradem
    /// Weg. Fehlt im Stand und ohne Geschwindigkeit.
    pub time: Option<Duration>,
}

/// Geländehöhe am angetippten Ort.
#[derive(Debug, Clone, PartialEq)]
pub struct InspectedTerrain {
    /// Höchste Höhe der Quelle in der Rasterzelle des Ortes.
    pub elevation: AltitudeAmsl,
    /// Name der Quelle.
    pub source: String,
    /// Datenstand der Quelle.
    pub as_of: CalendarDate,
}

/// Antwort auf „Was ist hier“.
#[derive(Debug, Clone, PartialEq)]
pub struct Inspection {
    /// Der angetippte Ort.
    pub position: LatLon,
    /// Alle Lufträume, in deren seitlicher Grenze der Ort liegt, ohne
    /// Rücksicht auf die Höhe: zuerst die mit der niedrigsten Untergrenze,
    /// großräumige Gebiete am Ende.
    pub airspaces: Vec<InspectedAirspace>,
    /// Flugplätze im Umkreis, der nächste zuerst, mit Entfernung vom Ort.
    pub airports: Vec<(Airport, Distance)>,
    /// Der benannte Punkt unter dem Finger, wenn dort einer liegt: der
    /// Flugplatz, das Funkfeuer oder der Meldepunkt, der dem Ort am nächsten
    /// ist, mit seiner Entfernung. Auf ihn rastet die Route ein, wenn der
    /// Pilot den Ort zum Wegpunkt macht.
    pub point: Option<(NamedPoint, Distance)>,
    /// Weg von der eigenen Position, wenn sie gilt.
    pub from_ownship: Option<FromOwnship>,
    /// Geländehöhe, wenn ein Geländepaket geladen ist und den Ort abdeckt.
    pub terrain: Option<InspectedTerrain>,
    /// Die NOTAMs, deren Gebiet am Ort liegt und die in den nächsten 24
    /// Stunden gelten (NTM-003). NOTAMs, die nur einen Flugplatz betreffen,
    /// stehen beim Flugplatz.
    pub notams: Vec<crate::notams::NotamView>,
    /// Quelle und Alter der NOTAMs; `None`, solange keine geladen sind.
    pub notam_source: Option<String>,
    /// Aus welchen Navigationsdaten die Auskunft stammt.
    pub data: DataStatus,
}

/// Ungefähre Höhe einer Grenze in Fuß, nur zum Ordnen der Liste. Flugflächen
/// zählen mit ihrer Druckhöhe, Höhen über Grund wie Höhen über dem Meer; für
/// einen Vergleich mit einer Flughöhe taugt das nicht.
fn sort_height(limit: VerticalLimit) -> f64 {
    match limit {
        VerticalLimit::Ground => f64::NEG_INFINITY,
        VerticalLimit::Agl(height) => height.as_ft(),
        VerticalLimit::Amsl(altitude) => altitude.as_ft(),
        VerticalLimit::FlightLevel(level) => level.as_pressure_altitude_ft(),
        VerticalLimit::Unlimited => f64::INFINITY,
    }
}

/// Ordnet die Lufträume einer Auskunft und kennzeichnet sie.
pub(crate) fn inspected_airspaces(
    found: Vec<Arc<Airspace>>,
    clock: &Clock,
) -> Vec<InspectedAirspace> {
    let mut airspaces: Vec<InspectedAirspace> = found
        .into_iter()
        .map(|airspace| InspectedAirspace {
            valid_now: airspace.is_valid_at(clock.utc),
            wide_area: crate::labels::is_wide_area(airspace.kind),
            airspace,
        })
        .collect();
    airspaces.sort_by(|a, b| {
        let key = |entry: &InspectedAirspace| {
            let vertical = entry.airspace.shape.vertical();
            (sort_height(vertical.lower()), sort_height(vertical.upper()))
        };
        let (a_lower, a_upper) = key(a);
        let (b_lower, b_upper) = key(b);
        a.wide_area
            .cmp(&b.wide_area)
            .then(a_lower.total_cmp(&b_lower))
            .then(a_upper.total_cmp(&b_upper))
            .then_with(|| a.airspace.name.cmp(&b.airspace.name))
    });
    airspaces
}

/// Weg von der eigenen Position zu `target`.
pub(crate) fn from_ownship(
    ownship: &Ownship,
    target: LatLon,
    clock: &Clock,
) -> Option<FromOwnship> {
    let line = ofd_geo::inverse(ownship.position, target).ok()?;
    let magnetic_bearing = magnetic_variation(ownship.position, ownship.gnss_altitude, clock)
        .map(|variation| line.initial_course.to_magnetic(variation));
    let time = ownship
        .ground_speed
        .filter(|speed| speed.as_kt() >= MIN_TRACK_SPEED_KT)
        .and_then(|speed| speed.time_for(line.distance).ok());
    Some(FromOwnship {
        distance: line.distance,
        bearing: line.initial_course,
        magnetic_bearing,
        time,
    })
}
