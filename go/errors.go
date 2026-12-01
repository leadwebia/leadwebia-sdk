package leadwebia

import (
	"errors"
	"fmt"
	"time"
)

// Error kinds; test them with errors.Is(err, leadwebia.ErrNotFound).
var (
	// ErrConnection: network error or timeout, the request never got an answer (Status is 0).
	ErrConnection = errors.New("leadwebia: connection error")
	// ErrAuthentication: 401 invalid_api_key (missing, unknown or revoked key).
	ErrAuthentication = errors.New("leadwebia: authentication error")
	// ErrInsufficientCredits: 402 insufficient_credits.
	ErrInsufficientCredits = errors.New("leadwebia: insufficient credits")
	// ErrPermissionDenied: 403 paid_plan_required / professional_plan_required.
	ErrPermissionDenied = errors.New("leadwebia: permission denied")
	// ErrNotFound: 404 not_found, search_not_found, lead_not_found, report_not_found.
	ErrNotFound = errors.New("leadwebia: not found")
	// ErrConflict: 409 search_exhausted, idempotency_conflict, report_not_ready, integration_not_connected…
	ErrConflict = errors.New("leadwebia: conflict")
	// ErrValidation: 422 validation_error; Details lists the invalid fields.
	ErrValidation = errors.New("leadwebia: validation error")
	// ErrRateLimit: 429 rate_limited or another limit; RetryAfter says when to try again.
	ErrRateLimit = errors.New("leadwebia: rate limited")
	// ErrServer: 5xx upstream_error, website_unreadable, internal_error…
	ErrServer = errors.New("leadwebia: server error")
	// ErrAPI: any other HTTP error status.
	ErrAPI = errors.New("leadwebia: API error")
)

// Error is returned for every failed API call. Fields come from the v1 error
// envelope {"error": {"code", "message", "status", "request_id", "docs_url"}}.
type Error struct {
	// Code is the machine-readable error code, e.g. "insufficient_credits". Branch on it.
	Code string
	// Message is the human-readable explanation.
	Message string
	// Status is the HTTP status, 0 when the API could not be reached.
	Status int
	// RequestID identifies the request for support.
	RequestID string
	// DocsURL links to the documentation of this error.
	DocsURL string
	// Details lists invalid fields on validation errors.
	Details any
	// RetryAfter is the Retry-After header, 0 when absent.
	RetryAfter time.Duration

	kind  error
	cause error
}

func (e *Error) Error() string {
	if e.Status == 0 {
		return "leadwebia: " + e.Message
	}
	if e.Code == "" {
		return fmt.Sprintf("leadwebia: %s", e.Message)
	}
	return fmt.Sprintf("leadwebia: %s (%d %s)", e.Message, e.Status, e.Code)
}

// Is reports whether target is this error's kind (ErrNotFound, ErrRateLimit…).
func (e *Error) Is(target error) bool { return target == e.kind }

// Unwrap returns the underlying network error of an ErrConnection, if any.
func (e *Error) Unwrap() error { return e.cause }

func (e *Error) retryable() bool {
	return e.kind == ErrConnection || e.Status == 429 || e.Status == 502 || e.Status == 503
}

func kindForStatus(status int) error {
	switch status {
	case 401:
		return ErrAuthentication
	case 402:
		return ErrInsufficientCredits
	case 403:
		return ErrPermissionDenied
	case 404:
		return ErrNotFound
	case 409:
		return ErrConflict
	case 422:
		return ErrValidation
	case 429:
		return ErrRateLimit
	}
	if status >= 500 {
		return ErrServer
	}
	return ErrAPI
}
