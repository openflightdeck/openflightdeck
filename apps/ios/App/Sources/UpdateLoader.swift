import Foundation
import Network
import OFDCore
import QuartzCore
import UIKit

/// Hält die Luftfahrtdaten von selbst aktuell (APP-008). Was wann zu tun
/// ist, sagt der Kern: wann nach neuen Paketen zu sehen ist, welche die App
/// von selbst lädt (Navigationsdaten und Luftfahrtlayer, immer als Paar),
/// wie lange nach einem Fehlversuch zu warten ist und ab wann ein geladener
/// Stand gilt (nie im Flug). Diese Klasse holt die Liste der Ablage, lässt
/// die genannten Pakete auf dem Weg laden, den es für Pakete schon gibt
/// (`PackageDownloads`), und meldet dem Kern, was daraus wurde.
///
/// Große Pakete lädt sie nie: Die bietet der Kern als Meldung an.
@MainActor
final class UpdateLoader {
    /// Wird aufgerufen, wenn andere Daten in Gebrauch gekommen sind.
    var onChanged: (() -> Void)?

    private let core: FlightDeck
    private let downloads: PackageDownloads
    private let session: URLSession
    private let monitor = NWPathMonitor()
    private var worker: Task<Void, Never>?
    /// Die laufende Pause zwischen zwei Runden; sie endet vorzeitig, wenn
    /// die App wieder nach vorn kommt oder das Netz zurück ist.
    private var nap: Task<Void, Never>?
    private var observer: NSObjectProtocol?
    private var woken = false
    /// Ob das Gerät gerade Netz hat.
    private(set) var online = false
    /// Ob die Verbindung nach Menge kostet (Mobilfunk, persönlicher
    /// Hotspot).
    private(set) var expensive = false

    /// Länger als so viele Sekunden schläft die Schleife nie, damit sie
    /// nach einer Pause der App bald wieder fragt.
    private static let longestSleepS = 600.0
    /// Die Liste der Ablage ist klein; mehr als das wird nicht gelesen.
    private static let largestCatalogBytes = 4 << 20
    private static let snapshotKey = "ofdUpdates"

    init(core: FlightDeck, downloads: PackageDownloads) {
        self.core = core
        self.downloads = downloads
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 30
        configuration.timeoutIntervalForResource = 60
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        // Die Liste ist klein; sie darf auch über Mobilfunk kommen. Ob ein
        // Paket darüber geladen wird, entscheidet der Kern.
        configuration.allowsCellularAccess = true
        session = URLSession(configuration: configuration)
    }

    private var monotonic: Double { CACurrentMediaTime() }
    private var unix: Double { Date().timeIntervalSince1970 }

    /// Nennt dem Kern, was die App zuletzt gesichert hat: den Schalter „Nur
    /// im WLAN laden“, das letzte Nachsehen und was auf später verschoben
    /// ist. Ein unlesbarer Stand ändert nichts.
    func restore() {
        guard let snapshot = UserDefaults.standard.string(forKey: Self.snapshotKey) else { return }
        try? core.restoreUpdates(snapshot: snapshot)
    }

    /// Sichert den Stand des Kerns für den nächsten Start.
    func save() {
        UserDefaults.standard.set(core.updatesSnapshot(), forKey: Self.snapshotKey)
    }

