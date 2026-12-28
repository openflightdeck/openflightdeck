//! Die Meldungen links oben (UX-003): alles, was die App dem Piloten sagt,
//! als gleich große Felder an einem Platz.
//!
//! Hier wird nichts entschieden. Ob gewarnt wird, steht in `ofd-alerts`;
//! welche Zone die nächste ist, in [`crate::next_zone`]; ob die Position
//! gilt, in `ofd-flight`. Dieses Modul ordnet, was schon feststeht, in eine
//! Liste und formuliert es für zwei Zeilen.
//!
//! Die Felder stehen von oben nach unten so:
//!
//! 1. die Luftraumwarnungen, wie der Kern sie ordnet,
//! 2. die nächste Zone,
//! 3. die Hinweise: Position, Simulation, Genauigkeit, Überwachung der
//!    Lufträume, Verkehrsempfänger, Daten,
//! 4. ein laufendes Direct-To,
//! 5. eine Änderung der Route im Flug mit „Rückgängig“ (UX-031),
//! 6. die Hervorhebung auf der Karte,
//! 7. „Flug beenden“.
//!
//! Keine Ebene nimmt eine Meldung weg. Haben nicht alle Platz, bleiben die
//! wichtigsten stehen ([`fit`]), und eine letzte Zeile nennt die Zahl der
//! übrigen.

use std::time::Duration;

use ofd_alerts::AlertLevel;
use ofd_navdata::Source;

use crate::alerting::Contact;
use crate::alerting::{
    AlertDisplay, AlertMonitoring, level_label, minutes_seconds, nautical_miles,
};
use crate::arrival::ArrivalOffer;
use crate::library::PackageKind;
use crate::moving_map::{DataNotice, Ownship, PositionNotice, RouteDisplay};
use crate::next_zone::{NextZone, frequency_text};
use crate::phase::PhaseContent;
use crate::points::PointKey;
use crate::sim::SimulationDisplay;
use crate::traffic::TrafficStatus;
use crate::wording;

/// Was eine Meldung ist.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageKind {
    /// Eine Luftraumwarnung.
    Alert,
    /// Die nächste Zone.
    NextZone,
    /// Keine Position.
    Position,
    /// Die Position stammt aus der Simulation.
    Simulation,
    /// Die Simulation hat von selbst geendet, weil sich das Flugzeug
    /// wirklich bewegt (UX-040).
    SimulationEnded,
    /// Die Position ist ungenau.
    Accuracy,
    /// Die Lufträume werden nicht überwacht.
    Monitoring,
    /// Der Verkehrsempfänger ist stumm.
    Traffic,
    /// Ein Hinweis zu den Daten.
    Data,
    /// Ein laufendes Direct-To.
    DirectTo,
    /// Eine Änderung der Route im Flug, die sich zurücknehmen lässt.
    RouteChange,
    /// Was eine angetippte Zeile auf der Karte hervorhebt.
    Highlight,
    /// Das Angebot, den Flug zu beenden.
    EndFlight,
    /// Das Angebot, das Blatt zum Zielplatz zu öffnen (UX-041).
    Arrival,
    /// Die Zeile, die die Zahl der übrigen Meldungen nennt.
    More,
}

/// Wie dringend eine Meldung ist; danach richtet sich die Farbe des Felds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MessageTone {
    /// Rot: Warnung zu einem Luftraum, keine Position.
    Warning,
    /// Amber: Vorsicht.
    Caution,
    /// Blau: Hinweis.
    Notice,
    /// Ohne Farbe: Auskunft.
    Plain,
}

impl From<AlertLevel> for MessageTone {
    fn from(level: AlertLevel) -> Self {
        match level {
            AlertLevel::Warning => Self::Warning,
            AlertLevel::Caution => Self::Caution,
            AlertLevel::Notice => Self::Notice,
        }
    }
}

/// Was ein Tipp auf die Meldung tut.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageAction {
    /// Nichts.
    None,
    /// Bestätigt die Warnung zu diesem Luftraum
    /// ([`crate::Command::AcknowledgeAlerts`]).
    Acknowledge {
        /// Quelle des Luftraums.
        source: Source,
        /// Seine Kennung in der Quelle.
        record_id: String,
    },
    /// Zeigt den Luftraum auf der Karte ([`crate::Command::FocusMap`]).
    ShowAirspace {
        /// Quelle des Luftraums.
        source: Source,
        /// Seine Kennung in der Quelle.
        record_id: String,
    },
    /// Nimmt den Hinweis auf den stummen Empfänger weg
    /// ([`crate::Command::ClearTraffic`]).
    ForgetReceiver,
    /// Beendet das Direct-To oder kehrt zur Route zurück.
    EndDirectTo,
    /// Nimmt die letzte Änderung der Route im Flug zurück
    /// ([`crate::Command::UndoRouteChange`]).
    UndoRouteChange,
    /// Nimmt die Hervorhebung von der Karte
    /// ([`crate::Command::ClearFocus`]).
    ClearHighlight,
    /// Beendet den Flug ([`crate::Command::SetPhase`] nach Nachbereitung).
    EndFlight,
    /// Zeigt alle Meldungen.
    ShowAll,
    /// Hält die Simulation an ([`crate::Command::PauseSimulation`]).
    PauseSimulation,
    /// Setzt die Simulation fort ([`crate::Command::ResumeSimulation`]).
    ResumeSimulation,
    /// Beendet die Simulation ([`crate::Command::EndSimulation`]).
    EndSimulation,
    /// Öffnet das Blatt zu diesem Flugplatz ([`crate::Command::OpenSheet`]).
    OpenAirport {
        /// Der Flugplatz.
        key: PointKey,
    },
    /// Lädt das angebotene Paket: Die App meldet es mit
    /// [`crate::Command::AcceptUpdate`] und lädt es wie unter
    /// „Einstellungen“ (APP-008).
    LoadPackage {
        /// Name des Pakets, etwa `karte-de-2027-01-10.1`.
        package: String,
    },
    /// Verschiebt das angebotene Paket auf später
    /// ([`crate::Command::PostponeUpdate`]).
    PostponePackage {
        /// Name des Pakets.
        package: String,
    },
}

