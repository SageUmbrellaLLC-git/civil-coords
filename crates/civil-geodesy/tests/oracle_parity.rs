use std::collections::HashMap;
use std::path::PathBuf;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use civil_geodesy::{
    builtin_zones, convert_nad83_2011_length, grid_to_ground_about_pivot,
    ground_to_grid_about_pivot, load_zones_csv, verify_oem_license,
    verify_oem_license_with_pubkey, GeodesyError, HeightReference, LinearUnit, OemLicenseClaims,
    Spcs2022Zone, GRS80_A, GRS80_E2, GRS80_INV_F, INTERNATIONAL_FOOT_METERS, NGS_BETA_STATUS,
    SAGE_UMBRELLA_PROD_OEM_PUBKEY, US_SURVEY_FOOT_METERS,
};
use ed25519_dalek::{Signer, SigningKey};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct PivotTest {
    pivot_grid_n: f64,
    pivot_grid_e: f64,
    ground_n: f64,
    ground_e: f64,
}

#[derive(Debug, Deserialize)]
struct GeodeticBenchmark {
    zone_id: String,
    label: String,
    trf: String,
    proj_type: String,
    lat_deg: f64,
    lon_deg: f64,
    epoch: f64,
    easting_m: f64,
    northing_m: f64,
    point_scale_k: f64,
    convergence_deg: f64,
    height_ref: HeightReference,
    ellipsoid_height_m: f64,
    gaussian_radius_m: f64,
    elevation_factor: f64,
    combined_scale_factor: f64,
    grid_to_ground_multiplier: f64,
    linear_distortion_ppm: f64,
    pivot_test: PivotTest,
}

#[derive(Debug, Deserialize)]
struct OracleRoot {
    table_version: String,
    nsrs_status: String,
    geodetic_benchmarks: Vec<GeodeticBenchmark>,
}

#[derive(Debug, Deserialize)]
struct ExternalProjBenchmark {
    zone_code: String,
    zone_id: String,
    trf: String,
    proj_type: String,
    point_label: String,
    lat_deg: f64,
    lon_deg: f64,
    epoch: f64,
    proj_easting_m: f64,
    proj_northing_m: f64,
    proj_point_scale_k: f64,
    proj_convergence_deg: f64,
}

#[derive(Debug, Deserialize)]
struct ExternalProjRoot {
    zone_count: usize,
    benchmark_count: usize,
    benchmarks: Vec<ExternalProjBenchmark>,
}

fn oracle_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("oracle")
}

#[test]
fn builtin_953_noaa_spcs2022_zones_load_and_resolve() {
    let zones = builtin_zones();
    assert_eq!(zones.len(), 953, "Expected all 953 NOAA NGS SPCS2022 zones");

    let md = Spcs2022Zone::from_id("MD_STATEWIDE").expect("MD_STATEWIDE alias");
    assert_eq!(md.zone_id, "MD");
    assert_eq!(md.zone_code, "240001");
    assert_eq!(md.trf.to_string(), "NATRF2022");

    let md_exact = Spcs2022Zone::from_id("240001").expect("zone_code lookup");
    assert_eq!(md_exact.zone_id, "MD");

    let ak_se = Spcs2022Zone::from_id("AK_SE").expect("AK_SE lookup");
    assert_eq!(ak_se.zone_code, "021001");
    assert_eq!(ak_se.proj_type.to_string(), "HOM");

    // Verify all 953 zones round-trip near their projection center cleanly.
    for z in zones {
        let test_lat = if z.lat_0_deg.abs() > 89.0 { 0.0 } else { z.lat_0_deg };
        let fwd = z
            .project_forward(test_lat, z.lon_0_deg, Some(2020.0), LinearUnit::Meter)
            .unwrap_or_else(|e| panic!("Zone {} ({}) center forward failed: {e}", z.zone_id, z.zone_code));
        assert!(fwd.easting_meters.is_finite() && fwd.northing_meters.is_finite());
        let inv = z
            .project_inverse(fwd.easting_meters, fwd.northing_meters, Some(2020.0), LinearUnit::Meter)
            .unwrap_or_else(|e| panic!("Zone {} center inverse failed: {e}", z.zone_id));
        assert!((inv.lat_deg - test_lat).abs() < 1e-11);
        assert!((inv.lon_deg - z.lon_0_deg).abs() < 1e-11);
    }
}

