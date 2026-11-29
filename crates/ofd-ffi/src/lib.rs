//! UniFFI-Schnittstelle des Kerns für Swift (später Kotlin).
//!
//! Die App hält genau ein [`FlightDeck`]-Objekt. Jede Nutzeraktion ruft eine
//! Methode auf, die einen Command des Kerns ausführt; in ihrem Anzeigetakt
//! fragt die App mit [`FlightDeck::frame`] den Stand ab und zeichnet ihn.
//! Kartengeometrie fließt nicht durch diese Brücke: MapLibre liest die
//! Kacheln direkt aus den Paketen, der Kern liefert den Kartenstil und ein
//! kleines GeoJSON mit Flugzeugsymbol und Marke.
//!
//! Zahlen tragen hier ihre Einheit und ihren Bezug im Namen
//! (`track_true_deg`, `gnss_altitude_ft`), weil an dieser Grenze die Typen
//! des Kerns enden.

// UniFFI erzeugt in den Export-Makros unsafe-Code für die C-Schnittstelle.
// Eigener unsafe-Code ist hier weiterhin nicht erlaubt.
#![allow(unsafe_code)]

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use ofd_core::install::{self, InstallStep, Release};
use ofd_core::library::compare_versions;
use ofd_core::moving_map::{DataLine, InspectedAirspace};
use ofd_core::time::german_date;
use ofd_core::{
    Clock, Command, Core, CoreError, DisplayState, InspectMap, Inspection, Library, Orientation,
    Outcome, PackageId, Theme, labels,
};
use ofd_flight::PositionFix;
use ofd_geo::LatLon;
use ofd_navdata::FileCheck;
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};

uniffi::setup_scaffolding!();

/// Version des Kerns.
#[uniffi::export]
pub fn core_version() -> String {
    ofd_core::VERSION.to_owned()
}

/// Namen der Bilder, die der Kartenstil erwartet. Die App zeichnet sie und
/// meldet sie unter diesen Namen bei der Karte an.
#[uniffi::export]
pub fn map_icon_names() -> Vec<String> {
    ofd_core::mapstyle::ICONS
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}

/// Fehler in Klartext, wie die App ihn anzeigen kann.
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Error)]
#[uniffi(flat_error)]
pub enum AppError {
    /// Der Kern hat die Aktion abgelehnt oder konnte sie nicht ausführen.
    Failed(String),
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Failed(text) => f.write_str(text),
        }
    }
}

impl std::error::Error for AppError {}

impl From<CoreError> for AppError {
    fn from(err: CoreError) -> Self {
        Self::Failed(err.to_string())
    }
}

fn failed(err: impl fmt::Display) -> AppError {
    AppError::Failed(err.to_string())
}

/// Ein Fix des Empfängers, wie das Gerät ihn meldet. Felder, die der
/// Empfänger nicht kennt, bleiben leer; ungültige Platzhalter wie negative
/// Kurse gehören nicht hinein.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Fix {
    /// Breite in Grad (WGS84).
    pub lat: f64,
    /// Länge in Grad (WGS84).
    pub lon: f64,
    /// Höhe über dem Meer aus dem Satellitenempfänger in Metern.
    pub gnss_altitude_m: Option<f64>,
    /// Rechtweisender Kurs über Grund in Grad.
    pub track_true_deg: Option<f64>,
    /// Geschwindigkeit über Grund in Metern je Sekunde.
    pub ground_speed_mps: Option<f64>,
    /// Waagerechte Unsicherheit in Metern.
    pub horizontal_accuracy_m: f64,
    /// Zeitpunkt der Messung in Sekunden auf der monotonen Uhr der App.
    pub monotonic_s: f64,
}

/// Die eigene Position in der Anzeige.
#[derive(Debug, Clone, uniffi::Record)]
pub struct OwnshipView {
    /// Breite des Symbols in Grad.
    pub lat: f64,
    /// Länge des Symbols in Grad.
    pub lon: f64,
    /// Rechtweisender Kurs über Grund in Grad, wenn er verlässlich ist.
    pub track_true_deg: Option<f64>,
    /// Missweisender Kurs über Grund in Grad, wenn er sich bestimmen lässt.
    pub track_magnetic_deg: Option<f64>,
    /// Geschwindigkeit über Grund in Knoten.
    pub ground_speed_kt: Option<f64>,
    /// Höhe aus dem Satellitenempfänger in Fuß über dem Meer; keine
    /// barometrische Höhe.
    pub gnss_altitude_ft: Option<f64>,
    /// Waagerechte Unsicherheit in Metern.
    pub accuracy_m: f64,
    /// Ob die Unsicherheit so groß ist, dass die Anzeige darauf hinweist.
    pub poor_accuracy: bool,
    /// Ob die Position aus der Simulation stammt.
    pub simulated: bool,
}

