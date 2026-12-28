//! Nachweise für den zweiten Schritt des Umbaus der Bedienung nach
//! `docs/bedienung-c3.md`, soweit sie im Kern liegen: UX-010 (Planung als
//! Seite) und UX-011 (Stand der Schritte).
//!
//! Flugplätze und Lufträume sind der echte Export von openAIP für DE vom
//! 28.11.2026 aus `fixtures/openaip/` (CC BY-NC 4.0). Flugzeug und Beladung
//! sind erfunden. Kein Mensch hat die Daten gegen die ICAO-Karte geprüft.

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
use ofd_core::phase::Phase;
use ofd_core::time::unix_seconds;
use ofd_core::{
    Briefing, BriefingState, BriefingTopic, Clock, Command, Core, DataStatus, FocusTarget, Outcome,
    PlanPage, PlanPlace, PlanPrimary, PlanStep, PlanView, PointLevel, ResultCell, ResultTone,
    RouteEdit, RouteStatus, StepState, WaypointRef,
};
use ofd_flight::{
    AircraftKind, AircraftProfile, EnvelopePoint, FuelFlow, FuelVolume, LoadSheet, LoadStation,
    SpeedUnit, Wind,
};
use ofd_navdata::{CalendarDate, NavData, NavStore, PackageSource, UtcTime, openaip};
use ofd_units::{AltitudeAmsl, Distance, Mass, Speed, TrueCourse};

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

/// Die Uhr am 2.12.2026 um 13:40 UTC, `seconds` Sekunden nach dem Start
/// der App.
fn clock(seconds: f64) -> Clock {
    let start = unix_seconds(utc("2026-12-02T13:40:00Z"));
    Clock::from_seconds(seconds, start + seconds).unwrap()
}

/// Abflug am 3.12.2026 um 10:00 UTC: mitten am Tag.
const DEPARTURE: &str = "2026-12-03T10:00:00Z";

fn route(core: &mut Core, command: Command) -> RouteStatus {
    match core.execute(command).unwrap() {
        Outcome::Route(status) => *status,
        other => panic!("{other:?}"),
    }
}

fn append(core: &mut Core, code: &str) {
    route(
        core,
        Command::EditRoute(RouteEdit::Append(WaypointRef::Airport(code.to_owned()))),
    );
}

fn liters(value: f64) -> FuelVolume {
    FuelVolume::from_liters(value).unwrap()
}

fn kg(value: f64) -> Mass {
    Mass::from_kg(value).unwrap()
}

fn meters(value: f64) -> Distance {
    Distance::from_m(value).unwrap()
}

/// Ein erfundenes Beladeblatt: leer 530 kg, höchstens 750 kg, zwei
/// Stationen, Hüllkurve.
fn sheet() -> LoadSheet {
    let point = |arm: f64, mass: f64| EnvelopePoint {
        arm: meters(arm),
        mass: kg(mass),
    };
    LoadSheet {
        stations: vec![
            LoadStation {
                id: 1,
                name: "Pilot und Fluggast".to_owned(),
                arm: meters(0.143),
                max_mass: None,
            },
            LoadStation {
                id: 2,
                name: "Gepäck".to_owned(),
                arm: meters(0.824),
                max_mass: Some(kg(20.0)),
            },
        ],
        fuel_arm: Some(meters(0.824)),
        fuel_density_kg_per_l: Some(0.72),
        envelope: vec![
            point(0.202, 520.0),
            point(0.202, 730.0),
            point(0.208, 750.0),
            point(0.386, 750.0),
            point(0.386, 520.0),
        ],
        ..LoadSheet::new(kg(530.0), meters(0.245), kg(750.0))
    }
}

/// Ein erfundenes Flugzeug: 110 kt, 28 l/h, 100 l Tank, 45 min Reserve,
/// mit Beladeblatt.
fn profile() -> AircraftProfile {
    AircraftProfile {
        name: "Reiseflugzeug".to_owned(),
        registration: Some("D-EABC".to_owned()),
        kind: Some(AircraftKind::Aeroplane),
        cruise_speed: Some(Speed::from_kt(110.0).unwrap()),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(28.0).unwrap()),
        usable_fuel: Some(liters(100.0)),
        reserve: Duration::from_secs(45 * 60),
        speed_unit: SpeedUnit::Knots,
        load_sheet: Some(sheet()),
        ..AircraftProfile::named("")
    }
}

/// Legt das Flugzeug an und wählt es für den offenen Flug.
fn choose_aircraft(core: &mut Core, profile: AircraftProfile) {
    let id = match core
        .execute(Command::CreateAircraft {
            profile,
            clock: clock(0.0),
        })
        .unwrap()
    {
        Outcome::Hangar(hangar) => hangar.changed.unwrap(),
        other => panic!("{other:?}"),
    };
    route(
        core,
        Command::SetFlightAircraft {
            aircraft: Some(id),
            clock: clock(0.0),
        },
    );
}

fn set_altitude(core: &mut Core, feet: Option<f64>) {
    core.execute(Command::SetPlannedAltitude(
        feet.map(|feet| AltitudeAmsl::from_ft(feet).unwrap()),
    ))
    .unwrap();
}

