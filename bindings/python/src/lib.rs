use std::collections::HashMap;
use std::str::FromStr;

use civil_geodesy::{
    builtin_zones, convert_nad83_2011_length as rust_convert_nad83_2011_length,
    grid_to_ground_about_pivot as rust_grid_to_ground,
    ground_to_grid_about_pivot as rust_ground_to_grid, load_zones_csv,
    validate_spcs2022_unit, verify_oem_license as rust_verify_oem_license,
    verify_oem_license_with_pubkey as rust_verify_oem_license_with_pubkey, GeodesyError,
    HeightReference as RustHeightRef, LinearUnit, Spcs2022Zone, SAGE_UMBRELLA_PROD_OEM_PUBKEY,
};
use landxml_align::{
    AlignmentError, LandXmlAlignment as RustAlignment, LandXmlLinearUnit, LandXmlParseOptions,
};
use pyo3::create_exception;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict};

create_exception!(civil_coords, CivilGeodesyError, PyValueError);
create_exception!(civil_coords, UnsupportedUnitInSPCS2022Error, PyValueError);
create_exception!(civil_coords, MissingCoordinateEpochError, PyValueError);
create_exception!(civil_coords, InvalidHeightReferenceError, PyValueError);
create_exception!(civil_coords, LicenseVerificationError, PyValueError);
create_exception!(civil_coords, LandXmlAlignmentError, PyValueError);
create_exception!(civil_coords, OverlappingVerticalCurveError, PyValueError);
create_exception!(civil_coords, GapStationError, PyValueError);
create_exception!(civil_coords, StationOutOfRangeError, PyValueError);
create_exception!(civil_coords, MissingOrUnsupportedUnitsError, PyValueError);
create_exception!(civil_coords, DiscontinuousCoordGeomError, PyValueError);
create_exception!(civil_coords, ProfileNotFoundError, PyValueError);

fn map_geodesy_err(err: GeodesyError) -> PyErr {
    let msg = err.to_string();
    match err {
        GeodesyError::UnsupportedUnitInSPCS2022Error(_) => {
            UnsupportedUnitInSPCS2022Error::new_err(msg)
        }
        GeodesyError::MissingCoordinateEpochError(_) => MissingCoordinateEpochError::new_err(msg),
        GeodesyError::InvalidHeightReferenceError(_) => InvalidHeightReferenceError::new_err(msg),
        GeodesyError::LicenseVerificationError(_) => LicenseVerificationError::new_err(msg),
        _ => CivilGeodesyError::new_err(msg),
    }
}

