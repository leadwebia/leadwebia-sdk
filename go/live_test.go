package leadwebia_test

// Optional integration tests against production. Skipped unless
// LEADWEBIA_API_KEY is set (in the environment or in the git-ignored
// sdk/.env.test). Read-only, plus ONE search of at most LEADWEBIA_LIVE_SPEND
// leads (max 5) when that is set. Never prints the key.

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"os"
	"strconv"
	"strings"
	"testing"
	"time"

	leadwebia "github.com/leadwebia/leadwebia-sdk/go"
)

func liveClient(t *testing.T) *leadwebia.Client {
	t.Helper()
	loadEnvFile("../.env.test")
	if os.Getenv("LEADWEBIA_API_KEY") == "" {
		t.Skip("set LEADWEBIA_API_KEY (or sdk/.env.test) to run against production")
	}
	c, err := leadwebia.NewClient(leadwebia.WithBaseURL(baseURL()))
	if err != nil {
		t.Fatal(err)
	}
	return c
}

func baseURL() string {
	if u := os.Getenv("LEADWEBIA_BASE_URL"); u != "" {
		return u
	}
	return leadwebia.DefaultBaseURL
}

func loadEnvFile(path string) {
	f, err := os.Open(path)
	if err != nil {
		return
	}
	defer f.Close()
	s := bufio.NewScanner(f)
	for s.Scan() {
		line := strings.TrimSpace(s.Text())
		name, value, ok := strings.Cut(line, "=")
		if !ok || strings.HasPrefix(line, "#") {
			continue
		}
		name = strings.TrimSpace(name)
		if os.Getenv(name) == "" {
			os.Setenv(name, strings.Trim(strings.TrimSpace(value), `"'`))
		}
	}
}

func TestLiveMeAndBadKey(t *testing.T) {
	c := liveClient(t)
	ctx := context.Background()
	me, err := c.Me(ctx)
	if err != nil || me.Plan == "" {
		t.Fatalf("me %+v err %v", me, err)
	}
	bad, _ := leadwebia.NewClient(leadwebia.WithAPIKey("lw_live_invalid"), leadwebia.WithBaseURL(baseURL()), leadwebia.WithMaxRetries(0))
	_, err = bad.Me(ctx)
	var apiErr *leadwebia.Error
	if !errors.Is(err, leadwebia.ErrAuthentication) || !errors.As(err, &apiErr) || apiErr.Code != "invalid_api_key" {
		t.Fatalf("err %v", err)
	}
}

func TestLiveReads(t *testing.T) {
	c := liveClient(t)
	ctx := context.Background()
	areas, err := c.Locations(ctx, leadwebia.LocationParams{City: "Austin", State: "TX"})
	if err != nil || len(areas.Data) == 0 || areas.Data[0].AreaID == "" {
		t.Fatalf("areas %+v err %v", areas, err)
	}
	if _, err := c.Searches.List(ctx, leadwebia.SearchListParams{Limit: 1}); err != nil {
		t.Fatal(err)
	}
	if _, err := c.Leads.List(ctx, leadwebia.LeadListParams{Limit: 1}); err != nil {
		t.Fatal(err)
	}
	if _, err := c.LeadStatuses(ctx); err != nil {
		t.Fatal(err)
	}
	if feed, err := c.Leads.Feed(ctx, "now", nil); err != nil || feed.NextCursor == "" {
		t.Fatalf("feed %+v err %v", feed, err)
	}
	site, err := c.Tools.WebsiteCheck(ctx, "example.com", false)
	if err != nil || !strings.Contains(site.URL, "example.com") {
		t.Fatalf("site %+v err %v", site, err)
	}
}

func TestLiveOneSmallSearch(t *testing.T) {
	c := liveClient(t)
	spend, _ := strconv.Atoi(os.Getenv("LEADWEBIA_LIVE_SPEND"))
	spend = min(spend, 5)
	if spend <= 0 {
		t.Skip("set LEADWEBIA_LIVE_SPEND=1..5 to run one real search (spends credits)")
	}
	ctx := context.Background()
	areas, err := c.Locations(ctx, leadwebia.LocationParams{City: "Austin", State: "TX"})
	if err != nil {
		t.Fatal(err)
	}
	params := leadwebia.CreateSearchParams{
		Niches: []string{"plumber"}, AreaIDs: []string{areas.Data[0].AreaID}, MaxLeads: spend,
		IdempotencyKey: fmt.Sprintf("sdk-go-live-%d", time.Now().UnixNano()),
	}
	search, err := c.Searches.Create(ctx, params)
	if err != nil {
		t.Fatal(err)
	}
	again, err := c.Searches.Create(ctx, params)
	if err != nil || again.SearchID != search.SearchID {
		t.Fatalf("idempotent replay: %+v %v", again, err)
	}
	done, err := c.Searches.Wait(ctx, search.SearchID, &leadwebia.WaitOptions{PollInterval: 15 * time.Second, Timeout: 15 * time.Minute})
	if err != nil || (done.Status != "delivered" && done.Status != "completed") {
		t.Fatalf("done %+v err %v", done, err)
	}
	page, err := c.Leads.List(ctx, leadwebia.LeadListParams{SearchID: search.SearchID, Limit: 25})
	if err != nil || len(page.Data) > spend {
		t.Fatalf("page %d leads, err %v", len(page.Data), err)
	}
}
