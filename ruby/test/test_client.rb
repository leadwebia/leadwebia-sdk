# frozen_string_literal: true

# Unit tests against a local fake API (no network, no credits).

$LOAD_PATH.unshift File.expand_path("../lib", __dir__)
require "minitest/autorun"
require "openssl"
require "leadwebia"
require_relative "fake_api"

KEY = "lw_live_test_key_not_real"

class LeadWebiaTestCase < Minitest::Test
  def self.fake
    @@fake ||= FakeAPI.new # rubocop:disable Style/ClassVars
  end

  def setup
    @fake = self.class.fake
    @fake.reset
    @sleeps = []
    @client = client
  end

  def client(**options)
    LeadWebia::Client.new(KEY, base_url: @fake.base, timeout: 5, sleeper: ->(s) { @sleeps << s }, **options)
  end

  def last
    @fake.last
  end
end

class AuthAndBasicsTest < LeadWebiaTestCase
  def test_bearer_and_user_agent
    @client.me
    assert_equal "Bearer #{KEY}", last.headers["authorization"]
    assert_equal "leadwebia-ruby/#{LeadWebia::VERSION}", last.headers["user-agent"]
    assert_equal "/api/v1/me", last.path
  end

  def test_key_from_env
    ENV["LEADWEBIA_API_KEY"] = "lw_live_from_env"
    LeadWebia::Client.new(base_url: @fake.base).me
    assert_equal "Bearer lw_live_from_env", last.headers["authorization"]
  ensure
    ENV.delete("LEADWEBIA_API_KEY")
  end

  def test_missing_key
    assert_raises(ArgumentError) { LeadWebia::Client.new }
    assert_raises(ArgumentError) { LeadWebia::Client.new("") }
  end

  def test_query_params_drop_nil_and_bools
    @client.leads.list(search_id: 7, has_email: true, uses_ads: false, limit: 10)
    assert_equal({ "search_id" => "7", "has_email" => "true", "uses_ads" => "false", "limit" => "10",
                   "offset" => "0" }, last.query)
    @client.locations("Austin", state: "TX")
    assert_equal({ "city" => "Austin", "country" => "US", "state" => "TX" }, last.query)
  end

  def test_path_ids_are_escaped
    @client.leads.get("ChIJ/a b")
    assert_equal "/api/v1/leads/ChIJ%2Fa%20b", last.path
  end

  def test_delete_204
    @fake.push(204, "")
    assert_nil @client.webhooks.delete("wh_1")
    assert_equal "DELETE", last.method
  end
end

