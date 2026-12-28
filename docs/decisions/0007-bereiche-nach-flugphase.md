# 0007 Bereiche nach Flugphase, Flugzustand und nächste Zone: Festlegungen

Stand: 30.11.2026 · Status: vorgeschlagen mit dem Pull Request zu M7b, zur Durchsicht durch Rene

## Kontext

M7b gliedert die App in drei Bereiche (Planen, Fliegen, Nach dem Flug). Die Regeln stehen im Implementierungsplan unter „iPad-App“; Rene hat sie am 29.11.2026 beschlossen. Beim Bauen blieben Fragen, die der Plan offen lässt: Woran erkennt der Kern Abheben und Aufsetzen, wenn er nur einen Satellitenempfänger hat? Was heißt „Flug beenden“ genau? Was zeigt die Zeile „Nächste Zone“, wenn nichts voraus liegt? Diese Datei hält die Antworten fest.

Alle Schwellen hier sind Startwerte. Geprüft sind sie an simulierten Flügen, auch mit dem echten Gelände für DE. Einen echten Flug und eine Fahrt im Auto hat noch niemand damit gemacht.

## Entscheidungen

### Bereich

1. **Der Bereich ist Zustand im Kern** (`ofd_core::phase`). Er wechselt über den Command `phase.set` und in genau einem Fall von selbst: nach Fliegen, wenn das Flugzeug losrollt. Die App beginnt mit Planen.
2. **Was ein Bereich zeigt, steht als Tabelle im Kern** (`Phase::content`), nicht in der Oberfläche. Die App fragt sie in jedem Takt ab und ordnet danach an. So bleibt die Regel an einer Stelle und hat einen Test.
3. **Warnungen, „Was ist hier“, Flugplatzinfos und Tag oder Nacht gibt es in jedem Bereich.** Der Bereich nimmt nie eine Warnung weg. **Geändert am 27.12.2026 auf Renes Wunsch (ALR-012):** Im Stand gibt es Warnungen vor Lufträumen nur im Bereich Flug. In Planung und Nachbereitung ruht die Luftraumwarnung, bis das Flugzeug rollt oder fliegt; dann warnt die App in jedem Bereich gleich, und der Bereich nimmt weiter keine Warnung weg (PHASE-005). Anlass war die Meldung zu einem Beschränkungsgebiet, die am Schreibtisch in der Planung auftauchte. Rollen und Flug erkennt der Flugzustand (Punkt 7 und folgende) nur aus Fixen, die auf 100 m genau sind. Damit eine ungenaue Ortung im Flug keine Warnung kostet, zählt in Planung und Nachbereitung auch ein einzelner Fix, der schneller ist, als ohne Höhe über Grund als Flug gilt (PHASE-011, ohne Angabe zum Flugzeug 40 kt). Beim Losrollen wechselt die App ohnehin in den Bereich Flug (Punkt 1).
4. **Aus dem Bereich Fliegen heraus verlangt der Kern eine Bestätigung, solange sich das Flugzeug bewegt.** Das gilt für den Wechsel nach Planen und für „Flug beenden“. Ob es sich bewegt, sagt der Flugzustand; fällt die Position aus, gilt der letzte Stand weiter, weil ohne Fix niemand weiß, dass es steht. Im Stand geht jeder Wechsel ohne Rückfrage.
5. **Nach einem bestätigten Wechsel im Rollen springt die App nicht zurück.** Von selbst nach Fliegen geht es nur beim Losrollen, und das ist ein Ereignis: Erst nach zehn Sekunden Stillstand ist das nächste Losrollen ein neues.
6. **Der Bereich übersteht einen Neustart.** Die App legt Bereich und Flug ab, sobald sich etwas ändert, und im Flug jede halbe Minute. War das Flugzeug in der Luft, zählen die Zeiten über die Lücke weiter. Ein Stand, der älter ist als sechs Stunden, ist kein Neustart im Flug mehr: Die App beginnt dann mit Planen, und der Flug von damals steht als beendet da.

### Flugzustand

