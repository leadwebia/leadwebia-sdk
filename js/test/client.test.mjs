// Unit tests against a local fake API (no network, no credits).
import assert from 'node:assert/strict';
import { createHmac } from 'node:crypto';
import { createServer } from 'node:http';
import { createRequire } from 'node:module';
import { after, before, beforeEach, test } from 'node:test';

import LeadWebiaDefault, {
  APIConnectionError,
  AuthenticationError,
  ConflictError,
  InsufficientCreditsError,
  LeadWebia,
  LeadWebiaError,
  NotFoundError,
  RateLimitError,
  ServerError,
  VERSION,
  ValidationError,
  computeSignature,
  verifySignature,
} from '../dist/esm/index.js';

const KEY = 'lw_live_test_key_not_real';
const calls = [];
const queue = [];
let server;
let base;
let sleeps;
let client;

const err = (status, code, message = 'boom', headers = {}) => [
  status,
  { error: { code, message, status, request_id: 'req_1', docs_url: 'https://leadwebia.com/docs/api#errors' } },
  headers,
];

before(async () => {
  server = createServer((req, res) => {
    let raw = '';
    req.on('data', (c) => (raw += c));
    req.on('end', () => {
      const url = new URL(req.url, 'http://x');
      calls.push({
        method: req.method,
        path: url.pathname,
        query: Object.fromEntries(url.searchParams),
        body: raw ? JSON.parse(raw) : null,
        headers: req.headers,
      });
      const [status, body, headers] = queue.shift() ?? [200, { ok: true, path: url.pathname }, {}];
      const data = body === null ? '' : typeof body === 'string' ? body : JSON.stringify(body);
      res.writeHead(status, { 'Content-Type': 'application/json', ...headers });
      res.end(data);
    });
  });
  await new Promise((r) => server.listen(0, '127.0.0.1', r));
  base = `http://127.0.0.1:${server.address().port}/api/v1`;
});

after(() => server.close());

beforeEach(() => {
  calls.length = 0;
  queue.length = 0;
  sleeps = [];
  client = new LeadWebia({ apiKey: KEY, baseUrl: base + '/', timeoutMs: 5000, sleep: async (ms) => sleeps.push(ms) });
});

const last = () => calls[calls.length - 1];

test('bearer auth, user agent, base path', async () => {
  await client.me();
  assert.equal(last().headers.authorization, `Bearer ${KEY}`);
  assert.equal(last().headers['user-agent'], `leadwebia-node/${VERSION}`);
  assert.equal(last().path, '/api/v1/me');
});

test('api key from env, and missing key', async () => {
  process.env.LEADWEBIA_API_KEY = 'lw_live_from_env';
  try {
    await new LeadWebia({ baseUrl: base }).me();
  } finally {
    delete process.env.LEADWEBIA_API_KEY;
  }
  assert.equal(last().headers.authorization, 'Bearer lw_live_from_env');
  assert.throws(() => new LeadWebia(), /LEADWEBIA_API_KEY/);
});

test('query params and escaped ids', async () => {
  await client.leads.list({ search_id: 7, has_email: true, uses_ads: false, limit: 10 });
  assert.deepEqual(last().query, { limit: '10', offset: '0', search_id: '7', has_email: 'true', uses_ads: 'false' });
  await client.locations('Austin', { state: 'TX' });
  assert.deepEqual(last().query, { city: 'Austin', country: 'US', state: 'TX' });
  await client.leads.get('ChIJ/a b');
  assert.equal(last().path, '/api/v1/leads/ChIJ%2Fa%20b');
});

