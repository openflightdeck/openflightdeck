import Foundation
import Observation
import OFDCore

/// Lädt Pakete von der Ablage. Was zu laden ist und ob das Geladene stimmt,
/// sagt der Kern: Er nennt die Dateien, prüft Signatur und Prüfsummen und
/// schiebt das fertige Paket in die Ablage der App. Diese Klasse holt nur
/// die Dateien aus dem Netz.
@Observable
@MainActor
final class PackageDownloads {
    enum Phase: Equatable {
        case waiting
        case loading
        case installing
        case failed(String)
    }

    struct Progress: Equatable {
        var receivedBytes: Int64 = 0
        var totalBytes: Int64
        var phase: Phase = .waiting
    }

    /// Die Pakete der Ablage mit ihrem Stand auf dem Gerät.
    private(set) var available: [AvailablePackageView] = []
    /// Laufende und gescheiterte Downloads nach Paketname.
    private(set) var progress: [String: Progress] = [:]
    private(set) var catalogError: String?
    private(set) var loadingCatalog = false
    /// Wird aufgerufen, wenn ein Paket eingerichtet ist.
    @ObservationIgnored var onInstalled: (() -> Void)?

    @ObservationIgnored private let core: FlightDeck?
    @ObservationIgnored private let downloader = FileDownloader()
    @ObservationIgnored private var queue: [String] = []
    @ObservationIgnored private var worker: Task<Void, Never>?

    init(core: FlightDeck?) {
        self.core = core
    }

    /// Holt die Liste der Pakete von der Ablage.
    func refresh() async {
        guard let core, !loadingCatalog, let url = URL(string: core.catalogUrl()) else { return }
        loadingCatalog = true
        defer { loadingCatalog = false }
        do {
            var request = URLRequest(url: url)
            request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
            request.cachePolicy = .reloadIgnoringLocalCacheData
            let (data, response) = try await URLSession.shared.data(for: request)
            if let http = response as? HTTPURLResponse, http.statusCode != 200 {
                throw DownloadError.status(http.statusCode)
            }
            available = try core.readCatalog(json: data)
            catalogError = nil
        } catch {
            catalogError = "Die Liste der Pakete ließ sich nicht laden: \(Format.reason(error))"
        }
    }

    /// Pakete der Ablage, die auf dem Gerät fehlen oder älter sind.
    var missing: [AvailablePackageView] {
        available.filter { $0.state != .installed }
    }

    /// Ob gerade ein Paket geladen wird, wartet oder eingerichtet wird.
    var isBusy: Bool {
        progress.values.contains { state in
            if case .failed = state.phase { return false }
            return true
        }
    }

    /// Reiht ein Paket zum Laden ein. Pakete werden nacheinander geladen.
    func install(_ package: AvailablePackageView) {
        guard !queue.contains(package.name), progress[package.name]?.phase != .loading,
              progress[package.name]?.phase != .installing else { return }
        progress[package.name] = Progress(totalBytes: Int64(package.totalBytes))
        queue.append(package.name)
        if worker == nil {
            worker = Task { [weak self] in
                await self?.work()
            }
        }
    }

    func installAllMissing() {
        missing.forEach(install)
    }

    /// Die App hat die Liste der Ablage auf anderem Weg neu gelesen
    /// (`UpdateLoader`); der Kern kennt sie schon.
    func catalogChanged() {
        guard let core else { return }
        available = core.availablePackages()
        catalogError = nil
    }

    /// Reiht das Paket `name` aus der zuletzt gelesenen Liste zum Laden
    /// ein: „Laden“ an einem angebotenen Paket (APP-008).
    func install(named name: String) {
        guard let core else { return }
        available = core.availablePackages()
        guard let package = available.first(where: { $0.name == name }) else { return }
        install(package)
    }

