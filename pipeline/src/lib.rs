//! Server-Jobs von OpenFlightDeck. Der erste: aus den Exportdateien einer
//! Quelle ein geprüftes, signiertes Datenpaket bauen (NAV-007).
//!
//! Der Ablauf von [`build_package`]:
//!
//! 1. Exportdateien lesen und ins gemeinsame Modell überführen.
//! 2. Den Bestand prüfen.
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
pub mod layers;
pub mod notam;
pub mod pmtiles;
pub mod png;
pub mod relief;
pub mod seal;
pub mod terrain;

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use ofd_navdata::{
    CalendarDate, CheckLimits, Import, Issue, Manifest, NavData, NavStore, NavdataError,
    PackageError, PackageSource, Severity, check, is_publishable, open_package, openaip,
    public_key, sign_package,
};

/// Name der Datenbank im Paket.
pub const DATABASE_FILE: &str = "navdata.sqlite";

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
    /// Geheimer Signaturschlüssel der Pipeline.
    pub signing_key: [u8; 32],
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
    /// Wo der Mängelbericht liegt.
    pub report_path: PathBuf,
    /// Ob ein Paket entstanden ist.
    pub outcome: Outcome,
}

impl BuildReport {
    /// Zahl der Mängel, die die Veröffentlichung stoppen.
    #[must_use]
    pub fn blocking(&self) -> usize {
        self.issues
            .iter()
            .filter(|issue| issue.severity == Severity::Blocking)
            .count()
    }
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

    // 2. Prüfen.
    issues.extend(check(&data, &CheckLimits::default()));
    let counts = Counts {
        airspaces: data.airspaces.len(),
        airports: data.airports.len(),
        navaids: data.navaids.len(),
        obstacles: data.obstacles.len(),
        reporting_points: data.reporting_points.len(),
    };
    let publishable = is_publishable(&issues);

    // 3. Bericht schreiben, in jedem Fall.
    let report_text = render_report(config, counts, &issues, publishable);
    std::fs::write(&report_file, report_text).map_err(|err| io_error(&report_file, &err))?;

    // 4. Bei blockierenden Mängeln entsteht kein Paket.
    if !publishable {
        return Ok(BuildReport {
            counts,
            issues,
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
        report_path: report_file,
        outcome: Outcome::Published(verified),
    })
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
    publishable: bool,
) -> String {
    use std::fmt::Write as _;
    let blocking = issues
        .iter()
        .filter(|issue| issue.severity == Severity::Blocking)
        .count();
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
        issues.len() - blocking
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
    text
}

/// Liest den geheimen Signaturschlüssel aus einer Datei mit 64 Hex-Zeichen.
/// Im Fehlerfall wird der Inhalt der Datei nicht genannt.
pub fn read_signing_key(path: &Path) -> Result<[u8; 32], PipelineError> {
    let bad = || PipelineError::KeyFile {
        path: path.to_owned(),
    };
    let text = std::fs::read_to_string(path).map_err(|err| io_error(path, &err))?;
    let text = text.trim();
    if text.len() != 64 || !text.is_ascii() {
        return Err(bad());
    }
    let mut key = [0_u8; 32];
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    for (slot, pair) in key.iter_mut().zip(pairs) {
        let digits = std::str::from_utf8(pair).map_err(|_| bad())?;
        *slot = u8::from_str_radix(digits, 16).map_err(|_| bad())?;
    }
    Ok(key)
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
