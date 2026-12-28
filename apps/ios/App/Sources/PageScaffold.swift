import OFDCore
import SwiftUI
import UIKit

/// Der Rahmen jeder Seite (UX-021): oben links „Zurück“ und die Überschrift
/// mit einer Zeile darunter, rechts oben der freie Platz für „Menü“ am
/// festen Ort, in der Mitte der Inhalt in Feldern, unten links Quelle und
/// Stand der Daten und unten rechts die wichtigste Aktion, so groß wie
/// „Weiter“ in der Planung.
///
/// Überschrift, Zeile darunter und das Wort auf dem Knopf kommen aus dem
/// Kern. Was die App meldet, steht auch auf einer Seite: Eine Warnung darf
/// nicht hinter ihr verschwinden. Kommt oder geht eine Meldung, bleibt der
/// Inhalt der Seite, wo er ist (`PageMessageSlot`).
struct PageScaffold<Content: View, Primary: View>: View {
    let model: AppModel
    let title: String
    let subtitle: String
    /// Was „Zurück“ tut; ohne Angabe gibt es den Knopf nicht.
    var back: (() -> Void)?
    /// Wie viele Knöpfe rechts oben stehen und Platz brauchen.
    var buttons = 1
    @ViewBuilder let content: (_ wide: Bool) -> Content
    @ViewBuilder let primary: () -> Primary
    /// Ob die Tastatur zu sehen ist: Dann gehört die Höhe dem Inhalt.
    @State private var keyboardUp = false

    /// Ab dieser Breite stehen zwei Spalten nebeneinander.
    static var wide: CGFloat { 1000 }

    var body: some View {
        GeometryReader { area in
            let wide = area.size.width >= Self.wide
            VStack(spacing: Design.gap) {
                // Der Kopf liegt über dem Inhalt: Eine Meldung, die in
                // ihrem Platz keinen Raum hat, schwebt über ihn.
                VStack(spacing: 0) {
                    header(wide: wide)
                    if !wide { messages(beside: false) }
                }
                .zIndex(1)
                content(wide)
                    .frame(maxWidth: .infinity, maxHeight: .infinity)
                if !keyboardUp { bottomRow }
            }
            .padding(Design.gap)
        }
        .background(Color(uiColor: .systemGroupedBackground).ignoresSafeArea())
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in
            keyboardUp = true
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
            keyboardUp = false
        }
    }

    /// „Zurück“ und die Überschrift. Rechts bleibt der Platz der Knöpfe
    /// frei; bei genug Breite haben die Meldungen ihren Platz neben der
    /// Überschrift.
    private func header(wide: Bool) -> some View {
        HStack(alignment: .top, spacing: Design.gap) {
            if let back {
                MapButton(symbol: "chevron.left", label: Design.words.back, action: back)
            }
            VStack(alignment: .leading, spacing: 3) {
                Text(title)
                    .font(.system(size: 30, weight: .bold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.5)
                if !subtitle.isEmpty {
                    Text(subtitle)
                        .font(.system(size: 15, weight: .medium))
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                        .minimumScaleFactor(0.8)
                }
            }
            .frame(maxWidth: .infinity, minHeight: Design.touch, alignment: .leading)
            .padding(.leading, 4)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            if wide { messages(beside: true) }
        }
        .padding(.trailing, CGFloat(buttons) * (Design.touch + Design.gap))
    }

    /// Höchstens zwei Felder, der Rest hinter „weitere“. Führt ein Tipp von
    /// der Seite weg, fragt sie vorher nach Eingaben, die nicht gesichert
    /// sind.
    private func messages(beside: Bool) -> some View {
        PageMessageSlot(messages: model.hud.messages, beside: beside, ready: model.started) { action in
            switch action {
            case .showAirspace, .endFlight: model.leave { model.perform(action) }
            default: model.perform(action)
            }
        }
    }

    /// Unten: links Quelle und Stand der Daten, rechts die wichtigste
    /// Aktion der Seite.
    private var bottomRow: some View {
        HStack(alignment: .bottom, spacing: Design.gap) {
            SourceLine(sources: model.hud.sources) {
                model.leave { model.openSources() }
            }
            Spacer(minLength: 0)
            primary()
        }
    }
}

