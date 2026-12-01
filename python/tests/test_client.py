"""Unit tests against a local fake API (no network, no credits)."""
import io
import json
import threading
import unittest
from contextlib import redirect_stdout
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import parse_qs, urlparse

import leadwebia
from leadwebia import (
    APIConnectionError,
    AuthenticationError,
    ConflictError,
    InsufficientCreditsError,
    LeadWebia,
    LeadWebiaError,
    NotFoundError,
    RateLimitError,
    ServerError,
    ValidationError,
    compute_signature,
    verify_signature,
)
from leadwebia.__main__ import main

KEY = "lw_live_test_key_not_real"


class Fake:
    """Records requests; answers from a queue of (status, body, headers), else 200 echo."""
    calls = []
    queue = []


class Handler(BaseHTTPRequestHandler):
    def _handle(self):
        length = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(length) if length else b""
        url = urlparse(self.path)
        Fake.calls.append({
            "method": self.command,
            "path": url.path,
            "query": {k: v[0] for k, v in parse_qs(url.query).items()},
            "body": json.loads(raw) if raw else None,
            "headers": dict(self.headers),
        })
        if Fake.queue:
            status, body, headers = Fake.queue.pop(0)
        else:
            status, body, headers = 200, {"ok": True, "path": url.path}, {}
        data = b"" if body is None else (body if isinstance(body, bytes) else json.dumps(body).encode())
        self.send_response(status)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(data)))
        for k, v in headers.items():
            self.send_header(k, v)
        self.end_headers()
        self.wfile.write(data)

    do_GET = do_POST = do_PATCH = do_DELETE = _handle

    def log_message(self, *args):
        pass


def err(status, code, message="boom", headers=None):
    return (status, {"error": {"code": code, "message": message, "status": status,
                               "request_id": "req_1", "docs_url": "https://leadwebia.com/docs/api#errors"}},
            headers or {})


class Base(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=cls.server.serve_forever, daemon=True).start()
        cls.base = f"http://127.0.0.1:{cls.server.server_address[1]}/api/v1"

    @classmethod
    def tearDownClass(cls):
        cls.server.shutdown()

    def setUp(self):
        Fake.calls.clear()
        Fake.queue.clear()
        self.sleeps = []
        self.client = LeadWebia(KEY, base_url=self.base + "/", timeout=5, _sleep=self.sleeps.append)

    @property
    def last(self):
        return Fake.calls[-1]


class AuthAndBasics(Base):
    def test_bearer_and_user_agent(self):
        self.client.me()
        self.assertEqual(self.last["headers"]["Authorization"], f"Bearer {KEY}")
        self.assertEqual(self.last["headers"]["User-Agent"], f"leadwebia-python/{leadwebia.__version__}")
        self.assertEqual(self.last["path"], "/api/v1/me")

    def test_key_from_env(self):
        import os
        os.environ["LEADWEBIA_API_KEY"] = "lw_live_from_env"
        try:
            LeadWebia(base_url=self.base).me()
        finally:
            del os.environ["LEADWEBIA_API_KEY"]
        self.assertEqual(self.last["headers"]["Authorization"], "Bearer lw_live_from_env")

    def test_missing_key(self):
        with self.assertRaises(ValueError):
            LeadWebia()

    def test_query_params_drop_none_and_bools(self):
        self.client.leads.list(search_id=7, has_email=True, uses_ads=False, limit=10)
        self.assertEqual(self.last["query"], {"search_id": "7", "has_email": "true", "uses_ads": "false",
                                              "limit": "10", "offset": "0"})
        self.client.locations("Austin", state="TX")
        self.assertEqual(self.last["query"], {"city": "Austin", "country": "US", "state": "TX"})

    def test_path_ids_are_escaped(self):
        self.client.leads.get("ChIJ/a b")
        self.assertEqual(self.last["path"], "/api/v1/leads/ChIJ%2Fa%20b")

    def test_delete_204(self):
        Fake.queue.append((204, None, {}))
        self.assertIsNone(self.client.webhooks.delete("wh_1"))
        self.assertEqual(self.last["method"], "DELETE")


