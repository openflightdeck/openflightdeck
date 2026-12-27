import OFDCore
import SwiftUI

/// Ein NOTAM in einer Liste (NTM-004): der Klartext als Lesehilfe, darunter
/// immer der Wortlaut. Gelesen und eingeordnet hat der Kern.
struct NotamRow: View {
    let notam: NotamItemView

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                // Ein Zeichen für Sperr- und Beschränkungsgebiete; an der
                // Farbe allein soll es niemand ablesen müssen.
                if notam.restricted {
                    Image(systemName: notam.crossesRoute ? "xmark.octagon.fill" : "exclamationmark.triangle.fill")
                        .foregroundStyle(notam.crossesRoute ? Color.red : Design.caution)
                }
                Text(notam.title)
                    .font(.headline)
                Spacer(minLength: 0)
                Text(notam.id)
                    .font(.subheadline.weight(.semibold))
                    .monospacedDigit()
            }
            if !notam.place.isEmpty {
                Text(notam.place)
                    .font(.subheadline.weight(.semibold))
            }
            ForEach(notam.notes, id: \.self) { note in
                Text(note)
                    .font(.subheadline.weight(.semibold))
                    .foregroundStyle(notam.crossesRoute && notam.restricted && !notam.minor ? Color.red : Color.primary)
            }
            Text(notam.valid)
                .font(.subheadline)
            if let limits = notam.limits {
                Text("Höhe: \(limits)")
                    .font(.subheadline)
            }
            Text(notam.raw)
                .font(.footnote.monospaced())
                .textSelection(.enabled)
                .padding(.vertical, 2)
            if !notam.origin.isEmpty {
                Text(notam.origin)
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
        }
        .opacity(notam.minor ? 0.7 : 1)
        .accessibilityElement(children: .combine)
    }
}

/// Quelle, Alter und Umfang der NOTAMs und der Satz, was die Liste nicht
/// leistet. Steht unter jeder Liste von NOTAMs.
struct NotamSourceSection: View {
    let status: NotamStatusView

    var body: some View {
        Section("Quelle der NOTAMs") {
            Text(status.label)
                .font(.subheadline.weight(status.stale || !status.loaded ? .bold : .regular))
                .foregroundStyle(status.stale ? Design.caution : Color.primary)
            ForEach(status.lines, id: \.self) { line in
                Text(line)
                    .font(.caption)
                    .monospacedDigit()
            }
            if let problem = status.problem, status.loaded {
                Text(problem)
                    .font(.caption)
                    .foregroundStyle(.red)
            }
            Text(status.caveat)
                .font(.caption.weight(.semibold))
        }
    }
}

/// Die Seite „NOTAM“ (NTM-004, UX-021): die NOTAM zum offenen Flug nach
/// Startplatz, Zielplatz, Route und Gebiet, am Ende, was voraussichtlich
/// nichts bedeutet. Darunter immer Quelle und Alter. Unten rechts liest
/// „Neu einlesen“ das neueste Paket aus der Paketablage.
struct NotamPage: View {
    let model: AppModel
    let frame: PageFrameView
    @State private var notams: FlightNotamsView?

    var body: some View {
        PageScaffold(model: model, title: frame.title, subtitle: frame.subtitle, back: { model.pageBack() }) { _ in
            PageList {
                if let notams {
                    Section {
                        Text(notams.window)
                            .font(.subheadline)
                        if !notams.status.loaded {
                            Text("Es sind keine NOTAMs geladen. Die App holt sie nicht selbst; sie liest ein signiertes NOTAM-Paket aus ihrer Paketablage.")
                                .font(.subheadline)
                        } else if notams.status.stale {
                            Label("Die geladenen NOTAMs sind veraltet.", systemImage: "exclamationmark.triangle.fill")
                                .font(.subheadline.weight(.semibold))
                                .foregroundStyle(Design.caution)
                        }
                        if notams.status.loaded && notams.count == 0 {
                            Text((model.route?.waypoints.isEmpty ?? true)
                                ? "Ohne Route gibt es keinen Flug, zu dem NOTAMs auszuwählen wären."
                                : "Keine NOTAMs zu Start, Ziel und Route gefunden.")
                                .font(.subheadline)
                        }
                    }
                    ForEach(notams.groups, id: \.label) { group in
                        Section("\(group.label): \(group.notams.count)") {
                            ForEach(group.notams, id: \.key) { notam in
                                NotamRow(notam: notam)
                            }
                        }
                    }
                    NotamSourceSection(status: notams.status)
                }
            }
        } primary: {
            if let label = frame.primary {
                PrimaryButton(label: label, symbol: "arrow.clockwise", spoken: "NOTAM-Paket neu einlesen") {
                    reload()
                }
            }
        }
        .task {
            // Solange die Seite offen ist, altert der Abruf, und es kann
            // ein neues Paket kommen.
            while !Task.isCancelled {
                reload()
                try? await Task.sleep(for: .seconds(30))
            }
        }
    }

    private func reload() {
        model.loadNotams()
        notams = model.flightNotams()
    }
}
