//! Benannte Punkte der Navigationsdaten: Flugplätze, Funkfeuer und
//! Meldepunkte. Hier liegen die Suche (PLN-001), das Einrasten eines Ortes
//! auf der Karte auf einen benannten Punkt (PLN-002) und die nächsten
//! Flugplätze (FLT-002).
//!
//! Der Bestand ist klein (für Deutschland rund 1800 Punkte) und wird einmal
//! aus der Datenbank gelesen. Jeder Punkt behält seine Herkunft.

use std::sync::Arc;
use std::time::Duration;

use ofd_geo::{LatLon, inverse};
use ofd_navdata::{
    Airport, AirportKind, NavStore, Navaid, NavdataError, Origin, ReportingPoint, Source,
};
use ofd_units::{Distance, MagneticCourse, TrueCourse};

/// Art eines benannten Punktes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PointKind {
    /// Flugplatz.
    Airport,
    /// Funknavigationsanlage.
    Navaid,
    /// Meldepunkt.
    ReportingPoint,
}

impl PointKind {
    /// Festes Kurzzeichen für die gesicherte Route und die Brücke zur App.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Airport => "airport",
            Self::Navaid => "navaid",
            Self::ReportingPoint => "reporting-point",
        }
    }

    /// Art zu einem Kurzzeichen.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "airport" => Some(Self::Airport),
            "navaid" => Some(Self::Navaid),
            "reporting-point" => Some(Self::ReportingPoint),
            _ => None,
        }
    }
}

/// Eindeutige Bezeichnung eines benannten Punktes: Art, Quelle und Kennung
/// in der Quelle.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PointKey {
    /// Art des Punktes.
    pub kind: PointKind,
    /// Quelle des Datensatzes.
    pub source: Source,
    /// Kennung des Datensatzes in der Quelle.
    pub record_id: String,
}

/// Ein benannter Punkt mit allem, was die Daten über ihn sagen.
#[derive(Debug, Clone, PartialEq)]
pub enum NamedPoint {
    /// Ein Flugplatz.
    Airport(Arc<Airport>),
    /// Eine Funknavigationsanlage.
    Navaid(Arc<Navaid>),
    /// Ein Meldepunkt mit den Flugplätzen, zu denen die Quelle ihn zählt.
    ReportingPoint {
        /// Der Meldepunkt.
        point: Arc<ReportingPoint>,
        /// Seine Flugplätze, soweit sie im Bestand stehen.
        airports: Vec<Arc<Airport>>,
    },
}

impl NamedPoint {
    /// Art des Punktes.
    #[must_use]
    pub fn kind(&self) -> PointKind {
        match self {
            Self::Airport(_) => PointKind::Airport,
            Self::Navaid(_) => PointKind::Navaid,
            Self::ReportingPoint { .. } => PointKind::ReportingPoint,
        }
    }

    /// Herkunft des Datensatzes.
    #[must_use]
    pub fn origin(&self) -> &Origin {
        match self {
            Self::Airport(airport) => &airport.origin,
            Self::Navaid(navaid) => &navaid.origin,
            Self::ReportingPoint { point, .. } => &point.origin,
        }
    }

    /// Eindeutige Bezeichnung des Punktes.
    #[must_use]
    pub fn key(&self) -> PointKey {
        let origin = self.origin();
        PointKey {
            kind: self.kind(),
            source: origin.source,
            record_id: origin.record_id.clone(),
        }
    }

    /// Lage.
    #[must_use]
    pub fn position(&self) -> LatLon {
        match self {
            Self::Airport(airport) => airport.position,
            Self::Navaid(navaid) => navaid.position,
            Self::ReportingPoint { point, .. } => point.position,
        }
    }

    /// Kennung: ICAO-Ortskennung eines Flugplatzes oder Kennung eines
    /// Funkfeuers. Meldepunkte und Plätze ohne Ortskennung haben keine.
    #[must_use]
    pub fn ident(&self) -> Option<&str> {
        match self {
            Self::Airport(airport) => airport.icao.as_deref(),
            Self::Navaid(navaid) => Some(navaid.identifier.as_str()),
            Self::ReportingPoint { .. } => None,
        }
    }

