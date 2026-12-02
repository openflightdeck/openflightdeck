# Höhenwind vom 2.12.2026

Die Antwort von Open-Meteo für drei Orte entlang der Strecke Schönhagen (EDAZ) – Großenhain (EDAK) – Dresden (EDDC), abgerufen am 2.12.2026 um 13:40 UTC. Sie nennt die Vorhersage des Modells ICON des Deutschen Wetterdienstes für den 3.12.2026 von 09:00 bis 15:00 UTC.

| Datei | Inhalt |
| --- | --- |
| `winds.json` | Je Ort der Wind in 10 m über Grund und auf zehn Druckflächen von 1000 bis 500 hPa mit deren Höhe, stündlich |

Die Abfrage ist genau die, die der Kern für diese Strecke mit Abflug am 3.12.2026 um 10:00 UTC stellt; sie steht als `WINDS_URL` in `crates/ofd-core/tests/trip.rs`:

```
https://api.open-meteo.com/v1/forecast?latitude=51.980,51.531,51.220&longitude=13.262,13.462,13.665&hourly=wind_speed_10m,wind_direction_10m,wind_speed_{p}hPa,wind_direction_{p}hPa,geopotential_height_{p}hPa (für p = 1000, 975, 950, 925, 900, 850, 800, 700, 600, 500)&wind_speed_unit=kn&models=icon_seamless&timeformat=unixtime&start_hour=2026-12-03T09:00&end_hour=2026-12-03T15:00
```

Die Datei ist unverändert. Die Orte in der Antwort sind die Gitterpunkte des Modells neben den verlangten Punkten, jeder mit seiner Geländehöhe.

**Lizenz:** Wetterdaten von Open-Meteo (https://open-meteo.com), CC BY 4.0. Die Vorhersage stammt vom Deutschen Wetterdienst (Modell ICON).

**Wofür:** WX-004. `crates/ofd-wx/tests/aloft.rs` liest die Datei und rechnet den Wind in einer Höhe von Hand nach; `crates/ofd-core/tests/trip.rs` rechnet damit das Navlog. Die Winde sind die Vorhersage für einen Tag und kein Maßstab für etwas anderes. `human_verified` gibt es hier nicht: Die Datei ist die Quelle selbst, und die erwarteten Werte stehen mit Rechnung im Test.
