//! Der Zeitplan eines NOTAM (Feld D).
//!
//! Feld D schränkt die Gültigkeit aus den Feldern B und C auf Tage und
//! Uhrzeiten ein, alles in UTC: `DAILY 0700-1500`, `MON-FRI 0600-1800`,
//! `11 1700-2300, 12-13 0600-2300`, `DEC 24 25 26 31 JAN 01 H24`.
//!
//! Der Leser versteht die üblichen Formen. Alles andere, etwa Ausnahmen mit
//! `EXC`, liest er nicht; dann schränkt der Zeitplan nichts ein, und das
//! NOTAM zählt für seine ganze Gültigkeit. Zeiten mit Sonnenauf- oder
//! -untergang (`SR`, `SS`) rechnet er nicht: Der betroffene Tag zählt ganz,
//! und der Zeitplan ist als ungefähr gekennzeichnet. Der Wortlaut steht
//! immer dabei.

use ofd_wx::UnixTime;

use crate::model::Validity;

const DAY: i64 = 86_400;
const MINUTES_PER_DAY: u16 = 1_440;

/// Über mehr Tage rechnet [`Schedule::windows`] nicht. Wer mehr fragt,
/// bekommt „nicht gelesen“, und das NOTAM zählt für seine ganze Gültigkeit.
pub const MAX_SCHEDULE_DAYS: i64 = 400;

/// Der Zeitplan aus Feld D.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Schedule {
    raw: String,
    groups: Option<Vec<Group>>,
    approximate: bool,
}

