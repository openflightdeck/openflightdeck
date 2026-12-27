//! Ebenen (UX-004 bis UX-006): was auf und über der Karte zu sehen ist.
//!
//! Hinter dem Knopf „Ebenen“ liegen drei Gruppen. *Karteninhalt* nimmt
//! Radar, METAR, Verkehr, NOTAM, Lufträume und Gelände von der Karte.
//! *Anzeige* nimmt das Feld Flugdaten, den nächsten Wegpunkt darin und das
//! Band mit dem Höhenprofil weg. *Darstellung* wählt Farbschema und
//! Ausrichtung.
//!
//! Jede Kachel ist ein Command ([`crate::Command::SetLayer`]) mit eigener
//! Kennung. Die Wahl ist Zustand im Kern und übersteht einen Neustart über
//! [`LayerChoice::snapshot`] und [`crate::Command::RestoreLayers`]. Im
//! selben Stand steht, ob das Höhenprofil der Seite Planung aus- oder
//! eingeklappt ist (UX-010).
//!
//! Eine Ebene bestimmt nur, was gezeichnet wird. Warnungen, die nächste
//! Zone und alle Rechnungen laufen unverändert weiter (UX-005): Wer die
//! Lufträume von der Karte nimmt, wird weiter vor ihnen gewarnt, und die
//! Grenze eines Luftraums, vor dem gewarnt wird, bleibt gezeichnet.
//!
//! „Automatisch“ wählt den Nachtstil, solange die Sonne am Ort des Flugzeugs
//! unter dem Horizont steht (UX-006). Ohne Position gilt der Tagstil.

use ofd_geo::{Daylight, LatLon, daylight};
use ofd_navdata::UtcTime;
use serde::{Deserialize, Serialize};

use crate::command::CoreError;
use crate::moving_map::{Orientation, Theme};
use crate::phase::PhaseContent;
use crate::time::unix_seconds;
use crate::wording;

/// Fassung des gesicherten Stands.
const SNAPSHOT_FORMAT: u32 = 1;

/// Eine Kachel unter „Ebenen“.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Layer {
    /// Das Niederschlagsradar über der Karte.
    Radar,
    /// Die Wetterstationen mit ihrer Flugkategorie.
    Metar,
    /// Der Verkehr vom Empfänger.
    Traffic,
    /// Gebiete und Punkte aus NOTAM.
    Notam,
    /// Die Lufträume.
    Airspaces,
    /// Die Schummerung des Geländes.
    Terrain,
    /// Das Feld mit Geschwindigkeit, Kurs und Höhe.
    FlightData,
    /// Der nächste Wegpunkt im Feld Flugdaten.
    Waypoint,
    /// Das Band mit dem Höhenprofil.
    Profile,
}

/// Die Gruppe, in der eine Kachel steht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LayerGroup {
    /// Was die Karte zeichnet.
    MapContent,
    /// Was über der Karte steht.
    Display,
}

impl LayerGroup {
    /// Die Beschriftung der Gruppe.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::MapContent => wording::GROUP_MAP_CONTENT,
            Self::Display => wording::GROUP_DISPLAY,
        }
    }
}

impl Layer {
    /// Alle Kacheln in der Reihenfolge, in der sie stehen.
    pub const ALL: [Self; 9] = [
        Self::Radar,
        Self::Metar,
        Self::Traffic,
        Self::Notam,
        Self::Airspaces,
        Self::Terrain,
        Self::FlightData,
        Self::Waypoint,
        Self::Profile,
    ];

