//! Nachweise für NTM-006 (die App holt das NOTAM-Paket selbst) in
//! `docs/parity.md`, soweit sie im Kern liegen.
//!
//! Der Test spielt die App: Er fragt den Kern, was zu laden ist, legt die
//! Antworten einer nachgestellten Ablage in den Arbeitsordner und meldet
//! sich wieder. Ins Netz geht nichts. Die NOTAMs sind **erfunden**, die
//! Schlüssel sind Testschlüssel.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};
use std::time::Duration;

use ofd_core::notam_feed::{
    CHECK_EVERY, EAGER_GAP, FEED_API, FeedPlan, FeedProgress, FeedRequest, HEAD_FILE, REFUSED_WAIT,
    RETRY_FIRST, RETRY_MAX,
};
use ofd_core::{
    Clock, Command, Core, CoreError, DataStatus, NAVDATA_FILE, NOTAM_FILE, NotamStatus, Outcome,
};
use ofd_navdata::{
    CalendarDate, MANIFEST_FILE, Manifest, NavData, NavStore, PackageError, PackageSource,
    SIGNATURE_FILE, public_key, sign_package,
};
use ofd_notam::{NOTAM_FILE_FORMAT, NotamFile, NotamRecord};

/// Schlüssel, dem der Kern im Test vertraut.
const TEST_KEY: [u8; 32] = [7; 32];
/// Ein Schlüssel, dem niemand vertraut.
const FOREIGN_KEY: [u8; 32] = [8; 32];

/// Zwei Stände der Ablage, wie GitHub sie nennt.
const HEAD_A: &str = "fbc8482b1f6f0a3d2c4e5a6b7c8d9e0f1a2b3c4d";
const HEAD_B: &str = "0123456789abcdef0123456789abcdef01234567";

/// Der 27.12.2026 um 23:47 UTC, in Sekunden seit 1970.
const FETCHED: i64 = 1_798_415_220;

/// Ein Ordner je Test: Paketablage des Geräts, Arbeitsordner und Ablage.
struct Bench {
    library: PathBuf,
    staging: PathBuf,
    store: PathBuf,
}

fn bench(name: &str) -> Bench {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("notam-feed-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    let bench = Bench {
        library: root.join("pakete"),
        staging: root.join("arbeit"),
        store: root.join("ablage"),
    };
    std::fs::create_dir_all(&bench.library).unwrap();
    std::fs::create_dir_all(&bench.store).unwrap();
    bench
}

fn start(bench: &Bench) -> Core {
    Core::start_trusting(&bench.library, &[public_key(&TEST_KEY)]).unwrap()
}

/// Die Uhr `minutes` Minuten nach dem Start der App.
fn clock(minutes: f64) -> Clock {
    Clock::from_seconds(minutes * 60.0, FETCHED as f64 + minutes * 60.0).unwrap()
}

/// Ein erfundenes NOTAM.
fn record(number: &str) -> NotamRecord {
    NotamRecord {
        text: format!(
            "{number} NOTAMN\nQ) EDWW/QMRLC/IV/NBO/A/000/999/5254N01230E005\n\
             A) EDAZ B) 2612270000 C) 2701312359\nE) ERFUNDEN: PISTE GESPERRT."
        ),
        updated: None,
        office: Some("EDDZYNYX".to_owned()),
    }
}

/// Legt in der Ablage unter dem Stand `head` ein Paket der Version
/// `version` ab, signiert mit `key`. `minutes_later` verschiebt den Abruf.
fn publish(bench: &Bench, head: &str, version: &str, minutes_later: i64, key: &[u8; 32]) {
    let directory = bench.store.join(head);
    std::fs::create_dir_all(&directory).unwrap();
    let file = NotamFile {
        format: NOTAM_FILE_FORMAT,
        source: "Nachgestellt".to_owned(),
        region: "DE".to_owned(),
        fetched: FETCHED + minutes_later * 60,
        notams: vec![record("A0001/26"), record("A0002/26")],
    };
    std::fs::write(directory.join(NOTAM_FILE), file.to_json().unwrap()).unwrap();
    sign(&directory, version, &[NOTAM_FILE], key);
}

fn sign(directory: &Path, version: &str, files: &[&str], key: &[u8; 32]) {
    let day = CalendarDate::new(2026, 12, 27).unwrap();
    let manifest = Manifest::describe(
        directory,
        "DE",
        version,
        day,
        vec![PackageSource {
            name: "Nachgestellt".to_owned(),
            as_of: day,
            license: "erfunden".to_owned(),
            attribution: "Erfundene Testdaten".to_owned(),
        }],
        files,
    )
    .unwrap();
    sign_package(directory, &manifest, key).unwrap();
}

