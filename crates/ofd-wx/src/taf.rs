//! TAF lesen und fragen, was er für einen Zeitpunkt vorhersagt.
//!
//! Ein TAF besteht aus der Vorhersage für den Beginn des Zeitraums und aus
//! Änderungsgruppen: `FM` (ab einem Zeitpunkt gilt Neues), `BECMG` (im
//! Zeitraum stellt sich Neues ein), `TEMPO` (zeitweise) und `PROB30` oder
//! `PROB40` (mit dieser Wahrscheinlichkeit). [`Taf::forecast_at`] setzt
//! daraus zusammen, was zu einem Zeitpunkt gilt und was zeitweise möglich
//! ist. Zusammengefasst oder geglättet wird dabei nichts.

use crate::conditions::{Conditions, Taken, is_missing_group, take_group};
use crate::error::WxError;
use crate::header::{groups, is_station, note_unknown, parse_report_time};
use crate::time::{DayTime, UnixTime};

/// Mehr Änderungsgruppen hat kein TAF; weitere werden nicht gelesen.
const MAX_CHANGE_GROUPS: usize = 64;

/// Ein Zeitraum, wie der TAF ihn nennt: `0106/0206`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Period {
    /// Beginn.
    pub from: DayTime,
    /// Ende.
    pub to: DayTime,
}

impl Period {
    /// Liest `TTSS/TTSS`.
    #[must_use]
    pub fn parse(token: &str) -> Option<Self> {
        let (from, to) = token.split_once('/')?;
        let from = DayTime::parse_ddhh(from)?;
        let to = DayTime::parse_ddhh(to)?;
        // Ein Beginn um 24 Uhr kommt nicht vor.
        (from.hour() <= 23).then_some(Self { from, to })
    }
}

/// Die Art einer Änderungsgruppe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChangeKind {
    /// `FM`: Ab dem Zeitpunkt gilt vollständig, was die Gruppe nennt.
    From,
    /// `BECMG`: Im Zeitraum stellt sich ein, was die Gruppe nennt; danach
    /// gilt es.
    Becoming,
    /// `TEMPO` oder `INTER`: Im Zeitraum zeitweise, jeweils kürzer als eine
    /// Stunde und zusammen weniger als die halbe Zeit.
    Temporary,
    /// `PROB30` oder `PROB40` ohne `TEMPO`: Im Zeitraum mit der genannten
    /// Wahrscheinlichkeit.
    Probable,
}

/// Eine Änderungsgruppe.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangeGroup {
    /// Die Art.
    pub kind: ChangeKind,
    /// Die Wahrscheinlichkeit in Prozent, wenn die Gruppe eine nennt (30
    /// oder 40). Mit [`ChangeKind::Temporary`] heißt das: zeitweise, mit
    /// dieser Wahrscheinlichkeit.
    pub probability: Option<u8>,
    /// Beginn.
    pub from: DayTime,
    /// Ende; `None` bei `FM`, das bis zur nächsten `FM`-Gruppe oder zum
    /// Ende des TAF gilt.
    pub to: Option<DayTime>,
    /// Was die Gruppe nennt.
    pub conditions: Conditions,
}

/// Ein gelesener TAF.
#[derive(Debug, Clone, PartialEq)]
pub struct Taf {
    /// Der Wortlaut, wie er gelesen wurde, in einer Zeile.
    pub raw: String,
    /// ICAO-Kennung des Platzes.
    pub station: String,
    /// Tag und Uhrzeit der Ausgabe in UTC.
    pub issued: Option<DayTime>,
    /// Der Zeitraum, für den der TAF gilt.
    pub valid: Period,
    /// Geänderte Vorhersage (`AMD`).
    pub amended: bool,
    /// Berichtigte Vorhersage (`COR`).
    pub corrected: bool,
    /// Die Vorhersage ist aufgehoben (`CNL`).
    pub cancelled: bool,
    /// Die Vorhersage fehlt (`NIL`).
    pub nil: bool,
    /// Die Vorhersage für den Beginn des Zeitraums.
    pub base: Conditions,
    /// Die Änderungsgruppen in der Reihenfolge des TAF.
    pub changes: Vec<ChangeGroup>,
    /// Die Bemerkungen nach `RMK` im Wortlaut.
    pub remarks: Option<String>,
    /// Gruppen, die der Leser nicht kennt.
    pub unknown: Vec<String>,
}

