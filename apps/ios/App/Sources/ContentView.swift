import SwiftUI

/// Der Bildschirm im Flug: die Karte, darüber Datenleiste, Hinweise und
/// wenige große Schaltflächen.
struct ContentView: View {
    @Bindable var model: AppModel

    var body: some View {
        ZStack {
            MapView(model: model, styleVersion: model.styleVersion)
                .ignoresSafeArea()

            HStack(alignment: .top, spacing: Design.gap) {
                if model.showsPlan {
                    PlanPanel(model: model)
                        .frame(width: Design.planWidth)
                        .transition(.move(edge: .leading).combined(with: .opacity))
                }
                // Oben und unten sind getrennt angeordnet: Wird es eng,
                // überdecken sie sich in der Mitte, statt einander aus dem
                // Bildschirm zu schieben.
                ZStack {
                    VStack(spacing: Design.gap) {
                        HStack(alignment: .top, spacing: Design.gap) {
                            VStack(alignment: .leading, spacing: Design.gap) {
                                DataBar(hud: model.hud)
                                if let guidance = model.hud.guidance {
                                    GuidanceBar(guidance: guidance) { model.endDirectTo() }
                                }
                            }
                            Spacer(minLength: 0)
                        }
                        Notices(hud: model.hud)
                        AlertBanners(alerts: model.hud.alerts) { model.acknowledge($0) }
                        Spacer(minLength: 0)
                    }
                    VStack(spacing: 0) {
                        Spacer(minLength: 0)
                        HStack(alignment: .bottom, spacing: Design.gap) {
                            VStack(alignment: .leading, spacing: Design.gap) {
                                DataFooter(hud: model.hud)
                                if model.showsProfile {
                                    ProfilePanel(profile: model.profile, problem: model.profileProblem) {
                                        model.showsProfile = false
                                    }
                                    .transition(.move(edge: .bottom).combined(with: .opacity))
                                }
                            }
                            if !model.showsProfile { Spacer(minLength: 0) }
                            Controls(model: model)
                        }
                    }
                }
            }
            .padding(Design.gap)
            .animation(.easeOut(duration: 0.2), value: model.showsPlan)
            .animation(.easeOut(duration: 0.2), value: model.showsProfile)
        }
        .sheet(isPresented: $model.showsData) {
            DataScreen(model: model)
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
}

/// Geschwindigkeit, Kurs und Höhe der eigenen Position.
private struct DataBar: View {
    let hud: Hud

    var body: some View {
        HStack(spacing: 22) {
            value("GS", hud.groundSpeed)
            value("TRK", hud.track)
            // Höhe aus dem Satellitenempfänger, nicht vom Höhenmesser.
            value("ALT GPS", hud.altitude)
            // Das QNH, mit dem Grenzen als Flugfläche verglichen werden.
            value("QNH", hud.qnh)
            if hud.simulating {
                // Wo der Platz nicht reicht, die Kurzform statt eines
                // abgeschnittenen Wortes.
                ViewThatFits(in: .horizontal) {
                    Text("SIMULATION").fixedSize()
                    Text("SIM").fixedSize()
                }
                    .font(.system(size: 17, weight: .heavy))
                    .padding(.horizontal, 10)
                    .padding(.vertical, 6)
                    .foregroundStyle(.black)
                    .background(Design.caution, in: RoundedRectangle(cornerRadius: 8))
            }
        }
        .padding(.horizontal, 18)
        .padding(.vertical, 10)
        .background(.regularMaterial, in: RoundedRectangle(cornerRadius: 16))
    }

    private func value(_ label: String, _ text: String) -> some View {
        VStack(alignment: .leading, spacing: 1) {
            Text(label)
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
            // Neben der Spalte „Planen“ ist im Hochformat wenig Platz: Dann
            // wird die Schrift kleiner, statt umzubrechen.
            Text(text)
                .font(.system(size: 28, weight: .semibold, design: .rounded))
                .monospacedDigit()
                .lineLimit(1)
                .minimumScaleFactor(0.5)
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
/// fehlende oder veraltete Daten.
private struct Notices: View {
    let hud: Hud

    var body: some View {
        VStack(spacing: 8) {
            if let notice = hud.positionNotice {
                banner(notice, symbol: "location.slash.fill", color: .red, text: .white)
            }
            if let note = hud.accuracyNote {
                banner(note, symbol: "scope", color: Design.caution, text: .black)
            }
            if let note = hud.alertNotice {
                banner(note, symbol: "bell.slash.fill", color: Design.caution, text: .black)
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

    var body: some View {
        VStack(alignment: .leading, spacing: 2) {
            Text(hud.dataLabel)
                .font(.system(size: 14, weight: .semibold))
            if !hud.dataCredits.isEmpty {
                Text(hud.dataCredits)
                    .font(.system(size: 12))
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

    var body: some View {
        VStack(alignment: .trailing, spacing: Design.gap) {
            MapButton(symbol: "square.stack.3d.up", label: "Daten") {
                model.showsData = true
            }
            MapButton(symbol: "point.topleft.down.to.point.bottomright.curvepath", label: "Planen", highlighted: model.showsPlan) {
                model.showsPlan.toggle()
                model.refreshProfile()
            }
            MapButton(symbol: "chart.xyaxis.line", label: "Profil", highlighted: model.showsProfile) {
                model.showsProfile.toggle()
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
            NearestButton { model.openNearest() }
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
