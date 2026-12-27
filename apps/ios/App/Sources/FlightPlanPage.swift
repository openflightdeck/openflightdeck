import OFDCore
import SwiftUI
import UIKit

/// Die Seite „Flugplan“ (FPL-001, UX-021): je Etappe die Felder des
/// ICAO-Formulars, was noch fehlt, und die fertige Meldung. Zusammengestellt
/// hat ihn der Kern. Aufgeben kann die App ihn nicht; der Pilot hält hier
/// fest, ob er aufgegeben und bestätigt ist.
///
/// Was fehlt, steht zweimal da (FPL-002): als Satz über den Feldern und an
/// jedem Feld, dem es fehlt, mit dem Namen der Angabe. Ein Tipp auf eines
/// von beiden führt dorthin, wo sie eingetragen wird. Wohin, sagt der Kern:
/// zu einer Eingabe auf dieser Seite, in einen Schritt der Planung oder zu
/// den Angaben des Flugzeugs.
///
/// Unten rechts kopiert „Meldung kopieren“ die Meldung der ersten Etappe,
/// die noch nicht aufgegeben ist. Bei einem Flug mit einer Etappe steht der
/// Knopf nur dort; bei mehreren hat ihn auch jede Etappe. Wer die Seite verlässt, gibt dem Kern, was
/// in den Feldern steht; lehnt er etwas ab, bleibt die Seite offen und sagt
/// warum.
struct FlightPlanPage: View {
    let model: AppModel
    let frame: PageFrameView
    @State private var guardId = UUID()
    @State private var plan: FlightPlanScreenView?
    @State private var persons = ""
    @State private var alternates = ""
    @State private var remarks = ""
    @State private var pilotName = ""
    @State private var pilotPhone = ""
    @State private var aircraft = Self.noAircraftData
    @State private var problem: String?
    /// Die Etappe, deren Meldung zuletzt kopiert wurde.
    @State private var copied: UInt32?
    /// Die Eingabe, in der die Schreibmarke steht.
    @FocusState private var focus: FplFieldKind?
    /// Die Eingabe, zu der ein Tipp auf eine Lücke geführt hat.
    @State private var jump: EntryJump<FplFieldKind>?
    /// Die Eingabe, die danach kurz hervorgehoben ist.
    @State private var arrived: FplFieldKind?

    private static let noAircraftData = FplAircraftInput(
        typeDesignator: "", typeName: "", wake: "L", equipment: "", surveillance: "", colour: "",
        radioUhf: false, radioVhf: false, radioElt: false,
        survivalPolar: false, survivalDesert: false, survivalMaritime: false, survivalJungle: false,
        jacketsLight: false, jacketsFluorescein: false, jacketsUhf: false, jacketsVhf: false
    )