extension PageScaffold where Primary == EmptyView {
    /// Eine Seite ohne Knopf unten rechts.
    init(
        model: AppModel,
        title: String,
        subtitle: String,
        back: (() -> Void)? = nil,
        buttons: Int = 1,
        @ViewBuilder content: @escaping (_ wide: Bool) -> Content
    ) {
        self.init(
            model: model, title: title, subtitle: subtitle, back: back, buttons: buttons,
            content: content, primary: { EmptyView() }
        )
    }
}

/// Der Platz der Meldungen auf einer Seite (UX-042): im Hochformat zwischen
/// Kopf und Inhalt, im Querformat neben der Überschrift.
///
/// Der Platz wird festgelegt, wenn die Seite erscheint, und ändert sich
/// nicht, solange sie offen ist: Kommt oder geht eine Meldung, bleibt der
/// Inhalt der Seite, wo er ist. Was in dem Platz keinen Raum hat, schwebt
/// nach unten über den Inhalt und ist ganz zu sehen. Welche Meldungen es
/// gibt und in welcher Reihenfolge, sagt der Kern; hier steht nur, wo sie
/// stehen.
struct PageMessageSlot: View {
    let messages: [MessageView]
    /// Ob der Platz neben der Überschrift steht und die Felder schmal sind.
    let beside: Bool
    /// Ob die Seite zu sehen ist. Wird sie es wieder, legt sie den Platz
    /// neu fest.
    var visible = true
    /// Ob der Kern seinen ersten Stand geliefert hat: Vorher steht nicht
    /// fest, mit welchen Meldungen die Seite erscheint.
    let ready: Bool
    let perform: (MessageActionView) -> Void
    /// Die Höhe des Platzes; fehlt, bis die Seite ihre Meldungen einmal
    /// gemessen hat.
    @State private var reserved: CGFloat?
    /// Wie hoch die Meldungen gerade sind.
    @State private var height: CGFloat = 0
    /// Zählt, wie oft die Seite wieder zu sehen war.
    @State private var shownAgain = 0

    /// Breite der Meldungen neben der Überschrift.
    static var width: CGFloat { 400 }

    var body: some View {
        let slot = reserved ?? height
        // Neben der Überschrift ist der Kopf mindestens ein Feld hoch: Eine
        // Meldung hat dort immer Raum.
        let room = beside ? max(slot, Design.touch) : slot
        let floats = height > room + 0.5
        Color.clear
            .frame(width: beside ? Self.width : nil, height: slot)
            .frame(maxWidth: beside ? nil : .infinity)
            .padding(.top, !beside && slot > 0 ? Design.gap : 0)
            .overlay(alignment: .topLeading) {
                MessageColumn(messages: messages, capacity: 2, narrow: beside, perform: perform)
                    .frame(maxWidth: beside ? Self.width : Design.columnMax, alignment: .leading)
                    .fixedSize(horizontal: false, vertical: true)
                    .onGeometryChange(for: CGFloat.self) { $0.size.height } action: { new in
                        height = new
                        // Der Platz steht fest, sobald die Meldungen, mit
                        // denen die Seite erscheint, gemessen sind.
                        if reserved == nil, ready, new > 0 || messages.isEmpty { reserved = new }
                    }
                    // Was über dem Inhalt schwebt, hebt sich von ihm ab.
                    .shadow(color: .black.opacity(floats ? 0.28 : 0), radius: 9, y: 3)
                    .padding(.top, beside ? 0 : Design.gap)
            }
            .onAppear {
                if reserved == nil, ready, messages.isEmpty { reserved = 0 }
            }
            .onChange(of: ready) { _, ready in
                guard ready, reserved == nil else { return }
                if messages.isEmpty {
                    reserved = 0
                } else if height > 0 {
                    reserved = height
                }
            }
            .onChange(of: visible) { _, shown in
                guard shown else { return }
                // Mit welchen Meldungen die Seite wieder erscheint, steht
                // fest; wie hoch sie sind, erst wenn sie angeordnet sind.
                // Die Höhe von eben gehört womöglich zu Meldungen, die es
                // auf der Seite nicht gibt (UX-043).
                reserved = messages.isEmpty ? 0 : nil
                shownAgain += 1
            }
            .task(id: shownAgain) {
                // Ändert sich die Höhe mit dem Erscheinen nicht, meldet sie
                // sich nicht neu: Dann gilt die gemessene.
                guard shownAgain > 0 else { return }
                try? await Task.sleep(for: .milliseconds(60))
                if reserved == nil, ready, visible { reserved = messages.isEmpty ? 0 : height }
            }
    }
}

