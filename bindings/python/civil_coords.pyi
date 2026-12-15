from typing import Literal, Optional, TypedDict, Union

LinearUnitName = Literal["Meter", "InternationalFoot", "UsSurveyFoot"]

SAGE_UMBRELLA_PROD_OEM_PUBKEY: bytes

class EllipsoidalHeightDict(TypedDict):
    type: Literal["Ellipsoidal"]
    h_meters: float

class OrthometricHeightDict(TypedDict):
    type: Literal["Orthometric"]
    h_ortho_meters: float
    geoid_undulation_n_meters: float

HeightReferenceInput = Union[HeightReference, EllipsoidalHeightDict, OrthometricHeightDict]

class CivilGeodesyError(ValueError): ...
class UnsupportedUnitInSPCS2022Error(ValueError): ...
class MissingCoordinateEpochError(ValueError): ...
class InvalidHeightReferenceError(ValueError): ...
class LicenseVerificationError(ValueError): ...
class LandXmlAlignmentError(ValueError): ...
class OverlappingVerticalCurveError(ValueError): ...
class GapStationError(ValueError): ...
class StationOutOfRangeError(ValueError): ...
class MissingOrUnsupportedUnitsError(ValueError): ...
class DiscontinuousCoordGeomError(ValueError): ...
class ProfileNotFoundError(ValueError): ...

class Spcs2022ZoneInfo:
    zone_code: str
    zone_id: str
    zone_name: str
    zone_type: str
    state_prefix: str
    trf: str
    proj_type: str
    lat_0_deg: float
    lon_0_deg: float
    k_0: float
    alpha_c_deg: float
    false_easting_m: float
    false_northing_m: float
    table_version: str
    nsrs_status: Literal["NGS_BETA_PRE_FINAL"]

class ProjectedCoordinate2022:
    zone_id: str
    trf: str
    epoch: float
    unit: str
    easting: float
    northing: float
    easting_meters: float
    northing_meters: float
    point_scale_k: float
    convergence_rad: float
    convergence_deg: float
    nsrs_status: Literal["NGS_BETA_PRE_FINAL"]
    parameter_table_version: str
    legal_notice: str

class GeodeticCoordinate2022:
    zone_id: str
    trf: str
    epoch: float
    lat_deg: float
    lon_deg: float
    point_scale_k: float
    convergence_rad: float
    convergence_deg: float
    nsrs_status: Literal["NGS_BETA_PRE_FINAL"]
    parameter_table_version: str
    legal_notice: str

class CombinedScaleReport2022:
    zone_id: str
    trf: str
    epoch: float
    pivot_lat_deg: float
    pivot_lon_deg: float
    ellipsoid_height_m: float
    gaussian_radius_m: float
    point_scale_k: float
    elevation_factor: float
    combined_scale_factor: float
    ground_to_grid_multiplier: float
    grid_to_ground_multiplier: float
    linear_distortion_ppm: float
    nsrs_status: Literal["NGS_BETA_PRE_FINAL"]
    parameter_table_version: str
    legal_notice: str

class HeightReference:
    kind: str
    h_meters: Optional[float]
    h_ortho_meters: Optional[float]
    geoid_undulation_n_meters: Optional[float]
    @staticmethod
    def ellipsoidal(h_meters: float) -> HeightReference: ...
    @staticmethod
    def orthometric(h_ortho_meters: float, geoid_undulation_n_meters: float) -> HeightReference: ...

class AlignmentPoint:
    internal_station: float
    region_index: int
    displayed_station: float
    signed_offset: float
    northing: float
    easting: float
    azimuth_rad: float
    linear_unit: str
    profile_name: Optional[str]
    design_elevation: Optional[float]
    instantaneous_grade: Optional[float]
    legal_notice: str

class StationOffsetResult:
    internal_station: float
    region_index: int
    displayed_station: float
    signed_offset: float
    closest_northing: float
    closest_easting: float
    azimuth_rad: float
    element_kind: str
    linear_unit: str
    profile_name: Optional[str]
    design_elevation: Optional[float]
    instantaneous_grade: Optional[float]
    legal_notice: str

