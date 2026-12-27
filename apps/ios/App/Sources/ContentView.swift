import OFDCore
import SwiftUI

/// Der Bildschirm (UX-001): die Karte und darauf feste Plätze. Links oben
/// steht, was die App meldet: das Feld Flugdaten und darunter die Meldungen.
/// Rechts oben stehen die beiden Knöpfe „Ebenen“ und „Menü“. Rechts unten
/// steht Nearest, links unten die Quellenzeile, darunter das Band mit dem
/// Höhenprofil. Was davon der Bereich zeigt, sagt der Kern; hier wird nur
/// danach angeordnet.
///
/// Im Bereich Planung liegt die Seite Planung über der Karte (UX-010).
/// Rechts oben stehen dann „Karte“ und „Menü“ an denselben Plätzen; auf der
/// Karte steht davor „Plan“ und führt zurück.
struct ContentView: View {
    @Bindable var model: AppModel
    @State private var qnhText = ""
    /// Welches der beiden Felder rechts oben offen ist.
    @State private var panel: Panel?

    private enum Panel {
        case layers, menu
    }

    private var phase: PhaseHud { model.hud.phase }
    private var content: PhaseContentView { model.hud.phase.content }

    /// Breite der Knöpfe rechts oben mit ihrem Abstand: „Ebenen“ und
    /// „Menü“, in der Planung davor „Plan“.
    private var buttonsWidth: CGFloat {
        let count: CGFloat = content.planPage ? 3 : 2
        return count * Design.touch + (count - 1) * Design.gap
    }
    /// Unter dieser Breite haben Meldungen und Knöpfe nicht nebeneinander
    /// Platz: Dann stehen die Meldungen unter den Knöpfen.
    private static let narrow: CGFloat = 380

    var body: some View {
        GeometryReader { screen in
            // Die Mitte des Bildschirms, gemessen von dort, wo die Felder
            // oben beginnen.
            let insets = screen.safeAreaInsets
            frame(
                tall: screen.size.height > screen.size.width,
                middle: (screen.size.height + insets.top + insets.bottom) / 2 - insets.top - Design.gap
            )
        }
    }

