# 0006 Luftraumwarnungen, Flughöhe und Gelände: Festlegungen in ofd-alerts

Stand: 29.11.2026 · Status: vorgeschlagen mit dem Pull Request zu M7, zur Durchsicht durch Rene

## Kontext

M7 bringt die Luftraumwarnungen, das Vertikalprofil und den Abgleich der Lufträume mit einer geplanten Flughöhe. Dabei gibt es Fragen ohne einzig richtige Antwort: Welche Lufträume warnen? Wann wird aus einem Hinweis eine Warnung? Was gilt, wenn die Höhe nur aus dem Satellitenempfänger kommt, das QNH fehlt oder das Gelände unbekannt ist? Diese Datei sammelt die Entscheidungen, damit sie bei der Durchsicht auffallen und später nicht stillschweigend kippen. Jede lässt sich mit einer Zahl oder einer Zeile ändern; die Tests nennen die Regel, die sie prüfen.

Zwei Fehler sind zu vermeiden, und sie ziehen in entgegengesetzte Richtungen: eine fehlende Warnung und eine Warnung zu viel. Die britische Luftfahrtbehörde beschreibt, dass Piloten Warnungen ungelesen wegdrücken, wenn es zu viele sind. Rot mit Ton ist deshalb eng gefasst; alles, was nur möglich ist, bleibt bei Vorsicht.

## Entscheidungen

### Vorausschau und Stufen

1. **Die Vorausschau ist eine gerade Linie** von der Position entlang des Kurses über Grund, so lang, wie das Flugzeug bis zur Schwelle für einen Hinweis kommt. Gerechnet wird mit jedem Fix, höchstens einmal in 0,9 Sekunden. Kurven sieht die Vorausschau nicht voraus; ein Luftraum neben dem Kurs warnt erst, wenn der Kurs hineinführt.
2. **Drei Stufen nach der Zeit bis zum seitlichen Eintritt:** Hinweis ab 3 Minuten, Vorsicht ab 2 Minuten, Warnung ab 1 Minute und im Luftraum. Die Schwellen lassen sich zwischen 15 Sekunden und 10 Minuten einstellen, müssen aber geordnet bleiben.
3. **Unter 5 kt über Grund und ohne Kurs gibt es keine Vorausschau.** Der Kurs über Grund taugt dann nicht. Die Anzeige sagt nicht eigens, dass sie wartet; ohne Position oder ohne Navigationsdaten sagt sie, dass nicht überwacht wird. **Ergänzt am 27.12.2026 (ALR-011):** Aus dem Stand beginnt die Vorausschau unter 15 kt erst, wenn die Bewegung 3 Sekunden anhält. Im Stand nennt die Ortung für einzelne Fixe ein paar Knoten und einen Kurs, vor allem im Haus; vorher galt das Flugzeug dann eine Sekunde lang als rollend, die Meldung zum Luftraum am Ort erschien und verschwand, und vor einem Luftraum nebenan konnte eine Warnung ertönen. Ab 15 kt zählt jeder Fix sofort: Wer die App im Flug startet oder auf der Bahn beschleunigt, wartet nicht. Lief die Vorausschau in den letzten 3 Sekunden, geht sie ohne Wartezeit weiter. Die Kosten: Wer langsamer als 15 kt losrollt, bekommt die erste Meldung bis zu 3 Sekunden später, das sind höchstens 23 Meter. **Ergänzt am 27.12.2026 (ALR-012):** In Planung und Nachbereitung ruht die Vorausschau, solange das Flugzeug nicht rollt oder fliegt, siehe [0007](0007-bereiche-nach-flugphase.md), Punkt 3.
4. **Lufträume, in denen das Flugzeug losrollt, gelten als bekannt.** Wer in einer Kontrollzone startet, hat die Freigabe. Die Zone steht als quittierte Zeile da und löst keinen Ton aus. Dasselbe gilt, wenn die App im Flug in einem Luftraum startet. Nach einer Lücke im Empfang gilt es nicht.

### Welche Lufträume warnen

