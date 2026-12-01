//! Unit tests against a local fake API (no network, no credits).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use leadwebia::*;
use serde_json::{json, Value};

const KEY: &str = "lw_live_test_key_not_real";

#[derive(Debug, Clone)]
struct Call {
    method: String,
    path: String,
    query: HashMap<String, String>,
    body: Value,
    headers: HashMap<String, String>,
}

struct Reply {
    status: u16,
    body: String,
    headers: Vec<(String, String)>,
}

#[derive(Default)]
struct State {
    calls: Vec<Call>,
    queue: Vec<Reply>,
}

struct Fake {
    state: Arc<Mutex<State>>,
    base: String,
}

impl Fake {
    fn start() -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}/api/v1/", listener.local_addr().unwrap());
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut line = String::new();
                if reader.read_line(&mut line).is_err() || line.is_empty() {
                    continue;
                }
                let mut parts = line.split_whitespace();
                let method = parts.next().unwrap_or("").to_string();
                let target = parts.next().unwrap_or("").to_string();
                let mut headers = HashMap::new();
                loop {
                    let mut h = String::new();
                    reader.read_line(&mut h).unwrap();
                    let h = h.trim_end();
                    if h.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':') {
                        headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
                    }
                }
                let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
                let mut raw = vec![0; len];
                reader.read_exact(&mut raw).unwrap();
                let (path, qs) = target.split_once('?').unwrap_or((&target, ""));
                let query = qs
                    .split('&')
                    .filter(|p| !p.is_empty())
                    .map(|p| {
                        let (k, v) = p.split_once('=').unwrap_or((p, ""));
                        (decode(k), decode(v))
                    })
                    .collect();
                let body = if raw.is_empty() {
                    Value::Null
                } else {
                    serde_json::from_slice(&raw).unwrap()
                };
                let reply = {
                    let mut st = shared.lock().unwrap();
                    st.calls.push(Call {
                        method,
                        path: path.to_string(),
                        query,
                        body,
                        headers,
                    });
                    if st.queue.is_empty() {
                        Reply {
                            status: 200,
                            body: json!({"ok": true, "path": path}).to_string(),
                            headers: vec![],
                        }
                    } else {
                        st.queue.remove(0)
                    }
                };
                let mut out = format!(
                    "HTTP/1.1 {} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
                    reply.status,
                    reply.body.len()
                );
                for (k, v) in &reply.headers {
                    out.push_str(&format!("{k}: {v}\r\n"));
                }
                out.push_str("\r\n");
                out.push_str(&reply.body);
                let _ = stream.write_all(out.as_bytes());
                let _ = stream.flush();
            }
        });
        Fake { state, base }
    }

    fn push(&self, status: u16, body: &str, headers: &[(&str, &str)]) {
        self.state.lock().unwrap().queue.push(Reply {
            status,
            body: body.to_string(),
            headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        });
    }

    fn push_err(&self, status: u16, code: &str, headers: &[(&str, &str)]) {
        let body = json!({"error": {"code": code, "message": format!("msg {code}"), "status": status,
            "request_id": "req_1", "docs_url": "https://leadwebia.com/docs/api#errors"}});
        self.push(status, &body.to_string(), headers);
    }

    fn calls(&self) -> Vec<Call> {
        self.state.lock().unwrap().calls.clone()
    }

    fn last(&self) -> Call {
        self.calls().pop().expect("no request recorded")
    }

    fn clear(&self) {
        self.state.lock().unwrap().calls.clear();
    }

    /// Client against this fake; returns the recorded sleeps too.
    fn client(&self, retries: u32) -> (Client, Arc<Mutex<Vec<Duration>>>) {
        let sleeps = Arc::new(Mutex::new(Vec::new()));
        let s = sleeps.clone();
        let client = Client::builder()
            .api_key(KEY)
            .base_url(&self.base)
            .timeout(Duration::from_secs(5))
            .max_retries(retries)
            .sleeper(move |d| s.lock().unwrap().push(d))
            .build()
            .unwrap();
        (client, sleeps)
    }
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            out.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap());
            i += 3;
        } else {
            out.push(if b[i] == b'+' { b' ' } else { b[i] });
            i += 1;
        }
    }
    String::from_utf8(out).unwrap()
}

fn q(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

#[test]
fn bearer_and_user_agent() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    c.me().unwrap();
    let call = fake.last();
    assert_eq!(call.headers["authorization"], format!("Bearer {KEY}"));
    assert_eq!(call.headers["user-agent"], format!("leadwebia-rust/{VERSION}"));
    assert_eq!(call.path, "/api/v1/me");
}

