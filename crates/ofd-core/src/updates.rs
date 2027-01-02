//! Die Daten von selbst aktuell halten (APP-008).
//!
//! Ein Lauf ohne Mensch veröffentlicht Navigationsdaten und Luftfahrtlayer,
//! sobald die Quelle sich geändert hat (APP-005,
//! [decisions/0014](../../../docs/decisions/0014-luftfahrtdaten-im-takt.md)).
//! Der Kern lädt selbst nichts aus dem Netz; das tut die App. Er entscheidet,
//! wann nachzusehen ist, was zu laden ist und was nur angeboten wird:
//!
//! 1. Die App fragt mit [`Updates::plan`]. Ist das Nachsehen fällig, holt
//!    sie die Liste der Ablage ([`crate::install::CATALOG_URL`]) und gibt
//!    sie mit [`Updates::catalog`] zurück.
//! 2. Der Kern nennt die Pakete, die die App von selbst lädt: Navigationsdaten
//!    und Luftfahrtlayer, immer als Paar gleichen Stands und nie einen
//!    älteren Stand als den auf dem Gerät. Die App lädt sie auf dem Weg, den
//!    es für Pakete schon gibt ([`crate::install`]), und meldet mit
//!    [`Updates::loaded`], dass sie fertig ist, oder mit
//!    [`Updates::failed`], dass es nicht ging.
//! 3. Große Pakete (Basiskarte, Gelände, Schummerung) lädt die App nie
//!    ungefragt. Der Kern bietet sie als Meldung an ([`Updates::offers`]),
//!    und der Pilot wählt „Laden“ oder „Später“.
//!
//! Wann ein geladener Stand gilt, entscheidet nicht dieses Modul, sondern
//! [`crate::library::Library`] (das Paar) und [`crate::Core::adopt_library`]
//! (nie im Flug).

use std::cmp::Ordering;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::command::CoreError;
use crate::install::Release;
use crate::library::{Library, PackageId, PackageKind, compare_versions};
use crate::messages::{Message, MessageAction, MessageButton, MessageKind, MessageTone};
use crate::wording;

/// So oft sieht die App nach, wenn alles klappt. Der Lauf veröffentlicht
/// höchstens zweimal am Tag; die Liste der Ablage ist eine kleine Anfrage,
/// und GitHub erlaubt ohne Anmeldung 60 davon je Stunde und Anschluss.
pub const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);

/// Wartezeit nach dem ersten Fehlversuch; sie verdoppelt sich je Versuch.
pub const RETRY_FIRST: Duration = Duration::from_secs(60);

/// Länger als so wartet der Kern nach einem Fehlversuch nicht.
pub const RETRY_MAX: Duration = Duration::from_secs(30 * 60);

/// Wartezeit, wenn die Ablage die Anfrage ablehnt, etwa weil von diesem
/// Anschluss zu viele kamen. Das wird durch schnelles Wiederholen nicht
/// besser.
pub const REFUSED_WAIT: Duration = Duration::from_secs(60 * 60);

/// So bald fragt die App wieder, wenn gerade nichts zu holen ist, aber etwas
/// wartet: auf WLAN oder auf das Ende eines Flugs.
pub const ASK_AGAIN: Duration = Duration::from_secs(60);

/// Hat die App so viele Tage nicht nachsehen können, sagt das Briefing es.
pub const UNCHECKED_AFTER_DAYS: i64 = 7;

/// Nach „Später“ bietet die App dasselbe Paket so viele Tage nicht wieder an.
pub const POSTPONE_DAYS: i64 = 7;

/// So lange steht nach einem Wechsel der Daten die Meldung dazu.
pub const UPDATED_NOTICE: Duration = Duration::from_secs(120);

/// Überschrift des Abschnitts unter „Einstellungen“, „Daten“.
pub const SETTING_HEADER: &str = "Von selbst aktuell";

