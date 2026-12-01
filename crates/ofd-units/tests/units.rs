//! Nachweise für die Zeilen UNITS-001 bis UNITS-005 in `docs/parity.md`.

use std::ops::{Add, Sub};
use std::time::Duration;

use ofd_units::{
    AltitudeAmsl, Distance, FlightLevel, HeightAgl, MagneticCourse, MagneticVariation, Mass, Qnh,
    Speed, TrueCourse, UnitsError,
};

/// Bricht die Übersetzung ab, wenn `$ty` das Trait `$bound` implementiert.
///
/// Der Trick: Für jeden Typ gibt es eine Implementierung von `Probe<()>`. Eine
/// zweite Implementierung `Probe<Hit>` gibt es nur, wenn die Schranke erfüllt
/// ist. Dann ist `Probe<_>` nicht mehr eindeutig und der Test kompiliert nicht.
macro_rules! assert_not_impl {
    ($ty:ty: $($bound:tt)+) => {{
        trait Probe<Marker> {
            fn probe() {}
        }
        impl<T: ?Sized> Probe<()> for T {}
        #[allow(dead_code)]
        struct Hit;
        impl<T: ?Sized + $($bound)+> Probe<Hit> for T {}
        let _ = <$ty as Probe<_>>::probe;
    }};
}

/// Einfacher, fester Zufallsgenerator für Stichproben ohne weitere Crate.
struct Lcg(u64);

impl Lcg {
    /// Gleichverteilter Wert in `[0, 1)`.
    fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, min: f64, max: f64) -> f64 {
        min + (max - min) * self.unit()
    }
}

fn assert_close(actual: f64, expected: f64, tolerance: f64) {
    assert!(
        (actual - expected).abs() <= tolerance,
        "erwartet {expected} ± {tolerance}, erhalten {actual}"
    );
}

fn assert_relative(actual: f64, expected: f64, relative: f64) {
    let scale = expected.abs().max(f64::MIN_POSITIVE);
    assert!(
        ((actual - expected) / scale).abs() <= relative,
        "erwartet {expected} (relativ {relative}), erhalten {actual}"
    );
}

// ---------------------------------------------------------------------------
// UNITS-001 Höhe mit Bezug
// ---------------------------------------------------------------------------

/// UNITS-001: Zwischen AMSL, AGL und FL gibt es keine Addition, keine
/// Subtraktion und keinen Vergleich. Käme eine solche Implementierung dazu,
/// würde dieser Test nicht mehr kompilieren.
#[test]
fn units_001_altitude_references_do_not_mix() {
    assert_not_impl!(AltitudeAmsl: Add<HeightAgl>);
    assert_not_impl!(AltitudeAmsl: Add<FlightLevel>);
    assert_not_impl!(AltitudeAmsl: Add<AltitudeAmsl>);
    assert_not_impl!(HeightAgl: Add<AltitudeAmsl>);
    assert_not_impl!(HeightAgl: Add<FlightLevel>);
    assert_not_impl!(HeightAgl: Add<HeightAgl>);
    assert_not_impl!(FlightLevel: Add<AltitudeAmsl>);
    assert_not_impl!(FlightLevel: Add<HeightAgl>);
    assert_not_impl!(FlightLevel: Add<FlightLevel>);

    assert_not_impl!(AltitudeAmsl: Sub<HeightAgl>);
    assert_not_impl!(AltitudeAmsl: Sub<FlightLevel>);
    assert_not_impl!(HeightAgl: Sub<AltitudeAmsl>);
    assert_not_impl!(HeightAgl: Sub<FlightLevel>);
    assert_not_impl!(FlightLevel: Sub<AltitudeAmsl>);
    assert_not_impl!(FlightLevel: Sub<HeightAgl>);

    assert_not_impl!(AltitudeAmsl: PartialEq<HeightAgl>);
    assert_not_impl!(AltitudeAmsl: PartialEq<FlightLevel>);
    assert_not_impl!(HeightAgl: PartialEq<FlightLevel>);
    assert_not_impl!(AltitudeAmsl: PartialOrd<HeightAgl>);
    assert_not_impl!(AltitudeAmsl: PartialOrd<FlightLevel>);
    assert_not_impl!(HeightAgl: PartialOrd<FlightLevel>);

    // Kein Bezug lässt sich stillschweigend in einen anderen oder in eine
    // nackte Zahl umwandeln.
    assert_not_impl!(AltitudeAmsl: From<HeightAgl>);
    assert_not_impl!(AltitudeAmsl: From<FlightLevel>);
    assert_not_impl!(HeightAgl: From<AltitudeAmsl>);
    assert_not_impl!(FlightLevel: From<AltitudeAmsl>);
    assert_not_impl!(AltitudeAmsl: From<f64>);
    assert_not_impl!(f64: From<AltitudeAmsl>);
    assert_not_impl!(AltitudeAmsl: Add<f64>);
}

