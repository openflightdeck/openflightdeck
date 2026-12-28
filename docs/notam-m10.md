# M10 NOTAMs und aktive Sperrgebiete: was gebaut ist, was am Bildschirm geprüft wurde und was offen ist

Stand: 2.12.2026, in `main` seit dem 2.12.2026 (Pull Request 28); die App ist auf Renes Mac gebaut, am 2.12.2026 im Simulator geprüft und auf Renes iPad installiert

Abnahmekriterium laut Fahrplan: NOTAMs grafisch und im Klartext entlang der Route, aktive ED-R und TRA auf der Karte. Was sich rechnen lässt, ist mit Tests belegt (`docs/parity.md`, NTM-001, NTM-003, NTM-004, ARS-001, BRF-004, CLI-010); die Festlegungen dahinter stehen in [decisions/0011](decisions/0011-notams.md). Hier steht, was sich am Bildschirm zeigt und was offen bleibt.

**Die Auswahl der App ersetzt keine Flugberatung.** Ob die Quelle alle NOTAMs für Deutschland liefert, ist nicht nachgewiesen (NTM-002). Gebiete, die nicht per NOTAM aktiviert werden (tägliche Nutzung von TRA), kennt die App nicht. Beides steht in der App: der Satz „Ersetzt keine Flugberatung“ an jeder Liste, und die Zeile „NOTAMs“ in „Bereit zum Flug“ wird nie „in Ordnung“.

Die Bilder zeigen ein **erfundenes** NOTAM-Paket („Nachgestellt“, aus `fixtures/notam/nms-nachgestellt.json`), weil der Wortlaut echter NOTAMs nicht ins Repository gehört, solange die Lizenz ungeklärt ist. Geprüft wurde am Bildschirm zusätzlich mit dem echten Abruf vom 2.12.2026, 09:33 UTC.

## Woher die NOTAMs kommen

Stand M10: Die App holt NOTAMs nicht selbst. (Seit NTM-006 holt ein Bau mit Lesezugang zur Ablage des Testlaufs das Paket selbst, siehe [decisions/0013-datenlauf.md](decisions/0013-datenlauf.md); ohne den Zugang gilt weiter, was hier steht.) Auf dem Mac ruft `tools/notam/abruf.sh` den NOTAM-Dienst der FAA ab (20 Abfragen für Deutschland), `ofd-pipeline notam` baut daraus ein signiertes Paket, und das Paket liegt in der Paketablage der App neben Navigationsdaten und Karte. Die App liest es beim Start, beim Öffnen des Blatts „NOTAMs zum Flug“ und auf den Knopf „NOTAM-Paket neu einlesen“ im Bildschirm „Daten“.

Der Bildschirm „Daten“ hat dafür einen Abschnitt „NOTAMs“: Paket und Quelle, Zeitpunkt und Alter des Abrufs, Zahl der geltenden NOTAMs, Zahl der nicht lesbaren Einträge, Lizenz und Namensnennung. Nach zwölf Stunden gilt der Abruf als veraltet; das steht dann dort und an jeder Liste.

## „Bereit zum Flug“

Die Liste hat eine neue Zeile „NOTAMs“. Sie hat drei mögliche Zustände:

- **Problem:** Die Route führt im Zeitfenster des Flugs durch ein Sperr- oder Beschränkungsgebiet, das ein NOTAM meldet. Die Zeile nennt das Gebiet und das NOTAM.
- **Hinweis:** NOTAMs sind geladen und aktuell. Auch wenn keins zum Flug gefunden wurde, bleibt es ein Hinweis, weil nicht nachgewiesen ist, dass die Quelle alle liefert.
- **Nicht geprüft:** Es sind keine NOTAMs geladen, der Abruf ist veraltet, oder der Flug hat keine Route.

Darunter stehen die Zahl der NOTAMs je Gruppe, das Zeitfenster, Quelle und Alter des Abrufs und der Satz zur Flugberatung. Ein Tipp öffnet die NOTAMs zum Flug.

![„Bereit zum Flug“ mit der Zeile „NOTAMs“ im Zustand „Problem“: die Route führt durch das per NOTAM gemeldete ED-R73C](img/m10-bereit.jpg)

## NOTAMs zum Flug

Das Blatt ordnet die NOTAMs in Gruppen: Startplatz, Zielplatz, entlang der Route (näher als 10 NM), gebietsweit, und am Ende „Voraussichtlich ohne Bedeutung für diesen Flug“ (nur IFR, weit über der Flughöhe, außerhalb des gelesenen Zeitplans), jeweils mit dem Grund.

Jedes NOTAM steht mit einer deutschen Überschrift aus dem Q-Code da, mit Nummer, Ort und Abstand zur Route, Gültigkeit, Höhe, und immer mit dem vollen Wortlaut. Darunter steht die herausgebende Stelle. Ein Sperr- oder Beschränkungsgebiet hat ein Warnzeichen; führt die Route hindurch, ist es ein rotes Zeichen mit dem Satz „Die Route führt durch das Gebiet“.

