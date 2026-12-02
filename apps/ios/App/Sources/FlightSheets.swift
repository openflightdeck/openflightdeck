import OFDCore
import SwiftUI

/// Die Liste der Flugzeuge: Ein Tipp wählt das Flugzeug für den offenen
/// Flug. Jeder Pilot legt sein Flugzeug selbst an; mitgelieferte Zahlen gibt
/// es nicht (ACFT-001).
struct AircraftSheet: View {
    let model: AppModel
    @Environment(\.dismiss) private var dismiss
    @State private var editing: AircraftDraft?

    private var selected: UInt64? { model.route?.flight.aircraft?.id }

    var body: some View {
        NavigationStack {
            List {
                Section {
                    if model.aircraft.isEmpty {
                        Text("Noch kein Flugzeug angelegt. Die App bringt keine Zahlen für bestimmte Muster mit: Du trägst die Werte deines Flugzeugs aus dem Flughandbuch ein.")
                            .foregroundStyle(.secondary)
                    }
                    ForEach(model.aircraft, id: \.id) { aircraft in
                        Button {
                            model.chooseAircraft(aircraft.id)
                            dismiss()
                        } label: {
                            AircraftRow(aircraft: aircraft, selected: aircraft.id == selected)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                            Button(role: .destructive) {
                                model.deleteAircraft(aircraft.id)
                            } label: {
                                Label("Löschen", systemImage: "trash")
                            }
                            Button {
                                model.duplicateAircraft(aircraft.id)
                            } label: {
                                Label("Duplizieren", systemImage: "plus.square.on.square")
                            }
                            Button {
                                editing = AircraftDraft(aircraft)
                            } label: {
                                Label("Ändern", systemImage: "pencil")
                            }
                            .tint(.accentColor)
                        }
                    }
                } footer: {
                    if !model.aircraft.isEmpty {
                        Text("Tippen wählt das Flugzeug für diesen Flug. Ändern, duplizieren und löschen: Zeile nach links wischen.")
                    }
                }
                Section {
                    Button {
                        editing = AircraftDraft()
                    } label: {
                        Label("Flugzeug anlegen", systemImage: "plus.circle.fill")
                            .font(.headline)
                            .frame(minHeight: 48)
                    }
                    if selected != nil {
                        Button(role: .destructive) {
                            model.chooseAircraft(nil)
                            dismiss()
                        } label: {
                            Label("Ohne Flugzeug planen", systemImage: "airplane.circle")
                                .frame(minHeight: 48)
                        }
                    }
                }
            }
            .navigationTitle("Flugzeuge")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen") { dismiss() }
                }
            }
            .sheet(item: $editing) { draft in
                AircraftEditor(model: model, draft: draft) { saved in
                    // Ein neu angelegtes Flugzeug ist das, was der Pilot
                    // jetzt fliegen will.
                    if draft.aircraftId == nil { model.chooseAircraft(saved.id) }
                }
                .pageSized()
            }
        }
    }
}

private struct AircraftRow: View {
    let aircraft: AircraftView
    let selected: Bool

