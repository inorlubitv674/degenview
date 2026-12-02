//! PYPSX's market data API for Pakistan Stock Exchange equities: bars, the symbol list for
//! search, and snapshots for watchlist prices. All need the saved paper keys.
//!
//! Its concerns are beside this file: `klines` (daily and intraday bars), `catalog` (the symbol
//! list and the search over it), `wire` (the saved keys and what the statuses mean) and `quotes`
//! (watchlist prices).

mod catalog;
mod klines;
mod quotes;
#[cfg(test)]
mod tests;
mod wire;

use self::catalog::Symbol;
use super::catalog::Catalog;
use super::ports::clock::Clock;
use super::ports::context::MarketContext;
use super::ports::credentials::Credentials;
use super::ports::http::Http;
use super::venue::Venue;
use super::venue::candles::Candles;
use super::venue::info::{Caching, VenueInfo};
use super::venue::quotes::QuoteSource;
use super::venue::search::SymbolSearch;
use degenview_market_core::{DataSource, Listing};
use std::sync::Arc;

pub(super) const BASE_URL: &str = "https://paper-api.pypsx.com";

pub struct Pypsx {
    http: Arc<dyn Http>,
    clock: Arc<dyn Clock>,
    credentials: Arc<dyn Credentials>,
    /// Every PSX symbol, downloaded at most once a day.
    catalog: Catalog<Symbol>,
}

impl Pypsx {
    pub fn new(context: &MarketContext) -> Self {
        Self {
            http: context.http.clone(),
            clock: context.clock.clone(),
            credentials: context.credentials.clone(),
            catalog: Catalog::new(
                Listing::spot(DataSource::Pypsx),
                "catalog_pypsx",
                context,
            ),
        }
    }
}

static INFO: VenueInfo = VenueInfo {
    id: DataSource::Pypsx,
    caching: Caching::Never,
    pace: None,
};

impl Venue for Pypsx {
    fn info(&self) -> &'static VenueInfo {
        &INFO
    }

    fn candles(&self) -> Candles<'_> {
        Candles::Ranged(self)
    }

    fn search(&self) -> &dyn SymbolSearch {
        self
    }

    fn quotes(&self) -> Option<&dyn QuoteSource> {
        Some(self)
    }
}
