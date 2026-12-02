//! Nachweise für die Prüfungen beim Planen: die geplante Flughöhe gegen
//! Lufträume (PLN-005) und gegen das Gelände (PRF-003), mit erfundenen
//! Lufträumen und erfundenem Gelände.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::sync::Arc;

use common::{World, airspace, amsl, center, ctr, ll, meters, offset, square};
use ofd_alerts::{
    AltitudePlan, CORRIDOR_HALF_WIDTH_M, Ground, MAX_ALLOWANCE_M, PlannedFit, allowance_for_relief,
    planned_crossing, sample_corridor, terrain_clearance, terrain_range,
};
use ofd_geo::{LatLon, VerticalLimit, distance};
use ofd_navdata::{Airspace, AirspaceClass, AirspaceKind};
use ofd_units::{AltitudeAmsl, Distance, FlightLevel, HeightAgl, Qnh};

fn nm(value: f64) -> Distance {
    Distance::from_nm(value).unwrap()
}

/// Die Route der Tests: 100 km nach Osten durch die Mitte der Testwelt.
fn route() -> [LatLon; 2] {
    [
        offset(center(), -50_000.0, 0.0),
        offset(center(), 50_000.0, 0.0),
    ]
}

fn route_length() -> Distance {
    let [from, to] = route();
    distance(from, to).unwrap()
}

/// Flaches Gelände auf 300 ft.
fn flat(_: Distance, _: Distance) -> Ground {
    Ground::Between(amsl(300.0), amsl(300.0))
}

fn fit_of(
    zone: &Arc<Airspace>,
    plan: &AltitudePlan,
    qnh: Option<Qnh>,
    ground: &dyn Fn(Distance, Distance) -> Ground,
) -> PlannedFit {
    let world = World::new(vec![Arc::clone(zone)]);
    let crossings = world.along(&route());
    assert_eq!(crossings.len(), 1, "{}", zone.name);
    planned_crossing(&crossings[0], plan, qnh, ground).fit
}

fn below(fit: PlannedFit) -> f64 {
    match fit {
        PlannedFit::Below { by } => by.as_ft(),
        other => panic!("erwartet darunter, ist {other:?}"),
    }
}

fn above(fit: PlannedFit) -> f64 {
    match fit {
        PlannedFit::Above { by } => by.as_ft(),
        other => panic!("erwartet darüber, ist {other:?}"),
    }
}

/// PLN-005: Der flachste Steig- und Sinkflug begrenzt, wie tief das Flugzeug
/// an einer Stelle der Route sein kann.
#[test]
fn pln_005_lowest_possible_altitude_along_the_route() {
    let length = nm(60.0);
    let plan = AltitudePlan::new(amsl(4500.0), Some(amsl(500.0)), Some(amsl(1500.0)), length);
    let at = |miles: f64| plan.lowest_at(nm(miles)).as_ft();
    assert!((at(0.0) - 500.0).abs() < 1e-6);
    // 200 ft je Seemeile.
    assert!((at(5.0) - 1500.0).abs() < 1e-6);
    assert!((at(20.0) - 4500.0).abs() < 1e-6);
    assert!((at(30.0) - 4500.0).abs() < 1e-6);
    // Zum Ziel auf 1500 ft: 15 NM davor beginnt der flachste Sinkflug.
    assert!((at(45.0) - 4500.0).abs() < 1e-6);
    assert!((at(50.0) - 3500.0).abs() < 1e-6);
    assert!((at(60.0) - 1500.0).abs() < 1e-6);

    // Beginnt die Route nicht an einem Flugplatz, ist das Flugzeug dort
    // schon in Reiseflughöhe.
    let airborne = AltitudePlan::new(amsl(4500.0), None, None, length);
    assert!((airborne.lowest_at(nm(0.0)).as_ft() - 4500.0).abs() < 1e-6);
    assert!((airborne.lowest_at(nm(60.0)).as_ft() - 4500.0).abs() < 1e-6);
    assert_eq!(airborne.cruise(), amsl(4500.0));
}

