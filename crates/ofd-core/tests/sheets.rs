//! Nachweise für den vierten Schritt des Umbaus der Bedienung nach
//! `docs/bedienung-c3.md`, soweit sie im Kern liegen: UX-030 (Blätter über
//! der Karte) und UX-031 (die Route im Flug ändern, mit „Rückgängig“).
//!
//! Lufträume und Flugplätze sind der echte Export von openAIP für DE vom
//! 28.11.2026 aus `fixtures/openaip/` (CC BY-NC 4.0). Flugzeug und
//! Checklisten sind erfunden. Kein Mensch hat die Daten gegen die
//! ICAO-Karte geprüft.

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
    AircraftId, ChecklistId, Clock, Command, Core, CoreError, DataStatus, InspectMap,
    MessageAction, MessageKind, Outcome, Page, PlanRoute, PlanView, PointKey, RouteEdit,
    RouteStatus, SettingsSection, Sheet, SheetFrame, SheetHeight, WaypointRef,
};
use ofd_flight::{
    AircraftKind, AircraftProfile, Checklist, ChecklistKind, FuelFlow, FuelVolume, PositionFix,
    SpeedUnit,
};
use ofd_geo::LatLon;
use ofd_navdata::{CalendarDate, NavData, NavStore, PackageSource, UtcTime, openaip};
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};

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

/// Lufträume und Flugplätze für DE.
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

/// Die Uhr am 2.12.2026 um 10:00 UTC, `seconds` Sekunden nach dem Start
/// der App.
fn clock(seconds: f64) -> Clock {
    let start = unix_seconds(UtcTime::parse("2026-12-02T10:00:00Z").unwrap());
    Clock::from_seconds(seconds, start + seconds).unwrap()
}

fn done(core: &mut Core, command: Command) {
    assert_eq!(core.execute(command), Ok(Outcome::Done));
}

fn route(core: &mut Core, command: Command) -> RouteStatus {
    match core.execute(command).unwrap() {
        Outcome::Route(status) => *status,
        other => panic!("{other:?}"),
    }
}

fn edit(core: &mut Core, step: RouteEdit) -> RouteStatus {
    route(core, Command::EditRoute(step))
}

fn status(core: &mut Core) -> RouteStatus {
    route(core, Command::DescribeRoute)
}

fn airport_ref(code: &str) -> WaypointRef {
    WaypointRef::Airport(code.to_owned())
}

fn append(core: &mut Core, code: &str) -> RouteStatus {
    edit(core, RouteEdit::Append(airport_ref(code)))
}

fn names(status: &RouteStatus) -> Vec<&str> {
    status
        .waypoints
        .iter()
        .map(|waypoint| waypoint.name.as_str())
        .collect()
}

fn airport(code: &str) -> LatLon {
    germany()
        .airports
        .iter()
        .find(|airport| airport.icao.as_deref() == Some(code))
        .unwrap()
        .position
}

/// Die Bezeichnung eines Flugplatzes in den Daten, wie die Suche sie
/// liefert.
fn key(core: &mut Core, code: &str) -> PointKey {
    let status = match core
        .execute(Command::PlanRoute(PlanRoute {
            waypoints: vec![airport_ref(code), airport_ref("EDDC")],
        }))
        .unwrap()
    {
        Outcome::RoutePlanned(plan) => plan,
        other => panic!("{other:?}"),
    };
    let key = status.waypoints[0].key.clone().unwrap();
    edit(core, RouteEdit::Clear);
    key
}

/// Ein erfundenes Flugzeug mit zwei Checklisten: 110 kt, 28 l/h, 150 l.
fn aircraft(core: &mut Core) -> (AircraftId, ChecklistId, ChecklistId) {
    let profile = AircraftProfile {
        name: "Reiseflugzeug".to_owned(),
        registration: Some("D-EABC".to_owned()),
        kind: Some(AircraftKind::Aeroplane),
        cruise_speed: Some(Speed::from_kt(110.0).unwrap()),
        fuel_flow: Some(FuelFlow::from_liters_per_hour(28.0).unwrap()),
        usable_fuel: Some(FuelVolume::from_liters(150.0).unwrap()),
        reserve: Duration::from_secs(45 * 60),
        speed_unit: SpeedUnit::Knots,
        ..AircraftProfile::named("")
    };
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
    let mut lists = Vec::new();
    for (name, text) in [
        ("Vor dem Start", "Bremsen: fest\nKlappen: Start"),
        ("Reiseflug", "Gemisch: arm"),
    ] {
        let hangar = match core
            .execute(Command::CreateChecklist {
                aircraft: id,
                checklist: Checklist::from_text(name, ChecklistKind::Normal, text).unwrap(),
                clock: clock(0.0),
            })
            .unwrap()
        {
            Outcome::Hangar(hangar) => hangar,
            other => panic!("{other:?}"),
        };
        lists.push(
            hangar
                .aircraft
                .iter()
                .find(|stored| stored.id == id)
                .unwrap()
                .checklists
                .iter()
                .find(|stored| stored.checklist.name == name)
                .unwrap()
                .id,
        );
    }
    route(
        core,
        Command::SetFlightAircraft {
            aircraft: Some(id),
            clock: clock(0.0),
        },
    );
    route(
        core,
        Command::SetPlannedAltitude(Some(AltitudeAmsl::from_ft(3500.0).unwrap())),
    );
    (id, lists[0], lists[1])
}

