//! Die Begriffe der Bedienung (UX-008), jeder an genau einer Stelle.
//!
//! Was die App, das Programm `ofd` und ein späterer MCP-Kanal einen Bereich,
//! ein Urteil oder einen Knopf nennen, steht hier. Wer ein Wort ändern will,
//! ändert es hier; die Tests ziehen mit. Sätze, die nur an einer Stelle
//! vorkommen, stehen weiter dort, wo sie gebaut werden.
//!
//! Die Wortwahl folgt `docs/bedienung-c3.md`. Rene hat sie noch nicht eigens
//! bestätigt.

/// Der Bereich am Boden vor dem Flug.
pub const PHASE_PLAN: &str = "Planung";
/// Der Bereich vom Losrollen bis zum Abstellen.
pub const PHASE_FLY: &str = "Flug";
/// Der Bereich nach dem Flug.
pub const PHASE_DEBRIEF: &str = "Nachbereitung";

/// Urteil zum Kraftstoff: Route und Reserve sind gedeckt.
pub const FUEL_RESERVE_KEPT: &str = "Reserve eingehalten";
/// Urteil zum Kraftstoff: Es geht nur mit einem Teil der Reserve.
pub const FUEL_RESERVE_USED: &str = "Reserve unterschritten";
/// Urteil zum Kraftstoff: Er genügt nicht bis zum Ziel.
pub const FUEL_INSUFFICIENT: &str = "Kraftstoff nicht ausreichend";

/// Die Liste dessen, was vor dem Flug geprüft ist.
pub const BRIEFING: &str = "Briefing";
/// Beschriftung unter Rufname und Frequenz.
pub const FREQUENCY: &str = "Frequenz";
/// Zusatz an einer Meldung, die der Pilot zur Kenntnis genommen hat.
pub const ACKNOWLEDGED: &str = "bestätigt";
/// Der Bildschirm mit Paketen, Wetter, NOTAM, Verkehrsempfänger und Quellen.
pub const SETTINGS: &str = "Einstellungen";
/// Die Liste der angelegten Flüge.
pub const FLIGHTS: &str = "Flüge";
/// Die Liste der angelegten Flugzeuge.
pub const AIRCRAFT: &str = "Flugzeuge";
/// Die Checklisten des Flugzeugs.
pub const CHECKLISTS: &str = "Checklisten";
/// Legs, Zeiten und Kraftstoff der Route.
pub const NAVLOG: &str = "Navlog";
/// Das Logbuch.
pub const LOGBOOK: &str = "Logbuch";

/// Urteil zur Reserve in einem Wort, unter „Reserve“ im Ergebnis der
/// Planung: wie [`FUEL_RESERVE_KEPT`].
pub const RESERVE_KEPT: &str = "eingehalten";
/// Urteil zur Reserve in einem Wort: wie [`FUEL_RESERVE_USED`].
pub const RESERVE_USED: &str = "unterschritten";

/// Schritt der Planung: Wegpunkte, Flughöhe und Abflugzeit.
pub const STEP_ROUTE: &str = "Route";
/// Schritt der Planung: Flugzeug, Beladung und Kraftstoff.
pub const STEP_AIRCRAFT: &str = "Flugzeug";
/// Stand eines Schritts der Planung: Der Reiter zeigt einen Haken.
pub const STEP_COMPLETE: &str = "vollständig";
/// Stand eines Schritts der Planung: Der Reiter zeigt ein ruhiges Zeichen.
pub const STEP_OPEN: &str = "offen";
/// Stand eines Schritts der Planung: Der Reiter zeigt ein Warnzeichen.
pub const STEP_PROBLEM: &str = "Problem";
/// Unter „Briefing“ im Ergebnis der Planung, wenn keiner Zeile der Liste
/// etwas fehlt. Eine Aussage über die Zeilen, kein Urteil über den Flug.
pub const BRIEFING_ALL_FINE: &str = "alles in Ordnung";
/// Der Knopf zum nächsten Schritt der Planung.
pub const NEXT: &str = "Weiter";
/// Der Knopf im letzten Schritt der Planung: wechselt in den Bereich Flug.
pub const START_FLIGHT: &str = "Flug starten";
/// Die Überschrift der Planung, solange der Flug keine Route hat.
pub const NEW_FLIGHT: &str = "Neuer Flug";
/// Der Knopf, der in der Planung von der Seite zur Karte führt.
pub const MAP: &str = "Karte";
/// Der Knopf, der in der Planung von der Karte zur Seite zurückführt.
pub const PLAN: &str = "Plan";

/// Der Knopf, der bestimmt, was zu sehen ist.
pub const LAYERS: &str = "Ebenen";
/// Der Knopf, der zu allem anderen führt.
pub const MENU: &str = "Menü";
/// Die nächsten Flugplätze mit Direct-To.
pub const NEAREST: &str = "Nearest";
/// Die Karte wieder auf das Flugzeug setzen.
pub const CENTER: &str = "Zentrieren";

