import OFDCore
import SwiftUI

/// Öffnet zu einer Seite des Stapels die Ansicht, die sie zeigt (UX-021).
/// Welche Seite offen ist, sagt der Kern.
struct PageHost: View {
    let model: AppModel
    let frame: PageFrameView

    var body: some View {
        switch frame.page {
        case .flights:
            FlightsPage(model: model, frame: frame)
        case .aircraft:
            AircraftListPage(model: model, frame: frame)
        case .aircraftEdit(let aircraft):
            AircraftEditPage(model: model, frame: frame, aircraftId: aircraft)
        case .loadSheet:
            LoadSheetPage(model: model, frame: frame)
        case .checklistEdit(let aircraft, let checklist):
            ChecklistEditPage(model: model, frame: frame, aircraftId: aircraft, checklistId: checklist)
        case .logbook:
            LogbookPage(model: model, frame: frame)
        case .logEntry(let entry):
            LogEntryPage(model: model, frame: frame, entryId: entry)
        case .settings(let section):
            SettingsPage(model: model, frame: frame, section: section ?? .data)
        case .notams:
            NotamPage(model: model, frame: frame)
        case .flightPlan:
            FlightPlanPage(model: model, frame: frame)
        }
    }
}

extension PageRef {
    /// Woran SwiftUI zwei Seiten unterscheidet. Die Einstellungen bleiben
    /// dieselbe Seite, wenn nur der Abschnitt wechselt.
    var hostKey: String {
        if case .settings = self { return "settings" }
        return String(describing: self)
    }
}

/// Die Seite „Flüge“ (UX-020): geplante und geflogene Flüge. Jede Zeile
/// zeigt, was sich mit ihr tun lässt: „Öffnen“ als Knopf, dahinter
/// Duplizieren, Rückflug und Löschen (PLN-006). Der offene Flug ist als
/// „geöffnet“ markiert. Was eine Zeile anbietet, sagt der Kern.
struct FlightsPage: View {
    let model: AppModel
    let frame: PageFrameView

    var body: some View {
        PageScaffold(model: model, title: frame.title, subtitle: frame.subtitle, back: { model.pageBack() }) { _ in
            PageList {
                Section {
                    ForEach(model.flights, id: \.id) { flight in
                        ActionRow(offer: flight.offer, name: flight.title, perform: { perform($0, flight) }) {
                            FlightRow(flight: flight)
                        }
                    }
                } footer: {
                    Text("„Duplizieren“ und „Rückflug“ legen eine Kopie an und öffnen sie: mit Flugzeug, Route, Höhe und Reserve. Abflugzeit, Kraftstoff und Wind gehören zum Tag und bleiben leer. Ein neuer Flug nimmt das zuletzt gewählte Flugzeug.")
                }
            }
        } primary: {
            if let label = frame.primary {
                PrimaryButton(label: label, symbol: "plus") { model.newFlight() }
            }
        }
        .onAppear { model.refreshFlights() }
    }

    private func perform(_ action: RowActionKind, _ flight: FlightEntryView) {
        switch action {
        case .open: model.openFlight(flight.id)
        case .duplicate: model.duplicateFlight(flight.id)
        case .returnFlight: model.returnFlight(flight.id)
        case .delete: model.deleteFlight(flight.id)
        case .edit, .choose, .moveUp, .moveDown: break
        }
    }
}

private struct FlightRow: View {
    let flight: FlightEntryView

    private var detail: String {
        var parts: [String] = []
        if let aircraft = flight.aircraft { parts.append(aircraft) }
        if let departure = flight.departureUnixS {
            parts.append("Abflug \(Format.dayAndClock(departure))")
        }
        return parts.isEmpty ? "Ohne Flugzeug und Abflugzeit" : parts.joined(separator: " · ")
    }

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: flight.flown ? "flag.checkered" : "map")
                .font(.system(size: 20, weight: .semibold))
                .frame(width: 28)
                .foregroundStyle(flight.current ? Color.primary : Color.secondary)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline) {
                    Text(flight.title)
                        .font(.headline)
                    if let mark = flight.offer.mark {
                        RowMark(text: mark)
                    }
                }
                Text(detail)
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
                if let time = flight.flightTimeS {
                    Text("Geflogen: \(Format.hoursMinutes(time)) h, \(flight.landings ?? 0) \(flight.landings == 1 ? "Landung" : "Landungen")\(flight.endedUnixS.map { ", beendet \(Format.dayAndClock($0))" } ?? "")")
                        .font(.caption)
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                } else if let modified = flight.modifiedUnixS {
                    Text("Geplant, zuletzt geändert \(Format.dayAndClock(modified))")
                        .font(.caption)
                        .foregroundStyle(.tertiary)
                }
            }
            Spacer(minLength: 0)
        }
    }
}

