//! Navigationsdaten als SQLite-Datei mit R*Tree-Index (NAV-005).
//!
//! Die Pipeline schreibt die Datei einmal mit [`NavStore::create`]; die App
//! öffnet sie nur lesend. Jeder Eintrag behält Quelle, Kennung und Datenstand.
//!
//! Der R*Tree hält zu jedem Luftraum und jedem Flugplatz ein Rechteck in
//! Breite und Länge. Eine Abfrage holt erst die Kandidaten über den Index und
//! prüft sie dann genau mit `ofd-geo`. Einmal gelesene Lufträume bleiben im
//! Speicher, weil ihr Aufbau die eigentliche Arbeit ist.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use ofd_geo::{LatLon, Traversal, VerticalBounds, VerticalLimit, direct, distance, inverse};
use ofd_units::{AltitudeAmsl, Distance, FlightLevel, HeightAgl, TrueCourse};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Row, params};

use crate::{
    Activation, Airport, AirportKind, Airspace, AirspaceClass, AirspaceKind, AirspaceShape,
    CalendarDate, Frequency, FrequencyKind, NavData, Navaid, NavaidKind, NavdataError, Obstacle,
    ObstacleKind, Origin, RadioFrequency, ReportingPoint, Runway, RunwayStatus, Source, Surface,
    UtcTime,
};

/// Version des Datenbankschemas. Ändert sich das Schema, steigt die Zahl, und
/// ältere Fassungen der App lehnen die Datei ab, statt sie falsch zu lesen.
///
/// - 1: Stand von M3.
/// - 2: Tabelle `reporting_point_airport` mit den Flugplätzen eines
///   Meldepunkts (NAV-015).
/// - 3: Tabelle `airspace_frequency` mit den Frequenzen und Rufnamen eines
///   Luftraums (PHASE-007).
pub const SCHEMA_VERSION: u32 = 3;

/// Älteste Schema-Version, die diese Fassung noch liest. Einer Datenbank in
/// Version 1 fehlen die Flugplätze der Meldepunkte, einer in Version 1 oder 2
/// die Frequenzen der Lufträume; alles andere steht dort wie in Version 3.
pub const OLDEST_READABLE_SCHEMA: u32 = 1;

/// Zugabe um das Rechteck eines Luftraums in Grad (rund 100 m). Sie deckt ab,
/// dass Geodäten zwischen zwei Ecken leicht über deren Rechteck hinausragen.
const BOX_MARGIN_DEG: f64 = 0.001;

/// Längstes Stück einer Route, um das ein Suchrechteck gelegt wird. Eine
/// Geodäte dieser Länge weicht von der geraden Linie zwischen ihren Enden in
/// Breite und Länge um höchstens rund zehn Meter ab; [`BOX_MARGIN_DEG`] deckt
/// das ab.
const ROUTE_STEP_M: f64 = 20_000.0;

/// Meter je Grad Breite, bewusst knapp angesetzt, damit Suchrechtecke eher zu
/// groß als zu klein werden.
const METERS_PER_DEGREE: f64 = 110_000.0;

const SCHEMA: &str = "
CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE airspace (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL, class TEXT NOT NULL, kind TEXT NOT NULL,
    lower TEXT NOT NULL, upper TEXT NOT NULL,
    lower_minimum TEXT, upper_maximum TEXT,
    by_notam INTEGER NOT NULL, on_request INTEGER NOT NULL, on_demand INTEGER NOT NULL,
    active_from TEXT, active_until TEXT,
    corners BLOB NOT NULL,
    source TEXT NOT NULL, record_id TEXT NOT NULL, as_of TEXT NOT NULL
);
CREATE VIRTUAL TABLE airspace_index USING rtree(id, min_lat, max_lat, min_lon, max_lon);
CREATE TABLE airspace_frequency (
    airspace_id INTEGER NOT NULL, position INTEGER NOT NULL,
    khz INTEGER NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL, is_primary INTEGER NOT NULL,
    PRIMARY KEY (airspace_id, position)
);
CREATE TABLE airport (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL, icao TEXT, kind TEXT NOT NULL,
    lat REAL NOT NULL, lon REAL NOT NULL, elevation_ft REAL,
    ppr INTEGER NOT NULL, private_use INTEGER NOT NULL,
    source TEXT NOT NULL, record_id TEXT NOT NULL, as_of TEXT NOT NULL
);
CREATE VIRTUAL TABLE airport_index USING rtree(id, min_lat, max_lat, min_lon, max_lon);
CREATE TABLE runway (
    airport_id INTEGER NOT NULL, position INTEGER NOT NULL,
    designator TEXT NOT NULL, true_heading REAL, length_m REAL, width_m REAL,
    surface TEXT NOT NULL, status TEXT NOT NULL,
    PRIMARY KEY (airport_id, position)
);
CREATE TABLE frequency (
    airport_id INTEGER NOT NULL, position INTEGER NOT NULL,
    khz INTEGER NOT NULL, kind TEXT NOT NULL, name TEXT NOT NULL, is_primary INTEGER NOT NULL,
    PRIMARY KEY (airport_id, position)
);
CREATE TABLE navaid (
    id INTEGER PRIMARY KEY,
    identifier TEXT NOT NULL, name TEXT NOT NULL, kind TEXT NOT NULL,
    lat REAL NOT NULL, lon REAL NOT NULL, elevation_ft REAL, khz INTEGER, channel TEXT,
    source TEXT NOT NULL, record_id TEXT NOT NULL, as_of TEXT NOT NULL
);
CREATE TABLE obstacle (
    id INTEGER PRIMARY KEY,
    name TEXT, kind TEXT NOT NULL,
    lat REAL NOT NULL, lon REAL NOT NULL, base_ft REAL NOT NULL, height_ft REAL,
    source TEXT NOT NULL, record_id TEXT NOT NULL, as_of TEXT NOT NULL
);
CREATE TABLE reporting_point (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL, compulsory INTEGER NOT NULL,
    lat REAL NOT NULL, lon REAL NOT NULL,
    source TEXT NOT NULL, record_id TEXT NOT NULL, as_of TEXT NOT NULL
);
CREATE TABLE reporting_point_airport (
    point_id INTEGER NOT NULL, position INTEGER NOT NULL, airport_record TEXT NOT NULL,
    PRIMARY KEY (point_id, position)
);
";

