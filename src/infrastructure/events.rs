//! The events of the domain as Laravel events, and the listeners that react to them.

use domain::{ClaimEvent, ClaimId, EmployeeId};
use laravel::event::{Event, listener};
use laravel::mail::{self, Mailable};
use laravel::model::{create, model};
use laravel::queue::Queueable;
use laravel::time::Timestamp;

use super::users::User;

#[derive(Clone, Debug, Event, Queueable)]
pub struct ClaimApproved {
    pub claim_id: i64,
    pub claimant_id: i64,
    pub total_cents: i64,
}

#[derive(Clone, Debug, Event, Queueable)]
pub struct ClaimRejected {
    pub claim_id: i64,
    pub claimant_id: i64,
    pub explanation: String,
}

/// Dispatches the events of a workflow. The caller runs it inside the transaction that stores the claim.
pub(super) async fn publish(ClaimId(claim_id): ClaimId, events: &[ClaimEvent]) -> laravel::Result<()> {
    for event in events {
        match event {
            ClaimEvent::Submitted => {}
            ClaimEvent::Approved {
                claimant: EmployeeId(claimant_id),
                total,
            } => {
                ClaimApproved {
                    claim_id,
                    claimant_id: *claimant_id,
                    total_cents: total.cents(),
                }
                .dispatch()
                .await?;
            }
            ClaimEvent::Rejected {
                claimant: EmployeeId(claimant_id),
                explanation,
            } => {
                ClaimRejected {
                    claim_id,
                    claimant_id: *claimant_id,
                    explanation: explanation.to_string(),
                }
                .dispatch()
                .await?;
            }
        }
    }

    Ok(())
}

/// The payment that an approved claim is owed.
#[model]
pub struct Reimbursement {
    pub id: i64,
    pub claim_id: i64,
    pub employee_id: i64,
    pub amount_cents: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Runs inside the transaction, so an approved claim and its reimbursement exist together or not at all.
#[listener(at_dispatch)]
pub async fn request_reimbursement(event: Event<ClaimApproved>) -> laravel::Result<()> {
    create!(Reimbursement {
        claim_id: event.claim_id,
        employee_id: event.claimant_id,
        amount_cents: event.total_cents,
    })
    .await?;

    Ok(())
}

#[derive(Mailable)]
#[mail(subject = "Your expense claim {claim_id} was rejected")]
pub struct ClaimWasRejected {
    pub claim_id: i64,
    pub name: String,
    pub explanation: String,
}

/// Runs on the queue after the commit.
#[listener(queued)]
pub async fn notify_rejection(event: Event<ClaimRejected>) -> laravel::Result<()> {
    let claimant = User::find_or_fail(event.claimant_id).await?;
    let mail = ClaimWasRejected {
        claim_id: event.claim_id,
        name: claimant.name.clone(),
        explanation: event.explanation.clone(),
    };

    mail::to(&claimant).send(mail).await?;

    Ok(())
}
