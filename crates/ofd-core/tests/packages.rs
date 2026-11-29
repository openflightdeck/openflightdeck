//! Tests für die Paketprüfung der App (NAV-006).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use ofd_core::packages::open_trusted_package;
use ofd_navdata::{CalendarDate, Manifest, PackageError, PackageSource, sign_package};

/// NAV-006: Ein Paket, das jemand anderes signiert hat, nimmt die App nicht
/// an, auch wenn es in sich stimmig ist.
#[test]
fn nav_006_app_rejects_packages_from_other_signers() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nav-006-fremdes-paket");
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).unwrap();
    std::fs::write(directory.join("daten.bin"), b"erfunden").unwrap();
    let day = CalendarDate::new(2026, 11, 29).unwrap();
    let manifest = Manifest::describe(
        &directory,
        "DE",
        "fremd",
        day,
        vec![PackageSource {
            name: "Erfunden".to_owned(),
            as_of: day,
            license: "erfunden".to_owned(),
            attribution: "erfunden".to_owned(),
        }],
        &["daten.bin"],
    )
    .unwrap();
    sign_package(&directory, &manifest, &[3; 32]).unwrap();
    assert_eq!(
        open_trusted_package(&directory),
        Err(PackageError::SignatureInvalid)
    );
}
