# Status

Stand: 28.12.2026

Diese Datei ist der Einstieg für jede Session. Am Ende einer Session aktualisieren: erledigt, in Arbeit, nächster Schritt.

**Umfang Phase 1 erweitert (28.11.2026):** Die Planungsfunktionen aus Phase 2 gehören jetzt zum MVP: NOTAMs, aktive Sperrgebiete, Masse und Schwerpunkt, Leistungsprofile, Höhenwind, VFR-Flugplan, eigene Checklisten, mehrere Etappen und Logbuch. Neue Meilensteine M9 bis M11, die Beta ist jetzt M12. Der Web-Planer wandert nach Phase 4, Phase 2 sind nur noch weitere Länder und Android. Die Grafik `OpenFlightDeck - Roadmap.png` zeigt noch den alten Stand.

**Bereiche nach Flugphase (29.11.2026):** Rene hat entschieden, die App in drei Bereiche zu gliedern: Planen, Fliegen, Nach dem Flug. Jeder zeigt nur, was in dieser Phase gebraucht wird; nach Fliegen wechselt die App beim Losrollen von selbst, heraus nur per Tipp. Gebaut wird das als neuer Meilenstein M7b direkt nach M7 und vor M8. Die Regeln stehen im Implementierungsplan unter „iPad-App“, die Zeilen PHASE-001 bis PHASE-009 in `parity.md`. Der Vorschlag mit Skizzen: <https://claude.ai/artifact/1pVei4y6XVEHLYPnPhc7ni>. Gebaut am 30.11.2026, siehe unten.

**Flug und Flugzeug (30.11.2026):** Rene will Reisegeschwindigkeit und Verbrauch nicht mehr je Flug eintippen, sondern ein benanntes Flugzeug auswählen. Er hat entschieden, das als neuen Meilenstein M7c direkt nach M7b und vor M8 zu bauen. M7c bringt das Flugzeugprofil in seiner ersten Stufe, den Flug als eigenes Ding im Kern (Flugzeug, Route, Höhe, Abflugzeit, Kraftstoff an Bord), ein Urteil zum Kraftstoff, Abflugzeit mit Tageslicht, die Liste „Bereit zum Flug“, die Frequenzen in Flugreihenfolge und den Tipp auf eine Zeile, der den Ort auf der Karte zeigt. Steigleistung, Masse und Schwerpunkt und Checklisten bleiben in M9. Die Regeln stehen im Implementierungsplan unter „Flug und Flugzeug“, die Zeilen in `parity.md` unter M7c (ACFT-001, ACFT-003 bis 005, PLN-006 bis 009, FUEL-001 und 002, BRF-001). Der Vorschlag mit allen Ideen: <https://claude.ai/artifact/TnbRdvkGF6hKTBd1FeEM1o>. Gebaut am 1.12.2026, siehe unten.

**Bedienung nach Entwurf C3 (27.12.2026):** Rene hat am 5.12.2026 entschieden, die Bedienung vor der Beta aufzuräumen, und zuerst Entwürfe verlangt. Am 27.12.2026 hat er die dritte Runde freigegeben („Das kannst du gern erst mal alles so umbauen“) und darum gebeten, die ganze App deutlich nutzerfreundlicher zu machen. Was gilt und in welcher Reihenfolge gebaut wird, steht in [bedienung-c3.md](bedienung-c3.md), die Zeilen UX-001 bis UX-041 in `parity.md`. Die Wortwahl hat er noch nicht eigens bestätigt.

**Zweite Runde vom iPad (28.12.2026, im Pull Request, nicht in `main`, nicht auf dem iPad; im Kern, in der App und im Simulator fertig):** Rene hat den Stand `52b72ed` gesehen und drei Dinge zurückgemeldet. (1) Der Knopf „Voll getankt“ ist wieder aus der App entfernt, Command und Brücke bleiben (FUEL-004). (2) Die Meldung „Luftfahrtdaten sind n Tage alt“ steht nur noch da, wenn die Karte zu sehen ist; die Zeile der Quellen nennt Stand und Alter weiter auf jeder Seite, das Briefing in seiner Zeile „Daten“ (UX-043). (3) Die App öffnet mit der Karte, in jedem Bereich; fünf bestehende Tests nannten die Seite als Beginn und sind angepasst (UX-044). Dabei gefunden und behoben: Wechselt die App in den Bereich Flug, folgt die Karte wieder dem Flugzeug; vorher blieb sie stehen, wenn der Pilot sie in der Planung verschoben hatte (UX-045). Dazu Renes Regel: Jede Änderung muss in das Konzept der Bedienung passen ([bedienung-c3.md](bedienung-c3.md), Regel 7; `AGENTS.md`). Einzelheiten: [bedienung-c3.md](bedienung-c3.md), „Zweite Runde vom iPad“. Das App-Icon bekommt einen eigenen Thread. Rene will am 28.12.2026 morgens mergen.

**Rückmeldungen vom iPad (27.12.2026 abends):** Rene hat den Umbau am 27.12.2026 abends zum ersten Mal auf dem iPad gesehen (Stand `e9aa410`, alle sechs Schritte). Seine Rückmeldungen und was daraus wird: Flugplan (FPL-002) und „Voll getankt“ (FUEL-004) sind **in `main` seit dem 27.12.2026** (Pull Request 40, von Rene am selben Abend zum Mergen freigegeben), die Luftraumwarnung am Boden (ALR-011, ALR-012) und „Eine Meldung verschiebt keine Seite“ (UX-042) **seit dem 28.12.2026** (Pull Request 42, von Rene freigegeben, damit auch die Änderung in `ofd-alerts`). **Auf dem iPad installiert am 28.12.2026** (Stand `52b72ed`, über die vorhandene App). Den Knopf „Voll getankt“ hat Rene dort gesehen und wieder entfernen lassen; das liegt im nächsten Pull Request und ist nicht in `main`.

- **Flugplan: „fehlt“ sagt nicht, was fehlt, und führt nirgendhin (FPL-002).** Gebaut im Kern und an der Brücke: Jedes Feld des Formulars nennt, welche Angaben ihm fehlen (in Feld 19 können es mehrere sein); zu jeder Lücke nennt der Kern, was genau fehlt und wo es eingetragen wird (`ofd_core::flightplan::FplGapNote`, `FplTarget`). Der Command `flightplan.resolve` führt hin: Eine Eingabe auf der Seite „Flugplan“ bleibt auf der Seite, eine in der Planung schließt die Seite und zeigt den Schritt (die Planung bietet dann „Zurück zum Flugplan“ an), eine beim Flugzeug legt dessen Angaben über die Seite. Die App dazu ist **gebaut und im Simulator gesehen (27.12.2026), auf dem iPad noch nicht**: Auf der Seite „Flugplan“ sind die Warnzeilen und jede Angabe am Feld („fehlt: Kraftstoff an Bord“) antippbar und nennen klein den Ort; ein Tipp rollt zur Eingabe und setzt die Schreibmarke hinein, oder er führt in die Planung oder zu „Flugzeug ändern“. In der Planung steht dann unten „Zurück zum Flugplan“. Eine fertige Eingabe auf der Seite schließt die Lücke sofort (Eingabetaste oder Tastatur zu). Beim Ansehen im Kern nachgezogen: Der Weg zurück übersteht die Liste der Flugzeuge und „Flugzeug ändern“ (`fpl_002_the_way_back_survives_choosing_the_aircraft`). Bilder und was auffiel: [bedienung-c3.md](bedienung-c3.md), letzter Abschnitt.
- **„Höchstflugdauer fehlt, weil der Kraftstoff an Bord oder der Verbrauch fehlt“ war irreführend:** Bei Rene war der Verbrauch eingetragen, es fehlte nur „Kraftstoff an Bord“ für diesen Flug. Die Meldung nennt jetzt den wirklichen Grund (kein Flugzeug gewählt, Verbrauch fehlt beim Flugzeug, kein Navlog, Kraftstoff an Bord nicht angegeben). Die Regel bleibt: Einen vollen Tank nimmt die App für den Flugplan nicht an ([decisions/0012](decisions/0012-hoehenwind-etappen-flugplan-logbuch.md), Punkt 16).
- **„Voll getankt“ (FUEL-004), von Rene am 27.12.2026 gewünscht:** Der Command `flight.fuel-full` macht den ausfliegbaren Tankinhalt des Flugzeugs zur Angabe des Piloten; das Angebot mit der Menge (`Voll getankt (150 l)`) nennt der Kern. **Den Knopf in der App hat Rene am 28.12.2026 auf dem iPad gesehen und wieder entfernen lassen:** Als einzelner Knopf in einer eigenen Zeile unter „Kraftstoff an Bord“ passte er nicht zur Seite. Der Command und die Brücke bleiben, die App ruft sie nicht auf; die Menge trägt der Pilot im Feld ein. Dazu Renes Regel vom selben Tag: Jede Änderung und jede neue Funktion muss in das Konzept der Bedienung passen, so wie es gebaut ist ([bedienung-c3.md](bedienung-c3.md), Regel 7; `AGENTS.md`).
- **Dabei gefunden und behoben:** Bei einem Flug mit Zwischenlandung bekam der Flugplan der zweiten Etappe eine Höchstflugdauer, auch wenn sie aus einem nur angenommenen vollen Tank der ersten gerechnet war. Jetzt gilt sie nur, wenn der Kraftstoff auf eine Angabe des Piloten zurückgeht (zum Abflug oder für den Platz davor). Regressionstest `fpl_001_no_endurance_from_an_assumed_tank_on_later_stages`, ohne die Behebung rot.
- **Offen, nicht angefasst:** Die Höchstflugdauer im Flugplan wird wie jede Dauer auf die volle Minute **auf**gerundet (150 l bei 28 l/h ergeben 0522 statt 0521). Für die Flugzeit ist Aufrunden vorsichtig, für die Höchstflugdauer nicht. Abrunden wäre eine Zeile; das ändert, was im Flugplan steht, und wartet auf Renes Wort.
- **Aus dem Ansehen im Simulator:** Ohne gewähltes Flugzeug standen auf der Seite „Flugplan“ fünf Warnzeilen mit demselben Grund. Jetzt steht eine da: Lücken mit demselben Grund und demselben Ort der Eingabe fasst der Kern zusammen (`StageFlightPlan::warnings`, Test `fpl_002_one_cause_is_one_warning`), gesehen im Simulator im Querformat bei Tag. **Offen:** Solange die Tastatur offen ist, verdeckt sie in der Planung die untere Reihe mit „Zurück zum Flugplan“ (wie bei allen Eingaben der Planung). Fehlt die Reisegeschwindigkeit und der Kraftstoff an Bord, nennt die Seite zuerst nur die Reisegeschwindigkeit; die Zeile zum Kraftstoff erscheint danach.
- **Meldung zur ED-R flackert am Boden in der Planung und schiebt die Seite hin und her:** Ursache gefunden und im Kern behoben, die App ist nachgezogen. Im Stand nennt die Ortung für einzelne Fixe ein paar Knoten; die Luftraumwarnung hielt das Flugzeug dann eine Sekunde lang für rollend und zeigte den Luftraum am Ort als bekannt. Jetzt gilt: Aus dem Stand beginnt die Vorausschau unter 15 kt erst nach 3 Sekunden Bewegung (ALR-011, **Änderung in `ofd-alerts`, braucht Renes Durchsicht**), und in Planung und Nachbereitung ruht die Luftraumwarnung, bis das Flugzeug rollt oder fliegt (ALR-012, von Rene so gewünscht; ändert [decisions/0007](decisions/0007-bereiche-nach-flugphase.md), Punkt 3). Rollt oder fliegt es, warnt die App in jedem Bereich wie bisher (PHASE-005, Test unverändert). Beide Tests waren ohne die Behebung rot. Am Gerät gemessen sind die Ausreißer nicht. Dazu in der App: Kommt oder geht eine Meldung, bleibt der Inhalt einer Seite, wo er ist (UX-042); der Platz der Meldungen steht fest, wenn die Seite erscheint, was später kommt, schwebt über dem Inhalt. Gesehen im Simulator, nicht auf dem iPad. **Offen:** Eine schwebende Meldung verdeckt Inhalt, in der Planung im Querformat die Reserve; ob das so bleiben kann, zeigt das iPad ([bedienung-c3.md](bedienung-c3.md), „Was an den Seiten noch auffällt“).

**Navigationsdaten sind veraltet, neue gibt es noch nicht (27.12.2026):** Die Pakete `navdata-de-2026-11-28.3` und `luftfahrtlayer-de-2026-11-28.3` sind seit dem 27.12.2026 älter als 28 Tage; die App sagt das auf der Karte, und Rene hat es auf dem iPad gesehen. Der Export von openAIP vom 27.12.2026 ist geladen, aber **es ist kein Paket gebaut und nichts veröffentlicht:** Er enthält 5869 statt 29 834 Hindernisse. Es fehlen quer durch Deutschland Windräder und Masten, auch der Berliner Fernsehturm; alle Formate des Exports zeigen dieselbe Zahl, und alle verbliebenen Hindernisse tragen den Stand eines Imports vom 1.12.2026. Das sieht nach einem unvollständigen Import bei openAIP aus. Rene hat am 27.12.2026 entschieden zu warten und im neuen Jahr neu hinzusehen. Der Rest des Exports ist unauffällig: 7 neue Lufträume (Sektoren Borghorst, Greven, Lübeck, Rastatt, Zuerich A und B, Ingolstadt Dropping Area), 2 entfallene (EDR Hohn, EDR Laage), geänderte Pisten oder Frequenzen an 75 Flugplätzen, Funknavigation und Meldepunkte unverändert.

Die Pipeline hätte den Export ohne Einwand zu einem Paket gemacht. Seit dem 27.12.2026 vergleicht der Paketbau den Bestand mit dem Paket davor und stoppt, wenn mehr als ein Zehntel einer Objektart fehlt (NAV-016, `--previous` ist Pflicht); mit dem echten Export stoppt er. Der Stand liegt im Pull Request „Paketbau vergleicht mit dem Paket davor“ (Branch `claude/project-thread-bwhsqq`) und ist **nicht in `main`**; über das Mergen entscheidet Rene. `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. Wie neue Daten geholt und gebaut werden, steht in `pipeline/README.md`.

Offen dazu, für Rene:

- **Nach dem 1.1.2027 neu hinsehen:** Export laden, bauen (der Vergleich sagt, ob die Hindernisse wieder da sind), Luftfahrtlayer dazu, veröffentlichen auf sein Wort, auf dem iPad unter Einstellungen aktualisieren. Ist der Daten-Lauf dann eingeschaltet (siehe „Luftfahrtdaten im Takt“ unten), tut er genau das jeden Tag und hält an denselben Stellen an.
- **EDR Hohn und EDR Laage** stehen im neuen Export nicht mehr (bei openAIP angelegt am 22.10.2026). Vor dem Veröffentlichen gegen die Karte halten, ob sie zu Recht fehlen.
- **openAIP benachrichtigen?** Eine kurze Meldung über die fehlenden Hindernisse ist angeboten, nicht geschrieben.
- **Grenze von einem Zehntel** für den Schwund je Objektart ist eine erste Einstellung.
- **Bleibt die Quelle länger unvollständig:** ein Paket mit neuen Lufträumen und Flugplätzen und den Hindernissen vom 28.11.2026, so gekennzeichnet. Das braucht einen Umbau (zwei Datenstände in einem Paket), und der Hinweis „veraltet“ bliebe wegen der Hindernisse stehen.

**Luftfahrtdaten im Takt (28.12.2026), APP-005, APP-008, NAV-018, NAV-019:** Auf Renes Wort („bau es so, wie es am Ende fertig sein wird“) sind der tägliche Lauf bei GitHub und die App, die selbst nachsieht, gebaut. Der Stand liegt im Pull Request „Luftfahrtdaten im Takt“ (Branch `claude/project-thread-ug5cib`) und ist **nicht in `main`**; der Lauf ist **nicht eingeschaltet** und noch nie bei GitHub gelaufen. Was festgelegt ist, steht in [decisions/0014-luftfahrtdaten-im-takt.md](decisions/0014-luftfahrtdaten-im-takt.md), wie man den Lauf bedient, in `pipeline/README.md` unter „Daten-Lauf ohne Mensch“. `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert.

