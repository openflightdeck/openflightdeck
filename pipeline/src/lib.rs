//! Server-Jobs von OpenFlightDeck. Der erste: aus den Exportdateien einer
//! Quelle ein geprüftes, signiertes Datenpaket bauen (NAV-007).
//!
//! Der Ablauf von [`build_package`]:
//!
//! 1. Exportdateien lesen und ins gemeinsame Modell überführen.
//! 2. Den Bestand prüfen, auch gegen das Paket davor: Fehlt gegenüber dem
//!    Vorgänger mehr als ein Zehntel einer Objektart, blockiert das
//!    (NAV-016). Im Bau ohne Mensch stoppt zusätzlich jeder entfallene
//!    Luftraum, den ein Pilot nicht übersehen darf, und jeder Sprung in der
//!    Zahl der Lufträume oder Flugplätze (NAV-018).
//! 3. Den Mängelbericht schreiben, in jedem Fall.
//! 4. Blockiert ein Mangel: aufhören. Es entsteht kein Paket.
//! 5. Sonst: SQLite-Datei schreiben, Manifest erstellen, signieren, alles in
//!    einem Arbeitsordner.
//! 6. Das Paket so öffnen, wie die App es tun wird. Erst wenn das gelingt,
//!    bekommt der Ordner seinen endgültigen Namen.
//!
//! Weitere Jobs: die Luftfahrtlayer für die Karte aus einer Datenbank
//! schreiben ([`layers`]), ein Höhenmodell in die Geländedatei der App
//! umrechnen ([`terrain`]), aus demselben Höhenmodell die Höhenkacheln für
//! die Geländeschummerung rechnen ([`relief`]) und beliebige Dateien zu
//! einem signierten Paket machen ([`seal`]). Aus den Antworten des
//! NOTAM-Dienstes entsteht ein NOTAM-Paket ([`notam`]).
//!
//! Dieses Programm läuft nur in der Pipeline. Der geheime Signaturschlüssel
//! kommt aus einer Datei, die nie im Repository liegt.

pub mod compare;
pub mod layercheck;
pub mod layers;
pub mod notam;
pub mod pmtiles;
pub mod png;
pub mod relief;
pub mod seal;
pub mod terrain;

use std::collections::HashSet;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ofd_navdata::{
    Airspace, AirspaceClass, AirspaceKind, CalendarDate, CheckLimits, Import, Issue, Manifest,
    NavData, NavStore, NavdataError, PackageError, PackageSource, Severity, check, is_publishable,
    open_package, openaip, public_key, sign_package,
};

/// Name der Datenbank im Paket.
pub const DATABASE_FILE: &str = "navdata.sqlite";

/// Um mehr als so viele Prozent darf eine Objektart gegenüber dem Paket davor
/// nicht schrumpfen, sonst entsteht kein Paket. Eine Quelle, die auf einen
/// Schlag einen großen Teil ihrer Hindernisse oder Lufträume verliert, hat
/// eher einen Fehler als eine Neuigkeit; das soll ein Mensch ansehen, bevor
/// es auf einer Karte fehlt.
pub const MAX_LOSS_PERCENT: usize = 10;

/// Im Bau ohne Mensch (NAV-018): Um mehr als so viele Prozent darf sich die
/// Zahl der Lufträume oder der Flugplätze gegenüber dem Paket davor nicht
/// ändern, weder nach unten noch nach oben. Ein solcher Sprung ist eher ein
/// Fehler der Quelle als ein neuer Stand, und kein Mensch sieht das Paket an,
/// bevor es auf den Geräten ist.
pub const MAX_CHANGE_PERCENT: usize = 5;

/// Fehler, die den Bau abbrechen, bevor ein Ergebnis feststeht. Mängel an den
/// Daten sind kein Fehler, sondern das Ergebnis [`Outcome::Stopped`].
#[derive(Debug, Clone, PartialEq)]
pub enum PipelineError {
    /// Eine Datei ließ sich nicht lesen oder schreiben.
    Io {
        /// Betroffene Datei oder betroffener Ordner.
        path: PathBuf,
        /// Meldung des Betriebssystems.
        detail: String,
    },
    /// Der Ausgabeordner oder der Bericht existiert bereits. Ein Paket wird
    /// nie überschrieben.
    OutputExists {
        /// Was schon da ist.
        path: PathBuf,
    },
    /// Die Schlüsseldatei enthält keinen Schlüssel in der erwarteten Form.
    /// Der Inhalt der Datei wird bewusst nicht genannt.
    KeyFile {
        /// Die Datei.
        path: PathBuf,
    },
    /// Eine Exportdatei oder die Datenbank ist unbrauchbar.
    Navdata(NavdataError),
    /// Manifest, Signatur oder Gegenprüfung sind gescheitert.
    Package(PackageError),
    /// Die NOTAM-Datei ließ sich nicht schreiben oder lesen.
    Notam(ofd_notam::NotamError),
    /// Der Aufruf ist unvollständig oder widersprüchlich.
    Usage(String),
}

