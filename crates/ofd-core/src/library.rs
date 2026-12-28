//! Die Datenpakete auf dem Gerät.
//!
//! Jedes Paket liegt in einem eigenen Ordner, der wie sein Release auf der
//! Ablage heißt: `<art>-<region>-<version>`, zum Beispiel
//! `navdata-de-2026-11-28.1`. [`Library::scan`] nimmt nur Ordner auf, deren
//! Paket die Prüfung besteht; alles andere steht mit dem Grund unter
//! [`Library::rejected`] und wird nie benutzt.

use std::cmp::Ordering;
use std::fmt;
use std::path::{Path, PathBuf};

use ofd_navdata::{FileCheck, Manifest, PackageError};

use crate::packages::open_checked;

/// Art eines Datenpakets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PackageKind {
    /// Navigationsdaten als SQLite: Lufträume, Flugplätze, Navaids,
    /// Hindernisse, Meldepunkte.
    Navdata,
    /// Luftfahrtlayer der Karte, gebaut aus den Navigationsdaten gleichen
    /// Stands.
    AeroLayer,
    /// Basiskarte aus OpenStreetMap.
    BaseMap,
    /// Geländehöhen für Abfragen und Profil.
    Terrain,
    /// Höhenkacheln, aus denen die Karte die Geländeschummerung zeichnet.
    Hillshade,
}

impl PackageKind {
    /// Alle Arten.
    pub const ALL: [Self; 5] = [
        Self::Navdata,
        Self::AeroLayer,
        Self::BaseMap,
        Self::Terrain,
        Self::Hillshade,
    ];

    /// Kürzel der Art im Namen des Releases und des Ordners.
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::Navdata => "navdata",
            Self::AeroLayer => "luftfahrtlayer",
            Self::BaseMap => "karte",
            Self::Terrain => "gelaende",
            Self::Hillshade => "schummerung",
        }
    }

    /// Art zu einem Kürzel.
    #[must_use]
    pub fn from_tag(tag: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.tag() == tag)
    }

    /// Bezeichnung für die Anzeige.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Navdata => "Navigationsdaten",
            Self::AeroLayer => "Luftfahrtlayer",
            Self::BaseMap => "Basiskarte",
            Self::Terrain => "Gelände",
            Self::Hillshade => "Geländeschummerung",
        }
    }

    /// Ob `file` die Datendatei eines Pakets dieser Art sein kann. Die Art
    /// steht nicht im signierten Manifest; an der Datei zeigt sich, ob ein
    /// Paket unter der richtigen Art abgelegt ist.
    #[must_use]
    pub fn owns_file(self, file: &str) -> bool {
        match self {
            Self::Navdata => file == crate::NAVDATA_FILE,
            Self::AeroLayer => file == AERO_LAYER_FILE,
            Self::Terrain => file == TERRAIN_FILE,
            Self::Hillshade => file == HILLSHADE_FILE,
            Self::BaseMap => {
                file.ends_with(".pmtiles")
                    && file != AERO_LAYER_FILE
                    && file != HILLSHADE_FILE
                    && !file.contains('/')
            }
        }
    }
}

impl fmt::Display for PackageKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// Datei mit den Luftfahrtlayern in ihrem Paket.
pub const AERO_LAYER_FILE: &str = "luftfahrt.pmtiles";
/// Geländedatei in ihrem Paket.
pub const TERRAIN_FILE: &str = "gelaende.ofdterr";
/// Datei mit den Höhenkacheln für die Schummerung in ihrem Paket.
pub const HILLSHADE_FILE: &str = "schummerung.pmtiles";

/// Bis zu dieser Größe rechnet der Start der App die Prüfsumme jeder Datei
/// (256 MiB). Größere Dateien, also die Basiskarte, werden beim Start nur
/// gegen die Größe geprüft und im Hintergrund ganz.
pub const QUICK_CHECK_BYTES: u64 = 256 << 20;

