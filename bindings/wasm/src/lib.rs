//! `civil-coords` — Client-side WASM bindings for `civil-geodesy` & `landxml-align`.
//! Owned by Sage Umbrella LLC. Provided "AS IS" without PLS/PE review, seal, or stamp.

use std::collections::HashMap;
use std::str::FromStr;

use civil_geodesy::{
    builtin_zones, convert_nad83_2011_length, grid_to_ground_about_pivot as rust_grid_to_ground,
    ground_to_grid_about_pivot as rust_ground_to_grid, load_zones_csv,
    verify_oem_license as rust_verify_oem_license,
    verify_oem_license_with_pubkey as rust_verify_oem_license_with_pubkey, GeodesyError,
    HeightReference, LinearUnit, Spcs2022Zone, Spcs2022ZoneInfo, SAGE_UMBRELLA_PROD_OEM_PUBKEY,
};
use landxml_align::{
    AlignmentError, LandXmlAlignment as RustAlignment, LandXmlLinearUnit, LandXmlParseOptions,
};
use serde::Serialize;
use serde_wasm_bindgen::Serializer;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TS_TYPES: &str = r#"
export type LinearUnitName = "Meter" | "InternationalFoot" | "UsSurveyFoot";
export type Trf2022Name = "NATRF2022" | "PATRF2022" | "CATRF2022" | "MATRF2022";
export type HeightReferenceInput =
  | { type: "Ellipsoidal"; h_meters: number }
  | { type: "Orthometric"; h_ortho_meters: number; geoid_undulation_n_meters: number };

export interface Spcs2022ZoneInfo {
  zone_code: string;
  zone_id: string;
  zone_name: string;
  zone_type: string;
  state_prefix: string;
  trf: Trf2022Name;
  proj_type: "LCC" | "TM" | "HOM";
  lat_0_deg: number;
  lon_0_deg: number;
  k_0: number;
  alpha_c_deg: number;
  false_easting_m: number;
  false_northing_m: number;
  table_version: string;
  nsrs_status: "NGS_BETA_PRE_FINAL";
}

export interface ProjectedCoordinate2022 {
  zone_id: string;
  trf: Trf2022Name;
  epoch: number;
  unit: LinearUnitName;
  easting: number;
  northing: number;
  easting_meters: number;
  northing_meters: number;
  point_scale_k: number;
  convergence_rad: number;
  convergence_deg: number;
  nsrs_status: "NGS_BETA_PRE_FINAL";
  parameter_table_version: string;
  legal_notice: string;
}

export interface GeodeticCoordinate2022 {
  zone_id: string;
  trf: Trf2022Name;
  epoch: number;
  lat_deg: number;
  lon_deg: number;
  point_scale_k: number;
  convergence_rad: number;
  convergence_deg: number;
  nsrs_status: "NGS_BETA_PRE_FINAL";
  parameter_table_version: string;
  legal_notice: string;
}

export interface CombinedScaleReport2022 {
  zone_id: string;
  trf: Trf2022Name;
  epoch: number;
  pivot_lat_deg: number;
  pivot_lon_deg: number;
  ellipsoid_height_m: number;
  gaussian_radius_m: number;
  point_scale_k: number;
  elevation_factor: number;
  combined_scale_factor: number;
  ground_to_grid_multiplier: number;
  grid_to_ground_multiplier: number;
  linear_distortion_ppm: number;
  nsrs_status: "NGS_BETA_PRE_FINAL";
  parameter_table_version: string;
  legal_notice: string;
}

export interface NorthingEastingPair {
  northing: number;
  easting: number;
}

export interface AlignmentPoint {
  internal_station: number;
  region_index: number;
  displayed_station: number;
  signed_offset: number;
  northing: number;
  easting: number;
  azimuth_rad: number;
  linear_unit: LinearUnitName;
  profile_name: string | null;
  design_elevation: number | null;
  instantaneous_grade: number | null;
  legal_notice: string;
}

export interface StationOffsetResult {
  internal_station: number;
  region_index: number;
  displayed_station: number;
  signed_offset: number;
  closest_northing: number;
  closest_easting: number;
  azimuth_rad: number;
  element_kind: string;
  linear_unit: LinearUnitName;
  profile_name: string | null;
  design_elevation: number | null;
  instantaneous_grade: number | null;
  legal_notice: string;
}

export interface AlignmentSummary {
  name: string;
  linear_unit: LinearUnitName;
  sta_start: number;
  sta_end: number;
  length: number;
  has_vertical_profile: boolean;
  active_profile_name: string | null;
  profile_names: string[];
  elements: Array<{
    index: number;
    kind: string;
    start_sta: number;
    end_sta: number;
    length: number;
  }>;
  regions: Array<{
    region_index: number;
    internal_start: number;
    internal_end: number;
    displayed_start: number;
    displayed_end: number;
  }>;
}

