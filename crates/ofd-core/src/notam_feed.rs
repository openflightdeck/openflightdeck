//! Das NOTAM-Paket von der Ablage des Laufs holen (NTM-006).
//!
//! Der Lauf ohne Mensch legt jede Stunde ein signiertes NOTAM-Paket in
//! eine Ablage ([decisions/0013](../../../docs/decisions/0013-datenlauf.md)).
//! Der Kern lädt selbst nichts aus dem Netz; das tut die App. Er sagt ihr,
//! was zu laden ist, und prüft, was angekommen ist:
//!
//! 1. Die App fragt mit [`NotamFeed::plan`]. Ist etwas fällig, nennt der
//!    Kern Adressen und den Namen, unter dem jede Antwort in den
//!    Arbeitsordner gehört.
//! 2. Hat die App alles Genannte geladen, ruft sie [`NotamFeed::advance`].
//!    Der Kern liest, was da liegt, und verlangt beim nächsten `plan` den
//!    nächsten Teil oder ist fertig.
//! 3. Scheitert ein Abruf, meldet die App das mit [`NotamFeed::failed`];
//!    der Abstand bis zum nächsten Versuch wächst.
//!
//! Geholt wird in drei Schritten: zuerst der Stand der Ablage (die Kennung
//! ihres einen Standes), dann Manifest und Signatur genau dieses Standes,
//! zuletzt die Datei mit den NOTAMs. Die großen Bytes nennt der Kern erst,
//! wenn die Signatur stimmt und das Paket neuer ist als das geladene. Weil
//! alle Adressen den Stand nennen, passen Manifest und Datei zusammen, auch
//! wenn der Lauf die Ablage zwischendurch überschreibt.
//!
//! In die Paketablage kommt nur ein Paket, das die volle Prüfung bestanden
//! hat, und zwar in einem Schritt. Der Zugang zur Ablage ist Sache der App;
//! der Kern kennt ihn nicht.

use std::cmp::Ordering;
use std::path::Path;
use std::time::Duration;

use ofd_navdata::{FileCheck, MANIFEST_FILE, Manifest, PackageError, SIGNATURE_FILE};

use crate::command::CoreError;
use crate::library::compare_versions;
use crate::notams::{NOTAM_FILE, NOTAM_PACKAGE_PREFIX};
use crate::packages::{open_checked, read_manifest};

/// Die Ablage des Laufs: ein Repository bei GitHub, gelesen über dessen API.
pub const FEED_API: &str = "https://api.github.com/repos/openflightdeck/notam-test";

/// Der Zweig der Ablage, der aus genau einem Stand besteht.
pub const FEED_BRANCH: &str = "aktuell";

/// Der Ordner des Pakets in der Ablage.
pub const FEED_FOLDER: &str = "notam-de";

/// So oft sieht die App nach, wenn alles klappt. Der Lauf legt einmal in
/// der Stunde ab; öfter nachzusehen kostet eine kleine Anfrage und hält das
/// Paket auf dem Gerät höchstens eine Viertelstunde hinter der Ablage.
pub const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);

/// Wartezeit nach dem ersten Fehlversuch; sie verdoppelt sich je Versuch.
pub const RETRY_FIRST: Duration = Duration::from_secs(60);

/// Länger als so wartet der Kern nach einem Fehlversuch nicht.
pub const RETRY_MAX: Duration = Duration::from_secs(30 * 60);

/// Wartezeit, wenn die Ablage den Zugang ablehnt. Das wird durch schnelles
/// Wiederholen nicht besser.
pub const REFUSED_WAIT: Duration = Duration::from_secs(60 * 60);

/// Kommt die App wieder nach vorn, sieht sie sofort nach, aber nicht
/// öfter als in diesem Abstand.
pub const EAGER_GAP: Duration = Duration::from_secs(60);

/// Name, unter dem der Stand der Ablage im Arbeitsordner liegt.
pub const HEAD_FILE: &str = "stand.txt";

/// Antwort der Ablage auf die Frage nach dem Stand: nur die Kennung.
const ACCEPT_HEAD: &str = "application/vnd.github.sha";

/// Antwort der Ablage auf die Frage nach einer Datei: ihr Inhalt.
const ACCEPT_FILE: &str = "application/vnd.github.raw+json";

const MAX_HEAD_BYTES: u64 = 128;
const MAX_MANIFEST_BYTES: u64 = 64 << 10;
const MAX_SIGNATURE_BYTES: u64 = 4 << 10;
/// Größte Datei mit NOTAMs, die geladen wird. Das Paket für Deutschland
/// hat unter 1 MiB.
const MAX_NOTAM_BYTES: u64 = 32 << 20;

