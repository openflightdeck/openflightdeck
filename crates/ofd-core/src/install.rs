//! Pakete von der Ablage laden und einrichten (MAP-007).
//!
//! Der Kern lädt selbst nichts aus dem Netz; das tut die App. Er sagt ihr,
//! was zu laden ist, und prüft, was angekommen ist:
//!
//! 1. Die App holt die Liste der Releases von [`CATALOG_URL`];
//!    [`parse_catalog`] liest daraus die neuesten Pakete.
//! 2. Für ein Paket fragt die App mit [`next_step`] wiederholt, welche
//!    Dateien als nächste in den Arbeitsordner gehören. Zuerst sind das
//!    Manifest und Signatur. Erst wenn die Signatur stimmt, nennt der Kern
//!    die großen Dateien, und zwar nach den Angaben im signierten Manifest.
//! 3. Ist alles da, setzt [`install`] geteilte Dateien zusammen, prüft das
//!    ganze Paket und schiebt den Ordner in einem Schritt in die Ablage.
//!
//! In der Ablage liegt damit nie ein halbes Paket: Ein abgebrochener
//! Download bleibt im Arbeitsordner und wird beim nächsten Versuch
//! fortgesetzt.

use std::cmp::Ordering;
use std::path::Path;

use ofd_navdata::{
    FileCheck, MANIFEST_FILE, PackageError, PartList, SIGNATURE_FILE, join_parts_removing,
    open_package_with, read_part_list, read_signed_manifest,
};
use serde::Deserialize;

use crate::command::CoreError;
use crate::library::{InstalledPackage, PackageId, compare_versions};

/// Adresse der Liste aller Releases auf der Ablage.
pub const CATALOG_URL: &str =
    "https://api.github.com/repos/openflightdeck/openflightdeck/releases?per_page=100";

/// Nur Dateien unter dieser Adresse werden geladen.
pub const DOWNLOAD_PREFIX: &str =
    "https://github.com/openflightdeck/openflightdeck/releases/download/";

/// Größte Liste von Releases, die gelesen wird (4 MiB).
const MAX_CATALOG_BYTES: usize = 4 << 20;

/// Ein Paket, wie es auf der Ablage liegt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    /// Welches Paket.
    pub id: PackageId,
    /// Überschrift des Releases.
    pub title: String,
    /// Seine Dateien.
    pub assets: Vec<Asset>,
}

impl Release {
    /// Summe aller Dateien in Byte; so viel wird höchstens geladen.
    #[must_use]
    pub fn total_bytes(&self) -> u64 {
        self.assets
            .iter()
            .fold(0_u64, |sum, asset| sum.saturating_add(asset.bytes))
    }

    fn asset(&self, name: &str) -> Option<&Asset> {
        self.assets.iter().find(|asset| asset.name == name)
    }
}

