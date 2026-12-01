# M7c Flug und Flugzeug: was gebaut ist und was am Bildschirm geprüft wurde

Stand: 1.12.2026

Abnahmekriterium laut Fahrplan: Ein Flug lässt sich mit einem gewählten Flugzeug planen, ohne eine Leistungszahl zu tippen; die App sagt, ob Kraftstoff und Tageslicht reichen; ein Wechsel des Flugzeugs rechnet alles neu; die bisherigen Eingaben sind als erstes Profil erhalten. Was sich rechnen lässt, ist mit Tests belegt (`docs/parity.md`, ACFT-001, ACFT-003 bis 005, PLN-006 bis 009, FUEL-001 und 002, BRF-001, PHASE-010); die Festlegungen dahinter stehen in [decisions/0008](decisions/0008-flug-und-flugzeug.md). Hier steht, was sich am Bildschirm zeigt und was offen ist.

Die Bedienung ist auf das Nötige beschränkt. Das Aufräumen des Bildschirms im Flug ist weiter vorgemerkt (`STATUS.md`); mit M7c ist die Spalte „Planen“ länger geworden.

## Flugzeug

Oben in der Spalte „Flug planen“ steht das Flugzeug. Ein Tipp öffnet die Liste, ein zweiter wählt. Navlog und Kraftstoff rechnen sofort neu.

- **Jeder legt sein Flugzeug selbst an:** Name, Kennzeichen, Art, Einheit des Fahrtmessers (kt oder km/h), Reisegeschwindigkeit, Verbrauch, ausfliegbarer Tankinhalt, Reserve. Die App bringt keine Zahlen für bestimmte Muster mit.
- **Außer dem Namen ist jede Angabe freiwillig.** Was fehlt, steht als Folge da: „Ohne Reisegeschwindigkeit kein Navlog“, „Ohne Verbrauch kein Kraftstoff“, „Ohne Tankinhalt keine Vorgabe ‚voller Tank‘“.
- **Unbrauchbare Werte lehnt der Kern mit Grund ab.** Im Simulator mit einer Reisegeschwindigkeit von 2 001 790 km/h probiert: „Die Reisegeschwindigkeit muss zwischen 20 und 500 kt liegen (37 bis 926 km/h).“
- **Ändern, duplizieren, löschen:** Zeile nach links wischen. Jedes Profil nennt, wann es zuletzt geändert wurde.
- **Ohne Flugzeug** gibt es Route, Lufträume und Gelände wie bisher, aber kein Navlog.

![Die Liste der Flugzeuge; „Aquila vom Verein“ ist im Simulator angelegt, nur mit Name und Reisegeschwindigkeit](img/m7c-flugzeuge.jpg)

![Die Spalte „Flug planen“ mit gewähltem Flugzeug; die TMZ Dresden leuchtet nach einem Tipp auf ihre Zeile auf](img/m7c-planen.jpg)

Die Zahlen der Flugzeuge in den Bildern sind die vier vorgeschlagenen Testprofile (DA 20-A1, DA 40-180, Cessna 152, Cessna 172 N) aus `fixtures/aircraft/profiles-vorschlag.json`. Sie sind nicht gegen die Flughandbücher geprüft und stecken nicht in der App.

## Die bisherigen Eingaben

Beim ersten Start nach M7c macht die App aus dem, was vorher fürs Navlog gesichert war, ein Flugzeug „Mein Flugzeug“ und den ersten Flug. Im Simulator mit den Einstellungen aus M7b gestartet (100 kt, 20 l/h, 30 min Reserve, Wind 240/15, 3500 ft, Route Schönhagen–Dresden): Flugzeug, Route und Flughöhe standen da, und unter dem Flugzeug stand, dass der Tankinhalt fehlt. Ergänzt wird nichts.

## Der Flug

Ein Flug hält Flugzeug, Route, Flughöhe, Abflugzeit, Kraftstoff an Bord, Wind und, wenn sie von der Vorgabe des Flugzeugs abweicht, eine eigene Reserve. „Meine Flüge“ zeigt geplante und geflogene Flüge.

- **Tippen öffnet einen Flug** mit allem, was zu ihm gehört.
- **Nach rechts wischen:** „Noch einmal fliegen“ oder „Rückflug“ legt eine Kopie an. Flugzeug, Route, Höhe und Reserve kommen mit; Abflugzeit, Kraftstoff und Wind gehören zum Tag und bleiben leer.
- **Ein neuer Flug** nimmt das zuletzt gewählte Flugzeug.
- **Ein beendeter Flug** steht mit Flugzeit und Landungen in der Liste.

