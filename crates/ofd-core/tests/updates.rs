//! Nachweise für APP-008 (die App hält die Luftfahrtdaten selbst aktuell)
//! in `docs/parity.md`.
//!
//! Die Navigationsdaten sind die echten für DE aus `fixtures/`; alle anderen
//! Paketinhalte sind erfunden, der Schlüssel ist ein Testschlüssel. Aus dem
//! Netz lädt hier nichts: Der Test legt ein Paket in die Ablage, wie die App
//! es nach dem Laden tut, und gibt dem Kern die Liste der Ablage als Text.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use flate2::read::GzDecoder;
use ofd_core::moving_map::DataNotice;
use ofd_core::updates::{
    ASK_AGAIN, CHECK_EVERY, REFUSED_WAIT, RETRY_FIRST, UPDATED_NOTICE, UpdatePlan,
};
use ofd_core::{
    BriefingState, BriefingTopic, Clock, Command, Core, CoreError, DisplayState, Message,
    MessageAction, Outcome, PackageKind, Phase,
};
use ofd_flight::PositionFix;
use ofd_geo::LatLon;
use ofd_navdata::{
    CalendarDate, Manifest, NavData, NavStore, PackageSource, openaip, public_key, sign_package,
};
use ofd_units::{AltitudeAmsl, Distance, Speed, TrueCourse};

const TEST_KEY: [u8; 32] = [5; 32];
/// Sekunden seit 1970 am 28.12.2026 um 00:00 UTC.
const UNIX_2026_12_28: f64 = 1_798_416_000.0;
const HOUR_S: f64 = 3600.0;
const DAY_S: f64 = 86_400.0;

/// Der Stand auf dem Gerät, wenn ein Test beginnt.
const OLD: &str = "2026-11-28.3";
/// Der Stand, den der Lauf veröffentlicht hat.
const NEW: &str = "2026-12-27.1";

fn date(text: &str) -> CalendarDate {
    CalendarDate::parse(text).unwrap()
}

fn export(kind: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
        "../../fixtures/openaip/de-2026-11-28/de_{kind}.json.gz"
    ));
    let mut text = String::new();
    GzDecoder::new(std::fs::File::open(path).unwrap())
        .read_to_string(&mut text)
        .unwrap();
    text
}

/// Signiert die Dateien `files` in `directory` als Paket mit dem Datenstand
/// aus der Version.
fn seal(directory: &Path, version: &str, files: &[&str]) {
    let as_of = date(&version[..10]);
    let source = PackageSource {
        name: "openAIP".to_owned(),
        as_of,
        license: "Testlizenz".to_owned(),
        attribution: "Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0".to_owned(),
    };
    let manifest =
        Manifest::describe(directory, "DE", version, as_of, vec![source], files).unwrap();
    sign_package(directory, &manifest, &TEST_KEY).unwrap();
}

/// Die echte Navigationsdatenbank für DE, einmal je Testlauf gebaut.
fn navdata_file() -> &'static Path {
    static FILE: OnceLock<PathBuf> = OnceLock::new();
    FILE.get_or_init(|| {
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("app-008-vorlage");
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let as_of = date("2026-11-28");
        let data = NavData {
            airspaces: openaip::airspaces(&export("asp"), as_of).unwrap().records,
            airports: openaip::airports(&export("apt"), as_of).unwrap().records,
            ..NavData::default()
        };
        let file = directory.join("navdata.sqlite");
        NavStore::create(&file, &data).unwrap();
        file
    })
}

/// Legt ein Paket der Art `kind` mit der Version `version` in `root` an,
/// wie die App es nach dem Laden und Prüfen dort ablegt.
fn add_package(root: &Path, kind: PackageKind, version: &str) -> PathBuf {
    let directory = root.join(format!("{}-de-{version}", kind.tag()));
    std::fs::create_dir_all(&directory).unwrap();
    let file = match kind {
        PackageKind::Navdata => {
            std::fs::copy(navdata_file(), directory.join("navdata.sqlite")).unwrap();
            "navdata.sqlite"
        }
        PackageKind::AeroLayer => {
            std::fs::write(directory.join("luftfahrt.pmtiles"), b"erfundene Kacheln").unwrap();
            "luftfahrt.pmtiles"
        }
        PackageKind::BaseMap => {
            std::fs::write(directory.join("germany.pmtiles"), b"erfundene Karte").unwrap();
            "germany.pmtiles"
        }
        other => panic!("{other:?} braucht hier kein Test"),
    };
    seal(&directory, version, &[file]);
    directory
}

/// Ablage mit Navigationsdaten und Luftfahrtlayer im Stand [`OLD`] und
/// einer Basiskarte.
fn library(name: &str) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    add_package(&root, PackageKind::Navdata, OLD);
    add_package(&root, PackageKind::AeroLayer, OLD);
    add_package(&root, PackageKind::BaseMap, "2026-11-28.1");
    root
}

fn start(root: &Path) -> Core {
    Core::start_trusting(root, &[public_key(&TEST_KEY)]).unwrap()
}

/// Die Uhr `seconds` nach dem Start der App, am 28.12.2026.
fn clock(seconds: f64) -> Clock {
    Clock::from_seconds(seconds, UNIX_2026_12_28 + seconds).unwrap()
}

fn done(core: &mut Core, command: Command) {
    assert_eq!(core.execute(command), Ok(Outcome::Done));
}

fn plan(core: &mut Core, expensive: bool, seconds: f64) -> UpdatePlan {
    plan_with(core, true, expensive, seconds)
}

/// Die Frage der App ohne Netz.
fn plan_offline(core: &mut Core, seconds: f64) -> UpdatePlan {
    plan_with(core, false, false, seconds)
}

