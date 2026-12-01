# 0008 Flug und Flugzeug: Festlegungen

Stand: 1.12.2026 · Status: vorgeschlagen mit dem Pull Request zu M7c, zur Durchsicht durch Rene

## Kontext

M7c bringt das Flugzeugprofil in seiner ersten Stufe, den Flug als eigenes Ding im Kern, das Urteil zum Kraftstoff, Abflugzeit und Tageslicht, die Frequenzen in Flugreihenfolge, die Liste „Bereit zum Flug“ und den Zielplatz in der Zeile „Nächste Zone“. Die Regeln stehen im Implementierungsplan unter „Flug und Flugzeug“; Rene hat sie am 30.11.2026 beschlossen. Beim Bauen blieben Fragen, die der Plan offen lässt. Diese Datei hält die Antworten fest, damit sie bei der Durchsicht auffallen.

Zwei Fragen aus M7b hat Rene am 30.11.2026 nicht anders beantwortet; es gilt der Stand von [0007](0007-bereiche-nach-flugphase.md): Die Zeile „Nächste Zone“ folgt dem Kurs über Grund und nicht der Route, und die Route lässt sich im Flug nicht bearbeiten. Den Blick entlang der Route liefert jetzt die Liste der Frequenzen.

## Entscheidungen

### Flugzeug

1. **Außer dem Namen ist jede Angabe freiwillig.** Reisegeschwindigkeit, Verbrauch, Tankinhalt, Art und Kennzeichen können fehlen. Was fehlt, fehlt, und der Kern rechnet dann nicht, wofür er es bräuchte: ohne Reisegeschwindigkeit kein Navlog, ohne Verbrauch kein Kraftstoff, ohne Tankinhalt keine Vorgabe „voll“. So lassen sich die Eingaben von vor M7c übernehmen, ohne etwas dazuzuerfinden (ACFT-004), und ein Profil lässt sich nach und nach füllen.
2. **Der Kern liefert keine Zahlen mit.** Eine Liste von Mustern gibt es nicht. Die vier Profile in `fixtures/aircraft/profiles-vorschlag.json` sind Testdaten und nicht in der App.
3. **Grenzen für brauchbare Werte:** Reisegeschwindigkeit 20 bis 500 kt, Verbrauch 0,1 bis 2000 l/h, Tankinhalt über null bis 20 000 l, Reserve bis 10 Stunden, Name bis 60 Zeichen, Kennzeichen bis 12. Außerhalb lehnt der Kern mit Grund ab.
4. **Kraftstoff in Litern,** wie seit M6. Gallonen und Kilogramm kennt das Profil nicht.
5. **Die Einheit der Geschwindigkeit ist eine Eigenschaft des Flugzeugs** (kt oder km/h). Sie bestimmt, was die Anzeige zu diesem Flugzeug schreibt: Reisegeschwindigkeit, Geschwindigkeit über Grund im Navlog und in der Datenleiste. Der Wind bleibt in Knoten, wie in METAR und Windvorhersage. Gerechnet wird immer mit `ofd_units::Speed`.
6. **Eine Kopie eines Flugzeugs hat kein Kennzeichen:** Zwei Flugzeuge tragen nicht dasselbe.
7. **Ein gelöschtes Flugzeug fehlt den Flügen, die es benutzt haben.** Sie haben dann keines und kein Navlog; erfunden wird keines.
8. **Angelegt ist nicht gewählt.** Ein neuer Flug nimmt das zuletzt *gewählte* Flugzeug. Die App wählt ein Flugzeug gleich, wenn es aus der Auswahl heraus angelegt wird.

### Flug

9. **Es gibt immer genau einen offenen Flug.** An ihm arbeiten die Commands der Route und des Planens. Der Kern beginnt mit einem leeren Flug.
10. **Zum Flug gehören** Flugzeug, Route, geplante Höhe, Abflugzeit, Kraftstoff an Bord, dazu der Wind und eine eigene Reserve, wenn sie von der Vorgabe des Flugzeugs abweicht. Das QNH gehört nicht dazu: Es gilt für die Sitzung, wie bisher.
11. **„Noch einmal fliegen“ und „Rückflug“ legen eine Kopie an.** Flugzeug, Route, Höhe und Reserve kommen mit. Abflugzeit, Kraftstoff an Bord und Wind gehören zum Tag und bleiben leer.
12. **Der Flug heißt nach seiner Route,** erster und letzter Wegpunkt („EDAZ → EDDC“). Einen eigenen Namen hat er nicht.
13. **Die Abflugzeit bestimmt den Tag, für den geplant wird.** Die Missweisung im Navlog gilt für ihr Datum, ohne Abflugzeit für den Tag der letzten Angabe.
14. **Gesichert wird alles in einem Text,** den die App ablegt (`flights.restore`). Ein Stand, der sich nicht vollständig lesen lässt, wird ganz abgelehnt: Ein halbes Flugzeug wäre ein anderes Flugzeug. Die App hebt einen unlesbaren Stand auf, statt ihn zu überschreiben.
15. **Fehlen beim Start die Navigationsdaten, wartet die Route des offenen Flugs** und geht beim Sichern nicht verloren. Sobald Daten da sind, wird sie wie bei `route.restore` hergestellt (PLN-004).
16. **Der Command `plan.parameters` entfällt.** Geschwindigkeit, Verbrauch und Reserve kommen aus dem Flugzeug, der Wind über `flight.wind`. Das Programm `ofd` legt aus `--tas`, `--burn`, `--tank` und `--reserve` ein Flugzeug an und wählt es.
17. **Übernahme der alten Eingaben** (`flights.adopt-legacy`): Aus Geschwindigkeit, Verbrauch und Reserve wird das Flugzeug „Mein Flugzeug“, aus Route, Wind und Flughöhe der erste Flug. War nur eine Route gesichert und die Reserve stand auf ihrer Vorgabe von 30 Minuten, entsteht kein Flugzeug. Das wirkt nur einmal, solange noch nichts angelegt ist.
18. **Ein geflogener Flug behält seine Zeiten.** Mit „Flug beenden“ hält der Kern Flugzeit, Blockzeit und Landungen am offenen Flug fest. Ein simulierter Flug wird nicht festgehalten.

