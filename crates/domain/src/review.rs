//! The review of a pending claim. Both decisions take the pending claim by value, so it cannot be reviewed twice:
//!
//! ```compile_fail,E0382
//! # use domain::*;
//! fn decide_twice(claim: PendingClaim, manager: Employee, explanation: RejectionReason, now: jiff::Timestamp) {
//!     let _ = approve(claim, manager, now);
//!     let _ = reject(claim, manager, explanation, now);
//! }
//! ```
//!
//! A claim in any other state is a different type, which neither function accepts:
//!
//! ```compile_fail,E0308
//! # use domain::*;
//! fn approve_again(claim: ApprovedClaim, manager: Employee, now: jiff::Timestamp) {
//!     let _ = approve(claim, manager, now);
//! }
//! ```

use jiff::Timestamp;

use crate::{Approval, ApprovedClaim, ClaimEvent, Employee, PendingClaim, RejectedClaim, Role, Text};

pub type RejectionReason = Text<500>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReviewRefused {
    NotAManager,
    OwnClaim,
}

impl Employee {
    /// Whether the role allows reviews. It depends on no claim, so it can be answered before one is read.
    pub fn reviews_claims(self) -> Result<(), ReviewRefused> {
        match self.role {
            Role::Manager => Ok(()),
            Role::Staff => Err(ReviewRefused::NotAManager),
        }
    }
}

impl PendingClaim {
    pub fn reviewable_by(&self, employee: Employee) -> Result<(), ReviewRefused> {
        employee.reviews_claims()?;

        if employee.id == self.details.claimant {
            return Err(ReviewRefused::OwnClaim);
        }

        Ok(())
    }
}

pub fn approve(
    claim: PendingClaim,
    reviewer: Employee,
    now: Timestamp,
) -> Result<(ApprovedClaim, ClaimEvent), ReviewRefused> {
    claim.reviewable_by(reviewer)?;

    let PendingClaim { details, reasons } = claim;
    let event = ClaimEvent::Approved {
        claimant: details.claimant,
        total: details.total,
    };
    let approval = Approval::ByManager {
        reviewer: reviewer.id,
        reasons,
    };

    Ok((
        ApprovedClaim {
            details,
            approval,
            approved_at: now,
        },
        event,
    ))
}

pub fn reject(
    claim: PendingClaim,
    reviewer: Employee,
    explanation: RejectionReason,
    now: Timestamp,
) -> Result<(RejectedClaim, ClaimEvent), ReviewRefused> {
    claim.reviewable_by(reviewer)?;

    let PendingClaim { details, reasons } = claim;
    let event = ClaimEvent::Rejected {
        claimant: details.claimant,
        explanation: explanation.clone(),
    };

    Ok((
        RejectedClaim {
            details,
            reasons,
            reviewer: reviewer.id,
            explanation,
            rejected_at: now,
        },
        event,
    ))
}
