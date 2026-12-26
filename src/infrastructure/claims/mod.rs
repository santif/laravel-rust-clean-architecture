use application::PortFailure;

mod queries;
mod record;
mod store;

pub use queries::DatabaseClaimQueries;
pub use record::{ClaimColumns, ClaimRecord, CorruptClaim, ExpenseJson, ReviewReasonJson, StatusColumn};
pub use store::DatabaseClaims;

fn failure(context: &'static str) -> impl Fn(laravel::Error) -> PortFailure {
    move |error| PortFailure {
        context,
        source: error.into(),
    }
}
