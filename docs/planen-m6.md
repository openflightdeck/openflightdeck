# M6 Planen und Navlog: was gebaut ist und was am Bildschirm geprüft wurde

Stand: 29.11.2026

Abnahmekriterium laut Fahrplan: Route am Boden bauen, Navlog mit Wind und Kraftstoff, Direct-To, Nearest. Dazu gehören die Flugplatzinfos (APT-001). Was sich rechnen lässt, ist mit Tests im Kern belegt (`docs/parity.md`); hier steht, was sich nur am Bildschirm zeigt, und was offen ist.

## Was der Kern jetzt kann

| Command | Was er tut | Nachweis |
| --- | --- | --- |
| `search` | Flugplätze, Funkfeuer und Meldepunkte über Kennung oder Namen finden | PLN-001 |
| `route.append`, `route.insert`, `route.replace`, `route.remove`, `route.move`, `route.reverse`, `route.clear` | Die Route Schritt für Schritt bearbeiten; danach stehen Legs, Lufträume und Navlog neu da | PLN-002 |
| `route.hit` | Sagen, welcher Wegpunkt oder welches Leg unter dem Finger liegt (Gummiband) | PLN-003 |
| `route.restore` und die gesicherte Route | Die Route über einen Neustart und über neue Daten retten | PLN-004 |
| `plan.parameters` | Reisegeschwindigkeit, Wind, Verbrauch und Reserve für das Navlog | FLT-001 |
| `airports.nearest` | Die 15 nächsten Flugplätze mit Entfernung, Peilung und Flugzeit | FLT-002 |
| `route.direct-to`, `route.resume`, `route.target` | Direct-To von der eigenen Position, zurück zur geplanten Route, einen Wegpunkt zum nächsten machen | FLT-002, FLT-005 |
| `airport.describe` | Pisten, Frequenzen und Höhe eines Flugplatzes | APT-001 |

Dieselben Commands benutzt das Programm `ofd`:

```
ofd plan --data <paket> --tas 100 --wind 240/15 --burn 20 EDAZ EDDC
ofd search --data <paket> eddb
ofd nearest --data <paket> 52.41,12.56
ofd airport --data <paket> EDAZ
```

## Wie gerechnet wird

- **Kurs eines Legs** ist der rechtweisende Kurs in der Mitte des Legs. Das ist der Kurs, den man auf der Karte am mittleren Meridian abgreift. Auf einem langen Leg in Ost-West-Richtung weicht der Kurs am Anfang davon um mehr als ein Grad ab.
- **Winddreieck:** Der Wind kommt aus der angegebenen Richtung, rechtweisend, wie in METAR und Windvorhersage. Daraus folgen Luvwinkel, Steuerkurs und Geschwindigkeit über Grund. Lässt sich der Kurs gegen den Wind nicht halten, steht der Grund da und kein Navlog.
- **Missweisend** wird mit der Missweisung des WMM2025 in der Mitte des Legs zum Datum der Eingabe. Die Deviation des Kompasses ist nicht eingerechnet.
- **Zeit und Kraftstoff:** Strecke durch Geschwindigkeit über Grund, Zeit mal Verbrauch. Dazu die Reserve als Flugzeit (30 Minuten, wenn nichts anderes angegeben ist).
- **Ein Wind und eine Geschwindigkeit für die ganze Route.** Steig- und Sinkflug, Rollen und Ausweichplatz sind nicht eingerechnet. Flugzeugprofile kommen mit M9, der Höhenwind mit M11.
- **Führung im Flug:** Ein Wegpunkt gilt als passiert, sobald er querab oder dahinter liegt. Weitergeschaltet wird nur in Bewegung (ab 5 kt mit Kurs über Grund), damit beim Planen am Boden nichts springt.
- **Nächste Flugplätze:** alle Plätze, auf denen ein Flächenflugzeug landen kann. Geschlossene Plätze, Hubschrauberlandeplätze und Wasserflugplätze fehlen in der Liste.

Die Vergleichswerte für das Navlog in `fixtures/flight/navlog-de.json` stammen aus `tools/flight-fixtures/navlog_reference.py`. Das Skript rechnet auf einem anderen Weg als der Kern: Strecke und Kurs mit GeographicLib, das Winddreieck mit Vektoren und Halbieren statt mit der Formel für den Luvwinkel. Die größte Abweichung über zehn Legs liegt unter 0,01 Grad und 0,1 Sekunden; gefordert sind 1 Grad und 1 Minute.

## Im Simulator geprüft (iPad Pro 11 Zoll, iOS 27, 29.11.2026)

Mit den veröffentlichten Paketen vom 28.11.2026.

![Spalte „Planen“ mit Route, Angaben für das Navlog und Navlog](img/m6-planen.jpg)