/// Der Schalter unter „Einstellungen“, „Daten“.
pub const WIFI_ONLY_LABEL: &str = "Nur im WLAN laden";

/// Was unter dem Schalter steht.
pub const SETTING_NOTE: &str = "Navigationsdaten und Luftfahrtlayer lädt die App von selbst, sobald es Netz gibt; zusammen sind das unter 20 MB. Ein neuer Stand gilt nie im Flug, sondern erst am Boden. Große Pakete wie die Basiskarte bietet die App nur an und lädt sie erst auf „Laden“.";

/// Was die App sagt, wenn auf der Ablage nichts Neueres liegt. Nicht
/// „aktuell“: Auch der neueste Stand kann alt sein, und das Alter steht
/// daneben.
const NOTHING_NEWER: &str = "Kein neuerer Stand";

const SECONDS_PER_DAY: i64 = 86_400;
const SNAPSHOT_FORMAT: u32 = 1;

/// Antwort auf `updates.plan`, `updates.catalog` und `updates.loaded`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdatePlan {
    /// Ob die App jetzt die Liste der Ablage holen und mit
    /// `updates.catalog` zurückgeben soll.
    pub fetch_catalog: bool,
    /// Die Pakete, die die App jetzt lädt und einrichtet, in dieser
    /// Reihenfolge; danach `updates.loaded`.
    pub load: Vec<String>,
    /// Wann die App frühestens wieder fragen soll.
    pub next_check: Duration,
}

/// Ein großes Paket, zu dem es auf der Ablage ein neueres gibt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offer {
    /// Das neuere Paket.
    pub id: PackageId,
    /// So viel wird höchstens geladen.
    pub bytes: u64,
}

/// Stand des Nachsehens für die Anzeige unter „Einstellungen“.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UpdateStatus {
    /// Der Stand in einem Satz.
    pub line: String,
    /// Was beim letzten Versuch schiefging, wenn er scheiterte.
    pub problem: Option<String>,
    /// Ob die App nur im WLAN lädt.
    pub wifi_only: bool,
    /// Ob die App die Daten selbst holt: ob sie je gefragt hat.
    pub fetches: bool,
}

/// Wo das Nachsehen gerade steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Stage {
    /// Nichts unterwegs.
    #[default]
    Idle,
    /// Die App holt die Liste der Ablage.
    Catalog,
    /// Die App lädt die genannten Pakete.
    Loading,
}

/// Was über einen Neustart hinweg bleibt.
#[derive(Serialize, Deserialize)]
struct Snapshot {
    format: u32,
    wifi_only: bool,
    /// Das letzte Nachsehen ohne Fehler, Sekunden seit 1970.
    #[serde(default)]
    checked: Option<i64>,
    /// Ob beim letzten Nachsehen etwas zu laden blieb.
    #[serde(default)]
    unfinished: bool,
    /// „Später“: Name des Pakets und wann, Sekunden seit 1970.
    #[serde(default)]
    postponed: Vec<(String, i64)>,
}

/// Das Nachsehen nach neuen Paketen: was fällig ist, was zu laden ist und
/// wie es zuletzt ausging.
#[derive(Debug, Clone, Default)]
pub struct Updates {
    stage: Stage,
    /// Auf der monotonen Uhr: Vorher wird nach einem Fehlversuch nichts
    /// verlangt.
    not_before: Option<Duration>,
    /// Das letzte Nachsehen ohne Fehler, Sekunden seit 1970. Es übersteht
    /// den Neustart, damit die App nicht bei jedem Start fragt und das
    /// Briefing weiß, wie lange niemand nachgesehen hat.
    checked: Option<i64>,
    /// Ob etwas zu laden blieb; dann sieht die App beim nächsten Start
    /// sofort wieder nach.
    unfinished: bool,
    failures: u32,
    problem: Option<String>,
    wifi_only: bool,
    /// Die Pakete, die die App von selbst lädt, in der Reihenfolge des
    /// Ladens.
    pending: Vec<PackageId>,
    /// Was dem Piloten angeboten wird.
    offers: Vec<Offer>,
    postponed: Vec<(String, i64)>,
    /// Ob die App je gefragt hat. Das CLI fragt nie.
    asked: bool,
}

