//! Prüft das App-Icon der iPad-App (APP-007).
//!
//! Der Katalog `apps/ios/App/Resources/Assets.xcassets/AppIcon.appiconset`
//! muss drei Bilder nennen: eines ohne Angabe zum Erscheinungsbild (hell),
//! eines für `luminosity: dark` und eines für `luminosity: tinted`, jedes
//! 1024 × 1024 Pixel groß. Das helle ist zugleich das Icon im App Store und
//! darf keinen Alphakanal haben; ein Icon mit durchsichtigen Stellen fällt
//! erst beim Hochladen auf, nicht beim Bau. Das getönte ist deckend, das
//! System färbt es nach der Helligkeit ein. Nur das dunkle darf einen
//! durchsichtigen Grund haben: Dahinter legt das System seinen eigenen.
//! Die Prüfung liest den Kopf jeder PNG-Datei selbst, ohne eine
//! Bildbibliothek.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::Result;

/// Name des Icon-Sets, wie ihn `ASSETCATALOG_COMPILER_APPICON_NAME` in
/// `apps/ios/project.yml` nennt.
const NAME: &str = "AppIcon";
/// Kantenlänge, die iOS für das eine Bild je Erscheinungsbild verlangt.
const SIZE: u32 = 1024;
/// Die acht Bytes, mit denen jede PNG-Datei beginnt.
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
/// Farbtypen im IHDR: Graustufen, Farbe (Rot, Grün, Blau) und Farbe mit
/// Alphakanal.
const COLOR_TYPE_GRAY: u8 = 0;
const COLOR_TYPE_RGB: u8 = 2;
const COLOR_TYPE_RGBA: u8 = 6;

/// Die drei Erscheinungsbilder, die der Katalog nennen muss: `None` steht für
/// den Eintrag ohne `appearances` (hell und zugleich Rückfall).
const APPEARANCES: [Option<&str>; 3] = [None, Some("dark"), Some("tinted")];

/// Liest den Katalog und prüft jedes Bild. Meldet alle Verstöße auf einmal.
pub(crate) fn check() -> Result<()> {
    let set = icon_set_dir()?;
    let mut problems = Vec::new();
    let (checked, seen) = check_catalog(&set, &mut problems)?;

    for appearance in APPEARANCES {
        if !seen.contains(&appearance) {
            problems.push(format!(
                "Contents.json: kein Bild für {}",
                describe(appearance)
            ));
        }
    }

    // Eine Datei, die im Ordner liegt und die der Katalog nicht nennt, landet
    // unbemerkt im Bündel der App.
    for entry in fs::read_dir(&set)? {
        let path = entry?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("png") {
            continue;
        }
        let Some(file) = path.file_name().and_then(|f| f.to_str()) else {
            continue;
        };
        if !checked.iter().any(|name| name == file) {
            problems.push(format!(
                "{file}: liegt im Icon-Set, steht aber nicht in Contents.json"
            ));
        }
    }

    check_project(&mut problems)?;

    if problems.is_empty() {
        println!("{} Bilder geprüft, keine Verstöße", checked.len());
        Ok(())
    } else {
        for problem in &problems {
            eprintln!("  - {problem}");
        }
        Err(format!("{} Verstöße beim App-Icon", problems.len()).into())
    }
}

/// Prüft `Contents.json`. Liefert die Namen der geprüften Dateien und die
/// Erscheinungsbilder, die der Katalog abdeckt.
fn check_catalog(
    set: &Path,
    problems: &mut Vec<String>,
) -> Result<(Vec<String>, Vec<Option<&'static str>>)> {
    let path = set.join("Contents.json");
    let text = fs::read_to_string(&path)
        .map_err(|err| format!("{} nicht lesbar: {err}", path.display()))?;
    let contents: Value = serde_json::from_str(&text)
        .map_err(|err| format!("{} ist kein gültiges JSON: {err}", path.display()))?;
    let images = contents
        .get("images")
        .and_then(Value::as_array)
        .ok_or("Contents.json ohne images")?;

    let mut checked = Vec::new();
    let mut seen = Vec::new();

    for image in images {
        let idiom = image.get("idiom").and_then(Value::as_str).unwrap_or("");
        let platform = image.get("platform").and_then(Value::as_str).unwrap_or("");
        let size = image.get("size").and_then(Value::as_str).unwrap_or("");
        let expected_size = format!("{SIZE}x{SIZE}");
        if idiom != "universal" || platform != "ios" || size != expected_size {
            problems.push(format!(
                "Contents.json: Eintrag muss idiom universal, platform ios, size {expected_size} haben \
                 (gefunden: {idiom}, {platform}, {size})"
            ));
        }

        let appearance = match appearance_of(image) {
            Ok(appearance) => appearance,
            Err(err) => {
                problems.push(format!("Contents.json: {err}"));
                continue;
            }
        };
        if !APPEARANCES.contains(&appearance) {
            problems.push(format!(
                "Contents.json: unerwartetes Erscheinungsbild {}",
                describe(appearance)
            ));
        } else if seen.contains(&appearance) {
            problems.push(format!(
                "Contents.json: {} ist doppelt eingetragen",
                describe(appearance)
            ));
        } else {
            seen.push(appearance);
        }

        let Some(file) = image.get("filename").and_then(Value::as_str) else {
            problems.push(format!(
                "Contents.json: Eintrag für {} ohne filename",
                describe(appearance)
            ));
            continue;
        };
        checked.push(file.to_owned());
        if let Err(err) = check_png(&set.join(file), appearance == Some("dark")) {
            problems.push(format!("{file}: {err}"));
        }
    }

    Ok((checked, seen))
}