    var body: some View {
        PageScaffold(model: model, title: frame.title, subtitle: frame.subtitle, back: { model.pageBack() }) { wide in
            ScrollViewReader { proxy in
            PageColumns(wide: wide) {
                if let plan {
                    if let problem {
                        Section {
                            Label(problem, systemImage: "exclamationmark.triangle.fill")
                                .font(.subheadline.weight(.semibold))
                                .listRowBackground(Design.caution.opacity(0.35))
                        }
                    }
                    if plan.stages.isEmpty {
                        Section {
                            Text("Ohne Route gibt es keinen Flug, zu dem ein Flugplan zusammenzustellen wäre.")
                                .foregroundStyle(.secondary)
                        }
                    }
                    ForEach(plan.stages, id: \.stage) { stage in
                        stageSection(stage, alone: plan.stages.count == 1)
                    }
                    hintsSection(plan)
                }
            } right: {
                if let plan {
                    detailsSection
                    pilotSection
                    aircraftSection(plan)
                    Section {
                        HStack {
                            WordButton("Angaben übernehmen") { apply() }
                            Spacer(minLength: 0)
                        }
                    } footer: {
                        Text("Die Meldung links rechnet der Kern mit den Angaben neu. Auch die Eingabetaste und „Zurück“ übernehmen sie.")
                    }
                }
            }
            // Eine fertige Eingabe geht gleich an den Kern, damit die Lücke
            // links verschwindet: mit der Eingabetaste, und wenn die
            // Schreibmarke das Feld verlässt und in kein anderes geht.
            .onSubmit { apply() }
            .onChange(of: focus) { old, new in
                if old != nil, new == nil { apply() }
            }
            // Ein Tipp auf eine Lücke: zur Eingabe rollen, sie kurz
            // hervorheben und die Schreibmarke hineinsetzen. Im Hochformat
            // stehen die Eingaben unter den Feldern des Formulars.
            .onChange(of: jump) { _, wanted in
                guard let wanted else { return }
                arrived = wanted.entry
                withAnimation(.easeOut(duration: 0.25)) {
                    proxy.scrollTo(wanted.entry, anchor: .center)
                }
                Task {
                    // Erst rollen, dann die Tastatur: Eine Zeile, die noch
                    // nicht zu sehen ist, nimmt die Schreibmarke nicht an.
                    try? await Task.sleep(for: .milliseconds(350))
                    focus = wanted.entry
                    try? await Task.sleep(for: .seconds(3))
                    if jump == wanted { arrived = nil }
                }
            }
            }
        } primary: {
            if let label = frame.primary {
                let stage = copyStage
                PrimaryButton(
                    label: stage != nil && copied == stage?.stage ? "Kopiert" : label,
                    symbol: stage != nil && copied == stage?.stage ? "checkmark" : "doc.on.doc",
                    enabled: stage != nil,
                    spoken: stage == nil ? "\(label), die Meldung gibt es, sobald nichts mehr fehlt" : nil
                ) {
                    copy()
                }
            }
        }
        .onAppear {
            load()
            // Was getippt ist, soll nicht verloren gehen: Wer die Seite
            // verlässt, gibt es dem Kern. Lehnt er etwas ab, bleibt die
            // Seite offen und sagt warum.
            model.setPageGuard(guardId) { _ in apply() }
        }
        .onDisappear { model.clearPageGuard(guardId) }
    }

    /// Die Etappe, deren Meldung der Knopf unten rechts kopiert: die
    /// erste, die noch nicht aufgegeben ist oder sich seither geändert
    /// hat, sonst die erste mit einer Meldung.
    private var copyStage: StageFlightPlanView? {
        let ready = (plan?.stages ?? []).filter { $0.message != nil }
        return ready.first { $0.filing == "not-filed" || $0.filing == "changed" } ?? ready.first
    }

    /// Kopiert die Meldung. Vorher bekommt der Kern, was in den Feldern
    /// steht, damit die Meldung dazu passt.
    private func copy() {
        guard apply(), let stage = copyStage, let message = stage.message else { return }
        UIPasteboard.general.string = message
        copied = stage.stage
    }

    // MARK: Etappe

