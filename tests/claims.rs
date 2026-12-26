//! What a person can do with claims, checked over HTTP against the layered application and against the baseline.

mod baseline;

use std::collections::BTreeSet;
use std::sync::Arc;

use app::infrastructure::claims::{ClaimRecord, StatusColumn};
use app::infrastructure::events::{ClaimWasRejected, Reimbursement};
use app::infrastructure::users::User;
use application::{ExchangeRates, PortFailure};
use async_trait::async_trait;
use domain::{Currency, Rates};
use laravel::db;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;
use serde_json::{Value, json};

async fn staff() -> User {
    User::factory().create().await.unwrap()
}

async fn manager() -> User {
    User::factory().manager().create().await.unwrap()
}

fn expense(amount: &str, currency: &str) -> Value {
    json!({
        "description": "Hotel",
        "category": "lodging",
        "amount": amount,
        "currency": currency,
        "incurred_on": laravel::now().date(),
        "receipt": "R-1",
    })
}

fn claim(expenses: &[Value]) -> Value {
    json!({ "title": "Customer visit", "expenses": expenses })
}

async fn only_claim() -> ClaimRecord {
    ClaimRecord::query().first_or_fail().await.unwrap()
}

async fn a_claim_within_policy_is_approved_and_reimbursed(app: Application, prefix: &str) {
    let ana = staff().await;

    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[expense("108.00", "USD")]))
        .await
        .assert_redirect_to(format!("{prefix}/claims/1"));

    let stored = only_claim().await;
    assert_eq!(
        (stored.claimant_id, stored.status, stored.total_cents),
        (ana.id, StatusColumn::Approved, 10_000)
    );

    app.get(format!("{prefix}/claims/1"))
        .acting_as(&ana)
        .await
        .assert_inertia()
        .equals("claim.status", "approved")
        .equals("claim.reviewer", Value::Null)
        .equals("claim.reviewReasons", json!([]))
        .equals("canReview", false);

    let reimbursement = Reimbursement::query().first_or_fail().await.unwrap();
    assert_eq!(
        (
            reimbursement.claim_id,
            reimbursement.employee_id,
            reimbursement.amount_cents
        ),
        (stored.id, ana.id, 10_000)
    );
}

async fn amounts_follow_the_decimal_format_and_limits(app: Application, prefix: &str) {
    let ana = staff().await;
    for amount in [".50", "10.", "+10", "1e2", "0", "10.000", "1000000.01"] {
        app.post(format!("{prefix}/claims"))
            .acting_as(&ana)
            .json(claim(&[expense(amount, "EUR")]))
            .await
            .assert_invalid(&["expenses.0.amount"]);
    }
    assert_eq!(ClaimRecord::query().count().await.unwrap(), 0);

    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[
            expense("10", "EUR"),
            expense("1.5", "EUR"),
            expense("0.01", "EUR"),
        ]))
        .await
        .assert_redirect();
    assert_eq!(only_claim().await.total_cents, 1_151);
    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[expense("1000000.00", "EUR")]))
        .await
        .assert_redirect();
    assert_eq!(ClaimRecord::find_or_fail(2).await.unwrap().total_cents, 100_000_000);
}

async fn rounding_each_expense_can_change_the_approval_decision(app: Application, prefix: &str) {
    let ana = staff().await;
    // Both claims are for $270.01 at $1.08 per euro, with receipts for every expense.
    for expenses in [
        vec![expense("135.07", "USD"), expense("134.94", "USD")],
        vec![expense("270.01", "USD")],
    ] {
        app.post(format!("{prefix}/claims"))
            .acting_as(&ana)
            .json(claim(&expenses))
            .await
            .assert_redirect();
    }
    let split = ClaimRecord::find_or_fail(1).await.unwrap();
    let single = ClaimRecord::find_or_fail(2).await.unwrap();
    assert_eq!((split.total_cents, split.status), (25_000, StatusColumn::Approved));
    assert_eq!(
        (single.total_cents, single.status),
        (25_001, StatusColumn::PendingReview)
    );
    assert_eq!(Reimbursement::query().count().await.unwrap(), 1);
    assert_eq!(Reimbursement::query().first_or_fail().await.unwrap().claim_id, split.id);
}

