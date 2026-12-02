//! Höhenwind aus einer Modellvorhersage (WX-004).
//!
//! Gelesen wird die Antwort der Vorhersage-Schnittstelle von Open-Meteo:
//! für einen oder mehrere Orte stündliche Werte auf Druckflächen, je Fläche
//! Windgeschwindigkeit, Windrichtung und geopotentielle Höhe, dazu der Wind
//! in 10 m über Grund und die Höhe des Geländes im Modell. Die Daten
//! stammen aus dem Modell, das der Abruf nennt (hier ICON des Deutschen
//! Wetterdienstes).
//!
//! # Was gerechnet wird
//!
//! [`WindColumn::wind_at`] nennt den Wind über einem Ort in einer Höhe zu
//! einem Zeitpunkt:
//!
//! - **Höhe:** Zwischen zwei Druckflächen wird über ihre geopotentielle
//!   Höhe geradlinig eingeschaltet, getrennt für die Ost- und die
//!   Nordkomponente des Winds. Unter der tiefsten Fläche über Grund gilt
//!   bis zum Boden der Wind in 10 m über Grund als unterer Stützpunkt.
//!   Flächen, die im Modell unter dem Gelände liegen, zählen nicht. Über
//!   der höchsten geladenen Fläche gibt es keinen Wind: Es wird nicht nach
//!   oben fortgeschrieben.
//! - **Zeit:** Zwischen zwei vollen Stunden wird geradlinig eingeschaltet.
//!   Außerhalb des geladenen Zeitraums gibt es keinen Wind.
//!
//! Die Höhe ist die Höhe über dem Meer. Die geopotentielle Höhe weicht in
//! den Höhen, um die es hier geht, um weniger als 0,2 % von der
//! geometrischen ab. Die Höhe am Höhenmesser weicht bei Temperaturen fern
//! der Standardatmosphäre um einige Prozent von der wahren ab; über diese
//! Spanne ändert sich der Wind kaum. Beides bleibt unberücksichtigt.
//!
//! Nichts hier ersetzt eine Flugwetterberatung.

use ofd_units::{AltitudeAmsl, Speed, TrueCourse};
use serde_json::Value;

use crate::error::WxError;
use crate::time::UnixTime;

/// Länger darf die Antwort der Quelle nicht sein.
pub const MAX_ALOFT_BYTES: usize = 8 * 1024 * 1024;

/// Mehr Orte liest der Leser nicht aus einer Antwort.
pub const MAX_ALOFT_COLUMNS: usize = 400;

/// Mehr Zeitpunkte je Ort liest der Leser nicht.
pub const MAX_ALOFT_TIMES: usize = 400;

/// Der Wind in 10 m über Grund steht in dieser Höhe über dem Gelände.
const SURFACE_WIND_HEIGHT_M: f64 = 10.0;

/// Der Wind in einer Höhe zu einem Zeitpunkt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindAloft {
    /// Richtung, aus der der Wind kommt, rechtweisend.
    pub from: TrueCourse,
    /// Windgeschwindigkeit.
    pub speed: Speed,
}

/// Warum es für eine Höhe und einen Zeitpunkt keinen Wind gibt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AloftGap {
    /// Der Zeitpunkt liegt vor oder nach dem geladenen Zeitraum.
    OutsideTime,
    /// Die Höhe liegt über der höchsten geladenen Druckfläche.
    AboveTop,
    /// Die Vorhersage nennt für den Zeitpunkt keine Werte, etwa weil er
    /// hinter dem Ende des Modelllaufs liegt.
    NoData,
}

/// Eine Druckfläche: je Zeitpunkt Höhe und Wind, soweit die Vorhersage sie
/// nennt.
#[derive(Debug, Clone, PartialEq)]
struct Level {
    /// Druck in Hektopascal, zur Auskunft.
    pressure_hpa: u32,
    /// Je Zeitpunkt: geopotentielle Höhe in Metern, Ost- und Nordkomponente
    /// des Winds in Knoten.
    samples: Vec<Option<(f64, f64, f64)>>,
}

/// Die Vorhersage über einem Ort.
#[derive(Debug, Clone, PartialEq)]
pub struct WindColumn {
    /// Geografische Breite des Gitterpunkts in Grad.
    pub latitude: f64,
    /// Geografische Länge des Gitterpunkts in Grad.
    pub longitude: f64,
    /// Höhe des Geländes im Modell in Metern über dem Meer.
    pub elevation_m: f64,
    /// Die Zeitpunkte, aufsteigend.
    times: Vec<UnixTime>,
    /// Die Druckflächen.
    levels: Vec<Level>,
    /// Je Zeitpunkt der Wind in 10 m über Grund als Ost- und
    /// Nordkomponente in Knoten.
    surface: Vec<Option<(f64, f64)>>,
}

