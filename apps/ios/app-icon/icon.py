#!/usr/bin/env python3
"""Zeichnet das App-Icon der iPad-App (APP-007).

Aufruf aus der Wurzel des Repos:  python3 apps/ios/app-icon/icon.py

Schreibt die drei Bilder des Icon-Sets nach
apps/ios/App/Resources/Assets.xcassets/AppIcon.appiconset/ und daneben, in
diesen Ordner, dieselben Zeichnungen als SVG. Die Maße stehen nur hier; wer das
Icon ändert, ändert dieses Skript und lässt es neu laufen. Danach prüft
`cargo xtask icon` das Format der Bilder.

Das Zeichen ist das Logo „Route durchs O“ (website/logo.svg) in den Farben der
App (docs/bedienung-c3.md): heller Grund, Schwarz für den Ring, Magenta nur für
die Route, Wegpunkte als Kreise mit Magenta-Ring wie auf der Karte.

Was iPadOS je Erscheinungsbild verlangt:
  hell     deckend, ohne Alphakanal (so will es auch der App Store)
  dunkel   durchsichtiger Grund, das System legt seinen dunklen Grund dahinter
  getönt   Graustufen, deckend; das System färbt nach der Helligkeit ein

Mit `--variant` lassen sich die übrigen Entwürfe aus der Auswahl vom
28.12.2026 zeichnen (schwarz, flugzeug, steigflug). Braucht Pillow.
"""
import argparse
import math
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
ICON_SET = HERE.parent / "App" / "Resources" / "Assets.xcassets" / "AppIcon.appiconset"

SIZE = 1024
CENTER = SIZE / 2
# Gezeichnet wird in vierfacher Größe und dann verkleinert; das glättet die Kanten.
OVERSAMPLING = 4

INK = "#171717"
PAPER = "#f3f3f5"
WHITE = "#ffffff"
BLACK = "#000000"
MAGENTA = "#c4178f"
MAGENTA_NIGHT = "#d43aa8"
BLUE = "#0a59d6"
BLUE_NIGHT = "#6ba8ff"
GRAY = "#bdbdbd"

# Die Maße des Logos (40 Einheiten) mal 16: Ring mit Radius 13 und Strich 5,
# Route mit Strich 3,4 von links unten nach rechts oben, Wegpunkte mit
# Radius 3,6 und Strich 2,6.
RING_RADIUS = 208.0
RING_WIDTH = 80.0
ROUTE_WIDTH = 54.4
WAYPOINT_RADIUS = 57.6
WAYPOINT_WIDTH = 41.6
ROUTE = [(288.0, 720.0), (736.0, 304.0)]
CLIMB = [(220.0, 736.0), (392.0, 736.0), (632.0, 290.0), (804.0, 290.0)]
# Der Positionspfeil der Karte (MapIcons.swift, „ownship“): Spitze, rechts
# hinten, Kerbe, links hinten; Spitze nach oben, um die Mitte des Icons.
OWNSHIP = [(0.0, -89.6), (69.9, 77.1), (0.0, 41.2), (-69.9, 77.1)]
OWNSHIP_OUTLINE = 8.8

