//! Der Kartenstil: was MapLibre aus den Kacheln der Pakete zeichnet
//! (MAP-006).
//!
//! Der Stil entsteht hier und nicht in der Oberfläche, damit iPad, spätere
//! Plattformen und Tests denselben benutzen. Er liest nur lokale Dateien:
//! die Basiskarte, die Luftfahrtlayer und die Höhenkacheln der Schummerung
//! aus den Paketen und die Schriften aus dem Bündel der App. Fehlt ein
//! Paket, fehlen seine Layer; der Rest der Karte bleibt.
//!
//! Farben und Zoomstufen sind eine erste Setzung in Anlehnung an die
//! ICAO-Karte 1:500 000. Die Symbolik-Spezifikation legt sie später fest.
//! Statische Beschränkungsgebiete sind bewusst gedämpft gezeichnet: Kräftiges
//! Rot bleibt den Warnungen vorbehalten.

use std::path::{Path, PathBuf};

use ofd_navdata::{AirportKind, AirspaceClass, AirspaceKind, NavaidKind, Surface, map_layers};
use serde_json::{Value, json};

use crate::layers::Layer;
use crate::moving_map::Theme;

/// Schrift für gewöhnliche Beschriftungen. So heißt auch ihr Ordner im
/// Schriftenordner der App.
pub const FONT_REGULAR: &str = "NotoSans-Regular";
/// Schrift für hervorgehobene Beschriftungen.
pub const FONT_MEDIUM: &str = "NotoSans-Medium";
/// Schrift für Gewässer und Lufträume.
pub const FONT_ITALIC: &str = "NotoSans-Italic";
/// Alle Schriften, die der Stil benutzt.
pub const FONTS: [&str; 3] = [FONT_REGULAR, FONT_MEDIUM, FONT_ITALIC];

/// Zeichenbereiche je Schrift, die im Schriftenordner liegen müssen: Latein
/// mit Umlauten, erweitertes Latein für Ortsnamen der Nachbarländer,
/// allgemeine Satzzeichen und die Pfeile für steigenden und sinkenden
/// Verkehr.
pub const GLYPH_RANGES: [&str; 4] = ["0-255", "256-511", "8192-8447", "8448-8703"];

/// Ob der Bereich eines Zeichens im Schriftenordner liegt.
///
/// Fehlt der Bereich eines einzigen Zeichens einer Beschriftung, zeichnet
/// MapLibre kein Symbol der betroffenen Quelle mehr neu; in der Quelle der
/// App bliebe dann auch das eigene Flugzeug stehen. Deshalb geht jeder Text,
/// den der Kern auf die Karte schreibt, durch [`label_text`].
#[must_use]
pub fn glyph_is_shipped(character: char) -> bool {
    let code = u32::from(character);
    GLYPH_RANGES.iter().any(|range| {
        range
            .split_once('-')
            .and_then(|(first, last)| Some(first.parse::<u32>().ok()?..=last.parse::<u32>().ok()?))
            .is_some_and(|range| range.contains(&code))
    })
}

/// Ein Text so, wie er auf der Karte stehen kann: nur aus Zeichen, deren
/// Bereich im Schriftenordner liegt.
///
/// Das Minuszeichen wird zum Halbgeviertstrich und `≈` zu „ca.“, weil die
/// Schrift der Karte beide nicht mitbringt. Jedes andere Zeichen außerhalb
/// der Bereiche wird zu `?`, etwa in einem Namen, den ein Empfänger oder
/// der Pilot liefert.
#[must_use]
pub fn label_text(text: &str) -> String {
    let mut label = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '−' => label.push('–'),
            '≈' => label.push_str("ca. "),
            other if glyph_is_shipped(other) => label.push(other),
            _ => label.push('?'),
        }
    }
    label
}

/// Quelle der Basiskarte im Stil.
pub const SOURCE_BASE: &str = "basis";
/// Quelle der Luftfahrtlayer im Stil.
pub const SOURCE_AERO: &str = "luftfahrt";
/// Quelle der Höhenkacheln im Stil.
pub const SOURCE_RELIEF: &str = "relief";
/// Quelle für Flugzeugsymbol und Marke; die Oberfläche setzt ihr GeoJSON in
/// jedem Takt.
pub const SOURCE_OVERLAY: &str = "overlay";

/// Quelle für die Wetterstationen (WX-007); die Oberfläche setzt ihr
/// GeoJSON aus `Core::weather_geojson`, wenn sich `weather_stamp` ändert.
pub const SOURCE_WEATHER: &str = "wetter";
/// Quelle für die Gebiete und Punkte der NOTAMs (NTM-003); die Oberfläche
/// setzt ihr GeoJSON aus `Core::notam_geojson`, wenn sich `notam_stamp`
/// ändert.
pub const SOURCE_NOTAM: &str = "notam";
/// Farbe eines Sperr- oder Beschränkungsgebiets, das ein NOTAM meldet.
pub const NOTAM_RESTRICTED: &str = "#d6303a";
/// Farbe der übrigen Gebiete und Punkte aus NOTAMs.
pub const NOTAM_OTHER: &str = "#e07b00";
/// Schicht ohne eigenes Bild, über der die Oberfläche das Niederschlagsradar
/// einfügt (WX-011): über Land, Gewässern und Straßen, unter Lufträumen,
/// Schrift und Symbolen.
pub const LAYER_RADAR_ANCHOR: &str = "radar-anker";
/// Deckkraft des Radarbilds über der Karte.
pub const RADAR_OPACITY: f64 = 0.6;

/// Farbe der Flugkategorie VFR an einer Wetterstation. Die vier Farben sind
/// die in der Fliegerei üblichen.
pub const CATEGORY_VFR: &str = "#1f9d55";
/// Farbe der Flugkategorie MVFR.
pub const CATEGORY_MVFR: &str = "#2f6fd0";
/// Farbe der Flugkategorie IFR.
pub const CATEGORY_IFR: &str = "#d6303a";
/// Farbe der Flugkategorie LIFR.
pub const CATEGORY_LIFR: &str = "#b5179e";
/// Farbe einer Station, deren Meldung veraltet ist oder keine Flugkategorie
/// hergibt.
pub const CATEGORY_UNKNOWN: &str = "#7a7f87";

/// Farbe einer Warnung der höchsten Stufe auf der Karte. Kräftiges Rot ist
/// den Warnungen vorbehalten; die gewöhnliche Zeichnung der Lufträume ist
/// entsättigt.
pub const ALERT_WARNING: &str = "#e0001a";
/// Farbe der Stufe Vorsicht auf der Karte.
pub const ALERT_CAUTION: &str = "#f59a00";
/// Farbe eines Hinweises auf der Karte.
pub const ALERT_NOTICE: &str = "#2f6fd0";
/// Quelle für die Linie, die die App zeichnet, während der Pilot am
/// Gummiband der Route zieht. Der Kern lässt sie leer.
pub const SOURCE_DRAFT: &str = "entwurf";