/// Tage und die Zeiten, die an jedem dieser Tage gelten.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    days: Days,
    times: Vec<TimeSpan>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Days {
    /// Jeder Tag der Gültigkeit.
    Every,
    /// Kalendertage, mit oder ohne Monat.
    Dates(Vec<DateRange>),
    /// Wochentage als Bereiche; 0 ist Sonntag.
    Weekdays(Vec<(u8, u8)>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MonthDay {
    month: Option<u8>,
    day: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DateRange {
    from: MonthDay,
    to: MonthDay,
}

/// Eine Zeitspanne an einem Tag in Minuten seit 00:00 UTC. Liegt das Ende
/// nicht nach dem Anfang, reicht sie in den Folgetag.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TimeSpan {
    start: u16,
    end: u16,
}

impl Schedule {
    /// Liest Feld D. Das gelingt immer; was der Leser nicht versteht, ist
    /// als ungelesen gekennzeichnet ([`Schedule::is_read`]).
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        let raw = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut approximate = false;
        let groups = parse_groups(&raw, &mut approximate);
        Self {
            approximate: approximate && groups.is_some(),
            groups,
            raw,
        }
    }

    /// Der Wortlaut von Feld D, Leerraum vereinheitlicht.
    #[must_use]
    pub fn raw(&self) -> &str {
        &self.raw
    }

    /// Ob der Leser den Zeitplan versteht.
    #[must_use]
    pub fn is_read(&self) -> bool {
        self.groups.is_some()
    }

    /// Ob der Zeitplan Zeiten nach Sonnenauf- oder -untergang nennt. Solche
    /// Tage zählen ganz.
    #[must_use]
    pub fn is_approximate(&self) -> bool {
        self.approximate
    }

    /// Die Zeiträume zwischen `from` und `until`, in denen das NOTAM nach
    /// Gültigkeit und Zeitplan wirkt: aufsteigend, ohne Überlappung.
    ///
    /// `None`, wenn der Zeitplan nicht gelesen ist oder der Zeitraum mehr
    /// als [`MAX_SCHEDULE_DAYS`] Tage umfasst.
    #[must_use]
    pub fn windows(
        &self,
        validity: &Validity,
        from: UnixTime,
        until: UnixTime,
    ) -> Option<Vec<(UnixTime, UnixTime)>> {
        let groups = self.groups.as_ref()?;
        let start = validity.from.max(from);
        let end = validity.firm_end().map_or(until, |end| end.min(until));
        if start > end {
            return Some(Vec::new());
        }
        let first_day = start.as_seconds().div_euclid(DAY) - 1;
        let last_day = end.as_seconds().div_euclid(DAY);
        if last_day - first_day > MAX_SCHEDULE_DAYS {
            return None;
        }
        let mut windows: Vec<(i64, i64)> = Vec::new();
        for day in first_day..=last_day {
            let midnight = day * DAY;
            for group in groups {
                if !group.days.matches(day) {
                    continue;
                }
                for span in &group.times {
                    let opens = midnight + i64::from(span.start) * 60;
                    let mut closes = midnight + i64::from(span.end) * 60;
                    if span.end <= span.start {
                        closes += DAY;
                    }
                    let opens = opens.max(start.as_seconds());
                    let closes = closes.min(end.as_seconds());
                    if opens < closes {
                        windows.push((opens, closes));
                    }
                }
            }
        }
        windows.sort_unstable();
        let mut merged: Vec<(i64, i64)> = Vec::with_capacity(windows.len());
        for (opens, closes) in windows {
            match merged.last_mut() {
                Some(last) if opens <= last.1 => last.1 = last.1.max(closes),
                _ => merged.push((opens, closes)),
            }
        }
        Some(
            merged
                .into_iter()
                .map(|(opens, closes)| {
                    (
                        UnixTime::from_seconds(opens),
                        UnixTime::from_seconds(closes),
                    )
                })
                .collect(),
        )
    }

    /// Ob das NOTAM zwischen `from` und `until` nach dem Zeitplan
    /// irgendwann wirkt; `None`, wenn der Zeitplan nicht gelesen ist.
    #[must_use]
    pub fn active_between(
        &self,
        validity: &Validity,
        from: UnixTime,
        until: UnixTime,
    ) -> Option<bool> {
        self.windows(validity, from, until)
            .map(|windows| !windows.is_empty())
    }
}

impl Days {
    /// Ob der Tag `day` (Tage seit dem 1.1.1970) dazugehört.
    fn matches(&self, day: i64) -> bool {
        match self {
            Self::Every => true,
            Self::Weekdays(ranges) => {
                // Der 1.1.1970 war ein Donnerstag.
                let weekday = u8::try_from((day + 4).rem_euclid(7)).unwrap_or(0);
                ranges.iter().any(|&(from, to)| {
                    if from <= to {
                        (from..=to).contains(&weekday)
                    } else {
                        weekday >= from || weekday <= to
                    }
                })
            }
            Self::Dates(ranges) => {
                let civil = UnixTime::from_seconds(day * DAY).civil();
                ranges
                    .iter()
                    .any(|range| range.contains(civil.month, civil.day))
            }
        }
    }
}

impl DateRange {
    fn contains(&self, month: u8, day: u8) -> bool {
        match (self.from.month, self.to.month) {
            (Some(from_month), Some(to_month)) => {
                let key = (month, day);
                let from = (from_month, self.from.day);
                let to = (to_month, self.to.day);
                if from <= to {
                    from <= key && key <= to
                } else {
                    // Über den Jahreswechsel, etwa DEC 31 bis JAN 01.
                    key >= from || key <= to
                }
            }
            // Ohne Monat zählt der Tag des Monats; welcher Monat gemeint
            // ist, sagt die Gültigkeit des NOTAM.
            _ => {
                if self.from.day <= self.to.day {
                    (self.from.day..=self.to.day).contains(&day)
                } else {
                    day >= self.from.day || day <= self.to.day
                }
            }
        }
    }
}

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const WEEKDAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

fn month_number(token: &str) -> Option<u8> {
    MONTHS
        .iter()
        .position(|name| *name == token)
        .and_then(|index| u8::try_from(index + 1).ok())
}

fn weekday_number(token: &str) -> Option<u8> {
    WEEKDAYS
        .iter()
        .position(|name| *name == token)
        .and_then(|index| u8::try_from(index).ok())
}

fn day_number(token: &str) -> Option<u8> {
    if token.is_empty() || token.len() > 2 || !token.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    token.parse().ok().filter(|day| (1..=31).contains(day))
}

/// Minuten seit Mitternacht aus `HHMM`; `2400` ist das Ende des Tages.
fn clock_minutes(token: &str) -> Option<u16> {
    if token.len() != 4 || !token.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hour: u16 = token.get(..2)?.parse().ok()?;
    let minute: u16 = token.get(2..)?.parse().ok()?;
    match (hour, minute) {
        (24, 0) => Some(MINUTES_PER_DAY),
        (0..=23, 0..=59) => Some(hour * 60 + minute),
        _ => None,
    }
}

fn is_sun_event(token: &str) -> bool {
    matches!(token, "SR" | "SS")
}

/// Was ein Wort des Zeitplans bedeutet.
enum Token {
    Time(TimeSpan),
    /// Eine Zeitspanne mit Sonnenauf- oder -untergang: der ganze Tag.
    SunTime,
    /// Zusatz zu einer Sonnenzeit (`PLUS30`, `MINUS15`).
    SunOffset,
    Month(u8),
    Day(u8),
    DayRange(u8, u8),
    /// `30-DEC`: ein Bereich, dessen Ende im genannten Monat liegt; der Tag
    /// des Endes folgt als nächstes Wort.
    DayToMonth(u8, u8),
    Weekday(u8),
    WeekdayRange(u8, u8),
    Daily,
}

fn classify(token: &str) -> Option<Token> {
    if matches!(token, "DAILY" | "DLY" | "EVERY") {
        return Some(Token::Daily);
    }
    if token == "H24" {
        return Some(Token::Time(TimeSpan {
            start: 0,
            end: MINUTES_PER_DAY,
        }));
    }
    if let Some(rest) = token
        .strip_prefix("PLUS")
        .or_else(|| token.strip_prefix("MINUS"))
    {
        return (!rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit()))
            .then_some(Token::SunOffset);
    }
    if let Some(month) = month_number(token) {
        return Some(Token::Month(month));
    }
    if let Some(weekday) = weekday_number(token) {
        return Some(Token::Weekday(weekday));
    }
    if let Some(day) = day_number(token) {
        return Some(Token::Day(day));
    }
    let (left, right) = token.split_once('-')?;
    if let (Some(start), Some(end)) = (clock_minutes(left), clock_minutes(right)) {
        return (start < MINUTES_PER_DAY).then_some(Token::Time(TimeSpan { start, end }));
    }
    let sun_left = is_sun_event(left);
    let sun_right = is_sun_event(right);
    if (sun_left || clock_minutes(left).is_some())
        && (sun_right || clock_minutes(right).is_some())
        && (sun_left || sun_right)
    {
        return Some(Token::SunTime);
    }
    if let (Some(from), Some(to)) = (weekday_number(left), weekday_number(right)) {
        return Some(Token::WeekdayRange(from, to));
    }
    if let (Some(from), Some(to)) = (day_number(left), day_number(right)) {
        return Some(Token::DayRange(from, to));
    }
    if let (Some(from), Some(month)) = (day_number(left), month_number(right)) {
        return Some(Token::DayToMonth(from, month));
    }
    None
}

