//! Nachweise für den Verkehr in M8, soweit sie im Kern liegen: TRF-004
//! (Ziele), TRF-005 (Empfänger), TRF-006 (Position vom Empfänger) und
//! TRF-007 (Verkehr auf der Karte). Das Lesen von GDL90 und FLARM-NMEA
//! (TRF-001 bis TRF-003) ist bei `ofd-traffic` nachgewiesen.
//!
//! Die Mitschnitte aus `fixtures/traffic/` sind nachgestellt und erfunden;
//! sie stammen von keinem echten Empfänger. Was sie enthalten sollen, steht
//! in den Dateien `*.expected.json` daneben.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;
use std::time::Duration;

use ofd_core::mapstyle::{ICON_TRAFFIC, ICON_TRAFFIC_NO_TRACK, ICONS};
use ofd_core::{Clock, Command, Core, Layer, MessageKind, Outcome, TrafficPicture, height_label};
use ofd_flight::PositionFix;
use ofd_geo::LatLon;
use ofd_traffic::capture::{Payload, Record, parse_capture};
use ofd_traffic::{TargetSource, VerticalTrend};
use ofd_units::{AltitudeAmsl, Distance, Qnh};
use serde_json::Value;

/// Sekunden seit 1970 am 1.12.2026 um 07:00 UTC.
const UNIX_START: f64 = 1_796_108_400.0;

fn clock(seconds: f64) -> Clock {
    Clock::from_seconds(seconds, UNIX_START + seconds).unwrap()
}

fn seconds(value: f64) -> Duration {
    Duration::from_secs_f64(value)
}

fn capture(name: &str) -> Vec<Record> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/traffic")
        .join(name);
    parse_capture(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// Ein Kern ohne Daten: Der Verkehr braucht keine.
fn core() -> Core {
    Core::start(&std::env::temp_dir().join("ofd-traffic-test-no-library")).unwrap()
}

/// Spielt die Sätze bis `until` in den Kern, wie die App es täte.
fn replay(core: &mut Core, records: &[Record], until: f64) {
    for record in records
        .iter()
        .filter(|record| record.time <= seconds(until))
    {
        let command = match &record.payload {
            Payload::Gdl90(datagram) => Command::IngestGdl90 {
                datagram: datagram.clone(),
                time: record.time,
            },
            // Der Strom eines FLARM kommt in Stücken, die nicht an den
            // Zeilen enden: hier mitten im Satz geteilt.
            Payload::Nmea(sentence) => {
                let bytes = format!("{sentence}\r\n").into_bytes();
                let (first, second) = bytes.split_at(bytes.len() / 2);
                core.execute(Command::IngestNmea {
                    bytes: first.to_vec(),
                    time: record.time,
                })
                .unwrap();
                Command::IngestNmea {
                    bytes: second.to_vec(),
                    time: record.time,
                }
            }
        };
        assert_eq!(core.execute(command), Ok(Outcome::Done));
    }
}

fn picture(core: &mut Core, at: f64) -> Option<TrafficPicture> {
    match core
        .execute(Command::DescribeTraffic { clock: clock(at) })
        .unwrap()
    {
        Outcome::Traffic(picture) => picture.map(|picture| *picture),
        other => panic!("{other:?}"),
    }
}

fn labels(picture: &TrafficPicture) -> Vec<&str> {
    picture
        .targets
        .iter()
        .map(|target| target.label.as_deref().unwrap_or("-"))
        .collect()
}

fn device_fix(lat: f64, lon: f64, altitude_ft: Option<f64>, at: f64) -> PositionFix {
    PositionFix {
        position: LatLon::new(lat, lon).unwrap(),
        gnss_altitude: altitude_ft.map(|feet| AltitudeAmsl::from_ft(feet).unwrap()),
        track: None,
        ground_speed: None,
        horizontal_accuracy: Distance::from_m(8.0).unwrap(),
        time: seconds(at),
    }
}

fn traffic_features(core: &Core, at: f64) -> Vec<Value> {
    let overlay: Value = serde_json::from_str(&core.display(clock(at)).overlay_geojson).unwrap();
    overlay["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|feature| feature["properties"]["kind"] == "traffic")
        .cloned()
        .collect()
}

fn feature<'a>(features: &'a [Value], name: &str) -> &'a Value {
    features
        .iter()
        .find(|feature| feature["properties"]["name"] == name)
        .unwrap_or_else(|| panic!("{name} fehlt"))
}

