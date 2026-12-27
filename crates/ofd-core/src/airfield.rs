//! Die Skizze eines Flugplatzes aus den Pistendaten (UX-041): der sechste
//! Schritt des Umbaus der Bedienung nach `docs/bedienung-c3.md`.
//!
//! Das Blatt „Flugplatz“ zeigt oben eine Skizze: jede Piste mit Richtung
//! und Länge im richtigen Verhältnis, Norden oben, dazu der Wind als Pfeil
//! und die Piste, die gegen den Wind liegt. Hier wird gerechnet und
//! formuliert, was die Skizze zeigt; die Oberfläche zeichnet nur.
//!
//! Die Skizze ist keine Anflugkarte. Sie kennt nur, was die Daten je
//! Pistenrichtung nennen: Bezeichnung, Richtung, Länge, Breite, Belag und
//! Betriebszustand. Wo die Pisten auf dem Platz liegen, steht nicht in den
//! Daten: Die Skizze legt sie um eine gemeinsame Mitte, parallele Pisten
//! nebeneinander (nach „L“, „C“ und „R“ geordnet), und sagt das dazu.
//! Platzrunde, Rollwege und Hindernisse zeigt sie nicht.
//!
//! Bezugssysteme: Der Wind aus dem METAR ist rechtweisend. Die Richtung
//! einer Piste steht in den Daten als rechtweisend
//! ([`ofd_navdata::Runway::true_heading`]) und gilt hier als das, was die
//! Quelle sagt; mit beiden rechnet seit M8 [`ofd_wx::runway_wind`], und
//! diese Skizze übernimmt das Ergebnis aus [`AirportWeather`], ohne neu zu
//! rechnen. Die Bezeichnung einer Piste ist missweisend, auf zehn Grad
//! gerundet. Der Kern hält beides gegeneinander: Liegen die Bezeichnung und
//! die Richtung aus den Daten, mit der Missweisung am Platz umgerechnet,
//! weiter als [`DESIGNATOR_TOLERANCE_DEG`] auseinander, sagt die Skizze das
//! und nennt keine Piste gegen den Wind. Aufgelöst wird der Widerspruch
//! nicht.
//!
//! Quelle und Alter stehen immer dabei: beim Wind die Station, ihre
//! Entfernung zum Platz und das Alter der Meldung, bei den Pisten die
//! Quelle der Daten mit ihrem Stand. Ist die Meldung veraltet oder gibt es
//! im Umkreis keine (die Grenzen sind die von M8: 90 Minuten und
//! [`crate::weather::NEARBY_STATION_NM`]), zeigt die Skizze keinen Wind und
//! keine Piste gegen den Wind, sondern den Grund.

use std::sync::Arc;
use std::time::Duration;

use ofd_navdata::{Airport, Runway, RunwayStatus, Surface};
use ofd_units::{Distance, MagneticCourse, MagneticVariation, Speed, TrueCourse};
use ofd_wx::{RunwayWind, WindDirection};

use crate::labels;
use crate::time::german_date;
use crate::weather::{
    AirportWeather, MetarView, NEARBY_STATION_NM, ReportOrigin, WEATHER_SOURCE, age_text,
    runway_wind_text, wind_text,
};
use crate::wording;

/// Liegen die Bezeichnung einer Piste und ihre Richtung aus den Daten
/// weiter auseinander als so viele Grad, gilt die Richtung als fraglich.
/// Eine Bezeichnung ist auf zehn Grad gerundet und folgt der Missweisung
/// oft erst nach Jahren; fünfzehn Grad lassen dafür Platz und fangen
/// trotzdem vertauschte oder falsche Richtungen.
pub const DESIGNATOR_TOLERANCE_DEG: f64 = 15.0;

/// Pisten, deren Achsen höchstens so viele Grad auseinanderliegen, zeichnet
/// die Skizze als parallel nebeneinander.
const PARALLEL_WITHIN_DEG: f64 = 10.0;

/// Abstand paralleler Pisten in der Skizze, als Anteil der längsten Piste.
/// Der wirkliche Abstand steht nicht in den Daten.
const PARALLEL_SPACING: f64 = 0.25;

/// So lang zeichnet die Skizze eine Piste, deren Länge die Daten nicht
/// nennen, wenn auch keine andere Piste des Platzes eine Länge hat.
const UNKNOWN_LENGTH_M: f64 = 600.0;

/// Unter diesem Gegenwind liegt keine Piste „gegen den Wind“: Der Wind
/// steht dann quer.
const LEAST_HEADWIND_KT: f64 = 0.5;

/// Ein Punkt der Skizze: Meter nach Osten und nach Norden von ihrer Mitte.
/// Die Mitte ist nicht der Flugplatzbezugspunkt, sondern nur die Mitte der
/// Zeichnung.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SketchPoint {
    /// Meter nach Osten; nach Westen negativ.
    pub east_m: f64,
    /// Meter nach Norden; nach Süden negativ.
    pub north_m: f64,
}

impl SketchPoint {
    /// Die Mitte der Skizze.
    pub const CENTRE: Self = Self {
        east_m: 0.0,
        north_m: 0.0,
    };

    /// Der Punkt `meters` weiter in Richtung `course`.
    fn moved(self, course: TrueCourse, meters: f64) -> Self {
        let angle = course.as_degrees().to_radians();
        Self {
            east_m: self.east_m + meters * angle.sin(),
            north_m: self.north_m + meters * angle.cos(),
        }
    }

    /// Abstand von der Mitte in Metern.
    fn reach_m(self) -> f64 {
        self.east_m.hypot(self.north_m)
    }
}

/// Ein Ende einer Piste: die Richtung, in der von dort gestartet und
/// gelandet wird.
#[derive(Debug, Clone, PartialEq)]
pub struct StripEnd {
    /// Bezeichnung, z.B. `07` oder `25L`.
    pub designator: String,
    /// Die Richtung aus den Daten.
    pub heading: TrueCourse,
    /// Wo die Piste in dieser Richtung beginnt; dort steht die Bezeichnung.
    pub threshold: SketchPoint,
    /// Gegen- und Seitenwind beim mittleren Wind, wenn die Skizze einen
    /// Wind zeigt.
    pub wind: Option<RunwayWind>,
    /// Gegen- und Seitenwind in Böen, wenn die Meldung Böen nennt.
    pub gust: Option<RunwayWind>,
    /// Ob dieses Ende gegen den Wind liegt.
    pub into_wind: bool,
    /// Ob Bezeichnung und Richtung in den Daten nicht zusammenpassen.
    pub doubtful: bool,
}

/// Eine Piste der Skizze mit ihren ein oder zwei Enden.
#[derive(Debug, Clone, PartialEq)]
pub struct Strip {
    /// Die Enden. Das erste beginnt bei `from`; ein zweites bei `to`.
    pub ends: Vec<StripEnd>,
    /// Das eine Ende der Piste.
    pub from: SketchPoint,
    /// Das andere Ende.
    pub to: SketchPoint,
    /// Die Länge aus den Daten; `None`, wenn sie fehlt. Die Skizze zeichnet
    /// die Piste dann in einer angenommenen Länge und sagt das.
    pub length: Option<Distance>,
    /// Die Breite aus den Daten.
    pub width: Option<Distance>,
    /// Der Belag.
    pub surface: Surface,
    /// Der Betriebszustand.
    pub status: RunwayStatus,
}