impl fmt::Display for PipelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, detail } => write!(f, "{}: {detail}", path.display()),
            Self::OutputExists { path } => write!(
                f,
                "{} existiert bereits; ein Paket wird nie überschrieben",
                path.display()
            ),
            Self::KeyFile { path } => {
                write!(f, "{}: kein Schlüssel aus 64 Hex-Zeichen", path.display())
            }
            Self::Navdata(err) => write!(f, "{err}"),
            Self::Package(err) => write!(f, "{err}"),
            Self::Notam(err) => write!(f, "{err}"),
            Self::Usage(text) => write!(f, "{text}"),
        }
    }
}

impl std::error::Error for PipelineError {}

impl From<NavdataError> for PipelineError {
    fn from(err: NavdataError) -> Self {
        Self::Navdata(err)
    }
}

impl From<PackageError> for PipelineError {
    fn from(err: PackageError) -> Self {
        Self::Package(err)
    }
}

impl From<ofd_notam::NotamError> for PipelineError {
    fn from(err: ofd_notam::NotamError) -> Self {
        Self::Notam(err)
    }
}

pub(crate) fn io_error(path: &Path, err: &std::io::Error) -> PipelineError {
    PipelineError::Io {
        path: path.to_owned(),
        detail: err.to_string(),
    }
}

/// Alles, was der Paketbau wissen muss.
#[derive(Clone)]
pub struct BuildConfig {
    /// Ordner mit den Exportdateien.
    pub input_dir: PathBuf,
    /// Kürzel vor den Dateinamen, z.B. `de` für `de_asp.json`.
    pub prefix: String,
    /// Tag, an dem die Exportdateien geholt wurden.
    pub as_of: CalendarDate,
    /// Region des Pakets, z.B. „DE“.
    pub region: String,
    /// Version des Pakets, z.B. „2026-11-28.1“.
    pub version: String,
    /// Tag, an dem das Paket gebaut wird.
    pub created: CalendarDate,
    /// Name der Quelle für Manifest und Credits, z.B. „openAIP“.
    pub source_name: String,
    /// Lizenz der Daten, wie mit der Quelle geklärt.
    pub source_license: String,
    /// Text der Namensnennung, wie die Quelle ihn verlangt.
    pub source_attribution: String,
    /// Ordner, in dem das Paket entsteht. Darf noch nicht existieren. Der
    /// Mängelbericht landet daneben in `<Ordner>-bericht.txt`.
    pub output_dir: PathBuf,
    /// Ordner des Pakets davor, gegen das der neue Bestand verglichen wird.
    /// Es muss mit demselben Schlüssel signiert sein und zur selben Region
    /// gehören. `None` nur für das erste Paket einer Region oder wenn ein
    /// Mensch den Schwund geprüft hat; der Bericht nennt das.
    pub previous: Option<PathBuf>,
    /// Öffentliche Schlüssel, mit denen das Paket davor außer dem eigenen
    /// signiert sein darf. Der Lauf ohne Mensch signiert mit seinem eigenen
    /// Schlüssel; sein erster Vorgänger ist ein Paket des Maintainers.
    pub previous_keys: Vec<[u8; 32]>,
    /// Die strengeren Regeln für den Bau ohne Mensch (NAV-018); `None` für
    /// den Bau von Hand, bei dem ein Mensch den Bericht liest.
    pub unattended: Option<Unattended>,
    /// Geheimer Signaturschlüssel der Pipeline.
    pub signing_key: [u8; 32],
}

/// Bau ohne Mensch (NAV-018): Niemand liest den Bericht, bevor das Paket
/// veröffentlicht ist. Deshalb stoppt, was sonst nur im Bericht steht.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Unattended {
    /// Kennungen entfallener Lufträume, die ein Mensch gegen die Karte oder
    /// das Luftfahrthandbuch gehalten und bestätigt hat. Nur sie dürfen
    /// fehlen.
    pub confirmed_removed: Vec<String>,
}

