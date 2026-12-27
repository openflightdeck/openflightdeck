import OFDCore
import SwiftUI

/// Das Beladeblatt eines Flugzeugs, solange es getippt wird (ACFT-006): alle
/// Zahlen als Text, in den Einheiten, in denen sie im Flughandbuch stehen.
struct LoadSheetDraft: Equatable {
    var massUnit: MassUnitView = .kilograms
    var armUnit: ArmUnitView = .meters
    var emptyMass = ""
    var emptyArm = ""
    var maxTakeoff = ""
    var maxLanding = ""
    var maxZeroFuel = ""
    var stations: [Station] = []
    var fuelArm = ""
    var density = ""
    var envelope: [Point] = []

    /// Eine Station: ein Ort im Flugzeug, an dem Zuladung liegt.
    struct Station: Identifiable, Equatable {
        let id = UUID()
        /// Die Kennung im Kern; 0 für eine neue Station.
        var coreId: UInt32 = 0
        var name = ""
        var arm = ""
        var maxMass = ""
    }

    /// Ein Punkt der Hüllkurve.
    struct Point: Identifiable, Equatable {
        let id = UUID()
        var arm = ""
        var mass = ""
    }

    init() {}

    init(_ input: LoadSheetInput) {
        massUnit = input.massUnit
        armUnit = input.armUnit
        emptyMass = Format.exact(input.emptyMass)
        emptyArm = Format.exact(input.emptyArm)
        maxTakeoff = Format.exact(input.maxTakeoffMass)
        maxLanding = Format.exact(input.maxLandingMass)
        maxZeroFuel = Format.exact(input.maxZeroFuelMass)
        stations = input.stations.map {
            Station(coreId: $0.id, name: $0.name, arm: Format.exact($0.arm), maxMass: Format.exact($0.maxMass))
        }
        fuelArm = Format.exact(input.fuelArm)
        density = Format.exact(input.fuelDensityKgPerL)
        envelope = input.envelope.map { Point(arm: Format.exact($0.arm), mass: Format.exact($0.mass)) }
    }

    var massLabel: String { massUnit == .kilograms ? "kg" : "lb" }

    var armLabel: String {
        switch armUnit {
        case .meters: "m"
        case .millimeters: "mm"
        case .inches: "in"
        }
    }

    /// Was davon schon eingetragen ist, in einer Zeile.
    var summary: String {
        var parts: [String] = []
        if !emptyMass.trimmingCharacters(in: .whitespaces).isEmpty { parts.append("leer \(emptyMass) \(massLabel)") }
        parts.append("\(stations.count) \(stations.count == 1 ? "Station" : "Stationen")")
        parts.append(envelope.isEmpty ? "ohne Hüllkurve" : "Hüllkurve mit \(envelope.count) Punkten")
        return parts.joined(separator: " · ")
    }

    /// Die Eingabe für den Kern. Was sich nicht als Zahl lesen lässt, wird
    /// nicht gedeutet.
    func input() throws -> LoadSheetInput {
        try LoadSheetInput(
            massUnit: massUnit,
            armUnit: armUnit,
            emptyMass: AircraftDraft.require("Leermasse", emptyMass),
            emptyArm: AircraftDraft.require("Schwerpunktlage der Leermasse", emptyArm),
            maxTakeoffMass: AircraftDraft.require("Höchstzulässige Abflugmasse", maxTakeoff),
            maxLandingMass: AircraftDraft.read("Höchstzulässige Landemasse", maxLanding),
            maxZeroFuelMass: AircraftDraft.read("Höchstzulässige Masse ohne Kraftstoff", maxZeroFuel),
            stations: stations.enumerated().map { index, station in
                let title = station.name.trimmingCharacters(in: .whitespaces).isEmpty
                    ? "Station \(index + 1)"
                    : station.name
                return try LoadStationInput(
                    id: station.coreId,
                    name: station.name,
                    arm: AircraftDraft.require("Hebelarm von „\(title)“", station.arm),
                    maxMass: AircraftDraft.read("Höchstlast von „\(title)“", station.maxMass)
                )
            },
            fuelArm: AircraftDraft.read("Hebelarm des Kraftstoffs", fuelArm),
            fuelDensityKgPerL: AircraftDraft.read("Dichte des Kraftstoffs", density),
            envelope: envelope.enumerated().map { index, point in
                try EnvelopePointInput(
                    arm: AircraftDraft.require("Schwerpunktlage von Punkt \(index + 1) der Hüllkurve", point.arm),
                    mass: AircraftDraft.require("Masse von Punkt \(index + 1) der Hüllkurve", point.mass)
                )
            }
        )
    }
}