// ---------------------------------------------------------------------------
// TRF-004 Ziele
// ---------------------------------------------------------------------------

/// TRF-004: Aus GDL90 entsteht die Liste der Ziele mit Entfernung, Peilung
/// und relativer Höhe; das eigene Flugzeug steht nicht darin; ein Ziel ohne
/// neue Meldung verschwindet.
#[test]
fn trf_004_targets_from_gdl90() {
    let records = capture("gdl90-nachgestellt.capture");
    let mut core = core();
    assert!(picture(&mut core, 0.0).is_none(), "noch nie etwas gehört");

    replay(&mut core, &records, 2.5);
    let now = picture(&mut core, 2.5).unwrap();
    // Das nächste zuerst, das ohne Ort am Ende. Das eigene Flugzeug
    // (DEABC) sendet der Empfänger auch als Verkehr; es steht nicht da.
    assert_eq!(
        labels(&now),
        ["FOLLOWME", "DEXYZ", "DLH4AB", "DMXYZ", "4B1A2C"]
    );
    let by = |label: &str| {
        now.targets
            .iter()
            .find(|target| target.label.as_deref() == Some(label))
            .unwrap()
    };
    let airliner = by("DLH4AB");
    assert_eq!(airliner.source, TargetSource::Gdl90);
    assert!((airliner.distance.unwrap().as_m() - 5227.2).abs() < 1.0);
    assert!((airliner.bearing.unwrap().as_degrees() - 44.2).abs() < 0.05);
    let relative = airliner.relative_vertical.unwrap();
    assert!((relative.as_ft() - 975.0).abs() < 0.5);
    assert!(!airliner.vertical_is_estimate);
    assert_eq!(airliner.trend, VerticalTrend::Descending);
    assert!((by("DEXYZ").relative_vertical.unwrap().as_ft() + 200.0).abs() < 0.5);
    assert!(by("FOLLOWME").on_ground);
    // Ohne eigenen Ort hat das Ziel keine Entfernung, aber eine Höhe.
    let nowhere = by("4B1A2C");
    assert_eq!((nowhere.position, nowhere.distance), (None, None));
    assert!((nowhere.relative_vertical.unwrap().as_ft() - 1500.0).abs() < 0.5);

    // DMXYZ sendet ab Sekunde 3 nicht mehr: Zehn Sekunden später ist es weg.
    replay(&mut core, &records, 14.5);
    let later = picture(&mut core, 14.5).unwrap();
    assert_eq!(labels(&later), ["FOLLOWME", "DEXYZ", "DLH4AB", "4B1A2C"]);
    assert_eq!(later.status.targets, 4);

    // Nach dem Trennen ist nichts mehr da.
    assert_eq!(core.execute(Command::ClearTraffic), Ok(Outcome::Done));
    assert!(picture(&mut core, 14.5).is_none());
    assert!(core.display(clock(14.5)).traffic.is_none());
}