/// Ein zweiter Knopf im Feld einer Meldung, rechts neben dem ersten.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageButton {
    /// Die Beschriftung.
    pub label: &'static str,
    /// Was ein Tipp tut.
    pub action: MessageAction,
}

/// Eine Meldung, wie das Feld sie zeigt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Was sie ist.
    pub kind: MessageKind,
    /// Woran die Oberfläche dieselbe Meldung im nächsten Takt wiedererkennt.
    pub key: String,
    /// Wie dringend sie ist.
    pub tone: MessageTone,
    /// Ob der Pilot sie bestätigt hat. Das Feld bleibt an seinem Platz und
    /// gleich groß, wird aber hell.
    pub acknowledged: bool,
    /// Die erste Zeile, z.B. `CTR LEIPZIG in 0:45`.
    pub title: String,
    /// Die zweite Zeile, z.B. `Warnung · 1,2 NM voraus`.
    pub detail: Option<String>,
    /// Eine dritte, kleine Zeile, z.B. Klasse und Grenzen des Luftraums.
    pub note: Option<String>,
    /// Rechts: der Rufname, oder der Satz, dass die Daten keine Frequenz
    /// nennen.
    pub contact: Option<String>,
    /// Rechts: die Frequenz zum Rufnamen, z.B. `121,105`. Sie steht für
    /// sich, damit ein langer Rufname sie nie verdrängt; klein darunter
    /// steht „Frequenz“.
    pub frequency: Option<String>,
    /// Was ein Tipp tut.
    pub action: MessageAction,
    /// Beschriftung des Knopfs im Feld, wenn der Tipp etwas ändert, das
    /// nicht selbstverständlich ist, z.B. `Zur Route`.
    pub action_label: Option<&'static str>,
    /// Ein zweiter Knopf im Feld, z.B. `Beenden` neben `Anhalten` in der
    /// Meldung zur Simulation.
    pub second: Option<MessageButton>,
    /// Wie wichtig die Meldung ist, wenn nicht alle Platz haben: je kleiner,
    /// desto wichtiger.
    pub rank: u8,
}

impl Message {
    /// Ob die Meldung von einem Luftraum handelt, vor dem der Kern warnt:
    /// Warnung, Vorsicht oder Hinweis, bestätigt oder nicht. Über einem
    /// offenen Blatt wird eine solche Meldung nie zusammengefasst
    /// ([`fit_over_sheet`]).
    #[must_use]
    pub fn is_airspace(&self) -> bool {
        self.kind == MessageKind::Alert
    }
}

/// Der Rang der Meldungen, wenn nicht alle Platz haben. Was ein Handeln
/// verlangt oder die Anzeige unzuverlässig macht, steht vorn.
mod rank {
    pub(super) const ALERT_WARNING: u8 = 0;
    pub(super) const POSITION: u8 = 1;
    pub(super) const SIMULATION: u8 = 2;
    pub(super) const ALERT_CAUTION: u8 = 3;
    pub(super) const MONITORING: u8 = 4;
    pub(super) const ALERT_NOTICE: u8 = 5;
    pub(super) const NEXT_ZONE: u8 = 6;
    pub(super) const ARRIVAL: u8 = 7;
    pub(super) const ACCURACY: u8 = 8;
    pub(super) const DIRECT_TO: u8 = 9;
    pub(super) const ROUTE_CHANGE: u8 = 10;
    pub(super) const END_FLIGHT: u8 = 11;
    pub(super) const ACKNOWLEDGED: u8 = 12;
    pub(super) const TRAFFIC: u8 = 13;
    pub(super) const DATA: u8 = 14;
    pub(super) const HIGHLIGHT: u8 = 15;
}

/// Der Rang eines Hinweises zu den Daten, für Meldungen aus
/// [`crate::updates`].
pub(crate) const RANK_DATA: u8 = rank::DATA;

/// Woraus die Meldungen gebaut werden: der Stand, wie der Kern ihn für
/// diesen Takt schon bestimmt hat.
pub(crate) struct MessageInputs<'a> {
    pub content: PhaseContent,
    pub alerts: &'a [AlertDisplay],
    pub next_zone: Option<&'a NextZone>,
    pub position_notice: Option<PositionNotice>,
    pub last_fix_age: Option<Duration>,
    pub ownship: Option<&'a Ownship>,
    pub monitoring: AlertMonitoring,
    /// Die Simulation, solange sie läuft oder angehalten ist.
    pub simulation: Option<SimulationDisplay>,
    /// Ob die Simulation eben von selbst geendet hat, weil sich das
    /// Flugzeug wirklich bewegt.
    pub simulation_ended: bool,
    pub traffic: Option<&'a TrafficStatus>,
    pub data: &'a [DataNotice],
    /// Ob der Hinweis zum Alter der Daten hier steht: nur, wenn die Karte
    /// zu sehen ist (UX-043). Alles andere zu den Daten steht überall.
    pub data_age: bool,
    /// Was unter „Luftfahrtdaten sind … alt“ steht, wenn die App selbst
    /// nachgesehen und nichts Neueres gefunden hat (APP-008). Ohne das
    /// nennt die Zeile wie bisher die Einstellungen.
    pub data_hint: Option<&'a str>,
    pub route: Option<&'a RouteDisplay>,
    pub highlight: Option<&'a str>,
    /// Was zuletzt an der Route im Flug geändert wurde, solange
    /// „Rückgängig“ bei den Meldungen stehen soll.
    pub route_change: Option<&'a str>,
    pub offer_end: bool,
    /// Das Angebot, das Blatt zum Zielplatz zu öffnen, wenn es sich nicht
    /// von selbst öffnen konnte (UX-041).
    pub arrival: Option<&'a ArrivalOffer>,
}

