import OFDCore
import SwiftUI

/// Macht die Auskunft zu einem Flugplatz für `sheet(item:)` unterscheidbar.
extension AirportDetailView: @retroactive Identifiable {
    public var id: String { key.recordId }
}

/// Flugplatzinfos als eigenes Blatt.
struct AirportSheet: View {
    let model: AppModel
    let airport: AirportDetailView
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            AirportDetail(model: model, airport: airport) { dismiss() }
                .toolbar {
                    ToolbarItem(placement: .cancellationAction) {
                        Button("Schließen") { dismiss() }
                    }
                }
        }
    }
}

/// Holt die Flugplatzinfos zu einer Bezeichnung, wenn sie aus einer Liste
/// heraus geöffnet werden.
struct AirportLoader: View {
    let model: AppModel
    let key: PointKeyView
    /// Schließt nach Direct-To oder „Zur Route“ das Blatt, aus dem die
    /// Auskunft geöffnet wurde.
    let done: () -> Void

    var body: some View {
        if let airport = model.airportDetail(key) {
            AirportDetail(model: model, airport: airport, done: done)
        } else {
            ContentUnavailableView("Flugplatz nicht in den Daten", systemImage: "questionmark.circle")
        }
    }
}

/// Was die Daten über einen Flugplatz sagen: Höhe, Pisten, Frequenzen
/// (APT-001). Dazu Direct-To und „Zur Route“.
struct AirportDetail: View {
    let model: AppModel
    let airport: AirportDetailView
    /// Schließt die Ansicht nach einer Aktion.
    let done: () -> Void

    var body: some View {
        List {
            Section {
                LabeledContent("Art", value: airport.kind)
                if let feet = airport.elevationFt, let meters = airport.elevationM {
                    LabeledContent("Platzhöhe", value: String(format: "%.0f ft (%.0f m)", feet, meters))
                } else {
                    LabeledContent("Platzhöhe", value: "nicht in den Daten")
                }
                if airport.ppr {
                    Label("Vorherige Genehmigung nötig (PPR)", systemImage: "exclamationmark.circle")
                }
                if airport.privateUse {
                    Label("Privatplatz", systemImage: "lock")
                }
                // Direct-To im Flug, „Zur Route“ beim Planen.
                let content = model.hud.phase.content
                if content.directTo || content.routeEditing {
                    HStack(spacing: 12) {
                        if content.directTo {
                            Button {
                                if model.directTo(.record(key: airport.key)) { done() }
                            } label: {
                                Label("Direct-To", systemImage: "arrow.up.right")
                                    .frame(maxWidth: .infinity, minHeight: 44)
                            }
                            .buttonStyle(.borderedProminent)
                        }
                        if content.routeEditing {
                            Button {
                                model.appendWaypoint(.record(key: airport.key))
                                done()
                            } label: {
                                Label("Zur Route", systemImage: "plus")
                                    .frame(maxWidth: .infinity, minHeight: 44)
                            }
                            .buttonStyle(.borderedProminent)
                        }
                    }
                    .font(.headline)
                }
            }

            Section("Pisten") {
                if airport.runways.isEmpty {
                    Text("Keine Piste in den Daten.")
                        .foregroundStyle(.secondary)
                }
                ForEach(airport.runways, id: \.self) { runway in
                    HStack(alignment: .firstTextBaseline, spacing: 14) {
                        Text(runway.designator)
                            .font(.title3.weight(.bold))
                            .monospacedDigit()
                            .frame(width: 52, alignment: .leading)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(dimensions(runway))
                                .font(.body.weight(.semibold))
                                .monospacedDigit()
                            if !runway.status.isEmpty {
                                Text(runway.status)
                                    .font(.subheadline.weight(.bold))
                                    .foregroundStyle(.red)
                            }
                        }
                        Spacer()
                        if let heading = runway.headingTrueDeg {
                            Text("\(Format.degrees(heading)) rw")
                                .font(.subheadline)
                                .monospacedDigit()
                                .foregroundStyle(.secondary)
                        }
                    }
                }
            }

            Section("Frequenzen") {
                if airport.frequencies.isEmpty {
                    Text("Keine Frequenz in den Daten.")
                        .foregroundStyle(.secondary)
                }
                ForEach(airport.frequencies, id: \.self) { frequency in
                    HStack(alignment: .firstTextBaseline) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(frequency.name.isEmpty ? frequency.kind : frequency.name)
                                .font(.body.weight(frequency.primary ? .bold : .regular))
                            Text(frequency.primary ? "\(frequency.kind) · Hauptfrequenz" : frequency.kind)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                        Spacer()
                        Text(frequency.frequency)
                            .font(.title3.weight(.semibold))
                            .monospacedDigit()
                    }
                }
            }

            Section {
                Text("Die Platzrunde steht nicht in den Daten. Maßgeblich sind das Luftfahrthandbuch (AIP) und die Sichtanflugkarte.")
                    .font(.subheadline)
            } header: {
                Text("Platzrunde")
            }

            Section("Daten") {
                Text("\(airport.origin) · \(airport.data)")
                    .font(.caption)
                Text("Entwicklungsstand. Nicht für die Navigation.")
                    .font(.caption.weight(.semibold))
            }
        }
        .navigationTitle([airport.icao, airport.name].compactMap { $0 }.joined(separator: "  "))
        .navigationBarTitleDisplayMode(.inline)
    }

    private func dimensions(_ runway: RunwayView) -> String {
        var parts: [String] = []
        switch (runway.lengthM, runway.widthM) {
        case let (length?, width?): parts.append(String(format: "%.0f × %.0f m", length, width))
        case let (length?, nil): parts.append(String(format: "%.0f m", length))
        default: parts.append("Länge nicht in den Daten")
        }
        parts.append(runway.surface)
        return parts.joined(separator: " · ")
    }
}