fn set_phase(core: &mut Core, phase: Phase, seconds: f64) {
    core.execute(Command::SetPhase {
        phase,
        confirmed: true,
        clock: clock(seconds),
    })
    .unwrap();
}

/// Meldet einen Fix: das Flugzeug an `position`, mit 100 kt nach Süden.
fn fix(core: &mut Core, position: LatLon, seconds: f64) {
    core.execute(Command::ReportPosition(PositionFix {
        position,
        gnss_altitude: None,
        track: Some(TrueCourse::from_degrees(170.0).unwrap()),
        ground_speed: Some(Speed::from_kt(100.0).unwrap()),
        horizontal_accuracy: Distance::from_m(5.0).unwrap(),
        time: Duration::from_secs_f64(seconds),
    }))
    .unwrap();
}

/// Der Flug EDAZ → EDAK → EDDC mit Flugzeug, im Bereich Flug, das Flugzeug
/// kurz hinter Schönhagen.
fn in_flight() -> (Core, ChecklistId, ChecklistId) {
    let mut core = core();
    let (_, first, second) = aircraft(&mut core);
    append(&mut core, "EDAZ");
    append(&mut core, "EDAK");
    append(&mut core, "EDDC");
    set_phase(&mut core, Phase::Fly, 10.0);
    let start = airport("EDAZ");
    let near = ofd_geo::direct(
        start,
        TrueCourse::from_degrees(170.0).unwrap(),
        Distance::from_m(3000.0).unwrap(),
    )
    .unwrap();
    fix(&mut core, near, 11.0);
    (core, first, second)
}

fn sheet(core: &mut Core, seconds: f64) -> Option<SheetFrame> {
    core.display(clock(seconds)).sheet
}

fn open(core: &mut Core, sheet: Sheet) {
    done(core, Command::OpenSheet(sheet));
}

fn checklist(id: ChecklistId) -> Sheet {
    Sheet::Checklist { checklist: id }
}

fn inspect(core: &mut Core, position: LatLon) {
    match core
        .execute(Command::InspectMap(InspectMap {
            position,
            radius: Distance::from_m(800.0).unwrap(),
            clock: clock(20.0),
        }))
        .unwrap()
    {
        Outcome::Inspected(_) => {}
        other => panic!("{other:?}"),
    }
}

// MARK: UX-030

/// UX-030: Welches Blatt offen ist, hält der Kern. Navlog, die nächsten
/// Flugplätze und die Checklisten ersetzen, was offen ist; eine Checkliste
/// legt sich darüber, und „Zurück“ führt zur Auswahl.
#[test]
fn ux_030_the_core_holds_which_sheet_is_open() {
    let (mut core, first, second) = in_flight();
    assert_eq!(sheet(&mut core, 12.0), None);

    open(&mut core, Sheet::Navlog);
    let frame = sheet(&mut core, 12.0).unwrap();
    assert_eq!(frame.sheet, Sheet::Navlog);
    assert_eq!(
        (frame.title.as_str(), frame.subtitle.as_str()),
        ("Navlog", "EDAZ → EDDC")
    );
    assert!(!frame.has_back);

    open(&mut core, Sheet::Nearest);
    let frame = sheet(&mut core, 12.0).unwrap();
    assert_eq!(frame.title, "Nächste Flugplätze");
    assert_eq!(core.sheets().sheets(), [&Sheet::Nearest]);

    open(&mut core, Sheet::Checklists);
    let frame = sheet(&mut core, 12.0).unwrap();
    assert_eq!(
        (frame.title.as_str(), frame.subtitle.as_str()),
        ("Checklisten", "Reiseflugzeug (D-EABC)")
    );
    open(&mut core, checklist(first));
    let frame = sheet(&mut core, 12.0).unwrap();
    assert_eq!(
        (frame.title.as_str(), frame.subtitle.as_str()),
        ("Vor dem Start", "2 Punkte")
    );
    assert!(frame.has_back);

    // „Weiter“ zur nächsten Checkliste: Sie tritt an die Stelle der
    // offenen, die Auswahl bleibt darunter.
    core.execute(Command::CheckNextItem {
        checklist: first,
        clock: clock(13.0),
    })
    .unwrap();
    assert_eq!(sheet(&mut core, 13.0).unwrap().subtitle, "1 von 2");
    open(&mut core, checklist(second));
    assert_eq!(
        core.sheets().sheets(),
        [&Sheet::Checklists, &checklist(second)]
    );
    assert_eq!(sheet(&mut core, 13.0).unwrap().subtitle, "1 Punkt");

    done(&mut core, Command::SheetBack);
    assert_eq!(sheet(&mut core, 13.0).unwrap().sheet, Sheet::Checklists);
    open(&mut core, checklist(second));
    done(&mut core, Command::CloseSheets);
    assert_eq!(sheet(&mut core, 13.0), None);
    // Ohne offenes Blatt ändert „Zurück“ nichts.
    done(&mut core, Command::SheetBack);
    assert_eq!(sheet(&mut core, 13.0), None);
}

