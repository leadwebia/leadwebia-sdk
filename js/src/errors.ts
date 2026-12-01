/** Fields of the v1 error envelope: {"error": {code, message, status, request_id, docs_url}}. */
export interface ErrorInit {
  code?: string | null;
  status?: number | null;
  requestId?: string | null;
  docsUrl?: string | null;
  details?: unknown;
  retryAfter?: number | null;
}

/** Base error. Branch on `code` (e.g. "insufficient_credits") or on the subclass. */
export class LeadWebiaError extends Error {
  readonly code: string | null;
  /** HTTP status, or null when the API could not be reached. */
  readonly status: number | null;
  readonly requestId: string | null;
  readonly docsUrl: string | null;
  readonly details: unknown;
  /** Seconds, from Retry-After (429). */
  readonly retryAfter: number | null;

  constructor(message: string, init: ErrorInit = {}) {
    super(message);
    this.name = new.target.name;
    this.code = init.code ?? null;
    this.status = init.status ?? null;
    this.requestId = init.requestId ?? null;
    this.docsUrl = init.docsUrl ?? null;
    this.details = init.details ?? null;
    this.retryAfter = init.retryAfter ?? null;
  }
}

/** Network error or timeout. */
export class APIConnectionError extends LeadWebiaError {}
/** 401 invalid_api_key. */
export class AuthenticationError extends LeadWebiaError {}
/** 402 insufficient_credits. */
export class InsufficientCreditsError extends LeadWebiaError {}
/** 403 paid_plan_required / professional_plan_required. */
export class PermissionDeniedError extends LeadWebiaError {}
/** 404 not_found, search_not_found, lead_not_found, report_not_found. */
export class NotFoundError extends LeadWebiaError {}
/** 409 search_exhausted, idempotency_conflict, report_not_ready, integration_not_connected… */
export class ConflictError extends LeadWebiaError {}
/** 422 validation_error (`details` lists the invalid fields). */
export class ValidationError extends LeadWebiaError {}
/** 429 rate_limited or another limit (`retryAfter` in seconds). */
export class RateLimitError extends LeadWebiaError {}
/** 5xx upstream_error, website_unreadable, internal_error… */
export class ServerError extends LeadWebiaError {}

const BY_STATUS: Record<number, typeof LeadWebiaError> = {
  401: AuthenticationError,
  402: InsufficientCreditsError,
  403: PermissionDeniedError,
  404: NotFoundError,
  409: ConflictError,
  422: ValidationError,
  429: RateLimitError,
};

export function errorClass(status: number): typeof LeadWebiaError {
  return BY_STATUS[status] ?? (status >= 500 ? ServerError : LeadWebiaError);
}