/// Der Stand, den die App in einem Takt zeichnet.
#[derive(Debug, Clone, uniffi::Record)]
pub struct Frame {
    /// Die eigene Position; ohne sie gibt es kein Flugzeugsymbol.
    pub ownship: Option<OwnshipView>,
    /// Text des Hinweises, warum es keine Position gibt.
    pub position_notice: Option<String>,
    /// Alter des letzten Fixes in Sekunden, wenn die Position verloren ist
    /// und es je einen Fix gab.
    pub last_fix_age_s: Option<f64>,
    /// Ob der Kurs über Grund oben ist; sonst Norden.
    pub track_up: bool,
    /// Richtung, die auf der Karte oben ist, rechtweisend in Grad.
    pub map_bearing_true_deg: f64,
    /// Ob die Karte der eigenen Position folgt.
    pub follow: bool,
    /// Ob das Farbschema für die Nacht gewählt ist.
    pub night: bool,
    /// Ob die Simulation läuft.
    pub simulating: bool,
    /// GeoJSON für die Quelle `overlay` des Kartenstils.
    pub overlay_geojson: String,
    /// Die Zeile mit Quelle und Stand der Luftfahrtdaten, die dauerhaft auf
    /// der Karte steht.
    pub data_label: String,
    /// Die Namensnennungen, die dauerhaft auf der Karte stehen.
    pub data_credits: Vec<String>,
    /// Hinweise zu den Daten, die sichtbar sein müssen.
    pub data_notices: Vec<String>,
}

impl From<DisplayState> for Frame {
    fn from(state: DisplayState) -> Self {
        Self {
            ownship: state.ownship.map(|ownship| OwnshipView {
                lat: ownship.position.lat(),
                lon: ownship.position.lon(),
                track_true_deg: ownship.track.map(TrueCourse::as_degrees),
                track_magnetic_deg: ownship.magnetic_track.map(|track| track.as_degrees()),
                ground_speed_kt: ownship.ground_speed.map(Speed::as_kt),
                gnss_altitude_ft: ownship.gnss_altitude.map(AltitudeAmsl::as_ft),
                accuracy_m: ownship.accuracy.as_m(),
                poor_accuracy: ownship.poor_accuracy,
                simulated: ownship.simulated,
            }),
            position_notice: state.position_notice.map(|notice| notice.to_string()),
            last_fix_age_s: state.last_fix_age.map(|age| age.as_secs_f64()),
            track_up: state.orientation == Orientation::TrackUp,
            map_bearing_true_deg: state.map_bearing.as_degrees(),
            follow: state.follow,
            night: state.theme == Theme::Night,
            simulating: state.simulating,
            overlay_geojson: state.overlay_geojson,
            data_label: state.data.map_label(),
            data_credits: state.data.map_credits(),
            data_notices: state.data.notices.iter().map(ToString::to_string).collect(),
        }
    }
}

/// Ein Luftraum in der Auskunft „Was ist hier“.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AirspaceView {
    /// Name wie in der Quelle.
    pub name: String,
    /// Kurzbezeichnung der Art, z.B. `CTR`.
    pub kind: String,
    /// Kurzzeichen der Klasse, z.B. `D`.
    pub class: String,
    /// Untergrenze wie veröffentlicht, z.B. `GND` oder `1000 ft AGL`.
    pub lower: String,
    /// Obergrenze wie veröffentlicht, z.B. `2500 ft AMSL` oder `FL100`.
    pub upper: String,
    /// Zusätze: Aktivierung, Befristung, Zusätze zu den Grenzen.
    pub notes: Vec<String>,
    /// Ob der Luftraum jetzt gilt; `false` außerhalb einer Befristung.
    pub valid_now: bool,
    /// Ob es ein großräumiges Gebiet ist, das die Anzeige ans Ende stellt.
    pub wide_area: bool,
    /// Quelle und Datenstand, z.B. `openAIP, Stand 28.11.2026`.
    pub origin: String,
}

