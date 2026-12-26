use jiff::Timestamp;

use crate::{EmployeeId, Euros, NonEmpty, RejectionReason, Title, ValuedExpense};

/// The number that identifies a claim. The store assigns it, so the workflows of the domain do not mention it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClaimId(pub i64);

/// A submitted claim. Each state carries the data that exists in that state and no other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Claim {
    PendingReview(PendingClaim),
    Approved(ApprovedClaim),
    Rejected(RejectedClaim),
}

impl Claim {
    pub fn details(&self) -> &ClaimDetails {
        match self {
            Self::PendingReview(claim) => &claim.details,
            Self::Approved(claim) => &claim.details,
            Self::Rejected(claim) => &claim.details,
        }
    }
}

// The structs below are `non_exhaustive`: other crates read their fields, but only this crate writes them as literals.
// A new state comes out of a workflow, and `restore` rebuilds one that a workflow produced earlier.

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ClaimDetails {
    pub claimant: EmployeeId,
    pub title: Title,
    pub submitted_at: Timestamp,
    pub expenses: NonEmpty<ValuedExpense>,
    pub total: Euros,
}

impl ClaimDetails {
    pub fn restore(
        claimant: EmployeeId,
        title: Title,
        submitted_at: Timestamp,
        expenses: NonEmpty<ValuedExpense>,
    ) -> Self {
        let total = expenses.iter().map(|expense| expense.value).sum();

        Self {
            claimant,
            title,
            submitted_at,
            expenses,
            total,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct PendingClaim {
    pub details: ClaimDetails,
    pub reasons: NonEmpty<ReviewReason>,
}

impl PendingClaim {
    pub fn restore(details: ClaimDetails, reasons: NonEmpty<ReviewReason>) -> Self {
        Self { details, reasons }
    }
}

/// Why the policy did not approve a claim on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewReason {
    AboveAutoApprovalLimit { limit: Euros },
    MissingReceipt { line: usize },
}

/// An approved claim. Code outside the domain cannot write one down:
///
/// ```compile_fail,E0639
/// # use domain::*;
/// fn forge(details: ClaimDetails, now: jiff::Timestamp) -> ApprovedClaim {
///     ApprovedClaim { details, approval: Approval::WithinPolicy, approved_at: now }
/// }
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ApprovedClaim {
    pub details: ClaimDetails,
    pub approval: Approval,
    pub approved_at: Timestamp,
}

impl ApprovedClaim {
    pub fn restore(details: ClaimDetails, approval: Approval, approved_at: Timestamp) -> Self {
        Self {
            details,
            approval,
            approved_at,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Approval {
    WithinPolicy,
    ByManager {
        reviewer: EmployeeId,
        reasons: NonEmpty<ReviewReason>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct RejectedClaim {
    pub details: ClaimDetails,
    pub reasons: NonEmpty<ReviewReason>,
    pub reviewer: EmployeeId,
    pub explanation: RejectionReason,
    pub rejected_at: Timestamp,
}

impl RejectedClaim {
    pub fn restore(
        details: ClaimDetails,
        reasons: NonEmpty<ReviewReason>,
        reviewer: EmployeeId,
        explanation: RejectionReason,
        rejected_at: Timestamp,
    ) -> Self {
        Self {
            details,
            reasons,
            reviewer,
            explanation,
            rejected_at,
        }
    }
}

/// What a workflow did, for the parts of the system that react to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClaimEvent {
    Submitted,
    Approved {
        claimant: EmployeeId,
        total: Euros,
    },
    Rejected {
        claimant: EmployeeId,
        explanation: RejectionReason,
    },
}