impl Strip {
    /// Die Bezeichnung der Piste, z.B. `07/25`.
    #[must_use]
    pub fn name(&self) -> String {
        self.ends
            .iter()
            .map(|end| end.designator.as_str())
            .collect::<Vec<_>>()
            .join("/")
    }

    /// Ob die Piste nach den Daten nicht benutzbar ist.
    #[must_use]
    pub fn closed(&self) -> bool {
        matches!(
            self.status,
            RunwayStatus::Closed | RunwayStatus::TemporarilyClosed
        )
    }

    /// Maße und Belag in einer Zeile, z.B. `07/25 · 1510 × 23 m · Asphalt`.
    #[must_use]
    pub fn line(&self) -> String {
        let size = match (self.length, self.width) {
            (Some(length), Some(width)) => {
                format!("{:.0} × {:.0} m", length.as_m(), width.as_m())
            }
            (Some(length), None) => format!("{:.0} m", length.as_m()),
            (None, _) => "Länge nicht in den Daten".to_owned(),
        };
        let mut parts = vec![self.name(), size, labels::surface(self.surface).to_owned()];
        let status = labels::runway_status(self.status);
        if !status.is_empty() {
            parts.push(status.to_owned());
        }
        parts.join(" · ")
    }
}

/// Der Wind, wie die Skizze ihn zeigt.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchWind {
    /// In Zahlen, z.B. `Wind aus 170° mit 7 kt`. Die Richtung ist
    /// rechtweisend, wie das METAR sie nennt.
    pub text: String,
    /// Woher der Wind weht, für den Pfeil. `None` bei Windstille, bei
    /// umlaufendem Wind und wenn die Meldung keine Richtung nennt.
    pub from: Option<TrueCourse>,
    /// Die mittlere Geschwindigkeit.
    pub speed: Option<Speed>,
    /// Böen, wenn gemeldet.
    pub gust: Option<Speed>,
    /// Die Station.
    pub origin: ReportOrigin,
    /// Alter der Meldung.
    pub age: Option<Duration>,
    /// Quelle und Alter in einer Zeile, z.B. `METAR EDDB · 15 min alt ·
    /// aviationweather.gov (NOAA/NWS)`.
    pub source: String,
    /// Der Satz, dass der Wind nicht vom Platz stammt, mit Station und
    /// Entfernung. `None`, wenn es die Meldung des Platzes ist.
    pub elsewhere: Option<String>,
}

/// Die Piste oder die Pisten, die gegen den Wind liegen.
#[derive(Debug, Clone, PartialEq)]
pub struct IntoWind {
    /// Die Bezeichnungen der Enden, z.B. `25` oder `24L` und `24R`.
    pub designators: Vec<String>,
    /// Gegen- und Seitenwind dort beim mittleren Wind.
    pub wind: RunwayWind,
    /// Gegen- und Seitenwind in Böen, wenn die Meldung Böen nennt.
    pub gust: Option<RunwayWind>,
}

impl IntoWind {
    /// Die Überschrift, z.B. `Piste 25 liegt gegen den Wind`.
    #[must_use]
    pub fn title(&self) -> String {
        match self.designators.as_slice() {
            [one] => format!("Piste {one} liegt gegen den Wind"),
            many => format!("Pisten {} liegen gegen den Wind", listed(many)),
        }
    }

    /// Die Anteile, z.B. `Gegenwind 10 kt, Seitenwind 1 kt von links`.
    #[must_use]
    pub fn components(&self) -> String {
        runway_wind_text(self.wind)
    }

    /// Die Anteile in Böen, z.B. `in Böen Gegenwind 20 kt, Seitenwind 1 kt
    /// von links`.
    #[must_use]
    pub fn gust_components(&self) -> Option<String> {
        self.gust
            .map(|gust| format!("in Böen {}", runway_wind_text(gust)))
    }
}

/// Antwort auf `airport.sketch`: was die Skizze eines Flugplatzes zeigt.
#[derive(Debug, Clone, PartialEq)]
pub struct AirfieldSketch {
    /// Der Flugplatz.
    pub airport: Arc<Airport>,
    /// Die Pisten. Leer, wenn die Daten keine Piste mit Richtung nennen;
    /// dann sagt `missing`, was fehlt.
    pub strips: Vec<Strip>,
    /// Der größte Abstand eines Pistenendes von der Mitte der Skizze. Die
    /// Oberfläche wählt danach ihren Maßstab.
    pub reach_m: f64,
    /// Was fehlt, wenn es keine Skizze gibt.
    pub missing: Option<String>,
    /// Der Wind, wenn es eine aktuelle Meldung mit Wind gibt.
    pub wind: Option<SketchWind>,
    /// Warum die Skizze keinen Wind zeigt.
    pub wind_missing: Option<String>,
    /// Die Piste gegen den Wind.
    pub into_wind: Option<IntoWind>,
    /// Warum die Skizze keine Piste gegen den Wind nennt, obwohl sie einen
    /// Wind zeigt.
    pub into_wind_missing: Option<String>,
    /// Der Hinweis, dass Bezeichnung und Richtung einer Piste in den Daten
    /// nicht zusammenpassen.
    pub doubt: Option<String>,
    /// Weitere Hinweise zur Skizze: was nicht gezeichnet ist, was
    /// angenommen ist, was geschlossen ist.
    pub hints: Vec<String>,
    /// Quelle und Stand der Pistendaten, z.B. `Pisten: openAIP, Stand
    /// 28.11.2026`.
    pub runway_source: String,
    /// Der Satz, dass die Skizze keine Anflugkarte ist. Fehlt, wo es keine
    /// Skizze gibt.
    pub caveat: Option<&'static str>,
    /// Was stattdessen maßgeblich ist.
    pub authority: &'static str,
}

/// Eine Pistenrichtung der Daten mit dem, was die Skizze dazu braucht.
struct Direction<'a> {
    runway: &'a Runway,
    heading: TrueCourse,
    wind: Option<RunwayWind>,
    gust: Option<RunwayWind>,
    doubtful: bool,
}

/// Eine Piste, bevor sie ihren Platz in der Skizze hat.
struct Draft<'a> {
    ends: Vec<&'a Direction<'a>>,
    length: Option<Distance>,
}

/// Eine Aufzählung in Worten: `24L und 24R`, `07L, 07C und 07R`.
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} und {last}", first.join(", ")),
    }
}

/// Zahl und Zusatz einer Bezeichnung: `25L` ist 25 und `L`. `None`, wenn
/// sie nicht mit einer Zahl von 1 bis 36 beginnt.
fn designator_parts(designator: &str) -> Option<(u32, &str)> {
    let text = designator.trim();
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let (number, suffix) = text.split_at_checked(digits)?;
    let number: u32 = number.parse().ok()?;
    (1..=36).contains(&number).then_some((number, suffix))
}

/// Die Richtung, die eine Bezeichnung nennt: missweisend, auf zehn Grad.
fn designated_course(designator: &str) -> Option<MagneticCourse> {
    let (number, _) = designator_parts(designator)?;
    MagneticCourse::from_degrees(f64::from(number % 36) * 10.0).ok()
}

