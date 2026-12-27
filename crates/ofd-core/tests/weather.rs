//! Nachweise für das Wetter in M8, soweit sie im Kern liegen: WX-003 (Alter
//! der Meldung), WX-006 (Wetter am Flugplatz), WX-007 (Wetter auf der
//! Karte), WX-008 (QNH aus dem METAR), WX-009 (Wind je Piste), WX-010 (TAF
//! zur Ankunft), WX-011 (Niederschlagsradar) und BRF-002 (Wetter in „Bereit
//! zum Flug“). WX-005 (Wetter laden) steht bei `ofd_core::weather`.
//!
//! Die Meldungen sind die echte Antwort von aviationweather.gov für das
//! Rechteck um Deutschland vom 1.12.2026 gegen 07:05 UTC aus `fixtures/wx/`.
//! Flugplätze und Lufträume sind der echte Export von openAIP für DE vom
//! 28.11.2026 aus `fixtures/openaip/` (CC BY-NC 4.0). Das Flugzeug ist
//! erfunden.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Read;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::Duration;

use flate2::read::GzDecoder;
use ofd_core::mapstyle::{LAYER_RADAR_ANCHOR, SOURCE_WEATHER};
use ofd_core::time::unix_seconds;
use ofd_core::{
    AirfieldSketch, AirportWeather, Briefing, BriefingState, BriefingTarget, BriefingTopic, Clock,
    Command, Core, CoreError, DataStatus, ForecastMoment, Layer, Outcome, QnhSource, RouteEdit,
    RouteStatus, WaypointRef, WeatherKind,
};
use ofd_flight::{AircraftKind, AircraftProfile, FuelFlow, FuelVolume, PositionFix, SpeedUnit};
use ofd_geo::LatLon;
use ofd_navdata::{CalendarDate, NavData, NavStore, PackageSource, UtcTime, openaip};
use ofd_units::{Distance, Qnh, Speed};
use ofd_wx::{ChangeKind, FlightCategory};
use serde_json::Value;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn as_of() -> CalendarDate {
    CalendarDate::new(2026, 11, 28).unwrap()
}

fn export(kind: &str) -> String {
    let path = fixtures().join(format!("openaip/de-2026-11-28/de_{kind}.json.gz"));
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Flugplätze und Lufträume für DE.
fn germany() -> &'static NavData {
    static DATA: OnceLock<NavData> = OnceLock::new();
    DATA.get_or_init(|| NavData {
        airspaces: openaip::airspaces(&export("asp"), as_of()).unwrap().records,
        airports: openaip::airports(&export("apt"), as_of()).unwrap().records,
        ..NavData::default()
    })
}

fn core() -> Core {
    Core::with_store(
        NavStore::in_memory(germany()).unwrap(),
        DataStatus {
            region: "DE".to_owned(),
            version: "test".to_owned(),
            created: CalendarDate::new(2026, 11, 29).unwrap(),
            sources: vec![PackageSource {
                name: "openAIP".to_owned(),
                as_of: as_of(),
                license: "CC BY-NC 4.0".to_owned(),
                attribution: "Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0".to_owned(),
            }],
        },
    )
}

fn utc(text: &str) -> UtcTime {
    UtcTime::parse(text).unwrap()
}

/// Die Uhr `minutes` Minuten nach dem Abruf am 1.12.2026 um 07:05 UTC.
fn clock(minutes: f64) -> Clock {
    let fetched = unix_seconds(utc("2026-12-01T07:05:00Z"));
    Clock::from_seconds(minutes * 60.0, fetched + minutes * 60.0).unwrap()
}

fn wx(name: &str) -> String {
    std::fs::read_to_string(fixtures().join("wx/aviationweather-2026-12-01").join(name)).unwrap()
}

fn ingest(core: &mut Core, kind: WeatherKind, body: &str, at: Clock) {
    let command = Command::IngestWeather {
        kind,
        body: body.to_owned(),
        clock: at,
    };
    match core.execute(command).unwrap() {
        Outcome::WeatherLoaded(load) => assert!(load.reports > 0),
        other => panic!("{other:?}"),
    }
}

/// Ein Kern mit dem Wetter vom 1.12., geladen um 07:05 UTC.
fn with_weather() -> Core {
    let mut core = core();
    ingest(&mut core, WeatherKind::Metar, &wx("metar.txt"), clock(0.0));
    ingest(&mut core, WeatherKind::Taf, &wx("taf.txt"), clock(0.0));
    core
}

fn weather(core: &mut Core, code: &str, at: Clock) -> AirportWeather {
    let command = Command::DescribeWeather {
        airport: WaypointRef::Airport(code.to_owned()),
        clock: at,
    };
    match core.execute(command).unwrap() {
        Outcome::Weather(weather) => *weather,
        other => panic!("{other:?}"),
    }
}

fn route(core: &mut Core, command: Command) -> RouteStatus {
    match core.execute(command).unwrap() {
        Outcome::Route(status) => *status,
        other => panic!("{other:?}"),
    }
}

fn append(core: &mut Core, code: &str) -> RouteStatus {
    route(
        core,
        Command::EditRoute(RouteEdit::Append(WaypointRef::Airport(code.to_owned()))),
    )
}

/// Wählt ein erfundenes Flugzeug mit 110 kt und setzt die Abflugzeit.
fn fly(core: &mut Core, departure: &str) {
    let profile = AircraftProfile {
        name: "Reiseflugzeug".to_owned(),
        registration: None,
        kind: Some(AircraftKind::Aeroplane),
        cruise_speed: Some(Speed::from_kt(110.0).unwrap()),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(28.0).unwrap()),
        usable_fuel: Some(FuelVolume::from_liters(150.0).unwrap()),
        reserve: Duration::from_secs(45 * 60),
        speed_unit: SpeedUnit::Knots,
        ..AircraftProfile::named("")
    };
    let aircraft = match core
        .execute(Command::CreateAircraft {
            profile,
            clock: clock(0.0),
        })
        .unwrap()
    {
        Outcome::Hangar(hangar) => hangar.changed,
        other => panic!("{other:?}"),
    };
    route(
        core,
        Command::SetFlightAircraft {
            aircraft,
            clock: clock(0.0),
        },
    );
    route(
        core,
        Command::SetDeparture {
            time: Some(utc(departure)),
            clock: clock(0.0),
        },
    );
}

fn briefing(core: &mut Core, at: Clock) -> Briefing {
    let command = Command::DescribeBriefing {
        clock: at,
        local_offset_s: None,
    };
    match core.execute(command).unwrap() {
        Outcome::Briefing(briefing) => briefing,
        other => panic!("{other:?}"),
    }
}

