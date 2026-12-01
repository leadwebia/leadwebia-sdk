import { createHmac, timingSafeEqual } from 'node:crypto';

export const SIGNATURE_HEADER = 'X-LeadWebia-Signature';

/** `sha256=<hex HMAC-SHA256 of the raw body>`, as LeadWebia sends it. */
export function computeSignature(rawBody: string | Uint8Array, secret: string): string {
  return 'sha256=' + createHmac('sha256', secret).update(rawBody).digest('hex');
}

/**
 * True when `header` (the X-LeadWebia-Signature value) matches the raw request
 * body signed with the webhook's `signing_secret`. Pass the body exactly as
 * received (Buffer/string), before JSON parsing. Constant-time comparison.
 */
export function verifySignature(
  rawBody: string | Uint8Array,
  header: string | null | undefined,
  secret: string,
): boolean {
  if (!header || !secret) return false;
  const expected = Buffer.from(computeSignature(rawBody, secret), 'utf8');
  const given = Buffer.from(header.trim(), 'utf8');
  return expected.length === given.length && timingSafeEqual(expected, given);
}
