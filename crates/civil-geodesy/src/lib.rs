#![forbid(unsafe_code)]
//! # `civil-geodesy` — Deterministic SPCS2022 Geodesy & Grid-to-Ground Primitives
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
//! >
//! > NOAA NGS modernized NSRS (`NATRF2022`, `PATRF2022`, `CATRF2022`, `MATRF2022`) and
//! > `SPCS2022` definitions carry `NGS_BETA_PRE_FINAL` status ahead of FGDC ratification.

pub mod error;
pub mod frames;
pub mod license;
pub mod projections;
pub mod scale;
pub mod units;

use std::str::FromStr;
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};

pub use error::GeodesyError;
pub use frames::{
    validate_epoch, validate_same_frame_and_epoch, CombinedScaleReport2022, GeodeticCoordinate2022,
    ProjectedCoordinate2022, Trf2022, LEGAL_NOTICE, NGS_BETA_STATUS,
};
pub use license::{
    verify_license_with_key, verify_oem_license, verify_oem_license_with_pubkey, OemLicenseClaims,
    SAGE_UMBRELLA_PROD_OEM_PUBKEY,
};
pub use projections::{
    grs80_e, GaussKrugerTm, HotineObliqueMercator, Lcc1P, ProjectionForward, ProjectionInverse,
    ProjectionKernel, ProjectionType, GRS80_A, GRS80_E2, GRS80_F, GRS80_INV_F, GRS80_N,
};
pub use scale::{
    compute_combined_scale_2022, gaussian_radius_of_curvature, grid_to_ground_about_pivot,
    ground_to_grid_about_pivot, HeightReference,
};
pub use units::{
    convert_nad83_2011_length, validate_spcs2022_unit, LinearUnit, INTERNATIONAL_FOOT_METERS,
    US_SURVEY_FOOT_METERS,
};

const BUILTIN_NGS_ZONES_CSV: &str = include_str!("../data/ngs_spcs2022_zones.csv");
static BUILTIN_ZONES_CACHE: OnceLock<Vec<Spcs2022Zone>> = OnceLock::new();

/// Returns the embedded official NOAA NGS SPCS2022 beta zone definitions CSV (953 zones).
pub fn builtin_zones_csv() -> &'static str {
    BUILTIN_NGS_ZONES_CSV
}

/// Returns a cached slice of all 953 built-in official NOAA NGS SPCS2022 zones.
pub fn builtin_zones() -> &'static [Spcs2022Zone] {
    BUILTIN_ZONES_CACHE.get_or_init(|| {
        load_zones_csv(BUILTIN_NGS_ZONES_CSV)
            .expect("embedded NOAA NGS SPCS2022 zone table must always parse cleanly")
    })
}

/// Metadata summary of a parsed SPCS2022 zone definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Spcs2022ZoneInfo {
    pub zone_code: String,
    pub zone_id: String,
    pub zone_name: String,
    pub zone_type: String,
    pub state_prefix: String,
    pub trf: Trf2022,
    pub proj_type: ProjectionType,
    pub lat_0_deg: f64,
    pub lon_0_deg: f64,
    pub k_0: f64,
    pub alpha_c_deg: f64,
    pub false_easting_m: f64,
    pub false_northing_m: f64,
    pub table_version: String,
    pub nsrs_status: String,
}

/// Validated SPCS2022 projection zone bound to an explicit 2022 TRF and projection kernel.
#[derive(Debug, Clone, PartialEq)]
pub struct Spcs2022Zone {
    pub zone_code: String,
    pub zone_id: String,
    pub zone_name: String,
    pub zone_type: String,
    pub state_prefix: String,
    pub trf: Trf2022,
    pub proj_type: ProjectionType,
    pub lat_0_deg: f64,
    pub lon_0_deg: f64,
    pub k_0: f64,
    pub alpha_c_deg: f64,
    pub false_easting_m: f64,
    pub false_northing_m: f64,
    pub table_version: String,
    pub(crate) kernel: ProjectionKernel,
}

