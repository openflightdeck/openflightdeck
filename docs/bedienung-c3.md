# Bedienung nach Entwurf C3: was gilt und wie gebaut wird

Stand: 28.12.2026

Rene hat am 5.12.2026 entschieden, die Bedienung vor der Beta (M12) aufzuräumen, und dafür zuerst Entwürfe verlangt. Nach drei Runden hat er am 27.12.2026 die dritte freigegeben: „Das Design von Runde 3 gefällt mir schon sehr gut, da können wir ja drauf aufbauen. Das kannst du gern erst mal alles so umbauen.“ Sein Ziel für den Umbau: Die App soll sehr aufgeräumt sein, einheitlich und so logisch, dass man sich hinsetzt und sofort versteht, wie sie funktioniert. Im selben Zug bat er darum, die ganze App „zehnmal nutzerfreundlicher“ zu machen, nicht nur die Flugansicht.

Diese Datei ist die Vorgabe für den Umbau. Die Entwürfe liegen als Bilder in `docs/img/entwurf-c3-*.jpg`; gezeichnet sind sie für das iPad Air im Hochformat (820 × 1180 Punkte). Die Leinwand mit allen Runden: <https://claude.ai/artifact/TQGy9FMut42Z1icc9X6RC4>. Die Wortwahl hat Rene noch nicht eigens bestätigt; sie gilt vorläufig und muss sich an einer Stelle ändern lassen.

Am Verhalten des Kerns ändert der Umbau nichts: Warnungen, nächste Zone, Flugzustand, Navlog und alle Rechnungen bleiben, wie sie sind. Geändert wird, wo etwas steht, wie es heißt und wie man es erreicht.

## Die Regeln

1. **Feste Plätze.** Links oben steht, was die App meldet. Rechts oben stehen zwei Knöpfe. Rechts unten steht Nearest. Unten liegt das Höhenprofil als Band. Alles andere ist Karte.
2. **Ein Maß.** Jeder Knopf auf der Karte ist gleich groß, jedes Feld gleich hoch, jeder Abstand gleich. Im Entwurf sind das 72, 72 und 12 Punkte. In der App gilt für Knopf und Feldhöhe weiter die Tippfläche von 15 mm (`Design.touch`, rund 78 Punkte): Das Verhältnis bleibt, die Fläche wird nicht kleiner als bisher. Der Abstand bleibt `Design.gap`.
3. **Zwei Knöpfe, zwei Aufgaben.** „Ebenen“ bestimmt, was zu sehen ist, und wirkt sofort, ohne Menü. „Menü“ führt zu allem anderen: den drei Bereichen, dem, was zum Bereich gehört, und den Einstellungen.
4. **Am Boden darf es ein Tipp mehr sein, im Flug nicht.** Planung braucht die Karte nicht ständig und ist eine eigene Seite. Im Flug wird nichts hinter einem verschachtelten Menü versteckt.
5. **Was der Sicherheit dient, lässt sich nicht ausblenden:** Warnungen und Meldungen zu Lufträumen, der Hinweis auf fehlende Position, Quelle und Stand der Daten (AGENTS.md). Seit dem 27.12.2026 gilt dazu: In Planung und Nachbereitung gibt es Meldungen zu Lufträumen erst, wenn das Flugzeug rollt oder fliegt (ALR-012, siehe „Meldungen zu Lufträumen am Boden“ am Ende). Das ist keine Einstellung und lässt sich nicht wählen. Seit dem 28.12.2026 steht die Meldung zum Alter der Daten nur da, wenn die Karte zu sehen ist (UX-043); Quelle, Stand und Alter nennt weiter jede Seite in der Zeile der Quellen.
6. **Geschriebene Sprache.** Keine Überschriften ohne Inhalt, keine gesprochenen Wendungen. Die Begriffe stehen unten.
7. **Neues fügt sich ein.** Jede Änderung und jede neue Funktion muss in dieses Konzept passen, so wie die App gebaut ist (Rene, 28.12.2026: „das ist ganz wichtig“). Anlass war der Knopf „Voll getankt“, der als einzelner Knopf in einer eigenen Zeile unter einem Feld stand. Findet eine Funktion keinen Platz, der zu den Regeln oben passt, wird das zuerst mit Rene geklärt.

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
| Schließen, Fertig, Abbrechen (oben in einem Blatt) | Zurück (links neben der Überschrift der Seite) |
| Flugplan kopieren | Meldung kopieren |
| Noch einmal, Noch einmal fliegen | Duplizieren |
| offen (Marke am Flug in der Liste) | geöffnet |
| Flugzeug anlegen, Flugzeug ändern (Überschrift) | Flugzeug; der Knopf in der Liste heißt „Neues Flugzeug“ |
| Checkliste anlegen, Checkliste ändern (Überschrift) | Checkliste; der Knopf heißt „Neue Checkliste“ |
| Checklisten anlegen und ändern | entfällt; „Ändern“ steht an jeder Checkliste |
| Beladeblatt bearbeiten | Ändern (am Beladeblatt) |
| NOTAMs zum Flug (Überschrift) | NOTAM |
| Als Tabelle weitergeben (CSV) | Weitergeben |
| Wetter, NOTAMs (zwei Abschnitte in „Daten“) | Wetter und NOTAM |
| Position (Abschnitt in „Daten“) | Simulation |
| Quellen | Quellen und Lizenzen |
| Über | Über die App |

Bezeichnungen, die der Kern liefert (`Phase`, das Urteil zum Kraftstoff, die Zeilen des Briefings), ändern sich im Kern und damit auch im Programm `ofd`; ihre Tests ziehen mit. Die Wörter stehen je einmal im Code, damit sie sich später leicht ändern lassen.

## Reihenfolge

Gebaut wird in kleinen Pull Requests, jeder für sich lauffähig. Nach jedem ist die App vollständig bedienbar.

1. **Rahmen und Flugansicht** (UX-001 bis UX-009): die festen Plätze, das eine Maß, Feld Flugdaten, Meldungen, Ebenen, Menü, Nearest, Band mit Höhenprofil, Zeile mit den Quellen, die neue Wortwahl. In Planung und Nachbereitung stehen danach schon die beiden Knöpfe rechts oben; die heutige Spalte „Flug planen“ bleibt bis zum zweiten Schritt und öffnet sich über das Menü.
2. **Planung als Seite** (UX-010 und UX-011): Kopf, Ergebnis, vier Schritte, Karte und Plan im Wechsel.
3. **Listen und Seiten** (UX-020 und UX-021): Flüge, Flugzeuge, Flugzeug ändern, Nachbereitung, Logbuch, Einstellungen, NOTAM, Flugplan nach den Regeln oben.
4. **Blätter über der Karte** (UX-030 und UX-031): Flugplatz, Nearest, „Was ist hier“, Navlog und Checkliste im Flug; Route im Flug ändern mit „Rückgängig“.
5. **Simulation** (UX-040): Start aus dem Briefing neben „Flug starten“, gelber Rahmen, Pause, Beenden. Gebaut am 27.12.2026 ohne Tempo; warum, steht unten unter „Stand: Schritt 5 ist gebaut“.
6. **Zielplatz** (UX-041): Skizze des Platzes aus Pisten und Wind, die sich beim Antippen des Platzes und kurz vor dem Ziel öffnet; Platz für die Sichtanflugkarte der DFS, sobald sie zustimmt. Gebaut am 27.12.2026; die Skizze steht so im Blatt, dass später eine Karte an ihrer Stelle stehen kann, ein sichtbarer Platzhalter ist es nicht. Siehe unten unter „Stand: Schritt 6 ist gebaut“.

## Was am Bildschirm geprüft wird

Jeder Schritt wird im Simulator auf Renes Mac gebaut und angesehen, mit einem simulierten Flug von Schönhagen aus, im Tag- und im Nachtstil. Die Bilder kommen als `docs/img/c3-*.jpg` in dieselbe Pull Request und stehen hier neben dem Entwurf.

## Stand: Schritt 1 ist gebaut (27.12.2026)

Gebaut ist „Rahmen und Flugansicht“ (UX-001 bis UX-009), im Kern und in der App. Der Stand ist in `main` seit dem 27.12.2026 (Pull Request 32) und auf Renes iPad seit dem 27.12.2026. Gesehen ist er im Simulator (iPad Air 11 Zoll, iOS 27) mit dem simulierten Flug von Schönhagen aus und einem Anflug auf die Kontrollzone Leipzig in 2000 ft, im Tag- und im Nachtstil, im Hoch- und im Querformat. `cargo xtask ci` ist grün (668 Tests). Auf einem echten iPad und im Flug hat ihn noch niemand gesehen.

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

![Navlog im Flug mit QNH, seit Schritt 4 ein Blatt](img/c3-blatt-navlog.jpg)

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
- **Hinweise zu den Daten in einem Feld.** Fehlen Pakete oder sind sie alt, steht das zusammen in einem Feld, der erste Hinweis groß, die übrigen klein darunter. Sonst hätte jedes Paket ein eigenes Feld bekommen. Sind Navigationsdaten und Luftfahrtlayer gleich alt, steht dafür ein Satz da, „Luftfahrtdaten sind 29 Tage alt“, und darunter „Aktualisieren unter Einstellungen“ oder, wenn die App selbst nachgesehen und nichts Neueres gefunden hat, „Kein neuerer Stand, nachgesehen vor 12 min“ (APP-008). Sind sie verschieden alt oder fehlt eines, bleiben die genauen Sätze je Paket. In den Einstellungen sind die Pakete weiter einzeln benannt.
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
- **Im Luftraum des Startplatzes** steht die Meldung von Anfang an als bestätigt da (RMZ Schönhagen). Das ist die bisherige Regel: Wer in einem Luftraum losrollt, kennt ihn. Seit dem 27.12.2026 steht sie erst da, wenn das Flugzeug wirklich rollt: unter 15 kt nach 3 Sekunden Bewegung (ALR-011).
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

Gebaut ist „Planung als Seite“ (UX-010 und UX-011), im Kern, an der Brücke und in der App. Der Stand ist in `main` seit dem 27.12.2026 (Pull Request 33) und auf Renes iPad seit dem 27.12.2026. Gesehen ist er im Simulator (iPad Air 11 Zoll, iOS 27) mit dem gespeicherten Flug EDAZ → EDAK → EDDC (Zwischenlandung in Großenhain, Zweisitzer D-ETWO), im Hoch- und im Querformat, im Tag- und im Nachtstil. `cargo xtask ci` ist grün (682 Tests). Nachgebessert am selben Tag: der Stand der Schritte in drei Stufen, die kleine Zeile unter „Briefing“ und was sich die Seite merkt; die Bilder sind danach neu aufgenommen. An den Rechnungen ist nichts geändert; `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert.

### Was jetzt wo steht

- **Die Seite** (`ofd_core::plan_page`, Command `plan.page`): Überschrift („EDAZ → EDAK → EDDC“, ohne Route „Neuer Flug“), darunter Datum, Abflugzeit mit UTC und Flugzeug. Das Ergebnis in einem Feld, die vier Reiter, der Knopf unten rechts („Weiter“, im letzten Schritt „Flug starten“). Was auf der Seite steht, liefert der Kern; die App ordnet es an.
- **Wo der Pilot ist,** hält der Kern: Seite oder Karte (`plan.view`) und welcher Schritt (`plan.step`). Ein Tipp auf eine Zeile mit Ort (`map.focus`) wechselt in der Planung zur Karte; „Plan“ führt in denselben Schritt zurück und nimmt die Hervorhebung zurück. Ein Wechsel in die Planung beginnt auf der Seite. Den Ort merkt sich die App nicht über einen Neustart: Sie beginnt im Schritt Route, seit dem 28.12.2026 auf der Karte statt auf der Seite (UX-044, siehe „Zweite Runde vom iPad“).
- **Stand der Schritte** (UX-011), in drei Stufen: Der Kern nennt je Schritt, was offen ist, ein Satz je Punkt, und zu jedem Punkt, ob er ein Problem ist. „Vollständig“ (Haken) heißt: nichts offen. „Offen“ (leerer Kreis, ohne Warnfarbe) heißt: Es fehlt eine Angabe, oder eine Zeile ist nur ein Hinweis zum Durchsehen. „Problem“ (Warnzeichen) heißt: Etwas steht dem Flug entgegen. Für VoiceOver gesprochen: „Schritt 2 von 4, Flugzeug, 1 Problem, 1 Punkt offen“. Im Schritt selbst stehen die Punkte oben in einer eigenen Liste, Probleme mit Warnzeichen zuerst, alles andere ruhig darunter; die Überschrift der Liste nennt den Stand („1 Problem, 2 Punkte offen“).
- **Die Stufe kommt aus der Liste „Briefing“.** Eine Zeile mit dem Stand „Problem“ ist ein Problem; „Hinweis“ und „nicht geprüft“ sind offen. Eine fehlende Angabe ist immer offen. So sagen Reiter und Liste dasselbe.
- **Unter „Briefing 4 von 9“** steht klein, was fehlt, in denselben Stufen: „1 Problem, 3 Hinweise, 1 nicht geprüft“, ohne die Teile mit null; sind alle Zeilen in Ordnung, steht dort „alles in Ordnung“. Das Zeichen daneben ist nur bei einem Problem rot.
- **Was sich die Seite merkt:** je Schritt die Stelle, bis zu der gerollt wurde, auch über „Karte“ und „Plan“ und über den Wechsel des Schritts hinweg. Ob das Höhenprofil aus- oder eingeklappt ist, ist Zustand im Kern (Command `plan.profile`) und übersteht einen Neustart; es wird mit der Wahl der Ebenen gesichert. Ohne eigene Wahl gilt wie bisher: im Hochformat ausgeklappt, im Querformat schmal.
- **Knöpfe rechts oben:** auf der Seite „Karte“ und „Menü“; auf der Karte in der Planung „Plan“, „Ebenen“ und „Menü“. „Karte“ zeigt die ganze Route.
- **Höhenprofil und „Weiter“** stehen fest am unteren Rand, dazwischen links die Zeile mit Quelle und Stand. Der Inhalt des Schritts füllt die Fläche darüber und rollt. Bei eingeblendeter Tastatur weichen Profil und Knopf, damit das Eingabefeld Platz hat.
- **Das Menü in der Planung** zeigt Flüge, Flugzeuge, Checklisten und Einstellungen. „Route und Navlog“ ist entfallen.
- **Im Flug** gibt es die Spalte „Navlog“ weiter, nur zum Lesen, mit dem QNH unter „Laufender Flug“. Seit Schritt 4 ist sie ein Blatt über der Karte, siehe unten.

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

## Stand: Schritt 3 ist gebaut (27.12.2026)

Gebaut ist „Listen und Seiten“ (UX-020 und UX-021), im Kern, an der Brücke und in der App. Der Stand ist in `main` seit dem 27.12.2026 (Pull Request 34) und auf Renes iPad seit dem 27.12.2026. Gesehen ist er im Simulator (iPad Air 11 Zoll, iOS 27) mit den gespeicherten Flügen, Flugzeugen und dem Logbuch, die dort lagen, im Hoch- und im Querformat, im Tag- und im Nachtstil. An den Rechnungen ist nichts geändert; `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. Was die App ablegt (Flüge, Flugzeuge, Logbuch), hat dasselbe Format wie vorher.

### Was jetzt wo steht

- **Seiten statt Blätter.** Flüge, Flugzeuge, Flugzeug, Beladeblatt, Checkliste, Logbuch, Eintrag, Einstellungen, NOTAM und Flugplan sind Seiten über dem Bereich, nicht mehr Blätter, die sich übereinander stapeln. Jede hat denselben Kopf: links „Zurück“, daneben die Überschrift (ein Substantiv) und darunter klein, wovon die Seite handelt; rechts oben „Menü“ am selben Platz wie überall. Unten links steht die Zeile mit Quelle und Stand, unten rechts die wichtigste Aktion in der Größe von „Weiter“.
- **Welche Seite offen ist, hält der Kern** (`ofd_core::pages`, Commands `page.open`, `page.back`, `page.close`). Flüge, Flugzeuge, Logbuch, Einstellungen, NOTAM und Flugplan stehen für sich: Wer eine öffnet, verlässt die Seiten davor, und „Zurück“ führt in den Bereich. Flugzeug, Beladeblatt, Checkliste und Eintrag sind Unterseiten: Sie legen sich über die Seite, von der sie geöffnet wurden, und „Zurück“ führt dorthin. Überschrift, Unterzeile und Hauptaktion jeder Seite nennt der Kern.
- **Die Hauptaktion je Seite:**

| Seite | Unten rechts |
| --- | --- |
| Flüge | Neuer Flug |
| Flugzeuge | Neues Flugzeug |
| Flugzeug | Sichern |
| Beladeblatt | Übernehmen (gesichert wird mit dem Flugzeug) |
| Checkliste | Sichern |
| Logbuch | Weitergeben (die Tabelle als CSV) |
| Eintrag | Sichern |
| NOTAM | Neu einlesen |
| Flugplan | Meldung kopieren |
| Nachbereitung | Ins Logbuch, ohne Eintrag zum letzten Flug: Logbuch |
| Einstellungen | keine |

- **Listen** (UX-020): In jeder Zeile steht, was sich tun lässt. Die Hauptaktion ist ein dunkler Knopf mit Wort, alles Weitere liegt hinter dem Knopf mit den drei Punkten. Löschen fragt nach und sagt, was verloren geht („Flug EDAZ → EDOJ löschen? Route und Eingaben des Flugs gehen verloren. Das lässt sich nicht zurücknehmen.“). Wischen nach links bietet dieselben Aktionen als Abkürzung. Was eine Zeile anbietet und wie die Rückfrage lautet, sagt der Kern (`pages::flight_row`, `aircraft_row`, `checklist_run_row`, `checklist_edit_row`, `log_row`):

| Liste | Knopf | Daneben | Hinter den drei Punkten | Marke |
| --- | --- | --- | --- | --- |
| Flüge | Öffnen | – | Duplizieren, Rückflug (ab zwei Wegpunkten), Löschen | „geöffnet“ am offenen Flug |
| Flugzeuge | Ändern | Wählen (nicht am gewählten) | Duplizieren, Löschen | „gewählt“ am Flugzeug des offenen Flugs |
| Checklisten (Blatt) | Öffnen | – | in der Planung: Ändern, Löschen | „als nächste dran“ wie bisher |
| Checklisten eines Flugzeugs (Seite Flugzeug) | Ändern | – | Nach oben, Nach unten, Löschen | – |
| Logbuch | Ändern | – | Löschen | „SIMULATION“ wie bisher |

- **Ändern mit Rückfrage.** Flugzeug, Beladeblatt, Checkliste und Eintrag haben einen Entwurf. Wer die Seite mit ungesicherten Eingaben verlässt, über „Zurück“, das Menü oder die Zeile mit den Quellen, wird gefragt: „Änderungen verwerfen?“ mit „Verwerfen“ und „Weiter bearbeiten“. Schließt der Kern die Seite von selbst (die App wechselt beim Losrollen in den Flug), bleibt der Entwurf liegen; die Seite sagt das beim nächsten Öffnen.
- **Nachbereitung** ist eine Seite über der Karte (`pages::debrief_page`, Command `debrief.describe`): Flugzeit, Strecke, Blockzeit und Landungen in einem Feld wie das Ergebnis der Planung, darunter die Uhrzeiten, der Eintrag im Logbuch mit dem, was daran offen ist („Der Startort fehlt im Eintrag“), und die Hinweise. „Ins Logbuch“ öffnet den Eintrag des letzten Flugs, „Alle Einträge“ das Logbuch. Rechts oben stehen „Karte“ und „Menü“; auf der Karte führt „Übersicht“ zurück (`debrief.view`).
- **Einstellungen** haben links die Abschnitte in fester Reihenfolge, rechts den gewählten: Daten, Wetter und NOTAM, Verkehrsempfänger, Luftraumwarnungen, Simulation, Quellen und Lizenzen, Über die App. Unter dem Namen eines Abschnitts steht sein Stand in wenigen Worten („5 Pakete, 2 veraltet“, „aus“, „mit Ton“). Reihenfolge und Namen stehen im Kern. Jede Datenquelle nennt Stand und Alter: die Pakete unter „Daten“, METAR und TAF, Höhenwind und NOTAM unter „Wetter und NOTAM“, und alle zusammen mit Lizenz und Namensnennung unter „Quellen und Lizenzen“. Der Höhenwind stand dort bisher nicht.
- **Der Kern schließt Seiten selbst,** wenn sie nicht mehr passen: beim Wechsel des Bereichs (auch beim Losrollen), beim Öffnen, Anlegen oder Duplizieren eines Flugs und wenn ein Tipp die Karte zu einem Ort führt. Wer einen Flug öffnet, steht danach in der Planung auf der Seite dieses Flugs, auch aus der Nachbereitung heraus. Ein gelöschtes Flugzeug nimmt seine Seite mit.
- **Checklisten** bleiben ein Blatt (sie bekommen ihren Platz mit Schritt 4). Ihre Zeilen haben aber schon „Öffnen“ und die drei Punkte, und „Neue Checkliste“ und „Ändern“ öffnen die Seite „Checkliste“; „Zurück“ führt von dort wieder zum Blatt.

