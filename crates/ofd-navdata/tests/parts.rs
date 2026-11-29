//! Tests für das Teilen großer Paketdateien (NAV-012).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};

use ofd_navdata::{
    CalendarDate, MANIFEST_FILE, Manifest, PackageError, PackageSource, PartList, SIGNATURE_FILE,
    join_parts, join_parts_removing, open_package, public_key, read_part_list, sign_package,
    split_file,
};

const KEY: [u8; 32] = [7; 32];

/// Ein frischer, leerer Ordner für einen Test.
fn fresh_dir(name: &str) -> PathBuf {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    directory
}

/// Bytes, die sich nicht nach wenigen Zeichen wiederholen.
fn content(length: usize) -> Vec<u8> {
    (0..length)
        .map(|index| u8::try_from((index * 31 + index / 251) % 256).unwrap())
        .collect()
}

/// Legt `karte.bin` mit `length` Byte an und teilt sie in Teile zu 1000 Byte.
fn split_fixture(name: &str, length: usize) -> (PathBuf, PathBuf, PartList) {
    let source_dir = fresh_dir(&format!("{name}-quelle"));
    let parts_dir = fresh_dir(&format!("{name}-teile"));
    let source = source_dir.join("karte.bin");
    std::fs::write(&source, content(length)).unwrap();
    let list = split_file(&source, &parts_dir, 1000).unwrap();
    (source, parts_dir, list)
}

fn list_path(parts_dir: &Path) -> PathBuf {
    parts_dir.join("karte.bin.teile.json")
}

/// NAV-012: Teilen und Zusammensetzen ergibt Byte für Byte dieselbe Datei.
#[test]
fn nav_012_split_and_join_round_trip() {
    let (source, parts_dir, list) = split_fixture("nav-012-hin-und-zurueck", 2500);
    assert_eq!(list.file, "karte.bin");
    assert_eq!(list.bytes, 2500);
    let sizes: Vec<u64> = list.parts.iter().map(|part| part.bytes).collect();
    assert_eq!(sizes, [1000, 1000, 500]);
    let names: Vec<&str> = list.parts.iter().map(|part| part.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "karte.bin.teil-000",
            "karte.bin.teil-001",
            "karte.bin.teil-002"
        ]
    );
    assert_eq!(
        read_part_list(&parts_dir, "karte.bin.teile.json").unwrap(),
        list
    );

    let target = parts_dir.join("karte.bin");
    let joined = join_parts(&parts_dir, "karte.bin.teile.json", &target).unwrap();
    assert_eq!(joined, list);
    assert_eq!(
        std::fs::read(&target).unwrap(),
        std::fs::read(&source).unwrap()
    );
}

/// NAV-012: Passt die Datei genau in ganze Teile, entsteht kein leeres Teil;
/// eine Datei unter der Teilgröße bleibt ein einziges Teil.
#[test]
fn nav_012_part_boundaries() {
    let (_, _, exact) = split_fixture("nav-012-genau", 2000);
    let sizes: Vec<u64> = exact.parts.iter().map(|part| part.bytes).collect();
    assert_eq!(sizes, [1000, 1000]);

    let (_, _, small) = split_fixture("nav-012-klein", 999);
    let sizes: Vec<u64> = small.parts.iter().map(|part| part.bytes).collect();
    assert_eq!(sizes, [999]);

    let (_, _, one_more) = split_fixture("nav-012-eins-mehr", 1001);
    let sizes: Vec<u64> = one_more.parts.iter().map(|part| part.bytes).collect();
    assert_eq!(sizes, [1000, 1]);
}

/// NAV-012: Ein Paket, dessen Datei in Teilen ankommt, besteht nach dem
/// Zusammensetzen die normale Paketprüfung.
#[test]
fn nav_012_joined_file_passes_package_check() {
    let package = fresh_dir("nav-012-paket");
    std::fs::write(package.join("karte.bin"), content(4321)).unwrap();
    let day = CalendarDate::new(2026, 11, 29).unwrap();
    let manifest = Manifest::describe(
        &package,
        "DE",
        "2026-11-29.1",
        day,
        vec![PackageSource {
            name: "Testquelle".to_owned(),
            as_of: day,
            license: "frei erfunden".to_owned(),
            attribution: "Testquelle".to_owned(),
        }],
        &["karte.bin"],
    )
    .unwrap();
    sign_package(&package, &manifest, &KEY).unwrap();

    // So liegt das Paket in der Ablage: Manifest, Signatur, Liste und Teile.
    let upload = fresh_dir("nav-012-ablage");
    split_file(&package.join("karte.bin"), &upload, 1000).unwrap();
    for name in [MANIFEST_FILE, SIGNATURE_FILE] {
        std::fs::copy(package.join(name), upload.join(name)).unwrap();
    }

    let trusted = [public_key(&KEY)];
    assert!(matches!(
        open_package(&upload, &trusted),
        Err(PackageError::Io { .. })
    ));
    join_parts(&upload, "karte.bin.teile.json", &upload.join("karte.bin")).unwrap();
    assert_eq!(open_package(&upload, &trusted).unwrap(), manifest);
}

