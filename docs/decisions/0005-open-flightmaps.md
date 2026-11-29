# 0005 Daten von open flightmaps

Stand: 29.11.2026 · Status: entschieden unter einer Annahme (Rene, 29.11.2026), Antwort von open flightmaps steht aus

## Kontext

open flightmaps (OFM) war als zweite Quelle für Meldepunkte und Platzrunden vorgesehen (NAV-002). Rene hat bei OFM angefragt, ob ein freies EFB die Daten verwenden darf; bis zum 29.11.2026 kam keine Antwort.

## Was über die Lizenz bekannt ist

- Die Daten stehen unter der „OFMA General Users' License“. Die Beschreibung im Export (`readme.pdf`) verweist für den Wortlaut auf die Website; dort war der Lizenztext am 29.11.2026 nicht abrufbar (der frühere Link auf das PDF von 2015 führt ins Leere).
- Die Seiten „About“ und „FAQ“ von openflightmaps.org beschreiben die Lizenz so: weltweit, kostenlos, nicht ausschließlich, für jede Nutzung einschließlich kommerzieller; abgeleitete Datenbanken und daraus erzeugte Werke sind vorgesehen. Zwei Bedingungen:
  1. OFM ist immer als Quelle der Daten zu nennen.
  2. Wer einen Fehler bemerkt, meldet ihn an OFM. Wer eine Anwendung auf den Daten baut, gibt seinen Nutzern einen Weg, Fehler zu melden.
- OFM übernimmt keine Gewähr; die Daten sind nicht zertifiziert und nie als erste Quelle für die Navigation gedacht.

## Entscheidung

- **Annahme:** Die Nutzung, wie unten beschrieben, ist erlaubt. Rene hat das am 29.11.2026 so entschieden, weil OpenFlightDeck frei und offen ist und die veröffentlichte Beschreibung der Lizenz dazu passt. Antwortet OFM anders, wird diese Entscheidung neu gefasst; im Zweifel verschwinden die Testdaten und der Vergleich wieder.
- **OFM ist Gegenprobe, nicht Quelle der Pakete.** In die Pakete gehen weiter nur die Daten von openAIP ([0003](0003-openaip-nutzung.md)). Die Meldepunkte von OFM werden eingelesen und mit denen von openAIP verglichen; das Ergebnis ist ein Protokoll (`ofd-pipeline compare`). Nichts wird gemischt.
- Ein Auszug liegt als Testdaten im Repository: die 376 Meldepunkte für Deutschland aus dem Stand vom 22.11.2026 (`fixtures/ofm/`), mit Quellenangabe. Für diese Datei gilt die Lizenz von OFM, nicht die des Codes.
- Fehler, die der Vergleich zeigt, melden wir an die Quelle, bei der sie liegen. Das setzt voraus, dass ein Mensch sie gegen das Luftfahrthandbuch geprüft hat.

## Was der erste Vergleich gezeigt hat

Export von OFM für Deutschland (AIRAC 2612, Stand 22.11.2026) gegen den Export von openAIP vom 28.11.2026:

- OFM führt 376 Meldepunkte, openAIP 336. 238 gibt es in beiden, 29 nur bei openAIP, 69 nur bei OFM.
- Bei 142 der 238 gemeinsamen Punkte liegen die Angaben mehr als 100 m auseinander (in der Mitte 210 m, bei 23 mehr als 500 m, bei 6 mehr als 1 km, im größten Fall 7,4 km).
- Bei 6 Punkten ist strittig, ob sie Pflichtmeldepunkte sind.
- **Platzrunden enthält der Export für Deutschland nicht.** Es gibt kein Element dafür in der Datei. NAV-002 deckt deshalb nur die Meldepunkte ab; woher Platzrunden kommen, ist für APT-001 offen.

## Folgen

- NAV-003 ist jetzt mit zwei echten Quellen nachgewiesen.
- Die Abweichungen bei den Meldepunkten sind zu groß, um sie zu übergehen. Welche Quelle stimmt, lässt sich nur gegen das Luftfahrthandbuch (AIP VFR) klären. Bis dahin zeigt die App die Lage von openAIP und nennt die Quelle.
- Sobald die App Daten von OFM zeigt oder weitergibt, braucht sie die Namensnennung von OFM in den Credits (APP-001) und einen Weg, Fehler zu melden.