# Je Entwurf und Erscheinungsbild: Grund (None ist durchsichtig), Ring (None:
# keiner), Route, Füllung der Wegpunkte (None: keine) und, wo es eines gibt,
# das eigene Flugzeug mit seinem Umriss. Mit Flugzeug hat die Route keine
# Wegpunkte; „climb“ zeichnet sie als Höhenprofil.
VARIANTS = {
    "hell": {
        "light": dict(ground=PAPER, ring=INK, route=MAGENTA, waypoint_fill=WHITE),
        "dark": dict(ground=None, ring=PAPER, route=MAGENTA_NIGHT),
        "tinted": dict(ground=BLACK, ring=WHITE, route=GRAY),
    },
    "schwarz": {
        "light": dict(ground=INK, ring=PAPER, route=MAGENTA_NIGHT),
        "dark": dict(ground=None, ring=PAPER, route=MAGENTA_NIGHT),
        "tinted": dict(ground=BLACK, ring=WHITE, route=GRAY),
    },
    "flugzeug": {
        "light": dict(ground=PAPER, ring=INK, route=MAGENTA, ownship=BLUE, ownship_outline=WHITE),
        "dark": dict(ground=None, ring=PAPER, route=MAGENTA_NIGHT, ownship=BLUE_NIGHT, ownship_outline=INK),
        "tinted": dict(ground=BLACK, ring=GRAY, route="#8a8a8a", ownship=WHITE, ownship_outline=BLACK),
    },
    "steigflug": {
        "light": dict(ground=PAPER, ring=None, route=MAGENTA, waypoint_fill=WHITE, climb=True),
        "dark": dict(ground=None, ring=None, route=MAGENTA_NIGHT, climb=True),
        "tinted": dict(ground=BLACK, ring=None, route="#e8e8e8", climb=True),
    },
}


def shapes(ground, ring, route, waypoint_fill=None, ownship=None, ownship_outline=None, climb=False):
    """Die Formen eines Icons von unten nach oben, in Pixeln des fertigen Bilds.

    ("ground", Farbe), ("circle", Mitte, Radius, Füllung, Linie, Breite),
    ("line", Punkte, Farbe, Breite, runde Enden), ("polygon", Punkte, Füllung,
    Umriss, Breite des Umrisses außen).
    """
    out = []
    if ground:
        out.append(("ground", ground))
    if ring:
        out.append(("circle", (CENTER, CENTER), RING_RADIUS, None, ring, RING_WIDTH))

    path = CLIMB if climb else ROUTE
    line = list(path)
    if not ownship:
        # Die Linie endet auf dem Ring der Wegpunkte, nicht in ihrer Mitte: So
        # bleibt ein Wegpunkt ohne Füllung innen frei, auch auf durchsichtigem
        # Grund.
        line[0] = toward(path[0], path[1], WAYPOINT_RADIUS)
        line[-1] = toward(path[-1], path[-2], WAYPOINT_RADIUS)
    out.append(("line", line, route, ROUTE_WIDTH, bool(ownship)))

    if ownship:
        course = math.atan2(path[-1][0] - path[0][0], -(path[-1][1] - path[0][1]))
        cos, sin = math.cos(course), math.sin(course)
        turned = [(CENTER + x * cos - y * sin, CENTER + x * sin + y * cos) for x, y in OWNSHIP]
        out.append(("polygon", turned, ownship, ownship_outline, OWNSHIP_OUTLINE))
    else:
        for point in (path[0], path[-1]):
            out.append(("circle", point, WAYPOINT_RADIUS, waypoint_fill, route, WAYPOINT_WIDTH))
    return out


def toward(start, target, distance):
    """Der Punkt, der von `start` aus `distance` Pixel in Richtung `target` liegt."""
    dx, dy = target[0] - start[0], target[1] - start[1]
    length = math.hypot(dx, dy)
    return (start[0] + dx / length * distance, start[1] + dy / length * distance)