    private func stageSection(_ stage: StageFlightPlanView, alone: Bool) -> some View {
        Section {
            // Was fehlt, als Satz mit dem wirklichen Grund; darunter klein,
            // wohin der Tipp führt.
            ForEach(stage.warnings, id: \.code) { note in
                Button {
                    resolve(stage, note)
                } label: {
                    HStack(spacing: 10) {
                        Image(systemName: "exclamationmark.triangle.fill")
                            .font(.subheadline.weight(.semibold))
                            .frame(width: 28, alignment: .leading)
                        VStack(alignment: .leading, spacing: 2) {
                            Text(note.text)
                                .font(.subheadline.weight(.semibold))
                            Text(note.place)
                                .font(.caption)
                        }
                        .multilineTextAlignment(.leading)
                        Spacer(minLength: 8)
                        Image(systemName: "chevron.right")
                            .font(.subheadline.weight(.bold))
                    }
                    .frame(minHeight: 44)
                    .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .listRowBackground(Design.caution.opacity(0.35))
                .accessibilityElement(children: .ignore)
                .accessibilityLabel("\(note.text). \(Self.spoken(note.place))")
                .accessibilityAddTraits(.isButton)
            }
            ForEach(stage.items, id: \.number) { item in
                // Die Lücken dieses Felds, wie die Etappe sie nennt.
                let gaps = item.missing.compactMap { code in stage.notes.first { $0.code == code } }
                HStack(alignment: .firstTextBaseline, spacing: 10) {
                    Text(item.number)
                        .font(.subheadline.weight(.bold))
                        .monospacedDigit()
                        .frame(width: 28, alignment: .leading)
                    Text(item.label)
                        .font(.subheadline)
                    Spacer(minLength: 8)
                    VStack(alignment: .trailing, spacing: 0) {
                        if let value = item.value {
                            Text(value)
                                .font(.subheadline.monospaced())
                                .multilineTextAlignment(.trailing)
                                // Feld 19 ist lang: Es bricht um, statt abzuschneiden.
                                .lineLimit(nil)
                                .fixedSize(horizontal: false, vertical: true)
                                .textSelection(.enabled)
                        } else if gaps.isEmpty {
                            // Ein Feld ohne Inhalt, zu dem der Kern keine
                            // Lücke nennt: Dann steht wenigstens das Wort da.
                            Text("fehlt")
                                .font(.subheadline.monospaced().weight(.bold))
                                .foregroundStyle(Color.red)
                        }
                        // Ein Feld kann einen Inhalt und trotzdem eine Lücke
                        // haben (Feld 18 ohne Datum des Flugs), und in Feld
                        // 19 fehlen oft mehrere Angaben.
                        ForEach(gaps, id: \.code) { gap in
                            gapLine(stage, gap)
                        }
                    }
                }
            }
            if let message = stage.message {
                Text(message)
                    .font(.footnote.monospaced())
                    .textSelection(.enabled)
                    .padding(.vertical, 4)
                HStack(spacing: 10) {
                    // Bei einer Etappe steht „Meldung kopieren“ nur einmal:
                    // unten rechts.
                    if !alone {
                        WordButton(
                            copied == stage.stage ? "Kopiert" : Design.words.copyMessage,
                            symbol: copied == stage.stage ? "checkmark" : "doc.on.doc",
                            spoken: "\(Design.words.copyMessage), Etappe \(stage.stage + 1)"
                        ) {
                            UIPasteboard.general.string = message
                            copied = stage.stage
                        }
                    }
                    ShareLink(item: message) {
                        WordLabel(label: Design.words.share, symbol: "square.and.arrow.up")
                    }
                    .buttonStyle(.plain)
                    Spacer(minLength: 0)
                }
            } else {
                Text("Die Meldung gibt es, sobald nichts mehr fehlt.")
                    .font(.subheadline)
                    .foregroundStyle(.secondary)
            }
            filingRows(stage)
        } header: {
            Text(alone ? "\(stage.from) → \(stage.to)" : "Etappe \(stage.stage + 1): \(stage.from) → \(stage.to)")
        } footer: {
            if let time = stage.offBlockUnixS {
                Text("Abflugzeit im Flugplan: \(Format.utcDayAndClock(time)). Das ist die geplante Abflugzeit dieser Etappe.")
            }
        }
    }

    /// Eine Angabe, die einem Feld fehlt: „fehlt“ in Rot, daneben der Name
    /// der Angabe, darunter klein, wo sie eingetragen wird, rechts der
    /// Pfeil. Die ganze Zeile nimmt den Tipp an.
    private func gapLine(_ stage: StageFlightPlanView, _ gap: FplGapView) -> some View {
        Button {
            resolve(stage, gap)
        } label: {
            HStack(spacing: 8) {
                VStack(alignment: .trailing, spacing: 1) {
                    HStack(alignment: .firstTextBaseline, spacing: 5) {
                        Text("fehlt:")
                            .font(.subheadline.weight(.bold))
                            .foregroundStyle(Color.red)
                        Text(gap.subject)
                            .font(.subheadline.weight(.semibold))
                    }
                    Text(gap.place)
                        .font(.caption2)
                        .foregroundStyle(.secondary)
                }
                .multilineTextAlignment(.trailing)
                Image(systemName: "chevron.right")
                    .font(.footnote.weight(.bold))
                    .foregroundStyle(.secondary)
            }
            .frame(minHeight: 44)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(gap.subject) fehlt. \(Self.spoken(gap.place))")
        .accessibilityAddTraits(.isButton)
    }

    /// Der Ort einer Eingabe, wie VoiceOver ihn sagt: ohne die
    /// Anführungszeichen um den Namen des Schritts.
    private static func spoken(_ place: String) -> String {
        place.filter { !"„“\"".contains($0) }
    }

    /// Führt von einer Lücke zu ihrer Eingabe. Vorher bekommt der Kern, was
    /// in den Feldern steht; lehnt er etwas ab, bleibt alles, wie es ist.
    /// Wohin es geht, entscheidet der Kern.
    private func resolve(_ stage: StageFlightPlanView, _ gap: FplGapView) {
        focus = nil
        guard apply() else { return }
        // Was eben übernommen wurde, kann die Lücke schon geschlossen haben.
        guard plan?.stages.first(where: { $0.stage == stage.stage })?.notes.contains(where: { $0.code == gap.code }) == true else {
            return
        }
        switch model.resolveFlightPlanGap(stage: stage.stage, gap: gap.code) {
        case .success(.field(let field)):
            jump = EntryJump(entry: field)
        case .success:
            // Planung oder Angaben des Flugzeugs: Der Kern hat die Seite
            // geschlossen oder eine andere darübergelegt.
            break
        case .failure(let rejected):
            problem = rejected.reason
        }
    }

    /// Was der Pilot zum Aufgeben festgehalten hat, und die Schritte, die
    /// von da aus möglich sind.
    @ViewBuilder
    private func filingRows(_ stage: StageFlightPlanView) -> some View {
        Label(stage.filingText, systemImage: Self.filingSymbol(stage.filing))
            .font(.subheadline.weight(.semibold))
            .listRowBackground(stage.filing == "changed" ? Design.caution.opacity(0.35) : nil)
        // Nichts davon löscht etwas: Es sind Vermerke des Piloten, und
        // jeder lässt sich wieder ändern. Deshalb alle grau.
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 10) {
                filingButtons(stage)
                Spacer(minLength: 0)
            }
            VStack(alignment: .leading, spacing: 8) {
                filingButtons(stage)
            }
        }
    }

