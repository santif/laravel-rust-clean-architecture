//! Direct Laravel handlers for the comparison. Only the test app registers the /baseline routes.

mod reads;

use std::collections::{BTreeMap, BTreeSet};

use app::config::Expenses;
use app::infrastructure::claims::{ClaimRecord, ExpenseJson, ReviewReasonJson, StatusColumn};
use app::infrastructure::events::{ClaimApproved, ClaimRejected};
use app::infrastructure::users::User;
use application::ExchangeRates;
use domain::Currency;
use laravel::auth::{Authenticate, Authenticated};
use laravel::config::Section;
use laravel::inertia;
use laravel::model::{create, update};
use laravel::numeric::Decimal;
use laravel::prelude::*;
use laravel::time::ToSpan;
use laravel::time::civil::Date;
use laravel::validation::{InvalidInput, invalid};
use laravel::{Application, db};

pub fn create() -> Application {
    configure().create()
}

pub fn with_database_queue() -> Application {
    configure().with_envs([("QUEUE_CONNECTION", "database")]).create()
}

fn configure() -> laravel::foundation::ApplicationBuilder {
    app::testing::configure().with_routing(|routing, _| {
        routing.web(routes);
    })
}

fn routes(route: &mut Router) {
    route.middleware(Authenticate).group(|route| {
        route.get("/baseline", reads::index);
        route.get("/baseline/reviews", reads::pending);
        route.get("/baseline/claims/{claim}", reads::show);
        route.post("/baseline/claims", store);
        route.post("/baseline/claims/{claim}/approval", approve);
        route.post("/baseline/claims/{claim}/rejection", reject);
    });
}

// The write comparison starts at the first input declaration.

#[laravel::input]
#[validate(authenticated)]
pub struct StoreClaim {
    #[validate(required, max_length(80))]
    title: String,
    #[validate(required)]
    expenses: Vec<StoreExpense>,
}

#[laravel::input]
pub struct StoreExpense {
    #[validate(required, max_length(120))]
    description: String,
    #[validate(required, one_of(["travel", "lodging", "meals", "equipment"]))]
    category: String,
    #[validate(
        required,
        regex(r"\A[0-9]+(?:\.[0-9]{1,2})?\z"),
        min_value(0.01),
        max_value(1_000_000)
    )]
    amount: String,
    #[validate(required, one_of(["EUR", "USD", "GBP", "CHF"]))]
    currency: String,
    #[validate(required, today_or_before)]
    incurred_on: Date,
    #[validate(max_length(40))]
    receipt: Option<String>,
}

#[laravel::input]
#[validate(authenticated)]
pub struct RejectClaim {
    #[validate(required, max_length(500))]
    explanation: String,
}

async fn store(
    user: Authenticated<User>,
    expenses: Section<Expenses>,
    rates: Inject<dyn ExchangeRates>,
    Valid(form): Valid<StoreClaim>,
) -> laravel::Result<Redirect> {
    let oldest = laravel::now().date() - expenses.max_age_days.days();
    let mut errors = InvalidInput::new();
    for (line, expense) in form.expenses.iter().enumerate() {
        if expense.incurred_on < oldest {
            errors.add(
                format!("expenses.{line}.incurred_on"),
                format!("Expenses older than {} days cannot be claimed.", expenses.max_age_days),
            );
        }
    }
    if !errors.is_empty() {
        return Err(errors.into());
    }

    let rates = match current_rates(&rates, &form.expenses).await {
        Ok(rates) => rates,
        Err(error) => {
            laravel::report(error);
            invalid!(form => "The exchange rates are not available. Try again in a few minutes.");
        }
    };

    let mut lines = Vec::new();
    let mut reasons = Vec::new();
    for (line, expense) in form.expenses.into_iter().enumerate() {
        let rate = rates[&expense.currency];
        let cents = expense.amount.parse::<Decimal>().ok().or_abort(422)? * Decimal::from(100);
        let value_cents = (&cents * Decimal::from(1_000_000) / Decimal::from(rate)).round(0);
        let value_cents = value_cents.to_i64().or_abort(422)?;

        if expense.receipt.is_none() && value_cents >= expenses.receipt_required_from {
            reasons.push(ReviewReasonJson::MissingReceipt { line });
        }
        lines.push(ExpenseJson {
            description: expense.description,
            category: expense.category,
            amount_cents: cents.to_i64().or_abort(422)?,
            currency: expense.currency,
            incurred_on: expense.incurred_on,
            receipt: expense.receipt,
            rate_millionths: rate,
            value_cents,
        });
    }
    let total_cents = lines.iter().map(|line| line.value_cents).sum::<i64>();
    if total_cents > expenses.auto_approval_limit {
        let limit_cents = expenses.auto_approval_limit;
        reasons.insert(0, ReviewReasonJson::AboveAutoApprovalLimit { limit_cents });
    }

    let approved = reasons.is_empty();
    let claim = db::transaction(async |_| {
        let claim = create!(ClaimRecord {
            claimant_id: user.id,
            title: form.title,
            status: if approved {
                StatusColumn::Approved
            } else {
                StatusColumn::PendingReview
            },
            submitted_at: laravel::now().timestamp(),
            expenses: lines,
            total_cents,
            review_reasons: (!approved).then_some(reasons),
            decided_at: approved.then(|| laravel::now().timestamp()),
            version: 1,
        })
        .await?;

        if approved {
            request_payment(&claim).await?;
        }

        Ok(claim)
    })
    .await?;

    let message = if approved {
        "Claim submitted and approved."
    } else {
        "Claim submitted. A manager will review it."
    };
    inertia::flash("toast", message)?;

    Ok(redirect!(reads::show, claim.id))
}