/// Die Höhenwinde aus einer Antwort der Quelle.
#[derive(Debug, Clone, PartialEq)]
pub struct WindsAloft {
    /// Ein Eintrag je abgefragtem Ort, in der Reihenfolge der Abfrage.
    pub columns: Vec<WindColumn>,
}

/// Ost- und Nordkomponente eines Winds, der mit `speed` aus `from_degrees`
/// kommt: wohin die Luft sich bewegt.
fn components(from_degrees: f64, speed: f64) -> (f64, f64) {
    let angle = from_degrees.to_radians();
    (-speed * angle.sin(), -speed * angle.cos())
}

fn unreadable(detail: impl Into<String>) -> WxError {
    WxError::Forecast {
        detail: detail.into(),
    }
}

/// Eine Reihe von Zahlen aus der Antwort; `null` wird zu `None`.
fn series(hourly: &Value, name: &str, count: usize) -> Result<Vec<Option<f64>>, WxError> {
    let values = hourly
        .get(name)
        .and_then(Value::as_array)
        .ok_or_else(|| unreadable(format!("die Reihe „{name}“ fehlt")))?;
    if values.len() != count {
        return Err(unreadable(format!(
            "die Reihe „{name}“ hat {} Werte statt {count}",
            values.len()
        )));
    }
    Ok(values
        .iter()
        .map(|value| value.as_f64().filter(|number| number.is_finite()))
        .collect())
}

fn unit<'a>(entry: &'a Value, name: &str) -> Option<&'a str> {
    entry.get("hourly_units")?.get(name)?.as_str()
}

