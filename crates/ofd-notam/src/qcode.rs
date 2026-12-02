//! Der Q-Code eines NOTAM: Gegenstand und Zustand in fünf Buchstaben.
//!
//! Der zweite und dritte Buchstabe nennen den Gegenstand (`RR`
//! Beschränkungsgebiet, `FA` Flugplatz, `OB` Hindernis), der vierte und
//! fünfte den Zustand (`CA` aktiviert, `LC` geschlossen, `AS` außer
//! Betrieb). Die Tabellen hier sind aus den Tabellen des ICAO-Handbuchs
//! Doc 8126 ins Deutsche übertragen. Gegen das Handbuch geprüft hat sie
//! noch kein Mensch; deshalb zeigt jede Anzeige neben dem Klartext immer
//! auch den Code und den Wortlaut des NOTAM.

use std::fmt;

/// Ein Q-Code ohne das führende `Q`: vier Großbuchstaben.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QCode {
    letters: [u8; 4],
}

/// Grobe Einordnung eines NOTAM nach dem Gegenstand seines Q-Codes. Danach
/// gliedern Listen; die Reihenfolge der Varianten ist die der Anzeige.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Category {
    /// Flugplatz als Ganzes, Pisten, Rollwege, Vorfeld, Dienste am Platz.
    Aerodrome,
    /// Beschränkungs-, Gefahren- und Sperrgebiete und Warnungen vor
    /// Tätigkeiten im Luftraum.
    Airspace,
    /// Hindernisse und ihre Befeuerung.
    Obstacle,
    /// Befeuerung von Pisten, Rollwegen und Anflug.
    Lighting,
    /// Funknavigation, Landehilfen, Satellitennavigation.
    Navigation,
    /// Flugverkehrsdienste, Funk, Radar.
    Services,
    /// Verfahren für An- und Abflug und Strecke.
    Procedure,
    /// Alles andere.
    Other,
    /// Prüfliste der gültigen NOTAMs.
    Checklist,
}

impl Category {
    /// Die Kategorie als Wort für Listen.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Aerodrome => "Flugplatz",
            Self::Airspace => "Luftraum und Warnungen",
            Self::Obstacle => "Hindernisse",
            Self::Lighting => "Befeuerung",
            Self::Navigation => "Navigation",
            Self::Services => "Dienste und Funk",
            Self::Procedure => "Verfahren",
            Self::Other => "Sonstiges",
            Self::Checklist => "Prüfliste",
        }
    }

    /// Kurzes Kennwort für Programme und Kartenstil.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Aerodrome => "aerodrome",
            Self::Airspace => "airspace",
            Self::Obstacle => "obstacle",
            Self::Lighting => "lighting",
            Self::Navigation => "navigation",
            Self::Services => "services",
            Self::Procedure => "procedure",
            Self::Other => "other",
            Self::Checklist => "checklist",
        }
    }
}

