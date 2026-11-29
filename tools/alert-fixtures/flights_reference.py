#!/usr/bin/env python3
"""Erzeugt fixtures/alerts/flights-de.json (ALR-001, ALR-004).

Simulierte Flüge durch echte Lufträume aus dem openAIP-Export vom 28.11.2026
(fixtures/openaip/, CC BY-NC 4.0). Zu jedem Flug steht hier für jede Sekunde,
vor welchem Luftraum in welcher Stufe gewarnt werden muss und wie lange es
auf dem jeweiligen Kurs bis zum seitlichen Eintritt dauert. Der Test im Kern
spielt dieselben Flüge durch die Commands und vergleicht: keine Warnung, die
hier nicht steht, und keine, die fehlt.

Gerechnet wird unabhängig vom Rust-Kern und auf einem anderen Weg:

- Das Flugzeug fliegt mit GeographicLib von Punkt zu Punkt (Geodäte, feste
  Geschwindigkeit über Grund, Höhe gleichmäßig zwischen den Punkten).
- Lufträume und Vorausschau werden in eine Ebene um die Mitte des Flugs
  gelegt (mittabstandstreue Azimutalprojektion aus GeographicLib). Schnitt
  und Lage sind dort ebene Geometrie: Strecke gegen Strecke, Strahl gegen
  Vieleck. Der Kern rechnet stattdessen mit Vektoren auf der Kugel. Bei
  Flügen unter 150 km weicht die Ebene um wenige Meter ab.
- Welche Lufträume warnen und bis zu welcher Stufe, steht hier noch einmal
  als Tabelle über die Kennzahlen von openAIP, nicht über das Datenmodell.
- Die Höhe wird mit den veröffentlichten Grenzen verglichen: Fuß über dem
  Meer direkt, Flugflächen über die Standardatmosphäre mit dem QNH des
  Flugs. Ohne QNH gilt der Bereich von 950 bis 1050 hPa, ohne Gelände sind
  Grenzen über Grund nach oben offen.

Was hier nicht steht: Haltezeit, Quittieren und Ton. Das sind Regeln der
Anzeige; der Test lässt dafür eine Haltezeit lang Nachlauf zu.

Ob die Lufträume selbst stimmen, entscheidet der Vergleich mit der
ICAO-Karte. Das Skript setzt `human_verified` nie auf `true`.

Aufruf:  python3 flights_reference.py > ../../fixtures/alerts/flights-de.json
Braucht: pip install geographiclib
"""
import gzip
import json
import math
import os
import sys

import geographiclib
from geographiclib.geodesic import Geodesic

HERE = os.path.dirname(os.path.abspath(__file__))
EXPORT = os.path.join(HERE, "..", "..", "fixtures", "openaip", "de-2026-11-28")
WGS84 = Geodesic.WGS84
KT = 1852.0 / 3600.0

NOTICE_S, CAUTION_S, WARNING_S = 180.0, 120.0, 60.0
MARGIN_FT = 200.0
TREND_S = 30.0
MIN_RATE_FPM = 200.0
RATE_WINDOW_S, RATE_MIN_SPAN_S = 10, 4
QNH_LOW, QNH_HIGH = 950.0, 1050.0
LEVELS = ["notice", "caution", "warning"]

