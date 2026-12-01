package leadwebia

import (
	"bytes"
	"context"
	"crypto/rand"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"math"
	mrand "math/rand/v2"
	"net/http"
	"net/url"
	"os"
	"strconv"
	"strings"
	"time"
)

const (
	// Version of this package.
	Version = "0.2.0"
	// DefaultBaseURL is the production API.
	DefaultBaseURL = "https://api.leadwebia.com/api/v1"
	// DefaultTimeout per request: website checks with PageSpeed can take ~60 s.
	DefaultTimeout = 90 * time.Second
	// DefaultMaxRetries for 429, 502, 503 and network errors.
	DefaultMaxRetries = 3
	// MaxRetryAfter caps the wait taken from a Retry-After header.
	MaxRetryAfter = 60 * time.Second
)

// Client talks to the LeadWebia API v1. It is safe for concurrent use.
type Client struct {
	apiKey     string
	baseURL    string
	userAgent  string
	httpClient *http.Client
	maxRetries int
	sleep      func(context.Context, time.Duration) error

	// Searches: Google Maps lead searches (they spend credits).
	Searches *SearchesService
	// Leads: saved businesses and their CRM status.
	Leads *LeadsService
	// Exports: CSV exports (paid plans).
	Exports *ExportsService
	// Integrations: push leads to the tools connected in the app.
	Integrations *IntegrationsService
	// Reports: prospect reports (online presence audit of one business).
	Reports *ReportsService
	// Tools: website check and email finder for any URL (no credits).
	Tools *ToolsService
	// Webhooks: event subscriptions (paid plans).
	Webhooks *WebhooksService
}

// Option configures a Client.
type Option func(*Client)

// WithAPIKey sets the API key (otherwise LEADWEBIA_API_KEY is used).
func WithAPIKey(key string) Option { return func(c *Client) { c.apiKey = key } }

// WithBaseURL points the client at another API root (default [DefaultBaseURL]).
func WithBaseURL(u string) Option { return func(c *Client) { c.baseURL = strings.TrimRight(u, "/") } }

// WithHTTPClient uses your own *http.Client (its Timeout applies).
func WithHTTPClient(h *http.Client) Option { return func(c *Client) { c.httpClient = h } }

// WithTimeout sets the per-request timeout (default [DefaultTimeout]).
func WithTimeout(d time.Duration) Option {
	return func(c *Client) {
		h := *c.httpClient
		h.Timeout = d
		c.httpClient = &h
	}
}

// WithMaxRetries sets how many times a retryable failure is retried (default 3; 0 disables).
func WithMaxRetries(n int) Option { return func(c *Client) { c.maxRetries = n } }

// WithUserAgent overrides the User-Agent header.
func WithUserAgent(ua string) Option { return func(c *Client) { c.userAgent = ua } }

// NewClient returns a client. It fails when no API key is given and
// LEADWEBIA_API_KEY is empty. Create a key at https://leadwebia.com/api.
func NewClient(opts ...Option) (*Client, error) {
	c := &Client{
		baseURL:    DefaultBaseURL,
		userAgent:  "leadwebia-go/" + Version,
		httpClient: &http.Client{Timeout: DefaultTimeout},
		maxRetries: DefaultMaxRetries,
		sleep:      sleepContext,
	}
	for _, opt := range opts {
		opt(c)
	}
	if c.apiKey == "" {
		c.apiKey = os.Getenv("LEADWEBIA_API_KEY")
	}
	if c.apiKey == "" {
		return nil, errors.New("leadwebia: pass WithAPIKey or set LEADWEBIA_API_KEY (create a key at https://leadwebia.com/api)")
	}
	c.Searches = &SearchesService{c}
	c.Leads = &LeadsService{c}
	c.Exports = &ExportsService{c}
	c.Integrations = &IntegrationsService{c}
	c.Reports = &ReportsService{c}
	c.Tools = &ToolsService{c}
	c.Webhooks = &WebhooksService{c}
	return c, nil
}

// Me returns the plan, credits and paid_features of the key's account (also a credential test).
func (c *Client) Me(ctx context.Context) (*Account, error) {
	var out Account
	return &out, c.do(ctx, http.MethodGet, "/me", nil, nil, nil, &out)
}

// LeadStatuses lists the account's CRM statuses, in order.
func (c *Client) LeadStatuses(ctx context.Context) ([]LeadStatus, error) {
	var out []LeadStatus
	return out, c.do(ctx, http.MethodGet, "/lead-statuses", nil, nil, nil, &out)
}

// LocationParams narrows GET /locations. Country defaults to "US".
type LocationParams struct {
	City    string
	Country string
	State   string
}

// Locations returns the areas matching a city; pass their AreaID to [SearchesService.Create].
func (c *Client) Locations(ctx context.Context, p LocationParams) (*Areas, error) {
	q := url.Values{}
	q.Set("city", p.City)
	q.Set("country", orDefault(p.Country, "US"))
	setString(q, "state", p.State)
	var out Areas
	return &out, c.do(ctx, http.MethodGet, "/locations", q, nil, nil, &out)
}

// IterLeads is a shortcut for [LeadsService.Iter].
func (c *Client) IterLeads(ctx context.Context, since string, p *LeadFeedParams, onCursor func(string)) func(yield func(LeadBrief, error) bool) {
	return c.Leads.Iter(ctx, since, p, onCursor)
}

