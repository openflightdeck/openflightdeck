//! Das Verkehrsbild gegen nachgestellte Mitschnitte und gegen Unsinn.
//!
//! Die Mitschnitte in `fixtures/traffic/` sind erfunden und von
//! `tools/traffic-fixtures/make_captures.py` unabhängig vom Kern erzeugt:
//! Prüfsumme Bit für Bit, Entfernung und Peilung mit GeographicLib. Ein
//! echter Empfänger hat sie nicht gesendet.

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

use ofd_geo::LatLon;
use ofd_traffic::capture::{Payload, Record, parse_capture};
use ofd_traffic::gdl90::{crc16, decode_datagram, encode_frame};
use ofd_traffic::nmea::{LineBuffer, parse_sentence, with_checksum};
use ofd_traffic::{Reference, Target, TargetSource, Traffic, VerticalTrend};
use ofd_units::{AltitudeAmsl, FlightLevel, Qnh};
use serde_json::Value;

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/traffic")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn load(name: &str) -> (Vec<Record>, Value) {
    let records = parse_capture(&fixture(&format!("{name}.capture"))).unwrap();
    let expected = serde_json::from_str(&fixture(&format!("{name}.expected.json"))).unwrap();
    (records, expected)
}

/// Spielt den Mitschnitt bis einschließlich `until` ab.
fn replay(records: &[Record], until: Duration) -> Traffic {
    let mut traffic = Traffic::new();
    for record in records.iter().filter(|record| record.time <= until) {
        traffic.ingest_record(record);
    }
    traffic
}

fn seconds(value: &Value) -> Duration {
    Duration::from_secs_f64(value.as_f64().unwrap())
}

fn close(actual: Option<f64>, expected: &Value, tolerance: f64, what: &str) {
    match (actual, expected.as_f64()) {
        (Some(actual), Some(expected)) => assert!(
            (actual - expected).abs() <= tolerance,
            "{what}: {actual} statt {expected}"
        ),
        (None, None) => {}
        (actual, expected) => panic!("{what}: {actual:?} statt {expected:?}"),
    }
}

fn trend_name(trend: VerticalTrend) -> &'static str {
    match trend {
        VerticalTrend::Climbing => "climbing",
        VerticalTrend::Descending => "descending",
        VerticalTrend::Level => "level",
        VerticalTrend::Unknown => "unknown",
    }
}

/// Vergleicht die Ziele eines Prüfpunkts mit dem Verkehrsbild.
fn compare_targets(targets: &[Target], check: &Value, context: &str) {
    let expected = check["targets"].as_array().unwrap();
    assert_eq!(
        targets.len(),
        expected.len(),
        "{context}: {:?}",
        targets.iter().map(|t| t.label.clone()).collect::<Vec<_>>()
    );
    for want in expected {
        let label = want["label"].as_str().map(str::to_owned);
        let what = format!("{context} {label:?}");
        let target = targets
            .iter()
            .find(|target| target.label == label)
            .unwrap_or_else(|| panic!("{what} fehlt"));
        close(
            target.distance.map(|d| d.as_m()),
            &want["distance_m"],
            2.0,
            &format!("{what} Entfernung"),
        );
        close(
            target.bearing.map(|b| b.as_degrees()),
            &want["bearing_deg"],
            0.05,
            &format!("{what} Peilung"),
        );
        close(
            target.position.map(|p| p.lat()),
            &want["lat"],
            2.0e-5,
            &format!("{what} Breite"),
        );
        close(
            target.position.map(|p| p.lon()),
            &want["lon"],
            2.0e-5,
            &format!("{what} Länge"),
        );
        close(
            target.relative_vertical.map(|v| v.as_ft()),
            &want["relative_ft"],
            0.01,
            &format!("{what} relative Höhe"),
        );
        assert_eq!(
            target.vertical_is_estimate,
            want["estimate"].as_bool().unwrap(),
            "{what}"
        );
        assert_eq!(
            trend_name(target.trend),
            want["trend"].as_str().unwrap(),
            "{what}"
        );
        close(
            target.track.map(|t| t.as_degrees()),
            &want["track_deg"],
            0.01,
            &format!("{what} Kurs"),
        );
        close(
            target.ground_speed.map(|s| s.as_kt()),
            &want["ground_speed_kt"],
            0.01,
            &format!("{what} Geschwindigkeit"),
        );
        close(
            Some(target.age.as_secs_f64()),
            &want["age_s"],
            0.001,
            &format!("{what} Alter"),
        );
        if let Some(on_ground) = want["on_ground"].as_bool() {
            assert_eq!(target.on_ground, on_ground, "{what}");
        }
        if let Some(no_track) = want["no_track"].as_bool() {
            assert_eq!(target.no_track, no_track, "{what}");
        }
        if let Some(alarm) = want["alarm_level"].as_u64() {
            assert_eq!(u64::from(target.alarm_level), alarm, "{what}");
        }
    }
    // Das nächste Ziel steht vorn, Ziele ohne Entfernung am Ende.
    let distances: Vec<f64> = targets
        .iter()
        .map(|target| target.distance.map_or(f64::INFINITY, |d| d.as_m()))
        .collect();
    assert!(distances.is_sorted(), "{context}: {distances:?}");
}

