# 0014 Luftfahrtdaten im Takt: täglicher Lauf und App, die selbst nachsieht

Stand: 28.12.2026. Gebaut auf Renes Wort vom 28.12.2026: „Die Luftfahrtdaten sollen ja auch automatisch aktualisiert werden […] bau es so, wie es am Ende fertig sein wird.“

## Kontext

Navigationsdaten und Luftfahrtlayer hat bisher ein Mensch gebaut und veröffentlicht, und die App hat sie nur geladen, wenn der Pilot es unter „Einstellungen“ angestoßen hat. Am 27.12.2026 waren die Daten auf Renes iPad 29 Tage alt. Rene hat am 27.12.2026 entschieden: Alles bleibt bei GitHub (Bau mit GitHub Actions, Ablage als Releases), die App wird dafür umgebaut; große Pakete lädt die App nie ungefragt. Der Schlüssel des Laufs und der NOTAM-Testlauf stehen in [0013](0013-datenlauf.md).

Was hier steht, ist bis auf die genannten Punkte von Claude festgelegt und wartet auf Renes Durchsicht.

## Entscheidung

### Der Lauf

1. **Ein Lauf bei GitHub baut zweimal am Tag** (`.github/workflows/daten-lauf.yml`, 03:37 und 11:37 UTC). openAIP erzeugt seine Exportdateien nachts; am 27.12.2026 waren sie gegen 01:52 UTC fertig (eine Beobachtung). Der erste Lauf kommt gut anderthalb Stunden danach, der zweite fängt einen verspäteten Export oder einen ausgefallenen ersten Lauf auf. Beide liegen nicht auf der vollen Stunde: Dann ist bei GitHub am meisten los, und geplante Läufe verspäten sich oder fallen aus. Der Lauf ist aus, solange die Variable `DATEN_LAUF` des Repositorys nicht `an` ist.
2. **Den Export holt der Lauf ohne Konto** von der Exportseite von openAIP (`tools/daten/export-holen.sh`): Die Seite nennt für jede Datei eine Adresse, die einen Tag gilt. Geladen wird nur von Adressen unter `openaip.net`, und jede Datei muss eine JSON-Liste sein. Das entspricht dem Weg, den ein Mensch im Browser geht. openAIP wünscht einen eigenen Cache und einen sauberen Umgang mit 429 ([0003](0003-openaip-nutzung.md)); zwei Abrufe am Tag sind weniger als ein Mensch, der nachsieht.
3. **Nichts Neues, kein neuer Stand.** Der Lauf merkt sich die Prüfsumme des Exports im Text des Releases. Ist der Export derselbe wie beim letzten Stand, endet der Lauf ohne Veröffentlichung. Nach sieben Tagen erscheint trotzdem ein neuer Stand, damit das Alter, das die App zeigt, zu einer Quelle passt, die sich nicht geändert hat: Der Stand eines Pakets ist der Tag, an dem der Export geholt wurde.
4. **Ohne Mensch gelten strengere Regeln als von Hand** (NAV-018, zusätzlich zu NAV-016). Der Lauf veröffentlicht nicht, wenn gegenüber dem Paket davor
   - ein Luftraum entfallen ist, in den niemand ohne Freigabe, Gerät oder Wissen einfliegt (Kontrollzone, RMZ, TMZ, jeder Luftraum der Klassen A bis D, Beschränkungs-, Gefahren- und Sperrgebiet), oder
   - sich die Zahl einer Objektart um mehr als 5 Prozent geändert hat, nach oben wie nach unten.

   Ein entfallener Luftraum ist oft richtig, aber ein falsch entfallener ist der gefährlichste Fehler, den ein Paket haben kann. Deshalb bestätigt ihn ein Mensch gegen Karte oder Luftfahrthandbuch und startet den Lauf mit den bestätigten Kennungen: `gh workflow run daten-lauf.yml -f bestaetigt=<kennung>,<kennung>`. Bestätigt wird je Kennung, nicht pauschal; eine Änderung der Zahl um mehr als 5 Prozent lässt sich nicht bestätigen, die baut ein Mensch von Hand.
