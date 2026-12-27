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

Eine bestätigte Meldung bleibt an ihrem Platz und gleich groß; sie wird hell mit blauem Rand und zeigt das Wort „bestätigt“. Ein Tipp auf eine Meldung zu einem Luftraum bestätigt sie, wie bisher. Sind es mehr Felder, als über der Kartenmitte Platz haben, bleiben die wichtigsten stehen und eine letzte Zeile nennt die Zahl der übrigen.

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

1. **Die Bereiche:** Planung, Flug, Nachbereitung. Der Bereich, in dem die App ist, hat einen Haken. Der Wechsel folgt den Regeln aus M7b (von selbst nach Flug beim Losrollen, in Bewegung mit Rückfrage).
2. **Was zum Bereich gehört:**
   - Planung: Flüge, Flugzeuge, Checklisten.
   - Flug: Navlog (darunter klein „Route und Zeiten“), Checklisten (darunter klein die laufende Liste mit ihrem Stand).
   - Nachbereitung: Logbuch, Flüge.
3. **Einstellungen:** in jedem Bereich. Dahinter liegt, was bisher „Daten“ hieß: Pakete, Wetter, NOTAM, Verkehrsempfänger, Quellen. Die Simulation lässt sich dort einschalten, bis sie ihren Platz im Briefing hat (siehe Reihenfolge).

Was davon der Bereich zeigt, steht wie bisher als Tabelle im Kern (`Phase::content`), nicht in der Oberfläche.

Der Umschalter oben links mit den drei Bereichen entfällt, ebenso die Knopfreihe am rechten Rand. Wohin ihre Knöpfe gehen: Daten nach Menü › Einstellungen; Route und Navlog nach Menü (in der Planung seit Schritt 2 auf die Seite Planung, im Flug bleibt „Navlog“ im Menü); Profil ist das Band; Checkliste nach Menü; Radar, Tag und Nacht und die Ausrichtung nach Ebenen; Zentrieren erscheint nur bei Bedarf über Nearest.

### Höhenprofil ausgeklappt

![Höhenprofil ausgeklappt](img/entwurf-c3-profil-offen.jpg)

## Planung

![Planung ohne Karte](img/entwurf-c3-planung.jpg)

Planung ist eine Seite ohne Karte. Oben links stehen der Flug als Überschrift („EDAZ → EDDC“) und klein darunter Datum, Abflugzeit und Flugzeug. Rechts oben, an derselben Stelle wie im Flug, sitzen „Karte“ und „Menü“. Auf der Karte heißt der erste Knopf „Plan“ und führt zurück.

Darunter ein Feld mit dem Ergebnis in einer Zeile: Strecke, Flugzeit, Kraftstoff bei Landung, Reserve mit dem Urteil in einem Wort, Briefing mit dem Stand („5 von 7“).

Darunter vier Schritte als Reiter: 1 Route, 2 Flugzeug, 3 Navlog, 4 Briefing. Ein Schritt hat einen grünen Haken, wenn er vollständig ist, und ein Warnzeichen, wenn etwas offen ist. Unten rechts führt „Weiter“ zum nächsten Schritt; im letzten heißt der Knopf „Flug starten“.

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

## Stand: Schritt 1 ist gebaut (27.12.2026)

Gebaut ist „Rahmen und Flugansicht“ (UX-001 bis UX-009), im Kern und in der App. Der Stand ist in `main` seit dem 27.12.2026 (Pull Request 32) und nicht auf dem iPad. Gesehen ist er im Simulator (iPad Air 11 Zoll, iOS 27) mit dem simulierten Flug von Schönhagen aus und einem Anflug auf die Kontrollzone Leipzig in 2000 ft, im Tag- und im Nachtstil, im Hoch- und im Querformat. `cargo xtask ci` ist grün (668 Tests). Auf einem echten iPad und im Flug hat ihn noch niemand gesehen.

### Was jetzt wo steht

- **Der Rahmen** gilt in allen drei Bereichen: rechts oben „Ebenen“ und „Menü“, links unten die Quellenzeile. Der Umschalter der Bereiche oben links und die Knopfreihe am rechten Rand sind weg. Ein Maß (`Design.touch`, 15 mm) gilt für jeden Knopf auf der Karte und für die Höhe jedes Felds.
- **Feld Flugdaten** (`ofd_core::flight_data`): GS, TRK, ALT GPS, nach dem Trennstrich der nächste Wegpunkt mit Dist und Zeit. Ein Tipp öffnet die Eingabe des QNH. Das QNH selbst, mit dem die App rechnet, steht im Navlog unter „Laufender Flug“: der Wert, woher er stammt („eingegeben“ oder „von EDDB, 15 NM entfernt, Meldung 32 min alt“) und der Knopf „Ändern“ (`ofd_core::flight_data::qnh_line`). Dort stehen auch Flugzeit, Blockzeit und die Uhrzeiten zum Kraftstoff. So bleibt ein Weg zum QNH, wenn das Feld Flugdaten ausgeblendet ist.
- **Meldungen** (`ofd_core::messages`): Warnungen in drei Stufen mit Farbe, Zeichen und Wort, die nächste Zone, die Hinweise, Direct-To mit „Zur Route“ oder „Beenden“, die Hervorhebung mit „Zurücknehmen“, „Flug beenden“. Ein Tipp bestätigt wie bisher; der Warnton ist unverändert.
- **Ebenen** (`ofd_core::layers`): jede Kachel ein Command (`layer.set`, `theme.set`), die Wahl übersteht den Neustart (`layers.restore`).
- **Menü** (`ofd_core::menu`): die drei Bereiche mit Haken, darunter was zum Bereich gehört, darunter „Einstellungen“.
- **Höhenprofil** als Band am unteren Rand, schmal oder ausgeklappt.
- **Quellenzeile** (`ofd_core::sources`): ein Tipp öffnet in den Einstellungen den Abschnitt „Quellen“ mit Lizenz und Namensnennung je Quelle.
- **Wortwahl** (`ofd_core::wording`): die Tabelle oben, in App, Kern und `ofd`.