impl QCode {
    /// Liest einen Q-Code, wie er in der Q-Zeile steht: das `Q` und danach
    /// genau vier Großbuchstaben.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let rest = text.as_bytes().strip_prefix(b"Q")?;
        let letters: [u8; 4] = rest.try_into().ok()?;
        letters
            .iter()
            .all(u8::is_ascii_uppercase)
            .then_some(Self { letters })
    }

    /// Die zwei Buchstaben des Gegenstands.
    #[must_use]
    pub fn subject(self) -> [u8; 2] {
        let [a, b, _, _] = self.letters;
        [a, b]
    }

    /// Die zwei Buchstaben des Zustands.
    #[must_use]
    pub fn condition(self) -> [u8; 2] {
        let [_, _, c, d] = self.letters;
        [c, d]
    }

    /// Ob der Code den Gegenstand `subject` hat, etwa `"RR"`.
    #[must_use]
    pub fn has_subject(self, subject: &str) -> bool {
        subject.as_bytes() == self.subject()
    }

    /// Ob der Code den Zustand `condition` hat, etwa `"CA"`.
    #[must_use]
    pub fn has_condition(self, condition: &str) -> bool {
        condition.as_bytes() == self.condition()
    }

    /// Ob das NOTAM eine Prüfliste ist (`QKKKK`).
    #[must_use]
    pub fn is_checklist(self) -> bool {
        self.letters == *b"KKKK"
    }

    /// Der Gegenstand in Worten; `None`, wenn die Tabelle ihn nicht kennt.
    #[must_use]
    pub fn subject_text(self) -> Option<&'static str> {
        lookup(SUBJECTS, self.subject())
    }

    /// Der Zustand in Worten; `None`, wenn die Tabelle ihn nicht kennt.
    #[must_use]
    pub fn condition_text(self) -> Option<&'static str> {
        lookup(CONDITIONS, self.condition())
    }

    /// Gegenstand und Zustand als ein Satzteil, etwa „Beschränkungsgebiet:
    /// aktiviert“. Was die Tabelle nicht kennt, steht mit seinem Code da;
    /// geraten wird nicht.
    #[must_use]
    pub fn plain(self) -> String {
        if self.is_checklist() {
            return "Prüfliste der gültigen NOTAMs".to_owned();
        }
        let subject = match self.subject_text() {
            Some(text) => text.to_owned(),
            None => format!("Gegenstand {} (nicht entschlüsselt)", pair(self.subject())),
        };
        match self.condition_text() {
            Some(text) => format!("{subject}: {text}"),
            None => format!(
                "{subject}: Zustand {} (nicht entschlüsselt)",
                pair(self.condition())
            ),
        }
    }

    /// Die grobe Einordnung nach dem Gegenstand.
    #[must_use]
    pub fn category(self) -> Category {
        if self.is_checklist() {
            return Category::Checklist;
        }
        let [first, second] = self.subject();
        match first {
            b'F' | b'M' => Category::Aerodrome,
            b'L' => Category::Lighting,
            b'R' | b'W' => Category::Airspace,
            b'O' if matches!(second, b'B' | b'L') => Category::Obstacle,
            b'N' | b'I' | b'G' => Category::Navigation,
            b'S' | b'C' => Category::Services,
            b'P' => Category::Procedure,
            // Gliederung des Luftraums (FIR, CTR, TMA, Strecken): keine
            // Warnung vor einer Tätigkeit, aber für die Planung Luftraum.
            b'A' => Category::Airspace,
            _ => Category::Other,
        }
    }
}

impl fmt::Display for QCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Q{}", String::from_utf8_lossy(&self.letters))
    }
}

fn pair(letters: [u8; 2]) -> String {
    String::from_utf8_lossy(&letters).into_owned()
}

