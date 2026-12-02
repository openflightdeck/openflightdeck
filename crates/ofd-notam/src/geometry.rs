//! Geometrie aus dem Text eines NOTAM.
//!
//! Die Q-Zeile nennt einen Mittelpunkt auf die Bogenminute und einen Radius
//! in ganzen Seemeilen. Genauer steht es oft im Text: ein Kreis („0.6NM
//! RADIUS CENTERED ON 512351N 0064348E“), ein Vieleck aus Koordinaten oder
//! die Standorte einzelner Hindernisse („PSN 530244N 0085135E“).
//!
//! Der Leser nimmt nur, was eindeutig ist: genau einen Radius mit genau
//! einer Koordinate als Kreis, eine Kette von mindestens drei Koordinaten
//! als Vieleck, sonst die Koordinaten als einzelne Punkte. Einen Radius
//! neben mehreren Koordinaten deutet er nicht.

use ofd_geo::{GeoError, LatLon, Ring};
use ofd_units::{Distance, TrueCourse};

/// So viele Koordinaten liest [`coordinates`] höchstens aus einem Text.
pub const MAX_COORDINATES: usize = 200;

/// Größter Radius, den [`shape_from_text`] als Kreis annimmt.
pub const MAX_TEXT_RADIUS_NM: f64 = 100.0;

/// Ecken, mit denen ein Kreis für Karte und Abstand gezeichnet wird.
const CIRCLE_CORNERS: u16 = 48;

/// Eine Form auf der Karte.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// Ein Kreis.
    Circle {
        /// Mittelpunkt.
        center: LatLon,
        /// Radius.
        radius: Distance,
    },
    /// Ein Vieleck; die erste Ecke ist am Ende nicht wiederholt.
    Polygon(Vec<LatLon>),
    /// Einzelne Punkte, etwa Hindernisse.
    Points(Vec<LatLon>),
}

/// Eine Koordinate im Text mit ihrer Stelle.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextCoordinate {
    /// Die Position.
    pub position: LatLon,
    /// Erstes Byte der Koordinate im Text.
    pub start: usize,
    /// Byte nach dem letzten der Koordinate.
    pub end: usize,
}

/// Liest eine Koordinate der Q-Zeile: `5050N01051E`, Grad und Minuten.
#[must_use]
pub fn q_coordinate(text: &str) -> Option<LatLon> {
    let found = coordinates(text);
    match found.as_slice() {
        [only] if only.start == 0 && only.end == text.len() => Some(only.position),
        _ => None,
    }
}

/// Alle Koordinaten in einem Text, in der Reihenfolge ihres Auftretens.
///
/// Gelesen werden Breite und Länge in Grad und Minuten (`5021N 00625E`)
/// oder Grad, Minuten und Sekunden (`502105N 0062448E`), mit oder ohne
/// Nachkommastellen, mit oder ohne Leerraum dazwischen. Eine Zahl, an der
/// Buchstaben oder Ziffern kleben, ist keine Koordinate.
#[must_use]
pub fn coordinates(text: &str) -> Vec<TextCoordinate> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut index = 0;
    while index < bytes.len() && found.len() < MAX_COORDINATES {
        let at_word_start = index == 0
            || bytes
                .get(index - 1)
                .is_none_or(|previous| !previous.is_ascii_alphanumeric() && *previous != b'.');
        if at_word_start
            && bytes.get(index).is_some_and(u8::is_ascii_digit)
            && let Some((position, end)) = coordinate_at(bytes, index)
        {
            found.push(TextCoordinate {
                position,
                start: index,
                end,
            });
            index = end;
            continue;
        }
        index += 1;
    }
    found
}

