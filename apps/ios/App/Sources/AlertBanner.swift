import OFDCore
import SwiftUI

/// Farben der drei Stufen. Kräftiges Rot gibt es in der App nur hier und bei
/// der fehlenden Position.
extension AlertLevelView {
    var color: Color {
        switch self {
        case .warning: Color(red: 0.88, green: 0.0, blue: 0.10)
        case .caution: Design.caution
        case .notice: Color(red: 0.18, green: 0.44, blue: 0.82)
        }
    }

    var textColor: Color {
        self == .caution ? .black : .white
    }

    var label: String {
        switch self {
        case .warning: "WARNUNG"
        case .caution: "VORSICHT"
        case .notice: "HINWEIS"
        }
    }

    var symbol: String {
        switch self {
        case .warning: "exclamationmark.octagon.fill"
        case .caution: "exclamationmark.triangle.fill"
        case .notice: "info.circle.fill"
        }
    }
}

/// Die Luftraumwarnungen über der Karte (ALR-002, ALR-005). Die wichtigste
/// steht groß da; ein Tipp quittiert sie. Quittierte Warnungen bleiben
/// sichtbar, aber zusammen nur als eine schmale Zeile, damit sie die Karte
/// nicht zudecken.
struct AlertBanners: View {
    let alerts: [AlertView]
    let acknowledge: (AlertView) -> Void

    /// Mehr Warnungen als diese stehen nicht gleichzeitig da; der Rest wird
    /// gezählt.
    private static let shown = 3

    var body: some View {
        let open = alerts.filter { !$0.acknowledged }
        let quiet = alerts.filter(\.acknowledged)
        VStack(spacing: 8) {
            ForEach(Array(open.prefix(Self.shown).enumerated()), id: \.element.recordId) { index, alert in
                // Groß steht nur da, was ein Handeln verlangt; ein Hinweis
                // bleibt eine Zeile.
                if index == 0, alert.level != .notice {
                    AlertCard(alert: alert) { acknowledge(alert) }
                } else {
                    AlertLine(alert: alert) { acknowledge(alert) }
                }
            }
            if open.count > Self.shown {
                Text("und \(open.count - Self.shown) weitere")
                    .font(.system(size: 15, weight: .bold))
                    .padding(.horizontal, 12)
                    .padding(.vertical, 5)
                    .background(.regularMaterial, in: Capsule())
            }
            if quiet.count == 1, let alert = quiet.first {
                QuietLine(alert: alert)
            } else if quiet.count > 1 {
                QuietSummary(alerts: quiet)
            }
        }
    }
}

/// Die wichtigste Warnung: groß, in der Farbe ihrer Stufe, mit allem, was
/// der Pilot dazu wissen muss. Die ganze Fläche quittiert.
private struct AlertCard: View {
    let alert: AlertView
    let acknowledge: () -> Void

    var body: some View {
        Button(action: acknowledge) {
            HStack(alignment: .center, spacing: 16) {
                Image(systemName: alert.level.symbol)
                    .font(.system(size: 40, weight: .bold))
                VStack(alignment: .leading, spacing: 3) {
                    Text(alert.level.label)
                        .font(.system(size: 14, weight: .heavy))
                        .opacity(0.85)
                    Text(alert.title)
                        .font(.system(size: 27, weight: .heavy, design: .rounded))
                        .lineLimit(2)
                        .minimumScaleFactor(0.6)
                    Text(alert.headline)
                        .font(.system(size: 24, weight: .bold, design: .rounded))
                        .monospacedDigit()
                    Text(alert.detail)
                        .font(.system(size: 17, weight: .semibold))
                    ForEach(alert.notes, id: \.self) { note in
                        Text(note)
                            .font(.system(size: 15, weight: .semibold))
                    }
                    if let contact = alert.contact {
                        Label(contact, systemImage: "antenna.radiowaves.left.and.right")
                            .font(.system(size: 19, weight: .heavy))
                            .monospacedDigit()
                    }
                }
                Spacer(minLength: 8)
                Text("Tippen:\nverstanden")
                    .font(.system(size: 14, weight: .bold))
                    .multilineTextAlignment(.center)
                    .padding(.horizontal, 10)
                    .frame(minWidth: Design.primaryTouch, minHeight: Design.primaryTouch)
                    .background(alert.level.textColor.opacity(0.18), in: RoundedRectangle(cornerRadius: 14))
            }
            .foregroundStyle(alert.level.textColor)
            .padding(.horizontal, 18)
            .padding(.vertical, 12)
            .frame(maxWidth: 720, alignment: .leading)
            .background(alert.level.color, in: RoundedRectangle(cornerRadius: 18))
            .shadow(radius: 6, y: 2)
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(alert.level.label): \(alert.title), \(alert.headline). Tippen quittiert.")
    }
}

/// Eine weitere offene Warnung in einer Zeile.
private struct AlertLine: View {
    let alert: AlertView
    let acknowledge: () -> Void

