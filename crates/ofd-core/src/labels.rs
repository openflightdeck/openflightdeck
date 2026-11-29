//! Kurze Bezeichnungen für die Anzeige, damit CLI und App dieselben Wörter
//! benutzen.

use ofd_navdata::{
    AirportKind, Airspace, AirspaceClass, AirspaceKind, FrequencyKind, NavaidKind, RunwayStatus,
    Surface,
};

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

/// Bezeichnung der Art eines Flugplatzes.
#[must_use]
pub fn airport_kind(kind: AirportKind) -> &'static str {
    match kind {
        AirportKind::Airport => "Flughafen",
        AirportKind::GliderSite => "Segelfluggelände",
        AirportKind::AirfieldCivil => "Flugplatz",
        AirportKind::InternationalAirport => "Internationaler Flughafen",
        AirportKind::HeliportMilitary => "Hubschrauberlandeplatz (militärisch)",
        AirportKind::MilitaryAerodrome => "Militärflugplatz",
        AirportKind::UltralightSite => "UL-Gelände",
        AirportKind::HeliportCivil => "Hubschrauberlandeplatz",
        AirportKind::Closed => "Geschlossener Flugplatz",
        AirportKind::AirfieldIfr => "Flugplatz mit IFR-Verfahren",
        AirportKind::AirfieldWater => "Wasserflugplatz",
        AirportKind::LandingStrip => "Landestreifen",
        AirportKind::AgriculturalStrip => "Landwirtschaftlicher Landestreifen",
        AirportKind::Altiport => "Gebirgsflugplatz",
        AirportKind::Unknown => "Flugplatz unbekannter Art",
    }
}

/// Bezeichnung der Art eines Funkfeuers.
#[must_use]
pub fn navaid_kind(kind: NavaidKind) -> &'static str {
    match kind {
        NavaidKind::Dme => "DME",
        NavaidKind::Tacan => "TACAN",
        NavaidKind::Ndb => "NDB",
        NavaidKind::Vor => "VOR",
        NavaidKind::VorDme => "VOR/DME",
        NavaidKind::Vortac => "VORTAC",
        NavaidKind::Dvor => "DVOR",
        NavaidKind::DvorDme => "DVOR/DME",
        NavaidKind::Dvortac => "DVORTAC",
        NavaidKind::Unknown => "Funkfeuer unbekannter Art",
    }
}

/// Bezeichnung des Belags einer Piste.
#[must_use]
pub fn surface(surface: Surface) -> &'static str {
    match surface {
        Surface::Asphalt => "Asphalt",
        Surface::Concrete => "Beton",
        Surface::Grass => "Gras",
        Surface::Sand => "Sand",
        Surface::Water => "Wasser",
        Surface::Gravel => "Schotter",
        Surface::Earth => "Erde",
        Surface::Other => "anderer Belag",
        Surface::Unknown => "Belag unbekannt",
    }
}

/// Was zum Betriebszustand einer Piste gesagt werden muss; leer, wenn sie in
/// Betrieb ist.
#[must_use]
pub fn runway_status(status: RunwayStatus) -> &'static str {
    match status {
        RunwayStatus::Active => "",
        RunwayStatus::TemporarilyClosed => "vorübergehend geschlossen",
        RunwayStatus::Closed => "geschlossen",
        RunwayStatus::Unknown => "Betriebszustand unbekannt",
    }
}

/// Wofür eine Frequenz dient.
#[must_use]
pub fn frequency_kind(kind: FrequencyKind) -> &'static str {
    match kind {
        FrequencyKind::Tower => "Turm",
        FrequencyKind::Ground => "Rollkontrolle",
        FrequencyKind::Apron => "Vorfeld",
        FrequencyKind::Delivery => "Freigabe",
        FrequencyKind::Approach => "Anflug",
        FrequencyKind::Departure => "Abflug",
        FrequencyKind::Information => "Info",
        FrequencyKind::Atis => "ATIS",
        FrequencyKind::Fis => "FIS",
        FrequencyKind::Gliding => "Segelflug",
        FrequencyKind::Other => "Sonstige",
    }
}

/// Ob eine Art von Luftraum ein großräumiges Gebiet ist (FIR, UIR, FIS- oder
/// ACC-Sektor), das Listen hinter die übrigen stellen.
#[must_use]
pub fn is_wide_area(kind: AirspaceKind) -> bool {
    matches!(
        kind,
        AirspaceKind::Fir | AirspaceKind::Uir | AirspaceKind::FisSector | AirspaceKind::AccSector
    )
}

/// Die Frequenzen, die die Quelle an einem Luftraum nennt, als Zeilen für
/// die Anzeige: Rufname und Frequenz in MHz, z.B. `MUENCHEN RADAR 125,875`.
/// Die Hauptfrequenz steht vorn. Fehlt der Rufname in der Quelle, steht nur
/// die Frequenz da.
#[must_use]
pub fn airspace_frequencies(airspace: &Airspace) -> Vec<String> {
    let mut frequencies: Vec<_> = airspace.frequencies.iter().collect();
    frequencies.sort_by_key(|frequency| !frequency.primary);
    frequencies
        .into_iter()
        .map(|frequency| {
            let megahertz = format!("{:.3}", frequency.frequency.as_mhz()).replace('.', ",");
            format!("{} {megahertz}", frequency.name).trim().to_owned()
        })
        .collect()
}

/// Was zu einem Luftraum über Art, Klasse und Grenzen hinaus gesagt werden
/// muss: Zusätze zu den Grenzen, Aktivierung und Befristung, wie die Quelle
/// sie nennt.
#[must_use]
pub fn airspace_notes(airspace: &Airspace) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some(minimum) = airspace.lower_minimum {
        notes.push(format!("Untergrenze mindestens {minimum}"));
    }
    if let Some(maximum) = airspace.upper_maximum {
        notes.push(format!("Obergrenze höchstens {maximum}"));
    }
    if airspace.activation.by_notam {
        notes.push("aktiv nach NOTAM".to_owned());
    }
    if airspace.activation.on_request {
        notes.push("aktiv auf Anfrage".to_owned());
    }
    if airspace.activation.on_demand {
        notes.push("aktiv bei Bedarf".to_owned());
    }
    if let Some(from) = airspace.active_from {
        notes.push(format!("gültig ab {from}"));
    }
    if let Some(until) = airspace.active_until {
        notes.push(format!("gültig bis {until}"));
    }
    notes
}

#[cfg(test)]
mod tests {
    use ofd_navdata::{
        AirportKind, AirspaceClass, AirspaceKind, FrequencyKind, NavaidKind, Surface,
    };

    use super::{
        airport_kind, airspace_class, airspace_kind, frequency_kind, is_wide_area, navaid_kind,
        surface,
    };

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
        let airports: Vec<&str> = AirportKind::ALL.iter().map(|k| airport_kind(*k)).collect();
        let navaids: Vec<&str> = NavaidKind::ALL.iter().map(|k| navaid_kind(*k)).collect();
        let surfaces: Vec<&str> = Surface::ALL.iter().map(|s| surface(*s)).collect();
        let frequencies: Vec<&str> = FrequencyKind::ALL
            .iter()
            .map(|k| frequency_kind(*k))
            .collect();
        assert_eq!(
            AirspaceKind::ALL
                .iter()
                .filter(|kind| is_wide_area(**kind))
                .count(),
            4
        );
        for labels in [
            &kinds,
            &classes,
            &airports,
            &navaids,
            &surfaces,
            &frequencies,
        ] {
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
