# Eingebettete Modelldaten

## WMM2025.COF

Koeffizienten des World Magnetic Model 2025, gültig von 2025.0 bis 2030.0.

- **Herausgeber:** NOAA National Centers for Environmental Information (NCEI) und British Geological Survey
- **Quelle:** <https://www.ncei.noaa.gov/products/world-magnetic-model>, Archiv `WMM2025COF.zip` (Stand der Datei: 13.11.2024), abgerufen am 28.11.2026
- **Lizenz:** gemeinfrei. NOAA schreibt dazu, das WMM, sein Quelltext und die Koeffizienten seien Public Domain und nicht urheberrechtlich geschützt.
- **Unverändert übernommen.** SHA-256: `dfa8597825af4e0b87ff4198a5b4fb661b3c49f4cd090cd0164e0259b075582f`

Ab 2030 gibt es ein neues Modell. `MagneticModel` liefert außerhalb der Gültigkeit einen Fehler statt eines veralteten Werts; die neue Datei kommt dann als weitere Ausgabe dazu.
