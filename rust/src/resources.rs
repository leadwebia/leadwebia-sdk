//! Resource groups, one per OpenAPI tag.

use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::error::{Error, ErrorKind, Result};
use crate::models::*;
use crate::transport::{encode, new_idempotency_key, Method, Transport};

fn push<T: ToString>(q: &mut Vec<(&'static str, String)>, key: &'static str, value: Option<T>) {
    if let Some(v) = value {
        q.push((key, v.to_string()));
    }
}

// ------------------------------------------------------------------ Searches

/// Google Maps lead searches. Starting one spends credits (1 per business delivered).
pub struct Searches<'a> {
    pub(crate) t: &'a Transport,
}

/// How [`Searches::wait`] polls. Defaults: every 10 s, give up after 30 min.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitOptions {
    pub poll_interval: Duration,
    pub timeout: Duration,
}

impl Default for WaitOptions {
    fn default() -> Self {
        WaitOptions {
            poll_interval: Duration::from_secs(10),
            timeout: Duration::from_secs(1800),
        }
    }
}

impl Searches<'_> {
    /// Starts a search: 1–5 niches in 1–20 areas. Reserves `max_leads` credits;
    /// unused credits return when it ends. The `Idempotency-Key` (generated when
    /// `params.idempotency_key` is `None`) is reused on automatic retries.
    pub fn create(&self, params: &CreateSearch) -> Result<Search> {
        let key = params.idempotency_key.clone().unwrap_or_else(new_idempotency_key);
        self.t.request(Method::Post, "/searches", &[], Some(params), Some(&key))
    }

    /// Searches, newest first.
    pub fn list(&self, params: &SearchListParams) -> Result<Page<Search>> {
        let mut q = vec![
            ("limit", params.limit.unwrap_or(25).to_string()),
            ("offset", params.offset.unwrap_or(0).to_string()),
        ];
        push(&mut q, "status", params.status.as_ref());
        self.t.get("/searches", &q)
    }

    /// Cursor feed of changed searches (`"0"` = everything).
    pub fn updates(&self, updated_since: &str) -> Result<Feed<Search>> {
        self.t.get("/searches", &[("updated_since", updated_since.to_string())])
    }

    /// One search.
    pub fn get(&self, search_id: i64) -> Result<Search> {
        self.t.get(&format!("/searches/{search_id}"), &[])
    }

    /// Runs of a search (the first one and each "more").
    pub fn runs(&self, search_id: i64) -> Result<List<SearchRun>> {
        self.t.get(&format!("/searches/{search_id}/runs"), &[])
    }

    /// Loads more results of a search in the same area (spends credits like [`create`](Self::create)).
    /// Fails with [`ErrorKind::Conflict`] and code `search_exhausted` when the area is used up.
    pub fn more(&self, search_id: i64, params: &MoreLeads) -> Result<Search> {
        let key = params.idempotency_key.clone().unwrap_or_else(new_idempotency_key);
        self.t.request(
            Method::Post,
            &format!("/searches/{search_id}/more"),
            &[],
            Some(params),
            Some(&key),
        )
    }

    /// Estimate of how many more businesses the search's area still has.
    pub fn remaining(&self, search_id: i64) -> Result<JsonMap> {
        self.t.get(&format!("/searches/{search_id}/remaining"), &[])
    }

    /// Polls [`get`](Self::get) until the search is `delivered`, `completed`, `failed` or `cancelled`.
    pub fn wait(&self, search_id: i64, options: WaitOptions) -> Result<Search> {
        let deadline = Instant::now() + options.timeout;
        loop {
            let search = self.get(search_id)?;
            if search.is_finished() {
                return Ok(search);
            }
            if Instant::now() >= deadline {
                return Err(Error::new(
                    ErrorKind::Timeout,
                    format!("search {search_id} still {} after {:?}", search.status, options.timeout),
                ));
            }
            (self.t.sleeper)(options.poll_interval);
        }
    }
}

// ------------------------------------------------------------------ Leads

