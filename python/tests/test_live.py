"""Optional integration test against production.

Skipped unless LEADWEBIA_API_KEY is set (in the environment or in sdk/.env.test,
which is git-ignored). Read-only calls, plus ONE search of at most
LEADWEBIA_LIVE_SPEND leads (default 0 = no search, max 5) when set.
Never prints the key.
"""
import os
import pathlib
import unittest
import uuid

from leadwebia import AuthenticationError, LeadWebia


def _load_env_file():
    path = pathlib.Path(__file__).resolve().parents[2] / ".env.test"  # sdk/.env.test
    if not path.is_file():
        return
    for line in path.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if line and not line.startswith("#") and "=" in line:
            name, value = line.split("=", 1)
            os.environ.setdefault(name.strip(), value.strip().strip('"').strip("'"))


_load_env_file()
KEY = os.environ.get("LEADWEBIA_API_KEY")
SPEND = min(int(os.environ.get("LEADWEBIA_LIVE_SPEND") or 0), 5)


@unittest.skipUnless(KEY, "set LEADWEBIA_API_KEY (or sdk/.env.test) to run against production")
class LiveTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        base = os.environ.get("LEADWEBIA_BASE_URL") or "https://api.leadwebia.com/api/v1"
        cls.client = LeadWebia(KEY, base_url=base)

    def test_me(self):
        me = self.client.me()
        self.assertIn("credits", me)
        self.assertIn("plan", me)

    def test_bad_key(self):
        with self.assertRaises(AuthenticationError) as ctx:
            LeadWebia("lw_live_invalid", base_url=self.client._transport.base_url, max_retries=0).me()
        self.assertEqual(ctx.exception.code, "invalid_api_key")

    def test_reads(self):
        areas = self.client.locations("Austin", state="TX")["data"]
        self.assertTrue(areas and areas[0]["area_id"])
        self.assertIn("data", self.client.searches.list(limit=1))
        self.assertIn("data", self.client.leads.list(limit=1))
        self.assertIsInstance(self.client.lead_statuses(), list)
        feed = self.client.leads.feed("now")
        self.assertIn("next_cursor", feed)

    def test_website_check(self):
        result = self.client.tools.website_check("example.com")
        self.assertIn("example.com", str(result))

    @unittest.skipUnless(SPEND > 0, "set LEADWEBIA_LIVE_SPEND=1..5 to run one real search (spends credits)")
    def test_one_small_search(self):
        area = self.client.locations("Austin", state="TX")["data"][0]["area_id"]
        key = f"sdk-python-live-{uuid.uuid4()}"
        search = self.client.searches.create(["plumber"], [area], SPEND, idempotency_key=key)
        again = self.client.searches.create(["plumber"], [area], SPEND, idempotency_key=key)
        self.assertEqual(search["search_id"], again["search_id"])  # no second charge
        done = self.client.searches.wait(search["search_id"], poll_interval=15, timeout=900)
        self.assertIn(done["status"], ("delivered", "completed"))
        page = self.client.leads.list(search_id=search["search_id"], limit=25)
        self.assertLessEqual(len(page["data"]), SPEND)
        self.assertLessEqual(done.get("credits_charged") or 0, SPEND)


if __name__ == "__main__":
    unittest.main()