    /// Lädt das Paket `name` und richtet es ein, ohne dass der Pilot es
    /// gewählt hat: Navigationsdaten und Luftfahrtlayer, die die App von
    /// selbst aktuell hält (APP-008). Der Fortschritt steht unter
    /// „Einstellungen“ wie bei jedem Paket; scheitert es, steht dort
    /// nichts, und der Aufrufer erfährt den Grund. `allowExpensive` sagt,
    /// ob dafür Mobilfunk benutzt werden darf.
    func loadQuietly(_ name: String, allowExpensive: Bool) async throws {
        guard core != nil else { return }
        // Lädt der Pilot dasselbe Paket gerade selbst, kommt es auf diesem
        // Weg; der Kern sieht beim nächsten Fragen, ob es da ist.
        if queue.contains(name) { throw DownloadError.busy }
        if let phase = progress[name]?.phase, phase == .loading || phase == .installing || phase == .waiting {
            throw DownloadError.busy
        }
        let total = Int64(available.first { $0.name == name }?.totalBytes ?? 0)
        progress[name] = Progress(totalBytes: total, phase: .loading)
        do {
            try await fetch(name, total: total, allowExpensive: allowExpensive)
        } catch {
            progress[name] = nil
            throw error
        }
    }

    private func work() async {
        while let name = queue.first {
            queue.removeFirst()
            await load(name)
        }
        worker = nil
    }

    private func load(_ name: String) async {
        guard core != nil else { return }
        let total = progress[name]?.totalBytes ?? 0
        progress[name] = Progress(totalBytes: total, phase: .loading)
        do {
            try await fetch(name, total: total, allowExpensive: true)
            onInstalled?()
        } catch {
            progress[name] = Progress(
                receivedBytes: progress[name]?.receivedBytes ?? 0,
                totalBytes: total,
                phase: .failed(Format.reason(error))
            )
        }
    }

    /// Lädt die Dateien des Pakets `name`, lässt den Kern prüfen und
    /// einrichten und nimmt danach den Fortschritt weg.
    private func fetch(_ name: String, total: Int64, allowExpensive: Bool) async throws {
        guard let core else { return }
        try Self.requireSpace(for: total)
        while true {
            // Der Kern sagt, was im Arbeitsordner noch fehlt und wie viel
            // schon da ist. Erst nach geprüfter Signatur nennt er die
            // großen Dateien.
            let step = try core.nextInstallStep(name: name)
            var staged = Int64(step.stagedBytes)
            let packageBytes = Int64(step.totalBytes)
            progress[name] = Progress(receivedBytes: staged, totalBytes: packageBytes, phase: .loading)
            if step.ready { break }
            for file in step.downloads {
                guard let url = URL(string: file.url) else { throw DownloadError.address }
                let base = staged
                try await downloader.download(
                    from: url,
                    to: URL(fileURLWithPath: file.targetPath),
                    expectedBytes: Int64(file.bytes),
                    allowExpensive: allowExpensive
                ) { [weak self] received in
                    Task { @MainActor in
                        // Der Balken läuft nur vorwärts und nie über die
                        // Größe des Pakets hinaus.
                        guard let self, let current = self.progress[name]?.receivedBytes else { return }
                        self.progress[name]?.receivedBytes = min(max(current, base + received), packageBytes)
                    }
                }
                staged += Int64(file.bytes)
                progress[name]?.receivedBytes = min(staged, packageBytes)
            }
        }
        progress[name]?.phase = .installing
        // Zusammensetzen und Prüfen dauert bei der Basiskarte eine
        // Weile und läuft neben der Anzeige.
        try await Task.detached(priority: .userInitiated) {
            try core.installPackage(name: name)
        }.value
        progress[name] = nil
        available = core.availablePackages()
    }

    /// Bricht ab, bevor das Gerät voll läuft: Eine geteilte Datei braucht
    /// beim Zusammensetzen kurz den Platz eines weiteren Teils.
    private static func requireSpace(for bytes: Int64) throws {
        let library = FileManager.default.urls(for: .libraryDirectory, in: .userDomainMask)[0]
        let values = try library.resourceValues(forKeys: [.volumeAvailableCapacityForImportantUsageKey])
        guard let free = values.volumeAvailableCapacityForImportantUsage else { return }
        let needed = bytes + min(bytes, 1 << 30) + (200 << 20)
        if free < needed {
            throw DownloadError.space(needed: needed, free: free)
        }
    }
}

enum DownloadError: LocalizedError {
    case status(Int)
    case size(expected: Int64, found: Int64)
    case address
    case space(needed: Int64, free: Int64)
    /// Das Paket wird gerade auf anderem Weg geladen.
    case busy

    /// Der Status der Antwort, wenn die Ablage abgelehnt hat.
    var statusCode: UInt16? {
        if case .status(let code) = self { return UInt16(exactly: code) }
        return nil
    }