fn derive_state_prefix(zone_id: &str) -> String {
    zone_id
        .split('_')
        .next()
        .unwrap_or(zone_id)
        .to_ascii_uppercase()
}

impl Spcs2022Zone {
    /// Looks up a built-in NOAA NGS SPCS2022 zone by `zone_id` (e.g. `"MD"`, `"AK_SE"`),
    /// 6-digit `zone_code` (e.g. `"240001"`), or `<ABBR>_STATEWIDE` alias (e.g. `"MD_STATEWIDE"`).
    pub fn from_id(id: &str) -> Result<Self, GeodesyError> {
        let norm = id.trim().to_ascii_uppercase().replace([' ', '-'], "_");
        if norm.is_empty() {
            return Err(GeodesyError::InvalidZoneDefinitionError(
                "Zone identifier cannot be empty".to_string(),
            ));
        }

        let zones = builtin_zones();
        if let Some(found) = zones
            .iter()
            .find(|z| z.zone_id.eq_ignore_ascii_case(&norm) || z.zone_code == norm)
        {
            return Ok(found.clone());
        }

        for suffix in ["_STATEWIDE", "_SW"] {
            if let Some(prefix) = norm.strip_suffix(suffix) {
                if let Some(found) = zones.iter().find(|z| {
                    z.zone_id.eq_ignore_ascii_case(prefix)
                        && z.zone_type.eq_ignore_ascii_case("Statewide")
                }) {
                    return Ok(found.clone());
                }
            }
        }

        Err(GeodesyError::InvalidZoneDefinitionError(format!(
            "Unknown built-in SPCS2022 zone identifier '{id}'"
        )))
    }

    /// Returns serializable metadata about this SPCS2022 zone.
    pub fn info(&self) -> Spcs2022ZoneInfo {
        Spcs2022ZoneInfo {
            zone_code: self.zone_code.clone(),
            zone_id: self.zone_id.clone(),
            zone_name: self.zone_name.clone(),
            zone_type: self.zone_type.clone(),
            state_prefix: self.state_prefix.clone(),
            trf: self.trf,
            proj_type: self.proj_type,
            lat_0_deg: self.lat_0_deg,
            lon_0_deg: self.lon_0_deg,
            k_0: self.k_0,
            alpha_c_deg: self.alpha_c_deg,
            false_easting_m: self.false_easting_m,
            false_northing_m: self.false_northing_m,
            table_version: self.table_version.clone(),
            nsrs_status: NGS_BETA_STATUS.to_string(),
        }
    }

    /// Projects GRS80 geodetic `(lat_deg, lon_deg)` to SPCS2022 grid coordinates.
    ///
    /// Hard-fails on `LinearUnit::UsSurveyFoot` (`UnsupportedUnitInSPCS2022Error`)
    /// or missing/invalid epoch (`MissingCoordinateEpochError`).
    pub fn project_forward(
        &self,
        lat_deg: f64,
        lon_deg: f64,
        epoch: Option<f64>,
        unit: LinearUnit,
    ) -> Result<ProjectedCoordinate2022, GeodesyError> {
        validate_spcs2022_unit(unit)?;
        let valid_epoch = validate_epoch(epoch)?;
        let fwd = self.kernel.forward(lat_deg, lon_deg)?;
        Ok(ProjectedCoordinate2022 {
            zone_id: self.zone_id.clone(),
            trf: self.trf,
            epoch: valid_epoch,
            unit,
            easting: unit.from_meters(fwd.easting_m),
            northing: unit.from_meters(fwd.northing_m),
            easting_meters: fwd.easting_m,
            northing_meters: fwd.northing_m,
            point_scale_k: fwd.point_scale_k,
            convergence_rad: fwd.convergence_rad,
            convergence_deg: fwd.convergence_rad.to_degrees(),
            nsrs_status: NGS_BETA_STATUS.to_string(),
            parameter_table_version: self.table_version.clone(),
            legal_notice: LEGAL_NOTICE.to_string(),
        })
    }