fn plan(core: &mut Core, bench: &Bench, at: Clock) -> FeedPlan {
    plan_as(core, bench, false, at)
}

/// Wie [`plan`]; mit `eager` fragt die App, die gerade nach vorn kommt.
fn plan_as(core: &mut Core, bench: &Bench, eager: bool, at: Clock) -> FeedPlan {
    let command = Command::PlanNotamFeed {
        staging: bench.staging.clone(),
        eager,
        clock: at,
    };
    match core.execute(command).unwrap() {
        Outcome::NotamFeedPlan(plan) => plan,
        other => panic!("{other:?}"),
    }
}

fn advance(core: &mut Core, bench: &Bench, at: Clock) -> Result<FeedProgress, CoreError> {
    let command = Command::AdvanceNotamFeed {
        staging: bench.staging.clone(),
        clock: at,
    };
    match core.execute(command)? {
        Outcome::NotamFeedProgress(progress) => Ok(progress),
        other => panic!("{other:?}"),
    }
}

fn failed(core: &mut Core, status: Option<u16>, retry_after: Option<Duration>, at: Clock) {
    let command = Command::NotamFeedFailed {
        status,
        retry_after,
        clock: at,
    };
    assert_eq!(core.execute(command).unwrap(), Outcome::Done);
}

fn status(core: &mut Core, at: Clock) -> NotamStatus {
    core.notam_status(at)
}

/// Was die Ablage auf eine Anfrage antwortet, solange ihr Stand `head`
/// ist: den Stand selbst oder eine Datei genau des verlangten Standes.
fn answer(bench: &Bench, head: &str, request: &FeedRequest) -> Vec<u8> {
    if request.url == format!("{FEED_API}/commits/aktuell") {
        assert_eq!(request.accept, "application/vnd.github.sha");
        return head.as_bytes().to_vec();
    }
    let rest = request
        .url
        .strip_prefix(&format!("{FEED_API}/contents/notam-de/"))
        .unwrap_or_else(|| panic!("unerwartete Adresse {}", request.url));
    let (file, pinned) = rest.split_once("?ref=").unwrap();
    assert_eq!(request.accept, "application/vnd.github.raw+json");
    assert_eq!(file, request.file_name);
    std::fs::read(bench.store.join(pinned).join(file)).unwrap()
}

/// Spielt die App, bis der Kern nichts mehr verlangt, und liefert, was aus
/// der Runde wurde, samt den Namen der geladenen Dateien.
fn round(
    core: &mut Core,
    bench: &Bench,
    head: &str,
    at: Clock,
) -> (Result<FeedProgress, CoreError>, Vec<String>) {
    let mut loaded = Vec::new();
    loop {
        let plan = plan(core, bench, at);
        assert!(!plan.requests.is_empty(), "nichts fällig: {plan:?}");
        for request in &plan.requests {
            let body = answer(bench, head, request);
            assert!(
                body.len() as u64 <= request.max_bytes,
                "{} ist größer als erlaubt",
                request.file_name
            );
            std::fs::write(bench.staging.join(&request.file_name), body).unwrap();
            loaded.push(request.file_name.clone());
        }
        match advance(core, bench, at) {
            Ok(FeedProgress::Continue) => {}
            other => return (other, loaded),
        }
    }
}

