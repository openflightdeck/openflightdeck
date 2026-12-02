# 0011 NOTAMs und aktive Sperrgebiete: Festlegungen

Stand: 2.12.2026 · Status: gilt; mit Pull Request 28 von Rene am 2.12.2026 freigegeben. Die Schwellen unter „Offen“ hat er dabei nicht einzeln bestätigt

## Kontext

M10 bringt NOTAMs in den Kern: lesen, für einen Flug auswählen, im Klartext und auf der Karte zeigen, und Sperr- und Beschränkungsgebiete erkennen, die ein NOTAM aktiviert. Der Plan nennt dafür vier Zeilen in `parity.md` (NTM-001 bis NTM-003, ARS-001) und lässt offen, woher die NOTAMs kommen, wie sie aufs Gerät gelangen und nach welchen Regeln ausgewählt wird. Diese Datei hält fest, wie es gebaut ist, damit es bei der Durchsicht auffällt.

**Was M10 nicht leistet, steht hier zuerst, weil es fliegerisch zählt:**

- **Die Auswahl ersetzt keine Flugberatung.** Der Satz steht in der App an jeder Liste von NOTAMs, im Programm `ofd` unter jeder Ausgabe und in der Zeile „NOTAMs“ von „Bereit zum Flug“. Diese Zeile wird nie „in Ordnung“.
- **Ob die Quelle alle NOTAMs für Deutschland liefert, ist nicht nachgewiesen** (NTM-002 ist offen). Der Vergleich von zehn Routen mit dem Briefing der DFS ist Arbeit für einen Menschen.
- **Gebiete, die nicht per NOTAM aktiviert werden, kennt der Kern nicht.** Für die tägliche Nutzung von TRA und anderen flexibel genutzten Lufträumen (AUP/UUP) gibt es noch keine freie Quelle. ARS-001 ist deshalb nur für ED-R erfüllt, die ein NOTAM aktiviert.
- **Die Lizenz der NOTAM-Daten ist nicht geklärt.** Die Anfragen an die FAA (NMS) und an die DFS vom November 2026 sind ohne Antwort. Bis dahin liegen echte NOTAMs nur auf Renes Rechner und Geräten; nichts davon steht im Repository, und kein NOTAM-Paket wird veröffentlicht.

`ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. Die Luftraumwarnungen im Flug kennen NOTAMs noch nicht (Punkt 30).

## Entscheidungen

### Quelle und Weg aufs Gerät

1. **Quelle ist der NOTAM-Dienst der FAA (NMS), vorerst in seiner Testumgebung („Staging“).** Er liefert NOTAMs weltweit mit dem Wortlaut nach ICAO, auch die des deutschen NOTAM-Büros und der Bundeswehr. Rene hat dafür einen Zugang. Die Testumgebung ist kein Betriebsdienst: Sie kann ausfallen oder veraltete Daten liefern, und die App nennt die Quelle deshalb als „FAA NMS (Staging)“.
2. **Die App ruft NOTAMs nicht selbst ab und hat keine Zugangsdaten.** Der Zugang ist persönlich und gehört nicht in eine App, die viele installieren. Stattdessen holt ein Skript die Antworten (`tools/notam/abruf.sh`), die Pipeline baut daraus ein signiertes Paket (`ofd-pipeline notam`), und der Kern prüft es wie jedes andere Paket. Das ist derselbe Weg wie für Navigationsdaten und Karte (Entscheidung 0004).
3. **Ein NOTAM-Paket ist ein Ordner `notam-<gebiet>-<JJJJ-MM-TT.hhmm>`** mit `manifest.json`, `manifest.sig` und `notam.json`. Die Version ist der Zeitpunkt des Abrufs in UTC. Der Kern lädt beim Start und auf den Befehl `notam.load` das Paket mit der neuesten Version aus der Paketablage. Ein Paket mit ungültiger Signatur wird abgelehnt, und der Bestand davor bleibt.
4. **Wie das Paket regelmäßig aufs iPad kommt, ist offen.** Zur Zeit kopiert man es von Hand in die Paketablage der App. Solange die Lizenz ungeklärt ist, darf es nicht auf die öffentliche Ablage der anderen Pakete. Das ist eine Entscheidung für Rene (siehe „Offen“).
5. **Abgefragt wird dreifach,** weil keine einzelne Abfrage nachweislich alles liefert: je herausgebender Stelle (`EDDZYNYX`, `ETCZYOYX`), je Fluginformationsgebiet als Ort (`EDWW`, `EDGG`, `EDMM`, `EDUU`, `EDVV`, `EDXX`) und in zwölf Kreisen von 100 NM, die Deutschland überdecken. Mehr als 100 NM erlaubt der Dienst nicht. Die Kreise bringen auch NOTAMs der Nachbarn nahe der Grenze. Scheitert eine Abfrage, entsteht kein Paket: Eine abgelehnte Abfrage ist kein Gebiet ohne NOTAMs.
6. **Das Paket enthält den Wortlaut jedes NOTAM, die herausgebende Stelle und den Zeitpunkt der letzten Änderung, sonst nichts Abgeleitetes.** Gelesen wird beim Laden im Kern. So liest ein besserer Leser auch alte Pakete besser. Die einzelnen Felder des Dienstes werden nicht übernommen; sie sind stellenweise falsch getrennt.

### Lesen (`ofd-notam`)

7. **Der Wortlaut ist die Wahrheit.** Jedes NOTAM behält seinen Wortlaut, und jede Anzeige zeigt ihn mit an. Klartext, Zeitplan und Geometrie sind Lesehilfen.
8. **Nichts wird geraten, und im Zweifel wirkt ein NOTAM.** Ein Zeitplan in ungewohnter Form (etwa mit `EXC`) gilt als ungelesen; das NOTAM zählt dann für seine ganze Gültigkeit, und die Anzeige sagt das. Zeiten mit Sonnenauf- oder -untergang zählen den ganzen Tag. Ein geschätztes Ende (`EST`) ist kein Ende: Das NOTAM gilt, bis es ersetzt oder aufgehoben ist. Eine Höhe ohne Bezug bleibt Wortlaut.
9. **Die Felder werden in ihrer festen Reihenfolge gesucht.** Eine Marke wie `D)` zählt nur dort, wo das Feld stehen darf. „(BAUMHOLDER D) ADDN ACTIVE“ im Text ist kein Zeitplan.
10. **Der Q-Code wird ins Deutsche übersetzt** („Beschränkungsgebiet: aktiviert“). Die Tabellen stammen aus dem ICAO-Handbuch Doc 8126; gegen das Handbuch geprüft hat sie noch kein Mensch. Deshalb steht neben dem Klartext immer der Wortlaut.
11. **Geometrie aus dem Text nur, wenn sie eindeutig ist:** genau ein Radius mit genau einer Koordinate als Kreis, eine Kette von mindestens drei Koordinaten als Vieleck, sonst die Koordinaten als einzelne Punkte. Sonst gilt der Kreis der Q-Zeile.
12. **Ersetzt und aufgehoben wird je herausgebender Stelle.** `NOTAMR` und `NOTAMC` nehmen das genannte NOTAM derselben Stelle aus dem Bestand. Prüflisten und Aufhebungen selbst gehören nicht zum Bestand.
13. **Ein NOTAM, das eine zweite Stelle wortgleich weitergibt, zählt einmal.** Gleiche Nummer und gleicher Wortlaut unter zwei Stellen sind dasselbe NOTAM; behalten wird die alphabetisch erste Stelle. Ersetzt eine Stelle ein NOTAM, das nur noch unter der anderen geführt wird, wirkt das trotzdem. Am 2.12.2026 betraf das 74 von 3033 Einträgen.
14. **Was der Leser nicht versteht, wird gezählt und genannt, nicht verschwiegen.** Der Stand der NOTAMs nennt die Zahl nicht lesbarer Einträge; der Bericht der Pipeline nennt jeden mit dem Grund. SNOWTAM und andere Formen, die kein NOTAM nach ICAO sind, liest der Leser nicht.

Zahlen des Abrufs vom 2.12.2026, 09:33 UTC: 20 Antworten, 3033 verschiedene Einträge, 2800 geltende NOTAMs, 4 nicht lesbar; 371 mit Zeitplan, davon 22 nicht gelesen; 503 mit Höhengrenzen, alle gelesen; aus dem Text 214 Kreise, 38 Vielecke und 816 NOTAMs mit einzelnen Punkten.

### Auswahl für den Flug (`ofd-core`)

15. **Zum Flug gehören vier Gruppen:** die NOTAMs des Startplatzes, des Zielplatzes (und der Plätze dazwischen), NOTAMs für Strecke und Navigationswarnungen, deren Gebiet näher als **10 NM** an der Route liegt, und NOTAMs ohne umgrenztes Gebiet für die Fluginformationsgebiete der Route („Gebietsweit“). NOTAMs anderer Flugplätze gehören nicht dazu.
16. **Ein sehr großer Kreis der Q-Zeile ist kein Ort.** Hat ein NOTAM kein Gebiet aus dem Text und einen Kreis über **60 NM**, zählt es als gebietsweit, wenn der Kreis den Korridor erreicht: ohne Abstand zur Route, nicht in „Was ist hier“, nicht auf der Karte. Ohne diese Regel standen landesweite NOTAMs bei jedem Flug unter „Entlang der Route“ mit Abstand 0.
17. **Das Zeitfenster ist der Flug mit einer Stunde davor und danach.** Ohne Abflugzeit prüft der Kern die nächsten 24 Stunden und sagt das. Ein NOTAM zählt, wenn es im Fenster gilt oder gelten könnte.
18. **Nichts wird weggelassen, was betreffen könnte; einiges wird nach hinten sortiert.** Am Ende der Liste steht „Voraussichtlich ohne Bedeutung für diesen Flug“: NOTAMs nur für IFR, mit einer Untergrenze mehr als 1000 ft über der geplanten Flughöhe, oder außerhalb ihres gelesenen Zeitplans. Sie bleiben sichtbar, mit dem Grund.
19. **Jedes NOTAM nennt die herausgebende Stelle und, wo es einen Ort hat, den Abstand zur Route.**
20. **Ein Abruf gilt nach zwölf Stunden als veraltet.** Das ist eine erste Einstellung: NOTAMs kommen im Minutentakt, ein Flug wird aber selten kurz nach dem Abruf geplant. Veraltete NOTAMs bleiben sichtbar und sind als veraltet gekennzeichnet.

### Aktive Sperr- und Beschränkungsgebiete (ARS-001)

21. **Als Sperr- oder Beschränkungsgebiet zählt ein NOTAM mit dem Gegenstand `RP`, `RR` oder `RT`** (Sperrgebiet, Beschränkungsgebiet, zeitweiliges Beschränkungsgebiet), dessen Zustand nicht „aufgehoben“ (`CD`) oder „abgesagt“ (`CN`) ist.
22. **Das Gebiet kommt aus den Navigationsdaten.** Nennt der Text eine Kennung wie `EDR132B`, sucht der Kern den Luftraum `ED-R132B` in den Navigationsdaten, und zwar nur dort, wo die Q-Zeile hinzeigt. Gefunden zählt der echte Umriss: für den Abstand, für die Karte und für die Frage, ob die Route hindurchführt.
23. **„Die Route führt durch das Gebiet“ sagt der Kern nur mit echtem Umriss** (aus den Navigationsdaten oder als Vieleck oder Kreis aus dem Text). Der grobe Kreis der Q-Zeile reicht dafür nicht. Die Route wird alle halbe Seemeile abgetastet.
24. **Eine Kennung, die die Navigationsdaten nicht kennen, bleibt als Kennung stehen.** Das NOTAM zählt dann über den Kreis der Q-Zeile. Quellen werden dabei nicht zusammengeführt: Die Grenzen stammen von openAIP, die Aktivierung vom NOTAM, und beide sind mit ihrer Herkunft genannt.
25. **Die Höhe des Gebiets aus dem NOTAM geht vor.** Ein ED-R, das bis 18000 ft veröffentlicht ist und per NOTAM bis 9000 ft aktiviert wird, steht mit 9000 ft im NOTAM. Die Liste der Lufträume entlang der Route zeigt weiter die veröffentlichten Grenzen und „aktiv nach NOTAM“; sie verknüpft das noch nicht mit dem geladenen NOTAM (siehe „Offen“).

### „Bereit zum Flug“ (BRF-004)

26. **Eine Zeile „NOTAMs“ mit drei möglichen Zuständen, nie „in Ordnung“:** „Problem“, wenn die Route im Zeitfenster durch ein per NOTAM gemeldetes Sperr- oder Beschränkungsgebiet führt; „Hinweis“ in jedem anderen Fall mit geladenen NOTAMs, auch wenn keins zum Flug gefunden wurde, denn ob die Quelle alle liefert, ist nicht nachgewiesen; „nicht geprüft“ ohne geladene NOTAMs, mit veraltetem Abruf oder ohne Route. Ein als geschlossen gemeldeter Start- oder Zielplatz macht die Zeile noch nicht zum Problem; das NOTAM steht in der Liste (siehe „Offen“).
27. **Die Zeile nennt Zahlen je Gruppe, Quelle, Alter und den Satz zur Flugberatung.** Ein Tipp öffnet die NOTAMs zum Flug.

### Karte und Auskunft

28. **Die Karte zeichnet nur, was einen Ort hat:** Gebiete aus den Navigationsdaten und aus dem Text als Fläche, Kreise, einzelne Punkte. Per NOTAM gemeldete Sperr- und Beschränkungsgebiete sind rot und in jeder Zoomstufe zu sehen; andere Flächen ab Zoomstufe 7, Kreise und Punkte ab 8. Ohne diese Schwellen überdeckten die NOTAM-Punkte die Übersicht.
29. **„Was ist hier“ nennt die NOTAMs, deren Gebiet am getippten Ort liegt,** für die nächsten 24 Stunden, höchstens 25. Das Blatt eines Flugplatzes nennt dessen NOTAMs. Beide nennen Quelle und Alter.
30. **Keine Warnung im Flug aus NOTAMs.** `ofd-alerts` ist unverändert; ein per NOTAM aktiviertes Gebiet löst im Flug keine eigene Warnung aus. Die veröffentlichten ED-R warnen wie bisher. Das ist bewusst: Erst muss klar sein, wie verlässlich und wie aktuell die Quelle im Flug ist.

### Programm `ofd` (CLI-010)

31. **`ofd notam <wegpunkte>` listet die NOTAMs zum Flug oder zu einem Flugplatz,** `ofd brief` nennt die Zeile „NOTAMs“. Beide brauchen `--notams <paket>`; ohne Paket ist die Zeile „nicht geprüft“. Die Texte kommen aus dem Kern und sind dieselben wie in der App.

### Fixtures

32. **`fixtures/notam/nms-nachgestellt.json` ist erfunden.** Kein Amt hat diese NOTAMs herausgegeben. Die Datei hat die Form der Antwort des Dienstes und nennt echte Flugplätze und Gebiete, damit der Kern sie gegen die Navigationsdaten halten kann. Sie weist nach, dass der Kern liest und auswählt, wie hier beschrieben; sie weist nicht nach, dass der Dienst sich so verhält oder vollständig ist. Echte Antworten des Dienstes stehen nicht im Repository.

## Offen

- **NTM-002, Vollständigkeit:** zehn Routen durch Deutschland gegen das Briefing der DFS halten. Dafür braucht es einen Menschen mit Zugang zum Briefing.
- **Lizenz und Weitergabe der NOTAM-Daten:** Antworten der FAA und der DFS stehen aus. Davon hängt ab, ob ein NOTAM-Paket auf die öffentliche Ablage darf und ob die App NOTAMs für andere als Rene zeigen darf.
- **Betriebsdienst statt Testumgebung:** Der Zugang gilt zur Zeit für „Staging“.
- **Regelmäßiger Weg aufs iPad:** ein Lauf, der abruft, baut und ablegt, und ein Ort, von dem die App das Paket laden darf.
- **Freie Quelle für die tägliche Nutzung von TRA und anderen flexibel genutzten Lufträumen** (AUP/UUP).
- **Schwellen:** 10 NM Korridor, 60 NM für „gebietsweit“, 12 Stunden bis „veraltet“, 1000 ft über der Flughöhe. Erste Einstellungen, von Rene noch nicht bestätigt.
- **Viele gebietsweite NOTAMs:** Mit den echten Daten stehen je Flug rund 20 NOTAMs unter „Gebietsweit“, darunter Sicherheitshinweise zu fernen Lufträumen. Sie auszusortieren hieße raten; eine bessere Ordnung wäre eine spätere Arbeit.
- **Lufträume entlang der Route und NOTAM verknüpfen:** Die Zeile eines ED-R mit „aktiv nach NOTAM“ könnte das geladene NOTAM und seine Zeiten nennen.
- **Geschlossener Flugplatz als Problem:** Ein NOTAM, das Start- oder Zielplatz im Zeitfenster als geschlossen meldet, könnte die Zeile „NOTAMs“ auf „Problem“ setzen. Dafür muss der Leser Teilsperrungen (nur für bestimmte Flugzeuge, nur eine Bahn) sicher von einer Schließung trennen.
- **Q-Code-Tabellen** gegen Doc 8126 prüfen.