/// Eine Datei eines Releases.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asset {
    /// Dateiname.
    pub name: String,
    /// Größe in Byte laut Ablage.
    pub bytes: u64,
    /// Adresse zum Laden.
    pub url: String,
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// Liest die Liste der Releases, wie GitHub sie liefert, und behält je Art
/// und Region das neueste Paket.
///
/// Übergangen werden Entwürfe, Releases, deren Name kein Paketname ist, und
/// Releases mit einer Datei, die nicht unter [`DOWNLOAD_PREFIX`] und dem
/// Namen des Releases liegt. Die Liste selbst ist nicht signiert; Vertrauen
/// entsteht erst durch die Prüfung des geladenen Pakets.
pub fn parse_catalog(json: &[u8]) -> Result<Vec<Release>, CoreError> {
    if json.len() > MAX_CATALOG_BYTES {
        return Err(CoreError::Catalog {
            detail: "Liste der Releases ist zu groß".to_owned(),
        });
    }
    let raw: Vec<RawRelease> = serde_json::from_slice(json).map_err(|err| CoreError::Catalog {
        detail: err.to_string(),
    })?;

    let mut newest: Vec<Release> = Vec::new();
    for release in raw {
        if release.draft {
            continue;
        }
        let Some(id) = PackageId::parse(&release.tag_name) else {
            continue;
        };
        let prefix = format!("{DOWNLOAD_PREFIX}{}/", id.name());
        let assets: Option<Vec<Asset>> = release
            .assets
            .into_iter()
            .map(|asset| {
                let expected = format!("{prefix}{}", asset.name);
                let plain = is_plain_name(&asset.name);
                (plain && asset.browser_download_url == expected).then_some(Asset {
                    name: asset.name,
                    bytes: asset.size,
                    url: asset.browser_download_url,
                })
            })
            .collect();
        let Some(assets) = assets else {
            continue;
        };
        let candidate = Release {
            title: release.name.unwrap_or_else(|| id.name()),
            id,
            assets,
        };
        match newest.iter_mut().find(|known| {
            known.id.kind == candidate.id.kind && known.id.region == candidate.id.region
        }) {
            Some(known) => {
                if compare_versions(&candidate.id.version, &known.id.version) == Ordering::Greater {
                    *known = candidate;
                }
            }
            None => newest.push(candidate),
        }
    }
    newest.sort_by(|a, b| {
        a.id.kind
            .cmp(&b.id.kind)
            .then_with(|| a.id.region.cmp(&b.id.region))
    });
    Ok(newest)
}

/// Ein Dateiname ohne Ordner, der sich gefahrlos im Arbeitsordner anlegen
/// lässt.
fn is_plain_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

/// Eine Datei, die die App in den Arbeitsordner laden soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Download {
    /// Adresse.
    pub url: String,
    /// Name der Datei im Arbeitsordner.
    pub file_name: String,
    /// Erwartete Größe in Byte. Eine geladene Datei anderer Größe gehört
    /// nicht in den Arbeitsordner.
    pub bytes: u64,
}

/// Was beim Laden eines Pakets als Nächstes zu tun ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallStep {
    /// Diese Dateien fehlen im Arbeitsordner. Danach erneut fragen.
    Download(Vec<Download>),
    /// Alles ist da; [`install`] kann laufen.
    Ready,
}

fn io_error(path: &Path, err: &std::io::Error) -> CoreError {
    CoreError::Package(PackageError::Io {
        path: path.to_owned(),
        detail: err.to_string(),
    })
}

/// Größe einer Datei im Arbeitsordner, `None` wenn es sie nicht gibt.
fn size_in(staging: &Path, name: &str) -> Result<Option<u64>, CoreError> {
    let path = staging.join(name);
    match std::fs::metadata(&path) {
        Ok(metadata) if metadata.is_file() => Ok(Some(metadata.len())),
        Ok(_) => Err(CoreError::Package(PackageError::UnsafePath {
            path: name.to_owned(),
        })),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(io_error(&path, &err)),
    }
}

/// Ob `name` mit genau `bytes` Byte im Arbeitsordner liegt. Eine Datei
/// anderer Größe ist der Rest eines abgebrochenen Ladens und wird entfernt.
fn present(staging: &Path, name: &str, bytes: u64) -> Result<bool, CoreError> {
    match size_in(staging, name)? {
        Some(found) if found == bytes => Ok(true),
        Some(_) => {
            let path = staging.join(name);
            std::fs::remove_file(&path).map_err(|err| io_error(&path, &err))?;
            Ok(false)
        }
        None => Ok(false),
    }
}

fn download(release: &Release, name: &str, bytes: u64) -> Result<Download, CoreError> {
    let asset = release
        .asset(name)
        .ok_or_else(|| CoreError::ReleaseIncomplete {
            release: release.id.name(),
            file: name.to_owned(),
        })?;
    if asset.bytes != bytes {
        return Err(CoreError::ReleaseIncomplete {
            release: release.id.name(),
            file: name.to_owned(),
        });
    }
    Ok(Download {
        url: asset.url.clone(),
        file_name: name.to_owned(),
        bytes,
    })
}

