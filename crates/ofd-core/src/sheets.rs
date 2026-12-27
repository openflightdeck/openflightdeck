//! Blätter über der Karte (UX-030): der vierte Schritt des Umbaus der
//! Bedienung nach `docs/bedienung-c3.md`.
//!
//! Flugplatz, die nächsten Flugplätze, „Was ist hier“, das Navlog im Flug
//! und die Checklisten öffnen sich von unten als Blatt im selben Aufbau:
//! Titel links, „Schließen“ rechts in der Höhe eines Felds. Ein Blatt deckt
//! die Karte nie ganz zu: Über ihm bleiben die Karte um das eigene Flugzeug
//! und die Meldungen stehen. Welches Blatt offen ist und in welcher Höhe,
//! hält der Kern ([`SheetStack`]); die Oberfläche zeichnet es und
//! entscheidet nichts selbst.
//!
//! Die nächsten Flugplätze, das Navlog und die Checklisten öffnen sich aus
//! dem Rahmen und ersetzen, was offen ist. Ein Flugplatz, „Was ist hier“
//! und eine einzelne Checkliste legen sich über das sichtbare Blatt; davor
//! steht dann „Zurück“. Eine Seite (UX-021) liegt über jedem Blatt: Solange
//! sie offen ist, ist das Blatt nicht zu sehen.

use crate::command::CoreError;
use crate::flights::ChecklistId;
use crate::phase::PhaseContent;
use crate::points::PointKey;
use crate::wording;

/// Ein Blatt über der Karte.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Sheet {
    /// Die Auskunft zu einem Flugplatz.
    Airport {
        /// Der Flugplatz in den Daten.
        key: PointKey,
    },
    /// Die nächsten Flugplätze zur eigenen Position, mit Direct-To.
    Nearest,
    /// „Was ist hier“ zum Ort, den der Pilot auf der Karte angetippt hat.
    Inspection,
    /// Das Navlog im Flug: Route, Zeiten, QNH und was sich an der Route
    /// ändern lässt (UX-031).
    Navlog,
    /// Die Checklisten des offenen Flugs zur Auswahl.
    Checklists,
    /// Eine Checkliste zum Abhaken.
    Checklist {
        /// Die Checkliste.
        checklist: ChecklistId,
    },
}

impl Sheet {
    /// Die Art des Blatts.
    #[must_use]
    pub fn kind(&self) -> SheetKind {
        match self {
            Self::Airport { .. } => SheetKind::Airport,
            Self::Nearest => SheetKind::Nearest,
            Self::Inspection => SheetKind::Inspection,
            Self::Navlog => SheetKind::Navlog,
            Self::Checklists => SheetKind::Checklists,
            Self::Checklist { .. } => SheetKind::Checklist,
        }
    }
}

/// Die Arten von Blättern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SheetKind {
    /// Ein Flugplatz.
    Airport,
    /// Die nächsten Flugplätze.
    Nearest,
    /// „Was ist hier“.
    Inspection,
    /// Das Navlog im Flug.
    Navlog,
    /// Die Checklisten.
    Checklists,
    /// Eine Checkliste.
    Checklist,
}

impl SheetKind {
    /// Alle Arten, in fester Reihenfolge.
    pub const ALL: [Self; 6] = [
        Self::Airport,
        Self::Nearest,
        Self::Inspection,
        Self::Navlog,
        Self::Checklists,
        Self::Checklist,
    ];

