//! Kurze Bezeichnungen für die Anzeige, damit CLI und App dieselben Wörter
//! benutzen.

use ofd_navdata::{AirspaceClass, AirspaceKind};

/// Kurzzeichen einer Luftraumklasse, wie es auf der Karte steht.
#[must_use]
pub fn airspace_class(class: AirspaceClass) -> &'static str {
    match class {
        AirspaceClass::A => "A",
        AirspaceClass::B => "B",
        AirspaceClass::C => "C",
        AirspaceClass::D => "D",
        AirspaceClass::E => "E",
        AirspaceClass::F => "F",
        AirspaceClass::G => "G",
        AirspaceClass::Unclassified => "–",
        AirspaceClass::Unknown => "unbekannt",
    }
}

/// Kurzbezeichnung der Art eines Luftraums.
#[must_use]
pub fn airspace_kind(kind: AirspaceKind) -> &'static str {
    match kind {
        AirspaceKind::Other => "Sonstiger",
        AirspaceKind::Restricted => "ED-R",
        AirspaceKind::Danger => "ED-D",
        AirspaceKind::Prohibited => "ED-P",
        AirspaceKind::Ctr => "CTR",
        AirspaceKind::Tmz => "TMZ",
        AirspaceKind::Rmz => "RMZ",
        AirspaceKind::Tma => "TMA",
        AirspaceKind::Tra => "TRA",
        AirspaceKind::Tsa => "TSA",
        AirspaceKind::Fir => "FIR",
        AirspaceKind::Uir => "UIR",
        AirspaceKind::Adiz => "ADIZ",
        AirspaceKind::Atz => "ATZ",
        AirspaceKind::Matz => "MATZ",
        AirspaceKind::Airway => "Luftstraße",
        AirspaceKind::MilitaryTrainingRoute => "MTR",
        AirspaceKind::AlertArea => "Alert Area",
        AirspaceKind::WarningArea => "Warning Area",
        AirspaceKind::ProtectedArea => "Schutzgebiet",
        AirspaceKind::HelicopterTrafficZone => "HTZ",
        AirspaceKind::GlidingSector => "Segelflugsektor",
        AirspaceKind::TransponderSetting => "TRP",
        AirspaceKind::TrafficInformationZone => "TIZ",
        AirspaceKind::TrafficInformationArea => "TIA",
        AirspaceKind::MilitaryTrainingArea => "MTA",
        AirspaceKind::ControlArea => "CTA",
        AirspaceKind::AccSector => "ACC-Sektor",
        AirspaceKind::SportingActivity => "Luftsport",
        AirspaceKind::LowOverflightRestriction => "Überflugbeschränkung",
        AirspaceKind::MilitaryRoute => "MRT",
        AirspaceKind::FeedingRoute => "TFR",
        AirspaceKind::VfrSector => "VFR-Sektor",
        AirspaceKind::FisSector => "FIS-Sektor",
        AirspaceKind::LowerTrafficArea => "LTA",
        AirspaceKind::UpperTrafficArea => "UTA",
        AirspaceKind::MilitaryCtr => "MCTR",
        AirspaceKind::Unknown => "unbekannt",
    }
}

#[cfg(test)]
mod tests {
    use ofd_navdata::{AirspaceClass, AirspaceKind};

    use super::{airspace_class, airspace_kind};

    /// CLI-005: Jede Art und jede Klasse hat eine Bezeichnung, und keine zwei
    /// Arten heißen gleich.
    #[test]
    fn cli_005_every_kind_and_class_has_a_distinct_label() {
        let kinds: Vec<&str> = AirspaceKind::ALL
            .iter()
            .map(|k| airspace_kind(*k))
            .collect();
        let classes: Vec<&str> = AirspaceClass::ALL
            .iter()
            .map(|c| airspace_class(*c))
            .collect();
        for labels in [&kinds, &classes] {
            for (index, label) in labels.iter().enumerate() {
                assert!(!label.is_empty());
                assert!(
                    labels.iter().skip(index + 1).all(|other| other != label),
                    "{label} doppelt"
                );
            }
        }
    }
}
