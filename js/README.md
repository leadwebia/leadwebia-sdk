# LeadWebia for Node.js & TypeScript

Official Node.js client for the [LeadWebia API](https://leadwebia.com/docs/api). Find local businesses on Google Maps by niche and city, get their emails, phones and website audit, manage them as leads, and push them to your tools or receive them by webhook.

[LeadWebia](https://leadwebia.com) is a lead generation tool for web designers, agencies and anyone who sells to local businesses: it finds businesses with or without a website, their contact details and what their current website is missing. The API does with an API key what you do in the app.

- Zero runtime dependencies, typed, ESM and CommonJS. Node 18+ (also Bun and Deno).
- Automatic `Idempotency-Key` on searches, so a retry never charges twice.
- Retries on `429` (honouring `Retry-After`), `502`, `503` and network errors.
- Typed errors per `error.code`, async iteration over new leads, webhook signature check.

## Install

```bash
npm install leadwebia
```

## Authentication

Create an API key in the app: [leadwebia.com/api](https://leadwebia.com/api) (Integrations → API). Pass it to the client or set `LEADWEBIA_API_KEY`.

```ts
import { LeadWebia } from 'leadwebia';

const client = new LeadWebia({ apiKey: process.env.LEADWEBIA_API_KEY });
console.log((await client.me()).credits);
```

Use it on your server only: the key spends your account's credits.

CommonJS: `const { LeadWebia } = require('leadwebia');`

## Find leads

```ts
const client = new LeadWebia();

// 1. Pick the area
const [area] = (await client.locations('Austin', { state: 'TX' })).data;

// 2. Start a search: plumbers and roofers without a website, up to 50 businesses
const search = await client.searches.create({
  niches: ['plumber', 'roofing contractor'],
  area_ids: [area.area_id],
  max_leads: 50,
  only_without_website: true,
});

// 3. Wait for it and read the leads
await client.searches.wait(search.search_id);
const page = await client.leads.list({ search_id: search.search_id, limit: 100 });
for (const lead of page.data) console.log(lead.name, lead.phone, lead.emails);
```

A search reserves `max_leads` credits and charges 1 per business delivered (with `only_with_email: true`, 1 per business delivered with an email); unused credits return. `client.searches.more(searchId, { max_leads: 50 })` loads more in the same area.

## New leads as they arrive

`iterLeads` follows the polling cursor. Store the last cursor and pass it next time to get only new leads:

```ts
const since = (await loadCursor()) ?? '0';   // '0' = everything, 'now' = from now on
for await (const lead of client.iterLeads(since, { onCursor: saveCursor })) {
  await addToCrm(lead);
}
```

## Resources

| Group | Methods |
| --- | --- |
| Account | `me()`, `leadStatuses()` |
| Locations | `locations(city, { country, state })` |
| Searches | `searches.create`, `.list`, `.updates(updatedSince)`, `.get`, `.runs`, `.more`, `.remaining`, `.wait` |
| Leads | `leads.list(filters)`, `.feed(since)`, `.iter(since)`, `.get`, `.setStatus`, `.bulkStatus`, `.delete`, `.bulkDelete`, `.outreachMessage` |
| Exports | `exports.create({ search_id } or { place_ids }, website)` → CSV URL (paid plans) |
| Integrations | `integrations.list`, `.targets(kind)`, `.send(kind, …)`, `.sendStatus(taskId)` |
| Reports | `reports.lookup({ name, city })`, `.create({ place_id })`, `.get`, `.share`, `.pdf` |
| Tools | `tools.websiteCheck(url, { includePagespeed })`, `tools.emails(url)` |
| Webhooks | `webhooks.create({ url, events })`, `.list`, `.get`, `.update`, `.delete`, `.test`, `.deliveries` |

Lead filters: `search_id`, `website` (`any`, `without`, `with`, `social_or_directory`), `status`, `q`, `cms`, `cms_outdated`, `uses_ads`, `has_email`, `sort`, `limit`, `offset`. The full reference, with every field, is the [OpenAPI document](https://api.leadwebia.com/api/v1/docs).

## Website tools

```ts
const site = await client.tools.websiteCheck('joesplumbing.com', { includePagespeed: true });
const contacts = await client.tools.emails('joesplumbing.com');
console.log(site.technologies.cms, site.ssl.days_remaining, contacts.emails);
```

The same checks power LeadWebia's free [website tools](https://leadwebia.com/tools).

## Webhooks

```ts
const hook = await client.webhooks.create({ url: 'https://example.com/leadwebia', events: ['lead.created', 'search.completed'] });
const secret = hook.signing_secret; // shown only once: store it
```

Verify each delivery with the raw body (before parsing JSON). Express example:

```ts
import express from 'express';
import { verifySignature } from 'leadwebia';

const app = express();
app.post('/leadwebia', express.raw({ type: 'application/json' }), (req, res) => {
  if (!verifySignature(req.body, req.get('X-LeadWebia-Signature'), SECRET)) return res.sendStatus(401);
  const event = JSON.parse(req.body.toString('utf8'));
  if (event.type === 'lead.created') addToCrm(event.data);
  res.sendStatus(204);
});
```

Webhooks need a paid plan.

## Errors

Every API error is a `LeadWebiaError` with `code`, `message`, `status`, `requestId` and `docsUrl`, thrown as a subclass:

```ts
import { ConflictError, InsufficientCreditsError, LeadWebiaError, RateLimitError } from 'leadwebia';

try {
  await client.searches.more(searchId, { max_leads: 100 });
} catch (e) {
  if (e instanceof InsufficientCreditsError) console.log('Top up:', e.message);
  else if (e instanceof ConflictError && e.code === 'search_exhausted') console.log('Area used up');
  else if (e instanceof RateLimitError) console.log('Retry in', e.retryAfter, 's');
  else if (e instanceof LeadWebiaError) console.log(e.code, e.message, e.requestId);
  else throw e;
}
```

| Error | Status | Codes |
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

## Options

```ts
new LeadWebia({
  apiKey: 'lw_live_...',                         // default: process.env.LEADWEBIA_API_KEY
  baseUrl: 'https://api.leadwebia.com/api/v1',   // default
  timeoutMs: 90_000,                             // default
  maxRetries: 3,                                 // default
  fetch: customFetch,                            // optional
});
```

## Development

```bash
npm install
npm test     # builds dist/ and runs the unit tests against a local fake API
```

The integration tests in `test/live.test.mjs` run only with `LEADWEBIA_API_KEY` set (or a git-ignored `sdk/.env.test`); `LEADWEBIA_LIVE_SPEND=1..5` also runs one real search.

## License

MIT
