# 0009 Wetter und Verkehr: Festlegungen

Stand: 1.12.2026 · Status: vorgeschlagen mit dem Pull Request zu M8, zur Durchsicht durch Rene

## Kontext

M8 bringt METAR und TAF mit Flugkategorie auf die Karte, das Niederschlagsradar des DWD als Schicht, das QNH aus dem METAR, Wind je Piste, eine Zeile „Wetter“ in „Bereit zum Flug“ und den Verkehr eines Empfängers (GDL90, FLARM-NMEA) mit relativer Höhe. Der Plan lässt dabei vieles offen. Diese Datei hält fest, wie es gebaut ist, damit es bei der Durchsicht auffällt.

Drei Punkte berühren, was fliegerisch stimmen muss, und sind für Renes Blick gedacht: das QNH aus dem METAR (Punkte 12 bis 15), weil es in Warnungen und Planung eingeht; die Anzeige von Zielen mit `NoTrack` (Punkt 30), die von der Zeile TRF-003 im alten Wortlaut abweicht; und die eigene Position vom Empfänger (Punkte 33 bis 35).

`ofd-units`, `ofd-geo` und `ofd-alerts` sind mit M8 nicht geändert.

## Entscheidungen

### Woher das Wetter kommt

1. **Die App lädt direkt bei aviationweather.gov** (Aviation Weather Center, NOAA/NWS), ohne eigenen Server. Der Plan sah einen Server vor, der die Sammeldateien spiegelt; den gibt es noch nicht, und für eine Handvoll Geräte ist er nicht nötig. Kommt er später, ändert sich nur die Adresse im Kern.
2. **Eine Abfrage je Art für ein festes Rechteck um Deutschland** (47° bis 55,5° Nord, 5° bis 15,5° Ost), als Text im Wortlaut der Meldungen. Am 1.12.2026 waren das 68 METAR und 55 TAF.
3. **Der Kern bestimmt, wann geladen wird, die App holt nur.** METAR alle 10 Minuten, TAF alle 30. Nach einem Fehler wartet der Kern 60 Sekunden und verdoppelt mit jedem weiteren bis höchstens 30 Minuten; nennt die Quelle mit der Antwort 429 eine Wartezeit, gilt diese, auch wenn sie länger ist. Schneller als vorgesehen wird nie geladen, auch nicht nach einem Neustart.
4. **Die letzten Meldungen bleiben mit ihrem Alter erhalten,** auch ohne Netz und über einen Neustart. Der Plan nannte Wetter „online-only“; ein METAR von vor 20 Minuten ist im Flug ohne Netz aber besser als keines, solange sein Alter dasteht.
5. **Die Quelle steht neben jeder Meldung,** mit dem Zeitpunkt des Abrufs. Daten des amerikanischen Wetterdienstes sind gemeinfrei.
6. **SIGMET lädt M8 nicht.** Das Abnahmekriterium nennt METAR und TAF; SIGMET steht nur im Fließtext des Plans und hat noch keine Zeile in `parity.md`.

### Meldungen lesen und einordnen

7. **Die Meldung steht immer auch im Wortlaut da.** Was der Kern nicht versteht, hält er als unbekannte Gruppe fest und rät nicht.
8. **Flugkategorie nach der Tabelle der FAA** aus Sicht und Hauptwolkenuntergrenze (BKN, OVC oder Vertikalsicht): VFR über 5 Landmeilen und über 3000 ft, MVFR 3 bis 5 Landmeilen oder 1000 bis 3000 ft, IFR 1 bis unter 3 Landmeilen oder 500 bis unter 1000 ft, LIFR darunter. Der schlechtere der beiden Werte entscheidet. Fehlt Sicht oder Wolkenangabe, gibt es keine Kategorie, außer der bekannte Wert ist schon LIFR; `CAVOK` ist VFR.
9. **Ein METAR gilt nach 90 Minuten als veraltet.** Es bleibt lesbar, ist überall so bezeichnet, steht auf der Karte als grauer Ring statt in der Farbe seiner Kategorie und liefert weder QNH noch Wind je Piste noch ein Urteil in „Bereit zum Flug“.
10. **Wo eine Station liegt, sagen die Navigationsdaten:** der eine Flugplatz mit ihrer ICAO-Ortskennung. Stationen, die es dort nicht gibt, stehen nicht auf der Karte. Mit dem Paket für Deutschland sind das die Plätze der Nachbarländer im Rechteck (am 1.12.2026 27 von 68 METAR).
11. **Hat ein Platz keine eigene Meldung, gilt die der nächsten Station bis 50 NM,** mit Name und Entfernung. Weiter weg gilt keine.

### QNH aus dem METAR

