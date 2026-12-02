# M9 Flugzeug und Checklisten: was gebaut ist, was am Bildschirm geprüft wurde und was offen ist

Stand: 2.12.2026, in `main` seit dem 2.12.2026 (Pull Request 26); die App ist auf Renes Mac gebaut, am 1.12.2026 im Simulator geprüft und auf Renes iPad installiert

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

![Das Flugzeug mit den Abschnitten zu Rollen, Überziehen und Beladeblatt](img/m9-flugzeug.jpg)

![Das Beladeblatt mit den Stationen des erfundenen Zweisitzers](img/m9-beladeblatt.jpg)

## Steig- und Sinkflug im Navlog

Nennt das Flugzeug eine Steigrate, steigt das Navlog vom Startplatz mit dieser Rate zur Reiseflughöhe und rechnet erst ab dort mit der Reisegeschwindigkeit; mit einer Sinkrate sinkt es so, dass das Flugzeug am Zielplatz in Platzhöhe ankommt. Der Wind geht in beide ein. Unter den Summen stehen das Ende des Steigflugs und der Beginn des Sinkflugs mit Strecke und Zeit, und ein Satz, was eingerechnet ist, etwa „Eingerechnet: Steigflug, Sinkflug, Rollen. Nicht eingerechnet: Ausweichplatz.“

Reicht die Route nicht bis zur Reiseflughöhe, sagt das Navlog, welche Höhe erreicht wird. Ohne Angaben im Flugzeug rechnet es wie bisher.

Im Höhenprofil ist die Linie der Route dann kein waagerechter Strich mehr, sondern der geplante Verlauf mit Steig- und Sinkflug.

![Navlog mit Steig- und Sinkflug, daneben das Profil mit dem geplanten Verlauf](img/m9-navlog-profil.jpg)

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

![Der Abschnitt „Masse und Schwerpunkt“ mit Beladeplan und Hüllkurve](img/m9-masse-schwerpunkt.jpg)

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

![Eine Checkliste im Bereich Fliegen, zwei Punkte abgehakt](img/m9-checkliste.jpg)

## Abheben und Aufsetzen

Nennt das Flugzeug seine Mindestgeschwindigkeit, richten sich danach die Schwellen, mit denen der Kern ohne Höhe über Grund entscheidet, ob das Flugzeug fliegt: „fliegt noch“ ab 0,7 · VS0 (mindestens 15 kt), „abgehoben“ ab 1,1 · VS0. Größer als die festen Werte (25 kt und 40 kt) werden sie nie. Ein UL mit VS0 = 30 kt, das bei starkem Gegenwind mit 22 kt über Grund anfliegt, gilt damit nicht als gelandet.

## Programm `ofd`

- `ofd plan --aircraft <datei>` rechnet das Navlog mit Steig- und Sinkflug aus einer Flugzeugdatei.
- `ofd brief --aircraft <datei> --load <station>=<masse>` zeigt die Zeile „Masse und Schwerpunkt“ in „Bereit zum Flug“.
- `ofd wb` rechnet Masse und Schwerpunkt; mit Datenpaket und Wegpunkten kommt die Landung dazu.
- `ofd checklist --aircraft <datei> [<name>]` zeigt die Checklisten.

Das Format der Flugzeugdatei steht am Anfang von `crates/ofd-cli/src/aircraft.rs`.

## Was am Bildschirm geprüft ist

Am 1.12.2026 im iPad-Simulator (iPad Pro 11 Zoll) auf Renes Mac, mit den vorhandenen Paketen für Deutschland und den Flugzeugen und Flügen aus M7c und M8. Die App ließ sich ohne Änderung und ohne Übersetzungsfehler bauen.

