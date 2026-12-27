//! Das Feld Flugdaten links oben (UX-002): Geschwindigkeit über Grund,
//! Kurs über Grund und Höhe, dahinter der nächste Wegpunkt mit Strecke und
//! Zeit.
//!
//! Hier wird nur formuliert. Die Werte stammen aus dem Fix und aus der
//! Führung zum nächsten Wegpunkt (FLT-005); gerechnet wird hier nichts.
//! Flugzeit und Kraftstoffzeiten stehen nicht im Feld, sondern im Navlog.
//! Dort steht im Flug auch das QNH, mit dem gerechnet wird ([`qnh_line`]).

use std::time::Duration;

use ofd_flight::SpeedUnit;
use ofd_units::{Distance, Qnh};

use crate::moving_map::{Ownship, RouteDisplay};
use crate::weather::QnhSource;

/// Was dasteht, wenn ein Wert fehlt.
const MISSING: &str = "–";

/// Eine Angabe im Feld: kleine Beschriftung, großer Wert, kleine Einheit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataCell {
    /// Die Beschriftung, z.B. `GS`.
    pub label: &'static str,
    /// Der Wert, z.B. `98`, oder ein Strich, wenn er fehlt.
    pub value: String,
    /// Die Einheit oder der Bezug, z.B. `kt` oder `mw`; leer, wenn der Wert
    /// fehlt oder keine hat.
    pub unit: &'static str,
}

impl DataCell {
    fn new(label: &'static str, value: Option<(String, &'static str)>) -> Self {
        let (value, unit) = value.unwrap_or_else(|| (MISSING.to_owned(), ""));
        Self { label, value, unit }
    }

    /// Die Angabe in einem Stück, wie VoiceOver sie liest.
    #[must_use]
    pub fn spoken(&self) -> String {
        if self.unit.is_empty() {
            format!("{} {}", self.label, self.value)
        } else {
            format!("{} {} {}", self.label, self.value, self.unit)
        }
    }
}

/// Das Feld Flugdaten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlightDataField {
    /// Geschwindigkeit über Grund, Kurs über Grund, Höhe.
    pub flight: Vec<DataCell>,
    /// Der nächste Wegpunkt mit Strecke und Zeit, in der Farbe der Route.
    /// Leer ohne Route und wenn die Ebene „Wegpunkt“ aus ist.
    pub waypoint: Vec<DataCell>,
}

/// Strecke als Wert und Einheit: unter 100 NM mit einer Nachkommastelle.
fn distance_cell(distance: Distance) -> (String, &'static str) {
    let miles = distance.as_nm();
    let value = if miles < 100.0 {
        format!("{miles:.1}").replace('.', ",")
    } else {
        format!("{miles:.0}")
    };
    (value, "NM")
}

/// Flugzeit als Wert und Einheit: unter einer Stunde in Minuten, sonst
/// Stunden und Minuten.
fn time_cell(time: Duration) -> (String, &'static str) {
    let minutes = (time.as_secs_f64() / 60.0).round() as u64;
    if minutes < 60 {
        (minutes.to_string(), "min")
    } else {
        (format!("{}:{:02}", minutes / 60, minutes % 60), "h")
    }
}

/// Richtung in ganzen Grad mit drei Stellen.
fn degrees(value: f64) -> String {
    format!("{:03.0}°", value.round().rem_euclid(360.0))
}

/// Baut das Feld. Der Kurs steht missweisend da, wie Kompass und
/// Kursangaben im Cockpit; lässt sich die Missweisung nicht bestimmen,
/// rechtweisend und so bezeichnet.
#[must_use]
pub fn flight_data(
    ownship: Option<&Ownship>,
    speed_unit: SpeedUnit,
    route: Option<&RouteDisplay>,
    with_waypoint: bool,
) -> FlightDataField {
    let speed = ownship
        .and_then(|ownship| ownship.ground_speed)
        .map(|speed| {
            (
                format!("{:.0}", speed_unit.value(speed)),
                speed_unit.label(),
            )
        });
    let track = ownship.and_then(|ownship| {
        ownship
            .magnetic_track
            .map(|track| (degrees(track.as_degrees()), "mw"))
            .or_else(|| {
                ownship
                    .track
                    .map(|track| (degrees(track.as_degrees()), "rw"))
            })
    });
    let altitude = ownship
        .and_then(|ownship| ownship.gnss_altitude)
        .map(|altitude| {
            (
                format!("{:.0}", (altitude.as_ft() / 10.0).round() * 10.0),
                "ft",
            )
        });
    let flight = vec![
        DataCell::new("GS", speed),
        DataCell::new("TRK", track),
        DataCell::new("ALT GPS", altitude),
    ];

    let waypoint = route
        .filter(|_| with_waypoint)
        .map(|route| {
            let label = if route.direct_to {
                "Direct-To"
            } else if route.target_is_last {
                "Ziel"
            } else {
                "Nächster"
            };
            vec![
                DataCell {
                    label,
                    value: route.target_name.clone(),
                    unit: "",
                },
                DataCell::new(
                    "Dist",
                    route
                        .guidance
                        .map(|guidance| distance_cell(guidance.distance)),
                ),
                DataCell::new(
                    "Zeit",
                    route
                        .guidance
                        .and_then(|guidance| guidance.time)
                        .map(time_cell),
                ),
            ]
        })
        .unwrap_or_default();
    FlightDataField { flight, waypoint }
}

