package leadwebia

import "encoding/json"

// Account is GET /me.
type Account struct {
	UserID             string   `json:"user_id"`
	Email              string   `json:"email,omitempty"`
	Plan               string   `json:"plan"`
	PaidFeatures       bool     `json:"paid_features"`
	Credits            int      `json:"credits"`
	PackCredits        int      `json:"pack_credits"`
	ReportCost         int      `json:"report_cost"`
	MaxRunningSearches int      `json:"max_running_searches"`
	Integrations       []string `json:"integrations"`
	AppURL             string   `json:"app_url"`
	PlansURL           string   `json:"plans_url"`
}

// LeadStatus is one CRM status of the account.
type LeadStatus struct {
	ID       string `json:"id"`
	Title    string `json:"title"`
	Color    string `json:"color,omitempty"`
	Position *int   `json:"position,omitempty"`
}

// Area is a search area returned by GET /locations.
type Area struct {
	AreaID     string `json:"area_id"`
	Name       string `json:"name"`
	State      string `json:"state,omitempty"`
	Country    string `json:"country"`
	Population *int   `json:"population,omitempty"`
	Points     int    `json:"points"`
}

// Areas is GET /locations.
type Areas struct {
	Data []Area `json:"data"`
}

// SearchFilters are the options a search was started with.
type SearchFilters struct {
	OnlyWithoutWebsite bool   `json:"only_without_website"`
	OnlyWithEmail      bool   `json:"only_with_email"`
	IncludePagespeed   bool   `json:"include_pagespeed"`
	Language           string `json:"language,omitempty"`
}

// Search is a lead search. Status: queued, running, delivered, completed or failed.
type Search struct {
	SearchID        int64         `json:"search_id"`
	Status          string        `json:"status"`
	Niches          []string      `json:"niches"`
	Location        string        `json:"location,omitempty"`
	Filters         SearchFilters `json:"filters"`
	Requested       *int          `json:"requested,omitempty"`
	Delivered       int           `json:"delivered"`
	CreditsReserved *int          `json:"credits_reserved,omitempty"`
	CreditsCharged  *int          `json:"credits_charged,omitempty"`
	ProgressPct     *int          `json:"progress_pct,omitempty"`
	Phase           string        `json:"phase,omitempty"`
	AreaUsedUp      bool          `json:"area_used_up"`
	Error           string        `json:"error,omitempty"`
	CreatedAt       string        `json:"created_at,omitempty"`
	UpdatedAt       string        `json:"updated_at,omitempty"`
	FinishedAt      string        `json:"finished_at,omitempty"`
	LatestRunID     string        `json:"latest_run_id,omitempty"`
	AppURL          string        `json:"app_url"`
}

// Finished reports whether the search is delivered, completed, failed or cancelled.
func (s *Search) Finished() bool {
	switch s.Status {
	case "delivered", "completed", "failed", "cancelled":
		return true
	}
	return false
}

// SearchRun is one run (the first one or a "more" run) of a search.
type SearchRun struct {
	RunID           string `json:"run_id"`
	Kind            string `json:"kind,omitempty"`
	Status          string `json:"status"`
	Requested       *int   `json:"requested,omitempty"`
	Delivered       int    `json:"delivered"`
	CreditsReserved *int   `json:"credits_reserved,omitempty"`
	CreditsCharged  *int   `json:"credits_charged,omitempty"`
	Error           string `json:"error,omitempty"`
	CreatedAt       string `json:"created_at,omitempty"`
	FinishedAt      string `json:"finished_at,omitempty"`
}

// SearchRuns is GET /searches/{id}/runs.
type SearchRuns struct {
	Data []SearchRun `json:"data"`
}

// Page is an offset-paginated list.
type Page[T any] struct {
	Data       []T  `json:"data"`
	Total      int  `json:"total"`
	Offset     int  `json:"offset"`
	NextOffset *int `json:"next_offset,omitempty"`
	HasMore    bool `json:"has_more"`
}

