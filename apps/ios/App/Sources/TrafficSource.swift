import Darwin
import Foundation
import Network
import Observation
import OFDCore
import QuartzCore

/// Hört auf einen Verkehrsempfänger im selben WLAN und reicht an den Kern
/// durch, was ankommt (TRF-004): GDL90-Datagramme über UDP, wie Stratux und
/// viele ADS-B-Empfänger sie senden, und die NMEA-Sätze eines FLARM über UDP
/// oder über eine TCP-Verbindung zum Gerät. Gelesen und gedeutet wird alles
/// im Kern. Die App zeichnet davon nichts auf (TRF-003).
@Observable
@MainActor
final class TrafficSource {
    /// Der übliche Port für GDL90.
    static let gdl90Port: UInt16 = 4000
    /// Der übliche Port für NMEA über UDP.
    static let nmeaPort: UInt16 = 10110
    /// Der übliche Port für NMEA über TCP.
    static let nmeaStreamPort: UInt16 = 2000

    private static let onKey = "ofdTraffic"
    private static let addressKey = "ofdTrafficNmea"

    /// Ob auf einen Empfänger gehört wird.
    private(set) var isOn = false
    /// Adresse eines Geräts, das seine NMEA-Sätze über TCP anbietet, etwa
    /// `192.168.1.1:2000`; leer, wenn es keines gibt.
    private(set) var streamAddress = ""
    /// Was beim Einrichten schiefging, für den Bildschirm „Einstellungen“.
    private(set) var problem: String?
    /// Wie die TCP-Verbindung steht, wenn eine Adresse eingetragen ist.
    private(set) var streamState: String?

    @ObservationIgnored private let core: FlightDeck
    @ObservationIgnored private var ports: [UdpPort] = []
    @ObservationIgnored private var stream: NWConnection?
    @ObservationIgnored private var retry: Task<Void, Never>?

    init(core: FlightDeck) {
        self.core = core
    }

    /// Stellt her, was der Pilot zuletzt eingestellt hat.
    func restore() {
        let defaults = UserDefaults.standard
        streamAddress = defaults.string(forKey: Self.addressKey) ?? ""
        if defaults.bool(forKey: Self.onKey) { open() }
    }

    func setOn(_ on: Bool) {
        guard on != isOn else { return }
        UserDefaults.standard.set(on, forKey: Self.onKey)
        if on { open() } else { close() }
    }

    /// Setzt die Adresse für NMEA über TCP; leer nimmt sie zurück.
    func setStreamAddress(_ text: String) {
        let address = text.trimmingCharacters(in: .whitespaces)
        guard address != streamAddress else { return }
        streamAddress = address
        UserDefaults.standard.set(address, forKey: Self.addressKey)
        if isOn { connect() }
    }

