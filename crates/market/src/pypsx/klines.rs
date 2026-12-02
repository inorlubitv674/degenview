//! PYPSX candles: daily bars from `/historical/{symbol}` (adjusted for splits, bonus shares,
//! rights and dividends, back to 1998-06-30) and 1-minute bars from
//! `/api/v1/market/historical-intraday` (from 2025-10-20). Other lengths fold from those.

use super::wire::MARKET_STATUSES;
use super::{BASE_URL, Pypsx};
use crate::candles::plan;
use crate::error::{ErrorKind, ProviderError};
use crate::ports::http::Request;
use crate::venue::candles::{CandleRequest, CandleSource, Span};
use degenview_market_core::calendar::{civil_from_days, parse_iso8601, parse_timestamp};
use degenview_market_core::{DataSource, Kline, TimeUnit, Timeframe};
use serde_json::Value;

const DAY_MS: i64 = 86_400_000;

/// 1998-06-30: the start of PYPSX's adjusted daily history.
const EARLIEST_MS: i64 = 898_560_000_000;

/// The most bars one request returns.
const MAX_BARS: usize = 5_000;

/// How much wall-clock time a bar's worth of data spans on average. PSX trades about 6 of 24
/// hours, five days of seven, so intraday bars are far apart in time.
fn gap_factor(timeframe: Timeframe) -> f64 {
    match timeframe.unit() {
        TimeUnit::Second | TimeUnit::Minute | TimeUnit::Hour => 6.0,
        _ => 2.0,
    }
}

/// The shortest window worth asking for: a long weekend or a holiday holds no intraday bar,
/// and a request for the newest few bars must still reach the last session.
fn min_lookback_ms(timeframe: Timeframe) -> i64 {
    if timeframe.is_intraday() {
        7 * DAY_MS
    } else {
        0
    }
}

/// Where a request for the newest `requested` bars of `timeframe` starts looking: far enough
/// back to hold them through the gaps between sessions, and never before PYPSX's data begins.
fn lookback_start_ms(timeframe: Timeframe, requested: i64, now_ms: i64) -> i64 {
    let span =
        (timeframe.nominal_ms() as f64 * requested.max(1) as f64 * gap_factor(timeframe)) as i64;
    (now_ms - span.max(min_lookback_ms(timeframe))).max(EARLIEST_MS)
}

/// A `YYYY-MM-DD` date for a daily request.
fn date_of(epoch_ms: i64) -> String {
    let (year, month, day) = civil_from_days(epoch_ms.div_euclid(DAY_MS));
    format!("{year:04}-{month:02}-{day:02}")
}

impl CandleSource for Pypsx {
    fn fetch_candles(&self, request: &CandleRequest<'_>) -> Result<Vec<Kline>, ProviderError> {
        let CandleRequest {
            symbol,
            timeframe,
            span,
        } = *request;
        let plan = plan(DataSource::Pypsx, timeframe)?;
        let requested = plan.base_count(span.count()).min(MAX_BARS);
        match span {
            Span::Latest(_) => {
                let since = lookback_start_ms(plan.base(), requested as i64, self.clock.now_ms());
                let bars = self.fetch_bars(symbol.as_str(), plan.base(), since, None, requested)?;
                Ok(plan.shape_since(bars, requested, since, span.count()))
            }
            Span::Between {
                start_ms,
                end_ms,
                max,
            } => {
                let start = start_ms.max(EARLIEST_MS);
                let bars: Vec<Kline> = self
                    .fetch_bars(symbol.as_str(), plan.base(), start, Some(end_ms), requested)?
                    .into_iter()
                    .filter(|bar| bar.open_time < end_ms)
                    .collect();
                Ok(plan.shape_since(bars, requested, start, max))
            }
        }
    }
}

impl Pypsx {
    /// The newest `limit` bars of `bar` that open from `start_ms` to `end_ms` (or now), oldest
    /// first.
    fn fetch_bars(
        &self,
        symbol: &str,
        bar: Timeframe,
        start_ms: i64,
        end_ms: Option<i64>,
        limit: usize,
    ) -> Result<Vec<Kline>, ProviderError> {
        let (key, secret) = self.keys()?;
        let headers = self.headers(&key, &secret);
        let for_latest = end_ms.is_none();
        let end_ms = end_ms.unwrap_or_else(|| self.clock.now_ms());
        let url = if bar == Timeframe::DAY_1 {
            format!(
                "{BASE_URL}/historical/{symbol}?interval=1d&start={}&end={}&limit={}",
                date_of(start_ms),
                date_of(end_ms),
                limit.clamp(1, MAX_BARS)
            )
        } else {
            format!(
                "{BASE_URL}/api/v1/market/historical-intraday?symbol={symbol}&from={}&to={}&interval=1m",
                degenview_market_core::calendar::iso8601(start_ms),
                degenview_market_core::calendar::iso8601(end_ms)
            )
        };
        let body = self.http.fetch(
            DataSource::Pypsx,
            &Request::get(&url)
                .headers(&headers)
                .statuses(MARKET_STATUSES),
        )?;
        let mut bars = if bar == Timeframe::DAY_1 {
            parse_daily(&body)?
        } else {
            parse_intraday(&body)?
        };
        if bars.is_empty() && for_latest {
            return Err(ProviderError::new(
                DataSource::Pypsx,
                ErrorKind::NoData,
            ));
        }
        bars.sort_by_key(|candle| candle.open_time);
        Ok(bars)
    }
}

