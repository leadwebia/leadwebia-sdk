# frozen_string_literal: true

require_relative "lib/leadwebia/version"

Gem::Specification.new do |spec|
  spec.name = "leadwebia"
  spec.version = LeadWebia::VERSION
  spec.authors = ["LeadWebia"]
  spec.summary = "Official LeadWebia API client: Google Maps lead search, emails, website audits, webhooks."
  spec.description = "Find local businesses on Google Maps by niche and city, with their emails, phones and " \
                     "website audit; manage them as leads (CRM status, exports, prospect reports) and receive " \
                     "them by signed webhook. Client for the LeadWebia API v1, standard library only."
  spec.homepage = "https://leadwebia.com"
  spec.license = "MIT"
  spec.required_ruby_version = ">= 3.0"

  spec.metadata = {
    "homepage_uri" => "https://leadwebia.com",
    "documentation_uri" => "https://leadwebia.com/docs/api",
    "source_code_uri" => "https://github.com/leadwebia/leadwebia-sdk/tree/main/ruby",
    "bug_tracker_uri" => "https://github.com/leadwebia/leadwebia-sdk/issues",
    "changelog_uri" => "https://github.com/leadwebia/leadwebia-sdk/releases",
    "rubygems_mfa_required" => "true"
  }

  spec.files = Dir["lib/**/*.rb"] + %w[README.md LICENSE leadwebia.gemspec]
  spec.require_paths = ["lib"]
end
