# 0012 Höhenwind, Etappen, Flugplan und Logbuch: Festlegungen

Stand: 2.12.2026 · Status: gilt; mit Pull Request 30 von Rene am 2.12.2026 freigegeben. Die Punkte unter „Offen“ sind weiter Entscheidungen für Rene, und die Schwellen hat er dabei nicht einzeln bestätigt

## Kontext

M11 bringt vier Dinge in den Kern: den Höhenwind aus einer Vorhersage ins Navlog (WX-004), Flüge mit Zwischenlandungen (FLT-006), den VFR-Flugplan (FPL-001) und das Logbuch (LOG-001). Der Plan lässt offen, woher der Wind kommt, wie eine Zwischenlandung gerechnet wird, auf welchem Weg ein Flugplan zur Flugberatung gelangt und was im Logbuch steht. Diese Datei hält fest, wie es gebaut ist, damit es bei der Durchsicht auffällt.

**Was M11 nicht leistet, steht hier zuerst, weil es fliegerisch zählt:**

- **Die App gibt keinen Flugplan auf und empfängt keine Bestätigung.** Sie stellt die Meldung zusammen; der Pilot gibt sie selbst bei der Flugberatung auf und hält in der App fest, dass er es getan hat. FPL-001 ist deshalb nicht erfüllt (Punkte 20 bis 22).
- **Ob die Flugberatung der DFS die erzeugte Meldung annimmt, hat kein Mensch geprüft.** Die Meldungen folgen ICAO Doc 4444, Anhang 2 und 3; die Tests halten sie gegen von Hand aufgeschriebene Meldungen.
- **Ob ein Flugplan Pflicht ist, entscheidet die App nicht.** Sie erkennt nur zwei Gründe: Landung in einem anderen Staat und Nacht.
- **Der Höhenwind ist eine Modellvorhersage und ersetzt keine Flugwetterberatung.** Wie gut er zum Wind am Flugtag passt, zeigt kein Test.
- **Die Zeiten im Logbuch sind aus den Positionen des Empfängers gerechnet.** Für das Bordbuch und das persönliche Flugbuch zählt die Uhr im Cockpit.

**Eine Crate mit Review-Pflicht ist geändert:** `ofd-alerts` (Punkt 13). `ofd-units` und `ofd-geo` sind unverändert.

## Entscheidungen

### Höhenwind (WX-004)