#[test]
fn missing_key_is_a_config_error() {
    if std::env::var_os("LEADWEBIA_API_KEY").is_none() {
        assert_eq!(Client::from_env().unwrap_err().kind, ErrorKind::Config);
        assert_eq!(
            Client::builder().api_key("").build().unwrap_err().kind,
            ErrorKind::Config
        );
    }
}

#[test]
fn query_params_and_escaping() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    let _ = c.leads().list(&LeadListParams {
        search_id: Some(7),
        has_email: Some(true),
        uses_ads: Some(false),
        limit: Some(10),
        ..Default::default()
    });
    assert_eq!(
        fake.last().query,
        q(&[
            ("search_id", "7"),
            ("has_email", "true"),
            ("uses_ads", "false"),
            ("limit", "10"),
            ("offset", "0")
        ])
    );
    let _ = c.locations("Austin", Some("TX"), None);
    assert_eq!(
        fake.last().query,
        q(&[("city", "Austin"), ("country", "US"), ("state", "TX")])
    );
    let _ = c.leads().get("ChIJ/a b");
    assert_eq!(fake.last().path, "/api/v1/leads/ChIJ%2Fa%20b");
}

#[test]
fn delete_204() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    fake.push(204, "", &[]);
    c.webhooks().delete("wh_1").unwrap();
    assert_eq!(fake.last().method, "DELETE");
}

