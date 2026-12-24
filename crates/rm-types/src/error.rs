//! Action failures as a translation key plus its arguments.

/// A failed action: an English key the UI translates, and the values its
/// `%{0}`, `%{1}` placeholders take.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Failure {
    pub key: String,
    pub args: Vec<String>,
}

impl Failure {
    pub fn new(key: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            args: Vec::new(),
        }
    }

    pub fn with_args(key: impl Into<String>, args: Vec<String>) -> Self {
        Self {
            key: key.into(),
            args,
        }
    }
}

pub type Result<T> = std::result::Result<T, Failure>;