    var errorDescription: String? {
        let size = { (bytes: Int64) in ByteCountFormatter.string(fromByteCount: bytes, countStyle: .file) }
        switch self {
        case .status(let code):
            return "Die Ablage antwortet mit Status \(code)."
        case .size(let expected, let found):
            return "Die geladene Datei hat \(size(found)) statt \(size(expected))."
        case .address:
            return "Die Adresse der Datei ist unbrauchbar."
        case .space(let needed, let free):
            return "Auf dem Gerät sind \(size(free)) frei, gebraucht werden \(size(needed))."
        case .busy:
            return "Das Paket wird gerade schon geladen."
        }
    }
}

/// Lädt eine Datei in einen Zwischenspeicher und schiebt sie erst an ihren
/// Platz, wenn sie ganz da ist und die erwartete Größe hat. Ein abgebrochener
/// Download hinterlässt so nichts im Arbeitsordner.
final class FileDownloader: NSObject, URLSessionDownloadDelegate, @unchecked Sendable {
    private struct Job {
        let target: URL
        let expectedBytes: Int64
        let progress: @Sendable (Int64) -> Void
        let continuation: CheckedContinuation<Void, Error>
        var lastReport = Date.distantPast
    }

    private let lock = NSLock()
    private var jobs: [Int: Job] = [:]
    private lazy var session: URLSession = {
        let configuration = URLSessionConfiguration.default
        configuration.waitsForConnectivity = true
        configuration.timeoutIntervalForRequest = 60
        return URLSession(configuration: configuration, delegate: self, delegateQueue: nil)
    }()

    func download(
        from url: URL,
        to target: URL,
        expectedBytes: Int64,
        allowExpensive: Bool = true,
        progress: @escaping @Sendable (Int64) -> Void
    ) async throws {
        var request = URLRequest(url: url)
        // Mit „Nur im WLAN laden“ kommt ein Paket, das die App von selbst
        // holt, auch dann nicht über Mobilfunk, wenn das WLAN mittendrin
        // wegfällt.
        request.allowsExpensiveNetworkAccess = allowExpensive
        let task = session.downloadTask(with: request)
        try await withTaskCancellationHandler {
            try await withCheckedThrowingContinuation { (continuation: CheckedContinuation<Void, Error>) in
                lock.withLock {
                    jobs[task.taskIdentifier] = Job(
                        target: target,
                        expectedBytes: expectedBytes,
                        progress: progress,
                        continuation: continuation
                    )
                }
                task.resume()
            }
        } onCancel: {
            task.cancel()
        }
    }

    private func finish(_ task: URLSessionTask, with result: Result<Void, Error>) {
        let job = lock.withLock { jobs.removeValue(forKey: task.taskIdentifier) }
        job?.continuation.resume(with: result)
    }

    func urlSession(
        _ session: URLSession,
        downloadTask: URLSessionDownloadTask,
        didWriteData bytesWritten: Int64,
        totalBytesWritten: Int64,
        totalBytesExpectedToWrite: Int64
    ) {
        // Höchstens fünfmal je Sekunde melden.
        let report: (@Sendable (Int64) -> Void)? = lock.withLock {
            guard var job = jobs[downloadTask.taskIdentifier],
                  Date().timeIntervalSince(job.lastReport) > 0.2 else { return nil }
            job.lastReport = Date()
            jobs[downloadTask.taskIdentifier] = job
            return job.progress
        }
        report?(totalBytesWritten)
    }

    func urlSession(_ session: URLSession, downloadTask: URLSessionDownloadTask, didFinishDownloadingTo location: URL) {
        guard let job = lock.withLock({ jobs[downloadTask.taskIdentifier] }) else { return }
        do {
            if let http = downloadTask.response as? HTTPURLResponse, http.statusCode != 200 {
                throw DownloadError.status(http.statusCode)
            }
            let size = try FileManager.default.attributesOfItem(atPath: location.path)[.size] as? Int64 ?? -1
            guard size == job.expectedBytes else {
                throw DownloadError.size(expected: job.expectedBytes, found: size)
            }
            try? FileManager.default.removeItem(at: job.target)
            try FileManager.default.moveItem(at: location, to: job.target)
            finish(downloadTask, with: .success(()))
        } catch {
            finish(downloadTask, with: .failure(error))
        }
    }

    func urlSession(_ session: URLSession, task: URLSessionTask, didCompleteWithError error: Error?) {
        // Nach einem erfolgreichen Download ist der Auftrag schon erledigt.
        if let error {
            finish(task, with: .failure(error))
        }
    }
}
