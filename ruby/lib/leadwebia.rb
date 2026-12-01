# frozen_string_literal: true

# Official Ruby client for the LeadWebia API v1 (https://leadwebia.com/docs/api).
#
# LeadWebia (https://leadwebia.com) finds local businesses on Google Maps by
# niche and city, with their emails, phones and a website audit.
#
# @example Find plumbers without a website in Austin, TX
#   require "leadwebia"
#
#   client = LeadWebia::Client.new          # reads LEADWEBIA_API_KEY
#   area = client.locations("Austin", state: "TX")["data"][0]
#   search = client.searches.create(["plumber"], [area["area_id"]], 50, only_without_website: true)
#   client.searches.wait(search["search_id"])
#   client.leads.list(search_id: search["search_id"], limit: 100)["data"].each do |lead|
#     puts [lead["name"], lead["phone"], lead["emails"]].inspect
#   end
module LeadWebia
  # Shortcut for {Client#initialize}.
  # @return [Client]
  def self.new(api_key = nil, **options)
    Client.new(api_key, **options)
  end
end

require_relative "leadwebia/version"
require_relative "leadwebia/errors"
require_relative "leadwebia/webhooks"
require_relative "leadwebia/client"
require_relative "leadwebia/resources"