#[test]
fn every_operation_hits_its_route() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    // The fake echoes {"ok": true, "path": ...}; typed answers decode with defaults, so
    // decoding errors are ignored here and only the request is checked.
    type Case<'a> = (Box<dyn Fn() + 'a>, &'static str, &'static str, Value);
    let cases: Vec<Case> = vec![
        (
            Box::new(|| {
                fake.push(200, "[]", &[]);
                c.lead_statuses().unwrap();
            }),
            "GET",
            "/lead-statuses",
            Value::Null,
        ),
        (
            Box::new(|| {
                let _ = c.searches().list(&SearchListParams {
                    status: Some("running".into()),
                    ..Default::default()
                });
            }),
            "GET",
            "/searches",
            Value::Null,
        ),
        (
            Box::new(|| {
                let _ = c.searches().updates("abc");
            }),
            "GET",
            "/searches",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.searches().get(5).unwrap();
            }),
            "GET",
            "/searches/5",
            Value::Null,
        ),
        (
            Box::new(|| {
                let _ = c.searches().runs(5);
            }),
            "GET",
            "/searches/5/runs",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.searches().remaining(5).unwrap();
            }),
            "GET",
            "/searches/5/remaining",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.leads().set_status("p1", Some("Contacted")).unwrap();
            }),
            "PATCH",
            "/leads/p1",
            json!({"status": "Contacted"}),
        ),
        (
            Box::new(|| {
                c.leads().set_status("p1", None).unwrap();
            }),
            "PATCH",
            "/leads/p1",
            json!({"status": null}),
        ),
        (
            Box::new(|| {
                c.leads().bulk_status(Some("Won"), &LeadSelection::search(5)).unwrap();
            }),
            "POST",
            "/leads/status",
            json!({"search_id": 5, "status": "Won"}),
        ),
        (
            Box::new(|| {
                c.leads().delete("p1").unwrap();
            }),
            "DELETE",
            "/leads/p1",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.leads().bulk_delete(["p1", "p2"]).unwrap();
            }),
            "POST",
            "/leads/delete",
            json!({"place_ids": ["p1", "p2"]}),
        ),
        (
            Box::new(|| {
                c.leads()
                    .outreach_message(
                        "p1",
                        &OutreachParams {
                            language: Some("en".into()),
                            ..Default::default()
                        },
                    )
                    .unwrap();
            }),
            "POST",
            "/leads/p1/outreach-message",
            json!({"language": "en"}),
        ),
        (
            Box::new(|| {
                c.exports().create(&LeadSelection::search(5), Some("without")).unwrap();
            }),
            "POST",
            "/exports",
            json!({"search_id": 5, "website": "without"}),
        ),
        (
            Box::new(|| {
                let _ = c.integrations().list();
            }),
            "GET",
            "/integrations",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.integrations().targets("instantly").unwrap();
            }),
            "GET",
            "/integrations/instantly/targets",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.integrations()
                    .send(
                        "instantly",
                        &SendParams {
                            leads: LeadSelection::search(5),
                            campaign_id: Some("c1".into()),
                            ..Default::default()
                        },
                    )
                    .unwrap();
            }),
            "POST",
            "/integrations/instantly/send",
            json!({"search_id": 5, "campaign_id": "c1"}),
        ),
        (
            Box::new(|| {
                c.integrations().send_status("t1").unwrap();
            }),
            "GET",
            "/integrations/sends/t1",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.reports().lookup(&LookupParams::new("Joe's Pizza", "Austin")).unwrap();
            }),
            "POST",
            "/reports/lookup",
            json!({"name": "Joe's Pizza", "city": "Austin", "country": "US"}),
        ),
        (
            Box::new(|| {
                c.reports().create("p1", None, false).unwrap();
            }),
            "POST",
            "/reports",
            json!({"place_id": "p1", "refresh": false}),
        ),
        (
            Box::new(|| {
                c.reports().get("p1", true).unwrap();
            }),
            "GET",
            "/reports/p1",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.reports().share("p1", Some("pdf"), None).unwrap();
            }),
            "POST",
            "/reports/p1/share",
            json!({"format": "pdf", "language": "en"}),
        ),
        (
            Box::new(|| {
                c.reports().pdf("p1").unwrap();
            }),
            "GET",
            "/reports/p1/pdf",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.tools().website_check("example.com", false).unwrap();
            }),
            "POST",
            "/tools/website-check",
            json!({"url": "example.com", "include_pagespeed": false}),
        ),
        (
            Box::new(|| {
                c.tools().emails("example.com").unwrap();
            }),
            "POST",
            "/tools/emails",
            json!({"url": "example.com"}),
        ),
        (
            Box::new(|| {
                let _ = c.webhooks().list();
            }),
            "GET",
            "/webhooks",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.webhooks().create("https://x.test/h", ["lead.created"], None).unwrap();
            }),
            "POST",
            "/webhooks",
            json!({"url": "https://x.test/h", "events": ["lead.created"]}),
        ),
        (
            Box::new(|| {
                c.webhooks().get("w1").unwrap();
            }),
            "GET",
            "/webhooks/w1",
            Value::Null,
        ),
        (
            Box::new(|| {
                c.webhooks()
                    .update(
                        "w1",
                        &WebhookUpdate {
                            enabled: Some(false),
                            ..Default::default()
                        },
                    )
                    .unwrap();
            }),
            "PATCH",
            "/webhooks/w1",
            json!({"enabled": false}),
        ),
        (
            Box::new(|| {
                c.webhooks().test("w1").unwrap();
            }),
            "POST",
            "/webhooks/w1/test",
            Value::Null,
        ),
        (
            Box::new(|| {
                let _ = c.webhooks().deliveries("w1");
            }),
            "GET",
            "/webhooks/w1/deliveries",
            Value::Null,
        ),
    ];
    for (run, method, path, body) in cases {
        run();
        let call = fake.last();
        assert_eq!(
            (call.method.as_str(), call.path.as_str()),
            (method, format!("/api/v1{path}").as_str())
        );
        assert_eq!(call.body, body, "{method} {path}");
    }
}

#[test]
fn report_full_flag() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    c.reports().get("p1", true).unwrap();
    assert_eq!(fake.last().query, q(&[("full", "true")]));
    c.reports().get("p1", false).unwrap();
    assert!(fake.last().query.is_empty());
}

#[test]
fn search_create_sends_a_new_key_each_time() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    let params = CreateSearch {
        only_without_website: true,
        ..CreateSearch::new(["plumber"], ["a1"], 50)
    };
    c.searches().create(&params).unwrap();
    c.searches().create(&params).unwrap();
    let calls = fake.calls();
    let (k1, k2) = (
        &calls[0].headers["idempotency-key"],
        &calls[1].headers["idempotency-key"],
    );
    assert_eq!(k1.len(), 36);
    assert_ne!(k1, k2);
    assert_eq!(
        calls[0].body,
        json!({"niches": ["plumber"], "area_ids": ["a1"], "max_leads": 50, "only_without_website": true,
               "only_with_email": false, "include_pagespeed": false, "language": "en"})
    );
}

