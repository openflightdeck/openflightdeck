import OFDCore
import SwiftUI
import UIKit

/// Die Seite Planung (UX-010): der Flug als Überschrift, das Ergebnis in
/// einem Feld, vier Schritte als Reiter (Route, Flugzeug, Navlog, Briefing),
/// unten fest das Höhenprofil der Route, die Quellenzeile und „Weiter“. Die
/// Seite liegt über der Karte; „Karte“ rechts oben führt zu ihr, „Plan“ auf
/// der Karte zurück in denselben Schritt.
///
/// Überschrift, Ergebnis, Stand der Schritte (UX-011) und der Knopf unten
/// kommen fertig formuliert aus dem Kern. Welcher Schritt offen ist, hält
/// der Kern als Zustand. Jede Eingabe geht als Command an den Kern; hier
/// wird nichts gerechnet.
///
/// Jede Zeile, die einen Ort hat, wechselt zur Karte und zeigt ihn dort
/// (PLN-009).
struct PlanningPage: View {
    let model: AppModel
    @State private var query = ""
    @State private var hits: [PointView] = []
    @FocusState private var searching: Bool
    /// Die Zwischenlandung, die gerade eingetragen wird.
    @State private var stopDraft: StopDraft?
    /// Das Flugzeug, das gerade geändert wird.
    @State private var aircraftDraft: AircraftDraft?
    /// Ob das Höhenprofil ausgeklappt ist. Ohne Wahl richtet es sich nach
    /// dem Format: im Hochformat ausgeklappt, im Querformat schmal.
    @State private var profileOpen: Bool?
    /// Ob die Tastatur zu sehen ist: Dann gehört die Höhe dem Schritt.
    @State private var keyboardUp = false

    /// Ab dieser Breite stehen zwei Spalten nebeneinander.
    private static let wide: CGFloat = 1000
    /// Breite der Meldungen neben der Überschrift.
    private static let messagesWidth: CGFloat = 400

    private var page: PlanPageView? { model.planPage }
    private var step: PlanStepKind { model.hud.planStep }
    private var route: RouteView? { model.route }
    private var content: PhaseContentView { model.hud.phase.content }

    private var sections: PlanSections {
        PlanSections(
            model: model,
            waypointButtons: true,
            blur: { searching = false },
            editStop: { stopDraft = $0 },
            openRow: { open($0) },
            showProfile: { profileOpen = true }
        )
    }