/// Eine Zahl aus Grad, Minuten und vielleicht Sekunden, als Grad.
fn angle(bytes: &[u8], start: usize, degree_digits: usize) -> Option<(f64, usize)> {
    let mut end = start;
    while bytes.get(end).is_some_and(u8::is_ascii_digit) {
        end += 1;
    }
    let digits = bytes.get(start..end)?;
    let with_seconds = match digits.len().checked_sub(degree_digits)? {
        2 => false,
        4 => true,
        _ => return None,
    };
    let number = |from: usize, to: usize| -> Option<f64> {
        std::str::from_utf8(digits.get(from..to)?)
            .ok()?
            .parse::<f64>()
            .ok()
    };
    let degrees = number(0, degree_digits)?;
    let minutes = number(degree_digits, degree_digits + 2)?;
    let mut seconds = if with_seconds {
        number(degree_digits + 2, degree_digits + 4)?
    } else {
        0.0
    };
    let mut minute_fraction = 0.0;
    // Nachkommastellen gehören zur letzten Einheit.
    if bytes.get(end) == Some(&b'.') && bytes.get(end + 1).is_some_and(u8::is_ascii_digit) {
        let fraction_start = end + 1;
        let mut fraction_end = fraction_start;
        while bytes.get(fraction_end).is_some_and(u8::is_ascii_digit) {
            fraction_end += 1;
        }
        let fraction: f64 = std::str::from_utf8(bytes.get(end..fraction_end)?)
            .ok()
            .and_then(|text| format!("0{text}").parse().ok())?;
        if with_seconds {
            seconds += fraction;
        } else {
            minute_fraction = fraction;
        }
        end = fraction_end;
    }
    if minutes >= 60.0 || seconds >= 60.0 {
        return None;
    }
    Some((
        degrees + (minutes + minute_fraction) / 60.0 + seconds / 3600.0,
        end,
    ))
}

fn coordinate_at(bytes: &[u8], start: usize) -> Option<(LatLon, usize)> {
    let (lat, after_lat) = angle(bytes, start, 2)?;
    let lat = match bytes.get(after_lat)? {
        b'N' => lat,
        b'S' => -lat,
        _ => return None,
    };
    let mut lon_start = after_lat + 1;
    let mut skipped = 0;
    while bytes.get(lon_start).is_some_and(u8::is_ascii_whitespace) && skipped < 4 {
        lon_start += 1;
        skipped += 1;
    }
    let (lon, after_lon) = angle(bytes, lon_start, 3)?;
    let lon = match bytes.get(after_lon)? {
        b'E' => lon,
        b'W' => -lon,
        _ => return None,
    };
    let end = after_lon + 1;
    if bytes.get(end).is_some_and(u8::is_ascii_alphanumeric) {
        return None;
    }
    LatLon::new(lat, lon).ok().map(|position| (position, end))
}

/// Ein Radius im Text: die Zahl mit Einheit direkt vor oder nach dem Wort
/// `RADIUS`. Liefert alle Fundstellen, damit der Aufrufer Mehrdeutiges
/// erkennt.
fn radii(text: &str) -> Vec<Option<Distance>> {
    let upper = text.to_ascii_uppercase();
    let words: Vec<&str> = upper
        .split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')' | ';'))
        .filter(|word| !word.is_empty())
        .collect();
    let mut found = Vec::new();
    for (index, word) in words.iter().enumerate() {
        if word.trim_end_matches('.') != "RADIUS" {
            continue;
        }
        let before = || -> Option<Distance> {
            let previous = *words.get(index.checked_sub(1)?)?;
            length(previous).or_else(|| {
                // „2 NM RADIUS“: Zahl und Einheit als zwei Wörter.
                let number = *words.get(index.checked_sub(2)?)?;
                length(&format!("{number}{previous}"))
            })
        };
        let after = || -> Option<Distance> {
            let mut next = index + 1;
            if words.get(next).is_some_and(|word| *word == "OF") {
                next += 1;
            }
            let first = *words.get(next)?;
            length(first).or_else(|| {
                let unit = *words.get(next + 1)?;
                length(&format!("{first}{unit}"))
            })
        };
        found.push(before().or_else(after));
    }
    found
}

/// Eine Länge wie `0.6NM`, `500M` oder `2KM`.
fn length(word: &str) -> Option<Distance> {
    let word = word.trim_end_matches('.');
    let split = word.find(|c: char| !c.is_ascii_digit() && c != '.')?;
    let (number, unit) = word.split_at(split);
    if number.is_empty() || number.starts_with('.') || number.ends_with('.') {
        return None;
    }
    let value: f64 = number.parse().ok()?;
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    match unit {
        "NM" => Distance::from_nm(value).ok(),
        "KM" => Distance::from_km(value).ok(),
        "M" => Distance::from_m(value).ok(),
        _ => None,
    }
}

