import OFDCore
import SwiftUI

/// Wo ein Blatt steht und wie groß es ist (UX-030). Im Hochformat nimmt es
/// unten die ganze Breite ein, im Querformat steht es unten links, damit
/// rechts daneben die Karte in voller Höhe bleibt. Wie hoch es sein soll,
/// sagt der Kern als Anteil an der Höhe des Bildschirms, im Querformat mehr
/// als im Hochformat. Wie hoch es wirklich wird, rechnet ebenfalls der Kern
/// (`sheetRoom`): Über dem Blatt bleibt jede Luftraummeldung ganz stehen;
/// reicht der Platz nicht, wird das Blatt niedriger.
///
/// Die Karte rechnet mit denselben Maßen, wohin sie ihre Mitte rückt.
struct SheetLayout: Equatable {
    /// Breite des Blatts im Querformat.
    static let sideWidth: CGFloat = 600
    /// Der Streifen über einem Blatt in voller Breite, der dem eigenen
    /// Flugzeug gehört: Meldungen enden darüber. Unten in ihm steht die
    /// Zeile der Quelle.
    static let ownshipZone: CGFloat = 236
    /// So weit über dem Blatt in voller Breite steht das eigene Flugzeug:
    /// über der Zeile der Quelle, mit Luft nach unten und nach oben.
    static let ownshipRise: CGFloat = 148
    /// Unter dieser Breite haben Meldungen und Knöpfe nicht nebeneinander
    /// Platz: Dann stehen die Meldungen unter den Knöpfen.
    static let narrow: CGFloat = 380

    let width: CGFloat
    /// Wie hoch das Blatt wirklich ist.
    let height: CGFloat
    /// Ob das Blatt die ganze Breite einnimmt: im Hochformat und in einem
    /// schmalen Fenster.
    let fullWidth: Bool
    /// Wie viele Felder für Meldungen über dem Blatt Platz haben.
    let capacity: Int

    /// Die Maße des Blatts `frame` auf einem Bildschirm der Größe `whole`
    /// mit den Rändern `insets`, beim jetzigen Stand von `model`: was die
    /// App gerade meldet, ob das Band mit dem Höhenprofil steht, ob eine
    /// Seite die Karte deckt.
    @MainActor
    init(model: AppModel, frame: SheetFrameView, whole: CGSize, insets: UIEdgeInsets) {
        let fullWidth = whole.height > whole.width || whole.width < Self.sideWidth + 340
        self.fullWidth = fullWidth
        width = fullWidth ? max(0, whole.width - 2 * Design.gap) : Self.sideWidth
        let wanted = (whole.height * (fullWidth ? frame.fraction : frame.fractionBesideMap)).rounded()
        let slot = Design.touch + Design.gap
        // Der Kopf mit „Schließen“ bleibt in jedem Fall.
        let least = Design.touch + 17
        let safe = whole.height - insets.top - insets.bottom - 2 * Design.gap
        if model.coversMap {
            // Über einer Seite ohne Karte bleibt die Reihe der Knöpfe frei.
            height = max(min(wanted, safe - slot), min(wanted, 2 * Design.touch))
            capacity = 2
            return
        }
        // Über dem Band mit dem Höhenprofil.
        let area = safe - max(0, model.bottomCover - Design.gap)
        let top = Self.messagesTop(
            areaWidth: whole.width - insets.left - insets.right - 2 * Design.gap,
            content: model.hud.phase.content
        )
        let room = sheetRoom(
            space: SheetSpaceView(
                height: area,
                above: top + (model.hud.flightData == nil ? 0 : slot),
                // Über einem Blatt in voller Breite bleibt der Streifen
                // frei, in dem das eigene Flugzeug steht.
                between: Design.gap + (fullWidth ? Self.ownshipZone : 0),
                field: slot,
                wanted: wanted,
                least: least,
                // Über der Karte reichen die Meldungen höchstens bis zu
                // ihrer Mitte; neben der Karte bis zum Blatt.
                limit: fullWidth ? Self.middle(whole: whole, insets: insets) : nil
            ),
            airspace: model.hud.messages.map(\.airspace)
        )
        height = room.height
        capacity = Int(room.capacity)
    }