/// Eine zeitweise oder mit Wahrscheinlichkeit vorhergesagte Abweichung zu
/// einem Zeitpunkt.
#[derive(Debug, Clone, PartialEq)]
pub struct Deviation {
    /// [`ChangeKind::Temporary`] oder [`ChangeKind::Probable`].
    pub kind: ChangeKind,
    /// Die Wahrscheinlichkeit in Prozent, wenn genannt.
    pub probability: Option<u8>,
    /// Was dann gilt: die vorherrschenden Angaben, geändert um das, was die
    /// Gruppe nennt.
    pub conditions: Conditions,
}

/// Was ein TAF für einen Zeitpunkt vorhersagt.
#[derive(Debug, Clone, PartialEq)]
pub struct ForecastAt {
    /// Was vorherrschend gilt.
    pub prevailing: Conditions,
    /// Was sich gerade einstellt: Der Zeitpunkt liegt in einem
    /// `BECMG`-Zeitraum, und dies gilt an dessen Ende. Mehrere, wenn sich
    /// Zeiträume überlappen; jeder Eintrag baut auf dem vorigen auf.
    pub becoming: Vec<Conditions>,
    /// Was zeitweise oder mit Wahrscheinlichkeit abweicht.
    pub deviations: Vec<Deviation>,
}

impl ForecastAt {
    /// Alle Zustände, mit denen zu dem Zeitpunkt zu rechnen ist: der
    /// vorherrschende, die sich einstellenden und die Abweichungen.
    pub fn all(&self) -> impl Iterator<Item = &Conditions> {
        std::iter::once(&self.prevailing)
            .chain(self.becoming.iter())
            .chain(
                self.deviations
                    .iter()
                    .map(|deviation| &deviation.conditions),
            )
    }
}

/// Wohin die Gruppen gerade gehören.
enum Section {
    /// Zur Vorhersage für den Beginn.
    Base,
    /// Zu einer Änderungsgruppe.
    Change(ChangeGroup),
    /// Zu einer Änderungsgruppe ohne lesbaren Zeitraum; sie werden gelesen
    /// und verworfen.
    Unplaced(Conditions),
}

/// Der Kopf einer Änderungsgruppe.
struct Marker {
    kind: ChangeKind,
    probability: Option<u8>,
    /// `FM` trägt seinen Beginn in sich; die anderen nennen den Zeitraum in
    /// der nächsten Gruppe.
    from: Option<DayTime>,
}

fn parse_probability(token: &str) -> Option<u8> {
    match token {
        "PROB30" => Some(30),
        "PROB40" => Some(40),
        _ => None,
    }
}

/// Liest `FMTTSSMM`.
fn parse_from(token: &str) -> Option<DayTime> {
    let time = DayTime::parse_ddhhmm(token.strip_prefix("FM")?)?;
    (time.hour() <= 23).then_some(time)
}

/// Ob `token` eine Gruppe ist, die bewusst übergangen wird: höchste und
/// tiefste Temperatur (`TX05/0114Z`, `TNM01/0205Z`), die Windscherung
/// (`WS020/18040KT`) und der Höhenmesserwert (`QNH2992INS`)
/// amerikanischer Vorhersagen.
fn is_ignored(token: &str) -> bool {
    let temperature = (token.starts_with("TX") || token.starts_with("TN"))
        && token.ends_with('Z')
        && token.contains('/');
    let wind_shear = token.starts_with("WS") && token.ends_with("KT") && token.contains('/');
    let altimeter = token.starts_with("QNH") && token.ends_with("INS");
    temperature || wind_shear || altimeter || is_missing_group(token)
}