fn compare_own(traffic: &Traffic, check: &Value, now: Duration, context: &str) {
    let own = &check["own"];
    let fix = traffic.receiver_fix(now).unwrap();
    close(Some(fix.position.lat()), &own["lat"], 1e-6, context);
    close(Some(fix.position.lon()), &own["lon"], 1e-6, context);
    close(
        fix.pressure_altitude.map(|l| l.as_pressure_altitude_ft()),
        &own["pressure_altitude_ft"],
        0.01,
        context,
    );
    close(
        fix.altitude.map(|a| a.as_ft()),
        &own["altitude_ft"],
        0.01,
        context,
    );
    close(
        fix.track.map(|t| t.as_degrees()),
        &own["track_deg"],
        0.01,
        context,
    );
    close(
        fix.ground_speed.map(|s| s.as_kt()),
        &own["ground_speed_kt"],
        0.01,
        context,
    );
    close(Some(fix.age.as_secs_f64()), &own["age_s"], 0.001, context);
}

/// TRF-001: Eigene Position und Verkehr aus einem nachgestellten
/// GDL90-Mitschnitt, wie ein Stratux ihn sendet.
#[test]
fn trf_001_gdl90_capture_gives_ownship_and_traffic() {
    let (records, expected) = load("gdl90-nachgestellt");
    for check in expected["checks"].as_array().unwrap() {
        let now = seconds(&check["time_s"]);
        let context = format!("t={now:?}");
        let traffic = replay(&records, now);
        compare_own(&traffic, check, now, &context);
        let targets = traffic.targets(&traffic.reference(now), now);
        compare_targets(&targets, check, &context);
        assert!(
            targets
                .iter()
                .all(|target| target.source == TargetSource::Gdl90)
        );
        let status = traffic.status(now);
        assert!(status.connected);
        assert_eq!(status.gps_valid, Some(true));
        assert_eq!(
            status.name.as_deref(),
            expected["device_name"].as_str(),
            "{context}"
        );
        assert_eq!(status.rejected, 0);
        // Das Echo des eigenen Transponders zählt im Gerät, ist aber kein
        // Ziel.
        assert_eq!(status.targets, targets.len() + 1);
    }
}

