use std::iter::{Chain, Once, once};

/// A list with at least one element.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NonEmpty<T> {
    first: T,
    rest: Vec<T>,
}

impl<T> NonEmpty<T> {
    pub fn new(first: T, rest: Vec<T>) -> Self {
        Self { first, rest }
    }

    pub fn from_vec(items: Vec<T>) -> Option<Self> {
        let mut items = items.into_iter();

        items.next().map(|first| Self {
            first,
            rest: items.collect(),
        })
    }

    pub fn iter(&self) -> impl Iterator<Item = &T> {
        once(&self.first).chain(&self.rest)
    }

    pub fn try_map<U, E>(self, mut f: impl FnMut(T) -> Result<U, E>) -> Result<NonEmpty<U>, E> {
        Ok(NonEmpty {
            first: f(self.first)?,
            rest: self.rest.into_iter().map(f).collect::<Result<_, _>>()?,
        })
    }
}

impl<T> IntoIterator for NonEmpty<T> {
    type Item = T;
    type IntoIter = Chain<Once<T>, std::vec::IntoIter<T>>;

    fn into_iter(self) -> Self::IntoIter {
        once(self.first).chain(self.rest)
    }
}

/// Identifies what failed and where in the claim.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationError {
    pub location: ValidationLocation,
    pub kind: ValidationErrorKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationLocation {
    Title,
    Expenses,
    Expense { line: usize, field: ExpenseField },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExpenseField {
    Description,
    Category,
    Amount,
    Currency,
    IncurredOn,
    Receipt,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationErrorKind {
    Blank,
    TooLong { max: usize },
    NoExpenses,
    UnknownCategory,
    NotAnAmount,
    AmountNotPositive,
    AmountTooLarge,
    UnsupportedCurrency,
    NotADate,
    InTheFuture,
    TooOld { max_age_days: i32 },
}

pub(crate) type Validation<T> = Result<T, NonEmpty<ValidationError>>;

/// Associates a value-level error with its position in the claim.
pub(crate) fn at<T>(location: ValidationLocation, result: Result<T, ValidationErrorKind>) -> Validation<T> {
    result.map_err(|kind| NonEmpty::new(ValidationError { location, kind }, vec![]))
}

/// Combines independent checks, preserving all errors in input order.
pub(crate) fn both<A, B>(a: Validation<A>, b: Validation<B>) -> Validation<(A, B)> {
    match (a, b) {
        (Ok(a), Ok(b)) => Ok((a, b)),
        (Err(mut a), Err(b)) => {
            a.rest.extend(b);
            Err(a)
        }
        (Err(errors), _) | (_, Err(errors)) => Err(errors),
    }
}

/// Joins any number of results in the same way as [`both`].
pub(crate) fn all<T>(results: impl IntoIterator<Item = Validation<T>>) -> Validation<Vec<T>> {
    let mut joined = Ok(Vec::new());

    for result in results {
        joined = both(joined, result).map(|(mut items, item)| {
            items.push(item);
            items
        });
    }

    joined
}