/// Saved leads (businesses) and their CRM status.
pub struct Leads<'a> {
    pub(crate) t: &'a Transport,
}

impl<'a> Leads<'a> {
    /// One filtered page of leads.
    pub fn list(&self, params: &LeadListParams) -> Result<Page<LeadBrief>> {
        let mut q = Vec::new();
        push(&mut q, "search_id", params.search_id);
        push(&mut q, "website", params.website.as_ref());
        push(&mut q, "status", params.status.as_ref());
        push(&mut q, "q", params.q.as_ref());
        push(&mut q, "cms", params.cms.as_ref());
        push(&mut q, "cms_outdated", params.cms_outdated);
        push(&mut q, "uses_ads", params.uses_ads);
        push(&mut q, "has_email", params.has_email);
        push(&mut q, "sort", params.sort.as_ref());
        q.push(("limit", params.limit.unwrap_or(25).to_string()));
        q.push(("offset", params.offset.unwrap_or(0).to_string()));
        self.t.get("/leads", &q)
    }

    /// One page of the polling feed. `since`: `"0"` = everything, `"now"` = from
    /// now on, or a stored `next_cursor`. Leads appear in the feed about a minute
    /// after they are saved; right after a search ends, use [`list`](Self::list) with `search_id`.
    pub fn feed(&self, since: &str, params: &LeadFeedParams) -> Result<Feed<LeadBrief>> {
        let mut q = vec![("since", since.to_string())];
        push(&mut q, "search_id", params.search_id);
        push(&mut q, "q", params.q.as_ref());
        push(&mut q, "limit", params.limit);
        self.t.get("/leads", &q)
    }

    /// Every lead after `since`, oldest first, following the cursor until `has_more`
    /// is false. After the loop, [`LeadIter::cursor`] is the cursor to store and pass
    /// as `since` next time to get only new leads.
    ///
    /// ```no_run
    /// # let client = leadwebia::Client::from_env().unwrap();
    /// let mut leads = client.leads().iter("0", Default::default());
    /// for lead in leads.by_ref() {
    ///     let lead = lead?;
    ///     println!("{} {:?}", lead.place_id, lead.name);
    /// }
    /// let next_since = leads.cursor().to_string();
    /// # Ok::<(), leadwebia::Error>(())
    /// ```
    pub fn iter(&self, since: &str, params: LeadFeedParams) -> LeadIter<'a> {
        LeadIter {
            leads: Leads { t: self.t },
            params,
            cursor: since.to_string(),
            buffer: Vec::new(),
            done: false,
        }
    }

    /// The full lead.
    pub fn get(&self, place_id: &str) -> Result<Lead> {
        self.t.get(&format!("/leads/{}", encode(place_id)), &[])
    }

    /// Sets the CRM status (title or id, see [`Client::lead_statuses`](crate::Client::lead_statuses)); `None` clears it.
    pub fn set_status(&self, place_id: &str, status: Option<&str>) -> Result<Lead> {
        let body = json!({ "status": status });
        self.t.request(
            Method::Patch,
            &format!("/leads/{}", encode(place_id)),
            &[],
            Some(&body),
            None,
        )
    }

    /// Sets (or with `None` clears) the CRM status of many leads.
    pub fn bulk_status(&self, status: Option<&str>, leads: &LeadSelection) -> Result<Count> {
        let mut body = serde_json::to_value(leads).unwrap_or_else(|_| json!({}));
        body["status"] = status.map_or(Value::Null, |s| Value::String(s.to_string()));
        self.t.post("/leads/status", Some(&body))
    }

    /// Deletes a lead.
    pub fn delete(&self, place_id: &str) -> Result<Count> {
        self.t.request(
            Method::Delete,
            &format!("/leads/{}", encode(place_id)),
            &[],
            None::<&()>,
            None,
        )
    }

    /// Deletes many leads.
    pub fn bulk_delete<I>(&self, place_ids: I) -> Result<Count>
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        let ids: Vec<String> = place_ids.into_iter().map(Into::into).collect();
        self.t.post("/leads/delete", Some(&json!({ "place_ids": ids })))
    }

    /// AI-written cold email for this lead (no credits; daily cap).
    pub fn outreach_message(&self, place_id: &str, params: &OutreachParams) -> Result<OutreachMessage> {
        self.t
            .post(&format!("/leads/{}/outreach-message", encode(place_id)), Some(params))
    }
}

