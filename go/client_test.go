package leadwebia

import (
	"context"
	"crypto/hmac"
	"crypto/sha256"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"net/url"
	"reflect"
	"strings"
	"sync"
	"testing"
	"time"
)

const testKey = "lw_live_test_key_not_real"

type call struct {
	Method, Path, RawPath string
	Query                 url.Values
	Body                  any
	Header                http.Header
}

type reply struct {
	status  int
	body    string
	headers map[string]string
}

// fake is a local API: it records every request and answers from a queue, else 200 echo.
type fake struct {
	mu    sync.Mutex
	calls []call
	queue []reply
	srv   *httptest.Server
}

func newFake(t *testing.T) *fake {
	f := &fake{}
	f.srv = httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		raw, _ := io.ReadAll(r.Body)
		var body any
		if len(raw) > 0 {
			_ = json.Unmarshal(raw, &body)
		}
		f.mu.Lock()
		f.calls = append(f.calls, call{r.Method, r.URL.Path, r.URL.EscapedPath(), r.URL.Query(), body, r.Header.Clone()})
		rep := reply{200, fmt.Sprintf(`{"ok":true,"path":%q}`, r.URL.Path), nil}
		if len(f.queue) > 0 {
			rep, f.queue = f.queue[0], f.queue[1:]
		}
		f.mu.Unlock()
		w.Header().Set("Content-Type", "application/json")
		for k, v := range rep.headers {
			w.Header().Set(k, v)
		}
		w.WriteHeader(rep.status)
		_, _ = io.WriteString(w, rep.body)
	}))
	t.Cleanup(f.srv.Close)
	return f
}

func (f *fake) push(r ...reply) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.queue = append(f.queue, r...)
}

func (f *fake) last() call { return f.calls[len(f.calls)-1] }

func errReply(status int, code string, headers map[string]string) reply {
	body := fmt.Sprintf(`{"error":{"code":%q,"message":"msg %s","status":%d,"request_id":"req_1","docs_url":"https://leadwebia.com/docs/api#errors"}}`, code, code, status)
	return reply{status, body, headers}
}

func newTestClient(t *testing.T, f *fake, opts ...Option) (*Client, *[]time.Duration) {
	t.Helper()
	sleeps := &[]time.Duration{}
	all := append([]Option{WithAPIKey(testKey), WithBaseURL(f.srv.URL + "/api/v1/"), WithTimeout(5 * time.Second)}, opts...)
	c, err := NewClient(all...)
	if err != nil {
		t.Fatal(err)
	}
	c.sleep = func(_ context.Context, d time.Duration) error { *sleeps = append(*sleeps, d); return nil }
	return c, sleeps
}

var ctx = context.Background()

func TestAuthHeaderAndUserAgent(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	if _, err := c.Me(ctx); err != nil {
		t.Fatal(err)
	}
	h := f.last().Header
	if h.Get("Authorization") != "Bearer "+testKey || h.Get("User-Agent") != "leadwebia-go/"+Version {
		t.Fatalf("headers: %v", h)
	}
	if f.last().Path != "/api/v1/me" {
		t.Fatalf("path %s", f.last().Path)
	}
}

func TestKeyFromEnvAndMissingKey(t *testing.T) {
	f := newFake(t)
	t.Setenv("LEADWEBIA_API_KEY", "lw_live_from_env")
	c, err := NewClient(WithBaseURL(f.srv.URL))
	if err != nil {
		t.Fatal(err)
	}
	_, _ = c.Me(ctx)
	if got := f.last().Header.Get("Authorization"); got != "Bearer lw_live_from_env" {
		t.Fatalf("got %q", got)
	}
	t.Setenv("LEADWEBIA_API_KEY", "")
	if _, err := NewClient(); err == nil {
		t.Fatal("expected an error without a key")
	}
}

