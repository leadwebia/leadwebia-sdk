"""Exceptions raised by the LeadWebia client.

Every API error carries the fields of the v1 error envelope
(``{"error": {"code", "message", "status", "request_id", "docs_url"}}``).
Branch on ``error.code`` (e.g. ``"insufficient_credits"``) or on the subclass.
"""
from __future__ import annotations

from typing import Any, Dict, Optional, Type


class LeadWebiaError(Exception):
    """Base class. ``status`` is None when the API could not be reached."""

    def __init__(
        self,
        message: str,
        *,
        code: Optional[str] = None,
        status: Optional[int] = None,
        request_id: Optional[str] = None,
        docs_url: Optional[str] = None,
        details: Any = None,
        retry_after: Optional[float] = None,
    ) -> None:
        super().__init__(message)
        self.message = message
        self.code = code
        self.status = status
        self.request_id = request_id
        self.docs_url = docs_url
        self.details = details
        self.retry_after = retry_after

    def __repr__(self) -> str:
        return f"{type(self).__name__}(code={self.code!r}, status={self.status!r}, message={self.message!r})"


class APIConnectionError(LeadWebiaError):
    """Network error or timeout: the request never got an answer."""


class AuthenticationError(LeadWebiaError):
    """401 ``invalid_api_key``: missing, unknown or revoked key."""


class InsufficientCreditsError(LeadWebiaError):
    """402 ``insufficient_credits``: not enough credits for this search or report."""


class PermissionDeniedError(LeadWebiaError):
    """403 ``paid_plan_required`` / ``professional_plan_required``."""


class NotFoundError(LeadWebiaError):
    """404 ``not_found``, ``search_not_found``, ``lead_not_found``, ``report_not_found``."""


class ConflictError(LeadWebiaError):
    """409 ``search_exhausted``, ``idempotency_conflict``, ``report_not_ready``, ``integration_not_connected``…"""


class ValidationError(LeadWebiaError):
    """422 ``validation_error``; ``details`` lists the invalid fields."""


class RateLimitError(LeadWebiaError):
    """429 ``rate_limited`` or another limit; ``retry_after`` is in seconds."""


class ServerError(LeadWebiaError):
    """5xx: ``upstream_error``, ``website_unreadable``, ``internal_error``…"""


_BY_STATUS: Dict[int, Type[LeadWebiaError]] = {
    401: AuthenticationError,
    402: InsufficientCreditsError,
    403: PermissionDeniedError,
    404: NotFoundError,
    409: ConflictError,
    422: ValidationError,
    429: RateLimitError,
}


def error_class(status: int) -> Type[LeadWebiaError]:
    if status in _BY_STATUS:
        return _BY_STATUS[status]
    return ServerError if status >= 500 else LeadWebiaError
