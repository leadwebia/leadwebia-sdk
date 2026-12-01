# frozen_string_literal: true

module LeadWebia
  # Base class of every error raised by the client.
  #
  # API errors carry the fields of the v1 error envelope
  # (+{"error": {"code", "message", "status", "request_id", "docs_url"}}+).
  # Rescue a subclass, or branch on {#code} (e.g. +"insufficient_credits"+).
  class Error < StandardError
    # @return [String, nil] machine-readable code, e.g. +"search_exhausted"+
    attr_reader :code
    # @return [Integer, nil] HTTP status; nil when the API could not be reached
    attr_reader :status
    # @return [String, nil] request id to quote to support
    attr_reader :request_id
    # @return [String, nil] documentation of this error
    attr_reader :docs_url
    # @return [Object, nil] invalid fields on validation errors
    attr_reader :details
    # @return [Float, nil] seconds from the Retry-After header
    attr_reader :retry_after

    # @param message [String]
    def initialize(message, code: nil, status: nil, request_id: nil, docs_url: nil, details: nil, retry_after: nil)
      super(message)
      @code = code
      @status = status
      @request_id = request_id
      @docs_url = docs_url
      @details = details
      @retry_after = retry_after
    end
  end

  # Network error or timeout: the request never got an answer.
  class APIConnectionError < Error; end

  # 401 +invalid_api_key+: missing, unknown or revoked key.
  class AuthenticationError < Error; end

  # 402 +insufficient_credits+: not enough credits for this search or report.
  class InsufficientCreditsError < Error; end

  # 403 +paid_plan_required+ / +professional_plan_required+.
  class PermissionDeniedError < Error; end

  # 404 +not_found+, +search_not_found+, +lead_not_found+, +report_not_found+.
  class NotFoundError < Error; end

  # 409 +search_exhausted+, +idempotency_conflict+, +report_not_ready+, +integration_not_connected+…
  class ConflictError < Error; end

  # 422 +validation_error+; {Error#details} lists the invalid fields.
  class ValidationError < Error; end

  # 429 +rate_limited+ or another limit; {Error#retry_after} is in seconds.
  class RateLimitError < Error; end

  # 5xx: +upstream_error+, +website_unreadable+, +internal_error+…
  class ServerError < Error; end

  # Raised by {Searches#wait} when the search is still running at the deadline.
  class TimeoutError < Error; end

  ERRORS_BY_STATUS = {
    401 => AuthenticationError,
    402 => InsufficientCreditsError,
    403 => PermissionDeniedError,
    404 => NotFoundError,
    409 => ConflictError,
    422 => ValidationError,
    429 => RateLimitError
  }.freeze
  private_constant :ERRORS_BY_STATUS

  # @param status [Integer]
  # @return [Class] the error class for an HTTP status
  def self.error_class(status)
    ERRORS_BY_STATUS.fetch(status) { status >= 500 ? ServerError : Error }
  end
end
