import OFDCore
import SwiftUI

/// Das Höhenprofil als Band unter der Karte (PRF-001, PRF-002): Gelände, die
/// Lufträume, vor denen gewarnt werden kann, die eigene oder die geplante
/// Höhe, mit Steig- und Sinkflug, wenn das Flugzeug sie nennt, und die
/// Wegpunkte. Gerechnet ist alles im Kern; hier wird gezeichnet.
///
/// Schmal zeigt das Band nur die Zeichnung, ohne Achsen. Ausgeklappt kommen
/// Achsen, Beschriftung, der geringste Abstand zum Gelände und die Quelle
/// des Geländes dazu.
struct ProfileBand: View {
    let profile: ProfileView?
    /// Warum es gerade kein Profil gibt.
    let problem: String?
    let expanded: Bool
    let toggle: () -> Void

    var body: some View {
        HStack(spacing: 0) {
            Group {
                if let profile {
                    if expanded { open(profile) } else { slim(profile) }
                } else {
                    Text(problem ?? "Kein Profil.")
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                        .minimumScaleFactor(0.8)
                        .padding(.horizontal, 14)
                        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
                }
            }
            Rectangle().fill(Design.outline).frame(width: 1)
            Button(action: toggle) {
                Image(systemName: expanded ? "chevron.down" : "chevron.up")
                    .font(.system(size: 20, weight: .bold))
                    .frame(width: Design.touch)
                    .frame(maxHeight: .infinity, alignment: expanded ? .top : .center)
                    .padding(.top, expanded ? 20 : 0)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel(expanded ? "Höhenprofil einklappen" : "Höhenprofil ausklappen")
        }
        .frame(height: expanded ? Design.bandOpenHeight : Design.bandHeight)
        // Das Band schließt mit dem unteren Rand des Bildschirms ab und
        // reicht über die ganze Breite.
        .background(Design.surface.ignoresSafeArea(edges: [.bottom, .horizontal]))
        .overlay(alignment: .top) {
            Rectangle().fill(Design.outline).frame(height: 1).ignoresSafeArea(edges: .horizontal)
        }
    }

    /// Die schmale Form: nur die Zeichnung. Liegt das Gelände über der
    /// Flughöhe, steht das auch hier da.
    private func slim(_ profile: ProfileView) -> some View {
        ProfileChart(profile: profile, slim: true)
            .padding(.horizontal, 8)
            .padding(.vertical, 5)
            .overlay(alignment: .topLeading) {
                if profile.belowMinimum {
                    Text(summary(profile))
                        .font(.system(size: 13, weight: .bold))
                        .monospacedDigit()
                        .foregroundStyle(.white)
                        .padding(.horizontal, 8)
                        .padding(.vertical, 2)
                        .background(Design.warning, in: RoundedRectangle(cornerRadius: 6))
                        .padding(6)
                }
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel("\(title). \(summary(profile))")
    }

    private func open(_ profile: ProfileView) -> some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Text(title)
                    .font(.system(size: 14, weight: .bold))
                Text(summary(profile))
                    .font(.system(size: 13, weight: .semibold))
                    .monospacedDigit()
                    .foregroundStyle(profile.belowMinimum ? Design.warning : Color.primary)
            }
            .lineLimit(1)
            .minimumScaleFactor(0.6)
            ProfileChart(profile: profile, slim: false)
            Text(footnote(profile))
                .font(.system(size: 11))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 8)
    }

    private var title: String {
        switch profile?.kind {
        case .route: "Höhenprofil der Route"
        case .routeAhead: "Höhenprofil voraus auf der Route"
        case .trackAhead: "Höhenprofil voraus auf Kurs"
        case nil: "Höhenprofil"
        }
    }

    private func summary(_ profile: ProfileView) -> String {
        guard let clearance = profile.clearanceFt, let at = profile.clearanceAtNm else {
            return profile.terrain.isEmpty ? "ohne Gelände" : ""
        }
        let feet = Int((clearance / 10).rounded() * 10)
        let basis = profile.ownAltitudeFt == nil ? "geplanter Höhe" : "jetziger Höhe"
        if clearance < 0 {
            return "Gelände \(-feet) ft ÜBER \(basis) bei \(Format.nauticalMiles(at))"
        }
        return "Geringster Abstand zum Gelände \(feet) ft bei \(Format.nauticalMiles(at)) (\(basis))"
    }

    private func footnote(_ profile: ProfileView) -> String {
        var parts = profile.notes
        if let source = profile.terrainSource { parts.append("Gelände: \(source)") }
        parts.append(profile.data)
        return parts.joined(separator: " · ")
    }
}

