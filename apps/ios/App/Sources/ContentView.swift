import OFDCore
import SwiftUI

/// Der Bildschirm: die Karte, darüber der Umschalter zwischen den drei
/// Bereichen Planen, Fliegen und Nach dem Flug, und was der Bereich zeigt.
/// Was das ist, sagt der Kern; hier wird nur danach angeordnet.
struct ContentView: View {
    @Bindable var model: AppModel
    @State private var qnhText = ""

    private var phase: PhaseHud { model.hud.phase }
    private var content: PhaseContentView { model.hud.phase.content }

    var body: some View {
        ZStack {
            MapView(model: model, styleVersion: model.styleVersion)
                .ignoresSafeArea()

            VStack(alignment: .leading, spacing: Design.gap) {
                // Der Umschalter steht in jedem Bereich an derselben Stelle.
                HStack(spacing: Design.gap) {
                    PhaseSwitcher(phase: phase.phase) { model.setPhase($0) }
                    if model.hud.simulating && !content.dataBar {
                        SimulationBadge()
                    }
                    Spacer(minLength: 0)
                }
                HStack(alignment: .top, spacing: Design.gap) {
                    if model.showsPlan && content.navlog {
                        PlanPanel(model: model)
                            .frame(width: Design.planWidth)
                            .transition(.move(edge: .leading).combined(with: .opacity))
                    }
                    if content.flightSummary {
                        FlightSummaryPanel(phase: phase) {
                            model.refreshLogbook()
                            model.showsLogbook = true
                        }
                            .frame(width: Design.planWidth)
                            .transition(.move(edge: .leading).combined(with: .opacity))
                    }
                    // Oben und unten sind getrennt angeordnet: Wird es eng,
                    // überdecken sie sich in der Mitte, statt einander aus
                    // dem Bildschirm zu schieben.
                    ZStack {
                        VStack(spacing: Design.gap) {
                            HStack(alignment: .top, spacing: Design.gap) {
                                VStack(alignment: .leading, spacing: Design.gap) {
                                    if content.dataBar {
                                        DataBar(hud: model.hud) {
                                            qnhText = model.hud.qnh == "–" ? "" : model.hud.qnh
                                            model.asksQnh = true
                                        }
                                    }
                                    if content.guidance, let guidance = model.hud.guidance {
                                        GuidanceBar(guidance: guidance) { model.endDirectTo() }
                                    }
                                    if content.nextZone, let zone = model.hud.nextZone {
                                        NextZoneBar(zone: zone) {
                                            // Ein Tipp zeigt den Luftraum
                                            // auf der Karte (PLN-009).
                                            if let source = zone.source, let record = zone.recordId {
                                                model.focus(.airspace(source: source, recordId: record))
                                            }
                                        }
                                        // Unter der Zeile „bis zum Ziel“.
                                        .padding(.top, model.hud.guidance?.remaining == nil ? 0 : 18)
                                    }
                                    if let focus = model.hud.focus {
                                        FocusChip(title: focus) { model.clearFocus() }
                                    }
                                }
                                Spacer(minLength: 0)
                            }
                            Notices(hud: model.hud, content: content) { model.forgetSilentReceiver() }
                            // Warnungen gibt es in jedem Bereich.
                            AlertBanners(alerts: model.hud.alerts) { model.acknowledge($0) }
                            Spacer(minLength: 0)
                        }
                        VStack(spacing: Design.gap) {
                            Spacer(minLength: 0)
                            HStack(alignment: .bottom, spacing: Design.gap) {
                                VStack(alignment: .leading, spacing: Design.gap) {
                                    // Unten links, wo es die Karte um das
                                    // Flugzeug nicht verdeckt.
                                    if phase.offerEnd {
                                        EndFlightButton { model.setPhase(.debrief) }
                                            .transition(.move(edge: .bottom).combined(with: .opacity))
                                    }
                                    DataFooter(hud: model.hud, silentReceiverShownAbove: content.positionNotice)
                                    if model.showsProfile && content.profile {
                                        ProfilePanel(profile: model.profile, problem: model.profileProblem) {
                                            model.showsProfile = false
                                        }
                                        .transition(.move(edge: .bottom).combined(with: .opacity))
                                    }
                                }
                                if !(model.showsProfile && content.profile) { Spacer(minLength: 0) }
                                Controls(model: model, content: content)
                            }
                        }
                    }
                }
            }
            .padding(Design.gap)
            .animation(.easeOut(duration: 0.2), value: model.showsPlan)
            .animation(.easeOut(duration: 0.2), value: model.showsProfile)
            .animation(.easeOut(duration: 0.2), value: phase.phase)
            .animation(.easeOut(duration: 0.2), value: phase.offerEnd)
        }
        .sheet(isPresented: $model.showsData) {
            DataScreen(model: model)
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
        .sheet(isPresented: $model.showsNotams) {
            NotamSheet(model: model)
                .pageSized()
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
        .sheet(isPresented: $model.showsAircraft) {
            AircraftSheet(model: model)
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
        .sheet(isPresented: $model.showsFlights) {
            FlightsSheet(model: model)
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
        .sheet(isPresented: $model.showsChecklists) {
            ChecklistsSheet(model: model)
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
        .sheet(isPresented: $model.showsFlightPlan) {
            FlightPlanSheet(model: model)
                .pageSized()
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
        .sheet(isPresented: $model.showsLogbook) {
            LogbookSheet(model: model)
                .pageSized()
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
        .sheet(item: $model.nearest) { list in
            NearestSheet(model: model, list: list)
                .presentationBackground(Color(uiColor: .systemBackground))
        }
        .sheet(item: $model.airport) { airport in
            AirportSheet(model: model, airport: airport)
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
        .sheet(item: inspectionBinding) { inspection in
            InspectionSheet(model: model, inspection: inspection.view)
                .presentationDetents([.fraction(0.4), .large])
                .presentationBackgroundInteraction(.enabled(upThrough: .fraction(0.4)))
                // Deckend, damit die Karte nicht durch den Text scheint.
                .presentationBackground(Color(uiColor: .systemBackground))
        }
        .alert("Hinweis", isPresented: messageBinding) {
            Button("OK") { model.message = nil }
        } message: {
            Text(model.message ?? "")
        }
        // Aus dem Bereich Fliegen heraus fragt die App nach, solange sich
        // das Flugzeug bewegt. Ob das so ist, sagt der Kern.
        .alert("Das Flugzeug bewegt sich", isPresented: confirmBinding, presenting: model.phaseToConfirm) { wanted in
            if wanted == .debrief {
                Button("Flug jetzt beenden", role: .destructive) { model.confirmPhase(.debrief) }
            } else {
                Button("Zu Planen wechseln") { model.confirmPhase(wanted) }
            }
            Button("Abbrechen", role: .cancel) { model.phaseToConfirm = nil }
        } message: { wanted in
            Text(wanted == .debrief
                ? "„Flug beenden“ schließt die Zeiten des Flugs mit dem jetzigen Stand ab. Was danach kommt, zählt nicht mehr dazu."
                : "Warnungen und die Zeiten des Flugs laufen weiter. Datenleiste, nächster Wegpunkt und nächste Zone stehen aber nur im Bereich Fliegen.")
        }
        .alert("QNH", isPresented: $model.asksQnh) {
            TextField("hPa", text: $qnhText)
                .keyboardType(.numberPad)
            Button("Setzen") {
                if let value = Format.number(qnhText), (800...1100).contains(value) {
                    model.setQnh(value)
                } else {
                    model.message = "Das QNH liegt zwischen 800 und 1100 hPa."
                }
            }
            Button("Zurücknehmen", role: .destructive) { model.setQnh(nil) }
            Button("Abbrechen", role: .cancel) {}
        } message: {
            Text(qnhMessage)
        }
    }

    /// Was die Eingabe des QNH erklärt, und woher das jetzige stammt, wenn
    /// es nicht eingegeben ist (WX-008).
    private var qnhMessage: String {
        var text = "In Hektopascal. Es gilt für die Warnungen, die nächste Zone und das Profil, wo Grenzen als Flugfläche angegeben sind."
        if model.hud.qnhStation != nil, let source = model.hud.qnhSource {
            text += " Jetzt gilt \(model.hud.qnh) hPa \(source). Eine Eingabe geht vor."
        } else if model.hud.qnh != "–" {
            text += " „Zurücknehmen“ lässt wieder das QNH der nächsten Wetterstation gelten, wenn es eine in der Nähe gibt."
        }
        return text
    }

    /// Die Auskunft als Blatt; schließt der Pilot es, verschwindet auch die
    /// Marke von der Karte.
    private var inspectionBinding: Binding<IdentifiedInspection?> {
        Binding(
            get: { model.inspection.map(IdentifiedInspection.init) },
            set: { if $0 == nil { model.clearInspection() } }
        )
    }

    private var messageBinding: Binding<Bool> {
        Binding(get: { model.message != nil }, set: { if !$0 { model.message = nil } })
    }

    private var confirmBinding: Binding<Bool> {
        Binding(get: { model.phaseToConfirm != nil }, set: { if !$0 { model.phaseToConfirm = nil } })
    }
}

/// Der Umschalter zwischen den drei Bereichen. Er zeigt immer, in welchem
/// die App ist, und wechselt ihn von Hand (PHASE-001).
private struct PhaseSwitcher: View {
    let phase: PhaseKind
    let select: (PhaseKind) -> Void

    private static let phases: [(PhaseKind, String, String)] = [
        (.plan, "Planen", "map"),
        (.fly, "Fliegen", "airplane"),
        (.debrief, "Nach dem Flug", "flag.checkered"),
    ]

    var body: some View {
        HStack(spacing: 4) {
            ForEach(Self.phases, id: \.0) { kind, label, symbol in
                Button { select(kind) } label: {
                    Label(label, systemImage: symbol)
                        .font(.system(size: 17, weight: .bold))
                        .lineLimit(1)
                        .padding(.horizontal, 14)
                        .frame(minWidth: Design.touch, minHeight: 50)
                        .foregroundStyle(kind == phase ? Color.white : Color.primary)
                        .background(
                            kind == phase ? AnyShapeStyle(Color.accentColor) : AnyShapeStyle(.clear),
                            in: RoundedRectangle(cornerRadius: 12)
                        )
                        .contentShape(Rectangle())
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Bereich \(label)")
                .accessibilityAddTraits(kind == phase ? .isSelected : [])
            }
        }
        .padding(4)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
    }
}

/// Der Hinweis, dass die Position aus der Simulation stammt, in den
/// Bereichen ohne Datenleiste.
private struct SimulationBadge: View {
    var body: some View {
        Text("SIMULATION")
            .font(.system(size: 17, weight: .heavy))
            .padding(.horizontal, 12)
            .frame(minHeight: 50)
            .foregroundStyle(.black)
            .background(Design.caution, in: RoundedRectangle(cornerRadius: 12))
    }
}

/// Die Zeile „Nächste Zone“ (PHASE-008): der nächste Luftraum auf dem Kurs,
/// in dem etwas zu tun ist, mit Zeit bis zum Eintritt, Rufname und
/// Frequenz; sonst der FIS-Sektor. Was dasteht, formuliert der Kern.
private struct NextZoneBar: View {
    let zone: NextZoneView
    /// Zeigt den Luftraum der Zeile auf der Karte.
    let show: () -> Void

    private var label: String {
        switch zone.kind {
        case .ahead: "NÄCHSTE ZONE"
        case .inside: "ZONE"
        case .fis, .unknown: "FIS"
        case .destination: "ZIELPLATZ"
        }
    }

    var body: some View {
        Button(action: show) {
            VStack(alignment: .leading, spacing: 4) {
                line
                // Kurz vor dem Ziel: Pisten und Platzhöhe.
                if let detail = zone.detail {
                    Text(detail)
                        .font(.system(size: 17, weight: .semibold, design: .rounded))
                        .monospacedDigit()
                        .lineLimit(2)
                        .minimumScaleFactor(0.7)
                }
            }
            .padding(.horizontal, 18)
            .padding(.vertical, 8)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityElement(children: .combine)
        .accessibilityHint(zone.origin.map { "Quelle: \($0)" } ?? "")
    }

    private var line: some View {
        HStack(alignment: .firstTextBaseline, spacing: 18) {
            VStack(alignment: .leading, spacing: 1) {
                Text(label)
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(.secondary)
                Text(zone.headline)
                    .font(.system(size: 22, weight: .bold, design: .rounded))
                    .monospacedDigit()
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
            }
            if let contact = zone.contact {
                VStack(alignment: .leading, spacing: 1) {
                    Text(zone.hasFrequency ? "RUFEN" : "FREQUENZ")
                        .font(.system(size: 13, weight: .semibold))
                        .foregroundStyle(.secondary)
                    Text(contact)
                        .font(.system(size: 22, weight: .semibold, design: .rounded))
                        .monospacedDigit()
                        .foregroundStyle(zone.hasFrequency ? Color.primary : Color.secondary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.6)
                }
            }
        }
    }
}

/// Was eine angetippte Zeile gerade auf der Karte hervorhebt, mit der
/// Möglichkeit, es zurückzunehmen (PLN-009).
private struct FocusChip: View {
    let title: String
    let clear: () -> Void

    var body: some View {
        Button(action: clear) {
            HStack(spacing: 8) {
                Image(systemName: "scope")
                Text(title)
                    .lineLimit(1)
                Image(systemName: "xmark.circle.fill")
                    .foregroundStyle(.secondary)
            }
            .font(.system(size: 17, weight: .semibold))
            .padding(.horizontal, 14)
            .frame(minHeight: 48)
            .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 14))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Hervorhebung \(title) zurücknehmen")
    }
}

/// „Flug beenden“: erscheint, wenn das Flugzeug nach einer Landung zwei
/// Minuten steht (PHASE-003). Erst der Tipp führt zu „Nach dem Flug“.
private struct EndFlightButton: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            Label("Flug beenden", systemImage: "flag.checkered")
                .font(.system(size: 24, weight: .heavy, design: .rounded))
                .padding(.horizontal, 28)
                .frame(minHeight: Design.primaryTouch)
                .foregroundStyle(.white)
                .background(Color.accentColor, in: RoundedRectangle(cornerRadius: 20))
        }
        .buttonStyle(.plain)
        .shadow(radius: 6, y: 2)
    }
}

/// Der Bereich „Nach dem Flug“ (PHASE-009): Flugzeit und Strecke des
/// beendeten Flugs. Logbuch und Track füllen ihn später.
private struct FlightSummaryPanel: View {
    let phase: PhaseHud
    /// Öffnet das Logbuch (LOG-001).
    let openLogbook: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text("Nach dem Flug")
                .font(.title2.weight(.bold))
            if let flight = phase.lastFlight {
                if flight.simulated {
                    Text("SIMULATION")
                        .font(.system(size: 15, weight: .heavy))
                        .padding(.horizontal, 10)
                        .padding(.vertical, 5)
                        .foregroundStyle(.black)
                        .background(Design.caution, in: RoundedRectangle(cornerRadius: 8))
                }
                HStack(alignment: .top, spacing: 24) {
                    value("FLUGZEIT", flight.flightTime, unit: "h")
                    value("STRECKE", flight.flown, unit: nil)
                }
                HStack(alignment: .top, spacing: 24) {
                    value("BLOCKZEIT", flight.blockTime, unit: "h")
                    value("LANDUNGEN", "\(flight.landings)", unit: nil)
                }
                Divider()
                VStack(alignment: .leading, spacing: 6) {
                    row("Losrollen", flight.offBlock)
                    row("Abheben", flight.takeoff)
                    row("Aufsetzen", flight.landing)
                    row("Stillstand", flight.onBlock)
                    row("Beendet", flight.ended)
                    row("Strecke mit Rollen", flight.moved)
                }
                if flight.takeoffUnseen {
                    Label("Das Abheben hat die App nicht gesehen. Flugzeit und Strecke zählen erst ab da, wo sie den Flug erkannt hat.", systemImage: "exclamationmark.triangle.fill")
                        .font(.subheadline.weight(.semibold))
                }
                Text("Gerechnet aus den Positionen des Empfängers, nicht gemessen. Für das Bordbuch zählt die Uhr im Cockpit.")
                    .font(.footnote)
                    .foregroundStyle(.secondary)
            } else {
                Text("Noch kein Flug. Sobald das Flugzeug rollt, wechselt die App nach Fliegen und zählt Block- und Flugzeit mit.")
                    .foregroundStyle(.secondary)
            }
            Button(action: openLogbook) {
                Label("Logbuch", systemImage: "book.closed")
                    .font(.headline)
                    .frame(maxWidth: .infinity, minHeight: 48)
            }
            .buttonStyle(.bordered)
            Text("Mit „Flug beenden“ schreibt die App den Flug ins Logbuch. Der geflogene Track kommt mit einem späteren Meilenstein hierher.")
                .font(.footnote)
                .foregroundStyle(.secondary)
        }
        .padding(20)
        .frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(uiColor: .systemGroupedBackground), in: RoundedRectangle(cornerRadius: 18))
        .shadow(radius: 8, y: 2)
    }

    private func value(_ label: String, _ text: String, unit: String?) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
            HStack(alignment: .firstTextBaseline, spacing: 4) {
                Text(text)
                    .font(.system(size: 34, weight: .bold, design: .rounded))
                    .monospacedDigit()
                if let unit {
                    Text(unit)
                        .font(.system(size: 17, weight: .semibold))
                        .foregroundStyle(.secondary)
                }
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    @ViewBuilder
    private func row(_ label: String, _ text: String?) -> some View {
        if let text {
            HStack {
                Text(label)
                Spacer()
                Text(text)
                    .monospacedDigit()
                    .foregroundStyle(.secondary)
            }
            .font(.subheadline)
        }
    }
}

/// Geschwindigkeit, Kurs und Höhe der eigenen Position.
private struct DataBar: View {
    let hud: Hud
    /// Öffnet die Eingabe des QNH: Im Flug gibt es die Spalte mit den
    /// Eingaben nicht.
    let setQnh: () -> Void

    var body: some View {
        // Neben der Spalte mit dem Navlog ist im Hochformat wenig Platz:
        // Dann stehen die Werte enger und ohne die Flugzeit da, statt
        // abgeschnitten zu werden.
        ViewThatFits(in: .horizontal) {
            bar(wide: true)
            bar(wide: false)
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 10)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
    }

    private func bar(wide: Bool) -> some View {
        HStack(spacing: wide ? 22 : 12) {
            value("GS", hud.groundSpeed, wide: wide)
            value("TRK", hud.track, wide: wide)
            // Höhe aus dem Satellitenempfänger, nicht vom Höhenmesser.
            value("ALT GPS", hud.altitude, wide: wide)
            // Das QNH, mit dem Grenzen als Flugfläche verglichen werden. Ist
            // es nicht eingegeben, steht die Station dabei, von der es
            // stammt (WX-008).
            Button(action: setQnh) {
                value(hud.qnhStation.map { "QNH \($0) ✎" } ?? "QNH ✎", hud.qnh, wide: wide)
                    .frame(minHeight: 48)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityLabel("QNH \(hud.qnh)\(hud.qnhSource.map { " \($0)" } ?? ""), ändern")
            // Die Flugzeit, sobald das Flugzeug in der Luft war.
            if wide, let flight = hud.phase.flight, flight.takeoff != nil || flight.airborne {
                value("FLUGZEIT", flight.flightTime, wide: wide)
            }
            // Ab dem Abheben: bis wann der Kraftstoff reicht (FUEL-002).
            // Gerechnet, nicht gemessen, und so bezeichnet.
            if wide, let fuel = hud.fuel {
                value("RESERVE AB · GER.", fuel.reserveAt, wide: wide)
                value("LEER · GERECHNET", fuel.dryAt, wide: wide)
            }
            if hud.simulating {
                // Wo der Platz nicht reicht, die Kurzform statt eines
                // abgeschnittenen Wortes.
                Text(wide ? "SIMULATION" : "SIM")
                    .fixedSize()
                    .font(.system(size: 17, weight: .heavy))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .foregroundStyle(.black)
                    .background(Design.caution, in: RoundedRectangle(cornerRadius: 8))
            }
        }
    }

    @ViewBuilder
    private func value(_ label: String, _ text: String, wide: Bool) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
                .lineLimit(1)
                .fixedSize()
            if wide {
                Text(text)
                    .font(.system(size: 28, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .lineLimit(1)
                    .fixedSize()
            } else {
                // Eng: Die Schrift wird kleiner, statt umzubrechen.
                Text(text)
                    .font(.system(size: 28, weight: .semibold, design: .rounded))
                    .monospacedDigit()
                    .lineLimit(1)
                    .minimumScaleFactor(0.4)
            }
        }
    }
}

/// Der nächste Wegpunkt mit Entfernung, Peilung und Flugzeit (FLT-005).
/// Bei einem Direct-To lässt es sich hier beenden.
private struct GuidanceBar: View {
    let guidance: GuidanceHud
    let end: () -> Void

    var body: some View {
        HStack(spacing: 18) {
            VStack(alignment: .leading, spacing: 1) {
                Text(guidance.directTo ? "DIRECT-TO" : guidance.targetIsLast ? "ZIEL" : "NÄCHSTER")
                    .font(.system(size: 13, weight: .semibold))
                    .foregroundStyle(.secondary)
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
                Text(guidance.target)
                    .font(.system(size: 26, weight: .bold, design: .rounded))
                    .foregroundStyle(Design.route)
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
            }
            value("DIST", guidance.distance)
            value("PEILUNG", guidance.bearing)
            value("ZEIT", guidance.time)
            if guidance.directTo {
                Button(action: end) {
                    Label(guidance.canResume ? "Zur Route" : "Beenden", systemImage: guidance.canResume ? "arrow.uturn.backward" : "xmark")
                        .font(.system(size: 16, weight: .semibold))
                        .padding(.horizontal, 12)
                        .frame(minHeight: 48)
                }
                .buttonStyle(.bordered)
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 8)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
        .overlay(alignment: .bottomLeading) {
            if let remaining = guidance.remaining {
                Text(remaining)
                    .font(.system(size: 13, weight: .semibold))
                    .monospacedDigit()
                    .padding(.horizontal, 10)
                    .padding(.vertical, 4)
                    .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 8))
                    .offset(y: 30)
            }
        }
    }

    private func value(_ label: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
            Text(text)
                .font(.system(size: 24, weight: .semibold, design: .rounded))
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.5)
        }
    }
}

/// Hinweise, die der Pilot sehen muss: keine Position, ungenaue Position,
/// fehlende oder veraltete Daten, ein verstummter Verkehrsempfänger.
private struct Notices: View {
    let hud: Hud
    let content: PhaseContentView
    /// Nimmt den Hinweis auf den stummen Empfänger weg.
    let forgetReceiver: () -> Void

    var body: some View {
        VStack(spacing: 8) {
            // Am Boden beim Planen ist eine fehlende Position der gewöhnliche
            // Zustand und keine rote Meldung wert (PHASE-006).
            if content.positionNotice {
                if let notice = hud.positionNotice {
                    banner(notice, symbol: "location.slash.fill", color: .red, text: .white)
                }
                if let note = hud.accuracyNote {
                    banner(note, symbol: "scope", color: Design.caution, text: .black)
                }
                if let note = hud.alertNotice {
                    banner(note, symbol: "bell.slash.fill", color: Design.caution, text: .black)
                }
                // Ein Empfänger, der nichts mehr sendet, zeigt auch keinen
                // Verkehr mehr: Das muss im Flug dastehen (TRF-005). Ein
                // Tipp nimmt den Hinweis weg, bis er sich wieder meldet.
                if let traffic = hud.traffic, !traffic.connected {
                    Button(action: forgetReceiver) {
                        banner(traffic.line, symbol: "antenna.radiowaves.left.and.right.slash", color: Design.caution, text: .black)
                    }
                    .buttonStyle(.plain)
                    .accessibilityHint("Tippen nimmt den Hinweis weg")
                }
            }
            ForEach(hud.dataNotices, id: \.self) { notice in
                banner(notice, symbol: "exclamationmark.triangle.fill", color: Design.caution, text: .black)
            }
        }
    }

    private func banner(_ text: String, symbol: String, color: Color, text textColor: Color) -> some View {
        Label(text, systemImage: symbol)
            .font(.system(size: 20, weight: .bold))
            .foregroundStyle(textColor)
            .padding(.horizontal, 18)
            .padding(.vertical, 10)
            .background(color, in: RoundedRectangle(cornerRadius: 12))
    }
}

/// Quelle und Stand der Daten: steht immer auf der Karte.
private struct DataFooter: View {
    let hud: Hud
    /// Ob ein stummer Verkehrsempfänger schon als Hinweis über der Karte
    /// steht; sonst nennt ihn diese Zeile.
    let silentReceiverShownAbove: Bool

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(hud.dataLabel)
                .font(.system(size: 14, weight: .semibold))
            if !hud.dataCredits.isEmpty {
                Text(hud.dataCredits)
                    .font(.system(size: 12))
            }
            // Wetter, Radar und Verkehr nennen Quelle und Alter in derselben
            // Zeile wie die übrigen Daten.
            if let weather = hud.weatherLabel {
                Text(weather)
                    .font(.system(size: 12))
            }
            if let notams = hud.notamLabel {
                Text(notams)
                    .font(.system(size: 12))
            }
            if let radar = hud.radar {
                Text("\(radar.label) · \(radar.attribution)")
                    .font(.system(size: 12, weight: .semibold))
            }
            if let traffic = hud.traffic, traffic.connected || !silentReceiverShownAbove {
                Text(traffic.line)
                    .font(.system(size: 12, weight: .semibold))
            }
            Text("Entwicklungsstand. Nicht für die Navigation.")
                .font(.system(size: 12, weight: .semibold))
        }
        .padding(.horizontal, 10)
        .padding(.vertical, 6)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 10))
    }
}

