import CoreLocation
import Foundation
import OFDCore
import QuartzCore

/// Reicht die Fixe des eingebauten Empfängers an den Kern weiter. Ob eine
/// Position noch gilt, entscheidet der Kern, nicht diese Klasse.
final class LocationSource: NSObject, CLLocationManagerDelegate {
    private let manager = CLLocationManager()
    /// Nimmt einen Fix entgegen.
    var onFix: ((Fix) -> Void)?
    /// Der Empfänger kann keine Position liefern; der Wert ist die Zeit auf
    /// der monotonen Uhr der App.
    var onUnavailable: ((Double) -> Void)?

    /// Mit dem Startargument `-ofdLogFixes YES` schreibt die App jeden Fix
    /// auf die Konsole, um am Gerät zu sehen, was der Empfänger liefert
    /// (`devicectl device process launch --console …`).
    private let logsFixes = UserDefaults.standard.bool(forKey: "ofdLogFixes")
    private var lastArrival: CFTimeInterval = 0
    #if DEBUG
    private let testAltitudeFt: Double? = UserDefaults.standard.object(forKey: "ofdTestAltitudeFt") as? Double
        ?? (UserDefaults.standard.string(forKey: "ofdTestAltitudeFt")).flatMap(Double.init)
    #endif

    func start() {
        manager.delegate = self
        manager.desiredAccuracy = kCLLocationAccuracyBestForNavigation
        manager.distanceFilter = kCLDistanceFilterNone
        // Zum Vergleichen am Gerät: `-ofdActivity navigation` nimmt die Art
        // „Navigation“ statt „Luftfahrt“.
        let navigation = UserDefaults.standard.string(forKey: "ofdActivity") == "navigation"
        manager.activityType = navigation ? .otherNavigation : .airborne
        manager.pausesLocationUpdatesAutomatically = false
        // Die Warnungen sollen auch bei gesperrtem Bildschirm laufen
        // (ALR-009). Das geht nur, wenn die App die Hintergrundortung
        // angemeldet hat; sonst bräche die Zeile die App ab.
        let modes = Bundle.main.object(forInfoDictionaryKey: "UIBackgroundModes") as? [String] ?? []
        if modes.contains("location") {
            manager.allowsBackgroundLocationUpdates = true
            // Der Pilot sieht in der Statusleiste, dass die Ortung läuft.
            manager.showsBackgroundLocationIndicator = true
        }
        manager.requestWhenInUseAuthorization()
        manager.startUpdatingLocation()
    }

    func locationManagerDidChangeAuthorization(_ manager: CLLocationManager) {
        switch manager.authorizationStatus {
        case .denied, .restricted:
            onUnavailable?(CACurrentMediaTime())
        case .authorizedAlways, .authorizedWhenInUse:
            manager.startUpdatingLocation()
        case .notDetermined:
            break
        @unknown default:
            break
        }
    }

    func locationManager(_ manager: CLLocationManager, didUpdateLocations locations: [CLLocation]) {
        let now = CACurrentMediaTime()
        for location in locations {
            // Eine negative Genauigkeit heißt: Der Fix ist ungültig.
            guard location.horizontalAccuracy >= 0 else { continue }
            // Der Empfänger liefert beim Start oft einen alten,
            // zwischengespeicherten Fix. Sein Alter geht in die Zeit ein;
            // der Kern erkennt ihn dann als veraltet.
            let age = max(0, Date().timeIntervalSince(location.timestamp))
            if logsFixes {
                print(String(
                    format: "FIX seit_letztem=%.2fs alter=%.2fs genauigkeit=%.0fm hoehe_genau=%.0fm speed=%.1f kurs=%.0f",
                    lastArrival == 0 ? 0 : now - lastArrival, age, location.horizontalAccuracy,
                    location.verticalAccuracy, location.speed, location.course
                ))
                lastArrival = now
            }
            var altitude = location.verticalAccuracy > 0 ? location.altitude : nil
            #if DEBUG
            // Nur beim Entwickeln: Der Simulator liefert keine Höhe. Mit
            // `-ofdTestAltitudeFt 2000` bekommt jeder Fix ohne Höhe diese,
            // damit sich Warnungen mit `simctl location` ausprobieren lassen.
            if altitude == nil, let feet = testAltitudeFt { altitude = feet * 0.3048 }
            #endif
            onFix?(Fix(
                lat: location.coordinate.latitude,
                lon: location.coordinate.longitude,
                gnssAltitudeM: altitude,
                // Kurs und Geschwindigkeit sind negativ, wenn der Empfänger
                // sie nicht kennt.
                trackTrueDeg: location.course >= 0 ? location.course : nil,
                groundSpeedMps: location.speed >= 0 ? location.speed : nil,
                horizontalAccuracyM: location.horizontalAccuracy,
                monotonicS: max(0, now - age)
            ))
        }
    }

    func locationManager(_ manager: CLLocationManager, didFailWithError error: Error) {
        // „Position gerade unbekannt“ ist kein Ausfall: Der Empfänger sucht
        // weiter, und der Kern meldet den Verlust nach seiner Frist selbst.
        if logsFixes { print("FEHLER \(error.localizedDescription)") }
        if let error = error as? CLError, error.code == .locationUnknown { return }
        onUnavailable?(CACurrentMediaTime())
    }
}
