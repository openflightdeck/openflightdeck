import OFDCore
import SwiftUI
import UIKit

/// Der gelbe Rahmen der Simulation (UX-040): Solange der Kern die
/// Simulation nennt, steht er um den ganzen Bildschirm, mit dem Wort dazu
/// oben in der Mitte. Er liegt in einem eigenen Fenster über allem, was die
/// App zeichnet: über Karte, Seiten, Blättern, Menü, Ebenen und Rückfragen.
/// So bleibt er auch dann zu sehen, wenn die Meldung „Simulation“ über
/// einem Blatt unter „weitere Meldungen“ steht.
///
/// Das Fenster nimmt keine Berührung an; alles darunter lässt sich bedienen
/// wie ohne Rahmen. Was das System selbst über die App legt, etwa die
/// Frage nach dem Standort, kann es nicht überdecken.
@MainActor
final class SimulationFrame {
    private var window: PassthroughWindow?
    private var shown: SimulationView?
    private var night = false

    /// Zeigt den Rahmen, solange `simulation` da ist, und nimmt ihn sonst
    /// weg. Wird in jedem Takt der Anzeige gerufen.
    func show(_ simulation: SimulationView?, night: Bool) {
        guard let simulation else {
            if window != nil {
                window?.isHidden = true
                window = nil
                shown = nil
            }
            return
        }
        if let window, shown == simulation, self.night == night, !window.isHidden { return }
        guard let window = window ?? makeWindow() else { return }
        self.window = window
        shown = simulation
        self.night = night
        let host = UIHostingController(rootView: SimulationBorder(simulation: simulation))
        host.view.backgroundColor = .clear
        host.overrideUserInterfaceStyle = night ? .dark : .light
        window.rootViewController = host
        window.isHidden = false
    }

    private func makeWindow() -> PassthroughWindow? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        guard let scene = scenes.first(where: { $0.activationState == .foregroundActive }) ?? scenes.first else {
            return nil
        }
        let window = PassthroughWindow(windowScene: scene)
        // Über Warnfenstern der App und über allem, was sie vorzeigt.
        window.windowLevel = .alert + 1
        window.backgroundColor = .clear
        window.isUserInteractionEnabled = false
        return window
    }
}

/// Ein Fenster, das keine Berührung annimmt.
private final class PassthroughWindow: UIWindow {
    override func hitTest(_ point: CGPoint, with event: UIEvent?) -> UIView? { nil }
}

/// Der Rahmen selbst: gelb mit dunkler Kante, damit er auf heller wie auf
/// dunkler Karte zu sehen ist, und oben in der Mitte das Wort des Kerns.
private struct SimulationBorder: View {
    let simulation: SimulationView

    /// Die Farbe des Rahmens: das Gelb der Stufe „Vorsicht“.
    private static let color = Design.caution
    /// So breit ist der Rahmen.
    private static let width: CGFloat = 8

    /// Ab dieser Breite steht neben dem Wort auch der Satz dazu. Im
    /// Hochformat bleibt es beim Wort, damit links davon Uhrzeit und Datum
    /// frei bleiben.
    private static let widthForDetail: CGFloat = 1000

    var body: some View {
        GeometryReader { proxy in
            ZStack(alignment: .top) {
                Rectangle()
                    .strokeBorder(Color.black.opacity(0.85), lineWidth: Self.width + 2)
                Rectangle()
                    .strokeBorder(Self.color, lineWidth: Self.width)
                label(detail: proxy.size.width >= Self.widthForDetail)
            }
        }
        .ignoresSafeArea()
        .allowsHitTesting(false)
    }

    /// Das Wort oben in der Mitte, am Rahmen hängend.
    private func label(detail: Bool) -> some View {
        HStack(spacing: 8) {
            Image(systemName: simulation.paused ? "pause.fill" : "testtube.2")
                .font(.system(size: 15, weight: .bold))
            Text(simulation.title)
                .font(.system(size: 17, weight: .heavy))
            if detail {
                Text(simulation.detail)
                    .font(.system(size: 15, weight: .semibold))
            }
        }
        .lineLimit(1)
        .foregroundStyle(.black)
        .padding(.horizontal, 16)
        .frame(height: 30)
        .background(
            Self.color,
            in: UnevenRoundedRectangle(bottomLeadingRadius: 12, bottomTrailingRadius: 12)
        )
        .overlay {
            UnevenRoundedRectangle(bottomLeadingRadius: 12, bottomTrailingRadius: 12)
                .strokeBorder(Color.black.opacity(0.85), lineWidth: 1)
        }
        .padding(.top, Self.width - 1)
        .frame(maxWidth: .infinity)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("\(simulation.title). \(simulation.detail)")
    }
}
