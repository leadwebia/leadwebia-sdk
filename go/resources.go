package leadwebia

import (
	"context"
	"fmt"
	"net/http"
	"net/url"
	"strconv"
	"time"
)

// ---------------------------------------------------------------- Searches

// SearchesService: Google Maps lead searches. Starting one spends credits (1 per business delivered).
type SearchesService struct{ c *Client }

// CreateSearchParams is the body of POST /searches. Language defaults to "en".
type CreateSearchParams struct {
	// Niches: 1–5 business types, e.g. "plumber".
	Niches []string `json:"niches"`
	// AreaIDs: 1–20 area ids from [Client.Locations].
	AreaIDs            []string `json:"area_ids"`
	MaxLeads           int      `json:"max_leads"`
	OnlyWithoutWebsite bool     `json:"only_without_website"`
	OnlyWithEmail      bool     `json:"only_with_email"`
	IncludePagespeed   bool     `json:"include_pagespeed"`
	Language           string   `json:"language"`
	// IdempotencyKey is generated when empty and reused on automatic retries.
	IdempotencyKey string `json:"-"`
}

// Create starts a search. It reserves MaxLeads credits; unused credits return when it ends.
func (s *SearchesService) Create(ctx context.Context, params CreateSearchParams) (*Search, error) {
	params.Language = orDefault(params.Language, "en")
	headers := map[string]string{"Idempotency-Key": orDefault(params.IdempotencyKey, newIdempotencyKey())}
	var out Search
	return &out, s.c.do(ctx, http.MethodPost, "/searches", nil, params, headers, &out)
}

// SearchListParams filters GET /searches. Limit defaults to 25.
type SearchListParams struct {
	Limit  int
	Offset int
	// Status: queued, running, delivered, completed or failed.
	Status string
}

// List returns the searches, newest first.
func (s *SearchesService) List(ctx context.Context, params SearchListParams) (*Page[Search], error) {
	q := url.Values{}
	q.Set("limit", strconv.Itoa(orInt(params.Limit, 25)))
	q.Set("offset", strconv.Itoa(params.Offset))
	setString(q, "status", params.Status)
	var out Page[Search]
	return &out, s.c.do(ctx, http.MethodGet, "/searches", q, nil, nil, &out)
}

// Updates is the cursor feed of changed searches ("0" = everything).
func (s *SearchesService) Updates(ctx context.Context, updatedSince string) (*Feed[Search], error) {
	q := url.Values{"updated_since": {orDefault(updatedSince, "0")}}
	var out Feed[Search]
	return &out, s.c.do(ctx, http.MethodGet, "/searches", q, nil, nil, &out)
}

// Get returns one search.
func (s *SearchesService) Get(ctx context.Context, searchID int64) (*Search, error) {
	var out Search
	return &out, s.c.do(ctx, http.MethodGet, "/searches/"+id(searchID), nil, nil, nil, &out)
}

// Runs lists the runs of a search.
func (s *SearchesService) Runs(ctx context.Context, searchID int64) (*SearchRuns, error) {
	var out SearchRuns
	return &out, s.c.do(ctx, http.MethodGet, "/searches/"+id(searchID)+"/runs", nil, nil, nil, &out)
}

// MoreParams is the body of POST /searches/{id}/more. Language defaults to "en".
type MoreParams struct {
	MaxLeads           int    `json:"max_leads"`
	OnlyWithoutWebsite bool   `json:"only_without_website"`
	IncludePagespeed   bool   `json:"include_pagespeed"`
	Language           string `json:"language"`
	// IdempotencyKey is generated when empty and reused on automatic retries.
	IdempotencyKey string `json:"-"`
}

// More loads more results of a search in the same area (spends credits like Create).
// It fails with ErrConflict and Code "search_exhausted" when the area is used up.
func (s *SearchesService) More(ctx context.Context, searchID int64, params MoreParams) (*Search, error) {
	params.Language = orDefault(params.Language, "en")
	headers := map[string]string{"Idempotency-Key": orDefault(params.IdempotencyKey, newIdempotencyKey())}
	var out Search
	return &out, s.c.do(ctx, http.MethodPost, "/searches/"+id(searchID)+"/more", nil, params, headers, &out)
}

