pub mod hom;
pub mod lcc;
pub mod tm;

use std::f64::consts::PI;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::GeodesyError;

pub use hom::HotineObliqueMercator;
pub use lcc::Lcc1P;
pub use tm::GaussKrugerTm;

/// GRS80 defining semi-major axis in meters (`6378137.0 m`).
pub const GRS80_A: f64 = 6_378_137.0;

/// GRS80 defining inverse flattening (`298.257222101`).
pub const GRS80_INV_F: f64 = 298.257_222_101;

/// GRS80 flattening `f = 1 / 298.257222101`.
pub const GRS80_F: f64 = 1.0 / GRS80_INV_F;

/// GRS80 first eccentricity squared `e^2 = 2f - f^2`.
pub const GRS80_E2: f64 = GRS80_F * (2.0 - GRS80_F);

/// GRS80 third flattening `n = f / (2 - f)`.
pub const GRS80_N: f64 = GRS80_F / (2.0 - GRS80_F);

/// GRS80 first eccentricity `e = sqrt(e^2)`.
#[inline]
pub fn grs80_e() -> f64 {
    GRS80_E2.sqrt()
}

/// Wraps an angle in radians into `(-pi, pi]`.
#[inline]
pub fn wrap_pi(rad: f64) -> f64 {
    let two_pi = 2.0 * PI;
    let mut r = (rad + PI).rem_euclid(two_pi) - PI;
    if r <= -PI {
        r += two_pi;
    }
    r
}

/// GRS80 isometric latitude `psi(phi) = asinh(tan(phi)) - e * atanh(e * sin(phi))`.
#[inline]
pub fn isometric_lat(phi: f64) -> f64 {
    let e = grs80_e();
    let s = phi.sin();
    phi.tan().asinh() - e * (e * s).atanh()
}

/// Inverse GRS80 isometric latitude via Newton-Raphson to `< 1e-15 rad`.
pub fn inv_isometric_lat(psi: f64) -> Result<f64, GeodesyError> {
    if !psi.is_finite() {
        return Err(GeodesyError::ProjectionConvergenceError(
            "Non-finite isometric latitude during inverse projection".to_string(),
        ));
    }
    let e = grs80_e();
    let mut phi = psi.sinh().atan();
    for _ in 0..20 {
        let s = phi.sin();
        let c = phi.cos();
        let f_val = (s / c).asinh() - e * (e * s).atanh() - psi;
        let dphi = -f_val * (1.0 - GRS80_E2 * s * s) * c / (1.0 - GRS80_E2);
        phi += dphi;
        if phi.is_finite() && dphi.abs() < 1e-15 && f_val.abs() < 1e-12 {
            return Ok(phi);
        }
    }
    Err(GeodesyError::ProjectionConvergenceError(
        "Isometric latitude inversion failed to converge within tolerance".to_string(),
    ))
}

/// Validates geodetic input coordinates in degrees and returns `(lat_rad, lon_rad)`.
pub fn validate_geodetic_deg(lat_deg: f64, lon_deg: f64) -> Result<(f64, f64), GeodesyError> {
    if !lat_deg.is_finite() || !lon_deg.is_finite() {
        return Err(GeodesyError::InvalidCoordinateError(
            "Geodetic latitude and longitude must be finite".to_string(),
        ));
    }
    if !(-90.0..=90.0).contains(&lat_deg) {
        return Err(GeodesyError::InvalidCoordinateError(format!(
            "Latitude {lat_deg} deg out of [-90, 90]"
        )));
    }
    if !(-360.0..=360.0).contains(&lon_deg) {
        return Err(GeodesyError::InvalidCoordinateError(format!(
            "Longitude {lon_deg} deg out of [-360, 360]"
        )));
    }
    Ok((lat_deg.to_radians(), lon_deg.to_radians()))
}

/// Validates finite planar coordinates.
pub fn validate_planar(easting: f64, northing: f64) -> Result<(), GeodesyError> {
    if !easting.is_finite() || !northing.is_finite() {
        return Err(GeodesyError::InvalidCoordinateError(
            "Planar easting and northing must be finite".to_string(),
        ));
    }
    Ok(())
}

/// Supported SPCS2022 conformal map projection types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ProjectionType {
    LCC,
    TM,
    HOM,
}

impl fmt::Display for ProjectionType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LCC => write!(f, "LCC"),
            Self::TM => write!(f, "TM"),
            Self::HOM => write!(f, "HOM"),
        }
    }
}

impl FromStr for ProjectionType {
    type Err = GeodesyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_uppercase().as_str() {
            "LCC" | "LCC1P" => Ok(Self::LCC),
            "TM" | "GKTM" => Ok(Self::TM),
            "HOM" | "OM" => Ok(Self::HOM),
            other => Err(GeodesyError::InvalidZoneDefinitionError(format!(
                "Unsupported projection type '{other}'. Expected LCC, TM, or HOM."
            ))),
        }
    }
}

/// Raw metric forward projection output.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectionForward {
    pub easting_m: f64,
    pub northing_m: f64,
    pub point_scale_k: f64,
    pub convergence_rad: f64,
}

/// Raw inverse geodetic output including local scale and convergence.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectionInverse {
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub point_scale_k: f64,
    pub convergence_rad: f64,
}

/// Unified conformal projection dispatch enum.
#[derive(Debug, Clone, PartialEq)]
pub enum ProjectionKernel {
    Lcc(Lcc1P),
    Tm(GaussKrugerTm),
    Hom(HotineObliqueMercator),
}

impl ProjectionKernel {
    pub fn forward(&self, lat_deg: f64, lon_deg: f64) -> Result<ProjectionForward, GeodesyError> {
        match self {
            Self::Lcc(p) => p.forward(lat_deg, lon_deg),
            Self::Tm(p) => p.forward(lat_deg, lon_deg),
            Self::Hom(p) => p.forward(lat_deg, lon_deg),
        }
    }

    pub fn inverse(
        &self,
        easting_m: f64,
        northing_m: f64,
    ) -> Result<ProjectionInverse, GeodesyError> {
        let (lat_deg, lon_deg) = match self {
            Self::Lcc(p) => p.inverse(easting_m, northing_m)?,
            Self::Tm(p) => p.inverse(easting_m, northing_m)?,
            Self::Hom(p) => p.inverse(easting_m, northing_m)?,
        };
        let fwd = self.forward(lat_deg, lon_deg)?;
        Ok(ProjectionInverse {
            lat_deg,
            lon_deg,
            point_scale_k: fwd.point_scale_k,
            convergence_rad: fwd.convergence_rad,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inv_isometric_lat_returns_err_on_non_convergence() {
        assert!(matches!(
            inv_isometric_lat(500.0),
            Err(GeodesyError::ProjectionConvergenceError(_))
        ));
    }
}
