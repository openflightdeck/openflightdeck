//! Import aus dem OFMX-Export von open flightmaps (NAV-002).
//!
//! OFMX ist das XML-Austauschformat von open flightmaps, ein abgespeckter
//! Ableger von AIXM 4.5. Gelesen werden die Meldepunkte: `Dpn`-Elemente
//! („designated point“) mit einer der VFR-Arten.
//!
//! | `codeType` | wird |
//! | --- | --- |
//! | `VFR-MRP` | Pflichtmeldepunkt |
//! | `VFR-RP`, `VFR-ENR`, `VFR-GLDR`, `VFR-HELI` | Meldepunkt ohne Pflicht |
//! | `ICAO`, `ADHP`, `COORD`, `TOWN`, `MOUNTAIN-TOP`, `MOUNTAIN-PASS` | kein Meldepunkt, wird übergangen |
//! | `OTHER` und alles Unbekannte | nicht übernommen, Hinweis im Bericht |
//!
//! Platzrunden enthält der Export für Deutschland nicht (geprüft am Stand
//! vom 22.11.2026, AIRAC 2612); es gibt dafür deshalb keinen Import.
//!
//! Wie beim Import von openAIP gilt: Ein Datensatz, der sich nicht sicher
//! abbilden lässt, kommt nicht ins Modell, sondern als [`Issue`] in den
//! Bericht.

use ofd_geo::LatLon;
use roxmltree::{Document, Node};

use crate::{
    CalendarDate, Import, Issue, IssueKind, NavdataError, Origin, ReportingPoint, Severity, Source,
};

const WHAT: &str = "OFMX-Meldepunkte";
/// Wurzelelement eines OFMX-Exports.
const ROOT: &str = "OFMX-Snapshot";
/// Kennung für WGS84 in `codeDatum`.
const WGS84: &str = "WGE";

/// Liest die Meldepunkte aus einem OFMX-Export. `as_of` ist der Tag, an dem
/// die Datei geholt wurde.
pub fn reporting_points(
    xml: &str,
    as_of: CalendarDate,
) -> Result<Import<ReportingPoint>, NavdataError> {
    let format = |detail: String| NavdataError::Format { what: WHAT, detail };
    // Manche Exportdateien beginnen mit einer Byte-Order-Mark.
    let xml = xml.strip_prefix('\u{feff}').unwrap_or(xml);
    let document = Document::parse(xml).map_err(|err| format(err.to_string()))?;
    let root = document.root_element();
    if !root.has_tag_name(ROOT) {
        return Err(format(format!(
            "Wurzelelement ist „{}“, erwartet wird „{ROOT}“",
            root.tag_name().name()
        )));
    }

    let mut records = Vec::new();
    let mut issues = Vec::new();
    for node in root.children().filter(|node| node.has_tag_name("Dpn")) {
        match convert(node, as_of) {
            Converted::Record(record) => records.push(record),
            Converted::NotAReportingPoint => {}
            Converted::Issue(issue) => issues.push(issue),
        }
    }
    Ok(Import { records, issues })
}

enum Converted {
    Record(ReportingPoint),
    /// Ein benannter Punkt anderer Art, etwa ein IFR-Wegpunkt.
    NotAReportingPoint,
    Issue(Issue),
}

