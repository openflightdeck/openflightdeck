# Schriften der Karte

Hier liegen die Schriften für die Beschriftung der Karte, je Schrift ein Ordner und darin je Zeichenbereich eine Datei, so wie MapLibre sie erwartet:

```
Schriften/
  NotoSans-Regular/0-255.pbf, 256-511.pbf, 8192-8447.pbf
  NotoSans-Medium/…
  NotoSans-Italic/…
```

Welche Schriften und Bereiche der Kartenstil benutzt, steht in `crates/ofd-core/src/mapstyle.rs` (`FONTS`, `GLYPH_RANGES`). Fehlt der Ordner im Bündel der App, zeichnet die Karte ohne Beschriftung.