fn weather_row(core: &mut Core, at: Clock) -> (BriefingState, String, BriefingTarget) {
    let briefing = briefing(core, at);
    let row = briefing
        .rows
        .iter()
        .find(|row| row.topic == BriefingTopic::Weather)
        .unwrap();
    (row.state, row.reason.clone(), row.target.clone())
}

fn stations(core: &Core, at: Clock) -> Vec<Value> {
    let geojson: Value = serde_json::from_str(&core.weather_geojson(at)).unwrap();
    geojson["features"].as_array().unwrap().clone()
}

fn station<'a>(features: &'a [Value], code: &str) -> &'a Value {
    features
        .iter()
        .find(|feature| feature["properties"]["station"] == code)
        .unwrap_or_else(|| panic!("{code} fehlt"))
}

// ---------------------------------------------------------------------------
// WX-006 Wetter am Flugplatz, WX-003 Alter der Meldung
// ---------------------------------------------------------------------------

/// WX-006, WX-003: Ein Platz mit eigener Station bekommt seine Meldung im
/// Wortlaut und gelesen, mit Quelle und Alter; nach 90 Minuten ist sie als
/// veraltet gekennzeichnet.
#[test]
fn wx_006_airport_with_its_own_reports() {
    let mut core = with_weather();
    let berlin = weather(&mut core, "EDDB", clock(0.0));
    let metar = berlin.metar.as_ref().unwrap();
    assert_eq!(
        metar.metar.raw,
        "METAR EDDB 010650Z AUTO 17007KT CAVOK M01/M02 Q1030 NOSIG"
    );
    assert_eq!(metar.origin.station, "EDDB");
    // Die eigene Meldung des Platzes: keine Entfernung.
    assert_eq!(metar.origin.distance, None);
    assert!(
        metar.origin.name.as_deref().unwrap().contains("BERLIN"),
        "{:?}",
        metar.origin.name
    );
    assert_eq!(metar.category, Some(FlightCategory::Vfr));
    assert_eq!(metar.observed, Some(utc("2026-12-01T06:50:00Z")));
    // Beobachtet um 06:50, gefragt um 07:05.
    assert_eq!(metar.age, Some(Duration::from_secs(15 * 60)));
    assert!(!metar.stale);
    assert_eq!(metar.metar.qnh, Some(Qnh::from_hpa(1030.0).unwrap()));

    let taf = berlin.taf.as_ref().unwrap();
    assert!(
        taf.taf
            .raw
            .starts_with("TAF EDDB 010500Z 0106/0206 17007KT 9999 FEW030")
    );
    assert_eq!(taf.origin.distance, None);
    assert_eq!(taf.issued, Some(utc("2026-12-01T05:00:00Z")));
    assert_eq!(
        taf.valid,
        Some((utc("2026-12-01T06:00:00Z"), utc("2026-12-02T06:00:00Z")))
    );
    assert!(!taf.expired);
    assert_eq!(taf.forecast.as_ref().unwrap().moment, ForecastMoment::Now);

    // Die Quelle und der Stand der Abrufe stehen immer dabei.
    assert_eq!(berlin.status.source, "aviationweather.gov (NOAA/NWS)");
    assert_eq!(
        berlin.status.metar.fetched,
        Some(utc("2026-12-01T07:05:00Z"))
    );
    assert_eq!(berlin.status.metar.reports, 68);
    assert_eq!(berlin.status.taf.reports, 55);

    // WX-003: 89 Minuten nach der Beobachtung noch aktuell, 91 Minuten
    // danach veraltet. Das Alter steht in beiden Fällen da.
    let fresh = weather(&mut core, "EDDB", clock(74.0));
    assert_eq!(
        fresh.metar.as_ref().unwrap().age,
        Some(Duration::from_secs(89 * 60))
    );
    assert!(!fresh.metar.as_ref().unwrap().stale);
    let old = weather(&mut core, "EDDB", clock(76.0));
    assert_eq!(
        old.metar.as_ref().unwrap().age,
        Some(Duration::from_secs(91 * 60))
    );
    assert!(old.metar.as_ref().unwrap().stale);
    // Aus einer veralteten Meldung wird kein Pistenwind gerechnet.
    assert!(old.runway_winds.is_empty());
    // Zwei Tage später ist auch die Vorhersage abgelaufen.
    let later = weather(&mut core, "EDDB", clock(2.0 * 24.0 * 60.0));
    assert!(later.taf.as_ref().unwrap().expired);
    assert!(later.taf.as_ref().unwrap().forecast.is_none());
}

/// WX-006: Ein Platz ohne eigene Station bekommt die Meldung der nächsten
/// mit Entfernung; liegt keine in der Nähe, bekommt er keine.
#[test]
fn wx_006_airport_without_a_station() {
    let mut core = with_weather();
    // Schönhagen meldet nicht; Berlin Brandenburg liegt 16 NM nordöstlich.
    let schoenhagen = weather(&mut core, "EDAZ", clock(0.0));
    let metar = schoenhagen.metar.as_ref().unwrap();
    assert_eq!(metar.origin.station, "EDDB");
    let apart = metar.origin.distance.unwrap().as_nm();
    assert!((15.0..18.0).contains(&apart), "{apart}");
    let taf = schoenhagen.taf.as_ref().unwrap();
    assert_eq!(taf.origin.station, "EDDB");
    assert!(taf.origin.distance.is_some());

    // Ohne geladenes Wetter gibt es nichts, und die Anzeige sagt, dass nie
    // geladen wurde.
    let mut empty = self::core();
    let nothing = weather(&mut empty, "EDDB", clock(0.0));
    assert!(nothing.metar.is_none() && nothing.taf.is_none());
    assert_eq!(nothing.status.metar.fetched, None);
    assert!(nothing.runway_winds.is_empty());

    // Nur eine ferne Station: keine Meldung für den Platz.
    let mut far = self::core();
    ingest(
        &mut far,
        WeatherKind::Metar,
        "METAR EDDM 010650Z 24008KT 9999 FEW030 05/02 Q1021",
        clock(0.0),
    );
    assert!(weather(&mut far, "EDAZ", clock(0.0)).metar.is_none());
    assert!(weather(&mut far, "EDDM", clock(0.0)).metar.is_some());

    // Etwas anderes als ein Flugplatz hat kein Wetter.
    let command = Command::DescribeWeather {
        airport: WaypointRef::Position(LatLon::new(52.0, 13.0).unwrap()),
        clock: clock(0.0),
    };
    assert_eq!(core.execute(command), Err(CoreError::NotAnAirport));
}