    private func open() {
        isOn = true
        problem = nil
        // Beide Ports melden sich auf der Hauptschlange.
        let gdl90 = UdpPort(port: Self.gdl90Port) { [weak self] datagram in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.gdl90(datagram)
            }
        }
        let nmea = UdpPort(port: Self.nmeaPort) { [weak self] datagram in
            MainActor.assumeIsolated {
                guard let self else { return }
                self.nmea(datagram)
            }
        }
        ports = [gdl90, nmea].compactMap { $0 }
        if gdl90 == nil {
            // Ein anderes Programm auf dem Gerät hält den Port.
            problem = "Der Port \(Self.gdl90Port) für GDL90 ließ sich nicht öffnen."
        }
        connect()
    }

    private func close() {
        isOn = false
        for port in ports { port.close() }
        ports = []
        disconnect()
        streamState = nil
        problem = nil
        // Ohne Empfänger gibt es kein Verkehrsbild; ein stehen gebliebenes
        // wäre schlimmer als keines.
        try? core.trafficClear()
    }

    private func gdl90(_ datagram: Data) {
        // Was sich nicht lesen lässt, zählt der Kern.
        try? core.trafficGdl90(datagram: datagram, monotonicS: CACurrentMediaTime())
    }

    private func nmea(_ bytes: Data) {
        try? core.trafficNmea(bytes: bytes, monotonicS: CACurrentMediaTime())
    }

    // MARK: NMEA über TCP

    private func disconnect() {
        retry?.cancel()
        retry = nil
        stream?.cancel()
        stream = nil
    }

    /// Verbindet sich mit dem Gerät unter `streamAddress`, wenn eine
    /// Adresse eingetragen ist.
    private func connect() {
        disconnect()
        guard !streamAddress.isEmpty else {
            streamState = nil
            return
        }
        let parts = streamAddress.split(separator: ":", omittingEmptySubsequences: false)
        let wantedPort = parts.count > 1 ? UInt16(parts[1]) : Self.nmeaStreamPort
        guard parts.count <= 2, let first = parts.first, !first.isEmpty,
              let number = wantedPort, let port = NWEndpoint.Port(rawValue: number) else {
            streamState = "Die Adresse ist nicht lesbar. Beispiel: 192.168.1.1:2000"
            return
        }
        let connection = NWConnection(host: NWEndpoint.Host(String(first)), port: port, using: .tcp)
        stream = connection
        streamState = "Verbindet mit \(streamAddress)"
        connection.stateUpdateHandler = { [weak self, weak connection] state in
            MainActor.assumeIsolated {
                guard let self, let connection else { return }
                self.streamChanged(connection, state)
            }
        }
        connection.start(queue: .main)
        receive(on: connection)
    }

    private func streamChanged(_ connection: NWConnection, _ state: NWConnection.State) {
        guard stream === connection else { return }
        switch state {
        case .ready:
            streamState = "Verbunden mit \(streamAddress)"
        case .waiting(let error), .failed(let error):
            streamState = "Keine Verbindung zu \(streamAddress): \(error.localizedDescription)"
            reconnectLater()
        default:
            break
        }
    }

    private func receive(on connection: NWConnection) {
        connection.receive(minimumIncompleteLength: 1, maximumLength: 4096) { [weak self, weak connection] data, _, finished, error in
            MainActor.assumeIsolated {
                guard let self, let connection, self.stream === connection else { return }
                if let data, !data.isEmpty { self.nmea(data) }
                if finished || error != nil {
                    self.streamState = "Die Verbindung zu \(self.streamAddress) ist beendet."
                    self.reconnectLater()
                } else {
                    self.receive(on: connection)
                }
            }
        }
    }

    /// Versucht es nach fünf Sekunden noch einmal, solange auf einen
    /// Empfänger gehört wird.
    private func reconnectLater() {
        stream?.cancel()
        stream = nil
        guard retry == nil else { return }
        retry = Task { [weak self] in
            try? await Task.sleep(for: .seconds(5))
            guard !Task.isCancelled, let self else { return }
            self.retry = nil
            if self.isOn { self.connect() }
        }
    }
}

/// Ein offener UDP-Port. Nimmt Datagramme an, die an das Gerät selbst oder
/// an alle im Netz gehen, und reicht sie auf der Hauptschlange weiter.
/// Ein gewöhnlicher Socket, weil Network.framework Rundsendungen nicht
/// empfängt.
private final class UdpPort {
    private let source: DispatchSourceRead

    init?(port: UInt16, onDatagram: @escaping (Data) -> Void) {
        let descriptor = socket(AF_INET, SOCK_DGRAM, IPPROTO_UDP)
        guard descriptor >= 0 else { return nil }
        var yes: Int32 = 1
        let size = socklen_t(MemoryLayout<Int32>.size)
        setsockopt(descriptor, SOL_SOCKET, SO_REUSEADDR, &yes, size)
        setsockopt(descriptor, SOL_SOCKET, SO_REUSEPORT, &yes, size)
        var address = sockaddr_in()
        address.sin_len = UInt8(MemoryLayout<sockaddr_in>.size)
        address.sin_family = sa_family_t(AF_INET)
        address.sin_port = port.bigEndian
        address.sin_addr = in_addr(s_addr: INADDR_ANY)
        let bound = withUnsafePointer(to: &address) { pointer in
            pointer.withMemoryRebound(to: sockaddr.self, capacity: 1) {
                bind(descriptor, $0, socklen_t(MemoryLayout<sockaddr_in>.size))
            }
        }
        guard bound == 0, fcntl(descriptor, F_SETFL, fcntl(descriptor, F_GETFL) | O_NONBLOCK) != -1 else {
            Darwin.close(descriptor)
            return nil
        }
        source = DispatchSource.makeReadSource(fileDescriptor: descriptor, queue: .main)
        source.setEventHandler {
            // Ein GDL90-Datagramm ist höchstens einige hundert Bytes lang.
            let capacity = 4096
            var buffer = [UInt8](repeating: 0, count: capacity)
            while true {
                let count = recv(descriptor, &buffer, capacity, 0)
                guard count > 0 else { break }
                onDatagram(Data(buffer[0..<count]))
            }
        }
        source.setCancelHandler { Darwin.close(descriptor) }
        source.resume()
    }

    func close() {
        source.cancel()
    }
}
