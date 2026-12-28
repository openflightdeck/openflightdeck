import Foundation
import Observation
import OFDCore
import QuartzCore
import UIKit

/// Was die Bedienelemente über der Karte zeigen. Nur wenn sich hier etwas
/// ändert, zeichnet SwiftUI neu; die Karte selbst läuft an SwiftUI vorbei.
struct Hud: Equatable {
    var trackUp = true
    var follow = true
    var night = false
    var simulating = false
    /// Die Simulation, solange sie läuft oder angehalten ist (UX-040): Dann
    /// steht der gelbe Rahmen um den ganzen Bildschirm.
    var simulation: SimulationView?
    /// Das QNH, mit dem gerechnet wird: das eingegebene oder das der
    /// nächsten Wetterstation.
    var qnh = "–"
    /// Die Station, von der das QNH stammt, wenn es nicht eingegeben ist
    /// (WX-008).
    var qnhStation: String?
    /// Woher das QNH stammt, in Worten.
    var qnhSource: String?
    /// Das QNH als Zeile im Navlog im Flug: Wert und Herkunft vom Kern.
    var qnhLine: QnhLineView?
    /// Der Bereich der App und der Flug, wie der Kern sie nennt.
    var phase = PhaseHud()
    /// Kraftstoff im Flug als Uhrzeiten, sobald der Kern sie nennt
    /// (FUEL-002).
    var fuel: FuelHud?
    /// Was eine angetippte Zeile gerade auf der Karte hervorhebt.
    var focus: String?
    /// Das Feld Flugdaten (UX-002); fehlt in Bereichen ohne es und wenn die
    /// Ebene „Flugdaten“ aus ist.
    var flightData: FlightDataView?
    /// Die Meldungen links oben, von oben nach unten (UX-003).
    var messages: [MessageView] = []
    /// Was hinter „Ebenen“ liegt (UX-004).
    var layers = LayersView(groups: [], appearanceLabel: "", themes: [], orientations: [], profile: false, mapStamp: 0)
    /// Was hinter „Menü“ liegt (UX-007).
    var menu = MenuView(
        phases: [],
        items: [],
        settings: MenuItemView(entry: .settings, label: Design.words.settings, detail: nil)
    )
    /// Die Quellenzeile unten links (UX-009).
    var sources = SourceLineView(main: "", extras: [], spoken: "")
    /// In der Planung: ob die Seite oder die Karte zu sehen ist (UX-010).
    /// Die App beginnt mit der Karte (UX-044).
    var planView: PlanViewKind = .map
    /// Der Schritt der Planung, der offen ist.
    var planStep: PlanStepKind = .route
    /// Ob der Pilot das Höhenprofil der Seite Planung aus- oder eingeklappt
    /// hat; ohne Wahl richtet sich die Seite nach dem Format.
    var planProfileOpen: Bool?
    /// Die offenen Seiten über dem Bereich (UX-021), die sichtbare zuletzt.
    var pages: [PageFrameView] = []
    /// Das sichtbare Blatt über der Karte (UX-030), wie der Kern es hält.
    var sheet: SheetFrameView?
    /// Was sich an der Route im Flug ändern lässt (UX-031).
    var routeChanges: RouteChangesView?
    /// In der Nachbereitung: ob die Seite oder die Karte zu sehen ist.
    var debriefView: PlanViewKind = .map
}

/// Kraftstoff im Flug: gerechnet, nicht gemessen.
struct FuelHud: Equatable {
    /// Bis zu dieser Uhrzeit reicht der Kraftstoff, in Ortszeit.
    var dryAt = ""
    /// Ab dieser Uhrzeit wird die Reserve angegriffen, in Ortszeit.
    var reserveAt = ""
}

/// Der Bereich und der Flug für die Anzeige. Zeiten stehen schon als Text
/// da, damit SwiftUI nur neu zeichnet, wenn sich eine Ziffer ändert.
struct PhaseHud: Equatable {
    var phase: PhaseKind = .plan
    var label = Design.words.phasePlan
    /// Was der Bereich zeigt; die Oberfläche richtet sich danach.
    var content = PhaseContentView(
        dataBar: false, guidance: false, nextZone: false, directTo: false,
        positionNotice: false, routeEditing: true, routeChanges: false, planningInputs: true, navlog: true,
        dataAndSettings: true, profile: true, flightSummary: false, planPage: true
    )
    /// Ob sich das Flugzeug bewegt.
    var moving = false
    /// Ob der Kern „Flug beenden“ anbietet.
    var offerEnd = false
    /// Der laufende Flug.
    var flight: FlightHud?
    /// Der zuletzt beendete Flug.
    var lastFlight: FlightHud?
}

/// Ein Flug mit seinen Zeiten als Text.
struct FlightHud: Equatable {
    var flightTime = "0:00"
    var blockTime = "0:00"
    var flown = "–"
    var moved = "–"
    var landings = 0
    var airborne = false
    var takeoffUnseen = false
    var offBlock: String?
    var takeoff: String?
    var landing: String?
    var onBlock: String?
    var ended: String?
    var simulated = false

    init(_ flight: FlightReportView) {
        flightTime = Format.hoursMinutes(flight.flightTimeS)
        blockTime = Format.hoursMinutes(flight.blockTimeS)
        flown = Format.nauticalMiles(flight.flownNm)
        moved = Format.nauticalMiles(flight.movedNm)
        landings = Int(flight.landings)
        airborne = flight.airborne
        takeoffUnseen = flight.takeoffUnseen
        offBlock = flight.offBlock
        takeoff = flight.takeoff
        landing = flight.landing
        onBlock = flight.onBlock
        ended = flight.ended
        simulated = flight.simulated
    }
}

/// Womit das Navlog vor M7c rechnete: ein Satz Werte für jede Route. Die App
/// liest ihn nur noch einmal, um daraus das erste Flugzeug und den ersten
/// Flug zu machen (ACFT-004).
struct PlanningSettings: Equatable, Codable {
    var trueAirspeedKt: Double?
    var windFromDeg: Double?
    var windSpeedKt: Double?
    var fuelFlowLph: Double?
    var reserveMin: Double = 30
    /// Geplante Reiseflughöhe in Fuß über dem Meer.
    var altitudeFt: Double?
}

/// Die Schwellen der Luftraumwarnungen, wie der Pilot sie eingestellt hat.
struct AlertPreferences: Equatable, Codable {
    var noticeS: Double = 180
    var cautionS: Double = 120
    var warningS: Double = 60
    var verticalMarginFt: Double = 200
    /// Ob bei einer Warnung ein Ton ertönt.
    var sound = true
}

/// Der Wunsch, zu einer Eingabe zu rollen (FPL-002). Die Kennung
/// unterscheidet zwei Tipps auf dieselbe Lücke.
struct EntryJump<Entry: Equatable>: Equatable {
    let entry: Entry
    let id = UUID()
}

/// Verbindet Oberfläche und Kern: reicht Aktionen als Commands weiter und
/// holt in festem Takt den Stand ab.
@Observable
@MainActor
final class AppModel {
    private(set) var hud = Hud()
    /// Ob der erste Stand des Kerns da ist. Vorher weiß eine Seite nicht,
    /// welche Meldungen es gibt, und legt ihren Platz noch nicht fest
    /// (UX-042).
    private(set) var started = false
    /// Zählt hoch, wenn die Karte ihren Stil neu laden muss: nach einem
    /// Wechsel des Farbschemas oder der Pakete.
    private(set) var styleVersion = 0
    /// Meldung, wenn der Kern nicht starten konnte oder eine Aktion scheitert.
    var message: String?
    var inspection: InspectionView?
    /// Die Route, wie der Kern sie nach dem letzten Schritt gemeldet hat.
    private(set) var route: RouteView?
    /// Die angelegten Flugzeuge.
    private(set) var aircraft: [AircraftView] = []
    /// Die Liste „Flüge“, wie der Kern sie zuletzt genannt hat.
    private(set) var flights: [FlightEntryView] = []
    /// Die Liste „Briefing“ für den offenen Flug.
    private(set) var briefing: [BriefingRowView] = []
    /// Masse und Schwerpunkt des offenen Flugs (WB-003).
    private(set) var loading: LoadingView?
    /// Die Checklisten des offenen Flugs mit ihrem Stand (CHK-002).
    private(set) var checklists: ChecklistBoardView?
    /// Das Logbuch, wie der Kern es zuletzt genannt hat.
    private(set) var logbook: LogbookScreenView?
    /// Die Route, wie „Karte“ sie zuletzt auf der Karte gezeigt hat.
    @ObservationIgnored private var routeOnMap: [RouteWaypointView] = []
    /// Die Seite Planung, wie der Kern sie zuletzt genannt hat (UX-010):
    /// Überschrift, Ergebnis, Stand der vier Schritte.
    private(set) var planPage: PlanPageView?
    /// Ob die Seite Planung über der Karte liegt: im Bereich Planung,
    /// solange nicht die Karte gewählt ist.
    var showsPlanPage: Bool { hud.phase.content.planPage && hud.planView == .page }
    /// Das Blatt über der Karte (UX-030); `nil`, solange keines zu sehen
    /// ist. Welches offen ist und in welcher Höhe, hält der Kern.
    var sheet: SheetFrameView? { hud.sheet }
    /// Die Seite, die über dem Bereich liegt (UX-021); `nil`, solange der
    /// Bereich selbst zu sehen ist. Welche Seiten offen sind, hält der Kern.
    var page: PageFrameView? { hud.pages.last }
    /// Die Eingabe in der Planung, zu der eine Lücke im Flugplan geführt
    /// hat (FPL-002). Die Seite Planung rollt hin und nimmt den Wunsch
    /// dabei weg.
    var planJump: EntryJump<PlanEntryKind>?
    /// Dasselbe für die Seite „Flugzeug ändern“.
    var aircraftJump: EntryJump<AircraftEntryKind>?
    /// Die Seite Nachbereitung, wie der Kern sie zuletzt genannt hat.
    private(set) var debriefPage: DebriefPageView?
    /// Ob die Seite Nachbereitung über der Karte liegt.
    var showsDebriefPage: Bool { hud.phase.content.flightSummary && hud.debriefView == .page }
    /// Ob die Karte gerade verdeckt ist: von einer Seite, von der Planung
    /// oder von der Nachbereitung.
    var coversMap: Bool { page != nil || showsPlanPage || showsDebriefPage }
    /// Das Flugzeug, dessen Angaben gerade getippt werden. Die Eingabe
    /// liegt hier und nicht in der Seite, damit sie den Weg zum Beladeblatt
    /// und zu einer Checkliste und zurück übersteht.
    var aircraftEdit: Editing<AircraftDraft>?
    /// Die Checkliste, die gerade geschrieben wird.
    var checklistEdit: Editing<ChecklistDraft>?
    /// Der Eintrag des Logbuchs, der gerade geändert wird.
    var logEdit: Editing<LogDraft>?
    /// Fragt die sichtbare Seite, bevor sie verlassen wird.
    @ObservationIgnored private var pageGuard: (id: UUID, ask: (@escaping () -> Void) -> Bool)?
    /// Die nächsten Flugplätze, wie der Kern sie zuletzt genannt hat; mit
    /// dem Grund, wenn es gerade keine Position gibt.
    private(set) var nearest: Result<[NearbyAirportView], NearestUnavailable> = .success([])
    /// Ob das Band mit dem Höhenprofil unter der Karte steht: wenn der
    /// Bereich es vorsieht und die Ebene „Höhenprofil“ an ist.
    var showsProfile: Bool { hud.layers.profile && hud.phase.content.profile }
    /// Ob das Band ausgeklappt ist.
    var profileExpanded = false
    /// Wie viel das Band unten von der Karte verdeckt, in Punkten.
    var bottomCover: CGFloat {
        guard showsProfile else { return 0 }
        return (profileExpanded ? Design.bandOpenHeight : Design.bandHeight) + Design.gap
    }
    /// Das Profil, wie der Kern es zuletzt gerechnet hat.
    private(set) var profile: ProfileView?
    /// Warum es gerade kein Profil gibt.
    private(set) var profileProblem: String?
    /// Das QNH in Hektopascal. Es gilt nur für diese Sitzung: Ein QNH von
    /// gestern wäre schlechter als keines.
    private(set) var qnhHpa: Double?
    /// Die Schwellen der Warnungen.
    private(set) var alertPreferences = AlertPreferences()
    /// Der Bereich, in den der Pilot wechseln will, solange der Kern dafür
    /// eine Bestätigung verlangt, weil sich das Flugzeug bewegt.
    var phaseToConfirm: PhaseKind?
    /// Ob die Eingabe des QNH im Flug offen ist.
    var asksQnh = false

