# 0013 Lauf ohne Mensch: Schlüssel des Laufs und NOTAM-Testlauf

Stand: 27.12.2026 · Status: entschieden für den Testlauf (Rene, 27.12.2026: Bau und Ablage bleiben bei GitHub; ein Testlauf für NOTAMs mit privatem Repository und zweitem Schlüssel)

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

10. `.github/workflows/notam-lauf.yml` startet jede Stunde zur Minute 23 und auf Knopfdruck. Er ruft den Dienst ab (`tools/notam/abruf.sh`, weiter die Testumgebung), baut das Paket mit dem Schlüssel des Laufs und legt es ab (`tools/notam/lauf.sh`, `tools/notam/ablegen.sh`).
11. **Die Ablage ist ein privates Repository** (`openflightdeck/notam-test`), kein Release. Der Zweig `aktuell` besteht immer aus genau einem Stand, den jeder Lauf überschreibt: das neueste Paket unter `notam-de/`, dazu `protokoll.csv` mit einer Zeile je Lauf, die Ausgabe der Pipeline (`bau.log`) und ihr Bericht. Der Stand wechselt in einem Schritt; ältere Pakete bleiben nicht liegen. Der Lauf schreibt dort mit einem eigenen SSH-Schlüssel, der nur für dieses eine Repository gilt.
12. **Das Protokoll des Laufs bei GitHub ist öffentlich und enthält keinen Wortlaut.** Der Lauf zeigt von der Ausgabe der Pipeline nur die Zeilen mit Zahlen; Einzelheiten zu einem NOTAM stehen nur in der privaten Ablage. Daten werden nicht als Artefakt des Laufs abgelegt. Der Test `ntm_005_public_log_has_no_wording` hält das fest.
13. Scheitert ein Lauf, bleibt das letzte Paket in der Ablage, wie es war; die App zeigt dann sein Alter und nach zwölf Stunden „veraltet“ (NTM-001). Der Fehlerbericht kommt in den Zweig `fehler` der Ablage, und im öffentlichen Repository entsteht ein Issue „NOTAM-Lauf gescheitert“ mit dem Link zum Lauf, bei anhaltendem Ausfall höchstens alle sechs Stunden mit einem Kommentar.
14. Das Protokoll der Ablage ist der Nachweis für NTM-005: Abruf und Ablage je Lauf, Zahl der geltenden NOTAMs, Größe des Pakets. Aus den Lücken liest man, wie oft ein Lauf ausfiel oder zu spät kam.

## Nicht entschieden und nicht gebaut

- **Die App holt das Paket noch nicht selbst.** Das ist der nächste Schritt. Für den Testlauf braucht die App einen Lesezugang zum privaten Repository; der darf nur in einem Bau für das eigene Gerät stecken und nie im Repository.
- **Der tägliche Lauf für Navigationsdaten und Luftfahrtlayer** (APP-005). Er braucht einen Weg, den Export von openAIP ohne Mensch zu holen; der Bucket des Exports hat am 27.12.2026 einen Abruf ohne Konto abgelehnt.
- **NOTAMs für alle Nutzer.** Dafür fehlen der Betriebszugang zum Dienst und die Klärung der Lizenz (0011). Solange bleibt die Ablage privat.
- Wie die App sich verhält, wenn sie selbst lädt (wann sie nachsieht, wann sie Navigationsdaten wechselt), und das Aufräumen alter Releases.

## Folgen

- Kosten entstehen nicht: Läufe in einem öffentlichen Repository sind bei GitHub frei, und das private Repository hält nur den einen neuesten Stand.
- Auf den Zeitplan von GitHub ist kein Verlass: Geplante Läufe können sich bei hoher Last verspäten oder ausfallen, und GitHub schaltet sie nach 60 Tagen ohne Aktivität im Repository ab (Dokumentation von GitHub, gelesen am 27.12.2026). Wie oft das vorkommt, zeigt der Testlauf.
- Der Testlauf ruft den Dienst 24-mal am Tag mit je 20 Abfragen ab. Das ist derselbe Abruf wie von Hand, nur regelmäßig; beim Antrag auf den Betriebszugang gehört die Zahl dazu.
- Neu im Kern ist der Fehler `KeyNotAllowed`: Die Signatur stimmt, aber der Schlüssel gilt nicht für eine Datei des Pakets.