/// Ebene: Niederschlagsradar.
pub const LAYER_RADAR: &str = "Radar";
/// Ebene: Wetterstationen mit Flugkategorie.
pub const LAYER_METAR: &str = "METAR";
/// Ebene: Verkehr vom Empfänger.
pub const LAYER_TRAFFIC: &str = "Verkehr";
/// Ebene: Gebiete und Punkte aus NOTAM.
pub const LAYER_NOTAM: &str = "NOTAM";
/// Ebene: Lufträume.
pub const LAYER_AIRSPACES: &str = "Lufträume";
/// Ebene: Schummerung des Geländes.
pub const LAYER_TERRAIN: &str = "Gelände";
/// Anzeige: das Feld mit Geschwindigkeit, Kurs und Höhe.
pub const LAYER_FLIGHT_DATA: &str = "Flugdaten";
/// Anzeige: der nächste Wegpunkt im Feld Flugdaten.
pub const LAYER_WAYPOINT: &str = "Wegpunkt";
/// Anzeige: das Band mit dem Höhenprofil.
pub const LAYER_PROFILE: &str = "Höhenprofil";

/// Gruppe der Ebenen: was die Karte zeichnet.
pub const GROUP_MAP_CONTENT: &str = "Karteninhalt";
/// Gruppe der Ebenen: was über der Karte steht.
pub const GROUP_DISPLAY: &str = "Anzeige";
/// Gruppe der Ebenen: Farbschema und Ausrichtung.
pub const GROUP_APPEARANCE: &str = "Darstellung";

/// Farbschema für den Tag.
pub const THEME_DAY: &str = "Tag";
/// Farbschema für die Nacht.
pub const THEME_NIGHT: &str = "Nacht";
/// Farbschema nach dem Stand der Sonne.
pub const THEME_AUTO: &str = "Automatisch";
/// Ausrichtung: Kurs über Grund oben.
pub const TRACK_UP: &str = "Kurs oben";
/// Ausrichtung: Norden oben.
pub const NORTH_UP: &str = "Nord oben";

/// Stufe einer Luftraumwarnung: Hinweis.
pub const LEVEL_NOTICE: &str = "Hinweis";
/// Stufe einer Luftraumwarnung: Vorsicht.
pub const LEVEL_CAUTION: &str = "Vorsicht";
/// Stufe einer Luftraumwarnung: Warnung.
pub const LEVEL_WARNING: &str = "Warnung";

/// Der Hinweis, der mit Quelle und Stand der Daten auf der Karte steht.
pub const DEVELOPMENT_NOTE: &str = "Entwicklungsstand, nicht für die Navigation";

#[cfg(test)]
mod tests {
    use ofd_alerts::AlertLevel;

    use crate::alerting::level_label;
    use crate::phase::Phase;

    /// UX-008: Die Tabelle „Wortwahl“ aus `docs/bedienung-c3.md`, rechte
    /// Spalte. Ändert sich ein Wort, ändert es sich hier und in der Vorgabe.
    #[test]
    fn ux_008_terms_follow_the_table() {
        assert_eq!(
            Phase::ALL.map(|phase| phase.to_string()),
            ["Planung", "Flug", "Nachbereitung"]
        );
        assert_eq!(super::FUEL_RESERVE_KEPT, "Reserve eingehalten");
        assert_eq!(super::FUEL_RESERVE_USED, "Reserve unterschritten");
        assert_eq!(super::FUEL_INSUFFICIENT, "Kraftstoff nicht ausreichend");
        assert_eq!(super::BRIEFING, "Briefing");
        assert_eq!(super::FREQUENCY, "Frequenz");
        assert_eq!(super::ACKNOWLEDGED, "bestätigt");
        assert_eq!(super::LAYER_METAR, "METAR");
        assert_eq!(super::LAYER_RADAR, "Radar");
        assert_eq!(super::SETTINGS, "Einstellungen");
        assert_eq!(super::FLIGHTS, "Flüge");
        // Das Urteil zur Reserve in einem Wort ist dasselbe wie im Satz.
        assert_eq!(
            super::FUEL_RESERVE_KEPT,
            format!("Reserve {}", super::RESERVE_KEPT)
        );
        assert_eq!(
            super::FUEL_RESERVE_USED,
            format!("Reserve {}", super::RESERVE_USED)
        );
        // Die Stufen einer Meldung heißen in Warnung, CLI und App gleich.
        assert_eq!(
            [AlertLevel::Notice, AlertLevel::Caution, AlertLevel::Warning].map(level_label),
            ["Hinweis", "Vorsicht", "Warnung"]
        );
    }
}
