use crate::error::GeodesyError;
use crate::projections::{
    inv_isometric_lat, isometric_lat, validate_geodetic_deg, validate_planar, wrap_pi,
    ProjectionForward, GRS80_A, GRS80_E2,
};

/// Single-Parallel Lambert Conformal Conic projection per NOAA Special Publication NOS NGS 92.
#[derive(Debug, Clone, PartialEq)]
pub struct Lcc1P {
    lam0: f64,
    fe: f64,
    fn_val: f64,
    l: f64,
    r0: f64,
    psi0: f64,
}

impl Lcc1P {
    /// Constructs a validated 1-parallel LCC projection on GRS80.
    pub fn new(
        lat_0_deg: f64,
        lon_0_deg: f64,
        k_0: f64,
        false_easting_m: f64,
        false_northing_m: f64,
    ) -> Result<Self, GeodesyError> {
        let (phi0, lam0) = validate_geodetic_deg(lat_0_deg, lon_0_deg)?;
        if !k_0.is_finite() || k_0 <= 0.0 || !false_easting_m.is_finite() || !false_northing_m.is_finite() {
            return Err(GeodesyError::InvalidZoneDefinitionError(
                "LCC parameters k_0, false_easting_m, false_northing_m must be finite with k_0 > 0".to_string(),
            ));
        }
        let l = phi0.sin();
        if l.abs() < 1e-12 {
            return Err(GeodesyError::InvalidZoneDefinitionError(
                "LCC1P origin latitude cannot be equatorial (0 deg)".to_string(),
            ));
        }
        let m0 = phi0.cos() / (1.0 - GRS80_E2 * l * l).sqrt();
        let r0 = GRS80_A * k_0 * m0 / l;
        let psi0 = isometric_lat(phi0);
        Ok(Self {
            lam0,
            fe: false_easting_m,
            fn_val: false_northing_m,
            l,
            r0,
            psi0,
        })
    }

    /// Forward GRS80 geodetic `(lat_deg, lon_deg)` to metric grid coordinates, point scale `k`, and convergence `gamma`.
    pub fn forward(&self, lat_deg: f64, lon_deg: f64) -> Result<ProjectionForward, GeodesyError> {
        let (phi, lam) = validate_geodetic_deg(lat_deg, lon_deg)?;
        if phi.abs() >= std::f64::consts::FRAC_PI_2 - 1e-10 {
            return Err(GeodesyError::InvalidCoordinateError(
                "LCC1P projection is singular at the poles".to_string(),
            ));
        }
        let dl = wrap_pi(lam - self.lam0);
        let psi = isometric_lat(phi);
        let r = self.r0 * (self.l * (self.psi0 - psi)).exp();
        let gamma = self.l * dl;
        let easting_m = self.fe + r * gamma.sin();
        let northing_m = self.fn_val + self.r0 - r * gamma.cos();

        let s = phi.sin();
        let m = phi.cos() / (1.0 - GRS80_E2 * s * s).sqrt();
        let point_scale_k = self.l * r / (GRS80_A * m);
        Ok(ProjectionForward {
            easting_m,
            northing_m,
            point_scale_k,
            convergence_rad: gamma,
        })
    }

    /// Inverse metric grid `(easting_m, northing_m)` to GRS80 geodetic `(lat_deg, lon_deg)`.
    pub fn inverse(&self, easting_m: f64, northing_m: f64) -> Result<(f64, f64), GeodesyError> {
        validate_planar(easting_m, northing_m)?;
        let de = easting_m - self.fe;
        let dn = self.r0 - (northing_m - self.fn_val);
        let sgn = self.l.signum();
        let r = de.hypot(dn).copysign(self.l);
        if r.abs() < 1e-12 {
            return Err(GeodesyError::ProjectionConvergenceError(
                "LCC1P inverse hit projection pole singularity (R = 0)".to_string(),
            ));
        }
        let gamma = (de * sgn).atan2(dn * sgn);
        let lam = wrap_pi(self.lam0 + gamma / self.l);
        let psi = self.psi0 - (r / self.r0).ln() / self.l;
        let phi = inv_isometric_lat(psi)?;
        Ok((phi.to_degrees(), lam.to_degrees()))
    }
}
