//! The Inertia response contract. Field names and exchange rate units belong to the web interface.

use application::queries::{ClaimDetailsReadModel, ClaimStatus, ClaimSummary};
use domain::{ReviewReason, ValuedExpense};
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::Serialize;

#[derive(Serialize)]
#[serde(rename_all = "snake_case")]
enum ClaimStatusView {
    PendingReview,
    Approved,
    Rejected,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ClaimSummaryView {
    id: i64,
    title: String,
    status: ClaimStatusView,
    claimant: Option<String>,
    submitted_at: Timestamp,
    expense_count: usize,
    total_cents: i64,
}

impl From<ClaimSummary> for ClaimSummaryView {
    fn from(summary: ClaimSummary) -> Self {
        Self {
            id: summary.id.0,
            title: summary.title,
            status: match summary.status {
                ClaimStatus::PendingReview => ClaimStatusView::PendingReview,
                ClaimStatus::Approved => ClaimStatusView::Approved,
                ClaimStatus::Rejected => ClaimStatusView::Rejected,
            },
            claimant: summary.claimant,
            submitted_at: summary.submitted_at,
            expense_count: summary.expense_count,
            total_cents: summary.total.cents(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ExpenseView {
    description: String,
    category: &'static str,
    amount_cents: i64,
    currency: &'static str,
    incurred_on: Date,
    receipt: Option<String>,
    exchange_rate: String,
    value_cents: i64,
}

impl From<ValuedExpense> for ExpenseView {
    fn from(line: ValuedExpense) -> Self {
        let expense = line.expense;
        let rate = line.rate.millionths();
        Self {
            description: expense.description.to_string(),
            category: expense.category.name(),
            amount_cents: expense.amount.cents(),
            currency: expense.amount.currency().code(),
            incurred_on: expense.incurred_on,
            receipt: expense.receipt.map(|number| number.to_string()),
            exchange_rate: format!("{}.{:06}", rate / 1_000_000, rate % 1_000_000),
            value_cents: line.value.cents(),
        }
    }
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
enum ReviewReasonView {
    AboveAutoApprovalLimit { limit_cents: i64 },
    MissingReceipt { line: usize },
}

impl From<ReviewReason> for ReviewReasonView {
    fn from(reason: ReviewReason) -> Self {
        match reason {
            ReviewReason::AboveAutoApprovalLimit { limit } => Self::AboveAutoApprovalLimit {
                limit_cents: limit.cents(),
            },
            ReviewReason::MissingReceipt { line } => Self::MissingReceipt { line },
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ClaimPage {
    #[serde(flatten)]
    summary: ClaimSummaryView,
    expenses: Vec<ExpenseView>,
    review_reasons: Vec<ReviewReasonView>,
    reviewer: Option<String>,
    decided_at: Option<Timestamp>,
    explanation: Option<String>,
}

impl From<ClaimDetailsReadModel> for ClaimPage {
    fn from(details: ClaimDetailsReadModel) -> Self {
        Self {
            summary: details.summary.into(),
            expenses: details.expenses.into_iter().map(ExpenseView::from).collect(),
            review_reasons: details.review_reasons.into_iter().map(ReviewReasonView::from).collect(),
            reviewer: details.reviewer,
            decided_at: details.decided_at,
            explanation: details.explanation,
        }
    }
}