// Remaining estimates how many more businesses the search's area still has.
func (s *SearchesService) Remaining(ctx context.Context, searchID int64) (map[string]any, error) {
	var out map[string]any
	return out, s.c.do(ctx, http.MethodGet, "/searches/"+id(searchID)+"/remaining", nil, nil, nil, &out)
}

// WaitOptions for [SearchesService.Wait]. Defaults: poll every 10 s, give up after 30 min.
type WaitOptions struct {
	PollInterval time.Duration
	Timeout      time.Duration
}

// Wait polls Get until the search is delivered, completed, failed or cancelled.
func (s *SearchesService) Wait(ctx context.Context, searchID int64, opts *WaitOptions) (*Search, error) {
	interval, timeout := 10*time.Second, 30*time.Minute
	if opts != nil {
		if opts.PollInterval > 0 {
			interval = opts.PollInterval
		}
		if opts.Timeout > 0 {
			timeout = opts.Timeout
		}
	}
	deadline := time.Now().Add(timeout)
	for {
		search, err := s.Get(ctx, searchID)
		if err != nil {
			return nil, err
		}
		if search.Finished() {
			return search, nil
		}
		if time.Now().After(deadline) {
			return search, fmt.Errorf("leadwebia: search %d still %s after %s", searchID, search.Status, timeout)
		}
		if err := s.c.sleep(ctx, interval); err != nil {
			return nil, err
		}
	}
}

// ---------------------------------------------------------------- Leads

// LeadsService: saved leads (businesses) and their CRM status.
type LeadsService struct{ c *Client }

// LeadListParams filters GET /leads. Limit defaults to 25 (max 100).
type LeadListParams struct {
	SearchID int64
	// Website: any, without, with or social_or_directory.
	Website string
	// Status: CRM status id or title, or "none".
	Status      string
	Q           string
	CMS         string
	CMSOutdated *bool
	UsesAds     *bool
	HasEmail    *bool
	// Sort: newest, rating, reviews, name or status.
	Sort   string
	Limit  int
	Offset int
}

// List returns one filtered page of leads.
func (l *LeadsService) List(ctx context.Context, params LeadListParams) (*Page[LeadBrief], error) {
	q := url.Values{}
	setInt(q, "search_id", params.SearchID)
	setString(q, "website", params.Website)
	setString(q, "status", params.Status)
	setString(q, "q", params.Q)
	setString(q, "cms", params.CMS)
	setBool(q, "cms_outdated", params.CMSOutdated)
	setBool(q, "uses_ads", params.UsesAds)
	setBool(q, "has_email", params.HasEmail)
	setString(q, "sort", params.Sort)
	q.Set("limit", strconv.Itoa(orInt(params.Limit, 25)))
	q.Set("offset", strconv.Itoa(params.Offset))
	var out Page[LeadBrief]
	return &out, l.c.do(ctx, http.MethodGet, "/leads", q, nil, nil, &out)
}

// LeadFeedParams narrows the polling feed.
type LeadFeedParams struct {
	SearchID int64
	Q        string
	Limit    int
}

// Feed returns one page of the polling feed. since: "0" = everything,
// "now" = from now on, or a stored NextCursor. Leads appear in the feed about
// a minute after they are saved; right after a search ends, use List with SearchID.
func (l *LeadsService) Feed(ctx context.Context, since string, params *LeadFeedParams) (*Feed[LeadBrief], error) {
	q := url.Values{"since": {orDefault(since, "0")}}
	if params != nil {
		setInt(q, "search_id", params.SearchID)
		setString(q, "q", params.Q)
		setInt(q, "limit", int64(params.Limit))
	}
	var out Feed[LeadBrief]
	return &out, l.c.do(ctx, http.MethodGet, "/leads", q, nil, nil, &out)
}

