//! Das Blatt zum Zielplatz öffnet sich kurz vor dem Ziel von selbst
//! (UX-041): die Regel dafür, als kleiner Zustand im Kern.
//!
//! Die Regel:
//!
//! - Nur im Bereich Flug und nur in der Luft, auch in der Simulation.
//! - Für den Flugplatz, zu dem das Flugzeug unterwegs ist und an dem es
//!   landet: den letzten Wegpunkt der Route (auch das Ziel eines
//!   Direct-To) oder einen Flugplatz mit Zwischenlandung.
//! - Ab [`ARRIVAL_REACH_NM`] vor dem Platz oder [`ARRIVAL_REACH_TIME`]
//!   Flugzeit dorthin, was früher eintritt. Zehn Seemeilen sind die
//!   Entfernung, ab der die Meldungen den Zielplatz seit PHASE-010 nennen;
//!   bei 120 kt sind das fünf Minuten. Ein schnelleres Flugzeug bekommt das
//!   Blatt durch die Zeit entsprechend früher.
//! - Einmal je Anflug. Wer das Blatt schließt, bekommt es für diesen Anflug
//!   nicht noch einmal, auch nicht in der Platzrunde oder nach einem
//!   Aufsetzen und Durchstarten. Ein neuer Anflug beginnt, wenn ein anderer
//!   Platz das Ziel wird, wenn das Flugzeug sich wieder deutlich entfernt
//!   hat (anderthalbmal so weit wie beim Auslösen, mindestens
//!   [`REARM_LEAST_NM`]) oder wenn die App den Bereich Flug verlässt.
//! - Ist schon ein Blatt oder eine Seite offen, öffnet sich nichts. Dann
//!   bietet eine Meldung das Blatt an ([`ArrivalOffer`]); sie bleibt, bis
//!   der Pilot es öffnet, das Flugzeug aufsetzt oder der Anflug endet.
//! - Der Pilot kann das Öffnen von selbst abstellen
//!   ([`crate::Command::SetArrivalSheet`]). Dann geschieht nichts, auch
//!   keine Meldung.
//!
//! Das Blatt öffnet sich in der niedrigsten Höhe
//! ([`crate::SheetHeight::Low`]). Über einem Blatt wird keine
//! Luftraummeldung zusammengefasst (UX-030); das gilt hier unverändert.

use std::time::Duration;

use ofd_units::Distance;

use crate::points::PointKey;

/// So nah am Platz öffnet sich das Blatt zum Zielplatz, in Seemeilen.
pub const ARRIVAL_REACH_NM: f64 = 10.0;

/// So kurz vor dem Platz öffnet sich das Blatt zum Zielplatz, gerechnet mit
/// der Geschwindigkeit über Grund.
pub const ARRIVAL_REACH_TIME: Duration = Duration::from_secs(5 * 60);

/// Erst weiter weg als so viele Seemeilen beginnt zum selben Platz ein
/// neuer Anflug.
pub const REARM_LEAST_NM: f64 = 15.0;

/// Ein neuer Anflug zum selben Platz beginnt erst, wenn das Flugzeug so
/// viel weiter weg ist als beim Auslösen.
const REARM_FACTOR: f64 = 1.5;

/// Der Flugplatz, zu dem das Flugzeug unterwegs ist und an dem es landet.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Approach {
    /// Der Flugplatz.
    pub key: PointKey,
    /// Seine Bezeichnung für die Meldung, z.B. `EDDC`.
    pub name: String,
    /// Entfernung von der eigenen Position.
    pub distance: Distance,
    /// Flugzeit dorthin bei der jetzigen Geschwindigkeit über Grund;
    /// `None` ohne verlässliche Geschwindigkeit.
    pub time: Option<Duration>,
}

impl Approach {
    /// Ob das Flugzeug nah genug ist: in der Entfernung oder in der Zeit.
    fn within_reach(&self) -> bool {
        self.distance.as_nm() <= ARRIVAL_REACH_NM
            || self.time.is_some_and(|time| time <= ARRIVAL_REACH_TIME)
    }
}

/// Was über der Karte schon offen ist, wenn der Anflug beginnt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Covered {
    /// Nichts: Das Blatt kann sich öffnen.
    Free,
    /// Das Blatt zu diesem Flugplatz ist schon offen.
    ThisAirport,
    /// Ein anderes Blatt oder eine Seite.
    Other,
}

/// Was der Kern nach einem Fix tun soll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ArrivalStep {
    /// Nichts.
    Nothing,
    /// Das Blatt zu diesem Flugplatz niedrig öffnen.
    Open(PointKey),
}

