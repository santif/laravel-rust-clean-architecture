//! The submission of a claim: `UnvalidatedClaim` to `ValidatedClaim` to `ValuedClaim` to `Claim`.

use std::collections::BTreeSet;

use jiff::Timestamp;
use jiff::civil::Date;

use crate::money::parse_cents;
use crate::validation::{Validation, all, at, both};
use crate::{
    Approval, ApprovedClaim, Category, Claim, ClaimDetails, ClaimEvent, Currency, Description, EmployeeId, Expense,
    ExpenseField, Money, NonEmpty, PendingClaim, Policy, Rates, ReceiptNumber, ReviewReason, Title, ValidationError,
    ValidationErrorKind, ValidationLocation, ValuedExpense,
};

/// A claim as the employee wrote it.
#[derive(Clone, Debug)]
pub struct UnvalidatedClaim {
    pub claimant: EmployeeId,
    pub title: String,
    pub expenses: Vec<UnvalidatedExpense>,
}

#[derive(Clone, Debug)]
pub struct UnvalidatedExpense {
    pub description: String,
    pub category: String,
    pub amount: String,
    pub currency: String,
    pub incurred_on: String,
    pub receipt: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ValidatedClaim {
    pub claimant: EmployeeId,
    pub title: Title,
    pub expenses: NonEmpty<Expense>,
}

impl ValidatedClaim {
    /// The currencies whose rates the next step needs.
    pub fn foreign_currencies(&self) -> BTreeSet<Currency> {
        self.expenses
            .iter()
            .map(|expense| expense.amount.currency())
            .filter(|currency| *currency != Currency::Eur)
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ValuedClaim {
    pub claimant: EmployeeId,
    pub title: Title,
    pub expenses: NonEmpty<ValuedExpense>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MissingRate(pub Currency);

pub fn validate(
    claim: UnvalidatedClaim,
    policy: &Policy,
    today: Date,
) -> Result<ValidatedClaim, NonEmpty<ValidationError>> {
    let title = at(ValidationLocation::Title, Title::parse(&claim.title));
    let expenses = all(claim
        .expenses
        .iter()
        .enumerate()
        .map(|(line, expense)| validate_expense(line, expense, policy, today)))
    .and_then(|expenses| {
        at(
            ValidationLocation::Expenses,
            NonEmpty::from_vec(expenses).ok_or(ValidationErrorKind::NoExpenses),
        )
    });

    let (title, expenses) = both(title, expenses)?;

    Ok(ValidatedClaim {
        claimant: claim.claimant,
        title,
        expenses,
    })
}

fn validate_expense(line: usize, input: &UnvalidatedExpense, policy: &Policy, today: Date) -> Validation<Expense> {
    let field = |field| ValidationLocation::Expense { line, field };

    let description = at(field(ExpenseField::Description), Description::parse(&input.description));
    let category = at(field(ExpenseField::Category), Category::parse(&input.category));
    let cents = at(field(ExpenseField::Amount), parse_cents(&input.amount));
    let currency = at(field(ExpenseField::Currency), Currency::parse(&input.currency));
    let incurred_on = at(
        field(ExpenseField::IncurredOn),
        parse_date(&input.incurred_on, policy, today),
    );
    let receipt = at(
        field(ExpenseField::Receipt),
        input.receipt.as_deref().map(ReceiptNumber::parse).transpose(),
    );

    let amount = both(cents, currency)
        .and_then(|(cents, currency)| at(field(ExpenseField::Amount), Money::new(cents, currency)));
    let ((description, category), (amount, (incurred_on, receipt))) =
        both(both(description, category), both(amount, both(incurred_on, receipt)))?;

    Ok(Expense {
        description,
        category,
        amount,
        incurred_on,
        receipt,
    })
}

fn parse_date(raw: &str, policy: &Policy, today: Date) -> Result<Date, ValidationErrorKind> {
    // The parser accepts several formats, and only `2026-12-25` is written back as it was read.
    let date = raw
        .parse()
        .ok()
        .filter(|date: &Date| date.to_string() == raw)
        .ok_or(ValidationErrorKind::NotADate)?;
    let age = (today - date).get_days();

    match age {
        ..0 => Err(ValidationErrorKind::InTheFuture),
        _ if age > policy.max_age_days => Err(ValidationErrorKind::TooOld {
            max_age_days: policy.max_age_days,
        }),
        _ => Ok(date),
    }
}

pub fn value(claim: ValidatedClaim, rates: &Rates) -> Result<ValuedClaim, MissingRate> {
    let expenses = claim.expenses.try_map(|expense| {
        let currency = expense.amount.currency();
        let rate = rates.of(currency).ok_or(MissingRate(currency))?;

        Ok(ValuedExpense::new(expense, rate))
    })?;

    Ok(ValuedClaim {
        claimant: claim.claimant,
        title: claim.title,
        expenses,
    })
}

pub fn assess(claim: ValuedClaim, policy: &Policy, now: Timestamp) -> (Claim, NonEmpty<ClaimEvent>) {
    let details = ClaimDetails::restore(claim.claimant, claim.title, now, claim.expenses);

    match NonEmpty::from_vec(review_reasons(&details, policy)) {
        Some(reasons) => (
            Claim::PendingReview(PendingClaim { details, reasons }),
            NonEmpty::new(ClaimEvent::Submitted, vec![]),
        ),
        None => {
            let approved = ClaimEvent::Approved {
                claimant: details.claimant,
                total: details.total,
            };

            (
                Claim::Approved(ApprovedClaim {
                    details,
                    approval: Approval::WithinPolicy,
                    approved_at: now,
                }),
                NonEmpty::new(ClaimEvent::Submitted, vec![approved]),
            )
        }
    }
}

fn review_reasons(details: &ClaimDetails, policy: &Policy) -> Vec<ReviewReason> {
    let limit = policy.auto_approval_limit;
    let above_limit = (details.total > limit).then_some(ReviewReason::AboveAutoApprovalLimit { limit });
    let missing_receipts = details
        .expenses
        .iter()
        .enumerate()
        .filter(|(_, line)| line.expense.receipt.is_none() && line.value >= policy.receipt_required_from)
        .map(|(line, _)| ReviewReason::MissingReceipt { line });

    above_limit.into_iter().chain(missing_receipts).collect()
}
