use crate::error::GeodesyError;
use crate::projections::{
    inv_isometric_lat, isometric_lat, validate_geodetic_deg, validate_planar, wrap_pi,
    ProjectionForward, GRS80_A, GRS80_E2,
};

/// Hotine Oblique Mercator projection (Center / Skew Azimuth Variant B, NOS NGS 92 / EPSG:9815).
#[derive(Debug, Clone, PartialEq)]
pub struct HotineObliqueMercator {
    alphac: f64,
    fe: f64,
    fn_val: f64,
    b: f64,
    a_hom: f64,
    e_hom: f64,
    gamma0: f64,
    lam0: f64,
    u_c: f64,
}

impl HotineObliqueMercator {
    /// Constructs a validated Center + Skew Azimuth Hotine Oblique Mercator projection on GRS80.
    pub fn new(
        lat_c_deg: f64,
        lon_c_deg: f64,
        k_c: f64,
        alpha_c_deg: f64,
        false_easting_m: f64,
        false_northing_m: f64,
    ) -> Result<Self, GeodesyError> {
        let (phic, lamc) = validate_geodetic_deg(lat_c_deg, lon_c_deg)?;
        if !k_c.is_finite()
            || k_c <= 0.0
            || !alpha_c_deg.is_finite()
            || !false_easting_m.is_finite()
            || !false_northing_m.is_finite()
        {
            return Err(GeodesyError::InvalidZoneDefinitionError(
                "HOM parameters k_c, alpha_c_deg, false_easting_m, false_northing_m must be finite with k_c > 0"
                    .to_string(),
            ));
        }
        let alphac = alpha_c_deg.to_radians();
        let cos_c = phic.cos();
        let sin_c = phic.sin();
        if cos_c.abs() < 1e-10 {
            return Err(GeodesyError::InvalidZoneDefinitionError(
                "HOM center latitude cannot be at the poles".to_string(),
            ));
        }

        let b = (1.0 + (GRS80_E2 * cos_c.powi(4)) / (1.0 - GRS80_E2)).sqrt();
        let a_hom = GRS80_A * b * k_c * (1.0 - GRS80_E2).sqrt() / (1.0 - GRS80_E2 * sin_c * sin_c);
        let t0 = (-isometric_lat(phic)).exp();
        let d_val = b * (1.0 - GRS80_E2).sqrt() / (cos_c * (1.0 - GRS80_E2 * sin_c * sin_c).sqrt());
        let d_sq = (d_val * d_val - 1.0).max(0.0);
        let sgn_phi = if phic >= 0.0 { 1.0 } else { -1.0 };
        let f_val = d_val + d_sq.sqrt() * sgn_phi;
        let e_hom = f_val * t0.powf(b);
        let g_val = 0.5 * (f_val - 1.0 / f_val);
        let sin_gamma0 = alphac.sin() / d_val;
        if !sin_gamma0.is_finite() || sin_gamma0.abs() > 1.0 + 1e-12 {
            return Err(GeodesyError::InvalidZoneDefinitionError(format!(
                "HOM skew azimuth alpha_c={alpha_c_deg} deg yields out-of-domain |sin(alpha_c)/D| = {}",
                sin_gamma0.abs()
            )));
        }
        let gamma0 = sin_gamma0.clamp(-1.0, 1.0).asin();
        if gamma0.cos().abs() < 1e-12 {
            return Err(GeodesyError::InvalidZoneDefinitionError(format!(
                "HOM skew azimuth alpha_c={alpha_c_deg} deg at lat_c={lat_c_deg} deg yields singular |sin(alpha_c)/D| = 1.0"
            )));
        }
        let sin_dl = g_val * gamma0.tan();
        if !sin_dl.is_finite() || sin_dl.abs() > 1.0 + 1e-12 {
            return Err(GeodesyError::InvalidZoneDefinitionError(format!(
                "HOM center parameters (lat_c={lat_c_deg}, alpha_c={alpha_c_deg}) yield out-of-domain |g * tan(gamma0)| = {}",
                sin_dl.abs()
            )));
        }
        let lam0 = wrap_pi(lamc - sin_dl.clamp(-1.0, 1.0).asin() / b);

        // Compute u_c consistently by evaluating u at center (phic, lamc)
        let q_c = e_hom / t0.powf(b);
        let s_c = 0.5 * (q_c - 1.0 / q_c);
        let dl_b_c = b * wrap_pi(lamc - lam0);
        let u_c =
            (a_hom / b) * (s_c * gamma0.cos() + dl_b_c.sin() * gamma0.sin()).atan2(dl_b_c.cos());

        Ok(Self {
            alphac,
            fe: false_easting_m,
            fn_val: false_northing_m,
            b,
            a_hom,
            e_hom,
            gamma0,
            lam0,
            u_c,
        })
    }

