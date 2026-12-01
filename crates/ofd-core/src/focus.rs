//! Zeile und Karte hängen zusammen (PLN-009): Jede Zeile, die einen Ort
//! hat, zeigt ihn auf der Karte, wenn man sie antippt. Ein Luftraum
//! leuchtet auf, bei einem Wegpunkt, einem Leg oder einem Flugplatz führt
//! die Karte dorthin.
//!
//! Der Kern liefert dafür den Kartenausschnitt und das, was hervorzuheben
//! ist, und zeichnet es in das Overlay der Karte, bis eine andere Zeile
//! gewählt oder die Hervorhebung zurückgenommen wird. Die Oberfläche bewegt
//! nur die Kamera.

use ofd_geo::LatLon;
use ofd_navdata::Source;
use serde_json::{Value, json};

/// Rand um einen einzelnen Punkt im Kartenausschnitt, in Grad Breite: rund
/// sechs Seemeilen nach jeder Seite.
const POINT_MARGIN_DEG: f64 = 0.1;

/// Welche Zeile angetippt wurde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FocusTarget {
    /// Ein Luftraum über seine Herkunft: aus der Liste der Route, aus „Was
    /// ist hier“, aus einer Warnung oder aus der Zeile „Nächste Zone“.
    Airspace {
        /// Die Quelle.
        source: Source,
        /// Kennung des Datensatzes.
        record_id: String,
    },
    /// Der Wegpunkt der Route mit dieser Nummer, ab 0.
    Waypoint(usize),
    /// Das Leg der Route mit dieser Nummer, ab 0.
    Leg(usize),
    /// Die Zeile der Frequenzliste mit dieser Nummer, ab 0.
    Frequency(usize),
}

/// Was auf der Karte hervorgehoben wird.
#[derive(Debug, Clone, PartialEq)]
pub enum Highlight {
    /// Die Fläche eines Luftraums: seine seitliche Grenze als geschlossener
    /// Zug von Ecken.
    Area(Vec<LatLon>),
    /// Ein Punkt: ein Wegpunkt oder ein Flugplatz.
    Point(LatLon),
    /// Eine Linie: ein Leg.
    Line(Vec<LatLon>),
}

/// Antwort auf `map.focus`.
#[derive(Debug, Clone, PartialEq)]
pub struct MapFocus {
    /// Was die Zeile meint, z.B. `CTR DRESDEN`.
    pub title: String,
    /// Die südwestliche Ecke des Kartenausschnitts.
    pub south_west: LatLon,
    /// Die nordöstliche Ecke des Kartenausschnitts.
    pub north_east: LatLon,
    /// Was hervorgehoben wird.
    pub highlight: Highlight,
}

impl MapFocus {
    /// Baut den Ausschnitt um das, was hervorgehoben wird. `None`, wenn es
    /// keine Ecke gibt.
    pub(crate) fn around(title: String, highlight: Highlight) -> Option<Self> {
        let points: &[LatLon] = match &highlight {
            Highlight::Area(ring) => ring,
            Highlight::Line(line) => line,
            Highlight::Point(point) => std::slice::from_ref(point),
        };
        let first = points.first()?;
        let (mut south, mut north, mut west, mut east) =
            (first.lat(), first.lat(), first.lon(), first.lon());
        for point in points {
            south = south.min(point.lat());
            north = north.max(point.lat());
            west = west.min(point.lon());
            east = east.max(point.lon());
        }
        if matches!(highlight, Highlight::Point(_)) {
            // Ein Punkt hat keine Ausdehnung: ein Rand von einigen Seemeilen,
            // nach Osten und Westen um die Breite gestreckt.
            let stretch = first.lat().to_radians().cos().max(0.2);
            south -= POINT_MARGIN_DEG;
            north += POINT_MARGIN_DEG;
            west -= POINT_MARGIN_DEG / stretch;
            east += POINT_MARGIN_DEG / stretch;
        }
        let corner =
            |lat: f64, lon: f64| LatLon::new(lat.clamp(-90.0, 90.0), lon.clamp(-180.0, 180.0)).ok();
        Some(Self {
            title,
            south_west: corner(south, west)?,
            north_east: corner(north, east)?,
            highlight,
        })
    }

    /// Die Hervorhebung für das Overlay der Karte: eine Fläche der Art
    /// `focus-area`, eine Linie der Art `focus-line` oder ein Punkt der Art
    /// `focus-point`.
    pub(crate) fn feature(&self) -> Value {
        let coordinates = |points: &[LatLon]| -> Vec<[f64; 2]> {
            points
                .iter()
                .map(|point| [point.lon(), point.lat()])
                .collect()
        };
        let (kind, geometry) = match &self.highlight {
            Highlight::Area(ring) => {
                let mut closed = coordinates(ring);
                if let Some(first) = closed.first().copied() {
                    closed.push(first);
                }
                (
                    "focus-area",
                    json!({ "type": "Polygon", "coordinates": [closed] }),
                )
            }
            Highlight::Line(line) => (
                "focus-line",
                json!({ "type": "LineString", "coordinates": coordinates(line) }),
            ),
            Highlight::Point(point) => (
                "focus-point",
                json!({ "type": "Point", "coordinates": [point.lon(), point.lat()] }),
            ),
        };
        json!({
            "type": "Feature",
            "geometry": geometry,
            "properties": { "kind": kind, "name": self.title },
        })
    }
}
