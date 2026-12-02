//! Das NOTAM, wie der Leser es aus dem Wortlaut gewinnt.

use std::fmt;

use ofd_geo::{LatLon, VerticalLimit};
use ofd_wx::UnixTime;

use crate::qcode::QCode;
use crate::schedule::Schedule;

/// Serie, Nummer und Jahr eines NOTAM, etwa `D4126/26`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NotamId {
    /// Jahr, zweistellig wie im NOTAM.
    pub year: u8,
    /// Buchstabe der Serie.
    pub series: char,
    /// Laufende Nummer in der Serie, 1 bis 9999.
    pub number: u16,
}

impl NotamId {
    /// Liest `A1234/26`. Die Serie ist ein Großbuchstabe, die Nummer hat
    /// vier Ziffern, das Jahr zwei.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let (head, year) = text.split_once('/')?;
        let mut chars = head.chars();
        let series = chars.next().filter(char::is_ascii_uppercase)?;
        let digits = chars.as_str();
        if digits.len() != 4 || year.len() != 2 {
            return None;
        }
        if !digits.bytes().all(|b| b.is_ascii_digit()) || !year.bytes().all(|b| b.is_ascii_digit())
        {
            return None;
        }
        Some(Self {
            year: year.parse().ok()?,
            series,
            number: digits.parse().ok()?,
        })
    }
}

impl fmt::Display for NotamId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{:04}/{:02}", self.series, self.number, self.year)
    }
}

/// Art des NOTAM nach seiner Kopfzeile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotamKind {
    /// `NOTAMN`: ein neues NOTAM.
    New,
    /// `NOTAMR`: ersetzt das genannte NOTAM.
    Replace(Option<NotamId>),
    /// `NOTAMC`: hebt das genannte NOTAM auf.
    Cancel(Option<NotamId>),
}

/// Für welchen Verkehr ein NOTAM gilt (Q-Zeile, drittes Feld).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Traffic {
    /// Für Flüge nach Instrumentenflugregeln.
    pub ifr: bool,
    /// Für Flüge nach Sichtflugregeln.
    pub vfr: bool,
    /// Das NOTAM ist eine Prüfliste (`K`).
    pub checklist: bool,
}

impl Traffic {
    /// Ob das NOTAM nur für Instrumentenflüge gilt.
    #[must_use]
    pub fn ifr_only(self) -> bool {
        self.ifr && !self.vfr
    }
}

/// Worauf sich ein NOTAM bezieht (Q-Zeile, fünftes Feld).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Scope {
    /// `A`: Flugplatz.
    pub aerodrome: bool,
    /// `E`: Strecke.
    pub en_route: bool,
    /// `W`: Navigationswarnung.
    pub warning: bool,
    /// `K`: Prüfliste.
    pub checklist: bool,
}

/// Die Q-Zeile: die Einordnung des NOTAM in festen Feldern.
#[derive(Debug, Clone, PartialEq)]
pub struct QLine {
    /// Fluginformationsgebiet, etwa `EDMM`; `EDXX` steht für mehrere.
    pub fir: String,
    /// Der Q-Code: Gegenstand und Zustand.
    pub code: QCode,
    /// Für welchen Verkehr.
    pub traffic: Traffic,
    /// Zweck, wie er dasteht (`N`, `B`, `O`, `M`, `K` in Kombination).
    pub purpose: String,
    /// Bezug.
    pub scope: Scope,
    /// Untergrenze als Flugfläche, 0 bis 999.
    pub lower_fl: u16,
    /// Obergrenze als Flugfläche, 0 bis 999; 999 heißt unbegrenzt.
    pub upper_fl: u16,
    /// Mittelpunkt des betroffenen Gebiets, auf die Bogenminute genau.
    pub center: Option<LatLon>,
    /// Radius des betroffenen Gebiets in ganzen Seemeilen; 999 steht für
    /// das ganze Fluginformationsgebiet.
    pub radius_nm: Option<u16>,
}

/// Radius in der Q-Zeile, der für „das ganze Gebiet“ steht.
pub const Q_RADIUS_WHOLE_AREA: u16 = 999;

impl QLine {
    /// Ob die Q-Zeile ein umgrenztes Gebiet nennt: einen Mittelpunkt und
    /// einen Radius, der nicht für das ganze Fluginformationsgebiet steht.
    #[must_use]
    pub fn bounded_area(&self) -> Option<(LatLon, u16)> {
        match (self.center, self.radius_nm) {
            (Some(center), Some(radius)) if radius < Q_RADIUS_WHOLE_AREA => Some((center, radius)),
            _ => None,
        }
    }
}

/// Ende der Gültigkeit (Feld C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidityEnd {
    /// Ein fester Zeitpunkt.
    At(UnixTime),
    /// Ein geschätzter Zeitpunkt (`EST`). Das NOTAM gilt darüber hinaus,
    /// bis es ersetzt oder aufgehoben ist.
    Estimated(UnixTime),
    /// Dauerhaft (`PERM`).
    Permanent,
    /// Das Feld fehlt. Der Leser rät kein Ende.
    Unstated,
}