/// Was an Tagen für die Gruppe gesammelt ist, die gerade gelesen wird.
#[derive(Default)]
struct DayCollector {
    dates: Vec<DateRange>,
    weekdays: Vec<(u8, u8)>,
    daily: bool,
    /// Ein offener Bereich `30-DEC`, dessen Endtag noch folgt.
    open_range: Option<(MonthDay, u8)>,
}

impl DayCollector {
    fn is_empty(&self) -> bool {
        self.dates.is_empty() && self.weekdays.is_empty() && !self.daily
    }

    fn finish(self) -> Option<Days> {
        if self.open_range.is_some() {
            return None;
        }
        match (self.dates.is_empty(), self.weekdays.is_empty()) {
            (true, true) => Some(Days::Every),
            (false, true) => Some(Days::Dates(self.dates)),
            (true, false) => Some(Days::Weekdays(self.weekdays)),
            // Kalendertage und Wochentage zugleich: nicht eindeutig.
            (false, false) => None,
        }
    }
}

fn parse_groups(raw: &str, approximate: &mut bool) -> Option<Vec<Group>> {
    let text = normalize(raw);
    if text.is_empty() {
        return None;
    }
    let mut groups: Vec<Group> = Vec::new();
    let mut month: Option<u8> = None;
    for segment in text.split(',') {
        let mut days = DayCollector::default();
        let mut times: Vec<TimeSpan> = Vec::new();
        let mut last_was_sun = false;
        for word in segment.split_whitespace() {
            let token = classify(word)?;
            let is_time = matches!(token, Token::Time(_) | Token::SunTime | Token::SunOffset);
            if !is_time && !times.is_empty() {
                // Nach den Zeiten beginnen neue Tage: die Gruppe ist fertig.
                close_group(&mut groups, std::mem::take(&mut days), &mut times)?;
            }
            let was_sun = last_was_sun;
            last_was_sun = false;
            match token {
                Token::Time(span) => times.push(span),
                Token::SunTime => {
                    *approximate = true;
                    last_was_sun = true;
                    times.push(TimeSpan {
                        start: 0,
                        end: MINUTES_PER_DAY,
                    });
                }
                Token::SunOffset => {
                    if !was_sun {
                        return None;
                    }
                }
                Token::Daily => days.daily = true,
                Token::Month(number) => {
                    if days.open_range.is_some() {
                        return None;
                    }
                    month = Some(number);
                }
                Token::Day(day) => {
                    if let Some((from, to_month)) = days.open_range.take() {
                        month = Some(to_month);
                        days.dates.push(DateRange {
                            from,
                            to: MonthDay { month, day },
                        });
                    } else {
                        let date = MonthDay { month, day };
                        days.dates.push(DateRange {
                            from: date,
                            to: date,
                        });
                    }
                }
                Token::DayRange(from, to) => {
                    if days.open_range.is_some() {
                        return None;
                    }
                    days.dates.push(DateRange {
                        from: MonthDay { month, day: from },
                        to: MonthDay { month, day: to },
                    });
                }
                Token::DayToMonth(from, to_month) => {
                    if days.open_range.is_some() || month.is_none() {
                        return None;
                    }
                    days.open_range = Some((MonthDay { month, day: from }, to_month));
                }
                Token::Weekday(day) => days.weekdays.push((day, day)),
                Token::WeekdayRange(from, to) => days.weekdays.push((from, to)),
            }
        }
        if times.is_empty() {
            if days.is_empty() {
                return None;
            }
            // Tage ohne Uhrzeit: der ganze Tag.
            times.push(TimeSpan {
                start: 0,
                end: MINUTES_PER_DAY,
            });
        }
        close_group(&mut groups, days, &mut times)?;
    }
    (!groups.is_empty()).then_some(groups)
}

