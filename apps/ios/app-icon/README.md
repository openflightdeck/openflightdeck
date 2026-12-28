# App-Icon

Das Icon der iPad-App (APP-007): das Zeichen „Route durchs O“ aus `website/logo.svg` in den Farben der App (`docs/bedienung-c3.md`). Heller Grund, schwarzer Ring, Magenta nur für die Route, die Wegpunkte als Kreise mit Magenta-Ring wie auf der Karte. Kein Text, keine Verläufe, keine Schatten; Rundung, Glanz und Schatten legt iPadOS selbst darüber.

| Datei | Inhalt |
| --- | --- |
| `icon.py` | Zeichnet das Icon. Die Maße und Farben stehen nur hier |
| `app-icon-light.svg`, `app-icon-dark.svg`, `app-icon-tinted.svg` | Dieselben Zeichnungen als SVG, vom Skript geschrieben; zum Ansehen und für die Website |
| `../App/Resources/Assets.xcassets/AppIcon.appiconset/` | Die drei Bilder, die in die App kommen, und `Contents.json` |

## Die drei Fassungen

iPadOS zeigt das Icon je nach Einstellung des Home-Bildschirms hell, dunkel oder getönt. Was Apple dafür verlangt ([Configuring your app icon using an asset catalog](https://developer.apple.com/documentation/xcode/configuring-your-app-icon), gelesen am 28.12.2026):

- **Hell** (`AppIcon-light.png`): deckend, ohne Alphakanal. Es ist zugleich das Icon im App Store; ein Alphakanal fällt dort erst beim Hochladen auf.
- **Dunkel** (`AppIcon-dark.png`): durchsichtiger Grund. Dahinter legt das System seinen eigenen dunklen Grund.
- **Getönt** (`AppIcon-tinted.png`): Graustufen, deckend. Das System färbt nach der Helligkeit ein: Weiß bekommt die ganze Farbe, Schwarz keine.

Jedes Bild ist 1024 × 1024 Pixel groß und quadratisch; die runden Ecken schneidet das System. Das Zeichen bleibt deshalb in der Mitte.

## Neu zeichnen

Aus der Wurzel des Repos, mit Python 3 und Pillow:

```bash
python3 apps/ios/app-icon/icon.py
cargo xtask icon
```

Das Skript schreibt die drei PNG in das Icon-Set und die drei SVG in diesen Ordner. `cargo xtask icon` prüft danach, was sich ohne Xcode prüfen lässt: dass `Contents.json` genau die drei Fassungen nennt, dass jedes Bild die verlangte Größe und den verlangten Farbtyp hat und dass `project.yml` Katalog und Icon-Set nennt. Dieselbe Prüfung läuft in `cargo xtask ci`.

Ob das Icon gut aussieht, prüft kein Test. Nach einer Änderung im Simulator und auf dem iPad ansehen, auch klein (Einstellungen, Suche) und in allen drei Fassungen.

## Die anderen Entwürfe

Zur Auswahl standen am 28.12.2026 vier Entwürfe, jeder groß, in drei kleinen Größen und darunter dunkel und getönt:

![Die vier Entwürfe des App-Icons nebeneinander](../../../docs/img/app-icon-entwuerfe.jpg)

Rene hat „hell“ gewählt, das ist das eingecheckte Icon; die anderen zeichnet das Skript mit `--variant`:

```bash
python3 apps/ios/app-icon/icon.py --variant schwarz --out /tmp/icon-schwarz
```

- `hell`: das Zeichen auf hellem Grund, wie die App bei Tag
- `schwarz`: dasselbe Zeichen auf schwarzem Grund
- `flugzeug`: im O der blaue Positionspfeil der Karte auf der Route, ohne Wegpunkte
- `steigflug`: ohne O, die Route als Steigflug zwischen zwei Wegpunkten

Ohne `--out` ersetzt das Skript das eingecheckte Icon.
