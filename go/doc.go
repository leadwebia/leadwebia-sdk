// Package leadwebia is the official Go client for the LeadWebia API v1
// (https://leadwebia.com/docs/api).
//
// LeadWebia (https://leadwebia.com) finds local businesses on Google Maps by
// niche and city, with their emails, phones and a website audit. With this
// package you can start lead searches, read and filter the leads, set their CRM
// status, export them, push them to your tools, build prospect reports, run the
// website tools and receive leads by webhook.
//
// The package uses only the standard library.
//
// # Authentication
//
// Create an API key in the app at https://leadwebia.com/api and pass it with
// [WithAPIKey], or set the LEADWEBIA_API_KEY environment variable:
//
//	client, err := leadwebia.NewClient() // reads LEADWEBIA_API_KEY
//	if err != nil {
//		log.Fatal(err)
//	}
//	me, err := client.Me(ctx)
//
// # Searches and leads
//
//	areas, _ := client.Locations(ctx, leadwebia.LocationParams{City: "Austin", State: "TX"})
//	search, _ := client.Searches.Create(ctx, leadwebia.CreateSearchParams{
//		Niches:             []string{"plumber"},
//		AreaIDs:            []string{areas.Data[0].AreaID},
//		MaxLeads:           50,
//		OnlyWithoutWebsite: true,
//	})
//	search, _ = client.Searches.Wait(ctx, search.SearchID, nil)
//	page, _ := client.Leads.List(ctx, leadwebia.LeadListParams{SearchID: search.SearchID, Limit: 100})
//
// Credit-spending calls ([SearchesService.Create] and [SearchesService.More])
// send an Idempotency-Key, generated when you don't pass one and reused on
// automatic retries, so a retry never starts (or charges) a search twice.
//
// # Retries and errors
//
// Requests are retried only on 429 (honouring Retry-After, capped at 60 s), 502,
// 503 and network errors, up to 3 times by default ([WithMaxRetries]). Every API
// error is an [*Error] carrying the error envelope's code, message, status and
// request id; test its kind with errors.Is:
//
//	if errors.Is(err, leadwebia.ErrInsufficientCredits) { ... }
//	var apiErr *leadwebia.Error
//	if errors.As(err, &apiErr) && apiErr.Code == "search_exhausted" { ... }
//
// # New leads and webhooks
//
// [LeadsService.Iter] follows the polling cursor (GET /leads?since=) and
// [VerifySignature] checks the X-LeadWebia-Signature header of webhook
// deliveries in constant time.
package leadwebia
