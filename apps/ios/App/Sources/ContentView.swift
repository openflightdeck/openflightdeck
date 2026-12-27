import OFDCore
import SwiftUI

/// Der Bildschirm (UX-001): die Karte und darauf feste Plätze. Links oben
/// steht, was die App meldet: das Feld Flugdaten und darunter die Meldungen.
/// Rechts oben stehen die beiden Knöpfe „Ebenen“ und „Menü“. Rechts unten
/// steht Nearest, links unten die Quellenzeile, darunter das Band mit dem
/// Höhenprofil. Was davon der Bereich zeigt, sagt der Kern; hier wird nur
/// danach angeordnet.
///
/// Im Bereich Planung liegt die Seite Planung über der Karte (UX-010), im
/// Bereich Nachbereitung die Seite Nachbereitung (UX-021). Rechts oben
/// stehen dann „Karte“ und „Menü“ an denselben Plätzen; auf der Karte steht
/// davor „Plan“ oder „Übersicht“ und führt zurück.
///
/// Flüge, Flugzeuge, Logbuch, Einstellungen, NOTAM und Flugplan sind Seiten
/// über dem Bereich (UX-021). Welche offen ist, hält der Kern; rechts oben
/// steht dann nur „Menü“, links oben „Zurück“.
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
    /// „Menü“, in Planung und Nachbereitung davor „Plan“ oder „Übersicht“.
    private var buttonsWidth: CGFloat {
        let count: CGFloat = content.planPage || content.flightSummary ? 3 : 2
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
                // Unter einer Seite ist die Karte nicht zu bedienen.
                .accessibilityHidden(model.coversMap)

            // Die Seite bleibt bestehen, solange der Bereich Planung offen
            // ist, auch unter der Karte: So steht sie nach „Karte“ und
            // „Plan“ an derselben Stelle.
            if content.planPage {
                PlanningPage(model: model)
                    .opacity(model.showsPlanPage ? 1 : 0)
                    .allowsHitTesting(model.showsPlanPage)
                    .accessibilityHidden(!model.showsPlanPage || model.page != nil || panel != nil)
                    .transition(.opacity)
            }
            if model.showsDebriefPage {
                DebriefPage(model: model)
                    .accessibilityHidden(model.page != nil || panel != nil)
                    .transition(.opacity)
            }
            if !model.coversMap {
            VStack(spacing: 0) {
                HStack(alignment: .top, spacing: Design.gap) {
                    if model.showsNavlogPanel {
                        PlanPanel(model: model)
                            .frame(width: Design.planWidth)
                            .transition(.move(edge: .leading).combined(with: .opacity))
                    }
                    GeometryReader { area in
                        onMap(area.size, middle: middle)
                    }
                }
                .overlay(alignment: .bottom) {
                    // Die Spalte mit dem Navlog reicht bis unten; neben ihr
                    // beginnt die Zeile.
                    bottomRow
                        .padding(.leading, model.showsNavlogPanel ? Design.planWidth + Design.gap : 0)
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

            // Eine Seite über dem Bereich: Welche offen ist, hält der Kern.
            if let page = model.page {
                PageHost(model: model, frame: page)
                    .id(page.page.hostKey)
                    // Unter einem offenen Feld ist die Seite für VoiceOver
                    // nicht da: Sonst läge ihr Inhalt unter dem Finger, wo
                    // das Menü zu sehen ist.
                    .accessibilityHidden(panel != nil)
                    .transition(.opacity)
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
        .animation(.easeOut(duration: 0.2), value: model.showsDebriefPage)
        .animation(.easeOut(duration: 0.15), value: model.page?.page.hostKey)
        .animation(.easeOut(duration: 0.2), value: model.showsProfile)
        .animation(.easeOut(duration: 0.2), value: model.profileExpanded)
        .animation(.easeOut(duration: 0.2), value: phase.phase)
        .animation(.easeOut(duration: 0.15), value: panel)
        .animation(.easeOut(duration: 0.2), value: model.hud.follow)
        // Wechselt der Bereich, von Hand oder beim Losrollen, geht ein
        // offenes Feld zu.
        .onChange(of: phase.phase) { _, _ in panel = nil }
        // „Ebenen“ gibt es nur auf der Karte.
        .onChange(of: model.coversMap) { _, covered in
            if covered, panel == .layers { panel = nil }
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
        .sheet(isPresented: $model.showsChecklists) {
            ChecklistsSheet(model: model)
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
    /// Planung und auf der Seite Nachbereitung steht am Platz von „Ebenen“
    /// der Knopf „Karte“; auf der Karte steht davor „Plan“ oder „Übersicht“
    /// und führt zurück. Über einer Seite steht nur „Menü“, am selben
    /// Platz.
    private var topRight: some View {
        VStack(alignment: .trailing, spacing: Design.gap) {
            HStack(spacing: Design.gap) {
                if model.page != nil {
                    // „Zurück“ steht links oben auf der Seite.
                } else if model.showsPlanPage {
                    MapButton(symbol: "map", label: Design.words.map, spoken: "Karte zeigen") {
                        panel = nil
                        model.showPlanMap()
                    }
                } else if model.showsDebriefPage {
                    MapButton(symbol: "map", label: Design.words.map, spoken: "Karte zeigen") {
                        panel = nil
                        model.setDebriefView(.map)
                    }
                } else {
                    if content.planPage {
                        MapButton(symbol: "list.number", label: Design.words.plan, spoken: "Zurück zum Plan") {
                            panel = nil
                            model.setPlanView(.page)
                        }
                    }
                    if content.flightSummary {
                        MapButton(symbol: "list.bullet.rectangle", label: Design.words.overview, spoken: "Zurück zur Übersicht") {
                            panel = nil
                            model.setDebriefView(.page)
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
                // Stehen auf der Seite Eingaben, die nicht gesichert sind,
                // fragt sie erst nach.
                selectPhase: { phase in
                    self.panel = nil
                    model.leave { model.setPhase(phase) }
                },
                open: { entry in
                    self.panel = nil
                    model.leave { model.open(entry) }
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