fn map_align_err(err: AlignmentError) -> PyErr {
    let msg = err.to_string();
    match err {
        AlignmentError::OverlappingVerticalCurveError(_) => {
            OverlappingVerticalCurveError::new_err(msg)
        }
        AlignmentError::GapStationError(_) => GapStationError::new_err(msg),
        AlignmentError::StationOutOfRangeError(_) => StationOutOfRangeError::new_err(msg),
        AlignmentError::MissingOrUnsupportedUnitsError(_) => {
            MissingOrUnsupportedUnitsError::new_err(msg)
        }
        AlignmentError::UnsupportedUnitInSPCS2022Error(_) => {
            UnsupportedUnitInSPCS2022Error::new_err(msg)
        }
        AlignmentError::DiscontinuousCoordGeomError { .. } => {
            DiscontinuousCoordGeomError::new_err(msg)
        }
        AlignmentError::ProfileNotFoundError(_) => ProfileNotFoundError::new_err(msg),
        _ => LandXmlAlignmentError::new_err(msg),
    }
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
pub struct Spcs2022ZoneInfo {
    pub zone_code: String,
    pub zone_id: String,
    pub zone_name: String,
    pub zone_type: String,
    pub state_prefix: String,
    pub trf: String,
    pub proj_type: String,
    pub lat_0_deg: f64,
    pub lon_0_deg: f64,
    pub k_0: f64,
    pub alpha_c_deg: f64,
    pub false_easting_m: f64,
    pub false_northing_m: f64,
    pub table_version: String,
    pub nsrs_status: String,
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
pub struct ProjectedCoordinate2022 {
    pub zone_id: String,
    pub trf: String,
    pub epoch: f64,
    pub unit: String,
    pub easting: f64,
    pub northing: f64,
    pub easting_meters: f64,
    pub northing_meters: f64,
    pub point_scale_k: f64,
    pub convergence_rad: f64,
    pub convergence_deg: f64,
    pub nsrs_status: String,
    pub parameter_table_version: String,
    pub legal_notice: String,
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
pub struct GeodeticCoordinate2022 {
    pub zone_id: String,
    pub trf: String,
    pub epoch: f64,
    pub lat_deg: f64,
    pub lon_deg: f64,
    pub point_scale_k: f64,
    pub convergence_rad: f64,
    pub convergence_deg: f64,
    pub nsrs_status: String,
    pub parameter_table_version: String,
    pub legal_notice: String,
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
pub struct CombinedScaleReport2022 {
    pub zone_id: String,
    pub trf: String,
    pub epoch: f64,
    pub pivot_lat_deg: f64,
    pub pivot_lon_deg: f64,
    pub ellipsoid_height_m: f64,
    pub gaussian_radius_m: f64,
    pub point_scale_k: f64,
    pub elevation_factor: f64,
    pub combined_scale_factor: f64,
    pub ground_to_grid_multiplier: f64,
    pub grid_to_ground_multiplier: f64,
    pub linear_distortion_ppm: f64,
    pub nsrs_status: String,
    pub parameter_table_version: String,
    pub legal_notice: String,
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
pub struct HeightReference {
    pub kind: String,
    pub h_meters: Option<f64>,
    pub h_ortho_meters: Option<f64>,
    pub geoid_undulation_n_meters: Option<f64>,
}

#[pymethods]
impl HeightReference {
    #[staticmethod]
    pub fn ellipsoidal(h_meters: f64) -> Self {
        Self {
            kind: "Ellipsoidal".to_string(),
            h_meters: Some(h_meters),
            h_ortho_meters: None,
            geoid_undulation_n_meters: None,
        }
    }

    #[staticmethod]
    pub fn orthometric(h_ortho_meters: f64, geoid_undulation_n_meters: f64) -> Self {
        Self {
            kind: "Orthometric".to_string(),
            h_meters: None,
            h_ortho_meters: Some(h_ortho_meters),
            geoid_undulation_n_meters: Some(geoid_undulation_n_meters),
        }
    }
}

fn parse_height_ref(obj: &Bound<'_, PyAny>) -> PyResult<RustHeightRef> {
    if let Ok(hr) = obj.extract::<HeightReference>() {
        return match hr.kind.as_str() {
            "Ellipsoidal" => Ok(RustHeightRef::Ellipsoidal {
                h_meters: hr.h_meters.ok_or_else(|| {
                    InvalidHeightReferenceError::new_err("Missing h_meters in HeightReference")
                })?,
            }),
            "Orthometric" => Ok(RustHeightRef::Orthometric {
                h_ortho_meters: hr.h_ortho_meters.ok_or_else(|| {
                    InvalidHeightReferenceError::new_err("Missing h_ortho_meters")
                })?,
                geoid_undulation_n_meters: hr.geoid_undulation_n_meters.ok_or_else(|| {
                    InvalidHeightReferenceError::new_err("Missing geoid_undulation_n_meters")
                })?,
            }),
            other => Err(InvalidHeightReferenceError::new_err(format!(
                "Invalid HeightReference kind '{other}'"
            ))),
        };
    }

    if let Ok(d) = obj.downcast::<PyDict>() {
        let typ: String = d
            .get_item("type")?
            .ok_or_else(|| InvalidHeightReferenceError::new_err("height_ref dict missing 'type'"))?
            .extract()?;
        return match typ.as_str() {
            "Ellipsoidal" => {
                let h_meters: f64 = d
                    .get_item("h_meters")?
                    .ok_or_else(|| {
                        InvalidHeightReferenceError::new_err(
                            "Ellipsoidal height_ref dict missing 'h_meters'",
                        )
                    })?
                    .extract()?;
                Ok(RustHeightRef::Ellipsoidal { h_meters })
            }
            "Orthometric" => {
                let h_ortho_meters: f64 = d
                    .get_item("h_ortho_meters")?
                    .ok_or_else(|| {
                        InvalidHeightReferenceError::new_err(
                            "Orthometric height_ref dict missing 'h_ortho_meters'",
                        )
                    })?
                    .extract()?;
                let geoid_undulation_n_meters: f64 = d
                    .get_item("geoid_undulation_n_meters")?
                    .ok_or_else(|| {
                        InvalidHeightReferenceError::new_err(
                            "Orthometric height_ref dict missing 'geoid_undulation_n_meters'",
                        )
                    })?
                    .extract()?;
                Ok(RustHeightRef::Orthometric {
                    h_ortho_meters,
                    geoid_undulation_n_meters,
                })
            }
            other => Err(InvalidHeightReferenceError::new_err(format!(
                "Unsupported HeightReference type '{other}'; expected 'Ellipsoidal' or 'Orthometric'"
            ))),
        };
    }

    Err(InvalidHeightReferenceError::new_err(
        "height_ref must be a HeightReference or dict with 'type' = 'Ellipsoidal' | 'Orthometric'",
    ))
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
pub struct AlignmentPoint {
    pub internal_station: f64,
    pub region_index: usize,
    pub displayed_station: f64,
    pub signed_offset: f64,
    pub northing: f64,
    pub easting: f64,
    pub azimuth_rad: f64,
    pub linear_unit: String,
    pub profile_name: Option<String>,
    pub design_elevation: Option<f64>,
    pub instantaneous_grade: Option<f64>,
    pub legal_notice: String,
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
pub struct StationOffsetResult {
    pub internal_station: f64,
    pub region_index: usize,
    pub displayed_station: f64,
    pub signed_offset: f64,
    pub closest_northing: f64,
    pub closest_easting: f64,
    pub azimuth_rad: f64,
    pub element_kind: String,
    pub linear_unit: String,
    pub profile_name: Option<String>,
    pub design_elevation: Option<f64>,
    pub instantaneous_grade: Option<f64>,
    pub legal_notice: String,
}

#[pyclass(frozen, get_all)]
#[derive(Clone)]
pub struct OemLicenseClaims {
    pub issuer: String,
    pub sdk: String,
    pub company_name: String,
    pub licensed_app_name: String,
    pub plan: String,
    pub session_id: String,
    pub issued_at: String,
    pub expires_at: String,
    pub terms: String,
}

#[pyclass]
pub struct Spcs2022Engine {
    zones: HashMap<String, Spcs2022Zone>,
    order: Vec<String>,
}

impl Spcs2022Engine {
    fn from_vec(parsed: Vec<Spcs2022Zone>) -> Self {
        let mut zones = HashMap::with_capacity(parsed.len());
        let mut order = Vec::with_capacity(parsed.len());
        for z in parsed {
            order.push(z.zone_id.clone());
            zones.insert(z.zone_id.clone(), z);
        }
        Self { zones, order }
    }

    fn resolve_zone(&self, zone_id: &str) -> PyResult<Spcs2022Zone> {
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
        Err(CivilGeodesyError::new_err(format!(
            "Unknown SPCS2022 zone_id '{zone_id}'"
        )))
    }
}

#[pymethods]
impl Spcs2022Engine {
    #[new]
    pub fn new(csv_str: &str) -> PyResult<Self> {
        let parsed = load_zones_csv(csv_str).map_err(map_geodesy_err)?;
        Ok(Self::from_vec(parsed))
    }

    #[staticmethod]
    pub fn from_csv(csv_str: &str) -> PyResult<Self> {
        Self::new(csv_str)
    }

    #[staticmethod]
    pub fn builtin() -> Self {
        Self::from_vec(builtin_zones().to_vec())
    }

    pub fn zone_ids(&self) -> Vec<String> {
        self.order.clone()
    }

    pub fn list_zones(&self) -> Vec<Spcs2022ZoneInfo> {
        self.order
            .iter()
            .filter_map(|id| self.zones.get(id))
            .map(|z| {
                let info = z.info();
                Spcs2022ZoneInfo {
                    zone_code: info.zone_code,
                    zone_id: info.zone_id,
                    zone_name: info.zone_name,
                    zone_type: info.zone_type,
                    state_prefix: info.state_prefix,
                    trf: info.trf.to_string(),
                    proj_type: info.proj_type.to_string(),
                    lat_0_deg: info.lat_0_deg,
                    lon_0_deg: info.lon_0_deg,
                    k_0: info.k_0,
                    alpha_c_deg: info.alpha_c_deg,
                    false_easting_m: info.false_easting_m,
                    false_northing_m: info.false_northing_m,
                    table_version: info.table_version,
                    nsrs_status: info.nsrs_status,
                }
            })
            .collect()
    }

    #[pyo3(signature = (zone_id, lat_deg, lon_deg, epoch=None, unit="Meter"))]
    pub fn project_forward(
        &self,
        zone_id: &str,
        lat_deg: f64,
        lon_deg: f64,
        epoch: Option<f64>,
        unit: &str,
    ) -> PyResult<ProjectedCoordinate2022> {
        let zone = self.resolve_zone(zone_id)?;
        let linear_unit = LinearUnit::from_str(unit).map_err(map_geodesy_err)?;
        let out = zone
            .project_forward(lat_deg, lon_deg, epoch, linear_unit)
            .map_err(map_geodesy_err)?;
        Ok(ProjectedCoordinate2022 {
            zone_id: out.zone_id,
            trf: out.trf.to_string(),
            epoch: out.epoch,
            unit: out.unit.to_string(),
            easting: out.easting,
            northing: out.northing,
            easting_meters: out.easting_meters,
            northing_meters: out.northing_meters,
            point_scale_k: out.point_scale_k,
            convergence_rad: out.convergence_rad,
            convergence_deg: out.convergence_deg,
            nsrs_status: out.nsrs_status,
            parameter_table_version: out.parameter_table_version,
            legal_notice: out.legal_notice,
        })
    }

    #[pyo3(signature = (zone_id, easting, northing, epoch=None, unit="Meter"))]
    pub fn project_inverse(
        &self,
        zone_id: &str,
        easting: f64,
        northing: f64,
        epoch: Option<f64>,
        unit: &str,
    ) -> PyResult<GeodeticCoordinate2022> {
        let zone = self.resolve_zone(zone_id)?;
        let linear_unit = LinearUnit::from_str(unit).map_err(map_geodesy_err)?;
        let out = zone
            .project_inverse(easting, northing, epoch, linear_unit)
            .map_err(map_geodesy_err)?;
        Ok(GeodeticCoordinate2022 {
            zone_id: out.zone_id,
            trf: out.trf.to_string(),
            epoch: out.epoch,
            lat_deg: out.lat_deg,
            lon_deg: out.lon_deg,
            point_scale_k: out.point_scale_k,
            convergence_rad: out.convergence_rad,
            convergence_deg: out.convergence_deg,
            nsrs_status: out.nsrs_status,
            parameter_table_version: out.parameter_table_version,
            legal_notice: out.legal_notice,
        })
    }

    #[pyo3(signature = (zone_id, pivot_lat_deg, pivot_lon_deg, epoch, height_ref))]
    pub fn compute_combined_scale_2022(
        &self,
        zone_id: &str,
        pivot_lat_deg: f64,
        pivot_lon_deg: f64,
        epoch: Option<f64>,
        height_ref: &Bound<'_, PyAny>,
    ) -> PyResult<CombinedScaleReport2022> {
        let zone = self.resolve_zone(zone_id)?;
        let href = parse_height_ref(height_ref)?;
        let r = zone
            .compute_combined_scale(pivot_lat_deg, pivot_lon_deg, epoch, href)
            .map_err(map_geodesy_err)?;
        Ok(CombinedScaleReport2022 {
            zone_id: r.zone_id,
            trf: r.trf.to_string(),
            epoch: r.epoch,
            pivot_lat_deg: r.pivot_lat_deg,
            pivot_lon_deg: r.pivot_lon_deg,
            ellipsoid_height_m: r.ellipsoid_height_m,
            gaussian_radius_m: r.gaussian_radius_m,
            point_scale_k: r.point_scale_k,
            elevation_factor: r.elevation_factor,
            combined_scale_factor: r.combined_scale_factor,
            ground_to_grid_multiplier: r.ground_to_grid_multiplier,
            grid_to_ground_multiplier: r.grid_to_ground_multiplier,
            linear_distortion_ppm: r.linear_distortion_ppm,
            nsrs_status: r.nsrs_status,
            parameter_table_version: r.parameter_table_version,
            legal_notice: r.legal_notice,
        })
    }
}

#[pyclass]
pub struct LandXmlAlignment {
    inner: RustAlignment,
}

#[pymethods]
impl LandXmlAlignment {
    #[new]
    pub fn new(xml_str: &str) -> PyResult<Self> {
        let inner = RustAlignment::from_xml_str(xml_str).map_err(map_align_err)?;
        Ok(Self { inner })
    }

    #[staticmethod]
    pub fn from_xml(xml_str: &str) -> PyResult<Self> {
        Self::new(xml_str)
    }

    #[staticmethod]
    pub fn from_xml_with_tolerance(
        xml_str: &str,
        continuity_tolerance_meters: f64,
    ) -> PyResult<Self> {
        let inner = RustAlignment::from_xml_str_with_options(
            xml_str,
            LandXmlParseOptions {
                continuity_tolerance_meters,
            },
        )
        .map_err(map_align_err)?;
        Ok(Self { inner })
    }

    #[getter]
    pub fn name(&self) -> String {
        self.inner.name.clone()
    }

    #[getter]
    pub fn linear_unit(&self) -> String {
        self.inner.linear_unit.to_string()
    }

    #[getter]
    pub fn sta_start(&self) -> f64 {
        self.inner.sta_start
    }

    #[getter]
    pub fn length(&self) -> f64 {
        self.inner.length
    }

    #[getter]
    pub fn element_count(&self) -> usize {
        self.inner.elements.len()
    }

    pub fn profile_names(&self) -> Vec<String> {
        self.inner
            .profile_names()
            .into_iter()
            .map(String::from)
            .collect()
    }

    pub fn with_profile(&self, profile_name: &str) -> PyResult<Self> {
        let inner = self.inner.with_profile(profile_name).map_err(map_align_err)?;
        Ok(Self { inner })
    }

    pub fn station_offset_to_ne(
        &self,
        internal_sta: f64,
        offset: f64,
    ) -> PyResult<AlignmentPoint> {
        let pt = self
            .inner
            .station_offset_to_ne(internal_sta, offset)
            .map_err(map_align_err)?;
        Ok(AlignmentPoint {
            internal_station: pt.internal_station,
            region_index: pt.region_index,
            displayed_station: pt.displayed_station,
            signed_offset: pt.signed_offset,
            northing: pt.northing,
            easting: pt.easting,
            azimuth_rad: pt.azimuth_rad,
            linear_unit: pt.linear_unit.to_string(),
            profile_name: pt.profile_name,
            design_elevation: pt.design_elevation,
            instantaneous_grade: pt.instantaneous_grade,
            legal_notice: pt.legal_notice,
        })
    }

    pub fn station_offset_to_ne_on_profile(
        &self,
        internal_sta: f64,
        offset: f64,
        profile_name: &str,
    ) -> PyResult<AlignmentPoint> {
        let pt = self
            .inner
            .station_offset_to_ne_on_profile(internal_sta, offset, profile_name)
            .map_err(map_align_err)?;
        Ok(AlignmentPoint {
            internal_station: pt.internal_station,
            region_index: pt.region_index,
            displayed_station: pt.displayed_station,
            signed_offset: pt.signed_offset,
            northing: pt.northing,
            easting: pt.easting,
            azimuth_rad: pt.azimuth_rad,
            linear_unit: pt.linear_unit.to_string(),
            profile_name: pt.profile_name,
            design_elevation: pt.design_elevation,
            instantaneous_grade: pt.instantaneous_grade,
            legal_notice: pt.legal_notice,
        })
    }

    pub fn ne_to_station_offset(
        &self,
        northing: f64,
        easting: f64,
    ) -> PyResult<StationOffsetResult> {
        let res = self
            .inner
            .ne_to_station_offset(northing, easting)
            .map_err(map_align_err)?;
        Ok(StationOffsetResult {
            internal_station: res.internal_station,
            region_index: res.region_index,
            displayed_station: res.displayed_station,
            signed_offset: res.signed_offset,
            closest_northing: res.closest_northing,
            closest_easting: res.closest_easting,
            azimuth_rad: res.azimuth_rad,
            element_kind: res.element_kind,
            linear_unit: res.linear_unit.to_string(),
            profile_name: res.profile_name,
            design_elevation: res.design_elevation,
            instantaneous_grade: res.instantaneous_grade,
            legal_notice: res.legal_notice,
        })
    }

    pub fn ne_to_station_offset_on_profile(
        &self,
        northing: f64,
        easting: f64,
        profile_name: &str,
    ) -> PyResult<StationOffsetResult> {
        let res = self
            .inner
            .ne_to_station_offset_on_profile(northing, easting, profile_name)
            .map_err(map_align_err)?;
        Ok(StationOffsetResult {
            internal_station: res.internal_station,
            region_index: res.region_index,
            displayed_station: res.displayed_station,
            signed_offset: res.signed_offset,
            closest_northing: res.closest_northing,
            closest_easting: res.closest_easting,
            azimuth_rad: res.azimuth_rad,
            element_kind: res.element_kind,
            linear_unit: res.linear_unit.to_string(),
            profile_name: res.profile_name,
            design_elevation: res.design_elevation,
            instantaneous_grade: res.instantaneous_grade,
            legal_notice: res.legal_notice,
        })
    }

    pub fn internal_to_displayed_station(&self, internal_sta: f64) -> PyResult<(usize, f64)> {
        self.inner
            .sta_mapper
            .internal_to_displayed(internal_sta)
            .map_err(map_align_err)
    }

    pub fn displayed_to_internal_station(
        &self,
        region_index: usize,
        displayed_sta: f64,
    ) -> PyResult<f64> {
        self.inner
            .sta_mapper
            .displayed_to_internal(region_index, displayed_sta)
            .map_err(map_align_err)
    }

    pub fn resolve_displayed_station(&self, displayed_sta: f64) -> PyResult<Vec<(usize, f64)>> {
        self.inner
            .sta_mapper
            .resolve_displayed_station(displayed_sta)
            .map_err(map_align_err)
    }
}

#[pyfunction]
#[pyo3(signature = (engine, zone_id, pivot_lat_deg, pivot_lon_deg, epoch, height_ref))]
pub fn compute_combined_scale_2022(
    engine: &Spcs2022Engine,
    zone_id: &str,
    pivot_lat_deg: f64,
    pivot_lon_deg: f64,
    epoch: Option<f64>,
    height_ref: &Bound<'_, PyAny>,
) -> PyResult<CombinedScaleReport2022> {
    engine.compute_combined_scale_2022(zone_id, pivot_lat_deg, pivot_lon_deg, epoch, height_ref)
}

#[pyfunction]
pub fn grid_to_ground_about_pivot(
    grid_n: f64,
    grid_e: f64,
    pivot_grid_n: f64,
    pivot_grid_e: f64,
    csf: f64,
) -> PyResult<(f64, f64)> {
    rust_grid_to_ground(grid_n, grid_e, pivot_grid_n, pivot_grid_e, csf).map_err(map_geodesy_err)
}

#[pyfunction]
pub fn ground_to_grid_about_pivot(
    ground_n: f64,
    ground_e: f64,
    pivot_grid_n: f64,
    pivot_grid_e: f64,
    csf: f64,
) -> PyResult<(f64, f64)> {
    rust_ground_to_grid(ground_n, ground_e, pivot_grid_n, pivot_grid_e, csf).map_err(map_geodesy_err)
}

#[pyfunction]
pub fn convert_nad83_2011_length(value: f64, from_unit: &str, to_unit: &str) -> PyResult<f64> {
    let from = LinearUnit::from_str(from_unit).map_err(map_geodesy_err)?;
    let to = LinearUnit::from_str(to_unit).map_err(map_geodesy_err)?;
    rust_convert_nad83_2011_length(value, from, to).map_err(map_geodesy_err)
}

#[pyfunction]
#[pyo3(signature = (engine, zone_id, alignment, internal_sta, offset, epoch=None))]
pub fn project_alignment_point_to_spcs2022(
    engine: &Spcs2022Engine,
    zone_id: &str,
    alignment: &LandXmlAlignment,
    internal_sta: f64,
    offset: f64,
    epoch: Option<f64>,
) -> PyResult<GeodeticCoordinate2022> {
    let zone = engine.resolve_zone(zone_id)?;
    let unit = match alignment.inner.linear_unit {
        LandXmlLinearUnit::Meter => LinearUnit::Meter,
        LandXmlLinearUnit::InternationalFoot => LinearUnit::InternationalFoot,
        LandXmlLinearUnit::UsSurveyFoot => LinearUnit::UsSurveyFoot,
    };
    validate_spcs2022_unit(unit).map_err(map_geodesy_err)?;
    let pt = alignment
        .inner
        .station_offset_to_ne(internal_sta, offset)
        .map_err(map_align_err)?;
    let geo = zone
        .project_inverse(pt.easting, pt.northing, epoch, unit)
        .map_err(map_geodesy_err)?;
    Ok(GeodeticCoordinate2022 {
        zone_id: geo.zone_id,
        trf: geo.trf.to_string(),
        epoch: geo.epoch,
        lat_deg: geo.lat_deg,
        lon_deg: geo.lon_deg,
        point_scale_k: geo.point_scale_k,
        convergence_rad: geo.convergence_rad,
        convergence_deg: geo.convergence_deg,
        nsrs_status: geo.nsrs_status,
        parameter_table_version: geo.parameter_table_version,
        legal_notice: geo.legal_notice,
    })
}

fn to_py_claims(c: civil_geodesy::OemLicenseClaims) -> OemLicenseClaims {
    OemLicenseClaims {
        issuer: c.issuer,
        sdk: c.sdk,
        company_name: c.company_name,
        licensed_app_name: c.licensed_app_name,
        plan: c.plan,
        session_id: c.session_id,
        issued_at: c.issued_at,
        expires_at: c.expires_at,
        terms: c.terms,
    }
}

#[pyfunction]
pub fn verify_oem_license(token: &str, now_unix_secs: i64) -> PyResult<OemLicenseClaims> {
    let c = rust_verify_oem_license(token, now_unix_secs).map_err(map_geodesy_err)?;
    Ok(to_py_claims(c))
}

#[pyfunction]
pub fn verify_oem_license_with_pubkey(
    token: &str,
    pubkey_bytes: &[u8],
    now_unix_secs: i64,
) -> PyResult<OemLicenseClaims> {
    let pk: [u8; 32] = pubkey_bytes.try_into().map_err(|_| {
        LicenseVerificationError::new_err("pubkey_bytes must be exactly 32 bytes")
    })?;
    let c = rust_verify_oem_license_with_pubkey(token, &pk, now_unix_secs)
        .map_err(map_geodesy_err)?;
    Ok(to_py_claims(c))
}

#[pymodule]
fn civil_coords(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    m.add("CivilGeodesyError", py.get_type::<CivilGeodesyError>())?;
    m.add(
        "UnsupportedUnitInSPCS2022Error",
        py.get_type::<UnsupportedUnitInSPCS2022Error>(),
    )?;
    m.add(
        "MissingCoordinateEpochError",
        py.get_type::<MissingCoordinateEpochError>(),
    )?;
    m.add(
        "InvalidHeightReferenceError",
        py.get_type::<InvalidHeightReferenceError>(),
    )?;
    m.add(
        "LicenseVerificationError",
        py.get_type::<LicenseVerificationError>(),
    )?;
    m.add(
        "LandXmlAlignmentError",
        py.get_type::<LandXmlAlignmentError>(),
    )?;
    m.add(
        "OverlappingVerticalCurveError",
        py.get_type::<OverlappingVerticalCurveError>(),
    )?;
    m.add("GapStationError", py.get_type::<GapStationError>())?;
    m.add(
        "StationOutOfRangeError",
        py.get_type::<StationOutOfRangeError>(),
    )?;
    m.add(
        "MissingOrUnsupportedUnitsError",
        py.get_type::<MissingOrUnsupportedUnitsError>(),
    )?;
    m.add(
        "DiscontinuousCoordGeomError",
        py.get_type::<DiscontinuousCoordGeomError>(),
    )?;
    m.add(
        "ProfileNotFoundError",
        py.get_type::<ProfileNotFoundError>(),
    )?;
    m.add(
        "SAGE_UMBRELLA_PROD_OEM_PUBKEY",
        PyBytes::new(py, &SAGE_UMBRELLA_PROD_OEM_PUBKEY),
    )?;

    m.add_class::<Spcs2022ZoneInfo>()?;
    m.add_class::<ProjectedCoordinate2022>()?;
    m.add_class::<GeodeticCoordinate2022>()?;
    m.add_class::<CombinedScaleReport2022>()?;
    m.add_class::<HeightReference>()?;
    m.add_class::<AlignmentPoint>()?;
    m.add_class::<StationOffsetResult>()?;
    m.add_class::<OemLicenseClaims>()?;
    m.add_class::<Spcs2022Engine>()?;
    m.add_class::<LandXmlAlignment>()?;

    m.add_function(wrap_pyfunction!(compute_combined_scale_2022, m)?)?;
    m.add_function(wrap_pyfunction!(grid_to_ground_about_pivot, m)?)?;
    m.add_function(wrap_pyfunction!(ground_to_grid_about_pivot, m)?)?;
    m.add_function(wrap_pyfunction!(convert_nad83_2011_length, m)?)?;
    m.add_function(wrap_pyfunction!(project_alignment_point_to_spcs2022, m)?)?;
    m.add_function(wrap_pyfunction!(verify_oem_license, m)?)?;
    m.add_function(wrap_pyfunction!(verify_oem_license_with_pubkey, m)?)?;
    Ok(())
}