export interface SamplePoint {
  internal_station: number;
  displayed_station: number;
  northing: number;
  easting: number;
  design_elevation: number | null;
}

export interface DisplayedStationMapping {
  region_index: number;
  displayed_station: number;
}

export interface ResolvedDisplayedStation {
  region_index: number;
  internal_station: number;
}

export interface OemLicenseClaims {
  issuer: string;
  sdk: string;
  company_name: string;
  licensed_app_name: string;
  plan: string;
  session_id: string;
  issued_at: string;
  expires_at: string;
  terms: string;
}
"#;

fn to_js_domain_error(code: &str, message: &str) -> JsValue {
    let err = js_sys::Error::new(message);
    err.set_name(code);
    let _ = js_sys::Reflect::set(&err, &JsValue::from_str("code"), &JsValue::from_str(code));
    err.into()
}

fn map_geodesy_err(err: GeodesyError) -> JsValue {
    to_js_domain_error(err.error_code(), &err.to_string())
}

fn map_align_err(err: AlignmentError) -> JsValue {
    to_js_domain_error(err.error_code(), &err.to_string())
}

fn serialize_json_compatible<T: Serialize>(value: &T) -> Result<JsValue, JsValue> {
    let ser = Serializer::json_compatible();
    value
        .serialize(&ser)
        .map_err(|e| to_js_domain_error("SerializationError", &e.to_string()))
}

#[derive(Serialize)]
struct NorthingEastingPair {
    northing: f64,
    easting: f64,
}

#[derive(Serialize)]
struct DisplayedStationPair {
    region_index: usize,
    displayed_station: f64,
}

#[derive(Serialize)]
struct ResolvedStationPair {
    region_index: usize,
    internal_station: f64,
}

/// SPCS2022 Geodetic Engine supporting built-in 953 NOAA NGS zones or custom CSV tables.
#[wasm_bindgen]
pub struct Spcs2022Engine {
    zones: HashMap<String, Spcs2022Zone>,
    order: Vec<String>,
}

#[wasm_bindgen]
impl Spcs2022Engine {
    /// Constructs a new SPCS2022 engine from NOAA NGS beta CSV zone table text.
    #[wasm_bindgen(constructor)]
    pub fn new(csv_str: &str) -> Result<Spcs2022Engine, JsValue> {
        let parsed = load_zones_csv(csv_str).map_err(map_geodesy_err)?;
        Ok(Self::from_vec(parsed))
    }

    fn from_vec(parsed: Vec<Spcs2022Zone>) -> Self {
        let mut zones = HashMap::with_capacity(parsed.len());
        let mut order = Vec::with_capacity(parsed.len());
        for z in parsed {
            order.push(z.zone_id.clone());
            zones.insert(z.zone_id.clone(), z);
        }
        Self { zones, order }
    }

    #[wasm_bindgen(js_name = fromCsv)]
    pub fn from_csv(csv_str: &str) -> Result<Spcs2022Engine, JsValue> {
        Self::new(csv_str)
    }

    /// Instantiates an engine preloaded with all 953 built-in official NOAA NGS SPCS2022 zones.
    #[wasm_bindgen(js_name = builtin)]
    pub fn builtin() -> Spcs2022Engine {
        Self::from_vec(builtin_zones().to_vec())
    }

    /// Returns metadata for all 953 built-in NOAA NGS SPCS2022 zones without instantiating an engine.
    #[wasm_bindgen(js_name = builtinZones)]
    pub fn builtin_zones_js() -> Result<JsValue, JsValue> {
        let infos: Vec<Spcs2022ZoneInfo> = builtin_zones().iter().map(|z| z.info()).collect();
        serialize_json_compatible(&infos)
    }

    #[wasm_bindgen(js_name = zoneIds)]
    pub fn zone_ids(&self) -> Result<JsValue, JsValue> {
        serialize_json_compatible(&self.order)
    }

    #[wasm_bindgen(js_name = listZones)]
    pub fn list_zones(&self) -> Result<JsValue, JsValue> {
        let infos: Vec<Spcs2022ZoneInfo> = self
            .order
            .iter()
            .filter_map(|id| self.zones.get(id).map(|z| z.info()))
            .collect();
        serialize_json_compatible(&infos)
    }