- **Der Lauf** (`.github/workflows/daten-lauf.yml`, `tools/daten/lauf.sh`): zweimal am Tag (03:37 und 11:37 UTC) den Export von openAIP holen, mit dem letzten Stand vergleichen, Navigationsdaten und Luftfahrtlayer bauen, prüfen wie die App, als Paar veröffentlichen, wieder laden und vergleichen, alte Stände bis auf drei löschen. Ist der Export unverändert, geschieht nichts. Signiert wird mit dem Schlüssel des Laufs. Scheitert etwas oder stoppt ein Mangel, ist nichts veröffentlicht, und ein Issue nennt den Grund.
- **Ohne Mensch gelten strengere Regeln** (NAV-018): Der Lauf stoppt, wenn eine Kontrollzone, eine RMZ oder TMZ, ein Luftraum der Klassen A bis D oder ein Beschränkungs-, Gefahren- oder Sperrgebiet entfallen ist, bis ein Mensch die Kennung bestätigt, und wenn sich die Zahl einer Objektart um mehr als 5 Prozent ändert.
- **Fund beim Proben:** tippecanoe 2.49.0 (die Fassung aus den Paketquellen von Ubuntu, also die, die bei GitHub zur Hand wäre) schrieb mit unserem Aufruf ohne jede Meldung nur 5666 von 32 389 Objekten in den Luftfahrtlayer, darunter 146 von 764 Lufträumen. Die veröffentlichten Pakete sind davon nicht betroffen (gebaut mit 2.79.0 auf dem Mac, nachgezählt: alle 32 389). Der Lauf baut tippecanoe jetzt selbst in der Fassung 2.79.0, und `ofd-pipeline layer-check` zählt nach jedem Bau nach (NAV-019); fehlt ein Objekt, wird nichts veröffentlicht.
- **Die App** (APP-008, `ofd_core::updates`, `UpdateLoader.swift`): sieht beim Start, beim Zurückkommen nach vorn und höchstens einmal in der Stunde nach, lädt Navigationsdaten und Luftfahrtlayer von selbst (nur als Paar, nie einen älteren Stand, auf Wunsch nur im WLAN) und benutzt sie nur zusammen. **Im Bereich Flug und solange das Flugzeug rollt oder fliegt, wechseln die Daten nie;** ein geladener Stand gilt danach. Lassen sich neue Navigationsdaten nicht öffnen, bleibt das Paar davor. Zu Basiskarte, Gelände und Schummerung erscheint in Planung und Nachbereitung nur eine Meldung mit „Laden“ und „Später“. Unter Einstellungen, „Daten“ steht der Abschnitt „Von selbst aktuell“ mit dem Stand des Nachsehens und dem Schalter „Nur im WLAN laden“.
- **Geändertes Verhalten, das es vorher schon gab:** Von zwei Navigationsdatenpaketen auf dem Gerät gilt nicht mehr immer das neuere, sondern das neueste, zu dem auch der Luftfahrtlayer da ist; gibt es kein solches Paar, bleibt es beim Neuesten jeder Art und der Meldung über verschiedene Stände. Kein bestehender Test musste dafür geändert werden.
- **Nachgewiesen:** `nav_018_*`, `nav_019_*`, `app_005_*` (Pipeline, mit nachgestellter Ablage und nachgestelltem Abruf), `app_008_*` (Kern und Brücke). Dazu eine Probe des ganzen Laufs mit dem echten Paket `2026-11-28.3` und echtem tippecanoe bis zum fertigen, geprüften Paar.
- **Im Simulator gesehen (28.12.2026, iPad Air 11 Zoll, gegen die echte Ablage bei GitHub):** Mit dem älteren Paar `2026-11-28.1` auf dem Gerät hat die App nach dem Start in weniger als 10 Sekunden `navdata-de-2026-11-28.3` und `luftfahrtlayer-de-2026-11-28.3` selbst geholt und benutzt; die Meldung „Luftfahrtdaten aktualisiert · Stand 28.11.2026“ stand auf Planungsseite und Karte, die Einstellungen nannten das neue Paar und „Gerade nach neuen Daten gesehen · Luftfahrtdaten sind aktuell“. Nach einem Neustart war das alte Paar vom Gerät entfernt, und der Schalter „Nur im WLAN laden“ blieb, wie er stand. Im Bereich Flug (`-ofdPhase fly`) wurde das neue Paar geladen, aber nicht benutzt („Stand 28.11.2026 ist geladen und gilt nach dem Flug“); nach dem Wechsel in die Nachbereitung galt es innerhalb von 30 Sekunden. Ein erfundenes Angebot („Neue Basiskarte verfügbar · 3,1 GB“) stand in Planung und Nachbereitung, hoch und quer, bei Tag und Nacht, und im Bereich Flug nicht; „Später“ nahm es auch über einen Neustart weg, „Laden“ öffnete Einstellungen, „Daten“. Bilder: `docs/img/app-008-*.jpg`, beschrieben in [bedienung-c3.md](bedienung-c3.md).
- **Beim Ansehen behoben:** Ein im Flug geladener Stand galt nach der Landung erst mit dem nächsten Nachsehen, also bis zu zehn Minuten später. Jetzt fragt die App jede Minute, solange ein Stand wartet (`app_008_waiting_stand_is_asked_for_soon`, ohne die Behebung rot). Der Schalter „Nur im WLAN laden“ gilt auch für ein Paket, dessen Laden im WLAN begonnen hat. Meldungen zu einem neuen Stand und zu einem Angebot zeigen einen Pfeil statt des Warndreiecks, und die Überschrift eines Angebots bricht im schmalen Feld um, statt abgeschnitten zu werden.
- **Der Abruf bei openAIP geht ohne Konto** (28.12.2026, 01:31 UTC, von Renes Mac): `tools/daten/export-holen.sh` holte alle fünf Dateien von der echten Exportseite, unverändert, wie es geschrieben war. Die Hindernisse waren weiter unvollständig (5869 statt 29 834).
- **Nicht nachgewiesen:** der Lauf bei GitHub selbst (auch nicht, ob die Exportseite von dort erreichbar ist); alles auf dem iPad; ein Wechsel auf einen wirklich neueren Stand (die beiden Paare der Probe tragen denselben Stand 28.11.2026); das Laden eines großen Pakets nach „Laden“ aus einem Angebot (das Angebot der Probe war erfunden); das Verhalten über Mobilfunk; das Aufräumen mit einem Stand, der sich nicht öffnen lässt (dafür steht nur der Test).

Offen dazu, für Rene:

- **Einschalten:** Nach dem Mergen `gh variable set DATEN_LAUF --body an` und den Lauf einmal von Hand starten. Das ist ein Schritt mit Wirkung nach außen (Releases, die jede App lädt) und geschieht nur auf sein Wort.
- **Der erste Lauf wird voraussichtlich anhalten.** Der Export vom 27.12.2026 hatte 5869 statt 29 834 Hindernisse (das stoppt, und das soll so bleiben), und EDR Hohn und EDR Laage fehlten (das verlangt seine Bestätigung je Kennung). Erst wenn openAIP die Hindernisse wieder liefert, entsteht ein Stand.
- **Festlegungen von Claude, die sein Wort brauchen:** Laden über Mobilfunk ist an, bis der Pilot „Nur im WLAN laden“ wählt; die Grenze von 5 Prozent; welche Luftraumarten ein Mensch bestätigen muss; drei Stände bleiben auf der Ablage; „Später“ gilt sieben Tage; nach sieben Tagen ohne Änderung erscheint trotzdem ein neuer Stand.
- **Kein Wächter von außen:** Fällt der Lauf ganz aus, merkt man es nur am Alter der Daten in der App und daran, dass kein Release mehr kommt.
- **Die Meldung „Luftfahrtdaten sind 30 Tage alt“ sagt weiter „Aktualisieren unter Einstellungen“.** Das passt nicht mehr, wenn die App selbst nachsieht: Sind die Daten alt, liegt es dann daran, dass es keinen neueren Stand gibt oder dass die App nicht nachsehen konnte. Der Text ist nicht geändert, weil Pull Request 45 dieselbe Meldung anfasst; ein Vorschlag folgt nach dessen Merge.
- **Ein Angebot bleibt stehen, bis der Pilot tippt, und verdeckt dabei Inhalt,** wenn es nach dem Öffnen einer Seite erscheint (Verhalten aus UX-042): in der Planung im Hochformat „Strecke“ und „Flugzeit“, quer „Reserve“ und „Tageslicht“, in den Einstellungen den Knopf „Daten“. Nach einem Neustart kommt ein Angebot erst mit dem nächsten Lesen der Liste wieder, also nach bis zu einer Stunde.
- **Zeitpläne bei GitHub sind nicht verlässlich pünktlich.** Der stündliche NOTAM-Lauf ist in seinen ersten Stunden von selbst nicht gestartet (siehe NTM-005). Für den täglichen Lauf gibt es deshalb zwei Zeiten am Tag; ob sie greifen, zeigt sich erst nach dem Einschalten.

**Schritt 1 „Rahmen und Flugansicht“ ist gebaut (27.12.2026), UX-001 bis UX-009:** im Kern (`ofd_core::layers`, `menu`, `messages`, `flight_data`, `sources`, `wording`), an der Brücke und in der App. Der Stand ist **in `main` seit dem 27.12.2026** (Pull Request 32, von Rene am selben Tag zum Mergen freigegeben) und **auf Renes iPad seit dem 27.12.2026 (Stand `e9aa410`)**. `cargo xtask ci` ist lokal grün (27.12.2026, 668 Tests). Gesehen im Simulator (iPad Air 11 Zoll) mit dem simulierten Flug von Schönhagen und einem Anflug auf die Kontrollzone Leipzig, im Tag- und Nachtstil, hoch und quer. `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert; Warnungen, nächste Zone, Flugzustand und Rechnungen verhalten sich wie vorher. Bilder neben dem Entwurf, jede Abweichung und was offen ist, stehen am Ende von [bedienung-c3.md](bedienung-c3.md).

**Nachgebessert nach der Durchsicht vom 27.12.2026:** Das QNH, mit dem die App rechnet, steht im Flug im Navlog unter „Laufender Flug“ mit Wert, Herkunft und „Ändern“ (`flight_data::qnh_line`), auch bei ausgeblendeten Flugdaten. Sind Navigationsdaten und Luftfahrtlayer gleich alt, steht auf der Karte ein Satz („Luftfahrtdaten sind 29 Tage alt“, darunter „Aktualisieren unter Einstellungen“) statt zweier. Im schmalen Feld neben der Spalte bricht die Zeile mit Stufe und „bestätigt“ um, statt abgeschnitten zu werden. Alle Bilder sind neu aufgenommen, dazu `c3-navlog-flug.jpg`.

**Schritt 2 „Planung als Seite“ ist gebaut (27.12.2026), UX-010 und UX-011:** im Kern (`ofd_core::plan_page`, Commands `plan.page`, `plan.view`, `plan.step`), an der Brücke und in der App (`PlanningPage.swift`). Der Stand ist **in `main` seit dem 27.12.2026 (Pull Request 33, von Rene freigegeben) und auf Renes iPad seit dem 27.12.2026 (Stand `e9aa410`)**. `cargo xtask ci` ist lokal grün (27.12.2026, 682 Tests). Planung ist eine Seite ohne Karte: Überschrift mit dem Flug, das Ergebnis in einem Feld, vier Schritte (Route, Flugzeug, Navlog, Briefing) mit ihrem Stand in drei Stufen, unten fest das Höhenprofil, die Zeile mit Quelle und Stand und „Weiter“ oder „Flug starten“. „Karte“ und „Plan“ wechseln hin und her; ein Tipp auf eine Zeile mit Ort zeigt ihn auf der Karte. Die Spalte „Flug planen“ und der Menüpunkt „Route und Navlog“ sind entfallen; wo jede ihrer 33 Funktionen jetzt steht, zählt das Verzeichnis in [bedienung-c3.md](bedienung-c3.md) auf, dort stehen auch die Bilder (`docs/img/c3-planung-*.jpg`) und jede Abweichung vom Entwurf. Im Flug gibt es die Spalte „Navlog“ weiter. An den Rechnungen ist nichts geändert; `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. Gesehen im Simulator (iPad Air 11 Zoll), hoch und quer, Tag und Nacht.

**Nachbesserungen an Schritt 2 (27.12.2026), im selben Pull Request:** Der Stand eines Schritts hat drei Stufen: „vollständig“ (Haken), „offen“ (leerer Kreis ohne Warnfarbe: eine Angabe fehlt, oder eine Zeile ist nur ein Hinweis) und „Problem“ (Warnzeichen: etwas steht dem Flug entgegen). Die Stufe kommt aus der Liste „Briefing“; ein neuer, leerer Flug zeigt vier Reiter „offen“ und kein Warnzeichen. Die Liste der offenen Punkte im Schritt nennt Probleme zuerst. Unter „Briefing 4 von 9“ steht, was fehlt („1 Problem, 3 Hinweise, 1 nicht geprüft“ oder „alles in Ordnung“). Jeder Schritt behält die Stelle, bis zu der gerollt wurde, solange der Bereich Planung offen ist; ob das Höhenprofil aus- oder eingeklappt ist, hält der Kern (Command `plan.profile`), und es übersteht einen Neustart.

**Schritt 3 „Listen und Seiten“ ist gebaut (27.12.2026), UX-020 und UX-021:** im Kern (`ofd_core::pages`, Commands `page.open`, `page.back`, `page.close`, `debrief.view`, `debrief.describe`), an der Brücke und in der App (`PageScaffold.swift` und die Seiten daneben). Der Stand ist **in `main` seit dem 27.12.2026 (Pull Request 34, von Rene freigegeben) und auf Renes iPad seit dem 27.12.2026 (Stand `e9aa410`)**. `cargo xtask ci` ist lokal grün (27.12.2026, 694 Tests). Flüge, Flugzeuge, Flugzeug, Beladeblatt, Checkliste, Logbuch, Eintrag, Einstellungen, NOTAM und Flugplan sind Seiten mit demselben Kopf (links „Zurück“ und die Überschrift, rechts „Menü“) und ihrer wichtigsten Aktion unten rechts; welche offen ist, hält der Kern. In den Listen steht in jeder Zeile, was sich tun lässt (Knopf mit Wort, dazu drei Punkte); Löschen fragt nach; der offene Flug und das gewählte Flugzeug sind markiert. Was eine Zeile anbietet, sagt der Kern. Die Nachbereitung ist eine Seite mit den Zahlen des Flugs, den Uhrzeiten, dem Eintrag im Logbuch und dem, was daran offen ist; „Karte“ und „Übersicht“ wechseln hin und her. Die Einstellungen haben sieben Abschnitte in fester Reihenfolge, und jede Datenquelle nennt Stand und Alter, jetzt auch der Höhenwind. Wer eine Seite mit ungesicherten Eingaben verlässt, wird gefragt. Wo jede Funktion der bisherigen Bildschirme steht, zählt das Verzeichnis in [bedienung-c3.md](bedienung-c3.md) auf; dort stehen die Bilder (`docs/img/c3-seiten-*.jpg`), die Abweichungen und was auffiel. `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert; was die App ablegt, hat dasselbe Format wie vorher. Gesehen im Simulator (iPad Air 11 Zoll), hoch und quer, Tag und Nacht; die Seite NOTAM mit dem erfundenen Paket.

Beim Ansehen gefunden und behoben: Das Startargument `-ofdLogbook YES` (nur Debug) hieß wie der Schlüssel, unter dem das Logbuch abgelegt ist, und verdeckte es für diesen Start; es heißt jetzt `-ofdPage logbook`.

**Schritt 4 „Blätter über der Karte, Route im Flug ändern“ ist gebaut (27.12.2026), UX-030 und UX-031:** im Kern (`ofd_core::sheets`, `ofd_core::route_changes`, Commands `sheet.open`, `sheet.back`, `sheet.close`, `sheet.height`, `route.insert-ahead`, `route.undo`), an der Brücke und in der App (`MapSheet.swift` und die Inhalte der Blätter). Der Stand ist **in `main` seit dem 27.12.2026 (Pull Request 35, von Rene freigegeben) und auf Renes iPad seit dem 27.12.2026 (Stand `e9aa410`)**. `cargo xtask ci` ist lokal grün (27.12.2026, 723 Tests; mit der Nachbesserung 728). Flugplatz, „Nächste Flugplätze“, „Was ist hier“, Navlog, Checklisten und die einzelne Checkliste öffnen sich von unten im selben Aufbau (Überschrift links, rechts „Niedriger“, „Höher“, „Schließen“ in der Größe eines Felds); welches offen ist und wie hoch, hält der Kern. Über der Karte nimmt ein Blatt 26, 36 oder 46 Prozent der Höhe ein; die Karte rückt so, dass das eigene Flugzeug sichtbar bleibt, und die Meldungen enden über dem Blatt. Das Navlog im Flug ist ein Blatt statt der Spalte, mit dem QNH oben; die abgeschnittene dritte Zeile einer Meldung im Hochformat ist damit erledigt. Im Navlog im Flug lässt sich ein Wegpunkt entfernen, einfügen und direkt anfliegen; „Rückgängig“ stellt Route, Zwischenlandungen, nächsten Wegpunkt und Navlog genau wieder her und steht bei geschlossenem Navlog zwei Minuten als Meldung da. Im Flug ist nur noch „Einstellungen“ eine Seite; eine Luftraumwarnung steht dort oben (im Simulator beim Anflug auf die Kontrollzone Leipzig gezeigt, Bild `c3-blatt-seite-warnung.jpg`). `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. Verzeichnis, Bilder (`docs/img/c3-blatt-*.jpg`) und Abweichungen stehen in [bedienung-c3.md](bedienung-c3.md).

