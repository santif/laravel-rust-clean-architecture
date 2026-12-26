use crate::Euros;

/// The company's limits for expense claims.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub max_age_days: i32,
    /// The largest total that is approved without a review.
    pub auto_approval_limit: Euros,
    /// The value from which an expense needs a receipt to be approved without a review.
    pub receipt_required_from: Euros,
}