// ---------------------------------------------------------------------------
// WX-009 Wind je Piste
// ---------------------------------------------------------------------------

/// WX-009: Gegen- und Seitenwind je Pistenrichtung aus dem Wind des METAR,
/// mit Böen; bei umlaufendem Wind keine Komponenten.
#[test]
fn wx_009_runway_wind_components() {
    let mut core = with_weather();
    // EDDB meldet 170° mit 7 kt. Die Daten von openAIP führen die Pisten
    // als 06/24 mit rechtweisend 064° und 244°. Auf der 24 kommt der Wind
    // 74° von links: 7 kt · cos 74° = 1,9 kt von vorn und 7 kt · sin 74° =
    // 6,7 kt von links. Auf der 06 ist es umgekehrt: 1,9 kt von hinten und
    // 6,7 kt von rechts.
    let berlin = weather(&mut core, "EDDB", clock(0.0));
    assert!(berlin.runway_wind_note.is_none());
    assert!(berlin.runway_winds.len() >= 2);
    for line in &berlin.runway_winds {
        let (head, cross) = (line.wind.headwind.as_kt(), line.wind.crosswind.as_kt());
        assert!(line.gust.is_none());
        if line.designator.starts_with("24") {
            assert_eq!(line.heading.as_degrees(), 244.0);
            assert!((1.9..2.0).contains(&head), "{} {head}", line.designator);
            assert!((-6.8..-6.7).contains(&cross), "{} {cross}", line.designator);
        } else {
            assert!(line.designator.starts_with("06"), "{}", line.designator);
            assert!((-2.0..-1.9).contains(&head), "{} {head}", line.designator);
            assert!((6.7..6.8).contains(&cross), "{} {cross}", line.designator);
            assert!((1.9..2.0).contains(&line.wind.tailwind().as_kt()));
        }
    }

    // Wind fast in Pistenrichtung mit Böen: 240° mit 10 kt, in Böen 20 kt,
    // auf der 24 also 4° von links.
    ingest(
        &mut core,
        WeatherKind::Metar,
        "METAR EDDB 010720Z 24010G20KT 9999 FEW030 05/02 Q1021",
        clock(20.0),
    );
    let gusty = weather(&mut core, "EDDB", clock(20.0));
    let line = gusty
        .runway_winds
        .iter()
        .find(|line| line.designator.starts_with("24"))
        .unwrap();
    assert!((9.9..=10.0).contains(&line.wind.headwind.as_kt()));
    assert!(line.wind.crosswind.as_kt().abs() < 0.8);
    let gust = line.gust.unwrap();
    assert!((19.8..=20.0).contains(&gust.headwind.as_kt()));
    assert!(gust.crosswind.as_kt().abs() < 1.5);

    // Umlaufender Wind: keine Komponenten, und die Anzeige sagt, warum.
    ingest(
        &mut core,
        WeatherKind::Metar,
        "METAR EDDB 010750Z VRB02KT 9999 FEW030 05/02 Q1021",
        clock(50.0),
    );
    let variable = weather(&mut core, "EDDB", clock(50.0));
    assert!(variable.runway_winds.is_empty());
    assert!(
        variable
            .runway_wind_note
            .as_deref()
            .unwrap()
            .contains("umlaufend")
    );
}

// ---------------------------------------------------------------------------
// WX-010 TAF zur Ankunft
// ---------------------------------------------------------------------------

/// WX-010: Für das Ziel der Route wird die Vorhersage zur geplanten
/// Ankunftszeit gelesen: was vorherrscht und was zeitweise oder mit
/// Wahrscheinlichkeit dazukommt, je mit Flugkategorie.
#[test]
fn wx_010_forecast_at_the_planned_arrival() {
    // TAF EDDH 010500Z 0106/0212 17010KT CAVOK
    //   BECMG 0204/0206 BKN012
    //   PROB30 TEMPO 0204/0212 4000 RA
    let mut core = with_weather();
    append(&mut core, "EDAZ");
    append(&mut core, "EDDH");

    // Ohne Abflugzeit gibt es keine Ankunft: Die Vorhersage gilt für jetzt.
    let now = weather(&mut core, "EDDH", clock(0.0));
    let forecast = now.taf.as_ref().unwrap().forecast.as_ref().unwrap();
    assert_eq!(forecast.moment, ForecastMoment::Now);
    assert_eq!(forecast.at, utc("2026-12-01T07:05:00Z"));

    // Abflug am 1.12. um 10:00 UTC; 143 NM mit 110 kt sind 78 Minuten.
    fly(&mut core, "2026-12-01T10:00:00Z");
    let today = weather(&mut core, "EDDH", clock(0.0));
    let forecast = today.taf.as_ref().unwrap().forecast.as_ref().unwrap();
    assert_eq!(forecast.moment, ForecastMoment::Arrival);
    let arrival = unix_seconds(forecast.at) - unix_seconds(utc("2026-12-01T10:00:00Z"));
    assert!((77.0 * 60.0..79.0 * 60.0).contains(&arrival), "{arrival}");
    assert!(forecast.prevailing.cavok);
    assert_eq!(forecast.prevailing_category, Some(FlightCategory::Vfr));
    assert!(forecast.becoming.is_empty() && forecast.deviations.is_empty());
    assert_eq!(forecast.worst, Some(FlightCategory::Vfr));
    // Am Startplatz gilt die Vorhersage für den Abflug. Schönhagen hat
    // keine eigene; es ist die von Berlin.
    let start = weather(&mut core, "EDAZ", clock(0.0));
    let start = start.taf.as_ref().unwrap();
    assert_eq!(start.origin.station, "EDDB");
    assert_eq!(
        start.forecast.as_ref().unwrap().moment,
        ForecastMoment::Departure
    );
    assert_eq!(
        start.forecast.as_ref().unwrap().at,
        utc("2026-12-01T10:00:00Z")
    );

    // Abflug am 2.12. um 05:30 UTC, Ankunft gegen 06:48: Die Bewölkung
    // BKN012 hat sich bis 06:00 eingestellt, also 1200 ft Untergrenze bei
    // 10 km Sicht: MVFR. Mit 30 % zeitweise 4000 m in Regen: IFR.
    route(
        &mut core,
        Command::SetDeparture {
            time: Some(utc("2026-12-02T05:30:00Z")),
            clock: clock(0.0),
        },
    );
    let tomorrow = weather(&mut core, "EDDH", clock(0.0));
    let forecast = tomorrow.taf.as_ref().unwrap().forecast.as_ref().unwrap();
    assert_eq!(forecast.prevailing_category, Some(FlightCategory::Mvfr));
    assert!(forecast.becoming.is_empty());
    assert_eq!(forecast.deviations.len(), 1);
    let deviation = &forecast.deviations[0];
    assert_eq!(deviation.kind, ChangeKind::Temporary);
    assert_eq!(deviation.probability, Some(30));
    assert_eq!(deviation.category, Some(FlightCategory::Ifr));
    assert_eq!(forecast.worst, Some(FlightCategory::Ifr));

    // Abflug am 2.12. um 03:30 UTC, Ankunft gegen 04:48: Die Bewölkung
    // stellt sich gerade ein. Es herrscht noch CAVOK, und was wird, steht
    // eigens da. Die 30 % für zeitweise 4000 m in Regen gelten schon ab
    // 04:00, hier noch ohne die tiefe Bewölkung: IFR aus der Sicht.
    route(
        &mut core,
        Command::SetDeparture {
            time: Some(utc("2026-12-02T03:30:00Z")),
            clock: clock(0.0),
        },
    );
    let dawn = weather(&mut core, "EDDH", clock(0.0));
    let forecast = dawn.taf.as_ref().unwrap().forecast.as_ref().unwrap();
    assert_eq!(forecast.prevailing_category, Some(FlightCategory::Vfr));
    assert_eq!(forecast.becoming.len(), 1);
    assert_eq!(forecast.becoming[0].1, Some(FlightCategory::Mvfr));
    assert_eq!(forecast.deviations.len(), 1);
    assert_eq!(forecast.deviations[0].category, Some(FlightCategory::Ifr));
    assert_eq!(forecast.worst, Some(FlightCategory::Ifr));

    // Eine Ankunft nach dem Ende der Gültigkeit: keine Vorhersage, und der
    // TAF steht trotzdem im Wortlaut da.
    route(
        &mut core,
        Command::SetDeparture {
            time: Some(utc("2026-12-03T10:00:00Z")),
            clock: clock(0.0),
        },
    );
    let beyond = weather(&mut core, "EDDH", clock(0.0));
    assert!(beyond.taf.as_ref().unwrap().forecast.is_none());
    assert!(beyond.taf.as_ref().unwrap().taf.raw.starts_with("TAF EDDH"));
}

