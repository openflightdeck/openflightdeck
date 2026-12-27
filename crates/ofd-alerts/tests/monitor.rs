//! Nachweise für die Warnlogik mit erfundenen Lufträumen und einem
//! simulierten Flugzeug: ALR-001 bis ALR-003, ALR-005 bis ALR-008 und
//! ALR-011.
//!
//! Die Lufträume hier sind Geometrie, keine Luftfahrtdaten. Flüge durch
//! echte Lufträume prüft `fixture_flights.rs` (ALR-004).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{
    Aircraft, World, airspace, alert_for, amsl, center, circle, ctr, level_of, meters, offset,
    secs, square, utc,
};
use ofd_alerts::{
    AlertLevel, AlertMonitor, AlertSettings, HOLD, Monitoring, REARM, STALE, START_HOLD,
    SURE_SPEED_KT, Standby, VerticalRelation, highest_level,
};
use ofd_geo::VerticalLimit;
use ofd_navdata::{Airspace, AirspaceClass, AirspaceKind, Source, UtcTime};
use ofd_units::{Distance, FlightLevel};

/// Meter je Sekunde bei einem Knoten.
const MPS_PER_KT: f64 = 1852.0 / 3600.0;

/// Zeitpunkt, zu dem ein Flugzeug auf geradem Kurs seitlich in `airspace`
/// eintritt, auf 0,05 s genau; `None`, wenn das binnen `limit` Sekunden nicht
/// geschieht.
fn actual_entry(mut aircraft: Aircraft, airspace: &Airspace, limit: f64) -> Option<f64> {
    let step = 0.05;
    let mut time = 0.0;
    while time <= limit {
        if airspace.shape.volume().contains_lateral(aircraft.position) {
            return Some(time);
        }
        aircraft.advance(step);
        time += step;
    }
    None
}

/// ALR-001: Die Zeit bis zum Eintritt stimmt mit dem simulierten Flug auf
/// 5 s überein, aus jeder Richtung und bei jeder Geschwindigkeit.
#[test]
fn alr_001_time_to_entry_matches_the_simulated_flight() {
    let zone = ctr("ALPHA", square(center(), 5000.0));
    let round = ctr("RUND", circle(offset(center(), 30_000.0, 20_000.0), 6000.0));
    let world = World::new(vec![Arc::clone(&zone), Arc::clone(&round)]);

    let cases = [
        // Von Westen genau auf die Kante zu.
        ("ALPHA", offset(center(), -25_000.0, 0.0), 90.0, 100.0),
        // Schräg auf eine Ecke zu.
        ("ALPHA", offset(center(), -20_000.0, -22_000.0), 42.0, 140.0),
        // Langsam von Norden.
        ("ALPHA", offset(center(), 1000.0, 15_000.0), 180.0, 60.0),
        // Schnell und schräg in den Kreis.
        ("RUND", offset(center(), 5000.0, 12_000.0), 68.0, 180.0),
        // Streifender Einflug in den Kreis.
        ("RUND", offset(center(), 12_000.0, 14_800.0), 90.0, 90.0),
    ];
    let mut worst: f64 = 0.0;
    for (name, start, track, speed) in cases {
        let target = if name == "ALPHA" { &zone } else { &round };
        let aircraft = Aircraft::at(start, track, speed, 2000.0);
        let entry = actual_entry(aircraft, target, 1200.0)
            .unwrap_or_else(|| panic!("{name}: der Flug erreicht den Luftraum nicht"));
        assert!(
            entry > 200.0,
            "{name}: Eintritt nach {entry} s ist zu früh für den Test"
        );

        let mut monitor = AlertMonitor::default();
        let mut flying = aircraft;
        let mut compared = 0;
        let mut time = 0.0;
        while time < entry {
            world.feed(&mut monitor, &flying.observation(time));
            if let Some(alert) = alert_for(&monitor, time, name) {
                let predicted = alert.time_to_entry.unwrap().as_secs_f64();
                let error = (predicted - (entry - time)).abs();
                assert!(
                    error < 5.0,
                    "{name}: bei {time} s vorhergesagt {predicted} s, tatsächlich {} s",
                    entry - time
                );
                worst = worst.max(error);
                compared += 1;
                // Die Strecke passt zur Zeit.
                let distance = alert.distance_to_entry.unwrap().as_m();
                assert!((distance - predicted * speed * MPS_PER_KT).abs() < 1.0);
            }
            flying.advance(1.0);
            time += 1.0;
        }
        // Ab drei Minuten vor dem Eintritt gibt es in jeder Sekunde eine
        // Vorhersage.
        assert!(compared >= 178, "{name}: nur {compared} Vorhersagen");
    }
    // Gefordert sind 5 s; tatsächlich liegt die Abweichung weit darunter.
    assert!(worst < 0.5, "größte Abweichung {worst} s");
}

/// ALR-001: Zwischen zwei Fixen zählt die Zeit bis zum Eintritt weiter
/// herunter.
#[test]
fn alr_001_countdown_continues_between_fixes() {
    let world = World::new(vec![ctr("ALPHA", square(center(), 5000.0))]);
    let mut monitor = AlertMonitor::default();
    // 100 kt, 5144 m vor der Kante: 100 s bis zum Eintritt.
    let aircraft = Aircraft::at(offset(center(), -10_144.4, 0.0), 90.0, 100.0, 2000.0);
    world.feed(&mut monitor, &aircraft.observation(50.0));
    let at = |time: f64| {
        alert_for(&monitor, time, "ALPHA")
            .unwrap()
            .time_to_entry
            .unwrap()
            .as_secs_f64()
    };
    assert!((at(50.0) - 100.0).abs() < 0.1);
    assert!((at(50.5) - 99.5).abs() < 0.1);
    assert!((at(50.9) - 99.1).abs() < 0.1);
}

