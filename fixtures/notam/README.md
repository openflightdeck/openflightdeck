# fixtures/notam

**Alle NOTAMs in diesem Ordner sind erfunden. Kein Amt hat sie herausgegeben.**

| Datei | Inhalt |
| --- | --- |
| `nms-nachgestellt.json` | Eine Antwort in der Form, in der der NOTAM-Dienst der FAA (NMS) NOTAMs liefert: GeoJSON, je Eintrag der Wortlaut nach ICAO, die herausgebende Stelle und der Zeitpunkt der letzten Änderung |

Erzeugt von `tools/notam-fixtures/make_nms.py`:

```
python3 tools/notam-fixtures/make_nms.py > fixtures/notam/nms-nachgestellt.json
```

Der gedachte Abruf ist der 2.12.2026, 09:00 UTC, der gedachte Flug EDAZ nach EDBM am 3.12.2026 um 10:00 UTC in 3000 ft. Die Datei hat 30 Einträge; zwei davon wiederholen einen anderen, wie es der Dienst über mehrere Abfragen tut. Von den 28 verschiedenen gelten 22; dazu kommen ein wortgleich weitergegebenes NOTAM, zwei ersetzte oder aufgehobene, eine Aufhebung, eine Prüfliste und ein Eintrag, den der Leser nicht versteht. Wozu jeder Fall da ist, steht im Skript neben dem Wortlaut.

Flugplätze und Gebiete sind echt (EDAZ, EDBM, ED-R73C), damit der Kern die NOTAMs gegen die Navigationsdaten in `fixtures/openaip/` halten kann. Inhalt, Nummern und Zeiten sind erfunden.

## Was die Datei nachweist und was nicht

Sie weist nach, dass der Kern NOTAMs liest, zum Flug auswählt und Sperrgebiete erkennt, wie in `docs/decisions/0011-notams.md` festgelegt. Sie weist nicht nach, dass der Dienst sich so verhält, dass er vollständig ist (NTM-002) oder dass die Auswahl zu einer Flugberatung passt.

Eine Prüfung durch einen Menschen gegen eine Quelle ist nicht möglich, weil es keine gibt.

## Echte NOTAMs

Echte Antworten des Dienstes stehen nicht im Repository. Die Lizenz der NOTAM-Daten ist nicht geklärt; die Anfragen an FAA und DFS vom November 2026 sind ohne Antwort.
