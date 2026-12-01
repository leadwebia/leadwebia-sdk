package leadwebia_test

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log"
	"net/http"

	leadwebia "github.com/leadwebia/leadwebia-sdk/go"
)

// Find plumbers without a website in Austin, TX, and print their contacts.
func Example() {
	ctx := context.Background()
	client, err := leadwebia.NewClient() // reads LEADWEBIA_API_KEY
	if err != nil {
		log.Fatal(err)
	}
	areas, err := client.Locations(ctx, leadwebia.LocationParams{City: "Austin", State: "TX"})
	if err != nil {
		log.Fatal(err)
	}
	search, err := client.Searches.Create(ctx, leadwebia.CreateSearchParams{
		Niches:             []string{"plumber", "roofing contractor"},
		AreaIDs:            []string{areas.Data[0].AreaID},
		MaxLeads:           50,
		OnlyWithoutWebsite: true,
	})
	if err != nil {
		log.Fatal(err)
	}
	if _, err := client.Searches.Wait(ctx, search.SearchID, nil); err != nil {
		log.Fatal(err)
	}
	page, err := client.Leads.List(ctx, leadwebia.LeadListParams{SearchID: search.SearchID, Limit: 100})
	if err != nil {
		log.Fatal(err)
	}
	for _, lead := range page.Data {
		fmt.Println(lead.Name, lead.Phone, lead.Emails)
	}
}

// Follow the polling cursor to get only the leads saved since last time.
func ExampleLeadsService_Iter() {
	ctx := context.Background()
	client, _ := leadwebia.NewClient()
	cursor := "0" // "0" = everything, "now" = from now on, or the cursor you stored
	for lead, err := range client.Leads.Iter(ctx, cursor, nil, func(next string) { cursor = next }) {
		if err != nil {
			log.Fatal(err)
		}
		fmt.Println(lead.PlaceID, lead.Name)
	}
	fmt.Println("store this cursor:", cursor)
}

// Branch on the error kind or on the API's error code.
func ExampleError() {
	ctx := context.Background()
	client, _ := leadwebia.NewClient()
	_, err := client.Searches.More(ctx, 123, leadwebia.MoreParams{MaxLeads: 100})
	var apiErr *leadwebia.Error
	switch {
	case errors.Is(err, leadwebia.ErrInsufficientCredits):
		fmt.Println("top up your credits")
	case errors.As(err, &apiErr) && apiErr.Code == "search_exhausted":
		fmt.Println("this area is used up, search a new one")
	case err != nil:
		fmt.Println(err)
	}
}

// Receive webhook deliveries and check their signature.
func ExampleVerifySignature() {
	secret := "whsec_..." // the signing_secret returned by Webhooks.Create
	http.HandleFunc("/leadwebia", func(w http.ResponseWriter, r *http.Request) {
		body, _ := io.ReadAll(r.Body)
		if !leadwebia.VerifySignature(body, r.Header.Get(leadwebia.SignatureHeader), secret) {
			http.Error(w, "bad signature", http.StatusUnauthorized)
			return
		}
		w.WriteHeader(http.StatusNoContent)
	})
}

// Website check: CMS, tech stack, SSL and PageSpeed of any site.
func ExampleToolsService_WebsiteCheck() {
	ctx := context.Background()
	client, _ := leadwebia.NewClient()
	site, err := client.Tools.WebsiteCheck(ctx, "example.com", true)
	if err != nil {
		log.Fatal(err)
	}
	fmt.Println(site.Technologies["cms"], site.SSL["days_remaining"])
}
