import Foundation
import OFDCore
import QuartzCore

/// Holt METAR und TAF aus dem Netz (WX-005). Was wann zu laden ist, sagt der
/// Kern: Er nennt die Adressen, liest die Antwort und bestimmt nach einem
/// Fehler oder der Antwort 429, wie lange zu warten ist. Diese Klasse holt
/// nur, was er verlangt, und meldet ihm, was daraus wurde.
@MainActor
final class WeatherLoader {
    /// Wird aufgerufen, wenn neue Meldungen im Bestand sind.
    var onChanged: (() -> Void)?

    private let core: FlightDeck
    private let session: URLSession
    private var worker: Task<Void, Never>?
    /// Die letzten Meldungen als Datei, damit sie nach einem Neustart ohne
    /// Netz mit ihrem Alter wieder dastehen.
    private let file: URL

    /// Länger als so viele Sekunden schläft die Schleife nie, damit sie
    /// nach einer Pause der App bald wieder nachfragt.
    private static let longestSleepS = 600.0

    init(core: FlightDeck) {
        self.core = core
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 30
        configuration.timeoutIntervalForResource = 60
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        // Wetter ist klein; es darf auch über Mobilfunk kommen.
        configuration.allowsCellularAccess = true
        session = URLSession(configuration: configuration)
        let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
        file = caches.appendingPathComponent("wetter.json")
    }

    private var monotonic: Double { CACurrentMediaTime() }
    private var unix: Double { Date().timeIntervalSince1970 }

    /// Stellt den letzten Bestand wieder her und beginnt zu laden.
    func start() {
        guard worker == nil else { return }
        if let snapshot = try? String(contentsOf: file, encoding: .utf8) {
            // Ein unlesbarer Stand ändert nichts; dann wird neu geladen.
            try? core.weatherRestore(snapshot: snapshot, monotonicS: monotonic, unixS: unix)
        }
        worker = Task { [weak self] in
            while !Task.isCancelled {
                guard let wait = await self?.round() else { return }
                try? await Task.sleep(for: .seconds(wait))
            }
        }
    }

    /// Fragt den Kern, lädt, was er verlangt, und nennt die Sekunden bis
    /// zur nächsten Frage.
    private func round() async -> Double {
        guard let plan = try? core.weatherPlan(monotonicS: monotonic, unixS: unix) else {
            return 60
        }
        guard !plan.requests.isEmpty else {
            return min(max(plan.nextCheckS, 1), Self.longestSleepS)
        }
        var changed = false
        for request in plan.requests {
            if await load(request) { changed = true }
        }
        if changed {
            if let snapshot = core.weatherSnapshot() {
                try? snapshot.write(to: file, atomically: true, encoding: .utf8)
            }
            onChanged?()
        }
        // Gleich noch einmal fragen: Der Kern nennt dann die Frist.
        return 1
    }

    /// Lädt eine Adresse und gibt dem Kern die Antwort oder den Fehler.
    /// `true`, wenn neue Meldungen im Bestand sind.
    private func load(_ request: WeatherRequestView) async -> Bool {
        guard let url = URL(string: request.url) else {
            try? core.weatherFailed(kind: request.kind, status: nil, retryAfterS: nil, monotonicS: monotonic, unixS: unix)
            return false
        }
        do {
            let (data, response) = try await session.data(from: url)
            let http = response as? HTTPURLResponse
            let status = http?.statusCode ?? 0
            if status == 200, let body = String(data: data, encoding: .utf8) {
                // Lässt sich nichts davon lesen, zählt der Kern das selbst
                // als Fehlversuch.
                return (try? core.weatherIngest(kind: request.kind, body: body, monotonicS: monotonic, unixS: unix)) != nil
            }
            // Nennt die Quelle eine Wartezeit, hält der Kern sie ein.
            let retryAfter = http?.value(forHTTPHeaderField: "Retry-After")
                .flatMap { Double($0.trimmingCharacters(in: .whitespaces)) }
            try? core.weatherFailed(
                kind: request.kind,
                status: status > 0 ? UInt16(exactly: status) : nil,
                retryAfterS: retryAfter,
                monotonicS: monotonic,
                unixS: unix
            )
        } catch {
            try? core.weatherFailed(kind: request.kind, status: nil, retryAfterS: nil, monotonicS: monotonic, unixS: unix)
        }
        return false
    }
}