impl From<&InspectedAirspace> for AirspaceView {
    fn from(entry: &InspectedAirspace) -> Self {
        let airspace = &entry.airspace;
        let vertical = airspace.shape.vertical();
        Self {
            name: airspace.name.clone(),
            kind: labels::airspace_kind(airspace.kind).to_owned(),
            class: labels::airspace_class(airspace.class).to_owned(),
            lower: vertical.lower().to_string(),
            upper: vertical.upper().to_string(),
            notes: labels::airspace_notes(airspace),
            valid_now: entry.valid_now,
            wide_area: entry.wide_area,
            origin: format!(
                "{}, Stand {}",
                airspace.origin.source,
                german_date(airspace.origin.as_of)
            ),
        }
    }
}

/// Ein Flugplatz in der Auskunft „Was ist hier“.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AirportView {
    /// Name wie in der Quelle.
    pub name: String,
    /// ICAO-Ortskennung, wenn vorhanden.
    pub icao: Option<String>,
    /// Bezeichnung der Art, z.B. `Flugplatz`.
    pub kind: String,
    /// Platzhöhe in Fuß über dem Meer, wenn die Quelle sie nennt.
    pub elevation_ft: Option<f64>,
    /// Entfernung vom angetippten Ort in Metern.
    pub distance_m: f64,
    /// Quelle und Datenstand.
    pub origin: String,
}

/// Weg von der eigenen Position zum angetippten Ort.
#[derive(Debug, Clone, uniffi::Record)]
pub struct WayView {
    /// Entfernung in Seemeilen.
    pub distance_nm: f64,
    /// Rechtweisende Peilung in Grad.
    pub bearing_true_deg: f64,
    /// Missweisende Peilung in Grad, wenn sie sich bestimmen lässt.
    pub bearing_magnetic_deg: Option<f64>,
    /// Flugzeit in Sekunden bei der aktuellen Geschwindigkeit über Grund.
    pub time_s: Option<f64>,
}

/// Geländehöhe am angetippten Ort.
#[derive(Debug, Clone, uniffi::Record)]
pub struct TerrainView {
    /// Höhe in Fuß über dem Meer.
    pub elevation_ft: f64,
    /// Höhe in Metern über dem Meer.
    pub elevation_m: f64,
    /// Quelle und Datenstand.
    pub origin: String,
}

/// Antwort auf „Was ist hier“.
#[derive(Debug, Clone, uniffi::Record)]
pub struct InspectionView {
    /// Breite des angetippten Ortes in Grad.
    pub lat: f64,
    /// Länge des angetippten Ortes in Grad.
    pub lon: f64,
    /// Lufträume am Ort, ohne Rücksicht auf die Höhe.
    pub airspaces: Vec<AirspaceView>,
    /// Flugplätze im Umkreis, der nächste zuerst.
    pub airports: Vec<AirportView>,
    /// Weg von der eigenen Position, wenn sie gilt.
    pub from_ownship: Option<WayView>,
    /// Geländehöhe, wenn bekannt.
    pub terrain: Option<TerrainView>,
    /// Aus welchen Daten die Auskunft stammt, z.B.
    /// `openAIP, Stand 28.11.2026 (Paket DE 2026-11-28.1)`.
    pub data: String,
}

impl From<Inspection> for InspectionView {
    fn from(inspection: Inspection) -> Self {
        let sources: Vec<String> = inspection
            .data
            .sources
            .iter()
            .map(|source| format!("{}, Stand {}", source.name, german_date(source.as_of)))
            .collect();
        Self {
            lat: inspection.position.lat(),
            lon: inspection.position.lon(),
            airspaces: inspection.airspaces.iter().map(Into::into).collect(),
            airports: inspection
                .airports
                .iter()
                .map(|(airport, apart)| AirportView {
                    name: airport.name.clone(),
                    icao: airport.icao.clone(),
                    kind: labels::airport_kind(airport.kind).to_owned(),
                    elevation_ft: airport.elevation.map(AltitudeAmsl::as_ft),
                    distance_m: apart.as_m(),
                    origin: format!(
                        "{}, Stand {}",
                        airport.origin.source,
                        german_date(airport.origin.as_of)
                    ),
                })
                .collect(),
            from_ownship: inspection.from_ownship.map(|way| WayView {
                distance_nm: way.distance.as_nm(),
                bearing_true_deg: way.bearing.as_degrees(),
                bearing_magnetic_deg: way.magnetic_bearing.map(|bearing| bearing.as_degrees()),
                time_s: way.time.map(|time| time.as_secs_f64()),
            }),
            terrain: inspection.terrain.map(|terrain| TerrainView {
                elevation_ft: terrain.elevation.as_ft(),
                elevation_m: terrain.elevation.as_m(),
                origin: format!("{}, Stand {}", terrain.source, german_date(terrain.as_of)),
            }),
            data: format!(
                "{} (Paket {} {})",
                sources.join("; "),
                inspection.data.region,
                inspection.data.version
            ),
        }
    }
}

