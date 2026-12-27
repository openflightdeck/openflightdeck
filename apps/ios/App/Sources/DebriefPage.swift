import OFDCore
import SwiftUI

/// Die Seite Nachbereitung (UX-021): die Zahlen des letzten Flugs in einem
/// Feld wie das Ergebnis der Planung, darunter seine Uhrzeiten, der Eintrag
/// im Logbuch und was daran offen ist. Unten rechts führt „Ins Logbuch“ zum
/// Eintrag des Flugs, ohne Eintrag „Logbuch“ zur Liste. Die Seite liegt über
/// der Karte; „Karte“ rechts oben führt zu ihr, „Übersicht“ auf der Karte
/// zurück.
///
/// Was auf der Seite steht, kommt fertig formuliert aus dem Kern; hier wird
/// nichts gerechnet.
struct DebriefPage: View {
    let model: AppModel

    private var page: DebriefPageView? { model.debriefPage }

    var body: some View {
        PageScaffold(
            model: model,
            title: page?.title ?? Design.words.phaseDebrief,
            subtitle: page?.subtitle ?? "",
            buttons: 2
        ) { wide in
            VStack(spacing: Design.gap) {
                if let page {
                    ResultField(cells: page.result, columns: wide ? page.result.count : 2)
                    // Nebeneinander stehen die Zeiten links und der Eintrag
                    // rechts; untereinander folgt der Eintrag auf die
                    // Zeiten, die Hinweise stehen am Ende.
                    if wide {
                        PageColumns(wide: true) {
                            timesSection(page)
                            notesSection(page)
                        } right: {
                            entrySection(page)
                        }
                    } else {
                        PageList {
                            timesSection(page)
                            entrySection(page)
                            notesSection(page)
                        }
                    }
                }
            }
        } primary: {
            if let page {
                PrimaryButton(label: page.primaryLabel, symbol: "book.closed") {
                    if case .logbook = page.primaryPage { model.refreshLogbook() }
                    model.openPage(page.primaryPage)
                }
            }
        }
        .onAppear { model.refreshDebrief() }
    }

    /// Die Uhrzeiten des Flugs.
    @ViewBuilder
    private func timesSection(_ page: DebriefPageView) -> some View {
        if !page.times.isEmpty {
            Section {
                ForEach(page.times, id: \.label) { line in
                    row(line)
                }
            } header: {
                Text("Zeiten")
            }
        }
    }

    /// Der Eintrag des Flugs im Logbuch und was daran offen ist.
    @ViewBuilder
    private func entrySection(_ page: DebriefPageView) -> some View {
        if !page.entry.isEmpty || !page.open.isEmpty {
            Section {
                ForEach(page.open, id: \.text) { point in
                    Label {
                        Text(point.text)
                            .font(.subheadline.weight(.semibold))
                    } icon: {
                        Image(systemName: (point.problem ? StepStateKind.problem : .open).symbol)
                            .foregroundStyle(point.problem ? Design.warning : Color.secondary)
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(point.problem ? "Problem: \(point.text)" : "Offen: \(point.text)")
                }
                ForEach(page.entry, id: \.label) { line in
                    row(line)
                }
                // Der Knopf unten rechts führt zum Eintrag dieses Flugs;
                // die übrigen Einträge stehen im Logbuch.
                if case .logEntry = page.primaryPage {
                    Button {
                        model.refreshLogbook()
                        model.openPage(.logbook)
                    } label: {
                        HStack {
                            Label("Alle Einträge", systemImage: "book.closed")
                            Spacer()
                            Image(systemName: "chevron.right")
                                .font(.footnote.weight(.semibold))
                                .foregroundStyle(.tertiary)
                        }
                        .frame(minHeight: 44)
                        .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel("Logbuch, alle Einträge")
                }
            } header: {
                Text("Eintrag im Logbuch")
            } footer: {
                if !page.open.isEmpty {
                    Text("Was fehlt, gibst du über „\(page.primaryLabel)“ ein.")
                }
            }
        }
    }

    /// Was der Pilot zu den Zahlen wissen muss.
    @ViewBuilder
    private func notesSection(_ page: DebriefPageView) -> some View {
        if !page.notes.isEmpty {
            Section {
                ForEach(page.notes, id: \.self) { note in
                    Text(note)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                }
            } header: {
                Text("Hinweise")
            }
        }
    }

    private func row(_ line: DebriefLineView) -> some View {
        LabeledContent(line.label) {
            Text(line.value)
                .monospacedDigit()
                .multilineTextAlignment(.trailing)
        }
        .frame(minHeight: 36)
    }
}