/// Die Bezeichnung der Gegenrichtung: `07L` wird `25R`.
fn reciprocal_designator(designator: &str) -> Option<String> {
    let (number, suffix) = designator_parts(designator)?;
    let opposite = (number + 17) % 36 + 1;
    let suffix = match suffix {
        "L" => "R",
        "R" => "L",
        other => other,
    };
    Some(format!("{opposite:02}{suffix}"))
}

/// Ob Bezeichnung und Richtung einer Piste nicht zusammenpassen. Die
/// Richtung aus den Daten wird dazu mit der Missweisung am Platz
/// umgerechnet; ohne Missweisung zählt sie, wie sie ist. Eine Bezeichnung
/// ohne lesbare Zahl lässt sich nicht prüfen und gilt nicht als fraglich.
fn is_doubtful(
    designator: &str,
    heading: TrueCourse,
    variation: Option<MagneticVariation>,
) -> bool {
    let Some(designated) = designated_course(designator) else {
        return false;
    };
    let magnetic = heading.to_magnetic(variation.unwrap_or(MagneticVariation::ZERO));
    designated.turn_to(magnetic).abs() > DESIGNATOR_TOLERANCE_DEG
}

/// Ob zwei Richtungen einander entgegengesetzt sind.
fn opposite(a: TrueCourse, b: TrueCourse) -> bool {
    a.reciprocal().turn_to(b).abs() <= 5.0
}

fn same_length(a: Option<Distance>, b: Option<Distance>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a.as_m() - b.as_m()).abs() <= 1.0,
        (None, None) => true,
        _ => false,
    }
}