async fn current_rates(
    rates: &Inject<dyn ExchangeRates>,
    expenses: &[StoreExpense],
) -> laravel::Result<BTreeMap<String, i64>> {
    let mut found = BTreeMap::from([("EUR".to_owned(), 1_000_000)]);
    let foreign = expenses
        .iter()
        .filter_map(|expense| Currency::parse(&expense.currency).ok())
        .filter(|currency| *currency != Currency::Eur)
        .collect::<BTreeSet<_>>();

    if !foreign.is_empty() {
        let rates = rates.current(&foreign).await?;
        for expense in expenses {
            let currency = Currency::parse(&expense.currency).ok();
            let rate = currency.and_then(|currency| rates.of(currency));
            let rate = rate.ok_or_else(|| laravel::Error::msg("an exchange rate is missing"))?;
            found.insert(expense.currency.clone(), rate.millionths());
        }
    }

    Ok(found)
}

async fn approve(user: Authenticated<User>, Params(id): Params<i64>) -> laravel::Result<Redirect> {
    review(&user, id, None).await
}

async fn reject(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    Valid(form): Valid<RejectClaim>,
) -> laravel::Result<Redirect> {
    review(&user, id, Some(form.explanation)).await
}

/// Rejects the claim when there is an explanation, and approves it otherwise.
async fn review(user: &User, id: i64, explanation: Option<String>) -> laravel::Result<Redirect> {
    if !user.is_manager() {
        laravel::abort!(403, "Only managers review claims.");
    }

    let rejected = explanation.is_some();

    let reviewed = db::transaction(async |_| {
        let mut claim = ClaimRecord::query()
            .filter(ClaimRecord::id.eq(id))
            .lock_for_update()
            .first()
            .await?
            .or_abort(404)?;

        if claim.status != StatusColumn::PendingReview {
            return Ok(false);
        }
        if claim.claimant_id == user.id {
            laravel::abort!(403, "You cannot review your own claim.");
        }

        update!(claim {
            status: if rejected {
                StatusColumn::Rejected
            } else {
                StatusColumn::Approved
            },
            reviewer_id: Some(user.id),
            decided_at: Some(laravel::now().timestamp()),
            explanation: explanation.clone(),
            version: claim.version + 1,
        })
        .await?;

        match explanation {
            Some(explanation) => {
                ClaimRejected {
                    claim_id: claim.id,
                    claimant_id: claim.claimant_id,
                    explanation,
                }
                .dispatch()
                .await?;
            }
            None => request_payment(&claim).await?,
        }

        Ok(true)
    })
    .await?;

    let message = match (reviewed, rejected) {
        (false, _) => "This claim was already reviewed. Nothing changed.",
        (true, true) => "Claim rejected.",
        (true, false) => "Claim approved.",
    };
    inertia::flash("toast", message)?;

    Ok(redirect!(reads::show, id))
}

async fn request_payment(claim: &ClaimRecord) -> laravel::Result<()> {
    ClaimApproved {
        claim_id: claim.id,
        claimant_id: claim.claimant_id,
        total_cents: claim.total_cents,
    }
    .dispatch()
    .await
}