5. **Bis zur Warnung:** Klassen A bis D gleich welcher Art, Kontrollzonen, Flugbeschränkungs- und Sperrgebiete, TRA und TSA. **Bis Vorsicht:** TMZ, RMZ, Flugplatzverkehrszonen, Verkehrsinformationszonen, Gefahrengebiete, ADIZ. **Nur Hinweis:** Luftsport (Fallschirmsprung), Schutzgebiete, Überflugbeschränkungen, militärische Übungsgebiete und -strecken, dazu Arten und Klassen, die das Datenmodell nicht kennt. **Nie:** FIR, UIR, FIS- und ACC-Sektoren, Luftstraßen, Segelflug- und VFR-Sektoren und alle übrigen Lufträume der Klassen E bis G.
6. **„Aktiv nach NOTAM“, „auf Anfrage“ und „bei Bedarf“ begrenzen auf Vorsicht.** Im Export für DE betrifft das 31 Beschränkungsgebiete, die sonst bis zur Warnung kämen. Sie sind an den meisten Tagen nicht aktiv; eine rote Warnung, die meistens nicht stimmt, lehrt das Wegdrücken. Ob ein Gebiet aktiv ist, weiß der Kern erst mit den NOTAMs (M10).
7. **Betriebszeiten kennt das Datenmodell noch nicht.** Ein Beschränkungsgebiet „MON-FRI“ warnt auch am Sonntag. Das ist die vorsichtige Seite und bleibt so, bis die Zeiten im Modell sind. Befristungen mit Datum werden beachtet.

Für den Export vom 28.11.2026 heißt das: 343 der 764 Lufträume können bis zur Warnung kommen, 146 bis Vorsicht, 96 bis zum Hinweis, 179 warnen nie.

### Höhe

8. **Die Höhe ist die des Satellitenempfängers.** Luftraumgrenzen werden nach dem Höhenmesser geflogen. Beide weichen voneinander ab: um den Fehler des Empfängers und um die Temperatur (bei 15 Grad über Standard rund 6 % der Höhe über dem Platz). Eine barometrische Quelle gibt es in M7 nicht.
9. **Rot nur, wenn die Höhe nach allen Angaben im Luftraum liegt.** Liegt sie höchstens 200 ft darüber oder darunter (einstellbar bis 1000 ft), bleibt es bei Vorsicht, und die Warnung nennt den Abstand. Weiter weg gibt es keine Warnung. Das hält den häufigsten Fall still: 500 ft unter einem Luftraum C entlangfliegen. Wer 100 ft darunter fliegt, sieht Vorsicht und kann sie quittieren.
10. **Steig- und Sinkflug werden 30 Sekunden verlängert.** Die Rate stammt aus den Höhen der letzten 10 Sekunden; unter 200 ft/min gilt der Flug als waagerecht. Führt die verlängerte Höhe in den Luftraum, gilt Vorsicht; Rot kommt beim Durchstoßen der Grenze. Eine rote Warnung schon im Steigflug würde jedes Abfangen 100 ft unter einer Untergrenze treffen.
11. **Ohne Höhe vom Empfänger ist jeder seitlich getroffene Luftraum möglich,** aber höchstens Vorsicht.
12. **Ohne QNH gibt es keinen stillen Standardwert.** Grenzen als Flugfläche gelten dann für jedes QNH von 950 bis 1050 hPa: FL75 liegt irgendwo zwischen 5730 und 8490 ft. Liegt die Höhe bei jedem QNH im Luftraum oder klar daneben, ist die Antwort sicher; dazwischen bleibt es bei Vorsicht mit dem Hinweis „QNH nicht gesetzt“. Das Profil zeichnet Flugflächen ohne QNH mit 1013 hPa und sagt das dazu.
13. **Grenzen über Grund brauchen die Geländehöhe.** Die Warnung nimmt sie am Ort des Eintritts aus dem Geländepaket. Fehlt es, ist die Grenze nach oben offen, der Luftraum bleibt möglich und die Warnung sagt, was fehlt. Im Export betrifft das 26 der 31 RMZ (bis 1000 ft über Grund).

### Anzeige über die Zeit

14. **Hochgestuft wird sofort, heruntergestuft nach 10 Sekunden.** So lange muss die niedrigere Stufe ununterbrochen gelten. Pendelt der Kurs neben einer Grenze, bleibt die Warnung stehen, statt zu flackern; solange der Kurs gerade vorbeiführt, steht statt der Zeit „Kurs führt knapp vorbei“ da.
15. **Quittiert wird die gezeigte Stufe.** Eine quittierte Warnung bleibt als schmale Zeile sichtbar und ist still; mehrere quittierte stehen in der App zusammen in einer Zeile, damit sie die Karte nicht zudecken (Renes Probe am 30.11.2026). Steigt sie danach in eine höhere Stufe, meldet sie sich wieder: Wer einen Hinweis quittiert und weiterfliegt, bekommt die Warnung trotzdem. Eine quittierte Warnung der höchsten Stufe bleibt still, bis für den Luftraum 5 Minuten lang kein Anlass mehr bestand. Danach ist es eine neue Warnung.
16. **Der Ton kommt einmal, wenn eine nicht quittierte Warnung Rot erreicht,** für denselben Luftraum frühestens nach 60 Sekunden wieder.

### Planen