fn plan_with(core: &mut Core, online: bool, expensive: bool, seconds: f64) -> UpdatePlan {
    let command = Command::PlanUpdates {
        online,
        expensive,
        clock: clock(seconds),
    };
    match core.execute(command).unwrap() {
        Outcome::UpdatePlan(plan) => plan,
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

/// Ein Release in der Liste der Ablage, wie GitHub es nennt.
fn release(name: &str, files: &[(&str, u64)]) -> String {
    let assets: Vec<String> = files
        .iter()
        .map(|(file, bytes)| {
            format!(
                r#"{{"name":"{file}","size":{bytes},"browser_download_url":"https://github.com/openflightdeck/openflightdeck/releases/download/{name}/{file}"}}"#
            )
        })
        .collect();
    format!(
        r#"{{"tag_name":"{name}","name":"{name}","draft":false,"prerelease":true,"assets":[{}]}}"#,
        assets.join(",")
    )
}

fn navdata_release(version: &str) -> String {
    release(
        &format!("navdata-de-{version}"),
        &[
            ("manifest.json", 600),
            ("manifest.sig", 64),
            ("navdata.sqlite", 9_800_000),
        ],
    )
}

fn layer_release(version: &str) -> String {
    release(
        &format!("luftfahrtlayer-de-{version}"),
        &[
            ("manifest.json", 600),
            ("manifest.sig", 64),
            ("luftfahrt.pmtiles", 12_537_532),
        ],
    )
}

fn map_release(version: &str) -> String {
    release(
        &format!("karte-de-{version}"),
        &[
            ("manifest.json", 600),
            ("manifest.sig", 64),
            ("germany.pmtiles.part000", 1_900_000_000),
            ("germany.pmtiles.part001", 1_184_999_336),
        ],
    )
}

/// Gibt dem Kern die Liste der Ablage.
fn catalog(core: &mut Core, releases: &[String], expensive: bool, seconds: f64) -> UpdatePlan {
    let command = Command::ReadUpdateCatalog {
        json: format!("[{}]", releases.join(",")).into_bytes(),
        expensive,
        clock: clock(seconds),
    };
    match core.execute(command).unwrap() {
        Outcome::UpdatePlan(plan) => plan,
        other => panic!("unerwartetes Ergebnis: {other:?}"),
    }
}

fn set_phase(core: &mut Core, phase: Phase, seconds: f64) {
    let command = Command::SetPhase {
        phase,
        confirmed: true,
        clock: clock(seconds),
    };
    assert!(matches!(core.execute(command), Ok(Outcome::Phase(_))));
}

fn version(core: &Core) -> String {
    core.data().unwrap().version.clone()
}

/// Die Version des Pakets der Art `kind`, das die Anzeige nennt.
fn shown(state: &DisplayState, kind: PackageKind) -> Option<String> {
    state
        .data
        .packages
        .iter()
        .find(|line| line.kind == kind)
        .map(|line| line.version.clone())
}

fn message<'a>(state: &'a DisplayState, key: &str) -> Option<&'a Message> {
    state.messages.iter().find(|message| message.key == key)
}

fn status_line(core: &Core, expensive: bool, seconds: f64) -> String {
    core.update_status(clock(seconds), expensive).line
}

/// Rollen mit 30 kt nach Osten, ein Fix je Sekunde.
fn roll(core: &mut Core, from: u32, to: u32) {
    for second in from..=to {
        let east = f64::from(second - from) * 0.000_2;
        done(
            core,
            Command::ReportPosition(PositionFix {
                position: LatLon::new(52.203_89, 13.16 + east).unwrap(),
                gnss_altitude: Some(AltitudeAmsl::from_ft(150.0).unwrap()),
                track: Some(TrueCourse::from_degrees(90.0).unwrap()),
                ground_speed: Some(Speed::from_kt(30.0).unwrap()),
                horizontal_accuracy: Distance::from_m(5.0).unwrap(),
                time: Duration::from_secs(u64::from(second)),
            }),
        );
    }
}

/// APP-008: Navigationsdaten und Luftfahrtlayer wechseln nur zusammen. Ein
/// halbes Paar ändert nichts; mit dem Gegenstück gilt der neue Stand, die
/// App sagt es zwei Minuten lang, und beim nächsten Start ist das alte Paar
/// entfernt.
#[test]
fn app_008_data_switch_only_as_a_pair() {
    let root = library("app-008-paar");
    let mut core = start(&root);
    assert_eq!(version(&core), OLD);
    assert!(message(&core.display(clock(10.0)), "data-updated").is_none());

    // Erst sind nur die neuen Navigationsdaten da.
    let new_nav = add_package(&root, PackageKind::Navdata, NEW);
    done(&mut core, Command::ReloadData);
    assert_eq!(version(&core), OLD);
    let state = core.display(clock(20.0));
    assert_eq!(shown(&state, PackageKind::AeroLayer).as_deref(), Some(OLD));
    assert!(
        !state
            .data
            .notices
            .iter()
            .any(|notice| matches!(notice, DataNotice::LayerMismatch { .. })),
        "{:?}",
        state.data.notices
    );
    assert!(message(&state, "data-updated").is_none());

    // Mit dem Layer ist das Paar vollständig.
    let new_layer = add_package(&root, PackageKind::AeroLayer, NEW);
    done(&mut core, Command::ReloadData);
    assert_eq!(version(&core), NEW);
    let state = core.display(clock(30.0));
    assert_eq!(shown(&state, PackageKind::AeroLayer).as_deref(), Some(NEW));
    let updated = message(&state, "data-updated").unwrap();
    assert_eq!(updated.title, "Luftfahrtdaten aktualisiert");
    assert_eq!(updated.detail.as_deref(), Some("Stand 27.12.2026"));
    assert_eq!(updated.action, MessageAction::None);
    // Die Meldung steht zwei Minuten, dann geht sie von selbst.
    let until = 20.0 + UPDATED_NOTICE.as_secs_f64();
    assert!(message(&core.display(clock(until)), "data-updated").is_some());
    assert!(message(&core.display(clock(until + 1.0)), "data-updated").is_none());

    // Bis zum nächsten Start liegt das alte Paar noch da; dann räumt die
    // App es weg.
    let old_nav = root.join(format!("navdata-de-{OLD}"));
    let old_layer = root.join(format!("luftfahrtlayer-de-{OLD}"));
    assert!(old_nav.exists() && old_layer.exists());
    let core = start(&root);
    assert_eq!(version(&core), NEW);
    assert!(!old_nav.exists() && !old_layer.exists());
    assert!(new_nav.exists() && new_layer.exists());
    // Ein Start ist kein Wechsel: Dazu sagt die App nichts.
    assert!(message(&core.display(clock(0.0)), "data-updated").is_none());
}

