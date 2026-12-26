//! Read operations for the claim lists and detail page. The caller supplies an authenticated employee.
//! Only the detail query needs the original claim, to evaluate the domain's review rule.

use std::sync::Arc;

use async_trait::async_trait;
use domain::{Approval, Claim, ClaimId, Employee, EmployeeId, Euros, ReviewReason, Role, ValuedExpense};
use jiff::Timestamp;

use crate::PortFailure;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimStatus {
    PendingReview,
    Approved,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClaimSummary {
    pub id: ClaimId,
    pub title: String,
    pub status: ClaimStatus,
    pub claimant: Option<String>,
    pub submitted_at: Timestamp,
    pub expense_count: usize,
    pub total: Euros,
}

/// The claim and the display names read from the same set of records.
pub struct NamedClaim {
    pub claim: Claim,
    pub claimant: String,
    pub reviewer: Option<String>,
}

#[derive(Debug)]
pub struct ClaimDetailsReadModel {
    pub summary: ClaimSummary,
    pub expenses: Vec<ValuedExpense>,
    pub review_reasons: Vec<ReviewReason>,
    pub reviewer: Option<String>,
    pub decided_at: Option<Timestamp>,
    pub explanation: Option<String>,
    pub can_review: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClaimScope {
    OwnedBy(EmployeeId),
    All,
}

#[async_trait]
pub trait ClaimQueries: Send + Sync {
    /// Newest first, restricted to the claimant.
    async fn list_by_claimant(&self, claimant: EmployeeId) -> Result<Vec<ClaimSummary>, PortFailure>;

    /// Oldest first, excluding the reviewer's own claims.
    async fn pending_reviews(&self, reviewer: EmployeeId) -> Result<Vec<ClaimSummary>, PortFailure>;

    /// Apply the scope before reconstructing the claim. Missing and out-of-scope rows both return None.
    async fn details(&self, id: ClaimId, scope: ClaimScope) -> Result<Option<NamedClaim>, PortFailure>;
}

#[derive(Debug, thiserror::Error)]
pub enum QueryError {
    #[error("the claim does not exist")]
    NotFound,
    #[error("only managers may view the review queue")]
    Forbidden,
    #[error(transparent)]
    Failure(#[from] PortFailure),
}

pub struct ListMyClaims {
    pub queries: Arc<dyn ClaimQueries>,
}

impl ListMyClaims {
    pub async fn handle(&self, viewer: Employee) -> Result<Vec<ClaimSummary>, QueryError> {
        Ok(self.queries.list_by_claimant(viewer.id).await?)
    }
}

pub struct ListPendingReviews {
    pub queries: Arc<dyn ClaimQueries>,
}

impl ListPendingReviews {
    pub async fn handle(&self, viewer: Employee) -> Result<Vec<ClaimSummary>, QueryError> {
        viewer.reviews_claims().map_err(|_| QueryError::Forbidden)?;
        Ok(self.queries.pending_reviews(viewer.id).await?)
    }
}

pub struct GetClaimDetails {
    pub queries: Arc<dyn ClaimQueries>,
}

impl GetClaimDetails {
    pub async fn handle(&self, id: ClaimId, viewer: Employee) -> Result<ClaimDetailsReadModel, QueryError> {
        let scope = match viewer.role {
            Role::Staff => ClaimScope::OwnedBy(viewer.id),
            Role::Manager => ClaimScope::All,
        };
        let row = self.queries.details(id, scope).await?.ok_or(QueryError::NotFound)?;
        if let ClaimScope::OwnedBy(owner) = scope
            && row.claim.details().claimant != owner
        {
            return Err(QueryError::NotFound);
        }
        Ok(row.into_details(id, viewer))
    }
}

impl NamedClaim {
    fn into_details(self, id: ClaimId, viewer: Employee) -> ClaimDetailsReadModel {
        let mut reasons = Vec::new();
        let mut explanation = None;
        let mut decided_at = None;
        let mut can_review = false;
        let (status, details) = match self.claim {
            Claim::PendingReview(pending) => {
                can_review = pending.reviewable_by(viewer).is_ok();
                reasons.extend(pending.reasons);
                (ClaimStatus::PendingReview, pending.details)
            }
            Claim::Approved(approved) => {
                decided_at = Some(approved.approved_at);
                if let Approval::ByManager { reasons: original, .. } = approved.approval {
                    reasons.extend(original);
                }
                (ClaimStatus::Approved, approved.details)
            }
            Claim::Rejected(rejected) => {
                decided_at = Some(rejected.rejected_at);
                explanation = Some(rejected.explanation.to_string());
                reasons.extend(rejected.reasons);
                (ClaimStatus::Rejected, rejected.details)
            }
        };
        let expenses: Vec<_> = details.expenses.into_iter().collect();
        ClaimDetailsReadModel {
            summary: ClaimSummary {
                id,
                title: details.title.to_string(),
                status,
                claimant: Some(self.claimant),
                submitted_at: details.submitted_at,
                expense_count: expenses.len(),
                total: details.total,
            },
            expenses,
            review_reasons: reasons,
            reviewer: self.reviewer,
            decided_at,
            explanation,
            can_review,
        }
    }
}