### Kraftstoff

19. **Drei Ergebnisse:** Es reicht (Rest bei der Landung mindestens die Reserve), es reicht nur mit Griff in die Reserve, es reicht nicht. Genau Route plus Reserve an Bord reicht.
20. **Gerechnet wird mit dem Verbrauch im Reiseflug über die Flugzeit des Navlogs.** Rollen, Steigflug und Ausweichplatz sind nicht enthalten, und so steht es da.
21. **Ohne Angabe gilt der volle Tank, und das steht da.** In der Liste „Bereit zum Flug“ ist das ein Hinweis und kein „in Ordnung“: Niemand hat geprüft, was an Bord ist.
22. **Mehr an Bord, als der Tank fasst, lehnt der Kern ab.** Wechselt der Pilot danach auf ein Flugzeug mit kleinerem Tank, bleibt die Angabe stehen; das Urteil sagt dann, dass sie nicht passt, und rechnet nicht damit.
23. **Im Flug nur mit einer Angabe des Piloten.** Die Uhrzeiten „Reserve ab“ und „leer“ stehen ab dem ersten Abheben da und nur, wenn der Pilot angegeben hat, was an Bord ist. Eine Uhrzeit aus einem angenommenen vollen Tank stünde im Flug fester da, als sie ist.
24. **Gezählt wird ab dem ersten Abheben,** mit dem Verbrauch im Reiseflug. Was beim Rollen verbraucht wurde, fehlt; die Zeiten sind eher zu spät als zu früh. Sie sind als gerechnet bezeichnet. Es zählt die Tankuhr.

### Tageslicht

25. **Der Sonnenstand liegt in `ofd-geo`** (`sun_day`, `daylight`), weil er Geometrie ist und die Durchsicht eines Maintainers braucht. Gerechnet wird nach Meeus in der Fassung des Sonnenrechners der NOAA.
26. **Sonnenuntergang:** Mittelpunkt der Sonne 0,833° unter dem Horizont (Brechung und Halbmesser). **Bürgerliche Dämmerung:** 6° unter dem Horizont. Die Höhe des Ortes, Berge am Horizont und das Wetter gehen nicht ein.
27. **Ankunft ist Abflugzeit plus Flugzeit des Navlogs.** Liegt sie nach Sonnenuntergang am Ziel, ist das ein Hinweis; nach dem Ende der Dämmerung nennt der Hinweis die Nacht. Auch ein Abflug vor Sonnenaufgang oder nach Sonnenuntergang am Startplatz fällt auf.
28. **Ob ein Zeitpunkt bei Tag liegt, entscheidet die Höhe der Sonne in diesem Augenblick,** nicht der Vergleich zweier Uhrzeiten. So stimmt es auch über Mitternacht.
29. **Uhrzeiten in Sätzen stehen als Ortszeit mit der Weltzeit dahinter,** wenn die Oberfläche ihre Ortszeit nennt („16:02 (15:02 UTC)“), sonst in UTC. Die Ortszeit ist die des Geräts, nicht die des Zielplatzes.

### Frequenzen in Flugreihenfolge

30. **In der Liste stehen** der Startplatz, die FIS-Sektoren entlang der Route, jeder Luftraum, in dem etwas zu tun ist (dieselben wie in der Zeile „Nächste Zone“: wo die Warnungen bis Vorsicht oder Warnung gehen), und der Zielplatz.
31. **Mit geplanter Flughöhe fehlt, was der Flug nach PLN-005 klar über- oder unterfliegt.** Was möglich oder nicht sicher zu sagen ist, bleibt stehen. Ohne Flughöhe stehen alle da.
32. **Geordnet nach der Strecke bis zum ersten Eintritt.** Ein Luftraum, den die Route zweimal kreuzt, steht einmal da.
33. **An einem Flugplatz gilt der Turm, sonst die Flugplatzinformation** („Info“, „Radio“), jeweils die Hauptfrequenz vor den übrigen. Rollkontrolle, Vorfeld und ATIS stehen in den Flugplatzinfos.
34. **Für Lufträume gilt die Regel der Warnung** ([0006](0006-luftraumwarnungen.md), Punkte 25 bis 27). Fehlt eine Frequenz in den Daten, steht die Zeile da und sagt das.