/// Fliegt geradeaus und liefert je Sekunde die gezeigte Stufe für `name`.
fn levels_on_approach(
    world: &World,
    monitor: &mut AlertMonitor,
    mut aircraft: Aircraft,
    name: &str,
    seconds: u32,
) -> Vec<Option<AlertLevel>> {
    let mut levels = Vec::new();
    for second in 0..seconds {
        let time = f64::from(second);
        world.feed(monitor, &aircraft.observation(time));
        levels.push(level_of(monitor, time, name));
        aircraft.advance(1.0);
    }
    levels
}

/// Die Sekunde, in der `level` zum ersten Mal gezeigt wird.
fn first(levels: &[Option<AlertLevel>], level: AlertLevel) -> Option<usize> {
    levels.iter().position(|shown| *shown == Some(level))
}

/// ALR-002: Hinweis, Vorsicht und Warnung folgen aus der Zeit bis zum
/// Eintritt; nur die Warnung löst einen Ton aus, und nur einmal.
#[test]
fn alr_002_three_levels_by_time_to_entry() {
    let world = World::new(vec![ctr("ALPHA", square(center(), 5000.0))]);
    // 100 kt sind 51,44 m/s: 20 000 m bis zur Kante sind 388,8 s.
    let aircraft = Aircraft::at(offset(center(), -25_000.0, 0.0), 90.0, 100.0, 2000.0);
    let entry = 20_000.0 / (100.0 * MPS_PER_KT);

    let mut monitor = AlertMonitor::default();
    let mut sounds = Vec::new();
    let mut flying = aircraft;
    let mut levels = Vec::new();
    for second in 0..450 {
        let time = f64::from(second);
        world.feed(&mut monitor, &flying.observation(time));
        levels.push(level_of(&monitor, time, "ALPHA"));
        sounds.push(monitor.sounds());
        flying.advance(1.0);
    }

    let expect = |level: AlertLevel, before_entry: f64| {
        let shown = first(&levels, level).unwrap() as f64;
        let due = entry - before_entry;
        assert!(
            (shown - due).abs() <= 1.0,
            "{level:?} bei {shown} s, erwartet bei {due} s"
        );
    };
    expect(AlertLevel::Notice, 180.0);
    expect(AlertLevel::Caution, 120.0);
    expect(AlertLevel::Warning, 60.0);
    // Vorher nichts, und die Stufe fällt bis zum Eintritt nie zurück.
    assert!(levels.iter().take(200).all(Option::is_none));
    let shown: Vec<AlertLevel> = levels.iter().flatten().copied().collect();
    assert!(shown.windows(2).all(|pair| pair[0] <= pair[1]));
    // Im Luftraum bleibt die Warnung stehen, und das Flugzeug gilt als darin.
    assert_eq!(levels[420], Some(AlertLevel::Warning));
    let inside = alert_for(&monitor, 449.0, "ALPHA").unwrap();
    assert!(inside.inside);
    assert_eq!(inside.time_to_entry, Some(Duration::ZERO));

    // Genau ein Ton, in der Sekunde der Warnung.
    let warned = first(&levels, AlertLevel::Warning).unwrap();
    assert_eq!(sounds[warned - 1], 0);
    assert_eq!(sounds[warned], 1);
    assert_eq!(sounds[449], 1);
}

/// ALR-002: Mit anderen Schwellen kommen die Stufen entsprechend früher
/// oder später.
#[test]
fn alr_002_thresholds_shift_the_levels() {
    let world = World::new(vec![ctr("ALPHA", square(center(), 5000.0))]);
    let aircraft = Aircraft::at(offset(center(), -35_000.0, 0.0), 90.0, 100.0, 2000.0);
    let entry = 30_000.0 / (100.0 * MPS_PER_KT);
    let settings = AlertSettings::new(
        secs(300.0),
        secs(90.0),
        secs(30.0),
        Distance::from_ft(200.0).unwrap(),
    )
    .unwrap();
    let mut monitor = AlertMonitor::new(settings);
    let levels = levels_on_approach(&world, &mut monitor, aircraft, "ALPHA", 600);
    for (level, before) in [
        (AlertLevel::Notice, 300.0),
        (AlertLevel::Caution, 90.0),
        (AlertLevel::Warning, 30.0),
    ] {
        let shown = first(&levels, level).unwrap() as f64;
        assert!(
            (shown - (entry - before)).abs() <= 1.0,
            "{level:?}: {shown}"
        );
    }
}

