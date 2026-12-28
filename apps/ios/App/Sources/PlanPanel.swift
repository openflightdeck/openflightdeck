import OFDCore
import SwiftUI

/// Das Navlog im Flug als Inhalt eines Blatts (UX-030): die Route mit dem,
/// was sich im Flug an ihr ändern lässt (UX-031), das Navlog, der laufende
/// Flug mit QNH und Zeiten, Kraftstoff, Masse und Schwerpunkt, Tageslicht,
/// Gelände, die Frequenzen in Flugreihenfolge und die Lufträume entlang der
/// Route. Geplant wird auf der Seite Planung (`PlanningPage`, UX-010).
/// Gerechnet ist alles im Kern.
///
/// Jede Zeile, die einen Ort hat, zeigt ihn auf der Karte, wenn man sie
/// antippt (PLN-009).
struct NavlogContent: View {
    let model: AppModel
    /// Ob die Suche nach einem Wegpunkt zum Einfügen offen ist.
    @State private var inserting = false
    @State private var query = ""
    @FocusState private var searchFocused: Bool

    var body: some View {
        let sections = PlanSections(model: model)
        VStack(spacing: 0) {
            undoBar
            list(sections)
        }
    }

    private func list(_ sections: PlanSections) -> some View {
        List {
            sections.noticesSection
            sections.qnhSection
            routeSection
            sections.navlogSection
            sections.flightTimesSection
            sections.stagesSection
            sections.fuelSection
            sections.loadingSection
            sections.daylightSection
            sections.terrainSection
            sections.frequencySection
            sections.airspaceSections
            sections.footerSection
        }
        .sheetList()
    }

    private var route: RouteView? { model.route }
    private var waypoints: [RouteWaypointView] { route?.waypoints ?? [] }
    private var changes: RouteChangesView? { model.hud.routeChanges }

    /// „Rückgängig“ zur letzten Änderung der Route im Flug. Die Zeile steht
    /// fest über der Liste, damit sie nach jeder Änderung zu sehen ist, wo
    /// auch immer die Liste gerade steht; sie bleibt, bis die nächste
    /// Änderung kommt.
    @ViewBuilder
    private var undoBar: some View {
        if let undo = changes?.undo {
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    Text(Design.words.routeChanged)
                        .font(.headline)
                    Text(undo)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.7)
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
                WordButton(
                    Design.words.undo, symbol: "arrow.uturn.backward",
                    spoken: "Rückgängig: \(undo)"
                ) {
                    model.undoRouteChange()
                }
            }
            .padding(.horizontal, 20)
            .padding(.vertical, 8)
            .background(Color(uiColor: .secondarySystemGroupedBackground))
            Divider()
        }
    }

    /// Die Route im Flug: je Wegpunkt, was der Kern für ihn anbietet, und
    /// darunter „Einfügen“ mit der Suche.
    private var routeSection: some View {
        Section {
            if waypoints.isEmpty {
                Text("Keine Route geplant. Direct-To und die nächsten Flugplätze gibt es unten rechts.")
                    .foregroundStyle(.secondary)
            }
            ForEach(Array(waypoints.enumerated()), id: \.offset) { index, waypoint in
                let offer = changes?.waypoints.indices.contains(index) == true ? changes?.waypoints[index] : nil
                FlightWaypointRow(
                    number: index + 1,
                    waypoint: waypoint,
                    isTarget: route?.target.map(Int.init) == index,
                    show: { model.focus(.waypoint(index: UInt32(index))) },
                    info: waypoint.kind == "airport" ? waypoint.key.map { key in
                        { model.openSheet(.airport(key: key)) }
                    } : nil,
                    direct: offer?.direct == true ? { model.directTo(waypointInput(waypoint)) } : nil,
                    remove: offer?.remove == true ? { model.removeWaypoint(at: index) } : nil
                )
            }
            if waypoints.count > 1 || changes?.insert == true {
                HStack(spacing: 10) {
                    if waypoints.count > 1 {
                        WordButton("Zeigen", spoken: "Route auf der Karte zeigen") { model.showRouteOnMap() }
                    }
                    if changes?.insert == true, !inserting {
                        WordButton(Design.words.insert, symbol: "plus", spoken: "Wegpunkt einfügen") {
                            inserting = true
                            searchFocused = true
                        }
                    }
                    Spacer(minLength: 0)
                }
            }
            if inserting { insertRows }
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
            if changes?.insert == true {
                Text("Tippen zeigt den Wegpunkt auf der Karte. „Einfügen“ setzt einen Wegpunkt voraus dorthin, wo der Umweg am kleinsten ist; das geht auch mit einem Tipp auf die Karte und „Einfügen“ im Blatt „Was ist hier“. Entfernen lässt sich nur, was voraus liegt.")
            }
        }
    }

    /// Die Suche nach dem Wegpunkt, der eingefügt werden soll.
    @ViewBuilder
    private var insertRows: some View {
        HStack(spacing: 10) {
            Image(systemName: "magnifyingglass")
                .foregroundStyle(.secondary)
            TextField("Flugplatz, Funkfeuer oder Meldepunkt", text: $query)
                .textInputAutocapitalization(.characters)
                .autocorrectionDisabled()
                .submitLabel(.search)
                .focused($searchFocused)
                .frame(minHeight: 44)
            WordButton("Abbrechen", spoken: "Einfügen abbrechen") { endInsert() }
        }
        let hits = query.trimmingCharacters(in: .whitespaces).count >= 2 ? Array(model.search(query).prefix(6)) : []
        ForEach(hits, id: \.key) { hit in
            HStack(spacing: 10) {
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline) {
                        Text(hit.title)
                            .font(.headline)
                        Spacer(minLength: 8)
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
                .frame(maxWidth: .infinity, alignment: .leading)
                .accessibilityElement(children: .combine)
                WordButton(Design.words.insert, symbol: "plus", spoken: "\(hit.title) einfügen") {
                    if model.insertAhead(.record(key: hit.key)) { endInsert() }
                }
            }
        }
    }

    private func endInsert() {
        inserting = false
        query = ""
        searchFocused = false
    }

    /// Der Wegpunkt als Ziel eines Direct-To: der Eintrag der Daten, sonst
    /// sein Ort.
    private func waypointInput(_ waypoint: RouteWaypointView) -> WaypointInput {
        if let key = waypoint.key { return .record(key: key) }
        return .position(lat: waypoint.lat, lon: waypoint.lon)
    }
}