/// Bild des eigenen Flugzeugs mit bekanntem Kurs; die Spitze zeigt im Bild
/// nach oben.
pub const ICON_OWNSHIP: &str = "ownship";
/// Bild des eigenen Flugzeugs ohne verlässlichen Kurs.
pub const ICON_OWNSHIP_NO_TRACK: &str = "ownship-no-track";
/// Flugplatz mit befestigter Piste; die Piste verläuft im Bild von unten
/// nach oben.
pub const ICON_AIRPORT_PAVED: &str = "airport-paved";
/// Flugplatz mit unbefestigter Piste oder unbekanntem Belag.
pub const ICON_AIRPORT_UNPAVED: &str = "airport-unpaved";
/// Segelfluggelände.
pub const ICON_AIRPORT_GLIDER: &str = "airport-glider";
/// Hubschrauberlandeplatz.
pub const ICON_AIRPORT_HELIPORT: &str = "airport-heliport";
/// Geschlossener Flugplatz.
pub const ICON_AIRPORT_CLOSED: &str = "airport-closed";
/// Drehfunkfeuer (VOR, auch mit DME) und TACAN.
pub const ICON_NAVAID_VOR: &str = "navaid-vor";
/// Ungerichtetes Funkfeuer (NDB).
pub const ICON_NAVAID_NDB: &str = "navaid-ndb";
/// Entfernungsmessung allein (DME) und Anlagen unbekannter Art.
pub const ICON_NAVAID_OTHER: &str = "navaid-other";
/// Pflichtmeldepunkt.
pub const ICON_REPORTING_COMPULSORY: &str = "reporting-compulsory";
/// Bedarfsmeldepunkt.
pub const ICON_REPORTING_OPTIONAL: &str = "reporting-optional";
/// Hindernis.
pub const ICON_OBSTACLE: &str = "obstacle";
/// Ein Ziel des Verkehrsempfängers mit bekanntem Kurs; die Spitze zeigt im
/// Bild nach oben. Das Bild darf dem eigenen Flugzeug nicht gleichen.
pub const ICON_TRAFFIC: &str = "traffic";
/// Ein Ziel des Verkehrsempfängers ohne Kurs.
pub const ICON_TRAFFIC_NO_TRACK: &str = "traffic-no-track";

/// Alle Bilder, die der Stil erwartet. Die Oberfläche zeichnet sie je
/// Farbschema und meldet sie unter diesen Namen bei der Karte an.
pub const ICONS: [&str; 15] = [
    ICON_OWNSHIP,
    ICON_OWNSHIP_NO_TRACK,
    ICON_AIRPORT_PAVED,
    ICON_AIRPORT_UNPAVED,
    ICON_AIRPORT_GLIDER,
    ICON_AIRPORT_HELIPORT,
    ICON_AIRPORT_CLOSED,
    ICON_NAVAID_VOR,
    ICON_NAVAID_NDB,
    ICON_NAVAID_OTHER,
    ICON_REPORTING_COMPULSORY,
    ICON_REPORTING_OPTIONAL,
    ICON_OBSTACLE,
    ICON_TRAFFIC,
    ICON_TRAFFIC_NO_TRACK,
];

/// Arten von Lufträumen, die die Karte nicht zeichnet, weil sie große Teile
/// des Landes bedecken und keine Grenze sind, an der sich ein VFR-Pilot
/// orientiert. In der Auskunft „Was ist hier“ stehen sie trotzdem.
pub const AIRSPACES_NOT_DRAWN: [AirspaceKind; 3] = [
    AirspaceKind::FisSector,
    AirspaceKind::AccSector,
    AirspaceKind::Uir,
];

/// Woraus der Stil gebaut wird.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StyleInputs {
    /// Farbschema.
    pub theme: Theme,
    /// PMTiles-Datei der Basiskarte, wenn das Paket geladen ist.
    pub base_map: Option<PathBuf>,
    /// PMTiles-Datei der Luftfahrtlayer, wenn das Paket geladen ist.
    pub aero_layer: Option<PathBuf>,
    /// PMTiles-Datei der Höhenkacheln, wenn das Paket geladen ist.
    pub relief: Option<PathBuf>,
    /// Ordner mit den Schriften: je Schrift ein Ordner, darin je
    /// Zeichenbereich eine Datei `<bereich>.pbf`. Ohne ihn hat die Karte
    /// keine Beschriftung.
    pub glyphs_dir: Option<PathBuf>,
}

/// Die Farben eines Farbschemas.
struct Palette {
    land: &'static str,
    wood: &'static str,
    wetland: &'static str,
    sand: &'static str,
    rock: &'static str,
    built_up: &'static str,
    water: &'static str,
    waterway: &'static str,
    shade: &'static str,
    highlight: &'static str,
    shade_strength: f64,
    border: &'static str,
    motorway: &'static str,
    road: &'static str,
    minor_road: &'static str,
    rail: &'static str,
    runway: &'static str,
    label: &'static str,
    label_minor: &'static str,
    water_label: &'static str,
    halo: &'static str,
    ctr: &'static str,
    class_c: &'static str,
    class_d: &'static str,
    class_e: &'static str,
    rmz: &'static str,
    tmz: &'static str,
    restricted: &'static str,
    sport: &'static str,
    fir: &'static str,
    other_airspace: &'static str,
    aero_label: &'static str,
    marker: &'static str,
    route: &'static str,
    fill_strength: f64,
}

const DAY: Palette = Palette {
    land: "#f3f0e4",
    wood: "#cfe1bb",
    wetland: "#d5e6dc",
    sand: "#efe5c2",
    rock: "#dcd8cf",
    built_up: "#f1dc8c",
    water: "#a8cde6",
    waterway: "#78aed3",
    shade: "#4a4234",
    highlight: "#ffffff",
    shade_strength: 0.42,
    border: "#8d6fae",
    motorway: "#c8524a",
    road: "#b98a4a",
    minor_road: "#b9b3a4",
    rail: "#4d4d4d",
    runway: "#77777a",
    label: "#2b2b2b",
    label_minor: "#55524b",
    water_label: "#2f6f9f",
    halo: "#fbfaf4",
    ctr: "#c0264b",
    class_c: "#1d8469",
    class_d: "#2468b4",
    class_e: "#a8579a",
    rmz: "#2468b4",
    tmz: "#303030",
    restricted: "#a8605c",
    sport: "#9a8a16",
    fir: "#6f7f6f",
    other_airspace: "#70608a",
    aero_label: "#1c2a55",
    marker: "#0a5ad6",
    route: "#c4168f",
    fill_strength: 1.0,
};

const NIGHT: Palette = Palette {
    land: "#17191c",
    wood: "#1b241c",
    wetland: "#18242a",
    sand: "#24221b",
    rock: "#222224",
    built_up: "#3a3520",
    water: "#0f2a3d",
    waterway: "#1d4662",
    shade: "#000000",
    highlight: "#59616b",
    shade_strength: 0.5,
    border: "#6c588a",
    motorway: "#8f423d",
    road: "#77603d",
    minor_road: "#45433e",
    rail: "#7a7a7a",
    runway: "#8a8a8e",
    label: "#c9c7c0",
    label_minor: "#94918a",
    water_label: "#6fa6cf",
    halo: "#101114",
    ctr: "#e0607f",
    class_c: "#3fb593",
    class_d: "#5a9be6",
    class_e: "#b578aa",
    rmz: "#5a9be6",
    tmz: "#b8b8b8",
    restricted: "#c08782",
    sport: "#b3a53a",
    fir: "#6f806f",
    other_airspace: "#9a8cb5",
    aero_label: "#c3cdf0",
    marker: "#6aa8ff",
    route: "#ff5fcf",
    fill_strength: 1.4,
};

/// Adresse einer lokalen Datei, wie MapLibre sie erwartet. Zeichen, die in
/// einer Adresse eine Bedeutung haben, werden kodiert.
fn file_url(path: &Path) -> String {
    let mut url = String::from("file://");
    for byte in path.to_string_lossy().bytes() {
        let plain =
            byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~');
        if plain {
            url.push(char::from(byte));
        } else {
            url.push_str(&format!("%{byte:02X}"));
        }
    }
    url
}

/// Wert, der mit der Zoomstufe wächst: Paare aus Zoomstufe und Wert.
fn by_zoom(stops: &[(f64, f64)]) -> Value {
    let mut expression = vec![json!("interpolate"), json!(["linear"]), json!(["zoom"])];
    for (zoom, value) in stops {
        expression.push(json!(zoom));
        expression.push(json!(value));
    }
    Value::Array(expression)
}

/// Filter „Feld `field` ist einer der Werte“. `values` darf nicht leer sein.
fn one_of(field: &str, values: &[&str]) -> Value {
    json!(["match", ["get", field], values, true, false])
}

/// Filter „die Geometrie ist eine Fläche“ oder „eine Linie“.
fn geometry(kinds: &[&str]) -> Value {
    json!(["match", ["geometry-type"], kinds, true, false])
}

/// Name eines Objekts der Basiskarte: deutsch, wenn vorhanden.
fn local_name() -> Value {
    json!(["coalesce", ["get", "name:de"], ["get", "name"]])
}