func TestQueryParamsAndEscaping(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	_, _ = c.Leads.List(ctx, LeadListParams{SearchID: 7, HasEmail: Bool(true), UsesAds: Bool(false), Limit: 10})
	want := url.Values{"search_id": {"7"}, "has_email": {"true"}, "uses_ads": {"false"}, "limit": {"10"}, "offset": {"0"}}
	if !reflect.DeepEqual(f.last().Query, want) {
		t.Fatalf("query %v", f.last().Query)
	}
	_, _ = c.Locations(ctx, LocationParams{City: "Austin", State: "TX"})
	if !reflect.DeepEqual(f.last().Query, url.Values{"city": {"Austin"}, "country": {"US"}, "state": {"TX"}}) {
		t.Fatalf("query %v", f.last().Query)
	}
	_, _ = c.Leads.Get(ctx, "ChIJ/a b")
	if f.last().RawPath != "/api/v1/leads/ChIJ%2Fa%20b" {
		t.Fatalf("raw path %s", f.last().RawPath)
	}
}

func TestDelete204(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	f.push(reply{204, "", nil})
	if err := c.Webhooks.Delete(ctx, "wh_1"); err != nil {
		t.Fatal(err)
	}
	if f.last().Method != "DELETE" {
		t.Fatal(f.last().Method)
	}
}

