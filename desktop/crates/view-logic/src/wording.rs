//! Descriptions cached alongside records must follow the display language
//! without re-reading source bytes or rebuilding the analysis.
use serde::{Serialize, Serializer};
use std::{fmt, ops::Deref};

#[derive(Clone, Copy, Default, Debug)]
pub struct Wording<T>(pub(crate) T, pub(crate) T);

impl<T: AsRef<str>> Deref for Wording<T> {
    type Target = str;

    fn deref(&self) -> &str {
        if forensic_locale::english() {
            self.1.as_ref()
        } else {
            self.0.as_ref()
        }
    }
}

impl<T: AsRef<str>> std::borrow::Borrow<str> for Wording<T> {
    fn borrow(&self) -> &str {
        self
    }
}

impl<T: AsRef<str>> fmt::Display for Wording<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self)
    }
}

impl<T: AsRef<str>> Serialize for Wording<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self)
    }
}

impl From<Wording<&str>> for Wording<String> {
    fn from(value: Wording<&str>) -> Self {
        Self(value.0.to_owned(), value.1.to_owned())
    }
}

impl From<String> for Wording<String> {
    fn from(value: String) -> Self {
        Self(value.clone(), value)
    }
}

impl<'de> serde::Deserialize<'de> for Wording<String> {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer).map(Into::into)
    }
}
