# frozen_string_literal: true

# Optional integration tests against production.
#
# Skipped unless LEADWEBIA_API_KEY is set (in the environment or in the
# git-ignored sdk/.env.test). Read-only calls, plus ONE search of at most
# LEADWEBIA_LIVE_SPEND leads (max 5) when that is set. Never prints the key.

$LOAD_PATH.unshift File.expand_path("../lib", __dir__)
require "minitest/autorun"
require "securerandom"
require "leadwebia"

env_file = File.expand_path("../../.env.test", __dir__)
if File.file?(env_file)
  File.readlines(env_file, chomp: true).each do |line|
    line = line.strip
    next if line.empty? || line.start_with?("#") || !line.include?("=")

    name, value = line.split("=", 2)
    ENV[name.strip] ||= value.strip.delete_prefix('"').delete_suffix('"').delete_prefix("'").delete_suffix("'")
  end
end

class LiveTest < Minitest::Test
  BASE = ENV.fetch("LEADWEBIA_BASE_URL", LeadWebia::Client::DEFAULT_BASE_URL)
  SPEND = [ENV.fetch("LEADWEBIA_LIVE_SPEND", "0").to_i, 5].min

  def setup
    skip "set LEADWEBIA_API_KEY (or sdk/.env.test) to run against production" if ENV["LEADWEBIA_API_KEY"].to_s.empty?
    @client = LeadWebia::Client.new(base_url: BASE)
  end

  def test_me_and_bad_key
    me = @client.me
    assert me.key?("credits")
    refute_empty me["plan"]
    e = assert_raises(LeadWebia::AuthenticationError) do
      LeadWebia::Client.new("lw_live_invalid", base_url: BASE, max_retries: 0).me
    end
    assert_equal "invalid_api_key", e.code
  end

  def test_reads
    areas = @client.locations("Austin", state: "TX")["data"]
    refute_empty areas[0]["area_id"]
    assert @client.searches.list(limit: 1).key?("data")
    assert @client.leads.list(limit: 1).key?("data")
    assert_kind_of Array, @client.lead_statuses
    assert @client.leads.feed("now").key?("next_cursor")
    assert_includes @client.tools.website_check("example.com").to_s, "example.com"
  end

  def test_one_small_search
    skip "set LEADWEBIA_LIVE_SPEND=1..5 to run one real search (spends credits)" unless SPEND.positive?

    area = @client.locations("Austin", state: "TX")["data"][0]["area_id"]
    key = "sdk-ruby-live-#{SecureRandom.uuid}"
    search = @client.searches.create(["plumber"], [area], SPEND, idempotency_key: key)
    again = @client.searches.create(["plumber"], [area], SPEND, idempotency_key: key)
    assert_equal search["search_id"], again["search_id"] # no second charge
    done = @client.searches.wait(search["search_id"], poll_interval: 15, timeout: 900)
    assert_includes %w[delivered completed], done["status"]
    page = @client.leads.list(search_id: search["search_id"], limit: 25)
    assert_operator page["data"].size, :<=, SPEND
    assert_operator done["credits_charged"].to_i, :<=, SPEND
  end
end
