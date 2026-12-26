use std::sync::Arc;

use domain::{
    Claim, ClaimEvent, ClaimId, Employee, PendingClaim, RejectionReason, ReviewRefused, ValidationErrorKind, approve,
    reject,
};

use crate::{ClaimStore, Clock, PortFailure, SaveError, Stored};

pub struct ReviewClaim {
    pub claims: Arc<dyn ClaimStore>,
    pub clock: Arc<dyn Clock>,
}

#[derive(Debug, thiserror::Error)]
pub enum ReviewClaimError {
    #[error("the claim does not exist")]
    NotFound,
    #[error("the claim is no longer pending review")]
    NotPending,
    #[error("invalid rejection explanation: {0:?}")]
    InvalidExplanation(ValidationErrorKind),
    #[error("review refused: {0:?}")]
    Refused(ReviewRefused),
    #[error(transparent)]
    Failure(#[from] PortFailure),
}

impl From<ReviewRefused> for ReviewClaimError {
    fn from(reason: ReviewRefused) -> Self {
        Self::Refused(reason)
    }
}

/// Another review won the race. For the reviewer it is the same outcome as opening a claim that was already decided.
impl From<SaveError> for ReviewClaimError {
    fn from(error: SaveError) -> Self {
        match error {
            SaveError::Conflict => Self::NotPending,
            SaveError::Failure(failure) => Self::Failure(failure),
        }
    }
}

impl ReviewClaim {
    pub async fn approve(&self, id: ClaimId, reviewer: Employee) -> Result<(), ReviewClaimError> {
        let pending = self.pending(id, reviewer).await?;
        let (approved, event) = approve(pending.state, reviewer, self.clock.now())?;

        self.save(id, pending.version, Claim::Approved(approved), event).await
    }

    pub async fn reject(&self, id: ClaimId, reviewer: Employee, explanation: &str) -> Result<(), ReviewClaimError> {
        let explanation = RejectionReason::parse(explanation).map_err(ReviewClaimError::InvalidExplanation)?;

        let pending = self.pending(id, reviewer).await?;
        let (rejected, event) = reject(pending.state, reviewer, explanation, self.clock.now())?;

        self.save(id, pending.version, Claim::Rejected(rejected), event).await
    }

    /// Checks the role before it reads, so that the answer to staff does not reveal whether the claim exists.
    async fn pending(&self, id: ClaimId, reviewer: Employee) -> Result<Stored<PendingClaim>, ReviewClaimError> {
        reviewer.reviews_claims()?;

        let Stored { id, version, state } = self.claims.find(id).await?.ok_or(ReviewClaimError::NotFound)?;

        match state {
            Claim::PendingReview(state) => Ok(Stored { id, version, state }),
            Claim::Approved(_) | Claim::Rejected(_) => Err(ReviewClaimError::NotPending),
        }
    }

    async fn save(&self, id: ClaimId, version: i64, state: Claim, event: ClaimEvent) -> Result<(), ReviewClaimError> {
        Ok(self.claims.save(&Stored { id, version, state }, &[event]).await?)
    }
}
