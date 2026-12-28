import OFDCore
import SwiftUI

/// Die Meldungen links oben (UX-003): Luftraumwarnungen, nächste Zone,
/// Hinweise, Direct-To, Hervorhebung und „Flug beenden“ als Felder gleicher
/// Größe in einer Spalte. Was dasteht, in welcher Reihenfolge und was ein
/// Tipp tut, sagt der Kern; hier wird gezeichnet.
struct MessageColumn: View {
    let messages: [MessageView]
    /// Wie viele Felder über der Kartenmitte Platz haben.
    let capacity: Int
    /// Ob darunter ein Blatt offen ist (UX-030): Dann bleibt jede
    /// Luftraummeldung stehen, bevor eine andere Platz bekommt.
    var overSheet = false
    /// Ob die Spalte schmal ist, etwa neben der Spalte der Planung.
    var narrow = false
    let perform: (MessageActionView) -> Void
    /// Ob der Pilot alle Meldungen aufgeklappt hat.
    @State private var showsAll = false

    var body: some View {
        // Welche stehen bleiben, wenn nicht alle Platz haben, wählt der Kern.
        let ranks = Data(messages.map(\.rank))
        let fit = overSheet
            ? messageFitOverSheet(ranks: ranks, airspace: messages.map(\.airspace), capacity: UInt32(max(capacity, 0)))
            : messageFit(ranks: ranks, capacity: UInt32(max(capacity, 0)))
        VStack(alignment: .leading, spacing: Design.gap) {
            if let rest = fit.restTitle, !showsAll {
                ForEach(fit.shown, id: \.self) { index in
                    if messages.indices.contains(Int(index)) {
                        MessageField(message: messages[Int(index)], narrow: narrow, perform: perform)
                    }
                }
                // Die letzte Zeile nennt die Zahl der übrigen, in der Farbe
                // der wichtigsten unter ihnen.
                let top = fit.topHidden.flatMap { messages.indices.contains(Int($0)) ? messages[Int($0)] : nil }
                FoldField(title: rest, tone: top?.tone ?? .plain, symbol: "chevron.down", hint: "Zeigt alle Meldungen") {
                    showsAll = true
                }
            } else {
                ForEach(messages, id: \.key) { message in
                    MessageField(message: message, narrow: narrow, perform: perform)
                }
                if showsAll, fit.restTitle != nil {
                    FoldField(title: "Weniger anzeigen", tone: .plain, symbol: "chevron.up", hint: "Zeigt nur die wichtigsten Meldungen") {
                        showsAll = false
                    }
                }
            }
        }
        .onChange(of: fit.restTitle == nil) { _, fits in
            if fits { showsAll = false }
        }
    }
}

/// Farben einer Meldung nach ihrer Dringlichkeit.
private struct MessageColors {
    let fill: Color
    let ink: Color
    let outline: Color
    let lineWidth: CGFloat
    let symbol: Color

    init(tone: MessageToneView, acknowledged: Bool) {
        let level: Color = switch tone {
        case .warning: Design.warning
        case .caution: Design.caution
        case .notice: Design.notice
        case .plain: Color.primary
        }
        if acknowledged {
            // Bestätigt: hell, mit blauem Rand. Die Stufe bleibt am Zeichen
            // und am Wort erkennbar.
            fill = Design.surface
            ink = .primary
            outline = Design.notice
            lineWidth = 2
            symbol = level
        } else if tone == .plain {
            fill = Design.surface
            ink = .primary
            outline = Design.outline
            lineWidth = 1
            symbol = .primary
        } else {
            fill = level
            ink = tone == .caution ? .black : .white
            outline = .clear
            lineWidth = 1
            symbol = ink
        }
    }
}

/// Eine Meldung: links ein Zeichen und zwei Zeilen, rechts Rufname mit
/// Frequenz oder der Knopf, der zu ihr gehört. Immer `Design.touch` hoch.
private struct MessageField: View {
    let message: MessageView
    let narrow: Bool
    let perform: (MessageActionView) -> Void

    /// Bis zu so vielen Zeichen stehen Rufname und Frequenz groß in einer
    /// Zeile; ein längerer Rufname steht klein darüber.
    private static let contactInOneLine = 20

    private var colors: MessageColors { MessageColors(tone: message.tone, acknowledged: message.acknowledged) }