impl Taf {
    /// Liest einen TAF. Zeilenumbrüche zählen wie Leerzeichen.
    ///
    /// # Errors
    ///
    /// [`WxError`], wenn der Text leer oder zu lang ist oder Station oder
    /// Gültigkeitszeitraum fehlen. Unbekannte Gruppen sind kein Fehler.
    pub fn parse(text: &str) -> Result<Self, WxError> {
        let tokens = groups(text)?;
        let mut rest = tokens.iter().copied().peekable();

        let mut amended = false;
        let mut corrected = false;
        rest.next_if_eq(&"TAF");
        while let Some(flag) = rest.next_if(|token| matches!(*token, "AMD" | "COR")) {
            if flag == "AMD" {
                amended = true;
            } else {
                corrected = true;
            }
        }
        let station = rest
            .next()
            .filter(|token| is_station(token))
            .ok_or(WxError::MissingStation)?;
        let issued = rest.peek().copied().and_then(parse_report_time);
        if issued.is_some() {
            rest.next();
        }
        let nil = rest.next_if_eq(&"NIL").is_some();
        let valid = match rest.peek().copied().and_then(Period::parse) {
            Some(valid) => {
                rest.next();
                valid
            }
            // Ein fehlender TAF nennt keinen Zeitraum; ohne Ausgabezeit
            // ließe sich aber gar nichts zuordnen.
            None => match (nil, issued) {
                (true, Some(issued)) => Period {
                    from: issued,
                    to: issued,
                },
                _ => return Err(WxError::MissingValidity),
            },
        };

        let mut taf = Self {
            raw: tokens.join(" "),
            station: station.to_owned(),
            issued,
            valid,
            amended,
            corrected,
            cancelled: false,
            nil,
            base: Conditions::default(),
            changes: Vec::new(),
            remarks: None,
            unknown: Vec::new(),
        };

        let mut section = Section::Base;
        while let Some(token) = rest.next() {
            if token == "RMK" {
                taf.remarks = Some(rest.by_ref().collect::<Vec<_>>().join(" "));
                break;
            }
            if let Some(marker) = Self::marker(token, &mut rest) {
                let period = match marker.from {
                    Some(from) => Some((from, None)),
                    None => rest
                        .peek()
                        .copied()
                        .and_then(Period::parse)
                        .map(|period| (period.from, Some(period.to))),
                };
                taf.finish(std::mem::replace(&mut section, Section::Base));
                let Some((from, to)) = period else {
                    // Änderungsgruppe ohne Zeitraum: nicht zuzuordnen. Was
                    // folgt, darf weder in den Beginn noch in die Gruppe
                    // davor geraten.
                    note_unknown(&mut taf.unknown, token);
                    section = Section::Unplaced(Conditions::default());
                    continue;
                };
                if to.is_some() {
                    rest.next();
                }
                section = Section::Change(ChangeGroup {
                    kind: marker.kind,
                    probability: marker.probability,
                    from,
                    to,
                    conditions: Conditions::default(),
                });
                continue;
            }
            match token {
                "CNL" => taf.cancelled = true,
                "NIL" => taf.nil = true,
                _ => {
                    let conditions = match &mut section {
                        Section::Base => &mut taf.base,
                        Section::Change(group) => &mut group.conditions,
                        Section::Unplaced(conditions) => conditions,
                    };
                    match take_group(token, rest.peek().copied(), conditions) {
                        Taken::Yes => {}
                        Taken::WithNext => {
                            rest.next();
                        }
                        Taken::No if is_ignored(token) => {}
                        Taken::No => note_unknown(&mut taf.unknown, token),
                    }
                }
            }
        }
        taf.finish(section);
        Ok(taf)
    }