/// Sammelt die Layer des Stils.
struct Layers {
    palette: &'static Palette,
    with_text: bool,
    layers: Vec<Value>,
}

impl Layers {
    fn push(&mut self, layer: Value) {
        self.layers.push(layer);
    }

    /// Flächen eines Layers der Basiskarte.
    fn base_fill(&mut self, id: &str, layer: &str, filter: Value, color: &str, opacity: Value) {
        self.push(json!({
            "id": id, "type": "fill", "source": SOURCE_BASE, "source-layer": layer,
            "filter": filter,
            "paint": { "fill-color": color, "fill-opacity": opacity, "fill-antialias": true },
        }));
    }

    /// Linien eines Layers der Basiskarte.
    #[allow(clippy::too_many_arguments)]
    fn base_line(
        &mut self,
        id: &str,
        layer: &str,
        min_zoom: f64,
        filter: Value,
        color: &str,
        width: Value,
        dash: Option<&[f64]>,
    ) {
        let mut paint = json!({ "line-color": color, "line-width": width });
        if let (Some(dash), Some(paint)) = (dash, paint.as_object_mut()) {
            paint.insert("line-dasharray".to_owned(), json!(dash));
        }
        self.push(json!({
            "id": id, "type": "line", "source": SOURCE_BASE, "source-layer": layer,
            "minzoom": min_zoom, "filter": filter,
            "layout": { "line-cap": "round", "line-join": "round" },
            "paint": paint,
        }));
    }

    /// Beschriftung; entfällt ohne Schriften.
    fn text(&mut self, layer: Value) {
        if self.with_text {
            self.push(layer);
        }
    }

    /// Grenze und Fläche einer Gruppe von Lufträumen.
    #[allow(clippy::too_many_arguments)]
    fn airspace(
        &mut self,
        id: &str,
        min_zoom: f64,
        filter: &Value,
        color: &str,
        width: f64,
        dash: Option<&[f64]>,
        fill_opacity: f64,
        label: bool,
    ) {
        if fill_opacity > 0.0 {
            let opacity = (fill_opacity * self.palette.fill_strength).min(0.5);
            self.push(json!({
                "id": format!("{id}-flaeche"), "type": "fill", "source": SOURCE_AERO,
                "source-layer": map_layers::AIRSPACES, "minzoom": min_zoom, "filter": filter,
                "paint": { "fill-color": color, "fill-opacity": opacity, "fill-antialias": false },
            }));
        }
        let mut paint = json!({
            "line-color": color,
            "line-width": by_zoom(&[(5.0, width * 0.5), (9.0, width), (13.0, width * 1.6)]),
        });
        if let (Some(dash), Some(paint)) = (dash, paint.as_object_mut()) {
            paint.insert("line-dasharray".to_owned(), json!(dash));
        }
        self.push(json!({
            "id": format!("{id}-grenze"), "type": "line", "source": SOURCE_AERO,
            "source-layer": map_layers::AIRSPACES, "minzoom": min_zoom, "filter": filter,
            "layout": { "line-join": "round" },
            "paint": paint,
        }));
        if label {
            // Name und Grenzen entlang der Grenze: oben die Obergrenze, unten
            // die Untergrenze, wie veröffentlicht.
            self.text(json!({
                "id": format!("{id}-name"), "type": "symbol", "source": SOURCE_AERO,
                "source-layer": map_layers::AIRSPACES, "minzoom": min_zoom.max(8.0),
                "filter": filter,
                "layout": {
                    "symbol-placement": "line",
                    "symbol-spacing": 420,
                    "text-field": ["concat", ["get", "name"], "  ", ["get", "upper"], " / ", ["get", "lower"]],
                    "text-font": [FONT_ITALIC],
                    "text-size": by_zoom(&[(8.0, 10.0), (12.0, 13.0)]),
                    "text-offset": [0, 0.9],
                    "text-max-angle": 30,
                    "text-letter-spacing": 0.03,
                },
                "paint": {
                    "text-color": color,
                    "text-halo-color": self.palette.halo,
                    "text-halo-width": 1.4,
                },
            }));
        }
    }

    /// Punktsymbole eines Luftfahrtlayers mit Beschriftung darunter.
    #[allow(clippy::too_many_arguments)]
    fn aero_points(
        &mut self,
        id: &str,
        layer: &str,
        min_zoom: f64,
        filter: Value,
        icon: Value,
        icon_size: Value,
        rotate: Option<Value>,
        label: Option<(f64, Value, &str)>,
    ) {
        let mut layout = json!({
            "icon-image": icon,
            "icon-size": icon_size,
            "icon-allow-overlap": true,
            "icon-ignore-placement": true,
        });
        if let (Some(rotate), Some(layout)) = (rotate, layout.as_object_mut()) {
            layout.insert("icon-rotate".to_owned(), rotate);
            // Die Piste liegt fest in der Karte und dreht sich mit ihr.
            layout.insert("icon-rotation-alignment".to_owned(), json!("map"));
        }
        self.push(json!({
            "id": id, "type": "symbol", "source": SOURCE_AERO, "source-layer": layer,
            "minzoom": min_zoom, "filter": filter.clone(), "layout": layout,
        }));
        if let Some((label_zoom, field, font)) = label {
            self.text(json!({
                "id": format!("{id}-name"), "type": "symbol", "source": SOURCE_AERO,
                "source-layer": layer, "minzoom": label_zoom.max(min_zoom), "filter": filter,
                "layout": {
                    "text-field": field,
                    "text-font": [font],
                    "text-size": by_zoom(&[(6.0, 10.5), (11.0, 13.0)]),
                    "text-anchor": "top",
                    "text-offset": [0, 0.9],
                    "text-max-width": 9,
                    "text-optional": true,
                },
                "paint": {
                    "text-color": self.palette.aero_label,
                    "text-halo-color": self.palette.halo,
                    "text-halo-width": 1.5,
                },
            }));
        }
    }
}

fn kind_codes(kinds: &[AirspaceKind]) -> Vec<&'static str> {
    kinds.iter().map(|kind| kind.code()).collect()
}

/// Die Gruppen, in denen Lufträume gezeichnet werden, von unten nach oben.
/// Jede Art gehört zu genau einer Gruppe oder steht in
/// [`AIRSPACES_NOT_DRAWN`]; die letzte Gruppe fängt alles Übrige auf.
struct AirspaceGroup {
    id: &'static str,
    kinds: &'static [AirspaceKind],
    /// Nur Lufträume dieser Klassen; leer heißt alle.
    classes: &'static [AirspaceClass],
    /// Nur Lufträume, die nicht diese Klassen haben.
    not_classes: &'static [AirspaceClass],
}

const CLASS_CD: [AirspaceClass; 2] = [AirspaceClass::C, AirspaceClass::D];

