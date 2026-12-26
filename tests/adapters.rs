use std::collections::BTreeSet;

use app::infrastructure::claims::{ClaimRecord, DatabaseClaimQueries, DatabaseClaims};
use app::infrastructure::events::Reimbursement;
use app::infrastructure::exchange_rates::FrankfurterRates;
use app::infrastructure::users::User;
use application::queries::{ClaimQueries, ClaimScope};
use application::{ClaimStore, ExchangeRates, SaveError, Stored};
use domain::{
    Approval, ApprovedClaim, Category, Claim, ClaimDetails, ClaimEvent, Currency, Description, EmployeeId, Euros,
    Expense, Money, NonEmpty, PendingClaim, Rate, RejectedClaim, RejectionReason, ReviewReason, Title, ValuedExpense,
};
use laravel::db;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel::time::Timestamp;
use serde_json::json;

fn at(time: &str) -> Timestamp {
    time.parse().unwrap()
}

fn details(claimant: &User) -> ClaimDetails {
    let expense = Expense {
        description: Description::parse("Hotel").unwrap(),
        category: Category::Lodging,
        amount: Money::new(54_000, Currency::Usd).unwrap(),
        incurred_on: "2026-12-20".parse().unwrap(),
        receipt: None,
    };
    let expenses = NonEmpty::new(
        ValuedExpense::new(expense, Rate::from_millionths(1_080_000).unwrap()),
        vec![],
    );

    ClaimDetails::restore(
        claimant.employee().id,
        Title::parse("Visit").unwrap(),
        at("2026-12-21T09:00:00Z"),
        expenses,
    )
}

fn reasons() -> NonEmpty<ReviewReason> {
    NonEmpty::new(
        ReviewReason::AboveAutoApprovalLimit {
            limit: Euros::from_cents(25_000),
        },
        vec![ReviewReason::MissingReceipt { line: 0 }],
    )
}

fn approved_event(claimant: &User) -> ClaimEvent {
    ClaimEvent::Approved {
        claimant: EmployeeId(claimant.id),
        total: Euros::from_cents(50_000),
    }
}

/// The queue has no table, so pushing the listener that sends the email fails after the commit.
fn app_with_a_broken_queue() -> Application {
    app::testing::configure()
        .with_envs([("QUEUE_CONNECTION", "database")])
        .create()
}

#[laravel::test(app = app_with_a_broken_queue)]
async fn a_failure_after_the_commit_does_not_hide_that_the_claim_was_saved() {
    let (ana, marta) = people().await;
    let claim = Claim::PendingReview(PendingClaim::restore(details(&ana), reasons()));
    let id = DatabaseClaims.add(&claim, &[]).await.unwrap();
    db::query!("drop table jobs").statement().await.unwrap();

    let explanation = RejectionReason::parse("Book through the agency.").unwrap();
    let rejected = RejectedClaim::restore(
        details(&ana),
        reasons(),
        marta.employee().id,
        explanation.clone(),
        at("2026-12-22T09:00:00Z"),
    );
    let event = ClaimEvent::Rejected {
        claimant: ana.employee().id,
        explanation,
    };
    let saved = Stored {
        id,
        version: 1,
        state: Claim::Rejected(rejected),
    };

    DatabaseClaims.save(&saved, &[event]).await.unwrap();

    assert_eq!(DatabaseClaims.find(id).await.unwrap().unwrap().state, saved.state);
}

async fn people() -> (User, User) {
    (
        User::factory().create().await.unwrap(),
        User::factory().manager().create().await.unwrap(),
    )
}

#[laravel::test]
async fn every_state_survives_the_round_trip(app: Application) {
    let _ = &app;
    let (ana, marta) = people().await;
    let now = at("2026-12-25T10:00:00Z");
    let reviewer = marta.employee().id;
    let explanation = RejectionReason::parse("Book through the agency.").unwrap();

    for claim in [
        Claim::PendingReview(PendingClaim::restore(details(&ana), reasons())),
        Claim::Approved(ApprovedClaim::restore(details(&ana), Approval::WithinPolicy, now)),
        Claim::Approved(ApprovedClaim::restore(
            details(&ana),
            Approval::ByManager {
                reviewer,
                reasons: reasons(),
            },
            now,
        )),
        Claim::Rejected(RejectedClaim::restore(
            details(&ana),
            reasons(),
            reviewer,
            explanation,
            now,
        )),
    ] {
        let id = DatabaseClaims.add(&claim, &[]).await.unwrap();

        assert_eq!(
            DatabaseClaims.find(id).await.unwrap(),
            Some(Stored {
                id,
                version: 1,
                state: claim
            })
        );
    }
}

