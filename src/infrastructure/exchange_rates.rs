use std::collections::{BTreeMap, BTreeSet};

use application::{ExchangeRates, PortFailure};
use async_trait::async_trait;
use domain::{Currency, Rate, Rates};
use laravel::http::client;
use laravel::time::ToSpan;
use serde::Deserialize;

/// Invented rates that let the example run without a network.
pub struct FixedRates;

#[async_trait]
impl ExchangeRates for FixedRates {
    async fn current(&self, _: &BTreeSet<Currency>) -> Result<Rates, PortFailure> {
        let rates = [
            (Currency::Usd, 1_080_000),
            (Currency::Gbp, 840_000),
            (Currency::Chf, 930_000),
        ];

        Ok(rates
            .into_iter()
            .filter_map(|(currency, rate)| Some((currency, Rate::from_millionths(rate)?)))
            .collect())
    }
}

/// The daily reference rates of the European Central Bank, as published by <https://frankfurter.dev>.
pub struct FrankfurterRates;

#[derive(Deserialize)]
struct LatestRates {
    rates: BTreeMap<String, f64>,
}

#[async_trait]
impl ExchangeRates for FrankfurterRates {
    async fn current(&self, currencies: &BTreeSet<Currency>) -> Result<Rates, PortFailure> {
        let latest = fetch(currencies).await.map_err(|error| PortFailure {
            context: "the exchange rates could not be fetched",
            source: Box::new(error),
        })?;

        Ok(currencies
            .iter()
            .filter_map(|currency| Some((*currency, to_rate(*latest.rates.get(currency.code())?)?)))
            .collect())
    }
}

async fn fetch(currencies: &BTreeSet<Currency>) -> Result<LatestRates, client::Error> {
    let symbols = currencies
        .iter()
        .map(|currency| currency.code())
        .collect::<Vec<_>>()
        .join(",");

    client::get("https://api.frankfurter.dev/v1/latest")
        .query([("base", "EUR"), ("symbols", &symbols)])
        .timeout(3.seconds())
        .ensure_successful()
        .await?
        .json()
}

/// The service publishes at most six significant decimals, which a `Rate` holds without loss.
fn to_rate(units_per_euro: f64) -> Option<Rate> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the cast saturates and the value is a small rate"
    )]
    Rate::from_millionths((units_per_euro * 1_000_000.0).round() as i64)
}