/// TRF-004: Der NMEA-Strom eines FLARM gibt dieselbe Liste, auch wenn er in
/// Stücken ankommt, die nicht an den Zeilen enden. Ein Ziel, von dem nur die
/// Entfernung bekannt ist, steht mit ihr in der Anzeige.
#[test]
fn trf_004_targets_from_flarm() {
    let records = capture("flarm-nachgestellt.capture");
    let mut core = core();
    replay(&mut core, &records, 1.5);
    let now = picture(&mut core, 1.5).unwrap();
    // Das Ziel mit NoTrack steht ohne Kennung da (TRF-003).
    assert_eq!(labels(&now), ["-", "DD8F12", "3D5678", "4B1A2C", "DDB222"]);
    assert!(now.targets[0].no_track);
    assert!(
        now.targets
            .iter()
            .all(|target| target.source == TargetSource::Flarm)
    );
    let glider = &now.targets[1];
    assert!((glider.distance.unwrap().as_m() - 943.4).abs() < 0.5);
    assert!((glider.bearing.unwrap().as_degrees() - 122.0).abs() < 0.05);
    // 120 m tiefer.
    assert!((glider.relative_vertical.unwrap().as_m() + 120.0).abs() < 0.01);
    assert_eq!(height_label(glider), "−400 ft");

    // Nur die Entfernung: 2500 m, 310 m höher.
    let (distance, relative) = now.status.nearest_undirected.unwrap();
    assert!((distance.as_m() - 2500.0).abs() < 0.5);
    assert!((relative.unwrap().as_m() - 310.0).abs() < 0.01);
    // Die Warnstufe des FLARM steht in der Anzeige.
    assert_eq!(now.status.alarm_level, 0);
    replay(&mut core, &records, 9.5);
    assert_eq!(picture(&mut core, 9.5).unwrap().status.alarm_level, 2);
}

// ---------------------------------------------------------------------------
// TRF-005 Empfänger
// ---------------------------------------------------------------------------

/// TRF-005: Die Anzeige sagt, ob ein Empfänger verbunden ist, was er ist und
/// ob er eine Position hat; bleibt er stumm, steht das da.
#[test]
fn trf_005_receiver_status() {
    let records = capture("gdl90-nachgestellt.capture");
    let mut core = core();
    // Ohne Empfänger zeigt die Anzeige nichts dazu, und unter „Ebenen“
    // gibt es keine Kachel „Verkehr“ (UX-004).
    assert!(core.display(clock(0.0)).traffic.is_none());
    let has_tile = |core: &Core, at: f64| {
        core.display(clock(at))
            .layers
            .tiles
            .iter()
            .any(|tile| tile.layer == Layer::Traffic)
    };
    assert!(!has_tile(&core, 0.0));

    replay(&mut core, &records, 2.5);
    assert!(has_tile(&core, 2.5));
    let status = core.display(clock(2.5)).traffic.unwrap();
    assert!(status.connected);
    assert_eq!(status.silent_for, None);
    assert_eq!(status.name.as_deref(), Some("Nachgestellt"));
    assert_eq!(status.gps_valid, Some(true));
    assert_eq!(status.targets, 5);
    // Vier Ziele haben einen Ort; von 4B1A2C kennt der Empfänger nur die
    // Höhe, nicht einmal die Entfernung.
    assert_eq!(status.line(), "Verkehr: Nachgestellt, 5 Ziele");

    // Der Mitschnitt endet nach 14 Sekunden. Fünf Sekunden ohne ein
    // Lebenszeichen, und der Empfänger gilt als stumm; die Anzeige nennt,
    // wie lange schon.
    replay(&mut core, &records, 20.0);
    assert!(core.display(clock(18.9)).traffic.unwrap().connected);
    let silent = core.display(clock(25.0)).traffic.unwrap();
    assert!(!silent.connected);
    assert_eq!(silent.silent_for, Some(Duration::from_secs(11)));
    assert_eq!(silent.targets, 0, "die Ziele sind verschwunden");
    assert!(!silent.position_from_receiver);
    // Der Name bleibt, damit dasteht, wer stumm ist.
    assert_eq!(silent.name.as_deref(), Some("Nachgestellt"));
    assert_eq!(silent.line(), "Verkehr: Nachgestellt stumm seit 11 s");
    // Nach zwei Minuten zählt die Zeile in Minuten.
    assert_eq!(
        core.display(clock(330.0)).traffic.unwrap().line(),
        "Verkehr: Nachgestellt stumm seit 5 min"
    );

    // Ein FLARM stellt sich nicht vor. Von einem Ziel nennt es nur die
    // Entfernung: Das steht in der Zeile, weil es nicht auf der Karte ist.
    let mut flarm = self::core();
    replay(&mut flarm, &capture("flarm-nachgestellt.capture"), 1.5);
    assert_eq!(
        flarm.display(clock(1.5)).traffic.unwrap().line(),
        "Verkehr: Empfänger, 5 Ziele, ohne Richtung in 1,3 NM +1000 ft"
    );

    // Unlesbares zählt als abgelehnt und ändert sonst nichts.
    let mut noisy = self::core();
    let garbage = Command::IngestGdl90 {
        datagram: vec![0x7E, 0x14, 0x00, 0x01, 0x02, 0x7E],
        time: seconds(1.0),
    };
    assert_eq!(noisy.execute(garbage), Ok(Outcome::Done));
    assert!(noisy.display(clock(1.0)).traffic.is_none());
    replay(&mut noisy, &records, 1.0);
    let receiver = picture(&mut noisy, 1.0).unwrap().receiver;
    assert_eq!(receiver.rejected, 1);
    assert!(receiver.messages > 0);
}

