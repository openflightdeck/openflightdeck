import OFDCore
import SwiftUI

/// Die Seite „Einstellungen“ (UX-021): links die Abschnitte in fester
/// Reihenfolge, rechts der gewählte. Welche Abschnitte es gibt, in welcher
/// Reihenfolge sie stehen und welcher offen ist, sagt der Kern.
///
/// Jede Datenquelle nennt hier Stand und Alter: die Pakete auf dem Gerät,
/// das Wetter, die NOTAM und unter „Quellen und Lizenzen“ jede Quelle mit
/// ihrer Namensnennung (UX-009).
struct SettingsPage: View {
    let model: AppModel
    let frame: PageFrameView
    /// Der offene Abschnitt.
    let section: SettingsSectionKind
    @State private var installed: [InstalledPackageView] = []
    /// Quelle und Stand des Wetters, einmal je Sekunde neu geholt.
    @State private var weather: WeatherStatusView?
    /// Das Verkehrsbild, einmal je Sekunde neu geholt.
    @State private var traffic: TrafficView?
    /// Quelle und Stand der NOTAM, einmal je Sekunde neu geholt.
    @State private var notams: NotamStatusView?
    /// Quelle und Stand des Höhenwinds.
    @State private var winds: WindsStatusView?
    /// Der Schalter zum Blatt des Zielplatzes, mit seinen Texten aus dem Kern.
    @State private var arrival: ArrivalSettingView?
    /// Das Nachsehen nach neuen Daten, mit seinen Texten aus dem Kern.
    @State private var updates: UpdateStatusView?

    private static let sections = settingsSections()
    /// Breite der Spalte mit den Abschnitten.
    private static let sidebar: CGFloat = 264

    private var downloads: PackageDownloads { model.downloads }

    var body: some View {
        PageScaffold(model: model, title: frame.title, subtitle: frame.subtitle, back: { model.pageBack() }) { _ in
            HStack(alignment: .top, spacing: Design.gap) {
                ScrollView {
                    VStack(spacing: 8) {
                        ForEach(Self.sections, id: \.section) { entry in
                            SectionTab(
                                title: entry.title,
                                detail: detail(entry.section),
                                selected: entry.section == section
                            ) {
                                model.openPage(.settings(section: entry.section))
                            }
                        }
                    }
                    .padding(1)
                }
                .frame(width: Self.sidebar)
                PageList {
                    content
                }
                // Ein anderer Abschnitt beginnt oben.
                .id(section)
            }
        }
        .task {
            reload()
            await downloads.refresh()
        }
        .onChange(of: model.styleVersion) { _, _ in reload() }
        // Wetter und Verkehr ändern sich, während die Seite offen ist.
        .task {
            while !Task.isCancelled {
                weather = model.weatherStatus()
                traffic = model.trafficPicture()
                notams = model.notamStatus()
                winds = model.windsStatus()
                arrival = model.arrivalSetting()
                updates = model.updateStatus()
                try? await Task.sleep(for: .seconds(1))
            }
        }
    }

    /// Was unter dem Namen eines Abschnitts steht: sein Stand in wenigen
    /// Worten.
    private func detail(_ section: SettingsSectionKind) -> String? {
        switch section {
        case .data:
            if installed.isEmpty { return "nichts geladen" }
            let old = installed.filter(\.outdated).count
            let count = installed.count == 1 ? "1 Paket" : "\(installed.count) Pakete"
            return old == 0 ? count : "\(count), \(old) veraltet"
        case .weather:
            guard let notams else { return nil }
            return !notams.loaded ? "NOTAM nicht geladen" : notams.stale ? "NOTAM veraltet" : nil
        case .traffic:
            return model.traffic?.isOn == true ? "an" : "aus"
        case .alerts:
            return model.alertPreferences.sound ? "mit Ton" : "ohne Ton"
        case .sources, .about:
            return nil
        }
    }

    @ViewBuilder
    private var content: some View {
        switch section {
        case .data: dataSections
        case .weather: weatherSections
        case .traffic:
            if let source = model.traffic {
                TrafficSection(source: source, picture: traffic)
            } else {
                Section {
                    Text("Der Verkehrsempfänger steht bereit, sobald der Kern läuft.")
                        .foregroundStyle(.secondary)
                }
            }
        case .alerts: AlertSettingsSection(model: model)
        case .sources:
            SourcesSection(
                installed: installed,
                weather: weather,
                notams: notams,
                winds: winds,
                line: model.hud.sources
            )
        case .about:
            Section {
                LabeledContent("Kern", value: coreVersion())
                Text("Entwicklungsstand. Nicht für die Navigation.")
                    .font(.subheadline.weight(.semibold))
            }
        }
    }

    /// Die Pakete: was auf dem Gerät liegt, mit Stand und Alter, und was
    /// sich von der Ablage laden lässt.
    @ViewBuilder
    private var dataSections: some View {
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

        if let updates {
            Section {
                Text(updates.line)
                    .font(.subheadline)
                    .foregroundStyle(updates.failed ? Color.red : Color.primary)
                    .monospacedDigit()
                Toggle(updates.label, isOn: Binding(
                    get: { updates.wifiOnly },
                    set: { wanted in
                        model.setUpdatesWifiOnly(wanted)
                        self.updates = model.updateStatus()
                    }
                ))
            } header: {
                Text(updates.header)
            } footer: {
                Text(updates.note)
            }
        }

        Section {
            if downloads.loadingCatalog && downloads.available.isEmpty {
                ProgressView("Liste wird geladen")
            }
            if let error = downloads.catalogError {
                Text(error).foregroundStyle(.red)
                HStack {
                    WordButton("Erneut versuchen") { Task { await downloads.refresh() } }
                    Spacer(minLength: 0)
                }
            }
            ForEach(downloads.available, id: \.self) { package in
                AvailableRow(package: package, progress: downloads.progress[package.name]) {
                    downloads.install(package)
                }
            }
            if downloads.missing.count > 1 {
                HStack {
                    WordButton(
                        "Alle fehlenden laden (\(bytes(downloads.missing.reduce(0) { $0 + $1.totalBytes })))",
                        symbol: "arrow.down"
                    ) {
                        downloads.installAllMissing()
                    }
                    // Solange etwas lädt, gibt es nichts weiter anzustoßen.
                    .disabled(downloads.isBusy)
                    .opacity(downloads.isBusy ? 0.45 : 1)
                    Spacer(minLength: 0)
                }
            }
        } header: {
            Text("Auf der Ablage")
        } footer: {
            Text("Die Pakete liegen als Releases auf github.com. Die Basiskarte ist rund 3 GB groß; am besten im WLAN laden und die App dabei offen lassen.")
        }
    }

