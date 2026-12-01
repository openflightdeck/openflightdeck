import OFDCore
import SwiftUI

/// Die Checklisten des offenen Flugs (CHK-002): eine Liste zur Auswahl, und
/// je Checkliste große Zeilen zum Abhaken. Die Haken gehören zum Flug und
/// überstehen einen Neustart. Die App liefert keine Checklisten mit; jeder
/// schreibt seine aus dem Flughandbuch ab (CHK-001).
struct ChecklistsSheet: View {
    let model: AppModel
    @Environment(\.dismiss) private var dismiss
    /// Die offene Checkliste; ohne sie steht die Auswahl da.
    @State private var open: UInt64?

    private var board: ChecklistBoardView? { model.checklists }
    private var aircraftId: UInt64? { model.route?.flight.aircraft?.id }
    /// Ändern lassen sich Checklisten nur beim Planen.
    private var editing: Bool { model.hud.phase.content.planningInputs }

    var body: some View {
        NavigationStack {
            List {
                if let board, !board.lists.isEmpty {
                    lists(board, kind: .emergency, title: "Notfall")
                    lists(board, kind: .normal, title: "Normal")
                    Section {
                        Button(role: .destructive) {
                            model.resetChecklist(nil)
                        } label: {
                            Label("Alle Haken zurücknehmen", systemImage: "arrow.counterclockwise")
                                .frame(minHeight: 48)
                        }
                        .disabled(board.lists.allSatisfy { $0.checked == 0 })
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
                        NavigationLink {
                            ChecklistManager(model: model, aircraftId: aircraftId)
                        } label: {
                            Label("Checklisten anlegen und ändern", systemImage: "pencil")
                                .frame(minHeight: 48)
                        }
                    }
                }
            }
            .navigationTitle(board?.aircraft.map { "Checklisten · \($0)" } ?? "Checklisten")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen") { dismiss() }
                }
            }
            .navigationDestination(item: $open) { id in
                ChecklistRun(model: model, id: id) { next in open = next }
                    // Eine andere Checkliste beginnt oben.
                    .id(id)
            }
        }
    }

    @ViewBuilder
    private func lists(_ board: ChecklistBoardView, kind: ChecklistKindView, title: String) -> some View {
        let members = board.lists.filter { $0.kind == kind }
        if !members.isEmpty {
            Section(title) {
                ForEach(members, id: \.id) { list in
                    Button {
                        open = list.id
                    } label: {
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
                            Spacer(minLength: 0)
                            Image(systemName: "chevron.right")
                                .foregroundStyle(.tertiary)
                        }
                        .frame(minHeight: 60)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .listRowBackground(board.next == list.id ? Color.accentColor.opacity(0.15) : nil)
                }
            }
        }
    }

    private func symbol(_ list: ChecklistView, kind: ChecklistKindView) -> String {
        if list.nextItem == nil, !list.items.isEmpty { return "checkmark.circle.fill" }
        return kind == .emergency ? "exclamationmark.triangle.fill" : "list.bullet.circle"
    }

    private func color(_ list: ChecklistView, kind: ChecklistKindView) -> Color {
        if list.nextItem == nil, !list.items.isEmpty { return .green }
        return kind == .emergency ? .red : .accentColor
    }
}

/// Eine Checkliste zum Abhaken: große Zeilen, der nächste Punkt hervorgehoben
/// und unten eine große Taste, die ihn bestätigt.
private struct ChecklistRun: View {
    let model: AppModel
    let id: UInt64
    /// Öffnet die Checkliste, die als nächste dran ist.
    let openNext: (UInt64) -> Void

    private var list: ChecklistView? { model.checklists?.lists.first { $0.id == id } }

    var body: some View {
        if let list {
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
                            .listRowBackground(list.nextItem.map(Int.init) == index ? Color.accentColor.opacity(0.18) : nil)
                            .id(index)
                        }
                    } footer: {
                        Text("Tippen hakt einen Punkt ab oder nimmt den Haken zurück. Abgeschrieben von dir: Maßgeblich ist das Flughandbuch.")
                    }
                }
                .onChange(of: list.nextItem) { _, next in
                    guard let next else { return }
                    withAnimation { proxy.scrollTo(Int(next), anchor: .center) }
                }
            }
            .safeAreaInset(edge: .bottom) { confirmBar(list) }
            .navigationTitle(list.name)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .primaryAction) {
                    Button("Zurücknehmen") { model.resetChecklist(list.id) }
                        .disabled(list.checked == 0)
                }
            }
        } else {
            Text("Diese Checkliste gibt es nicht mehr.")
                .foregroundStyle(.secondary)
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

    /// Die große Taste unten: bestätigt den nächsten offenen Punkt; ist die
    /// Checkliste fertig, führt sie zur nächsten.
    @ViewBuilder
    private func confirmBar(_ list: ChecklistView) -> some View {
        VStack(spacing: 8) {
            if let next = list.nextItem, list.items.indices.contains(Int(next)) {
                let item = list.items[Int(next)]
                Button {
                    model.checkNextItem(list.id)
                } label: {
                    VStack(spacing: 2) {
                        Text("Bestätigen")
                            .font(.subheadline.weight(.semibold))
                        Text(item.response.map { "\(item.text): \($0)" } ?? item.text)
                            .font(.title3.weight(.bold))
                            .lineLimit(2)
                            .minimumScaleFactor(0.7)
                    }
                    .frame(maxWidth: .infinity, minHeight: Design.touch)
                }
                .buttonStyle(.borderedProminent)
            } else {
                Label("\(list.name): fertig", systemImage: "checkmark.circle.fill")
                    .font(.title3.weight(.bold))
                    .foregroundStyle(.green)
                    .frame(maxWidth: .infinity, minHeight: 44)
                if let next = model.checklists?.next, next != list.id,
                   let name = model.checklists?.lists.first(where: { $0.id == next })?.name {
                    Button {
                        openNext(next)
                    } label: {
                        Text("Weiter: \(name)")
                            .font(.title3.weight(.bold))
                            .frame(maxWidth: .infinity, minHeight: Design.touch)
                    }
                    .buttonStyle(.borderedProminent)
                }
            }
        }
        .padding(.horizontal, 20)
        .padding(.vertical, 10)
        .background(.regularMaterial)
    }
}

