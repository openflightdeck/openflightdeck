//! Signierte Datenpakete (NAV-006).
//!
//! Ein Paket ist ein Ordner mit Datendateien, einem Manifest und dessen
//! Signatur:
//!
//! ```text
//! paket/
//!   manifest.json   Region, Version, Quellen mit Datenstand, Dateien mit Prüfsumme
//!   manifest.sig    Ed25519-Signatur über die Bytes von manifest.json, als Hex
//!   navdata.sqlite  und weitere Dateien, die das Manifest aufführt
//! ```
//!
//! [`open_package`] prüft in dieser Reihenfolge und bricht beim ersten Fehler
//! ab:
//!
//! 1. Die Signatur passt zu den Bytes des Manifests und zu einem der
//!    Schlüssel, denen die App vertraut. Erst danach wird das Manifest
//!    überhaupt gelesen; unsignierter Inhalt erreicht den JSON-Parser nicht.
//! 2. Das Manifest hat die bekannte Form und nennt mindestens eine Quelle mit
//!    Datenstand und mindestens eine Datei.
//! 3. Jede aufgeführte Datei liegt im Ordner und hat die angegebene Größe und
//!    SHA-256-Prüfsumme.
//!
//! Der geheime Schlüssel liegt nur bei der Pipeline. Die App kennt den
//! öffentlichen Schlüssel; mehrere sind möglich, damit ein Schlüssel
//! abgelöst werden kann.

use std::fmt;
use std::fs::File;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::CalendarDate;

/// Version des Paketformats, die diese Fassung schreibt und liest.
pub const PACKAGE_FORMAT: u32 = 1;
/// Name der Manifestdatei im Paket.
pub const MANIFEST_FILE: &str = "manifest.json";
/// Name der Signaturdatei im Paket.
pub const SIGNATURE_FILE: &str = "manifest.sig";

/// Größte Manifestdatei, die gelesen wird (1 MiB).
const MAX_MANIFEST_BYTES: u64 = 1 << 20;

/// Fehler beim Bauen oder Prüfen eines Pakets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageError {
    /// Eine Datei ließ sich nicht lesen oder schreiben.
    Io {
        /// Betroffene Datei.
        path: PathBuf,
        /// Meldung des Betriebssystems.
        detail: String,
    },
    /// Die Signaturdatei hat nicht die Form von 128 Hex-Zeichen.
    SignatureMalformed,
    /// Die Signatur passt zu keinem vertrauenswürdigen Schlüssel. Das Manifest
    /// wurde verändert oder stammt nicht von der Pipeline.
    SignatureInvalid,
    /// Es wurde kein Schlüssel angegeben, dem vertraut wird.
    NoTrustedKey,
    /// Die Signatur stammt von einem Schlüssel, der nur für bestimmte
    /// Dateien gilt, und das Paket enthält eine andere.
    KeyNotAllowed {
        /// Die Datei, für die der Schlüssel nicht gilt.
        path: String,
    },
    /// Ein Schlüssel hat nicht die richtige Form.
    InvalidKey,
    /// Das Manifest ist trotz gültiger Signatur nicht lesbar oder
    /// unvollständig.
    ManifestMalformed {
        /// Was nicht stimmt.
        detail: String,
    },
    /// Das Paket hat ein Format, das diese Fassung nicht kennt.
    UnsupportedFormat {
        /// Formatversion im Manifest.
        found: u32,
    },
    /// Ein Dateiname im Manifest führt aus dem Paketordner heraus.
    UnsafePath {
        /// Der Name im Manifest.
        path: String,
    },
    /// Eine Datei hat nicht die Größe aus dem Manifest.
    SizeMismatch {
        /// Der Name im Manifest.
        path: String,
        /// Größe laut Manifest in Byte.
        expected: u64,
        /// Tatsächliche Größe in Byte.
        found: u64,
    },
    /// Eine Datei hat nicht die Prüfsumme aus dem Manifest.
    ChecksumMismatch {
        /// Der Name im Manifest.
        path: String,
    },
    /// Die Liste der Teile einer geteilten Datei ist nicht lesbar oder in
    /// sich nicht stimmig.
    PartListMalformed {
        /// Was nicht stimmt.
        detail: String,
    },
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, detail } => write!(f, "{}: {detail}", path.display()),
            Self::SignatureMalformed => write!(f, "Signaturdatei hat nicht die erwartete Form"),
            Self::SignatureInvalid => write!(f, "Signatur des Pakets ist ungültig"),
            Self::NoTrustedKey => write!(f, "kein vertrauenswürdiger Schlüssel angegeben"),
            Self::KeyNotAllowed { path } => write!(
                f,
                "der Schlüssel dieses Pakets gilt nicht für die Datei „{path}“"
            ),
            Self::InvalidKey => write!(f, "Schlüssel hat nicht die richtige Form"),
            Self::ManifestMalformed { detail } => write!(f, "Manifest nicht lesbar: {detail}"),
            Self::UnsupportedFormat { found } => write!(
                f,
                "Paketformat {found} wird nicht unterstützt, erwartet {PACKAGE_FORMAT}"
            ),
            Self::UnsafePath { path } => {
                write!(f, "Dateiname „{path}“ führt aus dem Paket heraus")
            }
            Self::SizeMismatch {
                path,
                expected,
                found,
            } => write!(f, "{path}: {found} Byte statt {expected}"),
            Self::ChecksumMismatch { path } => write!(f, "{path}: Prüfsumme stimmt nicht"),
            Self::PartListMalformed { detail } => write!(f, "Teileliste nicht lesbar: {detail}"),
        }
    }
}

