use std::f64::consts::FRAC_PI_2;

use landxml_align::{
    AlignmentError, LandXmlAlignment, LandXmlLinearUnit, LandXmlParseOptions,
};

#[test]
fn explicit_units_enforcement_and_spcs2022_guard() {
    // Missing <Units> MUST hard-fail with MissingOrUnsupportedUnitsError
    let no_units_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Alignments><Alignment name="NoUnits" staStart="0.0" length="100.0">
    <CoordGeom><Line dir="0.0" length="100.0"><Start>0.0 0.0</Start><End>100.0 0.0</End></Line></CoordGeom>
  </Alignment></Alignments>
</LandXML>"#;
    let err = LandXmlAlignment::from_xml_str(no_units_xml).unwrap_err();
    assert_eq!(err.error_code(), "MissingOrUnsupportedUnitsError");

    // Unrecognized unit MUST hard-fail
    let bad_unit_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Units><Imperial linearUnit="mile"/></Units>
  <Alignments><Alignment name="BadUnit" staStart="0.0" length="100.0">
    <CoordGeom><Line dir="0.0" length="100.0"><Start>0.0 0.0</Start><End>100.0 0.0</End></Line></CoordGeom>
  </Alignment></Alignments>
</LandXML>"#;
    let err2 = LandXmlAlignment::from_xml_str(bad_unit_xml).unwrap_err();
    assert_eq!(err2.error_code(), "MissingOrUnsupportedUnitsError");

    // USSurveyFoot parses natively in legacy authored space, but rejects direct SPCS2022 mixing
    let sft_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Units><Imperial linearUnit="USSurveyFoot" angularUnit="radians" directionUnit="radians"/></Units>
  <Alignments><Alignment name="LegacyDOT" staStart="100.0" length="200.0">
    <CoordGeom><Line><Start>1000.0 2000.0</Start><End>1200.0 2000.0</End></Line></CoordGeom>
  </Alignment></Alignments>
</LandXML>"#;
    let align = LandXmlAlignment::from_xml_str(sft_xml).unwrap();
    assert_eq!(align.linear_unit, LandXmlLinearUnit::UsSurveyFoot);
    assert!((align.length - 200.0).abs() < 1e-12);
    let pt = align.station_offset_to_ne(150.0, 25.0).unwrap();
    assert!((pt.northing - 1050.0).abs() < 1e-10);
    assert!((pt.easting - 2025.0).abs() < 1e-10);
    let spcs_err = align.ensure_spcs2022_compatible().unwrap_err();
    assert_eq!(spcs_err.error_code(), "UnsupportedUnitInSPCS2022Error");

    // InternationalFoot is compatible with SPCS2022
    let ift_xml = sft_xml.replace("USSurveyFoot", "internationalFoot");
    let ift_align = LandXmlAlignment::from_xml_str(&ift_xml).unwrap();
    assert_eq!(ift_align.linear_unit, LandXmlLinearUnit::InternationalFoot);
    ift_align.ensure_spcs2022_compatible().unwrap();
}

#[test]
fn attribute_sparse_line_and_curve_derivation() {
    // Civil 3D / OpenRoads style XML omitting dir, dirStart, dirEnd, length, and radius on Curve
    // Line North 100m -> 90-deg CW quarter circle R=200m (Center at 100, 200 -> End at 300, 200)
    let sparse_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Units><Metric linearUnit="meter" angularUnit="radians" directionUnit="radians"/></Units>
  <Alignments>
    <Alignment name="SparseCAD" staStart="0.0">
      <CoordGeom>
        <Line>
          <Start>0.0 0.0</Start>
          <End>100.0 0.0</End>
        </Line>
        <Curve rot="cw">
          <Start>100.0 0.0</Start>
          <Center>100.0 200.0</Center>
          <End>300.0 200.0</End>
        </Curve>
      </CoordGeom>
    </Alignment>
  </Alignments>
</LandXML>"#;

    let align = LandXmlAlignment::from_xml_str(sparse_xml).unwrap();
    let expected_arc_len = 200.0 * FRAC_PI_2;
    assert!((align.length - (100.0 + expected_arc_len)).abs() < 1e-9);

    // Midpoint of quarter-circle (45 deg): N = 100 + 200*sin(45), E = 200 - 200*cos(45)
    let mid_sta = 100.0 + 0.5 * expected_arc_len;
    let mid = align.station_offset_to_ne(mid_sta, 0.0).unwrap();
    let s45 = std::f64::consts::FRAC_PI_4.sin();
    assert!((mid.northing - (100.0 + 200.0 * s45)).abs() < 1e-9);
    assert!((mid.easting - (200.0 - 200.0 * s45)).abs() < 1e-9);

    let inv = align.ne_to_station_offset(mid.northing, mid.easting).unwrap();
    assert!((inv.internal_station - mid_sta).abs() < 1e-9);
    assert!(inv.signed_offset.abs() < 1e-9);
}