/// The rows of a PYPSX answer: a bare list, or one under `data`, `candles`, `bars` or
/// `historical`.
fn rows_of(value: &Value) -> &[Value] {
    if let Some(rows) = value.as_array() {
        return rows;
    }
    for key in ["data", "candles", "bars", "historical", "result"] {
        if let Some(rows) = value.get(key).and_then(Value::as_array) {
            return rows;
        }
    }
    &[]
}

/// A number a venue writes as a text or as a number.
fn number(value: Option<&Value>) -> Option<f64> {
    match value? {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.trim().parse().ok(),
        _ => None,
    }
}

/// An instant a venue writes as epoch milliseconds, epoch seconds, or an ISO date/time.
fn instant(value: Option<&Value>) -> Option<i64> {
    match value? {
        Value::Number(number) => {
            let millis = number.as_f64()?;
            // Seconds since the epoch are below 1e11; milliseconds are above.
            Some(if millis.abs() < 100_000_000_000.0 {
                (millis * 1_000.0) as i64
            } else {
                millis as i64
            })
        }
        Value::String(text) => parse_iso8601(text).or_else(|| parse_timestamp(text)),
        _ => None,
    }
}

/// `[{date, open, high, low, close, volume}]` from `/historical/{symbol}`.
fn parse_daily(body: &str) -> Result<Vec<Kline>, ProviderError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|error| ProviderError::malformed(DataSource::Pypsx, error))?;
    let mut out = Vec::new();
    for row in rows_of(&value) {
        let Some(open_time) = instant(row.get("date").or_else(|| row.get("datetime")).or_else(|| row.get("timestamp"))) else {
            continue;
        };
        let (Some(open), Some(high), Some(low), Some(close)) = (
            number(row.get("open")),
            number(row.get("high")),
            number(row.get("low")),
            number(row.get("close")),
        ) else {
            continue;
        };
        let volume = number(row.get("volume")).unwrap_or(0.0);
        out.push(Kline {
            open_time,
            close_time: open_time + DAY_MS - 1,
            open,
            high,
            low,
            close,
            volume,
        });
    }
    Ok(out)
}