// Feed is one page of a cursor feed: store NextCursor and ask again while HasMore.
type Feed[T any] struct {
	Data       []T    `json:"data"`
	NextCursor string `json:"next_cursor"`
	HasMore    bool   `json:"has_more"`
}

// LeadBrief is a lead as listed by GET /leads.
type LeadBrief struct {
	PlaceID          string   `json:"place_id"`
	Name             string   `json:"name,omitempty"`
	Category         string   `json:"category,omitempty"`
	City             string   `json:"city,omitempty"`
	State            string   `json:"state,omitempty"`
	Rating           *float64 `json:"rating,omitempty"`
	UserRatingsTotal *int     `json:"user_ratings_total,omitempty"`
	Website          string   `json:"website,omitempty"`
	HasWebsite       bool     `json:"has_website"`
	Phone            string   `json:"phone,omitempty"`
	Emails           []string `json:"emails,omitempty"`
	Status           string   `json:"status,omitempty"`
	CMS              string   `json:"cms,omitempty"`
	CMSOutdated      *bool    `json:"cms_outdated,omitempty"`
	Niche            string   `json:"niche,omitempty"`
	GoogleMapsURL    string   `json:"google_maps_url,omitempty"`
	SearchID         *int64   `json:"search_id,omitempty"`
	SavedAt          string   `json:"saved_at,omitempty"`
}

// Lead is the full lead of GET /leads/{place_id} (also the data of a lead.created webhook).
type Lead struct {
	LeadBrief
	Vicinity                   string         `json:"vicinity,omitempty"`
	PostalCode                 string         `json:"postal_code,omitempty"`
	PhoneE164                  string         `json:"phone_e164,omitempty"`
	Facebook                   string         `json:"facebook,omitempty"`
	Instagram                  string         `json:"instagram,omitempty"`
	LinkedIn                   string         `json:"linkedin,omitempty"`
	Twitter                    string         `json:"twitter,omitempty"`
	TikTok                     string         `json:"tiktok,omitempty"`
	YouTube                    string         `json:"youtube,omitempty"`
	Performance                *float64       `json:"performance,omitempty"`
	Accessibility              *float64       `json:"accessibility,omitempty"`
	BestPractices              *float64       `json:"best_practices,omitempty"`
	SEO                        *float64       `json:"seo,omitempty"`
	CMSVersion                 string         `json:"cms_version,omitempty"`
	Ads                        []string       `json:"ads,omitempty"`
	Technologies               []string       `json:"technologies,omitempty"`
	WebsiteIsSocialOrDirectory *bool          `json:"website_is_social_or_directory,omitempty"`
	IsClaimed                  *bool          `json:"is_claimed,omitempty"`
	OutreachSubject            string         `json:"outreach_subject,omitempty"`
	OutreachMessage            string         `json:"outreach_message,omitempty"`
	LeadWebiaURL               string         `json:"leadwebia_url,omitempty"`
	Pagespeed                  map[string]any `json:"pagespeed,omitempty"`
	CoreWebVitalsMobile        map[string]any `json:"core_web_vitals_mobile,omitempty"`
	Location                   map[string]any `json:"location,omitempty"`
}

// Count is the answer of bulk lead operations.
type Count struct {
	Updated *int `json:"updated,omitempty"`
	Deleted *int `json:"deleted,omitempty"`
}

// OutreachMessage is an AI-written cold email for a lead.
type OutreachMessage struct {
	PlaceID         string   `json:"place_id"`
	Subject         string   `json:"subject"`
	Message         string   `json:"message"`
	Language        string   `json:"language"`
	IssuesMentioned []string `json:"issues_mentioned"`
}

// Export is a CSV export: a temporary download URL.
type Export struct {
	Count     int    `json:"count"`
	URL       string `json:"url,omitempty"`
	Filename  string `json:"filename,omitempty"`
	ExpiresAt string `json:"expires_at,omitempty"`
}

// Integrations lists the connected integration kinds.
type Integrations struct {
	Data []string `json:"data"`
}

// Targets lists the campaigns or spreadsheets of an integration.
type Targets struct {
	Kind      string           `json:"kind"`
	Targets   []map[string]any `json:"targets"`
	DefaultID string           `json:"default_id,omitempty"`
}