    fn get_zone(&self, zone_id: &str) -> Result<Spcs2022Zone, JsValue> {
        if let Some(z) = self.zones.get(zone_id) {
            return Ok(z.clone());
        }
        let norm = zone_id
            .trim()
            .to_ascii_uppercase()
            .replace([' ', '-'], "_");
        if let Some(z) = self
            .zones
            .values()
            .find(|z| z.zone_id.eq_ignore_ascii_case(&norm) || z.zone_code == norm)
        {
            return Ok(z.clone());
        }
        for suffix in ["_STATEWIDE", "_SW"] {
            if let Some(prefix) = norm.strip_suffix(suffix) {
                if let Some(z) = self.zones.values().find(|z| {
                    z.zone_id.eq_ignore_ascii_case(prefix)
                        && z.zone_type.eq_ignore_ascii_case("Statewide")
                }) {
                    return Ok(z.clone());
                }
            }
        }
        Err(to_js_domain_error(
            "InvalidZoneDefinitionError",
            &format!("Unknown SPCS2022 zone_id '{zone_id}'"),
        ))
    }

    #[wasm_bindgen(js_name = projectForward)]
    pub fn project_forward(
        &self,
        zone_id: &str,
        lat_deg: f64,
        lon_deg: f64,
        epoch: Option<f64>,
        unit: &str,
    ) -> Result<JsValue, JsValue> {
        let zone = self.get_zone(zone_id)?;
        let linear_unit = LinearUnit::from_str(unit).map_err(map_geodesy_err)?;
        let out = zone
            .project_forward(lat_deg, lon_deg, epoch, linear_unit)
            .map_err(map_geodesy_err)?;
        serialize_json_compatible(&out)
    }

    #[wasm_bindgen(js_name = projectInverse)]
    pub fn project_inverse(
        &self,
        zone_id: &str,
        easting: f64,
        northing: f64,
        epoch: Option<f64>,
        unit: &str,
    ) -> Result<JsValue, JsValue> {
        let zone = self.get_zone(zone_id)?;
        let linear_unit = LinearUnit::from_str(unit).map_err(map_geodesy_err)?;
        let out = zone
            .project_inverse(easting, northing, epoch, linear_unit)
            .map_err(map_geodesy_err)?;
        serialize_json_compatible(&out)
    }

    #[wasm_bindgen(js_name = computeCombinedScale2022)]
    pub fn compute_combined_scale_2022(
        &self,
        zone_id: &str,
        pivot_lat_deg: f64,
        pivot_lon_deg: f64,
        epoch: Option<f64>,
        height_ref: JsValue,
    ) -> Result<JsValue, JsValue> {
        let zone = self.get_zone(zone_id)?;
        let href: HeightReference = serde_wasm_bindgen::from_value(height_ref).map_err(|e| {
            to_js_domain_error(
                "InvalidHeightReferenceError",
                &format!("Invalid HeightReference object: {e}"),
            )
        })?;
        let report = zone
            .compute_combined_scale(pivot_lat_deg, pivot_lon_deg, epoch, href)
            .map_err(map_geodesy_err)?;
        serialize_json_compatible(&report)
    }
}

#[wasm_bindgen(js_name = computeCombinedScale2022)]
pub fn compute_combined_scale_2022_fn(
    engine: &Spcs2022Engine,
    zone_id: &str,
    pivot_lat_deg: f64,
    pivot_lon_deg: f64,
    epoch: Option<f64>,
    height_ref: JsValue,
) -> Result<JsValue, JsValue> {
    engine.compute_combined_scale_2022(zone_id, pivot_lat_deg, pivot_lon_deg, epoch, height_ref)
}

#[wasm_bindgen(js_name = gridToGroundAboutPivot)]
pub fn grid_to_ground_about_pivot(
    grid_n: f64,
    grid_e: f64,
    pivot_grid_n: f64,
    pivot_grid_e: f64,
    csf: f64,
) -> Result<JsValue, JsValue> {
    let (northing, easting) =
        rust_grid_to_ground(grid_n, grid_e, pivot_grid_n, pivot_grid_e, csf)
            .map_err(map_geodesy_err)?;
    serialize_json_compatible(&NorthingEastingPair { northing, easting })
}

#[wasm_bindgen(js_name = groundToGridAboutPivot)]
pub fn ground_to_grid_about_pivot(
    ground_n: f64,
    ground_e: f64,
    pivot_grid_n: f64,
    pivot_grid_e: f64,
    csf: f64,
) -> Result<JsValue, JsValue> {
    let (northing, easting) =
        rust_ground_to_grid(ground_n, ground_e, pivot_grid_n, pivot_grid_e, csf)
            .map_err(map_geodesy_err)?;
    serialize_json_compatible(&NorthingEastingPair { northing, easting })
}

