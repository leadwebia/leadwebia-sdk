"""Transport: auth header, JSON, typed errors and retries."""
from __future__ import annotations

import json
import random
import socket
import time
import urllib.error
import urllib.parse
import urllib.request
from typing import Any, Callable, Dict, Mapping, Optional

from ._version import __version__
from .errors import APIConnectionError, LeadWebiaError, error_class

RETRY_STATUSES = (429, 502, 503)
MAX_RETRY_AFTER = 60.0


class Transport:
    def __init__(
        self,
        api_key: str,
        base_url: str,
        timeout: float,
        max_retries: int,
        user_agent: Optional[str] = None,
        sleep: Callable[[float], None] = time.sleep,
    ) -> None:
        self.api_key = api_key
        self.base_url = base_url.rstrip("/")
        self.timeout = timeout
        self.max_retries = max_retries
        self.user_agent = user_agent or f"leadwebia-python/{__version__}"
        self._sleep = sleep

    def request(
        self,
        method: str,
        path: str,
        *,
        params: Optional[Mapping[str, Any]] = None,
        json_body: Any = None,
        headers: Optional[Mapping[str, str]] = None,
    ) -> Any:
        url = self.base_url + path
        query = _query(params)
        if query:
            url += "?" + query
        data = None if json_body is None else json.dumps(json_body).encode("utf-8")
        all_headers = {
            "Authorization": f"Bearer {self.api_key}",
            "Accept": "application/json",
            "User-Agent": self.user_agent,
        }
        if data is not None:
            all_headers["Content-Type"] = "application/json"
        all_headers.update(headers or {})

        attempt = 0
        while True:
            try:
                return self._send(method, url, data, all_headers)
            except LeadWebiaError as e:
                retryable = e.status in RETRY_STATUSES or isinstance(e, APIConnectionError)
                if not retryable or attempt >= self.max_retries:
                    raise
                self._sleep(_delay(attempt, e.retry_after))
                attempt += 1

    def _send(self, method: str, url: str, data: Optional[bytes], headers: Dict[str, str]) -> Any:
        req = urllib.request.Request(url, data=data, method=method, headers=headers)
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as response:
                raw = response.read()
                return json.loads(raw.decode("utf-8")) if raw else None
        except urllib.error.HTTPError as e:
            raise _api_error(e) from None
        except (urllib.error.URLError, socket.timeout, TimeoutError, ConnectionError) as e:
            reason = getattr(e, "reason", e)
            raise APIConnectionError(f"Could not reach LeadWebia: {reason}") from None


def _query(params: Optional[Mapping[str, Any]]) -> str:
    if not params:
        return ""
    pairs = []
    for key, value in params.items():
        if value is None:
            continue
        if isinstance(value, bool):
            value = "true" if value else "false"
        pairs.append((key, str(value)))
    return urllib.parse.urlencode(pairs)


def _delay(attempt: int, retry_after: Optional[float]) -> float:
    if retry_after is not None:
        return min(max(retry_after, 0.0), MAX_RETRY_AFTER)
    return min(0.5 * (2 ** attempt), 8.0) + random.uniform(0, 0.25)


def _retry_after(value: Optional[str]) -> Optional[float]:
    if not value:
        return None
    try:
        return float(value)
    except ValueError:
        return None


def _api_error(e: urllib.error.HTTPError) -> LeadWebiaError:
    body: Dict[str, Any] = {}
    try:
        payload = json.loads(e.read().decode("utf-8"))
        if isinstance(payload, dict) and isinstance(payload.get("error"), dict):
            body = payload["error"]
    except Exception:
        pass
    cls = error_class(e.code)
    return cls(
        body.get("message") or f"HTTP {e.code}",
        code=body.get("code"),
        status=e.code,
        request_id=body.get("request_id") or e.headers.get("X-Request-Id"),
        docs_url=body.get("docs_url"),
        details=body.get("details"),
        retry_after=_retry_after(e.headers.get("Retry-After")),
    )