def to_png(forms, gray=False):
    """Zeichnet die Formen: RGBA mit durchsichtigem Grund, wenn keiner genannt ist, sonst RGB."""
    scale = OVERSAMPLING
    big = SIZE * scale
    opaque = any(form[0] == "ground" for form in forms)
    image = Image.new("RGB" if opaque else "RGBA", (big, big), (0, 0, 0) if opaque else (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)

    def px(points):
        return [(x * scale, y * scale) for x, y in points]

    for form in forms:
        kind = form[0]
        if kind == "ground":
            draw.rectangle([0, 0, big, big], fill=form[1])
        elif kind == "circle":
            _, (cx, cy), radius, fill, line, width = form
            outer = radius + width / 2
            box = [(cx - outer) * scale, (cy - outer) * scale, (cx + outer) * scale, (cy + outer) * scale]
            if fill:
                draw.ellipse(box, fill=fill)
            draw.ellipse(box, outline=line, width=round(width * scale))
        elif kind == "line":
            _, points, color, width, round_ends = form
            draw.line(px(points), fill=color, width=round(width * scale), joint="curve")
            if round_ends:
                for x, y in (points[0], points[-1]):
                    half = width / 2
                    draw.ellipse([(x - half) * scale, (y - half) * scale, (x + half) * scale, (y + half) * scale],
                                 fill=color)
        elif kind == "polygon":
            _, points, fill, line, width = form
            # Erst der Umriss in doppelter Breite, dann die Fläche darüber:
            # So liegt der Umriss nur außen. Die Linie läuft ein Stück über
            # den Anfang hinaus, damit auch die erste Ecke rund wird.
            draw.line(px(points + points[:2]), fill=line, width=round(width * 2 * scale), joint="curve")
            draw.polygon(px(points), fill=fill)

    image = image.resize((SIZE, SIZE), Image.LANCZOS)
    if gray:
        # Graustufen, aber als RGB gespeichert: So liest es jedes Werkzeug gleich.
        image = image.convert("L").convert("RGB")
    return image


def to_svg(forms):
    """Dieselben Formen als SVG."""

    def num(value):
        text = "%.1f" % value
        return text[:-2] if text.endswith(".0") else text

    def path(points):
        return "M" + " L".join("%s,%s" % (num(x), num(y)) for x, y in points)

    out = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 %d %d" width="%d" height="%d">'
           % (SIZE, SIZE, SIZE, SIZE)]
    for form in forms:
        kind = form[0]
        if kind == "ground":
            out.append('<rect width="%d" height="%d" fill="%s"/>' % (SIZE, SIZE, form[1]))
        elif kind == "circle":
            _, (cx, cy), radius, fill, line, width = form
            out.append('<circle cx="%s" cy="%s" r="%s" fill="%s" stroke="%s" stroke-width="%s"/>'
                       % (num(cx), num(cy), num(radius), fill or "none", line, num(width)))
        elif kind == "line":
            _, points, color, width, round_ends = form
            out.append('<path d="%s" fill="none" stroke="%s" stroke-width="%s" stroke-linejoin="round"%s/>'
                       % (path(points), color, num(width), ' stroke-linecap="round"' if round_ends else ""))
        elif kind == "polygon":
            _, points, fill, line, width = form
            out.append('<path d="%s Z" fill="%s" stroke="%s" stroke-width="%s" stroke-linejoin="round"'
                       ' paint-order="stroke"/>' % (path(points), fill, line, num(width * 2)))
    out.append("</svg>")
    return "\n".join(out) + "\n"


def main():
    parser = argparse.ArgumentParser(description="Zeichnet das App-Icon der iPad-App.")
    parser.add_argument("--variant", choices=sorted(VARIANTS), default="hell",
                        help="Entwurf (Standard: hell, das eingecheckte Icon)")
    parser.add_argument("--out", type=Path, default=None,
                        help="Ordner für PNG und SVG statt des Icon-Sets und dieses Ordners")
    args = parser.parse_args()

    png_dir = args.out or ICON_SET
    svg_dir = args.out or HERE
    png_dir.mkdir(parents=True, exist_ok=True)

    for appearance, colors in VARIANTS[args.variant].items():
        forms = shapes(**colors)
        png = png_dir / ("AppIcon-%s.png" % appearance)
        to_png(forms, gray=appearance == "tinted").save(png, optimize=True)
        svg = svg_dir / ("app-icon-%s.svg" % appearance)
        svg.write_text(to_svg(forms), encoding="utf-8")
        print("%s, %s" % (png, svg))


if __name__ == "__main__":
    main()