    @ViewBuilder
    private func filingButtons(_ stage: StageFlightPlanView) -> some View {
        if stage.filing == "not-filed" {
            WordButton("Als aufgegeben festhalten") { mark(stage, "filed") }
        }
        if stage.filing == "changed" {
            WordButton("Neu aufgegeben") { mark(stage, "filed") }
        }
        if stage.filing == "filed" {
            WordButton("Als bestätigt festhalten") { mark(stage, "acknowledged") }
        }
        if stage.filing != "not-filed" {
            WordButton("Doch nicht aufgegeben") { mark(stage, "not-filed") }
        }
    }

    private static func filingSymbol(_ filing: String) -> String {
        switch filing {
        case "filed": "paperplane.fill"
        case "acknowledged": "checkmark.seal.fill"
        case "changed": "exclamationmark.triangle.fill"
        default: "paperplane"
        }
    }

    // MARK: Angaben

    private var detailsSection: some View {
        Section {
            LabeledContent("Personen an Bord") {
                TextField("Zahl", text: $persons)
                    .keyboardType(.numberPad)
                    .multilineTextAlignment(.trailing)
                    .monospacedDigit()
                    .focused($focus, equals: .persons)
            }
            .entry(.persons, arrived)
            LabeledContent("Ausweichplätze") {
                TextField("z.B. EDDC", text: $alternates)
                    .textInputAutocapitalization(.characters)
                    .autocorrectionDisabled()
                    .multilineTextAlignment(.trailing)
                    .focused($focus, equals: .alternates)
            }
            .entry(.alternates, arrived)
            LabeledContent("Bemerkungen") {
                TextField("Feld 18, RMK", text: $remarks)
                    .autocorrectionDisabled()
                    .multilineTextAlignment(.trailing)
            }
        } header: {
            Text("Angaben zu diesem Flug")
        } footer: {
            Text("Ausweichplätze mit ICAO-Ortskennung, mehrere durch Leerzeichen getrennt. Route, Geschwindigkeit, Flughöhe, Flugzeit und Kraftstoff nimmt der Kern aus dem geplanten Flug.")
        }
    }

