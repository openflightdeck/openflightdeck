//! Die Route im Flug ändern (UX-031): was das Navlog im Flug zu jedem
//! Wegpunkt anbietet, wo ein neuer Wegpunkt voraus hingehört, und was
//! „Rückgängig“ zurücknimmt.
//!
//! Geplant wird am Boden auf der Seite Planung. Im Flug gibt es drei
//! Schritte: einen Wegpunkt voraus entfernen, einen voraus einfügen und
//! einen direkt anfliegen. Jeder lässt sich mit einem Tipp zurücknehmen.
//! Der Kern merkt sich dafür den Stand vor jedem Schritt; hier steht, was
//! die Oberfläche davon zeigt.

use ofd_geo::{LatLon, inverse};

use crate::command::RouteEdit;
use crate::plan::PlannedWaypoint;

/// Wie viele Schritte sich nacheinander zurücknehmen lassen.
pub(crate) const UNDO_DEPTH: usize = 16;

/// Was das Navlog im Flug zu einem Wegpunkt anbietet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WaypointOffer {
    /// „Direct-To“: geradewegs von der eigenen Position dorthin. Was von
    /// der Route dahinter liegt, bleibt.
    pub direct: bool,
    /// „Entfernen“: nur voraus, und nur solange die Route danach noch ein
    /// Leg hat.
    pub remove: bool,
}

/// Was sich an der Route im Flug ändern lässt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RouteChanges {
    /// Je Wegpunkt der Route, was seine Zeile anbietet.
    pub waypoints: Vec<WaypointOffer>,
    /// Ob sich voraus ein Wegpunkt einfügen lässt: Es gibt eine Route mit
    /// einem Leg.
    pub insert: bool,
    /// Was „Rückgängig“ zurücknimmt, z.B. `EDAK entfernt`; `None`, wenn es
    /// nichts zurückzunehmen gibt.
    pub undo: Option<String>,
}

/// Was die Zeilen der Wegpunkte im Flug anbieten. `target` ist die Nummer
/// des nächsten Wegpunkts, ab 0; `direct_to` sagt, ob die Route mit der
/// eigenen Position beginnt.
pub(crate) fn offers(
    waypoints: &[PlannedWaypoint],
    target: usize,
    direct_to: bool,
) -> Vec<WaypointOffer> {
    let count = waypoints.len();
    (0..count)
        .map(|index| WaypointOffer {
            // Der erste Wegpunkt eines Direct-To ist der Ort, an dem es
            // begann: Dorthin führt nichts.
            direct: !(direct_to && index == 0),
            remove: removable(count, target, index),
        })
        .collect()
}

/// Ob sich der Wegpunkt `index` im Flug entfernen lässt: Er liegt voraus,
/// und die Route hat danach noch ein Leg.
pub(crate) fn removable(count: usize, target: usize, index: usize) -> bool {
    count > 2 && index >= target && index < count
}

/// Die Stelle, an der ein neuer Wegpunkt voraus in die Route gehört: vor
/// dem Wegpunkt, in dessen Leg der Umweg am kleinsten ist. Zur Wahl stehen
/// die Legs ab dem zum nächsten Wegpunkt `target`; in diesem zählt der Weg
/// von `ownship`, wenn die eigene Position gilt. `None` ohne Leg voraus.
pub(crate) fn place_ahead(
    waypoints: &[PlannedWaypoint],
    target: usize,
    ownship: Option<LatLon>,
    new: LatLon,
) -> Option<usize> {
    let target = target.max(1);
    let distance =
        |from: LatLon, to: LatLon| inverse(from, to).map(|line| line.distance.as_m()).ok();
    let mut best: Option<(usize, f64)> = None;
    for index in target..waypoints.len() {
        let before = match ownship {
            Some(position) if index == target => position,
            _ => waypoints.get(index - 1)?.position,
        };
        let after = waypoints.get(index)?.position;
        // Lässt sich ein Leg nicht rechnen, steht es nicht zur Wahl.
        let (Some(first), Some(second), Some(direct)) = (
            distance(before, new),
            distance(new, after),
            distance(before, after),
        ) else {
            continue;
        };
        let detour = first + second - direct;
        if best.is_none_or(|(_, least)| detour < least) {
            best = Some((index, detour));
        }
    }
    best.map(|(index, _)| index)
}