/// APP-008: Ein halbes Paar übersteht auch den Start: Die neuen
/// Navigationsdaten bleiben liegen und warten auf ihren Layer, benutzt wird
/// das alte Paar.
#[test]
fn app_008_half_a_pair_waits_over_a_restart() {
    let root = library("app-008-halb");
    let new_nav = add_package(&root, PackageKind::Navdata, NEW);
    let core = start(&root);
    assert_eq!(version(&core), OLD);
    assert!(new_nav.exists());
    assert!(root.join(format!("navdata-de-{OLD}")).exists());
    assert!(root.join(format!("luftfahrtlayer-de-{OLD}")).exists());
    let state = core.display(clock(0.0));
    assert_eq!(shown(&state, PackageKind::Navdata).as_deref(), Some(OLD));
    assert_eq!(shown(&state, PackageKind::AeroLayer).as_deref(), Some(OLD));
}

/// APP-008: Im Bereich Flug wechseln die Daten nie. Der geladene Stand
/// wartet, die Einstellungen sagen es, und nach dem Flug gilt er mit der
/// nächsten Frage der App.
#[test]
fn app_008_no_switch_in_flight() {
    let root = library("app-008-flug");
    let mut core = start(&root);
    set_phase(&mut core, Phase::Fly, 10.0);

    add_package(&root, PackageKind::AeroLayer, NEW);
    add_package(&root, PackageKind::Navdata, NEW);
    done(&mut core, Command::ReloadData);
    assert_eq!(version(&core), OLD);
    let state = core.display(clock(20.0));
    assert_eq!(shown(&state, PackageKind::Navdata).as_deref(), Some(OLD));
    assert_eq!(shown(&state, PackageKind::AeroLayer).as_deref(), Some(OLD));
    assert!(state.data.notices.iter().all(|notice| !matches!(
        notice,
        DataNotice::LayerMismatch { .. } | DataNotice::Rejected { .. }
    )));
    assert!(message(&state, "data-updated").is_none());
    assert!(
        status_line(&core, false, 20.0)
            .ends_with("Stand 27.12.2026 ist geladen und gilt nach dem Flug"),
        "{}",
        status_line(&core, false, 20.0)
    );

    // Auch die Frage der App im Flug ändert nichts.
    plan(&mut core, false, 30.0);
    assert_eq!(version(&core), OLD);
    // Ein zweites Neulesen der Ablage im Flug auch nicht.
    done(&mut core, Command::ReloadData);
    assert_eq!(version(&core), OLD);

    // Nach dem Flug gilt der neue Stand mit der nächsten Frage, auch wenn
    // es am Platz kein Netz gibt.
    set_phase(&mut core, Phase::Debrief, 600.0);
    assert_eq!(version(&core), OLD);
    plan_offline(&mut core, 610.0);
    assert_eq!(version(&core), NEW);
    let state = core.display(clock(611.0));
    assert_eq!(shown(&state, PackageKind::AeroLayer).as_deref(), Some(NEW));
    assert_eq!(
        message(&state, "data-updated").unwrap().detail.as_deref(),
        Some("Stand 27.12.2026")
    );
    assert!(!status_line(&core, false, 611.0).contains("gilt nach dem Flug"));
}

/// APP-008: Wartet ein geladener Stand auf das Ende des Flugs, fragt die
/// App bald wieder und nicht erst zum nächsten Nachsehen: Mit ihrer Frage
/// gilt er. Am 28.12.2026 im Simulator gesehen: Ohne das blieb der alte
/// Stand nach dem Flug bis zu zehn Minuten in Gebrauch.
#[test]
fn app_008_waiting_stand_is_asked_for_soon() {
    let root = library("app-008-warten");
    let mut core = start(&root);
    set_phase(&mut core, Phase::Fly, 1.0);
    // Die App sieht im Flug nach, lädt das Paar und meldet sich.
    assert!(plan(&mut core, false, 2.0).fetch_catalog);
    let listed = [navdata_release(NEW), layer_release(NEW)];
    assert_eq!(catalog(&mut core, &listed, false, 3.0).load.len(), 2);
    add_package(&root, PackageKind::AeroLayer, NEW);
    add_package(&root, PackageKind::Navdata, NEW);
    done(&mut core, Command::ReloadData);
    done(&mut core, Command::UpdatesLoaded { clock: clock(10.0) });
    assert_eq!(version(&core), OLD);

    // Nichts zu holen, aber ein Stand wartet: bald wieder fragen.
    let waiting = plan(&mut core, false, 11.0);
    assert!(!waiting.fetch_catalog && waiting.load.is_empty());
    assert_eq!(waiting.next_check, ASK_AGAIN);

    // Nach dem Flug gilt er mit der nächsten Frage; danach ist wieder
    // lange nichts zu tun.
    set_phase(&mut core, Phase::Debrief, 300.0);
    let after = plan(&mut core, false, 360.0);
    assert_eq!(version(&core), NEW);
    assert!(after.next_check > ASK_AGAIN);
}