async fn the_form_receives_each_validation_error_on_its_field(app: Application, prefix: &str) {
    let ana = staff().await;
    let empty = json!({ "title": "", "expenses": [{}] });

    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .from("/claims/new")
        .json(empty)
        .await
        .assert_invalid(&[
            "title",
            "expenses.0.description",
            "expenses.0.category",
            "expenses.0.amount",
            "expenses.0.currency",
            "expenses.0.incurred_on",
        ]);
    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[]))
        .await
        .assert_invalid(&["expenses"]);

    assert_eq!(ClaimRecord::query().count().await.unwrap(), 0);
}

#[laravel::test]
async fn validation_messages_follow_the_field_and_the_rule_parameters(app: Application) {
    let ana = staff().await;
    let mut old = expense("0", "XXX");
    old["incurred_on"] = json!(laravel::now().date() - 91.days());
    old["receipt"] = json!("X".repeat(41));

    app.post("/claims")
        .acting_as(&ana)
        .json(json!({ "title": "", "expenses": [expense("10.00", "EUR"), old] }))
        .await
        .assert_invalid_messages(&[
            ("title", "Fill in this field."),
            ("expenses.1.amount", "The amount must be greater than zero."),
            ("expenses.1.currency", "Choose one of the listed currencies."),
            (
                "expenses.1.incurred_on",
                "Expenses older than 90 days cannot be claimed.",
            ),
            ("expenses.1.receipt", "Use 40 characters or fewer."),
        ])
        .assert_valid(&["expenses.0.amount", "expenses.0.incurred_on"]);
}

#[laravel::test]
async fn rejection_uses_the_explanation_limit_and_preserves_the_pending_claim(app: Application) {
    let (ana, marta) = (staff().await, manager().await);
    app.post("/claims")
        .acting_as(&ana)
        .json(claim(&[expense("400.00", "EUR")]))
        .await
        .assert_redirect();

    app.post("/claims/1/rejection")
        .acting_as(&marta)
        .json(json!({ "explanation": "X".repeat(501) }))
        .await
        .assert_invalid_messages(&[("explanation", "Use 500 characters or fewer.")]);

    assert_eq!(only_claim().await.status, StatusColumn::PendingReview);
}

async fn a_manager_approves_a_pending_claim(app: Application, prefix: &str) {
    let (ana, marta) = (staff().await, manager().await);
    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[expense("400.00", "EUR")]))
        .await
        .assert_redirect();
    assert_eq!(only_claim().await.status, StatusColumn::PendingReview);
    assert_eq!(Reimbursement::query().count().await.unwrap(), 0);

    app.get(format!("{prefix}/reviews"))
        .acting_as(&marta)
        .await
        .assert_inertia()
        .has_count("claims", 1);
    app.post(format!("{prefix}/claims/1/approval"))
        .acting_as(&marta)
        .await
        .assert_redirect_to(format!("{prefix}/claims/1"));

    let stored = only_claim().await;
    assert_eq!(
        (stored.status, stored.reviewer_id, stored.version),
        (StatusColumn::Approved, Some(marta.id), 2)
    );
    assert_eq!(Reimbursement::query().count().await.unwrap(), 1);
    app.get(format!("{prefix}/reviews"))
        .acting_as(&marta)
        .await
        .assert_inertia()
        .has_count("claims", 0);
}

async fn a_rejection_keeps_the_explanation_and_tells_the_claimant(app: Application, prefix: &str) {
    let mails = laravel::mail::fake();
    let (ana, marta) = (staff().await, manager().await);
    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[expense("400.00", "EUR")]))
        .await;

    app.post(format!("{prefix}/claims/1/rejection"))
        .acting_as(&marta)
        .json(json!({}))
        .await
        .assert_invalid(&["explanation"]);
    assert_eq!(only_claim().await.status, StatusColumn::PendingReview);

    app.post(format!("{prefix}/claims/1/rejection"))
        .acting_as(&marta)
        .json(json!({ "explanation": "Book through the agency." }))
        .await
        .assert_redirect_to(format!("{prefix}/claims/1"));

    let stored = only_claim().await;
    assert_eq!(stored.status, StatusColumn::Rejected);
    assert_eq!(stored.explanation.as_deref(), Some("Book through the agency."));
    assert_eq!(Reimbursement::query().count().await.unwrap(), 0);
    mails.assert_sent::<ClaimWasRejected>();
    app.get(format!("{prefix}/claims/1"))
        .acting_as(&ana)
        .await
        .assert_inertia()
        .equals("claim.status", "rejected")
        .equals("claim.reviewer", &marta.name)
        .equals("claim.explanation", "Book through the agency.")
        .equals("canReview", false);
}