const GROUP_FIR: AirspaceGroup = AirspaceGroup {
    id: "luftraum-fir",
    kinds: &[AirspaceKind::Fir],
    classes: &[],
    not_classes: &[],
};
const GROUP_SPORT: AirspaceGroup = AirspaceGroup {
    id: "luftraum-luftsport",
    kinds: &[AirspaceKind::GlidingSector, AirspaceKind::SportingActivity],
    classes: &[],
    not_classes: &[],
};
/// Lufträume ohne eigene Zeichenart, soweit sie nicht Klasse C oder D sind:
/// vor allem die Flächen der Klasse E mit ihren Untergrenzen.
const GROUP_GENERAL: AirspaceGroup = AirspaceGroup {
    id: "luftraum-allgemein",
    kinds: &[
        AirspaceKind::Other,
        AirspaceKind::Tma,
        AirspaceKind::ControlArea,
        AirspaceKind::LowerTrafficArea,
        AirspaceKind::UpperTrafficArea,
        AirspaceKind::Airway,
        AirspaceKind::VfrSector,
        AirspaceKind::FeedingRoute,
    ],
    classes: &[],
    not_classes: &CLASS_CD,
};
const GROUP_RESTRICTED: AirspaceGroup = AirspaceGroup {
    id: "luftraum-beschraenkung",
    kinds: &[
        AirspaceKind::Restricted,
        AirspaceKind::Danger,
        AirspaceKind::Prohibited,
        AirspaceKind::Tra,
        AirspaceKind::Tsa,
        AirspaceKind::Adiz,
        AirspaceKind::AlertArea,
        AirspaceKind::WarningArea,
        AirspaceKind::ProtectedArea,
        AirspaceKind::LowOverflightRestriction,
        AirspaceKind::MilitaryTrainingArea,
        AirspaceKind::MilitaryTrainingRoute,
        AirspaceKind::MilitaryRoute,
    ],
    classes: &[],
    not_classes: &[],
};
const GROUP_D: AirspaceGroup = AirspaceGroup {
    id: "luftraum-d",
    kinds: GROUP_GENERAL.kinds,
    classes: &[AirspaceClass::D],
    not_classes: &[],
};
const GROUP_C: AirspaceGroup = AirspaceGroup {
    id: "luftraum-c",
    kinds: GROUP_GENERAL.kinds,
    classes: &[AirspaceClass::C],
    not_classes: &[],
};
const GROUP_TMZ: AirspaceGroup = AirspaceGroup {
    id: "luftraum-tmz",
    kinds: &[AirspaceKind::Tmz, AirspaceKind::TransponderSetting],
    classes: &[],
    not_classes: &[],
};
const GROUP_RMZ: AirspaceGroup = AirspaceGroup {
    id: "luftraum-rmz",
    kinds: &[
        AirspaceKind::Rmz,
        AirspaceKind::Atz,
        AirspaceKind::TrafficInformationZone,
        AirspaceKind::TrafficInformationArea,
        AirspaceKind::HelicopterTrafficZone,
    ],
    classes: &[],
    not_classes: &[],
};
const GROUP_CTR: AirspaceGroup = AirspaceGroup {
    id: "luftraum-ctr",
    kinds: &[
        AirspaceKind::Ctr,
        AirspaceKind::MilitaryCtr,
        AirspaceKind::Matz,
    ],
    classes: &[],
    not_classes: &[],
};

/// Die Gruppen mit festen Arten, von unten nach oben.
const AIRSPACE_GROUPS: [&AirspaceGroup; 9] = [
    &GROUP_FIR,
    &GROUP_SPORT,
    &GROUP_GENERAL,
    &GROUP_RESTRICTED,
    &GROUP_D,
    &GROUP_C,
    &GROUP_TMZ,
    &GROUP_RMZ,
    &GROUP_CTR,
];

impl AirspaceGroup {
    fn filter(&self) -> Value {
        let mut parts = vec![json!("all"), one_of("kind", &kind_codes(self.kinds))];
        let codes = |classes: &[AirspaceClass]| -> Vec<&'static str> {
            classes.iter().map(|class| class.code()).collect()
        };
        if !self.classes.is_empty() {
            parts.push(one_of("class", &codes(self.classes)));
        }
        if !self.not_classes.is_empty() {
            parts.push(json!(["!", one_of("class", &codes(self.not_classes))]));
        }
        Value::Array(parts)
    }

    /// Ob ein Luftraum dieser Art und Klasse zur Gruppe gehört.
    fn contains(&self, kind: AirspaceKind, class: AirspaceClass) -> bool {
        self.kinds.contains(&kind)
            && (self.classes.is_empty() || self.classes.contains(&class))
            && !self.not_classes.contains(&class)
    }
}

/// Die Gruppe, in der ein Luftraum gezeichnet wird: die Kennung ihrer Layer
/// ohne Endung. `None` für Arten aus [`AIRSPACES_NOT_DRAWN`]. Arten ohne
/// eigene Gruppe landen in der Auffanggruppe, damit kein Luftraum
/// stillschweigend von der Karte fällt.
#[must_use]
pub fn airspace_group(kind: AirspaceKind, class: AirspaceClass) -> Option<&'static str> {
    if AIRSPACES_NOT_DRAWN.contains(&kind) {
        return None;
    }
    Some(
        AIRSPACE_GROUPS
            .iter()
            .find(|group| group.contains(kind, class))
            .map_or(GROUP_REST, |group| group.id),
    )
}

/// Kennung der Auffanggruppe für Arten ohne eigene Zeichenart.
const GROUP_REST: &str = "luftraum-sonstige";

/// Filter der Auffanggruppe: alles, was keine andere Gruppe zeichnet und
/// nicht bewusst weggelassen wird.
fn rest_filter() -> Value {
    let mut taken: Vec<&'static str> = kind_codes(&AIRSPACES_NOT_DRAWN);
    for group in AIRSPACE_GROUPS {
        for code in kind_codes(group.kinds) {
            if !taken.contains(&code) {
                taken.push(code);
            }
        }
    }
    json!(["!", one_of("kind", &taken)])
}

fn base_layers(l: &mut Layers) {
    let p = l.palette;
    l.base_fill(
        "wald",
        "landcover",
        one_of("class", &["wood"]),
        p.wood,
        json!(1.0),
    );
    l.base_fill(
        "feuchtgebiet",
        "landcover",
        one_of("class", &["wetland"]),
        p.wetland,
        json!(0.8),
    );
    l.base_fill(
        "sand",
        "landcover",
        one_of("class", &["sand"]),
        p.sand,
        json!(0.8),
    );
    l.base_fill(
        "fels",
        "landcover",
        one_of("class", &["rock", "ice"]),
        p.rock,
        json!(0.8),
    );
    // Bebaute Flächen: in der Übersicht kräftig, wie auf der ICAO-Karte, aus
    // der Nähe zurückhaltend.
    l.base_fill(
        "bebaut",
        "landuse",
        one_of(
            "class",
            &[
                "residential",
                "suburb",
                "neighbourhood",
                "commercial",
                "industrial",
                "retail",
            ],
        ),
        p.built_up,
        by_zoom(&[(6.0, 0.9), (11.0, 0.7), (14.0, 0.35)]),
    );
}

fn relief_layer(l: &mut Layers) {
    let p = l.palette;
    l.push(json!({
        "id": "schummerung", "type": "hillshade", "source": SOURCE_RELIEF,
        "paint": {
            "hillshade-shadow-color": p.shade,
            "hillshade-highlight-color": p.highlight,
            "hillshade-accent-color": p.shade,
            "hillshade-exaggeration": by_zoom(&[
                (4.0, p.shade_strength),
                (10.0, p.shade_strength),
                (14.0, p.shade_strength * 0.6),
            ]),
            "hillshade-illumination-direction": 315,
            // Das Licht kommt immer aus Nordwesten der Karte, auch wenn sie
            // gedreht ist; so sehen Berge immer gleich aus.
            "hillshade-illumination-anchor": "map",
        },
    }));
}

