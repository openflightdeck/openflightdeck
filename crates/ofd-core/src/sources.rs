//! Die Quellenzeile der Karte (UX-009): Quelle und Stand der Luftfahrtdaten
//! in einer Zeile unten links, dazu der Vermerk zum Stand der App.
//!
//! Die Zeile steht in jedem Zustand da; kein Schalter und keine Ebene nimmt
//! sie weg. Wetter, Radar, NOTAM und Verkehr nennen dort Quelle und Alter,
//! solange sie auf der Karte zu sehen sind. Die Namensnennungen der Quellen
//! stehen im Wortlaut unter Einstellungen › Quellen.

use crate::daylight::clock_text;
use crate::layers::{Layer, LayerChoice};
use crate::moving_map::{DataSummary, RadarDisplay};
use crate::notams::NotamStatus;
use crate::traffic::TrafficStatus;
use crate::weather::{WeatherStatus, age_text};
use crate::wording;

/// Was unten links auf der Karte steht.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceLine {
    /// Quelle und Stand der Luftfahrtdaten mit dem Vermerk zum Stand der
    /// App, z.B. `openAIP, Stand 28.11.2026 (2 Tage alt) ·
    /// Entwicklungsstand, nicht für die Navigation`.
    pub main: String,
    /// Quelle und Alter von allem, was sonst auf der Karte zu sehen ist:
    /// METAR, Radar, NOTAM, Verkehr.
    pub extras: Vec<String>,
}

impl SourceLine {
    /// Alles in einem Stück, wie VoiceOver es liest.
    #[must_use]
    pub fn spoken(&self) -> String {
        let mut parts = vec![self.main.clone()];
        parts.extend(self.extras.iter().cloned());
        parts.join(". ")
    }
}

/// Woraus die Zeile gebaut wird.
pub(crate) struct SourceInputs<'a> {
    pub data: &'a DataSummary,
    pub choice: &'a LayerChoice,
    pub weather: &'a WeatherStatus,
    pub notams: &'a NotamStatus,
    pub radar: Option<&'a RadarDisplay>,
    pub traffic: Option<&'a TrafficStatus>,
}

/// Baut die Quellenzeile. Eine Ebene, die aus ist, zeigt nichts auf der
/// Karte und nennt deshalb auch keine Quelle; die Luftfahrtdaten stehen
/// immer da.
pub(crate) fn source_line(inputs: &SourceInputs<'_>) -> SourceLine {
    let on = |layer| inputs.choice.is_on(layer);
    let mut extras = Vec::new();
    if on(Layer::Metar)
        && inputs.weather.metar.reports > 0
        && let Some(age) = inputs.weather.metar.age
    {
        extras.push(format!(
            "{}: {}, Abruf vor {}",
            wording::LAYER_METAR,
            inputs.weather.source,
            age_text(age)
        ));
    }
    if on(Layer::Radar)
        && let Some(radar) = inputs.radar
    {
        extras.push(format!(
            "{} {}, {} alt, {}",
            wording::LAYER_RADAR,
            clock_text(radar.frame, None),
            age_text(radar.age),
            radar.attribution
        ));
    }
    if on(Layer::Notam) && inputs.notams.origin.is_some() {
        extras.push(format!(
            "{}: {}",
            wording::LAYER_NOTAM,
            inputs.notams.label()
        ));
    }
    if on(Layer::Traffic)
        && let Some(traffic) = inputs.traffic
    {
        extras.push(traffic.line());
    }
    SourceLine {
        main: format!(
            "{} · {}",
            inputs.data.source_text(),
            wording::DEVELOPMENT_NOTE
        ),
        extras,
    }
}