# Flüge: Name, Geschwindigkeit über Grund in Knoten, QNH oder None, Punkte
# (Breite, Länge, Höhe in Fuß über dem Meer) und was der Flug zeigen soll.
FLIGHTS = [
    ("Von Westen in die Kontrollzone Leipzig, 2000 ft", 100, None,
     [(51.42, 11.60, 2000), (51.42, 12.30, 2000)],
     "Warnung vor der Kontrollzone; die Lufträume D darüber (ab 2500 und 3500 ft) bleiben still"),
    ("In 3000 ft über die Kontrollzone Leipzig", 100, None,
     [(51.42, 11.60, 3000), (51.42, 12.30, 3000)],
     "500 ft über der Kontrollzone: vor ihr keine Warnung; Warnung vor dem Luftraum D, der ab 2500 ft darüber liegt"),
    ("In 2600 ft knapp über der Kontrollzone Leipzig", 100, None,
     [(51.42, 11.60, 2600), (51.42, 12.30, 2600)],
     "100 ft über der Obergrenze der Kontrollzone: vor ihr Vorsicht, aber kein Rot; Warnung vor dem Luftraum D darüber"),
    ("Nördlich an der Kontrollzone Leipzig vorbei, 2000 ft", 100, None,
     [(51.52, 11.90, 2000), (51.52, 12.60, 2000)],
     "3 km neben der Zone, der Kurs führt nicht hinein: keine Warnung vor ihr"),
    ("500 m neben der Nordgrenze der Kontrollzone Leipzig entlang, 2000 ft", 100, None,
     [(51.4709, 11.90, 2000), (51.5011, 12.55, 2000)],
     "Der Kurs läuft neben der Grenze her: keine Warnung vor der Zone"),
    ("Auf die Kontrollzone Leipzig zu und vorher nach Norden abdrehen, 2000 ft", 100, None,
     [(51.42, 11.60, 2000), (51.42, 11.90, 2000), (51.60, 11.90, 2000)],
     "Abdrehen 105 s vor der Grenze: Vorsicht, aber kein Rot"),
    ("Steigflug von unten in den Luftraum D Leipzig (HX-WEST, ab 3500 ft)", 100, None,
     [(51.40, 11.55, 2500), (51.40, 11.66, 2500), (51.40, 11.76, 4000), (51.40, 11.90, 4000)],
     "Unter HX-WEST still, im Steigflug Vorsicht, beim Durchstoßen der Untergrenze Rot; danach Warnung vor dem Luftraum D voraus"),
    ("Durch die TMZ Dresden in 8000 ft mit QNH 1003", 120, 1003.0,
     [(51.10, 12.90, 8000), (51.10, 13.50, 8000)],
     "Eine TMZ bringt es höchstens auf Vorsicht"),
    ("Durch die TMZ Dresden in 8000 ft ohne QNH", 120, None,
     [(51.10, 12.90, 8000), (51.10, 13.50, 8000)],
     "Ohne QNH lassen sich die Flugflächen nicht sicher vergleichen: höchstens Vorsicht"),
    ("Durch das Sprunggebiet Dessau in 3000 ft", 100, None,
     [(51.83, 11.95, 3000), (51.83, 12.40, 3000)],
     "Ein Fallschirmsprunggebiet gibt einen Hinweis"),
    ("Durch das Beschränkungsgebiet Melpitz (nur nach NOTAM aktiv) in 2500 ft", 100, None,
     [(51.5255, 12.70, 2500), (51.5255, 13.10, 2500)],
     "Nur nach NOTAM aktiv: höchstens Vorsicht"),
    ("Durch das Beschränkungsgebiet Kummersdorf in 2500 ft", 100, None,
     [(52.106, 13.15, 2500), (52.106, 13.60, 2500)],
     "Warnung vor dem Beschränkungsgebiet"),
]

# Höchste Stufe je Art (Kennzahl `type` von openAIP); nicht genannte Arten
# warnen nur über ihre Klasse.
BY_TYPE = {
    4: 2, 36: 2, 1: 2, 3: 2, 8: 2, 9: 2,                     # CTR, MCTR, ED-R, ED-P, TRA, TSA
    5: 1, 6: 1, 13: 1, 14: 1, 20: 1, 23: 1, 24: 1, 2: 1, 12: 1,  # TMZ, RMZ, ATZ, MATZ, HTZ, TIZ, TIA, ED-D, ADIZ
    28: 0, 19: 0, 29: 0, 17: 0, 18: 0, 25: 0, 16: 0, 30: 0, 22: 0,
}
KNOWN_TYPES = set(range(0, 37))
WIDE = {10, 11, 33, 27}  # FIR, UIR, FIS-Sektor, ACC-Sektor


def cap_of(airspace):
    kind, klass = airspace["type"], airspace["icaoClass"]
    if kind in WIDE:
        return None
    level = BY_TYPE.get(kind)
    if kind not in KNOWN_TYPES:
        level = 0
    if klass in (0, 1, 2, 3):  # A bis D
        level = 2
    elif klass not in (4, 5, 6, 8) and level is None:
        level = 0
    if level is None:
        return None
    if airspace.get("byNotam") or airspace.get("onRequest") or airspace.get("onDemand"):
        level = min(level, 1)
    return level


def pressure_altitude_ft(hpa):
    """Höhe der Druckfläche in der Standardatmosphäre (ICAO Doc 7488)."""
    exponent = 8.31432 * 0.0065 / (9.80665 * 0.0289644)
    return 288.15 / 0.0065 * (1.0 - (hpa / 1013.25) ** exponent) / 0.3048


def span(limit, qnh, is_lower):
    """Bereich in Fuß über dem Meer, in dem die Grenze liegen kann."""
    value, unit, datum = limit["value"], limit["unit"], limit["referenceDatum"]
    if unit == 6 or datum == 2:
        feet = value * 100.0 if unit == 6 else float(value)
        if qnh is not None:
            exact = feet - pressure_altitude_ft(qnh)
            return exact, exact
        return feet - pressure_altitude_ft(QNH_LOW), feet - pressure_altitude_ft(QNH_HIGH)
    if unit != 1:
        raise SystemExit(f"Höhe nicht in Fuß oder Flugfläche: {limit}")
    if datum == 1:
        return float(value), float(value)
    if datum == 0:
        if value == 0 and is_lower:
            return -math.inf, -math.inf
        # Über Grund, und die Flüge hier haben kein Gelände.
        return float(value), math.inf
    raise SystemExit(f"unbekannter Höhenbezug: {limit}")