    /// Projects SPCS2022 grid `(easting, northing)` in the specified explicit `unit` back to GRS80 geodetic coordinates.
    pub fn project_inverse(
        &self,
        easting: f64,
        northing: f64,
        epoch: Option<f64>,
        unit: LinearUnit,
    ) -> Result<GeodeticCoordinate2022, GeodesyError> {
        validate_spcs2022_unit(unit)?;
        let valid_epoch = validate_epoch(epoch)?;
        if !easting.is_finite() || !northing.is_finite() {
            return Err(GeodesyError::InvalidCoordinateError(
                "Planar easting and northing must be finite".to_string(),
            ));
        }
        let inv = self
            .kernel
            .inverse(unit.to_meters(easting), unit.to_meters(northing))?;
        Ok(GeodeticCoordinate2022 {
            zone_id: self.zone_id.clone(),
            trf: self.trf,
            epoch: valid_epoch,
            lat_deg: inv.lat_deg,
            lon_deg: inv.lon_deg,
            point_scale_k: inv.point_scale_k,
            convergence_rad: inv.convergence_rad,
            convergence_deg: inv.convergence_rad.to_degrees(),
            nsrs_status: NGS_BETA_STATUS.to_string(),
            parameter_table_version: self.table_version.clone(),
            legal_notice: LEGAL_NOTICE.to_string(),
        })
    }

    /// Computes grid-to-ground combined scale factor metrics at an explicit pivot and height reference.
    pub fn compute_combined_scale(
        &self,
        pivot_lat_deg: f64,
        pivot_lon_deg: f64,
        epoch: Option<f64>,
        height_ref: HeightReference,
    ) -> Result<CombinedScaleReport2022, GeodesyError> {
        compute_combined_scale_2022(self, pivot_lat_deg, pivot_lon_deg, epoch, height_ref)
    }

    /// Projects a typed [`GeodeticCoordinate2022`] onto this zone, explicitly rejecting
    /// cross-TRF or dynamic-epoch mismatches.
    pub fn project_geodetic_in_frame(
        &self,
        coord: &GeodeticCoordinate2022,
        target_epoch: Option<f64>,
        unit: LinearUnit,
    ) -> Result<ProjectedCoordinate2022, GeodesyError> {
        let valid_target = validate_epoch(target_epoch)?;
        validate_same_frame_and_epoch(coord.trf, coord.epoch, self.trf, valid_target)?;
        self.project_forward(coord.lat_deg, coord.lon_deg, Some(valid_target), unit)
    }

    /// Inverse-projects a typed [`ProjectedCoordinate2022`] in this zone, explicitly rejecting
    /// zone_id, cross-TRF, or dynamic-epoch mismatches.
    pub fn project_inverse_in_frame(
        &self,
        coord: &ProjectedCoordinate2022,
        target_epoch: Option<f64>,
    ) -> Result<GeodeticCoordinate2022, GeodesyError> {
        if coord.zone_id != self.zone_id {
            return Err(GeodesyError::InvalidZoneDefinitionError(format!(
                "Projected coordinate belongs to zone '{}' rather than '{}'",
                coord.zone_id, self.zone_id
            )));
        }
        let valid_target = validate_epoch(target_epoch)?;
        validate_same_frame_and_epoch(coord.trf, coord.epoch, self.trf, valid_target)?;
        self.project_inverse(
            coord.easting,
            coord.northing,
            Some(valid_target),
            coord.unit,
        )
    }

    /// Reprojects a [`ProjectedCoordinate2022`] from `source_zone` into `self` strictly within
    /// the same 2022 TRF and coordinate epoch.
    pub fn reproject_projected(
        &self,
        coord: &ProjectedCoordinate2022,
        source_zone: &Spcs2022Zone,
        target_epoch: Option<f64>,
        target_unit: LinearUnit,
    ) -> Result<ProjectedCoordinate2022, GeodesyError> {
        let geod = source_zone.project_inverse_in_frame(coord, target_epoch)?;
        self.project_geodetic_in_frame(&geod, target_epoch, target_unit)
    }
}

