//! Das Logbuch (LOG-001).
//!
//! Beendet der Pilot einen Flug („Flug beenden“), schreibt der Kern ihn mit
//! dem ins Logbuch, was er gemessen hat: Datum, Flugzeug, Start- und
//! Landeort, die vier Uhrzeiten, Block- und Flugzeit, Landungen und
//! Strecke. Der Pilot ergänzt Bemerkungen und berichtigt, was die App nicht
//! wissen kann.
//!
//! Die Zeiten kommen aus dem, was der Empfänger geliefert hat, und sind
//! kein Ersatz für die Uhr im Cockpit. Das persönliche Flugbuch nach
//! FCL.050 führt der Pilot selbst; dieses Logbuch nimmt ihm das Abschreiben
//! ab und lässt sich dafür als Tabelle herausgeben.
//!
//! Ein simulierter Flug steht mit im Logbuch, damit sich die Funktion ohne
//! Flugzeug ausprobieren lässt. Er ist als simuliert gekennzeichnet, zählt
//! in keiner Summe und steht nicht in der Tabelle.

use std::time::Duration;

use ofd_navdata::UtcTime;
use ofd_units::Distance;
use serde::{Deserialize, Serialize};

use crate::command::CoreError;
use crate::time::{german_date, unix_seconds, utc_from_unix};

/// So viele Einträge hält das Logbuch höchstens. Der älteste fällt weg,
/// wenn ein neuer dazukommt; dafür gibt es die Tabelle zum Herausgeben.
pub const MAX_LOG_ENTRIES: usize = 5000;

/// So viele Zeichen haben Bemerkungen, Orte und Name höchstens.
pub const MAX_LOG_TEXT_CHARS: usize = 200;

/// Fassung des gesicherten Stands.
const SNAPSHOT_FORMAT: u32 = 1;

/// Kennung eines Eintrags. Sie wird nicht neu vergeben.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LogEntryId(pub u64);

/// Ein Flug im Logbuch.
#[derive(Debug, Clone, PartialEq)]
pub struct LogEntry {
    /// Die Kennung.
    pub id: LogEntryId,
    /// Name des Flugzeugs, wie es beim Flug hieß; leer ohne Flugzeug.
    pub aircraft: String,
    /// Kennzeichen, wenn das Flugzeug eines hatte.
    pub registration: Option<String>,
    /// ICAO-Typenbezeichnung, wenn das Flugzeug eine nennt.
    pub aircraft_type: Option<String>,
    /// Startort: der Flugplatz, an dem das Flugzeug abgehoben hat.
    pub from: Option<String>,
    /// Landeort: der Flugplatz, an dem es zuletzt aufgesetzt hat.
    pub to: Option<String>,
    /// Uhrzeit des Losrollens.
    pub off_block: Option<UtcTime>,
    /// Uhrzeit des ersten Abhebens.
    pub takeoff: Option<UtcTime>,
    /// Uhrzeit des letzten Aufsetzens.
    pub landing: Option<UtcTime>,
    /// Uhrzeit, zu der das Flugzeug zum Stehen kam.
    pub on_block: Option<UtcTime>,
    /// Wann der Pilot den Flug beendet hat.
    pub ended: Option<UtcTime>,
    /// Blockzeit.
    pub block_time: Duration,
    /// Flugzeit.
    pub flight_time: Duration,
    /// Landungen.
    pub landings: u32,
    /// Strecke in der Luft.
    pub distance: Distance,
    /// Name des verantwortlichen Piloten.
    pub pilot: String,
    /// Bemerkungen des Piloten.
    pub remarks: String,
    /// Ob das Abheben nicht gesehen wurde: Flugzeit und Strecke sind dann
    /// zu klein.
    pub takeoff_unseen: bool,
    /// Ob der Flug aus der Simulation stammt.
    pub simulated: bool,
    /// Ob der Pilot den Eintrag von Hand geändert hat.
    pub edited: bool,
}

