#!/usr/bin/env python3
"""
Dev-only external ground-truth generator using PROJ (via pyproj).
Never imported by civil_coords at runtime.
Generates oracle/external_proj_ngs_cross_check.json across >= 80 SPCS2022 zones
covering all 56 jurisdictions and 25+ HOM skew-azimuth zones (including all AK/HI OMC).
"""

from __future__ import annotations

import csv
import json
import math
import re
import urllib.request
from pathlib import Path

import pyproj

COORDS_URL = "https://beta.ngs.noaa.gov/SPCS/json_data/coordinates.json"
DMS_RE = re.compile(r"^([+-]?\d+)°(\d+)'(?:(\d+(?:\.\d+)?)\")?([NSEW])?$")


def parse_dms_deg(raw: str) -> float:
    m = DMS_RE.match(raw.strip())
    if not m:
        raise ValueError(f"Unrecognized DMS coordinate: {raw!r}")
    neg = m.group(1).startswith("-") or m.group(4) in ("S", "W")
    deg = abs(int(m.group(1))) + int(m.group(2)) / 60.0 + (float(m.group(3)) / 3600.0 if m.group(3) else 0.0)
    return -deg if neg else deg


def build_proj(z: dict[str, str]) -> tuple[pyproj.Proj, str]:
    pt = z["proj_type"]
    lat0 = z["lat_0_deg"]
    lon0 = z["lon_0_deg"]
    k0 = z["k_0"]
    fe = z["false_easting_m"]
    fn = z["false_northing_m"]
    ac = z["alpha_c_deg"]

    if pt == "LCC":
        proj_str = f"+proj=lcc +lat_1={lat0} +lat_0={lat0} +lon_0={lon0} +k_0={k0} +x_0={fe} +y_0={fn} +ellps=GRS80 +units=m +no_defs"
    elif pt == "TM":
        proj_str = f"+proj=tmerc +lat_0={lat0} +lon_0={lon0} +k_0={k0} +x_0={fe} +y_0={fn} +ellps=GRS80 +units=m +no_defs"
    elif pt == "HOM":
        proj_str = f"+proj=omerc +lat_0={lat0} +lonc={lon0} +alpha={ac} +gamma={ac} +k={k0} +x_0={fe} +y_0={fn} +ellps=GRS80 +units=m +no_defs"
    else:
        raise ValueError(f"Unsupported proj_type {pt}")
    return pyproj.Proj(proj_str), proj_str