**Schritt 5 „Simulation“ ist gebaut (27.12.2026), UX-040:** im Kern (Commands `simulation.start`, `simulation.pause`, `simulation.resume`, `simulation.end`, die Regeln in `state.rs`, die Meldung in `messages.rs`), an der Brücke und in der App (`SimulationFrame.swift`, Knopf im Briefing, zweiter Knopf in der Meldung). Der Stand ist **in `main` seit dem 27.12.2026 (Pull Request 36, von Rene freigegeben) und auf Renes iPad seit dem 27.12.2026 (Stand `e9aa410`)**. `cargo xtask ci` ist lokal grün (27.12.2026, 736 Tests). „Simulieren“ steht grau neben „Flug starten“ im Briefing und fliegt den geplanten Flug zur Probe ab. Solange die Simulation läuft oder angehalten ist, steht ein gelber Rahmen mit dem Wort „Simulation“ um den ganzen Bildschirm, in einem eigenen Fenster über Karte, Seiten, Blättern, Menü, Ebenen und Rückfragen der App, und die Meldung „Simulation · Die Position ist nicht echt“ hat die Knöpfe „Anhalten“ oder „Fortsetzen“ und „Beenden“. „Beenden“ führt ohne Rückfrage auf das Briefing; der Flug steht als Simulation im Logbuch. Im Kern gilt: Jeder Stand der Anzeige nennt die Simulation, ein echter Fix wird währenddessen nie zur Position, und rollt oder fliegt das Flugzeug wirklich, endet die Simulation von selbst mit der Meldung „Simulation beendet“. Der Abschnitt „Simulation“ in den Einstellungen ist entfallen. Gesehen im Simulator im Hoch- und Querformat, bei Tag und Nacht, auch das Ende durch echte Bewegung (mit einer Position des Simulators). Bilder, Verzeichnis und Abweichungen in [bedienung-c3.md](bedienung-c3.md) unter „Stand: Schritt 5 ist gebaut“.

**Schritt 6 „Zielplatz“ ist gebaut (27.12.2026), UX-041:** im Kern (`ofd_core::airfield` für die Skizze, `ofd_core::arrival` für das Öffnen von selbst, Commands `airport.sketch` und `arrival.automatic`, die Meldung in `messages.rs`, die eigene Höhe in `sheets.rs`), an der Brücke und in der App (`AirfieldSketch.swift`, Blatt „Flugplatz“, Schalter in den Einstellungen). Der Stand ist **in `main` seit dem 27.12.2026 (Pull Request 37, von Rene freigegeben) und auf Renes iPad seit dem 27.12.2026 (Stand `e9aa410`)**. `cargo xtask ci` ist lokal grün (27.12.2026, 763 Tests). Das Blatt „Flugplatz“ beginnt mit einer Skizze aus den Pistendaten: jede Piste mit Richtung und Länge im richtigen Verhältnis, Norden oben, Belag, Bezeichnungen an den Enden; dazu der Wind als Pfeil und in Zahlen und die Piste gegen den Wind mit Gegenwind- und Seitenwindanteil (die Zahlen aus M8, nichts doppelt gerechnet), darunter die Frequenzen. Beim Wind stehen Station, Entfernung und Alter, bei den Pisten openAIP mit Stand; kommt der Wind nicht vom Platz, steht das eigens da. Ist die Meldung älter als 90 Minuten oder gibt es im Umkreis von 50 NM keine Station, gibt es keine Piste gegen den Wind, sondern den Grund; ohne Pistendaten gibt es statt der Skizze einen Satz. Passen Bezeichnung und Richtung einer Piste um mehr als 15 Grad nicht zusammen, sagt die Skizze das und nennt keine Piste (im Export drei Plätze: EDRC, EDTO, EDVD). Unter der Skizze steht „Skizze aus Pistendaten, keine Anflugkarte“; eine Platzrunde zeigt das Blatt nicht mehr, auch nicht als Text. Im Flug, auch in der Simulation, öffnet sich das Blatt 10 NM oder 5 Minuten vor dem Zielplatz oder einem Platz mit Zwischenlandung von selbst in der niedrigsten Höhe, einmal je Anflug; ist schon ein Blatt offen, bietet eine Meldung „Zielplatz EDxx“ es mit „Öffnen“ an; eine Luftraummeldung wird nie verdrängt. Abschalten lässt es sich unter Einstellungen, „Wetter und NOTAM“, „Zielplatz“. `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert, neue Datenquellen gibt es nicht. Gesehen im Simulator im Hoch- und Querformat, bei Tag und Nacht, auch das Öffnen von selbst im simulierten Anflug auf Lüsse. Bilder (`docs/img/c3-zielplatz-*.jpg`), Bezugssysteme, Abweichungen und was nicht geprüft ist, stehen in [bedienung-c3.md](bedienung-c3.md) unter „Stand: Schritt 6 ist gebaut“.

Offen aus Schritt 6, für Rene:

- **Pistendaten gegen das Luftfahrthandbuch prüfen.** Die Skizze zeigt, was openAIP nennt. EDDB steht dort mit 06R/24L und 06L/24R; bis 2024 hießen die Pisten 07L/25R und 07R/25L, der Flughafen hat sie zum 3.10.2024 in 06L/24R (Nord) und 06R/24L (Süd) umbenannt (Mitteilung des Flughafens vom 1.10.2024: https://corporate.berlin-airport.de/en/company-media/media-portal/pressemitteilungen/2024-10-01-slb-umbenennung.html, gelesen am 27.12.2026; das Luftfahrthandbuch ist nicht nachgeschlagen). Die Bezeichnungen im Export passen also zur Umbenennung; geprüft gegen das Luftfahrthandbuch sind sie damit nicht. Die Prüfung im Kern findet nur Daten, die sich selbst widersprechen, diesen Fall nicht.
- **Wo die Pisten zueinander liegen, steht nicht in den Daten.** Die Skizze legt sie um eine gemeinsame Mitte, parallele nebeneinander, und sagt das. Reicht das, oder soll die Skizze warten, bis es Schwellen gibt?
- **„Piste gegen den Wind“ statt „bevorzugte Piste“:** Die App nennt den größten Gegenwindanteil und empfiehlt nichts. Recht so?
- **Schwelle 10 NM oder 5 Minuten** für das Öffnen von selbst. Früher, später?
- **Wind von weit her:** Die Grenze von 50 NM aus M8 gilt auch für die Skizze. Im Simulator kam der Wind für Lüsse aus Holzdorf, 29 NM entfernt. Eine engere Grenze für die Piste (etwa 25 NM) wäre eine Zeile.
- **Der Schalter steht unter „Wetter und NOTAM“.** Ein eigener Abschnitt „Im Flug“ wäre die andere Möglichkeit.
- **Abgeschaltet gibt es auch die Meldung mit „Öffnen“ nicht.**
- **In der Simulation liegt die Meldung „Zielplatz EDxx“ über einem Blatt hinter „weitere Meldungen“,** weil die Meldung „Simulation“ vor ihr steht und über einem Blatt wenig Platz ist. Im echten Flug steht sie da. Soll sie auch in der Simulation gleich zu sehen sein?
- **Wortwahl bestätigen:** „Piste 25 liegt gegen den Wind“, „Wind nicht vom Platz: …“, „Skizze aus Pistendaten, keine Anflugkarte“, „Zielplatz vor der Ankunft von selbst öffnen“.
- **Ansehen auf dem iPad:** Größe der Skizze im niedrigsten Blatt, Lesbarkeit der Bezeichnungen, der Pfeil bei Nacht.

Offen aus Schritt 5, für Rene:

- **Kein Tempo.** Ein schnelleres Tempo würde die Zeit ändern, auf der der Kern alles misst (Erkennung von Rollen und Abheben, Warnzeiten, Flugzeit, Alter der Daten). Das wäre ein eigener Schritt mit Durchsicht. Soll er kommen?
- **Der einfache Schalter „Simulation“** (Flugzeug gleich in der Luft auf der Route) ist aus der App verschwunden und nur noch ein Startargument. Fehlt er?
- **Angehalten zählen Flugzeit und Blockzeit weiter;** angehalten wird das Flugzeug, nicht die Uhr.
- **Wortwahl bestätigen:** „Simulieren“, „Anhalten“, „Fortsetzen“, „Beenden“, „Simulation angehalten“, „Simulation beendet“.
- **Ansehen auf dem iPad:** Breite und Helligkeit des Rahmens, die runden Ecken des Bildschirms.

Offen aus Schritt 4, für Rene:

- **Höhen der Blätter:** 26, 36 und 46 Prozent über der Karte. Im Querformat zeigt das Blatt in der mittleren Höhe wenig (im Navlog das QNH und einen Wegpunkt), weil sich Meldungen und Blatt links die Höhe teilen. Soll das Blatt im Querformat höher sein und dafür früher Meldungen zusammenfassen, oder so bleiben?
- **Drei Knöpfe im Kopf** („Niedriger“, „Höher“, „Schließen“) statt nur „Schließen“, und das Blatt im Querformat unten links statt über die ganze Breite.
- **„Rückgängig“:** mehrere Schritte zurück (bis 16), die Meldung dazu zwei Minuten, nach einem Neustart der App nicht mehr. Reicht das?
- **Entfernen nur voraus,** und „Einfügen“ setzt den Punkt von selbst dorthin, wo der Umweg am kleinsten ist, ohne nach der Stelle zu fragen.
- **Nach Direct-To oder „Einfügen“ aus Flugplatz und „Was ist hier“ schließen sich die Blätter.**
- **Im Flug nicht erreichbar:** NOTAM-Seite, Flugplan, Flüge, Flugzeuge, Logbuch (NOTAM zu einem Platz oder Ort stehen im Blatt). Fehlt davon etwas im Flug?
- **Wortwahl bestätigen:** „Schließen“, „Höher“, „Niedriger“, „Einfügen“, „Entfernen“, „Rückgängig“, „Route geändert“, „Dieser Ort“.
- **Ansehen auf dem iPad** und im Flug ausprobieren, auch die Suche hinter „Einfügen“ mit der Bildschirmtastatur.

Offen aus Schritt 3, für Rene:

- **Abweichungen und Auslegungen durchsehen** (Liste in bedienung-c3.md), vor allem: über einer Seite steht rechts oben nur „Menü“; jede Seite hat „Zurück“; Einstellungen ohne Hauptaktion und mit dem Abschnitt „Luftraumwarnungen“; „Ins Logbuch“ öffnet den Eintrag des letzten Flugs. (Die Checklisten sind seit Schritt 4 ein Blatt im gemeinsamen Aufbau, und im Flug deckt nur noch „Einstellungen“ die Karte.)
- **Wortwahl bestätigen:** „Zurück“, „Übersicht“, „Öffnen“, „Ändern“, „Wählen“, „Duplizieren“, „geöffnet“, „gewählt“, „Neues Flugzeug“, „Neue Checkliste“, „Übernehmen“, „Neu einlesen“, „Weitergeben“, „Alle Einträge“, „Änderungen verwerfen?“.
- **Ansehen auf dem iPad,** auch mit der Bildschirmtastatur.

Offen aus Schritt 2, für Rene:

- **„Reserve unterschritten“ und „Ankunft bei Nacht“:** Beide sind in der Liste „Briefing“ ein Hinweis und zeigen deshalb am Reiter „offen“, kein Warnzeichen. Sollen sie ein Problem sein, ändert sich die Liste „Briefing“ (BRF-001). Die Angabe „Tageslicht“ im Ergebnis folgt derselben Stufe (bei Nacht amber statt rot).
- **Höhenprofil im Hochformat:** Es ist ausgeklappt und lässt dem Schritt etwa drei Zeilen; eingeklappt ist mehr zu sehen. Die eigene Wahl bleibt jetzt erhalten. Was soll die Vorgabe sein?
- **Logbuch** ist aus der Planung nur noch über das Menü der Nachbereitung zu erreichen.
- **Ansehen auf dem iPad,** auch mit der Bildschirmtastatur; im Simulator gab es nur die Tastatur des Mac.

Offen aus Schritt 1, für Rene:

- **Ansehen auf dem iPad** und sagen, ob Maße und Schrift im Cockpit reichen (15 mm für Knöpfe und Felder, kleine Schrift bei langen Rufnamen).
- **Wortwahl bestätigen** (Tabelle in bedienung-c3.md).
- **Abweichungen vom Entwurf durchsehen**, vor allem: Kacheln „NOTAM“ und „Verkehr“ gibt es nur mit Daten; „Automatisch“ behält bei verlorener Position den letzten Ort; lange Rufnamen stehen klein über der Frequenz.
- „NOTAM“ und „Verkehr“ hat am Bildschirm noch niemand geschaltet (im Simulator gab es dazu keine Daten).

Nächster Schritt: Renes Rückmeldungen vom iPad abarbeiten (siehe „Rückmeldungen vom iPad“ unten). Danach M12 Beta auf Renes Wort.

**Website neu gebaut (27.12.2026):** Die Seite in `website/` zeigt die App jetzt so, wie sie nach dem Umbau C3 aussieht, mit echten Bildschirmfotos statt der gezeichneten Karte: Einstieg mit der Luftraummeldung in ihren vier Zuständen, dann Planung, Flug und Nachbereitung in der Reihenfolge eines Flugs, danach Funktionen, Grundsätze, Datenquellen, Technik, Roadmap und Mitmachen. Die Bilder entstehen mit `website/bilder.py` aus `docs/img/c3-*.jpg`. Die Seite ist weiter statisch und ohne externe Requests und geht erst zum Launch online. Geprüft im Browser bei 1440, 1024, 768 und 390 Punkten Breite, mit Umschaltern, Vergrößern und ohne Fehler in der Konsole; am Rust-Kern und an der App ist nichts geändert. Offen: neue Bildschirmfotos in voller Auflösung mit frischem Datenpaket (die jetzigen zeigen „Luftfahrtdaten sind 29 Tage alt“ und die Zeile „Entwicklungsstand“, die Seite sagt das dazu), Link zum App Store, Impressum, Datenschutz und die Quelle der NOTAMs in der Tabelle der Datenquellen. Einzelheiten in `website/README.md`.

**NOTAM-Testlauf, Schlüssel des Laufs und Holen in der App (27. und 28.12.2026), NAV-017, NTM-005 und NTM-006:** Rene hat am 27.12.2026 entschieden, dass Bau und Ablage der Datenpakete bei GitHub bleiben, und einem Testlauf für NOTAMs zugestimmt. Was gilt, steht in [decisions/0013-datenlauf.md](decisions/0013-datenlauf.md).

- **Im Kern (NAV-017), in `main` seit dem 27.12.2026 (Pull Request 41):** Neben dem Schlüssel des Maintainers kennt der Kern Schlüssel des Laufs (`ofd_core::packages::RUN_PACKAGE_KEYS`). Ein Paket mit so einer Signatur gilt nur, wenn es ausschließlich Navigationsdaten, Luftfahrtlayer oder NOTAMs enthält. Laden, Bibliothek und Installation gehen alle durch `packages::read_manifest` und `packages::open_checked`. In der Liste steht der Schlüssel, der am 27.12.2026 beim Einrichten auf Renes Mac entstanden ist.
- **Der Lauf (NTM-005), in `main` seit dem 27.12.2026:** `.github/workflows/notam-lauf.yml` ruft jede Stunde zur Minute 23 den NOTAM-Dienst ab (weiter die Testumgebung), baut mit dem Schlüssel des Laufs ein Paket und legt es in das private Repository `openflightdeck/notam-test`. Eingerichtet am 27.12.2026 mit `tools/notam/lauf-einrichten.sh` von Renes Mac aus. **Erster Lauf am 27.12.2026 um 23:46 UTC: grün,** 20 Abfragen, 2577 geltende NOTAMs, Paket von 837 kB, kein Wortlaut im öffentlichen Protokoll. Abschalten: Variable `NOTAM_LAUF` auf `aus`. **Von selbst ist er bis zum 28.12.2026 um 02:00 UTC nicht gestartet:** Die geplanten Starts um 00:23 und 01:23 UTC blieben aus; ein zweiter Lauf von Hand um 01:50 UTC war grün (2565 geltende NOTAMs). **Offen:** klären, warum der Zeitplan bei GitHub nicht greift, und das Protokoll der Ablage nach sieben Tagen auswerten (ab dem 3.1.2027). **Bei Rene:** den Schlüssel des Laufs (`~/.config/openflightdeck/lauf.key`) im Passwortmanager sichern.
- **Die App holt das Paket selbst (NTM-006), gebaut am 28.12.2026, im Pull Request „App holt das NOTAM-Paket selbst“ (Branch `claude/project-thread-rw0qf8`), noch nicht in `main`:** Der Kern sagt der App, was von der Ablage zu laden ist (`ofd_core::notam_feed`: erst der Stand, dann Manifest und Signatur, dann die NOTAMs), prüft alles und richtet nur ein Paket ein, das richtig signiert ist, nur NOTAMs enthält und neuer ist als das geladene. Die App sieht beim Start, alle 15 Minuten und beim Zurückkommen in den Vordergrund nach (`NotamFeedLoader.swift`). Nachgewiesen mit einer nachgestellten Ablage: `ntm_006_*` (zwölf Tests in `crates/ofd-core/tests/notam_feed.rs`, einer an der Brücke). `cargo xtask ci` ist lokal grün (28.12.2026). **Am 28.12.2026 im Simulator gegen die echte Ablage gesehen:** Nach dem ersten Start lag `notam-de-2026-12-27.2347` in der Paketablage der App, und die Einstellungen zeigten Quelle, Paket, 2577 geltende NOTAMs und „Zuletzt nach neuen NOTAMs gesehen vor 0 min“. Um 02:00 UTC hat die laufende App das nächste Paket (`notam-de-2026-12-28.0151`) ohne Neustart geholt und das alte entfernt. **Auf dem iPad noch nicht gesehen.**
- **Das Token für NTM-006** hat Rene am 28.12.2026 angelegt (nur Lesen von `openflightdeck/notam-test`, läuft nach 90 Tagen ab). Es liegt auf seinem Mac in `~/.config/openflightdeck/notam-lesen.token` und gehört als `OFD_NOTAM_TOKEN` in `apps/ios/Local.xcconfig` der Arbeitskopie, aus der gebaut wird (Schritte in `apps/ios/README.md`). **Ein Bau mit dem Token wird nie weitergegeben.** Vor einem Bau für TestFlight muss die Zeile heraus.
- **Danach:** auf dem iPad ansehen; nach sieben Tagen das Protokoll auswerten. Für alle Nutzer geht das Holen erst, wenn die Lizenz der NOTAM-Daten geklärt ist und die Ablage öffentlich sein darf (0011). Der tägliche Lauf für Navigationsdaten (APP-005) wartet auf einen Weg, den Export von openAIP ohne Mensch zu holen; dazu gehört dann, dass die App auch dafür selbst nachsieht und große Pakete nur als Hinweis in der Planung anbietet (Renes Wort vom 27.12.2026).

## M11 Höhenwind, Etappen, Flugplan, Logbuch (in `main` seit dem 2.12.2026, Pull Request 30; Aufgeben des Flugplans nicht möglich)

Abnahmekriterium: eine Reise mit Zwischenlandung von der Planung über den Flugplan bis zum Logbuch. Gebaut im Kern, im Programm `ofd` und in der App; was am Bildschirm zu sehen ist und was offen bleibt, steht in [reise-m11.md](reise-m11.md), die Festlegungen in [decisions/0012](decisions/0012-hoehenwind-etappen-flugplan-logbuch.md). **Eine Crate mit Review-Pflicht ist geändert:** `ofd-alerts` (um eine Zwischenlandung gilt für die Lufträume dasselbe wie um Start und Ziel; das weitet den Bereich möglicher Lufträume und verengt ihn nie). `ofd-units` und `ofd-geo` sind unverändert. **Die App gibt keinen Flugplan auf:** Sie stellt die Meldung zusammen, der Pilot gibt sie bei der Flugberatung auf.

`cargo xtask ci` ist grün (2.12.2026, 641 Tests, auch auf GitHub), `cargo deny check` ebenfalls. Rene hat Pull Request 30 am 2.12.2026 freigegeben („Du kannst PR 30 mergen“).

| Punkt | Stand |
| --- | --- |
| Höhenwind lesen: Antwort von Open-Meteo (Modell ICON des DWD), zehn Druckflächen bis 500 hPa und der Wind in 10 m, Wind in einer Höhe zu einer Zeit (`ofd_wx::aloft`) | erledigt für ICON (WX-004). **ECMWF ist nicht gebaut.** Wie gut die Vorhersage zum Wind am Flugtag passt, zeigt kein Test |
| Höhenwind im Kern: Stützstellen entlang der Route, Laden nach dem Muster des Wetters, ein Wind je Leg in der geplanten Flughöhe, ganz oder gar nicht, Wind von Hand geht vor (`ofd_core::winds`) | erledigt (WX-004). Die Abfrage nennt der Quelle Route und Zeitraum. **Die kostenlose Schnittstelle ist nur für nicht kommerzielle Nutzung** |
| Etappen: Zwischenlandung an einem Flugplatz der Route mit Zeit am Boden und Kraftstoff beim Weiterflug; je Etappe Navlog, Kraftstoff und Urteil (`ofd_flight::stages`) | erledigt (FLT-006) |
| Lufträume um eine Zwischenlandung wie um Start und Ziel (`ofd-alerts`) | erledigt (FLT-006); **Durchsicht durch Rene mit dem Pull Request** |
| VFR-Flugplan je Etappe nach ICAO Doc 4444: Felder, benannte Lücken, Meldung; Angaben zu Flug, Pilot und Flugzeug; Hinweis auf eine Pflicht bei Landung im Ausland und bei Nacht (`ofd_flight::flightplan`, `ofd_core::flightplan`) | in Arbeit (FPL-001): Die App stellt zusammen und hält fest, was der Pilot aufgegeben hat. **Aufgeben und die Bestätigung empfangen kann sie nicht:** Es gibt keine offene Schnittstelle, und das AIS-Portal der DFS erlaubt keine automatisierte Bedienung. Kein Mensch hat eine erzeugte Meldung bei der Flugberatung aufgegeben |
| Zeile „Flugplan“ in „Bereit zum Flug“ | erledigt (BRF-005) |
| Logbuch: Eintrag bei „Flug beenden“ mit Orten aus den Navigationsdaten, Zeiten, Landungen, Strecke und Pilot; Ändern, Löschen, Summen, Tabelle als CSV; simulierte Flüge gekennzeichnet und nicht gezählt (`ofd_core::logbook`) | erledigt (LOG-001) |
| Programm `ofd`: `plan` mit `--stop` und `--winds`, neuer Befehl `fpl`, `brief` mit der Zeile „Flugplan“, `fly` mit dem Eintrag im Logbuch | erledigt (CLI-011) |
| iPad-App: Wind je Leg und Quelle am Navlog, Zwischenlandung an der Route, Abschnitt „Etappen“, Blatt „Flugplan“, Blatt „Logbuch“ | gebaut und am 2.12.2026 im Simulator auf Renes Mac geprüft, mit echtem Abruf des Höhenwinds und einem Flug aus Positionen des Simulators von Schönhagen nach Saarmund; Nachtstil nicht geprüft. Seit dem 2.12.2026 als Release-Build auf Renes iPad; Rene hat Etappen, Höhenwind, Flugplan, „Bereit zum Flug“ und das Logbuch mit einem simulierten Flug dort am Boden durchgespielt („Es hat alles wunderbar funktioniert“). Im Flug ist M11 nicht geprüft. |

Was M11 bewusst nicht hat: das Aufgeben des Flugplans; Wind aus den Höhen des Steig- und Sinkflugs; ein zweites Wettermodell; Masse und Schwerpunkt je Etappe; eine Liste der Lufträume je Etappe; eine Landung an der Zwischenlandung im Bereich „Fliegen“ und in der Simulation; ein Flugbuch nach FCL.050; den Abgleich des Logbuchs zwischen Geräten.

Was auffiel und nicht zu M11 gehört: Fehlen nach der Landung minutenlang Positionen mit Geschwindigkeit, endet die Blockzeit beim letzten Fix in Bewegung, die Zeit „Stillstand“ nennt aber den ersten Fix im Stand danach. Beide stehen so im Logbuch. Gesehen im Simulator mit einer Lücke von vier Minuten; die Regel stammt aus M7b (`ofd_flight::flightlog`).

Offen für Rene:

- **Weg des Flugplans zur Flugberatung:** Anfrage an die DFS nach einer Schnittstelle oder Erlaubnis, oder ein Dienstleister mit Anschluss an das Flugplannetz. Bis dahin kopiert der Pilot die Meldung.
- **Eine erzeugte Meldung bei der Flugberatung aufgeben** und sehen, ob sie angenommen wird (auch mit `ZZZZ`, mit Telefonnummer in Feld 19 und für zwei Etappen).
- **Open-Meteo:** Die kostenlose Schnittstelle ist nur für nicht kommerzielle Nutzung, und die Abfrage nennt die Route. Vor einer Veröffentlichung zu entscheiden: dabei bleiben, bezahlter Zugang, oder ein eigener Dienst aus den offenen Daten des DWD.
- **Schwellen bestätigen:** 30 NM zwischen den Stützstellen, drei Stunden bis zum Erneuern, sechs Stunden bis „veraltet“, 3 km um einen Flugplatz für den Ort im Logbuch.

Nächster Schritt nach M11: der Umbau der Bedienung nach Entwurf C3 (siehe oben; alle sechs Schritte sind gebaut und in `main`), danach M12 Beta auf Renes Wort.

## M10 NOTAMs und aktive Sperrgebiete (in `main` seit dem 2.12.2026, Pull Request 28; Vollständigkeit, Lizenz und TRA offen)

Abnahmekriterium: NOTAMs grafisch und im Klartext entlang der Route, aktive ED-R und TRA auf der Karte. Gebaut im Kern, in der Pipeline, im Programm `ofd` und in der App; was am Bildschirm zu sehen ist und was offen bleibt, steht in [notam-m10.md](notam-m10.md), die Festlegungen in [decisions/0011](decisions/0011-notams.md). `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. **Die Auswahl ersetzt keine Flugberatung, und die App sagt das an jeder Liste.**

