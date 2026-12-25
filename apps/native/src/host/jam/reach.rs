//! Whether a new address from Cloudflare leads here, seen from outside.
//!
//! This computer is told an address some seconds before the rest of the world knows it. Whoever opens it in
//! between hears that there is no such place, and that answer is remembered: for up to a minute by the name servers
//! on the way, and for half a minute by Cloudflare itself. So a link that is shown too early fails for a guest who
//! is quick, and goes on failing when everything has long been in place.
//!
//! Measured on 25 December 2026, in seconds after the connection stood. Cloudflare's name service, asked for the
//! first time after 5 or 8, mostly did not know the name, and said so for up to another minute; after 10 or 12 it
//! did. Asked for the page after 1 or 3, Cloudflare refused for another 30; after 5 or more it had it at once.
//! Our own question can do that harm as well as a guest's, so [`super::tunnel`] waits before the first one. And the
//! name servers of this computer and its home network, which a phone in the same room uses too, are never asked:
//! the question goes to Cloudflare's own.

use reqwest::{redirect, Client, Url};
use serde_json::Value;
use std::{
    future::Future,
    net::{IpAddr, SocketAddr},
    pin::Pin,
    time::Duration,
};

/// Whether an address, `https://some-words.trycloudflare.com`, works for others by now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Found {
    Works,
    NotYet,
    /// The question itself does not get through from here. Some networks keep others from asking a name server of
    /// their own choice, and yet let the tunnel through.
    CannotAsk,
}

pub type Answer = Pin<Box<dyn Future<Output = Found> + Send>>;

/// Cloudflare's name server, asked over HTTPS.
const NAMES: &str = "https://cloudflare-dns.com/dns-query";
/// For one question.
const PATIENCE: Duration = Duration::from_secs(8);

/// Ask for the page at `address` the way a guest will.
pub fn from_outside(address: String) -> Answer {
    Box::pin(async move { look(&address).await.unwrap_or(Found::CannotAsk) })
}

async fn look(address: &str) -> Option<Found> {
    let address = Url::parse(address).ok()?;
    let name = address.host_str()?;
    let mut question = Url::parse(NAMES).ok()?;
    question
        .query_pairs_mut()
        .append_pair("name", name)
        .append_pair("type", "A");
    let asking = Client::builder().timeout(PATIENCE).build().ok()?;
    let answer = asking
        .get(question)
        .header("accept", "application/dns-json")
        .send()
        .await
        .ok()?;
    let places = places(&answer.text().await.ok()?)?;
    if places.is_empty() {
        return Some(Found::NotYet);
    }
    let guest = Client::builder()
        .timeout(PATIENCE)
        .redirect(redirect::Policy::none())
        .resolve_to_addrs(name, &places)
        .build()
        .ok()?;
    let page = guest.get(address).send().await;
    Some(match page {
        Ok(page) if page.status().is_success() => Found::Works,
        _ => Found::NotYet,
    })
}

/// The addresses in a name server's answer, or nothing if this is no such answer. The port is the usual one of the
/// page.
fn places(answer: &str) -> Option<Vec<SocketAddr>> {
    let answer: Value = serde_json::from_str(answer).ok()?;
    answer["Status"].as_u64()?;
    let found = answer["Answer"].as_array().into_iter().flatten();
    let ips = found.filter_map(|a| a["data"].as_str()?.parse::<IpAddr>().ok());
    Some(ips.map(|ip| SocketAddr::new(ip, 0)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_found_in_the_answer_of_a_name_server() {
        let known = r#"{"Status":0,"Question":[{"name":"a.trycloudflare.com","type":1}],"Answer":[
            {"name":"a.trycloudflare.com","type":5,"TTL":300,"data":"b.example.org."},
            {"name":"a.trycloudflare.com","type":1,"TTL":300,"data":"192.0.2.7"},
            {"name":"a.trycloudflare.com","type":1,"TTL":300,"data":"192.0.2.8"}]}"#;
        let found = places(known).unwrap();
        let ips: Vec<String> = found.iter().map(|p| p.ip().to_string()).collect();
        assert_eq!(ips, ["192.0.2.7", "192.0.2.8"]);
        assert_eq!(places(r#"{"Status":3,"Authority":[]}"#), Some(vec![]));
        // What the filter of a network puts in its place.
        for other in ["<html>blocked</html>", "", "{}"] {
            assert_eq!(places(other), None, "{other}");
        }
    }
}