test('every operation hits its route', async () => {
  const c = client;
  const cases = [
    [() => c.leadStatuses(), 'GET', '/lead-statuses', null],
    [() => c.searches.list({ status: 'running' }), 'GET', '/searches', null],
    [() => c.searches.updates('abc'), 'GET', '/searches', null],
    [() => c.searches.get(5), 'GET', '/searches/5', null],
    [() => c.searches.runs(5), 'GET', '/searches/5/runs', null],
    [() => c.searches.remaining(5), 'GET', '/searches/5/remaining', null],
    [() => c.leads.setStatus('p1', 'Contacted'), 'PATCH', '/leads/p1', { status: 'Contacted' }],
    [() => c.leads.bulkStatus('Won', { search_id: 5 }), 'POST', '/leads/status', { search_id: 5, status: 'Won' }],
    [() => c.leads.delete('p1'), 'DELETE', '/leads/p1', null],
    [() => c.leads.bulkDelete(['p1', 'p2']), 'POST', '/leads/delete', { place_ids: ['p1', 'p2'] }],
    [() => c.leads.outreachMessage('p1', { language: 'en' }), 'POST', '/leads/p1/outreach-message', { language: 'en' }],
    [() => c.exports.create({ search_id: 5, website: 'without' }), 'POST', '/exports', { search_id: 5, website: 'without' }],
    [() => c.integrations.list(), 'GET', '/integrations', null],
    [() => c.integrations.targets('instantly'), 'GET', '/integrations/instantly/targets', null],
    [() => c.integrations.send('instantly', { search_id: 5, campaign_id: 'c1' }), 'POST', '/integrations/instantly/send',
      { search_id: 5, campaign_id: 'c1' }],
    [() => c.integrations.sendStatus('t1'), 'GET', '/integrations/sends/t1', null],
    [() => c.reports.lookup({ name: "Joe's Pizza", city: 'Austin' }), 'POST', '/reports/lookup',
      { country: 'US', name: "Joe's Pizza", city: 'Austin' }],
    [() => c.reports.create({ place_id: 'p1' }), 'POST', '/reports', { refresh: false, place_id: 'p1' }],
    [() => c.reports.share('p1', { format: 'pdf' }), 'POST', '/reports/p1/share', { format: 'pdf', language: 'en' }],
    [() => c.reports.pdf('p1'), 'GET', '/reports/p1/pdf', null],
    [() => c.tools.websiteCheck('example.com'), 'POST', '/tools/website-check', { url: 'example.com', include_pagespeed: false }],
    [() => c.tools.emails('example.com'), 'POST', '/tools/emails', { url: 'example.com' }],
    [() => c.webhooks.list(), 'GET', '/webhooks', null],
    [() => c.webhooks.create({ url: 'https://x.test/h', events: ['lead.created'] }), 'POST', '/webhooks',
      { url: 'https://x.test/h', events: ['lead.created'] }],
    [() => c.webhooks.get('w1'), 'GET', '/webhooks/w1', null],
    [() => c.webhooks.update('w1', { enabled: false }), 'PATCH', '/webhooks/w1', { enabled: false }],
    [() => c.webhooks.test('w1'), 'POST', '/webhooks/w1/test', null],
    [() => c.webhooks.deliveries('w1'), 'GET', '/webhooks/w1/deliveries', null],
  ];
  for (const [call, method, path, body] of cases) {
    await call();
    assert.deepEqual([last().method, last().path, last().body], [method, '/api/v1' + path, body], path);
  }
  await c.reports.get('p1', { full: true });
  assert.deepEqual(last().query, { full: 'true' });
});

test('DELETE 204 resolves to undefined', async () => {
  queue.push([204, null, {}]);
  assert.equal(await client.webhooks.delete('w1'), undefined);
});

test('searches.create sends a generated Idempotency-Key, new per call', async () => {
  await client.searches.create({ niches: ['plumber'], area_ids: ['a1'], max_leads: 50, only_without_website: true });
  await client.searches.create({ niches: ['plumber'], area_ids: ['a1'], max_leads: 50 });
  const [a, b] = calls;
  assert.equal(a.body.max_leads, 50);
  assert.equal(a.body.only_without_website, true);
  assert.equal(b.body.only_without_website, false);
  assert.match(a.headers['idempotency-key'], /^[0-9a-f-]{36}$/);
  assert.notEqual(a.headers['idempotency-key'], b.headers['idempotency-key']);
});

test('Idempotency-Key reused on retries', async () => {
  queue.push(err(503, 'upstream_error'), err(429, 'rate_limited', 'slow down', { 'Retry-After': '2' }));
  await client.searches.more(9, { max_leads: 25 }, { idempotencyKey: 'run-42' });
  assert.equal(calls.length, 3);
  assert.deepEqual(new Set(calls.map((c) => c.headers['idempotency-key'])), new Set(['run-42']));
  assert.equal(last().path, '/api/v1/searches/9/more');
  assert.equal(sleeps[1], 2000);
});

test('Retry-After honoured and capped at 60 s', async () => {
  queue.push(err(429, 'rate_limited', 'x', { 'Retry-After': '7' }), err(429, 'rate_limited', 'x', { 'Retry-After': '999' }));
  assert.equal((await client.me()).ok, true);
  assert.deepEqual(sleeps, [7000, 60000]);
});

test('502 retried up to maxRetries, then ServerError', async () => {
  queue.push(...Array(4).fill(err(502, 'upstream_error')));
  await assert.rejects(client.me(), (e) => e instanceof ServerError && e.code === 'upstream_error');
  assert.equal(calls.length, 4);
});

test('no retry on 500 or 4xx', async () => {
  for (const [status, code] of [[500, 'internal_error'], [402, 'insufficient_credits'], [409, 'search_exhausted']]) {
    calls.length = 0;
    queue.push(err(status, code));
    await assert.rejects(client.me(), LeadWebiaError);
    assert.equal(calls.length, 1, String(status));
  }
  assert.deepEqual(sleeps, []);
});

