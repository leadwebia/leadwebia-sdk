# LeadWebia for Python

Official Python client for the [LeadWebia API](https://leadwebia.com/docs/api). Find local businesses on Google Maps by niche and city, get their emails, phones and website audit, manage them as leads, and push them to your tools or receive them by webhook.

[LeadWebia](https://leadwebia.com) is a lead generation tool for web designers, agencies and anyone who sells to local businesses: it finds businesses with or without a website, their contact details and what their current website is missing. The API does with an API key what you do in the app.

- Zero dependencies (standard library only), Python 3.8+, typed.
- Automatic `Idempotency-Key` on searches, so a retry never charges twice.
- Retries on `429` (honouring `Retry-After`), `502`, `503` and network errors.
- Typed errors per `error.code`, cursor iteration over new leads, webhook signature check.

## Install

```bash
pip install leadwebia
```

## Authentication

Create an API key in the app: [leadwebia.com/api](https://leadwebia.com/api) (Integrations → API). Pass it to the client or set `LEADWEBIA_API_KEY`.

```python
from leadwebia import LeadWebia

client = LeadWebia(api_key="lw_live_...")   # or LeadWebia() with LEADWEBIA_API_KEY set
print(client.me()["credits"])
```

Keep the key on your server: it spends your account's credits.

## Find leads

```python
from leadwebia import LeadWebia

client = LeadWebia()

# 1. Pick the area
area = client.locations("Austin", state="TX")["data"][0]

# 2. Start a search: plumbers and roofers without a website, up to 50 businesses
search = client.searches.create(
    niches=["plumber", "roofing contractor"],
    area_ids=[area["area_id"]],
    max_leads=50,
    only_without_website=True,
)

# 3. Wait for it and read the leads
client.searches.wait(search["search_id"])
page = client.leads.list(search_id=search["search_id"], limit=100)
for lead in page["data"]:
    print(lead["name"], lead.get("phone"), lead.get("emails"))
```

A search reserves `max_leads` credits and charges 1 per business delivered (with `only_with_email=True`, 1 per business delivered with an email); unused credits return. `client.searches.more(search_id, max_leads=50)` loads more in the same area.

## New leads as they arrive

`iter_leads` follows the polling cursor. Store the last cursor and pass it next time to get only new leads:

```python
cursor = load_cursor() or "0"          # "0" = everything, "now" = from now on
for lead in client.iter_leads(since=cursor, on_cursor=save_cursor):
    add_to_crm(lead)
```

## Resources

| Group | Methods |
| --- | --- |
| Account | `me()`, `lead_statuses()` |
| Locations | `locations(city, country="US", state=None)` |
| Searches | `searches.create`, `.list`, `.updates(updated_since)`, `.get`, `.runs`, `.more`, `.remaining`, `.wait` |
| Leads | `leads.list(**filters)`, `.feed(since)`, `.iter(since)`, `.get`, `.set_status`, `.bulk_status`, `.delete`, `.bulk_delete`, `.outreach_message` |
| Exports | `exports.create(search_id=… or place_ids=…, website="any")` → CSV URL (paid plans) |
| Integrations | `integrations.list`, `.targets(kind)`, `.send(kind, …)`, `.send_status(task_id)` |
| Reports | `reports.lookup(name, city)`, `.create(place_id)`, `.get`, `.share`, `.pdf` |
| Tools | `tools.website_check(url, include_pagespeed=False)`, `tools.emails(url)` |
| Webhooks | `webhooks.create(url, events)`, `.list`, `.get`, `.update`, `.delete`, `.test`, `.deliveries` |

Lead filters: `search_id`, `website` (`any`, `without`, `with`, `social_or_directory`), `status`, `q`, `cms`, `cms_outdated`, `uses_ads`, `has_email`, `sort`, `limit`, `offset`. The full reference, with every field, is the [OpenAPI document](https://api.leadwebia.com/api/v1/docs).

## Website tools

```python
site = client.tools.website_check("joesplumbing.com", include_pagespeed=True)
contacts = client.tools.emails("joesplumbing.com")
print(site["technologies"].get("cms"), site["ssl"].get("days_remaining"), contacts["emails"])
```

The same checks power LeadWebia's free [website tools](https://leadwebia.com/tools).

## Webhooks

```python
hook = client.webhooks.create("https://example.com/leadwebia", ["lead.created", "search.completed"])
secret = hook["signing_secret"]   # shown only once: store it
```

Verify each delivery with the raw body (before parsing JSON). Flask example:

```python
from flask import Flask, request, abort
from leadwebia import verify_signature

app = Flask(__name__)

@app.post("/leadwebia")
def leadwebia_webhook():
    if not verify_signature(request.get_data(), request.headers.get("X-LeadWebia-Signature"), SECRET):
        abort(401)
    event = request.get_json()
    if event["type"] == "lead.created":
        add_to_crm(event["data"])
    return "", 204
```

Webhooks need a paid plan.

## Errors

Every API error is a `LeadWebiaError` with `code`, `message`, `status`, `request_id` and `docs_url`, raised as a subclass you can catch:

```python
from leadwebia import InsufficientCreditsError, ConflictError, RateLimitError, LeadWebiaError

try:
    client.searches.more(search_id, max_leads=100)
except InsufficientCreditsError as e:
    print("Top up:", e.message)
except ConflictError as e:
    if e.code == "search_exhausted":
        print("This area is used up, search a new one")
except RateLimitError as e:
    print("Retry in", e.retry_after, "s")
except LeadWebiaError as e:
    print(e.code, e.message, e.request_id)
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

## Command line

```bash
export LEADWEBIA_API_KEY=lw_live_...
leadwebia me
leadwebia locations Austin --state TX
leadwebia website-check example.com --pagespeed
leadwebia emails example.com
leadwebia leads --search-id 123
```

## Development

```bash
pip install -e .
python -m unittest discover -s tests -v
```

The integration tests in `tests/test_live.py` run only with `LEADWEBIA_API_KEY` set (or a git-ignored `sdk/.env.test`); `LEADWEBIA_LIVE_SPEND=1..5` also runs one real search.

## License

MIT
