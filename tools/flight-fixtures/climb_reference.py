#!/usr/bin/env python3
"""Erzeugt fixtures/flight/climb-de.json (ACFT-002, FUEL-003).

Für einige Routen zwischen Flugplätzen aus dem openAIP-Export vom 28.11.2026
(fixtures/openaip/, CC BY-NC 4.0) steht hier, was ein Navlog mit Steig- und
Sinkflug aus dem Flugzeugprofil nennt: Zeit und Kraftstoff je Leg, wo der
Steigflug endet und der Sinkflug beginnt, und der Kraftstoff im Ganzen mit
dem fürs Rollen.

Gerechnet wird unabhängig vom Rust-Kern und auf einem anderen Weg:

- Strecke und Kurs je Leg und das Winddreieck kommen aus
  navlog_reference.py (GeographicLib, Vektoren und Halbieren).
- Der Steigflug wird Sekunde für Sekunde vom Startplatz aus geflogen: je
  Sekunde gewinnt das Flugzeug die Steigrate an Höhe und legt die
  Geschwindigkeit über Grund des Legs zurück, auf dem es gerade ist. Der
  Sinkflug wird genauso vom Zielplatz aus rückwärts geflogen. Der Kern
  rechnet dagegen mit Steigungen in Fuß je Seemeile.
- Die geplante Höhe ist an jeder Stelle die kleinste aus Steigflug,
  Reiseflughöhe und Sinkflug. Wo der Steigflug endet und der Sinkflug
  beginnt, wird durch Halbieren gesucht. Reicht die Route nicht für die
  Reiseflughöhe, fallen beide Stellen zusammen.
- Zeit ist Strecke durch Geschwindigkeit über Grund der Phase, Kraftstoff ist
  Zeit mal Verbrauch der Phase.

Die Zahlen der Flugzeuge sind erfunden; sie stehen für kein Muster.

Aufruf:  python3 climb_reference.py > ../../fixtures/flight/climb-de.json
Braucht: pip install geographiclib
"""
import gzip
import json
import os

import geographiclib

from navlog_reference import EXPORT, METERS_PER_NM, WGS84, solve

FEET_PER_METER = 1.0 / 0.3048

# Name, Route, Reiseflughöhe in ft, Wind (aus Grad rechtweisend, kt) oder
# None, Reiseflug (TAS kt, l/h), Steigflug und Sinkflug je (ft/min, TAS kt
# oder None, l/h oder None) oder None, Rollen in l oder None, Reserve in
# Minuten.
CASES = [
    ("Schönhagen nach Dresden, Wind von rechts vorn",
     ["EDAZ", "EDDC"], 5000, (240, 15), (110, 28.0), (600, 75, 36.0), (500, 115, 18.0), 3.0, 45),
    ("Schönhagen nach Dresden, Windstille",
     ["EDAZ", "EDDC"], 5000, None, (110, 28.0), (600, 75, 36.0), (500, 115, 18.0), 3.0, 45),
    ("Egelsbach über Mannheim und Schwäbisch Hall nach Bayreuth",
     ["EDFE", "EDFM", "EDTY", "EDQD"], 4500, (280, 25), (120, 34.0), (500, 80, 42.0), (500, 125, 22.0), 4.0, 45),
    ("Egelsbach nach Mannheim, zu kurz für die Reiseflughöhe",
     ["EDFE", "EDFM"], 9500, (200, 20), (105, 26.0), (400, 70, 33.0), (400, 100, 15.0), 2.5, 30),
    ("Langsames UL bei starkem Seitenwind",
     ["EDAZ", "EDDP"], 3500, (350, 30), (65, 13.0), (350, 55, 17.0), (400, 70, 8.0), 1.0, 30),
    ("Schwacher Steigflug über zwei Legs",
     ["EDFE", "EDFM", "EDTY"], 7500, (310, 15), (95, 24.0), (250, 72, 30.0), (600, 100, 12.0), None, 30),
    ("Nur Sinkflug im Profil, Hamburg nach München",
     ["EDDH", "EDDM"], 6500, (180, 40), (140, 45.0), None, (700, 150, 30.0), 5.0, 30),
    ("Steig- und Sinkflug ohne eigene Geschwindigkeit und ohne eigenen Verbrauch",
     ["EDDS", "EDDN"], 5500, (5, 20), (95, 24.0), (450, None, None), (450, None, None), 2.0, 30),
    ("Sylt nach Friedrichshafen und zurück, Steigflug gegen den Wind",
     ["EDXW", "EDNY", "EDXW"], 8500, (310, 30), (120, 38.0), (550, 85, 48.0), (500, 130, 25.0), 4.0, 45),
]


def airports():
    """Lage und Platzhöhe in Fuß je ICAO-Kennung."""
    with gzip.open(os.path.join(EXPORT, "de_apt.json.gz"), "rt", encoding="utf-8") as file:
        records = json.load(file)
    found = {}
    for record in records:
        code = record.get("icaoCode")
        if code:
            lon, lat = record["geometry"]["coordinates"]
            elevation = record["elevation"]
            assert elevation["unit"] == 0, "Platzhöhe nicht in Metern"
            found[code] = (lat, lon, elevation["value"] * FEET_PER_METER)
    return found