// ---------------------------------------------------------------------------
// TRF-006 Position vom Empfänger
// ---------------------------------------------------------------------------

/// TRF-006: Liefert der Empfänger eine eigene Position, geht sie der des
/// Geräts vor; fällt sie aus, übernimmt das Gerät.
#[test]
fn trf_006_receiver_position_goes_first() {
    let records = capture("gdl90-nachgestellt.capture");
    let mut core = core();
    // Das Gerät steht in Schönefeld, der Empfänger meldet sich aus
    // Schönhagen: So ist zu sehen, wessen Position gilt.
    let device = |at: f64| Command::ReportPosition(device_fix(52.3667, 13.5033, Some(150.0), at));
    assert_eq!(core.execute(device(0.0)), Ok(Outcome::Done));
    let ownship = core.display(clock(0.0)).ownship.unwrap();
    assert!((ownship.position.lat() - 52.3667).abs() < 1e-6);

    replay(&mut core, &records, 2.0);
    let display = core.display(clock(2.0));
    let ownship = display.ownship.unwrap();
    assert!(
        (ownship.position.lat() - 52.2036).abs() < 1e-4,
        "{ownship:?}"
    );
    assert!(
        (ownship.position.lon() - 13.1575).abs() < 1e-3,
        "{ownship:?}"
    );
    // Der Empfänger nennt seine Höhe über dem Meer, Kurs und
    // Geschwindigkeit; die Genauigkeit stammt aus seiner Meldung.
    assert!((ownship.gnss_altitude.unwrap().as_ft() - 2650.0).abs() < 3.0);
    assert!((ownship.track.unwrap().as_degrees() - 90.0).abs() < 1.5);
    assert!((ownship.ground_speed.unwrap().as_kt() - 100.0).abs() < 0.5);
    assert!(ownship.accuracy.as_m() <= 30.0);
    assert!(display.traffic.unwrap().position_from_receiver);
    // Solange der Empfänger liefert, wird der Fix des Geräts übergangen.
    assert_eq!(core.execute(device(2.1)), Ok(Outcome::Ignored));
    let unavailable = Command::ReportPositionUnavailable { time: seconds(2.2) };
    assert_eq!(core.execute(unavailable), Ok(Outcome::Ignored));
    assert!(core.display(clock(2.2)).ownship.is_some());

    // Der Mitschnitt endet bei Sekunde 14. Drei Sekunden danach gilt die
    // Position des Empfängers nicht mehr, und das Gerät übernimmt.
    replay(&mut core, &records, 20.0);
    assert_eq!(core.execute(device(16.0)), Ok(Outcome::Ignored));
    assert_eq!(core.execute(device(17.5)), Ok(Outcome::Done));
    let display = core.display(clock(17.5));
    assert!((display.ownship.unwrap().position.lat() - 52.3667).abs() < 1e-6);
    assert!(!display.traffic.unwrap().position_from_receiver);
}

