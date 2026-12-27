//! Datenpakete, denen die App vertraut.
//!
//! Die Pipeline signiert jedes Paket (Navigationsdaten, Karte, Gelände) mit
//! einem geheimen Schlüssel, der nie im Repository und nie in der App liegt.
//! Hier steht der öffentliche Teil. Ein Paket wird nur benutzt, wenn seine
//! Signatur zu einem dieser Schlüssel passt und jede Datei ihre Prüfsumme
//! hat.
//!
//! Es gibt zwei Arten von Schlüsseln (NAV-017):
//!
//! - [`TRUSTED_PACKAGE_KEYS`] gelten für jedes Paket. Ihr geheimer Teil
//!   liegt beim Maintainer, der Pakete von Hand baut.
//! - [`RUN_PACKAGE_KEYS`] gehören dem Lauf ohne Mensch. Sein geheimer Teil
//!   liegt bei dem Dienst, der den Lauf ausführt, also auf einem fremden
//!   Rechner. Deshalb gilt er nur für Pakete, die sich oft ändern und klein
//!   sind: Navigationsdaten, Luftfahrtlayer und NOTAMs ([`RUN_KEY_FILES`]).
//!   Eine Karte oder ein Geländepaket mit dieser Signatur lehnt die App ab.
//!
//! Einen Schlüssel ablösen: den neuen hier ergänzen, mit einer App-Version
//! ausliefern, danach erst Pakete mit dem neuen Schlüssel signieren. Der alte
//! bleibt stehen, solange noch Pakete von ihm im Umlauf sind.

use std::path::Path;

use ofd_navdata::{FileCheck, Manifest, PackageError, open_package_with, read_signed_manifest};

use crate::library::AERO_LAYER_FILE;
use crate::notams::NOTAM_FILE;
use crate::state::NAVDATA_FILE;

/// Öffentliche Schlüssel der Pipeline als 64 Hex-Zeichen, der aktuelle
/// zuerst. Der zugehörige geheime Schlüssel wurde am 29.11.2026 erzeugt.
pub const TRUSTED_PACKAGE_KEYS: [&str; 1] =
    ["44e50767489e0d44eaf5e25a2ce2e7b6b6e61d24a4728805ad9b23e9869f9889"];

/// Öffentliche Schlüssel des Laufs ohne Mensch als 64 Hex-Zeichen. Sie
/// gelten nur für Pakete, die ausschließlich Dateien aus [`RUN_KEY_FILES`]
/// enthalten. Der zugehörige geheime Schlüssel wurde am 27.12.2026 auf dem
/// Rechner des Maintainers erzeugt (`tools/notam/lauf-einrichten.sh`) und
/// liegt als Geheimnis beim Lauf.
pub const RUN_PACKAGE_KEYS: [&str; 1] =
    ["de758558024f9850c28d47af0b4c7bd7da37a9023ebbf961d2e4bfca6d99c130"];

/// Die Dateien, für die ein Schlüssel aus [`RUN_PACKAGE_KEYS`] gilt.
pub const RUN_KEY_FILES: [&str; 3] = [NAVDATA_FILE, AERO_LAYER_FILE, NOTAM_FILE];

/// Die Schlüssel aus [`TRUSTED_PACKAGE_KEYS`] als Bytes.
pub fn trusted_package_keys() -> Result<Vec<[u8; 32]>, PackageError> {
    TRUSTED_PACKAGE_KEYS
        .iter()
        .map(|hex| parse_public_key(hex))
        .collect()
}

/// Die Schlüssel aus [`RUN_PACKAGE_KEYS`] als Bytes.
pub fn run_package_keys() -> Result<Vec<[u8; 32]>, PackageError> {
    RUN_PACKAGE_KEYS
        .iter()
        .map(|hex| parse_public_key(hex))
        .collect()
}

/// Prüft ein Paket gegen die Schlüssel der App und liefert sein Manifest.
/// Erst danach dürfen die Dateien des Pakets benutzt werden.
pub fn open_trusted_package(directory: &Path) -> Result<Manifest, PackageError> {
    open_checked(directory, &trusted_package_keys()?, FileCheck::Full)
}

/// Liest das Manifest eines Pakets, nachdem die Signatur geprüft ist.
/// `trusted_keys` gelten für jedes Paket; zusätzlich gelten die Schlüssel
/// des Laufs für die Pakete, die er signieren darf. Die Dateien selbst sind
/// damit noch nicht geprüft.
pub fn read_manifest(
    directory: &Path,
    trusted_keys: &[[u8; 32]],
) -> Result<Manifest, PackageError> {
    read_manifest_with(directory, trusted_keys, &run_package_keys()?)
}