/// UNITS-001: Der Prüftrick selbst greift. `Distance + Distance` gibt es, also
/// darf die Gegenprobe über denselben Mechanismus nicht „fehlt“ melden.
#[test]
fn units_001_probe_detects_existing_impl() {
    fn implements_add<T: Add<Distance>>() {}
    implements_add::<Distance>();
    implements_add::<AltitudeAmsl>();
    implements_add::<HeightAgl>();
}

/// UNITS-001: Gleicher Bezug rechnet wie erwartet, das Ergebnis einer
/// Differenz ist eine Strecke ohne Bezug.
#[test]
fn units_001_same_reference_arithmetic() {
    let high = AltitudeAmsl::from_ft(4500.0).unwrap();
    let low = AltitudeAmsl::from_ft(2500.0).unwrap();
    assert_close((high - low).as_ft(), 2000.0, 1e-9);
    assert_close((low - high).as_ft(), -2000.0, 1e-9);
    assert_close(
        (low + Distance::from_ft(500.0).unwrap()).as_ft(),
        3000.0,
        1e-9,
    );
    assert_close(
        (low - Distance::from_ft(500.0).unwrap()).as_ft(),
        2000.0,
        1e-9,
    );
    assert!(low < high);

    let agl = HeightAgl::from_ft(1000.0).unwrap();
    assert_close((agl - HeightAgl::GROUND).as_ft(), 1000.0, 1e-9);
    assert_close(
        (agl + Distance::from_ft(500.0).unwrap()).as_ft(),
        1500.0,
        1e-9,
    );
    assert_close(
        (agl - Distance::from_ft(500.0).unwrap()).as_ft(),
        500.0,
        1e-9,
    );
}

/// UNITS-001: AGL und AMSL gehen nur über die Geländehöhe ineinander über.
#[test]
fn units_001_agl_needs_terrain_elevation() {
    let terrain = AltitudeAmsl::from_ft(1500.0).unwrap();
    let agl = HeightAgl::from_ft(1000.0).unwrap();
    let amsl = agl.to_amsl(terrain);
    assert_close(amsl.as_ft(), 2500.0, 1e-9);
    assert_close(amsl.to_agl(terrain).as_ft(), 1000.0, 1e-9);

    // Unter dem Gelände wird die Höhe über Grund negativ, nicht stillschweigend null.
    let below = AltitudeAmsl::from_ft(1200.0).unwrap();
    assert_close(below.to_agl(terrain).as_ft(), -300.0, 1e-9);
}

/// UNITS-001: Meter und Fuß gehen verlustfrei ineinander über.
#[test]
fn units_001_feet_and_meters() {
    let amsl = AltitudeAmsl::from_m(1000.0).unwrap();
    assert_relative(amsl.as_ft(), 3_280.839_895_013_123, 1e-12);
    assert_relative(amsl.as_m(), 1000.0, 1e-12);
    let agl = HeightAgl::from_m(304.8).unwrap();
    assert_relative(agl.as_ft(), 1000.0, 1e-12);
    assert_relative(agl.as_m(), 304.8, 1e-12);
}

/// UNITS-001: Nicht endliche Werte werden abgelehnt.
#[test]
fn units_001_rejects_non_finite() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            AltitudeAmsl::from_ft(bad),
            Err(UnitsError::NonFinite { .. })
        ));
        assert!(AltitudeAmsl::from_m(bad).is_err());
        assert!(HeightAgl::from_ft(bad).is_err());
        assert!(HeightAgl::from_m(bad).is_err());
        assert!(FlightLevel::from_pressure_altitude_ft(bad).is_err());
    }
}

