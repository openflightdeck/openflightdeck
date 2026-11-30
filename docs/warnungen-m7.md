# M7 Warnungen und Vertikalprofil: was gebaut ist und was am Bildschirm geprüft wurde

Stand: 29.11.2026

Abnahmekriterium laut Fahrplan: Luftraum-Vorausschau mit drei Stufen und Ton, Vertikalprofil; Simulatorflüge ohne Fehlalarm. Dazu gehört seit M4 die Zusage, dass der Planer ab M7 nach Flughöhe unterscheidet. Was sich rechnen lässt, ist mit Tests belegt (`docs/parity.md`); die Festlegungen dahinter stehen in [decisions/0006](decisions/0006-luftraumwarnungen.md). Hier steht, was sich am Bildschirm zeigt und was offen ist.

## Was der Kern jetzt kann

| Command | Was er tut | Nachweis |
| --- | --- | --- |
| `map.inspect`, `route.plan` (wie bisher) | Nennen zu jedem Luftraum die Frequenzen mit Rufnamen, die die Quelle führt | PHASE-007 |
| `position.report` (wie bisher) | Rechnet mit jedem Fix die Luftraumwarnungen neu, auch wenn niemand die Anzeige abfragt | ALR-001, ALR-004, ALR-009 |
| `alerts.acknowledge` | Quittiert eine Warnung oder alle gezeigten | ALR-005 |
| `alerts.settings` | Setzt die Schwellen der drei Stufen und den senkrechten Abstand | ALR-002 |
| `altimeter.qnh` | Setzt das QNH für Grenzen als Flugfläche, in Warnungen, Planer und Profil | ALR-007, PLN-005 |
| `plan.altitude` | Setzt die geplante Reiseflughöhe; der Planer ordnet die Lufträume danach und nennt den Abstand zum Gelände | PLN-005, PRF-003 |
| `profile.describe` | Das Vertikalprofil: am Boden die ganze Route, im Flug voraus | PRF-001, PRF-002 |
| `position.simulate` (wie bisher) | Die Simulation fliegt jetzt die geplante Route in der geplanten Höhe ab | SIM-001 |

Die Warnlogik selbst liegt in `ofd-alerts`: Vorausschau, Stufen, Haltezeit, Quittieren, der Vergleich der Höhe mit den Höhengrenzen, die Einstufung der Lufträume, die geplante Flughöhe gegen die Lufträume und das Gelände im Streifen um die Route. Der Kern verdrahtet und formuliert.

Das Programm `ofd` benutzt dieselben Commands:

```
ofd plan --data <paket> --terrain <geländepaket> --altitude 3500 --qnh 1013 EDAZ EDDC
ofd replay --data <paket> --flight 1 fixtures/alerts/flights-de.json
```

`ofd replay` spielt einen simulierten Flug durch den Kern und schreibt jede Änderung der Warnungen mit ihrem Zeitpunkt:

```
Von Westen in die Kontrollzone Leipzig, 2000 ft
  100 kt über Grund, ohne QNH, Dauer 15:46
  05:40  Hinweis   CTR LEIPZIG: Einflug in 2:59 · 5,0 NM (Klasse D · GND bis 2500 ft AMSL)
                   rufen: LEIPZIG TOWER SOUTH 121.105 MHz (EDDP)
  06:40  Vorsicht  CTR LEIPZIG: Einflug in 1:59 · 3,3 NM (Klasse D · GND bis 2500 ft AMSL)
  07:40  Warnung   CTR LEIPZIG: Einflug in 0:59 · 1,7 NM (Klasse D · GND bis 2500 ft AMSL)
  Ende nach 15:47, Warntöne: 1
```

## Wie gewarnt wird

