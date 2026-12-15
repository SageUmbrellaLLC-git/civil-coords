#![forbid(unsafe_code)]
//! # `landxml-align` — Deterministic LandXML 1.2 Alignment & Clothoid Solver
//!
//! **Owned by Sage Umbrella LLC.** Dual-licensed under `AGPL-3.0-only` or the
//! Sage Umbrella LLC Commercial OEM License (`$1,800/year` or `$199/month`).
//!
//! > **STATUTORY DISCLAIMER ("AS IS"):**
//! > This software provides mathematical coordinate and geometry primitives **"AS IS"**.
//! > It does **NOT** constitute a licensed Professional Land Surveyor (`PLS`) or
//! > Professional Engineer (`PE`) review, seal, stamp, or legal boundary determination.
//! > Sage Umbrella LLC disclaims all implied warranties of merchantability or fitness
//! > for physical excavation, grading, utility locating, or construction layout, requires
//! > individual binding arbitration (waiving class actions), and caps total direct
//! > liability at trailing 12-month license fees paid.
//!
//! ## Conventions
//! - LandXML coordinate pairs (`<Start>`, `<End>`, `<Center>`, `<PI>`) are `Northing Easting`.
//! - Civil azimuth: `0` = North (`+N`), `pi/2` = East (`+E`), clockwise positive.
//! - Signed offset: **Right of centerline is positive (`+`)**, Left is negative (`-`).

pub mod clothoid;
pub mod error;
pub mod horizontal;
pub mod parser;
pub mod vertical;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use clothoid::{ClothoidSegment, LocalProjection, GL16_NODES, GL16_WEIGHTS};
pub use error::AlignmentError;
pub use horizontal::{
    CircularArc, HorizontalElement, LineSegment, StaEquation, StationEquationMapper, StationRegion,
};
pub use parser::{
    parse_landxml_alignments, parse_landxml_alignments_with_options, parse_landxml_str,
    parse_landxml_str_with_options,
};
pub use vertical::{VerticalProfile, VerticalPviNode};

/// Explicit linear coordinate unit declared inside LandXML `<Units>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LandXmlLinearUnit {
    Meter,
    InternationalFoot,
    UsSurveyFoot,
}

impl LandXmlLinearUnit {
    pub fn meters_per_unit(self) -> f64 {
        match self {
            Self::Meter => 1.0,
            Self::InternationalFoot => 0.3048,
            Self::UsSurveyFoot => 1200.0 / 3937.0,
        }
    }
}

impl fmt::Display for LandXmlLinearUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Meter => write!(f, "Meter"),
            Self::InternationalFoot => write!(f, "InternationalFoot"),
            Self::UsSurveyFoot => write!(f, "UsSurveyFoot"),
        }
    }
}

/// Configurable parser options for real-world CAD LandXML tolerance tuning.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LandXmlParseOptions {
    /// Maximum allowable $C^0$ gap between consecutive `<CoordGeom>` elements in meters (default `0.001 m`).
    pub continuity_tolerance_meters: f64,
}

impl Default for LandXmlParseOptions {
    fn default() -> Self {
        Self {
            continuity_tolerance_meters: 0.001,
        }
    }
}

/// Forward station-offset evaluation output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlignmentPoint {
    pub internal_station: f64,
    pub region_index: usize,
    pub displayed_station: f64,
    pub signed_offset: f64,
    pub northing: f64,
    pub easting: f64,
    pub azimuth_rad: f64,
    pub linear_unit: LandXmlLinearUnit,
    pub profile_name: Option<String>,
    pub design_elevation: Option<f64>,
    pub instantaneous_grade: Option<f64>,
    pub legal_notice: String,
}

/// Inverse `(Northing, Easting)` closest-point alignment projection output.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StationOffsetResult {
    pub internal_station: f64,
    pub region_index: usize,
    pub displayed_station: f64,
    pub signed_offset: f64,
    pub closest_northing: f64,
    pub closest_easting: f64,
    pub azimuth_rad: f64,
    pub element_kind: String,
    pub linear_unit: LandXmlLinearUnit,
    pub profile_name: Option<String>,
    pub design_elevation: Option<f64>,
    pub instantaneous_grade: Option<f64>,
    pub legal_notice: String,
}