### Nachbesserung: eine Art Knopf (27.12.2026)

Nach der Durchsicht von Schritt 3 nachgezogen. Die Bilder unten zeigen diesen Stand.

- **Drei Arten Knopf, mehr nicht.** Schwarz ist die Hauptaktion der Seite unten rechts und die Hauptaktion einer Zeile („Öffnen“, „Ändern“). Jede andere Aktion ist der graue Knopf mit Wort, wie „Wählen“ in der Liste der Flugzeuge. Rot ist die Schrift nur, wenn der Knopf etwas löscht oder verwirft („Leeren“, „Verwerfen“, „Zwischenlandung zurücknehmen“, der Papierkorb im Beladeblatt). Blaue Textknöpfe und blaue Kapseln gibt es nicht mehr: „Station hinzufügen“, „Punkt hinzufügen“, „Neue Checkliste“, „Meldung kopieren“, „Weitergeben“, „Als aufgegeben festhalten“, „Neu aufgegeben“, „Als bestätigt festhalten“, „Doch nicht aufgegeben“, „Angaben übernehmen“, „AIS-Portal der DFS öffnen“, „Alle Einträge“, „Ohne Flugzeug planen“, in den Einstellungen „Laden“, „Aktualisieren“, „Erneut versuchen“, „Alle fehlenden laden“, „NOTAM-Paket neu einlesen“, „Ganzen Flug simulieren“, „Ton probieren“, und in der Planung „Wechseln“, „Ändern“, „Flugzeug wählen“, „Zeigen“, „Umkehren“, „Höhenprofil ausklappen“, „Beladeblatt im Flugzeug anlegen“ und „Ändern“ am QNH.
- **Blau ist keine Farbe für Knöpfe und Zeichen mehr.** Die Zeichen in Listen und die kleinen Knöpfe in der Liste der Wegpunkte stehen in der Farbe der Schrift; die Nummer des nächsten Wegpunkts hat die Farbe der Route. Schalter bleiben grün.
- **„Ohne Flugzeug planen“ und „Doch nicht aufgegeben“ sind grau,** nicht rot: Keins von beiden löscht etwas.
- **Flugplan: ein Wort, „Meldung kopieren“.** Unten rechts steht es immer; in der Etappe nur, wenn der Flug mehrere Etappen hat.
- **Die Zeile des offenen Flugs und des gewählten Flugzeugs** hat einen Balken am linken Rand und eine Tönung, die sich im Tag- und im Nachtstil vom Feld abhebt.
- **Nachbereitung, „Eintrag im Logbuch“:** Was am Eintrag fehlt, steht mit dem Zeichen und der Stufe „Hinweis“ aus der Liste „Briefing“ da, nicht mehr mit einem leeren Kreis. Die Stufe sagt der Kern.

Nicht neu aufgenommen sind `c3-planung-leer`, `c3-planung-briefing`, `c3-planung-karte`, `c3-planung-ort`, `c3-seiten-flugzeug`, `c3-seiten-logbuch`, `c3-seiten-notam`, `c3-seiten-nachbereitung-karte` und `c3-seiten-nacht-quellen`: Auf ihnen steht keiner der geänderten Knöpfe; Zeichen in Listen, die dort noch blau sind, stehen in der App jetzt in der Farbe der Schrift.

### Bilder

Flüge, das Menü hinter den drei Punkten und die Rückfrage vor dem Löschen:

| Flüge | Drei Punkte | Löschen mit Rückfrage |
| --- | --- | --- |
| ![Flüge](img/c3-seiten-fluege.jpg) | ![Flüge, Menü der drei Punkte](img/c3-seiten-fluege-menue.jpg) | ![Rückfrage vor dem Löschen](img/c3-seiten-loeschen.jpg) |

Flugzeuge, die Angaben eines Flugzeugs und sein Beladeblatt:

| Flugzeuge | Flugzeug | Beladeblatt |
| --- | --- | --- |
| ![Flugzeuge](img/c3-seiten-flugzeuge.jpg) | ![Flugzeug](img/c3-seiten-flugzeug.jpg) | ![Beladeblatt, Stationen und Hüllkurve](img/c3-seiten-beladeblatt.jpg) |

Nachbereitung, ihre Karte und das Logbuch. Der letzte Flug im Simulator war ein kurzes Rollen ohne Start; deshalb fehlen Abheben und Aufsetzen, und am Eintrag sind Start- und Landeort offen:

| Nachbereitung | Karte der Nachbereitung | Logbuch |
| --- | --- | --- |
| ![Nachbereitung](img/c3-seiten-nachbereitung.jpg) | ![Karte der Nachbereitung mit „Übersicht“](img/c3-seiten-nachbereitung-karte.jpg) | ![Logbuch](img/c3-seiten-logbuch.jpg) |

Einstellungen, NOTAM und Flugplan. Die NOTAM im Bild sind erfunden (Paket „Nachgestellt“ aus `fixtures/notam/nms-nachgestellt.json`); nach den Aufnahmen ist das Paket wieder aus dem Simulator genommen:

| Einstellungen | NOTAM | Flugplan |
| --- | --- | --- |
| ![Einstellungen, Abschnitt Daten](img/c3-seiten-einstellungen.jpg) | ![NOTAM zum Flug](img/c3-seiten-notam.jpg) | ![Flugplan](img/c3-seiten-flugplan.jpg) |

Im Nachtstil:

| Flüge bei Nacht | Quellen und Lizenzen bei Nacht |
| --- | --- |
| ![Flüge im Nachtstil](img/c3-seiten-nacht-fluege.jpg) | ![Quellen und Lizenzen im Nachtstil](img/c3-seiten-nacht-quellen.jpg) |

Im Querformat stehen zwei Spalten nebeneinander:

![Flugzeug quer](img/c3-seiten-quer-flugzeug.jpg)

![Nachbereitung quer](img/c3-seiten-quer-nachbereitung.jpg)

![Einstellungen quer](img/c3-seiten-quer-einstellungen.jpg)

![Flugplan quer im Nachtstil](img/c3-seiten-quer-nacht-flugplan.jpg)

### Verzeichnis: Was die Bildschirme konnten und wo es jetzt steht

Durchgezählt an den Bildschirmen, wie sie nach Schritt 2 waren.

**Flüge** (Blatt)

| Nr. | Bisher | Jetzt |
| --- | --- | --- |
| 1 | Liste der Flüge mit Route, Flugzeug, Abflug und Stand (geplant oder geflogen) | Seite Flüge, dieselben Zeilen |
| 2 | Tipp auf die Zeile öffnet den Flug | Knopf „Öffnen“ in der Zeile |
| 3 | Marke „offen“ am offenen Flug | Marke „geöffnet“, die Zeile ist hinterlegt |
| 4 | Nach rechts wischen: „Noch einmal“ | drei Punkte: „Duplizieren“; auch beim Wischen nach links |
| 5 | Nach rechts wischen: „Rückflug“ | drei Punkte: „Rückflug“, ab zwei Wegpunkten; auch beim Wischen |
| 6 | Nach links wischen: „Löschen“, sofort | drei Punkte: „Löschen“, mit Rückfrage; auch beim Wischen |
| 7 | „Neuer Flug“ | Knopf unten rechts |
| 8 | „Schließen“ | „Zurück“ |

**Flugzeuge** (Blatt)

| Nr. | Bisher | Jetzt |
| --- | --- | --- |
| 1 | Liste der Flugzeuge mit Zahlen, Reserve und Stand; Haken am gewählten | Seite Flugzeuge, dieselben Zeilen; Marke „gewählt“, die Zeile ist hinterlegt |
| 2 | Tipp auf die Zeile wählt das Flugzeug und schließt das Blatt | Knopf „Wählen“ in der Zeile; führt danach zurück |
| 3 | Nach links wischen: „Ändern“ | Knopf „Ändern“ in der Zeile; öffnet die Seite Flugzeug |
| 4 | Nach links wischen: „Duplizieren“ | drei Punkte: „Duplizieren“; auch beim Wischen |
| 5 | Nach links wischen: „Löschen“, sofort | drei Punkte: „Löschen“, mit Rückfrage; auch beim Wischen |
| 6 | „Flugzeug anlegen“ | „Neues Flugzeug“ unten rechts; ein neu angelegtes ist danach gewählt, wie bisher |
| 7 | „Ohne Flugzeug planen“ | grauer Knopf unter der Liste, wie bisher nur mit gewähltem Flugzeug |
| 8 | „Schließen“ | „Zurück“ |

**Flugzeug ändern** (Blatt über dem Blatt Flugzeuge, mit Beladeblatt und Checklisten als weiteren Ebenen)

| Nr. | Bisher | Jetzt |
| --- | --- | --- |
| 1 | Name, Kennzeichen, Art | Seite Flugzeug, „Flugzeug“ |
| 2 | Einheit des Fahrtmessers; Reisegeschwindigkeit, Verbrauch, Tankinhalt, Reserve | „Werte aus dem Flughandbuch“ |
| 3 | Steig- und Sinkflug: Raten, Geschwindigkeiten, Verbrauch | „Steig- und Sinkflug“ |
| 4 | Kraftstoff für Anlassen und Rollen, VS0 | „Rollen und Überziehen“ |
| 5 | Schalter „Beladeblatt“ | „Masse und Schwerpunkt“, mit einer Zeile, was das Beladeblatt schon enthält |
| 6 | „Beladeblatt bearbeiten“: Einheiten, Massen, Stationen, Kraftstoff, Hüllkurve | Knopf „Ändern“ öffnet die Seite Beladeblatt; unten rechts „Übernehmen“ |
| 7 | Station oder Punkt der Hüllkurve entfernen: nach links wischen | Knopf mit dem Papierkorb in der Zeile; Wischen bleibt |
| 8 | Reihenfolge der Stationen und Punkte: Zeile halten und ziehen | wie bisher |
| 9 | Checklisten des Flugzeugs: Liste; Tipp ändert | Seite Flugzeug, „Checklisten“: Knopf „Ändern“ je Zeile |
| 10 | Checkliste anlegen | „Neue Checkliste“ |
| 11 | Reihenfolge der Checklisten: halten und ziehen | drei Punkte: „Nach oben“, „Nach unten“ |
| 12 | Checkliste löschen: nach links wischen, sofort | drei Punkte: „Löschen“, mit Rückfrage; auch beim Wischen |
| 13 | Checkliste: Name, Art, Punkte; „Sichern“ | Seite Checkliste; „Sichern“ unten rechts |
| 14 | „Sichern“ und „Abbrechen“ oben | „Sichern“ unten rechts; „Zurück“ fragt, wenn etwas ungesichert ist |
| 15 | Fehler beim Sichern steht im Blatt | steht oben auf der Seite |

**Checklisten** (Blatt, bleibt bis Schritt 4)

| Nr. | Bisher | Jetzt |
| --- | --- | --- |
| 1 | Liste nach Notfall und Normal; Tipp öffnet die Checkliste zum Abhaken | Knopf „Öffnen“ in der Zeile; das Abhaken ist unverändert |
| 2 | „Alle Haken zurücknehmen“ | wie bisher |
| 3 | „Checklisten anlegen und ändern“ führte zur Liste der Checklisten des Flugzeugs | „Neue Checkliste“ im Blatt und drei Punkte je Zeile („Ändern“, „Löschen“), beides nur in der Planung; die Reihenfolge ändert man auf der Seite Flugzeug |

**Nachbereitung** (Feld links über der Karte)

| Nr. | Bisher | Jetzt |
| --- | --- | --- |
| 1 | Flugzeit, Strecke, Blockzeit, Landungen | Seite Nachbereitung, das Feld oben |
| 2 | Losrollen, Abheben, Aufsetzen, Stillstand, Beendet, Strecke mit Rollen | „Zeiten“, mit Ortszeit und UTC |
| 3 | Marke „SIMULATION“ | „Simulation“ in der Unterzeile und ein Satz unter „Hinweise“ |
| 4 | Hinweis „Das Abheben hat die App nicht gesehen“; „Gerechnet aus den Positionen“ | unter dem Wert im Feld und unter „Hinweise“ |
| 5 | „Noch kein Flug“ | Unterzeile „Noch kein Flug beendet“, das Feld zeigt „kein Flug“ |
| 6 | Knopf „Logbuch“ | „Ins Logbuch“ unten rechts (der Eintrag des Flugs), „Alle Einträge“ im Abschnitt „Eintrag im Logbuch“; ohne Eintrag heißt der Knopf „Logbuch“. Das Menü der Nachbereitung führt weiter zum Logbuch |
| 7 | Karte daneben sichtbar | „Karte“ rechts oben, „Übersicht“ führt zurück |

Neu ist dort der Abschnitt „Eintrag im Logbuch“ mit dem, was am Eintrag offen ist.

**Logbuch** (Blatt, mit dem Eintrag als weiterem Blatt)

| Nr. | Bisher | Jetzt |
| --- | --- | --- |
| 1 | Summen: Flüge, Flugzeit, Blockzeit, Landungen | Seite Logbuch, das Feld oben |
| 2 | Liste der Flüge, der jüngste zuerst, mit Zeiten, Orten, Pilot, Bemerkungen, „SIMULATION“ | dieselben Zeilen |
| 3 | Tipp auf die Zeile ändert den Eintrag | Knopf „Ändern“; öffnet die Seite Eintrag |
| 4 | Nach links wischen: „Löschen“, sofort | drei Punkte: „Löschen“, mit Rückfrage; auch beim Wischen |
| 5 | „Als Tabelle weitergeben (CSV)“ | „Weitergeben“ unten rechts |
| 6 | Eintrag: Start, Landung, Landungen, Pilot, Bemerkungen; „Sichern“, „Abbrechen“ | Seite Eintrag; rechts daneben, was gemessen ist; „Sichern“ unten rechts |
| 7 | „Fertig“ | „Zurück“ |

**Einstellungen** (Bildschirm „Daten“)

| Nr. | Bisher | Jetzt |
| --- | --- | --- |
| 1 | „Auf dem Gerät“: Pakete mit Stand, Alter, Quellen | Daten |
| 2 | „Auf der Ablage“: Laden, Aktualisieren, Fortschritt, „Erneut versuchen“, „Alle fehlenden laden“ | Daten |
| 3 | „Position“: Schalter „Simulation“, „Ganzen Flug simulieren“ | Simulation; „Ganzen Flug simulieren“ schließt die Seite wie bisher |
| 4 | „Wetter“: Bestand und Abruf von METAR und TAF | Wetter und NOTAM, „METAR und TAF“ |
| 5 | „NOTAMs“: Stand, „NOTAM-Paket neu einlesen“ | Wetter und NOTAM, „NOTAM“ |
| 6 | „Verkehrsempfänger“: Schalter, FLARM über TCP, Stand des Empfängers, Ziele | Verkehrsempfänger |
| 7 | „Luftraumwarnungen“: Zeiten der Stufen, Abstand nach oben und unten, Warnton, „Ton probieren“ | Luftraumwarnungen |
| 8 | „Quellen“: Zeile der Karte, Quellen der Pakete mit Lizenz und Namensnennung, METAR und TAF, Radar, NOTAM | Quellen und Lizenzen; dazu der Höhenwind und der Stand des Abrufs von METAR und TAF |
| 9 | „Über“: Version des Kerns, „Entwicklungsstand“ | Über die App |
| 10 | Tipp auf die Zeile mit den Quellen auf der Karte öffnet den Bildschirm bei „Quellen“ | öffnet die Einstellungen im Abschnitt „Quellen und Lizenzen“, von jeder Seite aus |
| 11 | Beim Start ohne Daten öffnet sich der Bildschirm von selbst | es öffnen sich die Einstellungen im Abschnitt „Daten“ |
| 12 | „Fertig“ | „Zurück“ |

Neu ist unter „Wetter und NOTAM“ der Stand des Höhenwinds.

**NOTAM zum Flug** (Blatt)

| Nr. | Bisher | Jetzt |
| --- | --- | --- |
| 1 | Zeitfenster des Flugs; Hinweis, wenn nichts geladen oder der Stand veraltet ist | Seite NOTAM, oben |
| 2 | NOTAM nach Startplatz, Zielplatz, Route, Gebiet und „voraussichtlich ohne Bedeutung“ | dieselben Gruppen |
| 3 | Quelle der NOTAMs mit Abruf und Alter | am Ende der Seite und in der Zeile unten links |
| 4 | Neu einlesen beim Öffnen | wie bisher, dazu „Neu einlesen“ unten rechts und alle 30 Sekunden, solange die Seite offen ist |
| 5 | „Fertig“ | „Zurück“ |

**Flugplan** (Blatt)

| Nr. | Bisher | Jetzt |
| --- | --- | --- |
| 1 | Je Etappe die Felder des Formulars, was fehlt, die Meldung | Seite Flugplan, links |
| 2 | „Meldung kopieren“ und „Weitergeben“ je Etappe | „Meldung kopieren“ unten rechts für die erste Etappe, die noch nicht aufgegeben ist; bei mehreren Etappen steht der Knopf auch in jeder Etappe. „Weitergeben“ je Etappe wie bisher |
| 3 | „Als aufgegeben festhalten“, „Neu aufgegeben“, „Als bestätigt festhalten“, „Doch nicht aufgegeben“ | wie bisher, je Etappe |
| 4 | Angaben zum Flug: Personen an Bord, Ausweichplätze, Bemerkungen | rechts |
| 5 | Pilot: Name, Telefon | rechts |
| 6 | Flugzeug: Typ, Muster, Wirbelschleppenkategorie, Ausrüstung, Farbe, Notausrüstung | rechts |
| 7 | „Angaben übernehmen“ | wie bisher |
| 8 | „Aufgeben“: Hinweise, „AIS-Portal der DFS öffnen“ | links unter den Etappen |
| 9 | „Fertig“ übernimmt die Angaben und schließt; lehnt der Kern etwas ab, bleibt das Blatt offen | „Zurück“ tut dasselbe, ebenso jeder andere Weg von der Seite weg |

### Abweichungen von der Vorgabe und Auslegungen

- **Über einer Seite steht rechts oben nur „Menü“.** Die Regel oben nennt zwei Knöpfe. „Ebenen“ gehört zur Karte, und „Karte“ gibt es nur dort, wo eine Karte zum Inhalt gehört: in der Planung und in der Nachbereitung. Auf deren Karte stehen drei Knöpfe („Plan“ oder „Übersicht“, „Ebenen“, „Menü“).
- **Jede Seite über einem Bereich hat „Zurück“,** auch Flüge, Flugzeuge, Logbuch, Einstellungen, NOTAM und Flugplan. Die Vorgabe nennt „Zurück“ für Unterseiten; ohne ihn käme man von diesen Seiten nur über das Menü weg.
- **Drei Seiten mehr als genannt:** Beladeblatt, Checkliste und Eintrag. Sie waren Blätter über Blättern.
- **Ein Abschnitt mehr in den Einstellungen:** „Luftraumwarnungen“, nach „Verkehrsempfänger“. Die Vorgabe nennt ihn nicht, die Schwellen und der Ton standen aber schon in „Daten“.
- **Einstellungen ohne Hauptaktion.** Jeder Schalter wirkt sofort; die Aktionen der Abschnitte („Alle fehlenden laden“, „NOTAM-Paket neu einlesen“, „Ganzen Flug simulieren“) stehen in ihrem Abschnitt.
- **Flugzeuge: zwei sichtbare Knöpfe je Zeile.** „Ändern“ ist der Knopf mit Wort, „Wählen“ steht daneben, weil beides gleich oft gebraucht wird. „Wählen“ führt wie bisher zurück.
- **Checklisten bleiben ein Blatt.** (Mit Schritt 4 erledigt: Sie sind ein Blatt im Aufbau aller Blätter, siehe unten.) Die Zeilen haben die neuen Knöpfe; verschieben lässt sich dort nichts, weil das Blatt nach Notfall und Normal ordnet und ein Schritt über diese Grenze nichts zeigte. Die Reihenfolge ändert man auf der Seite Flugzeug.
- **Beladeblatt: „Übernehmen“ statt „Sichern“.** Das Beladeblatt gehört zum Entwurf des Flugzeugs; gesichert wird beides mit „Sichern“ auf der Seite Flugzeug. „Zurück“ im Beladeblatt fragt und stellt den Stand vor dem Öffnen wieder her.
- **Nachbereitung: „Ins Logbuch“ öffnet den Eintrag des letzten Flugs,** nicht die Liste; die Liste steht eine Zeile darüber („Alle Einträge“) und im Menü. Ohne Eintrag heißt der Knopf „Logbuch“.
- **Logbuch: unten rechts „Weitergeben“.** Die Vorgabe nennt für das Logbuch keine Aktion; die Tabelle ist die einzige, die für das ganze Logbuch gilt.
- **NOTAM: unten rechts „Neu einlesen“.** Auch hier nennt die Vorgabe nichts.
- **Flugplan: „Meldung kopieren“ unten rechts kopiert die Meldung der ersten Etappe, die noch nicht aufgegeben ist.** Bei einem Flug mit einer Etappe steht der Knopf nur dort; bei mehreren hat ihn auch jede Etappe.
- **Seiten decken die Karte ganz,** auch im Flug. (Seit Schritt 4 ist im Flug nur noch „Einstellungen“ eine Seite, siehe unten.) Im Flug ist über das Menü nur „Einstellungen“ als Seite erreichbar; Meldungen (Warnungen, Hinweise) stehen auf jeder Seite oben, und beim Losrollen schließt der Kern die Seite. Kommt oder geht eine Meldung, während die Seite offen ist, soll ihr Inhalt nicht springen (UX-042, noch nicht gebaut).
- **Rückfragen sind Dialoge des Systems** in der Mitte des Bildschirms, nicht Felder der App.
- **„Rückflug“ gibt es erst ab zwei Wegpunkten.** Vorher stand er an jedem Flug.
- **Startargument.** `-ofdLogbook YES` ist durch `-ofdPage logbook` ersetzt, siehe unten.