/// Die Seite „Flugzeuge“ (UX-020). Jede Zeile zeigt, was sich mit ihr tun
/// lässt: „Ändern“ als Knopf, daneben „Wählen“ für den offenen Flug,
/// dahinter Duplizieren und Löschen. Das gewählte Flugzeug ist als
/// „gewählt“ markiert. Jeder Pilot legt sein Flugzeug selbst an;
/// mitgelieferte Zahlen gibt es nicht (ACFT-001).
struct AircraftListPage: View {
    let model: AppModel
    let frame: PageFrameView

    private var selected: UInt64? { model.route?.flight.aircraft?.id }

    var body: some View {
        PageScaffold(model: model, title: frame.title, subtitle: frame.subtitle, back: { model.pageBack() }) { _ in
            PageList {
                Section {
                    if model.aircraft.isEmpty {
                        Text("Noch kein Flugzeug angelegt. Die App bringt keine Zahlen für bestimmte Muster mit: Du gibst die Werte deines Flugzeugs aus dem Flughandbuch ein.")
                            .foregroundStyle(.secondary)
                    }
                    ForEach(model.aircraft, id: \.id) { aircraft in
                        ActionRow(offer: aircraft.offer, name: aircraft.title, perform: { perform($0, aircraft) }) {
                            AircraftRow(aircraft: aircraft)
                        }
                    }
                } footer: {
                    if !model.aircraft.isEmpty {
                        Text("„Wählen“ nimmt das Flugzeug für den offenen Flug und führt zurück: Navlog, Kraftstoff, Masse und Schwerpunkt rechnen sofort damit.")
                    }
                }
                if selected != nil {
                    Section {
                        HStack {
                            WordButton("Ohne Flugzeug planen") {
                                model.chooseAircraft(nil)
                                model.pageBackNow()
                            }
                            Spacer(minLength: 0)
                        }
                    } footer: {
                        Text("Ohne Flugzeug gibt es Route und Lufträume, aber kein Navlog.")
                    }
                }
            }
        } primary: {
            if let label = frame.primary {
                PrimaryButton(label: label, symbol: "plus") {
                    model.openPage(.aircraftEdit(aircraft: nil))
                }
            }
        }
        .onAppear { model.refreshAircraft() }
    }

    private func perform(_ action: RowActionKind, _ aircraft: AircraftView) {
        switch action {
        case .edit: model.openPage(.aircraftEdit(aircraft: aircraft.id))
        case .choose:
            // Wie bisher: Wer wählt, ist fertig und steht wieder dort, von
            // wo er kam.
            model.chooseAircraft(aircraft.id)
            model.pageBackNow()
        case .duplicate: model.duplicateAircraft(aircraft.id)
        case .delete: model.deleteAircraft(aircraft.id)
        case .open, .returnFlight, .moveUp, .moveDown: break
        }
    }
}

private struct AircraftRow: View {
    let aircraft: AircraftView

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: aircraft.offer.mark == nil ? "airplane" : "checkmark.circle.fill")
                .font(.system(size: 22, weight: .semibold))
                .frame(width: 28)
                .foregroundStyle(aircraft.offer.mark == nil ? Color.secondary : Color.primary)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline) {
                    Text(aircraft.title)
                        .font(.headline)
                    if let mark = aircraft.offer.mark {
                        RowMark(text: mark)
                    }
                }
                Text(aircraft.summary.isEmpty ? "Noch keine Zahlen eingegeben" : aircraft.summary)
                    .font(.subheadline)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
                if !aircraft.gaps.isEmpty {
                    Text(aircraft.gaps.joined(separator: ". ") + ".")
                        .font(.caption)
                        .foregroundStyle(.secondary)
                }
                Text("Reserve \(Format.input(aircraft.input.reserveMin)) min · zuletzt geändert \(Format.dayAndClock(aircraft.modifiedUnixS))")
                    .font(.caption2)
                    .foregroundStyle(.tertiary)
            }
            Spacer(minLength: 0)
        }
    }
}

