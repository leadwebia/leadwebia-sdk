//! Official Rust client for the [LeadWebia API v1](https://leadwebia.com/docs/api).
//!
//! [LeadWebia](https://leadwebia.com) finds local businesses on Google Maps by
//! niche and city, with their emails, phones and a website audit. This crate
//! starts lead searches, reads and filters the leads, sets their CRM status,
//! exports them, pushes them to your tools, builds prospect reports, runs the
//! website tools and verifies webhook deliveries.
//!
//! The client is blocking (built on [`ureq`]): no async runtime needed. From
//! async code, call it inside `tokio::task::spawn_blocking`.
//!
//! # Quick start
//!
//! Create an API key at <https://leadwebia.com/api> and set `LEADWEBIA_API_KEY`.
//!
//! ```no_run
//! use leadwebia::{Client, CreateSearch, LeadListParams};
//!
//! fn main() -> leadwebia::Result<()> {
//!     let client = Client::from_env()?;
//!
//!     // 1. Pick the area
//!     let area = client.locations("Austin", Some("TX"), None)?.data.remove(0);
//!
//!     // 2. Plumbers and roofers without a website, up to 50 businesses
//!     let search = client.searches().create(&CreateSearch {
//!         only_without_website: true,
//!         ..CreateSearch::new(["plumber", "roofing contractor"], [area.area_id], 50)
//!     })?;
//!
//!     // 3. Wait for it and read the leads
//!     client.searches().wait(search.search_id, Default::default())?;
//!     let page = client.leads().list(&LeadListParams {
//!         search_id: Some(search.search_id),
//!         limit: Some(100),
//!         ..Default::default()
//!     })?;
//!     for lead in page.data {
//!         println!("{:?} {:?} {:?}", lead.name, lead.phone, lead.emails);
//!     }
//!     Ok(())
//! }
//! ```
//!
//! # What the client does for you
//!
//! - `Authorization: Bearer lw_live_…` from [`Client::new`] or `LEADWEBIA_API_KEY`.
//! - An `Idempotency-Key` on every credit-spending call ([`Searches::create`],
//!   [`Searches::more`]), reused on retries, so a retry never charges twice.
//! - Retries only on `429` (honouring `Retry-After`, capped at 60 s), `502`,
//!   `503` and network errors (3 by default).
//! - Typed errors: [`Error::kind`] plus the API's [`Error::code`].
//! - [`Leads::iter`] follows the polling cursor; [`verify_signature`] checks
//!   webhook deliveries in constant time.
//!
//! # Errors
//!
//! ```no_run
//! # use leadwebia::{Client, ErrorKind, MoreLeads};
//! # let client = Client::from_env().unwrap();
//! match client.searches().more(123, &MoreLeads::new(100)) {
//!     Ok(search) => println!("loading {} more", search.requested.unwrap_or(0)),
//!     Err(e) if e.kind == ErrorKind::InsufficientCredits => println!("top up: {}", e.message),
//!     Err(e) if e.code.as_deref() == Some("search_exhausted") => println!("area used up"),
//!     Err(e) => eprintln!("{e} (request {:?})", e.request_id),
//! }
//! ```
//!
//! Reference: [OpenAPI document](https://api.leadwebia.com/api/v1/openapi.json) ·
//! [API docs](https://leadwebia.com/docs/api).

// `Error` carries the whole API error envelope; errors are rare, so it is not boxed.
#![allow(clippy::result_large_err)]

mod error;
mod models;
mod resources;
mod transport;
mod webhooks;

use std::sync::Arc;
use std::time::Duration;

pub use error::{Error, ErrorKind, Result};
pub use models::*;
pub use resources::{Exports, Integrations, LeadIter, Leads, Reports, Searches, Tools, WaitOptions, Webhooks};
pub use webhooks::{compute_signature, verify_signature, SIGNATURE_HEADER};

use transport::Transport;

/// Version of this crate.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Production API root.
pub const DEFAULT_BASE_URL: &str = "https://api.leadwebia.com/api/v1";
/// Per-request timeout: website checks with PageSpeed can take ~60 s.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(90);
/// Retries of `429`, `502`, `503` and network errors.
pub const DEFAULT_MAX_RETRIES: u32 = 3;

/// Client for the LeadWebia API v1. Cheap to clone; safe to share between threads.
#[derive(Clone)]
pub struct Client {
    transport: Arc<Transport>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client")
            .field("base_url", &self.transport.base_url)
            .finish_non_exhaustive()
    }
}

impl Client {
    /// Client with this API key and the default settings.
    pub fn new(api_key: impl Into<String>) -> Result<Self> {
        Self::builder().api_key(api_key).build()
    }

    /// Client with the key in `LEADWEBIA_API_KEY`.
    pub fn from_env() -> Result<Self> {
        Self::builder().build()
    }

