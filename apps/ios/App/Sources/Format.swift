import Foundation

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
}
