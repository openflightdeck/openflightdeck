# Nachgestellte Mitschnitte eines Verkehrsempfängers

Die Dateien hier sind **erfunden**. Kein Stratux und kein FLARM hat sie gesendet. Sie haben das Format, in dem solche Geräte senden, und sind nach den Beschreibungen der Formate gebaut:

- GDL90: „GDL 90 Data Interface Specification“ (Garmin, 560-1058-00 Rev A) und die Erweiterung von ForeFlight, mit der sich ein Gerät vorstellt.
- FLARM: die Sätze `PFLAU` und `PFLAA` nach der Schnittstellenbeschreibung von FLARM, dazu `GPRMC`, `GPGGA` und `PGRMZ`.

| Datei | Inhalt |
| --- | --- |
| `gdl90-nachgestellt.capture` | 15 Sekunden GDL90: Lebenszeichen, Vorstellung des Geräts, eigenes Flugzeug mit Druckhöhe und geometrischer Höhe, fünf Ziele und das Echo des eigenen Transponders |
| `gdl90-nachgestellt.expected.json` | Was der Kern an drei Zeitpunkten daraus lesen muss: eigene Position, je Ziel Entfernung, Peilung, relative Höhe, Steigen oder Sinken, Alter |
| `flarm-nachgestellt.capture` | 15 Sekunden NMEA eines FLARM: eigene Position, Druckhöhe, Zustand, fünf Ziele, darunter eines mit `NoTrack` und eines ohne Richtung, zeitweise eine Warnung |
| `flarm-nachgestellt.expected.json` | Die erwarteten Werte dazu |

Je Zeile eines Mitschnitts: Sekunden seit Beginn, die Art (`gdl90`: ein Datagramm in Hexadezimalziffern; `nmea`: ein Satz) und der Inhalt.

Erzeugt von `tools/traffic-fixtures/make_captures.py`, unabhängig vom Kern: Die Prüfsumme rechnet das Skript selbst und prüft sie gegen das Beispiel der Spezifikation; Entfernung und Peilung kommen von GeographicLib.

```
.venv/bin/pip install geographiclib
.venv/bin/python tools/traffic-fixtures/make_captures.py fixtures/traffic
```

`tools/traffic-fixtures/replay.py` spielt einen Mitschnitt über UDP ab (GDL90 an Port 4000, NMEA an Port 10110), damit sich die App ohne Empfänger ausprobieren lässt.

**Was das nachweist und was nicht:** Der Kern liest das Format richtig und rechnet Entfernung, Peilung und relative Höhe richtig. Dass ein echtes Gerät sich genau so verhält, weist es nicht nach. Dafür braucht es Mitschnitte von einem echten Empfänger; die fehlen noch.
