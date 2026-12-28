//! Nachweise für den dritten Schritt des Umbaus der Bedienung nach
//! `docs/bedienung-c3.md`, soweit sie im Kern liegen: UX-020 (was eine Zeile
//! einer Liste anbietet) und UX-021 (Seiten im selben Aufbau, die Seite
//! Nachbereitung).
//!
//! Flugplätze sind der echte Export von openAIP für DE vom 28.11.2026 aus
//! `fixtures/openaip/` (CC BY-NC 4.0). Flugzeuge, Checklisten und Pilot sind
//! erfunden. Kein Mensch hat die Daten gegen die ICAO-Karte geprüft.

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
use ofd_core::pages::{aircraft_row, checklist_edit_row, checklist_run_row, flight_row, log_row};
use ofd_core::phase::Phase;
use ofd_core::time::unix_seconds;
use ofd_core::{
    AircraftId, BriefingState, ChecklistBoard, ChecklistId, Clock, Command, Core, CoreError,
    DataStatus, DebriefPage, DebriefTarget, FlightList, FocusTarget, Hangar, LogEdit, LogbookView,
    Outcome, Page, PageFrame, PlanPlace, PlanStep, PlanView, RouteEdit, RowAction, SettingsSection,
    WaypointRef,
};
use ofd_flight::{AircraftProfile, Checklist, ChecklistKind, PositionFix};
use ofd_geo::LatLon;
use ofd_navdata::{CalendarDate, NavData, NavStore, PackageSource, UtcTime, openaip};
use ofd_units::{Distance, Speed, TrueCourse};

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn as_of() -> CalendarDate {
    CalendarDate::new(2026, 11, 28).unwrap()
}