/// UX-030: In welcher Höhe ein Blatt steht, hält der Kern. Keine Höhe
/// deckt die Karte ganz zu, und ein Blatt öffnet sich so hoch, wie der
/// Pilot es zuletzt gestellt hat.
#[test]
fn ux_030_the_core_holds_the_height_and_no_height_covers_the_map() {
    let (mut core, _, _) = in_flight();
    assert_eq!(
        core.execute(Command::SetSheetHeight(SheetHeight::High)),
        Err(CoreError::NoSheet)
    );
    open(&mut core, Sheet::Navlog);
    let frame = sheet(&mut core, 12.0).unwrap();
    assert_eq!(frame.height, SheetHeight::Half);
    assert!(frame.fraction < 0.5);

    done(&mut core, Command::SetSheetHeight(SheetHeight::High));
    let frame = sheet(&mut core, 12.0).unwrap();
    assert_eq!(frame.height, SheetHeight::High);
    // Mehr als die Hälfte des Bildschirms bleibt für Karte und Meldungen.
    assert!(frame.fraction <= SheetHeight::LIMIT && SheetHeight::LIMIT < 0.5);

    // Die Höhe gehört zur Art des Blatts und bleibt.
    open(&mut core, Sheet::Nearest);
    assert_eq!(sheet(&mut core, 12.0).unwrap().height, SheetHeight::Half);
    done(&mut core, Command::CloseSheets);
    open(&mut core, Sheet::Navlog);
    assert_eq!(sheet(&mut core, 12.0).unwrap().height, SheetHeight::High);
    done(&mut core, Command::SetSheetHeight(SheetHeight::Low));
    assert_eq!(sheet(&mut core, 12.0).unwrap().height, SheetHeight::Low);
}

/// UX-030: „Was ist hier“ ist ein Blatt. Es legt sich über das sichtbare;
/// geht es zu, verschwindet die Marke von der Karte.
#[test]
fn ux_030_what_is_here_is_a_sheet_and_takes_its_mark_along() {
    let (mut core, _, _) = in_flight();
    // Ohne angetippten Ort gibt es das Blatt nicht.
    assert_eq!(
        core.execute(Command::OpenSheet(Sheet::Inspection)),
        Err(CoreError::SheetUnavailable {
            title: "Was ist hier"
        })
    );
    open(&mut core, Sheet::Navlog);
    let place = LatLon::new(52.2034, 13.1564).unwrap();
    inspect(&mut core, place);
    let state = core.display(clock(21.0));
    let frame = state.sheet.unwrap();
    assert_eq!(frame.sheet, Sheet::Inspection);
    assert_eq!(
        (frame.title.as_str(), frame.subtitle.as_str()),
        ("Was ist hier", "52,2034° N  13,1564° O")
    );
    // Niedrig, damit der Ort darüber zu sehen ist; „Zurück“ führt zum
    // Navlog.
    assert_eq!(frame.height, SheetHeight::Low);
    assert!(frame.has_back);
    assert_eq!(state.inspected, Some(place));

    // Ein zweiter Tipp auf die Karte ersetzt den ersten.
    inspect(&mut core, LatLon::new(52.3, 13.3).unwrap());
    assert_eq!(core.sheets().sheets(), [&Sheet::Navlog, &Sheet::Inspection]);

    done(&mut core, Command::SheetBack);
    let state = core.display(clock(22.0));
    assert_eq!(state.sheet.unwrap().sheet, Sheet::Navlog);
    assert_eq!(state.inspected, None);

    // `map.clear-inspection` schließt das Blatt, und nur dieses.
    inspect(&mut core, place);
    done(&mut core, Command::ClearInspection);
    assert_eq!(core.sheets().sheets(), [&Sheet::Navlog]);

    // Ein Blatt aus dem Rahmen ersetzt auch „Was ist hier“.
    inspect(&mut core, place);
    open(&mut core, Sheet::Nearest);
    assert_eq!(core.display(clock(23.0)).inspected, None);
}