// Von Hand, damit der Schlüssel nie in einer Ausgabe landet.
impl fmt::Debug for BuildConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BuildConfig")
            .field("input_dir", &self.input_dir)
            .field("prefix", &self.prefix)
            .field("as_of", &self.as_of)
            .field("region", &self.region)
            .field("version", &self.version)
            .field("created", &self.created)
            .field("source_name", &self.source_name)
            .field("output_dir", &self.output_dir)
            .field("previous", &self.previous)
            .field("previous_keys", &self.previous_keys.len())
            .field("unattended", &self.unattended)
            .field("signing_key", &"(geheim)")
            .finish_non_exhaustive()
    }
}

/// Wie viele Datensätze je Objektart übernommen wurden.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Counts {
    /// Lufträume.
    pub airspaces: usize,
    /// Flugplätze.
    pub airports: usize,
    /// Funknavigationsanlagen.
    pub navaids: usize,
    /// Hindernisse.
    pub obstacles: usize,
    /// Meldepunkte.
    pub reporting_points: usize,
}

impl Counts {
    fn of(data: &NavData) -> Self {
        Self {
            airspaces: data.airspaces.len(),
            airports: data.airports.len(),
            navaids: data.navaids.len(),
            obstacles: data.obstacles.len(),
            reporting_points: data.reporting_points.len(),
        }
    }

    /// Die Zahlen mit dem Namen ihrer Objektart, in fester Reihenfolge.
    fn named(self) -> [(&'static str, usize); 5] {
        [
            ("Lufträume", self.airspaces),
            ("Flugplätze", self.airports),
            ("Navaids", self.navaids),
            ("Hindernisse", self.obstacles),
            ("Meldepunkte", self.reporting_points),
        ]
    }
}

/// Eine Objektart, von der gegenüber dem Paket davor zu viel fehlt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StockLoss {
    /// Name der Objektart, z.B. „Hindernisse“.
    pub kind: &'static str,
    /// Zahl im Paket davor.
    pub before: usize,
    /// Zahl im neuen Bestand.
    pub now: usize,
}

impl StockLoss {
    /// Schwund in ganzen Prozent, abgerundet.
    #[must_use]
    pub fn percent(&self) -> usize {
        self.before
            .saturating_sub(self.now)
            .saturating_mul(100)
            .checked_div(self.before)
            .unwrap_or(0)
    }
}

impl fmt::Display for StockLoss {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "STOPP: {}: {} statt {} im Paket davor, {} % weniger (erlaubt sind höchstens {MAX_LOSS_PERCENT} %)",
            self.kind,
            self.now,
            self.before,
            self.percent()
        )
    }
}

/// Die Objektarten, die gegenüber `before` um mehr als
/// [`MAX_LOSS_PERCENT`] geschrumpft sind. Zuwachs und kleiner Schwund sind
/// kein Befund.
#[must_use]
pub fn stock_losses(before: Counts, now: Counts) -> Vec<StockLoss> {
    before
        .named()
        .into_iter()
        .zip(now.named())
        .filter_map(|((kind, before), (_, now))| {
            let lost = before.saturating_sub(now);
            // Ganzzahlig: mehr als ein Zehntel, ohne zu runden.
            (lost.saturating_mul(100) > before.saturating_mul(MAX_LOSS_PERCENT))
                .then_some(StockLoss { kind, before, now })
        })
        .collect()
}

/// Ein Befund, der nur im Bau ohne Mensch stoppt (NAV-018).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Jump {
    /// Ein Luftraum, den ein Pilot nicht übersehen darf, stand im Paket
    /// davor und fehlt jetzt, ohne dass ein Mensch das bestätigt hat.
    AirspaceGone {
        /// Art des Luftraums, z.B. „Kontrollzone“.
        kind: String,
        /// Sein Name.
        name: String,
        /// Seine Kennung bei der Quelle. Mit ihr bestätigt ein Mensch.
        id: String,
    },
    /// Die Zahl einer Objektart hat sich um mehr als
    /// [`MAX_CHANGE_PERCENT`] geändert.
    CountChanged {
        /// Name der Objektart, z.B. „Flugplätze“.
        kind: &'static str,
        /// Zahl im Paket davor.
        before: usize,
        /// Zahl im neuen Bestand.
        now: usize,
    },
}