1. **Quelle ist die Vorhersage-Schnittstelle von Open-Meteo mit dem Modell ICON des Deutschen Wetterdienstes** (`icon_seamless`). Der Plan nennt „ECMWF/ICON“; gebaut ist ICON. Open-Meteo liefert die Werte je Ort als kleine Antwort; die Rohdaten des DWD und des ECMWF sind Gitterdateien, die ein eigener Dienst erst aufbereiten müsste. Die Daten stehen unter CC BY 4.0, und die Namensnennung steht in der App am Navlog und im Programm `ofd` unter dem Navlog.
2. **Die kostenlose Schnittstelle von Open-Meteo ist nur für nicht kommerzielle Nutzung** (Nutzungsbedingungen, gelesen am 2.12.2026: weniger als 10 000 Abrufe am Tag, keine Apps mit Abo oder Werbung). Für eine App, die viele installieren, ist das auf Dauer zu klären (siehe „Offen“). Der Kern hängt nicht an Open-Meteo: Der Leser steht in `ofd-wx`, die Adresse in `ofd_core::winds`.
3. **Die Abfrage nennt der Quelle Punkte entlang der Route und den Zeitraum des Flugs, sonst nichts:** keine Kennung des Geräts, kein Kennzeichen, kein Name. Wer die Abfragen sieht, sieht damit, wo und wann jemand fliegen will. Das steht hier, weil alle anderen Abrufe der App (Pakete, METAR und TAF für ein festes Gebiet) nichts über den geplanten Flug verraten.
4. **Stützstellen:** je Leg alle 30 NM eine, immer mindestens eine je Leg, höchstens 60 in einer Abfrage (bei längeren Routen wächst der Abstand). Geladen werden der Wind in 10 m über Grund und zehn Druckflächen von 1000 bis 500 hPa (bis rund 18 000 ft) mit ihrer Höhe, stündlich, von einer Stunde vor dem Abflug bis vier Stunden nach der Landung.
5. **Der Wind in einer Höhe wird geradlinig eingeschaltet,** zwischen zwei Druckflächen über ihre Höhe und zwischen zwei vollen Stunden über die Zeit, jeweils getrennt für die Ost- und die Nordkomponente. Unter der tiefsten Fläche gilt der Wind in 10 m über Grund als unterer Stützpunkt. Über der höchsten geladenen Fläche und außerhalb des geladenen Zeitraums gibt es keinen Wind; fortgeschrieben wird nichts.
6. **Jedes Leg bekommt einen Wind:** das Mittel seiner Stützstellen in der geplanten Flughöhe, jede zu der Zeit, zu der der Flug dort ist. Derselbe Wind gilt im Steig- und im Sinkflug des Legs. Der Wind in den Höhen dazwischen bleibt unberücksichtigt; bei kurzen Flügen mit langem Steigflug ist das eine Vereinfachung, die das Navlog nicht nennt.
7. **Ganz oder gar nicht.** Mit der Vorhersage rechnet der Planer nur, wenn sie die ganze Route deckt: zu jeder Stützstelle ein Ort der Vorhersage im Umkreis von 10 NM, die Zeit jedes Legs im geladenen Zeitraum, die Flughöhe nicht über der höchsten Fläche. Fehlt etwas davon, rechnet das ganze Navlog ohne Wind, und der Grund steht da. Ohne Flughöhe oder ohne Abflugzeit gibt es keinen Höhenwind.
8. **Ein Wind, den der Pilot von Hand angibt, geht der Vorhersage vor.** Neben dem Navlog steht immer, womit gerechnet wurde: von Hand, Vorhersage mit Quelle, Modell und Alter, oder Windstille mit dem Grund.
9. **Erneuert wird alle drei Stunden,** weil das Modell so oft neu rechnet. Nach sechs Stunden gilt die Vorhersage als veraltet: Gerechnet wird weiter mit ihr, und überall steht, dass sie alt ist. Die letzte Antwort übersteht einen Neustart. Wie beim Wetter sagt der Kern, was zu laden ist, und die App holt nur.

### Etappen (FLT-006)

10. **Eine Zwischenlandung ist eine Eigenschaft eines Wegpunkts,** kein zweiter Flug. Sie geht nur an einem Flugplatz, der weder Start noch Ziel ist. Sie hat eine Zeit am Boden (0 bis 24 Stunden) und, wenn dort getankt wird, den Kraftstoff an Bord beim Weiterflug.
11. **Jede Etappe ist ein eigener Flug von Platz zu Platz:** eigenes Navlog, eigener Steigflug vom Platz und Sinkflug zum nächsten, eigener Kraftstoff fürs Rollen, eigenes Urteil zum Kraftstoff. Die Reserve muss bei jeder Landung da sein. Ohne Angabe zum Tanken ist beim Weiterflug an Bord, was bei der Landung im Tank war.
12. **Die Flugzeit des ganzen Flugs ist die Summe der Flugzeiten;** die Zeit am Boden zählt nicht dazu, wohl aber zur Ankunft, zum Tageslicht, zum Zeitfenster der NOTAMs und zum Zeitraum des Höhenwinds. Die Sätze zu Steig- und Sinkflug stehen je Etappe da.
13. **Lufträume um eine Zwischenlandung (`ofd-alerts`):** Zu jeder Zwischenlandung sinkt der Flug und steigt von dort wieder. Um sie gilt deshalb dasselbe wie um Start und Ziel: Die tiefste mögliche Höhe folgt dem flachsten Verlauf zur Platzhöhe, und ein Luftraum, der dort tiefer liegt als die Reiseflughöhe, zählt als möglich. Die Änderung weitet den Bereich möglicher Lufträume und verengt ihn nie. Ohne Zwischenlandung rechnet der Planer wie vorher.
14. **Masse und Schwerpunkt rechnen weiter für den Flug im Ganzen** (Abflug am Start, Landung am Ziel). Wer bei der Zwischenlandung Personen oder Gepäck wechselt, rechnet die zweite Etappe als eigenen Flug.