/// TRF-006: Ein Empfänger, der die Genauigkeit seiner Position nicht nennt,
/// ersetzt die des Geräts nicht; und die Simulation bleibt die Simulation.
#[test]
fn trf_006_no_accuracy_no_takeover() {
    // Die NMEA-Sätze eines FLARM nennen keine Genauigkeit.
    let records = capture("flarm-nachgestellt.capture");
    let mut core = core();
    replay(&mut core, &records, 2.0);
    let display = core.display(clock(2.0));
    assert!(
        display.ownship.is_none(),
        "das Gerät hat noch nichts gemeldet"
    );
    assert!(!display.traffic.unwrap().position_from_receiver);
    let device = Command::ReportPosition(device_fix(52.3667, 13.5033, Some(150.0), 2.1));
    assert_eq!(core.execute(device), Ok(Outcome::Done));
    assert!(core.display(clock(2.1)).ownship.is_some());
    // Entfernung und Peilung der Ziele gelten trotzdem: Ein FLARM misst sie
    // von sich aus.
    let glider = &picture(&mut core, 2.1).unwrap().targets[1];
    assert!((glider.distance.unwrap().as_m() - 943.4).abs() < 0.5);

    // In der Simulation bewegt der Empfänger das Flugzeug nicht.
    let records = capture("gdl90-nachgestellt.capture");
    let mut simulated = self::core();
    simulated
        .execute(Command::SetSimulation {
            on: true,
            time: seconds(0.0),
        })
        .unwrap();
    simulated
        .execute(Command::AdvanceSimulation { time: seconds(1.0) })
        .unwrap();
    let before = simulated.display(clock(1.0)).ownship.unwrap();
    assert!(before.simulated);
    replay(&mut simulated, &records, 1.0);
    let after = simulated.display(clock(1.0));
    assert_eq!(after.ownship.unwrap().position, before.position);
    let status = after.traffic.unwrap();
    assert!(status.connected && !status.position_from_receiver);
}

// ---------------------------------------------------------------------------
// TRF-007 Verkehr auf der Karte
// ---------------------------------------------------------------------------