const AIRSPACE_COLUMNS: &str = "id, name, class, kind, lower, upper, lower_minimum, upper_maximum, \
     by_notam, on_request, on_demand, corners, source, record_id, as_of, active_from, active_until";
const AIRPORT_COLUMNS: &str =
    "id, name, icao, kind, lat, lon, elevation_ft, ppr, private_use, source, record_id, as_of";

/// Ein Luftraum, dessen seitliche Grenze eine Route kreuzt oder enthält.
#[derive(Debug, Clone, PartialEq)]
pub struct AirspaceCrossing {
    /// Der Luftraum.
    pub airspace: Arc<Airspace>,
    /// Abschnitte der Route innerhalb der seitlichen Grenze, in Flugrichtung.
    /// Mindestens einer.
    pub traversals: Vec<Traversal>,
}

/// Geöffnete Navigationsdatenbank.
#[derive(Debug)]
pub struct NavStore {
    connection: Connection,
    /// Schema-Version der geöffneten Datei.
    schema: u32,
    /// Bereits aufgebaute Lufträume nach Zeilennummer.
    airspaces: Mutex<HashMap<i64, Arc<Airspace>>>,
}

impl NavStore {
    /// Schreibt `data` in eine neue Datenbankdatei. Fehler, wenn es die Datei
    /// schon gibt; ein Paket wird nie überschrieben.
    pub fn create(path: &Path, data: &NavData) -> Result<(), NavdataError> {
        if path.exists() {
            return Err(NavdataError::Store {
                detail: format!("{} existiert bereits", path.display()),
            });
        }
        let mut connection = Connection::open(path)?;
        write(&mut connection, data)
    }

    /// Öffnet eine Datenbankdatei nur lesend.
    pub fn open(path: &Path) -> Result<Self, NavdataError> {
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        Self::from_connection(connection)
    }

    /// Legt die Daten in einer Datenbank im Arbeitsspeicher an, für Tests und
    /// Werkzeuge.
    pub fn in_memory(data: &NavData) -> Result<Self, NavdataError> {
        let mut connection = Connection::open_in_memory()?;
        write(&mut connection, data)?;
        Self::from_connection(connection)
    }

    fn from_connection(connection: Connection) -> Result<Self, NavdataError> {
        let found: Option<String> = connection
            .query_row(
                "SELECT value FROM meta WHERE key = 'schema_version'",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(|err| NavdataError::Store {
                detail: format!("keine Navigationsdatenbank: {err}"),
            })?;
        let found = found.unwrap_or_default();
        let schema = found
            .parse::<u32>()
            .ok()
            .filter(|version| (OLDEST_READABLE_SCHEMA..=SCHEMA_VERSION).contains(version))
            .ok_or(NavdataError::SchemaVersion {
                found,
                expected: SCHEMA_VERSION,
            })?;
        Ok(Self {
            connection,
            schema,
            airspaces: Mutex::new(HashMap::new()),
        })
    }

    /// Schema-Version der geöffneten Datei, zwischen
    /// [`OLDEST_READABLE_SCHEMA`] und [`SCHEMA_VERSION`].
    #[must_use]
    pub fn schema_version(&self) -> u32 {
        self.schema
    }

    /// „Was ist hier“: alle Lufträume, in deren seitlicher Grenze `position`
    /// liegt, ohne Rücksicht auf die Höhe. Der Rand zählt dazu.
    pub fn airspaces_at(&self, position: LatLon) -> Result<Vec<Arc<Airspace>>, NavdataError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id FROM airspace_index \
             WHERE min_lat <= ?1 AND max_lat >= ?1 AND min_lon <= ?2 AND max_lon >= ?2 \
             ORDER BY id",
        )?;
        let candidates = statement
            .query_map(params![position.lat(), position.lon()], |row| {
                row.get::<_, i64>(0)
            })?
            .collect::<Result<Vec<i64>, _>>()?;