    private var pilotSection: some View {
        Section {
            LabeledContent("Name") {
                TextField("Verantwortlicher Pilot", text: $pilotName)
                    .autocorrectionDisabled()
                    .multilineTextAlignment(.trailing)
                    .focused($focus, equals: .pilotName)
            }
            .entry(.pilotName, arrived)
            LabeledContent("Telefon") {
                TextField("Erreichbar am Flugtag", text: $pilotPhone)
                    .keyboardType(.phonePad)
                    .multilineTextAlignment(.trailing)
            }
        } header: {
            Text("Pilot")
        } footer: {
            Text("Name und Telefonnummer gelten für alle Flüge. Sie bleiben auf dem Gerät und stehen nur in der Meldung, die du selbst aufgibst.")
        }
    }

    @ViewBuilder
    private func aircraftSection(_ plan: FlightPlanScreenView) -> some View {
        if plan.aircraftId == nil {
            Section("Flugzeug") {
                Text("Für den Flugplan muss ein Flugzeug gewählt sein: Kennzeichen, Muster und Ausrüstung kommen von ihm.")
                    .foregroundStyle(.secondary)
            }
        } else {
            Section {
                LabeledContent("ICAO-Typenbezeichnung") {
                    TextField("z.B. C172, sonst ZZZZ", text: $aircraft.typeDesignator)
                        .textInputAutocapitalization(.characters)
                        .autocorrectionDisabled()
                        .multilineTextAlignment(.trailing)
                        .focused($focus, equals: .typeDesignator)
                }
                .entry(.typeDesignator, arrived)
                LabeledContent("Muster in Worten, nur zu ZZZZ") {
                    TextField("Muster", text: $aircraft.typeName)
                        .autocorrectionDisabled()
                        .multilineTextAlignment(.trailing)
                        .focused($focus, equals: .typeName)
                }
                .entry(.typeName, arrived)
                Picker("Wirbelschleppenkategorie", selection: $aircraft.wake) {
                    Text("L (bis 7 t)").tag("L")
                    Text("M").tag("M")
                    Text("H").tag("H")
                    Text("J").tag("J")
                }
                LabeledContent("Feld 10a: Funk und Navigation") {
                    TextField("z.B. Y", text: $aircraft.equipment)
                        .textInputAutocapitalization(.characters)
                        .autocorrectionDisabled()
                        .multilineTextAlignment(.trailing)
                        .focused($focus, equals: .equipment)
                }
                .entry(.equipment, arrived)
                LabeledContent("Feld 10b: Transponder") {
                    TextField("z.B. S", text: $aircraft.surveillance)
                        .textInputAutocapitalization(.characters)
                        .autocorrectionDisabled()
                        .multilineTextAlignment(.trailing)
                        .focused($focus, equals: .surveillance)
                }
                .entry(.surveillance, arrived)
                LabeledContent("Farbe und Markierungen") {
                    TextField("z.B. Weiß mit rotem Streifen", text: $aircraft.colour)
                        .multilineTextAlignment(.trailing)
                        .focused($focus, equals: .colour)
                }
                .entry(.colour, arrived)
            } header: {
                Text("Flugzeug: \(plan.aircraftTitle ?? "")")
            } footer: {
                Text("Diese Angaben gehören zum Flugzeug und gelten für alle Flüge mit ihm. Welche Buchstaben in Feld 10 stehen, sagt die Ausrüstungsliste des Flugzeugs.")
            }
            Section("Notausrüstung des Flugzeugs (Feld 19)") {
                Toggle("Notsender (ELT)", isOn: $aircraft.radioElt)
                Toggle("Notfunk VHF auf 121,5 MHz", isOn: $aircraft.radioVhf)
                Toggle("Notfunk UHF auf 243,0 MHz", isOn: $aircraft.radioUhf)
                Toggle("Überlebensausrüstung See", isOn: $aircraft.survivalMaritime)
                Toggle("Überlebensausrüstung Polar", isOn: $aircraft.survivalPolar)
                Toggle("Überlebensausrüstung Wüste", isOn: $aircraft.survivalDesert)
                Toggle("Überlebensausrüstung Dschungel", isOn: $aircraft.survivalJungle)
                Toggle("Schwimmwesten mit Licht", isOn: $aircraft.jacketsLight)
                Toggle("Schwimmwesten mit Fluoreszein", isOn: $aircraft.jacketsFluorescein)
                Toggle("Schwimmwesten mit UHF-Funk", isOn: $aircraft.jacketsUhf)
                Toggle("Schwimmwesten mit VHF-Funk", isOn: $aircraft.jacketsVhf)
            }
        }
    }