/// Schließt eine Gruppe ab. Nennt sie keine Tage, gelten die der Gruppe
/// davor (`DAILY 0700-1100, 1215-1700`), sonst jeder Tag.
fn close_group(
    groups: &mut Vec<Group>,
    days: DayCollector,
    times: &mut Vec<TimeSpan>,
) -> Option<()> {
    let inherits = days.is_empty();
    let days = days.finish()?;
    let days = match (inherits, groups.last()) {
        (true, Some(previous)) => previous.days.clone(),
        _ => days,
    };
    groups.push(Group {
        days,
        times: std::mem::take(times),
    });
    Some(())
}

/// Großbuchstaben, ohne Punkt am Ende, ohne Leerzeichen um Bindestriche.
fn normalize(raw: &str) -> String {
    let upper = raw.trim().trim_end_matches('.').to_ascii_uppercase();
    let mut text = String::with_capacity(upper.len());
    let mut pending_space = false;
    for ch in upper.chars() {
        if ch.is_whitespace() {
            pending_space = true;
            continue;
        }
        if ch == '-' {
            pending_space = false;
            text.push(ch);
            continue;
        }
        if pending_space && !text.is_empty() && !text.ends_with('-') {
            text.push(' ');
        }
        pending_space = false;
        text.push(ch);
    }
    text
}

