import OFDCore
import UIKit

/// Zeichnet die Bilder, die der Kartenstil des Kerns erwartet. Die Namen
/// kommen aus dem Kern (`mapIconNames`); hier steht nur, wie sie aussehen.
/// Die Formen sind eine erste Setzung nach der ICAO-Karte; die
/// Symbolik-Spezifikation legt sie später fest.
enum MapIcons {
    static func images(night: Bool) -> [(String, UIImage)] {
        let aero = night ? UIColor(red: 0.76, green: 0.80, blue: 0.94, alpha: 1)
                         : UIColor(red: 0.11, green: 0.16, blue: 0.33, alpha: 1)
        let halo = night ? UIColor(white: 0.06, alpha: 1) : UIColor(white: 0.98, alpha: 1)
        let own = night ? UIColor(red: 0.42, green: 0.66, blue: 1.0, alpha: 1)
                        : UIColor(red: 0.04, green: 0.35, blue: 0.84, alpha: 1)
        // Fremde Flugzeuge in der Farbe der Schrift: dunkel am Tag, hell in
        // der Nacht, und damit anders als das eigene.
        let other = night ? UIColor(white: 0.96, alpha: 1) : UIColor(white: 0.08, alpha: 1)
        return mapIconNames().compactMap { name in
            draw(name, aero: aero, halo: halo, own: own, other: other).map { (name, $0) }
        }
    }

    private static func draw(_ name: String, aero: UIColor, halo: UIColor, own: UIColor, other: UIColor) -> UIImage? {
        switch name {
        case "traffic":
            return image(40) { _, box in
                // Schmale Pfeilspitze nach oben; der Stil dreht sie in die
                // Flugrichtung des Ziels (TRF-007).
                let path = UIBezierPath()
                path.move(to: CGPoint(x: box.midX, y: box.minY + 4))
                path.addLine(to: CGPoint(x: box.maxX - 9, y: box.maxY - 6))
                path.addLine(to: CGPoint(x: box.midX, y: box.maxY - 13))
                path.addLine(to: CGPoint(x: box.minX + 9, y: box.maxY - 6))
                path.close()
                stroke(path, fill: other, line: halo, width: 2.5)
            }
        case "traffic-no-track":
            return image(32) { _, box in
                // Ohne bekannte Richtung: eine Raute.
                let diamond = polygon(sides: 4, in: box.insetBy(dx: 5, dy: 5), rotation: -.pi / 2)
                stroke(diamond, fill: other, line: halo, width: 2.5)
            }
        case "ownship":
            return image(56) { context, box in
                // Pfeilspitze nach oben; der Stil dreht sie auf den Kurs.
                let path = UIBezierPath()
                path.move(to: CGPoint(x: box.midX, y: box.minY + 4))
                path.addLine(to: CGPoint(x: box.maxX - 10, y: box.maxY - 6))
                path.addLine(to: CGPoint(x: box.midX, y: box.maxY - 16))
                path.addLine(to: CGPoint(x: box.minX + 10, y: box.maxY - 6))
                path.close()
                stroke(path, fill: own, line: UIColor.white, width: 3)
            }
        case "ownship-no-track":
            return image(40) { _, box in
                let ring = UIBezierPath(ovalIn: box.insetBy(dx: 7, dy: 7))
                stroke(ring, fill: own, line: UIColor.white, width: 3)
            }
        case "airport-paved":
            return airport(aero: aero, halo: halo) { box in
                // Befestigte Piste: breiter Balken über den Kreis hinaus.
                let bar = UIBezierPath(roundedRect: CGRect(x: box.midX - 3, y: box.minY + 1, width: 6, height: box.height - 2), cornerRadius: 1)
                stroke(bar, fill: aero, line: halo, width: 1)
            }
        case "airport-unpaved":
            return airport(aero: aero, halo: halo) { box in
                // Unbefestigt: offener Balken.
                let bar = UIBezierPath(rect: CGRect(x: box.midX - 3, y: box.minY + 5, width: 6, height: box.height - 10))
                stroke(bar, fill: halo, line: aero, width: 1.5)
            }
        case "airport-glider":
            return airport(aero: aero, halo: halo) { box in
                // Segelflug: lange Tragfläche, kurzer Rumpf.
                let wings = UIBezierPath()
                wings.move(to: CGPoint(x: box.minX + 7, y: box.midY - 1))
                wings.addLine(to: CGPoint(x: box.maxX - 7, y: box.midY - 1))
                wings.move(to: CGPoint(x: box.midX, y: box.minY + 10))
                wings.addLine(to: CGPoint(x: box.midX, y: box.maxY - 9))
                aero.setStroke()
                wings.lineWidth = 2.5
                wings.lineCapStyle = .round
                wings.stroke()
            }
        case "airport-heliport":
            return airport(aero: aero, halo: halo) { box in
                letter("H", in: box, color: aero)
            }
        case "airport-closed":
            return airport(aero: aero, halo: halo) { box in
                let cross = UIBezierPath()
                cross.move(to: CGPoint(x: box.minX + 10, y: box.minY + 10))
                cross.addLine(to: CGPoint(x: box.maxX - 10, y: box.maxY - 10))
                cross.move(to: CGPoint(x: box.maxX - 10, y: box.minY + 10))
                cross.addLine(to: CGPoint(x: box.minX + 10, y: box.maxY - 10))
                aero.setStroke()
                cross.lineWidth = 2.5
                cross.stroke()
            }
        case "navaid-vor":
            return image(30) { _, box in
                // Sechseck mit Punkt.
                let hexagon = polygon(sides: 6, in: box.insetBy(dx: 4, dy: 4), rotation: 0)
                stroke(hexagon, fill: halo.withAlphaComponent(0.6), line: aero, width: 2)
                dot(at: CGPoint(x: box.midX, y: box.midY), radius: 2.5, color: aero)
            }
        case "navaid-ndb":
            return image(30) { _, box in
                // Punktkreis mit Punkt.
                for step in 0..<12 {
                    let angle = CGFloat(step) / 12 * 2 * .pi
                    let point = CGPoint(x: box.midX + cos(angle) * 10, y: box.midY + sin(angle) * 10)
                    dot(at: point, radius: 1.6, color: aero)
                }
                dot(at: CGPoint(x: box.midX, y: box.midY), radius: 3, color: aero)
            }
        case "navaid-other":
            return image(30) { _, box in
                let square = UIBezierPath(rect: box.insetBy(dx: 7, dy: 7))
                stroke(square, fill: halo.withAlphaComponent(0.6), line: aero, width: 2)
                dot(at: CGPoint(x: box.midX, y: box.midY), radius: 2.5, color: aero)
            }
        case "reporting-compulsory":
            return image(26) { _, box in
                let triangle = polygon(sides: 3, in: box.insetBy(dx: 3, dy: 3), rotation: -.pi / 2)
                stroke(triangle, fill: aero, line: halo, width: 1.5)
            }
        case "reporting-optional":
            return image(26) { _, box in
                let triangle = polygon(sides: 3, in: box.insetBy(dx: 4, dy: 4), rotation: -.pi / 2)
                stroke(triangle, fill: halo.withAlphaComponent(0.7), line: aero, width: 2)
            }
        case "obstacle":
            return image(26) { _, box in
                // Spitze mit Fußpunkt, wie das Hinderniszeichen der Karte.
                let mast = UIBezierPath()
                mast.move(to: CGPoint(x: box.minX + 7, y: box.maxY - 5))
                mast.addLine(to: CGPoint(x: box.midX, y: box.minY + 4))
                mast.addLine(to: CGPoint(x: box.maxX - 7, y: box.maxY - 5))
                halo.setStroke()
                mast.lineWidth = 4.5
                mast.lineJoinStyle = .round
                mast.stroke()
                aero.setStroke()
                mast.lineWidth = 2
                mast.stroke()
                dot(at: CGPoint(x: box.midX, y: box.maxY - 5), radius: 2, color: aero)
            }
        default:
            // Ein Bild, das der Kern später neu verlangt und das hier noch
            // niemand gezeichnet hat: lieber ein sichtbarer Platzhalter als
            // ein Objekt, das von der Karte verschwindet.
            return image(24) { _, box in
                let ring = UIBezierPath(ovalIn: box.insetBy(dx: 5, dy: 5))
                stroke(ring, fill: halo, line: aero, width: 2)
            }
        }
    }

