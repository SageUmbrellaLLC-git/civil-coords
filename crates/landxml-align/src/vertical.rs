use crate::error::AlignmentError;

/// Raw vertical grade break node parsed from `<PVI>`, `<ParaCurve>`, or `<UnsymParaCurve>`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VerticalPviNode {
    pub station: f64,
    pub elevation: f64,
    pub length_in: f64,
    pub length_out: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct VerticalCurveSpan {
    bvc_sta: f64,
    pvi_sta: f64,
    evc_sta: f64,
    bvc_elev: f64,
    evc_elev: f64,
    length_in: f64,
    length_out: f64,
    g1: f64,
    g2: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TangentSpan {
    start_sta: f64,
    end_sta: f64,
    start_elev: f64,
    grade: f64,
}

/// Vertical profile (`<ProfAlign>`) composed of linear tangents plus symmetric
/// (`<ParaCurve>`) and asymmetric (`<UnsymParaCurve>`) vertical parabolas.
#[derive(Debug, Clone, PartialEq)]
pub struct VerticalProfile {
    pub name: String,
    pub start_sta: f64,
    pub end_sta: f64,
    tangents: Vec<TangentSpan>,
    curves: Vec<VerticalCurveSpan>,
}

impl VerticalProfile {
    pub fn from_nodes(
        name: String,
        mut nodes: Vec<VerticalPviNode>,
    ) -> Result<Self, AlignmentError> {
        if nodes.len() < 2 {
            return Err(AlignmentError::InconsistentGeometryError(
                "ProfAlign vertical profile requires at least 2 PVIs".to_string(),
            ));
        }
        for n in &nodes {
            if !n.station.is_finite()
                || !n.elevation.is_finite()
                || !n.length_in.is_finite()
                || !n.length_out.is_finite()
            {
                return Err(AlignmentError::NonFiniteInputError(
                    "Vertical PVI station, elevation, and curve lengths must be finite".to_string(),
                ));
            }
            if n.length_in < 0.0 || n.length_out < 0.0 {
                return Err(AlignmentError::InconsistentGeometryError(
                    "Vertical curve lengthIn / lengthOut cannot be negative".to_string(),
                ));
            }
        }

        nodes.sort_by(|a, b| a.station.total_cmp(&b.station));
        for w in nodes.windows(2) {
            if w[1].station - w[0].station <= 1e-9 {
                return Err(AlignmentError::InconsistentGeometryError(format!(
                    "Vertical PVIs must have strictly increasing stations (duplicate at {})",
                    w[0].station
                )));
            }
        }
        if nodes[0].length_in > 1e-9
            || nodes[0].length_out > 1e-9
            || nodes[nodes.len() - 1].length_in > 1e-9
            || nodes[nodes.len() - 1].length_out > 1e-9
        {
            return Err(AlignmentError::OverlappingVerticalCurveError(
                "Endpoint PVI cannot carry a vertical curve extending outside profile bounds"
                    .to_string(),
            ));
        }

        // Check curve overlaps against adjacent PVIs/curves.
        let mut bounds: Vec<(f64, f64)> = Vec::with_capacity(nodes.len());
        for n in &nodes {
            bounds.push((n.station - n.length_in, n.station + n.length_out));
        }
        for w in bounds.windows(2) {
            if w[0].1 > w[1].0 + 1e-9 {
                return Err(AlignmentError::OverlappingVerticalCurveError(format!(
                    "Vertical parabolic curve ending at {} overlaps adjacent curve/PVI starting at {}",
                    w[0].1, w[1].0
                )));
            }
        }

        let mut segment_grades = Vec::with_capacity(nodes.len() - 1);
        for w in nodes.windows(2) {
            let g = (w[1].elevation - w[0].elevation) / (w[1].station - w[0].station);
            segment_grades.push(g);
        }

        let mut curves = Vec::new();
        for i in 1..(nodes.len() - 1) {
            let l1 = nodes[i].length_in;
            let l2 = nodes[i].length_out;
            if l1 > 1e-9 || l2 > 1e-9 {
                if l1 <= 1e-9 || l2 <= 1e-9 {
                    return Err(AlignmentError::InconsistentGeometryError(format!(
                        "Vertical curve at PVI {} must have positive lengthIn and lengthOut",
                        nodes[i].station
                    )));
                }
                let g1 = segment_grades[i - 1];
                let g2 = segment_grades[i];
                let bvc_sta = nodes[i].station - l1;
                let evc_sta = nodes[i].station + l2;
                let bvc_elev = nodes[i].elevation - g1 * l1;
                let evc_elev = nodes[i].elevation + g2 * l2;
                curves.push(VerticalCurveSpan {
                    bvc_sta,
                    pvi_sta: nodes[i].station,
                    evc_sta,
                    bvc_elev,
                    evc_elev,
                    length_in: l1,
                    length_out: l2,
                    g1,
                    g2,
                });
            }
        }

        let mut tangents = Vec::with_capacity(nodes.len() - 1);
        for i in 0..(nodes.len() - 1) {
            let t_start = bounds[i].1;
            let t_end = bounds[i + 1].0;
            if t_end > t_start + 1e-12 {
                let g = segment_grades[i];
                let start_elev = nodes[i].elevation + g * (t_start - nodes[i].station);
                tangents.push(TangentSpan {
                    start_sta: t_start,
                    end_sta: t_end,
                    start_elev,
                    grade: g,
                });
            }
        }

        Ok(Self {
            name,
            start_sta: nodes[0].station,
            end_sta: nodes[nodes.len() - 1].station,
            tangents,
            curves,
        })
    }

    /// Evaluates `(design_elevation, instantaneous_grade)` at `internal_sta`.
    pub fn evaluate(&self, internal_sta: f64) -> Result<(f64, f64), AlignmentError> {
        if !internal_sta.is_finite() {
            return Err(AlignmentError::NonFiniteInputError(
                "Station for vertical profile evaluation must be finite".to_string(),
            ));
        }
        if internal_sta < self.start_sta - 1e-9 || internal_sta > self.end_sta + 1e-9 {
            return Err(AlignmentError::StationOutOfRangeError(format!(
                "Station {internal_sta} outside vertical profile [{}, {}]",
                self.start_sta, self.end_sta
            )));
        }
        let sta = internal_sta.clamp(self.start_sta, self.end_sta);

        for c in &self.curves {
            if sta >= c.bvc_sta - 1e-12 && sta <= c.evc_sta + 1e-12 {
                let e_mid =
                    ((c.g2 - c.g1) * c.length_in * c.length_out) / (2.0 * (c.length_in + c.length_out));
                if sta <= c.pvi_sta {
                    let x1 = (sta - c.bvc_sta).clamp(0.0, c.length_in);
                    let ratio = x1 / c.length_in;
                    let elev = c.bvc_elev + c.g1 * x1 + e_mid * ratio * ratio;
                    let grade = c.g1 + (2.0 * e_mid / (c.length_in * c.length_in)) * x1;
                    return Ok((elev, grade));
                } else {
                    let x2 = (c.evc_sta - sta).clamp(0.0, c.length_out);
                    let ratio = x2 / c.length_out;
                    let elev = c.evc_elev - c.g2 * x2 + e_mid * ratio * ratio;
                    let grade = c.g2 - (2.0 * e_mid / (c.length_out * c.length_out)) * x2;
                    return Ok((elev, grade));
                }
            }
        }
        for t in &self.tangents {
            if sta >= t.start_sta - 1e-12 && sta <= t.end_sta + 1e-12 {
                let elev = t.start_elev + t.grade * (sta - t.start_sta);
                return Ok((elev, t.grade));
            }
        }
        Err(AlignmentError::StationOutOfRangeError(format!(
            "Failed to locate vertical profile span at station {sta}"
        )))
    }
}
