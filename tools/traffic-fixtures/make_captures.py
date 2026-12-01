#!/usr/bin/env python3
"""Erzeugt nachgestellte Mitschnitte eines Verkehrsempfängers und die
Werte, die der Kern daraus lesen muss.

Die Mitschnitte sind erfunden. Sie haben das Format, in dem ein Stratux
(GDL90 über UDP) und ein FLARM (NMEA) senden, und sind nach der GDL 90 Data
Interface Specification (560-1058-00 Rev A), der Erweiterung von ForeFlight
und der Schnittstellenbeschreibung von FLARM gebaut. Ein echter Mitschnitt
sind sie nicht.

Gerechnet wird unabhängig vom Kern: die Prüfsumme Bit für Bit und gegen das
Beispiel der Spezifikation geprüft, Entfernung und Peilung mit GeographicLib.

Aufruf:
    python3 tools/traffic-fixtures/make_captures.py fixtures/traffic
"""

import json
import math
import sys
from pathlib import Path

from geographiclib.geodesic import Geodesic

WGS84 = Geodesic.WGS84
FT = 0.3048
NM = 1852.0
LSB = 180.0 / 2**23


def crc16(data: bytes) -> int:
    """Die Prüfsumme nach Abschnitt 2.2.3 der Spezifikation.

    Polynom 0x1021, Startwert 0. Das Byte wird nach dem Schieben
    eingerechnet, nicht davor; das Ergebnis weicht deshalb von dem ab, was
    unter dem Namen CRC-16/XMODEM läuft.
    """
    crc = 0
    for byte in data:
        high = crc & 0xFF00
        for _ in range(8):
            high = ((high << 1) ^ 0x1021 if high & 0x8000 else high << 1) & 0xFFFF
        crc = high ^ ((crc << 8) & 0xFFFF) ^ byte
    return crc


# Das Lebenszeichen aus Abschnitt 2.2.4 der Spezifikation als Gegenprobe.
assert crc16(bytes([0x00, 0x81, 0x41, 0xDB, 0xD0, 0x08, 0x02])) == 0x8BB3


def frame(message: bytes) -> bytes:
    crc = crc16(message)
    body = message + bytes([crc & 0xFF, crc >> 8])
    out = bytearray([0x7E])
    for byte in body:
        if byte in (0x7E, 0x7D):
            out += bytes([0x7D, byte ^ 0x20])
        else:
            out.append(byte)
    out.append(0x7E)
    return bytes(out)


def angle24(degrees: float) -> int:
    return round(degrees / LSB) & 0xFFFFFF


def angle_back(raw: int) -> float:
    if raw & 0x800000:
        raw -= 1 << 24
    return raw * LSB


def heartbeat(second_of_day: int) -> bytes:
    status1 = 0x81  # GPS-Position gültig, UAT bereit
    status2 = 0x01 | ((second_of_day >> 16) & 1) << 7  # UTC in Ordnung
    return bytes(
        [0, status1, status2, second_of_day & 0xFF, (second_of_day >> 8) & 0xFF, 0, 0]
    )


def report(
    message_id,
    address,
    lat,
    lon,
    altitude_ft,
    *,
    address_kind=0,
    alert=False,
    airborne=True,
    track_kind=1,
    nic=10,
    nacp=10,
    speed_kt=None,
    vertical_fpm=None,
    track_deg=0.0,
    emitter=1,
    callsign="",
):
    out = bytearray([message_id, (0x10 if alert else 0) | address_kind])
    out += address.to_bytes(3, "big")
    out += (0 if lat is None else angle24(lat)).to_bytes(3, "big")
    out += (0 if lon is None else angle24(lon)).to_bytes(3, "big")
    altitude = 0xFFF if altitude_ft is None else round((altitude_ft + 1000) / 25)
    misc = (0x8 if airborne else 0) | track_kind
    out += bytes([altitude >> 4, ((altitude & 0xF) << 4) | misc])
    out.append((nic << 4) | nacp)
    speed = 0xFFF if speed_kt is None else round(speed_kt)
    vertical = 0x800 if vertical_fpm is None else round(vertical_fpm / 64) & 0xFFF
    out += bytes([speed >> 4, ((speed & 0xF) << 4) | (vertical >> 8), vertical & 0xFF])
    out.append(round(track_deg * 256 / 360) & 0xFF)
    out.append(emitter)
    out += callsign.ljust(8).encode("ascii")
    out.append(0)
    assert len(out) == 28
    return bytes(out)


