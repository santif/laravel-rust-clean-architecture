use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use application::{
    ClaimStore, Clock, ExchangeRates, PortFailure, ReviewClaim, ReviewClaimError, SaveError, Stored, SubmitClaim,
    SubmitClaimError,
};
use async_trait::async_trait;
use domain::{
    Claim, ClaimEvent, ClaimId, Currency, Employee, EmployeeId, Euros, Policy, Rate, Rates, ReviewRefused, Role,
    UnvalidatedClaim, UnvalidatedExpense, ValidationErrorKind,
};
use jiff::Timestamp;

const MANAGER: Employee = Employee {
    id: EmployeeId(2),
    role: Role::Manager,
};

#[derive(Default)]
struct InMemoryClaims {
    rows: Mutex<Vec<Stored<Claim>>>,
    events: Mutex<Vec<ClaimEvent>>,
}

#[async_trait]
impl ClaimStore for InMemoryClaims {
    async fn add(&self, claim: &Claim, events: &[ClaimEvent]) -> Result<ClaimId, PortFailure> {
        let mut rows = self.rows.lock().unwrap();
        let id = ClaimId(i64::try_from(rows.len()).unwrap() + 1);
        rows.push(Stored {
            id,
            version: 1,
            state: claim.clone(),
        });
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(id)
    }

    async fn find(&self, id: ClaimId) -> Result<Option<Stored<Claim>>, PortFailure> {
        Ok(self.rows.lock().unwrap().iter().find(|row| row.id == id).cloned())
    }

    async fn save(&self, claim: &Stored<Claim>, events: &[ClaimEvent]) -> Result<(), SaveError> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .iter_mut()
            .find(|row| row.id == claim.id && row.version == claim.version)
            .ok_or(SaveError::Conflict)?;
        *row = Stored {
            version: claim.version + 1,
            ..claim.clone()
        };
        self.events.lock().unwrap().extend_from_slice(events);
        Ok(())
    }
}

/// Knows the dollar and records what it was asked for.
#[derive(Default)]
struct DollarRates(Mutex<Vec<BTreeSet<Currency>>>);

#[async_trait]
impl ExchangeRates for DollarRates {
    async fn current(&self, currencies: &BTreeSet<Currency>) -> Result<Rates, PortFailure> {
        self.0.lock().unwrap().push(currencies.clone());
        Ok(Rates::from([(
            Currency::Usd,
            Rate::from_millionths(1_250_000).unwrap(),
        )]))
    }
}

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> Timestamp {
        "2026-12-25T10:00:00Z".parse().unwrap()
    }
}

struct World {
    claims: Arc<InMemoryClaims>,
    rates: Arc<DollarRates>,
    submit: SubmitClaim,
    review: ReviewClaim,
}

fn world() -> World {
    let claims = Arc::new(InMemoryClaims::default());
    let rates = Arc::new(DollarRates::default());
    let policy = Policy {
        max_age_days: 90,
        auto_approval_limit: Euros::from_cents(25_000),
        receipt_required_from: Euros::from_cents(2_500),
    };

    World {
        submit: SubmitClaim {
            claims: claims.clone(),
            rates: rates.clone(),
            clock: Arc::new(FixedClock),
            policy,
        },
        review: ReviewClaim {
            claims: claims.clone(),
            clock: Arc::new(FixedClock),
        },
        claims,
        rates,
    }
}

fn command(amount: &str, currency: &str) -> UnvalidatedClaim {
    UnvalidatedClaim {
        claimant: EmployeeId(1),
        title: "Customer visit".into(),
        expenses: vec![UnvalidatedExpense {
            description: "Hotel".into(),
            category: "lodging".into(),
            amount: amount.into(),
            currency: currency.into(),
            incurred_on: "2026-12-20".into(),
            receipt: Some("R-1".into()),
        }],
    }
}

#[tokio::test]
async fn a_submission_stores_the_claim_and_its_events() {
    let world = world();

    let submitted = world.submit.handle(command("100.00", "USD")).await.unwrap();

    let stored = world.claims.find(submitted.id).await.unwrap().unwrap();
    assert_eq!(stored, submitted);
    let Claim::Approved(claim) = stored.state else { panic!() };
    assert_eq!(claim.details.total, Euros::from_cents(8_000));
    assert_eq!(
        *world.claims.events.lock().unwrap(),
        vec![
            ClaimEvent::Submitted,
            ClaimEvent::Approved {
                claimant: EmployeeId(1),
                total: Euros::from_cents(8_000)
            }
        ]
    );
    assert_eq!(*world.rates.0.lock().unwrap(), vec![BTreeSet::from([Currency::Usd])]);
}