#[wasm_bindgen(js_name = convertNad83_2011Length)]
pub fn convert_nad83_2011_length_js(
    value: f64,
    from_unit: &str,
    to_unit: &str,
) -> Result<f64, JsValue> {
    let from = LinearUnit::from_str(from_unit).map_err(map_geodesy_err)?;
    let to = LinearUnit::from_str(to_unit).map_err(map_geodesy_err)?;
    convert_nad83_2011_length(value, from, to).map_err(map_geodesy_err)
}

#[wasm_bindgen(js_name = sageUmbrellaProdOemPubkey)]
pub fn sage_umbrella_prod_oem_pubkey_js() -> Vec<u8> {
    SAGE_UMBRELLA_PROD_OEM_PUBKEY.to_vec()
}

fn validate_unix_secs(now_unix_secs: f64) -> Result<i64, JsValue> {
    if !now_unix_secs.is_finite() || now_unix_secs < 0.0 {
        return Err(to_js_domain_error(
            "LicenseVerificationError",
            "nowUnixSecs must be a finite non-negative number",
        ));
    }
    Ok(now_unix_secs.trunc() as i64)
}

#[wasm_bindgen(js_name = verifyOemLicense)]
pub fn verify_oem_license_js(token: &str, now_unix_secs: f64) -> Result<JsValue, JsValue> {
    let ts = validate_unix_secs(now_unix_secs)?;
    let claims = rust_verify_oem_license(token, ts).map_err(map_geodesy_err)?;
    serialize_json_compatible(&claims)
}

#[wasm_bindgen(js_name = verifyOemLicenseWithPubkey)]
pub fn verify_oem_license_with_pubkey_js(
    token: &str,
    pubkey: JsValue,
    now_unix_secs: f64,
) -> Result<JsValue, JsValue> {
    let ts = validate_unix_secs(now_unix_secs)?;
    let pk_vec: Vec<u8> = if let Some(hex_str) = pubkey.as_string() {
        hex::decode(hex_str.trim()).map_err(|e| {
            to_js_domain_error(
                "LicenseVerificationError",
                &format!("Invalid Ed25519 public key hex: {e}"),
            )
        })?
    } else if pubkey.is_instance_of::<js_sys::Uint8Array>() {
        js_sys::Uint8Array::new(&pubkey).to_vec()
    } else {
        return Err(to_js_domain_error(
            "LicenseVerificationError",
            "pubkey must be a 32-byte Uint8Array or 64-char hex string",
        ));
    };
    let pk_bytes: [u8; 32] = pk_vec.try_into().map_err(|_| {
        to_js_domain_error(
            "LicenseVerificationError",
            "Ed25519 public key must be exactly 32 bytes",
        )
    })?;
    let claims =
        rust_verify_oem_license_with_pubkey(token, &pk_bytes, ts).map_err(map_geodesy_err)?;
    serialize_json_compatible(&claims)
}

/// Client-side WASM LandXML 1.2 Alignment and Clothoid Solver.
#[wasm_bindgen]
pub struct LandXmlAlignment {
    inner: RustAlignment,
}

#[wasm_bindgen]
impl LandXmlAlignment {
    #[wasm_bindgen(constructor)]
    pub fn new(xml_str: &str) -> Result<LandXmlAlignment, JsValue> {
        let inner = RustAlignment::from_xml_str(xml_str).map_err(map_align_err)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(js_name = fromXml)]
    pub fn from_xml(xml_str: &str) -> Result<LandXmlAlignment, JsValue> {
        Self::new(xml_str)
    }

    #[wasm_bindgen(js_name = fromXmlWithTolerance)]
    pub fn from_xml_with_tolerance(
        xml_str: &str,
        continuity_tolerance_meters: f64,
    ) -> Result<LandXmlAlignment, JsValue> {
        let inner = RustAlignment::from_xml_str_with_options(
            xml_str,
            LandXmlParseOptions {
                continuity_tolerance_meters,
            },
        )
        .map_err(map_align_err)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(js_name = profileNames)]
    pub fn profile_names(&self) -> Result<JsValue, JsValue> {
        let names: Vec<&str> = self.inner.profile_names();
        serialize_json_compatible(&names)
    }

    #[wasm_bindgen(js_name = withProfile)]
    pub fn with_profile(&self, profile_name: &str) -> Result<LandXmlAlignment, JsValue> {
        let inner = self.inner.with_profile(profile_name).map_err(map_align_err)?;
        Ok(Self { inner })
    }