def fly(start_ft, cruise_ft, rate_fpm, lengths_nm, speeds_kt):
    """Fliegt Sekunde für Sekunde von `start_ft` bis `cruise_ft`.

    `lengths_nm` und `speeds_kt` nennen die Legs in Flugrichtung. Zurück
    kommt der Höhenverlauf als Punkte (Strecke ab Beginn in NM, Höhe in ft):
    an jedem Wegpunkt und dort, wo die Reiseflughöhe erreicht ist.
    """
    track = [(0.0, start_ft)]
    height = start_ft
    begin = 0.0
    for length, speed in zip(lengths_nm, speeds_kt):
        along = 0.0
        while True:
            step = 1.0
            # Der letzte Schritt endet genau am Wegpunkt oder in der Höhe.
            to_end = (length - along) / speed * 3600.0
            to_top = (cruise_ft - height) / rate_fpm * 60.0
            step = min(step, to_end, to_top)
            along += speed * step / 3600.0
            height += rate_fpm * step / 60.0
            if step == to_top:
                track.append((begin + along, cruise_ft))
                return track
            if step == to_end:
                break
        begin += length
        track.append((begin, height))
    return track


def height_on(track, at, beyond):
    """Höhe des Verlaufs `track` an der Stelle `at`; dahinter `beyond`."""
    for (d1, h1), (d2, h2) in zip(track, track[1:]):
        if d1 <= at <= d2:
            if d2 == d1:
                return h1
            return h1 + (h2 - h1) * (at - d1) / (d2 - d1)
    return beyond


def bisect(low, high, is_low):
    """Die Stelle, an der `is_low` von wahr auf falsch wechselt."""
    for _ in range(200):
        middle = (low + high) / 2.0
        if is_low(middle):
            low = middle
        else:
            high = middle
    return (low + high) / 2.0