fn packages(bench: &Bench) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(&bench.library)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn ntm_006_fetches_checks_and_installs() {
    let bench = bench("holen");
    publish(&bench, HEAD_A, "2026-12-27.2347", 0, &TEST_KEY);
    let mut core = start(&bench);
    assert!(status(&mut core, clock(0.0)).origin.is_none());

    // Zuerst nur der Stand: eine Anfrage von wenigen Byte.
    let first = plan(&mut core, &bench, clock(0.0));
    assert_eq!(first.requests.len(), 1);
    assert_eq!(first.requests[0].file_name, HEAD_FILE);
    assert!(first.requests[0].max_bytes <= 128);

    let (progress, loaded) = round(&mut core, &bench, HEAD_A, clock(0.0));
    assert_eq!(
        progress.unwrap(),
        FeedProgress::Installed {
            package: "notam-de-2026-12-27.2347".to_owned()
        }
    );
    // Die Datei mit den NOTAMs kommt zuletzt, nach Manifest und Signatur.
    assert_eq!(
        loaded,
        [HEAD_FILE, MANIFEST_FILE, SIGNATURE_FILE, NOTAM_FILE]
    );

    // Das Paket gilt sofort, mit Quelle und Version.
    let now = status(&mut core, clock(1.0));
    let origin = now.origin.unwrap();
    assert_eq!(origin.package, "2026-12-27.2347");
    assert_eq!(origin.source, "Nachgestellt");
    assert_eq!(now.count, 2);
    assert_eq!(packages(&bench), ["notam-de-2026-12-27.2347"]);
    assert!(!bench.staging.exists());

    // Danach ist eine Viertelstunde Ruhe.
    let rest = plan(&mut core, &bench, clock(1.0));
    assert!(rest.requests.is_empty());
    assert_eq!(rest.next_check, CHECK_EVERY - Duration::from_secs(60));
    let feed = core.notam_feed_status(clock(1.0));
    assert_eq!(feed.checked, Some(Duration::from_secs(60)));
    assert_eq!(feed.problem, None);
}

#[test]
fn ntm_006_file_is_requested_from_the_checked_state() {
    let bench = bench("stand");
    publish(&bench, HEAD_A, "2026-12-27.2347", 0, &TEST_KEY);
    let mut core = start(&bench);

    let head = plan(&mut core, &bench, clock(0.0));
    std::fs::write(bench.staging.join(HEAD_FILE), format!("{HEAD_A}\n")).unwrap();
    assert_eq!(head.requests.len(), 1);
    assert_eq!(
        advance(&mut core, &bench, clock(0.0)).unwrap(),
        FeedProgress::Continue
    );

    // Manifest, Signatur und Datei nennen den Stand, nicht den Zweig: Was
    // der Lauf inzwischen ablegt, mischt sich nicht hinein.
    let manifest = plan(&mut core, &bench, clock(0.0));
    let urls: Vec<&str> = manifest.requests.iter().map(|r| r.url.as_str()).collect();
    assert_eq!(
        urls,
        [
            format!("{FEED_API}/contents/notam-de/manifest.json?ref={HEAD_A}"),
            format!("{FEED_API}/contents/notam-de/manifest.sig?ref={HEAD_A}"),
        ]
    );
    for request in &manifest.requests {
        let body = answer(&bench, HEAD_A, request);
        std::fs::write(bench.staging.join(&request.file_name), body).unwrap();
    }
    assert_eq!(
        advance(&mut core, &bench, clock(0.0)).unwrap(),
        FeedProgress::Continue
    );

    // Die Datei darf genau so groß sein, wie das signierte Manifest sagt.
    let file = plan(&mut core, &bench, clock(0.0));
    let size = std::fs::metadata(bench.store.join(HEAD_A).join(NOTAM_FILE))
        .unwrap()
        .len();
    assert_eq!(file.requests.len(), 1);
    assert_eq!(
        file.requests[0].url,
        format!("{FEED_API}/contents/notam-de/notam.json?ref={HEAD_A}")
    );
    assert_eq!(file.requests[0].max_bytes, size);
}

#[test]
fn ntm_006_nothing_new_costs_one_small_request() {
    let bench = bench("nichts-neues");
    publish(&bench, HEAD_A, "2026-12-27.2347", 0, &TEST_KEY);
    let mut core = start(&bench);
    round(&mut core, &bench, HEAD_A, clock(0.0)).0.unwrap();

    // Eine Viertelstunde später hat die Ablage denselben Stand.
    let (progress, loaded) = round(&mut core, &bench, HEAD_A, clock(15.0));
    assert_eq!(progress.unwrap(), FeedProgress::Unchanged);
    assert_eq!(loaded, [HEAD_FILE]);

    // Nach einem Neustart weiß der Kern den Stand nicht mehr. Dann sagt
    // das Manifest, dass nichts Neues da ist; die NOTAMs lädt er nicht.
    let mut restarted = start(&bench);
    assert_eq!(
        status(&mut restarted, clock(0.0)).origin.unwrap().package,
        "2026-12-27.2347"
    );
    let (progress, loaded) = round(&mut restarted, &bench, HEAD_A, clock(0.0));
    assert_eq!(progress.unwrap(), FeedProgress::Unchanged);
    assert_eq!(loaded, [HEAD_FILE, MANIFEST_FILE, SIGNATURE_FILE]);
    assert_eq!(packages(&bench), ["notam-de-2026-12-27.2347"]);
}

