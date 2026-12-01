# LeadWebia for Ruby

[![Gem Version](https://img.shields.io/gem/v/leadwebia.svg)](https://rubygems.org/gems/leadwebia)

Official Ruby client for the [LeadWebia API](https://leadwebia.com/docs/api). Find local businesses on Google Maps by niche and city, get their emails, phones and website audit, manage them as leads, and push them to your tools or receive them by webhook.

[LeadWebia](https://leadwebia.com) is a lead generation tool for web designers, agencies and anyone who sells to local businesses: it finds businesses with or without a website, their contact details and what their current website is missing. The API does with an API key what you do in the app.

- Zero dependencies (standard library `net/http`), Ruby 3.0+.
- All 35 operations of the API; answers are plain Hashes, as in the [OpenAPI document](https://api.leadwebia.com/api/v1/docs).
- Automatic `Idempotency-Key` on searches, so a retry never charges twice.
- Retries on `429` (honouring `Retry-After`), `502`, `503` and network errors.
- Typed errors per `error.code`, cursor iteration over new leads, webhook signature check.

## Install

```bash
gem install leadwebia
```

or in your Gemfile: `gem "leadwebia"`.

## Authentication

Create an API key in the app: [leadwebia.com/api](https://leadwebia.com/api) (Integrations → API). Pass it to the client or set `LEADWEBIA_API_KEY`.

```ruby
require "leadwebia"

client = LeadWebia::Client.new("lw_live_...")   # or LeadWebia::Client.new with LEADWEBIA_API_KEY set
puts client.me["credits"]
```

Keep the key on your server: it spends your account's credits.

## Find leads

```ruby
client = LeadWebia::Client.new

# 1. Pick the area
area = client.locations("Austin", state: "TX")["data"][0]

# 2. Start a search: plumbers and roofers without a website, up to 50 businesses
search = client.searches.create(["plumber", "roofing contractor"], [area["area_id"]], 50,
                                only_without_website: true)

# 3. Wait for it and read the leads
client.searches.wait(search["search_id"])
client.leads.list(search_id: search["search_id"], limit: 100)["data"].each do |lead|
  puts [lead["name"], lead["phone"], lead["emails"]].inspect
end
```

A search reserves `max_leads` credits and charges 1 per business delivered (with `only_with_email: true`, 1 per business delivered with an email); unused credits return. `client.searches.more(search_id, 50)` loads more in the same area.

## New leads as they arrive

`each_lead` follows the polling cursor. Store the last cursor and pass it next time to get only new leads:

```ruby
cursor = load_cursor || "0"          # "0" = everything, "now" = from now on
client.each_lead(cursor, on_cursor: ->(c) { save_cursor(c) }) do |lead|
  add_to_crm(lead)
end
```

Without a block it returns an `Enumerator` (`client.each_lead("0").first(10)`).

## Resources

| Group | Methods |
| --- | --- |
| Account | `me`, `lead_statuses` |
| Locations | `locations(city, country: "US", state: nil)` |
| Searches | `searches.create`, `.list`, `.updates(updated_since)`, `.get`, `.runs`, `.more`, `.remaining`, `.wait` |
| Leads | `leads.list(**filters)`, `.feed(since)`, `.each(since)`, `.get`, `.set_status`, `.bulk_status`, `.delete`, `.bulk_delete`, `.outreach_message` |
| Exports | `exports.create(search_id: … or place_ids: …, website: "any")` → CSV URL (paid plans) |
| Integrations | `integrations.list`, `.targets(kind)`, `.send_leads(kind, …)`, `.send_status(task_id)` |
| Reports | `reports.lookup(name, city)`, `.create(place_id)`, `.get`, `.share`, `.pdf` |
| Tools | `tools.website_check(url, include_pagespeed: false)`, `tools.emails(url)` |
| Webhooks | `webhooks.create(url, events)`, `.list`, `.get`, `.update`, `.delete`, `.test`, `.deliveries` |

Lead filters: `search_id`, `website` (`any`, `without`, `with`, `social_or_directory`), `status`, `q`, `cms`, `cms_outdated`, `uses_ads`, `has_email`, `sort`, `limit`, `offset`. Every field is described in the [API reference](https://leadwebia.com/docs/api) and the [OpenAPI document](https://api.leadwebia.com/api/v1/docs).

## Website tools

```ruby
site = client.tools.website_check("joesplumbing.com", include_pagespeed: true)
contacts = client.tools.emails("joesplumbing.com")
puts site["technologies"]["cms"], site["ssl"]["days_remaining"], contacts["emails"].inspect
```

The same checks power LeadWebia's free [website tools](https://leadwebia.com/tools).

## Webhooks

```ruby
hook = client.webhooks.create("https://example.com/leadwebia", ["lead.created", "search.completed"])
secret = hook["signing_secret"]   # shown only once: store it
```

Verify each delivery with the raw body (before parsing JSON). Rails example:

```ruby
class LeadwebiaWebhooksController < ActionController::API
  def create
    body = request.raw_post
    signature = request.headers[LeadWebia::SIGNATURE_HEADER]
    return head :unauthorized unless LeadWebia.verify_signature(body, signature, ENV["LEADWEBIA_WEBHOOK_SECRET"])

    event = JSON.parse(body)
    AddToCrm.call(event["data"]) if event["type"] == "lead.created"
    head :no_content
  end
end
```

Webhooks need a paid plan.

## Errors

Every API error is a `LeadWebia::Error` with `code`, `message`, `status`, `request_id`, `docs_url` and `retry_after`, raised as a subclass you can rescue:

```ruby
begin
  client.searches.more(search_id, 100)
rescue LeadWebia::InsufficientCreditsError => e
  puts "Top up: #{e.message}"
rescue LeadWebia::ConflictError => e
  puts "This area is used up, search a new one" if e.code == "search_exhausted"
rescue LeadWebia::RateLimitError => e
  puts "Retry in #{e.retry_after} s"
rescue LeadWebia::Error => e
  puts [e.code, e.message, e.request_id].inspect
end
```

| Exception | Status | Codes |
| --- | --- | --- |
| `AuthenticationError` | 401 | `invalid_api_key` |
| `InsufficientCreditsError` | 402 | `insufficient_credits` |
| `PermissionDeniedError` | 403 | `paid_plan_required`, `professional_plan_required` |
| `NotFoundError` | 404 | `not_found`, `search_not_found`, `lead_not_found`, `report_not_found` |
| `ConflictError` | 409 | `search_exhausted`, `idempotency_conflict`, `report_not_ready`, `integration_not_connected`, … |
| `ValidationError` | 422 | `validation_error` (`details` lists the fields) |
| `RateLimitError` | 429 | `rate_limited`, `email_lookup_limit`, `lookup_limit`, `message_limit`, `queue_full` |
| `ServerError` | 5xx | `upstream_error`, `website_unreadable`, `internal_error` |
| `APIConnectionError` | — | network error or timeout |

Limits: 60 requests/min per key, 120 per account, 10 credit-spending calls/min.

## Development

```bash
rake test        # or: ruby -Ilib test/test_client.rb
gem build leadwebia.gemspec
```

The integration tests in `test/test_live.rb` run only with `LEADWEBIA_API_KEY` set (or a git-ignored `sdk/.env.test`); `LEADWEBIA_LIVE_SPEND=1..5` also runs one real search.

Other languages: [Python, Node.js, Rust and Go](https://github.com/leadwebia/leadwebia-sdk). AI assistants can use the same features through the [LeadWebia MCP server](https://leadwebia.com/integrations/mcp).

## License

MIT