    /// Feste Kennung, für den gesicherten Stand und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Radar => "radar",
            Self::Metar => "metar",
            Self::Traffic => "traffic",
            Self::Notam => "notam",
            Self::Airspaces => "airspaces",
            Self::Terrain => "terrain",
            Self::FlightData => "flight-data",
            Self::Waypoint => "waypoint",
            Self::Profile => "profile",
        }
    }

    /// Die Kachel zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|layer| layer.code() == code)
    }

    /// Kennung des Commands, der die Kachel schaltet. Das Radar behält die
    /// Kennung, die es seit WX-011 hat.
    #[must_use]
    pub fn command_id(self) -> &'static str {
        match self {
            Self::Radar => "weather.radar",
            Self::Metar => "layer.metar",
            Self::Traffic => "layer.traffic",
            Self::Notam => "layer.notam",
            Self::Airspaces => "layer.airspaces",
            Self::Terrain => "layer.terrain",
            Self::FlightData => "layer.flight-data",
            Self::Waypoint => "layer.waypoint",
            Self::Profile => "layer.profile",
        }
    }

    /// Die Beschriftung der Kachel.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Radar => wording::LAYER_RADAR,
            Self::Metar => wording::LAYER_METAR,
            Self::Traffic => wording::LAYER_TRAFFIC,
            Self::Notam => wording::LAYER_NOTAM,
            Self::Airspaces => wording::LAYER_AIRSPACES,
            Self::Terrain => wording::LAYER_TERRAIN,
            Self::FlightData => wording::LAYER_FLIGHT_DATA,
            Self::Waypoint => wording::LAYER_WAYPOINT,
            Self::Profile => wording::LAYER_PROFILE,
        }
    }

    /// Die Gruppe, in der die Kachel steht.
    #[must_use]
    pub fn group(self) -> LayerGroup {
        match self {
            Self::Radar
            | Self::Metar
            | Self::Traffic
            | Self::Notam
            | Self::Airspaces
            | Self::Terrain => LayerGroup::MapContent,
            Self::FlightData | Self::Waypoint | Self::Profile => LayerGroup::Display,
        }
    }

    /// Ob die Ebene zu sehen ist, solange der Pilot nichts gewählt hat. Das
    /// Radar lädt Bilder aus dem Netz und ist deshalb zuerst aus.
    #[must_use]
    pub fn on_by_default(self) -> bool {
        !matches!(self, Self::Radar)
    }
}

/// Die Wahl des Farbschemas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ThemeChoice {
    /// Immer die helle Karte.
    Day,
    /// Immer die dunkle Karte.
    Night,
    /// Nach dem Stand der Sonne am Ort des Flugzeugs.
    #[default]
    Auto,
}

impl ThemeChoice {
    /// Alle drei in der Reihenfolge der Auswahl.
    pub const ALL: [Self; 3] = [Self::Day, Self::Night, Self::Auto];

    /// Feste Kennung, für den gesicherten Stand und das CLI.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Night => "night",
            Self::Auto => "auto",
        }
    }

    /// Die Wahl zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|choice| choice.code() == code)
    }

    /// Die Beschriftung in der Auswahl.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Day => wording::THEME_DAY,
            Self::Night => wording::THEME_NIGHT,
            Self::Auto => wording::THEME_AUTO,
        }
    }

    /// Das Farbschema, das mit dieser Wahl am Ort `position` zur Zeit `utc`
    /// gilt (UX-006). „Automatisch“ nimmt den Nachtstil, solange die Sonne
    /// unter dem Horizont steht, also von Sonnenuntergang bis Sonnenaufgang;
    /// ohne Ort den Tagstil.
    #[must_use]
    pub fn theme_at(self, position: Option<LatLon>, utc: UtcTime) -> Theme {
        match (self, position) {
            (Self::Auto, Some(position)) => match daylight(position, unix_seconds(utc)) {
                Daylight::Day => Theme::Day,
                Daylight::CivilTwilight | Daylight::Night => Theme::Night,
            },
            _ => self.without_position(),
        }
    }

    /// Das Farbschema, solange es keinen Ort gibt, nach dem sich
    /// „Automatisch“ richten könnte: dann der Tagstil.
    #[must_use]
    pub fn without_position(self) -> Theme {
        match self {
            Self::Day | Self::Auto => Theme::Day,
            Self::Night => Theme::Night,
        }
    }
}