/// Welches Paket: Art, Region und Version.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PackageId {
    /// Art.
    pub kind: PackageKind,
    /// Region in Kleinbuchstaben, z.B. `de`.
    pub region: String,
    /// Version, z.B. `2026-11-28.1`: Datenstand mit laufender Nummer.
    pub version: String,
}

impl PackageId {
    /// Liest den Namen eines Releases oder Paketordners,
    /// `<art>-<region>-<version>`. `None` für alles andere.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        let (kind, rest) = name.split_once('-')?;
        let (region, version) = rest.split_once('-')?;
        let kind = PackageKind::from_tag(kind)?;
        let plain = |text: &str, extra: &[u8]| {
            !text.is_empty()
                && text
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || extra.contains(&b))
        };
        if !plain(region, b"") || !plain(version, b"-.") || version.contains("..") {
            return None;
        }
        Some(Self {
            kind,
            region: region.to_owned(),
            version: version.to_owned(),
        })
    }

    /// Name des Releases und des Ordners.
    #[must_use]
    pub fn name(&self) -> String {
        format!("{}-{}-{}", self.kind.tag(), self.region, self.version)
    }

    /// Ob das Manifest zu diesem Namen passt: gleiche Region, gleiche
    /// Version und eine Datei, die zur Art gehört.
    #[must_use]
    pub fn matches(&self, manifest: &Manifest) -> bool {
        manifest.region.to_ascii_lowercase() == self.region
            && manifest.version == self.version
            && manifest
                .files
                .iter()
                .any(|file| self.kind.owns_file(&file.path))
    }
}

impl fmt::Display for PackageId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.name())
    }
}

/// Vergleicht zwei Versionen: die Zahlen darin der Reihe nach, also
/// `2026-11-28.2` vor `2026-11-28.10` und beide vor `2026-12-01.1`. Bei
/// gleichen Zahlen entscheidet der Text.
#[must_use]
pub fn compare_versions(a: &str, b: &str) -> Ordering {
    let numbers = |text: &str| -> Vec<u64> {
        text.split(|c: char| !c.is_ascii_digit())
            .filter(|part| !part.is_empty())
            .map(|part| part.parse().unwrap_or(u64::MAX))
            .collect()
    };
    numbers(a).cmp(&numbers(b)).then_with(|| a.cmp(b))
}

/// Ein geprüftes Paket auf dem Gerät.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledPackage {
    /// Welches Paket.
    pub id: PackageId,
    /// Sein Ordner.
    pub directory: PathBuf,
    /// Das signierte Manifest.
    pub manifest: Manifest,
    /// Ob bei dieser Prüfung von jeder Datei die Prüfsumme gerechnet wurde.
    /// Bei `false` wurden Dateien über [`QUICK_CHECK_BYTES`] nur gegen ihre
    /// Größe geprüft.
    pub fully_checked: bool,
}

impl InstalledPackage {
    /// Die Datendatei des Pakets, z.B. die PMTiles-Datei der Basiskarte.
    #[must_use]
    pub fn data_file(&self) -> Option<PathBuf> {
        self.manifest
            .files
            .iter()
            .find(|file| self.id.kind.owns_file(&file.path))
            .map(|file| self.directory.join(&file.path))
    }
}

/// Ein Ordner in der Ablage, der kein gültiges Paket ist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedPackage {
    /// Name des Ordners.
    pub name: String,
    /// Warum er nicht benutzt wird.
    pub reason: RejectReason,
}

/// Warum ein Ordner nicht als Paket gilt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RejectReason {
    /// Signatur, Manifest oder eine Datei besteht die Prüfung nicht.
    Package(PackageError),
    /// Das Paket ist in sich gültig, gehört aber nicht unter diesen Namen:
    /// andere Region, andere Version oder keine Datei der Art.
    WrongName,
}

impl fmt::Display for RejectReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Package(err) => write!(f, "{err}"),
            Self::WrongName => write!(f, "Inhalt passt nicht zum Namen des Pakets"),
        }
    }
}