    /// Feste Kennung, für Commands und einen späteren MCP-Kanal.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Airport => "airport",
            Self::Nearest => "nearest",
            Self::Inspection => "inspection",
            Self::Navlog => "navlog",
            Self::Checklists => "checklists",
            Self::Checklist => "checklist",
        }
    }

    /// Die Überschrift des Blatts. Ein Flugplatz und eine Checkliste
    /// stehen mit ihrem Namen da; das hier ist die Überschrift, solange der
    /// Name fehlt.
    #[must_use]
    pub fn title(self) -> &'static str {
        match self {
            Self::Airport => wording::SHEET_AIRPORT,
            Self::Nearest => wording::SHEET_NEAREST,
            Self::Inspection => wording::SHEET_INSPECTION,
            Self::Navlog => wording::NAVLOG,
            Self::Checklists => wording::CHECKLISTS,
            Self::Checklist => wording::PAGE_CHECKLIST,
        }
    }

    /// Ob das Blatt aus dem Rahmen heraus geöffnet wird und ersetzt, was
    /// offen ist. Die anderen legen sich über das sichtbare Blatt.
    #[must_use]
    pub fn stands_alone(self) -> bool {
        match self {
            Self::Nearest | Self::Navlog | Self::Checklists => true,
            Self::Airport | Self::Inspection | Self::Checklist => false,
        }
    }

    /// Die Höhe, in der sich das Blatt zum ersten Mal öffnet. „Was ist
    /// hier“ beginnt niedrig: Der angetippte Ort soll darüber zu sehen
    /// sein.
    #[must_use]
    pub fn first_height(self) -> SheetHeight {
        match self {
            Self::Inspection => SheetHeight::Low,
            Self::Airport | Self::Nearest | Self::Navlog | Self::Checklists | Self::Checklist => {
                SheetHeight::Half
            }
        }
    }

    /// Ob es das Blatt in einem Bereich gibt. Das Navlog als Blatt gehört
    /// zum Flug; in der Planung steht es auf der Seite Planung. Die
    /// nächsten Flugplätze gibt es, wo es Direct-To gibt.
    #[must_use]
    pub fn available(self, content: &PhaseContent) -> bool {
        match self {
            Self::Navlog => content.navlog && !content.plan_page,
            Self::Nearest => content.direct_to,
            Self::Airport | Self::Inspection | Self::Checklists | Self::Checklist => true,
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Airport => 0,
            Self::Nearest => 1,
            Self::Inspection => 2,
            Self::Navlog => 3,
            Self::Checklists => 4,
            Self::Checklist => 5,
        }
    }
}

/// Wie hoch ein Blatt ist. Auch das höchste lässt oben Platz für die Karte
/// um das eigene Flugzeug und die Meldungen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SheetHeight {
    /// Niedrig: die Überschrift und wenige Zeilen, gut ein Viertel des
    /// Bildschirms.
    Low,
    /// Die mittlere Höhe, gut ein Drittel des Bildschirms: Darüber haben
    /// die Flugdaten und drei Meldungen Platz.
    Half,
    /// Hoch: knapp die Hälfte des Bildschirms, so hoch es geht, ohne
    /// Flugzeug und Meldungen zu verdecken.
    High,
}

impl SheetHeight {
    /// Alle Höhen, von niedrig nach hoch.
    pub const ALL: [Self; 3] = [Self::Low, Self::Half, Self::High];