    var body: some View {
        HStack(spacing: 12) {
            Image(systemName: selected ? "checkmark.circle.fill" : "circle")
                .font(.system(size: 24))
                .foregroundStyle(selected ? Color.accentColor : Color.secondary)
            VStack(alignment: .leading, spacing: 2) {
                Text(aircraft.title)
                    .font(.headline)
                Text(aircraft.summary.isEmpty ? "Noch keine Zahlen eingetragen" : aircraft.summary)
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
        .frame(minHeight: 56)
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(selected ? .isSelected : [])
    }
}

/// Die Angaben zu einem Flugzeug, solange sie getippt werden.
struct AircraftDraft: Identifiable {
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
    /// Unterscheidet zwei Entwürfe für `sheet(item:)`.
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

/// Ein Flugzeug anlegen oder ändern. Ob die Werte brauchbar sind, sagt der
/// Kern; lehnt er sie ab, steht sein Grund hier.
private struct AircraftEditor: View {
    let model: AppModel
    @State var draft: AircraftDraft
    let saved: (AircraftView) -> Void
    @Environment(\.dismiss) private var dismiss
    @State private var problem: String?

    private var unitLabel: String { draft.unit == .knots ? "kt" : "km/h" }

    var body: some View {
        NavigationStack {
            Form {
                Section {
                    TextField("Name, z.B. DA 40 vom Verein", text: $draft.name)
                        .autocorrectionDisabled()
                    TextField("Kennzeichen (freiwillig)", text: $draft.registration)
                        .textInputAutocapitalization(.characters)
                        .autocorrectionDisabled()
                    Picker("Art", selection: $draft.kind) {
                        Text("Keine Angabe").tag(AircraftKindView?.none)
                        Text("Motorflugzeug").tag(AircraftKindView?.some(.aeroplane))
                        Text("UL").tag(AircraftKindView?.some(.microlight))
                        Text("Motorsegler").tag(AircraftKindView?.some(.motorGlider))
                    }
                } header: {
                    Text("Flugzeug")
                }
                // Der Grund steht oben, wo er auch mit offener Tastatur zu
                // sehen ist.
                if let problem {
                    Section {
                        Label(problem, systemImage: "exclamationmark.triangle.fill")
                            .font(.subheadline.weight(.semibold))
                            .listRowBackground(Design.caution.opacity(0.35))
                    }
                }
                Section {
                    Picker("Fahrtmesser", selection: $draft.unit) {
                        Text("kt").tag(SpeedUnitView.knots)
                        Text("km/h").tag(SpeedUnitView.kilometersPerHour)
                    }
                    .pickerStyle(.segmented)
                    number("Reisegeschwindigkeit (TAS)", $draft.cruise, unitLabel)
                    number("Verbrauch im Reiseflug", $draft.fuelFlow, "l/h")
                    number("Ausfliegbarer Tankinhalt", $draft.usableFuel, "l")
                    number("Reserve", $draft.reserve, "min")
                } header: {
                    Text("Werte aus dem Flughandbuch")
                } footer: {
                    Text("Außer dem Namen ist jede Angabe freiwillig. Ohne Reisegeschwindigkeit gibt es kein Navlog, ohne Verbrauch keinen Kraftstoff, ohne Tankinhalt keine Vorgabe „voller Tank“. Die App liefert keine Werte mit und prüft deine nicht gegen das Flughandbuch. Die Einheit des Fahrtmessers gilt für alle Geschwindigkeiten zu diesem Flugzeug.")
                }
                Section {
                    number("Steigrate", $draft.climbRate, "ft/min")
                    number("Geschwindigkeit im Steigflug (TAS)", $draft.climbSpeed, unitLabel)
                    number("Verbrauch im Steigflug", $draft.climbFlow, "l/h")
                    number("Sinkrate", $draft.descentRate, "ft/min")
                    number("Geschwindigkeit im Sinkflug (TAS)", $draft.descentSpeed, unitLabel)
                    number("Verbrauch im Sinkflug", $draft.descentFlow, "l/h")
                } header: {
                    Text("Steig- und Sinkflug")
                } footer: {
                    Text("Mit einer Steigrate rechnet das Navlog den Steigflug vom Startplatz auf die Reiseflughöhe ein, mit einer Sinkrate den Sinkflug zum Zielplatz; dafür braucht der Flug eine Flughöhe. Ohne Geschwindigkeit oder Verbrauch gelten die Werte des Reiseflugs. Nimm eine Steigrate, die dein Flugzeug voll beladen bis zur Reiseflughöhe im Mittel sicher erreicht: Sie gilt für den ganzen Steigflug.")
                }
                Section {
                    number("Kraftstoff für Anlassen und Rollen", $draft.taxiFuel, "l")
                    number("Überziehgeschwindigkeit in Landestellung (VS0)", $draft.stallSpeed, unitLabel)
                } header: {
                    Text("Rollen und Überziehen")
                } footer: {
                    Text("Der Kraftstoff fürs Rollen ist beim Abheben verbraucht und zählt zum Bedarf. Aus VS0 leitet die App ab, ab welcher Geschwindigkeit sie Abheben und Aufsetzen erkennt; ohne Angabe gelten feste Schwellen, die für ein langsames Flugzeug zu hoch sein können.")
                }
                Section {
                    Toggle("Beladeblatt", isOn: $draft.hasSheet)
                    if draft.hasSheet {
                        NavigationLink {
                            LoadSheetEditor(sheet: $draft.sheet)
                        } label: {
                            VStack(alignment: .leading, spacing: 2) {
                                Text("Beladeblatt bearbeiten")
                                Text(draft.sheet.summary)
                                    .font(.subheadline)
                                    .foregroundStyle(.secondary)
                            }
                            .frame(minHeight: 48)
                        }
                    }
                } header: {
                    Text("Masse und Schwerpunkt")
                } footer: {
                    Text("Mit dem Beladeblatt rechnet die App für jeden Flug Masse und Schwerpunkt: Leermasse und Schwerpunktlage aus dem Wägebericht, Stationen, Höchstmassen und Hüllkurve aus dem Flughandbuch. Die App liefert keine Zahlen mit und prüft deine nicht gegen das Flughandbuch.")
                }
                Section {
                    if let id = draft.aircraftId {
                        NavigationLink {
                            ChecklistManager(model: model, aircraftId: id)
                        } label: {
                            LabeledContent("Checklisten") {
                                Text(checklistSummary(id))
                            }
                            .frame(minHeight: 48)
                        }
                    } else {
                        Text("Checklisten lassen sich anlegen, sobald das Flugzeug gesichert ist.")
                            .foregroundStyle(.secondary)
                    }
                } header: {
                    Text("Checklisten")
                } footer: {
                    Text("Eigene Checklisten für dieses Flugzeug, abgeschrieben aus dem Flughandbuch. Sie sind sofort gesichert, unabhängig von „Sichern“ oben.")
                }
            }
            .scrollDismissesKeyboard(.interactively)
            .navigationTitle(draft.aircraftId == nil ? "Flugzeug anlegen" : "Flugzeug ändern")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Abbrechen") { dismiss() }
                }
                ToolbarItem(placement: .confirmationAction) {
                    Button("Sichern") { save() }
                        .fontWeight(.bold)
                }
            }
        }
    }

    private func number(_ label: String, _ text: Binding<String>, _ unit: String) -> some View {
        HStack(spacing: 8) {
            Text(label)
            Spacer()
            TextField("–", text: text)
                .keyboardType(.decimalPad)
                .multilineTextAlignment(.trailing)
                .monospacedDigit()
                .font(.body.weight(.semibold))
                .padding(.horizontal, 8)
                .frame(width: 96, height: 44)
                .background(Color(uiColor: .tertiarySystemFill), in: RoundedRectangle(cornerRadius: 8))
            Text(unit)
                .foregroundStyle(.secondary)
                .frame(width: 58, alignment: .leading)
        }
    }

    /// Wie viele Checklisten das Flugzeug hat.
    private func checklistSummary(_ id: UInt64) -> String {
        let count = model.aircraft.first { $0.id == id }?.checklists.count ?? 0
        return count == 0 ? "noch keine" : "\(count)"
    }

    /// Gibt die Angaben an den Kern. Was sich nicht als Zahl lesen lässt,
    /// wird nicht gedeutet.
    private func save() {
        let input: AircraftInput
        do {
            input = try draft.input()
        } catch let unreadable as AircraftDraft.Unreadable {
            problem = unreadable.reason
            return
        } catch {
            problem = Format.reason(error)
            return
        }
        let result = draft.aircraftId.map { model.updateAircraft($0, input) } ?? model.createAircraft(input)
        switch result {
        case .success(let aircraft):
            saved(aircraft)
            dismiss()
        case .failure(let failure):
            problem = failure.reason.prefix(1).uppercased() + failure.reason.dropFirst() + "."
        }
    }
}

/// Die Liste „Meine Flüge“: geplante und geflogene Flüge. Ein Tipp öffnet
/// einen Flug; „Noch einmal fliegen“ und „Rückflug“ legen eine Kopie an
/// (PLN-006).
struct FlightsSheet: View {
    let model: AppModel
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        NavigationStack {
            List {
                Section {
                    ForEach(model.flights, id: \.id) { flight in
                        Button {
                            model.openFlight(flight.id)
                            dismiss()
                        } label: {
                            FlightRow(flight: flight)
                                .contentShape(Rectangle())
                        }
                        .buttonStyle(.plain)
                        .swipeActions(edge: .trailing, allowsFullSwipe: false) {
                            Button(role: .destructive) {
                                model.deleteFlight(flight.id)
                            } label: {
                                Label("Löschen", systemImage: "trash")
                            }
                        }
                        .swipeActions(edge: .leading, allowsFullSwipe: false) {
                            Button {
                                model.returnFlight(flight.id)
                                dismiss()
                            } label: {
                                Label("Rückflug", systemImage: "arrow.uturn.left")
                            }
                            .tint(.accentColor)
                            Button {
                                model.duplicateFlight(flight.id)
                                dismiss()
                            } label: {
                                Label("Noch einmal", systemImage: "arrow.clockwise")
                            }
                            .tint(.green)
                        }
                    }
                } footer: {
                    Text("Tippen öffnet den Flug. Nach rechts wischen: „Noch einmal fliegen“ oder „Rückflug“ legt eine Kopie an, mit Flugzeug, Route, Höhe und Reserve; Abflugzeit, Kraftstoff und Wind gehören zum Tag und bleiben leer. Nach links wischen: löschen.")
                }
                Section {
                    Button {
                        model.newFlight()
                        dismiss()
                    } label: {
                        Label("Neuer Flug", systemImage: "plus.circle.fill")
                            .font(.headline)
                            .frame(minHeight: 48)
                    }
                } footer: {
                    Text("Ein neuer Flug nimmt das zuletzt gewählte Flugzeug.")
                }
            }
            .navigationTitle("Meine Flüge")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("Schließen") { dismiss() }
                }
            }
            .onAppear { model.refreshFlights() }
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
                .foregroundStyle(flight.current ? Color.accentColor : Color.secondary)
            VStack(alignment: .leading, spacing: 2) {
                HStack(alignment: .firstTextBaseline) {
                    Text(flight.title)
                        .font(.headline)
                    if flight.current {
                        Text("offen")
                            .font(.caption.weight(.bold))
                            .padding(.horizontal, 6)
                            .padding(.vertical, 2)
                            .foregroundStyle(.white)
                            .background(Color.accentColor, in: Capsule())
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
        .frame(minHeight: 56)
        .accessibilityElement(children: .combine)
    }
}

extension View {
    /// Ein Blatt mit vielen Feldern bekommt auf dem iPad die Größe einer
    /// Seite statt der eines Formulars (ab iOS 18; davor bleibt es, wie es
    /// ist). Das Flugzeug hat seit M9 so viele Angaben, dass im kleinen
    /// Blatt nur fünf bis sechs Zeilen auf einmal zu sehen waren.
    @ViewBuilder
    func pageSized() -> some View {
        if #available(iOS 18.0, *) {
            presentationSizing(.page)
        } else {
            self
        }
    }
}
