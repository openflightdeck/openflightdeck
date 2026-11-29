// OpenFlightDeck für das iPad. Die App zeichnet und liest Sensoren; was
// fliegerisch stimmen muss, rechnet der Rust-Kern (OFDCore).

import SwiftUI

@main
struct OpenFlightDeckApp: App {
    @State private var model = AppModel()

    var body: some Scene {
        WindowGroup {
            ContentView(model: model)
                .preferredColorScheme(model.hud.night ? .dark : .light)
                .onAppear { model.start() }
        }
    }
}
