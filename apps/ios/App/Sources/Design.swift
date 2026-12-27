import OFDCore
import SwiftUI
import UIKit

/// Maße der Bedienelemente. Im Flug wird mit dem Daumen getippt, bei
/// Turbulenz und mit Handschuhen; deshalb zählen Millimeter, nicht Punkte.
///
/// Es gibt ein Maß (UX-001): Jeder Knopf auf der Karte ist `touch` breit und
/// hoch, jedes Feld `touch` hoch, jeder Abstand `gap`.
enum Design {
    /// Punkte je Millimeter auf einem iPad mit 132 Punkten je Zoll.
    static let pointsPerMillimeter: CGFloat = 132.0 / 25.4
    /// Tippfläche: 15 mm. So groß ist jeder Knopf auf der Karte und so hoch
    /// jedes Feld.
    static let touch: CGFloat = 15 * pointsPerMillimeter
    /// Breite der Spalte der Planung neben der Karte.
    static let planWidth: CGFloat = 410
    /// Abstand der Bedienelemente vom Rand und voneinander.
    static let gap: CGFloat = 12
    /// Größte Breite der Spalte links oben mit Flugdaten und Meldungen.
    static let columnMax: CGFloat = 504
    /// Breite der Felder unter „Ebenen“ und „Menü“.
    static let panelWidth: CGFloat = 280
    /// Rundung der Felder und Knöpfe.
    static let corner: CGFloat = 16
    /// Höhe des Bands mit dem Höhenprofil, schmal und ausgeklappt.
    static let bandHeight: CGFloat = 64
    static let bandOpenHeight: CGFloat = 210

    /// Farbe der Stufe „Warnung“. Kräftiges Rot gibt es in der App nur hier
    /// und bei der fehlenden Position.
    static let warning = Color(red: 0.88, green: 0.0, blue: 0.10)
    /// Farbe der Stufe „Vorsicht“ und der Hinweise auf der Karte.
    static let caution = Color(red: 0.95, green: 0.62, blue: 0.07)
    /// Farbe der Stufe „Hinweis“ und des Rands einer bestätigten Meldung.
    static let notice = Color(red: 0.11, green: 0.31, blue: 0.69)
    /// Farbe der Route und von allem, was zu ihr gehört: das Magenta der
    /// Kurslinie auf der Karte.
    static let route = Color(red: 0.77, green: 0.09, blue: 0.56)

    /// Fläche der Felder und Knöpfe: deckend, damit die Karte nicht durch
    /// die Schrift scheint. Hell im Tagstil, dunkel im Nachtstil.
    static let surface = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark ? UIColor(white: 0.12, alpha: 1) : .white
    })
    /// Rand der Felder und Knöpfe.
    static let outline = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark ? UIColor(white: 1, alpha: 0.24) : UIColor(white: 0, alpha: 0.16)
    })
    /// Fläche eines gewählten Knopfs und einer gewählten Kachel.
    static let selected = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark ? UIColor(white: 0.94, alpha: 1) : UIColor(white: 0.09, alpha: 1)
    })
    /// Schrift auf einer gewählten Fläche.
    static let onSelected = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark ? .black : .white
    })

    /// Fläche hinter der gewählten Zeile einer Liste. Im Nachtstil deutlich
    /// heller als das Feld, im Tagstil deutlich dunkler.
    static let selectedRow = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark ? UIColor(white: 1, alpha: 0.24) : UIColor(white: 0, alpha: 0.10)
    })
    /// Schrift eines Knopfs, der etwas löscht oder verwirft. Im Nachtstil
    /// heller, damit sie auf Grau lesbar bleibt.
    static let destructive = Color(uiColor: UIColor { traits in
        traits.userInterfaceStyle == .dark
            ? UIColor(red: 1.0, green: 0.42, blue: 0.40, alpha: 1)
            : UIColor(red: 0.78, green: 0.0, blue: 0.09, alpha: 1)
    })

    /// Die Wörter der Bedienung, wie der Kern sie nennt (UX-008).
    static let words = OFDCore.words()
}

extension View {
    /// Die Fläche eines Felds auf der Karte: deckend, mit Rand und leichtem
    /// Schatten.
    func field(_ fill: Color = Design.surface, outline: Color = Design.outline, lineWidth: CGFloat = 1) -> some View {
        background(fill, in: RoundedRectangle(cornerRadius: Design.corner))
            .overlay {
                RoundedRectangle(cornerRadius: Design.corner)
                    .strokeBorder(outline, lineWidth: lineWidth)
            }
            .shadow(color: .black.opacity(0.14), radius: 3, y: 1)
    }
}

/// Ein Knopf auf der Karte: Zeichen und Wort, immer `Design.touch` groß.
/// Gewählt oder geöffnet ist er dunkel.
struct MapButton: View {
    let symbol: String
    let label: String
    var selected = false
    /// Die Farbe eines Knopfs, der nicht wie die anderen aussieht: Nearest
    /// in der Farbe der Route.
    var tint: Color?
    /// Buchstaben an der Stelle des Zeichens, z.B. `D→` auf Nearest.
    var glyph: String?
    /// Was VoiceOver statt des Worts auf dem Knopf sagt.
    var spoken: String?
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 4) {
                if let glyph {
                    Text(glyph)
                        .font(.system(size: 25, weight: .heavy, design: .rounded))
                        .frame(height: 28)
                } else {
                    Image(systemName: symbol)
                        .font(.system(size: 24, weight: .semibold))
                        .frame(height: 28)
                }
                Text(label)
                    .font(.system(size: 14, weight: .bold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
            }
            .padding(.horizontal, 4)
            .frame(width: Design.touch, height: Design.touch)
            .foregroundStyle(tint != nil ? Color.white : selected ? Design.onSelected : Color.primary)
            .field(tint ?? (selected ? Design.selected : Design.surface), outline: tint != nil ? .clear : Design.outline)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(spoken ?? label)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// Farben und Namen der drei Stufen einer Luftraumwarnung, für das Profil
/// und die Listen der Planung.
extension AlertLevelView {
    var color: Color {
        switch self {
        case .warning: Design.warning
        case .caution: Design.caution
        case .notice: Design.notice
        }
    }

    var label: String {
        switch self {
        case .warning: "Warnung"
        case .caution: "Vorsicht"
        case .notice: "Hinweis"
        }
    }
}
