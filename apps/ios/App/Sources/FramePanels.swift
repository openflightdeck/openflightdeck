import OFDCore
import SwiftUI

/// Das Feld unter „Ebenen“ (UX-004 bis UX-006): Karteninhalt, Anzeige und
/// Darstellung. Jede Kachel ist ein Command im Kern; ihr Stand kommt mit
/// dem nächsten Takt von dort zurück. Welche Kacheln es in diesem Bereich
/// gibt, sagt der Kern.
struct LayersPanel: View {
    let layers: LayersView
    let setLayer: (LayerKind, Bool) -> Void
    let setTheme: (ThemeChoiceKind) -> Void
    let setTrackUp: (Bool) -> Void

    private static let columns = [GridItem(.flexible(), spacing: 8), GridItem(.flexible(), spacing: 8)]

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            ForEach(layers.groups, id: \.label) { group in
                caption(group.label)
                LazyVGrid(columns: Self.columns, spacing: 8) {
                    ForEach(group.tiles, id: \.layer) { tile in
                        LayerTile(tile: tile) { setLayer(tile.layer, !tile.on) }
                    }
                }
                .padding(.bottom, 4)
            }
            caption(layers.appearanceLabel)
            Segments(options: layers.themes.map { ($0.label, $0.selected) }) { index in
                if layers.themes.indices.contains(index) { setTheme(layers.themes[index].choice) }
            }
            Segments(options: layers.orientations.map { ($0.label, $0.selected) }) { index in
                if layers.orientations.indices.contains(index) { setTrackUp(layers.orientations[index].trackUp) }
            }
        }
        .padding(12)
        .frame(width: Design.panelWidth)
    }

    private func caption(_ text: String) -> some View {
        Text(text)
            .font(.system(size: 14, weight: .semibold))
            .foregroundStyle(.secondary)
            .accessibilityAddTraits(.isHeader)
    }
}

/// Eine Kachel zum An- und Ausschalten; an ist dunkel.
private struct LayerTile: View {
    let tile: LayerTileView
    let toggle: () -> Void

    /// Dunkel ist eine Kachel nur, wenn sie an ist und etwas zeigt.
    private var lit: Bool { tile.on && tile.enabled }