    var body: some View {
        GeometryReader { area in
            let wide = area.size.width >= Self.wide
            VStack(spacing: Design.gap) {
                header(wide: wide)
                if !wide, !model.hud.messages.isEmpty {
                    messages(narrow: false)
                        .frame(maxWidth: Design.columnMax, alignment: .leading)
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                if let page {
                    ResultField(cells: page.result, columns: wide ? page.result.count : 3)
                    tabs(page.steps)
                }
                stepContent(wide: wide)
                if !keyboardUp {
                    profile(open: profileOpen ?? !wide)
                    bottomRow
                }
            }
            .padding(Design.gap)
        }
        .background(Color(uiColor: .systemGroupedBackground).ignoresSafeArea())
        .animation(.easeOut(duration: 0.15), value: step)
        .animation(.easeOut(duration: 0.2), value: profileOpen)
        .onAppear { model.planPageAppeared() }
        .onChange(of: step) { _, _ in
            // Die Suche gehört zum Schritt Route.
            query = ""
            hits = []
            searching = false
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillShowNotification)) { _ in
            keyboardUp = true
        }
        .onReceive(NotificationCenter.default.publisher(for: UIResponder.keyboardWillHideNotification)) { _ in
            keyboardUp = false
        }
        .sheet(item: $stopDraft) { draft in
            StopEditor(model: model, draft: draft)
        }
        .sheet(item: $aircraftDraft) { draft in
            AircraftEditor(model: model, draft: draft) { _ in }
                .pageSized()
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
    }

    // MARK: Kopf

    /// Der Flug als Überschrift, klein darunter Datum, Abflugzeit und
    /// Flugzeug. Rechts bleibt der Platz der Knöpfe „Karte“ und „Menü“ frei.
    /// Bei genug Breite stehen die Meldungen neben der Überschrift, sonst
    /// darunter.
    private func header(wide: Bool) -> some View {
        HStack(alignment: .top, spacing: Design.gap) {
            title
            if wide, !model.hud.messages.isEmpty {
                messages(narrow: true)
                    .frame(width: Self.messagesWidth)
            }
        }
        .padding(.trailing, 2 * Design.touch + 2 * Design.gap)
    }

    /// Was die App meldet, steht auch auf der Seite: höchstens zwei Felder,
    /// der Rest hinter „weitere“.
    private func messages(narrow: Bool) -> some View {
        MessageColumn(messages: model.hud.messages, capacity: 2, narrow: narrow) { model.perform($0) }
    }

    private var title: some View {
        VStack(alignment: .leading, spacing: 3) {
            Text(page?.title ?? Design.words.phasePlan)
                .font(.system(size: 30, weight: .bold))
                .lineLimit(1)
                .minimumScaleFactor(0.5)
            Text(page?.subtitle ?? "")
                .font(.system(size: 15, weight: .medium))
                .monospacedDigit()
                .foregroundStyle(.secondary)
                .lineLimit(2)
                .minimumScaleFactor(0.8)
        }
        .frame(maxWidth: .infinity, minHeight: Design.touch, alignment: .leading)
        .padding(.leading, 4)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(.isHeader)
    }

    // MARK: Reiter

    /// Die vier Schritte als Reiter, gleich breit. Jeder zeigt seinen
    /// Stand: Haken oder Warnzeichen; das Wort dazu spricht VoiceOver.
    private func tabs(_ steps: [PlanStepView]) -> some View {
        HStack(spacing: Design.gap) {
            ForEach(steps, id: \.step) { status in
                StepTab(status: status, selected: status.step == step) {
                    model.setPlanStep(status.step)
                }
            }
        }
    }

    // MARK: Inhalt des Schritts

    /// Der Inhalt des Schritts füllt die Seite und rollt. Bei genug Breite
    /// in zwei Spalten, sonst untereinander.
    @ViewBuilder
    private func stepContent(wide: Bool) -> some View {
        if wide {
            HStack(alignment: .top, spacing: Design.gap) {
                VStack(spacing: Design.gap) {
                    if step == .route { searchField }
                    column { left }
                }
                column { right }
            }
        } else {
            VStack(spacing: Design.gap) {
                if step == .route { searchField }
                column {
                    left
                    right
                }
            }
        }
    }

    /// Eine Spalte der Seite: eine Liste, die für sich rollt.
    private func column(@ViewBuilder _ rows: () -> some View) -> some View {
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

    /// Die linke Spalte: was der Pilot in diesem Schritt eingibt.
    @ViewBuilder
    private var left: some View {
        switch step {
        case .route:
            if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                resultsSection
            } else {
                openSection
                sections.routeSection
                inputs([.altitude, .departure])
            }
        case .aircraft:
            openSection
            aircraftSection
            inputs([.fuel])
            sections.fuelSection
        case .navlog:
            openSection
            sections.navlogSection
            inputs([.wind])
            sections.stagesSection
        case .briefing:
            if model.briefing.isEmpty {
                Section {
                    Text("Die Liste steht da, sobald der Kern den Flug kennt.")
                        .foregroundStyle(.secondary)
                } header: {
                    Text("Briefing")
                }
            }
            sections.briefingSection
        }
    }

    /// Die rechte Spalte: was der Kern dazu sagt.
    @ViewBuilder
    private var right: some View {
        switch step {
        case .route:
            if (route?.legs ?? []).isEmpty {
                hint("Lufträume und Gelände", "Mit Start und Ziel stehen hier das Gelände und die Lufträume entlang der Route.")
            }
            sections.terrainSection
            sections.airspaceSections
        case .aircraft:
            if route?.flight.aircraft == nil {
                hint("Masse und Schwerpunkt", "Mit einem Flugzeug stehen hier die Beladung, Masse und Schwerpunkt mit der Hüllkurve.")
            }
            sections.loadingSection
        case .navlog:
            if route?.daylight == nil {
                hint("Tageslicht", "Mit Route, Flugzeug und Abflugzeit stehen hier die Ankunft und das Tageslicht am Ziel.")
            }
            sections.daylightSection
            if (route?.frequencies ?? []).isEmpty {
                hint("Frequenzen in Flugreihenfolge", "Mit Start und Ziel stehen hier die Frequenzen in der Reihenfolge des Flugs.")
            }
            sections.frequencySection
        case .briefing:
            documentsSection
        }
        // Quelle und Stand stehen fest am unteren Rand der Seite; die
        // Fußzeile der Spalte stünde hier ein zweites Mal.
    }

    /// Ein Abschnitt, in dem noch nichts stehen kann, mit dem Grund.
    private func hint(_ title: String, _ text: String) -> some View {
        Section {
            Text(text)
                .foregroundStyle(.secondary)
        } header: {
            Text(title)
        }
    }

    /// Die Angaben zum Flug, die in diesen Schritt gehören.
    @ViewBuilder
    private func inputs(_ parts: Set<FlightInputsSection.Part>) -> some View {
        if content.planningInputs, let flight = route?.flight {
            FlightInputsSection(model: model, flight: flight, parts: parts)
                // Ein anderer Flug bringt andere Angaben mit.
                .id("\(flight.id)-\(step)")
        }
    }

    /// Was in diesem Schritt offen ist, wie der Kern es nennt (UX-011).
    /// Im Schritt Briefing sagt es die Liste selbst.
    @ViewBuilder
    private var openSection: some View {
        if let status = page?.steps.first(where: { $0.step == step }), !status.open.isEmpty {
            Section {
                ForEach(status.open, id: \.self) { point in
                    Label {
                        Text(point)
                            .font(.subheadline.weight(.semibold))
                    } icon: {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .foregroundStyle(Design.caution)
                    }
                }
            } header: {
                Text(status.open.count == 1 ? "Offen: 1 Punkt" : "Offen: \(status.open.count) Punkte")
            }
        }
    }

    // MARK: Schritt Route

    private var searchField: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(.secondary)
            TextField("Flugplatz, Funkfeuer, Meldepunkt", text: $query)
                .focused($searching)
                .textInputAutocapitalization(.characters)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .onChange(of: query) { _, text in hits = model.search(text) }
            if !query.isEmpty {
                Button {
                    query = ""
                    hits = []
                } label: {
                    Image(systemName: "xmark.circle.fill")
                        .foregroundStyle(.secondary)
                        .frame(width: 44, height: 44)
                }
                .accessibilityLabel("Suche leeren")
            }
        }
        .padding(.leading, 14)
        .frame(minHeight: 52)
        .background(Design.surface, in: RoundedRectangle(cornerRadius: Design.corner))
        .overlay {
            RoundedRectangle(cornerRadius: Design.corner)
                .strokeBorder(Design.outline, lineWidth: 1)
        }
    }

    @ViewBuilder
    private var resultsSection: some View {
        Section {
            if hits.isEmpty {
                Text("Nichts gefunden.")
                    .foregroundStyle(.secondary)
            }
            ForEach(hits, id: \.key) { hit in
                // Direct-To gibt es nur in dem Bereich, der es vorsieht.
                let direct: (() -> Void)? = content.directTo ? {
                    if model.directTo(.record(key: hit.key)) { endSearch() }
                } : nil
                SearchRow(
                    hit: hit,
                    add: {
                        model.appendWaypoint(.record(key: hit.key))
                        endSearch()
                    },
                    info: { model.showAirport(hit.key) },
                    direct: direct
                )
            }
        } header: {
            Text("Treffer")
        } footer: {
            Text("Tippen hängt den Punkt an die Route an.")
        }
    }

    private func endSearch() {
        query = ""
        hits = []
        searching = false
    }

    // MARK: Schritt Flugzeug

    /// Das gewählte Flugzeug mit „Wechseln“ und „Ändern“ als Knöpfen, die
    /// man sieht; darunter seine Checklisten.
    private var aircraftSection: some View {
        Section {
            if let aircraft = route?.flight.aircraft {
                HStack(spacing: 12) {
                    Image(systemName: "airplane")
                        .font(.system(size: 22, weight: .semibold))
                        .frame(width: 30)
                    VStack(alignment: .leading, spacing: 2) {
                        Text(aircraft.title)
                            .font(.headline)
                        Text(aircraft.summary.isEmpty ? "Noch keine Zahlen eingetragen" : aircraft.summary)
                            .font(.subheadline)
                            .monospacedDigit()
                            .foregroundStyle(.secondary)
                    }
                }
                .frame(minHeight: 52)
                .accessibilityElement(children: .combine)
                .accessibilityLabel("Flugzeug: \(aircraft.title)")
                if !aircraft.gaps.isEmpty {
                    Text(aircraft.gaps.joined(separator: ". ") + ".")
                        .font(.footnote)
                        .foregroundStyle(.secondary)
                }
                HStack(spacing: 10) {
                    Button("Wechseln") {
                        searching = false
                        model.showsAircraft = true
                    }
                    Button("Ändern") {
                        searching = false
                        aircraftDraft = AircraftDraft(aircraft)
                    }
                    Spacer(minLength: 0)
                }
                .buttonStyle(.bordered)
                .font(.subheadline.weight(.semibold))
                Button {
                    model.showsChecklists = true
                } label: {
                    HStack(spacing: 12) {
                        Image(systemName: "checklist")
                            .font(.system(size: 20, weight: .semibold))
                            .frame(width: 30)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(Design.words.checklists)
                                .font(.headline)
                            Text(checklistSummary)
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                        Spacer(minLength: 0)
                        Image(systemName: "chevron.right")
                            .foregroundStyle(.tertiary)
                    }
                    .frame(minHeight: 48)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
            } else {
                Text("Noch kein Flugzeug gewählt. Ohne Flugzeug gibt es Route und Lufträume, aber kein Navlog.")
                    .foregroundStyle(.secondary)
                Button {
                    model.showsAircraft = true
                } label: {
                    Label("Flugzeug wählen", systemImage: "airplane")
                        .font(.headline)
                        .frame(minHeight: 44)
                }
                .buttonStyle(.bordered)
            }
        } header: {
            Text("Flugzeug")
        }
    }

    /// Wie viele Checklisten das gewählte Flugzeug hat und welche als
    /// nächste dran ist.
    private var checklistSummary: String {
        guard let board = model.checklists, !board.lists.isEmpty else {
            return "Noch keine angelegt"
        }
        let count = board.lists.count == 1 ? "1 Checkliste" : "\(board.lists.count) Checklisten"
        guard let next = board.lists.first(where: { $0.id == board.next }) else { return count }
        return "\(count) · als nächste: \(next.name)"
    }

    // MARK: Schritt Briefing

    /// Neben der Liste: der Flugplan und die NOTAMs zum Flug, und was
    /// „Flug starten“ tut.
    private var documentsSection: some View {
        Section {
            documentRow("Flugplan", symbol: "doc.text") { model.showsFlightPlan = true }
            documentRow("NOTAMs zum Flug", symbol: "exclamationmark.bubble") { model.showsNotams = true }
        } header: {
            Text("Zum Flug")
        } footer: {
            Text("„\(page?.primaryLabel ?? "")“ wechselt in den Bereich Flug mit Flugdaten, nächstem Wegpunkt und nächster Zone. Sobald das Flugzeug rollt, wechselt die App auch von selbst.")
        }
    }

    /// Eine Zeile, die ein Blatt öffnet.
    private func documentRow(_ title: String, symbol: String, action: @escaping () -> Void) -> some View {
        Button(action: action) {
            HStack(spacing: 12) {
                Image(systemName: symbol)
                    .font(.system(size: 20, weight: .semibold))
                    .frame(width: 30)
                Text(title)
                    .font(.headline)
                Spacer(minLength: 0)
                Image(systemName: "chevron.right")
                    .foregroundStyle(.tertiary)
            }
            .frame(minHeight: 48)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    /// Ein Tipp auf eine Zeile der Liste führt zur Sache: in den Schritt,
    /// in dem die Angabe gemacht wird, sonst zum Blatt oder auf die Karte.
    /// Welcher Schritt das ist, sagt der Kern.
    private func open(_ row: BriefingRowView) {
        if let step = row.step {
            model.setPlanStep(step)
            return
        }
        switch row.target {
        case .data: model.showsData = true
        case .airspace(let source, let recordId): model.focus(.airspace(source: source, recordId: recordId))
        case .notams: model.showsNotams = true
        case .flightPlan: model.showsFlightPlan = true
        case .weather:
            // METAR und TAF stehen im Blatt des Flugplatzes: Es öffnet sich
            // das zum Ziel, sonst das zum Start.
            let airports = (route?.waypoints ?? []).filter { $0.kind == "airport" }
            if let key = airports.last?.key {
                model.showAirport(key)
            } else {
                model.showsData = true
            }
        // Diese Ziele nennt der Kern mit ihrem Schritt.
        case .profile, .aircraft, .route, .altitude, .fuel, .loading, .departure: break
        }
    }

    // MARK: Unten

    /// Das Höhenprofil der Route, fest über dem unteren Rand. Ohne Route
    /// bleibt es schmal und sagt, was fehlt.
    private func profile(open: Bool) -> some View {
        ProfileBand(
            profile: model.profile,
            problem: "Mit Start und Ziel steht hier das Höhenprofil der Route.",
            expanded: open && model.profile != nil
        ) {
            profileOpen = !open
        }
        .clipShape(RoundedRectangle(cornerRadius: Design.corner))
        .overlay {
            RoundedRectangle(cornerRadius: Design.corner)
                .strokeBorder(Design.outline, lineWidth: 1)
        }
    }

    /// Unten: links Quelle und Stand der Daten, rechts „Weiter“, im letzten
    /// Schritt „Flug starten“.
    private var bottomRow: some View {
        HStack(alignment: .bottom, spacing: Design.gap) {
            SourceLine(sources: model.hud.sources) { model.openSources() }
            Spacer(minLength: 0)
            if let page {
                Button {
                    searching = false
                    if let next = page.nextStep {
                        model.setPlanStep(next)
                    } else {
                        model.setPhase(.fly)
                    }
                } label: {
                    HStack(spacing: 10) {
                        Text(page.primaryLabel)
                            .font(.system(size: 19, weight: .bold))
                        Image(systemName: page.nextStep == nil ? "airplane.departure" : "chevron.right")
                            .font(.system(size: 17, weight: .bold))
                    }
                    .padding(.horizontal, 24)
                    .frame(minWidth: 2 * Design.touch + Design.gap, minHeight: 56)
                    .foregroundStyle(Design.onSelected)
                    .background(Design.selected, in: RoundedRectangle(cornerRadius: Design.corner))
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel(page.nextStep == nil
                    ? page.primaryLabel
                    : "\(page.primaryLabel) zum nächsten Schritt")
            }
        }
    }
}

/// Das Ergebnis des Plans in einem Feld (UX-010): Strecke, Flugzeit,
/// Kraftstoff bei Landung, Reserve mit dem Urteil, Tageslicht, Briefing.
/// Was in jeder Zelle steht, sagt der Kern.
private struct ResultField: View {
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
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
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

/// Ein Reiter der Seite Planung: Nummer, Name und Stand des Schritts. Der
/// offene Schritt ist dunkel wie ein gewählter Knopf.
private struct StepTab: View {
    let status: PlanStepView
    let selected: Bool
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 8) {
                Text("\(status.number)")
                    .font(.system(size: 15, weight: .bold))
                    .monospacedDigit()
                    .frame(width: 26, height: 26)
                    .overlay {
                        Circle().strokeBorder(selected ? Design.onSelected.opacity(0.6) : Design.outline, lineWidth: 1.5)
                    }
                Text(status.label)
                    .font(.system(size: 18, weight: .bold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
                Spacer(minLength: 0)
                Image(systemName: status.complete ? "checkmark.circle.fill" : "exclamationmark.triangle.fill")
                    .font(.system(size: 19, weight: .bold))
                    .foregroundStyle(status.complete ? Color.green : Design.caution)
            }
            .padding(.horizontal, 14)
            .frame(maxWidth: .infinity, minHeight: 56)
            .foregroundStyle(selected ? Design.onSelected : Color.primary)
            .field(selected ? Design.selected : Design.surface)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        // Als ein Element mit dem Satz des Kerns: Sonst läse VoiceOver aus
        // dem Haken „ausgewählt“ heraus, auch beim Reiter, der nicht offen
        // ist.
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(status.spoken)
        .accessibilityAddTraits(selected ? [.isButton, .isSelected] : .isButton)
    }
}