    /// Feste Kennung, für Commands und einen späteren MCP-Kanal.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Half => "half",
            Self::High => "high",
        }
    }

    /// Die Höhe zu einer Kennung.
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|height| height.code() == code)
    }

    /// Der Anteil an der Höhe des Bildschirms, den das Blatt einnimmt. Nie
    /// mehr als [`SheetHeight::LIMIT`].
    #[must_use]
    pub fn fraction(self) -> f64 {
        match self {
            Self::Low => 0.26,
            Self::Half => 0.36,
            Self::High => Self::LIMIT,
        }
    }

    /// Der größte Anteil an der Höhe des Bildschirms, den ein Blatt
    /// einnimmt: Mehr als die Hälfte bleibt frei. Auf einem iPad mit 11
    /// Zoll haben darüber die Flugdaten, eine Meldung, die Zeile mit der
    /// Zahl der übrigen und die Karte um das eigene Flugzeug Platz, auch
    /// wenn unten das Band mit dem Höhenprofil steht.
    pub const LIMIT: f64 = 0.46;

    /// Der Anteil über einer Seite ohne Karte (Planung, Nachbereitung).
    /// Dort verdeckt das Blatt weder die Karte noch das eigene Flugzeug
    /// und zeigt deshalb mehr Zeilen; nie mehr als
    /// [`SheetHeight::LIMIT_OVER_PAGE`].
    #[must_use]
    pub fn fraction_over_page(self) -> f64 {
        match self {
            Self::Low => 0.40,
            Self::Half => 0.60,
            Self::High => Self::LIMIT_OVER_PAGE,
        }
    }

    /// Der größte Anteil über einer Seite ohne Karte: Der Kopf der Seite
    /// mit der Überschrift und den Knöpfen bleibt frei.
    pub const LIMIT_OVER_PAGE: f64 = 0.80;

    /// Der Anteil, wenn das Blatt neben der Karte steht: im Querformat
    /// unten links. Rechts daneben bleibt die Karte in voller Höhe mit dem
    /// eigenen Flugzeug frei; das Blatt teilt sich die Höhe nur mit den
    /// Meldungen darüber und darf deshalb höher sein. Wie hoch es dann
    /// wirklich steht, sagt [`room_over_sheet`]: Für eine Luftraummeldung
    /// macht es Platz. Nie mehr als [`SheetHeight::LIMIT_BESIDE_MAP`].
    #[must_use]
    pub fn fraction_beside_map(self) -> f64 {
        match self {
            Self::Low => 0.34,
            Self::Half => 0.48,
            Self::High => Self::LIMIT_BESIDE_MAP,
        }
    }

    /// Der größte Anteil neben der Karte: Das Feld Flugdaten und eine
    /// Meldung bleiben darüber frei.
    pub const LIMIT_BESIDE_MAP: f64 = 0.70;

    /// Die nächste Höhe nach oben; `None` beim höchsten.
    #[must_use]
    pub fn higher(self) -> Option<Self> {
        match self {
            Self::Low => Some(Self::Half),
            Self::Half => Some(Self::High),
            Self::High => None,
        }
    }

    /// Die nächste Höhe nach unten; `None` beim niedrigsten.
    #[must_use]
    pub fn lower(self) -> Option<Self> {
        match self {
            Self::Low => None,
            Self::Half => Some(Self::Low),
            Self::High => Some(Self::Half),
        }
    }
}

/// Ein offenes Blatt mit dem Namen, den es beim Öffnen bekommen hat.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenSheet {
    sheet: Sheet,
    /// Der Name aus den Daten, z.B. `EDAZ  Schönhagen`; leer, wo die
    /// Überschrift nicht aus den Daten stammt.
    name: String,
    /// Eine eigene Höhe nur für dieses Blatt, solange es offen ist: Das
    /// Blatt zum Zielplatz, das sich kurz vor dem Ziel von selbst öffnet,
    /// steht niedrig da (UX-041), gleich wie hoch der Pilot Flugplätze
    /// sonst gestellt hat. `None`: Es gilt die Höhe seiner Art.
    own_height: Option<SheetHeight>,
}

/// Die offenen Blätter: das unterste zuerst, das sichtbare zuletzt. Leer,
/// solange kein Blatt offen ist. Dazu die Höhe je Art: Ein Blatt öffnet
/// sich so hoch, wie der Pilot es zuletzt gestellt hat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetStack {
    sheets: Vec<OpenSheet>,
    heights: [SheetHeight; 6],
}

impl Default for SheetStack {
    fn default() -> Self {
        Self {
            sheets: Vec::new(),
            heights: SheetKind::ALL.map(SheetKind::first_height),
        }
    }
}

impl SheetStack {
    /// Die Blätter, das unterste zuerst.
    #[must_use]
    pub fn sheets(&self) -> Vec<&Sheet> {
        self.sheets.iter().map(|open| &open.sheet).collect()
    }

    /// Das sichtbare Blatt.
    #[must_use]
    pub fn top(&self) -> Option<&Sheet> {
        self.sheets.last().map(|open| &open.sheet)
    }

    /// Der Name, mit dem das sichtbare Blatt geöffnet wurde.
    pub(crate) fn top_name(&self) -> &str {
        self.sheets.last().map_or("", |open| open.name.as_str())
    }

