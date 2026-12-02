# 0010 Flugzeug und Checklisten: Festlegungen

Stand: 2.12.2026 · Status: angenommen; Rene hat Pull Request 26 am 2.12.2026 zum Mergen freigegeben

## Kontext

M9 bringt das Flugzeugprofil in seiner zweiten Stufe: Steig- und Sinkflug im Navlog, Masse und Schwerpunkt mit Hüllkurve, eigene Checklisten je Flugzeug und die Schwellen für Abheben und Aufsetzen aus dem Profil. Der Plan nennt dafür ein Abnahmekriterium und lässt offen, wie gerechnet und gezeigt wird. Diese Datei hält fest, wie es gebaut ist, damit es bei der Durchsicht auffällt.

Vier Punkte berühren, was fliegerisch stimmen muss, und sind für Renes Blick gedacht: wie Steig- und Sinkflug gerechnet werden (Punkte 1 bis 6), was sie an der Einordnung der Lufträume ändern (Punkte 9 und 10), wie Masse und Schwerpunkt beurteilt werden (Punkte 14 bis 24) und die Schwellen für Abheben und Aufsetzen (Punkte 32 bis 34).

Zwei Crates mit Review-Pflicht sind geändert: `ofd-units` (neue Einheit Masse, Strecken in Millimetern und Zoll, Steigrate in ft/min und m/s) und `ofd-alerts` (die Einordnung der Lufträume kann den geplanten Steig- und Sinkflug berücksichtigen). `ofd-geo` ist unverändert.

Die App liefert weiterhin kein Flugzeug mit, also auch kein Beladeblatt und keine Checkliste. Jede Zahl gibt der Pilot aus Flughandbuch und Wägebericht ein; maßgeblich bleibt das Flughandbuch.

## Entscheidungen

### Steig- und Sinkflug im Navlog

1. **Je Phase drei Angaben: Rate, wahre Eigengeschwindigkeit, Verbrauch.** Nur die Rate ist Pflicht. Fehlt die Geschwindigkeit, gilt die Reisegeschwindigkeit, fehlt der Verbrauch, der im Reiseflug. Steig- und Sinkflug sind einzeln freiwillig: Ein Profil kann nur einen Steigflug nennen.
2. **Eine Rate und eine Geschwindigkeit für alle Höhen.** Dass ein Flugzeug oben schlechter steigt, bildet der Pilot mit einem mittleren Wert aus dem Flughandbuch ab. Eine Steigtabelle je Höhe und Temperatur gibt es nicht; sie wäre genauer und verlangte deutlich mehr Eingabe.
3. **Gestiegen wird von der Platzhöhe des Startplatzes zur Reiseflughöhe, gesunken so, dass das Flugzeug am Zielplatz in Platzhöhe ankommt.** Platzrunde und Anflugverfahren sind nicht eingerechnet. Ist der erste oder letzte Wegpunkt kein Flugplatz mit Höhe, oder fehlt die Reiseflughöhe, entfällt die Phase, und unter dem Navlog steht sie bei „Nicht eingerechnet“.
4. **Der Wind geht in beide Phasen ein.** Bei Gegenwind ist die Strecke bis zur Reiseflughöhe kürzer. Steig- und Sinkflug können über mehrere Legs reichen; das Navlog nennt das Ende des Steigflugs und den Beginn des Sinkflugs mit Leg, Strecke und Zeit.
5. **Reicht die Route nicht, um die Reiseflughöhe zu erreichen, geht der Steigflug dort in den Sinkflug über, wo sich beide treffen.** Das Navlog nennt die Höhe, die tatsächlich erreicht wird.
6. **Ohne Angaben rechnet das Navlog wie vor M9** mit der Reisegeschwindigkeit von Platz zu Platz. Die Zahlen aus FLT-001 sind unverändert.
7. **Jedes Navlog sagt, was es enthält.** Unter den Summen steht, ob Steig- und Sinkflug und Rollen eingerechnet sind; dieselbe Zeile steht im Programm `ofd` und in der App.
8. **Geprüft gegen eine unabhängige Rechnung,** die Steig- und Sinkflug Sekunde für Sekunde fliegt (`tools/flight-fixtures/climb_reference.py`, neun Routen). Der Kern rechnet geschlossen; beide stimmen auf 1 s und 0,01 l überein. Die Zahlen der Flugzeuge in dieser Datei sind erfunden.