### Was beim Ansehen auffiel

- **Das Startargument `-ofdLogbook YES` verdeckte das gespeicherte Logbuch.** Es hieß wie der Schlüssel, unter dem die App das Logbuch ablegt; mit ihm las die App „YES“ statt des Logbuchs und meldete „Das Logbuch ließ sich nicht lesen“. Das Argument gibt es nur im Debug-Build, und das gespeicherte Logbuch blieb unberührt, solange in so einem Start kein Flug dazukam. Es heißt jetzt `-ofdPage logbook`. Der Fehler bestand seit M11; einen Test dafür gibt es nicht, weil die Startargumente der App keine Tests haben.
- **„Sichern“ las sich für VoiceOver als „ausgewählt“,** weil ein Haken im Knopf steht. Behoben: Das Zeichen im Knopf ist für VoiceOver nicht da.
- **Unter dem offenen Menü lag die Seite für VoiceOver weiter da;** die Elemente der Seite kamen unter dem Finger vor denen des Menüs. Behoben: Solange „Menü“ offen ist, ist die Seite darunter für VoiceOver ausgeblendet. Dasselbe gilt jetzt für die Seite Planung.
- **„Zurück“ von der Seite „Checkliste“ fand das Blatt „Checklisten“ nicht wieder,** wenn darunter noch eine andere Seite offen war. Behoben.
- **Im Hochformat stand der Eintrag im Logbuch auf der Seite Nachbereitung ganz unten** hinter den Hinweisen. Er steht jetzt gleich unter den Zeiten.
- **Mit dem erfundenen NOTAM-Paket zeigte das Briefing ein Problem** (Piste in Schönhagen geschlossen). Das gehört zu den erfundenen NOTAM und ist mit dem Paket wieder weg.
- **Die hinterlegte Zeile des offenen Flugs** war im Nachtstil nur schwach zu sehen. Behoben mit der Nachbesserung unten: Sie hat einen Balken am linken Rand und eine kräftigere Tönung.
- **Durchprobiert im Simulator:** Flug öffnen und der Weg zurück in die Planung; Flug löschen mit Rückfrage; Flugzeug ändern, Rückfrage bei „Zurück“ und beim Wechsel über das Menü; Beladeblatt öffnen und übernehmen; Checkliste aus dem Blatt anlegen und zurück; „Wechseln“ und „Ändern“ aus dem Schritt Flugzeug; die Abschnitte der Einstellungen; „Ins Logbuch“ und der Eintrag; Karte und „Übersicht“ in der Nachbereitung.

### Was fehlt oder offen ist

- **Auf dem iPad** hat den Stand noch niemand gesehen.
- **In `main`** seit dem 27.12.2026 (Pull Request 34).
- **VoiceOver:** Jeder Knopf einer Zeile nennt, wovon er handelt („Öffnen: EDAZ → EDOJ“, „Weitere Aktionen: Zweisitzer (D-ETWO)“); der offene Flug und das gewählte Flugzeug sind als ausgewählt gekennzeichnet. Geprüft über die Liste der Elemente im Simulator, nicht mit eingeschaltetem VoiceOver.
- **Die Anordnung misst kein automatischer Test.** Welche Seite offen ist, was im Kopf steht, was eine Zeile anbietet und was die Nachbereitung zeigt, prüfen die Tests `ux_020_…` und `ux_021_…` im Kern und an der Brücke; dass es richtig sitzt, zeigen die Bilder. Die Rückfrage „Änderungen verwerfen?“ und die Entwürfe leben in der App und haben keinen Test.
- **Mit eingeblendeter Bildschirmtastatur** hat die Seiten noch niemand gesehen; der Simulator hatte die Tastatur des Mac. Zeile und Knopf unten weichen dann.
- **Nachbereitung mit einem ganzen Flug** (Start und Landung an Flugplätzen) ist am Bildschirm nicht aufgenommen; die Tests `ux_021_debrief_page_after_a_flight` und `ux_021_debrief_page_after_taxiing` prüfen beide Fälle.
- **Echte NOTAM** sind auf der neuen Seite nicht angesehen worden, nur die erfundenen.
- **Die Wortwahl** der neuen Wörter (Tabelle oben, dazu „Zurück“, „Übersicht“, „Wählen“, „Übernehmen“, „Neu einlesen“, „Alle Einträge“, „Änderungen verwerfen?“) hat Rene noch nicht bestätigt.
- **Blätter über der Karte** (Flugplatz, Nearest, „Was ist hier“, Navlog und Checklisten im Flug) sahen mit Schritt 3 aus wie bisher; sie sind mit Schritt 4 gebaut, siehe unten.

## Stand: Schritt 4 ist gebaut (27.12.2026)