/// ACFT-002: Der geplante Steig- und Sinkflug aus dem Flugzeugprofil macht
/// den Bereich nie kleiner. Steigt das Flugzeug flacher als 200 ft je
/// Seemeile, gilt sein Verlauf; steigt es steiler, bleibt es bei 200.
#[test]
fn acft_002_planned_gradients_only_widen_the_range() {
    let length = nm(60.0);
    let plan = AltitudePlan::new(amsl(4500.0), Some(amsl(500.0)), Some(amsl(1500.0)), length);
    // Ein schwacher Steiger: 300 ft/min bei 120 kt über Grund sind 150 ft
    // je Seemeile. Nach 20 NM ist er erst auf 3500 ft statt in 4500 ft.
    let slow_climber = plan.with_planned_gradients(Some(150.0), Some(120.0));
    let at = |miles: f64| slow_climber.lowest_at(nm(miles)).as_ft();
    assert!((at(0.0) - 500.0).abs() < 1e-6);
    assert!((at(5.0) - 1250.0).abs() < 1e-6);
    assert!((at(20.0) - 3500.0).abs() < 1e-6);
    assert!((at(30.0) - 4500.0).abs() < 1e-6);
    // Sinkflug mit 120 ft je Seemeile: 3000 ft brauchen 25 NM.
    assert!((at(40.0) - 3900.0).abs() < 1e-6);
    assert!((at(60.0) - 1500.0).abs() < 1e-6);

    // Ein guter Steiger (600 ft je Seemeile) macht den Bereich nicht
    // kleiner: Es bleibt bei 200 ft je Seemeile.
    let strong = plan.with_planned_gradients(Some(600.0), Some(450.0));
    assert_eq!(strong, plan);
    // Unbrauchbare Angaben zählen nicht.
    for bad in [0.0, -50.0, f64::NAN, f64::INFINITY] {
        assert_eq!(plan.with_planned_gradients(Some(bad), Some(bad)), plan);
    }
    assert_eq!(plan.with_planned_gradients(None, None), plan);

    // Die Folge für einen Luftraum: Eine Kontrollzone bis 2500 ft, deren
    // Rand 12 NM hinter dem Startplatz beginnt. Mit 200 ft je Seemeile ist
    // das Flugzeug dort mindestens in 2900 ft und darüber; der schwache
    // Steiger ist erst in 2300 ft und kann sie treffen.
    let [departure, _] = route();
    let length = route_length();
    let middle = offset(departure, 16.0 * 1852.0, 0.0);
    let zone = ctr("NAH", square(middle, 4.0 * 1852.0));
    let base = AltitudePlan::new(amsl(4500.0), Some(amsl(500.0)), None, length);
    assert!(matches!(
        fit_of(&zone, &base, None, &flat),
        PlannedFit::Above { .. }
    ));
    assert_eq!(
        fit_of(
            &zone,
            &base.with_planned_gradients(Some(150.0), None),
            None,
            &flat
        ),
        PlannedFit::ClimbOrDescent
    );
}

/// PLN-005: In Reiseflughöhe durchflogen, darüber oder darunter, mit dem
/// Abstand. Der Rand zählt zum Luftraum.
#[test]
fn pln_005_cruise_altitude_against_fixed_limits() {
    let tma = airspace(
        "CHARLIE",
        AirspaceKind::Tma,
        AirspaceClass::C,
        square(center(), 8000.0),
        VerticalLimit::Amsl(amsl(2500.0)),
        VerticalLimit::Amsl(amsl(4500.0)),
    );
    // Ohne Flugplatz am Anfang und Ende: nur die Reiseflughöhe zählt.
    let plan = |feet: f64| AltitudePlan::new(amsl(feet), None, None, route_length());
    for feet in [2500.0, 3000.0, 4500.0] {
        assert_eq!(
            fit_of(&tma, &plan(feet), None, &flat),
            PlannedFit::Cruise,
            "{feet}"
        );
    }
    assert!((below(fit_of(&tma, &plan(2400.0), None, &flat)) - 100.0).abs() < 1e-6);
    assert!((below(fit_of(&tma, &plan(1000.0), None, &flat)) - 1500.0).abs() < 1e-6);
    assert!((above(fit_of(&tma, &plan(5500.0), None, &flat)) - 1000.0).abs() < 1e-6);
    assert!(PlannedFit::Cruise.affected());
    assert!(!fit_of(&tma, &plan(5500.0), None, &flat).affected());
}

