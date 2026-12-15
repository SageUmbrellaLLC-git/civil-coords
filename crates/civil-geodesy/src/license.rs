use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ed25519_dalek::{Signature, Verifier, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::error::GeodesyError;

const EXPECTED_TOKEN_PREFIX: &str = "CIVIL-OEM-v1";
const EXPECTED_ISSUER: &str = "Sage Umbrella LLC";
const EXPECTED_SDK: &str = "spcs2022_civil_sdk";
const EXPECTED_TERMS: &str = "AS_IS_NO_PLS_PE_STAMP_12MO_FEE_CAP";

/// Pinned Sage Umbrella LLC production Ed25519 verifying key (`32 bytes`).
/// Tokens signed by development or test keys MUST NOT verify against this key.
/// Public Key SHA-256 Fingerprint: `e6e9d0ae3a71fcbd56b7b89e2fb6752f434d8ca85a01e687d857880994fda1f9`
pub const SAGE_UMBRELLA_PROD_OEM_PUBKEY: [u8; 32] = [
    0x8b, 0x95, 0x71, 0xa7, 0x7b, 0x59, 0x95, 0xd4, 0x65, 0x70, 0xa1, 0xd2, 0x1d, 0xe7, 0x66, 0x91,
    0x63, 0x14, 0xee, 0x6d, 0x2c, 0x75, 0xce, 0x1a, 0x47, 0x21, 0xfd, 0x2e, 0x01, 0x2f, 0xd2, 0x82,
];

/// Decoded claims inside a stateless Ed25519 `CIVIL-OEM-v1` license token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

fn parse_iso8601_utc_secs(ts: &str) -> Result<i64, GeodesyError> {
    let trimmed = ts.trim();
    let core = trimmed
        .strip_suffix('Z')
        .ok_or_else(|| {
            GeodesyError::LicenseVerificationError(format!(
                "Timestamp '{ts}' must be UTC ISO-8601 ending in 'Z'"
            ))
        })?
        .split('.')
        .next()
        .unwrap_or("");
    let (date_part, time_part) = core.split_once('T').ok_or_else(|| {
        GeodesyError::LicenseVerificationError(format!("Malformed ISO-8601 timestamp '{ts}'"))
    })?;

    let d_parts: Vec<&str> = date_part.split('-').collect();
    let t_parts: Vec<&str> = time_part.split(':').collect();
    if d_parts.len() != 3 || t_parts.len() != 3 {
        return Err(GeodesyError::LicenseVerificationError(format!(
            "Malformed ISO-8601 date/time in '{ts}'"
        )));
    }

    let year: i64 = d_parts[0]
        .parse()
        .map_err(|_| GeodesyError::LicenseVerificationError("Invalid year".to_string()))?;
    let month: i64 = d_parts[1]
        .parse()
        .map_err(|_| GeodesyError::LicenseVerificationError("Invalid month".to_string()))?;
    let day: i64 = d_parts[2]
        .parse()
        .map_err(|_| GeodesyError::LicenseVerificationError("Invalid day".to_string()))?;
    let hour: i64 = t_parts[0]
        .parse()
        .map_err(|_| GeodesyError::LicenseVerificationError("Invalid hour".to_string()))?;
    let minute: i64 = t_parts[1]
        .parse()
        .map_err(|_| GeodesyError::LicenseVerificationError("Invalid minute".to_string()))?;
    let second: i64 = t_parts[2]
        .parse()
        .map_err(|_| GeodesyError::LicenseVerificationError("Invalid second".to_string()))?;

    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return Err(GeodesyError::LicenseVerificationError(format!(
            "Out-of-range calendar field in '{ts}'"
        )));
    }

    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let m_adj = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * m_adj + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Ok(days * 86400 + hour * 3600 + minute * 60 + second)
}

/// Offline Ed25519 OEM license verification strictly against [`SAGE_UMBRELLA_PROD_OEM_PUBKEY`].
pub fn verify_oem_license(
    token: &str,
    now_unix_secs: i64,
) -> Result<OemLicenseClaims, GeodesyError> {
    verify_oem_license_with_pubkey(token, &SAGE_UMBRELLA_PROD_OEM_PUBKEY, now_unix_secs)
}

