import OFDCore
import SwiftUI

/// Der Bildschirm „Einstellungen“: was auf dem Gerät liegt und was sich von
/// der Ablage laden lässt, Simulation, Wetter, NOTAM, Verkehrsempfänger,
/// Warnungen und die Quellen mit ihren Namensnennungen (UX-009).
struct DataScreen: View {
    let model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var installed: [InstalledPackageView] = []
    @State private var simulation = false
    /// Quelle und Stand des Wetters, einmal je Sekunde neu geholt.
    @State private var weather: WeatherStatusView?
    /// Das Verkehrsbild, einmal je Sekunde neu geholt.
    @State private var traffic: TrafficView?
    /// Quelle und Stand der NOTAMs, einmal je Sekunde neu geholt.
    @State private var notams: NotamStatusView?

    private var downloads: PackageDownloads { model.downloads }

    var body: some View {
        NavigationStack {
            ScrollViewReader { proxy in
                List {
                    Section {
                        if installed.isEmpty {
                            Text("Noch keine Daten auf dem Gerät. Ohne Basiskarte, Luftfahrtlayer und Navigationsdaten bleibt die Karte leer.")
                        }
                        ForEach(installed, id: \.self) { InstalledRow(package: $0) }
                    } header: {
                        Text("Auf dem Gerät")
                    } footer: {
                        Text("Benutzt werden nur Pakete, deren Signatur und Prüfsummen stimmen.")
                    }

                    Section {
                        if downloads.loadingCatalog && downloads.available.isEmpty {
                            ProgressView("Liste wird geladen")
                        }
                        if let error = downloads.catalogError {
                            Text(error).foregroundStyle(.red)
                            Button("Erneut versuchen") { Task { await downloads.refresh() } }
                        }
                        ForEach(downloads.available, id: \.self) { package in
                            AvailableRow(package: package, progress: downloads.progress[package.name]) {
                                downloads.install(package)
                            }
                        }
                        if downloads.missing.count > 1 {
                            Button {
                                downloads.installAllMissing()
                            } label: {
                                Label("Alle fehlenden laden (\(bytes(downloads.missing.reduce(0) { $0 + $1.totalBytes })))", systemImage: "arrow.down.circle.fill")
                                    .font(.headline)
                                    .frame(maxWidth: .infinity, minHeight: 44)
                            }
                            .buttonStyle(.borderedProminent)
                            // Solange etwas lädt, gibt es nichts weiter anzustoßen.
                            .disabled(downloads.isBusy)
                        }
                    } header: {
                        Text("Auf der Ablage")
                    } footer: {
                        Text("Die Pakete liegen als Releases auf github.com. Die Basiskarte ist rund 3 GB groß; am besten im WLAN laden und die App dabei offen lassen.")
                    }

                    Section {
                        Toggle("Simulation", isOn: $simulation)
                            .onChange(of: simulation) { _, on in
                                // Der Schalter folgt auch dem Stand des Kerns;
                                // nur ein Tipp ist ein Command.
                                if on != model.hud.simulating { model.setSimulation(on) }
                            }
                        Button {
                            model.simulateFlight()
                            dismiss()
                        } label: {
                            Label("Ganzen Flug simulieren", systemImage: "airplane.departure")
                                .frame(maxWidth: .infinity, minHeight: 44)
                        }
                        .buttonStyle(.bordered)
                    } header: {
                        Text("Position")
                    } footer: {
                        Text("Die Simulation fliegt die geplante Route in der geplanten Höhe ab, ohne Route einen Kreis um Schönhagen. „Ganzen Flug simulieren“ beginnt im Stand am ersten Wegpunkt, rollt, hebt ab, fliegt die Route, landet und stellt ab; ohne Route sind es zwei Platzrunden in Schönhagen mit Touch-and-go. Dabei wechselt die App wie im echten Flug von selbst zu Flug. Fixe des Empfängers zählen währenddessen nicht.")
                    }

                    if let weather {
                        Section {
                            ForEach(weather.lines, id: \.self) { line in
                                Text(line)
                                    .font(.subheadline)
                                    .monospacedDigit()
                            }
                        } header: {
                            Text("Wetter")
                        } footer: {
                            Text("METAR und TAF lädt die App von \(weather.source), sobald es Netz gibt; ohne Netz bleiben die letzten Meldungen mit ihrem Alter stehen. Das Radar kommt vom Deutschen Wetterdienst und braucht Netz. \(weather.disclaimer)")
                        }
                    }

                    if let notams {
                        Section {
                            Text(notams.label)
                                .font(.subheadline.weight(notams.stale ? .bold : .regular))
                                .foregroundStyle(notams.stale ? Design.caution : Color.primary)
                            ForEach(notams.lines, id: \.self) { line in
                                Text(line)
                                    .font(.subheadline)
                                    .monospacedDigit()
                            }
                            if let problem = notams.problem, notams.loaded {
                                Text(problem)
                                    .font(.subheadline)
                                    .foregroundStyle(.red)
                            }
                            Button {
                                self.notams = model.loadNotams()
                            } label: {
                                Label("NOTAM-Paket neu einlesen", systemImage: "arrow.clockwise")
                                    .frame(maxWidth: .infinity, minHeight: 44)
                            }
                            .buttonStyle(.bordered)
                        } header: {
                            Text("NOTAMs")
                        } footer: {
                            Text("Die App holt NOTAMs nicht selbst. Sie liest das neueste signierte NOTAM-Paket aus ihrer Paketablage und nennt, wann es abgerufen wurde; nach zwölf Stunden gilt es als veraltet. \(notams.caveat)")
                        }
                    }

                    if let source = model.traffic {
                        TrafficSection(source: source, picture: traffic)
                    }

                    AlertSettingsSection(model: model)

                    SourcesSection(
                        installed: installed,
                        weather: weather,
                        notams: notams,
                        line: model.hud.sources,
                        anchor: Self.sourcesAnchor
                    )

                    Section("Über") {
                        LabeledContent("Kern", value: coreVersion())
                        Text("Entwicklungsstand. Nicht für die Navigation.")
                            .font(.subheadline.weight(.semibold))
                    }
                }
                // Nach einem Tipp auf die Quellenzeile der Karte stehen gleich
                // die Quellen da.
                .task {
                    guard model.settingsShowSources else { return }
                    model.settingsShowSources = false
                    try? await Task.sleep(for: .milliseconds(350))
                    withAnimation { proxy.scrollTo(Self.sourcesAnchor, anchor: .top) }
                }
            }
            .navigationTitle(Design.words.settings)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Fertig") { dismiss() }
                }
            }
            .task {
                simulation = model.hud.simulating
                reload()
                await downloads.refresh()
            }
            .onChange(of: model.styleVersion) { _, _ in reload() }
            // Wetter und Verkehr ändern sich, während der Bildschirm offen
            // ist.
            .task {
                while !Task.isCancelled {
                    weather = model.weatherStatus()
                    traffic = model.trafficPicture()
                    notams = model.notamStatus()
                    try? await Task.sleep(for: .seconds(1))
                }
            }
        }
    }

    private static let sourcesAnchor = "quellen"

    private func reload() {
        installed = (try? model.core?.installedPackages(unixS: Date().timeIntervalSince1970)) ?? []
    }
}