impl From<Theme> for ThemeChoice {
    fn from(theme: Theme) -> Self {
        match theme {
            Theme::Day => Self::Day,
            Theme::Night => Self::Night,
        }
    }
}

/// Was der Pilot unter „Ebenen“ gewählt hat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerChoice {
    radar: bool,
    metar: bool,
    traffic: bool,
    notam: bool,
    airspaces: bool,
    terrain: bool,
    flight_data: bool,
    waypoint: bool,
    profile: bool,
    /// Die Wahl des Farbschemas.
    pub theme: ThemeChoice,
}

impl Default for LayerChoice {
    fn default() -> Self {
        Self {
            radar: Layer::Radar.on_by_default(),
            metar: Layer::Metar.on_by_default(),
            traffic: Layer::Traffic.on_by_default(),
            notam: Layer::Notam.on_by_default(),
            airspaces: Layer::Airspaces.on_by_default(),
            terrain: Layer::Terrain.on_by_default(),
            flight_data: Layer::FlightData.on_by_default(),
            waypoint: Layer::Waypoint.on_by_default(),
            profile: Layer::Profile.on_by_default(),
            theme: ThemeChoice::default(),
        }
    }
}

impl LayerChoice {
    /// Ob die Ebene gewählt ist.
    #[must_use]
    pub fn is_on(&self, layer: Layer) -> bool {
        match layer {
            Layer::Radar => self.radar,
            Layer::Metar => self.metar,
            Layer::Traffic => self.traffic,
            Layer::Notam => self.notam,
            Layer::Airspaces => self.airspaces,
            Layer::Terrain => self.terrain,
            Layer::FlightData => self.flight_data,
            Layer::Waypoint => self.waypoint,
            Layer::Profile => self.profile,
        }
    }

    /// Wählt die Ebene oder nimmt sie weg.
    pub(crate) fn set(&mut self, layer: Layer, on: bool) {
        let slot = match layer {
            Layer::Radar => &mut self.radar,
            Layer::Metar => &mut self.metar,
            Layer::Traffic => &mut self.traffic,
            Layer::Notam => &mut self.notam,
            Layer::Airspaces => &mut self.airspaces,
            Layer::Terrain => &mut self.terrain,
            Layer::FlightData => &mut self.flight_data,
            Layer::Waypoint => &mut self.waypoint,
            Layer::Profile => &mut self.profile,
        };
        *slot = on;
    }

    /// Die Ebenen des Karteninhalts, die nicht gezeichnet werden.
    #[must_use]
    pub fn hidden_map_content(&self) -> Vec<Layer> {
        Layer::ALL
            .into_iter()
            .filter(|layer| layer.group() == LayerGroup::MapContent && !self.is_on(*layer))
            .collect()
    }

    /// Sichert die Wahl samt Ausrichtung der Karte als Text, den
    /// [`LayerChoice::restored`] wieder liest. `plan_profile` sagt, ob der
    /// Pilot das Höhenprofil der Seite Planung aus- oder eingeklappt hat;
    /// ohne Wahl steht davon nichts im Stand.
    #[must_use]
    pub fn snapshot(&self, orientation: Orientation, plan_profile: Option<bool>) -> String {
        let snapshot = Snapshot {
            format: SNAPSHOT_FORMAT,
            layers: Layer::ALL
                .into_iter()
                .map(|layer| (layer.code().to_owned(), self.is_on(layer)))
                .collect(),
            theme: self.theme.code().to_owned(),
            north_up: orientation == Orientation::NorthUp,
            plan_profile,
        };
        // Eine Liste aus Texten und Wahrheitswerten lässt sich immer
        // schreiben; der leere Text wäre beim Lesen ein Fehler und kein
        // falscher Stand.
        serde_json::to_string(&snapshot).unwrap_or_default()
    }

