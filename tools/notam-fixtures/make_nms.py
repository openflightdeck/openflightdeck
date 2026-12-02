#!/usr/bin/env python3
"""Erzeugt eine nachgestellte Antwort des NOTAM-Dienstes der FAA (NMS).

Alle NOTAMs hier sind erfunden. Kein Amt hat sie herausgegeben. Sie haben
die Form, in der der Dienst NOTAMs liefert (GeoJSON mit dem Wortlaut nach
ICAO), und nennen echte Flugplätze und Gebiete, damit der Kern sie gegen
die Navigationsdaten aus fixtures/openaip/ halten kann.

Der gedachte Abruf: 2.12.2026, 09:00 UTC. Der gedachte Flug: EDAZ nach
EDBM am 3.12.2026 um 10:00 UTC in 3000 ft.

    python3 tools/notam-fixtures/make_nms.py > fixtures/notam/nms-nachgestellt.json
"""

import json
import sys

CIVIL = "EDDZYNYX"
MILITARY = "ETCZYOYX"
# Eine Stelle, die NOTAMs anderer wortgleich weitergibt.
RELAY = "EUECYIYN"

# (herausgebende Stelle, letzte Änderung, Wortlaut, wozu der Fall da ist)
NOTAMS = [
    # --- Startplatz EDAZ ---------------------------------------------------
    (CIVIL, "2026-11-30T08:12:00.000Z", """A8001/26 NOTAMN
Q) EDWW/QMRLC/IV/NBO/A /000/999/5212N01310E005
A) EDAZ B) 2612010600 C) 2612201600
E) RWY 07/25 GRASS CLSD DUE TO WIP.""",
     "Startplatz, gilt durchgehend"),
    (CIVIL, "2026-11-28T10:00:00.000Z", """081204 EUECYIYN
NOTAM REPLACED BY A8006/26
ORIGINAL NOTAM
(A8005/26 NOTAMN
Q) EDWW/QFUAU/IV/NBO/A /000/999/5212N01310E005
A) EDAZ B) 2611280900 C) 2612051600
E) FUEL AVGAS 100LL NOT AVBL.)""",
     "vom Dienst als ersetzt gekennzeichnet: zählt nicht"),
    (CIVIL, "2026-12-01T15:30:00.000Z", """A8006/26 NOTAMR A8005/26
Q) EDWW/QFUAU/IV/NBO/A /000/999/5212N01310E005
A) EDAZ B) 2612011530 C) 2612101600
E) FUEL AVGAS 100LL NOT AVBL.""",
     "ersetzt A8005/26"),
    (CIVIL, "2026-11-20T09:00:00.000Z", """A8032/26 NOTAMN
Q) EDWW/QFALT/IV/NBO/A /000/999/5212N01310E005
A) EDAZ B) 2611200900 C) 2612011200
E) AD OPR HR LTD DUE TO STAFF SHORTAGE.""",
     "vor dem Abruf abgelaufen: zählt nicht"),
    (CIVIL, "2026-12-01T12:00:00.000Z", """A8033/26 NOTAMN
Q) EDWW/QFALC/IV/NBO/A /000/999/5212N01310E005
A) EDAZ B) 2612100600 C) 2612101800
E) AD CLSD DUE TO EVENT.""",
     "beginnt erst am 10.12.: zählt für den Flug am 3.12. nicht"),
    (CIVIL, "2026-12-01T12:05:00.000Z", """A8034/26 NOTAMN
Q) EDWW/QFALT/IV/NBO/A /000/999/5212N01310E005
A) EDAZ B) 2612021200 C) 2612021800
E) AD OPS LTD DUE TO RESCUE EXER. EXP DLA.""",
     "gilt nur am 2.12. nachmittags: zählt ohne Abflugzeit, mit Abflug am 3.12. nicht"),
    # --- Zielplatz EDBM ----------------------------------------------------
    (CIVIL, "2026-11-30T07:00:00.000Z", """A8002/26 NOTAMN
Q) EDWW/QFAAH/IV/BO /A /000/999/5204N01138E005
A) EDBM B) 2612010000 C) 2612312359
D) MON-FRI 0800-1600
E) AD OPR HR CHANGED: MON-FRI 0800-1600. PPR OUTSIDE THESE HR.""",
     "Zielplatz, Zeitplan trifft das Zeitfenster"),
    (CIVIL, "2026-11-30T07:10:00.000Z", """A8004/26 NOTAMN
Q) EDWW/QFALC/IV/NBO/A /000/999/5204N01138E005
A) EDBM B) 2612010000 C) 2612072200
D) DAILY 1800-2200
E) AD CLSD DUE TO NIGHT FLYING TRAINING OF LOCAL CLUB.""",
     "Zielplatz, wirkt laut Zeitplan im Zeitfenster nicht"),
    # --- Ein Flugplatz, der nicht zur Route gehört --------------------------
    (CIVIL, "2026-11-29T18:00:00.000Z", """A8003/26 NOTAMN
Q) EDWW/QMXLC/IV/M  /A /000/999/5222N01331E005
A) EDDB B) 2612010500 C) 2612152000
E) TWY K CLSD BTN TWY K3 AND TWY K4.""",
     "anderer Flugplatz: zählt für den Flug nicht"),
    # --- Beschränkungsgebiete ------------------------------------------------
    (CIVIL, "2026-12-01T06:07:00.000Z", """D8010/26 NOTAMN
Q) EDWW/QRRCA/IV/BO /W /000/107/5208N01216E006
A) EDWW B) 2612030700 C) 2612041500
D) 03-04 0700-1500
E) RESTRICTED AREA EDR73C (ALTENGRABOW) ACTIVE.
F) GND G) 10700FT AMSL""",
     "aktiviert ED-R73C, durch das die Route führt"),
    (CIVIL, "2026-12-01T06:08:00.000Z", """D8011/26 NOTAMN
Q) EDWW/QRRCA/IV/BO /W /000/030/5258N01306E003
A) EDWW B) 2612030700 C) 2612031500
E) RESTRICTED AREA EDR50 (MESEBERG) ACTIVE.
F) GND G) 3000FT AMSL""",
     "aktiviert ED-R50, weit nördlich der Route: zählt für den Flug nicht"),
    (CIVIL, "2026-12-01T06:09:00.000Z", """D8012/26 NOTAMN
Q) EDWW/QRRCA/IV/BO /W /000/107/5212N01210E006
A) EDWW B) 2612030700 C) 2612031500
E) RESTRICTED AREA EDR73B (ALTENGRABOW) ACTIVE.
F) GND G) 10700FT AMSL""",
     "wird von D8013/26 aufgehoben"),
    (CIVIL, "2026-12-01T16:00:00.000Z", """D8013/26 NOTAMC D8012/26
Q) EDWW/QRRCN/IV/BO /W /000/107/5212N01210E006
A) EDWW B) 2612011600
E) RESTRICTED AREA EDR73B (ALTENGRABOW) ACTIVATION CNL.""",
     "hebt D8012/26 auf"),
    (CIVIL, "2026-12-01T06:20:00.000Z", """B8024/26 NOTAMN
Q) EDWW/QRTCA/IV/BO /W /100/245/5206N01200E010
A) EDWW B) 2612030600 C) 2612031600
E) TEMPORARY RESTRICTED AREA ACT FOR MIL EXER. ENTRY PROHIBITED.
F) FL100 G) FL245""",
     "zeitweiliges Beschränkungsgebiet über der geplanten Höhe"),
    # --- Entlang der Route ----------------------------------------------------
    (CIVIL, "2026-12-01T09:00:00.000Z", """B8020/26 NOTAMN
Q) EDWW/QWPLW/IV/M  /W /000/100/5210N01248E002
A) EDWW B) 2612030800 C) 2612031400
E) PJE WILL TAKE PLACE WI RADIUS 2NM CENTERED ON 521024N 0124800E.
F) GND G) FL100""",
     "Kreis aus dem Text, die Route führt hindurch"),
    (CIVIL, "2026-11-15T07:30:00.000Z", """ORIGINAL NOTAM
(E8021/26 NOTAMN
Q) EDWW/QOBCE/IV/M  /AE/000/005/5207N01200E001
A) EDXX B) 2611150700 C) 2612012359EST
E) MOBILE CRANE ERECTED PSN 520700N 0120012E.
ELEV 420FT 190FT AGL. LGTD.)""",
     "Hindernis an einem Punkt nahe der Route, Ende geschätzt und überschritten"),
    (CIVIL, "2026-12-01T09:10:00.000Z", """B8022/26 NOTAMN
Q) EDWW/QWULW/IV/BO /W /000/015/5215N01230E003
A) EDWW B) 2612030600 C) 2612031800
E) UNMANNED ACFT ACTIVITY WI AREA:
521700N 0122600E - 521700N 0123400E -
521300N 0123400E - 521300N 0122600E.
F) GND G) 1500FT AMSL""",
     "Vieleck aus dem Text, vier Seemeilen neben der Route"),
    (CIVIL, "2026-12-01T09:20:00.000Z", """B8023/26 NOTAMN
Q) EDWW/QWPLW/IV/M  /W /000/100/5338N01000E003
A) EDWW B) 2612030800 C) 2612031400
E) PJE WILL TAKE PLACE WI RADIUS 3NM CENTERED ON 533800N 0100000E.
F) GND G) FL100""",
     "weit weg von der Route: zählt für den Flug nicht"),
    (CIVIL, "2026-12-01T09:30:00.000Z", """B8025/26 NOTAMN
Q) EDWW/QNVAS/I /BO /E /000/999/5201N01231E025
A) EDWW B) 2612010800 C) 2612052359
E) VOR/DME U/S DUE TO MAINT.""",
     "nur für Instrumentenflüge"),
    (CIVIL, "2026-12-01T09:40:00.000Z", """B8026/26 NOTAMN
Q) EDWW/QWBLW/IV/M  /W /000/050/5214N01300E003
A) EDWW B) 2612010700 C) 2612101500
D) WED 0400-1200 EXC DEC 09
E) AEROBATICS WI RADIUS 3NM CENTERED ON 521400N 0130000E.
F) GND G) 5000FT AMSL""",
     "Zeitplan in einer Form, die der Leser nicht versteht: zählt durchgehend"),
    (MILITARY, "2026-12-01T10:00:00.000Z", """D8010/26 NOTAMN
Q) EDWW/QWMLW/IV/BO /W /000/030/5205N01255E001
A) EDWW B) 2612030800 C) 2612031200
E) GUN FIRING WILL TAKE PLACE WI RADIUS 1NM CENTERED ON 520500N 0125500E.
F) GND G) 3000FT AMSL""",
     "gleiche Nummer wie das zivile D8010/26, andere Stelle: beide zählen"),
    # --- Gebietsweit ---------------------------------------------------------
    (CIVIL, "2026-11-30T12:00:00.000Z", """A8030/26 NOTAMN
Q) EDWW/QGWXX/IV/NBO/E /000/999/5330N01000E999
A) EDWW B) 2612010000 C) 2612152359
E) GNSS INTERFERENCE MAY OCCUR IN FIR BREMEN. PILOTS ARE ADVISED TO
REPORT LOSS OF GNSS SIGNAL TO ATC.""",
     "ohne umgrenztes Gebiet, für das Fluginformationsgebiet der Route"),
    (CIVIL, "2026-11-30T12:10:00.000Z", """A8031/26 NOTAMN
Q) EDMM/QGWXX/IV/NBO/E /000/999/4900N01200E999
A) EDMM B) 2612010000 C) 2612152359
E) GNSS INTERFERENCE MAY OCCUR IN FIR MUENCHEN.""",
     "anderes Fluginformationsgebiet: zählt für den Flug nicht"),
    (CIVIL, "2026-12-01T13:00:00.000Z", """B8027/26 NOTAMN
Q) EDXX/QAFXX/IV/NBO/E /000/999/5123N01019E262
A) EDGG EDWW EDMM B) 2612011300 C) 2612312359
E) SECURITY - HAZARDOUS SITUATION IN THE AIRSPACE OF EXAMPLE STATE.
OPERATORS ARE ADVISED NOT TO ENTER FIR EXAMPLE.""",
     "sehr großer Kreis der Q-Zeile über der Route: gebietsweit, nicht „entlang der Route“"),
    (RELAY, "2026-12-01T13:00:00.000Z", """B8027/26 NOTAMN
Q) EDXX/QAFXX/IV/NBO/E /000/999/5123N01019E262
A) EDGG EDWW EDMM B) 2612011300 C) 2612312359
E) SECURITY - HAZARDOUS SITUATION IN THE AIRSPACE OF EXAMPLE STATE.
OPERATORS ARE ADVISED NOT TO ENTER FIR EXAMPLE.""",
     "dasselbe NOTAM, von einer zweiten Stelle wortgleich weitergegeben: zählt einmal"),
    (CIVIL, "2026-12-01T13:10:00.000Z", """B8028/26 NOTAMN
Q) EDMM/QSPLT/IV/BO /E /000/245/4800N01130E100
A) EDMM B) 2612011300 C) 2612312359
E) APPROACH CONTROL SERVICE LIMITED DUE TO STAFF SHORTAGE. EXP DLA.""",
     "sehr großer Kreis der Q-Zeile fern der Route: zählt für den Flug nicht"),
    # --- Was der Leser nicht als NOTAM annimmt -------------------------------
    (CIVIL, "2026-12-01T00:10:00.000Z", """A8041/26 NOTAMR A7999/26
Q) EDWW/QKKKK/K /K  /K /000/999/5330N01000E999
A) EDWW B) 2612010010 C) 2701010010EST
E) CHECKLIST
YEAR=2026 8001 8002 8003 8004 8006 8030 8031 8033 8034
LATEST PUBLICATIONS
AIP AMDT 12/26""",
     "Prüfliste: wird gezählt, nicht gezeigt"),
    (CIVIL, "2026-12-01T11:00:00.000Z", """A8040/26 NOTAMN
Q) EDWW/QMRLC/IV/NBO/A /000/999/5212N01310E005
A) EDAZ B) 2613010600 C) 2612201600
E) RWY 07/25 CLSD.""",
     "Monat 13 in Feld B: wird abgelehnt und gezählt"),
]