    var body: some View {
        if let label = message.actionLabel {
            // Ein eigener Knopf im Feld: Ein Tipp daneben beendet kein
            // Direct-To und keinen Flug.
            // Ein zweiter steht rechts daneben, etwa „Beenden“ neben
            // „Anhalten“ in der Meldung zur Simulation (UX-040).
            row(trailing: AnyView(
                HStack(spacing: 8) {
                    fieldButton(label, action: message.action, main: true)
                    if let second = message.secondLabel {
                        fieldButton(second, action: message.secondAction, main: false)
                    }
                }
            ))
            .accessibilityElement(children: .contain)
        } else if message.action != .none {
            Button { perform(message.action) } label: { row(trailing: contact) }
                .buttonStyle(.plain)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(message.spoken)
                .accessibilityHint(hint)
                .accessibilityAddTraits(.isButton)
        } else {
            row(trailing: contact)
                .accessibilityElement(children: .ignore)
                .accessibilityLabel(message.spoken)
        }
    }

    /// Ein Knopf im Feld. Der erste ist dunkel wie eine Hauptaktion, der
    /// zweite hell mit Rand, damit beide auf jeder Farbe des Felds zu
    /// unterscheiden sind.
    private func fieldButton(_ label: String, action: MessageActionView, main: Bool) -> some View {
        Button { perform(action) } label: {
            Text(label)
                .font(.system(size: 17, weight: .bold))
                .lineLimit(1)
                .padding(.horizontal, narrow ? 10 : 16)
                .frame(minHeight: 52)
                .foregroundStyle(main ? Design.onSelected : Color.primary)
                .background(main ? Design.selected : Design.surface, in: RoundedRectangle(cornerRadius: 12))
                .overlay {
                    if !main {
                        RoundedRectangle(cornerRadius: 12).strokeBorder(Design.selected, lineWidth: 1.5)
                    }
                }
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel("\(message.title): \(label)")
    }

    private var hint: String {
        switch message.action {
        case .acknowledge: "Tippen bestätigt die Meldung"
        case .showAirspace: "Tippen zeigt den Luftraum auf der Karte"
        case .forgetReceiver: "Tippen nimmt den Hinweis weg"
        default: ""
        }
    }

    private func row(trailing: AnyView?) -> some View {
        let titleWraps = narrow && message.actionLabel != nil
        return HStack(spacing: 12) {
            Image(systemName: symbol)
                .font(.system(size: 24, weight: .semibold))
                .foregroundStyle(colors.symbol)
                .frame(width: 30)
            VStack(alignment: .leading, spacing: 1) {
                Text(message.title)
                    .font(.system(size: 19, weight: .bold))
                    .monospacedDigit()
                    // Im schmalen Feld mit Knöpfen bleibt links wenig
                    // Platz: Dann bricht die Überschrift um, statt
                    // abgeschnitten zu werden („Neue Basiskarte
                    // verfügbar“ neben „Laden“ und „Später“, APP-008).
                    .lineLimit(titleWraps ? 2 : 1)
                    .multilineTextAlignment(.leading)
                if let detail = message.detail {
                    // Neben einer offenen Spalte ist das Feld schmal: Dann
                    // bricht die Zeile mit Stufe und „bestätigt“ um, statt
                    // am Ende abgeschnitten zu werden. Bricht schon die
                    // Überschrift um, bleibt diese Zeile eine.
                    Text(detail)
                        .font(.system(size: narrow ? 13 : 14, weight: .semibold))
                        .monospacedDigit()
                        .lineLimit(narrow && !titleWraps ? 2 : 1)
                        .multilineTextAlignment(.leading)
                        .minimumScaleFactor(narrow && !titleWraps ? 0.85 : 0.6)
                }
                if let note = message.note {
                    Text(note)
                        .font(.system(size: 12, weight: .medium))
                        .monospacedDigit()
                        .opacity(0.9)
                }
            }
            .lineLimit(1)
            .minimumScaleFactor(0.6)
            Spacer(minLength: 4)
            // Was rechts steht, bekommt zuerst seinen Platz: Eine lange
            // Zeile links wird kleiner, die Frequenz bleibt ganz.
            if let trailing { trailing.layoutPriority(1) }
        }
        .foregroundStyle(colors.ink)
        .padding(.leading, 14)
        .padding(.trailing, 16)
        .frame(maxWidth: .infinity, minHeight: Design.touch, maxHeight: Design.touch, alignment: .leading)
        .field(colors.fill, outline: colors.outline, lineWidth: colors.lineWidth)
        .contentShape(Rectangle())
    }

    /// Rechts: Rufname mit Frequenz und klein darunter das Wort „Frequenz“;
    /// nennen die Daten keine, der Satz dazu. Die Frequenz steht immer
    /// ganz da. Ein langer Rufname steht klein in bis zu zwei Zeilen
    /// darüber und bleibt schmal, damit links Platz für die Meldung ist.
    private var contact: AnyView? {
        if let frequency = message.frequency {
            let name = message.contact
            let inOneLine = !narrow && (name?.count ?? 0) + frequency.count < Self.contactInOneLine
            return AnyView(
                VStack(alignment: .trailing, spacing: 0) {
                    if inOneLine {
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            if let name {
                                Text(name)
                            }
                            Text(frequency)
                                .monospacedDigit()
                        }
                        .font(.system(size: 19, weight: .bold))
                    } else {
                        if let name {
                            Text(name)
                                .font(.system(size: 11, weight: .bold))
                                .lineLimit(2)
                                .lineSpacing(-1)
                                .multilineTextAlignment(.trailing)
                                .frame(maxWidth: 132, alignment: .trailing)
                        }
                        Text(frequency)
                            .font(.system(size: 18, weight: .bold))
                            .monospacedDigit()
                    }
                    if let caption = message.frequencyCaption {
                        Text(caption)
                            .font(.system(size: inOneLine ? 12 : 10, weight: .semibold))
                            .opacity(0.9)
                    }
                }
                // Der Block ist so breit wie sein Inhalt und nicht breiter.
                .fixedSize()
            )
        }
        guard let contact = message.contact else { return nil }
        return AnyView(
            Text(contact)
                .font(.system(size: 13, weight: .semibold))
                .multilineTextAlignment(.trailing)
                .lineLimit(2)
                .opacity(0.9)
                .frame(maxWidth: 150, alignment: .trailing)
                .fixedSize()
        )
    }

