import OFDCore
import SwiftUI

/// Die Checklisten des offenen Flugs (CHK-002) als Inhalt eines Blatts
/// (UX-030): eine Liste zur Auswahl. Die Haken gehören zum Flug und
/// überstehen einen Neustart. Die App liefert keine Checklisten mit; jeder
/// schreibt seine aus dem Flughandbuch ab (CHK-001).
///
/// Jede Zeile zeigt, was sich mit ihr tun lässt (UX-020): „Öffnen“ als
/// Knopf, in der Planung dahinter Ändern und Löschen. Was sie anbietet,
/// sagt der Kern. „Öffnen“ legt das Blatt der Checkliste darüber; „Ändern“
/// und „Neue Checkliste“ führen zur Seite „Checkliste“, und von dort steht
/// dieses Blatt wieder da.
struct ChecklistsContent: View {
    let model: AppModel

    private var board: ChecklistBoardView? { model.checklists }
    private var aircraftId: UInt64? { model.route?.flight.aircraft?.id }
    /// Ändern lassen sich Checklisten nur beim Planen; ob das gerade so
    /// ist, sagt der Kern.
    private var editing: Bool { board?.editable ?? false }

    var body: some View {
        List {
            if let board, !board.lists.isEmpty {
                lists(board, kind: .emergency, title: "Notfall")
                lists(board, kind: .normal, title: "Normal")
                Section {
                    HStack {
                        WordButton("Alle Haken zurücknehmen", symbol: "arrow.counterclockwise", destructive: true) {
                            model.resetChecklist(nil)
                        }
                        .disabled(board.lists.allSatisfy { $0.checked == 0 })
                        .opacity(board.lists.allSatisfy { $0.checked == 0 } ? 0.4 : 1)
                        Spacer(minLength: 0)
                    }
                } footer: {
                    Text("Die Haken gehören zu diesem Flug. Ein neuer Flug beginnt ohne Haken. Abgeschrieben von dir: Maßgeblich ist das Flughandbuch.")
                }
            } else {
                Section {
                    Text(aircraftId == nil
                        ? "Kein Flugzeug gewählt. Checklisten gehören zu einem Flugzeug."
                        : "Dieses Flugzeug hat noch keine Checkliste. Die App bringt keine mit: Du schreibst deine aus dem Flughandbuch ab.")
                        .foregroundStyle(.secondary)
                }
            }
            if editing, let aircraftId {
                Section {
                    HStack {
                        WordButton(Design.words.newChecklist, symbol: "plus") {
                            model.openPage(.checklistEdit(aircraft: aircraftId, checklist: nil))
                        }
                        Spacer(minLength: 0)
                    }
                } footer: {
                    Text("Die Reihenfolge der Checklisten änderst du in den Angaben des Flugzeugs.")
                }
            }
        }
        .sheetList()
    }

    @ViewBuilder
    private func lists(_ board: ChecklistBoardView, kind: ChecklistKindView, title: String) -> some View {
        let members = board.lists.filter { $0.kind == kind }
        if !members.isEmpty {
            Section(title) {
                ForEach(members, id: \.id) { list in
                    ActionRow(
                        offer: list.offer, name: list.name, highlighted: board.next == list.id,
                        perform: { perform($0, list) }
                    ) {
                        HStack(spacing: 14) {
                            Image(systemName: symbol(list, kind: kind))
                                .font(.system(size: 26, weight: .semibold))
                                .foregroundStyle(color(list, kind: kind))
                                .frame(width: 34)
                            VStack(alignment: .leading, spacing: 2) {
                                Text(list.name)
                                    .font(.title3.weight(.semibold))
                                Text(board.next == list.id ? "\(list.progress) · als nächste dran" : list.progress)
                                    .font(.subheadline)
                                    .monospacedDigit()
                                    .foregroundStyle(.secondary)
                            }
                        }
                    }
                }
            }
        }
    }

    private func perform(_ action: RowActionKind, _ list: ChecklistView) {
        switch action {
        case .open: model.openSheet(.checklist(checklist: list.id))
        case .edit:
            if let aircraftId { model.openPage(.checklistEdit(aircraft: aircraftId, checklist: list.id)) }
        case .delete: model.deleteChecklist(list.id)
        case .choose, .duplicate, .returnFlight, .moveUp, .moveDown: break
        }
    }

    private func symbol(_ list: ChecklistView, kind: ChecklistKindView) -> String {
        if list.nextItem == nil, !list.items.isEmpty { return "checkmark.circle.fill" }
        return kind == .emergency ? "exclamationmark.triangle.fill" : "list.bullet.circle"
    }