![Meine Flüge: der offene Flug, ein geplanter und ein geflogener](img/m7c-meine-fluege.jpg)

## Kraftstoff

Unter dem Navlog steht das Urteil: „Reicht“, „Reicht nur mit Griff in die Reserve“ oder „Reicht nicht“, mit dem Rest bei der Landung als Menge und Zeit. Jedes Leg nennt, was an seinem Ende noch im Tank ist.

- **Ohne Angabe gilt der volle Tank, und das steht da.**
- **Mehr an Bord, als der Tank fasst, lehnt der Kern ab.**
- **Gerechnet, nicht gemessen:** mit dem Verbrauch im Reiseflug über die Flugzeit des Navlogs, ohne Rollen, Steigflug und Ausweichplatz.
- **Im Flug** stehen ab dem Abheben zwei Uhrzeiten da: ab wann die Reserve angegriffen wird und bis wann der Kraftstoff reicht. Nur wenn der Pilot angegeben hat, was an Bord ist. Sie stehen in der Spalte „Navlog“ und im Querformat in der Datenleiste.

![Im Flug: Spalte „Navlog“ mit dem Urteil und den beiden Uhrzeiten](img/m7c-kraftstoff-im-flug.jpg)

Im Bild: 50 l an Bord, 16 l/h. Abgehoben um 00:55 Uhr; 50 l reichen 3 h 7 min, also bis 04:02 Uhr, die Reserve von 30 Minuten beginnt um 03:32 Uhr.

## Abflugzeit und Tageslicht

Mit einer Abflugzeit nennt die Spalte die Ankunft, den Sonnenuntergang am Ziel und das Ende der bürgerlichen Dämmerung, in Ortszeit mit der Weltzeit dahinter. Liegt die Ankunft nach Sonnenuntergang, steht ein Hinweis darüber; nach dem Ende der Dämmerung nennt er die Nacht.

Die Zeiten der Sonne stimmen für acht Orte in Deutschland über ein Jahr auf unter fünf Sekunden mit einer unabhängigen Rechnung überein (PyEphem). Berge am Horizont und das Wetter gehen nicht ein.

## Frequenzen in Flugreihenfolge

Unter dem Gelände steht die Liste vom Startplatz über die FIS-Sektoren und jeden Luftraum, in dem jemand zu rufen ist, bis zum Zielplatz, mit Rufname, Frequenz, Strecke ab Start und Herkunft. Für Schönhagen–Dresden in 3500 ft:

| Strecke | Was | Wen rufen |
| --- | --- | --- |
| 0,0 NM | Start EDAZ SCHOENHAGEN | SCHÖNHAGEN INFORMATION 131,155 |
| 0,0 NM | Luftraum C BERLIN | Frequenz nicht in den Daten |
| 0,0 NM | FIS LANGEN | LANGEN INFORMATION 132,650 |
| 0,0 NM | RMZ EDAZ | SCHOENHAGEN INFORMATION 131,155 |
| 3,1 NM | Luftraum C BERLIN | Frequenz nicht in den Daten |
| 20,8 NM | FIS LANGEN | LANGEN INFORMATION 125,800 |
| 56,5 NM | Luftraum D DRESDEN | MUENCHEN RADAR 125,875 |
| 64,7 NM | CTR DRESDEN | DRESDEN TOWER 122,930, vom Flugplatz EDDC |
| 68,2 NM | Ziel EDDC DRESDEN | DRESDEN TOWER 122,930 |

Fehlt eine Frequenz in den Daten, steht die Zeile trotzdem da. Gegen das Luftfahrthandbuch hat die Frequenzen noch niemand gehalten.

## Zeile und Karte

Jede Zeile, die einen Ort hat, zeigt ihn auf der Karte, wenn man sie antippt: ein Luftraum der Route oder der Auskunft „Was ist hier“ leuchtet als Fläche auf, bei einem Wegpunkt, einem Leg oder einer Frequenzzeile springt die Karte dorthin. Ein kleines Feld auf der Karte nennt, was hervorgehoben ist; ein Tipp darauf, auf dieselbe Zeile oder auf die Karte nimmt es zurück. Im Flug zeigt ein Tipp auf die Zeile „Nächste Zone“ deren Luftraum. Nennt die Zeile den Zielplatz, ändert ein Tipp nichts: Der Platz steht dann schon voraus auf der Karte.