    /// Erkennt den Kopf einer Änderungsgruppe und liest bei `PROB30 TEMPO`
    /// das zweite Wort mit.
    fn marker<'a>(
        token: &'a str,
        rest: &mut std::iter::Peekable<impl Iterator<Item = &'a str>>,
    ) -> Option<Marker> {
        if let Some(probability) = parse_probability(token) {
            let temporary = rest
                .next_if(|next| matches!(*next, "TEMPO" | "INTER"))
                .is_some();
            return Some(Marker {
                kind: if temporary {
                    ChangeKind::Temporary
                } else {
                    ChangeKind::Probable
                },
                probability: Some(probability),
                from: None,
            });
        }
        match token {
            "BECMG" => Some(Marker {
                kind: ChangeKind::Becoming,
                probability: None,
                from: None,
            }),
            "TEMPO" | "INTER" => Some(Marker {
                kind: ChangeKind::Temporary,
                probability: None,
                from: None,
            }),
            _ => parse_from(token).map(|from| Marker {
                kind: ChangeKind::From,
                probability: None,
                from: Some(from),
            }),
        }
    }

    fn finish(&mut self, section: Section) {
        if let Section::Change(group) = section
            && self.changes.len() < MAX_CHANGE_GROUPS
        {
            self.changes.push(group);
        }
    }

    /// Beginn und Ende der Gültigkeit als Zeitpunkte. Monat und Jahr stehen
    /// nicht im TAF; der Beginn ist der Zeitpunkt, der `reference` (dem
    /// Abruf) am nächsten liegt, das Ende folgt ihm.
    #[must_use]
    pub fn valid_between(&self, reference: UnixTime) -> Option<(UnixTime, UnixTime)> {
        let from = self.valid.from.nearest_to(reference)?;
        let to = self.valid.to.first_at_or_after(from)?;
        Some((from, to))
    }

    /// Der Zeitpunkt der Ausgabe, siehe [`Taf::valid_between`].
    #[must_use]
    pub fn issued_at(&self, reference: UnixTime) -> Option<UnixTime> {
        self.issued?.nearest_to(reference)
    }

    /// Was der TAF für den Zeitpunkt `at` vorhersagt. `reference` ist der
    /// Abruf, siehe [`Taf::valid_between`].
    ///
    /// `None`, wenn `at` außerhalb der Gültigkeit liegt, der TAF aufgehoben
    /// ist oder fehlt, oder sich seine Zeiten nicht bestimmen lassen.
    #[must_use]
    pub fn forecast_at(&self, at: UnixTime, reference: UnixTime) -> Option<ForecastAt> {
        if self.cancelled || self.nil {
            return None;
        }
        let (valid_from, valid_to) = self.valid_between(reference)?;
        if at < valid_from || at > valid_to {
            return None;
        }
        let mut prevailing = self.base.clone();
        // Änderungen, die sich gerade einstellen, im Wortlaut der Gruppe.
        let mut setting_in: Vec<&Conditions> = Vec::new();
        let mut deviating: Vec<&ChangeGroup> = Vec::new();
        for group in &self.changes {
            let Some(from) = group.from.first_at_or_after(valid_from) else {
                continue;
            };
            let to = match group.to {
                Some(to) => to.first_at_or_after(from),
                None => Some(valid_to),
            };
            let Some(to) = to else {
                continue;
            };
            match group.kind {
                ChangeKind::From => {
                    if at >= from {
                        // Alles davor ist überholt, auch was sich gerade
                        // einstellte.
                        prevailing = group.conditions.clone();
                        setting_in.clear();
                    }
                }
                ChangeKind::Becoming => {
                    if at >= to {
                        prevailing = prevailing.changed_by(&group.conditions);
                    } else if at >= from {
                        setting_in.push(&group.conditions);
                    }
                }
                ChangeKind::Temporary | ChangeKind::Probable => {
                    if at >= from && at < to {
                        deviating.push(group);
                    }
                }
            }
        }
        let mut becoming = Vec::new();
        let mut latest = prevailing.clone();
        for change in setting_in {
            latest = latest.changed_by(change);
            becoming.push(latest.clone());
        }
        let deviations = deviating
            .into_iter()
            .map(|group| Deviation {
                kind: group.kind,
                probability: group.probability,
                conditions: prevailing.changed_by(&group.conditions),
            })
            .collect();
        Some(ForecastAt {
            prevailing,
            becoming,
            deviations,
        })
    }
}

#[cfg(test)]
mod tests {
    use ofd_units::HeightAgl;

