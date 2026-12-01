//! Response models (from the OpenAPI document) and request parameters.
//!
//! Nullable fields are `Option`s; open-ended objects are [`serde_json::Value`] /
//! [`JsonMap`]. Unknown fields are ignored, so new API fields never break you.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A JSON object.
pub type JsonMap = serde_json::Map<String, Value>;

/// `GET /me`: plan, credits and paid features of the key's account.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Account {
    pub user_id: String,
    pub email: Option<String>,
    pub plan: String,
    pub paid_features: bool,
    pub credits: i64,
    pub pack_credits: i64,
    pub report_cost: i64,
    pub max_running_searches: i64,
    pub integrations: Vec<String>,
    pub app_url: String,
    pub plans_url: String,
}

/// One CRM status of the account.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct LeadStatus {
    pub id: String,
    pub title: String,
    pub color: Option<String>,
    pub position: Option<i64>,
}

/// A search area returned by `GET /locations`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Area {
    pub area_id: String,
    pub name: String,
    pub state: Option<String>,
    pub country: String,
    pub population: Option<i64>,
    pub points: i64,
}

/// A list wrapped in `{"data": [...]}`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[non_exhaustive]
pub struct List<T> {
    pub data: Vec<T>,
}

/// An offset-paginated list.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[non_exhaustive]
pub struct Page<T> {
    pub data: Vec<T>,
    #[serde(default)]
    pub total: i64,
    #[serde(default)]
    pub offset: i64,
    #[serde(default)]
    pub next_offset: Option<i64>,
    #[serde(default)]
    pub has_more: bool,
}

/// One page of a cursor feed: store `next_cursor` and ask again while `has_more`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[non_exhaustive]
pub struct Feed<T> {
    pub data: Vec<T>,
    #[serde(default)]
    pub next_cursor: Option<String>,
    #[serde(default)]
    pub has_more: bool,
}

/// Options a search was started with.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct SearchFilters {
    pub only_without_website: bool,
    pub only_with_email: bool,
    pub include_pagespeed: bool,
    pub language: Option<String>,
}

/// A lead search. `status`: `queued`, `running`, `delivered`, `completed` or `failed`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Search {
    pub search_id: i64,
    pub status: String,
    pub niches: Vec<String>,
    pub location: Option<String>,
    pub filters: SearchFilters,
    pub requested: Option<i64>,
    pub delivered: i64,
    pub credits_reserved: Option<i64>,
    pub credits_charged: Option<i64>,
    pub progress_pct: Option<i64>,
    pub phase: Option<String>,
    pub area_used_up: bool,
    pub error: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub finished_at: Option<String>,
    pub latest_run_id: Option<String>,
    pub app_url: String,
}

impl Search {
    /// `delivered`, `completed`, `failed` or `cancelled`.
    pub fn is_finished(&self) -> bool {
        matches!(self.status.as_str(), "delivered" | "completed" | "failed" | "cancelled")
    }
}

/// One run (the first one or a "more" run) of a search.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct SearchRun {
    pub run_id: String,
    pub kind: Option<String>,
    pub status: String,
    pub requested: Option<i64>,
    pub delivered: i64,
    pub credits_reserved: Option<i64>,
    pub credits_charged: Option<i64>,
    pub error: Option<String>,
    pub created_at: Option<String>,
    pub finished_at: Option<String>,
}

/// A lead as listed by `GET /leads`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct LeadBrief {
    pub place_id: String,
    pub name: Option<String>,
    pub category: Option<String>,
    pub city: Option<String>,
    pub state: Option<String>,
    pub rating: Option<f64>,
    pub user_ratings_total: Option<i64>,
    pub website: Option<String>,
    pub has_website: bool,
    pub phone: Option<String>,
    pub emails: Vec<String>,
    pub status: Option<String>,
    pub cms: Option<String>,
    pub cms_outdated: Option<bool>,
    pub niche: Option<String>,
    pub google_maps_url: Option<String>,
    pub search_id: Option<i64>,
    pub saved_at: Option<String>,
}

