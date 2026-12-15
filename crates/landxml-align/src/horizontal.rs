use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::clothoid::{signed_offset_at, wrap_pi, ClothoidSegment, LocalProjection};
use crate::error::AlignmentError;

/// Exact straight tangent segment.
#[derive(Debug, Clone, PartialEq)]
pub struct LineSegment {
    pub start_sta: f64,
    pub length: f64,
    pub start_n: f64,
    pub start_e: f64,
    pub az_rad: f64,
}

impl LineSegment {
    pub fn evaluate(&self, local_s: f64) -> (f64, f64, f64) {
        let s = local_s.clamp(0.0, self.length);
        let (sin_az, cos_az) = self.az_rad.sin_cos();
        (
            self.start_n + s * cos_az,
            self.start_e + s * sin_az,
            wrap_pi(self.az_rad),
        )
    }

    pub fn project(&self, q_n: f64, q_e: f64) -> LocalProjection {
        let (sin_az, cos_az) = self.az_rad.sin_cos();
        let proj = (q_n - self.start_n) * cos_az + (q_e - self.start_e) * sin_az;
        let local_s = proj.clamp(0.0, self.length);
        let (cn, ce, az) = self.evaluate(local_s);
        let (signed_offset, distance) = signed_offset_at(q_n, q_e, cn, ce, az);
        LocalProjection {
            local_s,
            closest_n: cn,
            closest_e: ce,
            azimuth_rad: az,
            signed_offset,
            distance,
        }
    }
}

/// Exact circular curve segment (`rot = cw | ccw`).
#[derive(Debug, Clone, PartialEq)]
pub struct CircularArc {
    pub start_sta: f64,
    pub length: f64,
    pub start_n: f64,
    pub start_e: f64,
    pub start_az_rad: f64,
    pub center_n: f64,
    pub center_e: f64,
    pub radius: f64,
    pub is_cw: bool,
}

impl CircularArc {
    #[inline]
    pub fn signed_curvature(&self) -> f64 {
        if self.is_cw {
            1.0 / self.radius
        } else {
            -1.0 / self.radius
        }
    }

    pub fn evaluate(&self, local_s: f64) -> (f64, f64, f64) {
        let s = local_s.clamp(0.0, self.length);
        let sign = if self.is_cw { 1.0 } else { -1.0 };
        let az = wrap_pi(self.start_az_rad + (sign / self.radius) * s);
        let (sin_az, cos_az) = az.sin_cos();
        let cn = self.center_n - (sign * self.radius) * (-sin_az);
        let ce = self.center_e - (sign * self.radius) * cos_az;
        (cn, ce, az)
    }

    pub fn project(&self, q_n: f64, q_e: f64) -> LocalProjection {
        let dn = q_n - self.center_n;
        let de = q_e - self.center_e;
        let mut candidates = vec![0.0, self.length];

        if dn.hypot(de) > 1e-12 {
            let az_q = if self.is_cw {
                dn.atan2(-de)
            } else {
                (-dn).atan2(de)
            };
            let two_pi = 2.0 * PI;
            let delta_ang = if self.is_cw {
                (az_q - self.start_az_rad).rem_euclid(two_pi)
            } else {
                (self.start_az_rad - az_q).rem_euclid(two_pi)
            };
            let total_ang = self.length / self.radius;
            if delta_ang <= total_ang + 1e-12 {
                candidates.push((delta_ang * self.radius).clamp(0.0, self.length));
            }
        }

        let mut best: Option<LocalProjection> = None;
        for s in candidates {
            let (cn, ce, az) = self.evaluate(s);
            let (signed_offset, distance) = signed_offset_at(q_n, q_e, cn, ce, az);
            if best.is_none_or(|b| distance < b.distance) {
                best = Some(LocalProjection {
                    local_s: s,
                    closest_n: cn,
                    closest_e: ce,
                    azimuth_rad: az,
                    signed_offset,
                    distance,
                });
            }
        }
        best.unwrap()
    }
}

/// Polymorphic horizontal alignment element along `<CoordGeom>`.
#[derive(Debug, Clone, PartialEq)]
pub enum HorizontalElement {
    Line(LineSegment),
    Curve(CircularArc),
    Spiral(ClothoidSegment),
}

impl HorizontalElement {
    pub fn start_sta(&self) -> f64 {
        match self {
            Self::Line(e) => e.start_sta,
            Self::Curve(e) => e.start_sta,
            Self::Spiral(e) => e.start_sta,
        }
    }