/// UX-030: Das Blatt zu einem Flugplatz steht mit Ortskennung und Namen
/// da und legt sich über die Liste, aus der es geöffnet wurde.
#[test]
fn ux_030_an_airport_sheet_is_named_from_the_data() {
    let mut core = core();
    let schoenhagen = key(&mut core, "EDAZ");
    set_phase(&mut core, Phase::Fly, 10.0);
    open(&mut core, Sheet::Nearest);
    open(
        &mut core,
        Sheet::Airport {
            key: schoenhagen.clone(),
        },
    );
    let frame = sheet(&mut core, 12.0).unwrap();
    assert!(frame.title.starts_with("EDAZ  "), "{}", frame.title);
    assert!(frame.has_back);
    done(&mut core, Command::SheetBack);
    assert_eq!(sheet(&mut core, 12.0).unwrap().sheet, Sheet::Nearest);

    // Was nicht in den Daten steht, öffnet kein Blatt.
    let unknown = PointKey {
        record_id: "gibt-es-nicht".to_owned(),
        ..schoenhagen
    };
    assert!(
        core.execute(Command::OpenSheet(Sheet::Airport { key: unknown }))
            .is_err()
    );
    assert_eq!(core.sheets().sheets(), [&Sheet::Nearest]);
}

/// UX-030: Das Navlog als Blatt und die nächsten Flugplätze gehören zum
/// Flug. Eine Checkliste bleibt beim Wechsel des Bereichs stehen.
#[test]
fn ux_030_sheets_follow_the_phase() {
    let mut core = core();
    let (_, first, _) = aircraft(&mut core);
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    // In der Planung steht das Navlog auf der Seite Planung.
    assert_eq!(
        core.execute(Command::OpenSheet(Sheet::Navlog)),
        Err(CoreError::SheetUnavailable { title: "Navlog" })
    );
    assert_eq!(
        core.execute(Command::OpenSheet(Sheet::Nearest)),
        Err(CoreError::SheetUnavailable {
            title: "Nächste Flugplätze"
        })
    );
    open(&mut core, Sheet::Checklists);
    open(&mut core, checklist(first));

    // Beim Losrollen steht die Checkliste weiter da.
    set_phase(&mut core, Phase::Fly, 10.0);
    assert_eq!(
        core.sheets().sheets(),
        [&Sheet::Checklists, &checklist(first)]
    );

    open(&mut core, Sheet::Navlog);
    set_phase(&mut core, Phase::Debrief, 20.0);
    assert_eq!(sheet(&mut core, 21.0), None);
    assert_eq!(
        core.execute(Command::OpenSheet(Sheet::Navlog)),
        Err(CoreError::SheetUnavailable { title: "Navlog" })
    );
}

/// UX-030: Über der Seite Planung gibt es keine Karte, die sichtbar bleiben
/// muss; dort ist ein Blatt höher. Über der Karte der Planung und im Flug
/// gilt die Grenze.
#[test]
fn ux_030_over_the_planning_page_a_sheet_is_higher() {
    let mut core = core();
    aircraft(&mut core);
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    // Die App öffnet mit der Karte (UX-044); hier geht es um die Seite.
    done(&mut core, Command::SetPlanView(PlanView::Page));
    open(&mut core, Sheet::Checklists);
    let frame = sheet(&mut core, 1.0).unwrap();
    assert_eq!(frame.height, SheetHeight::Half);
    assert!(frame.fraction > SheetHeight::LIMIT);
    assert!(frame.fraction <= SheetHeight::LIMIT_OVER_PAGE);

    done(&mut core, Command::SetPlanView(PlanView::Map));
    let frame = sheet(&mut core, 2.0).unwrap();
    assert_eq!(frame.height, SheetHeight::Half);
    assert!(frame.fraction <= SheetHeight::LIMIT);

    done(&mut core, Command::SetPlanView(PlanView::Page));
    assert!(sheet(&mut core, 3.0).unwrap().fraction > SheetHeight::LIMIT);
    set_phase(&mut core, Phase::Fly, 10.0);
    done(&mut core, Command::SetSheetHeight(SheetHeight::High));
    let frame = sheet(&mut core, 11.0).unwrap();
    assert!(frame.fraction <= SheetHeight::LIMIT && SheetHeight::LIMIT < 0.5);
}