/// Die Seite „Beladeblatt“ (UX-021): Einheiten, Leermasse, Höchstmassen,
/// Stationen, Kraftstoff und die Hüllkurve. Sie liegt über der Seite
/// „Flugzeug“ und ändert deren Eingabe; „Übernehmen“ führt mit den Zahlen
/// dorthin zurück, „Zurück“ ohne sie. Geprüft wird beim Sichern des
/// Flugzeugs im Kern.
struct LoadSheetPage: View {
    @Bindable var model: AppModel
    let frame: PageFrameView
    /// Das Beladeblatt, wie es beim Öffnen der Seite war.
    @State private var before: LoadSheetDraft?
    @State private var problem: String?

    private var sheet: Binding<LoadSheetDraft> {
        Binding(
            get: { model.aircraftEdit?.value.sheet ?? LoadSheetDraft() },
            set: { model.aircraftEdit?.value.sheet = $0 }
        )
    }

    private var dirty: Bool {
        guard let before else { return false }
        return sheet.wrappedValue != before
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
                units
                masses
                fuel
            } right: {
                stations
                envelope
            }
        } primary: {
            PrimaryButton(label: frame.primary ?? "Übernehmen", symbol: "checkmark") { apply() }
        }
        .discardGuard(model, dirty: dirty) {
            if let before { model.aircraftEdit?.value.sheet = before }
        }
        .onAppear {
            if before == nil { before = model.aircraftEdit?.value.sheet }
        }
    }

    /// Führt mit den Zahlen zurück zum Flugzeug. Was sich nicht als Zahl
    /// lesen lässt, steht vorher mit dem Namen des Felds da.
    private func apply() {
        do {
            _ = try sheet.wrappedValue.input()
        } catch let unreadable as AircraftDraft.Unreadable {
            problem = unreadable.reason
            return
        } catch {
            problem = Format.reason(error)
            return
        }
        model.pageBackNow()
    }

    private var units: some View {
        Section {
            Picker("Massen in", selection: sheet.massUnit) {
                Text("kg").tag(MassUnitView.kilograms)
                Text("lb").tag(MassUnitView.pounds)
            }
            .pickerStyle(.segmented)
            Picker("Hebelarme in", selection: sheet.armUnit) {
                Text("m").tag(ArmUnitView.meters)
                Text("mm").tag(ArmUnitView.millimeters)
                Text("in").tag(ArmUnitView.inches)
            }
            .pickerStyle(.segmented)
        } header: {
            Text("Einheiten wie im Flughandbuch")
        } footer: {
            Text("Die Einheiten gelten für alle Zahlen dieses Beladeblatts und für die Beladung im Flug. Ein Wechsel rechnet eingegebene Zahlen nicht um.")
        }
    }

    private var masses: some View {
        let draft = sheet.wrappedValue
        return Section {
            NumberRow(label: "Leermasse", text: sheet.emptyMass, unit: draft.massLabel)
            NumberRow(label: "Schwerpunktlage der Leermasse", text: sheet.emptyArm, unit: draft.armLabel, signed: true)
            NumberRow(label: "Höchstzulässige Abflugmasse", text: sheet.maxTakeoff, unit: draft.massLabel)
            NumberRow(label: "Höchstzulässige Landemasse", text: sheet.maxLanding, unit: draft.massLabel)
            NumberRow(label: "Höchstzulässige Masse ohne Kraftstoff", text: sheet.maxZeroFuel, unit: draft.massLabel)
        } header: {
            Text("Massen")
        } footer: {
            Text("Leermasse und ihre Schwerpunktlage stehen im Wägebericht des Flugzeugs, nicht im Musterhandbuch. Landemasse und Masse ohne Kraftstoff nur, wenn das Flughandbuch eigene Grenzen nennt.")
        }
    }

    private var stations: some View {
        let draft = sheet.wrappedValue
        return Section {
            ForEach(sheet.stations) { $station in
                VStack(alignment: .leading, spacing: 6) {
                    HStack(spacing: 8) {
                        TextField("Name, z.B. Pilot und Fluggast", text: $station.name)
                            .autocorrectionDisabled()
                            .font(.headline)
                            .frame(minHeight: 44)
                        removeButton(station.name.isEmpty ? "Station entfernen" : "Station \(station.name) entfernen") {
                            let id = station.id
                            sheet.wrappedValue.stations.removeAll { $0.id == id }
                        }
                    }
                    NumberRow(label: "Hebelarm", text: $station.arm, unit: draft.armLabel, signed: true)
                    NumberRow(label: "Höchstlast (freiwillig)", text: $station.maxMass, unit: draft.massLabel)
                }
            }
            .onDelete { sheet.wrappedValue.stations.remove(atOffsets: $0) }
            .onMove { sheet.wrappedValue.stations.move(fromOffsets: $0, toOffset: $1) }
            Button {
                sheet.wrappedValue.stations.append(.init())
            } label: {
                Label("Station hinzufügen", systemImage: "plus.circle.fill")
                    .frame(minHeight: 44)
            }
        } header: {
            Text("Stationen")
        } footer: {
            Text("Jeder Ort, an dem Zuladung liegt: Sitze, Gepäckfach. Was im Flug an einer Station liegt, gibst du beim Planen ein.")
        }
    }

    private var fuel: some View {
        Section {
            NumberRow(label: "Hebelarm des Kraftstoffs", text: sheet.fuelArm, unit: sheet.wrappedValue.armLabel, signed: true)
            NumberRow(label: "Dichte", text: sheet.density, unit: "kg/l")
        } header: {
            Text("Kraftstoff")
        } footer: {
            Text("Avgas wiegt etwa 0,72 kg/l, Super etwa 0,75 kg/l, Kerosin etwa 0,80 kg/l. Ohne Hebelarm und Dichte gibt es kein Urteil zu Masse und Schwerpunkt.")
        }
    }

    private var envelope: some View {
        let draft = sheet.wrappedValue
        return Section {
            ForEach(sheet.envelope) { $point in
                HStack(spacing: 8) {
                    PlainNumberField(text: $point.arm, signed: true)
                        .accessibilityLabel("Schwerpunktlage")
                    Text(draft.armLabel)
                        .foregroundStyle(.secondary)
                        .frame(width: 36, alignment: .leading)
                    Spacer(minLength: 8)
                    PlainNumberField(text: $point.mass)
                        .accessibilityLabel("Masse")
                    Text(draft.massLabel)
                        .foregroundStyle(.secondary)
                        .frame(width: 36, alignment: .leading)
                    removeButton("Punkt der Hüllkurve entfernen") {
                        let id = point.id
                        sheet.wrappedValue.envelope.removeAll { $0.id == id }
                    }
                }
            }
            .onDelete { sheet.wrappedValue.envelope.remove(atOffsets: $0) }
            .onMove { sheet.wrappedValue.envelope.move(fromOffsets: $0, toOffset: $1) }
            Button {
                sheet.wrappedValue.envelope.append(.init())
            } label: {
                Label("Punkt hinzufügen", systemImage: "plus.circle.fill")
                    .frame(minHeight: 44)
            }
        } header: {
            Text("Hüllkurve: Schwerpunktlage und Masse")
        } footer: {
            Text("Die Eckpunkte des zulässigen Bereichs aus dem Diagramm im Flughandbuch, der Reihe nach einmal außen herum, mindestens drei. Ohne Hüllkurve prüft die App nur die Massen und sagt das dazu. Reihenfolge: Zeile halten und ziehen.")
        }
    }
}