fn convert(node: Node<'_, '_>, as_of: CalendarDate) -> Converted {
    let uid = child(node, "DpnUid");
    let ident = uid.and_then(|uid| text(uid, "codeId")).unwrap_or_default();
    let latitude = uid.and_then(|uid| text(uid, "geoLat")).unwrap_or_default();
    let longitude = uid.and_then(|uid| text(uid, "geoLong")).unwrap_or_default();
    let full_name = text(node, "txtName").unwrap_or_default();
    let name = if full_name.is_empty() {
        ident
    } else {
        full_name
    };
    // Die Kennung der Quelle ist `mid`. Fehlt sie, bestimmen Kürzel und Lage
    // den Punkt; so legt es OFMX fest.
    let record_id = match uid.and_then(|uid| uid.attribute("mid")) {
        Some(mid) if !mid.trim().is_empty() => mid.trim().to_owned(),
        _ => format!("{ident}@{latitude},{longitude}"),
    };
    let issue = |severity: Severity, kind: IssueKind, detail: String| {
        Converted::Issue(Issue {
            severity,
            kind,
            source: Source::OpenFlightmaps,
            record_id: record_id.clone(),
            name: name.to_owned(),
            detail,
        })
    };
    let reject = |kind: IssueKind, detail: String| issue(Severity::Blocking, kind, detail);

    let code_type = text(node, "codeType").unwrap_or_default();
    let compulsory = match code_type {
        "VFR-MRP" => true,
        "VFR-RP" | "VFR-ENR" | "VFR-GLDR" | "VFR-HELI" => false,
        "ICAO" | "ADHP" | "COORD" | "TOWN" | "MOUNTAIN-TOP" | "MOUNTAIN-PASS" => {
            return Converted::NotAReportingPoint;
        }
        other => {
            return issue(
                Severity::Warning,
                IssueKind::UnknownCode,
                format!("Art „{other}“ ist nicht bekannt; der Punkt wurde nicht übernommen"),
            );
        }
    };
    if uid.is_none() {
        return reject(IssueKind::Malformed, "`DpnUid` fehlt".to_owned());
    }
    if name.is_empty() {
        return reject(IssueKind::Malformed, "Name und Kürzel fehlen".to_owned());
    }
    match text(node, "codeDatum") {
        Some(WGS84) => {}
        other => {
            return reject(
                IssueKind::InvalidGeometry,
                format!(
                    "Bezugssystem „{}“ statt {WGS84} (WGS84)",
                    other.unwrap_or_default()
                ),
            );
        }
    }
    let position = match (
        coordinate(latitude, 'N', 'S'),
        coordinate(longitude, 'E', 'W'),
    ) {
        (Some(lat), Some(lon)) => LatLon::new(lat, lon),
        _ => {
            return reject(
                IssueKind::InvalidGeometry,
                format!("Lage „{latitude}“ / „{longitude}“ ist nicht lesbar"),
            );
        }
    };
    // Der zugehörige Flugplatz, wenn der Export einen nennt.
    let airports = child(node, "AhpUidAssoc")
        .and_then(|airport| airport.attribute("mid"))
        .map(str::trim)
        .filter(|mid| !mid.is_empty())
        .map(|mid| vec![mid.to_owned()])
        .unwrap_or_default();
    match position {
        Ok(position) => Converted::Record(ReportingPoint {
            name: name.to_owned(),
            compulsory,
            position,
            airports,
            origin: Origin {
                source: Source::OpenFlightmaps,
                record_id,
                as_of,
            },
        }),
        Err(err) => reject(IssueKind::InvalidGeometry, err.to_string()),
    }
}

fn child<'a, 'input>(node: Node<'a, 'input>, name: &str) -> Option<Node<'a, 'input>> {
    node.children().find(|child| child.has_tag_name(name))
}

/// Text eines Kindelements ohne Leerraum am Rand.
fn text<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    child(node, name)
        .and_then(|child| child.text())
        .map(str::trim)
}

/// Liest eine Koordinate in Dezimalgrad mit Himmelsrichtung am Ende, wie
/// OFMX sie schreibt: `50.99777778N`, `006.11972222E`. Die Schreibweise in
/// Grad, Minuten und Sekunden aus AIXM kommt in OFMX nicht vor und wird
/// nicht geraten.
fn coordinate(text: &str, positive: char, negative: char) -> Option<f64> {
    let mut chars = text.chars();
    let direction = chars.next_back()?;
    let digits = chars.as_str();
    let plain = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'.')
        && digits.bytes().filter(|b| *b == b'.').count() <= 1;
    if !plain {
        return None;
    }
    let degrees: f64 = digits.parse().ok()?;
    if direction == positive {
        Some(degrees)
    } else if direction == negative {
        Some(-degrees)
    } else {
        None
    }
}
