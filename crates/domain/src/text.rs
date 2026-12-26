use std::fmt;

use crate::ValidationErrorKind;

/// Trimmed text with at least one and at most `MAX` characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text<const MAX: usize>(String);

pub type Title = Text<80>;

impl<const MAX: usize> Text<MAX> {
    pub fn parse(raw: &str) -> Result<Self, ValidationErrorKind> {
        let text = raw.trim();

        if text.is_empty() {
            Err(ValidationErrorKind::Blank)
        } else if text.chars().count() > MAX {
            Err(ValidationErrorKind::TooLong { max: MAX })
        } else {
            Ok(Self(text.to_owned()))
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl<const MAX: usize> fmt::Display for Text<MAX> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