    /// Ob unter dem sichtbaren Blatt noch eines liegt: Dann steht davor
    /// „Zurück“.
    #[must_use]
    pub fn has_back(&self) -> bool {
        self.sheets.len() > 1
    }

    /// Ob ein Blatt dieser Art offen ist, sichtbar oder darunter.
    #[must_use]
    pub fn is_open(&self, kind: SheetKind) -> bool {
        self.sheets.iter().any(|open| open.sheet.kind() == kind)
    }

    /// Die Höhe, in der ein Blatt dieser Art steht oder sich öffnet.
    #[must_use]
    pub fn height(&self, kind: SheetKind) -> SheetHeight {
        self.heights
            .get(kind.index())
            .copied()
            .unwrap_or_else(|| kind.first_height())
    }

    /// Die Höhe des sichtbaren Blatts: seine eigene, wenn es sich von
    /// selbst geöffnet hat, sonst die seiner Art.
    #[must_use]
    pub fn top_height(&self) -> Option<SheetHeight> {
        let open = self.sheets.last()?;
        Some(
            open.own_height
                .unwrap_or_else(|| self.height(open.sheet.kind())),
        )
    }

    /// Öffnet ein Blatt. Eines, das für sich steht, ersetzt alle offenen.
    /// Die anderen legen sich über das sichtbare; ist eines derselben Art
    /// schon offen, tritt das neue an seine Stelle, und was darüber lag,
    /// geht zu.
    pub(crate) fn open(&mut self, sheet: Sheet, name: String) {
        self.open_with(sheet, name, None);
    }

    /// Öffnet ein Blatt in der niedrigsten Höhe, ohne die Höhe zu ändern,
    /// die der Pilot für seine Art gestellt hat (UX-041). Stellt er dieses
    /// Blatt höher, gilt das nur, solange es offen ist.
    pub(crate) fn open_low(&mut self, sheet: Sheet, name: String) {
        self.open_with(sheet, name, Some(SheetHeight::Low));
    }

    fn open_with(&mut self, sheet: Sheet, name: String, own_height: Option<SheetHeight>) {
        let kind = sheet.kind();
        if kind.stands_alone() {
            self.sheets.clear();
        } else if let Some(place) = self
            .sheets
            .iter()
            .position(|open| open.sheet.kind() == kind)
        {
            self.sheets.truncate(place);
        }
        self.sheets.push(OpenSheet {
            sheet,
            name,
            own_height,
        });
    }

    /// „Zurück“: schließt das sichtbare Blatt; das darunter steht wieder
    /// da. `false`, wenn keines offen war.
    pub(crate) fn back(&mut self) -> bool {
        self.sheets.pop().is_some()
    }

    /// „Schließen“: schließt alle Blätter.
    pub(crate) fn clear(&mut self) {
        self.sheets.clear();
    }

    /// Schließt jedes Blatt dieser Art und was darüber liegt.
    pub(crate) fn close_kind(&mut self, kind: SheetKind) {
        if let Some(place) = self
            .sheets
            .iter()
            .position(|open| open.sheet.kind() == kind)
        {
            self.sheets.truncate(place);
        }
    }

    /// Stellt die Höhe des sichtbaren Blatts. Sie gilt für seine Art, bis
    /// der Pilot sie wieder ändert.
    pub(crate) fn set_height(&mut self, height: SheetHeight) -> Result<(), CoreError> {
        let open = self.sheets.last_mut().ok_or(CoreError::NoSheet)?;
        // Ein Blatt mit eigener Höhe behält sie für sich.
        if let Some(own) = &mut open.own_height {
            *own = height;
            return Ok(());
        }
        let kind = open.sheet.kind();
        if let Some(slot) = self.heights.get_mut(kind.index()) {
            *slot = height;
        }
        Ok(())
    }

    /// Schließt jedes Blatt, das es nicht mehr gibt: eine gelöschte
    /// Checkliste, das Navlog nach dem Flug. Die anderen bleiben, auch die
    /// darüber.
    pub(crate) fn keep_while(&mut self, exists: impl Fn(&Sheet) -> bool) {
        self.sheets.retain(|open| exists(&open.sheet));
    }
}

