# M7b Bereiche nach Flugphase: was gebaut ist und was am Bildschirm geprüft wurde

Stand: 30.11.2026

Abnahmekriterium laut Fahrplan: App in drei Bereichen (Planen, Fliegen, Nach dem Flug); Wechsel nach Fliegen beim Losrollen, heraus nur per Tipp; Zeile „Nächste Zone“ mit Rufname und Frequenz; simulierte Flüge mit Platzrunde und Touch-and-go ohne falschen Wechsel. Was sich rechnen lässt, ist mit Tests belegt (`docs/parity.md`, PHASE-001 bis PHASE-009); die Festlegungen dahinter stehen in [decisions/0007](decisions/0007-bereiche-nach-flugphase.md). Hier steht, was sich am Bildschirm zeigt und was offen ist.

## Die drei Bereiche

Oben links steht in jedem Bereich derselbe Umschalter. Er zeigt, wo die App ist, und wechselt von Hand.

| Bereich | Zeigt | Zeigt bewusst nicht |
| --- | --- | --- |
| Planen | Spalte „Route planen“ mit Suche, Route, Flughöhe, QNH, Angaben fürs Navlog, Navlog, Gelände, Lufträumen und „Flug starten“; Daten, Profil | Datenleiste, nächster Wegpunkt, nächste Zone, Direct-To, Nearest, die rote Meldung zur fehlenden Position |
| Fliegen | Datenleiste mit Flugzeit, nächster Wegpunkt, nächste Zone, Hinweise zur Position, Profil, Direct-To und Nearest; das Navlog zum Lesen | Suche, Route bearbeiten (auch das Gummiband auf der Karte), Angaben fürs Navlog, Daten und Einstellungen |
| Nach dem Flug | Flugzeit, Blockzeit, Strecke, Landungen und Uhrzeiten des beendeten Flugs; Daten | alles aus Planen und Fliegen |

Warnungen, „Was ist hier“, Flugplatzinfos, Tag oder Nacht und die Zeile mit Quelle und Stand der Daten gibt es überall. „Was ist hier“ bietet beim Planen „Zur Route“ an und im Flug Direct-To.

Was ein Bereich zeigt, entscheidet nicht die App: Die Tabelle steht im Kern (`Phase::content`), die App fragt sie in jedem Takt ab.

![Bereich Planen: Umschalter, Spalte mit Route und Eingaben, keine Datenleiste](img/m7b-planen.jpg)

## Wechsel

- **Von Hand** über den Umschalter, dazu „Flug starten“ am Ende der Spalte beim Planen.
- **Von selbst nach Fliegen,** sobald das Flugzeug rollt: schneller als 10 kt für 5 Sekunden und dabei vom Fleck gekommen. Die Spalte geht dabei zu, der Bildschirm „Daten“ auch.
- **Nie von selbst heraus.** Steht das Flugzeug nach einer Landung zwei Minuten, erscheint unten links ein großer Knopf „Flug beenden“. Erst der Tipp führt zu „Nach dem Flug“.
- **In Bewegung mit Rückfrage:** Wer im Rollen oder im Flug nach Planen oder „Nach dem Flug“ tippt, wird gefragt. Ob sich das Flugzeug bewegt, sagt der Kern.
- **Nach einem Neustart** ist die App wieder in dem Bereich, in dem sie war, im Flug mit den Zeiten des Flugs.

![Bereich Fliegen kurz nach dem Abheben: Datenleiste mit Flugzeit und die Zeile „Nächste Zone“](img/m7b-fliegen.jpg)

![Rückfrage beim Wechsel nach Planen in Bewegung](img/m7b-rueckfrage.jpg)

## Nächste Zone

Unter Datenleiste und nächstem Wegpunkt steht im Flug eine ruhige Zeile:

- **Voraus:** der nächste Luftraum auf dem Kurs über Grund, zehn Minuten weit, in dem etwas zu tun ist (Freigabe oder eine Auflage wie in TMZ und RMZ), mit der Zeit bis zum Eintritt in ganzen Minuten, Rufname und Frequenz. Mit den echten Daten: „RMZ EDAB in 2 min · BAUTZEN INFORMATION 120,605“.
- **Darin:** Liegt nichts voraus, der Luftraum, in dem das Flugzeug ist („In RMZ EDAZ“), oder an dem es in der Höhe knapp vorbeifliegt („Knapp unter Luftraum C FRANKFURT“).
- **Sonst FIS:** die Frequenz des Sektors, etwa „FIS LANGEN · LANGEN INFORMATION 132,650“.
- **Fehlt die Frequenz in den Daten, steht das da.** Vor dem Luftraum C über Frankfurt und vor der Kontrollzone Hamburg (zwei Flugplätze mit Turm) nennt die Zeile keine.
- **Wird es eng, übernimmt das Warnbanner.** Solange es denselben Luftraum unquittiert zeigt, steht die Zeile nicht da; nach dem Quittieren nennt sie Luftraum und Frequenz wieder.

Die Höhe zählt wie bei den Warnungen. Verglichen wird die Höhe im Augenblick; einen Steigflug, der erst später in einen Luftraum führt, sieht die Zeile nicht. Der geplanten Route folgt sie nicht, sondern dem Kurs über Grund.

## Abheben, Aufsetzen und die Zeiten des Flugs

Der Kern erkennt Abheben und Aufsetzen getrennt vom Bereich und führt Blockzeit, Flugzeit und Strecke mit, auch wenn die App gerade im Bereich Planen steht.

- **Mit Geländepaket und Höhe vom Empfänger** entscheidet die Höhe über Grund. Ein Touch-and-go ist eine Landung und ein neues Abheben.
- **Ohne Geländepaket** entscheidet nur die Geschwindigkeit. Ein Touch-and-go ist dann nicht zu erkennen, und ein Auto auf der Landstraße gilt als Flugzeug.
- **Alles ist gerechnet und nicht gemessen,** und so steht es da.