    var body: some View {
        Button(action: acknowledge) {
            HStack(spacing: 10) {
                Image(systemName: alert.level.symbol)
                    .font(.system(size: 20, weight: .bold))
                Text(alert.title)
                    .font(.system(size: 19, weight: .heavy))
                    .lineLimit(1)
                Text(alert.headline)
                    .font(.system(size: 18, weight: .semibold))
                    .monospacedDigit()
                    .lineLimit(1)
                if let contact = alert.contact {
                    Text(contact)
                        .font(.system(size: 16, weight: .bold))
                        .monospacedDigit()
                        .lineLimit(1)
                        .minimumScaleFactor(0.7)
                }
                Spacer(minLength: 0)
            }
            .foregroundStyle(alert.level.textColor)
            .padding(.horizontal, 16)
            .frame(maxWidth: 720, minHeight: Design.touch * 0.75, alignment: .leading)
            .background(alert.level.color, in: RoundedRectangle(cornerRadius: 14))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(alert.level.label): \(alert.title), \(alert.headline). Tippen quittiert.")
    }
}

/// Eine quittierte Warnung: sichtbar, aber unauffällig.
private struct QuietLine: View {
    let alert: AlertView

    var body: some View {
        HStack(spacing: 8) {
            Circle()
                .fill(alert.level.color)
                .frame(width: 12, height: 12)
            Text(alert.title)
                .font(.system(size: 15, weight: .bold))
                .lineLimit(1)
            Text(alert.headline)
                .font(.system(size: 15, weight: .medium))
                .monospacedDigit()
                .lineLimit(1)
            Text("quittiert")
                .font(.system(size: 13))
                .foregroundStyle(.secondary)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 6)
        .background(.regularMaterial, in: Capsule())
    }
}

/// Mehrere quittierte Warnungen: zusammen eine Zeile mit den Namen. Ein Tipp
/// klappt die einzelnen Zeilen mit ihrer laufenden Zeit auf und wieder zu.
private struct QuietSummary: View {
    let alerts: [AlertView]
    @State private var expanded = false

    /// Aufgeklappt stehen höchstens so viele Zeilen da.
    private static let shown = 6

    var body: some View {
        VStack(spacing: 6) {
            Button {
                expanded.toggle()
            } label: {
                HStack(spacing: 8) {
                    HStack(spacing: 3) {
                        ForEach(Array(levels.enumerated()), id: \.offset) { _, level in
                            Circle()
                                .fill(level.color)
                                .frame(width: 12, height: 12)
                        }
                    }
                    Text("\(alerts.count) quittiert")
                        .font(.system(size: 15, weight: .bold))
                        .monospacedDigit()
                    Text(names)
                        .font(.system(size: 15, weight: .medium))
                        .lineLimit(1)
                        .truncationMode(.tail)
                    Image(systemName: expanded ? "chevron.up" : "chevron.down")
                        .font(.system(size: 12, weight: .bold))
                        .foregroundStyle(.secondary)
                }
                .padding(.horizontal, 12)
                .padding(.vertical, 6)
                .background(.regularMaterial, in: Capsule())
                // Die Zeile bleibt schmal, die Fläche zum Treffen ist höher.
                .padding(.vertical, 8)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .padding(.vertical, -8)
            .accessibilityLabel("\(alerts.count) quittierte Warnungen: \(names). Tippen zeigt sie einzeln.")
            if expanded {
                ForEach(alerts.prefix(Self.shown), id: \.recordId) { alert in
                    QuietLine(alert: alert)
                }
            }
        }
    }

    /// Ein Punkt je Stufe, die unter den quittierten vorkommt, die stärkste
    /// zuerst.
    private var levels: [AlertLevelView] {
        [.warning, .caution, .notice].filter { level in
            alerts.contains { $0.level == level }
        }
    }

    /// Die Namen ohne Wiederholung: Teile eines Luftraums heißen oft gleich.
    private var names: String {
        var seen: [String] = []
        for alert in alerts where !seen.contains(alert.title) {
            seen.append(alert.title)
        }
        return seen.joined(separator: " · ")
    }
}
