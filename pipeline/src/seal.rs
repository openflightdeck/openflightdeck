//! Beliebige Dateien zu einem signierten Paket machen (NAV-011).
//!
//! Karte, Gelände und Navigationsdaten sind getrennte Pakete: Die Karte ist
//! groß und ändert sich selten, die Navigationsdaten sind klein und kommen im
//! AIRAC-Takt. Für die Navigationsdaten gibt es [`crate::build_package`]; für
//! alles andere beschreibt eine kleine JSON-Datei, was ins Paket gehört:
//!
//! ```json
//! {
//!   "region": "DE",
//!   "version": "2026-11-29.1",
//!   "sources": [
//!     { "name": "OpenStreetMap", "as_of": "2026-11-28",
//!       "license": "ODbL 1.0", "attribution": "© OpenStreetMap-Mitwirkende" }
//!   ],
//!   "files": ["germany.pmtiles"]
//! }
//! ```
//!
//! `created` darf fehlen; dann gilt der Tag des Aufrufs.

use std::path::Path;

use ofd_navdata::{
    CalendarDate, MANIFEST_FILE, Manifest, PackageSource, SIGNATURE_FILE, open_package, public_key,
    sign_package,
};
use serde::Deserialize;

use crate::PipelineError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Spec {
    region: String,
    version: String,
    created: Option<String>,
    sources: Vec<SpecSource>,
    files: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SpecSource {
    name: String,
    as_of: String,
    license: String,
    attribution: String,
}

/// Macht aus den in `spec_json` genannten Dateien im Ordner `directory` ein
/// signiertes Paket und öffnet es zur Gegenprüfung so, wie die App es tun
/// wird. `today` gilt als Bautag, wenn die Beschreibung keinen nennt.
///
/// Ein Ordner, der schon ein Manifest oder eine Signatur enthält, wird nicht
/// angefasst.
pub fn seal_package(
    spec_json: &str,
    directory: &Path,
    signing_key: &[u8; 32],
    today: CalendarDate,
) -> Result<Manifest, PipelineError> {
    let spec: Spec = serde_json::from_str(spec_json)
        .map_err(|err| PipelineError::Usage(format!("Paketbeschreibung nicht lesbar: {err}")))?;
    for name in [MANIFEST_FILE, SIGNATURE_FILE] {
        let path = directory.join(name);
        if path.exists() {
            return Err(PipelineError::OutputExists { path });
        }
    }
    for source in &spec.sources {
        if source.license.trim().is_empty() || source.attribution.trim().is_empty() {
            return Err(PipelineError::Usage(format!(
                "Quelle „{}“: Lizenz oder Namensnennung fehlt",
                source.name
            )));
        }
    }
    let created = match &spec.created {
        Some(text) => CalendarDate::parse(text)?,
        None => today,
    };
    let sources = spec
        .sources
        .into_iter()
        .map(|source| {
            Ok(PackageSource {
                as_of: CalendarDate::parse(&source.as_of)?,
                name: source.name,
                license: source.license,
                attribution: source.attribution,
            })
        })
        .collect::<Result<Vec<_>, PipelineError>>()?;
    let files: Vec<&str> = spec.files.iter().map(String::as_str).collect();

    let manifest = Manifest::describe(
        directory,
        &spec.region,
        &spec.version,
        created,
        sources,
        &files,
    )?;
    sign_package(directory, &manifest, signing_key)?;
    Ok(open_package(directory, &[public_key(signing_key)])?)
}