// Iter yields every lead after since, oldest first, following the cursor until
// has_more is false. onCursor (optional) receives each new cursor: store the
// last one and pass it as since next time to get only new leads.
//
//	for lead, err := range client.Leads.Iter(ctx, cursor, nil, saveCursor) {
//		if err != nil { return err }
//		fmt.Println(lead.Name)
//	}
func (l *LeadsService) Iter(ctx context.Context, since string, params *LeadFeedParams, onCursor func(string)) func(yield func(LeadBrief, error) bool) {
	return func(yield func(LeadBrief, error) bool) {
		cursor := orDefault(since, "0")
		for {
			page, err := l.Feed(ctx, cursor, params)
			if err != nil {
				yield(LeadBrief{}, err)
				return
			}
			for _, lead := range page.Data {
				if !yield(lead, nil) {
					return
				}
			}
			if page.NextCursor != "" {
				cursor = page.NextCursor
			}
			if onCursor != nil {
				onCursor(cursor)
			}
			if !page.HasMore {
				return
			}
		}
	}
}

// Get returns the full lead.
func (l *LeadsService) Get(ctx context.Context, placeID string) (*Lead, error) {
	var out Lead
	return &out, l.c.do(ctx, http.MethodGet, "/leads/"+p(placeID), nil, nil, nil, &out)
}

// SetStatus sets the CRM status (title or id, see [Client.LeadStatuses]); "" clears it.
func (l *LeadsService) SetStatus(ctx context.Context, placeID, status string) (*Lead, error) {
	var out Lead
	body := map[string]any{"status": nullable(status)}
	return &out, l.c.do(ctx, http.MethodPatch, "/leads/"+p(placeID), nil, body, nil, &out)
}

// LeadSelection picks leads for bulk operations, exports and sends:
// up to 500 PlaceIDs (5,000 for exports), or every lead of SearchID.
type LeadSelection struct {
	PlaceIDs []string `json:"place_ids,omitempty"`
	SearchID int64    `json:"search_id,omitempty"`
}

// BulkStatus sets (or with "" clears) the CRM status of many leads.
func (l *LeadsService) BulkStatus(ctx context.Context, status string, sel LeadSelection) (*Count, error) {
	body := struct {
		LeadSelection
		Status *string `json:"status"`
	}{sel, nullable(status)}
	var out Count
	return &out, l.c.do(ctx, http.MethodPost, "/leads/status", nil, body, nil, &out)
}

// Delete removes a lead.
func (l *LeadsService) Delete(ctx context.Context, placeID string) (*Count, error) {
	var out Count
	return &out, l.c.do(ctx, http.MethodDelete, "/leads/"+p(placeID), nil, nil, nil, &out)
}

// BulkDelete removes many leads.
func (l *LeadsService) BulkDelete(ctx context.Context, placeIDs []string) (*Count, error) {
	var out Count
	body := map[string]any{"place_ids": placeIDs}
	return &out, l.c.do(ctx, http.MethodPost, "/leads/delete", nil, body, nil, &out)
}

// OutreachParams personalises the outreach message.
type OutreachParams struct {
	Language   string `json:"language,omitempty"`
	SenderName string `json:"sender_name,omitempty"`
	AgencyName string `json:"agency_name,omitempty"`
}

// OutreachMessage writes a cold email for this lead with AI (no credits; daily cap).
func (l *LeadsService) OutreachMessage(ctx context.Context, placeID string, params OutreachParams) (*OutreachMessage, error) {
	var out OutreachMessage
	return &out, l.c.do(ctx, http.MethodPost, "/leads/"+p(placeID)+"/outreach-message", nil, params, nil, &out)
}

// ---------------------------------------------------------------- Exports

// ExportsService: CSV exports (paid plans).
type ExportsService struct{ c *Client }

// Create exports up to 5,000 leads to CSV. website: any (default), without, with or social_or_directory.
func (e *ExportsService) Create(ctx context.Context, sel LeadSelection, website string) (*Export, error) {
	body := struct {
		LeadSelection
		Website string `json:"website"`
	}{sel, orDefault(website, "any")}
	var out Export
	return &out, e.c.do(ctx, http.MethodPost, "/exports", nil, body, nil, &out)
}