#[test]
fn external_proj_cross_check_sub_tenth_mm_parity() {
    let ext_path = oracle_dir().join("external_proj_ngs_cross_check.json");
    if !ext_path.exists() {
        // Standalone crate tarball outside monorepo uses embedded standalone vectors instead.
        return;
    }
    let ext_str = std::fs::read_to_string(&ext_path).expect("read external_proj_ngs_cross_check.json");
    let ext: ExternalProjRoot = serde_json::from_str(&ext_str).expect("parse external PROJ oracle");
    assert!(ext.zone_count >= 60);
    assert_eq!(ext.benchmarks.len(), ext.benchmark_count);

    let full_csv = std::fs::read_to_string(oracle_dir().join("ngs_spcs2022_zones_full.csv"))
        .expect("read full oracle CSV");
    let full_zones = load_zones_csv(&full_csv).expect("parse full oracle CSV");
    assert_eq!(full_zones.len(), 953);

    for bm in &ext.benchmarks {
        let zone = Spcs2022Zone::from_id(&bm.zone_code)
            .unwrap_or_else(|e| panic!("Missing zone {}: {e}", bm.zone_code));
        assert_eq!(zone.zone_id, bm.zone_id);
        assert_eq!(zone.trf.to_string(), bm.trf);
        assert_eq!(zone.proj_type.to_string(), bm.proj_type);

        let fwd = zone
            .project_forward(bm.lat_deg, bm.lon_deg, Some(bm.epoch), LinearUnit::Meter)
            .unwrap_or_else(|e| panic!("{} {} fwd err: {e}", bm.zone_id, bm.point_label));

        let err_e = (fwd.easting_meters - bm.proj_easting_m).abs();
        let err_n = (fwd.northing_meters - bm.proj_northing_m).abs();
        let err_k = (fwd.point_scale_k - bm.proj_point_scale_k).abs();
        let err_conv = (fwd.convergence_deg - bm.proj_convergence_deg).abs();

        assert!(
            err_e < 0.0001,
            "{} ({}) PROJ Easting diff {err_e} m >= 0.0001 m (ours={}, proj={})",
            bm.zone_id,
            bm.point_label,
            fwd.easting_meters,
            bm.proj_easting_m
        );
        assert!(
            err_n < 0.0001,
            "{} ({}) PROJ Northing diff {err_n} m >= 0.0001 m (ours={}, proj={})",
            bm.zone_id,
            bm.point_label,
            fwd.northing_meters,
            bm.proj_northing_m
        );
        assert!(
            err_k < 1e-9,
            "{} ({}) PROJ k diff {err_k} >= 1e-9 (ours={}, proj={})",
            bm.zone_id,
            bm.point_label,
            fwd.point_scale_k,
            bm.proj_point_scale_k
        );
        assert!(
            err_conv < 1e-9,
            "{} ({}) PROJ convergence diff {err_conv} deg >= 1e-9 (ours={}, proj={})",
            bm.zone_id,
            bm.point_label,
            fwd.convergence_deg,
            bm.proj_convergence_deg
        );

        let inv = zone
            .project_inverse(
                fwd.easting_meters,
                fwd.northing_meters,
                Some(bm.epoch),
                LinearUnit::Meter,
            )
            .unwrap();
        assert!((inv.lat_deg - bm.lat_deg).abs() < 1e-11);
        let mut d_lon = (inv.lon_deg - bm.lon_deg).abs();
        if d_lon > 180.0 {
            d_lon = (360.0 - d_lon).abs();
        }
        assert!(d_lon < 1e-11);
    }
}

