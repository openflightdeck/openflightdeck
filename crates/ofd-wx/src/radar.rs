//! Das Niederschlagsradar des Deutschen Wetterdienstes als Kartenebene.
//!
//! Der DWD stellt das Radarkomposit über seinen Kartendienst (WMS) frei
//! bereit, alle fünf Minuten ein Bild mit einem Kilometer Auflösung
//! (Produkt RV, Niederschlag in mm/h). Die Ebene `dwd:Niederschlagsradar`
//! enthält neben den gemessenen Bildern eine Vorhersage für die nächsten
//! zwei Stunden. Diese Crate fragt deshalb immer ein Bild mit ausdrücklicher
//! Zeit ab, das alt genug ist, um gemessen zu sein, und kennt damit die
//! Zeit des Bildes, die neben der Karte stehen muss.
//!
//! Stand der Angaben: Abfrage der Fähigkeiten des Dienstes am 1.12.2026.
//! Nutzung nach <https://www.dwd.de/copyright> mit Quellenangabe.

use crate::time::UnixTime;

/// Adresse des Kartendienstes.
pub const DWD_WMS_ENDPOINT: &str = "https://maps.dwd.de/geoserver/dwd/wms";

/// Name der Ebene: Radarkomposit RV, 1 km, alle 5 Minuten, mm/h.
pub const DWD_RADAR_LAYER: &str = "dwd:Niederschlagsradar";

/// Die Quellenangabe, die mit dem Radarbild sichtbar sein muss.
pub const DWD_ATTRIBUTION: &str = "Quelle: Deutscher Wetterdienst";

/// Abstand der Bilder in Sekunden.
pub const FRAME_INTERVAL_S: i64 = 300;

/// So viele Sekunden muss ein Bild zurückliegen, damit es abgefragt wird.
/// Am 1.12.2026 stand das gemessene Bild gut sechs Minuten nach seiner
/// Zeit bereit; mit zehn Minuten ist das abgefragte Bild im Regelfall
/// gemessen und keine Vorhersage.
pub const FRAME_DELAY_S: i64 = 600;

/// Kantenlänge einer Kachel in Pixeln. Größere Kacheln heißen weniger
/// Anfragen an den Dienst.
pub const TILE_SIZE_PX: u16 = 512;

/// Feinste Zoomstufe, in der Kacheln geholt werden; darüber wird
/// vergrößert. Das Bild hat einen Kilometer Auflösung.
pub const MAX_ZOOM: u8 = 9;

/// Das Gebiet, für das Kacheln geholt werden, als West, Süd, Ost, Nord in
/// Grad. Großzügig um das Komposit gelegt; außerhalb gibt es kein Bild.
pub const BOUNDS_DEG: [f64; 4] = [1.0, 45.0, 19.0, 56.5];

/// Die Zeit des Bildes, das zum Zeitpunkt `now` abgefragt wird: der letzte
/// Fünf-Minuten-Schritt, der mindestens [`FRAME_DELAY_S`] zurückliegt.
#[must_use]
pub fn frame_at(now: UnixTime) -> UnixTime {
    let delayed = now.as_seconds().saturating_sub(FRAME_DELAY_S);
    UnixTime::from_seconds(delayed.div_euclid(FRAME_INTERVAL_S) * FRAME_INTERVAL_S)
}

/// Die Zeit eines Bildes in der Schreibweise des Dienstes, etwa
/// `2026-12-01T07:15:00.000Z`.
#[must_use]
pub fn wms_time(frame: UnixTime) -> String {
    let civil = frame.civil();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.000Z",
        civil.year, civil.month, civil.day, civil.hour, civil.minute, civil.second
    )
}

/// Die Adresse der Kacheln für das Bild `frame`, mit dem Platzhalter
/// `{bbox-epsg-3857}` für den Ausschnitt, wie `MapLibre` ihn ersetzt.
#[must_use]
pub fn tile_url_template(frame: UnixTime) -> String {
    format!(
        "{DWD_WMS_ENDPOINT}?service=WMS&version=1.3.0&request=GetMap&layers={DWD_RADAR_LAYER}\
         &styles=&format=image/png&transparent=true&crs=EPSG:3857\
         &width={TILE_SIZE_PX}&height={TILE_SIZE_PX}&bbox={{bbox-epsg-3857}}&time={}",
        wms_time(frame)
    )
}

#[cfg(test)]
mod tests {
    use super::{frame_at, tile_url_template, wms_time};
    use crate::time::UnixTime;

    fn at(hour: u8, minute: u8) -> UnixTime {
        UnixTime::from_civil(2026, 12, 1, hour, minute).unwrap()
    }

    /// WX-011: Abgefragt wird das letzte Bild, das mindestens zehn Minuten
    /// alt ist, auf fünf Minuten genau; die Zeit des Bildes steht in der
    /// Adresse.
    #[test]
    fn wx_011_radar_frame_is_explicit_and_old_enough_to_be_measured() {
        assert_eq!(frame_at(at(7, 26)), at(7, 15));
        assert_eq!(frame_at(at(7, 25)), at(7, 15));
        assert_eq!(frame_at(at(7, 24)), at(7, 10));
        assert_eq!(frame_at(at(7, 24).plus_seconds(59)), at(7, 10));
        assert_eq!(wms_time(at(7, 15)), "2026-12-01T07:15:00.000Z");
        // Über Mitternacht: 00:03 minus zehn Minuten ist 23:50 am Vortag.
        assert_eq!(wms_time(frame_at(at(0, 3))), "2026-11-30T23:50:00.000Z");

        assert_eq!(
            tile_url_template(at(7, 15)),
            "https://maps.dwd.de/geoserver/dwd/wms?service=WMS&version=1.3.0&request=GetMap\
             &layers=dwd:Niederschlagsradar&styles=&format=image/png&transparent=true\
             &crs=EPSG:3857&width=512&height=512&bbox={bbox-epsg-3857}\
             &time=2026-12-01T07:15:00.000Z"
        );
    }
}