#[test]
fn idempotency_key_reused_on_retry() {
    let fake = Fake::start();
    let (c, sleeps) = fake.client(3);
    fake.push_err(503, "upstream_error", &[]);
    fake.push_err(429, "rate_limited", &[("Retry-After", "2")]);
    c.searches()
        .more(
            9,
            &MoreLeads {
                idempotency_key: Some("run-42".into()),
                ..MoreLeads::new(25)
            },
        )
        .unwrap();
    let calls = fake.calls();
    assert_eq!(calls.len(), 3);
    assert!(calls.iter().all(|c| c.headers["idempotency-key"] == "run-42"));
    assert_eq!(calls[2].path, "/api/v1/searches/9/more");
    assert_eq!(sleeps.lock().unwrap()[1], Duration::from_secs(2));
}

#[test]
fn retry_after_is_honoured_and_capped() {
    let fake = Fake::start();
    let (c, sleeps) = fake.client(3);
    fake.push_err(429, "rate_limited", &[("Retry-After", "7")]);
    fake.push_err(429, "rate_limited", &[("Retry-After", "999")]);
    c.me().unwrap();
    assert_eq!(
        *sleeps.lock().unwrap(),
        vec![Duration::from_secs(7), Duration::from_secs(60)]
    );
}

#[test]
fn retries_502_then_gives_up() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    for _ in 0..4 {
        fake.push_err(502, "upstream_error", &[]);
    }
    let err = c.me().unwrap_err();
    assert_eq!(fake.calls().len(), 4); // 1 + max_retries
    assert_eq!(
        (err.kind, err.code.as_deref()),
        (ErrorKind::Server, Some("upstream_error"))
    );
}

#[test]
fn no_retry_on_500_or_4xx() {
    let fake = Fake::start();
    let (c, sleeps) = fake.client(3);
    for (status, code) in [
        (500, "internal_error"),
        (402, "insufficient_credits"),
        (409, "search_exhausted"),
    ] {
        fake.clear();
        fake.push_err(status, code, &[]);
        assert!(c.me().is_err());
        assert_eq!(fake.calls().len(), 1, "{status}");
    }
    assert!(sleeps.lock().unwrap().is_empty());
}

#[test]
fn network_error_retried() {
    let sleeps = Arc::new(Mutex::new(0));
    let s = sleeps.clone();
    let c = Client::builder()
        .api_key(KEY)
        .base_url("http://127.0.0.1:9")
        .timeout(Duration::from_secs(2))
        .max_retries(2)
        .sleeper(move |_| *s.lock().unwrap() += 1)
        .build()
        .unwrap();
    let err = c.me().unwrap_err();
    assert_eq!((err.kind, err.status), (ErrorKind::Connection, None));
    assert_eq!(*sleeps.lock().unwrap(), 2);
}

#[test]
fn typed_errors_from_envelope() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    for (status, code, kind) in [
        (401, "invalid_api_key", ErrorKind::Authentication),
        (402, "insufficient_credits", ErrorKind::InsufficientCredits),
        (403, "paid_plan_required", ErrorKind::PermissionDenied),
        (404, "lead_not_found", ErrorKind::NotFound),
        (409, "idempotency_conflict", ErrorKind::Conflict),
        (422, "validation_error", ErrorKind::Validation),
        (500, "internal_error", ErrorKind::Server),
    ] {
        fake.push_err(status, code, &[]);
        let e = c.me().unwrap_err();
        assert_eq!(e.kind, kind);
        assert_eq!(e.code.as_deref(), Some(code));
        assert_eq!(e.status, Some(status));
        assert_eq!(e.message, format!("msg {code}"));
        assert_eq!(e.request_id.as_deref(), Some("req_1"));
        assert!(e.docs_url.unwrap().starts_with("https://leadwebia.com/docs/api"));
    }
}

#[test]
fn rate_limit_error_after_retries() {
    let fake = Fake::start();
    let (c, _) = fake.client(0);
    fake.push_err(429, "email_lookup_limit", &[("Retry-After", "30")]);
    let e = c.tools().emails("example.com").unwrap_err();
    assert_eq!(e.kind, ErrorKind::RateLimit);
    assert_eq!(e.code.as_deref(), Some("email_lookup_limit"));
    assert_eq!(e.retry_after, Some(Duration::from_secs(30)));
}

#[test]
fn non_json_error() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    fake.push(418, "<html>teapot</html>", &[]);
    let e = c.me().unwrap_err();
    assert_eq!(
        (e.message.as_str(), e.status, e.code, e.kind),
        ("HTTP 418", Some(418), None, ErrorKind::Api)
    );
}