`cargo xtask ci` ist grün (2.12.2026, 595 Tests, auch auf GitHub), `cargo deny check` ebenfalls. Rene hat Pull Request 28 am 2.12.2026 freigegeben („Schaut gut aus“). Der iOS-Job auf GitHub bekam 15 Minuten lang keinen Rechner und wurde abgebrochen (kein Pflicht-Check); auf Renes Mac sind Simulator- und iPad-Build am selben Tag durchgelaufen.

| Punkt | Stand |
| --- | --- |
| Quelle: NOTAM-Dienst der FAA (NMS), Testumgebung, mit Renes Zugang; Abruf für Deutschland in 20 Abfragen (`tools/notam/abruf.sh`) | läuft; am 2.12.2026 09:33 UTC 3033 Einträge, 2800 geltende NOTAMs. **Ob das alle sind, ist nicht nachgewiesen (NTM-002)** |
| NOTAM-Leser: Wortlaut nach ICAO, Q-Zeile, Gültigkeit, Zeitplan, Höhen, Geometrie aus dem Text, Klartext aus dem Q-Code, Ersetzen und Aufheben (neue Crate `ofd-notam`) | erledigt (NTM-001, NTM-003). Was der Leser nicht versteht, wird gezählt und genannt; ein ungelesener Zeitplan schränkt nichts ein. Die Q-Code-Tabellen hat kein Mensch gegen ICAO Doc 8126 gelesen |
| Signiertes NOTAM-Paket aus den Antworten (`ofd-pipeline notam`); die App hat keine Zugangsdaten und ruft nicht selbst ab | erledigt (NTM-001). **Der Weg aufs iPad ist Handarbeit; kein NOTAM-Paket wird veröffentlicht, solange die Lizenz ungeklärt ist** |
| Auswahl zum Flug: Startplatz, Zielplatz, 10 NM um die Route, gebietsweit; Zeitfenster des Flugs mit einer Stunde davor und danach, ohne Abflugzeit 24 Stunden; was voraussichtlich nicht betrifft, steht am Ende (`ofd_core::notams`) | erledigt (NTM-003). Die Schwellen sind erste Einstellungen und von Rene nicht bestätigt |
| Sperr- und Beschränkungsgebiete, die ein NOTAM aktiviert: Kennung aus dem Text, Umriss aus den Navigationsdaten, „die Route führt durch das Gebiet“ | in Arbeit (ARS-001): für ED-R per NOTAM gebaut und mit dem echten ED-R132B gesehen. **Für die tägliche Nutzung von TRA (AUP/UUP) fehlt eine freie Quelle** |
| Zeile „NOTAMs“ in „Bereit zum Flug“, nie „in Ordnung“ | erledigt (BRF-004) |
| Karte: Gebiete, Kreise und Punkte aus NOTAMs; „Was ist hier“ und das Blatt eines Flugplatzes nennen die NOTAMs | erledigt (NTM-003, NTM-004) |
| Programm `ofd`: neuer Befehl `notam`, `brief` mit `--notams` | erledigt (CLI-010) |
| iPad-App: Blatt „NOTAMs zum Flug“, NOTAMs am Flugplatz und in „Was ist hier“, Abschnitt „NOTAMs“ im Bildschirm „Daten“, Karte | gebaut und am 2.12.2026 im Simulator auf Renes Mac mit dem echten Abruf geprüft (Route EDSA nach EDTZ durch das aktive ED-R132B); Nachtstil nicht geprüft. Seit dem 2.12.2026 auf Renes iPad installiert, mit dem NOTAM-Paket des Abrufs von 10:08 UTC in der Paketablage; dort von hier aus nicht gestartet; was Rene am iPad im Einzelnen geprobt hat, hat er nicht gesagt |

Was M10 bewusst nicht hat: Warnungen im Flug aus NOTAMs (`ofd-alerts` kennt sie nicht); einen eigenen Abruf in der App; SNOWTAM; einen Schalter, der NOTAMs auf der Karte ausblendet; die Verknüpfung der Liste „Lufträume entlang der Route“ mit dem geladenen NOTAM; „Problem“ für einen als geschlossen gemeldeten Flugplatz.

Offen für Rene:

- **NTM-002:** zehn Routen durch Deutschland gegen das Briefing der DFS halten.
- **Lizenz und Weitergabe der NOTAM-Daten:** Die Anfragen an FAA (NMS) und DFS sind ohne Antwort. Bis dahin bleiben echte NOTAMs auf Renes Rechner und Geräten.
- **Regelmäßiger Weg des Pakets aufs iPad** und der Wechsel von der Testumgebung auf den Betriebsdienst.
- **Freie Quelle für aktive TRA** (AUP/UUP).
- **Schwellen bestätigen:** 10 NM, 60 NM für „gebietsweit“, 12 Stunden bis „veraltet“, 1000 ft über der Flughöhe.

Nächster Schritt nach M10: M11 Höhenwind, Etappen, Flugplan, Logbuch; gebaut am 2.12.2026, siehe oben.

## M9 Flugzeug und Checklisten (in `main` seit dem 2.12.2026, Pull Request 26; Vergleich mit einem echten Flughandbuch offen)

Abnahmekriterium: Steig- und Sinkflug aus dem Flugzeugprofil im Navlog, Masse und Schwerpunkt stimmt mit der Handrechnung aus dem Flughandbuch, eigene Checklisten im Flugmodus bedienbar. Gebaut im Kern, im Programm `ofd` und in der App; was am Bildschirm zu sehen ist und was offen bleibt, steht in [flugzeug-m9.md](flugzeug-m9.md), die Festlegungen in [decisions/0010](decisions/0010-flugzeug-und-checklisten.md). **Zwei Crates mit Review-Pflicht sind geändert:** `ofd-units` (Masse, Strecken in mm und Zoll, Steigrate) und `ofd-alerts` (der geplante Steig- und Sinkflug kann den Bereich möglicher Lufträume um Start und Ziel weiten, nie verengen). `ofd-geo` ist unverändert. Rene hat Pull Request 26 am 2.12.2026 zum Mergen freigegeben.