12. **Eine Eingabe des Piloten geht immer vor.** Sie gilt wie bisher für die Sitzung.
13. **Ohne Eingabe gilt das QNH der nächsten Station,** wenn sie höchstens 50 NM entfernt ist und ihre Meldung nicht veraltet ist. Bezugsort ist die eigene Position, ohne Position der erste Wegpunkt der Route. Sonst bleibt es ohne QNH, und Grenzen als Flugfläche gelten wie bisher für jedes QNH von 950 bis 1050 hPa.
14. **Woher das QNH stammt, steht da,** wo es steht: in der Datenleiste die Kennung der Station, in der Eingabe und beim Planen Station, Entfernung und Alter der Meldung.
15. **Dieses QNH geht in Warnungen, nächste Zone, Profil und Planung ein,** genau wie ein eingegebenes. Eine Station in 50 NM Entfernung kann um einige Hektopascal vom Ort des Flugzeugs abweichen; ein Hektopascal sind rund 27 ft. Ob 50 NM und 90 Minuten die richtigen Grenzen sind, ist eine Frage an Rene.

### Wind je Piste, TAF, „Bereit zum Flug“

16. **Gegen- und Seitenwind je Pistenrichtung** aus dem Wind des METAR und der rechtweisenden Richtung der Piste aus den Daten, getrennt für den mittleren Wind und die Böen. Bei umlaufendem Wind ohne Richtung gibt es keine Komponenten, und das steht da. Der Wind stammt vom METAR, das für den Platz gilt; ist es das einer anderen Station, steht das dabei.
17. **Der TAF wird für einen Zeitpunkt gelesen:** für die geplante Ankunft, wenn es eine Abflugzeit und ein Navlog gibt, sonst für jetzt. Genannt wird, was vorherrscht (mit allem, was `FM` und abgeschlossene `BECMG` bis dahin geändert haben), was sich gerade einstellt (`BECMG` im Gang) und getrennt davon, was `TEMPO` und `PROB` dazu ansagen, je mit eigener Flugkategorie.
18. **Die Zeile „Wetter“ urteilt nur nach der Flugkategorie:** am Start und am Ziel aus dem METAR, am Ziel zur Ankunft aus dem TAF, dazwischen aus den METAR der Stationen bis 25 NM neben der Route. „In Ordnung“ steht nur da, wenn alles vorliegt, aktuell ist und VFR meldet. IFR oder LIFR irgendwo ist ein Problem, MVFR ein Hinweis. Fehlt ein Teil, sagt die Zeile, was fehlt; ohne Wetter ist sie „nicht geprüft“.
19. **Jede Fassung der Zeile sagt, dass sie keine Flugwetterberatung ersetzt.** Wind, Vereisung, Gewitter und Sicht in der Höhe beurteilt sie nicht.

### Niederschlagsradar

20. **Quelle ist der Kartendienst des DWD** (`maps.dwd.de`, Ebene „Niederschlagsradar“, Komposit mit einem Kilometer Auflösung alle fünf Minuten). Die App holt die Bilder dort als Kacheln, ohne eigenen Server. Die Daten des DWD stehen unter der GeoNutzV; die Quellenangabe „Quelle: Deutscher Wetterdienst“ steht mit dem Bild auf der Karte.
21. **Der Kern nennt das Bild ausdrücklich mit seiner Zeit:** das jüngste, das mindestens zehn Minuten alt ist. Am 1.12.2026 stand ein gemessenes Bild gut sechs Minuten nach seiner Zeit bereit; so ist das gezeigte Bild im Regelfall gemessen und keine Vorhersage. Die Zeit des Bildes und sein Alter stehen auf der Karte.
22. **Das Radar ist an- und abschaltbar und beim ersten Start aus.** Es liegt über Gelände und Basiskarte und unter Lufträumen, Route und Beschriftung.
23. **Ohne Netz gibt es kein Radarbild.** Liefert der DWD ein Bild später als erwartet, bleibt die Schicht leer; erkennen kann die App das nicht.

### Verkehr: was gelesen wird