/// Die Angaben zu einem Flugzeug, solange sie getippt werden.
struct AircraftDraft: Identifiable, Equatable {
    /// Die Kennung im Kern; `nil` für ein neues Flugzeug.
    var aircraftId: UInt64?
    var name = ""
    var registration = ""
    var kind: AircraftKindView?
    var unit: SpeedUnitView = .knots
    var cruise = ""
    var fuelFlow = ""
    var usableFuel = ""
    var reserve = "30"
    // Steig- und Sinkflug, Rollen und Überziehen (ACFT-006).
    var climbRate = ""
    var climbSpeed = ""
    var climbFlow = ""
    var descentRate = ""
    var descentSpeed = ""
    var descentFlow = ""
    var taxiFuel = ""
    var stallSpeed = ""
    /// Ob das Flugzeug ein Beladeblatt hat.
    var hasSheet = false
    var sheet = LoadSheetDraft()
    /// Unterscheidet zwei Entwürfe.
    let id = UUID()

    init() {}

    init(_ aircraft: AircraftView) {
        let input = aircraft.input
        aircraftId = aircraft.id
        name = input.name
        registration = input.registration ?? ""
        kind = input.kind
        unit = input.speedUnit
        cruise = Format.input(input.cruiseSpeed)
        fuelFlow = Format.input(input.fuelFlowLph)
        usableFuel = Format.input(input.usableFuelL)
        reserve = Format.input(input.reserveMin)
        climbRate = Format.input(input.climbRateFpm)
        climbSpeed = Format.input(input.climbSpeed)
        climbFlow = Format.input(input.climbFuelFlowLph)
        descentRate = Format.input(input.descentRateFpm)
        descentSpeed = Format.input(input.descentSpeed)
        descentFlow = Format.input(input.descentFuelFlowLph)
        taxiFuel = Format.input(input.taxiFuelL)
        stallSpeed = Format.input(input.stallSpeed)
        if let loadSheet = input.loadSheet {
            hasSheet = true
            sheet = LoadSheetDraft(loadSheet)
        }
    }
}

extension AircraftDraft {
    /// Was aus einem Feld gelesen wird: leer ist „nicht angegeben“,
    /// unlesbar ist ein Fehler.
    enum Entry {
        case empty
        case value(Double)
        case unreadable
    }

    static func entry(_ text: String) -> Entry {
        if text.trimmingCharacters(in: .whitespaces).isEmpty { return .empty }
        return Format.number(text).map(Entry.value) ?? .unreadable
    }

    /// Warum sich aus dem Entwurf keine Eingabe für den Kern machen lässt.
    struct Unreadable: Error {
        let reason: String
    }

    /// Liest ein Feld: leer ist „nicht angegeben“, unlesbar ein Fehler mit
    /// dem Namen des Felds.
    static func read(_ label: String, _ text: String) throws -> Double? {
        switch entry(text) {
        case .empty: return nil
        case .value(let value): return value
        case .unreadable: throw Unreadable(reason: "\(label): „\(text)“ ist keine Zahl.")
        }
    }

    /// Liest ein Feld, das nicht leer sein darf.
    static func require(_ label: String, _ text: String) throws -> Double {
        guard let value = try read(label, text) else {
            throw Unreadable(reason: "\(label) fehlt.")
        }
        return value
    }

    /// Die Eingabe für den Kern. Was sich nicht als Zahl lesen lässt, wird
    /// nicht gedeutet.
    func input() throws -> AircraftInput {
        let plate = registration.trimmingCharacters(in: .whitespaces)
        return try AircraftInput(
            name: name,
            registration: plate.isEmpty ? nil : plate,
            kind: kind,
            cruiseSpeed: Self.read("Reisegeschwindigkeit", cruise),
            fuelFlowLph: Self.read("Verbrauch", fuelFlow),
            usableFuelL: Self.read("Tankinhalt", usableFuel),
            // Ohne Angabe keine Reserve: Das ist dann eine Eingabe, kein
            // Versehen, und steht im Profil.
            reserveMin: Self.read("Reserve", reserve) ?? 0,
            speedUnit: unit,
            climbRateFpm: Self.read("Steigrate", climbRate),
            climbSpeed: Self.read("Geschwindigkeit im Steigflug", climbSpeed),
            climbFuelFlowLph: Self.read("Verbrauch im Steigflug", climbFlow),
            descentRateFpm: Self.read("Sinkrate", descentRate),
            descentSpeed: Self.read("Geschwindigkeit im Sinkflug", descentSpeed),
            descentFuelFlowLph: Self.read("Verbrauch im Sinkflug", descentFlow),
            taxiFuelL: Self.read("Kraftstoff fürs Rollen", taxiFuel),
            stallSpeed: Self.read("Überziehgeschwindigkeit", stallSpeed),
            loadSheet: hasSheet ? sheet.input() : nil
        )
    }
}