impl fmt::Display for Jump {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AirspaceGone { kind, name, id } => write!(
                f,
                "STOPP: {kind} „{name}“ ({id}) fehlt gegenüber dem Paket davor und ist nicht bestätigt"
            ),
            Self::CountChanged { kind, before, now } => write!(
                f,
                "STOPP: {kind}: {now} statt {before} im Paket davor (ohne Mensch sind höchstens {MAX_CHANGE_PERCENT} % Änderung erlaubt)"
            ),
        }
    }
}

/// Ob ein Luftraum zu denen gehört, deren Wegfall im Bau ohne Mensch
/// stoppt: Kontrollzonen, Beschränkungs-, Gefahren- und Sperrgebiete, Zonen
/// mit Transponder- oder Funkpflicht und jeder Luftraum der Klassen A bis D.
/// In sie fliegt niemand ohne Freigabe, Gerät oder Wissen ein; fehlt einer
/// auf der Karte, warnt die App dort nicht.
#[must_use]
pub fn is_guarded(airspace: &Airspace) -> bool {
    matches!(
        airspace.kind,
        AirspaceKind::Ctr
            | AirspaceKind::Restricted
            | AirspaceKind::Danger
            | AirspaceKind::Prohibited
            | AirspaceKind::Tmz
            | AirspaceKind::Rmz
    ) || matches!(
        airspace.class,
        AirspaceClass::A | AirspaceClass::B | AirspaceClass::C | AirspaceClass::D
    )
}

/// Wie der Bericht die Art eines Luftraums nennt.
fn guarded_label(airspace: &Airspace) -> String {
    match airspace.kind {
        AirspaceKind::Ctr => "Kontrollzone".to_owned(),
        AirspaceKind::Restricted => "Beschränkungsgebiet".to_owned(),
        AirspaceKind::Danger => "Gefahrengebiet".to_owned(),
        AirspaceKind::Prohibited => "Sperrgebiet".to_owned(),
        AirspaceKind::Tmz => "Zone mit Transponderpflicht".to_owned(),
        AirspaceKind::Rmz => "Zone mit Funkpflicht".to_owned(),
        _ => match airspace.class {
            AirspaceClass::A => "Luftraum der Klasse A".to_owned(),
            AirspaceClass::B => "Luftraum der Klasse B".to_owned(),
            AirspaceClass::C => "Luftraum der Klasse C".to_owned(),
            AirspaceClass::D => "Luftraum der Klasse D".to_owned(),
            _ => "Luftraum".to_owned(),
        },
    }
}

/// Die Befunde, die nur im Bau ohne Mensch stoppen (NAV-018), und daneben
/// die entfallenen Lufträume, die als bestätigt gelten.
///
/// Ein Luftraum gilt nicht als entfallen, wenn der neue Bestand einen mit
/// demselben Namen und derselben Art kennt: Dann hat die Quelle ihn neu
/// angelegt, und nur die Kennung ist eine andere. Ob seine Grenzen dieselben
/// sind, prüft das nicht. Auch ein befristeter Luftraum, dessen Ende vor
/// dem neuen Datenstand `as_of` liegt, gilt nicht als entfallen: Er ist
/// abgelaufen, wie die Quelle es angekündigt hat.
#[must_use]
pub fn unattended_jumps(
    before: &NavData,
    now: &NavData,
    as_of: CalendarDate,
    rules: &Unattended,
) -> (Vec<Jump>, Vec<String>) {
    let current: HashSet<&str> = now
        .airspaces
        .iter()
        .map(|airspace| airspace.origin.record_id.as_str())
        .collect();
    let mut jumps = Vec::new();
    let mut confirmed = Vec::new();
    for airspace in before
        .airspaces
        .iter()
        .filter(|airspace| is_guarded(airspace))
    {
        let id = airspace.origin.record_id.as_str();
        if current.contains(id) {
            continue;
        }
        let renewed = now
            .airspaces
            .iter()
            .any(|other| other.name == airspace.name && other.kind == airspace.kind);
        let expired = airspace
            .active_until
            .is_some_and(|until| until.date() < as_of);
        if renewed || expired {
            continue;
        }
        let kind = guarded_label(airspace);
        if rules.confirmed_removed.iter().any(|known| known == id) {
            confirmed.push(format!("{kind} „{}“ ({id})", airspace.name));
        } else {
            jumps.push(Jump::AirspaceGone {
                kind,
                name: airspace.name.clone(),
                id: id.to_owned(),
            });
        }
    }
    for (kind, before, now) in [
        ("Lufträume", before.airspaces.len(), now.airspaces.len()),
        ("Flugplätze", before.airports.len(), now.airports.len()),
    ] {
        // Ganzzahlig: mehr als fünf Prozent, ohne zu runden.
        if before.abs_diff(now).saturating_mul(100) > before.saturating_mul(MAX_CHANGE_PERCENT) {
            jumps.push(Jump::CountChanged { kind, before, now });
        }
    }
    (jumps, confirmed)
}