class Endpoints(Base):
    def test_every_operation_hits_its_route(self):
        c = self.client
        cases = [
            (lambda: c.lead_statuses(), "GET", "/lead-statuses", None),
            (lambda: c.searches.list(status="running"), "GET", "/searches", None),
            (lambda: c.searches.updates("abc"), "GET", "/searches", None),
            (lambda: c.searches.get(5), "GET", "/searches/5", None),
            (lambda: c.searches.runs(5), "GET", "/searches/5/runs", None),
            (lambda: c.searches.remaining(5), "GET", "/searches/5/remaining", None),
            (lambda: c.leads.set_status("p1", "Contacted"), "PATCH", "/leads/p1", {"status": "Contacted"}),
            (lambda: c.leads.bulk_status("Won", search_id=5), "POST", "/leads/status", {"search_id": 5, "status": "Won"}),
            (lambda: c.leads.delete("p1"), "DELETE", "/leads/p1", None),
            (lambda: c.leads.bulk_delete(["p1", "p2"]), "POST", "/leads/delete", {"place_ids": ["p1", "p2"]}),
            (lambda: c.leads.outreach_message("p1", language="en"), "POST", "/leads/p1/outreach-message", {"language": "en"}),
            (lambda: c.exports.create(search_id=5, website="without"), "POST", "/exports", {"search_id": 5, "website": "without"}),
            (lambda: c.integrations.list(), "GET", "/integrations", None),
            (lambda: c.integrations.targets("instantly"), "GET", "/integrations/instantly/targets", None),
            (lambda: c.integrations.send("instantly", search_id=5, campaign_id="c1"), "POST",
             "/integrations/instantly/send", {"search_id": 5, "campaign_id": "c1"}),
            (lambda: c.integrations.send_status("t1"), "GET", "/integrations/sends/t1", None),
            (lambda: c.reports.lookup("Joe's Pizza", "Austin"), "POST", "/reports/lookup",
             {"name": "Joe's Pizza", "city": "Austin", "country": "US"}),
            (lambda: c.reports.create("p1"), "POST", "/reports", {"place_id": "p1", "refresh": False}),
            (lambda: c.reports.get("p1", full=True), "GET", "/reports/p1", None),
            (lambda: c.reports.share("p1", format="pdf"), "POST", "/reports/p1/share", {"format": "pdf", "language": "en"}),
            (lambda: c.reports.pdf("p1"), "GET", "/reports/p1/pdf", None),
            (lambda: c.tools.website_check("example.com"), "POST", "/tools/website-check",
             {"url": "example.com", "include_pagespeed": False}),
            (lambda: c.tools.emails("example.com"), "POST", "/tools/emails", {"url": "example.com"}),
            (lambda: c.webhooks.list(), "GET", "/webhooks", None),
            (lambda: c.webhooks.create("https://x.test/h", ["lead.created"]), "POST", "/webhooks",
             {"url": "https://x.test/h", "events": ["lead.created"]}),
            (lambda: c.webhooks.get("w1"), "GET", "/webhooks/w1", None),
            (lambda: c.webhooks.update("w1", enabled=False), "PATCH", "/webhooks/w1", {"enabled": False}),
            (lambda: c.webhooks.test("w1"), "POST", "/webhooks/w1/test", None),
            (lambda: c.webhooks.deliveries("w1"), "GET", "/webhooks/w1/deliveries", None),
        ]
        for call, method, path, body in cases:
            with self.subTest(path=path, method=method):
                call()
                self.assertEqual((self.last["method"], self.last["path"]), (method, "/api/v1" + path))
                self.assertEqual(self.last["body"], body)

    def test_report_full_flag(self):
        self.client.reports.get("p1", full=True)
        self.assertEqual(self.last["query"], {"full": "true"})
        self.client.reports.get("p1")
        self.assertEqual(self.last["query"], {})


