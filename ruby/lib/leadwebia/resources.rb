# frozen_string_literal: true

require "securerandom"
require "uri"

module LeadWebia
  # Base of the resource groups (one per OpenAPI tag).
  class Resource
    # @param client [Client]
    def initialize(client)
      @client = client
    end

    private

    def req(method, path, **kwargs)
      @client.request(method, path, **kwargs)
    end

    def seg(value)
      URI.encode_www_form_component(value.to_s).gsub("+", "%20")
    end

    def compact(hash)
      hash.reject { |_, v| v.nil? }
    end
  end

  # Google Maps lead searches. Starting one spends credits (1 per business delivered).
  class Searches < Resource
    # Statuses after which a search no longer changes.
    FINISHED_STATUSES = %w[delivered completed failed cancelled].freeze

    # Starts a search: 1–5 niches in 1–20 areas (+area_id+ from {Client#locations}).
    #
    # Reserves +max_leads+ credits; unused credits return when it ends. An
    # +Idempotency-Key+ is generated when you don't pass one and reused on
    # automatic retries, so a retry never starts (or charges) twice.
    #
    # @example
    #   area = client.locations("Austin", state: "TX")["data"][0]
    #   client.searches.create(["plumber"], [area["area_id"]], 50, only_without_website: true)
    # @return [Hash] the search
    def create(niches, area_ids, max_leads, only_without_website: false, only_with_email: false,
               include_pagespeed: false, language: "en", idempotency_key: nil)
      body = {
        niches: Array(niches), area_ids: Array(area_ids), max_leads: max_leads,
        only_without_website: only_without_website, only_with_email: only_with_email,
        include_pagespeed: include_pagespeed, language: language
      }
      req(:post, "/searches", body: body, headers: { "Idempotency-Key" => idempotency_key || SecureRandom.uuid })
    end

    # Searches, newest first: +{"data", "total", "offset", "next_offset", "has_more"}+.
    # @param status [String, nil] queued, running, delivered, completed or failed
    # @return [Hash]
    def list(limit: 25, offset: 0, status: nil)
      req(:get, "/searches", params: { limit: limit, offset: offset, status: status })
    end

    # Cursor feed of changed searches: +{"data", "next_cursor", "has_more"}+.
    # @return [Hash]
    def updates(updated_since = "0")
      req(:get, "/searches", params: { updated_since: updated_since })
    end

    # @return [Hash] one search
    def get(search_id)
      req(:get, "/searches/#{seg(search_id)}")
    end

    # @return [Hash] the runs of a search
    def runs(search_id)
      req(:get, "/searches/#{seg(search_id)}/runs")
    end

    # Loads more results of a search in the same area (spends credits like {#create}).
    # Raises {ConflictError} with code +search_exhausted+ when the area is used up.
    # @return [Hash] the search
    def more(search_id, max_leads, only_without_website: false, include_pagespeed: false, language: "en",
             idempotency_key: nil)
      body = { max_leads: max_leads, only_without_website: only_without_website,
               include_pagespeed: include_pagespeed, language: language }
      req(:post, "/searches/#{seg(search_id)}/more", body: body,
                                                    headers: { "Idempotency-Key" => idempotency_key || SecureRandom.uuid })
    end

    # @return [Hash] estimate of how many more businesses the area still has
    def remaining(search_id)
      req(:get, "/searches/#{seg(search_id)}/remaining")
    end

    # Polls {#get} until the search is +delivered+, +completed+, +failed+ or +cancelled+.
    # @raise [LeadWebia::TimeoutError] when it is still running after +timeout+ seconds
    # @return [Hash] the finished search
    def wait(search_id, poll_interval: 10, timeout: 1800)
      deadline = Process.clock_gettime(Process::CLOCK_MONOTONIC) + timeout
      loop do
        search = get(search_id)
        return search if FINISHED_STATUSES.include?(search["status"])
        if Process.clock_gettime(Process::CLOCK_MONOTONIC) >= deadline
          raise LeadWebia::TimeoutError, "search #{search_id} still #{search["status"]} after #{timeout}s"
        end

        @client.pause(poll_interval)
      end
    end
  end

  # Saved leads (businesses) and their CRM status.
  class Leads < Resource
    # Filtered page: +{"data", "total", "offset", "next_offset", "has_more"}+.
    # @param website [String, nil] +any+, +without+, +with+ or +social_or_directory+
    # @param sort [String, nil] +newest+, +rating+, +reviews+, +name+ or +status+
    # @return [Hash]
    def list(search_id: nil, website: nil, status: nil, q: nil, cms: nil, cms_outdated: nil, uses_ads: nil,
             has_email: nil, sort: nil, limit: 25, offset: 0)
      req(:get, "/leads", params: {
            search_id: search_id, website: website, status: status, q: q, cms: cms, cms_outdated: cms_outdated,
            uses_ads: uses_ads, has_email: has_email, sort: sort, limit: limit, offset: offset
          })
    end

    # One page of the polling feed: +{"data", "next_cursor", "has_more"}+.
    # @param since [String] +"0"+ = everything, +"now"+ = from now on, or a stored +next_cursor+
    # @return [Hash]
    def feed(since = "0", search_id: nil, q: nil, limit: nil)
      req(:get, "/leads", params: { since: since, search_id: search_id, q: q, limit: limit })
    end

    # Every lead after +since+, oldest first, following +next_cursor+ until
    # +has_more+ is false. +on_cursor+ receives each new cursor: store the last
    # one and pass it as +since+ next time to get only new leads.
    #
    # @example
    #   client.leads.each(cursor, on_cursor: ->(c) { save_cursor(c) }) { |lead| add_to_crm(lead) }
    # @yieldparam lead [Hash]
    # @return [Enumerator, nil] an Enumerator when no block is given
    def each(since = "0", search_id: nil, q: nil, on_cursor: nil)
      return enum_for(:each, since, search_id: search_id, q: q, on_cursor: on_cursor) unless block_given?

      cursor = since
      loop do
        page = feed(cursor, search_id: search_id, q: q)
        (page["data"] || []).each { |lead| yield lead }
        cursor = page["next_cursor"] || cursor
        on_cursor&.call(cursor)
        break unless page["has_more"]
      end
      nil
    end
    alias iter each

    # @return [Hash] the full lead
    def get(place_id)
      req(:get, "/leads/#{seg(place_id)}")
    end

    # Sets the CRM status (title or id, see {Client#lead_statuses}); nil clears it.
    # @return [Hash] the lead
    def set_status(place_id, status)
      req(:patch, "/leads/#{seg(place_id)}", body: { status: status })
    end

    # Up to 500 +place_ids+, or every lead of +search_id+. Returns +{"updated"}+.
    # @return [Hash]
    def bulk_status(status, place_ids: nil, search_id: nil)
      body = compact(place_ids: place_ids, search_id: search_id).merge(status: status)
      req(:post, "/leads/status", body: body)
    end

    # @return [Hash] +{"deleted"}+
    def delete(place_id)
      req(:delete, "/leads/#{seg(place_id)}")
    end

    # @return [Hash] +{"deleted"}+
    def bulk_delete(place_ids)
      req(:post, "/leads/delete", body: { place_ids: Array(place_ids) })
    end

    # AI-written cold email for this lead (no credits; daily cap).
    # @return [Hash] +{"subject", "message", "language", "issues_mentioned"}+
    def outreach_message(place_id, language: nil, sender_name: nil, agency_name: nil)
      req(:post, "/leads/#{seg(place_id)}/outreach-message",
          body: compact(language: language, sender_name: sender_name, agency_name: agency_name))
    end
  end

  # CSV exports (paid plans).
  class Exports < Resource
    # CSV of up to 5,000 leads: +{"count", "url", "filename", "expires_at"}+.
    # @return [Hash]
    def create(place_ids: nil, search_id: nil, website: "any")
      req(:post, "/exports", body: compact(place_ids: place_ids, search_id: search_id).merge(website: website))
    end
  end

  # Push leads to tools already connected in the app (Instantly, Google Sheets, webhook).
  class Integrations < Resource
    # @return [Hash] +{"data" => [kinds]}+
    def list
      req(:get, "/integrations")
    end

    # @return [Hash] campaigns or spreadsheets of an integration
    def targets(kind)
      req(:get, "/integrations/#{seg(kind)}/targets")
    end

    # Sends leads; poll {#send_status} with the +task_id+.
    # @return [Hash]
    def send_leads(kind, place_ids: nil, search_id: nil, campaign_id: nil, spreadsheet_id: nil,
                   new_spreadsheet_name: nil)
      req(:post, "/integrations/#{seg(kind)}/send", body: compact(
        place_ids: place_ids, search_id: search_id, campaign_id: campaign_id,
        spreadsheet_id: spreadsheet_id, new_spreadsheet_name: new_spreadsheet_name
      ))
    end

    # @return [Hash] state of a send
    def send_status(task_id)
      req(:get, "/integrations/sends/#{seg(task_id)}")
    end
  end

  # Prospect reports (online presence audit of one business).
  class Reports < Resource
    # Finds a business on Google Maps by name + city (no credits; daily cap).
    # @return [Hash] +{"lookup_id", "candidates"}+
    def lookup(name, city, country: "US", keyword: nil)
      req(:post, "/reports/lookup", body: compact(name: name, city: city, country: country, keyword: keyword))
    end

    # Starts a report (20 credits when a new run is needed; an existing report is free).
    # @return [Hash] the report
    def create(place_id, lookup_id: nil, refresh: false)
      req(:post, "/reports", body: compact(place_id: place_id, lookup_id: lookup_id, refresh: refresh))
    end

    # @param full [Boolean] include the complete data
    # @return [Hash] the report
    def get(place_id, full: false)
      req(:get, "/reports/#{seg(place_id)}", params: full ? { full: true } : nil)
    end

    # White-label link (+format: "link"+) or PDF (+"pdf"+).
    # @return [Hash] +{"format", "status", "url"}+
    def share(place_id, format: "link", language: "en")
      req(:post, "/reports/#{seg(place_id)}/share", body: { format: format, language: language })
    end

    # @return [Hash] state and URL of the report's PDF
    def pdf(place_id)
      req(:get, "/reports/#{seg(place_id)}/pdf")
    end
  end

  # Website tools for any URL (no credits).
  class Tools < Resource
    # CMS and version, tech stack, ad pixels, SSL certificate and (optionally,
    # slower) Google PageSpeed scores and Core Web Vitals.
    # @return [Hash] +{"url", "technologies", "ssl", "pagespeed"}+
    def website_check(url, include_pagespeed: false)
      req(:post, "/tools/website-check", body: { url: url, include_pagespeed: include_pagespeed })
    end

    # Emails, phones and social profiles published on the website (20 websites/hour).
    # @return [Hash] +{"domain", "emails", "phones", "socials", "contact_page", "pages_checked"}+
    def emails(url)
      req(:post, "/tools/emails", body: { url: url })
    end
  end

  # Event subscriptions (paid plans). Verify deliveries with {LeadWebia.verify_signature}.
  class Webhooks < Resource
    # @return [Hash] +{"data" => [webhooks]}+
    def list
      req(:get, "/webhooks")
    end

    # Events: +lead.created+, +search.completed+, +search.failed+, +report.ready+,
    # +report.failed+. The answer's +signing_secret+ is shown only once: store it.
    # @return [Hash] the webhook with its +signing_secret+
    def create(url, events, description: nil)
      req(:post, "/webhooks", body: compact(url: url, events: Array(events), description: description))
    end

    # @return [Hash] one webhook
    def get(webhook_id)
      req(:get, "/webhooks/#{seg(webhook_id)}")
    end

    # Changes a webhook; nil arguments are left as they are.
    # @return [Hash] the webhook
    def update(webhook_id, url: nil, events: nil, description: nil, enabled: nil)
      req(:patch, "/webhooks/#{seg(webhook_id)}",
          body: compact(url: url, events: events, description: description, enabled: enabled))
    end

    # @return [nil]
    def delete(webhook_id)
      req(:delete, "/webhooks/#{seg(webhook_id)}")
      nil
    end

    # Sends a signed +ping+ event now; returns the receiver's answer.
    # @return [Hash] +{"ok", "status_code", "error"}+
    def test(webhook_id)
      req(:post, "/webhooks/#{seg(webhook_id)}/test")
    end

    # @return [Hash] +{"data" => [deliveries]}+
    def deliveries(webhook_id)
      req(:get, "/webhooks/#{seg(webhook_id)}/deliveries")
    end
  end
end
