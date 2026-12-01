# frozen_string_literal: true

require "openssl"

module LeadWebia
  # Header LeadWebia signs webhook deliveries with.
  SIGNATURE_HEADER = "X-LeadWebia-Signature"

  # +sha256=<hex HMAC-SHA256 of the raw body>+, as LeadWebia sends it.
  #
  # @param raw_body [String] the request body exactly as received
  # @param secret [String] the webhook's +signing_secret+
  # @return [String]
  def self.compute_signature(raw_body, secret)
    "sha256=#{OpenSSL::HMAC.hexdigest("SHA256", secret.to_s, raw_body.to_s)}"
  end

  # True when +header+ (the +X-LeadWebia-Signature+ value) matches the raw
  # request body signed with the webhook's +signing_secret+. Pass the body
  # exactly as received, before any JSON parsing. The comparison is constant-time.
  #
  # @example Rails
  #   body = request.raw_post
  #   head :unauthorized unless LeadWebia.verify_signature(body, request.headers["X-LeadWebia-Signature"], secret)
  #
  # @param raw_body [String]
  # @param header [String, nil]
  # @param secret [String]
  # @return [Boolean]
  def self.verify_signature(raw_body, header, secret)
    return false if header.nil? || header.empty? || secret.nil? || secret.empty?

    OpenSSL.secure_compare(compute_signature(raw_body, secret), header.strip)
  end
end