/// Die geprüften Pakete in einem Ordner des Geräts.
///
/// Welches Paket einer Art benutzt wird, sagt [`Library::current`]. Für
/// Navigationsdaten und Luftfahrtlayer gilt dabei die Paarregel (APP-008):
/// Benutzt wird der neueste Stand, zu dem beide Pakete da sind. Die Karte
/// zeichnet dann dasselbe, womit der Kern rechnet, auch wenn von einem
/// neueren Stand erst eines der beiden Pakete geladen ist.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Library {
    packages: Vec<InstalledPackage>,
    rejected: Vec<RejectedPackage>,
    /// Pakete, die benutzt werden, obwohl ein neueres da ist: Im Flug
    /// wechselt der Kern die Daten nicht (APP-008).
    held: Vec<PackageId>,
    /// Pakete, die geprüft sind, sich aber nicht öffnen ließen. Sie werden
    /// nicht gewählt; das Paket davor bleibt in Gebrauch.
    unusable: Vec<PackageId>,
}

impl Library {
    /// Eine leere Ablage.
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Liest den Ordner `root` und prüft jedes Paket darin gegen
    /// `trusted_keys`. Gibt es den Ordner nicht, ist die Ablage leer.
    /// Ordner, deren Name kein Paketname ist, werden übergangen.
    pub fn scan(
        root: &Path,
        trusted_keys: &[[u8; 32]],
        check: FileCheck,
    ) -> Result<Self, PackageError> {
        let entries = match std::fs::read_dir(root) {
            Ok(entries) => entries,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Self::empty()),
            Err(err) => {
                return Err(PackageError::Io {
                    path: root.to_owned(),
                    detail: err.to_string(),
                });
            }
        };
        let mut names: Vec<String> = entries
            .filter_map(Result::ok)
            .filter(|entry| entry.path().is_dir())
            .filter_map(|entry| entry.file_name().into_string().ok())
            .collect();
        names.sort();