/// Alter des letzten Fixes: auf ganze Sekunden, bei längeren Zeiten gröber.
fn fix_age(age: Duration) -> String {
    match age.as_secs() {
        seconds @ 0..60 => format!("{seconds} s"),
        seconds @ 60..3600 => format!("{} min", seconds / 60),
        _ => "über einer Stunde".to_owned(),
    }
}

fn plain(kind: MessageKind, key: &str, tone: MessageTone, title: String, rank: u8) -> Message {
    Message {
        kind,
        key: key.to_owned(),
        tone,
        acknowledged: false,
        title,
        detail: None,
        note: None,
        contact: None,
        frequency: None,
        action: MessageAction::None,
        action_label: None,
        second: None,
        rank,
    }
}

/// Eine Luftraumwarnung als Meldung. Die Stufe steht als Wort in der
/// zweiten Zeile; Farbe und Zeichen gibt die Oberfläche nach `tone`.
fn alert_message(display: &AlertDisplay) -> Message {
    let alert = &display.alert;
    let word = level_label(alert.level);
    // Vor dem Einflug steht die Zeit groß da und die Strecke darunter; in
    // allen anderen Lagen sagt der Satz des Kerns, was gilt.
    let (title, state) = match (alert.inside, alert.time_to_entry) {
        (false, Some(time)) => (
            format!("{} in {}", display.title, minutes_seconds(time)),
            alert
                .distance_to_entry
                .map(|distance| format!("{} voraus", nautical_miles(distance))),
        ),
        _ => (display.title.clone(), Some(display.headline.clone())),
    };
    let mut detail = vec![word.to_owned()];
    detail.extend(state);
    if alert.acknowledged {
        detail.push(wording::ACKNOWLEDGED.to_owned());
    }
    let mut note = vec![display.detail.clone()];
    note.extend(display.notes.iter().cloned());
    let origin = &alert.airspace.origin;
    Message {
        kind: MessageKind::Alert,
        key: format!("alert:{}:{}", origin.source.code(), origin.record_id),
        tone: alert.level.into(),
        acknowledged: alert.acknowledged,
        title,
        detail: Some(detail.join(" · ")),
        note: Some(note.join(" · ")),
        contact: display.contact.as_ref().and_then(callsign),
        frequency: display.contact.as_ref().map(frequency_text),
        // Eine bestätigte Warnung bestätigt ein Tipp nicht noch einmal.
        action: if alert.acknowledged {
            MessageAction::None
        } else {
            MessageAction::Acknowledge {
                source: origin.source,
                record_id: origin.record_id.clone(),
            }
        },
        action_label: None,
        second: None,
        rank: match (alert.acknowledged, alert.level) {
            (true, _) => rank::ACKNOWLEDGED,
            (false, AlertLevel::Warning) => rank::ALERT_WARNING,
            (false, AlertLevel::Caution) => rank::ALERT_CAUTION,
            (false, AlertLevel::Notice) => rank::ALERT_NOTICE,
        },
    }
}