class Idempotency(Base):
    def test_search_create_sends_generated_key(self):
        self.client.searches.create(["plumber"], ["a1"], 50, only_without_website=True)
        call = self.last
        self.assertEqual(call["body"]["niches"], ["plumber"])
        self.assertEqual(call["body"]["max_leads"], 50)
        self.assertTrue(call["body"]["only_without_website"])
        self.assertEqual(len(call["headers"]["Idempotency-Key"]), 36)

    def test_each_logical_call_gets_a_new_key(self):
        self.client.searches.create(["a"], ["x"], 1)
        self.client.searches.create(["a"], ["x"], 1)
        self.assertNotEqual(Fake.calls[0]["headers"]["Idempotency-Key"], Fake.calls[1]["headers"]["Idempotency-Key"])

    def test_key_reused_on_retry(self):
        Fake.queue.extend([err(503, "upstream_error"), err(429, "rate_limited", headers={"Retry-After": "2"})])
        self.client.searches.more(9, 25, idempotency_key="run-42")
        self.assertEqual(len(Fake.calls), 3)
        self.assertEqual({c["headers"]["Idempotency-Key"] for c in Fake.calls}, {"run-42"})
        self.assertEqual(self.last["path"], "/api/v1/searches/9/more")
        self.assertEqual(self.sleeps[1], 2.0)


class Retries(Base):
    def test_retry_after_is_honoured_and_capped(self):
        Fake.queue.extend([err(429, "rate_limited", headers={"Retry-After": "7"}),
                           err(429, "rate_limited", headers={"Retry-After": "999"})])
        self.assertEqual(self.client.me()["ok"], True)
        self.assertEqual(self.sleeps, [7.0, 60.0])

    def test_502_retried_then_gives_up(self):
        Fake.queue.extend([err(502, "upstream_error")] * 4)
        with self.assertRaises(ServerError) as ctx:
            self.client.me()
        self.assertEqual(len(Fake.calls), 4)  # 1 + max_retries (3)
        self.assertEqual(ctx.exception.code, "upstream_error")

    def test_no_retry_on_500_or_4xx(self):
        for status, code in [(500, "internal_error"), (402, "insufficient_credits"), (409, "search_exhausted")]:
            Fake.calls.clear()
            Fake.queue.append(err(status, code))
            with self.assertRaises(LeadWebiaError):
                self.client.me()
            self.assertEqual(len(Fake.calls), 1, status)
        self.assertEqual(self.sleeps, [])

    def test_network_error_retried(self):
        client = LeadWebia(KEY, base_url="http://127.0.0.1:9", timeout=1, max_retries=2, _sleep=self.sleeps.append)
        with self.assertRaises(APIConnectionError) as ctx:
            client.me()
        self.assertIsNone(ctx.exception.status)
        self.assertEqual(len(self.sleeps), 2)


class Errors(Base):
    def test_typed_errors_from_envelope(self):
        cases = [
            (401, "invalid_api_key", AuthenticationError),
            (402, "insufficient_credits", InsufficientCreditsError),
            (404, "lead_not_found", NotFoundError),
            (409, "idempotency_conflict", ConflictError),
            (422, "validation_error", ValidationError),
            (500, "internal_error", ServerError),
        ]
        for status, code, cls in cases:
            with self.subTest(code=code):
                Fake.queue.append(err(status, code, message=f"msg {code}"))
                with self.assertRaises(cls) as ctx:
                    self.client.me()
                e = ctx.exception
                self.assertEqual((e.code, e.status, str(e), e.request_id), (code, status, f"msg {code}", "req_1"))
                self.assertTrue(e.docs_url.startswith("https://leadwebia.com/docs/api"))

    def test_rate_limit_error_after_retries(self):
        client = LeadWebia(KEY, base_url=self.base, max_retries=0)
        Fake.queue.append(err(429, "email_lookup_limit", headers={"Retry-After": "30"}))
        with self.assertRaises(RateLimitError) as ctx:
            client.tools.emails("example.com")
        self.assertEqual((ctx.exception.code, ctx.exception.retry_after), ("email_lookup_limit", 30.0))

    def test_non_json_error(self):
        Fake.queue.append((418, b"<html>teapot</html>", {}))
        with self.assertRaises(LeadWebiaError) as ctx:
            self.client.me()
        self.assertEqual((str(ctx.exception), ctx.exception.status, ctx.exception.code), ("HTTP 418", 418, None))