/// Ein Wegpunkt im Navlog im Flug (UX-031): Ein Tipp auf die Zeile zeigt
/// ihn auf der Karte; daneben stehen als Knöpfe mit Wort „Info“ zu einem
/// Flugplatz, „Direct-To“ und, rot, „Entfernen“. Was davon dasteht, sagt
/// der Kern. Im schmalen Blatt bricht die Beschreibung um, damit die Knöpfe
/// in der Zeile bleiben.
private struct FlightWaypointRow: View {
    let number: Int
    let waypoint: RouteWaypointView
    let isTarget: Bool
    let show: () -> Void
    let info: (() -> Void)?
    let direct: (() -> Void)?
    let remove: (() -> Void)?

    var body: some View {
        HStack(spacing: 10) {
            label
            buttons
        }
        .frame(minHeight: 52)
    }

    private var label: some View {
        Button(action: show) {
            HStack(spacing: 10) {
                Text("\(number)")
                    .font(.subheadline.weight(.bold))
                    .monospacedDigit()
                    .frame(width: 26, height: 26)
                    .foregroundStyle(isTarget ? Color.white : Color.primary)
                    .background(isTarget ? Design.route : Color(uiColor: .tertiarySystemFill), in: Circle())
                VStack(alignment: .leading, spacing: 2) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Text(waypoint.name)
                            .font(.headline)
                            .lineLimit(1)
                        if isTarget {
                            Text("als nächster")
                                .font(.caption.weight(.bold))
                                .foregroundStyle(Design.route)
                                .lineLimit(1)
                        }
                    }
                    Text(waypoint.description)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .lineLimit(2)
                        .minimumScaleFactor(0.85)
                    if let planned = waypoint.stop {
                        Label(StopDraft.summary(planned), systemImage: "airplane.arrival")
                            .font(.caption.weight(.semibold))
                            .monospacedDigit()
                            .lineLimit(2)
                    }
                }
                Spacer(minLength: 0)
            }
            .frame(minHeight: 48)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityHint("Zeigt den Wegpunkt auf der Karte")
    }

    @ViewBuilder
    private var buttons: some View {
        if let info {
            WordButton("Info", spoken: "Flugplatzinfos \(waypoint.name)", action: info)
        }
        if let direct {
            WordButton(Design.words.directTo, spoken: "Direct-To \(waypoint.name)", action: direct)
        }
        if let remove {
            WordButton(
                Design.words.remove, destructive: true,
                spoken: "\(waypoint.name) aus der Route entfernen", action: remove
            )
        }
    }
}

