# M8 Wetter und Verkehr: was gebaut ist und was am Bildschirm geprüft wurde

Stand: 1.12.2026, in `main` seit dem 1.12.2026 (Pull Request 24)

Abnahmekriterium laut Fahrplan: METAR und TAF auf der Karte, DWD-Radar, Verkehr von Stratux und FLARM mit relativer Höhe. Was sich rechnen lässt, ist mit Tests belegt (`docs/parity.md`, WX-001 bis WX-011, BRF-002, TRF-001 bis TRF-007, CLI-008); die Festlegungen dahinter stehen in [decisions/0009](decisions/0009-wetter-und-verkehr.md). Hier steht, was sich am Bildschirm zeigt und was offen ist.

Im Flug ist so wenig wie möglich dazugekommen: ein Knopf „Radar“, die Kennung der Station am QNH und je eine kleine Zeile für Wetter, Radar und Verkehr dort, wo schon Quelle und Stand der Daten stehen. Alles andere steht im Blatt des Flugplatzes, in der Spalte „Planen“ und im Bildschirm „Daten“.

**Nichts davon ersetzt eine Flugwetterberatung, und Verkehr ist nie vollständig.** Beides steht in der App an der Stelle, an der es darauf ankommt.

## Wetter auf der Karte

Jede Station mit METAR liegt als Scheibe in der Farbe ihrer Flugkategorie unter dem Zeichen ihres Flugplatzes: grün VFR, blau MVFR, rot IFR, magenta LIFR, grau ohne Kategorie. Ist die Meldung älter als 90 Minuten, bleibt nur ein grauer Ring. Unten links steht, woher das Wetter stammt und wie alt der Abruf ist.

Die App lädt METAR alle 10 und TAF alle 30 Minuten bei aviationweather.gov, solange es Netz gibt. Ohne Netz bleiben die letzten Meldungen mit ihrem Alter stehen, auch nach einem Neustart. Stationen der Nachbarländer stehen mit dem Paket für Deutschland nicht auf der Karte, weil ihre Flugplätze nicht in den Daten sind.

![Wetterstationen auf der Karte](img/m8-wetter-karte.jpg)

## Wetter am Flugplatz

Das Blatt eines Flugplatzes zeigt das METAR im Wortlaut und Zeile für Zeile gelesen, mit Flugkategorie, Zeit der Beobachtung und Alter; darunter Gegen- und Seitenwind je Pistenrichtung, den TAF im Wortlaut und die Vorhersage für die geplante Ankunft (ohne Abflugzeit: für jetzt). Ganz unten stehen Quelle und Abruf.

Hat der Platz keine eigene Meldung, gilt die der nächsten Station bis 50 NM, mit Name und Entfernung. Für Schönhagen am 1.12.2026 um 07:05 UTC, aus dem Programm `ofd wx`:

```
EDAZ  SCHOENHAGEN
  METAR EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt, beobachtet 01.12.2026 06:50 UTC, 15 min alt
    METAR EDDB 010650Z AUTO 17007KT CAVOK M01/M02 Q1030 NOSIG
    Flugkategorie: VFR
    Wind: aus 170° mit 7 kt
  Wind auf den Pisten
    07   072° rechtweisend: Rückenwind 1 kt, Seitenwind 7 kt von rechts
```

Von Hand nachgerechnet für Berlin: Wind aus 170° mit 7 kt auf der Piste 06R (064° rechtweisend) sind 7 · cos 106° = −1,9 kt längs, also Rückenwind, und 7 · sin 106° = 6,7 kt von rechts.

![Das Blatt eines Flugplatzes mit METAR, Wind je Piste und TAF](img/m8-flugplatz-wetter.jpg)

## QNH aus dem METAR

