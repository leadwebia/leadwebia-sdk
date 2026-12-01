"""LeadWebia API v1 client. Reference: https://api.leadwebia.com/api/v1/openapi.json"""
from __future__ import annotations

import os
import time
import uuid
from typing import Any, Callable, Dict, Iterator, List, Optional, Sequence
from urllib.parse import quote

from ._http import Transport

DEFAULT_BASE_URL = "https://api.leadwebia.com/api/v1"
DEFAULT_TIMEOUT = 90.0  # website checks with PageSpeed can take ~60 s
DEFAULT_MAX_RETRIES = 3
FINISHED_SEARCH_STATUSES = ("delivered", "completed", "failed", "cancelled")

JSON = Dict[str, Any]


def _p(value: Any) -> str:
    return quote(str(value), safe="")


def _drop_none(**fields: Any) -> JSON:
    return {k: v for k, v in fields.items() if v is not None}


class _Resource:
    def __init__(self, client: "LeadWebia") -> None:
        self._client = client

    def _req(self, method: str, path: str, **kwargs: Any) -> Any:
        return self._client._transport.request(method, path, **kwargs)


class Searches(_Resource):
    """Google Maps lead searches. Starting one spends credits (1 per business delivered)."""

    def create(
        self,
        niches: Sequence[str],
        area_ids: Sequence[str],
        max_leads: int,
        *,
        only_without_website: bool = False,
        only_with_email: bool = False,
        include_pagespeed: bool = False,
        language: str = "en",
        idempotency_key: Optional[str] = None,
    ) -> JSON:
        """Start a search: 1–5 niches in 1–20 areas (``area_id`` from :meth:`LeadWebia.locations`).

        Reserves ``max_leads`` credits; unused credits return when it ends.
        An ``Idempotency-Key`` is generated when you don't pass one, and reused
        on automatic retries, so a retry never starts (or charges) twice.
        """
        body = {
            "niches": list(niches),
            "area_ids": list(area_ids),
            "max_leads": max_leads,
            "only_without_website": only_without_website,
            "only_with_email": only_with_email,
            "include_pagespeed": include_pagespeed,
            "language": language,
        }
        return self._req("POST", "/searches", json_body=body,
                         headers={"Idempotency-Key": idempotency_key or str(uuid.uuid4())})

    def list(self, *, limit: int = 25, offset: int = 0, status: Optional[str] = None) -> JSON:
        """``{data, total, offset, next_offset, has_more}``, newest first."""
        return self._req("GET", "/searches", params={"limit": limit, "offset": offset, "status": status})

    def updates(self, updated_since: str = "0") -> JSON:
        """Cursor feed of changed searches: ``{data, next_cursor, has_more}``."""
        return self._req("GET", "/searches", params={"updated_since": updated_since})

    def get(self, search_id: int) -> JSON:
        return self._req("GET", f"/searches/{_p(search_id)}")

    def runs(self, search_id: int) -> JSON:
        return self._req("GET", f"/searches/{_p(search_id)}/runs")

    def more(
        self,
        search_id: int,
        max_leads: int,
        *,
        only_without_website: bool = False,
        include_pagespeed: bool = False,
        language: str = "en",
        idempotency_key: Optional[str] = None,
    ) -> JSON:
        """Load more results of a search in the same area (spends credits like :meth:`create`).
        ``ConflictError`` with code ``search_exhausted`` when the area is used up."""
        body = {
            "max_leads": max_leads,
            "only_without_website": only_without_website,
            "include_pagespeed": include_pagespeed,
            "language": language,
        }
        return self._req("POST", f"/searches/{_p(search_id)}/more", json_body=body,
                         headers={"Idempotency-Key": idempotency_key or str(uuid.uuid4())})

    def remaining(self, search_id: int) -> JSON:
        return self._req("GET", f"/searches/{_p(search_id)}/remaining")

    def wait(self, search_id: int, *, poll_interval: float = 10.0, timeout: float = 1800.0,
             sleep: Callable[[float], None] = time.sleep) -> JSON:
        """Poll :meth:`get` until the search is ``delivered``, ``completed`` or ``failed``."""
        deadline = time.monotonic() + timeout
        while True:
            search = self.get(search_id)
            if search.get("status") in FINISHED_SEARCH_STATUSES:
                return search
            if time.monotonic() >= deadline:
                raise TimeoutError(f"search {search_id} still {search.get('status')} after {timeout:.0f}s")
            sleep(poll_interval)