/// Eine Größe in Worten, wie die Einstellungen sie nennen: `3,1 GB`,
/// `95 MB`.
#[must_use]
pub fn size_text(bytes: u64) -> String {
    const MB: u64 = 1_000_000;
    const GB: u64 = 1_000_000_000;
    if bytes >= GB {
        // Auf eine Stelle nach dem Komma, kaufmännisch gerundet.
        let tenths = (bytes + GB / 20) / (GB / 10);
        format!("{},{} GB", tenths / 10, tenths % 10)
    } else if bytes >= MB {
        format!("{} MB", (bytes + MB / 2) / MB)
    } else {
        format!("{} kB", bytes.div_ceil(1000))
    }
}

/// Das Datum in einer Version wie `2026-12-28.1` als `28.12.2026`; sonst die
/// Version selbst.
#[must_use]
pub fn version_date(version: &str) -> String {
    let date = version.get(..10).and_then(|text| {
        let mut parts = text.split('-');
        let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
        let digits = |text: &str, len: usize| {
            text.len() == len && text.bytes().all(|byte| byte.is_ascii_digit())
        };
        (digits(year, 4) && digits(month, 2) && digits(day, 2))
            .then(|| format!("{day}.{month}.{year}"))
    });
    date.unwrap_or_else(|| version.to_owned())
}

/// Die Pakete aus `releases`, die die App von selbst lädt: je Region
/// Navigationsdaten und Luftfahrtlayer, wenn die Ablage beide im selben
/// Stand hat und dieser Stand neuer ist als die Navigationsdaten auf dem
/// Gerät. Fehlt zum neuesten Stand auf dem Gerät nur der Layer, wird er
/// nachgeholt. Der Layer steht vorn: Mit den Navigationsdaten ist das Paar
/// dann vollständig.
fn aero_updates(releases: &[Release], library: &Library) -> Vec<PackageId> {
    let installed = |id: &PackageId| library.packages().iter().any(|package| package.id == *id);
    let mut wanted = Vec::new();
    for navdata in releases
        .iter()
        .filter(|release| release.id.kind == PackageKind::Navdata)
    {
        let Some(layer) = releases.iter().find(|release| {
            release.id.kind == PackageKind::AeroLayer
                && release.id.region == navdata.id.region
                && release.id.version == navdata.id.version
        }) else {
            // Der Lauf legt erst den Layer ab, dann die Navigationsdaten.
            // Ein halbes Paar ist ein Stand im Entstehen; die App wartet.
            continue;
        };
        let newest_on_device = library
            .packages()
            .iter()
            .filter(|package| {
                package.id.kind == PackageKind::Navdata && package.id.region == navdata.id.region
            })
            .map(|package| package.id.version.as_str())
            .max_by(|a, b| compare_versions(a, b));
        // Nie zurück auf einen älteren Stand.
        if newest_on_device
            .is_some_and(|device| compare_versions(&navdata.id.version, device) == Ordering::Less)
        {
            continue;
        }
        for id in [&layer.id, &navdata.id] {
            if !installed(id) {
                wanted.push(id.clone());
            }
        }
    }
    wanted
}

impl Updates {
    /// Liest, was [`Updates::snapshot`] gesichert hat.
    pub fn restored(snapshot: &str) -> Result<Self, CoreError> {
        let unreadable = |detail: String| CoreError::Snapshot { detail };
        let saved: Snapshot =
            serde_json::from_str(snapshot).map_err(|err| unreadable(err.to_string()))?;
        if saved.format != SNAPSHOT_FORMAT {
            return Err(unreadable(format!("unbekannte Fassung {}", saved.format)));
        }
        Ok(Self {
            wifi_only: saved.wifi_only,
            checked: saved.checked,
            unfinished: saved.unfinished,
            postponed: saved.postponed,
            ..Self::default()
        })
    }