/// Eine Quelle eines Pakets mit allem, was in die Credits gehört.
#[derive(Debug, Clone, uniffi::Record)]
pub struct SourceView {
    /// Name der Quelle.
    pub name: String,
    /// Datenstand, z.B. `28.11.2026`.
    pub as_of: String,
    /// Lizenz der Daten.
    pub license: String,
    /// Namensnennung im vollen Wortlaut.
    pub attribution: String,
}

/// Ein Paket auf dem Gerät.
#[derive(Debug, Clone, uniffi::Record)]
pub struct InstalledPackageView {
    /// Bezeichnung der Art, z.B. `Basiskarte`.
    pub label: String,
    /// Region, z.B. `DE`.
    pub region: String,
    /// Version, z.B. `2026-11-28.1`.
    pub version: String,
    /// Quellen des Pakets.
    pub sources: Vec<SourceView>,
    /// Alter des ältesten Datenstands in Tagen.
    pub age_days: Option<i64>,
    /// Ob das Paket als veraltet gilt.
    pub outdated: bool,
    /// Ob in dieser Sitzung jede Datei mit Prüfsumme geprüft wurde.
    pub fully_checked: bool,
}

impl From<&DataLine> for InstalledPackageView {
    fn from(line: &DataLine) -> Self {
        Self {
            label: line.kind.label().to_owned(),
            region: line.region.clone(),
            version: line.version.clone(),
            sources: line
                .sources
                .iter()
                .map(|source| SourceView {
                    name: source.name.clone(),
                    as_of: german_date(source.as_of),
                    license: source.license.clone(),
                    attribution: source.attribution.clone(),
                })
                .collect(),
            age_days: line.age_days,
            outdated: line.outdated,
            fully_checked: line.fully_checked,
        }
    }
}

/// Ob ein Paket der Ablage schon auf dem Gerät ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PackageState {
    /// Auf dem Gerät gibt es kein Paket dieser Art und Region.
    NotInstalled,
    /// Auf dem Gerät liegt eine ältere Version.
    UpdateAvailable,
    /// Auf dem Gerät liegt diese oder eine neuere Version.
    Installed,
}

/// Ein Paket, wie die Ablage es anbietet.
#[derive(Debug, Clone, uniffi::Record)]
pub struct AvailablePackageView {
    /// Name des Pakets, z.B. `karte-de-2026-11-28.1`. Damit ruft die App die
    /// Schritte zum Laden auf.
    pub name: String,
    /// Bezeichnung der Art, z.B. `Basiskarte`.
    pub label: String,
    /// Region, z.B. `DE`.
    pub region: String,
    /// Version auf der Ablage.
    pub version: String,
    /// So viele Byte werden höchstens geladen.
    pub total_bytes: u64,
    /// Stand auf dem Gerät.
    pub state: PackageState,
    /// Version auf dem Gerät, wenn es eine gibt.
    pub installed_version: Option<String>,
}

/// Eine Datei, die die App laden und im Arbeitsordner ablegen soll.
#[derive(Debug, Clone, uniffi::Record)]
pub struct DownloadView {
    /// Adresse.
    pub url: String,
    /// Wohin die fertig geladene Datei gehört. Erst dorthin schieben, wenn
    /// sie ganz da ist und die Größe stimmt.
    pub target_path: String,
    /// Erwartete Größe in Byte.
    pub bytes: u64,
}

/// Was beim Laden eines Pakets als Nächstes zu tun ist.
#[derive(Debug, Clone, uniffi::Record)]
pub struct InstallStepView {
    /// Dateien, die noch fehlen. Leer, wenn alles da ist.
    pub downloads: Vec<DownloadView>,
    /// Ob alles da ist und das Paket eingerichtet werden kann.
    pub ready: bool,
    /// So viele Byte des Pakets liegen schon vollständig im Arbeitsordner.
    /// Für die Fortschrittsanzeige: dazu kommt, was von der gerade
    /// laufenden Datei angekommen ist.
    pub staged_bytes: u64,
    /// Größe des ganzen Pakets auf der Ablage in Byte.
    pub total_bytes: u64,
}