Gebaut ist „Blätter über der Karte, Route im Flug ändern“ (UX-030 und UX-031), im Kern, an der Brücke und in der App. Der Stand ist seit dem 27.12.2026 in `main` (Pull Request 35, mit der Nachbesserung unten) und auf Renes iPad seit dem 27.12.2026. Gesehen ist er im Simulator (iPad Air 11 Zoll, iOS 27) mit dem gespeicherten Flug EDAZ → EDAK → EDDC und der laufenden Simulation dieses Flugs, im Hoch- und im Querformat, im Tag- und im Nachtstil. `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. Was die App ablegt, hat dasselbe Format wie vorher.

### Was jetzt wo steht

- **Ein Blatt für alles über der Karte.** Flugplatz, „Nächste Flugplätze“, „Was ist hier“, Navlog, Checklisten und die einzelne Checkliste öffnen sich von unten im selben Aufbau: links die Überschrift, klein darunter, wovon das Blatt handelt (die Route, der Fortschritt der Checkliste, die Koordinaten), rechts „Niedriger“, „Höher“ und „Schließen“ in der Größe eines Felds. Liegt ein Blatt über einem anderen, steht links „Zurück“. Die Blätter des Systems mit ihrem eigenen Kopf gibt es dafür nicht mehr.
- **Welches Blatt offen ist und wie hoch, hält der Kern** (`ofd_core::sheets`, Commands `sheet.open`, `sheet.back`, `sheet.close`, `sheet.height`). „Nächste Flugplätze“, Navlog und Checklisten stehen für sich: Wer eines öffnet, schließt, was offen war. Flugplatz, „Was ist hier“ und die einzelne Checkliste legen sich über das sichtbare Blatt, und „Zurück“ führt dorthin. Die Überschrift und die Zeile darunter nennt der Kern. Die Höhe gehört zur Art des Blatts und bleibt, bis der Pilot sie ändert.
- **Drei Höhen, keine deckt die Karte zu.** Im Hochformat nimmt ein Blatt über der Karte 26, 36 oder 46 Prozent der Bildschirmhöhe ein, im Querformat, wo es neben der Karte steht, 34, 48 oder 70 Prozent (siehe „Nachbesserung“ unten). „Was ist hier“ öffnet sich niedrig, damit der angetippte Ort darüber zu sehen ist, die anderen in der mittleren Höhe. Die Grenzen von 46 und 70 Prozent stehen im Kern und haben einen Test. Im Hochformat haben in der mittleren Höhe auf dem iPad mit 11 Zoll darüber die Flugdaten und drei Meldungen Platz; in der höchsten die Flugdaten, eine Meldung und die Zeile mit der Zahl der übrigen. Wie hoch ein Blatt wirklich wird, rechnet der Kern aus dem Platz, den die App ausmisst (`room_over_sheet`): Es wird niedriger, bevor es die Flugdaten oder eine Luftraummeldung verdrängt (schmales Fenster, ausgeklapptes Höhenprofil, Tastatur). Am Kopf lässt sich das Blatt auch ziehen; die Knöpfe sind der Weg, der immer geht.
- **Die Karte um das eigene Flugzeug bleibt sichtbar.** Im Hochformat geht das Blatt über die ganze Breite; darüber bleibt ein Streifen von 236 Punkten, in dem das Flugzeug steht, und die Karte rückt so, dass es dort steht: 148 Punkte über dem Blatt, über der Zeile mit Quelle und Stand. Im Querformat steht das Blatt 600 Punkte breit unten links, und die Karte rückt nach rechts, sodass das Flugzeug in der Mitte des freien Teils steht. Unter „Was ist hier“ rückt die Karte nur so weit wie nötig, damit der angetippte Ort nicht aus dem Bild läuft. Die Zeile mit Quelle und Stand und der Knopf „Nearest“ stehen über dem Blatt (hoch) oder rechts daneben (quer); das Band mit dem Höhenprofil bleibt darunter.
- **Meldungen bleiben darüber lesbar.** Die Meldungen stehen links oben wie immer. Wie viele Felder über dem Blatt Platz haben, rechnet der Kern; was nicht passt, steht hinter „n weitere Meldungen“, die wichtigste zuerst (UX-003). Eine Meldung zu einem Luftraum wird über einem offenen Blatt nie zusammengefasst (siehe „Nachbesserung“ unten). Die Spalte neben der Karte, in der im Hochformat die dritte Zeile einer Meldung abgeschnitten war, gibt es nicht mehr: Die Felder der Meldungen haben wieder ihre volle Breite.
- **Blätter folgen dem Bereich.** Navlog und „Nächste Flugplätze“ gibt es als Blatt nur im Flug (in der Planung steht das Navlog auf der Seite Planung, und Direct-To gibt es nur im Flug). Flugplatz, „Was ist hier“ und die Checklisten gibt es in jedem Bereich. Beim Wechsel des Bereichs schließt der Kern, was es dort nicht gibt; eine offene Checkliste bleibt beim Losrollen stehen. Eine gelöschte Checkliste nimmt ihr Blatt mit, und wer die Marke von „Was ist hier“ wegnimmt, schließt dessen Blatt.
- **Eine Seite liegt über jedem Blatt.** Eine Seite, die für sich steht (Einstellungen, Flüge), schließt die Blätter. Unter einer Unterseite bleibt das Blatt liegen: „Neue Checkliste“ und „Ändern“ öffnen die Seite „Checkliste“, und „Zurück“ führt wieder zum Blatt. Ein neues Blatt schließt die Seiten.
- **Über der Seite Planung und der Seite Nachbereitung ist ein Blatt höher** (40, 60 oder 80 Prozent): Dort gibt es keine Karte, die sichtbar bleiben muss. Über der Karte der Planung gilt die Grenze wie im Flug. Auch das entscheidet der Kern und hat einen Test.
- **Route im Flug ändern** (UX-031). Im Blatt „Navlog“ steht im Flug oben die Route mit einer Zeile je Wegpunkt: „Info“ (bei Flugplätzen), „Direct-To“ und „Entfernen“. Unter den Wegpunkten stehen „Zeigen“ und „Einfügen“; „Einfügen“ öffnet eine Suche in derselben Zeile und setzt den gewählten Punkt voraus in die Route. Dasselbe geht mit einem Tipp auf die Karte: „Was ist hier“ und das Blatt eines Flugplatzes haben im Flug „Direct-To“ und „Einfügen“. Alles sind Commands im Kern (`route.remove`, `route.insert-ahead`, `route.direct-to`, `route.undo`); was eine Zeile anbietet, nennt der Kern (`ofd_core::route_changes`).
- **Die Regeln dazu:** Entfernen lässt sich nur, was voraus liegt (der nächste Wegpunkt und alles dahinter), und nur solange die Route danach noch ein Leg hat. Ein neuer Wegpunkt kommt dorthin, wo der Umweg am kleinsten ist; zur Wahl stehen die Legs ab dem zum nächsten Wegpunkt, und in diesem zählt der Weg von der eigenen Position. Direct-To führt von der eigenen Position zum Wegpunkt; was von der Route dahinter liegt, bleibt. Eine Zwischenlandung an einem entfernten oder übersprungenen Wegpunkt entfällt mit ihm.
- **„Rückgängig“.** Nach jeder Änderung steht fest über der Liste des Navlogs „Route geändert“ mit dem, was geändert wurde („EDAK entfernt“, „EDOJ eingefügt“, „Direct-To EDDC“), und dem Knopf „Rückgängig“. Er stellt die Route, die Zwischenlandungen, den nächsten Wegpunkt und das Navlog genau so wieder her, wie sie vor der Änderung waren. Ist das Navlog nicht zu sehen, steht dasselbe zwei Minuten lang als Meldung mit dem Knopf „Rückgängig“ links oben; so lässt sich auch ein Direct-To aus „Nächste Flugplätze“ mit einem Tipp zurücknehmen. Im Navlog bleibt „Rückgängig“ stehen, bis die nächste Änderung kommt; mehrere Änderungen lassen sich nacheinander zurücknehmen (bis zu 16).
- **Eine Änderung im Flug wirkt sofort auf das, was aus der Route gerechnet wird:** das Navlog, das Höhenprofil und die Lufträume entlang der Route (für Navlog und Lufträume gibt es Tests, das Höhenprofil ist am Bildschirm gesehen). Die Luftraumwarnung selbst hängt nicht an der Route, sondern an Position und Kurs; daran ist nichts geändert.
- **Das QNH** steht im Blatt „Navlog“ ganz oben mit Wert, Herkunft und „Ändern“, über der Route. Flugzeit, Blockzeit und die Uhrzeiten stehen unter „Laufender Flug“ weiter unten.
- **Knöpfe in den Blättern** folgen der Regel aus der Nachbesserung zu Schritt 3: Schwarz ist die eine Hauptaktion („Bestätigen“ in der Checkliste, „Direct-To“ im Blatt Flugplatz und in „Was ist hier“, in der Planung „Zur Route“), grau ist der Rest („Info“, „Einfügen“, „Zeigen“, „Rückgängig“, „Ändern“), rot ist die Schrift nur bei dem, was etwas wegnimmt („Entfernen“, „Haken zurücknehmen“).

### Nachbesserung: Höhe im Querformat, Luftraummeldung, Flugzeug frei (27.12.2026)

Nach der Durchsicht von Schritt 4 sind drei Dinge geändert. Die Regeln stehen im Kern und haben Tests; die App misst nur den Platz aus.

- **Im Querformat ist das Blatt höher: 34, 48 oder 70 Prozent** der Bildschirmhöhe statt 26, 36, 46. Dort steht es neben der Karte, und die Karte rechts bleibt in voller Höhe frei; die Grenze gilt deshalb nur dem Platz für die Meldungen darüber. In der mittleren Höhe zeigt das Navlog jetzt das QNH, die Überschrift der Route und zwei Wegpunkte, Nearest vier Plätze. Vorgeschlagen waren 40, 55 und 70 Prozent; mit 55 blieb auf dem iPad mit 11 Zoll über dem Blatt nur ein Feld für Meldungen, mit 48 sind es zwei, und in der niedrigen Stellung mit 34 Prozent stehen alle drei Meldungen des Beispielflugs einzeln da. Im Hochformat bleibt es bei 26, 36, 46.
- **Eine Luftraummeldung wird über einem offenen Blatt nie zusammengefasst oder verdeckt.** Das gilt für jede Meldung, die von einem Luftraum handelt, vor dem der Kern warnt (Warnung, Vorsicht, Hinweis; auch die bestätigte). Sie bekommt ihr Feld vor allen anderen Meldungen (`fit_over_sheet`); was sonst keinen Platz hat, nennt die Zeile „n weitere Meldungen“. Reicht der Platz über dem Blatt dafür nicht, wird das Blatt niedriger, nicht die Meldung kleiner (`room_over_sheet`): Es lässt so viele Felder frei, wie es Luftraummeldungen gibt, dazu eines für die Zeile mit den übrigen. Niedriger als sein Kopf wird das Blatt nicht; gäbe es so viele Luftraummeldungen, dass sie auch darüber nicht alle Platz haben, bleiben die wichtigsten stehen, und die Zeile mit den übrigen hat die Farbe der wichtigsten verborgenen.
- **Was daraus folgt:** Im Querformat ist das Blatt in der höchsten Stellung nur dann 70 Prozent hoch, wenn nichts oder nur eine Meldung ansteht. Mit einer Luftraummeldung und weiteren Meldungen, wie im Beispielflug, ist es so hoch wie in der mittleren Stellung; mit dem Band des Höhenprofils darunter sind das auf dem iPad mit 11 Zoll rund 390 Punkte. „Höher“ ändert dann nichts, bis die Meldungen weniger werden.
- **Im Querformat reichen die Meldungen bis zum Blatt,** nicht nur bis zur Mitte des Bildschirms: Links neben der Karte verdecken sie das Flugzeug nicht. Im Hochformat enden sie weiter an der Mitte und über dem Streifen des Flugzeugs.
- **Im Hochformat steht das eigene Flugzeug frei über der Zeile mit Quelle und Stand.** Die Karte rückt es 148 Punkte über das Blatt (vorher 100); die Zeile der Quelle ist bis zu zwei Zeilen hoch und endete vorher knapp unter dem Zeichen, auf der Beschriftung des Platzes. Der Streifen über dem Blatt, über dem die Meldungen enden, ist dafür 236 statt 200 Punkte hoch.
- **Karte und Rahmen rechnen mit derselben Höhe.** Vorher rückte die Karte nach der Höhe, die die Stellung nennt, auch wenn die App das Blatt gekürzt hatte. Beide fragen jetzt dieselbe Rechnung (`SheetLayout`, im Kern `room_over_sheet`).
- **Tests:** `ux_030_an_airspace_message_is_never_folded_over_a_sheet` (der Fall aus der Durchsicht: Navlog im Querformat in der höchsten Stellung, dazu eine Luftraumwarnung vor der Kontrollzone Leipzig, „Simulation“ und „Luftfahrtdaten sind 29 Tage alt“; das Blatt wird niedriger, die Warnung steht da, auch bestätigt), `ux_030_airspace_messages_stay_over_a_sheet`, `beside_the_map_a_sheet_is_higher`, `a_sheet_gives_way_to_the_fields_above_it`, `over_the_map_messages_end_at_its_middle` im Kern und der Test an der Brücke.

### Im Flug: Blatt oder Seite

Im Flug deckt nichts mehr die Karte ganz zu, wofür es ein Blatt gibt. Das Menü im Flug hat neben den drei Bereichen genau drei Zeilen:

| Im Flug erreichbar | Als | Weg |
| --- | --- | --- |
| Navlog mit QNH, Route ändern | Blatt | Menü, „Navlog“ |
| Checklisten, einzelne Checkliste | Blatt | Menü, „Checklisten“ |
| Nächste Flugplätze | Blatt | Knopf „Nearest“ |
| Flugplatz | Blatt | „Info“ in Nearest, im Navlog und in „Was ist hier“ |
| Was ist hier | Blatt | Tipp auf die Karte |
| QNH ändern | Dialog des Systems über der Karte | Tipp auf das Feld Flugdaten oder „Ändern“ im Navlog |
| Ebenen, Menü | Feld rechts oben | wie bisher |
| Einstellungen | Seite | Menü, „Einstellungen“; Tipp auf die Zeile mit Quelle und Stand |

**Einstellungen** bleiben die einzige Seite, die im Flug die Karte zudeckt. Das ist vertretbar, weil dort im Flug nichts zu tun ist, was zum Fliegen gehört: Pakete laden, Schwellen der Warnungen, Empfänger, Quellen und Lizenzen. Wer sie trotzdem öffnet, sieht oben auf der Seite dieselben Meldungen wie über der Karte, eine Luftraumwarnung zuerst und in ihrer Farbe; der Warnton ist davon unabhängig. Das Bild unten zeigt die Seite im Flug beim Anflug auf die Kontrollzone Leipzig in 2000 ft mit der roten Warnung.

**NOTAM und Flugplan** sind im Flug nicht als Seite erreichbar: Beide öffnen sich aus dem Schritt „Briefing“ der Planung. Die NOTAM zu einem Platz stehen im Flug im Blatt des Flugplatzes, die zu einem Ort in „Was ist hier“. **Flüge, Flugzeuge und Logbuch** stehen im Flug nicht im Menü (so seit Schritt 1); wer sie braucht, wechselt den Bereich.

### Bilder

Alle im Flug mit laufender Simulation aufgenommen, außer dem letzten.

Hochformat, Tag: Navlog in der mittleren Höhe mit dem QNH oben und der Route; darüber die Flugdaten und drei Meldungen, die Meldung zum Luftraum mit allen drei Zeilen. Das Flugzeug steht frei über der Zeile mit Quelle und Stand.

![Navlog als Blatt](img/c3-blatt-navlog.jpg)

Nach „Entfernen“ von EDAK: „Route geändert“ mit „Rückgängig“ fest über der Liste. Nach dem Schließen steht dasselbe als Meldung.

![Navlog nach einer Änderung](img/c3-blatt-navlog-geaendert.jpg)
![Meldung mit „Rückgängig“](img/c3-blatt-rueckgaengig-meldung.jpg)

Nächste Flugplätze, und der Flugplatz darüber mit „Zurück“:

![Nächste Flugplätze](img/c3-blatt-nearest.jpg)
![Flugplatz](img/c3-blatt-flugplatz.jpg)

„Was ist hier“ nach einem Tipp auf die Karte, niedrig, mit der Marke am Ort:

![Was ist hier](img/c3-blatt-was-ist-hier.jpg)

Checklisten und eine Checkliste; die nächste Liste und der nächste Punkt sind hinterlegt:

![Checklisten](img/c3-blatt-checklisten.jpg)
![Checkliste](img/c3-blatt-checkliste.jpg)

Nacht:

![Navlog im Nachtstil](img/c3-blatt-nacht-navlog.jpg)
![Checkliste im Nachtstil](img/c3-blatt-nacht-checkliste.jpg)

Querformat: Das Blatt steht unten links, das Flugzeug in der Mitte des freien Teils. Navlog und Nearest in der mittleren Höhe (48 Prozent): Die Meldung zum Luftraum steht ganz da, „Simulation“ und das Alter der Daten nennt die Zeile darunter. „Was ist hier“ in der niedrigen Höhe nach einem Tipp rechts neben die Route: Der Ort bleibt im Bild, und alle drei Meldungen stehen einzeln. Das letzte Bild zeigt das Navlog in der höchsten Stellung im Nachtstil: Das Blatt ist dem Luftraum gewichen und so hoch wie in der mittleren Stellung.

![Navlog quer](img/c3-blatt-quer-navlog.jpg)
![Nächste Flugplätze quer](img/c3-blatt-quer-nearest.jpg)
![Was ist hier quer](img/c3-blatt-quer-was-ist-hier.jpg)
![Navlog quer, Nacht, höchste Stellung](img/c3-blatt-quer-nacht-navlog.jpg)

Eine Seite im Flug: „Einstellungen“ beim Anflug auf die Kontrollzone Leipzig in 2000 ft. Die Warnung steht oben auf der Seite. (Aufgenommen mit einer Position, die der Simulator liefert, nicht mit der Simulation der App.)

![Warnung auf einer offenen Seite im Flug](img/c3-blatt-seite-warnung.jpg)

In der Planung liegt ein Blatt über der Seite und ist höher; hier der Flugplatz aus dem Schritt „Route“:

![Flugplatz über der Seite Planung](img/c3-blatt-planung-flugplatz.jpg)

### Verzeichnis: Was die bisherigen Blätter konnten und wo es jetzt steht

**Flugplatz**

| Bisher | Jetzt |
| --- | --- |
| Überschrift mit Kennung und Name, „Schließen“ | Kopf des Blatts; „Zurück“, wenn es über einem anderen liegt |
| „Direct-To“ (im Flug) | erste Zeile, schwarz; danach schließen sich die Blätter, und die Meldung bietet „Rückgängig“ |
| „Zur Route“ (in der Planung) | erste Zeile, in der Planung schwarz |
| neu | „Einfügen“ im Flug: der Platz als Wegpunkt voraus |
| Art, Platzhöhe, PPR, Privatplatz | unverändert, unter den Knöpfen |
| Wetter jetzt (METAR), Wind je Piste, Vorhersage (TAF), Quelle des Wetters | unverändert |
| Pisten, Frequenzen | unverändert |
| NOTAMs zum Platz mit Stand und Vorbehalt | unverändert |
| Platzrunde (Hinweis auf AIP und Sichtanflugkarte) | unverändert; mit Schritt 6 entfallen, der Verweis auf AIP und Sichtanflugkarte steht jetzt unter der Skizze |
| Daten: Herkunft, Stand, „Nicht für die Navigation“ | unverändert |

**Nächste Flugplätze**

| Bisher | Jetzt |
| --- | --- |
| Liste nach Entfernung mit Art, längster Piste, Frequenz, Entfernung, Peilung, Flugzeit | unverändert; aktualisiert sich alle 5 Sekunden |
| Tipp auf die Zeile: Direct-To | unverändert; dazu der schwarze Knopf „Direct-To“ in der Zeile |
| Knopf mit „i“: Flugplatz | grauer Knopf „Info“; das Blatt Flugplatz legt sich darüber |
| „Die nächsten Flugplätze gibt es nur mit gültiger Position“ | unverändert |
| Fußzeile, was die Liste auslässt | unverändert |

**Was ist hier**

| Bisher | Jetzt |
| --- | --- |
| Überschrift mit den Koordinaten | Überschrift „Was ist hier“, die Koordinaten klein darunter |
| Der Punkt unter dem Finger mit Art und Herkunft | erste Zeile; ohne Punkt steht dort „Dieser Ort“ |
| „Direct-To“ (im Flug), „Zur Route“ (in der Planung) | in der ersten Zeile rechts |
| neu | „Einfügen“ im Flug |
| Von der eigenen Position: Entfernung, Peilung, Flugzeit | unverändert |
| Flugplatz am Ort mit Tipp zum Blatt | Zeile mit grauem „Info“ |
| Lufträume am Ort (Tipp lässt sie aufleuchten), großräumige, befristete | unverändert |
| NOTAMs an diesem Ort | unverändert |
| Gelände, Daten | unverändert |
| Marke auf der Karte, solange das Blatt offen ist | unverändert; „Schließen“ nimmt sie weg |

**Navlog im Flug (bisher Spalte neben der Karte)**

| Bisher | Jetzt |
| --- | --- |
| Spalte rechts neben der Karte, über das Menü | Blatt von unten, über das Menü; ein zweiter Tipp auf „Navlog“ schließt es |
| „Laufender Flug“: QNH mit Herkunft und „Ändern“ | ganz oben im Blatt |
| „Laufender Flug“: Flugzeit, Blockzeit, Losrollen, Abheben | unter dem Navlog |
| Hinweise zur Route | oben, vor der Route |
| Route nur zum Lesen, Tipp zeigt den Ort | Route mit „Info“, „Direct-To“, „Entfernen“ je Wegpunkt, „Zeigen“, „Einfügen“ mit Suche; Tipp auf die Zeile zeigt den Ort |
| Navlog je Leg mit Summe, Etappen, Kraftstoff mit den beiden Uhrzeiten, Beladung, Tageslicht, Gelände, Frequenzen in Flugreihenfolge, Lufträume entlang der Route | unverändert, in dieser Reihenfolge darunter |
| neu | „Route geändert“ mit „Rückgängig“ fest über der Liste |

**Checklisten**

| Bisher | Jetzt |
| --- | --- |
| Blatt des Systems mit „Schließen“, über das Menü und aus der Planung | Blatt im gemeinsamen Aufbau; unter „Checklisten“ steht das Flugzeug |
| Notfall zuerst, dann Normal; „als nächste dran“ | unverändert; die nächste Liste ist hinterlegt |
| „Öffnen“, in der Planung „Ändern“ und „Löschen“ hinter den drei Punkten | unverändert |
| „Alle Haken zurücknehmen“ | grauer Knopf mit roter Schrift |
| „Neue Checkliste“ (in der Planung) | grauer Knopf; öffnet die Seite „Checkliste“, „Zurück“ führt zum Blatt |
| Checkliste: Punkte zum Abhaken, der nächste hinterlegt, „Bestätigen“, „Weiter: nächste Liste“ | unverändert; der Fortschritt („1 von 4“) steht unter der Überschrift |
| Checkliste: „Zurücknehmen“ oben rechts | „Haken zurücknehmen“ unter den Punkten, rote Schrift |

### Abweichungen von der Vorgabe und Auslegungen

1. **Rechts im Kopf stehen drei Knöpfe:** „Niedriger“, „Höher“, „Schließen“. Die Vorgabe nennt nur „Schließen“. Die Höhe muss sich ohne Ziehen stellen lassen; mit Handschuh oder in Turbulenz ist Ziehen kein verlässlicher Weg.
2. **Drei feste Höhen** (im Hochformat 26, 36, 46 Prozent, im Querformat 34, 48, 70) statt einer freien. Jede ist so gewählt, dass über ihr feststeht, was zu sehen bleibt; im Querformat weicht das Blatt einer Luftraummeldung.
3. **Im Querformat steht das Blatt unten links, nicht über die ganze Breite.** So bleibt rechts die Karte in voller Höhe frei, und das Flugzeug steht in ihrer Mitte. Die Meldungen stehen links darüber; Blatt und Meldungen teilen sich dort die Höhe.
4. **Blätter gibt es auch über der Seite Planung und der Seite Nachbereitung** (Flugplatz, Checklisten), dort höher. Die Vorgabe spricht vom Flug; ohne das hätte der Flugplatz in der Planung einen zweiten Aufbau gebraucht.
5. **Nach „Direct-To“, „Einfügen“ und „Zur Route“ aus dem Blatt eines Flugplatzes oder aus „Was ist hier“ schließen sich alle Blätter.** Der Pilot sieht die Karte mit der neuen Route und die Meldung mit „Rückgängig“. Im Navlog bleibt das Blatt offen.
6. **„Rückgängig“ nimmt mehrere Änderungen nacheinander zurück** (bis zu 16), nicht nur die letzte. Die Vorgabe verlangt „bis zur nächsten Änderung“; mehr schadet nicht, und nach einem falschen Tipp auf den falschen Wegpunkt sind es oft zwei.
7. **Die Meldung mit „Rückgängig“ steht zwei Minuten,** dann nicht mehr; im Navlog bleibt der Knopf. So liegt links oben nicht dauerhaft ein Feld über der Karte.
8. **„Rückgängig“ übersteht keinen Neustart der App.** Die geänderte Route ist gesichert wie jede Änderung am Flug, der Stand davor nicht. Ein anderer Flug hat sein eigenes „Rückgängig“; es gilt nie für einen Flug, zu dem es nicht gehört.
9. **Entfernen nur voraus und nur, solange ein Leg bleibt.** Was hinter dem Flugzeug liegt, steht im Navlog ohne „Entfernen“. Die Route ganz zu verwerfen gibt es im Flug nicht; das geht in der Planung.
10. **„Einfügen“ fragt nicht nach der Stelle.** Der Kern setzt den Punkt dorthin, wo der Umweg am kleinsten ist. Wer ihn woanders haben will, nimmt die Änderung zurück und fliegt ihn mit „Direct-To“ an oder ordnet in der Planung.
11. **Das QNH steht über der Route,** nicht mehr unter „Laufender Flug“. In der mittleren Höhe wäre es sonst erst nach dem Rollen der Liste zu sehen.
12. **In Listen hat jede Zeile ihren schwarzen Knopf** („Direct-To“ in Nearest, „Öffnen“ bei den Checklisten), wie „Öffnen“ in der Liste der Flüge. „Eine Hauptaktion“ gilt dort je Zeile.
13. **„Zur Route“ hat zwei Bedeutungen,** wie schon vorher: am Flugplatz und in „Was ist hier“ hängt es den Ort an die Route an. Im Flug heißt derselbe Schritt „Einfügen“ und setzt den Ort voraus in die Route.
14. **Die Seite „Checkliste“ zum Anlegen und Ändern bleibt eine Seite** über dem Blatt. Im Flug ist sie nicht erreichbar.
15. **Startargumente:** `-ofdSheet navlog`, `nearest`, `checklists` oder `checklist` öffnet das Blatt, `-ofdSheetHeight low`, `half` oder `high` stellt die Höhe. `-ofdPlan YES` öffnet jetzt das Blatt „Navlog“.

### Was beim Ansehen auffiel

- **Die erste Fassung war zu hoch.** Mit 30, 46 und 62 Prozent blieb in der höchsten Stellung im Hochformat nur eine Meldung über dem Blatt, im Querformat mit dem Band des Höhenprofils keine. Die Höhen sind deshalb auf 26, 36 und 46 Prozent gesenkt, und die App kürzt ein Blatt, bevor es die Flugdaten, eine Meldung und die Zeile mit den übrigen verdrängt.
- **Im Hochformat verdeckten die Meldungen das Flugzeug,** solange die Karte es in die Mitte des freien Teils rückte. Über einem Blatt in voller Breite steht es jetzt in einem eigenen Streifen direkt über dem Blatt, und die Meldungen enden darüber.
- **Im Querformat brachen die Knöpfe einer Wegpunktzeile in eine zweite Zeile um.** Das Blatt ist dort 600 statt 560 Punkte breit, und die Beschreibung bricht um, nicht die Knöpfe.
- **„Was ist hier“ in der niedrigen Stellung schnitt die Knöpfe ab.** Name und Knöpfe stehen in einer Zeile ganz oben.
- **Unter „Was ist hier“ lief der angetippte Ort aus dem Bild,** wenn die Karte für das Blatt rückte. Sie rückt dort nur so weit wie nötig.
- **„Rückgängig“ war nach einer Änderung nicht zu sehen,** wenn die Liste gerollt war. Die Zeile steht fest über der Liste.
- **Die Checkliste, die als nächste dran ist, war nicht hinterlegt.** Behoben.
- **Im Querformat zeigte das Blatt in der mittleren Höhe wenig** (im Navlog das QNH und eine angeschnittene Zeile), weil sich Meldungen und Blatt links die Höhe teilen. Seit der Nachbesserung ist es dort höher, und die Meldungen, die keinen Platz haben, nennt die Zeile mit den übrigen; die Meldung zu einem Luftraum bleibt stehen.
- **Ein freier Wegpunkt heißt wie seine Koordinaten** („52.06946°N 12.98999°E“), auch im Feld Flugdaten und in „Rückgängig“. Das war schon so und ist nicht geändert.
- **Durchprobiert im Simulator:** jedes der Blätter öffnen, höher und niedriger stellen, schließen; Flugplatz über Nearest und zurück; „Was ist hier“ über dem Navlog; Entfernen, Einfügen über die Suche und über die Karte, Direct-To aus dem Navlog, jedes mit „Rückgängig“ im Blatt und als Meldung; eine Checkliste bestätigen und die Haken zurücknehmen; ein Tipp neben einen Knopf in einer Zeile löst nichts aus; die Zeile mit Quelle und Stand über dem Blatt öffnet die Einstellungen; Blätter über der Seite Planung, „Ändern“ einer Checkliste und zurück zum Blatt.

### Was fehlt oder offen ist

- **Auf dem iPad** hat den Stand noch niemand gesehen, und niemand hat ihn im Flug benutzt.
- **In `main`, nicht auf dem iPad.** Schritt 4 ist seit dem 27.12.2026 in `main` (Pull Request 35), Schritt 3 ebenso (Pull Request 34).
- **Die Anordnung misst kein automatischer Test.** Welches Blatt offen ist, wie hoch, was im Kopf steht, was eine Wegpunktzeile anbietet, wohin ein neuer Wegpunkt kommt und was „Rückgängig“ wiederherstellt, prüfen die Tests `ux_030_…` und `ux_031_…` im Kern und an der Brücke. Dass Meldungen und Flugzeug über dem Blatt frei bleiben, zeigen die Bilder für das iPad mit 11 Zoll; auf anderen Größen sorgt die Rechnung der App dafür, gesehen ist es dort nicht.
- **VoiceOver:** Jeder Knopf nennt, wovon er handelt („EDAK aus der Route entfernen“, „Rückgängig: EDAK entfernt“, „Blatt höher stellen“). Über einer Seite steht das Blatt für VoiceOver allein, über der Karte bleiben Meldungen und Knöpfe erreichbar. Geprüft über die Liste der Elemente im Simulator, nicht mit eingeschaltetem VoiceOver.
- **Mit eingeblendeter Bildschirmtastatur** ist die Suche hinter „Einfügen“ nicht gesehen; der Simulator hatte die Tastatur des Mac.
- **Im Programm `ofd`** gibt es die Befehle für Blätter nicht (es hat keinen Bildschirm) und „Rückgängig“ auch nicht; `route.insert-ahead` und `route.undo` sind bisher nur über den Kern und die App erreichbar.
- **Die Wortwahl** der neuen Wörter hat Rene noch nicht bestätigt: „Schließen“, „Höher“, „Niedriger“, „Einfügen“, „Entfernen“, „Rückgängig“, „Route geändert“, „Was ist hier“, „Nächste Flugplätze“, „Dieser Ort“.
- **Blatt für den Zielplatz** (Skizze mit Pisten und Wind) kommt mit Schritt 6 und nutzt denselben Aufbau. Gebaut am 27.12.2026, siehe „Stand: Schritt 6 ist gebaut“.

## Stand: Schritt 5 ist gebaut (27.12.2026)

Gebaut ist „Simulation“ (UX-040), im Kern, an der Brücke und in der App. Der Stand ist in `main` seit dem 27.12.2026 (Pull Request 36) und auf Renes iPad seit dem 27.12.2026. Gesehen ist er im Simulator (iPad Air 11 Zoll, iOS 27) mit dem gespeicherten Flug EDAZ → EDAK → EDDC, im Hoch- und im Querformat, im Tag- und im Nachtstil. `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. Was die App ablegt, hat dasselbe Format wie vorher.

### Was jetzt wo steht

