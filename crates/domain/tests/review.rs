use domain::{
    Approval, Category, ClaimDetails, ClaimEvent, Currency, Description, Employee, EmployeeId, Euros, Expense, Money,
    NonEmpty, PendingClaim, Rate, RejectionReason, ReviewReason, ReviewRefused, Role, Title, ValidationErrorKind,
    ValuedExpense, approve, reject,
};
use jiff::Timestamp;
use jiff::civil::date;

const CLAIMANT: EmployeeId = EmployeeId(1);
const MANAGER: Employee = Employee {
    id: EmployeeId(2),
    role: Role::Manager,
};

fn at(time: &str) -> Timestamp {
    time.parse().unwrap()
}

fn reasons() -> NonEmpty<ReviewReason> {
    NonEmpty::new(
        ReviewReason::AboveAutoApprovalLimit {
            limit: Euros::from_cents(25_000),
        },
        vec![],
    )
}

fn pending() -> PendingClaim {
    let hotel = Expense {
        description: Description::parse("Hotel").unwrap(),
        category: Category::Lodging,
        amount: Money::new(40_000, Currency::Eur).unwrap(),
        incurred_on: date(2026, 12, 20),
        receipt: None,
    };
    let details = ClaimDetails::restore(
        CLAIMANT,
        Title::parse("Customer visit").unwrap(),
        at("2026-12-21T09:00:00Z"),
        NonEmpty::new(ValuedExpense::new(hotel, Rate::PARITY), vec![]),
    );

    PendingClaim::restore(details, reasons())
}

#[test]
fn a_manager_approves_a_pending_claim() {
    let now = at("2026-12-25T10:00:00Z");

    let (approved, event) = approve(pending(), MANAGER, now).unwrap();

    assert_eq!(
        approved.approval,
        Approval::ByManager {
            reviewer: MANAGER.id,
            reasons: reasons()
        }
    );
    assert_eq!(approved.approved_at, now);
    assert_eq!(approved.details, pending().details);
    assert_eq!(
        event,
        ClaimEvent::Approved {
            claimant: CLAIMANT,
            total: Euros::from_cents(40_000)
        }
    );
}

#[test]
fn a_manager_rejects_a_pending_claim_with_an_explanation() {
    let now = at("2026-12-25T10:00:00Z");
    let explanation = RejectionReason::parse("The receipt is missing.").unwrap();

    let (rejected, event) = reject(pending(), MANAGER, explanation.clone(), now).unwrap();

    assert_eq!((rejected.reviewer, rejected.rejected_at), (MANAGER.id, now));
    assert_eq!(rejected.explanation, explanation);
    assert_eq!(rejected.reasons, reasons());
    assert_eq!(
        event,
        ClaimEvent::Rejected {
            claimant: CLAIMANT,
            explanation
        }
    );
}

#[test]
fn only_managers_review_and_never_their_own_claims() {
    let now = at("2026-12-25T10:00:00Z");
    let explanation = || RejectionReason::parse("No.").unwrap();

    for (reviewer, refusal) in [
        (
            Employee {
                id: EmployeeId(3),
                role: Role::Staff,
            },
            ReviewRefused::NotAManager,
        ),
        (
            Employee {
                id: CLAIMANT,
                role: Role::Manager,
            },
            ReviewRefused::OwnClaim,
        ),
    ] {
        assert_eq!(pending().reviewable_by(reviewer), Err(refusal));
        assert_eq!(approve(pending(), reviewer, now).unwrap_err(), refusal);
        assert_eq!(reject(pending(), reviewer, explanation(), now).unwrap_err(), refusal);
    }

    assert_eq!(pending().reviewable_by(MANAGER), Ok(()));
}

#[test]
fn a_rejection_needs_an_explanation() {
    let reason = "é".repeat(500);
    let parsed = RejectionReason::parse(&format!(" {reason} ")).unwrap();
    assert_eq!(parsed.as_str(), reason);
    assert_eq!(parsed.to_string(), reason);

    assert_eq!(RejectionReason::parse(" \n "), Err(ValidationErrorKind::Blank));
    assert_eq!(
        RejectionReason::parse(&"x".repeat(501)),
        Err(ValidationErrorKind::TooLong { max: 500 })
    );
}
