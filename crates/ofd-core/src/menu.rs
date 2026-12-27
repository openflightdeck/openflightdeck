//! Das Menü (UX-007): die drei Bereiche, was zum Bereich gehört, und die
//! Einstellungen.
//!
//! Was ein Bereich im Menü zeigt, steht hier als Tabelle neben
//! [`Phase::content`]; die Oberfläche zeichnet die Zeilen und entscheidet
//! nichts selbst. Der Wechsel des Bereichs bleibt
//! [`crate::Command::SetPhase`] mit den Regeln aus M7b.

use crate::checklists::ChecklistBoard;
use crate::phase::Phase;
use crate::wording;

/// Eine Zeile im Menü unter den drei Bereichen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuEntry {
    /// Die Liste der Flüge.
    Flights,
    /// Die Liste der Flugzeuge.
    Aircraft,
    /// Die Checklisten des Flugzeugs.
    Checklists,
    /// Die Spalte mit Route und Navlog in der Planung. Sie entfällt, sobald
    /// die Planung eine eigene Seite ist (UX-010).
    RouteAndNavlog,
    /// Das Navlog im Flug, zum Lesen.
    Navlog,
    /// Das Logbuch.
    Logbook,
    /// Pakete, Wetter, NOTAM, Verkehrsempfänger und Quellen.
    Settings,
}

impl MenuEntry {
    /// Feste Kennung, für das CLI und einen späteren MCP-Kanal.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Flights => "flights",
            Self::Aircraft => "aircraft",
            Self::Checklists => "checklists",
            Self::RouteAndNavlog => "route",
            Self::Navlog => "navlog",
            Self::Logbook => "logbook",
            Self::Settings => "settings",
        }
    }

    /// Die Beschriftung der Zeile.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Flights => wording::FLIGHTS,
            Self::Aircraft => wording::AIRCRAFT,
            Self::Checklists => wording::CHECKLISTS,
            Self::RouteAndNavlog => wording::ROUTE_AND_NAVLOG,
            Self::Navlog => wording::NAVLOG,
            Self::Logbook => wording::LOGBOOK,
            Self::Settings => wording::SETTINGS,
        }
    }
}

impl Phase {
    /// Was im Menü zu diesem Bereich gehört (UX-007), in der Reihenfolge
    /// der Zeilen. Die drei Bereiche darüber und die Einstellungen darunter
    /// stehen in jedem Bereich da und deshalb nicht in der Tabelle.
    #[must_use]
    pub fn menu(self) -> &'static [MenuEntry] {
        match self {
            Self::Plan => &[
                MenuEntry::RouteAndNavlog,
                MenuEntry::Flights,
                MenuEntry::Aircraft,
                MenuEntry::Checklists,
            ],
            Self::Fly => &[MenuEntry::Navlog, MenuEntry::Checklists],
            Self::Debrief => &[MenuEntry::Logbook, MenuEntry::Flights],
        }
    }
}

/// Ein Bereich im Menü.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuPhase {
    /// Der Bereich.
    pub phase: Phase,
    /// Ob die App in diesem Bereich ist: Er trägt den Haken.
    pub current: bool,
}

/// Eine Zeile im Menü mit dem, was klein darunter steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    /// Die Zeile.
    pub entry: MenuEntry,
    /// Der Zusatz, z.B. `Reiseflug, 2 von 6` unter „Checklisten“.
    pub detail: Option<String>,
}

/// Das Menü, wie die Oberfläche es zeichnet: drei Gruppen ohne
/// Überschriften.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    /// Die drei Bereiche.
    pub phases: Vec<MenuPhase>,
    /// Was zum jetzigen Bereich gehört.
    pub items: Vec<MenuItem>,
    /// Die Einstellungen.
    pub settings: MenuItem,
}

/// Das Menü für den Bereich `phase`. `checklists` sind die Checklisten des
/// offenen Flugs; die Zeile nennt die, die als nächste dran ist, mit ihrem
/// Stand.
#[must_use]
pub fn menu(phase: Phase, checklists: &ChecklistBoard) -> Menu {
    let detail = |entry: MenuEntry| match entry {
        MenuEntry::Navlog => Some("Route und Zeiten".to_owned()),
        MenuEntry::Checklists => Some(checklist_detail(checklists)),
        _ => None,
    };
    Menu {
        phases: Phase::ALL
            .into_iter()
            .map(|entry| MenuPhase {
                phase: entry,
                current: entry == phase,
            })
            .collect(),
        items: phase
            .menu()
            .iter()
            .map(|entry| MenuItem {
                entry: *entry,
                detail: detail(*entry),
            })
            .collect(),
        settings: MenuItem {
            entry: MenuEntry::Settings,
            detail: None,
        },
    }
}

