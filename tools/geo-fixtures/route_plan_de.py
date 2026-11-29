#!/usr/bin/env python3
"""Erzeugt fixtures/cli/route-plan-de.json (CLI-001).

Für einige Routen durch Deutschland steht hier, welche Lufträume aus dem
openAIP-Export vom 28.11.2026 (fixtures/openaip/, CC BY-NC 4.0) die Route
seitlich kreuzt, mit Ein- und Austritt entlang der Route. Geprüft wird jeder
der 764 Lufträume einzeln, ohne Vorauswahl.

Gerechnet wird unabhängig vom Rust-Kern, auf dem Ellipsoid mit GeographicLib:

- Ein Leg kreuzt die Geodäte durch eine Kante höchstens einmal. Liegen Anfang
  und Ende des Legs auf verschiedenen Seiten dieser Geodäte und die Enden der
  Kante auf verschiedenen Seiten der Geodäte des Legs, wird der Schnittpunkt
  durch Halbieren auf unter einen Millimeter eingegrenzt und geprüft, ob er
  auf der Kante selbst liegt.
- Innen oder außen entscheidet die Zahl der Kanten, die ein Strahl nach außen
  kreuzt; drei Strahlen müssen dasselbe sagen.
- Aus Schnitten und Lage entstehen die Abschnitte mit derselben Buchhaltung
  wie in route_airspace_reference.py (`expected`).

`--selfcheck` rechnet stattdessen die 20 Fälle aus
fixtures/geo/route-airspace-de.json mit diesem schnellen Verfahren nach und
vergleicht sie mit den dort abgelegten Werten des langsamen Verfahrens
(Abtasten in 20-m-Schritten).

Ob die Lufträume selbst stimmen, entscheidet der Vergleich mit der ICAO-Karte.
Das Skript setzt `human_verified` nie auf `true`.

Aufruf:  python3 route_plan_de.py > ../../fixtures/cli/route-plan-de.json
         python3 route_plan_de.py --selfcheck
Braucht: pip install geographiclib
"""
import gzip
import json
import math
import os
import sys

import geographiclib

import route_airspace_reference as ref
from route_airspace_reference import angle_diff, bisect, direct, inv

HERE = os.path.dirname(os.path.abspath(__file__))
FIXTURES = os.path.join(HERE, "..", "..", "fixtures")
EXPORT = os.path.join(FIXTURES, "openaip", "de-2026-11-28")

# Wegpunkte je Route: ICAO-Kennung oder (Breite, Länge).
ROUTES = [
    ("Schönhagen nach Dresden", ["EDAZ", "EDDC"]),
    ("Hamburg nach München", ["EDDH", "EDDM"]),
    ("Köln/Bonn nach Berlin", ["EDDK", "EDDB"]),
    ("Sylt nach Friedrichshafen", ["EDXW", "EDNY"]),
    ("Egelsbach über Mannheim und Schwäbisch Hall nach Bayreuth", ["EDFE", "EDFM", "EDTY", "EDQD"]),
    ("Stuttgart nach Nürnberg", ["EDDS", "EDDN"]),
    ("Schönhagen über einen freien Punkt nach Leipzig/Halle", ["EDAZ", (52.0, 12.0), "EDDP"]),
]

CLASS = {0: "A", 1: "B", 2: "C", 3: "D", 4: "E", 5: "F", 6: "G", 8: "unclassified"}

_edge_cache = {}


def edge_line(a, b):
    key = (a, b)
    if key not in _edge_cache:
        _edge_cache[key] = inv(a, b)
    return _edge_cache[key]


def fast_crossings(start, azi, length, edges, arcs):
    """Strecken ab `start`, bei denen die Geodäte eine Kante kreuzt."""
    if arcs:
        raise RuntimeError("Bögen kommen in den openAIP-Daten nicht vor")
    end = direct(start, azi, length)

    def side_of_leg(p):
        d, az = inv(start, p)
        return math.sin(math.radians(az - azi)) * d

    found = []
    for a, b in edges:
        ab_len, ab_azi = edge_line(a, b)

        def side_of(p, a=a, ab_azi=ab_azi):
            d, az = inv(a, p)
            return math.sin(math.radians(az - ab_azi)) * d

        f0, f1 = side_of(start), side_of(end)
        if f0 == 0.0 or f1 == 0.0:
            raise RuntimeError(f"Punkt liegt genau auf der Geodäte einer Kante: {start} {end} {a} {b}")
        if (f0 > 0) == (f1 > 0):
            continue
        # Umgekehrt müssen auch die beiden Enden der Kante auf verschiedenen
        # Seiten der Geodäte liegen, auf der das Leg verläuft; sonst liegt der
        # Schnittpunkt nicht auf der Kante. Das spart das Halbieren.
        g0, g1 = side_of_leg(a), side_of_leg(b)
        if g0 != 0.0 and g1 != 0.0 and (g0 > 0) == (g1 > 0):
            continue
        s = bisect(lambda s: side_of(direct(start, azi, s)), 0.0, length, f0)
        d, az = inv(a, direct(start, azi, s))
        if d <= ab_len + 1e-3 and abs(angle_diff(az, ab_azi)) < 90.0:
            found.append(s)
    found.sort()
    merged = []
    for s in found:
        if not merged or s - merged[-1] > 0.01:
            merged.append(s)
    return merged


