#!/usr/bin/env python3
"""Erzeugt fixtures/geo/geodesic-geographiclib.json (GEO-001).

Vergleichswerte für Distanz und Kurse aus der Python-Ausgabe von GeographicLib
(Charles Karney, MIT-Lizenz), der Referenz für Geodäten auf dem Ellipsoid.

Aufruf:  python3 geodesic_reference.py > ../../fixtures/geo/geodesic-geographiclib.json
Braucht: pip install geographiclib
"""
import json
import random
import sys

import geographiclib
from geographiclib.geodesic import Geodesic

G = Geodesic.WGS84

# Ungefähre Lage einiger Orte in und um Deutschland. Die Punkte dienen nur als
# Stützstellen für die Rechnung und sind keine Navigationsdaten.
PLACES = {
    "Berlin": (52.3667, 13.5033),
    "Hamburg": (53.6303, 9.9883),
    "München": (48.3538, 11.7861),
    "Frankfurt": (50.0333, 8.5706),
    "Köln": (50.8659, 7.1427),
    "Stuttgart": (48.6899, 9.2220),
    "Dresden": (51.1328, 13.7672),
    "Sylt": (54.9132, 8.3405),
    "Friedrichshafen": (47.6713, 9.5115),
    "Saarbrücken": (49.2146, 7.1095),
    "Rügen": (54.3833, 13.3256),
    "Schönhagen": (52.2036, 13.1564),
}

cases = []


def add(name, lat1, lon1, lat2, lon2):
    r = G.Inverse(lat1, lon1, lat2, lon2)
    cases.append(
        {
            "name": name,
            "from": [lat1, lon1],
            "to": [lat2, lon2],
            "distance_m": r["s12"],
            "initial_course_deg": r["azi1"] % 360.0,
            "final_course_deg": r["azi2"] % 360.0,
        }
    )


names = sorted(PLACES)
for i, a in enumerate(names):
    for b in names[i + 1 :]:
        add(f"{a} – {b}", *PLACES[a], *PLACES[b])
        add(f"{b} – {a}", *PLACES[b], *PLACES[a])

# Kurze Strecken, wie sie bei Platzrunden und Luftraumgrenzen vorkommen.
random.seed(20261128)
for i in range(40):
    lat = round(random.uniform(47.3, 55.0), 6)
    lon = round(random.uniform(6.0, 15.0), 6)
    dlat = round(random.uniform(-0.3, 0.3), 6)
    dlon = round(random.uniform(-0.5, 0.5), 6)
    add(f"kurz {i + 1}", lat, lon, lat + dlat, lon + dlon)

# Weltweite Stichproben einschließlich schwieriger Fälle.
for i in range(60):
    lat1 = round(random.uniform(-89.0, 89.0), 6)
    lon1 = round(random.uniform(-180.0, 180.0), 6)
    lat2 = round(random.uniform(-89.0, 89.0), 6)
    lon2 = round(random.uniform(-180.0, 180.0), 6)
    add(f"weltweit {i + 1}", lat1, lon1, lat2, lon2)

add("Äquator, 90 Grad Länge", 0.0, 0.0, 0.0, 90.0)
add("Meridian, Äquator bis 60 Nord", 0.0, 10.0, 60.0, 10.0)
add("über die Datumsgrenze", 52.0, 179.5, 52.0, -179.5)
add("fast gegenüber", 30.0, 0.0, -29.9, 179.8)
add("in Polnähe", 89.0, 10.0, 89.0, -170.0)
add("Nord nach Süd über den Äquator", 50.0, 8.0, -34.0, 18.5)

json.dump(
    {
        "id": "GEO-001",
        "description": "Distanz und Kurse zwischen zwei Punkten auf WGS84",
        "source": f"GeographicLib (Python-Paket geographiclib {geographiclib.__version__}), Geodesic.WGS84.Inverse",
        "generated_by": "tools/geo-fixtures/geodesic_reference.py",
        "generated_on": "2026-11-28",
        "human_verified": False,
        "cases": cases,
    },
    sys.stdout,
    ensure_ascii=False,
    indent=1,
)
print()