test('network errors are retried, then APIConnectionError', async () => {
  const c = new LeadWebia({ apiKey: KEY, baseUrl: 'http://127.0.0.1:9', maxRetries: 2, sleep: async (ms) => sleeps.push(ms) });
  await assert.rejects(c.me(), (e) => e instanceof APIConnectionError && e.status === null);
  assert.equal(sleeps.length, 2);
});

test('typed errors from the envelope', async () => {
  const cases = [
    [401, 'invalid_api_key', AuthenticationError],
    [402, 'insufficient_credits', InsufficientCreditsError],
    [404, 'lead_not_found', NotFoundError],
    [409, 'idempotency_conflict', ConflictError],
    [422, 'validation_error', ValidationError],
    [500, 'internal_error', ServerError],
  ];
  for (const [status, code, Cls] of cases) {
    queue.push(err(status, code, `msg ${code}`));
    await assert.rejects(client.me(), (e) => {
      assert.ok(e instanceof Cls && e instanceof LeadWebiaError, code);
      assert.equal(e.name, Cls.name);
      assert.deepEqual([e.code, e.status, e.message, e.requestId], [code, status, `msg ${code}`, 'req_1']);
      assert.match(e.docsUrl, /^https:\/\/leadwebia\.com\/docs\/api/);
      return true;
    });
  }
});

test('RateLimitError exposes retryAfter; non-JSON errors', async () => {
  const c = new LeadWebia({ apiKey: KEY, baseUrl: base, maxRetries: 0 });
  queue.push(err(429, 'email_lookup_limit', 'later', { 'Retry-After': '30' }));
  await assert.rejects(c.tools.emails('example.com'), (e) => e instanceof RateLimitError && e.retryAfter === 30 && e.code === 'email_lookup_limit');
  queue.push([418, '<html>teapot</html>', { 'Content-Type': 'text/html' }]);
  await assert.rejects(c.me(), (e) => e.message === 'HTTP 418' && e.status === 418 && e.code === null);
});

test('timeout is an APIConnectionError', async () => {
  const c = new LeadWebia({ apiKey: KEY, baseUrl: 'http://10.255.255.1', timeoutMs: 50, maxRetries: 0 });
  await assert.rejects(c.me(), (e) => e instanceof APIConnectionError && /timed out|reach/.test(e.message));
});

test('iterLeads follows the cursor', async () => {
  queue.push(
    [200, { data: [{ place_id: 'a' }, { place_id: 'b' }], next_cursor: 'c1', has_more: true }, {}],
    [200, { data: [{ place_id: 'c' }], next_cursor: 'c2', has_more: false }, {}],
  );
  const cursors = [];
  const ids = [];
  for await (const lead of client.iterLeads('0', { search_id: 5, onCursor: (c) => cursors.push(c) })) ids.push(lead.place_id);
  assert.deepEqual(ids, ['a', 'b', 'c']);
  assert.deepEqual(cursors, ['c1', 'c2']);
  assert.deepEqual(calls.map((c) => c.query.since), ['0', 'c1']);
  assert.equal(calls[0].query.search_id, '5');
  assert.equal(calls[0].query.onCursor, undefined);
});

test('searches.wait polls until finished', async () => {
  queue.push([200, { status: 'queued' }, {}], [200, { status: 'running' }, {}], [200, { status: 'delivered', delivered: 3 }, {}]);
  const result = await client.searches.wait(5, { pollIntervalMs: 1000 });
  assert.equal(result.delivered, 3);
  assert.deepEqual(sleeps, [1000, 1000]);
});

test('verifySignature matches the backend HMAC and rejects tampering', () => {
  const secret = 'whsec_test';
  const body = '{"id":"evt_1","type":"lead.created","api_version":"v1","data":{}}';
  const expected = 'sha256=' + createHmac('sha256', secret).update(body).digest('hex');
  assert.equal(computeSignature(body, secret), expected);
  assert.ok(verifySignature(body, expected, secret));
  assert.ok(verifySignature(Buffer.from(body), expected + ' ', secret));
  assert.ok(!verifySignature(body + ' ', expected, secret));
  assert.ok(!verifySignature(body, expected, 'other'));
  assert.ok(!verifySignature(body, undefined, secret));
  assert.ok(!verifySignature(body, expected.slice(7), secret));
});

test('default export and CommonJS build', () => {
  assert.equal(LeadWebiaDefault, LeadWebia);
  const cjs = createRequire(import.meta.url)('../dist/cjs/index.cjs');
  assert.equal(new cjs.LeadWebia({ apiKey: KEY }).baseUrl, 'https://api.leadwebia.com/api/v1');
  assert.equal(typeof cjs.verifySignature, 'function');
  assert.ok(new cjs.RateLimitError('x') instanceof cjs.LeadWebiaError);
});
