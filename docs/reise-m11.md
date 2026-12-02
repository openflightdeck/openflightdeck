# M11 Höhenwind, Etappen, Flugplan und Logbuch: was gebaut ist, was am Bildschirm geprüft wurde und was offen ist

Stand: 2.12.2026, in `main` seit dem 2.12.2026 (Pull Request 30); die App ist auf Renes Mac gebaut, am 2.12.2026 im Simulator geprüft und auf Renes iPad installiert, wo Rene die Funktionen am Boden durchgespielt hat

Abnahmekriterium laut Fahrplan: eine Reise mit Zwischenlandung von der Planung über den Flugplan bis zum Logbuch. Was sich rechnen lässt, ist mit Tests belegt (`docs/parity.md`, WX-004, FLT-006, FPL-001, LOG-001, BRF-005, CLI-011); die Festlegungen dahinter stehen in [decisions/0012](decisions/0012-hoehenwind-etappen-flugplan-logbuch.md). Hier steht, was sich am Bildschirm zeigt und was offen bleibt.

**Die App gibt keinen Flugplan auf.** Sie stellt die Meldung zusammen; aufgeben muss sie der Pilot selbst bei der Flugberatung. Eine Schnittstelle dafür gibt es nicht, und die Nutzungsbedingungen des AIS-Portals der DFS erlauben keine automatisierte Bedienung. FPL-001 ist deshalb nicht erfüllt. **Der Höhenwind ist eine Modellvorhersage** und ersetzt keine Flugwetterberatung.

Die Bilder zeigen erfundene Angaben: das Flugzeug „Zweisitzer (D-ETWO)“ aus `fixtures/flight/aircraft-zweisitzer.json` und die Pilotin „Erika Muster“.

## Zwischenlandung und Etappen

Im Bereich „Planen“ hat jeder Flugplatz der Route, der weder Start noch Ziel ist, ein Zeichen für die Zwischenlandung. Ein Tipp öffnet ein Blatt mit der Zeit am Boden in Minuten und, wenn dort getankt wird, dem Kraftstoff an Bord beim Weiterflug. Bleibt das Feld für den Kraftstoff leer, fliegt der Rest der vorigen Etappe weiter.

Mit einer Zwischenlandung rechnet der Kern jede Etappe als eigenen Flug: eigenes Navlog mit Steigflug vom Platz und Sinkflug zum nächsten, eigener Kraftstoff fürs Rollen, eigenes Urteil zum Kraftstoff. Die Reserve muss bei jeder Landung da sein. Der Abschnitt „Etappen“ nennt je Etappe Start und Ziel, Strecke, Flugzeit, Abflug und Landung in Ortszeit und UTC, die Zeit am Boden danach und den Kraftstoff. Darunter steht die Dauer des ganzen Flugs mit der Zeit am Boden. Ankunft, Tageslicht am Ziel und das Zeitfenster der NOTAMs rechnen mit der Zeit am Boden.

Die Lufträume um eine Zwischenlandung zählen wie die um Start und Ziel: Wer dort landet, sinkt durch Lufträume, die tiefer liegen als die Reiseflughöhe.

![Der Planer mit einer Zwischenlandung: Navlog mit Wind je Leg und der Abschnitt „Etappen“](img/m11-navlog-etappen.jpg)

## Höhenwind

Hat der Flug eine Route, eine Flughöhe, eine Abflugzeit und ein Flugzeug, lädt die App die Windvorhersage für Punkte entlang der Route (Open-Meteo, Modell ICON des Deutschen Wetterdienstes) und rechnet das Navlog mit einem Wind je Leg in der geplanten Flughöhe. Der Wind steht im Navlog an jedem Leg, rechtweisend.

Unter dem Navlog steht immer, womit gerechnet wurde:

- **Höhenwind je Leg aus der Vorhersage,** mit Quelle, Modell und Alter des Abrufs. Nach sechs Stunden steht dabei, dass die Vorhersage alt ist.
- **Wind von Hand:** Gibt der Pilot einen Wind an, gilt der für die ganze Route und geht der Vorhersage vor.
- **Mit Windstille gerechnet,** mit dem Grund: keine Vorhersage geladen, keine Flughöhe, Route oder Zeit nicht gedeckt, Flughöhe über der höchsten geladenen Druckfläche. Deckt die Vorhersage nur einen Teil der Route, rechnet das ganze Navlog ohne Wind.

Ein fehlgeschlagener Abruf steht mit seinem Grund daneben. Die Abfrage nennt der Quelle die Punkte der Route und den Zeitraum des Flugs, sonst nichts.

## VFR-Flugplan

Der Knopf „Flugplan“ im Planer öffnet ein Blatt. Oben steht, ob die App einen Grund für eine Pflicht sieht (Landung in einem anderen Staat, Nacht) und dass sie nur diese beiden Gründe prüft. Dann folgt je Etappe ein Flugplan mit den Feldern des ICAO-Formulars. Was fehlt, steht rot als „fehlt“ da und ist darüber als Lücke benannt; erfunden wird nichts.

Darunter gibt der Pilot an, was der Flugplan wissen will und der geplante Flug nicht hergibt:

- zum Flug: Personen an Bord, Ausweichplätze, Bemerkungen;
- zum Piloten: Name und Telefonnummer (gelten für alle Flüge und bleiben auf dem Gerät);
- zum Flugzeug: ICAO-Typenbezeichnung, Wirbelschleppenkategorie, Ausrüstung für Feld 10, Farbe, Notausrüstung für Feld 19 (gelten für alle Flüge mit diesem Flugzeug).

Sobald nichts mehr fehlt, steht die Meldung da, wie eine Flugberatung sie annimmt, zum Kopieren und Weitergeben. Ein Knopf öffnet das AIS-Portal der DFS im Browser. Mit „Als aufgegeben festhalten“ und „Als bestätigt festhalten“ hält der Pilot fest, was er getan hat. Ändert sich der Flug danach so, dass die Meldung eine andere wäre, steht da, dass der aufgegebene Flugplan nicht mehr zum Flug passt.

![Das Blatt „Flugplan“ mit den Feldern und der Meldung der ersten Etappe](img/m11-flugplan.jpg)

## „Bereit zum Flug“

Die Liste hat eine neue Zeile „Flugplan“:

- **Problem:** Ein aufgegebener Flugplan passt nicht mehr zum Flug. Die Zeile nennt die Etappe.
- **Hinweis:** Die App sieht einen Grund für eine Pflicht und es ist keiner aufgegeben; oder nur ein Teil der Etappen hat einen; oder die Bestätigung steht aus.
- **In Ordnung:** Zu jeder Etappe ist ein aufgegebener und bestätigter Flugplan festgehalten, und der Flug ist seitdem gleich geblieben. Das ist die Aussage des Piloten, keine Prüfung der App.
- **Nicht geprüft:** Kein Flugplan aufgegeben und kein Grund erkannt, oder der Flug hat keine Route.

Ein Tipp öffnet das Blatt „Flugplan“.

![„Bereit zum Flug“ mit der Zeile „Flugplan“ als Hinweis: für die zweite Etappe ist keiner aufgegeben](img/m11-bereit-zum-flug.jpg)

## Logbuch

„Flug beenden“ im Bereich „Nach dem Flug“ schreibt den Flug ins Logbuch: Datum, Flugzeug, Start- und Landeort, Losrollen, Abheben, Aufsetzen und Stillstand in UTC, Block- und Flugzeit, Landungen, Strecke und Pilot. Start- und Landeort ist der nächste Flugplatz im Umkreis von 3 km um den Ort des Abhebens und Aufsetzens.

Das Blatt „Logbuch“ nennt oben die Summen (Flüge, Flugzeit, Blockzeit, Landungen) und darunter die Flüge, der jüngste zuerst. Ein Tipp auf einen Flug ändert Orte, Zahl der Landungen, Name und Bemerkungen; die Zeiten lassen sich nicht ändern. Ein geänderter Eintrag ist gekennzeichnet. „Als Tabelle weitergeben (CSV)“ gibt das Logbuch als Tabelle weiter.