![Die NOTAMs zum Flug, Gruppe „Entlang der Route“ mit einem Beschränkungsgebiet, durch das die Route führt](img/m10-notams-flug.jpg)

## Karte und „Was ist hier“

Die Karte zeichnet NOTAMs, die einen Ort haben. Ein Sperr- oder Beschränkungsgebiet, das ein NOTAM meldet, ist rot gefüllt und in jeder Zoomstufe zu sehen; den Umriss nimmt die App aus den Navigationsdaten, wenn das NOTAM die Kennung des Gebiets nennt. Andere Flächen aus dem Text sind orange und ab Zoomstufe 7 zu sehen, Kreise und einzelne Punkte ab 8. In der Zeile der Datenquellen am Kartenrand stehen Quelle und Alter der NOTAMs. Einen Schalter, der die NOTAMs auf der Karte ausblendet, gibt es noch nicht.

Ein Tipp auf die Karte („Was ist hier“) nennt die NOTAMs, deren Gebiet an diesem Ort liegt, mit Wortlaut, Quelle und Alter. Das Blatt eines Flugplatzes hat einen Abschnitt mit dessen NOTAMs.

![Die Karte mit dem per NOTAM gemeldeten ED-R73C in Rot, einer Fläche und einem Punkt aus anderen NOTAMs](img/m10-karte.jpg)

## Programm `ofd`

`ofd notam --data <paket> --notams <notam-paket> EDAZ EDBM` listet die NOTAMs zum Flug mit denselben Gruppen und Texten wie die App, mit nur einer Kennung die NOTAMs dieses Flugplatzes. `ofd brief` nennt mit `--notams` die Zeile „NOTAMs“. `--at` setzt die Uhr, damit eine Ausgabe wiederholbar ist.

## Was am 2.12.2026 im Simulator geprüft wurde

Mit dem echten Abruf vom selben Tag (2800 geltende NOTAMs), iPad Pro 11 Zoll, Tagstil:

- Route Albstadt-Degerfeld (EDSA) nach Konstanz (EDTZ) durch das an diesem Tag per NOTAM aktivierte ED-R132B: Die Zeile „NOTAMs“ steht auf „Problem“ und nennt Gebiet und NOTAM; der Tipp öffnet das Blatt; das Gebiet steht unter „Entlang der Route“ mit rotem Zeichen.
- Die Karte zeigt das Gebiet rot, auch weit herausgezoomt; Kreise und Punkte erscheinen beim Hineinzoomen.
- „Was ist hier“ im Gebiet nennt das NOTAM mit Quelle und Alter.
- Das Blatt von Stuttgart (EDDS) nennt dessen NOTAMs.
- Der Bildschirm „Daten“ nennt Paket, Quelle, Alter, Zahlen und Lizenz; „NOTAM-Paket neu einlesen“ lädt ein neu abgelegtes Paket.

Nicht geprüft: der Nachtstil, ein veralteter Abruf am Bildschirm (nur im Test), das echte iPad.

## Was auffiel und offen ist

- **Viele gebietsweite NOTAMs.** Mit den echten Daten stehen je Flug 18 bis 24 NOTAMs unter „Gebietsweit“, darunter Sicherheitshinweise zu fernen Lufträumen. Aussortiert wird nichts, weil das raten hieße.
- **Die Liste der Lufträume entlang der Route kennt das NOTAM nicht.** Ein ED-R steht dort weiter mit „aktiv nach NOTAM“ aus den Navigationsdaten, ohne das geladene NOTAM und seine Zeiten zu nennen. Die Verbindung steht nur in der Zeile „NOTAMs“ und im Blatt.
- **„Was ist hier“ kennt die Route nicht.** Ein Gebiet, durch das die Route führt, hat dort das gelbe Warnzeichen und nicht das rote.
- **Ein NOTAM mit geschätztem Ende in der Vergangenheit bleibt stehen,** bis es ersetzt oder aufgehoben ist. Das ist nach ICAO richtig, wirkt in der Liste aber alt.
- **Ein geschlossener Flugplatz ist noch kein „Problem“.** Meldet ein NOTAM Start- oder Zielplatz als geschlossen, steht es in der Liste; die Zeile „NOTAMs“ bleibt beim Hinweis.
- **Keine Warnung im Flug aus NOTAMs.** `ofd-alerts` ist unverändert.
- **Der Weg des Pakets aufs iPad ist Handarbeit,** und der Abruf läuft gegen die Testumgebung des Dienstes.
- **Lizenz der NOTAM-Daten ungeklärt;** die Anfragen an FAA und DFS sind ohne Antwort. Kein NOTAM-Paket wird veröffentlicht.
- **NTM-002** (zehn Routen gegen das Briefing der DFS) und die Prüfung der Q-Code-Tabellen gegen ICAO Doc 8126 sind Arbeit für einen Menschen.
