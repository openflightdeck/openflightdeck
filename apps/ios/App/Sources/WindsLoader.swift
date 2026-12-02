import Foundation
import OFDCore
import QuartzCore

/// Holt den Höhenwind für den offenen Flug aus dem Netz (WX-004). Was wann
/// zu laden ist, sagt der Kern: Er nennt die Adresse bei Open-Meteo, liest
/// die Antwort und bestimmt nach einem Fehler, wie lange zu warten ist.
/// Diese Klasse holt nur, was er verlangt, und meldet ihm, was daraus wurde.
///
/// Mit der Adresse gehen Punkte entlang der Route und der Zeitraum des Flugs
/// an Open-Meteo, sonst nichts.
@MainActor
final class WindsLoader {
    /// Wird aufgerufen, wenn eine neue Vorhersage im Bestand ist.
    var onChanged: (() -> Void)?

    private let core: FlightDeck
    private let session: URLSession
    private var worker: Task<Void, Never>?
    /// Die letzte Vorhersage als Datei, damit sie nach einem Neustart ohne
    /// Netz mit ihrem Alter wieder dasteht.
    private let file: URL
    /// Ob sich Route, Flughöhe oder Abflugzeit geändert haben, seit der Kern
    /// zuletzt gefragt wurde.
    private var asked = false

    /// Länger als so viele Sekunden schläft die Schleife nie, damit sie
    /// nach einer Pause der App bald wieder nachfragt.
    private static let longestSleepS = 600.0

    init(core: FlightDeck) {
        self.core = core
        let configuration = URLSessionConfiguration.ephemeral
        configuration.timeoutIntervalForRequest = 30
        configuration.timeoutIntervalForResource = 60
        configuration.requestCachePolicy = .reloadIgnoringLocalCacheData
        // Die Antwort ist klein; sie darf auch über Mobilfunk kommen.
        configuration.allowsCellularAccess = true
        session = URLSession(configuration: configuration)
        let caches = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)[0]
        file = caches.appendingPathComponent("hoehenwind.json")
    }

    private var monotonic: Double { CACurrentMediaTime() }
    private var unix: Double { Date().timeIntervalSince1970 }

    /// Stellt die letzte Vorhersage wieder her und beginnt zu laden.
    func start() {
        guard worker == nil else { return }
        if let snapshot = try? String(contentsOf: file, encoding: .utf8) {
            // Ein unlesbarer Stand ändert nichts; dann wird neu geladen.
            try? core.windsRestore(snapshot: snapshot, monotonicS: monotonic, unixS: unix)
        }
        worker = Task { [weak self] in
            while !Task.isCancelled {
                guard let wait = await self?.round() else { return }
                // In Schritten schlafen: Nach einer Änderung am Flug fragt
                // die Schleife gleich wieder.
                var slept = 0.0
                while slept < wait, !Task.isCancelled {
                    if self?.takeAsk() ?? true { break }
                    try? await Task.sleep(for: .seconds(1))
                    slept += 1
                }
            }
        }
    }

    /// Der Flug hat sich geändert: Der Kern soll bald sagen, ob dafür eine
    /// andere Vorhersage zu laden ist.
    func flightChanged() {
        asked = true
    }

    private func takeAsk() -> Bool {
        let was = asked
        asked = false
        return was
    }

    /// Fragt den Kern, lädt, was er verlangt, und nennt die Sekunden bis
    /// zur nächsten Frage.
    private func round() async -> Double {
        guard let plan = try? core.windsPlan(monotonicS: monotonic, unixS: unix) else {
            return 60
        }
        guard let address = plan.url else {
            return min(max(plan.nextCheckS, 1), Self.longestSleepS)
        }
        if await load(address) {
            if let snapshot = core.windsSnapshot() {
                try? snapshot.write(to: file, atomically: true, encoding: .utf8)
            }
            onChanged?()
        }
        // Gleich noch einmal fragen: Der Kern nennt dann die Frist.
        return 1
    }

    /// Lädt die Adresse und gibt dem Kern die Antwort oder den Fehler.
    /// `true`, wenn eine neue Vorhersage im Bestand ist.
    private func load(_ address: String) async -> Bool {
        guard let url = URL(string: address) else {
            try? core.windsFailed(status: nil, retryAfterS: nil, monotonicS: monotonic, unixS: unix)
            return false
        }
        do {
            let (data, response) = try await session.data(from: url)
            let http = response as? HTTPURLResponse
            let status = http?.statusCode ?? 0
            if status == 200, let body = String(data: data, encoding: .utf8) {
                // Lässt sich nichts davon lesen, zählt der Kern das selbst
                // als Fehlversuch.
                return (try? core.windsIngest(body: body, monotonicS: monotonic, unixS: unix)) != nil
            }
            // Nennt die Quelle eine Wartezeit, hält der Kern sie ein.
            let retryAfter = http?.value(forHTTPHeaderField: "Retry-After")
                .flatMap { Double($0.trimmingCharacters(in: .whitespaces)) }
            try? core.windsFailed(
                status: status > 0 ? UInt16(exactly: status) : nil,
                retryAfterS: retryAfter,
                monotonicS: monotonic,
                unixS: unix
            )
        } catch {
            try? core.windsFailed(status: nil, retryAfterS: nil, monotonicS: monotonic, unixS: unix)
        }
        return false
    }
}