/// Die Abschnitte zu Route und Navlog, wie das Blatt „Navlog“ im Flug und
/// die Seite Planung sie zeigen: dieselben Zeilen an beiden Stellen. Was eingegeben
/// werden darf, sagt der Kern (PHASE-006); hier wird nichts gerechnet.
@MainActor
struct PlanSections {
    let model: AppModel
    /// Ob jeder Wegpunkt Knöpfe zum Verschieben und Entfernen hat: auf der
    /// Seite Planung.
    var waypointButtons = false
    /// Nimmt der Suche die Tastatur, bevor sich ein Blatt öffnet.
    var blur: () -> Void = {}
    /// Öffnet die Angaben zu einer Zwischenlandung.
    var editStop: (StopDraft) -> Void = { _ in }
    /// Ein Tipp auf eine Zeile der Liste „Briefing“.
    var openRow: (BriefingRowView) -> Void = { _ in }
    /// Klappt das Höhenprofil aus.
    var showProfile: () -> Void = {}

    var route: RouteView? { model.route }
    var waypoints: [RouteWaypointView] { route?.waypoints ?? [] }
    var content: PhaseContentView { model.hud.phase.content }
    /// Ob die Route hier bearbeitet werden darf.
    var editing: Bool { content.routeEditing }

    // MARK: Route