- **Suche:** „eddb“ findet den Flughafen, „dresden“ den Flughafen, zwei Hubschrauberlandeplätze und das Funkfeuer DRN, jeweils mit Entfernung von der Mitte der Karte und mit Herkunft. Ein Tipp hängt den Treffer an die Route.
- **Route:** Reihenfolge ändern, entfernen, umkehren, leeren, auf der Karte zeigen. Nach jedem Schritt stehen Länge, Legs, Navlog und die Lufträume entlang der Route neu da; großräumige Gebiete stehen am Ende.
- **Gummiband:** Die Linie zwischen EDDC und EDDB lange gedrückt und auf das Funkfeuer Klasdorf gezogen: KLF steht als zweiter Wegpunkt in der Route. Während des Ziehens bleibt die Karte stehen, und eine gestrichelte Linie zeigt, wie die Route verlaufen würde.
- **Navlog:** 100 kt, Wind 240°/15 kt, 20 l/h: für EDDC nach KLF mwK 347°, mwSK 339°, 105 kt über Grund, 0:31, 10,3 l; zusammen mit Reserve 24,1 l. Eine Eingabe außerhalb des sinnvollen Bereichs ist rot umrandet, und es wird nicht mit ihr gerechnet.
- **Neustart:** Route und Angaben stehen nach dem Beenden und Starten der App wieder da.

![Die nächsten Flugplätze](img/m6-nearest.jpg)

- **Nearest:** Die Schaltfläche unten rechts ist mit 22 mm die größte auf der Karte. Sie öffnet die Liste der nächsten Flugplätze mit Entfernung, missweisender Peilung, Flugzeit, längster Piste und Hauptfrequenz. Die Zeilen sind 15 mm hoch.

![Direct-To nach Schönhagen](img/m6-direct-to.jpg)

- **Direct-To in zwei Tipps (FLT-002):** „Nearest“, dann die erste Zeile. Die Datenleiste zeigt „DIRECT-TO EDAZ“ mit Entfernung, Peilung und Zeit, die Karte die Linie vom Flugzeug zum Platz. „Zur Route“ kehrt zur geplanten Route zurück.
- **Direct-To zu einem beliebigen Ort:** Tipp auf die Karte, dann „Direct-To“ in der Auskunft „Was ist hier“. Dort steht auch „Zur Route“.

![Flugplatzinfos zu Berlin Brandenburg](img/m6-flugplatz.jpg)

- **Flugplatzinfos:** Art, Platzhöhe, Pisten mit Länge, Breite, Belag und Richtung, Frequenzen mit Rufnamen. Erreichbar aus der Route, aus der Suche, aus der Liste der nächsten Plätze und aus „Was ist hier“.

## Auf dem iPad Air 4 geprüft (29.11.2026)

Die App läuft auf Renes iPad mit den veröffentlichten Paketen. Seine Meldung nach der Probe: „funktioniert alles einwandfrei“. Für später vorgemerkt hat er zwei Wünsche zur Bedienung beim Planen: Ein Tipp auf einen Luftraum in der Liste soll ihn auf der Karte aufleuchten lassen, und ein Tipp auf einen Wegpunkt soll auf der Karte dorthin springen.

## Neue Pakete (29.11.2026)

Die Pakete vom 28.11.2026 kannten den Flugplatz eines Meldepunkts noch nicht (Schema 1); „EDDB“ fand damit nur den Flughafen. Seit dem 29.11.2026 liegen `navdata-de-2026-11-28.2` (Schema 2) und `luftfahrtlayer-de-2026-11-28.2` auf GitHub, aus demselben Export von openAIP gebaut, wieder geladen und mit `verify_package` geprüft. Im Simulator bot der Bildschirm „Daten“ beide als Aktualisierung an (16,9 MB). Danach findet „eddb“ den Flughafen und seine beiden Meldepunkte, jeden mit seinem Flugplatz, und die geplante Route stand nach dem Wechsel der Daten unverändert da. Solange erst eines der beiden Pakete geladen ist, steht auf der Karte der Hinweis, dass Luftfahrtlayer und Navigationsdaten verschiedene Stände haben.

## Was noch offen ist

- **Platzrunden** haben weiter keine Quelle (APT-001). Die Flugplatzinfos sagen das ausdrücklich und verweisen auf AIP und Sichtanflugkarte. openAIP nennt je Piste nur, auf welcher Seite die Platzrunde liegt; das ist noch nicht im Modell.
- **Kein Mensch** hat Pisten und Frequenzen gegen das Luftfahrthandbuch gehalten. Der Test vergleicht mit dem rohen Export von openAIP, nicht mit der AIP.
- **Flughöhe.** Die Lufträume entlang der Route sind weiter alle, deren seitliche Grenze die Route kreuzt. Der Abgleich mit einer Flughöhe kommt mit dem Vertikalprofil (M7).
- **Kurs missweisend oder rechtweisend** ist nicht einstellbar: Die Anzeige nennt missweisend und kennzeichnet es; lässt sich die Missweisung nicht bestimmen, rechtweisend.
