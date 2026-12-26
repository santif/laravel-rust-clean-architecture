use application::queries::ListPendingReviews;
use application::{ReviewClaim, ReviewClaimError};
use domain::ClaimId;
use laravel::auth::Authenticated;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;

use super::claims;
use crate::http::errors;
use crate::http::views::ClaimSummaryView;
use crate::infrastructure::users::User;

#[laravel::input]
#[validate(authenticated)]
pub struct RejectClaim {
    explanation: Option<String>,
}

/// The claims that wait for a decision, oldest first. A manager's own claims wait for someone else.
pub async fn index(user: Authenticated<User>, list: Inject<ListPendingReviews>) -> laravel::Result<Page> {
    let rows = list.handle(user.employee()).await.map_err(errors::query)?;
    let claims: Vec<_> = rows.into_iter().map(ClaimSummaryView::from).collect();

    Ok(inertia::render("Reviews/Index", props! { claims }))
}

pub async fn approve(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    review: Inject<ReviewClaim>,
) -> laravel::Result<Redirect> {
    let outcome = review.approve(ClaimId(id), user.employee()).await;

    reviewed(id, outcome, "Claim approved.")
}

pub async fn reject(
    user: Authenticated<User>,
    Params(id): Params<i64>,
    review: Inject<ReviewClaim>,
    Valid(form): Valid<RejectClaim>,
) -> laravel::Result<Redirect> {
    let explanation = form.explanation.unwrap_or_default();
    let outcome = review.reject(ClaimId(id), user.employee(), &explanation).await;

    reviewed(id, outcome, "Claim rejected.")
}

fn reviewed(id: i64, outcome: Result<(), ReviewClaimError>, done: &str) -> laravel::Result<Redirect> {
    let message = match outcome.map_err(errors::review) {
        Ok(()) => done,
        Err(None) => "This claim was already reviewed. Nothing changed.",
        Err(Some(error)) => return Err(error),
    };
    inertia::flash("toast", message)?;

    Ok(redirect!(claims::show, id))
}