// ---------------------------------------------------------------------------
// WX-007 Wetter auf der Karte
// ---------------------------------------------------------------------------

/// WX-007, WX-003: Jede Station, deren Lage die Navigationsdaten nennen,
/// steht mit ihrer Flugkategorie auf der Karte; eine Meldung älter als 90
/// Minuten ist als veraltet gekennzeichnet.
#[test]
fn wx_007_stations_on_the_map() {
    let core = with_weather();
    let features = stations(&core, clock(0.0));
    // Von den 68 Stationen des Rechtecks liegen die deutschen in den Daten
    // für DE; die der Nachbarländer stehen nicht auf der Karte.
    assert!((40..68).contains(&features.len()), "{}", features.len());
    let berlin = station(&features, "EDDB");
    assert_eq!(berlin["properties"]["kind"], "metar");
    assert_eq!(berlin["properties"]["category"], "vfr");
    assert_eq!(berlin["properties"]["stale"], false);
    let position = berlin["geometry"]["coordinates"].as_array().unwrap();
    assert!((position[0].as_f64().unwrap() - 13.50).abs() < 0.05);
    assert!((position[1].as_f64().unwrap() - 52.36).abs() < 0.05);
    // EDDP: 8000 m Sicht und nur FEW003, also MVFR aus der Sicht.
    assert_eq!(station(&features, "EDDP")["properties"]["category"], "mvfr");
    // EDAH: OVC003, also LIFR.
    assert_eq!(station(&features, "EDAH")["properties"]["category"], "lifr");
    // Jede Kategorie ist eine der fünf Kennungen.
    for feature in &features {
        let category = feature["properties"]["category"].as_str().unwrap();
        assert!(["vfr", "mvfr", "ifr", "lifr", "unknown"].contains(&category));
    }

    // Zwei Stunden später sind alle Meldungen von 06:50 veraltet.
    let later = stations(&core, clock(120.0));
    assert_eq!(later.len(), features.len());
    assert_eq!(station(&later, "EDDB")["properties"]["stale"], true);

    // Die Marke der Anzeige ändert sich mit dem Bestand und mit der Zeit.
    let stamp = core.display(clock(0.0)).weather_stamp;
    assert_eq!(core.display(clock(0.2)).weather_stamp, stamp);
    assert_ne!(core.display(clock(120.0)).weather_stamp, stamp);
    assert_ne!(self::core().display(clock(0.0)).weather_stamp, stamp);

    // Der Kartenstil hat die Quelle und zeichnet sie.
    let style: Value = serde_json::from_str(&core.map_style(None)).unwrap();
    assert_eq!(style["sources"][SOURCE_WEATHER]["type"], "geojson");
    let layers = style["layers"].as_array().unwrap();
    assert!(layers.iter().any(|layer| layer["source"] == SOURCE_WEATHER));

    // Ohne Navigationsdaten ist die Lage keiner Station bekannt.
    let mut blind = Core::with_store(
        NavStore::in_memory(&NavData::default()).unwrap(),
        DataStatus {
            region: "DE".to_owned(),
            version: "leer".to_owned(),
            created: as_of(),
            sources: Vec::new(),
        },
    );
    let command = Command::IngestWeather {
        kind: WeatherKind::Metar,
        body: wx("metar.txt"),
        clock: clock(0.0),
    };
    match blind.execute(command).unwrap() {
        Outcome::WeatherLoaded(load) => {
            assert_eq!((load.reports, load.rejected, load.unplaced), (68, 0, 68));
        }
        other => panic!("{other:?}"),
    }
    assert!(stations(&blind, clock(0.0)).is_empty());
}

// ---------------------------------------------------------------------------
// WX-008 QNH aus dem METAR
// ---------------------------------------------------------------------------

