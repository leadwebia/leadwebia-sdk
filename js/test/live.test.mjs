// Optional integration test against production. Skipped unless LEADWEBIA_API_KEY is set
// (environment or sdk/.env.test, git-ignored). Read-only, plus ONE search of at most
// LEADWEBIA_LIVE_SPEND leads (0 = none, max 5). Never prints the key.
import assert from 'node:assert/strict';
import { randomUUID } from 'node:crypto';
import { existsSync, readFileSync } from 'node:fs';
import { test } from 'node:test';

import { AuthenticationError, LeadWebia } from '../dist/esm/index.js';

const envFile = new URL('../../.env.test', import.meta.url);
if (existsSync(envFile)) {
  for (const line of readFileSync(envFile, 'utf8').split(/\r?\n/)) {
    const m = line.match(/^\s*([A-Z_]+)\s*=\s*(.*?)\s*$/);
    if (m && !line.trim().startsWith('#') && process.env[m[1]] === undefined) {
      process.env[m[1]] = m[2].replace(/^['"]|['"]$/g, '');
    }
  }
}

const KEY = process.env.LEADWEBIA_API_KEY;
const SPEND = Math.min(Number(process.env.LEADWEBIA_LIVE_SPEND || 0), 5);
const baseUrl = process.env.LEADWEBIA_BASE_URL || 'https://api.leadwebia.com/api/v1';
const skip = KEY ? false : 'set LEADWEBIA_API_KEY (or sdk/.env.test) to run against production';
const client = KEY ? new LeadWebia({ apiKey: KEY, baseUrl }) : null;

test('live: me', { skip }, async () => {
  const me = await client.me();
  assert.equal(typeof me.credits, 'number');
  assert.equal(typeof me.plan, 'string');
});

test('live: invalid key', { skip }, async () => {
  const bad = new LeadWebia({ apiKey: 'lw_live_invalid', baseUrl, maxRetries: 0 });
  await assert.rejects(bad.me(), (e) => e instanceof AuthenticationError && e.code === 'invalid_api_key');
});

test('live: reads', { skip }, async () => {
  const areas = (await client.locations('Austin', { state: 'TX' })).data;
  assert.ok(areas.length && areas[0].area_id);
  assert.ok(Array.isArray((await client.searches.list({ limit: 1 })).data));
  assert.ok(Array.isArray((await client.leads.list({ limit: 1 })).data));
  assert.ok(Array.isArray(await client.leadStatuses()));
  assert.ok('next_cursor' in (await client.leads.feed('now')));
});

test('live: website check', { skip }, async () => {
  const result = await client.tools.websiteCheck('example.com');
  assert.match(JSON.stringify(result), /example\.com/);
});

test('live: one small search', { skip: skip || (SPEND > 0 ? false : 'set LEADWEBIA_LIVE_SPEND=1..5 (spends credits)'), timeout: 960_000 }, async () => {
  const area = (await client.locations('Austin', { state: 'TX' })).data[0].area_id;
  const idempotencyKey = `sdk-node-live-${randomUUID()}`;
  const input = { niches: ['plumber'], area_ids: [area], max_leads: SPEND };
  const search = await client.searches.create(input, { idempotencyKey });
  const again = await client.searches.create(input, { idempotencyKey });
  assert.equal(again.search_id, search.search_id);
  const done = await client.searches.wait(search.search_id, { pollIntervalMs: 15_000, timeoutMs: 900_000 });
  assert.ok(['delivered', 'completed'].includes(done.status));
  assert.ok((done.credits_charged ?? 0) <= SPEND);
});