extension LoadSheetPage {
    /// Der sichtbare Knopf zum Entfernen einer Zeile; Wischen bleibt die
    /// Abkürzung dazu.
    fileprivate func removeButton(_ spoken: String, action: @escaping () -> Void) -> some View {
        Button(role: .destructive, action: action) {
            Image(systemName: "trash")
                .frame(width: 44, height: 44)
                .contentShape(Rectangle())
        }
        .buttonStyle(.borderless)
        .accessibilityLabel(spoken)
    }
}

/// Eine Zeile mit Beschriftung, Zahlenfeld und Einheit.
struct NumberRow: View {
    let label: String
    @Binding var text: String
    let unit: String
    /// Ob die Zahl ein Vorzeichen haben kann, wie ein Hebelarm vor dem
    /// Bezugspunkt. Die Zifferntastatur hat kein Minus.
    var signed = false

    var body: some View {
        HStack(spacing: 8) {
            Text(label)
            Spacer()
            PlainNumberField(text: $text, signed: signed)
                .accessibilityLabel(label)
            Text(unit)
                .foregroundStyle(.secondary)
                .frame(width: 52, alignment: .leading)
        }
    }
}

/// Ein Zahlenfeld. Was sich nicht als Zahl lesen lässt, ist rot umrandet.
struct PlainNumberField: View {
    @Binding var text: String
    var signed = false

    private var unreadable: Bool {
        !text.trimmingCharacters(in: .whitespaces).isEmpty && Format.number(text) == nil
    }

    var body: some View {
        TextField("–", text: $text)
            .keyboardType(signed ? .numbersAndPunctuation : .decimalPad)
            .autocorrectionDisabled()
            .multilineTextAlignment(.trailing)
            .monospacedDigit()
            .font(.body.weight(.semibold))
            .padding(.horizontal, 8)
            .frame(width: 104, height: 44)
            .background(Color(uiColor: .tertiarySystemFill), in: RoundedRectangle(cornerRadius: 8))
            .overlay {
                RoundedRectangle(cornerRadius: 8)
                    .stroke(Color.red, lineWidth: unreadable ? 2 : 0)
            }
    }
}