### Bilder neben dem Entwurf

| Entwurf | Gebaut |
| --- | --- |
| ![Entwurf Grundzustand](img/entwurf-c3-grundzustand.jpg) | ![Gebaut: Grundzustand im Flug](img/c3-grundzustand.jpg) |
| ![Entwurf Ebenen](img/entwurf-c3-ebenen.jpg) | ![Gebaut: Ebenen geöffnet](img/c3-ebenen.jpg) |
| ![Entwurf Menü](img/entwurf-c3-menue.jpg) | ![Gebaut: Menü im Flug](img/c3-menue-flug.jpg) |
| ![Entwurf alles ausgeblendet](img/entwurf-c3-ausgeblendet.jpg) | ![Gebaut: alles ausgeblendet](img/c3-ausgeblendet.jpg) |
| ![Entwurf Höhenprofil ausgeklappt](img/entwurf-c3-profil-offen.jpg) | ![Gebaut: Höhenprofil ausgeklappt](img/c3-profil-offen.jpg) |

Das Navlog im Flug mit dem QNH unter „Laufender Flug“ (nachgebessert nach der Durchsicht vom 27.12.2026):

![Navlog im Flug mit QNH](img/c3-navlog-flug.jpg)

Das Menü in den beiden anderen Bereichen (das Bild der Planung zeigt den Stand nach Schritt 2, ohne „Route und Navlog“ und über der Seite Planung):

| Planung | Nachbereitung |
| --- | --- |
| ![Menü in der Planung](img/c3-menue-planung.jpg) | ![Menü in der Nachbereitung](img/c3-menue-nachbereitung.jpg) |

Die Meldungen zu einem Luftraum in ihren drei Stufen und bestätigt (Anflug auf die Kontrollzone Leipzig in 2000 ft):

| Hinweis | Vorsicht |
| --- | --- |
| ![Meldung in der Stufe Hinweis](img/c3-meldung-hinweis.jpg) | ![Meldung in der Stufe Vorsicht](img/c3-meldung-vorsicht.jpg) |

| Warnung | bestätigt |
| --- | --- |
| ![Meldung in der Stufe Warnung](img/c3-meldung-warnung.jpg) | ![Bestätigte Meldung](img/c3-meldung-bestaetigt.jpg) |

Ohne Position und im Nachtstil:

| Ohne Position | Nachtstil |
| --- | --- |
| ![Ohne Position](img/c3-keine-position.jpg) | ![Nachtstil](img/c3-nacht.jpg) |

Das Feld „Ebenen“ im Nachtstil und mit allem ausgeblendet („Wegpunkt“ ist blass, weil das Feld Flugdaten fehlt):

| Ebenen im Nachtstil | Ebenen, alles ausgeblendet |
| --- | --- |
| ![Ebenen im Nachtstil](img/c3-nacht-ebenen.jpg) | ![Ebenen mit allem ausgeblendet](img/c3-ausgeblendet-ebenen.jpg) |

Im Querformat:

![Querformat](img/c3-quer.jpg)

### Abweichungen vom Entwurf

Jede ist hier genannt, damit Rene sie ändern lassen kann.

