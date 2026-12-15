import json
import math
import os
from pathlib import Path

import pytest
import civil_coords

ORACLE_DIR = Path(
    os.environ.get("CIVIL_COORDS_ORACLE_DIR")
    or str(Path(__file__).resolve().parents[3] / "oracle")
)
ZONES_CSV = (ORACLE_DIR / "ngs_spcs2022_zones_beta.csv").read_text(encoding="utf-8")
BENCHMARKS = json.loads((ORACLE_DIR / "ncat_spcs2022_benchmarks.json").read_text(encoding="utf-8"))
EXTERNAL_PROJ = json.loads((ORACLE_DIR / "external_proj_ngs_cross_check.json").read_text(encoding="utf-8"))
HIGHWAY_XML = (ORACLE_DIR / "dot_highway_sample_12.xml").read_text(encoding="utf-8")


def test_builtin_953_zones_and_external_proj_oracle() -> None:
    engine = civil_coords.Spcs2022Engine.builtin()
    assert len(engine.zone_ids()) == 953

    md = engine.project_forward("MD_STATEWIDE", 39.29, -76.6125, 2020.0, "Meter")
    assert md.zone_id == "MD"
    assert md.nsrs_status == "NGS_BETA_PRE_FINAL"

    for bm in EXTERNAL_PROJ["benchmarks"]:
        fwd = engine.project_forward(
            bm["zone_code"], bm["lat_deg"], bm["lon_deg"], bm["epoch"], "Meter"
        )
        assert abs(fwd.easting_meters - bm["proj_easting_m"]) < 0.0001
        assert abs(fwd.northing_meters - bm["proj_northing_m"]) < 0.0001
        assert abs(fwd.point_scale_k - bm["proj_point_scale_k"]) < 1e-9
        assert abs(fwd.convergence_deg - bm["proj_convergence_deg"]) < 1e-9

        inv = engine.project_inverse(
            bm["zone_code"], fwd.easting_meters, fwd.northing_meters, bm["epoch"], "Meter"
        )
        assert abs(inv.lat_deg - bm["lat_deg"]) < 1e-11
        d_lon = abs(inv.lon_deg - bm["lon_deg"])
        if d_lon > 180.0:
            d_lon = abs(360.0 - d_lon)
        assert d_lon < 1e-11


def test_spcs2022_oracle_sub_tenth_mm_parity() -> None:
    engine = civil_coords.Spcs2022Engine.from_csv(ZONES_CSV)
    assert len(engine.zone_ids()) == 9

    for bm in BENCHMARKS["geodetic_benchmarks"]:
        fwd = engine.project_forward(bm["zone_id"], bm["lat_deg"], bm["lon_deg"], bm["epoch"], "Meter")
        assert abs(fwd.easting_meters - bm["easting_m"]) < 0.0001
        assert abs(fwd.northing_meters - bm["northing_m"]) < 0.0001
        assert abs(fwd.point_scale_k - bm["point_scale_k"]) < 1e-11
        assert abs(fwd.convergence_deg - bm["convergence_deg"]) < 1e-10
        assert fwd.nsrs_status == "NGS_BETA_PRE_FINAL"
        assert fwd.parameter_table_version == BENCHMARKS["table_version"]
        assert "Sage Umbrella LLC" in fwd.legal_notice
        assert "AS IS" in fwd.legal_notice

        inv = engine.project_inverse(
            bm["zone_id"], fwd.easting_meters, fwd.northing_meters, bm["epoch"], "Meter"
        )
        assert abs(inv.lat_deg - bm["lat_deg"]) < 1e-11
        assert abs(inv.lon_deg - bm["lon_deg"]) < 1e-11
        assert inv.nsrs_status == "NGS_BETA_PRE_FINAL"

        csf = civil_coords.compute_combined_scale_2022(
            engine, bm["zone_id"], bm["lat_deg"], bm["lon_deg"], bm["epoch"], bm["height_ref"]
        )
        assert abs(csf.combined_scale_factor - bm["combined_scale_factor"]) < 1e-12
        assert abs(csf.gaussian_radius_m - bm["gaussian_radius_m"]) < 1e-6
        assert csf.nsrs_status == "NGS_BETA_PRE_FINAL"

        gnd_n, gnd_e = civil_coords.grid_to_ground_about_pivot(
            fwd.northing_meters,
            fwd.easting_meters,
            bm["pivot_test"]["pivot_grid_n"],
            bm["pivot_test"]["pivot_grid_e"],
            csf.combined_scale_factor,
        )
        assert abs(gnd_n - bm["pivot_test"]["ground_n"]) < 0.0001
        assert abs(gnd_e - bm["pivot_test"]["ground_e"]) < 0.0001


