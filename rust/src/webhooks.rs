//! Webhook signature verification.

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

/// Header LeadWebia signs webhook deliveries with.
pub const SIGNATURE_HEADER: &str = "X-LeadWebia-Signature";

fn mac(raw_body: &[u8], secret: &str) -> Hmac<Sha256> {
    let mut mac =
        <Hmac<Sha256> as KeyInit>::new_from_slice(secret.as_bytes()).expect("HMAC accepts keys of any length");
    mac.update(raw_body);
    mac
}

/// `sha256=<hex HMAC-SHA256 of the raw body>`, as LeadWebia sends it.
pub fn compute_signature(raw_body: &[u8], secret: &str) -> String {
    let digest = mac(raw_body, secret).finalize().into_bytes();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("sha256={hex}")
}

/// True when `header` (the `X-LeadWebia-Signature` value) matches the raw request
/// body signed with the webhook's `signing_secret`. Pass the body exactly as
/// received, before any JSON parsing. The comparison is constant-time.
///
/// ```
/// let body = br#"{"id":"evt_1","type":"lead.created","api_version":"v1","data":{}}"#;
/// let header = leadwebia::compute_signature(body, "whsec_test");
/// assert!(leadwebia::verify_signature(body, Some(&header), "whsec_test"));
/// assert!(!leadwebia::verify_signature(body, Some(&header), "other"));
/// ```
pub fn verify_signature(raw_body: &[u8], header: Option<&str>, secret: &str) -> bool {
    let Some(header) = header else { return false };
    if secret.is_empty() {
        return false;
    }
    let Some(hex) = header.trim().strip_prefix("sha256=") else {
        return false;
    };
    let Some(expected) = decode_hex(hex) else { return false };
    mac(raw_body, secret).verify_slice(&expected).is_ok()
}

fn decode_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}