24. **Zwei Protokolle:** GDL90 (Lebenszeichen, eigenes Flugzeug, geometrische Höhe, Ziele, dazu die Vorstellung des Geräts nach der Erweiterung von ForeFlight) und die NMEA-Sätze eines FLARM (`PFLAU`, `PFLAA`, dazu `GPRMC`, `GPGGA`, `PGRMZ`).
25. **Die App hört im WLAN des Empfängers:** GDL90 auf UDP-Port 4000, NMEA auf UDP-Port 10110, und sie verbindet sich über TCP mit einer Adresse, wenn der Pilot eine einträgt (üblich ist Port 2000). Eingeschaltet wird das im Bildschirm „Daten“; beim ersten Start ist es aus.
26. **Der Kern rechnet keine eigene Kollisionswarnung.** Er zeigt, was der Empfänger meldet. Nennt der Empfänger eine Warnstufe (FLARM), steht das Ziel in deren Farbe da.
27. **Verkehr ist nie vollständig.** Flugzeuge ohne Transponder, ohne ADS-B und ohne FLARM sieht kein Empfänger. Das steht im Bildschirm „Daten“.
28. **Ein Ziel verschwindet zehn Sekunden nach seiner letzten Meldung.** Fünf Sekunden ohne Lebenszeichen, und der Empfänger gilt als stumm; im Flug steht das als Hinweis über der Karte, bis er sich wieder meldet oder der Pilot den Hinweis antippt.
29. **Dieselbe ICAO-Adresse aus beiden Protokollen ist ein Ziel.** Ein Ziel mit der Adresse, die der Empfänger als die eigene meldet, steht nicht in der Liste. Meldet er keine eigene Adresse (FLARM), kann das eigene Flugzeug als Ziel erscheinen, wenn ein zweites Gerät seinen Transponder hört.

### Ziele mit `NoTrack`

30. **Ein Ziel mit `NoTrack` wird gezeigt, aber ohne Kennung, und nie gespeichert.** Die Zeile TRF-003 verlangte im alten Wortlaut, solche Ziele nicht anzuzeigen. Es sind aber Flugzeuge, denen man ausweichen muss; FLARM selbst zeigt sie an und verbietet nur, ihre Daten zu speichern oder weiterzugeben. Rene ist dazu im Thread gefragt (1.12.2026); bis zu seiner Antwort gilt diese Fassung.
31. **Der Kern speichert keinen Verkehr,** von keinem Ziel. Das Verkehrsbild lebt im Arbeitsspeicher. Wer später Rohdaten aufzeichnet (etwa für Fehlersuche), muss Ziele mit `NoTrack` auslassen; das Kennzeichen dafür steht am Ziel.

### Relative Höhe

32. **Genau ist die relative Höhe nur aus zwei Druckhöhen oder vom FLARM selbst.** Kennt der Empfänger die eigene Druckhöhe nicht, schätzt der Kern aus der Druckhöhe des Ziels, dem QNH und der eigenen Höhe aus dem Satellitenempfänger; das Ergebnis steht mit „≈“ da. Fehlt dafür etwas, steht keine relative Höhe da. Geraten wird nicht.

### Eigene Position vom Empfänger

33. **Die Position des Empfängers geht der des Geräts vor,** solange sie höchstens drei Sekunden alt ist. Fällt sie aus, übernimmt das Gerät ohne Zutun.
34. **Übernommen wird sie nur, wenn der Empfänger ihre Genauigkeit nennt.** GDL90 tut das; die NMEA-Sätze eines FLARM tun es nicht, also bleibt es mit einem FLARM bei der Position des Geräts.
35. **Die geometrische Höhe aus GDL90 gilt über dem Ellipsoid,** außer das Gerät sagt bei seiner Vorstellung, dass es über dem Meer meldet. Ein Geoidmodell hat der Kern nicht und rechnet nicht um: Meldet der Empfänger nicht über dem Meer, gilt für die eigene Höhe weiter die vom Gerät.

### Schichten

36. **`ofd-ffi` darf `ofd-wx` und `ofd-traffic` benutzen,** um deren Typen in Text für die App zu übersetzen (`LAYERS` in `xtask/src/main.rs`). Beide sind Bibliotheken unter MIT oder Apache-2.0 und hängen nicht von `ofd-core` ab.
37. **Die App rechnet und deutet nichts.** Sie lädt Adressen, die der Kern nennt, reicht Bytes des Empfängers durch und zeichnet, was der Kern als Text und GeoJSON liefert.

### Schrift der Karte

38. **Auf der Karte stehen nur Zeichen, die die Schrift der Karte mitbringt.** Steht in einer Beschriftung ein Zeichen aus einem Bereich, der nicht im Bündel der App liegt, zeichnet MapLibre kein Symbol der Quelle mehr neu; im Simulator fehlten so am 1.12.2026 die Ziele, und das eigene Flugzeug blieb stehen. Deshalb geht jeder Text, den der Kern auf die Karte schreibt (Höhe und Kennung der Ziele, Namen der Wegpunkte), durch `label_text`: Das Minuszeichen wird zum Halbgeviertstrich („–400 ft“), „≈“ zu „ca.“ („ca. +800 ft ↓“), jedes andere Zeichen außerhalb der Bereiche zu „?“. Die Pfeile für Steigen und Sinken liegen als eigener Bereich bei. In Listen und im Programm `ofd` bleiben Minuszeichen und „≈“.