/// Die Form, die der Text eines NOTAM eindeutig nennt, oder `None`.
#[must_use]
pub fn shape_from_text(text: &str) -> Option<Shape> {
    let found = coordinates(text);
    if found.is_empty() {
        return None;
    }
    let points: Vec<LatLon> = found.iter().map(|coordinate| coordinate.position).collect();
    let radii = radii(text);
    if let ([center], [Some(radius)]) = (points.as_slice(), radii.as_slice())
        && radius.as_nm() <= MAX_TEXT_RADIUS_NM
    {
        return Some(Shape::Circle {
            center: *center,
            radius: *radius,
        });
    }
    if radii.is_empty() && is_chain(text, &found) {
        let mut corners = points.clone();
        if corners.len() > 1 && corners.first() == corners.last() {
            corners.pop();
        }
        if corners.len() >= 3 && Ring::polygon(&corners).is_ok() {
            return Some(Shape::Polygon(corners));
        }
    }
    Some(Shape::Points(points))
}

/// Ob die Koordinaten eine Kette bilden: mindestens drei, zwischen zwei
/// benachbarten nur Leerraum, Bindestriche und Kommas.
fn is_chain(text: &str, found: &[TextCoordinate]) -> bool {
    found.len() >= 3
        && found.windows(2).all(|pair| match pair {
            [first, second] => text.get(first.end..second.start).is_some_and(|between| {
                between
                    .chars()
                    .all(|c| c.is_whitespace() || matches!(c, '-' | ',' | ';'))
            }),
            _ => false,
        })
}

impl Shape {
    /// Der Umriss als geschlossene Folge von Ecken, für Karte und Abstand.
    /// Einzelne Punkte haben keinen Umriss.
    pub fn outline(&self) -> Result<Vec<LatLon>, GeoError> {
        match self {
            Self::Circle { center, radius } => circle_outline(*center, *radius),
            Self::Polygon(corners) => Ok(corners.clone()),
            Self::Points(_) => Ok(Vec::new()),
        }
    }

    /// Die Punkte, die die Form ausmachen: Mittelpunkt, Ecken oder Punkte.
    #[must_use]
    pub fn anchor(&self) -> Option<LatLon> {
        match self {
            Self::Circle { center, .. } => Some(*center),
            Self::Polygon(points) | Self::Points(points) => centroid(points),
        }
    }

    /// Abstand von `point` zur Form in Seemeilen; null, wenn der Punkt
    /// darin liegt.
    ///
    /// Gerechnet wird in einer Ebene um den Punkt. Für Abstände bis etwa
    /// 100 NM liegt der Fehler weit unter einer Seemeile; das reicht, um
    /// NOTAMs entlang einer Route auszuwählen, und für nichts Genaueres.
    #[must_use]
    pub fn distance_nm(&self, point: LatLon) -> f64 {
        match self {
            Self::Circle { center, radius } => {
                (planar_distance(point, *center) - radius.as_nm()).max(0.0)
            }
            Self::Points(points) => points
                .iter()
                .map(|other| planar_distance(point, *other))
                .fold(f64::INFINITY, f64::min),
            Self::Polygon(corners) => polygon_distance(point, corners),
        }
    }
}

fn centroid(points: &[LatLon]) -> Option<LatLon> {
    if points.is_empty() {
        return None;
    }
    let count = points.len() as f64;
    let lat = points.iter().map(|point| point.lat()).sum::<f64>() / count;
    let lon = points.iter().map(|point| point.lon()).sum::<f64>() / count;
    LatLon::new(lat, lon).ok()
}

fn circle_outline(center: LatLon, radius: Distance) -> Result<Vec<LatLon>, GeoError> {
    let mut corners = Vec::with_capacity(usize::from(CIRCLE_CORNERS));
    for index in 0..CIRCLE_CORNERS {
        let azimuth = 360.0 * f64::from(index) / f64::from(CIRCLE_CORNERS);
        corners.push(ofd_geo::direct(
            center,
            TrueCourse::from_degrees(azimuth)?,
            radius,
        )?);
    }
    Ok(corners)
}

/// Lage von `other` relativ zu `origin` in Seemeilen nach Ost und Nord.
fn local(origin: LatLon, other: LatLon) -> (f64, f64) {
    let mut east = other.lon() - origin.lon();
    if east > 180.0 {
        east -= 360.0;
    } else if east < -180.0 {
        east += 360.0;
    }
    let scale = origin.lat().to_radians().cos();
    (east * 60.0 * scale, (other.lat() - origin.lat()) * 60.0)
}

fn planar_distance(origin: LatLon, other: LatLon) -> f64 {
    let (x, y) = local(origin, other);
    x.hypot(y)
}

