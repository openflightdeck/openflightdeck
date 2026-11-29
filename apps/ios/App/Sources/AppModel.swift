import Foundation
import Observation
import OFDCore
import QuartzCore
import UIKit

/// Was die Bedienelemente über der Karte zeigen. Nur wenn sich hier etwas
/// ändert, zeichnet SwiftUI neu; die Karte selbst läuft an SwiftUI vorbei.
struct Hud: Equatable {
    var groundSpeed = "–"
    var track = "–"
    var altitude = "–"
    var accuracyNote: String?
    var positionNotice: String? = "Warte auf Position"
    var trackUp = true
    var follow = true
    var night = false
    var simulating = false
    var dataLabel = ""
    var dataCredits = ""
    var dataNotices: [String] = []
}

/// Verbindet Oberfläche und Kern: reicht Aktionen als Commands weiter und
/// holt in festem Takt den Stand ab.
@Observable
@MainActor
final class AppModel {
    private(set) var hud = Hud()
    /// Zählt hoch, wenn die Karte ihren Stil neu laden muss: nach einem
    /// Wechsel des Farbschemas oder der Pakete.
    private(set) var styleVersion = 0
    /// Meldung, wenn der Kern nicht starten konnte oder eine Aktion scheitert.
    var message: String?
    var inspection: InspectionView?
    var showsData = false

    @ObservationIgnored let core: FlightDeck?
    @ObservationIgnored let downloads: PackageDownloads
    /// Bekommt in jedem Takt den Stand für Kamera und Overlay.
    @ObservationIgnored var onFrame: ((Frame) -> Void)?
    @ObservationIgnored private let location = LocationSource()
    @ObservationIgnored private var link: CADisplayLink?

    /// Takt der Anzeige in Hertz. Der Kern meldet den Verlust der Position
    /// 1,8 s nach dem letzten Fix; mit diesem Takt steht der Hinweis nach
    /// höchstens 1,9 s auf dem Bildschirm (MAP-004).
    static let ticksPerSecond = 10

    init() {
        let library = FileManager.default.urls(for: .libraryDirectory, in: .userDomainMask)[0]
        // Ordner ohne Leerzeichen im Namen, damit die Adressen der Kacheln
        // schlicht bleiben.
        var packages = library.appendingPathComponent("Pakete", isDirectory: true)
        let staging = library.appendingPathComponent("Pakete-Arbeit", isDirectory: true)
        try? FileManager.default.createDirectory(at: packages, withIntermediateDirectories: true)
        // Die Pakete lassen sich jederzeit neu laden und gehören nicht ins Backup.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? packages.setResourceValues(values)

        // Die Schriften der Karte liegen im Bündel. Fehlen sie, zeichnet der
        // Kern einen Stil ohne Beschriftung, statt nach Schriften zu fragen,
        // die es nicht gibt.
        var glyphs = Bundle.main.url(forResource: "Schriften", withExtension: nil)
        if let folder = glyphs,
           !FileManager.default.fileExists(atPath: folder.appendingPathComponent("NotoSans-Regular/0-255.pbf").path) {
            glyphs = nil
        }
        do {
            core = try FlightDeck(
                packagesDir: packages.path,
                stagingDir: staging.path,
                glyphsDir: glyphs?.path
            )
        } catch {
            core = nil
            message = "Der Kern startet nicht: \(error.localizedDescription)"
        }
        downloads = PackageDownloads(core: core)
        downloads.onInstalled = { [weak self] in self?.dataChanged() }
    }