/// Die Brücke zwischen App und Kern.
#[derive(Debug, uniffi::Object)]
pub struct FlightDeck {
    core: Mutex<Core>,
    packages_dir: PathBuf,
    staging_dir: PathBuf,
    glyphs_dir: Option<PathBuf>,
    /// Die Pakete der Ablage, wie sie zuletzt gelesen wurden.
    releases: Mutex<Vec<Release>>,
}

impl FlightDeck {
    /// Ein vergifteter Mutex kann nur nach einem Panic entstehen; der Zustand
    /// des Kerns ist trotzdem brauchbar, also weiterarbeiten statt abbrechen.
    fn core(&self) -> MutexGuard<'_, Core> {
        self.core
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn releases(&self) -> MutexGuard<'_, Vec<Release>> {
        self.releases
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn execute(&self, command: Command) -> Result<Outcome, AppError> {
        Ok(self.core().execute(command)?)
    }

    fn release(&self, name: &str) -> Result<Release, AppError> {
        self.releases()
            .iter()
            .find(|release| release.id.name() == name)
            .cloned()
            .ok_or_else(|| failed(format!("{name} steht nicht in der Liste der Ablage")))
    }
}

fn seconds(value: f64) -> Result<Duration, AppError> {
    Duration::try_from_secs_f64(value).map_err(|_| AppError::from(CoreError::InvalidTime))
}

#[uniffi::export]
impl FlightDeck {
    /// Startet den Kern über der Paketablage `packages_dir`. `staging_dir`
    /// ist der Arbeitsordner für Downloads auf demselben Laufwerk,
    /// `glyphs_dir` der Ordner mit den Schriften der Karte.
    #[uniffi::constructor]
    pub fn new(
        packages_dir: String,
        staging_dir: String,
        glyphs_dir: Option<String>,
    ) -> Result<Arc<Self>, AppError> {
        let packages_dir = PathBuf::from(packages_dir);
        let core = Core::start(&packages_dir)?;
        Ok(Arc::new(Self {
            core: Mutex::new(core),
            packages_dir,
            staging_dir: PathBuf::from(staging_dir),
            glyphs_dir: glyphs_dir.map(PathBuf::from),
            releases: Mutex::new(Vec::new()),
        }))
    }

    /// Der Stand für diesen Takt. `monotonic_s` sind Sekunden auf der
    /// monotonen Uhr der App, `unix_s` Sekunden seit 1970 in UTC. Läuft die
    /// Simulation, liefert sie hier ihren nächsten Fix.
    pub fn frame(&self, monotonic_s: f64, unix_s: f64) -> Result<Frame, AppError> {
        let clock = Clock::from_seconds(monotonic_s, unix_s)?;
        let mut core = self.core();
        core.execute(Command::AdvanceSimulation {
            time: clock.monotonic,
        })?;
        Ok(core.display(clock).into())
    }

    /// Meldet einen Fix des Empfängers.
    pub fn report_position(&self, fix: Fix) -> Result<(), AppError> {
        let fix = PositionFix {
            position: LatLon::new(fix.lat, fix.lon).map_err(failed)?,
            gnss_altitude: fix
                .gnss_altitude_m
                .map(AltitudeAmsl::from_m)
                .transpose()
                .map_err(failed)?,
            track: fix
                .track_true_deg
                .map(TrueCourse::from_degrees)
                .transpose()
                .map_err(failed)?,
            ground_speed: fix
                .ground_speed_mps
                .map(Speed::from_mps)
                .transpose()
                .map_err(failed)?,
            horizontal_accuracy: Distance::from_m(fix.horizontal_accuracy_m).map_err(failed)?,
            time: seconds(fix.monotonic_s)?,
        };
        self.execute(Command::ReportPosition(fix)).map(|_| ())
    }

    /// Meldet, dass der Empfänger keine Position liefern kann.
    pub fn report_position_unavailable(&self, monotonic_s: f64) -> Result<(), AppError> {
        let time = seconds(monotonic_s)?;
        self.execute(Command::ReportPositionUnavailable { time })
            .map(|_| ())
    }

    /// Schaltet die Simulation ein oder aus.
    pub fn set_simulation(&self, on: bool, monotonic_s: f64) -> Result<(), AppError> {
        let time = seconds(monotonic_s)?;
        self.execute(Command::SetSimulation { on, time })
            .map(|_| ())
    }

