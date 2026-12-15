use std::path::PathBuf;

use landxml_align::{AlignmentError, LandXmlAlignment, GL16_WEIGHTS};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct AlignmentBenchmark {
    label: String,
    internal_station: f64,
    signed_offset_m: f64,
    northing_m: f64,
    easting_m: f64,
    closest_northing_m: f64,
    closest_easting_m: f64,
    azimuth_rad: f64,
    region_index: usize,
    displayed_station: f64,
    design_elevation_m: f64,
    instantaneous_grade: f64,
}

#[derive(Debug, Deserialize)]
struct OracleRoot {
    alignment_benchmarks: Vec<AlignmentBenchmark>,
}

fn oracle_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("oracle")
}

fn load_corridor_and_benchmarks() -> (String, OracleRoot) {
    let dir = oracle_dir();
    if dir.join("dot_highway_sample_12.xml").exists()
        && dir.join("ncat_spcs2022_benchmarks.json").exists()
    {
        let xml = std::fs::read_to_string(dir.join("dot_highway_sample_12.xml"))
            .expect("read oracle XML");
        let json_str = std::fs::read_to_string(dir.join("ncat_spcs2022_benchmarks.json"))
            .expect("read oracle JSON");
        let root: OracleRoot = serde_json::from_str(&json_str).expect("parse oracle JSON");
        (xml, root)
    } else {
        let xml = include_str!("fixtures/sample_corridor_12.xml").to_string();
        let root: OracleRoot =
            serde_json::from_str(include_str!("fixtures/standalone_alignment_vectors.json"))
                .expect("parse standalone fixture JSON");
        (xml, root)
    }
}

#[test]
fn gauss_legendre_16_weights_sum_to_two() {
    let sum: f64 = GL16_WEIGHTS.iter().sum();
    assert!((sum - 2.0).abs() < 1e-15);
}

#[test]
fn oracle_dot_highway_sub_tenth_mm_forward_and_inverse_parity() {
    let (xml, root) = load_corridor_and_benchmarks();

    let align = LandXmlAlignment::from_xml_str(&xml).expect("parse dot_highway_sample_12.xml");
    assert_eq!(align.name, "SR-2022 Mainline");
    assert_eq!(align.elements.len(), 11);
    assert!((align.sta_start - 1000.0).abs() < 1e-12);
    assert!((align.length - 1800.0).abs() < 1e-12);
    assert!(!root.alignment_benchmarks.is_empty());

    for bm in &root.alignment_benchmarks {
        let fwd = align
            .station_offset_to_ne(bm.internal_station, bm.signed_offset_m)
            .unwrap_or_else(|e| panic!("Forward failed for {}: {e}", bm.label));

        let err_n = (fwd.northing - bm.northing_m).abs();
        let err_e = (fwd.easting - bm.easting_m).abs();
        assert!(err_n < 0.0001, "{} forward N err {err_n} m >= 0.0001 m", bm.label);
        assert!(err_e < 0.0001, "{} forward E err {err_e} m >= 0.0001 m", bm.label);
        assert!((fwd.azimuth_rad - bm.azimuth_rad).abs() < 1e-10, "{} az mismatch", bm.label);
        assert_eq!(fwd.region_index, bm.region_index, "{} region mismatch", bm.label);
        assert!((fwd.displayed_station - bm.displayed_station).abs() < 1e-9);
        assert!((fwd.design_elevation.unwrap() - bm.design_elevation_m).abs() < 0.0001);
        assert!((fwd.instantaneous_grade.unwrap() - bm.instantaneous_grade).abs() < 1e-10);
        assert!(fwd.legal_notice.contains("Sage Umbrella LLC"));
        assert!(fwd.legal_notice.contains("AS IS"));

        let inv = align
            .ne_to_station_offset(bm.northing_m, bm.easting_m)
            .unwrap_or_else(|e| panic!("Inverse failed for {}: {e}", bm.label));

        assert!((inv.internal_station - bm.internal_station).abs() < 0.0001);
        assert!((inv.signed_offset - bm.signed_offset_m).abs() < 0.0001);
        assert!((inv.closest_northing - bm.closest_northing_m).abs() < 0.0001);
        assert!((inv.closest_easting - bm.closest_easting_m).abs() < 0.0001);
        assert_eq!(inv.region_index, bm.region_index);
        assert!((inv.displayed_station - bm.displayed_station).abs() < 0.0001);
        assert!((inv.design_elevation.unwrap() - bm.design_elevation_m).abs() < 0.0001);
    }
}

#[test]
fn station_equations_gap_and_overlap_handling() {
    let (xml, _) = load_corridor_and_benchmarks();
    let align = LandXmlAlignment::from_xml_str(&xml).unwrap();

    let gap_err = align.sta_mapper.resolve_displayed_station(1525.0).unwrap_err();
    assert!(matches!(gap_err, AlignmentError::GapStationError(_)));
    assert_eq!(gap_err.error_code(), "GapStationError");

    let hits = align.sta_mapper.resolve_displayed_station(2225.0).unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!(hits[0].0, 1);
    assert!((hits[0].1 - 2175.0).abs() < 1e-9);
    assert_eq!(hits[1].0, 2);
    assert!((hits[1].1 - 2215.0).abs() < 1e-9);

    let int_r1 = align.sta_mapper.displayed_to_internal(1, 2225.0).unwrap();
    let int_r2 = align.sta_mapper.displayed_to_internal(2, 2225.0).unwrap();
    assert!((int_r1 - 2175.0).abs() < 1e-9);
    assert!((int_r2 - 2215.0).abs() < 1e-9);
}

#[test]
fn overlapping_vertical_curves_hard_fail() {
    let overlapping_xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<LandXML xmlns="http://www.landxml.org/schema/LandXML-1.2" version="1.2">
  <Units><Metric linearUnit="meter" angularUnit="radians" directionUnit="radians"/></Units>
  <Alignments>
    <Alignment name="OverlapTest" staStart="0.0" length="500.0">
      <CoordGeom>
        <Line dir="0.0" length="500.0">
          <Start>0.0 0.0</Start>
          <End>500.0 0.0</End>
        </Line>
      </CoordGeom>
      <Profile name="BadProfile">
        <ProfAlign name="BadFG">
          <PVI>0.0 100.0</PVI>
          <ParaCurve length="300.0">200.0 105.0</ParaCurve>
          <ParaCurve length="300.0">350.0 102.0</ParaCurve>
          <PVI>500.0 108.0</PVI>
        </ProfAlign>
      </Profile>
    </Alignment>
  </Alignments>
</LandXML>"#;

    let err = LandXmlAlignment::from_xml_str(overlapping_xml).unwrap_err();
    assert!(matches!(err, AlignmentError::OverlappingVerticalCurveError(_)));
    assert_eq!(err.error_code(), "OverlappingVerticalCurveError");
}