        let mut found = Vec::new();
        for id in candidates {
            let airspace = self.airspace(id)?;
            if airspace.shape.volume().contains_lateral(position) {
                found.push(airspace);
            }
        }
        Ok(found)
    }

    /// Alle Lufträume, deren Name mit `prefix` beginnt, in der Reihenfolge
    /// der Datenbank. Groß- und Kleinschreibung zählen. So findet der Kern
    /// zu einer Kennung aus einem NOTAM (`ED-R73C`) das Gebiet, auch wenn
    /// der Name weitergeht (`ED-R73C ALTENGRABOW NOTAM`); ob das Zeichen
    /// nach der Kennung dazu passt, prüft, wer fragt.
    pub fn airspaces_named(&self, prefix: &str) -> Result<Vec<Arc<Airspace>>, NavdataError> {
        if prefix.is_empty() {
            return Ok(Vec::new());
        }
        let mut statement = self.connection.prepare_cached(
            "SELECT id FROM airspace WHERE substr(name, 1, length(?1)) = ?1 ORDER BY id",
        )?;
        let ids = statement
            .query_map(params![prefix], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<i64>, _>>()?;
        ids.into_iter().map(|id| self.airspace(id)).collect()
    }

    /// Lufträume entlang der Route: alle, deren seitliche Grenze die Route
    /// kreuzt oder in denen sie beginnt, endet oder ganz verläuft, ohne
    /// Rücksicht auf die Höhe. Geordnet nach dem ersten Eintritt, bei
    /// Gleichstand nach dem Namen.
    ///
    /// `route` sind die Wegpunkte in Flugrichtung, verbunden durch Geodäten.
    pub fn airspaces_along(&self, route: &[LatLon]) -> Result<Vec<AirspaceCrossing>, NavdataError> {
        self.airspaces_along_where(route, &|_| true)
    }

    /// Wie [`Self::airspaces_along`], aber nur für Lufträume, die `wanted`
    /// annimmt. Die Schnitte mit der Route werden für die übrigen gar nicht
    /// erst gerechnet; das spart Zeit, wenn wie bei den Warnungen jede
    /// Sekunde gefragt wird und großräumige Gebiete nicht interessieren.
    pub fn airspaces_along_where(
        &self,
        route: &[LatLon],
        wanted: &dyn Fn(&Airspace) -> bool,
    ) -> Result<Vec<AirspaceCrossing>, NavdataError> {
        let unusable = |err: ofd_geo::GeoError| NavdataError::Route {
            detail: err.to_string(),
        };
        if route.len() < 2 {
            return Err(unusable(ofd_geo::GeoError::RouteTooShort));
        }
        let mut candidates = BTreeSet::new();
        let mut statement = self.connection.prepare_cached(
            "SELECT id FROM airspace_index \
             WHERE max_lat >= ?1 AND min_lat <= ?2 AND max_lon >= ?3 AND min_lon <= ?4",
        )?;
        for (from, to) in route.iter().zip(route.iter().skip(1)) {
            let line = inverse(*from, *to).map_err(unusable)?;
            let length_m = line.distance.as_m();
            // Das Leg in Stücke von höchstens ROUTE_STEP_M teilen und um jedes
            // ein Rechteck legen.
            let pieces = (length_m / ROUTE_STEP_M).ceil().max(1.0);
            let mut start = *from;
            let mut piece = 1.0;
            while piece <= pieces {
                let end = if piece >= pieces {
                    *to
                } else {
                    let along = Distance::from_m(length_m * piece / pieces)
                        .map_err(|err| unusable(err.into()))?;
                    direct(*from, line.initial_course, along).map_err(unusable)?
                };
                let (min_lat, max_lat) = (start.lat().min(end.lat()), start.lat().max(end.lat()));
                let (mut min_lon, mut max_lon) =
                    (start.lon().min(end.lon()), start.lon().max(end.lon()));
                if max_lon - min_lon > 180.0 {
                    // Das Stück läuft über die Datumsgrenze.
                    min_lon = -180.0;
                    max_lon = 180.0;
                }
                let ids = statement
                    .query_map(
                        params![
                            min_lat - BOX_MARGIN_DEG,
                            max_lat + BOX_MARGIN_DEG,
                            min_lon - BOX_MARGIN_DEG,
                            max_lon + BOX_MARGIN_DEG
                        ],
                        |row| row.get::<_, i64>(0),
                    )?
                    .collect::<Result<Vec<i64>, _>>()?;
                candidates.extend(ids);
                start = end;
                piece += 1.0;
            }
        }

        let mut found = Vec::new();
        for id in candidates {
            let airspace = self.airspace(id)?;
            if !wanted(&airspace) {
                continue;
            }
            let traversals = airspace
                .shape
                .volume()
                .boundary()
                .traversals(route)
                .map_err(unusable)?;
            if !traversals.is_empty() {
                found.push(AirspaceCrossing {
                    airspace,
                    traversals,
                });
            }
        }
        let first_entry = |crossing: &AirspaceCrossing| {
            crossing
                .traversals
                .first()
                .map_or(0.0, |traversal| traversal.entry.distance.as_m())
        };
        found.sort_by(|a, b| {
            first_entry(a)
                .total_cmp(&first_entry(b))
                .then_with(|| a.airspace.name.cmp(&b.airspace.name))
        });
        Ok(found)
    }

    /// Flugplätze mit der ICAO-Ortskennung `code`; Groß- und Kleinschreibung
    /// spielen keine Rolle. Die Kennung sollte eindeutig sein, die Quelle
    /// garantiert das aber nicht; deshalb eine Liste.
    pub fn airports_by_icao(&self, code: &str) -> Result<Vec<Airport>, NavdataError> {
        let sql = format!(
            "SELECT {AIRPORT_COLUMNS} FROM airport WHERE upper(icao) = upper(?1) ORDER BY id"
        );
        let rows = self
            .connection
            .prepare_cached(&sql)?
            .query_map([code.trim()], airport_row)?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter().map(|row| self.airport(row)).collect()
    }

    /// Flugplätze im Umkreis `radius` um `center`, der nächste zuerst, jeweils
    /// mit ihrer Entfernung.
    pub fn airports_near(
        &self,
        center: LatLon,
        radius: Distance,
    ) -> Result<Vec<(Airport, Distance)>, NavdataError> {
        let reach = radius.as_m().max(0.0);
        let lat_span = reach / METERS_PER_DEGREE;
        let narrowing = center.lat().to_radians().cos().max(0.01);
        let lon_span = reach / (METERS_PER_DEGREE * narrowing);
        let (min_lat, max_lat) = (center.lat() - lat_span, center.lat() + lat_span);
        // Reicht das Suchrechteck über die Datumsgrenze, wird rundum gesucht.
        let (min_lon, max_lon) =
            if center.lon() - lon_span < -180.0 || center.lon() + lon_span > 180.0 {
                (-180.0, 180.0)
            } else {
                (center.lon() - lon_span, center.lon() + lon_span)
            };

        let sql = format!(
            "SELECT {AIRPORT_COLUMNS} FROM airport WHERE id IN (\
                 SELECT id FROM airport_index \
                 WHERE max_lat >= ?1 AND min_lat <= ?2 AND max_lon >= ?3 AND min_lon <= ?4)"
        );
        let mut statement = self.connection.prepare_cached(&sql)?;
        let rows = statement
            .query_map(params![min_lat, max_lat, min_lon, max_lon], airport_row)?
            .collect::<Result<Vec<_>, _>>()?;

        let mut found = Vec::new();
        for row in rows {
            let airport = self.airport(row)?;
            let apart =
                distance(center, airport.position).map_err(|err| corrupt("airport", err))?;
            if apart <= radius {
                found.push((airport, apart));
            }
        }
        found.sort_by(|a, b| a.1.as_m().total_cmp(&b.1.as_m()));
        Ok(found)
    }

    /// Liest alle Lufträume in den Speicher, damit spätere Abfragen nichts
    /// mehr aufbauen müssen. Liefert ihre Zahl.
    pub fn preload_airspaces(&self) -> Result<usize, NavdataError> {
        let ids = self
            .connection
            .prepare("SELECT id FROM airspace ORDER BY id")?
            .query_map([], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<i64>, _>>()?;
        for id in &ids {
            self.airspace(*id)?;
        }
        Ok(ids.len())
    }

    /// Liest den ganzen Bestand zurück ins Modell.
    pub fn load_all(&self) -> Result<NavData, NavdataError> {
        let ids = self
            .connection
            .prepare("SELECT id FROM airspace ORDER BY id")?
            .query_map([], |row| row.get::<_, i64>(0))?
            .collect::<Result<Vec<i64>, _>>()?;
        let mut airspaces = Vec::with_capacity(ids.len());
        for id in ids {
            airspaces.push(self.airspace(id)?.as_ref().clone());
        }

        let obstacles = self
            .connection
            .prepare(
                "SELECT name, kind, lat, lon, base_ft, height_ft, source, record_id, as_of \
                 FROM obstacle ORDER BY id",
            )?
            .query_map([], obstacle_row)?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(ObstacleRow::into_model)
            .collect::<Result<Vec<_>, _>>()?;

        Ok(NavData {
            airspaces,
            airports: self.all_airports()?,
            navaids: self.all_navaids()?,
            obstacles,
            reporting_points: self.all_reporting_points()?,
        })
    }

    /// Alle Flugplätze mit Pisten und Frequenzen, in der Reihenfolge der
    /// Datenbank. Gedacht für die Suche, die den Bestand einmal liest.
    pub fn all_airports(&self) -> Result<Vec<Airport>, NavdataError> {
        let sql = format!("SELECT {AIRPORT_COLUMNS} FROM airport ORDER BY id");
        let rows = self
            .connection
            .prepare(&sql)?
            .query_map([], airport_row)?
            .collect::<Result<Vec<_>, _>>()?;
        rows.into_iter().map(|row| self.airport(row)).collect()
    }

    /// Alle Funknavigationsanlagen, in der Reihenfolge der Datenbank.
    pub fn all_navaids(&self) -> Result<Vec<Navaid>, NavdataError> {
        self.connection
            .prepare(
                "SELECT identifier, name, kind, lat, lon, elevation_ft, khz, channel, \
                 source, record_id, as_of FROM navaid ORDER BY id",
            )?
            .query_map([], navaid_row)?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(NavaidRow::into_model)
            .collect()
    }

    /// Alle Meldepunkte mit ihren Flugplätzen, in der Reihenfolge der
    /// Datenbank. Aus einer Datenbank in Schema-Version 1 kommen sie ohne
    /// Flugplätze.
    pub fn all_reporting_points(&self) -> Result<Vec<ReportingPoint>, NavdataError> {
        let mut links: HashMap<i64, Vec<String>> = HashMap::new();
        if self.schema >= 2 {
            let rows = self
                .connection
                .prepare(
                    "SELECT point_id, airport_record FROM reporting_point_airport \
                     ORDER BY point_id, position",
                )?
                .query_map([], |row| {
                    Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<Result<Vec<_>, _>>()?;
            for (point, airport) in rows {
                links.entry(point).or_default().push(airport);
            }
        }
        self.connection
            .prepare(
                "SELECT id, name, compulsory, lat, lon, source, record_id, as_of \
                 FROM reporting_point ORDER BY id",
            )?
            .query_map([], point_row)?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|row| {
                let airports = links.remove(&row.id).unwrap_or_default();
                row.into_model(airports)
            })
            .collect()
    }

    /// Ein Luftraum nach Zeilennummer, aus dem Speicher oder frisch gelesen.
    fn airspace(&self, id: i64) -> Result<Arc<Airspace>, NavdataError> {
        let cached = self
            .airspaces
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&id)
            .cloned();
        if let Some(airspace) = cached {
            return Ok(airspace);
        }
        let sql = format!("SELECT {AIRSPACE_COLUMNS} FROM airspace WHERE id = ?1");
        let row = self
            .connection
            .prepare_cached(&sql)?
            .query_row([id], airspace_row)?;
        // Frequenzen am Luftraum gibt es seit Schema-Version 3; aus einer
        // älteren Datenbank kommt der Luftraum ohne.
        let frequencies = if self.schema >= 3 {
            self.frequencies(
                "SELECT khz, kind, name, is_primary FROM airspace_frequency \
                 WHERE airspace_id = ?1 ORDER BY position",
                id,
            )?
        } else {
            Vec::new()
        };
        let airspace = Arc::new(row.into_model(frequencies)?);
        self.airspaces
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id, Arc::clone(&airspace));
        Ok(airspace)
    }

    /// Die Frequenzen zu einem Flugplatz oder Luftraum; `sql` wählt Frequenz,
    /// Verwendung, Namen und Hauptfrequenz zur Zeilennummer `owner`.
    fn frequencies(&self, sql: &str, owner: i64) -> Result<Vec<Frequency>, NavdataError> {
        self.connection
            .prepare_cached(sql)?
            .query_map([owner], |r| {
                Ok((
                    r.get::<_, u32>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|(khz, kind, name, primary)| {
                Ok(Frequency {
                    frequency: RadioFrequency::from_khz(f64::from(khz))
                        .map_err(|err| corrupt("frequency", err))?,
                    kind: code("frequency", &kind, FrequencyKind::from_code)?,
                    name,
                    primary,
                })
            })
            .collect()
    }

    /// Ergänzt einen Flugplatz um Pisten und Frequenzen.
    fn airport(&self, row: AirportRow) -> Result<Airport, NavdataError> {
        let runways = self
            .connection
            .prepare_cached(
                "SELECT designator, true_heading, length_m, width_m, surface, status \
                 FROM runway WHERE airport_id = ?1 ORDER BY position",
            )?
            .query_map([row.id], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<f64>>(1)?,
                    r.get::<_, Option<f64>>(2)?,
                    r.get::<_, Option<f64>>(3)?,
                    r.get::<_, String>(4)?,
                    r.get::<_, String>(5)?,
                ))
            })?
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .map(|(designator, heading, length, width, surface, status)| {
                Ok(Runway {
                    designator,
                    true_heading: heading
                        .map(TrueCourse::from_degrees)
                        .transpose()
                        .map_err(|err| corrupt("runway", err))?,
                    length: length
                        .map(Distance::from_m)
                        .transpose()
                        .map_err(|err| corrupt("runway", err))?,
                    width: width
                        .map(Distance::from_m)
                        .transpose()
                        .map_err(|err| corrupt("runway", err))?,
                    surface: code("runway", &surface, Surface::from_code)?,
                    status: code("runway", &status, RunwayStatus::from_code)?,
                })
            })
            .collect::<Result<Vec<_>, NavdataError>>()?;

        let frequencies = self.frequencies(
            "SELECT khz, kind, name, is_primary FROM frequency \
             WHERE airport_id = ?1 ORDER BY position",
            row.id,
        )?;

        Ok(Airport {
            name: row.name,
            icao: row.icao,
            kind: code("airport", &row.kind, AirportKind::from_code)?,
            position: LatLon::new(row.lat, row.lon).map_err(|err| corrupt("airport", err))?,
            elevation: row
                .elevation_ft
                .map(AltitudeAmsl::from_ft)
                .transpose()
                .map_err(|err| corrupt("airport", err))?,
            runways,
            frequencies,
            ppr: row.ppr,
            private_use: row.private_use,
            origin: origin("airport", &row.source, row.record_id, &row.as_of)?,
        })
    }
}

