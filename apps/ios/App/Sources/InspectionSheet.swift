import OFDCore
import SwiftUI

/// Macht die Auskunft für `sheet(item:)` unterscheidbar: Jeder Ort ist ein
/// eigenes Blatt.
struct IdentifiedInspection: Identifiable {
    let view: InspectionView
    var id: String { "\(view.lat),\(view.lon)" }
}

/// „Was ist hier“: Lufträume mit Grenzen, Flugplätze, Weg von der eigenen
/// Position und Gelände am angetippten Ort.
struct InspectionSheet: View {
    let model: AppModel
    let inspection: InspectionView

    /// Wohin Direct-To und „Zur Route“ führen: zum benannten Punkt unter dem
    /// Finger, sonst zum angetippten Ort.
    private var target: WaypointInput {
        if let point = inspection.point { return .record(key: point.key) }
        return .position(lat: inspection.lat, lon: inspection.lon)
    }

    /// Ein Luftraum der Auskunft; ein Tipp lässt ihn auf der Karte
    /// aufleuchten (PLN-009).
    private func airspaceRow(_ airspace: AirspaceView) -> some View {
        Button {
            model.focus(.airspace(source: airspace.source, recordId: airspace.recordId))
        } label: {
            AirspaceRow(airspace: airspace)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    if let point = inspection.point {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(point.title)
                                .font(.headline)
                            Text(point.subtitle)
                                .font(.subheadline)
                            Text(point.origin)
                                .font(.caption)
                                .foregroundStyle(.secondary)
                        }
                    }
                    // Direct-To im Flug, „Zur Route“ beim Planen: Was der
                    // Bereich vorsieht, sagt der Kern.
                    let content = model.hud.phase.content
                    if content.directTo || content.routeEditing {
                        HStack(spacing: 12) {
                            if content.directTo {
                                Button {
                                    if model.directTo(target) { model.clearInspection() }
                                } label: {
                                    Label("Direct-To", systemImage: "arrow.up.right")
                                        .frame(maxWidth: .infinity, minHeight: 44)
                                }
                                .buttonStyle(.borderedProminent)
                            }
                            if content.routeEditing {
                                Button {
                                    model.appendWaypoint(target)
                                    model.clearInspection()
                                } label: {
                                    Label("Zur Route", systemImage: "plus")
                                        .frame(maxWidth: .infinity, minHeight: 44)
                                }
                                .buttonStyle(.borderedProminent)
                            }
                        }
                        .font(.headline)
                    } else if inspection.point == nil {
                        Text("\(decimal(abs(inspection.lat), 4))° \(inspection.lat >= 0 ? "N" : "S"), \(decimal(abs(inspection.lon), 4))° \(inspection.lon >= 0 ? "O" : "W")")
                            .font(.subheadline)
                            .monospacedDigit()
                    }
                } header: {
                    Text(inspection.point == nil ? "Dieser Ort" : "Punkt")
                }

                if let way = inspection.fromOwnship {
                    Section("Von der eigenen Position") {
                        LabeledContent("Entfernung", value: "\(decimal(way.distanceNm, 1)) NM")
                        LabeledContent("Peilung", value: bearing(way))
                        if let time = way.timeS {
                            LabeledContent("Flugzeit bei aktueller Geschwindigkeit", value: duration(time))
                        }
                    }
                }

                if !inspection.airports.isEmpty {
                    Section("Flugplatz") {
                        ForEach(inspection.airports, id: \.self) { airport in
                            // Pisten und Frequenzen stehen eine Ebene tiefer.
                            NavigationLink(value: airport.key) {
                                VStack(alignment: .leading, spacing: 3) {
                                    Text([airport.icao, airport.name].compactMap { $0 }.joined(separator: "  "))
                                        .font(.headline)
                                    Text(airportLine(airport))
                                        .font(.subheadline)
                                    Text(airport.origin)
                                        .font(.caption)
                                        .foregroundStyle(.secondary)
                                }
                            }
                        }
                    }
                }

                let local = inspection.airspaces.filter { !$0.wideArea }
                let wide = inspection.airspaces.filter(\.wideArea)
                Section {
                    if local.isEmpty {
                        Text("Hier liegt kein Luftraum aus den Daten.")
                            .foregroundStyle(.secondary)
                    }
                    ForEach(local, id: \.self) { airspace in airspaceRow(airspace) }
                } header: {
                    Text("Lufträume")
                } footer: {
                    Text("Tippen lässt den Luftraum auf der Karte aufleuchten. Aufgeführt ist jeder Luftraum, in dessen seitlicher Grenze der Ort liegt, unabhängig von der Flughöhe.")
                }
                if !wide.isEmpty {
                    Section("Großräumig") {
                        ForEach(wide, id: \.self) { airspace in airspaceRow(airspace) }
                    }
                }