    /// Name wie in der Quelle.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Airport(airport) => &airport.name,
            Self::Navaid(navaid) => &navaid.name,
            Self::ReportingPoint { point, .. } => &point.name,
        }
    }

    /// Kurze Bezeichnung für Route und Navlog: die Kennung, wo es eine gibt,
    /// sonst der Name; ein Meldepunkt mit der Ortskennung seines Flugplatzes
    /// davor, weil es „NOVEMBER“ an vielen Plätzen gibt.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Airport(airport) => airport.icao.clone().unwrap_or_else(|| airport.name.clone()),
            Self::Navaid(navaid) => navaid.identifier.clone(),
            Self::ReportingPoint { point, airports } => {
                match airports.first().and_then(|airport| airport.icao.as_deref()) {
                    Some(icao) => format!("{icao} {}", point.name),
                    None => point.name.clone(),
                }
            }
        }
    }

    /// Was der Punkt ist, in Worten für Listen: Art und Zugehörigkeit.
    #[must_use]
    pub fn description(&self) -> String {
        match self {
            Self::Airport(airport) => {
                let kind = crate::labels::airport_kind(airport.kind);
                if airport.icao.is_some() {
                    format!("{} · {kind}", airport.name)
                } else {
                    kind.to_owned()
                }
            }
            Self::Navaid(navaid) => {
                let mut text = format!(
                    "{} · {}",
                    navaid.name,
                    crate::labels::navaid_kind(navaid.kind)
                );
                if let Some(frequency) = navaid.frequency {
                    text.push_str(&format!(" · {frequency}"));
                }
                text
            }
            Self::ReportingPoint { point, airports } => {
                let kind = if point.compulsory {
                    "Pflichtmeldepunkt"
                } else {
                    "Meldepunkt"
                };
                let places: Vec<String> = airports
                    .iter()
                    .map(|airport| match &airport.icao {
                        Some(icao) => format!("{icao} {}", airport.name),
                        None => airport.name.clone(),
                    })
                    .collect();
                if places.is_empty() {
                    kind.to_owned()
                } else {
                    format!("{kind} · {}", places.join(", "))
                }
            }
        }
    }
}

/// Ein Treffer der Suche.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    /// Der gefundene Punkt.
    pub point: NamedPoint,
    /// Entfernung vom Bezugsort der Suche, wenn einer angegeben war.
    pub distance: Option<Distance>,
}

/// Ein Flugplatz in der Liste der nächsten Plätze.
#[derive(Debug, Clone, PartialEq)]
pub struct NearbyAirport {
    /// Der Flugplatz.
    pub airport: Arc<Airport>,
    /// Entfernung vom Bezugsort.
    pub distance: Distance,
    /// Rechtweisende Peilung vom Bezugsort zum Platz.
    pub bearing: TrueCourse,
    /// Missweisende Peilung, wenn sich die Missweisung am Bezugsort
    /// bestimmen lässt.
    pub magnetic_bearing: Option<MagneticCourse>,
    /// Flugzeit dorthin bei der aktuellen Geschwindigkeit über Grund, wenn
    /// der Bezugsort die eigene Position in Bewegung ist.
    pub time: Option<Duration>,
}

/// Wie gut ein Suchwort auf einen Punkt passt; kleiner ist besser.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Match {
    /// Das Wort ist genau die Kennung.
    Ident,
    /// Die Kennung beginnt mit dem Wort.
    IdentPrefix,
    /// Das Wort ist die Ortskennung des Flugplatzes eines Meldepunkts.
    AirportIdent,
    /// Ein Wort des Namens beginnt mit dem Suchwort.
    WordPrefix,
    /// Das Suchwort steht irgendwo im Namen.
    Inside,
    /// Das Suchwort passt auf den Namen des Flugplatzes eines Meldepunkts.
    AirportName,
}

/// Ein Punkt mit seinen vorbereiteten Suchtexten.
#[derive(Debug)]
struct Entry {
    point: NamedPoint,
    /// Kennung in beiden Schreibweisen der Umlaute.
    ident: Option<[String; 2]>,
    /// Name in beiden Schreibweisen der Umlaute.
    name: [String; 2],
    /// Ortskennungen der Flugplätze eines Meldepunkts.
    airport_idents: Vec<String>,
    /// Namen der Flugplätze eines Meldepunkts, in beiden Schreibweisen.
    airport_names: Vec<[String; 2]>,
}

/// Alle benannten Punkte eines Datenpakets, vorbereitet für Suche und
/// Abstandsfragen.
#[derive(Debug, Default)]
pub struct PointIndex {
    entries: Vec<Entry>,
}

