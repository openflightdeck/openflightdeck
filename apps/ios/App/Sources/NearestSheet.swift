import OFDCore
import SwiftUI

/// Warum es gerade keine Liste der nächsten Flugplätze gibt.
struct NearestUnavailable: Error {
    let reason: String
}

/// Die nächsten Flugplätze zur eigenen Position, als Inhalt eines Blatts
/// (UX-030). „Direct-To“ in einer Zeile führt geradewegs dorthin: vom
/// Kartenbild aus zwei Tipps (FLT-002); ein Tipp auf die Zeile selbst tut
/// dasselbe. Die Zeilen sind so hoch, dass sie sich auch bei Turbulenz
/// treffen lassen. „Info“ öffnet das Blatt des Flugplatzes darüber.
struct NearestContent: View {
    let model: AppModel

    var body: some View {
        Group {
            switch model.nearest {
            case .failure(let unavailable):
                ContentUnavailableView(
                    "Keine eigene Position",
                    systemImage: "location.slash",
                    description: Text("Die nächsten Flugplätze gibt es nur mit gültiger Position. (\(unavailable.reason))")
                )
            case .success(let airports):
                List {
                    Section {
                        ForEach(airports, id: \.key) { airport in
                            NearestRow(airport: airport) {
                                if model.directTo(.record(key: airport.key)) { model.closeSheets() }
                            } info: {
                                model.openSheet(.airport(key: airport.key))
                            }
                        }
                    } footer: {
                        Text("Ohne geschlossene Plätze, Hubschrauberlandeplätze und Wasserflugplätze. Peilung missweisend, Zeit bei der aktuellen Geschwindigkeit über Grund.")
                    }
                }
                .sheetList()
            }
        }
        // Im Flug wandert die Position; die Liste hält alle fünf Sekunden
        // Schritt, solange sie zu sehen ist.
        .task {
            while !Task.isCancelled {
                model.refreshNearest()
                try? await Task.sleep(for: .seconds(5))
            }
        }
    }
}

private struct NearestRow: View {
    let airport: NearbyAirportView
    let direct: () -> Void
    let info: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            Button(action: direct) {
                HStack(alignment: .center, spacing: 14) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text([airport.icao, airport.name].compactMap { $0 }.joined(separator: "  "))
                            .font(.system(size: 21, weight: .bold))
                            .lineLimit(1)
                            .minimumScaleFactor(0.7)
                        Text(details)
                            .font(.system(size: 15))
                            .foregroundStyle(.secondary)
                            .lineLimit(2)
                            .minimumScaleFactor(0.8)
                    }
                    Spacer(minLength: 0)
                    VStack(alignment: .trailing, spacing: 3) {
                        Text(Format.nauticalMiles(airport.distanceNm))
                            .font(.system(size: 21, weight: .bold))
                            .monospacedDigit()
                        Text(way)
                            .font(.system(size: 16))
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                }
                .frame(maxWidth: .infinity, minHeight: Design.touch, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            // Gesprochen nennt die Zeile den Platz mit Entfernung und
            // Richtung; was der Tipp tut, sagt der Hinweis.
            .accessibilityElement(children: .ignore)
            .accessibilityAddTraits(.isButton)
            .accessibilityLabel(
                [airport.icao, airport.name, Format.nauticalMiles(airport.distanceNm), way, details]
                    .compactMap { $0 }.joined(separator: ", ")
            )
            .accessibilityHint(Design.words.directTo)
            WordButton("Info", spoken: "Flugplatzinfos \(airport.icao ?? airport.name)", action: info)
            WordButton(
                Design.words.directTo, prominent: true,
                spoken: "Direct-To \(airport.icao ?? airport.name)", action: direct
            )
        }
        // Die Zeile ist schon so hoch wie ein Feld: ohne den Rand der Liste
        // passen mehr Plätze ins Blatt.
        .listRowInsets(EdgeInsets(top: 2, leading: 16, bottom: 2, trailing: 16))
    }

    private var details: String {
        var parts = [airport.kind]
        if let length = airport.longestRunwayM {
            var runway = String(format: "%.0f m", length)
            if let surface = airport.longestRunwaySurface { runway += " \(surface)" }
            parts.append(runway)
        }
        if let frequency = airport.primaryFrequency { parts.append(frequency) }
        return parts.joined(separator: " · ")
    }

    private var way: String {
        var text: String
        if let magnetic = airport.bearingMagneticDeg {
            text = Format.degrees(magnetic) + " mw"
        } else {
            text = Format.degrees(airport.bearingTrueDeg) + " rw"
        }
        if let time = airport.timeS { text += " · " + Format.flightTime(time) }
        return text
    }
}