def geometric_altitude(feet: float) -> bytes:
    raw = round(feet / 5) & 0xFFFF
    return bytes([11, raw >> 8, raw & 0xFF, 0x00, 0x0A])


def device(name: str, long_name: str, msl: bool) -> bytes:
    out = bytearray([0x65, 0x00, 0x01])
    out += (0x0000_0000_5354_5258).to_bytes(8, "big")
    out += name.encode("ascii").ljust(8, b"\0")
    out += long_name.encode("ascii").ljust(16, b"\0")
    out += (1 if msl else 0).to_bytes(4, "big")
    assert len(out) == 39
    return bytes(out)


def quantized_altitude(feet):
    return round((feet + 1000) / 25) * 25 - 1000


def move(lat, lon, course_deg, meters):
    result = WGS84.Direct(lat, lon, course_deg, meters)
    return result["lat2"], result["lon2"]


def relation(own, target):
    line = WGS84.Inverse(own[0], own[1], target[0], target[1])
    return line["s12"], line["azi1"] % 360.0


def trend(fpm):
    if fpm is None:
        return "unknown"
    quantized = round(fpm / 64) * 64
    return "climbing" if quantized > 500 else "descending" if quantized < -500 else "level"


# Der eigene Flug: von Schönhagen (EDAZ) nach Osten, 100 kt, Druckhöhe
# 2500 ft, GPS-Höhe 2650 ft über dem Meer.
EDAZ = (52.2036, 13.1564)
OWN_ADDRESS = 0x3D1234
OWN_SPEED_KT = 100
OWN_PRESSURE_FT = 2500
OWN_MSL_FT = 2650


def own_at(t):
    return move(EDAZ[0], EDAZ[1], 90.0, OWN_SPEED_KT * NM / 3600 * t)