/// Der Rufname zu einer Frequenz; manche stehen in der Quelle ohne.
fn callsign(contact: &Contact) -> Option<String> {
    let name = contact.callsign.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Die nächste Zone als Meldung.
fn zone_message(zone: &NextZone) -> Message {
    let detail = match zone {
        NextZone::Ahead { distance, .. } => Some(format!("{} voraus", nautical_miles(*distance))),
        NextZone::Destination { distance, .. } => {
            Some(format!("{} entfernt", nautical_miles(*distance)))
        }
        NextZone::Inside { .. }
        | NextZone::Fis { .. }
        | NextZone::FisUnclear { .. }
        | NextZone::NoFis => None,
    };
    Message {
        detail,
        note: zone.detail_text(),
        // Nennen die Daten keine Frequenz, steht der Satz dazu da.
        contact: match zone.contact() {
            Some(contact) => callsign(contact),
            None => zone.contact_text(),
        },
        frequency: zone.contact().map(frequency_text),
        action: zone.airspace().map_or(MessageAction::None, |airspace| {
            MessageAction::ShowAirspace {
                source: airspace.origin.source,
                record_id: airspace.origin.record_id.clone(),
            }
        }),
        ..plain(
            MessageKind::NextZone,
            "zone",
            MessageTone::Plain,
            zone.headline(),
            rank::NEXT_ZONE,
        )
    }
}

/// Die Meldungen für diesen Takt, von oben nach unten.
pub(crate) fn messages(inputs: &MessageInputs<'_>) -> Vec<Message> {
    let content = inputs.content;
    let mut list: Vec<Message> = inputs.alerts.iter().map(alert_message).collect();

    // Steht derselbe Luftraum schon als Warnung da, nennt deren Feld auch
    // die Frequenz; ein zweites Feld zum selben Luftraum gibt es nicht.
    if content.next_zone
        && let Some(zone) = inputs.next_zone
        && !zone.airspace().is_some_and(|airspace| {
            inputs
                .alerts
                .iter()
                .any(|display| display.alert.airspace.origin == airspace.origin)
        })
    {
        list.push(zone_message(zone));
    }
    // Konnte sich das Blatt zum Zielplatz nicht von selbst öffnen, bietet
    // eine Meldung es an (UX-041). Sie ist ein eigenes Feld, auch wenn die
    // Zeile darüber schon diesen Platz als Ziel nennt: Ein Knopf in jener
    // Zeile nähme der Frequenz des Platzes den Raum.
    if let Some(offer) = inputs.arrival {
        list.push(Message {
            detail: Some(wording::ARRIVAL_DETAIL.to_owned()),
            action: MessageAction::OpenAirport {
                key: offer.key.clone(),
            },
            action_label: Some(wording::ROW_OPEN),
            ..plain(
                MessageKind::Arrival,
                "arrival",
                MessageTone::Plain,
                format!("{} {}", wording::ARRIVAL, offer.name),
                rank::ARRIVAL,
            )
        });
    }

    // Am Boden beim Planen ist eine fehlende Position der gewöhnliche
    // Zustand und keine Meldung wert (PHASE-006).
    let unwatched = inputs.monitoring.needs_notice();
    if content.position_notice
        && let Some(notice) = inputs.position_notice
    {
        let mut detail = Vec::new();
        if notice == PositionNotice::Unavailable {
            detail.push("Ortung nicht verfügbar".to_owned());
        }
        if let Some(age) = inputs.last_fix_age {
            detail.push(format!("letzter Fix vor {}", fix_age(age)));
        }
        // Ohne Position gibt es keine Warnungen; ein Feld sagt beides.
        if unwatched {
            detail.push("keine Luftraumwarnung".to_owned());
        }
        list.push(Message {
            detail: (!detail.is_empty()).then(|| detail.join(" · ")),
            ..plain(
                MessageKind::Position,
                "position",
                MessageTone::Warning,
                match notice {
                    PositionNotice::Waiting => "Warte auf Position",
                    PositionNotice::Lost | PositionNotice::Unavailable => "Keine Position",
                }
                .to_owned(),
                rank::POSITION,
            )
        });
    }
    // Eine simulierte Position darf in keinem Bereich für eine echte
    // gehalten werden. Die Meldung hält die Simulation auch an, setzt sie
    // fort und beendet sie (UX-040).
    if let Some(simulation) = inputs.simulation {
        let (action, label) = if simulation.paused {
            (MessageAction::ResumeSimulation, wording::SIMULATION_RESUME)
        } else {
            (MessageAction::PauseSimulation, wording::SIMULATION_PAUSE)
        };
        list.push(Message {
            detail: Some(simulation.detail.to_owned()),
            action,
            action_label: Some(label),
            second: Some(MessageButton {
                label: wording::SIMULATION_END,
                action: MessageAction::EndSimulation,
            }),
            ..plain(
                MessageKind::Simulation,
                "simulation",
                MessageTone::Caution,
                simulation.title.to_owned(),
                rank::SIMULATION,
            )
        });
    } else if inputs.simulation_ended {
        // Echte Bewegung hat die Simulation beendet: Was jetzt dasteht,
        // ist die echte Position.
        list.push(Message {
            detail: Some(wording::SIMULATION_ENDED_REAL.to_owned()),
            ..plain(
                MessageKind::SimulationEnded,
                "simulation-ended",
                MessageTone::Notice,
                wording::SIMULATION_ENDED.to_owned(),
                rank::SIMULATION,
            )
        });
    }
    if content.position_notice {
        if let Some(ownship) = inputs.ownship.filter(|ownship| ownship.poor_accuracy) {
            list.push(Message {
                detail: Some(format!("±{:.0} m", ownship.accuracy.as_m())),
                ..plain(
                    MessageKind::Accuracy,
                    "accuracy",
                    MessageTone::Caution,
                    "Position ungenau".to_owned(),
                    rank::ACCURACY,
                )
            });
        }
        if unwatched && inputs.position_notice.is_none() {
            list.push(Message {
                detail: Some(
                    match inputs.monitoring {
                        AlertMonitoring::NoData => "keine Navigationsdaten",
                        _ => "keine Position",
                    }
                    .to_owned(),
                ),
                ..plain(
                    MessageKind::Monitoring,
                    "monitoring",
                    MessageTone::Caution,
                    "Keine Luftraumwarnung".to_owned(),
                    rank::MONITORING,
                )
            });
        }
        // Ein Empfänger, der nichts mehr sendet, zeigt auch keinen Verkehr
        // mehr: Das muss im Flug dastehen (TRF-005). Ein Tipp nimmt den
        // Hinweis weg, bis er sich wieder meldet.
        if let Some(traffic) = inputs.traffic.filter(|traffic| !traffic.connected) {
            list.push(Message {
                detail: Some("Tippen nimmt den Hinweis weg".to_owned()),
                action: MessageAction::ForgetReceiver,
                ..plain(
                    MessageKind::Traffic,
                    "traffic",
                    MessageTone::Caution,
                    traffic.line(),
                    rank::TRAFFIC,
                )
            });
        }
    }
    // Die Hinweise zu den Daten stehen zusammen in einem Feld: der erste
    // als Zeile, die übrigen darunter. So decken fehlende oder veraltete
    // Pakete die Karte nicht mit einem Feld je Paket zu.
    // Wie alt die Daten sind, steht auf jeder Seite in der Zeile der
    // Quellen; als Meldung nur dort, wo `data_age` es sagt (UX-043).
    let shown: Vec<DataNotice> = inputs
        .data
        .iter()
        .filter(|notice| inputs.data_age || !matches!(notice, DataNotice::Outdated { .. }))
        .cloned()
        .collect();
    let mut notices = data_lines(&shown, inputs.data_hint).into_iter();
    if let Some(first) = notices.next() {
        let second = notices.next();
        let rest: Vec<String> = notices.collect();
        list.push(Message {
            detail: second,
            note: (!rest.is_empty()).then(|| rest.join(" · ")),
            ..plain(
                MessageKind::Data,
                "data",
                MessageTone::Caution,
                first,
                rank::DATA,
            )
        });
    }

    if content.direct_to
        && let Some(route) = inputs.route.filter(|route| route.direct_to)
    {
        list.push(Message {
            detail: route
                .can_resume
                .then(|| "Die geplante Route wartet".to_owned()),
            action: MessageAction::EndDirectTo,
            action_label: Some(if route.can_resume {
                "Zur Route"
            } else {
                "Beenden"
            }),
            ..plain(
                MessageKind::DirectTo,
                "direct-to",
                MessageTone::Plain,
                format!("Direct-To {}", route.target_name),
                rank::DIRECT_TO,
            )
        });
    }
    if content.route_changes
        && let Some(change) = inputs.route_change
    {
        list.push(Message {
            detail: Some(change.to_owned()),
            action: MessageAction::UndoRouteChange,
            action_label: Some(wording::UNDO),
            ..plain(
                MessageKind::RouteChange,
                "route-change",
                MessageTone::Plain,
                wording::ROUTE_CHANGED.to_owned(),
                rank::ROUTE_CHANGE,
            )
        });
    }
    if let Some(title) = inputs.highlight {
        list.push(Message {
            detail: Some("Auf der Karte hervorgehoben".to_owned()),
            action: MessageAction::ClearHighlight,
            action_label: Some("Zurücknehmen"),
            ..plain(
                MessageKind::Highlight,
                "highlight",
                MessageTone::Plain,
                title.to_owned(),
                rank::HIGHLIGHT,
            )
        });
    }
    if inputs.offer_end {
        list.push(Message {
            detail: Some("Das Flugzeug steht seit der Landung".to_owned()),
            action: MessageAction::EndFlight,
            action_label: Some("Beenden"),
            ..plain(
                MessageKind::EndFlight,
                "end-flight",
                MessageTone::Plain,
                "Flug beenden".to_owned(),
                rank::END_FLIGHT,
            )
        });
    }
    list
}

/// Welche Meldungen stehen bleiben, wenn nur `capacity` Felder Platz haben.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MessageFit {
    /// Die Nummern der Meldungen, die stehen bleiben, in ihrer Reihenfolge.
    pub shown: Vec<usize>,
    /// Zahl der Meldungen, die keinen Platz haben.
    pub rest: usize,
    /// Die Nummer der wichtigsten unter ihnen. Die letzte Zeile nimmt ihre
    /// Farbe an, damit eine Warnung nicht hinter einer Zahl verschwindet.
    pub top_hidden: Option<usize>,
}