class LeadFeed(Base):
    def test_iter_leads_follows_cursor(self):
        Fake.queue.extend([
            (200, {"data": [{"place_id": "a"}, {"place_id": "b"}], "next_cursor": "c1", "has_more": True}, {}),
            (200, {"data": [{"place_id": "c"}], "next_cursor": "c2", "has_more": False}, {}),
        ])
        cursors = []
        ids = [lead["place_id"] for lead in self.client.iter_leads(search_id=5, on_cursor=cursors.append)]
        self.assertEqual(ids, ["a", "b", "c"])
        self.assertEqual(cursors, ["c1", "c2"])
        self.assertEqual([c["query"]["since"] for c in Fake.calls], ["0", "c1"])
        self.assertEqual(Fake.calls[0]["query"]["search_id"], "5")

    def test_empty_feed_keeps_cursor(self):
        Fake.queue.append((200, {"data": [], "next_cursor": None, "has_more": False}, {}))
        cursors = []
        self.assertEqual(list(self.client.leads.iter("saved", on_cursor=cursors.append)), [])
        self.assertEqual(cursors, ["saved"])

    def test_wait_polls_until_finished(self):
        Fake.queue.extend([(200, {"status": "queued"}, {}), (200, {"status": "running"}, {}),
                           (200, {"status": "delivered", "delivered": 3}, {})])
        sleeps = []
        result = self.client.searches.wait(5, poll_interval=1, sleep=sleeps.append)
        self.assertEqual(result["delivered"], 3)
        self.assertEqual(sleeps, [1, 1])


class Signatures(unittest.TestCase):
    secret = "whsec_test"
    body = b'{"id":"evt_1","type":"lead.created","api_version":"v1","data":{}}'

    def test_valid(self):
        header = compute_signature(self.body, self.secret)
        self.assertTrue(header.startswith("sha256=") and len(header) == 71)
        self.assertTrue(verify_signature(self.body, header, self.secret))
        self.assertTrue(verify_signature(self.body.decode(), header + " ", self.secret))

    def test_known_vector(self):
        # Same as backend/src/services/integrations/webhook.py sign(): hex HMAC-SHA256 of the raw body.
        import hashlib
        import hmac
        expected = "sha256=" + hmac.new(b"whsec_test", self.body, hashlib.sha256).hexdigest()
        self.assertEqual(compute_signature(self.body, self.secret), expected)

    def test_invalid(self):
        header = compute_signature(self.body, self.secret)
        self.assertFalse(verify_signature(self.body + b" ", header, self.secret))
        self.assertFalse(verify_signature(self.body, header, "other"))
        self.assertFalse(verify_signature(self.body, None, self.secret))
        self.assertFalse(verify_signature(self.body, "", self.secret))
        self.assertFalse(verify_signature(self.body, header.replace("sha256=", ""), self.secret))


class Cli(Base):
    def test_cli_prints_json(self):
        out = io.StringIO()
        with redirect_stdout(out):
            code = main(["website-check", "example.com", "--pagespeed"], client=self.client)
        self.assertEqual(code, 0)
        self.assertEqual(json.loads(out.getvalue())["path"], "/api/v1/tools/website-check")
        self.assertTrue(self.last["body"]["include_pagespeed"])


if __name__ == "__main__":
    unittest.main()