/// TRF-004: Ziele haben Entfernung, Peilung und relative Höhe; was der
/// Empfänger zehn Sekunden nicht meldet, verschwindet; das eigene Flugzeug
/// ist kein Ziel.
#[test]
fn trf_004_targets_expire_and_ownship_is_excluded() {
    let (records, expected) = load("gdl90-nachgestellt");
    // DMXYZ wird bis Sekunde 2 gemeldet: bei 12,0 noch da, bei 12,1 weg.
    let last = Duration::from_secs(14);
    let traffic = replay(&records, last);
    let has = |traffic: &Traffic, now: Duration| {
        traffic
            .targets(&traffic.reference(now), now)
            .iter()
            .any(|target| target.label.as_deref() == Some("DMXYZ"))
    };
    let early = replay(&records, Duration::from_secs(12));
    assert!(has(&early, Duration::from_secs(12)));
    assert!(!has(&early, Duration::from_millis(12_100)));
    assert!(!has(&traffic, last));
    // Das eigene Flugzeug (3D1234, DEABC) ist nie unter den Zielen.
    for second in 0..=14 {
        let now = Duration::from_secs(second);
        let traffic = replay(&records, now);
        assert!(
            traffic
                .targets(&traffic.reference(now), now)
                .iter()
                .all(|target| target.label.as_deref() != Some("DEABC")),
            "t={second}"
        );
    }
    // Nach dem Ende des Mitschnitts: keine Ziele, keine eigene Position,
    // nicht mehr verbunden.
    let silent = seconds(&expected["silent_after_s"]);
    assert!(
        traffic
            .targets(&traffic.reference(silent), silent)
            .is_empty()
    );
    assert_eq!(traffic.receiver_fix(silent), None);
    let status = traffic.status(silent);
    assert!(!status.connected);
    assert_eq!(status.targets, 0);
    assert_eq!(status.last_heard, Some(silent - last));
}

/// TRF-004: Ohne eigene Druckhöhe ist die relative Höhe eine Schätzung
/// über QNH und GPS-Höhe und so gekennzeichnet; ohne beides fehlt sie.
#[test]
fn trf_004_relative_height_without_own_pressure_altitude() {
    let (records, _) = load("gdl90-nachgestellt");
    let now = Duration::from_millis(2500);
    let traffic = replay(&records, now);
    let own = traffic.receiver_fix(now).unwrap();
    let find = |reference: &Reference| {
        traffic
            .targets(reference, now)
            .into_iter()
            .find(|target| target.label.as_deref() == Some("DEXYZ"))
            .unwrap()
    };

    // Genau: Ziel auf 2300 ft, selbst auf 2500 ft Druckhöhe.
    let exact = find(&traffic.reference(now));
    assert_eq!(exact.relative_vertical.unwrap().as_ft(), -200.0);
    assert!(!exact.vertical_is_estimate);

    // Geschätzt: Bei QNH 1013,25 sind 2300 ft Druckhöhe 2300 ft über dem
    // Meer; selbst 2650 ft nach GPS.
    let estimated = find(&Reference {
        position: Some(own.position),
        pressure_altitude: None,
        altitude: Some(AltitudeAmsl::from_ft(2650.0).unwrap()),
        qnh: Some(Qnh::STANDARD),
    });
    assert!((estimated.relative_vertical.unwrap().as_ft() + 350.0).abs() < 1e-6);
    assert!(estimated.vertical_is_estimate);
    // Bei QNH 1003 liegt dieselbe Druckfläche rund 280 ft tiefer.
    let low = find(&Reference {
        position: Some(own.position),
        pressure_altitude: None,
        altitude: Some(AltitudeAmsl::from_ft(2650.0).unwrap()),
        qnh: Some(Qnh::from_hpa(1003.0).unwrap()),
    });
    let relative = low.relative_vertical.unwrap().as_ft();
    assert!((-640.0..-620.0).contains(&relative), "{relative}");

    // Ohne QNH oder ohne eigene Höhe: keine relative Höhe, nichts geraten.
    let unknown = find(&Reference {
        position: Some(own.position),
        pressure_altitude: None,
        altitude: Some(AltitudeAmsl::from_ft(2650.0).unwrap()),
        qnh: None,
    });
    assert_eq!(unknown.relative_vertical, None);
    assert!(!unknown.vertical_is_estimate);
    // Ohne eigene Position: keine Entfernung, aber die relative Höhe aus
    // den Druckhöhen bleibt.
    let nowhere = find(&Reference {
        position: None,
        pressure_altitude: Some(FlightLevel::from_pressure_altitude_ft(2500.0).unwrap()),
        altitude: None,
        qnh: None,
    });
    assert_eq!(nowhere.distance, None);
    assert_eq!(nowhere.bearing, None);
    assert_eq!(nowhere.relative_vertical.unwrap().as_ft(), -200.0);
}