def main():
    places = airports()
    cases = []
    for name, codes, cruise_ft, wind, cruise, climb, descent, taxi, reserve_min in CASES:
        cruise_tas, cruise_flow = cruise
        legs = []
        for start, end in zip(codes, codes[1:]):
            (lat1, lon1, _), (lat2, lon2, _) = places[start], places[end]
            line = WGS84.Inverse(lat1, lon1, lat2, lon2)
            middle = WGS84.Line(lat1, lon1, line["azi1"]).Position(line["s12"] / 2.0)
            legs.append((start, end, line["s12"] / METERS_PER_NM, middle["azi2"] % 360.0))
        lengths = [leg[2] for leg in legs]
        total = sum(lengths)
        stations = [sum(lengths[:index]) for index in range(len(lengths) + 1)]
        departure_ft, destination_ft = places[codes[0]][2], places[codes[-1]][2]

        def ground_speeds(tas):
            return [solve(course, tas, wind)[2] for (_, _, _, course) in legs]

        cruise_gs = ground_speeds(cruise_tas)
        # Ohne eigene Geschwindigkeit oder eigenen Verbrauch gelten die des
        # Reiseflugs.
        up = down = None
        if climb and departure_ft < cruise_ft:
            rate, tas, flow = climb
            speeds = ground_speeds(tas or cruise_tas)
            up = (fly(departure_ft, cruise_ft, rate, lengths, speeds), speeds, flow or cruise_flow, rate)
        if descent and destination_ft < cruise_ft:
            rate, tas, flow = descent
            speeds = ground_speeds(tas or cruise_tas)
            # Rückwärts vom Ziel: die Legs in umgekehrter Reihenfolge.
            back = fly(destination_ft, cruise_ft, rate, lengths[::-1], speeds[::-1])
            track = sorted((total - at, height) for at, height in back)
            down = (track, speeds, flow or cruise_flow, rate)

        def rising(at):
            return height_on(up[0], at, cruise_ft) if up else cruise_ft

        def falling(at):
            return height_on(down[0], at, cruise_ft) if down else cruise_ft

        def planned(at):
            return min(rising(at), cruise_ft, falling(at))

        # Ende des Steigflugs: die erste Stelle, an der er nicht mehr unter
        # Reiseflughöhe und Sinkflug liegt. Beginn des Sinkflugs: die letzte
        # Stelle, an der er nicht unter Reiseflughöhe und Steigflug liegt.
        climb_end = bisect(0.0, total, lambda at: rising(at) < min(cruise_ft, falling(at))) if up else 0.0
        descent_start = bisect(0.0, total, lambda at: falling(at) >= min(cruise_ft, rising(at))) if down else total
        reaches = planned((climb_end + descent_start) / 2.0) >= cruise_ft - 1e-6

        elapsed = 0.0
        trip = 0.0
        out_legs = []
        marks = {}
        sums = {"climb": [0.0, 0.0, 0.0, float("inf")], "descent": [0.0, 0.0, 0.0, float("inf")]}
        for index, (start, end, length, _) in enumerate(legs):
            begin, finish = stations[index], stations[index + 1]
            cuts = sorted({begin, finish, *[cut for cut in (climb_end, descent_start) if begin < cut < finish]})
            time = fuel = climbed = descended = 0.0
            for piece_start, piece_end in zip(cuts, cuts[1:]):
                middle = (piece_start + piece_end) / 2.0
                piece = piece_end - piece_start
                if up and middle < climb_end:
                    phase, speed, flow, rate = "climb", up[1][index], up[2], up[3]
                    climbed += piece
                elif down and middle > descent_start:
                    phase, speed, flow, rate = "descent", down[1][index], down[2], down[3]
                    descended += piece
                else:
                    phase, speed, flow, rate = "cruise", cruise_gs[index], cruise_flow, None
                piece_time = piece / speed * 3600.0
                piece_fuel = piece_time / 3600.0 * flow
                time += piece_time
                fuel += piece_fuel
                if phase != "cruise":
                    total_of = sums[phase]
                    total_of[0] += piece
                    total_of[1] += piece_time
                    total_of[2] += piece_fuel
                    total_of[3] = min(total_of[3], rate * 60.0 / speed)
                # Ein Punkt auf einem Wegpunkt zählt zum Leg davor.
                for key, at in (("top_of_climb", climb_end), ("top_of_descent", descent_start)):
                    if key not in marks and abs(piece_end - at) < 1e-9:
                        marks[key] = {
                            "distance_nm": round(at, 6),
                            "elapsed_s": round(elapsed + time, 3),
                            "leg": index + 1,
                            "altitude_ft": round(planned(at), 3),
                        }
            elapsed += time
            trip += fuel
            out_legs.append({
                "from": start,
                "to": end,
                "distance_nm": round(length, 6),
                "time_s": round(time, 3),
                "elapsed_s": round(elapsed, 3),
                "fuel_l": round(fuel, 5),
                "climb_nm": round(climbed, 6),
                "descent_nm": round(descended, 6),
                "end_altitude_ft": round(planned(finish), 3),
            })
        if down and "top_of_descent" not in marks:
            # Der Sinkflug beginnt am ersten Wegpunkt.
            marks["top_of_descent"] = {
                "distance_nm": 0.0, "elapsed_s": 0.0, "leg": 1, "altitude_ft": round(planned(0.0), 3),
            }

        def phase_totals(key, present):
            distance, time, fuel, shallowest = sums[key]
            if not present or distance <= 0.0:
                return None
            return {
                "distance_nm": round(distance, 6),
                "time_s": round(time, 3),
                "fuel_l": round(fuel, 5),
                "shallowest_ft_per_nm": round(shallowest, 6),
            }

        def side(values):
            if not values:
                return None
            rate, tas, flow = values
            return {"rate_ft_per_min": rate, "true_airspeed_kt": tas, "fuel_flow_l_per_h": flow}

        reserve = cruise_flow * reserve_min / 60.0
        cases.append({
            "name": name,
            "waypoints": codes,
            "cruise_altitude_ft": cruise_ft,
            "departure_elevation_ft": round(departure_ft, 3),
            "destination_elevation_ft": round(destination_ft, 3),
            "wind_from_deg": wind[0] if wind else None,
            "wind_speed_kt": wind[1] if wind else None,
            "true_airspeed_kt": cruise_tas,
            "fuel_flow_l_per_h": cruise_flow,
            "climb": side(climb),
            "descent": side(descent),
            "taxi_fuel_l": taxi,
            "reserve_min": reserve_min,
            "legs": out_legs,
            "top_of_climb": marks.get("top_of_climb") if up else None,
            "top_of_descent": marks.get("top_of_descent") if down else None,
            "reaches_cruise": reaches,
            "highest_ft": round(max(planned(at) for at in [0.0, climb_end, descent_start, total]), 3),
            "climb_totals": phase_totals("climb", up),
            "descent_totals": phase_totals("descent", down),
            "total_time_s": round(elapsed, 3),
            "trip_fuel_l": round(trip, 5),
            "reserve_fuel_l": round(reserve, 5),
            "required_fuel_l": round(trip + reserve + (taxi or 0.0), 5),
        })
    print(json.dumps({
        "id": "ACFT-002",
        "description": "Navlog mit Steig- und Sinkflug aus dem Flugzeugprofil für Routen zwischen Flugplätzen in Deutschland: Zeit und Kraftstoff je Leg, Ende des Steigflugs, Beginn des Sinkflugs, Kraftstoff im Ganzen mit Rollen",
        "source": "Flugplätze und Platzhöhen: openAIP (https://www.openaip.net), CC BY-NC 4.0, Export vom 28.11.2026; Zahlen der Flugzeuge erfunden; Rechnung unabhängig vom Rust-Kern mit GeographicLib (Python-Paket geographiclib %s), einem Winddreieck aus Vektoren und einem Sekunde für Sekunde geflogenen Steig- und Sinkflug" % geographiclib.__version__,
        "license": "CC BY-NC 4.0",
        "generated_by": "tools/flight-fixtures/climb_reference.py",
        "generated_on": "2026-12-01",
        "human_verified": False,
        "cases": cases,
    }, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