Ein simulierter Flug steht als „Simulation“ gekennzeichnet im Logbuch, zählt in keiner Summe und steht nicht in der Tabelle.

![Das Logbuch mit einem Flug von Schönhagen nach Saarmund](img/m11-logbuch.jpg)

## Programm `ofd`

- `ofd plan … --stop EDCY=40,60` plant eine Zwischenlandung mit 40 Minuten am Boden und 60 l beim Weiterflug und gibt je Etappe ein Navlog aus.
- `ofd plan … --winds <datei> --at <zeit>` rechnet mit dem Höhenwind aus einer gespeicherten Antwort von Open-Meteo (`fixtures/wx/open-meteo-2026-12-02/winds.json`); `--wind` geht ihm vor.
- `ofd fpl …` gibt je Etappe den Flugplan aus: die Felder, was fehlt, und die Meldung, sobald nichts mehr fehlt.
- `ofd brief …` nennt die Zeile „Flugplan“.
- `ofd fly …` nennt am Ende den Eintrag im Logbuch, als Simulation gekennzeichnet.

## Was am 2.12.2026 im Simulator geprüft wurde

iPad Pro 11 Zoll, Tagstil, Route Schönhagen (EDAZ) über Großenhain (EDAK) nach Dresden (EDDC):

- Zwischenlandung in Großenhain eintragen, ändern und zurücknehmen; der Abschnitt „Etappen“ und die Zeiten folgen.
- Der Höhenwind wird geladen (echter Abruf bei Open-Meteo), steht je Leg im Navlog, und darunter steht die Quelle mit Alter. Ohne Flughöhe rechnet das Navlog mit Windstille und nennt den Grund.
- Blatt „Flugplan“: Lücken werden benannt; nach „Angaben übernehmen“ sind sie fort; die Meldung steht für beide Etappen da; „Als aufgegeben festhalten“ hält Tag und Zeit fest.
- Die Zeile „Flugplan“ in „Bereit zum Flug“ nennt die Etappe ohne Flugplan.
- Ein simulierter Flug steht nach „Flug beenden“ als Simulation im Logbuch, die Summen bleiben bei null; Ändern eines Eintrags kennzeichnet ihn.
- Ein Flug mit Positionen des Simulators von Schönhagen nach Saarmund (EDCS), ohne die Simulation der App: Die App wechselt von selbst nach „Fliegen“; der Eintrag im Logbuch zählt.

Nicht geprüft: der Nachtstil, das echte iPad im Flug, die Tabelle in einem Tabellenprogramm, eine erzeugte Meldung bei der Flugberatung.

## Was auffiel und offen ist

- **Kein Weg zur Flugberatung.** Die Meldung wird kopiert und von Hand aufgegeben. Ob die Flugberatung sie so annimmt, hat kein Mensch geprüft.
- **Open-Meteo ist kostenlos nur für nicht kommerzielle Nutzung,** und die Abfrage nennt die Route. Beides ist eine Entscheidung für Rene vor einer Veröffentlichung.
- **Die Pflicht zum Flugplan erkennt die App nur an Landeplätzen im Ausland und an der Nacht.** Einen Überflug über eine Grenze ohne Landung bemerkt sie nicht.
- **Die Telefonnummer in Feld 19** hinter dem Namen ist eine Annahme.
- **Der Wind im Steig- und Sinkflug** ist der Wind der Reiseflughöhe.
- **Im Flug kennt die App keine Zwischenlandung.** Sie führt über den Platz hinweg wie über jeden Wegpunkt; wer dort landet, beendet den Flug und beginnt einen neuen. Die Simulation landet dort nicht.
- **Masse und Schwerpunkt** rechnen weiter für den Flug im Ganzen.
- **Das Logbuch ist kein Flugbuch nach FCL.050** und liegt nur auf dem Gerät.
- **Die Liste der Lufträume je Etappe** gibt es nicht; die Lufträume stehen für die ganze Route da.
