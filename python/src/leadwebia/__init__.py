"""LeadWebia — find local businesses and their contacts from Python.

Official client for the LeadWebia API v1: Google Maps lead searches by niche
and city, leads with emails and website audits, CRM status, CSV exports,
prospect reports, website tools and signed webhooks.
Docs: https://leadwebia.com/docs/api
"""
from ._version import __version__
from .client import DEFAULT_BASE_URL, LeadWebia
from .errors import (
    APIConnectionError,
    AuthenticationError,
    ConflictError,
    InsufficientCreditsError,
    LeadWebiaError,
    NotFoundError,
    PermissionDeniedError,
    RateLimitError,
    ServerError,
    ValidationError,
)
from .webhooks import SIGNATURE_HEADER, compute_signature, verify_signature

__all__ = [
    "LeadWebia",
    "DEFAULT_BASE_URL",
    "verify_signature",
    "compute_signature",
    "SIGNATURE_HEADER",
    "LeadWebiaError",
    "APIConnectionError",
    "AuthenticationError",
    "InsufficientCreditsError",
    "PermissionDeniedError",
    "NotFoundError",
    "ConflictError",
    "ValidationError",
    "RateLimitError",
    "ServerError",
    "__version__",
]
