//! Große Paketdateien in Teilen übertragen (NAV-012).
//!
//! Manche Ablagen nehmen nur Dateien bis zu einer festen Größe an; die
//! Basiskarte für Deutschland ist größer. Eine solche Datei wird für den
//! Transport in Teile geschnitten und nach dem Laden wieder zusammengesetzt:
//!
//! ```text
//! germany.pmtiles.teile.json   Liste der Teile mit Größe und Prüfsumme
//! germany.pmtiles.teil-000
//! germany.pmtiles.teil-001
//! ```
//!
//! Das Teilen ändert nichts am Paket. Das Manifest nennt weiter die ganze
//! Datei mit ihrer Prüfsumme, und [`crate::open_package`] prüft die
//! zusammengesetzte Datei wie jede andere. Die Teileliste ist deshalb nicht
//! signiert: Sie hilft, ein beschädigtes Teil früh zu erkennen und nur dieses
//! neu zu laden, aber Vertrauen entsteht erst durch die Prüfung gegen das
//! signierte Manifest.

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::package::{PackageError, hex, io_error, read_limited};

/// Version des Formats der Teileliste.
pub const PART_LIST_FORMAT: u32 = 1;
/// Endung der Teileliste: `<datei>.teile.json`.
pub const PART_LIST_SUFFIX: &str = ".teile.json";
/// Größe eines Teils, wenn nichts anderes verlangt ist: 1 GiB.
pub const DEFAULT_PART_BYTES: u64 = 1 << 30;

/// Mehr Teile als diese schreibt und liest das Format nicht.
const MAX_PARTS: usize = 1000;

/// Ein Teil einer geteilten Datei.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Part {
    /// Dateiname des Teils.
    pub name: String,
    /// Größe in Byte.
    pub bytes: u64,
    /// SHA-256 des Teils in Hex.
    pub sha256: String,
}

/// Die Teile einer Datei in der Reihenfolge, in der sie zusammengehören.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartList {
    /// Name der ganzen Datei, wie er im Manifest steht.
    pub file: String,
    /// Größe der ganzen Datei in Byte.
    pub bytes: u64,
    /// SHA-256 der ganzen Datei in Hex.
    pub sha256: String,
    /// Die Teile, das erste zuerst.
    pub parts: Vec<Part>,
}

impl PartList {
    /// Name der Teileliste zu einer Datei.
    #[must_use]
    pub fn list_name(file: &str) -> String {
        format!("{file}{PART_LIST_SUFFIX}")
    }

    fn validate(&self) -> Result<(), PackageError> {
        let malformed = |detail: &str| {
            Err(PackageError::PartListMalformed {
                detail: detail.to_owned(),
            })
        };
        plain_name(&self.file)?;
        if self.parts.is_empty() {
            return malformed("kein Teil aufgeführt");
        }
        if self.parts.len() > MAX_PARTS {
            return malformed("zu viele Teile");
        }
        let mut total: u64 = 0;
        for (index, part) in self.parts.iter().enumerate() {
            plain_name(&part.name)?;
            if part.name == self.file || part.name == Self::list_name(&self.file) {
                return malformed("Teil heißt wie die Datei oder die Liste");
            }
            if self
                .parts
                .iter()
                .take(index)
                .any(|earlier| earlier.name == part.name)
            {
                return malformed("Teil doppelt aufgeführt");
            }
            if part.bytes == 0 {
                return malformed("leeres Teil");
            }
            total = match total.checked_add(part.bytes) {
                Some(sum) => sum,
                None => return malformed("Größen laufen über"),
            };
        }
        if total != self.bytes {
            return malformed("Teile ergeben zusammen nicht die Größe der Datei");
        }
        Ok(())
    }

    fn to_json(&self) -> Result<String, PackageError> {
        let raw = RawList {
            format: PART_LIST_FORMAT,
            file: self.file.clone(),
            bytes: self.bytes,
            sha256: self.sha256.clone(),
            parts: self
                .parts
                .iter()
                .map(|part| RawPart {
                    name: part.name.clone(),
                    bytes: part.bytes,
                    sha256: part.sha256.clone(),
                })
                .collect(),
        };
        serde_json::to_string_pretty(&raw).map_err(|err| PackageError::PartListMalformed {
            detail: err.to_string(),
        })
    }

