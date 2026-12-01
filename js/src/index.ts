/**
 * LeadWebia — find local businesses and their contacts from Node.js.
 * Official client for the LeadWebia API v1. Docs: https://leadwebia.com/docs/api
 * Reference: https://api.leadwebia.com/api/v1/openapi.json
 */
import { randomUUID } from 'node:crypto';

import { APIConnectionError, LeadWebiaError, errorClass } from './errors.js';

export * from './errors.js';
export { SIGNATURE_HEADER, computeSignature, verifySignature } from './webhooks.js';

export const VERSION = '0.2.0';
export const DEFAULT_BASE_URL = 'https://api.leadwebia.com/api/v1';
/** Website checks with PageSpeed can take ~60 s. */
export const DEFAULT_TIMEOUT_MS = 90_000;
export const DEFAULT_MAX_RETRIES = 3;
const RETRY_STATUSES = new Set([429, 502, 503]);
const MAX_RETRY_AFTER_S = 60;
const FINISHED = new Set(['delivered', 'completed', 'failed', 'cancelled']);

export type Json = Record<string, any>;

export interface LeadWebiaOptions {
  /** Defaults to process.env.LEADWEBIA_API_KEY. Create one at https://leadwebia.com/api */
  apiKey?: string;
  baseUrl?: string;
  timeoutMs?: number;
  /** Retries on 429 (honouring Retry-After), 502, 503 and network errors. */
  maxRetries?: number;
  fetch?: typeof fetch;
  /** For tests. */
  sleep?: (ms: number) => Promise<void>;
}

export interface Account {
  user_id: string;
  email: string | null;
  plan: string;
  paid_features: boolean;
  credits: number;
  pack_credits: number;
  report_cost: number;
  max_running_searches: number;
  integrations: string[];
  app_url: string;
  plans_url: string;
}

export interface Area {
  area_id: string;
  name: string;
  state: string | null;
  country: string;
  population: number | null;
  points: number;
}

export type SearchStatus = 'queued' | 'running' | 'delivered' | 'completed' | 'failed' | 'cancelled';

export interface Search {
  search_id: number;
  status: SearchStatus;
  niches: string[];
  location: string | null;
  filters: Json;
  requested: number | null;
  delivered: number;
  credits_reserved: number | null;
  credits_charged: number | null;
  progress_pct: number | null;
  phase: string | null;
  area_used_up: boolean;
  error: string | null;
  created_at: string | null;
  updated_at: string | null;
  finished_at: string | null;
  latest_run_id: string | null;
  app_url: string;
}

export interface Page<T> {
  data: T[];
  total: number;
  offset: number;
  next_offset: number | null;
  has_more: boolean;
}

export interface Feed<T> {
  data: T[];
  next_cursor: string;
  has_more: boolean;
}

/** A lead (business). See the OpenAPI document for every field. */
export type Lead = Json & { place_id: string; name?: string };

export type WebsiteFilter = 'any' | 'without' | 'with' | 'social_or_directory';
export type WebhookEvent = 'lead.created' | 'search.completed' | 'search.failed' | 'report.ready' | 'report.failed';

export interface CreateSearchInput {
  niches: string[];
  area_ids: string[];
  max_leads: number;
  only_without_website?: boolean;
  only_with_email?: boolean;
  include_pagespeed?: boolean;
  language?: 'en' | 'es';
}

export interface MoreLeadsInput {
  max_leads: number;
  only_without_website?: boolean;
  include_pagespeed?: boolean;
  language?: 'en' | 'es';
}

export interface LeadFilters {
  search_id?: number;
  website?: WebsiteFilter;
  status?: string;
  q?: string;
  cms?: string;
  cms_outdated?: boolean;
  uses_ads?: boolean;
  has_email?: boolean;
  sort?: 'newest' | 'rating' | 'reviews' | 'name' | 'status';
  limit?: number;
  offset?: number;
}

export interface FeedOptions {
  search_id?: number;
  q?: string;
  limit?: number;
}

export interface IterOptions extends FeedOptions {
  /** Called with each new cursor: store the last one and pass it as `since` next time. */
  onCursor?: (cursor: string) => void;
}

export interface Selection {
  place_ids?: string[];
  search_id?: number;
}

type Query = Record<string, string | number | boolean | null | undefined>;

interface RequestOptions {
  query?: Query;
  body?: unknown;
  headers?: Record<string, string>;
}