    /// Wetter, Höhenwind und NOTAM: woher sie kommen, wie alt sie sind,
    /// und der Abruf.
    @ViewBuilder
    private var weatherSections: some View {
        if let weather {
            Section {
                ForEach(weather.lines, id: \.self) { line in
                    Text(line)
                        .font(.subheadline)
                        .monospacedDigit()
                }
            } header: {
                Text("METAR und TAF")
            } footer: {
                Text("METAR und TAF lädt die App von \(weather.source), sobald es Netz gibt; ohne Netz bleiben die letzten Meldungen mit ihrem Alter stehen. Das Radar kommt vom Deutschen Wetterdienst und braucht Netz. \(weather.disclaimer)")
            }
        }
        if let winds {
            Section {
                Text(winds.label ?? "Noch kein Höhenwind geladen.")
                    .font(.subheadline.weight(winds.stale ? .bold : .regular))
                    .foregroundStyle(winds.stale ? Design.caution : Color.primary)
                    .monospacedDigit()
                if let span = winds.span {
                    Text(span)
                        .font(.subheadline)
                        .monospacedDigit()
                }
                if let problem = winds.problem {
                    Text(problem)
                        .font(.subheadline)
                        .foregroundStyle(.red)
                }
            } header: {
                Text("Höhenwind")
            } footer: {
                Text("Den Höhenwind lädt die App für den offenen Flug, sobald es Netz gibt. \(winds.attribution)")
            }
        }
        if let arrival {
            Section {
                Toggle(arrival.label, isOn: Binding(
                    get: { arrival.automatic },
                    set: { wanted in
                        model.setArrivalSheet(automatic: wanted)
                        self.arrival = model.arrivalSetting()
                    }
                ))
            } header: {
                Text(arrival.header)
            } footer: {
                Text(arrival.note)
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
                HStack {
                    WordButton("NOTAM-Paket neu einlesen", symbol: "arrow.clockwise") {
                        self.notams = model.loadNotams()
                    }
                    Spacer(minLength: 0)
                }
            } header: {
                Text("NOTAM")
            } footer: {
                Text("\(notams.note) \(notams.caveat)")
            }
        }
    }

    private func reload() {
        installed = (try? model.core?.installedPackages(unixS: Date().timeIntervalSince1970)) ?? []
    }
}

/// Ein Abschnitt der Einstellungen in der Spalte links: sein Name und,
/// wenn es einen gibt, sein Stand. Der offene ist dunkel wie ein gewählter
/// Knopf.
private struct SectionTab: View {
    let title: String
    let detail: String?
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(alignment: .leading, spacing: 2) {
                Text(title)
                    .font(.system(size: 17, weight: .bold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                if let detail {
                    Text(detail)
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(selected ? Design.onSelected.opacity(0.75) : Color.secondary)
                        .lineLimit(1)
                }
            }
            .padding(.horizontal, 14)
            .frame(maxWidth: .infinity, minHeight: 56, alignment: .leading)
            .foregroundStyle(selected ? Design.onSelected : Color.primary)
            .field(selected ? Design.selected : Design.surface)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(detail.map { "\(title), \($0)" } ?? title)
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
    }
}

/// Die Quellen an einer Stelle: woher Luftfahrtdaten, Karte, Gelände,
/// Wetter, Radar und NOTAM stammen, mit Stand, Lizenz und Namensnennung.
/// Die Karte zeigt davon eine Zeile; die Namensnennungen stehen hier.
private struct SourcesSection: View {
    let installed: [InstalledPackageView]
    let weather: WeatherStatusView?
    let notams: NotamStatusView?
    let winds: WindsStatusView?
    let line: SourceLineView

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
                    // Der Stand des Abrufs, wie der Kern ihn nennt.
                    if let state = weather.lines.first {
                        Text(state)
                            .font(.subheadline)
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                }
            }
            if let winds {
                VStack(alignment: .leading, spacing: 2) {
                    Text("Höhenwind")
                        .font(.headline)
                    Text(winds.attribution)
                        .font(.subheadline)
                    Text(winds.label ?? "Noch nicht geladen")
                        .font(.subheadline)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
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
        } footer: {
            Text("Die Karte und jede Seite nennen Quelle und Stand in einer Zeile unten links. Lizenzen und Namensnennungen stehen hier.")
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
                WordButton("Aktualisieren", spoken: "\(package.label) aktualisieren", action: load)
            case .notInstalled:
                WordButton(
                    progress == nil ? "Laden" : "Erneut laden",
                    spoken: "\(package.label) \(progress == nil ? "laden" : "erneut laden")",
                    action: load
                )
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
            HStack {
                WordButton("Ton probieren") { model.testSound() }
                Spacer(minLength: 0)
            }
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
