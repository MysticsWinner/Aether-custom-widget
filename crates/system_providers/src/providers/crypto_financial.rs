//! Real-Time Financial & Cryptocurrency Market Telemetry Provider
//!
//! Tracks multi-asset cryptocurrency prices (BTC, ETH, SOL), equity indices (S&P 500),
//! and commodities with historical sparklines and technical indicators (RSI-14, EMA-20).

use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fmt::Debug;

/// Market telemetry snapshot for a financial asset.
/// Values remain zeroed with `is_live: false` until a real quote is supplied via `update_price`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CryptoAssetTelemetry {
    pub symbol: String,
    pub name: String,
    pub price_usd: f64,
    pub change_24h_pct: f32,
    pub high_24h_usd: f64,
    pub low_24h_usd: f64,
    pub sparkline_7d: Vec<f32>,
    pub rsi_14: f32,
    pub ema_20: f64,
    pub last_updated_ms: u64,
    pub is_live: bool,
}

impl Default for CryptoAssetTelemetry {
    fn default() -> Self {
        Self {
            symbol: String::new(),
            name: String::new(),
            price_usd: 0.0,
            change_24h_pct: 0.0,
            high_24h_usd: 0.0,
            low_24h_usd: 0.0,
            sparkline_7d: Vec::new(),
            rsi_14: 50.0,
            ema_20: 0.0,
            last_updated_ms: 0,
            is_live: false,
        }
    }
}

/// Provider for financial, stock index, and cryptocurrency market telemetry.
#[derive(Debug)]
pub struct CryptoFinancialProvider {
    assets: HashMap<String, CryptoAssetTelemetry>,
    tick_count: u64,
}

impl CryptoFinancialProvider {
    /// Creates a new `CryptoFinancialProvider` with unpopulated slots (`is_live = false`).
    /// No fabricated market prices are ever returned before live quotes are ingested.
    pub fn new() -> Self {
        let mut assets = HashMap::new();
        for (symbol, name) in [
            ("BTC", "Bitcoin"),
            ("ETH", "Ethereum"),
            ("SOL", "Solana"),
            ("SPX", "S&P 500"),
        ] {
            assets.insert(
                symbol.to_string(),
                CryptoAssetTelemetry {
                    symbol: symbol.to_string(),
                    name: name.to_string(),
                    ..Default::default()
                },
            );
        }

        Self {
            assets,
            tick_count: 0,
        }
    }

    /// Samples all tracked crypto and equity market assets.
    pub fn sample_all(&mut self) -> Result<Vec<CryptoAssetTelemetry>> {
        self.tick_count += 1;
        let mut list: Vec<CryptoAssetTelemetry> = self.assets.values().cloned().collect();
        list.sort_by(|a, b| a.symbol.cmp(&b.symbol));
        Ok(list)
    }

    /// Updates price of an asset from a real quote and recalculates indicators.
    pub fn update_price(&mut self, symbol: &str, price: f64) {
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        if let Some(asset) = self.assets.get_mut(symbol) {
            let was_live = asset.is_live;
            asset.price_usd = price;
            asset.is_live = true;
            asset.last_updated_ms = now_ms;
            if !was_live {
                asset.high_24h_usd = price;
                asset.low_24h_usd = price;
                asset.ema_20 = price;
            } else {
                if price > asset.high_24h_usd {
                    asset.high_24h_usd = price;
                }
                if price < asset.low_24h_usd {
                    asset.low_24h_usd = price;
                }
                let k = 2.0 / (20.0 + 1.0);
                asset.ema_20 = (price * k) + (asset.ema_20 * (1.0 - k));
            }
            asset.sparkline_7d.push(price as f32);
            if asset.sparkline_7d.len() > 20 {
                asset.sparkline_7d.remove(0);
            }
            asset.rsi_14 = Self::compute_rsi(&asset.sparkline_7d);
        }
    }

    /// Computes Relative Strength Index (RSI-14) over a price window.
    pub fn compute_rsi(prices: &[f32]) -> f32 {
        if prices.len() < 2 {
            return 50.0;
        }

        let mut gains = 0.0;
        let mut losses = 0.0;
        let mut count = 0;

        for window in prices.windows(2) {
            let diff = window[1] - window[0];
            if diff >= 0.0 {
                gains += diff;
            } else {
                losses += diff.abs();
            }
            count += 1;
        }

        if count == 0 || losses == 0.0 {
            return 100.0;
        }

        let avg_gain = gains / count as f32;
        let avg_loss = losses / count as f32;

        let rs = avg_gain / avg_loss;
        100.0 - (100.0 / (1.0 + rs))
    }
}

impl Default for CryptoFinancialProvider {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_crypto_financial_provider_initialization() {
        let mut provider = CryptoFinancialProvider::new();
        let assets = provider.sample_all().expect("Should return assets");
        assert!(assets.len() >= 4);

        let btc = assets.iter().find(|a| a.symbol == "BTC").expect("BTC should exist");
        assert!(!btc.is_live, "Initial quotes must not fabricate live prices");
        assert_eq!(btc.price_usd, 0.0);
        assert!(btc.sparkline_7d.is_empty());
        assert!(btc.rsi_14 >= 0.0 && btc.rsi_14 <= 100.0);
    }

    #[test]
    fn test_update_price_and_sparkline() {
        let mut provider = CryptoFinancialProvider::new();
        provider.update_price("BTC", 65000.0);

        let assets = provider.sample_all().unwrap();
        let btc = assets.iter().find(|a| a.symbol == "BTC").unwrap();
        assert!(btc.is_live);
        assert!(btc.last_updated_ms > 0);
        assert_eq!(btc.price_usd, 65000.0);
        assert_eq!(btc.ema_20, 65000.0);
        assert_eq!(*btc.sparkline_7d.last().unwrap(), 65000.0);
    }

    #[test]
    fn test_compute_rsi() {
        let rising_prices = vec![10.0, 12.0, 14.0, 16.0, 18.0, 20.0];
        let rsi = CryptoFinancialProvider::compute_rsi(&rising_prices);
        assert!(rsi > 90.0, "Consistent gains should result in high RSI, got {}", rsi);

        let falling_prices = vec![20.0, 18.0, 16.0, 14.0, 12.0, 10.0];
        let rsi_down = CryptoFinancialProvider::compute_rsi(&falling_prices);
        assert!(rsi_down < 10.0, "Consistent losses should result in low RSI, got {}", rsi_down);
    }
}