- **Flugzeug anlegen:** der erfundene Zweisitzer aus `fixtures/flight/aircraft-zweisitzer.json` mit allen Zahlen von Hand eingetippt, Beladeblatt mit zwei Stationen und fünf Punkten der Hüllkurve, zwei Checklisten. Sichern klappt; beim erneuten Öffnen stehen alle Werte wieder da. Der gesicherte Text hat Format 2; die fünf Flugzeuge und drei Flüge aus Format 1 sind erhalten.
- **Navlog:** EDAZ nach EDDC in 3500 ft zeigt „Steigflug auf 3500 ft: 6 min, 7 NM, 3 l“, „Sinkflug ab 11 NM vor dem Ziel: 6 min, 2 l“, „Kraftstoff: Rollen 3,0 l, Route 17,9 l, Reserve für 45 min 21,0 l“ und den Satz „Eingerechnet: Steigflug, Sinkflug, Rollen. Nicht eingerechnet: Ausweichplatz.“ Der Abschnitt „Kraftstoff“ hat die Zeile „Davon fürs Rollen 3,0 l“.
- **Höhenprofil:** der geplante Verlauf ist gestrichelt gezeichnet, mit Steigflug bis rund 7 NM und Sinkflug ab rund 57 NM, beim Planen und im Bereich Fliegen.
- **Masse und Schwerpunkt:** mit 150 kg vorn, 10 kg Gepäck und 60 l an Bord zeigt die App dieselben Zahlen wie `ofd wb`: ohne Kraftstoff 690,0 kg bei 0,231 m, Abflug 731,0 kg bei 0,264 m, dazu mit der Route die Landung mit 718,2 kg bei 0,254 m, „Masse und Schwerpunkt im zulässigen Bereich“. Die drei Punkte liegen in der Zeichnung innerhalb der Hüllkurve. Mit 160 kg, 12 kg und 73 l steht da „Nicht zulässig: Abflugmasse 2,4 kg über der höchstzulässigen, und 1 weitere“, und „Bereit zum Flug“ hat nach dem Kraftstoff die Zeile „Masse und Schwerpunkt“ mit „Problem“.
- **Checklisten:** beim Planen die Zeile „2 Checklisten · als nächste: Vor dem Anlassen“. Im Bereich Fliegen der Knopf „Checkliste“, die Liste mit „Motorausfall im Flug“ unter „Notfall“ oben. Ein Tipp auf die Zeile hakt ab, der Knopf „Bestätigen“ den nächsten offenen Punkt. Nach Beenden und neuem Start der App steht „2 von 4“ da; „Alle Haken zurücknehmen“ beginnt von vorn.
- **Flugzeug ohne die neuen Angaben:** mit der Cessna 172 N aus M7c rechnet das Navlog wie bisher (0:37 h statt 0:39 h, ohne Steig- und Sinkflug, „Nicht eingerechnet: Steigflug, Sinkflug, Rollen, Ausweichplatz“), der Kraftstoff hat keine Zeile fürs Rollen, im Bereich Fliegen fehlen der Knopf „Checkliste“ und der Abschnitt zur Beladung. Beim Planen steht „Nicht beurteilt: das Flugzeug hat kein Beladeblatt“ mit dem Weg zum Flugzeug.

Was dabei aufgefallen ist:

- **Die Schrift an den Punkten der Hüllkurve lag übereinander,** weil Abflug und Landung dicht beieinanderliegen. Behoben: Die Schrift rückt auseinander, die Punkte bleiben, wo der Kern sie nennt.
- **Die Autokorrektur machte aus dem Namen „Vor dem Anlassen“ ein „For dem Anlassen“.** Behoben: Namen von Checklisten und Stationen werden wie der Name des Flugzeugs ohne Autokorrektur eingegeben.
- **Das Blatt des Flugzeugs war für die vielen neuen Felder klein.** Es zeigte fünf bis sechs Zeilen auf einmal, und bis zu den Checklisten war es weit zu rollen. Behoben: Ab iOS 18 hat das Blatt die Größe einer Seite. Im Simulator gesehen: hoch und quer brauchbar, „Abbrechen“ und „Sichern“ erreichbar, Beladeblatt und Checklisten gehen weiter auf.
- **Stand mehr Kraftstoff an Bord, als der Tank fasst** (etwa nach einem Wechsel des Flugzeugs), sagte der Abschnitt „Kraftstoff“ „Nicht beurteilt“, „Masse und Schwerpunkt“ rechnete aber mit der eingetragenen Menge. Behoben im Kern: Auch Masse und Schwerpunkt sind dann nicht beurteilt, mit dem Grund (`wb_003_more_fuel_than_the_tank_is_not_assessed`). Im Simulator gesehen: „Nicht beurteilt: an Bord ist mehr Kraftstoff angegeben, als der Tank des Flugzeugs fasst“, in „Bereit zum Flug“ „nicht geprüft“.
- **Tippte man eine Menge ein, die nicht in den Tank passt, zeigte das Feld „Kraftstoff an Bord“ weiter die abgelehnte Zahl,** und der Flug rechnete mit dem, was beim Tippen zuletzt gültig war (bei „110“ mit 11 l). Den Fehler gab es seit M7c. Behoben in der App: Lehnt der Kern die Menge ab, ist die Angabe zurückgenommen (es gilt wieder der volle Tank, als Annahme bezeichnet) und das Feld rot umrandet, bis eine brauchbare Menge dasteht. Dasselbe gilt jetzt für Flughöhe, Reserve und QNH: Was leer ist oder rot umrandet, ist nicht eingegeben, und der Kern rechnet nicht mit einem älteren Wert weiter. Im Simulator gesehen: „110“ beim Zweisitzer gibt die Meldung und den roten Rand, Kraftstoff und Masse und Schwerpunkt rechnen mit 100 l und nennen das „voller Tank angenommen“; mit „60“ ist der Rand weg, das leere Feld nimmt wieder den vollen Tank an. Eine Flughöhe von 350000 ft ist rot, und das Profil hat dann keine Linie der Route; ein QNH von „10“ ist rot, und es gilt weiter das der Station.
- Der Simulator trug vom M8-Test noch einen laufenden Flug in sich. Deshalb fragt die App beim Wechsel von Fliegen nach Planen „Das Flugzeug bewegt sich“. Das ist der Stand aus M7b und hat mit M9 nichts zu tun.

Nicht geprüft: die Einheiten lb, mm und Zoll am Bildschirm, das Umordnen und Löschen von Checklisten, Stationen und Punkten, und alles am echten iPad im Flug.

## Was offen ist

1. **Vergleich mit einem echten Flughandbuch.** Die Rechnung ist gegen eine unabhängige Rechnung mit erfundenen Flugzeugen geprüft. Das Abnahmekriterium nennt die Handrechnung aus dem Flughandbuch: Rene trägt das Beladeblatt eines seiner Flugzeuge ein und vergleicht das Beladebeispiel aus dem Handbuch mit dem, was die App zeigt. Bis dahin bleibt WB-001 „in Arbeit“.
2. **Steig- und Sinkflug gegen das Flughandbuch.** Gleiches gilt für Zeit und Kraftstoff im Steigflug: gegen die Tabelle im Handbuch eines echten Flugzeugs hat das noch niemand gehalten.
3. **Der erste Start am iPad.** Die App ist über die vorhandene installiert; ob Renes Flugzeuge und Flüge danach noch da sind, hat noch niemand bestätigt. Die Einstellungen von vorher sind auf Renes Mac gesichert (`~/Code/openflightdeck-daten/ipad-sicherung-vor-m9/`).
4. **Die vier Testprofile aus M7c** (DA 20-A1, DA 40-180, Cessna 152, Cessna 172 N) haben noch keine Angaben der Stufe 2. Sie sind weiter ungeprüft; mit Steigleistung und Beladeblatt ergänzt werden sie am besten in einem Zug mit der Prüfung gegen die Flughandbücher.

Was M9 bewusst nicht hat: Checklisten, die zur Flugphase von selbst erscheinen; eine Steigtabelle je Höhe und Temperatur; Hüllkurven als Moment über Masse; Start- und Landestrecken; ein Beladeblatt für Flugzeuge, deren Hebelarme nach vorn wachsen.