    /// Sichert die Wahl „Nur im WLAN laden“, das letzte Nachsehen und was
    /// der Pilot auf später verschoben hat.
    #[must_use]
    pub fn snapshot(&self) -> String {
        let snapshot = Snapshot {
            format: SNAPSHOT_FORMAT,
            wifi_only: self.wifi_only,
            checked: self.checked,
            unfinished: self.unfinished,
            postponed: self.postponed.clone(),
        };
        // Zahlen, Wahrheitswerte und Namen lassen sich immer schreiben; der
        // leere Text wäre beim Lesen ein Fehler und kein falscher Stand.
        serde_json::to_string(&snapshot).unwrap_or_default()
    }

    /// Übernimmt einen gesicherten Stand in das laufende Nachsehen.
    pub(crate) fn restore(&mut self, saved: Self) {
        self.wifi_only = saved.wifi_only;
        self.checked = saved.checked;
        self.unfinished = saved.unfinished;
        self.postponed = saved.postponed;
    }

    /// Merkt sich, dass eine App fragt, auch wenn sie gerade kein Netz hat.
    pub(crate) fn asked(&mut self) {
        self.asked = true;
    }

    /// Ob die App nur im WLAN lädt.
    #[must_use]
    pub fn wifi_only(&self) -> bool {
        self.wifi_only
    }

    /// Setzt „Nur im WLAN laden“.
    pub fn set_wifi_only(&mut self, on: bool) {
        self.wifi_only = on;
    }

    /// Sagt, was die App jetzt tun soll. `now` ist die monotone Uhr der App,
    /// `unix` die Uhrzeit in Sekunden seit 1970. `expensive` sagt, ob die
    /// Verbindung nach Menge kostet (Mobilfunk, persönlicher Hotspot).
    ///
    /// Die Liste der Ablage holt die App auch über Mobilfunk; sie ist klein.
    /// Pakete lädt sie dort nur, wenn „Nur im WLAN laden“ aus ist.
    pub fn plan(&mut self, now: Duration, unix: i64, expensive: bool) -> UpdatePlan {
        self.asked = true;
        if self.stage != Stage::Idle {
            // Die App ist noch am Holen oder Laden; sie meldet sich.
            return UpdatePlan {
                next_check: ASK_AGAIN,
                ..UpdatePlan::default()
            };
        }
        if let Some(wait) = self.not_before.and_then(|until| until.checked_sub(now))
            && !wait.is_zero()
        {
            return UpdatePlan {
                next_check: wait,
                ..UpdatePlan::default()
            };
        }
        if !self.pending.is_empty() {
            if self.wifi_only && expensive {
                return UpdatePlan {
                    next_check: ASK_AGAIN,
                    ..UpdatePlan::default()
                };
            }
            self.stage = Stage::Loading;
            return UpdatePlan {
                load: self.pending.iter().map(PackageId::name).collect(),
                ..UpdatePlan::default()
            };
        }
        // Steht die Uhr vor dem letzten Nachsehen, ist ihr nicht zu trauen.
        let since = self
            .checked
            .map(|at| unix - at)
            .filter(|elapsed| *elapsed >= 0);
        let due = self.unfinished
            || since.is_none_or(|elapsed| elapsed >= CHECK_EVERY.as_secs().cast_signed());
        if due {
            self.stage = Stage::Catalog;
            return UpdatePlan {
                fetch_catalog: true,
                ..UpdatePlan::default()
            };
        }
        let elapsed = Duration::from_secs(since.unwrap_or(0).unsigned_abs());
        UpdatePlan {
            next_check: CHECK_EVERY.saturating_sub(elapsed).max(ASK_AGAIN),
            ..UpdatePlan::default()
        }
    }