7. **Losrollen: schneller als 10 kt für 5 Sekunden, und dabei vom Fleck gekommen.** Verlangt wird mindestens die halbe Strecke, die zu 10 kt gehört, in der Luftlinie. Gehen mit dem Gerät bleibt unter 10 kt. Ein Sprung der Ortung im Stand ergibt einen einzelnen schnellen Fix oder eine Geschwindigkeit ohne Weg; beides zählt nicht. Fixe mit mehr als 100 m Unsicherheit übergeht der Flugzustand ganz. Ein Auto oder ein Fahrrad zählt als rollendes Flugzeug; unterscheiden lässt sich das nicht.
8. **Abheben und Aufsetzen entscheidet die Höhe über Grund,** wenn der Empfänger eine Höhe nennt und ein Geländepaket geladen ist. Abheben: 3 Sekunden lang mindestens 30 m über Grund und schneller als 25 kt. Aufsetzen: 2 Sekunden lang weniger als 8 m über Grund und langsamer als 90 kt. Ein Touch-and-go ist damit eine Landung und ein neues Abheben; ein tiefer Überflug mit Reisegeschwindigkeit ist keine Landung.
9. **Empfänger und Höhenmodell weichen voneinander ab.** Den Unterschied misst der Flugzustand, solange das Flugzeug langsamer als 15 kt und damit sicher am Boden ist, und zieht ihn ab. Am Zielplatz kann er anders sein; dann greift Regel 11.
10. **Der Zeitpunkt des Abhebens ist der letzte Fix am Boden,** nicht der Augenblick der Erkennung, die rund zehn Sekunden später kommt. Weiter als 20 Sekunden zurück wird nicht datiert.
11. **Wer langsamer als 25 kt ist, fliegt nicht.** Nach 5 Sekunden gilt das Flugzeug als gelandet, auch wenn die Höhe über Grund etwas anderes sagt. Ein sehr langsames Flugzeug im starken Gegenwind auf kurzem Endanflug wäre damit einige Sekunden zu früh gelandet.
12. **Ohne Höhe oder ohne Gelände bleibt nur die Geschwindigkeit:** Abheben nach 5 Sekunden über 40 kt, Aufsetzen nach Regel 11. Ein Touch-and-go ist so nicht zu erkennen, und ein Auto auf der Landstraße gilt als Flugzeug. Die App braucht für verlässliche Zeiten das Geländepaket.
13. **Startet die App im Flug, bleibt der Zeitpunkt des Abhebens offen.** Erfunden wird keiner. Flugzeit und Strecke zählen ab der Erkennung, und die Anzeige sagt, dass sie zu klein sind.
14. **Die Schwellen für Abheben und Aufsetzen sind feste Werte,** bis sie mit M9 aus dem Flugzeugprofil kommen.

### Zeiten des Flugs

15. **Blockzeit: vom Losrollen bis zur letzten Bewegung.** Ein Zwischenstopp zählt mit, sobald es weitergeht; der Stillstand am Ende zählt nicht.
16. **Flugzeit: die Summe der Zeiten in der Luft.** Die Sekunden am Boden bei einem Touch-and-go zählen nicht.
17. **Zwei Strecken:** in der Luft und in Bewegung insgesamt, jeweils von Fix zu Fix. Im Stand wächst nichts, auch wenn die Ortung wandert.
18. **Alles ist gerechnet und nicht gemessen,** und so steht es in der App und im Programm `ofd`. Für das Bordbuch zählt die Uhr im Cockpit.
19. **„Flug beenden“ ist der Wechsel nach „Nach dem Flug“.** Er schließt den Flug mit dem jetzigen Stand ab; was danach kommt, ist ein neuer Flug. Angeboten wird er, wenn das Flugzeug nach einer Landung zwei Minuten steht. Ein Zwischenstopp, bei dem der Pilot das Angebot stehen lässt, gehört zum selben Flug.
20. **Steht das Flugzeug vor dem ersten Abheben lange,** etwa am Rollhalt, gibt es kein Angebot: Es gilt nur nach einer Landung.
21. **Ein Flug aus der Simulation ist als simuliert gekennzeichnet und wird nicht gesichert.** Wechselt die Quelle der Position zwischen Empfänger und Simulation, wird ein laufender Flug verworfen.

### Nächste Zone