#[test]
fn iter_leads_follows_cursor() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    fake.push(
        200,
        r#"{"data":[{"place_id":"a"},{"place_id":"b"}],"next_cursor":"c1","has_more":true}"#,
        &[],
    );
    fake.push(
        200,
        r#"{"data":[{"place_id":"c"}],"next_cursor":"c2","has_more":false}"#,
        &[],
    );
    let mut leads = c.iter_leads(
        "0",
        LeadFeedParams {
            search_id: Some(5),
            ..Default::default()
        },
    );
    let ids: Vec<String> = leads.by_ref().map(|l| l.unwrap().place_id).collect();
    assert_eq!(ids, ["a", "b", "c"]);
    assert_eq!(leads.cursor(), "c2");
    let calls = fake.calls();
    assert_eq!(
        (calls[0].query["since"].as_str(), calls[1].query["since"].as_str()),
        ("0", "c1")
    );
    assert_eq!(calls[0].query["search_id"], "5");
}

#[test]
fn empty_feed_keeps_cursor() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    fake.push(200, r#"{"data":[],"next_cursor":null,"has_more":false}"#, &[]);
    let mut leads = c.leads().iter("saved", Default::default());
    assert!(leads.next().is_none());
    assert_eq!(leads.cursor(), "saved");
}

#[test]
fn iter_yields_the_error_once() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    fake.push_err(401, "invalid_api_key", &[]);
    let results: Vec<_> = c.leads().iter("0", Default::default()).collect();
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].as_ref().unwrap_err().kind, ErrorKind::Authentication);
}

#[test]
fn wait_polls_until_finished() {
    let fake = Fake::start();
    let (c, sleeps) = fake.client(3);
    fake.push(200, r#"{"search_id":5,"status":"queued"}"#, &[]);
    fake.push(200, r#"{"search_id":5,"status":"running"}"#, &[]);
    fake.push(200, r#"{"search_id":5,"status":"delivered","delivered":3}"#, &[]);
    let opts = WaitOptions {
        poll_interval: Duration::from_secs(1),
        ..Default::default()
    };
    let s = c.searches().wait(5, opts).unwrap();
    assert_eq!(s.delivered, 3);
    assert_eq!(*sleeps.lock().unwrap(), vec![Duration::from_secs(1); 2]);
}

#[test]
fn models_decode() {
    let fake = Fake::start();
    let (c, _) = fake.client(3);
    fake.push(200, r#"{"place_id":"p1","name":"Joe's","rating":4.5,"emails":["a@b.co"],"has_website":false,"search_id":12,"ads":["meta"],"pagespeed":null,"new_field":1}"#, &[]);
    let lead = c.leads().get("p1").unwrap();
    assert_eq!(
        (lead.name.as_deref(), lead.rating, lead.search_id),
        (Some("Joe's"), Some(4.5), Some(12))
    );
    assert_eq!(lead.ads, ["meta"]);
    fake.push(
        201,
        r#"{"id":"w1","url":"https://x.test","events":["lead.created"],"enabled":true,"signing_secret":"whsec_1"}"#,
        &[],
    );
    let hook = c.webhooks().create("https://x.test", ["lead.created"], None).unwrap();
    assert_eq!(
        (hook.webhook.id.as_str(), hook.signing_secret.as_str()),
        ("w1", "whsec_1")
    );
}

const SECRET: &str = "whsec_test";
const BODY: &[u8] = br#"{"id":"evt_1","type":"lead.created","api_version":"v1","data":{}}"#;
/// Same vector as the Python, Node, Go and Ruby SDKs.
const KNOWN: &str = "sha256=f67844254fe8e35fb0b0ef3bf9734b39e29263ef6d39238a37fd068766f6ef66";

#[test]
fn signature_valid_and_known_vector() {
    let header = compute_signature(BODY, SECRET);
    assert_eq!(header, KNOWN);
    assert!(verify_signature(BODY, Some(&header), SECRET));
    assert!(verify_signature(BODY, Some(&format!("{header} ")), SECRET));
    let event: Event = serde_json::from_slice(BODY).unwrap();
    assert_eq!(event.event_type, "lead.created");
}

#[test]
fn signature_invalid() {
    let header = compute_signature(BODY, SECRET);
    let mut changed = BODY.to_vec();
    changed.push(b' ');
    assert!(!verify_signature(&changed, Some(&header), SECRET));
    assert!(!verify_signature(BODY, Some(&header), "other"));
    assert!(!verify_signature(BODY, None, SECRET));
    assert!(!verify_signature(BODY, Some(""), SECRET));
    assert!(!verify_signature(
        BODY,
        Some(header.trim_start_matches("sha256=")),
        SECRET
    ));
    assert!(!verify_signature(BODY, Some(&header), ""));
}
