//! Die Leser gegen echte Meldungen und gegen Unsinn.
//!
//! Die echten Meldungen sind die Antwort des Datendienstes von
//! aviationweather.gov für Deutschland und seine Nachbarn vom 1.12.2026
//! (`fixtures/wx/aviationweather-2026-12-01/`).

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use ofd_wx::{
    ChangeKind, FlightCategory, Metar, Taf, UnixTime, parse_metars, parse_tafs, split_reports,
};

fn fixture(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/wx/aviationweather-2026-12-01")
        .join(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// Der Abruf der Sammlung: 1.12.2026, 07:05 UTC.
fn fetched() -> UnixTime {
    UnixTime::from_civil(2026, 12, 1, 7, 5).unwrap()
}

/// WX-001: Alle 68 METAR der Sammlung werden gelesen, und keine Gruppe
/// bleibt unbekannt.
#[test]
fn wx_001_all_real_metars_are_read_without_unknown_groups() {
    let bulk = parse_metars(&fixture("metar.txt"));
    assert_eq!(bulk.rejected, []);
    assert_eq!(bulk.reports.len(), 68);
    let unknown: Vec<(&str, &[String])> = bulk
        .reports
        .iter()
        .filter(|metar| !metar.unknown.is_empty())
        .map(|metar| (metar.station.as_str(), metar.unknown.as_slice()))
        .collect();
    assert!(unknown.is_empty(), "{unknown:#?}");
    for metar in &bulk.reports {
        // Jede Meldung ist höchstens zwei Stunden vor dem Abruf beobachtet.
        let age = metar.age_at(fetched(), fetched()).unwrap();
        assert!(age.as_secs() <= 2 * 3600, "{}: {age:?}", metar.station);
        assert!(!metar.nil, "{}", metar.station);
    }
}

/// WX-001: Alle 55 TAF der Sammlung werden gelesen, keine Gruppe bleibt
/// unbekannt, und jeder sagt für jede Stunde seiner Gültigkeit etwas.
#[test]
fn wx_001_all_real_tafs_are_read_without_unknown_groups() {
    let bulk = parse_tafs(&fixture("taf.txt"));
    assert_eq!(bulk.rejected, []);
    assert_eq!(bulk.reports.len(), 55);
    let unknown: Vec<(&str, &[String])> = bulk
        .reports
        .iter()
        .filter(|taf| !taf.unknown.is_empty())
        .map(|taf| (taf.station.as_str(), taf.unknown.as_slice()))
        .collect();
    assert!(unknown.is_empty(), "{unknown:#?}");
    for taf in &bulk.reports {
        let (from, to) = taf.valid_between(fetched()).unwrap();
        let hours = to.seconds_since(from) / 3600;
        assert!((1..=30).contains(&hours), "{}: {hours} h", taf.station);
        let mut at = from;
        while at <= to {
            let forecast = taf.forecast_at(at, fetched());
            assert!(forecast.is_some(), "{} {:?}", taf.station, at.civil());
            at = at.plus_seconds(3600);
        }
        for change in &taf.changes {
            assert!(
                !change.conditions.is_empty(),
                "{}: leere Änderungsgruppe",
                taf.station
            );
            assert_eq!(
                change.to.is_none(),
                change.kind == ChangeKind::From,
                "{}",
                taf.station
            );
        }
    }
}

/// Eine kleine, feste Folge von Pseudozufallszahlen (xorshift64*), damit
/// der Test jedes Mal dasselbe prüft.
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
}

const SNIPPETS: [&str; 40] = [
    "METAR",
    "SPECI",
    "TAF",
    "AMD",
    "COR",
    "NIL",
    "CNL",
    "AUTO",
    "RMK",
    "TEMPO",
    "BECMG",
    "PROB30",
    "PROB40",
    "FM010800",
    "FM999999",
    "0106/0206",
    "3124/0124",
    "9999/9999",
    "CAVOK",
    "NSW",
    "NOSIG",
    "9999",
    "0000",
    "VV///",
    "VV",
    "//////",
    "/",
    "1/2SM",
    "M1/4SM",
    "1",
    "99999KT",
    "VRB99G99KT",
    "Q0000",
    "A9999",
    "M99/M99",
    "R99/",
    "WS",
    "RE",
    "é",
    "\u{0}\t\u{feff}",
];

/// Verändert eine Meldung: Zeichen tauschen, löschen, einfügen, Gruppen
/// verdoppeln, vertauschen oder durch Bausteine ersetzen.
fn mutate(text: &str, random: &mut Random) -> String {
    let mut tokens: Vec<String> = text.split(' ').map(str::to_owned).collect();
    for _ in 0..=random.below(4) {
        let at = random.below(tokens.len());
        match random.below(8) {
            0 => {
                tokens.remove(at);
                if tokens.is_empty() {
                    tokens.push(String::new());
                }
            }
            1 => tokens.insert(at, tokens[at].clone()),
            2 => {
                let other = random.below(tokens.len());
                tokens.swap(at, other);
            }
            3 => tokens[at] = SNIPPETS[random.below(SNIPPETS.len())].to_owned(),
            4 => tokens.insert(at, SNIPPETS[random.below(SNIPPETS.len())].to_owned()),
            5 => {
                // Ein Zeichen durch ein beliebiges ersetzen, auch durch
                // eines aus mehreren Bytes.
                let mut chars: Vec<char> = tokens[at].chars().collect();
                if !chars.is_empty() {
                    let position = random.below(chars.len());
                    let code = u32::try_from(random.below(0x3000)).unwrap();
                    chars[position] = char::from_u32(code).unwrap_or('?');
                    tokens[at] = chars.into_iter().collect();
                }
            }
            6 => {
                let mut chars: Vec<char> = tokens[at].chars().collect();
                if !chars.is_empty() {
                    chars.remove(random.below(chars.len()));
                    tokens[at] = chars.into_iter().collect();
                }
            }
            _ => {
                let repeat = random.below(40);
                tokens[at] = tokens[at].repeat(repeat);
            }
        }
    }
    tokens.join(" ")
}

/// Alles aufrufen, was auf einer gelesenen Meldung rechnet.
fn exercise_metar(text: &str) {
    if let Ok(metar) = Metar::parse(text) {
        assert!(metar.unknown.len() <= 32);
        let _ = metar.flight_category();
        let _ = metar.observed_at(fetched());
        let _ = metar.age_at(fetched(), fetched());
        for weather in metar.conditions.weather.iter().chain(&metar.recent_weather) {
            let _ = weather.to_string();
        }
    }
}

fn exercise_taf(text: &str) {
    if let Ok(taf) = Taf::parse(text) {
        assert!(taf.unknown.len() <= 32);
        assert!(taf.changes.len() <= 64);
        let _ = taf.issued_at(fetched());
        if let Some((from, to)) = taf.valid_between(fetched()) {
            for at in [from, to, from.plus_seconds(5400), fetched()] {
                if let Some(forecast) = taf.forecast_at(at, fetched()) {
                    for conditions in forecast.all() {
                        let _ = conditions.flight_category();
                    }
                }
            }
        }
    }
}

/// WX-001: Die Leser überstehen 200 000 verstümmelte Meldungen und
/// beliebige Bytefolgen ohne Absturz.
#[test]
fn wx_001_parsers_survive_fuzzing() {
    let metars = split_reports(&fixture("metar.txt"));
    let tafs = split_reports(&fixture("taf.txt"));
    let mut random = Random(0x0FD_2026_1201);
    for round in 0..100_000 {
        let metar = mutate(&metars[round % metars.len()], &mut random);
        exercise_metar(&metar);
        exercise_taf(&metar);
        let taf = mutate(&tafs[round % tafs.len()], &mut random);
        exercise_taf(&taf);
        exercise_metar(&taf);
    }
    // Beliebige Bytes, als Text gelesen, wie eine kaputte Antwort sie
    // liefern kann.
    for _ in 0..20_000 {
        let length = random.below(300);
        let bytes: Vec<u8> = (0..length)
            .map(|_| u8::try_from(random.below(256)).unwrap())
            .collect();
        let text = String::from_utf8_lossy(&bytes);
        exercise_metar(&text);
        exercise_taf(&text);
        let _ = parse_metars(&text);
        let _ = parse_tafs(&text);
    }
}

/// WX-002: Die Flugkategorie echter Meldungen, von Hand nach der Tabelle
/// der FAA aus Sicht und Hauptwolkenuntergrenze bestimmt.
#[test]
fn wx_002_flight_categories_of_real_metars() {
    use FlightCategory::{Ifr, Lifr, Mvfr, Vfr};
    let bulk = parse_metars(&fixture("metar.txt"));
    let expected = [
        // 600 m im Nebel.
        ("LFSB", Some(Lifr)),
        // 9000 m, BKN011.
        ("EPSC", Some(Mvfr)),
        // 3500 m, OVC015.
        ("LKKV", Some(Ifr)),
        // 9000 m, aber OVC002.
        ("LFSX", Some(Lifr)),
        // 3000 m und Vertikalsicht ohne Höhe: IFR oder LIFR, also keine.
        ("LFST", None),
        // 9999, BKN085.
        ("EHDL", Some(Vfr)),
        // 9999, OVC006.
        ("EHHW", Some(Ifr)),
        // 1000 m, VV002.
        ("ETIH", Some(Lifr)),
        // 4600 m, BKN005.
        ("EDDM", Some(Ifr)),
        // 8000 m, OVC004.
        ("EDDF", Some(Lifr)),
        // 9999, nur SCT005.
        ("EDDV", Some(Vfr)),
        // 9999, OVC006.
        ("EDDK", Some(Ifr)),
        // 8000 m, keine Wolken von Belang.
        ("EDHL", Some(Mvfr)),
        // CAVOK.
        ("EDDB", Some(Vfr)),
        // 9999, OVC026.
        ("EDDC", Some(Mvfr)),
        // 6000 m, OVC014.
        ("EDDN", Some(Mvfr)),
        // 8000 m, FEW003.
        ("EDDP", Some(Mvfr)),
        // 9999, keine Wolken erkannt.
        ("LOWL", Some(Vfr)),
        // 3600 m, BKN024.
        ("LOWI", Some(Ifr)),
        // 9999, BKN140.
        ("EDHK", Some(Vfr)),
        // 9999, BKN036.
        ("ETSH", Some(Vfr)),
    ];
    for (station, category) in expected {
        let metar = bulk
            .reports
            .iter()
            .find(|metar| metar.station == station)
            .unwrap_or_else(|| panic!("{station} fehlt"));
        assert_eq!(metar.flight_category(), category, "{}", metar.raw);
    }
    let count = |category: Option<FlightCategory>| {
        bulk.reports
            .iter()
            .filter(|metar| metar.flight_category() == category)
            .count()
    };
    assert_eq!(
        [
            count(Some(Vfr)),
            count(Some(Mvfr)),
            count(Some(Ifr)),
            count(Some(Lifr)),
            count(None)
        ],
        [27, 11, 7, 22, 1]
    );
}