/// Summary descriptor for an individual horizontal element (useful for playground plotting).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ElementSummary {
    pub index: usize,
    pub kind: String,
    pub start_sta: f64,
    pub end_sta: f64,
    pub length: f64,
}

/// High-level summary of a loaded LandXML 1.2 alignment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlignmentSummary {
    pub name: String,
    pub linear_unit: LandXmlLinearUnit,
    pub sta_start: f64,
    pub sta_end: f64,
    pub length: f64,
    pub has_vertical_profile: bool,
    pub active_profile_name: Option<String>,
    pub profile_names: Vec<String>,
    pub elements: Vec<ElementSummary>,
    pub regions: Vec<StationRegion>,
}

/// Sampled centerline + vertical point for visualization.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SamplePoint {
    pub internal_station: f64,
    pub displayed_station: f64,
    pub northing: f64,
    pub easting: f64,
    pub design_elevation: Option<f64>,
}

const ALIGN_LEGAL_NOTICE: &str = "Owned by Sage Umbrella LLC. Provided 'AS IS' for mathematical alignment geometry only; does NOT constitute a licensed PLS/PE review, seal, stamp, or construction staking approval.";

/// Complete parsed LandXML 1.2 horizontal + station-equation + multi-profile corridor alignment.
#[derive(Debug, Clone, PartialEq)]
pub struct LandXmlAlignment {
    pub name: String,
    pub linear_unit: LandXmlLinearUnit,
    pub sta_start: f64,
    pub length: f64,
    pub elements: Vec<HorizontalElement>,
    pub sta_mapper: StationEquationMapper,
    pub profiles: Vec<VerticalProfile>,
    pub active_profile: Option<usize>,
    pub vertical: Option<VerticalProfile>,
}

impl LandXmlAlignment {
    /// Parses a LandXML 1.2 document string with streaming `quick-xml` and strict $C^0$/$C^1$ checks.
    pub fn from_xml_str(xml: &str) -> Result<Self, AlignmentError> {
        parse_landxml_str(xml)
    }

    /// Parses a LandXML 1.2 document string with custom continuity tolerance options.
    pub fn from_xml_str_with_options(
        xml: &str,
        options: LandXmlParseOptions,
    ) -> Result<Self, AlignmentError> {
        parse_landxml_str_with_options(xml, options)
    }

    /// Parses all `<Alignment>` blocks in a multi-alignment LandXML 1.2 document.
    pub fn all_from_xml_str(xml: &str) -> Result<Vec<Self>, AlignmentError> {
        parse_landxml_alignments(xml)
    }

    /// Parses all `<Alignment>` blocks in a multi-alignment LandXML 1.2 document with options.
    pub fn all_from_xml_str_with_options(
        xml: &str,
        options: LandXmlParseOptions,
    ) -> Result<Vec<Self>, AlignmentError> {
        parse_landxml_alignments_with_options(xml, options)
    }

    pub fn sta_end(&self) -> f64 {
        self.sta_start + self.length
    }

    /// Returns all parsed `<ProfAlign>` profile names in document order.
    pub fn profile_names(&self) -> Vec<&str> {
        self.profiles.iter().map(|p| p.name.as_str()).collect()
    }

    /// Returns a cloned alignment handle pinned to the named vertical profile.
    pub fn with_profile(&self, profile_name: &str) -> Result<Self, AlignmentError> {
        let idx = self
            .profiles
            .iter()
            .position(|p| p.name == profile_name)
            .ok_or_else(|| {
                AlignmentError::ProfileNotFoundError(format!(
                    "Vertical profile '{profile_name}' not found; available: {:?}",
                    self.profile_names()
                ))
            })?;
        let mut cloned = self.clone();
        cloned.active_profile = Some(idx);
        cloned.vertical = Some(self.profiles[idx].clone());
        Ok(cloned)
    }

    /// Enforces that an alignment authored in `USSurveyFoot` cannot be silently mixed with `SPCS2022`.
    pub fn ensure_spcs2022_compatible(&self) -> Result<(), AlignmentError> {
        if self.linear_unit == LandXmlLinearUnit::UsSurveyFoot {
            return Err(AlignmentError::UnsupportedUnitInSPCS2022Error(
                "LandXML alignment authored in USSurveyFoot cannot be projected directly onto SPCS2022 without an explicit legacy NAD 83(2011) transformation step."
                    .to_string(),
            ));
        }
        Ok(())
    }