/// Wie der Knopf unten rechts aussieht: auf jeder Seite gleich groß.
struct PrimaryLabel: View {
    let label: String
    let symbol: String

    var body: some View {
        HStack(spacing: 10) {
            Text(label)
                .font(.system(size: 19, weight: .bold))
            // Nur Schmuck: Ein Haken im Knopf läse sich für VoiceOver
            // sonst als „ausgewählt“.
            Image(systemName: symbol)
                .font(.system(size: 17, weight: .bold))
                .accessibilityHidden(true)
        }
        .padding(.horizontal, 24)
        .frame(minWidth: 2 * Design.touch + Design.gap, minHeight: 56)
        .foregroundStyle(Design.onSelected)
        .background(Design.selected, in: RoundedRectangle(cornerRadius: Design.corner))
        .contentShape(Rectangle())
    }
}

/// Der Knopf unten rechts: die wichtigste Aktion der Seite.
struct PrimaryButton: View {
    let label: String
    let symbol: String
    var enabled = true
    /// Was VoiceOver statt des Worts auf dem Knopf sagt.
    var spoken: String?
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            PrimaryLabel(label: label, symbol: symbol)
        }
        .buttonStyle(.plain)
        .disabled(!enabled)
        .opacity(enabled ? 1 : 0.4)
        .accessibilityLabel(spoken ?? label)
    }
}

/// Eine Spalte einer Seite: Felder, die für sich rollen.
struct PageList<Rows: View>: View {
    @ViewBuilder let rows: () -> Rows