/// TRF-002 und TRF-003: Ziele aus einem nachgestellten FLARM-Mitschnitt mit
/// relativer Höhe samt Vorzeichen; das Ziel mit `NoTrack` erscheint ohne
/// Kennung und gekennzeichnet.
#[test]
fn trf_002_flarm_capture_gives_targets_with_signed_relative_height() {
    let (records, expected) = load("flarm-nachgestellt");
    for check in expected["checks"].as_array().unwrap() {
        let now = seconds(&check["time_s"]);
        let context = format!("t={now:?}");
        let traffic = replay(&records, now);
        compare_own(&traffic, check, now, &context);
        let targets = traffic.targets(&traffic.reference(now), now);
        compare_targets(&targets, check, &context);
        let status = traffic.status(now);
        assert!(status.connected);
        assert_eq!(status.gps_valid, Some(true));
        assert_eq!(status.rejected, 0);
        let flarm = status.flarm.unwrap();
        assert_eq!(
            u64::from(flarm.alarm_level),
            check["flarm_alarm_level"].as_u64().unwrap()
        );

        // TRF-003: Genau ein Ziel will nicht verfolgt werden. Es ist da,
        // mit Lage und Höhe, aber ohne Kennung.
        let hidden: Vec<&Target> = targets.iter().filter(|target| target.no_track).collect();
        assert_eq!(hidden.len(), 1, "{context}");
        assert_eq!(hidden[0].label, None);
        assert!(hidden[0].position.is_some());
        assert!((hidden[0].relative_vertical.unwrap().as_m() - 20.0).abs() < 1e-9);
        for target in &targets {
            let text = format!("{target:?}");
            assert!(!text.contains("DDA111"), "{text}");
        }
    }
    let silent = seconds(&expected["silent_after_s"]);
    let traffic = replay(&records, silent);
    assert!(
        traffic
            .targets(&traffic.reference(silent), silent)
            .is_empty()
    );
    assert_eq!(traffic.status(silent).flarm, None);
}

/// TRF-004: Dieselbe ICAO-Adresse aus GDL90 und aus FLARM ist ein Ziel,
/// nicht zwei; das Verkehrsbild ist begrenzt.
#[test]
fn trf_004_one_aircraft_is_one_target_and_the_picture_is_bounded() {
    let (gdl90, _) = load("gdl90-nachgestellt");
    let (flarm, _) = load("flarm-nachgestellt");
    let now = Duration::from_millis(1500);
    let mut traffic = Traffic::new();
    for record in gdl90.iter().chain(&flarm).filter(|r| r.time <= now) {
        traffic.ingest_record(record);
    }
    let targets = traffic.targets(&traffic.reference(now), now);
    // 3D5678 (DEXYZ) und 4B1A2C kommen in beiden Mitschnitten vor.
    let same: Vec<&Target> = targets
        .iter()
        .filter(|target| matches!(target.label.as_deref(), Some("DEXYZ" | "3D5678")))
        .collect();
    assert_eq!(same.len(), 1);
    assert_eq!(
        targets
            .iter()
            .filter(|target| target.label.as_deref() == Some("4B1A2C"))
            .count(),
        1
    );

    // Tausend verschiedene Ziele: 512 bleiben, der Rest ist gezählt.
    let mut crowded = Traffic::new();
    for index in 0..1000_u32 {
        let sentence = with_checksum(&format!(
            "PFLAA,0,{},100,10,2,{:06X},90,,20,0.0,1",
            index + 1,
            0x00DD_0000 + index
        ));
        crowded.ingest_nmea(&sentence, Duration::ZERO).unwrap();
    }
    let status = crowded.status(Duration::ZERO);
    assert_eq!(status.targets, 512);
    assert_eq!(status.dropped_targets, 488);
    // Ein bekanntes Ziel wird auch im vollen Bild aktualisiert.
    crowded
        .ingest_nmea(
            &with_checksum("PFLAA,3,1,100,10,2,DD0000,90,,20,0.0,1"),
            Duration::from_secs(1),
        )
        .unwrap();
    let nearest = &crowded.targets(&Reference::default(), Duration::from_secs(1))[0];
    assert_eq!(nearest.alarm_level, 3);
}