### Lufträume entlang der Route

9. **Der geplante Steig- und Sinkflug macht den Bereich möglicher Lufträume nie kleiner.** Bis M9 galt um Start und Ziel jeder Luftraum als möglich, den ein Flug mit mindestens 200 ft je NM treffen kann. Das bleibt. Ist der geplante Verlauf flacher als 200 ft je NM, gilt der geplante (`AltitudePlan::with_planned_gradients` in `ofd-alerts`). Ein Flugzeug, das schlecht steigt, bleibt länger tief, und das muss die Planung sehen.
10. **Die Planung verlässt sich nicht darauf, dass der Pilot so steigt wie geplant.** Deshalb wird der Bereich nicht auf den geplanten Verlauf verengt. Das wäre bequemer, weil weniger Lufträume als „möglich“ stehen blieben, aber ein steilerer oder späterer Steigflug als geplant träfe dann Lufträume, die die Liste nicht nennt.
11. **Das Höhenprofil zeigt den geplanten Verlauf** als gestrichelte Linie in der Farbe der Route statt der waagerechten Linie in Reiseflughöhe.

### Kraftstoff

12. **Kraftstoff für Anlassen und Rollen ist beim Abheben weg.** Gebraucht wird Rollen plus Route plus Reserve. Der Rest an jedem Wegpunkt und die Zeiten im Flug gehen von dem aus, was nach dem Rollen an Bord ist.
13. **Was nicht angegeben ist, wird nicht ergänzt.** Ohne Angabe zum Rollen ist keines eingerechnet, ohne Steigflug gilt der Verbrauch im Reiseflug über die Flugzeit, und das Urteil nennt beides. Ein Ausweichplatz ist nie enthalten.

### Beladeblatt

14. **Das Beladeblatt gehört zum Flugzeug, die Beladung zum Flug.** Das Blatt nennt Leermasse mit Schwerpunkt, höchstens zwölf Stationen mit Hebelarm und freiwilliger Höchstlast, Hebelarm und Dichte des Kraftstoffs, die höchstzulässige Abflugmasse, freiwillig die höchstzulässige Landemasse und die Masse ohne Kraftstoff, und die Hüllkurve.
15. **Einheiten wie im Flughandbuch:** Massen in kg oder lb, Hebelarme in m, mm oder Zoll, je Blatt eine Wahl. Gerechnet wird über `ofd-units`; angezeigt wird in der Einheit des Blatts.
16. **Hebelarme wachsen nach hinten.** Ein kleinerer Wert liegt weiter vorn; „vor der vorderen Grenze“ und „hinter der hinteren Grenze“ sind danach benannt. Das passt zu den Flughandbüchern der Flugzeuge, für die die App gedacht ist. Ein Muster, dessen Bezugsebene anders zählt, lässt sich so nicht eingeben.
17. **Die Hüllkurve ist ein Vieleck aus Punkten (Schwerpunktlage, Masse),** wie im Diagramm „Schwerpunktgrenzen“ des Flughandbuchs, höchstens 24 Punkte, in der Reihenfolge um das Vieleck herum. Zwischen zwei Punkten gilt die gerade Verbindung. Der Rand zählt zum zulässigen Bereich. Eine Hüllkurve als Moment über Masse lässt sich nicht eingeben; der Pilot rechnet sie in Schwerpunktlagen um.
18. **Für den Kraftstoff nennt das Blatt Hebelarm und Dichte zusammen;** nur eines von beiden ist ein Fehler. Eine Dichte nimmt der Kern nicht an, auch nicht die von Avgas: Ohne beide gibt es kein Urteil. Brauchbar sind 0,5 bis 1,0 kg je Liter; die App nennt neben dem Feld die üblichen Werte (Avgas etwa 0,72, Kerosin etwa 0,80).
19. **Unbrauchbare Blätter werden mit Grund abgelehnt:** eine Hüllkurve mit einem oder zwei Punkten, ohne Fläche oder mit Kanten, die sich kreuzen; eine Höchstmasse unter der Leermasse; eine Landemasse über der Abflugmasse; eine Station ohne Namen; nicht endliche oder unsinnig große Werte.