/// Kleinste Zahl von Feldern, mit der gerechnet wird: eine Meldung und die
/// Zeile mit der Zahl der übrigen.
pub const MIN_MESSAGE_CAPACITY: usize = 2;

/// Wählt aus den Meldungen mit den Rängen `ranks` (in der Reihenfolge der
/// Anzeige) die aus, die bei `capacity` Feldern stehen bleiben (UX-003).
/// Passen alle, bleiben alle. Sonst bleiben die wichtigsten, und das letzte
/// Feld nennt die Zahl der übrigen. Unter Gleichrangigen bleibt, was weiter
/// oben steht.
#[must_use]
pub fn fit(ranks: &[u8], capacity: usize) -> MessageFit {
    let capacity = capacity.max(MIN_MESSAGE_CAPACITY);
    if ranks.len() <= capacity {
        return MessageFit {
            shown: (0..ranks.len()).collect(),
            rest: 0,
            top_hidden: None,
        };
    }
    let mut order: Vec<(u8, usize)> = ranks
        .iter()
        .enumerate()
        .map(|(index, rank)| (*rank, index))
        .collect();
    order.sort_unstable();
    let keep = capacity - 1;
    let mut shown: Vec<usize> = order.iter().take(keep).map(|(_, index)| *index).collect();
    shown.sort_unstable();
    MessageFit {
        shown,
        rest: ranks.len() - keep,
        top_hidden: order.get(keep).map(|(_, index)| *index),
    }
}

/// Wie [`fit`], über einem offenen Blatt (UX-030): Die Luftraummeldungen
/// (`airspace`, je Meldung ob sie eine ist) bleiben vor allen anderen
/// stehen, gleich welchen Rang sie haben; eine bestätigte Warnung ist dort
/// so wenig zusammengefasst wie eine offene. Unter den übrigen bleiben die
/// wichtigsten, und das letzte Feld nennt die Zahl derer ohne Platz.
///
/// Mit [`fields_over_sheet`] Feldern steht jede Luftraummeldung da. Reicht
/// der Platz selbst dafür nicht (mehr Luftraummeldungen, als über dem
/// niedrigsten Blatt Platz haben), bleiben die wichtigsten unter ihnen, und
/// die letzte Zeile nimmt die Farbe der wichtigsten ohne Platz an.
#[must_use]
pub fn fit_over_sheet(ranks: &[u8], airspace: &[bool], capacity: usize) -> MessageFit {
    let capacity = capacity.max(MIN_MESSAGE_CAPACITY);
    if ranks.len() <= capacity {
        return MessageFit {
            shown: (0..ranks.len()).collect(),
            rest: 0,
            top_hidden: None,
        };
    }
    // Zuerst die Luftraummeldungen, dann die übrigen; darin nach Rang und
    // nach der Reihenfolge der Anzeige.
    let mut order: Vec<(bool, u8, usize)> = ranks
        .iter()
        .enumerate()
        .map(|(index, rank)| {
            let other = !airspace.get(index).copied().unwrap_or(false);
            (other, *rank, index)
        })
        .collect();
    order.sort_unstable();
    let keep = capacity - 1;
    let mut shown: Vec<usize> = order
        .iter()
        .take(keep)
        .map(|(_, _, index)| *index)
        .collect();
    shown.sort_unstable();
    // Die Farbe der letzten Zeile folgt dem Rang, nicht der Art.
    let top_hidden = order
        .iter()
        .skip(keep)
        .min_by_key(|(_, rank, index)| (*rank, *index))
        .map(|(_, _, index)| *index);
    MessageFit {
        shown,
        rest: ranks.len() - keep,
        top_hidden,
    }
}

