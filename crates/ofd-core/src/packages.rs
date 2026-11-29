//! Datenpakete, denen die App vertraut.
//!
//! Die Pipeline signiert jedes Paket (Navigationsdaten, Karte, Gelände) mit
//! einem geheimen Schlüssel, der nie im Repository und nie in der App liegt.
//! Hier steht der öffentliche Teil. Ein Paket wird nur benutzt, wenn seine
//! Signatur zu einem dieser Schlüssel passt und jede Datei ihre Prüfsumme
//! hat.
//!
//! Einen Schlüssel ablösen: den neuen hier ergänzen, mit einer App-Version
//! ausliefern, danach erst Pakete mit dem neuen Schlüssel signieren. Der alte
//! bleibt stehen, solange noch Pakete von ihm im Umlauf sind.

use std::path::Path;

use ofd_navdata::{Manifest, PackageError, open_package};

/// Öffentliche Schlüssel der Pipeline als 64 Hex-Zeichen, der aktuelle
/// zuerst. Der zugehörige geheime Schlüssel wurde am 29.11.2026 erzeugt.
pub const TRUSTED_PACKAGE_KEYS: [&str; 1] =
    ["44e50767489e0d44eaf5e25a2ce2e7b6b6e61d24a4728805ad9b23e9869f9889"];

/// Die Schlüssel aus [`TRUSTED_PACKAGE_KEYS`] als Bytes.
pub fn trusted_package_keys() -> Result<Vec<[u8; 32]>, PackageError> {
    TRUSTED_PACKAGE_KEYS
        .iter()
        .map(|hex| parse_public_key(hex))
        .collect()
}

/// Prüft ein Paket gegen die Schlüssel der App und liefert sein Manifest.
/// Erst danach dürfen die Dateien des Pakets benutzt werden.
pub fn open_trusted_package(directory: &Path) -> Result<Manifest, PackageError> {
    open_package(directory, &trusted_package_keys()?)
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