    /// Nimmt die Liste der Ablage an, wie [`crate::install::parse_catalog`]
    /// sie gelesen hat, und bestimmt, was zu laden und was anzubieten ist.
    /// Das Nachsehen gilt damit als gelungen.
    pub fn catalog(&mut self, releases: &[Release], library: &Library, unix: i64) {
        self.stage = Stage::Idle;
        self.failures = 0;
        self.problem = None;
        self.not_before = None;
        self.checked = Some(unix);
        self.pending = aero_updates(releases, library);
        self.unfinished = !self.pending.is_empty();
        self.postponed
            .retain(|(_, at)| unix - at < POSTPONE_DAYS * SECONDS_PER_DAY && unix >= *at);
        self.offers = releases
            .iter()
            .filter(|release| {
                matches!(
                    release.id.kind,
                    PackageKind::BaseMap | PackageKind::Terrain | PackageKind::Hillshade
                )
            })
            .filter(|release| {
                // Angeboten wird nur ein neueres Paket zu einem, das schon
                // da ist. Das erste Laden wählt der Pilot unter
                // „Einstellungen“.
                library
                    .packages()
                    .iter()
                    .filter(|package| {
                        package.id.kind == release.id.kind && package.id.region == release.id.region
                    })
                    .map(|package| package.id.version.as_str())
                    .max_by(|a, b| compare_versions(a, b))
                    .is_some_and(|device| {
                        compare_versions(&release.id.version, device) == Ordering::Greater
                    })
            })
            .filter(|release| {
                let name = release.id.name();
                !self
                    .postponed
                    .iter()
                    .any(|(postponed, _)| *postponed == name)
            })
            .map(|release| Offer {
                id: release.id.clone(),
                bytes: release.total_bytes(),
            })
            .collect();
    }

    /// Die App hat geladen und eingerichtet, was [`UpdatePlan::load`]
    /// nannte. Was davon nicht in der Ablage des Geräts steht, bleibt zu
    /// laden.
    pub fn loaded(&mut self, library: &Library, now: Duration) {
        self.stage = Stage::Idle;
        self.pending
            .retain(|id| !library.packages().iter().any(|package| package.id == *id));
        self.unfinished = !self.pending.is_empty();
        if self.pending.is_empty() {
            self.failures = 0;
            self.problem = None;
        } else {
            // Die App meldet fertig, aber ein Paket ist nicht angekommen.
            // Das zählt als Fehlversuch, sonst lüde sie ohne Pause wieder.
            self.failed(
                None,
                None,
                Some("Ein geladenes Paket ist nicht in der Ablage angekommen.".to_owned()),
                now,
            );
        }
    }

    /// Ein Abruf oder ein Paket ist gescheitert. `status` ist der Status der
    /// Antwort, wenn es eine gab, `retry_after` die Wartezeit, die die
    /// Ablage nennt, `detail` der Grund, wenn der Kern ein Paket abgelehnt
    /// hat.
    pub fn failed(
        &mut self,
        status: Option<u16>,
        retry_after: Option<Duration>,
        detail: Option<String>,
        now: Duration,
    ) {
        let (floor, problem) = match (status, detail) {
            (Some(code @ (403 | 429)), _) => (
                REFUSED_WAIT,
                format!("Die Ablage nimmt gerade keine Anfragen an (Status {code})."),
            ),
            (Some(code), _) => (
                RETRY_FIRST,
                format!("Die Ablage antwortet mit Status {code}."),
            ),
            (None, Some(detail)) => (RETRY_FIRST, detail),
            (None, None) => (RETRY_FIRST, "Die Ablage ist nicht erreichbar.".to_owned()),
        };
        // Was die Ablage verlangt, gilt; mehr als ein Tag ist aber ein
        // Fehler in der Antwort.
        let asked = retry_after
            .unwrap_or_default()
            .min(Duration::from_secs(86_400));
        self.stage = Stage::Idle;
        self.failures = self.failures.saturating_add(1).min(32);
        let doubled = RETRY_FIRST
            .checked_mul(1_u32 << (self.failures - 1).min(15))
            .unwrap_or(RETRY_MAX)
            .min(RETRY_MAX);
        self.not_before = Some(now.saturating_add(doubled.max(floor).max(asked)));
        self.problem = Some(problem);
    }