    /// Der Abstand von der Oberkante der Felder bis zur Mitte des
    /// Bildschirms.
    static func middle(whole: CGSize, insets: UIEdgeInsets) -> CGFloat {
        whole.height / 2 - insets.top - Design.gap
    }

    /// Wie weit die Meldungen unter der Oberkante beginnen: in einem
    /// schmalen Fenster unter den Knöpfen rechts oben, sonst daneben.
    static func messagesTop(areaWidth: CGFloat, content: PhaseContentView) -> CGFloat {
        areaWidth - buttonsWidth(content) - Design.gap < narrow ? Design.touch + Design.gap : 0
    }

    /// Breite der Knöpfe rechts oben mit ihrem Abstand: „Ebenen“ und
    /// „Menü“, in Planung und Nachbereitung davor „Plan“ oder „Übersicht“.
    static func buttonsWidth(_ content: PhaseContentView) -> CGFloat {
        let count: CGFloat = content.planPage || content.flightSummary ? 3 : 2
        return count * Design.touch + (count - 1) * Design.gap
    }

    /// Wie viel das Blatt links von der Karte verdeckt.
    var left: CGFloat { fullWidth ? 0 : width + 2 * Design.gap }
    /// Wie weit die Karte ihre Mitte mindestens nach rechts rücken muss,
    /// damit das eigene Flugzeug neben dem Blatt frei steht. So rückt sie
    /// unter „Was ist hier“: Der angetippte Ort soll bleiben, wo der Finger
    /// war.
    func leftAtLeast(screenWidth: CGFloat) -> CGFloat {
        fullWidth ? 0 : max(0, 2 * (width + Design.gap + 60) - screenWidth)
    }

    /// Wie viel das Blatt unten von der Karte verdeckt.
    var bottom: CGFloat { fullWidth ? height + Design.gap : 0 }
}

/// Ein Blatt über der Karte (UX-030): Flugplatz, nächste Flugplätze, „Was
/// ist hier“, Navlog und Checklisten haben denselben Aufbau. Oben links die
/// Überschrift mit einer Zeile darunter, davor „Zurück“, wenn ein Blatt
/// darunter liegt; rechts „Niedriger“, „Höher“ und „Schließen“, so groß wie
/// die Knöpfe auf der Karte. Darunter der Inhalt, der für sich rollt.
///
/// Welches Blatt offen ist, in welcher Höhe, und was im Kopf steht, hält der
/// Kern; hier wird nur danach angeordnet.
struct SheetHost: View {
    let model: AppModel
    let frame: SheetFrameView

    var body: some View {
        VStack(spacing: 0) {
            header
            Divider()
            content
                .frame(maxWidth: .infinity, maxHeight: .infinity)
        }
        // Deckend, damit die Karte nicht durch den Text scheint.
        .background(Color(uiColor: .systemGroupedBackground))
        .clipShape(RoundedRectangle(cornerRadius: Design.corner))
        .overlay {
            RoundedRectangle(cornerRadius: Design.corner)
                .strokeBorder(Design.outline, lineWidth: 1)
        }
        .shadow(color: .black.opacity(0.25), radius: 8, y: 2)
    }