/// Etwas, das die App laden und in den Arbeitsordner legen soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedRequest {
    /// Adresse.
    pub url: String,
    /// Wert für den Kopf `Accept` der Anfrage.
    pub accept: &'static str,
    /// Name der Datei im Arbeitsordner.
    pub file_name: String,
    /// Mehr als so viele Byte gehören nicht in den Arbeitsordner.
    pub max_bytes: u64,
}

/// Antwort auf `notam.feed.plan`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeedPlan {
    /// Was jetzt zu laden ist; leer, wenn nichts fällig ist.
    pub requests: Vec<FeedRequest>,
    /// Wann die App frühestens wieder fragen soll.
    pub next_check: Duration,
}

/// Was aus dem Geladenen geworden ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeedProgress {
    /// Es fehlt noch etwas; `plan` nennt es.
    Continue,
    /// Die Ablage hat nichts Neueres als das Gerät.
    Unchanged,
    /// Ein neues Paket liegt geprüft in der Paketablage.
    Installed {
        /// Name seines Ordners, etwa `notam-de-2026-12-27.2347`.
        package: String,
    },
}

/// Stand des Holens für die Anzeige.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FeedStatus {
    /// Wie lange das letzte Nachsehen ohne Fehler her ist.
    pub checked: Option<Duration>,
    /// Fehlversuche in Folge seit dem letzten Erfolg.
    pub failures: u32,
    /// Was beim letzten Versuch schiefging, wenn er scheiterte.
    pub problem: Option<String>,
}

impl FeedStatus {
    /// Der Stand in einem Satz; `None`, solange noch nie nachgesehen
    /// wurde.
    #[must_use]
    pub fn line(&self) -> Option<String> {
        match (&self.problem, self.checked) {
            (Some(problem), _) => Some(format!("Holen gescheitert: {problem}")),
            (None, Some(age)) => Some(format!(
                "Zuletzt nach neuen NOTAMs gesehen vor {}",
                crate::weather::age_text(age)
            )),
            (None, None) => None,
        }
    }
}

/// Wo das Holen gerade steht.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum Stage {
    /// Nichts unterwegs.
    #[default]
    Idle,
    /// Der Stand der Ablage ist verlangt.
    Head,
    /// Manifest und Signatur des Standes sind verlangt.
    Manifest { head: String },
    /// Die Datei mit den NOTAMs ist verlangt.
    Notams { head: String, bytes: u64 },
}

/// Das Holen des NOTAM-Pakets: was fällig ist und wie es zuletzt ausging.
#[derive(Debug, Clone, Default)]
pub struct NotamFeed {
    stage: Stage,
    /// Auf der monotonen Uhr: Vorher wird nichts verlangt.
    not_before: Option<Duration>,
    /// Auf der monotonen Uhr: das letzte Nachsehen ohne Fehler.
    checked_at: Option<Duration>,
    failures: u32,
    problem: Option<String>,
    /// Der Stand der Ablage, der auf dem Gerät ist oder nichts Neueres
    /// brachte.
    seen_head: Option<String>,
    /// Ob die App je gefragt hat, was zu laden ist. Eine App ohne Zugang
    /// zur Ablage fragt nie.
    asked: bool,
}

fn io_error(path: &Path, err: &std::io::Error) -> CoreError {
    CoreError::Package(PackageError::Io {
        path: path.to_owned(),
        detail: err.to_string(),
    })
}

fn file_url(head: &str, file: &str) -> String {
    format!("{FEED_API}/contents/{FEED_FOLDER}/{file}?ref={head}")
}

/// Ob `text` die Kennung eines Standes ist: 40 bis 64 Hex-Zeichen.
fn is_head(text: &str) -> bool {
    (40..=64).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Ob `text` als Teil eines Ordnernamens taugt.
fn plain(text: &str, extra: &[u8]) -> bool {
    !text.is_empty()
        && text.len() <= 32
        && !text.contains("..")
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || extra.contains(&b))
}

/// Name des Ordners, den ein NOTAM-Paket in der Paketablage bekommt.
fn package_name(manifest: &Manifest) -> Result<String, CoreError> {
    let region = manifest.region.to_ascii_lowercase();
    if !plain(&region, b"") || !plain(&manifest.version, b"-.") {
        return Err(CoreError::NotNotams);
    }
    Ok(format!(
        "{NOTAM_PACKAGE_PREFIX}{region}-{}",
        manifest.version
    ))
}

/// Die eine Datei eines NOTAM-Pakets laut Manifest, sonst ein Fehler.
fn notam_file_bytes(manifest: &Manifest) -> Result<u64, CoreError> {
    match manifest.files.as_slice() {
        [file] if file.path == NOTAM_FILE && file.bytes <= MAX_NOTAM_BYTES => Ok(file.bytes),
        _ => Err(CoreError::NotNotams),
    }
}

