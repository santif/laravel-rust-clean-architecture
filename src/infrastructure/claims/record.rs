//! The `claims` table and its translation to and from the domain.
//!
//! Every state shares one table. A column that a state does not use is null, and `TryFrom` checks the combinations.

use application::Stored;
use domain::{
    Approval, ApprovedClaim, Category, Claim, ClaimDetails, ClaimId, Currency, Description, EmployeeId, Euros, Expense,
    Money, NonEmpty, PendingClaim, Rate, ReceiptNumber, RejectedClaim, RejectionReason, ReviewReason, Title,
    ValidationErrorKind, ValuedExpense,
};
use laravel::db;
use laravel::model::{BelongsTo, Fill, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use laravel::time::civil::Date;
use serde::{Deserialize, Serialize};

use crate::infrastructure::users::User;

#[model(table = "claims")]
pub struct ClaimRecord {
    pub id: i64,
    pub claimant_id: i64,
    pub title: String,
    pub status: StatusColumn,
    pub submitted_at: Timestamp,
    pub expenses: db::Json<Vec<ExpenseJson>>,
    pub total_cents: i64,
    pub review_reasons: Option<db::Json<Vec<ReviewReasonJson>>>,
    pub reviewer_id: Option<i64>,
    pub decided_at: Option<Timestamp>,
    pub explanation: Option<String>,
    pub version: i64,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub claimant: BelongsTo<User>,
    #[belongs_to]
    pub reviewer: BelongsTo<Option<User>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum StatusColumn {
    PendingReview,
    Approved,
    Rejected,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ExpenseJson {
    pub description: String,
    pub category: String,
    pub amount_cents: i64,
    pub currency: String,
    pub incurred_on: Date,
    pub receipt: Option<String>,
    pub rate_millionths: i64,
    pub value_cents: i64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ReviewReasonJson {
    AboveAutoApprovalLimit { limit_cents: i64 },
    MissingReceipt { line: usize },
}

/// The columns that a claim determines, without the ones that belong to the row itself.
#[derive(Fill)]
#[fills(ClaimRecord)]
pub struct ClaimColumns {
    claimant_id: i64,
    title: String,
    status: StatusColumn,
    submitted_at: Timestamp,
    expenses: Vec<ExpenseJson>,
    total_cents: i64,
    review_reasons: Option<Vec<ReviewReasonJson>>,
    reviewer_id: Option<i64>,
    decided_at: Option<Timestamp>,
    explanation: Option<String>,
}

impl From<&Claim> for ClaimColumns {
    fn from(claim: &Claim) -> Self {
        let details = claim.details();
        let columns = Self {
            claimant_id: details.claimant.0,
            title: details.title.to_string(),
            status: StatusColumn::PendingReview,
            submitted_at: details.submitted_at,
            expenses: details.expenses.iter().map(ExpenseJson::from).collect(),
            total_cents: details.total.cents(),
            review_reasons: None,
            reviewer_id: None,
            decided_at: None,
            explanation: None,
        };

        match claim {
            Claim::PendingReview(claim) => Self {
                review_reasons: Some(reasons_to_json(&claim.reasons)),
                ..columns
            },
            Claim::Approved(claim) => {
                let (review_reasons, reviewer_id) = match &claim.approval {
                    Approval::WithinPolicy => (None, None),
                    Approval::ByManager { reviewer, reasons } => (Some(reasons_to_json(reasons)), Some(reviewer.0)),
                };

                Self {
                    status: StatusColumn::Approved,
                    review_reasons,
                    reviewer_id,
                    decided_at: Some(claim.approved_at),
                    ..columns
                }
            }
            Claim::Rejected(claim) => Self {
                status: StatusColumn::Rejected,
                review_reasons: Some(reasons_to_json(&claim.reasons)),
                reviewer_id: Some(claim.reviewer.0),
                decided_at: Some(claim.rejected_at),
                explanation: Some(claim.explanation.to_string()),
                ..columns
            },
        }
    }
}

/// A row that no workflow could have written.
#[derive(Debug, thiserror::Error)]
#[error("claim {id} cannot be read: {defect}")]
pub struct CorruptClaim {
    id: i64,
    defect: Defect,
}

#[derive(Debug, thiserror::Error)]
enum Defect {
    #[error("invalid stored value: {0:?}")]
    Value(ValidationErrorKind),
    #[error("a list that needs an element is empty")]
    EmptyList,
    #[error("an exchange rate is not positive")]
    Rate,
    #[error("the total differs from the sum of the expenses")]
    Total,
    #[error("the columns do not match the status")]
    Columns,
}

impl From<ValidationErrorKind> for Defect {
    fn from(kind: ValidationErrorKind) -> Self {
        Self::Value(kind)
    }
}

impl TryFrom<&ClaimRecord> for Stored<Claim> {
    type Error = CorruptClaim;

    fn try_from(record: &ClaimRecord) -> Result<Self, CorruptClaim> {
        let state = to_claim(record).map_err(|defect| CorruptClaim { id: record.id, defect })?;

        Ok(Self {
            id: ClaimId(record.id),
            version: record.version,
            state,
        })
    }
}

fn to_claim(record: &ClaimRecord) -> Result<Claim, Defect> {
    let expenses = record.expenses.iter().map(to_expense).collect::<Result<_, _>>()?;
    let details = ClaimDetails::restore(
        EmployeeId(record.claimant_id),
        Title::parse(&record.title)?,
        record.submitted_at,
        NonEmpty::from_vec(expenses).ok_or(Defect::EmptyList)?,
    );

    if details.total != Euros::from_cents(record.total_cents) {
        return Err(Defect::Total);
    }

    let reasons = record
        .review_reasons
        .as_ref()
        .map(|reasons| reasons_from_json(reasons))
        .transpose()?;
    let reviewer = record.reviewer_id.map(EmployeeId);

    match (record.status, reasons, reviewer, record.decided_at, &record.explanation) {
        (StatusColumn::PendingReview, Some(reasons), None, None, None) => {
            Ok(Claim::PendingReview(PendingClaim::restore(details, reasons)))
        }
        (StatusColumn::Approved, None, None, Some(at), None) => Ok(Claim::Approved(ApprovedClaim::restore(
            details,
            Approval::WithinPolicy,
            at,
        ))),
        (StatusColumn::Approved, Some(reasons), Some(reviewer), Some(at), None) => Ok(Claim::Approved(
            ApprovedClaim::restore(details, Approval::ByManager { reviewer, reasons }, at),
        )),
        (StatusColumn::Rejected, Some(reasons), Some(reviewer), Some(at), Some(explanation)) => {
            let explanation = RejectionReason::parse(explanation)?;

            Ok(Claim::Rejected(RejectedClaim::restore(
                details,
                reasons,
                reviewer,
                explanation,
                at,
            )))
        }
        _ => Err(Defect::Columns),
    }
}

impl From<&ValuedExpense> for ExpenseJson {
    fn from(line: &ValuedExpense) -> Self {
        let Expense {
            description,
            category,
            amount,
            incurred_on,
            receipt,
        } = &line.expense;

        Self {
            description: description.to_string(),
            category: category.name().to_owned(),
            amount_cents: amount.cents(),
            currency: amount.currency().code().to_owned(),
            incurred_on: *incurred_on,
            receipt: receipt.as_ref().map(ToString::to_string),
            rate_millionths: line.rate.millionths(),
            value_cents: line.value.cents(),
        }
    }
}

fn to_expense(json: &ExpenseJson) -> Result<ValuedExpense, Defect> {
    let expense = Expense {
        description: Description::parse(&json.description)?,
        category: Category::parse(&json.category)?,
        amount: Money::new(json.amount_cents, Currency::parse(&json.currency)?)?,
        incurred_on: json.incurred_on,
        receipt: json.receipt.as_deref().map(ReceiptNumber::parse).transpose()?,
    };
    let rate = Rate::from_millionths(json.rate_millionths).ok_or(Defect::Rate)?;

    Ok(ValuedExpense::restore(
        expense,
        rate,
        Euros::from_cents(json.value_cents),
    ))
}

fn reasons_to_json(reasons: &NonEmpty<ReviewReason>) -> Vec<ReviewReasonJson> {
    reasons
        .iter()
        .map(|reason| match *reason {
            ReviewReason::AboveAutoApprovalLimit { limit } => ReviewReasonJson::AboveAutoApprovalLimit {
                limit_cents: limit.cents(),
            },
            ReviewReason::MissingReceipt { line } => ReviewReasonJson::MissingReceipt { line },
        })
        .collect()
}

fn reasons_from_json(reasons: &[ReviewReasonJson]) -> Result<NonEmpty<ReviewReason>, Defect> {
    let reasons = reasons
        .iter()
        .map(|reason| match *reason {
            ReviewReasonJson::AboveAutoApprovalLimit { limit_cents } => ReviewReason::AboveAutoApprovalLimit {
                limit: Euros::from_cents(limit_cents),
            },
            ReviewReasonJson::MissingReceipt { line } => ReviewReason::MissingReceipt { line },
        })
        .collect();

    NonEmpty::from_vec(reasons).ok_or(Defect::EmptyList)
}