#[cfg(test)]
mod tests {
    use ofd_wx::UnixTime;

    use super::Schedule;
    use crate::model::{Validity, ValidityEnd};

    fn at(year: i64, month: u8, day: u8, hour: u8, minute: u8) -> UnixTime {
        UnixTime::from_civil(year, month, day, hour, minute).unwrap()
    }

    fn validity(from: UnixTime, until: UnixTime) -> Validity {
        Validity {
            from,
            until: ValidityEnd::At(until),
        }
    }

    fn windows(schedule: &str, validity: &Validity) -> Vec<(UnixTime, UnixTime)> {
        let schedule = Schedule::parse(schedule);
        assert!(schedule.is_read(), "{}", schedule.raw());
        let end = validity.firm_end().unwrap();
        schedule.windows(validity, validity.from, end).unwrap()
    }

    /// NTM-001: Tage des Monats mit eigenen Zeiten, wie beim
    /// Beschränkungsgebiet in den Testdaten.
    #[test]
    fn ntm_001_schedule_days_of_month() {
        let validity = validity(at(2026, 12, 11, 17, 0), at(2026, 12, 13, 23, 0));
        assert_eq!(
            windows("11 1700-2300, 12-13 0600-2300", &validity),
            vec![
                (at(2026, 12, 11, 17, 0), at(2026, 12, 11, 23, 0)),
                (at(2026, 12, 12, 6, 0), at(2026, 12, 12, 23, 0)),
                (at(2026, 12, 13, 6, 0), at(2026, 12, 13, 23, 0)),
            ]
        );
    }

    /// NTM-001: `DAILY` gilt an jedem Tag der Gültigkeit und wird an ihren
    /// Rändern beschnitten.
    #[test]
    fn ntm_001_schedule_daily_is_clipped_to_validity() {
        let validity = validity(at(2026, 12, 14, 7, 0), at(2026, 12, 16, 15, 0));
        assert_eq!(
            windows("DAILY 0700-1500", &validity),
            vec![
                (at(2026, 12, 14, 7, 0), at(2026, 12, 14, 15, 0)),
                (at(2026, 12, 15, 7, 0), at(2026, 12, 15, 15, 0)),
                (at(2026, 12, 16, 7, 0), at(2026, 12, 16, 15, 0)),
            ]
        );
        let late = super::Validity {
            from: at(2026, 12, 14, 9, 30),
            until: ValidityEnd::At(at(2026, 12, 15, 12, 0)),
        };
        assert_eq!(
            windows("DAILY 0700 - 1500", &late),
            vec![
                (at(2026, 12, 14, 9, 30), at(2026, 12, 14, 15, 0)),
                (at(2026, 12, 15, 7, 0), at(2026, 12, 15, 12, 0)),
            ]
        );
    }

    /// NTM-001: Eine Zeit über Mitternacht endet am Folgetag.
    #[test]
    fn ntm_001_schedule_over_midnight() {
        let validity = validity(at(2026, 12, 1, 21, 0), at(2026, 12, 4, 3, 0));
        assert_eq!(
            windows("DAILY 2100-0300", &validity),
            vec![
                (at(2026, 12, 1, 21, 0), at(2026, 12, 2, 3, 0)),
                (at(2026, 12, 2, 21, 0), at(2026, 12, 3, 3, 0)),
                (at(2026, 12, 3, 21, 0), at(2026, 12, 4, 3, 0)),
            ]
        );
        // Ohne Tage gilt die Zeit an jedem Tag.
        assert_eq!(
            windows("2100-0300", &validity),
            windows("DAILY 2100-0300", &validity)
        );
    }

