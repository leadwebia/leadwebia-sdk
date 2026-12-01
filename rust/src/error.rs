use std::fmt;
use std::time::Duration;

use serde_json::Value;

/// What went wrong. Branch on it, or on [`Error::code`] for the API's exact error code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ErrorKind {
    /// Network error or timeout: the request never got an answer ([`Error::status`] is `None`).
    Connection,
    /// 401 `invalid_api_key`: missing, unknown or revoked key.
    Authentication,
    /// 402 `insufficient_credits`.
    InsufficientCredits,
    /// 403 `paid_plan_required` / `professional_plan_required`.
    PermissionDenied,
    /// 404 `not_found`, `search_not_found`, `lead_not_found`, `report_not_found`.
    NotFound,
    /// 409 `search_exhausted`, `idempotency_conflict`, `report_not_ready`, `integration_not_connected`…
    Conflict,
    /// 422 `validation_error`; [`Error::details`] lists the invalid fields.
    Validation,
    /// 429 `rate_limited` or another limit; [`Error::retry_after`] says when to try again.
    RateLimit,
    /// 5xx: `upstream_error`, `website_unreadable`, `internal_error`…
    Server,
    /// Any other HTTP error status.
    Api,
    /// The answer was not the JSON this client expected.
    Decode,
    /// The client is misconfigured (no API key).
    Config,
    /// [`Searches::wait`](crate::Searches::wait) gave up before the search finished.
    Timeout,
}

/// Error returned by every call. API errors carry the fields of the v1 error envelope
/// `{"error": {"code", "message", "status", "request_id", "docs_url"}}`.
#[derive(Debug, Clone)]
pub struct Error {
    /// Category of the error.
    pub kind: ErrorKind,
    /// Machine-readable code, e.g. `"insufficient_credits"`.
    pub code: Option<String>,
    /// Human-readable explanation.
    pub message: String,
    /// HTTP status; `None` when the API could not be reached.
    pub status: Option<u16>,
    /// Request id to quote to support.
    pub request_id: Option<String>,
    /// Documentation of this error.
    pub docs_url: Option<String>,
    /// Invalid fields on validation errors.
    pub details: Option<Value>,
    /// `Retry-After` header, when sent.
    pub retry_after: Option<Duration>,
}

impl Error {
    pub(crate) fn new(kind: ErrorKind, message: impl Into<String>) -> Self {
        Error {
            kind,
            code: None,
            message: message.into(),
            status: None,
            request_id: None,
            docs_url: None,
            details: None,
            retry_after: None,
        }
    }

    pub(crate) fn kind_for_status(status: u16) -> ErrorKind {
        match status {
            401 => ErrorKind::Authentication,
            402 => ErrorKind::InsufficientCredits,
            403 => ErrorKind::PermissionDenied,
            404 => ErrorKind::NotFound,
            409 => ErrorKind::Conflict,
            422 => ErrorKind::Validation,
            429 => ErrorKind::RateLimit,
            s if s >= 500 => ErrorKind::Server,
            _ => ErrorKind::Api,
        }
    }

    pub(crate) fn retryable(&self) -> bool {
        self.kind == ErrorKind::Connection || matches!(self.status, Some(429 | 502 | 503))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.code, self.status) {
            (Some(code), Some(status)) => write!(f, "{} ({} {})", self.message, status, code),
            _ => f.write_str(&self.message),
        }
    }
}

impl std::error::Error for Error {}

/// `Result` alias of this crate.
pub type Result<T> = std::result::Result<T, Error>;
