//! HTTP transport: auth header, JSON, typed errors and retries.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::error::{Error, ErrorKind, Result};

pub(crate) const MAX_RETRY_AFTER: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Method {
    Get,
    Post,
    Patch,
    Delete,
}

pub(crate) struct Transport {
    api_key: String,
    pub(crate) base_url: String,
    max_retries: u32,
    user_agent: String,
    pub(crate) sleeper: Arc<dyn Fn(Duration) + Send + Sync>,
    agent: ureq::Agent,
}

impl Transport {
    pub(crate) fn new(
        api_key: String,
        base_url: String,
        timeout: Duration,
        max_retries: u32,
        user_agent: String,
        sleeper: Arc<dyn Fn(Duration) + Send + Sync>,
    ) -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(timeout))
            .http_status_as_error(false)
            .build()
            .into();
        Transport {
            api_key,
            base_url,
            max_retries,
            user_agent,
            sleeper,
            agent,
        }
    }

    pub(crate) fn get<T: DeserializeOwned>(&self, path: &str, query: &[(&str, String)]) -> Result<T> {
        self.request(Method::Get, path, query, None::<&()>, None)
    }

    pub(crate) fn post<T: DeserializeOwned, B: Serialize + ?Sized>(&self, path: &str, body: Option<&B>) -> Result<T> {
        self.request(Method::Post, path, &[], body, None)
    }

    pub(crate) fn request<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&B>,
        idempotency_key: Option<&str>,
    ) -> Result<T> {
        let payload = match body {
            Some(b) => {
                Some(serde_json::to_vec(b).map_err(|e| Error::new(ErrorKind::Decode, format!("encode request: {e}")))?)
            }
            None => None,
        };
        let mut url = format!("{}{}", self.base_url, path);
        if !query.is_empty() {
            let qs: Vec<String> = query
                .iter()
                .map(|(k, v)| format!("{}={}", encode(k), encode(v)))
                .collect();
            url.push('?');
            url.push_str(&qs.join("&"));
        }
        let mut attempt = 0;
        loop {
            match self.send(method, &url, payload.as_deref(), idempotency_key) {
                Ok(text) => {
                    let text = if text.trim().is_empty() { "null" } else { text.as_str() };
                    return serde_json::from_str(text)
                        .map_err(|e| Error::new(ErrorKind::Decode, format!("unexpected answer from {path}: {e}")));
                }
                Err(e) if e.retryable() && attempt < self.max_retries => {
                    (self.sleeper)(retry_delay(attempt, e.retry_after));
                    attempt += 1;
                }
                Err(e) => return Err(e),
            }
        }
    }

    fn send(&self, method: Method, url: &str, payload: Option<&[u8]>, idempotency_key: Option<&str>) -> Result<String> {
        let auth = format!("Bearer {}", self.api_key);
        macro_rules! headers {
            ($rb:expr) => {{
                let mut rb = $rb
                    .header("Authorization", auth.as_str())
                    .header("Accept", "application/json")
                    .header("User-Agent", self.user_agent.as_str());
                if let Some(key) = idempotency_key {
                    rb = rb.header("Idempotency-Key", key);
                }
                rb
            }};
        }
        macro_rules! with_body {
            ($rb:expr) => {{
                let rb = headers!($rb);
                match payload {
                    Some(bytes) => rb.header("Content-Type", "application/json").send(bytes),
                    None => rb.send_empty(),
                }
            }};
        }
        let result = match method {
            Method::Get => headers!(self.agent.get(url)).call(),
            Method::Delete => headers!(self.agent.delete(url)).call(),
            Method::Post => with_body!(self.agent.post(url)),
            Method::Patch => with_body!(self.agent.patch(url)),
        };
        let mut response =
            result.map_err(|e| Error::new(ErrorKind::Connection, format!("could not reach LeadWebia: {e}")))?;
        let status = response.status().as_u16();
        let header = |name: &str| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let retry_after = header("retry-after")
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|s| *s >= 0.0);
        let request_id = header("x-request-id");
        let text = response.body_mut().read_to_string().map_err(|e| {
            Error::new(
                ErrorKind::Connection,
                format!("could not read the LeadWebia answer: {e}"),
            )
        })?;
        if status < 300 {
            return Ok(text);
        }
        let mut err = Error::new(Error::kind_for_status(status), format!("HTTP {status}"));
        err.status = Some(status);
        err.retry_after = retry_after.map(Duration::from_secs_f64);
        if let Ok(Value::Object(mut root)) = serde_json::from_str::<Value>(&text) {
            if let Some(Value::Object(mut body)) = root.remove("error") {
                let mut take = |k: &str| match body.remove(k) {
                    Some(Value::String(s)) if !s.is_empty() => Some(s),
                    _ => None,
                };
                if let Some(message) = take("message") {
                    err.message = message;
                }
                err.code = take("code");
                err.request_id = take("request_id");
                err.docs_url = take("docs_url");
                err.details = body.remove("details").filter(|v| !v.is_null());
            }
        }
        if err.request_id.is_none() {
            err.request_id = request_id;
        }
        Err(err)
    }
}

pub(crate) fn retry_delay(attempt: u32, retry_after: Option<Duration>) -> Duration {
    if let Some(wait) = retry_after {
        return wait.min(MAX_RETRY_AFTER);
    }
    let backoff = (0.5 * 2f64.powi(attempt as i32)).min(8.0);
    Duration::from_secs_f64(backoff + (random_u64() % 250) as f64 / 1000.0)
}

/// Percent-encodes a path segment or query component (RFC 3986 unreserved characters kept).
pub(crate) fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Non-cryptographic randomness from the std hasher's per-process random keys.
fn random_u64() -> u64 {
    let mut h = RandomState::new().build_hasher();
    h.write_u128(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0),
    );
    h.finish()
}

/// A random UUID v4 for `Idempotency-Key`.
pub(crate) fn new_idempotency_key() -> String {
    let mut b = [0u8; 16];
    b[..8].copy_from_slice(&random_u64().to_le_bytes());
    b[8..].copy_from_slice(&random_u64().to_le_bytes());
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let hex: String = b.iter().map(|x| format!("{x:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}