/// Die Flugplätze für DE.
fn germany() -> &'static NavData {
    static DATA: OnceLock<NavData> = OnceLock::new();
    DATA.get_or_init(|| {
        let path = fixtures().join("openaip/de-2026-11-28/de_apt.json.gz");
        let mut text = String::new();
        GzDecoder::new(std::fs::File::open(path).unwrap())
            .read_to_string(&mut text)
            .unwrap();
        NavData {
            airports: openaip::airports(&text, as_of()).unwrap().records,
            ..NavData::default()
        }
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

/// Die Uhr am 2.12.2026 um 13:40 UTC, `seconds` Sekunden nach dem Start
/// der App.
fn clock(seconds: f64) -> Clock {
    let start = unix_seconds(UtcTime::parse("2026-12-02T13:40:00Z").unwrap());
    Clock::from_seconds(seconds, start + seconds).unwrap()
}

fn done(core: &mut Core, command: Command) {
    assert_eq!(core.execute(command), Ok(Outcome::Done));
}

fn append(core: &mut Core, code: &str) {
    core.execute(Command::EditRoute(RouteEdit::Append(WaypointRef::Airport(
        code.to_owned(),
    ))))
    .unwrap();
}

fn flights(core: &mut Core) -> FlightList {
    match core.execute(Command::ListFlights).unwrap() {
        Outcome::Flights(list) => list,
        other => panic!("{other:?}"),
    }
}

fn hangar(core: &mut Core, command: Command) -> Hangar {
    match core.execute(command).unwrap() {
        Outcome::Hangar(hangar) => hangar,
        other => panic!("{other:?}"),
    }
}

fn logbook(core: &mut Core, command: Command) -> LogbookView {
    match core.execute(command).unwrap() {
        Outcome::Logbook(view) => view,
        other => panic!("{other:?}"),
    }
}

fn board(core: &mut Core) -> ChecklistBoard {
    match core.execute(Command::DescribeChecklists).unwrap() {
        Outcome::Checklists(board) => board,
        other => panic!("{other:?}"),
    }
}

fn create_aircraft(core: &mut Core, name: &str, registration: &str) -> AircraftId {
    let profile = AircraftProfile {
        registration: Some(registration.to_owned()),
        ..AircraftProfile::named(name)
    };
    hangar(
        core,
        Command::CreateAircraft {
            profile,
            clock: clock(0.0),
        },
    )
    .changed
    .unwrap()
}

fn choose(core: &mut Core, aircraft: Option<AircraftId>) {
    core.execute(Command::SetFlightAircraft {
        aircraft,
        clock: clock(0.0),
    })
    .unwrap();
}

fn create_checklist(core: &mut Core, aircraft: AircraftId, name: &str) -> ChecklistId {
    let hangar = hangar(
        core,
        Command::CreateChecklist {
            aircraft,
            checklist: Checklist::from_text(name, ChecklistKind::Normal, "Bremsen: fest").unwrap(),
            clock: clock(0.0),
        },
    );
    hangar
        .aircraft
        .iter()
        .find(|stored| stored.id == aircraft)
        .unwrap()
        .checklists
        .iter()
        .find(|stored| stored.checklist.name == name)
        .unwrap()
        .id
}

fn set_phase(core: &mut Core, phase: Phase, seconds: f64) {
    core.execute(Command::SetPhase {
        phase,
        confirmed: true,
        clock: clock(seconds),
    })
    .unwrap();
}

fn open(core: &mut Core, page: Page) {
    done(core, Command::OpenPage(page));
}

fn frames(core: &mut Core) -> Vec<PageFrame> {
    core.display(clock(0.0)).pages
}

fn pages(core: &mut Core) -> Vec<Page> {
    frames(core).iter().map(|frame| frame.page).collect()
}

fn debrief(core: &mut Core, local_offset_s: Option<i32>) -> DebriefPage {
    match core
        .execute(Command::DescribeDebrief { local_offset_s })
        .unwrap()
    {
        Outcome::DebriefPage(page) => *page,
        other => panic!("{other:?}"),
    }
}

fn labels(actions: &[RowAction]) -> Vec<&'static str> {
    actions.iter().map(|action| action.label()).collect()
}

fn airport(code: &str) -> LatLon {
    germany()
        .airports
        .iter()
        .find(|airport| airport.icao.as_deref() == Some(code))
        .unwrap()
        .position
}

/// Meldet `seconds` Fixe im Sekundentakt mit `speed_kt` in Richtung
/// `course` und liefert, wo und wann das Flugzeug danach ist.
fn step(
    core: &mut Core,
    position: &mut LatLon,
    time: &mut f64,
    course: TrueCourse,
    speed_kt: f64,
    seconds: u32,
) {
    let speed = Speed::from_kt(speed_kt).unwrap();
    for _ in 0..seconds {
        *time += 1.0;
        if speed_kt > 0.0 {
            *position =
                ofd_geo::direct(*position, course, Distance::from_m(speed.as_mps()).unwrap())
                    .unwrap();
        }
        let _ = core.display(clock(*time));
        core.execute(Command::ReportPosition(PositionFix {
            position: *position,
            gnss_altitude: None,
            track: Some(course),
            ground_speed: Some(speed),
            horizontal_accuracy: Distance::from_m(5.0).unwrap(),
            time: Duration::from_secs_f64(*time),
        }))
        .unwrap();
    }
}

/// Fliegt von Schönhagen nach Lüsse: rollen, mit 100 kt hinüber, rollen,
/// stehen. Ohne Geländepaket entscheidet die Geschwindigkeit über Abheben
/// und Aufsetzen. Liefert die Sekunden bis zum Ende.
fn hop(core: &mut Core) -> f64 {
    let from = airport("EDAZ");
    let line = ofd_geo::inverse(from, airport("EDOJ")).unwrap();
    let course = line.initial_course;
    let airborne = (line.distance.as_m() / Speed::from_kt(100.0).unwrap().as_mps()).round() as u32;
    let mut position = from;
    let mut time = 0.0;
    let _ = core.display(clock(0.0));
    step(core, &mut position, &mut time, course, 0.0, 5);
    step(core, &mut position, &mut time, course, 15.0, 20);
    step(core, &mut position, &mut time, course, 100.0, airborne - 20);
    step(core, &mut position, &mut time, course, 15.0, 20);
    step(core, &mut position, &mut time, course, 0.0, 150);
    time
}

/// UX-020: Die Zeile eines Flugs bietet „Öffnen“ an, dahinter Duplizieren,
/// Rückflug und Löschen. Einen Rückflug gibt es erst mit einer Route; der
/// offene Flug ist markiert; Löschen nennt, was verloren geht.
#[test]
fn ux_020_flight_rows() {
    let mut core = core();
    let _ = core.display(clock(0.0));
    // Der erste, leere Flug.
    let list = flights(&mut core);
    assert_eq!(list.flights.len(), 1);
    let empty = flight_row(&list.flights[0]);
    assert_eq!(empty.main, RowAction::Open);
    assert_eq!(empty.also, None);
    assert_eq!(labels(&empty.more), ["Duplizieren", "Löschen"]);
    assert_eq!(empty.mark, Some("geöffnet"));

    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    core.execute(Command::NewFlight { clock: clock(60.0) })
        .unwrap();
    let list = flights(&mut core);
    assert_eq!(list.flights.len(), 2);
    let planned = list.flights.iter().find(|flight| !flight.current).unwrap();
    assert_eq!(planned.title, "EDAZ → EDDC");
    let offer = flight_row(planned);
    assert_eq!(offer.main.label(), "Öffnen");
    assert_eq!(labels(&offer.more), ["Duplizieren", "Rückflug", "Löschen"]);
    // Nur der offene Flug ist markiert.
    assert_eq!(offer.mark, None);
    let delete = offer.delete.unwrap();
    assert_eq!(delete.question, "Flug EDAZ → EDDC löschen?");
    assert_eq!(
        delete.consequence,
        "Route und Eingaben des Flugs gehen verloren. Das lässt sich nicht zurücknehmen."
    );
    assert!(offer.more.iter().any(|action| action.destructive()));
    // Was die Zeile anbietet, führt der Kern aus: Der Rückflug ist ein
    // neuer, offener Flug in Gegenrichtung.
    core.execute(Command::ReturnFlight {
        id: planned.id,
        clock: clock(120.0),
    })
    .unwrap();
    let list = flights(&mut core);
    let current = list.flights.iter().find(|flight| flight.current).unwrap();
    assert_eq!(current.title, "EDDC → EDAZ");
    assert_eq!(flight_row(current).mark, Some("geöffnet"));
}

/// UX-020: Die Zeile eines Flugzeugs bietet „Ändern“ an und „Wählen“,
/// solange der offene Flug es nicht hat; das gewählte ist markiert.
#[test]
fn ux_020_aircraft_rows() {
    let mut core = core();
    let first = create_aircraft(&mut core, "Zweisitzer", "D-ETWO");
    let second = create_aircraft(&mut core, "Reiseflugzeug", "D-EABC");
    choose(&mut core, Some(second));
    let hangar = hangar(&mut core, Command::ListAircraft);
    assert_eq!(hangar.selected, Some(second));
    let offers: Vec<_> = hangar
        .aircraft
        .iter()
        .map(|aircraft| aircraft_row(aircraft, hangar.selected == Some(aircraft.id)))
        .collect();

    let other = &offers[0];
    assert_eq!(hangar.aircraft[0].id, first);
    assert_eq!(other.main.label(), "Ändern");
    assert_eq!(other.also.map(RowAction::label), Some("Wählen"));
    assert_eq!(labels(&other.more), ["Duplizieren", "Löschen"]);
    assert_eq!(other.mark, None);
    let delete = other.delete.clone().unwrap();
    assert_eq!(delete.question, "Flugzeug Zweisitzer (D-ETWO) löschen?");
    assert!(
        delete
            .consequence
            .contains("Flüge mit diesem Flugzeug bleiben")
    );

    let chosen = &offers[1];
    assert_eq!(chosen.main, RowAction::Edit);
    // Das gewählte Flugzeug lässt sich nicht noch einmal wählen.
    assert_eq!(chosen.also, None);
    assert_eq!(chosen.mark, Some("gewählt"));
    assert!(!chosen.offers(RowAction::Choose));
    assert!(chosen.offers(RowAction::Delete));
}

/// UX-020: Die Zeile einer Checkliste bietet „Öffnen“ an. In der Planung
/// stehen dahinter Ändern, Nach oben, Nach unten und Löschen; im Flug nur
/// das Öffnen. In den Angaben des Flugzeugs heißt die Hauptaktion
/// „Ändern“.
#[test]
fn ux_020_checklist_rows() {
    let mut core = core();
    let aircraft = create_aircraft(&mut core, "Zweisitzer", "D-ETWO");
    choose(&mut core, Some(aircraft));
    for name in ["Vor dem Anlassen", "Vor dem Start", "Nach der Landung"] {
        create_checklist(&mut core, aircraft, name);
    }
    let planning = board(&mut core);
    assert!(planning.editable);
    let count = planning.lists.len();
    let offers: Vec<_> = planning
        .lists
        .iter()
        .map(|list| checklist_run_row(&list.checklist.name, planning.editable))
        .collect();
    assert!(offers.iter().all(|offer| offer.main == RowAction::Open));
    // Unter „Checklisten“ stehen Notfall und Normal getrennt: Geordnet
    // wird dort nicht.
    for offer in &offers {
        assert_eq!(labels(&offer.more), ["Ändern", "Löschen"]);
    }
    assert_eq!(
        offers[1].delete.clone().unwrap().question,
        "Checkliste „Vor dem Start“ löschen?"
    );

    // In den Angaben des Flugzeugs stehen alle in einer Reihe: Dort lässt
    // sich die Reihenfolge ändern, außer über die Enden hinaus.
    let moves = |position| labels(&checklist_edit_row("Vor dem Start", position, count).more);
    assert_eq!(moves(0), ["Nach unten", "Löschen"]);
    assert_eq!(moves(1), ["Nach oben", "Nach unten", "Löschen"]);
    assert_eq!(moves(2), ["Nach oben", "Löschen"]);
    let edit = checklist_edit_row("Vor dem Start", 1, count);
    assert_eq!(edit.main.label(), "Ändern");
    assert_eq!(
        labels(&checklist_edit_row("Allein", 0, 1).more),
        ["Löschen"]
    );

    // Im Flug bietet die Zeile nur das Öffnen an.
    set_phase(&mut core, Phase::Fly, 10.0);
    let flying = board(&mut core);
    assert!(!flying.editable);
    let offer = checklist_run_row("Vor dem Start", flying.editable);
    assert_eq!(offer.actions(), [RowAction::Open]);
    assert_eq!(offer.delete, None);
}

/// UX-021: Welche Seite offen ist, ist Zustand im Kern und ändert sich nur
/// über Commands. Jede Seite nennt Überschrift, was klein darunter steht,
/// und ihre Hauptaktion.
#[test]
fn ux_021_pages_are_state_in_the_core() {
    let mut core = core();
    let _ = core.display(clock(0.0));
    assert!(frames(&mut core).is_empty());

    open(&mut core, Page::Flights);
    let shown = frames(&mut core);
    assert_eq!(shown.len(), 1);
    assert_eq!(
        (shown[0].title, shown[0].subtitle.as_str(), shown[0].primary),
        ("Flüge", "1 Flug", Some("Neuer Flug"))
    );

    // Flugzeuge: Die Seite steht für sich und ersetzt die Flüge.
    open(&mut core, Page::Aircraft);
    let shown = frames(&mut core);
    assert_eq!(shown.len(), 1);
    assert_eq!(
        (shown[0].title, shown[0].subtitle.as_str(), shown[0].primary),
        ("Flugzeuge", "Noch keines angelegt", Some("Neues Flugzeug"))
    );

    // Ein neues Flugzeug und sein Beladeblatt liegen darüber.
    open(&mut core, Page::AircraftEdit { aircraft: None });
    open(&mut core, Page::LoadSheet);
    let shown = frames(&mut core);
    assert_eq!(
        shown
            .iter()
            .map(|frame| (frame.title, frame.subtitle.as_str(), frame.primary))
            .collect::<Vec<_>>(),
        [
            ("Flugzeuge", "Noch keines angelegt", Some("Neues Flugzeug")),
            ("Flugzeug", "Neues Flugzeug", Some("Sichern")),
            ("Beladeblatt", "Neues Flugzeug", Some("Übernehmen")),
        ]
    );
    done(&mut core, Command::PageBack);
    done(&mut core, Command::PageBack);
    assert_eq!(pages(&mut core), [Page::Aircraft]);

    // Ein angelegtes Flugzeug und seine Checkliste.
    let aircraft = create_aircraft(&mut core, "Zweisitzer", "D-ETWO");
    let checklist = create_checklist(&mut core, aircraft, "Vor dem Start");
    let edit = Page::AircraftEdit {
        aircraft: Some(aircraft),
    };
    let list = Page::ChecklistEdit {
        aircraft,
        checklist: Some(checklist),
    };
    open(&mut core, edit);
    open(&mut core, list);
    let shown = frames(&mut core);
    assert_eq!(shown[0].subtitle, "1 Flugzeug");
    assert_eq!(shown[1].subtitle, "Zweisitzer (D-ETWO)");
    assert_eq!(
        (shown[2].title, shown[2].subtitle.as_str(), shown[2].primary),
        (
            "Checkliste",
            "Vor dem Start · Zweisitzer (D-ETWO)",
            Some("Sichern")
        )
    );
    // Eine neue Checkliste tritt an die Stelle der offenen.
    open(
        &mut core,
        Page::ChecklistEdit {
            aircraft,
            checklist: None,
        },
    );
    let shown = frames(&mut core);
    assert_eq!(shown.len(), 3);
    assert_eq!(shown[2].subtitle, "Neue Checkliste · Zweisitzer (D-ETWO)");

    // Was es nicht gibt, hat keine Seite; der Stapel bleibt, wie er ist.
    let before = pages(&mut core);
    assert_eq!(
        core.execute(Command::OpenPage(Page::AircraftEdit {
            aircraft: Some(AircraftId(99)),
        })),
        Err(CoreError::UnknownAircraft { id: AircraftId(99) })
    );
    assert_eq!(
        core.execute(Command::OpenPage(Page::ChecklistEdit {
            aircraft,
            checklist: Some(ChecklistId(99)),
        })),
        Err(CoreError::UnknownChecklist {
            id: ChecklistId(99)
        })
    );
    assert!(
        core.execute(Command::OpenPage(Page::LogEntry {
            entry: ofd_core::LogEntryId(1),
        }))
        .is_err()
    );
    assert_eq!(pages(&mut core), before);

    // Die Checkliste wird gelöscht: Ihre Seite geht zu.
    open(&mut core, list);
    core.execute(Command::DeleteChecklist {
        id: checklist,
        clock: clock(5.0),
    })
    .unwrap();
    assert_eq!(pages(&mut core), [Page::Aircraft, edit]);
    // Das Flugzeug wird gelöscht: Seine Seite geht zu, die Liste bleibt.
    core.execute(Command::DeleteAircraft { id: aircraft })
        .unwrap();
    assert_eq!(pages(&mut core), [Page::Aircraft]);

    // Einstellungen bei einem Abschnitt, NOTAM und Flugplan zum Flug.
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    open(
        &mut core,
        Page::Settings {
            section: Some(SettingsSection::Sources),
        },
    );
    let shown = frames(&mut core);
    assert_eq!(
        (shown[0].title, shown[0].subtitle.as_str(), shown[0].primary),
        ("Einstellungen", "", None)
    );
    open(&mut core, Page::Notams);
    let shown = frames(&mut core);
    assert_eq!(
        (shown[0].title, shown[0].subtitle.as_str(), shown[0].primary),
        ("NOTAM", "EDAZ → EDDC", Some("Neu einlesen"))
    );
    open(&mut core, Page::FlightPlan);
    let shown = frames(&mut core);
    assert_eq!(
        (shown[0].title, shown[0].subtitle.as_str(), shown[0].primary),
        ("Flugplan", "EDAZ → EDDC", Some("Meldung kopieren"))
    );
    done(&mut core, Command::ClosePages);
    assert!(pages(&mut core).is_empty());
    // „Zurück“ ohne offene Seite ändert nichts.
    done(&mut core, Command::PageBack);
    assert!(pages(&mut core).is_empty());
}

/// UX-021: Über der Karte im Flug liegt keine Seite, die niemand geöffnet
/// hat. Wechselt der Bereich, auf einen Tipp oder von selbst beim
/// Losrollen, gehen die Seiten zu; ebenso, wenn ein Flug geöffnet wird
/// oder eine Zeile ihren Ort auf der Karte zeigt.
#[test]
fn ux_021_pages_close_when_the_area_changes() {
    let mut core = core();
    let _ = core.display(clock(0.0));

    // Auf einen Tipp.
    open(&mut core, Page::Settings { section: None });
    set_phase(&mut core, Phase::Fly, 1.0);
    assert!(pages(&mut core).is_empty());
    // Im Flug lässt sich eine Seite öffnen und mit „Zurück“ schließen.
    open(&mut core, Page::Settings { section: None });
    assert_eq!(pages(&mut core).len(), 1);
    set_phase(&mut core, Phase::Plan, 2.0);
    assert!(pages(&mut core).is_empty());

    // Von selbst: Das Flugzeug rollt los, während die Flüge offen sind.
    open(&mut core, Page::Flights);
    let east = TrueCourse::from_degrees(90.0).unwrap();
    let mut position = airport("EDAZ");
    let mut time = 10.0;
    step(&mut core, &mut position, &mut time, east, 15.0, 30);
    let state = core.display(clock(time));
    assert_eq!(state.phase.phase, Phase::Fly);
    assert!(state.pages.is_empty());
    step(&mut core, &mut position, &mut time, east, 0.0, 5);
    set_phase(&mut core, Phase::Plan, time);

    // Ein Flug wird geöffnet: Die Planung zeigt ihn.
    append(&mut core, "EDAZ");
    append(&mut core, "EDDC");
    let first = flights(&mut core).current;
    open(&mut core, Page::Flights);
    core.execute(Command::NewFlight {
        clock: clock(time + 1.0),
    })
    .unwrap();
    assert!(pages(&mut core).is_empty());
    open(&mut core, Page::Flights);
    core.execute(Command::OpenFlight {
        id: first,
        clock: clock(time + 2.0),
    })
    .unwrap();
    assert!(pages(&mut core).is_empty());
    // Löschen lässt die Liste offen.
    open(&mut core, Page::Flights);
    let other = flights(&mut core)
        .flights
        .iter()
        .find(|flight| !flight.current)
        .unwrap()
        .id;
    core.execute(Command::DeleteFlight {
        id: other,
        clock: clock(time + 3.0),
    })
    .unwrap();
    assert_eq!(pages(&mut core), [Page::Flights]);

    // Eine Zeile zeigt ihren Ort: Die Karte kommt hervor.
    core.execute(Command::FocusMap(FocusTarget::Waypoint(0)))
        .unwrap();
    let state = core.display(clock(time + 4.0));
    assert!(state.pages.is_empty());
    assert_eq!(state.plan.view, PlanView::Map);
}

/// UX-021: Die Seite Nachbereitung nennt die Zahlen des letzten Flugs in
/// einem Feld wie das Ergebnis der Planung, die Uhrzeiten, den Eintrag im
/// Logbuch und was daran offen ist. Unten rechts steht „Ins Logbuch“, wenn
/// der Flug dort steht, sonst „Logbuch“.
#[test]
fn ux_021_debrief_page_after_a_flight() {
    let mut core = core();
    let _ = core.display(clock(0.0));

    // Ohne Flug.
    set_phase(&mut core, Phase::Debrief, 0.0);
    let page = debrief(&mut core, None);
    assert_eq!(page.title, "Nachbereitung");
    assert_eq!(page.subtitle, "Noch kein Flug beendet");
    assert_eq!(
        page.result
            .iter()
            .map(|cell| (cell.label, cell.value.as_str(), cell.note.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Flugzeit", "–", "kein Flug"),
            ("Strecke", "–", "kein Flug"),
            ("Blockzeit", "–", "kein Flug"),
            ("Landungen", "–", "kein Flug"),
        ]
    );
    assert!(page.times.is_empty() && page.entry.is_empty() && page.open.is_empty());
    assert_eq!(page.notes.len(), 1);
    assert_eq!(
        (page.primary.label, page.primary.target),
        ("Logbuch", DebriefTarget::Logbook)
    );
    set_phase(&mut core, Phase::Plan, 0.0);

    // Ein Flug von Schönhagen nach Lüsse, ohne Namen des Piloten.
    let aircraft = create_aircraft(&mut core, "Zweisitzer", "D-ETWO");
    choose(&mut core, Some(aircraft));
    let end = hop(&mut core);
    set_phase(&mut core, Phase::Debrief, end);
    let state = core.display(clock(end));
    assert_eq!(state.debrief_view, PlanView::Page);
    let entry = logbook(&mut core, Command::ListLogbook).entries[0].clone();

    let page = debrief(&mut core, Some(3600));
    assert_eq!(page.view, PlanView::Page);
    assert!(
        page.subtitle
            .starts_with("EDAZ → EDOJ · Zweisitzer (D-ETWO) · beendet 02.12.2026, "),
        "{}",
        page.subtitle
    );
    let cells: Vec<_> = page
        .result
        .iter()
        .map(|cell| {
            (
                cell.label,
                cell.value.clone(),
                cell.unit,
                cell.note.as_str(),
            )
        })
        .collect();
    let minutes = |time: Duration| {
        let minutes = (time.as_secs_f64() / 60.0).round() as u64;
        format!("{}:{:02}", minutes / 60, minutes % 60)
    };
    assert_eq!(
        cells,
        [
            ("Flugzeit", minutes(entry.flight_time), "h", ""),
            (
                "Strecke",
                format!("{:.1}", entry.distance.as_nm()).replace('.', ","),
                "NM",
                "in der Luft"
            ),
            ("Blockzeit", minutes(entry.block_time), "h", ""),
            ("Landungen", "1".to_owned(), "", ""),
        ]
    );
    assert_eq!(page.result[3].spoken(), "Landungen 1");
    // Die Uhrzeiten stehen als Ortszeit mit der Weltzeit dahinter.
    assert_eq!(
        page.times.iter().map(|line| line.label).collect::<Vec<_>>(),
        [
            "Losrollen",
            "Abheben",
            "Aufsetzen",
            "Stillstand",
            "Beendet",
            "Strecke mit Rollen"
        ]
    );
    assert_eq!(page.times[0].value, "14:40 (13:40 UTC)");
    assert!(page.times[4].value.starts_with("02.12.2026, 14:"));
    assert!(page.times[5].value.ends_with(" NM"));
    // Der Eintrag im Logbuch und was daran offen ist.
    assert_eq!(
        page.entry
            .iter()
            .map(|line| (line.label, line.value.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Von", "EDAZ"),
            ("Nach", "EDOJ"),
            ("Flugzeug", "Zweisitzer (D-ETWO)"),
            ("Pilot", "–"),
        ]
    );
    assert_eq!(
        page.open
            .iter()
            .map(|point| (point.text.as_str(), point.state))
            .collect::<Vec<_>>(),
        [("Der Pilot fehlt im Eintrag", BriefingState::Notice)]
    );
    assert_eq!(
        page.notes,
        [
            "Gerechnet aus den Positionen des Empfängers, nicht gemessen. Für das Bordbuch zählt \
          die Uhr im Cockpit."
        ]
    );
    assert_eq!(
        (page.primary.label, page.primary.target),
        ("Ins Logbuch", DebriefTarget::Entry(entry.id))
    );

    // „Ins Logbuch“ öffnet den Eintrag; die Zeile im Logbuch bietet
    // „Ändern“ und dahinter „Löschen“ an (UX-020).
    open(&mut core, Page::LogEntry { entry: entry.id });
    let shown = frames(&mut core);
    assert_eq!(
        (shown[0].title, shown[0].subtitle.as_str(), shown[0].primary),
        ("Eintrag", "02.12.2026 · EDAZ → EDOJ", Some("Sichern"))
    );
    let offer = log_row(&entry);
    assert_eq!(offer.main.label(), "Ändern");
    assert_eq!(labels(&offer.more), ["Löschen"]);
    assert_eq!(
        offer.delete.unwrap().question,
        "Eintrag vom 02.12.2026 löschen?"
    );
    // Der Pilot ergänzt seinen Namen: Nichts ist mehr offen.
    logbook(
        &mut core,
        Command::UpdateLogEntry {
            id: entry.id,
            edit: LogEdit {
                from: "EDAZ".to_owned(),
                to: "EDOJ".to_owned(),
                landings: 1,
                pilot: "Erika Muster".to_owned(),
                remarks: "Überführung".to_owned(),
            },
        },
    );
    done(&mut core, Command::PageBack);
    let page = debrief(&mut core, None);
    assert!(page.open.is_empty());
    assert_eq!(page.times[0].value, "13:40 UTC");
    assert_eq!(
        page.entry
            .last()
            .map(|line| (line.label, line.value.as_str())),
        Some(("Bemerkungen", "Überführung"))
    );
    open(&mut core, Page::Logbook);
    assert!(
        frames(&mut core)[0].subtitle.starts_with("1 Flug · 0:"),
        "{:?}",
        frames(&mut core)
    );

    // Die Karte bleibt erreichbar; „Übersicht“ führt zurück.
    done(&mut core, Command::ClosePages);
    done(&mut core, Command::SetDebriefView(PlanView::Map));
    assert_eq!(core.display(clock(end)).debrief_view, PlanView::Map);
    assert_eq!(debrief(&mut core, None).view, PlanView::Map);
    done(&mut core, Command::SetDebriefView(PlanView::Page));

    // Der Eintrag wird gelöscht: Seine Seite geht zu, und die
    // Nachbereitung sagt, dass keiner da ist.
    open(&mut core, Page::Logbook);
    open(&mut core, Page::LogEntry { entry: entry.id });
    logbook(&mut core, Command::DeleteLogEntry { id: entry.id });
    assert_eq!(pages(&mut core), [Page::Logbook]);
    let page = debrief(&mut core, None);
    assert!(page.entry.is_empty());
    assert_eq!(
        page.notes[0],
        "Zu diesem Flug steht kein Eintrag im Logbuch."
    );
    assert_eq!(page.primary.target, DebriefTarget::Logbook);

    // Wer aus der Nachbereitung einen Flug öffnet, plant ihn.
    let flight = flights(&mut core).current;
    core.execute(Command::OpenFlight {
        id: flight,
        clock: clock(end + 10.0),
    })
    .unwrap();
    let state = core.display(clock(end + 10.0));
    assert_eq!(state.phase.phase, Phase::Plan);
    assert!(state.pages.is_empty());
    assert_eq!(state.plan.view, PlanView::Page);
}

/// UX-021: Wer nur gerollt ist, hat keinen Eintrag im Logbuch; die
/// Nachbereitung sagt das und führt zum Logbuch.
#[test]
fn ux_021_debrief_page_after_taxiing() {
    let mut core = core();
    let _ = core.display(clock(0.0));
    let east = TrueCourse::from_degrees(90.0).unwrap();
    let mut position = airport("EDAZ");
    let mut time = 0.0;
    step(&mut core, &mut position, &mut time, east, 14.0, 60);
    step(&mut core, &mut position, &mut time, east, 0.0, 5);
    set_phase(&mut core, Phase::Debrief, time);
    let page = debrief(&mut core, None);
    assert_eq!(page.result[0].value, "0:00");
    assert_eq!(page.result[3].value, "0");
    assert!(page.entry.is_empty() && page.open.is_empty());
    assert_eq!(
        page.notes[0],
        "Das Flugzeug hat nicht abgehoben. Ins Logbuch kommt nur, was geflogen ist."
    );
    assert_eq!(
        (page.primary.label, page.primary.target),
        ("Logbuch", DebriefTarget::Logbook)
    );
}

/// UX-044: Die App öffnet mit der Karte, in jedem Bereich. Was sie beim
/// Start wiederherstellt, ändert daran nichts. Wer danach in die Planung
/// wechselt oder einen Flug anlegt, steht wie bisher auf der Seite.
#[test]
fn ux_044_the_app_opens_with_the_map() {
    let on_map = PlanPlace {
        view: PlanView::Map,
        step: PlanStep::Route,
    };
    let on_page = PlanPlace {
        view: PlanView::Page,
        step: PlanStep::Route,
    };
    let place = |core: &Core| core.display(clock(0.0)).plan;

    // Der Stand einer früheren Sitzung: ein Flug mit Route, beendet in der
    // Nachbereitung.
    let mut earlier = core();
    append(&mut earlier, "EDAZ");
    append(&mut earlier, "EDDC");
    let saved_flights = earlier.flights_snapshot().unwrap();
    set_phase(&mut earlier, Phase::Debrief, 1.0);
    let saved_debrief = earlier.session_snapshot(clock(2.0)).unwrap();

    // Start der App: die Karte, keine Seite darüber.
    let mut core = self::core();
    let state = core.display(clock(0.0));
    assert_eq!(state.phase.phase, Phase::Plan);
    assert_eq!(state.plan, on_map);
    assert_eq!(state.debrief_view, PlanView::Map);
    assert!(state.pages.is_empty());

    // Die gesicherten Flüge kommen zurück; die Karte bleibt stehen.
    core.execute(Command::RestoreFlights {
        snapshot: saved_flights.clone(),
        clock: clock(0.0),
    })
    .unwrap();
    assert_eq!(place(&core), on_map);

    // „Plan“ führt auf die Seite, „Karte“ zurück.
    done(&mut core, Command::SetPlanView(PlanView::Page));
    assert_eq!(place(&core), on_page);
    done(&mut core, Command::SetPlanView(PlanView::Map));
    assert_eq!(place(&core), on_map);

    // Ein neuer Flug steht auf der Seite, wie bisher.
    core.execute(Command::NewFlight { clock: clock(3.0) })
        .unwrap();
    assert_eq!(place(&core), on_page);

    // Wer aus dem Flug in die Planung wechselt, steht auf der Seite.
    done(&mut core, Command::SetPlanView(PlanView::Map));
    set_phase(&mut core, Phase::Fly, 4.0);
    set_phase(&mut core, Phase::Plan, 5.0);
    assert_eq!(place(&core), on_page);

    // Start in der Nachbereitung: auch dort die Karte. Nach einem Wechsel
    // des Bereichs beginnt die Nachbereitung wieder mit ihrer Seite.
    let mut core = self::core();
    core.execute(Command::RestoreFlights {
        snapshot: saved_flights,
        clock: clock(3.0),
    })
    .unwrap();
    core.execute(Command::RestoreSession {
        snapshot: saved_debrief,
        clock: clock(3.0),
    })
    .unwrap();
    let state = core.display(clock(3.0));
    assert_eq!(state.phase.phase, Phase::Debrief);
    assert_eq!(state.debrief_view, PlanView::Map);
    set_phase(&mut core, Phase::Plan, 4.0);
    set_phase(&mut core, Phase::Debrief, 5.0);
    assert_eq!(core.display(clock(5.0)).debrief_view, PlanView::Page);
}
