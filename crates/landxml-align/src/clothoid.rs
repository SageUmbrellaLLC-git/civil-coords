use std::f64::consts::PI;

/// 16-point Gauss-Legendre quadrature nodes on `[-1, 1]`.
#[allow(clippy::excessive_precision)]
pub const GL16_NODES: [f64; 16] = [
    -9.89400934991649939e-01,
    -9.44575023073232600e-01,
    -8.65631202387831755e-01,
    -7.55404408355002999e-01,
    -6.17876244402643771e-01,
    -4.58016777657227370e-01,
    -2.81603550779258915e-01,
    -9.50125098376374405e-02,
    9.50125098376374405e-02,
    2.81603550779258915e-01,
    4.58016777657227370e-01,
    6.17876244402643771e-01,
    7.55404408355002999e-01,
    8.65631202387831755e-01,
    9.44575023073232600e-01,
    9.89400934991649939e-01,
];

/// 16-point Gauss-Legendre quadrature weights on `[-1, 1]`.
#[allow(clippy::excessive_precision)]
pub const GL16_WEIGHTS: [f64; 16] = [
    2.71524594117540964e-02,
    6.22535239386478936e-02,
    9.51585116824927857e-02,
    1.24628971255533877e-01,
    1.49595988816576736e-01,
    1.69156519395002536e-01,
    1.82603415044923584e-01,
    1.89450610455068502e-01,
    1.89450610455068502e-01,
    1.82603415044923584e-01,
    1.69156519395002536e-01,
    1.49595988816576736e-01,
    1.24628971255533877e-01,
    9.51585116824927857e-02,
    6.22535239386478936e-02,
    2.71524594117540964e-02,
];

/// Wraps an azimuth in radians into `[0, 2*pi)`.
#[inline]
pub fn wrap_two_pi(rad: f64) -> f64 {
    let two_pi = 2.0 * PI;
    let r = rad.rem_euclid(two_pi);
    if (r - two_pi).abs() < 1e-15 {
        0.0
    } else {
        r
    }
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

/// Euler clothoid (Cornu spiral) supporting entry, exit, and compound curvature transitions.
///
/// Civil azimuth convention: `0` = North (`+N`), `pi/2` = East (`+E`), clockwise positive.
/// Curvature sign: clockwise (`cw`) is positive (`+1/R`), counter-clockwise (`ccw`) is negative (`-1/R`).
#[derive(Debug, Clone, PartialEq)]
pub struct ClothoidSegment {
    pub start_sta: f64,
    pub length: f64,
    pub start_n: f64,
    pub start_e: f64,
    pub start_az_rad: f64,
    pub kappa_0: f64,
    pub kappa_1: f64,
}

/// Projection of a `(Northing, Easting)` query point onto a horizontal element.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalProjection {
    pub local_s: f64,
    pub closest_n: f64,
    pub closest_e: f64,
    pub azimuth_rad: f64,
    pub signed_offset: f64,
    pub distance: f64,
}

/// Computes signed right-normal offset and Euclidean distance at a centerline point `(cn, ce, az)`.
#[inline]
pub fn signed_offset_at(q_n: f64, q_e: f64, c_n: f64, c_e: f64, az_rad: f64) -> (f64, f64) {
    let vn = q_n - c_n;
    let ve = q_e - c_e;
    let (sin_az, cos_az) = az_rad.sin_cos();
    // Unit right-normal for civil azimuth theta: R(theta) = (-sin(theta), cos(theta))
    let r_n = -sin_az;
    let r_e = cos_az;
    let signed_perp = vn * r_n + ve * r_e;
    let dist = vn.hypot(ve);
    let signed_offset = if (dist - signed_perp.abs()).abs() < 1e-9 {
        signed_perp
    } else if signed_perp == 0.0 {
        dist
    } else {
        dist.copysign(signed_perp)
    };
    (signed_offset, dist)
}

impl ClothoidSegment {
    #[inline]
    pub fn curvature_at(&self, local_s: f64) -> f64 {
        let s = local_s.clamp(0.0, self.length);
        self.kappa_0 + (self.kappa_1 - self.kappa_0) * (s / self.length)
    }

    #[inline]
    pub fn azimuth_at(&self, local_s: f64) -> f64 {
        let s = local_s.clamp(0.0, self.length);
        let dk = (self.kappa_1 - self.kappa_0) / self.length;
        wrap_pi(self.start_az_rad + self.kappa_0 * s + 0.5 * dk * s * s)
    }

    /// Evaluates `(northing, easting, azimuth_rad)` at arc length `local_s in [0, length]`
    /// using 16-point Gauss-Legendre quadrature.
    pub fn evaluate(&self, local_s: f64) -> (f64, f64, f64) {
        let s = local_s.clamp(0.0, self.length);
        if s == 0.0 {
            return (self.start_n, self.start_e, wrap_pi(self.start_az_rad));
        }
        let dk = (self.kappa_1 - self.kappa_0) / self.length;
        let half_s = 0.5 * s;
        let mut sum_n = 0.0;
        let mut sum_e = 0.0;
        for (&xi, &wi) in GL16_NODES.iter().zip(GL16_WEIGHTS.iter()) {
            let tau = half_s * (1.0 + xi);
            let th = self.start_az_rad + self.kappa_0 * tau + 0.5 * dk * tau * tau;
            let (sin_th, cos_th) = th.sin_cos();
            sum_n += wi * cos_th;
            sum_e += wi * sin_th;
        }
        let n = self.start_n + half_s * sum_n;
        let e = self.start_e + half_s * sum_e;
        let az = wrap_pi(self.start_az_rad + self.kappa_0 * s + 0.5 * dk * s * s);
        (n, e, az)
    }

