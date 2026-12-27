import OFDCore
import SwiftUI

/// Die Seite „Logbuch“ (LOG-001, UX-020): die Summen in einem Feld, darunter
/// jeder beendete Flug mit den Zeiten, die der Kern aus den Positionen
/// bestimmt hat. Jede Zeile zeigt, was sich mit ihr tun lässt: „Ändern“ als
/// Knopf, dahinter Löschen. Unten rechts geht das Logbuch als Tabelle
/// hinaus.
struct LogbookPage: View {
    let model: AppModel
    let frame: PageFrameView

    private var logbook: LogbookScreenView? { model.logbook }

    var body: some View {
        PageScaffold(model: model, title: frame.title, subtitle: frame.subtitle, back: { model.pageBack() }) { wide in
            VStack(spacing: Design.gap) {
                if let logbook, !logbook.entries.isEmpty {
                    ResultField(cells: sums(logbook), columns: wide ? 4 : 2)
                }
                PageList {
                    if let logbook {
                        if logbook.entries.isEmpty {
                            Section {
                                Text("Noch kein Flug im Logbuch. Mit „Flug beenden“ schreibt die App den Flug hierher.")
                                    .foregroundStyle(.secondary)
                            }
                        } else {
                            Section {
                                ForEach(logbook.entries, id: \.id) { entry in
                                    ActionRow(offer: entry.offer, name: name(entry), perform: { perform($0, entry) }) {
                                        LogEntryRow(entry: entry)
                                    }
                                }
                            } header: {
                                Text("Flüge, der jüngste zuerst")
                            } footer: {
                                Text("Ändern lassen sich Orte, Landungen, Name und Bemerkungen. Uhrzeiten in UTC, gerechnet aus den Positionen des Empfängers. Für das Bordbuch zählt die Uhr im Cockpit. Simulierte Flüge zählen in keiner Summe und stehen nicht in der Tabelle; die Tabelle trennt die Spalten mit Semikolon, wie Tabellenprogramme in Deutschland sie erwarten.")
                            }
                        }
                    }
                }
            }
        } primary: {
            if let label = frame.primary {
                if let table = model.logbookCsv(), (logbook?.flights ?? 0) > 0 {
                    ShareLink(item: table, preview: SharePreview("Logbuch als Tabelle (CSV)")) {
                        PrimaryLabel(label: label, symbol: "square.and.arrow.up")
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Logbuch als Tabelle weitergeben")
                } else {
                    PrimaryButton(
                        label: label, symbol: "square.and.arrow.up", enabled: false,
                        spoken: "Logbuch als Tabelle weitergeben, noch kein Flug"
                    ) {}
                }
            }
        }
        .onAppear { model.refreshLogbook() }
    }

    /// Die Summen des Logbuchs als Feld. Die Zahlen nennt der Kern.
    private func sums(_ logbook: LogbookScreenView) -> [ResultCellView] {
        func cell(_ label: String, _ value: String, _ unit: String) -> ResultCellView {
            ResultCellView(
                label: label, value: value, unit: unit, note: "", tone: .plain,
                spoken: unit.isEmpty ? "\(label) \(value)" : "\(label) \(value) \(unit)"
            )
        }
        return [
            cell("Flüge", "\(logbook.flights)", ""),
            cell("Flugzeit", logbook.flightTime, "h"),
            cell("Blockzeit", logbook.blockTime, "h"),
            cell("Landungen", "\(logbook.landings)", ""),
        ]
    }

    private func name(_ entry: LogEntryView) -> String {
        entry.date.isEmpty ? "Eintrag ohne Datum" : "Eintrag vom \(entry.date)"
    }

    private func perform(_ action: RowActionKind, _ entry: LogEntryView) {
        switch action {
        case .edit: model.openPage(.logEntry(entry: entry.id))
        case .delete: model.deleteLogEntry(entry.id)
        case .open, .choose, .duplicate, .returnFlight, .moveUp, .moveDown: break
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
    }
}

/// Ein Eintrag im Logbuch, solange er geändert wird.
struct LogDraft: Identifiable, Equatable {
    let id: UInt64
    let title: String
    var from: String
    var to: String
    var landings: String
    var pilot: String
    var remarks: String

    /// Ein leerer Entwurf, solange der Eintrag noch nicht gelesen ist.
    init(id: UInt64) {
        self.id = id
        title = "Eintrag"
        from = ""
        to = ""
        landings = ""
        pilot = ""
        remarks = ""
    }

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

/// Die Seite „Eintrag“ (UX-021): ein Flug des Logbuchs. Ändern lässt sich
/// nur, was der Pilot besser weiß: Orte, Landungen, Name und Bemerkungen.
/// Daneben stehen die Zeiten, die der Kern gemessen hat.
struct LogEntryPage: View {
    @Bindable var model: AppModel
    let frame: PageFrameView
    let entryId: UInt64
    @State private var problem: String?

    private var entry: LogEntryView? { model.logbook?.entries.first { $0.id == entryId } }

    private var draft: Binding<LogDraft> {
        Binding(
            get: {
                model.logEdit?.value ?? LogDraft(id: entryId)
            },
            set: { model.logEdit?.value = $0 }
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
                if model.logEdit?.resumed == true {
                    ResumedNote { model.logEdit?.reset() }
                }
                Section {
                    field("Start", "unbekannt", draft.from, capitals: true)
                    field("Landung", "unbekannt", draft.to, capitals: true)
                    LabeledContent("Landungen") {
                        TextField("Zahl", text: draft.landings)
                            .keyboardType(.numberPad)
                            .multilineTextAlignment(.trailing)
                            .monospacedDigit()
                            .frame(minHeight: 44)
                    }
                    field("Pilot", "Name", draft.pilot, capitals: false)
                    field("Bemerkungen", "Bemerkungen", draft.remarks, capitals: false)
                } header: {
                    Text("Angaben")
                } footer: {
                    Text("Die Zeiten hat die App aus den Positionen bestimmt; sie lassen sich hier nicht ändern.")
                }
            } right: {
                if let entry {
                    Section {
                        LabeledContent("Datum", value: entry.date.isEmpty ? "–" : entry.date)
                        if !entry.aircraft.isEmpty {
                            LabeledContent("Flugzeug", value: entry.aircraft)
                        }
                        LabeledContent("Flugzeit", value: "\(entry.flightTime) h")
                        LabeledContent("Blockzeit", value: "\(entry.blockTime) h")
                        LabeledContent("Strecke", value: Format.nauticalMiles(entry.distanceNm))
                        Text(entry.times)
                            .font(.subheadline)
                            .monospacedDigit()
                        ForEach(entry.notes, id: \.self) { note in
                            Text(note)
                                .font(.subheadline.weight(.semibold))
                        }
                    } header: {
                        Text("Gemessen")
                    } footer: {
                        Text("Uhrzeiten in UTC, gerechnet aus den Positionen des Empfängers. Für das Bordbuch zählt die Uhr im Cockpit.")
                    }
                }
            }
        } primary: {
            PrimaryButton(label: frame.primary ?? Design.words.save, symbol: "checkmark") { save() }
        }
        .discardGuard(model, dirty: model.logEdit?.dirty ?? false) { model.logEdit = nil }
        .onAppear { model.beginLogEdit(entryId) }
    }

    private func field(_ label: String, _ prompt: String, _ text: Binding<String>, capitals: Bool) -> some View {
        LabeledContent(label) {
            TextField(prompt, text: text)
                .textInputAutocapitalization(capitals ? .characters : .sentences)
                .autocorrectionDisabled()
                .multilineTextAlignment(.trailing)
                .frame(minHeight: 44)
        }
    }

    private func save() {
        let current = draft.wrappedValue
        guard let landings = UInt32(current.landings.trimmingCharacters(in: .whitespaces)) else {
            problem = "Landungen ist eine ganze Zahl."
            return
        }
        let edit = LogEditInput(
            from: current.from,
            to: current.to,
            landings: landings,
            pilot: current.pilot,
            remarks: current.remarks
        )
        switch model.updateLogEntry(current.id, edit) {
        case .success:
            model.logEdit = nil
            model.pageBackNow()
        case .failure(let rejected):
            problem = rejected.reason
        }
    }
}