### VFR-Flugplan (FPL-001, BRF-005)

15. **Je Etappe entsteht ein Flugplan** mit den Feldern 7, 8, 9, 10, 13, 15, 16, 18 und 19 und daraus die Meldung in der Form, die eine Flugberatung annimmt. Route, Geschwindigkeit, Flugzeit und Höchstflugdauer kommen aus dem geplanten Flug; Typ, Ausrüstung, Farbe und Notausrüstung gehören zum Flugzeug; Personen an Bord, Ausweichplätze und Bemerkungen zum Flug; Name und Telefon zum Piloten.
16. **Nichts wird erfunden.** Fehlt eine Angabe, steht sie als Lücke da, und es gibt keine Meldung. Ein Flugplan mit geratener Höchstflugdauer wäre schlimmer als keiner, weil sich die Suche nach einem überfälligen Flugzeug auf ihn stützt.
17. **Feste Annahmen, die im Flugplan stehen:** Flugregeln `V`, Art des Flugs `G` (allgemeine Luftfahrt), Höhe `VFR`, Strecke `DCT` zwischen den Wegpunkten, Abflugzeit im Flugplan gleich der geplanten Abflugzeit der Etappe, Flugzeit auf die volle Minute aufgerundet. Ein Platz ohne ICAO-Ortskennung steht als `ZZZZ` mit Namen und Koordinaten in Feld 18.
18. **Die Kürzel in Feld 10 werden gegen die Liste aus Doc 4444 geprüft,** nicht gegen das Flugzeug: Welche Buchstaben stimmen, sagt die Ausrüstungsliste des Flugzeugs.
19. **Die Telefonnummer steht in Feld 19 hinter dem Namen (`C/NAME TEL NUMMER`).** Das ist eine Annahme; ob die Flugberatung sie dort erwartet, ist nicht geprüft.
20. **Aufgeben kann die App nicht, und sie versucht es nicht.** Eine offene Schnittstelle der Flugberatung gibt es in Deutschland nach Recherche vom 2.12.2026 nicht. Die Nutzungsbedingungen des AIS-Portals der DFS (§ 2, gelesen am 2.12.2026) gestatten keine Bedienung durch automatisierte Werkzeuge. Die App öffnet deshalb nur die Seite des Portals im Browser; die Meldung lässt sich kopieren und weitergeben.
21. **Der Pilot hält fest, was er getan hat:** aufgegeben, bestätigt, oder doch nicht aufgegeben. Die App merkt sich dazu die Meldung, wie sie beim Aufgeben war. Ändert sich der Flug danach so, dass die Meldung eine andere wäre (Abflugzeit, Route, Flugzeug, Personen), steht da, dass der aufgegebene Flugplan nicht mehr zum Flug passt.
22. **Die Zeile „Flugplan“ in „Bereit zum Flug“ ist nur dann „in Ordnung“, wenn zu jeder Etappe ein aufgegebener und bestätigter Flugplan festgehalten ist und der Flug seitdem gleich blieb.** Ein Flugplan, der nicht mehr passt, ist ein „Problem“. Fehlt einer, steht die Bestätigung aus oder sieht die App einen Grund für eine Pflicht, ist es ein „Hinweis“. Ohne Flugplan und ohne erkannten Grund ist die Zeile „nicht geprüft“. „In Ordnung“ ist hier die Aussage des Piloten, nicht eine Prüfung der App.
23. **Einen Grund für die Pflicht erkennt die App an zwei Dingen:** Der Flug landet in einem anderen Staat als dem des Starts (nach den ersten Buchstaben der Ortskennungen), oder Abflug oder Ankunft liegen in der Nacht. Einen Überflug über eine Grenze ohne Landung, Flüge mit Flugverkehrskontrolle und Sonderfälle erkennt sie nicht, und sie sagt das.
24. **Name und Telefonnummer des Piloten bleiben auf dem Gerät.** Sie stehen in der gesicherten Liste der Flüge und in der Meldung, die der Pilot selbst weitergibt.

