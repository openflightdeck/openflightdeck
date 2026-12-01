# M9 Flugzeug und Checklisten: was gebaut ist und was offen ist

Stand: 1.12.2026, im Pull Request zu M9

Abnahmekriterium laut Fahrplan: Steig- und Sinkflug aus dem Flugzeugprofil im Navlog, Masse und Schwerpunkt stimmt mit der Handrechnung aus dem Flughandbuch, eigene Checklisten im Flugmodus bedienbar. Was sich rechnen lässt, ist mit Tests belegt (`docs/parity.md`, UNITS-005, ACFT-002, ACFT-006, FUEL-003, WB-001 bis WB-003, BRF-003, CHK-001, CHK-002, PHASE-011, CLI-009); die Festlegungen dahinter stehen in [decisions/0010](decisions/0010-flugzeug-und-checklisten.md). Hier steht, was sich am Bildschirm zeigt und was offen ist.

In der Flugansicht ist ein einziger Knopf dazugekommen, „Checkliste“, und nur, wenn das gewählte Flugzeug Checklisten hat. Alles andere steht im Flugzeug, in der Spalte „Planen“ und in „Bereit zum Flug“.

**Die App bringt kein Flugzeug mit, also auch kein Beladeblatt und keine Checkliste.** Jede Zahl gibt der Pilot aus Flughandbuch und Wägebericht ein. Der Kern prüft, ob die Zahlen brauchbar sind, nicht, ob sie zum Flugzeug passen. Maßgeblich bleibt das Flughandbuch, und das steht in der App an jedem Ergebnis.

## Das Flugzeug, Stufe 2

Der Bildschirm eines Flugzeugs hat vier neue Abschnitte. Jede Angabe ist freiwillig.

- **Steig- und Sinkflug:** je Phase Rate in ft/min, Geschwindigkeit und Verbrauch. Nur die Rate ist nötig; ohne Geschwindigkeit gilt die Reisegeschwindigkeit, ohne Verbrauch der im Reiseflug.
- **Rollen und Überziehen:** Kraftstoff für Anlassen und Rollen in Litern und die Mindestgeschwindigkeit in Landekonfiguration (VS0).
- **Masse und Schwerpunkt:** ein Schalter „Beladeblatt“ und dahinter das Blatt: Einheiten (kg oder lb; m, mm oder Zoll), Leermasse mit Schwerpunkt, Höchstmassen, Stationen mit Hebelarm und Höchstlast, Hebelarm und Dichte des Kraftstoffs, die Punkte der Hüllkurve.
- **Checklisten:** die Liste der Checklisten dieses Flugzeugs, zum Anlegen, Ändern, Umordnen und Löschen.

Ein Feld, das sich nicht als Zahl lesen lässt, ist rot umrandet; „Sichern“ nennt dann das Feld. Was der Kern ablehnt (eine Hüllkurve ohne Fläche, eine Höchstmasse unter der Leermasse), steht mit Grund da.

## Steig- und Sinkflug im Navlog

Nennt das Flugzeug eine Steigrate, steigt das Navlog vom Startplatz mit dieser Rate zur Reiseflughöhe und rechnet erst ab dort mit der Reisegeschwindigkeit; mit einer Sinkrate sinkt es so, dass das Flugzeug am Zielplatz in Platzhöhe ankommt. Der Wind geht in beide ein. Unter den Summen stehen das Ende des Steigflugs und der Beginn des Sinkflugs mit Strecke und Zeit, und ein Satz, was eingerechnet ist, etwa „Eingerechnet: Steigflug, Sinkflug, Rollen. Nicht eingerechnet: Ausweichplatz.“

Reicht die Route nicht bis zur Reiseflughöhe, sagt das Navlog, welche Höhe erreicht wird. Ohne Angaben im Flugzeug rechnet es wie bisher.

Im Höhenprofil ist die Linie der Route dann kein waagerechter Strich mehr, sondern der geplante Verlauf mit Steig- und Sinkflug.