/// Das Angebot, das Blatt zum Zielplatz zu öffnen, wenn es sich nicht von
/// selbst öffnen konnte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrivalOffer {
    /// Der Flugplatz.
    pub key: PointKey,
    /// Seine Bezeichnung, z.B. `EDDC`.
    pub name: String,
}

/// Ein Anflug, für den schon etwas geschehen ist.
#[derive(Debug, Clone, PartialEq)]
struct Handled {
    offer: ArrivalOffer,
    /// Wie weit das Flugzeug beim Auslösen vom Platz weg war.
    reached_at: Distance,
    /// Ob die Meldung das Blatt noch anbietet.
    offered: bool,
}

/// Wacht über das Öffnen von selbst.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ArrivalWatch {
    automatic: bool,
    handled: Option<Handled>,
}

impl Default for ArrivalWatch {
    fn default() -> Self {
        Self {
            automatic: true,
            handled: None,
        }
    }
}

impl ArrivalWatch {
    /// Ob sich das Blatt von selbst öffnet.
    pub(crate) fn automatic(&self) -> bool {
        self.automatic
    }

    /// Stellt das Öffnen von selbst an oder ab. Abgestellt verschwindet
    /// auch eine Meldung, die das Blatt gerade anbietet.
    pub(crate) fn set_automatic(&mut self, automatic: bool) {
        self.automatic = automatic;
        if !automatic && let Some(handled) = &mut self.handled {
            handled.offered = false;
        }
    }

    /// Die Meldung, die das Blatt anbietet, solange sie dasteht.
    pub(crate) fn offer(&self) -> Option<&ArrivalOffer> {
        self.handled
            .as_ref()
            .filter(|handled| handled.offered)
            .map(|handled| &handled.offer)
    }

    /// Der Pilot hat das Blatt zu diesem Flugplatz selbst geöffnet: Die
    /// Meldung dazu hat ihren Zweck erfüllt.
    pub(crate) fn opened(&mut self, key: &PointKey) {
        if let Some(handled) = &mut self.handled
            && handled.offer.key == *key
        {
            handled.offered = false;
        }
    }

