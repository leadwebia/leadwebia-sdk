
[![crates.io](https://img.shields.io/crates/v/leadwebia.svg)](https://crates.io/crates/leadwebia)
[![docs.rs](https://img.shields.io/docsrs/leadwebia)](https://docs.rs/leadwebia)

Official Rust client for the [LeadWebia API](https://leadwebia.com/docs/api). Find local businesses on Google Maps by niche and city, get their emails, phones and website audit, manage them as leads, and push them to your tools or receive them by webhook.

[LeadWebia](https://leadwebia.com) is a lead generation tool for web designers, agencies and anyone who sells to local businesses: it finds businesses with or without a website, their contact details and what their current website is missing. The API does with an API key what you do in the app.

- Blocking client on [`ureq`](https://crates.io/crates/ureq): no async runtime, small dependency tree. From async code, wrap calls in `spawn_blocking`.
- Typed models for every resource (serde), all 35 operations of the API.
- Automatic `Idempotency-Key` on searches, so a retry never charges twice.
- Retries on `429` (honouring `Retry-After`), `502`, `503` and network errors.
- Typed errors per `error.code`, cursor iteration over new leads, webhook signature check.

## Install

```toml
[dependencies]
leadwebia = "0.2"
```

## Authentication

Create an API key in the app: [leadwebia.com/api](https://leadwebia.com/api) (Integrations → API). Pass it to the client or set `LEADWEBIA_API_KEY`.

```rust
use leadwebia::Client;

let client = Client::new("lw_live_...")?;   // or Client::from_env()
println!("{} credits", client.me()?.credits);
```

Keep the key on your server: it spends your account's credits.

## Find leads

```rust
use leadwebia::{Client, CreateSearch, LeadListParams, WaitOptions};

let client = Client::from_env()?;

// 1. Pick the area
let area = client.locations("Austin", Some("TX"), None)?.data.remove(0);

// 2. Start a search: plumbers and roofers without a website, up to 50 businesses
let search = client.searches().create(&CreateSearch {
    only_without_website: true,
    ..CreateSearch::new(["plumber", "roofing contractor"], [area.area_id], 50)
})?;

// 3. Wait for it and read the leads
client.searches().wait(search.search_id, WaitOptions::default())?;
let page = client.leads().list(&LeadListParams {
    search_id: Some(search.search_id),
    limit: Some(100),
    ..Default::default()
})?;
for lead in page.data {
    println!("{:?} {:?} {:?}", lead.name, lead.phone, lead.emails);
}
```

A search reserves `max_leads` credits and charges 1 per business delivered (with `only_with_email`, 1 per business delivered with an email); unused credits return. `client.searches().more(search_id, &MoreLeads::new(50))` loads more in the same area.

## New leads as they arrive

`iter_leads` follows the polling cursor. Store the last cursor and pass it next time to get only new leads:

```rust
let since = "0"; // "0" = everything, "now" = from now on, or your stored cursor
let mut leads = client.iter_leads(since, Default::default());
for lead in leads.by_ref() {
    let lead = lead?;
    println!("{} {:?}", lead.place_id, lead.name);
}
let next_since = leads.cursor().to_string(); // store it
```

## Resources

| Group | Methods |
| --- | --- |
| Account | `me()`, `lead_statuses()` |
| Locations | `locations(city, state, country)` |
| Searches | `searches().create`, `.list`, `.updates(updated_since)`, `.get`, `.runs`, `.more`, `.remaining`, `.wait` |
| Leads | `leads().list(&filters)`, `.feed(since, ..)`, `.iter(since, ..)`, `.get`, `.set_status`, `.bulk_status`, `.delete`, `.bulk_delete`, `.outreach_message` |
| Exports | `exports().create(&LeadSelection::search(id), Some("without"))` → CSV URL (paid plans) |
| Integrations | `integrations().list`, `.targets(kind)`, `.send(kind, ..)`, `.send_status(task_id)` |
| Reports | `reports().lookup(..)`, `.create(place_id, ..)`, `.get`, `.share`, `.pdf` |
| Tools | `tools().website_check(url, include_pagespeed)`, `tools().emails(url)` |
| Webhooks | `webhooks().create(url, events, ..)`, `.list`, `.get`, `.update`, `.delete`, `.test`, `.deliveries` |

The full reference, with every field, is on [docs.rs/leadwebia](https://docs.rs/leadwebia) and in the [OpenAPI document](https://api.leadwebia.com/api/v1/docs).

## Website tools

```rust
let site = client.tools().website_check("joesplumbing.com", true)?;
let contacts = client.tools().emails("joesplumbing.com")?;
println!("{:?} {:?} {:?}", site.technologies.get("cms"), site.ssl.get("days_remaining"), contacts.emails);
```

The same checks power LeadWebia's free [website tools](https://leadwebia.com/tools).

## Webhooks

```rust
let hook = client.webhooks().create("https://example.com/leadwebia", ["lead.created", "search.completed"], None)?;
let secret = hook.signing_secret; // shown only once: store it
```

Verify each delivery with the raw body, before parsing JSON:

```rust
use leadwebia::{verify_signature, Event, SIGNATURE_HEADER};

fn handle(raw_body: &[u8], signature: Option<&str>, secret: &str) -> Result<(), &'static str> {
    // signature = the request's X-LeadWebia-Signature header (SIGNATURE_HEADER)
    if !verify_signature(raw_body, signature, secret) {
        return Err("bad signature"); // answer 401
    }
    let event: Event = serde_json::from_slice(raw_body).map_err(|_| "bad json")?;
    if event.event_type == "lead.created" {
        let lead: leadwebia::Lead = serde_json::from_value(event.data).map_err(|_| "bad lead")?;
        println!("new lead {}", lead.place_id);
    }
    Ok(())
}
```

Webhooks need a paid plan.

## Errors

Every call returns `leadwebia::Result<T>`. An `Error` has a `kind`, the API's `code`, `message`, `status`, `request_id`, `docs_url` and `retry_after`:

```rust
use leadwebia::{ErrorKind, MoreLeads};
match client.searches().more(search_id, &MoreLeads::new(100)) {
    Ok(search) => println!("search {} running", search.search_id),
    Err(e) if e.kind == ErrorKind::InsufficientCredits => println!("Top up: {}", e.message),
    Err(e) if e.code.as_deref() == Some("search_exhausted") => println!("This area is used up"),
    Err(e) if e.kind == ErrorKind::RateLimit => println!("Retry in {:?}", e.retry_after),
    Err(e) => println!("{} {} {:?}", e.code.unwrap_or_default(), e.message, e.request_id),
}
```

| `ErrorKind` | Status | Codes |
| --- | --- | --- |
| `Authentication` | 401 | `invalid_api_key` |
| `InsufficientCredits` | 402 | `insufficient_credits` |
| `PermissionDenied` | 403 | `paid_plan_required`, `professional_plan_required` |
| `NotFound` | 404 | `not_found`, `search_not_found`, `lead_not_found`, `report_not_found` |
| `Conflict` | 409 | `search_exhausted`, `idempotency_conflict`, `report_not_ready`, `integration_not_connected`, … |
| `Validation` | 422 | `validation_error` (`details` lists the fields) |
| `RateLimit` | 429 | `rate_limited`, `email_lookup_limit`, `lookup_limit`, `message_limit`, `queue_full` |
| `Server` | 5xx | `upstream_error`, `website_unreadable`, `internal_error` |
| `Connection` | — | network error or timeout |

Limits: 60 requests/min per key, 120 per account, 10 credit-spending calls/min.

## Development

```bash
cargo test
cargo run --example find_leads -- Austin TX plumber 5   # spends up to 5 credits
```

The integration tests in `tests/live.rs` run only with `LEADWEBIA_API_KEY` set (or a git-ignored `sdk/.env.test`); `LEADWEBIA_LIVE_SPEND=1..5` also runs one real search.

Other languages: [Python, Node.js, Go and Ruby](https://github.com/leadwebia/leadwebia-sdk). AI assistants can use the same features through the [LeadWebia MCP server](https://leadwebia.com/integrations/mcp).

## License

MIT