        let mut library = Self::empty();
        for name in names {
            let Some(id) = PackageId::parse(&name) else {
                continue;
            };
            let directory = root.join(&name);
            match open_checked(&directory, trusted_keys, check) {
                Ok(manifest) if id.matches(&manifest) => {
                    let fully_checked = match check {
                        FileCheck::Full => true,
                        FileCheck::Quick { full_up_to } => {
                            manifest.files.iter().all(|file| file.bytes <= full_up_to)
                        }
                    };
                    library.packages.push(InstalledPackage {
                        id,
                        directory,
                        manifest,
                        fully_checked,
                    });
                }
                Ok(_) => library.rejected.push(RejectedPackage {
                    name,
                    reason: RejectReason::WrongName,
                }),
                Err(err) => library.rejected.push(RejectedPackage {
                    name,
                    reason: RejectReason::Package(err),
                }),
            }
        }
        Ok(library)
    }

    /// Alle geprüften Pakete, nach Namen geordnet.
    #[must_use]
    pub fn packages(&self) -> &[InstalledPackage] {
        &self.packages
    }

    /// Ordner, die wie ein Paket heißen, aber die Prüfung nicht bestehen.
    #[must_use]
    pub fn rejected(&self) -> &[RejectedPackage] {
        &self.rejected
    }

    /// Das neueste geprüfte Paket einer Art, gleich ob es benutzt wird.
    /// Solange es nur eine Region gibt, spielt sie keine Rolle; bei mehreren
    /// gewinnt die neueste Version, bei Gleichstand die Region, die im
    /// Alphabet zuerst kommt.
    #[must_use]
    pub fn newest(&self, kind: PackageKind) -> Option<&InstalledPackage> {
        self.newest_where(kind, |_| true)
    }

    fn newest_where(
        &self,
        kind: PackageKind,
        wanted: impl Fn(&InstalledPackage) -> bool,
    ) -> Option<&InstalledPackage> {
        self.packages
            .iter()
            .filter(|package| package.id.kind == kind && wanted(package))
            .max_by(|a, b| {
                compare_versions(&a.id.version, &b.id.version)
                    .then_with(|| b.id.region.cmp(&a.id.region))
            })
    }

    fn find(&self, id: &PackageId) -> Option<&InstalledPackage> {
        self.packages.iter().find(|package| package.id == *id)
    }

    /// Navigationsdaten und Luftfahrtlayer nach der Paarregel, ohne
    /// festgehaltene Pakete: der neueste Stand, zu dem beide da sind und
    /// dessen Navigationsdaten sich öffnen ließen. Gibt es kein solches
    /// Paar, das jeweils neueste brauchbare Paket; die Anzeige nennt dann
    /// die verschiedenen Stände.
    fn aero_choice(&self) -> (Option<&InstalledPackage>, Option<&InstalledPackage>) {
        let usable = |package: &InstalledPackage| !self.unusable.contains(&package.id);
        let partner = |navdata: &InstalledPackage| {
            self.packages.iter().find(|layer| {
                layer.id.kind == PackageKind::AeroLayer
                    && layer.id.region == navdata.id.region
                    && layer.id.version == navdata.id.version
            })
        };
        let paired = self.newest_where(PackageKind::Navdata, |navdata| {
            usable(navdata) && partner(navdata).is_some()
        });
        match paired {
            Some(navdata) => (Some(navdata), partner(navdata)),
            None => (
                self.newest_where(PackageKind::Navdata, usable),
                self.newest(PackageKind::AeroLayer),
            ),
        }
    }

    /// Das Paket einer Art, das benutzt würde, wenn nichts festgehalten
    /// wäre.
    #[must_use]
    pub fn preferred(&self, kind: PackageKind) -> Option<&InstalledPackage> {
        match kind {
            PackageKind::Navdata => self.aero_choice().0,
            PackageKind::AeroLayer => self.aero_choice().1,
            _ => self.newest(kind),
        }
    }

    /// Das Paket einer Art, das benutzt wird: ein festgehaltenes
    /// ([`Library::hold`]), sonst das nach [`Library::preferred`].
    #[must_use]
    pub fn current(&self, kind: PackageKind) -> Option<&InstalledPackage> {
        self.held
            .iter()
            .filter(|id| id.kind == kind)
            .find_map(|id| self.find(id))
            .or_else(|| self.preferred(kind))
    }

    /// Hält diese Pakete fest: Sie bleiben in Gebrauch, auch wenn ein
    /// neueres da ist. Ein Paket, das es in der Ablage nicht gibt, hält
    /// nichts fest.
    pub fn hold(&mut self, ids: impl IntoIterator<Item = PackageId>) {
        self.held = ids.into_iter().collect();
    }

    /// Gibt alle festgehaltenen Pakete frei.
    pub fn release(&mut self) {
        self.held.clear();
    }

    /// Die Pakete, die geladen sind und warten, weil ein älteres
    /// festgehalten ist.
    #[must_use]
    pub fn waiting(&self) -> Vec<&InstalledPackage> {
        PackageKind::ALL
            .into_iter()
            .filter_map(|kind| {
                let preferred = self.preferred(kind)?;
                (self.current(kind)?.id != preferred.id).then_some(preferred)
            })
            .collect()
    }

    /// Vermerkt, dass sich ein geprüftes Paket nicht öffnen ließ. Es wird
    /// nicht mehr gewählt.
    pub fn mark_unusable(&mut self, id: &PackageId) {
        if !self.unusable.contains(id) {
            self.unusable.push(id.clone());
        }
    }

    /// Pakete, die nicht mehr gebraucht werden und entfernt werden dürfen:
    /// solche, zu denen es in derselben Art und Region ein neueres gibt,
    /// außer dem benutzten. Es bleiben also das benutzte Paket und das
    /// neueste. Das neueste wartet, wenn es nicht das benutzte ist: auf
    /// sein Gegenstück, auf die Landung oder auf eine App, die es öffnen
    /// kann. Was dazwischen liegt, braucht niemand mehr; so wächst die
    /// Ablage nicht, wenn eine alte App einen neuen Stand nach dem anderen
    /// lädt und keinen öffnen kann.
    #[must_use]
    pub fn superseded(&self) -> Vec<&InstalledPackage> {
        self.packages
            .iter()
            .filter(|package| {
                let used = self
                    .current(package.id.kind)
                    .is_some_and(|used| used.id == package.id);
                !used
                    && self.packages.iter().any(|other| {
                        other.id.kind == package.id.kind
                            && other.id.region == package.id.region
                            && compare_versions(&other.id.version, &package.id.version)
                                == Ordering::Greater
                    })
            })
            .collect()
    }

    /// Nimmt die Pakete in diesen Ordnern aus der Liste, nachdem der
    /// Aufrufer die Ordner entfernt hat.
    pub fn forget(&mut self, directories: &[PathBuf]) {
        self.packages
            .retain(|package| !directories.contains(&package.directory));
    }
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::{PackageId, PackageKind, compare_versions};

    /// MAP-007: Paketnamen werden streng gelesen; alles andere ist kein Paket.
    #[test]
    fn map_007_package_names() {
        let id = PackageId::parse("karte-de-2026-11-28.1").unwrap();
        assert_eq!(id.kind, PackageKind::BaseMap);
        assert_eq!(id.region, "de");
        assert_eq!(id.version, "2026-11-28.1");
        assert_eq!(id.name(), "karte-de-2026-11-28.1");
        for kind in PackageKind::ALL {
            let name = format!("{}-de-2026-11-28.1", kind.tag());
            assert_eq!(PackageId::parse(&name).unwrap().kind, kind);
            assert_eq!(PackageKind::from_tag(kind.tag()), Some(kind));
            assert!(!kind.label().is_empty());
        }
        for bad in [
            "",
            "karte",
            "karte-de",
            "karte-de-",
            "karte--2026",
            "wetter-de-2026-11-28.1",
            "karte-DE-2026-11-28.1",
            "karte-de-2026-11-28.1/..",
            "karte-de-../x",
            "karte-de-2026 11 28",
            "karte-de-2026-11-28..1",
            ".karte-de-2026-11-28.1",
        ] {
            assert_eq!(PackageId::parse(bad), None, "{bad}");
        }
    }

    /// MAP-007: Versionen werden nach ihren Zahlen verglichen, nicht als
    /// Text.
    #[test]
    fn map_007_versions_compare_by_number() {
        assert_eq!(
            compare_versions("2026-11-28.2", "2026-11-28.10"),
            Ordering::Less
        );
        assert_eq!(
            compare_versions("2026-12-01.1", "2026-11-28.10"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("2026-11-28.1", "2026-11-28.1"),
            Ordering::Equal
        );
        assert_eq!(
            compare_versions("2027-01-02.1", "2026-12-31.9"),
            Ordering::Greater
        );
    }

    /// MAP-007: An der Datei zeigt sich, zu welcher Art ein Paket gehört.
    #[test]
    fn map_007_kinds_own_their_files() {
        let files = [
            ("navdata.sqlite", PackageKind::Navdata),
            ("luftfahrt.pmtiles", PackageKind::AeroLayer),
            ("germany.pmtiles", PackageKind::BaseMap),
            ("gelaende.ofdterr", PackageKind::Terrain),
            ("schummerung.pmtiles", PackageKind::Hillshade),
        ];
        for (file, owner) in files {
            for kind in PackageKind::ALL {
                assert_eq!(kind.owns_file(file), kind == owner, "{file} {kind:?}");
            }
        }
        assert!(!PackageKind::BaseMap.owns_file("unter/germany.pmtiles"));
        assert!(!PackageKind::BaseMap.owns_file("germany.mbtiles"));
    }
}