/// Die Schaltflächen am rechten Rand.
private struct Controls: View {
    let model: AppModel
    let content: PhaseContentView

    var body: some View {
        VStack(alignment: .trailing, spacing: Design.gap) {
            if content.dataAndSettings {
                MapButton(symbol: "square.stack.3d.up", label: "Daten") {
                    model.showsData = true
                }
            }
            if content.navlog {
                // Beim Planen die Route mit allen Eingaben, im Flug dieselbe
                // Spalte nur zum Lesen.
                MapButton(
                    symbol: "point.topleft.down.to.point.bottomright.curvepath",
                    label: content.routeEditing ? "Route" : "Navlog",
                    highlighted: model.showsPlan
                ) {
                    model.showsPlan.toggle()
                }
            }
            if content.profile {
                MapButton(symbol: "chart.xyaxis.line", label: "Profil", highlighted: model.showsProfile) {
                    model.showsProfile.toggle()
                }
            }
            // Die Checklisten des gewählten Flugzeugs (CHK-002). Die Taste
            // steht nur da, wenn es welche gibt.
            if let board = model.checklists, !board.lists.isEmpty {
                MapButton(symbol: "checklist", label: "Checkliste") {
                    model.showsChecklists = true
                }
            }
            // Das Niederschlagsradar liegt über der Karte und muss sich
            // deshalb in jedem Bereich wegnehmen lassen (WX-011).
            MapButton(symbol: "cloud.rain", label: "Radar", highlighted: model.hud.radar != nil) {
                model.setRadar(model.hud.radar == nil)
            }
            MapButton(
                symbol: model.hud.night ? "sun.max" : "moon",
                label: model.hud.night ? "Tag" : "Nacht"
            ) {
                model.setNight(!model.hud.night)
            }
            MapButton(
                symbol: model.hud.trackUp ? "location.north.line" : "safari",
                label: model.hud.trackUp ? "Kurs oben" : "Nord oben"
            ) {
                model.toggleOrientation()
            }
            MapButton(symbol: "scope", label: "Zentrieren", highlighted: !model.hud.follow) {
                model.setFollow(true)
            }
            if content.directTo {
                NearestButton { model.openNearest() }
            }
        }
    }
}

/// Die wichtigste Schaltfläche im Flug: die nächsten Flugplätze, von dort
/// mit einem Tipp Direct-To (FLT-002). Mit 22 mm die größte auf der Karte.
private struct NearestButton: View {
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 4) {
                Text("D→")
                    .font(.system(size: 34, weight: .heavy, design: .rounded))
                Text("Nearest")
                    .font(.system(size: 16, weight: .bold))
            }
            .frame(width: Design.primaryTouch, height: Design.primaryTouch)
            .foregroundStyle(.white)
            .background(Design.route, in: RoundedRectangle(cornerRadius: 20))
        }
        .buttonStyle(.plain)
        .accessibilityLabel("Nächste Flugplätze und Direct-To")
    }
}