    /// Liest eine gesicherte Wahl. Eine Ebene, die der Stand nicht nennt,
    /// behält ihren Anfangswert; eine, die es nicht mehr gibt, wird
    /// übergangen. Das Dritte ist die Wahl zum Höhenprofil der Seite
    /// Planung; ein Stand, der sie nicht nennt, lässt sie offen.
    pub fn restored(snapshot: &str) -> Result<(Self, Orientation, Option<bool>), CoreError> {
        let unreadable = |detail: String| CoreError::Snapshot { detail };
        let saved: Snapshot =
            serde_json::from_str(snapshot).map_err(|err| unreadable(err.to_string()))?;
        if saved.format != SNAPSHOT_FORMAT {
            return Err(unreadable(format!("unbekannte Fassung {}", saved.format)));
        }
        let mut choice = Self::default();
        for (code, on) in &saved.layers {
            if let Some(layer) = Layer::from_code(code) {
                choice.set(layer, *on);
            }
        }
        choice.theme = ThemeChoice::from_code(&saved.theme)
            .ok_or_else(|| unreadable(format!("unbekanntes Farbschema „{}“", saved.theme)))?;
        let orientation = if saved.north_up {
            Orientation::NorthUp
        } else {
            Orientation::TrackUp
        };
        Ok((choice, orientation, saved.plan_profile))
    }
}

/// Der gesicherte Stand.
#[derive(Debug, Serialize, Deserialize)]
struct Snapshot {
    format: u32,
    /// Je Ebene ihre Kennung und ob sie gewählt ist.
    layers: Vec<(String, bool)>,
    theme: String,
    #[serde(default)]
    north_up: bool,
    /// Ob das Höhenprofil der Seite Planung ausgeklappt ist; fehlt, solange
    /// der Pilot nicht gewählt hat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    plan_profile: Option<bool>,
}

/// Wozu es etwas zu zeigen gibt: Ohne Luftfahrtlayer gibt es keine Lufträume
/// auf der Karte, ohne Höhenkacheln keine Schummerung, ohne geladene NOTAMs
/// keine NOTAMs und ohne Verkehrsempfänger keinen Verkehr.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LayerAvailability {
    /// Ob das Paket mit den Luftfahrtlayern geladen ist.
    pub airspaces: bool,
    /// Ob das Paket mit der Schummerung geladen ist.
    pub terrain: bool,
    /// Ob NOTAMs geladen sind.
    pub notams: bool,
    /// Ob ein Verkehrsempfänger etwas gemeldet hat.
    pub traffic: bool,
}

/// Eine Kachel, wie die Oberfläche sie zeichnet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayerTile {
    /// Die Ebene.
    pub layer: Layer,
    /// Ob sie gewählt ist.
    pub on: bool,
    /// Ob ein Tipp auf sie gerade etwas ändert. „Wegpunkt“ gehört ins Feld
    /// Flugdaten: Ist das Feld ausgeblendet, ist die Kachel blass und nimmt
    /// keinen Tipp an, statt ein Schalter ohne Wirkung zu sein.
    pub enabled: bool,
}

/// Die Ebenen für die Anzeige.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerDisplay {
    /// Die Kacheln, die es in diesem Bereich gibt, in ihrer Reihenfolge.
    pub tiles: Vec<LayerTile>,
    /// Die Wahl des Farbschemas.
    pub theme_choice: ThemeChoice,
    /// Ob das Feld Flugdaten zu sehen ist.
    pub flight_data: bool,
    /// Ob der nächste Wegpunkt im Feld Flugdaten steht.
    pub waypoint: bool,
    /// Ob das Band mit dem Höhenprofil zu sehen ist.
    pub profile: bool,
    /// Ändert sich, wann immer sich ändert, was die Karte zeichnet: Dann
    /// holt die Oberfläche die Sichtbarkeit der Schichten neu.
    pub map_stamp: u64,
}