fn set_departure(core: &mut Core, time: Option<&str>) {
    route(
        core,
        Command::SetDeparture {
            time: time.map(utc),
            clock: clock(0.0),
        },
    );
}

fn set_fuel(core: &mut Core, value: Option<f64>) {
    route(
        core,
        Command::SetFuelOnBoard {
            fuel: value.map(liters),
            clock: clock(0.0),
        },
    );
}

fn set_load(core: &mut Core, station: u32, mass_kg: Option<f64>) {
    core.execute(Command::SetStationLoad {
        station,
        mass: mass_kg.map(kg),
        clock: clock(0.0),
    })
    .unwrap();
}

fn set_wind(core: &mut Core, wind: Option<(f64, f64)>) {
    route(
        core,
        Command::SetWind {
            wind: wind.map(|(from, speed)| Wind {
                from: TrueCourse::from_degrees(from).unwrap(),
                speed: Speed::from_kt(speed).unwrap(),
            }),
            clock: clock(0.0),
        },
    );
}

/// Der Flug Schönhagen – Dresden, fertig geplant: Flugzeug mit Beladeblatt,
/// 3500 ft, Abflug am Tag, 60 l an Bord, 150 kg auf den Sitzen.
fn planned(core: &mut Core) {
    append(core, "EDAZ");
    append(core, "EDDC");
    choose_aircraft(core, profile());
    set_altitude(core, Some(3500.0));
    set_departure(core, Some(DEPARTURE));
    set_fuel(core, Some(60.0));
    set_load(core, 1, Some(150.0));
}

fn page_at(core: &mut Core, local_offset_s: Option<i32>) -> PlanPage {
    let command = Command::DescribePlanPage {
        clock: clock(0.0),
        local_offset_s,
    };
    match core.execute(command).unwrap() {
        Outcome::PlanPage(page) => *page,
        other => panic!("{other:?}"),
    }
}

fn page(core: &mut Core) -> PlanPage {
    page_at(core, None)
}

fn briefing(core: &mut Core) -> Briefing {
    let command = Command::DescribeBriefing {
        clock: clock(0.0),
        local_offset_s: None,
    };
    match core.execute(command).unwrap() {
        Outcome::Briefing(briefing) => briefing,
        other => panic!("{other:?}"),
    }
}

fn cell<'a>(page: &'a PlanPage, label: &str) -> &'a ResultCell {
    page.result
        .iter()
        .find(|cell| cell.label == label)
        .unwrap_or_else(|| panic!("kein Wert „{label}“"))
}

/// Wert, Einheit, Notiz und Ton eines Werts im Ergebnis.
fn shown<'a>(page: &'a PlanPage, label: &str) -> (&'a str, &'a str, &'a str, ResultTone) {
    let cell = cell(page, label);
    (
        cell.value.as_str(),
        cell.unit,
        cell.note.as_str(),
        cell.tone,
    )
}

fn open(page: &PlanPage, step: PlanStep) -> Vec<&str> {
    page.step(step)
        .unwrap()
        .open
        .iter()
        .map(|point| point.text.as_str())
        .collect()
}

/// Die Stufen der Punkte eines Schritts, in der Reihenfolge der Punkte.
fn levels(page: &PlanPage, step: PlanStep) -> Vec<PointLevel> {
    page.step(step)
        .unwrap()
        .open
        .iter()
        .map(|point| point.level)
        .collect()
}

fn state(page: &PlanPage, step: PlanStep) -> StepState {
    page.step(step).unwrap().state
}