    #[wasm_bindgen(js_name = stationOffsetToNe)]
    pub fn station_offset_to_ne(&self, internal_sta: f64, offset: f64) -> Result<JsValue, JsValue> {
        let pt = self
            .inner
            .station_offset_to_ne(internal_sta, offset)
            .map_err(map_align_err)?;
        serialize_json_compatible(&pt)
    }

    #[wasm_bindgen(js_name = stationOffsetToNeOnProfile)]
    pub fn station_offset_to_ne_on_profile(
        &self,
        internal_sta: f64,
        offset: f64,
        profile_name: &str,
    ) -> Result<JsValue, JsValue> {
        let pt = self
            .inner
            .station_offset_to_ne_on_profile(internal_sta, offset, profile_name)
            .map_err(map_align_err)?;
        serialize_json_compatible(&pt)
    }

    #[wasm_bindgen(js_name = neToStationOffset)]
    pub fn ne_to_station_offset(&self, northing: f64, easting: f64) -> Result<JsValue, JsValue> {
        let res = self
            .inner
            .ne_to_station_offset(northing, easting)
            .map_err(map_align_err)?;
        serialize_json_compatible(&res)
    }

    #[wasm_bindgen(js_name = neToStationOffsetOnProfile)]
    pub fn ne_to_station_offset_on_profile(
        &self,
        northing: f64,
        easting: f64,
        profile_name: &str,
    ) -> Result<JsValue, JsValue> {
        let res = self
            .inner
            .ne_to_station_offset_on_profile(northing, easting, profile_name)
            .map_err(map_align_err)?;
        serialize_json_compatible(&res)
    }

    #[wasm_bindgen(js_name = internalToDisplayedStation)]
    pub fn internal_to_displayed_station(&self, internal_sta: f64) -> Result<JsValue, JsValue> {
        let (region_index, displayed_station) = self
            .inner
            .sta_mapper
            .internal_to_displayed(internal_sta)
            .map_err(map_align_err)?;
        serialize_json_compatible(&DisplayedStationPair {
            region_index,
            displayed_station,
        })
    }

    #[wasm_bindgen(js_name = displayedToInternalStation)]
    pub fn displayed_to_internal_station(
        &self,
        region_index: usize,
        displayed_sta: f64,
    ) -> Result<f64, JsValue> {
        self.inner
            .sta_mapper
            .displayed_to_internal(region_index, displayed_sta)
            .map_err(map_align_err)
    }

    #[wasm_bindgen(js_name = resolveDisplayedStation)]
    pub fn resolve_displayed_station(&self, displayed_sta: f64) -> Result<JsValue, JsValue> {
        let hits: Vec<ResolvedStationPair> = self
            .inner
            .sta_mapper
            .resolve_displayed_station(displayed_sta)
            .map_err(map_align_err)?
            .into_iter()
            .map(|(region_index, internal_station)| ResolvedStationPair {
                region_index,
                internal_station,
            })
            .collect();
        serialize_json_compatible(&hits)
    }

    pub fn summary(&self) -> Result<JsValue, JsValue> {
        serialize_json_compatible(&self.inner.summary())
    }

    #[wasm_bindgen(js_name = sampleCorridor)]
    pub fn sample_corridor(&self, step_m: f64) -> Result<JsValue, JsValue> {
        let samples = self.inner.sample_corridor(step_m).map_err(map_align_err)?;
        serialize_json_compatible(&samples)
    }
}

/// Projects a LandXML alignment point directly to SPCS2022 geodetic coordinates,
/// hard-failing with `UnsupportedUnitInSPCS2022Error` if the alignment was authored in `USSurveyFoot`.
#[wasm_bindgen(js_name = projectAlignmentPointToSpcs2022)]
pub fn project_alignment_point_to_spcs2022(
    engine: &Spcs2022Engine,
    zone_id: &str,
    alignment: &LandXmlAlignment,
    internal_sta: f64,
    offset: f64,
    epoch: Option<f64>,
) -> Result<JsValue, JsValue> {
    let zone = engine.get_zone(zone_id)?;
    let unit = match alignment.inner.linear_unit {
        LandXmlLinearUnit::Meter => LinearUnit::Meter,
        LandXmlLinearUnit::InternationalFoot => LinearUnit::InternationalFoot,
        LandXmlLinearUnit::UsSurveyFoot => LinearUnit::UsSurveyFoot,
    };
    civil_geodesy::validate_spcs2022_unit(unit).map_err(map_geodesy_err)?;
    let pt = alignment
        .inner
        .station_offset_to_ne(internal_sta, offset)
        .map_err(map_align_err)?;
    let geo = zone
        .project_inverse(pt.easting, pt.northing, epoch, unit)
        .map_err(map_geodesy_err)?;
    serialize_json_compatible(&geo)
}
