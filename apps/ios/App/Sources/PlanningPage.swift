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
///
/// Führt eine Lücke im Flugplan hierher (FPL-002), rollt die Seite zu der
/// Eingabe, hebt sie kurz hervor und bietet unten „Zurück zum Flugplan“
/// an. Welche Eingabe es ist und ob es den Weg zurück gibt, sagt der Kern.
///
/// Die Seite bleibt bestehen, solange der Bereich Planung offen ist, auch
/// unter der Karte, und jeder der vier Schritte behält seine Listen: So
/// steht jeder Schritt nach „Karte“ und „Plan“ und nach einem Wechsel des
/// Reiters an der Stelle, bis zu der gerollt wurde. Ob das Höhenprofil
/// aus- oder eingeklappt ist, hält der Kern.
struct PlanningPage: View {
    let model: AppModel
    @State private var query = ""
    @State private var hits: [PointView] = []
    @FocusState private var searching: Bool
    /// Die Zwischenlandung, die gerade eingetragen wird.
    @State private var stopDraft: StopDraft?
    /// Ob die Tastatur zu sehen ist: Dann gehört die Höhe dem Schritt.
    @State private var keyboardUp = false
    /// Die Eingabe, zu der eine Lücke im Flugplan geführt hat: Sie ist kurz
    /// hervorgehoben.
    @State private var arrived: EntryJump<PlanEntryKind>?
    /// Der Schritt, in dem sie steht: der, den der Kern dazu gewählt hat.
    @State private var arrivedStep: PlanStepKind?
    /// Zählt je Schritt hoch, wenn seine Spalten wieder oben beginnen
    /// sollen.
    @State private var tops: [PlanStepKind: Int] = [:]

    /// Ab dieser Breite stehen zwei Spalten nebeneinander.
    private static let wide: CGFloat = 1000

    /// Die Schritte in der Reihenfolge der Reiter.
    private static let steps: [PlanStepKind] = [.route, .aircraft, .navlog, .briefing]

    private var page: PlanPageView? { model.planPage }
    private var step: PlanStepKind { model.hud.planStep }
    /// Ob das Höhenprofil ausgeklappt ist, wie der Pilot es gewählt hat.
    /// Ohne Wahl richtet es sich nach dem Format: im Hochformat
    /// ausgeklappt, im Querformat schmal.
    private var profileOpen: Bool? { model.hud.planProfileOpen }
    private var route: RouteView? { model.route }
    private var content: PhaseContentView { model.hud.phase.content }

    private var sections: PlanSections {
        PlanSections(
            model: model,
            waypointButtons: true,
            blur: { searching = false },
            editStop: { stopDraft = $0 },
            openRow: { open($0) },
            showProfile: { model.setPlanProfile(true) }
        )
    }

