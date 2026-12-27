import OFDCore
import SwiftUI

/// Masse und Schwerpunkt des offenen Flugs in der Spalte der Planung
/// (WB-002, WB-003): was an jeder Station liegt, der Beladeplan, das Urteil
/// gegen die Grenzen des Beladeblatts und die Hüllkurve. Gerechnet ist alles
/// im Kern.
struct LoadingSection: View {
    let model: AppModel
    let loading: LoadingView
    /// Ob die Beladung hier eingegeben werden darf.
    let editing: Bool
    /// Die Masse je Station, wie sie getippt ist.
    @State private var masses: [UInt32: String]

    init(model: AppModel, loading: LoadingView, editing: Bool) {
        self.model = model
        self.loading = loading
        self.editing = editing
        var typed: [UInt32: String] = [:]
        for station in loading.stations { typed[station.id] = Format.input(station.mass) }
        _masses = State(initialValue: typed)
    }

    var body: some View {
        Section {
            Label {
                Text(loading.headline)
                    .font(.headline)
            } icon: {
                Image(systemName: loading.verdict.symbol)
                    .foregroundStyle(loading.verdict.color)
            }
            .listRowBackground(loading.verdict.background)
            // Das erste Problem steht schon im Urteil.
            ForEach(Array(loading.problems.dropFirst().enumerated()), id: \.offset) { _, problem in
                Label(problem, systemImage: "xmark.octagon.fill")
                    .font(.subheadline.weight(.semibold))
                    .listRowBackground(Color.red.opacity(0.3))
            }
            ForEach(Array(loading.notices.enumerated()), id: \.offset) { _, notice in
                Label(notice, systemImage: "exclamationmark.circle.fill")
                    .font(.subheadline.weight(.semibold))
                    .listRowBackground(Design.caution.opacity(0.35))
            }
            if !loading.hasSheet {
                HStack {
                    WordButton("Beladeblatt im Flugzeug anlegen", symbol: "scalemass") {
                        // Das Beladeblatt gehört zu den Angaben des Flugzeugs.
                        if let id = model.route?.flight.aircraft?.id {
                            model.openPage(.aircraftEdit(aircraft: id))
                        } else {
                            model.open(.aircraft)
                        }
                    }
                    Spacer(minLength: 0)
                }
            }
            if editing {
                ForEach(loading.stations, id: \.id) { station in
                    stationRow(station)
                }
            }
            ForEach(Array(loading.lines.enumerated()), id: \.offset) { _, line in
                LabeledContent {
                    Text("\(line.mass) · \(line.arm)")
                        .monospacedDigit()
                        .fontWeight(line.total ? .bold : .regular)
                        .foregroundStyle(line.outside ? Color.red : Color.primary)
                } label: {
                    Text(line.name)
                        .fontWeight(line.total ? .bold : .regular)
                }
            }
            if loading.envelope.count >= 3 {
                EnvelopeChart(loading: loading)
                    .frame(height: 230)
            }
            if let fuel = loading.fuel {
                Text("Kraftstoff: \(fuel).")
                    .font(.footnote)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
            }
        } header: {
            Text("Masse und Schwerpunkt")
        } footer: {
            if loading.hasSheet {
                Text("Gerechnet aus dem Beladeblatt des Flugzeugs und deinen Angaben, nicht gewogen. Stationen ohne Angabe zählen als leer. Der Kraftstoff ist der aus „Kraftstoff an Bord“, sonst der volle Tank; die Landung braucht ein Navlog. Maßgeblich ist das Flughandbuch.")
            }
        }
        .onChange(of: masses) { old, new in
            for station in loading.stations where old[station.id] != new[station.id] {
                apply(station.id, new[station.id] ?? "")
            }
        }
    }

    private func stationRow(_ station: StationLoadView) -> some View {
        HStack(spacing: 8) {
            VStack(alignment: .leading, spacing: 2) {
                Text(station.name)
                Text(station.detail)
                    .font(.caption)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
            }
            Spacer(minLength: 8)
            PlainNumberField(text: binding(station.id))
            Text(loading.massUnit)
                .foregroundStyle(.secondary)
                .frame(width: 30, alignment: .leading)
        }
    }

    private func binding(_ station: UInt32) -> Binding<String> {
        Binding(get: { masses[station] ?? "" }, set: { masses[station] = $0 })
    }

    /// Gibt die Masse an einer Station an den Kern; ein leeres Feld nimmt
    /// die Angabe zurück. Was sich nicht lesen lässt, ist rot umrandet, und
    /// es bleibt beim letzten Stand.
    private func apply(_ station: UInt32, _ text: String) {
        if text.trimmingCharacters(in: .whitespaces).isEmpty {
            model.setStationLoad(station, nil)
        } else if let value = Format.number(text), value >= 0 {
            model.setStationLoad(station, value)
        }
    }
}

extension LoadingVerdictView {
    /// Ein Zeichen je Urteil; an der Farbe allein soll es niemand ablesen
    /// müssen.
    var symbol: String {
        switch self {
        case .withinLimits: "checkmark.circle.fill"
        case .notice: "exclamationmark.circle.fill"
        case .problem: "xmark.octagon.fill"
        case .notAssessed: "questionmark.circle"
        }
    }

    var color: Color {
        switch self {
        case .withinLimits: .green
        case .notice: Design.caution
        case .problem: .red
        case .notAssessed: .secondary
        }
    }

    /// Hintergrund der Zeile: nur, wo der Pilot etwas tun muss.
    var background: Color? {
        switch self {
        case .notice: Design.caution.opacity(0.35)
        case .problem: Color.red.opacity(0.3)
        case .withinLimits, .notAssessed: nil
        }
    }
}

