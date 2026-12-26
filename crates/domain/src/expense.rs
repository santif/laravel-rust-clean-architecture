use jiff::civil::Date;

use crate::{Euros, Money, Rate, Text, ValidationErrorKind};

pub type Description = Text<120>;
pub type ReceiptNumber = Text<40>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Travel,
    Lodging,
    Meals,
    Equipment,
}

impl Category {
    pub const ALL: [Self; 4] = [Self::Travel, Self::Lodging, Self::Meals, Self::Equipment];

    pub fn parse(name: &str) -> Result<Self, ValidationErrorKind> {
        Self::ALL
            .into_iter()
            .find(|category| category.name() == name)
            .ok_or(ValidationErrorKind::UnknownCategory)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Travel => "travel",
            Self::Lodging => "lodging",
            Self::Meals => "meals",
            Self::Equipment => "equipment",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Expense {
    pub description: Description,
    pub category: Category,
    pub amount: Money,
    pub incurred_on: Date,
    pub receipt: Option<ReceiptNumber>,
}

/// An expense with its value in euros and the rate that produced it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct ValuedExpense {
    pub expense: Expense,
    pub rate: Rate,
    pub value: Euros,
}

impl ValuedExpense {
    pub fn new(expense: Expense, rate: Rate) -> Self {
        let value = rate.to_euros(expense.amount);

        Self { expense, rate, value }
    }

    /// Keeps the value that was calculated at submission, even if the way to round it changes later.
    pub fn restore(expense: Expense, rate: Rate, value: Euros) -> Self {
        Self { expense, rate, value }
    }
}