/// APP-008: Sind die Daten alt und hat die App selbst nachgesehen, sagt die
/// Meldung, dass es nichts Neueres gibt und wann sie nachgesehen hat, statt
/// auf die Einstellungen zu zeigen, wo es nichts zu tun gäbe. Am 28.12.2026
/// auf dem iPad gesehen: „Luftfahrtdaten sind 30 Tage alt · Aktualisieren
/// unter Einstellungen“ neben „Luftfahrtdaten sind aktuell“. Weiß die App
/// es nicht (noch nie nachgesehen, Nachsehen gescheitert, zu lange her),
/// bleibt der Verweis auf die Einstellungen.
#[test]
fn app_008_old_data_names_that_nothing_newer_exists() {
    let root = library("app-008-nichts-neueres");
    let mut core = start(&root);
    let detail = |core: &Core, seconds: f64| {
        let state = core.display(clock(seconds));
        let age = message(&state, "data").expect("Meldung zum Alter der Daten");
        assert_eq!(age.title, "Luftfahrtdaten sind 30 Tage alt");
        age.detail.clone().unwrap()
    };
    // Noch nie nachgesehen: wie bisher.
    assert_eq!(detail(&core, 1.0), "Aktualisieren unter Einstellungen");

    // Nachgesehen, auf der Ablage liegt nur der Stand vom Gerät.
    assert!(plan(&mut core, false, 2.0).fetch_catalog);
    let listed = [navdata_release(OLD), layer_release(OLD)];
    assert!(catalog(&mut core, &listed, false, 3.0).load.is_empty());
    assert_eq!(detail(&core, 4.0), "Kein neuerer Stand, gerade nachgesehen");
    assert_eq!(
        detail(&core, 3.0 + 720.0),
        "Kein neuerer Stand, nachgesehen vor 12 min"
    );
    assert_eq!(
        status_line(&core, false, 3.0 + 720.0),
        "Zuletzt nach neuen Daten gesehen vor 12 min · Kein neuerer Stand verfügbar"
    );

    // Scheitert das nächste Nachsehen, weiß die App es nicht mehr.
    assert!(plan(&mut core, false, 3.0 + HOUR_S).fetch_catalog);
    done(
        &mut core,
        Command::UpdatesFailed {
            status: None,
            retry_after: None,
            detail: None,
            clock: clock(4.0 + HOUR_S),
        },
    );
    assert_eq!(
        detail(&core, 5.0 + HOUR_S),
        "Aktualisieren unter Einstellungen"
    );

    // Liegt Neueres auf der Ablage und wird geladen, sagt sie es auch
    // nicht.
    assert!(plan(&mut core, false, 2.0 * HOUR_S).fetch_catalog);
    let newer = [navdata_release(NEW), layer_release(NEW)];
    assert_eq!(
        catalog(&mut core, &newer, false, 1.0 + 2.0 * HOUR_S)
            .load
            .len(),
        2
    );
    assert_eq!(
        detail(&core, 2.0 + 2.0 * HOUR_S),
        "Aktualisieren unter Einstellungen"
    );
}

/// APP-008: Ist das letzte Nachsehen länger her als sieben Tage, gilt
/// „nichts Neueres“ nicht mehr.
#[test]
fn app_008_nothing_newer_holds_for_a_week() {
    let root = library("app-008-nichts-neueres-woche");
    let mut core = start(&root);
    assert!(plan(&mut core, false, 2.0).fetch_catalog);
    let listed = [navdata_release(OLD), layer_release(OLD)];
    assert!(catalog(&mut core, &listed, false, 3.0).load.is_empty());
    let detail = |core: &Core, seconds: f64| {
        let state = core.display(clock(seconds));
        message(&state, "data").unwrap().detail.clone().unwrap()
    };
    assert!(detail(&core, 3.0 + 7.0 * DAY_S).starts_with("Kein neuerer Stand, nachgesehen vor"));
    assert_eq!(
        detail(&core, 4.0 + 7.0 * DAY_S),
        "Aktualisieren unter Einstellungen"
    );
}

/// APP-008: Auch in der Planung wechseln die Daten nicht, solange das
/// Flugzeug rollt.
#[test]
fn app_008_no_switch_while_rolling() {
    let root = library("app-008-rollen");
    let mut core = start(&root);
    roll(&mut core, 1, 12);

    add_package(&root, PackageKind::AeroLayer, NEW);
    add_package(&root, PackageKind::Navdata, NEW);
    done(&mut core, Command::ReloadData);
    assert_eq!(version(&core), OLD);
    plan(&mut core, false, 13.0);
    assert_eq!(version(&core), OLD);
}