#[test]
fn standalone_geodetic_fixture_parity() {
    #[derive(Deserialize)]
    struct FixtureRoot {
        benchmarks: Vec<ExternalProjBenchmark>,
    }
    let root: FixtureRoot =
        serde_json::from_str(include_str!("fixtures/standalone_vectors.json")).unwrap();
    assert!(root.benchmarks.len() >= 20);
    for bm in &root.benchmarks {
        let zone = Spcs2022Zone::from_id(&bm.zone_code).unwrap();
        let fwd = zone
            .project_forward(bm.lat_deg, bm.lon_deg, Some(bm.epoch), LinearUnit::Meter)
            .unwrap();
        assert!((fwd.easting_meters - bm.proj_easting_m).abs() < 0.0001);
        assert!((fwd.northing_meters - bm.proj_northing_m).abs() < 0.0001);
        assert!((fwd.point_scale_k - bm.proj_point_scale_k).abs() < 1e-9);
        assert!((fwd.convergence_deg - bm.proj_convergence_deg).abs() < 1e-9);
    }
}

#[test]
fn oracle_sub_tenth_mm_geodetic_parity_and_round_trip() {
    let dir = oracle_dir();
    if !dir.join("ncat_spcs2022_benchmarks.json").exists() {
        return;
    }
    let csv_str = std::fs::read_to_string(dir.join("ngs_spcs2022_zones_beta.csv"))
        .expect("read oracle CSV");
    let zones: HashMap<String, Spcs2022Zone> = load_zones_csv(&csv_str)
        .expect("parse oracle CSV")
        .into_iter()
        .map(|z| (z.zone_id.clone(), z))
        .collect();
    let json_str = std::fs::read_to_string(dir.join("ncat_spcs2022_benchmarks.json"))
        .expect("read oracle JSON");
    let oracle: OracleRoot = serde_json::from_str(&json_str).expect("parse oracle JSON");

    assert_eq!(oracle.nsrs_status, NGS_BETA_STATUS);
    assert_eq!(zones.len(), 9);
    assert_eq!(GRS80_A, 6_378_137.0);
    assert_eq!(GRS80_INV_F, 298.257_222_101);
    assert!(GRS80_E2 > 0.00669 && GRS80_E2 < 0.00670);

    for bm in &oracle.geodetic_benchmarks {
        let zone = zones
            .get(&bm.zone_id)
            .unwrap_or_else(|| panic!("Missing zone {} ({})", bm.zone_id, bm.label));
        assert_eq!(zone.trf.to_string(), bm.trf);
        assert_eq!(zone.proj_type.to_string(), bm.proj_type);

        let fwd = zone
            .project_forward(bm.lat_deg, bm.lon_deg, Some(bm.epoch), LinearUnit::Meter)
            .unwrap();
        assert!((fwd.easting_meters - bm.easting_m).abs() < 0.0001);
        assert!((fwd.northing_meters - bm.northing_m).abs() < 0.0001);
        assert!((fwd.point_scale_k - bm.point_scale_k).abs() < 1e-11);
        assert!((fwd.convergence_deg - bm.convergence_deg).abs() < 1e-10);
        assert_eq!(fwd.nsrs_status, "NGS_BETA_PRE_FINAL");
        assert_eq!(fwd.parameter_table_version, oracle.table_version);
        assert!(fwd.legal_notice.contains("Sage Umbrella LLC"));

        let inv = zone
            .project_inverse(
                fwd.easting_meters,
                fwd.northing_meters,
                Some(bm.epoch),
                LinearUnit::Meter,
            )
            .unwrap();
        assert!((inv.lat_deg - bm.lat_deg).abs() < 1e-11);
        assert!((inv.lon_deg - bm.lon_deg).abs() < 1e-11);

        let fwd_ft = zone
            .project_forward(
                bm.lat_deg,
                bm.lon_deg,
                Some(bm.epoch),
                LinearUnit::InternationalFoot,
            )
            .unwrap();
        assert!((fwd_ft.easting * INTERNATIONAL_FOOT_METERS - fwd.easting_meters).abs() < 1e-9);

        let csf_report = zone
            .compute_combined_scale(bm.lat_deg, bm.lon_deg, Some(bm.epoch), bm.height_ref)
            .unwrap();
        assert!((csf_report.ellipsoid_height_m - bm.ellipsoid_height_m).abs() < 1e-9);
        assert!((csf_report.gaussian_radius_m - bm.gaussian_radius_m).abs() < 1e-6);
        assert!((csf_report.elevation_factor - bm.elevation_factor).abs() < 1e-12);
        assert!((csf_report.combined_scale_factor - bm.combined_scale_factor).abs() < 1e-12);
        assert!((csf_report.grid_to_ground_multiplier - bm.grid_to_ground_multiplier).abs() < 1e-12);
        assert!((csf_report.linear_distortion_ppm - bm.linear_distortion_ppm).abs() < 1e-6);

        let (gnd_n, gnd_e) = grid_to_ground_about_pivot(
            fwd.northing_meters,
            fwd.easting_meters,
            bm.pivot_test.pivot_grid_n,
            bm.pivot_test.pivot_grid_e,
            csf_report.combined_scale_factor,
        )
        .unwrap();
        assert!((gnd_n - bm.pivot_test.ground_n).abs() < 0.0001);
        assert!((gnd_e - bm.pivot_test.ground_e).abs() < 0.0001);

        let (rt_grid_n, rt_grid_e) = ground_to_grid_about_pivot(
            gnd_n,
            gnd_e,
            bm.pivot_test.pivot_grid_n,
            bm.pivot_test.pivot_grid_e,
            csf_report.combined_scale_factor,
        )
        .unwrap();
        assert!((rt_grid_n - fwd.northing_meters).abs() < 1e-10);
        assert!((rt_grid_e - fwd.easting_meters).abs() < 1e-10);
    }
}