class Leads(_Resource):
    """Saved leads (businesses) and their CRM status."""

    def list(
        self,
        *,
        search_id: Optional[int] = None,
        website: Optional[str] = None,
        status: Optional[str] = None,
        q: Optional[str] = None,
        cms: Optional[str] = None,
        cms_outdated: Optional[bool] = None,
        uses_ads: Optional[bool] = None,
        has_email: Optional[bool] = None,
        sort: Optional[str] = None,
        limit: int = 25,
        offset: int = 0,
    ) -> JSON:
        """Filtered page: ``{data, total, offset, next_offset, has_more}``.
        ``website``: ``any`` | ``without`` | ``with`` | ``social_or_directory``."""
        return self._req("GET", "/leads", params=_drop_none(
            search_id=search_id, website=website, status=status, q=q, cms=cms,
            cms_outdated=cms_outdated, uses_ads=uses_ads, has_email=has_email,
            sort=sort, limit=limit, offset=offset))

    def feed(self, since: str = "0", *, search_id: Optional[int] = None, q: Optional[str] = None,
             limit: Optional[int] = None) -> JSON:
        """One page of the polling feed: ``{data, next_cursor, has_more}``.
        ``since``: ``"0"`` = everything, ``"now"`` = from now on, or a stored ``next_cursor``."""
        return self._req("GET", "/leads", params=_drop_none(since=since, search_id=search_id, q=q, limit=limit))

    def iter(self, since: str = "0", *, search_id: Optional[int] = None, q: Optional[str] = None,
             on_cursor: Optional[Callable[[str], None]] = None) -> Iterator[JSON]:
        """Every lead after ``since``, oldest first, following ``next_cursor`` until
        ``has_more`` is false. ``on_cursor`` receives each new cursor: store the
        last one and pass it as ``since`` next time to get only new leads."""
        cursor = since
        while True:
            page = self.feed(cursor, search_id=search_id, q=q)
            for lead in page.get("data") or []:
                yield lead
            cursor = page.get("next_cursor") or cursor
            if on_cursor:
                on_cursor(cursor)
            if not page.get("has_more"):
                return

    def get(self, place_id: str) -> JSON:
        return self._req("GET", f"/leads/{_p(place_id)}")

    def set_status(self, place_id: str, status: Optional[str]) -> JSON:
        """CRM status title or id (see :meth:`LeadWebia.lead_statuses`); None clears it."""
        return self._req("PATCH", f"/leads/{_p(place_id)}", json_body={"status": status})

    def bulk_status(self, status: Optional[str], *, place_ids: Optional[Sequence[str]] = None,
                    search_id: Optional[int] = None) -> JSON:
        """Up to 500 ``place_ids``, or every lead of ``search_id``. Returns ``{count}``."""
        body = _drop_none(place_ids=list(place_ids) if place_ids is not None else None, search_id=search_id)
        body["status"] = status
        return self._req("POST", "/leads/status", json_body=body)

    def delete(self, place_id: str) -> JSON:
        return self._req("DELETE", f"/leads/{_p(place_id)}")

    def bulk_delete(self, place_ids: Sequence[str]) -> JSON:
        return self._req("POST", "/leads/delete", json_body={"place_ids": list(place_ids)})

    def outreach_message(self, place_id: str, *, language: Optional[str] = None,
                         sender_name: Optional[str] = None, agency_name: Optional[str] = None) -> JSON:
        """AI-written cold email for this lead (no credits; daily cap)."""
        return self._req("POST", f"/leads/{_p(place_id)}/outreach-message",
                         json_body=_drop_none(language=language, sender_name=sender_name, agency_name=agency_name))


class Exports(_Resource):
    def create(self, *, place_ids: Optional[Sequence[str]] = None, search_id: Optional[int] = None,
               website: str = "any") -> JSON:
        """CSV of up to 5,000 leads: ``{count, url, filename, expires_at}``. Paid plans."""
        body = _drop_none(place_ids=list(place_ids) if place_ids is not None else None, search_id=search_id)
        body["website"] = website
        return self._req("POST", "/exports", json_body=body)


class Integrations(_Resource):
    """Push leads to tools already connected in the app (Instantly, Google Sheets, webhook)."""

    def list(self) -> JSON:
        return self._req("GET", "/integrations")

    def targets(self, kind: str) -> JSON:
        return self._req("GET", f"/integrations/{_p(kind)}/targets")

    def send(self, kind: str, *, place_ids: Optional[Sequence[str]] = None, search_id: Optional[int] = None,
             campaign_id: Optional[str] = None, spreadsheet_id: Optional[str] = None,
             new_spreadsheet_name: Optional[str] = None) -> JSON:
        return self._req("POST", f"/integrations/{_p(kind)}/send", json_body=_drop_none(
            place_ids=list(place_ids) if place_ids is not None else None, search_id=search_id,
            campaign_id=campaign_id, spreadsheet_id=spreadsheet_id, new_spreadsheet_name=new_spreadsheet_name))

    def send_status(self, task_id: str) -> JSON:
        return self._req("GET", f"/integrations/sends/{_p(task_id)}")