    /// Der Rahmen; `tall` ist das Hochformat, `middle` der Abstand von der
    /// Oberkante der Felder bis zur Mitte des Bildschirms.
    private func frame(tall: Bool, middle: CGFloat) -> some View {
        ZStack {
            MapView(model: model, styleVersion: model.styleVersion)
                .ignoresSafeArea()
                // Unter der Seite Planung ist die Karte nicht zu bedienen.
                .accessibilityHidden(model.showsPlanPage)

            // Die Seite bleibt bestehen, solange der Bereich Planung offen
            // ist, auch unter der Karte: So steht sie nach „Karte“ und
            // „Plan“ an derselben Stelle.
            if content.planPage {
                PlanningPage(model: model)
                    .opacity(model.showsPlanPage ? 1 : 0)
                    .allowsHitTesting(model.showsPlanPage)
                    .accessibilityHidden(!model.showsPlanPage)
                    .transition(.opacity)
            }
            if !model.showsPlanPage {
            VStack(spacing: 0) {
                HStack(alignment: .top, spacing: Design.gap) {
                    if model.showsNavlogPanel {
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
                    GeometryReader { area in
                        onMap(area.size, middle: middle)
                    }
                }
                .overlay(alignment: .bottom) {
                    // Die Spalte der Planung reicht bis unten; neben ihr
                    // beginnt die Zeile. Unter dem Feld der Nachbereitung
                    // ist im Hochformat Platz für sie.
                    bottomRow
                        .padding(.leading, besidePanel(tall: tall) ? Design.planWidth + Design.gap : 0)
                }
                .padding(Design.gap)
                if model.showsProfile {
                    ProfileBand(
                        profile: model.profile,
                        problem: model.profileProblem,
                        expanded: model.profileExpanded
                    ) {
                        model.profileExpanded.toggle()
                    }
                    .transition(.move(edge: .bottom).combined(with: .opacity))
                }
            }
            }

            // Ein Tipp neben ein offenes Feld schließt es.
            if panel != nil {
                Color.black.opacity(0.001)
                    .ignoresSafeArea()
                    .onTapGesture { panel = nil }
                    .accessibilityLabel("Schließen")
                    .accessibilityAddTraits(.isButton)
            }
            topRight
                .padding(Design.gap)
        }
        .animation(.easeOut(duration: 0.2), value: model.showsPlan)
        .animation(.easeOut(duration: 0.2), value: model.showsPlanPage)
        .animation(.easeOut(duration: 0.2), value: model.showsProfile)
        .animation(.easeOut(duration: 0.2), value: model.profileExpanded)
        .animation(.easeOut(duration: 0.2), value: phase.phase)
        .animation(.easeOut(duration: 0.15), value: panel)
        .animation(.easeOut(duration: 0.2), value: model.hud.follow)
        // Wechselt der Bereich, von Hand oder beim Losrollen, geht ein
        // offenes Feld zu.
        .onChange(of: phase.phase) { _, _ in panel = nil }
        // „Ebenen“ gibt es nur auf der Karte.
        .onChange(of: model.showsPlanPage) { _, page in
            if page, panel == .layers { panel = nil }
        }
        #if DEBUG
        // Nur für Bildschirmfotos: mit einem offenen Feld beginnen.
        .task {
            switch UserDefaults.standard.string(forKey: "ofdPanel") {
            case "layers": panel = .layers
            case "menu": panel = .menu
            default: break
            }
        }
        #endif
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
        // Aus dem Bereich Flug heraus fragt die App nach, solange sich
        // das Flugzeug bewegt. Ob das so ist, sagt der Kern.
        .alert("Das Flugzeug bewegt sich", isPresented: confirmBinding, presenting: model.phaseToConfirm) { wanted in
            if wanted == .debrief {
                Button("Flug jetzt beenden", role: .destructive) { model.confirmPhase(.debrief) }
            } else {
                Button("Zu \(Design.words.phasePlan) wechseln") { model.confirmPhase(wanted) }
            }
            Button("Abbrechen", role: .cancel) { model.phaseToConfirm = nil }
        } message: { wanted in
            Text(wanted == .debrief
                ? "„Flug beenden“ schließt die Zeiten des Flugs mit dem jetzigen Stand ab. Was danach kommt, zählt nicht mehr dazu."
                : "Warnungen und die Zeiten des Flugs laufen weiter. Flugdaten, nächster Wegpunkt und nächste Zone stehen aber nur im Bereich Flug.")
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
        // Die Eingabe öffnet sich vom Feld Flugdaten und aus dem Navlog;
        // in beiden Fällen steht das geltende QNH schon im Feld.
        .onChange(of: model.asksQnh) { _, asks in
            if asks { qnhText = model.hud.qnh == "–" ? "" : model.hud.qnh }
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

    // MARK: Auf der Karte

    /// Was über der Karte liegt: links oben Flugdaten und Meldungen, unten
    /// links die Quellenzeile, unten rechts Zentrieren und Nearest. Rechts
    /// oben bleibt der Platz der beiden Knöpfe frei.
    private func onMap(_ size: CGSize, middle: CGFloat) -> some View {
        // Neben der Spalte der Planung ist im Hochformat wenig Platz: Dann
        // rücken die Meldungen unter die Knöpfe.
        let beside = size.width - buttonsWidth - Design.gap
        let below = beside < Self.narrow
        let width = max(0, min(Design.columnMax, below ? size.width : beside))
        let top = below ? Design.touch + Design.gap : 0
        let slot = Design.touch + Design.gap
        // Meldungen reichen höchstens bis zur Mitte des Bildschirms; was
        // darüber hinausginge, fasst die letzte Zeile zusammen.
        let used = top + (model.hud.flightData == nil ? 0 : slot)
        let capacity = Int(((middle - used) / slot).rounded(.down))
        return ZStack(alignment: .topLeading) {
            VStack(alignment: .leading, spacing: Design.gap) {
                if let data = model.hud.flightData {
                    FlightDataField(data: data) { model.asksQnh = true }
                }
                MessageColumn(messages: model.hud.messages, capacity: capacity, narrow: width < 440) {
                    model.perform($0)
                }
            }
            .frame(width: width, alignment: .leading)
            .padding(.top, top)
        }
        .frame(width: size.width, height: size.height, alignment: .topLeading)
    }

    /// Ob die Zeile unten neben einem Feld am linken Rand beginnt statt
    /// darunter.
    private func besidePanel(tall: Bool) -> Bool {
        model.showsNavlogPanel || (content.flightSummary && !tall)
    }

    /// Unten: links die Quellenzeile, rechts Zentrieren und Nearest.
    private var bottomRow: some View {
        HStack(alignment: .bottom, spacing: Design.gap) {
            SourceLine(sources: model.hud.sources) { model.openSources() }
            Spacer(minLength: 0)
            VStack(spacing: Design.gap) {
                // Folgt die Karte dem Flugzeug nicht mehr, führt dieser
                // Knopf zurück; sonst steht er nicht da.
                if !model.hud.follow {
                    MapButton(symbol: "scope", label: Design.words.center) {
                        model.setFollow(true)
                    }
                    .transition(.opacity)
                }
                if content.directTo {
                    MapButton(
                        symbol: "arrow.forward",
                        label: Design.words.nearest,
                        tint: Design.route,
                        glyph: "D→",
                        spoken: "Nächste Flugplätze und Direct-To"
                    ) {
                        model.openNearest()
                    }
                }
            }
        }
    }

    /// Rechts oben: „Ebenen“ und „Menü“, gleich groß; geöffnet ist der
    /// Knopf dunkel, und sein Feld klappt darunter auf. Auf der Seite
    /// Planung steht am Platz von „Ebenen“ der Knopf „Karte“; auf der Karte
    /// steht in der Planung davor „Plan“ und führt zurück in den Schritt,
    /// der offen war.
    private var topRight: some View {
        VStack(alignment: .trailing, spacing: Design.gap) {
            HStack(spacing: Design.gap) {
                if model.showsPlanPage {
                    MapButton(symbol: "map", label: Design.words.map, spoken: "Karte zeigen") {
                        panel = nil
                        model.showPlanMap()
                    }
                } else {
                    if content.planPage {
                        MapButton(symbol: "list.number", label: Design.words.plan, spoken: "Zurück zum Plan") {
                            panel = nil
                            model.setPlanView(.page)
                        }
                    }
                    MapButton(symbol: "square.3.layers.3d", label: Design.words.layers, selected: panel == .layers) {
                        panel = panel == .layers ? nil : .layers
                    }
                }
                MapButton(symbol: "line.3.horizontal", label: Design.words.menu, selected: panel == .menu) {
                    panel = panel == .menu ? nil : .menu
                }
            }
            if let panel {
                // Reicht die Höhe nicht, im Querformat etwa, lässt sich das
                // Feld schieben.
                ViewThatFits(in: .vertical) {
                    panelContent(panel)
                    ScrollView { panelContent(panel) }
                }
                .clipShape(RoundedRectangle(cornerRadius: Design.corner))
                .field()
                .transition(.opacity)
            }
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topTrailing)
    }

    @ViewBuilder
    private func panelContent(_ panel: Panel) -> some View {
        switch panel {
        case .layers:
            LayersPanel(
                layers: model.hud.layers,
                setLayer: { model.setLayer($0, $1) },
                setTheme: { model.setTheme($0) },
                setTrackUp: { model.setTrackUp($0) }
            )
        case .menu:
            MenuPanel(
                menu: model.hud.menu,
                selectPhase: {
                    self.panel = nil
                    model.setPhase($0)
                },
                open: {
                    self.panel = nil
                    model.open($0)
                }
            )
        }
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

/// Der Bereich „Nachbereitung“ (PHASE-009): Flugzeit und Strecke des
/// beendeten Flugs. Logbuch und Track füllen ihn später.
private struct FlightSummaryPanel: View {
    let phase: PhaseHud
    /// Öffnet das Logbuch (LOG-001).
    let openLogbook: () -> Void

    var body: some View {
        VStack(alignment: .leading, spacing: 14) {
            Text(Design.words.phaseDebrief)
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
                Text("Noch kein Flug. Sobald das Flugzeug rollt, wechselt die App zu Flug und zählt Block- und Flugzeit mit.")
                    .foregroundStyle(.secondary)
            }
            Button(action: openLogbook) {
                Label(Design.words.logbook, systemImage: "book.closed")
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