/// UX-010: Ein Flug ohne Route heißt „Neuer Flug“. Jeder Wert im Ergebnis
/// sagt, warum er fehlt, und jeder Schritt, was offen ist.
#[test]
fn ux_010_empty_flight_is_a_new_flight() {
    let mut core = core();
    let page = page(&mut core);

    // Die App öffnet mit der Karte (UX-044); „Plan“ führt in den Schritt
    // Route.
    assert_eq!(page.place.view, PlanView::Map);
    assert_eq!(page.place.step, PlanStep::Route);
    assert_eq!(page.title, "Neuer Flug");
    assert_eq!(page.subtitle, "Abflugzeit offen · kein Flugzeug gewählt");
    assert_eq!(page.primary, PlanPrimary::Next(PlanStep::Aircraft));

    assert_eq!(
        page.result
            .iter()
            .map(|cell| cell.label)
            .collect::<Vec<_>>(),
        [
            "Strecke",
            "Flugzeit",
            "Kraftstoff bei Landung",
            "Reserve",
            "Tageslicht",
            "Briefing"
        ]
    );
    use ResultTone::Plain;
    assert_eq!(shown(&page, "Strecke"), ("–", "", "ohne Route", Plain));
    assert_eq!(shown(&page, "Flugzeit"), ("–", "", "ohne Navlog", Plain));
    assert_eq!(
        shown(&page, "Kraftstoff bei Landung"),
        ("–", "", "nicht beurteilt", Plain)
    );
    assert_eq!(shown(&page, "Reserve"), ("–", "", "nicht beurteilt", Plain));
    assert_eq!(
        shown(&page, "Tageslicht"),
        ("–", "", "ohne Abflugzeit", Plain)
    );
    assert_eq!(
        cell(&page, "Strecke").spoken(),
        "Strecke kein Wert, ohne Route"
    );

    // Vier Reiter in fester Reihenfolge, jeder offen und keiner mit einem
    // Problem: Was fehlt, steht dem Flug nicht entgegen.
    assert_eq!(
        page.steps.iter().map(|step| step.step).collect::<Vec<_>>(),
        PlanStep::ALL
    );
    assert_eq!(
        open(&page, PlanStep::Route),
        [
            "Start und Ziel fehlen",
            "Flughöhe fehlt",
            "Abflugzeit fehlt"
        ]
    );
    assert_eq!(open(&page, PlanStep::Aircraft), ["Kein Flugzeug gewählt"]);
    assert_eq!(open(&page, PlanStep::Navlog), ["Ohne Route kein Navlog"]);
    for step in PlanStep::ALL {
        assert_eq!(state(&page, step), StepState::Open, "{step:?}");
        assert!(
            levels(&page, step)
                .iter()
                .all(|level| *level == PointLevel::Open),
            "{step:?}"
        );
    }
    assert_eq!(
        page.step(PlanStep::Route).unwrap().spoken(),
        "Schritt 1 von 4, Route, 3 Punkte offen"
    );

    // Mit einem Wegpunkt steht er als Überschrift da, und nur das Ziel
    // fehlt noch.
    append(&mut core, "EDAZ");
    let page = self::page(&mut core);
    assert_eq!(page.title, "EDAZ");
    assert_eq!(
        open(&page, PlanStep::Route),
        ["Das Ziel fehlt", "Flughöhe fehlt", "Abflugzeit fehlt"]
    );
}

/// UX-010: Die Seite nennt den Flug und sein Ergebnis. Die Zahlen sind die
/// der Route: 68,155 NM Schönhagen – Dresden, bei 110 kt 37 min, bei
/// 28 l/h 17,3 l.
#[test]
fn ux_010_page_names_the_flight_and_its_result() {
    let mut core = core();
    planned(&mut core);
    let page = page(&mut core);

    assert_eq!(page.title, "EDAZ → EDDC");
    assert_eq!(
        page.subtitle,
        "03.12.2026 · Abflug 10:00 UTC · Reiseflugzeug (D-EABC)"
    );
    use ResultTone::{Good, Plain};
    assert_eq!(shown(&page, "Strecke"), ("68,2", "NM", "", Plain));
    assert_eq!(shown(&page, "Flugzeit"), ("0:37", "h", "", Plain));
    // 60 l an Bord, 17,3 l für die Route.
    assert_eq!(
        shown(&page, "Kraftstoff bei Landung"),
        ("43", "l", "", Plain)
    );
    assert_eq!(shown(&page, "Reserve"), ("45", "min", "eingehalten", Good));
    assert_eq!(
        shown(&page, "Tageslicht"),
        ("bei Tag", "", "Ankunft 10:37 UTC", Good)
    );
    assert_eq!(cell(&page, "Strecke").spoken(), "Strecke 68,2 NM");
    assert_eq!(
        cell(&page, "Reserve").spoken(),
        "Reserve 45 min, eingehalten"
    );

    // „Briefing“ zählt die Zeilen der Liste, die in Ordnung sind, und sagt
    // klein darunter, was den übrigen fehlt: ein Hinweis (Lufträume mit
    // Freigabe) und vier Zeilen, die sich nicht prüfen ließen (Gelände,
    // Wetter, NOTAMs, Flugplan). Ein Urteil über den Flug ist das nicht.
    let rows = briefing(&mut core).rows;
    let fine = rows
        .iter()
        .filter(|row| row.state == BriefingState::Ok)
        .count();
    assert_eq!(rows.len(), 9);
    assert_eq!(
        shown(&page, "Briefing"),
        (
            format!("{fine} von 9").as_str(),
            "",
            "1 Hinweis, 4 nicht geprüft",
            ResultTone::Plain
        )
    );
    assert_eq!(fine, 4);
    assert_eq!(
        cell(&page, "Briefing").spoken(),
        "Briefing 4 von 9, 1 Hinweis, 4 nicht geprüft"
    );
    assert!(fine >= 4, "{rows:?}");

    // Mit Ortszeit stehen Datum und Uhrzeiten am Ort da, die Weltzeit
    // dahinter.
    let local = page_at(&mut core, Some(3600));
    assert_eq!(
        local.subtitle,
        "03.12.2026 · Abflug 11:00 (10:00 UTC) · Reiseflugzeug (D-EABC)"
    );
    assert_eq!(cell(&local, "Tageslicht").note, "Ankunft 11:37 (10:37 UTC)");
    // Kurz vor Mitternacht UTC ist am Ort schon der nächste Tag.
    set_departure(&mut core, Some("2026-12-03T23:30:00Z"));
    assert!(
        page_at(&mut core, Some(3600))
            .subtitle
            .starts_with("04.12.2026 · Abflug 00:30 (23:30 UTC)")
    );

    // Eine Zwischenlandung steht in der Überschrift zwischen Start und
    // Ziel, die Flugzeit nennt die Etappen.
    let mut core = self::core();
    append(&mut core, "EDAZ");
    append(&mut core, "EDAK");
    append(&mut core, "EDDC");
    choose_aircraft(&mut core, profile());
    assert_eq!(self::page(&mut core).title, "EDAZ → EDDC");
    route(
        &mut core,
        Command::EditRoute(RouteEdit::SetStop {
            index: 1,
            stop: Some(ofd_core::PlannedStop {
                ground_time: Duration::from_secs(30 * 60),
                fuel_on_departure: None,
            }),
        }),
    );
    let staged = self::page(&mut core);
    assert_eq!(staged.title, "EDAZ → EDAK → EDDC");
    assert_eq!(cell(&staged, "Flugzeit").note, "2 Etappen");
}