def gdl90_capture():
    lines = []
    truth = {}

    start_a = move(EDAZ[0], EDAZ[1], 45.0, 3 * NM)
    start_b = move(EDAZ[0], EDAZ[1], 180.0, 1 * NM)
    start_e = move(EDAZ[0], EDAZ[1], 270.0, 5 * NM)

    for t in range(15):
        records = [heartbeat(25_200 + t)]
        if t % 5 == 0:
            records.append(device("Stratux", "Nachgestellt", True))
        own = own_at(t)
        records.append(
            report(
                10,
                OWN_ADDRESS,
                own[0],
                own[1],
                OWN_PRESSURE_FT,
                speed_kt=OWN_SPEED_KT,
                vertical_fpm=0,
                track_deg=90.0,
                callsign="DEABC",
            )
        )
        records.append(geometric_altitude(OWN_MSL_FT))
        own_q = (angle_back(angle24(own[0])), angle_back(angle24(own[1])))
        targets = {}

        # A: Verkehrsflugzeug aus Nordost, sinkt mit 832 ft/min.
        a = move(start_a[0], start_a[1], 225.0, 250 * NM / 3600 * t)
        a_alt = 3500 - 832 / 60 * t
        records.append(
            report(
                20,
                0x3C6444,
                a[0],
                a[1],
                a_alt,
                speed_kt=250,
                vertical_fpm=-832,
                track_deg=225.0,
                emitter=3,
                callsign="DLH4AB",
            )
        )
        targets["DLH4AB"] = dict(
            position=a, altitude=a_alt, fpm=-832, track=225.0, speed=250, kind=3
        )

        # B: Motorflugzeug eine Meile südlich, gleiche Richtung, 200 ft
        # tiefer.
        b = move(start_b[0], start_b[1], 90.0, 100 * NM / 3600 * t)
        records.append(
            report(
                20,
                0x3D5678,
                b[0],
                b[1],
                2300,
                speed_kt=100,
                vertical_fpm=0,
                track_deg=90.0,
                callsign="DEXYZ",
            )
        )
        targets["DEXYZ"] = dict(position=b, altitude=2300, fpm=0, track=90.0, speed=100, kind=1)

        # C: das Echo des eigenen Transponders. Es darf nicht als Ziel
        # erscheinen.
        records.append(
            report(20, OWN_ADDRESS, own[0], own[1], OWN_PRESSURE_FT, callsign="DEABC")
        )

        # D: nur über den Transponder gehört: Höhe, aber keine Position.
        records.append(
            report(20, 0x4B1A2C, None, None, 4000, nic=0, nacp=0, track_kind=0)
        )
        targets["4B1A2C"] = dict(position=None, altitude=4000, fpm=None, track=None, speed=None, kind=1)

        # E: verschwindet nach drei Sekunden.
        if t <= 2:
            records.append(
                report(
                    20,
                    0x3E0001,
                    start_e[0],
                    start_e[1],
                    1500,
                    speed_kt=90,
                    vertical_fpm=640,
                    track_deg=0.0,
                    callsign="DMXYZ",
                )
            )
            targets["DMXYZ"] = dict(
                position=start_e, altitude=1500, fpm=640, track=0.0, speed=90, kind=1
            )

        # F: Fahrzeug am Boden in Schönhagen, selbst vergebene Adresse.
        records.append(
            report(
                20,
                0x000042,
                EDAZ[0],
                EDAZ[1],
                150,
                address_kind=1,
                airborne=False,
                speed_kt=0,
                vertical_fpm=0,
                track_kind=0,
                emitter=18,
                callsign="FOLLOWME",
            )
        )
        targets["FOLLOWME"] = dict(
            position=EDAZ, altitude=150, fpm=0, track=None, speed=0, kind=18, on_ground=True
        )

        for record in records:
            lines.append(f"{t}.000 gdl90 {frame(record).hex().upper()}")
        truth[t] = (own_q, targets)

    def check(time_s, last_t, present):
        own_q, targets = truth[last_t]
        own_alt_q = quantized_altitude(OWN_PRESSURE_FT)
        out = []
        for label in present:
            # Jedes Ziel zählt mit seiner letzten Meldung.
            seen_t = max(t for t in truth if t <= last_t and label in truth[t][1])
            data = truth[seen_t][1][label]
            entry = {
                "label": label,
                "relative_ft": quantized_altitude(data["altitude"]) - own_alt_q,
                "estimate": False,
                "trend": trend(data["fpm"]),
                "track_deg": data["track"],
                "ground_speed_kt": data["speed"],
                "on_ground": data.get("on_ground", False),
                "age_s": time_s - seen_t,
            }
            if data["position"] is None:
                entry.update(distance_m=None, bearing_deg=None, lat=None, lon=None)
            else:
                position = (
                    angle_back(angle24(data["position"][0])),
                    angle_back(angle24(data["position"][1])),
                )
                distance, bearing = relation(own_q, position)
                entry.update(
                    distance_m=round(distance, 2),
                    bearing_deg=round(bearing, 4),
                    lat=round(position[0], 7),
                    lon=round(position[1], 7),
                )
            out.append(entry)
        return {
            "time_s": time_s,
            "own": {
                "lat": round(own_q[0], 7),
                "lon": round(own_q[1], 7),
                "pressure_altitude_ft": own_alt_q,
                "altitude_ft": OWN_MSL_FT,
                "track_deg": 90.0,
                "ground_speed_kt": OWN_SPEED_KT,
                "age_s": time_s - last_t,
            },
            "targets": out,
        }

    expected = {
        "description": "Nachgestellter GDL90-Mitschnitt, erfunden. Kein echter Empfänger.",
        "device_name": "Nachgestellt",
        "checks": [
            check(2.5, 2, ["DLH4AB", "DEXYZ", "4B1A2C", "DMXYZ", "FOLLOWME"]),
            check(11.5, 11, ["DLH4AB", "DEXYZ", "4B1A2C", "DMXYZ", "FOLLOWME"]),
            check(14.5, 14, ["DLH4AB", "DEXYZ", "4B1A2C", "FOLLOWME"]),
        ],
        "silent_after_s": 30.0,
    }
    return lines, expected