/// Der Vergleich des neuen Bestands mit dem Paket davor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// Version des Pakets davor.
    pub previous_version: String,
    /// Zahlen des Pakets davor.
    pub previous: Counts,
    /// Objektarten mit zu großem Schwund. Jede blockiert.
    pub losses: Vec<StockLoss>,
    /// Lufträume, Flugplätze, Navaids und Meldepunkte, die das Paket davor
    /// kannte und der neue Bestand nicht mehr; je eine Zeile für den
    /// Bericht. Hindernisse stehen wegen ihrer Zahl nur in den Summen.
    pub removed: Vec<String>,
    /// Dieselben Objektarten, soweit sie neu sind.
    pub added: Vec<String>,
    /// Befunde, die nur im Bau ohne Mensch stoppen (NAV-018). Leer beim Bau
    /// von Hand. Jeder blockiert.
    pub jumps: Vec<Jump>,
    /// Entfallene Lufträume, die ein Mensch bestätigt hat (NAV-018).
    pub confirmed: Vec<String>,
}

impl Comparison {
    /// Ob der Vergleich die Veröffentlichung stoppt.
    #[must_use]
    pub fn blocks(&self) -> bool {
        !self.losses.is_empty() || !self.jumps.is_empty()
    }
}

/// Ausgang des Paketbaus.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// Das Paket ist gebaut, signiert und gegengeprüft.
    Published(Manifest),
    /// Mindestens ein Mangel blockiert. Es ist kein Paket entstanden.
    Stopped,
}

/// Ergebnis eines Laufs.
#[derive(Debug, Clone, PartialEq)]
pub struct BuildReport {
    /// Übernommene Datensätze je Objektart.
    pub counts: Counts,
    /// Alle Mängel aus Import und Prüfung.
    pub issues: Vec<Issue>,
    /// Der Vergleich mit dem Paket davor, wenn eines angegeben war.
    pub comparison: Option<Comparison>,
    /// Wo der Mängelbericht liegt.
    pub report_path: PathBuf,
    /// Ob ein Paket entstanden ist.
    pub outcome: Outcome,
}

impl BuildReport {
    /// Zahl der Mängel, die die Veröffentlichung stoppen: blockierende
    /// Mängel an Datensätzen und jede Objektart mit zu großem Schwund.
    #[must_use]
    pub fn blocking(&self) -> usize {
        blocking_count(&self.issues, self.comparison.as_ref())
    }
}

fn blocking_count(issues: &[Issue], comparison: Option<&Comparison>) -> usize {
    issues
        .iter()
        .filter(|issue| issue.severity == Severity::Blocking)
        .count()
        + comparison.map_or(0, |comparison| {
            comparison.losses.len() + comparison.jumps.len()
        })
}

/// Pfad des Mängelberichts zu einem Ausgabeordner.
#[must_use]
pub fn report_path(output_dir: &Path) -> PathBuf {
    let mut name = output_dir
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push("-bericht.txt");
    output_dir.with_file_name(name)
}

