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
/// (APT-001), dazu das Wetter (WX-006) und Direct-To und „Zur Route“.
struct AirportDetail: View {
    let model: AppModel
    let airport: AirportDetailView
    /// Schließt die Ansicht nach einer Aktion.
    let done: () -> Void
    /// METAR, Wind je Piste und TAF, wie der Kern sie zum Platz nennt.
    @State private var weather: AirportWeatherView?
    /// Die NOTAMs des Platzes und ihr Stand (NTM-004).
    @State private var notams: [NotamItemView] = []
    @State private var notamStatus: NotamStatusView?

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

            if let weather {
                WeatherSections(weather: weather)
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

            if let notamStatus, airport.icao != nil {
                Section {
                    if !notamStatus.loaded {
                        Text("Keine NOTAMs geladen.")
                            .foregroundStyle(.secondary)
                    } else if notams.isEmpty {
                        Text("Kein NOTAM nennt diesen Platz für die nächsten 24 Stunden.")
                            .foregroundStyle(.secondary)
                    }
                    ForEach(notams, id: \.key) { notam in
                        NotamRow(notam: notam)
                    }
                } header: {
                    Text("NOTAMs")
                } footer: {
                    Text("\(notamStatus.label). \(notamStatus.caveat)")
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
        .task(id: airport.key.recordId) {
            // Solange das Blatt offen ist, altert die Meldung, und es kann
            // eine neue kommen.
            while !Task.isCancelled {
                weather = model.airportWeather(airport.key)
                notamStatus = model.notamStatus()
                notams = airport.icao.map { model.airportNotams($0) } ?? []
                try? await Task.sleep(for: .seconds(20))
            }
        }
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

/// Das Wetter zu einem Flugplatz: METAR im Wortlaut und gelesen, Wind je
/// Piste, TAF mit der Vorhersage zum geplanten Zeitpunkt, und woher das
/// alles stammt (WX-006, WX-009, WX-010). Gelesen und gerechnet hat der Kern.
private struct WeatherSections: View {
    let weather: AirportWeatherView

    var body: some View {
        Section {
            if let metar = weather.metar {
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    CategoryBadge(category: metar.stale ? "unknown" : metar.category, label: metar.categoryLabel)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(metar.station)
                            .font(.subheadline.weight(.semibold))
                        // Eine veraltete Meldung fällt auf: Ihre Kategorie
                        // gilt nicht mehr.
                        Text(metar.observed.map { "\($0) · \(metar.age)" } ?? metar.age)
                            .font(.subheadline.weight(metar.stale ? .bold : .regular))
                            .foregroundStyle(metar.stale ? Design.caution : Color.secondary)
                    }
                }
                Text(metar.raw)
                    .font(.callout.monospaced())
                    .textSelection(.enabled)
                ForEach(metar.lines, id: \.self) { line in
                    LabeledContent(line.label, value: line.text)
                }
            } else {
                Text(weather.status.loaded
                    ? "Kein METAR für diesen Platz und keine Station in der Nähe."
                    : "Noch kein Wetter geladen.")
                    .foregroundStyle(.secondary)
            }
        } header: {
            Text("Wetter jetzt (METAR)")
        }

        if !weather.runwayWinds.isEmpty || weather.runwayWindNote != nil {
            Section {
                ForEach(weather.runwayWinds, id: \.self) { wind in
                    HStack(alignment: .firstTextBaseline, spacing: 14) {
                        Text(wind.designator)
                            .font(.title3.weight(.bold))
                            .monospacedDigit()
                            .frame(width: 52, alignment: .leading)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(wind.text)
                                .font(.body.weight(.semibold))
                            if let gust = wind.gustText {
                                Text("in Böen \(gust)")
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                }
                if let note = weather.runwayWindNote {
                    Text(note)
                        .font(.subheadline)
                }
            } header: {
                Text("Wind je Piste")
            } footer: {
                if let metar = weather.metar, metar.fromOtherStation {
                    Text("Gerechnet mit dem Wind von \(metar.station), nicht mit dem am Platz.")
                } else {
                    Text("Gerechnet aus dem Wind des METAR und der Richtung der Piste.")
                }
            }
        }

        if let taf = weather.taf {
            Section {
                VStack(alignment: .leading, spacing: 2) {
                    Text(taf.station)
                        .font(.subheadline.weight(.semibold))
                    if let valid = taf.valid {
                        Text(taf.expired ? "Gültig \(valid), abgelaufen" : "Gültig \(valid)")
                            .font(.subheadline.weight(taf.expired ? .bold : .regular))
                            .foregroundStyle(taf.expired ? Design.caution : Color.secondary)
                    }
                }
                Text(taf.raw)
                    .font(.callout.monospaced())
                    .textSelection(.enabled)
                if let title = taf.forecastTitle {
                    Text(title)
                        .font(.subheadline.weight(.bold))
                }
                ForEach(Array(taf.parts.enumerated()), id: \.offset) { _, part in
                    VStack(alignment: .leading, spacing: 6) {
                        HStack(alignment: .firstTextBaseline, spacing: 10) {
                            CategoryBadge(category: part.category, label: part.categoryLabel)
                            Text(part.title)
                                .font(.subheadline.weight(.semibold))
                        }
                        ForEach(part.lines, id: \.self) { line in
                            LabeledContent(line.label, value: line.text)
                                .font(.subheadline)
                        }
                    }
                }
            } header: {
                Text("Vorhersage (TAF)")
            }
        }

        Section {
            ForEach(weather.status.lines, id: \.self) { line in
                Text(line)
                    .font(.caption)
            }
            Text(weather.status.disclaimer)
                .font(.caption.weight(.semibold))
        } header: {
            Text("Wetter: \(weather.status.source)")
        }
    }
}

/// Die Flugkategorie als Wort auf ihrer Farbe. Die Farben sind die der
/// Stationen auf der Karte.
struct CategoryBadge: View {
    /// Kennung aus dem Kern: `vfr`, `mvfr`, `ifr`, `lifr` oder `unknown`.
    let category: String
    let label: String

    private var color: Color {
        switch category {
        case "vfr": Color(red: 0.12, green: 0.62, blue: 0.33)
        case "mvfr": Color(red: 0.18, green: 0.44, blue: 0.82)
        case "ifr": Color(red: 0.84, green: 0.19, blue: 0.23)
        case "lifr": Color(red: 0.71, green: 0.09, blue: 0.62)
        default: Color(red: 0.48, green: 0.50, blue: 0.53)
        }
    }

    var body: some View {
        Text(label)
            .font(.caption.weight(.heavy))
            .padding(.horizontal, 8)
            .padding(.vertical, 3)
            .foregroundStyle(.white)
            .background(color, in: RoundedRectangle(cornerRadius: 6))
    }
}