/// Die Teileliste einer Datei, wenn sie zum signierten Manifest passt.
fn consistent_part_list(
    staging: &Path,
    list_name: &str,
    file: &ofd_navdata::PackageFile,
) -> Result<PartList, CoreError> {
    let list = read_part_list(staging, list_name)?;
    if list.file != file.path || list.bytes != file.bytes || list.sha256 != file.sha256 {
        // Eine Liste, die etwas anderes beschreibt als das Manifest, ist
        // wertlos. Weg damit, sonst hängt der nächste Versuch an ihr fest.
        let _ = std::fs::remove_file(staging.join(list_name));
        return Err(CoreError::Package(PackageError::PartListMalformed {
            detail: "Teileliste passt nicht zum Manifest".to_owned(),
        }));
    }
    Ok(list)
}

/// Wie viele Byte von `release` schon vollständig im Arbeitsordner `staging`
/// liegen: die Summe aller Dateien der Ablage, die dort mit ihrer vollen
/// Größe vorhanden sind. Zusammen mit [`Release::total_bytes`] ergibt das
/// den Fortschritt eines Downloads, auch nach einer Unterbrechung. Der Wert
/// liegt nie über `total_bytes`.
#[must_use]
pub fn staged_bytes(release: &Release, staging: &Path) -> u64 {
    release
        .assets
        .iter()
        .filter(|asset| {
            std::fs::metadata(staging.join(&asset.name))
                .is_ok_and(|metadata| metadata.is_file() && metadata.len() == asset.bytes)
        })
        .fold(0_u64, |sum, asset| sum.saturating_add(asset.bytes))
}

/// Sagt, welche Dateien von `release` im Arbeitsordner `staging` noch
/// fehlen. Der Ordner wird angelegt, wenn es ihn nicht gibt.
///
/// Große Dateien nennt der Kern erst, wenn Manifest und Signatur da sind
/// und die Signatur zu einem Schlüssel aus `trusted_keys` passt. Passt sie
/// nicht, werden beide entfernt und der Aufruf endet mit einem Fehler.
pub fn next_step(
    release: &Release,
    staging: &Path,
    trusted_keys: &[[u8; 32]],
) -> Result<InstallStep, CoreError> {
    std::fs::create_dir_all(staging).map_err(|err| io_error(staging, &err))?;

    let mut first = Vec::new();
    for name in [MANIFEST_FILE, SIGNATURE_FILE] {
        let asset = release
            .asset(name)
            .ok_or_else(|| CoreError::ReleaseIncomplete {
                release: release.id.name(),
                file: name.to_owned(),
            })?;
        if !present(staging, name, asset.bytes)? {
            first.push(Download {
                url: asset.url.clone(),
                file_name: name.to_owned(),
                bytes: asset.bytes,
            });
        }
    }
    if !first.is_empty() {
        return Ok(InstallStep::Download(first));
    }

    let manifest = match read_signed_manifest(staging, trusted_keys) {
        Ok(manifest) => manifest,
        Err(err) => {
            let _ = std::fs::remove_file(staging.join(MANIFEST_FILE));
            let _ = std::fs::remove_file(staging.join(SIGNATURE_FILE));
            return Err(err.into());
        }
    };
    if !release.id.matches(&manifest) {
        let _ = std::fs::remove_file(staging.join(MANIFEST_FILE));
        let _ = std::fs::remove_file(staging.join(SIGNATURE_FILE));
        return Err(CoreError::WrongPackage {
            expected: release.id.name(),
        });
    }

    let mut missing = Vec::new();
    for file in &manifest.files {
        if !is_plain_name(&file.path) {
            // Die Ablage kennt keine Unterordner.
            return Err(CoreError::Package(PackageError::UnsafePath {
                path: file.path.clone(),
            }));
        }
        if present(staging, &file.path, file.bytes)? {
            continue;
        }
        if release.asset(&file.path).is_some() {
            missing.push(download(release, &file.path, file.bytes)?);
            continue;
        }
        // Die Datei liegt in Teilen auf der Ablage.
        let list_name = PartList::list_name(&file.path);
        let list_asset = release
            .asset(&list_name)
            .ok_or_else(|| CoreError::ReleaseIncomplete {
                release: release.id.name(),
                file: file.path.clone(),
            })?;
        if !present(staging, &list_name, list_asset.bytes)? {
            missing.push(Download {
                url: list_asset.url.clone(),
                file_name: list_name,
                bytes: list_asset.bytes,
            });
            continue;
        }
        let list = consistent_part_list(staging, &list_name, file)?;
        for part in &list.parts {
            if !is_plain_name(&part.name) {
                return Err(CoreError::Package(PackageError::UnsafePath {
                    path: part.name.clone(),
                }));
            }
            if !present(staging, &part.name, part.bytes)? {
                missing.push(download(release, &part.name, part.bytes)?);
            }
        }
    }
    if missing.is_empty() {
        Ok(InstallStep::Ready)
    } else {
        Ok(InstallStep::Download(missing))
    }
}