    /// Das Zeichen der Meldung: bei Warnungen die Stufe, sonst die Art.
    private var symbol: String {
        switch message.kind {
        case .alert:
            switch message.tone {
            case .warning: message.acknowledged ? "exclamationmark.octagon" : "exclamationmark.octagon.fill"
            case .caution: message.acknowledged ? "exclamationmark.triangle" : "exclamationmark.triangle.fill"
            case .notice, .plain: message.acknowledged ? "info.circle" : "info.circle.fill"
            }
        case .nextZone: "hexagon"
        case .position: "location.slash.fill"
        case .simulation, .simulationEnded: "testtube.2"
        case .accuracy: "scope"
        case .monitoring: "bell.slash.fill"
        case .traffic: "antenna.radiowaves.left.and.right.slash"
        // Ein Mangel der Daten warnt; ein neuer Stand oder ein Angebot
        // (APP-008) ist keine Warnung.
        case .data: message.tone == .plain ? "arrow.down.circle.fill" : "exclamationmark.triangle.fill"
        case .directTo: "arrow.up.right"
        case .routeChange: "arrow.uturn.backward"
        case .highlight: "mappin.and.ellipse"
        case .endFlight: "flag.checkered"
        case .arrival: "airplane.arrival"
        case .more: "ellipsis"
        }
    }
}

/// Die Zeile, die die übrigen Meldungen auf- oder zuklappt.
private struct FoldField: View {
    let title: String
    let tone: MessageToneView
    let symbol: String
    let hint: String
    let action: () -> Void

    var body: some View {
        let colors = MessageColors(tone: tone, acknowledged: false)
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: "ellipsis")
                    .font(.system(size: 24, weight: .semibold))
                    .frame(width: 30)
                Text(title)
                    .font(.system(size: 19, weight: .bold))
                    .monospacedDigit()
                    .lineLimit(1)
                Spacer(minLength: 4)
                Image(systemName: symbol)
                    .font(.system(size: 17, weight: .bold))
            }
            .foregroundStyle(colors.ink)
            .padding(.leading, 14)
            .padding(.trailing, 16)
            .frame(maxWidth: .infinity, minHeight: Design.touch, maxHeight: Design.touch, alignment: .leading)
            .field(colors.fill, outline: colors.outline, lineWidth: colors.lineWidth)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(title)
        .accessibilityHint(hint)
    }
}