/// Liest das Erscheinungsbild eines Eintrags: Fehlt `appearances`, gilt das
/// Bild für hell und als Rückfall; sonst ist genau ein Wert für `luminosity`
/// erlaubt.
fn appearance_of(image: &Value) -> std::result::Result<Option<&'static str>, String> {
    let Some(list) = image.get("appearances") else {
        return Ok(None);
    };
    let list = list.as_array().ok_or("appearances ist keine Liste")?;
    let [entry] = list.as_slice() else {
        return Err(format!(
            "appearances muss genau einen Eintrag haben, hat {}",
            list.len()
        ));
    };
    let kind = entry
        .get("appearance")
        .and_then(Value::as_str)
        .unwrap_or("");
    let value = entry.get("value").and_then(Value::as_str).unwrap_or("");
    match (kind, value) {
        ("luminosity", "dark") => Ok(Some("dark")),
        ("luminosity", "tinted") => Ok(Some("tinted")),
        _ => Err(format!("unbekanntes Erscheinungsbild {kind}={value}")),
    }
}

/// Prüft Signatur und Kopf einer PNG-Datei: Größe, Bittiefe und Farbtyp.
/// Ohne `transparent_allowed` darf das Bild weder einen Alphakanal haben
/// noch Transparenz über einen `tRNS`-Block.
fn check_png(path: &Path, transparent_allowed: bool) -> std::result::Result<(), String> {
    let bytes = fs::read(path).map_err(|err| format!("nicht lesbar: {err}"))?;
    if bytes.get(..8) != Some(PNG_SIGNATURE.as_slice()) {
        return Err("keine PNG-Datei".to_owned());
    }
    // Nach der Signatur: Länge des ersten Blocks (4), sein Typ (4), dann
    // Breite (4), Höhe (4), Bittiefe (1) und Farbtyp (1).
    let header = (
        bytes.get(12..16),
        be_u32(&bytes, 16),
        be_u32(&bytes, 20),
        bytes.get(24),
        bytes.get(25),
    );
    let (Some(b"IHDR"), Some(width), Some(height), Some(&depth), Some(&color_type)) = header else {
        return Err("der erste Block ist nicht IHDR oder zu kurz".to_owned());
    };
    if width != SIZE || height != SIZE {
        return Err(format!(
            "ist {width} × {height} Pixel, verlangt sind {SIZE} × {SIZE}"
        ));
    }
    if depth != 8 {
        return Err(format!("hat {depth} Bit je Kanal, verlangt sind 8"));
    }
    let color_type_fits = match color_type {
        COLOR_TYPE_GRAY | COLOR_TYPE_RGB => true,
        COLOR_TYPE_RGBA => transparent_allowed,
        _ => false,
    };
    if !color_type_fits {
        let expected = if transparent_allowed {
            "0, 2 oder 6 (Graustufen oder Farbe, mit oder ohne Alphakanal)"
        } else {
            "0 oder 2 (Graustufen oder Farbe ohne Alphakanal)"
        };
        return Err(format!("hat Farbtyp {color_type}, verlangt ist {expected}"));
    }

    // Blöcke durchgehen: Länge (4), Typ (4), Daten, Prüfsumme (4).
    let mut pos: usize = 8;
    while let (Some(len), Some(kind)) = (
        be_u32(&bytes, pos),
        bytes.get(pos.saturating_add(4)..pos.saturating_add(8)),
    ) {
        if kind == b"tRNS" && !transparent_allowed {
            return Err("enthält einen tRNS-Block, also Transparenz".to_owned());
        }
        if kind == b"IEND" {
            break;
        }
        let len = usize::try_from(len).map_err(|_| "Block zu groß".to_owned())?;
        pos = pos.saturating_add(len).saturating_add(12);
    }
    Ok(())
}

