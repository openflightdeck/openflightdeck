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

    func start() {
        manager.delegate = self
        manager.desiredAccuracy = kCLLocationAccuracyBestForNavigation
        manager.distanceFilter = kCLDistanceFilterNone
        manager.activityType = .airborne
        manager.pausesLocationUpdatesAutomatically = false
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
            onFix?(Fix(
                lat: location.coordinate.latitude,
                lon: location.coordinate.longitude,
                gnssAltitudeM: location.verticalAccuracy > 0 ? location.altitude : nil,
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
        if let error = error as? CLError, error.code == .locationUnknown { return }
        onUnavailable?(CACurrentMediaTime())
    }
}