fn water_and_line_layers(l: &mut Layers) {
    let p = l.palette;
    l.base_fill("wasser", "water", json!(["all"]), p.water, json!(1.0));
    let no_tunnel = json!(["!=", ["get", "brunnel"], "tunnel"]);
    l.base_line(
        "fluss",
        "waterway",
        6.0,
        json!(["all", one_of("class", &["river", "canal"]), no_tunnel]),
        p.waterway,
        by_zoom(&[(6.0, 0.6), (10.0, 1.6), (14.0, 4.0)]),
        None,
    );
    l.base_line(
        "bach",
        "waterway",
        11.0,
        json!([
            "all",
            one_of("class", &["stream", "ditch", "drain"]),
            no_tunnel
        ]),
        p.waterway,
        by_zoom(&[(11.0, 0.5), (14.0, 1.4)]),
        None,
    );
    let land_border = json!(["!=", ["get", "maritime"], 1]);
    l.base_line(
        "landesgrenze",
        "boundary",
        6.0,
        json!(["all", ["==", ["get", "admin_level"], 4], land_border]),
        p.border,
        by_zoom(&[(6.0, 0.5), (12.0, 1.2)]),
        Some(&[4.0, 3.0]),
    );
    l.base_line(
        "staatsgrenze",
        "boundary",
        0.0,
        json!(["all", ["==", ["get", "admin_level"], 2], land_border]),
        p.border,
        by_zoom(&[(4.0, 1.0), (10.0, 2.4)]),
        Some(&[6.0, 2.0, 1.5, 2.0]),
    );

    let on_ground = json!(["!=", ["get", "brunnel"], "tunnel"]);
    let road = |classes: &[&str]| json!(["all", one_of("class", classes), on_ground]);
    l.base_line(
        "strasse-klein",
        "transportation",
        12.0,
        road(&["minor", "service", "track"]),
        p.minor_road,
        by_zoom(&[(12.0, 0.5), (14.0, 1.5)]),
        None,
    );
    l.base_line(
        "strasse-mittel",
        "transportation",
        9.0,
        road(&["secondary", "tertiary"]),
        p.minor_road,
        by_zoom(&[(9.0, 0.6), (14.0, 2.6)]),
        None,
    );
    l.base_line(
        "strasse-gross",
        "transportation",
        7.0,
        road(&["trunk", "primary"]),
        p.road,
        by_zoom(&[(7.0, 0.7), (10.0, 1.6), (14.0, 3.6)]),
        None,
    );
    l.base_line(
        "bahn",
        "transportation",
        8.0,
        json!([
            "all",
            one_of("class", &["rail"]),
            on_ground,
            ["!", ["has", "service"]]
        ]),
        p.rail,
        by_zoom(&[(8.0, 0.6), (14.0, 1.6)]),
        Some(&[5.0, 2.5]),
    );
    l.base_line(
        "autobahn",
        "transportation",
        5.0,
        road(&["motorway"]),
        p.motorway,
        by_zoom(&[(5.0, 0.8), (9.0, 2.0), (14.0, 5.0)]),
        None,
    );
    // Pisten und Rollwege aus OpenStreetMap, aus der Nähe.
    l.base_fill(
        "flugplatz-flaechen",
        "aeroway",
        json!([
            "all",
            geometry(&["Polygon", "MultiPolygon"]),
            one_of("class", &["runway", "taxiway", "apron"])
        ]),
        p.runway,
        by_zoom(&[(10.0, 0.5), (13.0, 0.8)]),
    );
    l.base_line(
        "rollweg",
        "aeroway",
        12.0,
        json!([
            "all",
            geometry(&["LineString", "MultiLineString"]),
            one_of("class", &["taxiway"])
        ]),
        p.runway,
        by_zoom(&[(12.0, 0.8), (14.0, 2.5)]),
        None,
    );
    l.base_line(
        "piste",
        "aeroway",
        10.0,
        json!([
            "all",
            geometry(&["LineString", "MultiLineString"]),
            one_of("class", &["runway"])
        ]),
        p.runway,
        by_zoom(&[(10.0, 1.5), (14.0, 12.0)]),
        None,
    );
}

fn airspace_layers(l: &mut Layers) {
    let p = l.palette;
    l.airspace(
        GROUP_FIR.id,
        4.0,
        &GROUP_FIR.filter(),
        p.fir,
        1.2,
        Some(&[10.0, 4.0]),
        0.0,
        false,
    );
    l.airspace(
        GROUP_SPORT.id,
        8.0,
        &GROUP_SPORT.filter(),
        p.sport,
        1.0,
        Some(&[3.0, 3.0]),
        0.03,
        true,
    );
    l.airspace(
        GROUP_GENERAL.id,
        7.0,
        &GROUP_GENERAL.filter(),
        p.class_e,
        0.9,
        None,
        0.0,
        true,
    );
    l.airspace(
        GROUP_REST,
        6.0,
        &rest_filter(),
        p.other_airspace,
        1.2,
        Some(&[2.0, 2.0]),
        0.03,
        true,
    );
    l.airspace(
        GROUP_RESTRICTED.id,
        6.0,
        &GROUP_RESTRICTED.filter(),
        p.restricted,
        1.6,
        None,
        0.07,
        true,
    );
    l.airspace(
        GROUP_D.id,
        5.0,
        &GROUP_D.filter(),
        p.class_d,
        2.0,
        None,
        0.03,
        true,
    );
    l.airspace(
        GROUP_C.id,
        5.0,
        &GROUP_C.filter(),
        p.class_c,
        2.4,
        None,
        0.04,
        true,
    );
    l.airspace(
        GROUP_TMZ.id,
        6.0,
        &GROUP_TMZ.filter(),
        p.tmz,
        1.6,
        Some(&[6.0, 2.5, 1.2, 2.5]),
        0.0,
        true,
    );
    l.airspace(
        GROUP_RMZ.id,
        6.0,
        &GROUP_RMZ.filter(),
        p.rmz,
        1.8,
        Some(&[4.0, 2.5]),
        0.06,
        true,
    );
    l.airspace(
        GROUP_CTR.id,
        5.0,
        &GROUP_CTR.filter(),
        p.ctr,
        2.2,
        Some(&[5.0, 2.5]),
        0.10,
        true,
    );
}