const p = (v: string | number) => encodeURIComponent(String(v));
const withKey = (key?: string) => ({ 'Idempotency-Key': key ?? randomUUID() });
const defaultSleep = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

function clean<T extends Json>(obj: T): Partial<T> {
  return Object.fromEntries(Object.entries(obj).filter(([, v]) => v !== undefined && v !== null)) as Partial<T>;
}

export class LeadWebia {
  readonly baseUrl: string;
  readonly timeoutMs: number;
  readonly maxRetries: number;
  private readonly apiKey: string;
  private readonly fetchImpl: typeof fetch;
  private readonly sleep: (ms: number) => Promise<void>;

  constructor(options: LeadWebiaOptions = {}) {
    const env = (globalThis as any).process?.env ?? {};
    const key = options.apiKey ?? env.LEADWEBIA_API_KEY;
    if (!key) throw new Error('Pass apiKey or set LEADWEBIA_API_KEY (create a key at https://leadwebia.com/api)');
    this.apiKey = key;
    this.baseUrl = (options.baseUrl ?? DEFAULT_BASE_URL).replace(/\/+$/, '');
    this.timeoutMs = options.timeoutMs ?? DEFAULT_TIMEOUT_MS;
    this.maxRetries = options.maxRetries ?? DEFAULT_MAX_RETRIES;
    const impl = options.fetch ?? (globalThis as any).fetch;
    if (!impl) throw new Error('No fetch available: use Node 18+ or pass options.fetch');
    this.fetchImpl = impl;
    this.sleep = options.sleep ?? defaultSleep;
  }

  // ── Account & locations ────────────────────────────────────────────────
  /** Plan, credits and paid_features of the key's account (also a credential test). */
  me(): Promise<Account> {
    return this.request('GET', '/me');
  }

  /** The account's CRM statuses, in order. */
  leadStatuses(): Promise<Json[]> {
    return this.request('GET', '/lead-statuses');
  }

  /** Areas (area_id) matching a city. */
  locations(city: string, options: { country?: string; state?: string } = {}): Promise<{ data: Area[] }> {
    return this.request('GET', '/locations', { query: { city, country: options.country ?? 'US', state: options.state } });
  }

  // ── Searches ───────────────────────────────────────────────────────────
  readonly searches = {
    /**
     * Start a search (1–5 niches, 1–20 areas). Reserves `max_leads` credits; unused ones return.
     * An Idempotency-Key is generated when you don't pass one and reused on retries.
     */
    create: (input: CreateSearchInput, options: { idempotencyKey?: string } = {}): Promise<Search> =>
      this.request('POST', '/searches', {
        body: { only_without_website: false, only_with_email: false, include_pagespeed: false, language: 'en', ...input },
        headers: withKey(options.idempotencyKey),
      }),
    list: (options: { limit?: number; offset?: number; status?: SearchStatus } = {}): Promise<Page<Search>> =>
      this.request('GET', '/searches', { query: { limit: 25, offset: 0, ...options } }),
    /** Cursor feed of changed searches. */
    updates: (updatedSince = '0'): Promise<Feed<Search>> =>
      this.request('GET', '/searches', { query: { updated_since: updatedSince } }),
    get: (searchId: number): Promise<Search> => this.request('GET', `/searches/${p(searchId)}`),
    runs: (searchId: number): Promise<Json> => this.request('GET', `/searches/${p(searchId)}/runs`),
    /** More results in the same area (spends credits). ConflictError `search_exhausted` when used up. */
    more: (searchId: number, input: MoreLeadsInput, options: { idempotencyKey?: string } = {}): Promise<Search> =>
      this.request('POST', `/searches/${p(searchId)}/more`, {
        body: { only_without_website: false, include_pagespeed: false, language: 'en', ...input },
        headers: withKey(options.idempotencyKey),
      }),
    remaining: (searchId: number): Promise<Json> => this.request('GET', `/searches/${p(searchId)}/remaining`),
    /** Poll until the search is delivered, completed or failed. */
    wait: async (searchId: number, options: { pollIntervalMs?: number; timeoutMs?: number } = {}): Promise<Search> => {
      const deadline = Date.now() + (options.timeoutMs ?? 30 * 60_000);
      for (;;) {
        const search = await this.searches.get(searchId);
        if (FINISHED.has(search.status)) return search;
        if (Date.now() >= deadline) throw new Error(`search ${searchId} still ${search.status}`);
        await this.sleep(options.pollIntervalMs ?? 10_000);
      }
    },
  };