/// TRF-006: Die eigene Position des Empfängers gilt drei Sekunden; die
/// geometrische Höhe aus GDL90 ist nur dann eine Höhe über dem Meer, wenn
/// das Gerät es sagt.
#[test]
fn trf_006_receiver_position_is_current_or_absent() {
    let (records, _) = load("gdl90-nachgestellt");
    let last = Duration::from_secs(14);
    let traffic = replay(&records, last);
    assert!(traffic.receiver_fix(last).is_some());
    assert!(traffic.receiver_fix(Duration::from_secs(17)).is_some());
    assert_eq!(traffic.receiver_fix(Duration::from_millis(17_100)), None);
    let fix = traffic.receiver_fix(last).unwrap();
    // NACp 10: besser als 10 m.
    assert_eq!(fix.horizontal_accuracy.unwrap().as_m(), 10.0);

    // Derselbe Mitschnitt ohne die Vorstellung des Geräts: Der Bezug der
    // geometrischen Höhe ist dann das Ellipsoid, und es gibt keine Höhe
    // über dem Meer.
    let mut anonymous = Traffic::new();
    for record in &records {
        let is_device =
            matches!(&record.payload, Payload::Gdl90(bytes) if bytes.get(1) == Some(&0x65));
        if !is_device {
            anonymous.ingest_record(record);
        }
    }
    let fix = anonymous.receiver_fix(last).unwrap();
    assert_eq!(fix.altitude, None);
    assert!(fix.pressure_altitude.is_some());
    assert_eq!(anonymous.status(last).name, None);

    // Ein Empfänger ohne eigene Position liefert keine.
    let mut blind = Traffic::new();
    blind
        .ingest_nmea(
            &with_checksum("GPGGA,123519,,,,,0,00,,,M,,M,,"),
            Duration::ZERO,
        )
        .unwrap();
    blind
        .ingest_nmea(&with_checksum("PFLAU,0,0,0,1,0,,0,,,"), Duration::ZERO)
        .unwrap();
    assert_eq!(blind.receiver_fix(Duration::ZERO), None);
    assert_eq!(blind.status(Duration::ZERO).gps_valid, Some(false));
    // Eine FLARM-Lage ohne eigene Position hat Entfernung und Peilung,
    // aber keinen Ort auf der Karte.
    blind
        .ingest_nmea(
            &with_checksum("PFLAA,0,-500,800,-120,2,DD8F12,90,,30,0.0,1"),
            Duration::ZERO,
        )
        .unwrap();
    let target = &blind.targets(&Reference::default(), Duration::ZERO)[0];
    assert_eq!(target.position, None);
    assert!((target.distance.unwrap().as_m() - 943.398).abs() < 0.001);
    assert!((target.bearing.unwrap().as_degrees() - 122.005).abs() < 0.001);
    // Mit einer Position von außen (GPS des Geräts) bekommt es einen Ort.
    let here = Reference {
        position: Some(LatLon::new(52.2036, 13.1564).unwrap()),
        ..Reference::default()
    };
    let placed = &blind.targets(&here, Duration::ZERO)[0];
    let position = placed.position.unwrap();
    assert!(position.lat() < 52.2036 && position.lon() > 13.1564);
}