def main() -> None:
    repo = Path(__file__).resolve().parents[1]
    zones_csv = repo / "oracle" / "ngs_spcs2022_zones_full.csv"
    with zones_csv.open("r", encoding="utf-8") as f:
        zones = list(csv.DictReader(f))

    coords_raw = json.loads(urllib.request.urlopen(COORDS_URL, timeout=30).read().decode("utf-8"))
    coords_by_code = {c["Zone code"].strip(): c for c in coords_raw}

    # Check PROJ meridian_convergence sign convention against NOAA NGS Baltimore (MD 240001)
    md_zone = next(z for z in zones if z["zone_id"] == "MD")
    md_proj, _ = build_proj(md_zone)
    md_c = coords_by_code["240001"]
    md_lat = parse_dms_deg(md_c["Latitude"])
    md_lon = float(md_c["Longitude west (deg)"])
    md_factors = md_proj.get_factors(md_lon, md_lat)
    ngs_md_conv = parse_dms_deg(md_c["Convergence angle"])
    if abs(md_factors.meridian_convergence - ngs_md_conv) < 1e-4:
        conv_sign = 1.0
    elif abs(-md_factors.meridian_convergence - ngs_md_conv) < 1e-4:
        conv_sign = -1.0
    else:
        raise RuntimeError(
            f"Unexpected convergence mismatch on MD: proj={md_factors.meridian_convergence}, ngs={ngs_md_conv}"
        )
    print(f"PROJ version: {pyproj.__proj_version__}, MD convergence sign factor vs NGS: {conv_sign:+.0f}")

    # Select diverse zones:
    selected_codes: set[str] = set()
    # 1. One representative zone for every 2-digit jurisdiction prefix (all 56+ jurisdictions),
    #    preferring Statewide or named highlights.
    by_prefix: dict[str, list[dict[str, str]]] = {}
    for z in zones:
        by_prefix.setdefault(z["zone_code"][:2], []).append(z)

    priority_ids = {"GULF", "MD", "AZ_C", "CA", "TX", "NC", "NJ", "CO_N", "ID_C", "UT_BRAL", "AK_SE", "HI", "AS", "PRVI", "GUMP"}
    for z in zones:
        if z["zone_id"] in priority_ids:
            selected_codes.add(z["zone_code"])
    for prefix, group in sorted(by_prefix.items()):
        if not any(z["zone_code"] in selected_codes for z in group):
            statewide = [z for z in group if z["zone_type"] == "Statewide"]
            pick = statewide[0] if statewide else group[0]
            selected_codes.add(pick["zone_code"])

    # 2. All Alaska & Hawaii OMC zones + additional diverse continental HOM zones across skew azimuths
    om_zones = [z for z in zones if z["proj_type"] == "HOM"]
    for z in om_zones:
        if z["zone_id"].startswith("AK") or z["zone_id"].startswith("HI"):
            selected_codes.add(z["zone_code"])
    for z in om_zones:
        if len([c for c in selected_codes if next(x for x in zones if x["zone_code"] == c)["proj_type"] == "HOM"]) >= 30:
            break
        selected_codes.add(z["zone_code"])

    selected = [z for z in zones if z["zone_code"] in selected_codes]
    print(
        f"Selected {len(selected)} zones: "
        f"LCC={sum(1 for z in selected if z['proj_type']=='LCC')}, "
        f"TM={sum(1 for z in selected if z['proj_type']=='TM')}, "
        f"HOM={sum(1 for z in selected if z['proj_type']=='HOM')}"
    )

    benchmarks = []
    for z in selected:
        p, proj_str = build_proj(z)
        lat0 = float(z["lat_0_deg"])
        lon0 = float(z["lon_0_deg"])

        test_pts = [
            ("center", lat0, lon0),
            ("off_axis_ne", lat0 + 0.5, lon0 + 0.5),
            ("off_axis_sw", lat0 - 0.5, lon0 - 0.5),
        ]
        ngs_c = coords_by_code.get(z["zone_code"])
        if ngs_c:
            nlat = parse_dms_deg(ngs_c["Latitude"])
            lon_e = parse_dms_deg(ngs_c["Longitude east"])
            nlon = lon_e - 360.0 if lon_e > 180.0 else lon_e
            test_pts.append((f"ngs_{ngs_c['Point name']}", nlat, nlon))

        for pt_label, lat_deg, lon_deg in test_pts:
            e_m, n_m = p(lon_deg, lat_deg)
            inv_lon, inv_lat = p(e_m, n_m, inverse=True)
            assert abs(inv_lat - lat_deg) < 1e-11
            assert abs(((inv_lon - lon_deg + 180.0) % 360.0) - 180.0) < 1e-11

            fac = p.get_factors(lon_deg, lat_deg)
            k_val = float(fac.meridional_scale)
            conv_deg = float(conv_sign * fac.meridian_convergence)

            # Sanity-check against NOAA NGS coordinates.json on the NGS point
            if pt_label.startswith("ngs_") and ngs_c:
                ngs_e = float(ngs_c["Easting (m)"].replace(",", ""))
                ngs_n = float(ngs_c["Northing (m)"].replace(",", ""))
                ngs_k = float(ngs_c["Point scale factor"])
                assert abs(e_m - ngs_e) < 0.0011, f"PROJ vs NGS E mismatch on {z['zone_id']}: {e_m} vs {ngs_e}"
                assert abs(n_m - ngs_n) < 0.0011, f"PROJ vs NGS N mismatch on {z['zone_id']}: {n_m} vs {ngs_n}"
                assert abs(k_val - ngs_k) < 5e-8, f"PROJ vs NGS k mismatch on {z['zone_id']}: {k_val} vs {ngs_k}"

            benchmarks.append({
                "zone_code": z["zone_code"],
                "zone_id": z["zone_id"],
                "trf": z["trf"],
                "proj_type": z["proj_type"],
                "point_label": pt_label,
                "lat_deg": lat_deg,
                "lon_deg": lon_deg,
                "epoch": 2020.0,
                "proj_easting_m": e_m,
                "proj_northing_m": n_m,
                "proj_point_scale_k": k_val,
                "proj_convergence_deg": conv_deg,
                "proj_string": proj_str,
            })

    out = {
        "schema_version": "2.0.0",
        "generator": f"pyproj {pyproj.__version__} / PROJ {pyproj.__proj_version__}",
        "zone_count": len(selected),
        "benchmark_count": len(benchmarks),
        "benchmarks": benchmarks,
    }
    out_path = repo / "oracle" / "external_proj_ngs_cross_check.json"
    out_path.write_text(json.dumps(out, indent=2) + "\n", encoding="utf-8")
    print(f"Wrote {len(benchmarks)} external PROJ benchmarks across {len(selected)} zones to {out_path}.")


if __name__ == "__main__":
    main()
