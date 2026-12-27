# Bedienung nach Entwurf C3: was gilt und wie gebaut wird

Stand: 27.12.2026

Rene hat am 5.12.2026 entschieden, die Bedienung vor der Beta (M12) aufzuräumen, und dafür zuerst Entwürfe verlangt. Nach drei Runden hat er am 27.12.2026 die dritte freigegeben: „Das Design von Runde 3 gefällt mir schon sehr gut, da können wir ja drauf aufbauen. Das kannst du gern erst mal alles so umbauen.“ Sein Ziel für den Umbau: Die App soll sehr aufgeräumt sein, einheitlich und so logisch, dass man sich hinsetzt und sofort versteht, wie sie funktioniert. Im selben Zug bat er darum, die ganze App „zehnmal nutzerfreundlicher“ zu machen, nicht nur die Flugansicht.

Diese Datei ist die Vorgabe für den Umbau. Die Entwürfe liegen als Bilder in `docs/img/entwurf-c3-*.jpg`; gezeichnet sind sie für das iPad Air im Hochformat (820 × 1180 Punkte). Die Leinwand mit allen Runden: <https://claude.ai/artifact/TQGy9FMut42Z1icc9X6RC4>. Die Wortwahl hat Rene noch nicht eigens bestätigt; sie gilt vorläufig und muss sich an einer Stelle ändern lassen.

Am Verhalten des Kerns ändert der Umbau nichts: Warnungen, nächste Zone, Flugzustand, Navlog und alle Rechnungen bleiben, wie sie sind. Geändert wird, wo etwas steht, wie es heißt und wie man es erreicht.

## Die Regeln

1. **Feste Plätze.** Links oben steht, was die App meldet. Rechts oben stehen zwei Knöpfe. Rechts unten steht Nearest. Unten liegt das Höhenprofil als Band. Alles andere ist Karte.
2. **Ein Maß.** Jeder Knopf auf der Karte ist gleich groß, jedes Feld gleich hoch, jeder Abstand gleich. Im Entwurf sind das 72, 72 und 12 Punkte. In der App gilt für Knopf und Feldhöhe weiter die Tippfläche von 15 mm (`Design.touch`, rund 78 Punkte): Das Verhältnis bleibt, die Fläche wird nicht kleiner als bisher. Der Abstand bleibt `Design.gap`.
3. **Zwei Knöpfe, zwei Aufgaben.** „Ebenen“ bestimmt, was zu sehen ist, und wirkt sofort, ohne Menü. „Menü“ führt zu allem anderen: den drei Bereichen, dem, was zum Bereich gehört, und den Einstellungen.
4. **Am Boden darf es ein Tipp mehr sein, im Flug nicht.** Planung braucht die Karte nicht ständig und ist eine eigene Seite. Im Flug wird nichts hinter einem verschachtelten Menü versteckt.
5. **Was der Sicherheit dient, lässt sich nicht ausblenden:** Warnungen und Meldungen zu Lufträumen, der Hinweis auf fehlende Position, Quelle und Stand der Daten (AGENTS.md).
6. **Geschriebene Sprache.** Keine Überschriften ohne Inhalt, keine gesprochenen Wendungen. Die Begriffe stehen unten.

## Flugansicht

![Grundzustand im Flug](img/entwurf-c3-grundzustand.jpg)

**Links oben, Feld Flugdaten.** Ein Feld mit sechs Werten: GS, TRK, ALT GPS, dann nach einem Trennstrich der nächste Wegpunkt in der Farbe der Route, Dist und Zeit. Beschriftung klein darüber, Wert groß, Einheit klein dahinter. Ist das Ziel der nächste Wegpunkt, heißt die Beschriftung „Ziel“, bei einem Direct-To „Direct-To“. Ohne Route enden die Werte nach ALT GPS. Die Peilung entfällt im Feld; sie steht im Navlog. Ein Tipp auf das Feld öffnet wie bisher die Eingabe des QNH; dort steht auch, woher das geltende QNH stammt.

**Darunter, Meldungen.** Jede Meldung ist ein Feld derselben Breite und Höhe wie die Flugdaten. Links ein Zeichen und zwei Zeilen (was, und klein darunter Entfernung oder Zusatz), rechts Rufname mit Frequenz und klein darunter das Wort „Frequenz“. Hier stehen, von oben nach unten:

- Warnungen zu Lufträumen in ihren drei Stufen: Warnung rot, Vorsicht amber, Hinweis blau. Die Stufe steht auch als Wort und als Zeichen da, nicht nur als Farbe.
- die nächste Zone, wenn keine Warnung denselben Luftraum nennt (die Regel dafür liegt schon im Kern),
- die Hinweise zu Position, Genauigkeit, Überwachung, Verkehrsempfänger und Daten,
- ein laufendes Direct-To mit „Zur Route“ oder „Beenden“,
- was eine angetippte Zeile auf der Karte hervorhebt, mit der Möglichkeit, das zurückzunehmen,
- „Flug beenden“, sobald der Kern es anbietet.

Eine bestätigte Meldung bleibt an ihrem Platz und gleich groß; sie wird hell mit blauem Rand und trägt das Wort „bestätigt“. Ein Tipp auf eine Meldung zu einem Luftraum bestätigt sie, wie bisher. Sind es mehr Felder, als über der Kartenmitte Platz haben, bleiben die wichtigsten stehen und eine letzte Zeile nennt die Zahl der übrigen.

**Rechts oben, Ebenen und Menü.** Zwei gleich große Knöpfe mit Zeichen und Wort. Geöffnet ist der Knopf dunkel, und sein Feld klappt darunter auf, 280 Punkte breit, rechtsbündig.

**Rechts unten, Nearest.** So groß wie jeder andere Knopf, in der Farbe der Route. Die bisherige Sondergröße von 22 mm entfällt auf Renes Wunsch (5.12.2026: alle Knöpfe gleich groß). Folgt die Karte dem Flugzeug nicht mehr, erscheint darüber ein Knopf „Zentrieren“ und verschwindet wieder, sobald sie folgt.

**Unten, Höhenprofil.** Ein Band über die ganze Breite, rund 64 Punkte hoch, mit dem Profil voraus in schmaler Form und rechts einem Knopf zum Ausklappen. Ausgeklappt ist es rund 210 Punkte hoch und zeigt Achsen und Beschriftung. Nearest und die Zeile mit den Quellen rücken mit nach oben.

**Unten links, Quelle und Stand.** Eine Zeile über dem Band: Quelle und Stand der Luftfahrtdaten mit Alter, dahinter „Entwicklungsstand, nicht für die Navigation“. Sind Wetter, Radar, NOTAM oder Verkehr eingeblendet, stehen ihre Quelle und ihr Alter in derselben Zeile oder einer zweiten. Die Namensnennungen (OpenStreetMap, OpenMapTiles, Copernicus) stehen in Menü › Einstellungen › Quellen und bleiben von der Karte aus mit einem Tipp auf diese Zeile erreichbar.

### Ebenen

![Ebenen geöffnet](img/entwurf-c3-ebenen.jpg)

Drei Gruppen mit je einer kleinen Beschriftung:

- **Karteninhalt:** Radar, METAR, Verkehr, NOTAM, Lufträume, Gelände. Kacheln zum An- und Ausschalten, zwei je Zeile; an ist dunkel.
- **Anzeige:** Flugdaten, Wegpunkt, Höhenprofil. „Wegpunkt“ nimmt die drei Werte zum nächsten Wegpunkt aus dem Feld, „Flugdaten“ das ganze Feld, „Höhenprofil“ das Band.
- **Darstellung:** Tag, Nacht, Automatisch; darunter Kurs oben, Nord oben.

Das Feld bleibt offen, bis man daneben tippt; die Karte dahinter ändert sich sofort.

![Alles ausgeblendet: Meldungen und die beiden Knöpfe bleiben](img/entwurf-c3-ausgeblendet.jpg)

Sind Flugdaten und Höhenprofil ausgeblendet, rücken die Meldungen an die Stelle des Felds. Meldungen, die beiden Knöpfe, Nearest und die Zeile mit den Quellen lassen sich nicht ausblenden.

Jede Kachel ist ein Command im Kern mit Test. Eine ausgeblendete Ebene ändert nie eine Warnung: Wer die Lufträume von der Karte nimmt, wird weiter gewarnt. Die Wahl übersteht einen Neustart. Eine Kachel, hinter der noch nichts liegt, wird nicht gezeichnet; es gibt keine Schalter ohne Wirkung.