    use super::{ChangeKind, Period, Taf};
    use crate::category::FlightCategory;
    use crate::conditions::Ceiling;
    use crate::error::WxError;
    use crate::time::UnixTime;

    fn at(day: u8, hour: u8, minute: u8) -> UnixTime {
        UnixTime::from_civil(2026, 12, day, hour, minute).unwrap()
    }

    const EDVE: &str = "TAF AMD EDVE 010645Z 0106/0115 19005KT 6000 OVC005
  TEMPO 0106/0109 1200 BCFG OVC001
  PROB40
  TEMPO 0106/0109 SCT005
  BECMG 0109/0112 CAVOK";

    /// WX-001: Ein TAF mit Änderungsgruppen über mehrere Zeilen, wie er am
    /// 1.12.2026 ausgegeben wurde.
    #[test]
    fn wx_001_taf_is_read_completely() {
        let taf = Taf::parse(EDVE).unwrap();
        assert_eq!(taf.station, "EDVE");
        assert!(taf.amended && !taf.corrected && !taf.cancelled && !taf.nil);
        let issued = taf.issued.unwrap();
        assert_eq!((issued.day(), issued.hour(), issued.minute()), (1, 6, 45));
        assert_eq!(taf.valid, Period::parse("0106/0115").unwrap());
        assert_eq!(taf.base.visibility.unwrap().distance.as_m(), 6000.0);
        assert_eq!(taf.changes.len(), 3);
        assert_eq!(taf.changes[0].kind, ChangeKind::Temporary);
        assert_eq!(taf.changes[0].probability, None);
        assert_eq!(taf.changes[0].conditions.weather[0].code(), "BCFG");
        // `PROB40` und `TEMPO` standen auf zwei Zeilen und gehören zusammen.
        assert_eq!(taf.changes[1].kind, ChangeKind::Temporary);
        assert_eq!(taf.changes[1].probability, Some(40));
        assert_eq!(taf.changes[1].conditions.sky.len(), 1);
        assert_eq!(taf.changes[2].kind, ChangeKind::Becoming);
        assert!(taf.changes[2].conditions.cavok);
        assert!(taf.unknown.is_empty());
        assert_eq!(
            taf.raw,
            "TAF AMD EDVE 010645Z 0106/0115 19005KT 6000 OVC005 TEMPO 0106/0109 1200 BCFG \
             OVC001 PROB40 TEMPO 0106/0109 SCT005 BECMG 0109/0112 CAVOK"
        );
    }

    /// WX-010: Was zu einem Zeitpunkt gilt: vorherrschend, zeitweise, sich
    /// einstellend, und nach `BECMG` das Neue.
    #[test]
    fn wx_010_forecast_at_a_time() {
        let taf = Taf::parse(EDVE).unwrap();
        let fetched = at(1, 7, 5);
        assert_eq!(
            taf.valid_between(fetched),
            Some((at(1, 6, 0), at(1, 15, 0)))
        );
        assert_eq!(taf.issued_at(fetched), Some(at(1, 6, 45)));

        let morning = taf.forecast_at(at(1, 8, 0), fetched).unwrap();
        assert_eq!(
            morning.prevailing.ceiling(),
            Ceiling::At(HeightAgl::from_ft(500.0).unwrap())
        );
        assert_eq!(
            morning.prevailing.flight_category(),
            Some(FlightCategory::Ifr)
        );
        assert!(morning.becoming.is_empty());
        assert_eq!(morning.deviations.len(), 2);
        // Zeitweise 1200 m in Nebelschwaden unter OVC001; der Wind bleibt.
        let fog = &morning.deviations[0];
        assert_eq!(fog.conditions.flight_category(), Some(FlightCategory::Lifr));
        assert_eq!(fog.conditions.wind, taf.base.wind);
        // Mit 40 Prozent zeitweise nur SCT005: Sicht bleibt 6000 m.
        let better = &morning.deviations[1];
        assert_eq!(better.probability, Some(40));
        assert_eq!(better.conditions.ceiling(), Ceiling::None);
        assert_eq!(
            better.conditions.flight_category(),
            Some(FlightCategory::Mvfr)
        );
        assert_eq!(morning.all().count(), 3);

        // Um 09:00 enden die TEMPO-Gruppen, und CAVOK beginnt sich
        // einzustellen.
        let turning = taf.forecast_at(at(1, 9, 0), fetched).unwrap();
        assert!(turning.deviations.is_empty());
        assert!(!turning.prevailing.cavok);
        assert_eq!(turning.becoming.len(), 1);
        assert!(turning.becoming[0].cavok);

        let noon = taf.forecast_at(at(1, 12, 0), fetched).unwrap();
        assert!(noon.prevailing.cavok);
        assert!(noon.becoming.is_empty());
        assert_eq!(noon.prevailing.flight_category(), Some(FlightCategory::Vfr));
        // CAVOK ersetzt Sicht und Wolken, der Wind bleibt.
        assert_eq!(noon.prevailing.wind, taf.base.wind);

        // Außerhalb der Gültigkeit gibt es keine Vorhersage.
        assert_eq!(taf.forecast_at(at(1, 5, 59), fetched), None);
        assert!(taf.forecast_at(at(1, 15, 0), fetched).is_some());
        assert_eq!(taf.forecast_at(at(1, 15, 1), fetched), None);
    }