    var body: some View {
        List {
            rows()
        }
        .listStyle(.insetGrouped)
        .scrollContentBackground(.hidden)
        .contentMargins(.horizontal, 1, for: .scrollContent)
        .contentMargins(.top, 0, for: .scrollContent)
        .scrollDismissesKeyboard(.immediately)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// Der Inhalt einer Seite in zwei Teilen: bei genug Breite nebeneinander,
/// sonst untereinander in einer Spalte.
struct PageColumns<Left: View, Right: View>: View {
    let wide: Bool
    @ViewBuilder let left: () -> Left
    @ViewBuilder let right: () -> Right

    var body: some View {
        if wide {
            HStack(alignment: .top, spacing: Design.gap) {
                PageList { left() }
                PageList { right() }
            }
        } else {
            PageList {
                left()
                right()
            }
        }
    }
}

/// Eine Zeile einer Liste mit dem, was sich mit ihr tun lässt (UX-020): die
/// Die Fläche eines Knopfs mit Wort innerhalb einer Seite oder eines Blatts
/// (UX-021). Es gibt eine Art: grau. Schwarz ist nur die Hauptaktion der
/// Seite unten rechts und die einer Zeile; rot ist die Schrift nur, wenn der
/// Knopf etwas löscht oder verwirft.
struct WordLabel: View {
    let label: String
    var symbol: String?
    var destructive = false
    /// Schwarz: die Hauptaktion einer Zeile.
    var prominent = false

    var body: some View {
        HStack(spacing: 6) {
            if let symbol {
                Image(systemName: symbol)
                    .font(.system(size: 15, weight: .bold))
                    .accessibilityHidden(true)
            }
            Text(label)
                .font(.system(size: 16, weight: .bold))
                .lineLimit(1)
                .minimumScaleFactor(0.8)
        }
        .padding(.horizontal, 14)
        .frame(minWidth: 84, minHeight: 44)
        .foregroundStyle(prominent ? Design.onSelected : destructive ? Design.destructive : Color.primary)
        .background(
            prominent ? Design.selected : Color(uiColor: .tertiarySystemFill),
            in: RoundedRectangle(cornerRadius: 10)
        )
        .contentShape(Rectangle())
    }
}

/// Ein Knopf mit Wort innerhalb einer Seite oder eines Blatts: grau, in der
/// Größe der Knöpfe einer Zeile.
struct WordButton: View {
    let label: String
    var symbol: String?
    var destructive = false
    var prominent = false
    /// Was VoiceOver statt des Worts sagt.
    var spoken: String?
    let action: () -> Void

    init(
        _ label: String, symbol: String? = nil, destructive: Bool = false, prominent: Bool = false,
        spoken: String? = nil, action: @escaping () -> Void
    ) {
        self.label = label
        self.symbol = symbol
        self.destructive = destructive
        self.prominent = prominent
        self.spoken = spoken
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            WordLabel(label: label, symbol: symbol, destructive: destructive, prominent: prominent)
        }
        .buttonStyle(.plain)
        .accessibilityLabel(spoken ?? label)
    }
}

/// Ein Knopf, der nur ein Zeichen trägt, in derselben Art: grau, rot das
/// Zeichen, wenn er löscht.
struct SymbolButton: View {
    let symbol: String
    let spoken: String
    var destructive = false
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Image(systemName: symbol)
                .font(.system(size: 17, weight: .bold))
                .frame(width: 48, height: 44)
                .foregroundStyle(destructive ? Design.destructive : Color.primary)
                .background(Color(uiColor: .tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10))
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(spoken)
    }
}

/// Die Fläche hinter der gewählten Zeile einer Liste: der offene Flug, das
/// gewählte Flugzeug. Ein Balken am linken Rand und eine Tönung, die sich
/// auch im Nachtstil vom Feld abhebt.
struct SelectedRowBackground: View {
    var body: some View {
        ZStack(alignment: .leading) {
            Design.selectedRow
            Design.selected.frame(width: 6)
        }
    }
}

/// Hauptaktion als Knopf mit Wort, eine zweite daneben, wenn der Kern eine
/// nennt, und der Rest hinter dem Knopf mit den drei Punkten. Löschen fragt
/// nach. Wischen bleibt als Abkürzung zu denselben Aktionen.
///
/// Was die Zeile anbietet und wie die Rückfrage lautet, sagt der Kern.
struct ActionRow<RowLabel: View>: View {
    let offer: RowOfferView
    /// Wovon die Zeile handelt, für VoiceOver: „Öffnen: EDAZ → EDDC“.
    let name: String
    /// Ob die Zeile hervorgehoben ist, ohne gewählt zu sein: die
    /// Checkliste, die als nächste dran ist.
    var highlighted = false
    let perform: (RowActionKind) -> Void
    @ViewBuilder let label: () -> RowLabel
    @State private var asksDelete = false