    /// Richtet die Karte nach dem Kurs (`true`) oder nach Norden aus.
    pub fn set_track_up(&self, track_up: bool) -> Result<(), AppError> {
        let orientation = if track_up {
            Orientation::TrackUp
        } else {
            Orientation::NorthUp
        };
        self.execute(Command::SetOrientation(orientation))
            .map(|_| ())
    }

    /// Legt fest, ob die Karte der eigenen Position folgt.
    pub fn set_follow(&self, follow: bool) -> Result<(), AppError> {
        self.execute(Command::SetFollow(follow)).map(|_| ())
    }

    /// Wählt das Farbschema für die Nacht (`true`) oder den Tag.
    pub fn set_night(&self, night: bool) -> Result<(), AppError> {
        let theme = if night { Theme::Night } else { Theme::Day };
        self.execute(Command::SetTheme(theme)).map(|_| ())
    }

    /// „Was ist hier“ für einen Ort. `radius_m` ist der Umkreis, in dem ein
    /// Flugplatz noch als angetippt gilt.
    pub fn inspect(
        &self,
        lat: f64,
        lon: f64,
        radius_m: f64,
        monotonic_s: f64,
        unix_s: f64,
    ) -> Result<InspectionView, AppError> {
        let command = Command::InspectMap(InspectMap {
            position: LatLon::new(lat, lon).map_err(failed)?,
            radius: Distance::from_m(radius_m).map_err(failed)?,
            clock: Clock::from_seconds(monotonic_s, unix_s)?,
        });
        match self.execute(command)? {
            Outcome::Inspected(inspection) => Ok((*inspection).into()),
            other => Err(failed(format!("unerwartetes Ergebnis: {other:?}"))),
        }
    }

    /// Schließt die Auskunft und nimmt die Marke von der Karte.
    pub fn clear_inspection(&self) -> Result<(), AppError> {
        self.execute(Command::ClearInspection).map(|_| ())
    }

    /// Der Kartenstil für MapLibre als JSON, passend zu den geladenen
    /// Paketen und zum Farbschema.
    pub fn map_style(&self) -> String {
        self.core().map_style(self.glyphs_dir.as_deref())
    }

    /// Die Pakete auf dem Gerät mit Quellen und Datenstand, für den
    /// Bildschirm „Daten“ und die Credits.
    pub fn installed_packages(&self, unix_s: f64) -> Result<Vec<InstalledPackageView>, AppError> {
        let clock = Clock::from_seconds(0.0, unix_s)?;
        let state = self.core().display(clock);
        Ok(state.data.packages.iter().map(Into::into).collect())
    }

    /// Adresse, von der die App die Liste der Pakete auf der Ablage holt.
    pub fn catalog_url(&self) -> String {
        install::CATALOG_URL.to_owned()
    }

    /// Liest die Liste der Ablage, wie die App sie geladen hat, und sagt zu
    /// jedem Paket, ob es schon auf dem Gerät ist.
    pub fn read_catalog(&self, json: Vec<u8>) -> Result<Vec<AvailablePackageView>, AppError> {
        let releases = install::parse_catalog(&json)?;
        *self.releases() = releases;
        Ok(self.available_packages())
    }

    /// Die Pakete der zuletzt gelesenen Liste mit ihrem Stand auf dem Gerät.
    pub fn available_packages(&self) -> Vec<AvailablePackageView> {
        let releases = self.releases().clone();
        let core = self.core();
        releases
            .iter()
            .map(|release| {
                let installed = core
                    .library()
                    .packages()
                    .iter()
                    .filter(|package| {
                        package.id.kind == release.id.kind && package.id.region == release.id.region
                    })
                    .max_by(|a, b| compare_versions(&a.id.version, &b.id.version));
                let state = match installed {
                    None => PackageState::NotInstalled,
                    Some(package)
                        if compare_versions(&package.id.version, &release.id.version).is_lt() =>
                    {
                        PackageState::UpdateAvailable
                    }
                    Some(_) => PackageState::Installed,
                };
                AvailablePackageView {
                    name: release.id.name(),
                    label: release.id.kind.label().to_owned(),
                    region: release.id.region.to_ascii_uppercase(),
                    version: release.id.version.clone(),
                    total_bytes: release.total_bytes(),
                    state,
                    installed_version: installed.map(|package| package.id.version.clone()),
                }
            })
            .collect()
    }