/// APP-008: Lassen sich neue Navigationsdaten nicht öffnen, bleibt das Paar
/// davor in Gebrauch, die Anzeige nennt das Paket, und auch ein Start räumt
/// den alten Stand nicht weg.
#[test]
fn app_008_unreadable_navdata_keeps_the_previous_pair() {
    let root = library("app-008-unlesbar");
    let mut core = start(&root);

    add_package(&root, PackageKind::AeroLayer, NEW);
    let broken = root.join(format!("navdata-de-{NEW}"));
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("navdata.sqlite"), b"keine Datenbank").unwrap();
    seal(&broken, NEW, &["navdata.sqlite"]);

    let check = |core: &Core| {
        assert_eq!(version(core), OLD);
        let state = core.display(clock(10.0));
        assert_eq!(shown(&state, PackageKind::Navdata).as_deref(), Some(OLD));
        assert_eq!(shown(&state, PackageKind::AeroLayer).as_deref(), Some(OLD));
        assert!(
            state.data.notices.iter().any(|notice| matches!(
                notice,
                DataNotice::Rejected { name, .. } if *name == format!("navdata-de-{NEW}")
            )),
            "{:?}",
            state.data.notices
        );
        assert!(message(&state, "data-updated").is_none());
    };
    done(&mut core, Command::ReloadData);
    check(&core);

    let core = start(&root);
    check(&core);
    assert!(root.join(format!("navdata-de-{OLD}")).exists());
    assert!(root.join(format!("luftfahrtlayer-de-{OLD}")).exists());
}

/// APP-008: Die Ablage wächst nicht, wenn die App einen Stand nach dem
/// anderen lädt und keinen öffnen kann: Beim Start bleiben das benutzte Paar
/// und der neueste Stand; was dazwischen liegt, wird entfernt.
#[test]
fn app_008_only_the_used_and_the_newest_stand_stay() {
    let root = library("app-008-dazwischen");
    let unreadable = |version: &str| {
        let layer = add_package(&root, PackageKind::AeroLayer, version);
        let navdata = root.join(format!("navdata-de-{version}"));
        std::fs::create_dir_all(&navdata).unwrap();
        std::fs::write(navdata.join("navdata.sqlite"), b"keine Datenbank").unwrap();
        seal(&navdata, version, &["navdata.sqlite"]);
        [navdata, layer]
    };
    let between = unreadable("2026-12-20.1");
    let newest = unreadable(NEW);

    let core = start(&root);
    assert_eq!(version(&core), OLD);
    assert!(root.join(format!("navdata-de-{OLD}")).exists());
    assert!(root.join(format!("luftfahrtlayer-de-{OLD}")).exists());
    assert!(newest.iter().all(|directory| directory.exists()));
    assert!(between.iter().all(|directory| !directory.exists()));
    // Die Basiskarte gehört zu keinem Paar und bleibt.
    assert!(root.join("karte-de-2026-11-28.1").exists());
}

/// APP-008: Die App fragt, holt die Liste und lädt Navigationsdaten und
/// Luftfahrtlayer von selbst, den Layer zuerst. Danach sieht sie eine Stunde
/// nicht wieder nach.
#[test]
fn app_008_small_packages_load_by_themselves() {
    let root = library("app-008-laden");
    let mut core = start(&root);
    assert_eq!(
        status_line(&core, false, 0.0),
        "Noch nicht nach neuen Daten gesehen"
    );
    assert!(!core.update_status(clock(0.0), false).fetches);
    // Ohne Netz verlangt der Kern nichts, und es zählt nicht als
    // Fehlversuch.
    let offline = UpdatePlan {
        next_check: ASK_AGAIN,
        ..UpdatePlan::default()
    };
    assert_eq!(plan_offline(&mut core, 0.0), offline);
    assert_eq!(plan_offline(&mut core, 0.5), offline);
    assert_eq!(core.update_status(clock(0.5), false).problem, None);

    // Die erste Frage mit Netz: nachsehen.
    assert_eq!(
        plan(&mut core, false, 1.0),
        UpdatePlan {
            fetch_catalog: true,
            ..UpdatePlan::default()
        }
    );
    assert!(core.update_status(clock(1.0), false).fetches);
    // Solange die App die Liste holt, verlangt der Kern nichts Zweites.
    assert_eq!(
        plan(&mut core, false, 2.0),
        UpdatePlan {
            next_check: ASK_AGAIN,
            ..UpdatePlan::default()
        }
    );

    let listed = [
        navdata_release(NEW),
        layer_release(NEW),
        map_release("2026-11-28.1"),
    ];
    let answer = catalog(&mut core, &listed, false, 3.0);
    let wanted = vec![
        format!("luftfahrtlayer-de-{NEW}"),
        format!("navdata-de-{NEW}"),
    ];
    assert_eq!(
        answer,
        UpdatePlan {
            load: wanted,
            ..UpdatePlan::default()
        }
    );
    assert_eq!(
        status_line(&core, false, 63.0),
        "Zuletzt nach neuen Daten gesehen vor 1 min · Stand 27.12.2026 wird geladen"
    );

    // Die App lädt beide, legt sie ab und meldet sich.
    add_package(&root, PackageKind::AeroLayer, NEW);
    done(&mut core, Command::ReloadData);
    assert_eq!(version(&core), OLD);
    add_package(&root, PackageKind::Navdata, NEW);
    done(&mut core, Command::ReloadData);
    done(&mut core, Command::UpdatesLoaded { clock: clock(90.0) });
    assert_eq!(version(&core), NEW);
    assert!(message(&core.display(clock(91.0)), "data-updated").is_some());
    assert_eq!(
        status_line(&core, false, 123.0),
        "Zuletzt nach neuen Daten gesehen vor 2 min · Kein neuerer Stand verfügbar"
    );

    // Eine Stunde lang ist nichts zu tun.
    let quiet = plan(&mut core, false, 603.0);
    assert!(!quiet.fetch_catalog && quiet.load.is_empty());
    assert_eq!(quiet.next_check, CHECK_EVERY - Duration::from_secs(600));
    assert!(plan(&mut core, false, 3.0 + HOUR_S).fetch_catalog);
    // Steht auf der Ablage nichts Neueres, bleibt es dabei.
    let answer = catalog(&mut core, &listed, false, 5.0 + HOUR_S);
    assert_eq!(answer.load, Vec::<String>::new());
    assert!(!answer.fetch_catalog);
}

