# 0004 Datenpakete: Schlüssel, Ablage und große Dateien

Stand: 29.11.2026 · Status: entschieden (Rene, 29.11.2026: Schlüssel erzeugen, Pakete über GitHub verteilen, zu große Dateien teilen)

## Kontext

M3 verlangt ein signiert ausgeliefertes Paket. Der Bau stand, es fehlten ein echter Signaturschlüssel und ein Ort, von dem die App die Pakete lädt. Ein eigener Server soll dafür nicht nötig sein.

## Entscheidung

### Schlüssel

- Die Pipeline signiert mit einem Ed25519-Schlüssel, erzeugt am 29.11.2026. Der geheime Teil liegt als Datei `~/.config/openflightdeck/pipeline.key` auf dem Rechner, der die Pakete baut, lesbar nur für den Besitzer. Er steht nie im Repository, nie in der App und nie in einem Chat. Eine Sicherung gehört in den Passwortmanager des Maintainers.
- Der öffentliche Teil steht in `ofd_core::packages::TRUSTED_PACKAGE_KEYS`. Die App prüft jedes Paket mit `open_trusted_package` dagegen, bevor sie eine Datei benutzt.
- Ablösen: neuen Schlüssel erzeugen, seinen öffentlichen Teil zusätzlich eintragen, mit einer App-Version ausliefern, danach erst mit dem neuen signieren. Der alte Eintrag bleibt, solange noch Pakete von ihm im Umlauf sind.
- Ist der geheime Schlüssel verloren, gilt derselbe Weg. Ist er in fremde Hände geraten, wird der alte Eintrag mit der nächsten App-Version entfernt und alle Pakete werden neu signiert.

### Ablage

- Pakete liegen als Releases im Repository `openflightdeck/openflightdeck` auf GitHub. Ein Release je Paket und Version, mit dem Tag `<art>-<region>-<version>`, zum Beispiel `navdata-de-2026-11-28.1`. Die Version ist der Datenstand mit laufender Nummer.
- Fünf Pakete für Deutschland: `navdata` (SQLite), `luftfahrtlayer` (PMTiles, aus den Navigationsdaten gleichen Stands), `karte` (Basiskarte), `gelaende` (Geländedatei) und seit dem 29.11.2026 `schummerung` (Höhenkacheln, aus denen die Karte die Geländeschummerung zeichnet). Der Luftfahrtlayer ist ein eigenes Paket, weil er mit den Navigationsdaten wechselt und nicht mit der 3 GB großen Basiskarte.
- Solange die App nicht für die Navigation freigegeben ist, sind die Releases als Vorabversion markiert und tragen den Hinweis „nicht für die Navigation“.
- Jedes Release nennt Quelle und Lizenz seiner Daten. Für openAIP gilt CC BY-NC 4.0 (siehe [0003](0003-openaip-nutzung.md)): Die Pakete werden nicht verkauft.

### Große Dateien

- GitHub nimmt je Datei weniger als 2 GiB an. Eine größere Datei wird für die Ablage in Teile von 1 GiB geschnitten (`ofd-pipeline split`); eine Liste `<datei>.teile.json` nennt Reihenfolge, Größe und Prüfsumme der Teile. Nach dem Laden setzt `join_parts` sie wieder zusammen.
- Das Paket selbst ändert sich dadurch nicht: Das signierte Manifest nennt die ganze Datei. Die Teileliste ist nicht signiert und muss es nicht sein, weil die zusammengesetzte Datei gegen das Manifest geprüft wird.

### Bau

- Bis zur Beta baut ein Maintainer die Pakete von Hand mit den Befehlen aus `pipeline/README.md`. Ein regelmäßiger Lauf ohne Mensch (täglicher Export von openAIP, Bau, Veröffentlichung) kommt vor der Beta (M12); er braucht eine Antwort auf die Frage, wo der geheime Schlüssel dann liegt. Die Antwort steht seit dem 27.12.2026 in [0013](0013-datenlauf.md): Der Lauf bekommt einen eigenen Schlüssel, der in der App nur für Navigationsdaten, Luftfahrtlayer und NOTAMs gilt.

## Folgen

- Das Abnahmekriterium von M3, „signiert ausgeliefert“, ist erfüllt: Die vier Pakete vom 29.11.2026 sind veröffentlicht, wieder heruntergeladen und mit dem Schlüssel der App geprüft.
- Die App braucht für den Download (ab M5) nur HTTPS zu GitHub, das Zusammensetzen geteilter Dateien und die vorhandene Paketprüfung.
- Wächst der Bedarf (viele Nutzer, viele Regionen), kann die Ablage wechseln, ohne dass sich am Paketformat etwas ändert.