/// ALR-002 und ALR-006: Eine TMZ bringt es höchstens auf Vorsicht, ein
/// Fallschirmsprunggebiet auf einen Hinweis; beide lösen keinen Ton aus.
/// Ein FIS-Sektor und Luftraum E warnen gar nicht.
#[test]
fn alr_002_level_is_capped_by_the_kind_of_airspace() {
    let shape = || square(center(), 5000.0);
    let unlimited = VerticalLimit::Amsl(amsl(10_000.0));
    let world = World::new(vec![
        airspace(
            "TMZ",
            AirspaceKind::Tmz,
            AirspaceClass::E,
            shape(),
            VerticalLimit::Ground,
            unlimited,
        ),
        airspace(
            "SPRUNG",
            AirspaceKind::SportingActivity,
            AirspaceClass::Unclassified,
            shape(),
            VerticalLimit::Ground,
            unlimited,
        ),
        airspace(
            "FIS",
            AirspaceKind::FisSector,
            AirspaceClass::Unclassified,
            shape(),
            VerticalLimit::Ground,
            unlimited,
        ),
        airspace(
            "ECHO",
            AirspaceKind::Other,
            AirspaceClass::E,
            shape(),
            VerticalLimit::Ground,
            unlimited,
        ),
        airspace(
            "EDR",
            AirspaceKind::Restricted,
            AirspaceClass::Unclassified,
            shape(),
            VerticalLimit::Ground,
            unlimited,
        ),
    ]);
    let mut monitor = AlertMonitor::default();
    let mut aircraft = Aircraft::at(offset(center(), -25_000.0, 0.0), 90.0, 100.0, 2000.0);
    let mut highest: std::collections::BTreeMap<String, AlertLevel> = Default::default();
    let mut sounds_before_edr = 0;
    for second in 0..450 {
        let time = f64::from(second);
        world.feed(&mut monitor, &aircraft.observation(time));
        for alert in monitor.alerts(secs(time)) {
            let entry = highest
                .entry(alert.airspace.name.clone())
                .or_insert(alert.level);
            *entry = (*entry).max(alert.level);
        }
        if level_of(&monitor, time, "EDR") != Some(AlertLevel::Warning) {
            sounds_before_edr = monitor.sounds();
        }
        aircraft.advance(1.0);
    }
    assert_eq!(highest.get("TMZ"), Some(&AlertLevel::Caution));
    assert_eq!(highest.get("SPRUNG"), Some(&AlertLevel::Notice));
    assert_eq!(highest.get("EDR"), Some(&AlertLevel::Warning));
    assert_eq!(highest.get("FIS"), None);
    assert_eq!(highest.get("ECHO"), None);
    // Der einzige Ton gehört zum Beschränkungsgebiet.
    assert_eq!(sounds_before_edr, 0);
    assert_eq!(monitor.sounds(), 1);

    // Die höchste Stufe steht vorn.
    let order: Vec<String> = monitor
        .alerts(secs(449.0))
        .iter()
        .map(|alert| alert.airspace.name.clone())
        .collect();
    assert_eq!(order, ["EDR", "TMZ", "SPRUNG"]);
}

/// ALR-006: Jede Art und jede Klasse hat eine festgelegte höchste Stufe.
#[test]
fn alr_006_every_kind_and_class_has_a_level() {
    let with = |kind: AirspaceKind, class: AirspaceClass| {
        highest_level(&airspace(
            "X",
            kind,
            class,
            square(center(), 1000.0),
            VerticalLimit::Ground,
            VerticalLimit::Unlimited,
        ))
    };
    use AirspaceKind as K;
    let unclassified = AirspaceClass::Unclassified;
    for kind in [
        K::Ctr,
        K::MilitaryCtr,
        K::Restricted,
        K::Prohibited,
        K::Tra,
        K::Tsa,
    ] {
        assert_eq!(
            with(kind, unclassified),
            Some(AlertLevel::Warning),
            "{kind:?}"
        );
    }
    for kind in [
        K::Tmz,
        K::Rmz,
        K::Atz,
        K::Matz,
        K::HelicopterTrafficZone,
        K::TrafficInformationZone,
        K::TrafficInformationArea,
        K::Danger,
        K::Adiz,
    ] {
        assert_eq!(
            with(kind, unclassified),
            Some(AlertLevel::Caution),
            "{kind:?}"
        );
        assert_eq!(
            with(kind, AirspaceClass::E),
            Some(AlertLevel::Caution),
            "{kind:?}"
        );
    }
    for kind in [
        K::SportingActivity,
        K::ProtectedArea,
        K::LowOverflightRestriction,
        K::AlertArea,
        K::WarningArea,
        K::MilitaryTrainingArea,
        K::MilitaryTrainingRoute,
        K::MilitaryRoute,
        K::TransponderSetting,
        K::Unknown,
    ] {
        assert_eq!(
            with(kind, unclassified),
            Some(AlertLevel::Notice),
            "{kind:?}"
        );
    }
    for kind in [
        K::Other,
        K::Tma,
        K::Airway,
        K::GlidingSector,
        K::ControlArea,
        K::FeedingRoute,
        K::VfrSector,
        K::LowerTrafficArea,
        K::UpperTrafficArea,
    ] {
        for class in [
            AirspaceClass::E,
            AirspaceClass::F,
            AirspaceClass::G,
            unclassified,
        ] {
            assert_eq!(with(kind, class), None, "{kind:?} {class:?}");
        }
        // Die Klasse entscheidet, wo die Art nichts sagt.
        for class in [
            AirspaceClass::A,
            AirspaceClass::B,
            AirspaceClass::C,
            AirspaceClass::D,
        ] {
            assert_eq!(
                with(kind, class),
                Some(AlertLevel::Warning),
                "{kind:?} {class:?}"
            );
        }
        assert_eq!(with(kind, AirspaceClass::Unknown), Some(AlertLevel::Notice));
    }
    // Großräumige Gebiete warnen nie, gleich welche Klasse die Quelle nennt.
    for kind in [K::Fir, K::Uir, K::FisSector, K::AccSector] {
        for class in [
            AirspaceClass::C,
            AirspaceClass::G,
            AirspaceClass::Unknown,
            unclassified,
        ] {
            assert_eq!(with(kind, class), None, "{kind:?} {class:?}");
        }
    }
    // Was nur nach NOTAM, auf Anfrage oder bei Bedarf aktiv ist, bringt es
    // höchstens auf Vorsicht.
    for flag in 0..3 {
        let mut area = (*airspace(
            "X",
            K::Restricted,
            unclassified,
            square(center(), 1000.0),
            VerticalLimit::Ground,
            VerticalLimit::Unlimited,
        ))
        .clone();
        assert_eq!(highest_level(&area), Some(AlertLevel::Warning));
        match flag {
            0 => area.activation.by_notam = true,
            1 => area.activation.on_request = true,
            _ => area.activation.on_demand = true,
        }
        assert_eq!(highest_level(&area), Some(AlertLevel::Caution), "{flag}");
        area.kind = K::SportingActivity;
        assert_eq!(highest_level(&area), Some(AlertLevel::Notice), "{flag}");
        area.kind = K::GlidingSector;
        assert_eq!(highest_level(&area), None, "{flag}");
    }
    // Eine TMZ in Luftraum D ist zuerst Luftraum D.
    assert_eq!(with(K::Tmz, AirspaceClass::D), Some(AlertLevel::Warning));
    // Jede Art ist oben einsortiert.
    for kind in AirspaceKind::ALL {
        let _ = with(*kind, unclassified);
    }
}

