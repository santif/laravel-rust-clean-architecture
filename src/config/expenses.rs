use domain::{Euros, Policy};
use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct Expenses {
    #[env("EXPENSES_MAX_AGE_DAYS", default = 90)]
    pub max_age_days: i32,

    /// The largest total, in euro cents, that is approved without a review.
    #[env("EXPENSES_AUTO_APPROVAL_LIMIT", default = 25_000)]
    pub auto_approval_limit: i64,

    /// The value, in euro cents, from which an expense needs a receipt.
    #[env("EXPENSES_RECEIPT_REQUIRED_FROM", default = 2_500)]
    pub receipt_required_from: i64,

    /// `fixed` for built-in demo rates, or `frankfurter` for the reference rates of the European Central Bank.
    #[env("EXCHANGE_RATES", default = "fixed")]
    pub exchange_rates: String,
}

pub enum RatesSource {
    Fixed,
    Frankfurter,
}

impl Expenses {
    pub fn policy(&self) -> Policy {
        Policy {
            max_age_days: self.max_age_days,
            auto_approval_limit: Euros::from_cents(self.auto_approval_limit),
            receipt_required_from: Euros::from_cents(self.receipt_required_from),
        }
    }

    pub fn rates_source(&self) -> laravel::Result<RatesSource> {
        match self.exchange_rates.as_str() {
            "fixed" => Ok(RatesSource::Fixed),
            "frankfurter" => Ok(RatesSource::Frankfurter),
            other => Err(laravel::Error::msg(format!(
                "EXCHANGE_RATES does not support `{other}`"
            ))),
        }
    }
}