/// UNITS-001: Die Anzeige nennt immer den Bezug.
#[test]
fn units_001_display_names_reference() {
    assert_eq!(
        AltitudeAmsl::from_ft(2500.0).unwrap().to_string(),
        "2500 ft AMSL"
    );
    assert_eq!(
        HeightAgl::from_ft(1000.0).unwrap().to_string(),
        "1000 ft AGL"
    );
    assert_eq!(FlightLevel::new(65).to_string(), "FL065");
    assert_eq!(FlightLevel::new(100).to_string(), "FL100");
}

// ---------------------------------------------------------------------------
// UNITS-002 Flugfläche umrechnen
// ---------------------------------------------------------------------------

/// UNITS-002: FL065 bei QNH 1013,25 hPa ergibt 6500 ft AMSL.
#[test]
fn units_002_fl065_at_standard_qnh_is_6500_ft() {
    let qnh = Qnh::from_hpa(1013.25).unwrap();
    assert_eq!(qnh, Qnh::STANDARD);
    let amsl = FlightLevel::new(65).to_amsl(qnh);
    assert_close(amsl.as_ft(), 6500.0, 1e-9);
    let back = amsl.to_flight_level(qnh);
    assert_close(back.level(), 65.0, 1e-9);
}

/// UNITS-002: Ohne QNH gibt es keinen Weg zwischen FL und AMSL.
#[test]
fn units_002_no_conversion_without_qnh() {
    assert_not_impl!(AltitudeAmsl: From<FlightLevel>);
    assert_not_impl!(FlightLevel: From<AltitudeAmsl>);
    assert_not_impl!(FlightLevel: Into<AltitudeAmsl>);
    assert_not_impl!(AltitudeAmsl: Into<FlightLevel>);
    assert_not_impl!(Qnh: Default);
}

/// UNITS-002: Tiefes QNH legt die Flugfläche tiefer, hohes QNH höher, mit
/// rund 27 ft je hPa in Meereshöhe.
#[test]
fn units_002_qnh_shifts_flight_level() {
    let fl = FlightLevel::new(65);
    let low = fl.to_amsl(Qnh::from_hpa(1003.25).unwrap());
    let high = fl.to_amsl(Qnh::from_hpa(1023.25).unwrap());
    assert!(low.as_ft() < 6500.0 && high.as_ft() > 6500.0);
    assert_close(low.as_ft(), 6500.0 - 274.0, 3.0);
    assert_close(high.as_ft(), 6500.0 + 272.0, 3.0);
}

/// UNITS-002: Vergleich mit der ICAO-Standardatmosphäre (Doc 7488): Die
/// Druckflächen 1000, 900 und 850 hPa liegen auf 111 m, 988 m und 1457 m.
#[test]
fn units_002_matches_icao_standard_atmosphere() {
    for (hpa, meters) in [(1000.0, 110.9), (900.0, 988.5), (850.0, 1457.3)] {
        let qnh = Qnh::from_hpa(hpa).unwrap();
        // Die Fläche FL000 liegt beim QNH `hpa` genau so weit unter dem Meer,
        // wie die Druckfläche `hpa` in der Standardatmosphäre über Null liegt.
        let amsl = FlightLevel::new(0).to_amsl(qnh);
        assert_close(amsl.as_m(), -meters, 0.5);
    }
}

/// UNITS-002: Hin und zurück ergibt für jedes zulässige QNH wieder dieselbe
/// Höhe.
#[test]
fn units_002_round_trip() {
    let mut rng = Lcg(2);
    for _ in 0..10_000 {
        let qnh = Qnh::from_hpa(rng.range(Qnh::MIN_HPA, Qnh::MAX_HPA)).unwrap();
        let amsl = AltitudeAmsl::from_ft(rng.range(-1500.0, 45_000.0)).unwrap();
        let back = amsl.to_flight_level(qnh).to_amsl(qnh);
        assert_close(back.as_ft(), amsl.as_ft(), 1e-6);
    }
}