### Urteil zu Masse und Schwerpunkt

20. **Drei Zeitpunkte:** ohne Kraftstoff, Abflug (Kraftstoff an Bord abzüglich Rollen) und Landung (abzüglich des Kraftstoffs für die Route aus dem Navlog). Ohne Navlog ist die Landung nicht beurteilt, und das steht da.
21. **Auch jeder Stand des Kraftstoffs dazwischen wird geprüft,** in 200 Schritten zwischen Abflug und Landung und zwischen Landung und leerem Tank. Liegen Abflug und Landung in der Hüllkurve und ein Stand dazwischen nicht, ist das eine Verletzung im geplanten Flug. Verlässt der Schwerpunkt die Hüllkurve erst nach der geplanten Landung, auf dem Weg zum leeren Tank, ist das ein Hinweis mit der Kraftstoffmenge, ab der es so ist.
22. **Jede Überschreitung steht mit ihrem Betrag da:** Masse über der Höchstmasse (Abflug, Landung, ohne Kraftstoff), Last über der Höchstlast einer Station, Schwerpunkt vor der vorderen oder hinter der hinteren Grenze mit dem Abstand in der Einheit des Blatts.
23. **Was fehlt, fehlt.** Ohne Flugzeug, ohne Beladeblatt, ohne Angabe zur Beladung, ohne Hebelarm für den Kraftstoff oder ohne Kraftstoffmenge gibt es kein Urteil, und der Grund steht da. Dasselbe gilt, wenn an Bord mehr Kraftstoff angegeben ist, als der Tank fasst; das kann nach einem Wechsel des Flugzeugs so sein, und dann bleibt wie beim Kraftstoff auch hier das Urteil aus. Eine Beladung, in der jede Station leer ist, gilt als angegeben, sobald der Pilot eine Station gesetzt hat.
24. **Ein Ergebnis mit angenommenem vollem Tank oder ohne Hüllkurve ist nie einfach „in Ordnung“.** Gibt der Pilot den Kraftstoff an Bord nicht an, gilt der volle Tank aus dem Profil, und das Ergebnis trägt einen Hinweis. Hat das Blatt keine Hüllkurve, werden nur die Massen beurteilt, und auch das steht als Hinweis da.
25. **Geprüft gegen eine unabhängige Rechnung** mit Brüchen in den Einheiten des Blatts (`tools/flight-fixtures/wb_reference.py`, 16 Fälle, darunter ein UL mit 600 kg). Der Kern rechnet in Kilogramm und Metern; beide stimmen auf 0,1 kg und 1 mm überein. Die Flugzeuge sind erfunden. **Der Vergleich mit dem Beispiel eines echten Flughandbuchs steht aus** und ist Renes Sache.

### Beladung und Haken je Flug

26. **Beladung und Haken stehen beim Flug** und überstehen einen Neustart. Wechselt der Flug sein Flugzeug oder wird das Flugzeug gelöscht, beginnen beide von vorn: Die Stationen eines anderen Flugzeugs passen nicht.
27. **„Noch einmal fliegen“ und „Rückflug“ übernehmen weder Beladung noch Haken.** Ein neuer Flug ist neu zu beladen und neu abzuhaken.
28. **Der Stand der Flüge hat jetzt Format 2.** Format 1 aus M7c wird ohne Verlust gelesen; geschrieben wird nur Format 2. Eine ältere App liest Format 2 nicht.
29. **Die Zeile „Masse und Schwerpunkt“ in „Bereit zum Flug“ steht nach dem Kraftstoff.** Verletzte Grenze: Problem. Angenommener voller Tank, fehlende Hüllkurve oder nicht beurteilte Landung: Hinweis. Ohne Beladeblatt oder Beladung: nicht geprüft. „In Ordnung“ nur, wenn alles angegeben und nichts verletzt ist.

