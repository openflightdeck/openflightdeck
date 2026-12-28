# 0013 Lauf ohne Mensch: Schlüssel des Laufs und NOTAM-Testlauf

Stand: 28.12.2026 · Status: entschieden für den Testlauf (Rene, 27.12.2026: Bau und Ablage bleiben bei GitHub; ein Testlauf für NOTAMs mit privatem Repository und zweitem Schlüssel; die App holt das Paket selbst)

## Kontext

Navigationsdaten ändern sich täglich, NOTAMs stündlich. Bisher baut ein Maintainer jedes Paket von Hand auf seinem Rechner. [0004](0004-pakete-schluessel-und-ablage.md) hat einen Lauf ohne Mensch vor der Beta vorgesehen und die Frage offen gelassen, wo der geheime Schlüssel dann liegt. Rene hat am 27.12.2026 entschieden, dass Bau und Ablage bei GitHub bleiben: kein eigener Server, keine eigene Adresse.

Für NOTAMs gilt weiter [0011](0011-notams.md): Die Quelle ist die Testumgebung des Dienstes, und ob die Daten weitergegeben werden dürfen, ist nicht geklärt. Ein Lauf für NOTAMs darf deshalb nichts veröffentlichen. Ausprobieren lässt er sich trotzdem schon: ob GitHub ihn pünktlich startet, wie oft der Dienst ausfällt und wie alt die NOTAMs auf dem Gerät dann wirklich sind.

## Entscheidung

### Schlüssel des Laufs

1. Der Lauf bekommt einen eigenen Ed25519-Schlüssel. Der Schlüssel des Maintainers (`pipeline.key`) verlässt dessen Rechner weiterhin nie.
2. Der geheime Teil des Schlüssels des Laufs entsteht auf dem Rechner des Maintainers (`~/.config/openflightdeck/lauf.key`), wird im Passwortmanager gesichert und liegt sonst nur als Geheimnis `LAUF_SCHLUESSEL` bei GitHub. Er steht nie im Repository, nie in der App und nie in einem Chat. Das ist bewusst weniger streng als bei 0004: Ein Schlüssel, mit dem ein Lauf bei GitHub signiert, liegt bei GitHub.
3. Weil er dort liegt, gilt er in der App nur für das, was der Lauf baut. Ein Paket mit seiner Signatur nimmt der Kern nur an, wenn es ausschließlich aus `navdata.sqlite`, `luftfahrt.pmtiles` oder `notam.json` besteht (`ofd_core::packages::RUN_KEY_FILES`, NAV-017). Basiskarte, Gelände und Schummerung verlangen den Schlüssel des Maintainers. Alle Wege des Kerns prüfen gleich: Laden, Bibliothek und Installation gehen durch `packages::read_manifest` und `packages::open_checked`.
4. Der öffentliche Teil steht in `ofd_core::packages::RUN_PACKAGE_KEYS`. Eingetragen ist der Schlüssel, den das Einrichten am 27.12.2026 auf Renes Mac erzeugt hat (`de758558…d99c130`). Der Eintrag gilt als durchgesehen, wenn ein Maintainer den Pull Request freigibt, der ihn bringt; nachprüfen lässt er sich mit `ofd-pipeline public-key --key-file ~/.config/openflightdeck/lauf.key`.
5. Was die Beschränkung nicht leistet: Wer den Schlüssel des Laufs hat, kann falsche Navigationsdaten und falsche NOTAMs signieren. Dagegen stehen nur die Regeln unter „Geheimnisse“ und das Ablösen wie in 0004 (Eintrag mit der nächsten App-Version entfernen).

### Geheimnisse bei GitHub

6. Die Geheimnisse liegen in der Umgebung `daten-lauf` des Repositorys, die nur der Zweig `main` benutzen darf. Ein Pull Request oder ein anderer Zweig bekommt sie nicht.
7. Der Lauf hat zwei Jobs. Der erste baut `ofd-pipeline` und hat keine Geheimnisse. Der zweite hat die Geheimnisse und benutzt nur Aktionen von GitHub selbst (`actions/checkout`, `actions/download-artifact`) und die Skripte aus dem Repository. Der Bau im ersten Job benutzt wie die CI den Cache einer fremden Aktion (`Swatinem/rust-cache`); das Programm, das er liefert, läuft danach im zweiten Job. Wer das strenger will, baut ohne Cache und zahlt dafür mit einigen Minuten je Lauf.
8. Die Schlüssel stehen im zweiten Job nur für den einen Schritt als Datei da und werden danach gelöscht.
9. Der Lauf ist aus, solange die Variable `NOTAM_LAUF` des Repositorys nicht `an` ist. Eingerichtet wird alles mit `tools/notam/lauf-einrichten.sh` auf dem Rechner des Maintainers; das Skript gibt kein Geheimnis aus.

### NOTAM-Testlauf