    /// Sagt, welche Dateien des Pakets `name` noch zu laden sind. Die App
    /// lädt sie, legt sie unter `target_path` ab und fragt erneut, bis
    /// `ready` gesetzt ist.
    pub fn next_install_step(&self, name: String) -> Result<InstallStepView, AppError> {
        let release = self.release(&name)?;
        let staging = self.staging_dir.join(&name);
        let keys = self.core().trusted_keys().to_vec();
        let step = install::next_step(&release, &staging, &keys)?;
        let staged_bytes = install::staged_bytes(&release, &staging);
        let total_bytes = release.total_bytes();
        match step {
            InstallStep::Ready => Ok(InstallStepView {
                downloads: Vec::new(),
                ready: true,
                staged_bytes,
                total_bytes,
            }),
            InstallStep::Download(downloads) => Ok(InstallStepView {
                downloads: downloads
                    .into_iter()
                    .map(|download| DownloadView {
                        url: download.url,
                        target_path: staging
                            .join(&download.file_name)
                            .to_string_lossy()
                            .into_owned(),
                        bytes: download.bytes,
                    })
                    .collect(),
                ready: false,
                staged_bytes,
                total_bytes,
            }),
        }
    }

    /// Richtet das fertig geladene Paket `name` ein: Teile zusammensetzen,
    /// Signatur und Prüfsummen prüfen, in die Ablage schieben. Das kann bei
    /// der Basiskarte eine Weile dauern und gehört nicht auf den Hauptfaden
    /// der App. Danach benutzt der Kern das Paket.
    pub fn install_package(&self, name: String) -> Result<(), AppError> {
        let id = PackageId::parse(&name).ok_or_else(|| failed(format!("{name} ist kein Paket")))?;
        let keys = self.core().trusted_keys().to_vec();
        // Ohne die Sperre des Kerns, damit die Anzeige weiterläuft.
        install::install(
            &id,
            &self.staging_dir.join(&name),
            &self.packages_dir,
            &keys,
        )?;
        self.execute(Command::ReloadData).map(|_| ())
    }