/// ALR-006: Ein befristeter Luftraum warnt nur innerhalb seiner Befristung.
#[test]
fn alr_006_expired_airspace_does_not_warn() {
    let mut expired = (*ctr("ALT", square(center(), 5000.0))).clone();
    expired.active_until = Some(UtcTime::parse("2026-11-01T00:00:00Z").unwrap());
    let mut future = (*ctr("KOMMT", square(center(), 5000.0))).clone();
    future.origin.record_id = "test-KOMMT".to_owned();
    future.active_from = Some(UtcTime::parse("2026-12-24T00:00:00Z").unwrap());
    let mut current = (*ctr("JETZT", square(center(), 5000.0))).clone();
    current.active_from = Some(UtcTime::parse("2026-11-01T00:00:00Z").unwrap());
    current.active_until = Some(UtcTime::parse("2026-12-24T00:00:00Z").unwrap());
    assert!(current.is_valid_at(utc()));
    let world = World::new(vec![Arc::new(expired), Arc::new(future), Arc::new(current)]);

    let mut monitor = AlertMonitor::default();
    let mut aircraft = Aircraft::at(offset(center(), -8000.0, 0.0), 90.0, 100.0, 2000.0);
    for second in 0..120 {
        world.feed(&mut monitor, &aircraft.observation(f64::from(second)));
        aircraft.advance(1.0);
    }
    let names: Vec<String> = monitor
        .alerts(secs(119.0))
        .iter()
        .map(|alert| alert.airspace.name.clone())
        .collect();
    assert_eq!(names, ["JETZT"]);
}

/// Zählt, wie oft sich die gezeigte Stufe ändert, und den kürzesten Abstand
/// zwischen zwei Änderungen in Sekunden.
fn changes(levels: &[Option<AlertLevel>]) -> (usize, usize) {
    let mut count = 0;
    let mut last_change: Option<usize> = None;
    let mut shortest = usize::MAX;
    for (second, pair) in levels.windows(2).enumerate() {
        if pair[0] != pair[1] {
            count += 1;
            if let Some(last) = last_change {
                shortest = shortest.min(second - last);
            }
            last_change = Some(second);
        }
    }
    (count, shortest)
}

/// ALR-003: Pendelt der Kurs neben einer Grenze in jeder Sekunde zwischen
/// „führt hinein“ und „führt vorbei“, bleibt die Warnung ruhig stehen.
#[test]
fn alr_003_no_flicker_when_the_track_jitters_along_a_boundary() {
    let world = World::new(vec![ctr("ALPHA", square(center(), 5000.0))]);
    // 300 m nördlich der Nordkante nach Osten.
    let start = offset(center(), -4500.0, 5300.0);
    let run = |jitter: &dyn Fn(u32) -> f64| {
        let mut monitor = AlertMonitor::default();
        let mut aircraft = Aircraft::at(start, 90.0, 100.0, 2000.0);
        let mut shown = Vec::new();
        let mut computed = Vec::new();
        for second in 0..240 {
            let time = f64::from(second);
            let mut reported = aircraft;
            reported.track = 90.0 + jitter(second);
            world.feed(&mut monitor, &reported.observation(time));
            let alert = alert_for(&monitor, time, "ALPHA");
            shown.push(alert.as_ref().map(|alert| alert.level));
            // Eine Zeit bis zum Eintritt gibt es nur, wenn der Kurs gerade
            // hineinführt.
            computed.push(alert.and_then(|alert| alert.time_to_entry).is_some());
            aircraft.advance(1.0);
        }
        (shown, computed, monitor.sounds())
    };

    // Sechs Grad nach Süden führen nach 56 s über die Kante, sechs Grad nach
    // Norden daran vorbei.
    let (shown, computed, sounds) = run(&|second| if second % 2 == 0 { 6.0 } else { -6.0 });
    let flips = computed
        .windows(2)
        .filter(|pair| pair[0] != pair[1])
        .count();
    assert!(flips > 80, "der Kurs soll oft wechseln, tat es {flips}-mal");
    // Die Anzeige kennt nur zwei Wechsel: Die Warnung kommt mit dem ersten
    // Fix, und sie geht, nachdem das Flugzeug an der Zone vorbei ist.
    assert_eq!(shown[0], Some(AlertLevel::Warning));
    let (count, _) = changes(&shown);
    assert_eq!(count, 1, "{shown:?}");
    assert_eq!(shown[239], None);
    assert_eq!(sounds, 1);

    // Langsames Pendeln: 20 s hinein, 20 s vorbei. Zwischen zwei Wechseln
    // der Anzeige liegt mindestens die Haltezeit, und der Ton kommt nicht
    // bei jedem Mal.
    let (shown, _, sounds) = run(&|second| if second % 40 < 20 { 6.0 } else { -6.0 });
    let (count, shortest) = changes(&shown);
    assert!(count >= 2);
    assert!(
        shortest >= HOLD.as_secs() as usize,
        "{shortest} s: {shown:?}"
    );
    assert!(sounds <= 2, "{sounds} Töne");
}

