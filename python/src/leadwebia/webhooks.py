"""Webhook signature verification."""
from __future__ import annotations

import hashlib
import hmac
from typing import Optional, Union

SIGNATURE_HEADER = "X-LeadWebia-Signature"


def compute_signature(raw_body: Union[bytes, str], secret: str) -> str:
    """``sha256=<hex HMAC-SHA256 of the raw body>``, as LeadWebia sends it."""
    body = raw_body.encode("utf-8") if isinstance(raw_body, str) else raw_body
    return "sha256=" + hmac.new(secret.encode("utf-8"), body, hashlib.sha256).hexdigest()


def verify_signature(raw_body: Union[bytes, str], header: Optional[str], secret: str) -> bool:
    """True when ``header`` (the ``X-LeadWebia-Signature`` value) matches the
    raw request body signed with the webhook's ``signing_secret``.

    Pass the body exactly as received (bytes), before any JSON parsing.
    The comparison is constant-time.
    """
    if not header or not secret:
        return False
    expected = compute_signature(raw_body, secret)
    return hmac.compare_digest(expected.encode("utf-8"), header.strip().encode("utf-8"))