fn polygon_distance(point: LatLon, corners: &[LatLon]) -> f64 {
    let flat: Vec<(f64, f64)> = corners.iter().map(|corner| local(point, *corner)).collect();
    let Some(last) = flat.last().copied() else {
        return f64::INFINITY;
    };
    let mut inside = false;
    let mut nearest = f64::INFINITY;
    let mut previous = last;
    for &current in &flat {
        nearest = nearest.min(segment_distance(previous, current));
        // Strahl vom Ursprung nach Osten: Kreuzt er die Kante?
        let (x1, y1) = previous;
        let (x2, y2) = current;
        if (y1 > 0.0) != (y2 > 0.0) {
            let crossing = x1 + (0.0 - y1) / (y2 - y1) * (x2 - x1);
            if crossing > 0.0 {
                inside = !inside;
            }
        }
        previous = current;
    }
    if inside { 0.0 } else { nearest }
}

/// Abstand des Ursprungs zur Strecke von `a` nach `b`.
fn segment_distance(a: (f64, f64), b: (f64, f64)) -> f64 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let length_squared = dx * dx + dy * dy;
    if length_squared <= f64::EPSILON {
        return a.0.hypot(a.1);
    }
    let along = (-(a.0 * dx + a.1 * dy) / length_squared).clamp(0.0, 1.0);
    (a.0 + along * dx).hypot(a.1 + along * dy)
}

/// Die Kennungen deutscher Beschränkungs- und Gefahrengebiete im Text, in
/// der Schreibweise der Karten: `ED-R95B`, `ED-D41A`.
///
/// NOTAMs schreiben `EDR95B`, `ED-R 95B` oder `EDR 95 B`; gelesen wird die
/// Zahl mit einem Buchstaben, wenn er direkt an der Zahl steht. Die Kennung
/// eines Flugplatzes wie `EDDF` ist keine.
#[must_use]
pub fn area_designators(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found: Vec<String> = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        let at_word_start = index == 0
            || bytes
                .get(index - 1)
                .is_none_or(|b| !b.is_ascii_alphanumeric());
        if at_word_start && let Some((name, end)) = designator_at(bytes, index) {
            if !found.contains(&name) {
                found.push(name);
            }
            index = end;
            continue;
        }
        index += 1;
    }
    found
}

fn designator_at(bytes: &[u8], start: usize) -> Option<(String, usize)> {
    let rest = bytes.get(start..)?;
    let (kind, mut index) = match rest {
        [b'E', b'D', b'-', kind @ (b'R' | b'D'), ..] => (*kind, start + 4),
        [b'E', b'D', kind @ (b'R' | b'D'), ..] => (*kind, start + 3),
        _ => return None,
    };
    // Zwischen Kürzel und Zahl darf ein Leerzeichen oder Bindestrich stehen.
    if matches!(bytes.get(index), Some(b' ' | b'-')) {
        index += 1;
    }
    let digits_start = index;
    while bytes.get(index).is_some_and(u8::is_ascii_digit) {
        index += 1;
    }
    let digits = bytes.get(digits_start..index)?;
    if digits.is_empty() || digits.len() > 4 {
        return None;
    }
    let mut name = format!(
        "ED-{}{}",
        char::from(kind),
        std::str::from_utf8(digits).ok()?
    );
    if let Some(letter) = bytes.get(index).filter(|b| b.is_ascii_uppercase()) {
        if bytes.get(index + 1).is_some_and(u8::is_ascii_alphanumeric) {
            // An der Zahl klebt ein Wort: keine Kennung.
            return None;
        }
        name.push(char::from(*letter));
        index += 1;
    }
    Some((name, index))
}

#[cfg(test)]
mod tests {
    use ofd_geo::LatLon;

    use super::{Shape, area_designators, coordinates, q_coordinate, shape_from_text};

    fn close(position: LatLon, lat: f64, lon: f64) -> bool {
        (position.lat() - lat).abs() < 1e-6 && (position.lon() - lon).abs() < 1e-6
    }

    /// NTM-001: Die Koordinate der Q-Zeile in Grad und Minuten.
    #[test]
    fn ntm_001_q_coordinate() {
        let position = q_coordinate("5050N01051E").unwrap();
        assert!(close(position, 50.0 + 50.0 / 60.0, 10.0 + 51.0 / 60.0));
        let west = q_coordinate("3253N09702W").unwrap();
        assert!(close(west, 32.0 + 53.0 / 60.0, -(97.0 + 2.0 / 60.0)));
        for bad in [
            "",
            "5050N",
            "5050N01051",
            "5060N01051E",
            "9100N01051E",
            "X5050N01051E",
        ] {
            assert_eq!(q_coordinate(bad), None, "{bad}");
        }
    }