/// Die Kacheln für einen Bereich (UX-004). Eine Kachel, hinter der nichts
/// liegt, gibt es nicht: Lufträume, Gelände und NOTAM nur mit ihren Daten,
/// Verkehr nur, sobald ein Empfänger etwas gemeldet hat, die Flugdaten nur in dem
/// Bereich, der sie zeigt. Radar und METAR holt die App aus dem Netz; ihre
/// Kacheln gibt es immer.
#[must_use]
pub fn tiles(
    content: PhaseContent,
    available: LayerAvailability,
    choice: &LayerChoice,
) -> Vec<LayerTile> {
    Layer::ALL
        .into_iter()
        .filter(|layer| match layer {
            Layer::Radar | Layer::Metar => true,
            Layer::Traffic => available.traffic,
            Layer::Notam => available.notams,
            Layer::Airspaces => available.airspaces,
            Layer::Terrain => available.terrain,
            Layer::FlightData => content.data_bar,
            Layer::Waypoint => content.data_bar && content.guidance,
            Layer::Profile => content.profile,
        })
        .map(|layer| LayerTile {
            layer,
            on: choice.is_on(layer),
            enabled: layer != Layer::Waypoint || choice.is_on(Layer::FlightData),
        })
        .collect()
}

/// Die Ebenen für die Anzeige in einem Bereich.
#[must_use]
pub fn display(
    content: PhaseContent,
    available: LayerAvailability,
    choice: &LayerChoice,
) -> LayerDisplay {
    let map_stamp = Layer::ALL
        .into_iter()
        .filter(|layer| layer.group() == LayerGroup::MapContent)
        .enumerate()
        .filter(|(_, layer)| choice.is_on(*layer))
        .fold(0_u64, |stamp, (bit, _)| stamp | (1 << bit));
    LayerDisplay {
        tiles: tiles(content, available, choice),
        theme_choice: choice.theme,
        flight_data: content.data_bar && choice.is_on(Layer::FlightData),
        waypoint: content.data_bar
            && content.guidance
            && choice.is_on(Layer::FlightData)
            && choice.is_on(Layer::Waypoint),
        profile: content.profile && choice.is_on(Layer::Profile),
        map_stamp,
    }
}

#[cfg(test)]
mod tests {
    use ofd_geo::LatLon;

    use super::{Layer, LayerAvailability, LayerChoice, LayerGroup, ThemeChoice, tiles};
    use crate::moving_map::{Orientation, Theme};
    use crate::phase::Phase;
    use crate::time::utc_from_unix;