22. **Die Zeile schaut auf dem Kurs über Grund zehn Minuten voraus,** dieselbe gerade Linie wie die Warnungen, nur länger. Der geplanten Route folgt sie nicht. Für die Route spräche, dass sie Kurven kennt; dagegen, dass niemand weiß, ob der Pilot ihr gerade folgt, und dass Zeile und Warnbanner dann verschiedene Lufträume nennen könnten. Das ist eine Frage an Rene.
23. **„Etwas zu tun“ ist, wo die Warnungen bis Vorsicht oder Warnung gehen:** Lufträume mit Freigabe und solche mit einer Auflage wie TMZ und RMZ. Was nur einen Hinweis gibt, steht nicht in der Zeile.
24. **Die Höhe zählt wie bei den Warnungen,** mit demselben senkrechten Abstand. Deutlich über oder unter einem Luftraum steht er nicht da. Ohne Höhe oder ohne QNH für eine Flugfläche steht da, was in Frage kommt.
25. **Verglichen wird die Höhe im Augenblick.** Einen Steig- oder Sinkflug, der erst später in einen Luftraum führt, sieht die Zeile nicht. Die Warnung rechnet ihn ein und meldet sich.
26. **Liegt nichts voraus, nennt die Zeile den Luftraum, in dem das Flugzeug ist,** oder an dem es in der Höhe knapp vorbeifliegt („Knapp unter Luftraum C FRANKFURT“). Der Plan nennt an dieser Stelle gleich die FIS-Frequenz; in einer Kontrollzone oder RMZ wäre das die falsche.
27. **Sonst der FIS-Sektor, in dem das Flugzeug fliegt.** Kommen mehrere Sektoren mit verschiedenen Frequenzen in Frage und entscheidet die Höhe nicht, nennt die Zeile keine Frequenz.
28. **Wen rufen: dieselbe Regel wie in der Warnung** ([0006](0006-luftraumwarnungen.md), Punkte 25 bis 27). Nennen die Daten keine Frequenz, steht „Frequenz nicht in den Daten“ da.
29. **Die Zeit bis zum Eintritt steht in ganzen Minuten, abgerundet.** Lieber zu früh handeln als zu spät; unter einer Minute steht „in unter 1 min“.
30. **Die Zeile wechselt erst, wenn sechs Sekunden lang dasselbe gilt.** Sonst flackert sie, wenn das Flugzeug an einer Grenze entlangfliegt, etwa in der Platzrunde an der Obergrenze einer RMZ. Ein Luftraum voraus wartet nicht.

### Simulation

31. **Die bisherige Simulation bleibt, wie sie ist** (Reiseflug entlang der Route, SIM-001). Dazu kommt der Command `position.simulate.flight`: ein ganzer Flug von Stand zu Stand, entlang der Route oder ohne Route als zwei Platzrunden in Schönhagen mit Touch-and-go (SIM-002). Nur so lassen sich die Bereiche am Schreibtisch und auf dem iPad ausprobieren.
32. **Am Boden folgt das simulierte Flugzeug dem Gelände,** wenn ein Geländepaket geladen ist, wie ein echtes es tut.

## Was bewusst nicht dabei ist

- Der Wechsel der Zeile auf den Zielplatz kurz vor dem Ziel (Frequenz, Pisten, Platzhöhe). Der Plan nennt ihn, die Zeile PHASE-008 in `parity.md` nicht. Er passt zu M7c, wo der Flug Start und Ziel kennt.
- Der geflogene Track, das Logbuch und der Export im Bereich „Nach dem Flug“ (FLT-003, LOG-001).
- Eine Liste der Flüge. Der Bereich zeigt den zuletzt beendeten Flug.

## Folgen

- `ofd-flight` hat zwei neue Module: `flightstate` (Losrollen, Abheben, Aufsetzen, Stillstand) und `flightlog` (Zeiten und Strecken). `ofd-core` hat `phase` und `next_zone`. `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert.
- Drei neue Commands: `phase.set`, `phase.restore`, `position.simulate.flight`.
- Jeder Fix fragt einmal das Gelände am Ort ab und alle zwei Sekunden die Lufträume zehn Minuten voraus.
- Das Programm `ofd` hat den Befehl `fly`, der einen ganzen Flug simuliert und ausgibt, was der Kern daran erkennt.
- Offen für später: die Probe im Auto und im Flug, die Schwellen aus dem Flugzeugprofil (M9), eine barometrische Höhe (M8), die Platzhöhe als zweite Quelle für die Höhe über Grund am Zielplatz.