class EndpointsTest < LeadWebiaTestCase
  def test_every_operation_hits_its_route
    c = @client
    cases = [
      [-> { c.lead_statuses }, "GET", "/lead-statuses", nil],
      [-> { c.searches.list(status: "running") }, "GET", "/searches", nil],
      [-> { c.searches.updates("abc") }, "GET", "/searches", nil],
      [-> { c.searches.get(5) }, "GET", "/searches/5", nil],
      [-> { c.searches.runs(5) }, "GET", "/searches/5/runs", nil],
      [-> { c.searches.remaining(5) }, "GET", "/searches/5/remaining", nil],
      [-> { c.leads.set_status("p1", "Contacted") }, "PATCH", "/leads/p1", { "status" => "Contacted" }],
      [-> { c.leads.set_status("p1", nil) }, "PATCH", "/leads/p1", { "status" => nil }],
      [-> { c.leads.bulk_status("Won", search_id: 5) }, "POST", "/leads/status", { "search_id" => 5, "status" => "Won" }],
      [-> { c.leads.delete("p1") }, "DELETE", "/leads/p1", nil],
      [-> { c.leads.bulk_delete(%w[p1 p2]) }, "POST", "/leads/delete", { "place_ids" => %w[p1 p2] }],
      [-> { c.leads.outreach_message("p1", language: "en") }, "POST", "/leads/p1/outreach-message",
       { "language" => "en" }],
      [-> { c.exports.create(search_id: 5, website: "without") }, "POST", "/exports",
       { "search_id" => 5, "website" => "without" }],
      [-> { c.integrations.list }, "GET", "/integrations", nil],
      [-> { c.integrations.targets("instantly") }, "GET", "/integrations/instantly/targets", nil],
      [-> { c.integrations.send_leads("instantly", search_id: 5, campaign_id: "c1") }, "POST",
       "/integrations/instantly/send", { "search_id" => 5, "campaign_id" => "c1" }],
      [-> { c.integrations.send_status("t1") }, "GET", "/integrations/sends/t1", nil],
      [-> { c.reports.lookup("Joe's Pizza", "Austin") }, "POST", "/reports/lookup",
       { "name" => "Joe's Pizza", "city" => "Austin", "country" => "US" }],
      [-> { c.reports.create("p1") }, "POST", "/reports", { "place_id" => "p1", "refresh" => false }],
      [-> { c.reports.get("p1", full: true) }, "GET", "/reports/p1", nil],
      [-> { c.reports.share("p1", format: "pdf") }, "POST", "/reports/p1/share",
       { "format" => "pdf", "language" => "en" }],
      [-> { c.reports.pdf("p1") }, "GET", "/reports/p1/pdf", nil],
      [-> { c.tools.website_check("example.com") }, "POST", "/tools/website-check",
       { "url" => "example.com", "include_pagespeed" => false }],
      [-> { c.tools.emails("example.com") }, "POST", "/tools/emails", { "url" => "example.com" }],
      [-> { c.webhooks.list }, "GET", "/webhooks", nil],
      [-> { c.webhooks.create("https://x.test/h", ["lead.created"]) }, "POST", "/webhooks",
       { "url" => "https://x.test/h", "events" => ["lead.created"] }],
      [-> { c.webhooks.get("w1") }, "GET", "/webhooks/w1", nil],
      [-> { c.webhooks.update("w1", enabled: false) }, "PATCH", "/webhooks/w1", { "enabled" => false }],
      [-> { c.webhooks.test("w1") }, "POST", "/webhooks/w1/test", nil],
      [-> { c.webhooks.deliveries("w1") }, "GET", "/webhooks/w1/deliveries", nil]
    ]
    cases.each do |run, method, path, body|
      run.call
      assert_equal [method, "/api/v1#{path}"], [last.method, last.path]
      if body.nil?
        assert_nil last.body, "#{method} #{path}"
      else
        assert_equal body, last.body, "#{method} #{path}"
      end
    end
  end

  def test_report_full_flag
    @client.reports.get("p1", full: true)
    assert_equal({ "full" => "true" }, last.query)
    @client.reports.get("p1")
    assert_equal({}, last.query)
  end
end

class IdempotencyTest < LeadWebiaTestCase
  def test_search_create_sends_generated_key
    @client.searches.create(["plumber"], ["a1"], 50, only_without_website: true)
    @client.searches.create(["plumber"], ["a1"], 50)
    k1, k2 = @fake.calls.map { |c| c.headers["idempotency-key"] }
    assert_equal 36, k1.length
    refute_equal k1, k2
    assert_equal({ "niches" => ["plumber"], "area_ids" => ["a1"], "max_leads" => 50, "only_without_website" => true,
                   "only_with_email" => false, "include_pagespeed" => false, "language" => "en" },
                 @fake.calls[0].body)
  end

  def test_key_reused_on_retry
    @fake.push_error(503, "upstream_error")
    @fake.push_error(429, "rate_limited", "Retry-After" => "2")
    @client.searches.more(9, 25, idempotency_key: "run-42")
    assert_equal 3, @fake.calls.size
    assert_equal ["run-42"], @fake.calls.map { |c| c.headers["idempotency-key"] }.uniq
    assert_equal "/api/v1/searches/9/more", last.path
    assert_equal 2.0, @sleeps[1]
  end
end

class RetriesTest < LeadWebiaTestCase
  def test_retry_after_is_honoured_and_capped
    @fake.push_error(429, "rate_limited", "Retry-After" => "7")
    @fake.push_error(429, "rate_limited", "Retry-After" => "999")
    assert_equal true, @client.me["ok"]
    assert_equal [7.0, 60.0], @sleeps
  end

  def test_502_retried_then_gives_up
    4.times { @fake.push_error(502, "upstream_error") }
    error = assert_raises(LeadWebia::ServerError) { @client.me }
    assert_equal 4, @fake.calls.size
    assert_equal "upstream_error", error.code
  end

  def test_no_retry_on_500_or_4xx
    [[500, "internal_error"], [402, "insufficient_credits"], [409, "search_exhausted"]].each do |status, code|
      @fake.calls.clear
      @fake.push_error(status, code)
      assert_raises(LeadWebia::Error) { @client.me }
      assert_equal 1, @fake.calls.size, status
    end
    assert_empty @sleeps
  end

  def test_network_error_retried
    sleeps = []
    c = LeadWebia::Client.new(KEY, base_url: "http://127.0.0.1:9", timeout: 2, max_retries: 2,
                                   sleeper: ->(s) { sleeps << s })
    error = assert_raises(LeadWebia::APIConnectionError) { c.me }
    assert_nil error.status
    assert_equal 2, sleeps.size
  end
