//! Eigene Checklisten (CHK-001).
//!
//! Eine Checkliste gehört zu einem Flugzeug und besteht aus Punkten in fester
//! Reihenfolge. Jeder Punkt hat einen Text („Kraftstoffhahn“) und, wenn der
//! Pilot das so schreibt, eine Antwort („AUF“). Die App liefert keine
//! Checklisten mit: Der Pilot schreibt seine aus dem Flughandbuch seines
//! Flugzeugs ab, und maßgeblich bleibt das Flughandbuch.
//!
//! Geschrieben wird eine Checkliste als Text, ein Punkt je Zeile. Text und
//! Antwort trennt, was auf Papier üblich ist: eine Punktreihe, ein Tabulator,
//! ein Gedankenstrich oder ein Doppelpunkt.

use std::fmt;

/// So viele Checklisten hat ein Flugzeug höchstens.
pub const MAX_CHECKLISTS: usize = 40;

/// So viele Punkte hat eine Checkliste höchstens.
pub const MAX_CHECKLIST_ITEMS: usize = 150;

/// Längster Name einer Checkliste in Zeichen.
pub const MAX_CHECKLIST_NAME_CHARS: usize = 60;

/// Längster Text eines Punkts in Zeichen.
pub const MAX_ITEM_CHARS: usize = 120;

/// Längste Antwort eines Punkts in Zeichen.
pub const MAX_RESPONSE_CHARS: usize = 60;

/// Wofür eine Checkliste da ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ChecklistKind {
    /// Für den normalen Ablauf, z.B. „Vor dem Anlassen“.
    #[default]
    Normal,
    /// Für einen Notfall, z.B. „Motorausfall im Flug“.
    Emergency,
}

impl ChecklistKind {
    /// Beide Arten in der Reihenfolge der Auswahl.
    pub const ALL: [Self; 2] = [Self::Normal, Self::Emergency];

    /// Feste Kennung, für den gesicherten Stand und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Emergency => "emergency",
        }
    }

    /// Die Art zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.code() == code)
    }
}

impl fmt::Display for ChecklistKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Normal => "Normal",
            Self::Emergency => "Notfall",
        })
    }
}

/// Ein Punkt einer Checkliste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistItem {
    /// Was zu prüfen ist, z.B. „Kraftstoffhahn“.
    pub text: String,
    /// Die Antwort, z.B. „AUF“.
    pub response: Option<String>,
}

/// Warum eine Checkliste nicht angenommen wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChecklistError {
    /// Der Name fehlt.
    NameMissing,
    /// Der Name ist länger als [`MAX_CHECKLIST_NAME_CHARS`].
    NameTooLong,
    /// Die Checkliste hat keinen Punkt.
    NoItems,
    /// Die Checkliste hat mehr als [`MAX_CHECKLIST_ITEMS`] Punkte.
    TooManyItems,
    /// Der Text eines Punkts ist länger als [`MAX_ITEM_CHARS`].
    ItemTooLong {
        /// Nummer des Punkts, ab 1.
        item: usize,
    },
    /// Die Antwort eines Punkts ist länger als [`MAX_RESPONSE_CHARS`].
    ResponseTooLong {
        /// Nummer des Punkts, ab 1.
        item: usize,
    },
}

impl fmt::Display for ChecklistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NameMissing => write!(f, "die Checkliste braucht einen Namen"),
            Self::NameTooLong => write!(
                f,
                "der Name der Checkliste darf höchstens {MAX_CHECKLIST_NAME_CHARS} Zeichen haben"
            ),
            Self::NoItems => write!(f, "die Checkliste braucht mindestens einen Punkt"),
            Self::TooManyItems => write!(
                f,
                "eine Checkliste hat höchstens {MAX_CHECKLIST_ITEMS} Punkte"
            ),
            Self::ItemTooLong { item } => write!(
                f,
                "Punkt {item}: Der Text darf höchstens {MAX_ITEM_CHARS} Zeichen haben"
            ),
            Self::ResponseTooLong { item } => write!(
                f,
                "Punkt {item}: Die Antwort darf höchstens {MAX_RESPONSE_CHARS} Zeichen haben"
            ),
        }
    }
}

impl std::error::Error for ChecklistError {}