/// UNITS-002: Das QNH wird auf Plausibilität geprüft; 29,92 ist kein hPa-Wert.
#[test]
fn units_002_qnh_is_validated() {
    assert!(matches!(
        Qnh::from_hpa(29.92),
        Err(UnitsError::OutOfRange { .. })
    ));
    assert!(Qnh::from_hpa(799.9).is_err());
    assert!(Qnh::from_hpa(1100.1).is_err());
    assert!(Qnh::from_hpa(f64::NAN).is_err());
    assert!(Qnh::from_inhg(f64::INFINITY).is_err());
    assert!(Qnh::from_hpa(800.0).is_ok());
    assert!(Qnh::from_hpa(1100.0).is_ok());

    let inhg = Qnh::from_inhg(29.92).unwrap();
    assert_close(inhg.as_hpa(), 1013.2, 0.1);
    assert_close(inhg.as_inhg(), 29.92, 1e-9);
    assert_eq!(Qnh::from_hpa(1013.0).unwrap().to_string(), "QNH 1013 hPa");
}

/// UNITS-002: Druckhöhen, die keine ganze Flugfläche sind, bleiben erhalten.
#[test]
fn units_002_pressure_altitude() {
    let fl = FlightLevel::from_pressure_altitude_ft(6540.0).unwrap();
    assert_close(fl.level(), 65.4, 1e-12);
    assert_close(fl.as_pressure_altitude_ft(), 6540.0, 1e-12);
    assert_eq!(fl.to_string(), "FL065");
    assert!(FlightLevel::new(65) < FlightLevel::new(75));
}

// ---------------------------------------------------------------------------
// UNITS-003 Kurs mit Bezug
// ---------------------------------------------------------------------------

/// UNITS-003: Rechtweisend und missweisend sind getrennte Typen ohne
/// gemeinsamen Vergleich und ohne stille Umwandlung.
#[test]
fn units_003_course_references_do_not_mix() {
    assert_not_impl!(TrueCourse: PartialEq<MagneticCourse>);
    assert_not_impl!(MagneticCourse: PartialEq<TrueCourse>);
    assert_not_impl!(TrueCourse: From<MagneticCourse>);
    assert_not_impl!(MagneticCourse: From<TrueCourse>);
    assert_not_impl!(TrueCourse: From<f64>);
    assert_not_impl!(MagneticCourse: From<f64>);
    assert_not_impl!(f64: From<TrueCourse>);
    assert_not_impl!(TrueCourse: Add<MagneticCourse>);
    assert_not_impl!(TrueCourse: Sub<MagneticCourse>);
    assert_not_impl!(TrueCourse: Add<f64>);
    assert_not_impl!(MagneticVariation: Default);
}

/// UNITS-003: Missweisung Ost wird von rechtweisend abgezogen, West addiert
/// („East is least, West is best“).
#[test]
fn units_003_variation_sign() {
    let rw = TrueCourse::from_degrees(90.0).unwrap();
    let east = MagneticVariation::from_degrees_east(4.0).unwrap();
    let west = MagneticVariation::from_degrees_west(4.0).unwrap();
    assert_close(rw.to_magnetic(east).as_degrees(), 86.0, 1e-12);
    assert_close(rw.to_magnetic(west).as_degrees(), 94.0, 1e-12);
    assert_close(west.as_degrees_east(), -4.0, 1e-12);

    let mw = MagneticCourse::from_degrees(86.0).unwrap();
    assert_close(mw.to_true(east).as_degrees(), 90.0, 1e-12);
    assert_close(
        rw.to_magnetic(MagneticVariation::ZERO).as_degrees(),
        90.0,
        1e-12,
    );
}

/// UNITS-003: Die Umrechnung läuft sauber über Nord.
#[test]
fn units_003_wraps_through_north() {
    let east = MagneticVariation::from_degrees_east(4.0).unwrap();
    let west = MagneticVariation::from_degrees_west(4.0).unwrap();
    let rw = TrueCourse::from_degrees(2.0).unwrap();
    assert_close(rw.to_magnetic(east).as_degrees(), 358.0, 1e-12);
    let mw = MagneticCourse::from_degrees(358.0).unwrap();
    assert_close(mw.to_true(east).as_degrees(), 2.0, 1e-12);
    let rw = TrueCourse::from_degrees(358.0).unwrap();
    assert_close(rw.to_magnetic(west).as_degrees(), 2.0, 1e-12);
}