func TestEveryOperationHitsItsRoute(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	type m = map[string]any
	cases := []struct {
		run          func() error
		method, path string
		body         any
	}{
		{func() error { f.push(reply{200, `[]`, nil}); _, e := c.LeadStatuses(ctx); return e }, "GET", "/lead-statuses", nil},
		{func() error { _, e := c.Searches.List(ctx, SearchListParams{Status: "running"}); return e }, "GET", "/searches", nil},
		{func() error { _, e := c.Searches.Updates(ctx, "abc"); return e }, "GET", "/searches", nil},
		{func() error { _, e := c.Searches.Get(ctx, 5); return e }, "GET", "/searches/5", nil},
		{func() error { _, e := c.Searches.Runs(ctx, 5); return e }, "GET", "/searches/5/runs", nil},
		{func() error { _, e := c.Searches.Remaining(ctx, 5); return e }, "GET", "/searches/5/remaining", nil},
		{func() error { _, e := c.Leads.SetStatus(ctx, "p1", "Contacted"); return e }, "PATCH", "/leads/p1", m{"status": "Contacted"}},
		{func() error { _, e := c.Leads.SetStatus(ctx, "p1", ""); return e }, "PATCH", "/leads/p1", m{"status": nil}},
		{func() error { _, e := c.Leads.BulkStatus(ctx, "Won", LeadSelection{SearchID: 5}); return e }, "POST", "/leads/status", m{"search_id": 5.0, "status": "Won"}},
		{func() error { _, e := c.Leads.Delete(ctx, "p1"); return e }, "DELETE", "/leads/p1", nil},
		{func() error { _, e := c.Leads.BulkDelete(ctx, []string{"p1", "p2"}); return e }, "POST", "/leads/delete", m{"place_ids": []any{"p1", "p2"}}},
		{func() error { _, e := c.Leads.OutreachMessage(ctx, "p1", OutreachParams{Language: "en"}); return e }, "POST", "/leads/p1/outreach-message", m{"language": "en"}},
		{func() error { _, e := c.Exports.Create(ctx, LeadSelection{SearchID: 5}, "without"); return e }, "POST", "/exports", m{"search_id": 5.0, "website": "without"}},
		{func() error { _, e := c.Integrations.List(ctx); return e }, "GET", "/integrations", nil},
		{func() error { _, e := c.Integrations.Targets(ctx, "instantly"); return e }, "GET", "/integrations/instantly/targets", nil},
		{func() error {
			_, e := c.Integrations.Send(ctx, "instantly", SendParams{LeadSelection: LeadSelection{SearchID: 5}, CampaignID: "c1"})
			return e
		}, "POST", "/integrations/instantly/send", m{"search_id": 5.0, "campaign_id": "c1"}},
		{func() error { _, e := c.Integrations.SendStatus(ctx, "t1"); return e }, "GET", "/integrations/sends/t1", nil},
		{func() error {
			_, e := c.Reports.Lookup(ctx, LookupParams{Name: "Joe's Pizza", City: "Austin"})
			return e
		}, "POST", "/reports/lookup", m{"name": "Joe's Pizza", "city": "Austin", "country": "US"}},
		{func() error { _, e := c.Reports.Create(ctx, CreateReportParams{PlaceID: "p1"}); return e }, "POST", "/reports", m{"place_id": "p1", "refresh": false}},
		{func() error { _, e := c.Reports.Get(ctx, "p1", true); return e }, "GET", "/reports/p1", nil},
		{func() error { _, e := c.Reports.Share(ctx, "p1", "pdf", ""); return e }, "POST", "/reports/p1/share", m{"format": "pdf", "language": "en"}},
		{func() error { _, e := c.Reports.PDF(ctx, "p1"); return e }, "GET", "/reports/p1/pdf", nil},
		{func() error { _, e := c.Tools.WebsiteCheck(ctx, "example.com", false); return e }, "POST", "/tools/website-check", m{"url": "example.com", "include_pagespeed": false}},
		{func() error { _, e := c.Tools.Emails(ctx, "example.com"); return e }, "POST", "/tools/emails", m{"url": "example.com"}},
		{func() error { _, e := c.Webhooks.List(ctx); return e }, "GET", "/webhooks", nil},
		{func() error {
			_, e := c.Webhooks.Create(ctx, "https://x.test/h", []string{"lead.created"}, "")
			return e
		}, "POST", "/webhooks", m{"url": "https://x.test/h", "events": []any{"lead.created"}}},
		{func() error { _, e := c.Webhooks.Get(ctx, "w1"); return e }, "GET", "/webhooks/w1", nil},
		{func() error { _, e := c.Webhooks.Update(ctx, "w1", WebhookUpdate{Enabled: Bool(false)}); return e }, "PATCH", "/webhooks/w1", m{"enabled": false}},
		{func() error { _, e := c.Webhooks.Test(ctx, "w1"); return e }, "POST", "/webhooks/w1/test", nil},
		{func() error { _, e := c.Webhooks.Deliveries(ctx, "w1"); return e }, "GET", "/webhooks/w1/deliveries", nil},
	}
	for _, tc := range cases {
		if err := tc.run(); err != nil {
			t.Fatalf("%s %s: %v", tc.method, tc.path, err)
		}
		got := f.last()
		if got.Method != tc.method || got.Path != "/api/v1"+tc.path {
			t.Fatalf("want %s %s, got %s %s", tc.method, tc.path, got.Method, got.Path)
		}
		var want any
		if tc.body != nil {
			want = tc.body
		}
		if !reflect.DeepEqual(got.Body, want) {
			t.Fatalf("%s %s body: want %#v got %#v", tc.method, tc.path, want, got.Body)
		}
	}
}

func TestSearchCreateSendsGeneratedKey(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	params := CreateSearchParams{Niches: []string{"plumber"}, AreaIDs: []string{"a1"}, MaxLeads: 50, OnlyWithoutWebsite: true}
	_, _ = c.Searches.Create(ctx, params)
	_, _ = c.Searches.Create(ctx, params)
	k1, k2 := f.calls[0].Header.Get("Idempotency-Key"), f.calls[1].Header.Get("Idempotency-Key")
	if len(k1) != 36 || k1 == k2 {
		t.Fatalf("keys %q %q", k1, k2)
	}
	body := f.calls[0].Body.(map[string]any)
	if body["max_leads"] != 50.0 || body["only_without_website"] != true || body["language"] != "en" {
		t.Fatalf("body %v", body)
	}
	if _, ok := body["IdempotencyKey"]; ok {
		t.Fatal("idempotency key leaked into the body")
	}
}