/// UX-011: Das Urteil zum Kraftstoff steht unter „Reserve“ in der neuen
/// Wortwahl, und was nicht in Ordnung ist, hält den Schritt Flugzeug offen.
#[test]
fn ux_011_fuel_verdict_in_the_result_and_in_the_step() {
    let mut core = core();
    planned(&mut core);
    assert_eq!(
        state(&page(&mut core), PlanStep::Aircraft),
        StepState::Complete
    );

    // 30 l an Bord: 17,3 l für die Route, es bleiben 12,7 l; die Reserve
    // von 45 min sind 21 l.
    set_fuel(&mut core, Some(30.0));
    let page = self::page(&mut core);
    assert_eq!(
        shown(&page, "Reserve"),
        ("45", "min", "unterschritten", ResultTone::Caution)
    );
    assert_eq!(shown(&page, "Kraftstoff bei Landung").0, "13");
    let points = open(&page, PlanStep::Aircraft);
    assert_eq!(points.len(), 1, "{points:?}");
    assert!(
        points[0].starts_with("Kraftstoff: Reserve unterschritten"),
        "{points:?}"
    );
    // In der Liste „Briefing“ ist das ein Hinweis: Der Schritt ist offen
    // und zeigt kein Warnzeichen.
    assert_eq!(state(&page, PlanStep::Aircraft), StepState::Open);

    // 10 l an Bord genügen nicht bis zum Ziel.
    set_fuel(&mut core, Some(10.0));
    let page = self::page(&mut core);
    assert_eq!(
        shown(&page, "Reserve"),
        (
            "45",
            "min",
            "Kraftstoff nicht ausreichend",
            ResultTone::Problem
        )
    );
    assert_eq!(shown(&page, "Kraftstoff bei Landung").0, "0");
    assert!(
        open(&page, PlanStep::Aircraft)
            .iter()
            .any(|point| point.starts_with("Kraftstoff nicht ausreichend: ")),
        "{:?}",
        open(&page, PlanStep::Aircraft)
    );
    // Das steht dem Flug entgegen: Der Schritt zeigt das Warnzeichen.
    assert_eq!(state(&page, PlanStep::Aircraft), StepState::Problem);

    // Ohne Angabe rechnet der Kern mit dem vollen Tank und sagt das: Der
    // Wert ist kein grünes Urteil über das, was an Bord ist.
    set_fuel(&mut core, None);
    let page = self::page(&mut core);
    assert_eq!(
        shown(&page, "Kraftstoff bei Landung"),
        ("83", "l", "mit vollem Tank gerechnet", ResultTone::Caution)
    );
    // Mit dem vollen Tank ist das Flugzeug 2 kg zu schwer: Das ist das
    // Problem des Schritts. Der angenommene Tank selbst ist ein Hinweis
    // und steht dahinter.
    assert_eq!(state(&page, PlanStep::Aircraft), StepState::Problem);
    assert_eq!(
        levels(&page, PlanStep::Aircraft),
        [PointLevel::Problem, PointLevel::Open]
    );
    assert!(
        open(&page, PlanStep::Aircraft)[0].starts_with("Masse und Schwerpunkt: Abflugmasse"),
        "{:?}",
        open(&page, PlanStep::Aircraft)
    );
    assert!(
        open(&page, PlanStep::Aircraft)
            .iter()
            .any(|point| point.contains("Was an Bord ist, ist nicht angegeben")),
        "{:?}",
        open(&page, PlanStep::Aircraft)
    );
}