    fn from_json(bytes: &[u8]) -> Result<Self, PackageError> {
        let raw: RawList =
            serde_json::from_slice(bytes).map_err(|err| PackageError::PartListMalformed {
                detail: err.to_string(),
            })?;
        if raw.format != PART_LIST_FORMAT {
            return Err(PackageError::PartListMalformed {
                detail: format!("Format {} wird nicht unterstützt", raw.format),
            });
        }
        let list = Self {
            file: raw.file,
            bytes: raw.bytes,
            sha256: raw.sha256,
            parts: raw
                .parts
                .into_iter()
                .map(|part| Part {
                    name: part.name,
                    bytes: part.bytes,
                    sha256: part.sha256,
                })
                .collect(),
        };
        list.validate()?;
        Ok(list)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawList {
    format: u32,
    file: String,
    bytes: u64,
    sha256: String,
    parts: Vec<RawPart>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPart {
    name: String,
    bytes: u64,
    sha256: String,
}

/// Schneidet die Datei `source` in Teile von höchstens `part_bytes` Byte und
/// legt sie mit der Teileliste in `out_dir` ab. Die Quelle bleibt unberührt.
///
/// Vorhandene Dateien werden nie überschrieben: Liegt in `out_dir` schon ein
/// Teil oder eine Liste dieses Namens, bricht der Aufruf ab.
pub fn split_file(
    source: &Path,
    out_dir: &Path,
    part_bytes: u64,
) -> Result<PartList, PackageError> {
    let malformed = |detail: &str| PackageError::PartListMalformed {
        detail: detail.to_owned(),
    };
    if part_bytes == 0 {
        return Err(malformed("Teilgröße ist null"));
    }
    let file_name = source
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| malformed("Quelle hat keinen lesbaren Dateinamen"))?
        .to_owned();
    plain_name(&file_name)?;

    let mut input = File::open(source).map_err(|err| io_error(source, &err))?;
    let mut whole = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    let mut parts: Vec<Part> = Vec::new();
    let mut total: u64 = 0;

    let mut current: Option<OpenPart> = None;
    loop {
        let read = input
            .read(&mut buffer)
            .map_err(|err| io_error(source, &err))?;
        if read == 0 {
            break;
        }
        let mut chunk = buffer.get(..read).unwrap_or_default();
        whole.update(chunk);
        total = total.saturating_add(chunk.len() as u64);
        while !chunk.is_empty() {
            let mut part = match current.take() {
                Some(part) => part,
                None => {
                    if parts.len() >= MAX_PARTS {
                        return Err(malformed("zu viele Teile; Teilgröße erhöhen"));
                    }
                    OpenPart::create(out_dir, &file_name, parts.len())?
                }
            };
            let room = part_bytes.saturating_sub(part.bytes);
            let take = usize::try_from(room).map_or(chunk.len(), |room| room.min(chunk.len()));
            let (now, later) = chunk.split_at(take);
            part.write(now)?;
            chunk = later;
            if part.bytes >= part_bytes {
                parts.push(part.finish()?);
            } else {
                current = Some(part);
            }
        }
    }
    if let Some(part) = current.take() {
        parts.push(part.finish()?);
    }

    let list = PartList {
        file: file_name,
        bytes: total,
        sha256: hex(&whole.finalize()),
        parts,
    };
    list.validate()?;
    let list_path = out_dir.join(PartList::list_name(&list.file));
    let mut list_file = create_new(&list_path)?;
    list_file
        .write_all(list.to_json()?.as_bytes())
        .map_err(|err| io_error(&list_path, &err))?;
    Ok(list)
}

/// Liest die Teileliste `list_name` im Ordner `directory`.
pub fn read_part_list(directory: &Path, list_name: &str) -> Result<PartList, PackageError> {
    plain_name(list_name)?;
    let bytes = read_limited(&directory.join(list_name))?;
    PartList::from_json(&bytes)
}

/// Setzt die Teile aus `directory` zur Datei `target` zusammen.
///
/// Jedes Teil wird gegen Größe und Prüfsumme aus der Liste geprüft, am Ende
/// die ganze Datei. Stimmt etwas nicht, wird `target` wieder entfernt und der
/// Fehler nennt das betroffene Teil. `target` darf noch nicht existieren.
///
/// Die Datei gilt danach als vollständig übertragen, aber nicht als geprüft:
/// Das leistet erst [`crate::open_package`] gegen das signierte Manifest.
pub fn join_parts(
    directory: &Path,
    list_name: &str,
    target: &Path,
) -> Result<PartList, PackageError> {
    let list = read_part_list(directory, list_name)?;
    let mut output = create_new(target)?;
    let result = copy_parts(directory, &list, &mut output, target);
    drop(output);
    match result {
        Ok(()) => Ok(list),
        Err(err) => {
            // Eine halbe oder falsche Datei soll nicht liegen bleiben.
            let _ = std::fs::remove_file(target);
            Err(err)
        }
    }
}

/// Wie [`join_parts`], entfernt aber jedes Teil, sobald es in `target` steht.
/// So braucht eine Datei von mehreren Gigabyte auf dem Gerät nicht doppelt
/// Platz.
///
/// Damit dabei kein gutes Teil verloren geht, werden zuerst alle Teile gegen
/// die Liste geprüft. Fehlt eines oder stimmt eines nicht, bleibt alles
/// liegen bis auf das beschädigte Teil; es wird entfernt, damit es neu
/// geladen wird, und der Fehler nennt es. `target` entsteht erst, wenn alle
/// Teile stimmen.
pub fn join_parts_removing(
    directory: &Path,
    list_name: &str,
    target: &Path,
) -> Result<PartList, PackageError> {
    let list = read_part_list(directory, list_name)?;
    let mut buffer = vec![0_u8; 1 << 20];
    for part in &list.parts {
        let path = directory.join(&part.name);
        let checked = check_part(&path, part, &mut buffer);
        if matches!(
            checked,
            Err(PackageError::SizeMismatch { .. } | PackageError::ChecksumMismatch { .. })
        ) {
            let _ = std::fs::remove_file(&path);
        }
        checked?;
    }

    let mut output = create_new(target)?;
    let result = move_parts(directory, &list, &mut output, target, &mut buffer);
    drop(output);
    match result {
        Ok(()) => Ok(list),
        Err(err) => {
            let _ = std::fs::remove_file(target);
            Err(err)
        }
    }
}

/// Prüft ein Teil gegen Größe und Prüfsumme aus der Liste.
fn check_part(path: &Path, part: &Part, buffer: &mut [u8]) -> Result<(), PackageError> {
    let mut input = File::open(path).map_err(|err| io_error(path, &err))?;
    let mut hasher = Sha256::new();
    let mut bytes: u64 = 0;
    loop {
        let read = input.read(buffer).map_err(|err| io_error(path, &err))?;
        if read == 0 {
            break;
        }
        let chunk = buffer.get(..read).unwrap_or_default();
        bytes = bytes.saturating_add(chunk.len() as u64);
        if bytes > part.bytes {
            break;
        }
        hasher.update(chunk);
    }
    if bytes != part.bytes {
        return Err(PackageError::SizeMismatch {
            path: part.name.clone(),
            expected: part.bytes,
            found: bytes,
        });
    }
    if hex(&hasher.finalize()) != part.sha256 {
        return Err(PackageError::ChecksumMismatch {
            path: part.name.clone(),
        });
    }
    Ok(())
}

/// Hängt die schon geprüften Teile an `output` an und entfernt jedes danach.
fn move_parts(
    directory: &Path,
    list: &PartList,
    output: &mut File,
    target: &Path,
    buffer: &mut [u8],
) -> Result<(), PackageError> {
    let mut whole = Sha256::new();
    for part in &list.parts {
        let path = directory.join(&part.name);
        let mut input = File::open(&path).map_err(|err| io_error(&path, &err))?;
        loop {
            let read = input.read(buffer).map_err(|err| io_error(&path, &err))?;
            if read == 0 {
                break;
            }
            let chunk = buffer.get(..read).unwrap_or_default();
            whole.update(chunk);
            output
                .write_all(chunk)
                .map_err(|err| io_error(target, &err))?;
        }
        drop(input);
        output.flush().map_err(|err| io_error(target, &err))?;
        std::fs::remove_file(&path).map_err(|err| io_error(&path, &err))?;
    }
    if hex(&whole.finalize()) != list.sha256 {
        return Err(PackageError::ChecksumMismatch {
            path: list.file.clone(),
        });
    }
    Ok(())
}

fn copy_parts(
    directory: &Path,
    list: &PartList,
    output: &mut File,
    target: &Path,
) -> Result<(), PackageError> {
    let mut whole = Sha256::new();
    let mut buffer = vec![0_u8; 1 << 20];
    for part in &list.parts {
        let path = directory.join(&part.name);
        let mut input = File::open(&path).map_err(|err| io_error(&path, &err))?;
        let mut hasher = Sha256::new();
        let mut bytes: u64 = 0;
        loop {
            let read = input
                .read(&mut buffer)
                .map_err(|err| io_error(&path, &err))?;
            if read == 0 {
                break;
            }
            let chunk = buffer.get(..read).unwrap_or_default();
            bytes = bytes.saturating_add(chunk.len() as u64);
            if bytes > part.bytes {
                break;
            }
            hasher.update(chunk);
            whole.update(chunk);
            output
                .write_all(chunk)
                .map_err(|err| io_error(target, &err))?;
        }
        if bytes != part.bytes {
            return Err(PackageError::SizeMismatch {
                path: part.name.clone(),
                expected: part.bytes,
                found: bytes,
            });
        }
        if hex(&hasher.finalize()) != part.sha256 {
            return Err(PackageError::ChecksumMismatch {
                path: part.name.clone(),
            });
        }
    }
    output.flush().map_err(|err| io_error(target, &err))?;
    if hex(&whole.finalize()) != list.sha256 {
        return Err(PackageError::ChecksumMismatch {
            path: list.file.clone(),
        });
    }
    Ok(())
}

/// Ein Teil, das gerade geschrieben wird.
struct OpenPart {
    name: String,
    path: PathBuf,
    file: File,
    hasher: Sha256,
    bytes: u64,
}

impl OpenPart {
    fn create(out_dir: &Path, file_name: &str, index: usize) -> Result<Self, PackageError> {
        let name = format!("{file_name}.teil-{index:03}");
        let path = out_dir.join(&name);
        let file = create_new(&path)?;
        Ok(Self {
            name,
            path,
            file,
            hasher: Sha256::new(),
            bytes: 0,
        })
    }

    fn write(&mut self, chunk: &[u8]) -> Result<(), PackageError> {
        self.file
            .write_all(chunk)
            .map_err(|err| io_error(&self.path, &err))?;
        self.hasher.update(chunk);
        self.bytes = self.bytes.saturating_add(chunk.len() as u64);
        Ok(())
    }

    fn finish(mut self) -> Result<Part, PackageError> {
        self.file
            .flush()
            .map_err(|err| io_error(&self.path, &err))?;
        Ok(Part {
            name: self.name,
            bytes: self.bytes,
            sha256: hex(&self.hasher.finalize()),
        })
    }
}

fn create_new(path: &Path) -> Result<File, PackageError> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|err| io_error(path, &err))
}

/// Ein einfacher Dateiname ohne Ordner. Ablagen wie GitHub Releases kennen
/// keine Unterordner, und ein Name aus einer geladenen Liste darf nie aus dem
/// Zielordner herausführen.
fn plain_name(name: &str) -> Result<(), PackageError> {
    let mut components = Path::new(name).components();
    let plain = matches!(components.next(), Some(Component::Normal(_)))
        && components.next().is_none()
        && !name.contains('\\')
        && !name.contains('\0');
    if plain {
        Ok(())
    } else {
        Err(PackageError::UnsafePath {
            path: name.to_owned(),
        })
    }
}
