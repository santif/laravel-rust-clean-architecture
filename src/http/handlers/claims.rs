use application::SubmitClaim;
use application::queries::{GetClaimDetails, ListMyClaims};
use domain::{Category, Claim, ClaimId, Currency, UnvalidatedClaim, UnvalidatedExpense};
use laravel::auth::Authenticated;
use laravel::config::Section;
use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use crate::config::Expenses;
use crate::http::errors;
use crate::http::views::{ClaimPage, ClaimSummaryView};
use crate::infrastructure::users::User;

/// The form carries the raw values. The domain validates them.
#[laravel::input]
#[validate(authenticated)]
pub struct StoreClaim {
    title: Option<String>,
    #[serde(default)]
    expenses: Vec<ExpenseInput>,
}

#[laravel::input]
pub struct ExpenseInput {
    description: Option<String>,
    category: Option<String>,
    amount: Option<String>,
    currency: Option<String>,
    incurred_on: Option<String>,
    receipt: Option<String>,
}

impl StoreClaim {
    fn into_command(self, user: &User) -> UnvalidatedClaim {
        UnvalidatedClaim {
            claimant: user.employee().id,
            title: self.title.unwrap_or_default(),
            expenses: self.expenses.into_iter().map(UnvalidatedExpense::from).collect(),
        }
    }
}

impl From<ExpenseInput> for UnvalidatedExpense {
    fn from(input: ExpenseInput) -> Self {
        Self {
            description: input.description.unwrap_or_default(),
            category: input.category.unwrap_or_default(),
            amount: input.amount.unwrap_or_default(),
            currency: input.currency.unwrap_or_default(),
            incurred_on: input.incurred_on.unwrap_or_default(),
            receipt: input.receipt,
        }
    }
}

#[laravel::auth::page(home)]
pub async fn index(user: Authenticated<User>, list: Inject<ListMyClaims>) -> laravel::Result<Page> {
    let rows = list.handle(user.employee()).await.map_err(errors::query)?;
    let claims: Vec<_> = rows.into_iter().map(ClaimSummaryView::from).collect();

    Ok(inertia::render("Claims/Index", props! { claims }))
}

pub async fn create(expenses: Section<Expenses>) -> Page {
    inertia::render(
        "Claims/Create",
        props! {
            categories => Category::ALL.map(Category::name),
            currencies => Currency::ALL.map(Currency::code),
            today => laravel::now().date(),
            autoApprovalLimitCents => expenses.auto_approval_limit,
            receiptRequiredFromCents => expenses.receipt_required_from,
        },
    )
}

pub async fn store(
    user: Authenticated<User>,
    submit: Inject<SubmitClaim>,
    Valid(form): Valid<StoreClaim>,
) -> laravel::Result<Redirect> {
    let claim = submit
        .handle(form.into_command(&user))
        .await
        .map_err(errors::submission)?;

    inertia::flash(
        "toast",
        match claim.state {
            Claim::PendingReview(_) => "Claim submitted. A manager will review it.",
            Claim::Approved(_) | Claim::Rejected(_) => "Claim submitted and approved.",
        },
    )?;

    Ok(redirect!(show, claim.id.0))
}

pub async fn show(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    get: Inject<GetClaimDetails>,
) -> laravel::Result<Page> {
    let details = get.handle(ClaimId(id), user.employee()).await.map_err(errors::query)?;
    head::merge(Head::new().title(&details.summary.title));
    let can_review = details.can_review;
    let page = ClaimPage::from(details);

    Ok(inertia::render(
        "Claims/Show",
        props! { claim => page, canReview => can_review },
    ))
}