### Menü

![Menü geöffnet](img/entwurf-c3-menue.jpg)

Drei Gruppen ohne Überschriften, getrennt durch eine schmale Fläche:

1. **Die Bereiche:** Planung, Flug, Nachbereitung. Der Bereich, in dem die App ist, trägt einen Haken. Der Wechsel folgt den Regeln aus M7b (von selbst nach Flug beim Losrollen, in Bewegung mit Rückfrage).
2. **Was zum Bereich gehört:**
   - Planung: Flüge, Flugzeuge, Checklisten.
   - Flug: Navlog (darunter klein „Route und Zeiten“), Checklisten (darunter klein die laufende Liste mit ihrem Stand).
   - Nachbereitung: Logbuch, Flüge.
3. **Einstellungen:** in jedem Bereich. Dahinter liegt, was bisher „Daten“ hieß: Pakete, Wetter, NOTAM, Verkehrsempfänger, Quellen. Die Simulation lässt sich dort einschalten, bis sie ihren Platz im Briefing hat (siehe Reihenfolge).

Was davon der Bereich zeigt, steht wie bisher als Tabelle im Kern (`Phase::content`), nicht in der Oberfläche.

Der Umschalter oben links mit den drei Bereichen entfällt, ebenso die Knopfreihe am rechten Rand. Wohin ihre Knöpfe gehen: Daten nach Menü › Einstellungen; Route und Navlog nach Menü; Profil ist das Band; Checkliste nach Menü; Radar, Tag und Nacht und die Ausrichtung nach Ebenen; Zentrieren erscheint nur bei Bedarf über Nearest.

### Höhenprofil ausgeklappt

![Höhenprofil ausgeklappt](img/entwurf-c3-profil-offen.jpg)

## Planung

![Planung ohne Karte](img/entwurf-c3-planung.jpg)

Planung ist eine Seite ohne Karte. Oben links stehen der Flug als Überschrift („EDAZ → EDDC“) und klein darunter Datum, Abflugzeit und Flugzeug. Rechts oben, an derselben Stelle wie im Flug, sitzen „Karte“ und „Menü“. Auf der Karte heißt der erste Knopf „Plan“ und führt zurück.

Darunter ein Feld mit dem Ergebnis in einer Zeile: Strecke, Flugzeit, Kraftstoff bei Landung, Reserve mit dem Urteil in einem Wort, Briefing mit dem Stand („5 von 7“).

Darunter vier Schritte als Reiter: 1 Route, 2 Flugzeug, 3 Navlog, 4 Briefing. Ein Schritt trägt einen grünen Haken, wenn er vollständig ist, und ein Warnzeichen, wenn etwas offen ist. Unten rechts führt „Weiter“ zum nächsten Schritt; im letzten heißt der Knopf „Flug starten“.

- **Route:** Suche, Wegpunkte mit Entfernen und Verschieben als sichtbare Knöpfe, darunter Flughöhe, Abflug, Zwischenlandung. Rechts daneben „Lufträume und Gelände“ entlang der Route. Darunter das Höhenprofil der Route. Ein Tipp auf einen Wegpunkt oder Luftraum zeigt ihn auf der Karte (PLN-009).
- **Flugzeug:** das gewählte Flugzeug mit „Wechseln“ und „Ändern“ als sichtbare Knöpfe, Beladung, Masse und Schwerpunkt mit Hüllkurve, Kraftstoff.
- **Navlog:** die Legs als Tabelle, Etappen, Höhenwind mit Quelle, Zeiten und Tageslicht, Frequenzen in Flugreihenfolge, das Höhenprofil.
- **Briefing:** die Liste, die bisher „Bereit zum Flug“ hieß, je Zeile mit Urteil in einem Wort und einem Tipp zur Sache (Wetter, NOTAM, Kraftstoff, Masse und Schwerpunkt, Tageslicht, Flugplan). Unten „Flug starten“.

Alles, was die heutige Spalte „Flug planen“ zeigt, findet sich in einem der vier Schritte wieder; es entfällt nichts.

## Übrige Bildschirme

Für sie gibt es keine eigenen Entwürfe. Sie folgen denselben Regeln:

- **Seiten** (Flüge, Flugzeuge, Flugzeug ändern, Logbuch, Nachbereitung, Einstellungen, NOTAM, Flugplan): derselbe Kopf wie die Planung, mit Überschrift links und zwei Knöpfen rechts; Unterseiten haben links einen Knopf „Zurück“. Die wichtigste Aktion der Seite steht unten rechts, wo in der Planung „Weiter“ steht.
- **Listen:** Was sich mit einer Zeile tun lässt, steht sichtbar in der Zeile („Ändern“, dazu ein Knopf mit drei Punkten für Duplizieren, Rückflug, Löschen). Wischen bleibt als Abkürzung, ist aber nie der einzige Weg.
- **Blätter über der Karte** (Flugplatz, Nearest, „Was ist hier“, Navlog und Checkliste im Flug): von unten, mit Titel links und Schließen rechts in der Höhe eines Felds; die Karte um das Flugzeug bleibt sichtbar.
- **Nachbereitung:** eine Seite mit den Zahlen des Flugs im selben Feld wie das Ergebnis der Planung, darunter die Uhrzeiten und der Weg zum Logbuch.

## Wortwahl

| Bisher | Neu |
| --- | --- |
| Planen, Fliegen, Nach dem Flug | Planung, Flug, Nachbereitung |
| Reicht | Reserve eingehalten |
| Reicht nur mit Griff in die Reserve | Reserve unterschritten |
| Reicht nicht | Kraftstoff nicht ausreichend |
| Bereit zum Flug | Briefing |
| Rufen | Frequenz |
| quittiert | bestätigt |
| Wetter (als Ebene der Karte) | METAR |
| Regenradar, Niederschlagsradar (als Knopf) | Radar |
| Daten (Bildschirm) | Einstellungen |
| Meine Flüge | Flüge |
| Flug planen (Überschrift der Spalte) | entfällt, die Überschrift ist der Flug |

Bezeichnungen, die der Kern liefert (`Phase`, das Urteil zum Kraftstoff, die Zeilen des Briefings), ändern sich im Kern und damit auch im Programm `ofd`; ihre Tests ziehen mit. Die Wörter stehen je einmal im Code, damit sie sich später leicht ändern lassen.

## Reihenfolge

Gebaut wird in kleinen Pull Requests, jeder für sich lauffähig. Nach jedem ist die App vollständig bedienbar.

1. **Rahmen und Flugansicht** (UX-001 bis UX-009): die festen Plätze, das eine Maß, Feld Flugdaten, Meldungen, Ebenen, Menü, Nearest, Band mit Höhenprofil, Zeile mit den Quellen, die neue Wortwahl. In Planung und Nachbereitung stehen danach schon die beiden Knöpfe rechts oben; die heutige Spalte „Flug planen“ bleibt bis zum zweiten Schritt und öffnet sich über das Menü.
2. **Planung als Seite** (UX-010 und UX-011): Kopf, Ergebnis, vier Schritte, Karte und Plan im Wechsel.
3. **Listen und Seiten** (UX-020 und UX-021): Flüge, Flugzeuge, Flugzeug ändern, Nachbereitung, Logbuch, Einstellungen, NOTAM, Flugplan nach den Regeln oben.
4. **Blätter über der Karte** (UX-030 und UX-031): Flugplatz, Nearest, „Was ist hier“, Navlog und Checkliste im Flug; Route im Flug ändern mit „Rückgängig“.
5. **Simulation** (UX-040): Start aus dem Briefing neben „Flug starten“, gelber Rahmen, Pause, Tempo, Beenden. Das Tempo kann der Kern noch nicht.
6. **Zielplatz** (UX-041): Skizze des Platzes aus Pisten und Wind, die sich beim Antippen des Platzes und kurz vor dem Ziel öffnet; Platz für die Sichtanflugkarte der DFS, sobald sie zustimmt.

## Was am Bildschirm geprüft wird

Jeder Schritt wird im Simulator auf Renes Mac gebaut und angesehen, mit einem simulierten Flug von Schönhagen aus, im Tag- und im Nachtstil. Die Bilder kommen als `docs/img/c3-*.jpg` in dieselbe Pull Request und stehen hier neben dem Entwurf.

Noch nichts gebaut.