    /// Prüft jede Datei jedes Pakets mit Prüfsumme und übernimmt das
    /// Ergebnis. Beim Start prüft der Kern große Dateien nur gegen ihre
    /// Größe; diese Prüfung holt den Rest nach. Sie dauert bei der
    /// Basiskarte einige Sekunden und gehört nicht auf den Hauptfaden.
    pub fn verify_packages(&self) -> Result<(), AppError> {
        let keys = self.core().trusted_keys().to_vec();
        let library = Library::scan(&self.packages_dir, &keys, FileCheck::Full).map_err(failed)?;
        self.core().adopt_library(library);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str) -> Arc<FlightDeck> {
        let base = std::env::temp_dir().join(format!("ofd-ffi-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        FlightDeck::new(
            base.join("pakete").to_string_lossy().into_owned(),
            base.join("arbeit").to_string_lossy().into_owned(),
            None,
        )
        .unwrap()
    }

    fn fix(monotonic_s: f64) -> Fix {
        Fix {
            lat: 52.20389,
            lon: 13.16,
            gnss_altitude_m: Some(762.0),
            track_true_deg: Some(90.0),
            ground_speed_mps: Some(51.4),
            horizontal_accuracy_m: 5.0,
            monotonic_s,
        }
    }

    /// MAP-004: Auch durch die Brücke verschwindet die Position 1,8 Sekunden
    /// nach dem letzten Fix, und der Hinweis erscheint.
    #[test]
    fn map_004_position_through_the_bridge() {
        let app = app("position");
        let unix = 1_795_948_432.0;
        let frame = app.frame(0.0, unix).unwrap();
        assert!(frame.ownship.is_none());
        assert_eq!(frame.position_notice.as_deref(), Some("Warte auf Position"));
        assert!(frame.track_up);
        assert!(frame.follow);
        assert!(!frame.night);

        app.report_position(fix(1.0)).unwrap();
        let frame = app.frame(1.5, unix + 1.5).unwrap();
        let ownship = frame.ownship.unwrap();
        assert_eq!(ownship.track_true_deg, Some(90.0));
        assert!((ownship.gnss_altitude_ft.unwrap() - 2500.0).abs() < 0.1);
        assert!((ownship.ground_speed_kt.unwrap() - 99.9).abs() < 0.1);
        assert!(ownship.track_magnetic_deg.is_some());
        assert_eq!(frame.map_bearing_true_deg, 90.0);
        assert_eq!(frame.position_notice, None);
        assert!(frame.overlay_geojson.contains("ownship"));

        let frame = app.frame(2.8, unix + 2.8).unwrap();
        assert!(frame.ownship.is_none());
        assert_eq!(frame.position_notice.as_deref(), Some("Keine Position"));
        assert!((frame.last_fix_age_s.unwrap() - 1.8).abs() < 1e-9);
        assert!(!frame.overlay_geojson.contains("ownship"));

        // Unbrauchbare Angaben werden abgelehnt, nicht gedeutet.
        let mut bad = fix(3.0);
        bad.lat = 91.0;
        assert!(app.report_position(bad).is_err());
        let mut bad = fix(3.0);
        bad.track_true_deg = Some(f64::NAN);
        assert!(app.report_position(bad).is_err());
        assert!(app.frame(-1.0, unix).is_err());
    }

    /// MAP-002 und MAP-005: Ausrichtung, Farbschema und Simulation laufen
    /// als Commands durch die Brücke, und der Datenstand steht in jedem Takt.
    #[test]
    fn map_002_settings_through_the_bridge() {
        let app = app("einstellungen");
        let unix = 1_795_948_432.0;
        app.set_track_up(false).unwrap();
        app.set_night(true).unwrap();
        app.set_follow(false).unwrap();
        app.set_simulation(true, 1.0).unwrap();
        let frame = app.frame(1.1, unix).unwrap();
        assert!(!frame.track_up);
        assert!(frame.night);
        assert!(!frame.follow);
        assert!(frame.simulating);
        assert!(frame.ownship.unwrap().simulated);
        assert_eq!(frame.map_bearing_true_deg, 0.0);
        assert_eq!(frame.data_label, "Keine Luftfahrtdaten geladen");
        assert_eq!(frame.data_notices.len(), 3);

        // Ohne Pakete: ein Stil nur mit Hintergrund, Marke und Flugzeug.
        let style = app.map_style();
        assert!(style.contains("OpenFlightDeck Nacht"));
        assert!(!style.contains("pmtiles://"));
        assert_eq!(map_icon_names().len(), 13);
        assert!(!core_version().is_empty());
        assert!(app.inspect(52.0, 13.0, 500.0, 1.2, unix).is_err());
        assert!(app.installed_packages(unix).unwrap().is_empty());
    }

    /// MAP-007: Die Liste der Ablage läuft durch die Brücke; ohne Pakete auf
    /// dem Gerät ist jedes als nicht geladen gemeldet, und der erste Schritt
    /// verlangt Manifest und Signatur in den Arbeitsordner.
    #[test]
    fn map_007_catalog_through_the_bridge() {
        let app = app("ablage");
        assert!(app.catalog_url().starts_with("https://api.github.com/"));
        let json = br#"[{"tag_name":"navdata-de-2026-11-28.1","name":"Navigationsdaten","assets":[
            {"name":"manifest.json","size":457,"browser_download_url":"https://github.com/openflightdeck/openflightdeck/releases/download/navdata-de-2026-11-28.1/manifest.json"},
            {"name":"manifest.sig","size":129,"browser_download_url":"https://github.com/openflightdeck/openflightdeck/releases/download/navdata-de-2026-11-28.1/manifest.sig"}]}]"#;
        let packages = app.read_catalog(json.to_vec()).unwrap();
        assert_eq!(packages.len(), 1);
        assert_eq!(packages[0].name, "navdata-de-2026-11-28.1");
        assert_eq!(packages[0].label, "Navigationsdaten");
        assert_eq!(packages[0].region, "DE");
        assert_eq!(packages[0].total_bytes, 586);
        assert_eq!(packages[0].state, PackageState::NotInstalled);
        assert_eq!(packages[0].installed_version, None);

        let step = app
            .next_install_step("navdata-de-2026-11-28.1".to_owned())
            .unwrap();
        assert!(!step.ready);
        assert_eq!(step.downloads.len(), 2);
        assert!(
            step.downloads[0]
                .target_path
                .ends_with("arbeit/navdata-de-2026-11-28.1/manifest.json")
        );
        assert_eq!(step.downloads[0].bytes, 457);
        assert_eq!((step.staged_bytes, step.total_bytes), (0, 586));
        assert!(app.next_install_step("karte-de-1".to_owned()).is_err());
        assert!(app.install_package("kein paket".to_owned()).is_err());
        assert!(app.read_catalog(b"kein json".to_vec()).is_err());
    }
}