    private static func image(_ size: CGFloat, draw: (CGContext, CGRect) -> Void) -> UIImage {
        let box = CGRect(x: 0, y: 0, width: size, height: size)
        return UIGraphicsImageRenderer(bounds: box).image { context in
            draw(context.cgContext, box)
        }
    }

    /// Flugplatz: Kreis mit hellem Rand, darin das Zeichen der Art.
    private static func airport(aero: UIColor, halo: UIColor, inner: (CGRect) -> Void) -> UIImage {
        image(34) { _, box in
            let ring = UIBezierPath(ovalIn: box.insetBy(dx: 6, dy: 6))
            halo.setStroke()
            ring.lineWidth = 5
            ring.stroke()
            halo.withAlphaComponent(0.75).setFill()
            ring.fill()
            aero.setStroke()
            ring.lineWidth = 2.2
            ring.stroke()
            inner(box)
        }
    }

    private static func stroke(_ path: UIBezierPath, fill: UIColor, line: UIColor, width: CGFloat) {
        fill.setFill()
        path.fill()
        line.setStroke()
        path.lineWidth = width
        path.lineJoinStyle = .round
        path.stroke()
    }

    private static func dot(at point: CGPoint, radius: CGFloat, color: UIColor) {
        color.setFill()
        UIBezierPath(ovalIn: CGRect(x: point.x - radius, y: point.y - radius, width: radius * 2, height: radius * 2)).fill()
    }

    private static func polygon(sides: Int, in box: CGRect, rotation: CGFloat) -> UIBezierPath {
        let path = UIBezierPath()
        let radius = min(box.width, box.height) / 2
        for corner in 0..<sides {
            let angle = rotation + CGFloat(corner) / CGFloat(sides) * 2 * .pi
            let point = CGPoint(x: box.midX + cos(angle) * radius, y: box.midY + sin(angle) * radius)
            if corner == 0 { path.move(to: point) } else { path.addLine(to: point) }
        }
        path.close()
        return path
    }

    private static func letter(_ text: String, in box: CGRect, color: UIColor) {
        let attributes: [NSAttributedString.Key: Any] = [
            .font: UIFont.systemFont(ofSize: 15, weight: .bold),
            .foregroundColor: color,
        ]
        let size = text.size(withAttributes: attributes)
        text.draw(at: CGPoint(x: box.midX - size.width / 2, y: box.midY - size.height / 2), withAttributes: attributes)
    }
}