/// PLN-005: Über einer Kontrollzone am Zielplatz liegt die Reiseflughöhe
/// darüber; der Sinkflug führt aber hindurch, also bleibt sie stehen.
#[test]
fn pln_005_climb_and_descent_keep_low_airspace_possible() {
    // Kontrollzone am Ende der Route, GND bis 2500 ft.
    let [_, destination] = route();
    let zone = ctr("ZIEL", square(destination, 6000.0));
    // Kontrollzone in der Mitte der Route, weit weg von Start und Ziel.
    let middle = ctr("MITTE", square(center(), 6000.0));
    let length = route_length();

    let landing = AltitudePlan::new(amsl(4500.0), Some(amsl(300.0)), Some(amsl(300.0)), length);
    assert_eq!(
        fit_of(&zone, &landing, None, &flat),
        PlannedFit::ClimbOrDescent
    );
    assert!(fit_of(&zone, &landing, None, &flat).affected());
    // 27 NM von Start und Ziel ist das Flugzeug sicher in 4500 ft: darüber.
    assert!((above(fit_of(&middle, &landing, None, &flat)) - 2000.0).abs() < 1e-6);

    // Endet die Route an einem Punkt in der Luft, zählt nur die
    // Reiseflughöhe.
    let overflight = AltitudePlan::new(amsl(4500.0), Some(amsl(300.0)), None, length);
    assert!((above(fit_of(&zone, &overflight, None, &flat)) - 2000.0).abs() < 1e-6);

    // Wer in 2000 ft ankommt, fliegt in Reiseflughöhe ein.
    let low = AltitudePlan::new(amsl(2000.0), Some(amsl(300.0)), Some(amsl(300.0)), length);
    assert_eq!(fit_of(&zone, &low, None, &flat), PlannedFit::Cruise);
}

/// FLT-006: Zu einer Zwischenlandung sinkt der Flug und steigt von dort
/// wieder. Um sie gilt dasselbe wie um Start und Ziel: Der flachste Sink-
/// und Steigflug begrenzen, wie tief das Flugzeug sein kann.
#[test]
fn flt_006_lowest_possible_altitude_around_a_stop() {
    let length = nm(120.0);
    let plan = AltitudePlan::new(amsl(4500.0), Some(amsl(500.0)), Some(amsl(500.0)), length)
        .with_stops(vec![(nm(60.0), amsl(1500.0))]);
    let at = |miles: f64| plan.lowest_at(nm(miles)).as_ft();
    assert!((at(0.0) - 500.0).abs() < 1e-6);
    assert!((at(30.0) - 4500.0).abs() < 1e-6);
    // 15 NM vor der Landung auf 1500 ft beginnt der flachste Sinkflug.
    assert!((at(45.0) - 4500.0).abs() < 1e-6);
    assert!((at(50.0) - 3500.0).abs() < 1e-6);
    assert!((at(60.0) - 1500.0).abs() < 1e-6);
    // Danach der flachste Steigflug.
    assert!((at(65.0) - 2500.0).abs() < 1e-6);
    assert!((at(75.0) - 4500.0).abs() < 1e-6);
    assert!((at(120.0) - 500.0).abs() < 1e-6);
    // Ein Abschnitt, in dem die Zwischenlandung liegt, reicht bis auf ihre
    // Platzhöhe, auch wenn seine Enden höher liegen.
    let between = |from: f64, to: f64| plan.lowest_between(nm(from), nm(to)).as_ft();
    assert!((between(50.0, 70.0) - 1500.0).abs() < 1e-6);
    assert!((between(20.0, 40.0) - 4500.0).abs() < 1e-6);
    assert!((between(50.0, 55.0) - 2500.0).abs() < 1e-6);
    // Der geplante, flachere Verlauf gilt auch um die Zwischenlandung.
    let slow = plan.with_planned_gradients(Some(100.0), Some(150.0));
    assert!((slow.lowest_at(nm(50.0)).as_ft() - 3000.0).abs() < 1e-6);
    assert!((slow.lowest_at(nm(70.0)).as_ft() - 2500.0).abs() < 1e-6);
    // Ohne Zwischenlandung liegt die tiefste Höhe eines Abschnitts an
    // einem seiner Enden.
    let direct = AltitudePlan::new(amsl(4500.0), Some(amsl(500.0)), Some(amsl(500.0)), length);
    assert!((direct.lowest_between(nm(50.0), nm(70.0)).as_ft() - 4500.0).abs() < 1e-6);
    assert!((direct.lowest_between(nm(0.0), nm(70.0)).as_ft() - 500.0).abs() < 1e-6);
}

