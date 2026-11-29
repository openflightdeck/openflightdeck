import MapLibre
import OFDCore
import SwiftUI

/// Die Karte: MapLibre mit dem Stil aus dem Kern. Kacheln liest MapLibre
/// direkt aus den Paketen; von hier kommen nur Kamera, Flugzeugsymbol und
/// die Gesten.
struct MapView: UIViewRepresentable {
    let model: AppModel
    /// Fassung des Stils; ändert sie sich, lädt die Karte ihn neu.
    let styleVersion: Int

    func makeCoordinator() -> Coordinator { Coordinator(model: model) }

    func makeUIView(context: Context) -> MLNMapView {
        let mapView = MLNMapView(frame: .zero, styleURL: model.writeStyle())
        mapView.delegate = context.coordinator
        // Deutschland im Überblick, bis die erste Position da ist.
        mapView.setCenter(CLLocationCoordinate2D(latitude: 51.2, longitude: 10.4), zoomLevel: 5.6, animated: false)
        mapView.minimumZoomLevel = 4.5
        mapView.maximumZoomLevel = 15
        // Die Ausrichtung bestimmt der Kern (Kurs oben oder Norden oben),
        // nicht eine Drehgeste.
        mapView.allowsRotating = false
        mapView.allowsTilting = false
        // Quellen und Stand der Daten zeigt die App selbst, dauerhaft und
        // vollständig; das Logo der Bibliothek ist keine Pflicht.
        mapView.logoView.isHidden = true
        mapView.attributionButton.isHidden = true
        mapView.compassView.compassVisibility = .hidden
        mapView.automaticallyAdjustsContentInset = false

        let tap = UITapGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.tapped(_:)))
        // Ein Doppeltipp vergrößert die Karte und ist kein „Was ist hier“.
        for recognizer in mapView.gestureRecognizers ?? [] {
            if let double = recognizer as? UITapGestureRecognizer, double.numberOfTapsRequired == 2 {
                tap.require(toFail: double)
            }
        }
        mapView.addGestureRecognizer(tap)

        context.coordinator.mapView = mapView
        context.coordinator.styleVersion = styleVersion
        model.onFrame = { [weak coordinator = context.coordinator] frame in
            coordinator?.apply(frame)
        }
        return mapView
    }

    func updateUIView(_ mapView: MLNMapView, context: Context) {
        guard context.coordinator.styleVersion != styleVersion else { return }
        context.coordinator.styleVersion = styleVersion
        context.coordinator.overlay = nil
        if let url = model.writeStyle() {
            mapView.styleURL = url
        }
    }

    @MainActor
    final class Coordinator: NSObject, @preconcurrency MLNMapViewDelegate {
        let model: AppModel
        weak var mapView: MLNMapView?
        var styleVersion = 0
        var overlay: MLNShapeSource?
        private var lastOverlay = ""
        private var night = false
        /// Ob die Karte nach dem ersten Fix schon einmal auf einen
        /// Flugmaßstab gezoomt hat.
        private var zoomedToOwnship = false

        init(model: AppModel) { self.model = model }

        func mapView(_ mapView: MLNMapView, didFinishLoading style: MLNStyle) {
            for (name, image) in MapIcons.images(night: model.hud.night) {
                style.setImage(image, forName: name)
            }
            overlay = style.source(withIdentifier: "overlay") as? MLNShapeSource
            lastOverlay = ""
        }

        func mapView(_ mapView: MLNMapView, regionWillChangeWith reason: MLNCameraChangeReason, animated: Bool) {
            // Schiebt der Pilot die Karte, folgt sie nicht mehr der Position,
            // bis er sie wieder zentriert.
            if reason.contains(.gesturePan) {
                model.setFollow(false)
            }
        }

        @objc func tapped(_ recognizer: UITapGestureRecognizer) {
            guard let mapView, recognizer.state == .ended else { return }
            let point = recognizer.location(in: mapView)
            let coordinate = mapView.convert(point, toCoordinateFrom: mapView)
            // Ein Flugplatz gilt als angetippt, wenn er unter der Fläche
            // eines Fingers liegt: 7,5 mm um den Punkt.
            let radius = mapView.metersPerPoint(atLatitude: coordinate.latitude) * Double(Design.touch) / 2
            model.inspect(latitude: coordinate.latitude, longitude: coordinate.longitude, radiusM: radius)
        }

        /// Übernimmt den Stand eines Takts: Flugzeugsymbol, Marke und Kamera.
        func apply(_ frame: Frame) {
            guard let mapView else { return }
            if frame.overlayGeojson != lastOverlay, let overlay,
               let data = frame.overlayGeojson.data(using: .utf8),
               let shape = try? MLNShape(data: data, encoding: String.Encoding.utf8.rawValue) {
                overlay.shape = shape
                lastOverlay = frame.overlayGeojson
            }

            // Bei Kurs oben sitzt das Flugzeug im unteren Drittel: Was vor
            // ihm liegt, ist wichtiger als was hinter ihm liegt.
            let ahead = frame.trackUp && frame.follow ? mapView.bounds.height * 0.3 : 0
            if abs(mapView.contentInset.top - ahead) > 1 {
                mapView.setContentInset(UIEdgeInsets(top: ahead, left: 0, bottom: 0, right: 0), animated: false, completionHandler: nil)
            }

            let camera = mapView.camera
            var changed = false
            if abs(camera.heading - frame.mapBearingTrueDeg) > 0.05 {
                camera.heading = frame.mapBearingTrueDeg
                changed = true
            }
            if frame.follow, let ownship = frame.ownship {
                camera.centerCoordinate = CLLocationCoordinate2D(latitude: ownship.lat, longitude: ownship.lon)
                changed = true
                if !zoomedToOwnship {
                    // Beim ersten Fix von der Übersicht auf einen Maßstab, in
                    // dem man fliegt; danach bestimmt der Pilot den Maßstab.
                    zoomedToOwnship = true
                    mapView.setCenter(camera.centerCoordinate, zoomLevel: 10, direction: frame.mapBearingTrueDeg, animated: false)
                    return
                }
            }
            if changed {
                mapView.setCamera(camera, animated: false)
            }
        }
    }
}
