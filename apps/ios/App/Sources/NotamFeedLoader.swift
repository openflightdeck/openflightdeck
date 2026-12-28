import Foundation
import OFDCore
import QuartzCore
import UIKit

/// Holt das NOTAM-Paket von der Ablage des Laufs (NTM-006). Was wann zu
/// laden ist, sagt der Kern: Er nennt Adressen und Zielorte, prüft Signatur
/// und Prüfsummen, richtet das Paket ein und bestimmt nach einem Fehler,
/// wie lange zu warten ist. Diese Klasse holt nur, was er verlangt, und
/// meldet ihm, was daraus wurde.
///
/// Die Ablage ist während des Testlaufs ein privates Repository
/// (docs/decisions/0013-datenlauf.md). Den Lesezugang bringt nur ein Bau
/// für das eigene Gerät mit: `OFD_NOTAM_TOKEN` in `Local.xcconfig`, das
/// nicht eingecheckt ist. Ohne Zugang gibt es diese Klasse nicht, und die
/// App verhält sich wie bisher.
@MainActor
final class NotamFeedLoader {
    /// Wird aufgerufen, wenn ein neues Paket gilt.
    var onChanged: (() -> Void)?

    private let core: FlightDeck
    private let session: URLSession
    private let token: String
    private var worker: Task<Void, Never>?
    /// Die laufende Pause zwischen zwei Runden; sie endet vorzeitig, wenn
    /// die App wieder nach vorn kommt.
    private var nap: Task<Void, Never>?
    private var observer: NSObjectProtocol?
    /// Ob die App seit der letzten Runde wieder nach vorn gekommen ist.
    private var cameForward = false

    /// Länger als so viele Sekunden schläft die Schleife nie, damit sie
    /// nach einer Pause der App bald wieder nachfragt.
    private static let longestSleepS = 600.0
    /// Nur dorthin geht der Zugang mit.
    private static let host = "api.github.com"

    /// Der Lesezugang aus dem Bau; `nil`, wenn der Bau keinen mitbringt.
    static var buildToken: String? {
        let value = Bundle.main.object(forInfoDictionaryKey: "OFDNotamToken") as? String
        let token = value?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return token.isEmpty ? nil : token
    }

    init?(core: FlightDeck) {
        guard let token = Self.buildToken else { return nil }
        self.core = core
        self.token = token
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 30
        configuration.timeoutIntervalForResource = 120
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        // Das Paket hat unter 1 MB; es darf auch über Mobilfunk kommen.
        configuration.allowsCellularAccess = true
        session = URLSession(configuration: configuration, delegate: NoRedirects(), delegateQueue: nil)
    }

    private var monotonic: Double { CACurrentMediaTime() }
    private var unix: Double { Date().timeIntervalSince1970 }

    /// Beginnt nachzusehen: gleich, danach im Takt des Kerns und jedes
    /// Mal, wenn die App wieder nach vorn kommt.
    func start() {
        guard worker == nil else { return }
        observer = NotificationCenter.default.addObserver(
            forName: UIApplication.didBecomeActiveNotification,
            object: nil,
            queue: .main
        ) { [weak self] _ in
            Task { @MainActor in self?.wake() }
        }
        worker = Task { [weak self] in
            while !Task.isCancelled {
                guard let wait = await self?.round() else { return }
                await self?.pause(seconds: wait)
            }
        }
    }

    private func wake() {
        cameForward = true
        nap?.cancel()
    }

    private func pause(seconds: Double) async {
        guard seconds > 0, !cameForward else { return }
        let sleeper = Task { _ = try? await Task.sleep(for: .seconds(seconds)) }
        nap = sleeper
        await sleeper.value
        nap = nil
    }

    /// Fragt den Kern, lädt, was er verlangt, und nennt die Sekunden bis
    /// zur nächsten Frage.
    private func round() async -> Double {
        let eager = cameForward
        cameForward = false
        guard let plan = try? core.notamFeedPlan(eager: eager, monotonicS: monotonic, unixS: unix) else {
            return 60
        }
        guard !plan.requests.isEmpty else {
            return min(max(plan.nextCheckS, 1), Self.longestSleepS)
        }
        for request in plan.requests {
            // Nach einem Fehlversuch nennt der Kern bei der nächsten Frage
            // die Wartezeit.
            guard await load(request) else { return 1 }
        }
        // Prüfen und Einrichten läuft neben der Anzeige.
        let core = self.core
        let monotonicS = monotonic
        let unixS = unix
        let progress = try? await Task.detached(priority: .utility) {
            try core.notamFeedAdvance(monotonicS: monotonicS, unixS: unixS)
        }.value
        // Lehnt der Kern ab, was geladen wurde, hat er das selbst als
        // Fehlversuch gezählt.
        guard let progress else { return 1 }
        if progress.installed { onChanged?() }
        return progress.more ? 0 : 1
    }

    /// Lädt eine Adresse an ihren Zielort. `false`, wenn das scheitert;
    /// der Kern weiß es dann schon.
    private func load(_ feed: NotamFeedRequestView) async -> Bool {
        // Der Zugang geht nur verschlüsselt und nur an die Ablage.
        guard let url = URL(string: feed.url), url.scheme == "https", url.host == Self.host else {
            failed(status: nil, retryAfter: nil)
            return false
        }
        var request = URLRequest(url: url)
        request.setValue(feed.accept, forHTTPHeaderField: "Accept")
        request.setValue("Bearer \(token)", forHTTPHeaderField: "Authorization")
        request.setValue("2022-11-28", forHTTPHeaderField: "X-GitHub-Api-Version")
        do {
            let (data, response) = try await session.data(for: request)
            let http = response as? HTTPURLResponse
            let status = http?.statusCode ?? 0
            guard status == 200 else {
                // Nennt die Ablage eine Wartezeit, hält der Kern sie ein.
                let retryAfter = http?.value(forHTTPHeaderField: "Retry-After")
                    .flatMap { Double($0.trimmingCharacters(in: .whitespaces)) }
                failed(status: status > 0 ? UInt16(exactly: status) : nil, retryAfter: retryAfter)
                return false
            }
            // Mehr, als der Kern erlaubt, kommt nicht auf das Gerät.
            guard UInt64(data.count) <= feed.maxBytes else {
                failed(status: nil, retryAfter: nil)
                return false
            }
            try data.write(to: URL(fileURLWithPath: feed.targetPath), options: .atomic)
            return true
        } catch {
            failed(status: nil, retryAfter: nil)
            return false
        }
    }

    private func failed(status: UInt16?, retryAfter: Double?) {
        try? core.notamFeedFailed(status: status, retryAfterS: retryAfter, monotonicS: monotonic, unixS: unix)
    }
}

/// Folgt keiner Weiterleitung: Der Zugang zur Ablage soll nie an eine
/// andere Adresse gehen als die, die der Kern genannt hat. Eine
/// Weiterleitung zählt dann als Fehlversuch.
private final class NoRedirects: NSObject, URLSessionTaskDelegate {
    func urlSession(
        _ session: URLSession,
        task: URLSessionTask,
        willPerformHTTPRedirection response: HTTPURLResponse,
        newRequest request: URLRequest,
        completionHandler: @escaping (URLRequest?) -> Void
    ) {
        completionHandler(nil)
    }
}
