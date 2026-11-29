import AVFoundation
import Foundation
import UserNotifications

/// Der Warnton und die Mitteilung auf dem Sperrbildschirm. Wann ein Ton
/// fällig ist, entscheidet der Kern; hier wird nur gespielt.
final class AlertSound {
    private var player: AVAudioPlayer?
    private var notificationsAllowed = false

    /// Bereitet Ton und Mitteilungen vor. Die Mitteilung braucht die
    /// Erlaubnis des Piloten; ohne sie bleibt es beim Ton.
    func prepare() {
        do {
            // Der Ton soll auch bei stummgeschaltetem Gerät, mit Musik im
            // Hintergrund und bei gesperrtem Bildschirm zu hören sein.
            try AVAudioSession.sharedInstance().setCategory(.playback, options: [.mixWithOthers, .duckOthers])
            player = try AVAudioPlayer(data: Self.tone(), fileTypeHint: AVFileType.wav.rawValue)
            player?.prepareToPlay()
        } catch {
            player = nil
        }
        UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound]) { [weak self] allowed, _ in
            DispatchQueue.main.async { self?.notificationsAllowed = allowed }
        }
    }

    /// Spielt den Warnton.
    func play() {
        guard let player else { return }
        try? AVAudioSession.sharedInstance().setActive(true)
        player.currentTime = 0
        player.play()
    }

    /// Zeigt die Warnung als Mitteilung, wenn die App nicht vorn liegt.
    func notify(title: String, body: String) {
        guard notificationsAllowed else { return }
        let content = UNMutableNotificationContent()
        content.title = title
        content.body = body
        // Der Ton kommt aus `play`; zwei Töne übereinander wären einer zu viel.
        content.interruptionLevel = .timeSensitive
        let request = UNNotificationRequest(identifier: "ofd-luftraumwarnung", content: content, trigger: nil)
        UNUserNotificationCenter.current().add(request)
    }

    /// Drei kurze Töne von 880 Hz als WAV-Datei im Speicher. Selbst erzeugt,
    /// damit keine fremde Tondatei im Bündel liegen muss.
    private static func tone() -> Data {
        let rate = 22_050
        let beep = 0.16, gap = 0.09
        var samples: [Int16] = []
        for index in 0..<3 {
            let count = Int(beep * Double(rate))
            for step in 0..<count {
                let time = Double(step) / Double(rate)
                // Kurzes Ein- und Ausblenden gegen Knacken.
                let fade = min(1, min(time, beep - time) / 0.01)
                let value = sin(2 * .pi * 880 * time) * 0.8 * fade
                samples.append(Int16(value * Double(Int16.max)))
            }
            if index < 2 {
                samples.append(contentsOf: [Int16](repeating: 0, count: Int(gap * Double(rate))))
            }
        }
        var data = Data()
        func append<T: FixedWidthInteger>(_ value: T) {
            withUnsafeBytes(of: value.littleEndian) { data.append(contentsOf: $0) }
        }
        let bytes = UInt32(samples.count * 2)
        data.append(contentsOf: Array("RIFF".utf8))
        append(36 + bytes)
        data.append(contentsOf: Array("WAVEfmt ".utf8))
        append(UInt32(16))
        append(UInt16(1))            // PCM
        append(UInt16(1))            // ein Kanal
        append(UInt32(rate))
        append(UInt32(rate * 2))     // Bytes je Sekunde
        append(UInt16(2))            // Bytes je Abtastwert
        append(UInt16(16))           // Bit je Abtastwert
        data.append(contentsOf: Array("data".utf8))
        append(bytes)
        for sample in samples { append(sample) }
        return data
    }
}