    /// Forward GRS80 geodetic `(lat_deg, lon_deg)` to rectified grid coordinates, point scale `k`, and convergence `gamma`.
    pub fn forward(&self, lat_deg: f64, lon_deg: f64) -> Result<ProjectionForward, GeodesyError> {
        let (phi, lam) = validate_geodetic_deg(lat_deg, lon_deg)?;
        if phi.abs() >= std::f64::consts::FRAC_PI_2 - 1e-10 {
            return Err(GeodesyError::InvalidCoordinateError(
                "HOM projection is singular at the poles".to_string(),
            ));
        }

        let t = (-isometric_lat(phi)).exp();
        let q = self.e_hom / t.powf(self.b);
        let s_hom = 0.5 * (q - 1.0 / q);
        let t_hom = 0.5 * (q + 1.0 / q);
        let dl_b = self.b * wrap_pi(lam - self.lam0);
        let v_hom = dl_b.sin();
        let c_hom = dl_b.cos();

        let (sin_g0, cos_g0) = self.gamma0.sin_cos();
        let u_ratio = (-v_hom * cos_g0 + s_hom * sin_g0) / t_hom;
        if u_ratio.abs() >= 1.0 - 1e-15 {
            return Err(GeodesyError::ProjectionConvergenceError(
                "HOM coordinate hit aposphere boundary singularity".to_string(),
            ));
        }

        let v = -(self.a_hom / self.b) * u_ratio.atanh();
        let u = (self.a_hom / self.b) * (s_hom * cos_g0 + v_hom * sin_g0).atan2(c_hom);

        let (sin_ac, cos_ac) = self.alphac.sin_cos();
        let easting_m = self.fe + v * cos_ac + (u - self.u_c) * sin_ac;
        let northing_m = self.fn_val + (u - self.u_c) * cos_ac - v * sin_ac;

        let sin_phi = phi.sin();
        let cos_phi = phi.cos();
        let point_scale_k = self.a_hom * (1.0 - GRS80_E2 * sin_phi * sin_phi).sqrt()
            / (GRS80_A * cos_phi * t_hom * (1.0 - u_ratio * u_ratio).sqrt());
        let gamma =
            wrap_pi((sin_g0 + s_hom * v_hom * cos_g0).atan2(t_hom * c_hom * cos_g0) - self.alphac);

        Ok(ProjectionForward {
            easting_m,
            northing_m,
            point_scale_k,
            convergence_rad: gamma,
        })
    }

    /// Inverse rectified metric grid `(easting_m, northing_m)` to GRS80 geodetic `(lat_deg, lon_deg)`.
    pub fn inverse(&self, easting_m: f64, northing_m: f64) -> Result<(f64, f64), GeodesyError> {
        validate_planar(easting_m, northing_m)?;
        let de = easting_m - self.fe;
        let dn = northing_m - self.fn_val;
        let (sin_ac, cos_ac) = self.alphac.sin_cos();

        let v = de * cos_ac - dn * sin_ac;
        let u = self.u_c + dn * cos_ac + de * sin_ac;

        let bv_a = self.b * v / self.a_hom;
        let bu_a = self.b * u / self.a_hom;
        let s_p = -bv_a.sinh();
        let t_p = bv_a.cosh();
        let (v_p, c_p) = bu_a.sin_cos();

        let (sin_g0, cos_g0) = self.gamma0.sin_cos();
        let u_p = (v_p * cos_g0 + s_p * sin_g0) / t_p;
        if u_p.abs() >= 1.0 - 1e-15 {
            return Err(GeodesyError::ProjectionConvergenceError(
                "HOM inverse hit aposphere boundary singularity".to_string(),
            ));
        }

        let psi = (u_p.atanh() - self.e_hom.ln()) / self.b;
        let phi = inv_isometric_lat(psi)?;
        let lam = wrap_pi(self.lam0 + (v_p * sin_g0 - s_p * cos_g0).atan2(c_p) / self.b);
        Ok((phi.to_degrees(), lam.to_degrees()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hom_rejects_out_of_domain_skew_azimuth() {
        // Equator with +-90 deg skew azimuth yields singular |sin(alpha_c)/D| == 1
        assert!(matches!(
            HotineObliqueMercator::new(0.0, -75.0, 1.0, 90.0, 0.0, 0.0),
            Err(GeodesyError::InvalidZoneDefinitionError(_))
        ));
        assert!(matches!(
            HotineObliqueMercator::new(0.0, -75.0, 1.0, -90.0, 0.0, 0.0),
            Err(GeodesyError::InvalidZoneDefinitionError(_))
        ));
    }
}
