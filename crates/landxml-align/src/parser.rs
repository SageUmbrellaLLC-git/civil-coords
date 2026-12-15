use std::f64::consts::PI;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::clothoid::{wrap_pi, ClothoidSegment};
use crate::error::AlignmentError;
use crate::horizontal::{
    CircularArc, HorizontalElement, LineSegment, StaEquation, StationEquationMapper,
};
use crate::vertical::{VerticalProfile, VerticalPviNode};
use crate::{LandXmlAlignment, LandXmlLinearUnit, LandXmlParseOptions};

#[derive(Debug, Clone, Copy)]
enum RawKind {
    Line,
    Curve,
    Spiral,
}

#[derive(Debug, Default)]
struct RawGeomBuilder {
    kind: Option<RawKind>,
    length: Option<f64>,
    dir: Option<f64>,
    dir_start: Option<f64>,
    dir_end: Option<f64>,
    radius: Option<f64>,
    radius_start: Option<String>,
    radius_end: Option<String>,
    rot: Option<String>,
    spi_type: Option<String>,
    start: Option<(f64, f64)>,
    pi: Option<(f64, f64)>,
    end: Option<(f64, f64)>,
    center: Option<(f64, f64)>,
}

fn attr_str(e: &BytesStart<'_>, name: &str) -> Result<Option<String>, AlignmentError> {
    for attr in e.attributes() {
        let attr = attr.map_err(|err| AlignmentError::XmlParseError(err.to_string()))?;
        if attr.key.as_ref() == name.as_bytes() {
            let val = attr
                .unescape_value()
                .map_err(|err| AlignmentError::XmlParseError(err.to_string()))?;
            return Ok(Some(val.into_owned()));
        }
    }
    Ok(None)
}

fn attr_f64(e: &BytesStart<'_>, name: &str) -> Result<Option<f64>, AlignmentError> {
    match attr_str(e, name)? {
        Some(s) => {
            let v: f64 = s.trim().parse().map_err(|_| {
                AlignmentError::XmlParseError(format!("Invalid float '{s}' in attribute '{name}'"))
            })?;
            if !v.is_finite() {
                return Err(AlignmentError::NonFiniteInputError(format!(
                    "Attribute '{name}' must be finite"
                )));
            }
            Ok(Some(v))
        }
        None => Ok(None),
    }
}

fn parse_two_floats(text: &str, tag: &str) -> Result<(f64, f64), AlignmentError> {
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.len() < 2 {
        return Err(AlignmentError::XmlParseError(format!(
            "<{tag}> expected two whitespace-separated numbers, got '{text}'"
        )));
    }
    let a: f64 = parts[0].parse().map_err(|_| {
        AlignmentError::XmlParseError(format!("Invalid float '{}' in <{tag}>", parts[0]))
    })?;
    let b: f64 = parts[1].parse().map_err(|_| {
        AlignmentError::XmlParseError(format!("Invalid float '{}' in <{tag}>", parts[1]))
    })?;
    if !a.is_finite() || !b.is_finite() {
        return Err(AlignmentError::NonFiniteInputError(format!(
            "Non-finite value inside <{tag}>"
        )));
    }
    Ok((a, b))
}

fn parse_radius_opt(raw: &str) -> Result<Option<f64>, AlignmentError> {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("INF") || trimmed.eq_ignore_ascii_case("INFINITE") {
        return Ok(None);
    }
    let r: f64 = trimmed
        .parse()
        .map_err(|_| AlignmentError::XmlParseError(format!("Invalid spiral radius '{trimmed}'")))?;
    if !r.is_finite() || r <= 0.0 {
        return Err(AlignmentError::InconsistentGeometryError(format!(
            "Spiral radius must be positive finite or INF, got '{trimmed}'"
        )));
    }
    Ok(Some(r))
}