class Reports(_Resource):
    """Prospect reports (online presence audit of one business)."""

    def lookup(self, name: str, city: str, *, country: str = "US", keyword: Optional[str] = None) -> JSON:
        """Find a business on Google Maps by name + city (no credits; daily cap)."""
        return self._req("POST", "/reports/lookup",
                         json_body=_drop_none(name=name, city=city, country=country, keyword=keyword))

    def create(self, place_id: str, *, lookup_id: Optional[str] = None, refresh: bool = False) -> JSON:
        """Start a report (20 credits when a new run is needed; an existing report is free)."""
        return self._req("POST", "/reports",
                         json_body=_drop_none(place_id=place_id, lookup_id=lookup_id, refresh=refresh))

    def get(self, place_id: str, *, full: bool = False) -> JSON:
        return self._req("GET", f"/reports/{_p(place_id)}", params={"full": full} if full else None)

    def share(self, place_id: str, *, format: str = "link", language: str = "en") -> JSON:
        return self._req("POST", f"/reports/{_p(place_id)}/share",
                         json_body={"format": format, "language": language})

    def pdf(self, place_id: str) -> JSON:
        return self._req("GET", f"/reports/{_p(place_id)}/pdf")


class Tools(_Resource):
    """Website tools for any URL (no credits)."""

    def website_check(self, url: str, *, include_pagespeed: bool = False) -> JSON:
        """CMS and version, tech stack, ad pixels, SSL certificate and (optionally,
        slower) Google PageSpeed scores and Core Web Vitals."""
        return self._req("POST", "/tools/website-check", json_body={"url": url, "include_pagespeed": include_pagespeed})

    def emails(self, url: str) -> JSON:
        """Emails, phones and social profiles published on the website (20 websites/hour)."""
        return self._req("POST", "/tools/emails", json_body={"url": url})


class Webhooks(_Resource):
    """Event subscriptions (paid plans). Verify deliveries with :func:`leadwebia.verify_signature`."""

    def list(self) -> JSON:
        return self._req("GET", "/webhooks")

    def create(self, url: str, events: Sequence[str], *, description: Optional[str] = None) -> JSON:
        """Events: ``lead.created``, ``search.completed``, ``search.failed``, ``report.ready``,
        ``report.failed``. The answer's ``signing_secret`` is shown only once: store it."""
        return self._req("POST", "/webhooks",
                         json_body=_drop_none(url=url, events=list(events), description=description))

    def get(self, webhook_id: str) -> JSON:
        return self._req("GET", f"/webhooks/{_p(webhook_id)}")

    def update(self, webhook_id: str, *, url: Optional[str] = None, events: Optional[Sequence[str]] = None,
               description: Optional[str] = None, enabled: Optional[bool] = None) -> JSON:
        return self._req("PATCH", f"/webhooks/{_p(webhook_id)}", json_body=_drop_none(
            url=url, events=list(events) if events is not None else None, description=description, enabled=enabled))

    def delete(self, webhook_id: str) -> None:
        self._req("DELETE", f"/webhooks/{_p(webhook_id)}")

    def test(self, webhook_id: str) -> JSON:
        """Send a signed ``ping`` event now; returns the receiver's answer."""
        return self._req("POST", f"/webhooks/{_p(webhook_id)}/test")

    def deliveries(self, webhook_id: str) -> JSON:
        return self._req("GET", f"/webhooks/{_p(webhook_id)}/deliveries")


class LeadWebia:
    """Client for the LeadWebia API v1.

    >>> from leadwebia import LeadWebia
    >>> client = LeadWebia(api_key="lw_live_...")   # or set LEADWEBIA_API_KEY
    >>> client.me()["credits"]  # doctest: +SKIP

    Create a key in the app: https://leadwebia.com/api
    """

    def __init__(
        self,
        api_key: Optional[str] = None,
        *,
        base_url: str = DEFAULT_BASE_URL,
        timeout: float = DEFAULT_TIMEOUT,
        max_retries: int = DEFAULT_MAX_RETRIES,
        user_agent: Optional[str] = None,
        _sleep: Optional[Callable[[float], None]] = None,
    ) -> None:
        key = api_key or os.environ.get("LEADWEBIA_API_KEY")
        if not key:
            raise ValueError("Pass api_key or set LEADWEBIA_API_KEY (create a key at https://leadwebia.com/api)")
        kwargs = {"sleep": _sleep} if _sleep else {}
        self._transport = Transport(key, base_url, timeout, max_retries, user_agent, **kwargs)
        self.searches = Searches(self)
        self.leads = Leads(self)
        self.exports = Exports(self)
        self.integrations = Integrations(self)
        self.reports = Reports(self)
        self.tools = Tools(self)
        self.webhooks = Webhooks(self)

    # Account
    def me(self) -> JSON:
        """Plan, credits and ``paid_features`` of the key's account (also a credential test)."""
        return self._transport.request("GET", "/me")

    def lead_statuses(self) -> List[JSON]:
        """The account's CRM statuses, in order."""
        return self._transport.request("GET", "/lead-statuses")

    # Locations
    def locations(self, city: str, *, country: str = "US", state: Optional[str] = None) -> JSON:
        """Areas matching a city: ``{data: [{area_id, name, state, country, population, points}]}``."""
        return self._transport.request("GET", "/locations", params=_drop_none(city=city, country=country, state=state))

    def iter_leads(self, since: str = "0", **kwargs: Any) -> Iterator[JSON]:
        """Shortcut for :meth:`Leads.iter`."""
        return self.leads.iter(since, **kwargs)
