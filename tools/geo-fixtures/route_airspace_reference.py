#!/usr/bin/env python3
"""Erzeugt fixtures/geo/route-airspace.json (GEO-004).

20 erfundene Lufträume in Deutschland mit Routen und den erwarteten Ein- und
Austrittspunkten. Die Formen sind an echte angelehnt (Kontrollzone als
Rechteck, Kreis, Rechteck mit runden Enden, Sektor), aber frei erfunden: Es
sind keine veröffentlichten Lufträume und keine Navigationsdaten.

Die erwarteten Punkte rechnet dieses Skript auf einem anderen Weg aus als der
Rust-Kern, damit ein Fehler nicht auf beiden Seiten gleich ausfällt:

- Der Kern zerlegt Bögen in Sehnen und rechnet Lage und Schnitte mit
  Vektoren auf einer Kugel.
- Dieses Skript bleibt auf dem Ellipsoid (GeographicLib): Es tastet die Route
  in kleinen Schritten ab, sucht Vorzeichenwechsel gegenüber jeder Kante
  (Seite der Geodäte) und jedem Bogen (Abstand zum Mittelpunkt minus Radius)
  und grenzt den Schnittpunkt durch Halbieren auf unter einen Millimeter ein.
  Innen oder außen entscheidet die Zahl der Schnitte eines Strahls nach außen.

Aufruf:  python3 route_airspace_reference.py > ../../fixtures/geo/route-airspace.json
Braucht: pip install geographiclib
"""
import json
import math
import sys

import geographiclib
from geographiclib.geodesic import Geodesic

G = Geodesic.WGS84
NM = 1852.0
STEP_M = 20.0


def inv(a, b):
    r = G.Inverse(a[0], a[1], b[0], b[1])
    return r["s12"], r["azi1"]


def direct(a, azi, s):
    r = G.Direct(a[0], a[1], azi, s)
    return (r["lat2"], r["lon2"])


def rounded(p):
    return [round(p[0], 6), round(p[1], 6)]


def offset(p, azi, nm):
    """Punkt `nm` Seemeilen von `p` in Richtung `azi`, auf 6 Stellen gerundet."""
    return tuple(rounded(direct(p, azi, nm * NM)))


def angle_diff(a, b):
    """a − b in Grad, über −180 bis 180."""
    d = (a - b) % 360.0
    return d - 360.0 if d > 180.0 else d


# ---------------------------------------------------------------------------
# Grenze in Kanten und Bögen zerlegen
# ---------------------------------------------------------------------------


def primitives(boundary):
    """Liefert (Kanten, Bögen, Ankerpunkte) einer Grenze aus der JSON-Form."""
    if "circle" in boundary:
        c = tuple(boundary["circle"]["center"])
        r = boundary["circle"]["radius_m"]
        return [], [{"center": c, "az0": 0.0, "sweep": 360.0, "r0": r, "r1": r}], []
    anchors = []  # (Punkt, kommt als Bogenende?)
    edges, arcs = [], []
    last = None
    first = None
    for element in boundary["elements"]:
        if "point" in element:
            p = tuple(element["point"])
            if last is not None:
                edges.append((last, p))
            last = p
            first = first or p
            anchors.append(p)
        else:
            arc = element["arc"]
            c, s, e = tuple(arc["center"]), tuple(arc["start"]), tuple(arc["end"])
            if last is not None:
                edges.append((last, s))
            first = first or s
            r0, az0 = inv(c, s)
            r1, az1 = inv(c, e)
            turn = angle_diff(az1, az0)
            sweep = turn % 360.0 if arc["direction"] == "cw" else -((-turn) % 360.0)
            arcs.append({"center": c, "az0": az0, "sweep": sweep, "r0": r0, "r1": r1})
            last = e
            anchors += [s, e]
    edges.append((last, first))
    edges = [(a, b) for a, b in edges if inv(a, b)[0] > 0.01]
    return edges, arcs, anchors


def arc_fraction(arc, az):
    """Lage der Richtung `az` (vom Mittelpunkt) auf dem Bogen, 0 = Anfang, 1 = Ende."""
    if abs(arc["sweep"]) >= 360.0:
        return 0.5
    if arc["sweep"] >= 0:
        along = (az - arc["az0"]) % 360.0
    else:
        along = -((arc["az0"] - az) % 360.0)
    return along / arc["sweep"]


# ---------------------------------------------------------------------------
# Schnitte einer Geodäte mit Kanten und Bögen
# ---------------------------------------------------------------------------


def bisect(f, lo, hi, flo):
    for _ in range(60):
        mid = (lo + hi) / 2.0
        fm = f(mid)
        if (fm > 0) == (flo > 0):
            lo, flo = mid, fm
        else:
            hi = mid
        if hi - lo < 1e-5:
            break
    return (lo + hi) / 2.0