    /// Rot ist hier der Notfall, grün das Erledigte; alles andere steht in
    /// der Farbe der Schrift.
    private func color(_ list: ChecklistView, kind: ChecklistKindView) -> Color {
        if list.nextItem == nil, !list.items.isEmpty { return .green }
        return kind == .emergency ? Design.warning : .primary
    }
}

/// Eine Checkliste zum Abhaken, als Inhalt eines Blatts (UX-030): große
/// Zeilen, der nächste Punkt hervorgehoben und unten die eine Hauptaktion,
/// die ihn bestätigt. Name und Stand stehen im Kopf des Blatts; „Zurück“
/// führt zu den Checklisten.
struct ChecklistRunContent: View {
    let model: AppModel
    let id: UInt64

    private var list: ChecklistView? { model.checklists?.lists.first { $0.id == id } }

    var body: some View {
        if let list {
            VStack(spacing: 0) {
                ScrollViewReader { proxy in
                    List {
                        Section {
                            ForEach(Array(list.items.enumerated()), id: \.offset) { index, item in
                                Button {
                                    model.checkItem(list.id, item: index, checked: !item.done)
                                } label: {
                                    row(item, isNext: list.nextItem.map(Int.init) == index)
                                }
                                .buttonStyle(.plain)
                                .listRowBackground(list.nextItem.map(Int.init) == index ? SelectedRowBackground() : nil)
                                // Die Zeile ist schon hoch genug zum
                                // Treffen: ohne den Rand der Liste passen
                                // mehr Punkte ins Blatt.
                                .listRowInsets(EdgeInsets(top: 2, leading: 16, bottom: 2, trailing: 16))
                                .id(index)
                            }
                        } footer: {
                            Text("Tippen hakt einen Punkt ab oder nimmt den Haken zurück. Abgeschrieben von dir: Maßgeblich ist das Flughandbuch.")
                        }
                        Section {
                            HStack {
                                WordButton(
                                    "Haken zurücknehmen", symbol: "arrow.counterclockwise", destructive: true,
                                    spoken: "Haken von \(list.name) zurücknehmen"
                                ) {
                                    model.resetChecklist(list.id)
                                }
                                .disabled(list.checked == 0)
                                .opacity(list.checked == 0 ? 0.4 : 1)
                                Spacer(minLength: 0)
                            }
                        }
                    }
                    .sheetList()
                    .onChange(of: list.nextItem) { _, next in
                        guard let next else { return }
                        withAnimation { proxy.scrollTo(Int(next), anchor: .center) }
                    }
                    .onAppear {
                        if let next = list.nextItem { proxy.scrollTo(Int(next), anchor: .center) }
                    }
                }
                Divider()
                confirmBar(list)
            }
        } else {
            SheetNote(text: "Diese Checkliste gibt es nicht mehr.")
        }
    }

    private func row(_ item: ChecklistItemView, isNext: Bool) -> some View {
        HStack(spacing: 14) {
            Image(systemName: item.done ? "checkmark.circle.fill" : "circle")
                .font(.system(size: 30, weight: .semibold))
                .foregroundStyle(item.done ? Color.green : Color.secondary)
            Text(item.text)
                .font(.title3.weight(isNext ? .bold : .semibold))
            Spacer(minLength: 8)
            if let response = item.response {
                Text(response)
                    .font(.title3.weight(.bold))
                    .multilineTextAlignment(.trailing)
            }
        }
        .opacity(item.done ? 0.55 : 1)
        .frame(minHeight: 60)
        .contentShape(Rectangle())
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(item.done ? .isSelected : [])
    }

    /// Die eine Hauptaktion unten: bestätigt den nächsten offenen Punkt; ist
    /// die Checkliste fertig, führt sie zur nächsten.
    @ViewBuilder
    private func confirmBar(_ list: ChecklistView) -> some View {
        VStack(spacing: 8) {
            if let next = list.nextItem, list.items.indices.contains(Int(next)) {
                let item = list.items[Int(next)]
                SheetPrimaryButton(
                    caption: "Bestätigen",
                    label: item.response.map { "\(item.text): \($0)" } ?? item.text
                ) {
                    model.checkNextItem(list.id)
                }
            } else {
                Label("\(list.name): fertig", systemImage: "checkmark.circle.fill")
                    .font(.title3.weight(.bold))
                    .foregroundStyle(.green)
                    .frame(maxWidth: .infinity, minHeight: 44)
                if let next = model.checklists?.next, next != list.id,
                   let name = model.checklists?.lists.first(where: { $0.id == next })?.name {
                    SheetPrimaryButton(label: "Weiter: \(name)") {
                        model.openSheet(.checklist(checklist: next))
                    }
                }
            }
        }
        .padding(.horizontal, 12)
        .padding(.vertical, 10)
    }
}