/// TRF-007: Ziele stehen mit Richtung und relativer Höhe auf der Karte.
#[test]
fn trf_007_targets_on_the_map() {
    let records = capture("gdl90-nachgestellt.capture");
    let mut core = core();
    assert!(traffic_features(&core, 0.0).is_empty());
    replay(&mut core, &records, 2.5);
    let features = traffic_features(&core, 2.5);
    // Vier der fünf Ziele haben einen Ort.
    assert_eq!(features.len(), 4);
    let airliner = feature(&features, "DLH4AB");
    assert_eq!(airliner["properties"]["has_track"], true);
    assert_eq!(airliner["properties"]["track"], 225.0);
    // 975 ft höher, sinkend: auf 100 ft gerundet mit Pfeil. Auf der Karte
    // steht das Minus als Halbgeviertstrich, weil die Schrift der Karte das
    // Minuszeichen nicht mitbringt.
    assert_eq!(airliner["properties"]["height"], "+1000 ft ↓");
    assert_eq!(airliner["properties"]["on_ground"], false);
    assert_eq!(airliner["properties"]["alarm"], 0);
    let position = airliner["geometry"]["coordinates"].as_array().unwrap();
    assert!((position[1].as_f64().unwrap() - 52.2373).abs() < 1e-3);
    assert_eq!(
        feature(&features, "DEXYZ")["properties"]["height"],
        "–200 ft"
    );
    assert_eq!(
        feature(&features, "DMXYZ")["properties"]["height"],
        "–1000 ft ↑"
    );
    assert_eq!(
        feature(&features, "FOLLOWME")["properties"]["on_ground"],
        true
    );

    // Der Verkehr liegt im GeoJSON unter dem eigenen Flugzeug.
    let overlay: Value = serde_json::from_str(&core.display(clock(2.5)).overlay_geojson).unwrap();
    let kinds: Vec<&str> = overlay["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|feature| feature["properties"]["kind"].as_str().unwrap())
        .collect();
    assert_eq!(
        kinds,
        ["traffic", "traffic", "traffic", "traffic", "ownship"]
    );

    // Der Kartenstil zeichnet die Ziele mit eigenen Bildern.
    let style: Value = serde_json::from_str(&core.map_style(None)).unwrap();
    let layers = style["layers"].as_array().unwrap();
    let traffic = layers
        .iter()
        .position(|layer| layer["id"] == "verkehr")
        .unwrap();
    let ownship = layers
        .iter()
        .position(|layer| layer["id"] == "flugzeug")
        .unwrap();
    assert!(traffic < ownship);
    assert!(ICONS.contains(&ICON_TRAFFIC) && ICONS.contains(&ICON_TRAFFIC_NO_TRACK));
}

/// TRF-007, Regression: Was als Schrift auf der Karte steht, besteht nur aus
/// Zeichen, deren Bereich die App mitbringt. Fehlt der Bereich eines einzigen
/// Zeichens, zeichnet MapLibre kein Symbol der Quelle mehr neu: Die Ziele
/// fehlen, und das eigene Flugzeug bleibt stehen. So war es mit dem
/// Minuszeichen und dem Zeichen für „ungefähr“.
#[test]
fn trf_007_map_labels_use_only_shipped_glyphs() {
    let shipped = |text: &str| text.chars().all(ofd_core::mapstyle::glyph_is_shipped);
    let mut seen = String::new();
    for name in ["gdl90-nachgestellt.capture", "flarm-nachgestellt.capture"] {
        let records = capture(name);
        let end = records.last().unwrap().time.as_secs_f64();
        // Einmal mit den eigenen Daten des Empfängers, einmal ohne sie und
        // dafür mit Höhe vom Gerät und QNH: Dann ist die Höhe geschätzt.
        for estimated in [false, true] {
            let records: Vec<Record> = records
                .iter()
                .filter(|record| match &record.payload {
                    Payload::Gdl90(datagram) => {
                        !estimated || !matches!(datagram.get(1), Some(0x0A | 0x0B))
                    }
                    Payload::Nmea(_) => true,
                })
                .cloned()
                .collect();
            for step in 1..=u32::try_from(end.ceil() as u64 * 2).unwrap() {
                let at = f64::from(step) / 2.0;
                let mut core = core();
                replay(&mut core, &records, at);
                if estimated {
                    let fix = device_fix(52.2036, 13.1579, Some(2650.0), at);
                    core.execute(Command::ReportPosition(fix)).unwrap();
                    core.execute(Command::SetQnh(Some(Qnh::from_hpa(1013.0).unwrap())))
                        .unwrap();
                }
                for feature in traffic_features(&core, at) {
                    for key in ["height", "name"] {
                        let text = feature["properties"][key].as_str().unwrap();
                        assert!(shipped(text), "{name}, {at} s: {key} = {text:?}");
                        seen.push_str(text);
                    }
                }
            }
        }
    }
    // Die Mitschnitte decken alles ab, was an einer Höhe stehen kann: beide
    // Vorzeichen, beide Pfeile und die Kennzeichnung einer Schätzung.
    for part in ["+", "–", "↑", "↓", "ca. "] {
        assert!(seen.contains(part), "{part:?} kommt nicht vor");
    }
}

/// TRF-007: Ohne eigene Höhe steht keine relative Höhe da. Mit der Höhe vom
/// Gerät und einem QNH ist sie geschätzt und so gekennzeichnet.
#[test]
fn trf_007_no_relative_height_without_own_altitude() {
    // Derselbe Mitschnitt ohne die Meldungen zum eigenen Flugzeug (Kennung
    // 10 und 11): ein Empfänger ohne eigene Position und Höhe.
    let records: Vec<Record> = capture("gdl90-nachgestellt.capture")
        .into_iter()
        .filter(|record| match &record.payload {
            Payload::Gdl90(datagram) => !matches!(datagram.get(1), Some(0x0A | 0x0B)),
            Payload::Nmea(_) => true,
        })
        .collect();
    let mut core = core();
    replay(&mut core, &records, 2.0);
    // Ohne eigene Position gibt es keine Entfernung, ohne Höhe keine
    // relative Höhe. Die Ziele stehen an ihrem Ort auf der Karte.
    let features = traffic_features(&core, 2.0);
    assert_eq!(features.len(), 5, "mit dem eigenen Flugzeug als Ziel");
    assert!(
        features
            .iter()
            .all(|feature| feature["properties"]["height"] == "")
    );

    // Das Gerät liefert Position und Höhe über dem Meer. Ohne QNH lässt
    // sich die Druckhöhe der Ziele damit nicht vergleichen.
    let fix = device_fix(52.2036, 13.1579, Some(2650.0), 2.0);
    assert_eq!(
        core.execute(Command::ReportPosition(fix)),
        Ok(Outcome::Done)
    );
    let features = traffic_features(&core, 2.0);
    assert_eq!(feature(&features, "DLH4AB")["properties"]["height"], "");
    let target = picture(&mut core, 2.0).unwrap();
    assert!(
        target
            .targets
            .iter()
            .all(|target| target.distance.is_some() || target.position.is_none())
    );

    // Mit QNH: Das Ziel fliegt in 3475 ft Druckhöhe, bei 1013 hPa also in
    // rund 3470 ft über dem Meer, 820 ft über den eigenen 2650 ft. Der Wert
    // ist geschätzt und trägt das Zeichen dafür.
    core.execute(Command::SetQnh(Some(Qnh::from_hpa(1013.0).unwrap())))
        .unwrap();
    let features = traffic_features(&core, 2.0);
    assert_eq!(
        feature(&features, "DLH4AB")["properties"]["height"],
        "ca. +800 ft ↓"
    );
    // In der Liste steht dieselbe Höhe mit dem Zeichen für „ungefähr“.
    let picture = picture(&mut core, 2.0).unwrap();
    let airliner = picture
        .targets
        .iter()
        .find(|target| target.label.as_deref() == Some("DLH4AB"))
        .unwrap();
    assert_eq!(height_label(airliner), "≈+800 ft ↓");
}

/// UX-040: Auch der Verkehrsempfänger kann zeigen, dass das Flugzeug
/// wirklich fliegt. Seine Position wird während der Simulation nicht zur
/// eigenen; meldet er aber über die Haltezeit hinweg Fahrt, endet die
/// Simulation von selbst, und danach gilt seine Position.
#[test]
fn ux_040_a_moving_receiver_ends_the_simulation() {
    let records = capture("gdl90-nachgestellt.capture");
    let last = records.last().unwrap().time.as_secs_f64();
    let mut core = core();
    core.execute(Command::StartSimulation { clock: clock(0.0) })
        .unwrap();
    core.execute(Command::AdvanceSimulation { time: seconds(0.5) })
        .unwrap();
    assert!(core.display(clock(0.5)).simulating);
    // Die ersten Sekunden: Die Simulation bleibt, das Flugzeug steht, wo
    // sie es hinstellt.
    replay(&mut core, &records, 2.0);
    core.execute(Command::AdvanceSimulation { time: seconds(2.0) })
        .unwrap();
    let state = core.display(clock(2.0));
    assert!(state.simulating && state.simulation.is_some());
    assert!(state.ownship.unwrap().simulated);
    // Der ganze Mitschnitt: Der Empfänger meldet durchgehend Fahrt.
    replay(&mut core, &records, last);
    let state = core.display(clock(last));
    assert!(!state.simulating && state.simulation.is_none());
    assert!(
        state
            .messages
            .iter()
            .any(|message| message.kind == MessageKind::SimulationEnded)
    );
    let ownship = state.ownship.expect("die Position des Empfängers gilt");
    assert!(!ownship.simulated);
    assert!(state.traffic.unwrap().position_from_receiver);
}