/// Die Seite „Flugzeug“ (UX-021): ein Flugzeug anlegen oder ändern. Ob die
/// Werte brauchbar sind, sagt der Kern; lehnt er sie ab, steht sein Grund
/// oben auf der Seite. Beladeblatt und Checklisten sind eigene Seiten, von
/// denen „Zurück“ hierher führt; was hier eingegeben ist, bleibt dabei
/// stehen.
struct AircraftEditPage: View {
    @Bindable var model: AppModel
    let frame: PageFrameView
    /// Die Kennung im Kern; `nil` für ein neues Flugzeug.
    let aircraftId: UInt64?
    @State private var problem: String?
    /// Das Feld, in dem die Schreibmarke steht.
    @FocusState private var focus: Field?
    /// Die Eingabe, zu der eine Lücke im Flugplan geführt hat (FPL-002):
    /// Sie ist kurz hervorgehoben.
    @State private var arrived: EntryJump<AircraftEntryKind>?

    /// Ein Feld der Seite: eines, zu dem eine Lücke im Flugplan führen
    /// kann, oder ein anderes mit seiner Beschriftung.
    private enum Field: Hashable {
        case entry(AircraftEntryKind)
        case other(String)
    }

    private var draft: Binding<AircraftDraft> {
        Binding(
            get: { model.aircraftEdit?.value ?? AircraftDraft() },
            set: { model.aircraftEdit?.value = $0 }
        )
    }

    private var unitLabel: String { draft.wrappedValue.unit == .knots ? "kt" : "km/h" }

    var body: some View {
        PageScaffold(model: model, title: frame.title, subtitle: frame.subtitle, back: { model.pageBack() }) { wide in
            ScrollViewReader { proxy in
                PageColumns(wide: wide) {
                    notes
                    identity
                    handbook
                    climb
                } right: {
                    taxi
                    loadSheet
                    checklists
                }
                // Eine Lücke im Flugplan hat hierher geführt: zur Eingabe
                // rollen, sie kurz hervorheben, die Schreibmarke
                // hineinsetzen.
                .onChange(of: model.aircraftJump, initial: true) { _, jump in
                    guard let jump else { return }
                    model.aircraftJump = nil
                    arrived = jump
                    Task {
                        // Erst wenn die Seite zu sehen ist.
                        try? await Task.sleep(for: .milliseconds(300))
                        withAnimation(.easeOut(duration: 0.25)) {
                            proxy.scrollTo(jump.entry, anchor: .center)
                        }
                        try? await Task.sleep(for: .milliseconds(350))
                        focus = .entry(jump.entry)
                        try? await Task.sleep(for: .seconds(2))
                        if arrived == jump { arrived = nil }
                    }
                }
            }
        } primary: {
            PrimaryButton(label: frame.primary ?? Design.words.save, symbol: "checkmark") { save() }
        }
        .discardGuard(model, dirty: model.aircraftEdit?.dirty ?? false) { model.aircraftEdit = nil }
        .onAppear { model.beginAircraftEdit(aircraftId) }
    }

    /// Der Grund, aus dem der Kern die Angaben ablehnt, und der Hinweis
    /// auf Eingaben von einem früheren Besuch der Seite. Beides steht oben,
    /// wo es auch mit offener Tastatur zu sehen ist.
    @ViewBuilder
    private var notes: some View {
        if let problem {
            Section {
                Label(problem, systemImage: "exclamationmark.triangle.fill")
                    .font(.subheadline.weight(.semibold))
                    .listRowBackground(Design.caution.opacity(0.35))
            }
        }
        if model.aircraftEdit?.resumed == true {
            ResumedNote { model.aircraftEdit?.reset() }
        }
    }

    private var identity: some View {
        Section {
            TextField("Name, z.B. DA 40 vom Verein", text: draft.name)
                .autocorrectionDisabled()
            TextField("Kennzeichen (freiwillig)", text: draft.registration)
                .textInputAutocapitalization(.characters)
                .autocorrectionDisabled()
                .focused($focus, equals: .entry(.registration))
                .id(AircraftEntryKind.registration)
                .listRowBackground(arrived?.entry == .registration ? Design.selectedRow : nil)
            Picker("Art", selection: draft.kind) {
                Text("Keine Angabe").tag(AircraftKindView?.none)
                Text("Motorflugzeug").tag(AircraftKindView?.some(.aeroplane))
                Text("UL").tag(AircraftKindView?.some(.microlight))
                Text("Motorsegler").tag(AircraftKindView?.some(.motorGlider))
            }
        } header: {
            Text("Flugzeug")
        }
    }

