use std::collections::BTreeSet;
use std::error::Error;

use async_trait::async_trait;
use domain::{Claim, ClaimEvent, ClaimId, Currency, Rates};
use jiff::Timestamp;

/// A value with the identity and the version that its store gave it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stored<T> {
    pub id: ClaimId,
    pub version: i64,
    pub state: T,
}

/// An adapter could not do its work. The use cases pass it on without looking inside.
#[derive(Debug, thiserror::Error)]
#[error("{context}")]
pub struct PortFailure {
    pub context: &'static str,
    #[source]
    pub source: Box<dyn Error + Send + Sync>,
}

#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    #[error("the claim changed after it was read")]
    Conflict,
    #[error(transparent)]
    Failure(#[from] PortFailure),
}

#[async_trait]
pub trait ClaimStore: Send + Sync {
    /// Stores a new claim and publishes its events, or does neither.
    async fn add(&self, claim: &Claim, events: &[ClaimEvent]) -> Result<ClaimId, PortFailure>;

    async fn find(&self, id: ClaimId) -> Result<Option<Stored<Claim>>, PortFailure>;

    /// Replaces the claim that has this version and publishes the events, or does neither.
    async fn save(&self, claim: &Stored<Claim>, events: &[ClaimEvent]) -> Result<(), SaveError>;
}

#[async_trait]
pub trait ExchangeRates: Send + Sync {
    async fn current(&self, currencies: &BTreeSet<Currency>) -> Result<Rates, PortFailure>;
}

pub trait Clock: Send + Sync {
    fn now(&self) -> Timestamp;
}
