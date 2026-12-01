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
    /// Unterscheidet zwei Entwürfe für `sheet(item:)`.
    let id = UUID()

    init() {}

    init(_ aircraft: AircraftView) {
        aircraftId = aircraft.id
        name = aircraft.input.name
        registration = aircraft.input.registration ?? ""
        kind = aircraft.input.kind
        unit = aircraft.input.speedUnit
        cruise = Format.input(aircraft.input.cruiseSpeed)
        fuelFlow = Format.input(aircraft.input.fuelFlowLph)
        usableFuel = Format.input(aircraft.input.usableFuelL)
        reserve = Format.input(aircraft.input.reserveMin)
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
            }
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
                .frame(width: 44, alignment: .leading)
        }
    }

    /// Gibt die Angaben an den Kern. Was sich nicht als Zahl lesen lässt,
    /// wird nicht gedeutet.
    private func save() {
        var values: [Double?] = []
        for (label, text) in [
            ("Reisegeschwindigkeit", draft.cruise),
            ("Verbrauch", draft.fuelFlow),
            ("Tankinhalt", draft.usableFuel),
            ("Reserve", draft.reserve),
        ] {
            switch AircraftDraft.entry(text) {
            case .empty: values.append(nil)
            case .value(let value): values.append(value)
            case .unreadable:
                problem = "\(label): „\(text)“ ist keine Zahl."
                return
            }
        }
        let registration = draft.registration.trimmingCharacters(in: .whitespaces)
        let input = AircraftInput(
            name: draft.name,
            registration: registration.isEmpty ? nil : registration,
            kind: draft.kind,
            cruiseSpeed: values[0],
            fuelFlowLph: values[1],
            usableFuelL: values[2],
            // Ohne Angabe keine Reserve: Das ist dann eine Eingabe, kein
            // Versehen, und steht im Profil.
            reserveMin: values[3] ?? 0,
            speedUnit: draft.unit
        )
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