impl LogEntry {
    /// Der Zeitpunkt, nach dem der Eintrag einsortiert wird: der früheste,
    /// den er kennt.
    #[must_use]
    pub fn moment(&self) -> Option<UtcTime> {
        self.off_block
            .or(self.takeoff)
            .or(self.landing)
            .or(self.on_block)
            .or(self.ended)
    }
}

/// Was der Pilot an einem Eintrag ändern kann. Die gemessenen Uhrzeiten und
/// Zeiten bleiben, wie sie sind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogEdit {
    /// Startort; leer heißt unbekannt.
    pub from: String,
    /// Landeort; leer heißt unbekannt.
    pub to: String,
    /// Landungen.
    pub landings: u32,
    /// Name des verantwortlichen Piloten.
    pub pilot: String,
    /// Bemerkungen.
    pub remarks: String,
}

/// Die Summen des Logbuchs. Simulierte Flüge zählen nicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LogTotals {
    /// Zahl der Flüge.
    pub flights: usize,
    /// Blockzeit.
    pub block_time: Duration,
    /// Flugzeit.
    pub flight_time: Duration,
    /// Landungen.
    pub landings: u32,
}

/// Das Logbuch für die Oberfläche.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LogbookView {
    /// Die Einträge, der jüngste zuerst.
    pub entries: Vec<LogEntry>,
    /// Die Summen ohne simulierte Flüge.
    pub totals: LogTotals,
}

/// Alle Einträge.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Logbook {
    entries: Vec<LogEntry>,
    next: u64,
}

impl Default for Logbook {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            next: 1,
        }
    }
}

/// Ein Text des Piloten: ohne Zeilenumbrüche und Ränder, begrenzt lang.
fn tidy(text: &str) -> Result<String, CoreError> {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() > MAX_LOG_TEXT_CHARS {
        return Err(CoreError::LogTextTooLong);
    }
    Ok(text)
}