// SendResult is the state of a send to an integration.
type SendResult struct {
	Kind   string         `json:"kind"`
	Status string         `json:"status"`
	TaskID string         `json:"task_id,omitempty"`
	Counts map[string]any `json:"counts,omitempty"`
}

// Lookup holds the Google Maps candidates for a business name + city.
type Lookup struct {
	LookupID   string           `json:"lookup_id,omitempty"`
	Candidates []map[string]any `json:"candidates"`
}

// Report is a prospect report. Status: queued, running, ready or failed.
type Report struct {
	PlaceID     string         `json:"place_id"`
	Status      string         `json:"status"`
	Score       *float64       `json:"score,omitempty"`
	Grade       string         `json:"grade,omitempty"`
	GeneratedAt string         `json:"generated_at,omitempty"`
	CreditsLeft *int           `json:"credits_left,omitempty"`
	ReportCost  int            `json:"report_cost"`
	Summary     map[string]any `json:"summary,omitempty"`
	Data        map[string]any `json:"data,omitempty"`
	AppURL      string         `json:"app_url"`
}

// Shared is a share link or PDF of a report.
type Shared struct {
	Format string `json:"format"`
	Status string `json:"status"`
	URL    string `json:"url,omitempty"`
}

// WebsiteCheck is the result of POST /tools/website-check.
type WebsiteCheck struct {
	URL          string         `json:"url"`
	Technologies map[string]any `json:"technologies"`
	SSL          map[string]any `json:"ssl"`
	Pagespeed    map[string]any `json:"pagespeed,omitempty"`
}

// WebsiteContacts is the result of POST /tools/emails.
type WebsiteContacts struct {
	Domain       string         `json:"domain"`
	Emails       []string       `json:"emails"`
	Phones       []string       `json:"phones"`
	Socials      map[string]any `json:"socials"`
	ContactPage  string         `json:"contact_page,omitempty"`
	PagesChecked []string       `json:"pages_checked"`
}

// Webhook is an event subscription.
type Webhook struct {
	ID             string   `json:"id"`
	URL            string   `json:"url"`
	Events         []string `json:"events"`
	Description    string   `json:"description,omitempty"`
	Enabled        bool     `json:"enabled"`
	DisabledReason string   `json:"disabled_reason,omitempty"`
	CreatedAt      string   `json:"created_at,omitempty"`
	UpdatedAt      string   `json:"updated_at,omitempty"`
}

// WebhookCreated is a new webhook. SigningSecret is shown only once: store it.
type WebhookCreated struct {
	Webhook
	SigningSecret string `json:"signing_secret"`
}

// Webhooks is GET /webhooks.
type Webhooks struct {
	Data []Webhook `json:"data"`
}

// WebhookTest is the receiver's answer to a ping.
type WebhookTest struct {
	OK         bool   `json:"ok"`
	StatusCode *int   `json:"status_code,omitempty"`
	Error      string `json:"error,omitempty"`
}

// Delivery is one webhook delivery attempt.
type Delivery struct {
	EventID        string `json:"event_id"`
	EventType      string `json:"event_type"`
	Status         string `json:"status"`
	Attempts       int    `json:"attempts"`
	ResponseStatus *int   `json:"response_status,omitempty"`
	MS             *int   `json:"ms,omitempty"`
	Error          string `json:"error,omitempty"`
	CreatedAt      string `json:"created_at,omitempty"`
	UpdatedAt      string `json:"updated_at,omitempty"`
}

// Deliveries is GET /webhooks/{id}/deliveries.
type Deliveries struct {
	Data []Delivery `json:"data"`
}

// Event is the body of a webhook delivery. Data is a [Lead] for lead.created
// and a [Search] for search.*; decode it with json.Unmarshal.
type Event struct {
	ID         string          `json:"id"`
	Type       string          `json:"type"`
	CreatedAt  string          `json:"created_at"`
	APIVersion string          `json:"api_version"`
	Data       json.RawMessage `json:"data"`
}