/// Die Quellen an einer Stelle: woher Luftfahrtdaten, Karte, Gelände,
/// Wetter, Radar und NOTAM stammen, mit Stand, Lizenz und Namensnennung.
/// Die Karte zeigt davon eine Zeile; die Namensnennungen stehen hier.
private struct SourcesSection: View {
    let installed: [InstalledPackageView]
    let weather: WeatherStatusView?
    let notams: NotamStatusView?
    let line: SourceLineView
    /// Woran der Bildschirm die Stelle findet, wenn er gleich die Quellen
    /// zeigen soll.
    let anchor: String

    /// Jede Quelle der Pakete einmal, in der Reihenfolge der Pakete.
    private var sources: [SourceView] {
        var seen: [SourceView] = []
        for source in installed.flatMap(\.sources) where !seen.contains(source) {
            seen.append(source)
        }
        return seen
    }

    var body: some View {
        Section {
            // Was davon auf der Karte steht.
            VStack(alignment: .leading, spacing: 2) {
                Text("Auf der Karte")
                    .font(.headline)
                ForEach([line.main] + line.extras, id: \.self) { text in
                    Text(text)
                        .font(.subheadline)
                        .monospacedDigit()
                }
            }
            .id(anchor)
            ForEach(sources, id: \.self) { source in
                VStack(alignment: .leading, spacing: 2) {
                    Text(source.name)
                        .font(.headline)
                    Text("Stand \(source.asOf) · \(source.license)")
                        .font(.subheadline)
                        .monospacedDigit()
                    Text(source.attribution)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
            }
            if let weather {
                VStack(alignment: .leading, spacing: 2) {
                    Text("METAR und TAF")
                        .font(.headline)
                    Text(weather.source)
                        .font(.subheadline)
                }
            }
            VStack(alignment: .leading, spacing: 2) {
                Text("Radar")
                    .font(.headline)
                Text("Quelle: Deutscher Wetterdienst")
                    .font(.subheadline)
            }
            if let notams {
                VStack(alignment: .leading, spacing: 2) {
                    Text("NOTAM")
                        .font(.headline)
                    Text(notams.label)
                        .font(.subheadline)
                        .monospacedDigit()
                }
            }
        } header: {
            Text("Quellen")
        } footer: {
            Text("Die Karte nennt Quelle und Stand in einer Zeile unten links. Lizenzen und Namensnennungen stehen hier.")
        }
    }
}

private func bytes(_ count: UInt64) -> String {
    ByteCountFormatter.string(fromByteCount: Int64(count), countStyle: .file)
}

private struct InstalledRow: View {
    let package: InstalledPackageView

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline) {
                Text(package.label).font(.headline)
                Spacer()
                Text("\(package.region) \(package.version)")
                    .font(.subheadline)
                    .monospacedDigit()
            }
            if let age = package.ageDays {
                Text(age == 0 ? "Stand von heute" : age == 1 ? "1 Tag alt" : "\(age) Tage alt")
                    .font(.subheadline.weight(package.outdated ? .bold : .regular))
                    .foregroundStyle(package.outdated ? Design.caution : .primary)
            }
            ForEach(package.sources, id: \.self) { source in
                VStack(alignment: .leading, spacing: 1) {
                    Text("\(source.name) · Stand \(source.asOf) · \(source.license)")
                        .font(.caption.weight(.semibold))
                    Text(source.attribution)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
            }
            if !package.fullyChecked {
                Text("Große Dateien werden noch geprüft.")
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
    }
}

private struct AvailableRow: View {
    let package: AvailablePackageView
    let progress: PackageDownloads.Progress?
    let load: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .center) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(package.label).font(.headline)
                    Text("\(package.region) \(package.version) · \(bytes(package.totalBytes))")
                        .font(.subheadline)
                        .monospacedDigit()
                }
                Spacer()
                trailing
            }
            if let progress {
                switch progress.phase {
                case .waiting:
                    Text("Wartet").font(.caption)
                case .loading:
                    let total = max(progress.totalBytes, 1)
                    let received = min(max(progress.receivedBytes, 0), total)
                    ProgressView(value: Double(received), total: Double(total))
                    Text("\(received * 100 / total) % · \(bytes(UInt64(received))) von \(bytes(UInt64(total)))")
                        .font(.caption)
                        .monospacedDigit()
                case .installing:
                    ProgressView()
                    Text("Wird zusammengesetzt und geprüft").font(.caption)
                case .failed(let reason):
                    Text(reason).font(.caption).foregroundStyle(.red)
                }
            }
        }
    }

    @ViewBuilder
    private var trailing: some View {
        if let progress, !isFailed(progress) {
            EmptyView()
        } else {
            switch package.state {
            case .installed:
                Label("Geladen", systemImage: "checkmark.circle.fill")
                    .foregroundStyle(.green)
            case .updateAvailable:
                Button("Aktualisieren", action: load).buttonStyle(.bordered)
            case .notInstalled:
                Button(progress == nil ? "Laden" : "Erneut laden", action: load).buttonStyle(.bordered)
            }
        }
    }

    private func isFailed(_ progress: PackageDownloads.Progress) -> Bool {
        if case .failed = progress.phase { return true }
        return false
    }
}