/// ALR-003: An einer Schwelle springt die Stufe nicht hin und her, wenn die
/// Geschwindigkeit schwankt.
#[test]
fn alr_003_no_flicker_at_a_threshold() {
    let world = World::new(vec![ctr("ALPHA", square(center(), 5000.0))]);
    let mut monitor = AlertMonitor::default();
    // Rund 6170 m vor der Kante auf der Stelle kreisen wäre unfair; hier
    // bleibt der Ort stehen und die Geschwindigkeit schwankt um den Wert,
    // bei dem es genau zwei Minuten bis zur Kante sind.
    let position = offset(center(), -5000.0 - 120.0 * 100.0 * MPS_PER_KT, 0.0);
    let mut shown = Vec::new();
    for second in 0..120 {
        let mut aircraft = Aircraft::at(position, 90.0, 100.0, 2000.0);
        aircraft.speed_kt = if second % 2 == 0 { 103.0 } else { 97.0 };
        let time = f64::from(second);
        world.feed(&mut monitor, &aircraft.observation(time));
        shown.push(level_of(&monitor, time, "ALPHA"));
    }
    assert!(
        shown
            .iter()
            .all(|level| *level == Some(AlertLevel::Caution)),
        "{shown:?}"
    );
}

/// ALR-005: Eine quittierte Warnung bleibt still, auch wenn das Flugzeug
/// abdreht und wiederkommt; ein neuer Luftraum warnt wieder. Nach fünf
/// Minuten ohne Anlass ist es eine neue Warnung.
#[test]
fn alr_005_acknowledged_warning_stays_quiet_until_a_new_airspace() {
    let world = World::new(vec![
        ctr("ALPHA", square(center(), 3000.0)),
        ctr("BRAVO", square(offset(center(), 0.0, 30_000.0), 3000.0)),
    ]);
    let mut monitor = AlertMonitor::default();
    let mut aircraft = Aircraft::at(offset(center(), -3000.0 - 2500.0, 0.0), 90.0, 100.0, 2000.0);
    let mut time = 0.0;
    let mut step = |monitor: &mut AlertMonitor, aircraft: &mut Aircraft, seconds: u32| {
        for _ in 0..seconds {
            world.feed(monitor, &aircraft.observation(time));
            aircraft.advance(1.0);
            time += 1.0;
        }
        time - 1.0
    };

    // 2500 m vor der Kante: Warnung mit Ton.
    let now = step(&mut monitor, &mut aircraft, 3);
    let alert = alert_for(&monitor, now, "ALPHA").unwrap();
    assert_eq!(alert.level, AlertLevel::Warning);
    assert!(!alert.acknowledged);
    assert_eq!(monitor.sounds(), 1);

    // Ein Tipp quittiert.
    assert_eq!(
        monitor.acknowledge(Some((Source::OpenAip, "test-ALPHA"))),
        1
    );
    let alert = alert_for(&monitor, now, "ALPHA").unwrap();
    assert!(alert.acknowledged);
    assert_eq!(alert.level, AlertLevel::Warning);
    // Ein zweiter Tipp ändert nichts.
    assert_eq!(monitor.acknowledge(None), 0);

    // Abdrehen, anderthalb Minuten weg, wieder zurück: still.
    aircraft.track = 270.0;
    let now = step(&mut monitor, &mut aircraft, 90);
    assert_eq!(level_of(&monitor, now, "ALPHA"), None);
    aircraft.track = 90.0;
    let now = step(&mut monitor, &mut aircraft, 80);
    let alert = alert_for(&monitor, now, "ALPHA").unwrap();
    assert_eq!(alert.level, AlertLevel::Warning);
    assert!(alert.acknowledged);
    assert_eq!(monitor.sounds(), 1);

    // Durch die Zone hindurch bleibt es still.
    let now = step(&mut monitor, &mut aircraft, 60);
    let alert = alert_for(&monitor, now, "ALPHA").unwrap();
    assert!(alert.inside && alert.acknowledged);
    assert_eq!(monitor.sounds(), 1);

    // Ein anderer Luftraum meldet sich: nach Norden auf BRAVO zu.
    aircraft.position = offset(center(), 0.0, 30_000.0 - 3000.0 - 2500.0);
    aircraft.track = 0.0;
    let now = step(&mut monitor, &mut aircraft, 3);
    let alert = alert_for(&monitor, now, "BRAVO").unwrap();
    assert_eq!(alert.level, AlertLevel::Warning);
    assert!(!alert.acknowledged);
    assert_eq!(monitor.sounds(), 2);
    // Nicht quittierte Warnungen stehen vor quittierten.
    assert_eq!(monitor.alerts(secs(now))[0].airspace.name, "BRAVO");
    assert_eq!(monitor.acknowledge(None), 1);

    // Mehr als fünf Minuten ohne Anlass für ALPHA: Danach warnt die Zone
    // wieder, mit Ton.
    aircraft.position = offset(center(), -60_000.0, 0.0);
    aircraft.track = 270.0;
    let quiet = REARM.as_secs() as u32 + 30;
    step(&mut monitor, &mut aircraft, quiet);
    aircraft.position = offset(center(), -3000.0 - 2500.0, 0.0);
    aircraft.track = 90.0;
    let now = step(&mut monitor, &mut aircraft, 3);
    let alert = alert_for(&monitor, now, "ALPHA").unwrap();
    assert_eq!(alert.level, AlertLevel::Warning);
    assert!(!alert.acknowledged);
    assert_eq!(monitor.sounds(), 3);
}

/// ALR-005: Quittiert wird die gezeigte Stufe. Wer einen Hinweis quittiert
/// und weiter auf den Luftraum zufliegt, wird bei der nächsten Stufe wieder
/// angesprochen.
#[test]
fn alr_005_acknowledging_a_notice_does_not_silence_the_warning() {
    let world = World::new(vec![ctr("ALPHA", square(center(), 5000.0))]);
    let mut monitor = AlertMonitor::default();
    let mut aircraft = Aircraft::at(offset(center(), -25_000.0, 0.0), 90.0, 100.0, 2000.0);
    let mut acknowledged_at = Vec::new();
    for second in 0..400 {
        let time = f64::from(second);
        world.feed(&mut monitor, &aircraft.observation(time));
        if let Some(alert) = alert_for(&monitor, time, "ALPHA")
            && !alert.acknowledged
        {
            acknowledged_at.push((second, alert.level));
            assert_eq!(monitor.acknowledge(None), 1);
            assert!(alert_for(&monitor, time, "ALPHA").unwrap().acknowledged);
        }
        aircraft.advance(1.0);
    }
    let levels: Vec<AlertLevel> = acknowledged_at.iter().map(|(_, level)| *level).collect();
    assert_eq!(
        levels,
        [AlertLevel::Notice, AlertLevel::Caution, AlertLevel::Warning]
    );
    // Die Warnung kam trotz der früheren Quittungen mit Ton.
    assert_eq!(monitor.sounds(), 1);
}