#[test]
fn hard_fail_zero_ambiguity_guards() {
    let md = Spcs2022Zone::from_id("MD_STATEWIDE").unwrap();
    let err_fwd = md
        .project_forward(39.29, -76.6125, Some(2020.0), LinearUnit::UsSurveyFoot)
        .unwrap_err();
    assert!(matches!(err_fwd, GeodesyError::UnsupportedUnitInSPCS2022Error(_)));

    let err_inv = md
        .project_inverse(833530.490, 277517.815, Some(2020.0), LinearUnit::UsSurveyFoot)
        .unwrap_err();
    assert!(matches!(err_inv, GeodesyError::UnsupportedUnitInSPCS2022Error(_)));

    for bad_epoch in [None, Some(f64::NAN), Some(f64::INFINITY), Some(1850.0)] {
        assert_eq!(
            md.project_forward(39.29, -76.6125, bad_epoch, LinearUnit::Meter)
                .unwrap_err()
                .error_code(),
            "MissingCoordinateEpochError"
        );
    }

    let one_sft_in_m =
        convert_nad83_2011_length(1.0, LinearUnit::UsSurveyFoot, LinearUnit::Meter).unwrap();
    assert!((one_sft_in_m - US_SURVEY_FOOT_METERS).abs() < 1e-15);
}

