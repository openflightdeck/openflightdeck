//! Nachweise für M4 am fertigen Programm `ofd`: CLI-001, CLI-002, CLI-003 und
//! CLI-004 in `docs/parity.md`. Dazu für M6, was das Programm vom Planen
//! zeigt: FLT-001 (Navlog), FLT-002 (Nearest), APT-001 (Flugplatzinfos) und
//! PLN-001 (Suche).
//!
//! Das Testpaket entsteht aus dem echten Export von openAIP für DE vom
//! 28.11.2026 (`fixtures/openaip/`, CC BY-NC 4.0) und ist mit einem
//! Testschlüssel aus festen Bytes signiert, der nichts schützt.

// Testcode: `unwrap` und `panic!` sind hier erlaubt (AGENTS.md). Die Ausnahme in
// clippy.toml greift nur in `#[test]`-Funktionen, nicht in deren Helfern.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fmt::Write as _;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::OnceLock;

use flate2::read::GzDecoder;
use ofd_navdata::{
    CalendarDate, Manifest, NavData, NavStore, PackageSource, openaip, public_key, sign_package,
};

const TEST_KEY: [u8; 32] = [23; 32];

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

/// Ein signiertes Navigationsdatenpaket für DE, einmal je Testlauf gebaut.
fn package() -> &'static PathBuf {
    static PACKAGE: OnceLock<PathBuf> = OnceLock::new();
    PACKAGE.get_or_init(|| {
        let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-paket");
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).unwrap();
        let as_of = CalendarDate::new(2026, 11, 28).unwrap();
        let data = NavData {
            airspaces: openaip::airspaces(&export("asp"), as_of).unwrap().records,
            airports: openaip::airports(&export("apt"), as_of).unwrap().records,
            navaids: openaip::navaids(&export("nav"), as_of).unwrap().records,
            reporting_points: openaip::reporting_points(&export("rpp"), as_of)
                .unwrap()
                .records,
            ..NavData::default()
        };
        NavStore::create(&directory.join("navdata.sqlite"), &data).unwrap();
        let manifest = Manifest::describe(
            &directory,
            "DE",
            "2026-11-28.test",
            CalendarDate::new(2026, 11, 29).unwrap(),
            vec![PackageSource {
                name: "openAIP".to_owned(),
                as_of,
                license: "CC BY-NC 4.0".to_owned(),
                attribution: "Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0".to_owned(),
            }],
            &["navdata.sqlite"],
        )
        .unwrap();
        sign_package(&directory, &manifest, &TEST_KEY).unwrap();
        directory
    })
}

fn test_key_hex() -> String {
    let mut hex = String::new();
    for byte in public_key(&TEST_KEY) {
        write!(hex, "{byte:02x}").unwrap();
    }
    hex
}

fn ofd(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ofd"))
        .args(args)
        .output()
        .unwrap()
}

