use serde::{Deserialize, Serialize};

use crate::error::GeodesyError;
use crate::frames::{validate_epoch, CombinedScaleReport2022, LEGAL_NOTICE, NGS_BETA_STATUS};
use crate::projections::{validate_geodetic_deg, GRS80_A, GRS80_E2};
use crate::Spcs2022Zone;

/// Explicit vertical height reference. Never assumes `0.0 m` implicitly.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum HeightReference {
    Ellipsoidal {
        h_meters: f64,
    },
    Orthometric {
        h_ortho_meters: f64,
        geoid_undulation_n_meters: f64,
    },
}

impl HeightReference {
    /// Resolves ellipsoidal height `h = H + N` in meters, rejecting non-finite components.
    pub fn ellipsoidal_height_meters(self) -> Result<f64, GeodesyError> {
        match self {
            Self::Ellipsoidal { h_meters } => {
                if !h_meters.is_finite() {
                    return Err(GeodesyError::InvalidHeightReferenceError(
                        "Ellipsoidal height h_meters must be finite".to_string(),
                    ));
                }
                Ok(h_meters)
            }
            Self::Orthometric {
                h_ortho_meters,
                geoid_undulation_n_meters,
            } => {
                if !h_ortho_meters.is_finite() || !geoid_undulation_n_meters.is_finite() {
                    return Err(GeodesyError::InvalidHeightReferenceError(
                        "Orthometric height and geoid undulation N must be finite".to_string(),
                    ));
                }
                let h = h_ortho_meters + geoid_undulation_n_meters;
                if !h.is_finite() {
                    return Err(GeodesyError::InvalidHeightReferenceError(
                        "Derived ellipsoidal height h = H + N overflowed".to_string(),
                    ));
                }
                Ok(h)
            }
        }
    }
}

/// Computes the GRS80 Gaussian geometric mean radius of curvature `R_G(phi) = a*sqrt(1-e^2)/(1-e^2*sin^2(phi))`.
pub fn gaussian_radius_of_curvature(lat_rad: f64) -> Result<f64, GeodesyError> {
    if !lat_rad.is_finite() {
        return Err(GeodesyError::InvalidCoordinateError(
            "Latitude for Gaussian radius of curvature must be finite".to_string(),
        ));
    }
    let s = lat_rad.sin();
    Ok(GRS80_A * (1.0 - GRS80_E2).sqrt() / (1.0 - GRS80_E2 * s * s))
}

/// Computes the SPCS2022 Grid-to-Ground Combined Scale Factor report at an explicit pivot & height reference.
pub fn compute_combined_scale_2022(
    zone: &Spcs2022Zone,
    pivot_lat_deg: f64,
    pivot_lon_deg: f64,
    epoch: Option<f64>,
    height_ref: HeightReference,
) -> Result<CombinedScaleReport2022, GeodesyError> {
    let valid_epoch = validate_epoch(epoch)?;
    let (pivot_phi, _) = validate_geodetic_deg(pivot_lat_deg, pivot_lon_deg)?;
    let ellipsoid_height_m = height_ref.ellipsoidal_height_meters()?;

    let fwd = zone.kernel.forward(pivot_lat_deg, pivot_lon_deg)?;
    let gaussian_radius_m = gaussian_radius_of_curvature(pivot_phi)?;
    let denom = gaussian_radius_m + ellipsoid_height_m;
    if denom <= 0.0 || !denom.is_finite() {
        return Err(GeodesyError::InvalidHeightReferenceError(
            "Invalid ellipsoidal height relative to Gaussian radius of curvature".to_string(),
        ));
    }

    let elevation_factor = gaussian_radius_m / denom;
    let combined_scale_factor = fwd.point_scale_k * elevation_factor;
    if combined_scale_factor <= 0.0 || !combined_scale_factor.is_finite() {
        return Err(GeodesyError::ProjectionConvergenceError(
            "Combined scale factor is non-positive or non-finite".to_string(),
        ));
    }

    Ok(CombinedScaleReport2022 {
        zone_id: zone.zone_id.clone(),
        trf: zone.trf,
        epoch: valid_epoch,
        pivot_lat_deg,
        pivot_lon_deg,
        ellipsoid_height_m,
        gaussian_radius_m,
        point_scale_k: fwd.point_scale_k,
        elevation_factor,
        combined_scale_factor,
        ground_to_grid_multiplier: combined_scale_factor,
        grid_to_ground_multiplier: 1.0 / combined_scale_factor,
        linear_distortion_ppm: (combined_scale_factor - 1.0) * 1e6,
        nsrs_status: NGS_BETA_STATUS.to_string(),
        parameter_table_version: zone.table_version.clone(),
        legal_notice: LEGAL_NOTICE.to_string(),
    })
}

fn validate_pivot_inputs(
    a: f64,
    b: f64,
    pa: f64,
    pb: f64,
    csf: f64,
) -> Result<(), GeodesyError> {
    if !a.is_finite() || !b.is_finite() || !pa.is_finite() || !pb.is_finite() {
        return Err(GeodesyError::InvalidCoordinateError(
            "Coordinates and pivot coordinates must be finite".to_string(),
        ));
    }
    if !csf.is_finite() || csf <= 0.0 {
        return Err(GeodesyError::InvalidHeightReferenceError(
            "Combined scale factor must be finite and strictly positive".to_string(),
        ));
    }
    Ok(())
}

/// Scales grid `(Northing, Easting)` coordinates into ground coordinates about an explicit grid pivot.
pub fn grid_to_ground_about_pivot(
    grid_n: f64,
    grid_e: f64,
    pivot_grid_n: f64,
    pivot_grid_e: f64,
    csf: f64,
) -> Result<(f64, f64), GeodesyError> {
    validate_pivot_inputs(grid_n, grid_e, pivot_grid_n, pivot_grid_e, csf)?;
    Ok((
        pivot_grid_n + (grid_n - pivot_grid_n) / csf,
        pivot_grid_e + (grid_e - pivot_grid_e) / csf,
    ))
}

/// Exact inverse of [`grid_to_ground_about_pivot`], scaling ground `(Northing, Easting)` back to grid.
pub fn ground_to_grid_about_pivot(
    ground_n: f64,
    ground_e: f64,
    pivot_grid_n: f64,
    pivot_grid_e: f64,
    csf: f64,
) -> Result<(f64, f64), GeodesyError> {
    validate_pivot_inputs(ground_n, ground_e, pivot_grid_n, pivot_grid_e, csf)?;
    Ok((
        pivot_grid_n + (ground_n - pivot_grid_n) * csf,
        pivot_grid_e + (ground_e - pivot_grid_e) * csf,
    ))
}