/// UX-011: Ein Schritt ist offen, solange eine Angabe fehlt, die in ihm
/// gemacht wird, und vollständig, sobald alles da ist. Der Weg eines Flugs
/// vom leeren Blatt bis zum Briefing.
#[test]
fn ux_011_steps_say_what_is_open() {
    use StepState::{Complete, Open, Problem};
    let mut core = core();

    // Schritt Route: Wegpunkte, Flughöhe, Abflugzeit.
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let page = self::page(&mut core);
    assert_eq!(
        open(&page, PlanStep::Route),
        ["Flughöhe fehlt", "Abflugzeit fehlt"]
    );
    set_altitude(&mut core, Some(3500.0));
    assert_eq!(
        open(&self::page(&mut core), PlanStep::Route),
        ["Abflugzeit fehlt"]
    );
    set_departure(&mut core, Some(DEPARTURE));
    let page = self::page(&mut core);
    assert_eq!(state(&page, PlanStep::Route), Complete);
    assert!(open(&page, PlanStep::Route).is_empty());
    // Ein Luftraum mit Freigabe auf der Route ist ein Hinweis im Briefing
    // und hält die Route nicht offen; dass kein Geländepaket geladen ist,
    // ist eine Sache der Daten.
    let rows = briefing(&mut core).rows;
    let row = |topic: BriefingTopic| rows.iter().find(|row| row.topic == topic).unwrap();
    assert_eq!(row(BriefingTopic::Airspaces).state, BriefingState::Notice);
    assert_eq!(row(BriefingTopic::Terrain).state, BriefingState::NotChecked);

    // Schritt Flugzeug: ohne Flugzeug steht genau das da, nicht dreimal.
    assert_eq!(open(&page, PlanStep::Aircraft), ["Kein Flugzeug gewählt"]);
    assert_eq!(open(&page, PlanStep::Navlog), ["Ohne Flugzeug kein Navlog"]);

    // Ein Flugzeug ohne Reisegeschwindigkeit und ohne Beladeblatt.
    choose_aircraft(
        &mut core,
        AircraftProfile {
            cruise_speed: None,
            load_sheet: None,
            ..profile()
        },
    );
    let page = self::page(&mut core);
    assert_eq!(
        open(&page, PlanStep::Aircraft),
        [
            "Das Flugzeug nennt keine Reisegeschwindigkeit",
            "Masse und Schwerpunkt: Das Flugzeug hat kein Beladeblatt"
        ]
    );
    assert_eq!(
        open(&page, PlanStep::Navlog),
        ["Das Flugzeug nennt keine Reisegeschwindigkeit"]
    );

    // Das Flugzeug mit allem: Es fehlen Kraftstoff an Bord und Beladung.
    choose_aircraft(&mut core, profile());
    let page = self::page(&mut core);
    assert_eq!(state(&page, PlanStep::Aircraft), Open);
    let points = open(&page, PlanStep::Aircraft);
    assert_eq!(points.len(), 2, "{points:?}");
    assert!(points[0].starts_with("Kraftstoff: Reserve eingehalten mit vollem Tank"));
    assert_eq!(points[1], "Masse und Schwerpunkt: Keine Beladung angegeben");
    assert_eq!(state(&page, PlanStep::Navlog), Complete);

    set_fuel(&mut core, Some(60.0));
    set_load(&mut core, 1, Some(150.0));
    let page = self::page(&mut core);
    assert_eq!(state(&page, PlanStep::Aircraft), Complete);
    assert_eq!(state(&page, PlanStep::Route), Complete);
    assert_eq!(state(&page, PlanStep::Navlog), Complete);

    // Zu schwer beladen: Der Schritt Flugzeug hat ein Problem, mit dem
    // Grund aus der Liste.
    set_load(&mut core, 1, Some(250.0));
    let page = self::page(&mut core);
    assert_eq!(state(&page, PlanStep::Aircraft), Problem);
    let points = open(&page, PlanStep::Aircraft);
    assert_eq!(points.len(), 1, "{points:?}");
    assert!(
        points[0].starts_with("Masse und Schwerpunkt: "),
        "{points:?}"
    );
    assert_eq!(
        briefing(&mut core)
            .rows
            .iter()
            .find(|row| row.topic == BriefingTopic::MassBalance)
            .unwrap()
            .state,
        BriefingState::Problem
    );
    set_load(&mut core, 1, Some(150.0));

    // Schritt Navlog: Ein Wind, mit dem sich die Route nicht fliegen lässt,
    // und eine Ankunft bei Nacht.
    set_wind(&mut core, Some((240.0, 150.0)));
    let page = self::page(&mut core);
    // Mit diesem Wind lässt sich die Route nicht fliegen: ein Problem.
    assert_eq!(state(&page, PlanStep::Navlog), Problem);
    assert_eq!(open(&page, PlanStep::Navlog).len(), 1);
    assert!(
        open(&page, PlanStep::Navlog)[0].starts_with("Leg 1: "),
        "{:?}",
        open(&page, PlanStep::Navlog)
    );
    assert_eq!(shown(&page, "Flugzeit").2, "ohne Navlog");
    // Ohne Navlog gibt es kein Urteil zum Kraftstoff; behoben wird das
    // nicht im Schritt Flugzeug.
    assert!(
        open(&page, PlanStep::Aircraft)
            .iter()
            .all(|point| !point.starts_with("Kraftstoff")),
        "{:?}",
        open(&page, PlanStep::Aircraft)
    );
    set_wind(&mut core, None);

    set_departure(&mut core, Some("2026-12-03T17:00:00Z"));
    let page = self::page(&mut core);
    assert_eq!(state(&page, PlanStep::Navlog), Open);
    let points = open(&page, PlanStep::Navlog);
    assert_eq!(points.len(), 1, "{points:?}");
    assert!(points[0].starts_with("Tageslicht: "), "{points:?}");
    assert!(points[0].contains("Nacht"), "{points:?}");
    // Im Ergebnis hat die Angabe dieselbe Stufe wie in der Liste
    // „Briefing“ und am Reiter: ein Hinweis, kein Problem.
    assert_eq!(
        shown(&page, "Tageslicht"),
        ("Nacht", "", "Ankunft 17:37 UTC", ResultTone::Caution)
    );
    // Die Abflugzeit ist angegeben: Die Route bleibt vollständig.
    assert_eq!(state(&page, PlanStep::Route), Complete);
    set_departure(&mut core, Some(DEPARTURE));
    assert_eq!(state(&self::page(&mut core), PlanStep::Navlog), Complete);
}