class OemLicenseClaims:
    issuer: str
    sdk: str
    company_name: str
    licensed_app_name: str
    plan: str
    session_id: str
    issued_at: str
    expires_at: str
    terms: str

class Spcs2022Engine:
    def __init__(self, csv_str: str) -> None: ...
    @staticmethod
    def from_csv(csv_str: str) -> Spcs2022Engine: ...
    @staticmethod
    def builtin() -> Spcs2022Engine: ...
    def zone_ids(self) -> list[str]: ...
    def list_zones(self) -> list[Spcs2022ZoneInfo]: ...
    def project_forward(
        self,
        zone_id: str,
        lat_deg: float,
        lon_deg: float,
        epoch: Optional[float] = None,
        unit: LinearUnitName = "Meter",
    ) -> ProjectedCoordinate2022: ...
    def project_inverse(
        self,
        zone_id: str,
        easting: float,
        northing: float,
        epoch: Optional[float] = None,
        unit: LinearUnitName = "Meter",
    ) -> GeodeticCoordinate2022: ...
    def compute_combined_scale_2022(
        self,
        zone_id: str,
        pivot_lat_deg: float,
        pivot_lon_deg: float,
        epoch: Optional[float],
        height_ref: HeightReferenceInput,
    ) -> CombinedScaleReport2022: ...

class LandXmlAlignment:
    def __init__(self, xml_str: str) -> None: ...
    @staticmethod
    def from_xml(xml_str: str) -> LandXmlAlignment: ...
    @staticmethod
    def from_xml_with_tolerance(
        xml_str: str, continuity_tolerance_meters: float
    ) -> LandXmlAlignment: ...
    @property
    def name(self) -> str: ...
    @property
    def linear_unit(self) -> str: ...
    @property
    def sta_start(self) -> float: ...
    @property
    def length(self) -> float: ...
    @property
    def element_count(self) -> int: ...
    def profile_names(self) -> list[str]: ...
    def with_profile(self, profile_name: str) -> LandXmlAlignment: ...
    def station_offset_to_ne(self, internal_sta: float, offset: float) -> AlignmentPoint: ...
    def station_offset_to_ne_on_profile(
        self, internal_sta: float, offset: float, profile_name: str
    ) -> AlignmentPoint: ...
    def ne_to_station_offset(self, northing: float, easting: float) -> StationOffsetResult: ...
    def ne_to_station_offset_on_profile(
        self, northing: float, easting: float, profile_name: str
    ) -> StationOffsetResult: ...
    def internal_to_displayed_station(self, internal_sta: float) -> tuple[int, float]: ...
    def displayed_to_internal_station(self, region_index: int, displayed_sta: float) -> float: ...
    def resolve_displayed_station(self, displayed_sta: float) -> list[tuple[int, float]]: ...

def compute_combined_scale_2022(
    engine: Spcs2022Engine,
    zone_id: str,
    pivot_lat_deg: float,
    pivot_lon_deg: float,
    epoch: Optional[float],
    height_ref: HeightReferenceInput,
) -> CombinedScaleReport2022: ...

def grid_to_ground_about_pivot(
    grid_n: float,
    grid_e: float,
    pivot_grid_n: float,
    pivot_grid_e: float,
    csf: float,
) -> tuple[float, float]: ...

def ground_to_grid_about_pivot(
    ground_n: float,
    ground_e: float,
    pivot_grid_n: float,
    pivot_grid_e: float,
    csf: float,
) -> tuple[float, float]: ...

def convert_nad83_2011_length(
    value: float,
    from_unit: LinearUnitName,
    to_unit: LinearUnitName,
) -> float: ...

def project_alignment_point_to_spcs2022(
    engine: Spcs2022Engine,
    zone_id: str,
    alignment: LandXmlAlignment,
    internal_sta: float,
    offset: float,
    epoch: Optional[float] = None,
) -> GeodeticCoordinate2022: ...

def verify_oem_license(token: str, now_unix_secs: int) -> OemLicenseClaims: ...

def verify_oem_license_with_pubkey(
    token: str, pubkey_bytes: bytes, now_unix_secs: int
) -> OemLicenseClaims: ...