fn parse_rot_cw(rot: Option<&str>, tag: &str) -> Result<bool, AlignmentError> {
    match rot.map(|s| s.trim().to_ascii_lowercase()).as_deref() {
        Some("cw") => Ok(true),
        Some("ccw") => Ok(false),
        Some(other) => Err(AlignmentError::XmlParseError(format!(
            "<{tag}> unsupported rot='{other}'; expected 'cw' or 'ccw'"
        ))),
        None => Err(AlignmentError::XmlParseError(format!(
            "<{tag}> missing required 'rot' attribute ('cw' or 'ccw')"
        ))),
    }
}

fn convert_direction_to_az(raw_angle: f64, dir_unit: &str) -> Result<f64, AlignmentError> {
    match dir_unit.to_ascii_lowercase().as_str() {
        "radians" => Ok(wrap_pi(raw_angle)),
        "decimal degrees" | "decimaldegrees" | "degrees" => Ok(wrap_pi(raw_angle.to_radians())),
        other => Err(AlignmentError::MissingOrUnsupportedUnitsError(format!(
            "Unsupported LandXML directionUnit '{other}'"
        ))),
    }
}

struct RawAlignmentBlock {
    name: String,
    sta_start: f64,
    declared_length: Option<f64>,
    equations: Vec<StaEquation>,
    raw_elements: Vec<RawGeomBuilder>,
    profiles: Vec<VerticalProfile>,
}

