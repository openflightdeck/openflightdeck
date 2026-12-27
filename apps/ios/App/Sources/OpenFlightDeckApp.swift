// OpenFlightDeck für das iPad. Die App zeichnet und liest Sensoren; was
// fliegerisch stimmen muss, rechnet der Rust-Kern (OFDCore).

import SwiftUI

@main
struct OpenFlightDeckApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup {
            ContentView(model: model)
                // Blau ist in der App keine Farbe für Knöpfe und Zeichen
                // (UX-021): Zeichen stehen in der Farbe der Schrift. Die
                // Schalter bleiben grün.
                .tint(Color.primary)
                .toggleStyle(SwitchToggleStyle(tint: .green))
                .preferredColorScheme(model.hud.night ? .dark : .light)
                .onAppear { model.start() }
        }
    }
}