![Zwei Minuten nach dem Stillstand bietet die App „Flug beenden“ an](img/m7b-flug-beenden.jpg)

![Bereich Nach dem Flug: Zeiten und Strecke der simulierten Platzrunden](img/m7b-nach-dem-flug.jpg)

## Ausprobieren ohne zu fliegen

Im Bildschirm „Daten“ gibt es neben der bisherigen Simulation den Knopf „Ganzen Flug simulieren“. Er beginnt im Stand am ersten Wegpunkt der Route, rollt, hebt ab, fliegt die Route, landet und stellt ab. Ohne Route sind es zwei Platzrunden in Schönhagen mit Touch-and-go, rund 14 Minuten. Die App verhält sich dabei wie im echten Flug: Sie wechselt beim Losrollen nach Fliegen, zeigt die nächste Zone und bietet zwei Minuten nach dem Stillstand „Flug beenden“ an.

Dasselbe ohne iPad:

```
ofd fly --data <paket> --terrain <geländepaket>
ofd fly --data <paket> --terrain <geländepaket> --altitude 3500 EDAZ EDDC
```

Mit den veröffentlichten Paketen `navdata-de-2026-11-28.3` und `gelaende-de-2026-11-29.1`:

```
Simulierte Platzrunden in Schönhagen (EDAZ) mit Touch-and-go
  00:00  Bereich   Planen
  00:00  Zone      In RMZ EDAZ · SCHOENHAGEN INFORMATION 131,155
  00:19  Bereich   Fliegen
  00:39  Abheben   erkannt
  06:32  Aufsetzen erkannt
  06:55  Abheben   erkannt
  12:48  Aufsetzen erkannt
  16:24  Angebot   Flug beenden
  16:24  Bereich   Nach dem Flug

Flug beendet (Simulation)
  Blockzeit  14:09
  Flugzeit   12:04
  Landungen  2
  Strecke    14,3 NM in der Luft, 15,0 NM in Bewegung
  Gerechnet aus den Positionen, nicht gemessen.
```

Dazwischen stehen die Zeilen zur nächsten Zone und die Warnungen: Die simulierte Platzrunde fliegt im Abflug auf die Kontrollzone Berlin zu und dreht vorher ab; Hinweis und Vorsicht kommen und gehen.

## Was im Simulator geprüft ist

Mit den fünf veröffentlichten Paketen auf einem simulierten iPad Pro 11 Zoll, im Hochformat:

- Die App beginnt im Bereich Planen mit offener Spalte; keine Datenleiste, kein Nearest, keine rote Meldung, obwohl der Simulator keine Position liefert.
- „Ganzen Flug simulieren“: Das Flugzeug steht zehn Sekunden in Schönhagen; in den Bereichen ohne Datenleiste steht „SIMULATION“ neben dem Umschalter. Beim Losrollen wechselt die App nach Fliegen.
- Im Flug: Datenleiste mit Flugzeit, „NÄCHSTE ZONE CTR BERLIN in 3 min · RUFEN TOWER-SOUTH 118,805“, darunter die quittierte RMZ.
- Tipp auf „Planen“ im Flug: Rückfrage „Das Flugzeug bewegt sich“; „Abbrechen“ lässt alles, wie es ist.
- „Navlog“ im Flug öffnet die Spalte ohne Suche und ohne Eingaben.
- Tipp auf das QNH in der Datenleiste: Eingabe, 1018 gesetzt, steht in der Leiste.
- Nach der zweiten Landung: „Flug beenden“ erscheint zwei Minuten nach dem Stillstand; der Tipp führt zu „Nach dem Flug“ mit Flugzeit 0:12 h, Blockzeit 0:14 h, 14,3 NM und zwei Landungen, wie `ofd fly` sie nennt.
- Ein kurzer Flug mit Route (4,5 km von Schönhagen auf die Kontrollzone Berlin zu): Der nächste Wegpunkt steht unter der Datenleiste; sobald das Warnbanner den Hinweis zur Kontrollzone zeigt, steht die Zeile „Nächste Zone“ nicht mehr da; nach der Landung nennt sie „In RMZ EDAZ“.

## Was offen ist

- **UX-Aufräumen:** Rene hat den simulierten Flug am 30.11.2026 ausprobiert. Die Funktionen findet er gut; im Flug liegen ihm aber zu viele Elemente auf der Karte (Umschalter, Datenleiste, nächster Wegpunkt, nächste Zone, Warnungen, Knöpfe, Profil, Quellenzeile), und die Karte selbst kommt zu kurz. Das Aufräumen ist für später vorgemerkt, siehe `STATUS.md`.
- **Probe in Bewegung:** Das Losrollen im Auto oder im Flugzeug, Abheben und Aufsetzen im echten Flug. Die Schwellen sind Startwerte.
- **Querformat und schmale Breite:** Im Hochformat neben der offenen Spalte wird es für Datenleiste und Warnbanner eng; die Datenleiste lässt dort die Flugzeit weg. Die Bedienung wird nach der ersten Phase verfeinert.
- **Die Zeile folgt dem Kurs, nicht der Route.** Ob sie mit Route der Route folgen soll, ist eine Frage an Rene.
- **Kurz vor dem Ziel** auf den Zielplatz zu wechseln (Frequenz, Pisten, Platzhöhe), ist nicht gebaut. Das passt zu M7c, wo der Flug Start und Ziel kennt.
- **Frequenzen** hat noch niemand gegen das Luftfahrthandbuch gehalten.
- **Track, Logbuch und Export** füllen „Nach dem Flug“ mit M11 und M12.