Ohne Eingabe gilt das QNH der nächsten Station, wenn sie höchstens 50 NM entfernt ist und ihre Meldung nicht veraltet ist. In der Datenleiste steht dann die Kennung der Station über dem Wert („QNH EDDB“); die Eingabe und die Spalte „Planen“ nennen Station, Entfernung und Alter der Meldung. Eine Eingabe geht vor, „Zurücknehmen“ lässt wieder die Station gelten.

Dieses QNH geht wie ein eingegebenes in Warnungen, nächste Zone, Profil und Planung ein. Die Grenzen von 50 NM und 90 Minuten sind eine erste Setzung; Rene hat sich die Regel am 1.12.2026 erklären lassen und nichts geändert ([decisions/0009](decisions/0009-wetter-und-verkehr.md), Punkt 15).

## Wetter in „Bereit zum Flug“

Die Liste hat eine sechste Zeile „Wetter“. Sie urteilt nach der Flugkategorie: am Start und am Ziel aus dem METAR, am Ziel zur Ankunft aus dem TAF, dazwischen aus den Stationen bis 25 NM neben der Route. „In Ordnung“ steht nur da, wenn alles vorliegt, aktuell ist und VFR meldet; IFR oder LIFR irgendwo ist ein Problem, MVFR ein Hinweis; ohne Wetter ist die Zeile „nicht geprüft“. Jede Fassung sagt, dass sie keine Flugwetterberatung ersetzt. Ein Tipp öffnet das Blatt des Zielplatzes.

## Niederschlagsradar

Der Knopf „Radar“ legt das Radarbild des Deutschen Wetterdienstes über die Karte: über Gelände und Basiskarte, unter Lufträumen, Route und Beschriftung. Unten links stehen die Zeit des Bildes, sein Alter und die Quelle. Gezeigt wird das jüngste Bild, das mindestens zehn Minuten alt ist; so ist es im Regelfall gemessen und keine Vorhersage. Ohne Netz bleibt die Schicht leer.

![Das Niederschlagsradar über der Karte](img/m8-radar.jpg)

## Verkehr

Im Bildschirm „Daten“ lässt sich einschalten, dass die App auf einen Empfänger im WLAN hört: GDL90 auf UDP-Port 4000 (etwa Stratux), die NMEA-Sätze eines FLARM auf UDP-Port 10110 oder über TCP an einer Adresse, die der Pilot einträgt. Das iPad muss dazu im WLAN des Empfängers sein und der App den Zugriff auf das lokale Netzwerk erlauben.

- **Ziele auf der Karte:** eine Pfeilspitze in Flugrichtung, darunter die Höhe relativ zum eigenen Flugzeug („+800 ft ↓“), ab Zoomstufe 9 darüber das Rufzeichen. Ein Ziel ohne bekannte Richtung ist eine Raute, eines am Boden blass.
- **Die relative Höhe ist ehrlich:** genau aus zwei Druckhöhen oder vom FLARM; sonst geschätzt und mit „ca.“ bezeichnet (in der Liste mit „≈“); ohne eigene Höhe steht keine da.
- **Keine eigene Kollisionswarnung.** Nennt der Empfänger eine Warnstufe, steht das Ziel in deren Farbe da.
- **Ziele mit `NoTrack`** stehen ohne Kennung da. Gespeichert wird Verkehr nie, von keinem Ziel.
- **Der Empfänger in einer Zeile** unten links: „Verkehr: Stratux, 5 Ziele“. Sendet er fünf Sekunden nichts, steht im Flug ein gelber Hinweis über der Karte („stumm seit 11 s“), bis er sich wieder meldet oder der Pilot den Hinweis antippt.
- **Die Position des Empfängers geht der des iPads vor,** wenn er ihre Genauigkeit nennt (GDL90). Fällt sie aus, übernimmt das iPad.

![Verkehr auf der Karte aus dem nachgestellten GDL90-Mitschnitt](img/m8-verkehr.jpg)