impl NotamFeed {
    /// Sagt, was die App jetzt laden soll. `now` ist die monotone Uhr der
    /// App. Der Arbeitsordner `staging` gehört dem Holen allein; beginnt
    /// eine neue Runde, wird er geleert.
    ///
    /// Mit `eager` fragt die App, wenn sie wieder nach vorn kommt: Dann
    /// gilt die Frist [`CHECK_EVERY`] nicht, wohl aber die Wartezeit nach
    /// einem Fehlversuch und der Abstand [`EAGER_GAP`].
    pub fn plan(
        &mut self,
        now: Duration,
        staging: &Path,
        eager: bool,
    ) -> Result<FeedPlan, CoreError> {
        self.asked = true;
        if self.stage == Stage::Idle {
            let skip_wait = eager
                && self.failures == 0
                && self
                    .checked_at
                    .is_none_or(|at| now.saturating_sub(at) >= EAGER_GAP);
            if !skip_wait
                && let Some(wait) = self.not_before.and_then(|until| until.checked_sub(now))
                && !wait.is_zero()
            {
                return Ok(FeedPlan {
                    requests: Vec::new(),
                    next_check: wait,
                });
            }
            match std::fs::remove_dir_all(staging) {
                Ok(()) => {}
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(io_error(staging, &err)),
            }
            self.stage = Stage::Head;
        }
        std::fs::create_dir_all(staging).map_err(|err| io_error(staging, &err))?;

        let requests = match &self.stage {
            Stage::Idle => Vec::new(),
            Stage::Head => vec![FeedRequest {
                url: format!("{FEED_API}/commits/{FEED_BRANCH}"),
                accept: ACCEPT_HEAD,
                file_name: HEAD_FILE.to_owned(),
                max_bytes: MAX_HEAD_BYTES,
            }],
            Stage::Manifest { head } => vec![
                FeedRequest {
                    url: file_url(head, MANIFEST_FILE),
                    accept: ACCEPT_FILE,
                    file_name: MANIFEST_FILE.to_owned(),
                    max_bytes: MAX_MANIFEST_BYTES,
                },
                FeedRequest {
                    url: file_url(head, SIGNATURE_FILE),
                    accept: ACCEPT_FILE,
                    file_name: SIGNATURE_FILE.to_owned(),
                    max_bytes: MAX_SIGNATURE_BYTES,
                },
            ],
            Stage::Notams { head, bytes } => vec![FeedRequest {
                url: file_url(head, NOTAM_FILE),
                accept: ACCEPT_FILE,
                file_name: NOTAM_FILE.to_owned(),
                max_bytes: *bytes,
            }],
        };
        Ok(FeedPlan {
            requests,
            next_check: Duration::ZERO,
        })
    }

    /// Liest, was die App seit dem letzten [`NotamFeed::plan`] in den
    /// Arbeitsordner gelegt hat, und geht einen Schritt weiter.
    ///
    /// `current` ist die Version des geladenen NOTAM-Pakets, wenn eines
    /// geladen ist; ein Paket der Ablage, das nicht neuer ist, wird nicht
    /// geholt. Ein neues Paket wandert erst nach voller Prüfung gegen
    /// `trusted_keys` und die Schlüssel des Laufs nach `library_root`.
    /// Jeder Fehler zählt als Fehlversuch und beendet die Runde.
    pub fn advance(
        &mut self,
        now: Duration,
        staging: &Path,
        library_root: &Path,
        trusted_keys: &[[u8; 32]],
        current: Option<&str>,
    ) -> Result<FeedProgress, CoreError> {
        match self.step(now, staging, library_root, trusted_keys, current) {
            Ok(progress) => Ok(progress),
            Err(err) => {
                self.fail(now, RETRY_FIRST, err.to_string());
                Err(err)
            }
        }
    }