/// The full lead of `GET /leads/{place_id}` (also the `data` of a `lead.created` webhook).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Lead {
    #[serde(flatten)]
    pub brief: LeadBrief,
    pub vicinity: Option<String>,
    pub postal_code: Option<String>,
    pub phone_e164: Option<String>,
    pub facebook: Option<String>,
    pub instagram: Option<String>,
    pub linkedin: Option<String>,
    pub twitter: Option<String>,
    pub tiktok: Option<String>,
    pub youtube: Option<String>,
    pub performance: Option<f64>,
    pub accessibility: Option<f64>,
    pub best_practices: Option<f64>,
    pub seo: Option<f64>,
    pub cms_version: Option<String>,
    pub ads: Vec<String>,
    pub technologies: Vec<String>,
    pub website_is_social_or_directory: Option<bool>,
    pub is_claimed: Option<bool>,
    pub outreach_subject: Option<String>,
    pub outreach_message: Option<String>,
    pub leadwebia_url: Option<String>,
    pub pagespeed: Option<Value>,
    pub core_web_vitals_mobile: Option<Value>,
    pub location: Option<Value>,
}

impl std::ops::Deref for Lead {
    type Target = LeadBrief;
    fn deref(&self) -> &LeadBrief {
        &self.brief
    }
}

/// Answer of bulk lead operations.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Count {
    pub updated: Option<i64>,
    pub deleted: Option<i64>,
}

/// An AI-written cold email for a lead.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct OutreachMessage {
    pub place_id: String,
    pub subject: String,
    pub message: String,
    pub language: String,
    pub issues_mentioned: Vec<String>,
}

/// A CSV export: a temporary download URL.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Export {
    pub count: i64,
    pub url: Option<String>,
    pub filename: Option<String>,
    pub expires_at: Option<String>,
}

/// Campaigns or spreadsheets of an integration.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Targets {
    pub kind: String,
    pub targets: Vec<JsonMap>,
    pub default_id: Option<String>,
}

/// State of a send to an integration.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct SendResult {
    pub kind: String,
    pub status: String,
    pub task_id: Option<String>,
    pub counts: JsonMap,
}

/// Google Maps candidates for a business name + city.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Lookup {
    pub lookup_id: Option<String>,
    pub candidates: Vec<JsonMap>,
}

/// A prospect report. `status`: `queued`, `running`, `ready` or `failed`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Report {
    pub place_id: String,
    pub status: String,
    pub score: Option<f64>,
    pub grade: Option<String>,
    pub generated_at: Option<String>,
    pub credits_left: Option<i64>,
    pub report_cost: i64,
    pub summary: Option<Value>,
    pub data: Option<Value>,
    pub app_url: String,
}

/// A share link or PDF of a report.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Shared {
    pub format: String,
    pub status: String,
    pub url: Option<String>,
}

/// Result of `POST /tools/website-check`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct WebsiteCheck {
    pub url: String,
    pub technologies: JsonMap,
    pub ssl: JsonMap,
    pub pagespeed: Option<Value>,
}

/// Result of `POST /tools/emails`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct WebsiteContacts {
    pub domain: String,
    pub emails: Vec<String>,
    pub phones: Vec<String>,
    pub socials: JsonMap,
    pub contact_page: Option<String>,
    pub pages_checked: Vec<String>,
}

/// An event subscription.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Webhook {
    pub id: String,
    pub url: String,
    pub events: Vec<String>,
    pub description: Option<String>,
    pub enabled: bool,
    pub disabled_reason: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// A new webhook. `signing_secret` is shown only once: store it.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct WebhookCreated {
    #[serde(flatten)]
    pub webhook: Webhook,
    pub signing_secret: String,
}

/// The receiver's answer to a test ping.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct WebhookTest {
    pub ok: bool,
    pub status_code: Option<i64>,
    pub error: Option<String>,
}

/// One webhook delivery.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Delivery {
    pub event_id: String,
    pub event_type: String,
    pub status: String,
    pub attempts: i64,
    pub response_status: Option<i64>,
    pub ms: Option<i64>,
    pub error: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
}

/// Body of a webhook delivery. `data` is a [`Lead`] for `lead.created` and a
/// [`Search`] for `search.*`: decode it with `serde_json::from_value`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
#[non_exhaustive]
pub struct Event {
    pub id: String,
    #[serde(rename = "type")]
    pub event_type: String,
    pub created_at: Option<String>,
    pub api_version: String,
    pub data: Value,
}

// ------------------------------------------------------------------ requests

