use thiserror::Error;

/// Domain errors emitted by `landxml-align`.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum AlignmentError {
    #[error("OverlappingVerticalCurveError: {0}")]
    OverlappingVerticalCurveError(String),

    #[error("StationOutOfRangeError: {0}")]
    StationOutOfRangeError(String),

    #[error("GapStationError: {0}")]
    GapStationError(String),

    #[error("InconsistentGeometryError: {0}")]
    InconsistentGeometryError(String),

    #[error("DiscontinuousCoordGeomError: element #{element_index} start gap {gap_distance:.6} exceeds continuity tolerance {tolerance:.6}")]
    DiscontinuousCoordGeomError {
        element_index: usize,
        gap_distance: f64,
        tolerance: f64,
    },

    #[error("MissingOrUnsupportedUnitsError: {0}")]
    MissingOrUnsupportedUnitsError(String),

    #[error("UnsupportedUnitInSPCS2022Error: {0}")]
    UnsupportedUnitInSPCS2022Error(String),

    #[error("ProfileNotFoundError: {0}")]
    ProfileNotFoundError(String),

    #[error("XmlParseError: {0}")]
    XmlParseError(String),

    #[error("EmptyAlignmentError: {0}")]
    EmptyAlignmentError(String),

    #[error("NonFiniteInputError: {0}")]
    NonFiniteInputError(String),
}

impl AlignmentError {
    /// Returns the exact canonical domain error identifier.
    pub fn error_code(&self) -> &'static str {
        match self {
            Self::OverlappingVerticalCurveError(_) => "OverlappingVerticalCurveError",
            Self::StationOutOfRangeError(_) => "StationOutOfRangeError",
            Self::GapStationError(_) => "GapStationError",
            Self::InconsistentGeometryError(_) => "InconsistentGeometryError",
            Self::DiscontinuousCoordGeomError { .. } => "DiscontinuousCoordGeomError",
            Self::MissingOrUnsupportedUnitsError(_) => "MissingOrUnsupportedUnitsError",
            Self::UnsupportedUnitInSPCS2022Error(_) => "UnsupportedUnitInSPCS2022Error",
            Self::ProfileNotFoundError(_) => "ProfileNotFoundError",
            Self::XmlParseError(_) => "XmlParseError",
            Self::EmptyAlignmentError(_) => "EmptyAlignmentError",
            Self::NonFiniteInputError(_) => "NonFiniteInputError",
        }
    }
}