/// UX-002: Das QNH, mit dem der Kern rechnet, steht in jedem Zustand als
/// Zeile bereit (im Navlog im Flug unter „Laufender Flug“): mit Wert und
/// Herkunft, und es folgt der Eingabe, der Station und dem Veralten wie
/// das QNH selbst. Die Ebenen ändern daran nichts.
#[test]
fn ux_002_qnh_line_says_what_the_core_calculates_with() {
    let hpa = |value: f64| Some(Qnh::from_hpa(value).unwrap());
    let mut core = with_weather();
    // Ohne QNH sagt die Zeile das.
    let line = core.display(clock(0.0)).qnh_line;
    assert_eq!(line.value, "nicht gesetzt");
    assert!(!line.entered);

    // Aus dem METAR der nächsten Station, mit Station, Entfernung und Alter.
    append(&mut core, "EDAZ");
    append(&mut core, "EDDH");
    let display = core.display(clock(0.0));
    assert_eq!(display.qnh_line.value, "1030 hPa");
    assert_eq!(
        display.qnh_line.origin,
        display.qnh_source.as_ref().unwrap().label()
    );
    assert!(display.qnh_line.origin.starts_with("von EDDB, "));
    assert!(display.qnh_line.origin.ends_with("Meldung 15 min alt"));
    assert!(!display.qnh_line.entered);

    // Auch mit ausgeblendeten Flugdaten steht die Zeile da.
    core.execute(Command::SetLayer {
        layer: Layer::FlightData,
        on: false,
    })
    .unwrap();
    assert_eq!(core.display(clock(0.0)).qnh_line, display.qnh_line);

    // Eine Eingabe geht vor und lässt sich zurücknehmen.
    route(&mut core, Command::SetQnh(hpa(1013.0)));
    let line = core.display(clock(0.0)).qnh_line;
    assert_eq!(
        (line.value.as_str(), line.origin.as_str()),
        ("1013 hPa", "eingegeben")
    );
    assert!(line.entered);
    route(&mut core, Command::SetQnh(None));
    assert_eq!(core.display(clock(0.0)).qnh_line, display.qnh_line);

    // Veraltet die Meldung, gibt es kein QNH mehr, und die Zeile sagt es.
    assert_eq!(core.display(clock(120.0)).qnh_line.value, "nicht gesetzt");
}