| Punkt | Stand |
| --- | --- |
| Einheiten: Masse in kg und lb, Strecken in mm und Zoll, Steigrate in ft/min und m/s (`ofd-units`) | erledigt (UNITS-005); mit Pull Request 26 von Rene am 2.12.2026 freigegeben |
| Flugzeugprofil, Stufe 2: Steig- und Sinkflug, Kraftstoff fürs Rollen, Mindestgeschwindigkeit, Beladeblatt; der Stand aus M7c wird weiter gelesen | erledigt (ACFT-006) |
| Steig- und Sinkflug im Navlog mit Wind, über mehrere Legs, auch wenn die Route für die Reiseflughöhe zu kurz ist (`ofd_flight::navlog`) | erledigt als Rechnung (ACFT-002): neun Routen gegen eine unabhängige Rechnung auf 1 s und 0,01 l; **Vergleich mit einem Flughandbuch offen** |
| Lufträume um Start und Ziel: Der geplante Verlauf gilt, wenn er flacher ist als 200 ft je NM (`ofd-alerts`) | erledigt (ACFT-002, PLN-005); mit Pull Request 26 von Rene am 2.12.2026 freigegeben |
| Kraftstoff mit Rollen, Steig- und Sinkflug; das Urteil sagt, was es enthält | erledigt (FUEL-003) |
| Masse und Schwerpunkt: Beladeplan, Hüllkurve, Abflug, Landung, ohne Kraftstoff und jeder Stand dazwischen (`ofd_flight::massbalance`) | in Arbeit (WB-001): 16 erfundene Fälle gegen eine unabhängige Rechnung auf 0,1 kg und 1 mm; **Vergleich mit dem Beladebeispiel eines echten Flughandbuchs durch Rene offen** |
| Beladung je Flug über Commands, Urteil mit Betrag jeder Überschreitung (`ofd_core::loading`) | erledigt (WB-002, WB-003) |
| Zeile „Masse und Schwerpunkt“ in „Bereit zum Flug“ | erledigt (BRF-003) |
| Eigene Checklisten je Flugzeug, normal und Notfall; Haken je Flug (`ofd_flight::checklist`, `ofd_core::checklists`) | erledigt (CHK-001, CHK-002); am 1.12.2026 im Simulator im Bereich Fliegen abgehakt, **am echten iPad noch nicht gesehen** |
| Schwellen für Abheben und Aufsetzen aus der Mindestgeschwindigkeit des Flugzeugs | erledigt (PHASE-011) |
| Programm `ofd`: `plan` und `brief` mit Flugzeugdatei, neue Befehle `wb` und `checklist` | erledigt (CLI-009) |
| iPad-App: Flugzeug mit Steig- und Sinkflug, Beladeblatt und Checklisten; Abschnitt „Masse und Schwerpunkt“ mit Hüllkurve in der Spalte „Planen“; Checklisten beim Planen und im Flug; geplanter Verlauf im Höhenprofil | gebaut und am 1.12.2026 im Simulator auf Renes Mac geprüft, ohne Übersetzungsfehler; was zu sehen war und was auffiel, steht in [flugzeug-m9.md](flugzeug-m9.md). Dabei behoben: überlappende Schrift in der Hüllkurve, Autokorrektur in den Namen von Checklisten und Stationen. Seit dem 1.12.2026 auf Renes iPad installiert (über die vorhandene App, Flugzeuge und Pakete sind erhalten); dort von hier aus nicht gestartet, weil das iPad gesperrt war. Rene hat am 2.12.2026 bestätigt: Seine Flugzeuge (DA20, „Mein Flugzeug“) sind nach M9 noch da |

`cargo xtask ci` ist grün (1.12.2026, auch auf dem letzten Stand des Pull Requests).

Was M9 bewusst nicht hat: Checklisten, die zur Flugphase von selbst erscheinen; eine Steigtabelle je Höhe und Temperatur; Hüllkurven als Moment über Masse; Start- und Landestrecken. Die vier Testprofile aus M7c haben noch keine Angaben der Stufe 2.

Nächster Schritt nach M9: M10 NOTAMs und Sperrgebiete; begonnen am 2.12.2026, siehe oben.

## M8 Wetter und Verkehr (in `main` seit dem 1.12.2026, Pull Request 24; Probe mit echtem Empfänger offen)