- **„Simulieren“ steht im Briefing,** grau links neben „Flug starten“. Der Knopf fliegt den geplanten Flug zur Probe ab: vom Stand am ersten Wegpunkt über Rollen, Abheben, Reiseflug und Landung bis zum Abstellen, ohne Route zwei Platzrunden in Schönhagen. Die App wechselt dabei sofort in den Bereich Flug. Ob der Knopf dasteht und wie er heißt, sagt der Kern (`PlanPage.simulate`, Wort aus `wording`): nur im Schritt „Briefing“ und nicht, solange eine Simulation läuft. Unter „Zum Flug“ steht in einem Satz, was er tut.
- **Ein gelber Rahmen um den ganzen Bildschirm,** solange die Simulation läuft oder angehalten ist. Oben in der Mitte hängt am Rahmen das Wort dazu: „Simulation“, angehalten „Simulation angehalten“, im Querformat mit dem Satz „Die Position ist nicht echt“. Der Rahmen ist 8 Punkte breit, im Gelb der Stufe „Vorsicht“, mit einer dunklen Kante nach innen; so ist er auf der hellen wie auf der dunklen Karte zu sehen.
- **Der Rahmen liegt in einem eigenen Fenster über allem,** was die App zeichnet: über Karte, Seiten, Blättern, Menü, Ebenen und den Rückfragen der App (Bilder unten). Er nimmt keine Berührung an; alles darunter lässt sich bedienen wie ohne ihn. Er hängt an keiner Ansicht, sondern folgt in jedem Takt dem, was der Kern nennt (`DisplayState.simulation`). Was das System selbst über die App legt, etwa die Frage nach dem Standort oder die Mitteilungszentrale, kann die App nicht überdecken.
- **Die Meldung „Simulation · Die Position ist nicht echt“ bleibt** und hat zwei Knöpfe: „Anhalten“ und „Beenden“; angehalten heißt sie „Simulation angehalten“ und der erste Knopf „Fortsetzen“. Titel, Satz und Knöpfe nennt der Kern.
- **„Anhalten“** lässt das simulierte Flugzeug stehen, wo es ist, auch in der Luft: Ort, Höhe, Kurs und Geschwindigkeit bleiben, wie sie im Augenblick des Anhaltens waren, und die Position gilt weiter (keine Meldung „Keine Position“). „Fortsetzen“ fliegt von dort weiter.
- **„Beenden“ fragt nicht nach.** Es schaltet die Simulation aus, schließt Seiten und Blätter und führt in die Planung auf das Briefing. War das simulierte Flugzeug abgehoben, steht der Flug im Logbuch, gekennzeichnet als Simulation wie bisher, und zählt in keiner Summe; in der Liste der Flüge gilt der geplante Flug danach nicht als geflogen. Von der simulierten Position bleibt nichts, auch keine „letzte bekannte“.
- **Die Regel zur Sicherheit steht im Kern:** Solange die Simulation an ist, nennt jeder Stand der Anzeige sie (`simulating`, `simulation`), die Meldung steht in der Liste, und die Position nennt sich selbst simuliert, in jedem Bereich, unter einer Seite und unter einem Blatt, laufend und angehalten. Ein echter Fix wird währenddessen nie zur Position, auch keiner vom Verkehrsempfänger. Nach dem Ende gibt es keine Position, bis eine echte kommt.
- **Echte Bewegung beendet die Simulation von selbst.** Der Kern sieht sich während der Simulation jeden echten Fix an (vom Gerät und vom Verkehrsempfänger), ohne ihn zu zeigen. Erkennt er daran das Losrollen (dieselbe Regel wie sonst: 10 kt über 5 Sekunden) oder einen Flug, endet die Simulation, der Rahmen verschwindet, und zwei Minuten lang steht die blaue Meldung „Simulation beendet · Das Flugzeug bewegt sich: Die Position ist echt“. Die echten Fixe der letzten 15 Sekunden gibt der Kern dabei an die Erkennung des echten Flugs weiter; dessen Blockzeit beginnt deshalb mit dem wirklichen Losrollen und nicht erst mit dem Ende der Simulation. Der simulierte Flug steht wie bei „Beenden“ als Simulation im Logbuch.
- **Wann „Simulieren“ abgelehnt wird:** wenn das Flugzeug nach seiner echten Position rollt („Simulation nicht möglich: Das Flugzeug rollt. Sie startet nur im Stand“) und wenn ein echter Flug in der Luft ist und nicht beendet wurde, auch ohne Position („Simulation nicht möglich: Ein Flug läuft noch. Zuerst den Flug beenden“).
- **In den Einstellungen gibt es keinen Abschnitt „Simulation“ mehr.** Die Abschnitte sind Daten, Wetter und NOTAM, Verkehrsempfänger, Luftraumwarnungen, Quellen und Lizenzen, Über die App.
- **Alles sind Commands im Kern:** `simulation.start`, `simulation.pause`, `simulation.resume`, `simulation.end`. Die bisherigen `position.simulate`, `position.simulate-flight` und `position.advance-simulation` gibt es weiter; auch für sie stehen Rahmen und Meldung mit den Knöpfen da.

### Bilder

Das Briefing mit dem grauen Knopf „Simulieren“ neben „Flug starten“, im Quer- und im Hochformat.

![Briefing mit „Simulieren“](img/c3-simulation-briefing.jpg)

![Briefing im Hochformat](img/c3-simulation-briefing-hoch.jpg)

Im Flug, Querformat, bei Tag und bei Nacht: der Rahmen, oben das Wort mit dem Satz, links die Meldung mit „Anhalten“ und „Beenden“.

![Simulation im Flug, Querformat, Tag](img/c3-simulation-flug-quer.jpg)

![Simulation im Flug, Querformat, Nacht](img/c3-simulation-flug-quer-nacht.jpg)

Hochformat, bei Tag und bei Nacht. Oben steht nur das Wort, damit Uhrzeit und Datum daneben frei bleiben.

![Simulation im Flug, Hochformat, Tag](img/c3-simulation-flug-hoch.jpg)

![Simulation im Flug, Hochformat, Nacht](img/c3-simulation-flug-hoch-nacht.jpg)

Angehalten: Rahmen und Meldung sagen „Simulation angehalten“, der erste Knopf heißt „Fortsetzen“.

![Simulation angehalten](img/c3-simulation-angehalten.jpg)

Ein offenes Blatt im Querformat. Die Meldung „Simulation“ steht hier hinter „2 weitere Meldungen“ (die Meldung zum Luftraum geht vor); der Rahmen mit dem Wort bleibt.

![Blatt im Querformat mit Rahmen](img/c3-simulation-blatt-quer.jpg)

Ein Blatt im Hochformat bei Nacht, eine Seite (Einstellungen, jetzt mit sechs Abschnitten), das Menü, die Ebenen und eine Rückfrage der App: Der Rahmen liegt über allem.

![Blatt im Hochformat, Nacht](img/c3-simulation-blatt-hoch-nacht.jpg)

![Seite mit Rahmen](img/c3-simulation-seite.jpg)

![Menü mit Rahmen](img/c3-simulation-menue.jpg)

![Ebenen bei Nacht mit Rahmen](img/c3-simulation-ebenen-nacht.jpg)

![Rückfrage mit Rahmen](img/c3-simulation-rueckfrage.jpg)

Echte Bewegung während der Simulation: Der Simulator bekam eine echte Position, die mit 39 kt losfuhr. Nach fünf Sekunden war die Simulation von selbst beendet; der Rahmen ist weg, die Meldung sagt es, und die Flugdaten zeigen die echte Position.

![Simulation von selbst beendet](img/c3-simulation-beendet.jpg)

### Verzeichnis: Was die Simulation bisher konnte und wo es jetzt steht

| Bisher | Jetzt |
|---|---|
| Einstellungen, Abschnitt „Simulation“, Knopf „Ganzen Flug simulieren“ | „Simulieren“ im Briefing neben „Flug starten“; wechselt sofort in den Bereich Flug |
| Einstellungen, Schalter „Simulation“ ein: Flug in der Luft entlang der Route, ohne Route ein Kreis um Schönhagen | in der App nicht mehr; nur noch als Startargument `-ofdSimulation YES` und als Command `position.simulate` (siehe Abweichung 2) |
| Schalter „Simulation“ aus | „Beenden“ in der Meldung „Simulation“ |
| Stand „läuft“ oder „aus“ in der Spalte der Einstellungen | der gelbe Rahmen mit dem Wort und die Meldung |
| Erklärung unter dem Abschnitt | ein Satz unter „Zum Flug“ im Briefing |
| Meldung „Simulation · Die Position ist nicht echt“ | bleibt, jetzt mit „Anhalten“ oder „Fortsetzen“ und „Beenden“ |
| Fixe des Empfängers zählen während der Simulation nicht | bleibt; rollt oder fliegt das Flugzeug wirklich, endet die Simulation von selbst |
| Wechsel nach Flug beim Losrollen der Simulation, „Flug beenden“ nach dem Stillstand | Wechsel sofort beim Start; „Flug beenden“ nach der simulierten Landung wie bisher |
| Simulierter Flug im Logbuch mit „SIMULATION“, zählt in keiner Summe | unverändert |
| Ein simulierter Flug wird nicht gesichert und übersteht keinen Neustart | unverändert |
| Startargumente `-ofdSimulation YES`, `-ofdSimFlight YES` | bleiben; `-ofdSettings simulation` gibt es nicht mehr |
| Programm `ofd`: simulierte Flüge aus Dateien für die Warnungen | unverändert; die neuen Commands hat `ofd` nicht |

### Abweichungen von der Vorgabe und Auslegungen

1. **Kein Tempo.** Die Vorgabe nennt neben Pause und Beenden ein Tempo. Der Kern hat keine eigene Uhr: Die App nennt ihm bei rund 60 Befehlen und Abfragen die Zeit, und auf dieser Zeit messen die Erkennung von Rollen, Abheben und Landen, die Haltezeiten der Warnungen, die Flugzeit und das Alter aller Daten. Ein schnelleres Tempo hieße, diese Zeit für die Dauer der Simulation zu strecken. Dann stimmten während der Simulation das Alter von Wetter und Daten und die Uhrzeiten nicht mehr, und nach dem Ende müsste die Zeit zurückspringen, was der Kern an keiner Stelle erwartet. Ein Zeitraffer nur für die Bewegung ließe Flugzeit, Erkennung und Warnzeiten in echter Zeit laufen und zeigte Dinge, die es im Flug nicht gibt. Das ist ein eigener Schritt mit Durchsicht; die Zeile UX-040 verlangt ihn nicht.
2. **Der einfache Schalter „Simulation“ ist aus der App verschwunden.** Er setzte das Flugzeug gleich in die Luft auf die Route. Für Bilder und Tests gibt es ihn weiter als Startargument. Braucht Rene ihn in der App, wäre ein zweiter Knopf nötig.
3. **Der Rahmen steht für jede Simulation,** auch für die über Startargumente, und auch in der Planung und in der Nachbereitung, solange sie läuft.
4. **Die Meldung „Simulation“ kann über einem Blatt hinter „weitere Meldungen“ stehen,** wenn eine Meldung zu einem Luftraum den Platz braucht (Regel aus Schritt 4). Deshalb nennt der Rahmen das Wort selbst und liegt über allem. Anhalten und Beenden sind dann einen Tipp weiter: „weitere Meldungen“ aufklappen.
5. **Angehalten läuft die Zeit des Flugs weiter.** „Anhalten“ hält das Flugzeug an, nicht die Uhr: Flugzeit und Blockzeit des simulierten Flugs zählen die Pause mit, und die Flugdaten nennen weiter die Geschwindigkeit vom Augenblick des Anhaltens. Grund ist derselbe wie beim Tempo.
6. **„Beenden“ gibt es nur in der Meldung,** nicht im Menü. Der Wechsel des Bereichs über das Menü beendet die Simulation nicht; der Rahmen bleibt dann stehen.
7. **Wann der Start abgelehnt wird:** Rollt das Flugzeug nach dem Wissen des Kerns, gibt es aber gerade keine echte Position, startet die Simulation trotzdem. Ohne Position gibt es nichts zu verdecken, und kehrt sie zurück und das Flugzeug rollt, endet die Simulation nach fünf Sekunden von selbst. Sonst ließe sich nach einem abgebrochenen Flug ohne Empfang nie wieder simulieren. Ein echter Flug in der Luft sperrt die Simulation immer, bis er beendet ist.
8. **Echte Bewegung heißt Losrollen oder Flug,** nicht jede Ortsänderung: Wer das iPad im Stand durch die Halle bewegt, beendet die Simulation nicht. Erkannt wird nach 5 Sekunden über 10 kt; so lange bleibt die Simulation stehen.
9. **Die Meldung „Simulation beendet“ steht zwei Minuten** und hat keinen Knopf.
10. **Der zweite Knopf in der Meldung** („Beenden“) ist hell mit dunklem Rand, der erste dunkel. Auf dem gelben Feld wäre ein grauer Knopf schlecht zu sehen; im Briefing ist „Simulieren“ grau nach der Regel.
11. **Einstellungen haben sechs statt sieben Abschnitte.** Der Test `ux_021_settings_sections_are_in_fixed_order` nennt jetzt sechs und prüft, dass es den Abschnitt „Simulation“ nicht mehr gibt. Das ist die Vorgabe von UX-040, keine Abschwächung: Die feste Reihenfolge der übrigen prüft er wie vorher.

### Was beim Ansehen auffiel

- **Im Hochformat lag das Wort am Rahmen über dem Namen der App in der Statuszeile.** Dort steht jetzt nur „Simulation“ oder „Simulation angehalten“, der Satz dazu erst ab 1000 Punkten Breite.
- **Der Rahmen war mit 10 Punkten so breit, dass er Uhrzeit und Akkuanzeige berührte.** Er ist 8 Punkte breit.
- **Im Simulator lag aus früheren Versuchen ein nicht beendeter echter Flug „in der Luft“.** „Simulieren“ lehnte deshalb ab, zuerst mit einem Satz, der nicht sagte, was zu tun ist. Daraus sind die zwei Sätze oben geworden und die Regel aus Abweichung 7.
- **Durchprobiert im Simulator:** „Simulieren“ aus dem Briefing im Hoch- und im Querformat; Anhalten und Fortsetzen am Boden und in der Luft; ein Blatt, eine Seite, Menü, Ebenen und eine Rückfrage über der laufenden Simulation; Wechsel von Tag nach Nacht und Drehen des Geräts bei stehendem Rahmen; „Beenden“ aus dem Flug mit offenem Blatt (führt auf das Briefing, „Simulieren“ steht wieder da, die Nachbereitung nennt den Flug „Simulation“); echte Bewegung über `simctl location` während der Simulation (endet von selbst, Meldung, echte Position, Blockzeit des echten Flugs ab dem Losrollen).

### Was fehlt oder offen ist

- **Auf dem iPad** hat den Stand noch niemand gesehen. Dort ist auch offen, ob der Rahmen an den runden Ecken des Bildschirms gut aussieht und ob er bei Nacht zu hell ist.
- **Nicht in `main`.** Schritt 5 liegt im Branch `claude/project-thread-gn1qfr`.
- **Dass der Rahmen über allem liegt, misst kein automatischer Test.** Die Tests `ux_040_…` prüfen, dass der Kern die Simulation in jedem Stand nennt; dass die App daraus den Rahmen über Blatt, Seite, Menü, Ebenen und Rückfrage zeichnet, zeigen die Bilder. Nicht gesehen: die Suche mit eingeblendeter Bildschirmtastatur, die Teilen-Ansicht des Systems beim Export des Logbuchs und eine Frage des Systems nach dem Standort; die letzte liegt außerhalb der App.
- **Echte Bewegung** ist am Bildschirm mit einer Position des Simulators geprüft, nicht mit einem rollenden Flugzeug. Für den Verkehrsempfänger als Quelle gibt es den Test im Kern mit dem nachgestellten Mitschnitt (`ux_040_a_moving_receiver_ends_the_simulation`); am Bildschirm ist das nicht gesehen.
- **VoiceOver:** Das Wort am Rahmen ist als Text lesbar; ob VoiceOver es in dem eigenen Fenster erreicht, ist nicht geprüft. Die Meldung mit ihren Knöpfen ist es („Simulation: Anhalten“, „Simulation: Beenden“).
- **Tempo** (siehe Abweichung 1) und der einfache Schalter (Abweichung 2) sind Entscheidungen für Rene.
- **Die Wortwahl** der neuen Wörter hat Rene noch nicht bestätigt: „Simulieren“, „Anhalten“, „Fortsetzen“, „Beenden“, „Simulation angehalten“, „Simulation beendet“, „Das Flugzeug bewegt sich: Die Position ist echt“.

## Stand: Schritt 6 ist gebaut (27.12.2026)

