pub mod propose;
pub mod pystr;
pub mod rpc;
pub mod schemas;
pub mod store;
pub mod tools;

use std::fmt;

#[derive(Debug)]
pub struct Raised(pub String);

impl fmt::Display for Raised {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl From<std::io::Error> for Raised {
    fn from(value: std::io::Error) -> Self {
        Self(value.to_string())
    }
}

impl From<serde_json::Error> for Raised {
    fn from(value: serde_json::Error) -> Self {
        Self(value.to_string())
    }
}