/// Eine Checkliste, solange sie geschrieben wird.
struct ChecklistDraft: Equatable {
    let aircraftId: UInt64
    /// Die Checkliste im Kern; `nil` für eine neue.
    let checklistId: UInt64?
    var name = ""
    var kind: ChecklistKindView = .normal
    var text = ""

    init(aircraftId: UInt64, list: ChecklistView?) {
        self.aircraftId = aircraftId
        checklistId = list?.id
        name = list?.name ?? ""
        kind = list?.kind ?? .normal
        text = list?.text ?? ""
    }
}

/// Die Seite „Checkliste“ (UX-021): Name, Art und die Punkte als Text,
/// einer je Zeile. Ob das brauchbar ist, sagt der Kern. „Sichern“ gibt die
/// Checkliste an den Kern und führt zurück.
struct ChecklistEditPage: View {
    @Bindable var model: AppModel
    let frame: PageFrameView
    let aircraftId: UInt64
    /// Die Checkliste im Kern; `nil` für eine neue.
    let checklistId: UInt64?
    @State private var problem: String?

    private var draft: Binding<ChecklistDraft> {
        Binding(
            get: { model.checklistEdit?.value ?? ChecklistDraft(aircraftId: aircraftId, list: nil) },
            set: { model.checklistEdit?.value = $0 }
        )
    }

    var body: some View {
        PageScaffold(model: model, title: frame.title, subtitle: frame.subtitle, back: { model.pageBack() }) { wide in
            PageColumns(wide: wide) {
                if let problem {
                    Section {
                        Label(problem, systemImage: "exclamationmark.triangle.fill")
                            .font(.subheadline.weight(.semibold))
                            .listRowBackground(Design.caution.opacity(0.35))
                    }
                }
                if model.checklistEdit?.resumed == true {
                    ResumedNote { model.checklistEdit?.reset() }
                }
                Section {
                    // Ohne Autokorrektur: Sie machte im Simulator aus „Vor“ ein „For“.
                    TextField("Name, z.B. Vor dem Anlassen", text: draft.name)
                        .autocorrectionDisabled()
                        .frame(minHeight: 44)
                    Picker("Art", selection: draft.kind) {
                        Text("Normal").tag(ChecklistKindView.normal)
                        Text("Notfall").tag(ChecklistKindView.emergency)
                    }
                    .pickerStyle(.segmented)
                } header: {
                    Text("Name und Art")
                } footer: {
                    Text("Notfall-Checklisten stehen unter „\(Design.words.checklists)“ zuerst.")
                }
            } right: {
                Section {
                    TextEditor(text: draft.text)
                        .frame(minHeight: 320)
                        .autocorrectionDisabled()
                        .accessibilityLabel("Punkte, einer je Zeile")
                } header: {
                    Text("Punkte, einer je Zeile")
                } footer: {
                    Text("Was zu prüfen ist und was herauskommen soll, trennt eine Punktreihe, ein Doppelpunkt oder ein Gedankenstrich, zum Beispiel „Kraftstoffhahn .... AUF“. Leere Zeilen zählen nicht. Ändern sich die Punkte, gelten die Haken dieser Checkliste in keinem Flug mehr. Maßgeblich bleibt das Flughandbuch.")
                }
            }
        } primary: {
            PrimaryButton(label: frame.primary ?? Design.words.save, symbol: "checkmark") { save() }
        }
        .discardGuard(model, dirty: model.checklistEdit?.dirty ?? false) { model.checklistEdit = nil }
        .onAppear { model.beginChecklistEdit(aircraft: aircraftId, checklist: checklistId) }
    }

    private func save() {
        let current = draft.wrappedValue
        let result = current.checklistId.map {
            model.updateChecklist($0, name: current.name, kind: current.kind, text: current.text)
        } ?? model.createChecklist(aircraft: aircraftId, name: current.name, kind: current.kind, text: current.text)
        switch result {
        case .success:
            model.checklistEdit = nil
            model.pageBackNow()
        case .failure(let failure):
            problem = failure.reason.prefix(1).uppercased() + failure.reason.dropFirst() + "."
        }
    }
}