    @ObservationIgnored let core: FlightDeck?
    @ObservationIgnored let downloads: PackageDownloads
    /// Hört auf den Verkehrsempfänger; fehlt, wenn der Kern nicht läuft.
    @ObservationIgnored let traffic: TrafficSource?
    @ObservationIgnored private let weather: WeatherLoader?
    /// Holt den Höhenwind für den offenen Flug (WX-004).
    @ObservationIgnored private let winds: WindsLoader?
    /// Holt das NOTAM-Paket von der Ablage des Laufs (NTM-006); fehlt,
    /// wenn der Bau keinen Zugang zur Ablage mitbringt.
    @ObservationIgnored private let notamFeed: NotamFeedLoader?
    /// Hält Navigationsdaten und Luftfahrtlayer von selbst aktuell und
    /// kennt die Angebote großer Pakete (APP-008).
    @ObservationIgnored private let updates: UpdateLoader?
    /// Bekommt in jedem Takt den Stand für Kamera und Overlay.
    @ObservationIgnored var onFrame: ((Frame) -> Void)?
    /// Nennt die Mitte der Karte, als Bezugsort für die Suche.
    @ObservationIgnored var mapCenter: (() -> (latitude: Double, longitude: Double))?
    /// Bringt die ganze Route in den sichtbaren Teil der Karte: gleitend
    /// (`true`) oder mit einem Sprung.
    @ObservationIgnored var onShowRoute: (([RouteWaypointView], Bool) -> Void)?
    /// Bringt den Ort einer angetippten Zeile in den sichtbaren Teil der
    /// Karte.
    @ObservationIgnored var onFocus: ((FocusView) -> Void)?
    @ObservationIgnored private let location = LocationSource()
    @ObservationIgnored private var link: CADisplayLink?
    @ObservationIgnored private let sound = AlertSound()
    /// Der gelbe Rahmen der Simulation, in einem eigenen Fenster über allem.
    @ObservationIgnored private let simulationFrame = SimulationFrame()
    /// Wie viele Warntöne der Kern bisher gezählt hat.
    @ObservationIgnored private var heardSounds: UInt64 = 0
    @ObservationIgnored private var ticks = 0
    /// Woran die App merkt, dass Bereich und Flug neu zu sichern sind.
    @ObservationIgnored private var savedSession = SessionMark()
    @ObservationIgnored private var sessionSavedAt: CFTimeInterval = 0
    /// Die zuletzt angetippte Zeile, deren Ort die Karte zeigt.
    @ObservationIgnored private var lastFocus: FocusInput?

    /// Takt der Anzeige in Hertz. Der Kern meldet den Verlust der Position
    /// 1,8 s nach dem letzten Fix; mit diesem Takt steht der Hinweis nach
    /// höchstens 1,9 s auf dem Bildschirm (MAP-004).
    static let ticksPerSecond = 10

    init() {
        let library = FileManager.default.urls(for: .libraryDirectory, in: .userDomainMask)[0]
        // Ordner ohne Leerzeichen im Namen, damit die Adressen der Kacheln
        // schlicht bleiben.
        var packages = library.appendingPathComponent("Pakete", isDirectory: true)
        let staging = library.appendingPathComponent("Pakete-Arbeit", isDirectory: true)
        try? FileManager.default.createDirectory(at: packages, withIntermediateDirectories: true)
        // Die Pakete lassen sich jederzeit neu laden und gehören nicht ins Backup.
        var values = URLResourceValues()
        values.isExcludedFromBackup = true
        try? packages.setResourceValues(values)

        // Die Schriften der Karte liegen im Bündel. Fehlen sie, zeichnet der
        // Kern einen Stil ohne Beschriftung, statt nach Schriften zu fragen,
        // die es nicht gibt.
        var glyphs = Bundle.main.url(forResource: "Schriften", withExtension: nil)
        if let folder = glyphs,
           !FileManager.default.fileExists(atPath: folder.appendingPathComponent("NotoSans-Regular/0-255.pbf").path) {
            glyphs = nil
        }
        do {
            core = try FlightDeck(
                packagesDir: packages.path,
                stagingDir: staging.path,
                glyphsDir: glyphs?.path
            )
        } catch {
            core = nil
            message = "Der Kern startet nicht: \(Format.reason(error))"
        }
        downloads = PackageDownloads(core: core)
        traffic = core.map { TrafficSource(core: $0) }
        weather = core.map { WeatherLoader(core: $0) }
        winds = core.map { WindsLoader(core: $0) }
        notamFeed = core.flatMap { NotamFeedLoader(core: $0) }
        let downloads = self.downloads
        updates = core.map { UpdateLoader(core: $0, downloads: downloads) }
        downloads.onInstalled = { [weak self] in self?.dataChanged() }
    }