    pub fn length(&self) -> f64 {
        match self {
            Self::Line(e) => e.length,
            Self::Curve(e) => e.length,
            Self::Spiral(e) => e.length,
        }
    }

    pub fn end_sta(&self) -> f64 {
        self.start_sta() + self.length()
    }

    pub fn kind_name(&self) -> &'static str {
        match self {
            Self::Line(_) => "Line",
            Self::Curve(_) => "Curve",
            Self::Spiral(_) => "Spiral",
        }
    }

    pub fn evaluate(&self, local_s: f64) -> (f64, f64, f64) {
        match self {
            Self::Line(e) => e.evaluate(local_s),
            Self::Curve(e) => e.evaluate(local_s),
            Self::Spiral(e) => e.evaluate(local_s),
        }
    }

    pub fn project(&self, q_n: f64, q_e: f64) -> LocalProjection {
        match self {
            Self::Line(e) => e.project(q_n, q_e),
            Self::Curve(e) => e.project(q_n, q_e),
            Self::Spiral(e) => e.project(q_n, q_e),
        }
    }
}

/// LandXML `<StaEquation>` record defining a station jump (gap or overlap).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StaEquation {
    pub sta_internal: f64,
    pub sta_back: f64,
    pub sta_ahead: f64,
}

/// Contiguous stationing region induced by sorted `<StaEquation>` breakpoints.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StationRegion {
    pub region_index: usize,
    pub internal_start: f64,
    pub internal_end: f64,
    pub displayed_start: f64,
    pub displayed_end: f64,
}

/// Bidirectional station equation mapper honoring gap and overlap equations.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StationEquationMapper {
    pub sta_start: f64,
    pub sta_end: f64,
    pub equations: Vec<StaEquation>,
    pub regions: Vec<StationRegion>,
}

impl StationEquationMapper {
    pub fn new(
        sta_start: f64,
        sta_end: f64,
        mut equations: Vec<StaEquation>,
    ) -> Result<Self, AlignmentError> {
        if !sta_start.is_finite() || !sta_end.is_finite() || sta_end < sta_start {
            return Err(AlignmentError::InconsistentGeometryError(
                "Alignment staStart and staEnd must be finite with staEnd >= staStart".to_string(),
            ));
        }
        for eq in &equations {
            if !eq.sta_internal.is_finite() || !eq.sta_back.is_finite() || !eq.sta_ahead.is_finite()
            {
                return Err(AlignmentError::NonFiniteInputError(
                    "StaEquation attributes must be finite".to_string(),
                ));
            }
            if eq.sta_internal < sta_start - 1e-9 || eq.sta_internal > sta_end + 1e-9 {
                return Err(AlignmentError::StationOutOfRangeError(format!(
                    "StaEquation staInternal={} lies outside [{sta_start}, {sta_end}]",
                    eq.sta_internal
                )));
            }
        }

        equations.sort_by(|a, b| a.sta_internal.total_cmp(&b.sta_internal));
        for w in equations.windows(2) {
            if (w[1].sta_internal - w[0].sta_internal).abs() < 1e-9 {
                return Err(AlignmentError::InconsistentGeometryError(format!(
                    "Duplicate StaEquation at staInternal={}",
                    w[0].sta_internal
                )));
            }
        }

        let mut regions = Vec::with_capacity(equations.len() + 1);
        let mut cur_int = sta_start;
        let mut cur_disp = sta_start;

        for (idx, eq) in equations.iter().enumerate() {
            let expected_back = cur_disp + (eq.sta_internal - cur_int);
            if (expected_back - eq.sta_back).abs() > 1e-4 {
                return Err(AlignmentError::InconsistentGeometryError(format!(
                    "StaEquation at internal {} has staBack={} but continuous region ends at {expected_back}",
                    eq.sta_internal, eq.sta_back
                )));
            }
            regions.push(StationRegion {
                region_index: idx,
                internal_start: cur_int,
                internal_end: eq.sta_internal,
                displayed_start: cur_disp,
                displayed_end: eq.sta_back,
            });
            cur_int = eq.sta_internal;
            cur_disp = eq.sta_ahead;
        }
        regions.push(StationRegion {
            region_index: equations.len(),
            internal_start: cur_int,
            internal_end: sta_end,
            displayed_start: cur_disp,
            displayed_end: cur_disp + (sta_end - cur_int),
        });

        Ok(Self {
            sta_start,
            sta_end,
            equations,
            regions,
        })
    }

