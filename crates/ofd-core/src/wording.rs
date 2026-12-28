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
/// Der graue Knopf neben „Flug starten“: fliegt den geplanten Flug als
/// Simulation ab (UX-040).
pub const SIMULATE: &str = "Simulieren";
/// Die Meldung und das Wort am Rahmen, solange die Simulation läuft.
pub const SIMULATION: &str = "Simulation";
/// Dasselbe, solange sie angehalten ist.
pub const SIMULATION_PAUSED: &str = "Simulation angehalten";
/// Die zweite Zeile der Meldung, auch am Rahmen.
pub const SIMULATION_NOT_REAL: &str = "Die Position ist nicht echt";
/// Der Knopf in der Meldung: Das simulierte Flugzeug bleibt stehen.
pub const SIMULATION_PAUSE: &str = "Anhalten";
/// Der Knopf in der Meldung: Die Simulation läuft weiter.
pub const SIMULATION_RESUME: &str = "Fortsetzen";
/// Der Knopf in der Meldung: schaltet die Simulation aus.
pub const SIMULATION_END: &str = "Beenden";
/// Die Meldung, wenn die Simulation von selbst geendet hat, weil sich das
/// Flugzeug wirklich bewegt.
pub const SIMULATION_ENDED: &str = "Simulation beendet";
/// Die zweite Zeile dazu.
pub const SIMULATION_ENDED_REAL: &str = "Das Flugzeug bewegt sich: Die Position ist echt";
/// Die Überschrift der Planung, solange der Flug keine Route hat.
pub const NEW_FLIGHT: &str = "Neuer Flug";
/// Der Knopf, der in der Planung von der Seite zur Karte führt.
pub const MAP: &str = "Karte";
/// Der Knopf, der in der Planung von der Karte zur Seite zurückführt.
pub const PLAN: &str = "Plan";

/// Der Knopf, der in der Nachbereitung von der Karte zur Seite zurückführt.
pub const OVERVIEW: &str = "Übersicht";

/// Der Knopf links neben der Überschrift einer Seite: führt dorthin zurück,
/// von wo sie geöffnet wurde.
pub const BACK: &str = "Zurück";
/// Die Seite mit den Angaben eines Flugzeugs.
pub const PAGE_AIRCRAFT: &str = "Flugzeug";
/// Die Seite mit Massen, Stationen und Hüllkurve eines Flugzeugs.
pub const PAGE_LOAD_SHEET: &str = "Beladeblatt";
/// Die Seite mit Name, Art und Punkten einer Checkliste.
pub const PAGE_CHECKLIST: &str = "Checkliste";
/// Die Seite mit einem Flug des Logbuchs.
pub const PAGE_LOG_ENTRY: &str = "Eintrag";
/// Die Seite mit den NOTAM zum Flug.
pub const PAGE_NOTAMS: &str = "NOTAM";
/// Die Seite mit dem Flugplan zum Flug.
pub const PAGE_FLIGHT_PLAN: &str = "Flugplan";

/// Knopf unten rechts in der Liste der Flugzeuge.
pub const NEW_AIRCRAFT: &str = "Neues Flugzeug";
/// Legt eine Checkliste für ein Flugzeug an.
pub const NEW_CHECKLIST: &str = "Neue Checkliste";
/// Knopf unten rechts auf jeder Seite, die Angaben ändert.
pub const SAVE: &str = "Sichern";
/// Knopf unten rechts im Beladeblatt: Die Angaben gelten für das Flugzeug,
/// gesichert wird dort.
pub const APPLY: &str = "Übernehmen";
/// Knopf unten rechts auf der Seite Flugplan.
pub const COPY_MESSAGE: &str = "Meldung kopieren";
/// Knopf in der Planung, nachdem eine Lücke im Flugplan dorthin geführt
/// hat (FPL-002): öffnet die Seite Flugplan wieder.
pub const BACK_TO_FLIGHT_PLAN: &str = "Zurück zum Flugplan";
/// Knopf neben „Kraftstoff an Bord“ (FUEL-004): übernimmt den ausfliegbaren
/// Tankinhalt des Flugzeugs als Angabe des Piloten.
pub const FULL_TANK: &str = "Voll getankt";
/// Knopf unten rechts in der Nachbereitung, wenn der Flug im Logbuch steht.
pub const TO_LOGBOOK: &str = "Ins Logbuch";
/// Knopf unten rechts im Logbuch: gibt es als Tabelle weiter.
pub const SHARE: &str = "Weitergeben";
/// Knopf unten rechts auf der Seite NOTAM: liest das Paket neu ein.
pub const RELOAD: &str = "Neu einlesen";

/// Was eine Zeile anbietet: den Flug oder die Checkliste öffnen.
pub const ROW_OPEN: &str = "Öffnen";
/// Was eine Zeile anbietet: die Angaben ändern.
pub const ROW_EDIT: &str = "Ändern";
/// Was eine Zeile anbietet: das Flugzeug für den offenen Flug wählen.
pub const ROW_CHOOSE: &str = "Wählen";
/// Was eine Zeile anbietet: eine Kopie anlegen.
pub const ROW_DUPLICATE: &str = "Duplizieren";
/// Was eine Zeile anbietet: denselben Flug in Gegenrichtung anlegen.
pub const ROW_RETURN: &str = "Rückflug";
/// Was eine Zeile anbietet: eine Stelle nach oben.
pub const ROW_UP: &str = "Nach oben";
/// Was eine Zeile anbietet: eine Stelle nach unten.
pub const ROW_DOWN: &str = "Nach unten";
/// Was eine Zeile anbietet: löschen, nach einer Rückfrage.
pub const ROW_DELETE: &str = "Löschen";
/// Woran der offene Flug in der Liste zu erkennen ist.
pub const MARK_OPEN_FLIGHT: &str = "geöffnet";
/// Woran das Flugzeug des offenen Flugs in der Liste zu erkennen ist.
pub const MARK_CHOSEN: &str = "gewählt";