impl WindColumn {
    fn parse(entry: &Value) -> Result<Self, WxError> {
        let number = |name: &str| {
            entry
                .get(name)
                .and_then(Value::as_f64)
                .filter(|value| value.is_finite())
                .ok_or_else(|| unreadable(format!("die Angabe „{name}“ fehlt")))
        };
        let (latitude, longitude) = (number("latitude")?, number("longitude")?);
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            return Err(unreadable("ein Ort liegt nicht auf der Erde"));
        }
        let elevation_m = number("elevation")?;
        let hourly = entry
            .get("hourly")
            .ok_or_else(|| unreadable("die stündlichen Werte fehlen"))?;
        // Die Einheiten stehen in der Antwort. Mit anderen als den
        // verlangten wird nicht gerechnet: Aus km/h würden sonst Knoten.
        if unit(entry, "time") != Some("unixtime") {
            return Err(unreadable("die Zeiten stehen nicht als Unix-Zeit da"));
        }
        let times: Vec<UnixTime> = hourly
            .get("time")
            .and_then(Value::as_array)
            .ok_or_else(|| unreadable("die Zeiten fehlen"))?
            .iter()
            .map(|value| value.as_i64().map(UnixTime::from_seconds))
            .collect::<Option<_>>()
            .ok_or_else(|| unreadable("eine Zeit ist keine Zahl"))?;
        if times.is_empty() || times.len() > MAX_ALOFT_TIMES {
            return Err(unreadable(format!(
                "{} Zeitpunkte, erwartet sind 1 bis {MAX_ALOFT_TIMES}",
                times.len()
            )));
        }
        if times
            .iter()
            .zip(times.iter().skip(1))
            .any(|(earlier, later)| earlier >= later)
        {
            return Err(unreadable("die Zeiten sind nicht aufsteigend"));
        }
        let count = times.len();
        let wind = |speed: &str, direction: &str| -> Result<Vec<Option<(f64, f64)>>, WxError> {
            if unit(entry, speed) != Some("kn") {
                return Err(unreadable(format!(
                    "die Windgeschwindigkeit „{speed}“ steht nicht in Knoten da"
                )));
            }
            let speeds = series(hourly, speed, count)?;
            let directions = series(hourly, direction, count)?;
            Ok(speeds
                .into_iter()
                .zip(directions)
                .map(|pair| match pair {
                    (Some(speed), Some(direction)) if speed >= 0.0 => {
                        Some(components(direction, speed))
                    }
                    _ => None,
                })
                .collect())
        };
        let surface = wind("wind_speed_10m", "wind_direction_10m")?;
        // Die Druckflächen stehen in den Namen der Reihen.
        let mut pressures: Vec<u32> = hourly
            .as_object()
            .ok_or_else(|| unreadable("die stündlichen Werte sind keine Tabelle"))?
            .keys()
            .filter_map(|key| {
                key.strip_prefix("wind_speed_")?
                    .strip_suffix("hPa")?
                    .parse()
                    .ok()
            })
            .collect();
        // Von unten nach oben: hoher Druck zuerst.
        pressures.sort_unstable_by(|a, b| b.cmp(a));
        pressures.dedup();
        if pressures.is_empty() {
            return Err(unreadable("die Antwort nennt keine Druckfläche"));
        }
        let mut levels = Vec::with_capacity(pressures.len());
        for pressure_hpa in pressures {
            let height_name = format!("geopotential_height_{pressure_hpa}hPa");
            if unit(entry, &height_name) != Some("m") {
                return Err(unreadable(format!(
                    "die Höhe „{height_name}“ steht nicht in Metern da"
                )));
            }
            let heights = series(hourly, &height_name, count)?;
            let winds = wind(
                &format!("wind_speed_{pressure_hpa}hPa"),
                &format!("wind_direction_{pressure_hpa}hPa"),
            )?;
            levels.push(Level {
                pressure_hpa,
                samples: heights
                    .into_iter()
                    .zip(winds)
                    .map(|pair| match pair {
                        (Some(height), Some((east, north))) => Some((height, east, north)),
                        _ => None,
                    })
                    .collect(),
            });
        }
        Ok(Self {
            latitude,
            longitude,
            elevation_m,
            times,
            levels,
            surface,
        })
    }

    /// Der erste und der letzte Zeitpunkt, für den die Vorhersage geladen
    /// ist.
    #[must_use]
    pub fn time_span(&self) -> Option<(UnixTime, UnixTime)> {
        Some((*self.times.first()?, *self.times.last()?))
    }

    /// Die Druckflächen in Hektopascal, von unten nach oben.
    #[must_use]
    pub fn pressures_hpa(&self) -> Vec<u32> {
        self.levels.iter().map(|level| level.pressure_hpa).collect()
    }

    /// Ost- und Nordkomponente des Winds in `altitude_m` zum Zeitpunkt mit
    /// der Nummer `index`.
    fn components_at(&self, index: usize, altitude_m: f64) -> Result<(f64, f64), AloftGap> {
        let ground = self.elevation_m + SURFACE_WIND_HEIGHT_M;
        // Die Stützpunkte von unten nach oben: der Wind am Boden, dann jede
        // Fläche, die über ihm liegt.
        let mut profile: Vec<(f64, f64, f64)> = Vec::with_capacity(self.levels.len() + 1);
        if let Some((east, north)) = self.surface.get(index).copied().flatten() {
            profile.push((ground, east, north));
        }
        for level in &self.levels {
            if let Some(sample) = level.samples.get(index).copied().flatten()
                && sample.0 > ground
            {
                profile.push(sample);
            }
        }
        profile.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (Some(lowest), Some(highest)) = (profile.first(), profile.last()) else {
            return Err(AloftGap::NoData);
        };
        if altitude_m <= lowest.0 {
            return Ok((lowest.1, lowest.2));
        }
        if altitude_m > highest.0 {
            return Err(AloftGap::AboveTop);
        }
        for (below, above) in profile.iter().zip(profile.iter().skip(1)) {
            if altitude_m <= above.0 {
                let span = above.0 - below.0;
                let share = if span > 0.0 {
                    (altitude_m - below.0) / span
                } else {
                    1.0
                };
                return Ok((
                    below.1 + (above.1 - below.1) * share,
                    below.2 + (above.2 - below.2) * share,
                ));
            }
        }
        Err(AloftGap::NoData)
    }

    /// Der Wind über diesem Ort in der Höhe `altitude` zum Zeitpunkt `at`.
    pub fn wind_at(&self, altitude: AltitudeAmsl, at: UnixTime) -> Result<WindAloft, AloftGap> {
        let (Some(first), Some(last)) = (self.times.first(), self.times.last()) else {
            return Err(AloftGap::NoData);
        };
        if at < *first || at > *last {
            return Err(AloftGap::OutsideTime);
        }
        // Der letzte Zeitpunkt, der nicht nach `at` liegt.
        let before = self.times.partition_point(|time| *time <= at).max(1) - 1;
        let altitude_m = altitude.as_m();
        let earlier = self.times.get(before).copied().unwrap_or(*first);
        let (east, north) = self.components_at(before, altitude_m)?;
        let (east, north) = match self.times.get(before + 1) {
            Some(next) if at > earlier => {
                let (next_east, next_north) = self.components_at(before + 1, altitude_m)?;
                let span = next.seconds_since(earlier) as f64;
                let share = at.seconds_since(earlier) as f64 / span;
                (
                    east + (next_east - east) * share,
                    north + (next_north - north) * share,
                )
            }
            _ => (east, north),
        };
        let speed = east.hypot(north);
        // Die Richtung, aus der der Wind kommt; bei Windstille Nord.
        let from = if speed > 0.0 {
            (-east).atan2(-north).to_degrees().rem_euclid(360.0)
        } else {
            0.0
        };
        Ok(WindAloft {
            from: TrueCourse::from_degrees(from).map_err(|_| AloftGap::NoData)?,
            speed: Speed::from_kt(speed).map_err(|_| AloftGap::NoData)?,
        })
    }
}