def nmea(data: str) -> str:
    checksum = 0
    for char in data.encode("ascii"):
        checksum ^= char
    return f"${data}*{checksum:02X}"


def nmea_coordinate(value: float, degree_digits: int, positive: str, negative: str):
    hemisphere = positive if value >= 0 else negative
    value = abs(value)
    degrees = int(value)
    minutes = (value - degrees) * 60
    text = f"{degrees:0{degree_digits}d}{minutes:07.4f}"
    back = degrees + float(f"{minutes:07.4f}") / 60
    return text, hemisphere, back if hemisphere == positive else -back


def flarm_capture():
    lines = []
    truth = {}
    for t in range(15):
        own = own_at(t)
        lat_text, ns, lat_q = nmea_coordinate(own[0], 2, "N", "S")
        lon_text, ew, lon_q = nmea_coordinate(own[1], 3, "E", "W")
        own_q = (lat_q, lon_q)
        clock = f"0700{t:02d}"
        sentences = [
            nmea(f"GPRMC,{clock},A,{lat_text},{ns},{lon_text},{ew},100.0,090.0,011226,,"),
            nmea(f"GPGGA,{clock},{lat_text},{ns},{lon_text},{ew},1,09,0.9,807.7,M,44.0,M,,"),
            nmea(f"PGRMZ,{OWN_PRESSURE_FT},F,2"),
        ]
        alarm = 2 if 8 <= t <= 10 else 0
        # Entfernung und Richtung der Warnung in PFLAU: das Ziel G.
        if alarm:
            sentences.append(nmea(f"PFLAU,4,1,2,1,{alarm},32,2,-120,943,DD8F12"))
        else:
            sentences.append(nmea("PFLAU,4,1,2,1,0,,0,,,"))
        targets = {}

        def add(label, north, east, vertical, id_kind, address, track, speed, climb, kind, **extra):
            no_track = extra.get("no_track")
            fields = [
                "PFLAA",
                str(extra.get("alarm", 0)),
                str(north),
                "" if east is None else str(east),
                str(vertical),
                str(id_kind),
                address,
                "" if track is None else str(track),
                "",
                "" if speed is None else str(speed),
                "" if climb is None else f"{climb:.1f}",
                kind,
            ]
            if no_track is not None:
                fields.append("1" if no_track else "0")
            sentences.append(nmea(",".join(fields)))
            targets[label] = dict(
                north=north,
                east=east,
                vertical=vertical,
                track=track,
                speed=speed,
                climb=climb,
                alarm=extra.get("alarm", 0),
                no_track=bool(no_track),
                key=address,
            )

        # G: Segelflugzeug rechts voraus, 120 m tiefer; zeitweise Warnung.
        add("DD8F12", -500, 800, -120, 2, "DD8F12", 90, 30, 0.0, "1", alarm=alarm, no_track=False)
        # H: Motorflugzeug mit ICAO-Adresse, höher, steigt mit 3,2 m/s.
        add("3D5678", 1500, -2000, 85, 1, "3D5678", 270, 55, 3.2, "8", no_track=False)
        # I: will nicht verfolgt werden.
        add(None, 300, 300, 20, 2, "DDA111", 180, 25, -0.5, "1", no_track=True)
        # J: nur über den Transponder gehört: Entfernung, keine Richtung.
        add("4B1A2C", 2500, None, 310, 1, "4B1A2C", None, None, None, "A", no_track=False)
        # K: verschwindet nach zwei Sekunden. Altes Gerät ohne NoTrack-Feld.
        if t <= 1:
            add("DDB222", -3000, -100, -400, 2, "DDB222", 45, 20, -3.0, "7")

        for sentence in sentences:
            lines.append(f"{t}.000 nmea {sentence}")
        truth[t] = (own_q, targets)

    def check(time_s, last_t, present):
        out = []
        for key in present:
            seen_t = max(
                t
                for t in truth
                if t <= last_t and any(d["key"] == key for d in truth[t][1].values())
            )
            own_q, targets = truth[seen_t]
            label, data = next((l, d) for l, d in targets.items() if d["key"] == key)
            entry = {
                "label": label,
                "relative_ft": round(data["vertical"] / FT, 3),
                "estimate": False,
                "trend": "unknown"
                if data["climb"] is None
                else "climbing"
                if data["climb"] * 60 / FT > 500
                else "descending"
                if data["climb"] * 60 / FT < -500
                else "level",
                "track_deg": data["track"],
                "ground_speed_kt": None
                if data["speed"] is None
                else round(data["speed"] * 3600 / NM, 4),
                "alarm_level": data["alarm"],
                "no_track": data["no_track"],
                "age_s": time_s - seen_t,
            }
            if data["east"] is None:
                entry.update(distance_m=float(data["north"]), bearing_deg=None, lat=None, lon=None)
            else:
                distance = math.hypot(data["north"], data["east"])
                bearing = math.degrees(math.atan2(data["east"], data["north"])) % 360.0
                position = move(own_q[0], own_q[1], bearing, distance)
                entry.update(
                    distance_m=round(distance, 3),
                    bearing_deg=round(bearing, 4),
                    lat=round(position[0], 7),
                    lon=round(position[1], 7),
                )
            out.append(entry)
        own_q, _ = truth[last_t]
        return {
            "time_s": time_s,
            "own": {
                "lat": round(own_q[0], 7),
                "lon": round(own_q[1], 7),
                "pressure_altitude_ft": OWN_PRESSURE_FT,
                "altitude_ft": round(807.7 / FT, 3),
                "track_deg": 90.0,
                "ground_speed_kt": 100.0,
                "age_s": time_s - last_t,
            },
            "flarm_alarm_level": 2 if 8 <= last_t <= 10 else 0,
            "targets": out,
        }

    expected = {
        "description": "Nachgestellter FLARM-Mitschnitt, erfunden. Kein echtes Gerät.",
        "checks": [
            check(1.5, 1, ["DD8F12", "3D5678", "DDA111", "4B1A2C", "DDB222"]),
            check(9.5, 9, ["DD8F12", "3D5678", "DDA111", "4B1A2C", "DDB222"]),
            check(14.5, 14, ["DD8F12", "3D5678", "DDA111", "4B1A2C"]),
        ],
        "silent_after_s": 30.0,
    }
    return lines, expected


HEADER = """# Nachgestellter Mitschnitt eines Verkehrsempfängers. Erfunden, kein echtes Gerät.
# Erzeugt von tools/traffic-fixtures/make_captures.py.
# Je Zeile: Sekunden seit Beginn, Art (gdl90: ein Datagramm in Hexadezimalziffern;
# nmea: ein Satz), Inhalt.
"""


def main():
    target = Path(sys.argv[1])
    target.mkdir(parents=True, exist_ok=True)
    captures = (("gdl90-nachgestellt", gdl90_capture), ("flarm-nachgestellt", flarm_capture))
    for name, build in captures:
        lines, expected = build()
        (target / f"{name}.capture").write_text(
            HEADER + "\n".join(lines) + "\n", encoding="utf-8"
        )
        (target / f"{name}.expected.json").write_text(
            json.dumps(expected, indent=1, ensure_ascii=False) + "\n", encoding="utf-8"
        )


if __name__ == "__main__":
    main()