/// Bringt einen Text in die Form, in der gesucht wird: Kleinbuchstaben,
/// Umlaute umschrieben, alles andere als Buchstaben und Ziffern wird zum
/// Leerzeichen. Es gibt zwei Schreibweisen, weil die Quelle Umlaute mal
/// ausschreibt („SCHOENHAGEN“) und mal nicht („GÜTERSLOH“) und beim Tippen
/// beides vorkommt: `[ä→ae, ä→a]`.
fn fold(text: &str) -> [String; 2] {
    let mut long = String::with_capacity(text.len() + 4);
    let mut short = String::with_capacity(text.len());
    for character in text.chars().flat_map(char::to_lowercase) {
        let (a, b): (&str, &str) = match character {
            'ä' => ("ae", "a"),
            'ö' => ("oe", "o"),
            'ü' => ("ue", "u"),
            'ß' => ("ss", "ss"),
            'é' | 'è' | 'ê' => ("e", "e"),
            'á' | 'à' | 'â' => ("a", "a"),
            _ => {
                if character.is_alphanumeric() {
                    long.push(character);
                    short.push(character);
                } else {
                    long.push(' ');
                    short.push(' ');
                }
                continue;
            }
        };
        long.push_str(a);
        short.push_str(b);
    }
    let tidy = |text: String| text.split_whitespace().collect::<Vec<_>>().join(" ");
    [tidy(long), tidy(short)]
}

/// Ob `word` in `text` am Anfang eines Wortes steht, oder sonst irgendwo.
fn find_in_name(text: &str, word: &str) -> Option<Match> {
    if text.split(' ').any(|part| part.starts_with(word)) {
        Some(Match::WordPrefix)
    } else if text.contains(word) {
        Some(Match::Inside)
    } else {
        None
    }
}

impl Entry {
    fn new(point: NamedPoint) -> Self {
        let (airport_idents, airport_names) = match &point {
            NamedPoint::ReportingPoint { airports, .. } => (
                airports
                    .iter()
                    .filter_map(|airport| airport.icao.as_deref())
                    .map(|icao| {
                        let [folded, _] = fold(icao);
                        folded
                    })
                    .collect(),
                airports.iter().map(|airport| fold(&airport.name)).collect(),
            ),
            _ => (Vec::new(), Vec::new()),
        };
        Self {
            ident: point.ident().map(fold),
            name: fold(point.name()),
            airport_idents,
            airport_names,
            point,
        }
    }

    /// Wie gut ein einzelnes Suchwort passt, in einer der beiden
    /// Schreibweisen.
    fn match_word(&self, word: &[String; 2]) -> Option<Match> {
        let mut best: Option<Match> = None;
        let mut consider = |found: Option<Match>| {
            if let Some(found) = found {
                best = Some(best.map_or(found, |current| current.min(found)));
            }
        };
        for (index, word) in word.iter().enumerate() {
            if word.is_empty() {
                continue;
            }
            if let Some(ident) = self.ident.as_ref().and_then(|ident| ident.get(index)) {
                if ident == word {
                    consider(Some(Match::Ident));
                } else if ident.starts_with(word.as_str()) {
                    consider(Some(Match::IdentPrefix));
                }
            }
            if let Some(name) = self.name.get(index) {
                consider(find_in_name(name, word));
            }
            if self.airport_idents.iter().any(|ident| ident == word) {
                consider(Some(Match::AirportIdent));
            }
            for names in &self.airport_names {
                if names
                    .get(index)
                    .is_some_and(|name| find_in_name(name, word).is_some())
                {
                    consider(Some(Match::AirportName));
                }
            }
        }
        best
    }
}

impl PointIndex {
    /// Liest alle benannten Punkte aus der Datenbank.
    pub fn build(store: &NavStore) -> Result<Self, NavdataError> {
        let airports: Vec<Arc<Airport>> = store.all_airports()?.into_iter().map(Arc::new).collect();
        let mut entries: Vec<Entry> = airports
            .iter()
            .map(|airport| Entry::new(NamedPoint::Airport(Arc::clone(airport))))
            .collect();
        entries.extend(
            store
                .all_navaids()?
                .into_iter()
                .map(|navaid| Entry::new(NamedPoint::Navaid(Arc::new(navaid)))),
        );
        for point in store.all_reporting_points()? {
            // Nennt die Quelle einen Flugplatz, der nicht im Bestand steht,
            // bleibt der Punkt ohne ihn; erfunden wird keiner.
            let linked = point
                .airports
                .iter()
                .filter_map(|record| {
                    airports.iter().find(|airport| {
                        airport.origin.source == point.origin.source
                            && airport.origin.record_id == *record
                    })
                })
                .map(Arc::clone)
                .collect();
            entries.push(Entry::new(NamedPoint::ReportingPoint {
                point: Arc::new(point),
                airports: linked,
            }));
        }
        Ok(Self { entries })
    }

