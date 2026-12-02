use crate::service::keychain::api_keys::{
    self, AlpacaCredentialsStore, CoinMarketCapKeyStore, OandaCredentialsStore,
    PypsxCredentialsStore,
};
use degenview_market::ports::credentials::Credentials;
use degenview_market_core::market::oanda::OandaCredentials;

/// The keys saved in Settings (the Keychain, or memory when it is turned off), else the
/// environment: `service::keychain::api_keys` holds the rules and the order. Each venue is asked
/// of its own store.
pub struct KeychainCredentials<'a> {
    alpaca: &'a AlpacaCredentialsStore,
    oanda: &'a OandaCredentialsStore,
    pypsx: &'a PypsxCredentialsStore,
    cmc: &'a CoinMarketCapKeyStore,
    env: fn(&str) -> Option<String>,
}

impl KeychainCredentials<'static> {
    /// The app's stores and its process environment.
    pub fn app() -> Self {
        Self::over(
            AlpacaCredentialsStore::shared(),
            OandaCredentialsStore::shared(),
            PypsxCredentialsStore::shared(),
            CoinMarketCapKeyStore::shared(),
            |name| std::env::var(name).ok(),
        )
    }
}

impl<'a> KeychainCredentials<'a> {
    pub fn over(
        alpaca: &'a AlpacaCredentialsStore,
        oanda: &'a OandaCredentialsStore,
        pypsx: &'a PypsxCredentialsStore,
        cmc: &'a CoinMarketCapKeyStore,
        env: fn(&str) -> Option<String>,
    ) -> Self {
        Self {
            alpaca,
            oanda,
            pypsx,
            cmc,
            env,
        }
    }
}

impl Credentials for KeychainCredentials<'_> {
    fn alpaca(&self) -> Option<(String, String)> {
        api_keys::alpaca_credentials_with(self.alpaca, &self.env)
    }

    fn oanda(&self) -> Option<OandaCredentials> {
        api_keys::oanda_credentials_with(self.oanda, &self.env)
    }

    fn pypsx(&self) -> Option<(String, String)> {
        api_keys::pypsx_credentials_with(self.pypsx, &self.env)
    }

    fn cmc(&self) -> Option<String> {
        api_keys::cmc_api_key_with(self.cmc, &self.env)
    }
}