/// `ofd <befehl> --data <testpaket> --also-trust <testschlüssel> <rest>`.
fn ofd_with_data(command: &str, rest: &[&str]) -> Output {
    let key = test_key_hex();
    let mut args = vec![
        command,
        "--data",
        package().to_str().unwrap(),
        "--also-trust",
        &key,
    ];
    args.extend_from_slice(rest);
    ofd(&args)
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// CLI-001: `ofd plan` nennt für Schönhagen–Dresden die Route und jeden
/// Luftraum entlang der Route mit Art, Klasse, Grenzen und Abschnitt.
#[test]
fn cli_001_plan_lists_route_and_airspaces() {
    let output = ofd_with_data("plan", &["EDAZ", "EDDC"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Route EDAZ – EDDC: 68,2 NM (126,2 km)",
        "  1  EDAZ  SCHOENHAGEN  52.20389°N 13.16000°E",
        "       160° rechtweisend, 68,2 NM",
        "  2  EDDC  DRESDEN  51.13420°N 13.76780°E",
        "Lufträume entlang der Route: 17",
        "unabhängig von der Flughöhe",
        "RMZ EDAZ\n    RMZ, Klasse –, GND bis 1000 ft AGL\n    in der Route: Start bis 3,0 (3,0 NM)",
        "DRESDEN\n    TMA, Klasse D, 2500 ft AMSL bis FL075\n    in der Route: 56,5 bis Ziel (11,7 NM)",
        "HOLZDORF A\n    Sonstiger, Klasse E, 1000 ft AGL bis 2500 ft AGL\n    in der Route: 22,2 bis 32,6 (10,4 NM)",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Jeder der 17 Lufträume nennt seine Quelle.
    assert_eq!(
        text.matches("    Quelle: openAIP, Stand 28.11.2026 (")
            .count(),
        17
    );
}

/// CLI-001: Mehrere Legs und ein freier Punkt als Wegpunkt.
#[test]
fn cli_001_plan_with_several_legs_and_a_free_point() {
    let output = ofd_with_data("plan", &["EDAZ", "52.0,12.0", "EDDP"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Route EDAZ – 52.00000°N 12.00000°E – EDDP: 80,3 NM",
        "  2  52.00000°N 12.00000°E\n",
        "  3  EDDP  LEIPZIG/HALLE",
        "Lufträume entlang der Route: 19",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert_eq!(text.matches("° rechtweisend, ").count(), 2);
}

/// CLI-004: Jede Ausgabe mit Daten nennt Paket, Quelle, Datenstand, Lizenz
/// und Namensnennung und sagt, dass sie nicht für die Navigation gedacht ist.
#[test]
fn cli_004_every_output_names_source_and_age_of_data() {
    let footer = "Datenpaket DE 2026-11-28.test, gebaut am 29.11.2026\n  \
                  openAIP, Stand 28.11.2026, Lizenz CC BY-NC 4.0\n  \
                  Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0\n\
                  Entwicklungsstand. Nicht für die Navigation.\n";
    let data = ofd_with_data("data", &[]);
    assert!(data.status.success(), "{}", stderr(&data));
    assert_eq!(stdout(&data), footer);

    let plan = ofd_with_data("plan", &["EDAZ", "EDDC"]);
    assert!(stdout(&plan).ends_with(footer), "{}", stdout(&plan));
}

/// NAV-006 am Programm: Ohne passenden Schlüssel wird das Paket abgelehnt
/// und nichts aus ihm ausgegeben.
#[test]
fn nav_006_untrusted_package_is_rejected() {
    let output = ofd(&[
        "plan",
        "--data",
        package().to_str().unwrap(),
        "EDAZ",
        "EDDC",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).is_empty());
    assert!(
        stderr(&output).contains("Datenpaket abgelehnt: Signatur des Pakets ist ungültig"),
        "{}",
        stderr(&output)
    );

    let missing = ofd(&["plan", "--data", "/gibt/es/nicht", "EDAZ", "EDDC"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(stdout(&missing).is_empty());
}

/// CLI-003: Fehler des Kerns enden mit 1 und Klartext, ein falscher Aufruf
/// mit 2 und der Hilfe. In beiden Fällen steht nichts auf der
/// Standardausgabe.
#[test]
fn cli_003_errors_are_plain_and_distinct() {
    let unknown = ofd_with_data("plan", &["EDAZ", "XXXX"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(stdout(&unknown).is_empty());
    assert!(stderr(&unknown).contains("kein Flugplatz mit der Kennung XXXX in den Daten"));

    let single = ofd_with_data("plan", &["EDAZ"]);
    assert_eq!(single.status.code(), Some(1));
    assert!(stderr(&single).contains("mindestens zwei Wegpunkte"));

    for args in [
        vec!["plan", "EDAZ", "EDDC"],
        vec!["plan", "--data"],
        vec!["plan", "--data", "x", "--unbekannt", "EDAZ", "EDDC"],
        vec!["plan", "--data", "x", "--also-trust", "abc", "EDAZ", "EDDC"],
        vec!["plan", "--data", "x"],
        vec!["plan", "--data", "x", "EDAZ", "Dresden"],
        vec!["data", "--data", "x", "zuviel"],
        vec!["fliegen"],
        vec!["plan", "--data", "x", "--tas", "schnell", "EDAZ", "EDDC"],
        vec!["plan", "--data", "x", "--tas", "5", "EDAZ", "EDDC"],
        vec!["plan", "--data", "x", "--wind", "240/15", "EDAZ", "EDDC"],
        vec![
            "plan", "--data", "x", "--tas", "100", "--wind", "240", "EDAZ", "EDDC",
        ],
        vec![
            "plan", "--data", "x", "--tas", "100", "--wind", "400/15", "EDAZ", "EDDC",
        ],
        vec![
            "plan", "--data", "x", "--tas", "100", "--burn", "0", "EDAZ", "EDDC",
        ],
        vec![
            "plan", "--data", "x", "--tas", "100", "--date", "gestern", "EDAZ", "EDDC",
        ],
        vec!["plan", "--data", "x", "--tas"],
        vec!["search", "--data", "x"],
        vec!["search", "--data", "x", "--tas", "100", "EDAZ"],
        vec!["nearest", "--data", "x"],
        vec!["nearest", "--data", "x", "EDAZ"],
        vec!["nearest", "--data", "x", "52.0,13.0", "53.0,13.0"],
        vec!["airport", "--data", "x"],
        vec!["airport", "--data", "x", "52.0,13.0"],
        vec!["airport", "--data", "x", "Schönhagen"],
    ] {
        let output = ofd(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stdout(&output).is_empty(), "{args:?}");
        assert!(stderr(&output).contains("Befehle:"), "{args:?}");
    }

    // Eine negative Koordinate ist ein Wegpunkt, keine Option.
    let negative = ofd_with_data("plan", &["EDAZ", "-33.5,-70.25"]);
    assert_eq!(negative.status.code(), Some(0), "{}", stderr(&negative));

    let help = ofd(&["help"]);
    assert!(help.status.success());
    assert!(stdout(&help).contains("plan --data <paketordner>"));
}

/// FLT-001 am Programm: Mit Reisegeschwindigkeit, Wind und Verbrauch kommt
/// das Navlog dazu. Die Zahlen sind die der unabhängigen Rechnung in
/// `fixtures/flight/navlog-de.json`, auf ganze Grad, Knoten und Minuten
/// gerundet: Kurs 160,5°, Luvwinkel 8,5°, Steuerkurs 169,0°, 96,2 kt,
/// 42 min 32 s, 14,18 l.
#[test]
fn flt_001_plan_prints_the_navlog() {
    let output = ofd_with_data(
        "plan",
        &[
            "--tas",
            "100",
            "--wind",
            "240/15",
            "--burn",
            "20",
            "--date",
            "2026-11-29",
            "EDAZ",
            "EDDC",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Navlog: TAS 100 kt, Wind 240°/15 kt (rechtweisend), Verbrauch 20,0 l/h",
        "  Leg                        NM  rwK  mwK   Luv rwSK mwSK    GS   Zeit   Liter",
        "  EDAZ – EDDC              68,2  161  155    +8  169  164    96   0:43    14,2",
        "  Summe                    68,2                                   0:43    14,2",
        "Kraftstoff: Route 14,2 l, Reserve für 30 min 10,0 l, zusammen 24,2 l.",
        // Das Übrige steht weiter da.
        "       160° rechtweisend, 68,2 NM",
        "Lufträume entlang der Route: 17",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Großräumige Gebiete stehen hinter den übrigen Lufträumen.
    let wide = text.find("\nGroßräumig:\n").unwrap();
    assert!(text.find("RMZ EDAZ").unwrap() < wide);
    assert!(text[wide..].contains("FIS-Sektor") || text[wide..].contains("FIR"));
    assert!(!text[..wide].contains("    FIR, "));

    // Ohne Wind und Verbrauch: Windstille, kein Kraftstoff, andere Reserve
    // spielt dann keine Rolle.
    let calm = ofd_with_data("plan", &["--tas", "100", "EDAZ", "EDDC"]);
    let text = stdout(&calm);
    assert!(text.contains("Navlog: TAS 100 kt, Windstille\n"), "{text}");
    assert!(
        text.contains(
            "  EDAZ – EDDC              68,2  161  155    +0  161  155   100   0:41       –"
        ),
        "{text}"
    );
    assert!(!text.contains("Kraftstoff:"));

    // Ohne --tas gibt es kein Navlog.
    let plain = ofd_with_data("plan", &["EDAZ", "EDDC"]);
    assert!(!stdout(&plain).contains("Navlog"));

    // Wind, gegen den es nicht geht: Die Route steht da, das Navlog nicht.
    let storm = ofd_with_data("plan", &["--tas", "60", "--wind", "250/70", "EDAZ", "EDDC"]);
    assert!(storm.status.success());
    let text = stdout(&storm);
    assert!(
        text.contains(
            "Kein Navlog: Leg 1: Der Seitenwind ist stärker als die Reisegeschwindigkeit"
        ),
        "{text}"
    );
    assert!(text.contains("Lufträume entlang der Route: 17"));
}

/// PLN-001, FLT-002 und APT-001 am Programm: Suche, nächste Flugplätze und
/// die Auskunft zu einem Flugplatz, jede mit Quelle und Datenstand.
#[test]
fn pln_001_search_nearest_and_airport() {
    let footer = "Entwicklungsstand. Nicht für die Navigation.\n";

    let found = ofd_with_data("search", &["eddb"]);
    assert!(found.status.success(), "{}", stderr(&found));
    let text = stdout(&found);
    assert!(
        text.starts_with(
            "Treffer: 3\n\
             EDDB  BERLIN-BRANDENBURG · Internationaler Flughafen  52.35228°N 13.49726°E\n    \
             Quelle: openAIP, Stand 28.11.2026 (62614a43cb27f425094443a9)\n\
             EDDB MIKE  Pflichtmeldepunkt · EDDB BERLIN-BRANDENBURG  "
        ),
        "{text}"
    );
    assert!(text.ends_with(footer));
    // Mehrere Wörter sind eine Suche.
    let narrowed = ofd_with_data("search", &["dresden", "tango"]);
    assert!(stdout(&narrowed).starts_with("Treffer: 1\nEDDC TANGO  "));
    let nothing = ofd_with_data("search", &["xyzzy"]);
    assert!(nothing.status.success());
    assert!(stdout(&nothing).starts_with("Treffer: 0\n"));

    let near = ofd_with_data("nearest", &["52.41,12.56"]);
    assert!(near.status.success(), "{}", stderr(&near));
    let text = stdout(&near);
    assert!(
        text.starts_with(
            "Nächste Flugplätze zu 52.41000°N 12.56000°E:\n\
             Ohne geschlossene Plätze, Hubschrauberlandeplätze und Wasserflugplätze. \
             Peilung rechtweisend.\n   \
             2,0 NM  037°  EDBE BRANDENBURG-MUEHLENFELD, Flugplatz, 730 m Gras\n"
        ),
        "{text}"
    );
    assert_eq!(text.matches(" NM  ").count(), 15);
    assert!(text.ends_with(footer));

    let field = ofd_with_data("airport", &["edaz"]);
    assert!(field.status.success(), "{}", stderr(&field));
    let text = stdout(&field);
    for expected in [
        "EDAZ  SCHOENHAGEN\nFlugplatz mit IFR-Verfahren, Platzhöhe 135 ft (41 m)\n",
        "Pisten: 2\n  07   072° rechtweisend, 1510 × 23 m, Asphalt\n  25   252° rechtweisend, 1510 × 23 m, Asphalt\n",
        "Frequenzen: 2\n  131.155 MHz  Info  SCHÖNHAGEN INFORMATION  (Hauptfrequenz)\n  118.490 MHz  ATIS  SCHÖNHAGEN ATIS\n",
        "Platzrunde: nicht in den Daten.",
        "Quelle: openAIP, Stand 28.11.2026 (62614aa95e9ded5710445641)\n",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert!(text.ends_with(footer));
    let unknown = ofd_with_data("airport", &["EDZZ"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(stderr(&unknown).contains("kein Flugplatz mit der Kennung EDZZ"));
}

/// PLN-005: Mit `--altitude` ordnet `ofd plan` die Lufträume danach, ob die
/// geplante Flughöhe sie berührt; ohne die Option bleibt die Ausgabe, wie
/// sie war.
#[test]
fn pln_005_plan_sorts_airspaces_by_altitude() {
    let output = ofd_with_data("plan", &["--altitude", "3000", "EDAZ", "EDDC"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Geplante Flughöhe 3000 ft über dem Meer, ohne QNH: Grenzen als Flugfläche gelten \
         für jedes QNH von 950 bis 1050 hPa.",
        "In Reiseflughöhe durchflogen: 2",
        "Im Steig- oder Sinkflug möglich: 1",
        // Ohne Geländepaket bleiben die sechs Lufträume mit einer Grenze
        // über Grund offen.
        "Nicht sicher zu sagen: 6",
        "Darüber oder darunter, nicht berührt: 4",
        "    Untergrenze 500 ft über der Flughöhe",
        "Großräumig:",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert!(!text.contains("unabhängig von der Flughöhe"));
    // Die Kontrollzone am Ziel steht unter dem Sinkflug, der Luftraum D
    // darüber unter „durchflogen“.
    let position = |needle: &str| {
        text.find(needle)
            .unwrap_or_else(|| panic!("„{needle}“ fehlt"))
    };
    assert!(
        position("In Reiseflughöhe durchflogen")
            < position("TMA, Klasse D, 2500 ft AMSL bis FL075")
    );
    assert!(
        position("TMA, Klasse D, 2500 ft AMSL bis FL075")
            < position("Im Steig- oder Sinkflug möglich")
    );
    assert!(position("Im Steig- oder Sinkflug möglich") < position("CTR DRESDEN"));
    assert!(position("CTR DRESDEN") < position("Nicht sicher zu sagen"));
    // Ohne Geländepaket bleiben Grenzen über Grund offen, und das steht da.
    assert!(text.contains("    Geländehöhe für die Grenze über Grund fehlt"));
    assert!(!text.contains("Gelände im Streifen"));

    // Mit QNH steht es in der Ausgabe, und die TMZ ab FL75 liegt genau
    // 4500 ft höher.
    let output = ofd_with_data(
        "plan",
        &["--altitude", "3000", "--qnh", "1013.25", "EDAZ", "EDDC"],
    );
    let text = stdout(&output);
    assert!(text.contains("Geplante Flughöhe 3000 ft über dem Meer, QNH 1013 hPa."));
    assert!(text.contains("    Untergrenze 4500 ft über der Flughöhe"));

    // Falsche Aufrufe.
    for arguments in [
        &["--qnh", "1013", "EDAZ", "EDDC"][..],
        &["--altitude", "hoch", "EDAZ", "EDDC"],
        &["--altitude", "3000", "--qnh", "29.92", "EDAZ", "EDDC"],
    ] {
        let output = ofd_with_data("plan", arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
    }
}

/// CLI-006: `ofd replay` spielt einen simulierten Flug aus `fixtures/` durch
/// die Commands des Kerns und nennt jede Warnung mit ihrem Zeitpunkt.
#[test]
fn cli_006_replay_prints_every_warning() {
    let flights =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/alerts/flights-de.json");
    let flights = flights.to_str().unwrap();

    // Der erste Flug: von Westen in die Kontrollzone Leipzig.
    let output = ofd_with_data("replay", &["--flight", "1", flights]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Von Westen in die Kontrollzone Leipzig, 2000 ft",
        "  100 kt über Grund, ohne QNH, Dauer 15:46",
        "  05:40  Hinweis   CTR LEIPZIG: Einflug in 2:59 · 5,0 NM (Klasse D · GND bis 2500 ft AMSL)",
        "                   rufen: LEIPZIG TOWER SOUTH 121.105 MHz (EDDP)",
        "  06:40  Vorsicht  CTR LEIPZIG: Einflug in 1:59 · 3,3 NM",
        "  07:40  Warnung   CTR LEIPZIG: Einflug in 0:59 · 1,7 NM",
        "Warntöne: 1",
        // Jede Ausgabe nennt ihre Daten.
        "Datenpaket DE 2026-11-28.test",
        "openAIP, Stand 28.11.2026",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Genau diese drei Zeilen: Die Lufträume D darüber bleiben still.
    let lines = text
        .lines()
        .filter(|line| {
            line.contains("Hinweis") || line.contains("Vorsicht") || line.contains("Warnung ")
        })
        .count();
    assert_eq!(lines, 3, "{text}");

    // Der vierte Flug führt 3 km an der Zone vorbei: keine einzige Warnung.
    let output = ofd_with_data("replay", &["--flight", "4", flights]);
    let text = stdout(&output);
    assert!(text.contains("Nördlich an der Kontrollzone Leipzig vorbei"));
    assert!(text.contains("Warntöne: 0"));
    assert!(!text.contains("LEIPZIG:"), "{text}");

    // Ohne `--flight` alle Flüge der Datei hintereinander. Hier eine kleine
    // Datei mit zwei kurzen Flügen auf die Zone zu; die zwölf Flüge aus
    // `fixtures/` prüft der Test im Kern.
    let short = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("zwei-fluege.json");
    std::fs::write(
        &short,
        r#"{"flights": [
            {"name": "Erster", "ground_speed_kt": 100, "qnh_hpa": null,
             "points": [{"lat": 51.42, "lon": 11.93, "altitude_ft": 2000},
                        {"lat": 51.42, "lon": 11.97, "altitude_ft": 2000}]},
            {"name": "Zweiter", "ground_speed_kt": 100, "qnh_hpa": 1003,
             "points": [{"lat": 51.42, "lon": 11.93, "altitude_ft": 2000},
                        {"lat": 51.42, "lon": 11.97, "altitude_ft": 2000}]}
        ]}"#,
    )
    .unwrap();
    let output = ofd_with_data("replay", &[short.to_str().unwrap()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.contains("Erster\n  100 kt über Grund, ohne QNH, Dauer 00:54"));
    assert!(text.contains("Zweiter\n  100 kt über Grund, QNH 1003 hPa, Dauer 00:54"));
    // Beide Flüge beginnen 73 s vor der Grenze: Vorsicht, dann die Warnung,
    // und der zweite Flug erbt nichts vom ersten.
    assert_eq!(text.matches("  00:00  Vorsicht  CTR LEIPZIG").count(), 2);
    assert_eq!(text.matches("Warnung   CTR LEIPZIG").count(), 2);
    assert_eq!(text.matches("Warntöne: 1").count(), 2);

    // Fehler in Klartext.
    let output = ofd_with_data("replay", &["--flight", "99", flights]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("die Datei hat 12 Flüge"));
    let output = ofd_with_data("replay", &["gibt-es-nicht.json"]);
    assert_eq!(output.status.code(), Some(1));
    let output = ofd_with_data("replay", &[]);
    assert_eq!(output.status.code(), Some(2));
}

/// PHASE-007: `ofd plan` nennt zu einem Luftraum die Frequenz mit Rufnamen,
/// wenn die Quelle eine am Luftraum führt.
#[test]
fn phase_007_plan_names_airspace_frequencies() {
    let output = ofd_with_data("plan", &["EDAZ", "EDDC"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    // Die TMZ Dresden und die RMZ Schönhagen, je mit ihrer Zeile.
    let after = |name: &str, line: &str| {
        let start = text
            .find(&format!("\n{name}\n"))
            .unwrap_or_else(|| panic!("{name} fehlt in:\n{text}"));
        let block: String = text[start + 1..]
            .lines()
            .take(5)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(block.contains(line), "„{line}“ fehlt bei {name}:\n{block}");
    };
    after("TMZ-EDDC", "    Frequenz: MUENCHEN RADAR 125,875");
    after("RMZ EDAZ", "    Frequenz: SCHOENHAGEN INFORMATION 131,155");
    after("FIS LANGEN", "    Frequenz: LANGEN INFORMATION 132,650");
    // Die Kontrollzone Dresden trägt in der Quelle keine Frequenz.
    let start = text.find("\nCTR DRESDEN\n").unwrap();
    let block: String = text[start + 1..]
        .lines()
        .take(4)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!block.contains("Frequenz:"), "{block}");
}

/// CLI-007: `ofd fly` simuliert einen ganzen Flug durch die Commands des
/// Kerns und nennt jeden Wechsel des Bereichs, Abheben und Aufsetzen, die
/// Zeile „Nächste Zone“ und am Ende die Zeiten des Flugs.
#[test]
fn cli_007_fly_prints_phases_zones_and_flight_times() {
    // Ohne Wegpunkte: die Platzrunden in Schönhagen.
    let output = ofd_with_data("fly", &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Simulierte Platzrunden in Schönhagen (EDAZ) mit Touch-and-go",
        "  00:00  Bereich   Planung",
        "  00:00  Zone      In RMZ EDAZ · SCHOENHAGEN INFORMATION 131,155",
        // Zehn Sekunden Stand, dann fünf Sekunden schneller als 10 kt.
        "  00:19  Bereich   Flug",
        "Abheben   erkannt",
        "Zone      CTR BERLIN in 4 min · TOWER-SOUTH 118,805",
        "Aufsetzen erkannt",
        "Angebot   Flug beenden",
        "Bereich   Nachbereitung",
        "Flug beendet (Simulation)",
        "  Blockzeit  14:09",
        // Ohne Geländepaket entscheidet nur die Geschwindigkeit: Das
        // Touch-and-go ist so nicht zu erkennen. Mit Gelände prüft es der
        // Test im Kern.
        "  Landungen  1",
        "NM in der Luft",
        "  Gerechnet aus den Positionen, nicht gemessen.",
        // Jede Ausgabe nennt ihre Daten.
        "Datenpaket DE 2026-11-28.test",
        "openAIP, Stand 28.11.2026",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Der Bereich wechselt genau dreimal: Planung, Flug, Nachbereitung.
    assert_eq!(text.matches("  Bereich   ").count(), 3, "{text}");
    // Angeboten wird „Flug beenden“ zwei Minuten nach dem Stillstand.
    let offer = text.lines().find(|line| line.contains("Angebot")).unwrap();
    assert!(offer.starts_with("  16:2"), "{offer}");

    // Mit Wegpunkten: von Schönhagen nach Dresden in 3500 ft mit 110 kt.
    let output = ofd_with_data(
        "fly",
        &["--altitude", "3500", "--tas", "110", "EDAZ", "EDDC"],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Simulierter Flug entlang der Route",
        "Zone      Luftraum D DRESDEN in 9 min · MUENCHEN RADAR 125,875",
        "Zone      In CTR DRESDEN · DRESDEN TOWER 122,930",
        "Warnung   CTR DRESDEN",
        "Aufsetzen erkannt",
        "  Landungen  1",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }

    // Ein einzelner Wegpunkt ist ein falscher Aufruf.
    let output = ofd_with_data("fly", &["EDAZ"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("fly braucht mindestens zwei Wegpunkte oder keinen"));
    // Eine Route, die für Start und Landung zu kurz ist, lehnt der Kern ab.
    let output = ofd_with_data("fly", &["52.2036,13.1586", "52.2040,13.1600"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("zu kurz"), "{}", stderr(&output));
}

/// FUEL-001, PLN-007 und PLN-008 am Programm: Mit den Angaben zum Flugzeug
/// und zum Flug nennt `ofd plan` das Urteil zum Kraftstoff, die Ankunft
/// gegen das Tageslicht und die Frequenzen in Flugreihenfolge.
#[test]
fn fuel_001_plan_prints_fuel_daylight_and_frequencies() {
    let flight = [
        "--tas",
        "100",
        "--burn",
        "20",
        "--tank",
        "100",
        "--departure",
        "2026-12-05T13:30Z",
    ];
    let with = |more: &[&str]| {
        let mut arguments: Vec<&str> = flight.to_vec();
        arguments.extend_from_slice(more);
        arguments.extend_from_slice(&["EDAZ", "EDDC"]);
        ofd_with_data("plan", &arguments)
    };
    let output = with(&[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        // Ohne Angabe gilt der volle Tank, und das steht da.
        "An Bord 100,0 l (voller Tank angenommen, nichts angegeben): Reserve eingehalten.",
        "Rest bei der Landung 86,4 l, das sind 4:19 h im Reiseflug. Gerechnet, nicht gemessen.",
        "Rest an den Wegpunkten: EDAZ 100,0 l, EDDC 86,4 l.",
        // 68,2 NM mit 100 kt sind 41 Minuten; Sonnenuntergang in Dresden am
        // 5.12.2026 um 14:59 UTC.
        "Abflug 13:30 UTC. Ankunft 14:10 UTC, 48 min vor Sonnenuntergang am Ziel um 14:59 UTC.",
        "Ende der bürgerlichen Dämmerung am Ziel 15:38 UTC.",
        "Frequenzen in Flugreihenfolge:",
        "    0,0 NM  Start EDAZ SCHOENHAGEN: SCHÖNHAGEN INFORMATION 131,155; openAIP, Stand 28.11.2026",
        "   64,7 NM  Zone  CTR DRESDEN: DRESDEN TOWER 122,930 (vom Flugplatz EDDC); openAIP",
        "   68,2 NM  Ziel  EDDC DRESDEN: DRESDEN TOWER 122,930; openAIP, Stand 28.11.2026",
        "Zone  Luftraum C BERLIN: Frequenz nicht in den Daten",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Start vor den Zonen, Ziel am Ende.
    let list = &text[text.find("Frequenzen in Flugreihenfolge:").unwrap()..];
    assert!(list.find("Start EDAZ").unwrap() < list.find("FIS   FIS LANGEN").unwrap());
    assert!(list.find("Zone  CTR DRESDEN").unwrap() < list.find("Ziel  EDDC").unwrap());

    // Mit Angabe: Die Reserve wird unterschritten, oder der Kraftstoff ist
    // nicht ausreichend.
    let tight = stdout(&with(&["--fuel", "20"]));
    assert!(
        tight.contains("An Bord 20,0 l: Reserve unterschritten (3,6 l davon gebraucht)."),
        "{tight}"
    );
    let short = stdout(&with(&["--fuel", "10"]));
    assert!(
        short.contains(
            "An Bord 10,0 l: Kraftstoff nicht ausreichend. Bis zum Ziel fehlen 3,6 l, mit \
             Reserve 13,6 l."
        ),
        "{short}"
    );
    assert!(short.contains("EDDC leer, es fehlen 3,6 l"), "{short}");
    // Mehr an Bord, als der Tank fasst, lehnt der Kern ab.
    let too_much = with(&["--fuel", "101"]);
    assert_eq!(too_much.status.code(), Some(1));
    assert!(
        stderr(&too_much).contains("mehr, als der Tank"),
        "{}",
        stderr(&too_much)
    );

    // Ankunft nach Sonnenuntergang ist ein Hinweis.
    let late = ofd_with_data(
        "plan",
        &[
            "--tas",
            "100",
            "--departure",
            "2026-12-05T14:30Z",
            "EDAZ",
            "EDDC",
        ],
    );
    let text = stdout(&late);
    assert!(
        text.contains("Hinweis: Ankunft 11 min nach Sonnenuntergang am Ziel um 14:59 UTC"),
        "{text}"
    );
    // Ohne Verbrauch und ohne Abflugzeit steht davon nichts da.
    let plain = stdout(&ofd_with_data("plan", &["--tas", "100", "EDAZ", "EDDC"]));
    assert!(!plain.contains("An Bord") && !plain.contains("Abflug"));
    // Falsche Angaben sind ein falscher Aufruf.
    for arguments in [
        vec!["plan", "--data", "x", "--fuel", "40", "EDAZ", "EDDC"],
        vec![
            "plan",
            "--data",
            "x",
            "--tas",
            "100",
            "--departure",
            "morgen",
            "EDAZ",
            "EDDC",
        ],
        vec![
            "plan", "--data", "x", "--tas", "100", "--unit", "mph", "EDAZ", "EDDC",
        ],
        vec!["plan", "--data", "x", "--tas", "5", "EDAZ", "EDDC"],
    ] {
        let output = ofd(&arguments);
        assert_eq!(output.status.code(), Some(2), "{arguments:?}");
    }
}

/// ACFT-005 am Programm: Mit km/h als Einheit des Flugzeugs stehen die
/// Geschwindigkeiten in km/h da; Zeit und Kraftstoff sind dieselben wie mit
/// derselben Geschwindigkeit in Knoten.
#[test]
fn acft_005_plan_speaks_the_unit_of_the_aircraft() {
    let knots = stdout(&ofd_with_data(
        "plan",
        &["--tas", "100", "--burn", "20", "EDAZ", "EDDC"],
    ));
    let kmh = stdout(&ofd_with_data(
        "plan",
        &[
            "--tas", "185.2", "--unit", "kmh", "--burn", "20", "EDAZ", "EDDC",
        ],
    ));
    assert!(knots.contains("Navlog: TAS 100 kt, Windstille, Verbrauch 20,0 l/h"));
    assert!(
        kmh.contains("Navlog: TAS 185 km/h, Windstille, Verbrauch 20,0 l/h"),
        "{kmh}"
    );
    assert!(knots.contains(
        "  Leg                        NM  rwK  mwK   Luv rwSK mwSK    GS   Zeit   Liter"
    ));
    assert!(
        kmh.contains(
            "  Leg                        NM  rwK  mwK   Luv rwSK mwSK  km/h   Zeit   Liter"
        ),
        "{kmh}"
    );
    assert!(knots.contains(
        "  EDAZ – EDDC              68,2  161  155    +0  161  155   100   0:41    13,6"
    ));
    assert!(
        kmh.contains(
            "  EDAZ – EDDC              68,2  161  155    +0  161  155   185   0:41    13,6"
        ),
        "{kmh}"
    );
}

/// BRF-001 am Programm: `ofd brief` nennt die fünf Zeilen mit Zustand und
/// Grund und kein Gesamturteil.
#[test]
fn brf_001_brief_prints_the_list_without_a_verdict() {
    let output = ofd_with_data(
        "brief",
        &[
            "--tas",
            "100",
            "--burn",
            "20",
            "--tank",
            "100",
            "--fuel",
            "60",
            "--departure",
            "2026-12-05T14:30Z",
            "--altitude",
            "3500",
            "EDAZ",
            "EDDC",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Briefing EDAZ – EDDC: 68,2 NM",
        "  Daten aktuell            ",
        "  Abstand zum Gelände      nicht geprüft  Kein Geländepaket geladen",
        "  Lufträume mit Freigabe   Hinweis        5 Lufträume mit Freigabe oder Auflage in der geplanten Höhe",
        "  Kraftstoff               in Ordnung     Reserve eingehalten: Rest bei der Landung 46 l (2:19 h)",
        "  Tageslicht               Hinweis        Ankunft 11 min nach Sonnenuntergang am Ziel um 14:59 UTC",
        "Die Liste nennt, was der Kern geprüft hat, und kein Gesamturteil.",
        // Quelle und Datenstand stehen wie unter jeder Ausgabe.
        "openAIP, Stand 28.11.2026",
        "Entwicklungsstand. Nicht für die Navigation.",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Ohne Angaben ist außer den Daten nichts geprüft, und nichts ist „in
    // Ordnung“, was nicht geprüft wurde.
    let bare = stdout(&ofd_with_data("brief", &["EDAZ", "EDDC"]));
    // (Die Zeile zu den Daten hängt vom heutigen Datum ab und zählt hier
    // nicht mit.)
    let rows: Vec<&str> = bare
        .lines()
        .filter(|line| line.starts_with("  ") && !line.starts_with("  Daten aktuell"))
        .take(4)
        .collect();
    assert_eq!(rows.len(), 4, "{bare}");
    for row in rows {
        assert!(row.contains("nicht geprüft"), "{row}");
        assert!(!row.contains("in Ordnung"), "{row}");
    }
    let usage = ofd(&["brief", "--data", "x"]);
    assert_eq!(usage.status.code(), Some(2));
}

fn fixture(path: &str) -> String {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(path)
        .to_str()
        .unwrap()
        .to_owned()
}

/// `ofd wx` mit den Meldungen von aviationweather.gov vom 01.12.2026, 07:05
/// UTC abgerufen (`fixtures/wx/aviationweather-2026-12-01`).
fn ofd_wx(at: &str, rest: &[&str]) -> Output {
    let metar = fixture("wx/aviationweather-2026-12-01/metar.txt");
    let taf = fixture("wx/aviationweather-2026-12-01/taf.txt");
    let mut args = vec!["--metar", &metar, "--taf", &taf, "--at", at];
    args.extend_from_slice(rest);
    ofd_with_data("wx", &args)
}

const WEATHER_FOOTER: &str = "Wetter: Quelle aviationweather.gov (NOAA/NWS)\n  \
     METAR: 68 im Bestand, Abruf 01.12.2026 07:05 UTC\n  \
     TAF: 55 im Bestand, Abruf 01.12.2026 07:05 UTC\n\
     Ersetzt keine Flugwetterberatung.\n\n\
     Datenpaket DE 2026-11-28.test, gebaut am 29.11.2026\n";

/// CLI-008: `ofd wx` liest die Meldungen und nennt je Station Flugkategorie
/// und Alter; eine alte Meldung heißt veraltet. Darunter stehen die Quelle
/// des Wetters und die der Navigationsdaten.
#[test]
fn cli_008_wx_lists_reports_with_category_and_age() {
    let output = ofd_wx("2026-12-01T07:05Z", &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Wetter am 01.12.2026 07:05 UTC\n",
        // 27 Stationen der Abfrage liegen in den Nachbarländern; das
        // Testpaket kennt nur Plätze in Deutschland.
        "  METAR: 68 Meldungen gelesen, 0 nicht lesbar, 27 von Stationen, die das Datenpaket \
         nicht als Flugplatz kennt\n",
        "  TAF: 55 Vorhersagen gelesen, 0 nicht lesbar, 20 von Stationen",
        "METAR: 68. Flugkategorie nach FAA aus Sicht und Hauptwolkenuntergrenze.\n",
        "  EDDB  VFR               15 min alt\n        \
         METAR EDDB 010650Z AUTO 17007KT CAVOK M01/M02 Q1030 NOSIG\n",
        "  EDHL  MVFR              15 min alt\n",
        "  EDDK  IFR               15 min alt\n        \
         METAR EDDK 010650Z AUTO 12009KT 090V150 9999 OVC006 01/M00 Q1028 NOSIG\n",
        "  EDAH  LIFR              15 min alt\n        \
         METAR EDAH 010650Z AUTO 19009KT 6000 // OVC003/// 00/M00 Q1029\n",
        WEATHER_FOOTER,
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert!(text.ends_with("Entwicklungsstand. Nicht für die Navigation.\n"));

    // Dieselben Meldungen gut anderthalb Stunden später: 100 Minuten alt.
    let later = ofd_wx("2026-12-01T08:30Z", &[]);
    assert!(later.status.success(), "{}", stderr(&later));
    let text = stdout(&later);
    assert!(
        text.contains("  EDDB  VFR               1 h 40 min alt, veraltet\n"),
        "{text}"
    );
    assert!(!text.contains("15 min alt"), "{text}");
}

/// CLI-008: Mit Kennung nennt `ofd wx` das METAR im Wortlaut und gelesen,
/// den Wind auf den Pisten und den TAF mit der Vorhersage; für einen Platz
/// ohne eigene Meldung die der nächsten Station mit Entfernung.
///
/// Von Hand gerechnet: Wind aus 170° mit 7 kt auf der Piste 06 in Berlin
/// (064° rechtweisend) sind 7 · cos 106° = −1,9 kt längs (Rückenwind) und
/// 7 · sin 106° = 6,7 kt von rechts. Schönhagen liegt 15,3 NM von EDDB.
#[test]
fn cli_008_wx_describes_airports() {
    let output = ofd_wx("2026-12-01T07:05Z", &["EDDB", "EDAZ"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "EDDB  BERLIN-BRANDENBURG\n  \
         METAR EDDB, beobachtet 01.12.2026 06:50 UTC, 15 min alt\n    \
         METAR EDDB 010650Z AUTO 17007KT CAVOK M01/M02 Q1030 NOSIG\n    \
         Flugkategorie: VFR\n    \
         Wind: aus 170° mit 7 kt\n",
        "    Temperatur: −1 °C, Taupunkt −2 °C\n    QNH: 1030 hPa\n",
        "  Wind auf den Pisten\n    \
         06R  064° rechtweisend: Rückenwind 2 kt, Seitenwind 7 kt von rechts\n    \
         24L  244° rechtweisend: Gegenwind 2 kt, Seitenwind 7 kt von links\n",
        "  TAF EDDB, ausgegeben 01.12.2026 05:00 UTC, gültig 01.12.2026 06:00 UTC bis \
         02.12.2026 06:00 UTC\n    \
         TAF EDDB 010500Z 0106/0206 17007KT 9999 FEW030 TEMPO 0203/0206 BKN003\n    \
         Vorhersage für jetzt (01.12.2026 07:05 UTC): schlechteste Flugkategorie VFR\n      \
         vorherrschend: VFR\n",
        "        Wolken: FEW in 3000 ft\n",
        "EDAZ  SCHOENHAGEN\n  \
         METAR EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt, beobachtet 01.12.2026 06:50 UTC, \
         15 min alt\n",
        "    07   072° rechtweisend: Rückenwind 1 kt, Seitenwind 7 kt von rechts\n",
        "  TAF EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt, ausgegeben 01.12.2026 05:00 UTC",
        WEATHER_FOOTER,
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Um 07:05 gilt die Abweichung ab 03:00 des Folgetags noch nicht.
    assert!(!text.contains("zeitweise"), "{text}");

    // Hamburg am Folgetag um 04:48 UTC: Die Meldung ist veraltet, es gibt
    // keinen Pistenwind mehr, und die Vorhersage nennt, was sich einstellt
    // und was zeitweise dazukommt.
    let later = ofd_wx("2026-12-02T04:48Z", &["EDDH"]);
    assert!(later.status.success(), "{}", stderr(&later));
    let text = stdout(&later);
    for expected in [
        "  METAR EDDH, beobachtet 01.12.2026 06:50 UTC, 21 h 58 min alt, veraltet\n",
        "    Vorhersage für jetzt (02.12.2026 04:48 UTC): schlechteste Flugkategorie IFR\n      \
         vorherrschend: VFR\n",
        "      stellt sich ein: MVFR\n",
        "        Wolken: BKN in 1200 ft\n",
        "      mit 30 % zeitweise: IFR\n",
        "        Sicht: 4000 m\n        Wetter: Regen\n",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert!(!text.contains("Wind auf den Pisten"), "{text}");

    // Sylt hat ein METAR, aber im Umkreis keinen TAF.
    let sylt = ofd_wx("2026-12-01T07:05Z", &["EDXW"]);
    assert!(
        stdout(&sylt)
            .contains("  Kein TAF: keine Station im Umkreis von 50 NM hat eine Vorhersage.\n"),
        "{}",
        stdout(&sylt)
    );
}

/// CLI-008: `ofd traffic` spielt einen Mitschnitt nach und nennt den
/// Empfänger und die Ziele mit Entfernung, Peilung und relativer Höhe. Die
/// Werte sind die aus `fixtures/traffic/*.expected.json`, unabhängig vom
/// Kern gerechnet: bei GDL90 nach 14,5 s etwa DLH4AB in 3287 m (1,8 NM) und
/// 36,1°, 800 ft höher und sinkend; bei FLARM nach 9,5 s DD8F12 in 943 m
/// (0,5 NM) und 122,0°, 394 ft tiefer, mit Warnstufe 2.
#[test]
fn cli_008_traffic_replays_a_capture() {
    let capture = fixture("traffic/gdl90-nachgestellt.capture");
    let output = ofd(&["traffic", &capture]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "126 von 126 Zeilen gespielt, Stand nach 14,0 s\n",
        "Empfänger: Nachgestellt, verbunden, hat eine eigene Position\n  \
         Meldungen gelesen: 126, abgelehnt: 0\n  \
         Eigene Position auf der Karte: vom Empfänger\n",
        "Ziele: 4, das nächste zuerst.",
        "  FOLLOWME        0,4 NM in 270°  −2400 ft, 0 kt, am Boden, Fahrzeug am Boden, GDL90",
        "  DEXYZ           1,0 NM in 180°  −200 ft, Kurs 090°, 100 kt, leichtes Flugzeug, GDL90",
        "  DLH4AB          1,8 NM in 036°  +800 ft ↓, Kurs 225°, 250 kt, großes Flugzeug, GDL90",
        "  4B1A2C        Lage unbekannt  +1500 ft, leichtes Flugzeug, GDL90",
        "Höchste Warnstufe des Empfängers: keine\n",
        "Der Kern rechnet keine eigene Kollisionswarnung, zeichnet Verkehr nicht auf und gibt \
         ihn nicht weiter.\n",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // DMXYZ sendet nach Sekunde 3 nicht mehr und ist nach 14 s verschwunden.
    assert!(!text.contains("DMXYZ"), "{text}");
    let early = ofd(&["traffic", "--until", "2.5", &capture]);
    assert!(
        stdout(&early).contains("  DMXYZ           5,1 NM in 270°  −1000 ft ↑, Kurs 000°, 90 kt"),
        "{}",
        stdout(&early)
    );

    let capture = fixture("traffic/flarm-nachgestellt.capture");
    let output = ofd(&["traffic", "--until", "9.5", &capture]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "82 von 122 Zeilen gespielt, Stand nach 9,5 s\n",
        // FLARM nennt die Genauigkeit seiner Position nicht; sie wird nicht
        // zur eigenen Position der Karte (TRF-006).
        "Empfänger: ohne Namen, verbunden, hat eine eigene Position\n  \
         Meldungen gelesen: 82, abgelehnt: 0\n  \
         Eigene Position auf der Karte: nicht vom Empfänger\n",
        // Ein Ziel mit NoTrack steht ohne Kennung da.
        "  ohne Kennung    0,2 NM in 045°  +100 ft, Kurs 180°, 49 kt, Segelflugzeug oder \
         Motorsegler, FLARM, will nicht verfolgt werden, vor 0,5 s\n",
        "  DD8F12          0,5 NM in 122°  −400 ft, Kurs 090°, 58 kt, Segelflugzeug oder \
         Motorsegler, FLARM, Warnstufe 2, vor 0,5 s\n",
        "  3D5678          1,3 NM in 307°  +300 ft ↑, Kurs 270°, 107 kt",
        "  4B1A2C          1,3 NM, Richtung unbekannt  +1000 ft, FLARM, vor 0,5 s\n",
        "  DDB222          1,6 NM in 182°  −1300 ft ↓, Kurs 045°, 39 kt, Gleitschirm, FLARM, \
         vor 8,5 s\n",
        "Höchste Warnstufe des Empfängers: 2\n",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Die Kennung des Ziels mit NoTrack steht nirgends in der Ausgabe.
    assert!(!text.contains("DDA111"), "{text}");
}

/// CLI-008: Falsche Aufrufe von `wx` und `traffic` enden mit 2 und der
/// Hilfe, unlesbare Dateien mit 1 und Klartext.
#[test]
fn cli_008_wx_and_traffic_errors_are_plain() {
    let metar = fixture("wx/aviationweather-2026-12-01/metar.txt");
    let capture = fixture("traffic/gdl90-nachgestellt.capture");
    for args in [
        vec!["wx", "--data", "x"],
        vec!["wx", "--data", "x", "--taf", "x"],
        vec!["wx", "--data", "x", "--metar", &metar, "--at", "morgen"],
        vec!["wx", "--data", "x", "--metar", &metar, "52.0,13.0"],
        vec!["wx", "--metar", &metar],
        vec!["traffic"],
        vec!["traffic", &capture, &capture],
        vec!["traffic", "--data", "x", &capture],
        vec!["traffic", "--until", "bald", &capture],
    ] {
        let output = ofd(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stdout(&output).is_empty(), "{args:?}");
        assert!(stderr(&output).contains("Befehle:"), "{args:?}");
    }

    let missing = ofd(&["traffic", "/gibt/es/nicht.capture"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(stdout(&missing).is_empty());

    // Eine Datei ohne lesbare Meldung ist ein Fehler und keine leere Liste.
    let empty = ofd_with_data("wx", &["--metar", &capture]);
    assert_eq!(empty.status.code(), Some(1));
    assert!(stdout(&empty).is_empty());
    assert!(
        stderr(&empty).contains("Wetter nicht geladen"),
        "{}",
        stderr(&empty)
    );

    let unknown = ofd_wx("2026-12-01T07:05Z", &["XXXX"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(stderr(&unknown).contains("kein Flugplatz mit der Kennung XXXX in den Daten"));
}

/// Die Flugzeugdatei der Nachweise: ein erfundener Zweisitzer mit Steig-
/// und Sinkflug, Beladeblatt und zwei Checklisten.
fn aircraft_file() -> String {
    fixture("flight/aircraft-zweisitzer.json")
}

/// Ein Fall aus einer Datei mit unabhängig gerechneten Fällen.
fn reference_case(file: &str, name: &str) -> serde_json::Value {
    let json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(fixture(file)).unwrap()).unwrap();
    json["cases"]
        .as_array()
        .unwrap()
        .iter()
        .find(|case| case["name"] == name)
        .unwrap_or_else(|| panic!("{file} hat keinen Fall „{name}“"))
        .clone()
}

/// Zahl mit Dezimalkomma, wie das Programm sie schreibt.
fn german_number(value: f64, decimals: usize) -> String {
    format!("{value:.decimals$}").replace('.', ",")
}

/// CLI-009: `ofd plan` rechnet mit Steig- und Sinkflug aus der Flugzeugdatei
/// und sagt, was eingerechnet ist. Die Zahlen sind die der unabhängigen
/// Nachrechnung in `fixtures/flight/climb-de.json` (ACFT-002).
#[test]
fn cli_009_plan_takes_climb_and_descent_from_the_aircraft_file() {
    let aircraft = aircraft_file();
    let output = ofd_with_data(
        "plan",
        &[
            "--aircraft",
            &aircraft,
            "--wind",
            "240/15",
            "--altitude",
            "5000",
            "--fuel",
            "73",
            "EDAZ",
            "EDDC",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    let reference = reference_case(
        "flight/climb-de.json",
        "Schönhagen nach Dresden, Wind von rechts vorn",
    );
    let number = |path: &[&str]| {
        path.iter()
            .fold(&reference, |value, key| &value[*key])
            .as_f64()
            .unwrap()
    };
    let trip = number(&["trip_fuel_l"]);
    let minutes = (number(&["total_time_s"]) / 60.0).round();
    let fuel_line = format!(
        "Kraftstoff: Rollen 3,0 l, Route {} l, Reserve für 45 min {} l, zusammen {} l. \
         Eingerechnet: Steigflug, Sinkflug, Rollen. Nicht eingerechnet: Ausweichplatz.",
        german_number(trip, 1),
        german_number(number(&["reserve_fuel_l"]), 1),
        german_number(number(&["required_fuel_l"]), 1),
    );
    let climb_line = format!(
        "Steigflug auf 5000 ft: {:.0} min, {:.0} NM, {:.0} l.",
        (number(&["climb_totals", "time_s"]) / 60.0).round(),
        number(&["climb_totals", "distance_nm"]).round(),
        number(&["climb_totals", "fuel_l"]).round(),
    );
    let descent_line = format!(
        "Sinkflug ab {:.0} NM vor dem Ziel: {:.0} min, {:.0} l.",
        number(&["descent_totals", "distance_nm"]).round(),
        (number(&["descent_totals", "time_s"]) / 60.0).round(),
        number(&["descent_totals", "fuel_l"]).round(),
    );
    let summe = format!("0:{minutes:02.0} {:>7}", german_number(trip, 1));
    // 73 l an Bord, 3 l fürs Rollen: 70 l beim Abheben.
    let rest = format!(
        "Rest an den Wegpunkten: EDAZ 70,0 l, EDDC {} l.",
        german_number(70.0 - trip, 1)
    );
    for expected in [
        "Navlog: TAS 110 kt, Wind 240°/15 kt (rechtweisend), Verbrauch 28,0 l/h",
        // Steig- und Sinkflug sind eingerechnet und stehen nicht mehr unter
        // dem, was fehlt.
        "Kurs in der Mitte des Legs; ohne Deviation.\n",
        summe.as_str(),
        climb_line.as_str(),
        descent_line.as_str(),
        fuel_line.as_str(),
        "An Bord 73,0 l: Reserve eingehalten.",
        "Davon 3,0 l fürs Rollen, beim Abheben 70,0 l.",
        rest.as_str(),
        "oder mit dem Steig- und Sinkflug aus dem Flugzeugprofil, wenn der flacher ist.",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }

    // Ohne Reiseflughöhe gibt es keinen Steigflug, und das steht da.
    let level = stdout(&ofd_with_data(
        "plan",
        &["--aircraft", &aircraft, "EDAZ", "EDDC"],
    ));
    for expected in [
        "ohne Deviation, Steig- und Sinkflug.",
        "Eingerechnet: Rollen. Nicht eingerechnet: Steigflug, Sinkflug, Ausweichplatz.",
    ] {
        assert!(level.contains(expected), "„{expected}“ fehlt in:\n{level}");
    }
    assert!(!level.contains("Steigflug auf"), "{level}");
    // Ohne Flugzeugdatei nennt das Flugzeug weder Rollen noch Steigflug.
    let plain = stdout(&ofd_with_data(
        "plan",
        &["--tas", "110", "--burn", "28", "EDAZ", "EDDC"],
    ));
    assert!(
        plain.contains("Nicht eingerechnet: Steigflug, Sinkflug, Rollen, Ausweichplatz."),
        "{plain}"
    );
}

/// CLI-009: `ofd wb` rechnet Masse und Schwerpunkt aus der Flugzeugdatei
/// und nennt das Urteil. Die Zahlen ohne Kraftstoff und beim Abflug sind die
/// der unabhängigen Nachrechnung in `fixtures/flight/mass-balance.json`
/// (WB-001); die Landung folgt aus dem Kraftstoff für die Route in
/// `fixtures/flight/climb-de.json`.
#[test]
fn cli_009_wb_matches_the_independent_calculation() {
    let aircraft = aircraft_file();
    let loaded = [
        "--aircraft",
        aircraft.as_str(),
        "--fuel",
        "73",
        // Eine Station mit Namen, eine mit Nummer.
        "--load",
        "Pilot und Fluggast=150",
        "--load",
        "2=10",
    ];
    let output = ofd(&[&["wb"], &loaded[..]].concat());
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    let reference = reference_case(
        "flight/mass-balance.json",
        "Zweisitzer, zwei Personen und Gepäck, innerhalb",
    );
    // Der Fall rechnet mit 70 l beim Abheben: 73 l an Bord, 3 l fürs Rollen.
    assert_eq!(reference["fuel_at_takeoff_l"], 70);
    let total = |label: &str, mass_kg: f64, arm_m: f64| {
        format!(
            "  {label:<28} {:>12} {:>12}",
            format!("{} kg", german_number(mass_kg, 1)),
            format!("{} m", german_number(arm_m, 3))
        )
    };
    let point = |name: &str, label: &str| {
        total(
            label,
            reference[name]["mass_kg"].as_f64().unwrap(),
            reference[name]["arm_m"].as_f64().unwrap(),
        )
    };
    let (zero_fuel, takeoff) = (
        point("zero_fuel", "Ohne Kraftstoff"),
        point("takeoff", "Abflug"),
    );
    for expected in [
        "Masse und Schwerpunkt: Zweisitzer (D-ETWO)",
        "  Leermasse                        530,0 kg      0,245 m",
        "  Pilot und Fluggast               150,0 kg      0,143 m",
        "  Gepäck                            10,0 kg      0,824 m",
        "  Kraftstoff                        50,4 kg      0,824 m",
        zero_fuel.as_str(),
        takeoff.as_str(),
        "Kraftstoff: 73 l an Bord, 3 l fürs Rollen, 70 l beim Abheben.",
        "Masse und Schwerpunkt im zulässigen Bereich.",
        // Ohne Route keine Landung, und das steht da.
        "Hinweis: Landung nicht beurteilt: Ohne Navlog fehlt der Kraftstoff für die Route.",
        "Maßgeblich ist das Flughandbuch.",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert!(!text.contains("Landung  "), "{text}");
    // Ohne Datenpaket zeigt die Ausgabe keine Daten und nennt keine Quelle.
    assert!(!text.contains("Datenpaket"), "{text}");

    // Mit Route kommt die Landung dazu: Abflug minus Kraftstoff für die
    // Route mit 0,72 kg/l am Hebelarm 0,824 m.
    let with_route = ofd_with_data(
        "wb",
        &[
            &loaded[..],
            &["--wind", "240/15", "--altitude", "5000", "EDAZ", "EDDC"],
        ]
        .concat(),
    );
    assert!(with_route.status.success(), "{}", stderr(&with_route));
    let text = stdout(&with_route);
    let trip_l = reference_case(
        "flight/climb-de.json",
        "Schönhagen nach Dresden, Wind von rechts vorn",
    )["trip_fuel_l"]
        .as_f64()
        .unwrap();
    let burned_kg = trip_l * 0.72;
    let mass = reference["takeoff"]["mass_kg"].as_f64().unwrap() - burned_kg;
    let moment = reference["takeoff"]["moment_kg_m"].as_f64().unwrap() - burned_kg * 0.824;
    let landing = total("Landung", mass, moment / mass);
    for expected in [
        "Route EDAZ – EDDC: 68,2 NM",
        takeoff.as_str(),
        landing.as_str(),
        "Masse und Schwerpunkt im zulässigen Bereich.",
        "openAIP, Stand 28.11.2026",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert!(!text.contains("Landung nicht beurteilt"), "{text}");

    // Zu schwer und Gepäck über der Höchstlast: Jedes Problem steht da, und
    // der volle Tank ist als Annahme genannt.
    let heavy = stdout(&ofd(&[
        "wb",
        "--aircraft",
        &aircraft,
        "--load",
        "1=190",
        "--load",
        "gepäck=25",
    ]));
    for expected in [
        "  Abflug                           814,8 kg      0,289 m  nicht zulässig",
        "Nicht zulässig: Gepäck: 5,0 kg über der Höchstlast.",
        "Nicht zulässig: Abflugmasse 64,8 kg über der höchstzulässigen.",
        "Hinweis: Mit vollem Tank gerechnet (100 l); was an Bord ist, ist nicht angegeben.",
    ] {
        assert!(heavy.contains(expected), "„{expected}“ fehlt in:\n{heavy}");
    }
    assert!(!heavy.contains("im zulässigen Bereich"), "{heavy}");

    // Ohne Beladung gibt es kein Urteil.
    let empty = stdout(&ofd(&["wb", "--aircraft", &aircraft]));
    assert!(
        empty.contains("Nicht beurteilt: keine Beladung angegeben."),
        "{empty}"
    );
    assert!(
        empty.contains("Ohne Angabe, also leer: Pilot und Fluggast, Gepäck."),
        "{empty}"
    );
}

/// CLI-009: `ofd brief` nimmt Flugzeug und Beladung und führt Masse und
/// Schwerpunkt in der Liste „Briefing“ (BRF-003).
#[test]
fn cli_009_brief_lists_mass_and_balance() {
    let aircraft = aircraft_file();
    let flight = [
        "--aircraft",
        aircraft.as_str(),
        "--wind",
        "240/15",
        "--altitude",
        "5000",
        "--fuel",
        "73",
    ];
    let with = |more: &[&str]| {
        let output = ofd_with_data("brief", &[&flight[..], more, &["EDAZ", "EDDC"]].concat());
        assert!(output.status.success(), "{}", stderr(&output));
        stdout(&output)
    };
    let text = with(&["--load", "1=150", "--load", "2=10"]);
    for expected in [
        "  Kraftstoff               in Ordnung     Reserve eingehalten: Rest bei der Landung 51 l (1:49 h), \
         gerechnet, mit Rollen und Steigflug",
        "  Masse und Schwerpunkt    in Ordnung     Im zulässigen Bereich: Abflug 740,4 kg, \
         Schwerpunkt 0,272 m; Landung 726,9 kg, Schwerpunkt 0,261 m",
        // Seit M10 wählt der Kern NOTAMs aus; der Satz dazu steht in CLI-010.
        "das ersetzt keine Flugberatung.",
        "maßgeblich bleibt das Flughandbuch.",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Ohne Beladung ist nichts geprüft, mit zu viel ist es ein Problem.
    let unloaded = with(&[]);
    assert!(
        unloaded.contains("  Masse und Schwerpunkt    nicht geprüft  Keine Beladung angegeben"),
        "{unloaded}"
    );
    let heavy = with(&["--load", "1=190", "--load", "2=25"]);
    assert!(
        heavy.contains(
            "  Masse und Schwerpunkt    Problem        Gepäck: 5,0 kg über der Höchstlast."
        ),
        "{heavy}"
    );
}

/// CLI-009: `ofd checklist` zeigt die Checklisten der Flugzeugdatei, und
/// falsche Aufrufe und Dateien scheitern mit klarem Grund.
#[test]
fn cli_009_checklists_and_plain_errors() {
    let aircraft = aircraft_file();
    let all = ofd(&["checklist", "--aircraft", &aircraft]);
    assert!(all.status.success(), "{}", stderr(&all));
    assert_eq!(
        stdout(&all),
        "Checklisten von Zweisitzer (D-ETWO): 2\n  \
         Vor dem Anlassen                         Normal   4 Punkte\n  \
         Motorausfall im Flug                     Notfall  3 Punkte\n\
         Abgeschrieben vom Piloten. Maßgeblich ist das Flughandbuch.\n"
    );
    // Der Name ohne Rücksicht auf Groß- und Kleinschreibung.
    let one = ofd(&[
        "checklist",
        "--aircraft",
        &aircraft,
        "vor",
        "dem",
        "anlassen",
    ]);
    assert!(one.status.success(), "{}", stderr(&one));
    assert_eq!(
        stdout(&one),
        "Vor dem Anlassen (Normal, Zweisitzer (D-ETWO))\n    \
         1  Vorflugkontrolle .... durchgeführt\n    \
         2  Gurte .... angelegt\n    \
         3  Parkbremse .... gesetzt\n    \
         4  Kraftstoffhahn .... AUF\n\
         Abgeschrieben vom Piloten. Maßgeblich ist das Flughandbuch.\n"
    );
    let unknown = ofd(&["checklist", "--aircraft", &aircraft, "Landung"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(
        stderr(&unknown).contains(
            "hat keine Checkliste „Landung“; es gibt: Vor dem Anlassen, Motorausfall im Flug"
        ),
        "{}",
        stderr(&unknown)
    );

    // Falsche Aufrufe enden mit 2.
    let data = package().to_str().unwrap();
    for (args, reason) in [
        (vec!["wb"], "wb braucht --aircraft mit einer Flugzeugdatei"),
        (
            vec!["checklist"],
            "checklist braucht --aircraft mit einer Flugzeugdatei",
        ),
        (
            vec!["wb", "--aircraft", &aircraft, "--tas", "100"],
            "--tas und --aircraft schließen sich aus",
        ),
        (
            vec!["wb", "--aircraft", &aircraft, "--load", "Tank=3"],
            "Das Beladeblatt hat keine Station „Tank“; es hat: 1 Pilot und Fluggast, 2 Gepäck",
        ),
        (
            vec!["wb", "--aircraft", &aircraft, "--load", "1=schwer"],
            "--load erwartet Station=Masse",
        ),
        (
            vec![
                "wb",
                "--aircraft",
                &aircraft,
                "--load",
                "1=80",
                "--load",
                "1=70",
            ],
            "zweimal",
        ),
        (
            vec!["wb", "--aircraft", &aircraft, "EDAZ", "EDDC"],
            "Wegpunkte brauchen --data",
        ),
        (
            vec!["brief", "--data", data, "--load", "1=80", "EDAZ", "EDDC"],
            "--load braucht --aircraft mit einem Beladeblatt",
        ),
        (
            vec!["plan", "--data", data, "--load", "1=80", "EDAZ", "EDDC"],
            "unbekannte Option --load",
        ),
    ] {
        let output = ofd(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            stderr(&output).contains(reason),
            "{args:?}: {}",
            stderr(&output)
        );
    }

    // Eine Datei, die das Programm nicht lesen kann, endet mit 1 und nennt
    // die Stelle: ein Tippfehler lässt keine Angabe stillschweigend fehlen.
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("cli-flugzeugdateien");
    std::fs::create_dir_all(&directory).unwrap();
    for (name, content, reason) in [
        (
            "tippfehler.json",
            r#"{"name": "Tippfehler", "cruise_sped": 110}"#,
            "Flugzeug: unbekannte Angabe „cruise_sped“",
        ),
        (
            "ohne-namen.json",
            r#"{"cruise_speed": 110}"#,
            "Flugzeug: „name“ fehlt",
        ),
        ("kein-json.json", "Zweisitzer", "kein JSON"),
        (
            "station.json",
            r#"{"name": "A", "load_sheet": {"empty_mass": 500, "empty_arm": 0.2,
                "max_takeoff_mass": 750, "stations": [{"name": "Sitze"}]}}"#,
            "load_sheet, Station 1: „arm“ fehlt",
        ),
        (
            // Was der Kern an einem Flugzeug ablehnt, lehnt er auch hier ab.
            "leermasse.json",
            r#"{"name": "A", "load_sheet": {"empty_mass": 800, "empty_arm": 0.2,
                "max_takeoff_mass": 750}}"#,
            "leermasse.json: ",
        ),
    ] {
        let path = directory.join(name);
        std::fs::write(&path, content).unwrap();
        let output = ofd(&["wb", "--aircraft", path.to_str().unwrap()]);
        assert_eq!(output.status.code(), Some(1), "{name}: {}", stdout(&output));
        assert!(
            stderr(&output).contains(reason),
            "{name}: {}",
            stderr(&output)
        );
    }
    let missing = ofd(&["wb", "--aircraft", "gibt-es-nicht.json"]);
    assert_eq!(missing.status.code(), Some(1));
}

/// Ein signiertes NOTAM-Paket aus der nachgestellten Antwort des Dienstes,
/// gebaut wie von der Pipeline. `key` signiert es.
fn notam_package(name: &str, key: &[u8; 32]) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    let json = std::fs::read_to_string(fixture("notam/nms-nachgestellt.json")).unwrap();
    let response = ofd_notam::read_nms(&json).unwrap();
    let file = ofd_notam::NotamFile {
        format: ofd_notam::NOTAM_FILE_FORMAT,
        source: "Nachgestellt".to_owned(),
        region: "DE".to_owned(),
        // 2.12.2026, 09:00 UTC.
        fetched: 1_796_202_000,
        notams: response.records,
    };
    std::fs::write(directory.join("notam.json"), file.to_json().unwrap()).unwrap();
    let day = CalendarDate::new(2026, 12, 2).unwrap();
    let manifest = Manifest::describe(
        &directory,
        "DE",
        "2026-12-02.0900",
        day,
        vec![PackageSource {
            name: "Nachgestellt".to_owned(),
            as_of: day,
            license: "erfunden".to_owned(),
            attribution: "Erfundene Testdaten".to_owned(),
        }],
        &["notam.json"],
    )
    .unwrap();
    sign_package(&directory, &manifest, key).unwrap();
    directory
}

/// `ofd <befehl> … --notams <testpaket> --at <zeit> <rest>`.
fn ofd_notam(command: &str, package: &std::path::Path, at: &str, rest: &[&str]) -> Output {
    let mut args = vec!["--notams", package.to_str().unwrap(), "--at", at];
    args.extend_from_slice(rest);
    ofd_with_data(command, &args)
}

/// Der gedachte Abruf der nachgestellten NOTAMs war am 2.12.2026 um 09:00
/// UTC; die Ausgaben hier entstehen eine halbe Stunde später.
const NOTAM_NOW: &str = "2026-12-02T09:30Z";

const NOTAM_FOOTER: &str = "NOTAMs: Nachgestellt, Abruf vor 30 min\n  \
     Paket DE 2026-12-02.0900, Lizenz erfunden\n  \
     22 geltende NOTAMs im Bestand, 1 Eintrag nicht lesbar\n\
     Ersetzt keine Flugberatung. Ob die Quelle alle NOTAMs liefert, ist nicht nachgewiesen; \
     Gebiete, die nicht per NOTAM aktiviert werden, kennt der Kern nicht.";

/// CLI-010: `ofd notam` nennt zum Flug die NOTAMs nach Startplatz,
/// Zielplatz, Route und Gebiet, jedes mit Klartext und Wortlaut, und sagt,
/// woher sie stammen und wie alt sie sind.
#[test]
fn cli_010_notam_lists_the_notams_of_the_flight() {
    let package = notam_package("cli-notam-flug", &TEST_KEY);
    let output = ofd_notam(
        "notam",
        &package,
        NOTAM_NOW,
        &[
            "--altitude",
            "3000",
            "--tas",
            "100",
            "--departure",
            "2026-12-03T10:00Z",
            "EDAZ",
            "EDBM",
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "NOTAMs zum Flug EDAZ – EDBM\n\
         Zeitfenster des Flugs: 03.12.2026 09:00 UTC bis 03.12.2026 11:34 UTC\n",
        "\nStartplatz: 2\n\
         A8001/26  Piste: geschlossen  (EDAZ)\n    \
         Gültig 01.12.2026 06:00 UTC bis 20.12.2026 16:00 UTC\n    \
         Stelle EDDZYNYX\n    \
         | A8001/26 NOTAMN\n    \
         | Q) EDWW/QMRLC/IV/NBO/A /000/999/5212N01310E005\n    \
         | A) EDAZ B) 2612010600 C) 2612201600\n    \
         | E) RWY 07/25 GRASS CLSD DUE TO WIP.\n",
        "\nZielplatz: 1\nA8002/26  Flugplatz: Betriebszeiten jetzt  (EDBM)\n",
        // Das per NOTAM aktivierte Beschränkungsgebiet steht mit dem Namen
        // aus den Navigationsdaten vorn.
        "\nEntlang der Route: 6\n\
         D8010/26  Beschränkungsgebiet: aktiviert  (EDWW; ED-R73C ALTENGRABOW NOTAM)\n    \
         Die Route führt durch das Gebiet\n    \
         Gültig 03.12.2026 07:00 UTC bis 04.12.2026 15:00 UTC, Zeitplan: 03-04 0700-1500\n    \
         Höhe: GND bis 10700 ft AMSL\n    \
         Stelle EDDZYNYX, Abstand zur Route 0,0 NM\n",
        "    Zeitplan nicht sicher gelesen: zählt für die ganze Gültigkeit\n",
        // Dieselbe Nummer von einer anderen Stelle ist ein anderes NOTAM.
        "D8010/26  Schießen mit Flugkörpern, Geschützen oder Raketen: findet statt  (EDWW)\n    \
         Gültig 03.12.2026 08:00 UTC bis 03.12.2026 12:00 UTC\n    \
         Höhe: GND bis 3000 ft AMSL\n    \
         Stelle ETCZYOYX, Abstand zur Route 5,0 NM\n",
        // Ein NOTAM für ein ganzes Gebiet nennt keinen Abstand.
        "\nGebietsweit: 2\n\
         A8030/26  Satellitennavigation im Gebiet: siehe Text  (EDWW)\n    \
         Gültig 01.12.2026 00:00 UTC bis 15.12.2026 23:59 UTC\n    \
         Stelle EDDZYNYX\n",
        "B8027/26  Fluginformationsgebiet: siehe Text  (EDGG EDWW EDMM)\n",
        // Was voraussichtlich nicht betrifft, steht hinten und sagt, warum.
        "\nVoraussichtlich ohne Bedeutung für diesen Flug: 3\n\
         A8004/26  Flugplatz: geschlossen  (EDBM)\n    \
         Gilt, wirkt laut Zeitplan im Zeitfenster aber nicht\n",
        "    Untergrenze über der geplanten Flughöhe\n",
        "    Gilt nur für Instrumentenflüge\n",
        NOTAM_FOOTER,
        "openAIP, Stand 28.11.2026",
        "Entwicklungsstand. Nicht für die Navigation.",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Das weitergegebene NOTAM steht einmal da; was nicht zum Flug gehört
    // oder nicht mehr gilt, steht nicht da.
    assert_eq!(text.matches("B8027/26  ").count(), 1, "{text}");
    for absent in [
        "A8003/26",
        "A8005/26  ",
        "A8031/26",
        "A8032/26",
        "B8023/26",
        "B8028/26",
    ] {
        assert!(!text.contains(absent), "„{absent}“ steht in:\n{text}");
    }
}

/// CLI-010: Mit einer einzelnen Ortskennung nennt `ofd notam` die NOTAMs
/// dieses Flugplatzes für die nächsten 24 Stunden.
#[test]
fn cli_010_notam_lists_the_notams_of_an_airport() {
    let package = notam_package("cli-notam-platz", &TEST_KEY);
    let output = ofd_notam("notam", &package, NOTAM_NOW, &["EDAZ"]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "NOTAMs für EDAZ in den nächsten 24 Stunden: 3\n\n\
         A8001/26  Piste: geschlossen  (EDAZ)\n",
        "A8006/26  Kraftstoff: nicht verfügbar  (EDAZ)\n",
        // Gilt am Nachmittag des 2.12. und zählt darum hier.
        "A8034/26  Flugplatz: eingeschränkt  (EDAZ)\n    \
         Gültig 02.12.2026 12:00 UTC bis 02.12.2026 18:00 UTC\n    \
         Stelle EDDZYNYX\n    \
         | A8034/26 NOTAMN\n",
        NOTAM_FOOTER,
        "Entwicklungsstand. Nicht für die Navigation.",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    // Ein Flugplatz ohne NOTAM sagt das, mit demselben Vorbehalt.
    let none = ofd_notam("notam", &package, NOTAM_NOW, &["EDDC"]);
    assert!(none.status.success(), "{}", stderr(&none));
    let text = stdout(&none);
    assert!(
        text.contains("NOTAMs für EDDC in den nächsten 24 Stunden: 0\n"),
        "{text}"
    );
    assert!(text.contains(NOTAM_FOOTER), "{text}");
}

/// CLI-010, BRF-004: `ofd brief --notams` führt die Zeile „NOTAMs“; ohne
/// NOTAM-Paket ist sie nicht geprüft, und nach zwölf Stunden gelten die
/// NOTAMs als veraltet.
#[test]
fn cli_010_brief_lists_the_notam_row() {
    let package = notam_package("cli-notam-brief", &TEST_KEY);
    let flight = [
        "--altitude",
        "3000",
        "--tas",
        "100",
        "--departure",
        "2026-12-03T10:00Z",
        "EDAZ",
        "EDBM",
    ];
    let output = ofd_notam("brief", &package, NOTAM_NOW, &flight);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "  NOTAMs                   Problem        Die Route führt durch ein per NOTAM \
         gemeldetes Sperr- oder Beschränkungsgebiet: ED-R73C ALTENGRABOW NOTAM (D8010/26). \
         11 NOTAMs zum Flug: Start 2, Ziel 1, entlang der Route 6, gebietsweit 2, dazu 3, die \
         voraussichtlich nicht betreffen. Nachgestellt, Abruf vor 30 min. Ersetzt keine \
         Flugberatung\n",
        "NOTAMs wählt er nur aus einem geladenen NOTAM-Paket aus; das ersetzt keine \
         Flugberatung.",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }

    let stale = stdout(&ofd_notam("brief", &package, "2026-12-02T22:00Z", &flight));
    assert!(
        stale.contains(
            "  NOTAMs                   nicht geprüft  Die geladenen NOTAMs sind veraltet: \
             Nachgestellt, Abruf vor 13 h 00 min, veraltet. Ersetzt keine Flugberatung\n"
        ),
        "{stale}"
    );

    let mut bare = vec!["--at", NOTAM_NOW];
    bare.extend_from_slice(&flight);
    let without = stdout(&ofd_with_data("brief", &bare));
    assert!(
        without.contains(
            "  NOTAMs                   nicht geprüft  Keine NOTAMs geladen. Ersetzt keine \
             Flugberatung\n"
        ),
        "{without}"
    );
}

/// CLI-010: Fehler sind Klartext. Ein NOTAM-Paket mit fremder Signatur
/// wird abgelehnt.
#[test]
fn cli_010_notam_errors_are_plain() {
    let package = notam_package("cli-notam-fehler", &TEST_KEY);

    // Ohne NOTAM-Paket gibt es nichts zu nennen.
    let missing = ofd_with_data("notam", &["EDAZ", "EDBM"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(
        stderr(&missing).contains("notam braucht --notams mit einem NOTAM-Paket"),
        "{}",
        stderr(&missing)
    );

    // Ein einzelner Wegpunkt, der kein Flugplatz ist.
    let point = ofd_notam("notam", &package, NOTAM_NOW, &["52.1,12.5"]);
    assert_eq!(point.status.code(), Some(2));
    assert!(
        stderr(&point).contains("ist keine ICAO-Ortskennung"),
        "{}",
        stderr(&point)
    );

    // Eine Zeit, die keine ist.
    let time = ofd_notam("notam", &package, "gestern", &["EDAZ"]);
    assert_eq!(time.status.code(), Some(2));

    // Fremd signiert: Das Paket wird nicht geladen, und nichts wird genannt.
    let foreign = notam_package("cli-notam-fremd", &[24; 32]);
    let rejected = ofd_notam("notam", &foreign, NOTAM_NOW, &["EDAZ"]);
    assert_eq!(rejected.status.code(), Some(1));
    assert!(stdout(&rejected).is_empty(), "{}", stdout(&rejected));
    assert!(
        stderr(&rejected).contains("Signatur"),
        "{}",
        stderr(&rejected)
    );

    // Ein Ordner, der kein NOTAM-Paket ist.
    let navdata = ofd_notam("notam", package_path(), NOTAM_NOW, &["EDAZ"]);
    assert_eq!(navdata.status.code(), Some(1));
    assert!(stdout(&navdata).is_empty(), "{}", stdout(&navdata));
}

/// Das Navigationsdatenpaket als Pfad.
fn package_path() -> &'static std::path::Path {
    package().as_path()
}

/// Die Windvorhersage der Nachweise: die echte Antwort von Open-Meteo
/// (Modell ICON) vom 2.12.2026 um 13:40 UTC für Schönhagen – Großenhain –
/// Dresden am 3.12.2026.
fn winds_file() -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/wx/open-meteo-2026-12-02/winds.json")
        .to_str()
        .unwrap()
        .to_owned()
}

fn aircraft_path() -> String {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/flight/aircraft-zweisitzer.json")
        .to_str()
        .unwrap()
        .to_owned()
}

/// CLI-011, WX-004 und FLT-006: `ofd plan` rechnet mit dem Höhenwind aus
/// einer Windvorhersage und nennt ihn je Leg mit Quelle und Stand; eine
/// Zwischenlandung teilt den Flug in Etappen mit eigenen Zeiten und eigenem
/// Kraftstoff.
#[test]
fn cli_011_plan_uses_forecast_winds_and_stops() {
    let winds = winds_file();
    let flight = [
        "--tas",
        "110",
        "--burn",
        "28",
        "--tank",
        "150",
        "--reserve",
        "45",
        "--fuel",
        "112",
        "--departure",
        "2026-12-03T10:00Z",
        "--altitude",
        "3500",
    ];
    let with = |more: &[&str]| {
        let mut arguments: Vec<&str> = flight.to_vec();
        arguments.extend_from_slice(more);
        arguments.extend_from_slice(&["EDAZ", "EDAK", "EDDC"]);
        ofd_with_data("plan", &arguments)
    };
    // Ohne Vorhersage: Windstille, wie bisher.
    let calm = stdout(&with(&[]));
    assert!(
        calm.contains("Navlog: TAS 110 kt, Windstille, Verbrauch 28,0 l/h"),
        "{calm}"
    );
    assert!(
        !calm.contains("Etappen:") && !calm.contains("Open-Meteo"),
        "{calm}"
    );

    let output = with(&[
        "--winds",
        &winds,
        "--at",
        "2026-12-02T13:40Z",
        "--stop",
        "EDAK=30",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "Navlog: TAS 110 kt, Höhenwind je Leg aus der Vorhersage, Verbrauch 28,0 l/h",
        // Rückenwind aus Nordwest auf dem Weg nach Südsüdost: schneller
        // als die 110 kt in der Luft.
        "  EDAZ – EDAK              56,0  164  159    +2  166  161   117   0:29    13,3",
        "  EDAK – EDDC              13,0  143  138    -1  142  137   116   0:07     3,1",
        "Wind je Leg (rechtweisend): EDAZ – EDAK 320°/8 kt, EDAK – EDDC 342°/6 kt.",
        "Höhenwind je Leg aus der Vorhersage in der geplanten Flughöhe: Open-Meteo, Modell ICON \
         (Deutscher Wetterdienst), geladen am 02.12.2026 um 13:40 UTC.",
        "Wetterdaten: Open-Meteo (https://open-meteo.com), CC BY 4.0, Modell ICON des Deutschen \
         Wetterdienstes.",
        "Etappen:",
        "  1  EDAZ – EDAK: 56,0 NM, Flugzeit 0:29, Abflug 10:00 UTC, Landung 10:29 UTC, danach \
         30 min am Boden",
        "     Kraftstoff: an Bord 112,0 l, Rest bei der Landung 98,7 l: Reserve eingehalten.",
        "  2  EDAK – EDDC: 13,0 NM, Flugzeit 0:07, Abflug 10:59 UTC, Landung 11:05 UTC",
        "     Kraftstoff: an Bord 98,7 l, Rest bei der Landung 95,5 l: Reserve eingehalten.",
        "Der ganze Flug dauert mit der Zeit am Boden 1:05 h. Die Reserve gilt für jede Landung.",
        // Die Ankunft am Ziel rechnet die Zeit am Boden mit.
        "Abflug 10:00 UTC. Ankunft 11:05 UTC,",
        "   56,0 NM  Stopp EDAK GROSSENHAIN: GROSSENHAIN RADIO 128,360; openAIP, Stand 28.11.2026",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }

    // Wird getankt, fliegt die zweite Etappe mit der genannten Menge.
    let refuelled = stdout(&with(&["--stop", "EDAK=30,60"]));
    assert!(
        refuelled.contains("     Kraftstoff: an Bord 60,0 l (getankt), Rest bei der Landung"),
        "{refuelled}"
    );
    // Der Wind des Piloten geht der Vorhersage vor.
    let manual = stdout(&with(&["--winds", &winds, "--wind", "270/20"]));
    assert!(
        manual.contains("Wind 270°/20 kt (rechtweisend)"),
        "{manual}"
    );
    assert!(!manual.contains("Wind je Leg"), "{manual}");
    // Ohne Flughöhe gibt es keinen Höhenwind, und das steht da.
    let no_altitude = ofd_with_data(
        "plan",
        &[
            "--tas",
            "110",
            "--departure",
            "2026-12-03T10:00Z",
            "--winds",
            &winds,
            "EDAZ",
            "EDAK",
            "EDDC",
        ],
    );
    assert!(
        stdout(&no_altitude)
            .contains("Mit Windstille gerechnet: für den Höhenwind fehlt die geplante Flughöhe."),
        "{}",
        stdout(&no_altitude)
    );
    // Ein Flug nach dem Zeitraum der Vorhersage: Windstille mit Grund.
    let late = ofd_with_data(
        "plan",
        &[
            "--tas",
            "110",
            "--altitude",
            "3500",
            "--departure",
            "2026-12-05T10:00Z",
            "--winds",
            &winds,
            "EDAZ",
            "EDAK",
            "EDDC",
        ],
    );
    assert!(
        stdout(&late).contains(
            "Mit Windstille gerechnet: die Zeit des Flugs liegt außerhalb der geladenen \
             Windvorhersage."
        ),
        "{}",
        stdout(&late)
    );
}

/// CLI-011 und FPL-001: `ofd fpl` nennt je Etappe die Felder des
/// Flugplans, was fehlt, und die Meldung, sobald nichts mehr fehlt. Es
/// gibt nichts auf und sagt das.
#[test]
fn cli_011_fpl_prints_the_flight_plan() {
    let aircraft = aircraft_path();
    let flight = [
        "--aircraft",
        &aircraft,
        "--departure",
        "2026-12-03T10:00Z",
        "--altitude",
        "3500",
    ];
    let with = |more: &[&str]| {
        let mut arguments: Vec<&str> = flight.to_vec();
        arguments.extend_from_slice(more);
        arguments.extend_from_slice(&["EDAZ", "EDDC"]);
        ofd_with_data("fpl", &arguments)
    };
    // Ohne die Angaben des Piloten fehlt etwas, und es steht da, was.
    let output = with(&[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "VFR-Flugplan: EDAZ – EDDC",
        "  Feld  7  Kennzeichen: DETWO",
        "  Feld 13  Startplatz und Abflugzeit (UTC): EDAZ1000",
        "  Keine Meldung, solange etwas fehlt:",
        "  Feld 19  Ergänzende Angaben: fehlt (Kraftstoff an Bord, Personen an Bord, Name des \
         Piloten)",
        "    Höchstflugdauer fehlt: Kraftstoff an Bord ist nicht angegeben. Einen vollen Tank \
         nimmt die App für den Flugplan nicht an",
        "    Zahl der Personen an Bord fehlt",
        "    Name des verantwortlichen Piloten fehlt",
        "  Stand: Nicht aufgegeben",
        "Die App gibt ihn nicht auf; sie stellt ihn zusammen.",
        "AIS-Portal der DFS: https://secais.dfs.de/pilotservice/",
        "Datenpaket DE 2026-11-28.test",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert!(!text.contains("(FPL-"), "{text}");

    let output = with(&[
        "--fuel",
        "80",
        "--pilot",
        "Erika Muster",
        "--phone",
        "0049 30 1234567",
        "--persons",
        "2",
        "--alternate",
        "EDAB",
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    for expected in [
        "  Meldung zum Aufgeben:",
        "    (FPL-DETWO-VG",
        // Ein Muster ohne ICAO-Typenbezeichnung steht als ZZZZ mit TYP/.
        "    -ZZZZ/L-Y/S",
        "    -EDAZ1000",
        "    -N0110VFR DCT",
        "TYP/ZWEISITZER",
        "DOF/261203",
        "P/2 R/E",
        "A/WEISS MIT ROTEM STREIFEN",
        "C/ERIKA MUSTER",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
    assert!(!text.contains("solange etwas fehlt"), "{text}");

    // Mit Zwischenlandung: je Etappe ein Flugplan.
    let staged = ofd_with_data(
        "fpl",
        &[
            "--aircraft",
            &aircraft,
            "--departure",
            "2026-12-03T10:00Z",
            "--stop",
            "EDAK=30",
            "EDAZ",
            "EDAK",
            "EDDC",
        ],
    );
    let text = stdout(&staged);
    for expected in [
        "VFR-Flugplan Etappe 1 von 2: EDAZ – EDAK",
        "VFR-Flugplan Etappe 2 von 2: EDAK – EDDC",
        "Hinweis: Jede Etappe ist ein eigener Flug und braucht ihren eigenen Flugplan.",
    ] {
        assert!(text.contains(expected), "„{expected}“ fehlt in:\n{text}");
    }
}

/// CLI-011 und LOG-001: Nach `ofd fly` steht der Flug im Logbuch, als
/// Simulation gekennzeichnet und in keiner Summe.
#[test]
fn cli_011_fly_writes_the_logbook() {
    let output = ofd_with_data("fly", &[]);
    assert!(output.status.success(), "{}", stderr(&output));
    let text = stdout(&output);
    let logbook = &text[text.find("Logbuch\n").unwrap()..];
    for expected in [
        "  EDAZ – EDAZ  Blockzeit 0:14, Flugzeit 0:13, Landungen 1, 14,7 NM  (Simulation: zählt \
         in keiner Summe)",
        "  Summe ohne Simulation: Flüge 0, Blockzeit 0:00, Flugzeit 0:00, Landungen 0",
    ] {
        assert!(
            logbook.contains(expected),
            "„{expected}“ fehlt in:\n{logbook}"
        );
    }
}

/// CLI-011: Falsche Angaben zu Zwischenlandung, Windvorhersage und Flugplan
/// sind Fehler in einem Satz.
#[test]
fn cli_011_errors_are_plain() {
    let plan = |more: &[&str]| {
        let mut arguments = vec!["--tas", "110"];
        arguments.extend_from_slice(more);
        arguments.extend_from_slice(&["EDAZ", "EDAK", "EDDC"]);
        ofd_with_data("plan", &arguments)
    };
    // Ein Platz, der nicht an der Route liegt: falscher Aufruf.
    let unknown = plan(&["--stop", "EDAB"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(stderr(&unknown).contains("--stop: „EDAB“ ist kein Wegpunkt der Route"));
    let twice = plan(&["--stop", "EDAK", "--stop", "edak=10"]);
    assert_eq!(twice.status.code(), Some(2));
    assert!(stderr(&twice).contains("--stop nennt „EDAK“ zweimal"));
    let garbled = plan(&["--stop", "EDAK=bald"]);
    assert_eq!(garbled.status.code(), Some(2));
    assert!(stderr(&garbled).contains("--stop erwartet Kennung"));
    // Am Start oder Ziel landet der Flug ohnehin: Das lehnt der Kern ab.
    let at_start = plan(&["--stop", "EDAZ"]);
    assert_eq!(at_start.status.code(), Some(1));
    assert!(
        stderr(&at_start).contains("zwischen Start und Ziel"),
        "{}",
        stderr(&at_start)
    );
    // Eine Datei, die keine Windvorhersage ist.
    let aircraft = aircraft_path();
    let not_winds = plan(&["--winds", &aircraft]);
    assert_eq!(not_winds.status.code(), Some(1));
    assert!(!stderr(&not_winds).is_empty());
    let missing = plan(&["--winds", "/gibt/es/nicht.json"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(stderr(&missing).contains("/gibt/es/nicht.json"));
    // Ein Ausweichplatz ohne ICAO-Ortskennung.
    let alternate = ofd_with_data(
        "fpl",
        &["--tas", "110", "--alternate", "Wiese", "EDAZ", "EDDC"],
    );
    assert_eq!(alternate.status.code(), Some(1));
    assert!(!stderr(&alternate).is_empty());
    // Eine Flugzeugdatei mit einer Ausrüstung, die es nicht gibt.
    let dir = std::env::temp_dir().join(format!("ofd-cli-fpl-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("flugzeug.json");
    std::fs::write(
        &file,
        r#"{"name": "Falsch", "cruise_speed": 100,
            "flight_plan": {"type": "C172", "equipment": "Q9", "surveillance": "S"}}"#,
    )
    .unwrap();
    let equipment = ofd_with_data(
        "fpl",
        &["--aircraft", file.to_str().unwrap(), "EDAZ", "EDDC"],
    );
    assert_eq!(equipment.status.code(), Some(1));
    assert!(
        stderr(&equipment).contains("gibt es in Feld 10a (Funk und Navigation) nicht"),
        "{}",
        stderr(&equipment)
    );
    std::fs::write(
        &file,
        r#"{"name": "Falsch", "flight_plan": {"type": "C172", "jackets": ["gelb"]}}"#,
    )
    .unwrap();
    let jackets = ofd_with_data(
        "fpl",
        &["--aircraft", file.to_str().unwrap(), "EDAZ", "EDDC"],
    );
    assert_eq!(jackets.status.code(), Some(1));
    assert!(
        stderr(&jackets).contains("„jackets“ kennt light, fluorescein, uhf, vhf"),
        "{}",
        stderr(&jackets)
    );
}
