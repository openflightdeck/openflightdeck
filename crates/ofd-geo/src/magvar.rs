//! Missweisung aus dem World Magnetic Model (WMM).
//!
//! Das WMM ist das Standardmodell des Erdmagnetfelds von NOAA/NCEI und dem
//! British Geological Survey. Es wird alle fünf Jahre neu herausgegeben; die
//! Koeffizienten sind gemeinfrei. Eingebettet ist WMM2025, gültig von 2025.0
//! bis 2030.0 (Datei `data/WMM2025.COF`, unverändert von NOAA).
//!
//! Gerechnet wird nach dem technischen Bericht zum WMM: Umrechnung der
//! geodätischen Position in Kugelkoordinaten, Summe der Kugelfunktionen bis
//! Grad 12 und Rückdrehung in das geodätische System.

use std::sync::OnceLock;

use ofd_units::{AltitudeAmsl, MagneticVariation};

use crate::{GeoError, LatLon};

/// Höchster Grad der Kugelfunktionen im WMM.
const MAX_DEGREE: usize = 12;
/// Feldgröße für Indizes 0 bis [`MAX_DEGREE`].
const SIZE: usize = MAX_DEGREE + 1;
/// Bezugsradius des WMM in Metern.
const REFERENCE_RADIUS_M: f64 = 6_371_200.0;
/// Große Halbachse von WGS84 in Metern.
const WGS84_A_M: f64 = 6_378_137.0;
/// Abplattung von WGS84.
const WGS84_F: f64 = 1.0 / 298.257_223_563;
/// Gültigkeitsdauer einer WMM-Ausgabe in Jahren.
const VALIDITY_YEARS: f64 = 5.0;
/// Unterhalb dieser Horizontalintensität in nT gilt die Missweisung als
/// unzuverlässig („Blackout Zone“ laut WMM-Bericht).
const BLACKOUT_HORIZONTAL_NT: f64 = 2000.0;
/// Näher als so viele Grad an einem geografischen Pol ist die Missweisung
/// nicht definiert.
const POLE_MARGIN_DEG: f64 = 0.01;

/// Die unveränderte Koeffizientendatei von NOAA.
const WMM2025_COF: &str = include_str!("../data/WMM2025.COF");

/// Ein Datum als Dezimaljahr, z.B. 2026.5 für den 2. Juli 2026.
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd)]
pub struct DecimalYear(f64);

impl DecimalYear {
    /// Dezimaljahr aus einem Kalenderdatum (gregorianisch). Der 1. Januar ist
    /// genau die Jahreszahl.
    pub fn from_ymd(year: i32, month: u32, day: u32) -> Result<Self, GeoError> {
        let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
        let lengths = [
            31,
            if leap { 29 } else { 28 },
            31,
            30,
            31,
            30,
            31,
            31,
            30,
            31,
            30,
            31,
        ];
        let index = month.checked_sub(1).ok_or(GeoError::InvalidDate)? as usize;
        let length = *lengths.get(index).ok_or(GeoError::InvalidDate)?;
        if day < 1 || day > length {
            return Err(GeoError::InvalidDate);
        }
        let before: u32 = lengths.iter().take(index).sum();
        let days_in_year = if leap { 366.0 } else { 365.0 };
        Ok(Self(
            f64::from(year) + f64::from(before + day - 1) / days_in_year,
        ))
    }

    /// Dezimaljahr aus einer Zahl.
    pub fn new(value: f64) -> Result<Self, GeoError> {
        if value.is_finite() {
            Ok(Self(value))
        } else {
            Err(GeoError::InvalidDate)
        }
    }

    /// Wert als Zahl.
    #[must_use]
    pub fn value(self) -> f64 {
        self.0
    }
}

/// Das Magnetfeld an einem Ort zu einem Zeitpunkt.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagneticField {
    /// Nordkomponente in nT.
    pub north_nt: f64,
    /// Ostkomponente in nT.
    pub east_nt: f64,
    /// Komponente nach unten in nT.
    pub down_nt: f64,
}

impl MagneticField {
    /// Horizontalintensität in nT.
    #[must_use]
    pub fn horizontal_nt(&self) -> f64 {
        self.north_nt.hypot(self.east_nt)
    }