- **Kurs mit Bezug.** Im Feld Flugdaten steht hinter dem Kurs „mw“ (missweisend). Der Entwurf zeigt nur die Gradzahl. Ein Kurs ohne Bezug steht in dieser App nirgends.
- **Dritte Zeile in den Meldungen zu Lufträumen.** Unter der Stufe und der Lage steht klein, was der Luftraum ist: Klasse und Grenzen, etwa „GND bis 1000 ft AGL (≈ 1130 ft AMSL)“. Das stand schon in den bisherigen Warnungen und ist geblieben. Das Feld ist trotzdem so hoch wie jedes andere.
- **Zeit und Namen wie in den Daten.** Die Zeit bis zum Eintritt steht in Minuten und Sekunden da („in 2:11“), wie bisher, nicht gerundet („in 2 min“). Lufträume und Rufnamen stehen so da, wie die Daten sie schreiben, also in Großbuchstaben („CTR LEIPZIG“, „LEIPZIG TOWER SOUTH“).
- **Langer Rufname.** Passen Rufname und Frequenz nicht groß in eine Zeile (mehr als rund 20 Zeichen, etwa „SCHOENHAGEN INFORMATION 131,155“), steht der Rufname klein in bis zu zwei Zeilen über der Frequenz. Die Frequenz steht immer ganz und groß da.
- **Hinweise zu den Daten in einem Feld.** Fehlen Pakete oder sind sie alt, steht das zusammen in einem Feld, der erste Hinweis groß, die übrigen klein darunter. Sonst hätte jedes Paket ein eigenes Feld bekommen. Sind Navigationsdaten und Luftfahrtlayer gleich alt, steht dafür ein Satz da, „Luftfahrtdaten sind 29 Tage alt“, und darunter „Aktualisieren unter Einstellungen“. Sind sie verschieden alt oder fehlt eines, bleiben die genauen Sätze je Paket. In den Einstellungen sind die Pakete weiter einzeln benannt.
- **Simulation als Meldung.** Solange die Simulation läuft, steht unter den Flugdaten die Meldung „Simulation · Die Position ist nicht echt“. Der gelbe Rahmen kommt mit Schritt 5.
- **Kacheln nur, wenn es etwas zu zeigen gibt.** „Lufträume“ und „Gelände“ stehen nur mit ihrem Paket da, „NOTAM“ nur mit geladenen NOTAMs, „Verkehr“ erst, wenn sich ein Empfänger gemeldet hat; „Flugdaten“ und „Wegpunkt“ gibt es nur im Flug. „Wegpunkt“ ist blass, solange das Feld Flugdaten ausgeblendet ist. So gibt es keinen Schalter ohne Wirkung; dafür zeigt das Feld „Ebenen“ nicht immer dieselben sechs Kacheln wie der Entwurf.
- **„Automatisch“ bei verlorener Position.** Die Vorgabe sagt: ohne Position Tagstil. Gebaut ist: Solange es noch keinen Fix gab, gilt der Tagstil; fällt die Position später aus, zählt der letzte bekannte Ort weiter. Sonst würde die Karte nachts hell, wenn der Empfänger ausfällt.
- **Menü in der Planung** hat bis zum zweiten Schritt den zusätzlichen Punkt „Route und Navlog“, der die heutige Spalte öffnet. Beim Wechsel in die Planung öffnet sie sich wie bisher von selbst. Mit Schritt 2 sind der Punkt und die Spalte in der Planung entfallen, siehe unten.
- **Meldungen neben der Spalte.** Ist neben der Spalte der Planung oder des Navlogs wenig Platz (Hochformat), stehen Flugdaten und Meldungen unter den beiden Knöpfen statt links daneben, und die Werte im Feld sind kleiner geschrieben.
- **Quellenzeile mit mehreren Zeilen.** Mit METAR, Radar, NOTAM oder Verkehr auf der Karte braucht die Zeile zwei Zeilen, neben der Spalte mehr. Sie wird nie abgekürzt.
- **Zentrieren** erscheint in allen drei Bereichen, sobald die Karte dem Flugzeug nicht mehr folgt, nicht nur im Flug.
- **Zahl der Meldungen.** Stehen bleiben so viele Felder, wie bis zur Mitte des Bildschirms Platz haben (im Hochformat fünf, im Querformat drei unter den Flugdaten). Die letzte Zeile nennt die übrigen und klappt sie auf einen Tipp auf.
- **Höhenprofil.** Das Band hat Platz und Maße des Entwurfs; gezeichnet ist es wie bisher (Lufträume rot, Gelände grün, die Zeile mit dem geringsten Abstand zum Gelände nur ausgeklappt oder bei einer Gefahr).
- **Flugzeug auf der Karte.** Der Entwurf zeichnet das Flugzeug in einem weißen Kreis; die App zeichnet weiter die Pfeilspitze.
- **Nachbereitung und Planung** sehen bis auf den Rahmen aus wie bisher (Schritte 2 und 3).

### Was beim Ansehen auffiel