/// Liest vier Bytes ab `pos` als Zahl, höchstwertiges Byte zuerst; `None`,
/// wenn die Datei dort endet.
fn be_u32(bytes: &[u8], pos: usize) -> Option<u32> {
    let end = pos.checked_add(4)?;
    let four: [u8; 4] = bytes.get(pos..end)?.try_into().ok()?;
    Some(u32::from_be_bytes(four))
}

fn describe(appearance: Option<&str>) -> String {
    match appearance {
        None => "das helle Erscheinungsbild".to_owned(),
        Some(name) => format!("das Erscheinungsbild {name}"),
    }
}

fn icon_set_dir() -> Result<PathBuf> {
    Ok(root()?
        .join("apps/ios/App/Resources/Assets.xcassets")
        .join(format!("{NAME}.appiconset")))
}

/// Die Einstellung in `project.yml`, ohne die Xcode das Icon nicht ins
/// Bündel nimmt. Bewusst als Textsuche: Die Datei ist klein und von Hand
/// geschrieben, und eine YAML-Bibliothek wäre für eine Zeile zu viel.
fn check_project(problems: &mut Vec<String>) -> Result<()> {
    let root = root()?;
    let project = root.join("apps/ios/project.yml");
    let text = fs::read_to_string(&project)
        .map_err(|err| format!("{} nicht lesbar: {err}", project.display()))?;

    let has = |needle: &str| {
        text.lines()
            .map(str::trim)
            .filter(|line| !line.starts_with('#'))
            .any(|line| line == needle)
    };
    if !has("- path: App/Resources/Assets.xcassets") {
        problems.push("project.yml: Assets.xcassets steht nicht unter sources".to_owned());
    }
    if !has(&format!("ASSETCATALOG_COMPILER_APPICON_NAME: {NAME}")) {
        problems.push(format!(
            "project.yml: ASSETCATALOG_COMPILER_APPICON_NAME: {NAME} fehlt"
        ));
    }
    Ok(())
}

fn root() -> Result<PathBuf> {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    Ok(manifest
        .parent()
        .ok_or("xtask liegt nicht im Workspace")?
        .to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Eine PNG-Datei, die nur aus Kopf und Ende besteht, mit einem leeren
    /// Block `extra` dazwischen, wenn einer genannt ist.
    fn png(name: &str, size: u32, color_type: u8, extra: Option<&[u8; 4]>) -> PathBuf {
        let mut bytes = PNG_SIGNATURE.to_vec();
        bytes.extend_from_slice(&13u32.to_be_bytes());
        bytes.extend_from_slice(b"IHDR");
        bytes.extend_from_slice(&size.to_be_bytes());
        bytes.extend_from_slice(&size.to_be_bytes());
        bytes.extend_from_slice(&[8, color_type, 0, 0, 0]);
        bytes.extend_from_slice(&[0; 4]);
        for kind in extra.into_iter().chain([b"IEND"]) {
            bytes.extend_from_slice(&0u32.to_be_bytes());
            bytes.extend_from_slice(kind);
            bytes.extend_from_slice(&[0; 4]);
        }
        let dir = std::env::temp_dir().join("ofd-app-007");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        fs::write(&path, &bytes).unwrap();
        path
    }

    /// APP-007: Der eingecheckte Katalog ist vollständig, `project.yml` nennt
    /// ihn, und jedes Bild hat das Format, das iPadOS und der App Store
    /// verlangen.
    #[test]
    fn app_007_app_icon_is_complete() {
        check().unwrap();
    }

    #[test]
    fn app_007_alpha_only_in_the_dark_icon() {
        let rgba = png("rgba.png", SIZE, COLOR_TYPE_RGBA, None);
        let err = check_png(&rgba, false).unwrap_err();
        assert!(err.contains("Farbtyp 6"), "{err}");
        check_png(&rgba, true).unwrap();

        let rgb = png("rgb.png", SIZE, COLOR_TYPE_RGB, None);
        check_png(&rgb, false).unwrap();
        check_png(&rgb, true).unwrap();
    }

    #[test]
    fn app_007_transparency_through_trns_is_rejected() {
        let path = png("trns.png", SIZE, COLOR_TYPE_RGB, Some(b"tRNS"));
        let err = check_png(&path, false).unwrap_err();
        assert!(err.contains("tRNS"), "{err}");
    }

    #[test]
    fn app_007_wrong_size_is_rejected() {
        let path = png("small.png", 512, COLOR_TYPE_RGB, None);
        let err = check_png(&path, false).unwrap_err();
        assert!(err.contains("512 × 512"), "{err}");
    }
}