impl std::error::Error for PackageError {}

/// Eine Datenquelle des Pakets. Gehört in die Anzeige des Datenstands und in
/// die Credits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageSource {
    /// Name der Quelle, z.B. „openAIP“.
    pub name: String,
    /// Datenstand: der Tag, an dem die Daten geholt wurden.
    pub as_of: CalendarDate,
    /// Lizenz der Daten, z.B. „CC BY-NC 4.0“.
    pub license: String,
    /// Text der Namensnennung, wie die Quelle ihn verlangt.
    pub attribution: String,
}

/// Eine Datei des Pakets mit Größe und Prüfsumme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageFile {
    /// Name relativ zum Paketordner.
    pub path: String,
    /// Größe in Byte.
    pub bytes: u64,
    /// SHA-256 als 64 kleine Hex-Zeichen.
    pub sha256: String,
}

/// Inhalt eines Pakets: was es ist, woher die Daten stammen und welche
/// Dateien dazugehören.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Manifest {
    /// Region, z.B. „DE“.
    pub region: String,
    /// Version des Pakets, z.B. „2026-11-28.1“.
    pub version: String,
    /// Tag, an dem das Paket gebaut wurde.
    pub created: CalendarDate,
    /// Quellen der Daten, mindestens eine.
    pub sources: Vec<PackageSource>,
    /// Dateien des Pakets, mindestens eine.
    pub files: Vec<PackageFile>,
}