    /// WX-010: `FM` ersetzt alles, auch über Mitternacht und den
    /// Monatswechsel; `PROB30` ohne `TEMPO` ist eine eigene Art.
    #[test]
    fn wx_010_from_groups_and_month_change() {
        let taf = Taf::parse(
            "TAF KXYZ 311730Z 3118/0124 18010KT P6SM SCT030 \
             FM312200 20012G20KT 3SM -RA BKN015 \
             PROB30 0102/0106 1SM TSRA OVC008CB \
             FM010800 27008KT P6SM SKC",
        )
        .unwrap();
        assert!(taf.unknown.is_empty(), "{:?}", taf.unknown);
        assert_eq!(taf.changes[0].kind, ChangeKind::From);
        assert_eq!(taf.changes[0].to, None);
        assert_eq!(taf.changes[1].kind, ChangeKind::Probable);
        assert_eq!(taf.changes[1].probability, Some(30));

        let fetched = UnixTime::from_civil(2026, 12, 31, 18, 5).unwrap();
        let new_year = |day, hour| UnixTime::from_civil(2027, 1, day, hour, 0).unwrap();
        assert_eq!(
            taf.valid_between(fetched),
            Some((
                UnixTime::from_civil(2026, 12, 31, 18, 0).unwrap(),
                new_year(2, 0)
            ))
        );
        let evening = taf
            .forecast_at(UnixTime::from_civil(2026, 12, 31, 21, 59).unwrap(), fetched)
            .unwrap();
        assert_eq!(
            evening.prevailing.flight_category(),
            Some(FlightCategory::Vfr)
        );
        let night = taf.forecast_at(new_year(1, 3), fetched).unwrap();
        assert_eq!(
            night.prevailing.flight_category(),
            Some(FlightCategory::Mvfr)
        );
        assert_eq!(night.deviations.len(), 1);
        assert_eq!(night.deviations[0].kind, ChangeKind::Probable);
        assert_eq!(
            night.deviations[0].conditions.flight_category(),
            Some(FlightCategory::Ifr)
        );
        assert!(night.deviations[0].conditions.weather[0].is_thunderstorm());
        let morning = taf.forecast_at(new_year(1, 9), fetched).unwrap();
        assert_eq!(
            morning.prevailing.flight_category(),
            Some(FlightCategory::Vfr)
        );
        assert!(morning.prevailing.weather.is_empty());
        assert!(morning.deviations.is_empty());
    }