/// Wie viele Felder die Meldungen über einem offenen Blatt mindestens
/// brauchen, damit [`fit_over_sheet`] keine Luftraummeldung zusammenfasst:
/// ein Feld je Luftraummeldung und eines für alles Übrige (die eine übrige
/// Meldung selbst oder die Zeile mit der Zahl). Ohne Luftraummeldung sind
/// es wie bei [`fit`] höchstens zwei: die wichtigste Meldung und die Zeile
/// mit der Zahl der übrigen.
#[must_use]
pub fn fields_over_sheet(airspace: &[bool]) -> usize {
    let kept = airspace.iter().filter(|kept| **kept).count();
    let others = airspace.len() - kept;
    match (kept, others) {
        (kept, 0) => kept,
        (0, others) => others.min(MIN_MESSAGE_CAPACITY),
        (kept, _) => kept + 1,
    }
}

/// Die Zeile, die die Zahl der übrigen Meldungen nennt.
#[must_use]
pub fn rest_title(rest: usize) -> String {
    match rest {
        1 => "1 weitere Meldung".to_owned(),
        count => format!("{count} weitere Meldungen"),
    }
}

/// Die Hinweise zu den Daten als Zeilen eines Felds. Navigationsdaten und
/// Luftfahrtlayer stammen aus demselben Export: Sind beide gleich alt,
/// steht dafür ein Satz da („Luftfahrtdaten sind 29 Tage alt“) statt
/// zweimal derselbe mit einem Wort aus dem Paketbau. Sind sie verschieden
/// alt, oder fehlt eines, bleiben die genauen Sätze je Paket. Steht der
/// zusammengefasste Satz allein, sagt die zweite Zeile, wo sich die Daten
/// erneuern lassen; in den Einstellungen sind die Pakete einzeln benannt.
fn data_lines(notices: &[DataNotice], hint: Option<&str>) -> Vec<String> {
    let age_of = |wanted: PackageKind| {
        notices.iter().find_map(|notice| match notice {
            DataNotice::Outdated { kind, age_days } if *kind == wanted => Some(*age_days),
            _ => None,
        })
    };
    let shared_age = match (age_of(PackageKind::Navdata), age_of(PackageKind::AeroLayer)) {
        (Some(navdata), Some(layer)) if navdata == layer => Some(navdata),
        _ => None,
    };
    let Some(age_days) = shared_age else {
        return notices.iter().map(ToString::to_string).collect();
    };
    let mut lines = Vec::with_capacity(notices.len());
    for notice in notices {
        match notice {
            // Der Satz steht dort, wo der erste der beiden stand.
            DataNotice::Outdated {
                kind: PackageKind::Navdata,
                ..
            } => lines.push(format!("Luftfahrtdaten sind {age_days} Tage alt")),
            DataNotice::Outdated {
                kind: PackageKind::AeroLayer,
                ..
            } => {}
            other => lines.push(other.to_string()),
        }
    }
    if lines.len() == 1 {
        lines.push(hint.map_or_else(
            || format!("Aktualisieren unter {}", wording::SETTINGS),
            str::to_owned,
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use ofd_geo::LatLon;
    use ofd_navdata::{Airport, AirportKind, CalendarDate, Origin, Source};
    use ofd_units::Distance;

    use super::{
        MessageAction, MessageInputs, MessageKind, MessageTone, data_lines, fields_over_sheet, fit,
        fit_over_sheet, messages, rank, rest_title,
    };
    use crate::alerting::AlertMonitoring;
    use crate::arrival::ArrivalOffer;
    use crate::library::PackageKind;
    use crate::moving_map::DataNotice;
    use crate::next_zone::NextZone;
    use crate::phase::Phase;
    use crate::points::{PointKey, PointKind};

    /// UX-041: Konnte sich das Blatt zum Zielplatz nicht von selbst öffnen,
    /// bietet eine Meldung „Zielplatz EDDC“ es mit „Öffnen“ an. Die Zeile
    /// „Ziel …“ zum selben Platz bleibt, wie sie ist, mit ihrer Frequenz;
    /// das Angebot steht als eigenes Feld gleich darunter. Wichtiger als
    /// eine Luftraummeldung ist das Angebot nie.
    #[test]
    fn ux_041_arrival_offer_is_a_message() {
        let airport = Arc::new(Airport {
            name: "DRESDEN".to_owned(),
            icao: Some("EDDC".to_owned()),
            kind: AirportKind::InternationalAirport,
            position: LatLon::new(51.1344, 13.7681).unwrap(),
            elevation: None,
            runways: Vec::new(),
            frequencies: Vec::new(),
            ppr: false,
            private_use: false,
            origin: Origin {
                source: Source::OpenAip,
                record_id: "dresden".to_owned(),
                as_of: CalendarDate::new(2026, 11, 28).unwrap(),
            },
        });
        let key = |record_id: &str| PointKey {
            kind: PointKind::Airport,
            source: Source::OpenAip,
            record_id: record_id.to_owned(),
        };
        let offer = ArrivalOffer {
            key: key("dresden"),
            name: "EDDC".to_owned(),
        };
        let inputs = |next_zone, arrival| MessageInputs {
            content: Phase::Fly.content(),
            alerts: &[],
            next_zone,
            position_notice: None,
            last_fix_age: None,
            ownship: None,
            monitoring: AlertMonitoring::Active,
            simulation: None,
            simulation_ended: false,
            traffic: None,
            data: &[],
            data_age: true,
            data_hint: None,
            route: None,
            highlight: None,
            route_change: None,
            offer_end: false,
            arrival,
        };

        // Ohne Angebot keine Meldung.
        assert!(messages(&inputs(None, None)).is_empty());

        // Für sich: ein eigenes Feld.
        let list = messages(&inputs(None, Some(&offer)));
        let [message] = list.as_slice() else {
            panic!("{list:?}");
        };
        assert_eq!(message.kind, MessageKind::Arrival);
        assert_eq!(message.title, "Zielplatz EDDC");
        assert_eq!(
            message.detail.as_deref(),
            Some("Pisten, Wind und Frequenzen")
        );
        assert_eq!(message.action_label, Some("Öffnen"));
        assert_eq!(
            message.action,
            MessageAction::OpenAirport {
                key: key("dresden")
            }
        );
        assert_eq!(message.tone, MessageTone::Plain);
        assert!(!message.is_airspace());
        // Jede Warnung, jede Vorsicht, jeder Hinweis zu einem Luftraum
        // geht vor.
        const {
            assert!(rank::ARRIVAL > rank::ALERT_NOTICE);
            assert!(rank::ARRIVAL > rank::NEXT_ZONE);
        }

        // Die Zeile zum Ziel nennt denselben Platz: Sie bleibt, wie sie
        // ist, mit ihrer Frequenz, und das Angebot steht darunter.
        let zone = NextZone::Destination {
            airport: Arc::clone(&airport),
            title: "EDDC DRESDEN".to_owned(),
            distance: Distance::from_nm(8.0).unwrap(),
            time: Some(Duration::from_secs(288)),
            contact: None,
        };
        let plain = messages(&inputs(Some(&zone), None));
        let [line] = plain.as_slice() else {
            panic!("{plain:?}");
        };
        assert!(line.title.starts_with("Ziel EDDC DRESDEN"));
        let list = messages(&inputs(Some(&zone), Some(&offer)));
        let [first, second] = list.as_slice() else {
            panic!("{list:?}");
        };
        assert_eq!(first, line);
        assert_eq!(first.action_label, None);
        assert_eq!(second.kind, MessageKind::Arrival);
        assert_eq!(second.title, "Zielplatz EDDC");
        assert_eq!(second.action_label, Some("Öffnen"));
    }

    /// UX-003: Sind Navigationsdaten und Luftfahrtlayer gleich alt, steht
    /// dafür ein Satz da und darunter, wo sich die Daten erneuern lassen.
    /// Sind sie verschieden alt oder fehlt eines, bleiben die genauen Sätze.
    #[test]
    fn ux_003_equally_old_data_is_one_sentence() {
        let old = |kind, age_days| DataNotice::Outdated { kind, age_days };
        // Gleich alt: ein Satz, ohne das Wort aus dem Paketbau.
        let same = data_lines(
            &[
                old(PackageKind::Navdata, 29),
                old(PackageKind::AeroLayer, 29),
            ],
            None,
        );
        assert_eq!(
            same,
            [
                "Luftfahrtdaten sind 29 Tage alt",
                "Aktualisieren unter Einstellungen"
            ]
        );
        // Die Reihenfolge der beiden ändert daran nichts.
        let swapped = data_lines(
            &[
                old(PackageKind::AeroLayer, 29),
                old(PackageKind::Navdata, 29),
            ],
            None,
        );
        assert_eq!(swapped, same);
        // Verschieden alt: jeder Satz genau.
        let different = data_lines(
            &[
                old(PackageKind::Navdata, 31),
                old(PackageKind::AeroLayer, 29),
            ],
            None,
        );
        assert_eq!(
            different,
            [
                "Navigationsdaten sind 31 Tage alt",
                "Luftfahrtlayer sind 29 Tage alt"
            ]
        );
        // Nur eines ist alt, oder eines fehlt: die genauen Sätze.
        assert_eq!(
            data_lines(&[old(PackageKind::Navdata, 29)], None),
            ["Navigationsdaten sind 29 Tage alt"]
        );
        assert_eq!(
            data_lines(
                &[
                    DataNotice::Missing(PackageKind::AeroLayer),
                    old(PackageKind::Navdata, 29),
                ],
                None
            ),
            [
                "Luftfahrtlayer nicht geladen",
                "Navigationsdaten sind 29 Tage alt"
            ]
        );
        // Kommt etwas anderes dazu, geht es nicht verloren; für den Verweis
        // auf die Einstellungen ist dann kein Platz, die Zeilen zählen.
        let with_more = data_lines(
            &[
                DataNotice::Missing(PackageKind::Terrain),
                old(PackageKind::Navdata, 40),
                old(PackageKind::AeroLayer, 40),
            ],
            None,
        );
        assert_eq!(
            with_more,
            ["Gelände nicht geladen", "Luftfahrtdaten sind 40 Tage alt"]
        );
        // Ohne Hinweise steht nichts da.
        assert!(data_lines(&[], None).is_empty());

        // APP-008: Hat die App selbst nachgesehen und nichts Neueres
        // gefunden, steht das unter dem Satz statt der Einstellungen. Wo
        // die genauen Sätze stehen, ändert es nichts.
        let hint = Some("Kein neuerer Stand, nachgesehen vor 12 min");
        assert_eq!(
            data_lines(
                &[
                    old(PackageKind::Navdata, 29),
                    old(PackageKind::AeroLayer, 29),
                ],
                hint
            ),
            [
                "Luftfahrtdaten sind 29 Tage alt",
                "Kein neuerer Stand, nachgesehen vor 12 min"
            ]
        );
        assert_eq!(
            data_lines(&[old(PackageKind::Navdata, 29)], hint),
            ["Navigationsdaten sind 29 Tage alt"]
        );
    }

    /// UX-003: Haben nicht alle Meldungen Platz, bleiben die wichtigsten
    /// stehen, in ihrer Reihenfolge, und die letzte Zeile zählt den Rest.
    #[test]
    fn ux_003_the_most_important_messages_stay() {
        // Alle passen: nichts wird weggelassen.
        let all = fit(&[rank::ALERT_CAUTION, rank::NEXT_ZONE, rank::DATA], 3);
        assert_eq!(all.shown, [0, 1, 2]);
        assert_eq!((all.rest, all.top_hidden), (0, None));

        // Von oben nach unten: bestätigte Warnung, Warnung, nächste Zone,
        // keine Position, Daten, Hervorhebung. Drei Felder: zwei Meldungen
        // und die Zeile mit dem Rest.
        let ranks = [
            rank::ACKNOWLEDGED,
            rank::ALERT_WARNING,
            rank::NEXT_ZONE,
            rank::POSITION,
            rank::DATA,
            rank::HIGHLIGHT,
        ];
        let tight = fit(&ranks, 3);
        assert_eq!(tight.shown, [1, 3], "Warnung und fehlende Position");
        assert_eq!(tight.rest, 4);
        assert_eq!(tight.top_hidden, Some(2), "die nächste Zone");
        assert_eq!(rest_title(tight.rest), "4 weitere Meldungen");
        assert_eq!(rest_title(1), "1 weitere Meldung");

        // Gleichrangige: Was oben steht, bleibt.
        let equal = fit(&[rank::DATA, rank::DATA, rank::DATA], 2);
        assert_eq!(equal.shown, [0]);
        assert_eq!(equal.rest, 2);

        // Weniger als zwei Felder gibt es nicht: Eine offene Warnung steht
        // immer selbst da.
        let narrow = fit(&[rank::NEXT_ZONE, rank::ALERT_WARNING], 0);
        assert_eq!(narrow.shown, [0, 1]);
        let narrow = fit(&[rank::NEXT_ZONE, rank::ALERT_WARNING, rank::DATA], 1);
        assert_eq!(narrow.shown, [1]);
        assert_eq!(narrow.rest, 2);
    }

    /// UX-030: Über einem offenen Blatt bleibt jede Luftraummeldung stehen,
    /// auch eine bestätigte und auch ein Hinweis, vor „Simulation“ und den
    /// Daten. Die letzte Zeile zählt die übrigen und hat die Farbe der
    /// wichtigsten unter ihnen.
    #[test]
    fn ux_030_airspace_messages_stay_over_a_sheet() {
        // Von oben nach unten: bestätigte Warnung, Hinweis, keine Position,
        // Simulation, Daten.
        let ranks = [
            rank::ACKNOWLEDGED,
            rank::ALERT_NOTICE,
            rank::POSITION,
            rank::SIMULATION,
            rank::DATA,
        ];
        let airspace = [true, true, false, false, false];
        // Nach dem Rang allein fielen beide Luftraummeldungen weg.
        assert_eq!(fit(&ranks, 3).shown, [2, 3]);
        // Über dem Blatt bleiben sie, und drei Felder reichen dafür.
        assert_eq!(fields_over_sheet(&airspace), 3);
        let kept = fit_over_sheet(&ranks, &airspace, 3);
        assert_eq!(kept.shown, [0, 1]);
        assert_eq!(kept.rest, 3);
        assert_eq!(kept.top_hidden, Some(2), "die fehlende Position");
        // Mit einem Feld mehr steht die wichtigste der übrigen dabei.
        let roomy = fit_over_sheet(&ranks, &airspace, 4);
        assert_eq!(roomy.shown, [0, 1, 2]);
        assert_eq!((roomy.rest, roomy.top_hidden), (2, Some(3)));
        // Passen alle, bleiben alle.
        assert_eq!(fit_over_sheet(&ranks, &airspace, 5).rest, 0);

        // Wie viele Felder es braucht: eines je Luftraummeldung und eines
        // für alles Übrige.
        assert_eq!(fields_over_sheet(&[]), 0);
        assert_eq!(fields_over_sheet(&[false]), 1);
        assert_eq!(fields_over_sheet(&[false, false, false]), 2);
        assert_eq!(fields_over_sheet(&[true]), 1);
        assert_eq!(fields_over_sheet(&[true, false]), 2);
        assert_eq!(fields_over_sheet(&[true, false, false]), 2);
        assert_eq!(fields_over_sheet(&[true, true, true]), 3);
        // Mit so vielen Feldern steht jede Luftraummeldung da, in jeder
        // Mischung.
        for count in 0..6_usize {
            for mask in 0..(1_u32 << count) {
                let airspace: Vec<bool> = (0..count).map(|bit| mask >> bit & 1 == 1).collect();
                let ranks: Vec<u8> = airspace
                    .iter()
                    .map(|kept| {
                        if *kept {
                            rank::ACKNOWLEDGED
                        } else {
                            rank::POSITION
                        }
                    })
                    .collect();
                let fit = fit_over_sheet(&ranks, &airspace, fields_over_sheet(&airspace));
                for (index, kept) in airspace.iter().enumerate() {
                    assert!(!kept || fit.shown.contains(&index), "{airspace:?}");
                }
            }
        }

        // Reicht der Platz nicht einmal für die Luftraummeldungen, bleiben
        // die wichtigsten, und die letzte Zeile ist rot wie die Warnung
        // ohne Platz.
        let many = [rank::ALERT_WARNING, rank::ALERT_WARNING, rank::ALERT_NOTICE];
        let tight = fit_over_sheet(&many, &[true, true, true], 2);
        assert_eq!(tight.shown, [0]);
        assert_eq!((tight.rest, tight.top_hidden), (2, Some(1)));
    }

    /// UX-003: Eine offene Warnung geht jeder anderen Meldung vor, und eine
    /// bestätigte tritt hinter alles zurück, was ein Handeln verlangt.
    #[test]
    fn ux_003_ranks_put_action_first() {
        let order = [
            rank::ALERT_WARNING,
            rank::POSITION,
            rank::SIMULATION,
            rank::ALERT_CAUTION,
            rank::MONITORING,
            rank::ALERT_NOTICE,
            rank::NEXT_ZONE,
            rank::ACCURACY,
            rank::DIRECT_TO,
            rank::END_FLIGHT,
            rank::ACKNOWLEDGED,
            rank::TRAFFIC,
            rank::DATA,
            rank::HIGHLIGHT,
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
