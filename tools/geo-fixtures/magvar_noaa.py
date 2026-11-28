#!/usr/bin/env python3
"""Erzeugt fixtures/geo/magvar-noaa-de.json (GEO-002).

Fragt den Missweisungsrechner von NOAA/NCEI (Modell WMM) für Orte in
Deutschland ab. Die Werte sind amtliche Rechenergebnisse und gemeinfrei.

Aufruf:  python3 magvar_noaa.py > ../../fixtures/geo/magvar-noaa-de.json
Braucht: Netzzugang zu www.ngdc.noaa.gov
"""
import json
import sys
import time
import urllib.parse
import urllib.request

URL = "https://www.ngdc.noaa.gov/geomag-web/calculators/calculateDeclination"
# Öffentlicher Schlüssel aus der Dokumentation des Rechners.
KEY = "zNEw7"

# Ungefähre Lage; die Punkte sind Stützstellen, keine Navigationsdaten.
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
    "Görlitz": (51.1589, 14.9503),
}
DATES = [(2025, 1, 1), (2026, 11, 28), (2028, 6, 15), (2029, 12, 31)]

cases = []
model = None
for name, (lat, lon) in PLACES.items():
    for year, month, day in DATES:
        query = urllib.parse.urlencode(
            {
                "lat1": lat,
                "lon1": lon,
                "model": "WMM",
                "startYear": year,
                "startMonth": month,
                "startDay": day,
                "resultFormat": "json",
                "key": KEY,
            }
        )
        with urllib.request.urlopen(f"{URL}?{query}", timeout=30) as response:
            data = json.load(response)
        result = data["result"][0]
        model = data["model"]
        cases.append(
            {
                "name": name,
                "position": [lat, lon],
                "date": [year, month, day],
                "decimal_year": result["date"],
                "elevation_km": result["elevation"],
                "declination_deg_east": result["declination"],
            }
        )
        time.sleep(0.3)

json.dump(
    {
        "id": "GEO-002",
        "description": "Missweisung für Orte in Deutschland",
        "source": f"NOAA/NCEI Magnetic Field Calculator, {URL}, Modell {model}",
        "generated_by": "tools/geo-fixtures/magvar_noaa.py",
        "generated_on": "2026-11-28",
        "human_verified": False,
        "cases": cases,
    },
    sys.stdout,
    ensure_ascii=False,
    indent=1,
)
print()