/// FLT-006: Eine Kontrollzone um den Platz der Zwischenlandung, GND bis
/// 2500 ft. Ohne Zwischenlandung liegt die Reiseflughöhe darüber; mit ihr
/// führen Sink- und Steigflug hindurch. Das gilt auch, wenn die Zone so
/// groß ist, dass der Flug an ihren Rändern noch in Reiseflughöhe ist.
#[test]
fn flt_006_airspace_around_a_stop_stays_possible() {
    let length = route_length();
    let half = Distance::from_m(length.as_m() / 2.0).unwrap();
    let small = ctr("ZWISCHEN", square(center(), 6000.0));
    // 40 km breit: Die Ränder liegen je 20 km (10,8 NM) vom Platz, dort
    // ist der Flug mit 200 ft je Seemeile schon über 2500 ft.
    let wide = ctr("WEIT", square(center(), 20_000.0));
    let through = AltitudePlan::new(amsl(4500.0), Some(amsl(300.0)), Some(amsl(300.0)), length);
    let landing = through.with_stops(vec![(half, amsl(300.0))]);
    for zone in [&small, &wide] {
        assert!(matches!(
            fit_of(zone, &through, None, &flat),
            PlannedFit::Above { .. }
        ));
        assert_eq!(
            fit_of(zone, &landing, None, &flat),
            PlannedFit::ClimbOrDescent,
            "{}",
            zone.name
        );
    }
}

/// PLN-005: Flugflächen brauchen das QNH. Ohne QNH entscheidet der Planer
/// nur, was bei jedem QNH zwischen 950 und 1050 hPa gilt.
#[test]
fn pln_005_flight_levels_without_qnh() {
    let upper = airspace(
        "FL65",
        AirspaceKind::Tma,
        AirspaceClass::C,
        square(center(), 8000.0),
        VerticalLimit::FlightLevel(FlightLevel::new(65)),
        VerticalLimit::FlightLevel(FlightLevel::new(100)),
    );
    let plan = |feet: f64| AltitudePlan::new(amsl(feet), None, None, route_length());
    let standard = Some(Qnh::STANDARD);
    assert!((below(fit_of(&upper, &plan(6000.0), standard, &flat)) - 500.0).abs() < 1e-6);
    assert_eq!(
        fit_of(&upper, &plan(7000.0), standard, &flat),
        PlannedFit::Cruise
    );
    // Bei tiefem Druck liegt FL65 tiefer.
    let low = Some(Qnh::from_hpa(983.0).unwrap());
    assert_eq!(
        fit_of(&upper, &plan(6000.0), low, &flat),
        PlannedFit::Cruise
    );

    // Ohne QNH: 6000 ft lassen sich nicht entscheiden, 3000 ft und 8000 ft
    // schon.
    assert_eq!(
        fit_of(&upper, &plan(6000.0), None, &flat),
        PlannedFit::Uncertain
    );
    assert!(fit_of(&upper, &plan(6000.0), None, &flat).affected());
    assert!(below(fit_of(&upper, &plan(3000.0), None, &flat)) > 1500.0);
    assert_eq!(
        fit_of(&upper, &plan(8000.0), None, &flat),
        PlannedFit::Cruise
    );

    let world = World::new(vec![upper]);
    let crossing = &world.along(&route())[0];
    let result = planned_crossing(crossing, &plan(6000.0), None, &flat);
    assert!(result.uncertain.qnh);
    let result = planned_crossing(crossing, &plan(6000.0), standard, &flat);
    assert!(!result.uncertain.any());
}

