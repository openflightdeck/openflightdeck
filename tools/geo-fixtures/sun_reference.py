#!/usr/bin/env python3
"""Erzeugt fixtures/geo/sun-de.json (PLN-007).

Für acht Orte in Deutschland steht hier für jeden fünften Tag von Dezember
2026 bis Dezember 2027: Beginn der bürgerlichen Dämmerung, Sonnenaufgang,
Sonnenuntergang und Ende der bürgerlichen Dämmerung in UTC.

Gerechnet wird unabhängig vom Rust-Kern und auf einem anderen Weg: mit
PyEphem, das den Ort der Sonne aus der Planetentheorie VSOP87 nimmt und den
Zeitpunkt durch Suchen findet. Der Kern rechnet mit den kurzen Reihen aus
Meeus und löst nach dem Stundenwinkel auf.

Festlegungen, damit beide dasselbe meinen:

- Sonnenauf- und -untergang: Mittelpunkt der Sonne 0,833 Grad unter dem
  mathematischen Horizont (34 Bogenminuten Brechung, 16 Bogenminuten
  Halbmesser). PyEphem rechnet dafür ohne eigene Brechung (Luftdruck 0) mit
  einem Horizont von -0,833 Grad.
- Bürgerliche Dämmerung: Mittelpunkt der Sonne 6 Grad unter dem Horizont.
- Höhe des Ortes: Meereshöhe.

Aufruf:  python3 sun_reference.py > ../../fixtures/geo/sun-de.json
Braucht: pip install ephem
"""
import datetime
import json
import math

import ephem

PLACES = [
    ("Flensburg", 54.7833, 9.4333),
    ("Berlin", 52.5200, 13.4050),
    ("Schönhagen EDAZ", 52.2036, 13.1586),
    ("Aachen", 50.7753, 6.0839),
    ("Görlitz", 51.1528, 14.9872),
    ("Frankfurt am Main", 50.1109, 8.6821),
    ("München", 48.1351, 11.5820),
    ("Konstanz", 47.6779, 9.1732),
]

FIRST_DAY = datetime.date(2026, 12, 1)
LAST_DAY = datetime.date(2027, 12, 6)
STEP_DAYS = 5


def iso(date):
    """Zeitpunkt von PyEphem als UTC-Text, auf die Sekunde gerundet."""
    moment = date.datetime() + datetime.timedelta(microseconds=500_000)
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def events(lat, lon, day):
    observer = ephem.Observer()
    observer.lat = math.radians(lat)
    observer.lon = math.radians(lon)
    observer.elevation = 0
    observer.pressure = 0
    sun = ephem.Sun()
    # Wahrer Mittag liegt in Deutschland zwischen 10:50 und 11:50 UTC.
    noon = ephem.Date(datetime.datetime(day.year, day.month, day.day, 11, 20))

    def crossing(altitude_deg, evening):
        observer.horizon = math.radians(altitude_deg)
        observer.date = noon
        if evening:
            return observer.next_setting(sun, use_center=True)
        return observer.previous_rising(sun, use_center=True)

    return {
        "civil_dawn": iso(crossing(-6.0, False)),
        "sunrise": iso(crossing(-0.833, False)),
        "sunset": iso(crossing(-0.833, True)),
        "civil_dusk": iso(crossing(-6.0, True)),
    }


def main():
    cases = []
    for name, lat, lon in PLACES:
        day = FIRST_DAY
        while day <= LAST_DAY:
            case = {"place": name, "lat": lat, "lon": lon, "date": day.isoformat()}
            case.update(events(lat, lon, day))
            cases.append(case)
            day += datetime.timedelta(days=STEP_DAYS)
    print(json.dumps({
        "description": "PLN-007: Dämmerung, Sonnenaufgang und Sonnenuntergang "
                       "für Orte in Deutschland über ein Jahr, in UTC",
        "source": f"PyEphem {ephem.__version__} (VSOP87), unabhängig vom Kern gerechnet; "
                  "tools/geo-fixtures/sun_reference.py",
        "generated": "2026-12-01",
        "sunrise_altitude_deg": -0.833,
        "civil_twilight_altitude_deg": -6.0,
        "human_verified": False,
        "cases": cases,
    }, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