![Verkehr auf der Karte aus dem nachgestellten FLARM-Mitschnitt, mit einem Ziel ohne Kennung](img/m8-verkehr-flarm.jpg)

![Der Bildschirm „Daten“ mit Wetter und Verkehrsempfänger](img/m8-daten.jpg)

## Ohne Empfänger ausprobieren

`tools/traffic-fixtures/replay.py` spielt einen Mitschnitt über das Netz ab, an den Simulator auf demselben Mac oder an ein iPad im selben WLAN:

```bash
python3 tools/traffic-fixtures/replay.py fixtures/traffic/gdl90-nachgestellt.capture
```

```bash
python3 tools/traffic-fixtures/replay.py --host <Adresse des iPads> fixtures/traffic/flarm-nachgestellt.capture
```

Das Programm `ofd` liest dieselben Dateien ohne Netz: `ofd traffic <mitschnitt>` nennt Empfänger und Ziele, `ofd wx --data <paketordner> --metar <datei> --taf <datei> [<kennung> ...]` die Meldungen.

## Was am Bildschirm geprüft ist

Am 1.12.2026 im iPad-Simulator (iPad Pro 11 Zoll) auf Renes Mac, mit den vorhandenen Paketen für Deutschland und mit Netz. Die App ließ sich ohne Änderung und ohne Warnung bauen.

| Was | Was zu sehen war |
| --- | --- |
| Wetterstationen auf der Karte | Scheiben in der Farbe der Flugkategorie; unten links „Wetter: aviationweather.gov (NOAA/NWS), Abruf vor 1 min“ |
| Niederschlagsradar | Der Knopf schaltet die Schicht ein und aus. Die Kacheln kamen vom DWD; unten links „Radar 08:30 UTC, 10 min alt · Quelle: Deutscher Wetterdienst“. An dem Morgen fiel kein Niederschlag, das Bild oben ist deshalb leer |
| Blatt des Flugplatzes | EDDB mit eigenem METAR, Wind je Piste und TAF; EDAZ mit der Meldung der Nachbarstation („EDDB BERLIN-BRANDENBURG, 15,3 NM entfernt“) |
| QNH aus dem METAR | Ohne Eingabe steht in der Datenleiste „QNH EDDB ✎ 1030“ |
| Verkehrsempfänger | Mit dem nachgestellten Mitschnitt: die Zeile unten links, die Liste der Ziele im Bildschirm „Daten“, der gelbe Hinweis bei stummem Empfänger; ein Tipp nimmt ihn weg |
| Verkehr auf der Karte | Mit dem GDL90-Mitschnitt: Pfeilspitzen in Flugrichtung, darunter „+1000 ft ↓“, „–200 ft“ und „–1000 ft ↑“, darüber DLH4AB, DEXYZ und DMXYZ; das eigene Flugzeug bewegt sich weiter. Mit dem FLARM-Mitschnitt: DD8F12 „–400 ft“, DDB222 „–1300 ft ↓“, 3D5678 „+300 ft ↑“ und ein Ziel mit `NoTrack` als „+100 ft“ ohne Kennung. Die geschätzte Höhe („ca.“) kam dabei nicht vor; sie ist nur durch Tests belegt |

Weitere Bilder: [Übersicht der Stationen](img/m8-wetter-uebersicht.jpg), [TAF im Blatt](img/m8-flugplatz-taf.jpg), [Meldung der Nachbarstation](img/m8-flugplatz-nachbarstation.jpg), [QNH mit Station](img/m8-qnh.jpg).

Was dabei aufgefallen ist:

- **Beim ersten Bau fehlten die Ziele auf der Karte, und das eigene Flugzeug blieb stehen.** Die Höhe der Ziele enthielt Zeichen, die die Schrift der Karte nicht mitbringt. Das ist behoben und mit einem Test abgesichert ([decisions/0009](decisions/0009-wetter-und-verkehr.md), Punkt 38).
- **Weit hineingezoomt verdeckt das Zeichen des Flugplatzes die Wetterscheibe fast ganz;** bei EDDB bleibt nur ein schmaler Rand in der Farbe der Flugkategorie.
- **Ein Ziel am Boden auf dem Flugplatz ist kaum zu lesen:** Das nachgestellte Fahrzeug FOLLOWME liegt blass über Zeichen und Namen von Schönhagen. Das gehört zum Aufräumen der Flugansicht.
- **Die Zahl der Ziele in der Zeile unten links wechselt zwischen 4 und 5,** wenn der Mitschnitt von vorn beginnt. Das kommt vom Abspielen in Schleife.
- **Mit dem FLARM-Mitschnitt bleibt im Simulator „Keine Position“ stehen.** Die Position eines FLARM übernimmt die App nicht, weil die Sätze keine Genauigkeit nennen, und der Simulator liefert von sich aus nur einen einzelnen Fix. Für das Bild mit den FLARM-Zielen bekam der Simulator deshalb eine laufende Position und eine Höhe von außen. Ob das iPad die Position übernimmt, wenn ein Empfänger verstummt, ließ sich deshalb im Simulator nicht prüfen; das gehört zur Probe am Gerät.
- **Die Pistenrichtung von EDDB steht in den Daten als 064° rechtweisend.** Das passt eher zur missweisenden Richtung der Piste 06R. Der Wind je Piste rechnet mit diesem Wert; der Fehler wäre klein, aber die Angabe „rechtweisend“ wäre falsch. Zu prüfen gegen das Luftfahrthandbuch, zusammen mit den anderen Daten aus openAIP.

## Was offen ist

- **Echte Mitschnitte fehlen.** Die Mitschnitte in `fixtures/traffic` sind nachgestellt. TRF-001 und TRF-002 bleiben „in Arbeit“, bis ein echter Stratux und ein echtes FLARM gelesen sind. Rene besorgt den Empfänger.
- **Rundsendungen im WLAN:** Ein Stratux sendet GDL90 gezielt an jedes Gerät in seinem WLAN; das empfängt die App. Sendet ein Empfänger an alle zugleich (Broadcast), braucht eine iOS-App dafür eine eigene Freigabe von Apple (Multicast-Berechtigung). Ob Renes Empfänger das betrifft, zeigt die Probe am Gerät.
- **`NoTrack`:** Die Frage an Rene ist offen (TRF-003).
- **Das eigene Flugzeug als Ziel:** Meldet der Empfänger keine eigene Adresse (FLARM), kann das eigene Flugzeug als Ziel erscheinen, wenn ein zweites Gerät seinen Transponder hört.
- **Kein Geoidmodell:** Meldet ein GDL90-Gerät die Höhe über dem Ellipsoid, gilt für die eigene Höhe weiter die des iPads.
- **Die Druckhöhe des Empfängers geht noch nicht in die Luftraumwarnungen ein.** Sie wäre die barometrische Quelle, die seit M7 als nächster Schritt vorgemerkt ist; das berührt `ofd-alerts` und braucht eine eigene Entscheidung.
- **SIGMET** lädt die App nicht; der Plan nennt sie im Fließtext, eine Zeile in `parity.md` gibt es nicht.
- **Das Rechteck für das Wetter ist fest** (Deutschland mit Rand). Für weitere Länder muss es mit den Paketen wachsen.
- **Kommt ein Radarbild beim DWD später als zehn Minuten,** bleibt die Schicht leer, bis das nächste da ist. Erkennen kann die App das nicht.
- **Ein eigener Server für das Wetter,** wie der Plan ihn vorsah, ist nicht gebaut. Für die Beta mit vielen Geräten ist neu zu prüfen, ob die direkte Abfrage reicht.
- **Im Flug ist die Spalte der Knöpfe um „Radar“ länger geworden.** Das gehört zum vorgemerkten Aufräumen der Flugansicht.