/// Baut ein Datenpaket. Siehe die Beschreibung des Ablaufs am Anfang dieser
/// Datei.
pub fn build_package(config: &BuildConfig) -> Result<BuildReport, PipelineError> {
    let report_file = report_path(&config.output_dir);
    for path in [&config.output_dir, &report_file] {
        if path.exists() {
            return Err(PipelineError::OutputExists { path: path.clone() });
        }
    }
    for (what, value) in [
        ("Region", &config.region),
        ("Version", &config.version),
        ("Name der Quelle", &config.source_name),
        ("Lizenz", &config.source_license),
        ("Namensnennung", &config.source_attribution),
    ] {
        if value.trim().is_empty() {
            return Err(PipelineError::Usage(format!("{what} fehlt")));
        }
    }

    // 1. Lesen und überführen.
    let read = |kind: &str| {
        let path = config
            .input_dir
            .join(format!("{}_{kind}.json", config.prefix));
        std::fs::read_to_string(&path).map_err(|err| io_error(&path, &err))
    };
    let mut issues = Vec::new();
    let data = NavData {
        airspaces: take(
            openaip::airspaces(&read("asp")?, config.as_of)?,
            &mut issues,
        ),
        airports: take(openaip::airports(&read("apt")?, config.as_of)?, &mut issues),
        navaids: take(openaip::navaids(&read("nav")?, config.as_of)?, &mut issues),
        obstacles: take(
            openaip::obstacles(&read("obs")?, config.as_of)?,
            &mut issues,
        ),
        reporting_points: take(
            openaip::reporting_points(&read("rpp")?, config.as_of)?,
            &mut issues,
        ),
    };

    // 2. Prüfen, auch gegen das Paket davor.
    issues.extend(check(&data, &CheckLimits::default()));
    let counts = Counts::of(&data);
    let comparison = match &config.previous {
        Some(directory) => Some(compare_with_previous(config, directory, &data)?),
        None => None,
    };
    if config.unattended.is_some() && comparison.is_none() {
        return Err(PipelineError::Usage(
            "Der Bau ohne Mensch braucht ein Paket davor zum Vergleich".to_owned(),
        ));
    }
    let publishable = is_publishable(&issues)
        && comparison
            .as_ref()
            .is_none_or(|comparison| !comparison.blocks());

    // 3. Bericht schreiben, in jedem Fall.
    let report_text = render_report(config, counts, &issues, comparison.as_ref(), publishable);
    std::fs::write(&report_file, report_text).map_err(|err| io_error(&report_file, &err))?;

    // 4. Bei blockierenden Mängeln entsteht kein Paket.
    if !publishable {
        return Ok(BuildReport {
            counts,
            issues,
            comparison,
            report_path: report_file,
            outcome: Outcome::Stopped,
        });
    }

    // 5. und 6. in einem Arbeitsordner; erst das geprüfte Paket bekommt
    // seinen endgültigen Namen. Ein abgebrochener Bau hinterlässt so nie
    // etwas, das wie ein Paket aussieht.
    let staging = staging_path(&config.output_dir);
    if staging.exists() {
        return Err(PipelineError::OutputExists { path: staging });
    }
    let verified = match assemble(config, &data, &staging) {
        Ok(manifest) => manifest,
        Err(err) => {
            // Aufräumen ist Kür; der eigentliche Fehler zählt.
            let _ = std::fs::remove_dir_all(&staging);
            return Err(err);
        }
    };
    std::fs::rename(&staging, &config.output_dir)
        .map_err(|err| io_error(&config.output_dir, &err))?;

    Ok(BuildReport {
        counts,
        issues,
        comparison,
        report_path: report_file,
        outcome: Outcome::Published(verified),
    })
}

/// Öffnet das Paket davor so, wie die App es tun würde, und vergleicht
/// seinen Bestand mit dem neuen. Ein Paket mit fremder Signatur oder aus
/// einer anderen Region ist kein Vorgänger: Der Bau bricht ab.
fn compare_with_previous(
    config: &BuildConfig,
    directory: &Path,
    data: &NavData,
) -> Result<Comparison, PipelineError> {
    let mut keys = vec![public_key(&config.signing_key)];
    keys.extend_from_slice(&config.previous_keys);
    let manifest = open_package(directory, &keys)?;
    if !manifest.region.eq_ignore_ascii_case(&config.region) {
        return Err(PipelineError::Usage(format!(
            "{}: das Paket davor gehört zur Region {}, gebaut wird {}",
            directory.display(),
            manifest.region,
            config.region
        )));
    }
    let before = NavStore::open(&directory.join(DATABASE_FILE))?.load_all()?;

    let mut removed = Vec::new();
    let mut added = Vec::new();
    let mut note = |kind: &str, before: Vec<(&str, String)>, now: Vec<(&str, String)>| {
        let known: HashSet<&str> = before.iter().map(|(id, _)| *id).collect();
        let current: HashSet<&str> = now.iter().map(|(id, _)| *id).collect();
        for (id, name) in &before {
            if !current.contains(id) {
                removed.push(format!("{kind} „{name}“ ({id})"));
            }
        }
        for (id, name) in &now {
            if !known.contains(id) {
                added.push(format!("{kind} „{name}“ ({id})"));
            }
        }
    };
    note("Luftraum", airspace_names(&before), airspace_names(data));
    note("Flugplatz", airport_names(&before), airport_names(data));
    note("Navaid", navaid_names(&before), navaid_names(data));
    note("Meldepunkt", point_names(&before), point_names(data));

    let previous = Counts::of(&before);
    let (jumps, confirmed) = match &config.unattended {
        Some(rules) => unattended_jumps(&before, data, config.as_of, rules),
        None => (Vec::new(), Vec::new()),
    };
    Ok(Comparison {
        previous_version: manifest.version,
        previous,
        losses: stock_losses(previous, Counts::of(data)),
        removed,
        added,
        jumps,
        confirmed,
    })
}

