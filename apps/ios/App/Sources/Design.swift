import SwiftUI

/// Maße der Bedienelemente. Im Flug wird mit dem Daumen getippt, bei
/// Turbulenz und mit Handschuhen; deshalb zählen Millimeter, nicht Punkte.
enum Design {
    /// Punkte je Millimeter auf einem iPad mit 132 Punkten je Zoll.
    static let pointsPerMillimeter: CGFloat = 132.0 / 25.4
    /// Kleinste Tippfläche: 15 mm.
    static let touch: CGFloat = 15 * pointsPerMillimeter
    /// Tippfläche für die wichtigste Aktion im Flug: 22 mm.
    static let primaryTouch: CGFloat = 22 * pointsPerMillimeter
    /// Breite der Spalte der Planung neben der Karte.
    static let planWidth: CGFloat = 410
    /// Abstand der Bedienelemente vom Rand und voneinander.
    static let gap: CGFloat = 12
    /// Farbe für Warnhinweise auf der Karte.
    static let caution = Color(red: 0.95, green: 0.62, blue: 0.07)
    /// Farbe der Route und von allem, was zu ihr gehört: das Magenta der
    /// Kurslinie auf der Karte.
    static let route = Color(red: 0.77, green: 0.09, blue: 0.56)
}

/// Runde Schaltfläche am Kartenrand mit Symbol und kurzer Beschriftung.
struct MapButton: View {
    let symbol: String
    let label: String
    var highlighted = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 3) {
                Image(systemName: symbol)
                    .font(.system(size: 26, weight: .semibold))
                Text(label)
                    .font(.system(size: 13, weight: .semibold))
            }
            .frame(width: Design.touch, height: Design.touch)
            .foregroundStyle(highlighted ? Color.white : Color.primary)
            .background(
                highlighted ? AnyShapeStyle(Color.accentColor) : AnyShapeStyle(.regularMaterial),
                in: RoundedRectangle(cornerRadius: 16)
            )
        }
        .buttonStyle(.plain)
        .accessibilityLabel(label)
    }
}