/// WX-008: Ohne Eingabe gilt das QNH der nächsten Station mit Station,
/// Entfernung und Alter; eine Eingabe geht vor; ist die Meldung veraltet
/// oder keine Station nah genug, bleibt es ohne QNH.
#[test]
fn wx_008_qnh_from_the_nearest_station() {
    let hpa = |value: f64| Some(Qnh::from_hpa(value).unwrap());
    let mut core = with_weather();
    // Ohne Position und ohne Route gibt es keinen Ort, auf den sich „die
    // nächste Station“ beziehen könnte.
    let display = core.display(clock(0.0));
    assert_eq!((display.qnh, display.qnh_source), (None, None));

    // Mit einer Route gilt ihr erster Wegpunkt: Schönhagen, nächste Station
    // Berlin mit Q1030.
    let status = append(&mut core, "EDAZ");
    assert_eq!(status.qnh, hpa(1030.0));
    let status = append(&mut core, "EDDH");
    assert_eq!(status.plan.as_ref().unwrap().qnh, hpa(1030.0));
    let display = core.display(clock(0.0));
    assert_eq!(display.qnh, hpa(1030.0));
    match display.qnh_source.unwrap() {
        QnhSource::Station {
            station,
            distance,
            age,
        } => {
            assert_eq!(station, "EDDB");
            assert!((15.0..18.0).contains(&distance.as_nm()));
            assert_eq!(age, Duration::from_secs(15 * 60));
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(core.qnh(), None, "eingegeben ist nichts");
    assert_eq!(core.qnh_in_use(), hpa(1030.0));

    // Mit einer eigenen Position gilt die Station, die ihr am nächsten
    // liegt: über Hamburg die von Hamburg mit Q1026.
    let fix = PositionFix {
        position: LatLon::new(53.63, 9.99).unwrap(),
        gnss_altitude: None,
        track: None,
        ground_speed: None,
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: Duration::from_secs(60),
    };
    core.execute(Command::ReportPosition(fix)).unwrap();
    let display = core.display(clock(1.0));
    assert_eq!(display.qnh, hpa(1026.0));
    assert!(matches!(
        display.qnh_source,
        Some(QnhSource::Station { ref station, .. }) if station == "EDDH"
    ));
    // Die Route rechnet mit demselben QNH wie die Anzeige.
    assert_eq!(core.route().unwrap().qnh, hpa(1026.0));

    // Eine Eingabe von Hand geht vor.
    let status = route(&mut core, Command::SetQnh(hpa(1013.0)));
    assert_eq!(status.qnh, hpa(1013.0));
    let display = core.display(clock(1.0));
    assert_eq!(display.qnh, hpa(1013.0));
    assert_eq!(display.qnh_source, Some(QnhSource::Manual));
    // Wird sie zurückgenommen, gilt wieder die Station.
    let status = route(&mut core, Command::SetQnh(None));
    assert_eq!(status.qnh, hpa(1026.0));

    // Veraltet: Zwei Stunden später gibt es kein QNH mehr.
    let display = core.display(clock(120.0));
    assert_eq!((display.qnh, display.qnh_source), (None, None));

    // Keine Station nah genug: München ist von Schönhagen 250 NM entfernt.
    let mut far = self::core();
    ingest(
        &mut far,
        WeatherKind::Metar,
        "METAR EDDM 010650Z 24008KT 9999 FEW030 05/02 Q1021",
        clock(0.0),
    );
    assert_eq!(append(&mut far, "EDAZ").qnh, None);
    // Eine Meldung ohne QNH liefert keines.
    let mut without = self::core();
    ingest(
        &mut without,
        WeatherKind::Metar,
        "METAR EDDB 010650Z 24008KT 9999 FEW030 05/02",
        clock(0.0),
    );
    assert_eq!(append(&mut without, "EDAZ").qnh, None);
}

// ---------------------------------------------------------------------------
// WX-011 Niederschlagsradar
// ---------------------------------------------------------------------------

/// WX-011: Das Radar ist an- und abschaltbar; eingeschaltet nennt die
/// Anzeige die Kacheln, die Zeit des Bildes und die Quelle.
#[test]
fn wx_011_radar_layer_with_time_and_source() {
    let mut core = core();
    assert!(core.display(clock(0.0)).radar.is_none());
    core.execute(Command::SetLayer {
        layer: Layer::Radar,
        on: true,
    })
    .unwrap();
    // 07:05 UTC: Das Bild von 06:55 ist das jüngste, das mindestens zehn
    // Minuten alt ist.
    let radar = core.display(clock(0.0)).radar.unwrap();
    assert_eq!(radar.frame, utc("2026-12-01T06:55:00Z"));
    assert_eq!(radar.age, Duration::from_secs(600));
    assert_eq!(radar.attribution, "Quelle: Deutscher Wetterdienst");
    assert!(
        radar
            .tiles
            .starts_with("https://maps.dwd.de/geoserver/dwd/wms?")
    );
    assert!(radar.tiles.contains("layers=dwd:Niederschlagsradar"));
    assert!(radar.tiles.contains("time=2026-12-01T06:55:00.000Z"));
    assert!(radar.tiles.contains("bbox={bbox-epsg-3857}"));
    // Vier Minuten später dasselbe Bild, fünf Minuten später das nächste.
    assert_eq!(core.display(clock(4.9)).radar.unwrap().frame, radar.frame);
    let next = core.display(clock(5.0)).radar.unwrap();
    assert_eq!(next.frame, utc("2026-12-01T07:00:00Z"));
    assert_ne!(next.tiles, radar.tiles);

    // Der Kartenstil nennt die Stelle, über der das Bild liegt: über dem
    // Land, unter allem, was die Luftfahrt zeichnet.
    let style: Value = serde_json::from_str(&core.map_style(None)).unwrap();
    let layers = style["layers"].as_array().unwrap();
    let anchor = layers
        .iter()
        .position(|layer| layer["id"] == LAYER_RADAR_ANCHOR)
        .unwrap();
    let weather = layers
        .iter()
        .position(|layer| layer["source"] == SOURCE_WEATHER)
        .unwrap();
    assert!(0 < anchor && anchor < weather);

    core.execute(Command::SetLayer {
        layer: Layer::Radar,
        on: false,
    })
    .unwrap();
    assert!(core.display(clock(5.0)).radar.is_none());
}

// ---------------------------------------------------------------------------
// BRF-002 Wetter in „Briefing“
// ---------------------------------------------------------------------------

/// BRF-002: Die Zeile „Wetter“ nennt Start, Ziel zur Ankunft und die
/// Stationen entlang der Route nach Flugkategorie; ohne geladenes oder mit
/// veraltetem Wetter ist sie „nicht geprüft“; sie sagt in jedem Zustand,
/// dass sie keine Flugwetterberatung ersetzt.
#[test]
fn brf_002_weather_row() {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    let disclaimer = "Ersetzt keine Flugwetterberatung";

    // Ohne Route und ohne Wetter: nicht geprüft.
    let mut core = core();
    let (state, reason, target) = weather_row(&mut core, clock(0.0));
    assert_eq!((state, target), (NotChecked, BriefingTarget::Route));
    assert!(reason.starts_with("Keine Route") && reason.ends_with(disclaimer));
    append(&mut core, "EDAZ");
    append(&mut core, "EDDH");
    let (state, reason, target) = weather_row(&mut core, clock(0.0));
    assert_eq!((state, target), (NotChecked, BriefingTarget::Weather));
    assert_eq!(reason, format!("Kein Wetter geladen. {disclaimer}"));

    // Mit Wetter, aber ohne Abflugzeit: Die Vorhersage zur Ankunft ist
    // nicht geprüft, und die Zeile sagt das.
    ingest(&mut core, WeatherKind::Metar, &wx("metar.txt"), clock(0.0));
    ingest(&mut core, WeatherKind::Taf, &wx("taf.txt"), clock(0.0));
    let (_, reason, _) = weather_row(&mut core, clock(0.0));
    assert!(
        reason.contains("Vorhersage zur Ankunft nicht geprüft: keine Ankunftszeit"),
        "{reason}"
    );

    // Mit Abflugzeit: Start über die Station Berlin, Ziel Hamburg, beide
    // CAVOK und damit VFR; die Vorhersage zur Ankunft VFR. Entlang der
    // Route liegt Lübeck mit 8000 m Sicht: MVFR, also ein Hinweis.
    fly(&mut core, "2026-12-01T10:00:00Z");
    let (state, reason, target) = weather_row(&mut core, clock(0.0));
    assert_eq!((state, target), (Notice, BriefingTarget::Weather));
    assert_eq!(
        reason,
        "Start EDDB (15 NM entfernt): VFR. Ziel EDDH: VFR, zur Ankunft 11:18 UTC laut TAF \
         EDDH VFR. Entlang der Route eine Station, schlechteste MVFR (EDHL). Ersetzt keine \
         Flugwetterberatung"
    );

    // Ankunft am nächsten Morgen: Die Vorhersage nennt MVFR und mit 30 %
    // zeitweise IFR. Das ist ein Problem, und die Zeile sagt, woher.
    route(
        &mut core,
        Command::SetDeparture {
            time: Some(utc("2026-12-02T05:30:00Z")),
            clock: clock(0.0),
        },
    );
    let (state, reason, _) = weather_row(&mut core, clock(0.0));
    assert_eq!(state, Problem);
    assert!(
        reason.contains("laut TAF EDDH MVFR, mit 30 % zeitweise IFR"),
        "{reason}"
    );

    // Zwei Stunden später sind alle Meldungen veraltet: nicht geprüft.
    let (state, reason, _) = weather_row(&mut core, clock(120.0));
    assert_eq!(state, NotChecked);
    assert!(
        reason.starts_with("Das geladene Wetter ist veraltet"),
        "{reason}"
    );
    assert!(reason.ends_with(disclaimer));

    // „In Ordnung“ steht nur da, wenn alles vorliegt und VFR meldet: Start,
    // Ziel und die Vorhersage zur Ankunft.
    let mut fine = self::core();
    append(&mut fine, "EDDB");
    append(&mut fine, "EDDH");
    fly(&mut fine, "2026-12-01T10:00:00Z");
    let metars = "METAR EDDB 010650Z 17007KT CAVOK M01/M02 Q1030\n\
                  METAR EDDH 010650Z 16008KT CAVOK 03/01 Q1026\n";
    ingest(&mut fine, WeatherKind::Metar, metars, clock(0.0));
    // Ohne Vorhersage für das Ziel bleibt es ein Hinweis.
    let (state, reason, _) = weather_row(&mut fine, clock(0.0));
    assert_eq!(state, Notice);
    assert!(
        reason.contains("keine Vorhersage zur Ankunftszeit"),
        "{reason}"
    );
    ingest(
        &mut fine,
        WeatherKind::Taf,
        "TAF EDDH 010500Z 0106/0212 17010KT CAVOK",
        clock(0.0),
    );
    let (state, reason, _) = weather_row(&mut fine, clock(0.0));
    assert_eq!(state, Ok);
    assert!(
        reason.starts_with("Start EDDB: VFR. Ziel EDDH: VFR, zur Ankunft 11:"),
        "{reason}"
    );
    assert!(reason.ends_with(disclaimer));
    // Eine tiefe Wolkendecke am Ziel ist ein Problem.
    let low = "METAR EDDB 010650Z 17007KT CAVOK M01/M02 Q1030\n\
               METAR EDDH 010650Z 16008KT 6000 OVC003 03/01 Q1026\n";
    ingest(&mut fine, WeatherKind::Metar, low, clock(11.0));
    let (state, reason, _) = weather_row(&mut fine, clock(11.0));
    assert_eq!(state, Problem);
    assert!(reason.contains("Ziel EDDH: LIFR"), "{reason}");
}

// ---------------------------------------------------------------------------
// UX-009 Quellenzeile: Wetter und Radar
// ---------------------------------------------------------------------------

/// UX-009: Solange METAR und Radar auf der Karte zu sehen sind, nennt die
/// Quellenzeile ihre Quelle und ihr Alter. Ist die Ebene aus, steht nichts
/// auf der Karte und deshalb auch keine Quelle dazu da.
#[test]
fn ux_009_weather_and_radar_name_source_and_age() {
    let set = |core: &mut Core, layer: Layer, on: bool| {
        core.execute(Command::SetLayer { layer, on }).unwrap();
    };
    // Ohne geladenes Wetter und ohne Radar: nur die Luftfahrtdaten.
    let mut empty = core();
    assert!(empty.display(clock(0.0)).sources.extras.is_empty());
    set(&mut empty, Layer::Radar, true);
    assert_eq!(
        empty.display(clock(0.0)).sources.extras,
        ["Radar 06:55 UTC, 10 min alt, Quelle: Deutscher Wetterdienst"]
    );

    let mut core = with_weather();
    assert_eq!(
        core.display(clock(4.0)).sources.extras,
        ["METAR: aviationweather.gov (NOAA/NWS), Abruf vor 4 min"]
    );
    set(&mut core, Layer::Radar, true);
    assert_eq!(
        core.display(clock(4.0)).sources.extras,
        [
            "METAR: aviationweather.gov (NOAA/NWS), Abruf vor 4 min",
            "Radar 06:55 UTC, 14 min alt, Quelle: Deutscher Wetterdienst"
        ]
    );
    // Die Ebene METAR aus: Die Stationen sind weg, ihre Quelle auch. Das
    // Wetter selbst bleibt geladen.
    set(&mut core, Layer::Metar, false);
    let state = core.display(clock(4.0));
    assert_eq!(
        state.sources.extras,
        ["Radar 06:55 UTC, 14 min alt, Quelle: Deutscher Wetterdienst"]
    );
    assert!(core.weather_status(clock(4.0)).metar.reports > 0);
    // Die Zeile mit den Luftfahrtdaten steht in jedem Fall da.
    assert!(
        state
            .sources
            .main
            .ends_with("· Entwicklungsstand, nicht für die Navigation")
    );
}

fn sketch(core: &mut Core, code: &str, at: Clock) -> AirfieldSketch {
    let command = Command::DescribeAirfield {
        airport: WaypointRef::parse(code).unwrap(),
        clock: at,
    };
    match core.execute(command).unwrap() {
        Outcome::Airfield(sketch) => *sketch,
        other => panic!("{other:?}"),
    }
}

/// UX-041: Die Skizze eines Flugplatzes nennt die Pisten aus den Daten mit
/// Quelle und Stand, den Wind mit Station und Alter und die Piste gegen den
/// Wind mit denselben Anteilen, die „Wind je Piste“ seit M8 nennt. Die
/// Daten von openAIP führen EDDB als 06R/24L und 06L/24R mit rechtweisend
/// 064° und 244°; die Skizze zeichnet, was dort steht.
#[test]
fn ux_041_sketch_with_the_wind_of_the_field() {
    let mut core = with_weather();
    let berlin = sketch(&mut core, "EDDB", clock(0.0));
    let names: Vec<String> = berlin.strips.iter().map(|strip| strip.name()).collect();
    assert_eq!(names, ["06R/24L", "06L/24R"]);
    assert_eq!(berlin.strips[0].line(), "06R/24L · 4000 × 60 m · Beton");
    assert_eq!(berlin.runway_source, "Pisten: openAIP, Stand 28.11.2026");
    assert_eq!(
        berlin.caveat,
        Some("Skizze aus Pistendaten, keine Anflugkarte")
    );
    assert!(berlin.missing.is_none() && berlin.doubt.is_none());
    // Zwei Pisten: Wo sie zueinander liegen, steht nicht in den Daten.
    assert_eq!(
        berlin.hints,
        ["Wo die Pisten zueinander liegen, steht nicht in den Daten"]
    );

    // EDDB meldet 170° mit 7 kt; die Meldung ist von 06:50 UTC.
    let wind = berlin.wind.as_ref().unwrap();
    assert_eq!(wind.text, "Wind aus 170° mit 7 kt");
    assert_eq!(wind.from.unwrap().as_degrees(), 170.0);
    assert_eq!(
        wind.source,
        "METAR EDDB · 15 min alt · aviationweather.gov (NOAA/NWS)"
    );
    assert!(wind.elsewhere.is_none());
    // Auf der 24 kommt der Wind 74° von links: 1,9 kt von vorn und 6,7 kt
    // von links, dieselben Zahlen wie in WX-009.
    let into = berlin.into_wind.as_ref().unwrap();
    assert_eq!(into.title(), "Pisten 24L und 24R liegen gegen den Wind");
    assert_eq!(
        into.components(),
        "Gegenwind 2 kt, Seitenwind 7 kt von links"
    );
    let m8 = weather(&mut core, "EDDB", clock(0.0));
    for strip in &berlin.strips {
        for end in &strip.ends {
            let line = m8
                .runway_winds
                .iter()
                .find(|line| line.designator == end.designator)
                .unwrap();
            assert_eq!(end.wind, Some(line.wind));
            assert_eq!(end.into_wind, end.designator.starts_with("24"));
        }
    }

    // Kreuzende Pisten in Hamburg: 160° mit 8 kt liegt fast auf der 15.
    let hamburg = sketch(&mut core, "EDDH", clock(0.0));
    let names: Vec<String> = hamburg.strips.iter().map(|strip| strip.name()).collect();
    assert_eq!(names, ["15/33", "05/23"]);
    assert_eq!(
        hamburg.into_wind.as_ref().unwrap().title(),
        "Piste 15 liegt gegen den Wind"
    );
}

/// UX-041: Hat der Platz keine eigene Meldung, stammt der Wind von der
/// nächsten Station, und die Skizze sagt das deutlich, mit Station und
/// Entfernung. Ist die Meldung zu alt oder keine Station nah genug (die
/// Grenzen von M8: 90 Minuten und 50 NM), gibt es keinen Wind und keine
/// Piste gegen den Wind, nur die Skizze und den Grund.
#[test]
fn ux_041_sketch_with_wind_from_elsewhere_or_none() {
    let mut loaded = with_weather();
    let field = sketch(&mut loaded, "EDAZ", clock(0.0));
    let names: Vec<String> = field.strips.iter().map(|strip| strip.name()).collect();
    assert_eq!(names, ["07/25"]);
    assert!(field.hints.is_empty());
    let wind = field.wind.as_ref().unwrap();
    assert_eq!(
        wind.elsewhere.as_deref().unwrap(),
        "Wind nicht vom Platz: EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt"
    );
    assert_eq!(
        wind.source,
        "METAR EDDB · 15 min alt · aviationweather.gov (NOAA/NWS)"
    );
    // 170° auf der 25 (252°): 82° von links.
    let into = field.into_wind.as_ref().unwrap();
    assert_eq!(into.title(), "Piste 25 liegt gegen den Wind");
    assert_eq!(
        into.components(),
        "Gegenwind 1 kt, Seitenwind 7 kt von links"
    );

    // Zwei Stunden später ist die Meldung veraltet.
    let later = sketch(&mut loaded, "EDAZ", clock(120.0));
    assert_eq!(later.strips.len(), 1);
    assert!(later.wind.is_none() && later.into_wind.is_none());
    assert_eq!(
        later.wind_missing.as_deref().unwrap(),
        "Kein Wind: Die Meldung von EDDB ist veraltet (2 h 15 min alt)"
    );
    assert!(later.strips[0].ends.iter().all(|end| end.wind.is_none()));

    // Ohne geladenes Wetter.
    let mut empty = core();
    let nothing = sketch(&mut empty, "EDAZ", clock(0.0));
    assert_eq!(nothing.strips.len(), 1);
    assert_eq!(
        nothing.wind_missing.as_deref().unwrap(),
        "Kein Wind: noch kein Wetter geladen"
    );

    // Geladen, aber keine Station im Umkreis von 50 NM.
    ingest(
        &mut empty,
        WeatherKind::Metar,
        "METAR EDDM 010650Z 24010KT 9999 FEW030 05/02 Q1021",
        clock(0.0),
    );
    let far = sketch(&mut empty, "EDAZ", clock(0.0));
    assert_eq!(
        far.wind_missing.as_deref().unwrap(),
        "Kein Wind: keine Station mit METAR im Umkreis von 50 NM"
    );
    assert!(far.into_wind.is_none() && far.into_wind_missing.is_none());
}

/// UX-041: Die Bezeichnung einer Piste ist missweisend, die Richtung in den
/// Daten rechtweisend, der Wind aus dem METAR rechtweisend. Liegen
/// Bezeichnung und Richtung, mit der Missweisung am Platz umgerechnet,
/// mehr als 15 Grad auseinander, sagt die Skizze das und nennt keine Piste
/// gegen den Wind. Zwei Plätze aus dem echten Export von openAIP: Uslar
/// (EDVD, 07/25 mit 056° und 236°) und Offenburg (EDTO, 02/20 mit 016° und
/// 185°). Welche Angabe stimmt, entscheidet der Kern nicht.
#[test]
fn ux_041_sketch_flags_runways_whose_name_and_direction_disagree() {
    let mut core = with_weather();
    // Uslar bekommt den Wind von Kassel-Calden.
    let uslar = sketch(&mut core, "EDVD", clock(0.0));
    assert_eq!(
        uslar.doubt.as_deref().unwrap(),
        "Bezeichnung und Richtung der Pisten 07 (056° rechtweisend) und 25 (236° \
         rechtweisend) passen in den Daten nicht zusammen"
    );
    let wind = uslar.wind.as_ref().unwrap();
    assert_eq!(wind.text, "Wind aus 150° mit 6 kt");
    assert!(wind.elsewhere.as_deref().unwrap().contains("EDVK"));
    assert!(uslar.into_wind.is_none());
    assert_eq!(
        uslar.into_wind_missing.as_deref().unwrap(),
        "Keine Piste gegen den Wind genannt: Die Richtung ist fraglich"
    );
    // Gezeichnet ist die Richtung aus den Daten, und keine ist
    // hervorgehoben.
    let ends = &uslar.strips[0].ends;
    assert_eq!(ends[0].heading.as_degrees(), 56.0);
    assert!(ends.iter().all(|end| end.doubtful && !end.into_wind));

    // Offenburg: Die Richtungen der beiden Enden sind einander nicht
    // entgegengesetzt. Es bleibt eine Piste, und beides steht da.
    let offenburg = sketch(&mut core, "EDTO", clock(0.0));
    let names: Vec<String> = offenburg.strips.iter().map(|strip| strip.name()).collect();
    assert_eq!(names, ["02/20"]);
    assert_eq!(
        offenburg.doubt.as_deref().unwrap(),
        "Bezeichnung und Richtung der Piste 20 (185° rechtweisend) passen in den Daten nicht \
         zusammen"
    );
    assert_eq!(
        offenburg.hints,
        [
            "Piste 02/20: Die Richtungen der beiden Enden passen in den Daten nicht zusammen \
          (016° und 185°); gezeichnet ist die erste"
        ]
    );

    // Im ganzen Export sind es wenige Plätze, und die großen sind nicht
    // darunter. Die Zahl hält fest, was die Schwelle von 15 Grad fängt.
    let mut flagged = Vec::new();
    for airport in &germany().airports {
        let Some(code) = airport.icao.as_deref() else {
            continue;
        };
        if sketch(&mut core, code, clock(0.0)).doubt.is_some() {
            flagged.push(code.to_owned());
        }
    }
    // Im Export vom 28.11.2026 sind es genau diese drei. EDDB ist nicht
    // dabei: Dort passen Bezeichnung (06, 24) und Richtung in den Daten
    // zusammen, auch wenn beide gegen das Luftfahrthandbuch zu prüfen sind.
    flagged.sort();
    assert_eq!(flagged, ["EDRC", "EDTO", "EDVD"]);
}