/// Kennung und Name jedes Luftraums, für den Vergleich mit dem Paket davor.
fn airspace_names(data: &NavData) -> Vec<(&str, String)> {
    data.airspaces
        .iter()
        .map(|airspace| (airspace.origin.record_id.as_str(), airspace.name.clone()))
        .collect()
}

/// Kennung und Name jedes Flugplatzes, mit ICAO-Kennung, wenn er eine hat.
fn airport_names(data: &NavData) -> Vec<(&str, String)> {
    data.airports
        .iter()
        .map(|airport| {
            let name = match &airport.icao {
                Some(icao) => format!("{icao} {}", airport.name),
                None => airport.name.clone(),
            };
            (airport.origin.record_id.as_str(), name)
        })
        .collect()
}

/// Kennung und Name jeder Funknavigationsanlage.
fn navaid_names(data: &NavData) -> Vec<(&str, String)> {
    data.navaids
        .iter()
        .map(|navaid| {
            (
                navaid.origin.record_id.as_str(),
                format!("{} {}", navaid.identifier, navaid.name),
            )
        })
        .collect()
}

/// Kennung und Name jedes Meldepunkts.
fn point_names(data: &NavData) -> Vec<(&str, String)> {
    data.reporting_points
        .iter()
        .map(|point| (point.origin.record_id.as_str(), point.name.clone()))
        .collect()
}

/// Arbeitsordner neben dem Ausgabeordner.
fn staging_path(output_dir: &Path) -> PathBuf {
    let mut name = output_dir
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_default();
    name.push(".unfertig");
    output_dir.with_file_name(name)
}

/// Schreibt Datenbank, Manifest und Signatur nach `directory` und öffnet das
/// Ergebnis so, wie die App es tun wird.
fn assemble(
    config: &BuildConfig,
    data: &NavData,
    directory: &Path,
) -> Result<Manifest, PipelineError> {
    std::fs::create_dir_all(directory).map_err(|err| io_error(directory, &err))?;
    NavStore::create(&directory.join(DATABASE_FILE), data)?;
    let manifest = Manifest::describe(
        directory,
        &config.region,
        &config.version,
        config.created,
        vec![PackageSource {
            name: config.source_name.clone(),
            as_of: config.as_of,
            license: config.source_license.clone(),
            attribution: config.source_attribution.clone(),
        }],
        &[DATABASE_FILE],
    )?;
    sign_package(directory, &manifest, &config.signing_key)?;

    let verified = open_package(directory, &[public_key(&config.signing_key)])?;
    let reread = NavStore::open(&directory.join(DATABASE_FILE))?.load_all()?;
    if &reread != data {
        return Err(PipelineError::Navdata(NavdataError::StoreCorrupt {
            table: "airspace",
            detail: "zurückgelesener Bestand weicht vom geschriebenen ab".to_owned(),
        }));
    }
    Ok(verified)
}

/// Nimmt die Datensätze eines Imports und sammelt seine Mängel ein.
fn take<T>(import: Import<T>, issues: &mut Vec<Issue>) -> Vec<T> {
    issues.extend(import.issues);
    import.records
}