impl Manifest {
    /// Baut ein Manifest für die Dateien `file_names` im Ordner `directory`
    /// und berechnet dabei Größe und Prüfsumme jeder Datei.
    pub fn describe(
        directory: &Path,
        region: &str,
        version: &str,
        created: CalendarDate,
        sources: Vec<PackageSource>,
        file_names: &[&str],
    ) -> Result<Self, PackageError> {
        let mut files = Vec::with_capacity(file_names.len());
        for name in file_names {
            let path = safe_path(directory, name)?;
            let (bytes, sha256) = digest_file(&path)?;
            files.push(PackageFile {
                path: (*name).to_owned(),
                bytes,
                sha256,
            });
        }
        let manifest = Self {
            region: region.to_owned(),
            version: version.to_owned(),
            created,
            sources,
            files,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    /// Ältester Datenstand unter den Quellen. Nach ihm richtet sich die
    /// Anzeige „Daten vom …“.
    #[must_use]
    pub fn oldest_data(&self) -> Option<CalendarDate> {
        self.sources.iter().map(|source| source.as_of).min()
    }

    fn validate(&self) -> Result<(), PackageError> {
        let malformed = |detail: &str| {
            Err(PackageError::ManifestMalformed {
                detail: detail.to_owned(),
            })
        };
        if self.region.trim().is_empty() || self.version.trim().is_empty() {
            return malformed("Region oder Version fehlt");
        }
        if self.sources.is_empty() {
            return malformed("keine Quelle angegeben");
        }
        if self
            .sources
            .iter()
            .any(|source| source.name.trim().is_empty())
        {
            return malformed("Quelle ohne Namen");
        }
        if self.files.is_empty() {
            return malformed("keine Datei angegeben");
        }
        for (index, file) in self.files.iter().enumerate() {
            let valid_checksum = file.sha256.len() == 64
                && file
                    .sha256
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
            if !valid_checksum {
                return malformed("Prüfsumme ist kein SHA-256 in Hex");
            }
            if self
                .files
                .iter()
                .take(index)
                .any(|earlier| earlier.path == file.path)
            {
                return malformed("Datei doppelt aufgeführt");
            }
        }
        Ok(())
    }

    fn to_json(&self) -> Result<String, PackageError> {
        let raw = RawManifest {
            format: PACKAGE_FORMAT,
            region: self.region.clone(),
            version: self.version.clone(),
            created: self.created.to_string(),
            sources: self
                .sources
                .iter()
                .map(|source| RawSource {
                    name: source.name.clone(),
                    as_of: source.as_of.to_string(),
                    license: source.license.clone(),
                    attribution: source.attribution.clone(),
                })
                .collect(),
            files: self
                .files
                .iter()
                .map(|file| RawFile {
                    path: file.path.clone(),
                    bytes: file.bytes,
                    sha256: file.sha256.clone(),
                })
                .collect(),
        };
        serde_json::to_string_pretty(&raw).map_err(|err| PackageError::ManifestMalformed {
            detail: err.to_string(),
        })
    }

    fn from_json(bytes: &[u8]) -> Result<Self, PackageError> {
        let malformed = |detail: String| PackageError::ManifestMalformed { detail };
        // Erst nur die Formatversion lesen: Ein neueres Format darf andere
        // Felder haben und soll als „nicht unterstützt“ gemeldet werden.
        let probe: FormatProbe =
            serde_json::from_slice(bytes).map_err(|err| malformed(err.to_string()))?;
        if probe.format != PACKAGE_FORMAT {
            return Err(PackageError::UnsupportedFormat {
                found: probe.format,
            });
        }
        let raw: RawManifest =
            serde_json::from_slice(bytes).map_err(|err| malformed(err.to_string()))?;
        let date = |text: &str| CalendarDate::parse(text).map_err(|err| malformed(err.to_string()));
        let manifest = Self {
            region: raw.region,
            version: raw.version,
            created: date(&raw.created)?,
            sources: raw
                .sources
                .into_iter()
                .map(|source| {
                    Ok(PackageSource {
                        as_of: date(&source.as_of)?,
                        name: source.name,
                        license: source.license,
                        attribution: source.attribution,
                    })
                })
                .collect::<Result<Vec<_>, PackageError>>()?,
            files: raw
                .files
                .into_iter()
                .map(|file| PackageFile {
                    path: file.path,
                    bytes: file.bytes,
                    sha256: file.sha256,
                })
                .collect(),
        };
        manifest.validate()?;
        Ok(manifest)
    }
}

#[derive(Deserialize)]
struct FormatProbe {
    format: u32,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawManifest {
    format: u32,
    region: String,
    version: String,
    created: String,
    sources: Vec<RawSource>,
    files: Vec<RawFile>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSource {
    name: String,
    as_of: String,
    license: String,
    attribution: String,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    path: String,
    bytes: u64,
    sha256: String,
}

/// Öffentlicher Schlüssel zu einem geheimen Signaturschlüssel. Ihn bekommt
/// die App.
#[must_use]
pub fn public_key(signing_key: &[u8; 32]) -> [u8; 32] {
    SigningKey::from_bytes(signing_key)
        .verifying_key()
        .to_bytes()
}

/// Schreibt Manifest und Signatur in den Paketordner. Läuft nur in der
/// Pipeline; der geheime Schlüssel kommt nie in die App.
pub fn sign_package(
    directory: &Path,
    manifest: &Manifest,
    signing_key: &[u8; 32],
) -> Result<(), PackageError> {
    manifest.validate()?;
    let json = manifest.to_json()?;
    let signature = SigningKey::from_bytes(signing_key).sign(json.as_bytes());
    write_file(&directory.join(MANIFEST_FILE), json.as_bytes())?;
    write_file(
        &directory.join(SIGNATURE_FILE),
        format!("{}\n", hex(&signature.to_bytes())).as_bytes(),
    )
}

/// Wie gründlich die Dateien eines Pakets geprüft werden.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCheck {
    /// Größe und SHA-256 jeder Datei.
    Full,
    /// Größe jeder Datei, SHA-256 aber nur für Dateien bis `full_up_to`
    /// Byte. Gedacht für den Start der App mit Kartendateien von mehreren
    /// Gigabyte, die beim Installieren schon ganz geprüft wurden; die volle
    /// Prüfung läuft dann im Hintergrund nach.
    Quick {
        /// Bis zu dieser Größe in Byte wird die Prüfsumme gerechnet.
        full_up_to: u64,
    },
}

/// Prüft ein Paket und liefert sein Manifest. `trusted_keys` sind die
/// öffentlichen Schlüssel, denen die App vertraut.
///
/// Erst nach `Ok` dürfen die Dateien des Pakets benutzt werden, und nur die,
/// die das Manifest aufführt.
pub fn open_package(directory: &Path, trusted_keys: &[[u8; 32]]) -> Result<Manifest, PackageError> {
    open_package_with(directory, trusted_keys, FileCheck::Full)
}

/// Liest das Manifest eines Pakets, nachdem die Signatur geprüft ist. Die
/// Dateien des Pakets sind damit noch nicht geprüft und dürfen noch nicht
/// benutzt werden; das Manifest sagt aber verlässlich, welche Dateien mit
/// welcher Größe und Prüfsumme dazugehören. Die App braucht das, bevor sie
/// die großen Dateien eines Pakets lädt.
pub fn read_signed_manifest(
    directory: &Path,
    trusted_keys: &[[u8; 32]],
) -> Result<Manifest, PackageError> {
    if trusted_keys.is_empty() {
        return Err(PackageError::NoTrustedKey);
    }
    let manifest_bytes = read_limited(&directory.join(MANIFEST_FILE))?;
    let signature_text = read_limited(&directory.join(SIGNATURE_FILE))?;
    let signature = parse_signature(&signature_text)?;

    let mut verified = false;
    for key in trusted_keys {
        let key = VerifyingKey::from_bytes(key).map_err(|_| PackageError::InvalidKey)?;
        if key.verify_strict(&manifest_bytes, &signature).is_ok() {
            verified = true;
            break;
        }
    }
    if !verified {
        return Err(PackageError::SignatureInvalid);
    }
    let manifest = Manifest::from_json(&manifest_bytes)?;
    for file in &manifest.files {
        safe_path(directory, &file.path)?;
    }
    Ok(manifest)
}

/// Wie [`open_package`], mit wählbarer Gründlichkeit für die Dateien. Die
/// Signatur des Manifests und die Größe jeder Datei werden immer geprüft.
pub fn open_package_with(
    directory: &Path,
    trusted_keys: &[[u8; 32]],
    check: FileCheck,
) -> Result<Manifest, PackageError> {
    let manifest = read_signed_manifest(directory, trusted_keys)?;
    for file in &manifest.files {
        let path = safe_path(directory, &file.path)?;
        let with_checksum = match check {
            FileCheck::Full => true,
            FileCheck::Quick { full_up_to } => file.bytes <= full_up_to,
        };
        let (bytes, sha256) = if with_checksum {
            let (bytes, sha256) = digest_file(&path)?;
            (bytes, Some(sha256))
        } else {
            let metadata = std::fs::metadata(&path).map_err(|err| io_error(&path, &err))?;
            (metadata.len(), None)
        };
        if bytes != file.bytes {
            return Err(PackageError::SizeMismatch {
                path: file.path.clone(),
                expected: file.bytes,
                found: bytes,
            });
        }
        if sha256.is_some_and(|sha256| sha256 != file.sha256) {
            return Err(PackageError::ChecksumMismatch {
                path: file.path.clone(),
            });
        }
    }
    Ok(manifest)
}

/// Pfad einer Paketdatei. Erlaubt sind nur einfache Namen und Unterordner
/// innerhalb des Pakets; Manifest und Signatur selbst sind keine Datendateien.
fn safe_path(directory: &Path, name: &str) -> Result<PathBuf, PackageError> {
    let unsafe_path = || PackageError::UnsafePath {
        path: name.to_owned(),
    };
    if name.is_empty()
        || name.contains('\\')
        || name.contains('\0')
        || name == MANIFEST_FILE
        || name == SIGNATURE_FILE
    {
        return Err(unsafe_path());
    }
    let relative = Path::new(name);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return Err(unsafe_path());
    }
    Ok(directory.join(relative))
}

pub(crate) fn io_error(path: &Path, err: &std::io::Error) -> PackageError {
    PackageError::Io {
        path: path.to_owned(),
        detail: err.to_string(),
    }
}

fn write_file(path: &Path, bytes: &[u8]) -> Result<(), PackageError> {
    std::fs::write(path, bytes).map_err(|err| io_error(path, &err))
}

/// Liest eine kleine Datei ganz, aber höchstens [`MAX_MANIFEST_BYTES`].
pub(crate) fn read_limited(path: &Path) -> Result<Vec<u8>, PackageError> {
    let file = File::open(path).map_err(|err| io_error(path, &err))?;
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|err| io_error(path, &err))?;
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(PackageError::ManifestMalformed {
            detail: format!("{} ist größer als 1 MiB", path.display()),
        });
    }
    Ok(bytes)
}

