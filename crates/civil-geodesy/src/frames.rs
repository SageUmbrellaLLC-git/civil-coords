use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::GeodesyError;
use crate::units::LinearUnit;

/// Mandatory NOAA NGS NSRS status flag for all 2022-frame outputs.
pub const NGS_BETA_STATUS: &str = "NGS_BETA_PRE_FINAL";

/// Mandatory ownership, pre-final NSRS, and non-PLS/PE statutory notice.
pub const LEGAL_NOTICE: &str = "Owned by Sage Umbrella LLC. Provided 'AS IS' for mathematical coordinate primitives only; does NOT constitute a licensed PLS or PE review, seal, stamp, or legal boundary determination. Disclaims implied warranties for excavation, grading, utility locating, or construction layout; subject to binding individual arbitration and liability capped at trailing 12-month fees paid. NOAA NGS 2022 NSRS parameters are NGS_BETA_PRE_FINAL ahead of expected 2027 FGDC ratification.";

/// Explicit 2022 Terrestrial Reference Frame realizations (no default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Trf2022 {
    NATRF2022,
    PATRF2022,
    CATRF2022,
    MATRF2022,
}

impl fmt::Display for Trf2022 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NATRF2022 => write!(f, "NATRF2022"),
            Self::PATRF2022 => write!(f, "PATRF2022"),
            Self::CATRF2022 => write!(f, "CATRF2022"),
            Self::MATRF2022 => write!(f, "MATRF2022"),
        }
    }
}

impl FromStr for Trf2022 {
    type Err = GeodesyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "NATRF2022" => Ok(Self::NATRF2022),
            "PATRF2022" => Ok(Self::PATRF2022),
            "CATRF2022" => Ok(Self::CATRF2022),
            "MATRF2022" => Ok(Self::MATRF2022),
            other => Err(GeodesyError::InvalidZoneDefinitionError(format!(
                "Unrecognized 2022 Terrestrial Reference Frame '{other}'."
            ))),
        }
    }
}

/// Validates an explicit decimal-year coordinate epoch on dynamic 2022 frames.
pub fn validate_epoch(epoch: Option<f64>) -> Result<f64, GeodesyError> {
    let e = epoch.ok_or_else(|| {
        GeodesyError::MissingCoordinateEpochError(
            "Explicit coordinate epoch (e.g. 2020.00) is required on dynamic 2022 Terrestrial Reference Frames.".to_string(),
        )
    })?;
    if !e.is_finite() || !(1900.0..=2200.0).contains(&e) {
        return Err(GeodesyError::MissingCoordinateEpochError(format!(
            "Coordinate epoch '{e}' must be finite and within [1900.0, 2200.0]."
        )));
    }
    Ok(e)
}

/// Validates that source and target 2022 TRFs and dynamic coordinate epochs match exactly.
///
/// Cross-TRF transforms and cross-epoch transforms on dynamic 2022 frames require explicit
/// time-dependent Helmert parameters / NGS IFVM velocity grids and MUST NOT run silently.
pub fn validate_same_frame_and_epoch(
    source_trf: Trf2022,
    source_epoch: f64,
    target_trf: Trf2022,
    target_epoch: f64,
) -> Result<f64, GeodesyError> {
    let valid_src = validate_epoch(Some(source_epoch))?;
    let valid_dst = validate_epoch(Some(target_epoch))?;
    if source_trf != target_trf {
        return Err(GeodesyError::InvalidZoneDefinitionError(format!(
            "Cross-TRF transformation from {source_trf} to {target_trf} is rejected without an explicit time-dependent Helmert transformation."
        )));
    }
    if (valid_src - valid_dst).abs() > 1e-9 {
        return Err(GeodesyError::MissingCoordinateEpochError(format!(
            "Dynamic coordinate epoch mismatch ({valid_src} vs {valid_dst}) on {source_trf} is rejected without an explicit NGS IFVM velocity model."
        )));
    }
    Ok(valid_src)
}

/// Projected 2022 SPCS coordinate output with mandatory NOAA beta metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProjectedCoordinate2022 {
    pub zone_id: String,
    pub trf: Trf2022,
    pub epoch: f64,
    pub unit: LinearUnit,
    pub easting: f64,
    pub northing: f64,
    pub easting_meters: f64,
    pub northing_meters: f64,
    pub point_scale_k: f64,
    pub convergence_rad: f64,
    pub convergence_deg: f64,
    pub nsrs_status: String,
    pub parameter_table_version: String,
    pub legal_notice: String,
}

/// Geodetic 2022 coordinate output with mandatory NOAA beta metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeodeticCoordinate2022 {
    pub zone_id: String,
    pub trf: Trf2022,
    pub epoch: f64,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub point_scale_k: f64,
    pub convergence_rad: f64,
    pub convergence_deg: f64,
    pub nsrs_status: String,
    pub parameter_table_version: String,
    pub legal_notice: String,
}

/// Grid-to-ground combined scale report with mandatory NOAA beta metadata.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CombinedScaleReport2022 {
    pub zone_id: String,
    pub trf: Trf2022,
    pub epoch: f64,
    pub pivot_lat_deg: f64,
    pub pivot_lon_deg: f64,
    pub ellipsoid_height_m: f64,
    pub gaussian_radius_m: f64,
    pub point_scale_k: f64,
    pub elevation_factor: f64,
    pub combined_scale_factor: f64,
    pub ground_to_grid_multiplier: f64,
    pub grid_to_ground_multiplier: f64,
    pub linear_distortion_ppm: f64,
    pub nsrs_status: String,
    pub parameter_table_version: String,
    pub legal_notice: String,
}