    func start() {
        guard link == nil, let core else { return }
        location.onFix = { [weak self] fix in
            // Ein abgelehnter Fix ändert nichts; der Kern zeigt dann weiter
            // den letzten gültigen oder meldet den Verlust.
            try? self?.core?.reportPosition(fix: fix)
            self?.watchInBackground()
        }
        location.onUnavailable = { [weak self] time in
            try? self?.core?.reportPositionUnavailable(monotonicS: time)
        }
        location.start()
        // Die Karte wird im Flug angesehen, nicht bedient: Der Bildschirm
        // darf sich nicht von selbst sperren.
        UIApplication.shared.isIdleTimerDisabled = true

        let arguments = UserDefaults.standard
        // Uhrzeiten in den Sätzen des Kerns stehen als Ortszeit da.
        core.setLocalOffset(secondsEast: Int32(TimeZone.current.secondsFromGMT()))
        sound.prepare()
        restoreAlertPreferences()
        restoreArrivalSheet()
        restoreLayers()
        // Für Bildschirmfotos und zum Ausprobieren: Farbschema und
        // Ausrichtung fest vorgeben, ohne die gesicherte Wahl zu ändern.
        if arguments.bool(forKey: "ofdNight") { try? core.setTheme(choice: .night) }
        if arguments.bool(forKey: "ofdDay") { try? core.setTheme(choice: .day) }
        if arguments.bool(forKey: "ofdNorthUp") { try? core.setTrackUp(trackUp: false) }
        // `-ofdRadar YES` oder `NO` schaltet das Radar für diesen Start.
        if UserDefaults.standard.volatileDomain(forName: UserDefaults.argumentDomain)[Self.radarKey] != nil {
            try? core.setLayer(layer: .radar, on: arguments.bool(forKey: Self.radarKey))
        }
        restoreFlights()
        restoreLogbook()
        restoreSession()
        // Das Wetter von zuletzt steht mit seinem Alter gleich wieder da;
        // neues kommt, sobald es Netz gibt. Mit ihm kann sich das QNH
        // ändern, und damit Navlog und „Briefing“.
        weather?.onChanged = { [weak self] in self?.reloadRoute() }
        // `-ofdNoWeather YES`: für Bildschirmfotos ohne Wetter. Dann wird
        // weder der letzte Bestand geholt noch geladen.
        let withoutWeather = arguments.bool(forKey: "ofdNoWeather")
        if !withoutWeather { weather?.start() }
        // Der Höhenwind von zuletzt steht mit seinem Alter gleich wieder da.
        // Kommt ein neuer, rechnet der Kern das Navlog damit neu.
        winds?.onChanged = { [weak self] in self?.reloadRoute() }
        winds?.start()
        // Ein neues NOTAM-Paket gilt im Kern sofort; die Route zeigt dann,
        // was es für den Flug bedeutet. `-ofdNoNotamFeed YES`: für
        // Bildschirmfotos mit einem festen Stand.
        notamFeed?.onChanged = { [weak self] in self?.reloadRoute() }
        if !arguments.bool(forKey: "ofdNoNotamFeed") { notamFeed?.start() }
        // Neue Luftfahrtdaten holt die App von selbst; gelten sie, lädt die
        // Karte ihren Stil neu und die Route rechnet mit ihnen.
        // `-ofdNoUpdates YES`: für Bildschirmfotos mit einem festen Stand.
        updates?.restore()
        updates?.onChanged = { [weak self] in self?.dataChanged() }
        if !arguments.bool(forKey: "ofdNoUpdates") { updates?.start() }
        traffic?.restore()
        // Der erste Stand steht da, bevor der Takt beginnt. Die App beginnt
        // in jedem Bereich mit der Karte (UX-044); die Seite Planung liegt
        // darunter und blitzt nicht auf.
        if let frame = try? core.frame(monotonicS: CACurrentMediaTime(), unixS: Date().timeIntervalSince1970) {
            hud = Self.hud(from: frame)
        }
        started = true
        // Nach der Route, damit die Simulation sie abfliegt.
        if arguments.bool(forKey: "ofdSimulation") { setSimulation(true) }
        if arguments.bool(forKey: "ofdSimFlight") { simulateFlight() }
        if arguments.bool(forKey: "ofdProfile") { profileExpanded = true }
        #if DEBUG
        // Nur für Bildschirmfotos: die App in einem Bereich beginnen lassen.
        if let wanted = arguments.string(forKey: "ofdPhase") {
            let phase: PhaseKind? = ["plan": .plan, "fly": .fly, "debrief": .debrief][wanted]
            if let phase { confirmPhase(phase) }
        }
        // Nur für Bildschirmfotos: die Planung in einem Schritt oder auf der
        // Karte beginnen lassen.
        if let wanted = arguments.string(forKey: "ofdPlanStep") {
            let step: PlanStepKind? = [
                "route": .route, "aircraft": .aircraft, "navlog": .navlog, "briefing": .briefing,
            ][wanted]
            if let step { setPlanStep(step) }
        }
        switch arguments.string(forKey: "ofdPlanView") {
        case "map": setPlanView(.map)
        case "page": setPlanView(.page)
        default: break
        }
        // Nur für Bildschirmfotos: den Bildschirm „Einstellungen“ oder das Blatt
        // eines Flugplatzes öffnen, dieses erst, wenn das Wetter da ist.
        if arguments.bool(forKey: "ofdData") { openPage(.settings(section: nil)) }
        if arguments.bool(forKey: "ofdNotams") { openPage(.notams) }
        if arguments.bool(forKey: "ofdFlightPlan") { openPage(.flightPlan) }
        // Nur für Bildschirmfotos: eine Seite öffnen, die Einstellungen bei
        // einem Abschnitt, die Nachbereitung auf der Karte. Das Logbuch
        // öffnet `-ofdPage logbook`: Ein Startargument `-ofdLogbook` hieße
        // wie der Schlüssel, unter dem das Logbuch abgelegt ist, und
        // verdeckte es für diesen Start.
        switch arguments.string(forKey: "ofdPage") {
        case "flights": open(.flights)
        case "logbook": open(.logbook)
        case "aircraft": open(.aircraft)
        case "aircraft-edit":
            if let id = route?.flight.aircraft?.id { openPage(.aircraftEdit(aircraft: id)) }
        case "load-sheet":
            if let id = route?.flight.aircraft?.id {
                openPage(.aircraftEdit(aircraft: id))
                openPage(.loadSheet)
            }
        case "debrief-map": setDebriefView(.map)
        case "debrief": setDebriefView(.page)
        default: break
        }
        if let wanted = arguments.string(forKey: "ofdSettings") {
            let section: SettingsSectionKind? = [
                "data": .data, "weather": .weather, "traffic": .traffic, "alerts": .alerts,
                "sources": .sources, "about": .about,
            ][wanted]
            if let section { openPage(.settings(section: section)) }
        }
        // Nur für Bildschirmfotos: mit einem Blatt beginnen, in einer Höhe.
        // `-ofdPlan YES` öffnet wie früher das Navlog.
        let wantedSheet = arguments.string(forKey: "ofdSheet") ?? (arguments.bool(forKey: "ofdPlan") ? "navlog" : nil)
        switch wantedSheet {
        case "navlog": openSheet(.navlog)
        case "nearest": openSheet(.nearest)
        case "checklists": openSheet(.checklists)
        case "checklist":
            openSheet(.checklists)
            if let id = checklists?.next ?? checklists?.lists.first?.id { openSheet(.checklist(checklist: id)) }
        default: break
        }
        if let wanted = arguments.string(forKey: "ofdSheetHeight") {
            let height: SheetHeightKind? = ["low": .low, "half": .half, "high": .high][wanted]
            if let height, sheet != nil { setSheetHeight(height) }
        }
        if let code = arguments.string(forKey: "ofdAirport") {
            Task { [weak self] in
                for _ in 0..<60 {
                    if withoutWeather || self?.weatherStatus()?.loaded == true { break }
                    try? await Task.sleep(for: .milliseconds(500))
                }
                if let key = self?.search(code).first(where: { $0.isAirport })?.key {
                    self?.showAirport(key)
                }
            }
        }
        #endif

        let link = CADisplayLink(target: DisplayLinkTarget { [weak self] in self?.tick() },
                                 selector: #selector(DisplayLinkTarget.fire))
        let rate = Float(Self.ticksPerSecond)
        link.preferredFrameRateRange = CAFrameRateRange(minimum: rate, maximum: rate, preferred: rate)
        link.add(to: .main, forMode: .common)
        self.link = link

        // Beim Start prüft der Kern große Dateien nur gegen ihre Größe; die
        // volle Prüfung läuft hier nach, ohne die Anzeige aufzuhalten.
        Task.detached(priority: .utility) { [weak self] in
            try? core.verifyPackages()
            await self?.dataChanged()
        }
        if hudNeedsData(core) { openPage(.settings(section: .data)) }
    }

    private func hudNeedsData(_ core: FlightDeck) -> Bool {
        guard let frame = try? core.frame(monotonicS: CACurrentMediaTime(), unixS: Date().timeIntervalSince1970) else {
            return false
        }
        return frame.dataNotices.contains { $0.contains("nicht geladen") }
    }

    private func tick() {
        guard let core else { return }
        do {
            let frame = try core.frame(
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
            onFrame?(frame)
            let next = Self.hud(from: frame)
            if next.phase.phase != hud.phase.phase { phaseChanged(to: next.phase.phase) }
            // Mit „Flug beenden“ hält der Kern die Zeiten am Flug fest.
            // Dabei schreibt er auch den Eintrag ins Logbuch (LOG-001).
            if next.phase.lastFlight?.ended != hud.phase.lastFlight?.ended {
                saveFlights()
                saveLogbook()
            }
            // Wechselt das Farbschema, von Hand oder weil die Sonne unter-
            // oder aufgeht, lädt die Karte ihren Stil neu (UX-006).
            if next.night != hud.night { styleVersion += 1 }
            let pagesChanged = next.pages != hud.pages
            // Der Rahmen der Simulation folgt dem Kern in jedem Takt und
            // hängt an keiner Ansicht: Er steht, solange der Kern die
            // Simulation nennt (UX-040).
            simulationFrame.show(next.simulation, night: next.night)
            if next != hud { hud = next }
            if pagesChanged { tidyDrafts() }
            ring(frame)
            keepSession(frame)
            ticks += 1
            // Das Profil einmal je Sekunde: Im Flug wandert es mit.
            if showsProfile, ticks % Self.ticksPerSecond == 0 { refreshProfile() }
            // Die Seite Planung alle zehn Sekunden: Das Alter der Daten und
            // die Zeit bis zum Abflug ändern sich auch ohne Eingabe.
            if showsPlanPage, ticks % (10 * Self.ticksPerSecond) == 0 { refreshBriefing() }
            // Die Seite Nachbereitung einmal je Sekunde: Sie nennt, wie
            // lange der Flug her ist.
            if hud.phase.content.flightSummary, ticks % Self.ticksPerSecond == 0 { refreshDebrief() }
        } catch {
            message = Format.reason(error)
        }
    }

    /// Spielt den Warnton, wenn der Kern seit dem letzten Mal einen gezählt
    /// hat.
    private func ring(_ frame: Frame) {
        guard frame.alertSounds != heardSounds else { return }
        let first = frame.alertSounds > heardSounds
        heardSounds = frame.alertSounds
        guard first, alertPreferences.sound else { return }
        sound.play()
        if UIApplication.shared.applicationState != .active,
           let alert = frame.messages.first(where: { $0.kind == .alert }) {
            sound.notify(title: alert.title, body: alert.detail ?? "")
        }
    }

    /// Bei gesperrtem Bildschirm läuft der Anzeigetakt nicht. Die Fixe
    /// kommen weiter, und der Kern rechnet die Warnungen mit jedem Fix; hier
    /// wird nachgesehen, ob ein Ton fällig ist (ALR-009). Auch Bereich und
    /// Flug werden dabei gesichert.
    private func watchInBackground() {
        guard UIApplication.shared.applicationState != .active, let core else { return }
        if let frame = try? core.frame(monotonicS: CACurrentMediaTime(), unixS: Date().timeIntervalSince1970) {
            ring(frame)
            keepSession(frame)
        }
    }

    private static func hud(from frame: Frame) -> Hud {
        var hud = Hud()
        hud.trackUp = frame.trackUp
        hud.follow = frame.follow
        hud.night = frame.night
        hud.simulating = frame.simulating
        hud.simulation = frame.simulation
        hud.qnh = frame.qnhHpa.map { String(format: "%.0f", $0) } ?? "–"
        hud.qnhStation = frame.qnhStation
        hud.qnhSource = frame.qnhSource
        hud.qnhLine = frame.qnhLine
        hud.phase = PhaseHud(
            phase: frame.phase.phase,
            label: frame.phase.label,
            content: frame.phase.content,
            moving: frame.phase.moving,
            offerEnd: frame.phase.offerEnd,
            flight: frame.phase.flight.map(FlightHud.init),
            lastFlight: frame.phase.lastFlight.map(FlightHud.init)
        )
        hud.focus = frame.focus
        if let fuel = frame.fuel {
            hud.fuel = FuelHud(
                dryAt: Format.clock(fuel.dryAtUnixS),
                reserveAt: Format.clock(fuel.reserveAtUnixS)
            )
        }
        // Flugdaten, Meldungen, Ebenen, Menü und Quellenzeile kommen fertig
        // formuliert aus dem Kern.
        hud.flightData = frame.flightData
        hud.messages = frame.messages
        hud.layers = frame.layers
        hud.menu = frame.menu
        hud.sources = frame.sources
        hud.planView = frame.planView
        hud.planStep = frame.planStep
        hud.planProfileOpen = frame.planProfileOpen
        hud.pages = frame.pages
        hud.sheet = frame.sheet
        hud.routeChanges = frame.routeChanges
        hud.debriefView = frame.debriefView
        return hud
    }

    // Jede Aktion der Oberfläche ist ein Command des Kerns.

    private func run(_ action: (FlightDeck) throws -> Void) {
        guard let core else { return }
        do { try action(core) } catch { message = Format.reason(error) }
    }

    // MARK: Ebenen

    private static let layersKey = "ofdLayers"
    /// Wo die Wahl des Radars lag, bevor es die Ebenen gab.
    private static let radarKey = "ofdRadar"

    /// Schaltet eine Kachel unter „Ebenen“ (UX-004).
    func setLayer(_ layer: LayerKind, _ on: Bool) {
        run { try $0.setLayer(layer: layer, on: on) }
        saveLayers()
        if layer == .profile, on { refreshProfile(force: true) }
    }

    /// Zeigt das Höhenprofil ausgeklappt: für die Zeilen der Planung, die
    /// dorthin führen.
    func showProfile() {
        if !hud.layers.profile { setLayer(.profile, true) }
        profileExpanded = true
    }

    /// Wählt das Farbschema: Tag, Nacht oder Automatisch (UX-006). Den Stil
    /// der Karte lädt der nächste Takt neu, wenn er sich dadurch ändert.
    func setTheme(_ choice: ThemeChoiceKind) {
        run { try $0.setTheme(choice: choice) }
        saveLayers()
    }

    /// Wählt die Ausrichtung der Karte: Kurs oben oder Nord oben.
    func setTrackUp(_ trackUp: Bool) {
        run { try $0.setTrackUp(trackUp: trackUp) }
        saveLayers()
    }

    /// Legt die Wahl unter „Ebenen“ ab, damit sie einen Neustart übersteht.
    private func saveLayers() {
        guard let core else { return }
        UserDefaults.standard.set(core.layersSnapshot(), forKey: Self.layersKey)
    }

    /// Holt die Wahl unter „Ebenen“ zurück. Gibt es noch keine, zählt die
    /// Wahl des Radars aus der Zeit davor.
    private func restoreLayers() {
        guard let core else { return }
        let defaults = UserDefaults.standard
        if let snapshot = defaults.string(forKey: Self.layersKey) {
            // Ein unlesbarer Stand ändert nichts; es gilt die Vorgabe.
            try? core.restoreLayers(snapshot: snapshot)
        } else if defaults.bool(forKey: Self.radarKey) {
            try? core.setLayer(layer: .radar, on: true)
            saveLayers()
        }
        // Die Karte kann ihren Stil schon vorher geladen haben.
        styleVersion += 1
    }

    /// Die Schichten des Kartenstils, die zu einer Ebene gehören, mit der
    /// Angabe, ob sie zu sehen sind.
    func mapLayers() -> [MapLayerView] {
        core?.mapLayers() ?? []
    }

    // MARK: Meldungen und Menü

    /// Tut, was ein Tipp auf eine Meldung tut. Was das ist, sagt der Kern.
    func perform(_ action: MessageActionView) {
        switch action {
        case .none, .showAll:
            break
        case .acknowledge(let source, let recordId):
            run { _ = try $0.acknowledgeAlert(source: source, recordId: recordId) }
        case .showAirspace(let source, let recordId):
            focus(.airspace(source: source, recordId: recordId))
        case .forgetReceiver:
            forgetSilentReceiver()
        case .endDirectTo:
            endDirectTo()
        case .undoRouteChange:
            undoRouteChange()
        case .clearHighlight:
            clearFocus()
        case .endFlight:
            setPhase(.debrief)
        case .pauseSimulation:
            run { _ = try $0.pauseSimulation(monotonicS: CACurrentMediaTime()) }
            tick()
        case .resumeSimulation:
            run { _ = try $0.resumeSimulation(monotonicS: CACurrentMediaTime()) }
            tick()
        case .endSimulation:
            endSimulation()
        case .openAirport(let key):
            showAirport(key)
        case .loadPackage(let package):
            // Das Paket lädt wie eines, das unter „Einstellungen“ gewählt
            // ist; dort steht auch, wie weit es ist.
            updates?.accept(package)
            openPage(.settings(section: .data))
            tick()
        case .postponePackage(let package):
            updates?.later(package)
            tick()
        }
    }

    /// Der Stand des Nachsehens nach neuen Daten, für „Einstellungen“.
    func updateStatus() -> UpdateStatusView? {
        updates?.status()
    }

    /// Stellt „Nur im WLAN laden“ an oder ab und merkt es sich.
    func setUpdatesWifiOnly(_ on: Bool) {
        updates?.setWifiOnly(on)
    }

    /// Öffnet, wohin eine Zeile des Menüs führt.
    func open(_ entry: MenuEntryKind) {
        switch entry {
        case .flights:
            refreshFlights()
            openPage(.flights)
        case .aircraft:
            refreshAircraft()
            openPage(.aircraft)
        case .checklists:
            openSheet(.checklists)
        case .navlog:
            // Ein zweiter Tipp schließt das Blatt wieder.
            if sheet?.sheet == .navlog { closeSheets() } else { openSheet(.navlog) }
        case .logbook:
            refreshLogbook()
            openPage(.logbook)
        case .settings:
            openPage(.settings(section: nil))
        }
    }

    /// Öffnet die Einstellungen bei den Quellen (UX-009).
    func openSources() {
        openPage(.settings(section: .sources))
    }

    // MARK: Seiten

    /// Öffnet eine Seite über dem Bereich (UX-021). Welche Seiten offen
    /// sind, hält der Kern; der Stand steht sofort da.
    func openPage(_ page: PageRef) {
        switch page {
        case .aircraftEdit(let aircraft): beginAircraftEdit(aircraft)
        case .checklistEdit(let aircraft, let checklist): beginChecklistEdit(aircraft: aircraft, checklist: checklist)
        case .logEntry(let entry): beginLogEdit(entry)
        default: break
        }
        run { try $0.openPage(page: page) }
        tick()
    }

    /// „Zurück“: schließt die sichtbare Seite. Stehen auf ihr Eingaben, die
    /// nicht gesichert sind, fragt sie vorher nach.
    func pageBack() {
        leave { self.pageBackNow() }
    }

    /// Schließt die sichtbare Seite, ohne nachzufragen: nach dem Sichern.
    func pageBackNow() {
        // Lag unter der Seite ein Blatt, etwa die Checklisten unter der
        // Seite „Checkliste“, steht es danach wieder da: Das hält der Kern.
        run { try $0.pageBack() }
        tick()
    }

    /// Schließt alle Seiten: Der Bereich ist zu sehen.
    func closePages() {
        run { try $0.closePages() }
        tick()
    }

    // MARK: Blätter

    /// Öffnet ein Blatt über der Karte (UX-030). Welches danach zu sehen
    /// ist und in welcher Höhe, hält der Kern; der Stand steht sofort da.
    func openSheet(_ sheet: SheetRef) {
        if sheet == .nearest { refreshNearest() }
        run { try $0.openSheet(sheet: sheet) }
        tick()
    }

    /// „Zurück“ im Kopf eines Blatts: Das Blatt darunter steht wieder da.
    func sheetBack() {
        run { try $0.sheetBack() }
        tick()
    }

    /// „Schließen“: schließt alle Blätter.
    func closeSheets() {
        run { try $0.closeSheets() }
        tick()
    }

    /// Stellt die Höhe des sichtbaren Blatts.
    func setSheetHeight(_ height: SheetHeightKind) {
        run { try $0.setSheetHeight(height: height) }
        tick()
    }

    /// Wechselt in der Nachbereitung zwischen der Seite und der Karte.
    func setDebriefView(_ view: PlanViewKind) {
        run { try $0.setDebriefView(view: view) }
        hud.debriefView = view
        if view == .page { refreshDebrief() }
        // Seite oder Karte erscheint mit dem Stand, der für sie gilt: Was
        // der Kern meldet, hängt davon ab, ob die Karte zu sehen ist
        // (UX-043).
        tick()
    }

    /// Holt die Seite Nachbereitung neu vom Kern.
    func refreshDebrief() {
        guard let core else { return }
        let next = try? core.debriefPage()
        if next != debriefPage { debriefPage = next }
    }

    /// Eine Seite mit Eingaben meldet sich an: Bevor sie verlassen wird,
    /// wird `ask` gefragt. Es bekommt mit, wohin es gehen soll, und sagt,
    /// ob es gleich weitergehen darf.
    func setPageGuard(_ id: UUID, _ ask: @escaping (@escaping () -> Void) -> Bool) {
        pageGuard = (id, ask)
    }

    func clearPageGuard(_ id: UUID) {
        if pageGuard?.id == id { pageGuard = nil }
    }

    /// Führt aus, was von der sichtbaren Seite wegführt: das Menü, die
    /// Quellenzeile, „Zurück“. Stehen auf der Seite Eingaben, die nicht
    /// gesichert sind, fragt sie erst nach.
    func leave(_ action: @escaping () -> Void) {
        if page != nil, let pageGuard, !pageGuard.ask(action) { return }
        action()
    }

    /// Beginnt die Eingabe zu einem Flugzeug; `nil` ist ein neues. Steht
    /// für dasselbe Flugzeug schon eine Eingabe da, bleibt sie.
    func beginAircraftEdit(_ id: UInt64?) {
        if let kept = aircraftEdit, kept.value.aircraftId == id { return }
        let known = id.flatMap { id in aircraft.first { $0.id == id } }
        aircraftEdit = Editing(known.map(AircraftDraft.init) ?? AircraftDraft())
    }

    /// Beginnt die Eingabe zu einer Checkliste; ohne Kennung eine neue.
    func beginChecklistEdit(aircraft id: UInt64, checklist: UInt64?) {
        if let kept = checklistEdit, kept.value.aircraftId == id, kept.value.checklistId == checklist { return }
        let known = aircraft.first { $0.id == id }?.checklists.first { $0.id == checklist }
        checklistEdit = Editing(ChecklistDraft(aircraftId: id, list: checklist == nil ? nil : known))
    }

    /// Beginnt die Eingabe zu einem Eintrag des Logbuchs.
    func beginLogEdit(_ id: UInt64) {
        if let kept = logEdit, kept.value.id == id { return }
        if logbook == nil { refreshLogbook() }
        logEdit = logbook?.entries.first { $0.id == id }.map { Editing(LogDraft($0)) }
    }

    /// Die offenen Seiten haben sich geändert. Eine Eingabe, deren Seite
    /// nicht mehr offen ist, bleibt nur, wenn an ihr etwas geändert ist:
    /// Schließt der Kern die Seiten von selbst, beim Losrollen etwa, steht
    /// sie beim nächsten Öffnen wieder da.
    private func tidyDrafts() {
        let open = hud.pages.map(\.page)
        func keep<Draft>(_ edit: inout Editing<Draft>?, _ isOpen: Bool) {
            guard let current = edit, !isOpen else { return }
            if current.dirty {
                edit?.resumed = true
            } else {
                edit = nil
            }
        }
        keep(&aircraftEdit, open.contains { if case .aircraftEdit = $0 { true } else { false } })
        keep(&checklistEdit, open.contains { if case .checklistEdit = $0 { true } else { false } })
        keep(&logEdit, open.contains { if case .logEntry = $0 { true } else { false } })
    }

    func setFollow(_ follow: Bool) {
        guard follow != hud.follow else { return }
        run { try $0.setFollow(follow: follow) }
    }

    func setSimulation(_ on: Bool) {
        run { try $0.setSimulation(on: on, monotonicS: CACurrentMediaTime()) }
    }

    /// Schaltet die Simulation eines ganzen Flugs ein: vom Stand über Start
    /// und Landung bis zum Abstellen.
    func simulateFlight() {
        run { try $0.simulateFlight(monotonicS: CACurrentMediaTime()) }
    }

    /// „Simulieren“ im Briefing (UX-040): Der Kern schaltet die Simulation
    /// des ganzen Flugs ein und wechselt in den Bereich Flug. Bewegt sich
    /// das Flugzeug wirklich, lehnt er ab und sagt, warum.
    func startSimulation() {
        run {
            _ = try $0.startSimulation(
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
        }
        tick()
    }

    /// „Beenden“ in der Meldung zur Simulation: ohne Rückfrage zurück in
    /// die Planung auf das Briefing. Den simulierten Flug hält der Kern
    /// als simuliert im Logbuch fest; der Takt legt es ab.
    func endSimulation() {
        run {
            _ = try $0.endSimulation(
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
        }
        tick()
        refreshBriefing()
    }

    // MARK: Bereiche

    /// Wechselt den Bereich. Verlangt der Kern eine Bestätigung, weil sich
    /// das Flugzeug bewegt, fragt die Oberfläche nach.
    func setPhase(_ phase: PhaseKind) {
        guard phase != hud.phase.phase else {
            // Der Bereich ist schon gewählt: Eine Seite davor geht zu.
            if page != nil { closePages() }
            return
        }
        run {
            let changed = try $0.setPhase(
                phase: phase,
                confirmed: false,
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
            if !changed { phaseToConfirm = phase }
        }
    }

    /// Wechselt den Bereich, nachdem der Pilot es bestätigt hat.
    func confirmPhase(_ phase: PhaseKind) {
        phaseToConfirm = nil
        run {
            _ = try $0.setPhase(
                phase: phase,
                confirmed: true,
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
        }
    }

    /// Der Kern hat den Bereich gewechselt, von selbst beim Losrollen oder
    /// auf einen Tipp: Was nicht in den neuen Bereich gehört, geht zu.
    private func phaseChanged(to phase: PhaseKind) {
        switch phase {
        case .plan:
            refreshBriefing()
        case .fly:
            break
        case .debrief:
            refreshDebrief()
        }
        phaseToConfirm = nil
        refreshProfile(force: true)
    }

    private static let sessionKey = "ofdSession"

    /// Woran sich zeigt, dass sich an Bereich oder Flug etwas geändert hat.
    private struct SessionMark: Equatable {
        var phase: PhaseKind = .plan
        var takeoffs: UInt32 = 0
        var landings: UInt32 = 0
        var airborne = false
        var hasFlight = false
        var ended: String?
    }

    /// Holt Bereich und Flug zurück, wie die App sie zuletzt abgelegt hat.
    /// So bleibt sie nach einem Neustart im Flug im Bereich Flug.
    private func restoreSession() {
        guard let core, let snapshot = UserDefaults.standard.string(forKey: Self.sessionKey) else { return }
        // Ein unlesbarer Stand ändert nichts; die App beginnt mit Planen.
        try? core.restoreSession(
            snapshot: snapshot,
            monotonicS: CACurrentMediaTime(),
            unixS: Date().timeIntervalSince1970
        )
    }

    /// Legt Bereich und Flug ab, sobald sich etwas ändert, und im Flug jede
    /// halbe Minute, damit die Zeiten einen Neustart überstehen.
    private func keepSession(_ frame: Frame) {
        let flight = frame.phase.flight
        let mark = SessionMark(
            phase: frame.phase.phase,
            takeoffs: flight?.takeoffs ?? 0,
            landings: flight?.landings ?? 0,
            airborne: flight?.airborne ?? false,
            hasFlight: flight != nil,
            ended: frame.phase.lastFlight?.ended
        )
        let now = CACurrentMediaTime()
        let due = flight != nil && now - sessionSavedAt >= 30
        guard mark != savedSession || due, let core else { return }
        savedSession = mark
        sessionSavedAt = now
        // Solange die Simulation läuft, nennt der Kern keinen Stand, und der
        // von davor bleibt liegen.
        if let snapshot = try? core.sessionSnapshot(
            monotonicS: CACurrentMediaTime(),
            unixS: Date().timeIntervalSince1970
        ) {
            UserDefaults.standard.set(snapshot, forKey: Self.sessionKey)
        }
    }

    // MARK: Zielplatz

    private static let arrivalKey = "ofdArrivalSheet"

    /// Der Schalter „Zielplatz vor der Ankunft von selbst öffnen“ mit
    /// seinen Texten, wie der Kern sie nennt (UX-041).
    func arrivalSetting() -> ArrivalSettingView? {
        core?.arrivalSheetSetting()
    }

    /// Nennt dem Kern beim Start die gemerkte Wahl. Ohne gemerkte Wahl
    /// gilt, was der Kern von sich aus tut: Das Blatt öffnet sich.
    private func restoreArrivalSheet() {
        guard UserDefaults.standard.object(forKey: Self.arrivalKey) != nil else { return }
        try? core?.setArrivalSheetAutomatic(automatic: UserDefaults.standard.bool(forKey: Self.arrivalKey))
    }

    /// Stellt das Öffnen von selbst an oder ab und merkt es sich.
    func setArrivalSheet(automatic: Bool) {
        run { try $0.setArrivalSheetAutomatic(automatic: automatic) }
        UserDefaults.standard.set(automatic, forKey: Self.arrivalKey)
    }

    // MARK: Warnungen

    private static let alertKey = "ofdAlerts"

    private func restoreAlertPreferences() {
        if let data = UserDefaults.standard.data(forKey: Self.alertKey),
           let saved = try? JSONDecoder().decode(AlertPreferences.self, from: data) {
            alertPreferences = saved
        }
        applyAlertPreferences()
    }

    /// Gibt die Schwellen an den Kern. Lehnt er sie ab, gelten seine
    /// bisherigen weiter, und die Anzeige zeigt wieder diese.
    @discardableResult
    private func applyAlertPreferences() -> Bool {
        guard let core else { return false }
        let wanted = AlertSettingsView(
            noticeS: alertPreferences.noticeS,
            cautionS: alertPreferences.cautionS,
            warningS: alertPreferences.warningS,
            verticalMarginFt: alertPreferences.verticalMarginFt
        )
        do {
            try core.setAlertSettings(settings: wanted)
            return true
        } catch {
            let current = core.alertSettings()
            alertPreferences.noticeS = current.noticeS
            alertPreferences.cautionS = current.cautionS
            alertPreferences.warningS = current.warningS
            alertPreferences.verticalMarginFt = current.verticalMarginFt
            return false
        }
    }

    /// Neue Schwellen: an den Kern geben und merken.
    func setAlertPreferences(_ preferences: AlertPreferences) {
        guard preferences != alertPreferences else { return }
        alertPreferences = preferences
        applyAlertPreferences()
        if let data = try? JSONEncoder().encode(alertPreferences) {
            UserDefaults.standard.set(data, forKey: Self.alertKey)
        }
    }

    /// Spielt den Warnton zur Probe.
    func testSound() {
        sound.play()
    }

    /// Setzt das QNH für Warnungen, Planer und Profil.
    func setQnh(_ hpa: Double?) {
        guard hpa != qnhHpa, let core else { return }
        do {
            route = try core.setQnh(qnhHpa: hpa)
            qnhHpa = hpa
            refreshBriefing()
            refreshProfile()
        } catch {
            message = Format.reason(error)
        }
    }

    // MARK: Wetter und Verkehr

    /// Die Wetterstationen für die Karte, als GeoJSON (WX-007).
    func weatherGeojson() -> String? {
        try? core?.weatherGeojson(monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// METAR, Wind je Piste und TAF zu einem Flugplatz (WX-006).
    func airportWeather(_ key: PointKeyView) -> AirportWeatherView? {
        try? core?.airportWeather(key: key, monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// Die Skizze eines Flugplatzes aus seinen Pistendaten, mit Wind und
    /// der Piste gegen den Wind (UX-041). Gerechnet und formuliert im Kern.
    func airfieldSketch(_ key: PointKeyView) -> AirfieldSketchView? {
        try? core?.airfieldSketch(key: key, monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// Quelle und Stand der Abrufe, für den Bildschirm „Einstellungen“.
    func weatherStatus() -> WeatherStatusView? {
        try? core?.weatherStatus(monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// Die Gebiete und Punkte aus NOTAMs für die Karte, als GeoJSON
    /// (NTM-004).
    func notamGeojson() -> String? {
        try? core?.notamGeojson(monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// Liest das neueste NOTAM-Paket aus der Paketablage (NTM-001) und
    /// liefert den Stand danach.
    @discardableResult
    func loadNotams() -> NotamStatusView? {
        try? core?.loadNotams(monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// Quelle und Stand der NOTAMs, für den Bildschirm „Einstellungen“.
    func notamStatus() -> NotamStatusView? {
        try? core?.notamStatus(monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// Die NOTAMs zum offenen Flug, in Gruppen (NTM-004).
    func flightNotams() -> FlightNotamsView? {
        try? core?.flightNotams(monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// Die NOTAMs eines Flugplatzes für die nächsten 24 Stunden.
    func airportNotams(_ icao: String) -> [NotamItemView] {
        (try? core?.airportNotams(icao: icao, monotonicS: CACurrentMediaTime(), unixS: unixNow)) ?? []
    }

    /// Das Verkehrsbild mit allen Zielen; `nil`, solange kein Empfänger
    /// gehört wurde.
    func trafficPicture() -> TrafficView? {
        try? core?.traffic(monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// Nimmt den Hinweis auf einen stummen Empfänger weg: Der Kern vergisst
    /// ihn, bis er sich wieder meldet.
    func forgetSilentReceiver() {
        run { try $0.trafficClear() }
    }

    // MARK: Profil

    /// Wie weit das Profil im Flug vorausreicht, in Seemeilen.
    static let profileReachNm = 30.0

    /// Holt das Profil neu: entlang der ganzen Route, solange geplant wird
    /// oder das Flugzeug steht, im Flug voraus.
    func refreshProfile(force: Bool = false) {
        // Die Seite Planung zeigt das Profil der Route immer, auch wenn
        // die Ebene „Höhenprofil“ für die Karte aus ist.
        guard force || showsProfile || showsPlanPage, let core else { return }
        do {
            profile = try core.profile(
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970,
                columns: 240,
                reachNm: Self.profileReachNm,
                wholeRoute: hud.phase.phase == .plan
            )
            profileProblem = nil
        } catch {
            profile = nil
            profileProblem = "Für ein Profil braucht es eine Route oder ein Flugzeug in Bewegung."
        }
    }

    /// „Was ist hier“ für einen Ort; `radiusM` ist der Umkreis eines Fingers
    /// beim aktuellen Maßstab.
    func inspect(latitude: Double, longitude: Double, radiusM: Double) {
        // Ein Tipp auf die Karte nimmt die Hervorhebung einer Zeile zurück.
        if hud.focus != nil { clearFocus() }
        run {
            inspection = try $0.inspect(
                lat: latitude,
                lon: longitude,
                radiusM: radiusM,
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
        }
        // Der Kern hat dazu das Blatt „Was ist hier“ geöffnet.
        tick()
    }

    /// Nimmt die Marke von der Karte und schließt das Blatt „Was ist hier“.
    func clearInspection() {
        run { try $0.clearInspection() }
        tick()
    }

    /// Die Pakete auf dem Gerät haben sich geändert: Die Karte lädt ihren
    /// Stil neu. Mit neuen Navigationsdaten hat der Kern auch die Route neu
    /// gebaut; fehlten sie beim Start, stellt er jetzt die Route des
    /// offenen Flugs her.
    func dataChanged() {
        styleVersion += 1
        reloadRoute()
    }

    // MARK: Flugzeuge und Flüge

    private static let planningKey = "ofdPlanning"
    private static let routeKey = "ofdRoute"
    private static let flightsKey = "ofdFlights"
    private static let unreadableFlightsKey = "ofdFlightsUnlesbar"

    private var unixNow: Double { Date().timeIntervalSince1970 }

    /// Holt Flugzeuge und Flüge zurück, wie die App sie zuletzt abgelegt
    /// hat. Gibt es noch keinen solchen Stand, werden die Angaben fürs
    /// Navlog und die Route aus der Zeit vor M7c zum ersten Flugzeug und zum
    /// ersten Flug (ACFT-004).
    private func restoreFlights() {
        guard let core else { return }
        let defaults = UserDefaults.standard
        if let snapshot = defaults.string(forKey: Self.flightsKey) {
            do {
                route = try core.flightsRestore(snapshot: snapshot, unixS: unixNow)
            } catch {
                // Den Stand, der sich nicht lesen ließ, nicht überschreiben
                // lassen, ohne ihn aufzuheben.
                defaults.set(snapshot, forKey: Self.unreadableFlightsKey)
                message = "Flugzeuge und Flüge ließen sich nicht lesen: \(Format.reason(error))"
            }
        } else {
            var legacy = PlanningSettings()
            var found = false
            if let data = defaults.data(forKey: Self.planningKey),
               let saved = try? JSONDecoder().decode(PlanningSettings.self, from: data) {
                legacy = saved
                found = true
            }
            let oldRoute = defaults.string(forKey: Self.routeKey)
            if found || oldRoute != nil {
                let input = LegacyPlanningInput(
                    trueAirspeedKt: legacy.trueAirspeedKt,
                    windFromDeg: legacy.windFromDeg,
                    windSpeedKt: legacy.windSpeedKt,
                    fuelFlowLph: legacy.fuelFlowLph,
                    reserveMin: legacy.reserveMin,
                    altitudeFt: legacy.altitudeFt,
                    route: oldRoute
                )
                if (try? core.adoptLegacyPlanning(input: input, unixS: unixNow)) == true {
                    saveFlights()
                }
            }
        }
        reloadRoute()
    }

    /// Legt Flugzeuge und Flüge ab. Der Kern gibt alles als Text heraus;
    /// gespeichert wird auf dem Gerät, ohne Konto.
    private func saveFlights() {
        guard let core, let snapshot = core.flightsSnapshot() else { return }
        UserDefaults.standard.set(snapshot, forKey: Self.flightsKey)
    }

    /// Holt Route, Flugzeuge und die Liste „Briefing“ neu vom Kern.
    private func reloadRoute() {
        guard let core else { return }
        if let current = try? core.route() { route = current }
        aircraft = (try? core.aircraft()) ?? aircraft
        refreshFlightExtras()
        refreshBriefing()
        refreshProfile()
    }

    /// Holt Masse und Schwerpunkt und die Checklisten des offenen Flugs neu.
    private func refreshFlightExtras() {
        guard let core else { return }
        loading = core.loading()
        checklists = try? core.checklists()
    }

    /// Die Liste „Briefing“ für den offenen Flug (BRF-001).
    func refreshBriefing() {
        guard let core else { return }
        briefing = (try? core.briefing(unixS: unixNow)) ?? []
        refreshPlanPage()
    }

    // MARK: Seite Planung

    /// Holt die Seite Planung neu vom Kern: Überschrift, Ergebnis und Stand
    /// der Schritte (UX-010, UX-011).
    private func refreshPlanPage() {
        guard let core else { return }
        let next = try? core.planPage(unixS: unixNow)
        if next != planPage { planPage = next }
    }

    /// Öffnet einen Schritt der Planung. Von der Karte aus führt das auf
    /// die Seite zurück.
    func setPlanStep(_ step: PlanStepKind) {
        run { try $0.setPlanStep(step: step) }
        // Der nächste Takt nennt denselben Stand; so wartet der Tipp nicht
        // auf ihn.
        hud.planStep = step
        hud.planView = .page
        lastFocus = nil
        refreshPlanPage()
        // Die Seite erscheint mit den Meldungen, die für sie gelten
        // (UX-043): Kam sie von der Karte, legte sie sonst ihren Platz für
        // eine Meldung fest, die einen Takt später geht.
        tick()
    }

    /// Wechselt in der Planung zwischen Seite und Karte. Der Schritt
    /// bleibt, wie er ist.
    func setPlanView(_ view: PlanViewKind) {
        run { try $0.setPlanView(view: view) }
        hud.planView = view
        if view == .page {
            // Der Kern nimmt dabei zurück, was die Karte hervorhebt.
            lastFocus = nil
            planPageAppeared()
        }
        // Seite oder Karte erscheint mit den Meldungen, die für sie gelten
        // (UX-043), nicht erst mit dem nächsten Takt.
        tick()
    }

    /// Klappt das Höhenprofil der Seite Planung aus oder ein. Die Wahl
    /// hält der Kern; sie übersteht mit den Ebenen einen Neustart.
    func setPlanProfile(_ open: Bool) {
        run { try $0.setPlanProfile(open: open) }
        hud.planProfileOpen = open
        saveLayers()
    }

    /// „Karte“ auf der Seite Planung: wechselt zur Karte. Sie zeigt die
    /// Route, wenn sie sie so noch nicht gezeigt hat; sonst bleibt der
    /// Ausschnitt, wie der Pilot ihn verlassen hat.
    func showPlanMap() {
        setPlanView(.map)
        guard let waypoints = route?.waypoints, !waypoints.isEmpty, waypoints != routeOnMap else { return }
        routeOnMap = waypoints
        // Die Karte kommt im selben Augenblick hervor: Sie springt.
        onShowRoute?(waypoints, false)
    }

    /// Die Seite Planung ist zu sehen: Ihr Stand und das Profil der Route
    /// werden neu geholt.
    func planPageAppeared() {
        refreshBriefing()
        refreshProfile(force: true)
    }

    /// Führt eine Aktion am offenen Flug aus, übernimmt die neu gerechnete
    /// Route und sichert. Scheitert sie, sagt eine Meldung warum, und der
    /// Flug bleibt, wie er war.
    @discardableResult
    private func changeFlight(_ step: (FlightDeck) throws -> RouteView) -> Bool {
        guard let core else { return false }
        do {
            route = try step(core)
            saveFlights()
            // Eine andere Flughöhe oder Abflugzeit braucht einen anderen
            // Höhenwind.
            winds?.flightChanged()
            // Ein anderes Flugzeug, eine andere Menge Kraftstoff oder eine
            // andere Route ändern auch Masse und Schwerpunkt.
            refreshFlightExtras()
            refreshBriefing()
            refreshProfile()
            return true
        } catch {
            message = Format.reason(error)
            return false
        }
    }

    /// Wählt das Flugzeug des offenen Flugs. Navlog und Kraftstoff stehen
    /// sofort neu da.
    func chooseAircraft(_ id: UInt64?) {
        changeFlight { try $0.flightSetAircraft(id: id, unixS: unixNow) }
        // Welches Flugzeug gewählt ist, steht in der Liste.
        refreshAircraft()
    }

    /// Holt die Liste der Flugzeuge neu: mit dem, was jede Zeile anbietet,
    /// und der Marke am gewählten.
    func refreshAircraft() {
        guard let core else { return }
        aircraft = (try? core.aircraft()) ?? aircraft
    }

    /// Legt ein Flugzeug an; lehnt der Kern die Angaben ab, nennt das
    /// Ergebnis den Grund.
    func createAircraft(_ input: AircraftInput) -> Result<AircraftView, AircraftProblem> {
        aircraftAction { try $0.aircraftCreate(input: input, unixS: unixNow) }
    }

    /// Ändert die Angaben eines Flugzeugs.
    func updateAircraft(_ id: UInt64, _ input: AircraftInput) -> Result<AircraftView, AircraftProblem> {
        aircraftAction { try $0.aircraftUpdate(id: id, input: input, unixS: unixNow) }
    }

    func duplicateAircraft(_ id: UInt64) {
        if case .failure(let problem) = aircraftAction({ try $0.aircraftDuplicate(id: id, unixS: unixNow) }) {
            message = problem.reason
        }
    }

    func deleteAircraft(_ id: UInt64) {
        run { try $0.aircraftDelete(id: id) }
        saveFlights()
        reloadRoute()
    }

    /// Warum der Kern die Angaben zu einem Flugzeug nicht annimmt.
    struct AircraftProblem: Error {
        let reason: String
    }

    private func aircraftAction(_ action: (FlightDeck) throws -> AircraftView) -> Result<AircraftView, AircraftProblem> {
        guard let core else { return .failure(.init(reason: "Der Kern läuft nicht.")) }
        do {
            let changed = try action(core)
            saveFlights()
            winds?.flightChanged()
            // Benutzt der offene Flug das Flugzeug, hat der Kern neu
            // gerechnet.
            reloadRoute()
            return .success(changed)
        } catch {
            return .failure(.init(reason: Format.reason(error)))
        }
    }

    // MARK: Masse und Schwerpunkt, Checklisten

    /// Was im offenen Flug an einer Station des Beladeblatts liegt, in der
    /// Masseneinheit des Beladeblatts; `nil` nimmt die Angabe zurück
    /// (WB-002).
    @discardableResult
    func setStationLoad(_ station: UInt32, _ mass: Double?) -> Bool {
        guard let core else { return false }
        do {
            loading = try core.loadingSet(station: station, mass: mass, unixS: unixNow)
            saveFlights()
            refreshBriefing()
            return true
        } catch {
            message = Format.reason(error)
            return false
        }
    }

    /// Legt für ein Flugzeug eine Checkliste an (CHK-001). `text` nennt die
    /// Punkte, einen je Zeile.
    func createChecklist(
        aircraft: UInt64,
        name: String,
        kind: ChecklistKindView,
        text: String
    ) -> Result<AircraftView, AircraftProblem> {
        aircraftAction {
            try $0.checklistCreate(aircraft: aircraft, name: name, kind: kind, text: text, unixS: unixNow)
        }
    }

    /// Ändert Name, Art und Punkte einer Checkliste.
    func updateChecklist(
        _ id: UInt64,
        name: String,
        kind: ChecklistKindView,
        text: String
    ) -> Result<AircraftView, AircraftProblem> {
        aircraftAction {
            try $0.checklistUpdate(id: id, name: name, kind: kind, text: text, unixS: unixNow)
        }
    }

    func deleteChecklist(_ id: UInt64) {
        if case .failure(let problem) = aircraftAction({ try $0.checklistDelete(id: id, unixS: unixNow) }) {
            message = problem.reason
        }
    }

    /// Stellt eine Checkliste an die Stelle `to` in der Reihenfolge ihres
    /// Flugzeugs, ab 0.
    func moveChecklist(_ id: UInt64, to: Int) {
        if case .failure(let problem) = aircraftAction({
            try $0.checklistMove(id: id, to: UInt32(max(0, to)), unixS: unixNow)
        }) {
            message = problem.reason
        }
    }

    /// Führt einen Schritt an den Checklisten des offenen Flugs aus und
    /// sichert den Stand der Haken (CHK-002).
    private func checklistAction(_ action: (FlightDeck) throws -> ChecklistBoardView) {
        guard let core else { return }
        do {
            checklists = try action(core)
            saveFlights()
        } catch {
            message = Format.reason(error)
        }
    }

    /// Hakt einen Punkt ab oder nimmt den Haken zurück.
    func checkItem(_ list: UInt64, item: Int, checked: Bool) {
        checklistAction {
            try $0.checklistCheck(id: list, item: UInt32(max(0, item)), checked: checked, unixS: unixNow)
        }
    }

    /// Bestätigt den nächsten offenen Punkt einer Checkliste.
    func checkNextItem(_ list: UInt64) {
        checklistAction { try $0.checklistCheckNext(id: list, unixS: unixNow) }
    }

    /// Nimmt die Haken einer Checkliste zurück, ohne Angabe die aller
    /// Checklisten des Flugs.
    func resetChecklist(_ list: UInt64?) {
        checklistAction { try $0.checklistReset(id: list, unixS: unixNow) }
    }

    /// Die geplante Abflugzeit des offenen Flugs.
    func setDeparture(_ date: Date?) {
        changeFlight { try $0.flightSetDeparture(departureUnixS: date?.timeIntervalSince1970, unixS: unixNow) }
    }

    /// Kraftstoff an Bord in Litern; `nil` nimmt die Angabe zurück.
    @discardableResult
    func setFuelOnBoard(_ liters: Double?) -> Bool {
        changeFlight { try $0.flightSetFuel(liters: liters, unixS: unixNow) }
    }

    /// „Voll getankt“ (FUEL-004): Der Kern macht den ausfliegbaren
    /// Tankinhalt des gewählten Flugzeugs zur Angabe für diesen Flug.
    @discardableResult
    func fillTank() -> Bool {
        changeFlight { try $0.flightFillTank(unixS: unixNow) }
    }

    /// Die Reserve des offenen Flugs in Minuten; `nil` heißt: Vorgabe des
    /// Flugzeugs.
    @discardableResult
    func setReserve(_ minutes: Double?) -> Bool {
        changeFlight { try $0.flightSetReserve(minutes: minutes, unixS: unixNow) }
    }

    /// Der Wind des offenen Flugs; Wind gibt es nur mit Richtung und
    /// Geschwindigkeit.
    func setWind(fromDeg: Double?, speedKt: Double?) {
        changeFlight { try $0.flightSetWind(fromDeg: fromDeg, speedKt: speedKt, unixS: unixNow) }
    }

    /// Die geplante Reiseflughöhe in Fuß über dem Meer.
    func setAltitude(_ feet: Double?) {
        changeFlight { try $0.setPlannedAltitude(altitudeFt: feet) }
    }

    /// Holt die Liste „Flüge“ neu.
    func refreshFlights() {
        guard let core else { return }
        flights = (try? core.flights()) ?? []
    }

    /// Ein anderer Flug ist offen: Der Kern hat die Seiten geschlossen und
    /// steht in der Planung. Listen und Stand stehen sofort neu da.
    private func flightOpened() {
        refreshFlights()
        refreshAircraft()
        tick()
    }

    func newFlight() {
        if changeFlight({ try $0.flightNew(unixS: unixNow) }) { flightOpened() }
    }

    func openFlight(_ id: UInt64) {
        if changeFlight({ try $0.flightOpen(id: id, unixS: unixNow) }) { flightOpened() }
    }

    /// „Duplizieren“: derselbe Flug noch einmal.
    func duplicateFlight(_ id: UInt64) {
        if changeFlight({ try $0.flightDuplicate(id: id, unixS: unixNow) }) { flightOpened() }
    }

    /// „Rückflug“.
    func returnFlight(_ id: UInt64) {
        if changeFlight({ try $0.flightReturn(id: id, unixS: unixNow) }) { flightOpened() }
    }

    func deleteFlight(_ id: UInt64) {
        if changeFlight({ try $0.flightDelete(id: id, unixS: unixNow) }) {
            refreshFlights()
            refreshAircraft()
        }
    }

    // MARK: Höhenwind, Zwischenlandung, Flugplan, Logbuch

    /// Quelle, Alter und letzter Fehler des Höhenwinds (WX-004).
    func windsStatus() -> WindsStatusView? {
        try? core?.windsStatus(monotonicS: CACurrentMediaTime(), unixS: unixNow)
    }

    /// Macht aus einem Flugplatz mitten in der Route eine Zwischenlandung
    /// oder nimmt sie zurück (FLT-006).
    @discardableResult
    func setStop(at index: Int, _ stop: StopView?) -> Bool {
        edit { try $0.routeSetStop(at: UInt32(max(0, index)), stop: stop) }
    }

    /// Führt von einer Lücke im Flugplan dorthin, wo die Angabe
    /// eingetragen wird (FPL-002). Wohin, entscheidet der Kern: Er lässt
    /// die Seite stehen, schließt sie und wählt den Schritt der Planung,
    /// oder legt die Angaben des Flugzeugs darüber. Die App merkt sich nur,
    /// zu welcher Eingabe die Ansicht rollen soll.
    func resolveFlightPlanGap(stage: UInt32, gap: String) -> Result<FplTargetView, AircraftProblem> {
        guard let core else { return .failure(.init(reason: "Der Kern läuft nicht.")) }
        do {
            let target = try core.flightPlanResolve(stage: stage, gap: gap)
            switch target {
            case .field: break
            case .plan(_, let entry):
                planJump = EntryJump(entry: entry)
            case .aircraft(let aircraft, let entry):
                beginAircraftEdit(aircraft)
                aircraftJump = EntryJump(entry: entry)
            }
            tick()
            refreshPlanPage()
            return .success(target)
        } catch {
            return .failure(.init(reason: Format.reason(error)))
        }
    }

    /// Der Flugplan zum offenen Flug, wie der Kern ihn zusammenstellt
    /// (FPL-001).
    func flightPlan() -> FlightPlanScreenView? {
        guard let core else { return nil }
        do {
            return try core.flightPlan()
        } catch {
            message = Format.reason(error)
            return nil
        }
    }

    /// Führt einen Schritt am Flugplan aus und sichert. Mit ihm ändert sich
    /// die Zeile „Flugplan“ in der Liste „Briefing“ (BRF-005).
    private func flightPlanAction(
        _ action: (FlightDeck) throws -> FlightPlanScreenView
    ) -> Result<FlightPlanScreenView, AircraftProblem> {
        guard let core else { return .failure(.init(reason: "Der Kern läuft nicht.")) }
        do {
            let view = try action(core)
            saveFlights()
            refreshBriefing()
            return .success(view)
        } catch {
            return .failure(.init(reason: Format.reason(error)))
        }
    }

    /// Personen an Bord, Ausweichplätze und Bemerkungen zum Flugplan.
    func setFlightPlanDetails(
        persons: UInt16?,
        alternates: [String],
        remarks: String
    ) -> Result<FlightPlanScreenView, AircraftProblem> {
        flightPlanAction {
            try $0.flightPlanSetDetails(persons: persons, alternates: alternates, remarks: remarks, unixS: unixNow)
        }
    }

    /// Name und Telefonnummer des Piloten. Sie gelten für alle Flüge.
    func setPilot(name: String, phone: String) -> Result<FlightPlanScreenView, AircraftProblem> {
        flightPlanAction { try $0.pilotSet(name: name, phone: phone) }
    }

    /// Hält fest, ob der Flugplan einer Etappe aufgegeben ist. Aufgeben
    /// kann die App ihn nicht.
    func markFlightPlan(stage: UInt32, mark: String) -> Result<FlightPlanScreenView, AircraftProblem> {
        flightPlanAction { try $0.flightPlanMark(stage: stage, mark: mark, unixS: unixNow) }
    }

    /// Was ein Flugzeug für den Flugplan nennt; `nil` nimmt die Angaben
    /// zurück.
    func setAircraftFlightPlan(_ id: UInt64, _ data: FplAircraftInput?) -> Result<AircraftView, AircraftProblem> {
        let result = aircraftAction { try $0.aircraftSetFlightPlan(id: id, data: data, unixS: unixNow) }
        return result
    }

    private static let logbookKey = "ofdLogbook"
    private static let unreadableLogbookKey = "ofdLogbookUnlesbar"

    /// Holt das Logbuch zurück, wie die App es zuletzt abgelegt hat.
    private func restoreLogbook() {
        guard let core else { return }
        let defaults = UserDefaults.standard
        guard let snapshot = defaults.string(forKey: Self.logbookKey) else {
            logbook = try? core.logbook()
            return
        }
        do {
            logbook = try core.logbookRestore(snapshot: snapshot)
        } catch {
            // Den Stand, der sich nicht lesen ließ, aufheben, bevor ein
            // neuer Eintrag ihn überschreibt.
            defaults.set(snapshot, forKey: Self.unreadableLogbookKey)
            message = "Das Logbuch ließ sich nicht lesen: \(Format.reason(error))"
        }
    }

    /// Legt das Logbuch ab: auf dem Gerät, ohne Konto.
    private func saveLogbook() {
        guard let core else { return }
        if let snapshot = core.logbookSnapshot() {
            UserDefaults.standard.set(snapshot, forKey: Self.logbookKey)
        }
        logbook = try? core.logbook()
    }

    /// Holt das Logbuch neu vom Kern.
    func refreshLogbook() {
        guard let core else { return }
        logbook = (try? core.logbook()) ?? logbook
    }

    /// Ändert an einem Eintrag, was der Pilot ändern kann. Die Zeiten hat
    /// der Kern gemessen; sie bleiben, wie sie sind.
    func updateLogEntry(_ id: UInt64, _ edit: LogEditInput) -> Result<Void, AircraftProblem> {
        guard let core else { return .failure(.init(reason: "Der Kern läuft nicht.")) }
        do {
            logbook = try core.logbookUpdate(id: id, edit: edit)
            saveLogbook()
            refreshDebrief()
            return .success(())
        } catch {
            return .failure(.init(reason: Format.reason(error)))
        }
    }

    func deleteLogEntry(_ id: UInt64) {
        guard let core else { return }
        do {
            logbook = try core.logbookDelete(id: id)
            saveLogbook()
            refreshDebrief()
        } catch {
            message = Format.reason(error)
        }
    }

    /// Das Logbuch als Tabelle zum Herausgeben, ohne simulierte Flüge.
    func logbookCsv() -> String? {
        try? core?.logbookCsv()
    }

    // MARK: Zeile und Karte

    /// Zeigt den Ort einer Zeile auf der Karte (PLN-009): Der Kern hebt ihn
    /// hervor und nennt den Ausschnitt, die Karte fährt dorthin. Ein zweiter
    /// Tipp auf dieselbe Zeile nimmt die Hervorhebung zurück.
    func focus(_ target: FocusInput) {
        guard let core else { return }
        do {
            let focus = try core.focus(target: target)
            // In der Planung wechselt der Kern damit zur Karte. Von der
            // Seite aus zeigt jeder Tipp den Ort; ein zweiter Tipp nimmt
            // die Hervorhebung nur zurück, wo die Zeile neben der Karte
            // steht.
            let fromPage = showsPlanPage
            if hud.phase.content.planPage { hud.planView = .map }
            if !fromPage, lastFocus == target, hud.focus != nil {
                clearFocus()
            } else {
                lastFocus = target
                onFocus?(focus)
            }
            // Die Karte erscheint mit den Meldungen, die für sie gelten
            // (UX-043).
            if fromPage { tick() }
        } catch {
            message = Format.reason(error)
        }
    }

    func clearFocus() {
        lastFocus = nil
        run { try $0.clearFocus() }
    }

    // MARK: Route

    /// Führt einen Schritt an der Route aus, übernimmt ihren neuen Stand und
    /// sichert sie. Scheitert der Schritt, sagt eine Meldung warum, und die
    /// Route bleibt, wie sie war.
    @discardableResult
    private func edit(_ step: (FlightDeck) throws -> RouteView) -> Bool {
        guard let core else { return false }
        do {
            route = try step(core)
            // Die Route gehört zum offenen Flug und wird mit ihm gesichert.
            saveFlights()
            // Für eine andere Route gilt ein anderer Höhenwind.
            winds?.flightChanged()
            // Mit der Route ändert sich der Kraftstoff bis zur Landung.
            refreshFlightExtras()
            refreshBriefing()
            refreshProfile()
            return true
        } catch {
            message = Format.reason(error)
            return false
        }
    }

    func appendWaypoint(_ waypoint: WaypointInput) {
        edit { try $0.routeAppend(waypoint: waypoint) }
    }

    func insertWaypoint(_ waypoint: WaypointInput, at index: Int) {
        edit { try $0.routeInsert(at: UInt32(index), waypoint: waypoint) }
    }

    func replaceWaypoint(_ waypoint: WaypointInput, at index: Int) {
        edit { try $0.routeReplace(at: UInt32(index), waypoint: waypoint) }
    }

    func removeWaypoint(at index: Int) {
        edit { try $0.routeRemove(at: UInt32(index)) }
    }

    func moveWaypoint(from: Int, to: Int) {
        guard from != to else { return }
        edit { try $0.routeMove(from: UInt32(from), to: UInt32(to)) }
    }

    func reverseRoute() {
        edit { try $0.routeReverse() }
    }

    func clearRoute() {
        edit { try $0.routeClear() }
    }

    func setTarget(_ index: Int) {
        edit { try $0.routeSetTarget(at: UInt32(index)) }
    }

    /// Direct-To von der eigenen Position zu `target`.
    @discardableResult
    func directTo(_ target: WaypointInput) -> Bool {
        edit {
            try $0.directTo(
                target: target,
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
        }
    }

    /// Fügt im Flug einen Wegpunkt voraus ein (UX-031): Der Kern setzt ihn
    /// dorthin, wo der Umweg am kleinsten ist.
    @discardableResult
    func insertAhead(_ waypoint: WaypointInput) -> Bool {
        edit {
            try $0.routeInsertAhead(
                waypoint: waypoint,
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
        }
    }

    /// „Rückgängig“ (UX-031): nimmt die letzte Änderung der Route im Flug
    /// zurück.
    func undoRouteChange() {
        edit { try $0.routeUndo() }
    }

    /// Beendet ein Direct-To: zurück zur geplanten Route, wenn es eine gibt,
    /// sonst ohne Route.
    func endDirectTo() {
        if route?.canResume == true {
            edit { try $0.routeResume() }
        } else {
            clearRoute()
        }
    }

    /// Was an einem Ort der Karte von der Route getroffen wird.
    func routeHit(latitude: Double, longitude: Double, radiusM: Double) -> RouteHitView? {
        guard let core else { return nil }
        return (try? core.routeHit(lat: latitude, lon: longitude, radiusM: radiusM)) ?? nil
    }

    /// Sucht Flugplätze, Funkfeuer und Meldepunkte; bei gleich guten
    /// Treffern kommt zuerst, was der Mitte der Karte am nächsten liegt.
    func search(_ text: String) -> [PointView] {
        guard let core else { return [] }
        let center = mapCenter?()
        return (try? core.search(
            text: text,
            nearLat: center?.latitude,
            nearLon: center?.longitude,
            monotonicS: CACurrentMediaTime(),
            unixS: Date().timeIntervalSince1970
        )) ?? []
    }

    /// „Nearest“ unten rechts: öffnet das Blatt mit den nächsten
    /// Flugplätzen zur eigenen Position; ein zweiter Tipp schließt es.
    func openNearest() {
        if sheet?.sheet == .nearest { closeSheets() } else { openSheet(.nearest) }
    }

    /// Holt die nächsten Flugplätze zur eigenen Position neu vom Kern.
    func refreshNearest() {
        guard let core else {
            nearest = .failure(.init(reason: "Der Kern läuft nicht."))
            return
        }
        do {
            let airports = try core.nearestAirports(
                monotonicS: CACurrentMediaTime(),
                unixS: Date().timeIntervalSince1970
            )
            if case .success(let known) = nearest, known == airports { return }
            nearest = .success(airports)
        } catch {
            nearest = .failure(.init(reason: Format.reason(error)))
        }
    }

    /// Pisten, Frequenzen und Höhe eines Flugplatzes.
    func airportDetail(_ key: PointKeyView) -> AirportDetailView? {
        guard let core else { return nil }
        do {
            return try core.airport(key: key)
        } catch {
            message = Format.reason(error)
            return nil
        }
    }

    /// Öffnet das Blatt eines Flugplatzes.
    func showAirport(_ key: PointKeyView) {
        openSheet(.airport(key: key))
    }

    func showRouteOnMap() {
        guard let waypoints = route?.waypoints, !waypoints.isEmpty else { return }
        // Von der Seite Planung aus wechselt das zur Karte; sie springt
        // dann, statt zu gleiten.
        let fromPage = showsPlanPage
        if fromPage { setPlanView(.map) }
        routeOnMap = waypoints
        onShowRoute?(waypoints, !fromPage)
    }

    /// Der Kartenstil als Datei, wie MapLibre ihn laden kann.
    func writeStyle() -> URL? {
        guard let core else { return nil }
        #if DEBUG
        // Nur beim Entwickeln im Simulator: ein Stil aus einer Datei, um
        // Farben und Zoomstufen auszuprobieren, ohne den Kern neu zu bauen
        // (`cargo run -p ofd-core --example map_style`).
        if let path = UserDefaults.standard.string(forKey: "ofdStyleFile") {
            return URL(fileURLWithPath: path)
        }
        #endif
        let directory = FileManager.default.temporaryDirectory
        // Ein neuer Name je Fassung, damit MapLibre nicht die alte Datei
        // aus seinem Zwischenspeicher nimmt.
        let url = directory.appendingPathComponent("kartenstil-\(styleVersion).json")
        do {
            try core.mapStyle().data(using: .utf8)?.write(to: url, options: .atomic)
            return url
        } catch {
            message = "Der Kartenstil ließ sich nicht schreiben: \(Format.reason(error))"
            return nil
        }
    }
}

/// `CADisplayLink` hält sein Ziel fest; dieses kleine Objekt verhindert,
/// dass daraus ein Kreis mit dem Modell wird.
private final class DisplayLinkTarget {
    private let action: () -> Void
    init(action: @escaping () -> Void) { self.action = action }
    @objc func fire() { action() }
}