// ---------------------------------------------------------------------------
// Schreiben
// ---------------------------------------------------------------------------

fn write(connection: &mut Connection, data: &NavData) -> Result<(), NavdataError> {
    let transaction = connection.transaction()?;
    transaction.execute_batch(SCHEMA)?;
    transaction.execute(
        "INSERT INTO meta (key, value) VALUES ('schema_version', ?1)",
        [SCHEMA_VERSION.to_string()],
    )?;

    for airspace in &data.airspaces {
        let vertical = airspace.shape.vertical();
        transaction.execute(
            "INSERT INTO airspace (name, class, kind, lower, upper, lower_minimum, upper_maximum, \
             by_notam, on_request, on_demand, corners, source, record_id, as_of, \
             active_from, active_until) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
            params![
                airspace.name,
                airspace.class.code(),
                airspace.kind.code(),
                limit_text(vertical.lower()),
                limit_text(vertical.upper()),
                airspace.lower_minimum.map(limit_text),
                airspace.upper_maximum.map(limit_text),
                airspace.activation.by_notam,
                airspace.activation.on_request,
                airspace.activation.on_demand,
                corners_blob(airspace.shape.corners()),
                airspace.origin.source.code(),
                airspace.origin.record_id,
                airspace.origin.as_of.to_string(),
                airspace.active_from.map(|time| time.to_string()),
                airspace.active_until.map(|time| time.to_string()),
            ],
        )?;
        let id = transaction.last_insert_rowid();
        for (position, frequency) in (0_i64..).zip(&airspace.frequencies) {
            transaction.execute(
                "INSERT INTO airspace_frequency \
                 (airspace_id, position, khz, kind, name, is_primary) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id,
                    position,
                    frequency.frequency.as_khz(),
                    frequency.kind.code(),
                    frequency.name,
                    frequency.primary,
                ],
            )?;
        }
        let (min_lat, max_lat, min_lon, max_lon) =
            bounding_box(airspace.shape.volume().boundary().vertices());
        transaction.execute(
            "INSERT INTO airspace_index (id, min_lat, max_lat, min_lon, max_lon) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![id, min_lat, max_lat, min_lon, max_lon],
        )?;
    }

    for airport in &data.airports {
        transaction.execute(
            "INSERT INTO airport (name, icao, kind, lat, lon, elevation_ft, ppr, private_use, \
             source, record_id, as_of) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                airport.name,
                airport.icao,
                airport.kind.code(),
                airport.position.lat(),
                airport.position.lon(),
                airport.elevation.map(AltitudeAmsl::as_ft),
                airport.ppr,
                airport.private_use,
                airport.origin.source.code(),
                airport.origin.record_id,
                airport.origin.as_of.to_string(),
            ],
        )?;
        let id = transaction.last_insert_rowid();
        transaction.execute(
            "INSERT INTO airport_index (id, min_lat, max_lat, min_lon, max_lon) \
             VALUES (?1, ?2, ?2, ?3, ?3)",
            params![id, airport.position.lat(), airport.position.lon()],
        )?;
        for (position, runway) in (0_i64..).zip(&airport.runways) {
            transaction.execute(
                "INSERT INTO runway (airport_id, position, designator, true_heading, length_m, \
                 width_m, surface, status) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    id,
                    position,
                    runway.designator,
                    runway.true_heading.map(TrueCourse::as_degrees),
                    runway.length.map(Distance::as_m),
                    runway.width.map(Distance::as_m),
                    runway.surface.code(),
                    runway.status.code(),
                ],
            )?;
        }
        for (position, frequency) in (0_i64..).zip(&airport.frequencies) {
            transaction.execute(
                "INSERT INTO frequency (airport_id, position, khz, kind, name, is_primary) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id,
                    position,
                    frequency.frequency.as_khz(),
                    frequency.kind.code(),
                    frequency.name,
                    frequency.primary,
                ],
            )?;
        }
    }

    for navaid in &data.navaids {
        transaction.execute(
            "INSERT INTO navaid (identifier, name, kind, lat, lon, elevation_ft, khz, channel, \
             source, record_id, as_of) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                navaid.identifier,
                navaid.name,
                navaid.kind.code(),
                navaid.position.lat(),
                navaid.position.lon(),
                navaid.elevation.map(AltitudeAmsl::as_ft),
                navaid.frequency.map(RadioFrequency::as_khz),
                navaid.channel,
                navaid.origin.source.code(),
                navaid.origin.record_id,
                navaid.origin.as_of.to_string(),
            ],
        )?;
    }

    for obstacle in &data.obstacles {
        transaction.execute(
            "INSERT INTO obstacle (name, kind, lat, lon, base_ft, height_ft, source, record_id, \
             as_of) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                obstacle.name,
                obstacle.kind.code(),
                obstacle.position.lat(),
                obstacle.position.lon(),
                obstacle.base_elevation.as_ft(),
                obstacle.height.map(HeightAgl::as_ft),
                obstacle.origin.source.code(),
                obstacle.origin.record_id,
                obstacle.origin.as_of.to_string(),
            ],
        )?;
    }

    for point in &data.reporting_points {
        transaction.execute(
            "INSERT INTO reporting_point (name, compulsory, lat, lon, source, record_id, as_of) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                point.name,
                point.compulsory,
                point.position.lat(),
                point.position.lon(),
                point.origin.source.code(),
                point.origin.record_id,
                point.origin.as_of.to_string(),
            ],
        )?;
        let id = transaction.last_insert_rowid();
        for (position, airport) in (0_i64..).zip(&point.airports) {
            transaction.execute(
                "INSERT INTO reporting_point_airport (point_id, position, airport_record) \
                 VALUES (?1, ?2, ?3)",
                params![id, position, airport],
            )?;
        }
    }

    transaction.commit()?;
    Ok(())
}