    func start() {
        guard link == nil, let core else { return }
        location.onFix = { [weak self] fix in
            // Ein abgelehnter Fix ändert nichts; der Kern zeigt dann weiter
            // den letzten gültigen oder meldet den Verlust.
            try? self?.core?.reportPosition(fix: fix)
        }
        location.onUnavailable = { [weak self] time in
            try? self?.core?.reportPositionUnavailable(monotonicS: time)
        }
        location.start()
        // Die Karte wird im Flug angesehen, nicht bedient: Der Bildschirm
        // darf sich nicht von selbst sperren.
        UIApplication.shared.isIdleTimerDisabled = true

        let arguments = UserDefaults.standard
        if arguments.bool(forKey: "ofdSimulation") { setSimulation(true) }
        if arguments.bool(forKey: "ofdNight") { setNight(true) }
        if arguments.bool(forKey: "ofdNorthUp") { try? core.setTrackUp(trackUp: false) }

        let link = CADisplayLink(target: DisplayLinkTarget { [weak self] in self?.tick() },
                                 selector: #selector(DisplayLinkTarget.fire))
        let rate = Float(Self.ticksPerSecond)
        link.preferredFrameRateRange = CAFrameRateRange(minimum: rate, maximum: rate, preferred: rate)
        link.add(to: .main, forMode: .common)
        self.link = link

        // Beim Start prüft der Kern große Dateien nur gegen ihre Größe; die
        // volle Prüfung läuft hier nach, ohne die Anzeige aufzuhalten.
        Task.detached(priority: .utility) { [weak self] in
            try? core.verifyPackages()
            await self?.dataChanged()
        }
        if hudNeedsData(core) { showsData = true }
    }

    private func hudNeedsData(_ core: FlightDeck) -> Bool {
        guard let frame = try? core.frame(monotonicS: CACurrentMediaTime(), unixS: Date().timeIntervalSince1970) else {
            return false
        }
        return frame.dataNotices.contains { $0.contains("nicht geladen") }
    }

    private func tick() {
        guard let core else { return }
        do {
            let frame = try core.frame(
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
            onFrame?(frame)
            let next = Self.hud(from: frame)
            if next != hud { hud = next }
        } catch {
            message = error.localizedDescription
        }
    }

    private static func hud(from frame: Frame) -> Hud {
        var hud = Hud()
        if let ownship = frame.ownship {
            hud.groundSpeed = ownship.groundSpeedKt.map { String(format: "%.0f kt", $0) } ?? "–"
            // Der Kurs steht missweisend da, wie Kompass und Kursangaben im
            // Cockpit; lässt sich die Missweisung nicht bestimmen,
            // rechtweisend und so bezeichnet.
            if let magnetic = ownship.trackMagneticDeg {
                hud.track = String(format: "%03.0f° mw", magnetic.rounded().truncatingRemainder(dividingBy: 360))
            } else if let trueTrack = ownship.trackTrueDeg {
                hud.track = String(format: "%03.0f° rw", trueTrack.rounded().truncatingRemainder(dividingBy: 360))
            }
            hud.altitude = ownship.gnssAltitudeFt.map { String(format: "%.0f ft", ($0 / 10).rounded() * 10) } ?? "–"
            if ownship.poorAccuracy {
                hud.accuracyNote = String(format: "Position ungenau (±%.0f m)", ownship.accuracyM)
            }
        }
        hud.positionNotice = frame.positionNotice
        if let notice = frame.positionNotice, let age = frame.lastFixAgeS {
            // Auf ganze Sekunden, bei längeren Zeiten gröber, damit die
            // Anzeige nicht unnötig oft neu zeichnet.
            let text: String
            switch age {
            case ..<60: text = "\(Int(age)) s"
            case ..<3600: text = "\(Int(age / 60)) min"
            default: text = "über einer Stunde"
            }
            hud.positionNotice = "\(notice) · letzter Fix vor \(text)"
        }
        hud.trackUp = frame.trackUp
        hud.follow = frame.follow
        hud.night = frame.night
        hud.simulating = frame.simulating
        hud.dataLabel = frame.dataLabel
        hud.dataCredits = frame.dataCredits.joined(separator: " · ")
        hud.dataNotices = frame.dataNotices
        return hud
    }

    // Jede Aktion der Oberfläche ist ein Command des Kerns.

    private func run(_ action: (FlightDeck) throws -> Void) {
        guard let core else { return }
        do { try action(core) } catch { message = error.localizedDescription }
    }

    func toggleOrientation() {
        let trackUp = !hud.trackUp
        run { try $0.setTrackUp(trackUp: trackUp) }
    }

    func setFollow(_ follow: Bool) {
        guard follow != hud.follow else { return }
        run { try $0.setFollow(follow: follow) }
    }

    func setNight(_ night: Bool) {
        run { try $0.setNight(night: night) }
        styleVersion += 1
    }

    func setSimulation(_ on: Bool) {
        run { try $0.setSimulation(on: on, monotonicS: CACurrentMediaTime()) }
    }

    /// „Was ist hier“ für einen Ort; `radiusM` ist der Umkreis eines Fingers
    /// beim aktuellen Maßstab.
    func inspect(latitude: Double, longitude: Double, radiusM: Double) {
        run {
            inspection = try $0.inspect(
                lat: latitude,
                lon: longitude,
                radiusM: radiusM,
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
        }
    }

    func clearInspection() {
        inspection = nil
        run { try $0.clearInspection() }
    }

    /// Die Pakete auf dem Gerät haben sich geändert: Die Karte lädt ihren
    /// Stil neu.
    func dataChanged() {
        styleVersion += 1
    }

    /// Der Kartenstil als Datei, wie MapLibre ihn laden kann.
    func writeStyle() -> URL? {
        guard let core else { return nil }
        #if DEBUG
        // Nur beim Entwickeln im Simulator: ein Stil aus einer Datei, um
        // Farben und Zoomstufen auszuprobieren, ohne den Kern neu zu bauen
        // (`cargo run -p ofd-core --example map_style`).
        if let path = UserDefaults.standard.string(forKey: "ofdStyleFile") {
            return URL(fileURLWithPath: path)
        }
        #endif
        let directory = FileManager.default.temporaryDirectory
        // Ein neuer Name je Fassung, damit MapLibre nicht die alte Datei
        // aus seinem Zwischenspeicher nimmt.
        let url = directory.appendingPathComponent("kartenstil-\(styleVersion).json")
        do {
            try core.mapStyle().data(using: .utf8)?.write(to: url, options: .atomic)
            return url
        } catch {
            message = "Der Kartenstil ließ sich nicht schreiben: \(error.localizedDescription)"
            return nil
        }
    }
}

/// `CADisplayLink` hält sein Ziel fest; dieses kleine Objekt verhindert,
/// dass daraus ein Kreis mit dem Modell wird.
private final class DisplayLinkTarget {
    private let action: () -> Void
    init(action: @escaping () -> Void) { self.action = action }
    @objc func fire() { action() }
}