/// Der Verkehrsempfänger (TRF-005): ein- und ausschalten, und was er
/// gerade meldet. Was die Sätze des Empfängers bedeuten, liest der Kern.
private struct TrafficSection: View {
    let source: TrafficSource
    let picture: TrafficView?
    @State private var address = ""
    @FocusState private var editsAddress: Bool

    var body: some View {
        Section {
            Toggle("Auf einen Empfänger im WLAN hören", isOn: Binding(
                get: { source.isOn },
                set: { source.setOn($0) }
            ))
            .onAppear { address = source.streamAddress }
            .onChange(of: editsAddress) { _, editing in
                // Auch ohne die Eingabetaste gilt, was im Feld steht.
                if !editing { source.setStreamAddress(address) }
            }
            if source.isOn {
                HStack(spacing: 8) {
                    Text("FLARM über TCP")
                    Spacer()
                    TextField("keine Adresse", text: $address)
                        .focused($editsAddress)
                        .keyboardType(.numbersAndPunctuation)
                        .autocorrectionDisabled()
                        .textInputAutocapitalization(.never)
                        .multilineTextAlignment(.trailing)
                        .monospacedDigit()
                        .frame(minWidth: 180, minHeight: 44)
                        .onSubmit { source.setStreamAddress(address) }
                }
                if let state = source.streamState {
                    Text(state)
                        .font(.subheadline)
                }
                if let problem = source.problem {
                    Text(problem)
                        .font(.subheadline)
                        .foregroundStyle(.red)
                }
                if let picture {
                    Text(picture.status.line)
                        .font(.subheadline.weight(.semibold))
                    Text("\(picture.messages) Meldungen gelesen, \(picture.rejected) abgelehnt")
                        .font(.caption)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                    ForEach(Array(picture.targets.enumerated()), id: \.offset) { _, target in
                        TrafficTargetRow(target: target)
                    }
                } else {
                    Text("Noch nichts empfangen.")
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
            }
        } header: {
            Text("Verkehrsempfänger")
        } footer: {
            Text("Das iPad muss im WLAN des Empfängers sein und der App den Zugriff auf das lokale Netzwerk erlauben. Die App hört auf GDL90 (UDP-Port \(String(TrafficSource.gdl90Port)), etwa von einem Stratux) und auf die NMEA-Sätze eines FLARM (UDP-Port \(String(TrafficSource.nmeaPort))). Bietet ein Gerät seine NMEA-Sätze nur über TCP an, gehört seine Adresse in das Feld, etwa 192.168.1.1:\(String(TrafficSource.nmeaStreamPort)). Gezeigt wird, was der Empfänger meldet, samt seiner Warnstufe; die App rechnet keine eigene Kollisionswarnung und zeichnet Verkehr nicht auf. Flugzeuge ohne Transponder und ohne FLARM sieht kein Empfänger: Der Blick nach draußen bleibt maßgeblich.")
        }
    }
}

/// Ein Ziel in der Liste des Empfängers.
private struct TrafficTargetRow: View {
    let target: TrafficTargetView