/// Sucht zu jeder Richtung die Gegenrichtung derselben Piste. Zuerst
/// zählt, was in allem passt: Bezeichnung, Richtung, Länge und Belag; so
/// finden auch zwei Pisten mit derselben Bezeichnung (Gras neben Asphalt)
/// ihre eigenen Enden. Danach genügen Bezeichnung und Richtung, dann
/// Richtung, Länge und Belag. Zuletzt genügen Bezeichnung, Länge und Belag:
/// Nennen die Daten für die beiden Enden einer Piste Richtungen, die
/// einander nicht entgegengesetzt sind, bleibt es eine Piste, und die
/// Skizze sagt das. Was übrig bleibt, ist eine Piste mit einem bekannten
/// Ende.
fn pair(directions: &[Direction<'_>]) -> Vec<(usize, Option<usize>)> {
    let named = |a: &Direction<'_>, b: &Direction<'_>| {
        reciprocal_designator(&a.runway.designator).is_some_and(|name| name == b.runway.designator)
    };
    let alike = |a: &Direction<'_>, b: &Direction<'_>| {
        same_length(a.runway.length, b.runway.length) && a.runway.surface == b.runway.surface
    };
    type Rule<'r> = &'r dyn Fn(&Direction<'_>, &Direction<'_>) -> bool;
    let facing = |a: &Direction<'_>, b: &Direction<'_>| opposite(a.heading, b.heading);
    let strict = |a: &Direction<'_>, b: &Direction<'_>| named(a, b) && alike(a, b) && facing(a, b);
    let by_name = |a: &Direction<'_>, b: &Direction<'_>| named(a, b) && facing(a, b);
    let by_shape = |a: &Direction<'_>, b: &Direction<'_>| alike(a, b) && facing(a, b);
    let askew = |a: &Direction<'_>, b: &Direction<'_>| named(a, b) && alike(a, b);
    let rules: [Rule<'_>; 4] = [&strict, &by_name, &by_shape, &askew];
    let mut partner: Vec<Option<usize>> = vec![None; directions.len()];
    for rule in rules {
        for (first, a) in directions.iter().enumerate() {
            if partner.get(first).copied().flatten().is_some() {
                continue;
            }
            let found = directions.iter().enumerate().find(|(second, b)| {
                *second > first && partner.get(*second).copied().flatten().is_none() && rule(a, b)
            });
            if let Some((second, _)) = found {
                if let Some(slot) = partner.get_mut(first) {
                    *slot = Some(second);
                }
                if let Some(slot) = partner.get_mut(second) {
                    *slot = Some(first);
                }
            }
        }
    }
    partner
        .iter()
        .enumerate()
        .filter(|(index, other)| other.is_none_or(|other| other > *index))
        .map(|(index, other)| (index, *other))
        .collect()
}

/// Auf welcher Seite eine Piste unter parallelen liegt, in Richtung
/// `reference` gesehen: links −1, rechts 1, sonst 0. Es zählt der Zusatz
/// des Endes, das in diese Richtung zeigt.
fn side(ends: &[&Direction<'_>], reference: TrueCourse) -> i8 {
    let along = ends
        .iter()
        .find(|end| reference.turn_to(end.heading).abs() <= 90.0);
    let suffix = along
        .and_then(|end| designator_parts(&end.runway.designator))
        .map(|(_, suffix)| suffix);
    match suffix {
        Some("L") => -1,
        Some("R") => 1,
        _ => 0,
    }
}

/// Der Winkel zwischen zwei Achsen in Grad, 0 bis 90: Eine Piste hat keine
/// Richtung, nur eine Achse.
fn axis_angle(a: TrueCourse, b: TrueCourse) -> f64 {
    let turn = a.turn_to(b).abs();
    turn.min(180.0 - turn)
}

/// Der Wind für die Skizze aus der Meldung, oder der Grund, warum sie
/// keinen zeigt.
fn sketch_wind(weather: &AirportWeather) -> Result<SketchWind, String> {
    let Some(view) = &weather.metar else {
        return Err(if weather.status.metar.reports == 0 {
            "Kein Wind: noch kein Wetter geladen".to_owned()
        } else {
            format!("Kein Wind: keine Station mit METAR im Umkreis von {NEARBY_STATION_NM:.0} NM")
        });
    };
    if view.stale {
        return Err(match view.age {
            Some(age) => format!(
                "Kein Wind: Die Meldung von {} ist veraltet ({} alt)",
                view.origin.station,
                age_text(age)
            ),
            None => format!(
                "Kein Wind: Das Alter der Meldung von {} ist unbekannt",
                view.origin.station
            ),
        });
    }
    let Some(wind) = &view.metar.conditions.wind else {
        return Err(format!(
            "Kein Wind: Die Meldung von {} nennt keinen",
            view.origin.station
        ));
    };
    let from = match wind.direction {
        Some(WindDirection::From(course)) if !wind.is_calm() => Some(course),
        _ => None,
    };
    Ok(SketchWind {
        text: if wind.is_calm() {
            wind_text(wind)
        } else {
            format!("Wind {}", wind_text(wind))
        },
        from,
        speed: wind.speed,
        gust: wind.gust,
        origin: view.origin.clone(),
        age: view.age,
        source: wind_source(view),
        elsewhere: view
            .origin
            .distance
            .map(|_| format!("Wind nicht vom Platz: {}", view.origin.label())),
    })
}

/// Quelle und Alter des Winds in einer Zeile.
fn wind_source(view: &MetarView) -> String {
    format!(
        "METAR {} · {} · {WEATHER_SOURCE}",
        view.origin.station,
        view.age_label()
    )
}

/// Die Skizze eines Flugplatzes aus seinen Pistendaten und dem Wetter, wie
/// M8 es zum Platz nennt (UX-041). `variation` ist die Missweisung am
/// Platz; mit ihr hält der Kern Bezeichnung und Richtung gegeneinander.
#[must_use]
pub fn sketch(weather: &AirportWeather, variation: Option<MagneticVariation>) -> AirfieldSketch {
    let airport = &weather.airport;
    let wind = sketch_wind(weather);
    let mut hints = Vec::new();

    // Die Richtungen mit dem Wind je Piste, wie M8 ihn gerechnet hat: in
    // der Reihenfolge der Daten, ohne die Pisten ohne Richtung.
    let known: Vec<(&Runway, TrueCourse)> = airport
        .runways
        .iter()
        .filter_map(|runway| Some((runway, runway.true_heading?)))
        .collect();
    let lines = &weather.runway_winds;
    let computed = wind.is_ok() && lines.len() == known.len();
    let directions: Vec<Direction<'_>> = known
        .iter()
        .enumerate()
        .map(|(index, (runway, heading))| {
            let line = lines
                .get(index)
                .filter(|line| computed && line.designator == runway.designator);
            Direction {
                runway,
                heading: *heading,
                wind: line.map(|line| line.wind),
                gust: line.and_then(|line| line.gust),
                doubtful: is_doubtful(&runway.designator, *heading, variation),
            }
        })
        .collect();
    for runway in airport
        .runways
        .iter()
        .filter(|runway| runway.true_heading.is_none())
    {
        hints.push(format!(
            "Piste {}: Richtung nicht in den Daten, nicht gezeichnet",
            runway.designator
        ));
    }

    // Enden zu Pisten zusammenführen.
    let pairs = pair(&directions);
    let longest = directions
        .iter()
        .filter_map(|direction| direction.runway.length)
        .map(Distance::as_m)
        .fold(0.0, f64::max);
    let assumed = if longest > 0.0 {
        longest
    } else {
        UNKNOWN_LENGTH_M
    };

    let drafts: Vec<Draft<'_>> = pairs
        .iter()
        .filter_map(|(first, second)| {
            let a = directions.get(*first)?;
            let b = second.and_then(|second| directions.get(second));
            let length = [Some(a), b]
                .into_iter()
                .flatten()
                .filter_map(|end| end.runway.length)
                .max_by(|x, y| x.as_m().total_cmp(&y.as_m()));
            Some(Draft {
                ends: [Some(a), b].into_iter().flatten().collect(),
                length,
            })
        })
        .collect();

    // Parallele Pisten nebeneinander, alle anderen durch die Mitte.
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (index, draft) in drafts.iter().enumerate() {
        let Some(axis) = draft.ends.first().map(|end| end.heading) else {
            continue;
        };
        let group = groups.iter_mut().find(|group| {
            group
                .first()
                .and_then(|other| drafts.get(*other))
                .and_then(|other| other.ends.first())
                .is_some_and(|other| axis_angle(other.heading, axis) <= PARALLEL_WITHIN_DEG)
        });
        match group {
            Some(group) => group.push(index),
            None => groups.push(vec![index]),
        }
    }
    let spacing = assumed * PARALLEL_SPACING;
    let mut centres = vec![SketchPoint::CENTRE; drafts.len()];
    let mut unordered = false;
    for group in &mut groups {
        let Some(reference) = group
            .first()
            .and_then(|first| drafts.get(*first))
            .and_then(|draft| draft.ends.first())
            .map(|end| end.heading)
        else {
            continue;
        };
        let sides = |index: &usize| {
            drafts
                .get(*index)
                .map_or(0, |draft| side(&draft.ends, reference))
        };
        // Stabil: Wo der Zusatz nichts sagt, bleibt die Reihenfolge der
        // Daten.
        group.sort_by_key(sides);
        let keys: Vec<i8> = group.iter().map(sides).collect();
        if keys
            .iter()
            .enumerate()
            .any(|(place, key)| keys.iter().skip(place + 1).any(|other| other == key))
        {
            unordered = true;
        }
        let right = TrueCourse::from_degrees(reference.as_degrees() + 90.0).unwrap_or(reference);
        let middle = (group.len() as f64 - 1.0) / 2.0;
        for (place, index) in group.iter().enumerate() {
            if let Some(centre) = centres.get_mut(*index) {
                *centre = SketchPoint::CENTRE.moved(right, (place as f64 - middle) * spacing);
            }
        }
    }

    let mut strips: Vec<Strip> = drafts
        .iter()
        .zip(&centres)
        .filter_map(|(draft, centre)| {
            let first = draft.ends.first()?;
            let half = draft.length.map_or(assumed, Distance::as_m) / 2.0;
            let from = centre.moved(first.heading, -half);
            let to = centre.moved(first.heading, half);
            let ends = draft
                .ends
                .iter()
                .enumerate()
                .map(|(place, end)| StripEnd {
                    designator: end.runway.designator.clone(),
                    heading: end.heading,
                    threshold: if place == 0 { from } else { to },
                    wind: end.wind,
                    gust: end.gust,
                    into_wind: false,
                    doubtful: end.doubtful,
                })
                .collect();
            Some(Strip {
                ends,
                from,
                to,
                length: draft.length,
                width: first.runway.width,
                surface: first.runway.surface,
                // Der ungünstigere Zustand der beiden Enden zählt.
                status: draft
                    .ends
                    .iter()
                    .map(|end| end.runway.status)
                    .max_by_key(|status| match status {
                        RunwayStatus::Active => 0,
                        RunwayStatus::Unknown => 1,
                        RunwayStatus::TemporarilyClosed => 2,
                        RunwayStatus::Closed => 3,
                    })
                    .unwrap_or(RunwayStatus::Unknown),
            })
        })
        .collect();

    for strip in &strips {
        if let [first, second] = strip.ends.as_slice()
            && !opposite(first.heading, second.heading)
        {
            hints.push(format!(
                "Piste {}: Die Richtungen der beiden Enden passen in den Daten nicht zusammen \
                 ({:03.0}° und {:03.0}°); gezeichnet ist die erste",
                strip.name(),
                first.heading.as_degrees(),
                second.heading.as_degrees()
            ));
        }
        if strip.length.is_none() {
            hints.push(format!(
                "Piste {}: Länge nicht in den Daten, angenommen gezeichnet",
                strip.name()
            ));
        }
        if strip.closed() {
            hints.push(format!(
                "Piste {}: {}",
                strip.name(),
                labels::runway_status(strip.status)
            ));
        }
    }
    if strips.len() > 1 {
        hints.push(wording::SKETCH_LAYOUT.to_owned());
    }
    if unordered {
        hints.push(wording::SKETCH_PARALLEL_ORDER.to_owned());
    }

    let doubtful: Vec<String> = strips
        .iter()
        .flat_map(|strip| &strip.ends)
        .filter(|end| end.doubtful)
        .map(|end| {
            format!(
                "{} ({:03.0}° rechtweisend)",
                end.designator,
                end.heading.as_degrees()
            )
        })
        .collect();
    let doubt = match doubtful.as_slice() {
        [] => None,
        [one] => Some(format!(
            "Bezeichnung und Richtung der Piste {one} passen in den Daten nicht zusammen"
        )),
        many => Some(format!(
            "Bezeichnung und Richtung der Pisten {} passen in den Daten nicht zusammen",
            listed(many)
        )),
    };

    // Die Piste gegen den Wind.
    let (into_wind, into_wind_missing) = match &wind {
        Err(_) => (None, None),
        Ok(_) if strips.is_empty() => (None, None),
        Ok(_) if doubt.is_some() => (
            None,
            Some("Keine Piste gegen den Wind genannt: Die Richtung ist fraglich".to_owned()),
        ),
        Ok(shown) => favoured(&mut strips, shown, weather.runway_wind_note.as_deref()),
    };

    let reach_m = strips
        .iter()
        .flat_map(|strip| [strip.from, strip.to])
        .map(SketchPoint::reach_m)
        .fold(0.0, f64::max);
    let missing = strips.is_empty().then(|| {
        if airport.runways.is_empty() {
            "Keine Skizze: Die Daten nennen für diesen Platz keine Piste".to_owned()
        } else {
            "Keine Skizze: Die Daten nennen keine Richtung der Pisten".to_owned()
        }
    });
    let (wind, wind_missing) = match wind {
        Ok(wind) => (Some(wind), None),
        Err(reason) => (None, Some(reason)),
    };
    AirfieldSketch {
        airport: Arc::clone(airport),
        strips,
        reach_m,
        caveat: missing.is_none().then_some(wording::SKETCH_CAVEAT),
        missing,
        wind,
        wind_missing,
        into_wind,
        into_wind_missing,
        doubt,
        hints,
        runway_source: format!(
            "Pisten: {}, Stand {}",
            airport.origin.source,
            german_date(airport.origin.as_of)
        ),
        authority: wording::SKETCH_AUTHORITY,
    }
}

/// Wählt die Enden, die gegen den Wind liegen, und kennzeichnet sie in
/// `strips`. Es zählt der Gegenwind beim mittleren Wind; geschlossene
/// Pisten zählen nicht. Parallele Pisten liegen gemeinsam gegen den Wind.
fn favoured(
    strips: &mut [Strip],
    wind: &SketchWind,
    note: Option<&str>,
) -> (Option<IntoWind>, Option<String>) {
    let none = |reason: &str| (None, Some(reason.to_owned()));
    if wind.speed.is_some_and(|speed| speed.as_kt() < 0.5) && wind.gust.is_none() {
        return none("Windstille: Keine Piste liegt gegen den Wind");
    }
    let candidates: Vec<(TrueCourse, RunwayWind, Option<RunwayWind>)> = strips
        .iter()
        .filter(|strip| !strip.closed())
        .flat_map(|strip| &strip.ends)
        .filter_map(|end| Some((end.heading, end.wind?, end.gust)))
        .collect();
    let best = candidates.iter().copied().max_by(|a, b| {
        a.1.headwind
            .as_mps()
            .total_cmp(&b.1.headwind.as_mps())
            // Bei gleichem Gegenwind die Piste mit weniger Seitenwind.
            .then(
                b.1.crosswind_magnitude()
                    .as_mps()
                    .total_cmp(&a.1.crosswind_magnitude().as_mps()),
            )
    });
    let Some((heading, components, gust)) = best else {
        // Es gibt einen Wind, aber keine Anteile: M8 nennt den Grund.
        return none(note.unwrap_or("Keine Piste gegen den Wind: keine benutzbare Piste"));
    };
    if components.headwind.as_kt() < LEAST_HEADWIND_KT {
        return none("Der Wind steht quer: Keine Piste liegt gegen den Wind");
    }
    let mut designators = Vec::new();
    for strip in strips.iter_mut().filter(|strip| !strip.closed()) {
        for end in &mut strip.ends {
            if end.wind.is_some() && heading.turn_to(end.heading).abs() <= 1.0 {
                end.into_wind = true;
                designators.push(end.designator.clone());
            }
        }
    }
    designators.dedup();
    (
        Some(IntoWind {
            designators,
            wind: components,
            gust,
        }),
        None,
    )
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_navdata::{
        Airport, AirportKind, CalendarDate, Origin, Runway, RunwayStatus, Source, Surface,
    };
    use ofd_units::{Distance, MagneticVariation, TrueCourse};
    use ofd_wx::{Metar, parse_metars, runway_wind};

    use super::{AirfieldSketch, reciprocal_designator, sketch};
    use crate::weather::{
        AirportWeather, FetchStatus, MetarView, ReportOrigin, RunwayWindLine, WEATHER_SOURCE,
        WeatherKind, WeatherStatus,
    };

    fn runway(designator: &str, heading: f64, length: f64, surface: Surface) -> Runway {
        Runway {
            designator: designator.to_owned(),
            true_heading: Some(TrueCourse::from_degrees(heading).unwrap()),
            length: Some(Distance::from_m(length).unwrap()),
            width: Some(Distance::from_m(30.0).unwrap()),
            surface,
            status: RunwayStatus::Active,
        }
    }

    /// Ein erfundener Platz bei Berlin.
    fn airport(runways: Vec<Runway>) -> Arc<Airport> {
        Arc::new(Airport {
            name: "ERFUNDEN".to_owned(),
            icao: Some("EDZZ".to_owned()),
            kind: AirportKind::AirfieldCivil,
            position: LatLon::new(52.2, 13.2).unwrap(),
            elevation: None,
            runways,
            frequencies: Vec::new(),
            ppr: false,
            private_use: false,
            origin: Origin {
                source: Source::OpenAip,
                record_id: "erfunden".to_owned(),
                as_of: CalendarDate::new(2026, 11, 28).unwrap(),
            },
        })
    }

    fn metar(text: &str) -> Metar {
        parse_metars(text).reports.into_iter().next().unwrap()
    }

    fn status(reports: usize) -> WeatherStatus {
        let fetch = |kind| FetchStatus {
            kind,
            fetched: None,
            age: None,
            reports,
            failures: 0,
            problem: None,
        };
        WeatherStatus {
            source: WEATHER_SOURCE,
            metar: fetch(WeatherKind::Metar),
            taf: fetch(WeatherKind::Taf),
        }
    }

    /// Das Wetter zum Platz, wie M8 es nennt: die Meldung und der Wind je
    /// Piste, hier mit derselben Funktion gerechnet.
    fn weather(
        airport: &Arc<Airport>,
        report: Option<(&str, Option<f64>, Duration)>,
    ) -> AirportWeather {
        let view = report.map(|(text, distance, age)| MetarView {
            origin: ReportOrigin {
                station: if distance.is_some() { "EDDB" } else { "EDZZ" }.to_owned(),
                name: distance.map(|_| "BERLIN-BRANDENBURG".to_owned()),
                distance: distance.map(|miles| Distance::from_nm(miles).unwrap()),
            },
            metar: metar(text),
            category: None,
            observed: None,
            age: Some(age),
            stale: age > Duration::from_secs(90 * 60),
        });
        let mut lines = Vec::new();
        let mut note = None;
        if let Some(view) = view.as_ref().filter(|view| !view.stale) {
            match view.metar.conditions.wind {
                Some(wind) => match (wind.direction, wind.speed) {
                    (Some(ofd_wx::WindDirection::From(from)), Some(speed)) => {
                        for runway in &airport.runways {
                            let heading = runway.true_heading.unwrap();
                            lines.push(RunwayWindLine {
                                designator: runway.designator.clone(),
                                heading,
                                wind: runway_wind(from, speed, heading),
                                gust: wind.gust.map(|gust| runway_wind(from, gust, heading)),
                            });
                        }
                    }
                    _ => note = Some("Wind umlaufend: keine Komponenten je Piste".to_owned()),
                },
                None => note = Some("Die Meldung nennt keinen Wind".to_owned()),
            }
        }
        AirportWeather {
            airport: Arc::clone(airport),
            metar: view,
            taf: None,
            runway_winds: lines,
            runway_wind_note: note,
            status: status(usize::from(report.is_some())),
        }
    }

    fn east(degrees: f64) -> Option<MagneticVariation> {
        Some(MagneticVariation::from_degrees_east(degrees).unwrap())
    }

    const FRESH: Duration = Duration::from_secs(15 * 60);

    fn one_runway() -> Arc<Airport> {
        airport(vec![
            runway("07", 72.0, 1510.0, Surface::Asphalt),
            runway("25", 252.0, 1510.0, Surface::Asphalt),
        ])
    }

    fn drawn(sketch: &AirfieldSketch) -> Vec<String> {
        sketch.strips.iter().map(super::Strip::name).collect()
    }

    #[test]
    fn reciprocal_designators() {
        assert_eq!(reciprocal_designator("07").unwrap(), "25");
        assert_eq!(reciprocal_designator("25L").unwrap(), "07R");
        assert_eq!(reciprocal_designator("18C").unwrap(), "36C");
        assert_eq!(reciprocal_designator("36").unwrap(), "18");
        assert!(reciprocal_designator("N").is_none());
        assert!(reciprocal_designator("40").is_none());
    }

    /// UX-041: Eine Piste steht mit Richtung und Länge im richtigen
    /// Verhältnis da, Norden oben; die Bezeichnung steht, wo die Piste in
    /// dieser Richtung beginnt.
    #[test]
    fn ux_041_one_runway_is_drawn_to_scale() {
        let field = one_runway();
        let sketch = sketch(&weather(&field, None), east(4.7));
        assert_eq!(drawn(&sketch), ["07/25"]);
        let strip = &sketch.strips[0];
        // 1510 m lang, um die Mitte.
        let length =
            (strip.to.east_m - strip.from.east_m).hypot(strip.to.north_m - strip.from.north_m);
        assert!((length - 1510.0).abs() < 0.01);
        assert!((sketch.reach_m - 755.0).abs() < 0.01);
        // Die 07 beginnt im Westsüdwesten und zeigt nach 072°.
        let west = &strip.ends[0];
        assert_eq!(west.designator, "07");
        assert!(west.threshold.east_m < -700.0 && west.threshold.north_m < -200.0);
        let east_end = &strip.ends[1];
        assert_eq!(east_end.designator, "25");
        assert!(east_end.threshold.east_m > 700.0 && east_end.threshold.north_m > 200.0);
        assert_eq!(strip.line(), "07/25 · 1510 × 30 m · Asphalt");
        assert_eq!(sketch.runway_source, "Pisten: openAIP, Stand 28.11.2026");
        assert_eq!(
            sketch.caveat,
            Some("Skizze aus Pistendaten, keine Anflugkarte")
        );
        // Eine Piste: kein Satz über die Lage der Pisten zueinander.
        assert!(sketch.hints.is_empty());
        assert!(sketch.missing.is_none() && sketch.doubt.is_none());
    }

    /// UX-041: Der Wind vom Platz steht als Pfeil und in Zahlen da, mit
    /// Station und Alter; die Piste gegen den Wind ist hervorgehoben, mit
    /// Gegen- und Seitenwind.
    #[test]
    fn ux_041_the_runway_into_the_wind_is_named() {
        let field = one_runway();
        let report = "METAR EDZZ 010650Z 28012G22KT 9999 FEW030 05/02 Q1021";
        let sketch = sketch(&weather(&field, Some((report, None, FRESH))), east(4.7));
        let wind = sketch.wind.as_ref().unwrap();
        assert_eq!(wind.text, "Wind aus 280° mit 12 kt, in Böen 22 kt");
        assert_eq!(wind.from.unwrap().as_degrees(), 280.0);
        assert_eq!(
            wind.source,
            "METAR EDZZ · 15 min alt · aviationweather.gov (NOAA/NWS)"
        );
        assert!(wind.elsewhere.is_none());
        assert!(sketch.wind_missing.is_none());

        // 280° auf Piste 252°: 28° von rechts. 12 kt · cos 28° = 10,6 kt
        // von vorn, 12 kt · sin 28° = 5,6 kt von rechts.
        let into = sketch.into_wind.as_ref().unwrap();
        assert_eq!(into.designators, ["25"]);
        assert_eq!(into.title(), "Piste 25 liegt gegen den Wind");
        assert_eq!(
            into.components(),
            "Gegenwind 11 kt, Seitenwind 6 kt von rechts"
        );
        assert_eq!(
            into.gust_components().unwrap(),
            "in Böen Gegenwind 19 kt, Seitenwind 10 kt von rechts"
        );
        let ends = &sketch.strips[0].ends;
        assert!(!ends[0].into_wind && ends[1].into_wind);
        // Auch das andere Ende nennt seine Anteile: Rückenwind.
        assert!(ends[0].wind.unwrap().headwind.as_kt() < -10.0);
        assert!(sketch.into_wind_missing.is_none());
    }

    /// UX-041: Stammt der Wind von einer anderen Station, steht das
    /// deutlich da, mit Station und Entfernung.
    #[test]
    fn ux_041_wind_from_another_station_says_so() {
        let field = one_runway();
        let report = "METAR EDDB 010650Z 25008KT 9999 FEW030 05/02 Q1021";
        let sketch = sketch(
            &weather(&field, Some((report, Some(15.3), FRESH))),
            east(4.7),
        );
        let wind = sketch.wind.as_ref().unwrap();
        assert_eq!(
            wind.elsewhere.as_deref().unwrap(),
            "Wind nicht vom Platz: EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt"
        );
        assert!(wind.source.starts_with("METAR EDDB · 15 min alt"));
        // Gerechnet wird trotzdem, wie in M8.
        assert_eq!(sketch.into_wind.as_ref().unwrap().designators, ["25"]);
    }

    /// UX-041: Ist die Meldung zu alt, gibt es keinen Wind und keine Piste
    /// gegen den Wind, nur die Skizze und den Grund. Dasselbe ohne Meldung.
    #[test]
    fn ux_041_no_runway_is_named_without_a_current_wind() {
        let field = one_runway();
        let report = "METAR EDZZ 010450Z 28012KT 9999 FEW030 05/02 Q1021";
        let old = Duration::from_secs(135 * 60);
        let stale = sketch(&weather(&field, Some((report, None, old))), east(4.7));
        assert_eq!(drawn(&stale), ["07/25"]);
        assert!(stale.wind.is_none() && stale.into_wind.is_none());
        assert_eq!(
            stale.wind_missing.as_deref().unwrap(),
            "Kein Wind: Die Meldung von EDZZ ist veraltet (2 h 15 min alt)"
        );
        assert!(stale.strips[0].ends.iter().all(|end| !end.into_wind));
        assert!(stale.strips[0].ends.iter().all(|end| end.wind.is_none()));

        // Wetter geladen, aber keine Station im Umkreis.
        let mut far = weather(&field, None);
        far.status = status(40);
        let far = sketch(&far, east(4.7));
        assert_eq!(
            far.wind_missing.as_deref().unwrap(),
            "Kein Wind: keine Station mit METAR im Umkreis von 50 NM"
        );
        assert!(far.into_wind.is_none() && far.into_wind_missing.is_none());

        // Noch nichts geladen.
        let nothing = sketch(&weather(&field, None), east(4.7));
        assert_eq!(
            nothing.wind_missing.as_deref().unwrap(),
            "Kein Wind: noch kein Wetter geladen"
        );
    }

    /// UX-041: Windstille, umlaufender Wind und Wind quer zur Piste: Der
    /// Wind steht da, aber keine Piste liegt gegen ihn, und die Skizze sagt
    /// warum.
    #[test]
    fn ux_041_calm_variable_and_cross_winds_name_no_runway() {
        let field = one_runway();
        let shown = |report: &str| sketch(&weather(&field, Some((report, None, FRESH))), east(4.7));

        let calm = shown("METAR EDZZ 010650Z 00000KT 9999 FEW030 05/02 Q1021");
        let wind = calm.wind.as_ref().unwrap();
        assert_eq!(wind.text, "Windstille");
        assert!(wind.from.is_none());
        assert!(calm.into_wind.is_none());
        assert_eq!(
            calm.into_wind_missing.as_deref().unwrap(),
            "Windstille: Keine Piste liegt gegen den Wind"
        );

        let variable = shown("METAR EDZZ 010650Z VRB03KT 9999 FEW030 05/02 Q1021");
        assert_eq!(
            variable.wind.as_ref().unwrap().text,
            "Wind umlaufend mit 3 kt"
        );
        assert!(variable.wind.as_ref().unwrap().from.is_none());
        assert_eq!(
            variable.into_wind_missing.as_deref().unwrap(),
            "Wind umlaufend: keine Komponenten je Piste"
        );

        // 342° steht genau quer zur Piste 072°/252°.
        let across = shown("METAR EDZZ 010650Z 34210KT 9999 FEW030 05/02 Q1021");
        assert!(across.wind.as_ref().unwrap().from.is_some());
        assert!(across.into_wind.is_none());
        assert_eq!(
            across.into_wind_missing.as_deref().unwrap(),
            "Der Wind steht quer: Keine Piste liegt gegen den Wind"
        );
    }

    /// UX-041: Parallele Pisten liegen nebeneinander, die linke links, und
    /// liegen gemeinsam gegen den Wind. Wo sie wirklich liegen, steht nicht
    /// in den Daten; die Skizze sagt das.
    #[test]
    fn ux_041_parallel_runways_lie_side_by_side() {
        // Wie EDDB in den Daten von openAIP: erst die rechte, dann die
        // linke Piste.
        let field = airport(vec![
            runway("06R", 64.0, 4000.0, Surface::Concrete),
            runway("24L", 244.0, 4000.0, Surface::Concrete),
            runway("06L", 64.0, 3600.0, Surface::Asphalt),
            runway("24R", 244.0, 3600.0, Surface::Asphalt),
        ]);
        let report = "METAR EDZZ 010650Z 24010KT 9999 FEW030 05/02 Q1021";
        let sketch = sketch(&weather(&field, Some((report, None, FRESH))), east(4.7));
        assert_eq!(drawn(&sketch), ["06R/24L", "06L/24R"]);
        let centre = |index: usize| {
            let strip = &sketch.strips[index];
            (
                (strip.from.east_m + strip.to.east_m) / 2.0,
                (strip.from.north_m + strip.to.north_m) / 2.0,
            )
        };
        // In Richtung 064° gesehen liegt die 06L links: im Nordwesten.
        let (right, left) = (centre(0), centre(1));
        assert!(left.1 > right.1 && left.0 < right.0, "{left:?} {right:?}");
        // Der Abstand ist ein Viertel der längsten Piste.
        let apart = (left.0 - right.0).hypot(left.1 - right.1);
        assert!((apart - 1000.0).abs() < 0.01);
        assert_eq!(sketch.hints, [crate::wording::SKETCH_LAYOUT]);

        let into = sketch.into_wind.as_ref().unwrap();
        assert_eq!(into.designators, ["24L", "24R"]);
        assert_eq!(into.title(), "Pisten 24L und 24R liegen gegen den Wind");
        assert_eq!(
            into.components(),
            "Gegenwind 10 kt, Seitenwind 1 kt von links"
        );
    }

    /// UX-041: Zwei Pisten mit derselben Bezeichnung (Gras neben Asphalt,
    /// wie EDAK in den Daten) finden ihre eigenen Enden; welche wo liegt,
    /// sagen die Daten nicht.
    #[test]
    fn ux_041_runways_with_the_same_name_keep_their_ends() {
        let field = airport(vec![
            runway("11", 112.0, 950.0, Surface::Grass),
            runway("29", 292.0, 950.0, Surface::Grass),
            runway("11", 112.0, 1415.0, Surface::Asphalt),
            runway("29", 292.0, 1415.0, Surface::Asphalt),
        ]);
        let sketch = sketch(&weather(&field, None), east(4.7));
        assert_eq!(drawn(&sketch), ["11/29", "11/29"]);
        assert_eq!(sketch.strips[0].surface, Surface::Grass);
        assert_eq!(sketch.strips[0].length.unwrap().as_m(), 950.0);
        assert_eq!(sketch.strips[1].surface, Surface::Asphalt);
        assert_eq!(sketch.strips[1].length.unwrap().as_m(), 1415.0);
        assert_eq!(
            sketch.hints,
            [
                crate::wording::SKETCH_LAYOUT,
                crate::wording::SKETCH_PARALLEL_ORDER
            ]
        );
    }

    /// UX-041: Kreuzende Pisten gehen beide durch die Mitte; eine einzelne
    /// Richtung ohne Gegenrichtung ist eine Piste mit einem Ende.
    #[test]
    fn ux_041_crossing_and_single_ended_runways() {
        let field = airport(vec![
            runway("15", 149.0, 3666.0, Surface::Asphalt),
            runway("33", 329.0, 3666.0, Surface::Asphalt),
            runway("05", 46.0, 3250.0, Surface::Asphalt),
            runway("23", 226.0, 3250.0, Surface::Asphalt),
            runway("18", 180.0, 4000.0, Surface::Concrete),
        ]);
        let sketch = sketch(&weather(&field, None), east(4.0));
        assert_eq!(drawn(&sketch), ["15/33", "05/23", "18"]);
        for strip in &sketch.strips {
            let centre = (
                (strip.from.east_m + strip.to.east_m) / 2.0,
                (strip.from.north_m + strip.to.north_m) / 2.0,
            );
            assert!(centre.0.abs() < 0.01 && centre.1.abs() < 0.01);
        }
        // Die 18 beginnt im Norden.
        let single = &sketch.strips[2];
        assert_eq!(single.ends.len(), 1);
        assert!(single.ends[0].threshold.north_m > 1999.0);
        assert!((sketch.reach_m - 2000.0).abs() < 0.01);
    }

    /// UX-041: Liegen Bezeichnung und Richtung einer Piste mehr als 15 Grad
    /// auseinander, sagt die Skizze das und nennt keine Piste gegen den
    /// Wind. Der Widerspruch wird nicht aufgelöst: Gezeichnet ist die
    /// Richtung aus den Daten.
    #[test]
    fn ux_041_a_doubtful_direction_names_no_runway() {
        // Wie Gammelsdorf in den Daten von openAIP: Die Richtungen sind
        // vertauscht.
        let field = airport(vec![
            runway("18", 4.0, 600.0, Surface::Grass),
            runway("36", 184.0, 600.0, Surface::Grass),
        ]);
        let report = "METAR EDZZ 010650Z 18010KT 9999 FEW030 05/02 Q1021";
        let sketch = sketch(&weather(&field, Some((report, None, FRESH))), east(4.0));
        assert_eq!(drawn(&sketch), ["18/36"]);
        assert_eq!(
            sketch.doubt.as_deref().unwrap(),
            "Bezeichnung und Richtung der Pisten 18 (004° rechtweisend) und 36 (184° \
             rechtweisend) passen in den Daten nicht zusammen"
        );
        assert!(sketch.wind.is_some());
        assert!(sketch.into_wind.is_none());
        assert_eq!(
            sketch.into_wind_missing.as_deref().unwrap(),
            "Keine Piste gegen den Wind genannt: Die Richtung ist fraglich"
        );
        assert!(sketch.strips[0].ends.iter().all(|end| end.doubtful));
        assert!(sketch.strips[0].ends.iter().all(|end| !end.into_wind));
        // Gezeichnet ist, was die Daten sagen: Die „18“ zeigt nach Norden.
        assert_eq!(sketch.strips[0].ends[0].heading.as_degrees(), 4.0);

        // Wie Offenburg in den Daten von openAIP: Die Richtungen der beiden
        // Enden sind einander nicht entgegengesetzt. Es bleibt eine Piste,
        // gezeichnet in der ersten Richtung, und die Skizze sagt das.
        let field = airport(vec![
            runway("02", 16.0, 910.0, Surface::Asphalt),
            runway("20", 185.0, 910.0, Surface::Asphalt),
        ]);
        let askew = super::sketch(&weather(&field, None), east(3.0));
        assert_eq!(drawn(&askew), ["02/20"]);
        assert_eq!(
            askew.hints,
            [
                "Piste 02/20: Die Richtungen der beiden Enden passen in den Daten nicht \
              zusammen (016° und 185°); gezeichnet ist die erste"
            ]
        );
        assert_eq!(
            askew.doubt.as_deref().unwrap(),
            "Bezeichnung und Richtung der Piste 20 (185° rechtweisend) passen in den Daten \
             nicht zusammen"
        );

        // Die Missweisung zählt: 19° auseinander sind es bei 2° Ost
        // (185° rechtweisend ist 183° missweisend, die Bezeichnung sagt
        // 200°), und ohne Missweisung zählt die Richtung, wie sie ist.
        let slight = airport(vec![runway("20", 185.0, 900.0, Surface::Asphalt)]);
        assert!(
            super::sketch(&weather(&slight, None), east(2.0))
                .doubt
                .is_some()
        );
        let within = airport(vec![runway("20", 187.0, 900.0, Surface::Asphalt)]);
        assert!(
            super::sketch(&weather(&within, None), east(2.0))
                .doubt
                .is_none()
        );
        assert!(super::sketch(&weather(&within, None), None).doubt.is_none());
        // 064° rechtweisend bei 4,7° Ost passt zur Bezeichnung 06.
        let berlin = airport(vec![runway("06R", 64.0, 4000.0, Surface::Concrete)]);
        assert!(
            super::sketch(&weather(&berlin, None), east(4.7))
                .doubt
                .is_none()
        );
    }

    /// UX-041: Ohne Pistendaten gibt es keine Skizze, sondern einen Satz,
    /// was fehlt, und nicht den Satz „keine Anflugkarte“. Eine geschlossene Piste liegt nie gegen den Wind.
    #[test]
    fn ux_041_missing_and_closed_runways() {
        let empty = airport(Vec::new());
        let nothing = sketch(&weather(&empty, None), east(4.0));
        assert!(nothing.strips.is_empty());
        assert_eq!(
            nothing.missing.as_deref().unwrap(),
            "Keine Skizze: Die Daten nennen für diesen Platz keine Piste"
        );
        // Wo keine Skizze steht, steht auch nicht, was sie nicht ist; die
        // Quelle und der Verweis auf das Luftfahrthandbuch bleiben.
        assert_eq!(nothing.caveat, None);
        assert!(nothing.runway_source.starts_with("Pisten: "));
        assert!(nothing.authority.contains("Luftfahrthandbuch"));

        let mut blind = runway("09", 90.0, 800.0, Surface::Grass);
        blind.true_heading = None;
        let undirected = sketch(&weather(&airport(vec![blind]), None), east(4.0));
        assert_eq!(
            undirected.missing.as_deref().unwrap(),
            "Keine Skizze: Die Daten nennen keine Richtung der Pisten"
        );
        assert_eq!(
            undirected.hints,
            ["Piste 09: Richtung nicht in den Daten, nicht gezeichnet"]
        );

        // Die Piste gegen den Wind ist geschlossen: Es bleibt die andere.
        let mut closed_a = runway("09", 90.0, 800.0, Surface::Grass);
        let mut closed_b = runway("27", 270.0, 800.0, Surface::Grass);
        closed_a.status = RunwayStatus::Closed;
        closed_b.status = RunwayStatus::Closed;
        let field = airport(vec![
            closed_a,
            closed_b,
            runway("12", 120.0, 700.0, Surface::Grass),
            runway("30", 300.0, 700.0, Surface::Grass),
        ]);
        let report = "METAR EDZZ 010650Z 27010KT 9999 FEW030 05/02 Q1021";
        let sketch = sketch(&weather(&field, Some((report, None, FRESH))), east(4.0));
        assert!(sketch.strips[0].closed());
        assert_eq!(sketch.into_wind.as_ref().unwrap().designators, ["30"]);
        assert!(
            sketch
                .hints
                .contains(&"Piste 09/27: geschlossen".to_owned())
        );
        assert_eq!(
            sketch.strips[0].line(),
            "09/27 · 800 × 30 m · Gras · geschlossen"
        );

        // Ohne Länge wird die Piste so lang gezeichnet wie die längste.
        let mut unknown = runway("04", 40.0, 0.0, Surface::Grass);
        unknown.length = None;
        let field = airport(vec![unknown, runway("13", 130.0, 900.0, Surface::Grass)]);
        let sketch = super::sketch(&weather(&field, None), east(4.0));
        assert!((sketch.reach_m - 450.0).abs() < 0.01);
        assert!(
            sketch
                .hints
                .contains(&"Piste 04: Länge nicht in den Daten, angenommen gezeichnet".to_owned())
        );
    }
}