- **Vorausschau:** eine gerade Linie entlang des Kurses über Grund, drei Minuten weit. Aus der Strecke bis zur seitlichen Grenze und der Geschwindigkeit über Grund folgt die Zeit bis zum Eintritt.
- **Drei Stufen:** Hinweis ab drei Minuten, Vorsicht ab zwei, Warnung ab einer Minute und im Luftraum. Nur die Warnung ist rot und hat einen Ton. Die Schwellen lassen sich im Bildschirm „Daten“ einstellen.
- **Nicht jeder Luftraum warnt gleich:** Kontrollzonen, Lufträume C und D und Beschränkungsgebiete bis zur Warnung; TMZ, RMZ und Gefahrengebiete bis Vorsicht; Sprunggebiete als Hinweis; FIR, FIS-Sektoren und Luftraum E gar nicht. Was nur nach NOTAM aktiv ist, höchstens Vorsicht.
- **Die Höhe entscheidet mit:** Rot wird es nur, wenn die Höhe im Luftraum liegt. Bis 200 ft darüber oder darunter bleibt es bei Vorsicht mit dem Abstand; weiter weg bleibt es still. Fehlt die Höhe, das QNH für eine Flugfläche oder das Gelände für eine Grenze über Grund, bleibt es ebenfalls bei Vorsicht, und die Warnung sagt, was fehlt.
- **Kein Flackern:** Eine Stufe bleibt mindestens zehn Sekunden stehen, nachdem ihr Anlass entfallen ist.
- **Quittieren:** Ein Tipp auf die Warnung. Sie bleibt als schmale Zeile sichtbar, solange der Luftraum voraus liegt oder das Flugzeug darin ist, und verschwindet zehn Sekunden danach. Still bleibt sie, bis der Luftraum fünf Minuten lang keinen Anlass mehr gab. Mehrere quittierte Warnungen stehen zusammen in einer einzigen Zeile. Wer einen Hinweis quittiert und weiterfliegt, bekommt Vorsicht und Warnung trotzdem.
- **Wo das Flugzeug losrollt,** gilt der Luftraum als bekannt: Die Kontrollzone des Startplatzes steht als quittierte Zeile da.

## Wen rufen

Auf Renes Wunsch sind die Frequenzen der Lufträume aus M7b vorgezogen (PHASE-007). openAIP führt im Export für DE 361 Frequenzen an 349 der 764 Lufträume: bei allen 55 TMZ, allen 31 RMZ, allen 13 FIS-Sektoren, 59 von 158 Lufträumen C und D über Flughäfen, aber nur bei 4 von 63 Kontrollzonen. Der Import übernimmt sie mit Rufnamen; die Datenbank hat dafür Schema 3, ältere Pakete bleiben lesbar.

- **In der Warnung** steht die Frequenz des Luftraums. Führt die Quelle dort keine, nimmt der Kern vor einer Kontrollzone den Turm des Flugplatzes darin, nach einer festen Regel und nur, wenn sie eindeutig ist. Zusammen haben 403 Lufträume eine Angabe.
- **In „Was ist hier“, in der Liste der Route und in `ofd plan`** steht die Frequenz bei jedem Luftraum, der eine führt, auch beim FIS-Sektor.

![Hinweis vor dem Luftraum D Dresden mit der Frequenz aus den Daten](img/m7-frequenz.jpg)

- Im Simulator mit dem Paket `navdata-de-2026-11-28.3`: Der Hinweis vor dem Luftraum D Dresden nennt „MUENCHEN RADAR 125,875“, wie openAIP es am Luftraum führt.

## Simulierte Flüge ohne Fehlalarm

`fixtures/alerts/flights-de.json` enthält zwölf Flüge durch echte Lufträume bei Leipzig, Dresden, Dessau und Berlin. Zu jedem steht für jede Sekunde, vor welchem Luftraum in welcher Stufe gewarnt werden muss. Die Erwartung stammt aus `tools/alert-fixtures/flights_reference.py`, das unabhängig vom Kern rechnet: GeographicLib für den Flug, ebene Geometrie in einer Projektion um die Mitte des Flugs für Schnitt und Lage, eine eigene Tabelle für die Einstufung. Der Kern rechnet stattdessen mit Vektoren auf der Kugel.

| Flug | Was er zeigt | Ergebnis |
| --- | --- | --- |
| Von Westen in die Kontrollzone Leipzig, 2000 ft | Warnung vor der Zone; die Lufträume D darüber bleiben still | Hinweis, Vorsicht, Warnung auf die Sekunde, ein Ton |
| In 3000 ft über die Kontrollzone | 500 ft über der Zone: vor ihr nichts, Warnung vor dem Luftraum D ab 2500 ft | so |
| In 2600 ft knapp über der Zone | 100 ft darüber: Vorsicht, kein Rot | so |
| 3 km nördlich an der Zone vorbei | der Kurs führt nicht hinein | keine Warnung |
| 500 m neben der Nordgrenze entlang | der Kurs läuft neben der Grenze her | keine Warnung |
| Auf die Zone zu, 105 s vorher abdrehen | Vorsicht, kein Rot | so |
| Steigflug von unten in den Luftraum D (ab 3500 ft) | darunter still, im Steigflug Vorsicht, beim Durchstoßen Rot | so |
| Durch die TMZ Dresden in 8000 ft, QNH 1003 | höchstens Vorsicht | so |
| Dasselbe ohne QNH | Flugflächen nicht sicher vergleichbar: höchstens Vorsicht, auch vor dem Luftraum D bis FL75 | so |
| Durch das Sprunggebiet Dessau | Hinweis | so |
| Durch das Beschränkungsgebiet Melpitz (nur nach NOTAM) | höchstens Vorsicht | so |
| Durch das Beschränkungsgebiet Kummersdorf | Warnung | so |