impl WindsAloft {
    /// Liest die Antwort der Quelle: eine Tabelle für einen Ort oder eine
    /// Liste von Tabellen für mehrere.
    ///
    /// Abgelehnt wird, was nicht die verlangten Einheiten nennt (Knoten,
    /// Meter, Unix-Zeit), was keine Druckfläche enthält und was die Quelle
    /// selbst als Fehler meldet. Einzelne fehlende Werte sind kein Fehler:
    /// Für sie gibt es dann keinen Wind.
    pub fn parse(body: &str) -> Result<Self, WxError> {
        if body.trim().is_empty() {
            return Err(WxError::Empty);
        }
        if body.len() > MAX_ALOFT_BYTES {
            return Err(WxError::TooLong {
                length: body.len(),
                limit: MAX_ALOFT_BYTES,
            });
        }
        let value: Value = serde_json::from_str(body)
            .map_err(|err| unreadable(format!("kein lesbares JSON ({err})")))?;
        if value.get("error").and_then(Value::as_bool) == Some(true) {
            let reason = value
                .get("reason")
                .and_then(Value::as_str)
                .unwrap_or("ohne Angabe eines Grunds");
            return Err(WxError::ForecastRefused {
                reason: reason.chars().take(300).collect(),
            });
        }
        let entries: Vec<&Value> = match &value {
            Value::Array(entries) => entries.iter().collect(),
            Value::Object(_) => vec![&value],
            _ => return Err(unreadable("weder eine Tabelle noch eine Liste")),
        };
        if entries.is_empty() || entries.len() > MAX_ALOFT_COLUMNS {
            return Err(unreadable(format!(
                "{} Orte, erwartet sind 1 bis {MAX_ALOFT_COLUMNS}",
                entries.len()
            )));
        }
        Ok(Self {
            columns: entries
                .into_iter()
                .map(WindColumn::parse)
                .collect::<Result<_, _>>()?,
        })
    }

    /// Der Zeitraum, für den alle Orte geladen sind.
    #[must_use]
    pub fn time_span(&self) -> Option<(UnixTime, UnixTime)> {
        let mut spans = self.columns.iter().map(WindColumn::time_span);
        let mut span = spans.next()??;
        for other in spans {
            let other = other?;
            span = (span.0.max(other.0), span.1.min(other.1));
        }
        (span.0 <= span.1).then_some(span)
    }
}

#[cfg(test)]
mod tests {
    use ofd_units::AltitudeAmsl;
    use serde_json::json;

    use super::{AloftGap, WindsAloft};
    use crate::error::WxError;
    use crate::time::UnixTime;

    const HOUR: i64 = 3600;
    const T0: i64 = 1_796_212_800;

    fn meters(value: f64) -> AltitudeAmsl {
        AltitudeAmsl::from_m(value).unwrap()
    }

    fn at(seconds: i64) -> UnixTime {
        UnixTime::from_seconds(seconds)
    }