    /// Alle Flugplätze des Bestands.
    pub fn airports(&self) -> impl Iterator<Item = &Arc<Airport>> {
        self.entries.iter().filter_map(|entry| match &entry.point {
            NamedPoint::Airport(airport) => Some(airport),
            _ => None,
        })
    }

    /// Zahl der Punkte.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Ob der Bestand leer ist.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Der Punkt mit dieser Bezeichnung, wenn es ihn gibt.
    #[must_use]
    pub fn get(&self, key: &PointKey) -> Option<&NamedPoint> {
        self.entries.iter().map(|entry| &entry.point).find(|point| {
            let origin = point.origin();
            point.kind() == key.kind
                && origin.source == key.source
                && origin.record_id == key.record_id
        })
    }

    /// Sucht nach `text`: Jedes Wort der Eingabe muss auf Kennung oder Namen
    /// des Punktes passen, bei einem Meldepunkt auch auf seinen Flugplatz.
    /// Groß- und Kleinschreibung und die Schreibweise der Umlaute spielen
    /// keine Rolle.
    ///
    /// Geordnet wird so: genaue Kennung zuerst, dann Anfang der Kennung,
    /// dann die Meldepunkte eines so benannten Flugplatzes, dann Namen. Bei
    /// Gleichstand kommt das Nähere zu `near` zuerst, ohne Bezugsort der
    /// Name nach dem Alphabet. Höchstens `limit` Treffer.
    #[must_use]
    pub fn search(&self, text: &str, near: Option<LatLon>, limit: usize) -> Vec<SearchHit> {
        let folded = fold(text);
        let words: Vec<[String; 2]> = {
            let [long, short] = &folded;
            long.split(' ')
                .zip(short.split(' '))
                .filter(|(long, _)| !long.is_empty())
                .map(|(long, short)| [long.to_owned(), short.to_owned()])
                .collect()
        };
        if words.is_empty() {
            return Vec::new();
        }
        let mut found: Vec<(Match, Option<Distance>, &Entry)> = self
            .entries
            .iter()
            .filter_map(|entry| {
                // Das schlechteste Wort bestimmt den Rang: „EDDB nov“ passt
                // nur so gut wie „nov“.
                let mut rank = Match::Ident;
                for word in &words {
                    rank = rank.max(entry.match_word(word)?);
                }
                let distance = near.and_then(|near| {
                    inverse(near, entry.point.position())
                        .ok()
                        .map(|line| line.distance)
                });
                Some((rank, distance, entry))
            })
            .collect();
        found.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| match (a.1, b.1) {
                    (Some(a), Some(b)) => a.as_m().total_cmp(&b.as_m()),
                    _ => std::cmp::Ordering::Equal,
                })
                .then_with(|| a.2.point.kind().cmp(&b.2.point.kind()))
                .then_with(|| a.2.name[0].cmp(&b.2.name[0]))
                .then_with(|| {
                    a.2.point
                        .origin()
                        .record_id
                        .cmp(&b.2.point.origin().record_id)
                })
        });
        found
            .into_iter()
            .take(limit)
            .map(|(_, distance, entry)| SearchHit {
                point: entry.point.clone(),
                distance,
            })
            .collect()
    }

    /// Der benannte Punkt, der `position` am nächsten liegt, wenn einer
    /// innerhalb von `radius` liegt.
    #[must_use]
    pub fn nearest_within(
        &self,
        position: LatLon,
        radius: Distance,
    ) -> Option<(&NamedPoint, Distance)> {
        self.entries
            .iter()
            .filter(|entry| roughly_within(position, entry.point.position(), radius))
            .filter_map(|entry| {
                let apart = inverse(position, entry.point.position()).ok()?.distance;
                (apart <= radius).then_some((&entry.point, apart))
            })
            .min_by(|a, b| a.1.as_m().total_cmp(&b.1.as_m()))
    }

    /// Die `count` nächsten Flugplätze zu `position`, der nächste zuerst,
    /// mit Entfernung und rechtweisender Peilung. `usable` entscheidet,
    /// welche Plätze überhaupt in Frage kommen. Missweisende Peilung und
    /// Flugzeit ergänzt der Aufrufer, der Datum und Geschwindigkeit kennt.
    #[must_use]
    pub fn nearest_airports(
        &self,
        position: LatLon,
        count: usize,
        usable: &dyn Fn(&Airport) -> bool,
    ) -> Vec<NearbyAirport> {
        let mut found: Vec<NearbyAirport> = self
            .entries
            .iter()
            .filter_map(|entry| match &entry.point {
                NamedPoint::Airport(airport) if usable(airport) => {
                    let line = inverse(position, airport.position).ok()?;
                    Some(NearbyAirport {
                        airport: Arc::clone(airport),
                        distance: line.distance,
                        bearing: line.initial_course,
                        magnetic_bearing: None,
                        time: None,
                    })
                }
                _ => None,
            })
            .collect();
        found.sort_by(|a, b| {
            a.distance
                .as_m()
                .total_cmp(&b.distance.as_m())
                .then_with(|| a.airport.origin.record_id.cmp(&b.airport.origin.record_id))
        });
        found.truncate(count);
        found
    }

    /// Flugplätze mit der ICAO-Ortskennung `code`, ohne Rücksicht auf Groß-
    /// und Kleinschreibung.
    #[must_use]
    pub fn airports_by_icao(&self, code: &str) -> Vec<Arc<Airport>> {
        let code = code.trim();
        self.entries
            .iter()
            .filter_map(|entry| match &entry.point {
                NamedPoint::Airport(airport)
                    if airport
                        .icao
                        .as_deref()
                        .is_some_and(|icao| icao.eq_ignore_ascii_case(code)) =>
                {
                    Some(Arc::clone(airport))
                }
                _ => None,
            })
            .collect()
    }
}