    private var header: some View {
        HStack(alignment: .center, spacing: Design.gap) {
            if frame.hasBack {
                MapButton(symbol: "chevron.left", label: Design.words.back) { model.sheetBack() }
            }
            VStack(alignment: .leading, spacing: 2) {
                Text(frame.title)
                    .font(.system(size: 24, weight: .bold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.6)
                if !frame.subtitle.isEmpty {
                    Text(frame.subtitle)
                        .font(.system(size: 15, weight: .medium))
                        .monospacedDigit()
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                        .minimumScaleFactor(0.7)
                }
            }
            .frame(maxWidth: .infinity, minHeight: Design.touch, alignment: .leading)
            .padding(.leading, frame.hasBack ? 0 : 6)
            .accessibilityElement(children: .combine)
            .accessibilityAddTraits(.isHeader)
            heightButton(
                symbol: "chevron.down", label: Design.words.sheetLower,
                spoken: "Blatt niedriger stellen", to: frame.lower
            )
            heightButton(
                symbol: "chevron.up", label: Design.words.sheetHigher,
                spoken: "Blatt höher stellen", to: frame.higher
            )
            MapButton(symbol: "xmark", label: Design.words.close, spoken: "\(frame.title) schließen") {
                model.closeSheets()
            }
        }
        .padding(8)
        .contentShape(Rectangle())
        // Ziehen am Kopf stellt die Höhe wie die beiden Knöpfe.
        .gesture(
            DragGesture(minimumDistance: 24).onEnded { drag in
                if drag.translation.height < -30, let higher = frame.higher {
                    model.setSheetHeight(higher)
                } else if drag.translation.height > 30, let lower = frame.lower {
                    model.setSheetHeight(lower)
                }
            }
        )
    }

    /// „Höher“ oder „Niedriger“; geht es nicht weiter, steht der Knopf
    /// blass da, damit die anderen ihren Platz behalten.
    private func heightButton(symbol: String, label: String, spoken: String, to height: SheetHeightKind?) -> some View {
        MapButton(symbol: symbol, label: label, spoken: spoken) {
            if let height { model.setSheetHeight(height) }
        }
        .disabled(height == nil)
        .opacity(height == nil ? 0.35 : 1)
    }

    @ViewBuilder
    private var content: some View {
        switch frame.sheet {
        case .airport(let key):
            AirportContent(model: model, key: key)
                .id(key.recordId)
        case .nearest:
            NearestContent(model: model)
        case .inspection:
            if let inspection = model.inspection {
                InspectionContent(model: model, inspection: inspection)
                    // Ein anderer Ort beginnt oben.
                    .id("\(inspection.lat),\(inspection.lon)")
            } else {
                SheetNote(text: "Zu diesem Ort gibt es keine Auskunft mehr. Tippe noch einmal auf die Karte.")
            }
        case .navlog:
            NavlogContent(model: model)
        case .checklists:
            ChecklistsContent(model: model)
        case .checklist(let checklist):
            ChecklistRunContent(model: model, id: checklist)
                // Eine andere Checkliste beginnt oben.
                .id(checklist)
        }
    }
}

/// Ein Satz an der Stelle des Inhalts, wenn ein Blatt nichts zu zeigen hat.
struct SheetNote: View {
    let text: String

    var body: some View {
        Text(text)
            .font(.body)
            .foregroundStyle(.secondary)
            .multilineTextAlignment(.center)
            .padding(24)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
    }
}

/// Die eine Hauptaktion eines Blatts, wenn sie unten über die ganze Breite
/// steht: schwarz wie der Knopf unten rechts auf einer Seite, mit einer
/// kleinen Zeile darüber, die sagt, was der Tipp tut.
struct SheetPrimaryButton: View {
    /// Klein, über dem Wort; leer, wenn das Wort für sich steht.
    var caption = ""
    let label: String
    /// Was VoiceOver statt der beiden Zeilen sagt.
    var spoken: String?
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            VStack(spacing: 2) {
                if !caption.isEmpty {
                    Text(caption)
                        .font(.system(size: 15, weight: .semibold))
                }
                Text(label)
                    .font(.system(size: 20, weight: .bold))
                    .lineLimit(2)
                    .minimumScaleFactor(0.7)
                    .multilineTextAlignment(.center)
            }
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, minHeight: Design.touch)
            .foregroundStyle(Design.onSelected)
            .background(Design.selected, in: RoundedRectangle(cornerRadius: Design.corner))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(spoken ?? (caption.isEmpty ? label : "\(caption): \(label)"))
    }
}

extension View {
    /// Eine Liste als Inhalt eines Blatts: Felder auf dem Grund des Blatts,
    /// oben ohne den leeren Streifen einer Seite.
    func sheetList() -> some View {
        listStyle(.insetGrouped)
            .scrollContentBackground(.hidden)
            .contentMargins(.top, 10, for: .scrollContent)
            // Im schmalen Blatt zählt jeder Punkt Breite.
            .contentMargins(.horizontal, 12, for: .scrollContent)
    }
}
