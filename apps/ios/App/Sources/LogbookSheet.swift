import OFDCore
import SwiftUI

/// Das Logbuch (LOG-001): Jeder beendete Flug steht mit den Zeiten da, die
/// der Kern aus den Positionen bestimmt hat. Ändern lässt sich nur, was der
/// Pilot besser weiß: Orte, Landungen, Name und Bemerkungen.
struct LogbookSheet: View {
    let model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var editing: LogDraft?

    private var logbook: LogbookScreenView? { model.logbook }

    var body: some View {
        NavigationStack {
            List {
                if let logbook {
                    Section {
                        if logbook.entries.isEmpty {
                            Text("Noch kein Flug im Logbuch. Mit „Flug beenden“ schreibt die App den Flug hierher.")
                                .foregroundStyle(.secondary)
                        } else {
                            LabeledContent("Flüge") {
                                Text("\(logbook.flights)")
                                    .monospacedDigit()
                                    .fontWeight(.semibold)
                            }
                            LabeledContent("Flugzeit") {
                                Text("\(logbook.flightTime) h")
                                    .monospacedDigit()
                                    .fontWeight(.semibold)
                            }
                            LabeledContent("Blockzeit") {
                                Text("\(logbook.blockTime) h")
                                    .monospacedDigit()
                            }
                            LabeledContent("Landungen") {
                                Text("\(logbook.landings)")
                                    .monospacedDigit()
                            }
                        }
                    } header: {
                        Text("Summen")
                    } footer: {
                        if !logbook.entries.isEmpty {
                            Text("Simulierte Flüge zählen in keiner Summe und stehen nicht in der Tabelle.")
                        }
                    }
                    if !logbook.entries.isEmpty {
                        Section {
                            ForEach(logbook.entries, id: \.id) { entry in
                                Button {
                                    editing = LogDraft(entry)
                                } label: {
                                    LogEntryRow(entry: entry)
                                        .contentShape(Rectangle())
                                }
                                .buttonStyle(.plain)
                                .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                                    Button(role: .destructive) {
                                        model.deleteLogEntry(entry.id)
                                    } label: {
                                        Label("Löschen", systemImage: "trash")
                                    }
                                }
                            }
                        } header: {
                            Text("Flüge, der jüngste zuerst")
                        } footer: {
                            Text("Tippen ändert Orte, Landungen, Name und Bemerkungen. Löschen: Zeile nach links wischen. Uhrzeiten in UTC, gerechnet aus den Positionen des Empfängers. Für das Bordbuch zählt die Uhr im Cockpit.")
                        }
                        if let table = model.logbookCsv(), logbook.flights > 0 {
                            Section {
                                ShareLink(
                                    item: table,
                                    preview: SharePreview("Logbuch als Tabelle (CSV)")
                                ) {
                                    Label("Als Tabelle weitergeben (CSV)", systemImage: "square.and.arrow.up")
                                        .font(.headline)
                                        .frame(minHeight: 44)
                                }
                            } footer: {
                                Text("Die Tabelle trennt die Spalten mit Semikolon, wie Tabellenprogramme in Deutschland sie erwarten.")
                            }
                        }
                    }
                }
            }
            .navigationTitle("Logbuch")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .confirmationAction) {
                    Button("Fertig") { dismiss() }
                }
            }
            .onAppear { model.refreshLogbook() }
            .sheet(item: $editing) { draft in
                LogEntryEditor(model: model, draft: draft)
            }
        }
    }
}

