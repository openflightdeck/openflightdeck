#!/usr/bin/env python3
"""Erzeugt fixtures/flight/mass-balance.json (WB-001).

Für einige erfundene Flugzeuge und Beladungen steht hier, was ein Beladeplan
nennt: Masse und Schwerpunkt ohne Kraftstoff, beim Abflug und bei der
Landung, ob der Schwerpunkt in der Hüllkurve liegt und welche Höchstmasse
überschritten ist.

Gerechnet wird unabhängig vom Rust-Kern und auf einem anderen Weg:

- Alle Zahlen sind Brüche (fractions.Fraction), keine Gleitkommazahlen: Die
  Summen der Momente und die Lage zum Rand der Hüllkurve sind exakt.
- Gerechnet wird in den Einheiten des Beladeblatts (kg oder lb, m, mm oder
  in), so wie man den Beladeplan im Flughandbuch von Hand ausfüllt. Erst das
  Ergebnis wird in kg und m umgerechnet. Der Kern rechnet alles in kg und m.
- Ob ein Punkt in der Hüllkurve liegt, entscheidet die Umlaufzahl: die
  Vorzeichen der Kreuzprodukte zu allen Kanten. Der Kern zählt Schnitte eines
  Strahls. Der Rand zählt zum zulässigen Bereich.
- Wie weit der Schwerpunkt außerhalb liegt, ist der waagerechte Abstand zum
  nächsten Rand der Hüllkurve bei dieser Masse.

Die Zahlen sind erfunden; sie stehen für kein Muster und ersetzen keine
Prüfung gegen ein Flughandbuch.

Aufruf:  python3 wb_reference.py > ../../fixtures/flight/mass-balance.json
"""
import json
from fractions import Fraction as F

KG_PER_LB = F("0.45359237")
M_PER = {"m": F(1), "mm": F(1, 1000), "in": F("0.0254")}
KG_PER = {"kg": F(1), "lb": KG_PER_LB}

# Zweisitzer in kg und m. Hüllkurve: Rechteck mit schräger vorderer Grenze.
TWO_SEATER = {
    "mass_unit": "kg", "arm_unit": "m",
    "empty_mass": "530", "empty_arm": "0.245",
    "max_takeoff_mass": "750", "max_landing_mass": None, "max_zero_fuel_mass": None,
    "stations": [
        {"id": 1, "name": "Pilot und Fluggast", "arm": "0.143", "max_mass": None},
        {"id": 2, "name": "Gepäck", "arm": "0.824", "max_mass": "20"},
    ],
    "fuel_arm": "0.824", "fuel_density_kg_per_l": "0.72",
    "envelope": [["0.202", "520"], ["0.202", "730"], ["0.208", "750"], ["0.386", "750"], ["0.386", "520"]],
}

# Viersitzer in lb und in. Hüllkurve mit schräger vorderer Grenze oben.
FOUR_SEATER = {
    "mass_unit": "lb", "arm_unit": "in",
    "empty_mass": "1460", "empty_arm": "38",
    "max_takeoff_mass": "2300", "max_landing_mass": None, "max_zero_fuel_mass": None,
    "stations": [
        {"id": 1, "name": "Vordere Sitze", "arm": "36", "max_mass": None},
        {"id": 2, "name": "Hintere Sitze", "arm": "73", "max_mass": None},
        {"id": 3, "name": "Gepäck 1", "arm": "95", "max_mass": "120"},
        {"id": 4, "name": "Gepäck 2", "arm": "123", "max_mass": "50"},
    ],
    "fuel_arm": "47", "fuel_density_kg_per_l": "0.72",
    "envelope": [["35", "1500"], ["35", "1950"], ["40.5", "2300"], ["47.3", "2300"], ["47.3", "1500"]],
}

# Reiseflugzeug in kg und mm, mit Höchstmasse für die Landung und ohne
# Kraftstoff.
TOURER = {
    "mass_unit": "kg", "arm_unit": "mm",
    "empty_mass": "795", "empty_arm": "2441",
    "max_takeoff_mass": "1200", "max_landing_mass": "1150", "max_zero_fuel_mass": "1100",
    "stations": [
        {"id": 1, "name": "Vordere Sitze", "arm": "2300", "max_mass": None},
        {"id": 2, "name": "Hintere Sitze", "arm": "3250", "max_mass": None},
        {"id": 3, "name": "Gepäck", "arm": "3650", "max_mass": "30"},
    ],
    "fuel_arm": "2630", "fuel_density_kg_per_l": "0.72",
    "envelope": [["2400", "780"], ["2400", "980"], ["2460", "1200"], ["2590", "1200"], ["2590", "780"]],
}