    var body: some View {
        HStack(spacing: 10) {
            label()
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
                .accessibilityAddTraits(offer.mark == nil ? [] : .isSelected)
            if let also = offer.also {
                wordButton(also, prominent: false)
            }
            wordButton(offer.main, prominent: true)
            if !offer.more.isEmpty {
                Menu {
                    ForEach(offer.more, id: \.action) { action in
                        Button(role: action.destructive ? .destructive : nil) {
                            run(action)
                        } label: {
                            Label(action.label, systemImage: action.action.symbol)
                        }
                    }
                } label: {
                    Image(systemName: "ellipsis")
                        .font(.system(size: 20, weight: .bold))
                        .frame(width: 48, height: 44)
                        .foregroundStyle(Color.primary)
                        .background(Color(uiColor: .tertiarySystemFill), in: RoundedRectangle(cornerRadius: 10))
                        .contentShape(Rectangle())
                }
                .accessibilityLabel("Weitere Aktionen: \(name)")
            }
        }
        .frame(minHeight: 56)
        .listRowBackground(offer.mark == nil && !highlighted ? nil : SelectedRowBackground())
        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
            // Von rechts nach links: Löschen steht außen.
            ForEach(offer.more.reversed(), id: \.action) { action in
                Button {
                    run(action)
                } label: {
                    Label(action.label, systemImage: action.action.symbol)
                }
                .tint(action.destructive ? Design.warning : Color.gray)
            }
        }
        .alert(offer.deleteQuestion ?? "", isPresented: $asksDelete) {
            Button(deleteLabel, role: .destructive) { perform(.delete) }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text(offer.deleteConsequence ?? "")
        }
    }

    /// Das Wort für Löschen, wie der Kern es nennt.
    private var deleteLabel: String {
        offer.more.first { $0.action == .delete }?.label ?? "Löschen"
    }

    /// Führt eine Aktion aus; Löschen erst nach der Rückfrage.
    private func run(_ action: RowActionView) {
        if action.action == .delete, offer.deleteQuestion != nil {
            asksDelete = true
        } else {
            perform(action.action)
        }
    }

    private func wordButton(_ action: RowActionView, prominent: Bool) -> some View {
        WordButton(action.label, prominent: prominent, spoken: "\(action.label): \(name)") { run(action) }
    }
}

/// Das Wort, an dem die gewählte Zeile zu erkennen ist: „geöffnet“ oder
/// „gewählt“. Es steht da, damit es niemand an der Farbe ablesen muss.
struct RowMark: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.caption.weight(.bold))
            .padding(.horizontal, 7)
            .padding(.vertical, 2)
            .foregroundStyle(Design.onSelected)
            .background(Design.selected, in: Capsule())
    }
}

extension RowActionKind {
    /// Das Zeichen neben dem Wort einer Aktion im Menü der drei Punkte.
    var symbol: String {
        switch self {
        case .open: "arrow.right.circle"
        case .edit: "pencil"
        case .choose: "checkmark.circle"
        case .duplicate: "plus.square.on.square"
        case .returnFlight: "arrow.uturn.left"
        case .moveUp: "arrow.up"
        case .moveDown: "arrow.down"
        case .delete: "trash"
        }
    }
}

/// Fragt nach, bevor eine Seite mit Eingaben verlassen wird, die nicht
/// gesichert sind: über „Zurück“, über das Menü oder über die Quellenzeile.
struct DiscardGuard: ViewModifier {
    let model: AppModel
    /// Ob auf der Seite etwas steht, das nicht gesichert ist.
    let dirty: Bool
    /// Nimmt die Eingaben zurück.
    let discard: () -> Void
    @State private var id = UUID()
    @State private var asks = false
    /// Wohin es nach „Verwerfen“ geht.
    @State private var pending: Pending?

    private struct Pending {
        let action: () -> Void
    }

    func body(content: Content) -> some View {
        content
            .onAppear { register() }
            .onChange(of: dirty) { _, _ in register() }
            .onDisappear { model.clearPageGuard(id) }
            .alert("Änderungen verwerfen?", isPresented: $asks) {
                Button("Verwerfen", role: .destructive) {
                    let next = pending
                    pending = nil
                    discard()
                    next?.action()
                }
                Button("Weiter bearbeiten", role: .cancel) { pending = nil }
            } message: {
                Text("Was auf dieser Seite eingegeben und nicht gesichert ist, geht verloren.")
            }
    }

    private func register() {
        let dirty = dirty
        model.setPageGuard(id) { action in
            guard dirty else { return true }
            pending = Pending(action: action)
            asks = true
            return false
        }
    }
}