def test_landxml_oracle_and_cad_hardening() -> None:
    align = civil_coords.LandXmlAlignment.from_xml(HIGHWAY_XML)
    assert align.name == "SR-2022 Mainline"
    assert align.linear_unit == "Meter"
    assert align.element_count == 11

    for bm in BENCHMARKS["alignment_benchmarks"]:
        fwd = align.station_offset_to_ne(bm["internal_station"], bm["signed_offset_m"])
        assert abs(fwd.northing - bm["northing_m"]) < 0.0001
        assert abs(fwd.easting - bm["easting_m"]) < 0.0001
        assert fwd.region_index == bm["region_index"]
        assert abs(fwd.displayed_station - bm["displayed_station"]) < 0.0001
        assert fwd.design_elevation is not None
        assert abs(fwd.design_elevation - bm["design_elevation_m"]) < 0.0001

        inv = align.ne_to_station_offset(bm["northing_m"], bm["easting_m"])
        assert abs(inv.internal_station - bm["internal_station"]) < 0.0001
        assert abs(inv.signed_offset - bm["signed_offset_m"]) < 0.0001
        assert abs(inv.closest_northing - bm["closest_northing_m"]) < 0.0001
        assert abs(inv.closest_easting - bm["closest_easting_m"]) < 0.0001
        assert inv.region_index == bm["region_index"]

    engine = civil_coords.Spcs2022Engine.builtin()
    sft_xml = """<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Units><Imperial linearUnit="USSurveyFoot" directionUnit="radians"/></Units>
  <Alignments><Alignment name="LegacySft" staStart="0.0">
    <CoordGeom><Line><Start>900000.0 2700000.0</Start><End>900500.0 2700000.0</End></Line></CoordGeom>
    <Profile><ProfAlign name="EG"><PVI>0.0 100.0</PVI><PVI>500.0 105.0</PVI></ProfAlign></Profile>
    <Profile><ProfAlign name="FG"><PVI>0.0 100.0</PVI><UnsymParaCurve lengthIn="100.0" lengthOut="200.0">300.0 109.0</UnsymParaCurve><PVI>500.0 106.0</PVI></ProfAlign></Profile>
  </Alignment></Alignments>
</LandXML>"""
    sft_align = civil_coords.LandXmlAlignment(sft_xml)
    assert sft_align.profile_names() == ["EG", "FG"]
    assert abs((sft_align.station_offset_to_ne_on_profile(300.0, 0.0, "FG").design_elevation or 0) - 107.5) < 1e-6

    with pytest.raises(civil_coords.UnsupportedUnitInSPCS2022Error):
        civil_coords.project_alignment_point_to_spcs2022(engine, "MD", sft_align, 100.0, 0.0, 2020.0)


def test_hard_fail_python_valueerror_subclasses_and_license_pinning() -> None:
    assert issubclass(civil_coords.UnsupportedUnitInSPCS2022Error, ValueError)
    assert issubclass(civil_coords.MissingCoordinateEpochError, ValueError)
    assert issubclass(civil_coords.OverlappingVerticalCurveError, ValueError)
    assert issubclass(civil_coords.MissingOrUnsupportedUnitsError, ValueError)
    assert issubclass(civil_coords.DiscontinuousCoordGeomError, ValueError)
    assert issubclass(civil_coords.ProfileNotFoundError, ValueError)
    assert len(civil_coords.SAGE_UMBRELLA_PROD_OEM_PUBKEY) == 32

    engine = civil_coords.Spcs2022Engine(ZONES_CSV)
    with pytest.raises(civil_coords.UnsupportedUnitInSPCS2022Error):
        engine.project_forward("CO_N", 40.25, -105.5, 2020.0, "UsSurveyFoot")

    with pytest.raises(civil_coords.MissingCoordinateEpochError):
        engine.project_forward("CO_N", 40.25, -105.5, None, "Meter")

    with pytest.raises(civil_coords.MissingCoordinateEpochError):
        engine.project_forward("CO_N", 40.25, -105.5, math.nan, "Meter")

    with pytest.raises(civil_coords.LicenseVerificationError):
        civil_coords.verify_oem_license("CIVIL-OEM-v1.invalid.sig", 1796240000)

    sft_m = civil_coords.convert_nad83_2011_length(1.0, "UsSurveyFoot", "Meter")
    assert abs(sft_m - 1200.0 / 3937.0) < 1e-15