    fn resolve_profile(
        &self,
        profile_name: Option<&str>,
    ) -> Result<Option<&VerticalProfile>, AlignmentError> {
        if let Some(name) = profile_name {
            let p = self
                .profiles
                .iter()
                .find(|p| p.name == name)
                .ok_or_else(|| {
                    AlignmentError::ProfileNotFoundError(format!(
                        "Vertical profile '{name}' not found; available: {:?}",
                        self.profile_names()
                    ))
                })?;
            return Ok(Some(p));
        }
        Ok(self
            .active_profile
            .and_then(|idx| self.profiles.get(idx))
            .or(self.vertical.as_ref()))
    }

    /// Evaluates horizontal `(northing, easting, azimuth)` and vertical `(elevation, grade)` at `(internal_sta, offset)`.
    pub fn station_offset_to_ne(
        &self,
        internal_sta: f64,
        offset: f64,
    ) -> Result<AlignmentPoint, AlignmentError> {
        self.eval_station_offset(internal_sta, offset, None)
    }

    /// Evaluates horizontal and vertical coordinates using an explicit named `<ProfAlign>` profile.
    pub fn station_offset_to_ne_on_profile(
        &self,
        internal_sta: f64,
        offset: f64,
        profile_name: &str,
    ) -> Result<AlignmentPoint, AlignmentError> {
        self.eval_station_offset(internal_sta, offset, Some(profile_name))
    }

    fn eval_station_offset(
        &self,
        internal_sta: f64,
        offset: f64,
        profile_name: Option<&str>,
    ) -> Result<AlignmentPoint, AlignmentError> {
        if !internal_sta.is_finite() || !offset.is_finite() {
            return Err(AlignmentError::NonFiniteInputError(
                "Station and offset must be finite".to_string(),
            ));
        }
        let sta_end = self.sta_end();
        if internal_sta < self.sta_start - 1e-9 || internal_sta > sta_end + 1e-9 {
            return Err(AlignmentError::StationOutOfRangeError(format!(
                "Internal station {internal_sta} outside [{}, {sta_end}]",
                self.sta_start
            )));
        }
        let sta = internal_sta.clamp(self.sta_start, sta_end);

        let elem = self
            .elements
            .iter()
            .find(|e| sta >= e.start_sta() - 1e-11 && sta <= e.end_sta() + 1e-11)
            .unwrap_or_else(|| self.elements.last().unwrap());

        let local_s = (sta - elem.start_sta()).clamp(0.0, elem.length());
        let (cn, ce, az) = elem.evaluate(local_s);
        let (sin_az, cos_az) = az.sin_cos();
        // Right of centerline is positive (+): R(az) = (-sin(az), cos(az))
        let northing = cn + offset * (-sin_az);
        let easting = ce + offset * cos_az;

        let (region_index, displayed_station) = self.sta_mapper.internal_to_displayed(sta)?;
        let selected_profile = self.resolve_profile(profile_name)?;
        let (resolved_profile_name, design_elevation, instantaneous_grade) = match selected_profile
        {
            Some(v) if sta >= v.start_sta - 1e-9 && sta <= v.end_sta + 1e-9 => {
                let (z, g) = v.evaluate(sta)?;
                (Some(v.name.clone()), Some(z), Some(g))
            }
            Some(v) => (Some(v.name.clone()), None, None),
            None => (None, None, None),
        };

        Ok(AlignmentPoint {
            internal_station: sta,
            region_index,
            displayed_station,
            signed_offset: offset,
            northing,
            easting,
            azimuth_rad: az,
            linear_unit: self.linear_unit,
            profile_name: resolved_profile_name,
            design_elevation,
            instantaneous_grade,
            legal_notice: ALIGN_LEGAL_NOTICE.to_string(),
        })
    }

    /// Computes closest point on the corridor alignment for `(northing, easting)`.
    pub fn ne_to_station_offset(
        &self,
        northing: f64,
        easting: f64,
    ) -> Result<StationOffsetResult, AlignmentError> {
        self.eval_ne_to_station_offset(northing, easting, None)
    }