/// Gültigkeit eines NOTAM (Felder B und C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Validity {
    /// Beginn.
    pub from: UnixTime,
    /// Ende.
    pub until: ValidityEnd,
}

impl Validity {
    /// Das Ende als Zeitpunkt, wenn es eines gibt, an dem das NOTAM sicher
    /// nicht mehr gilt. Ein geschätztes, dauerhaftes oder fehlendes Ende
    /// ist keines.
    #[must_use]
    pub fn firm_end(&self) -> Option<UnixTime> {
        match self.until {
            ValidityEnd::At(end) => Some(end),
            ValidityEnd::Estimated(_) | ValidityEnd::Permanent | ValidityEnd::Unstated => None,
        }
    }

    /// Ob das NOTAM zum Zeitpunkt `at` nach den Feldern B und C gilt.
    /// Anfang und Ende zählen dazu. Nach einem geschätzten Ende gilt es
    /// weiter.
    #[must_use]
    pub fn contains(&self, at: UnixTime) -> bool {
        at >= self.from && self.firm_end().is_none_or(|end| at <= end)
    }

    /// Ob die Gültigkeit den Zeitraum von `from` bis `until` berührt.
    #[must_use]
    pub fn overlaps(&self, from: UnixTime, until: UnixTime) -> bool {
        self.from <= until && self.firm_end().is_none_or(|end| end >= from)
    }
}

/// Eine Höhengrenze aus Feld F oder G: der Wortlaut und, wenn der Leser
/// ihn versteht, die Grenze mit ihrem Bezug.
#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    /// Wie die Grenze im NOTAM steht, etwa `4500FT AMSL`.
    pub raw: String,
    /// Die gelesene Grenze; `None`, wenn der Wortlaut nicht eindeutig ist.
    pub value: Option<VerticalLimit>,
}

/// Ein gelesenes NOTAM.
#[derive(Debug, Clone, PartialEq)]
pub struct Notam {
    /// Serie, Nummer, Jahr.
    pub id: NotamId,
    /// Neu, Ersatz oder Aufhebung.
    pub kind: NotamKind,
    /// Die Q-Zeile.
    pub q: QLine,
    /// Feld A: Ortskennungen, ein Flugplatz oder ein bis mehrere
    /// Fluginformationsgebiete.
    pub locations: Vec<String>,
    /// Felder B und C.
    pub validity: Validity,
    /// Feld D: der Zeitplan innerhalb der Gültigkeit, wenn es einen gibt.
    pub schedule: Option<Schedule>,
    /// Feld E: der Text im Wortlaut.
    pub text: String,
    /// Feld F: Untergrenze.
    pub lower: Option<Limit>,
    /// Feld G: Obergrenze.
    pub upper: Option<Limit>,
    /// Das ganze NOTAM im Wortlaut, wie es gelesen wurde.
    pub raw: String,
}

/// Ob ein NOTAM in einem Zeitraum wirkt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activity {
    /// Es wirkt im Zeitraum, nach Gültigkeit und Zeitplan.
    Active,
    /// Es gilt im Zeitraum, hat aber einen Zeitplan, den der Leser nicht
    /// oder nur ungefähr versteht (etwa mit Sonnenauf- und -untergang). Es
    /// zählt als wirksam; der Zeitplan steht im Wortlaut.
    ActiveScheduleUnread,
    /// Es gilt im Zeitraum, wirkt nach seinem Zeitplan darin aber nicht.
    OutsideSchedule,
    /// Es gilt im Zeitraum nicht.
    NotValid,
}

impl Activity {
    /// Ob das NOTAM im Zeitraum als wirksam zu behandeln ist.
    #[must_use]
    pub fn counts(self) -> bool {
        matches!(self, Self::Active | Self::ActiveScheduleUnread)
    }
}

impl Notam {
    /// Ob das NOTAM im Zeitraum von `from` bis `until` wirkt.
    ///
    /// Ein Zeitplan, den der Leser nicht versteht, schränkt nichts ein: Das
    /// NOTAM zählt dann für seine ganze Gültigkeit.
    #[must_use]
    pub fn activity(&self, from: UnixTime, until: UnixTime) -> Activity {
        if !self.validity.overlaps(from, until) {
            return Activity::NotValid;
        }
        let Some(schedule) = &self.schedule else {
            return Activity::Active;
        };
        match schedule.active_between(&self.validity, from, until) {
            Some(true) if schedule.is_approximate() => Activity::ActiveScheduleUnread,
            Some(true) => Activity::Active,
            Some(false) => Activity::OutsideSchedule,
            None => Activity::ActiveScheduleUnread,
        }
    }

    /// Ob das NOTAM zum Zeitpunkt `at` wirkt: in der Minute, die mit `at`
    /// beginnt. Ein Zeitplan nennt volle Minuten.
    #[must_use]
    pub fn activity_at(&self, at: UnixTime) -> Activity {
        self.activity(at, at.plus_seconds(59))
    }