### Zeile zeigt Ort auf der Karte

35. **Der Kern liefert den Kartenausschnitt und zeichnet die Hervorhebung** ins Overlay der Karte: die Fläche eines Luftraums, die Linie eines Legs, einen Ring um einen Punkt. Die Oberfläche bewegt nur die Kamera.
36. **Die Hervorhebung bleibt,** bis eine andere Zeile gewählt, dieselbe noch einmal angetippt, die Karte angetippt oder ein anderer Flug geöffnet wird. Ein kleines Feld auf der Karte nennt, was hervorgehoben ist, und nimmt es zurück.
37. **Die Karte springt zum Ort,** sie gleitet nicht: Mit dem Tipp ändert sich die Anzeige, und eine Fahrt der Kamera bliebe dabei nach dem ersten Stück stehen.

### Bereit zum Flug

38. **Fünf Zeilen in fester Reihenfolge:** Daten aktuell, Abstand zum Gelände, Lufträume mit Freigabe oder Auflage, Kraftstoff, Tageslicht. Vier Zustände: in Ordnung, Hinweis, Problem, nicht geprüft. Ein Gesamturteil gibt es nicht.
39. **Was sich nicht prüfen lässt, ist „nicht geprüft“:** keine Route, kein Geländepaket, keine Flughöhe, kein Flugzeug, keine Abflugzeit.
40. **Daten:** Problem ohne Navigationsdaten oder mit einem abgelehnten Paket; Hinweis, wenn die Daten älter sind als ein AIRAC-Zyklus oder ein Hinweis zu den Paketen besteht. Die Basiskarte prüft die Zeile nicht.
41. **Gelände:** Problem unter dem Mindestabstand von 500 ft (PRF-003); Hinweis, wenn für einen Teil der Route Geländedaten fehlen. Hindernisse sind nie berücksichtigt, und das steht in jeder Fassung der Zeile.
42. **Lufträume:** Jeder Luftraum mit Freigabe oder Auflage in der geplanten Höhe ist ein Hinweis, mit Frequenz. Ob er aktiv ist und ob es eine Freigabe gibt, weiß die App nicht.

### Zielplatz in der Zeile „Nächste Zone“

43. **Näher als zehn Seemeilen am Zielplatz wechselt die Zeile auf ihn,** wenn der letzte Wegpunkt der Route ein Flugplatz ist und das Flugzeug zu ihm unterwegs ist (er ist der nächste Wegpunkt). Sie nennt Frequenz, Pisten und Platzhöhe.
44. **Ein Luftraum voraus, in dem etwas zu tun ist, geht vor.** Vor der Kontrollzone oder RMZ des Zielplatzes steht diese da, darin der Platz.
45. **Zehn Seemeilen sind ein Startwert,** bei 100 kt sechs Minuten.
46. **Die Zeit bis zum Zielplatz ist gerundet,** nicht abgerundet wie vor einem Luftraum ([0007](0007-bereiche-nach-flugphase.md)): Dieselbe Zeit steht in der Zeile zum Ziel direkt darüber, und zwei verschiedene Zahlen für dasselbe Ziel wären eine Frage zu viel im Anflug.

## Was bewusst nicht dabei ist

- Steig- und Sinkflug im Navlog, Masse und Schwerpunkt, Checklisten, die Schwelle für Abheben und Aufsetzen aus dem Profil (M9).
- Kraftstoff in Kilogramm oder Gallonen, Kraftstoffsorte, Verbrauch beim Rollen und im Steigflug.
- Ein Ausweichplatz im Urteil zum Kraftstoff.
- Die Ortszeit des Zielplatzes, wenn sie von der des Geräts abweicht.
- Eine Hervorhebung, die von selbst verschwindet, wenn ihr Wegpunkt aus der Route entfernt wird.
- Die Route im Flug bearbeiten, und die Zeile „Nächste Zone“ entlang der Route (siehe oben).

## Folgen

- `ofd-flight` hat zwei neue Module: `aircraft` (Profil, Einheit der Geschwindigkeit) und `fuelplan` (Urteil). `ofd-geo` hat `sun`; das ist die einzige Änderung an einer Crate mit Review-Pflicht. `ofd-units` und `ofd-alerts` sind unverändert.
- `ofd-core` hat `flights`, `daylight`, `frequencies`, `focus` und `briefing`. 21 neue Commands, einer entfällt (`plan.parameters`).
- Das Programm `ofd` hat den Befehl `brief`; `ofd plan` kennt `--unit`, `--tank`, `--fuel` und `--departure`.
- Die App sichert Flugzeuge und Flüge unter einem neuen Schlüssel. Die alten Einstellungen bleiben liegen und werden nicht mehr gelesen, sobald der neue Stand besteht.
- Offen für später: die Prüfung der vier Testprofile gegen die Flughandbücher, die Probe auf dem iPad, der Abgleich der Frequenzen mit dem Luftfahrthandbuch.