    /// NTM-001: Koordinaten mit Sekunden, mit Nachkommastellen, über einen
    /// Zeilenumbruch; Zahlen, an denen etwas klebt, sind keine.
    #[test]
    fn ntm_001_coordinates_in_text() {
        let text = "CRANE PSN 530244N 0085135E. ELEV 232FT. SECOND AT 503856N\n0064011E, \
                    THIRD 5021.5N 00625.25E AND 484644.5N0091045.25E";
        let found = coordinates(text);
        assert_eq!(found.len(), 4);
        assert!(close(
            found[0].position,
            53.0 + 2.0 / 60.0 + 44.0 / 3600.0,
            8.0 + 51.0 / 60.0 + 35.0 / 3600.0
        ));
        assert_eq!(&text[found[0].start..found[0].end], "530244N 0085135E");
        assert!(close(
            found[1].position,
            50.0 + 38.0 / 60.0 + 56.0 / 3600.0,
            6.0 + 40.0 / 60.0 + 11.0 / 3600.0
        ));
        assert!(close(
            found[2].position,
            50.0 + 21.5 / 60.0,
            6.0 + 25.25 / 60.0
        ));
        assert!(close(
            found[3].position,
            48.0 + 46.0 / 60.0 + 44.5 / 3600.0,
            9.0 + 10.0 / 60.0 + 45.25 / 3600.0
        ));
        for none in [
            "RWY 08 CLSD 2612040500",
            "A530244N 0085135E",
            "530244N 0085135EX",
            "530244N 085135E",
            "53024N 0085135E",
            "536044N 0085135E",
            "530244N      0085135E",
            "1.530244N 0085135E",
        ] {
            assert!(coordinates(none).is_empty(), "{none}");
        }
    }

    /// NTM-003: Ein Radius mit genau einer Koordinate ist ein Kreis.
    #[test]
    fn ntm_003_circle_from_text() {
        let circle = |text: &str| match shape_from_text(text) {
            Some(Shape::Circle { center, radius }) => (center, radius.as_nm()),
            other => panic!("kein Kreis: {other:?}"),
        };
        let (center, radius) = circle(
            "UAS OPS 0.6NM RADIUS CENTERED ON 512351N 0064348E, DUISBURG (6.9NM\nN \
             DUESSELDORF DVOR/DME DUS).",
        );
        assert!((radius - 0.6).abs() < 1e-9);
        assert!(close(
            center,
            51.0 + 23.0 / 60.0 + 51.0 / 3600.0,
            6.0 + 43.0 / 60.0 + 48.0 / 3600.0
        ));
        assert!((circle("PJE 2 NM RADIUS CENTERED ON 484644N 0091045E").1 - 2.0).abs() < 1e-9);
        assert!(
            (circle("AREA WI RADIUS OF 5KM AROUND 484644N 0091045E").1 - 2.699_784).abs() < 1e-5
        );
        assert!((circle("RADIUS 500M AROUND 484644N 0091045E.").1 - 0.269_978).abs() < 1e-5);
    }

    /// NTM-003: Eine Kette von Koordinaten ist ein Vieleck; die wiederholte
    /// erste Ecke fällt weg.
    #[test]
    fn ntm_003_polygon_from_text() {
        let text = "UAS OPS WI FLW AREA:\n543000N 0094400E - 543000N 0094900E - 542400N \
                    0094900E - \n542400N 0094400E - 543000N 0094400E, ECKERNFOERDE";
        match shape_from_text(text) {
            Some(Shape::Polygon(corners)) => {
                assert_eq!(corners.len(), 4);
                assert!(close(corners[0], 54.5, 9.0 + 44.0 / 60.0));
                assert!(close(corners[2], 54.4, 9.0 + 49.0 / 60.0));
            }
            other => panic!("kein Vieleck: {other:?}"),
        }
    }