/// UNITS-003: Hin und zurück ergibt wieder denselben Kurs, und jeder Wert
/// liegt in 0 bis unter 360.
#[test]
fn units_003_round_trip_and_range() {
    let mut rng = Lcg(3);
    for _ in 0..10_000 {
        let rw = TrueCourse::from_degrees(rng.range(-720.0, 720.0)).unwrap();
        let variation = MagneticVariation::from_degrees_east(rng.range(-180.0, 180.0)).unwrap();
        let mw = rw.to_magnetic(variation);
        let back = mw.to_true(variation);
        for value in [rw.as_degrees(), mw.as_degrees(), back.as_degrees()] {
            assert!((0.0..360.0).contains(&value), "{value}");
        }
        assert!(rw.turn_to(back).abs() < 1e-9);
    }
}

/// UNITS-003: Normalisierung, Gegenkurs und Drehrichtung.
#[test]
fn units_003_normalisation_reciprocal_turn() {
    assert_close(
        TrueCourse::from_degrees(-10.0).unwrap().as_degrees(),
        350.0,
        1e-12,
    );
    assert_close(
        TrueCourse::from_degrees(360.0).unwrap().as_degrees(),
        0.0,
        1e-12,
    );
    assert_close(
        TrueCourse::from_degrees(725.0).unwrap().as_degrees(),
        5.0,
        1e-12,
    );
    assert_close(
        TrueCourse::from_degrees(-1e-20).unwrap().as_degrees(),
        0.0,
        1e-12,
    );
    assert_close(
        MagneticCourse::from_degrees(-90.0).unwrap().as_degrees(),
        270.0,
        1e-12,
    );
    assert_eq!(TrueCourse::NORTH.as_degrees(), 0.0);

    let rw = TrueCourse::from_degrees(350.0).unwrap();
    assert_close(rw.reciprocal().as_degrees(), 170.0, 1e-12);
    assert_close(
        rw.turn_to(TrueCourse::from_degrees(10.0).unwrap()),
        20.0,
        1e-12,
    );
    assert_close(
        TrueCourse::from_degrees(10.0).unwrap().turn_to(rw),
        -20.0,
        1e-12,
    );
    assert_close(
        TrueCourse::NORTH.turn_to(TrueCourse::NORTH.reciprocal()),
        180.0,
        1e-12,
    );

    let mw = MagneticCourse::from_degrees(10.0).unwrap();
    assert_close(mw.reciprocal().as_degrees(), 190.0, 1e-12);
    assert_close(
        mw.turn_to(MagneticCourse::from_degrees(350.0).unwrap()),
        -20.0,
        1e-12,
    );
}

/// UNITS-003: Ungültige Eingaben werden abgelehnt, die Anzeige nennt den Bezug.
#[test]
fn units_003_validation_and_display() {
    assert!(TrueCourse::from_degrees(f64::NAN).is_err());
    assert!(MagneticCourse::from_degrees(f64::INFINITY).is_err());
    assert!(MagneticVariation::from_degrees_east(f64::NAN).is_err());
    assert!(MagneticVariation::from_degrees_west(f64::NAN).is_err());
    assert!(matches!(
        MagneticVariation::from_degrees_east(181.0),
        Err(UnitsError::OutOfRange { .. })
    ));

    assert_eq!(TrueCourse::from_degrees(45.0).unwrap().to_string(), "045°T");
    assert_eq!(
        TrueCourse::from_degrees(359.7).unwrap().to_string(),
        "000°T"
    );
    assert_eq!(
        MagneticCourse::from_degrees(271.4).unwrap().to_string(),
        "271°M"
    );
    assert_eq!(
        MagneticCourse::from_degrees(359.6).unwrap().to_string(),
        "000°M"
    );
    assert_eq!(
        MagneticVariation::from_degrees_east(4.25)
            .unwrap()
            .to_string(),
        "4.2°E"
    );
    assert_eq!(
        MagneticVariation::from_degrees_west(1.5)
            .unwrap()
            .to_string(),
        "1.5°W"
    );
}