Der Test im Kern spielt die Flüge durch die Commands und prüft in jeder der 9042 Sekunden: Der Kern zeigt nur, was die unabhängige Rechnung in dieser Stufe kennt, und nichts davon fehlt. Die Zeit bis zum Eintritt weicht um weniger als 1,5 Sekunden ab; gefordert sind 5. Über alle Flüge gibt es sechs Warnungen mit Ton und keine einzige falsche.

Die Flüge sind erfunden und die Lufträume ungeprüft: Dass eine Warnung zur richtigen Zeit kommt, ist gerechnet; dass die Grenze in den Daten stimmt, zeigt erst der Vergleich mit der ICAO-Karte.

## Im Simulator geprüft (iPad Pro 11 Zoll, iOS 27)

Mit den veröffentlichten Paketen samt Gelände. Die Simulation flog eine kurze Route von Westen auf Leipzig zu, in 2000 ft mit 100 kt.

![Hinweis vor der Kontrollzone Leipzig](img/m7-hinweis.jpg)

- **Hinweis:** eine Zeile mit Zeit, Strecke und der Frequenz des Turms. Die Grenze der Zone ist auf der Karte blau hervorgehoben. Unten das Profil voraus: Gelände aus dem Geländepaket, die Kontrollzone bis 2500 ft, darüber der Luftraum D, die eigene Höhe als Linie.

![Vorsicht](img/m7-vorsicht.jpg)

- **Vorsicht:** zwei Minuten vorher wird aus der Zeile eine große Fläche in Amber, die Grenze auf der Karte ebenso.

![Warnung](img/m7-warnung.jpg)

- **Warnung:** eine Minute vorher rot, mit Ton. Die ganze Fläche quittiert; das Feld rechts hat 22 mm.

![Quittiert](img/m7-quittiert.jpg)

- **Quittiert:** eine schmale Zeile mit der laufenden Zeit, die Grenze auf der Karte tritt zurück.

![Mehrere quittierte Warnungen in einer Zeile](img/m7-quittiert-mehrere.jpg)

- **Mehrere quittiert:** Nach Renes Probe auf dem iPad am 30.11.2026 (drei quittierte Zeilen untereinander deckten die Karte zu) stehen sie zusammen in einer Zeile: die Zahl und die Namen, gleiche Namen nur einmal. Ein Tipp klappt die einzelnen Zeilen mit ihrer laufenden Zeit auf und wieder zu. Im Bild der Kreisflug der Simulation bei Schönhagen mit hochgedrehten Schwellen.

![Planen mit Flughöhe](img/m7-planen.jpg)

- **Planen mit Flughöhe:** Dresden über Klasdorf nach Berlin in 3500 ft. Die Liste trennt „in Reiseflughöhe durchflogen“, „im Steig- oder Sinkflug möglich“, „nicht sicher zu sagen“ und „darüber oder darunter“. Ein Punkt in Rot, Amber oder Blau zeigt, bis zu welcher Stufe ein Luftraum warnen kann. Das Profil der ganzen Route zeigt die geplante Höhe gestrichelt und den flachsten Steig- und Sinkflug gepunktet.
![Warnung bei App im Hintergrund](img/m7-hintergrund.jpg)

- **App im Hintergrund** (ALR-009): Mit einer bewegten Position des Simulators (`simctl location start`, 100 kt auf die Zone zu) und der App im Hintergrund kam die Warnung eine Minute vor der Grenze als Mitteilung. Oben rechts zeigt das System, dass die App den Standort weiter benutzt. Die Fixe kamen also weiter an, und der Kern hat ohne Anzeige gewarnt.
- **Ohne Höhe vom Empfänger** (der Simulator liefert keine): Die Warnung vor der Kontrollzone blieb bei Vorsicht mit dem Satz „Höhe unbekannt: Der Empfänger nennt keine“. Die Lufträume, in denen das Flugzeug beim ersten Fix schon war, standen als quittierte Zeilen da.

## Sicherheitszuschlag für das Gelände

