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

        // Lange drücken auf die Route und ziehen: das Gummiband (PLN-003).
        let press = UILongPressGestureRecognizer(target: context.coordinator, action: #selector(Coordinator.pressed(_:)))
        press.minimumPressDuration = 0.3
        press.delegate = context.coordinator
        mapView.addGestureRecognizer(press)

        context.coordinator.mapView = mapView
        context.coordinator.styleVersion = styleVersion
        model.onFrame = { [weak coordinator = context.coordinator] frame in
            coordinator?.apply(frame)
        }
        model.mapCenter = { [weak mapView] in
            let center = mapView?.centerCoordinate ?? CLLocationCoordinate2D(latitude: 51.2, longitude: 10.4)
            return (center.latitude, center.longitude)
        }
        model.onShowRoute = { [weak coordinator = context.coordinator] waypoints, gliding in
            coordinator?.show(waypoints, gliding: gliding)
        }
        model.onFocus = { [weak coordinator = context.coordinator] focus in
            coordinator?.show(focus)
        }
        return mapView
    }

    func updateUIView(_ mapView: MLNMapView, context: Context) {
        guard context.coordinator.styleVersion != styleVersion else { return }
        context.coordinator.styleVersion = styleVersion
        context.coordinator.overlay = nil
        context.coordinator.draft = nil
        context.coordinator.styleGone()
        if let url = model.writeStyle() {
            mapView.styleURL = url
        }
    }

    @MainActor
    final class Coordinator: NSObject, @preconcurrency MLNMapViewDelegate, UIGestureRecognizerDelegate {
        let model: AppModel
        weak var mapView: MLNMapView?
        var styleVersion = 0
        var overlay: MLNShapeSource?
        /// Die Quelle für die Linie beim Ziehen am Gummiband.
        var draft: MLNShapeSource?
        /// Was gerade gezogen wird, und die Wegpunkte davor und dahinter.
        private var dragging: (hit: RouteHitView, anchors: [CLLocationCoordinate2D])?
        private var lastOverlay = ""
        /// Die Quelle der Wetterstationen und der Stand, den sie zeigt.
        private var weather: MLNShapeSource?
        private var weatherStamp: UInt64?
        /// Die Quelle der Gebiete aus NOTAMs und der Stand, den sie zeigt.
        private var notams: MLNShapeSource?
        private var notamStamp: UInt64?
        /// Quelle und Bild des Niederschlagsradars, solange es auf der Karte
        /// liegt.
        private var radarSource: MLNRasterTileSource?
        private var radarFrame: Double?
        private static let radarLayer = "radar"
        /// Der Stand der Ebenen, den die Schichten der Karte zeigen
        /// (UX-004).
        private var layerStamp: UInt64?
        /// Ob die Karte nach dem ersten Fix schon einmal auf einen
        /// Flugmaßstab gezoomt hat.
        private var zoomedToOwnship = false
        /// Bis zu diesem Zeitpunkt fährt die Karte zu einem gezeigten Ort;
        /// solange fasst der Anzeigetakt die Kamera nicht an, sonst bliebe
        /// die Fahrt auf halbem Weg stehen.
        private var movingUntil: CFTimeInterval = 0

        /// Der Rand um einen gezeigten Ausschnitt: oben Flugdaten und zwei
        /// Meldungen, unten Quellenzeile und Nearest.
        private static let framePadding = UIEdgeInsets(
            top: 3 * (Design.touch + Design.gap),
            left: 50,
            bottom: Design.touch + 2 * Design.gap,
            right: 50
        )

        init(model: AppModel) { self.model = model }

        func mapView(_ mapView: MLNMapView, didFinishLoading style: MLNStyle) {
            for (name, image) in MapIcons.images(night: model.hud.night) {
                style.setImage(image, forName: name)
            }
            overlay = style.source(withIdentifier: "overlay") as? MLNShapeSource
            draft = style.source(withIdentifier: "entwurf") as? MLNShapeSource
            lastOverlay = ""
            // Ein neuer Stil kennt weder die Wetterstationen noch das Radar
            // von vorher; der nächste Takt setzt beides neu.
            weather = style.source(withIdentifier: "wetter") as? MLNShapeSource
            weatherStamp = nil
            notams = style.source(withIdentifier: "notam") as? MLNShapeSource
            notamStamp = nil
            radarSource = nil
            radarFrame = nil
            layerStamp = nil
        }

        /// Der Stil wird neu geladen: Was zum alten gehörte, gilt nicht mehr.
        func styleGone() {
            weather = nil
            weatherStamp = nil
            notams = nil
            notamStamp = nil
            radarSource = nil
            radarFrame = nil
            layerStamp = nil
        }

        /// Blendet die Schichten der Karte ein oder aus, wie es unter
        /// „Ebenen“ gewählt ist (UX-004). Welche Schicht zu welcher Ebene
        /// gehört, sagt der Kern; der Stil wird dafür nicht neu geladen. An
        /// Warnungen ändert das nichts: Die Grenze eines Luftraums, vor dem
        /// gewarnt wird, gehört zu keiner Ebene.
        private func applyLayers(_ stamp: UInt64) {
            guard stamp != layerStamp, let style = mapView?.style else { return }
            for layer in model.mapLayers() {
                style.layer(withIdentifier: layer.id)?.isVisible = layer.visible
            }
            layerStamp = stamp
        }

        /// Die Wetterstationen (WX-007). Der Kern nennt mit einem Zähler,
        /// wann sich etwas geändert haben kann; nur dann wird neu gesetzt.
        private func applyWeather(_ stamp: UInt64) {
            guard stamp != weatherStamp, let weather else { return }
            guard let json = model.weatherGeojson(), let data = json.data(using: .utf8),
                  let shape = try? MLNShape(data: data, encoding: String.Encoding.utf8.rawValue) else { return }
            weather.shape = shape
            weatherStamp = stamp
        }

        /// Die Gebiete und Punkte aus NOTAMs (NTM-004), nach demselben
        /// Muster wie die Wetterstationen.
        private func applyNotams(_ stamp: UInt64) {
            guard stamp != notamStamp, let notams else { return }
            guard let json = model.notamGeojson(), let data = json.data(using: .utf8),
                  let shape = try? MLNShape(data: data, encoding: String.Encoding.utf8.rawValue) else { return }
            notams.shape = shape
            notamStamp = stamp
        }

        /// Das Niederschlagsradar des DWD als Schicht über der Karte
        /// (WX-011). Adresse, Ausschnitt und Deckkraft nennt der Kern; mit
        /// jedem neuen Bild wird die Quelle ersetzt.
        private func applyRadar(_ radar: RadarView?) {
            guard radar?.frameUnixS != radarFrame, let style = mapView?.style else { return }
            if let layer = style.layer(withIdentifier: Self.radarLayer) {
                style.removeLayer(layer)
            }
            if let source = radarSource {
                style.removeSource(source)
            }
            radarSource = nil
            radarFrame = nil
            guard let radar else { return }
            let bounds = MLNCoordinateBounds(
                sw: CLLocationCoordinate2D(latitude: radar.south, longitude: radar.west),
                ne: CLLocationCoordinate2D(latitude: radar.north, longitude: radar.east)
            )
            let identifier = "radar-\(Int(radar.frameUnixS))"
            // Hat der Stil schon eine Quelle dieses Namens, etwa weil er
            // gerade neu geladen wird, weicht sie der neuen.
            if let leftover = style.source(withIdentifier: identifier) {
                style.removeSource(leftover)
            }
            let source = MLNRasterTileSource(
                identifier: identifier,
                tileURLTemplates: [radar.tiles],
                options: [
                    .tileSize: NSNumber(value: radar.tileSize),
                    .maximumZoomLevel: NSNumber(value: radar.maxZoom),
                    .coordinateBounds: NSValue(mlnCoordinateBounds: bounds),
                ]
            )
            style.addSource(source)
            let layer = MLNRasterStyleLayer(identifier: Self.radarLayer, source: source)
            layer.rasterOpacity = NSExpression(forConstantValue: radar.opacity)
            // Unter Lufträumen, Route und Beschriftung, über Gelände und
            // Basiskarte: Die Stelle dafür gibt der Kartenstil vor.
            if let anchor = style.layer(withIdentifier: radar.aboveLayer) {
                style.insertLayer(layer, above: anchor)
            } else {
                style.addLayer(layer)
            }
            radarSource = source
            radarFrame = radar.frameUnixS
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

        /// Umkreis eines Fingers um einen Ort beim aktuellen Maßstab: 7,5 mm.
        private func fingerRadius(at coordinate: CLLocationCoordinate2D) -> Double {
            guard let mapView else { return 0 }
            return mapView.metersPerPoint(atLatitude: coordinate.latitude) * Double(Design.touch) / 2
        }

        // Das lange Drücken darf neben den Gesten der Karte laufen; erst
        // wenn es die Route trifft, hält es die Karte fest.
        func gestureRecognizer(_ gestureRecognizer: UIGestureRecognizer, shouldRecognizeSimultaneouslyWith other: UIGestureRecognizer) -> Bool {
            true
        }

        /// Das Gummiband: Auf einem Leg entsteht beim Loslassen ein neuer
        /// Wegpunkt, ein Wegpunkt wird verlegt. Liegt unter dem Finger ein
        /// Flugplatz, Funkfeuer oder Meldepunkt, rastet der Kern darauf ein.
        /// Hier wird nur die Linie unter dem Finger gezeichnet; was getroffen
        /// ist und was daraus wird, entscheidet der Kern.
        @objc func pressed(_ recognizer: UILongPressGestureRecognizer) {
            guard let mapView else { return }
            let coordinate = mapView.convert(recognizer.location(in: mapView), toCoordinateFrom: mapView)
            switch recognizer.state {
            case .began:
                // Die Route verlegen geht nur in dem Bereich, der das
                // vorsieht; im Flug bleibt sie, wie sie geplant ist.
                guard model.hud.phase.content.routeEditing else { return }
                guard let hit = model.routeHit(
                    latitude: coordinate.latitude,
                    longitude: coordinate.longitude,
                    radiusM: fingerRadius(at: coordinate)
                ) else { return }
                let waypoints = (model.route?.waypoints ?? []).map {
                    CLLocationCoordinate2D(latitude: $0.lat, longitude: $0.lon)
                }
                let neighbours: [Int]
                switch hit {
                case .leg(let index): neighbours = [Int(index), Int(index) + 1]
                case .waypoint(let index): neighbours = [Int(index) - 1, Int(index) + 1]
                }
                dragging = (hit, neighbours.filter(waypoints.indices.contains).map { waypoints[$0] })
                // Solange gezogen wird, bleibt die Karte stehen.
                mapView.isScrollEnabled = false
                UIImpactFeedbackGenerator(style: .medium).impactOccurred()
                drawDraft(to: coordinate)
            case .changed:
                if dragging != nil { drawDraft(to: coordinate) }
            case .ended:
                guard let dragging else { return }
                let place = WaypointInput.near(
                    lat: coordinate.latitude,
                    lon: coordinate.longitude,
                    radiusM: fingerRadius(at: coordinate)
                )
                switch dragging.hit {
                case .leg(let index): model.insertWaypoint(place, at: Int(index) + 1)
                case .waypoint(let index): model.replaceWaypoint(place, at: Int(index))
                }
                endDrag()
            default:
                endDrag()
            }
        }

        private func drawDraft(to coordinate: CLLocationCoordinate2D) {
            guard let dragging, let draft else { return }
            var line: [CLLocationCoordinate2D] = [coordinate]
            if let before = dragging.anchors.first { line.insert(before, at: 0) }
            if dragging.anchors.count > 1, let after = dragging.anchors.last { line.append(after) }
            // Am Anfang oder Ende der Route gibt es nur einen Nachbarn.
            if case .waypoint(let index) = dragging.hit, index == 0, let after = dragging.anchors.first {
                line = [coordinate, after]
            }
            draft.shape = MLNPolylineFeature(coordinates: line, count: UInt(line.count))
        }

        private func endDrag() {
            dragging = nil
            draft?.shape = nil
            mapView?.isScrollEnabled = true
        }

        /// Bringt alle Wegpunkte in den sichtbaren Teil der Karte: gleitend,
        /// oder mit einem Sprung, wenn die Karte im selben Augenblick erst
        /// hinter der Seite Planung hervorkommt.
        func show(_ waypoints: [RouteWaypointView], gliding: Bool = true) {
            guard let mapView, let first = waypoints.first else { return }
            endFollow()
            var south = first.lat, north = first.lat, west = first.lon, east = first.lon
            for waypoint in waypoints {
                south = min(south, waypoint.lat)
                north = max(north, waypoint.lat)
                west = min(west, waypoint.lon)
                east = max(east, waypoint.lon)
            }
            let bounds = MLNCoordinateBounds(
                sw: CLLocationCoordinate2D(latitude: south, longitude: west),
                ne: CLLocationCoordinate2D(latitude: north, longitude: east)
            )
            // Der Platz der Spalte der Planung und des Bands steckt schon im
            // Rand der Karte; hier kommen nur die Felder oben und die Knöpfe
            // dazu.
            let camera = mapView.cameraThatFitsCoordinateBounds(bounds, edgePadding: Self.framePadding)
            camera.heading = mapView.camera.heading
            move(to: camera, gliding: gliding)
        }

        /// Die Karte folgt dem Flugzeug nicht mehr, weil sie einen Ort
        /// zeigen soll. Solange sie mit Kurs oben folgt, liegt ihre Mitte
        /// unter der Bildschirmmitte; dieser Rand gilt hier sofort nicht
        /// mehr, nicht erst mit dem nächsten Takt. Sonst rechnete die Karte
        /// den Ausschnitt für ein Drittel weniger Höhe und zeigte die Route
        /// zu klein.
        private func endFollow() {
            model.setFollow(false)
            guard let mapView, mapView.contentInset.top > 1 else { return }
            var inset = mapView.contentInset
            inset.top = 0
            mapView.setContentInset(inset, animated: false, completionHandler: nil)
        }

        /// Bringt die Karte zu einem Ausschnitt: gleitend, oder mit einem
        /// Sprung, wenn sich im selben Augenblick die Anzeige ändert. Eine
        /// Fahrt bliebe dann nach dem ersten Stück stehen.
        private func move(to camera: MLNMapCamera, gliding: Bool = true) {
            guard let mapView else { return }
            guard gliding else {
                mapView.setCamera(camera, animated: false)
                return
            }
            let duration = 0.6
            movingUntil = CACurrentMediaTime() + duration + 0.2
            mapView.setCamera(camera, withDuration: duration, animationTimingFunction: CAMediaTimingFunction(name: .easeInEaseOut))
        }

        /// Bringt den Ort einer angetippten Zeile in den sichtbaren Teil der
        /// Karte (PLN-009). Den Ausschnitt nennt der Kern; was hervorgehoben
        /// wird, zeichnet er ins Overlay.
        func show(_ focus: FocusView) {
            guard let mapView else { return }
            endFollow()
            let bounds = MLNCoordinateBounds(
                sw: CLLocationCoordinate2D(latitude: focus.south, longitude: focus.west),
                ne: CLLocationCoordinate2D(latitude: focus.north, longitude: focus.east)
            )
            let camera = mapView.cameraThatFitsCoordinateBounds(bounds, edgePadding: Self.framePadding)
            camera.heading = mapView.camera.heading
            // Mit dem Tipp erscheint die Hervorhebung auf der Karte; die
            // Karte springt deshalb, statt zu gleiten.
            move(to: camera, gliding: false)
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
            applyWeather(frame.weatherStamp)
            applyNotams(frame.notamStamp)
            applyRadar(frame.radar)
            applyLayers(frame.layers.mapStamp)

            // Neben und über einem Blatt (UX-030) und über dem Band mit
            // dem Höhenprofil ist die Mitte der Karte die Mitte dessen, was
            // von ihr zu sehen ist: Das eigene Flugzeug bleibt sichtbar.
            let sheet = frame.sheet.map {
                SheetLayout(model: model, frame: $0, whole: mapView.bounds.size, insets: mapView.safeAreaInsets)
            }
            // Unter „Was ist hier“ rückt sie nur so weit, wie das Flugzeug
            // es braucht: Der angetippte Ort bleibt möglichst an seiner
            // Stelle.
            let beside = (frame.sheet?.sheet == .inspection
                ? sheet?.leftAtLeast(screenWidth: mapView.bounds.width)
                : sheet?.left) ?? 0
            let below = model.bottomCover + (sheet?.bottom ?? 0)
            // Bei Kurs oben sitzt das Flugzeug im unteren Drittel dessen,
            // was zu sehen ist: Was vor ihm liegt, ist wichtiger als was
            // hinter ihm liegt.
            var ahead = frame.trackUp && frame.follow ? (mapView.bounds.height - below) * 0.3 : 0
            // Über einem Blatt in voller Breite steht das Flugzeug im
            // Streifen direkt darüber, über der Zeile der Quelle: Dort
            // enden die Meldungen.
            if let sheet, sheet.fullWidth, frame.follow {
                ahead = max(ahead, mapView.bounds.height - below - 2 * SheetLayout.ownshipRise)
            }
            let inset = mapView.contentInset
            if abs(inset.top - ahead) > 1 || abs(inset.left - beside) > 1 || abs(inset.bottom - below) > 1 {
                mapView.setContentInset(UIEdgeInsets(top: ahead, left: beside, bottom: below, right: 0), animated: false, completionHandler: nil)
            }

            // Während die Karte zu einem gezeigten Ort fährt, bleibt die
            // Kamera in Ruhe.
            guard CACurrentMediaTime() >= movingUntil else { return }
            let camera = mapView.camera
            var changed = false
            // Über Nord hinweg sind 359,99° und 0° dieselbe Richtung.
            let turn = abs(camera.heading - frame.mapBearingTrueDeg).truncatingRemainder(dividingBy: 360)
            if min(turn, 360 - turn) > 0.05 {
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
