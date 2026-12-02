# Source logos

The marks in `assets/source_logos/` identify the provider a market's data comes from, in the symbol
picker, on chart cards and in watchlists. Each belongs to its owner and stands for that owner only:
Binance, Coinbase, OKX, Kraken, Bybit, Gate.io, MEXC, Bitvavo, CoinGecko, CoinMarketCap, DEXScreener, Alpaca, Polymarket, Kalshi and PYPSX. They are
not licensed under the application's GPL-3.0-only terms.

A new provider adds its mark here (one file named after the provider, `.svg` where the owner publishes one),
an arm in `ui::kit::source_logo::source`, and a line in this list. The OKX, Kraken, Bybit, Gate.io,
MEXC and Bitvavo files redraw the owners' marks as vectors. `pypsx.svg` is a stand-in drawn for the
app, not PYPSX's published mark; replace it when the owner's artwork is to hand.