    /// Die Zeiträume, in denen das NOTAM zwischen `from` und `until` wirkt,
    /// nach Gültigkeit und Zeitplan, aufsteigend und ohne Überlappung.
    /// `None`, wenn der Zeitplan nicht gelesen ist; dann gilt die ganze
    /// Gültigkeit.
    #[must_use]
    pub fn windows(&self, from: UnixTime, until: UnixTime) -> Option<Vec<(UnixTime, UnixTime)>> {
        let start = self.validity.from.max(from);
        let end = self.validity.firm_end().map_or(until, |end| end.min(until));
        if start > end {
            return Some(Vec::new());
        }
        match &self.schedule {
            None => Some(vec![(start, end)]),
            Some(schedule) => schedule.windows(&self.validity, from, until),
        }
    }

    /// Ob das NOTAM ein anderes ersetzt oder aufhebt, und welches.
    #[must_use]
    pub fn supersedes(&self) -> Option<NotamId> {
        match self.kind {
            NotamKind::New => None,
            NotamKind::Replace(id) | NotamKind::Cancel(id) => id,
        }
    }

    /// Ob das NOTAM ein anderes aufhebt und selbst nichts mehr mitteilt.
    #[must_use]
    pub fn is_cancellation(&self) -> bool {
        matches!(self.kind, NotamKind::Cancel(_))
    }
}

#[cfg(test)]
mod tests {
    use ofd_wx::UnixTime;

    use super::{Activity, Notam};

    fn at(day: u8, hour: u8, minute: u8) -> UnixTime {
        UnixTime::from_civil(2026, 12, day, hour, minute).unwrap()
    }

    fn notam(schedule: &str) -> Notam {
        Notam::parse(&format!(
            "D4126/26 NOTAMN\nQ) EDMM/QRRCA/IV/BO /W /000/045/5050N01051E002\nA) EDMM B) \
             2612140700 C) 2612181500\n{schedule}E) RESTRICTED AREA EDR95B ACTIVE.\nF) GND G) \
             4500FT AMSL"
        ))
        .unwrap()
    }

    /// NTM-003: Ob ein NOTAM in einem Zeitraum wirkt: nach Gültigkeit und
    /// Zeitplan. Ein Zeitplan, den der Leser nicht versteht, schränkt nichts
    /// ein.
    #[test]
    fn ntm_003_activity_in_a_window() {
        let plain = notam("");
        assert_eq!(plain.activity(at(14, 8, 0), at(14, 9, 0)), Activity::Active);
        // Die Ränder der Gültigkeit zählen dazu.
        assert_eq!(plain.activity(at(13, 0, 0), at(14, 7, 0)), Activity::Active);
        assert_eq!(
            plain.activity(at(18, 15, 0), at(19, 0, 0)),
            Activity::Active
        );
        assert_eq!(
            plain.activity(at(13, 0, 0), at(14, 6, 59)),
            Activity::NotValid
        );
        assert_eq!(
            plain.activity(at(18, 15, 1), at(19, 0, 0)),
            Activity::NotValid
        );

        let daily = notam("D) DAILY 0700-1500\n");
        assert_eq!(
            daily.activity(at(15, 14, 0), at(15, 16, 0)),
            Activity::Active
        );
        assert_eq!(
            daily.activity(at(15, 16, 0), at(15, 20, 0)),
            Activity::OutsideSchedule
        );
        assert_eq!(
            daily.activity(at(15, 16, 0), at(16, 8, 0)),
            Activity::Active
        );
        assert_eq!(
            daily.activity(at(19, 8, 0), at(19, 9, 0)),
            Activity::NotValid
        );

        let unread = notam("D) WED 0400-1200 EXC DEC 16\n");
        assert_eq!(
            unread.activity(at(15, 16, 0), at(15, 20, 0)),
            Activity::ActiveScheduleUnread
        );
        assert_eq!(
            unread.activity(at(19, 8, 0), at(19, 9, 0)),
            Activity::NotValid
        );
        assert!(Activity::Active.counts() && Activity::ActiveScheduleUnread.counts());
        assert!(!Activity::OutsideSchedule.counts() && !Activity::NotValid.counts());
    }

    /// NTM-003: Ob ein NOTAM zu einem Zeitpunkt wirkt, etwa für die Farbe
    /// auf der Karte.
    #[test]
    fn ntm_003_activity_at_a_moment() {
        let daily = notam("D) DAILY 0700-1500\n");
        assert_eq!(daily.activity_at(at(15, 6, 59)), Activity::OutsideSchedule);
        assert_eq!(daily.activity_at(at(15, 7, 0)), Activity::Active);
        assert_eq!(daily.activity_at(at(15, 14, 59)), Activity::Active);
        assert_eq!(daily.activity_at(at(15, 15, 0)), Activity::OutsideSchedule);
        assert_eq!(daily.activity_at(at(14, 6, 58)), Activity::NotValid);
        assert_eq!(daily.activity_at(at(18, 15, 1)), Activity::NotValid);
        assert_eq!(notam("").activity_at(at(16, 3, 0)), Activity::Active);
    }
}