    /// NTM-001: Wochentage; der 14.12.2026 ist ein Montag.
    #[test]
    fn ntm_001_schedule_weekdays() {
        let validity = validity(at(2026, 12, 14, 0, 0), at(2026, 12, 20, 23, 59));
        assert_eq!(
            windows("MON-THU 0500-1400, FRI 0500-1200", &validity),
            vec![
                (at(2026, 12, 14, 5, 0), at(2026, 12, 14, 14, 0)),
                (at(2026, 12, 15, 5, 0), at(2026, 12, 15, 14, 0)),
                (at(2026, 12, 16, 5, 0), at(2026, 12, 16, 14, 0)),
                (at(2026, 12, 17, 5, 0), at(2026, 12, 17, 14, 0)),
                (at(2026, 12, 18, 5, 0), at(2026, 12, 18, 12, 0)),
            ]
        );
        assert_eq!(
            windows("EVERY FRI 1800-2000", &validity),
            vec![(at(2026, 12, 18, 18, 0), at(2026, 12, 18, 20, 0))]
        );
        assert_eq!(
            windows("SAT-SUN H24", &validity),
            vec![(at(2026, 12, 19, 0, 0), at(2026, 12, 20, 23, 59))]
        );
    }

    /// NTM-001: Monate mit Tagen, auch über den Jahreswechsel, und Zeiten,
    /// die für die Gruppe davor gelten.
    #[test]
    fn ntm_001_schedule_months() {
        let validity = validity(at(2026, 12, 20, 0, 0), at(2027, 1, 5, 23, 59));
        assert_eq!(
            windows("DEC 24 25 26 31 JAN 01 H24", &validity),
            vec![
                (at(2026, 12, 24, 0, 0), at(2026, 12, 27, 0, 0)),
                (at(2026, 12, 31, 0, 0), at(2027, 1, 2, 0, 0)),
            ]
        );
        assert_eq!(
            windows("DEC 23-26 H24, DEC 31-JAN 01 H24", &validity),
            vec![
                (at(2026, 12, 23, 0, 0), at(2026, 12, 27, 0, 0)),
                (at(2026, 12, 31, 0, 0), at(2027, 1, 2, 0, 0)),
            ]
        );
        assert_eq!(
            windows(
                "DEC 30 0600-1600, JAN 01 02 0600-2100, 03 0600-1600",
                &validity
            ),
            vec![
                (at(2026, 12, 30, 6, 0), at(2026, 12, 30, 16, 0)),
                (at(2027, 1, 1, 6, 0), at(2027, 1, 1, 21, 0)),
                (at(2027, 1, 2, 6, 0), at(2027, 1, 2, 21, 0)),
                (at(2027, 1, 3, 6, 0), at(2027, 1, 3, 16, 0)),
            ]
        );
        let two = super::Validity {
            from: at(2026, 12, 14, 0, 0),
            until: ValidityEnd::At(at(2026, 12, 14, 23, 0)),
        };
        assert_eq!(
            windows("DAILY 0700-1100, 1215-1700", &two),
            vec![
                (at(2026, 12, 14, 7, 0), at(2026, 12, 14, 11, 0)),
                (at(2026, 12, 14, 12, 15), at(2026, 12, 14, 17, 0)),
            ]
        );
    }

    /// NTM-001: Ein Bereich von einem Monat in den nächsten.
    #[test]
    fn ntm_001_schedule_range_across_months() {
        let validity = validity(at(2026, 10, 30, 21, 0), at(2026, 12, 19, 5, 0));
        let all = windows("OCT 30-DEC 18 2100-0500", &validity);
        assert_eq!(all.len(), 50);
        assert_eq!(
            all.first(),
            Some(&(at(2026, 10, 30, 21, 0), at(2026, 10, 31, 5, 0)))
        );
        assert_eq!(
            all.last(),
            Some(&(at(2026, 12, 18, 21, 0), at(2026, 12, 19, 5, 0)))
        );
    }

