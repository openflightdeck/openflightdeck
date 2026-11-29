//! Welche Lufträume warnen, und bis zu welcher Stufe.

use ofd_navdata::{Airspace, AirspaceClass, AirspaceKind};

/// Stufe einer Warnung, von schwach nach stark geordnet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AlertLevel {
    /// Hinweis: zur Kenntnis.
    Notice,
    /// Vorsicht (Amber): gleich ist etwas zu tun.
    Caution,
    /// Warnung (Rot, mit Ton): Einflug steht unmittelbar bevor oder ist
    /// geschehen.
    Warning,
}

/// Die höchste Stufe, die eine Warnung vor diesem Luftraum erreichen kann;
/// `None`, wenn er nie warnt.
///
/// - **Warnung:** Lufträume, in die ein VFR-Flug nur mit Freigabe einfliegen
///   darf oder gar nicht: Klassen A bis D gleich welcher Art, Kontrollzonen,
///   Flugbeschränkungs- und Sperrgebiete, zeitweise reservierte und
///   abgetrennte Lufträume.
/// - **Vorsicht:** Lufträume mit einer Auflage oder einer Gefahr: TMZ, RMZ,
///   Flugplatzverkehrszonen, Verkehrsinformationszonen, Gefahrengebiete,
///   ADIZ.
/// - **Hinweis:** Gebiete, die man kennen sollte, ohne dass der Einflug an
///   etwas gebunden wäre: Luftsport (Fallschirmsprung), Schutzgebiete,
///   Überflugbeschränkungen, militärische Übungsgebiete und -strecken. Dazu
///   Lufträume, deren Art das Datenmodell nicht kennt: Sie sollen nicht
///   stillschweigend verschwinden.
/// - **Keine:** großräumige Gebiete (FIR, UIR, FIS- und ACC-Sektoren),
///   Luftstraßen, Segelflug- und VFR-Sektoren und alle übrigen Lufträume der
///   Klassen E bis G.
///
/// Ein Luftraum, den die Quelle als „aktiv nach NOTAM“, „auf Anfrage“ oder
/// „bei Bedarf“ kennzeichnet, bringt es höchstens auf Vorsicht: Er ist an
/// den meisten Tagen nicht aktiv, und eine rote Warnung, die meistens nicht
/// stimmt, lehrt das Wegdrücken. Ob er aktiv ist, weiß der Kern erst mit den
/// NOTAMs.
///
/// Die Betriebszeiten je Wochentag kennt das Datenmodell noch nicht. Ein
/// Beschränkungsgebiet mit festen Zeiten warnt deshalb auch außerhalb dieser
/// Zeiten; das ist die vorsichtige Seite.
#[must_use]
pub fn highest_level(airspace: &Airspace) -> Option<AlertLevel> {
    use AirspaceKind as Kind;
    let by_kind = match airspace.kind {
        Kind::Ctr
        | Kind::MilitaryCtr
        | Kind::Restricted
        | Kind::Prohibited
        | Kind::Tra
        | Kind::Tsa => Some(AlertLevel::Warning),
        Kind::Tmz
        | Kind::Rmz
        | Kind::Atz
        | Kind::Matz
        | Kind::HelicopterTrafficZone
        | Kind::TrafficInformationZone
        | Kind::TrafficInformationArea
        | Kind::Danger
        | Kind::Adiz => Some(AlertLevel::Caution),
        Kind::SportingActivity
        | Kind::ProtectedArea
        | Kind::LowOverflightRestriction
        | Kind::AlertArea
        | Kind::WarningArea
        | Kind::MilitaryTrainingArea
        | Kind::MilitaryTrainingRoute
        | Kind::MilitaryRoute
        | Kind::TransponderSetting
        | Kind::Unknown => Some(AlertLevel::Notice),
        Kind::Other
        | Kind::Tma
        | Kind::Fir
        | Kind::Uir
        | Kind::Airway
        | Kind::GlidingSector
        | Kind::ControlArea
        | Kind::AccSector
        | Kind::FeedingRoute
        | Kind::VfrSector
        | Kind::FisSector
        | Kind::LowerTrafficArea
        | Kind::UpperTrafficArea => None,
    };
    let by_class = match airspace.class {
        AirspaceClass::A | AirspaceClass::B | AirspaceClass::C | AirspaceClass::D => {
            Some(AlertLevel::Warning)
        }
        // Eine Klasse, die das Modell nicht kennt, soll auffallen.
        AirspaceClass::Unknown => Some(AlertLevel::Notice),
        AirspaceClass::E | AirspaceClass::F | AirspaceClass::G | AirspaceClass::Unclassified => {
            None
        }
    };
    // Großräumige Gebiete warnen nie, auch wenn die Quelle ihnen eine Klasse
    // gibt: Man ist immer in einem.
    if matches!(
        airspace.kind,
        Kind::Fir | Kind::Uir | Kind::FisSector | Kind::AccSector
    ) {
        return None;
    }
    let level = by_kind.max(by_class)?;
    let activation = airspace.activation;
    if activation.by_notam || activation.on_request || activation.on_demand {
        Some(level.min(AlertLevel::Caution))
    } else {
        Some(level)
    }
}
