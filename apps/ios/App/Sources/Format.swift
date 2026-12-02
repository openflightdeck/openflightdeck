import Foundation
import OFDCore

/// Zahlen für die Anzeige, in deutscher Schreibweise. Hier wird nur
/// formatiert; die Werte kommen fertig gerechnet aus dem Kern.
enum Format {
    private static let german = Locale(identifier: "de_DE")

    /// Zahl mit Dezimalkomma und fester Zahl von Nachkommastellen.
    static func decimal(_ value: Double, _ digits: Int) -> String {
        value.formatted(.number.precision(.fractionLength(digits)).grouping(.never).locale(german))
    }

    /// Entfernung in Seemeilen: unter 100 NM mit einer Nachkommastelle.
    static func nauticalMiles(_ value: Double) -> String {
        "\(decimal(value, value < 100 ? 1 : 0)) NM"
    }

    /// Richtung in ganzen Grad mit drei Stellen, z.B. `072°`.
    static func degrees(_ value: Double) -> String {
        let whole = Int(value.rounded()) % 360
        return String(format: "%03d°", whole < 0 ? whole + 360 : whole)
    }

    /// Flugzeit: unter einer Stunde in Minuten, sonst Stunden und Minuten.
    static func flightTime(_ seconds: Double) -> String {
        let minutes = Int((seconds / 60).rounded())
        return minutes < 60 ? "\(minutes) min" : String(format: "%d:%02d h", minutes / 60, minutes % 60)
    }

    /// Zeit als `h:mm` für die Tabelle des Navlogs.
    static func hoursMinutes(_ seconds: Double) -> String {
        let minutes = Int((seconds / 60).rounded())
        return String(format: "%d:%02d", minutes / 60, minutes % 60)
    }

    /// Uhrzeit in der Ortszeit des Geräts, z.B. `14:32`.
    static func clock(_ unixSeconds: Double) -> String {
        Date(timeIntervalSince1970: unixSeconds)
            .formatted(.dateTime.hour(.twoDigits(amPM: .omitted)).minute(.twoDigits).locale(german))
    }

    /// Uhrzeit in UTC, z.B. `13:32 UTC`.
    static func utcClock(_ unixSeconds: Double) -> String {
        var style = Date.FormatStyle(locale: german).hour(.twoDigits(amPM: .omitted)).minute(.twoDigits)
        style.timeZone = TimeZone(identifier: "UTC") ?? .gmt
        return Date(timeIntervalSince1970: unixSeconds).formatted(style) + " UTC"
    }

    /// Tag und Uhrzeit in UTC, z.B. `3.12., 10:00 UTC`.
    static func utcDayAndClock(_ unixSeconds: Double) -> String {
        var style = Date.FormatStyle(locale: german).day().month(.defaultDigits)
            .hour(.twoDigits(amPM: .omitted)).minute(.twoDigits)
        style.timeZone = TimeZone(identifier: "UTC") ?? .gmt
        return Date(timeIntervalSince1970: unixSeconds).formatted(style) + " UTC"
    }

    /// Tag und Uhrzeit in der Ortszeit des Geräts, z.B. `Sa., 5.12., 14:30`.
    static func dayAndClock(_ unixSeconds: Double) -> String {
        Date(timeIntervalSince1970: unixSeconds)
            .formatted(.dateTime.weekday(.abbreviated).day().month(.defaultDigits).hour(.twoDigits(amPM: .omitted)).minute(.twoDigits).locale(german))
    }

    /// Was dem Piloten zu einem Fehler gesagt wird: bei einem Fehler des
    /// Kerns dessen eigener Satz, sonst die Beschreibung des Systems. Die
    /// erzeugte Brücke nennt als Beschreibung den Namen des Typs samt
    /// Klammern; das gehört nicht auf den Bildschirm.
    static func reason(_ error: Error) -> String {
        if case AppError.Failed(let message) = error { return message }
        return error.localizedDescription
    }

    /// Liest eine Zahl, wie sie im Deutschen getippt wird: mit Komma oder
    /// Punkt. Leer oder unlesbar ergibt `nil`.
    static func number(_ text: String) -> Double? {
        let trimmed = text.trimmingCharacters(in: .whitespaces)
        guard !trimmed.isEmpty else { return nil }
        return Double(trimmed.replacingOccurrences(of: ",", with: "."))
    }

    /// Zahl für ein Eingabefeld: ohne überflüssige Nachkommastellen.
    static func input(_ value: Double?) -> String {
        guard let value else { return "" }
        return value == value.rounded() ? String(Int(value)) : decimal(value, 1)
    }

    /// Zahl für ein Eingabefeld mit allen Nachkommastellen, die sie hat,
    /// höchstens vier: Hebelarme wie `0,245` und Dichten wie `0,72`.
    static func exact(_ value: Double?) -> String {
        guard let value else { return "" }
        return value.formatted(.number.precision(.fractionLength(0...4)).grouping(.never).locale(german))
    }
}