    /// Missweisung, Ost positiv.
    ///
    /// Fehler, wo das Feld fast senkrecht steht (Horizontalintensität unter
    /// 2000 nT, die „Blackout Zone“ des WMM um die Magnetpole). Ein Kompass
    /// zeigt dort keine brauchbare Richtung.
    pub fn variation(&self) -> Result<MagneticVariation, GeoError> {
        if self.horizontal_nt() < BLACKOUT_HORIZONTAL_NT {
            return Err(GeoError::MagneticVariationUnreliable);
        }
        Ok(MagneticVariation::from_degrees_east(
            self.east_nt.atan2(self.north_nt).to_degrees(),
        )?)
    }
}

/// Ein Magnetfeldmodell mit Koeffizienten und Gültigkeit.
#[derive(Debug, Clone, PartialEq)]
pub struct MagneticModel {
    name: String,
    epoch: f64,
    /// Gauß-Koeffizienten g[n][m] in nT zur Epoche.
    g: [[f64; SIZE]; SIZE],
    /// Gauß-Koeffizienten h[n][m] in nT zur Epoche.
    h: [[f64; SIZE]; SIZE],
    /// Jährliche Änderung von g in nT.
    g_dot: [[f64; SIZE]; SIZE],
    /// Jährliche Änderung von h in nT.
    h_dot: [[f64; SIZE]; SIZE],
}