Gebaut ist „Zielplatz“ (UX-041), im Kern, an der Brücke und in der App. Der Stand ist in `main` seit dem 27.12.2026 (Pull Request 37) und auf Renes iPad seit dem 27.12.2026. Gesehen ist er im Simulator (iPad Air 11 Zoll, iOS 27) mit dem gespeicherten Flug EDAZ → EDOJ und mit dem Wetter aus dem Netz, im Hoch- und im Querformat, im Tag- und im Nachtstil. `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. Neue Daten oder Quellen gibt es nicht. Was die App ablegt, hat dasselbe Format wie vorher; neu ist ein Schalter in ihren Einstellungen (`ofdArrivalSheet`).

### Was jetzt wo steht

- **Das Blatt „Flugplatz“ beginnt mit einer Skizze des Platzes.** Sie zeigt jede Piste mit ihrer Richtung und ihrer Länge im richtigen Verhältnis, Norden oben, in der Farbe ihres Belags (befestigt dunkel mit Mittellinie, Gras grün, Sand, Kies, Erde und sonstiger Belag braun, Wasser blau, unbekannt grau gestrichelt), mit den Bezeichnungen außen an den Enden. Eine geschlossene Piste ist blass und hat ein rotes Kreuz. Die Breite ist überhöht gezeichnet, sonst wäre sie nicht zu sehen.
- **Der Wind steht als Pfeil am Kreis und in Zahlen daneben.** Der Pfeil zeigt, woher der Wind kommt. Das Ende, auf das man gegen den Wind landet, ist ein dunkles Feld; daneben steht „Piste 24 liegt gegen den Wind“ mit „Gegenwind 6 kt, Seitenwind 1 kt von links“, bei Böen eine Zeile „in Böen …“. Bei parallelen Pisten nennt die Zeile alle („Pisten 24L und 24R liegen gegen den Wind“).
- **Quelle und Alter stehen dabei:** unter dem Wind „METAR EDDB · 26 min alt · aviationweather.gov (NOAA/NWS)“, unter der Skizze „Pisten: openAIP, Stand 28.11.2026“. Kommt der Wind nicht vom Platz, steht fett und in der Farbe der Stufe „Vorsicht“ „Wind nicht vom Platz: EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt“.
- **Wann keine Piste genannt wird,** steht der Grund da: Die Meldung ist älter als 90 Minuten („Kein Wind: Die Meldung von … ist veraltet (2 h 15 min alt)“), im Umkreis von 50 NM gibt es keine Station, es ist noch kein Wetter geladen, die Meldung nennt keinen Wind, der Wind ist umlaufend, es ist windstill, oder der Wind steht quer zu allen Pisten. Die Grenzen 90 Minuten und 50 NM sind die aus M8. Die Skizze der Pisten bleibt in allen diesen Fällen stehen.
- **Ohne Pistendaten gibt es keine Skizze,** sondern einen Satz: „Keine Skizze: Die Daten nennen für diesen Platz keine Piste“ (so bei Hubschrauberlandeplätzen) oder „… keine Richtung der Pisten“.
- **„Skizze aus Pistendaten, keine Anflugkarte“** steht unter jeder Skizze, dazu „Maßgeblich sind das Luftfahrthandbuch (AIP) und die Sichtanflugkarte“. Eine Platzrunde zeigt das Blatt nicht, weder gezeichnet noch als Text; der Abschnitt „Platzrunde“ aus Schritt 4 ist entfallen.
- **Unter der Skizze** stehen die Knöpfe zum Ziel („Direct-To“, „Einfügen“ oder „Zur Route“), dann die Frequenzen, dann „Platz“ (Art und Platzhöhe), das Wetter (METAR, Wind je Piste, TAF), die Liste der Pisten, die NOTAMs und die Herkunft der Daten. „Vorherige Genehmigung nötig (PPR)“ und „Privatplatz“ stehen gleich unter der Skizze, wenn sie gelten.
- **Was die Skizze zeigt, rechnet und formuliert der Kern** (`ofd_core::airfield`, Command `airport.sketch`): die Enden jeder Piste in Metern um die Mitte, welche Enden zu einer Piste gehören, Belag und Zustand, die Zeile je Piste („07/25 · 1510 × 23 m · Asphalt“), Wind, Quelle, die Piste gegen den Wind mit ihren Anteilen, alle Sätze und Hinweise. Die App zeichnet daraus nur (`AirfieldSketch.swift`). Gegenwind und Seitenwind je Piste sind die Zahlen, die es seit M8 unter „Wind je Piste“ gibt (`AirportWeather.runway_winds`); die Skizze rechnet nichts davon neu.
- **Das Blatt öffnet sich wie bisher beim Antippen eines Platzes** (auf der Karte, in „Nächste Flugplätze“, in der Suche, im Navlog), mit der Skizze für jeden Platz, nicht nur für das Ziel.
- **Kurz vor dem Ziel öffnet es sich von selbst,** in der niedrigsten Höhe. Dort ist genau die Skizze mit Wind, Piste und Maßen zu sehen. Die Regel steht im Kern (`ofd_core::arrival`, ausgewertet bei jedem Fix):
  - nur im Bereich Flug und nur in der Luft, auch in der Simulation;
  - für den letzten Wegpunkt der Route, wenn er ein Flugplatz ist (auch das Ziel eines Direct-To), und für einen Flugplatz mit Zwischenlandung; an einem Flugplatz, der nur Wegpunkt ist, nicht;
  - ab 10 NM vor dem Platz oder 5 Minuten Flugzeit dorthin, was früher eintritt;
  - einmal je Anflug. Wer das Blatt schließt, bekommt es für diesen Anflug nicht noch einmal von selbst, auch nicht in der Platzrunde oder nach Aufsetzen und Durchstarten. Ein neuer Anflug beginnt, wenn ein anderer Platz das Ziel wird, wenn das Flugzeug sich wieder weit entfernt hat (anderthalbmal so weit wie beim Auslösen, mindestens 15 NM) oder wenn die App den Bereich Flug verlässt;
  - ist schon ein Blatt oder eine Seite offen, öffnet sich nichts. Dann bietet eine Meldung das Blatt an: „Zielplatz EDOJ · Pisten, Wind und Frequenzen“ mit dem Knopf „Öffnen“. Sie steht unter der Zeile „Ziel EDOJ LUESSE in 5 min“, die ihre Frequenz behält;
  - eine Luftraummeldung wird nie verdrängt: Über dem Blatt gilt die Regel aus Schritt 4 unverändert, Meldungen zu Lufträumen werden nicht zusammengefasst.
- **Abschalten lässt es sich in den Einstellungen** unter „Wetter und NOTAM“, Überschrift „Zielplatz“, Schalter „Zielplatz vor der Ankunft von selbst öffnen“ (Command `arrival.automatic`). Darunter steht in einem Satz, wann sich das Blatt öffnet. Abgeschaltet gibt es auch die Meldung mit „Öffnen“ nicht; das Blatt beim Antippen bleibt.
- **Von selbst geöffnet merkt sich das Blatt seine Höhe nicht.** Sonst gilt je Art von Blatt die zuletzt gewählte Höhe (Schritt 4). Das von selbst geöffnete steht immer niedrig; wer es höher stellt, ändert nur dieses eine. Von Hand geöffnet steht das Blatt „Flugplatz“ danach wieder so hoch wie zuletzt gewählt.

### Bezugssysteme und Annahmen

Hier treffen drei Richtungen aufeinander, und sie sind im Kern drei Typen:

- **Der Wind aus dem METAR ist rechtweisend** (`TrueCourse`).
- **Die Richtung einer Piste steht in den Daten von openAIP als rechtweisend** (`Runway::true_heading`, aus dem Feld `trueHeading`). Der Kern nimmt sie als das, was die Quelle sagt. Mit Wind und dieser Richtung rechnet seit M8 `ofd_wx::runway_wind` die Anteile; daran ändert Schritt 6 nichts. Auch die Skizze zeichnet nach dieser Richtung, Norden oben heißt also rechtweisend Nord.
- **Die Bezeichnung einer Piste ist missweisend,** auf zehn Grad gerundet („25“ heißt ungefähr 250° missweisend).

Die Annahme ist: Die Richtung in den Daten stimmt und ist rechtweisend. Der Kern prüft sie gegen die Bezeichnung, ohne etwas zu ändern: Er rechnet die Richtung aus den Daten mit der Missweisung am Platz (Weltmodell WMM 2025, wie beim Kurs über Grund) in eine missweisende um und vergleicht sie mit der Bezeichnung mal zehn. Liegen beide um mehr als 15 Grad auseinander, steht in der Skizze „Bezeichnung und Richtung der Piste 20 (185° rechtweisend) passen in den Daten nicht zusammen“, die Bezeichnungen der betroffenen Enden sind gelb, und es wird für den ganzen Platz keine Piste gegen den Wind genannt („Keine Piste gegen den Wind genannt: Die Richtung ist fraglich“). Derselbe Hinweis steht dann unter „Wind je Piste“, weil auch diese Zahlen mit der fraglichen Richtung gerechnet sind. Aufgelöst wird der Widerspruch nicht: Die Skizze zeichnet weiter nach den Daten.

Im Export vom 28.11.2026 trifft das drei Plätze mit Ortskennung: EDRC, EDTO (Offenburg, Piste 02/20 mit 016° und 185°) und EDVD (Uslar, Piste 07/25 mit 056° und 236°). Der Test `ux_041_sketch_flags_runways_whose_name_and_direction_disagree` sieht alle Plätze durch und hält diese Liste fest.

Was diese Prüfung nicht findet: Daten, die in sich stimmig, aber falsch sind. **EDDB steht im Export mit den Pisten 06R/24L und 06L/24R und 064° rechtweisend;** bis 2024 hießen die Pisten dort 07L/25R und 07R/25L, der Flughafen hat sie zum 3.10.2024 in 06L/24R (Nord) und 06R/24L (Süd) umbenannt (Mitteilung des Flughafens vom 1.10.2024: https://corporate.berlin-airport.de/en/company-media/media-portal/pressemitteilungen/2024-10-01-slb-umbenennung.html, gelesen am 27.12.2026; das Luftfahrthandbuch ist nicht nachgeschlagen). Die Bezeichnungen im Export passen also zur Umbenennung. Bezeichnung und Richtung passen in den Daten zusammen (060° gegen 064° abzüglich der Missweisung), deshalb gibt es keinen Hinweis, und die Skizze zeigt, was die Daten sagen. Das ist der offene Punkt aus M8 und gehört vor der Beta gegen das Luftfahrthandbuch geprüft. Ein paar Grad Abweichung der Richtung ändern die Anteile um wenig, die Bezeichnung auf dem Bildschirm wäre aber die falsche.

Weitere Annahmen der Skizze:

- **Wo die Pisten zueinander liegen, steht nicht in den Daten.** openAIP nennt je Piste Richtung und Maße, aber keine Schwellen. Die Skizze legt alle Pisten um eine gemeinsame Mitte: kreuzende durch die Mitte, parallele nebeneinander, geordnet nach „L“, „C“ und „R“. Sie sagt das als Hinweis („Wo die Pisten zueinander liegen, steht nicht in den Daten“, bei parallelen ohne L und R dazu „Welche der parallelen Pisten auf welcher Seite liegt, steht nicht in den Daten“). In Hamburg kreuzen sich die Pisten in der Skizze in der Mitte, auf dem Platz nicht.
- **Welche Enden zu einer Piste gehören,** schließt der Kern aus Bezeichnung, Gegenrichtung, Länge und Belag. So bleiben zwei Pisten mit derselben Bezeichnung getrennt (Gras neben Beton in Großenhain, EDAK). Nennen die Daten für die zwei Enden Richtungen, die einander nicht entgegengesetzt sind, bleibt es eine Piste, gezeichnet nach der ersten Richtung, mit Hinweis.
- **Fehlt die Länge,** ist die Piste so lang gezeichnet wie die längste des Platzes und gestrichelt, mit Hinweis. **Fehlt die Richtung,** ist sie nicht gezeichnet, mit Hinweis.
- **„Gegen den Wind“ heißt: größter Gegenwindanteil** unter den Pisten, die nicht geschlossen sind. Das Wort „empfohlen“ oder „bevorzugt“ steht nirgends: Welche Piste in Betrieb ist, bestimmen Platz und Flugleiter, und Länge, Gefälle, Hindernisse oder Lärmschutz kennt die Skizze nicht.

### Die Schwelle für das Öffnen von selbst

10 NM oder 5 Minuten vor dem Platz, was früher eintritt. Zehn Seemeilen sind die Entfernung, ab der die Meldungen seit PHASE-010 die Zeile „Ziel EDxx …“ zeigen; Blatt und Zeile kommen also im selben Augenblick, und die Zeile nennt schon Frequenz, Pisten und Platzhöhe. Bei 120 kt sind 10 NM fünf Minuten. Ein langsameres Flugzeug bekommt das Blatt bei 10 NM und hat mehr Zeit (bei 90 kt knapp 7 Minuten); ein schnelleres bekommt es über die Zeit früher (bei 150 kt bei 12,5 NM). Im Simulator fliegt der Zweisitzer mit 110 kt und war beim Öffnen 5 Minuten vor dem Platz; die Platzrunde war noch weit, die Frequenz zu rasten und die Piste zu wählen aber an der Zeit. Früher (etwa 15 NM) läge das Blatt lange über der Karte, später (5 NM) käme es, wenn der Blick schon draußen sein soll.

### Bilder

Ein Platz mit einer Piste: Schönhagen. Der Platz hat kein METAR; der Wind kommt von Berlin-Brandenburg, und das steht da.

![Schönhagen, eine Piste, Wind von einer anderen Station](img/c3-zielplatz-eine-piste.jpg)

Mehrere Pisten, Wind vom Platz selbst: Berlin-Brandenburg mit zwei parallelen Pisten (Bezeichnungen wie in den Daten, siehe oben) und Hamburg mit zwei kreuzenden, im Hochformat.

![Berlin-Brandenburg, parallele Pisten, Wind vom Platz](img/c3-zielplatz-mehrere-pisten.jpg)

![Hamburg, kreuzende Pisten, Hochformat](img/c3-zielplatz-kreuzend-hoch.jpg)

Ohne Wind: Die App wurde für dieses Bild ohne Wetter gestartet. Die Skizze der Pisten bleibt, statt des Winds steht der Grund.

![Schönhagen ohne Wind](img/c3-zielplatz-ohne-wind.jpg)

Bezeichnung und Richtung passen nicht zusammen: Uslar bei Nacht. Keine Piste ist hervorgehoben, die Bezeichnungen sind gelb.

![Uslar bei Nacht, Richtung fraglich](img/c3-zielplatz-fraglich-nacht.jpg)

Ohne Pistendaten: ein Hubschrauberlandeplatz. Statt der Skizze steht der Satz, was fehlt; der Satz „keine Anflugkarte“ entfällt, weil es keine Skizze gibt.

![Platz ohne Pistendaten](img/c3-zielplatz-keine-piste.jpg)

Das Blatt in voller Höhe, hier in der Planung: unter der Skizze der Knopf „Zur Route“, dann die Frequenzen.

![Blatt in voller Höhe](img/c3-zielplatz-ganz.jpg)

Das Öffnen von selbst im simulierten Anflug auf Lüsse, Querformat, Tag: Bei 10 NM hat sich das Blatt in der niedrigsten Höhe geöffnet (das Bild entstand wenige Sekunden danach). Darüber stehen die Zeile „Ziel EDOJ LUESSE in 5 min“ mit der Frequenz und die Meldung zur Simulation.

![Blatt öffnet sich im Anflug](img/c3-zielplatz-anflug.jpg)

Derselbe Anflug bei Nacht, diesmal mit dem offenen Blatt „Nächste Flugplätze“: Es öffnet sich nichts, die Meldung „Zielplatz EDOJ“ hat den Knopf „Öffnen“ (für das Bild sind die „weiteren Meldungen“ aufgeklappt, siehe „Was beim Ansehen auffiel“). Danach, im Hochformat, das Blatt nach dem Tipp auf „Öffnen“.

![Meldung mit „Öffnen“ über einem offenen Blatt](img/c3-zielplatz-meldung-nacht.jpg)

![Nach „Öffnen“](img/c3-zielplatz-geoeffnet-hoch-nacht.jpg)

Der Schalter in den Einstellungen.

![Schalter in den Einstellungen](img/c3-zielplatz-einstellungen.jpg)

### Abweichungen von der Vorgabe und Auslegungen

1. **Die Lage der Pisten zueinander ist angenommen,** siehe oben. Maßstäblich sind Richtung und Länge jeder Piste, nicht ihr Ort auf dem Platz und nicht ihre Breite.
2. **„Piste gegen den Wind“ statt „bevorzugte Piste“.** Die Vorgabe spricht von der bevorzugten Piste; die App nennt, welche gegen den Wind liegt, und empfiehlt nichts.
3. **Zwei Felder zum selben Platz.** Im Anflug stehen mit einem offenen Blatt die Zeile „Ziel EDxx …“ (seit PHASE-010, mit Frequenz, Pisten und Platzhöhe) und die Meldung „Zielplatz EDxx“ mit „Öffnen“ untereinander. Zuerst saß der Knopf in der Zeile zum Ziel; dort nahm er der Frequenz den Platz (siehe „Was beim Ansehen auffiel“).
4. **Das Angebot bleibt, bis das Blatt geöffnet wird, das Flugzeug aufsetzt oder der Anflug endet.** Wird das andere Blatt geschlossen, öffnet sich das Blatt zum Ziel nicht nachträglich von selbst; der Knopf steht weiter da.
5. **Auch eine offene Seite zählt wie ein offenes Blatt** (im Flug sind das die Einstellungen): Es öffnet sich nichts darunter, die Meldung bietet es an.
6. **Abgeschaltet geschieht gar nichts,** auch keine Meldung mit „Öffnen“.
7. **„Zielplatz“ heißt es auch bei einer Zwischenlandung.** Die Meldung nennt den Platz, an dem als Nächstes gelandet wird.
8. **Der Schalter steht unter „Wetter und NOTAM“.** Keiner der sechs Abschnitte passt genau; dieser nennt, woher der Wind in der Skizze kommt. Die andere Möglichkeit wäre ein siebter Abschnitt „Im Flug“.
9. **Der Abschnitt „Platzrunde“ ist aus dem Blatt entfallen** (er sagte nur, dass sie nicht in den Daten steht). Der Verweis auf AIP und Sichtanflugkarte steht jetzt unter der Skizze.
10. **Die Reihenfolge im Blatt ist neu:** Skizze, Knöpfe, Frequenzen, Platz, Wetter, Pisten, NOTAMs, Daten. Art und Platzhöhe standen vorher ganz oben.
11. **Der Pfeil zeigt nur die Richtung des Winds.** Seine Länge sagt nichts über die Stärke; die steht in Zahlen daneben.
12. **Kein sichtbarer Platzhalter für die Sichtanflugkarte.** Die Skizze ist eine eigene Zeile zuoberst im Blatt (`AirfieldSketchBlock`), die nur ihren eigenen Inhalt kennt; eine Karte kann später an derselben Stelle stehen oder die Skizze ersetzen, ohne dass sich der Rest des Blatts oder die Regel zum Öffnen ändert.
13. **Neues Startargument** `-ofdNoWeather YES`: Die App holt und lädt kein Wetter. Nur für Bilder und zum Ausprobieren.

### Was beim Ansehen auffiel

- **Im niedrigsten Blatt war die Zeichnung zuerst unten abgeschnitten.** Sie ist jetzt 164 Punkte hoch und steht mit Wind, Piste und Maßen ganz im niedrigen Blatt.
- **Der Nordpfeil saß zuerst oben am Kreis,** wo ihn ein Wind aus Nord verdeckt hätte. Er steht jetzt oben links.
- **Bei parallelen Pisten lagen die Bezeichnungen aufeinander.** Sie rücken jetzt von der Mitte weg.
- **Der blaue Pfeil war bei Nacht kaum zu sehen;** im Nachtstil ist er heller.
- **Der Knopf „Öffnen“ saß zuerst in der Zeile „Ziel EDOJ LUESSE in 5 min“.** Ein Feld zeigt rechts entweder einen Knopf oder Rufname und Frequenz; mit dem Knopf war „LUESSE RADIO 128,755“ verschwunden, gerade wenn man sie braucht. Das Angebot ist deshalb jetzt immer eine eigene Meldung, wie die Vorgabe sie nennt.
- **Über einem Blatt ist wenig Platz für Meldungen.** In der Simulation steht deren Meldung vor dem Angebot; über dem Blatt „Nächste Flugplätze“ lag „Zielplatz EDOJ“ deshalb hinter „2 weitere Meldungen“ und war erst nach einem Tipp darauf zu sehen. Im echten Flug fehlt die Meldung zur Simulation; dann stehen die Zeile zum Ziel und das Angebot da. Eine Luftraummeldung geht immer vor. Soll das Angebot auch in der Simulation gleich zu sehen sein, müsste es vor der Meldung „Simulation“ stehen; das ist eine Frage an Rene.
- **Ohne Skizze stand trotzdem „Skizze aus Pistendaten, keine Anflugkarte“ da.** Der Satz kommt jetzt nur, wo es eine Skizze gibt.
- **Im Anflug auf Lüsse kam der Wind aus Holzdorf, 29 NM entfernt und über eine Stunde alt.** Beides stand da. Für die Wahl der Piste ist das weit; die Grenze von 50 NM stammt aus M8 und war für das Wetter gedacht (siehe „Was fehlt oder offen ist“).
- **Durchprobiert im Simulator:** das Blatt für EDAZ, EDDB, EDDH, EDVD, EDOJ und einen Hubschrauberlandeplatz, in den drei Höhen, hoch und quer, Tag und Nacht, im Flug und in der Planung; der simulierte Flug EDAZ → EDOJ dreimal: Das Blatt öffnete sich bei 10 NM in der niedrigsten Höhe; nach „Schließen“ kam es bis zur Landung nicht wieder; mit offenem Blatt „Nächste Flugplätze“ öffnete sich nichts, und „Öffnen“ öffnete das Blatt; der Schalter in den Einstellungen aus (bleibt nach einem Neustart aus) und wieder ein. Mit ausgeschaltetem Schalter ist kein Anflug geflogen; das belegt der Test `ux_041_an_open_sheet_gets_a_message_instead`.

### Was fehlt oder offen ist

- **Auf dem iPad** hat den Stand noch niemand gesehen.
- **Nicht in `main`** und in keinem Pull Request.
- **Die Pistendaten sind gegen kein Luftfahrthandbuch geprüft.** Die Skizze zeigt, was openAIP nennt. EDDB (06/24 in den Daten) ist der bekannte Fall; ob es weitere gibt, die in sich stimmig und trotzdem falsch sind, weiß niemand.
- **Dass die App richtig zeichnet, misst kein automatischer Test.** Die Tests `ux_041_…` prüfen, was der Kern liefert (Enden, Maße, Wind, Piste, Sätze) und die Regel zum Öffnen; dass daraus die richtige Zeichnung wird, zeigen die Bilder.
- **Nur durch Tests belegt, am Bildschirm nicht gesehen:** die Schwelle über die Zeit (5 Minuten) und der neue Anflug nach dem Entfernen (`ux_041_opens_once_at_the_threshold`, `ux_041_a_new_approach_opens_again`), das Öffnen neben einer stehenden Luftraumwarnung (`ux_041_destination_sheet_displaces_no_airspace_message`), die Zwischenlandung (`ux_041_sheet_opens_for_destination_and_stopover_only`).
- **Im echten Flug** ist nichts davon gesehen, nur in der Simulation.
- **50 NM für den Wind einer anderen Station** sind für die Wahl der Piste viel. Die Skizze nennt Station, Entfernung und Alter deutlich, zieht aber keine eigene, engere Grenze. Soll es eine geben (etwa 25 NM), ist das eine Zeile im Kern.
- **Der Zustand des Anflugs wird nicht gesichert.** Nach einem Neustart der App im Anflug öffnet sich das Blatt noch einmal.
- **Ein kurzer Flug:** Liegt das Ziel beim Abheben schon näher als 10 NM, öffnet sich das Blatt gleich nach dem Abheben.
- **VoiceOver:** Die Skizze ist als ein Element mit allen Sätzen lesbar, die Zeichnung selbst ist für VoiceOver ausgeblendet. Geprüft ist das nicht.
- **Was openAIP noch hergäbe** und nicht im Modell ist: verfügbare Start- und Landestrecken, die Seite der Platzrunde je Piste (`turnDirection`) und die Missweisung je Platz. Nichts davon nutzt Schritt 6; eine Platzrunde will Rene ausdrücklich nicht.
- **Die Wortwahl** der neuen Sätze hat Rene noch nicht bestätigt: „Piste 25 liegt gegen den Wind“, „Wind nicht vom Platz: …“, „Skizze aus Pistendaten, keine Anflugkarte“, „Zielplatz vor der Ankunft von selbst öffnen“, „Zielplatz EDxx · Pisten, Wind und Frequenzen“, „Öffnen“.

## Nach dem ersten Ansehen auf dem iPad (27.12.2026)

Rene hat den Umbau am 27.12.2026 abends auf dem iPad gesehen. Dieser Abschnitt hält fest, was aus seinen Rückmeldungen gebaut ist.

### Flugplan: Was fehlt, und wo es eingetragen wird (FPL-002)

Rene: Unter Feld 19 stand „fehlt“, ohne zu sagen, was fehlt und wo man es einträgt. Die Warnzeile darüber nannte für die Höchstflugdauer zwei mögliche Gründe, von denen einer nicht zutraf.

- **Jedes Feld sagt, was ihm fehlt.** Statt „fehlt“ steht am Feld jede Angabe, die fehlt, mit ihrem Namen: bei Feld 19 zum Beispiel „Kraftstoff an Bord“, „Personen an Bord“ und „Name des Piloten“. Welche Lücke zu welchem Feld gehört, sagt der Kern (`FplItem::missing`); die Abflugzeit steht an Feld 13 und an Feld 18, weil dort das Datum des Flugs steht.
- **Ein Tipp führt zur Eingabe.** Das gilt für die Angabe am Feld und für die Warnzeile darüber; beide nennen in einer kleinen Zeile, wohin der Tipp führt. Drei Ziele gibt es:

| Ziel | Für | Was passiert |
| --- | --- | --- |
| Eingabe auf der Seite „Flugplan“ | Personen an Bord, Ausweichplätze, Name des Piloten, Typ, Muster in Worten, Feld 10a und 10b, Farbe | Die Seite rollt zur Eingabe und setzt die Schreibmarke hinein |
| Planung | Route (Start- oder Zielplatz, zu viele Punkte), Abflugzeit, Auswahl des Flugzeugs, Kraftstoff an Bord, Navlog | Die Seite schließt sich, die Planung zeigt den Schritt, und dort steht „Zurück zum Flugplan“, bis der Pilot den Flug wechselt oder eine Seite öffnet, die nicht zum Flugzeug gehört. Die Liste der Flugzeuge und die Angaben eines Flugzeugs lassen den Weg zurück stehen: Dort wird die Lücke geschlossen |
| Angaben des Flugzeugs | Kennzeichen, Reisegeschwindigkeit, Verbrauch im Reiseflug | Die Angaben des Flugzeugs legen sich über die Seite; „Zurück“ führt wieder zum Flugplan |

- **Die Meldung nennt den wirklichen Grund.** Für die Höchstflugdauer unterscheidet der Kern: kein Flugzeug gewählt; beim Flugzeug fehlt der Verbrauch im Reiseflug; es gibt kein Navlog (und warum); Kraftstoff an Bord ist nicht angegeben. Der letzte Fall ist der, den Rene hatte, und der Satz dazu lautet „Höchstflugdauer fehlt: Kraftstoff an Bord ist nicht angegeben. Einen vollen Tank nimmt die App für den Flugplan nicht an“. Ohne gewähltes Flugzeug führen alle Lücken, die vom Flugzeug kommen, zur Auswahl des Flugzeugs.
- **Der Kern entscheidet, die App zeichnet.** Was fehlt, der Satz dazu und das Ziel kommen aus `ofd_core::flightplan` (`FplGapNote`, `FplTarget`); der Command `flightplan.resolve` führt hin, und den Weg zurück nennt die Seite Planung (`PlanPage::back_to`).

### „Voll getankt“ (FUEL-004)

**Am 28.12.2026 wieder aus der App entfernt.** Rene hat den Knopf auf dem iPad gesehen: „Der sieht einfach nicht gut aus da unten, wo er jetzt ist.“ Er stand als einzelner grauer Knopf in einer eigenen Zeile unter dem Feld „Kraftstoff an Bord“. Der Command `flight.fuel-full` und die Brücke bleiben, die App ruft sie nicht auf; die Menge trägt der Pilot im Feld ein, dessen Vorgabe den vollen Tank nennt („voll 100“). Was unten zu dem Knopf steht, beschreibt den Stand vom 27.12.2026.

Rene am 27.12.2026: „Voll getankt wäre glaube ich eine gute Idee.“ Neben „Kraftstoff an Bord“ steht ein grauer Knopf mit der Menge, zum Beispiel „Voll getankt (150 l)“. Ein Tipp macht den ausfliegbaren Tankinhalt des gewählten Flugzeugs zur Angabe des Piloten (Command `flight.fuel-full`). Den Knopf gibt es nicht ohne Flugzeug, nicht ohne Tankinhalt im Profil und nicht, wenn genau diese Menge schon angegeben ist. Die Regel dahinter bleibt: Ohne Angabe rechnet die Planung ersatzweise mit dem vollen Tank und sagt das; im Flugplan steht eine Höchstflugdauer nur mit einer Angabe des Piloten.

### Abweichungen und Auslegungen

- **Der Weg zurück aus der Planung ist ein eigener Knopf,** „Zurück zum Flugplan“. Die Planung ist ein Bereich und keine Seite über dem Flugplan; ohne den Knopf wären es zwei Tipps über das Briefing.
- **Am Feld steht die Angabe, die einzutragen ist, nicht der Name der Lücke:** für die Höchstflugdauer „Kraftstoff an Bord“ oder „Verbrauch im Reiseflug“, ohne Flugzeug „Flugzeug“.
- **Im Programm `ofd fpl`** steht dasselbe in einer Zeile: `Feld 19  Ergänzende Angaben: fehlt (Kraftstoff an Bord, Personen an Bord, Name des Piloten)`.
- **„Voll getankt“ gibt es nur für den Abflug,** nicht für „getankt“ an einer Zwischenlandung.

### In der App

- **Seite „Flugplan“.** Oben stehen die Lücken als Warnzeilen: der Satz des Kerns, klein darunter der Ort, rechts ein Pfeil. An den Feldern steht je Lücke eine Zeile „fehlt: Kraftstoff an Bord“ mit dem Ort darunter und einem Pfeil, mindestens 44 Punkt hoch. Rot ist nur das Wort „fehlt:“. Hat ein Feld einen Inhalt und eine Lücke (Feld 18 mit Datum, aber ohne Muster in Worten), stehen beide untereinander.
- **Ein Tipp gibt zuerst weiter, was getippt ist,** und fragt dann den Kern nach dem Ziel. Lehnt der Kern eine Eingabe ab, bleibt die Seite stehen und sagt warum.
- **Eingabe auf der Seite:** Die Seite rollt hin, die Zeile ist drei Sekunden grau hinterlegt, die Schreibmarke steht im Feld. Im Hochformat stehen die Eingaben unter dem Formular; die Seite rollt dorthin.
- **Eine fertige Eingabe schließt die Lücke sofort:** mit der Eingabetaste oder wenn die Tastatur zugeht. Vorher brauchte es „Angaben übernehmen“ oder „Zurück“; ohne das stünde „fehlt“ nach dem Tippen weiter da.
- **Planung:** Der Schritt steht da, die Zeile ist hinterlegt, bei „Kraftstoff an Bord“ steht die Schreibmarke im Feld. Bei Abflugzeit, Flugzeug, Route und Navlog ist der Abschnitt hinterlegt. Unten links neben „Weiter“ steht grau „Zurück zum Flugplan“, in jedem Schritt an derselben Stelle; im Briefing steht „Simulieren“ daneben.
- **„Voll getankt (100 l)“** stand bis zum 28.12.2026 als grauer Knopf unter dem Feld „Kraftstoff an Bord“ und ist auf Renes Wunsch entfernt.
- **„Flugzeug ändern“:** Die Seite rollt zu Kennzeichen, Reisegeschwindigkeit oder Verbrauch, hinterlegt die Zeile und setzt die Schreibmarke hinein. „Sichern“ führt zurück zum Flugplan.
- **Sprachausgabe:** „Kraftstoff an Bord fehlt. Eintragen in der Planung, Schritt Flugzeug“ am Feld; an der Warnzeile der Satz des Kerns und derselbe Ort.

### Bilder

Alle aus dem Simulator (iPad Air 11 Zoll), Flug EDAZ → EDDC mit Abflugzeit, Flugzeug mit Tankinhalt 100 l und Verbrauch 28 l/h, ohne Kraftstoff an Bord, ohne Personen, ohne Pilot.

| Bild | Was es zeigt |
| --- | --- |
| ![](img/c3-flugplan-fehlt-quer.jpg) | Seite „Flugplan“ quer: drei Warnzeilen mit Ort und Pfeil |
| ![](img/c3-flugplan-feld-19.jpg) | Feld 19 nennt die drei Angaben, die fehlen |
| ![](img/c3-flugplan-fehlt-hoch.jpg) | Hochformat: Warnzeilen und Feld 19 auf einen Blick |
| ![](img/c3-flugplan-fehlt-quer-nacht.jpg) | Dieselbe Seite bei Nacht |
| ![](img/c3-flugplan-feld-19-nacht.jpg) | Feld 19 bei Nacht |
| ![](img/c3-flugplan-zurueck.jpg) | Planung, Schritt „Flugzeug“, nach dem Sprung vom Flugplan: 100 l im Feld „Kraftstoff an Bord“, unten „Zurück zum Flugplan“ neben „Weiter“ |
| ![](img/c3-flugplan-zurueck-hoch.jpg) | Dasselbe im Hochformat |
| ![](img/c3-flugplan-zurueck-briefing-hoch.jpg) | Briefing im Hochformat: „Zurück zum Flugplan“, „Simulieren“ und „Flug starten“ in einer Reihe, die Zeile der Quellen darüber |
| ![](img/c3-flugplan-eingabe.jpg) | Tipp auf „Personen an Bord“: die Schreibmarke steht im Feld (die Hinterlegung war beim Foto schon vorbei) |
| ![](img/c3-flugplan-eingabe-hoch.jpg) | Hochformat: Die Seite ist zur Eingabe gerollt, die Zeile ist hinterlegt |
| ![](img/c3-flugplan-vollstaendig.jpg) | Nichts fehlt mehr: Feld 19 mit `E/0328 P/2 … C/ERIKA MUSTER`, „Meldung kopieren“ ist schwarz |
| ![](img/c3-flugplan-feld-18.jpg) | Feld 18 mit Inhalt und Lücke: Datum und „fehlt: Muster in Worten“ |
| ![](img/c3-flugplan-verbrauch-fehlt.jpg) | Beim Flugzeug fehlt der Verbrauch: Der Satz nennt genau das |
| ![](img/c3-flugplan-flugzeug-aendern.jpg) | Der Tipp darauf: „Flugzeug ändern“ liegt über der Seite, „Verbrauch im Reiseflug“ ist hinterlegt |
| ![](img/c3-flugplan-ohne-flugzeug.jpg) | Ohne gewähltes Flugzeug: eine Warnzeile „Für den Flug ist kein Flugzeug gewählt. Davon hängen ab: …“ in drei Zeilen, an den Feldern 7, 9 und 10 „fehlt: Flugzeug“ |
| ![](img/c3-flugplan-reisegeschwindigkeit-fehlt.jpg) | Beim Flugzeug fehlt die Reisegeschwindigkeit: eine Warnzeile in zwei Zeilen, an den Feldern 15 und 16 „fehlt: Reisegeschwindigkeit“ |
| ![](img/c3-flugplan-planung-flugzeug.jpg) | Der Tipp darauf: Planung, Schritt „Flugzeug“, der Abschnitt mit „Flugzeug wählen“ hinterlegt |

### Was beim Ansehen auffiel

Gesehen im Simulator, bei Tag und Nacht, hoch und quer. Auf dem iPad ist davon noch nichts geprüft.

- **Durchgespielt und in Ordnung:** Flugplan öffnen, bei Feld 19 auf „Kraftstoff an Bord“ tippen, in der Planung die Menge angeben (am 27.12.2026 noch mit „Voll getankt“), „Zurück zum Flugplan“, dann „Personen an Bord“ und „Name des Piloten“ auf der Seite; danach ist die Meldung da. Ebenso der Weg über den fehlenden Verbrauch (Flugzeug ändern, Wert eingeben, „Sichern“, wieder auf dem Flugplan) und der Weg ohne gewähltes Flugzeug.
- **Im Kern nachgezogen:** Der Weg zurück ging verloren, sobald der Pilot in der Planung die Liste der Flugzeuge öffnete. Genau das muss er aber, wenn dem Flug das Flugzeug fehlt. Die Seiten des Flugzeugs lassen den Weg zurück jetzt stehen (Test `fpl_002_the_way_back_survives_choosing_the_aircraft`).
- **In der App nachgezogen:** Wechselt der Pilot in der Planung den Schritt, geht die Tastatur zu. Vorher blieb die Schreibmarke in einem Feld, das nicht mehr zu sehen war, und die Tastatur verdeckte die Knöpfe unten.
- **Im Hochformat stehen im Briefing drei Knöpfe unten.** Mit der Zeile der Quellen in derselben Reihe brach „Flug starten“ um; dort steht die Zeile jetzt über den Knöpfen. In den anderen Schritten und im Querformat ist die Reihe wie zuvor.
- **Solange die Tastatur offen ist, fehlt die untere Reihe der Planung,** also auch „Zurück zum Flugplan“. Das war schon so und gilt für alle Eingaben der Planung. Nach einer getippten Menge schließt sie der Pilot selbst (Taste der Tastatur oder die Seite rollen). Wer nach dem Sprung nur „Zurück zum Flugplan“ sucht, sieht den Knopf erst dann.
- **Ohne Flugzeug standen fünf Warnzeilen mit demselben Grund oben** (Kennzeichen, Typ, Reisegeschwindigkeit, Flugzeit, Höchstflugdauer), und alle führten zur selben Stelle (das Bild davon ist ersetzt). Nach der Durchsicht zusammengefasst: Haben mehrere Lücken denselben Grund und denselben Ort der Eingabe, steht oben eine Zeile, zum Beispiel „Für den Flug ist kein Flugzeug gewählt. Davon hängen ab: Kennzeichen, Typ, Ausrüstung und Farbe, Reisegeschwindigkeit, Flugzeit, Höchstflugdauer“; ebenso, wenn beim Flugzeug die Reisegeschwindigkeit fehlt oder es kein Navlog gibt. An den Feldern bleibt jede Lücke für sich. Die Regel steht im Kern (`StageFlightPlan::warnings`, Test `fpl_002_one_cause_is_one_warning`), die Seite zeichnet diese Zeilen. Gesehen im Simulator, quer bei Tag: Ohne Flugzeug steht der Satz in drei Zeilen da, ohne Reisegeschwindigkeit in zwei, nichts ist abgeschnitten. Der Tipp führt wie zuvor zum Ziel (Planung, Schritt „Flugzeug“, oder „Flugzeug ändern“ mit der Schreibmarke bei der Reisegeschwindigkeit), und die Sprachausgabe bekommt den ganzen Satz und den Ort. Fehlt die Reisegeschwindigkeit, steht die Höchstflugdauer mit in dieser Zeile, auch wenn zusätzlich der Kraftstoff an Bord fehlt; die Zeile dazu erscheint, sobald die Reisegeschwindigkeit da ist. Am Feld 9 bricht der Ort unter „fehlt: Flugzeug“ um, weil der Name des Felds lang ist.
- **Der Ort unter der Angabe am Feld ist klein** (Schriftgrad der Fußnoten). Er ist lesbar, im Flug aber nichts für einen schnellen Blick; die Seite ist eine Seite der Planung.
- **Die Bildschirmtastatur** habe ich auf der Seite „Flugplan“ und in der Planung im Hochformat gesehen: Das Feld steht über ihr. Im Querformat lief der Simulator mit der Tastatur des Mac.
- **Nicht gesehen:** Abflugzeit, Route und Navlog als Ziel in der Planung (gleicher Weg wie beim Flugzeug, nur ein anderer Abschnitt), das Kennzeichen als Ziel in „Flugzeug ändern“ (Reisegeschwindigkeit und Verbrauch sind gesehen), die zusammengefassten Zeilen im Hochformat und bei Nacht, ein Flug mit mehreren Etappen, die Sprachausgabe mit eingeschaltetem VoiceOver (die Texte stehen im Baum der Bedienungshilfen so, wie oben genannt).

## Luftfahrtdaten von selbst aktuell (28.12.2026, APP-008)

Die App holt Navigationsdaten und Luftfahrtlayer jetzt selbst ([decisions/0014](decisions/0014-luftfahrtdaten-im-takt.md)). Dafür ist kein neues Bedienelement auf der Karte entstanden; alles steht an Stellen, die es schon gibt:

- **Der Wechsel der Daten ist eine Meldung** links oben wie jede andere: „Luftfahrtdaten aktualisiert“, darunter der Stand. Sie hat keinen Knopf, steht zwei Minuten und geht von selbst (wie „Route geändert“). Im Bereich Flug gibt es sie nie, weil die Daten dort nicht wechseln.
- **Ein großes Paket ist eine Meldung mit zwei Knöpfen:** „Neue Basiskarte verfügbar“, darunter „3,1 GB · Stand 20.12.2026“, rechts „Laden“ (dunkel) und „Später“ (hell mit dunklem Rand), im Aufbau der Meldung zur Simulation. Beide Meldungen zeigen einen Pfeil nach unten im Kreis, kein Warndreieck: Ein neuer Stand und ein Angebot sind keine Warnung. Sie steht nur in Planung und Nachbereitung, nie im Bereich Flug und nie, solange das Flugzeug rollt. „Laden“ öffnet Einstellungen, „Daten“, wo der Fortschritt des Pakets wie bisher steht; „Später“ nimmt die Meldung für sieben Tage weg.
- **Der Stand und der Schalter stehen unter Einstellungen, „Daten“** im neuen Abschnitt „Von selbst aktuell“ zwischen „Auf dem Gerät“ und „Auf der Ablage“: ein Satz („Zuletzt nach neuen Daten gesehen vor 12 min · Kein neuerer Stand verfügbar“; nicht „aktuell“, weil auch der neueste Stand alt sein kann; bei einem Fehlversuch rot mit dem Grund) und der Schalter „Nur im WLAN laden“. Die Texte kommen aus dem Kern, wie beim Schalter zum Zielplatz.
- **Das Briefing** sagt in der Zeile „Daten“, wenn die App länger als sieben Tage nicht nachsehen konnte. Eine eigene Zeile gibt es dafür nicht.
- **Was sich nicht geändert hat:** Stand und Alter jeder Quelle stehen weiter in der Zeile unten und unter Einstellungen; die Meldung zu veralteten Daten erscheint, wann und wo sie es vorher tat. Nur ihre zweite Zeile sagt jetzt, was die App weiß: „Kein neuerer Stand, nachgesehen vor 12 min“, wenn sie in den letzten sieben Tagen nachgesehen und nichts Neueres gefunden hat, sonst wie bisher „Aktualisieren unter Einstellungen“.

Auslegungen, die Renes Wort brauchen: „Laden“ führt zu den Einstellungen statt die Meldung nur verschwinden zu lassen, damit zu sehen ist, dass etwas geschieht. Der Abschnitt heißt „Von selbst aktuell“. Die Meldung zum Wechsel erscheint auf jeder Seite, nicht nur auf der Karte.

### Gesehen im Simulator (28.12.2026)

iPad Air 11 Zoll, gegen die echte Ablage bei GitHub; nicht auf dem iPad. Das Angebot in den Bildern ist erfunden (`karte-de-2099-01-01.1` über `-ofdCatalogFile`).

![Einstellungen, „Daten“: Abschnitt „Von selbst aktuell“ mit dem Stand des Nachsehens und dem Schalter, darüber die Meldung zum neuen Stand](img/app-008-einstellungen.jpg)

![Karte der Planung mit der Meldung „Luftfahrtdaten aktualisiert“](img/app-008-meldung-aktualisiert.jpg)

![Dieselbe Meldung auf der Planungsseite](img/app-008-meldung-aktualisiert-planung.jpg)

![Angebot der Basiskarte auf der Karte im Hochformat](img/app-008-angebot-hoch.jpg)

![Angebot auf der Planungsseite im Querformat: Die Überschrift bricht neben den Knöpfen um](img/app-008-angebot-quer.jpg)

![Einstellungen im Bereich Flug: „Stand 28.11.2026 ist geladen und gilt nach dem Flug“](img/app-008-gilt-nach-dem-flug.jpg)

Was dabei auffiel:

- **Eine Meldung, die nach dem Öffnen einer Seite kommt, liegt über dem Inhalt** (UX-042). Beim Angebot fällt das mehr auf als sonst, weil es stehen bleibt, bis der Pilot tippt: in der Planung im Hochformat über „Strecke“ und „Flugzeit“, quer über „Reserve“ und „Tageslicht“, in den Einstellungen über dem Knopf „Daten“ (erstes Bild). War die Meldung beim Öffnen schon da, rückt die Seite darunter.
- **„Luftfahrtdaten sind 30 Tage alt · Aktualisieren unter Einstellungen“ steht neben „Luftfahrtdaten aktualisiert“.** In der Probe tragen altes und neues Paar denselben Stand; mit einem wirklich neuen Stand verschwindet die erste Meldung. Der Satz „Aktualisieren unter Einstellungen“ passt aber nicht mehr zu einer App, die selbst nachsieht. **Behoben am 28.12.2026:** Die zweite Zeile sagt jetzt „Kein neuerer Stand, nachgesehen vor …“, und die Einstellungen sagen „Kein neuerer Stand verfügbar“ statt „Luftfahrtdaten sind aktuell“ (die Bilder oben zeigen noch den alten Wortlaut).
- **Im schmalen Feld der Planungsseite im Querformat** war die Überschrift des Angebots abgeschnitten („Neue Basiskarte verfüg…“). Sie bricht jetzt in zwei Zeilen um; das Feld bleibt so hoch wie die anderen.
- **Nicht gesehen:** das Laden nach „Laden“ (das erfundene Paket steht nicht in der Liste der Einstellungen), ein Fehlversuch in Rot, das Verhalten über Mobilfunk.

## Meldungen zu Lufträumen am Boden (27.12.2026)

Rene am 27.12.2026 vom iPad: In der Planung tauchte immer wieder für eine Sekunde eine Meldung zu einem Beschränkungsgebiet auf („Warnung · Im Luftraum · bestätigt“) und schob die Seite hin und her. Seine Frage dazu: ob es nicht erst im Bereich Flug Sinn ergibt, das anzuzeigen.

### Die Ursache

Das iPad lag am Boden in einem Beschränkungsgebiet. Im Stand, vor allem im Haus, nennt die Ortung für einzelne Fixe ein paar Knoten und einen Kurs. Die Luftraumwarnung hielt das Flugzeug dann für eine Sekunde für rollend, fand es in dem Gebiet und zeigte die Meldung, und zwar als bestätigt, weil ein Luftraum, in dem man losrollt, als bekannt gilt. Mit dem nächsten Fix stand das Flugzeug wieder, und die Meldung verschwand. Auf einer Seite steht die Meldung im Hochformat über dem Inhalt; jedes Erscheinen schob ihn nach unten und jedes Verschwinden wieder hoch.

Das ist aus dem Code und aus Renes Beschreibung geschlossen und mit Tests nachgestellt, die vorher rot waren. Am Gerät gemessen hat die Ausreißer niemand.

### Was jetzt gilt

1. **Ein Ausreißer im Stand ist keine Bewegung (ALR-011).** Aus dem Stand beginnt die Vorausschau unter 15 kt erst, wenn die Bewegung 3 Sekunden anhält. Ab 15 kt zählt der erste Fix, im Flug ändert sich nichts. Das gilt in jedem Bereich und steht in `ofd-alerts`.
2. **In Planung und Nachbereitung ruht die Luftraumwarnung, bis das Flugzeug rollt oder fliegt (ALR-012).** Am Boden beim Planen gibt es keine Meldung zu einem Luftraum und keinen Ton. Rollt das Flugzeug los, wechselt die App wie bisher in den Bereich Flug; wer im Flug nach „Planung“ wechselt, behält die Warnungen. Erkennt die App das Rollen nicht, weil die Ortung zu ungenau ist, reicht ein Fix mit Fluggeschwindigkeit.
3. **Im Bereich Flug bleibt es wie bisher:** Im Stand wartet die Warnung, in Bewegung läuft sie, und der Luftraum, in dem man losrollt, steht als bestätigt da.
4. **Eine Meldung verschiebt keine Seite (UX-042).** Der Platz der Meldungen wird festgelegt, wenn die Seite erscheint: im Hochformat zwischen Kopf und Inhalt, so hoch wie die Meldungen, die dann da sind; im Querformat neben der Überschrift. Solange die Seite offen ist, ändert er sich nicht. Kommt eine Meldung dazu, schwebt sie über dem Inhalt, an derselben Stelle und mit kräftigerem Schatten. Geht eine Meldung, bleibt ihr Platz leer. Dasselbe gilt für „2 weitere Meldungen“: Aufklappen schiebt nicht, es schwebt. Das gilt für die Planung und für jede Seite; die Meldungen auf der Karte sind davon unberührt.

### Was an den Seiten noch auffällt

Gesehen im Simulator (iPad Air 11 Zoll), nicht auf dem iPad. Bilder: `docs/img/c3-meldung-seite-*.jpg`.

![Planung im Hochformat: Eine Meldung ist dazugekommen und schwebt über der Ergebniszeile](img/c3-meldung-seite-planung-hoch-meldung.jpg)

- **Eine schwebende Meldung verdeckt Inhalt.** In der Planung im Querformat sind es in der Ergebniszeile „Reserve“ ganz und „Tageslicht“ zum großen Teil, im Hochformat „Strecke“ und „Flugzeit“; in den Einstellungen mit aufgeklappten Meldungen die ersten Zeilen der Listen. Weg ist das erst, wenn die Meldung geht, die Seite neu geöffnet wird (dann bekommt die Meldung ihren Platz) oder man zuklappt. In der Planung am Boden kommt eine Meldung zu einem Luftraum seit ALR-012 nicht mehr; es bleiben Meldungen wie das Alter der Daten, die beim Öffnen meist schon dastehen.
- **Im Querformat bleibt der Platz neben der Überschrift immer frei** (400 Punkt), auch ohne Meldung. Sonst bräche die Überschrift anders um, wenn eine Meldung kommt.
- **Stehen beim Öffnen zwei Meldungen da,** ist der Kopf im Querformat zwei Felder hoch und bleibt es. Geht eine, bleiben rund 100 Punkt leer, bis die Seite neu geöffnet wird.
- **Der kräftigere Schatten liegt auf der ganzen Spalte,** sobald etwas schwebt. Bei Nacht ist er nicht zu sehen; die Felder heben sich dort durch ihre Farbe ab.
- **Drehen des Geräts legt den Platz neu fest,** ebenso die Rückkehr zur Planung von der Karte oder einer anderen Seite.
- **Nicht gesehen:** eine schwebende Meldung mit eigener Aktion antippen (geprüft ist der Tipp nur an „Weniger anzeigen“), „Route geändert“ mit „Rückgängig“ auf einer Seite, eine Meldung, die ihre Höhe ändert, Drehen bei offener Seite, andere Seiten als Planung und Einstellungen, und die Planung am Boden zusammen mit der Behebung im Kern.

### Auslegungen

- **Rene sagte „im Flugmodus“.** Gebaut ist: im Bereich Flug, und in den anderen Bereichen, sobald das Flugzeug rollt oder fliegt. Sonst nähme ein Wechsel nach „Planung“ im Flug die Warnungen weg ([decisions/0007](decisions/0007-bereiche-nach-flugphase.md), Punkt 3).
- **Die Wartezeit gilt nur unter 15 kt.** So ändert sich für keinen Flug etwas, und kein bestehender Test musste sich ändern. Ein einzelner Ausreißer über 15 kt im Stand zeigt im Bereich Flug weiter für eine Sekunde eine Meldung; in Planung und Nachbereitung erst über 40 kt.
- **Die übrigen Meldungen bleiben in der Planung,** zum Beispiel das Alter der Luftfahrtdaten.

## Zweite Runde vom iPad (28.12.2026)

Rene hat den Stand `52b72ed` am 28.12.2026 auf dem iPad gesehen (Flugplan, „Voll getankt“, Meldungen). Drei Rückmeldungen, alle drei gebaut:

### „Voll getankt“ ist wieder weg

Seit dem 28.12.2026 gibt es einen neuen Platz dafür, siehe „Voll getankt in der Zeile“ am Ende.

Der Knopf stand als einzelner grauer Knopf in einer eigenen Zeile unter dem Feld „Kraftstoff an Bord“. Rene: „Der sieht einfach nicht gut aus da unten, wo er jetzt ist.“ Er ist aus der App entfernt; Command und Brücke bleiben (FUEL-004). Daraus ist Regel 7 geworden: Neues fügt sich ein.

| Bild | Was es zeigt |
| --- | --- |
| ![](img/c3-flugplan-planung-kraftstoff.jpg) | (Bild am 28.12.2026 neu aufgenommen, es zeigt die Zeile jetzt mit dem Knopf in der Zeile.) Planung, Schritt „Flugzeug“, nach dem Sprung vom Flugplan: die Zeile „Kraftstoff an Bord“ hinterlegt, im Feld die Vorgabe „voll 100“, darunter gleich „Reserve“ |
| ![](img/c3-flugplan-planung-kraftstoff-hoch.jpg) | Dasselbe im Hochformat |

Gesehen im Simulator: ohne Angabe und mit getippter Menge, hoch und quer; keine leere Zeile, keine doppelte Linie. Der Weg vom Flugplan (Feld 19, „fehlt: Kraftstoff an Bord“, Menge tippen, „Zurück zum Flugplan“) geht wie zuvor.

### Das Alter der Daten steht als Meldung nur auf der Karte (UX-043)

Rene: „Dass die Luftfahrtdaten 30 Tage alt sind, muss auch nicht auf jeder Seite stehen. Vielleicht zeigen wir es nur auf der Karte an, weil da sieht man es ja auf jeden Fall.“

- **Die Meldung „Luftfahrtdaten sind n Tage alt“ steht nur da, wenn die Karte zu sehen ist:** im Flug, in der Planung und in der Nachbereitung auf der Karte. Auf der Seite Planung, auf der Seite Nachbereitung und unter jeder Seite (Flugplan, Flüge, Einstellungen und die übrigen) steht sie nicht.
- **Sichtbar bleibt das Alter überall** (AGENTS.md, „Datenalter und Quelle sind immer sichtbar“): Jede Seite nennt unten in der Zeile der Quellen Quelle, Stand und Alter („openAIP, Stand 28.11.2026 (30 Tage alt)“). Im Briefing steht es dazu in der Zeile „Daten“ der Liste („älter als ein AIRAC-Zyklus“, als Hinweis), in den Einstellungen je Paket.
- **Alles andere zu den Daten wird weiter überall gemeldet:** ein fehlendes Paket, ein abgelehntes Paket, verschiedene Stände von Luftfahrtlayer und Navigationsdaten.
- **Wo die Meldung steht, entscheidet der Kern** (`Core::display`, `MessageInputs::data_age`): Er weiß, ob die Karte zu sehen ist oder eine Seite.

**Auslegung:** Im Gespräch war „auf der Karte und im Briefing“. Im Briefing nennt die Liste das Alter schon in ihrer Zeile „Daten“. Eine zusätzliche Meldung nur in diesem einen Schritt wäre beim Wechsel der Schritte gekommen und gegangen und hätte den Inhalt verdeckt oder verschoben (UX-042); deshalb steht dort keine.

### Die App öffnet mit der Karte (UX-044)

Rene: „Karte sollte auch immer der Default sein, wenn man die App öffnet.“

- **Nach dem Start ist die Karte zu sehen, in jedem Bereich.** In der Planung führt „Plan“ auf die Seite, in den Schritt Route; in der Nachbereitung führt derselbe Knopf auf ihre Seite.
- **Die Karte beginnt, wie sie bisher begann:** Sie folgt der eigenen Position im Maßstab zum Fliegen; ohne Position zeigt sie Deutschland im Überblick. Die Route ist als Linie zu sehen. Die ganze Route zeigt weiter „Karte“ auf der Seite Planung; das beim Start zu tun, hätte das Folgen beendet.
- **Danach bleibt alles wie bisher:** Wer im Menü in die Planung wechselt, einen Flug anlegt oder öffnet, steht auf der Seite; die Nachbereitung beginnt nach einem Wechsel des Bereichs mit ihrer Seite.
- **Ohne Daten öffnen sich beim ersten Start weiter die Einstellungen** im Abschnitt „Daten“, über der Karte.
- **Fünf bestehende Tests nannten die Seite als Beginn** und sind an den neuen Beginn angepasst (`ux_010_empty_flight_is_a_new_flight`, `ux_010_place_is_state_in_the_core`, `ux_030_over_the_planning_page_a_sheet_is_higher`, an der Brücke `ux_010_plan_page_through_the_bridge` und `ux_021_pages_through_the_bridge`). Das ist die gewollte Änderung, kein Test ist schwächer geworden.

### In der App und im Simulator (zweite Runde)

Gesehen im Simulator (iPad Air 11 Zoll), nicht auf dem iPad.

| Bild | Was es zeigt |
| --- | --- |
| ![](img/c3-start-karte.jpg) | Die App gleich nach dem Start, quer: die Karte, links oben die Meldung zum Alter der Daten, rechts „Plan“, „Ebenen“, „Menü“ |
| ![](img/c3-start-karte-hoch.jpg) | Dasselbe im Hochformat; ohne Position zeigt die Karte Deutschland mit der Route als Linie |
| ![](img/c3-planung-ohne-datenalter.jpg) | Nach „Plan“: die Seite Planung, Schritt Route, ohne die Meldung und ohne leeren Platz |
| ![](img/c3-planung-ohne-datenalter-hoch.jpg) | Dasselbe im Hochformat; die Zeile der Quellen unten nennt „30 Tage alt“ |
| ![](img/c3-einstellungen-ohne-datenalter-hoch.jpg) | Einstellungen: ohne die Meldung, das Alter steht je Paket und in der Zeile der Quellen |

- **Die Seite erscheint gleich mit ihrem Stand.** „Plan“, „Karte“, ein Schritt und der Tipp auf eine Zeile mit Ort holen den Stand des Kerns sofort; vorher kamen die Meldungen erst mit dem nächsten Takt. Erscheint die Seite Planung wieder, misst sie den Platz der Meldungen neu (UX-042); vorher nahm sie die Höhe von eben, und die gehörte zu den Meldungen der Karte.
- **Beim Start blitzt die Seite nicht auf:** Die Vorgabe der Ansicht ist in der App wie im Kern die Karte.
- **Gesehen:** Start und Neustart in Planung und Nachbereitung, hoch und quer, Tag und Nacht. „Plan“ und zurück; zwischen den vier Schritten bewegt sich oberhalb der Reiter nichts (Bildvergleich). Flüge, Flugplan, Einstellungen ohne die Meldung. Im Flug die Karte mit der Meldung, die Einstellungen darüber ohne. Nachbereitung: Seite ohne, Karte mit. Menü → „Planung“ aus dem Flug, neuer und geöffneter Flug: Seite.
- **Nicht gesehen:** der erste Start ohne Daten (der Weg im Code ist unverändert), der Start mit echter Position (im Simulator ist die Ortung aus), eine Meldung, die auf Karte und Seite zugleich steht, beim Wechsel.
- **Startargumente für Bildschirmfotos:** neu `-ofdPlanView page` und `-ofdPage debrief`; `-ofdPlanStep …` führt weiter auf die Seite.

Aufgefallen, nichts dazu gebaut:

- **Im Menü der Planung gibt es keinen Eintrag „Flugplan“;** er liegt im Schritt Briefing unter „Zum Flug“. Von der Karte nach dem Start sind es drei Tipps (Plan, Briefing, Flugplan).
- **Im Hochformat bleibt beim Start ohne Position oben ein heller Streifen ohne Karte,** weil der Ausschnitt Deutschland über den Rand der Basiskarte reicht. Das war schon so, ist jetzt aber das erste Bild der App.
- **Im Flug steht die Meldung zum Alter dauerhaft als Feld unter den Flugdaten.** Das entspricht der Vorgabe; ob Rene sie im Flug immer sehen will, ist eine Frage an ihn.

### Im Flug folgt die Karte wieder (UX-045)

Beim Bau von UX-044 gefunden: Das Folgen schaltete nur „Zentrieren“ wieder ein. Wer sich in der Planung mit „Karte“ die Route ansah oder die Karte verschob und dann losrollte, sah im Flug die Route und nicht das eigene Flugzeug. Jetzt gilt: Wechselt die App in den Bereich Flug, im Menü, mit „Flug starten“ oder von selbst beim Losrollen, folgt die Karte dem Flugzeug. Verschiebt der Pilot sie im Flug, bleibt sie stehen, bis er „Zentrieren“ tippt. Das stand auf keiner Liste von Rene; es ist eine Fehlerbehebung mit Test (`ux_045_the_map_follows_again_when_the_flight_begins`, vorher rot).

## „Voll getankt“ in der Zeile (28.12.2026)

Nachdem der erste Knopf entfernt war, hat Rene einen Entwurf verlangt: „Mach für die Funktion mal einen Vorschlag, erst mal nur grafisch, und zeig mir das, und wenn mir das gefällt, dann können wir das wieder einbauen.“ Gezeichnet waren drei Stellen (Leinwand, Runde 4): in der Zeile vor dem Feld, als offener Punkt oben im Schritt, über der Tastatur. Rene hat am 28.12.2026 „In der Zeile vor dem Feld“ gewählt.

| Entwurf | Was er zeigt |
| --- | --- |
| ![](img/entwurf-c3-voll-getankt.jpg) | Nichts angegeben: Der Knopf steht in der Zeile „Kraftstoff an Bord“ vor dem Feld, im Feld die Vorgabe „voll 100“, oben „mit vollem Tank gerechnet“ |
| ![](img/entwurf-c3-voll-getankt-an.jpg) | Nach dem Tipp: Der Knopf ist dunkel mit Haken, im Feld steht die Menge, der Hinweis oben ist weg |

Was gilt:

- **Der Platz:** in der Zeile „Kraftstoff an Bord“, direkt vor dem Feld. Keine eigene Zeile, nichts verschiebt sich (Regel 7).
- **Das Maß:** so hoch wie das Feld daneben, im Aussehen der Wortknöpfe „Wechseln“ und „Ändern“ (Regel 2).
- **Der Knopf bleibt stehen** und zeigt seinen Zustand, wie jede Kachel unter „Ebenen“: aus ist grau, an ist dunkel mit Haken. Die Beschriftung ist „Voll getankt“ ohne Menge; die Menge steht im Feld daneben.
- **An ist er, wenn genau der volle Tank angegeben ist,** mit dem Knopf oder von Hand. Ein voller Tank, den die Planung ohne Angabe nur annimmt, schaltet ihn nicht ein. Das sagt der Kern (`FlightStatus::full_tank`, an der Brücke `FlightView.full_tank`).
- **Ein Tipp auf den eingeschalteten Knopf nimmt die Angabe zurück** (Auslegung: Im Entwurf stand nur, dass eine andere Menge ihn ausschaltet. Ein Knopf, der an ist und auf einen Tipp nichts tut, wäre nicht zu verstehen, und ein versehentlicher Tipp muss sich zurücknehmen lassen).
- **Ohne Flugzeug und ohne Tankinhalt im Profil gibt es den Knopf nicht;** die Zeile sieht dann aus wie bisher.
- **Nur für den Abflug,** nicht für „getankt“ an einer Zwischenlandung (wie am 27.12.2026).
- **Sprachausgabe:** „Voll getankt, 100 Liter“, dazu der Zustand als gewählt oder nicht gewählt.

### In der App und im Simulator

Gesehen im Simulator (iPad Air 11 Zoll, Flug EDAZ → EDDC, Zweisitzer mit 100 l Tank), nicht auf dem iPad.

| Bild | Was es zeigt |
| --- | --- |
| ![](img/c3-flugplan-planung-kraftstoff.jpg) | Quer, nach dem Sprung vom Flugplan: die Zeile hinterlegt, der Knopf aus, im Feld die Vorgabe „voll 100“ |
| ![](img/c3-flugplan-planung-kraftstoff-hoch.jpg) | Dasselbe im Hochformat |
| ![](img/c3-voll-getankt-an.jpg) | Quer, nach dem Tipp: der Knopf dunkel mit Haken, 100 im Feld, oben kein „mit vollem Tank gerechnet“ |
| ![](img/c3-voll-getankt-an-hoch.jpg) | Dasselbe im Hochformat |
| ![](img/c3-voll-getankt-nacht-hoch.jpg) | Bei Nacht |

- **Gebaut:** Der Knopf steht zwischen Beschriftung und Feld und ist so hoch wie das Feld. Ob es ihn gibt und ob er an ist, kommt allein vom Kern (`flight.fullTank`). Tipp bei aus: `flight_fill_tank`; Tipp bei an: die Angabe wird zurückgenommen. Das Feld folgt dem Kern (an: die Menge, aus: leer mit der Vorgabe); der übernommene Text geht nicht noch einmal an den Kern.
- **Gesehen:** hoch und quer, Tag und Nacht, nichts abgeschnitten, nichts bricht um. Aus, an, zweiter Tipp: Feld und Einheit bleiben am Platz, der Knopf wird mit dem Haken nach links breiter. Von Hand: „100“ schaltet ihn an, „60“ aus, ein leeres Feld aus. Abgelehnte Menge („105“): Meldung, Feld rot, Knopf grau; ein Tipp auf den Knopf setzt 100 ohne Rot. Oben kommt und geht „mit vollem Tank gerechnet“. Ohne Flugzeug und mit einem Flugzeug ohne Tankinhalt: kein Knopf. Anderes Flugzeug mit kleinerem Tank: der Knopf ist aus und nennt gesprochen dessen Menge. Weg vom Flugplan (Feld 19): Zeile hinterlegt, Tipp auf den Knopf, „Zurück zum Flugplan“, die Lücke ist geschlossen.
- **Nicht gesehen:** die eingeblendete Tastatur (im Simulator ist eine angeschlossen), VoiceOver gehört (nur Text und Zustand gelesen), das iPad.

Aufgefallen:

- **Steht die Liste ganz oben, rückt die Zeile beim Umschalten doch,** im Hochformat um 76 Punkte. Der Grund ist die Liste „Punkte offen“ oben im Schritt: Mit der Angabe fällt dort der Punkt „Kraftstoff: … Was an Bord ist, ist nicht angegeben“ weg, ohne Angabe kommt er wieder. Das war beim Tippen von Hand schon so, fällt mit einem Knopf aber mehr auf, weil er unter dem Finger wegrückt. Ist „Punkte offen“ aus dem Bild gerollt (quer der übliche Fall, auch nach dem Sprung vom Flugplan), bleibt alles stehen. Nichts daran geändert: Das betrifft die Liste der offenen Punkte, nicht den Knopf, und ist eine Frage an Rene.
- **Die Schreibmarke bleibt nach dem Tipp im Feld,** die Tastatur also offen wie nach einer Eingabe von Hand. Nimmt die App sie weg, rollt die Liste.
- **Der Schritt „Flugzeug“ bekommt durch den Tipp nicht von selbst den Haken,** anders als im Entwurf: Dort war nichts anderes offen, in der App ist es oft noch „Masse und Schwerpunkt“.
- **Der Knopf hat die Ecken der Wortknöpfe (Radius 10), das Feld daneben 8.**