/// UX-011: Der Schritt Briefing ist offen, solange nicht jede Zeile der
/// Liste „in Ordnung“ ist, und nennt jede solche Zeile mit ihrem Zustand.
/// Die Zeile NOTAMs ist nie „in Ordnung“ (BRF-004): Der Schritt bekommt
/// keinen Haken.
#[test]
fn ux_011_briefing_step_follows_the_list() {
    let mut core = core();
    planned(&mut core);
    let page = page(&mut core);
    let rows = briefing(&mut core).rows;

    let expected: Vec<String> = rows
        .iter()
        .filter(|row| row.state != BriefingState::Ok)
        .map(|row| format!("{}: {}", row.topic, row.state))
        .collect();
    assert_eq!(open(&page, PlanStep::Briefing), expected);
    assert_eq!(state(&page, PlanStep::Briefing), StepState::Open);
    assert!(
        expected.iter().any(|point| point.starts_with("NOTAMs: ")),
        "{expected:?}"
    );
    // Die Zeilen der früheren Schritte zählen hier mit, auch wenn sie ihren
    // eigenen Schritt nicht offen halten.
    assert!(
        expected.contains(&"Lufträume mit Freigabe: Hinweis".to_owned()),
        "{expected:?}"
    );
    assert_eq!(state(&page, PlanStep::Route), StepState::Complete);
    // Die Zahl im Ergebnis und die Punkte am Reiter ergeben zusammen die
    // Liste.
    let fine = rows.len() - expected.len();
    assert_eq!(cell(&page, "Briefing").value, format!("{fine} von 9"));
    assert_eq!(
        page.step(PlanStep::Briefing).unwrap().spoken(),
        format!("Schritt 4 von 4, Briefing, {} Punkte offen", expected.len())
    );
    assert_eq!(
        page.step(PlanStep::Route).unwrap().spoken(),
        "Schritt 1 von 4, Route, vollständig"
    );
}

