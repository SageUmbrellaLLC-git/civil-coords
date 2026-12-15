use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::error::GeodesyError;

/// Exact International Foot length in meters (`0.3048 m`).
pub const INTERNATIONAL_FOOT_METERS: f64 = 0.3048;

/// Exact U.S. Survey Foot length in meters (`1200.0 / 3937.0 m`).
/// Strictly forbidden in `SPCS2022` / `2022`-TRF operations.
pub const US_SURVEY_FOOT_METERS: f64 = 1200.0 / 3937.0;

/// Explicit linear measurement unit. Never assumed implicitly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum LinearUnit {
    Meter,
    InternationalFoot,
    UsSurveyFoot,
}

impl LinearUnit {
    /// Returns the exact conversion multiplier to meters.
    pub fn meters_per_unit(self) -> f64 {
        match self {
            Self::Meter => 1.0,
            Self::InternationalFoot => INTERNATIONAL_FOOT_METERS,
            Self::UsSurveyFoot => US_SURVEY_FOOT_METERS,
        }
    }

    /// Converts a metric length into this unit.
    pub fn from_meters(self, meters: f64) -> f64 {
        meters / self.meters_per_unit()
    }

    /// Converts a value in this unit into meters.
    pub fn to_meters(self, value: f64) -> f64 {
        value * self.meters_per_unit()
    }
}

impl fmt::Display for LinearUnit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Meter => write!(f, "Meter"),
            Self::InternationalFoot => write!(f, "InternationalFoot"),
            Self::UsSurveyFoot => write!(f, "UsSurveyFoot"),
        }
    }
}

impl FromStr for LinearUnit {
    type Err = GeodesyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "m" | "meter" | "meters" | "metre" | "metres" => Ok(Self::Meter),
            "ifoot" | "ft" | "internationalfoot" | "international_foot" | "intl_foot" => {
                Ok(Self::InternationalFoot)
            }
            "ussurveyfoot" | "us_survey_foot" | "sfoot" | "usft" | "survey_foot" => {
                Ok(Self::UsSurveyFoot)
            }
            other => Err(GeodesyError::InvalidCoordinateError(format!(
                "Unrecognized LinearUnit '{other}'. Must explicitly specify Meter, InternationalFoot, or UsSurveyFoot."
            ))),
        }
    }
}

/// Hard-fail zero-ambiguity guard forbidding U.S. Survey Foot in SPCS2022 / 2022-TRF.
pub fn validate_spcs2022_unit(unit: LinearUnit) -> Result<(), GeodesyError> {
    if unit == LinearUnit::UsSurveyFoot {
        return Err(GeodesyError::UnsupportedUnitInSPCS2022Error(
            "LinearUnit::UsSurveyFoot (1200/3937 m) is deprecated and forbidden in SPCS2022 / 2022-TRF operations; use Meter or InternationalFoot (0.3048 m exact)."
                .to_string(),
        ));
    }
    Ok(())
}

/// Exact linear unit converter strictly scoped to legacy `NAD 83(2011)` workflows.
pub fn convert_nad83_2011_length(
    value: f64,
    from: LinearUnit,
    to: LinearUnit,
) -> Result<f64, GeodesyError> {
    if !value.is_finite() {
        return Err(GeodesyError::InvalidCoordinateError(
            "Length value for NAD 83(2011) conversion must be finite".to_string(),
        ));
    }
    let meters = from.to_meters(value);
    Ok(to.from_meters(meters))
}