impl MagneticModel {
    /// Das eingebettete WMM2025.
    pub fn wmm2025() -> Result<&'static Self, GeoError> {
        static MODEL: OnceLock<Result<MagneticModel, GeoError>> = OnceLock::new();
        MODEL
            .get_or_init(|| Self::parse(WMM2025_COF))
            .as_ref()
            .map_err(Clone::clone)
    }

    /// Name des Modells, wie er in der Koeffizientendatei steht, z.B.
    /// „WMM-2025“. Gehört zusammen mit der Gültigkeit in jede Anzeige.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Beginn der Gültigkeit.
    #[must_use]
    pub fn valid_from(&self) -> DecimalYear {
        DecimalYear(self.epoch)
    }

    /// Ende der Gültigkeit.
    #[must_use]
    pub fn valid_until(&self) -> DecimalYear {
        DecimalYear(self.epoch + VALIDITY_YEARS)
    }

    /// Missweisung an `position` in der Höhe `altitude` am Datum `date`.
    ///
    /// Das WMM rechnet mit der Höhe über dem Ellipsoid. Der Unterschied zur
    /// Höhe über dem Meer (in Deutschland rund 45 m) ändert die Missweisung um
    /// weniger als ein Tausendstel Grad und wird vernachlässigt.
    ///
    /// Fehler außerhalb der Gültigkeit des Modells und dort, wo die
    /// Missweisung nicht zuverlässig bestimmbar ist.
    pub fn variation(
        &self,
        position: LatLon,
        altitude: AltitudeAmsl,
        date: DecimalYear,
    ) -> Result<MagneticVariation, GeoError> {
        self.field(position, altitude, date)?.variation()
    }

    /// Magnetfeld an `position` in der Höhe `altitude` am Datum `date`.
    ///
    /// Fehler außerhalb der Gültigkeit des Modells und unmittelbar an den
    /// geografischen Polen.
    pub fn field(
        &self,
        position: LatLon,
        altitude: AltitudeAmsl,
        date: DecimalYear,
    ) -> Result<MagneticField, GeoError> {
        let year = date.value();
        if year < self.epoch || year > self.epoch + VALIDITY_YEARS {
            return Err(GeoError::MagneticModelOutOfDate {
                decimal_year: year,
                valid_from: self.epoch,
                valid_until: self.epoch + VALIDITY_YEARS,
            });
        }
        if position.lat().abs() > 90.0 - POLE_MARGIN_DEG {
            return Err(GeoError::MagneticVariationUnreliable);
        }
        let elapsed = year - self.epoch;

        // Geodätisch → Kugelkoordinaten (Radius, geozentrische Breite).
        let lat = position.lat().to_radians();
        let lon = position.lon().to_radians();
        let height_m = altitude.as_m();
        let e2 = WGS84_F * (2.0 - WGS84_F);
        let (sin_lat, cos_lat) = lat.sin_cos();
        let prime_vertical = WGS84_A_M / (1.0 - e2 * sin_lat * sin_lat).sqrt();
        let p = (prime_vertical + height_m) * cos_lat;
        let z = (prime_vertical * (1.0 - e2) + height_m) * sin_lat;
        let radius = p.hypot(z);
        let geocentric_lat = (z / radius).asin();

        // Kolatitude θ: cos θ = sin φ', sin θ = cos φ'.
        let (cos_theta, sin_theta) = geocentric_lat.sin_cos();
        let (legendre, legendre_dtheta) = schmidt_legendre(cos_theta, sin_theta);

        let mut sin_m = [0.0; SIZE];
        let mut cos_m = [1.0; SIZE];
        for (m, (sine, cosine)) in sin_m.iter_mut().zip(cos_m.iter_mut()).enumerate() {
            let angle = m as f64 * lon;
            *sine = angle.sin();
            *cosine = angle.cos();
        }

        let ratio = REFERENCE_RADIUS_M / radius;
        let mut power = ratio * ratio; // (a/r)^(n+2), beginnend bei n = 0
        let mut b_radial = 0.0;
        let mut b_theta = 0.0;
        let mut b_lambda = 0.0;
        for n in 1..SIZE {
            power *= ratio;
            let mut sum_radial = 0.0;
            let mut sum_theta = 0.0;
            let mut sum_lambda = 0.0;
            for m in 0..=n {
                let g = coefficient(&self.g, n, m) + elapsed * coefficient(&self.g_dot, n, m);
                let h = coefficient(&self.h, n, m) + elapsed * coefficient(&self.h_dot, n, m);
                let cosine = cos_m.get(m).copied().unwrap_or(1.0);
                let sine = sin_m.get(m).copied().unwrap_or(0.0);
                let p_nm = coefficient(&legendre, n, m);
                let dp_nm = coefficient(&legendre_dtheta, n, m);
                sum_radial += (g * cosine + h * sine) * p_nm;
                sum_theta += (g * cosine + h * sine) * dp_nm;
                sum_lambda += m as f64 * (g * sine - h * cosine) * p_nm;
            }
            b_radial += (n as f64 + 1.0) * power * sum_radial;
            b_theta -= power * sum_theta;
            b_lambda += power * sum_lambda;
        }
        b_lambda /= sin_theta;

        // Kugelkoordinaten → Nord, Ost, unten im geozentrischen System.
        let north_geocentric = -b_theta;
        let east = b_lambda;
        let down_geocentric = -b_radial;

        // Drehung um den Unterschied zwischen geozentrischer und geodätischer Breite.
        let (sin_delta, cos_delta) = (geocentric_lat - lat).sin_cos();
        let north = north_geocentric * cos_delta - down_geocentric * sin_delta;
        let down = north_geocentric * sin_delta + down_geocentric * cos_delta;

        if !(north.is_finite() && east.is_finite() && down.is_finite()) {
            return Err(GeoError::MagneticVariationUnreliable);
        }
        Ok(MagneticField {
            north_nt: north,
            east_nt: east,
            down_nt: down,
        })
    }

    /// Liest eine Koeffizientendatei im Format von NOAA (`WMM.COF`).
    fn parse(text: &str) -> Result<Self, GeoError> {
        let mut lines = text.lines().enumerate();
        let (_, header) = lines
            .next()
            .ok_or(GeoError::MagneticModelData { line: 1 })?;
        let mut header_fields = header.split_whitespace();
        let epoch: f64 = header_fields
            .next()
            .and_then(|field| field.parse().ok())
            .filter(|value: &f64| value.is_finite())
            .ok_or(GeoError::MagneticModelData { line: 1 })?;
        let name = header_fields
            .next()
            .ok_or(GeoError::MagneticModelData { line: 1 })?
            .to_owned();

        let mut model = Self {
            name,
            epoch,
            g: [[0.0; SIZE]; SIZE],
            h: [[0.0; SIZE]; SIZE],
            g_dot: [[0.0; SIZE]; SIZE],
            h_dot: [[0.0; SIZE]; SIZE],
        };
        let mut count = 0;
        for (index, line) in lines {
            let number = index + 1;
            let bad = GeoError::MagneticModelData { line: number };
            // Die Datei endet mit Zeilen aus lauter Neunen.
            if line.trim_start().starts_with("9999") {
                break;
            }
            if line.trim().is_empty() {
                continue;
            }
            let mut fields = line.split_whitespace();
            let n: usize = parse_field(fields.next(), &bad)?;
            let m: usize = parse_field(fields.next(), &bad)?;
            if n == 0 || n > MAX_DEGREE || m > n {
                return Err(bad);
            }
            let values: [f64; 4] = [
                parse_field(fields.next(), &bad)?,
                parse_field(fields.next(), &bad)?,
                parse_field(fields.next(), &bad)?,
                parse_field(fields.next(), &bad)?,
            ];
            if values.iter().any(|value| !value.is_finite()) {
                return Err(bad);
            }
            let [g, h, g_dot, h_dot] = values;
            set_coefficient(&mut model.g, n, m, g);
            set_coefficient(&mut model.h, n, m, h);
            set_coefficient(&mut model.g_dot, n, m, g_dot);
            set_coefficient(&mut model.h_dot, n, m, h_dot);
            count += 1;
        }
        // Grad 1 bis 12 haben zusammen 90 Koeffizientenzeilen.
        let expected = MAX_DEGREE * (MAX_DEGREE + 3) / 2;
        if count != expected {
            return Err(GeoError::MagneticModelData { line: count + 2 });
        }
        Ok(model)
    }
}