/// Das sichtbare Blatt mit dem, was sein Kopf zeigt.
#[derive(Debug, Clone, PartialEq)]
pub struct SheetFrame {
    /// Das Blatt.
    pub sheet: Sheet,
    /// Die Überschrift.
    pub title: String,
    /// Klein darunter: wovon das Blatt handelt, z.B. die Route oder der
    /// Stand der Checkliste. Leer, wenn es nichts zu sagen gibt.
    pub subtitle: String,
    /// Wie hoch das Blatt steht.
    pub height: SheetHeight,
    /// Der Anteil an der Höhe des Bildschirms, den es einnimmt, wenn es
    /// die ganze Breite hat: im Hochformat.
    pub fraction: f64,
    /// Der Anteil, wenn es neben der Karte steht: im Querformat unten
    /// links. Über einer Seite ohne Karte derselbe wie `fraction`.
    pub fraction_beside_map: f64,
    /// Ob unter ihm noch ein Blatt liegt: Dann steht davor „Zurück“.
    pub has_back: bool,
}

/// Der Platz, den sich die Meldungen links oben und ein Blatt darunter
/// teilen, in Punkten des Bildschirms. Die Oberfläche misst ihn aus; was
/// daraus folgt, rechnet [`room_over_sheet`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetSpace {
    /// Höhe der Fläche, in der oben die Meldungen und unten das Blatt
    /// stehen.
    pub height: f64,
    /// Was über den Meldungen fest steht: das Feld Flugdaten, in einem
    /// schmalen Fenster die Reihe der Knöpfe.
    pub above: f64,
    /// Was zwischen den Meldungen und dem Blatt frei bleibt: der Abstand
    /// der Felder, über einem Blatt in voller Breite dazu der Streifen mit
    /// dem eigenen Flugzeug.
    pub between: f64,
    /// Höhe eines Felds mit seinem Abstand zum nächsten.
    pub field: f64,
    /// So hoch soll das Blatt nach seiner Stellung sein.
    pub wanted: f64,
    /// Niedriger wird das Blatt nicht: sein Kopf mit „Schließen“.
    pub least: f64,
    /// Bis wohin die Meldungen von oben höchstens reichen, auch wenn das
    /// Blatt mehr frei ließe: über der Karte bis zu ihrer Mitte, damit das
    /// eigene Flugzeug frei bleibt. `None`, wenn das Blatt neben der Karte
    /// steht und die Meldungen bis zu ihm reichen dürfen.
    pub limit: Option<f64>,
}

/// Wie hoch ein Blatt wirklich wird und wie viele Felder darüber für
/// Meldungen bleiben.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetRoom {
    /// Höhe des Blatts in Punkten.
    pub height: f64,
    /// Zahl der Felder für Meldungen über dem Blatt; für
    /// [`crate::messages::fit_over_sheet`].
    pub capacity: usize,
}

/// Teilt den Platz zwischen Meldungen und Blatt (UX-030). Das Blatt wird so
/// hoch, wie seine Stellung sagt, aber nie so hoch, dass darüber weniger
/// als `fields` Felder für Meldungen blieben: Reicht der Platz nicht, wird
/// das Blatt niedriger, nicht die Meldung kleiner. `fields` nennt
/// [`crate::messages::fields_over_sheet`]: so viele, dass keine
/// Luftraummeldung zusammengefasst wird.
///
/// Niedriger als `least` wird das Blatt nicht. Haben selbst darüber nicht
/// alle `fields` Felder Platz, nennt `capacity`, wie viele es sind; die
/// Meldungen wählt dann [`crate::messages::fit_over_sheet`] aus.
#[must_use]
pub fn room_over_sheet(space: &SheetSpace, fields: usize) -> SheetRoom {
    let field = space.field.max(1.0);
    let wanted = space.wanted.max(0.0);
    // So hoch darf das Blatt höchstens sein, damit die Felder Platz haben.
    // Die Zahl der Felder ist klein; als Fließkommazahl ist sie genau.
    let most = space.height - space.above - space.between - fields as f64 * field;
    let height = wanted.min(most).max(space.least.min(wanted));
    let free = space.height - height - space.between;
    let free = space.limit.map_or(free, |limit| free.min(limit)) - space.above;
    // Ein halber Punkt Spiel fängt Rundungen der Oberfläche ab. Der Wert
    // ist nicht negativ und klein.
    let capacity = ((free + 0.5) / field).floor().clamp(0.0, 1000.0) as usize;
    SheetRoom { height, capacity }
}