def fit(airspace, altitude, rate_fpm, qnh):
    lower = span(airspace["lowerLimit"], qnh, True)
    upper = span(airspace["upperLimit"], qnh, False)
    rate = rate_fpm if rate_fpm is not None and abs(rate_fpm) >= MIN_RATE_FPM else 0.0
    soon = altitude + rate * TREND_S / 60.0
    if lower[1] <= altitude <= upper[0]:
        return "within"
    if max(altitude, soon) + MARGIN_FT >= lower[0] and min(altitude, soon) - MARGIN_FT <= upper[1]:
        return "near"
    return "clear"


def inv(a, b):
    g = WGS84.Inverse(a[0], a[1], b[0], b[1])
    return g["s12"], g["azi1"]


def direct(a, azi, s):
    g = WGS84.Direct(a[0], a[1], azi, s)
    return g["lat2"], g["lon2"]


class Plane:
    """Mittabstandstreue Azimutalprojektion um einen Punkt."""

    def __init__(self, center):
        self.center = center

    def __call__(self, p):
        d, az = inv(self.center, p)
        r = math.radians(az)
        return d * math.sin(r), d * math.cos(r)


def inside(point, ring):
    """Strahl nach Osten gegen die Kanten des Vielecks."""
    x, y = point
    odd = False
    for (x0, y0), (x1, y1) in zip(ring, ring[1:] + ring[:1]):
        if (y0 > y) != (y1 > y):
            if x0 + (y - y0) / (y1 - y0) * (x1 - x0) > x:
                odd = not odd
    return odd


def cuts(p, a, ring):
    """Anteile der Strecke von p nach a, an denen sie eine Kante kreuzt."""
    px, py = p
    dx, dy = a[0] - px, a[1] - py
    found = []
    for (x0, y0), (x1, y1) in zip(ring, ring[1:] + ring[:1]):
        ex, ey = x1 - x0, y1 - y0
        cross = dx * ey - dy * ex
        if cross == 0.0:
            continue
        u = ((x0 - px) * ey - (y0 - py) * ex) / cross
        v = ((x0 - px) * dy - (y0 - py) * dx) / cross
        if 0.0 < u <= 1.0 and 0.0 <= v <= 1.0:
            found.append(u)
    found.sort()
    return found


def lateral(p, a, ring):
    """Abschnitte der Strecke innerhalb des Vielecks als Anteile (von, bis)."""
    marks = [0.0] + cuts(p, a, ring) + [1.0]
    sections = []
    for u0, u1 in zip(marks, marks[1:]):
        if u1 - u0 < 1e-12:
            continue
        mid = (u0 + u1) / 2.0
        if inside((p[0] + (a[0] - p[0]) * mid, p[1] + (a[1] - p[1]) * mid), ring):
            if sections and abs(sections[-1][1] - u0) < 1e-12:
                sections[-1][1] = u1
            else:
                sections.append([u0, u1])
    return sections


def fly(points, speed_kt):
    """Je Sekunde: Ort, Kurs über Grund und Höhe."""
    speed = speed_kt * KT
    legs = []
    for a, b in zip(points, points[1:]):
        length, azi = inv(a, b)
        legs.append((a, b, length, azi))
    total = sum(leg[2] for leg in legs)
    states = []
    second = 0
    while second * speed < total:
        flown = second * speed
        for a, b, length, azi in legs:
            if flown < length:
                position = (a[0], a[1]) if flown == 0.0 else direct(a, azi, flown)
                track = inv(position, b)[1] % 360.0
                altitude = a[2] + (b[2] - a[2]) * flown / length
                states.append((position, track, altitude))
                break
            flown -= length
        second += 1
    return states, total / speed


def runs(values):
    """Fasst gleiche Werte aufeinanderfolgender Sekunden zusammen."""
    out = []
    for second, value in enumerate(values):
        if value is None:
            continue
        if out and out[-1][2] == value and out[-1][1] == second - 1:
            out[-1][1] = second
        else:
            out.append([second, second, value])
    return out