/// Die Zeichnung: Strecke nach rechts, Höhe nach oben.
private struct ProfileChart: View {
    let profile: ProfileView
    /// Die schmale Form des Bands: ohne Achsen und ohne Beschriftung.
    let slim: Bool
    @Environment(\.colorScheme) private var scheme

    /// Platz links für die Höhen und unten für die Strecke.
    private static let left: CGFloat = 46
    private static let bottom: CGFloat = 18
    private static let top: CGFloat = 16

    var body: some View {
        Canvas { context, size in
            let plot = slim
                ? CGRect(x: 0, y: 2, width: max(1, size.width), height: max(1, size.height - 4))
                : CGRect(
                    x: Self.left,
                    y: Self.top,
                    width: max(1, size.width - Self.left - 6),
                    height: max(1, size.height - Self.top - Self.bottom)
                )
            let length = max(profile.lengthNm, 0.01)
            let ceiling = max(profile.topFt, 1000)
            let x = { (nm: Double) in plot.minX + plot.width * CGFloat(min(max(nm / length, 0), 1)) }
            let y = { (feet: Double) in plot.maxY - plot.height * CGFloat(min(max(feet / ceiling, 0), 1)) }
            let ink = scheme == .dark ? Color.white : Color.black

            // Höhenlinien alle 1000 ft, bei hohen Profilen alle 2000 ft.
            let step = ceiling > 8000 ? 2000.0 : 1000.0
            var level = 0.0
            while level <= ceiling {
                var line = Path()
                line.move(to: CGPoint(x: plot.minX, y: y(level)))
                line.addLine(to: CGPoint(x: plot.maxX, y: y(level)))
                context.stroke(line, with: .color(ink.opacity(level == 0 ? 0.5 : 0.12)), lineWidth: 1)
                if !slim { context.draw(
                    Text(verbatim: String(Int(level))).font(.system(size: 11)).foregroundStyle(ink.opacity(0.7)),
                    at: CGPoint(x: plot.minX - 5, y: y(level)),
                    anchor: .trailing
                ) }
                level += step
            }
            if !slim {
                context.draw(
                    Text("ft · NM").font(.system(size: 10)).foregroundStyle(ink.opacity(0.6)),
                    at: CGPoint(x: 2, y: plot.maxY + 4),
                    anchor: .topLeading
                )
            }

            // Lufträume: die schwächste Stufe zuerst, damit die stärkste
            // oben liegt.
            let ordered = profile.airspaces.sorted { rank($0.level) < rank($1.level) }
            for airspace in ordered {
                let color = airspace.level.color
                // Was die geplante Flughöhe nicht berührt, tritt zurück.
                let untouched = airspace.altitude == .below || airspace.altitude == .above
                let fill = untouched ? 0.10 : (airspace.level == .notice ? 0.12 : 0.26)
                var labelled = false
                for area in airspace.boxes {
                    let lower = area.lowerFt ?? 0
                    let upper = min(area.upperFt ?? ceiling, ceiling)
                    guard upper > lower, lower < ceiling else { continue }
                    let rect = CGRect(
                        x: x(area.fromNm),
                        y: y(upper),
                        width: max(1, x(area.toNm) - x(area.fromNm)),
                        height: max(1, y(lower) - y(upper))
                    )
                    context.fill(Path(rect), with: .color(color.opacity(fill)))
                    context.stroke(Path(rect), with: .color(color.opacity(untouched ? 0.45 : 0.95)), lineWidth: 1.5)
                    if !slim, !labelled, rect.width > 70, rect.height > 14 {
                        labelled = true
                        context.draw(
                            Text(airspace.title)
                                .font(.system(size: 11, weight: .bold))
                                .foregroundStyle(ink.opacity(0.9)),
                            at: CGPoint(x: rect.minX + 4, y: rect.minY + 2),
                            anchor: .topLeading
                        )
                    }
                }
            }

            // Gelände: erst die Höhe mit Zuschlag als Saum, dann das Gelände.
            for column in profile.terrain {
                guard let terrain = column.terrainFt else {
                    // Keine Daten: schraffiert statt leer, damit die Lücke
                    // nicht wie flaches Land aussieht.
                    let rect = CGRect(x: x(column.fromNm), y: plot.minY, width: x(column.toNm) - x(column.fromNm) + 0.5, height: plot.height)
                    context.fill(Path(rect), with: .color(ink.opacity(0.06)))
                    continue
                }
                let left = x(column.fromNm)
                let width = x(column.toNm) - left + 0.5
                if let safe = column.safeFt, safe > terrain {
                    let rect = CGRect(x: left, y: y(safe), width: width, height: y(terrain) - y(safe))
                    context.fill(Path(rect), with: .color(Color(red: 0.75, green: 0.35, blue: 0.1).opacity(0.55)))
                }
                let rect = CGRect(x: left, y: y(terrain), width: width, height: plot.maxY - y(terrain))
                context.fill(Path(rect), with: .color(Color(red: 0.36, green: 0.44, blue: 0.24)))
            }

            // Die tiefste mögliche Höhe im Steig- und Sinkflug.
            if profile.lowest.count > 1 {
                var line = Path()
                for (index, point) in profile.lowest.enumerated() {
                    let place = CGPoint(x: x(point.distanceNm), y: y(point.altitudeFt))
                    if index == 0 { line.move(to: place) } else { line.addLine(to: place) }
                }
                context.stroke(line, with: .color(Design.route.opacity(0.7)), style: StrokeStyle(lineWidth: 1.5, dash: [3, 4]))
            }
            // Der geplante Höhenverlauf mit Steig- und Sinkflug aus dem
            // Flugzeugprofil (ACFT-002); ohne ihn die geplante Flughöhe als
            // waagerechte Linie.
            if profile.planned.count > 1 {
                var line = Path()
                for (index, point) in profile.planned.enumerated() {
                    let place = CGPoint(x: x(point.distanceNm), y: y(point.altitudeFt))
                    if index == 0 { line.move(to: place) } else { line.addLine(to: place) }
                }
                context.stroke(line, with: .color(Design.route), style: StrokeStyle(lineWidth: 2.5, dash: [9, 5]))
            } else if let cruise = profile.cruiseFt {
                var line = Path()
                line.move(to: CGPoint(x: plot.minX, y: y(cruise)))
                line.addLine(to: CGPoint(x: plot.maxX, y: y(cruise)))
                context.stroke(line, with: .color(Design.route), style: StrokeStyle(lineWidth: 2.5, dash: [9, 5]))
            }
            // Die eigene Höhe: ein Flugzeug am linken Rand und die Linie, auf
            // der es waagerecht weiterginge.
            if let own = profile.ownAltitudeFt {
                var line = Path()
                line.move(to: CGPoint(x: plot.minX, y: y(own)))
                line.addLine(to: CGPoint(x: plot.maxX, y: y(own)))
                context.stroke(line, with: .color(ink), lineWidth: 2)
                var nose = Path()
                nose.move(to: CGPoint(x: plot.minX + 14, y: y(own)))
                nose.addLine(to: CGPoint(x: plot.minX, y: y(own) - 7))
                nose.addLine(to: CGPoint(x: plot.minX, y: y(own) + 7))
                nose.closeSubpath()
                context.fill(nose, with: .color(ink))
            }

            // Wegpunkte.
            for waypoint in profile.waypoints {
                let place = x(waypoint.distanceNm)
                var line = Path()
                line.move(to: CGPoint(x: place, y: plot.minY))
                line.addLine(to: CGPoint(x: place, y: plot.maxY))
                context.stroke(line, with: .color(Design.route.opacity(0.55)), lineWidth: 1)
                let right = place > plot.maxX - 60
                if !slim { context.draw(
                    Text(waypoint.name)
                        .font(.system(size: 11, weight: .bold))
                        .foregroundStyle(Design.route),
                    at: CGPoint(x: place + (right ? -3 : 3), y: plot.minY - 14),
                    anchor: right ? .topTrailing : .topLeading
                ) }
            }

            // Strecke in Seemeilen.
            let stride = niceStep(length)
            var mark = 0.0
            while !slim, mark <= length + 0.001 {
                context.draw(
                    Text(Format.decimal(mark, stride < 1 ? 1 : 0))
                        .font(.system(size: 11))
                        .foregroundStyle(ink.opacity(0.7)),
                    at: CGPoint(x: x(mark), y: plot.maxY + 3),
                    anchor: .top
                )
                mark += stride
            }
        }
        .accessibilityLabel("Höhenprofil")
    }

    private func rank(_ level: AlertLevelView) -> Int {
        switch level {
        case .notice: 0
        case .caution: 1
        case .warning: 2
        }
    }

    /// Abstand der Marken an der Streckenachse: fünf bis zehn Marken.
    private func niceStep(_ length: Double) -> Double {
        for step in [0.5, 1, 2, 5, 10, 20, 50, 100] where length / step <= 10 {
            return step
        }
        return 200
    }
}