fn lookup(table: &[(&str, &'static str)], key: [u8; 2]) -> Option<&'static str> {
    table
        .iter()
        .find(|(code, _)| code.as_bytes() == key)
        .map(|(_, text)| *text)
}

/// Gegenstände: zweiter und dritter Buchstabe.
const SUBJECTS: &[(&str, &str)] = &[
    // Gliederung des Luftraums
    ("AA", "Mindesthöhe"),
    ("AC", "Kontrollzone"),
    ("AD", "Luftverteidigungs-Identifizierungszone"),
    ("AE", "Kontrollbezirk"),
    ("AF", "Fluginformationsgebiet"),
    ("AH", "Oberer Kontrollbezirk"),
    ("AL", "Niedrigste nutzbare Flugfläche"),
    ("AN", "Flächennavigationsstrecke"),
    ("AO", "Ozeanischer Kontrollbezirk"),
    ("AP", "Meldepunkt"),
    ("AR", "Flugverkehrsstrecke"),
    ("AT", "Nahverkehrsbereich (TMA)"),
    ("AU", "Oberes Fluginformationsgebiet"),
    ("AV", "Oberes Beratungsgebiet"),
    ("AX", "Kreuzungspunkt"),
    ("AZ", "Flugplatzverkehrszone"),
    // Funk und Überwachung
    ("CA", "Bodenfunkstelle"),
    ("CB", "ADS-B"),
    ("CC", "ADS-C"),
    ("CD", "Datenfunk zwischen Lotse und Pilot (CPDLC)"),
    ("CE", "Streckenradar"),
    ("CG", "Radarführung für den Anflug (GCA)"),
    ("CL", "Selektivruf"),
    ("CM", "Rollfeldradar"),
    ("CP", "Präzisionsanflugradar"),
    ("CR", "Rundsichtradar des Präzisionsanflugradars"),
    ("CS", "Sekundärradar"),
    ("CT", "Nahbereichsradar"),
    // Einrichtungen und Dienste am Flugplatz
    ("FA", "Flugplatz"),
    ("FB", "Messgerät für die Bremswirkung"),
    ("FC", "Messgerät für die Wolkenuntergrenze"),
    ("FD", "Andocksystem"),
    ("FE", "Sauerstoff"),
    ("FF", "Feuerwehr und Rettung"),
    ("FG", "Rollkontrolle"),
    ("FH", "Hubschrauberlandefläche"),
    ("FI", "Enteisung von Luftfahrzeugen"),
    ("FJ", "Öl"),
    ("FL", "Landerichtungsanzeiger"),
    ("FM", "Wetterdienst"),
    ("FO", "Nebelauflösung"),
    ("FP", "Hubschrauberflugplatz"),
    ("FS", "Schneeräumgerät"),
    ("FT", "Sichtweitenmessgerät"),
    ("FU", "Kraftstoff"),
    ("FW", "Windrichtungsanzeiger"),
    ("FZ", "Zoll und Einreise"),
    // Satellitennavigation
    ("GA", "Satellitennavigation am Flugplatz"),
    ("GW", "Satellitennavigation im Gebiet"),
    // Landehilfen
    ("IC", "ILS"),
    ("ID", "DME am ILS"),
    ("IG", "Gleitweg des ILS"),
    ("II", "Haupteinflugzeichen innen"),
    ("IL", "Landekurs des ILS"),
    ("IM", "Haupteinflugzeichen Mitte"),
    ("IN", "Landekurssender ohne ILS"),
    ("IO", "Voreinflugzeichen"),
    ("IS", "ILS Kategorie I"),
    ("IT", "ILS Kategorie II"),
    ("IU", "ILS Kategorie III"),
    ("IW", "MLS"),
    ("IX", "Anflugfunkfeuer außen"),
    ("IY", "Anflugfunkfeuer Mitte"),
    // Prüfliste
    ("KK", "Prüfliste"),
    // Befeuerung
    ("LA", "Anflugbefeuerung"),
    ("LB", "Flugplatzleuchtfeuer"),
    ("LC", "Pistenmittellinienbefeuerung"),
    ("LD", "Befeuerung des Landerichtungsanzeigers"),
    ("LE", "Pistenrandbefeuerung"),
    ("LF", "Blitzfeuer im Anflug"),
    ("LG", "Vom Piloten geschaltete Befeuerung"),
    ("LH", "Hochleistungs-Pistenbefeuerung"),
    ("LI", "Kennfeuer am Pistenende"),
    ("LJ", "Befeuerung zur Ausrichtung auf die Piste"),
    ("LK", "Anflugbefeuerung für Kategorie II"),
    ("LL", "Pistenbefeuerung geringer Stärke"),
    ("LM", "Pistenbefeuerung mittlerer Stärke"),
    ("LP", "PAPI"),
    ("LR", "Gesamte Befeuerung der Landefläche"),
    ("LS", "Stoppbahnbefeuerung"),
    ("LT", "Schwellenbefeuerung"),
    ("LU", "Gleitwinkelbefeuerung für Hubschrauber"),
    ("LV", "VASIS"),
    ("LW", "Befeuerung des Hubschrauberflugplatzes"),
    ("LX", "Rollbahnmittellinienbefeuerung"),
    ("LY", "Rollbahnrandbefeuerung"),
    ("LZ", "Aufsetzzonenbefeuerung"),
    // Bewegungsflächen
    ("MA", "Bewegungsfläche"),
    ("MB", "Tragfähigkeit"),
    ("MC", "Freifläche"),
    ("MD", "Verfügbare Strecken"),
    ("MG", "Rollführung"),
    ("MH", "Fanganlage"),
    ("MK", "Abstellfläche"),
    ("MM", "Tagesmarkierung"),
    ("MN", "Vorfeld"),
    ("MO", "Haltebalken"),
    ("MP", "Abstellpositionen"),
    ("MR", "Piste"),
    ("MS", "Stoppbahn"),
    ("MT", "Schwelle"),
    ("MU", "Wendefläche der Piste"),
    ("MW", "Streifen und Schultern"),
    ("MX", "Rollbahn"),
    ("MY", "Schnellabrollbahn"),
    // Funknavigation
    ("NA", "Alle Funknavigationsanlagen"),
    ("NB", "NDB"),
    ("NC", "DECCA"),
    ("ND", "DME"),
    ("NF", "Fächerfunkfeuer"),
    ("NL", "Anflugfunkfeuer"),
    ("NM", "VOR/DME"),
    ("NN", "TACAN"),
    ("NO", "OMEGA"),
    ("NT", "VORTAC"),
    ("NV", "VOR"),
    ("NX", "Peilstelle"),
    // Sonstige Informationen
    ("OA", "Flugberatungsdienst"),
    ("OB", "Hindernis"),
    ("OE", "Einflugbestimmungen"),
    ("OL", "Hindernisbefeuerung"),
    ("OR", "Rettungsleitstelle"),
    // Verfahren
    ("PA", "Standard-Instrumentenanflugstrecke (STAR)"),
    ("PB", "Standard-Sichtanflug"),
    ("PC", "Verfahren für Notlagen"),
    ("PD", "Standard-Instrumentenabflugstrecke (SID)"),
    ("PE", "Standard-Sichtabflug"),
    ("PF", "Verkehrsflussregelung"),
    ("PH", "Warteverfahren"),
    ("PI", "Instrumentenanflugverfahren"),
    ("PK", "Sichtanflugverfahren"),
    ("PL", "Bearbeitung von Flugplänen"),
    ("PM", "Betriebsmindestbedingungen des Flugplatzes"),
    ("PN", "Lärmschutzverfahren"),
    ("PO", "Hindernisfreihöhe"),
    ("PR", "Verfahren bei Funkausfall"),
    ("PT", "Übergangshöhe oder Übergangsfläche"),
    ("PU", "Fehlanflugverfahren"),
    ("PX", "Mindestwartehöhe"),
    (
        "PZ",
        "Verfahren für die Luftverteidigungs-Identifizierungszone",
    ),
    // Luftraumbeschränkungen
    ("RA", "Luftraumreservierung"),
    ("RD", "Gefahrengebiet"),
    ("RM", "Militärisches Übungsgebiet"),
    ("RO", "Überflug"),
    ("RP", "Sperrgebiet"),
    ("RR", "Beschränkungsgebiet"),
    ("RT", "Zeitweiliges Beschränkungsgebiet"),
    // Flugverkehrsdienste
    ("SA", "ATIS"),
    ("SB", "Meldestelle für Flugverkehrsdienste"),
    ("SC", "Bezirkskontrolle"),
    ("SE", "Fluginformationsdienst"),
    ("SF", "Flugplatzinformationsdienst (AFIS)"),
    ("SL", "Verkehrsflusszentrale"),
    ("SO", "Ozeanische Bezirkskontrolle"),
    ("SP", "Anflugkontrolle"),
    ("SS", "Flugberatungsstelle"),
    ("ST", "Flugplatzkontrolle (Turm)"),
    ("SU", "Obere Bezirkskontrolle"),
    ("SV", "VOLMET"),
    ("SY", "Oberer Beratungsdienst"),
    // Warnungen
    ("WA", "Flugvorführung"),
    ("WB", "Kunstflug"),
    ("WC", "Fesselballon oder Drachen"),
    ("WD", "Sprengung von Kampfmitteln"),
    ("WE", "Übungen"),
    ("WF", "Luftbetankung"),
    ("WG", "Segelflug"),
    ("WH", "Sprengarbeiten"),
    ("WJ", "Schleppflüge mit Banner oder Ziel"),
    ("WL", "Aufstieg von Freiballonen"),
    ("WM", "Schießen mit Flugkörpern, Geschützen oder Raketen"),
    ("WP", "Fallschirmspringen, Gleitschirm- oder Drachenflug"),
    ("WR", "Radioaktive oder giftige Stoffe"),
    ("WS", "Abfackeln oder Abblasen von Gas"),
    ("WT", "Massenbewegung von Luftfahrzeugen"),
    ("WU", "Unbemannte Luftfahrzeuge"),
    ("WV", "Formationsflug"),
    ("WW", "Vulkanische Tätigkeit"),
    ("WY", "Vermessungsflüge"),
    ("WZ", "Modellflug"),
    // Sonstiges
    ("XX", "Sonstiges"),
];

/// Zustände: vierter und fünfter Buchstabe.
const CONDITIONS: &[(&str, &str)] = &[
    // Verfügbarkeit
    ("AC", "zur Wartung außer Betrieb"),
    ("AD", "bei Tag verfügbar"),
    ("AF", "im Flug vermessen und zuverlässig"),
    ("AG", "in Betrieb, nur am Boden geprüft"),
    ("AH", "Betriebszeiten jetzt"),
    ("AK", "wieder im normalen Betrieb"),
    ("AL", "in Betrieb mit den veröffentlichten Einschränkungen"),
    ("AM", "nur für militärischen Betrieb"),
    ("AN", "bei Nacht verfügbar"),
    ("AO", "in Betrieb"),
    ("AP", "verfügbar nach vorheriger Genehmigung"),
    ("AR", "verfügbar auf Anfrage"),
    ("AS", "außer Betrieb"),
    ("AU", "nicht verfügbar"),
    ("AW", "ganz zurückgezogen"),
    ("AX", "angekündigte Abschaltung aufgehoben"),
    // Änderungen
    ("CA", "aktiviert"),
    ("CC", "abgeschlossen"),
    ("CD", "deaktiviert"),
    ("CE", "errichtet"),
    ("CF", "Frequenz geändert"),
    ("CG", "herabgestuft"),
    ("CH", "geändert"),
    ("CI", "Kennung oder Rufzeichen geändert"),
    ("CL", "neu ausgerichtet"),
    ("CM", "versetzt"),
    ("CN", "abgesagt"),
    ("CO", "in Betrieb"),
    ("CP", "in Betrieb mit verminderter Leistung"),
    ("CR", "vorübergehend ersetzt"),
    ("CS", "eingerichtet"),
    ("CT", "im Test, nicht benutzen"),
    // Gefahren
    ("HA", "Bremswirkung"),
    ("HB", "Reibungsbeiwert"),
    ("HC", "mit festgefahrenem Schnee bedeckt"),
    ("HD", "mit trockenem Schnee bedeckt"),
    ("HE", "mit Wasser bedeckt"),
    ("HF", "frei von Schnee und Eis"),
    ("HG", "Mäharbeiten"),
    ("HH", "Gefahr"),
    ("HI", "mit Eis bedeckt"),
    ("HJ", "Start geplant"),
    ("HK", "Vogelzug"),
    ("HL", "Schneeräumung abgeschlossen"),
    ("HM", "gekennzeichnet"),
    ("HN", "mit nassem Schnee oder Matsch bedeckt"),
    ("HO", "vom Schnee verdeckt"),
    ("HP", "Schneeräumung läuft"),
    ("HQ", "Betrieb abgesagt"),
    ("HR", "stehendes Wasser"),
    ("HS", "Streuarbeiten"),
    ("HT", "Anflug nur nach dem Signalfeld"),
    ("HU", "Start läuft"),
    ("HV", "Arbeiten abgeschlossen"),
    ("HW", "Arbeiten im Gang"),
    ("HX", "Ansammlung von Vögeln"),
    ("HY", "Schneewälle"),
    ("HZ", "mit gefrorenen Spurrillen bedeckt"),
    // Einschränkungen
    ("LA", "in Betrieb mit Notstrom"),
    ("LB", "den dort stationierten Luftfahrzeugen vorbehalten"),
    ("LC", "geschlossen"),
    ("LD", "unsicher"),
    ("LE", "in Betrieb ohne Notstrom"),
    ("LF", "gestört"),
    ("LG", "in Betrieb ohne Kennung"),
    ("LH", "nicht benutzbar für schwerere Luftfahrzeuge"),
    ("LI", "geschlossen für Instrumentenflug"),
    ("LK", "in Betrieb als Festfeuer"),
    ("LL", "benutzbar in begrenzter Länge und Breite"),
    ("LN", "bei Nacht geschlossen"),
    ("LP", "verboten"),
    ("LR", "Luftfahrzeuge auf Pisten und Rollbahnen beschränkt"),
    ("LS", "Unterbrechungen möglich"),
    ("LT", "eingeschränkt"),
    ("LV", "geschlossen für Sichtflug"),
    ("LW", "findet statt"),
    ("LX", "in Betrieb, Vorsicht geboten"),
    // Sonstiges
    ("TT", "Hinweis auf eine Veröffentlichung"),
    ("XX", "siehe Text"),
];

#[cfg(test)]
mod tests {
    use super::{CONDITIONS, Category, QCode, SUBJECTS};

    /// NTM-001: Ein Q-Code ist das `Q` und vier Großbuchstaben; alles
    /// andere wird abgelehnt.
    #[test]
    fn ntm_001_qcode_reads_four_letters() {
        let code = QCode::parse("QRRCA").unwrap();
        assert!(code.has_subject("RR"));
        assert!(code.has_condition("CA"));
        assert_eq!(code.to_string(), "QRRCA");
        for bad in ["", "Q", "QRRC", "RRCA", "QRRCAX", "qrrca", "QRR1A", "QRRCÄ"] {
            assert_eq!(QCode::parse(bad), None, "{bad}");
        }
    }

    /// NTM-003: Der Klartext nennt Gegenstand und Zustand; Unbekanntes
    /// steht mit seinem Code da.
    #[test]
    fn ntm_003_qcode_in_plain_words() {
        let plain = |code: &str| QCode::parse(code).unwrap().plain();
        assert_eq!(plain("QRRCA"), "Beschränkungsgebiet: aktiviert");
        assert_eq!(plain("QFALC"), "Flugplatz: geschlossen");
        assert_eq!(plain("QOBCE"), "Hindernis: errichtet");
        assert_eq!(plain("QOLAS"), "Hindernisbefeuerung: außer Betrieb");
        assert_eq!(plain("QWULW"), "Unbemannte Luftfahrzeuge: findet statt");
        assert_eq!(plain("QROLP"), "Überflug: verboten");
        assert_eq!(plain("QKKKK"), "Prüfliste der gültigen NOTAMs");
        assert_eq!(plain("QAFXX"), "Fluginformationsgebiet: siehe Text");
        assert_eq!(
            plain("QZZCA"),
            "Gegenstand ZZ (nicht entschlüsselt): aktiviert"
        );
        assert_eq!(
            plain("QRRZZ"),
            "Beschränkungsgebiet: Zustand ZZ (nicht entschlüsselt)"
        );
    }

    /// NTM-003: Die Einordnung folgt dem Gegenstand.
    #[test]
    fn ntm_003_qcode_category() {
        let category = |code: &str| QCode::parse(code).unwrap().category();
        assert_eq!(category("QFALC"), Category::Aerodrome);
        assert_eq!(category("QMRLC"), Category::Aerodrome);
        assert_eq!(category("QRRCA"), Category::Airspace);
        assert_eq!(category("QWPLW"), Category::Airspace);
        assert_eq!(category("QOBCE"), Category::Obstacle);
        assert_eq!(category("QOLAS"), Category::Obstacle);
        assert_eq!(category("QOAXX"), Category::Other);
        assert_eq!(category("QLPAS"), Category::Lighting);
        assert_eq!(category("QNVAS"), Category::Navigation);
        assert_eq!(category("QICCT"), Category::Navigation);
        assert_eq!(category("QSTAH"), Category::Services);
        assert_eq!(category("QPICH"), Category::Procedure);
        assert_eq!(category("QKKKK"), Category::Checklist);
        assert_eq!(category("QXXXX"), Category::Other);
    }

    /// Jeder Code steht genau einmal in seiner Tabelle und hat zwei
    /// Großbuchstaben.
    #[test]
    fn tables_have_unique_two_letter_codes() {
        for table in [SUBJECTS, CONDITIONS] {
            for (index, (code, text)) in table.iter().enumerate() {
                assert_eq!(code.len(), 2, "{code}");
                assert!(code.bytes().all(|b| b.is_ascii_uppercase()), "{code}");
                assert!(!text.is_empty());
                assert!(
                    table.iter().skip(index + 1).all(|(other, _)| other != code),
                    "{code} steht doppelt"
                );
            }
        }
    }
}