/// Was ein Schritt an der Route geändert hat, in Worten für
/// „Rückgängig“, z.B. `EDAK entfernt`.
pub(crate) fn label(
    edit: &RouteEdit,
    before: &[PlannedWaypoint],
    after: &[PlannedWaypoint],
) -> String {
    let name = |waypoints: &[PlannedWaypoint], index: usize| {
        waypoints
            .get(index)
            .map_or_else(|| "Wegpunkt".to_owned(), |waypoint| waypoint.name.clone())
    };
    match edit {
        RouteEdit::Append(_) => format!("{} angehängt", name(after, after.len().saturating_sub(1))),
        RouteEdit::Insert { index, .. } => format!("{} eingefügt", name(after, *index)),
        RouteEdit::InsertAhead { .. } => {
            // Der neue Wegpunkt ist der erste, der vorher nicht an seiner
            // Stelle stand.
            let place = after
                .iter()
                .zip(before)
                .position(|(new, old)| !new.same_place(old))
                .unwrap_or(before.len());
            format!("{} eingefügt", name(after, place))
        }
        RouteEdit::Replace { index, .. } => format!(
            "{} durch {} ersetzt",
            name(before, *index),
            name(after, *index)
        ),
        RouteEdit::Remove { index } => format!("{} entfernt", name(before, *index)),
        RouteEdit::Move { from, .. } => format!("{} verschoben", name(before, *from)),
        RouteEdit::Reverse => "Route umgekehrt".to_owned(),
        RouteEdit::Clear => "Route verworfen".to_owned(),
        RouteEdit::DirectTo { .. } => format!("Direct-To {}", name(after, 1)),
        RouteEdit::Resume => "Direct-To beendet".to_owned(),
        RouteEdit::SetTarget { index } => format!("Nächster Wegpunkt {}", name(after, *index)),
        RouteEdit::Restore { .. } => "Route wiederhergestellt".to_owned(),
        RouteEdit::SetStop { index, stop } => format!(
            "Zwischenlandung in {} {}",
            name(after, *index),
            if stop.is_some() {
                "gesetzt"
            } else {
                "zurückgenommen"
            }
        ),
    }
}

#[cfg(test)]
mod tests {
    use ofd_geo::LatLon;

    use super::{offers, place_ahead, removable};
    use crate::plan::PlannedWaypoint;

    fn waypoint(latitude: f64, longitude: f64) -> PlannedWaypoint {
        PlannedWaypoint::at(LatLon::new(latitude, longitude).unwrap())
    }

    /// Drei Wegpunkte auf einer Linie nach Osten.
    fn line() -> Vec<PlannedWaypoint> {
        vec![
            waypoint(52.0, 13.0),
            waypoint(52.0, 13.5),
            waypoint(52.0, 14.0),
        ]
    }

    #[test]
    fn only_waypoints_ahead_can_be_removed() {
        // Drei Wegpunkte, der zweite ist der nächste.
        assert!(!removable(3, 1, 0));
        assert!(removable(3, 1, 1));
        assert!(removable(3, 1, 2));
        // Der letzte ist der nächste: Der davor liegt hinter dem Flugzeug.
        assert!(!removable(3, 2, 1));
        // Mit zwei Wegpunkten bliebe kein Leg.
        assert!(!removable(2, 1, 1));
        assert!(!removable(3, 1, 3));
    }

    #[test]
    fn a_direct_to_does_not_lead_to_its_own_start() {
        let rows = offers(&line(), 1, true);
        assert!(!rows[0].direct && rows[1].direct && rows[2].direct);
        assert!(!rows[0].remove && rows[1].remove && rows[2].remove);
        let planned = offers(&line(), 2, false);
        assert!(planned[0].direct);
        assert!(!planned[1].remove && planned[2].remove);
    }

    #[test]
    fn a_new_waypoint_goes_where_the_detour_is_smallest() {
        let route = line();
        // Knapp neben dem ersten Leg.
        let near_first = LatLon::new(52.05, 13.2).unwrap();
        assert_eq!(place_ahead(&route, 1, None, near_first), Some(1));
        // Knapp neben dem zweiten Leg.
        let near_second = LatLon::new(52.05, 13.8).unwrap();
        assert_eq!(place_ahead(&route, 1, None, near_second), Some(2));
        // Ist der letzte Wegpunkt schon der nächste, bleibt nur sein Leg.
        assert_eq!(place_ahead(&route, 2, None, near_first), Some(2));
        // Ohne Leg voraus gibt es keine Stelle.
        assert_eq!(place_ahead(&route[..1], 1, None, near_first), None);
        assert_eq!(place_ahead(&[], 1, None, near_first), None);
    }

    #[test]
    fn the_leg_to_the_next_waypoint_counts_from_the_own_position() {
        let route = line();
        // Das Flugzeug ist am ersten Leg schon fast vorbei; der neue Punkt
        // liegt hinter ihm neben dem ersten Leg. Von der eigenen Position
        // aus wäre das ein Umweg zurück, im zweiten Leg auch: Der kleinere
        // entscheidet.
        let ownship = LatLon::new(52.0, 13.45).unwrap();
        let ahead = LatLon::new(52.03, 13.48).unwrap();
        assert_eq!(place_ahead(&route, 1, Some(ownship), ahead), Some(1));
        let behind = LatLon::new(52.03, 13.05).unwrap();
        // Zurück zum Anfang ist von hier aus in jedem Leg ein Umweg; die
        // Stelle ist trotzdem eine voraus.
        let place = place_ahead(&route, 1, Some(ownship), behind).unwrap();
        assert!((1..=2).contains(&place));
    }
}