    var body: some View {
        GeometryReader { area in
            let wide = area.size.width >= Self.wide
            VStack(spacing: Design.gap) {
                // Der Kopf liegt über dem Inhalt: Eine Meldung, die in
                // ihrem Platz keinen Raum hat, schwebt über ihn (UX-042).
                VStack(spacing: 0) {
                    header(wide: wide)
                    if !wide { messages(beside: false) }
                }
                .zIndex(1)
                if let page {
                    ResultField(cells: page.result, columns: wide ? page.result.count : 3)
                    tabs(page.steps)
                }
                // Alle vier Schritte bestehen nebeneinander, zu sehen ist
                // der offene: So behält jeder die Stelle, bis zu der
                // gerollt wurde. Ein anderer Flug beginnt oben.
                ScrollViewReader { proxy in
                    ZStack {
                        ForEach(Self.steps, id: \.self) { kind in
                            stepContent(kind, wide: wide)
                                .id("\(kind)-\(tops[kind, default: 0])")
                                .opacity(kind == step ? 1 : 0)
                                .allowsHitTesting(kind == step)
                                .accessibilityHidden(kind != step)
                        }
                    }
                    .id(route?.flight.id)
                    // Eine Lücke im Flugplan hat hierher geführt.
                    .onChange(of: model.planJump, initial: true) { _, jump in
                        arrive(jump, proxy)
                    }
                }
                if !keyboardUp {
                    profile(open: profileOpen ?? !wide)
                    bottomRow(wide: wide)
                }
            }
            .padding(Design.gap)
        }
        .background(Color(uiColor: .systemGroupedBackground).ignoresSafeArea())
        .animation(.easeOut(duration: 0.15), value: step)
        .animation(.easeOut(duration: 0.2), value: profileOpen)
        .onAppear { model.planPageAppeared() }
        .onChange(of: step) { _, new in
            // Die Suche gehört zum Schritt Route.
            query = ""
            hits = []
            searching = false
            // Die Eingabe, zu der eine Lücke geführt hat, gehört zu ihrem
            // Schritt: In einem anderen ist sie nicht mehr hervorgehoben.
            if arrived != nil, new != arrivedStep { arrived = nil }
            // Die Schreibmarke bleibt nicht in einem Feld, das nicht mehr
            // zu sehen ist: Sonst hielte die Tastatur die Knöpfe unten
            // verdeckt.
            if new != arrivedStep || arrived == nil {
                UIApplication.shared.sendAction(
                    #selector(UIResponder.resignFirstResponder), to: nil, from: nil, for: nil
                )
            }
        }
        // Unter der Karte nimmt die Seite keine Eingabe an.
        .onChange(of: model.showsPlanPage) { _, shown in
            if !shown { searching = false }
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
    }

    /// Zeigt die Eingabe, zu der eine Lücke im Flugplan geführt hat: Die
    /// Seite rollt hin und hebt sie kurz hervor. Den Schritt hat der Kern
    /// schon gewählt.
    private func arrive(_ jump: EntryJump<PlanEntryKind>?, _ proxy: ScrollViewProxy) {
        guard let jump else { return }
        model.planJump = nil
        endSearch()
        arrived = jump
        arrivedStep = step
        switch jump.entry {
        case .route, .aircraft, .navlog:
            // Diese Abschnitte stehen oben in ihrem Schritt: Seine Spalten
            // beginnen wieder oben.
            tops[step, default: 0] += 1
        case .departure, .fuelOnBoard:
            Task {
                // Erst wenn der Schritt zu sehen ist.
                try? await Task.sleep(for: .milliseconds(250))
                withAnimation(.easeOut(duration: 0.25)) {
                    proxy.scrollTo(jump.entry, anchor: .center)
                }
            }
        }
        Task {
            try? await Task.sleep(for: .seconds(3))
            if arrived == jump { arrived = nil }
        }
    }

    /// Die Tönung der Zeilen, zu denen eine Lücke geführt hat.
    private func tint(_ entry: PlanEntryKind) -> Color? {
        arrived?.entry == entry ? Design.selectedRow : nil
    }

    // MARK: Kopf

    /// Der Flug als Überschrift, klein darunter Datum, Abflugzeit und
    /// Flugzeug. Rechts bleibt der Platz der Knöpfe „Karte“ und „Menü“ frei.
    /// Bei genug Breite haben die Meldungen ihren Platz neben der
    /// Überschrift, sonst darunter.
    private func header(wide: Bool) -> some View {
        HStack(alignment: .top, spacing: Design.gap) {
            title
            if wide { messages(beside: true) }
        }
        .padding(.trailing, 2 * Design.touch + 2 * Design.gap)
    }

    /// Was die App meldet, steht auch auf der Seite: höchstens zwei Felder,
    /// der Rest hinter „weitere“. Ihr Platz steht fest, solange die Seite
    /// zu sehen ist: Sie liegt auch unter der Karte und unter anderen
    /// Seiten und legt ihn neu fest, wenn sie wieder erscheint.
    private func messages(beside: Bool) -> some View {
        PageMessageSlot(
            messages: model.hud.messages,
            beside: beside,
            visible: model.showsPlanPage && model.page == nil,
            ready: model.started
        ) { model.perform($0) }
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
    /// Stand in drei Stufen: Haken, leerer Kreis oder Warnzeichen; das
    /// Wort dazu spricht VoiceOver.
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
    private func stepContent(_ step: PlanStepKind, wide: Bool) -> some View {
        if wide {
            HStack(alignment: .top, spacing: Design.gap) {
                VStack(spacing: Design.gap) {
                    if step == .route, step == self.step { searchField }
                    column { left(step) }
                }
                column { right(step) }
            }
        } else {
            VStack(spacing: Design.gap) {
                if step == .route, step == self.step { searchField }
                column {
                    left(step)
                    right(step)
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
    private func left(_ step: PlanStepKind) -> some View {
        switch step {
        case .route:
            if !query.trimmingCharacters(in: .whitespaces).isEmpty {
                resultsSection
            } else {
                openSection(step)
                sections.routeSection
                    .listRowBackground(tint(.route))
                inputs([.altitude, .departure], step)
            }
        case .aircraft:
            openSection(step)
            aircraftSection
                .listRowBackground(tint(.aircraft))
            inputs([.fuel], step)
            sections.fuelSection
        case .navlog:
            openSection(step)
                .listRowBackground(arrived?.entry == .navlog ? Design.selectedRow : nil)
            sections.navlogSection
                .listRowBackground(tint(.navlog))
            inputs([.wind], step)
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
    private func right(_ step: PlanStepKind) -> some View {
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
    private func inputs(_ parts: Set<FlightInputsSection.Part>, _ step: PlanStepKind) -> some View {
        if content.planningInputs, let flight = route?.flight {
            FlightInputsSection(model: model, flight: flight, parts: parts, jump: arrived)
                // Ein anderer Flug bringt andere Angaben mit.
                .id("\(flight.id)-\(step)")
        }
    }

    /// Was in diesem Schritt offen ist, wie der Kern es nennt (UX-011):
    /// zuerst die Probleme mit dem Warnzeichen, dann ruhig, was fehlt oder
    /// durchzusehen ist. Im Schritt Briefing sagt es die Liste selbst.
    @ViewBuilder
    private func openSection(_ step: PlanStepKind) -> some View {
        if let status = page?.steps.first(where: { $0.step == step }), !status.open.isEmpty {
            Section {
                ForEach(status.open, id: \.text) { point in
                    Label {
                        Text(point.text)
                            .font(.subheadline.weight(.semibold))
                    } icon: {
                        Image(systemName: (point.problem ? StepStateKind.problem : .open).symbol)
                            .foregroundStyle(point.problem ? Design.warning : Color.secondary)
                    }
                    .accessibilityElement(children: .ignore)
                    .accessibilityLabel(point.problem ? "Problem: \(point.text)" : point.text)
                }
            } header: {
                // Der Kern nennt den Stand: „1 Problem, 2 Punkte offen“.
                Text(status.summary)
            }
        }
    }

    // MARK: Schritt Route

    /// Das Suchfeld über der Route. Es steht nur da, solange der Schritt
    /// Route offen ist: Ein Feld, das man nicht sieht, soll auch VoiceOver
    /// nicht finden.
    private var searchField: some View {
        HStack(spacing: 8) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(.secondary)
                .accessibilityHidden(true)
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
                    WordButton("Wechseln", spoken: "Flugzeug wechseln") {
                        searching = false
                        model.open(.aircraft)
                    }
                    WordButton("Ändern", spoken: "Flugzeug ändern") {
                        searching = false
                        model.openPage(.aircraftEdit(aircraft: aircraft.id))
                    }
                    Spacer(minLength: 0)
                }
                Button {
                    model.openSheet(.checklists)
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
                HStack {
                    WordButton("Flugzeug wählen", symbol: "airplane") { model.open(.aircraft) }
                    Spacer(minLength: 0)
                }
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
            documentRow("Flugplan", symbol: "doc.text") { model.openPage(.flightPlan) }
            documentRow("NOTAM zum Flug", symbol: "exclamationmark.bubble") { model.openPage(.notams) }
        } header: {
            Text("Zum Flug")
        } footer: {
            Text("„\(page?.primaryLabel ?? "")“ wechselt in den Bereich Flug mit Flugdaten, nächstem Wegpunkt und nächster Zone. Sobald das Flugzeug rollt, wechselt die App auch von selbst.\(simulationHint)")
        }
    }

    /// Was „Simulieren“ tut, solange der Kern den Knopf anbietet.
    private var simulationHint: String {
        guard let simulate = page?.simulateLabel else { return "" }
        return " „\(simulate)“ fliegt den geplanten Flug zur Probe ab, ohne Route zwei Platzrunden in Schönhagen: Die Position ist dann nicht echt, ein gelber Rahmen um den Bildschirm zeigt das, und der Flug steht als Simulation im Logbuch."
    }

    /// Eine Zeile, die eine Seite öffnet.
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
        case .data: model.openPage(.settings(section: .data))
        case .airspace(let source, let recordId): model.focus(.airspace(source: source, recordId: recordId))
        case .notams: model.openPage(.notams)
        case .flightPlan: model.openPage(.flightPlan)
        case .weather:
            // METAR und TAF stehen im Blatt des Flugplatzes: Es öffnet sich
            // das zum Ziel, sonst das zum Start.
            let airports = (route?.waypoints ?? []).filter { $0.kind == "airport" }
            if let key = airports.last?.key {
                model.showAirport(key)
            } else {
                model.openPage(.settings(section: .weather))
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
            model.setPlanProfile(!open)
        }
        .clipShape(RoundedRectangle(cornerRadius: Design.corner))
        .overlay {
            RoundedRectangle(cornerRadius: Design.corner)
                .strokeBorder(Design.outline, lineWidth: 1)
        }
    }

    /// Unten: links Quelle und Stand der Daten, rechts „Weiter“, im letzten
    /// Schritt „Flug starten“.
    @ViewBuilder
    private func bottomRow(wide: Bool) -> some View {
        // Im Hochformat sind drei Knöpfe und die Zeile der Quellen zu viel
        // für eine Reihe: Dann steht die Zeile über den Knöpfen.
        if !wide, let page, page.backTo != nil, page.simulateLabel != nil {
            VStack(alignment: .leading, spacing: Design.gap) {
                SourceLine(sources: model.hud.sources) { model.openSources() }
                HStack(alignment: .bottom, spacing: Design.gap) {
                    Spacer(minLength: 0)
                    actions(page)
                }
            }
        } else {
            HStack(alignment: .bottom, spacing: Design.gap) {
                SourceLine(sources: model.hud.sources) { model.openSources() }
                Spacer(minLength: 0)
                if let page {
                    actions(page)
                }
            }
        }
    }

    /// Die Knöpfe unten rechts: grau, was neben der Hauptaktion steht,
    /// schwarz die Hauptaktion des Schritts.
    @ViewBuilder
    private func actions(_ page: PlanPageView) -> some View {
                // Grau neben der Hauptaktion, in jedem Schritt an derselben
                // Stelle: der Weg zurück auf die Seite, von der eine
                // fehlende Angabe hierher geführt hat (FPL-002). Ob der
                // Knopf dasteht und wie er heißt, sagt der Kern.
                if let back = page.backTo {
                    Button {
                        searching = false
                        model.openPage(back.page)
                    } label: {
                        SecondaryLabel(label: back.label, symbol: "chevron.left")
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(back.label)
                }
                // Im Briefing, grau neben der Hauptaktion: der geplante
                // Flug zur Probe (UX-040). Ob der Knopf dasteht und wie er
                // heißt, sagt der Kern.
                if let simulate = page.simulateLabel {
                    Button {
                        searching = false
                        model.startSimulation()
                    } label: {
                        SecondaryLabel(label: simulate)
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(simulate)
                    .accessibilityHint("Fliegt den geplanten Flug zur Probe ab. Die Position ist dabei nicht echt")
                }
                Button {
                    searching = false
                    if let next = page.nextStep {
                        model.setPlanStep(next)
                    } else {
                        model.setPhase(.fly)
                    }
                } label: {
                    PrimaryLabel(
                        label: page.primaryLabel,
                        symbol: page.nextStep == nil ? "airplane.departure" : "chevron.right"
                    )
                }
                .buttonStyle(.plain)
                .accessibilityLabel(page.nextStep == nil
                    ? page.primaryLabel
                    : "\(page.primaryLabel) zum nächsten Schritt")
    }
}

/// Ein grauer Knopf neben der Hauptaktion unten rechts, so hoch wie sie:
/// „Simulieren“, „Zurück zum Flugplan“.
private struct SecondaryLabel: View {
    let label: String
    var symbol: String?

    var body: some View {
        HStack(spacing: 8) {
            if let symbol {
                Image(systemName: symbol)
                    .font(.system(size: 17, weight: .bold))
                    .accessibilityHidden(true)
            }
            Text(label)
                .font(.system(size: 19, weight: .bold))
                .lineLimit(1)
                .minimumScaleFactor(0.8)
        }
        .padding(.horizontal, 20)
        .frame(minHeight: 56)
        .foregroundStyle(Color.primary)
        .background(Color(uiColor: .tertiarySystemFill), in: RoundedRectangle(cornerRadius: Design.corner))
        .contentShape(Rectangle())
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
                Image(systemName: status.state.symbol)
                    .font(.system(size: 19, weight: .bold))
                    .foregroundStyle(mark)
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

    /// Die Farbe des Zeichens: Grün für den Haken, die Warnfarbe nur für
    /// ein Problem. „Offen“ ist ruhig.
    private var mark: Color {
        switch status.state {
        case .complete: .green
        case .open: selected ? Design.onSelected.opacity(0.7) : Color.secondary
        case .problem: Design.warning
        }
    }
}

extension StepStateKind {
    /// Ein Zeichen je Stufe (UX-011): Haken, leerer Kreis, Warnzeichen. An
    /// der Farbe allein soll es niemand ablesen müssen.
    var symbol: String {
        switch self {
        case .complete: "checkmark.circle.fill"
        case .open: "circle"
        case .problem: "exclamationmark.triangle.fill"
        }
    }
}
