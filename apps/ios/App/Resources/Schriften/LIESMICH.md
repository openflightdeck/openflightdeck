# Schriften der Karte

Die Schriften für die Beschriftung der Karte, je Schrift ein Ordner und darin je Zeichenbereich eine Datei, so wie MapLibre sie erwartet:

```
Schriften/
  NotoSans-Regular/0-255.pbf, 256-511.pbf, 8192-8447.pbf, 8448-8703.pbf
  NotoSans-Medium/…
  NotoSans-Italic/…
  OFL.txt
```

| | |
| --- | --- |
| Schrift | Noto Sans (Regular, Medium, Italic), © 2022 The Noto Project Authors |
| Lizenz | SIL Open Font License 1.1, Wortlaut in `OFL.txt`. Die Schrift darf mit der App weitergegeben werden; die Lizenz muss beiliegen |
| Herkunft | `fonts/Noto Sans Regular`, `Noto Sans Medium` und `Noto Sans Italic` aus <https://github.com/protomaps/basemaps-assets>, Stand des Commits `028c18f713baecad011301ff7a69acc39bcc2ae7`, geladen am 29.11.2026; der Bereich 8448–8703 am 1.12.2026 vom selben Stand |
| Zeichenbereiche | 0–255 (Latein mit Umlauten), 256–511 (erweitertes Latein für Ortsnamen der Nachbarländer), 8192–8447 (Satzzeichen), 8448–8703 (Pfeile für steigenden und sinkenden Verkehr) |

Die Ordner heißen ohne Leerzeichen, weil ihr Name in der Adresse steht, unter der MapLibre die Dateien sucht. Welche Schriften und Bereiche der Kartenstil benutzt, steht in `crates/ofd-core/src/mapstyle.rs` (`FONTS`, `GLYPH_RANGES`); ein Test prüft, dass jede dieser Dateien hier liegt. Fehlen die Schriften im Bündel der App, zeichnet die Karte ohne Beschriftung.

Steht in einer Beschriftung ein Zeichen aus einem Bereich, der hier nicht liegt, zeichnet MapLibre kein Symbol der betroffenen Quelle mehr neu; bei der Quelle der App blieb so am 1.12.2026 das eigene Flugzeug stehen. Deshalb geht jeder Text, den der Kern auf die Karte schreibt, durch `label_text` in `mapstyle.rs`: Zeichen außerhalb der Bereiche werden ersetzt. Das Minuszeichen (U+2212) und „≈“ bringt Noto Sans in diesen Dateien nicht mit; auf der Karte stehen dafür der Halbgeviertstrich und „ca.“.

Für weitere Zeichen (etwa Kyrillisch) kämen weitere Bereiche derselben Quelle dazu.