/// Offline Ed25519 OEM license verification against an explicit 32-byte verifying key.
/// Primarily intended for custom-key / staging test harnesses.
pub fn verify_oem_license_with_pubkey(
    token: &str,
    pubkey_bytes: &[u8; 32],
    now_unix_secs: i64,
) -> Result<OemLicenseClaims, GeodesyError> {
    if now_unix_secs < 0 {
        return Err(GeodesyError::LicenseVerificationError(
            "now_unix_secs must be non-negative".to_string(),
        ));
    }

    let parts: Vec<&str> = token.trim().split('.').collect();
    if parts.len() != 3 || parts[0] != EXPECTED_TOKEN_PREFIX {
        return Err(GeodesyError::LicenseVerificationError(
            "Malformed OEM license token; expected 'CIVIL-OEM-v1.<payload>.<sig>'".to_string(),
        ));
    }
    let payload_b64 = parts[1];
    let sig_b64 = parts[2];

    let verifying_key = VerifyingKey::from_bytes(pubkey_bytes).map_err(|e| {
        GeodesyError::LicenseVerificationError(format!("Invalid Ed25519 public key bytes: {e}"))
    })?;

    let sig_vec = URL_SAFE_NO_PAD.decode(sig_b64).map_err(|e| {
        GeodesyError::LicenseVerificationError(format!("Invalid base64url signature: {e}"))
    })?;
    let sig_bytes: [u8; 64] = sig_vec.try_into().map_err(|_| {
        GeodesyError::LicenseVerificationError(
            "Ed25519 signature must decode to exactly 64 bytes".to_string(),
        )
    })?;
    let signature = Signature::from_bytes(&sig_bytes);

    let signed_msg = format!("{EXPECTED_TOKEN_PREFIX}.{payload_b64}");
    verifying_key
        .verify(signed_msg.as_bytes(), &signature)
        .map_err(|e| {
            GeodesyError::LicenseVerificationError(format!(
                "Ed25519 signature verification failed: {e}"
            ))
        })?;

    let payload_bytes = URL_SAFE_NO_PAD.decode(payload_b64).map_err(|e| {
        GeodesyError::LicenseVerificationError(format!("Invalid base64url payload: {e}"))
    })?;
    let claims: OemLicenseClaims = serde_json::from_slice(&payload_bytes).map_err(|e| {
        GeodesyError::LicenseVerificationError(format!("Invalid OEM claims JSON: {e}"))
    })?;

    if claims.issuer != EXPECTED_ISSUER {
        return Err(GeodesyError::LicenseVerificationError(format!(
            "Invalid issuer '{}'; expected '{EXPECTED_ISSUER}'",
            claims.issuer
        )));
    }
    if claims.sdk != EXPECTED_SDK {
        return Err(GeodesyError::LicenseVerificationError(format!(
            "Invalid sdk '{}'; expected '{EXPECTED_SDK}'",
            claims.sdk
        )));
    }
    if claims.terms != EXPECTED_TERMS {
        return Err(GeodesyError::LicenseVerificationError(format!(
            "Invalid terms '{}'; expected '{EXPECTED_TERMS}'",
            claims.terms
        )));
    }
    if claims.company_name.trim().is_empty() || claims.licensed_app_name.trim().is_empty() {
        return Err(GeodesyError::LicenseVerificationError(
            "OEM license claims missing company_name or licensed_app_name".to_string(),
        ));
    }

    let exp_sec = parse_iso8601_utc_secs(&claims.expires_at)?;
    if now_unix_secs > exp_sec {
        return Err(GeodesyError::LicenseVerificationError(format!(
            "OEM license expired at {} (checked at unix={now_unix_secs})",
            claims.expires_at
        )));
    }

    Ok(claims)
}

/// Convenience alias for [`verify_oem_license_with_pubkey`] when validating
/// certificates against an explicit 32-byte Ed25519 verifying key in tests or staging.
pub fn verify_license_with_key(
    token: &str,
    pubkey_bytes: &[u8; 32],
    now_unix_secs: i64,
) -> Result<OemLicenseClaims, GeodesyError> {
    verify_oem_license_with_pubkey(token, pubkey_bytes, now_unix_secs)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    #[test]
    fn pinned_prod_pubkey_is_valid_and_not_retired_orphan() {
        let retired_orphan: [u8; 32] = [
            0xa8, 0x3d, 0xb3, 0x9d, 0x74, 0x3b, 0x35, 0x1a, 0x4e, 0x12, 0x49, 0xc5, 0x9c, 0x8f,
            0x05, 0x04, 0xd7, 0x89, 0x74, 0x2c, 0xed, 0xde, 0x89, 0xcc, 0x9d, 0x00, 0xe0, 0x2f,
            0x32, 0x27, 0x68, 0xb0,
        ];
        assert_ne!(SAGE_UMBRELLA_PROD_OEM_PUBKEY, retired_orphan);
        assert_ne!(SAGE_UMBRELLA_PROD_OEM_PUBKEY, [0u8; 32]);
        assert!(VerifyingKey::from_bytes(&SAGE_UMBRELLA_PROD_OEM_PUBKEY).is_ok());
    }

    #[test]
    fn cross_verify_worker_64_hex_seed_signing_logic() {
        // Synthetic test seed (not production); mirrors workers/stripe-oem-checkout/src/index.ts
        // importEd25519Keys (RFC 8410 PKCS#8 prefix + 32-byte seed) -> mintOemCertificate format.
        let seed_hex = concat!(
            "000102030405060708090a0b0c0d0e0f",
            "101112131415161718191a1b1c1d1e1f"
        );
        let seed_vec = hex::decode(seed_hex).expect("64-char hex seed must decode");
        let seed: [u8; 32] = seed_vec.try_into().expect("seed must be 32 bytes");
        let signing_key = SigningKey::from_bytes(&seed);
        let test_pubkey = signing_key.verifying_key().to_bytes();

        let created_sec: i64 = 1_796_240_000;
        let claims = OemLicenseClaims {
            issuer: "Sage Umbrella LLC".to_string(),
            sdk: "spcs2022_civil_sdk".to_string(),
            company_name: "CrossVerify Engineering LLC".to_string(),
            licensed_app_name: "ParcelCAD".to_string(),
            plan: "annual".to_string(),
            session_id: "cs_cross_verify_hex64".to_string(),
            issued_at: "2026-12-02T19:33:20Z".to_string(),
            expires_at: "2027-12-02T19:33:20Z".to_string(),
            terms: "AS_IS_NO_PLS_PE_STAMP_12MO_FEE_CAP".to_string(),
        };

        let payload_b64 = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&claims).unwrap());
        let signing_input = format!("CIVIL-OEM-v1.{payload_b64}");
        let sig = signing_key.sign(signing_input.as_bytes());
        let token = format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(sig.to_bytes()));

        let verified = verify_license_with_key(&token, &test_pubkey, created_sec + 60).unwrap();
        assert_eq!(verified, claims);

        // Isolated test key MUST NOT validate under the pinned production verifying key.
        let err = verify_oem_license(&token, created_sec + 60).unwrap_err();
        assert_eq!(err.error_code(), "LicenseVerificationError");
    }
}