// ---------------------------------------------------------------------------
// UNITS-004 Distanz und Geschwindigkeit
// ---------------------------------------------------------------------------

/// UNITS-004: Die Umrechnungsfaktoren sind die exakten Definitionen.
#[test]
fn units_004_exact_definitions() {
    assert_eq!(Distance::from_nm(1.0).unwrap().as_m(), 1852.0);
    assert_eq!(Distance::from_km(1.0).unwrap().as_m(), 1000.0);
    assert_eq!(Distance::from_ft(1.0).unwrap().as_m(), 0.3048);
    assert_relative(Distance::from_nm(1.0).unwrap().as_km(), 1.852, 1e-15);
    assert_relative(
        Distance::from_nm(1.0).unwrap().as_ft(),
        6_076.115_485_564_304,
        1e-15,
    );
    assert_relative(Speed::from_kt(1.0).unwrap().as_kmh(), 1.852, 1e-15);
    assert_relative(
        Speed::from_kt(1.0).unwrap().as_mps(),
        1852.0 / 3600.0,
        1e-15,
    );
    assert_relative(Speed::from_kmh(3.6).unwrap().as_mps(), 1.0, 1e-15);
    assert_relative(Speed::from_kmh(185.2).unwrap().as_kt(), 100.0, 1e-15);
}

/// UNITS-004: NM, km, m und ft gehen innerhalb 1e-9 relativ hin und zurück.
#[test]
fn units_004_distance_round_trips() {
    let mut rng = Lcg(4);
    for _ in 0..10_000 {
        let exponent = rng.range(-3.0, 5.0);
        let sign = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
        let value = sign * 10f64.powf(exponent);

        assert_relative(Distance::from_nm(value).unwrap().as_nm(), value, 1e-9);
        assert_relative(Distance::from_km(value).unwrap().as_km(), value, 1e-9);
        assert_relative(Distance::from_m(value).unwrap().as_m(), value, 1e-9);
        assert_relative(Distance::from_ft(value).unwrap().as_ft(), value, 1e-9);

        // Über eine andere Einheit und zurück.
        let km = Distance::from_nm(value).unwrap().as_km();
        assert_relative(Distance::from_km(km).unwrap().as_nm(), value, 1e-9);
        let ft = Distance::from_km(value).unwrap().as_ft();
        assert_relative(Distance::from_ft(ft).unwrap().as_km(), value, 1e-9);
    }
}

/// UNITS-004: kt, km/h und m/s gehen innerhalb 1e-9 relativ hin und zurück.
#[test]
fn units_004_speed_round_trips() {
    let mut rng = Lcg(5);
    for _ in 0..10_000 {
        let value = 10f64.powf(rng.range(-3.0, 4.0));

        assert_relative(Speed::from_kt(value).unwrap().as_kt(), value, 1e-9);
        assert_relative(Speed::from_kmh(value).unwrap().as_kmh(), value, 1e-9);
        assert_relative(Speed::from_mps(value).unwrap().as_mps(), value, 1e-9);

        let kmh = Speed::from_kt(value).unwrap().as_kmh();
        assert_relative(Speed::from_kmh(kmh).unwrap().as_kt(), value, 1e-9);
        let mps = Speed::from_kmh(value).unwrap().as_mps();
        assert_relative(Speed::from_mps(mps).unwrap().as_kmh(), value, 1e-9);
    }
}

/// UNITS-004: Rechnen mit Strecken.
#[test]
fn units_004_distance_arithmetic() {
    let a = Distance::from_nm(10.0).unwrap();
    let b = Distance::from_nm(4.0).unwrap();
    assert_relative((a + b).as_nm(), 14.0, 1e-12);
    assert_relative((a - b).as_nm(), 6.0, 1e-12);
    assert_relative((b - a).as_nm(), -6.0, 1e-12);
    assert_relative((-a).as_nm(), -10.0, 1e-12);
    assert_relative((b - a).abs().as_nm(), 6.0, 1e-12);
    assert_eq!(a.min(b), b);
    assert_eq!(a.max(b), a);
    assert_eq!(b.min(a), b);
    assert_eq!(b.max(a), a);
    assert!(b < a);
    assert_relative(a.scaled(0.5).unwrap().as_nm(), 5.0, 1e-12);
    assert!(a.scaled(f64::NAN).is_err());
    assert!(a.scaled(f64::MAX).is_err());
    assert_eq!(Distance::ZERO.as_m(), 0.0);
    assert_eq!(a.to_string(), "10.0 NM");
}