/// NAV-012: Ein beschädigtes Teil wird benannt, und es bleibt keine falsche
/// Datei liegen.
#[test]
fn nav_012_damaged_part_is_named_and_target_removed() {
    let (_, parts_dir, _) = split_fixture("nav-012-beschaedigt", 2500);
    let damaged = parts_dir.join("karte.bin.teil-001");
    let mut bytes = std::fs::read(&damaged).unwrap();
    bytes[500] ^= 0x01;
    std::fs::write(&damaged, bytes).unwrap();

    let target = parts_dir.join("karte.bin");
    assert_eq!(
        join_parts(&parts_dir, "karte.bin.teile.json", &target),
        Err(PackageError::ChecksumMismatch {
            path: "karte.bin.teil-001".to_owned()
        })
    );
    assert!(!target.exists());
}

/// NAV-012: Ein zu kurzes, zu langes oder fehlendes Teil fällt auf.
#[test]
fn nav_012_wrong_size_or_missing_part() {
    let (_, parts_dir, _) = split_fixture("nav-012-groesse", 2500);
    let target = parts_dir.join("karte.bin");
    let last = parts_dir.join("karte.bin.teil-002");
    let original = std::fs::read(&last).unwrap();

    std::fs::write(&last, &original[..499]).unwrap();
    assert_eq!(
        join_parts(&parts_dir, "karte.bin.teile.json", &target),
        Err(PackageError::SizeMismatch {
            path: "karte.bin.teil-002".to_owned(),
            expected: 500,
            found: 499
        })
    );
    assert!(!target.exists());

    let mut longer = original.clone();
    longer.push(0);
    std::fs::write(&last, longer).unwrap();
    assert_eq!(
        join_parts(&parts_dir, "karte.bin.teile.json", &target),
        Err(PackageError::SizeMismatch {
            path: "karte.bin.teil-002".to_owned(),
            expected: 500,
            found: 501
        })
    );
    assert!(!target.exists());

    std::fs::remove_file(&last).unwrap();
    assert!(matches!(
        join_parts(&parts_dir, "karte.bin.teile.json", &target),
        Err(PackageError::Io { .. })
    ));
    assert!(!target.exists());
}

/// NAV-012: Vertauschte Teile ergeben nicht die Datei und werden abgelehnt.
#[test]
fn nav_012_swapped_parts_are_rejected() {
    let (_, parts_dir, _) = split_fixture("nav-012-vertauscht", 3000);
    let first = parts_dir.join("karte.bin.teil-000");
    let second = parts_dir.join("karte.bin.teil-001");
    let first_bytes = std::fs::read(&first).unwrap();
    std::fs::copy(&second, &first).unwrap();
    std::fs::write(&second, first_bytes).unwrap();
    assert_eq!(
        join_parts(
            &parts_dir,
            "karte.bin.teile.json",
            &parts_dir.join("karte.bin")
        ),
        Err(PackageError::ChecksumMismatch {
            path: "karte.bin.teil-000".to_owned()
        })
    );
}

/// NAV-012: Eine Liste, die aus dem Ordner herausführt oder in sich nicht
/// stimmt, wird nicht benutzt.
#[test]
fn nav_012_untrustworthy_list_is_rejected() {
    let (_, parts_dir, _) = split_fixture("nav-012-liste", 2500);
    let original = std::fs::read_to_string(list_path(&parts_dir)).unwrap();
    let target = parts_dir.join("ziel.bin");
    let try_with = |text: String| {
        std::fs::write(list_path(&parts_dir), text).unwrap();
        let result = join_parts(&parts_dir, "karte.bin.teile.json", &target);
        assert!(!target.exists());
        result
    };

    assert_eq!(
        try_with(original.replace("karte.bin.teil-001", "../karte.bin.teil-001")),
        Err(PackageError::UnsafePath {
            path: "../karte.bin.teil-001".to_owned()
        })
    );
    assert_eq!(
        try_with(original.replace("karte.bin.teil-001", "/etc/hosts")),
        Err(PackageError::UnsafePath {
            path: "/etc/hosts".to_owned()
        })
    );
    for (old, new) in [
        ("\"bytes\": 2500", "\"bytes\": 2501"),
        ("karte.bin.teil-001", "karte.bin.teil-000"),
        ("\"format\": 1", "\"format\": 2"),
        ("\"bytes\": 500", "\"bytes\": 500, \"extra\": true"),
        ("\"bytes\": 500", "\"bytes\": 0"),
    ] {
        assert!(original.contains(old), "{old}");
        assert!(
            matches!(
                try_with(original.replace(old, new)),
                Err(PackageError::PartListMalformed { .. })
            ),
            "{old} -> {new}"
        );
    }
    assert!(matches!(
        try_with("{".to_owned()),
        Err(PackageError::PartListMalformed { .. })
    ));
    assert_eq!(
        join_parts(&parts_dir, "../karte.bin.teile.json", &target),
        Err(PackageError::UnsafePath {
            path: "../karte.bin.teile.json".to_owned()
        })
    );
}

