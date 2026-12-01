//! Find plumbers without a website in a city and print their contacts.
//!
//! ```sh
//! LEADWEBIA_API_KEY=lw_live_... cargo run --example find_leads -- Austin TX plumber 10
//! ```
//!
//! Spends up to the last argument in credits (default 10).

use leadwebia::{Client, CreateSearch, LeadListParams, WaitOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let city = args.first().map(String::as_str).unwrap_or("Austin");
    let state = args.get(1).map(String::as_str);
    let niche = args.get(2).map(String::as_str).unwrap_or("plumber");
    let max_leads: u32 = args.get(3).and_then(|n| n.parse().ok()).unwrap_or(10);

    let client = Client::from_env()?;
    println!("Credits: {}", client.me()?.credits);

    let area = client.locations(city, state, None)?.data.remove(0);
    println!("Searching {niche} in {} ({} points)", area.name, area.points);

    let search = client.searches().create(&CreateSearch {
        only_without_website: true,
        ..CreateSearch::new([niche], [area.area_id], max_leads)
    })?;
    let search = client.searches().wait(search.search_id, WaitOptions::default())?;
    println!(
        "Search {} {}: {} businesses",
        search.search_id, search.status, search.delivered
    );

    let page = client.leads().list(&LeadListParams {
        search_id: Some(search.search_id),
        limit: Some(100),
        ..Default::default()
    })?;
    for lead in page.data {
        println!(
            "{:<40} {:<16} {}",
            lead.name.unwrap_or_default(),
            lead.phone.unwrap_or_default(),
            lead.emails.join(", ")
        );
    }
    Ok(())
}