/// Der Mängelbericht als Text.
fn render_report(
    config: &BuildConfig,
    counts: Counts,
    issues: &[Issue],
    comparison: Option<&Comparison>,
    publishable: bool,
) -> String {
    use std::fmt::Write as _;
    let blocking = blocking_count(issues, comparison);
    let mut text = String::new();
    // In einen String zu schreiben kann nicht fehlschlagen.
    let _ = writeln!(
        text,
        "Paket {} {} vom {}",
        config.region, config.version, config.created
    );
    let _ = writeln!(
        text,
        "Quelle: {}, Datenstand {}",
        config.source_name, config.as_of
    );
    let _ = writeln!(text);
    let _ = writeln!(text, "Lufträume:   {}", counts.airspaces);
    let _ = writeln!(text, "Flugplätze:  {}", counts.airports);
    let _ = writeln!(text, "Navaids:     {}", counts.navaids);
    let _ = writeln!(text, "Hindernisse: {}", counts.obstacles);
    let _ = writeln!(text, "Meldepunkte: {}", counts.reporting_points);
    let _ = writeln!(text);
    let _ = writeln!(
        text,
        "Mängel: {blocking} blockierend, {} Hinweise",
        issues
            .iter()
            .filter(|issue| issue.severity != Severity::Blocking)
            .count()
    );
    let _ = writeln!(
        text,
        "Ergebnis: {}",
        if publishable {
            "Paket gebaut"
        } else {
            "GESTOPPT, kein Paket"
        }
    );
    if !issues.is_empty() {
        let _ = writeln!(text);
    }
    // Blockierende Mängel zuerst.
    for severity in [Severity::Blocking, Severity::Warning] {
        for issue in issues.iter().filter(|issue| issue.severity == severity) {
            let _ = writeln!(text, "{issue}");
        }
    }

    let _ = writeln!(text);
    match comparison {
        None => {
            let _ = writeln!(
                text,
                "Kein Paket davor angegeben: Der Bestand ist nicht mit einem früheren verglichen."
            );
        }
        Some(comparison) => {
            let _ = writeln!(
                text,
                "Vergleich mit dem Paket davor, {} {}:",
                config.region, comparison.previous_version
            );
            for ((kind, now), (_, before)) in
                counts.named().into_iter().zip(comparison.previous.named())
            {
                let _ = writeln!(text, "{kind}: {now}, davor {before}");
            }
            for loss in &comparison.losses {
                let _ = writeln!(text, "{loss}");
            }
            for jump in &comparison.jumps {
                let _ = writeln!(text, "{jump}");
            }
            for line in &comparison.confirmed {
                let _ = writeln!(text, "Entfallen und von einem Menschen bestätigt: {line}");
            }
            for line in &comparison.removed {
                let _ = writeln!(text, "Entfallen: {line}");
            }
            for line in &comparison.added {
                let _ = writeln!(text, "Neu: {line}");
            }
        }
    }
    text
}

/// Liest den geheimen Signaturschlüssel aus einer Datei mit 64 Hex-Zeichen.
/// Im Fehlerfall wird der Inhalt der Datei nicht genannt.
pub fn read_signing_key(path: &Path) -> Result<[u8; 32], PipelineError> {
    let bad = || PipelineError::KeyFile {
        path: path.to_owned(),
    };
    let text = std::fs::read_to_string(path).map_err(|err| io_error(path, &err))?;
    parse_hex_key(text.trim()).ok_or_else(bad)
}

/// Liest einen Schlüssel aus 64 Hex-Zeichen, geheim oder öffentlich. `None`
/// für alles andere.
#[must_use]
pub fn parse_hex_key(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.is_ascii() {
        return None;
    }
    let mut key = [0_u8; 32];
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    for (slot, pair) in key.iter_mut().zip(pairs) {
        let digits = std::str::from_utf8(pair).ok()?;
        *slot = u8::from_str_radix(digits, 16).ok()?;
    }
    Some(key)
}

/// Öffentlicher Schlüssel als 64 Hex-Zeichen. Ihn bekommt die App.
#[must_use]
pub fn public_key_hex(signing_key: &[u8; 32]) -> String {
    use std::fmt::Write as _;
    let mut text = String::with_capacity(64);
    for byte in public_key(signing_key) {
        let _ = write!(text, "{byte:02x}");
    }
    text
}

/// Der heutige Tag in UTC.
pub fn today_utc() -> Result<CalendarDate, PipelineError> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|err| PipelineError::Usage(format!("Systemuhr steht vor 1970: {err}")))?
        .as_secs();
    date_from_unix_days(seconds / 86_400)
}

/// Kalendertag zu einer Zahl von Tagen seit dem 1.1.1970.
///
/// Gerechnet nach dem bekannten Verfahren von Howard Hinnant
/// (`civil_from_days`), hier nur für Tage ab 1970.
pub fn date_from_unix_days(days: u64) -> Result<CalendarDate, PipelineError> {
    let shifted = days + 719_468; // Tage seit dem 1.3.0000
    let era = shifted / 146_097;
    let day_of_era = shifted % 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153; // 0 = März
    let day = day_of_year - (153 * month_index + 2) / 5 + 1;
    let month = if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    };
    let year = year_of_era + era * 400 + u64::from(month <= 2);
    let out_of_range = || PipelineError::Usage(format!("Datum außerhalb des Bereichs: Tag {days}"));
    Ok(CalendarDate::new(
        u16::try_from(year).map_err(|_| out_of_range())?,
        u8::try_from(month).map_err(|_| out_of_range())?,
        u8::try_from(day).map_err(|_| out_of_range())?,
    )?)
}
