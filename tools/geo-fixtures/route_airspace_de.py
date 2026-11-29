#!/usr/bin/env python3
"""Erzeugt fixtures/geo/route-airspace-de.json (GEO-004).

20 Fälle mit echten Lufträumen und echten Flugplätzen aus dem openAIP-Export
für Deutschland vom 28.11.2026 (fixtures/openaip/, CC BY-NC 4.0). Jede Route
führt geradlinig von einem Flugplatz zu einem anderen und kreuzt dabei einen
ausgewählten Luftraum.

Die erwarteten Ein- und Austrittspunkte rechnet dieses Skript mit demselben
unabhängigen Verfahren wie route_airspace_reference.py (GeographicLib auf dem
Ellipsoid, Abtasten und Eingrenzen), nicht mit dem Rust-Kern.

Ob die Lufträume selbst stimmen, entscheidet der Vergleich mit der ICAO-Karte.
Das Skript setzt deshalb `human_verified` nie auf `true`.

Aufruf:  python3 route_airspace_de.py > ../../fixtures/geo/route-airspace-de.json
Braucht: pip install geographiclib
"""
import gzip
import json
import math
import os
import sys

import geographiclib

from route_airspace_reference import NM, expected, inv

HERE = os.path.dirname(os.path.abspath(__file__))
EXPORT = os.path.join(HERE, "..", "..", "fixtures", "openaip", "de-2026-11-28")

KIND = {1: "restricted", 4: "ctr", 5: "tmz", 6: "rmz", 7: "tma"}
CLASS = {0: "A", 1: "B", 2: "C", 3: "D", 4: "E", 5: "F", 6: "G", 8: "unclassified"}
# Wie viele Fälle je Art von Luftraum.
WANTED = [(4, 8), (6, 3), (5, 3), (1, 4), (7, 2)]
# Flugplätze, zwischen denen geplant wird: Verkehrsflughäfen, Flugplätze, IFR-Plätze.
AIRPORT_TYPES = (0, 2, 3, 9)


def load(kind):
    with gzip.open(os.path.join(EXPORT, f"de_{kind}.json.gz"), "rt", encoding="utf-8") as f:
        return json.load(f)


def limit_text(limit):
    value, unit, datum = limit["value"], limit["unit"], limit["referenceDatum"]
    if unit == 6:
        return f"FL{value:03d}"
    if datum == 0:
        return "GND" if value == 0 else f"{value} ft AGL"
    return f"{value} ft AMSL"


def inside_flat(p, ring):
    """Punkt im Vieleck, in der Ebene von Länge und Breite. Nur für die Auswahl."""
    lat, lon = p
    hit = False
    for (lat1, lon1), (lat2, lon2) in zip(ring, ring[1:] + ring[:1]):
        if (lat1 > lat) != (lat2 > lat):
            if lon < lon1 + (lat - lat1) * (lon2 - lon1) / (lat2 - lat1):
                hit = not hit
    return hit


def flat_distance_nm(a, b):
    scale = math.cos(math.radians((a[0] + b[0]) / 2))
    return math.hypot((a[0] - b[0]) * 60, (a[1] - b[1]) * 60 * scale)


def flat_profile(a, b, ring, steps=400):
    """Anteil der Route im Luftraum und kleinster Abstand der Route zu einer Ecke, grob."""
    inside = 0
    for i in range(steps + 1):
        t = i / steps
        p = (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)
        inside += inside_flat(p, ring)
    return inside / (steps + 1)