5. **Der Luftfahrtlayer muss jedes Objekt enthalten** (NAV-019). `ofd-pipeline layer-check` liest die fertigen Kacheln der höchsten Zoomstufe und vergleicht die Kennungen mit denen der Layer-Dateien. Fehlt eine, stoppt der Lauf. Anlass: tippecanoe 2.49.0 aus den Paketquellen von Ubuntu hat mit unverändertem Aufruf ohne jede Meldung nur 5666 von 32 389 Objekten geschrieben, darunter 146 von 764 Lufträumen; die Karte hätte dann Lufträume nicht gezeigt, vor denen der Kern warnt. Der Lauf baut tippecanoe deshalb selbst in einer festen Fassung (2.79.0, festgehalten über den Commit, `tools/daten/tippecanoe-bauen.sh`); dieselbe Fassung hat die bisherigen Pakete auf dem Mac gebaut.
6. **Veröffentlicht wird nur ein Paar**, das die Prüfung der App besteht (`verify_package`): erst der Luftfahrtlayer, dann die Navigationsdaten, beide mit derselben Version. Scheitert das zweite, nimmt der Lauf das erste zurück. Danach lädt er beide wieder und vergleicht sie mit dem, was er gebaut hat.
7. **Der Lauf räumt auf.** Von Navigationsdaten und Luftfahrtlayer bleiben die neuesten drei Stände; ältere Releases dieser beiden Arten löscht er. Die App liest nur die ersten 100 Releases; ohne das Aufräumen fielen Basiskarte und Gelände nach einigen Wochen aus ihrer Liste. Releases anderer Arten fasst der Lauf nicht an.
8. **Signiert wird mit dem Schlüssel des Laufs** (0013, NAV-017), der nur für Navigationsdaten, Luftfahrtlayer und NOTAMs gilt. Der Job mit dem Schlüssel benutzt nur Aktionen von GitHub selbst und läuft nur vom Zweig `main`; gebaut werden die Werkzeuge in einem Job ohne Geheimnisse.
9. **Scheitert der Lauf oder stoppt ihn ein Mangel, ist nichts veröffentlicht**, und der letzte Stand bleibt. Der Lauf legt ein Issue „Daten-Lauf: Luftfahrtdaten nicht aktualisiert“ an oder schreibt in das offene (höchstens alle 20 Stunden), mit dem Bericht des Baus und dem Aufruf zum Bestätigen. Gelingt ein Lauf wieder, schließt er das Issue. Einen eigenen Wächter, der merkt, dass der Lauf gar nicht mehr startet, gibt es nicht; das zeigt die App (Punkt 17).

### Die App