    private func hintsSection(_ plan: FlightPlanScreenView) -> some View {
        Section {
            Text(plan.required
                ? "Nach dem, was die App sieht, ist für diesen Flug ein Flugplan Pflicht."
                : "Die App sieht keinen Grund, aus dem ein Flugplan Pflicht wäre. Das heißt nicht, dass keiner nötig ist: Sie prüft nur Staatsgrenze und Nacht.")
                .font(.subheadline.weight(.semibold))
            ForEach(plan.hints, id: \.self) { hint in
                Text(hint)
                    .font(.subheadline)
            }
            if let url = URL(string: plan.portalUrl) {
                HStack {
                    Link(destination: url) {
                        WordLabel(label: "AIS-Portal der DFS öffnen", symbol: "safari")
                    }
                    .buttonStyle(.plain)
                    Spacer(minLength: 0)
                }
            }
        } header: {
            Text("Aufgeben")
        } footer: {
            Text("Die App prüft die Meldung nicht gegen die Regeln der Flugberatung. Ob der Flugplan angenommen ist, sagt nur die Flugberatung.")
        }
    }

    // MARK: Schritte

    /// Holt den Flugplan vom Kern und füllt die Felder mit dem, was er hält.
    private func load() {
        plan = model.flightPlan()
        guard let plan else { return }
        persons = plan.persons.map(String.init) ?? ""
        alternates = plan.alternates.joined(separator: " ")
        remarks = plan.remarks
        pilotName = plan.pilotName
        pilotPhone = plan.pilotPhone
        aircraft = plan.aircraft ?? Self.noAircraftData
    }

    /// Gibt dem Kern, was sich in den Feldern geändert hat. `false`, wenn er
    /// etwas ablehnt; der Grund steht dann oben auf der Seite.
    @discardableResult
    private func apply() -> Bool {
        guard let plan else { return true }
        problem = nil
        if let id = plan.aircraftId, aircraft != (plan.aircraft ?? Self.noAircraftData) {
            // Sind alle Felder wieder leer, nimmt das die Angaben zurück.
            let data = aircraft == Self.noAircraftData ? nil : aircraft
            if case .failure(let rejected) = model.setAircraftFlightPlan(id, data) {
                problem = rejected.reason
                return false
            }
        }
        let name = pilotName.trimmingCharacters(in: .whitespaces)
        let phone = pilotPhone.trimmingCharacters(in: .whitespaces)
        if name != plan.pilotName || phone != plan.pilotPhone {
            if case .failure(let rejected) = model.setPilot(name: name, phone: phone) {
                problem = rejected.reason
                return false
            }
        }
        let personsText = persons.trimmingCharacters(in: .whitespaces)
        let count = UInt16(personsText)
        if !personsText.isEmpty, count == nil {
            problem = "Personen an Bord ist eine ganze Zahl, oder das Feld bleibt leer."
            return false
        }
        let places = alternates
            .split(whereSeparator: { $0 == " " || $0 == "," || $0 == ";" })
            .map(String.init)
        let note = remarks.trimmingCharacters(in: .whitespaces)
        if count != plan.persons || places != plan.alternates || note != plan.remarks {
            if case .failure(let rejected) = model.setFlightPlanDetails(persons: count, alternates: places, remarks: note) {
                problem = rejected.reason
                return false
            }
        }
        load()
        return true
    }

    /// Hält den Stand des Aufgebens für eine Etappe fest.
    private func mark(_ stage: StageFlightPlanView, _ mark: String) {
        guard apply() else { return }
        switch model.markFlightPlan(stage: stage.stage, mark: mark) {
        case .success: load()
        case .failure(let rejected): problem = rejected.reason
        }
    }
}

private extension View {
    /// Eine Eingabe, zu der eine Lücke führen kann (FPL-002): Die Seite
    /// findet die Zeile unter ihrer Kennung, und kurz nach der Ankunft ist
    /// sie hervorgehoben.
    func entry(_ kind: FplFieldKind, _ arrived: FplFieldKind?) -> some View {
        id(kind)
            .listRowBackground(arrived == kind ? Design.selectedRow : nil)
    }
}