/// NAV-012: Weder Teilen noch Zusammensetzen überschreibt eine vorhandene
/// Datei.
#[test]
fn nav_012_nothing_is_overwritten() {
    let (source, parts_dir, _) = split_fixture("nav-012-ueberschreiben", 2500);
    assert!(matches!(
        split_file(&source, &parts_dir, 1000),
        Err(PackageError::Io { .. })
    ));
    let target = parts_dir.join("karte.bin");
    std::fs::write(&target, b"schon da").unwrap();
    assert!(matches!(
        join_parts(&parts_dir, "karte.bin.teile.json", &target),
        Err(PackageError::Io { .. })
    ));
    assert_eq!(std::fs::read(&target).unwrap(), b"schon da");

    let empty_dir = fresh_dir("nav-012-leer");
    std::fs::write(empty_dir.join("leer.bin"), b"").unwrap();
    assert!(matches!(
        split_file(&empty_dir.join("leer.bin"), &empty_dir, 1000),
        Err(PackageError::PartListMalformed { .. })
    ));
    assert!(matches!(
        split_file(&source, &fresh_dir("nav-012-null"), 0),
        Err(PackageError::PartListMalformed { .. })
    ));
}

/// MAP-007: Beim Zusammensetzen auf dem Gerät verschwindet jedes Teil, sobald
/// es in der Datei steht; das Ergebnis ist Byte für Byte die Quelle.
#[test]
fn map_007_join_removing_frees_the_parts() {
    let (source, parts_dir, list) = split_fixture("map-007-teile-raeumen", 2500);
    let target = parts_dir.join("karte.bin");
    let joined = join_parts_removing(&parts_dir, "karte.bin.teile.json", &target).unwrap();
    assert_eq!(joined, list);
    assert_eq!(
        std::fs::read(&target).unwrap(),
        std::fs::read(&source).unwrap()
    );
    for part in &list.parts {
        assert!(!parts_dir.join(&part.name).exists(), "{}", part.name);
    }
    assert!(list_path(&parts_dir).exists());
}

/// MAP-007: Ist ein Teil beschädigt, bleibt kein halbes Ziel liegen. Nur das
/// beschädigte Teil wird entfernt, damit es neu geladen wird; die guten
/// bleiben.
#[test]
fn map_007_damaged_part_is_removed_and_good_parts_stay() {
    let (_, parts_dir, _) = split_fixture("map-007-teil-beschaedigt", 2500);
    let damaged = parts_dir.join("karte.bin.teil-001");
    let mut bytes = std::fs::read(&damaged).unwrap();
    bytes[500] ^= 0x01;
    std::fs::write(&damaged, bytes).unwrap();

    let target = parts_dir.join("karte.bin");
    assert_eq!(
        join_parts_removing(&parts_dir, "karte.bin.teile.json", &target),
        Err(PackageError::ChecksumMismatch {
            path: "karte.bin.teil-001".to_owned()
        })
    );
    assert!(!target.exists());
    assert!(!damaged.exists());
    assert!(parts_dir.join("karte.bin.teil-000").exists());
    assert!(parts_dir.join("karte.bin.teil-002").exists());

    // Ein zu kurzes Teil ebenso.
    std::fs::write(parts_dir.join("karte.bin.teil-001"), vec![0_u8; 999]).unwrap();
    assert_eq!(
        join_parts_removing(&parts_dir, "karte.bin.teile.json", &target),
        Err(PackageError::SizeMismatch {
            path: "karte.bin.teil-001".to_owned(),
            expected: 1000,
            found: 999
        })
    );
    assert!(!target.exists());
    assert!(parts_dir.join("karte.bin.teil-000").exists());

    // Fehlt ein Teil ganz, bleibt ebenfalls alles andere liegen.
    assert!(matches!(
        join_parts_removing(&parts_dir, "karte.bin.teile.json", &target),
        Err(PackageError::Io { .. })
    ));
    assert!(!target.exists());
    assert!(parts_dir.join("karte.bin.teil-002").exists());
}