fn build_alignment(
    raw_align: RawAlignmentBlock,
    linear_unit: LandXmlLinearUnit,
    dir_unit: &str,
    options: LandXmlParseOptions,
) -> Result<LandXmlAlignment, AlignmentError> {
    if raw_align.raw_elements.is_empty() {
        return Err(AlignmentError::EmptyAlignmentError(format!(
            "Alignment '{}' <CoordGeom> contains no horizontal elements",
            raw_align.name
        )));
    }

    let tol_native = options.continuity_tolerance_meters / linear_unit.meters_per_unit();
    let mut elements = Vec::with_capacity(raw_align.raw_elements.len());
    let mut cur_sta = raw_align.sta_start;
    let mut prev_end: Option<(f64, f64)> = None;
    let mut prev_end_az: Option<f64> = None;

    for (idx, raw) in raw_align.raw_elements.into_iter().enumerate() {
        let (sn, se) = raw.start.ok_or_else(|| {
            AlignmentError::InconsistentGeometryError(format!(
                "Element #{idx} missing <Start> coordinate"
            ))
        })?;
        let (en, ee) = raw.end.ok_or_else(|| {
            AlignmentError::InconsistentGeometryError(format!(
                "Element #{idx} missing <End> coordinate"
            ))
        })?;

        if let Some((pn, pe)) = prev_end {
            let gap = (sn - pn).hypot(se - pe);
            if gap > tol_native {
                return Err(AlignmentError::DiscontinuousCoordGeomError {
                    element_index: idx,
                    gap_distance: gap,
                    tolerance: tol_native,
                });
            }
        }

        let elem = match raw.kind.unwrap() {
            RawKind::Line => {
                let dn = en - sn;
                let de = ee - se;
                let computed_len = dn.hypot(de);
                let length = raw.length.unwrap_or(computed_len);
                if (length - computed_len).abs() > tol_native.max(1e-3) || length <= 0.0 {
                    return Err(AlignmentError::InconsistentGeometryError(format!(
                        "<Line> #{idx} length={length} disagrees with Start/End distance={computed_len}"
                    )));
                }
                let az_from_pts = wrap_pi(de.atan2(dn));
                let az_rad = if let Some(d) = raw.dir {
                    let az_attr = convert_direction_to_az(d, dir_unit)?;
                    if wrap_pi(az_attr - az_from_pts).abs() > 1e-4 {
                        return Err(AlignmentError::InconsistentGeometryError(format!(
                            "<Line> #{idx} dir={az_attr} disagrees with Start->End azimuth={az_from_pts}"
                        )));
                    }
                    az_attr
                } else {
                    az_from_pts
                };
                HorizontalElement::Line(LineSegment {
                    start_sta: cur_sta,
                    length,
                    start_n: sn,
                    start_e: se,
                    az_rad,
                })
            }
            RawKind::Curve => {
                let is_cw = parse_rot_cw(raw.rot.as_deref(), "Curve")?;
                let (cn, ce) = raw.center.ok_or_else(|| {
                    AlignmentError::InconsistentGeometryError(format!(
                        "<Curve> #{idx} missing <Center>"
                    ))
                })?;
                let r_start = (sn - cn).hypot(se - ce);
                let r_end = (en - cn).hypot(ee - ce);
                if (r_start - r_end).abs() > tol_native.max(1e-3) || r_start <= 0.0 {
                    return Err(AlignmentError::InconsistentGeometryError(format!(
                        "<Curve> #{idx} inconsistent radial distance Center->Start={r_start}, Center->End={r_end}"
                    )));
                }
                let radius = raw.radius.unwrap_or(0.5 * (r_start + r_end));
                if (r_start - radius).abs() > tol_native.max(1e-3)
                    || (r_end - radius).abs() > tol_native.max(1e-3)
                    || radius <= 0.0
                {
                    return Err(AlignmentError::InconsistentGeometryError(format!(
                        "<Curve> #{idx} radius={radius} inconsistent with Center->Start={r_start}, Center->End={r_end}"
                    )));
                }
                let az_from_center = if is_cw {
                    (sn - cn).atan2(-(se - ce))
                } else {
                    (-(sn - cn)).atan2(se - ce)
                };
                let start_az_rad = if let Some(ds) = raw.dir_start {
                    let az_attr = convert_direction_to_az(ds, dir_unit)?;
                    if wrap_pi(az_attr - az_from_center).abs() > 1e-4 {
                        return Err(AlignmentError::InconsistentGeometryError(format!(
                            "<Curve> #{idx} dirStart={az_attr} disagrees with Start/Center tangent={az_from_center}"
                        )));
                    }
                    az_attr
                } else {
                    az_from_center
                };
                let end_az_from_center = if is_cw {
                    (en - cn).atan2(-(ee - ce))
                } else {
                    (-(en - cn)).atan2(ee - ce)
                };
                let derived_sweep = if is_cw {
                    (end_az_from_center - start_az_rad).rem_euclid(2.0 * PI)
                } else {
                    (start_az_rad - end_az_from_center).rem_euclid(2.0 * PI)
                };
                let derived_len = match raw.length {
                    Some(l) if derived_sweep < 1e-12 => l,
                    _ => radius * derived_sweep,
                };
                let length = raw.length.unwrap_or(derived_len);
                if length <= 0.0 {
                    return Err(AlignmentError::InconsistentGeometryError(format!(
                        "<Curve> #{idx} derived length={length} must be positive"
                    )));
                }

                let arc = CircularArc {
                    start_sta: cur_sta,
                    length,
                    start_n: sn,
                    start_e: se,
                    start_az_rad,
                    center_n: cn,
                    center_e: ce,
                    radius,
                    is_cw,
                };
                let (comp_en, comp_ee, comp_eaz) = arc.evaluate(length);
                if (comp_en - en).hypot(comp_ee - ee) > tol_native.max(1e-3) {
                    return Err(AlignmentError::InconsistentGeometryError(format!(
                        "<Curve> #{idx} computed End ({comp_en}, {comp_ee}) disagrees with XML End ({en}, {ee})"
                    )));
                }
                if let Some(de) = raw.dir_end {
                    let end_attr = convert_direction_to_az(de, dir_unit)?;
                    if wrap_pi(end_attr - comp_eaz).abs() > 1e-4 {
                        return Err(AlignmentError::InconsistentGeometryError(format!(
                            "<Curve> #{idx} dirEnd disagrees with computed exit tangent"
                        )));
                    }
                }
                HorizontalElement::Curve(arc)
            }
            RawKind::Spiral => {
                if let Some(ref st) = raw.spi_type {
                    if !st.eq_ignore_ascii_case("clothoid") {
                        return Err(AlignmentError::InconsistentGeometryError(format!(
                            "<Spiral> #{idx} unsupported spiType='{st}'; only 'clothoid' is supported"
                        )));
                    }
                }
                let is_cw = parse_rot_cw(raw.rot.as_deref(), "Spiral")?;
                let sign = if is_cw { 1.0 } else { -1.0 };
                let length = raw.length.ok_or_else(|| {
                    AlignmentError::InconsistentGeometryError(format!(
                        "<Spiral> #{idx} missing length"
                    ))
                })?;
                if length <= 0.0 {
                    return Err(AlignmentError::InconsistentGeometryError(format!(
                        "<Spiral> #{idx} length must be positive"
                    )));
                }
                let rs_str = raw.radius_start.as_deref().ok_or_else(|| {
                    AlignmentError::XmlParseError(format!("<Spiral> #{idx} missing radiusStart"))
                })?;
                let re_str = raw.radius_end.as_deref().ok_or_else(|| {
                    AlignmentError::XmlParseError(format!("<Spiral> #{idx} missing radiusEnd"))
                })?;
                let k0 = match parse_radius_opt(rs_str)? {
                    Some(r) => sign / r,
                    None => 0.0,
                };
                let k1 = match parse_radius_opt(re_str)? {
                    Some(r) => sign / r,
                    None => 0.0,
                };
                let start_az_rad = if let Some(ds) = raw.dir_start {
                    convert_direction_to_az(ds, dir_unit)?
                } else if let Some((pin, pie)) = raw.pi {
                    wrap_pi((pie - se).atan2(pin - sn))
                } else {
                    return Err(AlignmentError::InconsistentGeometryError(format!(
                        "<Spiral> #{idx} missing dirStart (and no <PI> to derive tangent)"
                    )));
                };
                let clothoid = ClothoidSegment {
                    start_sta: cur_sta,
                    length,
                    start_n: sn,
                    start_e: se,
                    start_az_rad,
                    kappa_0: k0,
                    kappa_1: k1,
                };
                let (comp_en, comp_ee, comp_eaz) = clothoid.evaluate(length);
                if (comp_en - en).hypot(comp_ee - ee) > tol_native.max(1e-3) {
                    return Err(AlignmentError::InconsistentGeometryError(format!(
                        "<Spiral> #{idx} computed End ({comp_en}, {comp_ee}) disagrees with XML End ({en}, {ee})"
                    )));
                }
                if let Some(de) = raw.dir_end {
                    let end_attr = convert_direction_to_az(de, dir_unit)?;
                    if wrap_pi(end_attr - comp_eaz).abs() > 1e-4 {
                        return Err(AlignmentError::InconsistentGeometryError(format!(
                            "<Spiral> #{idx} dirEnd disagrees with computed exit tangent"
                        )));
                    }
                }
                HorizontalElement::Spiral(clothoid)
            }
        };

        let (_, _, entry_az) = elem.evaluate(0.0);
        let (_, _, exit_az) = elem.evaluate(elem.length());
        if let Some(prev_az) = prev_end_az {
            let az_delta = wrap_pi(entry_az - prev_az).abs();
            if az_delta > 1e-4 {
                return Err(AlignmentError::InconsistentGeometryError(format!(
                    "C1 tangent discontinuity at element #{idx}: exit azimuth={prev_az:.6} rad vs entry azimuth={entry_az:.6} rad (delta={az_delta:.6} rad)"
                )));
            }
        }

        cur_sta += elem.length();
        prev_end = Some((en, ee));
        prev_end_az = Some(exit_az);
        elements.push(elem);
    }

    let total_length = cur_sta - raw_align.sta_start;
    if let Some(decl_len) = raw_align.declared_length {
        if (decl_len - total_length).abs() > 1e-2 {
            return Err(AlignmentError::InconsistentGeometryError(format!(
                "Alignment '{}' declared length={decl_len} disagrees with CoordGeom sum={total_length}",
                raw_align.name
            )));
        }
    }

    let sta_mapper = StationEquationMapper::new(raw_align.sta_start, cur_sta, raw_align.equations)?;
    let vertical = raw_align.profiles.first().cloned();
    let active_profile = if raw_align.profiles.is_empty() {
        None
    } else {
        Some(0)
    };

    Ok(LandXmlAlignment {
        name: raw_align.name,
        linear_unit,
        sta_start: raw_align.sta_start,
        length: total_length,
        elements,
        sta_mapper,
        profiles: raw_align.profiles,
        active_profile,
        vertical,
    })
}