10. `.github/workflows/notam-lauf.yml` startet nach Zeitplan und auf Knopfdruck; der Zeitplan hatte zuerst eine Startzeit je Stunde (Minute 23), seit dem 28.12.2026 vier (Punkt 23). Er ruft den Dienst ab (`tools/notam/abruf.sh`, weiter die Testumgebung), baut das Paket mit dem Schlüssel des Laufs und legt es ab (`tools/notam/lauf.sh`, `tools/notam/ablegen.sh`).
11. **Die Ablage ist ein privates Repository** (`openflightdeck/notam-test`), kein Release. Der Zweig `aktuell` besteht immer aus genau einem Stand, den jeder Lauf überschreibt: das neueste Paket unter `notam-de/`, dazu `protokoll.csv` mit einer Zeile je Lauf und die Ausgabe der Pipeline mit ihrem Bericht (`bau.log`). Der Stand wechselt in einem Schritt; ältere Pakete bleiben nicht liegen. Der Lauf schreibt dort mit einem eigenen SSH-Schlüssel, der nur für dieses eine Repository gilt.
12. **Das Protokoll des Laufs bei GitHub ist öffentlich und enthält keinen Wortlaut.** Der Lauf zeigt von der Ausgabe der Pipeline nur die Zeilen mit Zahlen; Einzelheiten zu einem NOTAM stehen nur in der privaten Ablage. Daten werden nicht als Artefakt des Laufs abgelegt. Der Test `ntm_005_public_log_has_no_wording` hält das fest.
13. Scheitert ein Lauf, bleibt das letzte Paket in der Ablage, wie es war; die App zeigt dann sein Alter und nach zwölf Stunden „veraltet“ (NTM-001). Der Fehlerbericht kommt in den Zweig `fehler` der Ablage, und im öffentlichen Repository entsteht ein Issue „NOTAM-Lauf gescheitert“ mit dem Link zum Lauf, bei anhaltendem Ausfall höchstens alle sechs Stunden mit einem Kommentar.
14. Das Protokoll der Ablage ist der Nachweis für NTM-005: Abruf und Ablage je Lauf, Zahl der geltenden NOTAMs, Größe des Pakets. Aus den Lücken liest man, wie oft ein Lauf ausfiel oder zu spät kam.

### Die App holt das Paket selbst (Nachtrag vom 28.12.2026, NTM-006)

Rene hat am 27.12.2026 bestellt, dass die App das Paket des Testlaufs selbst holt.

15. **Der Kern lädt weiter nichts aus dem Netz.** Wie beim Wetter sagt er der App, was zu laden ist, und prüft, was angekommen ist (`ofd_core::notam_feed`, Commands `notam.feed.plan`, `notam.feed.advance`, `notam.feed.failed`). Die App holt nur, was er nennt.
16. **Drei Schritte, die kleinen zuerst.** Zuerst der Stand der Ablage: die Kennung des einen Standes im Zweig `aktuell`, wenige Byte. Ist er derselbe wie beim letzten Mal, ist die Runde zu Ende. Sonst folgen Manifest und Signatur genau dieses Standes. Erst wenn die Signatur stimmt, das Paket nur aus `notam.json` besteht und seine Version neuer ist als die des geladenen Pakets, nennt der Kern die Datei mit den NOTAMs. Alle Adressen nennen den Stand, nicht den Zweig; so passen Manifest und Datei zusammen, auch wenn der Lauf die Ablage zwischendurch überschreibt.
17. **In die Paketablage kommt nur ein voll geprüftes Paket**, in einem Schritt aus dem Arbeitsordner. Es gilt sofort; das ältere räumt der Kern weg wie bisher (NTM-001). Ein Paket mit älterer oder gleicher Version nimmt er nicht, auch wenn es richtig signiert ist: Wer die Ablage in der Hand hat, kann der App so kein altes Paket unterschieben, solange sie schon ein neueres hat. Ein Gerät ohne Paket nimmt jedes richtig signierte; dagegen steht nur das Alter, das die App immer zeigt.
18. **Takt:** beim Start, danach alle 15 Minuten, und sofort, wenn die App wieder nach vorn kommt (höchstens einmal je Minute). Nach einem Fehlversuch wartet der Kern 1 Minute, dann je Versuch doppelt so lang, höchstens 30 Minuten; lehnt die Ablage den Zugang ab (401, 403), wartet er 60 Minuten. Eine Wartezeit, die die Ablage nennt, hält er ein. Geholt wird auch im Flug und über Mobilfunk: Das Paket hat unter 1 MB, und ein NOTAM, das seit dem Start dazukam, ist im Flug nicht weniger wichtig.
19. **Der Lesezugang steckt nur im Bau für das eigene Gerät.** Die Ablage ist privat, also braucht die App einen Zugang: ein Token von GitHub, das nur dieses eine Repository lesen darf (fine-grained, „Contents: Read-only“). Es steht als `OFD_NOTAM_TOKEN` in `apps/ios/Local.xcconfig`, das nicht eingecheckt ist, und kommt beim Bau in die `Info.plist` der App. Dort ist es für jeden lesbar, der die App in die Hand bekommt. **Ein Bau mit diesem Eintrag wird deshalb nie weitergegeben, auch nicht über TestFlight.** Ohne den Eintrag holt die App nichts und verhält sich wie vorher. Das Token steht nie im Repository, nie in einem Chat und nie in einem Protokoll; der Kern kennt es nicht.
20. Die App schickt das Token nur verschlüsselt und nur an `api.github.com` und folgt dabei keiner Weiterleitung. Was der Kern als Höchstgröße nennt, hält sie ein.
21. Der Stand der NOTAMs nennt unter Paket und Umfang, wann die App zuletzt nachgesehen hat oder warum das Holen scheiterte. Der Satz darunter sagt, ob die App selbst holt oder nur liest, was in der Paketablage liegt; das weiß der Kern daran, ob die App ihn je gefragt hat.