/// PLN-005: Grenzen über Grund folgen dem Gelände unter dem Abschnitt. Wo
/// das Gelände die Antwort offen lässt oder fehlt, bleibt der Luftraum
/// möglich.
#[test]
fn pln_005_limits_above_ground() {
    let rmz = airspace(
        "RMZ",
        AirspaceKind::Rmz,
        AirspaceClass::G,
        square(center(), 6000.0),
        VerticalLimit::Ground,
        VerticalLimit::Agl(HeightAgl::from_ft(1000.0).unwrap()),
    );
    let plan = |feet: f64| AltitudePlan::new(amsl(feet), None, None, route_length());
    // Hügel zwischen 300 und 800 ft: Obergrenze zwischen 1300 und 1800 ft.
    let hills = |_: Distance, _: Distance| Ground::Between(amsl(300.0), amsl(800.0));
    assert_eq!(
        fit_of(&rmz, &plan(1200.0), None, &hills),
        PlannedFit::Cruise
    );
    assert_eq!(
        fit_of(&rmz, &plan(1500.0), None, &hills),
        PlannedFit::Uncertain
    );
    assert!((above(fit_of(&rmz, &plan(2000.0), None, &hills)) - 200.0).abs() < 1e-6);

    let unknown = |_: Distance, _: Distance| Ground::Unknown;
    assert_eq!(
        fit_of(&rmz, &plan(900.0), None, &unknown),
        PlannedFit::Cruise
    );
    assert_eq!(
        fit_of(&rmz, &plan(5000.0), None, &unknown),
        PlannedFit::Uncertain
    );
    let world = World::new(vec![rmz]);
    let result = planned_crossing(&world.along(&route())[0], &plan(5000.0), None, &unknown);
    assert!(result.uncertain.terrain);
}

/// Ein Berg der Höhe `summit_ft` bei `peak`, der nach allen Seiten mit
/// `slope_ft_per_m` abfällt, auf einer Ebene von 1000 ft.
fn mountain(
    peak: LatLon,
    summit_ft: f64,
    slope_ft_per_m: f64,
) -> impl Fn(LatLon) -> Option<AltitudeAmsl> {
    move |position: LatLon| {
        let away = distance(peak, position).unwrap().as_m();
        Some(amsl((summit_ft - away * slope_ft_per_m).max(1000.0)))
    }
}

/// PRF-003: Das höchste Gelände im Streifen zählt, nicht das unter der
/// Linie: Ein Gipfel 400 m neben der Route wird gefunden, einer 700 m
/// daneben nicht.
#[test]
fn prf_003_terrain_is_taken_from_a_strip_around_the_route() {
    let line = route();
    let beside = |north: f64| mountain(offset(center(), 0.0, north), 6000.0, 20.0);

    let samples = sample_corridor(&line, &beside(400.0)).unwrap();
    // Stützstellen alle 100 m, die erste und die letzte an den Wegpunkten.
    assert!((samples[0].distance.as_m()).abs() < 1e-6);
    assert!((samples.last().unwrap().distance.as_m() - route_length().as_m()).abs() < 0.01);
    assert!((1000..=1002).contains(&samples.len()), "{}", samples.len());
    assert!(samples.windows(2).all(|pair| {
        let gap = (pair[1].distance - pair[0].distance).as_m();
        gap > 0.0 && gap <= 100.01
    }));
    let top = samples
        .iter()
        .filter_map(|sample| sample.highest)
        .map(AltitudeAmsl::as_ft)
        .fold(0.0, f64::max);
    // Der Gipfel selbst liegt zwischen zwei Stützstellen; gefunden wird die
    // Flanke höchstens 71 m daneben.
    assert!(
        (4500.0..=6000.0).contains(&top),
        "höchstes Gelände {top} ft"
    );

    let samples = sample_corridor(&line, &beside(CORRIDOR_HALF_WIDTH_M + 200.0)).unwrap();
    let top = samples
        .iter()
        .filter_map(|sample| sample.highest)
        .map(AltitudeAmsl::as_ft)
        .fold(0.0, f64::max);
    // 200 m außerhalb des Streifens: Nur der Fuß des Bergs reicht hinein.
    assert!(
        top <= 6000.0 - 200.0 * 20.0 + 1.0,
        "höchstes Gelände {top} ft"
    );

    assert!(sample_corridor(&line[..1], &beside(0.0)).is_err());
}