10. **Der Kern lädt weiter nichts aus dem Netz** (wie beim Wetter und bei den NOTAMs). Er sagt der App, was zu tun ist, und prüft, was ankommt: `ofd_core::updates`, Commands `updates.plan`, `updates.catalog`, `updates.loaded`, `updates.failed`, `updates.accept`, `updates.later`, `updates.wifi-only`, `updates.restore`.
11. **Takt:** beim Start, wenn die App wieder nach vorn kommt und wenn das Netz zurück ist, aber höchstens einmal in der Stunde. Das letzte Nachsehen übersteht den Neustart. Die Liste der Ablage ist eine kleine Anfrage; GitHub erlaubt ohne Anmeldung 60 davon je Stunde und Anschluss. Nach einem Fehlversuch wartet der Kern 1 Minute, dann je Versuch doppelt so lang, höchstens 30 Minuten; lehnt die Ablage ab (403, 429), wartet er 60 Minuten oder so lange, wie die Ablage verlangt. Ohne Netz verlangt er nichts, und es zählt nicht als Fehlversuch.
12. **Kleine Pakete lädt die App von selbst:** Navigationsdaten und Luftfahrtlayer, zusammen unter 20 MB (am 28.12.2026: 4,4 MB und 12,5 MB), auf dem Weg, den es für Pakete schon gibt (Signatur und Prüfsummen wie bisher). Sie lädt nur, wenn die Ablage beide im selben Stand hat, und nie einen älteren Stand als den auf dem Gerät. Auch über Mobilfunk; der Schalter „Nur im WLAN laden“ unter Einstellungen, „Daten“ stellt das ab. Nachgesehen wird auch dann über Mobilfunk.
13. **Navigationsdaten und Luftfahrtlayer gelten nur als Paar.** Die App benutzt den neuesten Stand, zu dem beide Pakete auf dem Gerät liegen. Ein halbes Paar wartet auf sein Gegenstück; bis dahin gilt das Paar davor. So zeichnet die Karte nie etwas anderes, als der Kern rechnet. (Gibt es auf dem Gerät gar kein Paar, gilt wie bisher das Neueste jeder Art, und die App meldet die verschiedenen Stände.)
14. **Im Flug wechseln die Daten nie.** Im Bereich Flug und solange das Flugzeug rollt oder fliegt, bleibt jedes Paket in Gebrauch, das es war. Ein geladener Stand wartet und gilt nach dem Flug mit der nächsten Frage der App, auch ohne Netz. Die Einstellungen sagen so lange „Stand … ist geladen und gilt nach dem Flug“. Nach einem Neustart der App gilt das Neueste auf dem Gerät.
15. **Ein Stand, den die App nicht öffnen kann, kostet nie den davor.** Lassen sich neue Navigationsdaten nicht öffnen (etwa weil eine ältere App ihr Schema nicht kennt), bleibt das Paar davor in Gebrauch, und die Anzeige nennt das Paket. Alte Pakete räumt die App erst beim Start weg, und nur solche, die älter sind als das benutzte.
16. **Große Pakete lädt die App nie ungefragt** (Rene, 27.12.2026): Basiskarte, Gelände und Geländeschummerung. Gibt es auf der Ablage ein neueres zu einem, das auf dem Gerät liegt, steht in Planung und Nachbereitung eine Meldung „Neue Basiskarte verfügbar“ mit Größe und Stand und den Knöpfen „Laden“ und „Später“; nie im Bereich Flug und nie, solange das Flugzeug rollt. „Später“ gilt sieben Tage. „Laden“ führt zu Einstellungen, „Daten“, wo der Fortschritt steht.
17. **Was der Pilot sieht:** Nach einem Wechsel steht zwei Minuten die Meldung „Luftfahrtdaten aktualisiert“ mit dem Stand. Unter Einstellungen, „Daten“ steht, wann die App zuletzt nachgesehen hat und was daraus wurde, oder warum es scheiterte. Kam die App länger als sieben Tage nicht durch, sagt die Zeile „Daten“ im Briefing es. Wie alt die Daten sind, zeigt die App wie bisher überall; bleibt der Lauf aus, wird daraus nach 28 Tagen die Meldung, die es schon gibt.

## Nicht entschieden und nicht gebaut

- **NOTAMs für alle Nutzer.** Unverändert: erst mit geklärter Lizenz ([0011](0011-notams.md)). Die Ablage der NOTAMs bleibt privat.
- **Ein Wächter außerhalb von GitHub.** GitHub schaltet geplante Läufe nach 60 Tagen ohne Aktivität im Repository ab und sagt das nur per Mail an den, der den Lauf zuletzt geändert hat.
- **Andere Länder.** Der Lauf baut Deutschland.
- **Laden im Hintergrund.** Die App sieht nur nach, solange sie offen ist.

## Folgen

- Ein Paket entsteht jetzt ohne Blick eines Menschen. Dagegen stehen die Regeln in Punkt 4 und 5, die Prüfung der App und das Paar. Ein Fehler der Quelle, der keine dieser Regeln auslöst (eine falsch verschobene Grenze, eine geänderte Höhe), kommt durch; das war beim Bau von Hand nicht anders, denn auch dort hat niemand jede Grenze gegen die Karte gehalten.
- Die Grenze von 5 Prozent und die Liste der Luftraumarten, die ein Mensch bestätigen muss, sind erste Einstellungen. Wie oft der Lauf deshalb anhält, zeigen die ersten Wochen.
- Auf den Zeitplan von GitHub ist kein Verlass (0013, Folgen). Fällt der Lauf aus, bleiben die Daten, wie sie sind, und werden älter.
- Der Abruf von der Exportseite hängt an deren Aufbau. Ändert openAIP die Seite, scheitert der Lauf und meldet sich; veröffentlicht wird dann nichts.