def main():
    airspaces = load("asp")
    airports = [
        a for a in load("apt")
        if a.get("icaoCode") and a["type"] in AIRPORT_TYPES
    ]
    fields = [
        (a["icaoCode"], a["name"], (a["geometry"]["coordinates"][1], a["geometry"]["coordinates"][0]))
        for a in airports
    ]
    fields.sort()

    cases = []
    used_fields = set()
    for kind, wanted in WANTED:
        candidates = [
            a for a in airspaces
            if a["type"] == kind and 4 <= len(a["geometry"]["coordinates"][0]) <= 80
            and "activeFrom" not in a and "activeUntil" not in a
        ]
        candidates.sort(key=lambda a: (a["name"], a["_id"]))
        # Gleichmäßig über die sortierte Liste verteilen, damit nicht alle Fälle
        # aus derselben Gegend kommen.
        step = max(1, len(candidates) // (wanted * 3))
        found = 0
        spread = candidates[::step]
        rest = [a for a in candidates if a not in spread]
        for airspace in spread + rest:
            if found == wanted:
                break
            ring = [(lat, lon) for lon, lat in airspace["geometry"]["coordinates"][0][:-1]]
            centre = (sum(p[0] for p in ring) / len(ring), sum(p[1] for p in ring) / len(ring))
            near = [f for f in fields if flat_distance_nm(f[2], centre) <= 35 and f[0] not in used_fields]
            best = None
            # Jeder vierte Fall soll in einem Luftraum beginnen, wenn dort ein Platz liegt.
            want_inside_start = len(cases) % 4 == 3
            for a in near:
                a_inside = inside_flat(a[2], ring)
                if a_inside != want_inside_start:
                    continue
                for b in near:
                    if a[0] == b[0] or inside_flat(b[2], ring):
                        continue
                    length = flat_distance_nm(a[2], b[2])
                    if not 12 <= length <= 45:
                        continue
                    share = flat_profile(a[2], b[2], ring)
                    if share * length < 2.5:
                        continue
                    score = abs(share * length - 6.0)
                    if best is None or score < best[0]:
                        best = (score, a, b)
            if best is None:
                continue
            _, a, b = best
            used_fields.update((a[0], b[0]))
            cases.append((airspace, ring, a, b))
            found += 1
        if found < wanted:
            raise SystemExit(f"Art {kind}: nur {found} von {wanted} Fällen gefunden")

    out = []
    for number, (airspace, ring, a, b) in enumerate(cases, start=1):
        boundary = {"elements": [{"point": [lat, lon]} for lat, lon in ring]}
        route = [list(a[2]), list(b[2])]
        traversals, length = expected(boundary, [tuple(p) for p in route])
        if not traversals:
            raise SystemExit(f"Fall {number}: Route kreuzt {airspace['name']} doch nicht")
        _, course = inv(a[2], b[2])
        out.append(
            {
                "name": f"{number:02d} {a[0]} nach {b[0]} durch {airspace['name']}",
                "from": {"icao": a[0], "name": a[1]},
                "to": {"icao": b[0], "name": b[1]},
                "course_deg": round(course % 360.0, 1),
                "airspace": {
                    "name": airspace["name"],
                    "kind": KIND[airspace["type"]],
                    "class": CLASS[airspace["icaoClass"]],
                    "lower": limit_text(airspace["lowerLimit"]),
                    "upper": limit_text(airspace["upperLimit"]),
                    "openaip_id": airspace["_id"],
                },
                "boundary": boundary,
                "route": route,
                "route_length_m": length,
                "traversals": traversals,
                "verification": {"verified_by": None, "verified_on": None, "chart": None, "remark": None},
            }
        )
        print(f"{out[-1]['name']}: {len(traversals)} Abschnitte, {length / NM:.1f} NM", file=sys.stderr)

    json.dump(
        {
            "id": "GEO-004",
            "description": "Schnitt Route–Luftraum mit echten Lufträumen und Flugplätzen in Deutschland",
            "source": (
                "Lufträume und Flugplätze: openAIP (https://www.openaip.net), CC BY-NC 4.0, Export vom 28.11.2026; "
                "erwartete Punkte unabhängig vom Rust-Kern gerechnet mit "
                f"GeographicLib (Python-Paket geographiclib {geographiclib.__version__})"
            ),
            "license": "CC BY-NC 4.0",
            "generated_by": "tools/geo-fixtures/route_airspace_de.py",
            "generated_on": "2026-11-29",
            "human_verified": False,
            "cases": out,
        },
        sys.stdout,
        ensure_ascii=False,
        indent=1,
    )
    print()


if __name__ == "__main__":
    main()