    /// „Später“: Das Paket wird [`POSTPONE_DAYS`] Tage nicht wieder
    /// angeboten.
    pub fn postpone(&mut self, package: &str, unix: i64) {
        if self.take_offer(package) {
            self.postponed.push((package.to_owned(), unix));
        }
    }

    /// „Laden“: Die App lädt das Paket; das Angebot ist damit erledigt.
    /// `false`, wenn es kein solches Angebot gibt.
    pub fn take_offer(&mut self, package: &str) -> bool {
        let before = self.offers.len();
        self.offers.retain(|offer| offer.id.name() != package);
        self.offers.len() != before
    }

    /// Was dem Piloten angeboten wird.
    #[must_use]
    pub fn offers(&self) -> &[Offer] {
        &self.offers
    }

    /// Wie viele ganze Tage das letzte Nachsehen ohne Fehler her ist, wenn
    /// die App die Daten selbst holt und es mehr als
    /// [`UNCHECKED_AFTER_DAYS`] sind. Hat sie noch nie nachgesehen, zählt
    /// das nicht: Dann sagt das Alter der Daten, was zu sagen ist.
    #[must_use]
    pub fn unchecked_days(&self, unix: i64) -> Option<i64> {
        let days = (unix - self.checked?) / SECONDS_PER_DAY;
        (self.asked && days > UNCHECKED_AFTER_DAYS).then_some(days)
    }

    /// Was die Meldung zu alten Luftfahrtdaten in ihrer zweiten Zeile sagt,
    /// wenn die App weiß, dass es nichts Neueres gibt: „Kein neuerer Stand,
    /// nachgesehen vor 12 min“. Sonst nichts, und die Meldung nennt wie
    /// bisher die Einstellungen: wenn die App noch nie nachgesehen hat, das
    /// letzte Nachsehen gescheitert ist oder länger als
    /// [`UNCHECKED_AFTER_DAYS`] her ist, oder ein neuerer Stand gerade
    /// geladen wird.
    #[must_use]
    pub fn nothing_newer(&self, unix: i64) -> Option<String> {
        let at = self.checked?;
        if self.problem.is_some() || !self.pending.is_empty() {
            return None;
        }
        let seconds = (unix - at).max(0);
        if seconds > UNCHECKED_AFTER_DAYS * SECONDS_PER_DAY {
            return None;
        }
        let age = Duration::from_secs(seconds.unsigned_abs());
        Some(if age < Duration::from_secs(60) {
            format!("{NOTHING_NEWER}, gerade nachgesehen")
        } else {
            format!(
                "{NOTHING_NEWER}, nachgesehen vor {}",
                crate::weather::age_text(age)
            )
        })
    }