#[tokio::test]
async fn an_invalid_claim_reaches_neither_the_rates_nor_the_store() {
    let world = world();

    let error = world.submit.handle(command("0", "USD")).await.unwrap_err();

    let SubmitClaimError::Invalid(errors) = error else {
        panic!("{error:?}")
    };
    assert_eq!(
        errors.into_iter().map(|error| error.kind).collect::<Vec<_>>(),
        vec![ValidationErrorKind::AmountNotPositive]
    );
    assert!(world.rates.0.lock().unwrap().is_empty());
    assert!(world.claims.rows.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_claim_in_euros_does_not_ask_for_rates() {
    let world = world();

    world.submit.handle(command("100.00", "EUR")).await.unwrap();

    assert!(world.rates.0.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_currency_without_a_rate_stops_the_submission() {
    let world = world();

    let error = world.submit.handle(command("100.00", "GBP")).await.unwrap_err();

    assert!(matches!(error, SubmitClaimError::MissingRate(missing) if missing.0 == Currency::Gbp));
    assert!(world.claims.rows.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_review_moves_a_pending_claim_once() {
    let world = world();
    let id = world.submit.handle(command("400.00", "EUR")).await.unwrap().id;

    world.review.approve(id, MANAGER).await.unwrap();

    let stored = world.claims.find(id).await.unwrap().unwrap();
    assert!(matches!(stored.state, Claim::Approved(_)));
    assert_eq!(stored.version, 2);
    assert_eq!(world.claims.events.lock().unwrap().len(), 2);

    let again = world.review.reject(id, MANAGER, "Duplicate").await.unwrap_err();
    assert!(matches!(again, ReviewClaimError::NotPending));
}

#[tokio::test]
async fn a_rejection_stores_its_explanation() {
    let world = world();
    let id = world.submit.handle(command("400.00", "EUR")).await.unwrap().id;

    world
        .review
        .reject(id, MANAGER, " Book through the agency. ")
        .await
        .unwrap();

    let Claim::Rejected(claim) = world.claims.find(id).await.unwrap().unwrap().state else {
        panic!()
    };
    assert_eq!(claim.explanation.as_str(), "Book through the agency.");
}

#[tokio::test]
async fn a_review_reports_why_it_did_not_happen() {
    let world = world();
    let id = world.submit.handle(command("400.00", "EUR")).await.unwrap().id;

    let missing = world.review.approve(ClaimId(99), MANAGER).await.unwrap_err();
    assert!(matches!(missing, ReviewClaimError::NotFound));

    let staff = Employee {
        id: EmployeeId(3),
        role: Role::Staff,
    };
    let refused = world.review.approve(id, staff).await.unwrap_err();
    assert!(matches!(refused, ReviewClaimError::Refused(ReviewRefused::NotAManager)));

    let blank = world.review.reject(id, MANAGER, " ").await.unwrap_err();
    assert!(matches!(
        blank,
        ReviewClaimError::InvalidExplanation(ValidationErrorKind::Blank)
    ));

    assert_eq!(world.claims.find(id).await.unwrap().unwrap().version, 1);
}

mod queries {
    use super::{MANAGER, command, world};
    use application::PortFailure;
    use application::queries::{
        ClaimQueries, ClaimScope, ClaimSummary, GetClaimDetails, ListMyClaims, ListPendingReviews, NamedClaim,
        QueryError,
    };
    use async_trait::async_trait;
    use domain::{Claim, ClaimId, Employee, EmployeeId, Role};
    use std::sync::Arc;

    const STAFF: Employee = Employee {
        id: EmployeeId(1),
        role: Role::Staff,
    };

    struct Reader {
        claim: Option<Claim>,
        expected_scope: ClaimScope,
    }

    #[async_trait]
    impl ClaimQueries for Reader {
        async fn list_by_claimant(&self, claimant: EmployeeId) -> Result<Vec<ClaimSummary>, PortFailure> {
            assert_eq!(claimant, STAFF.id);
            Err(PortFailure {
                context: "list",
                source: "offline".into(),
            })
        }

        async fn pending_reviews(&self, reviewer: EmployeeId) -> Result<Vec<ClaimSummary>, PortFailure> {
            assert_eq!(reviewer, MANAGER.id, "staff must be refused before querying");
            Ok(vec![])
        }

        async fn details(&self, _: ClaimId, scope: ClaimScope) -> Result<Option<NamedClaim>, PortFailure> {
            assert_eq!(scope, self.expected_scope);
            Ok(self.claim.clone().map(|claim| NamedClaim {
                claim,
                claimant: "Ana".into(),
                reviewer: None,
            }))
        }
    }

    #[tokio::test]
    async fn lists_use_the_viewers_identity_and_distinguish_denial_from_failure() {
        let queries = Arc::new(Reader {
            claim: None,
            expected_scope: ClaimScope::All,
        });
        let mine = ListMyClaims {
            queries: queries.clone(),
        };
        let queue = ListPendingReviews { queries };
        assert!(matches!(mine.handle(STAFF).await, Err(QueryError::Failure(_))));
        assert!(matches!(queue.handle(STAFF).await, Err(QueryError::Forbidden)));
        assert!(queue.handle(MANAGER).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn the_scope_depends_on_the_role_and_review_also_depends_on_ownership() {
        let pending = world().submit.handle(command("400.00", "EUR")).await.unwrap();
        let owner_as_manager = Employee {
            role: Role::Manager,
            ..STAFF
        };
        for (viewer, expected_scope, can_review) in [
            (STAFF, ClaimScope::OwnedBy(STAFF.id), false),
            (owner_as_manager, ClaimScope::All, false),
            (MANAGER, ClaimScope::All, true),
        ] {
            let queries = Arc::new(Reader {
                claim: Some(pending.state.clone()),
                expected_scope,
            });
            let page = GetClaimDetails { queries }.handle(pending.id, viewer).await.unwrap();
            assert_eq!(page.can_review, can_review);
        }
    }

    #[tokio::test]
    async fn missing_and_out_of_scope_claims_are_indistinguishable_even_if_the_adapter_ignores_the_filter() {
        let pending = world().submit.handle(command("400.00", "EUR")).await.unwrap();
        let other = Employee {
            id: EmployeeId(3),
            ..STAFF
        };
        for claim in [None, Some(pending.state)] {
            let queries = Arc::new(Reader {
                claim,
                expected_scope: ClaimScope::OwnedBy(other.id),
            });
            let result = GetClaimDetails { queries }.handle(pending.id, other).await;
            assert!(matches!(result, Err(QueryError::NotFound)));
        }
    }
}