#[test]
fn offline_ed25519_oem_license_verification() {
    let seed = [0x42u8; 32];
    let signing_key = SigningKey::from_bytes(&seed);
    let test_pubkey = signing_key.verifying_key().to_bytes();
    assert_ne!(test_pubkey, SAGE_UMBRELLA_PROD_OEM_PUBKEY);

    let claims = OemLicenseClaims {
        issuer: "Sage Umbrella LLC".to_string(),
        sdk: "spcs2022_civil_sdk".to_string(),
        company_name: "Acme Civil Systems Inc.".to_string(),
        licensed_app_name: "RoadwayStudio".to_string(),
        plan: "annual".to_string(),
        session_id: "cs_test_a1b2c3".to_string(),
        issued_at: "2026-12-02T19:00:00Z".to_string(),
        expires_at: "2027-12-02T19:00:00Z".to_string(),
        terms: "AS_IS_NO_PLS_PE_STAMP_12MO_FEE_CAP".to_string(),
    };
    let payload_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
    let signing_input = format!("CIVIL-OEM-v1.{payload_b64}");
    let sig = signing_key.sign(signing_input.as_bytes());
    let token = format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(sig.to_bytes()));

    // 1. Verifies cleanly against explicit test pubkey
    let valid_ts = 1_796_240_000; // 2026-12-02T19:33:20Z
    let verified = verify_oem_license_with_pubkey(&token, &test_pubkey, valid_ts).unwrap();
    assert_eq!(verified, claims);

    // 2. Test-signed token MUST NOT spoof default production verification
    let spoof_err = verify_oem_license(&token, valid_ts).unwrap_err();
    assert_eq!(spoof_err.error_code(), "LicenseVerificationError");

    // 3. Expired token rejected
    let exp_err = verify_oem_license_with_pubkey(&token, &test_pubkey, 1_896_240_000).unwrap_err();
    assert_eq!(exp_err.error_code(), "LicenseVerificationError");
}

#[test]
fn repo_tracked_files_contain_zero_private_keys_or_seeds() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let workspace_root = manifest_dir.parent().unwrap().parent().unwrap();
    if !workspace_root.join(".git").exists() {
        // Unpacked standalone .crate builds run outside a git repository.
        return;
    }

    let output = std::process::Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(workspace_root)
        .output()
        .expect("git ls-files must execute inside workspace");
    assert!(output.status.success(), "git ls-files failed");

    let pem_marker = concat!("-----BEGIN ", "PRIVATE KEY-----");
    let ec_marker = concat!("-----BEGIN EC ", "PRIVATE KEY-----");
    let openssh_marker = concat!("-----BEGIN OPENSSH ", "PRIVATE KEY-----");
    let pkcs8_ed25519_b64_prefix = concat!("MC4CAQAwBQYD", "K2VwBCIEI");
    let stripe_live_sk = concat!("sk_li", "ve_");
    let stripe_live_rk = concat!("rk_li", "ve_");
    let test_cross_check_seed =
        concat!("000102030405060708090a0b0c0d0e0f", "101112131415161718191a1b1c1d1e1f");

    for raw_rel in output.stdout.split(|&b| b == 0).filter(|s| !s.is_empty()) {
        let rel = String::from_utf8_lossy(raw_rel);
        assert!(
            !rel.ends_with(".seed.hex")
                && !rel.ends_with(".pkcs8.b64")
                && !rel.ends_with(".pem")
                && !rel.ends_with(".key"),
            "Forbidden secret filename tracked in git: {rel}"
        );

        let full = workspace_root.join(rel.as_ref());
        let Ok(bytes) = std::fs::read(&full) else {
            continue;
        };
        if bytes.contains(&0) {
            continue;
        }
        let text = String::from_utf8_lossy(&bytes);
        for marker in [
            pem_marker,
            ec_marker,
            openssh_marker,
            pkcs8_ed25519_b64_prefix,
            stripe_live_sk,
            stripe_live_rk,
        ] {
            assert!(
                !text.contains(marker),
                "Tracked file '{rel}' contains prohibited secret marker"
            );
        }

        // Check for hardcoded 64-hex assignment to OEM_ED25519_PRIVATE_SEED_HEX outside docs/tests.
        for line in text.lines() {
            if let Some((_, rhs)) = line.split_once("OEM_ED25519_PRIVATE_SEED_HEX") {
                let candidate: String = rhs
                    .chars()
                    .skip_while(|c| !c.is_ascii_hexdigit())
                    .take_while(|c| c.is_ascii_hexdigit())
                    .collect();
                if candidate.len() == 64 && candidate != test_cross_check_seed {
                    panic!("Tracked file '{rel}' contains hardcoded 64-hex private seed literal");
                }
            }
        }
    }
}