/// APP-008: Was die App nie von selbst lädt: ein halbes Paar auf der Ablage
/// (der Lauf ist noch am Veröffentlichen), einen älteren Stand als den auf
/// dem Gerät und große Pakete. Fehlt zum Stand auf dem Gerät nur der Layer,
/// holt sie ihn nach.
#[test]
fn app_008_what_is_never_loaded_unasked() {
    let root = library("app-008-nie");
    let mut core = start(&root);
    assert!(plan(&mut core, false, 1.0).fetch_catalog);

    // Der Layer des neuen Stands liegt schon da, die Navigationsdaten noch
    // nicht: Die Liste nennt je Art das neueste Paket.
    let half = [navdata_release(OLD), layer_release(NEW)];
    assert_eq!(
        catalog(&mut core, &half, false, 2.0).load,
        Vec::<String>::new()
    );

    // Ein älterer Stand als der auf dem Gerät.
    assert!(plan(&mut core, false, 2.0 + HOUR_S).fetch_catalog);
    let older = [
        navdata_release("2026-10-31.1"),
        layer_release("2026-10-31.1"),
        map_release("2026-12-20.1"),
    ];
    let answer = catalog(&mut core, &older, false, 3.0 + HOUR_S);
    // Die neue Basiskarte steht nicht unter dem, was die App lädt.
    assert_eq!(answer.load, Vec::<String>::new());

    // Auf dem Gerät fehlt nur der Layer zum neuesten Stand.
    let root = library("app-008-nie-layer");
    add_package(&root, PackageKind::Navdata, NEW);
    let mut core = start(&root);
    assert_eq!(version(&core), OLD);
    assert!(plan(&mut core, false, 1.0).fetch_catalog);
    let listed = [navdata_release(NEW), layer_release(NEW)];
    assert_eq!(
        catalog(&mut core, &listed, false, 2.0).load,
        [format!("luftfahrtlayer-de-{NEW}")]
    );
}

/// APP-008: Mit „Nur im WLAN laden“ sieht die App über Mobilfunk nach,
/// lädt aber erst im WLAN.
#[test]
fn app_008_wifi_only_waits_for_wifi() {
    let root = library("app-008-wlan");
    let mut core = start(&root);
    assert!(!core.update_status(clock(0.0), true).wifi_only);
    done(&mut core, Command::SetUpdatesWifiOnly { on: true });
    assert!(core.update_status(clock(0.0), true).wifi_only);

    // Die Liste ist klein; sie kommt auch über Mobilfunk.
    assert!(plan(&mut core, true, 1.0).fetch_catalog);
    let listed = [navdata_release(NEW), layer_release(NEW)];
    assert_eq!(
        catalog(&mut core, &listed, true, 2.0),
        UpdatePlan {
            next_check: ASK_AGAIN,
            ..UpdatePlan::default()
        }
    );
    assert_eq!(
        status_line(&core, true, 2.0),
        "Gerade nach neuen Daten gesehen · Stand 27.12.2026 wird im WLAN geladen"
    );
    assert_eq!(plan(&mut core, true, 62.0).load, Vec::<String>::new());
    // Im WLAN lädt sie.
    assert_eq!(plan(&mut core, false, 122.0).load.len(), 2);

    // Ohne den Schalter lädt sie auch über Mobilfunk.
    let root = library("app-008-mobil");
    let mut core = start(&root);
    assert!(plan(&mut core, true, 1.0).fetch_catalog);
    assert_eq!(catalog(&mut core, &listed, true, 2.0).load.len(), 2);
}