    private var handbook: some View {
        Section {
            Picker("Fahrtmesser", selection: draft.unit) {
                Text("kt").tag(SpeedUnitView.knots)
                Text("km/h").tag(SpeedUnitView.kilometersPerHour)
            }
            .pickerStyle(.segmented)
            number("Reisegeschwindigkeit (TAS)", draft.cruise, unitLabel, entry: .cruiseSpeed)
            number("Verbrauch im Reiseflug", draft.fuelFlow, "l/h", entry: .fuelFlow)
            number("Ausfliegbarer Tankinhalt", draft.usableFuel, "l")
            number("Reserve", draft.reserve, "min")
        } header: {
            Text("Werte aus dem Flughandbuch")
        } footer: {
            Text("Außer dem Namen ist jede Angabe freiwillig. Ohne Reisegeschwindigkeit gibt es kein Navlog, ohne Verbrauch keinen Kraftstoff, ohne Tankinhalt keine Vorgabe „voller Tank“. Die App liefert keine Werte mit und prüft deine nicht gegen das Flughandbuch. Die Einheit des Fahrtmessers gilt für alle Geschwindigkeiten zu diesem Flugzeug.")
        }
    }

    private var climb: some View {
        Section {
            number("Steigrate", draft.climbRate, "ft/min")
            number("Geschwindigkeit im Steigflug (TAS)", draft.climbSpeed, unitLabel)
            number("Verbrauch im Steigflug", draft.climbFlow, "l/h")
            number("Sinkrate", draft.descentRate, "ft/min")
            number("Geschwindigkeit im Sinkflug (TAS)", draft.descentSpeed, unitLabel)
            number("Verbrauch im Sinkflug", draft.descentFlow, "l/h")
        } header: {
            Text("Steig- und Sinkflug")
        } footer: {
            Text("Mit einer Steigrate rechnet das Navlog den Steigflug vom Startplatz auf die Reiseflughöhe ein, mit einer Sinkrate den Sinkflug zum Zielplatz; dafür braucht der Flug eine Flughöhe. Ohne Geschwindigkeit oder Verbrauch gelten die Werte des Reiseflugs. Nimm eine Steigrate, die dein Flugzeug voll beladen bis zur Reiseflughöhe im Mittel sicher erreicht: Sie gilt für den ganzen Steigflug.")
        }
    }

    private var taxi: some View {
        Section {
            number("Kraftstoff für Anlassen und Rollen", draft.taxiFuel, "l")
            number("Überziehgeschwindigkeit in Landestellung (VS0)", draft.stallSpeed, unitLabel)
        } header: {
            Text("Rollen und Überziehen")
        } footer: {
            Text("Der Kraftstoff fürs Rollen ist beim Abheben verbraucht und zählt zum Bedarf. Aus VS0 leitet die App ab, ab welcher Geschwindigkeit sie Abheben und Aufsetzen erkennt; ohne Angabe gelten feste Schwellen, die für ein langsames Flugzeug zu hoch sein können.")
        }
    }

    private var loadSheet: some View {
        Section {
            Toggle(Design.words.loadSheet, isOn: draft.hasSheet)
            if draft.wrappedValue.hasSheet {
                HStack(spacing: 10) {
                    Text(draft.wrappedValue.sheet.summary)
                        .font(.subheadline)
                        .foregroundStyle(.secondary)
                        .frame(maxWidth: .infinity, alignment: .leading)
                    WordButton("Ändern", prominent: true, spoken: "\(Design.words.loadSheet) ändern") {
                        model.openPage(.loadSheet)
                    }
                }
                .frame(minHeight: 56)
            }
        } header: {
            Text("Masse und Schwerpunkt")
        } footer: {
            Text("Mit dem Beladeblatt rechnet die App für jeden Flug Masse und Schwerpunkt: Leermasse und Schwerpunktlage aus dem Wägebericht, Stationen, Höchstmassen und Hüllkurve aus dem Flughandbuch. Die App liefert keine Zahlen mit und prüft deine nicht gegen das Flughandbuch.")
        }
    }