/// Richtet das Paket `id` aus dem Arbeitsordner `staging` in der Ablage
/// `library_root` ein.
///
/// Geteilte Dateien werden zusammengesetzt, das ganze Paket wird mit
/// Signatur und Prüfsumme jeder Datei geprüft, und erst danach wandert der
/// Ordner in einem Schritt in die Ablage. Schlägt etwas fehl, bleibt die
/// Ablage, wie sie war; der Arbeitsordner behält, was noch brauchbar ist.
pub fn install(
    id: &PackageId,
    staging: &Path,
    library_root: &Path,
    trusted_keys: &[[u8; 32]],
) -> Result<InstalledPackage, CoreError> {
    let manifest = read_signed_manifest(staging, trusted_keys)?;
    if !id.matches(&manifest) {
        return Err(CoreError::WrongPackage {
            expected: id.name(),
        });
    }

    for file in &manifest.files {
        let list_name = PartList::list_name(&file.path);
        if size_in(staging, &file.path)?.is_none() && size_in(staging, &list_name)?.is_some() {
            consistent_part_list(staging, &list_name, file)?;
            join_parts_removing(staging, &list_name, &staging.join(&file.path))?;
        }
    }

    let manifest = match open_package_with(staging, trusted_keys, FileCheck::Full) {
        Ok(manifest) => manifest,
        Err(err) => {
            // Eine Datei mit falscher Größe oder Prüfsumme muss neu geladen
            // werden; läge sie weiter da, hielte der nächste Versuch sie für
            // vollständig.
            if let PackageError::SizeMismatch { path, .. }
            | PackageError::ChecksumMismatch { path } = &err
            {
                let _ = std::fs::remove_file(staging.join(path));
            }
            return Err(err.into());
        }
    };

    // Was nicht im Manifest steht, gehört nicht ins Paket: Teilelisten und
    // Reste früherer Versuche.
    let entries = std::fs::read_dir(staging).map_err(|err| io_error(staging, &err))?;
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name();
        let keep = name.to_str().is_some_and(|name| {
            name == MANIFEST_FILE
                || name == SIGNATURE_FILE
                || manifest.files.iter().any(|file| file.path == name)
        });
        if !keep {
            let path = entry.path();
            let removed = if path.is_dir() {
                std::fs::remove_dir_all(&path)
            } else {
                std::fs::remove_file(&path)
            };
            removed.map_err(|err| io_error(&path, &err))?;
        }
    }

    std::fs::create_dir_all(library_root).map_err(|err| io_error(library_root, &err))?;
    let target = library_root.join(id.name());
    if target.exists() {
        // Unter dem Namen liegt schon etwas. Ein gültiges Paket bleibt
        // stehen, alles andere macht Platz.
        if open_package_with(&target, trusted_keys, FileCheck::Full).is_ok() {
            return Err(CoreError::AlreadyInstalled { package: id.name() });
        }
        std::fs::remove_dir_all(&target).map_err(|err| io_error(&target, &err))?;
    }
    std::fs::rename(staging, &target).map_err(|err| io_error(&target, &err))?;

    Ok(InstalledPackage {
        id: id.clone(),
        directory: target,
        manifest,
        fully_checked: true,
    })
}