def feature(office, updated, wording, local_only=False):
    number = wording.split(" NOTAM")[0].split("(")[-1].split("\n")[-1]
    translation = (
        {"type": "LOCAL_FORMAT", "simpleText": wording}
        if local_only
        else {"type": "ICAO", "formattedText": wording.replace("\n", "\r\n")}
    )
    return {
        "type": "Feature",
        "properties": {
            "coreNOTAMData": {
                "notamEvent": {"scenario": "erfunden"},
                "notam": {
                    "id": f"ERFUNDEN_{office}_{number}",
                    "number": number,
                    "classification": "INTL",
                    "accountId": office,
                    "lastUpdated": updated,
                },
                "notamTranslation": [translation],
            }
        },
        "geometry": {"type": "GeometryCollection", "geometries": []},
    }


def main():
    features = [feature(office, updated, wording) for office, updated, wording, _ in NOTAMS]
    # Ein Eintrag ohne Wortlaut nach ICAO: Er fehlt im Paket und wird gezählt.
    features.append(
        feature(CIVIL, "2026-12-01T11:30:00.000Z", "A8042/26 NOTAMN\nNUR ORTSFORMAT", local_only=True)
    )
    # Der Dienst liefert Einträge mehrfach; einer steht hier doppelt.
    features.append(features[0])
    json.dump(
        {
            "status": "Success",
            "erfunden": "Nachgestellt von tools/notam-fixtures/make_nms.py. Kein Amt hat diese NOTAMs herausgegeben.",
            "data": {"geojson": features},
        },
        sys.stdout,
        ensure_ascii=False,
        indent=1,
    )
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