    /// Beginnt nachzusehen: gleich, danach im Takt des Kerns und jedes
    /// Mal, wenn die App wieder nach vorn kommt oder das Netz zurück ist.
    func start() {
        guard worker == nil else { return }
        monitor.pathUpdateHandler = { [weak self] path in
            let online = path.status == .satisfied
            let expensive = path.isExpensive
            Task { @MainActor in self?.network(online: online, expensive: expensive) }
        }
        monitor.start(queue: DispatchQueue(label: "ofd.updates.netz"))
        observer = NotificationCenter.default.addObserver(
            forName: UIApplication.didBecomeActiveNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.wake() }
        }
        worker = Task { [weak self] in
            // Der erste Stand des Netzes kommt kurz nach dem Start.
            _ = try? await Task.sleep(for: .seconds(1))
            while !Task.isCancelled {
                guard let wait = await self?.round() else { return }
                await self?.pause(seconds: wait)
            }
        }
    }

    /// Der Stand für „Einstellungen“.
    func status() -> UpdateStatusView? {
        try? core.updateStatus(expensive: expensive, monotonicS: monotonic, unixS: unix)
    }

    /// Stellt „Nur im WLAN laden“ an oder ab und merkt es sich.
    func setWifiOnly(_ on: Bool) {
        try? core.setUpdatesWifiOnly(on: on)
        save()
        wake()
    }

    /// „Später“ an einem angebotenen Paket.
    func later(_ package: String) {
        try? core.updatesLater(package: package, monotonicS: monotonic, unixS: unix)
        save()
    }

    /// „Laden“ an einem angebotenen Paket: Das Angebot ist erledigt, das
    /// Paket lädt wie eines, das der Pilot unter „Einstellungen“ gewählt
    /// hat.
    func accept(_ package: String) {
        try? core.updatesAccept(package: package)
        downloads.install(named: package)
    }

    private func network(online: Bool, expensive: Bool) {
        let cameBack = online && !self.online
        let cheaper = !expensive && self.expensive
        self.online = online
        self.expensive = expensive
        // Ist das Netz zurück oder das WLAN da, lohnt die nächste Frage
        // sofort.
        if cameBack || cheaper { wake() }
    }

    private func wake() {
        woken = true
        nap?.cancel()
    }

    private func pause(seconds: Double) async {
        guard seconds > 0, !woken else { return }
        let sleeper = Task { _ = try? await Task.sleep(for: .seconds(seconds)) }
        nap = sleeper
        await sleeper.value
        nap = nil
    }

    /// Fragt den Kern, tut, was er verlangt, und nennt die Sekunden bis
    /// zur nächsten Frage. Jeder Weg hinaus meldet dem Kern, was aus dem
    /// Verlangten wurde.
    private func round() async -> Double {
        woken = false
        guard let plan = try? core.updatesPlan(
            online: online,
            expensive: expensive,
            monotonicS: monotonic,
            unixS: unix
        ) else {
            return 60
        }
        if plan.dataChanged { onChanged?() }
        var load = plan.load
        if plan.fetchCatalog {
            guard let listed = await fetchCatalog() else {
                save()
                return 1
            }
            load = listed
        }
        save()
        guard !load.isEmpty else {
            return min(max(plan.nextCheckS, 1), Self.longestSleepS)
        }
        for name in load {
            do {
                // Mit „Nur im WLAN laden“ auch dann nicht über Mobilfunk,
                // wenn das WLAN mitten im Laden wegfällt.
                try await downloads.loadQuietly(name, allowExpensive: !wifiOnly)
            } catch {
                failed(status: (error as? DownloadError)?.statusCode, retryAfter: nil, detail: Format.reason(error))
                save()
                return 1
            }
        }
        try? core.updatesLoaded(monotonicS: monotonic, unixS: unix)
        save()
        onChanged?()
        return 1
    }

    private var wifiOnly: Bool {
        status()?.wifiOnly ?? false
    }

    /// Holt die Liste der Ablage und gibt sie dem Kern. Liefert, was die
    /// App danach von selbst lädt; `nil`, wenn es scheiterte und der Kern
    /// das weiß.
    private func fetchCatalog() async -> [String]? {
        guard let url = URL(string: core.catalogUrl()), url.scheme == "https" else {
            failed(status: nil, retryAfter: nil, detail: nil)
            return nil
        }
        #if DEBUG
        // Nur zum Ansehen im Simulator: `-ofdCatalogFile <datei>` gibt dem
        // Kern eine Liste aus einer Datei statt der von der Ablage, etwa um
        // das Angebot eines großen Pakets zu zeigen.
        if let path = UserDefaults.standard.string(forKey: "ofdCatalogFile"),
           let data = FileManager.default.contents(atPath: path) {
            return read(catalog: data)
        }
        #endif
        var request = URLRequest(url: url)
        request.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")
        request.setValue("2022-11-28", forHTTPHeaderField: "X-GitHub-Api-Version")
        do {
            let (data, response) = try await session.data(for: request)
            let http = response as? HTTPURLResponse
            let status = http?.statusCode ?? 0
            guard status == 200 else {
                // Nennt die Ablage eine Wartezeit, hält der Kern sie ein.
                let retryAfter = http?.value(forHTTPHeaderField: "Retry-After")
                    .flatMap { Double($0.trimmingCharacters(in: .whitespaces)) }
                failed(status: status > 0 ? UInt16(exactly: status) : nil, retryAfter: retryAfter, detail: nil)
                return nil
            }
            guard data.count <= Self.largestCatalogBytes else {
                failed(status: nil, retryAfter: nil, detail: "Die Liste der Ablage ist zu groß.")
                return nil
            }
            return read(catalog: data)
        } catch {
            failed(status: nil, retryAfter: nil, detail: nil)
            return nil
        }
    }

    /// Gibt dem Kern die geholte Liste. Eine unlesbare Liste zählt er
    /// selbst als Fehlversuch.
    private func read(catalog data: Data) -> [String]? {
        guard let plan = try? core.updatesCatalog(
            json: data,
            expensive: expensive,
            monotonicS: monotonic,
            unixS: unix
        ) else {
            return nil
        }
        downloads.catalogChanged()
        return plan.load
    }

    private func failed(status: UInt16?, retryAfter: Double?, detail: String?) {
        try? core.updatesFailed(
            status: status,
            retryAfterS: retryAfter,
            detail: detail,
            monotonicS: monotonic,
            unixS: unix
        )
    }
}