    /// Die Checklisten des Flugzeugs in ihrer Reihenfolge (CHK-001). Jede
    /// Zeile zeigt, was sich mit ihr tun lässt; was das ist, sagt der Kern.
    private var checklists: some View {
        Section {
            if let id = aircraftId {
                let lists = model.aircraft.first { $0.id == id }?.checklists ?? []
                if lists.isEmpty {
                    Text("Noch keine Checkliste. Die App bringt keine mit: Du schreibst deine aus dem Flughandbuch ab.")
                        .foregroundStyle(.secondary)
                }
                ForEach(Array(lists.enumerated()), id: \.element.id) { index, list in
                    ActionRow(offer: list.offer, name: list.name, perform: { perform($0, list, at: index, in: id) }) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(list.name)
                                .font(.headline)
                            Text("\(list.kind == .emergency ? "Notfall" : "Normal") · \(list.items.count) \(list.items.count == 1 ? "Punkt" : "Punkte")")
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                        }
                    }
                }
                HStack {
                    WordButton(Design.words.newChecklist, symbol: "plus") {
                        model.openPage(.checklistEdit(aircraft: id, checklist: nil))
                    }
                    Spacer(minLength: 0)
                }
            } else {
                Text("Checklisten lassen sich anlegen, sobald das Flugzeug gesichert ist.")
                    .foregroundStyle(.secondary)
            }
        } header: {
            Text(Design.words.checklists)
        } footer: {
            Text("Eigene Checklisten für dieses Flugzeug, abgeschrieben aus dem Flughandbuch. Jede Änderung an ihnen ist sofort gesichert, unabhängig von „\(Design.words.save)“ unten.")
        }
    }

    private func perform(_ action: RowActionKind, _ list: ChecklistView, at index: Int, in aircraft: UInt64) {
        switch action {
        case .edit: model.openPage(.checklistEdit(aircraft: aircraft, checklist: list.id))
        case .moveUp: model.moveChecklist(list.id, to: index - 1)
        case .moveDown: model.moveChecklist(list.id, to: index + 1)
        case .delete: model.deleteChecklist(list.id)
        case .open, .choose, .duplicate, .returnFlight: break
        }
    }

    private func number(
        _ label: String, _ text: Binding<String>, _ unit: String, entry: AircraftEntryKind? = nil
    ) -> some View {
        HStack(spacing: 8) {
            Text(label)
            Spacer()
            TextField("–", text: text)
                .focused($focus, equals: entry.map(Field.entry) ?? .other(label))
                .keyboardType(.decimalPad)
                .multilineTextAlignment(.trailing)
                .monospacedDigit()
                .font(.body.weight(.semibold))
                .padding(.horizontal, 8)
                .frame(width: 96, height: 44)
                .background(Color(uiColor: .tertiarySystemFill), in: RoundedRectangle(cornerRadius: 8))
                .accessibilityLabel(label)
            Text(unit)
                .foregroundStyle(.secondary)
                .frame(width: 58, alignment: .leading)
        }
        .id(entry.map(AnyHashable.init) ?? AnyHashable(label))
        .listRowBackground(entry != nil && arrived?.entry == entry ? Design.selectedRow : nil)
    }

    /// Gibt die Angaben an den Kern. Was sich nicht als Zahl lesen lässt,
    /// wird nicht gedeutet.
    private func save() {
        let current = draft.wrappedValue
        let input: AircraftInput
        do {
            input = try current.input()
        } catch let unreadable as AircraftDraft.Unreadable {
            problem = unreadable.reason
            return
        } catch {
            problem = Format.reason(error)
            return
        }
        let result = current.aircraftId.map { model.updateAircraft($0, input) } ?? model.createAircraft(input)
        switch result {
        case .success(let aircraft):
            // Ein neu angelegtes Flugzeug ist das, was der Pilot jetzt
            // fliegen will.
            if current.aircraftId == nil { model.chooseAircraft(aircraft.id) }
            model.aircraftEdit = nil
            model.refreshAircraft()
            model.pageBackNow()
        case .failure(let failure):
            problem = failure.reason.prefix(1).uppercased() + failure.reason.dropFirst() + "."
        }
    }
}

/// Der Hinweis auf Eingaben, die von einem früheren Besuch der Seite
/// stammen und nicht gesichert sind.
struct ResumedNote: View {
    let discard: () -> Void

    var body: some View {
        Section {
            Label("Nicht gesichert: Die Eingaben von vorhin stehen noch da.", systemImage: "pencil.circle.fill")
                .font(.subheadline.weight(.semibold))
            HStack {
                WordButton("Verwerfen", destructive: true, action: discard)
                Spacer(minLength: 0)
            }
        }
    }
}
