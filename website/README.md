# OpenFlightDeck – Website

Statische Seite ohne Build-Schritt und ohne externe Requests (Schriften und Bilder liegen im Ordner).
Zum Ansehen lokal ausliefern, z. B. `python3 -m http.server` in diesem Ordner, und `http://localhost:8000` öffnen.

- `index.html` – Inhalt (Deutsch, sachlich und ohne direkte Anrede, im Stand des Launchs geschrieben)
- `styles.css` – Gestaltung. Die Seite übernimmt die Formensprache der App: heller Grund, weiße Felder mit dünner Linie, Schwarz für das Gewählte, Magenta nur für die Route, die Farben der Meldungen aus `Design.swift`.
- `main.js` – Umschalter für die Bilder (Luftraummeldung, Schritte der Planung, Ansichten im Flug), Vergrößern eines Bilds, Markierung des aktuellen Abschnitts. Ohne JavaScript bleibt die Seite lesbar und zeigt je Umschalter ein Bild.
- `img/` – Bildschirmfotos der App als WebP. Sie entstehen mit `bilder.py` aus `docs/img/c3-*.jpg` und werden nicht von Hand bearbeitet.
- `bilder.py` – packt die Bilder neu. Aufruf aus der Wurzel des Repos: `python3 website/bilder.py` (braucht Pillow mit WebP). Welches Foto zu welchem Bild wird, steht oben im Skript.
- `fonts/` – Archivo und B612 (SIL Open Font License), siehe `fonts/README.md`
- `logo.svg` – Zeichen „Route durchs O“
- `app-icon.svg`, `app-icon-1024.png`, `apple-touch-icon.png` – das Icon der App (APP-007), unverändert. `bilder.py` holt sie aus `apps/ios/app-icon/` und dem Icon-Set der App; von Hand werden sie nicht bearbeitet.
- `favicon.svg` – dasselbe Zeichen in denselben Farben, für die kleine Größe im Browser kräftiger gezeichnet und mit runden Ecken

## Aufbau der Seite

Einstieg mit der Luftraummeldung in ihren vier Zuständen, dann die drei Bereiche der App in der Reihenfolge eines Flugs (Planung, Flug, Nachbereitung), verbunden durch die Routenlinie. Danach Funktionen im Überblick, Grundsätze, Datenquellen mit Lizenzen, Technik, Roadmap und Mitmachen.

## Regeln für Inhalte

- Die Seite behauptet nur, was in `main` gebaut ist. Vor einer Änderung am Text gegen `docs/STATUS.md` und `docs/parity.md` prüfen.
- Bilder sind echte Bildschirmfotos aus dem Simulator, keine Nachbauten und keine Retusche. Banner wie „Luftfahrtdaten sind 29 Tage alt“ oder „Simulation“ bleiben im Bild; die Seite sagt dazu, was sie bedeuten.
- Jede Datenquelle steht mit Lizenz in der Tabelle „Daten“ und im Fuß.

## Offen

- Neue Bildschirmfotos in voller Auflösung (iPad Air 11 Zoll, 1640 × 2360) mit einem frischen Datenpaket, damit der Hinweis auf alte Daten und die Zeile „Entwicklungsstand“ aus den Bildern verschwinden. Die jetzigen Fotos sind 903 Punkte breit.
- Im HTML als `TODO` markiert: Link zum App Store bzw. TestFlight, Impressum, Datenschutz, Quelle der NOTAMs in der Tabelle „Daten“ (Lizenz noch nicht geklärt).

Gedacht für den Launch ab Phase 1 (App verfügbar). `prefers-reduced-motion` wird respektiert.