/// UX-030: Eine Seite liegt über jedem Blatt. Eine Seite, die für sich
/// steht, lässt keines zurück; unter einer Unterseite bleibt es, und ein
/// neues Blatt schließt die Seiten.
#[test]
fn ux_030_a_page_lies_over_the_sheets() {
    let mut core = core();
    let (plane, first, _) = aircraft(&mut core);
    open(&mut core, Sheet::Checklists);

    // „Ändern“ führt zur Seite „Checkliste“ und zurück zu den Checklisten.
    done(
        &mut core,
        Command::OpenPage(Page::ChecklistEdit {
            aircraft: plane,
            checklist: Some(first),
        }),
    );
    assert_eq!(sheet(&mut core, 1.0), None);
    assert_eq!(core.sheets().sheets(), [&Sheet::Checklists]);
    done(&mut core, Command::PageBack);
    assert_eq!(sheet(&mut core, 1.0).unwrap().sheet, Sheet::Checklists);

    // Die Einstellungen stehen für sich: Danach ist kein Blatt mehr offen.
    done(
        &mut core,
        Command::OpenPage(Page::Settings {
            section: Some(SettingsSection::Sources),
        }),
    );
    done(&mut core, Command::PageBack);
    assert_eq!(sheet(&mut core, 1.0), None);

    // Ein Blatt liegt über dem Bereich: Die Seite davor geht zu.
    done(&mut core, Command::OpenPage(Page::Flights));
    open(&mut core, Sheet::Checklists);
    let state = core.display(clock(2.0));
    assert!(state.pages.is_empty());
    assert_eq!(state.sheet.unwrap().sheet, Sheet::Checklists);
}

/// UX-030: Eine gelöschte Checkliste nimmt ihr Blatt mit; die Auswahl
/// darunter bleibt.
#[test]
fn ux_030_a_deleted_checklist_closes_its_sheet() {
    let mut core = core();
    let (_, first, second) = aircraft(&mut core);
    assert_eq!(
        core.execute(Command::OpenSheet(checklist(ChecklistId(999)))),
        Err(CoreError::UnknownChecklist {
            id: ChecklistId(999)
        })
    );
    open(&mut core, Sheet::Checklists);
    open(&mut core, checklist(second));
    core.execute(Command::DeleteChecklist {
        id: second,
        clock: clock(1.0),
    })
    .unwrap();
    assert_eq!(core.sheets().sheets(), [&Sheet::Checklists]);
    open(&mut core, checklist(first));

    // Ein anderes Flugzeug hat andere Checklisten.
    route(
        &mut core,
        Command::SetFlightAircraft {
            aircraft: None,
            clock: clock(2.0),
        },
    );
    assert_eq!(core.sheets().sheets(), [&Sheet::Checklists]);
}

// MARK: UX-031

/// UX-031: Im Flug lässt sich ein Wegpunkt voraus entfernen. „Rückgängig“
/// stellt Route, nächsten Wegpunkt und Navlog genau wieder her.
#[test]
fn ux_031_removing_a_waypoint_in_flight_can_be_undone_exactly() {
    let (mut core, _, _) = in_flight();
    let before = status(&mut core);
    assert_eq!(names(&before), ["EDAZ", "EDAK", "EDDC"]);
    assert_eq!(before.target, Some(1));
    assert!(before.plan.as_ref().unwrap().navlog.computed().is_some());
    let changes = core.route_changes().unwrap();
    assert_eq!(changes.undo, None);
    assert!(changes.insert);
    // Der Start liegt hinter dem Flugzeug; alles voraus lässt sich
    // entfernen, und zu jedem Wegpunkt führt Direct-To.
    let offered: Vec<(bool, bool)> = changes
        .waypoints
        .iter()
        .map(|offer| (offer.direct, offer.remove))
        .collect();
    assert_eq!(offered, [(true, false), (true, true), (true, true)]);

    let after = edit(&mut core, RouteEdit::Remove { index: 1 });
    assert_eq!(names(&after), ["EDAZ", "EDDC"]);
    assert_eq!(after.target, Some(1));
    assert_ne!(after.plan, before.plan);
    let changes = core.route_changes().unwrap();
    assert_eq!(changes.undo.as_deref(), Some("EDAK entfernt"));
    // Mit zwei Wegpunkten bliebe kein Leg.
    assert!(changes.waypoints.iter().all(|offer| !offer.remove));

    let restored = route(&mut core, Command::UndoRouteChange);
    assert_eq!(restored, before);
    assert_eq!(core.route_changes().unwrap().undo, None);
    assert_eq!(
        core.execute(Command::UndoRouteChange),
        Err(CoreError::NothingToUndo)
    );
}

