use domain::{
    Approval, Claim, ClaimEvent, Currency, EmployeeId, Euros, ExpenseField, MissingRate, NonEmpty, Policy, Rate, Rates,
    ReceiptNumber, ReviewReason, UnvalidatedClaim, UnvalidatedExpense, ValidationError, ValidationErrorKind,
    ValidationLocation, assess, validate, value,
};
use jiff::Timestamp;
use jiff::civil::{Date, date};

const TODAY: Date = date(2026, 12, 25);

fn now() -> Timestamp {
    "2026-12-25T10:00:00Z".parse().unwrap()
}

fn policy() -> Policy {
    Policy {
        max_age_days: 90,
        auto_approval_limit: Euros::from_cents(25_000),
        receipt_required_from: Euros::from_cents(2_500),
    }
}

fn rates() -> Rates {
    Rates::from([(Currency::Usd, Rate::from_millionths(1_250_000).unwrap())])
}

fn taxi() -> UnvalidatedExpense {
    UnvalidatedExpense {
        description: "Taxi to the airport".into(),
        category: "travel".into(),
        amount: "20.00".into(),
        currency: "EUR".into(),
        incurred_on: "2026-12-20".into(),
        receipt: None,
    }
}

fn claim(expenses: Vec<UnvalidatedExpense>) -> UnvalidatedClaim {
    UnvalidatedClaim {
        claimant: EmployeeId(1),
        title: "Customer visit".into(),
        expenses,
    }
}

fn errors(claim: UnvalidatedClaim) -> Vec<ValidationError> {
    validate(claim, &policy(), TODAY).unwrap_err().into_iter().collect()
}

fn expense_errors(change: impl FnOnce(&mut UnvalidatedExpense)) -> Vec<(ExpenseField, ValidationErrorKind)> {
    let mut expense = taxi();
    change(&mut expense);

    errors(claim(vec![expense]))
        .into_iter()
        .map(|error| match error.location {
            ValidationLocation::Expense { line: 0, field } => (field, error.kind),
            other => panic!("unexpected location {other:?}"),
        })
        .collect()
}

fn submit(expenses: Vec<UnvalidatedExpense>) -> (Claim, Vec<ClaimEvent>) {
    let validated = validate(claim(expenses), &policy(), TODAY).unwrap();
    let valued = value(validated, &rates()).unwrap();
    let (claim, events) = assess(valued, &policy(), now());

    (claim, events.into_iter().collect())
}

#[test]
fn each_validation_error_identifies_its_location() {
    let broken = UnvalidatedExpense {
        description: "  ".into(),
        category: "gifts".into(),
        amount: "-3".into(),
        currency: "XXX".into(),
        incurred_on: "yesterday".into(),
        receipt: Some("R".repeat(41)),
    };

    let mut input = claim(vec![taxi(), broken]);
    input.title = String::new();

    let at = |field| ValidationLocation::Expense { line: 1, field };
    assert_eq!(
        errors(input),
        vec![
            ValidationError {
                location: ValidationLocation::Title,
                kind: ValidationErrorKind::Blank
            },
            ValidationError {
                location: at(ExpenseField::Description),
                kind: ValidationErrorKind::Blank
            },
            ValidationError {
                location: at(ExpenseField::Category),
                kind: ValidationErrorKind::UnknownCategory
            },
            ValidationError {
                location: at(ExpenseField::Amount),
                kind: ValidationErrorKind::NotAnAmount
            },
            ValidationError {
                location: at(ExpenseField::Currency),
                kind: ValidationErrorKind::UnsupportedCurrency
            },
            ValidationError {
                location: at(ExpenseField::IncurredOn),
                kind: ValidationErrorKind::NotADate
            },
            ValidationError {
                location: at(ExpenseField::Receipt),
                kind: ValidationErrorKind::TooLong { max: 40 }
            },
        ]
    );
}

#[test]
fn a_claim_needs_an_expense() {
    assert_eq!(
        errors(claim(vec![])),
        vec![ValidationError {
            location: ValidationLocation::Expenses,
            kind: ValidationErrorKind::NoExpenses
        }]
    );
}