    /// UX-004: Kennungen und Beschriftungen stehen fest, und jede Kachel hat
    /// ihren eigenen Command.
    #[test]
    fn ux_004_layers_have_fixed_codes_and_commands() {
        for layer in Layer::ALL {
            assert_eq!(Layer::from_code(layer.code()), Some(layer));
        }
        let mut ids: Vec<&str> = Layer::ALL.map(Layer::command_id).to_vec();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), Layer::ALL.len());
        assert_eq!(
            Layer::ALL.map(Layer::label),
            [
                "Radar",
                "METAR",
                "Verkehr",
                "NOTAM",
                "Lufträume",
                "Gelände",
                "Flugdaten",
                "Wegpunkt",
                "Höhenprofil"
            ]
        );
        assert_eq!(LayerGroup::MapContent.label(), "Karteninhalt");
        assert_eq!(LayerGroup::Display.label(), "Anzeige");
        assert_eq!(
            ThemeChoice::ALL.map(ThemeChoice::label),
            ["Tag", "Nacht", "Automatisch"]
        );
        // Am Anfang ist alles zu sehen außer dem Radar.
        let choice = LayerChoice::default();
        for layer in Layer::ALL {
            assert_eq!(choice.is_on(layer), layer != Layer::Radar);
        }
        assert_eq!(choice.theme, ThemeChoice::Auto);
    }

    /// UX-004: Es gibt keine Kachel ohne Wirkung. Was der Bereich nicht
    /// zeigt und wofür das Paket fehlt, steht nicht da.
    #[test]
    fn ux_004_tiles_follow_phase_and_packages() {
        let choice = LayerChoice::default();
        let all = LayerAvailability {
            airspaces: true,
            terrain: true,
            notams: true,
            traffic: true,
        };
        let layers = |phase: Phase, available| -> Vec<Layer> {
            tiles(phase.content(), available, &choice)
                .into_iter()
                .map(|tile| tile.layer)
                .collect()
        };
        assert_eq!(layers(Phase::Fly, all), Layer::ALL.to_vec());
        // Beim Planen gibt es kein Feld Flugdaten, aber das Höhenprofil.
        assert_eq!(
            layers(Phase::Plan, all),
            [
                Layer::Radar,
                Layer::Metar,
                Layer::Traffic,
                Layer::Notam,
                Layer::Airspaces,
                Layer::Terrain,
                Layer::Profile
            ]
        );
        // Nach dem Flug bleibt nur der Karteninhalt.
        assert!(
            layers(Phase::Debrief, all)
                .iter()
                .all(|layer| layer.group() == LayerGroup::MapContent)
        );
        // Jede Kachel nimmt einen Tipp an. Nur „Wegpunkt“ nicht, solange
        // das Feld Flugdaten ausgeblendet ist, in dem er stünde.
        assert!(
            tiles(Phase::Fly.content(), all, &choice)
                .iter()
                .all(|tile| tile.enabled)
        );
        let mut without_field = LayerChoice::default();
        without_field.set(Layer::FlightData, false);
        let disabled: Vec<Layer> = tiles(Phase::Fly.content(), all, &without_field)
            .into_iter()
            .filter(|tile| !tile.enabled)
            .map(|tile| tile.layer)
            .collect();
        assert_eq!(disabled, [Layer::Waypoint]);
        // Ohne Pakete, NOTAMs und Empfänger bleiben Radar und METAR, die
        // die App aus dem Netz holt, und was der Bereich selbst zeigt.
        assert_eq!(
            layers(Phase::Fly, LayerAvailability::default()),
            [
                Layer::Radar,
                Layer::Metar,
                Layer::FlightData,
                Layer::Waypoint,
                Layer::Profile
            ]
        );
        // Jede Kachel kommt mit dem, was sie zeigt, und nur damit.
        for (available, layer) in [
            (
                LayerAvailability {
                    airspaces: true,
                    ..LayerAvailability::default()
                },
                Layer::Airspaces,
            ),
            (
                LayerAvailability {
                    terrain: true,
                    ..LayerAvailability::default()
                },
                Layer::Terrain,
            ),
            (
                LayerAvailability {
                    notams: true,
                    ..LayerAvailability::default()
                },
                Layer::Notam,
            ),
            (
                LayerAvailability {
                    traffic: true,
                    ..LayerAvailability::default()
                },
                Layer::Traffic,
            ),
        ] {
            let shown = layers(Phase::Fly, available);
            assert_eq!(shown.len(), 6);
            assert!(shown.contains(&layer));
        }
    }

    /// UX-004: Die Wahl übersteht einen Neustart, samt Farbschema und
    /// Ausrichtung.
    #[test]
    fn ux_004_choice_survives_a_restart() {
        let mut choice = LayerChoice::default();
        choice.set(Layer::Radar, true);
        choice.set(Layer::Airspaces, false);
        choice.set(Layer::Profile, false);
        choice.theme = ThemeChoice::Night;
        let saved = choice.snapshot(Orientation::NorthUp, None);
        assert_eq!(
            LayerChoice::restored(&saved).unwrap(),
            (choice, Orientation::NorthUp, None)
        );
        // Ohne Wahl zum Höhenprofil der Planung steht davon nichts im
        // Stand; mit Wahl kommt sie wieder (UX-010).
        assert!(!saved.contains("plan_profile"), "{saved}");
        for open in [true, false] {
            let saved = choice.snapshot(Orientation::TrackUp, Some(open));
            assert_eq!(
                LayerChoice::restored(&saved).unwrap(),
                (choice, Orientation::TrackUp, Some(open))
            );
        }
        assert_eq!(
            choice.hidden_map_content(),
            [Layer::Airspaces],
            "nur was die Karte zeichnet"
        );

        // Ein Stand, der eine Ebene nicht nennt, lässt sie beim Anfangswert;
        // eine unbekannte Ebene wird übergangen.
        let partial = r#"{"format":1,"layers":[["metar",false],["wolken",true]],"theme":"day"}"#;
        let (restored, orientation, plan_profile) = LayerChoice::restored(partial).unwrap();
        assert_eq!(plan_profile, None);
        assert!(!restored.is_on(Layer::Metar) && restored.is_on(Layer::Traffic));
        assert_eq!(restored.theme, ThemeChoice::Day);
        assert_eq!(orientation, Orientation::TrackUp);

        // Unlesbares ändert nichts und wird gemeldet.
        assert!(LayerChoice::restored("").is_err());
        assert!(LayerChoice::restored(r#"{"format":2,"layers":[],"theme":"day"}"#).is_err());
        assert!(LayerChoice::restored(r#"{"format":1,"layers":[],"theme":"bunt"}"#).is_err());
    }

    /// UX-006: „Automatisch“ nimmt den Nachtstil von Sonnenuntergang bis
    /// Sonnenaufgang am Ort des Flugzeugs. Geprüft an festen Orten und
    /// Zeiten; die Zeiten der Sonne stammen aus `ofd_geo::sun_day`.
    #[test]
    fn ux_006_auto_follows_the_sun_at_the_aircraft() {
        let schoenhagen = LatLon::new(52.2036, 13.1583).unwrap();
        let utc = |unix: f64| utc_from_unix(unix).unwrap();
        // 21.6.2026: in Schönhagen geht die Sonne gegen 02:46 UTC auf und
        // gegen 19:31 UTC unter.
        let midsummer = 1_782_000_000.0 - 1_782_000_000.0_f64.rem_euclid(86_400.0);
        let at = |hours: f64| utc(midsummer + hours * 3600.0);
        let sun = ofd_geo::sun_day(schoenhagen, midsummer + 12.0 * 3600.0);
        let (sunrise, sunset) = (sun.sunrise.unwrap(), sun.sunset.unwrap());
        assert!((sunrise - (midsummer + 2.8 * 3600.0)).abs() < 1800.0);
        assert!((sunset - (midsummer + 19.5 * 3600.0)).abs() < 1800.0);

        let auto = |time| ThemeChoice::Auto.theme_at(Some(schoenhagen), time);
        assert_eq!(auto(at(12.0)), Theme::Day);
        assert_eq!(auto(at(0.5)), Theme::Night);
        assert_eq!(auto(at(22.0)), Theme::Night);
        // Zehn Minuten vor und nach Sonnenuntergang und Sonnenaufgang.
        assert_eq!(auto(utc(sunset - 600.0)), Theme::Day);
        assert_eq!(auto(utc(sunset + 600.0)), Theme::Night);
        assert_eq!(auto(utc(sunrise - 600.0)), Theme::Night);
        assert_eq!(auto(utc(sunrise + 600.0)), Theme::Day);

        // Derselbe Augenblick, ein anderer Ort: Über New York ist um 22 UTC
        // noch Tag.
        let new_york = LatLon::new(40.64, -73.78).unwrap();
        assert_eq!(
            ThemeChoice::Auto.theme_at(Some(new_york), at(22.0)),
            Theme::Day
        );

        // Ohne Position gilt der Tagstil.
        assert_eq!(ThemeChoice::Auto.theme_at(None, at(0.5)), Theme::Day);
        // Tag und Nacht gelten fest, gleich wo und wann.
        assert_eq!(
            ThemeChoice::Day.theme_at(Some(schoenhagen), at(0.5)),
            Theme::Day
        );
        assert_eq!(
            ThemeChoice::Night.theme_at(Some(schoenhagen), at(12.0)),
            Theme::Night
        );
        assert_eq!(ThemeChoice::Night.theme_at(None, at(12.0)), Theme::Night);
    }
}