/// Abschnitt der Einstellungen: Pakete mit Stand, Alter und Aktualisieren.
pub const SETTINGS_DATA: &str = "Daten";
/// Abschnitt der Einstellungen: Quellen und Abruf von Wetter und NOTAM.
pub const SETTINGS_WEATHER: &str = "Wetter und NOTAM";
/// Abschnitt der Einstellungen: der Empfänger für den Verkehr.
pub const SETTINGS_TRAFFIC: &str = "Verkehrsempfänger";
/// Abschnitt der Einstellungen: Schwellen und Ton der Luftraumwarnungen.
pub const SETTINGS_ALERTS: &str = "Luftraumwarnungen";
/// Abschnitt der Einstellungen: Namensnennungen im Wortlaut.
pub const SETTINGS_SOURCES: &str = "Quellen und Lizenzen";
/// Abschnitt der Einstellungen: Version und Stand der App.
pub const SETTINGS_ABOUT: &str = "Über die App";

/// Der Knopf, der bestimmt, was zu sehen ist.
pub const LAYERS: &str = "Ebenen";
/// Der Knopf, der zu allem anderen führt.
pub const MENU: &str = "Menü";
/// Die nächsten Flugplätze mit Direct-To.
pub const NEAREST: &str = "Nearest";
/// Die Karte wieder auf das Flugzeug setzen.
pub const CENTER: &str = "Zentrieren";

/// Unter der Skizze eines Flugplatzes (UX-041): was sie ist und was nicht.
pub const SKETCH_CAVEAT: &str = "Skizze aus Pistendaten, keine Anflugkarte";
/// Unter der Skizze eines Flugplatzes: was stattdessen gilt.
pub const SKETCH_AUTHORITY: &str =
    "Maßgeblich sind das Luftfahrthandbuch (AIP) und die Sichtanflugkarte";
/// Hinweis an einer Skizze mit mehreren Pisten.
pub const SKETCH_LAYOUT: &str = "Wo die Pisten zueinander liegen, steht nicht in den Daten";
/// Hinweis an einer Skizze mit parallelen Pisten ohne „L“ und „R“.
pub const SKETCH_PARALLEL_ORDER: &str =
    "Welche der parallelen Pisten auf welcher Seite liegt, steht nicht in den Daten";
/// Die Meldung, die kurz vor dem Ziel das Blatt zum Zielplatz anbietet
/// (UX-041); dahinter steht der Platz.
pub const ARRIVAL: &str = "Zielplatz";
/// Die zweite Zeile dieser Meldung.
pub const ARRIVAL_DETAIL: &str = "Pisten, Wind und Frequenzen";
/// Der Schalter in den Einstellungen, der das Öffnen von selbst abstellt.
pub const ARRIVAL_AUTOMATIC: &str = "Zielplatz vor der Ankunft von selbst öffnen";
/// Die Überschrift über diesem Schalter.
pub const ARRIVAL_SETTING: &str = "Zielplatz";
/// Was unter dem Schalter steht: wann sich das Blatt öffnet und wann
/// nicht. Die Zahlen sind [`crate::arrival::ARRIVAL_REACH_NM`] und
/// [`crate::arrival::ARRIVAL_REACH_TIME`].
pub const ARRIVAL_AUTOMATIC_NOTE: &str = "Im Flug öffnet sich 10 NM oder 5 Minuten vor dem \
    Zielplatz und vor einem Platz mit Zwischenlandung das Blatt „Flugplatz“ in der niedrigsten \
    Höhe: Pisten, Wind und Frequenzen. Einmal je Anflug; wer es schließt, bekommt es für diesen \
    Anflug nicht noch einmal. Ist schon ein Blatt offen, bieten die Meldungen es an.";

/// Blatt über der Karte: die Auskunft zu einem Flugplatz, solange sein Name
/// fehlt.
pub const SHEET_AIRPORT: &str = "Flugplatz";
/// Blatt über der Karte: die nächsten Flugplätze zur eigenen Position.
pub const SHEET_NEAREST: &str = "Nächste Flugplätze";
/// Blatt über der Karte: die Auskunft zum angetippten Ort.
pub const SHEET_INSPECTION: &str = "Was ist hier";
/// Der Knopf rechts im Kopf eines Blatts.
pub const CLOSE: &str = "Schließen";
/// Blatt höher stellen.
pub const SHEET_HIGHER: &str = "Höher";
/// Blatt niedriger stellen.
pub const SHEET_LOWER: &str = "Niedriger";
/// Geradewegs von der eigenen Position zu einem Ziel.
pub const DIRECT_TO: &str = "Direct-To";
/// Einen Wegpunkt aus der Route nehmen.
pub const REMOVE: &str = "Entfernen";
/// Einen Wegpunkt in die Route voraus einfügen.
pub const INSERT: &str = "Einfügen";
/// Einen Punkt beim Planen an die Route hängen.
pub const TO_ROUTE: &str = "Zur Route";
/// Nimmt die letzte Änderung der Route im Flug zurück.
pub const UNDO: &str = "Rückgängig";
/// Knopf am Angebot eines neuen Pakets: lädt es.
pub const LOAD: &str = "Laden";
/// Knopf am Angebot eines neuen Pakets: nicht jetzt.
pub const LATER: &str = "Später";
/// Erste Zeile der Meldung nach einer Änderung der Route im Flug.
pub const ROUTE_CHANGED: &str = "Route geändert";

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