async fn staff_and_claimants_cannot_review(app: Application, prefix: &str) {
    let (ana, marta) = (staff().await, manager().await);
    app.post(format!("{prefix}/claims"))
        .acting_as(&marta)
        .json(claim(&[expense("400.00", "EUR")]))
        .await;

    for (user, message) in [
        (&ana, "Only managers review claims."),
        (&marta, "You cannot review your own claim."),
    ] {
        app.post(format!("{prefix}/claims/1/approval"))
            .acting_as(user)
            .header("accept", "application/json")
            .await
            .assert_forbidden()
            .assert_json_path("message", message);
        app.post(format!("{prefix}/claims/1/rejection"))
            .acting_as(user)
            .header("accept", "application/json")
            .json(json!({ "explanation": "No." }))
            .await
            .assert_forbidden()
            .assert_json_path("message", message);
    }

    assert_eq!(only_claim().await.status, StatusColumn::PendingReview);
    app.get(format!("{prefix}/claims/1"))
        .acting_as(&marta)
        .await
        .assert_inertia()
        .equals("canReview", false);
    app.get(format!("{prefix}/reviews"))
        .acting_as(&marta)
        .await
        .assert_inertia()
        .has_count("claims", 0);
    app.get(format!("{prefix}/reviews"))
        .acting_as(&ana)
        .await
        .assert_forbidden();
    app.post(format!("{prefix}/claims/99/approval"))
        .acting_as(&marta)
        .await
        .assert_not_found();
}

async fn staff_learn_nothing_from_a_review_of_any_claim(app: Application, prefix: &str) {
    let (ana, bruno, marta) = (staff().await, staff().await, manager().await);
    for _ in 0..2 {
        app.post(format!("{prefix}/claims"))
            .acting_as(&ana)
            .json(claim(&[expense("400.00", "EUR")]))
            .await
            .assert_redirect();
    }
    app.post(format!("{prefix}/claims/2/approval")).acting_as(&marta).await;

    // The first claim is pending, the second one is approved and the last one does not exist.
    for id in [1, 2, 99] {
        app.post(format!("{prefix}/claims/{id}/approval"))
            .acting_as(&bruno)
            .await
            .assert_forbidden();
        app.post(format!("{prefix}/claims/{id}/rejection"))
            .acting_as(&bruno)
            .json(json!({ "explanation": "No." }))
            .await
            .assert_forbidden();
    }
}

async fn a_decided_claim_is_final_even_when_the_manager_is_the_claimant(app: Application, prefix: &str) {
    let marta = manager().await;
    app.post(format!("{prefix}/claims"))
        .acting_as(&marta)
        .json(claim(&[expense("10.00", "EUR")]))
        .await
        .assert_redirect();

    for action in ["approval", "rejection"] {
        app.post(format!("{prefix}/claims/1/{action}"))
            .acting_as(&marta)
            .json(json!({ "explanation": "Too late." }))
            .follow_redirects()
            .await
            .assert_inertia()
            .flash("toast", "This claim was already reviewed. Nothing changed.")
            .equals("claim.status", "approved");
    }
    let stored = only_claim().await;
    assert_eq!((stored.version, stored.status), (1, StatusColumn::Approved));
    assert_eq!(Reimbursement::query().count().await.unwrap(), 1);
}

async fn a_second_review_changes_nothing(app: Application, prefix: &str) {
    let (ana, marta) = (staff().await, manager().await);
    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[expense("400.00", "EUR")]))
        .await;
    app.post(format!("{prefix}/claims/1/approval")).acting_as(&marta).await;

    app.post(format!("{prefix}/claims/1/rejection"))
        .acting_as(&marta)
        .json(json!({ "explanation": "Too late." }))
        .follow_redirects()
        .await
        .assert_inertia()
        .flash("toast", "This claim was already reviewed. Nothing changed.")
        .equals("claim.status", "approved");

    assert_eq!(only_claim().await.version, 2);
}

