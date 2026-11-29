# 0003 Nutzung der Daten von openAIP

Stand: 29.11.2026 · Status: geklärt (schriftliche Antwort von openAIP an Rene, am 29.11.2026 ins Projekt gegeben)

## Kontext

openAIP liefert Lufträume, Flugplätze, Navaids, Hindernisse und Meldepunkte für Deutschland. Vor M3 war offen, ob ein freies EFB die Daten verwenden und in eigenen Paketen weitergeben darf. Rene hat bei openAIP angefragt; die Antwort liegt ihm als E-Mail vor.

## Was openAIP geantwortet hat

- Die Daten stehen unter **CC BY-NC 4.0** (Namensnennung, nicht kommerziell). Die Lizenz erlaubt, die Daten in jedem Format weiterzugeben, zu verändern und darauf aufzubauen.
- Die Daten müssen für alle frei nutzbar bleiben. Sie dürfen auch mit kostenpflichtigen Anwendungen ausgeliefert werden, solange nicht die Daten selbst verkauft werden, etwa als bezahltes monatliches Update.
- Nach Einschätzung von openAIP bewegt sich OpenFlightDeck vollständig innerhalb der Lizenz.
- Verlangt wird eine **sichtbare Namensnennung von openAIP als Datenquelle**; eine bestimmte Form ist nicht vorgegeben.
- Gewünscht, aber nicht verlangt: bei jedem Datensatz auf den Eintrag bei openAIP verlinken, damit Nutzer Fehler dort melden können.
- Zugang über täglich erzeugte Exportdateien oder über die API. Die API hat großzügige Grenzen; die Antwort 429 muss sauber behandelt werden. Ein eigener Server, der die Daten zwischenspeichert, ist ausdrücklich erwünscht.

## Entscheidung

- openAIP ist die Quelle für Lufträume, Flugplätze, Navaids, Hindernisse und Meldepunkte im MVP.
- Im Manifest jedes Pakets steht: Quelle „openAIP“, Lizenz „CC BY-NC 4.0“, Namensnennung „Daten: openAIP (https://www.openaip.net), CC BY-NC 4.0“. Derselbe Text gehört in den Credits-Bildschirm (APP-001) und in die Anzeige des Datenstands auf der Karte (MAP-005).
- Ein Auszug der Daten liegt als Testdaten im Repository (`fixtures/openaip/`), mit Lizenzvermerk. Für diese Dateien gilt CC BY-NC 4.0, nicht die Lizenz des Codes.
- Die Pipeline arbeitet mit den täglichen Exportdateien und baut daraus eigene Pakete; die App fragt openAIP nie direkt.
- OpenFlightDeck verkauft keine Daten. Sollte es je kostenpflichtige Teile geben, dürfen Datenupdates nicht dazugehören.

## Folgen

- NAV-001 kann mit echten Daten nachgewiesen werden.
- Die Kennung jedes Datensatzes bei openAIP bleibt im Modell (`Origin::record_id`). Damit ist der Link zum Eintrag bei openAIP später möglich; er ist noch nicht gebaut.
- Kommt später der Abruf über die API dazu, braucht er eine Behandlung der Antwort 429.
- Die Lizenz „nicht kommerziell“ gilt für jeden, der die Pakete oder die Testdaten weiterverwendet. Das steht in `fixtures/openaip/README.md`.
