import SwiftUI

/// Der Bildschirm im Flug: die Karte, darüber Datenleiste, Hinweise und
/// wenige große Schaltflächen.
struct ContentView: View {
    @Bindable var model: AppModel

    var body: some View {
        ZStack {
            MapView(model: model, styleVersion: model.styleVersion)
                .ignoresSafeArea()

            VStack(spacing: Design.gap) {
                HStack(alignment: .top, spacing: Design.gap) {
                    DataBar(hud: model.hud)
                    Spacer(minLength: 0)
                }
                Notices(hud: model.hud)
                Spacer(minLength: 0)
                HStack(alignment: .bottom, spacing: Design.gap) {
                    DataFooter(hud: model.hud)
                    Spacer(minLength: 0)
                    Controls(model: model)
                }
            }
            .padding(Design.gap)
        }
        .sheet(isPresented: $model.showsData) {
            DataScreen(model: model)
                .presentationBackground(Color(uiColor: .systemGroupedBackground))
        }
        .sheet(item: inspectionBinding) { inspection in
            InspectionSheet(inspection: inspection.view)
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
            if hud.simulating {
                Text("SIMULATION")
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
            Text(text)
                .font(.system(size: 28, weight: .semibold, design: .rounded))
                .monospacedDigit()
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
        VStack(spacing: Design.gap) {
            MapButton(symbol: "square.stack.3d.up", label: "Daten") {
                model.showsData = true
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
        }
    }
}