/// Grobe Vorauswahl ohne Geodäsie: ob `other` in einem Rechteck um `center`
/// liegt, das den Umkreis `radius` sicher enthält.
fn roughly_within(center: LatLon, other: LatLon, radius: Distance) -> bool {
    // Bewusst knapp gerechnete Meter je Grad, damit das Rechteck eher zu
    // groß ist.
    const METERS_PER_DEGREE: f64 = 110_000.0;
    let reach = radius.as_m().max(0.0);
    let lat_span = reach / METERS_PER_DEGREE;
    let narrowing = center.lat().to_radians().cos().max(0.01);
    let lon_span = reach / (METERS_PER_DEGREE * narrowing);
    let lon_apart = (other.lon() - center.lon()).abs();
    (other.lat() - center.lat()).abs() <= lat_span
        && (lon_apart <= lon_span || 360.0 - lon_apart <= lon_span)
}

/// Welche Plätze die Liste der nächsten Flugplätze nennt: alle, auf denen
/// ein Flächenflugzeug landen kann. Geschlossene Plätze,
/// Hubschrauberlandeplätze und Wasserflugplätze gehören nicht dazu.
#[must_use]
pub fn landable(airport: &Airport) -> bool {
    !matches!(
        airport.kind,
        AirportKind::Closed
            | AirportKind::HeliportCivil
            | AirportKind::HeliportMilitary
            | AirportKind::AirfieldWater
    )
}

#[cfg(test)]
mod tests {
    use super::fold;

    /// PLN-001: Umlaute in beiden Schreibweisen, Groß- und Kleinschreibung
    /// und Satzzeichen spielen für die Suche keine Rolle.
    #[test]
    fn pln_001_text_is_folded_for_search() {
        assert_eq!(fold("Schönhagen"), ["schoenhagen", "schonhagen"]);
        assert_eq!(fold("SCHOENHAGEN"), ["schoenhagen", "schoenhagen"]);
        assert_eq!(
            fold("  Bad Neuenahr-Ahrweiler "),
            ["bad neuenahr ahrweiler", "bad neuenahr ahrweiler"]
        );
        assert_eq!(fold("GÜTERSLOH"), ["guetersloh", "gutersloh"]);
        assert_eq!(fold("Weiß/Straße"), ["weiss strasse", "weiss strasse"]);
        assert_eq!(fold("NOVEMBER 1"), ["november 1", "november 1"]);
        assert_eq!(fold(" ,.- "), ["", ""]);
    }
}