fn split_csv_line(line: &str) -> Result<Vec<String>, GeodesyError> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut in_quotes = false;

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(ch);
            }
        } else if ch == '"' && cur.trim().is_empty() {
            cur.clear();
            in_quotes = true;
        } else if ch == ',' {
            fields.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    if in_quotes {
        return Err(GeodesyError::InvalidZoneDefinitionError(
            "Unterminated quoted CSV field".to_string(),
        ));
    }
    fields.push(cur.trim().to_string());
    Ok(fields)
}

fn parse_f64_field(raw: &str, col_name: &str, line_num: usize) -> Result<f64, GeodesyError> {
    let trimmed = raw.trim();
    let v: f64 = trimmed.parse().map_err(|_| {
        GeodesyError::InvalidZoneDefinitionError(format!(
            "Line {line_num}: invalid float '{trimmed}' for column '{col_name}'"
        ))
    })?;
    if !v.is_finite() {
        return Err(GeodesyError::InvalidZoneDefinitionError(format!(
            "Line {line_num}: non-finite value for column '{col_name}'"
        )));
    }
    Ok(v)
}

/// Parses NOAA NGS SPCS2022 zone definitions from CSV text.
///
/// Accepts both the 13-column full NOAA NGS schema
/// (`zone_code,zone_id,zone_name,zone_type,trf,proj_type,lat_0_deg,lon_0_deg,k_0,alpha_c_deg,false_easting_m,false_northing_m,table_version`)
/// and the 11-column schema (`zone_id,zone_name,trf,...`).
pub fn load_zones_csv(csv_str: &str) -> Result<Vec<Spcs2022Zone>, GeodesyError> {
    let mut lines = csv_str
        .lines()
        .enumerate()
        .filter(|(_, line)| !line.trim().is_empty());
    let (_, header_line) = lines
        .next()
        .ok_or_else(|| GeodesyError::InvalidZoneDefinitionError("Zone CSV is empty".to_string()))?;

    let header_11 = [
        "zone_id",
        "zone_name",
        "trf",
        "proj_type",
        "lat_0_deg",
        "lon_0_deg",
        "k_0",
        "alpha_c_deg",
        "false_easting_m",
        "false_northing_m",
        "table_version",
    ];
    let header_13 = [
        "zone_code",
        "zone_id",
        "zone_name",
        "zone_type",
        "trf",
        "proj_type",
        "lat_0_deg",
        "lon_0_deg",
        "k_0",
        "alpha_c_deg",
        "false_easting_m",
        "false_northing_m",
        "table_version",
    ];
    let header_cols = split_csv_line(header_line)?;
    let header_refs: Vec<&str> = header_cols.iter().map(|s| s.as_str()).collect();
    let is_13_col = if header_refs == header_13 {
        true
    } else if header_refs == header_11 {
        false
    } else {
        return Err(GeodesyError::InvalidZoneDefinitionError(format!(
            "Unexpected CSV header: got {header_refs:?}"
        )));
    };
    let expected_len = if is_13_col { 13 } else { 11 };

    let mut zones = Vec::new();
    for (idx, line) in lines {
        let line_num = idx + 1;
        let cols = split_csv_line(line)?;
        if cols.len() != expected_len {
            return Err(GeodesyError::InvalidZoneDefinitionError(format!(
                "Line {line_num}: expected {expected_len} columns, found {}",
                cols.len()
            )));
        }

        let (zone_code, zone_id, zone_name, zone_type, offset) = if is_13_col {
            (
                cols[0].clone(),
                cols[1].clone(),
                cols[2].clone(),
                cols[3].clone(),
                4usize,
            )
        } else {
            (
                String::new(),
                cols[0].clone(),
                cols[1].clone(),
                "Custom".to_string(),
                2usize,
            )
        };

        if zone_id.is_empty() || zone_name.is_empty() {
            return Err(GeodesyError::InvalidZoneDefinitionError(format!(
                "Line {line_num}: zone_id and zone_name must be non-empty"
            )));
        }
        let trf = Trf2022::from_str(&cols[offset])?;
        let proj_type = ProjectionType::from_str(&cols[offset + 1])?;
        let lat_0_deg = parse_f64_field(&cols[offset + 2], "lat_0_deg", line_num)?;
        let lon_0_deg = parse_f64_field(&cols[offset + 3], "lon_0_deg", line_num)?;
        let k_0 = parse_f64_field(&cols[offset + 4], "k_0", line_num)?;
        let alpha_c_deg = parse_f64_field(&cols[offset + 5], "alpha_c_deg", line_num)?;
        let false_easting_m = parse_f64_field(&cols[offset + 6], "false_easting_m", line_num)?;
        let false_northing_m = parse_f64_field(&cols[offset + 7], "false_northing_m", line_num)?;
        let table_version = cols[offset + 8].clone();
        if table_version.is_empty() {
            return Err(GeodesyError::InvalidZoneDefinitionError(format!(
                "Line {line_num}: table_version must be non-empty"
            )));
        }

        let kernel = match proj_type {
            ProjectionType::LCC => ProjectionKernel::Lcc(Lcc1P::new(
                lat_0_deg,
                lon_0_deg,
                k_0,
                false_easting_m,
                false_northing_m,
            )?),
            ProjectionType::TM => ProjectionKernel::Tm(GaussKrugerTm::new(
                lat_0_deg,
                lon_0_deg,
                k_0,
                false_easting_m,
                false_northing_m,
            )?),
            ProjectionType::HOM => ProjectionKernel::Hom(HotineObliqueMercator::new(
                lat_0_deg,
                lon_0_deg,
                k_0,
                alpha_c_deg,
                false_easting_m,
                false_northing_m,
            )?),
        };

        let state_prefix = derive_state_prefix(&zone_id);
        zones.push(Spcs2022Zone {
            zone_code,
            zone_id,
            zone_name,
            zone_type,
            state_prefix,
            trf,
            proj_type,
            lat_0_deg,
            lon_0_deg,
            k_0,
            alpha_c_deg,
            false_easting_m,
            false_northing_m,
            table_version,
            kernel,
        });
    }

    Ok(zones)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_frame_reproject_succeeds_and_cross_trf_or_epoch_mismatch_rejected() {
        let md = Spcs2022Zone::from_id("MD_STATEWIDE").unwrap(); // NATRF2022
        let va_n = Spcs2022Zone::from_id("VA_N").unwrap(); // NATRF2022
        let hi = Spcs2022Zone::from_id("HI").unwrap(); // PATRF2022

        let pt = md
            .project_forward(39.0, -76.8, Some(2020.0), LinearUnit::Meter)
            .unwrap();

        // Same-TRF, same-epoch reprojection succeeds
        let reprojected = va_n
            .reproject_projected(&pt, &md, Some(2020.0), LinearUnit::InternationalFoot)
            .unwrap();
        assert_eq!(reprojected.trf, Trf2022::NATRF2022);
        assert_eq!(reprojected.epoch, 2020.0);

        // Cross-TRF (NATRF2022 -> PATRF2022) MUST fail
        let cross_trf = hi.reproject_projected(&pt, &md, Some(2020.0), LinearUnit::Meter);
        assert!(matches!(
            cross_trf,
            Err(GeodesyError::InvalidZoneDefinitionError(_))
        ));

        // Dynamic-epoch mismatch (2020.0 -> 2025.0) MUST fail
        let epoch_mismatch = va_n.reproject_projected(&pt, &md, Some(2025.0), LinearUnit::Meter);
        assert!(matches!(
            epoch_mismatch,
            Err(GeodesyError::MissingCoordinateEpochError(_))
        ));
    }
}
