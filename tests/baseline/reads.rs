//! Direct ORM-to-Inertia queries for the comparison. These routes run only in the baseline test app.

use app::infrastructure::claims::{ClaimRecord, ExpenseJson, ReviewReasonJson, StatusColumn};
use app::infrastructure::users::User;
use laravel::auth::Authenticated;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use serde_json::{Value, json};

fn summary(row: &ClaimRecord, claimant: Option<&str>) -> Value {
    json!({
        "id": row.id,
        "title": row.title,
        "status": row.status,
        "claimant": claimant,
        "submittedAt": row.submitted_at,
        "expenseCount": row.expenses.len(),
        "totalCents": row.total_cents,
    })
}

pub async fn index(user: Authenticated<User>) -> laravel::Result<Page> {
    let rows = ClaimRecord::query()
        .filter(ClaimRecord::claimant_id.eq(user.id))
        .order_by(ClaimRecord::id.desc())
        .get()
        .await?;
    let claims: Vec<_> = rows.iter().map(|row| summary(row, None)).collect();

    Ok(inertia::render("Claims/Index", props! { claims }))
}

pub async fn pending(user: Authenticated<User>) -> laravel::Result<Page> {
    if !user.is_manager() {
        laravel::abort!(403);
    }
    let rows = ClaimRecord::query()
        .with(ClaimRecord::claimant)
        .filter(ClaimRecord::status.eq(StatusColumn::PendingReview))
        .filter(ClaimRecord::claimant_id.ne(user.id))
        .order_by(ClaimRecord::id.asc())
        .get()
        .await?;
    let claims: Vec<_> = rows.iter().map(|row| summary(row, Some(&row.claimant.name))).collect();

    Ok(inertia::render("Reviews/Index", props! { claims }))
}

fn expense(line: &ExpenseJson) -> Value {
    let rate = line.rate_millionths;
    json!({
        "description": line.description,
        "category": line.category,
        "amountCents": line.amount_cents,
        "currency": line.currency,
        "incurredOn": line.incurred_on,
        "receipt": line.receipt,
        "exchangeRate": format!("{}.{:06}", rate / 1_000_000, rate % 1_000_000),
        "valueCents": line.value_cents,
    })
}

fn reason(value: &ReviewReasonJson) -> Value {
    match value {
        ReviewReasonJson::AboveAutoApprovalLimit { limit_cents } => {
            json!({ "kind": "above_auto_approval_limit", "limitCents": limit_cents })
        }
        ReviewReasonJson::MissingReceipt { line } => json!({ "kind": "missing_receipt", "line": line }),
    }
}

pub async fn show(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Page> {
    let mut query = ClaimRecord::query().filter(ClaimRecord::id.eq(id));
    if !user.is_manager() {
        query = query.filter(ClaimRecord::claimant_id.eq(user.id));
    }
    let row = query
        .with(ClaimRecord::claimant)
        .with(ClaimRecord::reviewer)
        .first()
        .await?
        .or_abort(404)?;

    let can_review = user.is_manager() && row.claimant_id != user.id && row.status == StatusColumn::PendingReview;
    let mut claim = summary(&row, Some(&row.claimant.name));
    claim["expenses"] = Value::Array(row.expenses.iter().map(expense).collect());
    claim["reviewReasons"] = Value::Array(
        row.review_reasons
            .iter()
            .flat_map(|items| items.iter())
            .map(reason)
            .collect(),
    );
    claim["reviewer"] = json!(row.reviewer.as_ref().map(|reviewer| &reviewer.name));
    claim["decidedAt"] = json!(row.decided_at);
    claim["explanation"] = json!(row.explanation);
    head::merge(Head::new().title(&row.title));

    Ok(inertia::render(
        "Claims/Show",
        props! { claim, canReview => can_review },
    ))
}
