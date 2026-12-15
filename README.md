# `civil-coords` — Deterministic SPCS2022 Geodesy & LandXML 1.2 Alignment SDK

**Owned by Sage Umbrella LLC** · Dual-licensed under [`AGPL-3.0-only`](./LICENSE-AGPLv3) or the [Sage Umbrella LLC Commercial OEM License](./LICENSE-COMMERCIAL.md) (`$1,800/year` or `$199/month` per closed-source commercial application).

> **STATUTORY DISCLAIMER ("AS IS"):**  
> `civil-coords` (`civil-geodesy`, `landxml-align`, `civil-coords` [npm], `civil_coords` [PyPI]) is owned by **Sage Umbrella LLC** and provides mathematical coordinate and geometry primitives **"AS IS"**. This software does **NOT** constitute a licensed Professional Land Surveyor (`PLS`) or Professional Engineer (`PE`) review, seal, stamp, or legal boundary determination. **Sage Umbrella LLC** disclaims all implied warranties of merchantability or fitness for physical excavation, grading, utility locating, or construction layout. All disputes are subject to individual binding arbitration (class actions waived), and total direct liability is capped at trailing 12-month license fees paid.
>
> **NOAA NGS PRE-FINAL NOTICE (`NGS_BETA_PRE_FINAL`):**  
> Modernized NSRS terrestrial reference frames (`NATRF2022`, `PATRF2022`, `CATRF2022`, `MATRF2022`) and `SPCS2022` parameters are in pre-final public beta ahead of formal FGDC federal ratification in 2027. Every `2022`-frame output carries `nsrs_status = "NGS_BETA_PRE_FINAL"`, `parameter_table_version`, and `legal_notice`.

---

## Architecture & Packages

| Component | Package / Crate | Purpose |
| :--- | :--- | :--- |
| `crates/civil-geodesy` | `civil-geodesy` (`crates.io`) | Exact GRS80 `SPCS2022` projections (`Lcc1P`, 6th-order `GaussKrugerTm`, `HotineObliqueMercator`) with **953 built-in NOAA NGS zones** (`Spcs2022Engine::builtin()`, `Spcs2022Zone::from_id("MD_STATEWIDE")`), strict unit/epoch guards, grid-to-ground `CSF`, offline Ed25519 `CIVIL-OEM-v1` verifier pinned to `SAGE_UMBRELLA_PROD_OEM_PUBKEY` |
| `crates/landxml-align` | `landxml-align` (`crates.io`) | Streaming `LandXML 1.2` parser, strict `<Units>` enforcement (`LandXmlLinearUnit`, `MissingOrUnsupportedUnitsError`), 16-pt Gauss-Legendre clothoid + damped Newton-Raphson inverse, attribute-sparse `<Line>`/`<Curve>`/`<Spiral>` derivation, `$C^0$` continuity validation (`DiscontinuousCoordGeomError`), `<StaEquation>` gap/overlap mapper, multi-`<ProfAlign>` `<ParaCurve>` & `<UnsymParaCurve>` |
| `bindings/wasm` | `civil-coords` (`npm`) | 100% client-side `wasm-bindgen` TypeScript/WASM SDK (`Node.js` + `Browser`) |
| `bindings/python` | `civil_coords` (`PyPI`) | Typed `PyO3` + `maturin` (`abi3-py39`) Python package with `.pyi` stubs and `ValueError` subclasses |
| `apps/docs-playground` | `sageumbrellallc.com/sdk/civil-coords/` | Zero-upload browser WASM calculator with searchable 953-zone SPCS2022 selector (defaulting to Maryland `240001`), SVG corridor & profile plotter, pre-cutover notice banner, and unchecked pre-checkout clickwrap portal |
| `workers/stripe-oem-checkout` | Cloudflare Worker | Standalone Stripe Checkout + `HMAC-SHA256` webhook + stateless `Ed25519` `CIVIL-OEM-v1` license issuer with fail-closed `BILLING_LIVE = "false"` (`HTTP 503 BillingCutoverPendingError`) and strict CORS allowlisting |

---

## Zero-Ambiguity Mathematical Conventions

1. **No Implicit Defaults:** No default TRF, no default coordinate epoch on dynamic `2022` frames, no implicit `0.0 m` project elevation, and no implicit foot definition.
2. **SPCS2022 U.S. Survey Foot Hard Guard:** Passing `LinearUnit::UsSurveyFoot` (`1200.0 / 3937.0 m`) to any `SPCS2022` / `2022`-TRF API immediately raises `UnsupportedUnitInSPCS2022Error`. Exact `UsSurveyFoot` ↔ `InternationalFoot` (`0.3048 m`) helpers are isolated exclusively for legacy `NAD 83(2011)` workflows.
3. **Civil Azimuth & Offset Signs:**
   - Azimuth $\theta$: `0 rad` = North (`+N`), `π/2 rad` = East (`+E`), clockwise positive.
   - Offset $d$: **Right of centerline is positive (`+`)**, Left of centerline is negative (`-`). Right unit normal $\mathbf{R}(\theta) = (-\sin\theta, \cos\theta)$.
4. **LandXML Pairs:** `<Start>`, `<End>`, `<PI>`, and `<Center>` contain space-separated `Northing Easting` (`N E`) coordinates.
5. **Read-Only `/oracle` Verification Gate:** All Rust, TypeScript (`vitest`), and Python (`pytest`) suites verify `< 0.0001 m` (`0.1 mm`) planar/station-offset parity, `< 1e-11 deg` inverse round-trip closure, and `< 1e-9` scale/convergence parity against the locked `/oracle` benchmarks (`ncat_spcs2022_benchmarks.json`, `ngs_spcs2022_zones_full.csv` [953 zones], `external_proj_ngs_cross_check.json` [392 external `PROJ` benchmarks across 98 zones], and `dot_highway_sample_12.xml`).

---

## Development & Verification Commands

```bash
# Rust workspace (crates + wasm Rust tests)
cargo test --workspace

# WASM / TypeScript bindings (civil-coords)
wasm-pack build bindings/wasm --target nodejs --out-dir pkg-node --out-name civil_coords
wasm-pack build bindings/wasm --target web --out-dir pkg-web --out-name civil_coords
cd bindings/wasm && npm test

# Python bindings (civil_coords)
cd bindings/python && .venv/bin/maturin develop && .venv/bin/pytest

# Playground static build (sageumbrellallc.com/sdk/civil-coords/)
cd apps/docs-playground && npm run build

# Stripe OEM Checkout Worker tests (incl. Ed25519 <-> Rust cross-check)
cd workers/stripe-oem-checkout && npm test

# Offline Ed25519 keypair parity & secret scan (see CUTOVER.md for live secret setup)
node scripts/rotate-ed25519-key.mjs --check
```