// ---------------------------------------------------------------- Integrations

// IntegrationsService pushes leads to tools already connected in the app (Instantly, Google Sheets, webhook).
type IntegrationsService struct{ c *Client }

// List returns the connected integration kinds.
func (i *IntegrationsService) List(ctx context.Context) (*Integrations, error) {
	var out Integrations
	return &out, i.c.do(ctx, http.MethodGet, "/integrations", nil, nil, nil, &out)
}

// Targets lists the campaigns or spreadsheets of an integration.
func (i *IntegrationsService) Targets(ctx context.Context, kind string) (*Targets, error) {
	var out Targets
	return &out, i.c.do(ctx, http.MethodGet, "/integrations/"+p(kind)+"/targets", nil, nil, nil, &out)
}

// SendParams is the body of POST /integrations/{kind}/send.
type SendParams struct {
	LeadSelection
	CampaignID         string `json:"campaign_id,omitempty"`
	SpreadsheetID      string `json:"spreadsheet_id,omitempty"`
	NewSpreadsheetName string `json:"new_spreadsheet_name,omitempty"`
}

// Send pushes leads to an integration; poll SendStatus with the TaskID.
func (i *IntegrationsService) Send(ctx context.Context, kind string, params SendParams) (*SendResult, error) {
	var out SendResult
	return &out, i.c.do(ctx, http.MethodPost, "/integrations/"+p(kind)+"/send", nil, params, nil, &out)
}

// SendStatus returns the state of a send.
func (i *IntegrationsService) SendStatus(ctx context.Context, taskID string) (*SendResult, error) {
	var out SendResult
	return &out, i.c.do(ctx, http.MethodGet, "/integrations/sends/"+p(taskID), nil, nil, nil, &out)
}

// ---------------------------------------------------------------- Reports

// ReportsService: prospect reports (online presence audit of one business).
type ReportsService struct{ c *Client }

// LookupParams finds a business on Google Maps. Country defaults to "US".
type LookupParams struct {
	Name    string `json:"name"`
	City    string `json:"city"`
	Country string `json:"country"`
	Keyword string `json:"keyword,omitempty"`
}

// Lookup finds a business by name + city (no credits; daily cap).
func (r *ReportsService) Lookup(ctx context.Context, params LookupParams) (*Lookup, error) {
	params.Country = orDefault(params.Country, "US")
	var out Lookup
	return &out, r.c.do(ctx, http.MethodPost, "/reports/lookup", nil, params, nil, &out)
}

// CreateReportParams is the body of POST /reports.
type CreateReportParams struct {
	PlaceID  string `json:"place_id"`
	LookupID string `json:"lookup_id,omitempty"`
	Refresh  bool   `json:"refresh"`
}

// Create starts a report (20 credits when a new run is needed; an existing report is free).
func (r *ReportsService) Create(ctx context.Context, params CreateReportParams) (*Report, error) {
	var out Report
	return &out, r.c.do(ctx, http.MethodPost, "/reports", nil, params, nil, &out)
}

// Get returns a report; full adds the complete data.
func (r *ReportsService) Get(ctx context.Context, placeID string, full bool) (*Report, error) {
	var q url.Values
	if full {
		q = url.Values{"full": {"true"}}
	}
	var out Report
	return &out, r.c.do(ctx, http.MethodGet, "/reports/"+p(placeID), q, nil, nil, &out)
}

// Share creates a white-label link (format "link", default) or PDF ("pdf"). Language defaults to "en".
func (r *ReportsService) Share(ctx context.Context, placeID, format, language string) (*Shared, error) {
	body := map[string]string{"format": orDefault(format, "link"), "language": orDefault(language, "en")}
	var out Shared
	return &out, r.c.do(ctx, http.MethodPost, "/reports/"+p(placeID)+"/share", nil, body, nil, &out)
}

// PDF returns the state and URL of the report's PDF.
func (r *ReportsService) PDF(ctx context.Context, placeID string) (*Shared, error) {
	var out Shared
	return &out, r.c.do(ctx, http.MethodGet, "/reports/"+p(placeID)+"/pdf", nil, nil, nil, &out)
}