async fn a_claim_is_visible_to_its_claimant_and_to_managers(app: Application, prefix: &str) {
    let (ana, bruno, marta) = (staff().await, staff().await, manager().await);
    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[expense("400.00", "EUR")]))
        .await;

    app.get(format!("{prefix}/claims/1"))
        .acting_as(&ana)
        .await
        .assert_inertia()
        .equals("canReview", false);
    app.get(format!("{prefix}/claims/1"))
        .acting_as(&marta)
        .await
        .assert_inertia()
        .equals("canReview", true);
    let answers = async |path: &str| {
        let response = app
            .get(format!("{prefix}{path}"))
            .acting_as(&bruno)
            .header("accept", "application/json")
            .await;
        response.assert_not_found();
        response.text()
    };
    assert_eq!(answers("/claims/1").await, answers("/claims/99").await);
    app.get(if prefix.is_empty() { "/" } else { prefix })
        .acting_as(&bruno)
        .await
        .assert_inertia()
        .has_count("claims", 0);
}

async fn claim_lists_are_scoped_and_ordered(app: Application, prefix: &str) {
    let (ana, bruno, marta) = (staff().await, staff().await, manager().await);
    for (user, amount) in [
        (&ana, "400.00"),
        (&marta, "500.00"),
        (&bruno, "600.00"),
        (&ana, "10.00"),
    ] {
        app.post(format!("{prefix}/claims"))
            .acting_as(user)
            .json(claim(&[expense(amount, "EUR")]))
            .await
            .assert_redirect();
    }
    app.get(if prefix.is_empty() { "/" } else { prefix })
        .acting_as(&ana)
        .await
        .assert_inertia()
        .component("Claims/Index")
        .has_count("claims", 2)
        .equals("claims.0.id", 4)
        .equals("claims.0.totalCents", 1000)
        .equals("claims.0.expenseCount", 1)
        .equals("claims.1.id", 1)
        .missing("claims.1.expenses");
    app.get(format!("{prefix}/reviews"))
        .acting_as(&marta)
        .await
        .assert_inertia()
        .component("Reviews/Index")
        .has_count("claims", 2)
        .equals("claims.0.id", 1)
        .equals("claims.0.claimant", &ana.name)
        .equals("claims.1.id", 3)
        .equals("claims.1.claimant", &bruno.name);
}

async fn the_detail_page_preserves_valuations_and_original_review_reasons(app: Application, prefix: &str) {
    let (ana, marta) = (staff().await, manager().await);
    let mut hotel = expense("324.00", "USD");
    hotel["receipt"] = Value::Null;
    let date = hotel["incurred_on"].clone();
    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[hotel]))
        .await
        .assert_redirect();

    let reasons = json!([
        { "kind": "above_auto_approval_limit", "limitCents": 25000 },
        { "kind": "missing_receipt", "line": 0 }
    ]);
    app.get(format!("{prefix}/claims/1"))
        .acting_as(&marta)
        .await
        .assert_inertia()
        .component("Claims/Show")
        .equals("claim.status", "pending_review")
        .equals("claim.claimant", &ana.name)
        .equals("claim.totalCents", 30000)
        .equals(
            "claim.expenses",
            json!([{
                "description": "Hotel", "category": "lodging", "amountCents": 32400,
                "currency": "USD", "incurredOn": date, "receipt": null,
                "exchangeRate": "1.080000", "valueCents": 30000
            }]),
        )
        .equals("claim.reviewReasons", &reasons)
        .missing("claim.version")
        .equals("canReview", true);

    app.post(format!("{prefix}/claims/1/approval"))
        .acting_as(&marta)
        .follow_redirects()
        .await
        .assert_inertia()
        .equals("claim.status", "approved")
        .equals("claim.reviewReasons", reasons)
        .equals("claim.reviewer", &marta.name)
        .equals("canReview", false);
}

struct Offline;

#[async_trait]
impl ExchangeRates for Offline {
    async fn current(&self, _: &BTreeSet<Currency>) -> Result<Rates, PortFailure> {
        Err(PortFailure {
            context: "offline",
            source: "no network".into(),
        })
    }
}

async fn the_form_survives_an_outage_of_the_exchange_rates(app: Application, prefix: &str) {
    app.swap_as(Arc::new(Offline) as Arc<dyn ExchangeRates>);
    let ana = staff().await;

    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[expense("10.00", "USD")]))
        .await
        .assert_invalid(&["form"]);
    app.post(format!("{prefix}/claims"))
        .acting_as(&ana)
        .json(claim(&[expense("10.00", "EUR")]))
        .await
        .assert_redirect_to(format!("{prefix}/claims/1"));
}