    /// Nimmt den Stand nach einem Fix an. `in_flight_area`: ob die App im
    /// Bereich Flug ist; `airborne`: ob das Flugzeug fliegt; `approach`:
    /// der Flugplatz, zu dem es unterwegs ist; `covered`: was schon offen
    /// ist.
    pub(crate) fn observe(
        &mut self,
        in_flight_area: bool,
        airborne: bool,
        approach: Option<&Approach>,
        covered: Covered,
    ) -> ArrivalStep {
        if !in_flight_area {
            self.handled = None;
            return ArrivalStep::Nothing;
        }
        if !airborne {
            // Am Boden bietet nichts mehr das Blatt an. Der Anflug bleibt
            // gemerkt: Nach Aufsetzen und Durchstarten öffnet es sich nicht
            // noch einmal.
            if let Some(handled) = &mut self.handled {
                handled.offered = false;
            }
            return ArrivalStep::Nothing;
        }
        let Some(approach) = approach else {
            self.handled = None;
            return ArrivalStep::Nothing;
        };
        if let Some(handled) = &mut self.handled
            && handled.offer.key == approach.key
        {
            let again = (handled.reached_at.as_nm() * REARM_FACTOR).max(REARM_LEAST_NM);
            if approach.distance.as_nm() > again {
                self.handled = None;
            } else if covered == Covered::ThisAirport {
                handled.offered = false;
            }
            return ArrivalStep::Nothing;
        }
        // Ein anderer Platz ist das Ziel: ein neuer Anflug.
        self.handled = None;
        if !self.automatic || !approach.within_reach() {
            return ArrivalStep::Nothing;
        }
        self.handled = Some(Handled {
            offer: ArrivalOffer {
                key: approach.key.clone(),
                name: approach.name.clone(),
            },
            reached_at: approach.distance,
            offered: covered == Covered::Other,
        });
        match covered {
            Covered::Free => ArrivalStep::Open(approach.key.clone()),
            Covered::ThisAirport | Covered::Other => ArrivalStep::Nothing,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ofd_navdata::Source;
    use ofd_units::Distance;

    use super::{Approach, ArrivalStep, ArrivalWatch, Covered};
    use crate::points::{PointKey, PointKind};

    fn key(id: &str) -> PointKey {
        PointKey {
            kind: PointKind::Airport,
            source: Source::OpenAip,
            record_id: id.to_owned(),
        }
    }

    fn approach(id: &str, miles: f64, minutes: Option<f64>) -> Approach {
        Approach {
            key: key(id),
            name: id.to_owned(),
            distance: Distance::from_nm(miles).unwrap(),
            time: minutes.map(|minutes| Duration::from_secs_f64(minutes * 60.0)),
        }
    }

    fn step(watch: &mut ArrivalWatch, approach: &Approach, covered: Covered) -> ArrivalStep {
        watch.observe(true, true, Some(approach), covered)
    }

    /// UX-041: Das Blatt öffnet sich ab 10 NM oder fünf Minuten vor dem
    /// Platz, was früher eintritt, und nur einmal.
    #[test]
    fn ux_041_opens_once_at_the_threshold() {
        let mut watch = ArrivalWatch::default();
        // 100 kt: 10,1 NM sind 6 Minuten. Noch nichts.
        let far = approach("EDDC", 10.1, Some(6.06));
        assert_eq!(step(&mut watch, &far, Covered::Free), ArrivalStep::Nothing);
        let near = approach("EDDC", 10.0, Some(6.0));
        assert_eq!(
            step(&mut watch, &near, Covered::Free),
            ArrivalStep::Open(key("EDDC"))
        );
        // Danach nie wieder: offen, geschlossen, näher.
        for (miles, covered) in [
            (9.9, Covered::ThisAirport),
            (9.0, Covered::Free),
            (2.0, Covered::Free),
            (12.0, Covered::Free),
        ] {
            let now = approach("EDDC", miles, Some(miles * 0.6));
            assert_eq!(step(&mut watch, &now, covered), ArrivalStep::Nothing);
        }
        assert!(watch.offer().is_none());

        // Ein schnelles Flugzeug: 180 kt, 14 NM sind 4 min 40 s.
        let mut watch = ArrivalWatch::default();
        let fast = approach("EDDC", 15.5, Some(5.17));
        assert_eq!(step(&mut watch, &fast, Covered::Free), ArrivalStep::Nothing);
        let fast = approach("EDDC", 14.0, Some(4.67));
        assert_eq!(
            step(&mut watch, &fast, Covered::Free),
            ArrivalStep::Open(key("EDDC"))
        );
        // Ohne verlässliche Geschwindigkeit zählt nur die Entfernung.
        let mut watch = ArrivalWatch::default();
        let slow = approach("EDDC", 10.5, None);
        assert_eq!(step(&mut watch, &slow, Covered::Free), ArrivalStep::Nothing);
    }

    /// UX-041: Nur im Bereich Flug und nur in der Luft.
    #[test]
    fn ux_041_only_airborne_in_the_flight_area() {
        let mut watch = ArrivalWatch::default();
        let near = approach("EDDC", 5.0, Some(3.0));
        assert_eq!(
            watch.observe(false, true, Some(&near), Covered::Free),
            ArrivalStep::Nothing
        );
        assert_eq!(
            watch.observe(true, false, Some(&near), Covered::Free),
            ArrivalStep::Nothing
        );
        assert_eq!(
            watch.observe(true, true, None, Covered::Free),
            ArrivalStep::Nothing
        );
        assert_eq!(
            watch.observe(true, true, Some(&near), Covered::Free),
            ArrivalStep::Open(key("EDDC"))
        );
    }

    /// UX-041: Ein neuer Anflug beginnt mit einem anderen Platz, nach
    /// deutlichem Entfernen und nach dem Verlassen des Bereichs Flug, nicht
    /// aber nach Aufsetzen und Durchstarten.
    #[test]
    fn ux_041_a_new_approach_opens_again() {
        let mut watch = ArrivalWatch::default();
        let near = approach("EDAK", 9.0, Some(5.4));
        assert_eq!(
            step(&mut watch, &near, Covered::Free),
            ArrivalStep::Open(key("EDAK"))
        );
        // Aufsetzen und Durchstarten, Platzrunde: nichts.
        assert_eq!(
            watch.observe(true, false, Some(&near), Covered::Free),
            ArrivalStep::Nothing
        );
        let pattern = approach("EDAK", 1.5, Some(0.9));
        assert_eq!(
            step(&mut watch, &pattern, Covered::Free),
            ArrivalStep::Nothing
        );
        // 14 NM weg: noch derselbe Anflug. 16 NM: ein neuer beginnt.
        let away = approach("EDAK", 14.0, Some(8.4));
        assert_eq!(step(&mut watch, &away, Covered::Free), ArrivalStep::Nothing);
        let back = approach("EDAK", 9.5, Some(5.7));
        assert_eq!(step(&mut watch, &back, Covered::Free), ArrivalStep::Nothing);
        let away = approach("EDAK", 16.0, Some(9.6));
        assert_eq!(step(&mut watch, &away, Covered::Free), ArrivalStep::Nothing);
        assert_eq!(
            step(&mut watch, &back, Covered::Free),
            ArrivalStep::Open(key("EDAK"))
        );
        // Der nächste Platz der Route.
        let next = approach("EDDC", 8.0, Some(4.8));
        assert_eq!(
            step(&mut watch, &next, Covered::Free),
            ArrivalStep::Open(key("EDDC"))
        );
        // Bereich verlassen und wieder im Flug.
        assert_eq!(
            watch.observe(false, true, Some(&next), Covered::Free),
            ArrivalStep::Nothing
        );
        assert_eq!(
            step(&mut watch, &next, Covered::Free),
            ArrivalStep::Open(key("EDDC"))
        );

        // Ausgelöst über die Zeit bei 16 NM: Das Wiederbewaffnen liegt
        // dann bei 24 NM, nicht bei 15.
        let mut watch = ArrivalWatch::default();
        let fast = approach("EDDC", 16.0, Some(4.8));
        assert_eq!(
            step(&mut watch, &fast, Covered::Free),
            ArrivalStep::Open(key("EDDC"))
        );
        let fast = approach("EDDC", 16.5, Some(4.95));
        assert_eq!(step(&mut watch, &fast, Covered::Free), ArrivalStep::Nothing);
        assert_eq!(step(&mut watch, &fast, Covered::Free), ArrivalStep::Nothing);
    }

    /// UX-041: Ist schon etwas offen, öffnet sich nichts; eine Meldung
    /// bietet das Blatt an, bis der Pilot es öffnet oder das Flugzeug
    /// aufsetzt. Von selbst öffnet es sich für diesen Anflug nicht mehr.
    #[test]
    fn ux_041_an_open_sheet_gets_an_offer_instead() {
        let mut watch = ArrivalWatch::default();
        let near = approach("EDDC", 9.0, Some(5.4));
        assert_eq!(
            step(&mut watch, &near, Covered::Other),
            ArrivalStep::Nothing
        );
        assert_eq!(watch.offer().unwrap().name, "EDDC");
        // Das andere Blatt geht zu: Die Meldung bleibt, nichts öffnet sich.
        assert_eq!(step(&mut watch, &near, Covered::Free), ArrivalStep::Nothing);
        assert!(watch.offer().is_some());
        // Der Pilot öffnet das Blatt.
        watch.opened(&key("EDAK"));
        assert!(watch.offer().is_some());
        watch.opened(&key("EDDC"));
        assert!(watch.offer().is_none());
        assert_eq!(step(&mut watch, &near, Covered::Free), ArrivalStep::Nothing);

        // Am Boden verschwindet die Meldung.
        let mut watch = ArrivalWatch::default();
        step(&mut watch, &near, Covered::Other);
        assert!(watch.offer().is_some());
        watch.observe(true, false, Some(&near), Covered::Other);
        assert!(watch.offer().is_none());

        // Ist das Blatt zu diesem Platz schon offen, gibt es weder ein
        // zweites noch eine Meldung.
        let mut watch = ArrivalWatch::default();
        assert_eq!(
            step(&mut watch, &near, Covered::ThisAirport),
            ArrivalStep::Nothing
        );
        assert!(watch.offer().is_none());
    }

    /// Der Satz in den Einstellungen nennt dieselben Zahlen wie die Regel.
    #[test]
    fn ux_041_the_setting_names_the_thresholds() {
        let note = crate::wording::ARRIVAL_AUTOMATIC_NOTE;
        let miles = format!("{:.0} NM", super::ARRIVAL_REACH_NM);
        let minutes = format!("{} Minuten", super::ARRIVAL_REACH_TIME.as_secs() / 60);
        assert!(note.contains(&miles) && note.contains(&minutes), "{note}");
    }

    /// UX-041: Abgestellt geschieht nichts, auch keine Meldung.
    #[test]
    fn ux_041_switched_off_nothing_happens() {
        let mut watch = ArrivalWatch::default();
        assert!(watch.automatic());
        watch.set_automatic(false);
        let near = approach("EDDC", 9.0, Some(5.4));
        assert_eq!(step(&mut watch, &near, Covered::Free), ArrivalStep::Nothing);
        assert_eq!(
            step(&mut watch, &near, Covered::Other),
            ArrivalStep::Nothing
        );
        assert!(watch.offer().is_none());
        // Wieder angestellt, öffnet es sich im selben Anflug.
        watch.set_automatic(true);
        assert_eq!(
            step(&mut watch, &near, Covered::Free),
            ArrivalStep::Open(key("EDDC"))
        );
        // Abstellen nimmt eine Meldung weg.
        let mut watch = ArrivalWatch::default();
        step(&mut watch, &near, Covered::Other);
        watch.set_automatic(false);
        assert!(watch.offer().is_none());
    }
}