    /// WX-010: Aufeinanderfolgende `BECMG` bauen aufeinander auf; `NSW`
    /// beendet das Wetter.
    #[test]
    fn wx_010_becoming_groups_build_on_each_other() {
        let taf = Taf::parse(
            "TAF AMD LKKV 010645Z 0106/0206 12004KT 3000 BR SCT004 OVC014
  TEMPO 0106/0108 2000 -FZDZ BR BKN004
  BECMG 0110/0112 6000 NSW
  BECMG 0118/0120 3000 BR OVC004
  TEMPO 0120/0202 1200 -FZDZ BR BKN002
  BECMG 0202/0204 1500 BR NSC",
        )
        .unwrap();
        let fetched = at(1, 7, 5);
        let afternoon = taf.forecast_at(at(1, 14, 0), fetched).unwrap();
        assert_eq!(
            afternoon.prevailing.visibility.unwrap().distance.as_m(),
            6000.0
        );
        assert!(afternoon.prevailing.weather.is_empty());
        // Die Wolken nennt die Gruppe nicht; OVC014 bleibt.
        assert_eq!(
            afternoon.prevailing.ceiling(),
            Ceiling::At(HeightAgl::from_ft(1400.0).unwrap())
        );
        let night = taf.forecast_at(at(1, 23, 0), fetched).unwrap();
        assert_eq!(
            night.prevailing.flight_category(),
            Some(FlightCategory::Lifr)
        );
        assert_eq!(night.deviations.len(), 1);
        assert!(night.deviations[0].conditions.weather[0].is_freezing());
        let end = taf.forecast_at(at(2, 5, 0), fetched).unwrap();
        assert_eq!(end.prevailing.visibility.unwrap().distance.as_m(), 1500.0);
        assert_eq!(end.prevailing.ceiling(), Ceiling::None);
        assert_eq!(end.prevailing.flight_category(), Some(FlightCategory::Lifr));
    }

    /// WX-001: Aufgehobene und fehlende TAF, übergangene Gruppen,
    /// Unbekanntes und Unlesbares.
    #[test]
    fn wx_001_special_and_broken_tafs() {
        let cancelled = Taf::parse("TAF AMD EDDB 010900Z 0109/0215 CNL").unwrap();
        assert!(cancelled.cancelled);
        assert_eq!(cancelled.forecast_at(at(1, 12, 0), at(1, 9, 5)), None);

        let nil = Taf::parse("TAF EDDB 010500Z NIL").unwrap();
        assert!(nil.nil);
        assert_eq!(nil.forecast_at(at(1, 6, 0), at(1, 5, 5)), None);

        let extras = Taf::parse(
            "TAF COR ETNL 010500Z 0106/0118 20005KT 2000 BR OVC002 TX05/0114Z TNM01/0205Z \
             WS020/18040KT QNH2992INS XYZZY RMK NXT 0109",
        )
        .unwrap();
        assert!(extras.corrected);
        assert_eq!(extras.unknown, ["XYZZY"]);
        assert_eq!(extras.remarks.as_deref(), Some("NXT 0109"));

        // Eine Änderungsgruppe ohne Zeitraum ist nicht zuzuordnen: Sie und
        // ihr Inhalt ändern weder den Beginn noch die Gruppe davor.
        let broken = Taf::parse(
            "TAF EDDB 010500Z 0106/0206 20005KT 9999 SCT030 TEMPO 0110/0112 4000 RA \
             BECMG 0300 FG VV001",
        )
        .unwrap();
        assert_eq!(broken.unknown, ["BECMG"]);
        assert_eq!(broken.changes.len(), 1);
        assert_eq!(
            broken.changes[0]
                .conditions
                .visibility
                .unwrap()
                .distance
                .as_m(),
            4000.0
        );
        assert_eq!(broken.base.visibility.unwrap().distance.as_m(), 10_000.0);

        assert_eq!(Taf::parse(""), Err(WxError::Empty));
        assert_eq!(Taf::parse("TAF"), Err(WxError::MissingStation));
        assert_eq!(Taf::parse("TAF EDDB"), Err(WxError::MissingValidity));
        assert_eq!(
            Taf::parse("TAF EDDB 010500Z 20005KT 9999"),
            Err(WxError::MissingValidity)
        );
        assert_eq!(Period::parse("0124/0206"), None);
        assert_eq!(Period::parse("0106"), None);
        assert_eq!(Period::parse("0106/02060"), None);
    }
}