**Für die Lufträume ändert sich nur etwas, wenn das Flugzeug flacher steigt oder sinkt als 200 ft je NM.** Dann gilt um Start und Ziel der flachere, geplante Verlauf, und es bleiben eher mehr Lufträume als „möglich“ stehen. Enger wird der Bereich nie ([decisions/0010](decisions/0010-flugzeug-und-checklisten.md), Punkte 9 und 10).

## Kraftstoff

Das Urteil zum Kraftstoff rechnet mit dem Verbrauch im Steig- und Sinkflug und zieht den Kraftstoff fürs Rollen vor dem Abheben ab. Im Abschnitt „Kraftstoff“ steht eine Zeile „Davon fürs Rollen“, und der Satz darunter sagt, was das Urteil enthält.

## Masse und Schwerpunkt

In der Spalte „Planen“ steht nach dem Kraftstoff der Abschnitt „Masse und Schwerpunkt“. Hat das Flugzeug ein Beladeblatt, trägt der Pilot je Station ein, was dort liegt. Der Kraftstoff kommt aus dem Flug: was an Bord ist, abzüglich Rollen, bei der Landung abzüglich der Route.

Gezeigt wird:

- **das Urteil** in einer Zeile: im zulässigen Bereich, nicht zulässig mit dem Grund, oder nicht beurteilt mit dem, was fehlt;
- **der Beladeplan** Zeile für Zeile mit Masse und Hebelarm, darunter die Summen ohne Kraftstoff, beim Abflug und bei der Landung;
- **die Hüllkurve** als Zeichnung mit den drei Punkten und der Linie dazwischen, die der Schwerpunkt mit dem Verbrauch entlangwandert;
- **jede Überschreitung mit Betrag,** etwa „Abflugmasse 2,4 kg über der höchstzulässigen“;
- **Hinweise,** die keine Grenze verletzen: mit vollem Tank gerechnet, Schwerpunkt ohne Hüllkurve nicht beurteilt, Landung ohne Navlog nicht beurteilt, Schwerpunkt wandert mit weniger Kraftstoff als geplant aus dem Bereich.

„Bereit zum Flug“ hat eine siebte Zeile „Masse und Schwerpunkt“ nach dem Kraftstoff. „In Ordnung“ steht nur da, wenn alles angegeben und nichts verletzt ist; ohne Beladeblatt oder Beladung ist sie „nicht geprüft“.

Dasselbe aus dem Programm `ofd`, mit dem erfundenen Zweisitzer aus `fixtures/flight/aircraft-zweisitzer.json`:

```
$ ofd wb --aircraft fixtures/flight/aircraft-zweisitzer.json --load "Pilot und Fluggast=150" --load Gepäck=10 --fuel 60
Masse und Schwerpunkt: Zweisitzer (D-ETWO)

                                      Masse     Hebelarm
  Leermasse                        530,0 kg      0,245 m
  Pilot und Fluggast               150,0 kg      0,143 m
  Gepäck                            10,0 kg      0,824 m
  Kraftstoff                        41,0 kg      0,824 m

                                      Masse  Schwerpunkt
  Ohne Kraftstoff                  690,0 kg      0,231 m
  Abflug                           731,0 kg      0,264 m

Kraftstoff: 60 l an Bord, 3 l fürs Rollen, 57 l beim Abheben.
Masse und Schwerpunkt im zulässigen Bereich.
Hinweis: Landung nicht beurteilt: Ohne Navlog fehlt der Kraftstoff für die Route.
```

Von Hand nachgerechnet: 530 · 0,245 + 150 · 0,143 + 10 · 0,824 = 159,54 kg m, durch 690 kg sind 0,231 m. Dazu 57 l · 0,72 kg/l = 41,04 kg bei 0,824 m: 193,36 kg m durch 731,04 kg sind 0,264 m.

Mit 160 kg vorn, 12 kg Gepäck und 73 l an Bord meldet dasselbe Flugzeug „Abflugmasse 2,4 kg über der höchstzulässigen“.

## Checklisten