/// UX-031: „Rückgängig“ stellt auch den nächsten Wegpunkt und die geplante
/// Route hinter einem Direct-To wieder her, Schritt für Schritt.
#[test]
fn ux_031_undo_restores_the_active_leg_and_the_planned_route() {
    let (mut core, _, _) = in_flight();
    let planned = status(&mut core);

    // Der Pilot macht den letzten Wegpunkt zum nächsten.
    let skipped = edit(&mut core, RouteEdit::SetTarget { index: 2 });
    assert_eq!(skipped.target, Some(2));
    assert_eq!(
        core.route_changes().unwrap().undo.as_deref(),
        Some("Nächster Wegpunkt EDDC")
    );

    // Direct-To zu einem Platz abseits der Route: Die geplante Route
    // wartet dahinter.
    fix(&mut core, airport("EDAZ"), 29.0);
    let direct = edit(
        &mut core,
        RouteEdit::DirectTo {
            target: airport_ref("EDOJ"),
            clock: clock(30.0),
        },
    );
    assert!(direct.direct_to && direct.can_resume);
    assert_eq!(names(&direct), ["Position", "EDOJ"]);
    assert_eq!(
        core.route_changes().unwrap().undo.as_deref(),
        Some("Direct-To EDOJ")
    );
    // Der Ort, an dem das Direct-To begann, ist kein Ziel.
    assert!(!core.route_changes().unwrap().waypoints[0].direct);

    // Erster Tipp: zurück auf die geplante Route, der letzte Wegpunkt ist
    // wieder der nächste.
    let back = route(&mut core, Command::UndoRouteChange);
    assert_eq!(back, skipped);
    assert!(!back.direct_to && !back.can_resume);
    // Zweiter Tipp: der Stand vor dem ersten Schritt.
    let first = route(&mut core, Command::UndoRouteChange);
    assert_eq!(first, planned);
    assert_eq!(first.target, Some(1));
}

/// UX-031: Ein Wegpunkt wird voraus dort eingefügt, wo der Umweg am
/// kleinsten ist. Im Leg zum nächsten Wegpunkt ist er selbst der nächste.
#[test]
fn ux_031_a_waypoint_is_inserted_ahead_where_the_detour_is_smallest() {
    let (mut core, _, _) = in_flight();
    // Lüsse liegt südwestlich von Schönhagen, am Anfang der Route.
    let near_start = edit(
        &mut core,
        RouteEdit::InsertAhead {
            waypoint: airport_ref("EDOJ"),
            clock: clock(30.0),
        },
    );
    assert_eq!(names(&near_start), ["EDAZ", "EDOJ", "EDAK", "EDDC"]);
    assert_eq!(near_start.target, Some(1));
    assert_eq!(
        core.route_changes().unwrap().undo.as_deref(),
        Some("EDOJ eingefügt")
    );
    route(&mut core, Command::UndoRouteChange);

    // Riesa-Göhlis liegt kurz vor Großenhain: Der Umweg ist im ersten Leg
    // am kleinsten oder im zweiten, aber nie hinter dem Ziel.
    let late = edit(
        &mut core,
        RouteEdit::InsertAhead {
            waypoint: airport_ref("EDAU"),
            clock: clock(31.0),
        },
    );
    let place = names(&late)
        .iter()
        .position(|name| *name == "EDAU")
        .unwrap();
    assert!((1..=2).contains(&place), "{:?}", names(&late));
    assert_eq!(names(&late).last(), Some(&"EDDC"));
    route(&mut core, Command::UndoRouteChange);

    // Dresden-nah, hinter Großenhain: Der neue Wegpunkt gehört ins zweite
    // Leg, und der nächste Wegpunkt bleibt Großenhain.
    let second = edit(
        &mut core,
        RouteEdit::InsertAhead {
            waypoint: WaypointRef::Position(LatLon::new(51.2, 13.7).unwrap()),
            clock: clock(32.0),
        },
    );
    assert_eq!(second.waypoints.len(), 4);
    assert_eq!(second.waypoints[1].name, "EDAK");
    assert_eq!(second.waypoints[3].name, "EDDC");
    assert_eq!(second.target, Some(1));
}

