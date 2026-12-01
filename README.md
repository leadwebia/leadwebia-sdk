# LeadWebia SDKs

Official client libraries for the [LeadWebia API](https://leadwebia.com/docs/api): find local businesses on Google Maps by niche and city, get their emails, phones and website audit, manage them as leads, export them, send them to your tools and receive them by webhook.

| Language | Package | Folder |
| --- | --- | --- |
| Python | [`leadwebia`](https://pypi.org/project/leadwebia/) | [`python/`](python/) |
| Node.js / TypeScript | [`leadwebia`](https://www.npmjs.com/package/leadwebia) | [`js/`](js/) |
| Rust | [`leadwebia`](https://crates.io/crates/leadwebia) ([docs.rs](https://docs.rs/leadwebia)) | [`rust/`](rust/) |
| Ruby | [`leadwebia`](https://rubygems.org/gems/leadwebia) | [`ruby/`](ruby/) |
| Go | [`github.com/leadwebia/leadwebia-sdk/go`](https://pkg.go.dev/github.com/leadwebia/leadwebia-sdk/go) | [`go/`](go/) |

```bash
pip install leadwebia
npm install leadwebia
cargo add leadwebia
gem install leadwebia
go get github.com/leadwebia/leadwebia-sdk/go
```

```python
from leadwebia import LeadWebia

client = LeadWebia(api_key="lw_live_...")
area = client.locations("Austin", state="TX")["data"][0]
search = client.searches.create(["plumber"], [area["area_id"]], max_leads=25, only_without_website=True)
```

[LeadWebia](https://leadwebia.com) is a lead generation tool for web designers and agencies: it finds local businesses with or without a website, their contact details, and what their current website is missing. Create an API key at [leadwebia.com/api](https://leadwebia.com/api). AI assistants can use the same features through the [LeadWebia MCP server](https://leadwebia.com/integrations/mcp).

## What every SDK does

- `Authorization: Bearer lw_live_…` (or the `LEADWEBIA_API_KEY` environment variable).
- Resource groups follow the API tags: Account, Locations, Searches, Leads, Exports, Integrations, Reports, Tools, Webhooks.
- An `Idempotency-Key` is generated for every credit-spending call (`POST /searches`, `POST /searches/{id}/more`) and reused on retries.
- Retries only on `429` (honouring `Retry-After`), `502`, `503` and network errors.
- Typed errors from the error envelope's `code`.
- Cursor iteration over new leads (`GET /leads?since=`) and a constant-time webhook signature check (`X-LeadWebia-Signature`).

Reference: [OpenAPI document](https://api.leadwebia.com/api/v1/openapi.json) · [interactive docs](https://api.leadwebia.com/api/v1/docs).

## License

MIT
