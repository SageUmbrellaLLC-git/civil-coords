use crate::error::GeodesyError;
use crate::projections::{
    grs80_e, validate_geodetic_deg, validate_planar, wrap_pi, ProjectionForward, GRS80_A, GRS80_E2,
    GRS80_N,
};

/// 6th-order Gauss-Krüger Transverse Mercator projection (Karney 2011 / NOAA NGS).
#[derive(Debug, Clone, PartialEq)]
pub struct GaussKrugerTm {
    lam0: f64,
    k0: f64,
    fe: f64,
    fn_val: f64,
    a1: f64,
    m0: f64,
    alpha: [f64; 7],
    beta: [f64; 7],
}

impl GaussKrugerTm {
    /// Constructs a validated 6th-order Gauss-Krüger Transverse Mercator projection on GRS80.
    pub fn new(
        lat_0_deg: f64,
        lon_0_deg: f64,
        k_0: f64,
        false_easting_m: f64,
        false_northing_m: f64,
    ) -> Result<Self, GeodesyError> {
        let (phi0, lam0) = validate_geodetic_deg(lat_0_deg, lon_0_deg)?;
        if !k_0.is_finite()
            || k_0 <= 0.0
            || !false_easting_m.is_finite()
            || !false_northing_m.is_finite()
        {
            return Err(GeodesyError::InvalidZoneDefinitionError(
                "TM parameters k_0, false_easting_m, false_northing_m must be finite with k_0 > 0"
                    .to_string(),
            ));
        }
        let n = GRS80_N;
        let n2 = n * n;
        let n3 = n2 * n;
        let n4 = n2 * n2;
        let n5 = n4 * n;
        let n6 = n3 * n3;

        let a1 = (GRS80_A / (1.0 + n)) * (1.0 + n2 / 4.0 + n4 / 64.0 + n6 / 256.0);
        let alpha = [
            0.0,
            0.5 * n - (2.0 / 3.0) * n2 + (5.0 / 16.0) * n3 + (41.0 / 180.0) * n4
                - (127.0 / 288.0) * n5
                + (7891.0 / 37800.0) * n6,
            (13.0 / 48.0) * n2 - (3.0 / 5.0) * n3 + (557.0 / 1440.0) * n4 + (281.0 / 630.0) * n5
                - (1_983_433.0 / 1_935_360.0) * n6,
            (61.0 / 240.0) * n3 - (103.0 / 140.0) * n4
                + (15061.0 / 26880.0) * n5
                + (167_603.0 / 181_440.0) * n6,
            (49561.0 / 161_280.0) * n4 - (179.0 / 168.0) * n5 + (6_601_661.0 / 7_257_600.0) * n6,
            (34729.0 / 80640.0) * n5 - (3_418_889.0 / 1_995_840.0) * n6,
            (212_378_941.0 / 319_334_400.0) * n6,
        ];
        let beta = [
            0.0,
            0.5 * n - (2.0 / 3.0) * n2 + (37.0 / 96.0) * n3
                - (1.0 / 360.0) * n4
                - (81.0 / 512.0) * n5
                + (96199.0 / 604_800.0) * n6,
            (1.0 / 48.0) * n2 + (1.0 / 15.0) * n3 - (437.0 / 1440.0) * n4 + (46.0 / 105.0) * n5
                - (1_118_711.0 / 3_870_720.0) * n6,
            (17.0 / 480.0) * n3 - (37.0 / 840.0) * n4 - (209.0 / 4480.0) * n5
                + (5569.0 / 90720.0) * n6,
            (4397.0 / 161_280.0) * n4 - (11.0 / 504.0) * n5 - (830_251.0 / 7_257_600.0) * n6,
            (4583.0 / 161_280.0) * n5 - (108_847.0 / 3_991_680.0) * n6,
            (20_648_693.0 / 638_668_800.0) * n6,
        ];

        let m0 = k_0 * a1 * Self::meridional_xi(phi0, &alpha);
        Ok(Self {
            lam0,
            k0: k_0,
            fe: false_easting_m,
            fn_val: false_northing_m,
            a1,
            m0,
            alpha,
            beta,
        })
    }

    #[inline]
    fn tau_prime(tau: f64) -> f64 {
        let e = grs80_e();
        let sigma = (e * (e * tau / (1.0 + tau * tau).sqrt()).atanh()).sinh();
        tau * (1.0 + sigma * sigma).sqrt() - sigma * (1.0 + tau * tau).sqrt()
    }