private struct LogEntryRow: View {
    let entry: LogEntryView

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(entry.date.isEmpty ? "Ohne Datum" : entry.date)
                    .font(.headline)
                    .monospacedDigit()
                if entry.simulated {
                    Text("SIMULATION")
                        .font(.system(size: 12, weight: .heavy))
                        .padding(.horizontal, 6)
                        .padding(.vertical, 2)
                        .foregroundStyle(.black)
                        .background(Design.caution, in: RoundedRectangle(cornerRadius: 6))
                }
                Spacer(minLength: 0)
                Text("\(entry.flightTime) h")
                    .font(.headline)
                    .monospacedDigit()
            }
            Text("\(entry.from.isEmpty ? "unbekannt" : entry.from) → \(entry.to.isEmpty ? "unbekannt" : entry.to)")
                .font(.subheadline.weight(.semibold))
            if !entry.aircraft.isEmpty {
                Text(entry.aircraft)
                    .font(.subheadline)
            }
            Text(entry.times)
                .font(.caption)
                .monospacedDigit()
            Text("Blockzeit \(entry.blockTime) h · \(entry.landings == 1 ? "1 Landung" : "\(entry.landings) Landungen") · \(Format.nauticalMiles(entry.distanceNm))")
                .font(.caption)
                .monospacedDigit()
            if !entry.pilot.isEmpty {
                Text("Pilot: \(entry.pilot)")
                    .font(.caption)
            }
            if !entry.remarks.isEmpty {
                Text(entry.remarks)
                    .font(.caption)
            }
            ForEach(entry.notes, id: \.self) { note in
                Text(note)
                    .font(.caption.weight(.semibold))
            }
        }
        .padding(.vertical, 2)
        .accessibilityElement(children: .combine)
    }
}

/// Ein Eintrag im Logbuch, solange er geändert wird.
struct LogDraft: Identifiable {
    let id: UInt64
    let title: String
    var from: String
    var to: String
    var landings: String
    var pilot: String
    var remarks: String

    init(_ entry: LogEntryView) {
        id = entry.id
        title = entry.date.isEmpty ? "Eintrag" : "Flug vom \(entry.date)"
        from = entry.from
        to = entry.to
        landings = String(entry.landings)
        pilot = entry.pilot
        remarks = entry.remarks
    }
}

private struct LogEntryEditor: View {
    let model: AppModel
    @State var draft: LogDraft
    @Environment(\.dismiss) private var dismiss
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    LabeledContent("Start") {
                        TextField("unbekannt", text: $draft.from)
                            .textInputAutocapitalization(.characters)
                            .autocorrectionDisabled()
                            .multilineTextAlignment(.trailing)
                    }
                    LabeledContent("Landung") {
                        TextField("unbekannt", text: $draft.to)
                            .textInputAutocapitalization(.characters)
                            .autocorrectionDisabled()
                            .multilineTextAlignment(.trailing)
                    }
                    LabeledContent("Landungen") {
                        TextField("Zahl", text: $draft.landings)
                            .keyboardType(.numberPad)
                            .multilineTextAlignment(.trailing)
                            .monospacedDigit()
                    }
                    LabeledContent("Pilot") {
                        TextField("Name", text: $draft.pilot)
                            .autocorrectionDisabled()
                            .multilineTextAlignment(.trailing)
                    }
                    LabeledContent("Bemerkungen") {
                        TextField("Bemerkungen", text: $draft.remarks)
                            .multilineTextAlignment(.trailing)
                    }
                } footer: {
                    Text("Die Zeiten hat die App aus den Positionen bestimmt; sie lassen sich hier nicht ändern.")
                }
                if let problem {
                    Section {
                        Text(problem)
                            .foregroundStyle(.red)
                    }
                }
            }
            .navigationTitle(draft.title)
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Sichern") { save() }
                }
            }
        }
    }

    private func save() {
        guard let landings = UInt32(draft.landings.trimmingCharacters(in: .whitespaces)) else {
            problem = "Landungen ist eine ganze Zahl."
            return
        }
        let edit = LogEditInput(
            from: draft.from,
            to: draft.to,
            landings: landings,
            pilot: draft.pilot,
            remarks: draft.remarks
        )
        switch model.updateLogEntry(draft.id, edit) {
        case .success: dismiss()
        case .failure(let rejected): problem = rejected.reason
        }
    }
}