### Mehrere Startzeiten je Stunde (Nachtrag vom 28.12.2026, NTM-005)

22. **Befund nach zwölf Stunden:** Mit einer Startzeit je Stunde kam von zwölf geplanten Starts einer (28.12.2026, 00:00 bis 12:00 UTC: nur 07:00 UTC). Läufe von Hand liefen jedes Mal, und an der Einrichtung fand sich kein Fehler (Datei auf `main`, Workflow aktiv, öffentliches Repository). GitHub sagt für Zeitpläne nichts fest zu.
23. **Der Lauf hat deshalb vier Startzeiten je Stunde** (Minute 7, 23, 37 und 53), und jeder Start fragt zuerst, ob ein Abruf fällig ist (Job `faellig`). Fällig ist er, wenn der letzte erfolgreiche Lauf mindestens 50 Minuten zurückliegt, wenn keiner bekannt ist oder wenn sich das nicht feststellen lässt: lieber ein Abruf zu viel als veraltete NOTAMs. Ist er nicht fällig, endet der Start nach wenigen Sekunden, ohne die Pipeline zu bauen und ohne den Dienst abzurufen. Ein Start von Hand ruft immer ab.
24. **Die Prüfung braucht kein Geheimnis.** Sie liest die Liste der Läufe des öffentlichen Repositorys (`tools/notam/letzter-lauf.sh`) und sucht den Job, der abruft und ablegt; der Stand des ganzen Laufs reicht nicht, weil auch ein übersprungener Start „erfolgreich“ endet. Die Entscheidung trifft `tools/notam/faellig.sh`, der Test `ntm_005_fetch_is_due_only_after_the_gap` hält sie fest.
25. Das bleibt ein Versuch innerhalb von GitHub. Ob vier Startzeiten reichen, zeigt das Protokoll der Ablage; reichen sie nicht, braucht der Lauf einen Anstoß von außen, und das ist eine eigene Entscheidung.

## Nicht entschieden und nicht gebaut

- **NOTAMs für alle Nutzer ohne Token.** Der Weg über ein Token im Bau ist nur für den Testlauf. Für alle Nutzer muss die Ablage öffentlich lesbar sein; das geht erst, wenn die Lizenz geklärt ist (0011). Der Kern braucht dann nur eine andere Adresse.
- **Der tägliche Lauf für Navigationsdaten und Luftfahrtlayer** (APP-005) ist seit dem 28.12.2026 gebaut und in [0014](0014-luftfahrtdaten-im-takt.md) festgelegt.
- **NOTAMs für alle Nutzer.** Dafür fehlen der Betriebszugang zum Dienst und die Klärung der Lizenz (0011). Solange bleibt die Ablage privat.
- Wie die App sich verhält, wenn sie selbst lädt, und das Aufräumen alter Releases: ebenfalls in [0014](0014-luftfahrtdaten-im-takt.md).

## Folgen

- Kosten entstehen nicht: Läufe in einem öffentlichen Repository sind bei GitHub frei, und das private Repository hält nur den einen neuesten Stand.
- Auf den Zeitplan von GitHub ist kein Verlass: Geplante Läufe können sich bei hoher Last verspäten oder ausfallen, und GitHub schaltet sie nach 60 Tagen ohne Aktivität im Repository ab (Dokumentation von GitHub, gelesen am 27.12.2026). Wie oft das vorkommt, zeigt der Testlauf. Erster Befund vom 28.12.2026: von zwölf geplanten Starts kam einer (Punkt 22).
- Der Testlauf ruft den Dienst höchstens etwa 28-mal am Tag mit je 20 Abfragen ab (frühestens alle 50 Minuten, Punkt 23), gedacht sind 24. Das ist derselbe Abruf wie von Hand, nur regelmäßig; beim Antrag auf den Betriebszugang gehört die Zahl dazu.
- Neu im Kern ist der Fehler `KeyNotAllowed`: Die Signatur stimmt, aber der Schlüssel gilt nicht für eine Datei des Pakets.