extension View {
    /// Fragt vor dem Verlassen der Seite nach, solange `dirty` gilt.
    func discardGuard(_ model: AppModel, dirty: Bool, discard: @escaping () -> Void) -> some View {
        modifier(DiscardGuard(model: model, dirty: dirty, discard: discard))
    }
}

/// Zahlen in einem Feld (UX-010): das Ergebnis der Planung, die Zahlen des
/// letzten Flugs, die Summen des Logbuchs. Was in jeder Zelle steht, sagt
/// der Kern.
struct ResultField: View {
    let cells: [ResultCellView]
    /// Wie viele Zellen in einer Zeile stehen.
    let columns: Int

    var body: some View {
        let width = max(columns, 1)
        let rows = stride(from: 0, to: cells.count, by: width).map {
            Array(cells[$0..<min($0 + width, cells.count)])
        }
        VStack(spacing: 0) {
            ForEach(Array(rows.enumerated()), id: \.offset) { index, row in
                if index > 0 {
                    Rectangle().fill(Design.outline).frame(height: 1)
                }
                HStack(spacing: 0) {
                    ForEach(Array(row.enumerated()), id: \.offset) { column, cell in
                        if column > 0 {
                            Rectangle().fill(Design.outline).frame(width: 1)
                        }
                        ResultCell(cell: cell)
                    }
                }
                .fixedSize(horizontal: false, vertical: true)
            }
        }
        .field()
    }
}

/// Eine Zelle des Ergebnisfelds: klein die Bezeichnung, groß der Wert,
/// darunter das Urteil oder der Grund, warum es keinen Wert gibt.
private struct ResultCell: View {
    let cell: ResultCellView

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(cell.label)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .minimumScaleFactor(0.7)
            HStack(alignment: .firstTextBaseline, spacing: 4) {
                Text(cell.value)
                    .font(.system(size: 26, weight: .bold, design: .rounded))
                    .monospacedDigit()
                if !cell.unit.isEmpty {
                    Text(cell.unit)
                        .font(.system(size: 15, weight: .semibold))
                        .foregroundStyle(.secondary)
                }
            }
            .lineLimit(1)
            .minimumScaleFactor(0.6)
            HStack(spacing: 4) {
                // Das Urteil steht als Zeichen und als Wort da, nicht nur
                // als Farbe.
                if let symbol {
                    Image(systemName: symbol)
                        .font(.system(size: 13, weight: .bold))
                        .foregroundStyle(color)
                }
                Text(cell.note.isEmpty ? " " : cell.note)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(cell.tone == .plain ? Color.secondary : Color.primary)
                    .lineLimit(2)
                    .minimumScaleFactor(0.7)
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 9)
        .frame(maxWidth: .infinity, alignment: .leading)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(cell.spoken)
    }

    private var symbol: String? {
        switch cell.tone {
        case .plain: nil
        case .good: "checkmark.circle.fill"
        case .caution: "exclamationmark.triangle.fill"
        case .problem: "xmark.octagon.fill"
        }
    }

    private var color: Color {
        switch cell.tone {
        case .plain: .secondary
        case .good: .green
        case .caution: Design.caution
        case .problem: Design.warning
        }
    }
}

/// Eine Eingabe, solange sie getippt wird: der Stand jetzt und der Stand,
/// von dem sie ausging. So weiß die Seite, ob etwas zu sichern ist.
struct Editing<Draft: Equatable>: Equatable {
    var value: Draft
    private(set) var base: Draft
    /// Ob die Eingabe von einem früheren Besuch der Seite stammt und noch
    /// nicht gesichert ist.
    var resumed = false

    init(_ draft: Draft) {
        value = draft
        base = draft
    }

    /// Ob etwas geändert und nicht gesichert ist.
    var dirty: Bool { value != base }

    /// Nimmt die Änderungen zurück.
    mutating func reset() {
        value = base
        resumed = false
    }
}