    /// Eine erfundene Antwort für einen Ort mit Gelände in 100 m: zwei
    /// Stunden, Bodenwind und drei Flächen. Die Fläche 1000 hPa liegt in
    /// 90 m und damit unter dem Gelände.
    fn column() -> serde_json::Value {
        json!({
            "latitude": 52.0, "longitude": 13.0, "elevation": 100.0,
            "hourly_units": {
                "time": "unixtime",
                "wind_speed_10m": "kn", "wind_direction_10m": "°",
                "wind_speed_1000hPa": "kn", "wind_direction_1000hPa": "°",
                "geopotential_height_1000hPa": "m",
                "wind_speed_900hPa": "kn", "wind_direction_900hPa": "°",
                "geopotential_height_900hPa": "m",
                "wind_speed_800hPa": "kn", "wind_direction_800hPa": "°",
                "geopotential_height_800hPa": "m",
            },
            "hourly": {
                "time": [T0, T0 + HOUR],
                "wind_speed_10m": [10.0, 10.0], "wind_direction_10m": [270, 270],
                "wind_speed_1000hPa": [99.0, 99.0], "wind_direction_1000hPa": [90, 90],
                "geopotential_height_1000hPa": [90.0, 90.0],
                "wind_speed_900hPa": [20.0, 40.0], "wind_direction_900hPa": [270, 270],
                "geopotential_height_900hPa": [1110.0, 1110.0],
                "wind_speed_800hPa": [30.0, 30.0], "wind_direction_800hPa": [360, 360],
                "geopotential_height_800hPa": [2110.0, 2110.0],
            },
        })
    }

    fn parsed(value: &serde_json::Value) -> WindsAloft {
        WindsAloft::parse(&value.to_string()).unwrap()
    }

    /// WX-004: Zwischen zwei Flächen wird über die Höhe eingeschaltet, in
    /// Komponenten. Am Boden 10 kt aus West in 110 m, in 1110 m 20 kt aus
    /// West: in 610 m genau dazwischen, also 15 kt aus West. Zwischen
    /// 20 kt aus West in 1110 m und 30 kt aus Nord in 2110 m liegt in der
    /// Mitte ein Wind mit 10 kt Ost- und 15 kt Südkomponente der Bewegung:
    /// 18,03 kt aus 326,3°.
    #[test]
    fn wx_004_interpolates_between_levels() {
        let winds = parsed(&column());
        let column = &winds.columns[0];
        assert_eq!(column.pressures_hpa(), [1000, 900, 800]);
        let low = column.wind_at(meters(610.0), at(T0)).unwrap();
        assert!((low.speed.as_kt() - 15.0).abs() < 1e-9);
        assert!((low.from.as_degrees() - 270.0).abs() < 1e-9);
        let exact = column.wind_at(meters(1110.0), at(T0)).unwrap();
        assert!((exact.speed.as_kt() - 20.0).abs() < 1e-9);
        let middle = column.wind_at(meters(1610.0), at(T0)).unwrap();
        assert!((middle.speed.as_kt() - 18.028).abs() < 0.001, "{middle:?}");
        assert!(
            (middle.from.as_degrees() - 326.31).abs() < 0.01,
            "{middle:?}"
        );
        let top = column.wind_at(meters(2110.0), at(T0)).unwrap();
        assert!((top.speed.as_kt() - 30.0).abs() < 1e-9);
        assert!(top.from.as_degrees().abs() < 1e-9 || (top.from.as_degrees() - 360.0).abs() < 1e-9);
    }

    /// WX-004: Unter dem untersten Stützpunkt gilt der Bodenwind, eine
    /// Fläche unter dem Gelände zählt nicht, und über der höchsten Fläche
    /// gibt es keinen Wind.
    #[test]
    fn wx_004_ground_and_top() {
        let winds = parsed(&column());
        let column = &winds.columns[0];
        // In 95 m läge die Fläche 1000 hPa mit 99 kt aus Ost; sie liegt
        // unter dem Gelände und zählt nicht.
        for altitude in [0.0, 95.0, 110.0] {
            let wind = column.wind_at(meters(altitude), at(T0)).unwrap();
            assert!((wind.speed.as_kt() - 10.0).abs() < 1e-9, "{altitude}");
            assert!((wind.from.as_degrees() - 270.0).abs() < 1e-9);
        }
        assert_eq!(
            column.wind_at(meters(2111.0), at(T0)),
            Err(AloftGap::AboveTop)
        );
    }