// ---------------------------------------------------------------- Tools

// ToolsService: website tools for any URL (no credits).
type ToolsService struct{ c *Client }

// WebsiteCheck returns CMS and version, tech stack, ad pixels, SSL certificate and
// (optionally, slower) Google PageSpeed scores and Core Web Vitals.
func (t *ToolsService) WebsiteCheck(ctx context.Context, websiteURL string, includePagespeed bool) (*WebsiteCheck, error) {
	body := map[string]any{"url": websiteURL, "include_pagespeed": includePagespeed}
	var out WebsiteCheck
	return &out, t.c.do(ctx, http.MethodPost, "/tools/website-check", nil, body, nil, &out)
}

// Emails returns the emails, phones and social profiles published on a website (20 websites/hour).
func (t *ToolsService) Emails(ctx context.Context, websiteURL string) (*WebsiteContacts, error) {
	var out WebsiteContacts
	return &out, t.c.do(ctx, http.MethodPost, "/tools/emails", nil, map[string]string{"url": websiteURL}, nil, &out)
}

// ---------------------------------------------------------------- Webhooks

// WebhooksService: event subscriptions (paid plans). Verify deliveries with [VerifySignature].
type WebhooksService struct{ c *Client }

// List returns the account's webhooks.
func (w *WebhooksService) List(ctx context.Context) (*Webhooks, error) {
	var out Webhooks
	return &out, w.c.do(ctx, http.MethodGet, "/webhooks", nil, nil, nil, &out)
}

// Create subscribes url to events: lead.created, search.completed, search.failed,
// report.ready, report.failed. The answer's SigningSecret is shown only once: store it.
func (w *WebhooksService) Create(ctx context.Context, webhookURL string, events []string, description string) (*WebhookCreated, error) {
	body := map[string]any{"url": webhookURL, "events": events}
	if description != "" {
		body["description"] = description
	}
	var out WebhookCreated
	return &out, w.c.do(ctx, http.MethodPost, "/webhooks", nil, body, nil, &out)
}

// Get returns one webhook.
func (w *WebhooksService) Get(ctx context.Context, webhookID string) (*Webhook, error) {
	var out Webhook
	return &out, w.c.do(ctx, http.MethodGet, "/webhooks/"+p(webhookID), nil, nil, nil, &out)
}

// WebhookUpdate holds the fields to change; nil/empty fields are left as they are.
type WebhookUpdate struct {
	URL         string   `json:"url,omitempty"`
	Events      []string `json:"events,omitempty"`
	Description *string  `json:"description,omitempty"`
	Enabled     *bool    `json:"enabled,omitempty"`
}

// Update changes a webhook.
func (w *WebhooksService) Update(ctx context.Context, webhookID string, params WebhookUpdate) (*Webhook, error) {
	var out Webhook
	return &out, w.c.do(ctx, http.MethodPatch, "/webhooks/"+p(webhookID), nil, params, nil, &out)
}

// Delete removes a webhook.
func (w *WebhooksService) Delete(ctx context.Context, webhookID string) error {
	return w.c.do(ctx, http.MethodDelete, "/webhooks/"+p(webhookID), nil, nil, nil, nil)
}

// Test sends a signed ping event now and returns the receiver's answer.
func (w *WebhooksService) Test(ctx context.Context, webhookID string) (*WebhookTest, error) {
	var out WebhookTest
	return &out, w.c.do(ctx, http.MethodPost, "/webhooks/"+p(webhookID)+"/test", nil, nil, nil, &out)
}

// Deliveries lists the latest deliveries of a webhook.
func (w *WebhooksService) Deliveries(ctx context.Context, webhookID string) (*Deliveries, error) {
	var out Deliveries
	return &out, w.c.do(ctx, http.MethodGet, "/webhooks/"+p(webhookID)+"/deliveries", nil, nil, nil, &out)
}

func orInt(v, def int) int {
	if v == 0 {
		return def
	}
	return v
}

func nullable(s string) *string {
	if s == "" {
		return nil
	}
	return &s
}