#[test]
fn ntm_006_newer_package_replaces_the_older() {
    let bench = bench("neuer");
    publish(&bench, HEAD_A, "2026-12-27.2347", 0, &TEST_KEY);
    publish(&bench, HEAD_B, "2026-12-28.0047", 60, &TEST_KEY);
    let mut core = start(&bench);
    round(&mut core, &bench, HEAD_A, clock(0.0)).0.unwrap();

    let (progress, _) = round(&mut core, &bench, HEAD_B, clock(60.0));
    assert_eq!(
        progress.unwrap(),
        FeedProgress::Installed {
            package: "notam-de-2026-12-28.0047".to_owned()
        }
    );
    assert_eq!(
        status(&mut core, clock(61.0)).origin.unwrap().package,
        "2026-12-28.0047"
    );
    // Das alte Paket ist weg.
    assert_eq!(packages(&bench), ["notam-de-2026-12-28.0047"]);
}

#[test]
fn ntm_006_older_package_is_not_taken() {
    let bench = bench("aelter");
    publish(&bench, HEAD_A, "2026-12-27.2347", 0, &TEST_KEY);
    publish(&bench, HEAD_B, "2026-12-28.0047", 60, &TEST_KEY);
    let mut core = start(&bench);
    round(&mut core, &bench, HEAD_B, clock(0.0)).0.unwrap();

    // Die Ablage zeigt wieder ein älteres, richtig signiertes Paket. Der
    // Kern holt dessen NOTAMs nicht und behält, was er hat.
    let (progress, loaded) = round(&mut core, &bench, HEAD_A, clock(15.0));
    assert_eq!(progress.unwrap(), FeedProgress::Unchanged);
    assert_eq!(loaded, [HEAD_FILE, MANIFEST_FILE, SIGNATURE_FILE]);
    assert_eq!(
        status(&mut core, clock(16.0)).origin.unwrap().package,
        "2026-12-28.0047"
    );
    assert_eq!(packages(&bench), ["notam-de-2026-12-28.0047"]);
}

#[test]
fn ntm_006_foreign_signature_is_rejected() {
    let bench = bench("fremd");
    publish(&bench, HEAD_A, "2026-12-27.2347", 0, &TEST_KEY);
    publish(&bench, HEAD_B, "2026-12-28.0047", 60, &FOREIGN_KEY);
    let mut core = start(&bench);
    round(&mut core, &bench, HEAD_A, clock(0.0)).0.unwrap();

    let (progress, loaded) = round(&mut core, &bench, HEAD_B, clock(15.0));
    assert!(matches!(
        progress,
        Err(CoreError::Package(PackageError::SignatureInvalid))
    ));
    // Ohne gültige Signatur werden die NOTAMs gar nicht erst geladen.
    assert_eq!(loaded, [HEAD_FILE, MANIFEST_FILE, SIGNATURE_FILE]);
    assert_eq!(
        status(&mut core, clock(16.0)).origin.unwrap().package,
        "2026-12-27.2347"
    );
    assert_eq!(packages(&bench), ["notam-de-2026-12-27.2347"]);

    // Der Grund steht im Stand, und der nächste Versuch wartet.
    let feed = core.notam_feed_status(clock(15.0));
    assert_eq!(feed.failures, 1);
    assert_eq!(
        feed.line().as_deref(),
        Some("Holen gescheitert: Datenpaket abgelehnt: Signatur des Pakets ist ungültig")
    );
    // Der Stand der NOTAMs nennt es unter dem, was geladen ist.
    assert_eq!(
        status(&mut core, clock(15.0)).detail_lines().last(),
        feed.line().as_ref()
    );
    let wait = plan(&mut core, &bench, clock(15.0));
    assert!(wait.requests.is_empty());
    assert_eq!(wait.next_check, RETRY_FIRST);
}