def main():
    with gzip.open(os.path.join(EXPORT, "de_asp.json.gz"), "rt", encoding="utf-8") as f:
        airspaces = json.load(f)
    relevant = []
    for airspace in airspaces:
        cap = cap_of(airspace)
        if cap is None:
            continue
        ring = [(lat, lon) for lon, lat in airspace["geometry"]["coordinates"][0]]
        if ring[0] == ring[-1]:
            ring = ring[:-1]
        relevant.append((airspace, cap, ring))

    flights = []
    for name, speed_kt, qnh, points, shows in FLIGHTS:
        states, duration = fly(points, speed_kt)
        lats = [p[0] for p in points]
        lons = [p[1] for p in points]
        center = ((min(lats) + max(lats)) / 2.0, (min(lons) + max(lons)) / 2.0)
        plane = Plane(center)
        reach = speed_kt * KT * NOTICE_S
        near = []
        for airspace, cap, ring in relevant:
            if (max(p[0] for p in ring) < min(lats) - 0.4 or min(p[0] for p in ring) > max(lats) + 0.4
                    or max(p[1] for p in ring) < min(lons) - 0.6 or min(p[1] for p in ring) > max(lons) + 0.6):
                continue
            near.append((airspace, cap, [plane(p) for p in ring]))

        levels = {a["_id"]: [None] * len(states) for a, _, _ in near}
        times = {a["_id"]: [None] * len(states) for a, _, _ in near}
        for second, (position, track, altitude) in enumerate(states):
            back = max(0, second - RATE_WINDOW_S)
            rate = None
            if second - back >= RATE_MIN_SPAN_S:
                rate = (altitude - states[back][2]) / (second - back) * 60.0
            p = plane(position)
            a = plane(direct(position, track, reach))
            for airspace, cap, ring in near:
                best = None
                for u0, _ in lateral(p, a, ring):
                    tau = u0 * NOTICE_S
                    how = fit(airspace, altitude, rate, qnh)
                    if how == "clear":
                        continue
                    level = 2 if tau <= WARNING_S else 1 if tau <= CAUTION_S else 0
                    if how == "near":
                        level = min(level, 1)
                    level = min(level, cap)
                    if best is None or level > best[0] or (level == best[0] and tau < best[1]):
                        best = (level, tau)
                if best is not None:
                    levels[airspace["_id"]][second] = LEVELS[best[0]]
                    times[airspace["_id"]][second] = best[1]

        expected = []
        for airspace, cap, _ in near:
            shown = levels[airspace["_id"]]
            if not any(shown):
                continue
            taus = times[airspace["_id"]]
            expected.append({
                "openaip_id": airspace["_id"],
                "name": airspace["name"],
                "highest_possible": LEVELS[cap],
                "highest": LEVELS[max(LEVELS.index(v) for v in shown if v)],
                # [erste Sekunde, letzte Sekunde, Stufe]
                "levels": runs(shown),
                # [Sekunde, Sekunden bis zum seitlichen Eintritt], alle 5 s
                "time_to_entry": [[s, round(taus[s], 2)] for s in range(0, len(taus), 5) if taus[s] is not None],
            })
        expected.sort(key=lambda e: (e["levels"][0][0], e["name"], e["openaip_id"]))
        flights.append({
            "name": name,
            "shows": shows,
            "ground_speed_kt": speed_kt,
            "qnh_hpa": qnh,
            "points": [{"lat": p[0], "lon": p[1], "altitude_ft": p[2]} for p in points],
            "duration_s": round(duration, 2),
            "seconds": len(states),
            "airspaces": expected,
        })
        summary = ", ".join(f"{e['name']} ({e['highest']})" for e in expected) or "keine Warnung"
        print(f"{name}: {len(states)} s, {len(near)} Lufträume in der Nähe: {summary}", file=sys.stderr)

    json.dump(
        {
            "id": "ALR-004",
            "description": "Simulierte Flüge durch echte Lufträume mit den Warnungen, die je Sekunde gelten müssen",
            "source": (
                "Lufträume: openAIP (https://www.openaip.net), CC BY-NC 4.0, Export vom 28.11.2026; "
                "Flüge erfunden; Warnungen unabhängig vom Rust-Kern gerechnet mit "
                f"GeographicLib (Python-Paket geographiclib {geographiclib.__version__}) und ebener Geometrie"
            ),
            "license": "CC BY-NC 4.0",
            "generated_by": "tools/alert-fixtures/flights_reference.py",
            "generated_on": "2026-11-29",
            "human_verified": False,
            "thresholds_s": {"notice": NOTICE_S, "caution": CAUTION_S, "warning": WARNING_S},
            "vertical_margin_ft": MARGIN_FT,
            "flights": flights,
        },
        sys.stdout,
        ensure_ascii=False,
        indent=1,
    )
    print()


if __name__ == "__main__":
    main()