/// UX-011: Der Stand eines Schritts hat drei Stufen. „Problem“ ist er nur,
/// wenn etwas dem Flug entgegensteht; die Stufe kommt von der Liste
/// „Briefing“. Die Probleme stehen in der Liste der Punkte zuerst, und die
/// kleine Zeile unter „Briefing“ im Ergebnis sagt in denselben Stufen, was
/// der Liste fehlt.
#[test]
fn ux_011_three_levels_follow_the_briefing() {
    use BriefingState::{NotChecked, Notice, Ok, Problem};
    let mut core = core();

    // Ein neuer, leerer Flug: vier Reiter „offen“, nirgends ein Problem.
    let empty = page(&mut core);
    assert_eq!(
        PlanStep::ALL.map(|step| state(&empty, step)),
        [StepState::Open; 4]
    );
    let rows = briefing(&mut core).rows;
    assert!(rows.iter().all(|row| row.state != Problem), "{rows:?}");
    let count = |rows: &[ofd_core::BriefingRow], state: BriefingState| {
        rows.iter().filter(|row| row.state == state).count()
    };
    // Ohne Route lässt sich außer den Daten nichts prüfen.
    assert_eq!(
        [Ok, Notice, NotChecked].map(|state| count(&rows, state)),
        [1, 0, 8]
    );
    assert_eq!(
        shown(&empty, "Briefing"),
        ("1 von 9", "", "8 nicht geprüft", ResultTone::Plain)
    );

    // Der geplante Flug: Das Briefing hat nur Hinweise und Zeilen, die sich
    // nicht prüfen ließen. Der Reiter ist offen, ohne Warnzeichen.
    planned(&mut core);
    let fine = page(&mut core);
    let rows = briefing(&mut core).rows;
    assert_eq!(count(&rows, Problem), 0, "{rows:?}");
    assert_eq!(state(&fine, PlanStep::Briefing), StepState::Open);
    assert!(
        levels(&fine, PlanStep::Briefing)
            .iter()
            .all(|level| *level == PointLevel::Open)
    );
    let note = cell(&fine, "Briefing").note.clone();
    assert!(!note.contains("Problem"), "{note}");
    assert_eq!(note, "1 Hinweis, 4 nicht geprüft");
    assert_eq!(cell(&fine, "Briefing").tone, ResultTone::Plain);
    // Die kleine Zeile nennt genau die Zeilen, die nicht in Ordnung sind.
    assert_eq!(
        count(&rows, Notice) + count(&rows, NotChecked),
        fine.step(PlanStep::Briefing).unwrap().open.len()
    );

    // Kraftstoff nicht ausreichend und keine Beladung: ein Problem und ein
    // offener Punkt im Schritt Flugzeug. Das Problem steht zuerst, obwohl
    // die Reihenfolge der Liste dieselbe ist.
    set_fuel(&mut core, Some(10.0));
    set_load(&mut core, 1, None);
    let page = self::page(&mut core);
    assert_eq!(state(&page, PlanStep::Aircraft), StepState::Problem);
    assert_eq!(
        levels(&page, PlanStep::Aircraft),
        [PointLevel::Problem, PointLevel::Open]
    );
    let points = open(&page, PlanStep::Aircraft);
    assert!(
        points[0].starts_with("Kraftstoff nicht ausreichend: "),
        "{points:?}"
    );
    assert!(
        points[1].starts_with("Masse und Schwerpunkt: "),
        "{points:?}"
    );
    let aircraft = page.step(PlanStep::Aircraft).unwrap();
    assert_eq!(aircraft.problems(), 1);
    assert_eq!(aircraft.summary(), "1 Problem, 1 Punkt offen");
    assert_eq!(
        aircraft.spoken(),
        "Schritt 2 von 4, Flugzeug, 1 Problem, 1 Punkt offen"
    );
    // Dasselbe Problem zählt im Schritt Briefing und in der kleinen Zeile
    // im Ergebnis, dort mit der Farbe des Problems.
    assert_eq!(state(&page, PlanStep::Briefing), StepState::Problem);
    let briefing_points = open(&page, PlanStep::Briefing);
    assert_eq!(briefing_points[0], "Kraftstoff: Problem");
    assert_eq!(
        levels(&page, PlanStep::Briefing)
            .iter()
            .filter(|level| **level == PointLevel::Problem)
            .count(),
        1
    );
    let note = &cell(&page, "Briefing").note;
    assert!(note.starts_with("1 Problem, "), "{note}");
    assert_eq!(cell(&page, "Briefing").tone, ResultTone::Problem);
    // Route und Navlog sind davon nicht berührt.
    assert_eq!(state(&page, PlanStep::Route), StepState::Complete);
    assert_eq!(state(&page, PlanStep::Navlog), StepState::Complete);

    // Eine Ankunft bei Nacht ist in der Liste ein Hinweis: Der Schritt
    // Navlog ist offen und zeigt kein Warnzeichen.
    set_fuel(&mut core, Some(60.0));
    set_load(&mut core, 1, Some(150.0));
    set_departure(&mut core, Some("2026-12-03T17:00:00Z"));
    let page = self::page(&mut core);
    assert_eq!(state(&page, PlanStep::Navlog), StepState::Open);
    assert_eq!(levels(&page, PlanStep::Navlog), [PointLevel::Open]);
}

