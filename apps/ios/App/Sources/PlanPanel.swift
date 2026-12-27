import OFDCore
import SwiftUI

/// Die Spalte neben der Karte: Flugzeug und Flug wählen, suchen, die Route
/// zusammenstellen, die Angaben zum Flug, das Navlog, Kraftstoff, Masse und
/// Schwerpunkt, Tageslicht, die Frequenzen in Flugreihenfolge, die Lufträume
/// entlang der Route und die Liste „Briefing“. Jede Eingabe geht als Command an
/// den Kern; hier wird nichts gerechnet.
///
/// Jede Zeile, die einen Ort hat, zeigt ihn auf der Karte, wenn man sie
/// antippt (PLN-009).
///
/// Im Bereich Planung mit allen Eingaben, im Bereich Flug dieselbe Spalte
/// nur zum Lesen: Was der Bereich zulässt, sagt der Kern (PHASE-006).
struct PlanPanel: View {
    let model: AppModel
    @State private var query = ""
    @State private var hits: [PointView] = []
    @FocusState private var searching: Bool
    /// Die Zwischenlandung, die gerade eingetragen wird.
    @State private var stopDraft: StopDraft?

    private var route: RouteView? { model.route }
    private var waypoints: [RouteWaypointView] { route?.waypoints ?? [] }
    private var content: PhaseContentView { model.hud.phase.content }
    /// Ob die Route hier bearbeitet werden darf.
    private var editing: Bool { content.routeEditing }

    var body: some View {
        VStack(spacing: 0) {
            header
            if editing { searchField }
            List {
                if editing, !query.trimmingCharacters(in: .whitespaces).isEmpty {
                    resultsSection
                } else {
                    noticesSection
                    flightTimesSection
                    if content.planningInputs { flightSection }
                    routeSection
                    if content.planningInputs, let flight = route?.flight {
                        FlightInputsSection(model: model, flight: flight)
                            // Ein anderer Flug bringt andere Angaben mit.
                            .id(flight.id)
                    }
                    navlogSection
                    stagesSection
                    fuelSection
                    loadingSection
                    daylightSection
                    terrainSection
                    frequencySection
                    airspaceSections
                    if editing {
                        briefingSection
                        startSection
                    }
                    footerSection
                }
            }
            .listStyle(.insetGrouped)
            .scrollDismissesKeyboard(.immediately)
        }
        .background(Color(uiColor: .systemGroupedBackground))
        .clipShape(RoundedRectangle(cornerRadius: 18))
        .shadow(radius: 8, y: 2)
        .sheet(item: $stopDraft) { draft in
            StopEditor(model: model, draft: draft)
        }
    }