    /// Maps a monotonic internal station to `(region_index, displayed_station)`.
    pub fn internal_to_displayed(&self, internal_sta: f64) -> Result<(usize, f64), AlignmentError> {
        if !internal_sta.is_finite() {
            return Err(AlignmentError::NonFiniteInputError(
                "Internal station must be finite".to_string(),
            ));
        }
        if internal_sta < self.sta_start - 1e-9 || internal_sta > self.sta_end + 1e-9 {
            return Err(AlignmentError::StationOutOfRangeError(format!(
                "Internal station {internal_sta} outside [{}, {}]",
                self.sta_start, self.sta_end
            )));
        }
        let sta = internal_sta.clamp(self.sta_start, self.sta_end);
        // At exact equation boundary (within 1 nm float rounding), select the ahead region.
        for r in self.regions.iter().rev() {
            if sta >= r.internal_start - 1e-9 {
                let disp = r.displayed_start + (sta - r.internal_start).max(0.0);
                return Ok((r.region_index, disp));
            }
        }
        let r0 = &self.regions[0];
        Ok((0, r0.displayed_start + (sta - r0.internal_start)))
    }

    /// Maps an explicit `(region_index, displayed_station)` back to monotonic `internal_station`.
    pub fn displayed_to_internal(
        &self,
        region_index: usize,
        displayed_sta: f64,
    ) -> Result<f64, AlignmentError> {
        if !displayed_sta.is_finite() {
            return Err(AlignmentError::NonFiniteInputError(
                "Displayed station must be finite".to_string(),
            ));
        }
        let region = self.regions.get(region_index).ok_or_else(|| {
            AlignmentError::StationOutOfRangeError(format!(
                "Region index {region_index} out of bounds ({} regions)",
                self.regions.len()
            ))
        })?;

        if displayed_sta < region.displayed_start - 1e-9
            || displayed_sta > region.displayed_end + 1e-9
        {
            // Check whether displayed_sta lies inside an adjacent gap equation.
            for eq in &self.equations {
                if eq.sta_back < eq.sta_ahead
                    && displayed_sta > eq.sta_back + 1e-9
                    && displayed_sta < eq.sta_ahead - 1e-9
                {
                    return Err(AlignmentError::GapStationError(format!(
                        "Displayed station {displayed_sta} lies inside equation gap ({}, {}) at internal {}",
                        eq.sta_back, eq.sta_ahead, eq.sta_internal
                    )));
                }
            }
            return Err(AlignmentError::StationOutOfRangeError(format!(
                "Displayed station {displayed_sta} outside region {region_index} range [{}, {}]",
                region.displayed_start, region.displayed_end
            )));
        }

        let clamped = displayed_sta.clamp(region.displayed_start, region.displayed_end);
        Ok(region.internal_start + (clamped - region.displayed_start))
    }

    /// Resolves all `(region_index, internal_station)` candidates matching a displayed station.
    /// Useful for identifying overlap stations where multiple regions share a displayed value.
    pub fn resolve_displayed_station(
        &self,
        displayed_sta: f64,
    ) -> Result<Vec<(usize, f64)>, AlignmentError> {
        if !displayed_sta.is_finite() {
            return Err(AlignmentError::NonFiniteInputError(
                "Displayed station must be finite".to_string(),
            ));
        }
        let mut hits = Vec::new();
        for r in &self.regions {
            if displayed_sta >= r.displayed_start - 1e-9 && displayed_sta <= r.displayed_end + 1e-9
            {
                let clamped = displayed_sta.clamp(r.displayed_start, r.displayed_end);
                hits.push((
                    r.region_index,
                    r.internal_start + (clamped - r.displayed_start),
                ));
            }
        }
        if !hits.is_empty() {
            return Ok(hits);
        }
        for eq in &self.equations {
            if eq.sta_back < eq.sta_ahead
                && displayed_sta > eq.sta_back + 1e-9
                && displayed_sta < eq.sta_ahead - 1e-9
            {
                return Err(AlignmentError::GapStationError(format!(
                    "Displayed station {displayed_sta} lies inside equation gap ({}, {}) at internal {}",
                    eq.sta_back, eq.sta_ahead, eq.sta_internal
                )));
            }
        }
        Err(AlignmentError::StationOutOfRangeError(format!(
            "Displayed station {displayed_sta} is outside all alignment station regions"
        )))
    }
}