    var body: some View {
        Button(action: toggle) {
            VStack(spacing: 4) {
                Image(systemName: symbol)
                    .font(.system(size: 20, weight: .semibold))
                    .frame(height: 24)
                Text(tile.label)
                    .font(.system(size: 15, weight: .bold))
                    .lineLimit(1)
                    .minimumScaleFactor(0.7)
            }
            .frame(maxWidth: .infinity, minHeight: 68)
            .foregroundStyle(lit ? Design.onSelected : Color.primary)
            .background(lit ? Design.selected : Design.surface, in: RoundedRectangle(cornerRadius: 12))
            .overlay {
                RoundedRectangle(cornerRadius: 12)
                    .strokeBorder(lit ? Color.clear : Design.outline, lineWidth: 1)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        // Eine Kachel, die gerade nichts ändern kann, ist blass.
        .disabled(!tile.enabled)
        .opacity(tile.enabled ? 1 : 0.35)
        .accessibilityLabel(tile.label)
        .accessibilityValue(tile.enabled ? (tile.on ? "ein" : "aus") : "nicht verfügbar")
        .accessibilityAddTraits(tile.on && tile.enabled ? .isSelected : [])
    }

    private var symbol: String {
        switch tile.layer {
        case .radar: "cloud.rain"
        case .metar: "cloud"
        case .traffic: "airplane"
        case .notam: "exclamationmark.triangle"
        case .airspaces: "hexagon"
        case .terrain: "mountain.2"
        case .flightData: "gauge.with.needle"
        case .waypoint: "scope"
        case .profile: "chart.xyaxis.line"
        }
    }
}

/// Eine Auswahl aus zwei oder drei Möglichkeiten in einer Zeile. Ein langes
/// Wort bekommt mehr Breite als ein kurzes, damit alle gleich groß
/// geschrieben sind.
private struct Segments: View {
    let options: [(label: String, selected: Bool)]
    let select: (Int) -> Void

    private static let spacing: CGFloat = 2
    private static let height: CGFloat = 46

    var body: some View {
        GeometryReader { area in
            let weights = options.map { CGFloat($0.label.count) + 4 }
            let total = max(1, weights.reduce(0, +))
            let width = area.size.width - Self.spacing * CGFloat(max(0, options.count - 1))
            HStack(spacing: Self.spacing) {
                ForEach(Array(options.enumerated()), id: \.offset) { index, option in
                    Button { select(index) } label: {
                        Text(option.label)
                            .font(.system(size: 15, weight: option.selected ? .bold : .semibold))
                            .lineLimit(1)
                            .minimumScaleFactor(0.7)
                            .padding(.horizontal, 4)
                            .frame(width: max(0, width * weights[index] / total), height: Self.height)
                            .foregroundStyle(option.selected ? Design.onSelected : Color.primary)
                            .background(option.selected ? Design.selected : Color.clear, in: RoundedRectangle(cornerRadius: 9))
                            .contentShape(Rectangle())
                    }
                    .buttonStyle(.plain)
                    .accessibilityLabel(option.label)
                    .accessibilityAddTraits(option.selected ? .isSelected : [])
                }
            }
        }
        .frame(height: Self.height)
        .padding(3)
        .overlay {
            RoundedRectangle(cornerRadius: 12)
                .strokeBorder(Design.outline, lineWidth: 1)
        }
    }
}

/// Das Feld unter „Menü“ (UX-007): die drei Bereiche, was zum jetzigen
/// gehört, und die Einstellungen. Drei Gruppen ohne Überschriften. Was
/// darin steht, sagt der Kern.
struct MenuPanel: View {
    let menu: MenuView
    let selectPhase: (PhaseKind) -> Void
    let open: (MenuEntryKind) -> Void

    var body: some View {
        VStack(spacing: 0) {
            ForEach(Array(menu.phases.enumerated()), id: \.offset) { index, phase in
                if index > 0 { line }
                MenuRow(
                    symbol: Self.symbol(phase.phase),
                    label: phase.label,
                    detail: nil,
                    current: phase.current,
                    spoken: "Bereich \(phase.label)"
                ) { selectPhase(phase.phase) }
            }
            if !menu.items.isEmpty { band }
            ForEach(Array(menu.items.enumerated()), id: \.offset) { index, item in
                if index > 0 { line }
                row(item)
            }
            band
            row(menu.settings)
        }
        .frame(width: Design.panelWidth)
    }

    private func row(_ item: MenuItemView) -> some View {
        MenuRow(
            symbol: Self.symbol(item.entry),
            label: item.label,
            detail: item.detail,
            current: false,
            spoken: item.detail.map { "\(item.label), \($0)" } ?? item.label
        ) { open(item.entry) }
    }

    private var line: some View {
        Rectangle().fill(Design.outline).frame(height: 1)
    }

    /// Die schmale Fläche zwischen den Gruppen.
    private var band: some View {
        Rectangle().fill(Color.primary.opacity(0.08)).frame(height: 8)
    }

    private static func symbol(_ phase: PhaseKind) -> String {
        switch phase {
        case .plan: "map"
        case .fly: "airplane"
        case .debrief: "flag"
        }
    }

    private static func symbol(_ entry: MenuEntryKind) -> String {
        switch entry {
        case .flights: "list.bullet.rectangle"
        case .aircraft: "airplane.circle"
        case .checklists: "checklist"
        case .routeAndNavlog: "point.topleft.down.to.point.bottomright.curvepath"
        case .navlog: "list.bullet"
        case .logbook: "book.closed"
        case .settings: "gearshape"
        }
    }
}

/// Eine Zeile im Menü: Zeichen, Wort, klein darunter ein Zusatz; der
/// jetzige Bereich trägt einen Haken.
private struct MenuRow: View {
    let symbol: String
    let label: String
    let detail: String?
    let current: Bool
    let spoken: String
    let action: () -> Void

    var body: some View {
        Button(action: action) {
            HStack(spacing: 14) {
                Image(systemName: symbol)
                    .font(.system(size: 20, weight: .medium))
                    .frame(width: 28)
                VStack(alignment: .leading, spacing: 1) {
                    Text(label)
                        .font(.system(size: 18, weight: current ? .bold : .medium))
                    if let detail {
                        Text(detail)
                            .font(.system(size: 13))
                            .foregroundStyle(.secondary)
                    }
                }
                .lineLimit(1)
                .minimumScaleFactor(0.7)
                Spacer(minLength: 0)
                if current {
                    Image(systemName: "checkmark")
                        .font(.system(size: 17, weight: .bold))
                }
            }
            .padding(.horizontal, 16)
            .frame(maxWidth: .infinity, minHeight: 60, alignment: .leading)
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(spoken)
        .accessibilityAddTraits(current ? .isSelected : [])
    }
}

/// Quelle und Stand der Daten als eine Zeile unten links (UX-009). Sie
/// steht in jedem Zustand da; ein Tipp führt zu den Quellen in den
/// Einstellungen, wo die Namensnennungen stehen.
struct SourceLine: View {
    let sources: SourceLineView
    let open: () -> Void

    var body: some View {
        Button(action: open) {
            Text(([sources.main] + sources.extras).joined(separator: " · "))
                .font(.system(size: 12, weight: .semibold))
                .monospacedDigit()
                .multilineTextAlignment(.leading)
                // Quelle und Alter stehen immer ganz da: Wird es eng,
                // braucht die Zeile mehr Zeilen, sie kürzt nichts ab.
                .fixedSize(horizontal: false, vertical: true)
                .foregroundStyle(Color.primary)
                .padding(.horizontal, 8)
                .padding(.vertical, 4)
                .background(Design.surface.opacity(0.94), in: RoundedRectangle(cornerRadius: 8))
                // Die Zeile bleibt schmal, die Fläche zum Treffen ist höher.
                .padding(.top, 20)
                .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .accessibilityLabel(sources.spoken)
        .accessibilityHint("Öffnet die Quellen in den Einstellungen")
    }
}