    /// Der Stand für die Anzeige. `waiting` nennt die Version eines
    /// geladenen Stands, der auf das Ende des Flugs wartet.
    #[must_use]
    pub fn status(&self, unix: i64, expensive: bool, waiting: Option<&str>) -> UpdateStatus {
        let checked = self.checked.map(|at| {
            let age = Duration::from_secs((unix - at).max(0).unsigned_abs());
            if age < Duration::from_secs(60) {
                "Gerade nach neuen Daten gesehen".to_owned()
            } else {
                format!(
                    "Zuletzt nach neuen Daten gesehen vor {}",
                    crate::weather::age_text(age)
                )
            }
        });
        let pending = self
            .pending
            .iter()
            .find(|id| id.kind == PackageKind::Navdata)
            .or(self.pending.first())
            .map(|id| version_date(&id.version));
        let state = if let Some(version) = waiting {
            format!(
                "Stand {} ist geladen und gilt nach dem Flug",
                version_date(version)
            )
        } else if let Some(date) = pending {
            if self.wifi_only && expensive {
                format!("Stand {date} wird im WLAN geladen")
            } else {
                format!("Stand {date} wird geladen")
            }
        } else if self.checked.is_some() {
            format!("{NOTHING_NEWER} verfügbar")
        } else {
            "Noch nicht nach neuen Daten gesehen".to_owned()
        };
        let line = match (&self.problem, checked) {
            (Some(problem), _) => format!("Nachsehen gescheitert: {problem}"),
            (None, Some(checked)) => format!("{checked} · {state}"),
            (None, None) => state,
        };
        UpdateStatus {
            line,
            problem: self.problem.clone(),
            wifi_only: self.wifi_only,
            fetches: self.asked,
        }
    }
}

/// Die Meldung zu einem Angebot: „Neue Basiskarte verfügbar“ mit „Laden“
/// und „Später“.
#[must_use]
pub fn offer_message(offer: &Offer) -> Message {
    let title = match offer.id.kind {
        PackageKind::BaseMap => "Neue Basiskarte verfügbar",
        PackageKind::Terrain => "Neues Gelände verfügbar",
        PackageKind::Hillshade => "Neue Geländeschummerung verfügbar",
        PackageKind::Navdata | PackageKind::AeroLayer => "Neue Luftfahrtdaten verfügbar",
    };
    let name = offer.id.name();
    Message {
        kind: MessageKind::Data,
        key: format!("offer:{name}"),
        tone: MessageTone::Plain,
        acknowledged: false,
        title: title.to_owned(),
        detail: Some(format!(
            "{} · Stand {}",
            size_text(offer.bytes),
            version_date(&offer.id.version)
        )),
        note: None,
        contact: None,
        frequency: None,
        action: MessageAction::LoadPackage {
            package: name.clone(),
        },
        action_label: Some(wording::LOAD),
        second: Some(MessageButton {
            label: wording::LATER,
            action: MessageAction::PostponePackage { package: name },
        }),
        rank: crate::messages::RANK_DATA,
    }
}

/// Die Meldung nach einem Wechsel der Luftfahrtdaten.
#[must_use]
pub fn updated_message(as_of: Option<ofd_navdata::CalendarDate>) -> Message {
    Message {
        kind: MessageKind::Data,
        key: "data-updated".to_owned(),
        tone: MessageTone::Plain,
        acknowledged: false,
        title: "Luftfahrtdaten aktualisiert".to_owned(),
        detail: as_of.map(|date| format!("Stand {}", crate::time::german_date(date))),
        note: None,
        contact: None,
        frequency: None,
        action: MessageAction::None,
        action_label: None,
        second: None,
        rank: crate::messages::RANK_DATA,
    }
}

#[cfg(test)]
mod tests {
    use super::{size_text, version_date};

    /// APP-008: Größen und Stände stehen so da, wie ein Mensch sie liest.
    #[test]
    fn app_008_sizes_and_dates_in_words() {
        assert_eq!(size_text(3_085_000_000), "3,1 GB");
        assert_eq!(size_text(1_000_000_000), "1,0 GB");
        assert_eq!(size_text(999_400_000), "999 MB");
        assert_eq!(size_text(12_537_532), "13 MB");
        assert_eq!(size_text(1_000_000), "1 MB");
        assert_eq!(size_text(4_200), "5 kB");
        assert_eq!(size_text(0), "0 kB");
        assert_eq!(version_date("2026-12-28.1"), "28.12.2026");
        assert_eq!(version_date("2026-12-28"), "28.12.2026");
        assert_eq!(version_date("stand-7"), "stand-7");
        assert_eq!(version_date("2026-1-2.1"), "2026-1-2.1");
    }
}