/// Die Checklisten eines Flugzeugs anlegen, ändern, ordnen und löschen
/// (CHK-001). Jede Änderung geht sofort an den Kern.
struct ChecklistManager: View {
    let model: AppModel
    let aircraftId: UInt64

    private var lists: [ChecklistView] {
        model.aircraft.first { $0.id == aircraftId }?.checklists ?? []
    }

    var body: some View {
        List {
            Section {
                if lists.isEmpty {
                    Text("Noch keine Checkliste. Die App bringt keine mit: Du schreibst deine aus dem Flughandbuch ab.")
                        .foregroundStyle(.secondary)
                }
                ForEach(lists, id: \.id) { list in
                    NavigationLink {
                        ChecklistEditor(model: model, aircraftId: aircraftId, list: list)
                    } label: {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(list.name)
                                .font(.headline)
                            Text("\(list.kind == .emergency ? "Notfall" : "Normal") · \(list.items.count) \(list.items.count == 1 ? "Punkt" : "Punkte")")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        .frame(minHeight: 48)
                    }
                }
                .onMove { source, destination in
                    guard let from = source.first, lists.indices.contains(from) else { return }
                    // SwiftUI nennt die Stelle vor dem Herausnehmen.
                    model.moveChecklist(lists[from].id, to: destination > from ? destination - 1 : destination)
                }
                .onDelete { offsets in
                    guard let index = offsets.first, lists.indices.contains(index) else { return }
                    model.deleteChecklist(lists[index].id)
                }
            } footer: {
                if !lists.isEmpty {
                    Text("Tippen ändert eine Checkliste. Reihenfolge: Zeile halten und ziehen. Löschen: nach links wischen. Jede Änderung ist sofort gesichert.")
                }
            }
            Section {
                NavigationLink {
                    ChecklistEditor(model: model, aircraftId: aircraftId, list: nil)
                } label: {
                    Label("Checkliste anlegen", systemImage: "plus.circle.fill")
                        .font(.headline)
                        .frame(minHeight: 48)
                }
            }
        }
        .navigationTitle("Checklisten ändern")
        .navigationBarTitleDisplayMode(.inline)
    }
}

/// Eine Checkliste schreiben: Name, Art und die Punkte als Text, einer je
/// Zeile. Ob das brauchbar ist, sagt der Kern.
private struct ChecklistEditor: View {
    let model: AppModel
    let aircraftId: UInt64
    /// Die Checkliste im Kern; `nil` für eine neue.
    let checklistId: UInt64?
    @State private var name: String
    @State private var kind: ChecklistKindView
    @State private var text: String
    @State private var problem: String?
    @Environment(\.dismiss) private var dismiss

    init(model: AppModel, aircraftId: UInt64, list: ChecklistView?) {
        self.model = model
        self.aircraftId = aircraftId
        checklistId = list?.id
        _name = State(initialValue: list?.name ?? "")
        _kind = State(initialValue: list?.kind ?? .normal)
        _text = State(initialValue: list?.text ?? "")
    }

    var body: some View {
        Form {
            Section {
                // Ohne Autokorrektur: Sie machte im Simulator aus „Vor“ ein „For“.
                TextField("Name, z.B. Vor dem Anlassen", text: $name)
                    .autocorrectionDisabled()
                Picker("Art", selection: $kind) {
                    Text("Normal").tag(ChecklistKindView.normal)
                    Text("Notfall").tag(ChecklistKindView.emergency)
                }
                .pickerStyle(.segmented)
            }
            if let problem {
                Section {
                    Label(problem, systemImage: "exclamationmark.triangle.fill")
                        .font(.subheadline.weight(.semibold))
                        .listRowBackground(Design.caution.opacity(0.35))
                }
            }
            Section {
                TextEditor(text: $text)
                    .frame(minHeight: 320)
                    .autocorrectionDisabled()
            } header: {
                Text("Punkte, einer je Zeile")
            } footer: {
                Text("Was zu prüfen ist und was herauskommen soll, trennt eine Punktreihe, ein Doppelpunkt oder ein Gedankenstrich, zum Beispiel „Kraftstoffhahn .... AUF“. Leere Zeilen zählen nicht. Ändern sich die Punkte, gelten die Haken dieser Checkliste in keinem Flug mehr. Maßgeblich bleibt das Flughandbuch.")
            }
        }
        .navigationTitle(checklistId == nil ? "Checkliste anlegen" : "Checkliste ändern")
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            ToolbarItem(placement: .confirmationAction) {
                Button("Sichern") { save() }
                    .fontWeight(.bold)
            }
        }
    }

    private func save() {
        let result = checklistId.map {
            model.updateChecklist($0, name: name, kind: kind, text: text)
        } ?? model.createChecklist(aircraft: aircraftId, name: name, kind: kind, text: text)
        switch result {
        case .success:
            dismiss()
        case .failure(let failure):
            problem = failure.reason.prefix(1).uppercased() + failure.reason.dropFirst() + "."
        }
    }
}