/// PRF-003: Der Zuschlag für zu niedrige Gipfel im Höhenmodell wächst mit
/// dem Höhenunterschied in der Umgebung und ist im Flachland null.
#[test]
fn prf_003_allowance_follows_the_relief() {
    assert!(allowance_for_relief(meters(0.0)).as_m().abs() < 1e-9);
    assert!((allowance_for_relief(meters(100.0)).as_m() - 30.0).abs() < 1e-9);
    assert!((allowance_for_relief(meters(500.0)).as_m() - 150.0).abs() < 1e-9);
    assert!((allowance_for_relief(meters(700.0)).as_m() - MAX_ALLOWANCE_M).abs() < 1e-9);
    assert!((MAX_ALLOWANCE_M - 200.0).abs() < 1e-9);
    assert!((allowance_for_relief(meters(2000.0)).as_m() - MAX_ALLOWANCE_M).abs() < 1e-9);
    assert!(allowance_for_relief(meters(-50.0)).as_m().abs() < 1e-9);

    let line = route();
    // Flachland: kein Zuschlag.
    let plain = |_: LatLon| Some(amsl(300.0));
    let samples = sample_corridor(&line, &plain).unwrap();
    assert!(samples.iter().all(|sample| sample.allowance.as_m() == 0.0));
    assert!(
        samples
            .iter()
            .all(|sample| sample.safe_height() == Some(amsl(300.0)))
    );

    // Schroffer Gipfel auf der Route: 20 ft je Meter sind steiler als jede
    // Wand, der Zuschlag erreicht den Höchstwert.
    let peak = mountain(center(), 9000.0, 20.0);
    let samples = sample_corridor(&line, &peak).unwrap();
    let at_peak = samples
        .iter()
        .max_by(|a, b| {
            a.highest
                .unwrap()
                .as_ft()
                .total_cmp(&b.highest.unwrap().as_ft())
        })
        .unwrap();
    assert!((at_peak.allowance.as_m() - MAX_ALLOWANCE_M).abs() < 1e-9);
    // Der erfundene Berg ist eine Spitze; die nächste Stützstelle liegt
    // bis zu 71 m daneben und damit bis zu 1420 ft tiefer. Echtes Gelände
    // kommt in Zellen von 90 m, in denen die höchste Höhe überall gilt.
    let found = at_peak.highest.unwrap();
    assert!((7500.0..=9000.0).contains(&found.as_ft()), "{found}");
    assert!(
        (at_peak.safe_height().unwrap().as_m() - (found.as_m() + MAX_ALLOWANCE_M)).abs() < 1e-6
    );
    // Zehn Kilometer weiter ist es wieder flach.
    let far = samples
        .iter()
        .find(|sample| sample.distance.as_m() > 60_000.0)
        .unwrap();
    assert!(far.allowance.as_m() == 0.0);

    // Sanfter Hügel: 300 ft Höhenunterschied auf einem Kilometer geben
    // rund 27 m Zuschlag.
    let hill = mountain(center(), 1300.0, 0.3);
    let samples = sample_corridor(&line, &hill).unwrap();
    let most = samples
        .iter()
        .map(|sample| sample.allowance.as_m())
        .fold(0.0, f64::max);
    assert!((15.0..=30.0).contains(&most), "Zuschlag {most} m");
}