/// ALR-007: Über und unter einem Luftraum gibt es keine Warnung, knapp
/// darüber höchstens Vorsicht ohne Ton.
#[test]
fn alr_007_altitude_decides_whether_an_airspace_warns() {
    // Kontrollzone bis 2500 ft, darüber Luftraum C von 2500 bis 4500 ft nur
    // im Ostteil.
    let world = World::new(vec![ctr("ALPHA", square(center(), 5000.0))]);
    let pass = |altitude: Option<f64>| {
        let mut monitor = AlertMonitor::default();
        let mut aircraft = Aircraft::at(offset(center(), -25_000.0, 0.0), 90.0, 100.0, 0.0);
        aircraft.altitude_ft = altitude;
        let mut highest = None;
        let mut last = None;
        for second in 0..450 {
            let time = f64::from(second);
            world.feed(&mut monitor, &aircraft.observation(time));
            if let Some(alert) = alert_for(&monitor, time, "ALPHA") {
                highest = highest.max(Some(alert.level));
                last = Some(alert);
            }
            aircraft.advance(1.0);
        }
        (highest, last, monitor.sounds())
    };

    // Deutlich darüber: nichts.
    assert_eq!(pass(Some(4000.0)).0, None);
    assert_eq!(pass(Some(2701.0)).0, None);
    // 100 ft darüber: Vorsicht, kein Ton, und die Warnung nennt den Abstand.
    let (highest, last, sounds) = pass(Some(2600.0));
    assert_eq!(highest, Some(AlertLevel::Caution));
    assert_eq!(sounds, 0);
    match last.unwrap().vertical.unwrap().relation {
        VerticalRelation::Above { by } => assert!((by.as_ft() - 100.0).abs() < 1e-6),
        other => panic!("{other:?}"),
    }
    // In der Höhe der Zone: Warnung mit Ton.
    let (highest, _, sounds) = pass(Some(2000.0));
    assert_eq!(highest, Some(AlertLevel::Warning));
    assert_eq!(sounds, 1);
    // Ohne Höhe lässt sich nichts ausschließen, aber Rot gibt es nicht.
    let (highest, last, sounds) = pass(None);
    assert_eq!(highest, Some(AlertLevel::Caution));
    assert_eq!(sounds, 0);
    assert!(last.unwrap().vertical.unwrap().uncertain.altitude);
}

/// ALR-007: Unter einem Luftraum mit Untergrenze fliegt man ohne Warnung;
/// ein Steigflug hinein bringt erst Vorsicht und beim Durchstoßen der
/// Untergrenze die Warnung.
#[test]
fn alr_007_climbing_into_an_airspace_from_below() {
    let world = World::new(vec![airspace(
        "CHARLIE",
        AirspaceKind::Tma,
        AirspaceClass::C,
        square(center(), 20_000.0),
        VerticalLimit::Amsl(amsl(2500.0)),
        VerticalLimit::FlightLevel(FlightLevel::new(100)),
    )]);
    let mut monitor = AlertMonitor::default();
    let mut aircraft = Aircraft::at(offset(center(), -15_000.0, 0.0), 90.0, 100.0, 1500.0);
    let mut timeline = Vec::new();
    for second in 0..400 {
        let time = f64::from(second);
        // Zwei Minuten waagerecht in 1500 ft, dann mit 600 ft/min steigen.
        let altitude = 1500.0 + (time - 120.0).max(0.0) * 10.0;
        aircraft.altitude_ft = Some(altitude);
        world.feed(&mut monitor, &aircraft.observation(time));
        timeline.push((
            altitude,
            level_of(&monitor, time, "CHARLIE"),
            monitor.sounds(),
        ));
        aircraft.advance(1.0);
    }
    // Waagerecht 1000 ft darunter: nichts.
    assert!(
        timeline
            .iter()
            .take(120)
            .all(|(_, level, _)| level.is_none())
    );
    // Vorsicht, sobald die Höhe in 30 s (300 ft höher) bis auf 200 ft an
    // die Untergrenze reicht: ab 2000 ft. Die Rate steht erst nach einigen
    // Sekunden Steigflug fest.
    let caution = timeline
        .iter()
        .find(|(_, level, _)| *level == Some(AlertLevel::Caution))
        .unwrap();
    assert!(
        (1990.0..=2010.0).contains(&caution.0),
        "Vorsicht bei {} ft",
        caution.0
    );
    assert_eq!(caution.2, 0);
    // Warnung mit Ton genau an der Untergrenze.
    let warning = timeline
        .iter()
        .find(|(_, level, _)| *level == Some(AlertLevel::Warning))
        .unwrap();
    assert!(
        (2500.0..=2510.0).contains(&warning.0),
        "Warnung bei {} ft",
        warning.0
    );
    assert_eq!(warning.2, 1);
    // Die Obergrenze ist eine Flugfläche und ohne QNH nicht genau bestimmt.
    // 4300 ft liegen aber bei jedem QNH darunter: Es fehlt nichts.
    let alert = alert_for(&monitor, 399.0, "CHARLIE").unwrap();
    let vertical = alert.vertical.unwrap();
    assert!(!vertical.uncertain.any());
    assert_eq!(vertical.lower, Some(amsl(2500.0)));
    assert_eq!(vertical.upper, None);
}