// do sends a request, retrying 429/502/503 and network errors, and decodes the JSON answer into out.
func (c *Client) do(ctx context.Context, method, path string, query url.Values, body any, headers map[string]string, out any) error {
	var payload []byte
	if body != nil {
		var err error
		if payload, err = json.Marshal(body); err != nil {
			return fmt.Errorf("leadwebia: encode request: %w", err)
		}
	}
	u := c.baseURL + path
	if len(query) > 0 {
		u += "?" + query.Encode()
	}
	for attempt := 0; ; attempt++ {
		err := c.send(ctx, method, u, payload, body != nil, headers, out)
		if err == nil {
			return nil
		}
		var apiErr *Error
		if !errors.As(err, &apiErr) || !apiErr.retryable() || attempt >= c.maxRetries {
			return err
		}
		if serr := c.sleep(ctx, retryDelay(attempt, apiErr.RetryAfter)); serr != nil {
			return serr
		}
	}
}

func (c *Client) send(ctx context.Context, method, u string, payload []byte, hasBody bool, headers map[string]string, out any) error {
	var reader io.Reader
	if hasBody {
		reader = bytes.NewReader(payload)
	}
	req, err := http.NewRequestWithContext(ctx, method, u, reader)
	if err != nil {
		return fmt.Errorf("leadwebia: build request: %w", err)
	}
	req.Header.Set("Authorization", "Bearer "+c.apiKey)
	req.Header.Set("Accept", "application/json")
	req.Header.Set("User-Agent", c.userAgent)
	if hasBody {
		req.Header.Set("Content-Type", "application/json")
	}
	for k, v := range headers {
		req.Header.Set(k, v)
	}
	resp, err := c.httpClient.Do(req)
	if err != nil {
		if ctx.Err() != nil {
			return ctx.Err()
		}
		return &Error{Message: "could not reach LeadWebia: " + err.Error(), kind: ErrConnection, cause: err}
	}
	defer resp.Body.Close()
	raw, err := io.ReadAll(resp.Body)
	if err != nil {
		if ctx.Err() != nil {
			return ctx.Err()
		}
		return &Error{Message: "could not read the LeadWebia answer: " + err.Error(), kind: ErrConnection, cause: err}
	}
	if resp.StatusCode >= 300 {
		return newAPIError(resp, raw)
	}
	if out == nil || len(bytes.TrimSpace(raw)) == 0 {
		return nil
	}
	if err := json.Unmarshal(raw, out); err != nil {
		return fmt.Errorf("leadwebia: decode %s answer: %w", u, err)
	}
	return nil
}

func newAPIError(resp *http.Response, raw []byte) *Error {
	var envelope struct {
		Error *struct {
			Code      string `json:"code"`
			Message   string `json:"message"`
			RequestID string `json:"request_id"`
			DocsURL   string `json:"docs_url"`
			Details   any    `json:"details"`
		} `json:"error"`
	}
	e := &Error{Status: resp.StatusCode, Message: fmt.Sprintf("HTTP %d", resp.StatusCode)}
	if json.Unmarshal(raw, &envelope) == nil && envelope.Error != nil {
		b := envelope.Error
		e.Code, e.RequestID, e.DocsURL, e.Details = b.Code, b.RequestID, b.DocsURL, b.Details
		if b.Message != "" {
			e.Message = b.Message
		}
	}
	if e.RequestID == "" {
		e.RequestID = resp.Header.Get("X-Request-Id")
	}
	if s, err := strconv.ParseFloat(strings.TrimSpace(resp.Header.Get("Retry-After")), 64); err == nil && s >= 0 {
		e.RetryAfter = time.Duration(s * float64(time.Second))
	}
	e.kind = kindForStatus(resp.StatusCode)
	return e
}

func retryDelay(attempt int, retryAfter time.Duration) time.Duration {
	if retryAfter > 0 {
		return min(retryAfter, MaxRetryAfter)
	}
	backoff := math.Min(0.5*math.Pow(2, float64(attempt)), 8)
	return time.Duration((backoff + mrand.Float64()*0.25) * float64(time.Second))
}

func sleepContext(ctx context.Context, d time.Duration) error {
	t := time.NewTimer(d)
	defer t.Stop()
	select {
	case <-ctx.Done():
		return ctx.Err()
	case <-t.C:
		return nil
	}
}

// newIdempotencyKey returns a random UUID v4.
func newIdempotencyKey() string {
	var b [16]byte
	_, _ = rand.Read(b[:])
	b[6] = (b[6] & 0x0f) | 0x40
	b[8] = (b[8] & 0x3f) | 0x80
	return fmt.Sprintf("%x-%x-%x-%x-%x", b[0:4], b[4:6], b[6:8], b[8:10], b[10:16])
}

func p(segment string) string { return url.PathEscape(segment) }

func id(n int64) string { return strconv.FormatInt(n, 10) }

func orDefault(v, def string) string {
	if v == "" {
		return def
	}
	return v
}

func setString(q url.Values, key, v string) {
	if v != "" {
		q.Set(key, v)
	}
}

func setInt(q url.Values, key string, v int64) {
	if v != 0 {
		q.Set(key, strconv.FormatInt(v, 10))
	}
}

func setBool(q url.Values, key string, v *bool) {
	if v != nil {
		q.Set(key, strconv.FormatBool(*v))
	}
}

// Bool returns a pointer to v, for the optional filters of [LeadListParams].
func Bool(v bool) *bool { return &v }

// String returns a pointer to v, for optional fields such as [WebhookUpdate].Description.
func String(v string) *string { return &v }