Eine Checkliste wird als Text geschrieben, ein Punkt je Zeile. Steht in der Zeile eine Punktreihe, ein Tabulator, ein Gedankenstrich oder ein Doppelpunkt, wird der Teil dahinter zur Antwort („Bremse .... gesetzt“). Jede Checkliste ist „normal“ oder „Notfall“.

- **Beim Planen** steht im Abschnitt „Flug“ die Zeile „Checklisten“ mit der Zahl und der nächsten offenen, etwa „2 Checklisten · als nächste: Vor dem Anlassen“.
- **Im Flug** öffnet der Knopf „Checkliste“ die Liste: Notfall-Checklisten oben, darunter die normalen. In einer Checkliste sind die Punkte große Zeilen; ein Tipp auf die Zeile hakt ab oder nimmt zurück, und der breite Knopf „Bestätigen“ am unteren Rand hakt den nächsten offenen Punkt ab, ohne dass man ihn treffen muss. Ist eine Checkliste fertig, bietet die App die nächste offene an.
- **Die Haken gehören zum Flug** und überstehen einen Neustart. „Alle Haken zurücknehmen“ beginnt von vorn.

Die App bietet keine Checkliste von selbst an und hakt nichts von selbst ab.

## Abheben und Aufsetzen

Nennt das Flugzeug seine Mindestgeschwindigkeit, richten sich danach die Schwellen, mit denen der Kern ohne Höhe über Grund entscheidet, ob das Flugzeug fliegt: „fliegt noch“ ab 0,7 · VS0 (mindestens 15 kt), „abgehoben“ ab 1,1 · VS0. Größer als die festen Werte (25 kt und 40 kt) werden sie nie. Ein UL mit VS0 = 30 kt, das bei starkem Gegenwind mit 22 kt über Grund anfliegt, gilt damit nicht als gelandet.

## Programm `ofd`

- `ofd plan --aircraft <datei>` rechnet das Navlog mit Steig- und Sinkflug aus einer Flugzeugdatei.
- `ofd brief --aircraft <datei> --load <station>=<masse>` zeigt die Zeile „Masse und Schwerpunkt“ in „Bereit zum Flug“.
- `ofd wb` rechnet Masse und Schwerpunkt; mit Datenpaket und Wegpunkten kommt die Landung dazu.
- `ofd checklist --aircraft <datei> [<name>]` zeigt die Checklisten.

Das Format der Flugzeugdatei steht am Anfang von `crates/ofd-cli/src/aircraft.rs`.

## Was offen ist

1. **Vergleich mit einem echten Flughandbuch.** Die Rechnung ist gegen eine unabhängige Rechnung mit erfundenen Flugzeugen geprüft. Das Abnahmekriterium nennt die Handrechnung aus dem Flughandbuch: Rene trägt das Beladeblatt eines seiner Flugzeuge ein und vergleicht das Beladebeispiel aus dem Handbuch mit dem, was die App zeigt. Bis dahin bleibt WB-001 „in Arbeit“.
2. **Steig- und Sinkflug gegen das Flughandbuch.** Gleiches gilt für Zeit und Kraftstoff im Steigflug: gegen die Tabelle im Handbuch eines echten Flugzeugs hat das noch niemand gehalten.
3. **Durchsicht von `ofd-units` und `ofd-alerts`** durch Rene, wie bei jeder Änderung an diesen Crates.
4. **Die vier Testprofile aus M7c** (DA 20-A1, DA 40-180, Cessna 152, Cessna 172 N) haben noch keine Angaben der Stufe 2. Sie sind weiter ungeprüft; mit Steigleistung und Beladeblatt ergänzt werden sie am besten in einem Zug mit der Prüfung gegen die Flughandbücher.

Was M9 bewusst nicht hat: Checklisten, die zur Flugphase von selbst erscheinen; eine Steigtabelle je Höhe und Temperatur; Hüllkurven als Moment über Masse; Start- und Landestrecken; ein Beladeblatt für Flugzeuge, deren Hebelarme nach vorn wachsen.