    fn meridional_xi(phi: f64, alpha: &[f64; 7]) -> f64 {
        let tau = phi.tan();
        let tp = Self::tau_prime(tau);
        let xi_p = tp.atan2(1.0);
        let mut xi = xi_p;
        for (j, &a_j) in alpha.iter().enumerate().skip(1) {
            xi += a_j * ((2 * j) as f64 * xi_p).sin();
        }
        xi
    }

    /// Forward GRS80 geodetic `(lat_deg, lon_deg)` to metric grid coordinates, point scale `k`, and convergence `gamma`.
    pub fn forward(&self, lat_deg: f64, lon_deg: f64) -> Result<ProjectionForward, GeodesyError> {
        let (phi, lam) = validate_geodetic_deg(lat_deg, lon_deg)?;
        if phi.abs() >= std::f64::consts::FRAC_PI_2 - 1e-10 {
            return Err(GeodesyError::InvalidCoordinateError(
                "Gauss-Kruger TM tangent is singular at exact +-90 deg poles".to_string(),
            ));
        }
        let dl = wrap_pi(lam - self.lam0);
        let tau = phi.tan();
        let tp = Self::tau_prime(tau);

        let cos_dl = dl.cos();
        let sin_dl = dl.sin();
        let xi_p = tp.atan2(cos_dl);
        let denom = tp.hypot(cos_dl);
        let eta_p = (sin_dl / denom).asinh();

        let mut xi = xi_p;
        let mut eta = eta_p;
        let mut p_p = 1.0;
        let mut q_p = 0.0;
        for (j, &a_j) in self.alpha.iter().enumerate().skip(1) {
            let twj = (2 * j) as f64;
            let s2x = (twj * xi_p).sin();
            let c2x = (twj * xi_p).cos();
            let sh2y = (twj * eta_p).sinh();
            let ch2y = (twj * eta_p).cosh();
            xi += a_j * s2x * ch2y;
            eta += a_j * c2x * sh2y;
            p_p += twj * a_j * c2x * ch2y;
            q_p += twj * a_j * s2x * sh2y;
        }

        let easting_m = self.fe + self.k0 * self.a1 * eta;
        let northing_m = self.fn_val + self.k0 * self.a1 * xi - self.m0;

        let point_scale_k = self.k0
            * (self.a1 / GRS80_A)
            * (1.0 + (1.0 - GRS80_E2) * tau * tau).sqrt()
            * p_p.hypot(q_p)
            / denom;
        let gamma = wrap_pi((tp * sin_dl).atan2((1.0 + tp * tp).sqrt() * cos_dl) + q_p.atan2(p_p));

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
        let scale = self.k0 * self.a1;
        let xi = (northing_m - self.fn_val + self.m0) / scale;
        let eta = (easting_m - self.fe) / scale;

        let mut xi_p = xi;
        let mut eta_p = eta;
        for (j, &b_j) in self.beta.iter().enumerate().skip(1) {
            let twj = (2 * j) as f64;
            xi_p -= b_j * (twj * xi).sin() * (twj * eta).cosh();
            eta_p -= b_j * (twj * xi).cos() * (twj * eta).sinh();
        }

        let sh_eta = eta_p.sinh();
        let sin_xi = xi_p.sin();
        let cos_xi = xi_p.cos();
        let tp = sin_xi / sh_eta.hypot(cos_xi);
        let dl = sh_eta.atan2(cos_xi);

        let mut tau = tp;
        let mut converged = false;
        for _ in 0..16 {
            let tpi = Self::tau_prime(tau);
            let dtau = ((tp - tpi) / (1.0 + tpi * tpi).sqrt())
                * ((1.0 + (1.0 - GRS80_E2) * tau * tau)
                    / ((1.0 - GRS80_E2) * (1.0 + tau * tau).sqrt()));
            tau += dtau;
            if tau.is_finite() && dtau.abs() < 1e-15 * (1.0 + tau * tau).sqrt() {
                converged = true;
                break;
            }
        }
        if !converged || !tau.is_finite() {
            return Err(GeodesyError::ProjectionConvergenceError(
                "Gauss-Kruger TM inverse Newton-Raphson failed to converge".to_string(),
            ));
        }

        let phi = tau.atan();
        let lam = wrap_pi(self.lam0 + dl);
        Ok((phi.to_degrees(), lam.to_degrees()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tm_inverse_returns_err_on_non_convergence() {
        let tm = GaussKrugerTm::new(0.0, -77.0, 0.9999, 500_000.0, 0.0).unwrap();
        assert!(matches!(
            tm.inverse(1.0e12, 0.0),
            Err(GeodesyError::ProjectionConvergenceError(_))
        ));
    }
}