/// UX-010: Seite oder Karte und der offene Schritt sind Zustand im Kern und
/// werden über Commands geändert. Ein Ort auf der Karte wechselt zur Karte
/// (PLN-009), „Plan“ führt in denselben Schritt zurück.
#[test]
fn ux_010_place_is_state_in_the_core() {
    let mut core = core();
    planned(&mut core);
    let place = |core: &Core| core.display(clock(1.0)).plan;
    let at = |view, step| PlanPlace { view, step };
    use PlanStep::{Aircraft, Briefing, Navlog, Route};
    use PlanView::{Map, Page};

    assert_eq!(Command::SetPlanView(Map).id(), "plan.view");
    assert_eq!(Command::SetPlanStep(Route).id(), "plan.step");

    // Die App öffnet mit der Karte (UX-044); „Plan“ führt auf die Seite,
    // in den Schritt Route.
    assert_eq!(place(&core), at(Map, Route));
    assert_eq!(
        core.execute(Command::SetPlanView(Page)).unwrap(),
        Outcome::Done
    );
    assert_eq!(place(&core), at(Page, Route));
    assert!(core.display(clock(1.0)).phase.content.plan_page);

    // „Weiter“ geht die Schritte durch; im letzten steht „Flug starten“.
    let mut seen = vec![page(&mut core).primary];
    while let PlanPrimary::Next(step) = *seen.last().unwrap() {
        assert_eq!(
            core.execute(Command::SetPlanStep(step)).unwrap(),
            Outcome::Done
        );
        assert_eq!(place(&core), at(Page, step));
        seen.push(page(&mut core).primary);
    }
    assert_eq!(
        seen,
        [
            PlanPrimary::Next(Aircraft),
            PlanPrimary::Next(Navlog),
            PlanPrimary::Next(Briefing),
            PlanPrimary::StartFlight
        ]
    );
    assert_eq!(page(&mut core).place, at(Page, Briefing));

    // „Karte“ zeigt die Karte, der Schritt bleibt; „Plan“ führt zurück.
    core.execute(Command::SetPlanStep(Navlog)).unwrap();
    core.execute(Command::SetPlanView(Map)).unwrap();
    assert_eq!(place(&core), at(Map, Navlog));
    core.execute(Command::SetPlanView(Page)).unwrap();
    assert_eq!(place(&core), at(Page, Navlog));

    // Ein Tipp auf eine Zeile mit Ort wechselt zur Karte.
    match core
        .execute(Command::FocusMap(FocusTarget::Waypoint(1)))
        .unwrap()
    {
        Outcome::Focus(focus) => assert!(focus.title.contains("EDDC"), "{}", focus.title),
        other => panic!("{other:?}"),
    }
    assert_eq!(place(&core), at(Map, Navlog));
    // Auf der Karte ist der Ort hervorgehoben, und „Karte“ und zurück
    // ändert daran nichts. Zurück auf der Seite ist die Hervorhebung
    // zurückgenommen: Sie gehört zur Karte.
    assert!(core.display(clock(1.0)).focus.is_some());
    core.execute(Command::SetPlanView(Map)).unwrap();
    assert!(core.display(clock(1.0)).focus.is_some());
    core.execute(Command::SetPlanView(Page)).unwrap();
    assert_eq!(place(&core), at(Page, Navlog));
    assert_eq!(core.display(clock(1.0)).focus, None);

    // Das Höhenprofil der Seite: Ohne Wahl richtet sich die Seite nach dem
    // Format. Die Wahl ist ein Command, bleibt über „Karte“, „Plan“, jeden
    // Schritt und einen anderen Flug hinweg, und übersteht mit den Ebenen
    // einen Neustart.
    let profile = |core: &Core| core.display(clock(1.0)).plan_profile_open;
    assert_eq!(Command::SetPlanProfile { open: true }.id(), "plan.profile");
    assert_eq!(profile(&core), None);
    assert!(!core.layers_snapshot().contains("plan_profile"));
    core.execute(Command::SetPlanProfile { open: false })
        .unwrap();
    assert_eq!(profile(&core), Some(false));
    core.execute(Command::SetPlanView(Map)).unwrap();
    core.execute(Command::SetPlanStep(Aircraft)).unwrap();
    assert_eq!(profile(&core), Some(false));
    let saved = core.layers_snapshot();
    let mut again = self::core();
    assert_eq!(profile(&again), None);
    again
        .execute(Command::RestoreLayers { snapshot: saved })
        .unwrap();
    assert_eq!(profile(&again), Some(false));
    again
        .execute(Command::SetPlanProfile { open: true })
        .unwrap();
    assert_eq!(profile(&again), Some(true));
    // Ein Stand aus der Zeit vor dieser Wahl lässt sie offen.
    again
        .execute(Command::RestoreLayers {
            snapshot: r#"{"format":1,"layers":[],"theme":"day"}"#.to_owned(),
        })
        .unwrap();
    assert_eq!(profile(&again), None);
    // Auch ein Schritt, von der Karte aus geöffnet, nimmt sie zurück.
    core.execute(Command::FocusMap(FocusTarget::Waypoint(0)))
        .unwrap();
    core.execute(Command::SetPlanStep(Navlog)).unwrap();
    assert_eq!(core.display(clock(1.0)).focus, None);
    // Einen Ort, den es nicht gibt, zeigt die Karte nicht: Die Seite
    // bleibt.
    assert!(
        core.execute(Command::FocusMap(FocusTarget::Waypoint(9)))
            .is_err()
    );
    assert_eq!(place(&core), at(Page, Navlog));

    // Ein Schritt, von der Karte aus geöffnet, zeigt die Seite.
    core.execute(Command::SetPlanView(Map)).unwrap();
    core.execute(Command::SetPlanStep(Aircraft)).unwrap();
    assert_eq!(place(&core), at(Page, Aircraft));

    // Im Flug ändert ein Ort auf der Karte nichts an der Planung, und wer
    // in die Planung zurückkommt, steht auf der Seite im Schritt von
    // zuletzt.
    core.execute(Command::SetPlanView(Map)).unwrap();
    let set_phase = |core: &mut Core, phase: Phase| {
        core.execute(Command::SetPhase {
            phase,
            confirmed: false,
            clock: clock(2.0),
        })
        .unwrap()
    };
    set_phase(&mut core, Phase::Fly);
    assert!(!core.display(clock(2.0)).phase.content.plan_page);
    core.execute(Command::SetPlanView(Page)).unwrap();
    core.execute(Command::FocusMap(FocusTarget::Waypoint(0)))
        .unwrap();
    assert_eq!(place(&core), at(Page, Aircraft));
    core.execute(Command::SetPlanView(Map)).unwrap();
    set_phase(&mut core, Phase::Plan);
    assert_eq!(place(&core), at(Page, Aircraft));

    // Ein anderer Flug beginnt auf der Seite im ersten Schritt.
    core.execute(Command::SetPlanStep(Briefing)).unwrap();
    core.execute(Command::SetPlanView(Map)).unwrap();
    route(&mut core, Command::NewFlight { clock: clock(3.0) });
    assert_eq!(place(&core), at(Page, Route));
    assert_eq!(page(&mut core).title, "Neuer Flug");
}