/// ALR-007: Eine RMZ reicht bis 1000 ft über Grund. Mit der Geländehöhe am
/// Ort des Eintritts wird daraus eine Höhe über dem Meer.
#[test]
fn alr_007_limits_above_ground_use_the_terrain() {
    let world = World::new(vec![airspace(
        "RMZ",
        AirspaceKind::Rmz,
        AirspaceClass::G,
        square(center(), 5000.0),
        VerticalLimit::Ground,
        VerticalLimit::Agl(ofd_units::HeightAgl::from_ft(1000.0).unwrap()),
    )]);
    let highest = |altitude: f64| {
        let mut monitor = AlertMonitor::default();
        let mut aircraft = Aircraft::at(offset(center(), -12_000.0, 0.0), 90.0, 100.0, altitude);
        let mut highest = None;
        let mut upper = None;
        for second in 0..200 {
            let time = f64::from(second);
            world.feed(&mut monitor, &aircraft.observation(time));
            if let Some(alert) = alert_for(&monitor, time, "RMZ") {
                highest = highest.max(Some(alert.level));
                upper = alert.vertical.unwrap().upper;
            }
            aircraft.advance(1.0);
        }
        (highest, upper)
    };
    // Gelände der Testwelt: 150 ft. Obergrenze also 1150 ft AMSL.
    let (level, upper) = highest(1000.0);
    assert_eq!(level, Some(AlertLevel::Caution));
    assert_eq!(upper, Some(amsl(1150.0)));
    assert_eq!(highest(1300.0).0, Some(AlertLevel::Caution));
    assert_eq!(highest(1400.0).0, None);
}

/// ALR-008: Ohne Fix und im Stand wird nicht überwacht; der Monitor sagt
/// das. Lufträume, in denen das Flugzeug losrollt, gelten als bekannt.
#[test]
fn alr_008_monitoring_state_is_explicit() {
    let world = World::new(vec![
        ctr("PLATZ", square(center(), 5000.0)),
        ctr("NACHBAR", square(offset(center(), 14_000.0, 0.0), 3000.0)),
    ]);
    let mut monitor = AlertMonitor::default();
    assert_eq!(
        monitor.monitoring(secs(5.0)),
        Monitoring::Standby(Standby::NoFix)
    );
    assert!(monitor.alerts(secs(5.0)).is_empty());

    // Im Stand mitten in der Kontrollzone: keine Warnung.
    let mut aircraft = Aircraft::at(center(), 90.0, 0.0, 150.0);
    world.feed(&mut monitor, &aircraft.observation(10.0));
    assert_eq!(
        monitor.monitoring(secs(10.0)),
        Monitoring::Standby(Standby::Stationary)
    );
    assert!(monitor.alerts(secs(10.0)).is_empty());
    // Ohne Kurs ebenso.
    let mut no_track = aircraft.observation(11.0);
    no_track.track = None;
    no_track.ground_speed = Some(common::kt(60.0));
    world.feed(&mut monitor, &no_track);
    assert_eq!(
        monitor.monitoring(secs(11.0)),
        Monitoring::Standby(Standby::Stationary)
    );

    // Losrollen und starten: Die Zone des Platzes steht da, aber still.
    aircraft.speed_kt = 70.0;
    world.feed(&mut monitor, &aircraft.observation(12.0));
    assert_eq!(monitor.monitoring(secs(12.0)), Monitoring::Active);
    let alert = alert_for(&monitor, 12.0, "PLATZ").unwrap();
    assert!(alert.inside && alert.acknowledged);
    assert_eq!(monitor.sounds(), 0);

    // Die Nachbarzone 6 km hinter dem Rand warnt ganz normal.
    let mut time = 13.0;
    for _ in 0..250 {
        aircraft.advance(1.0);
        world.feed(&mut monitor, &aircraft.observation(time));
        time += 1.0;
    }
    let alert = alert_for(&monitor, time - 1.0, "NACHBAR").unwrap();
    assert_eq!(alert.level, AlertLevel::Warning);
    assert!(!alert.acknowledged);
    assert_eq!(monitor.sounds(), 1);

    // Kommt kein Fix mehr, gibt es nach drei Sekunden keine Warnungen mehr,
    // und der Monitor sagt, dass er nicht überwacht.
    let last = time - 1.0;
    assert_eq!(
        monitor.monitoring(secs(last + STALE.as_secs_f64())),
        Monitoring::Active
    );
    let late = last + STALE.as_secs_f64() + 0.1;
    assert_eq!(
        monitor.monitoring(secs(late)),
        Monitoring::Standby(Standby::NoFix)
    );
    assert!(monitor.alerts(secs(late)).is_empty());

    // Nach einer Lücke im Flug gilt nichts als bekannt: Das Flugzeug ist
    // inzwischen in der Nachbarzone, und die Warnung meldet sich neu.
    aircraft.position = offset(center(), 14_000.0, 0.0);
    world.feed(&mut monitor, &aircraft.observation(last + 120.0));
    let alert = alert_for(&monitor, last + 120.0, "NACHBAR").unwrap();
    assert!(alert.inside && !alert.acknowledged);
    assert_eq!(alert.level, AlertLevel::Warning);
    assert_eq!(monitor.sounds(), 2);

    // Ein älterer Fix wird übergangen.
    aircraft.position = offset(center(), -40_000.0, 0.0);
    world.feed(&mut monitor, &aircraft.observation(last + 100.0));
    assert!(alert_for(&monitor, last + 120.0, "NACHBAR").is_some());

    // Nach `reset` ist alles vergessen, der Zähler der Töne nicht.
    monitor.reset();
    assert_eq!(
        monitor.monitoring(secs(last + 121.0)),
        Monitoring::Standby(Standby::NoFix)
    );
    assert_eq!(monitor.sounds(), 2);
    let _ = meters(0.0);
}