/// PRF-003: Der geringste Abstand der Flughöhe zum Gelände samt Zuschlag,
/// mit Ort; unter 500 ft gibt es einen Hinweis.
#[test]
fn prf_003_lowest_clearance_with_its_place() {
    let line = route();
    // Sanfter Berg 20 km östlich der Mitte: Gipfel 3000 ft, 0,1 ft je Meter.
    let summit = offset(center(), 20_000.0, 0.0);
    let terrain = mountain(summit, 3000.0, 0.1);
    let samples = sample_corridor(&line, &terrain).unwrap();

    let high = terrain_clearance(&samples, amsl(5000.0)).unwrap();
    assert!(!high.below_minimum);
    // Die nächste Stützstelle liegt höchstens 71 m neben dem Gipfel, also
    // höchstens 7 ft tiefer.
    let found = high.highest.highest.unwrap().as_ft();
    assert!((2993.0..=3000.0).contains(&found), "{found}");
    assert!(distance(high.at.position, summit).unwrap().as_m() < 60.0);
    // Zuschlag am Gipfel: 0,3 × (0,1 ft/m × 707 m bis zur Ecke des Fensters).
    let allowance = high.at.allowance.as_ft();
    assert!(
        (15.0..=25.0).contains(&allowance),
        "Zuschlag {allowance} ft"
    );
    assert!((high.clearance.as_ft() - (5000.0 - found - allowance)).abs() < 1.0);
    assert!(high.without_data.as_m() == 0.0);

    let low = terrain_clearance(&samples, amsl(3400.0)).unwrap();
    assert!(low.below_minimum);
    assert!((low.clearance.as_ft() - (3400.0 - found - allowance)).abs() < 1.0);
    let into = terrain_clearance(&samples, amsl(2500.0)).unwrap();
    assert!(into.clearance.as_ft() < -500.0);
    assert!(into.below_minimum);

    // Für Grenzen über Grund: tiefstes und höchstes Gelände eines Abschnitts.
    let whole = terrain_range(&samples, meters(0.0), route_length());
    match whole {
        Ground::Between(lowest, highest) => {
            assert!((lowest.as_ft() - 1000.0).abs() < 1.0);
            assert!((highest.as_ft() - found).abs() < 1e-6);
        }
        other => panic!("{other:?}"),
    }
    let plain = terrain_range(&samples, meters(1000.0), meters(1050.0));
    assert_eq!(plain, Ground::Between(amsl(1000.0), amsl(1000.0)));
}

/// PRF-003: Wo Geländedaten fehlen, wird nichts behauptet: Die Strecke ohne
/// Daten wird genannt, und ganz ohne Daten gibt es keinen Abstand.
#[test]
fn prf_003_missing_terrain_is_reported() {
    let line = route();
    // Daten nur westlich von 13° Ost.
    let half = |position: LatLon| (position.lon() < 13.0).then(|| amsl(500.0));
    let samples = sample_corridor(&line, &half).unwrap();
    let result = terrain_clearance(&samples, amsl(2000.0)).unwrap();
    assert!((result.clearance.as_ft() - 1500.0).abs() < 1.0);
    let missing = result.without_data.as_m();
    assert!(
        (49_800.0..=50_200.0).contains(&missing),
        "ohne Daten {missing} m"
    );
    assert_eq!(
        terrain_range(&samples, meters(60_000.0), meters(70_000.0)),
        Ground::Unknown
    );
    assert_eq!(
        terrain_range(&samples, meters(10_000.0), meters(20_000.0)),
        Ground::Between(amsl(500.0), amsl(500.0))
    );

    let nothing = |_: LatLon| None;
    let samples = sample_corridor(&line, &nothing).unwrap();
    assert!(terrain_clearance(&samples, amsl(2000.0)).is_none());
    assert_eq!(
        terrain_range(&samples, meters(0.0), meters(1000.0)),
        Ground::Unknown
    );
    let _ = ll(0.0, 0.0);
}