# Dasselbe mit dem Tank vor dem Schwerpunkt: Mit dem Verbrauch wandert der
# Schwerpunkt nach hinten.
FORWARD_TANK = dict(TOURER, fuel_arm="2350")

# Ultraleichtflugzeug mit 600 kg Abflugmasse, in kg und mm.
MICROLIGHT = {
    "mass_unit": "kg", "arm_unit": "mm",
    "empty_mass": "352", "empty_arm": "1695",
    "max_takeoff_mass": "600", "max_landing_mass": None, "max_zero_fuel_mass": None,
    "stations": [
        {"id": 1, "name": "Sitze", "arm": "1800", "max_mass": None},
        {"id": 2, "name": "Gepäck", "arm": "2350", "max_mass": "25"},
    ],
    "fuel_arm": "2050", "fuel_density_kg_per_l": "0.72",
    "envelope": [["1620", "340"], ["1620", "600"], ["1840", "600"], ["1840", "340"]],
}

# Ohne Hüllkurve: Nur die Massen lassen sich prüfen.
NO_ENVELOPE = dict(TWO_SEATER, envelope=[])

# Name, Beladeblatt, Beladung (Station: Masse in der Einheit des Blatts),
# Kraftstoff beim Abflug in l, Kraftstoff für die Route in l oder None.
CASES = [
    ("Zweisitzer, zwei Personen und Gepäck, innerhalb", TWO_SEATER, {1: "150", 2: "10"}, 70, 35),
    ("Zweisitzer, zu schwer", TWO_SEATER, {1: "175", 2: "20"}, 90, 40),
    ("Zweisitzer, allein, Schwerpunkt bleibt innerhalb", TWO_SEATER, {1: "70"}, 100, 60),
    ("Zweisitzer, Gepäck über der Höchstlast", TWO_SEATER, {1: "120", 2: "32"}, 40, 20),
    ("Zweisitzer, genau auf der Höchstmasse", TWO_SEATER, {1: "148", 2: "0"}, 100, None),
    ("Viersitzer, vier Personen, innerhalb", FOUR_SEATER, {1: "340", 2: "300", 3: "20"}, 95, 60),
    ("Viersitzer, hinten zu schwer: Schwerpunkt hinter der Grenze", FOUR_SEATER, {1: "130", 2: "380", 3: "120", 4: "50"}, 60, 30),
    ("Viersitzer, vorn schwer und voll: vor der schrägen Grenze", FOUR_SEATER, {1: "520"}, 150, 20),
    ("Viersitzer, genau auf der hinteren Grenze", FOUR_SEATER, {1: "22", 2: "538"}, 0, None),
    ("Reiseflugzeug in Millimetern, innerhalb", TOURER, {1: "160", 2: "70", 3: "15"}, 150, 90),
    ("Reiseflugzeug, bei der Landung zu schwer", TOURER, {1: "160", 2: "110", 3: "20"}, 150, 12),
    ("Reiseflugzeug, ohne Kraftstoff zu schwer", TOURER, {1: "180", 2: "110", 3: "30"}, 60, 40),
    ("Reiseflugzeug, Schwerpunkt wandert mit dem Verbrauch nach hinten hinaus", FORWARD_TANK, {1: "80", 2: "170", 3: "30"}, 150, 140),
    ("UL mit 600 kg, zwei Personen und Gepäck, innerhalb", MICROLIGHT, {1: "160", 2: "10"}, 60, 35),
    ("UL mit 600 kg, zu schwer", MICROLIGHT, {1: "190", 2: "20"}, 90, 30),
    ("Ohne Hüllkurve: nur die Massen", NO_ENVELOPE, {1: "150", 2: "10"}, 70, 35),
]


def side(polygon, point):
    """Lage von `point` zum Vieleck: 1 innen, 0 auf dem Rand, -1 außen."""
    x, y = point
    winding = 0
    count = len(polygon)
    for index in range(count):
        (ax, ay), (bx, by) = polygon[index], polygon[(index + 1) % count]
        cross = (bx - ax) * (y - ay) - (by - ay) * (x - ax)
        if cross == 0 and min(ax, bx) <= x <= max(ax, bx) and min(ay, by) <= y <= max(ay, by):
            return 0
        if ay <= y:
            if by > y and cross > 0:
                winding += 1
        elif by <= y and cross < 0:
            winding -= 1
    return 1 if winding != 0 else -1


