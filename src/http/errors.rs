//! The errors of the use cases as HTTP responses.
//!
//! These are functions because Rust does not let this crate implement `From<SubmitClaimError> for laravel::Error`:
//! both types come from other crates.

use application::queries::QueryError;
use application::{ReviewClaimError, SubmitClaimError};
use domain::{ExpenseField, NonEmpty, ReviewRefused, ValidationError, ValidationErrorKind, ValidationLocation};
use laravel::validation::InvalidInput;

/// The key for messages that concern the whole form.
const FORM: &str = "form";

pub fn submission(error: SubmitClaimError) -> laravel::Error {
    match error {
        SubmitClaimError::Invalid(errors) => invalid_claim(errors).into(),
        SubmitClaimError::MissingRate(_) | SubmitClaimError::RatesUnavailable(_) => {
            laravel::report(laravel::Error::new(503, error));

            // Keep the form data so the employee can retry.
            let message = "The exchange rates are not available. Try again in a few minutes.";
            single(FORM, message.to_owned()).into()
        }
        SubmitClaimError::Failure(_) => laravel::Error::new(500, error),
    }
}

/// `None` means that someone else reviewed the claim first, which is a result to show and not an error.
pub fn review(error: ReviewClaimError) -> Option<laravel::Error> {
    match error {
        ReviewClaimError::NotPending => None,
        ReviewClaimError::NotFound => Some(laravel::abort(404)),
        ReviewClaimError::Refused(reason) => {
            let message = match reason {
                ReviewRefused::NotAManager => "Only managers review claims.",
                ReviewRefused::OwnClaim => "You cannot review your own claim.",
            };
            Some(laravel::abort_with(403, message))
        }
        ReviewClaimError::InvalidExplanation(kind) => Some(single("explanation", validation_message(kind)).into()),
        ReviewClaimError::Failure(_) => Some(laravel::Error::new(500, error)),
    }
}

fn single(field: &str, message: String) -> InvalidInput {
    let mut input = InvalidInput::new();
    input.add(field, message);
    input
}

fn invalid_claim(errors: NonEmpty<ValidationError>) -> InvalidInput {
    let mut input = InvalidInput::new();

    for ValidationError { location, kind } in errors {
        input.add(field_name(location), validation_message(kind));
    }

    input
}

fn validation_message(kind: ValidationErrorKind) -> String {
    match kind {
        ValidationErrorKind::Blank => "Fill in this field.".into(),
        ValidationErrorKind::TooLong { max } => format!("Use {max} characters or fewer."),
        ValidationErrorKind::NoExpenses => "Add at least one expense.".into(),
        ValidationErrorKind::UnknownCategory => "Choose one of the listed categories.".into(),
        ValidationErrorKind::NotAnAmount => "Write the amount as a number, such as 128.40.".into(),
        ValidationErrorKind::AmountNotPositive => "The amount must be greater than zero.".into(),
        ValidationErrorKind::AmountTooLarge => "The amount must be 1,000,000.00 or less.".into(),
        ValidationErrorKind::UnsupportedCurrency => "Choose one of the listed currencies.".into(),
        ValidationErrorKind::NotADate => "Choose a date.".into(),
        ValidationErrorKind::InTheFuture => "The date is in the future.".into(),
        ValidationErrorKind::TooOld { max_age_days } => {
            format!("Expenses older than {max_age_days} days cannot be claimed.")
        }
    }
}

/// The name that the form gives to a location of the domain.
fn field_name(location: ValidationLocation) -> String {
    match location {
        ValidationLocation::Title => "title".to_owned(),
        ValidationLocation::Expenses => "expenses".to_owned(),
        ValidationLocation::Expense { line, field } => {
            let field = match field {
                ExpenseField::Description => "description",
                ExpenseField::Category => "category",
                ExpenseField::Amount => "amount",
                ExpenseField::Currency => "currency",
                ExpenseField::IncurredOn => "incurred_on",
                ExpenseField::Receipt => "receipt",
            };

            format!("expenses.{line}.{field}")
        }
    }
}

pub fn query(error: QueryError) -> laravel::Error {
    match error {
        QueryError::NotFound => laravel::abort(404),
        QueryError::Forbidden => laravel::abort(403),
        QueryError::Failure(_) => laravel::Error::new(500, error),
    }
}