/// Rechteck um die Ecken, mit Zugabe. Spannt ein Luftraum mehr als den halben
/// Erdumfang in der Länge, liegt er über der Datumsgrenze; dann gilt die
/// ganze Länge.
fn bounding_box(vertices: &[LatLon]) -> (f64, f64, f64, f64) {
    let mut min_lat = f64::INFINITY;
    let mut max_lat = f64::NEG_INFINITY;
    let mut min_lon = f64::INFINITY;
    let mut max_lon = f64::NEG_INFINITY;
    for vertex in vertices {
        min_lat = min_lat.min(vertex.lat());
        max_lat = max_lat.max(vertex.lat());
        min_lon = min_lon.min(vertex.lon());
        max_lon = max_lon.max(vertex.lon());
    }
    if max_lon - min_lon > 180.0 {
        min_lon = -180.0;
        max_lon = 180.0;
    }
    (
        min_lat - BOX_MARGIN_DEG,
        max_lat + BOX_MARGIN_DEG,
        min_lon - BOX_MARGIN_DEG,
        max_lon + BOX_MARGIN_DEG,
    )
}

/// Höhengrenze als Text: `GND`, `UNL`, `AGL:<ft>`, `AMSL:<ft>`, `FL:<ft>`.
fn limit_text(limit: VerticalLimit) -> String {
    match limit {
        VerticalLimit::Ground => "GND".to_owned(),
        VerticalLimit::Unlimited => "UNL".to_owned(),
        VerticalLimit::Agl(height) => format!("AGL:{}", height.as_ft()),
        VerticalLimit::Amsl(altitude) => format!("AMSL:{}", altitude.as_ft()),
        VerticalLimit::FlightLevel(level) => format!("FL:{}", level.as_pressure_altitude_ft()),
    }
}