/// Eine Dauer als `H:MM`, auf die volle Minute gerundet.
#[must_use]
pub fn log_time(time: Duration) -> String {
    let minutes = (time.as_secs() + 30) / 60;
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

/// Eine Uhrzeit als `HH:MM`.
fn clock_time(time: Option<UtcTime>) -> String {
    time.map_or_else(String::new, |time| {
        let seconds = time.seconds_of_day();
        format!("{:02}:{:02}", seconds / 3600, seconds % 3600 / 60)
    })
}

/// Ein Feld einer Tabelle mit Semikolon als Trenner.
fn csv_field(text: &str) -> String {
    // Eine Tabellenkalkulation liest ein Feld, das mit einem dieser Zeichen
    // beginnt, als Formel. Ein Hochkomma davor macht es zu Text.
    let guarded = if text.starts_with(['=', '+', '-', '@']) {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    if guarded.contains([';', '"', '\n', '\r']) {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

impl Logbook {
    /// Schreibt einen Flug ins Logbuch. Die Kennung vergibt das Logbuch.
    pub(crate) fn add(&mut self, mut entry: LogEntry) -> LogEntryId {
        let id = LogEntryId(self.next);
        self.next += 1;
        entry.id = id;
        self.entries.push(entry);
        if self.entries.len() > MAX_LOG_ENTRIES {
            self.entries.remove(0);
        }
        id
    }

    fn place(&self, id: LogEntryId) -> Result<usize, CoreError> {
        self.entries
            .iter()
            .position(|entry| entry.id == id)
            .ok_or(CoreError::UnknownLogEntry { id })
    }

    /// `logbook.update`: ändert, was der Pilot ändern kann.
    pub(crate) fn update(&mut self, id: LogEntryId, edit: &LogEdit) -> Result<(), CoreError> {
        let index = self.place(id)?;
        let from = tidy(&edit.from)?;
        let to = tidy(&edit.to)?;
        let pilot = tidy(&edit.pilot)?;
        let remarks = tidy(&edit.remarks)?;
        if let Some(entry) = self.entries.get_mut(index) {
            let before = entry.clone();
            entry.from = Some(from).filter(|text| !text.is_empty());
            entry.to = Some(to).filter(|text| !text.is_empty());
            entry.landings = edit.landings;
            entry.pilot = pilot;
            entry.remarks = remarks;
            if *entry != before {
                entry.edited = true;
            }
        }
        Ok(())
    }

    /// `logbook.delete`: entfernt einen Eintrag.
    pub(crate) fn delete(&mut self, id: LogEntryId) -> Result<(), CoreError> {
        let index = self.place(id)?;
        self.entries.remove(index);
        Ok(())
    }

    /// Ein Eintrag über seine Kennung.
    pub(crate) fn entry(&self, id: LogEntryId) -> Result<&LogEntry, CoreError> {
        self.entries
            .iter()
            .find(|entry| entry.id == id)
            .ok_or(CoreError::UnknownLogEntry { id })
    }

    /// Der Eintrag zu dem Flug, den der Pilot zu `ended` beendet hat; der
    /// jüngste, falls es mehrere gibt.
    pub(crate) fn entry_ended_at(&self, ended: UtcTime) -> Option<&LogEntry> {
        self.entries
            .iter()
            .rev()
            .find(|entry| entry.ended == Some(ended))
    }

    /// Die Summen; simulierte Flüge zählen nicht.
    pub(crate) fn totals(&self) -> LogTotals {
        let mut totals = LogTotals::default();
        for entry in self.entries.iter().filter(|entry| !entry.simulated) {
            totals.flights += 1;
            totals.block_time += entry.block_time;
            totals.flight_time += entry.flight_time;
            totals.landings = totals.landings.saturating_add(entry.landings);
        }
        totals
    }

    /// Das Logbuch für die Oberfläche, der jüngste Flug zuerst.
    pub(crate) fn view(&self) -> LogbookView {
        let mut entries = self.entries.clone();
        entries.sort_by(|a, b| b.moment().cmp(&a.moment()).then(b.id.cmp(&a.id)));
        LogbookView {
            entries,
            totals: self.totals(),
        }
    }

    /// `logbook.export`: das Logbuch als Tabelle (CSV mit Semikolon), der
    /// älteste Flug zuerst, ohne simulierte Flüge. Uhrzeiten sind UTC.
    pub(crate) fn csv(&self) -> String {
        let mut entries: Vec<&LogEntry> = self
            .entries
            .iter()
            .filter(|entry| !entry.simulated)
            .collect();
        entries.sort_by(|a, b| a.moment().cmp(&b.moment()).then(a.id.cmp(&b.id)));
        let mut out = String::from(
            "Datum;Kennzeichen;Muster;Flugzeug;Von;Nach;Losrollen UTC;Start UTC;Landung UTC;\
             Stillstand UTC;Blockzeit;Flugzeit;Landungen;Strecke NM;Pilot;Bemerkungen\r\n",
        );
        for entry in entries {
            let mut remarks = entry.remarks.clone();
            if entry.takeoff_unseen {
                if !remarks.is_empty() {
                    remarks.push_str(". ");
                }
                remarks.push_str("Abheben nicht aufgezeichnet, Flugzeit und Strecke zu klein");
            }
            let fields = [
                entry
                    .moment()
                    .map_or_else(String::new, |time| german_date(time.date())),
                entry.registration.clone().unwrap_or_default(),
                entry.aircraft_type.clone().unwrap_or_default(),
                entry.aircraft.clone(),
                entry.from.clone().unwrap_or_default(),
                entry.to.clone().unwrap_or_default(),
                clock_time(entry.off_block),
                clock_time(entry.takeoff),
                clock_time(entry.landing),
                clock_time(entry.on_block),
                log_time(entry.block_time),
                log_time(entry.flight_time),
                entry.landings.to_string(),
                format!("{:.0}", entry.distance.as_nm()),
                entry.pilot.clone(),
                remarks,
            ];
            let line: Vec<String> = fields.iter().map(|field| csv_field(field)).collect();
            out.push_str(&line.join(";"));
            out.push_str("\r\n");
        }
        out
    }

    /// Sichert das Logbuch als Text, den [`Logbook::restored`] wieder
    /// liest. `None`, solange es leer ist und nie etwas enthielt.
    pub(crate) fn snapshot(&self) -> Option<String> {
        if self.entries.is_empty() && self.next == 1 {
            return None;
        }
        let snapshot = Snapshot {
            format: SNAPSHOT_FORMAT,
            next: self.next,
            entries: self.entries.iter().map(SavedEntry::from).collect(),
        };
        serde_json::to_string(&snapshot).ok()
    }

    /// Liest ein gesichertes Logbuch. Ein Stand, der sich nicht ganz lesen
    /// lässt, wird ganz abgelehnt: Ein Logbuch mit stillen Lücken wäre
    /// schlimmer als eine Fehlermeldung.
    pub(crate) fn restored(snapshot: &str) -> Result<Self, CoreError> {
        let unreadable = |detail: String| CoreError::Snapshot { detail };
        let saved: Snapshot =
            serde_json::from_str(snapshot).map_err(|err| unreadable(err.to_string()))?;
        if saved.format != SNAPSHOT_FORMAT {
            return Err(unreadable(format!("unbekannte Fassung {}", saved.format)));
        }
        let entries = saved
            .entries
            .iter()
            .map(SavedEntry::entry)
            .collect::<Result<Vec<_>, _>>()?;
        let mut ids: Vec<u64> = entries.iter().map(|entry| entry.id.0).collect();
        ids.sort_unstable();
        let highest = ids.last().copied().unwrap_or(0);
        let count = ids.len();
        ids.dedup();
        if ids.len() != count {
            return Err(unreadable("eine Kennung kommt doppelt vor".to_owned()));
        }
        Ok(Self {
            entries,
            next: saved.next.max(highest + 1),
        })
    }
}

/// Der gesicherte Stand.
#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    format: u32,
    next: u64,
    entries: Vec<SavedEntry>,
}

/// Ein Eintrag im gesicherten Stand. Uhrzeiten sind Sekunden seit 1970 in
/// UTC.
#[derive(Debug, Serialize, Deserialize)]
struct SavedEntry {
    id: u64,
    aircraft: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    registration: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    aircraft_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    from: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    to: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    off_block_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    takeoff_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    landing_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    on_block_unix: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ended_unix: Option<f64>,
    block_s: f64,
    flight_s: f64,
    landings: u32,
    distance_m: f64,
    #[serde(default)]
    pilot: String,
    #[serde(default)]
    remarks: String,
    #[serde(default)]
    takeoff_unseen: bool,
    #[serde(default)]
    simulated: bool,
    #[serde(default)]
    edited: bool,
}

impl From<&LogEntry> for SavedEntry {
    fn from(entry: &LogEntry) -> Self {
        Self {
            id: entry.id.0,
            aircraft: entry.aircraft.clone(),
            registration: entry.registration.clone(),
            aircraft_type: entry.aircraft_type.clone(),
            from: entry.from.clone(),
            to: entry.to.clone(),
            off_block_unix: entry.off_block.map(unix_seconds),
            takeoff_unix: entry.takeoff.map(unix_seconds),
            landing_unix: entry.landing.map(unix_seconds),
            on_block_unix: entry.on_block.map(unix_seconds),
            ended_unix: entry.ended.map(unix_seconds),
            block_s: entry.block_time.as_secs_f64(),
            flight_s: entry.flight_time.as_secs_f64(),
            landings: entry.landings,
            distance_m: entry.distance.as_m(),
            pilot: entry.pilot.clone(),
            remarks: entry.remarks.clone(),
            takeoff_unseen: entry.takeoff_unseen,
            simulated: entry.simulated,
            edited: entry.edited,
        }
    }
}

impl SavedEntry {
    fn entry(&self) -> Result<LogEntry, CoreError> {
        let unreadable = |what: &str| CoreError::Snapshot {
            detail: format!("Logbuch: {what} nicht lesbar"),
        };
        let time = |seconds: f64, what: &str| {
            Duration::try_from_secs_f64(seconds).map_err(|_| unreadable(what))
        };
        // Eine Uhrzeit, die sich nicht lesen lässt, fehlt; die Zeiten des
        // Flugs hängen nicht an ihr.
        let utc = |seconds: Option<f64>| seconds.and_then(|unix| utc_from_unix(unix.floor()).ok());
        Ok(LogEntry {
            id: LogEntryId(self.id),
            aircraft: self.aircraft.clone(),
            registration: self.registration.clone(),
            aircraft_type: self.aircraft_type.clone(),
            from: self.from.clone(),
            to: self.to.clone(),
            off_block: utc(self.off_block_unix),
            takeoff: utc(self.takeoff_unix),
            landing: utc(self.landing_unix),
            on_block: utc(self.on_block_unix),
            ended: utc(self.ended_unix),
            block_time: time(self.block_s, "Blockzeit")?,
            flight_time: time(self.flight_s, "Flugzeit")?,
            landings: self.landings,
            distance: Distance::from_m(self.distance_m).map_err(|_| unreadable("Strecke"))?,
            pilot: self.pilot.clone(),
            remarks: self.remarks.clone(),
            takeoff_unseen: self.takeoff_unseen,
            simulated: self.simulated,
            edited: self.edited,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ofd_navdata::CalendarDate;

    fn utc(day: u8, hour: u8, minute: u8) -> UtcTime {
        UtcTime::new(CalendarDate::new(2026, 12, day).unwrap(), hour, minute, 0).unwrap()
    }

    fn entry(day: u8, remarks: &str, simulated: bool) -> LogEntry {
        LogEntry {
            id: LogEntryId(0),
            aircraft: "Cessna 172".to_owned(),
            registration: Some("D-EABC".to_owned()),
            aircraft_type: Some("C172".to_owned()),
            from: Some("EDAZ".to_owned()),
            to: Some("EDDC".to_owned()),
            off_block: Some(utc(day, 9, 55)),
            takeoff: Some(utc(day, 10, 3)),
            landing: Some(utc(day, 10, 48)),
            on_block: Some(utc(day, 10, 53)),
            ended: Some(utc(day, 10, 55)),
            block_time: Duration::from_secs(58 * 60),
            flight_time: Duration::from_secs(45 * 60 + 20),
            landings: 1,
            distance: Distance::from_nm(72.4).unwrap(),
            pilot: "Muster".to_owned(),
            remarks: remarks.to_owned(),
            takeoff_unseen: false,
            simulated,
            edited: false,
        }
    }

    /// LOG-001: Die Summen zählen, was geflogen wurde; ein simulierter
    /// Flug steht im Logbuch, zählt aber nicht. Der jüngste Flug steht
    /// oben.
    #[test]
    fn log_001_totals_leave_out_simulated_flights() {
        let mut book = Logbook::default();
        let first = book.add(entry(3, "", false));
        let second = book.add(entry(5, "", false));
        let simulated = book.add(entry(4, "", true));
        let view = book.view();
        let order: Vec<LogEntryId> = view.entries.iter().map(|entry| entry.id).collect();
        assert_eq!(order, vec![second, simulated, first]);
        assert_eq!(
            view.totals,
            LogTotals {
                flights: 2,
                block_time: Duration::from_secs(2 * 58 * 60),
                flight_time: Duration::from_secs(2 * (45 * 60 + 20)),
                landings: 2,
            }
        );
    }

    /// LOG-001: Der Pilot ändert Orte, Landungen, Name und Bemerkungen;
    /// die gemessenen Zeiten bleiben. Ein geänderter Eintrag ist als
    /// geändert gekennzeichnet.
    #[test]
    fn log_001_pilot_edits_and_deletes() {
        let mut book = Logbook::default();
        let id = book.add(entry(3, "", false));
        let edit = LogEdit {
            from: " EDAZ ".to_owned(),
            to: String::new(),
            landings: 3,
            pilot: "Muster".to_owned(),
            remarks: "Platzrunden\nmit Fluglehrer".to_owned(),
        };
        book.update(id, &edit).unwrap();
        let changed = book.view().entries.first().cloned().unwrap();
        assert_eq!(changed.from.as_deref(), Some("EDAZ"));
        assert_eq!(changed.to, None);
        assert_eq!(changed.landings, 3);
        assert_eq!(changed.remarks, "Platzrunden mit Fluglehrer");
        assert!(changed.edited);
        assert_eq!(changed.block_time, Duration::from_secs(58 * 60));

        let too_long = LogEdit {
            remarks: "x".repeat(MAX_LOG_TEXT_CHARS + 1),
            ..edit
        };
        assert_eq!(book.update(id, &too_long), Err(CoreError::LogTextTooLong));
        assert_eq!(
            book.update(LogEntryId(99), &too_long),
            Err(CoreError::UnknownLogEntry { id: LogEntryId(99) })
        );

        book.delete(id).unwrap();
        assert!(book.view().entries.is_empty());
        assert_eq!(book.delete(id), Err(CoreError::UnknownLogEntry { id }));
        // Eine gelöschte Kennung wird nicht neu vergeben.
        assert_eq!(book.add(entry(4, "", false)), LogEntryId(2));
    }

    /// LOG-001: Das Logbuch übersteht einen Neustart unverändert; ein
    /// Stand, der sich nicht lesen lässt, wird abgelehnt.
    #[test]
    fn log_001_survives_a_restart() {
        let mut book = Logbook::default();
        assert_eq!(book.snapshot(), None);
        book.add(entry(3, "Überführung", false));
        book.add(entry(4, "", true));
        let snapshot = book.snapshot().unwrap();
        assert_eq!(Logbook::restored(&snapshot).unwrap(), book);

        assert!(matches!(
            Logbook::restored("{"),
            Err(CoreError::Snapshot { .. })
        ));
        let other_format = snapshot.replacen("\"format\":1", "\"format\":9", 1);
        assert!(matches!(
            Logbook::restored(&other_format),
            Err(CoreError::Snapshot { .. })
        ));
        let doubled = snapshot.replacen("\"id\":2", "\"id\":1", 1);
        assert!(matches!(
            Logbook::restored(&doubled),
            Err(CoreError::Snapshot { .. })
        ));
    }

    /// LOG-001: Die Tabelle nennt je Flug eine Zeile, der älteste zuerst,
    /// ohne simulierte Flüge; Felder mit Trennzeichen stehen in
    /// Anführungszeichen, und nichts wird als Formel gelesen.
    #[test]
    fn log_001_export_as_table() {
        let mut book = Logbook::default();
        book.add(entry(5, "Zweiter; mit \"Semikolon\"", false));
        book.add(entry(3, "=SUMME(A1)", false));
        book.add(entry(4, "simuliert", true));
        let mut unseen = entry(6, "", false);
        unseen.takeoff_unseen = true;
        book.add(unseen);
        let csv = book.csv();
        let lines: Vec<&str> = csv.split("\r\n").collect();
        assert_eq!(lines.len(), 5);
        assert_eq!(
            lines.first().copied(),
            Some(
                "Datum;Kennzeichen;Muster;Flugzeug;Von;Nach;Losrollen UTC;Start UTC;\
                 Landung UTC;Stillstand UTC;Blockzeit;Flugzeit;Landungen;Strecke NM;Pilot;\
                 Bemerkungen"
            )
        );
        assert_eq!(
            lines.get(1).copied(),
            Some(
                "03.12.2026;D-EABC;C172;Cessna 172;EDAZ;EDDC;09:55;10:03;10:48;10:53;0:58;0:45;\
                 1;72;Muster;'=SUMME(A1)"
            )
        );
        assert_eq!(
            lines.get(2).copied(),
            Some(
                "05.12.2026;D-EABC;C172;Cessna 172;EDAZ;EDDC;09:55;10:03;10:48;10:53;0:58;0:45;\
                 1;72;Muster;\"Zweiter; mit \"\"Semikolon\"\"\""
            )
        );
        assert!(lines.get(3).is_some_and(|line| {
            line.ends_with("Abheben nicht aufgezeichnet, Flugzeit und Strecke zu klein")
        }));
        assert_eq!(lines.get(4).copied(), Some(""));
    }
}