- **Der simulierte Flug steigt in den Luftraum C.** Der Flug im Simulator ist mit 3500 ft geplant; über Schönhagen beginnt der Luftraum C Berlin in 3500 ft. Die App meldet im Steigflug erst Vorsicht („Untergrenze 330 ft über dir“) und dann Warnung („Im Luftraum“). Das ist richtig so und zeigt, dass die Meldungen dieselben sind wie vor dem Umbau.
- **Im Luftraum des Startplatzes** steht die Meldung von Anfang an als bestätigt da (RMZ Schönhagen). Das ist die bisherige Regel: Wer in einem Luftraum losrollt, kennt ihn.
- **Die Pakete im Simulator sind 29 Tage alt.** Deshalb steht in jedem Bild das Feld „Luftfahrtdaten sind 29 Tage alt“. Mit frischen Paketen fehlt es.
- **Das QNH stand im Flug nirgends mehr** (behoben nach der Durchsicht vom 27.12.2026). Nach dem Entwurf steht es nicht im Feld Flugdaten, und die Eingabe öffnete sich nur über einen Tipp auf dieses Feld. Jetzt steht es im Navlog unter „Laufender Flug“ mit Wert, Herkunft und „Ändern“, auch bevor die App einen Flug erkannt hat und auch bei ausgeblendeten Flugdaten. Der Weg dorthin sind zwei Tipps: „Menü“, dann „Navlog“. Fehlt ein QNH, steht dort „nicht gesetzt“ und darunter, was das heißt: Grenzen als Flugfläche sind nicht sicher vergleichbar.
- **Im schmalen Feld neben der Spalte** war die Zeile mit Stufe und „bestätigt“ am Ende abgeschnitten („Vorsicht · Im Luftraum · bestät…“). Sie bricht dort jetzt in zwei Zeilen um.
- **Eine bestätigte Meldung nimmt keinen Tipp mehr an.** Sie bleibt hell stehen, solange die Warnung gilt.
- **Mit drei Zeilen und langem Rufnamen ist ein Feld voll.** Der Text wird dann kleiner geschrieben, bleibt aber ganz; bei sehr langen Namen von Lufträumen kann die zweite Zeile am Ende abgeschnitten sein. Im Simulator war das nicht zu sehen, ausschließen lässt es sich nicht.
- **Ohne Position** steht rot „Keine Position“ da, darunter der Grund und „keine Luftraumwarnung“, und das Feld Flugdaten zeigt Striche. Im Bild hat die App im Simulator keine Erlaubnis zur Ortung („Ortung nicht verfügbar“); solange sie auf den ersten Fix wartet, heißt das Feld „Warte auf Position“.
- **In der Planung dreht sich die Karte mit dem Kurs**, wenn eine Position da ist und „Kurs oben“ gilt. Das war schon vor dem Umbau so; es fällt jetzt eher auf und gehört zum zweiten Schritt.
- **Übersicht über Deutschland neben der Spalte.** Solange in Planung und Nachbereitung keine Route gezeigt wird, liegt ein Teil der Karte unter der Spalte. Auch das ist wie bisher.

### Was fehlt oder offen ist

- **„NOTAM“ und „Verkehr“ sind im Simulator nicht geschaltet worden.** Dort gab es kein NOTAM-Paket und keinen Empfänger, also auch die beiden Kacheln nicht. Dass sie mit ihren Daten erscheinen, prüfen die Tests NTM-001 und TRF-005; welche Schichten der Karte sie schalten, steht im Kern. Am Bildschirm hat das noch niemand gesehen.
- **Die Anordnung misst kein automatischer Test.** Was an den festen Plätzen steht, prüfen Tests im Kern und an der Brücke zur App; dass es am Bildschirm richtig sitzt, zeigen nur die Bilder oben.
- **Auf dem iPad und im Flug** hat den Stand noch niemand gesehen. Ob 15 mm im Cockpit reichen und ob die kleine Schrift für lange Rufnamen lesbar ist, zeigt sich erst dort.
- **VoiceOver:** Jeder Knopf und jedes Feld hat eine gesprochene Beschriftung; geprüft ist das über die Liste der Elemente im Simulator, nicht mit eingeschaltetem VoiceOver.
- **Die Wortwahl** hat Rene noch nicht eigens bestätigt.
- **Der gelbe Rahmen für die Simulation** kommt mit Schritt 5; bis dahin steht die Meldung „Simulation“ da.
- Die Schritte 3 bis 6 aus „Reihenfolge“ sind nicht gebaut. Schritt 2 steht im nächsten Abschnitt.

## Stand: Schritt 2 ist gebaut (27.12.2026)

