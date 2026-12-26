//! The rules of expense claims, as types and plain functions.
//!
//! Nothing here performs I/O, reads the clock or depends on Laravel. Every function receives the data it needs.

mod claim;
mod employee;
mod expense;
mod money;
mod policy;
mod review;
mod submission;
mod text;
mod validation;

pub use claim::{
    Approval, ApprovedClaim, Claim, ClaimDetails, ClaimEvent, ClaimId, PendingClaim, RejectedClaim, ReviewReason,
};
pub use employee::{Employee, EmployeeId, Role};
pub use expense::{Category, Description, Expense, ReceiptNumber, ValuedExpense};
pub use money::{Currency, Euros, Money, Rate, Rates};
pub use policy::Policy;
pub use review::{RejectionReason, ReviewRefused, approve, reject};
pub use submission::{
    MissingRate, UnvalidatedClaim, UnvalidatedExpense, ValidatedClaim, ValuedClaim, assess, validate, value,
};
pub use text::{Text, Title};
pub use validation::{ExpenseField, NonEmpty, ValidationError, ValidationErrorKind, ValidationLocation};