fn parse_landxml_internal(
    xml: &str,
    options: LandXmlParseOptions,
    stop_after_first: bool,
) -> Result<Vec<LandXmlAlignment>, AlignmentError> {
    if !options.continuity_tolerance_meters.is_finite()
        || options.continuity_tolerance_meters <= 0.0
    {
        return Err(AlignmentError::NonFiniteInputError(
            "continuity_tolerance_meters must be finite and positive".to_string(),
        ));
    }

    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(true);

    let mut parsed_unit: Option<LandXmlLinearUnit> = None;
    let mut dir_unit = "radians".to_string();

    let mut alignments: Vec<LandXmlAlignment> = Vec::new();
    let mut in_alignment = false;
    let mut align_name = String::new();
    let mut sta_start = 0.0_f64;
    let mut declared_length: Option<f64> = None;

    let mut equations: Vec<StaEquation> = Vec::new();
    let mut raw_elements: Vec<RawGeomBuilder> = Vec::new();
    let mut cur_geom: Option<RawGeomBuilder> = None;

    let mut profiles: Vec<VerticalProfile> = Vec::new();
    let mut in_prof_align = false;
    let mut cur_prof_name = String::new();
    let mut cur_pvi_nodes: Vec<VerticalPviNode> = Vec::new();
    let mut cur_para_len_in = 0.0_f64;
    let mut cur_para_len_out = 0.0_f64;
    let mut active_text_tag: Option<String> = None;

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Eof) => break,
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let local = tag.rsplit(':').next().unwrap_or(&tag);

                match local {
                    "Metric" => {
                        let lu = attr_str(e, "linearUnit")?.ok_or_else(|| {
                            AlignmentError::MissingOrUnsupportedUnitsError(
                                "<Metric> missing required 'linearUnit' attribute".to_string(),
                            )
                        })?;
                        if lu.eq_ignore_ascii_case("meter") || lu.eq_ignore_ascii_case("metre") {
                            parsed_unit = Some(LandXmlLinearUnit::Meter);
                        } else {
                            return Err(AlignmentError::MissingOrUnsupportedUnitsError(format!(
                                "Unsupported Metric linearUnit '{lu}'; expected 'meter'"
                            )));
                        }
                        if let Some(du) = attr_str(e, "directionUnit")? {
                            dir_unit = du;
                        }
                    }
                    "Imperial" => {
                        let lu = attr_str(e, "linearUnit")?.ok_or_else(|| {
                            AlignmentError::MissingOrUnsupportedUnitsError(
                                "<Imperial> missing required 'linearUnit' attribute".to_string(),
                            )
                        })?;
                        if lu.eq_ignore_ascii_case("internationalFoot")
                            || lu.eq_ignore_ascii_case("foot")
                        {
                            parsed_unit = Some(LandXmlLinearUnit::InternationalFoot);
                        } else if lu.eq_ignore_ascii_case("USSurveyFoot")
                            || lu.eq_ignore_ascii_case("US_Survey_Foot")
                        {
                            parsed_unit = Some(LandXmlLinearUnit::UsSurveyFoot);
                        } else {
                            return Err(AlignmentError::MissingOrUnsupportedUnitsError(format!(
                                "Unsupported Imperial linearUnit '{lu}'; expected 'foot', 'internationalFoot', or 'USSurveyFoot'"
                            )));
                        }
                        if let Some(du) = attr_str(e, "directionUnit")? {
                            dir_unit = du;
                        }
                    }
                    "Alignment" if !in_alignment => {
                        if parsed_unit.is_none() {
                            return Err(AlignmentError::MissingOrUnsupportedUnitsError(
                                "LandXML document must declare <Units><Metric|Imperial linearUnit=.../> before <Alignment>".to_string(),
                            ));
                        }
                        in_alignment = true;
                        align_name =
                            attr_str(e, "name")?.unwrap_or_else(|| "Alignment".to_string());
                        sta_start = attr_f64(e, "staStart")?.unwrap_or(0.0);
                        declared_length = attr_f64(e, "length")?;
                        equations.clear();
                        raw_elements.clear();
                        profiles.clear();
                        cur_geom = None;
                        in_prof_align = false;
                        cur_pvi_nodes.clear();
                        active_text_tag = None;
                    }
                    "StaEquation" if in_alignment => {
                        let sta_internal = attr_f64(e, "staInternal")?.ok_or_else(|| {
                            AlignmentError::XmlParseError(
                                "<StaEquation> missing staInternal".to_string(),
                            )
                        })?;
                        let sta_back = attr_f64(e, "staBack")?.ok_or_else(|| {
                            AlignmentError::XmlParseError(
                                "<StaEquation> missing staBack".to_string(),
                            )
                        })?;
                        let sta_ahead = attr_f64(e, "staAhead")?.ok_or_else(|| {
                            AlignmentError::XmlParseError(
                                "<StaEquation> missing staAhead".to_string(),
                            )
                        })?;
                        equations.push(StaEquation {
                            sta_internal,
                            sta_back,
                            sta_ahead,
                        });
                    }
                    "Line" if in_alignment => {
                        cur_geom = Some(RawGeomBuilder {
                            kind: Some(RawKind::Line),
                            length: attr_f64(e, "length")?,
                            dir: attr_f64(e, "dir")?,
                            ..Default::default()
                        });
                    }
                    "Curve" if in_alignment => {
                        cur_geom = Some(RawGeomBuilder {
                            kind: Some(RawKind::Curve),
                            length: attr_f64(e, "length")?,
                            radius: attr_f64(e, "radius")?,
                            dir_start: attr_f64(e, "dirStart")?,
                            dir_end: attr_f64(e, "dirEnd")?,
                            rot: attr_str(e, "rot")?,
                            ..Default::default()
                        });
                    }
                    "Spiral" if in_alignment => {
                        cur_geom = Some(RawGeomBuilder {
                            kind: Some(RawKind::Spiral),
                            length: attr_f64(e, "length")?,
                            radius_start: attr_str(e, "radiusStart")?,
                            radius_end: attr_str(e, "radiusEnd")?,
                            dir_start: attr_f64(e, "dirStart")?,
                            dir_end: attr_f64(e, "dirEnd")?,
                            rot: attr_str(e, "rot")?,
                            spi_type: attr_str(e, "spiType")?,
                            ..Default::default()
                        });
                    }
                    "Start" | "End" | "Center" | "PI" if cur_geom.is_some() => {
                        active_text_tag = Some(local.to_string());
                    }
                    "ProfAlign" if in_alignment => {
                        in_prof_align = true;
                        cur_prof_name = attr_str(e, "name")?
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or_else(|| format!("Profile_{}", profiles.len() + 1));
                        cur_pvi_nodes.clear();
                    }
                    "PVI" if in_prof_align => {
                        active_text_tag = Some("PVI".to_string());
                    }
                    "ParaCurve" if in_prof_align => {
                        let len = attr_f64(e, "length")?.ok_or_else(|| {
                            AlignmentError::XmlParseError(
                                "<ParaCurve> missing required length attribute".to_string(),
                            )
                        })?;
                        cur_para_len_in = 0.5 * len;
                        cur_para_len_out = 0.5 * len;
                        active_text_tag = Some("ParaCurve".to_string());
                    }
                    "UnsymParaCurve" if in_prof_align => {
                        cur_para_len_in = attr_f64(e, "lengthIn")?.ok_or_else(|| {
                            AlignmentError::XmlParseError(
                                "<UnsymParaCurve> missing required lengthIn attribute".to_string(),
                            )
                        })?;
                        cur_para_len_out = attr_f64(e, "lengthOut")?.ok_or_else(|| {
                            AlignmentError::XmlParseError(
                                "<UnsymParaCurve> missing required lengthOut attribute".to_string(),
                            )
                        })?;
                        active_text_tag = Some("UnsymParaCurve".to_string());
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(ref t)) => {
                if let Some(ref tag) = active_text_tag {
                    let txt = t
                        .unescape()
                        .map_err(|err| AlignmentError::XmlParseError(err.to_string()))?;
                    let txt = txt.trim();
                    if !txt.is_empty() {
                        match tag.as_str() {
                            "Start" => {
                                let (n, e) = parse_two_floats(txt, "Start")?;
                                if let Some(ref mut g) = cur_geom {
                                    g.start = Some((n, e));
                                }
                            }
                            "End" => {
                                let (n, e) = parse_two_floats(txt, "End")?;
                                if let Some(ref mut g) = cur_geom {
                                    g.end = Some((n, e));
                                }
                            }
                            "Center" => {
                                let (n, e) = parse_two_floats(txt, "Center")?;
                                if let Some(ref mut g) = cur_geom {
                                    g.center = Some((n, e));
                                }
                            }
                            "PI" => {
                                let (n, e) = parse_two_floats(txt, "PI")?;
                                if let Some(ref mut g) = cur_geom {
                                    g.pi = Some((n, e));
                                }
                            }
                            "PVI" => {
                                let (sta, elev) = parse_two_floats(txt, "PVI")?;
                                cur_pvi_nodes.push(VerticalPviNode {
                                    station: sta,
                                    elevation: elev,
                                    length_in: 0.0,
                                    length_out: 0.0,
                                });
                            }
                            "ParaCurve" | "UnsymParaCurve" => {
                                let (sta, elev) = parse_two_floats(txt, tag)?;
                                cur_pvi_nodes.push(VerticalPviNode {
                                    station: sta,
                                    elevation: elev,
                                    length_in: cur_para_len_in,
                                    length_out: cur_para_len_out,
                                });
                            }
                            _ => {}
                        }
                    }
                }
            }
            Ok(Event::End(ref e)) => {
                let tag = String::from_utf8_lossy(e.name().as_ref()).into_owned();
                let local = tag.rsplit(':').next().unwrap_or(&tag);
                if active_text_tag.as_deref() == Some(local) {
                    active_text_tag = None;
                }
                match local {
                    "Line" | "Curve" | "Spiral" => {
                        if let Some(g) = cur_geom.take() {
                            raw_elements.push(g);
                        }
                    }
                    "ParaCurve" | "UnsymParaCurve" => {
                        cur_para_len_in = 0.0;
                        cur_para_len_out = 0.0;
                    }
                    "ProfAlign" => {
                        if !cur_pvi_nodes.is_empty() {
                            let prof = VerticalProfile::from_nodes(
                                std::mem::take(&mut cur_prof_name),
                                std::mem::take(&mut cur_pvi_nodes),
                            )?;
                            if profiles
                                .iter()
                                .any(|p| p.name.eq_ignore_ascii_case(&prof.name))
                            {
                                return Err(AlignmentError::InconsistentGeometryError(format!(
                                    "Duplicate <ProfAlign> name '{}'",
                                    prof.name
                                )));
                            }
                            profiles.push(prof);
                        }
                        in_prof_align = false;
                    }
                    "Alignment" if in_alignment => {
                        let linear_unit = parsed_unit.ok_or_else(|| {
                            AlignmentError::MissingOrUnsupportedUnitsError(
                                "LandXML document missing required <Units><Metric|Imperial linearUnit=.../> block"
                                    .to_string(),
                            )
                        })?;
                        let raw_align = RawAlignmentBlock {
                            name: std::mem::take(&mut align_name),
                            sta_start,
                            declared_length: declared_length.take(),
                            equations: std::mem::take(&mut equations),
                            raw_elements: std::mem::take(&mut raw_elements),
                            profiles: std::mem::take(&mut profiles),
                        };
                        alignments.push(build_alignment(
                            raw_align,
                            linear_unit,
                            &dir_unit,
                            options,
                        )?);
                        in_alignment = false;
                        if stop_after_first {
                            break;
                        }
                    }
                    _ => {}
                }
            }
            Err(err) => return Err(AlignmentError::XmlParseError(err.to_string())),
            _ => {}
        }
        buf.clear();
    }

    parsed_unit.ok_or_else(|| {
        AlignmentError::MissingOrUnsupportedUnitsError(
            "LandXML document missing required <Units><Metric|Imperial linearUnit=.../> block"
                .to_string(),
        )
    })?;
    if alignments.is_empty() {
        return Err(AlignmentError::EmptyAlignmentError(
            "No <Alignment> element found in LandXML document".to_string(),
        ));
    }
    Ok(alignments)
}

