import OFDCore
import SwiftUI

/// Das Feld Flugdaten links oben (UX-002): Geschwindigkeit über Grund, Kurs
/// über Grund und Höhe, nach einem Trennstrich der nächste Wegpunkt mit
/// Strecke und Zeit. Was dasteht und wie es heißt, sagt der Kern. Ein Tipp
/// öffnet die Eingabe des QNH.
struct FlightDataField: View {
    let data: FlightDataView
    let openQnh: () -> Void

    /// Schriftgröße der Werte und Abstand der Angaben, von groß nach klein:
    /// Es gilt die größte Form, in der alle Werte ganz dastehen.
    private static let sizes: [(value: CGFloat, unit: CGFloat, padding: CGFloat)] = [
        (26, 14, 10), (23, 13, 8), (20, 12, 6), (18, 11, 5),
    ]

    var body: some View {
        Button(action: openQnh) {
            ViewThatFits(in: .horizontal) {
                ForEach(Array(Self.sizes.enumerated()), id: \.offset) { _, size in
                    row(size, fixed: true)
                }
                // Reicht auch die kleinste Form nicht, etwa neben der Spalte
                // der Planung, wird die Schrift kleiner, statt umzubrechen.
                row(Self.sizes[Self.sizes.count - 1], fixed: false)
            }
            .padding(.horizontal, 6)
            .frame(maxWidth: .infinity, minHeight: Design.touch, maxHeight: Design.touch, alignment: .leading)
            .field()
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel((data.flight + data.waypoint).map(\.spoken).joined(separator: ", "))
        .accessibilityHint("Öffnet die Eingabe des QNH")
        .accessibilityAddTraits(.isButton)
    }

    private func row(_ size: (value: CGFloat, unit: CGFloat, padding: CGFloat), fixed: Bool) -> some View {
        HStack(spacing: 0) {
            ForEach(Array(data.flight.enumerated()), id: \.offset) { index, cell in
                if index > 0 { divider(strong: false) }
                DataCell(cell: cell, tint: nil, size: size, fixed: fixed)
            }
            if !data.waypoint.isEmpty {
                divider(strong: true)
                ForEach(Array(data.waypoint.enumerated()), id: \.offset) { index, cell in
                    // Der Name des Wegpunkts in der Farbe der Route.
                    DataCell(cell: cell, tint: index == 0 ? Design.route : nil, size: size, fixed: fixed)
                }
            }
        }
    }

    private func divider(strong: Bool) -> some View {
        Rectangle()
            .fill(Design.outline)
            .frame(width: strong ? 2 : 1, height: strong ? 46 : 34)
    }
}

/// Eine Angabe im Feld: Beschriftung klein darüber, Wert groß, Einheit
/// klein dahinter.
private struct DataCell: View {
    let cell: DataCellView
    let tint: Color?
    let size: (value: CGFloat, unit: CGFloat, padding: CGFloat)
    /// Ob die Angabe ihre volle Breite verlangt; sonst darf sie schrumpfen.
    let fixed: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(cell.label)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
            HStack(alignment: .firstTextBaseline, spacing: 3) {
                Text(cell.value)
                    .font(.system(size: size.value, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .foregroundStyle(tint ?? Color.primary)
                if !cell.unit.isEmpty {
                    Text(cell.unit)
                        .font(.system(size: size.unit, weight: .semibold))
                        .foregroundStyle(.secondary)
                }
            }
        }
        .lineLimit(1)
        .minimumScaleFactor(fixed ? 1 : 0.5)
        .fixedSize(horizontal: fixed, vertical: false)
        .padding(.horizontal, size.padding)
    }
}