    /// NTM-003: Was nicht eindeutig ist, bleibt eine Liste von Punkten.
    #[test]
    fn ntm_003_points_when_ambiguous() {
        let points = |text: &str| match shape_from_text(text) {
            Some(Shape::Points(points)) => points.len(),
            other => panic!("keine Punkte: {other:?}"),
        };
        // Kräne: Koordinaten mit Text dazwischen.
        assert_eq!(
            points(
                "CRANE 1: PSN 511812N 0122547E, ELEV 643FT/158FT AGL, JIB 45M.\nCRANE 2: PSN \
                 511814N 0122549E, ELEV 610FT/125FT AGL. CRANE 3 PSN 511815N 0122550E."
            ),
            3
        );
        // Ein Radius, aber zwei Koordinaten.
        assert_eq!(
            points("2NM RADIUS CENTERED ON 484644N 0091045E AND 484700N 0091100E"),
            2
        );
        // Zwei Radien.
        assert_eq!(
            points("1NM RADIUS AND 3NM RADIUS CENTERED ON 484644N 0091045E"),
            1
        );
        // Ein Radius ohne lesbare Zahl.
        assert_eq!(points("RADIUS CENTERED ON 484644N 0091045E"), 1);
        // Ein Radius, größer als ein Text ihn sinnvoll nennt.
        assert_eq!(points("500NM RADIUS CENTERED ON 484644N 0091045E"), 1);
        // Zwei Koordinaten in einer Kette sind kein Vieleck.
        assert_eq!(points("LINE 484644N 0091045E - 484700N 0091100E"), 2);
        assert_eq!(shape_from_text("AD CLSD."), None);
    }

    /// NTM-003: Der Abstand zu Kreis, Vieleck und Punkten.
    #[test]
    fn ntm_003_distance_to_shapes() {
        let center = LatLon::new(50.0, 10.0).unwrap();
        let circle = shape_from_text("2NM RADIUS CENTERED ON 500000N 0100000E").unwrap();
        assert!(circle.distance_nm(center).abs() < 1e-9);
        // 6 Bogenminuten nördlich sind 6 NM; minus 2 NM Radius.
        let north = LatLon::new(50.1, 10.0).unwrap();
        assert!((circle.distance_nm(north) - 4.0).abs() < 0.01);
        assert!(circle.distance_nm(LatLon::new(50.02, 10.0).unwrap()).abs() < 1e-9);
        assert_eq!(circle.outline().unwrap().len(), 48);

        let square = Shape::Polygon(vec![
            LatLon::new(50.0, 10.0).unwrap(),
            LatLon::new(50.0, 10.2).unwrap(),
            LatLon::new(50.2, 10.2).unwrap(),
            LatLon::new(50.2, 10.0).unwrap(),
        ]);
        assert!(square.distance_nm(LatLon::new(50.1, 10.1).unwrap()).abs() < 1e-9);
        // 0,1 Grad südlich der Südkante: 6 NM.
        assert!((square.distance_nm(LatLon::new(49.9, 10.1).unwrap()) - 6.0).abs() < 0.01);
        // Diagonal vor der Ecke: 6 NM nach Norden, 0,1 Grad Länge nach Osten.
        let corner = square.distance_nm(LatLon::new(49.9, 9.9).unwrap());
        let east = 0.1 * 60.0 * 49.9_f64.to_radians().cos();
        assert!((corner - east.hypot(6.0)).abs() < 0.01);

        let points = Shape::Points(vec![north, center]);
        assert!((points.distance_nm(LatLon::new(50.05, 10.0).unwrap()) - 3.0).abs() < 0.01);
        assert!(points.outline().unwrap().is_empty());
        assert!(close(points.anchor().unwrap(), 50.05, 10.0));
    }

    /// ARS-001: Kennungen von Beschränkungs- und Gefahrengebieten in den
    /// Schreibweisen der NOTAMs.
    #[test]
    fn ars_001_area_designators() {
        assert_eq!(
            area_designators("RESTRICTED AREA EDR95B (OHRDRUF B) ADDN ACTIVE."),
            ["ED-R95B"]
        );
        assert_eq!(
            area_designators("DURING ACTIVITY OF NLFS (EDR 150) CROSS NY246"),
            ["ED-R150"]
        );
        assert_eq!(
            area_designators("ED-R 201D AND ED-R202E ACTIVE, ALSO EDD41A, ED-D 44. ED-R201D"),
            ["ED-R201D", "ED-R202E", "ED-D41A", "ED-D44"]
        );
        assert_eq!(area_designators("EDR132B HEUBERG ACTIVE."), ["ED-R132B"]);
        for none in [
            "A) EDDF B) 2610121308",
            "EDDK EDRZ EDDS",
            "TEDR95",
            "EDR ACTIVE",
            "EDR95BRAVO",
            "EDR12345",
        ] {
            assert!(area_designators(none).is_empty(), "{none}");
        }
    }
}
