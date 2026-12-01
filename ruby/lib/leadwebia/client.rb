# frozen_string_literal: true

require "json"
require "net/http"
require "openssl"
require "securerandom"
require "uri"

module LeadWebia
  # Client for the LeadWebia API v1. Answers are Hashes with String keys, as in
  # the {https://api.leadwebia.com/api/v1/openapi.json OpenAPI document}.
  #
  # @example
  #   client = LeadWebia::Client.new("lw_live_...")   # or set LEADWEBIA_API_KEY
  #   client.me["credits"]
  #
  # Create a key in the app: https://leadwebia.com/api
  class Client
    # Production API root.
    DEFAULT_BASE_URL = "https://api.leadwebia.com/api/v1"
    # Seconds per request: website checks with PageSpeed can take ~60 s.
    DEFAULT_TIMEOUT = 90
    # Retries of 429, 502, 503 and network errors.
    DEFAULT_MAX_RETRIES = 3
    # Cap of the wait taken from a Retry-After header, in seconds.
    MAX_RETRY_AFTER = 60.0
    RETRY_STATUSES = [429, 502, 503].freeze
    NETWORK_ERRORS = [SocketError, SystemCallError, IOError, Timeout::Error, OpenSSL::SSL::SSLError].freeze
    private_constant :RETRY_STATUSES, :NETWORK_ERRORS

    # @return [String]
    attr_reader :base_url
    # @return [Searches] Google Maps lead searches (they spend credits)
    attr_reader :searches
    # @return [Leads] saved leads and their CRM status
    attr_reader :leads
    # @return [Exports] CSV exports (paid plans)
    attr_reader :exports
    # @return [Integrations] push leads to the tools connected in the app
    attr_reader :integrations
    # @return [Reports] prospect reports
    attr_reader :reports
    # @return [Tools] website check and email finder (no credits)
    attr_reader :tools
    # @return [Webhooks] event subscriptions (paid plans)
    attr_reader :webhooks

    # @param api_key [String, nil] defaults to ENV["LEADWEBIA_API_KEY"]
    # @param base_url [String]
    # @param timeout [Numeric] seconds per request
    # @param max_retries [Integer] retries of 429/502/503 and network errors (0 disables)
    # @param user_agent [String, nil]
    # @param sleeper [#call, nil] waits between retries and polls (for tests)
    # @raise [ArgumentError] when there is no API key
    def initialize(api_key = nil, base_url: DEFAULT_BASE_URL, timeout: DEFAULT_TIMEOUT,
                   max_retries: DEFAULT_MAX_RETRIES, user_agent: nil, sleeper: nil)
      @api_key = api_key || ENV.fetch("LEADWEBIA_API_KEY", nil)
      if @api_key.nil? || @api_key.empty?
        raise ArgumentError, "Pass api_key or set LEADWEBIA_API_KEY (create a key at https://leadwebia.com/api)"
      end

      @base_url = base_url.sub(%r{/+\z}, "")
      @timeout = timeout
      @max_retries = max_retries
      @user_agent = user_agent || "leadwebia-ruby/#{VERSION}"
      @sleeper = sleeper || ->(seconds) { sleep(seconds) }
      @searches = Searches.new(self)
      @leads = Leads.new(self)
      @exports = Exports.new(self)
      @integrations = Integrations.new(self)
      @reports = Reports.new(self)
      @tools = Tools.new(self)
      @webhooks = Webhooks.new(self)
    end

    def inspect
      "#<#{self.class.name} base_url=#{@base_url.inspect}>"
    end

    # Plan, credits and +paid_features+ of the key's account (also a credential test).
    # @return [Hash]
    def me
      request(:get, "/me")
    end

    # The account's CRM statuses, in order.
    # @return [Array<Hash>]
    def lead_statuses
      request(:get, "/lead-statuses")
    end

    # Areas matching a city: +{"data" => [{"area_id", "name", "state", "country", "population", "points"}]}+.
    # Pass an +area_id+ to {Searches#create}.
    # @param city [String]
    # @param country [String] ISO 3166-1 alpha-2
    # @param state [String, nil]
    # @return [Hash]
    def locations(city, country: "US", state: nil)
      request(:get, "/locations", params: { city: city, country: country, state: state })
    end

    # Shortcut for {Leads#each}.
    # @return [Enumerator, nil]
    def each_lead(since = "0", **options, &block)
      leads.each(since, **options, &block)
    end
    alias iter_leads each_lead

    # Sends a request, retrying 429/502/503 and network errors.
    # @api private
    def request(method, path, params: nil, body: nil, headers: nil)
      uri = URI(@base_url + path)
      query = encode_query(params)
      uri.query = query unless query.empty?
      payload = body.nil? ? nil : JSON.generate(body)
      attempt = 0
      begin
        send_once(method, uri, payload, headers)
      rescue Error => e
        retryable = e.is_a?(APIConnectionError) || RETRY_STATUSES.include?(e.status)
        raise if !retryable || attempt >= @max_retries

        @sleeper.call(retry_delay(attempt, e.retry_after))
        attempt += 1
        retry
      end
    end

    # @api private
    def pause(seconds)
      @sleeper.call(seconds)
    end

    private

    def send_once(method, uri, payload, headers)
      request = Net::HTTPGenericRequest.new(method.to_s.upcase, !payload.nil?, true, uri.request_uri)
      request["Authorization"] = "Bearer #{@api_key}"
      request["Accept"] = "application/json"
      request["User-Agent"] = @user_agent
      if payload
        request["Content-Type"] = "application/json"
        request.body = payload
      end
      (headers || {}).each { |k, v| request[k] = v }
      response = Net::HTTP.start(uri.host, uri.port, use_ssl: uri.scheme == "https",
                                                     open_timeout: @timeout, read_timeout: @timeout,
                                                     write_timeout: @timeout) do |http|
        http.request(request)
      end
      status = response.code.to_i
      raise api_error(response, status) if status >= 300

      text = response.body.to_s
      text.strip.empty? ? nil : JSON.parse(text)
    rescue *NETWORK_ERRORS => e
      raise APIConnectionError, "Could not reach LeadWebia: #{e.message}"
    rescue JSON::ParserError => e
      raise Error.new("Unexpected answer from #{uri.path}: #{e.message}", status: status)
    end

    def api_error(response, status)
      body = {}
      begin
        payload = JSON.parse(response.body.to_s)
        body = payload["error"] if payload.is_a?(Hash) && payload["error"].is_a?(Hash)
      rescue JSON::ParserError
        body = {}
      end
      message = body["message"].to_s.empty? ? "HTTP #{status}" : body["message"]
      LeadWebia.error_class(status).new(
        message,
        code: body["code"],
        status: status,
        request_id: body["request_id"] || response["X-Request-Id"],
        docs_url: body["docs_url"],
        details: body["details"],
        retry_after: parse_retry_after(response["Retry-After"])
      )
    end

    def parse_retry_after(value)
      return nil if value.nil? || value.strip.empty?

      seconds = Float(value.strip)
      seconds.negative? ? nil : seconds
    rescue ArgumentError
      nil
    end

    def retry_delay(attempt, retry_after)
      return [retry_after, MAX_RETRY_AFTER].min unless retry_after.nil?

      [0.5 * (2**attempt), 8.0].min + (rand * 0.25)
    end

    def encode_query(params)
      return "" if params.nil?

      pairs = params.reject { |_, v| v.nil? }.map { |k, v| [k.to_s, v.to_s] }
      URI.encode_www_form(pairs)
    end
  end
end