def crossings(start, azi, length, edges, arcs):
    """Strecken ab `start`, bei denen die Geodäte die Grenze kreuzt."""
    samples = max(2, int(math.ceil(length / STEP_M)) + 1)
    stations = [length * i / (samples - 1) for i in range(samples)]
    points = [direct(start, azi, s) for s in stations]
    found = []

    for a, b in edges:
        ab_len, ab_azi = inv(a, b)

        def side(s, a=a, ab_azi=ab_azi):
            d, az = inv(a, direct(start, azi, s))
            return math.sin(math.radians(az - ab_azi)) * d

        values = [side(s) for s in stations]
        for i in range(samples - 1):
            if values[i] == 0.0 or (values[i] > 0) != (values[i + 1] > 0):
                s = bisect(side, stations[i], stations[i + 1], values[i] or 1e-300)
                d, az = inv(a, direct(start, azi, s))
                if d <= ab_len + 1e-3 and abs(angle_diff(az, ab_azi)) < 90.0:
                    found.append(s)

    for arc in arcs:

        def gap(s, arc=arc):
            d, az = inv(arc["center"], direct(start, azi, s))
            f = min(1.0, max(0.0, arc_fraction(arc, az)))
            return d - (arc["r0"] + (arc["r1"] - arc["r0"]) * f)

        values = [gap(s) for s in stations]
        for i in range(samples - 1):
            if values[i] == 0.0 or (values[i] > 0) != (values[i + 1] > 0):
                s = bisect(gap, stations[i], stations[i + 1], values[i] or 1e-300)
                _, az = inv(arc["center"], direct(start, azi, s))
                f = arc_fraction(arc, az)
                if -1e-9 <= f <= 1.0 + 1e-9:
                    found.append(s)

    found.sort()
    merged = []
    for s in found:
        if not merged or s - merged[-1] > 0.01:
            merged.append(s)
    return merged


def is_inside(p, edges, arcs, reference, extent_m):
    """Innen, wenn ein Strahl nach außen die Grenze ungerade oft kreuzt.

    Der Strahl ist so lang, dass er sicher außerhalb endet: Abstand zum
    Bezugspunkt der Grenze plus deren doppelte Ausdehnung.
    """
    reach_m = inv(p, reference)[0] + 2.0 * extent_m + 5_000.0
    counts = []
    for azi in (37.3, 151.7, 263.1):
        counts.append(len(crossings(p, azi, reach_m, edges, arcs)) % 2)
    if len(set(counts)) != 1:
        raise RuntimeError(f"Strahlen uneins bei {p}: {counts}")
    return counts[0] == 1


# ---------------------------------------------------------------------------
# Erwartete Abschnitte einer Route
# ---------------------------------------------------------------------------


def expected(boundary, route):
    edges, arcs, anchors = primitives(boundary)
    if "circle" in boundary:
        reference = tuple(boundary["circle"]["center"])
        extent = boundary["circle"]["radius_m"]
    else:
        reference = anchors[0]
        extent = max(inv(reference, q)[0] for q in anchors)
        extent += 2.0 * max([a["r0"] for a in arcs] + [0.0])

    spans = []  # (Anfang, Ende, innen), Punkte als (Strecke, Position, Leg, an der Grenze)
    offset_m = 0.0
    for leg, (a, b) in enumerate(zip(route, route[1:])):
        length, azi = inv(a, b)
        cuts = [0.0] + crossings(a, azi, length, edges, arcs) + [length]
        nodes = []
        for i, s in enumerate(cuts):
            edge_node = 0 < i < len(cuts) - 1
            pos = a if i == 0 else b if i == len(cuts) - 1 else direct(a, azi, s)
            nodes.append((offset_m + s, pos, leg, edge_node))
        for n0, n1 in zip(nodes, nodes[1:]):
            if n1[0] - n0[0] < 0.01:
                continue
            mid = direct(a, azi, (n0[0] + n1[0]) / 2.0 - offset_m)
            spans.append((n0, n1, is_inside(mid, edges, arcs, reference, extent)))
        offset_m += length

    result = []
    current = None
    for i, (n0, n1, inside) in enumerate(spans):
        if inside:
            if current is None:
                current = [n0, n1, i == 0]
            else:
                current[1] = n1
        elif current is not None:
            result.append((current[0], current[1], current[2], False))
            current = None
    if current is not None:
        result.append((current[0], current[1], current[2], True))

    out = []
    for entry, exit_, from_start, to_end in result:
        out.append(
            {
                "entry": {
                    "position": [entry[1][0], entry[1][1]],
                    "distance_m": entry[0],
                    "leg": entry[2],
                    "crosses_boundary": not from_start,
                },
                "exit": {
                    "position": [exit_[1][0], exit_[1][1]],
                    "distance_m": exit_[0],
                    "leg": exit_[2],
                    "crosses_boundary": not to_end,
                },
            }
        )
    return out, offset_m