/// UNITS-004: Summen bleiben auch am Rand des Zahlenbereichs endlich.
#[test]
fn units_004_sums_stay_finite() {
    let huge = Distance::from_m(f64::MAX).unwrap();
    assert!((huge + huge).as_m().is_finite());
    assert!((-huge - huge).as_m().is_finite());
    let top = AltitudeAmsl::from_ft(f64::MAX).unwrap();
    assert!((top + huge).as_ft().is_finite());
    assert!(
        HeightAgl::from_ft(f64::MAX)
            .unwrap()
            .to_amsl(top)
            .as_ft()
            .is_finite()
    );
}

/// UNITS-004: Strecke, Geschwindigkeit und Zeit passen zusammen.
#[test]
fn units_004_speed_distance_time() {
    let speed = Speed::from_kt(120.0).unwrap();
    let distance = speed.distance_in(Duration::from_secs(1800));
    assert_relative(distance.as_nm(), 60.0, 1e-12);
    let time = speed.time_for(Distance::from_nm(60.0).unwrap()).unwrap();
    assert_close(time.as_secs_f64(), 1800.0, 1e-6);
    assert_eq!(speed.to_string(), "120 kt");
    assert!(Speed::from_kt(90.0).unwrap() < speed);

    assert_eq!(
        Speed::ZERO.time_for(Distance::from_nm(1.0).unwrap()),
        Err(UnitsError::NotMoving)
    );
    assert_eq!(
        Speed::from_kt(-5.0)
            .unwrap()
            .time_for(Distance::from_nm(1.0).unwrap()),
        Err(UnitsError::NotMoving)
    );
    assert!(matches!(
        speed.time_for(Distance::from_nm(-1.0).unwrap()),
        Err(UnitsError::OutOfRange { .. })
    ));
}

/// UNITS-004: Nicht endliche Werte werden abgelehnt.
#[test]
fn units_004_rejects_non_finite() {
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(Distance::from_m(bad).is_err());
        assert!(Distance::from_km(bad).is_err());
        assert!(Distance::from_nm(bad).is_err());
        assert!(Distance::from_ft(bad).is_err());
        assert!(Speed::from_mps(bad).is_err());
        assert!(Speed::from_kt(bad).is_err());
        assert!(Speed::from_kmh(bad).is_err());
    }
    // Überlauf bei der Umrechnung wird ebenfalls abgefangen.
    assert!(Distance::from_nm(f64::MAX).is_err());
    assert!(Speed::from_kmh(f64::MAX).is_err());
}

/// Fehlermeldungen sind lesbar und nennen die Größe.
#[test]
fn units_error_messages() {
    let non_finite = AltitudeAmsl::from_ft(f64::NAN).unwrap_err().to_string();
    assert!(non_finite.contains("Höhe AMSL"), "{non_finite}");
    let range = Qnh::from_hpa(29.92).unwrap_err().to_string();
    assert!(range.contains("QNH") && range.contains("29.92"), "{range}");
    assert!(
        UnitsError::NotMoving
            .to_string()
            .contains("Geschwindigkeit")
    );
    let _: &dyn std::error::Error = &UnitsError::NotMoving;
}

// ---------------------------------------------------------------------------
// UNITS-005 Masse, Hebelarm, Steigrate
// ---------------------------------------------------------------------------