    /// Builder for custom settings (base URL, timeout, retries, user agent).
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Plan, credits and `paid_features` of the key's account (also a credential test).
    pub fn me(&self) -> Result<Account> {
        self.transport.get("/me", &[])
    }

    /// The account's CRM statuses, in order.
    pub fn lead_statuses(&self) -> Result<Vec<LeadStatus>> {
        self.transport.get("/lead-statuses", &[])
    }

    /// Areas matching a city (country defaults to `US`). Pass their `area_id` to [`Searches::create`].
    pub fn locations(&self, city: &str, state: Option<&str>, country: Option<&str>) -> Result<List<Area>> {
        let mut q = vec![
            ("city", city.to_string()),
            ("country", country.unwrap_or("US").to_string()),
        ];
        if let Some(state) = state {
            q.push(("state", state.to_string()));
        }
        self.transport.get("/locations", &q)
    }

    /// Google Maps lead searches (they spend credits).
    pub fn searches(&self) -> Searches<'_> {
        Searches { t: &self.transport }
    }

    /// Saved leads and their CRM status.
    pub fn leads(&self) -> Leads<'_> {
        Leads { t: &self.transport }
    }

    /// CSV exports (paid plans).
    pub fn exports(&self) -> Exports<'_> {
        Exports { t: &self.transport }
    }

    /// Push leads to the tools connected in the app (Instantly, Google Sheets, webhook).
    pub fn integrations(&self) -> Integrations<'_> {
        Integrations { t: &self.transport }
    }

    /// Prospect reports (online presence audit of one business).
    pub fn reports(&self) -> Reports<'_> {
        Reports { t: &self.transport }
    }

    /// Website check and email finder for any URL (no credits).
    pub fn tools(&self) -> Tools<'_> {
        Tools { t: &self.transport }
    }

    /// Event subscriptions (paid plans).
    pub fn webhooks(&self) -> Webhooks<'_> {
        Webhooks { t: &self.transport }
    }

    /// Shortcut for [`Leads::iter`].
    pub fn iter_leads(&self, since: &str, params: LeadFeedParams) -> LeadIter<'_> {
        self.leads().iter(since, params)
    }
}

/// Settings of a [`Client`].
pub struct ClientBuilder {
    api_key: Option<String>,
    base_url: String,
    timeout: Duration,
    max_retries: u32,
    user_agent: String,
    sleeper: Arc<dyn Fn(Duration) + Send + Sync>,
}

impl Default for ClientBuilder {
    fn default() -> Self {
        ClientBuilder {
            api_key: None,
            base_url: DEFAULT_BASE_URL.to_string(),
            timeout: DEFAULT_TIMEOUT,
            max_retries: DEFAULT_MAX_RETRIES,
            user_agent: format!("leadwebia-rust/{VERSION}"),
            sleeper: Arc::new(std::thread::sleep),
        }
    }
}

impl ClientBuilder {
    /// API key (otherwise `LEADWEBIA_API_KEY`). Create one at <https://leadwebia.com/api>.
    pub fn api_key(mut self, key: impl Into<String>) -> Self {
        self.api_key = Some(key.into());
        self
    }

    /// API root (default [`DEFAULT_BASE_URL`]).
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into().trim_end_matches('/').to_string();
        self
    }

    /// Per-request timeout (default [`DEFAULT_TIMEOUT`]).
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Retries of retryable failures (default 3; 0 disables).
    pub fn max_retries(mut self, n: u32) -> Self {
        self.max_retries = n;
        self
    }

    /// Overrides the `User-Agent` header.
    pub fn user_agent(mut self, ua: impl Into<String>) -> Self {
        self.user_agent = ua.into();
        self
    }

    /// Replaces the function used to wait between retries and polls (for tests).
    #[doc(hidden)]
    pub fn sleeper(mut self, f: impl Fn(Duration) + Send + Sync + 'static) -> Self {
        self.sleeper = Arc::new(f);
        self
    }

    /// Builds the client. Fails with [`ErrorKind::Config`] when there is no API key.
    pub fn build(self) -> Result<Client> {
        let key = self
            .api_key
            .filter(|k| !k.is_empty())
            .or_else(|| std::env::var("LEADWEBIA_API_KEY").ok().filter(|k| !k.is_empty()))
            .ok_or_else(|| {
                Error::new(
                    ErrorKind::Config,
                    "pass an API key or set LEADWEBIA_API_KEY (create a key at https://leadwebia.com/api)",
                )
            })?;
        let transport = Transport::new(
            key,
            self.base_url,
            self.timeout,
            self.max_retries,
            self.user_agent,
            self.sleeper,
        );
        Ok(Client {
            transport: Arc::new(transport),
        })
    }
}