/// `[{symbol, interval, candles: [[ts, o, h, l, c, v]]}]` from the historical-intraday
/// endpoint, or `[{timestamp, datetime, open, high, low, close, volume}]` from `/intraday`.
fn parse_intraday(body: &str) -> Result<Vec<Kline>, ProviderError> {
    let value: Value = serde_json::from_str(body)
        .map_err(|error| ProviderError::malformed(DataSource::Pypsx, error))?;
    let mut out = Vec::new();
    for row in rows_of(&value) {
        // The historical-intraday shape: one entry per symbol, its candles as arrays.
        if let Some(candles) = row.get("candles").and_then(Value::as_array) {
            for candle in candles {
                let parts = candle.as_array().map(Vec::as_slice).unwrap_or_default();
                if parts.len() < 5 {
                    continue;
                }
                let Some(open_time) = instant(parts.first()) else {
                    continue;
                };
                let (Some(open), Some(high), Some(low), Some(close)) = (
                    number(parts.get(1)),
                    number(parts.get(2)),
                    number(parts.get(3)),
                    number(parts.get(4)),
                ) else {
                    continue;
                };
                let volume = number(parts.get(5)).unwrap_or(0.0);
                out.push(Kline {
                    open_time,
                    close_time: open_time + 60_000 - 1,
                    open,
                    high,
                    low,
                    close,
                    volume,
                });
            }
            continue;
        }
        // The `/intraday` shape: one object per bar.
        let Some(open_time) = instant(
            row.get("timestamp")
                .or_else(|| row.get("datetime"))
                .or_else(|| row.get("date")),
        ) else {
            continue;
        };
        let (Some(open), Some(high), Some(low), Some(close)) = (
            number(row.get("open")),
            number(row.get("high")),
            number(row.get("low")),
            number(row.get("close")),
        ) else {
            continue;
        };
        let volume = number(row.get("volume")).unwrap_or(0.0);
        out.push(Kline {
            open_time,
            close_time: open_time + 60_000 - 1,
            open,
            high,
            low,
            close,
            volume,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pypsx::tests::{DAYS, KEY_HEADERS, headers_of, venue};
    use crate::ports::fakes::Rig;
    use crate::ports::http;
    use crate::venue::candles::{CandleRequest, CandleSource};
    use degenview_market_core::{Timeframe, VenueSymbol};

    fn symbol(text: &str) -> VenueSymbol {
        VenueSymbol::new(DataSource::Pypsx, text)
    }

    #[test]
    fn the_newest_daily_bars_are_one_request_signed_with_the_saved_keys() {
        let rig = Rig::new();
        rig.http.on("/historical/OGDC", DAYS);
        let bars = venue(&rig)
            .fetch_candles(&CandleRequest::latest(&symbol("ogdc"), Timeframe::DAY_1, 3))
            .expect("bars");
        let sent = rig.http.sent();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].url.starts_with("https://paper-api.pypsx.com/historical/OGDC?"));
        assert!(sent[0].url.contains("interval=1d"));
        assert_eq!(headers_of(&sent[0]), KEY_HEADERS);
        assert_eq!(sent[0].retry, http::Retry::Transient);
        assert_eq!(bars.len(), 3);
        assert!(
            bars.windows(2)
                .all(|pair| pair[0].open_time < pair[1].open_time)
        );
        assert_eq!(rig.credentials.pypsx_lookups(), 1);
    }

    #[test]
    fn a_range_names_both_ends_and_keeps_what_opens_inside_it() {
        let rig = Rig::new();
        rig.http.on("/historical/OGDC", DAYS);
        let (start, end) = (day_ms(2026, 11, 10), day_ms(2026, 11, 13));
        let bars = venue(&rig)
            .fetch_candles(&CandleRequest::between(
                &symbol("OGDC"),
                Timeframe::DAY_1,
                start,
                end,
                10,
            ))
            .expect("bars");
        let url = rig.http.urls().remove(0);
        assert!(url.contains("start=2026-11-10"), "{url}");
        assert!(url.contains("end=2026-11-13"), "{url}");
        assert_eq!(bars.len(), 2);
    }

    #[test]
    fn intraday_bars_come_from_the_historical_intraday_endpoint() {
        let rig = Rig::new();
        rig.http.on(
            "historical-intraday",
            r#"[{"symbol":"OGDC","interval":"1m","candles":[[1794835200000,10,11,9,10.5,100],[1794835260000,10.5,12,10,11,200]]}]"#,
        );
        let bars = venue(&rig)
            .fetch_candles(&CandleRequest::latest(
                &symbol("OGDC"),
                Timeframe::MINUTE_1,
                2,
            ))
            .expect("bars");
        let sent = rig.http.sent();
        assert_eq!(sent.len(), 1);
        assert!(sent[0].url.contains("historical-intraday?symbol=OGDC"));
        assert!(sent[0].url.contains("interval=1m"));
        assert_eq!(bars.len(), 2);
        assert_eq!(bars[0].open, 10.0);
        assert_eq!(bars[1].close, 11.0);
    }

    #[test]
    fn what_pypsx_refuses_is_told_by_kind() {
        let kind_of = |status| {
            let rig = Rig::new();
            rig.http.fail("/historical/", http::Error::Status(status));
            venue(&rig)
                .fetch_candles(&CandleRequest::latest(&symbol("OGDC"), Timeframe::DAY_1, 3))
                .unwrap_err()
                .kind
        };
        assert_eq!(kind_of(404), ErrorKind::UnknownSymbol);
        assert_eq!(kind_of(401), ErrorKind::Unauthorized);
        assert_eq!(kind_of(403), ErrorKind::Unauthorized);
        assert_eq!(kind_of(429), ErrorKind::RateLimited);
    }

    #[test]
    fn daily_rows_parse_from_a_bare_list_and_from_an_envelope() {
        let bare = parse_daily(DAYS).unwrap();
        assert_eq!(bare.len(), 3);
        assert_eq!(bare[0].open_time, day_ms(2026, 11, 11));
        let enveloped = parse_daily(&format!(r#"{{"data":{DAYS}}}"#)).unwrap();
        assert_eq!(enveloped.len(), 3);
    }

    #[test]
    fn intraday_rows_parse_from_the_intraday_shape() {
        let body = r#"[{"timestamp":1794835200000,"open":1,"high":2,"low":0.5,"close":1.5,"volume":10}]"#;
        let bars = parse_intraday(body).unwrap();
        assert_eq!(bars.len(), 1);
        assert_eq!(bars[0].close_time, bars[0].open_time + 60_000 - 1);
    }

    fn day_ms(year: i64, month: i64, day: i64) -> i64 {
        degenview_market_core::calendar::days_from_civil(year, month, day) * DAY_MS
    }
}