end

class ErrorsTest < LeadWebiaTestCase
  def test_typed_errors_from_envelope
    [
      [401, "invalid_api_key", LeadWebia::AuthenticationError],
      [402, "insufficient_credits", LeadWebia::InsufficientCreditsError],
      [403, "paid_plan_required", LeadWebia::PermissionDeniedError],
      [404, "lead_not_found", LeadWebia::NotFoundError],
      [409, "idempotency_conflict", LeadWebia::ConflictError],
      [422, "validation_error", LeadWebia::ValidationError],
      [500, "internal_error", LeadWebia::ServerError]
    ].each do |status, code, klass|
      @fake.push_error(status, code)
      e = assert_raises(klass) { @client.me }
      assert_equal [code, status, "msg #{code}", "req_1"], [e.code, e.status, e.message, e.request_id]
      assert e.docs_url.start_with?("https://leadwebia.com/docs/api")
    end
  end

  def test_rate_limit_error_after_retries
    @fake.push_error(429, "email_lookup_limit", "Retry-After" => "30")
    e = assert_raises(LeadWebia::RateLimitError) { client(max_retries: 0).tools.emails("example.com") }
    assert_equal ["email_lookup_limit", 30.0], [e.code, e.retry_after]
  end

  def test_non_json_error
    @fake.push(418, "<html>teapot</html>")
    e = assert_raises(LeadWebia::Error) { @client.me }
    assert_equal ["HTTP 418", 418, nil], [e.message, e.status, e.code]
  end
end

class LeadFeedTest < LeadWebiaTestCase
  def test_each_lead_follows_cursor
    @fake.push(200, { data: [{ place_id: "a" }, { place_id: "b" }], next_cursor: "c1", has_more: true })
    @fake.push(200, { data: [{ place_id: "c" }], next_cursor: "c2", has_more: false })
    cursors = []
    ids = @client.each_lead(search_id: 5, on_cursor: ->(c) { cursors << c }).map { |lead| lead["place_id"] }
    assert_equal %w[a b c], ids
    assert_equal %w[c1 c2], cursors
    assert_equal %w[0 c1], @fake.calls.map { |c| c.query["since"] }
    assert_equal "5", @fake.calls[0].query["search_id"]
  end

  def test_empty_feed_keeps_cursor
    @fake.push(200, { data: [], next_cursor: nil, has_more: false })
    cursors = []
    seen = []
    @client.leads.each("saved", on_cursor: ->(c) { cursors << c }) { |lead| seen << lead }
    assert_empty seen
    assert_equal ["saved"], cursors
  end

  def test_wait_polls_until_finished
    @fake.push(200, { status: "queued" })
    @fake.push(200, { status: "running" })
    @fake.push(200, { status: "delivered", delivered: 3 })
    result = @client.searches.wait(5, poll_interval: 1)
    assert_equal 3, result["delivered"]
    assert_equal [1, 1], @sleeps
  end
end

class SignaturesTest < Minitest::Test
  SECRET = "whsec_test"
  BODY = '{"id":"evt_1","type":"lead.created","api_version":"v1","data":{}}'
  # Same vector as the Python, Node, Rust and Go SDKs.
  KNOWN = "sha256=f67844254fe8e35fb0b0ef3bf9734b39e29263ef6d39238a37fd068766f6ef66"

  def test_valid
    header = LeadWebia.compute_signature(BODY, SECRET)
    assert_equal KNOWN, header
    assert_equal "sha256=#{OpenSSL::HMAC.hexdigest("SHA256", SECRET, BODY)}", header
    assert LeadWebia.verify_signature(BODY, header, SECRET)
    assert LeadWebia.verify_signature(BODY.b, "#{header} ", SECRET)
  end

  def test_invalid
    header = LeadWebia.compute_signature(BODY, SECRET)
    refute LeadWebia.verify_signature("#{BODY} ", header, SECRET)
    refute LeadWebia.verify_signature(BODY, header, "other")
    refute LeadWebia.verify_signature(BODY, nil, SECRET)
    refute LeadWebia.verify_signature(BODY, "", SECRET)
    refute LeadWebia.verify_signature(BODY, header.delete_prefix("sha256="), SECRET)
    refute LeadWebia.verify_signature(BODY, header, "")
  end
end