  // ── Leads ──────────────────────────────────────────────────────────────
  readonly leads = {
    list: (filters: LeadFilters = {}): Promise<Page<Lead>> =>
      this.request('GET', '/leads', { query: { limit: 25, offset: 0, ...filters } }),
    /** One page of the polling feed. since: "0" = everything, "now" = from now on, or a stored cursor. */
    feed: (since = '0', options: FeedOptions = {}): Promise<Feed<Lead>> =>
      this.request('GET', '/leads', { query: { since, ...options } }),
    /** Every lead after `since`, oldest first, following next_cursor while has_more. */
    iter: (since = '0', options: IterOptions = {}): AsyncGenerator<Lead> => this.iterLeads(since, options),
    get: (placeId: string): Promise<Lead> => this.request('GET', `/leads/${p(placeId)}`),
    /** CRM status title or id; null clears it. */
    setStatus: (placeId: string, status: string | null): Promise<Lead> =>
      this.request('PATCH', `/leads/${p(placeId)}`, { body: { status } }),
    /** Up to 500 place_ids, or every lead of search_id. */
    bulkStatus: (status: string | null, selection: Selection): Promise<{ count: number }> =>
      this.request('POST', '/leads/status', { body: { ...clean(selection), status } }),
    delete: (placeId: string): Promise<{ count: number }> => this.request('DELETE', `/leads/${p(placeId)}`),
    bulkDelete: (placeIds: string[]): Promise<{ count: number }> =>
      this.request('POST', '/leads/delete', { body: { place_ids: placeIds } }),
    /** AI-written cold email for this lead (no credits; daily cap). */
    outreachMessage: (placeId: string, input: { language?: string; sender_name?: string; agency_name?: string } = {}): Promise<Json> =>
      this.request('POST', `/leads/${p(placeId)}/outreach-message`, { body: clean(input) }),
  };

  /** Shortcut for leads.iter. */
  async *iterLeads(since = '0', options: IterOptions = {}): AsyncGenerator<Lead> {
    const { onCursor, ...feedOptions } = options;
    let cursor = since;
    for (;;) {
      const page = await this.leads.feed(cursor, feedOptions);
      for (const lead of page.data ?? []) yield lead;
      cursor = page.next_cursor || cursor;
      onCursor?.(cursor);
      if (!page.has_more) return;
    }
  }

  // ── Exports, integrations, reports, tools, webhooks ────────────────────
  readonly exports = {
    /** CSV of up to 5,000 leads: {count, url, filename, expires_at}. Paid plans. */
    create: (selection: Selection & { website?: WebsiteFilter }): Promise<Json> =>
      this.request('POST', '/exports', { body: { website: 'any', ...clean(selection) } }),
  };

  readonly integrations = {
    list: (): Promise<Json> => this.request('GET', '/integrations'),
    targets: (kind: string): Promise<Json> => this.request('GET', `/integrations/${p(kind)}/targets`),
    send: (kind: string, input: Selection & { campaign_id?: string; spreadsheet_id?: string; new_spreadsheet_name?: string }): Promise<Json> =>
      this.request('POST', `/integrations/${p(kind)}/send`, { body: clean(input) }),
    sendStatus: (taskId: string): Promise<Json> => this.request('GET', `/integrations/sends/${p(taskId)}`),
  };

  readonly reports = {
    /** Find a business on Google Maps by name + city (no credits; daily cap). */
    lookup: (input: { name: string; city: string; country?: string; keyword?: string }): Promise<Json> =>
      this.request('POST', '/reports/lookup', { body: { country: 'US', ...clean(input) } }),
    /** Start a report (20 credits when a new run is needed; an existing report is free). */
    create: (input: { place_id: string; lookup_id?: string; refresh?: boolean }): Promise<Json> =>
      this.request('POST', '/reports', { body: { refresh: false, ...clean(input) } }),
    get: (placeId: string, options: { full?: boolean } = {}): Promise<Json> =>
      this.request('GET', `/reports/${p(placeId)}`, { query: options.full ? { full: true } : undefined }),
    share: (placeId: string, input: { format?: 'link' | 'pdf'; language?: 'en' | 'es' } = {}): Promise<Json> =>
      this.request('POST', `/reports/${p(placeId)}/share`, { body: { format: 'link', language: 'en', ...input } }),
    pdf: (placeId: string): Promise<Json> => this.request('GET', `/reports/${p(placeId)}/pdf`),
  };