def main():
    # ---------------------------------------------------------------------------
    # Die 20 Fälle
    # ---------------------------------------------------------------------------


    def points(*ps):
        return {"elements": [{"point": list(p)} for p in ps]}


    def arc(center, start, end, direction):
        return {"arc": {"center": list(center), "start": list(start), "end": list(end), "direction": direction}}


    def point(p):
        return {"point": list(p)}


    def rectangle(center, axis_azi, half_length_nm, half_width_nm):
        """Rechteck um `center`, Längsachse in Richtung `axis_azi`. Ecken im Uhrzeigersinn."""
        ends = [offset(center, axis_azi, half_length_nm), offset(center, axis_azi + 180, half_length_nm)]
        return [
            offset(ends[0], axis_azi - 90, half_width_nm),
            offset(ends[0], axis_azi + 90, half_width_nm),
            offset(ends[1], axis_azi + 90, half_width_nm),
            offset(ends[1], axis_azi - 90, half_width_nm),
        ]


    cases = []


    def case(name, note, boundary, route):
        route = [list(rounded(p)) for p in route]
        cases.append({"name": name, "note": note, "boundary": boundary, "route": route})


    # Bezugspunkte (frei gewählt, keine Flugplätze).
    A = (52.40, 13.50)  # südlich von Berlin
    B = (50.00, 8.60)  # Rhein-Main
    C = (48.35, 11.80)  # nördlich von München
    D = (53.60, 10.00)  # Hamburg
    E = (51.10, 13.80)  # Dresden
    F = (49.20, 7.10)  # Saarland
    H = (51.30, 9.50)  # Mitte Deutschlands

    rect_a = rectangle(A, 90, 6, 3.5)
    case("01 Rechteck, gerade durch", "Kontrollzonen-Form, Route in Längsrichtung mitten hindurch",
         points(*rect_a), [offset(A, 270, 15), offset(A, 90, 15)])
    case("02 Rechteck, Ecke angeschnitten", "Route schneidet schräg eine Ecke ab",
         points(*rect_a), [offset(rect_a[0], 300, 6), offset(rect_a[0], 150, 5)])
    case("03 Rechteck, Start innen", "Route beginnt im Luftraum und verlässt ihn nach Norden",
         points(*rect_a), [offset(A, 200, 1), offset(A, 10, 12)])
    case("04 Rechteck, Ziel innen", "Route kommt von Süden und endet im Luftraum",
         points(*rect_a), [offset(A, 170, 14), offset(A, 60, 2)])
    case("05 Rechteck, ganz innen", "Route beginnt und endet im Luftraum",
         points(*rect_a), [offset(A, 250, 4), offset(A, 80, 5)])
    case("06 Rechteck, knapp vorbei", "Route läuft 0,3 NM nördlich parallel zur Grenze vorbei",
         points(*rect_a), [offset(offset(A, 0, 3.8), 270, 12), offset(offset(A, 0, 3.8), 90, 12)])

    case("07 Kreis, durch die Mitte", "Kreis mit 5 NM Radius, Route durch den Mittelpunkt",
         {"circle": {"center": list(B), "radius_m": 5 * NM}}, [offset(B, 225, 12), offset(B, 45, 12)])
    case("08 Kreis, kurze Sehne", "Route 4,5 NM vom Mittelpunkt entfernt, flacher Schnitt",
         {"circle": {"center": list(B), "radius_m": 5 * NM}},
         [offset(offset(B, 0, 4.5), 270, 10), offset(offset(B, 0, 4.5), 90, 10)])
    case("09 Kreis, knapp vorbei", "Kreis mit 2 km Radius, Route 200 m am Rand vorbei",
         {"circle": {"center": list(B), "radius_m": 2000.0}},
         [offset(offset(B, 90, 2200 / NM), 180, 5), offset(offset(B, 90, 2200 / NM), 0, 5)])
    case("10 Kreis, Kurve innen", "Zwei Legs, der Wegpunkt liegt im Kreis",
         {"circle": {"center": list(C), "radius_m": 10 * NM}},
         [offset(C, 200, 18), offset(C, 320, 3), offset(C, 80, 20)])

    # Rechteck mit runden Enden: zwei Halbkreise im Uhrzeigersinn, Längsachse 70°.
    end1, end2 = offset(D, 70, 5), offset(D, 250, 5)
    stadium = {"elements": [
        arc(end1, offset(end1, 340, 3), offset(end1, 160, 3), "cw"),
        arc(end2, offset(end2, 160, 3), offset(end2, 340, 3), "cw"),
    ]}
    case("11 Runde Enden, längs", "Rechteck mit Halbkreisen an beiden Enden, Route entlang der Längsachse",
         stadium, [offset(D, 250, 14), offset(D, 70, 14)])
    case("12 Runde Enden, quer", "dieselbe Form, Route quer durch ein rundes Ende",
         stadium, [offset(end1, 340, 8), offset(offset(end1, 70, 1.5), 160, 8)])

    # Sektor: Spitze im Mittelpunkt, Bogen von 30° bis 120° mit 8 NM.
    sector = {"elements": [point(E), arc(E, offset(E, 30, 8), offset(E, 120, 8), "cw")]}
    case("13 Sektor, Bogen und Kante", "Tortenstück, Route kreuzt den Bogen und eine gerade Kante",
         sector, [offset(E, 60, 14), offset(E, 170, 6)])
    case("14 Sektor, über die Spitze", "Route läuft 0,2 NM an der Spitze vorbei durch den Sektor",
         sector, [offset(offset(E, 75, 0.2), 345, 8), offset(offset(E, 75, 0.2), 165, 8)])

    # Rechteck mit ausgeschnittenem Halbkreis (Bogen gegen den Uhrzeigersinn).
    rect_f = rectangle(F, 0, 8, 5)
    bite_center = offset(F, 90, 5)
    notched = {"elements": [
        point(rect_f[0]),
        point(rect_f[1]),
        arc(bite_center, offset(bite_center, 0, 3), offset(bite_center, 180, 3), "ccw"),
        point(rect_f[2]),
        point(rect_f[3]),
    ]}
    case("15 Ausschnitt, zwei Abschnitte", "Rechteck mit halbrundem Ausschnitt, Route durchquert den Ausschnitt",
         notched, [offset(offset(F, 90, 4), 0, 14), offset(offset(F, 90, 4), 180, 14)])
    case("16 Ausschnitt, am Bogen entlang", "Route quer durch das Rechteck, berührt den Ausschnitt nicht",
         notched, [offset(offset(F, 0, 5), 270, 12), offset(offset(F, 0, 5), 90, 12)])

    # L-förmiges Vieleck (einspringende Ecke).
    o = offset(H, 225, 8)
    ell = [o, offset(o, 0, 12), offset(offset(o, 0, 12), 90, 4), offset(offset(o, 0, 4), 90, 4),
           offset(offset(o, 0, 4), 90, 12), offset(o, 90, 12)]
    case("17 L-Form, beide Schenkel", "Route kreuzt beide Schenkel und dazwischen freien Raum",
         points(*ell), [offset(offset(o, 0, 14), 90, 1), offset(offset(o, 90, 14), 0, 1)])
    case("18 L-Form, drei Legs", "Route startet innen, fliegt hinaus, wieder hinein und endet innen",
         points(*ell), [offset(offset(o, 0, 2), 90, 2), offset(offset(o, 0, 9), 90, 9),
                        offset(offset(o, 0, 9), 90, 2), offset(offset(o, 0, 2), 90, 9)])

    # Großes Vieleck mit langen Kanten und ein langes Leg quer durch Deutschland.
    big = [(51.9, 8.2), (52.1, 10.9), (50.6, 11.3), (50.4, 8.6)]
    case("19 Großes Vieleck, langes Leg", "Kanten bis 190 km, Route 560 km von Nord nach Süd",
         points(*big), [(53.9, 9.9), (48.9, 9.6)])
    case("20 Großes Vieleck, schräg", "Route 470 km von Südwest nach Nordost, flacher Schnitt mit der Nordkante",
         points(*big), [(49.5, 7.0), (52.6, 11.6)])

    assert len(cases) == 20

    for c in cases:
        traversals, length = expected(c["boundary"], [tuple(p) for p in c["route"]])
        c["route_length_m"] = length
        c["traversals"] = traversals
        print(f"{c['name']}: {len(traversals)} Abschnitte", file=sys.stderr)

    json.dump(
        {
            "id": "GEO-004",
            "description": "Schnitt Route–Luftraum: erwartete Ein- und Austrittspunkte",
            "source": (
                "Erfundene Geometrien; erwartete Punkte unabhängig vom Rust-Kern gerechnet mit "
                f"GeographicLib (Python-Paket geographiclib {geographiclib.__version__})"
            ),
            "generated_by": "tools/geo-fixtures/route_airspace_reference.py",
            "generated_on": "2026-11-28",
            "human_verified": False,
            "cases": cases,
        },
        sys.stdout,
        ensure_ascii=False,
        indent=1,
    )
    print()


if __name__ == "__main__":
    main()