fn limit_from_text(text: &str) -> Result<VerticalLimit, NavdataError> {
    let bad = || corrupt("airspace", format!("Höhengrenze „{text}“"));
    match text {
        "GND" => return Ok(VerticalLimit::Ground),
        "UNL" => return Ok(VerticalLimit::Unlimited),
        _ => {}
    }
    let (reference, feet) = text.split_once(':').ok_or_else(bad)?;
    let feet: f64 = feet.parse().map_err(|_| bad())?;
    match reference {
        "AGL" => HeightAgl::from_ft(feet).map(VerticalLimit::Agl),
        "AMSL" => AltitudeAmsl::from_ft(feet).map(VerticalLimit::Amsl),
        "FL" => FlightLevel::from_pressure_altitude_ft(feet).map(VerticalLimit::FlightLevel),
        _ => return Err(bad()),
    }
    .map_err(|_| bad())
}

/// Ecken als Folge von Breite und Länge, je acht Byte, niederwertiges zuerst.
fn corners_blob(corners: &[LatLon]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(corners.len() * 16);
    for corner in corners {
        blob.extend_from_slice(&corner.lat().to_le_bytes());
        blob.extend_from_slice(&corner.lon().to_le_bytes());
    }
    blob
}

fn corners_from_blob(blob: &[u8]) -> Result<Vec<LatLon>, NavdataError> {
    let (pairs, rest) = blob.as_chunks::<16>();
    if !rest.is_empty() {
        return Err(corrupt(
            "airspace",
            "Länge der Ecken ist kein Vielfaches von 16 Byte",
        ));
    }
    pairs
        .iter()
        .map(|pair| {
            let (lat, lon) = pair.split_at(8);
            let number = |bytes: &[u8]| {
                <[u8; 8]>::try_from(bytes)
                    .map(f64::from_le_bytes)
                    .map_err(|_| corrupt("airspace", "Ecke unvollständig"))
            };
            LatLon::new(number(lat)?, number(lon)?).map_err(|err| corrupt("airspace", err))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Lesen
// ---------------------------------------------------------------------------

fn corrupt(table: &'static str, detail: impl ToString) -> NavdataError {
    NavdataError::StoreCorrupt {
        table,
        detail: detail.to_string(),
    }
}

fn code<T>(
    table: &'static str,
    text: &str,
    from_code: fn(&str) -> Option<T>,
) -> Result<T, NavdataError> {
    from_code(text).ok_or_else(|| corrupt(table, format!("unbekanntes Kurzzeichen „{text}“")))
}

fn origin(
    table: &'static str,
    source: &str,
    record_id: String,
    as_of: &str,
) -> Result<Origin, NavdataError> {
    Ok(Origin {
        source: code(table, source, Source::from_code)?,
        record_id,
        as_of: CalendarDate::parse(as_of).map_err(|err| corrupt(table, err))?,
    })
}

struct AirspaceRow {
    name: String,
    class: String,
    kind: String,
    lower: String,
    upper: String,
    lower_minimum: Option<String>,
    upper_maximum: Option<String>,
    by_notam: bool,
    on_request: bool,
    on_demand: bool,
    corners: Vec<u8>,
    source: String,
    record_id: String,
    as_of: String,
    active_from: Option<String>,
    active_until: Option<String>,
}

fn airspace_row(row: &Row<'_>) -> rusqlite::Result<AirspaceRow> {
    Ok(AirspaceRow {
        name: row.get(1)?,
        class: row.get(2)?,
        kind: row.get(3)?,
        lower: row.get(4)?,
        upper: row.get(5)?,
        lower_minimum: row.get(6)?,
        upper_maximum: row.get(7)?,
        by_notam: row.get(8)?,
        on_request: row.get(9)?,
        on_demand: row.get(10)?,
        corners: row.get(11)?,
        source: row.get(12)?,
        record_id: row.get(13)?,
        as_of: row.get(14)?,
        active_from: row.get(15)?,
        active_until: row.get(16)?,
    })
}

impl AirspaceRow {
    fn into_model(self, frequencies: Vec<Frequency>) -> Result<Airspace, NavdataError> {
        let time = |text: Option<&str>| {
            text.map(UtcTime::parse)
                .transpose()
                .map_err(|err| corrupt("airspace", err))
        };
        let vertical =
            VerticalBounds::new(limit_from_text(&self.lower)?, limit_from_text(&self.upper)?)
                .map_err(|err| corrupt("airspace", err))?;
        let shape = AirspaceShape::new(corners_from_blob(&self.corners)?, vertical)
            .map_err(|err| corrupt("airspace", err))?;
        Ok(Airspace {
            name: self.name,
            class: code("airspace", &self.class, AirspaceClass::from_code)?,
            kind: code("airspace", &self.kind, AirspaceKind::from_code)?,
            shape,
            lower_minimum: self
                .lower_minimum
                .as_deref()
                .map(limit_from_text)
                .transpose()?,
            upper_maximum: self
                .upper_maximum
                .as_deref()
                .map(limit_from_text)
                .transpose()?,
            activation: Activation {
                by_notam: self.by_notam,
                on_request: self.on_request,
                on_demand: self.on_demand,
            },
            active_from: time(self.active_from.as_deref())?,
            active_until: time(self.active_until.as_deref())?,
            frequencies,
            origin: origin("airspace", &self.source, self.record_id, &self.as_of)?,
        })
    }
}

struct AirportRow {
    id: i64,
    name: String,
    icao: Option<String>,
    kind: String,
    lat: f64,
    lon: f64,
    elevation_ft: Option<f64>,
    ppr: bool,
    private_use: bool,
    source: String,
    record_id: String,
    as_of: String,
}

fn airport_row(row: &Row<'_>) -> rusqlite::Result<AirportRow> {
    Ok(AirportRow {
        id: row.get(0)?,
        name: row.get(1)?,
        icao: row.get(2)?,
        kind: row.get(3)?,
        lat: row.get(4)?,
        lon: row.get(5)?,
        elevation_ft: row.get(6)?,
        ppr: row.get(7)?,
        private_use: row.get(8)?,
        source: row.get(9)?,
        record_id: row.get(10)?,
        as_of: row.get(11)?,
    })
}

struct NavaidRow {
    identifier: String,
    name: String,
    kind: String,
    lat: f64,
    lon: f64,
    elevation_ft: Option<f64>,
    khz: Option<u32>,
    channel: Option<String>,
    source: String,
    record_id: String,
    as_of: String,
}

fn navaid_row(row: &Row<'_>) -> rusqlite::Result<NavaidRow> {
    Ok(NavaidRow {
        identifier: row.get(0)?,
        name: row.get(1)?,
        kind: row.get(2)?,
        lat: row.get(3)?,
        lon: row.get(4)?,
        elevation_ft: row.get(5)?,
        khz: row.get(6)?,
        channel: row.get(7)?,
        source: row.get(8)?,
        record_id: row.get(9)?,
        as_of: row.get(10)?,
    })
}

impl NavaidRow {
    fn into_model(self) -> Result<Navaid, NavdataError> {
        Ok(Navaid {
            identifier: self.identifier,
            name: self.name,
            kind: code("navaid", &self.kind, NavaidKind::from_code)?,
            position: LatLon::new(self.lat, self.lon).map_err(|err| corrupt("navaid", err))?,
            elevation: self
                .elevation_ft
                .map(AltitudeAmsl::from_ft)
                .transpose()
                .map_err(|err| corrupt("navaid", err))?,
            frequency: self
                .khz
                .map(|khz| RadioFrequency::from_khz(f64::from(khz)))
                .transpose()
                .map_err(|err| corrupt("navaid", err))?,
            channel: self.channel,
            origin: origin("navaid", &self.source, self.record_id, &self.as_of)?,
        })
    }
}

struct ObstacleRow {
    name: Option<String>,
    kind: String,
    lat: f64,
    lon: f64,
    base_ft: f64,
    height_ft: Option<f64>,
    source: String,
    record_id: String,
    as_of: String,
}

fn obstacle_row(row: &Row<'_>) -> rusqlite::Result<ObstacleRow> {
    Ok(ObstacleRow {
        name: row.get(0)?,
        kind: row.get(1)?,
        lat: row.get(2)?,
        lon: row.get(3)?,
        base_ft: row.get(4)?,
        height_ft: row.get(5)?,
        source: row.get(6)?,
        record_id: row.get(7)?,
        as_of: row.get(8)?,
    })
}

impl ObstacleRow {
    fn into_model(self) -> Result<Obstacle, NavdataError> {
        Ok(Obstacle {
            name: self.name,
            kind: code("obstacle", &self.kind, ObstacleKind::from_code)?,
            position: LatLon::new(self.lat, self.lon).map_err(|err| corrupt("obstacle", err))?,
            base_elevation: AltitudeAmsl::from_ft(self.base_ft)
                .map_err(|err| corrupt("obstacle", err))?,
            height: self
                .height_ft
                .map(HeightAgl::from_ft)
                .transpose()
                .map_err(|err| corrupt("obstacle", err))?,
            origin: origin("obstacle", &self.source, self.record_id, &self.as_of)?,
        })
    }
}

struct PointRow {
    id: i64,
    name: String,
    compulsory: bool,
    lat: f64,
    lon: f64,
    source: String,
    record_id: String,
    as_of: String,
}

fn point_row(row: &Row<'_>) -> rusqlite::Result<PointRow> {
    Ok(PointRow {
        id: row.get(0)?,
        name: row.get(1)?,
        compulsory: row.get(2)?,
        lat: row.get(3)?,
        lon: row.get(4)?,
        source: row.get(5)?,
        record_id: row.get(6)?,
        as_of: row.get(7)?,
    })
}

impl PointRow {
    fn into_model(self, airports: Vec<String>) -> Result<ReportingPoint, NavdataError> {
        Ok(ReportingPoint {
            name: self.name,
            compulsory: self.compulsory,
            position: LatLon::new(self.lat, self.lon)
                .map_err(|err| corrupt("reporting_point", err))?,
            airports,
            origin: origin("reporting_point", &self.source, self.record_id, &self.as_of)?,
        })
    }
}
