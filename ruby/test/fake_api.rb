# frozen_string_literal: true

require "json"
require "socket"
require "uri"

# Local fake API: records every request and answers from a queue, else 200 echo.
class FakeAPI
  Call = Struct.new(:method, :path, :query, :body, :headers, keyword_init: true)

  attr_reader :calls, :queue, :base

  def initialize
    @server = TCPServer.new("127.0.0.1", 0)
    @base = "http://127.0.0.1:#{@server.addr[1]}/api/v1/"
    @calls = []
    @queue = []
    @mutex = Mutex.new
    @thread = Thread.new { loop { handle(@server.accept) } }
  end

  def stop
    @thread.kill
    @server.close
  end

  def push(status, body, headers = {})
    @mutex.synchronize { @queue << [status, body.is_a?(String) ? body : JSON.generate(body), headers] }
  end

  def push_error(status, code, headers = {})
    push(status, { error: { code: code, message: "msg #{code}", status: status, request_id: "req_1",
                            docs_url: "https://leadwebia.com/docs/api#errors" } }, headers)
  end

  def last
    @calls.last
  end

  def reset
    @mutex.synchronize do
      @calls.clear
      @queue.clear
    end
  end

  private

  def handle(socket)
    request_line = socket.gets or return socket.close
    method, target = request_line.split(" ")
    headers = {}
    while (line = socket.gets) && line != "\r\n"
      key, value = line.split(":", 2)
      headers[key.strip.downcase] = value.strip
    end
    raw = socket.read(headers["content-length"].to_i)
    uri = URI(target)
    reply = @mutex.synchronize do
      @calls << Call.new(method: method, path: uri.path, headers: headers,
                         query: URI.decode_www_form(uri.query || "").to_h,
                         body: raw.to_s.empty? ? nil : JSON.parse(raw))
      @queue.shift || [200, JSON.generate(ok: true, path: uri.path), {}]
    end
    status, body, extra = reply
    head = +"HTTP/1.1 #{status} X\r\nContent-Type: application/json\r\n"
    head << "Content-Length: #{body.bytesize}\r\nConnection: close\r\n"
    extra.each { |k, v| head << "#{k}: #{v}\r\n" }
    socket.write(head + "\r\n" + body)
  rescue StandardError
    nil
  ensure
    socket&.close
  end
end