/// Iterator over the lead feed, returned by [`Leads::iter`].
pub struct LeadIter<'a> {
    leads: Leads<'a>,
    params: LeadFeedParams,
    cursor: String,
    buffer: Vec<LeadBrief>,
    done: bool,
}

impl LeadIter<'_> {
    /// The latest cursor: store it and pass it as `since` next time.
    pub fn cursor(&self) -> &str {
        &self.cursor
    }
}

impl Iterator for LeadIter<'_> {
    type Item = Result<LeadBrief>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if !self.buffer.is_empty() {
                return Some(Ok(self.buffer.remove(0)));
            }
            if self.done {
                return None;
            }
            match self.leads.feed(&self.cursor, &self.params) {
                Ok(page) => {
                    if let Some(next) = page.next_cursor.filter(|c| !c.is_empty()) {
                        self.cursor = next;
                    }
                    self.done = !page.has_more;
                    self.buffer = page.data;
                }
                Err(e) => {
                    self.done = true;
                    return Some(Err(e));
                }
            }
        }
    }
}

// ------------------------------------------------------------------ Exports

/// CSV exports (paid plans).
pub struct Exports<'a> {
    pub(crate) t: &'a Transport,
}

impl Exports<'_> {
    /// CSV of up to 5,000 leads. `website`: `any` (default), `without`, `with` or `social_or_directory`.
    pub fn create(&self, leads: &LeadSelection, website: Option<&str>) -> Result<Export> {
        let mut body = serde_json::to_value(leads).unwrap_or_else(|_| json!({}));
        body["website"] = Value::String(website.unwrap_or("any").to_string());
        self.t.post("/exports", Some(&body))
    }
}

// ------------------------------------------------------------------ Integrations

/// Push leads to tools already connected in the app (Instantly, Google Sheets, webhook).
pub struct Integrations<'a> {
    pub(crate) t: &'a Transport,
}

impl Integrations<'_> {
    /// Connected integration kinds.
    pub fn list(&self) -> Result<List<String>> {
        self.t.get("/integrations", &[])
    }

    /// Campaigns or spreadsheets of an integration.
    pub fn targets(&self, kind: &str) -> Result<Targets> {
        self.t.get(&format!("/integrations/{}/targets", encode(kind)), &[])
    }

    /// Sends leads; poll [`send_status`](Self::send_status) with the `task_id`.
    pub fn send(&self, kind: &str, params: &SendParams) -> Result<SendResult> {
        self.t
            .post(&format!("/integrations/{}/send", encode(kind)), Some(params))
    }

    /// State of a send.
    pub fn send_status(&self, task_id: &str) -> Result<SendResult> {
        self.t.get(&format!("/integrations/sends/{}", encode(task_id)), &[])
    }
}

// ------------------------------------------------------------------ Reports

/// Prospect reports (online presence audit of one business).
pub struct Reports<'a> {
    pub(crate) t: &'a Transport,
}

