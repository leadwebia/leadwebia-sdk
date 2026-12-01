//! Optional integration tests against production.
//!
//! Skipped (they pass without doing anything) unless LEADWEBIA_API_KEY is set,
//! in the environment or in the git-ignored sdk/.env.test. Read-only calls, plus
//! ONE search of at most LEADWEBIA_LIVE_SPEND leads (max 5) when that is set.
//! Never prints the key.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use leadwebia::*;

fn load_env_file() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../.env.test");
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    for line in text.lines().map(str::trim) {
        if line.starts_with('#') {
            continue;
        }
        if let Some((name, value)) = line.split_once('=') {
            let name = name.trim();
            if std::env::var_os(name).is_none() {
                std::env::set_var(name, value.trim().trim_matches(|c| c == '"' || c == '\''));
            }
        }
    }
}

fn base_url() -> String {
    std::env::var("LEADWEBIA_BASE_URL").unwrap_or_else(|_| DEFAULT_BASE_URL.to_string())
}

fn live_client() -> Option<Client> {
    load_env_file();
    if std::env::var("LEADWEBIA_API_KEY").map(|k| k.is_empty()).unwrap_or(true) {
        eprintln!("skipped: set LEADWEBIA_API_KEY (or sdk/.env.test) to run against production");
        return None;
    }
    Some(Client::builder().base_url(base_url()).build().unwrap())
}

#[test]
fn live_me_and_bad_key() {
    let Some(c) = live_client() else { return };
    let me = c.me().unwrap();
    assert!(!me.plan.is_empty());
    let bad = Client::builder()
        .api_key("lw_live_invalid")
        .base_url(base_url())
        .max_retries(0)
        .build()
        .unwrap();
    let e = bad.me().unwrap_err();
    assert_eq!(
        (e.kind, e.code.as_deref()),
        (ErrorKind::Authentication, Some("invalid_api_key"))
    );
}

#[test]
fn live_reads() {
    let Some(c) = live_client() else { return };
    let areas = c.locations("Austin", Some("TX"), None).unwrap();
    assert!(!areas.data[0].area_id.is_empty());
    c.searches()
        .list(&SearchListParams {
            limit: Some(1),
            ..Default::default()
        })
        .unwrap();
    c.leads()
        .list(&LeadListParams {
            limit: Some(1),
            ..Default::default()
        })
        .unwrap();
    c.lead_statuses().unwrap();
    let feed = c.leads().feed("now", &Default::default()).unwrap();
    assert!(feed.next_cursor.is_some());
    let site = c.tools().website_check("example.com", false).unwrap();
    assert!(site.url.contains("example.com"));
}

#[test]
fn live_one_small_search() {
    let Some(c) = live_client() else { return };
    let spend: u32 = std::env::var("LEADWEBIA_LIVE_SPEND")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(0)
        .min(5);
    if spend == 0 {
        eprintln!("skipped: set LEADWEBIA_LIVE_SPEND=1..5 to run one real search (spends credits)");
        return;
    }
    let area = c.locations("Austin", Some("TX"), None).unwrap().data.remove(0).area_id;
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos();
    let params = CreateSearch {
        idempotency_key: Some(format!("sdk-rust-live-{nanos}")),
        ..CreateSearch::new(["plumber"], [area], spend)
    };
    let search = c.searches().create(&params).unwrap();
    let again = c.searches().create(&params).unwrap();
    assert_eq!(search.search_id, again.search_id); // no second charge
    let opts = WaitOptions {
        poll_interval: Duration::from_secs(15),
        timeout: Duration::from_secs(900),
    };
    let done = c.searches().wait(search.search_id, opts).unwrap();
    assert!(done.status == "delivered" || done.status == "completed");
    let page = c
        .leads()
        .list(&LeadListParams {
            search_id: Some(search.search_id),
            limit: Some(25),
            ..Default::default()
        })
        .unwrap();
    assert!(page.data.len() <= spend as usize);
    assert!(done.credits_charged.unwrap_or(0) <= spend as i64);
}