/// UNITS-005: Die Umrechnungsfaktoren sind die exakten Definitionen: ein
/// Pfund sind 0,453 592 37 kg, ein Zoll 25,4 mm, und 1000 ft/min sind
/// 5,08 m/s.
#[test]
fn units_005_exact_definitions() {
    assert_eq!(Mass::from_lb(1.0).unwrap().as_kg(), 0.453_592_37);
    assert_relative(
        Mass::from_kg(1.0).unwrap().as_lb(),
        2.204_622_621_848_776,
        1e-15,
    );
    assert_eq!(Distance::from_in(1.0).unwrap().as_m(), 0.0254);
    assert_relative(Distance::from_in(1.0).unwrap().as_mm(), 25.4, 1e-15);
    assert_eq!(Distance::from_mm(1.0).unwrap().as_m(), 0.001);
    assert_relative(Distance::from_m(2.5).unwrap().as_mm(), 2500.0, 1e-15);
    assert_relative(Distance::from_ft(1.0).unwrap().as_in(), 12.0, 1e-15);
    assert_relative(
        Speed::from_ft_per_min(1000.0).unwrap().as_mps(),
        5.08,
        1e-15,
    );
    assert_relative(
        Speed::from_mps(5.08).unwrap().as_ft_per_min(),
        1000.0,
        1e-15,
    );
    // 600 ft/min bei 90 kt sind 400 ft je Seemeile.
    let rate = Speed::from_ft_per_min(600.0).unwrap();
    let forward = Speed::from_kt(90.0).unwrap();
    let per_nm = rate.as_ft_per_min() * 60.0 / forward.as_kt();
    assert_relative(per_nm, 400.0, 1e-12);
}

/// UNITS-005: kg und lb, mm, Zoll und m, ft/min und m/s gehen innerhalb
/// 1e-9 relativ hin und zurück.
#[test]
fn units_005_round_trips() {
    let mut rng = Lcg(6);
    for _ in 0..10_000 {
        let sign = if rng.unit() < 0.5 { -1.0 } else { 1.0 };
        let value = sign * 10f64.powf(rng.range(-3.0, 5.0));

        assert_relative(Mass::from_kg(value).unwrap().as_kg(), value, 1e-9);
        assert_relative(Mass::from_lb(value).unwrap().as_lb(), value, 1e-9);
        let lb = Mass::from_kg(value).unwrap().as_lb();
        assert_relative(Mass::from_lb(lb).unwrap().as_kg(), value, 1e-9);

        assert_relative(Distance::from_mm(value).unwrap().as_mm(), value, 1e-9);
        assert_relative(Distance::from_in(value).unwrap().as_in(), value, 1e-9);
        let inches = Distance::from_mm(value).unwrap().as_in();
        assert_relative(Distance::from_in(inches).unwrap().as_mm(), value, 1e-9);

        assert_relative(
            Speed::from_ft_per_min(value).unwrap().as_ft_per_min(),
            value,
            1e-9,
        );
        let mps = Speed::from_ft_per_min(value).unwrap().as_mps();
        assert_relative(Speed::from_mps(mps).unwrap().as_ft_per_min(), value, 1e-9);
    }
}

/// UNITS-005: Rechnen mit Massen; nicht endliche Werte werden abgelehnt,
/// und die Anzeige nennt die Einheit.
#[test]
fn units_005_mass_arithmetic_and_validation() {
    let empty = Mass::from_kg(750.0).unwrap();
    let load = Mass::from_kg(182.5).unwrap();
    assert_relative((empty + load).as_kg(), 932.5, 1e-12);
    assert_relative((empty - load).as_kg(), 567.5, 1e-12);
    // Der Abstand zu einer überschrittenen Höchstmasse ist negativ.
    assert_relative((load - empty).as_kg(), -567.5, 1e-12);
    assert!(load < empty);
    assert_eq!(Mass::ZERO.as_kg(), 0.0);
    assert_eq!(empty.to_string(), "750.0 kg");
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(matches!(
            Mass::from_kg(bad),
            Err(UnitsError::NonFinite { quantity: "Masse" })
        ));
        assert!(Mass::from_lb(bad).is_err());
        assert!(Distance::from_mm(bad).is_err());
        assert!(Distance::from_in(bad).is_err());
        assert!(Speed::from_ft_per_min(bad).is_err());
    }
    // Eine Summe, die überläuft, bleibt endlich.
    let huge = Mass::from_kg(f64::MAX).unwrap();
    assert!((huge + huge).as_kg().is_finite());
}
