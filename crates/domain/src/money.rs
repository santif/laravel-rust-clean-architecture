use std::collections::BTreeMap;
use std::fmt;
use std::iter::Sum;

use crate::ValidationErrorKind;

/// The supported currencies. All of them have two decimal places, which `parse_cents` and `Rate` rely on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Currency {
    Eur,
    Usd,
    Gbp,
    Chf,
}

impl Currency {
    pub const ALL: [Self; 4] = [Self::Eur, Self::Usd, Self::Gbp, Self::Chf];

    pub fn parse(code: &str) -> Result<Self, ValidationErrorKind> {
        Self::ALL
            .into_iter()
            .find(|currency| currency.code() == code)
            .ok_or(ValidationErrorKind::UnsupportedCurrency)
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Eur => "EUR",
            Self::Usd => "USD",
            Self::Gbp => "GBP",
            Self::Chf => "CHF",
        }
    }
}

/// A positive amount of at most 1,000,000.00 in one of the supported currencies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Money {
    cents: i64,
    currency: Currency,
}

impl Money {
    const MAX_CENTS: i64 = 100_000_000;

    pub fn new(cents: i64, currency: Currency) -> Result<Self, ValidationErrorKind> {
        within_limits(cents).map(|cents| Self { cents, currency })
    }

    pub fn cents(self) -> i64 {
        self.cents
    }

    pub fn currency(self) -> Currency {
        self.currency
    }
}

fn within_limits(cents: i64) -> Result<i64, ValidationErrorKind> {
    match cents {
        ..=0 => Err(ValidationErrorKind::AmountNotPositive),
        1..=Money::MAX_CENTS => Ok(cents),
        _ => Err(ValidationErrorKind::AmountTooLarge),
    }
}

/// Reads a decimal such as `128.40` as a number of cents that `Money` accepts.
pub(crate) fn parse_cents(raw: &str) -> Result<i64, ValidationErrorKind> {
    let (units, decimals) = raw.trim().split_once('.').unwrap_or((raw.trim(), "00"));
    let is_number = |digits: &str| !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());

    if !is_number(units) || !is_number(decimals) || decimals.len() > 2 {
        return Err(ValidationErrorKind::NotAnAmount);
    }

    format!("{units}{decimals:0<2}")
        .parse()
        .map_err(|_| ValidationErrorKind::AmountTooLarge)
        .and_then(within_limits)
}

/// An amount in the currency that reimburses claims. Its type keeps it apart from the amounts of the receipts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Euros(i64);

impl Euros {
    pub const fn from_cents(cents: i64) -> Self {
        Self(cents)
    }

    pub const fn cents(self) -> i64 {
        self.0
    }
}

impl Sum for Euros {
    fn sum<I: Iterator<Item = Self>>(amounts: I) -> Self {
        Self(amounts.map(Self::cents).sum())
    }
}

impl fmt::Display for Euros {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{:02} EUR", self.0 / 100, self.0 % 100)
    }
}

/// How many units of a currency one euro buys, in millionths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate(i64);

impl Rate {
    /// The rate of the euro itself.
    pub const PARITY: Self = Self(1_000_000);

    pub fn from_millionths(millionths: i64) -> Option<Self> {
        (millionths > 0).then_some(Self(millionths))
    }

    pub fn millionths(self) -> i64 {
        self.0
    }

    /// Converts an amount to euros and rounds half a cent up.
    pub fn to_euros(self, money: Money) -> Euros {
        let rate = i128::from(self.0);
        let cents = (i128::from(money.cents) * 1_000_000 * 2 + rate) / (rate * 2);

        Euros(i64::try_from(cents).unwrap_or(i64::MAX))
    }
}

/// The exchange rates of one moment. The euro is always present.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Rates(BTreeMap<Currency, Rate>);

impl Rates {
    pub fn of(&self, currency: Currency) -> Option<Rate> {
        match currency {
            Currency::Eur => Some(Rate::PARITY),
            foreign => self.0.get(&foreign).copied(),
        }
    }
}

impl<const N: usize> From<[(Currency, Rate); N]> for Rates {
    fn from(rates: [(Currency, Rate); N]) -> Self {
        rates.into_iter().collect()
    }
}

impl FromIterator<(Currency, Rate)> for Rates {
    fn from_iter<I: IntoIterator<Item = (Currency, Rate)>>(rates: I) -> Self {
        Self(rates.into_iter().collect())
    }
}