Abnahmekriterium: METAR und TAF auf der Karte, DWD-Radar, Verkehr von Stratux und FLARM mit relativer Höhe. Gebaut im Kern, im Programm `ofd` und in der App; was am Bildschirm zu sehen ist und was offen bleibt, steht in [wetter-verkehr-m8.md](wetter-verkehr-m8.md), die Festlegungen in [decisions/0009](decisions/0009-wetter-und-verkehr.md). `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert. Das QNH aus dem METAR geht in Warnungen und Planung ein; Rene hat sich die Regel am 1.12.2026 erklären lassen und den Pull Request danach freigegeben.

| Punkt | Stand |
| --- | --- |
| METAR und TAF lesen, auch verstümmelte, ohne Absturz (`ofd-wx`) | erledigt (WX-001): alle 68 METAR und 55 TAF vom 1.12.2026 ohne unbekannte Gruppe |
| Flugkategorie nach FAA, Alter der Meldung, veraltet nach 90 Minuten | erledigt (WX-002, WX-003) |
| Wetter laden: Der Kern sagt, was wann zu laden ist, und wartet nach Fehlern und nach 429 länger; die letzten Meldungen überstehen einen Neustart (`ofd_core::weather`) | erledigt (WX-005) |
| Wetter am Flugplatz im Wortlaut und gelesen, sonst die nächste Station bis 50 NM | erledigt (WX-006) |
| Stationen auf der Karte in der Farbe der Flugkategorie | erledigt im Kern (WX-007), in der App gebaut |
| QNH aus dem METAR der nächsten Station, Eingabe geht vor | erledigt im Kern (WX-008); **Durchsicht durch Rene offen** |
| Gegen- und Seitenwind je Piste, TAF zur geplanten Ankunft | erledigt (WX-009, WX-010) |
| Niederschlagsradar des DWD als Schicht mit Zeit und Quelle | erledigt im Kern (WX-011), in der App gebaut und im Simulator gesehen |
| Zeile „Wetter“ in „Bereit zum Flug“ | erledigt (BRF-002) |
| GDL90 und FLARM-NMEA lesen (`ofd-traffic`) | in Arbeit (TRF-001, TRF-002): nach Spezifikation und an nachgestellten Mitschnitten grün; **echte Mitschnitte fehlen** |
| Ziele mit `NoTrack`: gezeigt ohne Kennung, nie gespeichert | in Arbeit (TRF-003): weicht vom Kriterium ab; **Renes Antwort offen** |
| Verkehrsbild mit Entfernung, Peilung, relativer Höhe; Empfänger mit Zustand; Position vom Empfänger; Ziele auf der Karte | erledigt im Kern (TRF-004 bis TRF-007), in der App gebaut und im Simulator mit den nachgestellten Mitschnitten gesehen |
| Programm `ofd`: `wx` und `traffic` | erledigt (CLI-008) |
| iPad-App: Wetter laden, Stationen und Radar auf der Karte, Wetter im Blatt des Flugplatzes, QNH mit Station, Empfänger im WLAN, Ziele auf der Karte, Abschnitte „Wetter“ und „Verkehrsempfänger“ im Bildschirm „Daten“ | gebaut und am 1.12.2026 im Simulator auf Renes Mac geprüft; was zu sehen war und was auffiel, steht in [wetter-verkehr-m8.md](wetter-verkehr-m8.md). Seit dem 1.12.2026 auch auf Renes iPad installiert |

Was M8 bewusst nicht hat: eine eigene Kollisionswarnung, SIGMET, einen eigenen Server für das Wetter, Wetter außerhalb des Rechtecks um Deutschland, die Druckhöhe des Empfängers in den Luftraumwarnungen.

## M7c Flug und Flugzeug (in `main` seit dem 1.12.2026, Pull Request 22, von Rene am selben Tag auf dem iPad ausprobiert)

Abnahmekriterium: Ein Flug lässt sich mit einem gewählten Flugzeug planen, ohne eine Leistungszahl zu tippen; die App sagt, ob Kraftstoff und Tageslicht reichen; ein Wechsel des Flugzeugs rechnet alles neu; die bisherigen Eingaben sind als erstes Profil erhalten. Gebaut und im Simulator geprüft; Bilder und Ergebnisse stehen in [flug-m7c.md](flug-m7c.md), die Festlegungen in [decisions/0008](decisions/0008-flug-und-flugzeug.md). `ofd-geo` hat ein neues Modul `sun`, eine Crate mit Review-Pflicht; Rene hat Pull Request 22 am 1.12.2026 freigegeben. `ofd-units` und `ofd-alerts` sind unverändert.

| Punkt | Stand |
| --- | --- |
| Flugzeugprofil: anlegen, ändern, duplizieren, löschen; außer dem Namen ist jede Angabe freiwillig (`ofd_flight::aircraft`, `ofd_core::flights`) | erledigt (ACFT-001) |
| Flugzeug wählen: Navlog und Kraftstoff kommen aus dem Flugzeug, ein Wechsel rechnet neu, ohne Flugzeug kein Navlog; `plan.parameters` entfällt | erledigt (ACFT-003) |
| Die Eingaben von vor M7c werden zum ersten Flugzeug und zum ersten Flug | erledigt (ACFT-004), im Simulator mit den Einstellungen aus M7b gesehen |
| Einheit der Geschwindigkeit folgt dem Flugzeug (kt oder km/h) | erledigt (ACFT-005) |
| Der Flug: Flugzeug, Route, Höhe, Abflugzeit, Kraftstoff an Bord, Wind, Reserve; „Meine Flüge“ mit „Noch einmal fliegen“ und „Rückflug“ | erledigt (PLN-006) |
| Urteil zum Kraftstoff: reicht, reicht nur mit Griff in die Reserve, reicht nicht; Rest an jedem Wegpunkt (`ofd_flight::fuelplan`) | erledigt (FUEL-001) |
| Kraftstoff im Flug: Uhrzeiten „Reserve ab“ und „reicht bis“ ab dem Abheben, nur mit Angabe des Piloten | erledigt (FUEL-002), im simulierten Flug gesehen |
| Abflugzeit und Tageslicht: Sonnenuntergang und Ende der bürgerlichen Dämmerung am Ziel (`ofd_geo::sun`) | erledigt (PLN-007): 600 Fälle gegen eine unabhängige Rechnung, größte Abweichung 4,6 s |
| Frequenzen in Flugreihenfolge (`ofd_core::frequencies`) | erledigt (PLN-008), mit den echten Daten; ungeprüft gegen das Luftfahrthandbuch |
| Zeile zeigt Ort auf der Karte: Luftraum leuchtet auf, Karte springt zu Wegpunkt, Leg, Flugplatz (`ofd_core::focus`) | erledigt im Kern und im Simulator (PLN-009). Rene hat M7c am 1.12.2026 auf dem iPad ausprobiert („ich habe es getestet, sieht alles gut aus“); die einzelnen Punkte hat er nicht eigens bestätigt |
| Liste „Bereit zum Flug“: fünf Zeilen, vier Zustände, kein Gesamturteil (`ofd_core::briefing`) | erledigt (BRF-001) |
| Zielplatz in der Zeile „Nächste Zone“ kurz vor dem Ziel | erledigt (PHASE-010, aus M7b verschoben) |
| Programm `ofd`: `plan` mit Flugzeug, Kraftstoff, Tageslicht und Frequenzen; neuer Befehl `brief` | erledigt, mit den veröffentlichten Paketen ausprobiert |
| iPad-App: Flugzeuge, Meine Flüge, Spalte „Flug planen“, Tipp auf Zeilen, Kraftstoff und Zielplatz im Flug | gebaut, läuft im Simulator |
| Vier erste Testprofile: DA 20-A1, DA 40-180, Cessna 152, Cessna 172 N (`fixtures/aircraft/profiles-vorschlag.json`) | vorgeschlagen; **Prüfung gegen die Flughandbücher durch Rene offen** |

Was M7c bewusst nicht hat: Steig- und Sinkflug im Navlog, Masse und Schwerpunkt, Checklisten (M9); Wetter in „Bereit zum Flug“ (M8); die Route im Flug bearbeiten; die Zeile „Nächste Zone“ entlang der Route. Zu den beiden letzten hat Rene am 30.11.2026 nichts anderes gesagt; es bleibt beim Stand aus M7b.

## M7b Bereiche nach Flugphase (gebaut am 30.11.2026, Pull Request 21 von Rene am selben Tag zum Mergen freigegeben)

Abnahmekriterium: App in drei Bereichen (Planen, Fliegen, Nach dem Flug); Wechsel nach Fliegen beim Losrollen, heraus nur per Tipp; Zeile „Nächste Zone“ mit Rufname und Frequenz; simulierte Flüge mit Platzrunde und Touch-and-go ohne falschen Wechsel. Gebaut und im Simulator geprüft; Bilder und Ergebnisse stehen in [bereiche-m7b.md](bereiche-m7b.md), die Festlegungen in [decisions/0007](decisions/0007-bereiche-nach-flugphase.md). `ofd-units`, `ofd-geo` und `ofd-alerts` sind unverändert.

| Punkt | Stand |
| --- | --- |
| Bereich als Zustand im Kern, Wechsel über `phase.set`, übersteht einen Neustart (`ofd_core::phase`) | erledigt (PHASE-001) |
| Losrollen erkennen und nach Fliegen wechseln; Gehen und Sprünge der Ortung wechseln nichts (`ofd_flight::flightstate`) | erledigt (PHASE-002) |
| Nie von selbst aus Fliegen: Platzrunde, Touch-and-go, Zwischenstopp, Ausfall der Position; „Flug beenden“ nach zwei Minuten Stillstand | erledigt (PHASE-003) |
| Abheben und Aufsetzen über die Höhe über Grund, Block- und Flugzeit, Strecke (`ofd_flight::flightlog`) | erledigt für simulierte Flüge (PHASE-004), auch mit dem veröffentlichten Geländepaket; ohne Gelände nur über die Geschwindigkeit |
| Der Bereich ändert keine Warnung | erledigt (PHASE-005) |
| Was jeder Bereich zeigt, als Tabelle im Kern; Rückfrage beim Verlassen von Fliegen in Bewegung | erledigt im Kern und in der App (PHASE-006), im Simulator geprüft. Rene hat den simulierten Flug am 30.11.2026 ausprobiert: Die Funktionen sind gut, der Bildschirm im Flug ist ihm zu voll (siehe „UX-Aufräumen“ unter den offenen Punkten). Die einzelnen Punkte von PHASE-006 hat er nicht eigens bestätigt |
| Zeile „Nächste Zone“: Luftraum voraus mit Zeit, Rufname und Frequenz, sonst der Luftraum, in dem das Flugzeug ist, sonst FIS (`ofd_core::next_zone`) | erledigt (PHASE-008), mit den echten Daten; Frequenzen ungeprüft gegen das Luftfahrthandbuch |
| Nach dem Flug: Flugzeit, Blockzeit, Strecke, Landungen | erledigt (PHASE-009) |
| Simulation eines ganzen Flugs von Stand zu Stand, ohne Route zwei Platzrunden in Schönhagen mit Touch-and-go | erledigt (SIM-002): Command `position.simulate.flight`, in der App „Ganzen Flug simulieren“ im Bildschirm „Daten“ |
| Programm `ofd fly`: simuliert einen ganzen Flug und nennt Bereiche, Abheben, Aufsetzen, nächste Zone, Warnungen und Zeiten | erledigt (CLI-007) |
| iPad-App: Umschalter oben links, Spalte „Route planen“ mit „Flug starten“, im Flug Datenleiste mit Flugzeit, nächste Zone, Navlog zum Lesen, QNH über die Datenleiste, „Flug beenden“, Zusammenfassung | gebaut, läuft im Simulator |

Was M7b bewusst nicht hat: den Wechsel der Zeile auf den Zielplatz kurz vor dem Ziel (passt zu M7c), den geflogenen Track, Logbuch und Export (M11, M12), eine Liste der Flüge. Die Bedienung ist auf das Nötige beschränkt.

## M7 Warnungen und Profil (in `main` seit dem 29.11.2026, Pakete in Schema 3 veröffentlicht, am 30.11.2026 von Rene auf dem iPad geprobt)

Abnahmekriterium: Luftraum-Vorausschau mit drei Stufen und Ton, Vertikalprofil; Simulatorflüge ohne Fehlalarm. Gebaut und im Simulator geprüft; Bilder und Ergebnisse stehen in [warnungen-m7.md](warnungen-m7.md), die Festlegungen in [decisions/0006](decisions/0006-luftraumwarnungen.md). `ofd-alerts` ist neu und gehört zu den Crates mit Review-Pflicht; Rene hat Pull Request 17 am 29.11.2026 freigegeben.

| Punkt | Stand |
| --- | --- |
| Vorausschau, drei Stufen, Haltezeit, Quittieren (`ofd-alerts`) | erledigt (ALR-001, ALR-002, ALR-003, ALR-005) |
| Welche Lufträume warnen und bis zu welcher Stufe | erledigt (ALR-006): 343 bis Warnung, 146 bis Vorsicht, 96 bis Hinweis, 179 nie; nur nach NOTAM aktive höchstens Vorsicht |
| Höhe gegen Höhengrenzen: Rot nur, wenn die Höhe sicher im Luftraum liegt; ohne Höhe, QNH oder Gelände höchstens Vorsicht mit Grund | erledigt (ALR-007) |
| Zwölf simulierte Flüge durch echte Lufträume gegen eine unabhängige Rechnung | erledigt (ALR-004): keine falsche und keine fehlende Warnung in 9042 Sekunden |
| Warnungen laufen mit jedem Fix, auch ohne Anzeige; Hintergrundortung und Ton in der App | erledigt (ALR-009): im Kern getestet, im Simulator mit App im Hintergrund geprüft, am 30.11.2026 von Rene auf dem iPad mit gesperrtem Bildschirm geprobt |
| Frequenzen der Lufträume aus openAIP im Datenmodell, Datenbank in Schema 3 | erledigt (PHASE-007, aus M7b vorgezogen): 361 Frequenzen an 349 Lufträumen; Schema 1 und 2 bleiben lesbar |
| Frequenz zur Warnung, in „Was ist hier“ und in der Liste der Route | erledigt (ALR-010): die Frequenz am Luftraum, sonst vor Kontrollzonen der Turm des Flugplatzes darin; 403 Lufträume mit Angabe |
| Neues Navigationsdatenpaket in Schema 3 (und Luftfahrtlayer mit derselben Version) | erledigt am 29.11.2026 (von Rene freigegeben): `navdata-de-2026-11-28.3` und `luftfahrtlayer-de-2026-11-28.3` gebaut, signiert, veröffentlicht, wieder geladen und geprüft; im Simulator nennt der Hinweis vor dem Luftraum D Dresden die Frequenz aus den Daten |
| Geplante Flughöhe und QNH: Der Planer ordnet die Lufträume danach | erledigt (PLN-005), im Programm `ofd` und in der Spalte „Planen“ |
| Vertikalprofil mit echtem Gelände, am Boden die Route, im Flug voraus | erledigt (PRF-001, PRF-002), im Simulator mit dem veröffentlichten Geländepaket gezeichnet |
| Abstand zum Gelände mit Zuschlag für zu niedrige Gipfel im Höhenmodell | erledigt (PRF-003), gegen Großglockner, Watzmann und Zugspitze nachgerechnet |
| Simulation fliegt die geplante Route; `ofd replay` spielt Flüge nach | erledigt (SIM-001, CLI-006) |
| iPad-App: Warnbanner in drei Farben, Quittieren mit einem Tipp, Ton, Grenze des Luftraums auf der Karte, Profil unten, Flughöhe und QNH beim Planen, Schwellen in „Daten“ | gebaut, läuft im Simulator |
| Probe auf dem iPad: Ton, gesperrter Bildschirm, Höhe des echten Empfängers | erledigt am 30.11.2026 mit dem simulierten Flug: „Ja, Ton kam, hat alles funktioniert“ (Meldung von Rene). Danach geändert: Mehrere quittierte Warnungen stehen zusammen in einer Zeile, weil sie untereinander die Karte zudeckten. Die Höhe des echten Empfängers und die Warnung in Bewegung hat noch niemand gesehen |

Was M7 bewusst nicht hat: Betriebszeiten und NOTAM-Aktivierung von Lufträumen (M10), barometrische Höhe (frühestens M8), Steig- und Sinkflug aus dem Flugzeugprofil (M9), Hindernisse im Profil, eine Geländewarnung im Flug, Sprachausgabe. Die Bedienung ist auf das Nötige beschränkt; die Gliederung in Bereiche kommt mit M7b.

## M6 Planen und Navlog (in `main` seit dem 29.11.2026, Pakete in Schema 2 veröffentlicht)

Abnahmekriterium: Route am Boden bauen, Navlog mit Wind und Kraftstoff, Direct-To, Nearest. Gebaut, im Simulator und von Rene auf dem iPad Air 4 geprüft; Bilder und Ergebnisse stehen in [planen-m6.md](planen-m6.md). Rene hat den Merge von Pull Request 13 am 29.11.2026 freigegeben.

| Punkt | Stand |
| --- | --- |
| Navlog im Kern: Kurs in der Mitte des Legs, Winddreieck, Zeit, Kraftstoff, Reserve (`ofd-flight`) | erledigt (FLT-001): zehn Legs gegen eine unabhängige Rechnung, Abweichung unter 0,01° und 0,1 s |
| Suche über Kennung und Namen: Flugplätze, Funkfeuer, Meldepunkte | erledigt (PLN-001) |
| Route Schritt für Schritt bearbeiten, Einrasten auf benannte Punkte, Gummiband auf der Karte | erledigt (PLN-002, PLN-003), im Simulator geprüft |
| Route sichern und wiederherstellen, auch über neue Daten hinweg | erledigt (PLN-004) |
| Direct-To und nächste Flugplätze, Führung zum nächsten Wegpunkt in der Datenleiste | erledigt (FLT-002, FLT-005), im Simulator in zwei Tipps |
| Flugplatzinfos: Pisten, Frequenzen, Höhe | erledigt (APT-001); Platzrunden haben weiter keine Quelle |
| Meldepunkte kennen ihren Flugplatz; Datenbank in Schema 2, Schema 1 bleibt lesbar | erledigt (NAV-015) |
| Programm `ofd`: `plan` mit Navlog, `search`, `nearest`, `airport` | erledigt |
| iPad-App: Spalte „Planen“, Schaltfläche „Nearest“, Flugplatzinfos, Aktionen in „Was ist hier“ | gebaut, läuft im Simulator |
| Neues Navigationsdatenpaket in Schema 2 (und Luftfahrtlayer mit derselben Version) | erledigt am 29.11.2026 (von Rene freigegeben): `navdata-de-2026-11-28.2` und `luftfahrtlayer-de-2026-11-28.2` aus demselben openAIP-Export gebaut, signiert, veröffentlicht, wieder geladen und geprüft. Im Simulator über „Daten“ aktualisiert: Die Suche nennt zu jedem Meldepunkt den Flugplatz, und die Route blieb beim Wechsel der Daten stehen |
| Probe auf dem iPad: Suche, Route, Navlog, Gummiband, Nearest, Flugplatzinfos | erledigt am 29.11.2026: „funktioniert alles einwandfrei“ (Meldung von Rene) |

Was M6 bewusst noch nicht hat: Abgleich der Lufträume mit einer Flughöhe und Vertikalprofil (M7), Flugzeugprofile mit Steig- und Sinkflug (M9), Wind je Höhe und Leg (M11), mehrere Etappen (M11). Die Track-Aufzeichnung (FLT-003) stand in `parity.md` unter M5 bis M6; laut Fahrplan gehört sie zu M12 und steht jetzt dort.

## M5 Moving Map (in `main` seit dem 29.11.2026, Blick auf die Lufträume offen)

Abnahmekriterium: iPad-App mit Karte, eigener Position, Track-up, „Was ist hier“, Tag- und Nachttheme. Die App läuft im Simulator und auf Renes iPad Air 4 mit den veröffentlichten Paketen; Bilder und Ergebnisse stehen in [karte-m5.md](karte-m5.md). Rene hat den Merge von Pull Request 11 am 29.11.2026 freigegeben. Abgenommen ist M5, wenn er die Darstellung der Lufträume gegen die ICAO-Karte gehalten hat.

| Punkt | Stand |
| --- | --- |
| Eigene Position im Kern: Fixe annehmen, Verlust nach 1,8 s ohne neuen Fix, Hochrechnen zwischen zwei Fixen (`ofd-flight`, `ofd-core`) | erledigt (MAP-004) |
| Ausrichtung nach Kurs oder Norden, Farbschema, Folgen der Position als Commands | erledigt im Kern und im Simulator; die Beschriftung fehlt noch (MAP-002) |
| „Was ist hier“: Lufträume mit Grenzen, Flugplatz, Weg von der eigenen Position, Geländehöhe | erledigt (MAP-003) |
| Datenstand, Quellen und Hinweise zu fehlenden, veralteten oder abgelehnten Paketen in jeder Anzeige | erledigt (MAP-005) |
| Pakete laden: Liste der Releases lesen, Schritte für den Download, Teile zusammensetzen, prüfen, in einem Schritt einrichten | erledigt (MAP-007); im Simulator alle vier Pakete von GitHub geladen |
| Kartenstil für Tag und Nacht aus dem Kern (`ofd_core::mapstyle`) | erledigt im Simulator (MAP-006) |
| Geländeschummerung: `ofd-pipeline relief` rechnet Höhenkacheln (Terrarium, PMTiles) aus Copernicus DEM | erledigt: 107 MB für DE, als fünftes Paket `schummerung-de-2026-11-29.1` am 29.11.2026 veröffentlicht (von Rene freigegeben), wieder geladen und geprüft |
| Schriften für die Beschriftung | erledigt: Noto Sans (SIL Open Font License) liegt in `apps/ios/App/Resources/Schriften`, von Rene am 29.11.2026 freigegeben; Herkunft und Lizenz stehen dort |
| iPad-App `apps/ios`: Karte, Datenleiste, Hinweise, „Was ist hier“, Bildschirm „Daten“ mit Quellen | gebaut, läuft im Simulator; die Spike-App aus M1 ist ersetzt |
| iOS-Build in der CI, nur bei Änderungen an App, `ofd-ffi` oder `ofd-core` | erledigt (MAP-008): Job in `.github/workflows/ios.yml`, auf GitHub grün in dreieinhalb Minuten statt der befürchteten zehn bis fünfzehn. Pflicht-Check ist er nicht, weil er nicht bei jedem Pull Request läuft |
| Probe auf dem iPad: Flugmodus, Empfänger im Stand und in Bewegung, Bedienung | erledigt am 29.11.2026 bis auf die Bewegung: Pakete auf dem Gerät geladen und geprüft, Karte steht und bleibt im Flugmodus vollständig, Position mit Satellitenempfang dauerhaft richtig (Meldungen von Rene). Die Pfeilspitze in Bewegung hat mit dem echten Empfänger noch niemand gesehen |
| Blick eines Menschen auf die Darstellung der Lufträume gegen die ICAO-Karte | offen |

Was M5 bewusst noch nicht hatte: Suche, Route auf der Karte, Direct-To, Nearest und Flugplatzinfos (mit M6 gebaut), Warnungen (M7), Hintergrundortung bei gesperrtem Bildschirm (kommt mit den Warnungen, M7). Seit M6 nennt „Was ist hier“ den Flugplatz, das Funkfeuer oder den Meldepunkt unter dem Finger; Hindernisse stehen dort noch nicht.

## M4 Headless-Planer (gebaut am 29.11.2026, Prüfung gegen die Karte offen)

Abnahmekriterium: `ofd-cli` plant eine Route durch Deutschland und listet alle durchflogenen Lufträume mit korrekten Grenzen.

```
cargo run --release -p ofd-cli -- plan --data <navdata-paket> EDAZ EDDC
```

| Punkt | Stand |
| --- | --- |
| Route aus Wegpunkten mit Legs, Länge und rechtweisendem Kurs (`ofd-flight`) | erledigt (FLT-004) |
| Flugplatz über die ICAO-Kennung, Lufträume entlang der Route (`ofd-navdata`) | erledigt (NAV-013, NAV-014) |
| Commands im Kern: `route.plan` und `data.describe`; der Kern öffnet nur signierte Pakete | erledigt (CLI-002, NAV-006) |
| Programm `ofd plan` und `ofd data`, jede Ausgabe mit Quelle und Datenstand | erledigt (CLI-001, CLI-003, CLI-004) |
| Vergleich mit einer unabhängigen Rechnung | erledigt: sieben Routen, 249 Lufträume, größte Abweichung 0,12 m |
| Prüfung durch einen Menschen gegen die ICAO-Karte | offen, läuft über die 20 Fälle von GEO-004: Der Planer findet jeden dieser Fälle mit denselben Punkten |

Was der Planer bewusst noch nicht tut: Er filtert nicht nach Flughöhe. Aufgeführt wird jeder Luftraum, dessen seitliche Grenze die Route kreuzt, mit seinen Höhengrenzen. Ob eine Flughöhe einen Luftraum berührt, hängt von QNH und Gelände ab und kommt mit dem Vertikalprofil (M7). Wegpunkte sind ICAO-Kennungen oder Koordinaten; Meldepunkte und Funkfeuer als Wegpunkte kommen mit dem Planen in der App (M6).

## M3 Datenpipeline Deutschland (abgeschlossen am 29.11.2026)

Abnahmekriterium: Paket mit Navdaten und Karte für DE, Prüfungen grün, signiert ausgeliefert. Erfüllt: Vier Pakete für DE (Navigationsdaten, Luftfahrtlayer, Basiskarte, Gelände) sind mit dem echten Schlüssel signiert und als Releases auf GitHub veröffentlicht, siehe [decisions/0004](decisions/0004-pakete-schluessel-und-ablage.md) und <https://github.com/openflightdeck/openflightdeck/releases>.

| Punkt | Stand |
| --- | --- |
| Gemeinsames Datenmodell mit Quelle, Kennung und Datenstand je Datensatz | erledigt |
| openAIP-Import (Lufträume, Flugplätze, Navaids, Hindernisse, Meldepunkte) | erledigt (NAV-001): Der echte Export für DE vom 28.11.2026 liegt als Testdaten im Repo und geht ohne Mangel durch. Nutzung mit openAIP geklärt, siehe [decisions/0003](decisions/0003-openaip-nutzung.md) |
| open-flightmaps-Import (Meldepunkte) | erledigt (NAV-002): 376 echte Meldepunkte für DE gehen ohne Mangel durch. open flightmaps dient als Gegenprobe zu openAIP, nicht als Quelle der Pakete; Nutzung unter einer Annahme, siehe [decisions/0005](decisions/0005-open-flightmaps.md). Platzrunden enthält der Export für DE nicht |
| Konfliktprotokoll zwischen zwei Quellen | erledigt (NAV-003), jetzt mit zwei echten Quellen: `ofd-pipeline compare` schreibt das Protokoll |
| Datenprüfungen, die die Veröffentlichung stoppen | erledigt (NAV-004) |
| SQLite mit R*Tree, „Was ist hier“ und Flugplätze im Umkreis | erledigt (NAV-005) |
| Signiertes Paket: Manifest, Ed25519-Signatur, SHA-256 je Datei | erledigt (NAV-006) |
| Echter Signaturschlüssel; die App vertraut nur ihm | erledigt: erzeugt am 29.11.2026, geheimer Teil in `~/.config/openflightdeck/pipeline.key` auf Renes Mac, öffentlicher Teil in `ofd_core::packages` |
| Paketbau als Programm `ofd-pipeline build`: einlesen, prüfen, Bericht, SQLite, Manifest, Signatur, Gegenprüfung | erledigt (NAV-007), Anleitung in `pipeline/README.md` |
| Pakete ausliefern | erledigt: Releases auf GitHub, kein eigener Server. Die Basiskarte liegt dort in drei Teilen (NAV-012), weil GitHub je Datei weniger als 2 GiB annimmt |
| Regelmäßiger Lauf ohne Mensch (Export abholen, bauen, veröffentlichen) | nach M12 verschoben (Beta, APP-005). Bis dahin baut ein Maintainer von Hand nach `pipeline/README.md` |
| Basiskarte aus OpenStreetMap als PMTiles | erledigt (NAV-009), lokal gebaut am 29.11.2026: 3,1 GB, Zoom 0 bis 14, Protokoll in [karte-m3.md](karte-m3.md) |
| Luftfahrtlayer als PMTiles | erledigt (NAV-008), lokal aus den echten Daten gebaut: 12,5 MB |
| Karte, Gelände und Navigationsdaten als getrennte signierte Pakete | erledigt (NAV-011), von Rene am 29.11.2026 so entschieden. Der Luftfahrtlayer ist ein viertes Paket, weil er mit den Navigationsdaten wechselt |
| Geländeschummerung als Kacheln, Schriften für Beschriftungen, Style-JSON | nach M5 verschoben (MAP-006), von Rene am 29.11.2026 so entschieden |
| Geländedatei aus Copernicus DEM als Quelle für `ofd_geo::TerrainModel` | erledigt (NAV-010), lokal für DE gerechnet: 95 MB, Zellen von 3 Bogensekunden |
| 20 echte Fälle für GEO-004, gegen die ICAO-Karte geprüft | Fälle gebaut und gerechnet (`fixtures/geo/route-airspace-de.json`), Test grün; **Prüfung gegen die ICAO-Karte durch Rene offen**, Prüfbogen: <https://claude.ai/artifact/S4v5Yi1mVu7LmB3n52B98y> |

## M2 Einheiten und Geometrie (in `main` seit 28.11.2026, GEO-004 noch offen)

Abnahmekriterium: `ofd-units` und `ofd-geo` mit Tests; Schnitt Route–Luftraum stimmt für 20 geprüfte Fixture-Fälle. Rene hat den Merge von Pull Request 1 am 28.11.2026 freigegeben. Abgenommen ist M2 erst, wenn auch GEO-004 mit geprüften Fällen belegt ist.

| Punkt | Stand |
| --- | --- |
| `ofd-units`: Höhe AMSL/AGL/FL, QNH, Kurs rechtweisend/missweisend, Missweisung, Distanz, Geschwindigkeit | erledigt, UNITS-001 bis 004 grün |
| `ofd-geo`: Distanz, Peilung, Zielpunkt auf WGS84 | erledigt, GEO-001 grün gegen GeographicLib |
| `ofd-geo`: Missweisung aus WMM2025 | erledigt, GEO-002 grün gegen die 100 amtlichen Prüfwerte und den NOAA-Rechner |
| `ofd-geo`: seitliche Grenze mit Kreisbögen, Höhengrenzen GND/AGL/AMSL/FL/UNL, Punkt in Luftraum | erledigt, GEO-003 grün |
| `ofd-geo`: Schnitt Route–Luftraum | Rechnung erledigt, 20 erfundene und 20 echte Fälle grün; **Prüfung der echten Fälle gegen die ICAO-Karte offen** (GEO-004) |
| `ofd-geo`: Vertikalprofil mit Gelände-Schnittstelle | erledigt, GEO-005 grün mit erfundenen Daten |
| `cargo xtask ci` führt jetzt auch die Beispiele in Doku-Kommentaren aus | erledigt |
| Festlegungen in `docs/decisions/0002-luftraumgeometrie.md` | mit Pull Request 1 übernommen |

## M1 Spike (abgenommen am 28.11.2026)

Abnahmekriterium: iPad zeigt eine lokale PMTiles-Karte mit Overlay aus Rust bei 10 Hz flüssig. Details und Messwerte in [spike-m1.md](spike-m1.md).

| Punkt | Stand |
| --- | --- |
| `ofd-ffi` mit UniFFI, simulierter Flug in `ofd_core::spike` | erledigt |
| `cargo xtask ios` (XCFramework, Swift Package `apps/ios/OFDCore`) | erledigt |
| `cargo xtask spike-tiles` (synthetische PMTiles-Testkarte) | erledigt |
| Spike-App `apps/ios` baut für Simulator und Gerät | erledigt |
| Messung im Simulator (10, 20, 60 Hz) | erledigt, flüssig, siehe spike-m1.md |
| Messung auf einem echten iPad (iPad Air 4) | erledigt, flüssig: p95 unter 1,8 ms, 56 bis 60 fps |
| macOS-Job in CI für den iOS-Build | nach M5 verschoben (MAP-008), von Rene am 29.11.2026 so entschieden: Der Job würde jeden Durchlauf von rund einer Minute auf geschätzt zehn bis fünfzehn verlängern und lohnt erst, wenn die eigentliche App entsteht. Bis dahin wird die App bei Bedarf lokal gebaut |

## M0 Fundament (abgeschlossen)

Abnahmekriterium: Repo, AGENTS.md, parity.md, `cargo xtask ci` grün in CI; Domains und GitHub-Organisation gesichert; openAIP-Freigabe angefragt.

| Punkt | Stand |
| --- | --- |
| GitHub-Organisation `openflightdeck` und Repository | erledigt |
| Lizenzdateien (MPL-2.0, MIT, Apache-2.0) und DCO | erledigt |
| AGENTS.md, CONTRIBUTING.md | erledigt |
| docs/STATUS.md, docs/parity.md | erledigt |
| Cargo-Workspace mit allen zehn Crates als Skelett | erledigt |
| `cargo xtask ci` (fmt, clippy, Tests, Schichten und Lizenzen) | erledigt, grün in CI |
| GitHub Actions: xtask ci, cargo-deny, DCO-Prüfung | erledigt, grün |
| Domains openflightdeck.com, .org, .app | erledigt, von Rene registriert (Meldung vom 29.11.2026) |
| Branch-Schutz für `main` | erledigt am 29.11.2026: Änderungen nur per Pull Request, Pflicht-Checks `cargo xtask ci`, `cargo deny` und `DCO Sign-off`, gilt auch für Admins, keine Force-Pushes. Ein erzwungenes Review für `ofd-units`, `ofd-geo` und `ofd-alerts` geht erst mit einem zweiten Konto, weil GitHub keine Freigabe des eigenen Pull Requests zulässt; bis dahin ist Renes Freigabe vor dem Merge das Review |
| openAIP: schriftliche Freigabe | erledigt, Antwort von openAIP am 29.11.2026 festgehalten in [decisions/0003](decisions/0003-openaip-nutzung.md). Ein API-Schlüssel ist vorerst nicht nötig: Die Pipeline arbeitet mit den täglichen Exportdateien |
| open flightmaps: Lizenztext | Anfrage ohne Antwort; Rene hat am 29.11.2026 entschieden, von einer Erlaubnis auszugehen. Festgehalten in [decisions/0005](decisions/0005-open-flightmaps.md) samt dem, was über die Lizenz bekannt ist |

## Nächste Schritte

1. M5 abnehmen: Es fehlt nur noch Renes Blick auf die Lufträume gegen die ICAO-Karte (zusammen mit GEO-004, sobald die Papierkarten da sind).
2. GEO-004 abschließen: Rene prüft die 20 echten Fälle mit dem Prüfbogen gegen die ICAO-Karte; danach wird die Prüfung in `fixtures/geo/route-airspace-de.json` eingetragen.
3. M7 ist in `main` und am 30.11.2026 von Rene auf dem iPad geprobt (Ton, Warnung bei gesperrtem Bildschirm, mit dem simulierten Flug). Offen bleibt die Probe in Bewegung mit dem echten Empfänger, bei Gelegenheit im Auto oder im Flug.
4. M7b, Bereiche nach Flugphase: gebaut am 30.11.2026, Pull Request 21 von Rene am selben Tag freigegeben, nachdem er den simulierten Flug ausprobiert hat. Offen bleibt die Probe in Bewegung, bei Gelegenheit im Auto oder im Flug: Wechselt die App beim Losrollen, stimmen Abheben und Aufsetzen? Dazu Renes Antwort auf drei Fragen: ob die Zeile „Nächste Zone“ mit Route der Route folgen soll, ob die Route im Flug mit Bestätigung bearbeitbar sein soll, und ob der Wechsel der Zeile auf den Zielplatz mit M7c kommt.
5. M7c, Flug und Flugzeug: in `main` seit dem 1.12.2026 (Pull Request 22), von Rene nach seiner Probe auf dem iPad freigegeben. Bei Rene liegt noch die Prüfung der vier Testprofile gegen die Flughandbücher. Die Baureihen hat er am 30.11.2026 genannt: DA 20 A1, DA 40-180, Cessna 172 N, dazu die Cessna 152. Profile legt jeder Nutzer selbst an; eine Liste von Mustern mit mitgelieferten Zahlen gibt es nicht.
6. M8, Wetter und Verkehr: in `main` seit dem 1.12.2026 (Pull Request 24), von Rene am selben Tag freigegeben; die App ist auf seinem iPad installiert. Bei Rene liegen: die Antwort zu Zielen mit `NoTrack` und die Probe mit einem echten Empfänger, sobald er einen hat. Von der Probe braucht es Mitschnitte für TRF-001 und TRF-002.
7. Danach M9, Flugzeug und Checklisten, auf Renes Wort.

Bei Rene liegt die Prüfung für GEO-004; die ICAO-Karten sind als Papiersatz bestellt. Der Signaturschlüssel der Pipeline ist in seinem Passwortmanager gesichert (Meldung vom 29.11.2026).

Vor der Beta (M12) zu entscheiden: unter welchem Apple-Entwicklerkonto die App erscheint. Rene will sie nicht über die Think Digital GmbH laufen lassen; eine eigene Mitgliedschaft als Einzelperson wäre nötig, weil TestFlight und App Store mit dem kostenlosen Konto nicht gehen. Offen ist dabei die Frage der Haftung des Herausgebers. Bis dahin reicht das kostenlose persönliche Team in `apps/ios/Local.xcconfig` (Builds laufen 7 Tage).

## Offene Punkte

- **Verkehr ist nur an nachgestellten Mitschnitten geprüft** (M8). Ein echter Stratux und ein echtes FLARM können sich anders verhalten: andere Ports, Rundsendungen statt gezielter Datagramme, eigene Sätze. Die Probe am Gerät klärt das; dabei auch, ob die App für den Empfang von Rundsendungen die Multicast-Berechtigung von Apple braucht und ob iOS den Zugriff auf das lokale Netzwerk wie erwartet erfragt.
- Das QNH aus dem METAR gilt bis 50 NM Entfernung und 90 Minuten Alter der Meldung und geht in Warnungen und Planung ein ([decisions/0009](decisions/0009-wetter-und-verkehr.md), Punkte 12 bis 15). Die Grenzen sind eine erste Setzung.
- Die Druckhöhe eines Verkehrsempfängers wäre die barometrische Quelle für die Luftraumwarnungen, die seit M7 fehlt. Sie geht noch nicht ein; das berührt `ofd-alerts`.
- Das Wetter kommt ohne eigenen Server direkt von aviationweather.gov, das Radarbild direkt vom Kartendienst des DWD. Für die Beta mit vielen Geräten ist neu zu prüfen, ob das reicht. SIGMET fehlen. Das Rechteck der Abfrage ist fest um Deutschland gelegt; Stationen der Nachbarländer stehen nicht auf der Karte, solange ihre Flugplätze nicht in den Paketen sind.
- Zu den NMEA-Sätzen von FLARM, nachgelesen am 1.12.2026: FLARM kennzeichnet seine Schnittstellenbeschreibung als vertraulich und bittet Entwickler, die seine Sätze lesen, um eine formlose Mitteilung. Gelesen werden nur die Sätze `PFLAU` und `PFLAA`, die öffentlich breit beschrieben sind. Ob Rene FLARM anschreibt, ist offen.
- Aus der Prüfung im Simulator (M8): Weit hineingezoomt verdeckt das Zeichen des Flugplatzes die Wetterscheibe fast ganz. Die Pistenrichtung von EDDB steht in den Daten als 064° rechtweisend, was eher zur missweisenden Richtung passt; zu prüfen gegen das Luftfahrthandbuch, weil der Wind je Piste damit rechnet. Seit Schritt 6 (UX-041) rechnet auch die Skizze im Blatt „Flugplatz“ damit; sie vergleicht Bezeichnung und Richtung und warnt ab 15 Grad Unterschied, was bei EDDB nicht greift, weil die Daten dort auch die Bezeichnungen 06 und 24 nennen. Ob das iPad die Position übernimmt, wenn ein Empfänger verstummt, ließ sich im Simulator nicht prüfen. Die geschätzte relative Höhe („ca.“) war auf der Karte nicht zu sehen, weil sie in den Mitschnitten nur ohne die eigenen Daten des Empfängers entsteht; sie ist durch Tests belegt.
- Der Test `nav_005_germany_what_is_here` misst Zeit: Die langsamste von 900 Abfragen muss unter 5 ms bleiben. Am 1.12.2026 war er im Cloud-Container in einem von sechs Läufen rot (5,4 ms), in den anderen grün. An M8 liegt das nicht, der Test und `ofd-navdata` sind unverändert; auf einer ausgelasteten Maschine kann er aber auch in der CI einmal rot werden. Ob die Grenze so bleibt oder der Test anders misst, ist zu entscheiden.
- Im Flug ist mit M8 ein Knopf („Radar“) und bis zu drei kleine Zeilen (Wetter, Radar, Verkehr) dazugekommen. Das gehört zum Aufräumen der Flugansicht.

- **UX-Aufräumen, später und unbedingt** (Rene, 30.11.2026, nach dem simulierten Flug mit M7b): Im Flug liegen zu viele Elemente auf der Karte, und das Wichtigste, die Karte selbst, kommt zu kurz. Er nennt: oben den Umschalter zwischen Planen, Fliegen und Nach dem Flug; darunter die Leiste mit den Flugwerten; darunter Ziel, Distanz, Peilung und Zeit; darunter die nächste Zone; dazu die Warnungen; unten rechts die Knöpfe; unten das Höhenprofil, das er „sehr cool und wichtig“ findet; und die Zeile mit den Quellen und Rechten. Das alles soll sinnvoll angeordnet und aufgeräumt werden. Auch die Simulation soll sich später anders einschalten und darstellen lassen. Jetzt gehen die Funktionen vor; das Aufräumen hat noch keinen Meilenstein und keine Zeile in `parity.md`. Was dabei nicht verschwinden darf: Warnungen, der Hinweis auf fehlende Position und Quelle und Stand der Daten (AGENTS.md, „Datenalter und Quelle sind immer sichtbar“).

- Die Schwellen des Flugzustands sind Startwerte (Losrollen über 10 kt für 5 s; Abheben ab 30 m über Grund; Aufsetzen unter 8 m über Grund; „Flug beenden“ nach 2 min Stillstand). Geprüft sind sie an simulierten Flügen, auch mit dem echten Gelände. Einen echten Flug und eine Fahrt im Auto hat noch niemand damit gemacht. Ein Auto zählt als rollendes Flugzeug und ohne Geländepaket ab 40 kt als fliegendes.
- Abheben und Aufsetzen brauchen für verlässliche Zeiten das Geländepaket und die Höhe des Empfängers. Am Zielplatz kann der Unterschied zwischen Empfänger und Höhenmodell anders sein als am Startplatz; dann erkennt der Kern die Landung erst, wenn das Flugzeug langsamer als 25 kt ist, und ein Touch-and-go dort womöglich nicht. Die Platzhöhe aus den Daten wäre eine zweite Quelle.
- Die Zeile „Nächste Zone“ folgt dem Kurs über Grund und nicht der geplanten Route, und sie vergleicht die Höhe im Augenblick. Wer in einen Luftraum hineinsteigt, bekommt die Warnung, aber vorher keine Zeile. Rene hat die Frage, ob sie der Route folgen soll, am 30.11.2026 nicht anders beantwortet; es bleibt dabei ([decisions/0007](decisions/0007-bereiche-nach-flugphase.md), Punkt 22). Den Blick entlang der Route liefert seit M7c die Liste der Frequenzen.
- Die simulierte Platzrunde in Schönhagen fliegt im Abflug auf die Kontrollzone Berlin zu und löst Hinweis und Vorsicht aus, bevor sie abdreht. Das ist richtig gerechnet (der Kurs führt hinein) und zeigt zugleich, dass die Vorausschau Kurven nicht kennt. Die Platzrundenhöhe von 1000 ft über dem Platz liegt genau an der Obergrenze der RMZ; die Zeile wechselt dort zwischen „In RMZ EDAZ“ und „Knapp über RMZ EDAZ“.
- Im Flug lässt sich die Route nicht bearbeiten, auch nicht mit Bestätigung, wie der Plan es vorsieht („Routeneingabe ohne Bestätigung“). Direct-To und „Zur Route“ nach einem Direct-To gibt es. Wer die Route im Flug ändern will, wechselt nach Planen. Auch dazu hat Rene am 30.11.2026 nichts anderes gesagt; es gehört zum Aufräumen der Bedienung.
- Die vier Testprofile in `fixtures/aircraft/profiles-vorschlag.json` sind runde Planungswerte, ohne Flughandbuch aufgeschrieben. Sie sind als ungeprüft gekennzeichnet (`human_verified: false`); Rene hält sie gegen die Handbücher seiner Flugzeuge. Die Tests hängen nicht daran, dass die Zahlen stimmen.
- Der Kraftstoff ist mit dem Verbrauch im Reiseflug über die Flugzeit des Navlogs gerechnet. Rollen, Steigflug und ein Ausweichplatz fehlen; das Urteil ist deshalb eher zu günstig, und es sagt, dass es gerechnet ist. Steig- und Sinkflug kommen mit M9.
- Die Zeiten der Sonne gelten für den mathematischen Horizont auf Meereshöhe. Im Gebirge und bei tiefem Stand kann es früher dunkel werden. Uhrzeiten stehen in der Ortszeit des Geräts mit der Weltzeit dahinter.
- Flugzeuge und Flüge liegen in den Einstellungen der App auf dem Gerät. Wird die App gelöscht, sind sie weg; ein Export oder Abgleich zwischen Geräten ist nicht gebaut („Profile als Datei teilen“ ist für die Zeit nach der Beta vorgemerkt).
- Die Meldungen der App zeigten seit M5 den Namen des Fehlertyps mit Klammern statt nur den Satz des Kerns. Mit M7c behoben (`Format.reason`); einen Test dafür gibt es nicht, weil die App keine eigenen Tests hat.
- Im Hochformat neben der offenen Spalte ist es für Datenleiste und Warnbanner eng. Die Datenleiste lässt dort die Flugzeit weg; das Warnbanner kürzt wie schon seit M7.

- Schroffe Alpengipfel sind im Höhenmodell von Copernicus zu niedrig (Großglockner 140 m, Watzmann 54 m, Zugspitze 12 m; Mittelgebirge stimmen auf wenige Meter). Seit M7 schlägt der Kern beim Abstand zum Gelände 30 % des Höhenunterschieds im Umkreis auf, höchstens 200 m; damit liegt das Gelände an den drei Gipfeln über dem wahren Wert, am Großglockner aber nur um 30 m. Drei Gipfel sind wenig; eine zweite Quelle für das Hochgebirge bleibt ein Thema. Messwerte in [karte-m3.md](karte-m3.md) und [warnungen-m7.md](warnungen-m7.md).
- Die Warnungen vergleichen die Höhe aus dem Satellitenempfänger mit Grenzen, die nach dem Höhenmesser geflogen werden. Rot wird es nur, wenn die Höhe im Luftraum liegt; 200 ft darüber und darunter gilt Vorsicht. Wie weit beide Höhen im Flug auseinanderliegen, zeigen erst die Testflüge; eine barometrische Quelle (Gerät oder Verkehrsempfänger) wäre der nächste Schritt.
- Lufträume, die nur nach NOTAM, auf Anfrage oder bei Bedarf aktiv sind, warnen höchstens mit Vorsicht (31 Beschränkungsgebiete in DE). Ob sie aktiv sind, weiß der Kern erst mit M10.
- Über Schönhagen liegt in den Daten von openAIP das Beschränkungsgebiet ED-R12A (GND bis 3500 ft, „MON-FRI+“). Die Simulation ohne Route kreist darin; es steht dann als quittierte Zeile da. Ob das Gebiet so besteht, gehört zum Blick auf die ICAO-Karte.
- Hindernisse fehlen im Vertikalprofil und im Abstand zum Gelände; beides sagt das ausdrücklich. Vier von fünf Hindernissen im Bestand haben keine Höhenangabe.
- Eine Geländewarnung im Flug gibt es nicht; sie steht nicht im Umfang des MVP. Das Profil zeigt im Flug das Gelände voraus und nennt den geringsten Abstand. Ob sie dazukommen soll, ist eine Frage an Rene.
- Die App fragt seit M7 beim ersten Start, ob sie Mitteilungen senden darf (für die Warnung bei gesperrtem Bildschirm), und meldet Hintergrundortung an. Für den App Store braucht beides später eine Begründung.
- openAIP führt mehrere Hubschrauberlandeplätze mit einer Platzhalter-Höhe von 35 m. Ein Abgleich von Platzhöhe und Gelände wäre eine sinnvolle weitere Datenprüfung.
- Karte, Höhenmodell, Geländedatei und die fertigen Pakete (`pakete/`) liegen auf Renes Mac in `~/Code/openflightdeck-daten` (rund 15 GB), außerhalb des Repositorys. Die Luftfahrtlayer dort stammen aus dem echten openAIP-Export; weitergeben darf man sie nur mit Namensnennung und unter CC BY-NC 4.0.
- Die Paket-Releases liegen im selben Repository wie der Code und sind als Vorabversion markiert. Kommen später App-Releases dazu, lohnt ein Blick, ob die Daten in ein eigenes Repository umziehen.
- Die Zoomstufen, ab denen Luftfahrtobjekte erscheinen, sind eine erste Setzung in `pipeline/src/layers.rs`. Die Symbolik-Spezifikation legt sie später fest.
- `rust-version` im Workspace ist von 1.85 auf 1.89 gestiegen: Erst `rusqlite` ab 0.41 bringt ein SQLite ohne die Lücke RUSTSEC-2026-0459 mit, und das verlangt Rust 1.89.
- Aus der Antwort von openAIP folgt für später: Die App soll openAIP sichtbar als Quelle nennen (Credits und Datenstand auf der Karte). Gewünscht ist außerdem ein Link vom Datensatz zum Eintrag bei openAIP; die Kennung dafür ist im Modell, der Link ist noch nicht gebaut. Ein Abruf über die API müsste die Antwort 429 behandeln.
- Was der Lauf mit dem echten Export für DE vom 28.11.2026 gezeigt hat: Kein Luftraum hat Löcher oder mehrere Teilflächen, die höchste Obergrenze ist FL660, „unbegrenzt“ kommt nicht vor. Rund vier von fünf Hindernissen haben keine Höhenangabe (meist Windkraftanlagen aus OpenStreetMap); sie bleiben mit unbekannter Höhe im Bestand. Acht Lufträume sind befristet.
- Betriebszeiten von Lufträumen je Wochentag (`hoursOfOperation`) sind noch nicht im Modell. Ein Luftraum gilt innerhalb seiner Befristung als durchgehend aktiv; das ist die vorsichtige Seite, zeigt aber mehr an als nötig.
- Die Meldepunkte von openAIP und open flightmaps widersprechen sich häufig: Von 238 gemeinsamen Punkten liegen 142 mehr als 100 m auseinander, 6 mehr als 1 km, einer 7,4 km; bei 6 ist strittig, ob sie Pflicht sind. In die Pakete geht openAIP ([decisions/0005](decisions/0005-open-flightmaps.md)). Welche Angabe stimmt, klärt nur ein Abgleich mit dem Luftfahrthandbuch (AIP VFR); bis dahin sind Meldepunkte in der App mit Vorsicht zu lesen. Das Protokoll des Vergleichs liegt auf Renes Mac in `~/Code/openflightdeck-daten/ofm/2612/meldepunkte-vergleich.txt`.
- Vorgemerkt für später, erst nach einer Antwort von open flightmaps (Rene, 29.11.2026): deren 249 Naturschutzgebiete als Lufträume, Rollwege und Vorfelder je Flugplatz und die fertige VFR-Karte 1:500 000. Im MVP bleibt openAIP die einzige Quelle der Pakete.
- Lufträume tragen seit M7 ihre Frequenzen aus openAIP im Datenmodell (PHASE-007, auf Renes Wunsch vorgezogen): 361 Frequenzen an 349 der 764 Lufträume für DE, bei allen 55 TMZ, allen 31 RMZ, allen 13 FIS-Sektoren und 59 von 158 TMA, aber nur bei 4 von 63 CTR. Bei den übrigen Kontrollzonen nimmt die Warnung den Turm des Flugplatzes darin, nach der Regel in `ofd_core::alerting::contact_for`. Wofür eine Frequenz am Luftraum dient, sagt die Quelle nicht; bei 84 fehlt der Rufname. Gegen das Luftfahrthandbuch hat die Angaben noch niemand gehalten.
- Ideen von Rene für die Bedienung beim Planen (29.11.2026): Ein Tipp auf einen Luftraum in der Liste lässt ihn auf der Karte aufleuchten, ein Tipp auf einen Wegpunkt springt auf der Karte dorthin. Beides ist mit M7c gebaut (PLN-009). Sonst gilt weiter: In der ersten Phase gehen Funktionen vor; die Bedienung wird danach verfeinert.
- Aus dem Vorschlag vom 30.11.2026 sind für die Meilensteine nach M7c weitere Ideen eingeordnet, aber noch nicht beschlossen und noch ohne Zeile in `parity.md`: QNH aus dem METAR der nächsten Station und Gegen- und Seitenwind je Piste am Ziel (M8); Checklisten, die zur Flugphase von selbst angeboten werden, Wahl der Flughöhe im Profilbild und Plätze, die zum Flugzeug passen (M9); ein Profil, das aus getankten Litern und geflogenen Zeiten lernt (M11). Für die Zeit nach der Beta vorgemerkt: Gleitbereich bei Motorausfall, Vorschlag einer Route um einen Luftraum herum, Profile als Datei teilen.
- Was openAIP für „Plätze, die zum Flugzeug passen“ hergibt (Export für DE vom 28.11.2026): verfügbare Start- und Landestrecke bei 1897 und 1904 von 1917 Pisten, Belag bei allen, das Kennzeichen „Anmeldung nötig“ bei jedem der 1369 Plätze, Kraftstoffsorten bei 243, Öffnungszeiten bei 10. Im Modell ist davon bisher nur der Belag.
- Anflug- und Platzrundenkarten (Wunsch von Rene, 29.11.2026: Die Karte des Platzes öffnet sich, wenn man ihn antippt oder sich dem Ziel nähert). Stand der Quelle, nachgelesen am 29.11.2026: Die DFS stellt die AIP VFR ohne Zugangsbeschränkung online (<https://aip.dfs.de/basicVFR/>, zum Ansehen im Browser). Die Nutzungsbedingungen des AIS-Portals (<https://ais.dfs.de/pilotservice/service/information/disclaimer/disclaimer.jsp>, Stand 1.8.2023) schützen das Kartenmaterial urheberrechtlich und erlauben ohne schriftliche Zustimmung der DFS weder gewerbliche Nutzung noch automatisierten Abruf, Vervielfältigung oder die Verwendung auf fremden Seiten. Einbauen dürfen wir die Karten also nur mit einer schriftlichen Erlaubnis der DFS. Ohne Erlaubnis bliebe höchstens ein Verweis, der die Seite der DFS im Browser öffnet; ob es dafür feste Adressen je Flugplatz gibt, ist nicht geprüft. Woher SkyDemon seine Karten für Deutschland hat, steht auf deren Seiten nicht; genannt sind nur „Luftfahrthandbücher und andere amtliche Quellen“.
- Für Platzrunden gibt es noch keine Quelle (APT-001): Weder openAIP noch der Export von open flightmaps für DE enthält sie. openAIP nennt je Piste, auf welcher Seite die Platzrunde liegt (`turnDirection`), dazu verfügbare Start- und Landestrecken; beides ist noch nicht im Modell.
- Meldepunkte tragen seit M6 ihren Flugplatz (NAV-015). Das Kürzel, das open flightmaps zusätzlich kennt (etwa „N2“), ist nicht im Modell; openAIP hat es nicht.
- Die Datenbank der Navigationsdaten hat seit M7 Schema 3 (Frequenzen am Luftraum), seit M6 Schema 2. Die App liest weiter Schema 1 und 2; eine ältere Fassung der App lehnt ein Paket in Schema 3 ab. Wer ein neues Paket veröffentlicht, muss deshalb zuerst die neue App verteilt haben. Die Pakete `…-2026-11-28.3` (Schema 3) sind seit dem 29.11.2026 veröffentlicht. Mit den älteren Paketen `…-2026-11-28.2` (Schema 2) läuft M7 auch, aber ohne die Frequenzen am Luftraum.
- Die Liste der nächsten Flugplätze lässt geschlossene Plätze, Hubschrauberlandeplätze und Wasserflugplätze weg. Ob UL-Gelände und Segelfluggelände für jedes Flugzeug dazugehören sollen, hängt vom Flugzeugprofil ab. Die Art des Flugzeugs steht seit M7c im Profil (freiwillig); welche Art welche Plätze sieht, ist mit Rene festzulegen und hat noch keine Zeile in `parity.md`.
- Das Navlog rechnet mit einem Wind und einer Geschwindigkeit für die ganze Route und ohne Steig- und Sinkflug. Geschwindigkeit und Verbrauch kommen seit M7c aus dem Flugzeugprofil, der Steig- und Sinkflug mit M9, der Wind je Leg mit M11. Die Deviation des Kompasses ist nicht eingerechnet.
- Beim Direct-To zu einem Wegpunkt der Route geht es dahinter auf der Route weiter; die ursprüngliche Route wartet dahinter und kommt mit „Zur Route“ zurück. Gesichert wird über einen Neustart nur die geplante Route, nicht das Direct-To.
- GEO-004 ist erst abgeschlossen, wenn die 20 Fälle mit echten Lufträumen von einem Menschen gegen die ICAO-Karte geprüft sind.
- Die Liste des Planers ist lang, weil sie auch Fluginformationsgebiete, FIS-Sektoren und Lufträume der Klasse E nennt (17 Einträge für Schönhagen nach Dresden). Wie „Was ist hier“ stellen Planer und App FIR, UIR, FIS- und ACC-Sektoren seit M6 als „großräumig“ ans Ende.
- Das Messmodul des Spikes (`ofd_core::spike`, `ofd spike-bench`, `cargo xtask spike-tiles`) ist mit M5 entfernt; die Messwerte bleiben in [spike-m1.md](spike-m1.md). Den simulierten Flug liefert jetzt `ofd_core::sim` mit den Typen aus `ofd-units`.
- Die App hält einen Fix 1,8 s lang für gültig. Auf Renes iPad stand die Position mit Satellitenempfang dauerhaft (WLAN aus, Balkon). Mit WLAN lieferte das iPad an derselben Stelle nur die Ortung über WLAN, einen Fix alle 15 s; die Karte zeigt dann „Keine Position“ und einen grauen Ring an der letzten bekannten Stelle. Warum das iPad mit WLAN nicht auf Satelliten wechselt, ist nicht geklärt; mit einem Verkehrsempfänger mit eigenem WLAN (M8) ist das neu zu prüfen.
- Der Kurs in der Datenleiste und die Peilung in „Was ist hier“ stehen missweisend da (aus dem WMM), die Peilung zusätzlich rechtweisend. Dasselbe gilt seit M6 für Navlog, Führung und die Liste der nächsten Plätze. Ob das im Flug so gewünscht ist oder einstellbar sein soll, ist eine Frage für die Einstellungen.
- Die Karte zeichnet FIS-Sektoren, ACC-Sektoren und die UIR nicht; in „Was ist hier“ stehen sie. Die Liste steht in `ofd_core::mapstyle::AIRSPACES_NOT_DRAWN`. Jede andere Art von Luftraum wird gezeichnet, unbekannte in einer eigenen Auffanggruppe.
- Die Höhenkacheln der Schummerung tragen die mittlere Höhe je Bildpunkt und sind nur zum Zeichnen da. Höhen für Abfragen kommen aus der Geländedatei (höchste Höhe je Zelle).
- Die Liste der Releases holt die App ohne Anmeldung von der GitHub-API; die erlaubt je Adresse 60 Abrufe in der Stunde. Für eine Beta mit vielen Nutzern hinter derselben Adresse braucht es eine eigene kleine Listendatei (vor M12).
- Höhen aus dem GNSS sind keine barometrischen Höhen. `ofd-geo` vergleicht, was es bekommt; `ofd-alerts` fängt den Unterschied seit M7 mit einem senkrechten Abstand ab, korrigiert ihn aber nicht.
- WMM2025 gilt bis Ende 2029. Danach liefert `ofd-geo` einen Fehler statt einer veralteten Missweisung, bis WMM2030 eingebettet ist.
- `ofd-ffi` hat eigene Lints mit `unsafe_code = "deny"` und erlaubt unsafe nur für den von UniFFI erzeugten Code (begründet in `lib.rs`).
- Die Schriften der Karte decken Latein mit Umlauten, erweitertes Latein und Satzzeichen ab. Namen in anderen Schriften (etwa Kyrillisch) blieben leer; für Deutschland und die Nachbarländer mit lateinischer Schrift reicht das.
- Fünf Pakete für DE liegen jetzt auf GitHub: Navigationsdaten, Luftfahrtlayer, Basiskarte, Gelände und Geländeschummerung, zusammen 3,36 GB.
- Testpiloten, Enroute-Team, NOTAM-Quelle, UL-Regeln und Hosting: siehe Implementierungsplan, „Offene Punkte“.