/// UX-031: Ohne Route gibt es voraus nichts einzufügen; dorthin führt
/// Direct-To.
#[test]
fn ux_031_without_a_route_nothing_can_be_inserted_ahead() {
    let mut core = core();
    set_phase(&mut core, Phase::Fly, 10.0);
    fix(&mut core, airport("EDAZ"), 11.0);
    let changes = core.route_changes().unwrap();
    assert!(!changes.insert && changes.waypoints.is_empty());
    assert_eq!(
        core.execute(Command::EditRoute(RouteEdit::InsertAhead {
            waypoint: airport_ref("EDAK"),
            clock: clock(12.0),
        })),
        Err(CoreError::NoRouteAhead)
    );
}

/// UX-031: Was hinter dem Flugzeug liegt, bleibt im Flug stehen, und die
/// Route behält ein Leg. Ein abgelehnter Schritt ändert nichts und lässt
/// nichts zum Zurücknehmen zurück.
#[test]
fn ux_031_only_waypoints_ahead_can_be_removed() {
    let (mut core, _, _) = in_flight();
    edit(&mut core, RouteEdit::SetTarget { index: 2 });
    let before = status(&mut core);
    assert_eq!(
        core.execute(Command::EditRoute(RouteEdit::Remove { index: 1 })),
        Err(CoreError::WaypointFixedInFlight {
            name: "EDAK".to_owned()
        })
    );
    assert_eq!(
        core.execute(Command::EditRoute(RouteEdit::Remove { index: 0 })),
        Err(CoreError::WaypointFixedInFlight {
            name: "EDAZ".to_owned()
        })
    );
    assert_eq!(status(&mut core), before);
    assert_eq!(
        core.route_changes().unwrap().undo.as_deref(),
        Some("Nächster Wegpunkt EDDC")
    );

    // Das Ziel lässt sich entfernen, solange danach ein Leg bleibt.
    let shorter = edit(&mut core, RouteEdit::Remove { index: 2 });
    assert_eq!(names(&shorter), ["EDAZ", "EDAK"]);
    assert_eq!(
        core.execute(Command::EditRoute(RouteEdit::Remove { index: 1 })),
        Err(CoreError::WaypointFixedInFlight {
            name: "EDAK".to_owned()
        })
    );
}

/// UX-031: Eine Änderung im Flug ändert die Luftraumprüfung entlang der
/// Route sofort mit: Was der Schritt zurückgibt, nennt die Lufträume der
/// neuen Route, dieselben wie eine frische Planung derselben Wegpunkte.
#[test]
fn ux_031_a_change_in_flight_updates_the_airspaces_along_the_route() {
    let crossings = |status: &RouteStatus| -> Vec<String> {
        status
            .plan
            .as_ref()
            .unwrap()
            .airspaces
            .iter()
            .map(|crossing| crossing.airspace.origin.record_id.clone())
            .collect()
    };
    let fresh = |codes: &[&str]| -> Vec<String> {
        let mut core = core();
        match core
            .execute(Command::PlanRoute(PlanRoute {
                waypoints: codes.iter().map(|code| airport_ref(code)).collect(),
            }))
            .unwrap()
        {
            Outcome::RoutePlanned(plan) => plan
                .airspaces
                .iter()
                .map(|crossing| crossing.airspace.origin.record_id.clone())
                .collect(),
            other => panic!("{other:?}"),
        }
    };

    // Schönhagen → Strausberg geradewegs führt durch die Kontrollzone von
    // Berlin; über Eberswalde führt die Route außen herum.
    let mut core = core();
    aircraft(&mut core);
    append(&mut core, "EDAZ");
    append(&mut core, "EDAV");
    append(&mut core, "EDAY");
    set_phase(&mut core, Phase::Fly, 10.0);
    fix(&mut core, airport("EDAZ"), 11.0);
    let around = status(&mut core);
    assert_eq!(crossings(&around), fresh(&["EDAZ", "EDAV", "EDAY"]));

    let straight = edit(&mut core, RouteEdit::Remove { index: 1 });
    assert_eq!(crossings(&straight), fresh(&["EDAZ", "EDAY"]));
    assert_ne!(crossings(&straight), crossings(&around));
    // Auch das Bild der Karte zeigt sofort die neue Route.
    assert_eq!(core.display(clock(12.0)).route.unwrap().waypoints, 2);

    let restored = route(&mut core, Command::UndoRouteChange);
    assert_eq!(crossings(&restored), crossings(&around));

    let inserted = edit(
        &mut core,
        RouteEdit::InsertAhead {
            waypoint: airport_ref("EDOJ"),
            clock: clock(13.0),
        },
    );
    let with_detour: Vec<&str> = names(&inserted);
    assert_eq!(crossings(&inserted), fresh(&with_detour));
    assert_ne!(crossings(&inserted), crossings(&around));
}