    /// NTM-001: Sonnenzeiten rechnet der Leser nicht; der Tag zählt ganz
    /// und der Zeitplan ist als ungefähr gekennzeichnet.
    #[test]
    fn ntm_001_schedule_sun_times_count_whole_day() {
        for raw in [
            "SR-SS",
            "MON-FRI SR-SS",
            "DAILY SS-2300",
            "DEC 24 0700-SS PLUS30",
        ] {
            let schedule = Schedule::parse(raw);
            assert!(schedule.is_read(), "{raw}");
            assert!(schedule.is_approximate(), "{raw}");
        }
        let validity = validity(at(2026, 12, 24, 0, 0), at(2026, 12, 24, 23, 59));
        assert_eq!(
            windows("DEC 24 0700-SS PLUS30", &validity),
            vec![(at(2026, 12, 24, 0, 0), at(2026, 12, 24, 23, 59))]
        );
        assert!(!Schedule::parse("DAILY 0700-1500").is_approximate());
    }

    /// NTM-001: Was der Leser nicht versteht, liest er nicht, statt zu
    /// raten. Der Wortlaut bleibt.
    #[test]
    fn ntm_001_schedule_unread_forms() {
        for raw in [
            "",
            "WED 0400-1200 EXC NOV 25",
            "ADDN ACTIVE. F) GND G) 2900FT AMSL",
            "DAILY 0700-2500",
            "MON 12 0700-0900",
            "PLUS30",
            "30-DEC 2100-0500",
            "DEC 30-JAN",
            "0700-1500 UTC",
        ] {
            let schedule = Schedule::parse(raw);
            assert!(!schedule.is_read(), "{raw}");
            assert!(!schedule.is_approximate(), "{raw}");
            let validity = validity(at(2026, 12, 1, 0, 0), at(2026, 12, 2, 0, 0));
            assert_eq!(
                schedule.windows(&validity, validity.from, at(2026, 12, 2, 0, 0)),
                None
            );
        }
        assert_eq!(
            Schedule::parse("WED  0400-1200\r\nEXC NOV 25").raw(),
            "WED 0400-1200 EXC NOV 25"
        );
    }

    /// NTM-001: Außerhalb der Gültigkeit wirkt nichts, und ein sehr langer
    /// Zeitraum wird nicht gerechnet.
    #[test]
    fn ntm_001_schedule_bounds() {
        let schedule = Schedule::parse("MON-FRI 0600-1800");
        let short = validity(at(2026, 12, 14, 0, 0), at(2026, 12, 15, 0, 0));
        assert_eq!(
            schedule.windows(&short, at(2026, 12, 16, 0, 0), at(2026, 12, 17, 0, 0)),
            Some(Vec::new())
        );
        assert_eq!(
            schedule.active_between(&short, at(2026, 12, 14, 19, 0), at(2026, 12, 14, 23, 0)),
            Some(false)
        );
        assert_eq!(
            schedule.active_between(&short, at(2026, 12, 14, 17, 0), at(2026, 12, 14, 23, 0)),
            Some(true)
        );
        let permanent = super::Validity {
            from: at(2026, 1, 1, 0, 0),
            until: ValidityEnd::Permanent,
        };
        assert_eq!(
            schedule.windows(&permanent, at(2026, 1, 1, 0, 0), at(2028, 1, 1, 0, 0)),
            None
        );
        assert_eq!(
            schedule
                .windows(&permanent, at(2027, 3, 1, 0, 0), at(2027, 3, 1, 23, 0))
                .unwrap(),
            vec![(at(2027, 3, 1, 6, 0), at(2027, 3, 1, 18, 0))]
        );
    }
}