def limits_at(polygon, mass):
    """Die Schwerpunktlagen, an denen der Rand die Masse `mass` trifft."""
    found = []
    count = len(polygon)
    for index in range(count):
        (ax, ay), (bx, by) = polygon[index], polygon[(index + 1) % count]
        if ay == by:
            if ay == mass:
                found += [ax, bx]
        elif min(ay, by) <= mass <= max(ay, by):
            found.append(ax + (mass - ay) / (by - ay) * (bx - ax))
    return found


def main():
    cases = []
    for name, sheet, loading, fuel_l, trip_l in CASES:
        arm_m, mass_kg = M_PER[sheet["arm_unit"]], KG_PER[sheet["mass_unit"]]
        # Der Beladeplan in den Einheiten des Blatts.
        lines = [(F(sheet["empty_mass"]), F(sheet["empty_arm"]))]
        problems = []
        for station in sheet["stations"]:
            if station["id"] not in loading:
                continue
            mass = F(loading[station["id"]])
            lines.append((mass, F(station["arm"])))
            if station["max_mass"] is not None and mass > F(station["max_mass"]):
                problems.append("station-over-max")
        dry_mass = sum(mass for mass, _ in lines)
        dry_moment = sum(mass * arm for mass, arm in lines)

        def with_fuel(liters):
            # Kraftstoff in der Masseneinheit des Blatts.
            mass = F(liters) * F(sheet["fuel_density_kg_per_l"]) / mass_kg
            return dry_mass + mass, dry_moment + mass * F(sheet["fuel_arm"])

        polygon = [(F(arm), F(mass)) for arm, mass in sheet["envelope"]]

        def point(mass, moment, code):
            arm = moment / mass
            out = {
                "mass_kg": float(mass * mass_kg),
                "arm_m": float(arm * arm_m),
                "moment_kg_m": float(moment * mass_kg * arm_m),
            }
            if len(polygon) >= 3:
                where = side(polygon, (arm, mass))
                out["inside"] = where >= 0
                if where < 0:
                    limits = limits_at(polygon, mass)
                    if limits:
                        nearest = min(limits, key=lambda limit: abs(limit - arm))
                        out["deviation"] = "forward" if arm < nearest else "aft"
                        out["deviation_m"] = float(abs(nearest - arm) * arm_m)
                    else:
                        out["deviation"] = "no-range"
                    if code:
                        problems.append(code)
            return out, mass

        zero_fuel, zero_mass = point(dry_mass, dry_moment, None)
        takeoff, takeoff_mass = point(*with_fuel(fuel_l), "cg-takeoff")
        if takeoff_mass > F(sheet["max_takeoff_mass"]):
            problems.append("over-max-takeoff")
        landing = None
        if trip_l is not None:
            landing, landing_mass = point(*with_fuel(max(fuel_l - trip_l, 0)), "cg-landing")
            if sheet["max_landing_mass"] is not None and landing_mass > F(sheet["max_landing_mass"]):
                problems.append("over-max-landing")
        if sheet["max_zero_fuel_mass"] is not None and zero_mass > F(sheet["max_zero_fuel_mass"]):
            problems.append("over-max-zero-fuel")
        cases.append({
            "name": name,
            "sheet": sheet,
            "loading": [{"station": station, "mass": mass} for station, mass in loading.items()],
            "fuel_at_takeoff_l": fuel_l,
            "trip_fuel_l": trip_l,
            "zero_fuel": zero_fuel,
            "takeoff": takeoff,
            "landing": landing,
            "problems": sorted(problems),
        })
    print(json.dumps({
        "id": "WB-001",
        "description": "Masse und Schwerpunkt für erfundene Flugzeuge und Beladungen: ohne Kraftstoff, beim Abflug und bei der Landung, Lage zur Hüllkurve und überschrittene Höchstmassen",
        "source": "Zahlen erfunden, sie stehen für kein Muster; Rechnung unabhängig vom Rust-Kern mit Brüchen in den Einheiten des Beladeblatts und der Umlaufzahl für die Hüllkurve",
        "license": "CC0-1.0",
        "generated_by": "tools/flight-fixtures/wb_reference.py",
        "generated_on": "2026-12-01",
        "human_verified": False,
        "cases": cases,
    }, ensure_ascii=False, indent=1))


if __name__ == "__main__":
    main()