Das Höhenmodell gibt schroffe Gipfel zu niedrig wieder. Der Zuschlag (30 % des Höhenunterschieds im Umkreis von 500 m, höchstens 200 m) mit der echten Geländedatei auf einer Linie über den Gipfel:

| Gipfel | wahr | Höhenmodell | Zuschlag | Gelände samt Zuschlag |
| --- | --- | --- | --- | --- |
| Großglockner | 12 461 ft | 12 010 ft | 560 ft | 99 ft über dem Gipfel |
| Watzmann | 8901 ft | 8720 ft | 660 ft | 479 ft darüber |
| Zugspitze | 9718 ft | 9680 ft | 660 ft | 582 ft darüber |
| Brocken | 3743 ft | 3740 ft | 130 ft | 127 ft darüber |
| Flachland bei Schönhagen | | | bis 50 ft | |

Am Großglockner ist die Reserve klein. Drei gemessene Alpengipfel sind wenig; im Hochgebirge ersetzt der Zuschlag keine Karte.

## Was nur am Gerät zu prüfen ist

- **Der Ton.** Im Simulator nicht zu hören. Im Bildschirm „Daten“ gibt es „Ton probieren“.
- **Warnungen bei gesperrtem Bildschirm** (ALR-009). Im Simulator kam die Warnung bei App im Hintergrund an. Ob das iPad die Fixe auch bei gesperrtem Bildschirm weiter liefert und der Ton dann zu hören ist, zeigt nur das Gerät. Beim ersten Start fragt die App, ob sie Mitteilungen senden darf; ohne die Erlaubnis bleibt es beim Ton.
- **Die Höhe des echten Empfängers.** Wie weit sie vom Höhenmesser abweicht, zeigen erst Flüge.

Probe von Rene am 30.11.2026 auf dem iPad Air 4, mit dem simulierten Flug und hochgedrehten Schwellen: Der Ton kam bei der roten Warnung, die Mitteilung bei gesperrtem Bildschirm („Ja, Ton kam, hat alles funktioniert“). Ob der echte Empfänger bei gesperrtem Bildschirm in Bewegung weiter jede Sekunde einen Fix liefert, hat damit noch niemand gesehen; das zeigt die erste Fahrt oder der erste Flug.

## Was noch offen ist

- **Betriebszeiten und NOTAM-Aktivierung** kennt der Kern nicht. Ein Beschränkungsgebiet „MON-FRI“ warnt auch am Sonntag. Über Schönhagen liegt in den Daten das Gebiet ED-R12A (GND bis 3500 ft): Wer dort in 2500 ft kreist, bekommt es angezeigt.
- **Barometrische Höhe** gibt es nicht; verglichen wird die Höhe aus dem Satellitenempfänger.
- **Hindernisse** fehlen im Profil und im Abstand zum Gelände. Beides sagt das ausdrücklich.
- **Eine Geländewarnung im Flug** gibt es nicht; sie steht nicht im Umfang des MVP. Das Profil zeigt das Gelände voraus mit der eigenen Höhe.
- **Steig- und Sinkflug** sind nicht geplant. Der Planer hält um Start und Ziel jeden Luftraum für möglich, den ein flacher Verlauf treffen kann (M9 bringt Flugzeugprofile).
- **Die Frequenzen** hat noch kein Mensch gegen das Luftfahrthandbuch gehalten, weder die am Luftraum noch die Zuordnung des Turms zur Kontrollzone. Fünf der 97 Kontrollzonen, RMZ und ATZ bleiben ohne Angabe. Die Zeile „Nächste Zone“ mit der FIS-Frequenz des Sektors kommt mit M7b.
- **Das Paket mit den Frequenzen** (`navdata-de-2026-11-28.3`, Schema 3, samt Luftfahrtlayer mit derselben Version) ist seit dem 29.11.2026 veröffentlicht, wieder geladen und geprüft. Auf dem iPad muss es noch über „Daten“ geladen werden; mit den älteren Paketen (Schema 2) nennt die Warnung nur den Turm vor Kontrollzonen.
- **Kurven** sieht die Vorausschau nicht voraus: Ein Luftraum neben dem Kurs warnt erst, wenn der Kurs hineinführt.
- **Sprachausgabe** statt Ton ist nicht gebaut.
- **Die Bedienung** ist auf das Nötige beschränkt: Die Schwellen stehen vorläufig im Bildschirm „Daten“, das QNH in der Spalte „Planen“. Die Gliederung in Bereiche kommt mit M7b.