/// Body of `POST /searches`. Build it with [`CreateSearch::new`] and struct update syntax:
///
/// ```
/// use leadwebia::CreateSearch;
/// let params = CreateSearch {
///     only_without_website: true,
///     ..CreateSearch::new(["plumber"], ["area_123"], 50)
/// };
/// ```
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct CreateSearch {
    /// 1–5 business types, e.g. `"plumber"`.
    pub niches: Vec<String>,
    /// 1–20 `area_id`s from [`Client::locations`](crate::Client::locations).
    pub area_ids: Vec<String>,
    /// Credits reserved; 1 is charged per business delivered.
    pub max_leads: u32,
    pub only_without_website: bool,
    pub only_with_email: bool,
    pub include_pagespeed: bool,
    pub language: String,
    /// Generated when `None` and reused on automatic retries.
    #[serde(skip)]
    pub idempotency_key: Option<String>,
}

impl CreateSearch {
    /// Required fields; the rest default to `false` / `"en"`.
    pub fn new<N, A>(niches: N, area_ids: A, max_leads: u32) -> Self
    where
        N: IntoIterator,
        N::Item: Into<String>,
        A: IntoIterator,
        A::Item: Into<String>,
    {
        CreateSearch {
            niches: niches.into_iter().map(Into::into).collect(),
            area_ids: area_ids.into_iter().map(Into::into).collect(),
            max_leads,
            only_without_website: false,
            only_with_email: false,
            include_pagespeed: false,
            language: "en".into(),
            idempotency_key: None,
        }
    }
}

/// Body of `POST /searches/{id}/more`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MoreLeads {
    pub max_leads: u32,
    pub only_without_website: bool,
    pub include_pagespeed: bool,
    pub language: String,
    /// Generated when `None` and reused on automatic retries.
    #[serde(skip)]
    pub idempotency_key: Option<String>,
}

impl MoreLeads {
    /// `max_leads` more businesses; the rest default to `false` / `"en"`.
    pub fn new(max_leads: u32) -> Self {
        MoreLeads {
            max_leads,
            only_without_website: false,
            include_pagespeed: false,
            language: "en".into(),
            idempotency_key: None,
        }
    }
}

/// Filters of `GET /searches`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchListParams {
    /// 1–100, default 25.
    pub limit: Option<u32>,
    pub offset: Option<u32>,
    /// `queued`, `running`, `delivered`, `completed` or `failed`.
    pub status: Option<String>,
}

/// Filters of `GET /leads`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LeadListParams {
    pub search_id: Option<i64>,
    /// `any`, `without`, `with` or `social_or_directory`.
    pub website: Option<String>,
    /// CRM status id or title, or `none`.
    pub status: Option<String>,
    /// Part of the business name.
    pub q: Option<String>,
    pub cms: Option<String>,
    pub cms_outdated: Option<bool>,
    pub uses_ads: Option<bool>,
    pub has_email: Option<bool>,
    /// `newest`, `rating`, `reviews`, `name` or `status`.
    pub sort: Option<String>,
    /// 1–100, default 25.
    pub limit: Option<u32>,
    pub offset: Option<u32>,
}

/// Filters of the polling feed (`GET /leads?since=`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LeadFeedParams {
    pub search_id: Option<i64>,
    pub q: Option<String>,
    pub limit: Option<u32>,
}

/// Which leads a bulk operation, export or send applies to: up to 500 `place_ids`
/// (5,000 for exports), or every lead of `search_id`.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct LeadSelection {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub place_ids: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub search_id: Option<i64>,
}

impl LeadSelection {
    /// Every lead of a search.
    pub fn search(search_id: i64) -> Self {
        LeadSelection {
            place_ids: None,
            search_id: Some(search_id),
        }
    }

    /// These leads.
    pub fn places<I>(place_ids: I) -> Self
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        LeadSelection {
            place_ids: Some(place_ids.into_iter().map(Into::into).collect()),
            search_id: None,
        }
    }
}

/// Personalisation of the outreach message.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct OutreachParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sender_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agency_name: Option<String>,
}

/// Body of `POST /integrations/{kind}/send`.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct SendParams {
    #[serde(flatten)]
    pub leads: LeadSelection,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub campaign_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spreadsheet_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_spreadsheet_name: Option<String>,
}

/// Body of `POST /reports/lookup`.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LookupParams {
    pub name: String,
    pub city: String,
    pub country: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyword: Option<String>,
}

impl LookupParams {
    /// A business name and city in the US.
    pub fn new(name: impl Into<String>, city: impl Into<String>) -> Self {
        LookupParams {
            name: name.into(),
            city: city.into(),
            country: "US".into(),
            keyword: None,
        }
    }
}

/// Fields to change on a webhook; `None` leaves them as they are.
#[derive(Debug, Clone, Default, Serialize, PartialEq)]
pub struct WebhookUpdate {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub events: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}