/// APP-008: Nach einem Fehlversuch wächst der Abstand; lehnt die Ablage ab,
/// wartet die App eine Stunde oder so lange, wie die Ablage verlangt. Die
/// Einstellungen nennen den Grund.
#[test]
fn app_008_failures_back_off() {
    let root = library("app-008-fehler");
    let mut core = start(&root);
    let failed = |core: &mut Core, status, retry_after, seconds| {
        done(
            core,
            Command::UpdatesFailed {
                status,
                retry_after,
                detail: None,
                clock: clock(seconds),
            },
        );
    };

    assert!(plan(&mut core, false, 0.0).fetch_catalog);
    failed(&mut core, None, None, 1.0);
    assert_eq!(
        status_line(&core, false, 1.0),
        "Nachsehen gescheitert: Die Ablage ist nicht erreichbar."
    );
    // Vor Ablauf der Wartezeit verlangt der Kern nichts.
    let wait = plan(&mut core, false, 31.0);
    assert!(!wait.fetch_catalog);
    assert_eq!(wait.next_check, RETRY_FIRST - Duration::from_secs(30));
    // Danach wieder, und der zweite Fehlversuch wartet doppelt so lang.
    assert!(plan(&mut core, false, 61.0).fetch_catalog);
    failed(&mut core, Some(500), None, 62.0);
    assert!(!plan(&mut core, false, 62.0 + 119.0).fetch_catalog);
    assert!(plan(&mut core, false, 62.0 + 120.0).fetch_catalog);

    // Zu viele Anfragen von diesem Anschluss: eine Stunde.
    failed(&mut core, Some(403), None, 200.0);
    assert_eq!(
        status_line(&core, false, 200.0),
        "Nachsehen gescheitert: Die Ablage nimmt gerade keine Anfragen an (Status 403)."
    );
    let wait = plan(&mut core, false, 200.0);
    assert_eq!(wait.next_check, REFUSED_WAIT);
    assert!(!plan(&mut core, false, 199.0 + HOUR_S).fetch_catalog);
    assert!(plan(&mut core, false, 200.0 + HOUR_S).fetch_catalog);
    // Verlangt die Ablage mehr, gilt das.
    failed(
        &mut core,
        Some(429),
        Some(Duration::from_secs(7200)),
        4000.0,
    );
    assert!(!plan(&mut core, false, 4000.0 + 7199.0).fetch_catalog);
    assert!(plan(&mut core, false, 4000.0 + 7200.0).fetch_catalog);

    // Eine unlesbare Liste ist ein Fehlversuch und kein Stand.
    let unreadable = core.execute(Command::ReadUpdateCatalog {
        json: b"<html>".to_vec(),
        expensive: false,
        clock: clock(12_000.0),
    });
    assert!(unreadable.is_err());
    assert!(status_line(&core, false, 12_000.0).starts_with("Nachsehen gescheitert: "));
    assert!(!plan(&mut core, false, 12_001.0).fetch_catalog);

    // Gelingt das Nachsehen, ist der Fehler vergessen.
    assert!(plan(&mut core, false, 20_000.0).fetch_catalog);
    catalog(
        &mut core,
        &[navdata_release(OLD), layer_release(OLD)],
        false,
        20_001.0,
    );
    assert_eq!(core.update_status(clock(20_001.0), false).problem, None);

    // Meldet die App „geladen“, ohne dass das Paket in der Ablage steht,
    // lädt sie nicht ohne Pause von vorn.
    assert!(plan(&mut core, false, 20_001.0 + HOUR_S).fetch_catalog);
    let listed = [navdata_release(NEW), layer_release(NEW)];
    assert_eq!(catalog(&mut core, &listed, false, 24_000.0).load.len(), 2);
    done(
        &mut core,
        Command::UpdatesLoaded {
            clock: clock(24_010.0),
        },
    );
    assert_eq!(plan(&mut core, false, 24_011.0).load, Vec::<String>::new());
    assert_eq!(plan(&mut core, false, 24_010.0 + 60.0).load.len(), 2);
}

/// APP-008: Ein großes Paket lädt die App nie ungefragt. Sie bietet es als
/// Meldung an, nur in Planung und Nachbereitung, mit „Laden“ und „Später“;
/// „Später“ gilt eine Woche und übersteht den Neustart.
#[test]
fn app_008_big_packages_are_only_offered() {
    let root = library("app-008-angebot");
    let mut core = start(&root);
    let name = "karte-de-2026-12-20.1";
    let key = format!("offer:{name}");
    let listed = [
        navdata_release(OLD),
        layer_release(OLD),
        map_release("2026-12-20.1"),
        // Gelände ist nicht auf dem Gerät: Das erste Laden wählt der Pilot
        // unter „Einstellungen“, angeboten wird es nicht.
        release(
            "gelaende-de-2026-12-01.1",
            &[
                ("manifest.json", 600),
                ("manifest.sig", 64),
                ("gelaende.ofdterr", 95_000_000),
            ],
        ),
    ];
    assert!(plan(&mut core, false, 0.0).fetch_catalog);
    assert_eq!(
        catalog(&mut core, &listed, false, 1.0).load,
        Vec::<String>::new()
    );

    let state = core.display(clock(2.0));
    let offer = message(&state, &key).unwrap();
    assert_eq!(offer.title, "Neue Basiskarte verfügbar");
    assert_eq!(offer.detail.as_deref(), Some("3,1 GB · Stand 20.12.2026"));
    assert_eq!(offer.action_label, Some("Laden"));
    assert_eq!(
        offer.action,
        MessageAction::LoadPackage {
            package: name.to_owned()
        }
    );
    let later = offer.second.as_ref().unwrap();
    assert_eq!(later.label, "Später");
    assert_eq!(
        later.action,
        MessageAction::PostponePackage {
            package: name.to_owned()
        }
    );
    assert!(
        state
            .messages
            .iter()
            .all(|message| !message.key.starts_with("offer:gelaende"))
    );

    // Im Flug steht das Angebot nicht da, danach wieder.
    set_phase(&mut core, Phase::Fly, 10.0);
    assert!(message(&core.display(clock(11.0)), &key).is_none());
    set_phase(&mut core, Phase::Debrief, 20.0);
    assert!(message(&core.display(clock(21.0)), &key).is_some());
    set_phase(&mut core, Phase::Plan, 22.0);

    // „Später“: eine Woche Ruhe, auch nach einem Neustart.
    done(
        &mut core,
        Command::PostponeUpdate {
            package: name.to_owned(),
            clock: clock(30.0),
        },
    );
    assert!(message(&core.display(clock(31.0)), &key).is_none());
    assert!(plan(&mut core, false, 1.0 + HOUR_S).fetch_catalog);
    catalog(&mut core, &listed, false, 2.0 + HOUR_S);
    assert!(message(&core.display(clock(3.0 + HOUR_S)), &key).is_none());

    let saved = core.updates_snapshot();
    let mut core = start(&root);
    done(&mut core, Command::RestoreUpdates { snapshot: saved });
    assert!(plan(&mut core, false, 6.0 * DAY_S).fetch_catalog);
    catalog(&mut core, &listed, false, 6.0 * DAY_S + 1.0);
    assert!(message(&core.display(clock(6.0 * DAY_S + 2.0)), &key).is_none());
    assert!(plan(&mut core, false, 7.0 * DAY_S + 60.0).fetch_catalog);
    catalog(&mut core, &listed, false, 7.0 * DAY_S + 61.0);
    assert!(message(&core.display(clock(7.0 * DAY_S + 62.0)), &key).is_some());

    // „Laden“: Die App lädt, das Angebot ist erledigt.
    done(
        &mut core,
        Command::AcceptUpdate {
            package: name.to_owned(),
        },
    );
    assert!(message(&core.display(clock(7.0 * DAY_S + 63.0)), &key).is_none());
}

