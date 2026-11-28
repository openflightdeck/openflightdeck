# 0002 Luftraumgeometrie: Festlegungen in ofd-units und ofd-geo

Stand: 28.11.2026 · Status: übernommen mit Pull Request 1, Merge von Rene am 28.11.2026 freigegeben

## Kontext

M2 legt fest, wie der Kern Höhen, Kurse und Lufträume rechnet. Einige Fragen haben keine einzig richtige Antwort; sie müssen einmal entschieden und dann überall gleich gehandhabt werden. Diese Datei sammelt die Entscheidungen, damit sie bei der Durchsicht auffallen und später nicht stillschweigend kippen.

## Entscheidungen

### Einheiten und Bezüge (ofd-units)

1. **Eigene Typen statt der Crate `uom`.** `uom` kennt Einheiten, aber keine Bezugssysteme; genau die sind hier das Risiko. Die Typen sind klein, ohne Abhängigkeiten, und jede erlaubte Rechnung ist ausdrücklich hingeschrieben.
2. **Jeder Wert ist endlich.** Konstruktoren lehnen `NaN` und Unendlich ab. Ein `NaN` in einer Höhe würde jeden Vergleich mit `false` beantworten und einen Luftraum stillschweigend verschwinden lassen.
3. **Flugfläche ↔ AMSL rechnet wie ein Höhenmesser:** Standardatmosphäre nach ICAO Doc 7488, keine Temperaturkorrektur. Das Ergebnis ist die Höhe, die ein auf QNH eingestellter Höhenmesser anzeigt. Das passt zu Luftraumgrenzen, die ebenfalls nach Höhenmesser geflogen werden.
4. **Das QNH muss zwischen 800 und 1100 hPa liegen.** Das fängt die Verwechslung von hPa und inHg ab. Ein Standard-QNH als stillen Vorgabewert gibt es nicht.
5. **Missweisung Ost ist positiv.** Missweisend = rechtweisend − Missweisung.

### Geometrie (ofd-geo)

6. **Distanzen und Kurse auf dem WGS84-Ellipsoid**, gerechnet mit `geographiclib-rs` (MIT), nicht auf der Kugel. Der Unterschied wäre bis zu 0,5 %.
7. **Gerade Stücke einer Luftraumgrenze sind Geodäten.** Folgt eine Grenze einem Breitenkreis oder einer Staatsgrenze, muss `ofd-navdata` sie vorher in genügend Ecken zerlegen. Auf einer 480 km langen Ost-West-Kante bei 52° Nord liegen Geodäte und Breitenkreis knapp 6 km auseinander; bei den in Deutschland üblichen Kanten unter 20 km sind es unter 10 m.
8. **Kreisbögen werden in Sehnen zerlegt**, die höchstens 1 m vom Bogen abweichen und innen liegen. Die Fläche ist damit um höchstens 1 m zu klein.
9. **Der Rand gehört zum Luftraum**, seitlich wie in der Höhe. Genau auf der Grenze oder genau in der Höhe der Ober- oder Untergrenze gilt als innen. Für Warnungen ist das die vorsichtige Seite; in gestapelten Lufträumen liegt man auf der Trennfläche in beiden.
10. **„GND“ heißt nach unten offen.** Eine Höhe unter null liegt nicht „unter dem Luftraum“.
11. **Grenzen in ft AGL ohne Geländehöhe ergeben einen Fehler**, keine geratene Antwort. Was die App dann anzeigt, entscheidet die Warnlogik (M7).
12. **Lage und Schnitte werden auf einer Kugel gerechnet**, nachdem alle Linien entlang der Geodäte in Stücke von höchstens 20 km zerlegt sind. Der Fehler daraus liegt unter 5 cm (Test `geo_004_great_circle_stays_on_geodesic`).
13. **Missweisung aus dem WMM2025**, Koeffizienten unverändert von NOAA eingebettet (gemeinfrei), gültig 2025.0 bis 2030.0. Außerhalb der Gültigkeit und in der Umgebung der Magnetpole gibt es einen Fehler statt eines Werts.

### Fixtures

14. **Rechenwerte brauchen keine menschliche Prüfung, Luftraumdaten schon.** Die Vergleichswerte zu GEO-001 und GEO-002 stammen aus GeographicLib und von NOAA. Die 20 Fälle zu GEO-004 sind erfunden und unabhängig nachgerechnet; sie sind als `human_verified: false` markiert. GEO-004 bleibt offen, bis 20 Fälle mit echten Lufträumen gegen die ICAO-Karte geprüft sind.

## Folgen

- `ofd-navdata` (M3) muss Breitenkreis- und Grenzverläufe zerlegen, Bögen mit ihrem Drehsinn übergeben und Höhengrenzen mit Bezug liefern.
- `ofd-alerts` (M7) muss entscheiden, wie es mit fehlender Geländehöhe und mit der Abweichung zwischen GNSS-Höhe und barometrischer Höhe umgeht.
- Neue Abhängigkeit: `geographiclib-rs` mit `libm`, beide MIT. Für Tests in `ofd-geo` zusätzlich `serde_json`.
- Zum 1.1.2030 muss WMM2030 eingebettet werden.