fn parse_field<T: std::str::FromStr>(field: Option<&str>, bad: &GeoError) -> Result<T, GeoError> {
    field
        .and_then(|text| text.parse().ok())
        .ok_or_else(|| bad.clone())
}

fn coefficient(table: &[[f64; SIZE]; SIZE], n: usize, m: usize) -> f64 {
    table
        .get(n)
        .and_then(|row| row.get(m))
        .copied()
        .unwrap_or(0.0)
}

fn set_coefficient(table: &mut [[f64; SIZE]; SIZE], n: usize, m: usize, value: f64) {
    if let Some(cell) = table.get_mut(n).and_then(|row| row.get_mut(m)) {
        *cell = value;
    }
}

/// Schmidt-quasinormierte zugeordnete Legendre-Funktionen P[n][m](cos θ) und
/// ihre Ableitungen nach θ, für Grad 0 bis [`MAX_DEGREE`].
fn schmidt_legendre(cos_theta: f64, sin_theta: f64) -> ([[f64; SIZE]; SIZE], [[f64; SIZE]; SIZE]) {
    let mut p = [[0.0; SIZE]; SIZE];
    let mut dp = [[0.0; SIZE]; SIZE];
    set_coefficient(&mut p, 0, 0, 1.0);
    for n in 1..SIZE {
        // Diagonale: P[n][n] aus P[n-1][n-1].
        let factor = if n == 1 {
            1.0
        } else {
            (1.0 - 1.0 / (2.0 * n as f64)).sqrt()
        };
        let previous = coefficient(&p, n - 1, n - 1);
        let previous_d = coefficient(&dp, n - 1, n - 1);
        set_coefficient(&mut p, n, n, factor * sin_theta * previous);
        set_coefficient(
            &mut dp,
            n,
            n,
            factor * (sin_theta * previous_d + cos_theta * previous),
        );

        // Darunter: P[n][m] aus P[n-1][m] und P[n-2][m].
        for m in 0..n {
            let nf = n as f64;
            let mf = m as f64;
            let scale = (nf * nf - mf * mf).sqrt();
            let k = ((nf - 1.0) * (nf - 1.0) - mf * mf).max(0.0).sqrt();
            let p1 = coefficient(&p, n - 1, m);
            let dp1 = coefficient(&dp, n - 1, m);
            let (p2, dp2) = if n >= 2 {
                (coefficient(&p, n - 2, m), coefficient(&dp, n - 2, m))
            } else {
                (0.0, 0.0)
            };
            set_coefficient(
                &mut p,
                n,
                m,
                ((2.0 * nf - 1.0) * cos_theta * p1 - k * p2) / scale,
            );
            set_coefficient(
                &mut dp,
                n,
                m,
                ((2.0 * nf - 1.0) * (cos_theta * dp1 - sin_theta * p1) - k * dp2) / scale,
            );
        }
    }
    (p, dp)
}