/// APP-008: Das letzte Nachsehen übersteht den Neustart, damit die App
/// nicht bei jedem Start fragt. Blieb etwas zu laden, fragt sie sofort. Ein
/// unlesbarer gesicherter Stand ändert nichts.
#[test]
fn app_008_state_survives_a_restart() {
    let root = library("app-008-neustart");
    let mut core = start(&root);
    done(&mut core, Command::SetUpdatesWifiOnly { on: true });
    assert!(plan(&mut core, false, 0.0).fetch_catalog);
    catalog(
        &mut core,
        &[navdata_release(OLD), layer_release(OLD)],
        false,
        1.0,
    );
    let saved = core.updates_snapshot();

    let mut core = start(&root);
    done(&mut core, Command::RestoreUpdates { snapshot: saved });
    assert!(core.update_status(clock(600.0), false).wifi_only);
    let quiet = plan(&mut core, false, 601.0);
    assert!(!quiet.fetch_catalog);
    assert_eq!(quiet.next_check, CHECK_EVERY - Duration::from_secs(600));
    assert!(plan(&mut core, false, 1.0 + HOUR_S).fetch_catalog);

    // Über Mobilfunk bleibt mit dem Schalter etwas zu laden.
    let listed = [navdata_release(NEW), layer_release(NEW)];
    catalog(&mut core, &listed, true, 2.0 + HOUR_S);
    let saved = core.updates_snapshot();
    let mut core = start(&root);
    done(&mut core, Command::RestoreUpdates { snapshot: saved });
    assert!(plan(&mut core, false, 10.0 + HOUR_S).fetch_catalog);

    // Ein unlesbarer Stand wird abgelehnt und ändert nichts.
    for broken in ["", "{", r#"{"format":99,"wifi_only":false}"#] {
        assert!(matches!(
            core.execute(Command::RestoreUpdates {
                snapshot: broken.to_owned()
            }),
            Err(CoreError::Snapshot { .. })
        ));
    }
    assert!(core.update_status(clock(0.0), false).wifi_only);
}

/// APP-008: Kam die App länger als eine Woche nicht durch, sagt die Zeile
/// „Daten“ im Briefing es. Wer die Daten nicht von der App holen lässt (das
/// CLI), bekommt den Satz nie.
#[test]
fn app_008_briefing_names_a_long_gap() {
    let root = library("app-008-briefing");
    let mut core = start(&root);
    let data_row = |core: &mut Core, seconds: f64| {
        let command = Command::DescribeBriefing {
            clock: clock(seconds),
            local_offset_s: None,
        };
        let Outcome::Briefing(briefing) = core.execute(command).unwrap() else {
            panic!();
        };
        briefing
            .rows
            .into_iter()
            .find(|row| row.topic == BriefingTopic::Data)
            .unwrap()
    };
    let gap = "Seit 9 Tagen nicht nach neueren Daten gesehen";
    assert!(
        !data_row(&mut core, 0.0)
            .reason
            .contains("nicht nach neueren Daten")
    );

    assert!(plan(&mut core, false, 0.0).fetch_catalog);
    let listed = [navdata_release(NEW), layer_release(NEW)];
    catalog(&mut core, &listed, false, 1.0);
    add_package(&root, PackageKind::AeroLayer, NEW);
    add_package(&root, PackageKind::Navdata, NEW);
    done(&mut core, Command::ReloadData);
    done(&mut core, Command::UpdatesLoaded { clock: clock(5.0) });
    let row = data_row(&mut core, 6.0);
    assert_eq!(row.state, BriefingState::Ok, "{}", row.reason);

    // Sieben Tage ohne Nachsehen sind noch kein Hinweis, neun schon.
    assert!(
        !data_row(&mut core, 7.5 * DAY_S)
            .reason
            .contains("nicht nach neueren Daten")
    );
    let row = data_row(&mut core, 9.5 * DAY_S);
    assert_eq!(row.state, BriefingState::Notice);
    assert!(row.reason.ends_with(gap), "{}", row.reason);

    // Nach dem nächsten gelungenen Nachsehen ist der Satz weg.
    assert!(plan(&mut core, false, 9.5 * DAY_S).fetch_catalog);
    catalog(&mut core, &listed, false, 9.5 * DAY_S + 1.0);
    assert!(!data_row(&mut core, 9.5 * DAY_S + 2.0).reason.contains(gap));

    // Ein Kern, den nie eine App gefragt hat, sagt den Satz nicht, auch
    // wenn ein gesicherter Stand ein altes Nachsehen nennt.
    let saved = core.updates_snapshot();
    let mut cli = start(&root);
    done(&mut cli, Command::RestoreUpdates { snapshot: saved });
    assert!(
        !data_row(&mut cli, 30.0 * DAY_S)
            .reason
            .contains("nicht nach neueren Daten")
    );
}

/// APP-008: Ein Kern über einem einzelnen Paket (das CLI) hat keine Ablage;
/// er verlangt nichts zu holen.
#[test]
fn app_008_nothing_to_fetch_without_a_library() {
    let root = library("app-008-ohne-ablage");
    let package = root.join(format!("navdata-de-{OLD}"));
    let mut core = Core::open_trusting(&package, &[public_key(&TEST_KEY)]).unwrap();
    assert_eq!(
        plan(&mut core, false, 0.0),
        UpdatePlan {
            next_check: CHECK_EVERY,
            ..UpdatePlan::default()
        }
    );
}