#[test]
fn ntm_006_changed_file_is_rejected() {
    let bench = bench("veraendert");
    publish(&bench, HEAD_A, "2026-12-27.2347", 0, &TEST_KEY);
    publish(&bench, HEAD_B, "2026-12-28.0047", 60, &TEST_KEY);
    // Nach dem Signieren ändert jemand ein Zeichen; die Größe bleibt.
    let path = bench.store.join(HEAD_B).join(NOTAM_FILE);
    let changed = std::fs::read_to_string(&path)
        .unwrap()
        .replace("GESPERRT", "GEOEFFNT");
    std::fs::write(&path, changed).unwrap();
    let mut core = start(&bench);
    round(&mut core, &bench, HEAD_A, clock(0.0)).0.unwrap();

    let (progress, loaded) = round(&mut core, &bench, HEAD_B, clock(15.0));
    assert!(
        matches!(
            progress,
            Err(CoreError::Package(PackageError::ChecksumMismatch { .. }))
        ),
        "{progress:?}"
    );
    assert_eq!(loaded.last().map(String::as_str), Some(NOTAM_FILE));
    // In der Paketablage liegt nichts davon; es gilt weiter das alte.
    assert_eq!(packages(&bench), ["notam-de-2026-12-27.2347"]);
    assert_eq!(
        status(&mut core, clock(16.0)).origin.unwrap().package,
        "2026-12-27.2347"
    );
}

#[test]
fn ntm_006_only_a_notam_package_is_taken() {
    let bench = bench("anderes");
    // Richtig signiert, aber Navigationsdaten: Die holt dieser Weg nicht.
    let directory = bench.store.join(HEAD_A);
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join(NAVDATA_FILE), b"keine NOTAMs").unwrap();
    sign(&directory, "2026-12-27.2347", &[NAVDATA_FILE], &TEST_KEY);
    // Und ein Paket, dessen Version als Ordnername nicht taugt.
    let directory = bench.store.join(HEAD_B);
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join(NOTAM_FILE), b"{}").unwrap();
    sign(&directory, "../../anderswo", &[NOTAM_FILE], &TEST_KEY);
    let mut core = start(&bench);

    for (head, minutes) in [(HEAD_A, 0.0), (HEAD_B, 5.0)] {
        let (progress, loaded) = round(&mut core, &bench, head, clock(minutes));
        assert_eq!(progress, Err(CoreError::NotNotams));
        assert_eq!(loaded, [HEAD_FILE, MANIFEST_FILE, SIGNATURE_FILE]);
    }
    assert!(packages(&bench).is_empty());
    assert!(status(&mut core, clock(6.0)).origin.is_none());
}

#[test]
fn ntm_006_unusable_answer_is_rejected() {
    let bench = bench("antwort");
    let mut core = start(&bench);

    let bodies = ["<html>Anmelden</html>", "", "aktuell", "../../etc"];
    for (hour, body) in (0_u32..).zip(bodies) {
        // Jede Runde beginnt nach der Wartezeit der vorigen.
        let at = clock(60.0 * f64::from(hour));
        let head = plan(&mut core, &bench, at);
        assert_eq!(head.requests.len(), 1, "{body:?}");
        std::fs::write(bench.staging.join(HEAD_FILE), body).unwrap();
        assert_eq!(advance(&mut core, &bench, at), Err(CoreError::FeedAnswer));
    }
    assert!(packages(&bench).is_empty());
}

#[test]
fn ntm_006_failures_wait_longer_each_time() {
    let bench = bench("warten");
    publish(&bench, HEAD_A, "2026-12-27.2347", 0, &TEST_KEY);
    let mut core = start(&bench);

    // Keine Verbindung: 1 min, 2 min, 4 min, ... höchstens 30 min.
    let mut now = 0.0;
    let mut waits = Vec::new();
    for _ in 0..7 {
        assert_eq!(plan(&mut core, &bench, clock(now)).requests.len(), 1);
        failed(&mut core, None, None, clock(now));
        let wait = plan(&mut core, &bench, clock(now));
        assert!(wait.requests.is_empty());
        waits.push(wait.next_check.as_secs());
        now += wait.next_check.as_secs_f64() / 60.0;
    }
    assert_eq!(waits, [60, 120, 240, 480, 960, 1800, 1800]);
    assert_eq!(RETRY_MAX.as_secs(), 1800);
    let feed = core.notam_feed_status(clock(now));
    assert_eq!(feed.failures, 7);
    assert_eq!(
        feed.problem.as_deref(),
        Some("Die Ablage ist nicht erreichbar.")
    );
    assert_eq!(feed.checked, None);

    // Ein Erfolg setzt das zurück.
    round(&mut core, &bench, HEAD_A, clock(now)).0.unwrap();
    let feed = core.notam_feed_status(clock(now));
    assert_eq!(feed.failures, 0);
    assert_eq!(feed.problem, None);

    // Lehnt die Ablage den Zugang ab, hilft schnelles Wiederholen nicht.
    now += 15.0;
    assert_eq!(plan(&mut core, &bench, clock(now)).requests.len(), 1);
    failed(&mut core, Some(401), None, clock(now));
    assert_eq!(plan(&mut core, &bench, clock(now)).next_check, REFUSED_WAIT);
    assert_eq!(
        core.notam_feed_status(clock(now)).problem.as_deref(),
        Some("Die Ablage lehnt den Zugang ab (Status 401).")
    );

    // Ein privates Repository, das der Zugang nicht lesen darf, meldet
    // sich als nicht vorhanden; der Satz sagt beides.
    now += 60.0;
    assert_eq!(plan(&mut core, &bench, clock(now)).requests.len(), 1);
    failed(&mut core, Some(404), None, clock(now));
    assert_eq!(
        core.notam_feed_status(clock(now)).problem.as_deref(),
        Some("Die Ablage ist nicht zu finden, oder der Zugang reicht nicht (Status 404).")
    );

    // Nennt die Ablage eine Wartezeit, gilt sie.
    now += 60.0;
    assert_eq!(plan(&mut core, &bench, clock(now)).requests.len(), 1);
    failed(
        &mut core,
        Some(429),
        Some(Duration::from_secs(7200)),
        clock(now),
    );
    assert_eq!(
        plan(&mut core, &bench, clock(now)).next_check,
        Duration::from_secs(7200)
    );
    // Das geladene Paket bleibt bei alldem, was es war.
    assert_eq!(
        status(&mut core, clock(now)).origin.unwrap().package,
        "2026-12-27.2347"
    );
}