    private var detail: String {
        var parts: [String] = []
        if let distance = target.distanceNm { parts.append(Format.nauticalMiles(distance)) }
        if let bearing = target.bearingTrueDeg { parts.append("\(Format.degrees(bearing)) rw") }
        if !target.height.isEmpty { parts.append(target.height) }
        if target.onGround { parts.append("am Boden") }
        parts.append(target.source)
        return parts.joined(separator: " · ")
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            HStack(alignment: .firstTextBaseline) {
                // Ziele, die nicht verfolgt werden wollen, nennt der Kern
                // ohne Kennung (TRF-003).
                Text(target.label ?? "ohne Kennung")
                    .font(.body.weight(.semibold))
                if let kind = target.kind {
                    Text(kind)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
                Spacer()
                if target.alarmLevel > 0 {
                    Text("Warnstufe \(target.alarmLevel)")
                        .font(.caption.weight(.heavy))
                        .foregroundStyle(target.alarmLevel > 1 ? Color.red : Design.caution)
                }
            }
            Text(detail)
                .font(.subheadline)
                .monospacedDigit()
        }
    }
}

/// Die Schwellen der Luftraumwarnungen (ALR-002). Der Kern prüft sie; was er
/// ablehnt, springt auf den letzten gültigen Wert zurück.
private struct AlertSettingsSection: View {
    let model: AppModel

    var body: some View {
        let preferences = model.alertPreferences
        Section {
            threshold("Hinweis", preferences.noticeS) { $0.noticeS = $1 }
            threshold("Vorsicht", preferences.cautionS) { $0.cautionS = $1 }
            threshold("Warnung mit Ton", preferences.warningS) { $0.warningS = $1 }
            Stepper(value: binding(preferences.verticalMarginFt) { $0.verticalMarginFt = $1 }, in: 0...1000, step: 100) {
                LabeledContent("Knapp darüber oder darunter", value: "\(Int(preferences.verticalMarginFt)) ft")
            }
            Toggle("Warnton", isOn: binding(preferences.sound) { $0.sound = $1 })
            Button("Ton probieren") { model.testSound() }
        } header: {
            Text("Luftraumwarnungen")
        } footer: {
            Text("Die Zeiten gelten bis zum seitlichen Eintritt auf dem jetzigen Kurs über Grund. Rot wird eine Warnung nur, wenn die Höhe aus dem Satellitenempfänger im Luftraum liegt; knapp darüber oder darunter bleibt es bei Vorsicht. Die Höhe aus dem Empfänger weicht vom Höhenmesser ab: Die Warnung ersetzt weder Karte noch Höhenmesser. Lufträume gelten innerhalb ihrer Befristung immer als aktiv.")
        }
    }

    private func threshold(_ label: String, _ seconds: Double, _ set: @escaping (inout AlertPreferences, Double) -> Void) -> some View {
        Stepper(value: binding(seconds, set), in: 15...600, step: 15) {
            LabeledContent(label, value: time(seconds))
        }
    }

    private func time(_ seconds: Double) -> String {
        let whole = Int(seconds)
        return whole % 60 == 0 ? "\(whole / 60) min vorher" : String(format: "%d:%02d min vorher", whole / 60, whole % 60)
    }

    private func binding<Value>(_ value: Value, _ set: @escaping (inout AlertPreferences, Value) -> Void) -> Binding<Value> {
        Binding(
            get: { value },
            set: { new in
                var changed = model.alertPreferences
                set(&changed, new)
                model.setAlertPreferences(changed)
            }
        )
    }
}