17. **Die geplante Flughöhe ist eine Höhe über dem Meer für die ganze Route.** Flugflächen als Eingabe und Höhen je Leg kommen später.
18. **Steig- und Sinkflug sind nicht geplant** (Flugzeugprofile kommen mit M9). Bis dahin gilt um Start- und Zielplatz jeder Luftraum als möglich, den ein Flug zwischen dem flachsten angenommenen Verlauf (200 ft je Seemeile) und einem beliebig steilen treffen kann. Beginnt oder endet die Route nicht an einem Flugplatz, ist das Flugzeug dort in Reiseflughöhe.
19. **Der Planer sortiert, er lässt nichts weg.** Lufträume über oder unter der Flughöhe stehen weiter in der Liste, mit dem Abstand, unter einer eigenen Überschrift.

### Gelände

20. **Gelände zählt in einem Streifen von 500 m links und rechts der Route,** abgetastet alle 100 m längs und quer. Die Geländedatei nennt je Zelle von rund 90 m die höchste Höhe.
21. **Zuschlag für zu niedrige Gipfel im Höhenmodell:** 30 % des Höhenunterschieds im Umkreis von 500 m, höchstens 200 m. Im Flachland ist das null. Mit der echten Geländedatei gerechnet: Brocken 130 ft, Wasserkuppe 190 ft, Feldberg 210 ft, Großglockner, Watzmann und Zugspitze 560 bis 660 ft. Gelände samt Zuschlag liegt damit am Großglockner 30 m über dem wahren Gipfel (das Modell allein 137 m darunter), am Watzmann 146 m, an der Zugspitze 177 m. Drei gemessene Gipfel sind wenig; der Zuschlag ist eine Vorsichtsmaßnahme und kein Beweis.
22. **Hinweis unter 500 ft Abstand** zwischen geplanter Flughöhe und Gelände samt Zuschlag (Mindesthöhe nach SERA.5005 f außerhalb von Städten).
23. **Hindernisse sind nicht enthalten.** Vier von fünf Hindernissen im Bestand haben keine Höhenangabe. Planer und Profil sagen ausdrücklich „ohne Hindernisse“.
24. **Eine Geländewarnung im Flug gibt es nicht.** Sie steht nicht im Umfang des MVP. Das Profil zeigt im Flug das Gelände voraus mit der eigenen Höhe und nennt den geringsten Abstand.

### Wen rufen

25. **Die Frequenz zur Warnung ist die, die die Quelle am Luftraum führt** (PHASE-007, aus M7b vorgezogen): die Hauptfrequenz, sonst die erste. Im Export für DE tragen 349 Lufträume eine, darunter alle TMZ und RMZ.
26. **Wo am Luftraum keine steht, kommt sie vom Flugplatz darin,** aber nur bei Kontrollzonen (Turm), RMZ und Flugplatzverkehrszonen (Info, sonst Turm). Die Regel steht an `ofd_core::alerting::contact_for`: Flugplätze, die seitlich im Luftraum liegen; die Ortskennung im Namen des Luftraums entscheidet, sonst eine gemeinsame Frequenz, sonst der Name; bleibt es mehrdeutig, gibt es keine Angabe. Für DE ergibt das den Turm für 54 Kontrollzonen und ATZ. Von den 97 Kontrollzonen, RMZ und ATZ haben damit 92 eine Angabe; ohne bleiben etwa Hamburg (zwei Flugplätze mit Turm) und Salzburg (Flughafen nicht im Bestand).
27. **Wofür eine Frequenz am Luftraum dient, sagt die Quelle nicht,** und bei 84 der 361 fehlt der Rufname. Die Anzeige nennt, was da ist, und erfindet nichts dazu.

## Folgen

- Die Datenbank der Navigationsdaten hat Schema 3 (Tabelle `airspace_frequency`). Schema 1 und 2 bleiben lesbar; ein Paket in Schema 3 braucht die neue App.
- `ofd-alerts` hängt jetzt von `ofd-navdata` ab (Art, Klasse und Befristung eines Luftraums), nicht mehr von `ofd-flight`. `LAYERS` erlaubte das schon.
- `NavStore::airspaces_along_where` rechnet die Schnitte nur für Lufträume, die warnen können. Ein Fix kostet damit rund 0,3 ms.
- Die App meldet Hintergrundortung und Ton im Hintergrund an (`UIBackgroundModes`), damit Warnungen bei gesperrtem Bildschirm laufen.
- Offen für später: barometrische Höhe aus dem Gerät oder einem Verkehrsempfänger (M8), Betriebszeiten der Lufträume, Aktivierung per NOTAM (M10), Steig- und Sinkflug aus dem Flugzeugprofil (M9), Hindernisse im Profil, Geländewarnung im Flug.