impl Reports<'_> {
    /// Finds a business on Google Maps by name + city (no credits; daily cap).
    pub fn lookup(&self, params: &LookupParams) -> Result<Lookup> {
        self.t.post("/reports/lookup", Some(params))
    }

    /// Starts a report (20 credits when a new run is needed; an existing report is free).
    pub fn create(&self, place_id: &str, lookup_id: Option<&str>, refresh: bool) -> Result<Report> {
        let mut body = json!({ "place_id": place_id, "refresh": refresh });
        if let Some(id) = lookup_id {
            body["lookup_id"] = Value::String(id.to_string());
        }
        self.t.post("/reports", Some(&body))
    }

    /// A report; `full` adds the complete data.
    pub fn get(&self, place_id: &str, full: bool) -> Result<Report> {
        let q = if full {
            vec![("full", "true".to_string())]
        } else {
            Vec::new()
        };
        self.t.get(&format!("/reports/{}", encode(place_id)), &q)
    }

    /// White-label link (`format` `"link"`, default) or PDF (`"pdf"`); language defaults to `"en"`.
    pub fn share(&self, place_id: &str, format: Option<&str>, language: Option<&str>) -> Result<Shared> {
        let body = json!({ "format": format.unwrap_or("link"), "language": language.unwrap_or("en") });
        self.t
            .post(&format!("/reports/{}/share", encode(place_id)), Some(&body))
    }

    /// State and URL of the report's PDF.
    pub fn pdf(&self, place_id: &str) -> Result<Shared> {
        self.t.get(&format!("/reports/{}/pdf", encode(place_id)), &[])
    }
}

// ------------------------------------------------------------------ Tools

/// Website tools for any URL (no credits).
pub struct Tools<'a> {
    pub(crate) t: &'a Transport,
}

impl Tools<'_> {
    /// CMS and version, tech stack, ad pixels, SSL certificate and (optionally,
    /// slower) Google PageSpeed scores and Core Web Vitals.
    pub fn website_check(&self, url: &str, include_pagespeed: bool) -> Result<WebsiteCheck> {
        self.t.post(
            "/tools/website-check",
            Some(&json!({ "url": url, "include_pagespeed": include_pagespeed })),
        )
    }

    /// Emails, phones and social profiles published on the website (20 websites/hour).
    pub fn emails(&self, url: &str) -> Result<WebsiteContacts> {
        self.t.post("/tools/emails", Some(&json!({ "url": url })))
    }
}

// ------------------------------------------------------------------ Webhooks

/// Event subscriptions (paid plans). Verify deliveries with [`verify_signature`](crate::verify_signature).
pub struct Webhooks<'a> {
    pub(crate) t: &'a Transport,
}

impl Webhooks<'_> {
    /// The account's webhooks.
    pub fn list(&self) -> Result<List<Webhook>> {
        self.t.get("/webhooks", &[])
    }

    /// Subscribes `url` to `events`: `lead.created`, `search.completed`, `search.failed`,
    /// `report.ready`, `report.failed`. The answer's `signing_secret` is shown only once: store it.
    pub fn create<I>(&self, url: &str, events: I, description: Option<&str>) -> Result<WebhookCreated>
    where
        I: IntoIterator,
        I::Item: Into<String>,
    {
        let events: Vec<String> = events.into_iter().map(Into::into).collect();
        let mut body = json!({ "url": url, "events": events });
        if let Some(d) = description {
            body["description"] = Value::String(d.to_string());
        }
        self.t.post("/webhooks", Some(&body))
    }

    /// One webhook.
    pub fn get(&self, webhook_id: &str) -> Result<Webhook> {
        self.t.get(&format!("/webhooks/{}", encode(webhook_id)), &[])
    }

    /// Changes a webhook.
    pub fn update(&self, webhook_id: &str, params: &WebhookUpdate) -> Result<Webhook> {
        self.t.request(
            Method::Patch,
            &format!("/webhooks/{}", encode(webhook_id)),
            &[],
            Some(params),
            None,
        )
    }

    /// Deletes a webhook.
    pub fn delete(&self, webhook_id: &str) -> Result<()> {
        let _: Value = self.t.request(
            Method::Delete,
            &format!("/webhooks/{}", encode(webhook_id)),
            &[],
            None::<&()>,
            None,
        )?;
        Ok(())
    }

    /// Sends a signed `ping` event now; returns the receiver's answer.
    pub fn test(&self, webhook_id: &str) -> Result<WebhookTest> {
        self.t
            .post(&format!("/webhooks/{}/test", encode(webhook_id)), None::<&()>)
    }

    /// Latest deliveries of a webhook.
    pub fn deliveries(&self, webhook_id: &str) -> Result<List<Delivery>> {
        self.t.get(&format!("/webhooks/{}/deliveries", encode(webhook_id)), &[])
    }
}