#[test]
fn title_and_description_limits_count_characters_after_trimming() {
    let mut input = claim(vec![taxi()]);
    input.title = format!(" {} ", "é".repeat(80));
    input.expenses[0].description = format!(" {} ", "é".repeat(120));
    let validated = validate(input.clone(), &policy(), TODAY).unwrap();
    assert_eq!(validated.title.as_str(), "é".repeat(80));
    assert_eq!(
        validated.expenses.iter().next().unwrap().description.as_str(),
        "é".repeat(120)
    );

    input.title = "é".repeat(81);
    input.expenses[0].description = "é".repeat(121);
    assert_eq!(
        errors(input),
        vec![
            ValidationError {
                location: ValidationLocation::Title,
                kind: ValidationErrorKind::TooLong { max: 80 },
            },
            ValidationError {
                location: ValidationLocation::Expense {
                    line: 0,
                    field: ExpenseField::Description
                },
                kind: ValidationErrorKind::TooLong { max: 120 },
            },
        ]
    );
}

#[test]
fn receipt_numbers_are_trimmed_and_limited_to_40_characters() {
    let number = "é".repeat(40);
    let parsed = ReceiptNumber::parse(&format!(" {number} ")).unwrap();
    assert_eq!(parsed.as_str(), number);
    assert_eq!(parsed.to_string(), number);
    assert_eq!(ReceiptNumber::parse("  "), Err(ValidationErrorKind::Blank));
    assert_eq!(
        ReceiptNumber::parse(&"é".repeat(41)),
        Err(ValidationErrorKind::TooLong { max: 40 })
    );
}

#[test]
fn amounts_are_positive_decimals_with_two_places_at_most() {
    for (amount, kind) in [
        ("0", ValidationErrorKind::AmountNotPositive),
        ("0.00", ValidationErrorKind::AmountNotPositive),
        ("12.345", ValidationErrorKind::NotAnAmount),
        ("12,50", ValidationErrorKind::NotAnAmount),
        (".50", ValidationErrorKind::NotAnAmount),
        ("10.", ValidationErrorKind::NotAnAmount),
        ("+10", ValidationErrorKind::NotAnAmount),
        ("1e3", ValidationErrorKind::NotAnAmount),
        ("", ValidationErrorKind::NotAnAmount),
        (".", ValidationErrorKind::NotAnAmount),
        ("1000000.01", ValidationErrorKind::AmountTooLarge),
        ("99999999999999999999", ValidationErrorKind::AmountTooLarge),
    ] {
        assert_eq!(
            expense_errors(|expense| expense.amount = amount.into()),
            vec![(ExpenseField::Amount, kind)],
            "{amount}"
        );
    }

    for (amount, cents) in [
        ("12", 1_200),
        ("12.5", 1_250),
        ("12.05", 1_205),
        ("1000000", 100_000_000),
    ] {
        let mut expense = taxi();
        expense.amount = amount.into();
        expense.receipt = Some("R-1".into());
        let (claim, _) = submit(vec![expense]);
        assert_eq!(claim.details().total, Euros::from_cents(cents), "{amount}");
    }
}

#[test]
fn an_amount_and_its_currency_report_their_errors_together() {
    for (amount, kind) in [
        ("0", ValidationErrorKind::AmountNotPositive),
        ("1000000.01", ValidationErrorKind::AmountTooLarge),
    ] {
        assert_eq!(
            expense_errors(|expense| {
                expense.amount = amount.into();
                expense.currency = "JPY".into();
            }),
            vec![
                (ExpenseField::Amount, kind),
                (ExpenseField::Currency, ValidationErrorKind::UnsupportedCurrency)
            ],
        );
    }
}