    fn step(
        &mut self,
        now: Duration,
        staging: &Path,
        library_root: &Path,
        trusted_keys: &[[u8; 32]],
        current: Option<&str>,
    ) -> Result<FeedProgress, CoreError> {
        match std::mem::take(&mut self.stage) {
            Stage::Idle => Ok(FeedProgress::Unchanged),
            Stage::Head => {
                let path = staging.join(HEAD_FILE);
                let text = std::fs::read_to_string(&path).map_err(|err| io_error(&path, &err))?;
                let head = text.trim();
                if !is_head(head) {
                    return Err(CoreError::FeedAnswer);
                }
                if self.seen_head.as_deref() == Some(head) {
                    self.settle(now);
                    return Ok(FeedProgress::Unchanged);
                }
                self.stage = Stage::Manifest {
                    head: head.to_owned(),
                };
                Ok(FeedProgress::Continue)
            }
            Stage::Manifest { head } => {
                let manifest = read_manifest(staging, trusted_keys)?;
                let bytes = notam_file_bytes(&manifest)?;
                package_name(&manifest)?;
                let newer = current.is_none_or(|current| {
                    compare_versions(&manifest.version, current) == Ordering::Greater
                });
                if !newer {
                    self.seen_head = Some(head);
                    self.settle(now);
                    return Ok(FeedProgress::Unchanged);
                }
                self.stage = Stage::Notams { head, bytes };
                Ok(FeedProgress::Continue)
            }
            Stage::Notams { head, .. } => {
                let _ = std::fs::remove_file(staging.join(HEAD_FILE));
                let manifest = open_checked(staging, trusted_keys, FileCheck::Full)?;
                notam_file_bytes(&manifest)?;
                let name = package_name(&manifest)?;
                // Ein Paket, dessen Datei sich nicht lesen lässt, kommt gar
                // nicht erst in die Paketablage.
                let path = staging.join(NOTAM_FILE);
                let json = std::fs::read_to_string(&path).map_err(|err| io_error(&path, &err))?;
                ofd_notam::NotamFile::parse(&json)?;
                std::fs::create_dir_all(library_root)
                    .map_err(|err| io_error(library_root, &err))?;
                let target = library_root.join(&name);
                if target.exists() {
                    // Unter dem Namen liegt schon etwas: dasselbe Paket
                    // oder der Rest eines früheren Versuchs. Das frisch
                    // geprüfte ersetzt es.
                    std::fs::remove_dir_all(&target).map_err(|err| io_error(&target, &err))?;
                }
                std::fs::rename(staging, &target).map_err(|err| io_error(&target, &err))?;
                self.seen_head = Some(head);
                self.settle(now);
                Ok(FeedProgress::Installed { package: name })
            }
        }
    }

    /// Ein Abruf ist gescheitert. `status` ist der Status der Antwort, wenn
    /// es eine gab, `retry_after` die Wartezeit, die die Ablage nennt.
    pub fn failed(&mut self, status: Option<u16>, retry_after: Option<Duration>, now: Duration) {
        let (floor, problem) = match status {
            Some(code @ (401 | 403)) => (
                REFUSED_WAIT,
                format!("Die Ablage lehnt den Zugang ab (Status {code})."),
            ),
            Some(404) => (
                RETRY_FIRST,
                // Ein privates Repository meldet sich so auch dann, wenn der
                // Zugang es nicht lesen darf.
                "Die Ablage ist nicht zu finden, oder der Zugang reicht nicht (Status 404)."
                    .to_owned(),
            ),
            Some(code) => (
                RETRY_FIRST,
                format!("Die Ablage antwortet mit Status {code}."),
            ),
            None => (RETRY_FIRST, "Die Ablage ist nicht erreichbar.".to_owned()),
        };
        // Was die Ablage verlangt, gilt; mehr als ein Tag ist aber ein
        // Fehler in der Antwort.
        let asked = retry_after
            .unwrap_or_default()
            .min(Duration::from_secs(86_400));
        self.fail(now, floor.max(asked), problem);
    }

    fn fail(&mut self, now: Duration, floor: Duration, problem: String) {
        self.stage = Stage::Idle;
        self.failures = self.failures.saturating_add(1).min(32);
        let doubled = RETRY_FIRST
            .checked_mul(1u32 << (self.failures - 1).min(15))
            .unwrap_or(RETRY_MAX)
            .min(RETRY_MAX);
        self.not_before = Some(now.saturating_add(doubled.max(floor)));
        self.problem = Some(problem);
    }

    /// Eine Runde ist ohne Fehler zu Ende.
    fn settle(&mut self, now: Duration) {
        self.stage = Stage::Idle;
        self.failures = 0;
        self.problem = None;
        self.checked_at = Some(now);
        self.not_before = Some(now.saturating_add(CHECK_EVERY));
    }

    /// Ob die App das Paket selbst holt: ob sie je gefragt hat, was zu
    /// laden ist.
    #[must_use]
    pub fn asked(&self) -> bool {
        self.asked
    }

    /// Der Stand für die Anzeige.
    #[must_use]
    pub fn status(&self, now: Duration) -> FeedStatus {
        FeedStatus {
            checked: self.checked_at.map(|at| now.saturating_sub(at)),
            failures: self.failures,
            problem: self.problem.clone(),
        }
    }
}