## Bereit zum Flug

Vor „Flug starten“ steht die Liste mit fünf Zeilen. Jede hat einen von vier Zuständen mit Grund, und ein Tipp führt an die Stelle, um die es geht. Ein Gesamturteil gibt es nicht.

![Bereit zum Flug für Schönhagen–Dresden; nach dem Tipp auf eine Zeile leuchtet die TMZ Dresden](img/m7c-bereit-zum-flug.jpg)

Was sich nicht prüfen lässt, ist „nicht geprüft“ und nie „in Ordnung“: ohne Geländepaket, ohne Flughöhe, ohne Flugzeug, ohne Abflugzeit. Ein angenommener voller Tank ist ein Hinweis. Wetter, NOTAMs, Masse und Schwerpunkt prüft die Liste nicht; jeder spätere Meilenstein fügt seine Zeile hinzu.

## Zielplatz in der Zeile „Nächste Zone“

Näher als zehn Seemeilen am Zielplatz wechselt die Zeile auf ihn und nennt Frequenz, Pisten und Platzhöhe. Ein Luftraum voraus, in dem etwas zu tun ist, geht vor: Vor der RMZ oder Kontrollzone des Zielplatzes steht diese da, darin der Platz. An einem Wegpunkt, der nicht das Ziel ist, wechselt die Zeile nicht. Die Zeit bis zum Platz ist gerundet wie in der Zeile zum Ziel darüber, damit nicht zwei Zahlen für dasselbe Ziel dastehen.

![Kurz vor Lüsse: Die Zeile nennt den Zielplatz mit Frequenz, Piste und Platzhöhe](img/m7c-zielplatz.jpg)

## Programm `ofd`

```
ofd plan --data <paket> --tas 110 --burn 28 --tank 150 --fuel 60 --departure 2026-12-05T13:30Z --altitude 3500 EDAZ EDDC
ofd brief --data <paket> --tas 200 --unit kmh --burn 28 --tank 150 --departure 2026-12-05T14:30Z EDAZ EDDC
```

`ofd plan` nennt zusätzlich das Urteil zum Kraftstoff, Ankunft und Tageslicht und die Frequenzen in Flugreihenfolge; mit `--unit kmh` stehen die Geschwindigkeiten in km/h da. `ofd brief` gibt die Liste „Bereit zum Flug“ aus. Mit den veröffentlichten Paketen `navdata-de-2026-11-28.3` und `gelaende-de-2026-11-29.1` ausprobiert.

## Was offen ist

Rene hat M7c am 1.12.2026 auf dem iPad ausprobiert („ich habe es getestet, sieht alles gut aus“) und Pull Request 22 freigegeben, in dem auch `ofd_geo::sun` liegt. Die einzelnen Punkte hat er nicht eigens bestätigt.

| Punkt | Bei wem |
| --- | --- |
| Die vier Testprofile gegen die Flughandbücher halten (`fixtures/aircraft/profiles-vorschlag.json`); erst danach gelten sie als geprüft | Rene |
| Frequenzen gegen das Luftfahrthandbuch | offen, wie bei ALR-010 und PHASE-008 |

Was beim Bauen aufgefallen ist:

- **Meldungen der App nannten den Namen des Fehlertyps.** Jede Meldung des Kerns stand als `OFDCore.AppError.Failed(message: "…")` auf dem Bildschirm, weil die erzeugte Brücke das als Beschreibung liefert. Die App zeigt jetzt den Satz des Kerns. Das betraf jede Meldung seit M5.
- **Im Hochformat fehlen die Kraftstoffzeiten in der Datenleiste,** wie schon die Flugzeit: Neben der offenen Spalte ist kein Platz. Sie stehen in der Spalte „Navlog“.
- **Die Spalte „Planen“ ist lang geworden.** Flugzeug, Route, Angaben zum Flug, Navlog, Kraftstoff, Tageslicht, Gelände, Frequenzen, Lufträume und „Bereit zum Flug“ stehen untereinander. Das gehört zum vorgemerkten Aufräumen.
- **Eine Hervorhebung bleibt stehen, wenn ihr Wegpunkt aus der Route entfernt wird,** bis eine andere Zeile oder die Karte angetippt wird.
