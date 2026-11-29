import OFDCore
import SwiftUI

/// Die Liste der nächsten Flugplätze, wie sie beim Öffnen stand.
struct NearestList: Identifiable {
    struct Unavailable: Error {
        let reason: String
    }

    let id = UUID()
    var airports: Result<[NearbyAirportView], Unavailable>
}

/// Die nächsten Flugplätze zur eigenen Position. Ein Tipp auf eine Zeile ist
/// Direct-To dorthin: vom Kartenbild aus zwei Tipps (FLT-002). Die Zeilen
/// sind so hoch, dass sie sich auch bei Turbulenz treffen lassen.
struct NearestSheet: View {
    let model: AppModel
    @State var list: NearestList
    /// Die geöffneten Flugplatzinfos.
    @State private var path: [PointKeyView] = []
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack(path: $path) {
            Group {
                switch list.airports {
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
                                    if model.directTo(.record(key: airport.key)) { dismiss() }
                                } info: {
                                    path.append(airport.key)
                                }
                            }
                        } footer: {
                            Text("Tippen: Direct-To. Ohne geschlossene Plätze, Hubschrauberlandeplätze und Wasserflugplätze. Peilung missweisend, Zeit bei der aktuellen Geschwindigkeit über Grund.")
                        }
                    }
                    .listStyle(.plain)
                }
            }
            .navigationTitle("Nächste Flugplätze")
            .navigationBarTitleDisplayMode(.inline)
            .navigationDestination(for: PointKeyView.self) { key in
                AirportLoader(model: model, key: key) { dismiss() }
            }
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen") { dismiss() }
                }
            }
            // Im Flug wandert die Position; die Liste hält alle fünf
            // Sekunden Schritt, solange sie offen ist.
            .task {
                while !Task.isCancelled {
                    try? await Task.sleep(for: .seconds(5))
                    if path.isEmpty { list = NearestList(airports: model.loadNearest()) }
                }
            }
        }
    }
}

private struct NearestRow: View {
    let airport: NearbyAirportView
    let direct: () -> Void
    let info: () -> Void

    var body: some View {
        HStack(spacing: 4) {
            Button(action: direct) {
                HStack(alignment: .center, spacing: 14) {
                    VStack(alignment: .leading, spacing: 3) {
                        Text([airport.icao, airport.name].compactMap { $0 }.joined(separator: "  "))
                            .font(.system(size: 21, weight: .bold))
                            .lineLimit(1)
                            .minimumScaleFactor(0.7)
                        Text(details)
                            .font(.system(size: 16))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .minimumScaleFactor(0.7)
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
            .accessibilityLabel("Direct-To \(airport.icao ?? airport.name)")
            Button(action: info) {
                Image(systemName: "info.circle")
                    .font(.system(size: 24))
                    .frame(width: 52, height: Design.touch)
            }
            .buttonStyle(.borderless)
            .accessibilityLabel("Flugplatzinfos \(airport.icao ?? airport.name)")
        }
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
