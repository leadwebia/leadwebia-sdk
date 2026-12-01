# LeadWebia for Go

[![Go Reference](https://pkg.go.dev/badge/github.com/leadwebia/leadwebia-sdk/go.svg)](https://pkg.go.dev/github.com/leadwebia/leadwebia-sdk/go)

Official Go client for the [LeadWebia API](https://leadwebia.com/docs/api). Find local businesses on Google Maps by niche and city, get their emails, phones and website audit, manage them as leads, and push them to your tools or receive them by webhook.

[LeadWebia](https://leadwebia.com) is a lead generation tool for web designers, agencies and anyone who sells to local businesses: it finds businesses with or without a website, their contact details and what their current website is missing. The API does with an API key what you do in the app.

- Standard library only, Go 1.23+, `context.Context` on every call.
- Typed models for every resource, all 35 operations of the API.
- Automatic `Idempotency-Key` on searches, so a retry never charges twice.
- Retries on `429` (honouring `Retry-After`), `502`, `503` and network errors.
- Typed errors (`errors.Is(err, leadwebia.ErrNotFound)`), a range-over-func iterator over new leads, webhook signature check.

## Install

```bash
go get github.com/leadwebia/leadwebia-sdk/go
```

```go
import leadwebia "github.com/leadwebia/leadwebia-sdk/go"
```

## Authentication

Create an API key in the app: [leadwebia.com/api](https://leadwebia.com/api) (Integrations → API). Pass it with `WithAPIKey` or set `LEADWEBIA_API_KEY`.

```go
client, err := leadwebia.NewClient(leadwebia.WithAPIKey("lw_live_...")) // or NewClient() with LEADWEBIA_API_KEY
if err != nil {
	log.Fatal(err)
}
me, err := client.Me(ctx)
fmt.Println(me.Credits)
```

Keep the key on your server: it spends your account's credits.

## Find leads

```go
ctx := context.Background()
client, _ := leadwebia.NewClient()

// 1. Pick the area
areas, _ := client.Locations(ctx, leadwebia.LocationParams{City: "Austin", State: "TX"})

// 2. Start a search: plumbers and roofers without a website, up to 50 businesses
search, err := client.Searches.Create(ctx, leadwebia.CreateSearchParams{
	Niches:             []string{"plumber", "roofing contractor"},
	AreaIDs:            []string{areas.Data[0].AreaID},
	MaxLeads:           50,
	OnlyWithoutWebsite: true,
})
if err != nil {
	log.Fatal(err)
}

// 3. Wait for it and read the leads
client.Searches.Wait(ctx, search.SearchID, nil)
page, _ := client.Leads.List(ctx, leadwebia.LeadListParams{SearchID: search.SearchID, Limit: 100})
for _, lead := range page.Data {
	fmt.Println(lead.Name, lead.Phone, lead.Emails)
}
```

A search reserves `MaxLeads` credits and charges 1 per business delivered (with `OnlyWithEmail`, 1 per business delivered with an email); unused credits return. `client.Searches.More(ctx, id, leadwebia.MoreParams{MaxLeads: 50})` loads more in the same area.

## New leads as they arrive

`Leads.Iter` follows the polling cursor. Store the last cursor and pass it next time to get only new leads:

```go
cursor := loadCursor() // "0" = everything, "now" = from now on
for lead, err := range client.Leads.Iter(ctx, cursor, nil, func(next string) { cursor = next }) {
	if err != nil {
		return err
	}
	addToCRM(lead)
}
saveCursor(cursor)
```

## Resources

| Group | Methods |
| --- | --- |
| Account | `Me`, `LeadStatuses` |
| Locations | `Locations(ctx, LocationParams{City, State, Country})` |
| Searches | `Searches.Create`, `.List`, `.Updates`, `.Get`, `.Runs`, `.More`, `.Remaining`, `.Wait` |
| Leads | `Leads.List`, `.Feed`, `.Iter`, `.Get`, `.SetStatus`, `.BulkStatus`, `.Delete`, `.BulkDelete`, `.OutreachMessage` |
| Exports | `Exports.Create(ctx, LeadSelection{SearchID: id}, "without")` → CSV URL (paid plans) |
| Integrations | `Integrations.List`, `.Targets`, `.Send`, `.SendStatus` |
| Reports | `Reports.Lookup`, `.Create`, `.Get`, `.Share`, `.PDF` |
| Tools | `Tools.WebsiteCheck(ctx, url, includePagespeed)`, `Tools.Emails(ctx, url)` |
| Webhooks | `Webhooks.Create`, `.List`, `.Get`, `.Update`, `.Delete`, `.Test`, `.Deliveries` |

The full reference is on [pkg.go.dev](https://pkg.go.dev/github.com/leadwebia/leadwebia-sdk/go) and in the [OpenAPI document](https://api.leadwebia.com/api/v1/docs).

## Website tools

```go
site, _ := client.Tools.WebsiteCheck(ctx, "joesplumbing.com", true)
contacts, _ := client.Tools.Emails(ctx, "joesplumbing.com")
fmt.Println(site.Technologies["cms"], site.SSL["days_remaining"], contacts.Emails)
```

The same checks power LeadWebia's free [website tools](https://leadwebia.com/tools).

## Webhooks

```go
hook, _ := client.Webhooks.Create(ctx, "https://example.com/leadwebia", []string{"lead.created", "search.completed"}, "")
secret := hook.SigningSecret // shown only once: store it
```

Verify each delivery with the raw body, before parsing JSON:

```go
http.HandleFunc("/leadwebia", func(w http.ResponseWriter, r *http.Request) {
	body, _ := io.ReadAll(r.Body)
	if !leadwebia.VerifySignature(body, r.Header.Get(leadwebia.SignatureHeader), secret) {
		http.Error(w, "bad signature", http.StatusUnauthorized)
		return
	}
	var event leadwebia.Event
	json.Unmarshal(body, &event)
	if event.Type == "lead.created" {
		var lead leadwebia.Lead
		json.Unmarshal(event.Data, &lead)
		addToCRM(lead)
	}
	w.WriteHeader(http.StatusNoContent)
})
```

Webhooks need a paid plan.

## Errors

Every API error is a `*leadwebia.Error` with `Code`, `Message`, `Status`, `RequestID`, `DocsURL` and `RetryAfter`. Test its kind with `errors.Is`:

```go
_, err := client.Searches.More(ctx, searchID, leadwebia.MoreParams{MaxLeads: 100})
var apiErr *leadwebia.Error
switch {
case errors.Is(err, leadwebia.ErrInsufficientCredits):
	fmt.Println("Top up your credits")
case errors.As(err, &apiErr) && apiErr.Code == "search_exhausted":
	fmt.Println("This area is used up, search a new one")
case errors.Is(err, leadwebia.ErrRateLimit):
	fmt.Println("Retry in", apiErr.RetryAfter)
case err != nil:
	fmt.Println(err)
}
```

| Kind | Status | Codes |
| --- | --- | --- |
| `ErrAuthentication` | 401 | `invalid_api_key` |
| `ErrInsufficientCredits` | 402 | `insufficient_credits` |
| `ErrPermissionDenied` | 403 | `paid_plan_required`, `professional_plan_required` |
| `ErrNotFound` | 404 | `not_found`, `search_not_found`, `lead_not_found`, `report_not_found` |
| `ErrConflict` | 409 | `search_exhausted`, `idempotency_conflict`, `report_not_ready`, `integration_not_connected`, … |
| `ErrValidation` | 422 | `validation_error` (`Details` lists the fields) |
| `ErrRateLimit` | 429 | `rate_limited`, `email_lookup_limit`, `lookup_limit`, `message_limit`, `queue_full` |
| `ErrServer` | 5xx | `upstream_error`, `website_unreadable`, `internal_error` |
| `ErrConnection` | — | network error or timeout |

Limits: 60 requests/min per key, 120 per account, 10 credit-spending calls/min.

## Development

```bash
go vet ./...
go test ./...
```

The integration tests in `live_test.go` run only with `LEADWEBIA_API_KEY` set (or a git-ignored `sdk/.env.test`); `LEADWEBIA_LIVE_SPEND=1..5` also runs one real search.

Other languages: [Python, Node.js, Rust and Ruby](https://github.com/leadwebia/leadwebia-sdk). AI assistants can use the same features through the [LeadWebia MCP server](https://leadwebia.com/integrations/mcp).

## License

MIT
