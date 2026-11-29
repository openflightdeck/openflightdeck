import OFDCore
import SwiftUI

/// Der Bildschirm „Daten“: was auf dem Gerät liegt, mit Quelle, Stand und
/// Namensnennung, und was sich von der Ablage laden lässt.
struct DataScreen: View {
    let model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var installed: [InstalledPackageView] = []
    @State private var simulation = false

    private var downloads: PackageDownloads { model.downloads }

    var body: some View {
        NavigationStack {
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

                Section("Position") {
                    Toggle("Simulation: Kreisflug um Schönhagen", isOn: $simulation)
                        .onChange(of: simulation) { _, on in model.setSimulation(on) }
                }

                Section("Über") {
                    LabeledContent("Kern", value: coreVersion())
                    Text("Entwicklungsstand. Nicht für die Navigation.")
                        .font(.subheadline.weight(.semibold))
                }
            }
            .navigationTitle("Daten")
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
        }
    }

    private func reload() {
        installed = (try? model.core?.installedPackages(unixS: Date().timeIntervalSince1970)) ?? []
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