  readonly tools = {
    /** CMS + version, tech stack, ad pixels, SSL and (optionally, slower) PageSpeed + Core Web Vitals. */
    websiteCheck: (url: string, options: { includePagespeed?: boolean } = {}): Promise<Json> =>
      this.request('POST', '/tools/website-check', { body: { url, include_pagespeed: options.includePagespeed ?? false } }),
    /** Emails, phones and social profiles published on the website (20 websites/hour). */
    emails: (url: string): Promise<Json> => this.request('POST', '/tools/emails', { body: { url } }),
  };

  readonly webhooks = {
    list: (): Promise<Json> => this.request('GET', '/webhooks'),
    /** The answer's signing_secret is shown only once: store it. Paid plans. */
    create: (input: { url: string; events: WebhookEvent[]; description?: string }): Promise<Json> =>
      this.request('POST', '/webhooks', { body: clean(input) }),
    get: (webhookId: string): Promise<Json> => this.request('GET', `/webhooks/${p(webhookId)}`),
    update: (webhookId: string, input: { url?: string; events?: WebhookEvent[]; description?: string; enabled?: boolean }): Promise<Json> =>
      this.request('PATCH', `/webhooks/${p(webhookId)}`, { body: clean(input) }),
    delete: async (webhookId: string): Promise<void> => {
      await this.request('DELETE', `/webhooks/${p(webhookId)}`);
    },
    /** Send a signed `ping` event now. */
    test: (webhookId: string): Promise<Json> => this.request('POST', `/webhooks/${p(webhookId)}/test`),
    deliveries: (webhookId: string): Promise<Json> => this.request('GET', `/webhooks/${p(webhookId)}/deliveries`),
  };

  // ── Transport ──────────────────────────────────────────────────────────
  async request<T = any>(method: string, path: string, options: RequestOptions = {}): Promise<T> {
    let url = this.baseUrl + path;
    if (options.query) {
      const params = new URLSearchParams();
      for (const [k, v] of Object.entries(options.query)) {
        if (v !== undefined && v !== null) params.append(k, String(v));
      }
      const qs = params.toString();
      if (qs) url += '?' + qs;
    }
    const headers: Record<string, string> = {
      Authorization: `Bearer ${this.apiKey}`,
      Accept: 'application/json',
      'User-Agent': `leadwebia-node/${VERSION}`,
      ...options.headers,
    };
    let body: string | undefined;
    if (options.body !== undefined) {
      headers['Content-Type'] = 'application/json';
      body = JSON.stringify(options.body);
    }

    for (let attempt = 0; ; attempt++) {
      try {
        return await this.send<T>(method, url, headers, body);
      } catch (e) {
        const err = e as LeadWebiaError;
        const retryable = err instanceof APIConnectionError || RETRY_STATUSES.has(err.status ?? 0);
        if (!retryable || attempt >= this.maxRetries) throw err;
        await this.sleep(delayMs(attempt, err.retryAfter));
      }
    }
  }

  private async send<T>(method: string, url: string, headers: Record<string, string>, body?: string): Promise<T> {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), this.timeoutMs);
    let response: Response;
    try {
      response = await this.fetchImpl(url, { method, headers, body, signal: controller.signal });
    } catch (e) {
      const reason = controller.signal.aborted ? 'timed out' : (e as Error).message;
      throw new APIConnectionError(`Could not reach LeadWebia: ${reason}`);
    } finally {
      clearTimeout(timer);
    }
    const text = await response.text();
    let payload: any = null;
    try {
      payload = text ? JSON.parse(text) : null;
    } catch {
      payload = null;
    }
    if (response.ok) return payload as T;

    const envelope = payload && typeof payload.error === 'object' ? payload.error : {};
    const retryAfter = Number(response.headers.get('Retry-After'));
    const Cls = errorClass(response.status);
    throw new Cls(envelope.message || `HTTP ${response.status}`, {
      code: envelope.code,
      status: response.status,
      requestId: envelope.request_id ?? response.headers.get('X-Request-Id'),
      docsUrl: envelope.docs_url,
      details: envelope.details,
      retryAfter: Number.isFinite(retryAfter) && response.headers.has('Retry-After') ? retryAfter : null,
    });
  }
}

function delayMs(attempt: number, retryAfter: number | null): number {
  if (retryAfter !== null && retryAfter !== undefined) return Math.min(Math.max(retryAfter, 0), MAX_RETRY_AFTER_S) * 1000;
  return Math.min(500 * 2 ** attempt, 8000) + Math.random() * 250;
}

export default LeadWebia;
