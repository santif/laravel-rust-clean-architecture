use application::{ClaimStore, PortFailure, SaveError, Stored};
use async_trait::async_trait;
use domain::{Claim, ClaimEvent, ClaimId};
use laravel::db;
use laravel::model::{create, update};

use super::{ClaimColumns, ClaimRecord, failure};
use crate::infrastructure::events::publish;

pub struct DatabaseClaims;

#[async_trait]
impl ClaimStore for DatabaseClaims {
    async fn add(&self, claim: &Claim, events: &[ClaimEvent]) -> Result<ClaimId, PortFailure> {
        let columns = ClaimColumns::from(claim);

        commit(async || {
            let record = create!(ClaimRecord { version: 1, ..columns }).await?;
            let id = ClaimId(record.id);
            publish(id, events).await?;

            Ok(id)
        })
        .await
        .map_err(failure("the claim could not be added"))
    }

    async fn find(&self, id: ClaimId) -> Result<Option<Stored<Claim>>, PortFailure> {
        let record = ClaimRecord::find(id.0)
            .await
            .map_err(failure("the claim could not be read"))?;

        record
            .as_ref()
            .map(Stored::try_from)
            .transpose()
            .map_err(|corrupt| PortFailure {
                context: "the claim could not be read",
                source: Box::new(corrupt),
            })
    }

    async fn save(&self, claim: &Stored<Claim>, events: &[ClaimEvent]) -> Result<(), SaveError> {
        let columns = ClaimColumns::from(&claim.state);

        let saved = commit(async || {
            let same_version = ClaimRecord::query()
                .filter(ClaimRecord::id.eq(claim.id.0))
                .filter(ClaimRecord::version.eq(claim.version));

            if update!(same_version {
                version: claim.version + 1,
                ..columns
            })
            .await?
                == 0
            {
                return Ok(false);
            }

            publish(claim.id, events).await?;

            Ok(true)
        })
        .await
        .map_err(failure("the claim could not be saved"))?;

        if saved { Ok(()) } else { Err(SaveError::Conflict) }
    }
}

/// Runs `work` in a transaction. A listener that fails after the commit does not undo the work, so its error goes to the
/// log and the caller receives what the transaction produced.
async fn commit<T>(work: impl AsyncFnOnce() -> laravel::Result<T>) -> laravel::Result<T> {
    let mut stored = None;
    let outcome = db::transaction(async |_| {
        stored = Some(work().await?);

        Ok(())
    })
    .await;

    match (outcome, stored) {
        (Ok(()), Some(value)) => Ok(value),
        (Err(error), Some(value)) if error.is::<db::AfterCommitError>() => {
            laravel::report(error);

            Ok(value)
        }
        (Err(error), _) => Err(error),
        (Ok(()), None) => unreachable!("a transaction that commits has run its closure"),
    }
}