#[test]
fn a_date_has_no_time_and_no_other_format() {
    for incurred_on in [
        "20261225",
        "2026-12-25 10:00",
        "2026-12-25T10:00:00-11:00",
        "25/12/2026",
        "2026-12-1",
        "+2026-12-25",
        "2026- 12-25",
    ] {
        assert_eq!(
            expense_errors(|expense| expense.incurred_on = incurred_on.into()),
            vec![(ExpenseField::IncurredOn, ValidationErrorKind::NotADate)],
            "{incurred_on}"
        );
    }
}

#[test]
fn expense_dates_are_within_the_last_ninety_days() {
    for (incurred_on, expected) in [
        (
            "2026-12-26",
            vec![(ExpenseField::IncurredOn, ValidationErrorKind::InTheFuture)],
        ),
        (
            "2026-09-25",
            vec![(
                ExpenseField::IncurredOn,
                ValidationErrorKind::TooOld { max_age_days: 90 },
            )],
        ),
    ] {
        assert_eq!(
            expense_errors(|expense| expense.incurred_on = incurred_on.into()),
            expected,
            "{incurred_on}"
        );
    }

    for incurred_on in ["2026-12-25", "2026-09-26"] {
        let mut expense = taxi();
        expense.incurred_on = incurred_on.into();
        assert!(
            validate(claim(vec![expense]), &policy(), TODAY).is_ok(),
            "{incurred_on}"
        );
    }
}

#[test]
fn a_validated_claim_names_the_foreign_currencies_it_needs() {
    let mut dollars = taxi();
    dollars.currency = "USD".into();

    let validated = validate(claim(vec![taxi(), dollars]), &policy(), TODAY).unwrap();
    assert_eq!(
        validated.foreign_currencies().into_iter().collect::<Vec<_>>(),
        vec![Currency::Usd]
    );

    assert_eq!(
        value(validated, &Rates::default()).unwrap_err(),
        MissingRate(Currency::Usd)
    );
}

#[test]
fn a_claim_within_policy_is_approved_and_valued_in_euros() {
    let mut dollars = taxi();
    dollars.currency = "USD".into();
    dollars.amount = "10.01".into();

    let (claim, events) = submit(vec![taxi(), dollars]);

    // 10.01 / 1.25 = 8.008
    let total = Euros::from_cents(2_801);
    let Claim::Approved(approved) = claim else {
        panic!("{claim:?}")
    };
    assert_eq!(approved.details.total, total);
    assert_eq!(approved.approval, Approval::WithinPolicy);
    assert_eq!(approved.approved_at, now());
    assert_eq!(
        events,
        vec![
            ClaimEvent::Submitted,
            ClaimEvent::Approved {
                claimant: EmployeeId(1),
                total
            }
        ]
    );
}

#[test]
fn a_claim_outside_policy_waits_for_review_with_every_reason() {
    let mut hotel = taxi();
    hotel.amount = "240.00".into();
    let mut taxi_with_receipt = taxi();
    taxi_with_receipt.amount = "25.00".into();
    taxi_with_receipt.receipt = Some(" R-1 ".into());

    let (claim, events) = submit(vec![taxi_with_receipt, hotel]);

    let Claim::PendingReview(pending) = claim else {
        panic!("{claim:?}")
    };
    assert_eq!(
        pending.reasons,
        NonEmpty::new(
            ReviewReason::AboveAutoApprovalLimit {
                limit: Euros::from_cents(25_000)
            },
            vec![ReviewReason::MissingReceipt { line: 1 }],
        )
    );
    assert_eq!(events, vec![ClaimEvent::Submitted]);
}

#[test]
fn the_policy_limits_are_inclusive_for_approval_and_for_receipts() {
    let mut at_limit = taxi();
    at_limit.amount = "250.00".into();
    at_limit.receipt = Some("R-1".into());
    assert!(matches!(submit(vec![at_limit]).0, Claim::Approved(_)));

    let mut needs_receipt = taxi();
    needs_receipt.amount = "25.00".into();
    assert!(matches!(submit(vec![needs_receipt]).0, Claim::PendingReview(_)));

    let mut below = taxi();
    below.amount = "24.99".into();
    assert!(matches!(submit(vec![below]).0, Claim::Approved(_)));
}
