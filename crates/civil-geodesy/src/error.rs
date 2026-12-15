use thiserror::Error;

/// Domain errors emitted by `civil-geodesy`.
///
/// Every variant exposes a deterministic [`GeodesyError::error_code`] matching
/// the cross-language TypeScript and Python error names.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GeodesyError {
    #[error("UnsupportedUnitInSPCS2022Error: {0}")]
    UnsupportedUnitInSPCS2022Error(String),

    #[error("MissingCoordinateEpochError: {0}")]
    MissingCoordinateEpochError(String),

    #[error("InvalidHeightReferenceError: {0}")]
    InvalidHeightReferenceError(String),

    #[error("InvalidCoordinateError: {0}")]
    InvalidCoordinateError(String),

    #[error("InvalidZoneDefinitionError: {0}")]
    InvalidZoneDefinitionError(String),

    #[error("ProjectionConvergenceError: {0}")]
    ProjectionConvergenceError(String),

    #[error("LicenseVerificationError: {0}")]
    LicenseVerificationError(String),
}

impl GeodesyError {
    /// Returns the exact canonical domain error identifier.
    pub fn error_code(&self) -> &'static str {
        match self {
            Self::UnsupportedUnitInSPCS2022Error(_) => "UnsupportedUnitInSPCS2022Error",
            Self::MissingCoordinateEpochError(_) => "MissingCoordinateEpochError",
            Self::InvalidHeightReferenceError(_) => "InvalidHeightReferenceError",
            Self::InvalidCoordinateError(_) => "InvalidCoordinateError",
            Self::InvalidZoneDefinitionError(_) => "InvalidZoneDefinitionError",
            Self::ProjectionConvergenceError(_) => "ProjectionConvergenceError",
            Self::LicenseVerificationError(_) => "LicenseVerificationError",
        }
    }
}