#[test]
fn ntm_006_looks_at_once_when_the_app_comes_forward() {
    let bench = bench("vorn");
    publish(&bench, HEAD_A, "2026-12-27.2347", 0, &TEST_KEY);
    let mut core = start(&bench);
    round(&mut core, &bench, HEAD_A, clock(0.0)).0.unwrap();

    // Fünf Minuten später kommt die App wieder nach vorn: Die Frist von
    // einer Viertelstunde gilt dann nicht.
    assert!(plan(&mut core, &bench, clock(5.0)).requests.is_empty());
    let (progress, loaded) = {
        let eager = plan_as(&mut core, &bench, true, clock(5.0));
        assert_eq!(eager.requests.len(), 1);
        std::fs::write(bench.staging.join(HEAD_FILE), HEAD_A).unwrap();
        (advance(&mut core, &bench, clock(5.0)), [HEAD_FILE])
    };
    assert_eq!(progress.unwrap(), FeedProgress::Unchanged);
    assert_eq!(loaded, [HEAD_FILE]);

    // Öfter als einmal in der Minute geht das nicht ...
    let again = plan_as(&mut core, &bench, true, clock(5.5));
    assert!(again.requests.is_empty());
    assert_eq!(again.next_check, CHECK_EVERY - EAGER_GAP / 2);

    // ... und die Wartezeit nach einem Fehlversuch bleibt.
    assert_eq!(plan(&mut core, &bench, clock(20.0)).requests.len(), 1);
    failed(&mut core, Some(403), None, clock(20.0));
    let refused = plan_as(&mut core, &bench, true, clock(30.0));
    assert!(refused.requests.is_empty());
    assert_eq!(refused.next_check, REFUSED_WAIT - Duration::from_secs(600));
}

#[test]
fn ntm_006_nothing_without_a_library() {
    let bench = bench("ohne-ablage");
    let mut core = Core::start_trusting(&bench.library, &[]).unwrap();
    // Ein Kern über einer Paketablage verlangt den Stand ...
    assert_eq!(plan(&mut core, &bench, clock(0.0)).requests.len(), 1);

    // ... einer ohne Paketablage verlangt nichts und legt nichts an.
    let other = bench.staging.with_file_name("arbeit-ohne");
    let mut bare = Core::with_store(
        NavStore::in_memory(&NavData::default()).unwrap(),
        DataStatus {
            region: "DE".to_owned(),
            version: "test".to_owned(),
            created: CalendarDate::new(2026, 12, 27).unwrap(),
            sources: Vec::new(),
        },
    );
    let command = Command::PlanNotamFeed {
        staging: other.clone(),
        eager: true,
        clock: clock(0.0),
    };
    match bare.execute(command).unwrap() {
        Outcome::NotamFeedPlan(plan) => assert!(plan.requests.is_empty()),
        other => panic!("{other:?}"),
    }
    assert!(!other.exists());
    let command = Command::AdvanceNotamFeed {
        staging: other,
        clock: clock(0.0),
    };
    assert_eq!(bare.execute(command), Err(CoreError::NoLibrary));
}