### Checklisten

30. **Checklisten gehören zum Flugzeug,** höchstens 40 je Flugzeug mit höchstens 150 Punkten. Geschrieben wird eine Checkliste als Text, ein Punkt je Zeile; Text und Antwort trennt eine Punktreihe, ein Tabulator, ein Gedankenstrich oder ein Doppelpunkt. Jede ist „normal“ oder „Notfall“; Notfall-Checklisten stehen in der App oben.
31. **Die App bietet nichts von selbst an und hakt nichts von selbst ab.** Der Pilot öffnet die Checkliste und bestätigt jeden Punkt. Der Kern nennt den nächsten offenen Punkt und die nächste offene Checkliste. Dass Checklisten zur Flugphase von selbst erscheinen, stand als Idee im Vorschlag zu M7c; gebaut ist es nicht, weil es die Flugansicht weiter füllt und Rene die erst aufräumen will. Wird eine Checkliste geändert, beginnt sie in allen Flügen von vorn. Ein dupliziertes Flugzeug bekommt Kopien von Beladeblatt und Checklisten.

### Schwellen für Abheben und Aufsetzen

32. **Nennt das Flugzeug seine Mindestgeschwindigkeit (VS0), richten sich die Schwellen danach,** die ohne Höhe über Grund gelten: „fliegt noch“ ab 0,7 · VS0, mindestens 15 kt; „abgehoben“ ab 1,1 · VS0.
33. **Die Schwellen werden dadurch nur kleiner, nie größer** als die festen Werte aus PHASE-004 (25 kt und 40 kt). Ein langsames UL bei Gegenwind gilt so nicht als gelandet, und ein schnelles Flugzeug ändert nichts.
34. **Mit Höhe über Grund bleibt alles wie in PHASE-004.** Die Höhe geht vor; die Geschwindigkeit entscheidet nur, wo keine Höhe über Grund vorliegt.

### Programm `ofd`

35. **Ein Flugzeug als Datei** (`--aircraft <datei>`, JSON) mit Beladeblatt und Checklisten, in den Einheiten des Flughandbuchs. Ein Schlüssel, den das Programm nicht kennt, ist ein Fehler, damit ein Tippfehler nicht stillschweigend eine Angabe kostet. `--aircraft` und die einzelnen Angaben (`--tas`, `--burn`, `--tank`, `--reserve`, `--unit`) schließen sich aus.
36. **`ofd wb` endet auch dann mit 0, wenn eine Grenze verletzt ist.** Es nennt das Urteil; ein Fehler ist nur, was sich nicht rechnen lässt. So verhält sich auch `ofd brief`.

### App

37. **In der Flugansicht kommt ein Knopf dazu,** „Checkliste“, und nur, wenn das gewählte Flugzeug Checklisten hat. Masse und Schwerpunkt stehen in der Spalte „Planen“ und in „Bereit zum Flug“, nicht im Flug.
38. **Die App rechnet nichts.** Sie reicht Eingaben an den Kern und zeichnet, was er liefert, auch die Hüllkurve mit den drei Punkten.
39. **Der Beladeplan zeigt Masse und Hebelarm je Zeile, das Moment nicht.** Die Summen nennen Masse und Schwerpunktlage, wie sie gegen die Hüllkurve geprüft werden.

### Fixtures

40. **`fixtures/flight/climb-de.json`, `mass-balance.json` und `aircraft-zweisitzer.json` sind nicht von einem Menschen geprüft** (`human_verified: false`). Die ersten beiden sind Rechenwerte aus erfundenen Zahlen; sie weisen nach, dass der Kern richtig rechnet, nicht, dass ein Beladeblatt zu einem echten Flugzeug passt.