fn codes<T: Copy>(values: &[T], code: fn(T) -> &'static str) -> Vec<&'static str> {
    values.iter().map(|value| code(*value)).collect()
}

fn aero_point_layers(l: &mut Layers) {
    // Hindernisse: mit Höhe der Spitze über dem Meer, wo die Quelle sie
    // nennt; sonst ein Fragezeichen, damit eine fehlende Angabe nicht wie
    // „niedrig“ aussieht.
    l.aero_points(
        "hindernis",
        map_layers::OBSTACLES,
        10.0,
        json!(["all"]),
        json!(ICON_OBSTACLE),
        by_zoom(&[(10.0, 0.45), (13.0, 0.8)]),
        None,
        Some((
            11.5,
            json!([
                "case",
                ["has", "top_ft"],
                ["concat", ["to-string", ["get", "top_ft"]], " ft"],
                "?"
            ]),
            FONT_REGULAR,
        )),
    );
    l.aero_points(
        "meldepunkt",
        map_layers::REPORTING_POINTS,
        8.0,
        json!(["all"]),
        json!([
            "case",
            ["==", ["get", "compulsory"], true],
            ICON_REPORTING_COMPULSORY,
            ICON_REPORTING_OPTIONAL
        ]),
        by_zoom(&[(8.0, 0.55), (12.0, 0.9)]),
        None,
        Some((9.0, json!(["get", "name"]), FONT_REGULAR)),
    );
    let vor = codes(
        &[
            NavaidKind::Vor,
            NavaidKind::VorDme,
            NavaidKind::Vortac,
            NavaidKind::Dvor,
            NavaidKind::DvorDme,
            NavaidKind::Dvortac,
            NavaidKind::Tacan,
        ],
        NavaidKind::code,
    );
    let ndb = NavaidKind::Ndb.code();
    // Frequenz: Drehfunkfeuer in Megahertz, NDB in Kilohertz, wie
    // veröffentlicht.
    let frequency = json!([
        "case",
        ["!", ["has", "khz"]],
        "",
        ["==", ["get", "kind"], ndb],
        ["concat", " ", ["to-string", ["get", "khz"]]],
        ["concat", " ", ["to-string", ["/", ["get", "khz"], 1000]]]
    ]);
    l.aero_points(
        "funkfeuer",
        map_layers::NAVAIDS,
        6.0,
        json!(["all"]),
        json!([
            "case",
            one_of("kind", &vor),
            ICON_NAVAID_VOR,
            ["==", ["get", "kind"], ndb],
            ICON_NAVAID_NDB,
            ICON_NAVAID_OTHER
        ]),
        by_zoom(&[(6.0, 0.5), (11.0, 0.9)]),
        None,
        Some((
            7.0,
            json!(["concat", ["get", "ident"], frequency]),
            FONT_MEDIUM,
        )),
    );

    let paved = codes(&[Surface::Asphalt, Surface::Concrete], Surface::code);
    let heliports = codes(
        &[AirportKind::HeliportCivil, AirportKind::HeliportMilitary],
        AirportKind::code,
    );
    let icon = json!([
        "case",
        ["==", ["get", "kind"], AirportKind::Closed.code()],
        ICON_AIRPORT_CLOSED,
        one_of("kind", &heliports),
        ICON_AIRPORT_HELIPORT,
        ["==", ["get", "kind"], AirportKind::GliderSite.code()],
        ICON_AIRPORT_GLIDER,
        one_of("runway_surface", &paved),
        ICON_AIRPORT_PAVED,
        ICON_AIRPORT_UNPAVED
    ]);
    // Name mit Kennung und Platzhöhe; ohne Kennung nur der Name.
    let label = json!([
        "step",
        ["zoom"],
        ["coalesce", ["get", "icao"], ["get", "name"]],
        9,
        [
            "concat",
            ["get", "name"],
            [
                "case",
                ["has", "icao"],
                ["concat", "\n", ["get", "icao"]],
                ""
            ],
            [
                "case",
                ["has", "elevation_ft"],
                [
                    "concat",
                    "  ",
                    ["to-string", ["get", "elevation_ft"]],
                    " ft"
                ],
                ""
            ]
        ]
    ]);
    l.aero_points(
        "flugplatz",
        map_layers::AIRPORTS,
        4.0,
        json!(["all"]),
        icon,
        by_zoom(&[(4.0, 0.3), (7.0, 0.5), (9.0, 0.8), (13.0, 1.2)]),
        Some(json!(["coalesce", ["get", "runway_heading"], 0])),
        Some((6.0, label, FONT_MEDIUM)),
    );
}

fn base_label_layers(l: &mut Layers) {
    let p = l.palette;
    let halo = json!({ "text-halo-color": p.halo, "text-halo-width": 1.6 });
    let paint = |color: &str| {
        let mut paint = halo.clone();
        if let Some(paint) = paint.as_object_mut() {
            paint.insert("text-color".to_owned(), json!(color));
        }
        paint
    };
    l.text(json!({
        "id": "gewaesser-name", "type": "symbol", "source": SOURCE_BASE,
        "source-layer": "water_name", "minzoom": 8,
        "layout": {
            "text-field": local_name(), "text-font": [FONT_ITALIC],
            "text-size": by_zoom(&[(8.0, 11.0), (13.0, 14.0)]), "text-max-width": 7,
        },
        "paint": paint(p.water_label),
    }));
    // Gipfel mit Höhe in Fuß, wie Höhen in der Fliegerei genannt werden.
    l.text(json!({
        "id": "gipfel", "type": "symbol", "source": SOURCE_BASE,
        "source-layer": "mountain_peak", "minzoom": 9,
        // Nur der markanteste Gipfel je Kachel; im Flachland stünde sonst
        // jeder Hügel auf der Karte.
        "filter": ["all", ["has", "name"], ["has", "ele_ft"], ["<=", ["coalesce", ["get", "rank"], 9], 1]],
        "layout": {
            "text-field": ["concat", local_name(), "\n", ["to-string", ["get", "ele_ft"]], " ft"],
            "text-font": [FONT_REGULAR],
            "text-size": 10.5, "text-max-width": 8,
            "symbol-sort-key": ["get", "rank"],
        },
        "paint": paint(p.label_minor),
    }));
    let place = |id: &str,
                 min_zoom: f64,
                 max_zoom: f64,
                 classes: &[&str],
                 font: &str,
                 size: Value,
                 color: &str| {
        json!({
            "id": id, "type": "symbol", "source": SOURCE_BASE, "source-layer": "place",
            "minzoom": min_zoom, "maxzoom": max_zoom,
            "filter": one_of("class", classes),
            "layout": {
                "text-field": local_name(), "text-font": [font], "text-size": size,
                "text-max-width": 8, "symbol-sort-key": ["get", "rank"],
            },
            "paint": paint(color),
        })
    };
    l.text(place(
        "ort-klein",
        11.0,
        24.0,
        &["village", "hamlet", "suburb"],
        FONT_REGULAR,
        by_zoom(&[(11.0, 10.5), (14.0, 13.0)]),
        p.label_minor,
    ));
    l.text(place(
        "ort-stadt",
        8.0,
        24.0,
        &["town"],
        FONT_REGULAR,
        by_zoom(&[(8.0, 10.5), (13.0, 15.0)]),
        p.label,
    ));
    l.text(place(
        "ort-grossstadt",
        4.0,
        24.0,
        &["city"],
        FONT_MEDIUM,
        by_zoom(&[(4.0, 11.0), (9.0, 15.0), (13.0, 19.0)]),
        p.label,
    ));
}

/// Ab dieser Zoomstufe zeigt die Karte auch Gebiete aus NOTAMs, die kein
/// Sperr- oder Beschränkungsgebiet melden.
pub const NOTAM_AREA_MIN_ZOOM: f64 = 7.0;
/// Ab dieser Zoomstufe zeigt die Karte den groben Kreis der Q-Zeile.
pub const NOTAM_CIRCLE_MIN_ZOOM: f64 = 8.0;
/// Ab dieser Zoomstufe zeigt die Karte die Punkte aus NOTAMs.
pub const NOTAM_POINT_MIN_ZOOM: f64 = 8.0;

/// Die Gebiete der NOTAMs (NTM-003), über den Lufträumen und unter der
/// Schrift. Eine Grenze aus dem Text oder den Navigationsdaten ist eine
/// gefüllte Fläche mit festem Rand; der grobe Kreis der Q-Zeile nur ein
/// gestrichelter Rand, denn er sagt nicht, wo das Gebiet endet. Was jetzt
/// wirkt, ist kräftig; was erst später wirkt oder nur für Instrumentenflüge
/// gilt, tritt zurück.
fn notam_area_layers(l: &mut Layers) {
    let color = json!([
        "case",
        ["==", ["get", "restricted"], true],
        NOTAM_RESTRICTED,
        NOTAM_OTHER
    ]);
    let quiet = json!([
        "any",
        ["==", ["get", "active"], false],
        ["==", ["get", "ifr"], true]
    ]);
    let is = |shape: &str| json!(["==", ["get", "shape"], shape]);
    // In der Übersicht stehen nur Sperr- und Beschränkungsgebiete; alles
    // andere kommt erst beim Hineinzoomen dazu, sonst deckt es die Karte zu.
    let area = json!([
        "all",
        is("area"),
        [
            "any",
            ["==", ["get", "restricted"], true],
            [">=", ["zoom"], NOTAM_AREA_MIN_ZOOM]
        ]
    ]);
    l.push(json!({
        "id": "notam-flaeche", "type": "fill", "source": SOURCE_NOTAM,
        "filter": area.clone(),
        "paint": {
            "fill-color": color.clone(),
            "fill-opacity": ["case", quiet.clone(), 0.06, 0.2],
        },
    }));
    l.push(json!({
        "id": "notam-rand", "type": "line", "source": SOURCE_NOTAM,
        "filter": area,
        "paint": {
            "line-color": color.clone(),
            "line-width": by_zoom(&[(6.0, 1.5), (10.0, 2.5)]),
            "line-opacity": ["case", quiet.clone(), 0.5, 0.95],
        },
    }));
    l.push(json!({
        "id": "notam-kreis", "type": "line", "source": SOURCE_NOTAM,
        "minzoom": NOTAM_CIRCLE_MIN_ZOOM,
        "filter": is("circle"),
        "paint": {
            "line-color": color,
            "line-width": 1.5,
            "line-dasharray": [3, 3],
            "line-opacity": ["case", quiet, 0.4, 0.8],
        },
    }));
}

/// Die Punkte der NOTAMs (NTM-003), etwa ein gemeldetes Hindernis: ein
/// Ring über den Symbolen der Karte.
fn notam_point_layers(l: &mut Layers) {
    let p = l.palette;
    l.push(json!({
        "id": "notam-punkt", "type": "circle", "source": SOURCE_NOTAM,
        "minzoom": NOTAM_POINT_MIN_ZOOM,
        "filter": ["==", ["get", "shape"], "point"],
        "paint": {
            "circle-radius": by_zoom(&[(8.0, 4.0), (11.0, 7.0)]),
            "circle-color": NOTAM_OTHER,
            "circle-opacity": ["case", ["==", ["get", "active"], false], 0.35, 0.9],
            "circle-stroke-color": p.halo,
            "circle-stroke-width": 1.5,
        },
    }));
}

/// Die Wetterstationen (WX-007): eine Scheibe in der Farbe der
/// Flugkategorie unter dem Symbol des Flugplatzes. Eine veraltete Meldung
/// ist ein leerer grauer Ring: Ihre Kategorie gilt nicht mehr.
fn weather_layers(l: &mut Layers) {
    let p = l.palette;
    let stale = json!(["==", ["get", "stale"], true]);
    let color = json!([
        "case",
        stale.clone(),
        CATEGORY_UNKNOWN,
        [
            "match",
            ["get", "category"],
            "vfr",
            CATEGORY_VFR,
            "mvfr",
            CATEGORY_MVFR,
            "ifr",
            CATEGORY_IFR,
            "lifr",
            CATEGORY_LIFR,
            CATEGORY_UNKNOWN
        ],
    ]);
    l.push(json!({
        "id": "wetter-stationen", "type": "circle", "source": SOURCE_WEATHER,
        "paint": {
            "circle-radius": by_zoom(&[(5.0, 5.0), (8.0, 11.0), (11.0, 15.0)]),
            "circle-color": color.clone(),
            "circle-opacity": ["case", stale, 0.0, 0.85],
            "circle-stroke-color": ["case", ["==", ["get", "stale"], true], color, p.halo],
            "circle-stroke-width": 2,
        },
    }));
}

fn overlay_layers(l: &mut Layers) {
    let p = l.palette;
    // Die Route in Magenta, der üblichen Farbe der Kurslinie, mit hellem
    // Rand, damit sie sich von Lufträumen und Straßen abhebt. Legs, die
    // hinter dem Flugzeug liegen, treten zurück.
    let is = |kind: &str| json!(["==", ["get", "kind"], kind]);
    let round = json!({ "line-cap": "round", "line-join": "round" });
    // Die Hervorhebung einer angetippten Zeile (PLN-009): die Fläche eines
    // Luftraums leicht gefüllt mit kräftigem Rand, ein Leg als breite
    // Linie, ein Punkt als Ring. Sie liegt unter Route und Warnungen.
    l.push(json!({
        "id": "hervorhebung-flaeche", "type": "fill", "source": SOURCE_OVERLAY,
        "filter": is("focus-area"),
        "paint": { "fill-color": p.marker, "fill-opacity": 0.18 },
    }));
    l.push(json!({
        "id": "hervorhebung-rand", "type": "line", "source": SOURCE_OVERLAY,
        "filter": ["in", ["get", "kind"], ["literal", ["focus-area", "focus-line"]]],
        "layout": round,
        "paint": {
            "line-color": p.marker,
            "line-width": ["match", ["get", "kind"], "focus-line", 12, 4],
            "line-opacity": ["match", ["get", "kind"], "focus-line", 0.35, 0.95],
        },
    }));
    l.push(json!({
        "id": "hervorhebung-punkt", "type": "circle", "source": SOURCE_OVERLAY,
        "filter": is("focus-point"),
        "paint": {
            "circle-radius": 22, "circle-color": p.marker, "circle-opacity": 0.18,
            "circle-stroke-color": p.marker, "circle-stroke-width": 3,
        },
    }));
    // Die Grenze eines Luftraums, vor dem gewarnt wird: kräftig in der Farbe
    // der Stufe über der gewöhnlichen, entsättigten Zeichnung. Bestätigte
    // Warnungen treten zurück.
    l.push(json!({
        "id": "warnung-luftraum-rand", "type": "line", "source": SOURCE_OVERLAY,
        "filter": is("alert-airspace"), "layout": round,
        "paint": { "line-color": p.halo, "line-width": 9, "line-opacity": 0.7 },
    }));
    l.push(json!({
        "id": "warnung-luftraum", "type": "line", "source": SOURCE_OVERLAY,
        "filter": is("alert-airspace"), "layout": round,
        "paint": {
            "line-color": [
                "match", ["get", "level"],
                "warning", ALERT_WARNING,
                "caution", ALERT_CAUTION,
                ALERT_NOTICE,
            ],
            "line-width": ["match", ["get", "level"], "warning", 6, "caution", 5, 3.5],
            "line-opacity": ["case", ["==", ["get", "acknowledged"], true], 0.45, 1.0],
        },
    }));
    l.push(json!({
        "id": "route-rand", "type": "line", "source": SOURCE_OVERLAY,
        "filter": is("route"), "layout": round,
        "paint": { "line-color": p.halo, "line-width": 8, "line-opacity": 0.85 },
    }));
    l.push(json!({
        "id": "route", "type": "line", "source": SOURCE_OVERLAY,
        "filter": is("route"), "layout": round,
        "paint": {
            "line-color": p.route, "line-width": 4.5,
            "line-opacity": ["case", ["==", ["get", "passed"], true], 0.4, 1.0],
        },
    }));
    l.push(json!({
        "id": "gummiband", "type": "line", "source": SOURCE_DRAFT, "layout": round,
        "paint": { "line-color": p.route, "line-width": 3.5, "line-dasharray": [1.5, 1.5] },
    }));
    l.push(json!({
        "id": "route-wegpunkte", "type": "circle", "source": SOURCE_OVERLAY,
        "filter": is("route-waypoint"),
        "paint": {
            "circle-radius": ["case", ["==", ["get", "active"], true], 9, 6.5],
            "circle-color": p.halo,
            "circle-stroke-color": p.route, "circle-stroke-width": 3.5,
        },
    }));
    l.text(json!({
        "id": "route-namen", "type": "symbol", "source": SOURCE_OVERLAY,
        "filter": is("route-waypoint"),
        "layout": {
            "text-field": ["get", "name"], "text-font": [FONT_MEDIUM], "text-size": 16,
            "text-anchor": "bottom", "text-offset": [0, -0.9],
            // Der Name eines Wegpunkts der Route geht vor anderer Schrift.
            "symbol-sort-key": 0, "text-allow-overlap": true,
        },
        "paint": { "text-color": p.route, "text-halo-color": p.halo, "text-halo-width": 2.2 },
    }));
    l.push(json!({
        "id": "marke", "type": "circle", "source": SOURCE_OVERLAY,
        "filter": ["==", ["get", "kind"], "inspected"],
        "paint": {
            "circle-radius": 9, "circle-color": p.marker, "circle-opacity": 0.25,
            "circle-stroke-color": p.marker, "circle-stroke-width": 2.5,
        },
    }));
    // Letzte bekannte Position: ein leerer grauer Ring. Er darf nie wie das
    // Flugzeugsymbol aussehen, denn dort ist das Flugzeug nicht mehr sicher.
    l.push(json!({
        "id": "letzte-position", "type": "circle", "source": SOURCE_OVERLAY,
        "filter": ["==", ["get", "kind"], "last-known"],
        "paint": {
            "circle-radius": 12, "circle-color": p.label_minor, "circle-opacity": 0.12,
            "circle-stroke-color": p.label_minor, "circle-stroke-width": 3,
        },
    }));
    // Der Verkehr (TRF-007): das Symbol in Flugrichtung, darunter die
    // relative Höhe. Ziele am Boden treten zurück; nennt der Empfänger eine
    // Warnstufe, trägt das Ziel deren Farbe.
    let alarm_color = json!([
        "match",
        ["get", "alarm"],
        3,
        ALERT_WARNING,
        2,
        ALERT_WARNING,
        1,
        ALERT_CAUTION,
        p.label,
    ]);
    l.push(json!({
        "id": "verkehr", "type": "symbol", "source": SOURCE_OVERLAY,
        "filter": is("traffic"),
        "layout": {
            "icon-image": ["case", ["==", ["get", "has_track"], true], ICON_TRAFFIC, ICON_TRAFFIC_NO_TRACK],
            "icon-rotate": ["get", "track"],
            "icon-rotation-alignment": "map",
            "icon-allow-overlap": true,
            "icon-ignore-placement": true,
        },
        "paint": {
            "icon-opacity": ["case", ["==", ["get", "on_ground"], true], 0.45, 1.0],
        },
    }));
    l.text(json!({
        "id": "verkehr-hoehe", "type": "symbol", "source": SOURCE_OVERLAY,
        "filter": ["all", is("traffic"), ["!=", ["get", "height"], ""]],
        "layout": {
            "text-field": ["get", "height"], "text-font": [FONT_MEDIUM], "text-size": 14,
            "text-anchor": "top", "text-offset": [0, 0.9],
            "text-allow-overlap": true, "text-ignore-placement": true,
        },
        "paint": {
            "text-color": alarm_color, "text-halo-color": p.halo, "text-halo-width": 2,
            "text-opacity": ["case", ["==", ["get", "on_ground"], true], 0.45, 1.0],
        },
    }));
    l.text(json!({
        "id": "verkehr-name", "type": "symbol", "source": SOURCE_OVERLAY,
        "filter": ["all", is("traffic"), ["!=", ["get", "name"], ""]],
        "minzoom": 9,
        "layout": {
            "text-field": ["get", "name"], "text-font": [FONT_REGULAR], "text-size": 12,
            "text-anchor": "bottom", "text-offset": [0, -0.9],
            "text-optional": true,
        },
        "paint": { "text-color": p.label, "text-halo-color": p.halo, "text-halo-width": 2 },
    }));
    l.push(json!({
        "id": "flugzeug", "type": "symbol", "source": SOURCE_OVERLAY,
        "filter": ["==", ["get", "kind"], "ownship"],
        "layout": {
            "icon-image": ["case", ["==", ["get", "has_track"], true], ICON_OWNSHIP, ICON_OWNSHIP_NO_TRACK],
            "icon-rotate": ["get", "track"],
            // Der Kurs ist eine Richtung in der Karte, nicht auf dem Bildschirm.
            "icon-rotation-alignment": "map",
            "icon-allow-overlap": true,
            "icon-ignore-placement": true,
        },
    }));
}

/// Zu welcher Ebene (UX-004) eine Schicht des Stils gehört; `None` für
/// alles, was sich nicht wegnehmen lässt: Basiskarte, Flugplätze, Route,
/// das eigene Flugzeug und die Grenze eines Luftraums, vor dem gewarnt wird.
#[must_use]
pub fn layer_of(style_layer: &Value) -> Option<Layer> {
    let text = |key: &str| style_layer.get(key).and_then(Value::as_str);
    let id = text("id")?;
    match text("source") {
        Some(SOURCE_RELIEF) => Some(Layer::Terrain),
        Some(SOURCE_NOTAM) => Some(Layer::Notam),
        Some(SOURCE_WEATHER) => Some(Layer::Metar),
        Some(SOURCE_AERO) if text("source-layer") == Some(map_layers::AIRSPACES) => {
            Some(Layer::Airspaces)
        }
        Some(SOURCE_OVERLAY) if id.starts_with("verkehr") => Some(Layer::Traffic),
        _ => None,
    }
}

/// Die Schichten des Stils, die zu einer Ebene gehören, mit ihrem Namen.
#[must_use]
pub fn switchable_layers(style: &Value) -> Vec<(String, Layer)> {
    style
        .get("layers")
        .and_then(Value::as_array)
        .map(|layers| {
            layers
                .iter()
                .filter_map(|layer| {
                    let id = layer.get("id")?.as_str()?;
                    Some((id.to_owned(), layer_of(layer)?))
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Nimmt die Schichten der Ebenen `hidden` von der Karte: Sie bleiben im
/// Stil und sind unsichtbar, damit die Oberfläche sie ohne neuen Stil
/// wieder zeigen kann.
pub fn hide_layers(style: &mut Value, hidden: &[Layer]) {
    let Some(layers) = style.get_mut("layers").and_then(Value::as_array_mut) else {
        return;
    };
    for layer in layers {
        if !layer_of(layer).is_some_and(|group| hidden.contains(&group)) {
            continue;
        }
        let Some(object) = layer.as_object_mut() else {
            continue;
        };
        let layout = object
            .entry("layout")
            .or_insert_with(|| Value::Object(serde_json::Map::new()));
        if let Some(layout) = layout.as_object_mut() {
            layout.insert("visibility".to_owned(), Value::from("none"));
        }
    }
}

/// Baut den Stil für MapLibre als JSON.
#[must_use]
pub fn map_style(inputs: &StyleInputs) -> Value {
    let palette = match inputs.theme {
        Theme::Day => &DAY,
        Theme::Night => &NIGHT,
    };
    let pmtiles = |path: &Path| format!("pmtiles://{}", file_url(path));

    let mut sources = serde_json::Map::new();
    if let Some(path) = &inputs.base_map {
        sources.insert(
            SOURCE_BASE.to_owned(),
            json!({ "type": "vector", "url": pmtiles(path) }),
        );
    }
    if let Some(path) = &inputs.aero_layer {
        sources.insert(
            SOURCE_AERO.to_owned(),
            json!({ "type": "vector", "url": pmtiles(path) }),
        );
    }
    if let Some(path) = &inputs.relief {
        sources.insert(
            SOURCE_RELIEF.to_owned(),
            json!({
                "type": "raster-dem", "url": pmtiles(path),
                "encoding": "terrarium", "tileSize": 256,
            }),
        );
    }
    for source in [SOURCE_OVERLAY, SOURCE_DRAFT, SOURCE_WEATHER, SOURCE_NOTAM] {
        sources.insert(
            source.to_owned(),
            json!({ "type": "geojson", "data": { "type": "FeatureCollection", "features": [] } }),
        );
    }

    let mut l = Layers {
        palette,
        with_text: inputs.glyphs_dir.is_some(),
        layers: vec![json!({
            "id": "land", "type": "background",
            "paint": { "background-color": palette.land },
        })],
    };
    let (base, aero) = (inputs.base_map.is_some(), inputs.aero_layer.is_some());
    if base {
        base_layers(&mut l);
    }
    if inputs.relief.is_some() {
        relief_layer(&mut l);
    }
    if base {
        water_and_line_layers(&mut l);
    }
    // Über dieser Schicht fügt die Oberfläche das Niederschlagsradar ein.
    // Sie selbst zeichnet nichts.
    l.push(json!({
        "id": LAYER_RADAR_ANCHOR, "type": "background",
        "paint": { "background-color": palette.land, "background-opacity": 0 },
    }));
    if aero {
        airspace_layers(&mut l);
    }
    notam_area_layers(&mut l);
    if base {
        base_label_layers(&mut l);
    }
    weather_layers(&mut l);
    if aero {
        aero_point_layers(&mut l);
    }
    notam_point_layers(&mut l);
    overlay_layers(&mut l);

    let mut style = json!({
        "version": 8,
        "name": match inputs.theme {
            Theme::Day => "OpenFlightDeck Tag",
            Theme::Night => "OpenFlightDeck Nacht",
        },
        "sources": sources,
        "layers": l.layers,
    });
    if let (Some(directory), Some(style)) = (&inputs.glyphs_dir, style.as_object_mut()) {
        style.insert(
            "glyphs".to_owned(),
            json!(format!(
                "{}/{{fontstack}}/{{range}}.pbf",
                file_url(directory)
            )),
        );
    }
    style
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::file_url;

    /// MAP-006: Pfade werden zu Adressen, die MapLibre als lokale Datei
    /// liest, auch mit Leerzeichen und Umlauten.
    #[test]
    fn map_006_paths_become_file_urls() {
        assert_eq!(
            file_url(Path::new(
                "/var/mobile/Library/Pakete/karte-de-2026-11-28.1/germany.pmtiles"
            )),
            "file:///var/mobile/Library/Pakete/karte-de-2026-11-28.1/germany.pmtiles"
        );
        assert_eq!(
            file_url(Path::new("/Users/x/Application Support/Bär#1/a?b.pmtiles")),
            "file:///Users/x/Application%20Support/B%C3%A4r%231/a%3Fb.pmtiles"
        );
    }
}