/// Was unter „Checklisten“ steht: die Liste, die als nächste dran ist, mit
/// ihrem Stand.
fn checklist_detail(board: &ChecklistBoard) -> String {
    if board.aircraft.is_none() {
        return "Kein Flugzeug gewählt".to_owned();
    }
    if board.lists.is_empty() {
        return "Keine für dieses Flugzeug".to_owned();
    }
    match board
        .next
        .and_then(|id| board.lists.iter().find(|list| list.id == id))
    {
        Some(list) => format!(
            "{}, {} von {}",
            list.checklist.name,
            list.checked,
            list.done.len()
        ),
        None => "Alle abgehakt".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{MenuEntry, menu};
    use crate::checklists::ChecklistBoard;
    use crate::phase::Phase;

    fn empty_board() -> ChecklistBoard {
        ChecklistBoard {
            aircraft: None,
            lists: Vec::new(),
            next: None,
        }
    }

    /// UX-007: Was jeder Bereich im Menü zeigt, nach
    /// `docs/bedienung-c3.md`. Die Planung führt bis zum zweiten Schritt des
    /// Umbaus zusätzlich zur Spalte mit Route und Navlog.
    #[test]
    fn ux_007_menu_of_each_phase() {
        use MenuEntry::{Aircraft, Checklists, Flights, Logbook, Navlog, RouteAndNavlog, Settings};
        assert_eq!(
            Phase::Plan.menu(),
            [RouteAndNavlog, Flights, Aircraft, Checklists]
        );
        assert_eq!(Phase::Fly.menu(), [Navlog, Checklists]);
        assert_eq!(Phase::Debrief.menu(), [Logbook, Flights]);

        for phase in Phase::ALL {
            let menu = menu(phase, &empty_board());
            // Die drei Bereiche stehen immer da, der jetzige mit Haken.
            assert_eq!(
                menu.phases.iter().map(|p| p.phase).collect::<Vec<_>>(),
                Phase::ALL
            );
            assert_eq!(
                menu.phases
                    .iter()
                    .filter(|p| p.current)
                    .map(|p| p.phase)
                    .collect::<Vec<_>>(),
                [phase]
            );
            // Die Einstellungen gibt es in jedem Bereich, und nur einmal.
            assert_eq!(menu.settings.entry, Settings);
            assert!(menu.items.iter().all(|item| item.entry != Settings));
            // Im Flug führt keine Zeile zu einer Liste, in der sich Flug
            // oder Flugzeug wechseln ließe.
            if phase == Phase::Fly {
                assert!(
                    menu.items
                        .iter()
                        .all(|item| !matches!(item.entry, Flights | Aircraft | Logbook))
                );
            }
        }
    }

    /// UX-007: Unter „Checklisten“ steht die Liste, die als nächste dran
    /// ist, mit ihrem Stand.
    #[test]
    fn ux_007_checklists_name_the_running_list() {
        use ofd_flight::{Checklist, ChecklistKind};

        use crate::checklists::ChecklistProgress;
        use crate::flights::ChecklistId;

        let list = |id: u64, name: &str, checked: usize| {
            let checklist =
                Checklist::from_text(name, ChecklistKind::Normal, "a\nb\nc\nd\ne\nf").unwrap();
            ChecklistProgress {
                id: ChecklistId(id),
                done: (0..6).map(|item| item < checked).collect(),
                checked,
                next_item: (checked < 6).then_some(checked),
                checklist,
            }
        };
        let detail = |board: &ChecklistBoard| {
            menu(Phase::Fly, board)
                .items
                .into_iter()
                .find(|item| item.entry == MenuEntry::Checklists)
                .and_then(|item| item.detail)
                .unwrap()
        };
        let mut board = ChecklistBoard {
            aircraft: Some("D-EABC".to_owned()),
            lists: vec![list(1, "Vor dem Start", 6), list(2, "Reiseflug", 2)],
            next: Some(ChecklistId(2)),
        };
        assert_eq!(detail(&board), "Reiseflug, 2 von 6");
        board.next = None;
        assert_eq!(detail(&board), "Alle abgehakt");
        board.lists.clear();
        assert_eq!(detail(&board), "Keine für dieses Flugzeug");
    }

    /// UX-007: Beschriftungen und Zusätze der Zeilen.
    #[test]
    fn ux_007_menu_labels() {
        assert_eq!(
            [
                MenuEntry::Flights,
                MenuEntry::Aircraft,
                MenuEntry::Checklists,
                MenuEntry::RouteAndNavlog,
                MenuEntry::Navlog,
                MenuEntry::Logbook,
                MenuEntry::Settings
            ]
            .map(MenuEntry::label),
            [
                "Flüge",
                "Flugzeuge",
                "Checklisten",
                "Route und Navlog",
                "Navlog",
                "Logbuch",
                "Einstellungen"
            ]
        );
        let fly = menu(Phase::Fly, &empty_board());
        let detail = |entry: MenuEntry| {
            fly.items
                .iter()
                .find(|item| item.entry == entry)
                .and_then(|item| item.detail.clone())
        };
        assert_eq!(
            detail(MenuEntry::Navlog).as_deref(),
            Some("Route und Zeiten")
        );
        assert_eq!(
            detail(MenuEntry::Checklists).as_deref(),
            Some("Kein Flugzeug gewählt")
        );
    }
}