/// Ein Ort als Text für die Überschrift von „Was ist hier“, z.B.
/// `52,2034° N  13,1564° O`.
#[must_use]
pub fn place_text(latitude: f64, longitude: f64) -> String {
    let part = |value: f64, positive: char, negative: char| {
        let side = if value >= 0.0 { positive } else { negative };
        format!("{:.4}° {side}", value.abs()).replace('.', ",")
    };
    format!(
        "{}  {}",
        part(latitude, 'N', 'S'),
        part(longitude, 'O', 'W')
    )
}

#[cfg(test)]
mod tests {
    use super::{
        Sheet, SheetHeight, SheetKind, SheetSpace, SheetStack, place_text, room_over_sheet,
    };
    use crate::command::CoreError;
    use crate::flights::ChecklistId;
    use crate::phase::Phase;

    fn checklist(id: u64) -> Sheet {
        Sheet::Checklist {
            checklist: ChecklistId(id),
        }
    }

    #[test]
    fn a_sheet_from_the_frame_replaces_what_is_open() {
        let mut stack = SheetStack::default();
        stack.open(Sheet::Checklists, String::new());
        stack.open(checklist(1), String::new());
        assert!(stack.has_back());
        stack.open(Sheet::Navlog, String::new());
        assert_eq!(stack.sheets(), [&Sheet::Navlog]);
        assert!(!stack.has_back());
    }

    #[test]
    fn a_sheet_of_the_same_kind_takes_the_place_of_the_open_one() {
        let mut stack = SheetStack::default();
        stack.open(Sheet::Checklists, String::new());
        stack.open(checklist(1), String::new());
        stack.open(checklist(2), String::new());
        assert_eq!(stack.sheets(), [&Sheet::Checklists, &checklist(2)]);
        assert!(stack.back());
        assert_eq!(stack.top(), Some(&Sheet::Checklists));
        assert!(stack.back());
        assert!(!stack.back());
    }

    #[test]
    fn what_is_here_lies_over_the_navlog_and_back_returns() {
        let mut stack = SheetStack::default();
        stack.open(Sheet::Navlog, String::new());
        stack.open(Sheet::Inspection, String::new());
        assert_eq!(stack.top(), Some(&Sheet::Inspection));
        stack.close_kind(SheetKind::Inspection);
        assert_eq!(stack.sheets(), [&Sheet::Navlog]);
    }

    #[test]
    fn the_height_belongs_to_the_kind_and_is_kept() {
        let mut stack = SheetStack::default();
        assert!(matches!(
            stack.set_height(SheetHeight::High),
            Err(CoreError::NoSheet)
        ));
        assert_eq!(stack.height(SheetKind::Inspection), SheetHeight::Low);
        stack.open(Sheet::Navlog, String::new());
        assert_eq!(stack.height(SheetKind::Navlog), SheetHeight::Half);
        stack.set_height(SheetHeight::High).unwrap();
        stack.clear();
        stack.open(Sheet::Navlog, String::new());
        assert_eq!(stack.height(SheetKind::Navlog), SheetHeight::High);
        assert_eq!(stack.height(SheetKind::Nearest), SheetHeight::Half);
    }