func TestIdempotencyKeyReusedOnRetry(t *testing.T) {
	f := newFake(t)
	c, sleeps := newTestClient(t, f)
	f.push(errReply(503, "upstream_error", nil), errReply(429, "rate_limited", map[string]string{"Retry-After": "2"}))
	if _, err := c.Searches.More(ctx, 9, MoreParams{MaxLeads: 25, IdempotencyKey: "run-42"}); err != nil {
		t.Fatal(err)
	}
	if len(f.calls) != 3 {
		t.Fatalf("%d calls", len(f.calls))
	}
	for _, cl := range f.calls {
		if cl.Header.Get("Idempotency-Key") != "run-42" {
			t.Fatal("key changed on retry")
		}
	}
	if f.last().Path != "/api/v1/searches/9/more" || (*sleeps)[1] != 2*time.Second {
		t.Fatalf("path %s sleeps %v", f.last().Path, *sleeps)
	}
}

func TestRetryAfterHonouredAndCapped(t *testing.T) {
	f := newFake(t)
	c, sleeps := newTestClient(t, f)
	f.push(errReply(429, "rate_limited", map[string]string{"Retry-After": "7"}),
		errReply(429, "rate_limited", map[string]string{"Retry-After": "999"}))
	if _, err := c.Me(ctx); err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(*sleeps, []time.Duration{7 * time.Second, 60 * time.Second}) {
		t.Fatalf("sleeps %v", *sleeps)
	}
}

func TestRetry502ThenGiveUp(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	for i := 0; i < 4; i++ {
		f.push(errReply(502, "upstream_error", nil))
	}
	_, err := c.Me(ctx)
	var apiErr *Error
	if !errors.As(err, &apiErr) || !errors.Is(err, ErrServer) || apiErr.Code != "upstream_error" {
		t.Fatalf("err %v", err)
	}
	if len(f.calls) != 4 {
		t.Fatalf("%d calls, want 1 + 3 retries", len(f.calls))
	}
}

func TestNoRetryOn500Or4xx(t *testing.T) {
	f := newFake(t)
	c, sleeps := newTestClient(t, f)
	for _, tc := range []struct {
		status int
		code   string
	}{{500, "internal_error"}, {402, "insufficient_credits"}, {409, "search_exhausted"}} {
		f.calls = nil
		f.push(errReply(tc.status, tc.code, nil))
		if _, err := c.Me(ctx); err == nil || len(f.calls) != 1 {
			t.Fatalf("%d: err %v, %d calls", tc.status, err, len(f.calls))
		}
	}
	if len(*sleeps) != 0 {
		t.Fatalf("slept %v", *sleeps)
	}
}

func TestNetworkErrorRetried(t *testing.T) {
	sleeps := 0
	c, _ := NewClient(WithAPIKey(testKey), WithBaseURL("http://127.0.0.1:9"), WithTimeout(time.Second), WithMaxRetries(2))
	c.sleep = func(context.Context, time.Duration) error { sleeps++; return nil }
	_, err := c.Me(ctx)
	var apiErr *Error
	if !errors.Is(err, ErrConnection) || !errors.As(err, &apiErr) || apiErr.Status != 0 {
		t.Fatalf("err %v", err)
	}
	if sleeps != 2 {
		t.Fatalf("%d sleeps", sleeps)
	}
}

func TestContextCancelStopsRetries(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	c.sleep = sleepContext
	f.push(errReply(503, "upstream_error", map[string]string{"Retry-After": "30"}))
	cctx, cancel := context.WithTimeout(ctx, 50*time.Millisecond)
	defer cancel()
	if _, err := c.Me(cctx); !errors.Is(err, context.DeadlineExceeded) {
		t.Fatalf("err %v", err)
	}
}