### Logbuch (LOG-001)

25. **„Flug beenden“ schreibt den Flug ins Logbuch:** Datum, Flugzeug, Start- und Landeort, Losrollen, Abheben, Aufsetzen und Stillstand in UTC, Block- und Flugzeit, Landungen, Strecke und Pilot. Eingetippt wird dafür nichts.
26. **Start- und Landeort ist der nächste Flugplatz im Umkreis von 3 km** um den Ort des Abhebens und des Aufsetzens, mit seiner ICAO-Ortskennung, sonst seinem Namen. Ohne Platz in der Nähe und ohne erkannte Landung bleibt der Ort leer („unbekannt“).
27. **Die Zeiten lassen sich nicht ändern.** Der Pilot ändert Orte, Zahl der Landungen, Name und Bemerkungen; ein geänderter Eintrag ist als von Hand geändert gekennzeichnet. Einträge lassen sich löschen.
28. **Ein simulierter Flug steht mit im Logbuch,** damit sich die Funktion ohne Flugzeug ausprobieren lässt. Er ist gekennzeichnet, zählt in keiner Summe und steht nicht in der Tabelle.
29. **Die Tabelle ist CSV mit Semikolon** und Dezimalkomma, wie Tabellenprogramme in Deutschland sie erwarten. Das Logbuch ist kein Flugbuch nach FCL.050: Es fehlen unter anderem die Aufteilung der Flugzeit nach Funktion und die Unterschrift.
30. **Das Logbuch liegt auf dem Gerät** und geht mit der App verloren, wenn sie gelöscht wird. Einen Abgleich zwischen Geräten gibt es nicht.

## Offen

- **Weg des Flugplans zur Flugberatung.** Ohne Vereinbarung mit der DFS oder einen Dienstleister mit Anschluss an das Flugplannetz bleibt es beim Kopieren. Mögliche Wege: Anfrage an die DFS nach einer Schnittstelle oder einer Erlaubnis; ein Dienstleister, der Flugpläne annimmt und weiterleitet. Beides braucht Renes Entscheidung und wohl einen Vertrag.
- **Eine erzeugte Meldung bei der Flugberatung aufgeben** und sehen, ob sie angenommen wird, auch mit `ZZZZ`, mit Telefonnummer in Feld 19 und für zwei Etappen.
- **Open-Meteo auf Dauer:** kostenlose Schnittstelle (nur nicht kommerziell), bezahlter Zugang, oder ein eigener Dienst, der die offenen Daten des DWD aufbereitet. Und ob es recht ist, dass die Abfrage die Route nennt.
- **Schwellen bestätigen:** 30 NM zwischen den Stützstellen, drei Stunden bis zum Erneuern, sechs Stunden bis „veraltet“, 3 km um einen Flugplatz für den Ort im Logbuch.
- **Wind im Steig- und Sinkflug** aus den Höhen dazwischen statt aus der Reiseflughöhe.
- **ECMWF** als zweites Modell und ein Vergleich beider.
- **Die Simulation landet nicht an einer Zwischenlandung;** im Flug führt die App über sie hinweg wie über jeden Wegpunkt. Was der Bereich „Fliegen“ an einer Zwischenlandung tun soll (Flug beenden und neu beginnen, oder die Landungen eines Flugs zählen), ist nicht entschieden.
