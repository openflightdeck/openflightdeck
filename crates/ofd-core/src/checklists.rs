//! Checklisten im Flug (CHK-001, CHK-002).
//!
//! Die Checklisten gehören zum Flugzeug, die Haken zum Flug. Die Tafel
//! ([`ChecklistBoard`]) zeigt beides zusammen: jede Checkliste des
//! Flugzeugs mit dem, was im offenen Flug schon abgehakt ist, und welcher
//! Punkt als nächster dran ist.
//!
//! Die App bietet nichts von selbst an und hakt nichts von selbst ab: Der
//! Pilot öffnet die Checkliste, die er braucht, und bestätigt jeden Punkt.

use ofd_flight::{Checklist, ChecklistKind};

use crate::flights::{ChecklistId, FlightExtras, StoredAircraft};

/// Eine Checkliste mit ihrem Stand im offenen Flug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistProgress {
    /// Die Kennung.
    pub id: ChecklistId,
    /// Name, Art und Punkte.
    pub checklist: Checklist,
    /// Je Punkt, ob er abgehakt ist.
    pub done: Vec<bool>,
    /// Zahl der abgehakten Punkte.
    pub checked: usize,
    /// Der erste offene Punkt, ab 0; `None`, wenn alle abgehakt sind.
    pub next_item: Option<usize>,
}

impl ChecklistProgress {
    /// Ob alle Punkte abgehakt sind.
    #[must_use]
    pub fn complete(&self) -> bool {
        self.next_item.is_none()
    }

    /// Der Stand in Worten, wie er unter dem Namen der Checkliste steht:
    /// `6 Punkte`, `2 von 6` oder `fertig`.
    #[must_use]
    pub fn progress_text(&self) -> String {
        let count = self.checklist.items.len();
        if self.checked == count {
            "fertig".to_owned()
        } else if self.checked == 0 {
            if count == 1 {
                "1 Punkt".to_owned()
            } else {
                format!("{count} Punkte")
            }
        } else {
            format!("{} von {count}", self.checked)
        }
    }

    /// Ob noch kein Punkt abgehakt ist.
    #[must_use]
    pub fn untouched(&self) -> bool {
        self.checked == 0
    }
}

/// Die Checklisten des offenen Flugs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChecklistBoard {
    /// Name des Flugzeugs, wenn eines gewählt ist.
    pub aircraft: Option<String>,
    /// Die Checklisten in der Reihenfolge des Flugzeugs.
    pub lists: Vec<ChecklistProgress>,
    /// Die erste Checkliste für den normalen Ablauf, die noch nicht fertig
    /// ist: Sie ist als nächste dran.
    pub next: Option<ChecklistId>,
    /// Ob sich die Checklisten gerade ändern lassen: in der Planung. Im
    /// Flug und danach bietet eine Zeile nur das Öffnen an (UX-020).
    pub editable: bool,
}

/// Die Tafel für das Flugzeug `aircraft` mit den Haken aus `extras`.
pub(crate) fn board(
    aircraft: Option<&StoredAircraft>,
    extras: &FlightExtras,
    editable: bool,
) -> ChecklistBoard {
    let lists: Vec<ChecklistProgress> = aircraft
        .map(|aircraft| {
            aircraft
                .checklists
                .iter()
                .map(|stored| {
                    let ticked = extras.ticked(stored.id);
                    let done: Vec<bool> = (0..stored.checklist.items.len())
                        .map(|item| ticked.contains(&item))
                        .collect();
                    ChecklistProgress {
                        id: stored.id,
                        checklist: stored.checklist.clone(),
                        checked: done.iter().filter(|done| **done).count(),
                        next_item: done.iter().position(|done| !done),
                        done,
                    }
                })
                .collect()
        })
        .unwrap_or_default();
    ChecklistBoard {
        aircraft: aircraft.map(|aircraft| aircraft.profile.title()),
        next: lists
            .iter()
            .find(|list| list.checklist.kind == ChecklistKind::Normal && !list.complete())
            .map(|list| list.id),
        lists,
        editable,
    }
}
