//! PYPSX's prices for a watchlist. `/market/snapshot/{symbol}` answers one symbol per request,
//! signed with the user's paper keys.

use super::wire::MARKET_STATUSES;
use super::{BASE_URL, Pypsx};
use crate::error::ProviderError;
use crate::ports::http::{Request, Retry};
use crate::venue::quotes::{Fetched, Outcome, QuoteRequest, QuoteSource};
use crate::venue::ticker::{json, number};
use degenview_market_core::DataSource;
use degenview_market_core::exchange::Market;
use degenview_market_core::market::quote::{SourceQuote, VolumeKind};
use serde_json::Value;
use std::collections::HashMap;

impl QuoteSource for Pypsx {
    fn batch_size(&self, _: Market) -> usize {
        10
    }

    fn fetch_quotes(&self, _: Market, requests: &[QuoteRequest]) -> Result<Fetched, ProviderError> {
        let (key, secret) = self.keys()?;
        let headers = self.headers(&key, &secret);
        let mut quotes = HashMap::new();
        let mut failed = Vec::new();
        for request in requests {
            let symbol = request.symbol.as_str();
            let url = format!("{BASE_URL}/market/snapshot/{symbol}");
            // The caller owns backoff: a refused round is not asked again.
            let body = self.http.fetch(
                DataSource::Pypsx,
                &Request::get(&url)
                    .headers(&headers)
                    .retry(Retry::Never)
                    .statuses(MARKET_STATUSES),
            );
            match body.and_then(|body| parse(&body, symbol)) {
                Ok(Some(quote)) => {
                    quotes.insert(symbol.to_owned(), quote);
                }
                Ok(None) => {}
                Err(error) => {
                    failed.push((vec![symbol.to_owned()], error));
                }
            }
        }
        Ok(Fetched {
            outcome: Outcome {
                quotes,
                failed,
                ..Outcome::default()
            },
            background: None,
        })
    }
}

/// `/market/snapshot/{symbol}`: the latest price, its change from the previous close, and the
/// day's volume.
fn parse(body: &str, symbol: &str) -> Result<Option<SourceQuote>, ProviderError> {
    let value = json(DataSource::Pypsx, body)?;
    let snapshot = value.get("data").unwrap_or(&value);
    let price = number(snapshot.get("current"))
        .or_else(|| number(snapshot.get("price")))
        .filter(|price| *price > 0.0)?;
    let change = number(snapshot.get("change"));
    let change_pct = number(snapshot.get("change_pct"))
        .or_else(|| number(snapshot.get("change_percent")));
    let previous_day_price = change
        .map(|change| price - change)
        .or_else(|| {
            change_pct
                .filter(|percent| *percent > -100.0)
                .map(|percent| price / (1.0 + percent / 100.0))
        });
    let volume = number(snapshot.get("volume"));
    let timestamp_ms = number(snapshot.get("timestamp_ms"))
        .map(|millis| millis as i64)
        .or_else(|| {
            number(snapshot.get("timestamp")).map(|millis| {
                if millis.abs() < 100_000_000_000.0 {
                    (millis * 1_000.0) as i64
                } else {
                    millis as i64
                }
            })
        });
    let _ = symbol;
    Ok(Some(SourceQuote {
        price,
        previous_day_price,
        volume_24h: volume,
        volume_kind: volume.map(|_| VolumeKind::Shares),
        timestamp_ms,
        extended: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ErrorKind;
    use crate::ports::fakes::Rig;
    use crate::ports::http::Error;
    use crate::venue::quotes::Outcome;

    const SNAPSHOT: &str = r#"{"symbol":"OGDC","current":245.5,"change":2.5,"change_pct":1.03,"volume":1234567,"timestamp_ms":1794835200000}"#;

    fn fetch(rig: &Rig) -> Result<Outcome, ProviderError> {
        Pypsx::new(&rig.context())
            .fetch_quotes(
                Market::Spot,
                &[QuoteRequest::plain(DataSource::Pypsx, "ogdc")],
            )
            .map(|fetched| fetched.outcome)
    }

    #[test]
    fn a_round_is_one_signed_request_per_symbol() {
        let rig = Rig::new();
        rig.credentials.save_pypsx("key-id", "secret");
        rig.http.on("/market/snapshot/OGDC", SNAPSHOT);
        let outcome = fetch(&rig).expect("priced");
        assert_eq!(outcome.quotes["OGDC"].price, 245.5);
        assert_eq!(
            outcome.quotes["OGDC"].previous_day_price,
            Some(243.0)
        );
        let sent = rig.http.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0].url,
            "https://paper-api.pypsx.com/market/snapshot/OGDC"
        );
        assert_eq!(rig.credentials.pypsx_lookups(), 1);
    }

    #[test]
    fn without_keys_nothing_is_asked() {
        let rig = Rig::new();
        assert_eq!(fetch(&rig).unwrap_err().kind, ErrorKind::MissingKey);
        assert!(rig.http.sent().is_empty());
    }

    #[test]
    fn a_404_names_an_unknown_symbol_and_the_keys_are_the_source() {
        // A refused symbol is one request's failure: the round keeps its other prices and
        // reports this one in `failed`, with the kind saying whose fault it is.
        let kind = |status: u16| {
            let rig = Rig::new();
            rig.credentials.save_pypsx("key-id", "secret");
            rig.http.fail("/market/snapshot/", Error::Status(status));
            let outcome = fetch(&rig).expect("the round itself answers");
            assert!(outcome.quotes.is_empty());
            outcome.failed[0].1.kind.clone()
        };
        assert_eq!(kind(404), ErrorKind::UnknownSymbol);
        assert_eq!(kind(401), ErrorKind::Unauthorized);
        assert_eq!(kind(403), ErrorKind::Unauthorized);
    }

    #[test]
    fn a_change_percent_without_a_change_gives_the_reference() {
        let body = r#"{"current":100,"change_pct":25}"#;
        let quote = parse(body, "OGDC").unwrap().unwrap();
        assert_eq!(quote.previous_day_price, Some(80.0));
    }
}