    /// Computes closest point on the corridor alignment using an explicit named `<ProfAlign>` profile.
    pub fn ne_to_station_offset_on_profile(
        &self,
        northing: f64,
        easting: f64,
        profile_name: &str,
    ) -> Result<StationOffsetResult, AlignmentError> {
        self.eval_ne_to_station_offset(northing, easting, Some(profile_name))
    }

    fn eval_ne_to_station_offset(
        &self,
        northing: f64,
        easting: f64,
        profile_name: Option<&str>,
    ) -> Result<StationOffsetResult, AlignmentError> {
        if !northing.is_finite() || !easting.is_finite() {
            return Err(AlignmentError::NonFiniteInputError(
                "Query northing and easting must be finite".to_string(),
            ));
        }

        let mut best: Option<(f64, &'static str, clothoid::LocalProjection)> = None;
        for elem in &self.elements {
            let proj = elem.project(northing, easting);
            if best.as_ref().is_none_or(|b| proj.distance < b.2.distance) {
                let sta = (elem.start_sta() + proj.local_s).clamp(self.sta_start, self.sta_end());
                best = Some((sta, elem.kind_name(), proj));
            }
        }

        let (internal_station, element_kind, proj) = best.ok_or_else(|| {
            AlignmentError::EmptyAlignmentError("Alignment contains no elements".to_string())
        })?;
        let (region_index, displayed_station) =
            self.sta_mapper.internal_to_displayed(internal_station)?;
        let selected_profile = self.resolve_profile(profile_name)?;
        let (resolved_profile_name, design_elevation, instantaneous_grade) = match selected_profile
        {
            Some(v)
                if internal_station >= v.start_sta - 1e-9
                    && internal_station <= v.end_sta + 1e-9 =>
            {
                let (z, g) = v.evaluate(internal_station)?;
                (Some(v.name.clone()), Some(z), Some(g))
            }
            Some(v) => (Some(v.name.clone()), None, None),
            None => (None, None, None),
        };

        Ok(StationOffsetResult {
            internal_station,
            region_index,
            displayed_station,
            signed_offset: proj.signed_offset,
            closest_northing: proj.closest_n,
            closest_easting: proj.closest_e,
            azimuth_rad: proj.azimuth_rad,
            element_kind: element_kind.to_string(),
            linear_unit: self.linear_unit,
            profile_name: resolved_profile_name,
            design_elevation,
            instantaneous_grade,
            legal_notice: ALIGN_LEGAL_NOTICE.to_string(),
        })
    }

    pub fn summary(&self) -> AlignmentSummary {
        AlignmentSummary {
            name: self.name.clone(),
            linear_unit: self.linear_unit,
            sta_start: self.sta_start,
            sta_end: self.sta_end(),
            length: self.length,
            has_vertical_profile: !self.profiles.is_empty(),
            active_profile_name: self
                .active_profile
                .and_then(|idx| self.profiles.get(idx))
                .map(|p| p.name.clone()),
            profile_names: self.profiles.iter().map(|p| p.name.clone()).collect(),
            elements: self
                .elements
                .iter()
                .enumerate()
                .map(|(index, e)| ElementSummary {
                    index,
                    kind: e.kind_name().to_string(),
                    start_sta: e.start_sta(),
                    end_sta: e.end_sta(),
                    length: e.length(),
                })
                .collect(),
            regions: self.sta_mapper.regions.clone(),
        }
    }

    pub fn sample_corridor(&self, step_m: f64) -> Result<Vec<SamplePoint>, AlignmentError> {
        if !step_m.is_finite() || step_m <= 0.0 {
            return Err(AlignmentError::NonFiniteInputError(
                "Sample step_m must be finite and positive".to_string(),
            ));
        }
        let n_steps = ((self.length / step_m).ceil() as usize).clamp(2, 5000);
        let mut pts = Vec::with_capacity(n_steps + 1);
        for i in 0..=n_steps {
            let sta = self.sta_start + self.length * (i as f64) / (n_steps as f64);
            let pt = self.station_offset_to_ne(sta, 0.0)?;
            pts.push(SamplePoint {
                internal_station: pt.internal_station,
                displayed_station: pt.displayed_station,
                northing: pt.northing,
                easting: pt.easting,
                design_elevation: pt.design_elevation,
            });
        }
        Ok(pts)
    }
}