/// Eine Checkliste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Checklist {
    /// Name, z.B. „Vor dem Anlassen“.
    pub name: String,
    /// Wofür sie da ist.
    pub kind: ChecklistKind,
    /// Die Punkte in der Reihenfolge, in der sie abgearbeitet werden.
    pub items: Vec<ChecklistItem>,
}

/// Was in einer Zeile Text und Antwort trennt, wenn weder Tabulator noch
/// Punktreihe vorkommen: das früheste davon.
const SEPARATORS: [&str; 4] = [" – ", " — ", ": ", " - "];

/// Teilt eine Zeile in Text und Antwort.
fn split_line(line: &str) -> (String, Option<String>) {
    let tidy = |part: &str| part.split_whitespace().collect::<Vec<_>>().join(" ");
    let pair = |text: &str, response: &str| {
        let response = tidy(response);
        (tidy(text), (!response.is_empty()).then_some(response))
    };
    if let Some((text, response)) = line.split_once('\t') {
        return pair(text, response);
    }
    // Eine Punktreihe: mindestens zwei Punkte hintereinander oder ein
    // Auslassungszeichen, wie es die Tastatur aus drei Punkten macht.
    let dots = |c: char| c == '.' || c == '…';
    let mut start = None;
    let mut run = 0_usize;
    for (index, c) in line.char_indices() {
        if dots(c) {
            run += if c == '…' { 2 } else { 1 };
            let first = *start.get_or_insert(index);
            if run >= 2 {
                let text = line.get(..first).unwrap_or("");
                let rest = line.get(first..).unwrap_or("").trim_start_matches(dots);
                // Eine Punktreihe am Zeilenanfang trennt nichts.
                if !text.trim().is_empty() {
                    return pair(text, rest);
                }
            }
        } else {
            start = None;
            run = 0;
        }
    }
    let earliest = SEPARATORS
        .iter()
        .filter_map(|separator| line.find(separator).map(|at| (at, separator.len())))
        .min();
    match earliest {
        Some((at, length)) if !line.get(..at).unwrap_or("").trim().is_empty() => pair(
            line.get(..at).unwrap_or(""),
            line.get(at + length..).unwrap_or(""),
        ),
        _ => (tidy(line), None),
    }
}

impl Checklist {
    /// Prüft die Checkliste und räumt sie auf: Leerraum um Name, Texte und
    /// Antworten fällt weg, Punkte ohne Text auch, eine leere Antwort gilt
    /// als keine.
    pub fn checked(mut self) -> Result<Self, ChecklistError> {
        let tidy = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
        self.name = tidy(&self.name);
        if self.name.is_empty() {
            return Err(ChecklistError::NameMissing);
        }
        if self.name.chars().count() > MAX_CHECKLIST_NAME_CHARS {
            return Err(ChecklistError::NameTooLong);
        }
        self.items = self
            .items
            .into_iter()
            .map(|item| ChecklistItem {
                text: tidy(&item.text),
                response: item
                    .response
                    .map(|response| tidy(&response))
                    .filter(|response| !response.is_empty()),
            })
            .filter(|item| !item.text.is_empty())
            .collect();
        if self.items.is_empty() {
            return Err(ChecklistError::NoItems);
        }
        if self.items.len() > MAX_CHECKLIST_ITEMS {
            return Err(ChecklistError::TooManyItems);
        }
        for (number, item) in (1..).zip(&self.items) {
            if item.text.chars().count() > MAX_ITEM_CHARS {
                return Err(ChecklistError::ItemTooLong { item: number });
            }
            if item
                .response
                .as_ref()
                .is_some_and(|response| response.chars().count() > MAX_RESPONSE_CHARS)
            {
                return Err(ChecklistError::ResponseTooLong { item: number });
            }
        }
        Ok(self)
    }

    /// Liest eine Checkliste aus Text: ein Punkt je Zeile, leere Zeilen
    /// zählen nicht. Text und Antwort trennt ein Tabulator, eine Punktreihe
    /// (`Kraftstoffhahn .... AUF`), ein Gedankenstrich oder ein Doppelpunkt.
    pub fn from_text(name: &str, kind: ChecklistKind, text: &str) -> Result<Self, ChecklistError> {
        Self {
            name: name.to_owned(),
            kind,
            items: text
                .lines()
                .map(split_line)
                .map(|(text, response)| ChecklistItem { text, response })
                .collect(),
        }
        .checked()
    }

