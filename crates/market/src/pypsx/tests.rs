//! What spans PYPSX's files: a venue with saved keys, and the keys it sends.

use super::Pypsx;
use crate::error::ErrorKind;
use crate::ports::fakes::Rig;
use crate::venue::candles::{CandleRequest, CandleSource};
use crate::venue::search::SymbolSearch;
use degenview_market_core::{DataSource, Timeframe, VenueSymbol};

pub(super) fn venue(rig: &Rig) -> Pypsx {
    rig.credentials.save_pypsx("key-id", "secret");
    Pypsx::new(&rig.context())
}

pub(super) const KEY_HEADERS: [(&str, &str); 3] = [
    ("PYPSX-API-KEY-ID", "key-id"),
    ("PYPSX-API-SECRET-KEY", "secret"),
    ("x-trading-mode", "paper"),
];

pub(super) fn headers_of(sent: &crate::ports::fakes::Sent) -> Vec<(&str, &str)> {
    sent.headers
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect()
}

/// Three daily bars, oldest first, as PYPSX answers `/historical/{symbol}`.
pub(super) const DAYS: &str = r#"[
    {"date":"2026-11-11","open":1,"high":2,"low":0.5,"close":1.5,"volume":10},
    {"date":"2026-11-12","open":2,"high":3,"low":1.5,"close":2.5,"volume":20},
    {"date":"2026-11-13","open":3,"high":4,"low":2.5,"close":3.5,"volume":30}
]"#;

#[test]
fn without_saved_keys_nothing_is_asked_and_the_key_is_what_is_missing() {
    let rig = Rig::new();
    let pypsx = Pypsx::new(&rig.context());
    assert_eq!(
        pypsx
            .fetch_candles(&CandleRequest::latest(&symbol("OGDC"), Timeframe::DAY_1, 3))
            .unwrap_err()
            .kind,
        ErrorKind::MissingKey
    );
    assert_eq!(
        pypsx.search_tickers("ogdc").unwrap_err().kind,
        ErrorKind::MissingKey
    );
    assert!(rig.http.urls().is_empty());
}

pub(super) fn symbol(text: &str) -> VenueSymbol {
    VenueSymbol::new(DataSource::Pypsx, text)
}
