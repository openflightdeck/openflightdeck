#!/usr/bin/env python3
"""Erzeugt fixtures/flight/navlog-de.json (FLT-001).

Für einige Routen zwischen Flugplätzen aus dem openAIP-Export vom 28.11.2026
(fixtures/openaip/, CC BY-NC 4.0) steht hier je Leg, was ein Navlog nennt:
Strecke, rechtweisender Kurs, Luvwinkel, rechtweisender Steuerkurs,
Geschwindigkeit über Grund, Flugzeit und Kraftstoff.

Gerechnet wird unabhängig vom Rust-Kern und auf einem anderen Weg:

- Strecke und Kurs kommen aus GeographicLib. Der Kurs ist der Kurs der
  Verbindung an ihrer Mitte, abgelesen an der Linie selbst (der Kern rechnet
  ihn als Kurs von der Mitte zum Ende).
- Das Winddreieck wird nicht mit der Formel für den Luvwinkel gelöst, sondern
  mit Vektoren: Die Bewegung über Grund ist die Bewegung durch die Luft plus
  die Bewegung der Luft. Gesucht ist durch Halbieren der Steuerkurs, bei dem
  die Bewegung über Grund keinen Anteil quer zum Kurs hat; ihr Anteil längs
  des Kurses ist die Geschwindigkeit über Grund.
- Zeit ist Strecke durch Geschwindigkeit über Grund, Kraftstoff ist Zeit mal
  Verbrauch.

Missweisende Kurse stehen nicht in der Datei: Die Missweisung prüft GEO-002
gegen die amtlichen Werte.

Aufruf:  python3 navlog_reference.py > ../../fixtures/flight/navlog-de.json
Braucht: pip install geographiclib
"""
import gzip
import json
import math
import os

import geographiclib
from geographiclib.geodesic import Geodesic

HERE = os.path.dirname(os.path.abspath(__file__))
EXPORT = os.path.join(HERE, "..", "..", "fixtures", "openaip", "de-2026-11-28")
WGS84 = Geodesic.WGS84
METERS_PER_NM = 1852.0

# Route, wahre Eigengeschwindigkeit in kt, Wind aus Grad rechtweisend mit kt
# (None: Windstille), Verbrauch in l/h, Reserve in Minuten.
CASES = [
    ("Schönhagen nach Dresden, Wind von rechts vorn", ["EDAZ", "EDDC"], 100, (240, 15), 20.0, 30),
    ("Schönhagen nach Dresden, Windstille", ["EDAZ", "EDDC"], 100, None, 20.0, 30),
    ("Egelsbach über Mannheim und Schwäbisch Hall nach Bayreuth", ["EDFE", "EDFM", "EDTY", "EDQD"], 110, (280, 25), 32.0, 45),
    ("Hamburg nach München, kräftiger Wind aus Süd", ["EDDH", "EDDM"], 140, (180, 40), 45.0, 30),
    ("Sylt nach Friedrichshafen und zurück", ["EDXW", "EDNY", "EDXW"], 120, (310, 30), 38.0, 30),
    ("Langsames UL bei starkem Seitenwind", ["EDAZ", "EDDP"], 65, (350, 30), 13.0, 30),
    ("Stuttgart nach Nürnberg, Wind über Nord hinweg", ["EDDS", "EDDN"], 95, (5, 20), 24.0, 30),
]


def airports():
    with gzip.open(os.path.join(EXPORT, "de_apt.json.gz"), "rt", encoding="utf-8") as file:
        records = json.load(file)
    found = {}
    for record in records:
        code = record.get("icaoCode")
        if code:
            lon, lat = record["geometry"]["coordinates"]
            found[code] = (lat, lon)
    return found


def ground_vector(heading, tas, wind):
    """Bewegung über Grund (Ost, Nord) in kt bei Steuerkurs `heading`."""
    east = tas * math.sin(math.radians(heading))
    north = tas * math.cos(math.radians(heading))
    if wind:
        direction, speed = wind
        # Der Wind kommt aus `direction`; die Luft bewegt sich von dort weg.
        east -= speed * math.sin(math.radians(direction))
        north -= speed * math.cos(math.radians(direction))
    return east, north


def solve(course, tas, wind):
    """Steuerkurs und Geschwindigkeit über Grund für `course`."""
    course_east = math.sin(math.radians(course))
    course_north = math.cos(math.radians(course))

    def across(heading):
        east, north = ground_vector(heading, tas, wind)
        # Anteil quer zum Kurs, nach rechts positiv.
        return east * course_north - north * course_east

    low, high = course - 89.0, course + 89.0
    assert across(low) < 0.0 < across(high), "Kurs lässt sich nicht halten"
    for _ in range(80):
        middle = (low + high) / 2.0
        if across(middle) < 0.0:
            low = middle
        else:
            high = middle
    heading = (low + high) / 2.0
    east, north = ground_vector(heading, tas, wind)
    ground_speed = east * course_east + north * course_north
    assert ground_speed > 0.0
    return heading - course, heading % 360.0, ground_speed


def main():
    places = airports()
    cases = []
    for name, codes, tas, wind, burn, reserve_min in CASES:
        legs = []
        total_s = 0.0
        total_m = 0.0
        for start, end in zip(codes, codes[1:]):
            (lat1, lon1), (lat2, lon2) = places[start], places[end]
            line = WGS84.Inverse(lat1, lon1, lat2, lon2)
            middle = WGS84.Line(lat1, lon1, line["azi1"]).Position(line["s12"] / 2.0)
            course = middle["azi2"] % 360.0
            correction, heading, ground_speed = solve(course, tas, wind)
            time_s = line["s12"] / METERS_PER_NM / ground_speed * 3600.0
            total_s += time_s
            total_m += line["s12"]
            legs.append({
                "from": start,
                "to": end,
                "distance_m": round(line["s12"], 3),
                "true_course_deg": round(course, 5),
                "wind_correction_deg": round(correction, 5),
                "true_heading_deg": round(heading, 5),
                "ground_speed_kt": round(ground_speed, 4),
                "time_s": round(time_s, 2),
                "fuel_l": round(time_s / 3600.0 * burn, 4),
            })
        trip = total_s / 3600.0 * burn
        reserve = reserve_min / 60.0 * burn
        cases.append({
            "name": name,
            "waypoints": codes,
            "true_airspeed_kt": tas,
            "wind_from_deg": wind[0] if wind else None,
            "wind_speed_kt": wind[1] if wind else None,
            "fuel_flow_l_per_h": burn,
            "reserve_min": reserve_min,
            "legs": legs,
            "total_distance_m": round(total_m, 3),
            "total_time_s": round(total_s, 2),
            "trip_fuel_l": round(trip, 4),
            "reserve_fuel_l": round(reserve, 4),
            "required_fuel_l": round(trip + reserve, 4),
        })
    print(json.dumps({
        "id": "FLT-001",
        "description": "Navlog für Routen zwischen Flugplätzen in Deutschland: Kurs, Luvwinkel, Steuerkurs, Geschwindigkeit über Grund, Zeit und Kraftstoff je Leg",
        "source": "Flugplätze: openAIP (https://www.openaip.net), CC BY-NC 4.0, Export vom 28.11.2026; Rechnung unabhängig vom Rust-Kern mit GeographicLib (Python-Paket geographiclib %s) und einem Winddreieck aus Vektoren" % geographiclib.__version__,
        "license": "CC BY-NC 4.0",
        "generated_by": "tools/flight-fixtures/navlog_reference.py",
        "generated_on": "2026-11-29",
        "human_verified": False,
        "cases": cases,
    }, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
