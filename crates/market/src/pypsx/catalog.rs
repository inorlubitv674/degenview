//! PYPSX's symbol list: every PSX symbol, and the search over it.

use super::wire::ACCOUNT_STATUSES;
use super::{BASE_URL, Pypsx};
use crate::catalog::search::WIDE_HITS;
use crate::error::ProviderError;
use crate::ports::http::Request;
use crate::venue::search::{Cut, Found, SearchResult, SymbolSearch};
use degenview_market_core::DataSource;
use serde::{Deserialize, Serialize};
use serde_json::Value;

impl SymbolSearch for Pypsx {
    fn search_tickers(&self, query: &str) -> Result<Found, ProviderError> {
        // Credentials first: with none saved, a cached list must not make search seem available.
        let (key, secret) = self.keys()?;
        let symbols = self.catalog.get(|| self.download_symbols(&key, &secret))?;

        let needle = query.trim().to_uppercase();
        let results: Vec<SearchResult> = symbols
            .iter()
            .filter(|symbol| {
                symbol.symbol.to_uppercase().contains(&needle)
                    || symbol
                        .name
                        .as_deref()
                        .is_some_and(|name| name.to_uppercase().contains(&needle))
            })
            .map(|symbol| {
                let label = match &symbol.name {
                    Some(name) if !name.trim().is_empty() => format!(
                        "{}{}",
                        symbol.symbol,
                        crate::venue::search::NAME_SEPARATOR,
                        name.trim()
                    ),
                    _ => symbol.symbol.clone(),
                };
                SearchResult::new(
                    degenview_market_core::DataSource::Pypsx,
                    label,
                    symbol.symbol.clone(),
                )
            })
            .collect();
        Ok(Found::ranked(results, needle, Cut::First(WIDE_HITS)))
    }
}

/// One PSX symbol from `/symbols`: all the search needs of it.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub(super) struct Symbol {
    symbol: String,
    #[serde(default)]
    name: Option<String>,
}

impl Pypsx {
    fn download_symbols(&self, key: &str, secret: &str) -> Result<Vec<Symbol>, ProviderError> {
        let url = format!("{BASE_URL}/symbols");
        let headers = self.headers(key, secret);
        let body = self.http.fetch(
            DataSource::Pypsx,
            &Request::get(&url)
                .headers(&headers)
                .max_body_bytes(8 * 1024 * 1024)
                .statuses(ACCOUNT_STATUSES),
        )?;
        parse_symbols(&body)
    }
}

fn parse_symbols(body: &str) -> Result<Vec<Symbol>, ProviderError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|error| ProviderError::malformed(DataSource::Pypsx, error))?;
    let rows: &[Value] = if let Some(rows) = value.as_array() {
        rows
    } else if let Some(rows) = value
        .get("symbols")
        .or_else(|| value.get("data"))
        .and_then(Value::as_array)
    {
        rows
    } else {
        &[]
    };
    Ok(rows
        .iter()
        .filter_map(|row| match row {
            Value::String(symbol) => Some(Symbol {
                symbol: symbol.clone(),
                name: None,
            }),
            Value::Object(_) => Some(Symbol {
                symbol: row.get("symbol")?.as_str()?.to_owned(),
                name: row
                    .get("name")
                    .or_else(|| row.get("company"))
                    .and_then(Value::as_str)
                    .map(str::to_owned),
            }),
            _ => None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::fakes::Rig;
    use crate::pypsx::tests::{KEY_HEADERS, headers_of, venue};
    use crate::venue::search::{Cut, Order};

    #[test]
    fn the_symbol_list_is_downloaded_once_a_day_with_the_keys() {
        let rig = Rig::new();
        rig.http.on(
            "/symbols",
            r#"["OGDC","HBL",{"symbol":"SYS","name":"Systems Limited"}]"#,
        );
        let found = venue(&rig).search_tickers("ogdc").expect("hits").hits;
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].full_symbol, "OGDC");
        venue(&rig).search_tickers("systems").expect("hits");
        let sent = rig.http.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].url, "https://paper-api.pypsx.com/symbols");
        assert_eq!(headers_of(&sent[0]), KEY_HEADERS);
    }

    #[test]
    fn its_hits_are_for_the_app_to_rank_and_cut_to_thirty() {
        let rig = Rig::new();
        rig.http.on("/symbols", r#"["OGDC","HBL","SYS"]"#);
        let found = venue(&rig).search_tickers("  o ").expect("hits");
        assert_eq!(found.order, Order::ranked("O"));
        assert_eq!(found.cut, Cut::First(WIDE_HITS));
    }

    #[test]
    fn an_envelope_and_bare_strings_parse() {
        let symbols = parse_symbols(r#"{"symbols":["OGDC"]}"#).expect("symbols");
        assert_eq!(symbols.len(), 1);
        assert!(parse_symbols("[").is_err());
    }
}