/// UX-031: Nach einer Änderung steht „Rückgängig“ zwei Minuten bei den
/// Meldungen, solange das Navlog nicht offen ist. Im Navlog bleibt es bis
/// zur nächsten Änderung stehen.
#[test]
fn ux_031_undo_stands_with_the_messages_while_the_navlog_is_closed() {
    let (mut core, _, _) = in_flight();
    let change = |core: &mut Core, seconds: f64| {
        core.display(clock(seconds))
            .messages
            .into_iter()
            .find(|message| message.kind == MessageKind::RouteChange)
    };
    assert_eq!(change(&mut core, 12.0), None);

    // Die Uhr des Schritts ist die des letzten Bilds.
    let _ = core.display(clock(40.0));
    edit(&mut core, RouteEdit::Remove { index: 1 });
    let message = change(&mut core, 41.0).unwrap();
    assert_eq!(
        (message.title.as_str(), message.detail.as_deref()),
        ("Route geändert", Some("EDAK entfernt"))
    );
    assert_eq!(message.action, MessageAction::UndoRouteChange);
    assert_eq!(message.action_label, Some("Rückgängig"));

    // Im offenen Navlog steht „Rückgängig“ schon da.
    open(&mut core, Sheet::Navlog);
    assert_eq!(change(&mut core, 42.0), None);
    done(&mut core, Command::CloseSheets);
    assert!(change(&mut core, 43.0).is_some());

    // Nach zwei Minuten räumt die Meldung ihren Platz; zurücknehmen lässt
    // sich der Schritt im Navlog weiter.
    assert!(change(&mut core, 160.0).is_some());
    assert_eq!(change(&mut core, 161.0), None);
    assert_eq!(
        core.display(clock(161.0))
            .route_changes
            .unwrap()
            .undo
            .as_deref(),
        Some("EDAK entfernt")
    );
    assert_eq!(
        names(&route(&mut core, Command::UndoRouteChange)),
        ["EDAZ", "EDAK", "EDDC"]
    );
    assert_eq!(change(&mut core, 162.0), None);

    // Ein Direct-To aus der Route hat seine eigene Meldung mit dem Weg
    // zurück.
    fix(&mut core, airport("EDAZ"), 169.0);
    edit(
        &mut core,
        RouteEdit::DirectTo {
            target: airport_ref("EDOJ"),
            clock: clock(170.0),
        },
    );
    let messages = core.display(clock(171.0)).messages;
    assert!(
        messages
            .iter()
            .any(|message| message.kind == MessageKind::DirectTo)
    );
    assert!(
        messages
            .iter()
            .all(|message| message.kind != MessageKind::RouteChange)
    );
}

/// UX-031: Zurücknehmen lässt sich, was im Flug geändert wurde. Am Boden
/// wird geplant; ein Wechsel des Bereichs und ein anderer Flug lassen
/// nichts zum Zurücknehmen zurück.
#[test]
fn ux_031_undo_belongs_to_the_flight() {
    let mut core = core();
    aircraft(&mut core);
    append(&mut core, "EDAZ");
    append(&mut core, "EDAK");
    append(&mut core, "EDDC");
    // In der Planung gibt es das Angebot nicht.
    assert_eq!(core.route_changes(), None);
    assert_eq!(core.display(clock(1.0)).route_changes, None);
    edit(&mut core, RouteEdit::Remove { index: 1 });
    assert_eq!(
        core.execute(Command::UndoRouteChange),
        Err(CoreError::NothingToUndo)
    );
    // Beim Planen lässt sich auch der Start entfernen.
    append(&mut core, "EDAK");
    assert_eq!(
        names(&edit(&mut core, RouteEdit::Remove { index: 0 })),
        ["EDDC", "EDAK"]
    );

    set_phase(&mut core, Phase::Fly, 10.0);
    fix(&mut core, airport("EDDC"), 11.0);
    edit(
        &mut core,
        RouteEdit::DirectTo {
            target: airport_ref("EDAZ"),
            clock: clock(12.0),
        },
    );
    assert!(core.route_changes().unwrap().undo.is_some());
    set_phase(&mut core, Phase::Debrief, 20.0);
    assert_eq!(core.route_changes(), None);
    set_phase(&mut core, Phase::Fly, 30.0);
    assert_eq!(core.route_changes().unwrap().undo, None);
}
