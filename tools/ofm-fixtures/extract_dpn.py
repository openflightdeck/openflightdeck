#!/usr/bin/env python3
"""Schneidet aus einem OFMX-Export von open flightmaps die Meldepunkte heraus.

Aufruf:
    python3 -I tools/ofm-fixtures/extract_dpn.py <ofmx_ed.ofmx> <ziel.ofmx>

Das Ergebnis ist wieder eine gültige OFMX-Datei: das Wurzelelement der Quelle
mit all seinen Attributen und darin jedes `Dpn`-Element, Zeichen für Zeichen
wie in der Quelle. Alles andere (Lufträume, Flugplätze, Grenzen) bleibt weg,
damit die Testdaten klein bleiben.
"""

import re
import sys


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    source, target = sys.argv[1], sys.argv[2]
    with open(source, encoding="utf-8-sig") as handle:
        text = handle.read()
    root = re.search(r"<OFMX-Snapshot\b[^>]*>", text)
    if root is None:
        print("kein OFMX-Snapshot", file=sys.stderr)
        return 1
    points = re.findall(r"<Dpn\b.*?</Dpn>", text, flags=re.S)
    with open(target, "w", encoding="utf-8", newline="\n") as handle:
        handle.write('<?xml version="1.0" encoding="utf-8"?>\n')
        handle.write(root.group(0) + "\n")
        for point in points:
            handle.write("  " + point.replace("\r\n", "\n") + "\n")
        handle.write("</OFMX-Snapshot>\n")
    print(f"{len(points)} Dpn-Elemente nach {target}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
