//! What PYPSX is asked with and answers in: the saved paper keys, and what the HTTP statuses of
//! each kind of request mean (bars and snapshots, the symbol list and the account).

use super::{BASE_URL, Pypsx};
use crate::error::{ErrorKind, ProviderError, Statuses};
use crate::ports::http::{Request, Retry};
use degenview_market_core::DataSource;

impl Pypsx {
    /// The saved key id and secret.
    pub(super) fn keys(&self) -> Result<(String, String), ProviderError> {
        self.credentials.pypsx().ok_or(ProviderError::new(
            DataSource::Pypsx,
            ErrorKind::MissingKey,
        ))
    }

    /// The headers every PYPSX request carries: the paper keys, and the trading mode the SDK
    /// sends (`x-trading-mode: paper`).
    pub(super) fn headers<'a>(
        &'a self,
        key: &'a str,
        secret: &'a str,
    ) -> [(&'a str, &'a str); 3] {
        [
            ("PYPSX-API-KEY-ID", key),
            ("PYPSX-API-SECRET-KEY", secret),
            ("x-trading-mode", "paper"),
        ]
    }
}

/// What the statuses of a request that names symbols mean at PYPSX (bars, snapshots): a 404
/// names a symbol it does not know, a 401 or 403 refuses the keys.
pub(crate) const MARKET_STATUSES: Statuses = &[
    (404, ErrorKind::UnknownSymbol),
    (401, ErrorKind::Unauthorized),
    (403, ErrorKind::Unauthorized),
];

/// A request that names no symbol (the symbol list, Test Connection): a 401 or 403 refuses the
/// keys and a 404 says nothing about any market.
pub(super) const ACCOUNT_STATUSES: Statuses = &[
    (401, ErrorKind::Unauthorized),
    (403, ErrorKind::Unauthorized),
];

impl Pypsx {
    /// Settings ▸ PYPSX ▸ Test Connection: the symbol list, asked for with the given keys (the
    /// ones typed in the fields, saved or not), which is what PSX charts need the keys for.
    pub fn test_connection(&self, key_id: &str, secret_key: &str) -> Result<(), ProviderError> {
        let url = format!("{BASE_URL}/symbols");
        let headers = [
            ("PYPSX-API-KEY-ID", key_id.trim()),
            ("PYPSX-API-SECRET-KEY", secret_key.trim()),
            ("x-trading-mode", "paper"),
        ];
        self.http
            .fetch(
                DataSource::Pypsx,
                &Request::get(&url)
                    .headers(&headers)
                    .retry(Retry::Never)
                    .statuses(ACCOUNT_STATUSES),
            )
            .map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ports::fakes::Rig;
    use crate::ports::http;

    #[test]
    fn a_connection_test_sends_the_keys_it_is_given_trimmed_and_asks_once() {
        let rig = Rig::new();
        rig.http.on("/symbols", "[]");
        Pypsx::new(&rig.context())
            .test_connection(" key-id ", " secret\n")
            .expect("a connection");
        let sent = rig.http.sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].url, "https://paper-api.pypsx.com/symbols");
        assert_eq!(
            sent[0].headers,
            vec![
                ("PYPSX-API-KEY-ID".to_owned(), "key-id".to_owned()),
                ("PYPSX-API-SECRET-KEY".to_owned(), "secret".to_owned()),
                ("x-trading-mode".to_owned(), "paper".to_owned()),
            ]
        );
        assert_eq!(sent[0].retry, http::Retry::Never);
        assert_eq!(rig.credentials.pypsx_lookups(), 0);
    }

    fn status_means(statuses: Statuses, code: u16) -> ErrorKind {
        use crate::ports::http::Error;
        ProviderError::http_with(DataSource::Pypsx, statuses, Error::Status(code)).kind
    }

    #[test]
    fn a_404_names_an_unknown_symbol_only_where_one_was_asked_for() {
        assert_eq!(status_means(MARKET_STATUSES, 404), ErrorKind::UnknownSymbol);
        assert_eq!(status_means(MARKET_STATUSES, 401), ErrorKind::Unauthorized);
        assert_eq!(status_means(MARKET_STATUSES, 403), ErrorKind::Unauthorized);
        // The symbol list and Test Connection name none.
        assert_eq!(
            status_means(ACCOUNT_STATUSES, 404),
            ErrorKind::Transport(crate::ports::http::Error::Status(404))
        );
    }
}