func TestTypedErrors(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	for _, tc := range []struct {
		status int
		code   string
		kind   error
	}{
		{401, "invalid_api_key", ErrAuthentication},
		{402, "insufficient_credits", ErrInsufficientCredits},
		{403, "paid_plan_required", ErrPermissionDenied},
		{404, "lead_not_found", ErrNotFound},
		{409, "idempotency_conflict", ErrConflict},
		{422, "validation_error", ErrValidation},
		{500, "internal_error", ErrServer},
	} {
		f.push(errReply(tc.status, tc.code, nil))
		_, err := c.Me(ctx)
		var apiErr *Error
		if !errors.Is(err, tc.kind) || !errors.As(err, &apiErr) {
			t.Fatalf("%s: %v", tc.code, err)
		}
		if apiErr.Code != tc.code || apiErr.Status != tc.status || apiErr.Message != "msg "+tc.code ||
			apiErr.RequestID != "req_1" || !strings.HasPrefix(apiErr.DocsURL, "https://leadwebia.com/docs/api") {
			t.Fatalf("%+v", apiErr)
		}
	}
}

func TestRateLimitErrorAfterRetries(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f, WithMaxRetries(0))
	f.push(errReply(429, "email_lookup_limit", map[string]string{"Retry-After": "30"}))
	_, err := c.Tools.Emails(ctx, "example.com")
	var apiErr *Error
	if !errors.Is(err, ErrRateLimit) || !errors.As(err, &apiErr) || apiErr.Code != "email_lookup_limit" || apiErr.RetryAfter != 30*time.Second {
		t.Fatalf("err %v", err)
	}
}

func TestNonJSONError(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	f.push(reply{418, "<html>teapot</html>", nil})
	_, err := c.Me(ctx)
	var apiErr *Error
	if !errors.As(err, &apiErr) || apiErr.Message != "HTTP 418" || apiErr.Status != 418 || apiErr.Code != "" || !errors.Is(err, ErrAPI) {
		t.Fatalf("err %v", err)
	}
}

func TestIterLeadsFollowsCursor(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	f.push(reply{200, `{"data":[{"place_id":"a"},{"place_id":"b"}],"next_cursor":"c1","has_more":true}`, nil},
		reply{200, `{"data":[{"place_id":"c"}],"next_cursor":"c2","has_more":false}`, nil})
	var ids, cursors []string
	for lead, err := range c.IterLeads(ctx, "", &LeadFeedParams{SearchID: 5}, func(cur string) { cursors = append(cursors, cur) }) {
		if err != nil {
			t.Fatal(err)
		}
		ids = append(ids, lead.PlaceID)
	}
	if !reflect.DeepEqual(ids, []string{"a", "b", "c"}) || !reflect.DeepEqual(cursors, []string{"c1", "c2"}) {
		t.Fatalf("ids %v cursors %v", ids, cursors)
	}
	if f.calls[0].Query.Get("since") != "0" || f.calls[1].Query.Get("since") != "c1" || f.calls[0].Query.Get("search_id") != "5" {
		t.Fatalf("queries %v %v", f.calls[0].Query, f.calls[1].Query)
	}
}

func TestEmptyFeedKeepsCursor(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	f.push(reply{200, `{"data":[],"next_cursor":null,"has_more":false}`, nil})
	var cursors []string
	n := 0
	for range c.Leads.Iter(ctx, "saved", nil, func(cur string) { cursors = append(cursors, cur) }) {
		n++
	}
	if n != 0 || !reflect.DeepEqual(cursors, []string{"saved"}) {
		t.Fatalf("n %d cursors %v", n, cursors)
	}
}

func TestIterStopsOnError(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	f.push(errReply(401, "invalid_api_key", nil))
	for _, err := range c.Leads.Iter(ctx, "0", nil, nil) {
		if !errors.Is(err, ErrAuthentication) {
			t.Fatalf("err %v", err)
		}
	}
}