def fast_is_inside(p, edges, arcs, reference, extent_m):
    reach_m = inv(p, reference)[0] + 2.0 * extent_m + 5_000.0
    counts = []
    for azi in (37.3, 151.7, 263.1):
        counts.append(len(fast_crossings(p, azi, reach_m, edges, arcs)) % 2)
    if len(set(counts)) != 1:
        raise RuntimeError(f"Strahlen uneins bei {p}: {counts}")
    return counts[0] == 1


def fast_expected(boundary, route):
    """`expected` aus der Referenz, aber mit dem schnellen Schnitt- und Lagetest."""
    slow = ref.crossings, ref.is_inside
    ref.crossings, ref.is_inside = fast_crossings, fast_is_inside
    try:
        return ref.expected(boundary, route)
    finally:
        ref.crossings, ref.is_inside = slow


def load(kind):
    with gzip.open(os.path.join(EXPORT, f"de_{kind}.json.gz"), "rt", encoding="utf-8") as f:
        return json.load(f)


def limit_text(limit):
    value, unit, datum = limit["value"], limit["unit"], limit["referenceDatum"]
    if unit == 6:
        return f"FL{value:03d}"
    if unit != 1:
        raise RuntimeError(f"Höhe nicht in Fuß oder Flugfläche: {limit}")
    if datum == 0:
        return "GND" if value == 0 else f"{value} ft AGL"
    if datum == 1:
        return f"{value} ft AMSL"
    raise RuntimeError(f"unbekannter Höhenbezug: {limit}")


def selfcheck():
    with open(os.path.join(FIXTURES, "geo", "route-airspace-de.json"), encoding="utf-8") as f:
        cases = json.load(f)["cases"]
    worst = 0.0
    for case in cases:
        route = [tuple(p) for p in case["route"]]
        fast, length = fast_expected(case["boundary"], route)
        if len(fast) != len(case["traversals"]):
            raise SystemExit(f"{case['name']}: {len(fast)} statt {len(case['traversals'])} Abschnitte")
        for got, want in zip(fast, case["traversals"]):
            for end in ("entry", "exit"):
                worst = max(worst, abs(got[end]["distance_m"] - want[end]["distance_m"]))
                if got[end]["crosses_boundary"] != want[end]["crosses_boundary"]:
                    raise SystemExit(f"{case['name']}: {end} anders")
        worst = max(worst, abs(length - case["route_length_m"]))
    print(f"{len(cases)} Fälle, größte Abweichung zum langsamen Verfahren: {worst * 1000:.3f} mm")
    if worst > 0.001:
        raise SystemExit("mehr als ein Millimeter")


def main():
    if sys.argv[1:] == ["--selfcheck"]:
        selfcheck()
        return
    airspaces = load("asp")
    by_code = {}
    for airport in load("apt"):
        code = airport.get("icaoCode")
        if code:
            by_code.setdefault(code, []).append(airport)

    out = []
    for name, refs in ROUTES:
        waypoints = []
        for item in refs:
            if isinstance(item, str):
                (airport,) = by_code[item]
                lon, lat = airport["geometry"]["coordinates"]
                waypoints.append({"ref": item, "name": airport["name"], "position": [lat, lon]})
            else:
                waypoints.append({"ref": f"{item[0]},{item[1]}", "name": None, "position": list(item)})
        route = [tuple(w["position"]) for w in waypoints]
        legs = []
        for a, b in zip(route, route[1:]):
            distance, azimuth = inv(a, b)
            legs.append({"distance_m": distance, "initial_course_deg": azimuth % 360.0})

        crossed = []
        for airspace in airspaces:
            geometry = airspace["geometry"]
            if geometry["type"] != "Polygon" or len(geometry["coordinates"]) != 1:
                raise SystemExit(f"{airspace['name']}: kein einfaches Vieleck")
            ring = [(lat, lon) for lon, lat in geometry["coordinates"][0]]
            if ring[0] == ring[-1]:
                ring = ring[:-1]
            boundary = {"elements": [{"point": [lat, lon]} for lat, lon in ring]}
            traversals, length = fast_expected(boundary, route)
            _edge_cache.clear()
            if not traversals:
                continue
            crossed.append(
                {
                    "openaip_id": airspace["_id"],
                    "name": airspace["name"],
                    "class": CLASS[airspace["icaoClass"]],
                    "lower": limit_text(airspace["lowerLimit"]),
                    "upper": limit_text(airspace["upperLimit"]),
                    "traversals": traversals,
                }
            )
        crossed.sort(key=lambda a: (a["traversals"][0]["entry"]["distance_m"], a["name"]))
        out.append(
            {
                "name": name,
                "waypoints": waypoints,
                "legs": legs,
                "length_m": sum(leg["distance_m"] for leg in legs),
                "airspaces": crossed,
            }
        )
        print(f"{name}: {len(crossed)} Lufträume, {out[-1]['length_m'] / ref.NM:.1f} NM", file=sys.stderr)

    json.dump(
        {
            "id": "CLI-001",
            "description": "Routen durch Deutschland mit allen seitlich gekreuzten Lufträumen",
            "source": (
                "Lufträume und Flugplätze: openAIP (https://www.openaip.net), CC BY-NC 4.0, Export vom 28.11.2026; "
                "Schnitte unabhängig vom Rust-Kern gerechnet mit "
                f"GeographicLib (Python-Paket geographiclib {geographiclib.__version__})"
            ),
            "license": "CC BY-NC 4.0",
            "generated_by": "tools/geo-fixtures/route_plan_de.py",
            "generated_on": "2026-11-29",
            "human_verified": False,
            "routes": out,
        },
        sys.stdout,
        ensure_ascii=False,
        indent=1,
    )
    print()


if __name__ == "__main__":
    main()