/// Das QNH, mit dem der Kern rechnet, wie es im Navlog im Flug unter
/// „Laufender Flug“ steht (UX-002): der Wert und woher er stammt. Mit ihm
/// vergleicht der Kern Grenzen, die als Flugfläche angegeben sind, in
/// Warnungen, nächster Zone und Höhenprofil. Deshalb steht es im Flug
/// immer da, auch wenn das Feld Flugdaten ausgeblendet ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QnhLine {
    /// Der Wert mit Einheit: `1016 hPa`, ohne QNH `nicht gesetzt`.
    pub value: String,
    /// Woher er stammt: `eingegeben` oder `von EDDB, 15 NM entfernt,
    /// Meldung 12 min alt`. Ohne QNH steht hier, was dann gilt.
    pub origin: String,
    /// Ob der Pilot es eingegeben hat. Nur dann lässt es sich zurücknehmen.
    pub entered: bool,
}

impl QnhLine {
    /// Wert und Herkunft als ein Satz für die Sprachausgabe.
    #[must_use]
    pub fn spoken(&self) -> String {
        format!("QNH {}, {}", self.value, self.origin)
    }
}

/// Formuliert das geltende QNH und seine Herkunft. Hier wird nichts
/// entschieden: Welches QNH gilt, bestimmt der Kern an anderer Stelle
/// (Eingabe des Piloten vor dem der nächsten Wetterstation, WX-008).
#[must_use]
pub fn qnh_line(qnh: Option<Qnh>, source: Option<&QnhSource>) -> QnhLine {
    match (qnh, source) {
        (Some(qnh), Some(source)) => QnhLine {
            value: format!("{:.0} hPa", qnh.as_hpa()),
            origin: source.label(),
            entered: matches!(source, QnhSource::Manual),
        },
        // Ein QNH ohne Herkunft gibt der Kern nicht aus; stünde doch eines
        // da, wäre „eingegeben“ eine Behauptung. Dann lieber wie ohne QNH.
        _ => QnhLine {
            value: "nicht gesetzt".to_owned(),
            origin: "Grenzen als Flugfläche sind nicht sicher vergleichbar".to_owned(),
            entered: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_flight::SpeedUnit;
    use ofd_geo::LatLon;
    use ofd_units::{AltitudeAmsl, Distance, MagneticCourse, Qnh, Speed, TrueCourse};

    use super::{flight_data, qnh_line};
    use crate::moving_map::{Ownship, RouteDisplay, RouteGuidance};
    use crate::weather::QnhSource;

    #[test]
    fn ux_002_qnh_line_names_value_and_origin() {
        let qnh = Qnh::from_hpa(1016.4).unwrap();
        // Eingegeben: Der Wert steht gerundet da und lässt sich zurücknehmen.
        let entered = qnh_line(Some(qnh), Some(&QnhSource::Manual));
        assert_eq!(entered.value, "1016 hPa");
        assert_eq!(entered.origin, "eingegeben");
        assert!(entered.entered);
        assert_eq!(entered.spoken(), "QNH 1016 hPa, eingegeben");
        // Aus dem METAR: Station, Entfernung und Alter stehen dabei.
        let station = QnhSource::Station {
            station: "EDDB".to_owned(),
            distance: Distance::from_nm(15.2).unwrap(),
            age: Duration::from_secs(12 * 60),
        };
        let from_station = qnh_line(Some(qnh), Some(&station));
        assert_eq!(from_station.value, "1016 hPa");
        assert_eq!(
            from_station.origin,
            "von EDDB, 15 NM entfernt, Meldung 12 min alt"
        );
        assert!(!from_station.entered);
        // Ohne QNH sagt die Zeile das und was daraus folgt.
        let none = qnh_line(None, None);
        assert_eq!(none.value, "nicht gesetzt");
        assert!(none.origin.contains("Flugfläche"));
        assert!(!none.entered);
        // Ein Wert ohne Herkunft wird nicht als eingegeben ausgegeben.
        assert_eq!(qnh_line(Some(qnh), None), none);
    }

    fn ownship() -> Ownship {
        Ownship {
            position: LatLon::new(52.2, 13.16).unwrap(),
            track: Some(TrueCourse::from_degrees(75.6).unwrap()),
            magnetic_track: Some(MagneticCourse::from_degrees(71.6).unwrap()),
            ground_speed: Some(Speed::from_kt(98.4).unwrap()),
            gnss_altitude: Some(AltitudeAmsl::from_ft(2484.0).unwrap()),
            accuracy: Distance::from_m(5.0).unwrap(),
            poor_accuracy: false,
            fix_age: Duration::ZERO,
            simulated: false,
        }
    }

    fn route(direct_to: bool, last: bool, time: Option<Duration>) -> RouteDisplay {
        RouteDisplay {
            direct_to,
            can_resume: false,
            waypoints: 2,
            target: 1,
            target_name: "EDAZ".to_owned(),
            target_is_last: last,
            guidance: Some(RouteGuidance {
                distance: Distance::from_nm(12.44).unwrap(),
                bearing: TrueCourse::from_degrees(80.0).unwrap(),
                magnetic_bearing: None,
                time,
                remaining_distance: Distance::from_nm(40.0).unwrap(),
                remaining_time: None,
            }),
        }
    }

    fn texts(cells: &[super::DataCell]) -> Vec<String> {
        cells.iter().map(super::DataCell::spoken).collect()
    }

    /// UX-002: ein Feld mit GS, TRK, ALT GPS und dahinter dem nächsten
    /// Wegpunkt mit Strecke und Zeit.
    #[test]
    fn ux_002_field_names_speed_track_altitude_and_waypoint() {
        let own = ownship();
        let next = route(false, false, Some(Duration::from_secs(8 * 60 + 10)));
        let field = flight_data(Some(&own), SpeedUnit::Knots, Some(&next), true);
        assert_eq!(
            texts(&field.flight),
            ["GS 98 kt", "TRK 072° mw", "ALT GPS 2480 ft"]
        );
        assert_eq!(
            texts(&field.waypoint),
            ["Nächster EDAZ", "Dist 12,4 NM", "Zeit 8 min"]
        );

        // Die Geschwindigkeit steht in der Einheit des Flugzeugs.
        let kmh = flight_data(Some(&own), SpeedUnit::KilometersPerHour, None, true);
        assert_eq!(kmh.flight[0].spoken(), "GS 182 km/h");
        // Ohne Route endet das Feld nach der Höhe.
        assert!(kmh.waypoint.is_empty());
        // Mit der Ebene „Wegpunkt“ aus ebenso.
        assert!(
            flight_data(Some(&own), SpeedUnit::Knots, Some(&next), false)
                .waypoint
                .is_empty()
        );
    }

    /// UX-002: Die Beschriftung des Wegpunkts sagt, was er ist; fehlende
    /// Werte stehen als Strich da und nie als Null.
    #[test]
    fn ux_002_field_labels_and_missing_values() {
        let own = ownship();
        let label = |route: &RouteDisplay| {
            flight_data(Some(&own), SpeedUnit::Knots, Some(route), true).waypoint[0].label
        };
        assert_eq!(label(&route(false, false, None)), "Nächster");
        assert_eq!(label(&route(false, true, None)), "Ziel");
        assert_eq!(label(&route(true, true, None)), "Direct-To");

        // Im Stand gibt es keine Zeit zum Wegpunkt.
        let standing = route(false, false, None);
        let field = flight_data(Some(&own), SpeedUnit::Knots, Some(&standing), true);
        assert_eq!(field.waypoint[2].spoken(), "Zeit –");
        // Lange Zeiten in Stunden und Minuten.
        let far = route(false, false, Some(Duration::from_secs(65 * 60)));
        let field = flight_data(Some(&own), SpeedUnit::Knots, Some(&far), true);
        assert_eq!(field.waypoint[2].spoken(), "Zeit 1:05 h");

        // Ohne Position bleibt das Feld stehen und zeigt Striche.
        let empty = flight_data(None, SpeedUnit::Knots, None, true);
        assert_eq!(texts(&empty.flight), ["GS –", "TRK –", "ALT GPS –"]);

        // Ohne Missweisung steht der Kurs rechtweisend da und heißt so.
        let mut own = ownship();
        own.magnetic_track = None;
        let field = flight_data(Some(&own), SpeedUnit::Knots, None, true);
        assert_eq!(field.flight[1].spoken(), "TRK 076° rw");
    }
}