func TestWaitPollsUntilFinished(t *testing.T) {
	f := newFake(t)
	c, sleeps := newTestClient(t, f)
	f.push(reply{200, `{"search_id":5,"status":"queued"}`, nil}, reply{200, `{"search_id":5,"status":"running"}`, nil},
		reply{200, `{"search_id":5,"status":"delivered","delivered":3}`, nil})
	s, err := c.Searches.Wait(ctx, 5, &WaitOptions{PollInterval: time.Second})
	if err != nil || s.Delivered != 3 || !reflect.DeepEqual(*sleeps, []time.Duration{time.Second, time.Second}) {
		t.Fatalf("s %+v err %v sleeps %v", s, err, *sleeps)
	}
}

func TestModelsDecode(t *testing.T) {
	f := newFake(t)
	c, _ := newTestClient(t, f)
	f.push(reply{200, `{"place_id":"p1","name":"Joe's","rating":4.5,"emails":["a@b.co"],"has_website":false,"search_id":12,"ads":["meta"],"pagespeed":null}`, nil})
	lead, err := c.Leads.Get(ctx, "p1")
	if err != nil || lead.Name != "Joe's" || *lead.Rating != 4.5 || *lead.SearchID != 12 || lead.Ads[0] != "meta" {
		t.Fatalf("lead %+v err %v", lead, err)
	}
	f.push(reply{201, `{"id":"w1","url":"https://x.test","events":["lead.created"],"enabled":true,"signing_secret":"whsec_1"}`, nil})
	hook, err := c.Webhooks.Create(ctx, "https://x.test", []string{"lead.created"}, "")
	if err != nil || hook.ID != "w1" || hook.SigningSecret != "whsec_1" {
		t.Fatalf("hook %+v err %v", hook, err)
	}
}

const (
	sigSecret = "whsec_test"
	sigBody   = `{"id":"evt_1","type":"lead.created","api_version":"v1","data":{}}`
)

func TestSignatureValid(t *testing.T) {
	header := ComputeSignature([]byte(sigBody), sigSecret)
	if !strings.HasPrefix(header, "sha256=") || len(header) != 71 {
		t.Fatal(header)
	}
	if !VerifySignature([]byte(sigBody), header, sigSecret) || !VerifySignature([]byte(sigBody), header+" ", sigSecret) {
		t.Fatal("valid signature rejected")
	}
}

func TestSignatureKnownVector(t *testing.T) {
	mac := hmac.New(sha256.New, []byte(sigSecret))
	mac.Write([]byte(sigBody))
	if want := "sha256=" + hex.EncodeToString(mac.Sum(nil)); ComputeSignature([]byte(sigBody), sigSecret) != want {
		t.Fatal("signature mismatch")
	}
	// Same vector as the Python, Node, Rust and Ruby SDKs.
	if ComputeSignature([]byte(sigBody), sigSecret) != "sha256="+knownVector {
		t.Fatalf("got %s", ComputeSignature([]byte(sigBody), sigSecret))
	}
}

func TestSignatureInvalid(t *testing.T) {
	header := ComputeSignature([]byte(sigBody), sigSecret)
	for name, ok := range map[string]bool{
		"body changed": VerifySignature([]byte(sigBody+" "), header, sigSecret),
		"other secret": VerifySignature([]byte(sigBody), header, "other"),
		"empty header": VerifySignature([]byte(sigBody), "", sigSecret),
		"no prefix":    VerifySignature([]byte(sigBody), strings.TrimPrefix(header, "sha256="), sigSecret),
		"empty secret": VerifySignature([]byte(sigBody), header, ""),
	} {
		if ok {
			t.Fatalf("%s: accepted", name)
		}
	}
}

// knownVector is hex HMAC-SHA256(sigBody, sigSecret), shared by every LeadWebia SDK's tests.
const knownVector = "f67844254fe8e35fb0b0ef3bf9734b39e29263ef6d39238a37fd068766f6ef66"