#[test]
fn named_multi_profile_isolation_and_unsym_paracurve() {
    // Two isolated <ProfAlign> profiles + asymmetric parabolic curve (L1=100, L2=200 at sta=300)
    // g1 = +0.03, g2 = -0.015 => e_mid = ((-0.015 - 0.03)*100*200) / (2*300) = -1.5 m
    let multi_prof_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Units><Metric linearUnit="meter" angularUnit="radians" directionUnit="radians"/></Units>
  <Alignments>
    <Alignment name="MultiProfCorridor" staStart="0.0" length="700.0">
      <CoordGeom>
        <Line dir="0.0" length="700.0">
          <Start>0.0 0.0</Start>
          <End>700.0 0.0</End>
        </Line>
      </CoordGeom>
      <Profile name="ExistingProfile">
        <ProfAlign name="ExistingGround">
          <PVI>0.0 100.0</PVI>
          <PVI>700.0 107.0</PVI>
        </ProfAlign>
      </Profile>
      <Profile name="DesignProfile">
        <ProfAlign name="DesignFinishedGrade">
          <PVI>0.0 100.0</PVI>
          <UnsymParaCurve lengthIn="100.0" lengthOut="200.0">300.0 109.0</UnsymParaCurve>
          <PVI>700.0 103.0</PVI>
        </ProfAlign>
      </Profile>
    </Alignment>
  </Alignments>
</LandXML>"#;

    let align = LandXmlAlignment::from_xml_str(multi_prof_xml).unwrap();
    assert_eq!(
        align.profile_names(),
        vec!["ExistingGround", "DesignFinishedGrade"]
    );

    // Default profile is first ("ExistingGround"): straight 1% grade -> at sta=300, z=103.0
    let eg_pt = align.station_offset_to_ne(300.0, 0.0).unwrap();
    assert_eq!(eg_pt.profile_name.as_deref(), Some("ExistingGround"));
    assert!((eg_pt.design_elevation.unwrap() - 103.0).abs() < 1e-10);
    assert!((eg_pt.instantaneous_grade.unwrap() - 0.01).abs() < 1e-12);

    // Explicit DesignFinishedGrade at PVI sta=300: z = 109.0 + (-1.5) = 107.5
    let fg_pvi = align
        .station_offset_to_ne_on_profile(300.0, 0.0, "DesignFinishedGrade")
        .unwrap();
    assert_eq!(fg_pvi.profile_name.as_deref(), Some("DesignFinishedGrade"));
    assert!((fg_pvi.design_elevation.unwrap() - 107.5).abs() < 1e-10);
    // Grade at PVI = (g1*L1 + g2*L2)/(L1+L2) = (0.03*100 - 0.015*200)/300 = 0.0 (exact crest high point!)
    assert!(fg_pvi.instantaneous_grade.unwrap().abs() < 1e-12);

    // C1 grade continuity across PVI boundary (sta 299.999 vs 300.001)
    let fg_align = align.with_profile("DesignFinishedGrade").unwrap();
    let left = fg_align.station_offset_to_ne(299.999, 0.0).unwrap();
    let right = fg_align.station_offset_to_ne(300.001, 0.0).unwrap();
    assert!((left.design_elevation.unwrap() - right.design_elevation.unwrap()).abs() < 1e-7);
    assert!((left.instantaneous_grade.unwrap() - right.instantaneous_grade.unwrap()).abs() < 1e-6);

    // Nonexistent profile MUST hard-fail with ProfileNotFoundError
    let missing_err = align
        .station_offset_to_ne_on_profile(300.0, 0.0, "BogusProfile")
        .unwrap_err();
    assert_eq!(missing_err.error_code(), "ProfileNotFoundError");
}

#[test]
fn discontinuous_coordgeom_hard_fail_and_tolerance_override() {
    // 5 mm gap between Line 1 End (100.0, 0.0) and Line 2 Start (100.005, 0.0)
    let gapped_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Units><Metric linearUnit="meter" angularUnit="radians" directionUnit="radians"/></Units>
  <Alignments><Alignment name="BrokenCAD" staStart="0.0">
    <CoordGeom>
      <Line dir="0.0" length="100.0"><Start>0.0 0.0</Start><End>100.0 0.0</End></Line>
      <Line dir="0.0" length="100.0"><Start>100.005 0.0</Start><End>200.005 0.0</End></Line>
    </CoordGeom>
  </Alignment></Alignments>
</LandXML>"#;

    let err = LandXmlAlignment::from_xml_str(gapped_xml).unwrap_err();
    assert_eq!(err.error_code(), "DiscontinuousCoordGeomError");
    match err {
        AlignmentError::DiscontinuousCoordGeomError {
            element_index,
            gap_distance,
            ..
        } => {
            assert_eq!(element_index, 1);
            assert!((gap_distance - 0.005).abs() < 1e-9);
        }
        other => panic!("Unexpected error: {other:?}"),
    }

    // Configurable tolerance (e.g. 0.01 m) absorbs the 5 mm CAD export rounding cleanly
    let ok = LandXmlAlignment::from_xml_str_with_options(
        gapped_xml,
        LandXmlParseOptions {
            continuity_tolerance_meters: 0.01,
        },
    )
    .unwrap();
    assert_eq!(ok.elements.len(), 2);
}