    /// Computes orthogonal residual `f(s) = (P(s) - Q) . T(s)` and exact derivative `f'(s) = 1 - kappa(s) * offset(s)`.
    fn ortho_residual(&self, s: f64, q_n: f64, q_e: f64) -> (f64, f64, f64) {
        let (pn, pe, az) = self.evaluate(s);
        let (sin_az, cos_az) = az.sin_cos();
        let dn = pn - q_n;
        let de = pe - q_e;
        let f_val = dn * cos_az + de * sin_az;
        // Signed right-normal offset: d(s) = (Q - P(s)) . (-sin(az), cos(az))
        let offset = (q_n - pn) * (-sin_az) + (q_e - pe) * cos_az;
        let kappa = self.curvature_at(s);
        let fp_val = 1.0 - kappa * offset;
        let dist_sq = dn * dn + de * de;
        (f_val, fp_val, dist_sq)
    }

    /// Solves the inverse closest-point projection `(q_n, q_e) -> LocalProjection`
    /// via a 16-segment multi-start scan followed by safeguarded damped Newton-Raphson.
    pub fn project(&self, q_n: f64, q_e: f64) -> LocalProjection {
        const SEGMENTS: usize = 32;
        let mut samples = Vec::with_capacity(SEGMENTS + 1);
        for i in 0..=SEGMENTS {
            let s = self.length * (i as f64) / (SEGMENTS as f64);
            let (f_val, _, dist_sq) = self.ortho_residual(s, q_n, q_e);
            samples.push((s, f_val, dist_sq));
        }

        // Collect candidate seeds: sign-change brackets and lowest-distance samples.
        let mut seeds: Vec<(f64, f64, f64)> = Vec::new();
        for w in samples.windows(2) {
            let (s_a, f_a, _) = w[0];
            let (s_b, f_b, _) = w[1];
            if f_a == 0.0 || f_b == 0.0 || (f_a < 0.0 && f_b > 0.0) || (f_a > 0.0 && f_b < 0.0) {
                seeds.push((s_a, s_b, 0.5 * (s_a + s_b)));
            }
        }
        let mut by_dist = samples.clone();
        by_dist.sort_by(|a, b| a.2.total_cmp(&b.2));
        for &(s_best, _, _) in by_dist.iter().take(3) {
            let half_step = self.length / (SEGMENTS as f64);
            seeds.push((
                (s_best - half_step).max(0.0),
                (s_best + half_step).min(self.length),
                s_best,
            ));
        }

        let mut best_s = 0.0;
        let mut best_dist_sq = samples[0].2;
        if samples[SEGMENTS].2 < best_dist_sq {
            best_s = self.length;
            best_dist_sq = samples[SEGMENTS].2;
        }

        for (mut lo, mut hi, mut s) in seeds {
            let (mut f_lo, _, _) = self.ortho_residual(lo, q_n, q_e);
            let bracketed = {
                let (f_hi, _, _) = self.ortho_residual(hi, q_n, q_e);
                f_lo * f_hi <= 0.0
            };

            for _ in 0..48 {
                let (f_val, fp_val, dist_sq) = self.ortho_residual(s, q_n, q_e);
                if dist_sq < best_dist_sq {
                    best_dist_sq = dist_sq;
                    best_s = s;
                }
                if f_val.abs() < 1e-12 {
                    break;
                }

                let mut next_s = if fp_val.abs() > 1e-8 {
                    s - f_val / fp_val
                } else {
                    f64::NAN
                };

                if bracketed {
                    if !next_s.is_finite() || next_s <= lo || next_s >= hi {
                        next_s = 0.5 * (lo + hi);
                    }
                    if f_val * f_lo <= 0.0 {
                        hi = s;
                    } else {
                        lo = s;
                        f_lo = f_val;
                    }
                } else {
                    if !next_s.is_finite() {
                        break;
                    }
                    next_s = next_s.clamp(0.0, self.length);
                    // Damping back off if distance did not decrease
                    let mut alpha = 1.0;
                    let mut accepted = false;
                    while alpha >= 0.0625 {
                        let cand = (s + alpha * (next_s - s)).clamp(0.0, self.length);
                        let (_, _, cand_d2) = self.ortho_residual(cand, q_n, q_e);
                        if cand_d2 <= dist_sq + 1e-12 {
                            next_s = cand;
                            accepted = true;
                            break;
                        }
                        alpha *= 0.5;
                    }
                    if !accepted {
                        break;
                    }
                }

                if (next_s - s).abs() < 1e-11 {
                    s = next_s;
                    let (_, _, d2) = self.ortho_residual(s, q_n, q_e);
                    if d2 < best_dist_sq {
                        best_dist_sq = d2;
                        best_s = s;
                    }
                    break;
                }
                s = next_s;
            }
        }

        let (cn, ce, az) = self.evaluate(best_s);
        let (signed_offset, distance) = signed_offset_at(q_n, q_e, cn, ce, az);
        LocalProjection {
            local_s: best_s,
            closest_n: cn,
            closest_e: ce,
            azimuth_rad: az,
            signed_offset,
            distance,
        }
    }
}
