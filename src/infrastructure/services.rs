//! The composition of the application: which adapter answers each port, and what each use case receives.

use std::sync::Arc;

use application::queries::{ClaimQueries, GetClaimDetails, ListMyClaims, ListPendingReviews};
use application::{ClaimStore, Clock, ExchangeRates, ReviewClaim, SubmitClaim};
use laravel::config::Section;
use laravel::container::{Registrar, singleton};

use super::claims::{DatabaseClaimQueries, DatabaseClaims};
use super::clock::LaravelClock;
use super::exchange_rates::{FixedRates, FrankfurterRates};
use crate::config::{Expenses, RatesSource};

/// The configuration chooses this adapter, so its factory returns the contract instead of one concrete type.
pub fn register(app: &mut Registrar) {
    app.singleton_as(async |app| {
        Ok(match app.config().section::<Expenses>().rates_source()? {
            RatesSource::Fixed => Arc::new(FixedRates) as Arc<dyn ExchangeRates>,
            RatesSource::Frankfurter => Arc::new(FrankfurterRates),
        })
    });
}

#[singleton(as = dyn ClaimStore)]
async fn claims() -> laravel::Result<DatabaseClaims> {
    Ok(DatabaseClaims)
}

#[singleton(as = dyn Clock)]
async fn clock() -> laravel::Result<LaravelClock> {
    Ok(LaravelClock)
}

#[singleton]
async fn submit_claim(
    claims: Arc<dyn ClaimStore>,
    rates: Arc<dyn ExchangeRates>,
    clock: Arc<dyn Clock>,
    expenses: Section<Expenses>,
) -> laravel::Result<SubmitClaim> {
    Ok(SubmitClaim {
        claims,
        rates,
        clock,
        policy: expenses.policy(),
    })
}

#[singleton]
async fn review_claim(claims: Arc<dyn ClaimStore>, clock: Arc<dyn Clock>) -> laravel::Result<ReviewClaim> {
    Ok(ReviewClaim { claims, clock })
}

#[singleton(as = dyn ClaimQueries)]
async fn claim_queries() -> laravel::Result<DatabaseClaimQueries> {
    Ok(DatabaseClaimQueries)
}

#[singleton]
async fn list_my_claims(queries: Arc<dyn ClaimQueries>) -> laravel::Result<ListMyClaims> {
    Ok(ListMyClaims { queries })
}

#[singleton]
async fn list_pending_reviews(queries: Arc<dyn ClaimQueries>) -> laravel::Result<ListPendingReviews> {
    Ok(ListPendingReviews { queries })
}

#[singleton]
async fn get_claim_details(queries: Arc<dyn ClaimQueries>) -> laravel::Result<GetClaimDetails> {
    Ok(GetClaimDetails { queries })
}
