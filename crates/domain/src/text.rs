use std::fmt;

use crate::ValidationErrorKind;

/// Trimmed text with at least one and at most `MAX` characters.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Text<const MAX: usize>(String);

impl<const MAX: usize> Text<MAX> {
    fn parse(raw: &str) -> Result<Self, ValidationErrorKind> {
        let text = raw.trim();

        if text.is_empty() {
            Err(ValidationErrorKind::Blank)
        } else if text.chars().count() > MAX {
            Err(ValidationErrorKind::TooLong { max: MAX })
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    fn as_str(&self) -> &str {
        &self.0
    }
}

/// A claim title and an expense description are distinct even when both fit in 80 characters.
///
/// ```compile_fail,E0308
/// use domain::{Description, Title};
/// let description = Description::parse("Taxi").unwrap();
/// let title: Title = description;
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Title(Text<80>);

impl Title {
    pub fn parse(raw: &str) -> Result<Self, ValidationErrorKind> {
        Text::parse(raw).map(Self)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for Title {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Description(Text<120>);

impl Description {
    pub fn parse(raw: &str) -> Result<Self, ValidationErrorKind> {
        Text::parse(raw).map(Self)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for Description {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReceiptNumber(Text<40>);

impl ReceiptNumber {
    pub fn parse(raw: &str) -> Result<Self, ValidationErrorKind> {
        Text::parse(raw).map(Self)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for ReceiptNumber {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A reviewer must supply a reason for rejecting a claim.
///
/// ```compile_fail,E0308
/// use domain::{ReceiptNumber, RejectionReason};
/// let receipt = ReceiptNumber::parse("R-123").unwrap();
/// let reason: RejectionReason = receipt;
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RejectionReason(Text<500>);

impl RejectionReason {
    pub fn parse(raw: &str) -> Result<Self, ValidationErrorKind> {
        Text::parse(raw).map(Self)
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl fmt::Display for RejectionReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}