    /// Die Punkte als Text, wie [`Self::from_text`] ihn liest: ein Punkt je
    /// Zeile, die Antwort hinter einer Punktreihe.
    #[must_use]
    pub fn to_text(&self) -> String {
        self.items
            .iter()
            .map(|item| match &item.response {
                Some(response) => format!("{} .... {response}", item.text),
                None => item.text.clone(),
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::{Checklist, ChecklistError, ChecklistItem, ChecklistKind};

    fn item(text: &str, response: Option<&str>) -> ChecklistItem {
        ChecklistItem {
            text: text.to_owned(),
            response: response.map(str::to_owned),
        }
    }

    /// CHK-001: Eine Checkliste aus Text, so wie man sie vom Papier
    /// abschreibt. Jede übliche Schreibweise trennt Text und Antwort; die
    /// Reihenfolge bleibt.
    #[test]
    fn chk_001_checklist_from_text() {
        let text = "Kraftstoffhahn .... AUF\n\
                    \n\
                    Hauptschalter\tEIN\n\
                    Klappen: 10°\n\
                    Trimmung – Start\n\
                    Magnete: L - R - BEIDE\n\
                    Bremsen - gesetzt\n\
                    Türen und Gurte\n\
                    Gemisch… REICH\n\
                      Öldruck   ........   grün  \n\
                    Flughöhe 2.500 ft halten";
        let list = Checklist::from_text("  Vor dem  Start ", ChecklistKind::Normal, text).unwrap();
        assert_eq!(list.name, "Vor dem Start");
        assert_eq!(
            list.items,
            vec![
                item("Kraftstoffhahn", Some("AUF")),
                item("Hauptschalter", Some("EIN")),
                item("Klappen", Some("10°")),
                item("Trimmung", Some("Start")),
                item("Magnete", Some("L - R - BEIDE")),
                item("Bremsen", Some("gesetzt")),
                item("Türen und Gurte", None),
                item("Gemisch", Some("REICH")),
                item("Öldruck", Some("grün")),
                // Ein einzelner Punkt in einer Zahl trennt nichts.
                item("Flughöhe 2.500 ft halten", None),
            ]
        );
        // Als Text zurück und wieder gelesen: dieselbe Checkliste.
        let written = list.to_text();
        assert!(written.starts_with("Kraftstoffhahn .... AUF\nHauptschalter .... EIN\n"));
        assert_eq!(
            Checklist::from_text("Vor dem Start", ChecklistKind::Normal, &written).unwrap(),
            list
        );
        for kind in ChecklistKind::ALL {
            assert_eq!(ChecklistKind::from_code(kind.code()), Some(kind));
        }
        assert_eq!(ChecklistKind::Emergency.to_string(), "Notfall");
        assert_eq!(ChecklistKind::from_code("abnormal"), None);
    }

    /// CHK-001: Unbrauchbare Checklisten werden mit Grund abgelehnt.
    #[test]
    fn chk_001_unusable_checklists_are_rejected() {
        let from = |name: &str, text: &str| Checklist::from_text(name, ChecklistKind::Normal, text);
        assert_eq!(from("  ", "Punkt"), Err(ChecklistError::NameMissing));
        assert_eq!(
            from(&"x".repeat(61), "Punkt"),
            Err(ChecklistError::NameTooLong)
        );
        assert_eq!(from("Leer", " \n\n  "), Err(ChecklistError::NoItems));
        let many = vec!["Punkt"; 151].join("\n");
        assert_eq!(from("Lang", &many), Err(ChecklistError::TooManyItems));
        assert!(from("Lang", &vec!["Punkt"; 150].join("\n")).is_ok());
        let long = format!("Erster\n{}", "y".repeat(121));
        let err = from("Text", &long).unwrap_err();
        assert_eq!(err, ChecklistError::ItemTooLong { item: 2 });
        assert!(err.to_string().contains("Punkt 2"));
        let answer = format!("Erster .... {}", "z".repeat(61));
        assert_eq!(
            from("Antwort", &answer),
            Err(ChecklistError::ResponseTooLong { item: 1 })
        );
        // Eine Zeile, die mit dem Trennzeichen beginnt, ist ein Punkt ohne
        // Antwort und kein Punkt ohne Text.
        let odd = from("Seltsam", ".... nur Antwort\n: auch").unwrap();
        assert_eq!(
            odd.items,
            vec![item(".... nur Antwort", None), item(": auch", None)]
        );
    }
}