    /// UX-041: Das Blatt, das sich von selbst öffnet, steht niedrig da und
    /// behält seine Höhe für sich: Die Höhe, die der Pilot für Flugplätze
    /// gestellt hat, bleibt, und stellt er dieses Blatt höher, gilt das
    /// nur, solange es offen ist.
    #[test]
    fn ux_041_a_sheet_that_opens_by_itself_keeps_its_own_height() {
        let airport = || Sheet::Airport {
            key: crate::points::PointKey {
                kind: crate::points::PointKind::Airport,
                source: ofd_navdata::Source::OpenAip,
                record_id: "ziel".to_owned(),
            },
        };
        let mut stack = SheetStack::default();
        assert_eq!(stack.top_height(), None);
        stack.open(airport(), String::new());
        assert_eq!(stack.top_height(), Some(SheetHeight::Half));
        stack.set_height(SheetHeight::High).unwrap();
        stack.clear();

        stack.open_low(airport(), "EDDC  DRESDEN".to_owned());
        assert_eq!(stack.top_height(), Some(SheetHeight::Low));
        assert_eq!(stack.top_name(), "EDDC  DRESDEN");
        assert_eq!(stack.height(SheetKind::Airport), SheetHeight::High);
        stack.set_height(SheetHeight::Half).unwrap();
        assert_eq!(stack.top_height(), Some(SheetHeight::Half));
        assert_eq!(stack.height(SheetKind::Airport), SheetHeight::High);
        stack.clear();

        // Von Hand geöffnet gilt wieder die Höhe der Art.
        stack.open(airport(), String::new());
        assert_eq!(stack.top_height(), Some(SheetHeight::High));
    }

    #[test]
    fn no_height_covers_the_whole_map() {
        let mut last = 0.0;
        for height in SheetHeight::ALL {
            let fraction = height.fraction();
            assert!(fraction > last && fraction <= SheetHeight::LIMIT);
            assert_eq!(SheetHeight::from_code(height.code()), Some(height));
            last = fraction;
        }
        // Mehr als die Hälfte des Bildschirms bleibt frei.
        const { assert!(SheetHeight::LIMIT < 0.5) };
        // Über einer Seite ohne Karte ist jede Höhe größer, und der Kopf
        // der Seite bleibt frei.
        for height in SheetHeight::ALL {
            assert!(height.fraction_over_page() > height.fraction());
            assert!(height.fraction_over_page() <= SheetHeight::LIMIT_OVER_PAGE);
        }
        const { assert!(SheetHeight::LIMIT_OVER_PAGE < 0.85) };
        assert_eq!(SheetHeight::Low.higher(), Some(SheetHeight::Half));
        assert_eq!(SheetHeight::High.higher(), None);
        assert_eq!(SheetHeight::Low.lower(), None);
        assert_eq!(SheetHeight::High.lower(), Some(SheetHeight::Half));
    }

    /// Neben der Karte, im Querformat, ist jede Stellung höher als über
    /// ihr, und über dem höchsten Blatt bleibt Platz für die Flugdaten und
    /// eine Meldung.
    #[test]
    fn beside_the_map_a_sheet_is_higher() {
        let mut last = 0.0;
        for height in SheetHeight::ALL {
            let fraction = height.fraction_beside_map();
            assert!(fraction > height.fraction());
            assert!(fraction > last && fraction <= SheetHeight::LIMIT_BESIDE_MAP);
            last = fraction;
        }
        const { assert!(SheetHeight::LIMIT_BESIDE_MAP < 0.75) };
    }

    /// Ein iPad mit 11 Zoll im Querformat: 820 Punkte hoch, davon oben und
    /// unten 12 Punkte Rand; ein Feld ist 78 Punkte hoch, der Abstand 12.
    fn landscape(fraction: f64) -> SheetSpace {
        SheetSpace {
            height: 796.0,
            above: 90.0,
            between: 12.0,
            field: 90.0,
            wanted: (820.0 * fraction).round(),
            least: 94.0,
            limit: None,
        }
    }