/// Prüft ein Paket und liefert sein Manifest: Signatur wie bei
/// [`read_manifest`], dazu Größe und, je nach `check`, Prüfsumme jeder
/// Datei. Erst nach `Ok` dürfen die Dateien des Pakets benutzt werden.
pub fn open_checked(
    directory: &Path,
    trusted_keys: &[[u8; 32]],
    check: FileCheck,
) -> Result<Manifest, PackageError> {
    open_checked_with(directory, trusted_keys, &run_package_keys()?, check)
}

/// Wie [`read_manifest`], mit den Schlüsseln des Laufs als Angabe. Für
/// Tests und Werkzeuge; die App benutzt [`read_manifest`].
///
/// Passt die Signatur zu einem Schlüssel aus `trusted_keys`, gilt das
/// Paket ohne Einschränkung. Passt sie nur zu einem Schlüssel aus
/// `run_keys`, muss jede Datei des Manifests in [`RUN_KEY_FILES`] stehen;
/// sonst endet der Aufruf mit [`PackageError::KeyNotAllowed`].
pub fn read_manifest_with(
    directory: &Path,
    trusted_keys: &[[u8; 32]],
    run_keys: &[[u8; 32]],
) -> Result<Manifest, PackageError> {
    let by_any_key = if trusted_keys.is_empty() {
        Err(PackageError::NoTrustedKey)
    } else {
        read_signed_manifest(directory, trusted_keys)
    };
    match by_any_key {
        Err(PackageError::SignatureInvalid | PackageError::NoTrustedKey)
            if !run_keys.is_empty() =>
        {
            let manifest = read_signed_manifest(directory, run_keys)?;
            match manifest
                .files
                .iter()
                .find(|file| !RUN_KEY_FILES.contains(&file.path.as_str()))
            {
                Some(outside) => Err(PackageError::KeyNotAllowed {
                    path: outside.path.clone(),
                }),
                None => Ok(manifest),
            }
        }
        other => other,
    }
}

/// Wie [`open_checked`], mit den Schlüsseln des Laufs als Angabe. Für Tests
/// und Werkzeuge; die App benutzt [`open_checked`].
pub fn open_checked_with(
    directory: &Path,
    trusted_keys: &[[u8; 32]],
    run_keys: &[[u8; 32]],
    check: FileCheck,
) -> Result<Manifest, PackageError> {
    // Zuerst entscheidet sich, ob der Schlüssel für dieses Paket gilt. Die
    // Dateien prüft danach dieselbe Stelle wie immer; sie liest Manifest
    // und Signatur dafür noch einmal.
    read_manifest_with(directory, trusted_keys, run_keys)?;
    let mut keys = trusted_keys.to_vec();
    keys.extend_from_slice(run_keys);
    open_package_with(directory, &keys, check)
}

/// Liest einen öffentlichen Schlüssel aus 64 Hex-Zeichen.
pub fn parse_public_key(hex: &str) -> Result<[u8; 32], PackageError> {
    if hex.len() != 64 || !hex.is_ascii() {
        return Err(PackageError::InvalidKey);
    }
    let mut key = [0_u8; 32];
    let (pairs, _) = hex.as_bytes().as_chunks::<2>();
    for (slot, pair) in key.iter_mut().zip(pairs) {
        let digits = std::str::from_utf8(pair).map_err(|_| PackageError::InvalidKey)?;
        *slot = u8::from_str_radix(digits, 16).map_err(|_| PackageError::InvalidKey)?;
    }
    Ok(key)
}

#[cfg(test)]
mod tests {
    use ofd_navdata::PackageError;

    use super::{TRUSTED_PACKAGE_KEYS, parse_public_key, trusted_package_keys};

    /// NAV-006: Die hinterlegten Schlüssel sind lesbar und verschieden.
    #[test]
    fn nav_006_trusted_keys_are_well_formed() {
        let keys = trusted_package_keys().unwrap();
        assert_eq!(keys.len(), TRUSTED_PACKAGE_KEYS.len());
        assert!(!keys.is_empty());
        for (index, key) in keys.iter().enumerate() {
            assert!(keys.iter().skip(index + 1).all(|other| other != key));
            assert!(key.iter().any(|byte| *byte != 0));
        }
        for bad in [
            "",
            "abc",
            &"zz".repeat(32),
            &"ab".repeat(31),
            &"ä".repeat(32),
        ] {
            assert_eq!(
                parse_public_key(bad),
                Err(PackageError::InvalidKey),
                "{bad}"
            );
        }
    }
}