/// ALR-011: Ein Ausreißer der Ortung im Stand ist keine Bewegung. Im Haus
/// und zwischen Hallen nennt der Empfänger im Stand für einzelne Fixe ein
/// paar Knoten und einen Kurs. Vor dieser Regel galt das Flugzeug dann eine
/// Sekunde lang als rollend: Die Meldung zum Luftraum, in dem es steht,
/// erschien und verschwand im Sekundentakt, und vor einem Luftraum nebenan
/// ertönte eine Warnung (Rückmeldung vom iPad, 27.12.2026).
#[test]
fn alr_011_an_outlier_at_rest_is_no_movement() {
    let world = World::new(vec![
        ctr("PLATZ", square(center(), 5000.0)),
        // Der Rand liegt 50 m östlich des Rands der eigenen Zone.
        ctr("NACHBAR", square(offset(center(), 8050.0, 0.0), 3000.0)),
    ]);
    let mut monitor = AlertMonitor::default();
    // 100 m vor dem Ostrand der eigenen Zone, Blick nach Osten: Mit 7 kt
    // wäre das Flugzeug in 40 Sekunden in der Nachbarzone.
    let mut aircraft = Aircraft::at(offset(center(), 4900.0, 0.0), 90.0, 0.0, 150.0);

    // Zwei Minuten im Stand; jeder vierte Fix nennt 7 kt, einmal zwei Fixe
    // hintereinander.
    for second in 0..120 {
        let outlier = second % 4 == 2 || second == 61;
        aircraft.speed_kt = if outlier { 7.0 } else { 0.0 };
        let time = 10.0 + f64::from(second);
        world.feed(&mut monitor, &aircraft.observation(time));
        assert_eq!(
            monitor.monitoring(secs(time)),
            Monitoring::Standby(Standby::Stationary),
            "{second}"
        );
        assert!(monitor.alerts(secs(time)).is_empty(), "{second}");
    }
    assert_eq!(monitor.sounds(), 0);

    // Wirklich losrollen mit 7 kt: Nach START_HOLD läuft die Vorausschau.
    // Die eigene Zone steht als bekannt da, die Nachbarzone warnt.
    aircraft.speed_kt = 7.0;
    let start = 130.0;
    let mut time = start;
    while time - start < START_HOLD.as_secs_f64() {
        world.feed(&mut monitor, &aircraft.observation(time));
        assert_eq!(
            monitor.monitoring(secs(time)),
            Monitoring::Standby(Standby::Stationary),
            "{time}"
        );
        aircraft.advance(1.0);
        time += 1.0;
    }
    world.feed(&mut monitor, &aircraft.observation(time));
    assert_eq!(monitor.monitoring(secs(time)), Monitoring::Active);
    let own = alert_for(&monitor, time, "PLATZ").unwrap();
    assert!(own.inside && own.acknowledged);
    let neighbour = alert_for(&monitor, time, "NACHBAR").unwrap();
    assert!(!neighbour.inside && !neighbour.acknowledged);
    assert_eq!(neighbour.level, AlertLevel::Warning);
    assert_eq!(monitor.sounds(), 1);

    // Fehlt danach einem Fix der Kurs, ruht die Vorausschau für diesen
    // Fix; mit dem nächsten läuft sie ohne neue Wartezeit weiter.
    aircraft.advance(1.0);
    time += 1.0;
    let mut no_track = aircraft.observation(time);
    no_track.track = None;
    world.feed(&mut monitor, &no_track);
    assert_eq!(
        monitor.monitoring(secs(time)),
        Monitoring::Standby(Standby::Stationary)
    );
    aircraft.advance(1.0);
    time += 1.0;
    world.feed(&mut monitor, &aircraft.observation(time));
    assert_eq!(monitor.monitoring(secs(time)), Monitoring::Active);

    // Nach einem wirklichen Halt gilt die Wartezeit wieder.
    aircraft.speed_kt = 0.0;
    for _ in 0..10 {
        time += 1.0;
        world.feed(&mut monitor, &aircraft.observation(time));
    }
    aircraft.speed_kt = 7.0;
    time += 1.0;
    world.feed(&mut monitor, &aircraft.observation(time));
    assert_eq!(
        monitor.monitoring(secs(time)),
        Monitoring::Standby(Standby::Stationary)
    );
}

/// ALR-011: Ab [`SURE_SPEED_KT`] gibt es keine Wartezeit. Wer die App im
/// Flug startet oder die Startbahn hinunter beschleunigt, wird vom ersten
/// Fix an gewarnt.
#[test]
fn alr_011_no_waiting_at_flying_speed() {
    let world = World::new(vec![ctr(
        "VORAUS",
        square(offset(center(), 6000.0, 0.0), 3000.0),
    )]);
    for speed in [SURE_SPEED_KT, 60.0, 100.0] {
        // Erster Fix überhaupt.
        let mut monitor = AlertMonitor::default();
        let mut aircraft = Aircraft::at(center(), 90.0, speed, 1500.0);
        world.feed(&mut monitor, &aircraft.observation(10.0));
        assert_eq!(
            monitor.monitoring(secs(10.0)),
            Monitoring::Active,
            "{speed}"
        );

        // Aus dem Stand.
        let mut monitor = AlertMonitor::default();
        aircraft.speed_kt = 0.0;
        world.feed(&mut monitor, &aircraft.observation(10.0));
        aircraft.speed_kt = speed;
        world.feed(&mut monitor, &aircraft.observation(11.0));
        assert_eq!(
            monitor.monitoring(secs(11.0)),
            Monitoring::Active,
            "{speed}"
        );
    }
    // Knapp darunter gilt die Wartezeit.
    let mut monitor = AlertMonitor::default();
    let aircraft = Aircraft::at(center(), 90.0, SURE_SPEED_KT - 0.5, 1500.0);
    world.feed(&mut monitor, &aircraft.observation(10.0));
    assert_eq!(
        monitor.monitoring(secs(10.0)),
        Monitoring::Standby(Standby::Stationary)
    );
}
