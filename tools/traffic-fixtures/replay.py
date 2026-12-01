#!/usr/bin/env python3
"""Spielt einen Mitschnitt eines Verkehrsempfängers über das Netz ab, damit
sich die App ohne Empfänger ausprobieren lässt.

GDL90-Datagramme gehen über UDP an Port 4000, NMEA-Sätze über UDP an Port
10110: dieselben Ports, auf denen die App hört. Die Zeiten des Mitschnitts
werden eingehalten; am Ende beginnt er von vorn, bis das Skript mit Strg+C
beendet wird.

Aufruf:
    python3 tools/traffic-fixtures/replay.py fixtures/traffic/gdl90-nachgestellt.capture
    python3 tools/traffic-fixtures/replay.py --host 192.168.1.23 --once <mitschnitt>

Ohne `--host` geht alles an den eigenen Rechner (127.0.0.1); dort hört die
App im iOS-Simulator. Für ein iPad im selben WLAN dessen Adresse angeben.
"""

import argparse
import socket
import time
from pathlib import Path

GDL90_PORT = 4000
NMEA_PORT = 10110


def read_capture(path: Path) -> list[tuple[float, int, bytes]]:
    """Liest die Zeilen eines Mitschnitts: Zeit, Port, Bytes."""
    records = []
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        try:
            seconds, kind, content = line.split(" ", 2)
            if kind == "gdl90":
                records.append((float(seconds), GDL90_PORT, bytes.fromhex(content)))
            elif kind == "nmea":
                records.append((float(seconds), NMEA_PORT, content.encode("ascii") + b"\r\n"))
            else:
                raise ValueError(f"unbekannte Art {kind}")
        except ValueError as error:
            raise SystemExit(f"{path}, Zeile {number}: {error}") from error
    return records


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("capture", type=Path, help="Mitschnitt, etwa fixtures/traffic/gdl90-nachgestellt.capture")
    parser.add_argument("--host", default="127.0.0.1", help="Adresse des Geräts mit der App")
    parser.add_argument("--once", action="store_true", help="nur einmal abspielen")
    arguments = parser.parse_args()

    records = read_capture(arguments.capture)
    if not records:
        raise SystemExit(f"{arguments.capture}: kein Datensatz")
    length = records[-1][0] + 1.0
    sender = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    rounds = 0
    try:
        while True:
            begin = time.monotonic()
            for seconds, port, payload in records:
                wait = begin + seconds - time.monotonic()
                if wait > 0:
                    time.sleep(wait)
                sender.sendto(payload, (arguments.host, port))
            rounds += 1
            print(f"{arguments.capture.name}: {len(records)} Datensätze an {arguments.host}, Durchlauf {rounds}")
            if arguments.once:
                break
            time.sleep(max(0.0, begin + length - time.monotonic()))
    except KeyboardInterrupt:
        pass


if __name__ == "__main__":
    main()