/// Größe und SHA-256 einer Datei, stückweise gelesen.
fn digest_file(path: &Path) -> Result<(u64, String), PackageError> {
    let mut file = File::open(path).map_err(|err| io_error(path, &err))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    let mut total: u64 = 0;
    loop {
        let read = file.read(&mut buffer).map_err(|err| io_error(path, &err))?;
        if read == 0 {
            break;
        }
        let chunk = buffer.get(..read).unwrap_or_default();
        hasher.update(chunk);
        total = total.saturating_add(chunk.len() as u64);
    }
    Ok((total, hex(&hasher.finalize())))
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        // In einen String zu schreiben kann nicht fehlschlagen.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

fn parse_signature(text: &[u8]) -> Result<Signature, PackageError> {
    let text = std::str::from_utf8(text)
        .map_err(|_| PackageError::SignatureMalformed)?
        .trim();
    if text.len() != 128 || !text.is_ascii() {
        return Err(PackageError::SignatureMalformed);
    }
    let mut bytes = [0_u8; 64];
    let (pairs, _) = text.as_bytes().as_chunks::<2>();
    for (slot, pair) in bytes.iter_mut().zip(pairs) {
        let digits = std::str::from_utf8(pair).map_err(|_| PackageError::SignatureMalformed)?;
        *slot = u8::from_str_radix(digits, 16).map_err(|_| PackageError::SignatureMalformed)?;
    }
    Ok(Signature::from_bytes(&bytes))
}