#[laravel::test(app = baseline::create)]
async fn only_the_layered_detail_checks_that_the_total_matches_the_expenses(app: Application) {
    let (ana, bruno) = (staff().await, staff().await);
    app.post("/claims")
        .acting_as(&ana)
        .json(claim(&[expense("400.00", "EUR")]))
        .await
        .assert_redirect();
    db::table("claims")
        .filter(db::col("id").eq(1))
        .update(db::values! { "total_cents": 1 })
        .await
        .unwrap();

    for path in ["/claims/1", "/baseline/claims/1"] {
        app.get(path).acting_as(&bruno).await.assert_not_found();
    }
    app.get("/claims/1").acting_as(&ana).await.assert_status(500);
    app.get("/baseline/claims/1")
        .acting_as(&ana)
        .await
        .assert_inertia()
        .equals("claim.totalCents", 1)
        .equals("claim.expenses.0.valueCents", 40000);
}

/// The age limit comes from the configuration. The domain checks it together with the other rules, and the baseline checks
/// it in the handler, once the attributes have passed.
#[laravel::test(app = baseline::create)]
async fn the_versions_differ_in_when_they_report_an_old_expense(app: Application) {
    let ana = staff().await;
    let mut old = expense("10.00", "EUR");
    old["incurred_on"] = json!(laravel::now().date() - 91.days());
    let input = json!({ "title": "", "expenses": [old] });

    app.post("/claims")
        .acting_as(&ana)
        .json(input.clone())
        .await
        .assert_invalid(&["title", "expenses.0.incurred_on"]);
    app.post("/baseline/claims")
        .acting_as(&ana)
        .json(input.clone())
        .await
        .assert_invalid(&["title"])
        .assert_valid(&["expenses.0.incurred_on"]);

    app.post("/baseline/claims")
        .acting_as(&ana)
        .json(json!({ "title": "Customer visit", "expenses": input["expenses"] }))
        .await
        .assert_invalid(&["expenses.0.incurred_on"])
        .assert_valid(&["title"]);
}

#[laravel::test(app = baseline::with_database_queue)]
async fn a_queue_failure_changes_the_response_after_a_committed_rejection(app: Application) {
    let (ana, marta) = (staff().await, manager().await);
    db::query!("drop table jobs").statement().await.unwrap();

    for (prefix, id) in [("", 1), ("/baseline", 2)] {
        app.post(format!("{prefix}/claims"))
            .acting_as(&ana)
            .json(claim(&[expense("400.00", "EUR")]))
            .await
            .assert_redirect();
        let response = app
            .post(format!("{prefix}/claims/{id}/rejection"))
            .acting_as(&marta)
            .json(json!({ "explanation": "Book through the agency." }))
            .await;
        if prefix.is_empty() {
            response.assert_redirect_to(format!("/claims/{id}"));
        } else {
            response.assert_status(500);
        }
        let claim = ClaimRecord::find_or_fail(id).await.unwrap();
        assert_eq!(
            (claim.status, claim.reviewer_id),
            (StatusColumn::Rejected, Some(marta.id))
        );
    }
}

/// Both implementations serve the same Inertia components through independent GET and POST handlers.
macro_rules! check {
    ($($case:ident),+ $(,)?) => {
        mod layered {
            use laravel::testing::prelude::*;
            $(#[laravel::test]
            async fn $case(app: Application) {
                super::$case(app, "").await;
            })+
        }

        mod default_style {
            use laravel::testing::prelude::*;
            $(#[laravel::test(app = crate::baseline::create)]
            async fn $case(app: Application) {
                super::$case(app, "/baseline").await;
            })+
        }
    };
}

check![
    claim_lists_are_scoped_and_ordered,
    the_detail_page_preserves_valuations_and_original_review_reasons,
    a_claim_within_policy_is_approved_and_reimbursed,
    amounts_follow_the_decimal_format_and_limits,
    rounding_each_expense_can_change_the_approval_decision,
    the_form_receives_each_validation_error_on_its_field,
    a_manager_approves_a_pending_claim,
    a_rejection_keeps_the_explanation_and_tells_the_claimant,
    staff_and_claimants_cannot_review,
    staff_learn_nothing_from_a_review_of_any_claim,
    a_decided_claim_is_final_even_when_the_manager_is_the_claimant,
    a_second_review_changes_nothing,
    a_claim_is_visible_to_its_claimant_and_to_managers,
    the_form_survives_an_outage_of_the_exchange_rates,
];
