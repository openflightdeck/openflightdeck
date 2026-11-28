//! Vertikalprofil entlang einer Route: Gelände und durchflogene Lufträume
//! mit ihren Grenzen.

use ofd_units::{AltitudeAmsl, Distance, Qnh};

use crate::{
    AirspaceVolume, GeoError, LatLon, ResolvedBounds, VerticalBounds, VerticalDatum, geodesic,
};

/// Größte Zahl an Stützstellen eines Profils.
const MAX_SAMPLES: f64 = 200_000.0;

/// Quelle für Geländehöhen, z.B. ein Höhenmodell.
pub trait TerrainModel {
    /// Geländehöhe an `position`; `None`, wenn dort keine Daten vorliegen.
    fn elevation(&self, position: LatLon) -> Option<AltitudeAmsl>;
}

impl<F> TerrainModel for F
where
    F: Fn(LatLon) -> Option<AltitudeAmsl>,
{
    fn elevation(&self, position: LatLon) -> Option<AltitudeAmsl> {
        self(position)
    }
}

/// Eine Stützstelle des Profils.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileSample {
    /// Strecke ab dem ersten Wegpunkt.
    pub distance: Distance,
    /// Position auf der Route.
    pub position: LatLon,
    /// Geländehöhe, wenn bekannt.
    pub terrain: Option<AltitudeAmsl>,
}

/// Ein Luftraum über einem Abschnitt der Route.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProfileSection {
    /// Stelle des Luftraums in der übergebenen Liste.
    pub airspace: usize,
    /// Beginn des Abschnitts, Strecke ab dem ersten Wegpunkt.
    pub from: Distance,
    /// Ende des Abschnitts, Strecke ab dem ersten Wegpunkt.
    pub to: Distance,
    /// Höhengrenzen wie veröffentlicht.
    pub bounds: VerticalBounds,
}

/// Vertikalprofil einer Route.
#[derive(Debug, Clone, PartialEq)]
pub struct VerticalProfile {
    length: Distance,
    samples: Vec<ProfileSample>,
    sections: Vec<ProfileSection>,
}

impl VerticalProfile {
    /// Länge der Route.
    #[must_use]
    pub fn length(&self) -> Distance {
        self.length
    }

    /// Stützstellen mit Geländehöhe, nach Strecke geordnet. Jeder Wegpunkt ist
    /// eine Stützstelle.
    #[must_use]
    pub fn samples(&self) -> &[ProfileSample] {
        &self.samples
    }

    /// Abschnitte, in denen die Route seitlich innerhalb eines Luftraums
    /// verläuft, geordnet nach Luftraum und Strecke. Ob das Flugzeug den
    /// Luftraum auch in der Höhe trifft, entscheidet die geplante Flughöhe.
    #[must_use]
    pub fn sections(&self) -> &[ProfileSection] {
        &self.sections
    }

    /// Geländehöhe bei `distance`, zwischen den Stützstellen geradlinig
    /// gemittelt. `None` außerhalb der Route oder wenn eine der beiden
    /// benachbarten Stützstellen keine Höhe hat.
    #[must_use]
    pub fn terrain_at(&self, distance: Distance) -> Option<AltitudeAmsl> {
        let after = self.samples.partition_point(|s| s.distance < distance);
        let right = self.samples.get(after)?;
        if right.distance == distance {
            return right.terrain;
        }
        if after == 0 {
            return None;
        }
        let left = self.samples.get(after - 1)?;
        let span = (right.distance - left.distance).as_m();
        let low = left.terrain?;
        let high = right.terrain?;
        if span <= 0.0 {
            return Some(low);
        }
        let fraction = (distance - left.distance).as_m() / span;
        (high - low).scaled(fraction).ok().map(|rise| low + rise)
    }

    /// Grenzen eines Abschnitts bei `distance`, auf AMSL gebracht mit `qnh`
    /// und dem Gelände des Profils an dieser Stelle.
    pub fn resolved_bounds(
        &self,
        section: &ProfileSection,
        distance: Distance,
        qnh: Qnh,
    ) -> Result<ResolvedBounds, GeoError> {
        section.bounds.resolve(&VerticalDatum {
            qnh,
            terrain_elevation: self.terrain_at(distance),
        })
    }
}

/// Erstellt das Vertikalprofil der Route `route` durch die Lufträume
/// `airspaces` über dem Gelände `terrain`, mit einer Stützstelle mindestens
/// alle `step`.
pub fn vertical_profile(
    route: &[LatLon],
    airspaces: &[AirspaceVolume],
    terrain: &dyn TerrainModel,
    step: Distance,
) -> Result<VerticalProfile, GeoError> {
    if route.len() < 2 {
        return Err(GeoError::RouteTooShort);
    }
    let step_m = step.as_m();
    if step_m <= 0.0 {
        return Err(GeoError::InvalidProfileStep);
    }

    let mut samples = Vec::new();
    let mut offset_m = 0.0;
    for pair in route.windows(2) {
        let [from, to] = pair else { continue };
        let line = geodesic::inverse(*from, *to)?;
        let length_m = line.distance.as_m();
        let pieces = (length_m / step_m).ceil().max(1.0);
        if samples.len() as f64 + pieces > MAX_SAMPLES {
            return Err(GeoError::InvalidProfileStep);
        }
        let mut index = 0.0;
        while index < pieces {
            let along_m = length_m * index / pieces;
            let position = if index == 0.0 {
                *from
            } else {
                geodesic::direct(*from, line.initial_course, Distance::from_m(along_m)?)?
            };
            samples.push(ProfileSample {
                distance: Distance::from_m(offset_m + along_m)?,
                position,
                terrain: terrain.elevation(position),
            });
            index += 1.0;
        }
        offset_m += length_m;
    }
    if let Some(last) = route.last() {
        samples.push(ProfileSample {
            distance: Distance::from_m(offset_m)?,
            position: *last,
            terrain: terrain.elevation(*last),
        });
    }

    let mut sections = Vec::new();
    for (airspace, volume) in airspaces.iter().enumerate() {
        for traversal in volume.boundary().traversals(route)? {
            sections.push(ProfileSection {
                airspace,
                from: traversal.entry.distance,
                to: traversal.exit.distance,
                bounds: volume.vertical(),
            });
        }
    }

    Ok(VerticalProfile {
        length: Distance::from_m(offset_m)?,
        samples,
        sections,
    })
}