    /// WX-004: Zwischen zwei Stunden wird über die Zeit eingeschaltet; vor
    /// und nach dem geladenen Zeitraum gibt es keinen Wind. In 1110 m
    /// 20 kt um die volle Stunde und 40 kt eine Stunde später: nach einer
    /// Viertelstunde 25 kt.
    #[test]
    fn wx_004_interpolates_in_time() {
        let winds = parsed(&column());
        let column = &winds.columns[0];
        assert_eq!(column.time_span(), Some((at(T0), at(T0 + HOUR))));
        assert_eq!(winds.time_span(), Some((at(T0), at(T0 + HOUR))));
        let quarter = column.wind_at(meters(1110.0), at(T0 + 900)).unwrap();
        assert!((quarter.speed.as_kt() - 25.0).abs() < 1e-9);
        let end = column.wind_at(meters(1110.0), at(T0 + HOUR)).unwrap();
        assert!((end.speed.as_kt() - 40.0).abs() < 1e-9);
        for outside in [T0 - 1, T0 + HOUR + 1] {
            assert_eq!(
                column.wind_at(meters(1110.0), at(outside)),
                Err(AloftGap::OutsideTime)
            );
        }
    }

    /// WX-004: Fehlende Werte sind kein Fehler beim Lesen; für sie gibt es
    /// keinen Wind. Fehlt eine Fläche zu einem Zeitpunkt, wird über die
    /// übrigen eingeschaltet; fehlt alles, steht das da.
    #[test]
    fn wx_004_missing_values_give_no_wind() {
        let mut value = column();
        value["hourly"]["wind_speed_900hPa"] = json!([null, 40.0]);
        let winds = parsed(&value);
        // Um T0 fehlt die mittlere Fläche: zwischen Boden (110 m, 10 kt aus
        // West) und 2110 m (30 kt aus Nord) liegt 1110 m in der Mitte.
        let wind = winds.columns[0].wind_at(meters(1110.0), at(T0)).unwrap();
        assert!((wind.speed.as_kt() - (5.0_f64.hypot(15.0))).abs() < 1e-9);
        for name in ["wind_speed_10m", "wind_speed_900hPa", "wind_speed_800hPa"] {
            value["hourly"][name] = json!([null, null]);
        }
        value["hourly"]["wind_speed_1000hPa"] = json!([null, null]);
        let empty = parsed(&value);
        assert_eq!(
            empty.columns[0].wind_at(meters(1110.0), at(T0)),
            Err(AloftGap::NoData)
        );
    }

    /// WX-004: Was nicht die verlangten Einheiten nennt, was keine Fläche
    /// enthält oder was die Quelle als Fehler meldet, wird abgelehnt.
    #[test]
    fn wx_004_rejects_what_it_cannot_trust() {
        let rejected =
            |value: &serde_json::Value| WindsAloft::parse(&value.to_string()).unwrap_err();
        let mut wrong_unit = column();
        wrong_unit["hourly_units"]["wind_speed_900hPa"] = json!("km/h");
        assert!(
            matches!(rejected(&wrong_unit), WxError::Forecast { detail } if detail.contains("Knoten"))
        );
        let mut iso_time = column();
        iso_time["hourly_units"]["time"] = json!("iso8601");
        assert!(matches!(rejected(&iso_time), WxError::Forecast { .. }));
        let mut feet = column();
        feet["hourly_units"]["geopotential_height_800hPa"] = json!("ft");
        assert!(
            matches!(rejected(&feet), WxError::Forecast { detail } if detail.contains("Metern"))
        );
        let mut short = column();
        short["hourly"]["wind_direction_800hPa"] = json!([360]);
        assert!(matches!(rejected(&short), WxError::Forecast { .. }));
        let mut unordered = column();
        unordered["hourly"]["time"] = json!([T0 + HOUR, T0]);
        assert!(matches!(rejected(&unordered), WxError::Forecast { .. }));
        let no_levels = json!({
            "latitude": 52.0, "longitude": 13.0, "elevation": 100.0,
            "hourly_units": {"time": "unixtime", "wind_speed_10m": "kn"},
            "hourly": {"time": [T0], "wind_speed_10m": [5.0], "wind_direction_10m": [10]},
        });
        assert!(matches!(rejected(&no_levels), WxError::Forecast { .. }));
        let refused =
            json!({"error": true, "reason": "Parameter 'start_hour' is out of allowed range"});
        assert_eq!(
            rejected(&refused),
            WxError::ForecastRefused {
                reason: "Parameter 'start_hour' is out of allowed range".to_owned()
            }
        );
        assert_eq!(WindsAloft::parse("  "), Err(WxError::Empty));
        assert!(matches!(
            WindsAloft::parse("<html>"),
            Err(WxError::Forecast { .. })
        ));
        assert!(matches!(
            WindsAloft::parse("[]"),
            Err(WxError::Forecast { .. })
        ));
        // Mehrere Orte kommen als Liste.
        let two = json!([column(), column()]);
        assert_eq!(parsed(&two).columns.len(), 2);
    }
}
