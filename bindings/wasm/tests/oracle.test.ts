import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";

import {
  LandXmlAlignment,
  Spcs2022Engine,
  computeCombinedScale2022,
  convertNad83_2011Length,
  gridToGroundAboutPivot,
  groundToGridAboutPivot,
  projectAlignmentPointToSpcs2022,
} from "../pkg-node/civil_coords.js";

const __dirname = dirname(fileURLToPath(import.meta.url));
const oracleDir = resolve(__dirname, "../../../oracle");
const zonesCsv = readFileSync(resolve(oracleDir, "ngs_spcs2022_zones_beta.csv"), "utf8");
const benchmarks = JSON.parse(
  readFileSync(resolve(oracleDir, "ncat_spcs2022_benchmarks.json"), "utf8")
);
const externalProj = JSON.parse(
  readFileSync(resolve(oracleDir, "external_proj_ngs_cross_check.json"), "utf8")
);
const highwayXml = readFileSync(resolve(oracleDir, "dot_highway_sample_12.xml"), "utf8");

describe("civil-coords WASM oracle parity", () => {
  it("loads all 953 built-in NOAA SPCS2022 zones and matches all 392 external PROJ benchmarks", () => {
    const builtinInfos = Spcs2022Engine.builtinZones();
    expect(builtinInfos).toHaveLength(953);

    const engine = Spcs2022Engine.builtin();
    const md = engine.projectForward("MD_STATEWIDE", 39.29, -76.6125, 2020.0, "Meter");
    expect(md.zone_id).toBe("MD");
    expect(md.nsrs_status).toBe("NGS_BETA_PRE_FINAL");

    for (const bm of externalProj.benchmarks) {
      const fwd = engine.projectForward(bm.zone_code, bm.lat_deg, bm.lon_deg, bm.epoch, "Meter");
      expect(Math.abs(fwd.easting_meters - bm.proj_easting_m)).toBeLessThan(0.0001);
      expect(Math.abs(fwd.northing_meters - bm.proj_northing_m)).toBeLessThan(0.0001);
      expect(Math.abs(fwd.point_scale_k - bm.proj_point_scale_k)).toBeLessThan(1e-9);
      expect(Math.abs(fwd.convergence_deg - bm.proj_convergence_deg)).toBeLessThan(1e-9);

      const inv = engine.projectInverse(
        bm.zone_code,
        fwd.easting_meters,
        fwd.northing_meters,
        bm.epoch,
        "Meter"
      );
      expect(Math.abs(inv.lat_deg - bm.lat_deg)).toBeLessThan(1e-11);
      let dLon = Math.abs(inv.lon_deg - bm.lon_deg);
      if (dLon > 180) dLon = Math.abs(360 - dLon);
      expect(dLon).toBeLessThan(1e-11);
    }
  });

  it("matches all Phase 1 SPCS2022 oracle benchmarks within < 0.0001 m and < 1e-11 deg", () => {
    const engine = Spcs2022Engine.fromCsv(zonesCsv);
    expect(engine.zoneIds()).toHaveLength(9);

    for (const bm of benchmarks.geodetic_benchmarks) {
      const fwd = engine.projectForward(bm.zone_id, bm.lat_deg, bm.lon_deg, bm.epoch, "Meter");
      expect(Math.abs(fwd.easting_meters - bm.easting_m)).toBeLessThan(0.0001);
      expect(Math.abs(fwd.northing_meters - bm.northing_m)).toBeLessThan(0.0001);
      expect(Math.abs(fwd.point_scale_k - bm.point_scale_k)).toBeLessThan(1e-11);
      expect(Math.abs(fwd.convergence_deg - bm.convergence_deg)).toBeLessThan(1e-10);
      expect(fwd.nsrs_status).toBe("NGS_BETA_PRE_FINAL");
      expect(fwd.parameter_table_version).toBe(benchmarks.table_version);
      expect(fwd.legal_notice).toContain("Sage Umbrella LLC");
      expect(fwd.legal_notice).toContain("AS IS");

      const inv = engine.projectInverse(
        bm.zone_id,
        fwd.easting_meters,
        fwd.northing_meters,
        bm.epoch,
        "Meter"
      );
      expect(Math.abs(inv.lat_deg - bm.lat_deg)).toBeLessThan(1e-11);
      expect(Math.abs(inv.lon_deg - bm.lon_deg)).toBeLessThan(1e-11);
      expect(inv.nsrs_status).toBe("NGS_BETA_PRE_FINAL");

      const csf = computeCombinedScale2022(
        engine,
        bm.zone_id,
        bm.lat_deg,
        bm.lon_deg,
        bm.epoch,
        bm.height_ref
      );
      expect(Math.abs(csf.combined_scale_factor - bm.combined_scale_factor)).toBeLessThan(1e-12);
      expect(Math.abs(csf.gaussian_radius_m - bm.gaussian_radius_m)).toBeLessThan(1e-6);

      const gnd = gridToGroundAboutPivot(
        fwd.northing_meters,
        fwd.easting_meters,
        bm.pivot_test.pivot_grid_n,
        bm.pivot_test.pivot_grid_e,
        csf.combined_scale_factor
      );
      expect(Math.abs(gnd.northing - bm.pivot_test.ground_n)).toBeLessThan(0.0001);
      expect(Math.abs(gnd.easting - bm.pivot_test.ground_e)).toBeLessThan(0.0001);

      const rt = groundToGridAboutPivot(
        gnd.northing,
        gnd.easting,
        bm.pivot_test.pivot_grid_n,
        bm.pivot_test.pivot_grid_e,
        csf.combined_scale_factor
      );
      expect(Math.abs(rt.northing - fwd.northing_meters)).toBeLessThan(1e-10);
      expect(Math.abs(rt.easting - fwd.easting_meters)).toBeLessThan(1e-10);
    }
  });

  it("matches all LandXML 1.2 oracle benchmarks and CAD hardening features", () => {
    const align = LandXmlAlignment.fromXml(highwayXml);
    const summary = align.summary();
    expect(summary.name).toBe("SR-2022 Mainline");
    expect(summary.linear_unit).toBe("Meter");
    expect(summary.elements).toHaveLength(11);

    for (const bm of benchmarks.alignment_benchmarks) {
      const fwd = align.stationOffsetToNe(bm.internal_station, bm.signed_offset_m);
      expect(Math.abs(fwd.northing - bm.northing_m)).toBeLessThan(0.0001);
      expect(Math.abs(fwd.easting - bm.easting_m)).toBeLessThan(0.0001);
      expect(fwd.region_index).toBe(bm.region_index);
      expect(Math.abs(fwd.displayed_station - bm.displayed_station)).toBeLessThan(0.0001);
      expect(Math.abs((fwd.design_elevation ?? 0) - bm.design_elevation_m)).toBeLessThan(0.0001);

      const inv = align.neToStationOffset(bm.northing_m, bm.easting_m);
      expect(Math.abs(inv.internal_station - bm.internal_station)).toBeLessThan(0.0001);
      expect(Math.abs(inv.signed_offset - bm.signed_offset_m)).toBeLessThan(0.0001);
      expect(Math.abs(inv.closest_northing - bm.closest_northing_m)).toBeLessThan(0.0001);
      expect(Math.abs(inv.closest_easting - bm.closest_easting_m)).toBeLessThan(0.0001);
      expect(inv.region_index).toBe(bm.region_index);
    }

    // Multi-profile + UnsymParaCurve + USSurveyFoot bridge guard
    const engine = Spcs2022Engine.builtin();
    const sftXml = `<?xml version="1.0" encoding="UTF-8"?>
<LandXML version="1.2">
  <Units><Imperial linearUnit="USSurveyFoot" directionUnit="radians"/></Units>
  <Alignments><Alignment name="LegacySft" staStart="0.0">
    <CoordGeom><Line><Start>900000.0 2700000.0</Start><End>900500.0 2700000.0</End></Line></CoordGeom>
    <Profile><ProfAlign name="EG"><PVI>0.0 100.0</PVI><PVI>500.0 105.0</PVI></ProfAlign></Profile>
    <Profile><ProfAlign name="FG"><PVI>0.0 100.0</PVI><UnsymParaCurve lengthIn="100.0" lengthOut="200.0">300.0 109.0</UnsymParaCurve><PVI>500.0 106.0</PVI></ProfAlign></Profile>
  </Alignment></Alignments>
</LandXML>`;
    const sftAlign = new LandXmlAlignment(sftXml);
    expect(sftAlign.profileNames()).toEqual(["EG", "FG"]);
    expect(sftAlign.stationOffsetToNeOnProfile(300, 0, "EG").design_elevation).toBeCloseTo(103.0, 6);
    expect(sftAlign.stationOffsetToNeOnProfile(300, 0, "FG").design_elevation).toBeCloseTo(107.5, 6);

    try {
      projectAlignmentPointToSpcs2022(engine, "MD", sftAlign, 100, 0, 2020.0);
      expect.unreachable("Should have thrown UnsupportedUnitInSPCS2022Error");
    } catch (err: any) {
      expect(err.name).toBe("UnsupportedUnitInSPCS2022Error");
      expect(err.code).toBe("UnsupportedUnitInSPCS2022Error");
    }
  });

  it("enforces deterministic domain error names and codes", () => {
    const engine = new Spcs2022Engine(zonesCsv);

    try {
      engine.projectForward("CO_N", 40.25, -105.5, 2020.0, "UsSurveyFoot");
      expect.unreachable("Should have thrown UnsupportedUnitInSPCS2022Error");
    } catch (err: any) {
      expect(err.name).toBe("UnsupportedUnitInSPCS2022Error");
      expect(err.code).toBe("UnsupportedUnitInSPCS2022Error");
    }

    try {
      engine.projectForward("CO_N", 40.25, -105.5, undefined, "Meter");
      expect.unreachable("Should have thrown MissingCoordinateEpochError");
    } catch (err: any) {
      expect(err.name).toBe("MissingCoordinateEpochError");
      expect(err.code).toBe("MissingCoordinateEpochError");
    }

    const align = new LandXmlAlignment(highwayXml);
    try {
      align.resolveDisplayedStation(1525.0);
      expect.unreachable("Should have thrown GapStationError");
    } catch (err: any) {
      expect(err.name).toBe("GapStationError");
      expect(err.code).toBe("GapStationError");
    }

    const sftInM = convertNad83_2011Length(1.0, "UsSurveyFoot", "Meter");
    expect(Math.abs(sftInM - 1200.0 / 3937.0)).toBeLessThan(1e-15);
  });
});