    #[test]
    fn a_sheet_gives_way_to_the_fields_above_it() {
        // Niedrig: Das Blatt steht, wie es soll, und darüber bleibt Platz
        // für vier Felder.
        let low = room_over_sheet(&landscape(0.40), 2);
        assert_eq!(low.height, 328.0);
        assert_eq!(low.capacity, 4);
        // Hoch: Für zwei Felder muss das Blatt niedriger werden; mit Blatt,
        // Abstand, Flugdaten und den zwei Feldern ist die Höhe genau voll.
        let wanted = landscape(SheetHeight::LIMIT_BESIDE_MAP);
        let high = room_over_sheet(&wanted, 2);
        assert!(high.height < wanted.wanted);
        assert_eq!(high.capacity, 2);
        assert_eq!(high.height + 12.0 + 90.0 + 2.0 * 90.0, 796.0);
        // Je mehr Felder nötig sind, desto niedriger das Blatt; nie
        // umgekehrt.
        let mut before = f64::MAX;
        for fields in 0..8 {
            let room = room_over_sheet(&wanted, fields);
            assert!(room.height <= before);
            assert!(room.capacity >= fields.min(6), "{fields}: {room:?}");
            before = room.height;
        }
        // Niedriger als sein Kopf wird das Blatt nicht; dann nennt die
        // Zahl der Felder, was wirklich Platz hat.
        let crowded = room_over_sheet(&wanted, 12);
        assert_eq!(crowded.height, 94.0);
        assert_eq!(crowded.capacity, 6);
        // Ohne Meldungen steht das Blatt in seiner Höhe.
        assert_eq!(room_over_sheet(&wanted, 0).height, wanted.wanted);
    }

    #[test]
    fn over_the_map_messages_end_at_its_middle() {
        // Hochformat: 1180 Punkte hoch; die Meldungen reichen bis zur
        // Mitte der Karte, auch wenn über dem niedrigen Blatt mehr frei
        // wäre.
        let portrait = |fraction: f64| SheetSpace {
            height: 1156.0,
            above: 90.0,
            between: 12.0 + 220.0,
            field: 90.0,
            wanted: (1180.0 * fraction).round(),
            least: 94.0,
            limit: Some(566.0),
        };
        let low = room_over_sheet(&portrait(SheetHeight::Low.fraction()), 2);
        assert_eq!(low.height, 307.0);
        assert_eq!(low.capacity, 5);
        let high = room_over_sheet(&portrait(SheetHeight::LIMIT), 2);
        assert_eq!(high.height, 543.0);
        assert_eq!(high.capacity, 3);
        // Vier Felder: Das Blatt macht Platz.
        let crowded = room_over_sheet(&portrait(SheetHeight::LIMIT), 4);
        assert_eq!(crowded.capacity, 4);
        assert_eq!(crowded.height, 1156.0 - 90.0 - 232.0 - 360.0);
    }

    #[test]
    fn the_navlog_sheet_belongs_to_the_flight() {
        let available = |kind: SheetKind, phase: Phase| kind.available(&phase.content());
        assert!(available(SheetKind::Navlog, Phase::Fly));
        assert!(!available(SheetKind::Navlog, Phase::Plan));
        assert!(!available(SheetKind::Navlog, Phase::Debrief));
        assert!(available(SheetKind::Nearest, Phase::Fly));
        assert!(!available(SheetKind::Nearest, Phase::Plan));
        for phase in Phase::ALL {
            for kind in [
                SheetKind::Airport,
                SheetKind::Inspection,
                SheetKind::Checklists,
                SheetKind::Checklist,
            ] {
                assert!(available(kind, phase));
            }
        }
    }

    #[test]
    fn kinds_have_codes_and_titles() {
        let titles: Vec<&str> = SheetKind::ALL.into_iter().map(SheetKind::title).collect();
        assert_eq!(
            titles,
            [
                "Flugplatz",
                "Nächste Flugplätze",
                "Was ist hier",
                "Navlog",
                "Checklisten",
                "Checkliste"
            ]
        );
        for (index, kind) in SheetKind::ALL.into_iter().enumerate() {
            assert!(
                SheetKind::ALL
                    .into_iter()
                    .skip(index + 1)
                    .all(|other| other.code() != kind.code())
            );
        }
    }

    #[test]
    fn a_place_reads_with_a_decimal_comma() {
        assert_eq!(place_text(52.2034, 13.1564), "52,2034° N  13,1564° O");
        assert_eq!(place_text(-1.5, -0.25), "1,5000° S  0,2500° W");
    }
}