/// Streaming `quick-xml` parser returning the first `LandXML 1.2` corridor alignment.
pub fn parse_landxml_str_with_options(
    xml: &str,
    options: LandXmlParseOptions,
) -> Result<LandXmlAlignment, AlignmentError> {
    parse_landxml_internal(xml, options, true).map(|mut v| v.remove(0))
}

pub fn parse_landxml_str(xml: &str) -> Result<LandXmlAlignment, AlignmentError> {
    parse_landxml_str_with_options(xml, LandXmlParseOptions::default())
}

/// Streaming `quick-xml` parser returning all `<Alignment>` blocks in a multi-alignment `LandXML 1.2` document.
pub fn parse_landxml_alignments_with_options(
    xml: &str,
    options: LandXmlParseOptions,
) -> Result<Vec<LandXmlAlignment>, AlignmentError> {
    parse_landxml_internal(xml, options, false)
}

pub fn parse_landxml_alignments(xml: &str) -> Result<Vec<LandXmlAlignment>, AlignmentError> {
    parse_landxml_alignments_with_options(xml, LandXmlParseOptions::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multi_alignment_landxml_parses_all_and_backward_compat_returns_first() {
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Units><Metric linearUnit="meter" angularUnit="radians" directionUnit="radians"/></Units>
  <Alignments>
    <Alignment name="Mainline" staStart="100.0" length="100.0">
      <CoordGeom>
        <Line dir="0.0" length="100.0"><Start>0.0 0.0</Start><End>100.0 0.0</End></Line>
      </CoordGeom>
    </Alignment>
    <Alignment name="RampA" staStart="500.0" length="50.0">
      <CoordGeom>
        <Line dir="1.5707963267948966" length="50.0"><Start>10.0 20.0</Start><End>10.0 70.0</End></Line>
      </CoordGeom>
    </Alignment>
  </Alignments>
</LandXML>"#;

        let first = parse_landxml_str(xml).unwrap();
        assert_eq!(first.name, "Mainline");

        let all = parse_landxml_alignments(xml).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "Mainline");
        assert_eq!(all[1].name, "RampA");
        assert!((all[1].sta_start - 500.0).abs() < 1e-12);
        assert!((all[1].length - 50.0).abs() < 1e-12);
    }

    #[test]
    fn c1_tangent_kink_between_elements_is_rejected() {
        // Line 1 goes North (az=0), Line 2 starts at (100,0) with 5-deg kink (0.087266 rad)
        let kink_deg = 5.0_f64.to_radians();
        let end_n = 100.0 + 100.0 * kink_deg.cos();
        let end_e = 100.0 * kink_deg.sin();
        let kinked_xml = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Units><Metric linearUnit="meter" angularUnit="radians" directionUnit="radians"/></Units>
  <Alignments>
    <Alignment name="Kinked" staStart="0.0">
      <CoordGeom>
        <Line dir="0.0" length="100.0"><Start>0.0 0.0</Start><End>100.0 0.0</End></Line>
        <Line dir="{kink_deg}" length="100.0"><Start>100.0 0.0</Start><End>{end_n} {end_e}</End></Line>
      </CoordGeom>
    </Alignment>
  </Alignments>
</LandXML>"#
        );
        let err = parse_landxml_str(&kinked_xml).unwrap_err();
        assert_eq!(err.error_code(), "InconsistentGeometryError");
    }
}
