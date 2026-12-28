#!/usr/bin/env python3
"""Baut die Bilder der Website aus den Bildschirmfotos in docs/img.

Aufruf aus der Wurzel des Repos:  python3 website/bilder.py

Jede Zeile in BILDER nennt die Quelle in docs/img und den Namen unter
website/img. Die Bilder sind unveränderte Bildschirmfotos aus dem Simulator,
nur neu gepackt (WebP). Kommen neue Fotos nach docs/img, genügt ein neuer Lauf.
Braucht Pillow mit WebP.

Derselbe Lauf holt das Icon der Website aus dem App-Icon (APP-007): die
Zeichnung aus apps/ios/app-icon/ und das helle Bild aus dem Icon-Set der App.
Ändert sich das App-Icon, genügt auch dafür ein neuer Lauf.
"""
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "docs" / "img"
OUT = ROOT / "website" / "img"
ICON_SRC = ROOT / "apps" / "ios" / "app-icon"
ICON_SET = ROOT / "apps" / "ios" / "App" / "Resources" / "Assets.xcassets" / "AppIcon.appiconset"

# Name unter website/ und Kantenlänge in Pixeln.
ICONS = {
    "app-icon-1024.png": 1024,
    "apple-touch-icon.png": 180,
}

BILDER = {
    # Anflug auf die Kontrollzone Leipzig: die Stufen einer Luftraummeldung
    "flug-hinweis": "c3-meldung-hinweis.jpg",
    "flug-vorsicht": "c3-meldung-vorsicht.jpg",
    "flug-warnung": "c3-meldung-warnung.jpg",
    "flug-bestaetigt": "c3-meldung-bestaetigt.jpg",
    # Planung in vier Schritten
    "planung-route": "c3-planung-route.jpg",
    "planung-flugzeug": "c3-planung-flugzeug.jpg",
    "planung-navlog": "c3-planung-navlog.jpg",
    "planung-briefing": "c3-planung-briefing.jpg",
    "planung-karte": "c3-planung-karte.jpg",
    "planung-notam": "c3-seiten-notam.jpg",
    "planung-flugplan": "c3-seiten-flugplan.jpg",
    # Flug
    "flug-karte": "c3-grundzustand.jpg",
    "flug-ebenen": "c3-ebenen.jpg",
    "flug-profil": "c3-profil-offen.jpg",
    "flug-nearest": "c3-blatt-nearest.jpg",
    "flug-checkliste": "c3-blatt-checkliste.jpg",
    "flug-navlog": "c3-blatt-navlog.jpg",
    "flug-zielplatz": "c3-zielplatz-anflug.jpg",
    # Nacht
    "nacht-karte": "c3-nacht.jpg",
    "nacht-navlog": "c3-blatt-nacht-navlog.jpg",
    "nacht-planung": "c3-planung-nacht.jpg",
    # Nachbereitung
    "nach-zahlen": "c3-seiten-nachbereitung.jpg",
    "nach-logbuch": "c3-seiten-logbuch.jpg",
    # Flugzeug
    "beladeblatt": "c3-seiten-beladeblatt.jpg",
}


def icons() -> None:
    """Das Icon der Website ist das App-Icon (APP-007), hell und unverändert."""
    svg = ICON_SRC / "app-icon-light.svg"
    (ROOT / "website" / "app-icon.svg").write_text(svg.read_text(encoding="utf-8"), encoding="utf-8")
    print("app-icon-light.svg -> app-icon.svg")

    image = Image.open(ICON_SET / "AppIcon-light.png").convert("RGB")
    for name, size in ICONS.items():
        target = ROOT / "website" / name
        scaled = image if image.size == (size, size) else image.resize((size, size), Image.LANCZOS)
        scaled.save(target, "PNG", optimize=True)
        print(f"AppIcon-light.png -> {name} {size}x{size} {target.stat().st_size // 1024} KB")


def main() -> None:
    icons()
    OUT.mkdir(parents=True, exist_ok=True)
    for name, source in BILDER.items():
        image = Image.open(SRC / source).convert("RGB")
        target = OUT / f"{name}.webp"
        image.save(target, "WEBP", quality=84, method=6)
        print(f"{source} -> img/{target.name} {image.size[0]}x{image.size[1]} {target.stat().st_size // 1024} KB")


if __name__ == "__main__":
    main()