    @ViewBuilder
    var noticesSection: some View {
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

    var routeSection: some View {
        // Verschieben und Entfernen als Knöpfe: nur wo geplant wird.
        let moves = waypointButtons && editing
        return Section {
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
                        blur()
                        editStop(StopDraft(index: index, waypoint: waypoint))
                    } : nil,
                    // Auf der Seite Planung als Knöpfe, die man sieht.
                    moveUp: moves && index > 0 ? {
                        model.moveWaypoint(from: index, to: index - 1)
                    } : nil,
                    moveDown: moves && index < waypoints.count - 1 ? {
                        model.moveWaypoint(from: index, to: index + 1)
                    } : nil,
                    remove: moves ? { model.removeWaypoint(at: index) } : nil,
                    showsMoves: moves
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
                    WordButton("Zeigen", spoken: "Route auf der Karte zeigen") { model.showRouteOnMap() }
                    if editing {
                        WordButton("Umkehren", spoken: "Route umkehren") { model.reverseRoute() }
                        Spacer(minLength: 0)
                        WordButton("Leeren", destructive: true, spoken: "Route leeren") { model.clearRoute() }
                    } else {
                        Spacer(minLength: 0)
                    }
                }
            } else if waypoints.count == 1, editing {
                HStack {
                    WordButton("Leeren", destructive: true, spoken: "Route leeren") { model.clearRoute() }
                    Spacer(minLength: 0)
                }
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
                Text(moves
                    ? "Tippen zeigt den Wegpunkt auf der Karte. Die Pfeile verschieben ihn in der Reihenfolge, das Kreuz entfernt ihn. Auf der Karte: Wegpunkt oder Linie lange drücken und ziehen, um die Route zu verlegen."
                    : "Tippen zeigt den Wegpunkt auf der Karte. Reihenfolge: Zeile halten und ziehen. Entfernen: nach links wischen. Auf der Karte: Wegpunkt oder Linie lange drücken und ziehen, um die Route zu verlegen.")
            }
        }
    }

    // MARK: Navlog

    @ViewBuilder
    var navlogSection: some View {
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

    /// Im Flug ganz oben: das QNH, mit dem gerechnet wird, mit Herkunft und
    /// „Ändern“. Es steht hier auch dann, wenn das Feld Flugdaten
    /// ausgeblendet ist.
    @ViewBuilder
    var qnhSection: some View {
        if !editing, content.guidance, let qnh = model.hud.qnhLine {
            Section {
                QnhRow(line: qnh) { model.asksQnh = true }
            } footer: {
                // Mit laufendem Flug steht der Satz unter „Laufender
                // Flug“, damit die Route gleich unter dem QNH beginnt.
                if model.hud.phase.flight == nil {
                    Text("Mit dem QNH vergleicht die App Grenzen, die als Flugfläche angegeben sind: in Warnungen, nächster Zone und Höhenprofil.")
                }
            }
        }
    }

    /// Im Flug: Flugzeit und Blockzeit des laufenden Flugs.
    @ViewBuilder
    var flightTimesSection: some View {
        if !editing, content.guidance, let flight = model.hud.phase.flight {
            Section {
                Group {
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
                Text("Mit dem QNH oben vergleicht die App Grenzen, die als Flugfläche angegeben sind. Die Zeiten sind aus den Positionen des Empfängers gerechnet, nicht gemessen; für das Bordbuch zählt die Uhr im Cockpit.")
            }
        }
    }

    // MARK: Etappen

    /// Die Etappen eines Flugs mit Zwischenlandung (FLT-006): je Etappe
    /// Strecke, Zeiten und das Urteil zum Kraftstoff.
    @ViewBuilder
    var stagesSection: some View {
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
    var fuelSection: some View {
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
    var daylightSection: some View {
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
    var loadingSection: some View {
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
    var frequencySection: some View {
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
    var briefingSection: some View {
        if !model.briefing.isEmpty {
            Section {
                ForEach(Array(model.briefing.enumerated()), id: \.offset) { _, row in
                    Button {
                        openRow(row)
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

    // MARK: Gelände

    /// Was der Kern über das Gelände entlang der Route sagt (PRF-003).
    @ViewBuilder
    var terrainSection: some View {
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
                HStack {
                    WordButton("Höhenprofil ausklappen", symbol: "chart.xyaxis.line") { showProfile() }
                    Spacer(minLength: 0)
                }
            } header: {
                Text("Gelände")
            } footer: {
                Text("Höchstes Gelände in einem Streifen von 500 m links und rechts der Route, mit einem Zuschlag für zu niedrige Gipfel im Höhenmodell. Hindernisse sind nicht berücksichtigt. \(terrain.source).")
            }
        }
    }

    func feet(_ value: Double) -> String {
        "\(Int((value / 10).rounded() * 10)) ft"
    }

    // MARK: Lufträume

    @ViewBuilder
    var airspaceSections: some View {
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
    func altitudeGroup(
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
    func airspaceRow(_ airspace: RouteAirspaceView, showsAltitude: Bool = true) -> some View {
        Button {
            model.focus(.airspace(source: airspace.source, recordId: airspace.recordId))
        } label: {
            RouteAirspaceRow(airspace: airspace, showsAltitude: showsAltitude)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
    }

    var footerSection: some View {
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
struct SearchRow: View {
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
                // Zeichen in der Farbe der Schrift: Blau ist in der App keine Farbe für Knöpfe.
                .tint(Color.primary)
                .accessibilityLabel("Flugplatzinfos \(hit.title)")
            }
            if let direct {
                Button(action: direct) {
                    Text("D→")
                        .font(.system(size: 18, weight: .bold))
                        .frame(width: 44, height: 52)
                }
                .buttonStyle(.borderless)
                // Zeichen in der Farbe der Schrift: Blau ist in der App keine Farbe für Knöpfe.
                .tint(Color.primary)
                .accessibilityLabel("Direct-To \(hit.title)")
            }
        }
    }
}

struct WaypointRow: View {
    let number: Int
    let waypoint: RouteWaypointView
    let isTarget: Bool
    /// Zeigt den Wegpunkt auf der Karte.
    let show: () -> Void
    /// Öffnet die Angaben zur Zwischenlandung; fehlt, wo es keine geben
    /// kann.
    let stop: (() -> Void)?
    /// Rückt den Wegpunkt eine Stelle nach vorn; fehlt beim ersten.
    var moveUp: (() -> Void)?
    /// Rückt den Wegpunkt eine Stelle nach hinten; fehlt beim letzten.
    var moveDown: (() -> Void)?
    /// Nimmt den Wegpunkt aus der Route.
    var remove: (() -> Void)?
    /// Ob die Knöpfe zum Verschieben dastehen, auch wenn einer davon beim
    /// ersten oder letzten Wegpunkt nichts tut: So stehen sie in jeder
    /// Zeile an derselben Stelle.
    var showsMoves = false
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
                        .background(isTarget ? Design.route : Color(uiColor: .tertiarySystemFill), in: Circle())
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
                // Zeichen in der Farbe der Schrift: Blau ist in der App keine Farbe für Knöpfe.
                .tint(Color.primary)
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
                // Zeichen in der Farbe der Schrift: Blau ist in der App keine Farbe für Knöpfe.
                .tint(Color.primary)
                .accessibilityLabel("Flugplatzinfos \(waypoint.name)")
            }
            if showsMoves {
                move("chevron.up", "\(waypoint.name) nach vorn", moveUp)
                move("chevron.down", "\(waypoint.name) nach hinten", moveDown)
            }
            if let remove {
                Button(action: remove) {
                    Image(systemName: "xmark")
                        .font(.system(size: 18, weight: .semibold))
                        .frame(width: 44, height: 44)
                }
                .buttonStyle(.borderless)
                .tint(Design.destructive)
                .accessibilityLabel("\(waypoint.name) aus der Route entfernen")
            }
        }
        .frame(minHeight: 48)
    }

    /// Ein Knopf zum Verschieben; ohne Aktion steht er blass da.
    private func move(_ symbol: String, _ label: String, _ action: (() -> Void)?) -> some View {
        Button(action: action ?? {}) {
            Image(systemName: symbol)
                .font(.system(size: 18, weight: .semibold))
                .frame(width: 40, height: 44)
        }
        .buttonStyle(.borderless)
        // Zeichen in der Farbe der Schrift: Blau ist in der App keine Farbe für Knöpfe.
        .tint(Color.primary)
        .disabled(action == nil)
        .accessibilityLabel(label)
    }
}

/// Die Angaben zum Flug: Flughöhe, QNH, Abflugzeit, Kraftstoff an Bord,
/// Reserve und Wind. Geschwindigkeit und Verbrauch stehen im Flugzeug. Jede
/// Änderung geht an den Kern, der die Route neu rechnet.
struct FlightInputsSection: View {
    let model: AppModel
    let flight: FlightView
    /// Welche Angaben hier stehen.
    let parts: Set<Part>
    /// Die Eingabe, zu der eine Lücke im Flugplan geführt hat (FPL-002):
    /// Ihre Zeile ist kurz hervorgehoben, und beim Kraftstoff an Bord steht
    /// die Schreibmarke im Feld.
    var jump: EntryJump<PlanEntryKind>?
    /// Der Sprung, dessen Schreibmarke noch aussteht.
    @State private var awaited: EntryJump<PlanEntryKind>?
    @State private var windFrom: String
    @State private var windSpeed: String
    @State private var fuel: String
    /// Der Kern hat die Menge im Feld abgelehnt, etwa weil sie nicht in den
    /// Tank passt.
    @State private var fuelRejected = false
    /// Der Text, den das Feld gerade vom Kern übernommen hat: Er ist keine
    /// Eingabe und geht nicht noch einmal an den Kern.
    @State private var fuelFromCore: String?
    @State private var reserve: String
    @State private var altitude: String
    @State private var qnh: String
    @State private var hasDeparture: Bool
    @State private var departure: Date
    @FocusState private var focus: Field?

    /// Die Felder beginnen mit dem, was der Flug hält. Sie stehen da, bevor
    /// der Pilot etwas tippt, auch wenn ein Teil der Spalte noch außerhalb
    /// des Bildschirms liegt.
    init(model: AppModel, flight: FlightView, parts: Set<Part>, jump: EntryJump<PlanEntryKind>? = nil) {
        self.model = model
        self.flight = flight
        self.parts = parts
        self.jump = jump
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

    /// Ein Teil der Angaben: Jeder Schritt der Planung zeigt die, die zu
    /// ihm gehören.
    enum Part {
        /// Flughöhe und QNH.
        case altitude
        /// Abflugzeit.
        case departure
        /// Kraftstoff an Bord und Reserve.
        case fuel
        /// Wind von Hand.
        case wind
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

    // Für alle Felder gilt: Was leer ist oder rot umrandet, ist nicht
    // eingegeben. Der Kern rechnet dann nicht mit dem weiter, was beim
    // Tippen davor im Feld stand.
    var body: some View {
        if parts.contains(.altitude) {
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
            .onChange(of: altitude) { _, text in
                model.setAltitude(Field.altitude.value(text))
            }
            .onChange(of: qnh) { _, text in
                // Ein halb getipptes QNH („10“) ist noch keines.
                model.setQnh(Field.qnh.value(text))
            }
        }
        if parts.contains(.departure) {
            Section {
                Toggle("Abflugzeit", isOn: $hasDeparture)
                    .id(PlanEntryKind.departure)
                    .listRowBackground(jump?.entry == .departure ? Design.selectedRow : nil)
                if hasDeparture {
                    DatePicker("Abflug (Ortszeit)", selection: $departure, displayedComponents: [.date, .hourAndMinute])
                        .environment(\.locale, Locale(identifier: "de_DE"))
                    Text("Das sind \(Format.utcClock(departure.timeIntervalSince1970)).")
                        .font(.footnote)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                }
            } header: {
                Text("Abflug")
            } footer: {
                Text("Mit der Abflugzeit nennt die App Ankunft und Tageslicht am Ziel und wählt Wetter und NOTAMs für die Zeit des Flugs aus.")
            }
            .onChange(of: hasDeparture) { _, on in
                model.setDeparture(on ? departure : nil)
            }
            .onChange(of: departure) { _, date in
                guard hasDeparture else { return }
                model.setDeparture(date)
            }
        }
        if parts.contains(.fuel) {
            Section {
                // „Voll getankt“ (FUEL-004) steht in der Zeile vor dem Feld.
                // Ob es den Knopf gibt und ob er an ist, sagt der Kern.
                field("Kraftstoff an Bord", text: $fuel, unit: "l", .fuel, placeholder: tankPlaceholder, rejected: fuelRejected) {
                    if let fullTank = flight.fullTank {
                        FullTankButton(fullTank: fullTank) { toggleFullTank(fullTank) }
                    }
                }
                    .id(PlanEntryKind.fuelOnBoard)
                    .listRowBackground(jump?.entry == .fuelOnBoard ? Design.selectedRow : nil)
                field("Reserve", text: $reserve, unit: "min", .reserve, placeholder: reservePlaceholder)
            } header: {
                Text("Kraftstoff an Bord")
            } footer: {
                Text("Ohne Angabe zum Kraftstoff gilt für das Urteil der volle Tank des Flugzeugs, ohne Reserve die Vorgabe des Flugzeugs. Mit rot umrandeten Eingaben wird nicht gerechnet.")
            }
            .onChange(of: fuel) { _, text in
                // Der Text ist dem Kern gefolgt, nach „Voll getankt“: Der
                // Kern hält die Menge schon, es gibt nichts zu melden.
                if text == fuelFromCore {
                    fuelFromCore = nil
                    return
                }
                fuelFromCore = nil
                guard let value = Field.fuel.value(text) else {
                    fuelRejected = false
                    model.setFuelOnBoard(nil)
                    return
                }
                // Lehnt der Kern die Menge ab, etwa weil sie nicht in den
                // Tank passt, sagt eine Meldung warum. Dann gilt auch nicht
                // mehr, was beim Tippen davor stand („11“ auf dem Weg zu
                // „110“): Die Angabe ist zurückgenommen und das Feld rot
                // umrandet.
                fuelRejected = !model.setFuelOnBoard(value)
                if fuelRejected { model.setFuelOnBoard(nil) }
            }
            .onChange(of: reserve) { _, text in
                model.setReserve(Field.reserve.value(text))
            }
            // Eine Lücke im Flugplan hat zum Kraftstoff an Bord geführt:
            // Die Schreibmarke steht im Feld, sobald die Zeile zu sehen ist.
            // Hat der Pilot den Schritt inzwischen verlassen, bleibt sie
            // weg.
            .onChange(of: jump, initial: true) { _, wanted in
                guard let wanted, wanted.entry == .fuelOnBoard else {
                    awaited = nil
                    return
                }
                awaited = wanted
                Task {
                    try? await Task.sleep(for: .milliseconds(600))
                    if awaited == wanted {
                        awaited = nil
                        focus = .fuel
                    }
                }
            }
        }
        if parts.contains(.wind) {
            Section {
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
                Text("Wind von Hand")
            } footer: {
                Text("Windrichtung rechtweisend, wie in METAR und Windvorhersage; ohne Wind gilt Windstille oder der geladene Höhenwind. Mit rot umrandeten Eingaben wird nicht gerechnet.")
            }
            .onChange(of: [windFrom, windSpeed]) { _, _ in
                model.setWind(fromDeg: Field.windFrom.value(windFrom), speedKt: Field.windSpeed.value(windSpeed))
            }
        }
    }

    /// Ein Tipp auf „Voll getankt“ (FUEL-004). Aus: Der Kern macht den
    /// ausfliegbaren Tankinhalt zur Angabe. An: Die Angabe ist
    /// zurückgenommen. Das Feld zeigt danach, was der Kern hält: die Menge
    /// oder, ohne Angabe, die Vorgabe. Lehnt der Kern ab, sagt eine Meldung
    /// warum, und das Feld bleibt, wie es ist. Steht die Schreibmarke im
    /// Feld, bleibt sie dort: Nähme der Tipp sie weg, rollte die Liste, und
    /// die Zeile verschöbe sich unter dem Finger.
    private func toggleFullTank(_ fullTank: FullTankView) {
        let done = fullTank.stated ? model.setFuelOnBoard(nil) : model.fillTank()
        guard done else { return }
        fuelRejected = false
        let text = Format.input(model.route?.flight.fuelOnBoardL)
        guard text != fuel else { return }
        fuelFromCore = text
        fuel = text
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
        self.field(label, text: text, unit: unit, field, width: width, placeholder: placeholder, rejected: rejected) {
            EmptyView()
        }
    }

    /// Eine Zeile mit Beschriftung, Feld und Einheit; `before` steht in der
    /// Zeile direkt vor dem Feld. Feld und Einheit stehen immer am selben
    /// Platz, was auch davor steht.
    private func field(
        _ label: String,
        text: Binding<String>,
        unit: String,
        _ field: Field,
        width: CGFloat = 64,
        placeholder: String = "–",
        rejected: Bool = false,
        @ViewBuilder before: () -> some View
    ) -> some View {
        HStack(spacing: 8) {
            Text(label)
            Spacer(minLength: 8)
            before()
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

/// Der Knopf „Voll getankt“ in der Zeile „Kraftstoff an Bord“ (FUEL-004): so
/// hoch wie das Feld daneben, in der Art der Wortknöpfe. Er bleibt stehen
/// und zeigt seinen Zustand wie eine Kachel unter „Ebenen“: aus grau, an
/// dunkel mit Haken. Ob er an ist, sagt der Kern.
private struct FullTankButton: View {
    let fullTank: FullTankView
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            WordLabel(label: fullTank.label, symbol: fullTank.stated ? "checkmark" : nil, prominent: fullTank.stated)
        }
        .buttonStyle(.plain)
        // Die Menge steht im Feld daneben; gesprochen gehört sie dazu.
        .accessibilityLabel("\(fullTank.label), \(Format.input(fullTank.liters)) Liter")
        .accessibilityAddTraits(fullTank.stated ? .isSelected : [])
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
struct BriefingRow: View {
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
        // Als ein Satz: Aus dem Haken einer Zeile „in Ordnung“ läse
        // VoiceOver sonst „ausgewählt“ heraus.
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(row.topic), \(row.stateLabel). \(row.reason)")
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
struct StopEditor: View {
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
                        HStack {
                            WordButton("Zwischenlandung zurücknehmen", destructive: true) {
                                if model.setStop(at: draft.index, nil) { dismiss() }
                            }
                            Spacer(minLength: 0)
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
            WordButton("Ändern", spoken: "QNH ändern", action: change)
        }
    }
}