#[laravel::test]
async fn a_row_that_no_workflow_wrote_is_an_error(app: Application) {
    let _ = &app;
    let (ana, _) = people().await;
    let pending = Claim::PendingReview(PendingClaim::restore(details(&ana), reasons()));

    for change in [
        db::values! { "title": " " },
        db::values! { "status": "approved" },
        db::values! { "total_cents": 1 },
        db::values! { "review_reasons": "[]" },
        db::values! { "explanation": "Rejected?" },
    ] {
        let id = DatabaseClaims.add(&pending, &[]).await.unwrap();
        db::table("claims")
            .filter(db::col("id").eq(id.0))
            .update(change)
            .await
            .unwrap();

        let error = DatabaseClaims.find(id).await.unwrap_err();
        assert!(
            error
                .source
                .to_string()
                .starts_with(&format!("claim {} cannot be read", id.0)),
            "{}",
            error.source
        );
    }
}

#[laravel::test]
async fn only_the_first_of_two_writers_succeeds(app: Application) {
    let _ = &app;
    let (ana, marta) = people().await;
    let pending = Claim::PendingReview(PendingClaim::restore(details(&ana), reasons()));
    let id = DatabaseClaims.add(&pending, &[]).await.unwrap();
    let approval = Approval::ByManager {
        reviewer: marta.employee().id,
        reasons: reasons(),
    };
    let approved = Stored {
        id,
        version: 1,
        state: Claim::Approved(ApprovedClaim::restore(
            details(&ana),
            approval,
            at("2026-12-25T10:00:00Z"),
        )),
    };

    DatabaseClaims.save(&approved, &[approved_event(&ana)]).await.unwrap();
    let second = DatabaseClaims.save(&approved, &[approved_event(&ana)]).await;

    assert!(matches!(second, Err(SaveError::Conflict)));
    assert_eq!(DatabaseClaims.find(id).await.unwrap().unwrap().version, 2);
    assert_eq!(Reimbursement::query().count().await.unwrap(), 1);
}

#[laravel::test]
async fn a_claim_is_not_stored_when_its_reimbursement_fails(app: Application) {
    let _ = &app;
    let (ana, _) = people().await;
    let approved = Claim::Approved(ApprovedClaim::restore(
        details(&ana),
        Approval::WithinPolicy,
        at("2026-12-25T10:00:00Z"),
    ));

    // The second event breaks the unique index of `reimbursements`.
    let twice = [approved_event(&ana), approved_event(&ana)];
    assert!(DatabaseClaims.add(&approved, &twice).await.is_err());

    assert_eq!(ClaimRecord::query().count().await.unwrap(), 0);
    assert_eq!(Reimbursement::query().count().await.unwrap(), 0);
}

#[laravel::test]
async fn frankfurter_rates_become_domain_rates(app: Application) {
    let _ = &app;
    let http = client::fake()
        .with(
            "api.frankfurter.dev/*",
            json!({ "base": "EUR", "rates": { "USD": 1.0695, "GBP": 0.83718 } }),
        )
        .prevent_stray_requests();

    let asked = BTreeSet::from([Currency::Usd, Currency::Gbp, Currency::Chf]);
    let rates = FrankfurterRates.current(&asked).await.unwrap();

    assert_eq!(rates.of(Currency::Usd), Rate::from_millionths(1_069_500));
    assert_eq!(rates.of(Currency::Gbp), Rate::from_millionths(837_180));
    assert_eq!(rates.of(Currency::Chf), None);
    http.assert_sent_count(1);
}

#[laravel::test]
async fn an_unavailable_rate_service_is_a_port_failure(app: Application) {
    let _ = &app;
    let _http = client::fake().with("api.frankfurter.dev/*", 503);

    assert!(
        FrankfurterRates
            .current(&BTreeSet::from([Currency::Usd]))
            .await
            .is_err()
    );
}

#[laravel::test]
async fn detail_scopes_are_applied_before_reconstructing_a_claim(app: Application) {
    let _ = &app;
    let (ana, other) = people().await;
    let pending = Claim::PendingReview(PendingClaim::restore(details(&ana), reasons()));
    let id = DatabaseClaims.add(&pending, &[]).await.unwrap();
    db::table("claims")
        .filter(db::col("id").eq(id.0))
        .update(db::values! { "total_cents": 1 })
        .await
        .unwrap();

    let rows = DatabaseClaimQueries.list_by_claimant(ana.employee().id).await.unwrap();
    assert_eq!(rows[0].total, Euros::from_cents(1));
    let hidden = DatabaseClaimQueries
        .details(id, ClaimScope::OwnedBy(other.employee().id))
        .await
        .unwrap();
    assert!(hidden.is_none());
    assert!(DatabaseClaimQueries.details(id, ClaimScope::All).await.is_err());
}
