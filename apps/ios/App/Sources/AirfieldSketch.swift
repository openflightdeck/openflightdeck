import OFDCore
import SwiftUI

/// Die Skizze eines Flugplatzes oben im Blatt „Flugplatz“ (UX-041): die
/// Pisten mit Richtung und Länge im richtigen Verhältnis, Norden oben, der
/// Wind als Pfeil und in Zahlen, die Piste gegen den Wind hervorgehoben.
/// Was sie zeigt, hat der Kern gerechnet und formuliert; hier wird nur
/// gezeichnet.
///
/// Die Skizze ist keine Anflugkarte, und sie sagt das. An dieser Stelle
/// kann später eine Sichtanflugkarte stehen: Der Block ist eine eigene
/// Zeile über allem anderen und kennt nur seinen eigenen Inhalt.
struct AirfieldSketchBlock: View {
    let sketch: AirfieldSketchView

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            if let missing = sketch.missing {
                // Ohne Pistendaten keine Skizze, sondern der Satz, was fehlt.
                Text(missing)
                    .font(.subheadline.weight(.semibold))
                windLines
            } else {
                ViewThatFits(in: .horizontal) {
                    HStack(alignment: .top, spacing: 14) {
                        AirfieldDrawing(sketch: sketch)
                            .frame(width: AirfieldDrawing.side, height: AirfieldDrawing.side)
                        // Die ideale Breite entscheidet, ob beides
                        // nebeneinander passt; der Text bricht um.
                        windLines
                            .frame(minWidth: 190, idealWidth: 230, maxWidth: .infinity, alignment: .leading)
                    }
                    VStack(alignment: .leading, spacing: 10) {
                        AirfieldDrawing(sketch: sketch)
                            .frame(width: AirfieldDrawing.side, height: AirfieldDrawing.side)
                            .frame(maxWidth: .infinity)
                        windLines
                    }
                }
            }
            footnotes
        }
        .listRowInsets(EdgeInsets(top: 8, leading: 14, bottom: 10, trailing: 14))
        .accessibilityElement(children: .combine)
    }

    /// Die Piste gegen den Wind, der Wind in Zahlen, woher er stammt und
    /// wie alt er ist, oder der Grund, warum etwas davon fehlt; darunter
    /// die Maße der Pisten.
    private var windLines: some View {
        VStack(alignment: .leading, spacing: 6) {
            if let into = sketch.intoWind {
                VStack(alignment: .leading, spacing: 2) {
                    Text(into.title)
                        .font(.headline)
                    Text(into.components)
                        .font(.subheadline.weight(.semibold))
                        .monospacedDigit()
                    if let gust = into.gust {
                        Text(gust)
                            .font(.subheadline)
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                }
            } else if let reason = sketch.intoWindMissing {
                Text(reason)
                    .font(.subheadline.weight(.semibold))
            }
            if let doubt = sketch.doubt {
                Label(doubt, systemImage: "exclamationmark.triangle.fill")
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(Design.caution)
            }
            if let wind = sketch.wind {
                VStack(alignment: .leading, spacing: 2) {
                    Text(wind.text)
                        .font(.subheadline)
                        .monospacedDigit()
                    // Kommt der Wind nicht vom Platz, steht das deutlich da.
                    if let elsewhere = wind.elsewhere {
                        Text(elsewhere)
                            .font(.subheadline.weight(.bold))
                            .foregroundStyle(Design.caution)
                    }
                    Text(wind.source)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                        .monospacedDigit()
                }
            } else if let reason = sketch.windMissing {
                Text(reason)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            // Die Maße der Pisten, wie die Skizze sie zeigt.
            VStack(alignment: .leading, spacing: 2) {
                ForEach(sketch.strips, id: \.self) { strip in
                    Text(strip.line)
                        .font(.subheadline.weight(.semibold))
                        .monospacedDigit()
                        .foregroundStyle(strip.closed ? Design.warning : Color.primary)
                }
            }
            .padding(.top, 2)
        }
        .fixedSize(horizontal: false, vertical: true)
    }

    /// Unter der Zeichnung: was die Skizze nicht weiß, die Quelle der
    /// Pistendaten und was die Skizze ist.
    private var footnotes: some View {
        VStack(alignment: .leading, spacing: 3) {
            ForEach(sketch.hints, id: \.self) { hint in
                Text(hint)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            Text(([sketch.runwaySource, sketch.caveat, sketch.authority].compactMap { $0 }).joined(separator: ". ") + ".")
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .fixedSize(horizontal: false, vertical: true)
    }
}

/// Die Zeichnung selbst: ein Kreis mit Norden oben, darin die Pisten, am
/// Rand der Pfeil des Winds.
private struct AirfieldDrawing: View {
    let sketch: AirfieldSketchView
    @Environment(\.colorScheme) private var scheme

    /// Seitenlänge der Zeichnung in Punkten.
    /// So bemessen, dass sie im niedrigsten Blatt ganz zu sehen ist.
    static let side: CGFloat = 164

    /// Der Kreis um die Zeichnung. Der Pfeil des Winds kommt von außen
    /// an ihn heran.
    private var ring: CGFloat { Self.side / 2 - 21 }
    /// So weit reichen die Pisten höchstens; dahinter stehen ihre
    /// Bezeichnungen, dann der Wind.
    private var reach: CGFloat { ring - 27 }

    var body: some View {
        Canvas { context, size in
            let centre = CGPoint(x: size.width / 2, y: size.height / 2 + 2)
            let scale = sketch.reachM > 0 ? reach / sketch.reachM : 1
            let place = { (point: SketchPointView) -> CGPoint in
                // Norden ist oben: Nach Norden geht es auf dem Bildschirm
                // nach oben.
                CGPoint(x: centre.x + point.eastM * scale, y: centre.y - point.northM * scale)
            }
            drawRing(&context, centre: centre)
            for strip in sketch.strips {
                drawStrip(&context, strip: strip, from: place(strip.from), to: place(strip.to), scale: scale)
            }
            if let from = sketch.wind?.fromTrueDeg {
                drawWind(&context, centre: centre, from: from)
            }
            // Die Bezeichnungen zuletzt, damit nichts sie verdeckt.
            for strip in sketch.strips {
                let middle = CGPoint(
                    x: (place(strip.from).x + place(strip.to).x) / 2,
                    y: (place(strip.from).y + place(strip.to).y) / 2
                )
                for end in strip.ends {
                    drawDesignator(
                        &context, end: end, at: place(end.threshold), stripMiddle: middle, centre: centre
                    )
                }
            }
        }
        .accessibilityHidden(true)
    }

    private var ink: Color { .primary }
    /// Der Pfeil des Winds: blau, nachts heller, damit er auf Schwarz steht.
    private var windColour: Color {
        scheme == .dark ? Color(red: 0.45, green: 0.68, blue: 1.0) : Design.notice
    }

    /// Der Kreis, und oben links der Nordpfeil: Norden ist oben.
    private func drawRing(_ context: inout GraphicsContext, centre: CGPoint) {
        let circle = Path(ellipseIn: CGRect(
            x: centre.x - ring, y: centre.y - ring, width: ring * 2, height: ring * 2
        ))
        context.stroke(circle, with: .color(ink.opacity(0.22)), lineWidth: 1)
        let x: CGFloat = 10
        var north = Path()
        north.move(to: CGPoint(x: x, y: 38))
        north.addLine(to: CGPoint(x: x, y: 20))
        north.move(to: CGPoint(x: x - 4, y: 25))
        north.addLine(to: CGPoint(x: x, y: 19))
        north.addLine(to: CGPoint(x: x + 4, y: 25))
        context.stroke(
            north, with: .color(ink.opacity(0.65)),
            style: StrokeStyle(lineWidth: 1.5, lineCap: .round, lineJoin: .round)
        )
        context.draw(
            Text("N").font(.system(size: 12, weight: .bold)).foregroundStyle(ink.opacity(0.75)),
            at: CGPoint(x: x, y: 9)
        )
    }

    /// Eine Piste: ein Band in der Farbe ihres Belags. Die Breite ist
    /// überhöht, sonst wäre sie nicht zu sehen; eine breitere Piste ist
    /// trotzdem breiter gezeichnet.
    private func drawStrip(
        _ context: inout GraphicsContext, strip: SketchStripView, from: CGPoint, to: CGPoint, scale: CGFloat
    ) {
        var line = Path()
        line.move(to: from)
        line.addLine(to: to)
        let width = min(max((strip.widthM ?? 20) * scale * 2.2, 5), 9)
        let colour: Color = switch strip.surface {
        case .paved: scheme == .dark ? Color(white: 0.80) : Color(white: 0.28)
        case .grass: Color(red: 0.24, green: 0.60, blue: 0.30)
        case .loose: Color(red: 0.66, green: 0.50, blue: 0.28)
        case .water: Color(red: 0.20, green: 0.50, blue: 0.85)
        case .unknown: Color(white: 0.55)
        }
        // Eine angenommene Länge und ein unbekannter Belag sind gestrichelt.
        let dashed = strip.lengthAssumed || strip.surface == .unknown
        context.stroke(
            line, with: .color(colour.opacity(strip.closed ? 0.35 : 1)),
            style: StrokeStyle(lineWidth: width, lineCap: .butt, dash: dashed ? [6, 4] : [])
        )
        if strip.surface == .paved, !strip.closed, !dashed {
            // Die Mittellinie einer befestigten Piste.
            context.stroke(
                line, with: .color(scheme == .dark ? Color.black.opacity(0.55) : Color.white.opacity(0.8)),
                style: StrokeStyle(lineWidth: 1, dash: [5, 5])
            )
        }
        if strip.closed {
            // Geschlossen: ein Kreuz auf der Mitte.
            let middle = CGPoint(x: (from.x + to.x) / 2, y: (from.y + to.y) / 2)
            var cross = Path()
            cross.move(to: CGPoint(x: middle.x - 6, y: middle.y - 6))
            cross.addLine(to: CGPoint(x: middle.x + 6, y: middle.y + 6))
            cross.move(to: CGPoint(x: middle.x - 6, y: middle.y + 6))
            cross.addLine(to: CGPoint(x: middle.x + 6, y: middle.y - 6))
            context.stroke(cross, with: .color(Design.warning), lineWidth: 2.5)
        }
    }

    /// Die Bezeichnung an einem Ende, außen vor der Piste. Das Ende gegen
    /// den Wind ist ein dunkles Feld wie ein gewählter Knopf.
    private func drawDesignator(
        _ context: inout GraphicsContext, end: SketchEndView, at threshold: CGPoint, stripMiddle: CGPoint,
        centre: CGPoint
    ) {
        // Von der Mitte der Piste nach außen.
        var dx = threshold.x - stripMiddle.x
        var dy = threshold.y - stripMiddle.y
        let length = max(hypot(dx, dy), 0.001)
        dx /= length
        dy /= length
        // Bei parallelen Pisten dazu von der Mitte der Zeichnung weg, damit
        // die Bezeichnungen nebeneinander Platz haben.
        var sx = stripMiddle.x - centre.x
        var sy = stripMiddle.y - centre.y
        let aside = hypot(sx, sy)
        if aside > 1 {
            sx /= aside
            sy /= aside
        } else {
            sx = 0
            sy = 0
        }
        let point = CGPoint(x: threshold.x + dx * 15 + sx * 6, y: threshold.y + dy * 12 + sy * 6)
        let weight: Font.Weight = end.intoWind ? .heavy : .semibold
        let colour: Color = end.intoWind ? Design.onSelected : (end.doubtful ? Design.caution : ink)
        let text = context.resolve(
            Text(end.designator).font(.system(size: 13, weight: weight).monospacedDigit()).foregroundStyle(colour)
        )
        if end.intoWind {
            let size = text.measure(in: CGSize(width: 80, height: 30))
            let field = CGRect(
                x: point.x - size.width / 2 - 5, y: point.y - size.height / 2 - 2,
                width: size.width + 10, height: size.height + 4
            )
            context.fill(Path(roundedRect: field, cornerRadius: 6), with: .color(Design.selected))
        }
        context.draw(text, at: point)
    }

    /// Der Wind: ein Pfeil vom Rand zur Mitte hin, aus der Richtung, aus
    /// der er weht.
    private func drawWind(_ context: inout GraphicsContext, centre: CGPoint, from degrees: Double) {
        let angle = degrees * .pi / 180
        // Einheitsvektor zur Richtung, aus der der Wind kommt.
        let ux = sin(angle)
        let uy = -cos(angle)
        let tail = CGPoint(x: centre.x + ux * (ring + 19), y: centre.y + uy * (ring + 19))
        let tip = CGPoint(x: centre.x + ux * (ring - 4), y: centre.y + uy * (ring - 4))
        var shaft = Path()
        shaft.move(to: tail)
        shaft.addLine(to: CGPoint(x: tip.x + ux * 8, y: tip.y + uy * 8))
        context.stroke(shaft, with: .color(windColour), style: StrokeStyle(lineWidth: 4, lineCap: .round))
        // Die Spitze, quer zum Schaft.
        let px = -uy
        let py = ux
        var head = Path()
        head.move(to: tip)
        head.addLine(to: CGPoint(x: tip.x + ux * 12 + px * 7, y: tip.y + uy * 12 + py * 7))
        head.addLine(to: CGPoint(x: tip.x + ux * 12 - px * 7, y: tip.y + uy * 12 - py * 7))
        head.closeSubpath()
        context.fill(head, with: .color(windColour))
    }
}