/// Die Hüllkurve mit den Punkten des Flugs: Schwerpunktlage nach rechts,
/// Masse nach oben. Gezeichnet wird, was der Kern nennt.
private struct EnvelopeChart: View {
    let loading: LoadingView
    @Environment(\.colorScheme) private var scheme

    private static let left: CGFloat = 50
    private static let bottom: CGFloat = 20
    private static let top: CGFloat = 16

    var body: some View {
        Canvas { context, size in
            let arms = loading.envelope.map(\.arm) + loading.points.map(\.arm)
            let weights = loading.envelope.map(\.mass) + loading.points.map(\.mass)
            guard let lowArm = arms.min(), let highArm = arms.max(),
                  let lowMass = weights.min(), let highMass = weights.max() else { return }
            // Ein Rand um alles, damit kein Punkt auf der Achse liegt.
            let armPad = max((highArm - lowArm) * 0.08, 0.0001)
            let massPad = max((highMass - lowMass) * 0.08, 0.5)
            let (minArm, maxArm) = (lowArm - armPad, highArm + armPad)
            let (minMass, maxMass) = (lowMass - massPad, highMass + massPad)
            let plot = CGRect(
                x: Self.left,
                y: Self.top,
                width: max(1, size.width - Self.left - 8),
                height: max(1, size.height - Self.top - Self.bottom)
            )
            let x = { (arm: Double) in plot.minX + plot.width * CGFloat((arm - minArm) / (maxArm - minArm)) }
            let y = { (mass: Double) in plot.maxY - plot.height * CGFloat((mass - minMass) / (maxMass - minMass)) }
            let ink = scheme == .dark ? Color.white : Color.black

            context.stroke(Path(plot), with: .color(ink.opacity(0.25)), lineWidth: 1)

            // Der zulässige Bereich.
            var area = Path()
            for (index, point) in loading.envelope.enumerated() {
                let place = CGPoint(x: x(point.arm), y: y(point.mass))
                if index == 0 { area.move(to: place) } else { area.addLine(to: place) }
            }
            area.closeSubpath()
            context.fill(area, with: .color(Color.green.opacity(0.18)))
            context.stroke(area, with: .color(Color.green), lineWidth: 2)

            // Die Achsen nennen die Grenzen der Hüllkurve.
            let envelopeArms = loading.envelope.map(\.arm)
            let envelopeMasses = loading.envelope.map(\.mass)
            for arm in [envelopeArms.min(), envelopeArms.max()].compactMap({ $0 }) {
                context.draw(
                    Text(Format.exact(arm)).font(.system(size: 11)).foregroundStyle(ink.opacity(0.7)),
                    at: CGPoint(x: x(arm), y: plot.maxY + 3),
                    anchor: .top
                )
            }
            for mass in [envelopeMasses.min(), envelopeMasses.max()].compactMap({ $0 }) {
                context.draw(
                    Text(Format.decimal(mass, 0)).font(.system(size: 11)).foregroundStyle(ink.opacity(0.7)),
                    at: CGPoint(x: plot.minX - 5, y: y(mass)),
                    anchor: .trailing
                )
            }
            context.draw(
                Text("\(loading.massUnit) · \(loading.armUnit)").font(.system(size: 10)).foregroundStyle(ink.opacity(0.6)),
                at: CGPoint(x: 2, y: plot.maxY + 4),
                anchor: .topLeading
            )

            // Der Weg des Schwerpunkts mit dem Verbrauch, dann die Punkte.
            if loading.points.count > 1 {
                var line = Path()
                for (index, point) in loading.points.sorted(by: { $0.mass < $1.mass }).enumerated() {
                    let place = CGPoint(x: x(point.arm), y: y(point.mass))
                    if index == 0 { line.move(to: place) } else { line.addLine(to: place) }
                }
                context.stroke(line, with: .color(ink.opacity(0.6)), style: StrokeStyle(lineWidth: 1.5, dash: [4, 4]))
            }
            // Abflug und Landung liegen oft dicht beieinander: Die Schrift rückt
            // so weit auseinander, dass keine Zeile die andere verdeckt. Die
            // Punkte selbst bleiben, wo der Kern sie nennt.
            let places = loading.points.map { CGPoint(x: x($0.arm), y: y($0.mass)) }
            let lineHeight: CGFloat = 15
            var labelY = places.map(\.y)
            let order = places.indices.sorted { places[$0].y < places[$1].y }
            for (rank, index) in order.enumerated() where rank > 0 {
                let above = labelY[order[rank - 1]]
                if labelY[index] - above < lineHeight { labelY[index] = above + lineHeight }
            }
            if let last = order.last {
                let overshoot = labelY[last] - (plot.maxY - lineHeight / 2)
                if overshoot > 0 { labelY = labelY.map { $0 - overshoot } }
            }
            for (index, point) in loading.points.enumerated() {
                let place = places[index]
                let color = point.outside ? Color.red : ink
                let dot = CGRect(x: place.x - 5, y: place.y - 5, width: 10, height: 10)
                context.fill(Path(ellipseIn: dot), with: .color(color))
                let right = place.x > plot.maxX - 110
                context.draw(
                    Text(point.label).font(.system(size: 12, weight: .bold)).foregroundStyle(color),
                    at: CGPoint(x: place.x + (right ? -8 : 8), y: labelY[index]),
                    anchor: right ? .trailing : .leading
                )
            }
        }
        .accessibilityLabel("Hüllkurve mit Masse und Schwerpunkt des Flugs")
    }
}