/// Eine kleine, feste Folge von Pseudozufallszahlen (xorshift64*).
struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, limit: usize) -> usize {
        usize::try_from(self.next() % u64::try_from(limit.max(1)).unwrap()).unwrap()
    }

    fn byte(&mut self) -> u8 {
        u8::try_from(self.below(256)).unwrap()
    }
}

/// TRF-001 und TRF-002: Die Leser und das Verkehrsbild überstehen
/// verstümmelte Rahmen, verstümmelte Sätze und beliebige Bytes ohne
/// Absturz.
#[test]
fn trf_001_parsers_survive_fuzzing() {
    let (gdl90, _) = load("gdl90-nachgestellt");
    let (flarm, _) = load("flarm-nachgestellt");
    let datagrams: Vec<&Vec<u8>> = gdl90
        .iter()
        .filter_map(|record| match &record.payload {
            Payload::Gdl90(bytes) => Some(bytes),
            Payload::Nmea(_) => None,
        })
        .collect();
    let sentences: Vec<&String> = flarm
        .iter()
        .filter_map(|record| match &record.payload {
            Payload::Nmea(line) => Some(line),
            Payload::Gdl90(_) => None,
        })
        .collect();
    let mut random = Random(0x0FD_7EAF_F1C0);
    let mut traffic = Traffic::new();
    let mut lines = LineBuffer::new();
    for round in 0..30_000_u64 {
        let now = Duration::from_millis(round * 10);
        // Ein Rahmen mit gekippten, gelöschten oder eingefügten Bytes.
        let mut datagram = datagrams[random.below(datagrams.len())].clone();
        for _ in 0..random.below(4) {
            let at = random.below(datagram.len());
            match random.below(3) {
                0 => datagram[at] = random.byte(),
                1 => {
                    datagram.remove(at);
                    if datagram.is_empty() {
                        datagram.push(0x7E);
                    }
                }
                _ => datagram.insert(at, random.byte()),
            }
        }
        let _ = traffic.ingest_gdl90(&datagram, now);
        // Derselbe Inhalt mit neu gerechneter Prüfsumme kommt bis in die
        // Auswertung der Meldung.
        if datagram.len() > 4 {
            let _ = traffic.ingest_gdl90(&encode_frame(&datagram[1..datagram.len() - 3]), now);
        }

        // Ein Satz mit vertauschten, gelöschten oder ersetzten Feldern
        // und richtiger Prüfsumme.
        let sentence = sentences[random.below(sentences.len())];
        let data = sentence
            .trim_start_matches('$')
            .rsplit_once('*')
            .map_or("", |(data, _)| data);
        let mut fields: Vec<String> = data.split(',').map(str::to_owned).collect();
        for _ in 0..random.below(4) {
            let at = random.below(fields.len());
            match random.below(5) {
                0 => fields[at] = String::new(),
                1 => fields[at] = "-99999999999".to_owned(),
                2 => fields[at] = (random.next() % 100_000).to_string(),
                3 => {
                    fields.remove(at);
                    if fields.is_empty() {
                        fields.push(String::new());
                    }
                }
                _ => {
                    let other = random.below(fields.len());
                    fields.swap(at, other);
                }
            }
        }
        let _ = traffic.ingest_nmea(&with_checksum(&fields.join(",")), now);

        let reference = traffic.reference(now);
        let targets = traffic.targets(&reference, now);
        assert!(targets.len() <= 512);
        let _ = traffic.status(now);
        let _ = traffic.receiver_fix(now);
    }
    // Beliebige Bytes als Datagramm, als Satz und als Datenstrom.
    for _ in 0..50_000 {
        let length = random.below(200);
        let bytes: Vec<u8> = (0..length).map(|_| random.byte()).collect();
        for result in decode_datagram(&bytes) {
            let _ = result;
        }
        let _ = crc16(&bytes);
        let text = String::from_utf8_lossy(&bytes);
        let _ = parse_sentence(&text);
        for line in lines.push(&bytes) {
            let _ = traffic.ingest_nmea(&line, Duration::ZERO);
        }
        let _ = parse_capture(&text);
    }
}