                if !inspection.notams.isEmpty {
                    Section {
                        ForEach(inspection.notams, id: \.key) { notam in
                            NotamRow(notam: notam)
                        }
                    } header: {
                        Text("NOTAMs an diesem Ort")
                    } footer: {
                        Text("NOTAMs, deren Gebiet hier liegt und die in den nächsten 24 Stunden gelten. NOTAMs zu einem Flugplatz stehen beim Flugplatz, NOTAMs für ein ganzes Gebiet bei den NOTAMs zum Flug. \(inspection.notamSource ?? ""). Ersetzt keine Flugberatung.")
                    }
                }

                if let terrain = inspection.terrain {
                    Section("Gelände") {
                        LabeledContent(
                            "Höhe",
                            value: String(format: "%.0f ft (%.0f m)", terrain.elevationFt, terrain.elevationM)
                        )
                        Text(terrain.origin)
                            .font(.caption)
                            .foregroundStyle(.secondary)
                    }
                }

                Section("Daten") {
                    Text(inspection.data)
                        .font(.caption)
                    Text("Entwicklungsstand. Nicht für die Navigation.")
                        .font(.caption.weight(.semibold))
                }
            }
            .navigationTitle(coordinates)
            .navigationBarTitleDisplayMode(.inline)
            .navigationDestination(for: PointKeyView.self) { key in
                AirportLoader(model: model, key: key) { model.clearInspection() }
            }
        }
    }

    private var coordinates: String {
        let latitude = "\(decimal(abs(inspection.lat), 4))° \(inspection.lat >= 0 ? "N" : "S")"
        let longitude = "\(decimal(abs(inspection.lon), 4))° \(inspection.lon >= 0 ? "O" : "W")"
        return "\(latitude)  \(longitude)"
    }

    /// Peilung missweisend, wie sie im Cockpit gebraucht wird, dazu
    /// rechtweisend; beide mit ihrem Bezug.
    private func bearing(_ way: WayView) -> String {
        let trueBearing = String(format: "%03.0f° rw", way.bearingTrueDeg.rounded().truncatingRemainder(dividingBy: 360))
        guard let magnetic = way.bearingMagneticDeg else { return trueBearing }
        return String(format: "%03.0f° mw", magnetic.rounded().truncatingRemainder(dividingBy: 360)) + "  (\(trueBearing))"
    }

    private func duration(_ seconds: Double) -> String {
        let minutes = Int((seconds / 60).rounded())
        return minutes < 60 ? "\(minutes) min" : String(format: "%d h %02d min", minutes / 60, minutes % 60)
    }

    private func airportLine(_ airport: AirportView) -> String {
        var parts = [airport.kind]
        if let elevation = airport.elevationFt {
            parts.append(String(format: "Platzhöhe %.0f ft", elevation))
        }
        if airport.distanceM >= 100 {
            parts.append("\(decimal(airport.distanceM / 1000, 1)) km vom Tipp")
        }
        return parts.joined(separator: " · ")
    }
}

/// Zahl mit Dezimalkomma und fester Zahl von Nachkommastellen.
private func decimal(_ value: Double, _ digits: Int) -> String {
    value.formatted(.number.precision(.fractionLength(digits)).grouping(.never).locale(Locale(identifier: "de_DE")))
}

private struct AirspaceRow: View {
    let airspace: AirspaceView

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline) {
                Text(airspace.name)
                    .font(.headline)
                Spacer()
                Text(kindAndClass)
                    .font(.subheadline.weight(.semibold))
            }
            Text("\(airspace.lower)  bis  \(airspace.upper)")
                .font(.title3.weight(.semibold))
                .monospacedDigit()
            if !airspace.validNow {
                Text("Gilt derzeit nicht (befristet).")
                    .font(.subheadline.weight(.semibold))
            }
            if !airspace.frequencies.isEmpty {
                Label(airspace.frequencies.joined(separator: " · "), systemImage: "antenna.radiowaves.left.and.right")
                    .font(.subheadline.weight(.semibold))
                    .monospacedDigit()
            }
            if !airspace.notes.isEmpty {
                Text(airspace.notes.joined(separator: ", "))
                    .font(.subheadline)
            }
            Text(airspace.origin)
                .font(.caption)
                .foregroundStyle(.secondary)
        }
        .opacity(airspace.validNow ? 1 : 0.6)
    }

    private var kindAndClass: String {
        airspace.class == "–" ? airspace.kind : "\(airspace.kind) · Klasse \(airspace.class)"
    }
}