    private var header: some View {
        HStack {
            Text(editing ? Design.words.phasePlan : Design.words.navlog)
                .font(.title2.weight(.bold))
            Spacer()
            Button {
                searching = false
                model.showsPlan = false
            } label: {
                Image(systemName: "xmark")
                    .font(.system(size: 20, weight: .semibold))
                    .frame(width: 52, height: 52)
            }
            .accessibilityLabel("Spalte schließen")
        }
        .padding(.leading, 20)
        .padding(.trailing, 6)
        .padding(.top, 6)
    }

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
        .padding(.leading, 12)
        .frame(minHeight: 48)
        .background(Color(uiColor: .secondarySystemGroupedBackground), in: RoundedRectangle(cornerRadius: 12))
        .padding(.horizontal, 16)
        .padding(.bottom, 8)
    }

    // MARK: Suche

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
                    if model.directTo(.record(key: hit.key)) {
                        query = ""
                        hits = []
                        searching = false
                    }
                } : nil
                SearchRow(
                    hit: hit,
                    add: {
                        model.appendWaypoint(.record(key: hit.key))
                        query = ""
                        hits = []
                        searching = false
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

    // MARK: Route

    @ViewBuilder
    private var noticesSection: some View {
        if let notices = route?.notices, !notices.isEmpty {
            Section {
                ForEach(notices, id: \.self) { notice in
                    Label(notice, systemImage: "exclamationmark.triangle.fill")
                        .font(.subheadline.weight(.semibold))
                        .foregroundStyle(.primary)
                        .listRowBackground(Design.caution.opacity(0.35))
                }
            }
        }
    }

    /// Oben in „Planen“: das Flugzeug und der Flug. Ein Tipp öffnet die
    /// Liste, ein zweiter wählt.
    private var flightSection: some View {
        Section {
            Button {
                searching = false
                model.showsAircraft = true
            } label: {
                HStack(spacing: 12) {
                    Image(systemName: "airplane")
                        .font(.system(size: 22, weight: .semibold))
                        .frame(width: 30)
                    VStack(alignment: .leading, spacing: 2) {
                        if let aircraft = route?.flight.aircraft {
                            Text(aircraft.title)
                                .font(.headline)
                            Text(aircraft.summary.isEmpty ? "Noch keine Zahlen eingetragen" : aircraft.summary)
                                .font(.subheadline)
                                .monospacedDigit()
                                .foregroundStyle(.secondary)
                        } else {
                            Text("Flugzeug wählen")
                                .font(.headline)
                            Text("Ohne Flugzeug gibt es Route und Lufträume, aber kein Navlog.")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                    }
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.right")
                        .foregroundStyle(.tertiary)
                }
                .frame(minHeight: 52)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("Flugzeug: \(route?.flight.aircraft?.title ?? "keines gewählt")")
            if let gap = route?.flight.aircraft?.gaps, !gap.isEmpty {
                Text(gap.joined(separator: ". ") + ".")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            }
            if route?.flight.aircraft != nil {
                Button {
                    searching = false
                    model.showsChecklists = true
                } label: {
                    HStack(spacing: 12) {
                        Image(systemName: "checklist")
                            .font(.system(size: 20, weight: .semibold))
                            .frame(width: 30)
                        VStack(alignment: .leading, spacing: 2) {
                            Text("Checklisten")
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
            }
            Button {
                searching = false
                model.refreshFlights()
                model.showsFlights = true
            } label: {
                HStack(spacing: 12) {
                    Image(systemName: "list.bullet.rectangle")
                        .font(.system(size: 20, weight: .semibold))
                        .frame(width: 30)
                    Text("Flüge")
                        .font(.headline)
                    Spacer(minLength: 0)
                    Image(systemName: "chevron.right")
                        .foregroundStyle(.tertiary)
                }
                .frame(minHeight: 48)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            menuRow("Flugplan", symbol: "doc.text") {
                model.showsFlightPlan = true
            }
            menuRow("Logbuch", symbol: "book.closed") {
                model.refreshLogbook()
                model.showsLogbook = true
            }
        } header: {
            Text("Flugzeug und Flug")
        }
    }

    /// Eine Zeile, die ein Blatt öffnet.
    private func menuRow(_ title: String, symbol: String, action: @escaping () -> Void) -> some View {
        Button {
            searching = false
            action()
        } label: {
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

    private var routeSection: some View {
        Section {
            if waypoints.isEmpty {
                Text(editing
                    ? "Noch keine Route. Oben suchen, oder auf die Karte tippen und „Zur Route“ wählen."
                    : "Keine Route geplant. Direct-To und die nächsten Flugplätze gibt es unten rechts.")
                    .foregroundStyle(.secondary)
            }
            ForEach(Array(waypoints.enumerated()), id: \.offset) { index, waypoint in
                WaypointRow(
                    number: index + 1,
                    waypoint: waypoint,
                    isTarget: route?.target.map(Int.init) == index,
                    show: { model.focus(.waypoint(index: UInt32(index))) },
                    // Eine Zwischenlandung gibt es nur an einem Flugplatz
                    // mitten in der Route, und nur beim Planen (FLT-006).
                    stop: editing && waypoint.canStop ? {
                        searching = false
                        stopDraft = StopDraft(index: index, waypoint: waypoint)
                    } : nil
                ) {
                    if let key = waypoint.key, waypoint.kind == "airport" { model.showAirport(key) }
                }
            }
            // Im Flug bleibt die Route, wie sie geplant ist.
            .onMove(perform: editing ? { source, destination in
                guard let from = source.first else { return }
                // SwiftUI nennt die Stelle vor dem Herausnehmen.
                model.moveWaypoint(from: from, to: destination > from ? destination - 1 : destination)
            } : nil)
            .onDelete(perform: editing ? { offsets in
                if let index = offsets.first { model.removeWaypoint(at: index) }
            } : nil)
            if waypoints.count > 1 {
                HStack(spacing: 10) {
                    Button("Zeigen") { model.showRouteOnMap() }
                    if editing {
                        Button("Umkehren") { model.reverseRoute() }
                        Spacer(minLength: 0)
                        Button("Leeren", role: .destructive) { model.clearRoute() }
                    }
                }
                .buttonStyle(.bordered)
                .lineLimit(1)
                .font(.subheadline.weight(.semibold))
            } else if waypoints.count == 1, editing {
                Button(role: .destructive) { model.clearRoute() } label: {
                    Label("Leeren", systemImage: "trash")
                }
                .buttonStyle(.bordered)
            }
        } header: {
            HStack {
                Text(route?.directTo == true ? "Direct-To" : "Route")
                Spacer()
                if let route, !route.legs.isEmpty {
                    Text(Format.nauticalMiles(route.totalDistanceNm))
                        .monospacedDigit()
                }
            }
        } footer: {
            if waypoints.count > 1, editing {
                Text("Tippen zeigt den Wegpunkt auf der Karte. Reihenfolge: Zeile halten und ziehen. Entfernen: nach links wischen. Auf der Karte: Wegpunkt oder Linie lange drücken und ziehen, um die Route zu verlegen.")
            }
        }
    }

    // MARK: Navlog

    @ViewBuilder
    private var navlogSection: some View {
        if let route, !route.legs.isEmpty {
            Section {
                if let problem = route.navlogProblem {
                    Label(problem, systemImage: "wind")
                        .font(.subheadline.weight(.semibold))
                        .listRowBackground(Design.caution.opacity(0.35))
                }
                ForEach(Array(route.legs.enumerated()), id: \.offset) { index, leg in
                    Button {
                        model.focus(.leg(index: UInt32(index)))
                    } label: {
                        LegRow(leg: leg, speedUnit: route.flight.speedUnitLabel)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
                if let totals = route.navlog {
                    NavlogTotals(route: route, totals: totals)
                }
                if route.navlog != nil, let wind = route.windText {
                    WindBasisRow(basis: route.windBasis, text: wind, status: model.windsStatus())
                }
            } header: {
                Text(route.navlog == nil ? "Legs" : "Navlog")
            } footer: {
                if route.navlog != nil {
                    Text("mwK: missweisender Kurs in der Mitte des Legs. mwSK: missweisender Steuerkurs, ohne Deviation. Steht rw davor, ließ sich die Missweisung nicht bestimmen, und die Angabe ist rechtweisend. Der Wind steht je Leg rechtweisend da. \(route.navlog?.basis ?? "")")
                } else if route.navlogProblem == nil {
                    Text("\(route.flight.navlogGap ?? "Kein Navlog"). Mit einem Flugzeug und seiner Reisegeschwindigkeit rechnet der Kern das Navlog: Steuerkurs, Zeit und Kraftstoff je Leg.")
                }
            }
        }
    }

    // MARK: Zeiten des laufenden Flugs

    /// Im Flug: das QNH, mit dem gerechnet wird, und Flugzeit und Blockzeit
    /// des laufenden Flugs. Sie standen früher im Feld über der Karte. Das
    /// QNH steht hier auch dann, wenn das Feld Flugdaten ausgeblendet ist.
    @ViewBuilder
    private var flightTimesSection: some View {
        if !editing, content.guidance {
            let flight = model.hud.phase.flight
            Section {
                if let qnh = model.hud.qnhLine {
                    QnhRow(line: qnh) { model.asksQnh = true }
                }
                if let flight {
                    if flight.takeoff != nil || flight.airborne {
                        LabeledContent("Flugzeit") {
                            Text("\(flight.flightTime) h")
                                .monospacedDigit()
                                .fontWeight(.semibold)
                        }
                    }
                    LabeledContent("Blockzeit") {
                        Text("\(flight.blockTime) h")
                            .monospacedDigit()
                    }
                    if let offBlock = flight.offBlock {
                        LabeledContent("Losrollen") {
                            Text(offBlock).monospacedDigit()
                        }
                    }
                    if let takeoff = flight.takeoff {
                        LabeledContent("Abheben") {
                            Text(takeoff).monospacedDigit()
                        }
                    }
                }
            } header: {
                Text("Laufender Flug")
            } footer: {
                Text(flight == nil
                    ? "Mit dem QNH vergleicht die App Grenzen, die als Flugfläche angegeben sind: in Warnungen, nächster Zone und Höhenprofil."
                    : "Mit dem QNH vergleicht die App Grenzen, die als Flugfläche angegeben sind. Die Zeiten sind aus den Positionen des Empfängers gerechnet, nicht gemessen; für das Bordbuch zählt die Uhr im Cockpit.")
            }
        }
    }

    // MARK: Etappen

    /// Die Etappen eines Flugs mit Zwischenlandung (FLT-006): je Etappe
    /// Strecke, Zeiten und das Urteil zum Kraftstoff.
    @ViewBuilder
    private var stagesSection: some View {
        if let route, route.stages.count > 1 {
            Section {
                ForEach(Array(route.stages.enumerated()), id: \.offset) { index, stage in
                    StageRow(number: index + 1, stage: stage)
                }
                if let duration = route.durationS {
                    LabeledContent("Ganzer Flug mit der Zeit am Boden") {
                        Text("\(Format.hoursMinutes(duration)) h")
                            .monospacedDigit()
                            .fontWeight(.semibold)
                    }
                }
            } header: {
                Text("Etappen")
            } footer: {
                Text("Jede Etappe ist ein eigener Flug: mit eigener Reserve bei der Landung und, wo einer nötig ist, mit eigenem Flugplan. Zeiten in Ortszeit, in Klammern UTC.")
            }
        }
    }

    // MARK: Kraftstoff und Tageslicht

    /// Das Urteil zum Kraftstoff (FUEL-001), im Flug dazu die Uhrzeiten
    /// (FUEL-002). Gerechnet, nicht gemessen, und so steht es da.
    @ViewBuilder
    private var fuelSection: some View {
        if let route, !route.legs.isEmpty, let fuel = route.fuel {
            Section {
                Label {
                    Text(fuel.headline)
                        .font(.headline)
                } icon: {
                    Image(systemName: fuel.verdict.symbol)
                        .foregroundStyle(fuel.verdict.color)
                }
                .listRowBackground(fuel.verdict.background)
                if let onBoard = fuel.onBoardL {
                    LabeledContent(fuel.assumedFull ? "An Bord (voller Tank angenommen)" : "An Bord") {
                        Text("\(Format.decimal(onBoard, 0)) l")
                            .monospacedDigit()
                    }
                }
                if let taxi = fuel.taxiL {
                    LabeledContent("Davon fürs Rollen") {
                        Text("\(Format.decimal(taxi, 1)) l")
                            .monospacedDigit()
                    }
                }
                if let rest = fuel.atLandingL, let time = fuel.timeAtLandingS {
                    LabeledContent("Rest bei der Landung") {
                        // Abgerundet: lieber eine Minute zu wenig als eine
                        // zu viel.
                        Text("\(Format.decimal(rest.rounded(.down), 0)) l · \(Format.hoursMinutes((time / 60).rounded(.down) * 60)) h")
                            .monospacedDigit()
                            .fontWeight(.semibold)
                    }
                }
                if let inFlight = model.hud.fuel {
                    LabeledContent("Reserve erreicht um") {
                        Text(inFlight.reserveAt)
                            .monospacedDigit()
                            .fontWeight(.semibold)
                    }
                    LabeledContent("Kraftstoff aufgebraucht um") {
                        Text(inFlight.dryAt)
                            .monospacedDigit()
                            .fontWeight(.semibold)
                    }
                }
            } header: {
                Text("Kraftstoff")
            } footer: {
                Text(model.hud.fuel == nil
                    ? "Gerechnet aus dem Navlog, nicht gemessen. \(route.navlog?.basis ?? "")"
                    : "Uhrzeiten in Ortszeit, gerechnet ab dem Abheben mit dem Verbrauch im Reiseflug und der angegebenen Menge an Bord. Nicht gemessen: Es zählt die Tankuhr.")
            }
        }
    }

    /// Ankunft und Tageslicht am Ziel (PLN-007), wenn eine Abflugzeit
    /// angegeben ist.
    @ViewBuilder
    private var daylightSection: some View {
        if let route, let daylight = route.daylight {
            Section {
                ForEach(daylight.notices, id: \.self) { notice in
                    Label(notice, systemImage: "moon.fill")
                        .font(.subheadline.weight(.semibold))
                        .listRowBackground(Design.caution.opacity(0.35))
                }
                LabeledContent("Ankunft") {
                    Text("\(Format.clock(daylight.arrivalUnixS)) (\(Format.utcClock(daylight.arrivalUnixS)))")
                        .monospacedDigit()
                        .fontWeight(.semibold)
                }
                if let sunset = daylight.sunsetUnixS {
                    LabeledContent("Sonnenuntergang am Ziel") {
                        Text("\(Format.clock(sunset)) (\(Format.utcClock(sunset)))")
                            .monospacedDigit()
                    }
                }
                if let dusk = daylight.civilDuskUnixS {
                    LabeledContent("Ende der Dämmerung") {
                        Text("\(Format.clock(dusk)) (\(Format.utcClock(dusk)))")
                            .monospacedDigit()
                    }
                }
            } header: {
                Text("Tageslicht")
            } footer: {
                Text("Ankunft ist Abflugzeit plus Flugzeit des Navlogs, \((route.navlog?.vertical.isEmpty ?? true) ? "ohne Rollen, Steig- und Sinkflug" : "mit Steig- und Sinkflug, ohne Rollen")\(route.stages.count > 1 ? ", mit der Zeit am Boden bei jeder Zwischenlandung" : ""). Sonnenuntergang und Ende der bürgerlichen Dämmerung sind für den Zielplatz gerechnet, ohne Berge am Horizont.")
            }
        }
    }

    /// Masse und Schwerpunkt (WB-003): beim Planen mit der Beladung zum
    /// Eintragen, im Flug nur das Ergebnis, und nur wenn das Flugzeug ein
    /// Beladeblatt hat.
    @ViewBuilder
    private var loadingSection: some View {
        if let loading = model.loading, let flight = route?.flight, let aircraft = flight.aircraft,
           loading.hasSheet || content.planningInputs {
            LoadingSection(model: model, loading: loading, editing: content.planningInputs)
                // Ein anderer Flug oder ein geändertes Beladeblatt bringt
                // andere Stationen und Angaben mit.
                .id("\(flight.id)-\(aircraft.id)-\(aircraft.modifiedUnixS)")
        }
    }

    // MARK: Frequenzen

    /// Die Frequenzen in Flugreihenfolge (PLN-008): Startplatz,
    /// FIS-Sektoren, Lufträume mit Kontakt, Zielplatz.
    @ViewBuilder
    private var frequencySection: some View {
        if let route, !route.frequencies.isEmpty {
            Section {
                ForEach(Array(route.frequencies.enumerated()), id: \.offset) { index, entry in
                    Button {
                        model.focus(.frequency(index: UInt32(index)))
                    } label: {
                        FrequencyRow(entry: entry)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            } header: {
                Text("Frequenzen in Flugreihenfolge")
            } footer: {
                Text("Tippen zeigt den Ort auf der Karte. Strecken in NM ab dem ersten Wegpunkt. Bei Kontrollzonen stammt die Frequenz meist vom Flugplatz darin. Gegen das Luftfahrthandbuch sind die Frequenzen nicht geprüft.")
            }
        }
    }

    // MARK: Briefing

    /// Die Liste „Briefing“ (BRF-001): was der Kern geprüft hat und
    /// was er nicht prüfen kann. Ein Gesamturteil gibt es nicht.
    @ViewBuilder
    private var briefingSection: some View {
        if !model.briefing.isEmpty {
            Section {
                ForEach(Array(model.briefing.enumerated()), id: \.offset) { _, row in
                    Button {
                        open(row.target)
                    } label: {
                        BriefingRow(row: row)
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                }
            } header: {
                Text("Briefing")
            } footer: {
                Text("Die Liste sagt, was die App geprüft hat, und nennt kein Gesamturteil. Das Wetter ordnet sie nur nach Flugkategorie ein; das ersetzt keine Flugwetterberatung. NOTAMs wählt sie nur aus einem geladenen NOTAM-Paket aus; das ersetzt keine Flugberatung. Masse und Schwerpunkt rechnet sie aus dem Beladeblatt, das du angelegt hast; maßgeblich bleibt das Flughandbuch.")
            }
        }
    }

    /// Ein Tipp auf eine Zeile der Liste führt an die Stelle, um die es
    /// geht.
    private func open(_ target: BriefingTargetView) {
        switch target {
        case .data: model.showsData = true
        case .profile: model.showProfile()
        case .airspace(let source, let recordId): model.focus(.airspace(source: source, recordId: recordId))
        case .aircraft: model.showsAircraft = true
        case .route: model.showRouteOnMap()
        case .notams: model.showsNotams = true
        case .flightPlan: model.showsFlightPlan = true
        case .weather:
            // METAR und TAF stehen im Blatt des Flugplatzes: Es öffnet sich
            // das zum Ziel, sonst das zum Start.
            let airports = (model.route?.waypoints ?? []).filter { $0.kind == "airport" }
            if let key = airports.last?.key {
                model.showAirport(key)
            } else {
                model.showsData = true
            }
        // Flughöhe, Kraftstoff, Beladung und Abflugzeit stehen weiter oben
        // in dieser Spalte.
        case .altitude, .fuel, .loading, .departure: break
        }
    }

    // MARK: Gelände

    /// Was der Kern über das Gelände entlang der Route sagt (PRF-003).
    @ViewBuilder
    private var terrainSection: some View {
        if let route, !route.legs.isEmpty, let terrain = route.terrain {
            Section {
                if let highest = terrain.highestFt, let at = terrain.highestAtNm {
                    LabeledContent("Höchstes Gelände") {
                        Text("\(feet(highest)) bei \(Format.nauticalMiles(at))")
                            .monospacedDigit()
                    }
                } else {
                    Text("Die Geländedatei deckt die Route nicht ab.")
                        .foregroundStyle(.secondary)
                }
                if let clearance = terrain.clearanceFt, let at = terrain.clearanceAtNm {
                    LabeledContent("Geringster Abstand") {
                        Text("\(feet(clearance)) bei \(Format.nauticalMiles(at))")
                            .monospacedDigit()
                            .fontWeight(.semibold)
                    }
                    .listRowBackground(terrain.belowMinimum ? Color.red.opacity(0.3) : nil)
                    if terrain.belowMinimum {
                        Label("Die geplante Flughöhe liegt weniger als 500 ft über dem Gelände.", systemImage: "exclamationmark.triangle.fill")
                            .font(.subheadline.weight(.semibold))
                            .listRowBackground(Color.red.opacity(0.3))
                    }
                }
                if terrain.withoutDataNm > 0.05 {
                    Text("Ohne Geländedaten: \(Format.nauticalMiles(terrain.withoutDataNm)) der Route.")
                        .font(.subheadline)
                }
                Button {
                    model.showProfile()
                } label: {
                    Label("Höhenprofil ausklappen", systemImage: "chart.xyaxis.line")
                }
            } header: {
                Text("Gelände")
            } footer: {
                Text("Höchstes Gelände in einem Streifen von 500 m links und rechts der Route, mit einem Zuschlag für zu niedrige Gipfel im Höhenmodell. Hindernisse sind nicht berücksichtigt. \(terrain.source).")
            }
        }
    }

    private func feet(_ value: Double) -> String {
        "\(Int((value / 10).rounded() * 10)) ft"
    }

    // MARK: Lufträume

    @ViewBuilder
    private var airspaceSections: some View {
        if let route, !route.legs.isEmpty {
            let local = route.airspaces.filter { !$0.wideArea }
            let wide = route.airspaces.filter(\.wideArea)
            if route.cruiseFt == nil {
                Section {
                    if local.isEmpty {
                        Text("Die Route kreuzt keinen Luftraum aus den Daten.")
                            .foregroundStyle(.secondary)
                    }
                    ForEach(Array(local.enumerated()), id: \.offset) { _, airspace in
                        airspaceRow(airspace)
                    }
                } header: {
                    Text("Lufträume entlang der Route (\(local.count))")
                } footer: {
                    Text("Tippen lässt den Luftraum auf der Karte aufleuchten. Aufgeführt ist jeder Luftraum, dessen seitliche Grenze die Route kreuzt, unabhängig von der Flughöhe. Mit einer geplanten Flughöhe ordnet der Kern sie danach, ob der Flug sie berührt. Strecken in NM ab dem ersten Wegpunkt.")
                }
            } else {
                // Mit geplanter Flughöhe (PLN-005): zuerst, was der Flug
                // berührt oder berühren kann.
                altitudeGroup("In Reiseflughöhe durchflogen", local, [.cruise], empty: "Kein Luftraum in der geplanten Flughöhe.")
                altitudeGroup("Im Steig- oder Sinkflug möglich", local, [.climbOrDescent], empty: nil)
                altitudeGroup("Nicht sicher zu sagen", local, [.uncertain], empty: nil)
                altitudeGroup("Darüber oder darunter, nicht berührt", local, [.below, .above], empty: nil, footer: "\(route.climbAssumption) Ohne QNH gelten Grenzen als Flugfläche für jedes QNH von 950 bis 1050 hPa. Strecken in NM ab dem ersten Wegpunkt.")
            }
            if !wide.isEmpty {
                Section("Großräumig (\(wide.count))") {
                    ForEach(Array(wide.enumerated()), id: \.offset) { _, airspace in
                        airspaceRow(airspace, showsAltitude: false)
                    }
                }
            }
        }
    }

    @ViewBuilder
    private func altitudeGroup(
        _ title: String,
        _ airspaces: [RouteAirspaceView],
        _ fits: [AltitudeFitView],
        empty: String?,
        footer: String? = nil
    ) -> some View {
        let members = airspaces.filter { airspace in airspace.altitude.map(fits.contains) ?? false }
        if !members.isEmpty || empty != nil || footer != nil {
            Section {
                if members.isEmpty, let empty {
                    Text(empty)
                        .foregroundStyle(.secondary)
                }
                ForEach(Array(members.enumerated()), id: \.offset) { _, airspace in
                    airspaceRow(airspace)
                }
            } header: {
                Text("\(title) (\(members.count))")
            } footer: {
                if let footer { Text(footer) }
            }
        }
    }

    /// Ein Luftraum der Liste; ein Tipp lässt ihn auf der Karte aufleuchten.
    private func airspaceRow(_ airspace: RouteAirspaceView, showsAltitude: Bool = true) -> some View {
        Button {
            model.focus(.airspace(source: airspace.source, recordId: airspace.recordId))
        } label: {
            RouteAirspaceRow(airspace: airspace, showsAltitude: showsAltitude)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    /// Am Ende der Planung: „Flug starten“ wechselt in den Bereich Flug.
    /// Die App tut das auch von selbst, sobald das Flugzeug rollt.
    private var startSection: some View {
        Section {
            Button {
                searching = false
                model.setPhase(.fly)
            } label: {
                Label("Flug starten", systemImage: "airplane.departure")
                    .font(.title3.weight(.bold))
                    .frame(maxWidth: .infinity, minHeight: 56)
            }
            .buttonStyle(.borderedProminent)
            .listRowInsets(EdgeInsets())
            .listRowBackground(Color.clear)
        } footer: {
            Text("Wechselt in den Bereich Flug mit Flugdaten, nächstem Wegpunkt und nächster Zone. Sobald das Flugzeug rollt, wechselt die App auch von selbst.")
        }
    }

    private var footerSection: some View {
        Section {
            if let data = route?.data {
                Text(data)
                    .font(.caption)
            }
            Text("Entwicklungsstand. Nicht für die Navigation.")
                .font(.caption.weight(.semibold))
        }
    }
}

/// Ein Treffer der Suche: Tippen hängt ihn an; daneben Flugplatzinfos und
/// Direct-To.
private struct SearchRow: View {
    let hit: PointView
    let add: () -> Void
    let info: () -> Void
    /// Direct-To gibt es nur in dem Bereich, der es vorsieht.
    let direct: (() -> Void)?

    var body: some View {
        HStack(spacing: 6) {
            Button(action: add) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline) {
                        Text(hit.title)
                            .font(.headline)
                        Spacer()
                        if let distance = hit.distanceNm {
                            Text(Format.nauticalMiles(distance))
                                .font(.subheadline)
                                .monospacedDigit()
                                .foregroundStyle(.secondary)
                        }
                    }
                    Text(hit.subtitle)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                    Text(hit.origin)
                        .font(.caption2)
                        .foregroundStyle(.tertiary)
                }
                .frame(maxWidth: .infinity, minHeight: 52, alignment: .leading)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if hit.isAirport {
                Button(action: info) {
                    Image(systemName: "info.circle")
                        .font(.system(size: 22))
                        .frame(width: 44, height: 52)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Flugplatzinfos \(hit.title)")
            }
            if let direct {
                Button(action: direct) {
                    Text("D→")
                        .font(.system(size: 18, weight: .bold))
                        .frame(width: 44, height: 52)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Direct-To \(hit.title)")
            }
        }
    }
}

private struct WaypointRow: View {
    let number: Int
    let waypoint: RouteWaypointView
    let isTarget: Bool
    /// Zeigt den Wegpunkt auf der Karte.
    let show: () -> Void
    /// Öffnet die Angaben zur Zwischenlandung; fehlt, wo es keine geben
    /// kann.
    let stop: (() -> Void)?
    let info: () -> Void

    var body: some View {
        HStack(spacing: 10) {
            Button(action: show) {
                HStack(spacing: 10) {
                    Text("\(number)")
                        .font(.subheadline.weight(.bold))
                        .monospacedDigit()
                        .frame(width: 26, height: 26)
                        .foregroundStyle(isTarget ? Color.white : Color.primary)
                        .background(isTarget ? Color.accentColor : Color(uiColor: .tertiarySystemFill), in: Circle())
                    VStack(alignment: .leading, spacing: 2) {
                        Text(waypoint.name)
                            .font(.headline)
                        Text(waypoint.description)
                            .font(.subheadline)
                            .foregroundStyle(.secondary)
                            .lineLimit(2)
                        if let planned = waypoint.stop {
                            Label(StopDraft.summary(planned), systemImage: "airplane.arrival")
                                .font(.caption.weight(.semibold))
                                .monospacedDigit()
                        }
                        if let origin = waypoint.origin {
                            Text(origin)
                                .font(.caption2)
                                .foregroundStyle(.tertiary)
                        }
                    }
                    Spacer(minLength: 0)
                }
                .frame(minHeight: 48)
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityHint("Zeigt den Wegpunkt auf der Karte")
            if let stop {
                Button(action: stop) {
                    Image(systemName: waypoint.stop == nil ? "airplane.arrival" : "airplane.circle.fill")
                        .font(.system(size: 22))
                        .frame(width: 44, height: 44)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(waypoint.stop == nil
                    ? "Zwischenlandung in \(waypoint.name) eintragen"
                    : "Zwischenlandung in \(waypoint.name) ändern")
            }
            if waypoint.kind == "airport" {
                Button(action: info) {
                    Image(systemName: "info.circle")
                        .font(.system(size: 22))
                        .frame(width: 44, height: 44)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel("Flugplatzinfos \(waypoint.name)")
            }
        }
        .frame(minHeight: 48)
    }
}

/// Die Angaben zum Flug: Flughöhe, QNH, Abflugzeit, Kraftstoff an Bord,
/// Reserve und Wind. Geschwindigkeit und Verbrauch stehen im Flugzeug. Jede
/// Änderung geht an den Kern, der die Route neu rechnet.
private struct FlightInputsSection: View {
    let model: AppModel
    let flight: FlightView
    @State private var windFrom: String
    @State private var windSpeed: String
    @State private var fuel: String
    /// Der Kern hat die Menge im Feld abgelehnt, etwa weil sie nicht in den
    /// Tank passt.
    @State private var fuelRejected = false
    @State private var reserve: String
    @State private var altitude: String
    @State private var qnh: String
    @State private var hasDeparture: Bool
    @State private var departure: Date
    @FocusState private var focus: Field?

    /// Die Felder beginnen mit dem, was der Flug hält. Sie stehen da, bevor
    /// der Pilot etwas tippt, auch wenn ein Teil der Spalte noch außerhalb
    /// des Bildschirms liegt.
    init(model: AppModel, flight: FlightView) {
        self.model = model
        self.flight = flight
        _windFrom = State(initialValue: Format.input(flight.windFromDeg))
        _windSpeed = State(initialValue: Format.input(flight.windSpeedKt))
        _fuel = State(initialValue: Format.input(flight.fuelOnBoardL))
        _reserve = State(initialValue: Format.input(flight.ownReserveMin))
        _altitude = State(initialValue: Format.input(flight.altitudeFt))
        _qnh = State(initialValue: Format.input(model.qnhHpa))
        _hasDeparture = State(initialValue: flight.departureUnixS != nil)
        // Als Vorschlag die nächste volle Stunde.
        let nextHour = (Date().timeIntervalSince1970 / 3600).rounded(.up) * 3600
        _departure = State(initialValue: Date(timeIntervalSince1970: flight.departureUnixS ?? nextHour))
    }

    private enum Field {
        case windFrom, windSpeed, fuel, reserve, altitude, qnh

        /// Was in dem Feld stehen darf. Alles andere gilt als nicht
        /// eingegeben, und das Feld zeigt es rot an.
        var range: ClosedRange<Double> {
            switch self {
            case .windFrom: 0...360
            case .windSpeed: 0...200
            case .fuel: 0...20000
            case .reserve: 0...600
            case .altitude: 0...60000
            case .qnh: 800...1100
            }
        }

        func value(_ text: String) -> Double? {
            Format.number(text).flatMap { range.contains($0) ? $0 : nil }
        }
    }

    var body: some View {
        Section {
            field("Flughöhe (über dem Meer)", text: $altitude, unit: "ft", .altitude, width: 76)
            // Ohne Eingabe steht das QNH der nächsten Wetterstation als
            // Vorgabe im Feld (WX-008).
            field("QNH", text: $qnh, unit: "hPa", .qnh, placeholder: model.hud.qnhStation == nil ? "–" : model.hud.qnh)
        } header: {
            Text("Flughöhe")
        } footer: {
            Text(altitudeFooter)
        }
        Section {
            Toggle("Abflugzeit", isOn: $hasDeparture)
            if hasDeparture {
                DatePicker("Abflug (Ortszeit)", selection: $departure, displayedComponents: [.date, .hourAndMinute])
                    .environment(\.locale, Locale(identifier: "de_DE"))
                Text("Das sind \(Format.utcClock(departure.timeIntervalSince1970)).")
                    .font(.footnote)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
            }
            field("Kraftstoff an Bord", text: $fuel, unit: "l", .fuel, placeholder: tankPlaceholder, rejected: fuelRejected)
            field("Reserve", text: $reserve, unit: "min", .reserve, placeholder: reservePlaceholder)
            HStack(spacing: 8) {
                Text("Wind aus")
                Spacer()
                number($windFrom, width: 58, .windFrom)
                Text("°")
                Text("mit")
                number($windSpeed, width: 52, .windSpeed)
                Text("kt")
                    .foregroundStyle(.secondary)
            }
        } header: {
            Text("Angaben zum Flug")
        } footer: {
            Text("Ohne Angabe zum Kraftstoff gilt für das Urteil der volle Tank des Flugzeugs, ohne Reserve die Vorgabe des Flugzeugs. Windrichtung rechtweisend, wie in METAR und Windvorhersage; ohne Wind gilt Windstille. Mit rot umrandeten Eingaben wird nicht gerechnet.")
        }
        // Für alle Felder gilt: Was leer ist oder rot umrandet, ist nicht
        // eingegeben. Der Kern rechnet dann nicht mit dem weiter, was beim
        // Tippen davor im Feld stand.
        .onChange(of: altitude) { _, text in
            model.setAltitude(Field.altitude.value(text))
        }
        .onChange(of: fuel) { _, text in
            guard let value = Field.fuel.value(text) else {
                fuelRejected = false
                model.setFuelOnBoard(nil)
                return
            }
            // Lehnt der Kern die Menge ab, etwa weil sie nicht in den Tank
            // passt, sagt eine Meldung warum. Dann gilt auch nicht mehr, was
            // beim Tippen davor stand („11“ auf dem Weg zu „110“): Die
            // Angabe ist zurückgenommen und das Feld rot umrandet.
            fuelRejected = !model.setFuelOnBoard(value)
            if fuelRejected { model.setFuelOnBoard(nil) }
        }
        .onChange(of: reserve) { _, text in
            model.setReserve(Field.reserve.value(text))
        }
        .onChange(of: [windFrom, windSpeed]) { _, _ in
            model.setWind(fromDeg: Field.windFrom.value(windFrom), speedKt: Field.windSpeed.value(windSpeed))
        }
        .onChange(of: hasDeparture) { _, on in
            model.setDeparture(on ? departure : nil)
        }
        .onChange(of: departure) { _, date in
            guard hasDeparture else { return }
            model.setDeparture(date)
        }
        .onChange(of: qnh) { _, text in
            // Ein halb getipptes QNH („10“) ist noch keines.
            model.setQnh(Field.qnh.value(text))
        }
    }

    /// Wozu Flughöhe und QNH dienen, und welches QNH ohne Eingabe gilt.
    private var altitudeFooter: String {
        var text = "Mit der Flughöhe ordnet der Kern die Lufträume entlang der Route und nennt den Abstand zum Gelände. Das QNH braucht es für Grenzen als Flugfläche, beim Planen und in den Warnungen; eine Eingabe gilt, bis die App beendet wird."
        if model.hud.qnhStation != nil, let source = model.hud.qnhSource {
            text += " Ohne Eingabe gilt das QNH \(source)."
        } else {
            text += " Ohne Eingabe gilt das QNH der nächsten Wetterstation, wenn eine in der Nähe eine aktuelle Meldung hat."
        }
        return text
    }

    /// Was gilt, solange nichts eingetragen ist: der volle Tank.
    private var tankPlaceholder: String {
        flight.aircraft?.input.usableFuelL.map { "voll \(Format.input($0))" } ?? "–"
    }

    /// Was gilt, solange nichts eingetragen ist: die Vorgabe des Flugzeugs.
    private var reservePlaceholder: String {
        flight.aircraft.map { Format.input($0.input.reserveMin) } ?? "–"
    }

    private func field(
        _ label: String,
        text: Binding<String>,
        unit: String,
        _ field: Field,
        width: CGFloat = 64,
        placeholder: String = "–",
        rejected: Bool = false
    ) -> some View {
        HStack(spacing: 8) {
            Text(label)
            Spacer()
            number(text, width: placeholder.count > 3 ? max(width, 86) : width, field, placeholder: placeholder, rejected: rejected)
            Text(unit)
                .foregroundStyle(.secondary)
                .frame(width: 34, alignment: .leading)
        }
    }

    private func number(
        _ text: Binding<String>,
        width: CGFloat,
        _ field: Field,
        placeholder: String = "–",
        rejected: Bool = false
    ) -> some View {
        TextField(placeholder, text: text)
            .focused($focus, equals: field)
            .keyboardType(.decimalPad)
            .multilineTextAlignment(.trailing)
            .monospacedDigit()
            .font(.body.weight(.semibold))
            .padding(.horizontal, 8)
            .frame(width: width, height: 44)
            .background(Color(uiColor: .tertiarySystemFill), in: RoundedRectangle(cornerRadius: 8))
            // Eine Eingabe, mit der nicht gerechnet wird, ist rot umrandet.
            .overlay {
                let ignored = rejected || (!text.wrappedValue.trimmingCharacters(in: .whitespaces).isEmpty
                    && field.value(text.wrappedValue) == nil)
                RoundedRectangle(cornerRadius: 8)
                    .stroke(Color.red, lineWidth: ignored ? 2 : 0)
            }
            // Das ganze Kästchen nimmt den Tipp an, nicht nur die Ziffern
            // darin.
            .contentShape(Rectangle())
            .onTapGesture { focus = field }
    }
}

/// Eine Zeile der Frequenzen in Flugreihenfolge.
private struct FrequencyRow: View {
    let entry: RouteFrequencyView

    var body: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Text(entry.role)
                .font(.caption.weight(.bold))
                .frame(width: 40, alignment: .leading)
                .foregroundStyle(.secondary)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline) {
                    Text(entry.title)
                        .font(.subheadline.weight(.semibold))
                    Spacer(minLength: 6)
                    Text(Format.nauticalMiles(entry.distanceNm))
                        .font(.subheadline)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                }
                // Rufname und Frequenz über die ganze Breite, damit die
                // Frequenz nicht vom Rufnamen getrennt wird.
                Text(entry.contact)
                    .font(.system(size: 17, weight: entry.hasFrequency ? .bold : .regular))
                    .monospacedDigit()
                    .foregroundStyle(entry.hasFrequency ? Color.primary : Color.secondary)
                    .lineLimit(2)
                    .minimumScaleFactor(0.8)
                Text(entry.fromAirport.map { "vom Flugplatz \($0) · \(entry.origin)" } ?? entry.origin)
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
        }
        .frame(minHeight: 48)
    }
}

/// Eine Zeile der Liste „Briefing“: Zustand, Thema und Grund.
private struct BriefingRow: View {
    let row: BriefingRowView

    var body: some View {
        HStack(alignment: .top, spacing: 12) {
            Image(systemName: row.state.symbol)
                .font(.system(size: 22, weight: .semibold))
                .foregroundStyle(row.state.color)
                .frame(width: 28)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline) {
                    Text(row.topic)
                        .font(.headline)
                    Spacer(minLength: 0)
                    Text(row.stateLabel)
                        .font(.caption.weight(.bold))
                        .foregroundStyle(row.state == .notChecked ? Color.secondary : Color.primary)
                }
                Text(row.reason)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
        }
        .frame(minHeight: 48)
        .accessibilityElement(children: .combine)
    }
}

extension BriefingStateView {
    /// Ein Zeichen je Zustand; an der Farbe allein soll es niemand ablesen müssen.
    var symbol: String {
        switch self {
        case .ok: "checkmark.circle.fill"
        case .notice: "exclamationmark.circle.fill"
        case .problem: "xmark.octagon.fill"
        case .notChecked: "questionmark.circle"
        }
    }

    var color: Color {
        switch self {
        case .ok: .green
        case .notice: Design.caution
        case .problem: .red
        case .notChecked: .secondary
        }
    }
}

extension FuelVerdictView {
    var symbol: String {
        switch self {
        case .sufficient: "checkmark.circle.fill"
        case .intoReserve: "exclamationmark.circle.fill"
        case .insufficient: "xmark.octagon.fill"
        case .notAssessed, .rejected: "questionmark.circle"
        }
    }

    var color: Color {
        switch self {
        case .sufficient: .green
        case .intoReserve: Design.caution
        case .insufficient: .red
        case .notAssessed, .rejected: .secondary
        }
    }

    /// Hintergrund der Zeile: nur, wo der Pilot etwas tun muss.
    var background: Color? {
        switch self {
        case .intoReserve: Design.caution.opacity(0.35)
        case .insufficient: Color.red.opacity(0.3)
        case .sufficient, .notAssessed, .rejected: nil
        }
    }
}

/// Ein Leg: ohne Navlog Strecke und Kurs, mit Navlog Kurs, Steuerkurs,
/// Geschwindigkeit, Zeit und Kraftstoff.
private struct LegRow: View {
    let leg: RouteLegView
    /// Kürzel der Einheit, in der das gewählte Flugzeug Geschwindigkeiten
    /// nennt (ACFT-005).
    let speedUnit: String

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline) {
                Text("\(leg.from) → \(leg.to)")
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(2)
                Spacer()
                Text(Format.nauticalMiles(leg.distanceNm))
                    .font(.subheadline)
                    .monospacedDigit()
            }
            if let heading = leg.trueHeadingDeg, let speed = leg.groundSpeed, let time = leg.timeS {
                // Der Bezug steht in der Überschrift der Spalte, damit die
                // Zahl in eine Zeile passt.
                HStack(alignment: .top, spacing: 0) {
                    value(
                        leg.magneticCourseDeg == nil ? "rwK" : "mwK",
                        Format.degrees(leg.magneticCourseDeg ?? leg.trueCourseDeg)
                    )
                    value(
                        leg.magneticHeadingDeg == nil ? "rwSK" : "mwSK",
                        Format.degrees(leg.magneticHeadingDeg ?? heading),
                        strong: true
                    )
                    value("GS \(speedUnit)", String(format: "%.0f", speed))
                    value("Zeit", Format.hoursMinutes(time), strong: true)
                    if let fuel = leg.fuelL {
                        value("Liter", Format.decimal(fuel, 1))
                    }
                }
                // Der Wind, mit dem dieses Leg gerechnet ist (WX-004).
                if let from = leg.windFromDeg, let speed = leg.windSpeedKt {
                    Text(speed < 0.5
                        ? "Wind: still"
                        : "Wind \(Format.degrees(from))/\(Format.decimal(speed, 0)) kt")
                        .font(.caption)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                }
                // Was am Ende des Legs noch im Tank ist (FUEL-001).
                if let left = leg.fuelLeftL {
                    Text(left >= 0
                        ? "Rest am Ende des Legs \(Format.decimal(left, 0)) l"
                        : "Tank vorher leer: Es fehlen \(Format.decimal(-left, 0)) l")
                        .font(.caption.weight(left >= 0 ? .regular : .bold))
                        .monospacedDigit()
                        .foregroundStyle(left >= 0 ? Color.secondary : Color.red)
                }
            } else {
                Text("Kurs \(Format.degrees(leg.trueCourseDeg)) rechtweisend")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
        }
        .padding(.vertical, 2)
    }

    private func value(_ label: String, _ text: String, strong: Bool = false) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label)
                .font(.caption2)
                .foregroundStyle(.secondary)
            Text(text)
                .font(.system(size: 17, weight: strong ? .bold : .regular))
                .monospacedDigit()
                .lineLimit(1)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

/// Woher der Wind im Navlog stammt (WX-004): von Hand, aus der Vorhersage
/// oder Windstille, weil keine Vorhersage da ist. Zur Vorhersage stehen
/// Quelle, Alter und Namensnennung dabei.
private struct WindBasisRow: View {
    let basis: String?
    let text: String
    let status: WindsStatusView?

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            Label(text, systemImage: "wind")
                .font(.subheadline.weight(basis == "calm" ? .semibold : .regular))
            if basis == "forecast", let status {
                if let label = status.label {
                    Text(label)
                        .font(.caption.weight(status.stale ? .bold : .regular))
                        .foregroundStyle(status.stale ? Design.caution : Color.secondary)
                }
                if let span = status.span {
                    Text(span)
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Text(status.attribution)
                    .font(.caption2)
                    .foregroundStyle(.secondary)
            }
            if basis != "manual", let problem = status?.problem {
                Text("Letzter Abruf des Höhenwinds: \(problem).")
                    .font(.caption)
                    .foregroundStyle(.red)
            }
        }
        .padding(.vertical, 2)
        .listRowBackground(basis == "calm" ? Design.caution.opacity(0.35) : nil)
    }
}

/// Eine Etappe: von wo nach wo, Strecke, Flugzeit, Abflug und Landung, die
/// Zeit am Boden danach und das Urteil zum Kraftstoff.
private struct StageRow: View {
    let number: Int
    let stage: RouteStageView

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline) {
                Text("\(number). \(stage.from) → \(stage.to)")
                    .font(.subheadline.weight(.semibold))
                    .lineLimit(2)
                Spacer()
                Text(stage.timeS.map { "\(Format.nauticalMiles(stage.distanceNm)) · \(Format.hoursMinutes($0)) h" }
                    ?? Format.nauticalMiles(stage.distanceNm))
                    .font(.subheadline)
                    .monospacedDigit()
            }
            if let departs = stage.departureUnixS, let arrives = stage.arrivalUnixS {
                // Auf volle Minuten gerundet wie die Flugzeit daneben, damit
                // Abflug, Flugzeit und Landung zusammenpassen.
                let departure = (departs / 60).rounded() * 60
                let arrival = (arrives / 60).rounded() * 60
                Text("Abflug \(Format.clock(departure)) (\(Format.utcClock(departure))), Landung \(Format.clock(arrival)) (\(Format.utcClock(arrival)))")
                    .font(.caption)
                    .monospacedDigit()
            }
            if stage.groundTimeS > 0 {
                Text("Danach \(Format.flightTime(stage.groundTimeS)) am Boden")
                    .font(.caption)
                    .monospacedDigit()
            }
            if let fuel = stage.fuel {
                Label {
                    Text(fuel.headline)
                        .font(.caption.weight(.semibold))
                } icon: {
                    Image(systemName: fuel.verdict.symbol)
                        .foregroundStyle(fuel.verdict.color)
                }
            } else if let trip = stage.tripFuelL {
                Text("Kraftstoff für die Etappe ohne Reserve \(Format.decimal(trip, 1)) l")
                    .font(.caption)
                    .monospacedDigit()
            }
        }
        .padding(.vertical, 2)
        .listRowBackground(stage.fuel?.verdict.background)
    }
}

/// Die Angaben zu einer Zwischenlandung, solange sie getippt werden.
struct StopDraft: Identifiable {
    let index: Int
    let name: String
    /// Ob dort schon eine Zwischenlandung geplant ist.
    let planned: Bool
    var ground: String
    var fuel: String

    var id: Int { index }

    init(index: Int, waypoint: RouteWaypointView) {
        self.index = index
        name = waypoint.name
        planned = waypoint.stop != nil
        ground = Format.input(waypoint.stop?.groundMin ?? 30)
        fuel = Format.input(waypoint.stop?.fuelOnDepartureL)
    }

    /// Die Zwischenlandung in einer Zeile.
    static func summary(_ stop: StopView) -> String {
        let ground = "Zwischenlandung, \(Format.decimal(stop.groundMin, 0)) min am Boden"
        guard let fuel = stop.fuelOnDepartureL else { return "\(ground), ohne Tanken" }
        return "\(ground), Weiterflug mit \(Format.decimal(fuel, 0)) l"
    }
}

/// Trägt eine Zwischenlandung ein, ändert sie oder nimmt sie zurück
/// (FLT-006). Gerechnet wird im Kern.
private struct StopEditor: View {
    let model: AppModel
    @State var draft: StopDraft
    @Environment(\.dismiss) private var dismiss
    @State private var problem: String?

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    LabeledContent("Zeit am Boden (min)") {
                        TextField("30", text: $draft.ground)
                            .keyboardType(.decimalPad)
                            .multilineTextAlignment(.trailing)
                            .monospacedDigit()
                    }
                    LabeledContent("An Bord beim Weiterflug (l)") {
                        TextField("ohne Tanken", text: $draft.fuel)
                            .keyboardType(.decimalPad)
                            .multilineTextAlignment(.trailing)
                            .monospacedDigit()
                    }
                } footer: {
                    Text("Ohne Angabe zum Kraftstoff fliegt der Rest der vorigen Etappe weiter. Mit der Zwischenlandung rechnet der Kern jede Etappe für sich: Zeiten, Kraftstoff und Reserve bei jeder Landung.")
                }
                if let problem {
                    Section {
                        Text(problem)
                            .foregroundStyle(.red)
                    }
                }
                if draft.planned {
                    Section {
                        Button("Zwischenlandung zurücknehmen", role: .destructive) {
                            if model.setStop(at: draft.index, nil) { dismiss() }
                        }
                    }
                }
            }
            .navigationTitle("Zwischenlandung in \(draft.name)")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Übernehmen") { save() }
                }
            }
        }
    }

    private func save() {
        guard let ground = Format.number(draft.ground), (0...1440).contains(ground) else {
            problem = "Die Zeit am Boden ist eine Zahl von 0 bis 1440 Minuten."
            return
        }
        let fuelText = draft.fuel.trimmingCharacters(in: .whitespaces)
        let fuel = Format.number(fuelText)
        if !fuelText.isEmpty, fuel == nil {
            problem = "Der Kraftstoff ist eine Zahl in Litern, oder das Feld bleibt leer."
            return
        }
        if model.setStop(at: draft.index, StopView(groundMin: ground, fuelOnDepartureL: fuel)) { dismiss() }
    }
}

private struct NavlogTotals: View {
    let route: RouteView
    let totals: NavlogTotalsView

    var body: some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack {
                Text("Gesamt")
                    .font(.headline)
                Spacer()
                Text("\(Format.nauticalMiles(route.totalDistanceNm)) · \(Format.hoursMinutes(totals.timeS)) h")
                    .font(.headline)
                    .monospacedDigit()
            }
            // Steig- und Sinkflug aus dem Flugzeugprofil (ACFT-002).
            ForEach(totals.vertical, id: \.self) { line in
                Text(line)
                    .font(.subheadline)
                    .monospacedDigit()
            }
            if let trip = totals.tripFuelL, let reserve = totals.reserveFuelL, let required = totals.requiredFuelL {
                Text("Kraftstoff: \(totals.taxiFuelL.map { "Rollen \(Format.decimal($0, 1)) l, " } ?? "")Route \(Format.decimal(trip, 1)) l, Reserve für \(Format.decimal(totals.reserveMin, 0)) min \(Format.decimal(reserve, 1)) l")
                    .font(.subheadline)
                Text("Zusammen \(Format.decimal(required, 1)) l")
                    .font(.headline)
                    .monospacedDigit()
            }
        }
        .padding(.vertical, 2)
    }
}

private struct RouteAirspaceRow: View {
    let airspace: RouteAirspaceView
    var showsAltitude = true

    var body: some View {
        VStack(alignment: .leading, spacing: 3) {
            HStack(alignment: .firstTextBaseline) {
                // Ein Punkt in der Farbe der Stufe, wenn vor dem Luftraum
                // gewarnt werden kann.
                if let level = airspace.alertLevel {
                    Circle()
                        .fill(level.color)
                        .frame(width: 10, height: 10)
                        .accessibilityLabel(level.label)
                }
                Text(airspace.name)
                    .font(.subheadline.weight(.semibold))
                Spacer()
                Text(airspace.class == "–" ? airspace.kind : "\(airspace.kind) · \(airspace.class)")
                    .font(.caption.weight(.semibold))
            }
            Text("\(airspace.lower)  bis  \(airspace.upper)")
                .font(.subheadline.weight(.semibold))
                .monospacedDigit()
            if showsAltitude, let text = airspace.altitudeText {
                Text(text)
                    .font(.caption.weight(.semibold))
            }
            Text(airspace.sections.map(section).joined(separator: "; "))
                .font(.caption)
                .monospacedDigit()
            if !airspace.frequencies.isEmpty {
                Label(airspace.frequencies.joined(separator: " · "), systemImage: "antenna.radiowaves.left.and.right")
                    .font(.caption.weight(.semibold))
                    .monospacedDigit()
            }
            if !airspace.notes.isEmpty {
                Text(airspace.notes.joined(separator: ", "))
                    .font(.caption)
            }
            Text(airspace.origin)
                .font(.caption2)
                .foregroundStyle(.secondary)
        }
    }

    private func section(_ section: RouteSectionView) -> String {
        let entry = section.entryNm.map { Format.decimal($0, 1) } ?? "Start"
        let exit = section.exitNm.map { Format.decimal($0, 1) } ?? "Ziel"
        return "\(entry) bis \(exit) (\(Format.decimal(section.lengthNm, 1)) NM)"
    }
}

/// Das QNH, mit dem gerechnet wird, als Zeile im Navlog im Flug: der Wert,
/// darunter woher er stammt, rechts „Ändern“. Was dasteht, liefert der Kern.
private struct QnhRow: View {
    let line: QnhLineView
    let change: () -> Void

    var body: some View {
        HStack(alignment: .center, spacing: 12) {
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline) {
                    Text("QNH")
                    Spacer(minLength: 8)
                    Text(line.value)
                        .monospacedDigit()
                        .fontWeight(.semibold)
                }
                Text(line.origin)
                    .font(.footnote)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(line.spoken)
            Button("Ändern", action: change)
                .buttonStyle(.bordered)
                .accessibilityLabel("QNH ändern")
        }
    }
}
