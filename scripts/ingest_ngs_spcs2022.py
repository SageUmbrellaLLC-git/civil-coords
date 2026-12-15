#!/usr/bin/env python3
"""
Ingests the official public NOAA NGS SPCS2022 beta zone parameter definitions
from https://beta.ngs.noaa.gov/SPCS/json_data/zoneDefinitions.json into:
  - crates/civil-geodesy/data/ngs_spcs2022_zones.csv
  - oracle/ngs_spcs2022_zones_full.csv
"""

from __future__ import annotations

import csv
import json
import re
import urllib.request
from decimal import Decimal, getcontext
from pathlib import Path

getcontext().prec = 50

ZONE_DEFS_URL = "https://beta.ngs.noaa.gov/SPCS/json_data/zoneDefinitions.json"
TABLE_VERSION = "NGS-SPCS2022-BETA-2026-03"
DMS_RE = re.compile(r"^([+-]?\d+)°(\d+)'(?:(\d+(?:\.\d+)?)\")?([NSEW])?$")

PROJ_TYPE_MAP = {
    "LC1": "LCC",
    "TM": "TM",
    "OMC": "HOM",
}


def parse_dms_deg(raw: str) -> Decimal:
    m = DMS_RE.match(raw.strip())
    if not m:
        raise ValueError(f"Unrecognized DMS coordinate string: {raw!r}")
    deg_i = int(m.group(1))
    neg = m.group(1).startswith("-") or m.group(4) in ("S", "W")
    minutes = Decimal(int(m.group(2))) / Decimal(60)
    seconds = Decimal(m.group(3)) / Decimal(3600) if m.group(3) else Decimal(0)
    val = Decimal(abs(deg_i)) + minutes + seconds
    return -val if neg else val


def fmt_dec(val: Decimal) -> str:
    s = format(val.quantize(Decimal("1.000000000000")).normalize(), "f")
    if "." not in s:
        s += ".0"
    return s


def main() -> None:
    repo = Path(__file__).resolve().parents[1]
    raw_bytes = urllib.request.urlopen(ZONE_DEFS_URL, timeout=30).read()
    records = json.loads(raw_bytes.decode("utf-8"))

    rows = []
    for rec in records:
        proj_raw = rec["Proj type"].strip()
        if proj_raw not in PROJ_TYPE_MAP:
            raise ValueError(f"Unsupported NOAA Proj type: {proj_raw!r}")
        proj_type = PROJ_TYPE_MAP[proj_raw]

        lat_0 = parse_dms_deg(rec["Origin latitude"])
        lon_e = parse_dms_deg(rec["Origin longitude east"])
        lon_0 = lon_e - Decimal(360) if lon_e > Decimal(180) else lon_e

        skew_raw = rec["Skew azimuth (deg)"].strip()
        alpha_c = Decimal(skew_raw) if skew_raw else Decimal("0.0")
        k_0 = Decimal(rec["Projection origin scale"].strip())
        fe_m = Decimal(rec["False easting (m)"].replace(",", "").strip())
        fn_m = Decimal(rec["False northing (m)"].replace(",", "").strip())

        rows.append({
            "zone_code": rec["Zone code"].strip(),
            "zone_id": rec["Zone abrv"].strip(),
            "zone_name": rec["Zone name"].strip(),
            "zone_type": rec["Zone type"].strip(),
            "trf": rec["Reference frame"].strip(),
            "proj_type": proj_type,
            "lat_0_deg": fmt_dec(lat_0),
            "lon_0_deg": fmt_dec(lon_0),
            "k_0": format(k_0, "f"),
            "alpha_c_deg": fmt_dec(alpha_c),
            "false_easting_m": fmt_dec(fe_m),
            "false_northing_m": fmt_dec(fn_m),
            "table_version": TABLE_VERSION,
        })

    rows.sort(key=lambda r: r["zone_code"])
    fieldnames = [
        "zone_code",
        "zone_id",
        "zone_name",
        "zone_type",
        "trf",
        "proj_type",
        "lat_0_deg",
        "lon_0_deg",
        "k_0",
        "alpha_c_deg",
        "false_easting_m",
        "false_northing_m",
        "table_version",
    ]

    targets = [
        repo / "crates" / "civil-geodesy" / "data" / "ngs_spcs2022_zones.csv",
        repo / "oracle" / "ngs_spcs2022_zones_full.csv",
    ]
    for path in targets:
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("w", newline="", encoding="utf-8") as f:
            writer = csv.DictWriter(f, fieldnames=fieldnames, lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)

    print(f"Ingested {len(rows)} NOAA NGS SPCS2022 zones into {targets[0]} and {targets[1]}.")


if __name__ == "__main__":
    main()
