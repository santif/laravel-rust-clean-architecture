use std::sync::Arc;

use domain::{Claim, MissingRate, NonEmpty, Policy, Rates, UnvalidatedClaim, ValidationError, assess, validate, value};
use jiff::tz::TimeZone;

use crate::{ClaimStore, Clock, ExchangeRates, PortFailure, Stored};

pub struct SubmitClaim {
    pub claims: Arc<dyn ClaimStore>,
    pub rates: Arc<dyn ExchangeRates>,
    pub clock: Arc<dyn Clock>,
    pub policy: Policy,
}

#[derive(Debug, thiserror::Error)]
pub enum SubmitClaimError {
    #[error("the claim breaks one or more rules")]
    Invalid(NonEmpty<ValidationError>),
    #[error("there is no exchange rate for {}", .0.0.code())]
    MissingRate(MissingRate),
    #[error(transparent)]
    RatesUnavailable(PortFailure),
    #[error(transparent)]
    Failure(#[from] PortFailure),
}

impl SubmitClaim {
    pub async fn handle(&self, command: UnvalidatedClaim) -> Result<Stored<Claim>, SubmitClaimError> {
        let now = self.clock.now();
        let today = now.to_zoned_datetime(TimeZone::UTC).date();

        let validated = validate(command, &self.policy, today).map_err(SubmitClaimError::Invalid)?;

        let currencies = validated.foreign_currencies();
        let rates = if currencies.is_empty() {
            Rates::default()
        } else {
            self.rates
                .current(&currencies)
                .await
                .map_err(SubmitClaimError::RatesUnavailable)?
        };

        let valued = value(validated, &rates).map_err(SubmitClaimError::MissingRate)?;
        let (claim, events) = assess(valued, &self.policy, now);

        let id = self.claims.add(&claim, &events.into_iter().collect::<Vec<_>>()).await?;

        Ok(Stored {
            id,
            version: 1,
            state: claim,
        })
    }
}