Gebaut ist „Planung als Seite“ (UX-010 und UX-011), im Kern, an der Brücke und in der App. Der Stand liegt im Pull Request zu Schritt 2 (Branch `claude/project-thread-svp7se`); er ist nicht in `main` und nicht auf dem iPad. Gesehen ist er im Simulator (iPad Air 11 Zoll, iOS 27) mit dem gespeicherten Flug EDAZ → EDAK → EDDC (Zwischenlandung in Großenhain, Zweisitzer D-ETWO), im Hoch- und im Querformat, im Tag- und im Nachtstil. `cargo xtask ci` ist grün (682 Tests). Nachgebessert am selben Tag: der Stand der Schritte in drei Stufen, die kleine Zeile unter „Briefing“ und was sich die Seite merkt; die Bilder sind danach neu aufgenommen. An den Rechnungen ist nichts geändert; `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert.

### Was jetzt wo steht

- **Die Seite** (`ofd_core::plan_page`, Command `plan.page`): Überschrift („EDAZ → EDAK → EDDC“, ohne Route „Neuer Flug“), darunter Datum, Abflugzeit mit UTC und Flugzeug. Das Ergebnis in einem Feld, die vier Reiter, der Knopf unten rechts („Weiter“, im letzten Schritt „Flug starten“). Was auf der Seite steht, liefert der Kern; die App ordnet es an.
- **Wo der Pilot ist,** hält der Kern: Seite oder Karte (`plan.view`) und welcher Schritt (`plan.step`). Ein Tipp auf eine Zeile mit Ort (`map.focus`) wechselt in der Planung zur Karte; „Plan“ führt in denselben Schritt zurück und nimmt die Hervorhebung zurück. Ein Wechsel in die Planung beginnt auf der Seite. Den Ort merkt sich die App nicht über einen Neustart: Sie beginnt auf der Seite im Schritt Route.
- **Stand der Schritte** (UX-011), in drei Stufen: Der Kern nennt je Schritt, was offen ist, ein Satz je Punkt, und zu jedem Punkt, ob er ein Problem ist. „Vollständig“ (Haken) heißt: nichts offen. „Offen“ (leerer Kreis, ohne Warnfarbe) heißt: Es fehlt eine Angabe, oder eine Zeile ist nur ein Hinweis zum Durchsehen. „Problem“ (Warnzeichen) heißt: Etwas steht dem Flug entgegen. Für VoiceOver gesprochen: „Schritt 2 von 4, Flugzeug, 1 Problem, 1 Punkt offen“. Im Schritt selbst stehen die Punkte oben in einer eigenen Liste, Probleme mit Warnzeichen zuerst, alles andere ruhig darunter; die Überschrift der Liste nennt den Stand („1 Problem, 2 Punkte offen“).
- **Die Stufe kommt aus der Liste „Briefing“.** Eine Zeile mit dem Stand „Problem“ ist ein Problem; „Hinweis“ und „nicht geprüft“ sind offen. Eine fehlende Angabe ist immer offen. So sagen Reiter und Liste dasselbe.
- **Unter „Briefing 4 von 9“** steht klein, was fehlt, in denselben Stufen: „1 Problem, 3 Hinweise, 1 nicht geprüft“, ohne die Teile mit null; sind alle Zeilen in Ordnung, steht dort „alles in Ordnung“. Das Zeichen daneben ist nur bei einem Problem rot.
- **Was sich die Seite merkt:** je Schritt die Stelle, bis zu der gerollt wurde, auch über „Karte“ und „Plan“ und über den Wechsel des Schritts hinweg. Ob das Höhenprofil aus- oder eingeklappt ist, ist Zustand im Kern (Command `plan.profile`) und übersteht einen Neustart; es wird mit der Wahl der Ebenen gesichert. Ohne eigene Wahl gilt wie bisher: im Hochformat ausgeklappt, im Querformat schmal.
- **Knöpfe rechts oben:** auf der Seite „Karte“ und „Menü“; auf der Karte in der Planung „Plan“, „Ebenen“ und „Menü“. „Karte“ zeigt die ganze Route.
- **Höhenprofil und „Weiter“** stehen fest am unteren Rand, dazwischen links die Zeile mit Quelle und Stand. Der Inhalt des Schritts füllt die Fläche darüber und rollt. Bei eingeblendeter Tastatur weichen Profil und Knopf, damit das Eingabefeld Platz hat.
- **Das Menü in der Planung** zeigt Flüge, Flugzeuge, Checklisten und Einstellungen. „Route und Navlog“ ist entfallen.
- **Im Flug** gibt es die Spalte „Navlog“ weiter, nur zum Lesen, mit dem QNH unter „Laufender Flug“.

Welche Zeile des Briefings zu welchem Schritt gehört, wann sie ihn offen hält und wann er ein Problem zeigt:

| Schritt | Offen (leerer Kreis), wenn | Problem (Warnzeichen), wenn |
| --- | --- | --- |
| Route | Start oder Ziel fehlt, Flughöhe fehlt, Abflugzeit fehlt, ein Hinweis zur Route (etwa ein Punkt, der nicht mehr in den Daten steht) | Gelände über der Flughöhe (Zeile „Abstand zum Gelände“ als Problem) |
| Flugzeug | kein Flugzeug gewählt, Reisegeschwindigkeit fehlt; Kraftstoff oder Masse und Schwerpunkt als Hinweis oder nicht geprüft (etwa „Reserve unterschritten“, Beladung fehlt) | Kraftstoff nicht ausreichend; Masse über der Höchstmasse oder Schwerpunkt außerhalb der Grenzen |
| Navlog | kein Navlog, weil eine Angabe fehlt; Tageslicht als Hinweis (Ankunft bei Nacht) | das Navlog lässt sich nicht rechnen (etwa Wind stärker als die Reisegeschwindigkeit) |
| Briefing | eine Zeile der Liste ist „Hinweis“ oder „nicht geprüft“ | eine Zeile der Liste ist „Problem“ |

Ein neuer, leerer Flug zeigt vier Reiter „offen“ und kein Warnzeichen.

### Bilder neben dem Entwurf

| Entwurf | Gebaut: Schritt Route |
| --- | --- |
| ![Entwurf Planung](img/entwurf-c3-planung.jpg) | ![Gebaut: Planung, Schritt Route](img/c3-planung-route.jpg) |

Die drei anderen Schritte:

| Flugzeug | Navlog | Briefing |
| --- | --- | --- |
| ![Schritt Flugzeug](img/c3-planung-flugzeug.jpg) | ![Schritt Navlog](img/c3-planung-navlog.jpg) | ![Schritt Briefing](img/c3-planung-briefing.jpg) |

Die drei Stufen am Schritt Flugzeug: ein leerer Flug (vier Reiter offen), 30 l an Bord (die Reserve ist unterschritten, ein Hinweis, der Reiter bleibt ruhig) und 10 l an Bord (der Kraftstoff reicht nicht bis zum Ziel, ein Problem):

| Leerer Flug | Offen: Hinweis | Problem |
| --- | --- | --- |
| ![Leerer Flug](img/c3-planung-leer.jpg) | ![Schritt Flugzeug, Reserve unterschritten](img/c3-planung-hinweis.jpg) | ![Schritt Flugzeug, Kraftstoff nicht ausreichend](img/c3-planung-offen.jpg) |

In den Bildern des gespeicherten Flugs zeigt der Reiter „Briefing“ ein Warnzeichen: Für diesen Flug ist im Simulator ein Flugplan aufgegeben, der nicht mehr zum Flug passt, und die Liste führt das als Problem.

Die Karte in der Planung, der Nachtstil und das Menü:

| Karte in der Planung | Nachtstil | Menü in der Planung |
| --- | --- | --- |
| ![Karte in der Planung mit „Plan“](img/c3-planung-karte.jpg) | ![Planung im Nachtstil](img/c3-planung-nacht.jpg) | ![Menü in der Planung](img/c3-menue-planung.jpg) |

Ein Tipp auf eine Zeile mit Ort, hier die Frequenzzeile der Kontrollzone Dresden im Schritt Navlog, wechselt zur Karte; „Plan“ führt in den Schritt zurück:

![Ort einer Zeile auf der Karte](img/c3-planung-ort.jpg)

Im Querformat stehen die beiden Spalten des Schritts nebeneinander:

![Planung quer, Schritt Route](img/c3-planung-quer.jpg)

![Planung quer, Schritt Navlog](img/c3-planung-quer-navlog.jpg)

### Verzeichnis: Was in der Spalte „Flug planen“ stand und wo es jetzt steht

Durchgezählt an der Spalte, wie sie nach Schritt 1 war. Jede Funktion steht in genau einem Schritt, im Rahmen der Seite oder im Menü.

| Nr. | In der Spalte | Jetzt |
| --- | --- | --- |
| 1 | Suche nach Flugplatz, Funkfeuer, Meldepunkt; Tipp hängt den Treffer an, daneben Flugplatzinfos | Route, oben |
| 2 | Hinweise zur Route (ein Punkt steht nicht mehr in den Daten oder liegt woanders) | Route, oben in der Liste der offenen Punkte; der Reiter zeigt „offen“ |
| 3 | Flugzeug wählen | Flugzeug, Knopf „Wechseln“ |
| 4 | Flugzeug ändern (bisher nur über die Liste der Flugzeuge) | Flugzeug, Knopf „Ändern“; die Liste bleibt im Menü |
| 5 | Lücken des Flugzeugs („Reisegeschwindigkeit fehlt“ und ähnliche) | Flugzeug, unter dem Namen und oben in der Liste der offenen Punkte |
| 6 | Checklisten | Flugzeug, Zeile „Checklisten“; außerdem im Menü |
| 7 | Flüge | Menü, „Flüge“ |
| 8 | Flugplan | Briefing, rechts unter „Zum Flug“; außerdem über die Zeile „Flugplan“ der Liste |
| 9 | Logbuch | Menü der Nachbereitung (so sieht es die Vorgabe zum Menü vor); in der Planung nicht mehr |
| 10 | Wegpunkte der Route; Tipp zeigt den Wegpunkt auf der Karte, daneben Flugplatzinfos | Route |
| 11 | Reihenfolge ändern (Zeile halten und ziehen) | Route, Knöpfe „nach vorn“ und „nach hinten“ je Zeile |
| 12 | Wegpunkt entfernen (nach links wischen) | Route, Knopf mit dem Kreuz je Zeile |
| 13 | Zwischenlandung an einem Flugplatz mitten in der Route (Zeit am Boden, Tanken) | Route, Knopf mit dem Flugzeug je Zeile |
| 14 | „Zeigen“, „Umkehren“, „Leeren“ | Route, unter den Wegpunkten |
| 15 | Flughöhe und QNH | Route, „Flughöhe“ |
| 16 | Abflugzeit | Route, „Abflug“ |
| 17 | Gelände: höchstes Gelände, geringster Abstand | Route, rechts |
| 18 | Lufträume entlang der Route, geordnet nach der Flughöhe; Tipp lässt den Luftraum auf der Karte aufleuchten | Route, rechts |
| 19 | Kraftstoff an Bord und Reserve | Flugzeug, „Kraftstoff an Bord“ |
| 20 | Kraftstoff: Rollen, Rest bei der Landung, Urteil | Flugzeug, „Kraftstoff“; das Urteil steht außerdem im Ergebnis |
| 21 | Masse und Schwerpunkt: Beladung, Beladeplan, Urteil, Hüllkurve | Flugzeug, rechts |
| 22 | Navlog: Legs mit Kurs, Steuerkurs, GS, Zeit, Kraftstoff; Gesamt; Steig- und Sinkflug | Navlog |
| 23 | Höhenwind: laden, Quelle und Alter | Navlog, im Abschnitt „Navlog“ |
| 24 | Wind von Hand | Navlog, „Wind von Hand“ |
| 25 | Etappen | Navlog |
| 26 | Tageslicht: Ankunft, Sonnenuntergang, Ende der Dämmerung | Navlog, rechts; kurz auch im Ergebnis |
| 27 | Frequenzen in Flugreihenfolge; Tipp zeigt den Ort auf der Karte | Navlog, rechts |
| 28 | Briefing: die Liste; ein Tipp führt zur Sache (Wetter, NOTAM, Daten, Flugplan) | Briefing; ein Tipp auf Kraftstoff, Beladung, Flughöhe oder Abflug führt in den Schritt, in dem sich das ändern lässt |
| 29 | NOTAMs zum Flug | Briefing, rechts unter „Zum Flug“; außerdem über die Zeile der Liste |
| 30 | „Flug starten“ | Briefing, Knopf unten rechts |
| 31 | Höhenprofil ausklappen (Zeile unter „Gelände“) | fest am unteren Rand jeder Seite; die Zeile unter „Gelände“ gibt es weiter |
| 32 | Fußzeile mit Quelle, Stand und „Entwicklungsstand“ | Zeile mit Quelle und Stand, fest am unteren Rand |
| 33 | „Spalte schließen“ | entfällt; zur Karte führt „Karte“ |

„Laufender Flug“ mit QNH, Flugzeit und Blockzeit stand in der Spalte nur im Flug und steht dort weiter. Die Simulation bleibt vorerst in den Einstellungen (Schritt 5).

### Abweichungen vom Entwurf

- **Sechs Angaben im Ergebnis statt fünf.** Dazugekommen ist das Tageslicht („bei Tag“, darunter die Ankunft). Im Hochformat stehen die sechs in zwei Reihen, im Querformat in einer.
- **Das Urteil zum Kraftstoff steht klein unter der Reserve,** mit Zeichen und Wort („45 min“, darunter „eingehalten“), nicht groß und grün an ihrer Stelle. So bleibt die Zahl der Minuten sichtbar, und das Urteil hängt nicht an der Farbe.
- **Briefing zählt „4 von 9“.** Der Entwurf nennt sieben Zeilen; die Liste des Kerns hat neun.
- **Jeder Reiter hat ein Zeichen.** Im Entwurf steht unter „Navlog“ keines. Gebaut ist: Haken, leerer Kreis oder Warnzeichen. Die Reiter sind einzelne Kacheln mit der Nummer im Kreis; der gewählte ist dunkel.
- **Offene Punkte im Schritt.** Hat ein Schritt offene Punkte, stehen sie oben im Schritt als eigene Liste, Probleme zuerst. Der Entwurf zeigt nur das Zeichen am Reiter.
- **„Reserve unterschritten“ und „Ankunft bei Nacht“ sind offen, kein Problem.** Die Vorgabe zu den drei Stufen nennt beide als Beispiele für ein Problem. In der Liste „Briefing“ sind sie mit Absicht ein Hinweis: Die Reserve ist der eigene Wert des Piloten, solange der Kraftstoff bis zum Ziel reicht, und ein Flug bei Nacht ist erlaubt. Die Reiter folgen der Liste, damit beide dasselbe sagen. Sollen sie ein Problem sein, ist das eine Änderung an der Liste „Briefing“ (BRF-001) und eine Frage an Rene.
- **Die Angabe „Tageslicht“ im Ergebnis** hat bei einer Ankunft bei Nacht dieselbe Stufe wie in der Liste „Briefing“ und am Reiter: Vorsicht (amber), nicht mehr rot. Am Bildschirm hat das noch niemand gesehen; die Stufe prüft `ux_011_steps_say_what_is_open` im Kern.
- **Wegpunkte.** Jede Zeile hat vier Knöpfe: Flugplatzinfos, nach vorn, nach hinten, entfernen; ein Flugplatz mitten in der Route dazu die Zwischenlandung. Der Entwurf zeigt ein Minus und einen Griff zum Ziehen. Die Zwischenlandung ist kein eigenes Feld unter der Route („keine“), sondern gehört zu ihrem Flugplatz.
- **Suche über der Liste.** Das Suchfeld steht als eigenes Feld über der Route. Solange Treffer dastehen, stehen sie an der Stelle der Route.
- **Rechte Spalte im Schritt Route.** Gelände und Lufträume stehen wie bisher da: erst das Gelände, dann die Lufträume in den Gruppen, in die der Kern sie nach der Flughöhe ordnet. Der Entwurf zeigt eine Liste mit einem Satz je Luftraum. Das Tageslicht steht im Schritt Navlog und im Ergebnis.
- **Höhenprofil.** Es steht in jedem Schritt am unteren Rand. Im Hochformat ist es ausgeklappt, im Querformat schmal, damit der Schritt Platz hat; der Knopf rechts klappt es um. Ohne Route bleibt es schmal und sagt, was fehlt. Gezeichnet ist es wie im Flug.
- **Keine leere Fläche.** Der Entwurf lässt zwischen Profil und „Weiter“ Platz frei. Gebaut ist: Der Schritt füllt die Fläche und rollt.
- **Meldungen auf der Seite.** Hinweise zu den Daten („Luftfahrtdaten sind 29 Tage alt“) stehen im Hochformat unter der Überschrift, im Querformat rechts neben ihr. Der Entwurf zeigt keine.
- **Drei Knöpfe auf der Karte.** In der Planung stehen auf der Karte „Plan“, „Ebenen“ und „Menü“ nebeneinander; der Entwurf nennt nur „Plan“ an der Stelle von „Karte“.
- **Datum und Zeit in der Unterzeile.** „03.12.2026 · Abflug 11:00 (10:00 UTC) · Zweisitzer (D-ETWO)“, also mit der Weltzeit und ohne Wochentag.
- **Zwei Knöpfe am Flugzeug.** „Wechseln“ öffnet die Liste der Flugzeuge, „Ändern“ das gewählte Flugzeug. Das entspricht der Vorgabe; die Listen selbst sehen noch aus wie bisher (Schritt 3).

### Was beim Ansehen auffiel

- **Der Reiter „Briefing“ bekommt mit der heutigen Liste kaum je einen Haken.** Die Zeile zu den NOTAMs ist nie „in Ordnung“ (die App ersetzt keine Flugberatung), und im Simulator sind die Daten 29 Tage alt. Seit den drei Stufen zeigt er dafür den leeren Kreis und kein Warnzeichen mehr; das Warnzeichen steht nur noch bei einem Problem.
- **Im Hochformat mit ausgeklapptem Profil** sind vom Schritt etwa drei Zeilen zu sehen; der Rest rollt. Wer mehr sehen will, klappt das Profil ein.
- **„Karte“ zeigte die Route zuerst zu klein,** weil die Karte noch den Rand für „Kurs oben“ hielt. Behoben: Die Karte folgt dem Flugzeug nicht mehr, sobald sie die Route zeigt, und rechnet den Ausschnitt ohne diesen Rand.
- **Die Hervorhebung blieb nach „Plan“ als Meldung auf der Seite stehen.** Behoben im Kern: Der Wechsel zurück auf die Seite nimmt sie zurück (Test `ux_010_place_is_state_in_the_core`).
- **Ein offener Punkt nannte die Sache doppelt** („Kraftstoff: Kraftstoff nicht ausreichend: …“). Behoben im Kern: Nennt der Grund die Sache schon, steht sie nicht noch einmal davor.
- **Die Fußzeile der Spalte** stand auf der Seite ein zweites Mal neben der Zeile mit Quelle und Stand. Sie steht auf der Seite jetzt einmal, unten.
- **Suche, Verschieben, Entfernen, „Wechseln“, „Ändern“, „Weiter“ bis „Flug starten“ und der Weg zurück** sind im Simulator durchprobiert, ebenso der Tipp auf einen Wegpunkt und auf eine Frequenzzeile mit „Plan“ zurück. Das Navlog im Flug zeigt die Wegpunkte ohne die Knöpfe zum Ändern.
- **Nach „Plan“ stand der Schritt wieder am Anfang.** Behoben: Die Seite bleibt stehen, solange der Bereich Planung offen ist, und jeder Schritt behält die Stelle, bis zu der gerollt wurde. Grenzen: Nach einem Wechsel in den Flug oder die Nachbereitung und zurück, nach dem Drehen zwischen Hoch- und Querformat und bei einem anderen Flug beginnen die Schritte wieder oben. Über einen Neustart merkt sich die App die Stelle nicht, wohl aber das Aus- oder Einklappen des Profils.
- **Das Logbuch ist aus der Planung nicht mehr direkt zu erreichen.** Es steht nach der Vorgabe im Menü der Nachbereitung, also zwei Tipps weiter.
- **Mit eingeblendeter Bildschirmtastatur** hat die Seite noch niemand gesehen: Der Simulator hatte eine Tastatur des Mac. Dass Profil und Knopf dann weichen, ist gebaut, aber nicht angesehen.

### Was fehlt oder offen ist

- **Auf dem iPad** hat den Stand noch niemand gesehen.
- **VoiceOver:** Reiter, Angaben im Ergebnis und alle Knöpfe haben gesprochene Beschriftungen; geprüft über die Liste der Elemente im Simulator, nicht mit eingeschaltetem VoiceOver. Die Liste nennt auch Zeilen des Schritts, die gerade weggerollt oder vom Profil verdeckt sind; wie sich das mit VoiceOver anfühlt, ist nicht geprüft.
- **Die Anordnung misst kein automatischer Test.** Was auf der Seite steht und was offen ist, prüfen die Tests `ux_010_…` und `ux_011_…` im Kern und an der Brücke; dass es richtig sitzt, zeigen die Bilder.
- **Echte NOTAMs** gab es im Simulator nicht; das Blatt „NOTAMs zum Flug“ ist nicht geöffnet worden.
- **Listen und Blätter** (Flüge, Flugzeuge, Flugzeug ändern, Flugplan, NOTAM) sehen aus wie bisher; sie kommen mit Schritt 3.
- **Die Wortwahl** hat Rene noch nicht eigens bestätigt, auch nicht die neuen Wörter „Weiter“, „Karte“, „Plan“, „Neuer Flug“, „vollständig“, „offen“, „Problem“ und „alles in Ordnung“.
- **Die Rollstelle misst kein Test.** Dass ein Schritt seine Stelle über „Karte“ und „Plan“ und über einen anderen Schritt hinweg behält, ist im Simulator am Schritt Navlog geprüft; das Profil über einen Neustart prüfen `ux_010_place_is_state_in_the_core` und der Test an der Brücke.
