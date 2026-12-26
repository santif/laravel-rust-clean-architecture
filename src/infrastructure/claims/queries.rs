//! Read adapter. Lists project directly from the ORM. Only the scoped detail lookup rebuilds a claim.

use application::queries::{ClaimQueries, ClaimScope, ClaimStatus, ClaimSummary, NamedClaim};
use application::{PortFailure, Stored};
use async_trait::async_trait;
use domain::{Claim, ClaimId, EmployeeId, Euros};

use super::{ClaimRecord, StatusColumn, failure};

pub struct DatabaseClaimQueries;

fn summary(row: &ClaimRecord, claimant: Option<String>) -> ClaimSummary {
    ClaimSummary {
        id: ClaimId(row.id),
        title: row.title.clone(),
        status: match row.status {
            StatusColumn::PendingReview => ClaimStatus::PendingReview,
            StatusColumn::Approved => ClaimStatus::Approved,
            StatusColumn::Rejected => ClaimStatus::Rejected,
        },
        claimant,
        submitted_at: row.submitted_at,
        expense_count: row.expenses.len(),
        total: Euros::from_cents(row.total_cents),
    }
}

#[async_trait]
impl ClaimQueries for DatabaseClaimQueries {
    async fn list_by_claimant(&self, claimant: EmployeeId) -> Result<Vec<ClaimSummary>, PortFailure> {
        let rows = ClaimRecord::query()
            .filter(ClaimRecord::claimant_id.eq(claimant.0))
            .order_by(ClaimRecord::id.desc())
            .get()
            .await
            .map_err(failure("the employee's claims could not be read"))?;

        Ok(rows.iter().map(|row| summary(row, None)).collect())
    }

    async fn pending_reviews(&self, reviewer: EmployeeId) -> Result<Vec<ClaimSummary>, PortFailure> {
        let rows = ClaimRecord::query()
            .with(ClaimRecord::claimant)
            .filter(ClaimRecord::status.eq(StatusColumn::PendingReview))
            .filter(ClaimRecord::claimant_id.ne(reviewer.0))
            .order_by(ClaimRecord::id.asc())
            .get()
            .await
            .map_err(failure("the review queue could not be read"))?;

        Ok(rows
            .iter()
            .map(|row| summary(row, Some(row.claimant.name.clone())))
            .collect())
    }

    async fn details(&self, id: ClaimId, scope: ClaimScope) -> Result<Option<NamedClaim>, PortFailure> {
        let query = ClaimRecord::query().filter(ClaimRecord::id.eq(id.0));
        let query = match scope {
            ClaimScope::OwnedBy(owner) => query.filter(ClaimRecord::claimant_id.eq(owner.0)),
            ClaimScope::All => query,
        };
        let row = query
            .with(ClaimRecord::claimant)
            .with(ClaimRecord::reviewer)
            .first()
            .await
            .map_err(failure("the claim could not be read"))?;
        let Some(row) = row else { return Ok(None) };

        let stored = Stored::<Claim>::try_from(&row).map_err(|error| PortFailure {
            context: "the claim could not be read",
            source: Box::new(error),
        })?;
        Ok(Some(NamedClaim {
            claim: stored.state,
            claimant: row.claimant.name.clone(),
            reviewer: row.reviewer.as_ref().map(|user| user.name.clone()),
        }))
    }
}
